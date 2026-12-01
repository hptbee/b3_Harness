use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::error::{fail, B3Error};
use crate::fs::{
    has_control_chars, is_hex64_lower, is_reparse_or_symlink, normalize_repo_root, sha256_file_hex,
    sort_ordinal, test_checkpoint_path, test_contained_repo_path, test_path_match,
    test_secret_path, valid_timestamp_utc, write_atomic_lf,
};
use crate::git::{
    collect_dirty_paths_z, is_hex40, merge_base_is_ancestor, run_git, test_git_mid_operation,
    try_rev_parse_commit,
};
use crate::guard::runs::{
    check_run_write_target, resolve_artifact_path, ArtifactPurpose, RunWriteAccess,
};
use crate::guard::verify::{
    format_utc_iso8601_now, get_tree_fingerprint, hash_tree_fingerprint_maps, TreeFingerprintMaps,
};

#[derive(Debug, Clone)]
pub(crate) struct ContextCacheInspection {
    pub scope_id: String,
    pub status: &'static str, // "FRESH" | "STALE" | "MISSING" | "CORRUPT" | "ERROR"
    pub anchor_status: &'static str,
    pub graph_index_status: &'static str,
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
    graph_index_sha: String,
    summary_ref: String,
    summary_sha256: String,
    summary_full: Option<PathBuf>,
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
            || tok.contains('[')
            || tok.contains(']')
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

fn ignore_overlaps_paths(ign_paths: &[String], target_paths: &[String]) -> bool {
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
            if p == ign || p.starts_with(&format!("{ign}/")) || ign.starts_with(&format!("{p}/")) {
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
    sha256_file_hex(path).map_err(|_| fail("CONTEXT_ERROR: sha256 computation failed", 1))
}

fn parse_context_cache_file(
    repo_root: &Path,
    cache_rel: &str,
    cache_full: &Path,
) -> Result<ParsedContextCache, (&'static str, String)> {
    if !cache_full.is_file() {
        return Err(("MISSING", format!("CONTEXT_MISSING: {cache_rel}")));
    }
    if is_reparse_or_symlink(cache_full) {
        return Err(("CORRUPT", "CONTEXT_CORRUPT: invalid cache_path".to_string()));
    }

    let raw_bytes = std::fs::read(cache_full)
        .map_err(|_| ("MISSING", format!("CONTEXT_MISSING: {cache_rel}")))?;
    let raw_text = std::str::from_utf8(&raw_bytes).map_err(|_| {
        (
            "CORRUPT",
            "CONTEXT_CORRUPT: invalid utf8 encoding".to_string(),
        )
    })?;
    if raw_text
        .bytes()
        .any(|b| b != b'\n' && (b < 0x20 || b == 0x7F))
    {
        return Err((
            "CORRUPT",
            "CONTEXT_CORRUPT: control character or CRLF in cache".to_string(),
        ));
    }

    const ALLOWED_KEYS: &[&str] = &[
        "schema",
        "scope_id",
        "head_sha",
        "anchor_paths",
        "anchor_hash",
        "graph_index_sha",
        "summary_ref",
        "summary_sha256",
        "timestamp_utc",
    ];
    let mut kv: HashMap<&str, &str> = HashMap::new();
    if !raw_text.is_empty() {
        let body_text = raw_text.strip_suffix('\n').unwrap_or(raw_text);
        for raw_line in body_text.split('\n') {
            let Some(eq_idx) = raw_line.find('=') else {
                return Err(("CORRUPT", "CONTEXT_CORRUPT: malformed line".to_string()));
            };
            if eq_idx < 1 {
                return Err(("CORRUPT", "CONTEXT_CORRUPT: malformed line".to_string()));
            }
            let k = &raw_line[..eq_idx];
            let v = &raw_line[eq_idx + 1..];
            let Some(&known_k) = ALLOWED_KEYS.iter().find(|&&ak| ak == k) else {
                return Err(("CORRUPT", format!("CONTEXT_CORRUPT: unknown field '{k}'")));
            };
            if kv.contains_key(known_k) {
                return Err(("CORRUPT", format!("CONTEXT_CORRUPT: duplicate field '{k}'")));
            }
            if v.is_empty() {
                return Err(("CORRUPT", format!("CONTEXT_CORRUPT: empty field '{k}'")));
            }
            kv.insert(known_k, v);
        }
    }
    for &req_key in ALLOWED_KEYS {
        if !kv.contains_key(req_key) {
            return Err((
                "CORRUPT",
                format!("CONTEXT_CORRUPT: missing field '{req_key}'"),
            ));
        }
    }

    if kv["schema"] != "b3-context-v1" {
        return Err(("CORRUPT", "CONTEXT_CORRUPT: invalid schema".to_string()));
    }
    if !is_valid_context_scope_id(kv["scope_id"]) {
        return Err(("CORRUPT", "CONTEXT_CORRUPT: invalid scope_id".to_string()));
    }
    if !is_hex40(kv["head_sha"]) {
        return Err(("CORRUPT", "CONTEXT_CORRUPT: invalid head_sha".to_string()));
    }

    let mut rec_anchor_arr = Vec::new();
    let mut rec_anchor_csv = "none".to_string();
    if kv["anchor_paths"] == "none" {
        if kv["anchor_hash"] != "none" {
            return Err((
                "CORRUPT",
                "CONTEXT_CORRUPT: invalid anchor_hash".to_string(),
            ));
        }
    } else {
        if !is_hex40(kv["anchor_hash"]) {
            return Err((
                "CORRUPT",
                "CONTEXT_CORRUPT: invalid anchor_hash".to_string(),
            ));
        }
        let rec_parsed =
            split_strict_paths(repo_root, kv["anchor_paths"], false, true).map_err(|_| {
                (
                    "CORRUPT",
                    "CONTEXT_CORRUPT: invalid anchor_paths".to_string(),
                )
            })?;
        if rec_parsed.is_empty() {
            return Err((
                "CORRUPT",
                "CONTEXT_CORRUPT: invalid anchor_paths".to_string(),
            ));
        }
        rec_anchor_arr = rec_parsed;
        rec_anchor_csv = rec_anchor_arr.join(",");
    }

    if kv["graph_index_sha"] != "none" && !is_hex40(kv["graph_index_sha"]) {
        return Err((
            "CORRUPT",
            "CONTEXT_CORRUPT: invalid graph_index_sha".to_string(),
        ));
    }
    if kv["anchor_paths"] == "none" && kv["graph_index_sha"] == "none" {
        return Err((
            "CORRUPT",
            "CONTEXT_CORRUPT: empty cache (anchor_paths or graph_index_sha required)".to_string(),
        ));
    }

    let mut rec_sum_full: Option<PathBuf> = None;
    if kv["summary_ref"] == "none" {
        if kv["summary_sha256"] != "none" {
            return Err((
                "CORRUPT",
                "CONTEXT_CORRUPT: invalid summary_sha256".to_string(),
            ));
        }
    } else {
        if !is_hex64_lower(kv["summary_sha256"]) {
            return Err((
                "CORRUPT",
                "CONTEXT_CORRUPT: invalid summary_sha256".to_string(),
            ));
        }
        let CheckpointFileStatus::Ok { full, .. } =
            check_checkpoint_file_path(repo_root, kv["summary_ref"], ArtifactPurpose::RunArtifact)
        else {
            return Err((
                "CORRUPT",
                "CONTEXT_CORRUPT: missing or invalid summary_ref".to_string(),
            ));
        };
        rec_sum_full = Some(full);
    }

    if !valid_timestamp_utc(kv["timestamp_utc"]) {
        return Err((
            "CORRUPT",
            "CONTEXT_CORRUPT: invalid timestamp_utc".to_string(),
        ));
    }

    Ok(ParsedContextCache {
        scope_id: kv["scope_id"].to_string(),
        head_sha: kv["head_sha"].to_string(),
        anchor_paths_raw: kv["anchor_paths"].to_string(),
        anchor_arr: rec_anchor_arr,
        anchor_csv: rec_anchor_csv,
        anchor_hash: kv["anchor_hash"].to_string(),
        graph_index_sha: kv["graph_index_sha"].to_string(),
        summary_ref: kv["summary_ref"].to_string(),
        summary_sha256: kv["summary_sha256"].to_string(),
        summary_full: rec_sum_full,
    })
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
    let early = |_path: String, status: &'static str, detail: String| ContextCacheInspection {
        scope_id: String::new(),
        status,
        anchor_status: "",
        graph_index_status: "",
        reasons: Vec::new(),
        detail,
    };

    if has_control_chars(cache_path) {
        return early(
            cache_path.trim().to_string(),
            "ERROR",
            "CONTEXT_ERROR: control characters not allowed".to_string(),
        );
    }

    let (cache_rel, cache_full) =
        match check_checkpoint_file_path(repo_root, cache_path, ArtifactPurpose::ContextCache) {
            CheckpointFileStatus::Invalid => {
                return early(
                    cache_path.trim().to_string(),
                    "ERROR",
                    "CONTEXT_ERROR: invalid cache_path".to_string(),
                )
            }
            CheckpointFileStatus::SymlinkOrDir => {
                return early(
                    cache_path.trim().to_string(),
                    "CORRUPT",
                    "CONTEXT_CORRUPT: invalid cache_path".to_string(),
                )
            }
            CheckpointFileStatus::Ok { rel, full } => (rel, full),
        };

    let parsed = match parse_context_cache_file(repo_root, &cache_rel, &cache_full) {
        Ok(p) => p,
        Err((status, detail)) => return early(cache_rel, status, detail),
    };

    let make_parsed_err = |status: &'static str, detail: String| ContextCacheInspection {
        scope_id: parsed.scope_id.clone(),
        status,
        anchor_status: "",
        graph_index_status: "",
        reasons: Vec::new(),
        detail,
    };

    if ignore_overlaps_paths(ign_paths, &parsed.anchor_arr) {
        return make_parsed_err("ERROR", "CONTEXT_ERROR: invalid ignore path".to_string());
    }

    let mut reasons: Vec<String> = Vec::new();
    let head_is_anc = if parsed.head_sha == live_head {
        true
    } else {
        let key = (parsed.head_sha.clone(), live_head.to_string());
        if let Some(&cached) = ancestry_cache.get(&key) {
            cached
        } else {
            match merge_base_is_ancestor(repo_root, &parsed.head_sha, live_head, "CONTEXT_ERROR") {
                Ok(v) => {
                    ancestry_cache.insert(key, v);
                    v
                }
                Err(_) => false,
            }
        }
    };
    if !head_is_anc {
        reasons.push("head_diverged".to_string());
    }

    if !parsed.anchor_arr.is_empty() {
        match hash_tree_fingerprint_maps(
            repo_root,
            &parsed.anchor_csv,
            wt_maps,
            Some(&parsed.anchor_arr),
        ) {
            Ok(live_anchor_hash) => {
                if live_anchor_hash != parsed.anchor_hash {
                    reasons.push("anchor_changed".to_string());
                }
            }
            Err(e) => return make_parsed_err("ERROR", e.message),
        }
    }

    if parsed.summary_ref != "none" {
        let Some(sum_full) = parsed.summary_full.as_ref() else {
            return make_parsed_err(
                "CORRUPT",
                "CONTEXT_CORRUPT: missing or invalid summary_ref".to_string(),
            );
        };
        if !sum_full.is_file() || is_reparse_or_symlink(sum_full) {
            return make_parsed_err(
                "CORRUPT",
                "CONTEXT_CORRUPT: missing or invalid summary_ref".to_string(),
            );
        }
        match sha256_file_for_context(sum_full) {
            Ok(live_sum_sha) => {
                if live_sum_sha != parsed.summary_sha256 {
                    reasons.push("summary_changed".to_string());
                }
            }
            Err(e) => return make_parsed_err("ERROR", e.message),
        }
    }

    let graph_index_status = if parsed.graph_index_sha != "none" {
        let rec_fresh = parsed.graph_index_sha == live_head
            && !wt_maps
                .dirty_all
                .iter()
                .chain(wt_maps.untracked_all.iter())
                .any(|p| !p.is_empty() && !is_ignored_cache_path(p, ign_paths));
        if !rec_fresh {
            reasons.push("graph_index_stale".to_string());
            "STALE"
        } else {
            "FRESH"
        }
    } else {
        "NOT_RECORDED"
    };

    let anchor_status = if parsed.anchor_paths_raw == "none" {
        "NOT_RECORDED"
    } else if reasons.iter().any(|r| {
        matches!(
            r.as_str(),
            "head_diverged" | "anchor_scope_changed" | "anchor_changed"
        )
    }) {
        "STALE"
    } else {
        "FRESH"
    };

    if !reasons.is_empty() {
        let reason_csv = reasons.join(",");
        let detail = format!(
            "CONTEXT_STALE: scope={} reasons={reason_csv} anchor_status={anchor_status} graph_index={graph_index_status} live_lsp_eligible=true",
            parsed.scope_id
        );
        return ContextCacheInspection {
            scope_id: parsed.scope_id,
            status: "STALE",
            anchor_status,
            graph_index_status,
            reasons,
            detail,
        };
    }

    let detail = format!(
        "CONTEXT_FRESH: scope={} head={live_head} anchor_status={anchor_status} graph_index={graph_index_status} live_lsp_eligible=true",
        parsed.scope_id
    );
    ContextCacheInspection {
        scope_id: parsed.scope_id,
        status: "FRESH",
        anchor_status,
        graph_index_status,
        reasons,
        detail,
    }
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
) -> Result<(String, i32), B3Error> {
    for raw_arg in [
        action,
        cache_path,
        scope_id,
        anchor_paths,
        scope_paths,
        graph_index_sha,
        summary_ref,
        ignore_dirty_paths,
    ] {
        if has_control_chars(raw_arg) {
            return Err(fail("CONTEXT_ERROR: control characters not allowed", 1));
        }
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

    if act == "record" {
        let CheckpointFileStatus::Ok {
            rel: cache_rel,
            full: cache_full,
        } = cache_spec
        else {
            return Err(fail("CONTEXT_ERROR: invalid cache_path", 1));
        };
        check_run_write_target(&repo_root, &cache_full, RunWriteAccess::OwnerOnly)?;
        let scope_val = scope_id.trim();
        if !is_valid_context_scope_id(scope_val) {
            return Err(fail("CONTEXT_ERROR: invalid scope_id", 1));
        }

        let anc_arr = split_strict_paths(&repo_root, anchor_paths, true, true)
            .map_err(|bad| fail(format!("CONTEXT_ERROR: invalid path {bad}"), 1))?;
        let rec_scope_arr = split_strict_paths(&repo_root, scope_paths, true, true)
            .map_err(|bad| fail(format!("CONTEXT_ERROR: invalid path {bad}"), 1))?;
        let ign_arr = split_strict_paths(&repo_root, ignore_dirty_paths, true, false)
            .map_err(|_| fail("CONTEXT_ERROR: invalid ignore path", 1))?;
        if ignore_overlaps_paths(&ign_arr, &anc_arr)
            || ignore_overlaps_paths(&ign_arr, &rec_scope_arr)
        {
            return Err(fail("CONTEXT_ERROR: invalid ignore path", 1));
        }

        let graph_trim = graph_index_sha.trim();
        let graph_val = if !graph_trim.is_empty() && graph_trim != "none" {
            resolve_strict_commit_sha(&repo_root, graph_trim)?
                .ok_or_else(|| fail("CONTEXT_ERROR: invalid graph_index_sha", 1))?
        } else {
            "none".to_string()
        };

        if anc_arr.is_empty() && graph_val == "none" {
            return Err(fail(
                "CONTEXT_ERROR: empty cache (anchor_paths or graph_index_sha required)",
                1,
            ));
        }

        let sum_trim = summary_ref.trim();
        let (sum_ref_val, sum_sha_val) = if !sum_trim.is_empty() && sum_trim != "none" {
            let CheckpointFileStatus::Ok { rel, full } =
                check_checkpoint_file_path(&repo_root, sum_trim, ArtifactPurpose::RunArtifact)
            else {
                return Err(fail("CONTEXT_ERROR: invalid summary_ref", 1));
            };
            if !full.is_file() || is_reparse_or_symlink(&full) {
                return Err(fail("CONTEXT_ERROR: missing summary_ref", 1));
            }
            let sha = sha256_file_for_context(&full)?;
            (rel, sha)
        } else {
            ("none".to_string(), "none".to_string())
        };

        let (anchor_paths_val, anchor_hash_val) = if !anc_arr.is_empty() {
            let fp = get_tree_fingerprint(&repo_root, &anc_arr, &ign_arr, "")?;
            (anc_arr.join(","), fp.tree_hash)
        } else {
            ("none".to_string(), "none".to_string())
        };

        let ts_utc = format_utc_iso8601_now();
        let body = [
            "schema=b3-context-v1".to_string(),
            format!("scope_id={scope_val}"),
            format!("head_sha={live_head_sha}"),
            format!("anchor_paths={anchor_paths_val}"),
            format!("anchor_hash={anchor_hash_val}"),
            format!("graph_index_sha={graph_val}"),
            format!("summary_ref={sum_ref_val}"),
            format!("summary_sha256={sum_sha_val}"),
            format!("timestamp_utc={ts_utc}"),
        ]
        .join("\n")
            + "\n";
        write_atomic_lf(&cache_full, &body)?;
        return Ok((
            format!(
                "CONTEXT_RECORDED: {cache_rel} scope={scope_val} head={live_head_sha} anchor_hash={anchor_hash_val} graph_index_sha={graph_val}"
            ),
            0,
        ));
    }

    // check
    let (cache_rel, cache_full) = match cache_spec {
        CheckpointFileStatus::Invalid => return Err(fail("CONTEXT_ERROR: invalid cache_path", 1)),
        CheckpointFileStatus::SymlinkOrDir => {
            return Err(fail("CONTEXT_CORRUPT: invalid cache_path", 1))
        }
        CheckpointFileStatus::Ok { rel, full } => (rel, full),
    };

    let caller_scope = scope_id.trim();
    if !caller_scope.is_empty() && !is_valid_context_scope_id(caller_scope) {
        return Err(fail("CONTEXT_ERROR: invalid scope_id", 1));
    }

    let mut has_caller_anchor = false;
    let mut caller_anchor_arr = Vec::new();
    let mut caller_anchor_csv = "none".to_string();
    if !anchor_paths.trim().is_empty() {
        has_caller_anchor = true;
        caller_anchor_arr = split_strict_paths(&repo_root, anchor_paths, true, true)
            .map_err(|bad| fail(format!("CONTEXT_ERROR: invalid path {bad}"), 1))?;
        if !caller_anchor_arr.is_empty() {
            caller_anchor_csv = caller_anchor_arr.join(",");
        }
    }

    let scope_arr = split_strict_paths(&repo_root, scope_paths, true, true)
        .map_err(|bad| fail(format!("CONTEXT_ERROR: invalid path {bad}"), 1))?;
    let ign_arr = split_strict_paths(&repo_root, ignore_dirty_paths, true, false)
        .map_err(|_| fail("CONTEXT_ERROR: invalid ignore path", 1))?;

    let mut has_caller_graph = false;
    let mut caller_graph_val = "none".to_string();
    let caller_graph_trim = graph_index_sha.trim();
    if !caller_graph_trim.is_empty() {
        has_caller_graph = true;
        if caller_graph_trim != "none" {
            caller_graph_val = resolve_strict_commit_sha(&repo_root, caller_graph_trim)?
                .ok_or_else(|| fail("CONTEXT_ERROR: invalid graph_index_sha", 1))?;
        }
    }

    let mut has_caller_summary = false;
    let mut caller_summary_val = "none".to_string();
    let sum_raw_trim = summary_ref.trim();
    if !sum_raw_trim.is_empty() {
        has_caller_summary = true;
        if sum_raw_trim != "none" {
            let CheckpointFileStatus::Ok { rel, .. } =
                check_checkpoint_file_path(&repo_root, sum_raw_trim, ArtifactPurpose::RunArtifact)
            else {
                return Err(fail("CONTEXT_ERROR: invalid summary_ref", 1));
            };
            caller_summary_val = rel;
        }
    }

    if (has_caller_anchor && ignore_overlaps_paths(&ign_arr, &caller_anchor_arr))
        || ignore_overlaps_paths(&ign_arr, &scope_arr)
    {
        return Err(fail("CONTEXT_ERROR: invalid ignore path", 1));
    }

    let parsed = parse_context_cache_file(&repo_root, &cache_rel, &cache_full)
        .map_err(|(_, msg)| fail(msg, 1))?;

    if !caller_scope.is_empty() && caller_scope != parsed.scope_id {
        return Err(fail(
            format!(
                "CONTEXT_MISMATCH: scope_id expected={caller_scope} got={}",
                parsed.scope_id
            ),
            1,
        ));
    }
    if has_caller_summary && caller_summary_val != parsed.summary_ref {
        return Err(fail(
            format!(
                "CONTEXT_MISMATCH: summary_ref expected={caller_summary_val} got={}",
                parsed.summary_ref
            ),
            1,
        ));
    }
    if ignore_overlaps_paths(&ign_arr, &parsed.anchor_arr) {
        return Err(fail("CONTEXT_ERROR: invalid ignore path", 1));
    }

    let mut reasons = Vec::new();
    if !merge_base_is_ancestor(
        &repo_root,
        &parsed.head_sha,
        &live_head_sha,
        "CONTEXT_ERROR",
    )
    .unwrap_or(false)
    {
        reasons.push("head_diverged");
    }
    if has_caller_anchor && caller_anchor_csv != parsed.anchor_csv {
        reasons.push("anchor_scope_changed");
    }
    if !parsed.anchor_arr.is_empty() {
        let live_fp = get_tree_fingerprint(&repo_root, &parsed.anchor_arr, &ign_arr, "")?;
        if live_fp.tree_hash != parsed.anchor_hash {
            reasons.push("anchor_changed");
        }
    }
    if parsed.summary_ref != "none" {
        let Some(sum_full) = parsed.summary_full.as_ref() else {
            return Err(fail("CONTEXT_CORRUPT: missing or invalid summary_ref", 1));
        };
        if !sum_full.is_file() || is_reparse_or_symlink(sum_full) {
            return Err(fail("CONTEXT_CORRUPT: missing or invalid summary_ref", 1));
        }
        let live_sum_sha = sha256_file_for_context(sum_full)?;
        if live_sum_sha != parsed.summary_sha256 {
            reasons.push("summary_changed");
        }
    }

    let rec_graph_sha = parsed.graph_index_sha.as_str();
    let graph_index_status =
        if rec_graph_sha != "none" || (has_caller_graph && caller_graph_val != "none") {
            let probe_paths = if !scope_arr.is_empty() {
                let mut raw = Vec::new();
                raw.extend(parsed.anchor_arr.iter().cloned());
                if has_caller_anchor {
                    raw.extend(caller_anchor_arr.iter().cloned());
                }
                raw.extend(scope_arr);
                sort_ordinal(raw, false)
            } else {
                Vec::new()
            };
            if rec_graph_sha != "none" {
                let graph_mismatch = has_caller_graph && caller_graph_val != rec_graph_sha;
                let rec_fresh = test_graph_index_fresh(
                    &repo_root,
                    rec_graph_sha,
                    &live_head_sha,
                    &probe_paths,
                    &ign_arr,
                )?;
                if graph_mismatch {
                    reasons.push("graph_index_mismatch");
                }
                if !rec_fresh {
                    reasons.push("graph_index_stale");
                }
                if graph_mismatch || !rec_fresh {
                    "STALE"
                } else {
                    "FRESH"
                }
            } else {
                reasons.push("graph_index_mismatch");
                if !test_graph_index_fresh(
                    &repo_root,
                    &caller_graph_val,
                    &live_head_sha,
                    &probe_paths,
                    &ign_arr,
                )? {
                    reasons.push("graph_index_stale");
                }
                "STALE"
            }
        } else {
            "NOT_RECORDED"
        };

    let anchor_status = if parsed.anchor_paths_raw == "none" {
        "NOT_RECORDED"
    } else if reasons.iter().any(|&r| {
        matches!(
            r,
            "head_diverged" | "anchor_scope_changed" | "anchor_changed"
        )
    }) {
        "STALE"
    } else {
        "FRESH"
    };

    if !reasons.is_empty() {
        let reason_csv = reasons.join(",");
        return Ok((
            format!(
                "CONTEXT_STALE: scope={} reasons={reason_csv} anchor_status={anchor_status} graph_index={graph_index_status} live_lsp_eligible=true",
                parsed.scope_id
            ),
            2,
        ));
    }

    Ok((
        format!(
            "CONTEXT_FRESH: scope={} head={live_head_sha} anchor_status={anchor_status} graph_index={graph_index_status} live_lsp_eligible=true",
            parsed.scope_id
        ),
        0,
    ))
}

#[cfg(test)]
mod tests {
    use super::{inspect_context_cache_with_maps, run as cache_run};
    use crate::fs::write_atomic_lf;
    use crate::git::run_git;
    use crate::guard::runs::{new_run, resolve_run};
    use crate::guard::verify::collect_tree_fingerprint_maps;
    use std::collections::HashMap;
    use std::fs;

    #[test]
    fn context_cache_inspection_with_maps_matches_standalone() {
        let tmp = std::env::temp_dir().join(format!(
            "b3-cache-maps-{}-{}",
            std::process::id(),
            crate::fs::next_tmp_suffix()
        ));
        let state_dir = std::env::temp_dir().join(format!(
            "b3-cache-state-{}-{}",
            std::process::id(),
            crate::fs::next_tmp_suffix()
        ));
        let _ = fs::remove_dir_all(&tmp);
        let _ = fs::remove_dir_all(&state_dir);
        fs::create_dir_all(tmp.join("src")).unwrap();
        fs::create_dir_all(&state_dir).unwrap();
        let no_env: [(&str, &str); 0] = [];
        let git_ok = |args: &[&str]| {
            let r = run_git(&tmp, args, &no_env, None).unwrap();
            assert_eq!(r.exit_code, 0);
            String::from_utf8_lossy(&r.stdout).trim().to_string()
        };
        git_ok(&["init"]);
        git_ok(&["config", "user.email", "t@example.com"]);
        git_ok(&["config", "user.name", "Test"]);
        write_atomic_lf(&tmp.join("src/a.rs"), "pub fn a() {}\n").unwrap();
        git_ok(&["add", "src/a.rs"]);
        git_ok(&["commit", "-m", "c0"]);
        let c0 = git_ok(&["rev-parse", "HEAD"]);

        struct StateDirGuard {
            prev: Option<std::ffi::OsString>,
        }
        impl Drop for StateDirGuard {
            fn drop(&mut self) {
                match self.prev.take() {
                    Some(prev) => std::env::set_var("B3_STATE_DIR", prev),
                    None => std::env::remove_var("B3_STATE_DIR"),
                }
            }
        }
        let _env_lock = crate::hook::HOOK_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let _state_guard = StateDirGuard {
            prev: std::env::var_os("B3_STATE_DIR"),
        };
        std::env::set_var("B3_STATE_DIR", &state_dir);

        let tmp_str = tmp.to_string_lossy().into_owned();
        let run_id = new_run(&tmp_str, "ctxmaps", "20261201-0004", "ship").unwrap();
        let run_dir = resolve_run(&tmp_str, &run_id, "ship", false).unwrap();
        let ctx_path = format!("{run_dir}/evidence/test.ctx");

        assert_eq!(
            cache_run(&tmp_str, "record", &ctx_path, "s1", "src/a.rs", "", &c0, "none", "")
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
            cache_run(&tmp_str, "check", &ctx_path, "", "", "", "", "", "").unwrap();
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
            cache_run(&tmp_str, "check", &ctx_path, "", "", "", "", "", "").unwrap();
        assert_eq!(run_code2, 2);
        assert_eq!(stale_graph.detail, run_msg2);

        drop(_state_guard);
        drop(_env_lock);
        let _ = fs::remove_dir_all(&tmp);
        let _ = fs::remove_dir_all(&state_dir);
    }
}
