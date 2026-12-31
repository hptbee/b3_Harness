use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::error::{fail, B3Error};
use crate::fs::{
    format_utc_iso8601_now, has_control_chars, is_hex64_lower, is_reparse_or_symlink,
    normalize_repo_root, sha256_bytes_hex, sort_ordinal, test_checkpoint_path,
    test_contained_repo_path, test_path_match, test_secret_path, valid_timestamp_utc,
    write_atomic_lf,
};
use crate::git::{
    collect_dirty_paths_z, is_hex40, merge_base_is_ancestor, run_git, run_git_paths_z,
    test_git_mid_operation, try_rev_parse_commit, GitZMode,
};
use crate::guard::paths::{
    check_run_write_target, resolve_artifact_path, ArtifactPurpose, RunWriteAccess,
};
use crate::guard::push_unique_str;
use crate::guard::verify::{get_tree_fingerprint, hash_tree_fingerprint_maps, TreeFingerprintMaps};

#[derive(Debug, Clone)]
pub(crate) struct ContextCacheInspection {
    pub scope_id: String,
    pub status: &'static str, // "FRESH" | "STALE" | "MISSING" | "CORRUPT" | "ERROR"
    pub anchor_status: &'static str,
    pub graph_index_status: &'static str,
    pub summary_status: &'static str,
    pub summary_ref: String,
    pub reasons: Vec<String>,
    pub detail: String,
}

struct ParsedContextCache {
    scope_id: String,
    head_sha: String,
    anchor_paths_raw: String,
    anchor_arr: Vec<String>,
    anchor_csv: String,
    anchor_hash: String,
    scope_arr: Vec<String>,
    scope_csv: String,
    scope_hash: String,
    graph_index_sha: String,
    summary_ref: String,
    summary_sha256: String,
    summary_full: Option<PathBuf>,
    worktree_id: Option<String>,
    instructions_hash: Option<String>,
    manifest_hash: Option<String>,
}

const CONTEXT_MANIFEST_CANDIDATES: &[&str] = &[
    "Cargo.toml",
    "Cargo.lock",
    "package.json",
    "package-lock.json",
    "pnpm-lock.yaml",
    "yarn.lock",
    "tsconfig.json",
    "pyproject.toml",
    "go.mod",
    "go.sum",
    ".b3/config.toml",
    ".b3/policy.toml",
];

fn compute_worktree_id(repo_root: &Path) -> String {
    sha256_bytes_hex(crate::fs::norm_cmp_path(repo_root).as_bytes())
}

fn compute_manifest_fingerprint(repo_root: &Path) -> Result<String, B3Error> {
    const MAX_MANIFEST_BYTES: u64 = 8 * 1024 * 1024;
    let mut buf = String::new();
    for rel in CONTEXT_MANIFEST_CANDIDATES {
        if !crate::fs::test_no_reparse_segments(repo_root, rel) {
            return Err(fail(
                format!("CONTEXT_ERROR: symlink/reparse manifest path rejected: {rel}"),
                1,
            ));
        }
        let full = repo_root.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR));
        match std::fs::symlink_metadata(&full) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => {
                return Err(fail(
                    format!("CONTEXT_ERROR: cannot stat manifest {rel}: {e}"),
                    1,
                ));
            }
            Ok(meta) => {
                if crate::fs::is_reparse_or_symlink_meta(&meta) {
                    return Err(fail(
                        format!("CONTEXT_ERROR: symlink/reparse manifest rejected: {rel}"),
                        1,
                    ));
                }
                if meta.is_file() {
                    if meta.len() > MAX_MANIFEST_BYTES {
                        return Err(fail(
                            format!(
                                "CONTEXT_ERROR: manifest exceeds size limit ({} B > {} B): {rel}",
                                meta.len(),
                                MAX_MANIFEST_BYTES
                            ),
                            1,
                        ));
                    }
                    let digest = crate::fs::sha256_file_hex(&full)?;
                    buf.push_str(&format!("{rel}:{digest}\n"));
                }
            }
        }
    }
    if buf.is_empty() {
        buf.push_str("EMPTY\n");
    }
    Ok(sha256_bytes_hex(buf.as_bytes()))
}

fn is_valid_context_scope_id(val: &str) -> bool {
    if val.is_empty() || val.len() > 80 {
        return false;
    }
    if !val
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'/' | b'-'))
    {
        return false;
    }
    if val == "." || val.starts_with('/') || val.ends_with('/') || val.contains("//") {
        return false;
    }
    !val.split('/').any(|seg| seg == "." || seg == "..")
}

enum CheckpointFileStatus {
    Invalid,
    SymlinkOrDir,
    Ok { rel: String, full: PathBuf },
}

fn check_checkpoint_file_path(
    root: &Path,
    path_arg: &str,
    purpose: ArtifactPurpose,
) -> CheckpointFileStatus {
    if path_arg.is_empty()
        || has_control_chars(path_arg)
        || path_arg.trim().is_empty()
        || path_arg.ends_with(' ')
    {
        return CheckpointFileStatus::Invalid;
    }
    let trimmed = path_arg.trim();
    if let Some((full, rel)) = resolve_artifact_path(root, trimmed, purpose) {
        if full.is_dir() || is_reparse_or_symlink(&full) {
            return CheckpointFileStatus::SymlinkOrDir;
        }
        return CheckpointFileStatus::Ok { rel, full };
    }
    let cand = Path::new(trimmed);
    if cand.is_absolute() && (is_reparse_or_symlink(cand) || cand.is_dir()) {
        return CheckpointFileStatus::SymlinkOrDir;
    }
    CheckpointFileStatus::Invalid
}

fn split_strict_paths(
    root: &Path,
    csv: &str,
    allow_empty_sentinel: bool,
    block_b3_and_secrets: bool,
) -> Result<Vec<String>, String> {
    if csv.is_empty() {
        return if allow_empty_sentinel {
            Ok(Vec::new())
        } else {
            Err("<empty>".to_string())
        };
    }
    if has_control_chars(csv) {
        return Err(csv.to_string());
    }
    let cleaned = csv.trim();
    if allow_empty_sentinel && (cleaned.is_empty() || csv == "none" || csv == "[]") {
        return Ok(Vec::new());
    }
    if cleaned.is_empty() {
        return Err("<empty>".to_string());
    }

    let mut list = Vec::new();
    for raw_part in csv.split(',') {
        let tok = raw_part.trim_start_matches(' ');
        if tok.is_empty() {
            return Err("<empty>".to_string());
        }
        if tok == "none"
            || tok.starts_with('-')
            || tok.contains(':')
            || tok.contains('*')
            || tok.contains('?')
            || tok.contains('`')
        {
            return Err(tok.to_string());
        }
        let Some((_, rel)) = test_contained_repo_path(root, tok) else {
            return Err(tok.to_string());
        };
        if rel.is_empty()
            || rel == "."
            || rel.starts_with('-')
            || rel.contains("//")
            || rel
                .split('/')
                .any(|seg| seg == "." || seg.eq_ignore_ascii_case(".git"))
        {
            return Err(tok.to_string());
        }
        if block_b3_and_secrets
            && (rel
                .split('/')
                .next()
                .is_some_and(|seg| seg.eq_ignore_ascii_case(".b3"))
                || test_secret_path(&rel))
        {
            return Err(tok.to_string());
        }
        list.push(rel);
    }
    if list.is_empty() && !allow_empty_sentinel {
        return Err("<empty>".to_string());
    }
    Ok(sort_ordinal(list, false))
}

fn ignore_overlaps_paths(
    ign_paths: &[String],
    target_paths: &[String],
    case_insensitive: bool,
) -> bool {
    if ign_paths.is_empty() || target_paths.is_empty() {
        return false;
    }
    for p in target_paths {
        if p.is_empty() {
            continue;
        }
        for ign in ign_paths {
            if ign.is_empty() {
                continue;
            }
            if crate::fs::path_matches_prefix(p, ign, case_insensitive)
                || crate::fs::path_matches_prefix(ign, p, case_insensitive)
            {
                return true;
            }
        }
    }
    false
}

fn resolve_strict_commit_sha(root: &Path, rev: &str) -> Result<Option<String>, B3Error> {
    let r = rev.trim();
    if r.is_empty() || r.starts_with('-') || r.chars().any(|c| c.is_whitespace()) {
        return Ok(None);
    }
    try_rev_parse_commit(root, r)
}

fn is_ignored_cache_path(p: &str, ign_paths: &[String]) -> bool {
    test_checkpoint_path(p) || (!ign_paths.is_empty() && test_path_match(p, ign_paths))
}

fn test_graph_index_fresh(
    root: &Path,
    graph_sha: &str,
    live_head_sha: &str,
    probe_paths: &[String],
    ign_paths: &[String],
) -> Result<bool, B3Error> {
    if graph_sha != live_head_sha {
        return Ok(false);
    }
    let no_env: [(&str, &str); 0] = [];
    if !probe_paths.is_empty() {
        let dirty_paths =
            collect_dirty_paths_z(root, graph_sha, probe_paths, true, "CONTEXT_ERROR")?;
        for p in dirty_paths {
            if p.is_empty() || is_ignored_cache_path(&p, ign_paths) {
                continue;
            }
            return Ok(false);
        }
        return Ok(true);
    }

    let st_res = run_git(
        root,
        &[
            "status",
            "--porcelain",
            "--untracked-files=all",
            "--ignore-submodules=none",
            "-z",
        ],
        &no_env,
        None,
    )?;
    if st_res.exit_code != 0 {
        return Err(fail("CONTEXT_ERROR: git status failed", 1));
    }
    let mut records: Vec<&[u8]> = st_res.stdout.split(|&b| b == 0).collect();
    if matches!(records.last(), Some(last) if last.is_empty()) {
        records.pop();
    }
    let mut i = 0usize;
    while i < records.len() {
        let rec_bytes = records[i];
        i += 1;
        if rec_bytes.is_empty() {
            continue;
        }
        let Ok(rec) = std::str::from_utf8(rec_bytes) else {
            return Ok(false);
        };
        if rec.len() < 4 {
            return Ok(false);
        }
        let xy = rec.as_bytes();
        let p1 = rec[3..].trim_end_matches('/');
        if p1.is_empty() {
            return Ok(false);
        }
        let p1_ign = is_ignored_cache_path(p1, ign_paths);
        if xy[0] == b'R' || xy[0] == b'C' || xy[1] == b'R' || xy[1] == b'C' {
            if i >= records.len() {
                return Ok(false);
            }
            let Ok(p2_raw) = std::str::from_utf8(records[i]) else {
                return Ok(false);
            };
            i += 1;
            let p2 = p2_raw.trim_end_matches('/');
            if p2.is_empty() {
                return Ok(false);
            }
            let p2_ign = is_ignored_cache_path(p2, ign_paths);
            if !(p1_ign && p2_ign) {
                return Ok(false);
            }
        } else if !p1_ign {
            return Ok(false);
        }
    }
    Ok(true)
}

fn sha256_file_for_context(path: &Path) -> Result<String, B3Error> {
    let bytes = super::paths::read_nonlink_bytes_checked(path, "summary_ref", "CONTEXT_ERROR")?;
    Ok(sha256_bytes_hex(&bytes))
}

fn parse_context_cache_file(
    repo_root: &Path,
    cache_rel: &str,
    cache_full: &Path,
) -> Result<ParsedContextCache, (&'static str, String)> {
    let corrupt = |msg: &str| ("CORRUPT", format!("CONTEXT_CORRUPT: {msg}"));
    match std::fs::symlink_metadata(cache_full) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(("MISSING", format!("CONTEXT_MISSING: {cache_rel}")));
        }
        Err(_) => return Err(corrupt("invalid cache_path")),
        Ok(_) => {}
    }
    let raw_bytes =
        super::paths::read_nonlink_bytes_checked(cache_full, "cache_path", "CONTEXT_CORRUPT")
            .map_err(|_| corrupt("invalid cache_path"))?;
    let raw_text = std::str::from_utf8(&raw_bytes).map_err(|_| corrupt("invalid utf8 encoding"))?;
    if raw_text
        .bytes()
        .any(|b| b != b'\n' && (b < 0x20 || b == 0x7F))
    {
        return Err(corrupt("control character or CRLF in cache"));
    }

    const REQUIRED_KEYS: &[&str] = &[
        "schema",
        "scope_id",
        "head_sha",
        "anchor_paths",
        "anchor_hash",
        "scope_paths",
        "scope_hash",
        "graph_index_sha",
        "summary_ref",
        "summary_sha256",
        "timestamp_utc",
    ];
    const OPTIONAL_KEYS: &[&str] = &["worktree_id", "instructions_hash", "manifest_hash"];
    let mut kv: HashMap<&str, &str> = HashMap::new();
    if !raw_text.is_empty() {
        for raw_line in raw_text.strip_suffix('\n').unwrap_or(raw_text).split('\n') {
            let Some((k, v)) = raw_line.split_once('=') else {
                return Err(corrupt("malformed line"));
            };
            if k.is_empty() {
                return Err(corrupt("malformed line"));
            }
            let Some(&known_k) = REQUIRED_KEYS
                .iter()
                .chain(OPTIONAL_KEYS.iter())
                .find(|&&ak| ak == k)
            else {
                return Err(corrupt(&format!("unknown field '{k}'")));
            };
            if kv.contains_key(known_k) {
                return Err(corrupt(&format!("duplicate field '{k}'")));
            }
            if v.is_empty() {
                return Err(corrupt(&format!("empty field '{k}'")));
            }
            kv.insert(known_k, v);
        }
    }
    for &req_key in REQUIRED_KEYS {
        if !kv.contains_key(req_key) {
            return Err(corrupt(&format!("missing field '{req_key}'")));
        }
    }

    if kv["schema"] != "b3-context-v1" {
        return Err(corrupt("invalid schema"));
    }
    if !is_valid_context_scope_id(kv["scope_id"]) {
        return Err(corrupt("invalid scope_id"));
    }
    if !is_hex40(kv["head_sha"]) {
        return Err(corrupt("invalid head_sha"));
    }

    let (anchor_arr, anchor_csv) = if kv["anchor_paths"] == "none" {
        if kv["anchor_hash"] != "none" {
            return Err(corrupt("invalid anchor_hash"));
        }
        (Vec::new(), "none".to_string())
    } else {
        if !is_hex40(kv["anchor_hash"]) {
            return Err(corrupt("invalid anchor_hash"));
        }
        let rec_parsed = split_strict_paths(repo_root, kv["anchor_paths"], false, true)
            .map_err(|_| corrupt("invalid anchor_paths"))?;
        if rec_parsed.is_empty() {
            return Err(corrupt("invalid anchor_paths"));
        }
        let csv = rec_parsed.join(",");
        (rec_parsed, csv)
    };

    let (scope_arr, scope_csv) = if kv["scope_paths"] == "none" {
        if kv["scope_hash"] != "none" {
            return Err(corrupt("invalid scope_hash"));
        }
        (Vec::new(), "none".to_string())
    } else {
        if !is_hex40(kv["scope_hash"]) {
            return Err(corrupt("invalid scope_hash"));
        }
        let rec_parsed = split_strict_paths(repo_root, kv["scope_paths"], false, true)
            .map_err(|_| corrupt("invalid scope_paths"))?;
        if rec_parsed.is_empty() {
            return Err(corrupt("invalid scope_paths"));
        }
        let csv = rec_parsed.join(",");
        (rec_parsed, csv)
    };

    if kv["graph_index_sha"] != "none" && !is_hex40(kv["graph_index_sha"]) {
        return Err(corrupt("invalid graph_index_sha"));
    }
    if kv["anchor_paths"] == "none" && kv["graph_index_sha"] == "none" {
        return Err(corrupt(
            "empty cache (anchor_paths or graph_index_sha required)",
        ));
    }

    let summary_full = if kv["summary_ref"] == "none" {
        if kv["summary_sha256"] != "none" {
            return Err(corrupt("invalid summary_sha256"));
        }
        None
    } else {
        if !is_hex64_lower(kv["summary_sha256"]) {
            return Err(corrupt("invalid summary_sha256"));
        }
        let CheckpointFileStatus::Ok { full, .. } =
            check_checkpoint_file_path(repo_root, kv["summary_ref"], ArtifactPurpose::RunArtifact)
        else {
            return Err(corrupt("missing or invalid summary_ref"));
        };
        Some(full)
    };

    if !valid_timestamp_utc(kv["timestamp_utc"]) {
        return Err(corrupt("invalid timestamp_utc"));
    }

    let parse_opt_hex64 = |key: &str| -> Result<Option<String>, (&'static str, String)> {
        match kv.get(key).copied() {
            None => Ok(None),
            Some(v) if is_hex64_lower(v) => Ok(Some(v.to_string())),
            Some(_) => Err(corrupt(&format!("invalid {key}"))),
        }
    };
    let worktree_id = parse_opt_hex64("worktree_id")?;
    let instructions_hash = parse_opt_hex64("instructions_hash")?;
    let manifest_hash = parse_opt_hex64("manifest_hash")?;

    Ok(ParsedContextCache {
        scope_id: kv["scope_id"].to_string(),
        head_sha: kv["head_sha"].to_string(),
        anchor_paths_raw: kv["anchor_paths"].to_string(),
        anchor_arr,
        anchor_csv,
        anchor_hash: kv["anchor_hash"].to_string(),
        scope_arr,
        scope_csv,
        scope_hash: kv["scope_hash"].to_string(),
        graph_index_sha: kv["graph_index_sha"].to_string(),
        summary_ref: kv["summary_ref"].to_string(),
        summary_sha256: kv["summary_sha256"].to_string(),
        summary_full,
        worktree_id,
        instructions_hash,
        manifest_hash,
    })
}

type PreMapsCtx<'a> = (
    &'a TreeFingerprintMaps,
    &'a mut HashMap<(String, String), bool>,
);

#[derive(Default)]
struct ReuseEvalShared {
    live_worktree_id: Option<String>,
    live_manifest_fp: Option<String>,
}

#[allow(clippy::too_many_arguments)]
fn check_context_cache_inner(
    repo_root: &Path,
    live_head: &str,
    cache_path: &str,
    ign_paths: &[String],
    caller_scope: Option<&str>,
    caller_anchor: Option<&[String]>,
    caller_graph: Option<&str>,
    caller_summary: Option<&str>,
    scope_arr: &[String],
    mut pre_maps: Option<PreMapsCtx<'_>>,
    mut shared: Option<&mut ReuseEvalShared>,
    reuse_mode: bool,
) -> ContextCacheInspection {
    let early = |scope_id: String, status: &'static str, detail: String| ContextCacheInspection {
        scope_id,
        status,
        anchor_status: "",
        graph_index_status: "",
        summary_status: "",
        summary_ref: String::new(),
        reasons: Vec::new(),
        detail,
    };

    if has_control_chars(cache_path) {
        return early(
            String::new(),
            "ERROR",
            "CONTEXT_ERROR: control characters not allowed".into(),
        );
    }

    let (cache_rel, cache_full) =
        match check_checkpoint_file_path(repo_root, cache_path, ArtifactPurpose::ContextCache) {
            CheckpointFileStatus::Invalid => {
                return early(
                    String::new(),
                    "ERROR",
                    "CONTEXT_ERROR: invalid cache_path".into(),
                )
            }
            CheckpointFileStatus::SymlinkOrDir => {
                return early(
                    String::new(),
                    "CORRUPT",
                    "CONTEXT_CORRUPT: invalid cache_path".into(),
                )
            }
            CheckpointFileStatus::Ok { rel, full } => (rel, full),
        };

    let parsed = match parse_context_cache_file(repo_root, &cache_rel, &cache_full) {
        Ok(p) => p,
        Err((status, detail)) => return early(String::new(), status, detail),
    };
    let make_parsed_err = |status: &'static str, detail: String| ContextCacheInspection {
        scope_id: parsed.scope_id.clone(),
        status,
        anchor_status: "",
        graph_index_status: "",
        summary_status: "",
        summary_ref: parsed.summary_ref.clone(),
        reasons: Vec::new(),
        detail,
    };

    if let Some(cs) = caller_scope.filter(|&cs| cs != parsed.scope_id) {
        if reuse_mode {
            let mut insp = make_parsed_err(
                "STALE",
                format!(
                    "CONTEXT_MISMATCH: scope_id expected={cs} got={}",
                    parsed.scope_id
                ),
            );
            insp.reasons.push("scope_mismatch".into());
            return insp;
        }
        return make_parsed_err(
            "ERROR",
            format!(
                "CONTEXT_MISMATCH: scope_id expected={cs} got={}",
                parsed.scope_id
            ),
        );
    }
    if let Some(cs) = caller_summary.filter(|&cs| cs != parsed.summary_ref) {
        if reuse_mode {
            let mut insp = make_parsed_err(
                "STALE",
                format!(
                    "CONTEXT_MISMATCH: summary_ref expected={cs} got={}",
                    parsed.summary_ref
                ),
            );
            insp.reasons.push("summary_ref_mismatch".into());
            return insp;
        }
        return make_parsed_err(
            "ERROR",
            format!(
                "CONTEXT_MISMATCH: summary_ref expected={cs} got={}",
                parsed.summary_ref
            ),
        );
    }
    let cache_ci = crate::git::test_repo_case_insensitive(repo_root);
    if ignore_overlaps_paths(ign_paths, &parsed.anchor_arr, cache_ci)
        || ignore_overlaps_paths(ign_paths, &parsed.scope_arr, cache_ci)
    {
        return make_parsed_err("ERROR", "CONTEXT_ERROR: invalid ignore path".into());
    }

    let mut reasons: Vec<String> = Vec::new();
    if let Some(rec_wt) = &parsed.worktree_id {
        let live_wt = if let Some(sh) = shared.as_deref_mut() {
            sh.live_worktree_id
                .get_or_insert_with(|| compute_worktree_id(repo_root))
                .as_str()
        } else {
            // Compute directly when no shared invocation cache is passed.
            ""
        };
        let owned_wt;
        let live_wt_ref = if !live_wt.is_empty() {
            live_wt
        } else {
            owned_wt = compute_worktree_id(repo_root);
            &owned_wt
        };
        if rec_wt != live_wt_ref {
            reasons.push("worktree_mismatch".into());
        }
    }
    let head_is_anc = if parsed.head_sha == live_head {
        true
    } else {
        let key = (parsed.head_sha.clone(), live_head.to_string());
        if let Some((_, cache)) = &mut pre_maps {
            if let Some(&cached) = cache.get(&key) {
                cached
            } else {
                let res = match merge_base_is_ancestor(
                    repo_root,
                    &parsed.head_sha,
                    live_head,
                    "CONTEXT_ERROR",
                ) {
                    Ok(v) => v,
                    Err(e) => return make_parsed_err("ERROR", e.message),
                };
                cache.insert(key, res);
                res
            }
        } else {
            match merge_base_is_ancestor(repo_root, &parsed.head_sha, live_head, "CONTEXT_ERROR") {
                Ok(v) => v,
                Err(e) => return make_parsed_err("ERROR", e.message),
            }
        }
    };
    if !head_is_anc {
        reasons.push("head_diverged".into());
    }

    if let Some(anc) = caller_anchor {
        let caller_anchor_csv = if anc.is_empty() {
            "none".into()
        } else {
            anc.join(",")
        };
        if caller_anchor_csv != parsed.anchor_csv {
            reasons.push("anchor_scope_changed".into());
        }
    }

    // F02: When explicit --scope-paths are requested, reject unproven coverage against a cache
    // with no recorded scope_paths in BOTH standalone check and --reuse-from. Legacy caches
    // recorded with scope_paths=none remain compatible when no explicit --scope-paths are passed.
    if !scope_arr.is_empty() {
        let covered = !parsed.scope_arr.is_empty()
            && scope_arr
                .iter()
                .all(|p| crate::fs::test_ownership_path_match(p, &parsed.scope_arr, cache_ci));
        if !covered {
            reasons.push("scope_paths_mismatch".into());
        }
    }

    let pre_wt = pre_maps.as_ref().map(|(wt_maps, _)| *wt_maps);
    if head_is_anc && (reuse_mode || parsed.head_sha != live_head) {
        let mut watched_raw = parsed.anchor_arr.clone();
        watched_raw.extend(parsed.scope_arr.iter().cloned());
        if let Some(anc) = caller_anchor {
            watched_raw.extend(anc.iter().cloned());
        }
        watched_raw.extend(scope_arr.iter().cloned());
        let watched_paths = sort_ordinal(watched_raw, false);
        if !watched_paths.is_empty() {
            let mut committed_watched: Vec<String> = Vec::new();
            if parsed.head_sha != live_head {
                let no_env: [(&str, &str); 0] = [];
                let mut diff_args: Vec<String> = vec![
                    "diff".into(),
                    "--no-ext-diff".into(),
                    "--no-renames".into(),
                    "--ignore-submodules=none".into(),
                    "--name-only".into(),
                    "-z".into(),
                    parsed.head_sha.clone(),
                    live_head.to_string(),
                    "--".into(),
                ];
                diff_args.extend(watched_paths.iter().cloned());
                match run_git_paths_z(
                    repo_root,
                    &diff_args,
                    GitZMode::Names,
                    "CONTEXT_ERROR",
                    &no_env,
                ) {
                    Ok(committed) => {
                        for p in committed {
                            if !p.is_empty() && !is_ignored_cache_path(&p, ign_paths) {
                                committed_watched.push(p);
                            }
                        }
                    }
                    Err(e) => return make_parsed_err("ERROR", e.message),
                }
            }
            let committed_hit = !committed_watched.is_empty();
            let dirty_hit = if reuse_mode {
                if committed_hit {
                    true
                } else if let Some(wt_maps) = pre_wt.filter(|m| m.indexed_scope.is_none()) {
                    wt_maps
                        .dirty_all
                        .iter()
                        .chain(wt_maps.untracked_all.iter())
                        .any(|dp| {
                            !dp.is_empty()
                                && !is_ignored_cache_path(dp, ign_paths)
                                && (crate::fs::test_ownership_path_match(
                                    dp,
                                    &watched_paths,
                                    cache_ci,
                                ) || watched_paths
                                    .iter()
                                    .any(|wp| crate::fs::path_matches_prefix(wp, dp, cache_ci)))
                        })
                } else {
                    match collect_dirty_paths_z(
                        repo_root,
                        "HEAD",
                        &watched_paths,
                        true,
                        "CONTEXT_ERROR",
                    ) {
                        Ok(dirty_paths) => dirty_paths
                            .into_iter()
                            .any(|p| !p.is_empty() && !is_ignored_cache_path(&p, ign_paths)),
                        Err(e) => return make_parsed_err("ERROR", e.message),
                    }
                }
            } else if committed_hit {
                let overlaps_committed = |dp: &str| {
                    !dp.is_empty()
                        && !is_ignored_cache_path(dp, ign_paths)
                        && (crate::fs::test_ownership_path_match(dp, &committed_watched, cache_ci)
                            || committed_watched
                                .iter()
                                .any(|cp| crate::fs::path_matches_prefix(cp, dp, cache_ci)))
                };
                if let Some(wt_maps) = pre_wt {
                    wt_maps.dirty_all.iter().any(|dp| overlaps_committed(dp))
                } else {
                    match collect_dirty_paths_z(
                        repo_root,
                        "HEAD",
                        &committed_watched,
                        true,
                        "CONTEXT_ERROR",
                    ) {
                        Ok(dirty_paths) => dirty_paths.iter().any(|dp| overlaps_committed(dp)),
                        Err(e) => return make_parsed_err("ERROR", e.message),
                    }
                }
            } else {
                false
            };
            if dirty_hit {
                reasons.push("watched_dirty".into());
            }
        }
    }
    if !parsed.anchor_arr.is_empty() {
        let live_anchor_res = if let Some(wt_maps) = pre_wt {
            hash_tree_fingerprint_maps(
                repo_root,
                &parsed.anchor_csv,
                wt_maps,
                Some(&parsed.anchor_arr),
            )
        } else {
            get_tree_fingerprint(repo_root, &parsed.anchor_arr, ign_paths, "")
                .map(|fp| fp.tree_hash)
        };
        match live_anchor_res {
            Ok(live_hash) if live_hash != parsed.anchor_hash => {
                reasons.push("anchor_changed".into())
            }
            Ok(_) => {}
            Err(e) => return make_parsed_err("ERROR", e.message),
        }
    }
    if !parsed.scope_arr.is_empty() {
        let live_scope_res = if let Some(wt_maps) = pre_wt {
            hash_tree_fingerprint_maps(
                repo_root,
                &parsed.scope_csv,
                wt_maps,
                Some(&parsed.scope_arr),
            )
        } else {
            get_tree_fingerprint(repo_root, &parsed.scope_arr, ign_paths, "").map(|fp| fp.tree_hash)
        };
        match live_scope_res {
            Ok(live_hash) if live_hash != parsed.scope_hash => reasons.push("scope_changed".into()),
            Ok(_) => {}
            Err(e) => return make_parsed_err("ERROR", e.message),
        }
    }

    if let Some(rec_instr) = &parsed.instructions_hash {
        match crate::context::compute_instructions_fingerprint(
            repo_root,
            &parsed.scope_arr,
            &parsed.anchor_arr,
            crate::context::ContextHost::Auto,
        ) {
            Ok(live_instr) if live_instr != *rec_instr => {
                reasons.push("instructions_changed".into());
            }
            Ok(_) => {}
            Err(e) => return make_parsed_err("ERROR", e.message),
        }
    }

    if let Some(rec_manifest) = &parsed.manifest_hash {
        let live_manifest_res: Result<String, B3Error> = if let Some(sh) = shared {
            if let Some(cached) = &sh.live_manifest_fp {
                Ok(cached.clone())
            } else {
                match compute_manifest_fingerprint(repo_root) {
                    Ok(fp) => {
                        sh.live_manifest_fp = Some(fp.clone());
                        Ok(fp)
                    }
                    Err(e) => Err(e),
                }
            }
        } else {
            compute_manifest_fingerprint(repo_root)
        };
        match live_manifest_res {
            Ok(live_manifest) if live_manifest != *rec_manifest => {
                reasons.push("manifest_changed".into());
            }
            Ok(_) => {}
            Err(e) => return make_parsed_err("ERROR", e.message),
        }
    }

    let mut summary_status = "NOT_RECORDED";
    if parsed.summary_ref != "none" {
        let Some(sum_full) = parsed
            .summary_full
            .as_ref()
            .filter(|p| p.is_file() && !is_reparse_or_symlink(p))
        else {
            return make_parsed_err(
                "CORRUPT",
                "CONTEXT_CORRUPT: missing or invalid summary_ref".into(),
            );
        };
        match sha256_file_for_context(sum_full) {
            Ok(live_sha) if live_sha != parsed.summary_sha256 => {
                reasons.push("summary_changed".into());
                summary_status = "STALE";
            }
            Ok(_) => {
                summary_status = "FRESH";
            }
            Err(e) => return make_parsed_err("ERROR", e.message),
        }
    }

    let rec_graph_sha = parsed.graph_index_sha.as_str();
    let has_caller_graph = caller_graph.is_some();
    let caller_graph_val = caller_graph.unwrap_or("none");
    let graph_index_status =
        if rec_graph_sha != "none" || (has_caller_graph && caller_graph_val != "none") {
            let probe_paths = if !scope_arr.is_empty() {
                let mut raw = parsed.anchor_arr.clone();
                if let Some(anc) = caller_anchor {
                    raw.extend(anc.iter().cloned());
                }
                raw.extend(scope_arr.iter().cloned());
                sort_ordinal(raw, false)
            } else {
                Vec::new()
            };
            let is_graph_fresh = |graph_sha: &str| -> Result<bool, B3Error> {
                if probe_paths.is_empty() {
                    if let Some(wt_maps) = pre_wt {
                        return Ok(graph_sha == live_head
                            && !wt_maps
                                .dirty_all
                                .iter()
                                .chain(wt_maps.untracked_all.iter())
                                .any(|p| !p.is_empty() && !is_ignored_cache_path(p, ign_paths)));
                    }
                }
                test_graph_index_fresh(repo_root, graph_sha, live_head, &probe_paths, ign_paths)
            };
            if rec_graph_sha != "none" {
                let graph_mismatch = has_caller_graph && caller_graph_val != rec_graph_sha;
                let rec_fresh = match is_graph_fresh(rec_graph_sha) {
                    Ok(v) => v,
                    Err(e) => return make_parsed_err("ERROR", e.message),
                };
                if graph_mismatch {
                    reasons.push("graph_index_mismatch".into());
                }
                if !rec_fresh {
                    reasons.push("graph_index_stale".into());
                }
                if graph_mismatch || !rec_fresh {
                    "STALE"
                } else {
                    "FRESH"
                }
            } else {
                reasons.push("graph_index_mismatch".into());
                match is_graph_fresh(caller_graph_val) {
                    Ok(true) => {}
                    Ok(false) => reasons.push("graph_index_stale".into()),
                    Err(e) => return make_parsed_err("ERROR", e.message),
                }
                "STALE"
            }
        } else {
            "NOT_RECORDED"
        };

    let anchor_status = if parsed.anchor_paths_raw == "none" {
        "NOT_RECORDED"
    } else if reasons.iter().any(|r| {
        matches!(
            r.as_str(),
            "worktree_mismatch"
                | "head_diverged"
                | "anchor_scope_changed"
                | "anchor_changed"
                | "scope_changed"
                | "scope_paths_mismatch"
                | "watched_dirty"
                | "instructions_changed"
                | "manifest_changed"
        )
    }) {
        "STALE"
    } else {
        "FRESH"
    };

    let (status, detail) = if reasons.is_empty() {
        (
            "FRESH",
            format!(
                "CONTEXT_FRESH: scope={} head={live_head} anchor_status={anchor_status} graph_index={graph_index_status} live_lsp_eligible=true",
                parsed.scope_id
            ),
        )
    } else {
        (
            "STALE",
            format!(
                "CONTEXT_STALE: scope={} reasons={} anchor_status={anchor_status} graph_index={graph_index_status} live_lsp_eligible=true",
                parsed.scope_id,
                reasons.join(",")
            ),
        )
    };
    ContextCacheInspection {
        scope_id: parsed.scope_id,
        status,
        anchor_status,
        graph_index_status,
        summary_status,
        summary_ref: parsed.summary_ref,
        reasons,
        detail,
    }
}

/// Inspects a `b3-context-v1` context cache against pre-collected `wt_maps` and `ancestry_cache`
/// without spawning extra `git status` or tree-hash subprocesses.
pub(crate) fn inspect_context_cache_with_maps(
    repo_root: &Path,
    live_head: &str,
    cache_path: &str,
    ign_paths: &[String],
    wt_maps: &TreeFingerprintMaps,
    ancestry_cache: &mut HashMap<(String, String), bool>,
) -> ContextCacheInspection {
    check_context_cache_inner(
        repo_root,
        live_head,
        cache_path,
        ign_paths,
        None,
        None,
        None,
        None,
        &[],
        Some((wt_maps, ancestry_cache)),
        None,
        false,
    )
}

fn split_reuse_candidates(csv: &str) -> Vec<&str> {
    let trimmed = csv.trim();
    if trimmed.is_empty() || trimmed == "none" || trimmed == "[]" {
        return Vec::new();
    }
    csv.split(',')
        .map(|part| part.trim_start_matches(' '))
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn evaluate_reuse_candidates(
    repo_root: &Path,
    live_head_sha: &str,
    reuse_csv: &str,
    ign_arr: &[String],
    caller_scope: Option<&str>,
    caller_anchor: Option<&[String]>,
    caller_graph: Option<&str>,
    caller_summary: Option<&str>,
    scope_arr: &[String],
) -> Result<(String, i32), B3Error> {
    let candidates = split_reuse_candidates(reuse_csv);
    if candidates.is_empty() {
        return Ok((
            format!(
                "CONTEXT_REUSE_MISS: scope={} reasons=no_candidates graph_stale=false live_lsp_eligible=true candidates=0",
                caller_scope.unwrap_or("none")
            ),
            2,
        ));
    }
    if caller_scope.is_none() {
        return Ok((
            format!(
                "CONTEXT_REUSE_MISS: scope=none reasons=missing_scope_id graph_stale=false live_lsp_eligible=true candidates={}",
                candidates.len()
            ),
            2,
        ));
    }

    let mut miss_reasons: Vec<String> = Vec::new();
    let mut reusable_components: Vec<String> = Vec::new();
    let mut reusable_sources: Vec<String> = Vec::new();
    let mut any_graph_stale = false;
    let mut last_scope: Option<String> = None;
    let mut error_count = 0usize;
    let mut last_error_detail: Option<String> = None;

    let mut shared_wt_maps: Option<TreeFingerprintMaps> = None;
    let mut ancestry_cache: HashMap<(String, String), bool> = HashMap::new();
    let mut shared_eval = ReuseEvalShared::default();

    for &cand_raw in &candidates {
        if cand_raw.is_empty() || cand_raw == "none" || has_control_chars(cand_raw) {
            push_unique_str(&mut miss_reasons, "invalid_candidate".to_string());
            continue;
        }
        let cand_rel =
            match check_checkpoint_file_path(repo_root, cand_raw, ArtifactPurpose::ContextCache) {
                CheckpointFileStatus::Ok { rel, .. } => rel,
                CheckpointFileStatus::SymlinkOrDir => {
                    push_unique_str(&mut miss_reasons, "symlink_or_dir".to_string());
                    continue;
                }
                CheckpointFileStatus::Invalid => {
                    push_unique_str(&mut miss_reasons, "cross_repo_or_invalid_path".to_string());
                    continue;
                }
            };

        if candidates.len() >= 2 && shared_wt_maps.is_none() {
            if let Ok(maps) =
                crate::guard::verify::collect_tree_fingerprint_maps(repo_root, &[], ign_arr, "")
            {
                shared_wt_maps = Some(maps);
            }
        }
        let pre_ctx = shared_wt_maps.as_ref().map(|m| (m, &mut ancestry_cache));

        let insp = check_context_cache_inner(
            repo_root,
            live_head_sha,
            &cand_rel,
            ign_arr,
            caller_scope,
            caller_anchor,
            caller_graph,
            caller_summary,
            scope_arr,
            pre_ctx,
            Some(&mut shared_eval),
            true,
        );
        if !insp.scope_id.is_empty() {
            last_scope = Some(insp.scope_id.clone());
        }
        if insp.graph_index_status == "STALE" {
            any_graph_stale = true;
        }
        if insp.status == "FRESH" {
            return Ok((
                format!(
                    "CONTEXT_REUSE_HIT: scope={} head={live_head_sha} reuse_source={cand_rel} summary_ref={} anchor_status={} graph_index={} graph_stale=false live_lsp_eligible=true",
                    insp.scope_id,
                    insp.summary_ref,
                    insp.anchor_status,
                    insp.graph_index_status,
                ),
                0,
            ));
        }
        if insp.status == "ERROR" {
            error_count += 1;
            last_error_detail = Some(insp.detail.clone());
        }
        // Surface selectively reusable fresh components when worktree/head/scope identity still matches.
        let has_reason = |name: &str| insp.reasons.iter().any(|r| r == name);
        let identity_ok = insp.status == "STALE"
            && !insp.reasons.iter().any(|r| {
                matches!(
                    r.as_str(),
                    "worktree_mismatch"
                        | "head_diverged"
                        | "scope_mismatch"
                        | "summary_ref_mismatch"
                )
            });
        if identity_ok {
            let mut record_reusable = |comp: &str| {
                if !reusable_components.iter().any(|c| c == comp) {
                    reusable_components.push(comp.to_string());
                    reusable_sources.push(format!("{comp}:{cand_rel}"));
                }
            };
            if insp.anchor_status == "FRESH"
                && !has_reason("anchor_changed")
                && !has_reason("anchor_scope_changed")
                && !has_reason("watched_dirty")
            {
                record_reusable("anchors");
            }
            if insp.summary_status == "FRESH"
                && !has_reason("anchor_changed")
                && !has_reason("scope_changed")
                && !has_reason("anchor_scope_changed")
                && !has_reason("scope_paths_mismatch")
                && !has_reason("watched_dirty")
                && !has_reason("instructions_changed")
                && !has_reason("manifest_changed")
            {
                record_reusable("summary");
            }
            if insp.graph_index_status == "FRESH"
                && !has_reason("graph_index_mismatch")
                && !has_reason("watched_dirty")
            {
                record_reusable("graph_index");
            }
        }
        if insp.reasons.is_empty() {
            let reason = match insp.status {
                "MISSING" => "missing",
                "CORRUPT" if insp.detail.contains("summary_ref") => "summary_ref_invalid",
                "CORRUPT" => "corrupt",
                _ => "invalid",
            };
            push_unique_str(&mut miss_reasons, reason.to_string());
        } else {
            for r in &insp.reasons {
                push_unique_str(&mut miss_reasons, r.clone());
            }
        }
    }

    if error_count == candidates.len() {
        if let Some(detail) = last_error_detail {
            return Err(fail(detail, 1));
        }
    }

    if miss_reasons.is_empty() {
        miss_reasons.push("miss".to_string());
    }
    let scope_disp = caller_scope
        .map(str::to_string)
        .or(last_scope)
        .unwrap_or_else(|| "none".to_string());
    let reusable_disp = if reusable_components.is_empty() {
        "none".to_string()
    } else {
        reusable_components.join(",")
    };
    let reusable_sources_disp = if reusable_sources.is_empty() {
        "none".to_string()
    } else {
        reusable_sources.join(",")
    };
    Ok((
        format!(
            "CONTEXT_REUSE_MISS: scope={scope_disp} reasons={} graph_stale={any_graph_stale} reusable_components={reusable_disp} reusable_sources={reusable_sources_disp} live_lsp_eligible=true candidates={}",
            miss_reasons.join(","),
            candidates.len(),
        ),
        2,
    ))
}

/// Executes `b3 guard context-cache`.
#[allow(clippy::too_many_arguments)]
pub fn run(
    repo_root_raw: &str,
    action: &str,
    cache_path: &str,
    scope_id: &str,
    anchor_paths: &str,
    scope_paths: &str,
    graph_index_sha: &str,
    summary_ref: &str,
    ignore_dirty_paths: &str,
    reuse_from: Option<&str>,
) -> Result<(String, i32), B3Error> {
    if [
        action,
        cache_path,
        scope_id,
        anchor_paths,
        scope_paths,
        graph_index_sha,
        summary_ref,
        ignore_dirty_paths,
        reuse_from.unwrap_or(""),
    ]
    .iter()
    .any(|s| has_control_chars(s))
    {
        return Err(fail("CONTEXT_ERROR: control characters not allowed", 1));
    }
    let act = action.trim();
    if act != "record" && act != "check" {
        return Err(fail("CONTEXT_ERROR: invalid action", 1));
    }

    let repo_root = normalize_repo_root(repo_root_raw)?;
    if test_git_mid_operation(&repo_root).is_some() {
        return Err(fail("CONTEXT_ERROR: mid-operation git state", 1));
    }
    let live_head_sha = resolve_strict_commit_sha(&repo_root, "HEAD")?
        .ok_or_else(|| fail("CONTEXT_ERROR: invalid HEAD", 1))?;

    let cache_spec =
        check_checkpoint_file_path(&repo_root, cache_path, ArtifactPurpose::ContextCache);
    let parse_paths = |csv: &str| {
        split_strict_paths(&repo_root, csv, true, true)
            .map_err(|bad| fail(format!("CONTEXT_ERROR: invalid path {bad}"), 1))
    };

    if act == "record" {
        if reuse_from.is_some() {
            return Err(fail(
                "CONTEXT_ERROR: --reuse-from is not valid with --action record",
                1,
            ));
        }
        let CheckpointFileStatus::Ok {
            rel: cache_rel,
            full: cache_full,
        } = cache_spec
        else {
            return Err(fail("CONTEXT_ERROR: invalid cache_path", 1));
        };
        let _owner_locks = super::paths::acquire_owner_publication_locks(
            &repo_root,
            &cache_full,
            "CONTEXT_ERROR",
        )?;
        check_run_write_target(&repo_root, &cache_full, RunWriteAccess::OwnerOnly)?;
        let scope_val = scope_id.trim();
        if !is_valid_context_scope_id(scope_val) {
            return Err(fail("CONTEXT_ERROR: invalid scope_id", 1));
        }

        let anc_arr = parse_paths(anchor_paths)?;
        let rec_scope_arr = parse_paths(scope_paths)?;
        let ign_arr = split_strict_paths(&repo_root, ignore_dirty_paths, true, false)
            .map_err(|_| fail("CONTEXT_ERROR: invalid ignore path", 1))?;
        let cache_ci = crate::git::test_repo_case_insensitive(&repo_root);
        if ignore_overlaps_paths(&ign_arr, &anc_arr, cache_ci)
            || ignore_overlaps_paths(&ign_arr, &rec_scope_arr, cache_ci)
        {
            return Err(fail("CONTEXT_ERROR: invalid ignore path", 1));
        }

        let graph_val = match graph_index_sha.trim() {
            "" | "none" => "none".to_string(),
            g => resolve_strict_commit_sha(&repo_root, g)?
                .ok_or_else(|| fail("CONTEXT_ERROR: invalid graph_index_sha", 1))?,
        };
        if anc_arr.is_empty() && graph_val == "none" {
            return Err(fail(
                "CONTEXT_ERROR: empty cache (anchor_paths or graph_index_sha required)",
                1,
            ));
        }

        let (sum_ref_val, sum_sha_val) = match summary_ref.trim() {
            "" | "none" => ("none".to_string(), "none".to_string()),
            s => {
                let CheckpointFileStatus::Ok { rel, full } =
                    check_checkpoint_file_path(&repo_root, s, ArtifactPurpose::RunArtifact)
                else {
                    return Err(fail("CONTEXT_ERROR: invalid summary_ref", 1));
                };
                if !full.is_file() || is_reparse_or_symlink(&full) {
                    return Err(fail("CONTEXT_ERROR: missing summary_ref", 1));
                }
                (rel, sha256_file_for_context(&full)?)
            }
        };

        let (anchor_paths_val, anchor_hash_val) = if anc_arr.is_empty() {
            ("none".to_string(), "none".to_string())
        } else {
            let fp = get_tree_fingerprint(&repo_root, &anc_arr, &ign_arr, "")?;
            (anc_arr.join(","), fp.tree_hash)
        };
        let (scope_paths_val, scope_hash_val) = if rec_scope_arr.is_empty() {
            ("none".to_string(), "none".to_string())
        } else {
            let fp = get_tree_fingerprint(&repo_root, &rec_scope_arr, &ign_arr, "")?;
            (rec_scope_arr.join(","), fp.tree_hash)
        };

        let wt_id = compute_worktree_id(&repo_root);
        let instr_hash = crate::context::compute_instructions_fingerprint(
            &repo_root,
            &rec_scope_arr,
            &anc_arr,
            crate::context::ContextHost::Auto,
        )?;
        let manifest_hash = compute_manifest_fingerprint(&repo_root)?;

        let body = format!(
            "schema=b3-context-v1\nscope_id={scope_val}\nhead_sha={live_head_sha}\nanchor_paths={anchor_paths_val}\nanchor_hash={anchor_hash_val}\nscope_paths={scope_paths_val}\nscope_hash={scope_hash_val}\ngraph_index_sha={graph_val}\nsummary_ref={sum_ref_val}\nsummary_sha256={sum_sha_val}\ntimestamp_utc={}\nworktree_id={wt_id}\ninstructions_hash={instr_hash}\nmanifest_hash={manifest_hash}\n",
            format_utc_iso8601_now()
        );
        write_atomic_lf(&cache_full, &body)?;
        return Ok((
            format!("CONTEXT_RECORDED: {cache_rel} scope={scope_val} head={live_head_sha} anchor_hash={anchor_hash_val} graph_index_sha={graph_val}"),
            0,
        ));
    }

    if !cache_path.trim().is_empty() || reuse_from.is_none() {
        match cache_spec {
            CheckpointFileStatus::Invalid => {
                return Err(fail("CONTEXT_ERROR: invalid cache_path", 1))
            }
            CheckpointFileStatus::SymlinkOrDir => {
                return Err(fail("CONTEXT_CORRUPT: invalid cache_path", 1))
            }
            CheckpointFileStatus::Ok { .. } => {}
        }
    }

    let caller_scope = match scope_id.trim() {
        "" => None,
        s if is_valid_context_scope_id(s) => Some(s),
        _ => return Err(fail("CONTEXT_ERROR: invalid scope_id", 1)),
    };
    let caller_anchor_arr = if anchor_paths.trim().is_empty() {
        None
    } else {
        Some(parse_paths(anchor_paths)?)
    };
    let scope_arr = parse_paths(scope_paths)?;
    let ign_arr = split_strict_paths(&repo_root, ignore_dirty_paths, true, false)
        .map_err(|_| fail("CONTEXT_ERROR: invalid ignore path", 1))?;
    let caller_graph_val = match graph_index_sha.trim() {
        "" => None,
        "none" => Some("none".to_string()),
        g => Some(
            resolve_strict_commit_sha(&repo_root, g)?
                .ok_or_else(|| fail("CONTEXT_ERROR: invalid graph_index_sha", 1))?,
        ),
    };
    let caller_summary_val = match summary_ref.trim() {
        "" => None,
        "none" => Some("none".to_string()),
        s => {
            let CheckpointFileStatus::Ok { rel, .. } =
                check_checkpoint_file_path(&repo_root, s, ArtifactPurpose::RunArtifact)
            else {
                return Err(fail("CONTEXT_ERROR: invalid summary_ref", 1));
            };
            Some(rel)
        }
    };

    let cache_ci = crate::git::test_repo_case_insensitive(&repo_root);
    if caller_anchor_arr
        .as_deref()
        .is_some_and(|anc| ignore_overlaps_paths(&ign_arr, anc, cache_ci))
        || ignore_overlaps_paths(&ign_arr, &scope_arr, cache_ci)
    {
        return Err(fail("CONTEXT_ERROR: invalid ignore path", 1));
    }

    if let Some(reuse_csv) = reuse_from {
        return evaluate_reuse_candidates(
            &repo_root,
            &live_head_sha,
            reuse_csv,
            &ign_arr,
            caller_scope,
            caller_anchor_arr.as_deref(),
            caller_graph_val.as_deref(),
            caller_summary_val.as_deref(),
            &scope_arr,
        );
    }

    let insp = check_context_cache_inner(
        &repo_root,
        &live_head_sha,
        cache_path,
        &ign_arr,
        caller_scope,
        caller_anchor_arr.as_deref(),
        caller_graph_val.as_deref(),
        caller_summary_val.as_deref(),
        &scope_arr,
        None,
        None,
        false,
    );
    match insp.status {
        "FRESH" => Ok((insp.detail, 0)),
        "STALE" => Ok((insp.detail, 2)),
        _ => Err(fail(insp.detail, 1)),
    }
}

#[cfg(test)]
mod tests {
    use super::{inspect_context_cache_with_maps, run as cache_run};
    use crate::fs::write_atomic_lf;
    use crate::guard::runs::{new_run, resolve_run};
    use crate::guard::test_support::{git_ok, init_test_repo, TempDirGuard};
    use crate::guard::verify::collect_tree_fingerprint_maps;
    use std::collections::HashMap;
    use std::fs;

    #[test]
    fn pr102_committing_a_does_not_turn_an_unchanged_dirty_b_into_a_reversal() {
        let (tmp, _state) = init_test_repo("pr102-cache");
        fs::create_dir_all(tmp.join("src")).unwrap();
        let a = "src/a.rs";
        let b = "src/b.rs";
        for p in [a, b] {
            write_atomic_lf(&tmp.join(p), "pub fn before() {}\n").unwrap();
        }
        git_ok(&tmp, &["add", a, b]);
        git_ok(&tmp, &["commit", "-m", "seed"]);
        let root = tmp.as_str();
        let id = new_run(&root, "cache", "20261201-0007", "ship").unwrap();
        let dir = resolve_run(&root, &id, "ship", false).unwrap();
        let ctx = format!("{dir}/evidence/both.ctx");
        let paths = "src/a.rs,src/b.rs";
        for p in [a, b] {
            write_atomic_lf(&tmp.join(p), "pub fn after() {}\n").unwrap();
        }
        let (msg, rc) = cache_run(
            &root, "record", &ctx, "s1", a, paths, "none", "none", "", None,
        )
        .unwrap();
        assert_eq!(rc, 0, "{msg}");
        let check = || cache_run(&root, "check", &ctx, "", "", "", "", "", "", None).unwrap();
        let (msg, rc) = check();
        assert_eq!(rc, 0, "dirty snapshot just recorded: {msg}");
        git_ok(&tmp, &["add", a]);
        git_ok(&tmp, &["commit", "-m", "commit A only"]);
        let (msg, rc) = check();
        assert_eq!(rc, 0, "A is clean, B never changed since record: {msg}");
        let head = git_ok(&tmp, &["rev-parse", "HEAD"]);
        let maps = collect_tree_fingerprint_maps(&tmp, &[], &[], "").unwrap();
        let mapped =
            inspect_context_cache_with_maps(&tmp, &head, &ctx, &[], &maps, &mut HashMap::new());
        assert_eq!(mapped.status, "FRESH", "{}", mapped.detail);
        // The stricter reuse policy still checks all watched paths.
        let (_, rc) =
            cache_run(&root, "check", "", "s1", a, paths, "", "", "", Some(&ctx)).unwrap();
        assert_eq!(rc, 2);
    }

    #[test]
    fn post101_a10_cache_rejects_dirty_reversal_of_watched_commit() {
        let (tmp, _state) = init_test_repo("post101-a10-cache");
        fs::create_dir_all(tmp.join("src")).unwrap();
        let file = "src/item.rs";
        let original = "pub fn f() {}\n";
        write_atomic_lf(&tmp.join(file), original).unwrap();
        git_ok(&tmp, &["add", file]);
        git_ok(&tmp, &["commit", "-m", "seed"]);
        let root = tmp.as_str();
        let id = new_run(&root, "cache", "20261201-0004", "ship").unwrap();
        let dir = resolve_run(&root, &id, "ship", false).unwrap();
        let ctx = format!("{dir}/evidence/test.ctx");
        let (msg, code) = cache_run(
            &root, "record", &ctx, "s1", file, file, "none", "none", "", None,
        )
        .unwrap();
        assert_eq!(code, 0, "{msg}");
        let check = || cache_run(&root, "check", &ctx, "", "", "", "", "", "", None).unwrap();
        assert_eq!(check().1, 0);
        write_atomic_lf(&tmp.join(file), "pub fn f() { let _ = 1; }\n").unwrap();
        git_ok(&tmp, &["add", file]);
        git_ok(&tmp, &["commit", "-m", "change watched file"]);
        write_atomic_lf(&tmp.join(file), original).unwrap();
        let head = git_ok(&tmp, &["rev-parse", "HEAD"]);
        let maps = collect_tree_fingerprint_maps(&tmp, &[], &[], "").unwrap();
        let mapped =
            inspect_context_cache_with_maps(&tmp, &head, &ctx, &[], &maps, &mut HashMap::new());
        let (msg, code) = check();
        assert_eq!(code, 2, "standalone falsely fresh: {msg}");
        assert_eq!(mapped.status, "STALE", "{}", mapped.detail);
        let (reuse_msg, reuse_code) =
            cache_run(&root, "check", "", "s1", file, file, "", "", "", Some(&ctx)).unwrap();
        assert_eq!(reuse_code, 2, "reuse falsely fresh: {reuse_msg}");
        assert!(reuse_msg.contains("watched_dirty"), "{reuse_msg}");
    }

    #[test]
    fn post101_a10_cache_preserves_unwatched_changes_across_check_maps_and_reuse() {
        let (tmp, _state) = init_test_repo("post101-a10-cache-pos");
        fs::create_dir_all(tmp.join("src")).unwrap();
        let watched = "src/item.rs";
        let unwatched = "src/other.rs";
        write_atomic_lf(&tmp.join(watched), "pub fn f() {}\n").unwrap();
        write_atomic_lf(&tmp.join(unwatched), "pub fn g() {}\n").unwrap();
        git_ok(&tmp, &["add", "."]);
        git_ok(&tmp, &["commit", "-m", "seed"]);
        let root = tmp.as_str();
        let id = new_run(&root, "cache-pos", "20261201-0006", "ship").unwrap();
        let dir = resolve_run(&root, &id, "ship", false).unwrap();
        let ctx = format!("{dir}/evidence/pos.ctx");
        let (msg, code) = cache_run(
            &root, "record", &ctx, "s1", watched, watched, "none", "none", "", None,
        )
        .unwrap();
        assert_eq!(code, 0, "{msg}");

        // Commit and then dirtily edit ONLY the unwatched file: all 3 modes must stay FRESH/HIT.
        write_atomic_lf(&tmp.join(unwatched), "pub fn g() { let _ = 1; }\n").unwrap();
        git_ok(&tmp, &["add", unwatched]);
        git_ok(&tmp, &["commit", "-m", "change unwatched"]);
        write_atomic_lf(&tmp.join(unwatched), "pub fn g() {}\n").unwrap();

        let (chk_msg, chk_code) =
            cache_run(&root, "check", &ctx, "", "", "", "", "", "", None).unwrap();
        assert_eq!(chk_code, 0, "{chk_msg}");
        let head = git_ok(&tmp, &["rev-parse", "HEAD"]);
        let maps = collect_tree_fingerprint_maps(&tmp, &[], &[], "").unwrap();
        let mapped =
            inspect_context_cache_with_maps(&tmp, &head, &ctx, &[], &maps, &mut HashMap::new());
        assert_eq!(mapped.status, "FRESH", "{}", mapped.detail);
        let (reuse_msg, reuse_code) = cache_run(
            &root,
            "check",
            "",
            "s1",
            watched,
            watched,
            "",
            "",
            "",
            Some(&ctx),
        )
        .unwrap();
        assert_eq!(reuse_code, 0, "{reuse_msg}");
    }

    #[test]
    fn context_cache_inspection_with_maps_matches_standalone() {
        let (tmp, _state) = init_test_repo("cache-maps");
        fs::create_dir_all(tmp.join("src")).unwrap();
        write_atomic_lf(&tmp.join("src/a.rs"), "pub fn a() {}\n").unwrap();
        git_ok(&tmp, &["add", "src/a.rs"]);
        git_ok(&tmp, &["commit", "-m", "c0"]);
        let c0 = git_ok(&tmp, &["rev-parse", "HEAD"]);

        let tmp_str = tmp.as_str();
        let run_id = new_run(&tmp_str, "ctxmaps", "20261201-0004", "ship").unwrap();
        let run_dir = resolve_run(&tmp_str, &run_id, "ship", false).unwrap();
        let ctx_path = format!("{run_dir}/evidence/test.ctx");

        assert_eq!(
            cache_run(&tmp_str, "record", &ctx_path, "s1", "src/a.rs", "", &c0, "none", "", None)
                .unwrap()
                .1,
            0
        );

        let maps_clean = collect_tree_fingerprint_maps(&tmp, &[], &[], "").unwrap();
        let mut anc = HashMap::new();
        let fresh =
            inspect_context_cache_with_maps(&tmp, &c0, &ctx_path, &[], &maps_clean, &mut anc);
        assert_eq!(fresh.status, "FRESH");
        assert_eq!(fresh.anchor_status, "FRESH");
        assert_eq!(fresh.graph_index_status, "FRESH");
        let (run_msg, run_code) =
            cache_run(&tmp_str, "check", &ctx_path, "", "", "", "", "", "", None).unwrap();
        assert_eq!(run_code, 0);
        assert_eq!(fresh.detail, run_msg);

        // Untracked file makes graph_index_status STALE while anchor_status stays FRESH.
        write_atomic_lf(&tmp.join("src/new.rs"), "pub fn n() {}\n").unwrap();
        let maps_untracked = collect_tree_fingerprint_maps(&tmp, &[], &[], "").unwrap();
        let stale_graph =
            inspect_context_cache_with_maps(&tmp, &c0, &ctx_path, &[], &maps_untracked, &mut anc);
        assert_eq!(stale_graph.status, "STALE");
        assert_eq!(stale_graph.anchor_status, "FRESH");
        assert_eq!(stale_graph.graph_index_status, "STALE");
        let (run_msg2, run_code2) =
            cache_run(&tmp_str, "check", &ctx_path, "", "", "", "", "", "", None).unwrap();
        assert_eq!(run_code2, 2);
        assert_eq!(stale_graph.detail, run_msg2);
    }

    #[test]
    fn context_cache_reuse_from_validates_readonly_and_fails_closed() {
        let (tmp, _state) = init_test_repo("cache-reuse");
        fs::create_dir_all(tmp.join("src")).unwrap();
        write_atomic_lf(&tmp.join("src/a.rs"), "pub fn a() {}\n").unwrap();
        write_atomic_lf(&tmp.join("src/b.rs"), "pub fn b() {}\n").unwrap();
        git_ok(&tmp, &["add", "."]);
        git_ok(&tmp, &["commit", "-m", "c0"]);
        let c0 = git_ok(&tmp, &["rev-parse", "HEAD"]);

        let tmp_str = tmp.as_str();
        let run1 = new_run(&tmp_str, "reuse1", "20261201-0005", "ship").unwrap();
        let run1_dir = resolve_run(&tmp_str, &run1, "ship", false).unwrap();
        let ctx1 = format!("{run1_dir}/evidence/r1.ctx");
        let sum1 = format!("{run1_dir}/evidence/sum1.md");
        write_atomic_lf(std::path::Path::new(&sum1), "# Sum 1\n").unwrap();

        let rec_err = cache_run(
            &tmp_str,
            "record",
            &ctx1,
            "s1",
            "src/a.rs",
            "",
            &c0,
            &sum1,
            "",
            Some(&ctx1),
        )
        .unwrap_err();
        assert_eq!(rec_err.code, 1);
        assert!(
            rec_err.message.contains("CONTEXT_ERROR:"),
            "{}",
            rec_err.message
        );

        assert_eq!(
            cache_run(
                &tmp_str,
                "record",
                &ctx1,
                "s1",
                "src/a.rs",
                "src/a.rs,src/b.rs",
                &c0,
                &sum1,
                "",
                None
            )
            .unwrap()
            .1,
            0
        );
        let raw_before = fs::read_to_string(&ctx1).unwrap();
        assert!(raw_before.contains("scope_paths=src/a.rs,src/b.rs"));
        assert!(raw_before.contains("scope_hash="));

        // Missing scope_id on --reuse-from fails closed with CONTEXT_REUSE_MISS (exit 2).
        let (no_scope_msg, no_scope_code) =
            cache_run(&tmp_str, "check", "", "", "", "", "", "", "", Some(&ctx1)).unwrap();
        assert_eq!(no_scope_code, 2, "{no_scope_msg}");
        assert!(no_scope_msg.contains("missing_scope_id"), "{no_scope_msg}");

        // Incompatible wider scope_paths fails closed with scope_paths_mismatch (exit 2).
        let (bad_scope_msg, bad_scope_code) = cache_run(
            &tmp_str,
            "check",
            "",
            "s1",
            "src/a.rs",
            "src",
            &c0,
            "",
            "",
            Some(&ctx1),
        )
        .unwrap();
        assert_eq!(bad_scope_code, 2, "{bad_scope_msg}");
        assert!(
            bad_scope_msg.contains("scope_paths_mismatch"),
            "{bad_scope_msg}"
        );

        let missing_cand = format!("{run1_dir}/evidence/missing.ctx");
        let csv = format!("{missing_cand},{ctx1}");
        let (hit_msg, hit_code) = cache_run(
            &tmp_str,
            "check",
            "",
            "s1",
            "src/a.rs",
            "src/a.rs,src/b.rs",
            &c0,
            "",
            "",
            Some(&csv),
        )
        .unwrap();
        assert_eq!(hit_code, 0, "{hit_msg}");
        assert!(hit_msg.starts_with("CONTEXT_REUSE_HIT:"), "{hit_msg}");
        assert!(hit_msg.contains("reuse_source="), "{hit_msg}");
        assert!(hit_msg.contains("summary_ref="), "{hit_msg}");
        assert!(hit_msg.contains("live_lsp_eligible=true"), "{hit_msg}");
        assert_eq!(fs::read_to_string(&ctx1).unwrap(), raw_before);

        // Dirty watched file in scope_paths causes CONTEXT_REUSE_MISS (exit 2).
        write_atomic_lf(&tmp.join("src/b.rs"), "pub fn b() { let _ = 1; }\n").unwrap();
        let (dirty_msg, dirty_code) = cache_run(
            &tmp_str,
            "check",
            "",
            "s1",
            "src/a.rs",
            "src/a.rs,src/b.rs",
            &c0,
            "",
            "",
            Some(&ctx1),
        )
        .unwrap();
        assert_eq!(dirty_code, 2, "{dirty_msg}");
        assert!(dirty_msg.starts_with("CONTEXT_REUSE_MISS:"), "{dirty_msg}");
        assert!(dirty_msg.contains("watched_dirty"), "{dirty_msg}");
        assert!(dirty_msg.contains("live_lsp_eligible=true"), "{dirty_msg}");
        git_ok(&tmp, &["checkout", "--", "src/b.rs"]);

        // Stale graph_index_sha emits CONTEXT_REUSE_MISS with graph_stale=true and live_lsp_eligible=true.
        write_atomic_lf(&tmp.join("docs.md"), "doc\n").unwrap();
        git_ok(&tmp, &["add", "docs.md"]);
        git_ok(&tmp, &["commit", "-m", "c1"]);
        let (stale_msg, stale_code) = cache_run(
            &tmp_str,
            "check",
            "",
            "s1",
            "src/a.rs",
            "",
            "",
            "",
            "",
            Some(&ctx1),
        )
        .unwrap();
        assert_eq!(stale_code, 2, "{stale_msg}");
        assert!(stale_msg.starts_with("CONTEXT_REUSE_MISS:"), "{stale_msg}");
        assert!(stale_msg.contains("graph_stale=true"), "{stale_msg}");
        assert!(stale_msg.contains("live_lsp_eligible=true"), "{stale_msg}");

        // R003/F02: graph_index_sha=none cache still rejects committed scope_paths change when WT == c0.
        let ctx_ng = format!("{run1_dir}/evidence/r1_nograph.ctx");
        assert_eq!(
            cache_run(
                &tmp_str,
                "record",
                &ctx_ng,
                "s1",
                "src/a.rs",
                "src/a.rs,src/b.rs",
                "none",
                &sum1,
                "",
                None
            )
            .unwrap()
            .1,
            0
        );
        let orig_b = fs::read_to_string(tmp.join("src/b.rs")).unwrap();
        write_atomic_lf(&tmp.join("src/b.rs"), "pub fn b() { let _ = 2; }\n").unwrap();
        git_ok(&tmp, &["add", "src/b.rs"]);
        git_ok(&tmp, &["commit", "-m", "c2-b"]);
        // Revert unstaged WT back to old content while HEAD has c2-b.
        write_atomic_lf(&tmp.join("src/b.rs"), &orig_b).unwrap();
        let (wt_revert_msg, wt_revert_code) = cache_run(
            &tmp_str,
            "check",
            "",
            "s1",
            "src/a.rs",
            "src/a.rs,src/b.rs",
            "",
            "",
            "",
            Some(&ctx_ng),
        )
        .unwrap();
        assert_eq!(wt_revert_code, 2, "{wt_revert_msg}");
        assert!(wt_revert_msg.contains("watched_dirty"), "{wt_revert_msg}");

        // Oversized cache file (>2 MiB) fails closed as CONTEXT_CORRUPT rather than OOMing.
        let big_ctx = format!(
            "schema=b3-context-v1\npad={}\n",
            "C".repeat((crate::guard::paths::MAX_CHECKPOINT_BYTES as usize) + 128)
        );
        write_atomic_lf(&tmp.join(&ctx_ng), &big_ctx).unwrap();
        let big_err =
            cache_run(&tmp_str, "check", &ctx_ng, "s1", "", "", "", "", "", None).unwrap_err();
        assert!(
            big_err.message.contains("CONTEXT_CORRUPT"),
            "{}",
            big_err.message
        );
    }

    #[test]
    fn v27_cache_tracks_instructions_manifests_worktree_legacy_and_selective_reuse() {
        let (repo_guard, _state_guard) = init_test_repo("v27-cache-safe-reuse");
        let repo = &repo_guard.path;
        let repo_str = repo.to_string_lossy().to_string();

        // Create repo with nested route, local AGENTS.md, and Cargo.toml manifest.
        let route_rel = "apps/web/src/app/users/[id]/page.tsx";
        write_atomic_lf(&repo.join(route_rel), "export default function Page() {}\n").unwrap();
        write_atomic_lf(&repo.join("apps/web/AGENTS.md"), "# web rules v1\n").unwrap();
        write_atomic_lf(&repo.join("Cargo.toml"), "[package]\nname = \"demo\"\n").unwrap();
        write_atomic_lf(&repo.join("docs/notes.md"), "initial\n").unwrap();
        git_ok(repo, &["add", "."]);
        git_ok(repo, &["commit", "-m", "base"]);
        let head = git_ok(repo, &["rev-parse", "HEAD"]);

        let run_id = crate::guard::runs::new_run(&repo_str, "v27-cache-unit", "", "ship").unwrap();
        let run_dir = std::path::PathBuf::from(
            crate::guard::runs::resolve_run(&repo_str, &run_id, "ship", false).unwrap(),
        );
        fs::create_dir_all(run_dir.join("ctx")).unwrap();
        let sum_path = run_dir.join("summary.md");
        write_atomic_lf(&sum_path, "# Summary\n").unwrap();
        let sum_s = sum_path.to_string_lossy().replace('\\', "/");
        let ctx_path = run_dir.join("ctx/t1.ctx");
        let ctx_s = ctx_path.to_string_lossy().replace('\\', "/");

        // 1. Record with bracketed dynamic route succeeds and is FRESH.
        let (rec_out, rec_c) = cache_run(
            &repo_str, "record", &ctx_s, "t1", route_rel, route_rel, &head, &sum_s, "", None,
        )
        .expect("record bracketed route");
        assert_eq!(rec_c, 0, "{rec_out}");

        let (ok_out, ok_c) = cache_run(
            &repo_str, "check", &ctx_s, "t1", route_rel, route_rel, &head, &sum_s, "", None,
        )
        .expect("fresh check");
        assert_eq!(ok_c, 0, "{ok_out}");
        assert!(ok_out.starts_with("CONTEXT_FRESH:"), "{ok_out}");

        // 2. Standalone check with uncovered --scope-paths -> scope_paths_mismatch.
        let (sc_out, sc_c) = cache_run(
            &repo_str,
            "check",
            &ctx_s,
            "t1",
            route_rel,
            "docs/notes.md",
            &head,
            &sum_s,
            "",
            None,
        )
        .expect("scope mismatch check");
        assert_eq!(sc_c, 2, "{sc_out}");
        assert!(sc_out.contains("scope_paths_mismatch"), "{sc_out}");

        // 3. Editing local AGENTS.md invalidates with instructions_changed.
        write_atomic_lf(&repo.join("apps/web/AGENTS.md"), "# web rules v2\n").unwrap();
        let (in_out, in_c) = cache_run(
            &repo_str, "check", &ctx_s, "t1", route_rel, route_rel, &head, &sum_s, "", None,
        )
        .expect("instr check");
        assert_eq!(in_c, 2, "{in_out}");
        assert!(in_out.contains("instructions_changed"), "{in_out}");
        write_atomic_lf(&repo.join("apps/web/AGENTS.md"), "# web rules v1\n").unwrap();

        // 4. Editing manifest (Cargo.toml) invalidates with manifest_changed.
        write_atomic_lf(&repo.join("Cargo.toml"), "[package]\nname = \"demo2\"\n").unwrap();
        let (mf_out, mf_c) = cache_run(
            &repo_str, "check", &ctx_s, "t1", route_rel, route_rel, &head, &sum_s, "", None,
        )
        .expect("manifest check");
        assert_eq!(mf_c, 2, "{mf_out}");
        assert!(mf_out.contains("manifest_changed"), "{mf_out}");
        write_atomic_lf(&repo.join("Cargo.toml"), "[package]\nname = \"demo\"\n").unwrap();

        // 5. Cross-worktree check fails closed with worktree_mismatch.
        let linked_root = TempDirGuard::new_non_git("v27-cache-linked");
        let wt2 = linked_root.path.join("wt2");
        let wt2_s = wt2.to_string_lossy().to_string();
        git_ok(repo, &["worktree", "add", "-q", "-b", "wt2-branch", &wt2_s]);
        let (wt_out, wt_c) = cache_run(
            &wt2_s, "check", &ctx_s, "t1", route_rel, route_rel, &head, &sum_s, "", None,
        )
        .expect("cross-worktree check");
        assert_eq!(wt_c, 2, "{wt_out}");
        assert!(wt_out.contains("worktree_mismatch"), "{wt_out}");
        let _ = git_ok(repo, &["worktree", "remove", "--force", &wt2_s]);

        // 6. Selective reuse: unrelated commit makes graph_index stale while anchors & summary remain reusable.
        write_atomic_lf(&repo.join("docs/notes.md"), "unrelated commit\n").unwrap();
        git_ok(repo, &["add", "docs/notes.md"]);
        git_ok(repo, &["commit", "-m", "unrelated"]);
        let (ru_out, ru_c) = cache_run(
            &repo_str,
            "check",
            "",
            "t1",
            route_rel,
            route_rel,
            "",
            "",
            "",
            Some(&ctx_s),
        )
        .expect("selective reuse");
        assert_eq!(ru_c, 2, "{ru_out}");
        assert!(ru_out.starts_with("CONTEXT_REUSE_MISS:"), "{ru_out}");
        assert!(
            ru_out.contains("reusable_components=anchors,summary"),
            "expected reusable_components=anchors,summary, got: {ru_out}"
        );

        // 6b. F2/SEC-04: scope_mismatch must yield reusable_components=none, and watched_dirty must not mark summary reusable.
        let (sm_out, sm_c) = cache_run(
            &repo_str,
            "check",
            "",
            "other_scope",
            route_rel,
            route_rel,
            "",
            "",
            "",
            Some(&ctx_s),
        )
        .expect("scope mismatch reuse");
        assert_eq!(sm_c, 2, "{sm_out}");
        assert!(
            sm_out.contains("reusable_components=none"),
            "scope_mismatch must not claim reusable components: {sm_out}"
        );
        write_atomic_lf(
            &repo.join(route_rel),
            "export default function Page() { return 1; }\n",
        )
        .unwrap();
        let (wd_out, wd_c) = cache_run(
            &repo_str,
            "check",
            "",
            "t1",
            route_rel,
            route_rel,
            "",
            "",
            "",
            Some(&ctx_s),
        )
        .expect("watched dirty reuse");
        assert_eq!(wd_c, 2, "{wd_out}");
        assert!(
            wd_out.contains("reusable_components=none"),
            "watched_dirty must not claim summary/anchors reusable: {wd_out}"
        );
        git_ok(repo, &["checkout", "--", route_rel]);

        // 7. Legacy 11-key b3-context-v1 file (no optional keys) still validates FRESH.
        let legacy_path = run_dir.join("ctx/legacy.ctx");
        let legacy_s = legacy_path.to_string_lossy().replace('\\', "/");
        let raw_new = fs::read_to_string(&ctx_path).unwrap();
        let legacy_body: String = raw_new
            .lines()
            .filter(|l| {
                !l.starts_with("worktree_id=")
                    && !l.starts_with("instructions_hash=")
                    && !l.starts_with("manifest_hash=")
                    && !l.starts_with("graph_index_sha=")
            })
            .chain(std::iter::once("graph_index_sha=none"))
            .map(|l| format!("{l}\n"))
            .collect();
        write_atomic_lf(&legacy_path, &legacy_body).unwrap();
        let (leg_out, leg_c) = cache_run(
            &repo_str, "check", &legacy_s, "t1", route_rel, route_rel, "", &sum_s, "", None,
        )
        .expect("legacy check");
        assert_eq!(leg_c, 0, "{leg_out}");
        assert!(leg_out.starts_with("CONTEXT_FRESH:"), "{leg_out}");

        // 8. F02: cache recorded with scope_paths=none must reject explicit --scope-paths in
        //    standalone check (aligned with --reuse-from), while remaining FRESH without --scope-paths.
        let noscope_path = run_dir.join("ctx/noscope.ctx");
        let noscope_s = noscope_path.to_string_lossy().replace('\\', "/");
        let cur_head = git_ok(repo, &["rev-parse", "HEAD"]);
        let (ns_rec_out, ns_rec_c) = cache_run(
            &repo_str,
            "record",
            &noscope_s,
            "t_noscope",
            route_rel,
            "",
            &cur_head,
            &sum_s,
            "",
            None,
        )
        .expect("record noscope");
        assert_eq!(ns_rec_c, 0, "{ns_rec_out}");
        let (ns_ok_out, ns_ok_c) = cache_run(
            &repo_str,
            "check",
            &noscope_s,
            "t_noscope",
            route_rel,
            "",
            &cur_head,
            &sum_s,
            "",
            None,
        )
        .expect("noscope without explicit scope_paths");
        assert_eq!(ns_ok_c, 0, "{ns_ok_out}");
        assert!(ns_ok_out.starts_with("CONTEXT_FRESH:"), "{ns_ok_out}");
        let (ns_mis_out, ns_mis_c) = cache_run(
            &repo_str,
            "check",
            &noscope_s,
            "t_noscope",
            route_rel,
            route_rel,
            &cur_head,
            &sum_s,
            "",
            None,
        )
        .expect("noscope with explicit scope_paths");
        assert_eq!(ns_mis_c, 2, "{ns_mis_out}");
        assert!(
            ns_mis_out.contains("scope_paths_mismatch"),
            "standalone check must reject unproven scope coverage: {ns_mis_out}"
        );

        // 9. F02: multi-candidate --reuse-from identifies the exact source for each reusable component.
        let sum_a = run_dir.join("summary_a.md");
        let sum_b = run_dir.join("summary_b.md");
        write_atomic_lf(&sum_a, "# Summary A\n").unwrap();
        write_atomic_lf(&sum_b, "# Summary B\n").unwrap();
        let sum_a_s = sum_a.to_string_lossy().replace('\\', "/");
        let sum_b_s = sum_b.to_string_lossy().replace('\\', "/");
        let cand_a = run_dir.join("ctx/cand_a.ctx");
        let cand_b = run_dir.join("ctx/cand_b.ctx");
        let cand_a_s = cand_a.to_string_lossy().replace('\\', "/");
        let cand_b_s = cand_b.to_string_lossy().replace('\\', "/");
        // Record cand_a with anchors + summary_a; record cand_b with no anchors + summary_b.
        let (_, ca_c) = cache_run(
            &repo_str, "record", &cand_a_s, "t_multi", route_rel, route_rel, &cur_head, &sum_a_s,
            "", None,
        )
        .unwrap();
        assert_eq!(ca_c, 0);
        let (_, cb_c) = cache_run(
            &repo_str, "record", &cand_b_s, "t_multi", "", route_rel, &cur_head, &sum_b_s, "", None,
        )
        .unwrap();
        assert_eq!(cb_c, 0);
        // Mutate summary_a (so cand_a has fresh anchors, stale summary) and advance HEAD on unrelated file
        // (so cand_b has stale graph_index, fresh summary, no anchors).
        write_atomic_lf(&sum_a, "# Summary A mutated\n").unwrap();
        write_atomic_lf(&repo.join("docs/notes.md"), "multi-candidate commit\n").unwrap();
        git_ok(repo, &["add", "docs/notes.md"]);
        git_ok(repo, &["commit", "-m", "multi-candidate"]);
        let multi_csv = format!("{cand_a_s},{cand_b_s}");
        let (mc_out, mc_c) = cache_run(
            &repo_str,
            "check",
            "",
            "t_multi",
            "",
            route_rel,
            "",
            "",
            "",
            Some(&multi_csv),
        )
        .expect("multi-candidate selective reuse");
        assert_eq!(mc_c, 2, "{mc_out}");
        assert!(
            mc_out.contains("reusable_components=anchors,summary"),
            "expected reusable_components=anchors,summary: {mc_out}"
        );
        assert!(
            mc_out.contains(&format!(
                "reusable_sources=anchors:{cand_a_s},summary:{cand_b_s}"
            )),
            "expected per-component source attribution in reusable_sources: {mc_out}"
        );
    }
}
