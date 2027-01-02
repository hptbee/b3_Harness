use std::collections::{HashMap, HashSet};
use std::path::Path;

use crate::config::{resolve_config, ReviewSizingConfig};
use crate::error::{fail, B3Error};
use crate::fs::{
    normalize_path_value, normalize_repo_root, read_non_binary_file, sort_ordinal,
    split_path_csv_checked, test_checkpoint_path, test_code_path, test_noise_file, test_path_match,
    test_secret_path, test_test_path,
};
use crate::git::{
    assert_valid_git_rev, git_err_detail, new_working_tree_oid, resolve_scope_target_and_base,
    run_git, run_git_paths_z, GitZMode,
};

pub(crate) fn risk_tier_rank(raw: &str) -> Option<u8> {
    match raw.trim().to_ascii_uppercase().as_str() {
        "LOW" => Some(1),
        "MEDIUM" => Some(2),
        "HIGH" => Some(3),
        "CRITICAL" => Some(4),
        _ => None,
    }
}

pub(crate) fn normalize_size_class(raw: &str) -> Option<&'static str> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    match trimmed.to_ascii_uppercase().as_str() {
        "XS" => Some("XS"),
        "S" => Some("S"),
        "M" => Some("M"),
        "L" => Some("L"),
        "XL" => Some("XL"),
        "XXL" => Some("XXL"),
        "NOISE_ONLY" => Some("NOISE_ONLY"),
        "CLEAN_AFTER_FIX" => Some("CLEAN_AFTER_FIX"),
        _ => None,
    }
}

pub fn get_tshirt_size_with_thresholds(
    files_count: usize,
    lines_count: usize,
    sizing: &ReviewSizingConfig,
) -> &'static str {
    if files_count == 0 {
        return "NOISE_ONLY";
    }
    if files_count <= sizing.xs_max_files && lines_count <= sizing.xs_max_loc {
        return "XS";
    }
    if files_count <= sizing.s_max_files && lines_count <= sizing.s_max_loc {
        return "S";
    }
    if files_count <= sizing.m_max_files && lines_count <= sizing.m_max_loc {
        return "M";
    }
    if files_count <= sizing.l_max_files && lines_count <= sizing.l_max_loc {
        return "L";
    }
    if files_count <= sizing.xl_max_files && lines_count <= sizing.xl_max_loc {
        return "XL";
    }
    "XXL"
}

pub fn test_doc_or_asset_path(path_val: &str) -> bool {
    let low = path_val.to_ascii_lowercase();
    let has_eval_dir = low == "evals" || low.starts_with("evals/") || low.contains("/evals/");
    if has_eval_dir && (low.ends_with(".yml") || low.ends_with(".yaml")) {
        return true;
    }
    matches!(
        Path::new(&low).extension().and_then(|e| e.to_str()),
        Some(
            "md" | "mdx"
                | "txt"
                | "rst"
                | "adoc"
                | "png"
                | "jpg"
                | "jpeg"
                | "gif"
                | "svg"
                | "ico"
                | "woff"
                | "woff2"
                | "ttf"
                | "eot"
                | "pdf"
        )
    )
}

pub fn test_generated_code_path(path_val: &str) -> bool {
    let low = path_val.to_ascii_lowercase();
    if low.contains(".generated.") || low.contains(".pb.") {
        return true;
    }
    if low.split('/').any(|seg| seg == "generated" || seg == "gen") {
        return true;
    }
    low.ends_with(".g.cs") || low.ends_with(".designer.cs")
}

pub fn test_contract_path(path_val: &str) -> bool {
    let low = normalize_path_value(path_val).to_ascii_lowercase();
    if test_doc_or_asset_path(&low) || test_test_path(&low) || test_noise_file(&low) {
        return false;
    }
    if matches!(
        Path::new(&low).extension().and_then(|e| e.to_str()),
        Some("proto" | "graphql" | "gql" | "sql" | "csproj" | "sln")
    ) {
        return true;
    }
    let leaf = low.rsplit('/').next().unwrap_or("");
    if matches!(
        leaf,
        "package.json" | "pnpm-workspace.yaml" | "go.mod" | "cargo.toml" | "pyproject.toml"
    ) {
        return true;
    }
    has_segment_or_prefix(
        &low,
        &[
            "openapi",
            "swagger",
            "proto",
            "graphql",
            "contract",
            "contracts",
            "schema",
            "schemas",
            "interface",
            "interfaces",
            "shared-types",
            "api-types",
        ],
        true,
    )
}

fn has_segment_or_prefix(low: &str, keys: &[&str], match_dot_after: bool) -> bool {
    for seg in low.split('/') {
        if keys.contains(&seg) {
            return true;
        }
        if match_dot_after {
            if let Some(stem) = seg.split('.').next() {
                if keys.contains(&stem) {
                    return true;
                }
            }
        }
    }
    false
}

fn has_dir_or_leaf_prefix(low: &str, keys: &[&str]) -> bool {
    let mut parts = low.split('/').peekable();
    while let Some(seg) = parts.next() {
        if keys.contains(&seg) {
            return true;
        }
        if parts.peek().is_none() {
            if let Some(dot_idx) = seg.find('.') {
                let prefix = &seg[..dot_idx];
                // Matches `[^/]*\.` in `b3 guard` for auth_security keywords.
                if keys.iter().any(|k| prefix.starts_with(k)) {
                    return true;
                }
            }
        }
    }
    false
}

pub fn get_raw_module_group(path_val: &str) -> String {
    let mut parts = path_val.split('/');
    match (parts.next(), parts.next(), parts.next()) {
        (Some(p0), Some(p1), Some(_)) => format!("{p0}/{p1}"),
        (Some(p0), Some(_), None) => p0.to_string(),
        _ => "root".to_string(),
    }
}

fn add_signal_tag(map: &mut HashMap<String, Vec<String>>, key: &str, tag: &str) {
    let list = map.entry(key.to_string()).or_default();
    if !list.iter().any(|x| x == tag) {
        list.push(tag.to_string());
    }
}

pub fn scan_path_risk_signals(map: &mut HashMap<String, Vec<String>>, path_val: &str) {
    let low = path_val.to_ascii_lowercase();
    if test_generated_code_path(&low) {
        add_signal_tag(map, path_val, "generated_code");
    }
    if test_doc_or_asset_path(&low) || test_test_path(&low) {
        return;
    }
    if test_secret_path(&low)
        || has_dir_or_leaf_prefix(
            &low,
            &[
                "auth",
                "authn",
                "authz",
                "oauth",
                "oidc",
                "jwt",
                "rbac",
                "acl",
                "session",
                "sessions",
                "security",
                "crypto",
                "cipher",
                "secret",
                "secrets",
                "token",
                "tokens",
                "credential",
                "credentials",
                "permission",
                "permissions",
                "policy",
                "policies",
            ],
        )
    {
        add_signal_tag(map, path_val, "auth_security");
    }
    let leaf = low.rsplit('/').next().unwrap_or("");
    if ((leaf.starts_with("b3-guard.") || leaf.starts_with("install") || leaf.starts_with("sync"))
        && (leaf.ends_with(".ps1") || leaf.ends_with(".sh")))
        || low.starts_with("src/guard/")
        || low.starts_with("src/adapters/")
        || low.starts_with("src/pr/")
        || low == "src/fs.rs"
        || low == "src/git.rs"
        || low == "src/process.rs"
        || low.starts_with("scripts/bootstrap-b3.")
    {
        add_signal_tag(map, path_val, "fs_git_security");
    }
    if low.ends_with(".sql")
        || has_segment_or_prefix(
            &low,
            &[
                "migration",
                "migrations",
                "schema",
                "prisma",
                "alembic",
                "flyway",
                "liquibase",
                "db",
                "database",
                "persistence",
                "repositories",
                "efcore",
            ],
            false,
        )
    {
        add_signal_tag(map, path_val, "db_migration_tx");
    }
    if low.ends_with(".proto")
        || low.ends_with(".graphql")
        || low.ends_with(".gql")
        || has_segment_or_prefix(
            &low,
            &[
                "openapi",
                "swagger",
                "proto",
                "graphql",
                "contract",
                "contracts",
                "api",
                "route",
                "routes",
                "controller",
                "controllers",
                "endpoint",
                "endpoints",
                "schema",
                "schemas",
                "interface",
                "interfaces",
                "public",
            ],
            false,
        )
        || leaf.starts_with("contract.")
        || leaf.starts_with("contracts.")
        || leaf.starts_with("shared-types.")
        || leaf.starts_with("api-types.")
    {
        add_signal_tag(map, path_val, "public_api_contract");
    }
    if has_segment_or_prefix(
        &low,
        &[
            "cache",
            "redis",
            "queue",
            "worker",
            "lock",
            "mutex",
            "concurrency",
            "scheduler",
            "state",
            "store",
        ],
        false,
    ) {
        add_signal_tag(map, path_val, "concurrency_state_cache");
    }
    if has_segment_or_prefix(
        &low,
        &[
            "render",
            "renderer",
            "shader",
            "three",
            "canvas",
            "scene",
            "webgl",
            "engine",
            "query",
            "queries",
            "indexer",
            "serializer",
            "stream",
        ],
        false,
    ) {
        add_signal_tag(map, path_val, "perf_hot_path");
    }
}

fn contains_word_token(line_lower: &str, tokens: &[&str]) -> bool {
    let bytes = line_lower.as_bytes();
    for tok in tokens {
        let mut start = 0;
        while let Some(pos) = line_lower[start..].find(tok) {
            let abs = start + pos;
            let left_ok =
                abs == 0 || !(bytes[abs - 1].is_ascii_alphanumeric() || bytes[abs - 1] == b'_');
            if left_ok {
                return true;
            }
            start = abs + 1;
        }
    }
    false
}

/// Detects destructive SQL statements (`DROP TABLE`, `DROP DATABASE`, `TRUNCATE TABLE`)
/// with word-boundary accuracy.
pub(crate) fn find_destructive_sql(line: &str) -> Option<&'static str> {
    let low = line.to_ascii_lowercase();
    find_destructive_sql_lower(&low)
}

fn has_two_word_lower(
    haystack_lower: &str,
    first: &str,
    second: &str,
    require_end_boundary: bool,
) -> bool {
    let bytes = haystack_lower.as_bytes();
    let is_w = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let mut start = 0;
    while let Some(pos) = haystack_lower[start..].find(first) {
        let abs = start + pos;
        let left_ok = abs == 0 || !is_w(bytes[abs - 1]);
        if left_ok {
            let mut j = abs + first.len();
            let mut ws = 0;
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                ws += 1;
                j += 1;
            }
            if ws > 0 && haystack_lower[j..].starts_with(second) {
                let end = j + second.len();
                if !require_end_boundary || end == bytes.len() || !is_w(bytes[end]) {
                    return true;
                }
            }
        }
        start = abs + 1;
    }
    false
}

fn find_destructive_sql_lower(low: &str) -> Option<&'static str> {
    for (first, second, tag) in [
        ("drop", "table", concat!("drop", " ", "table")),
        ("drop", "database", concat!("drop", " ", "database")),
        ("truncate", "table", concat!("truncate", " ", "table")),
    ] {
        if has_two_word_lower(low, first, second, true) {
            return Some(tag);
        }
    }
    None
}

fn contains_two_word_sql(line_lower: &str, first: &str, second: &str) -> bool {
    has_two_word_lower(line_lower, first, second, false)
}

fn scan_line_risk_signals(
    map: &mut HashMap<String, Vec<String>>,
    path_val: &str,
    line_lower: &str,
) {
    let has_reject_unauth_false = line_lower.find("rejectunauthorized").is_some_and(|pos| {
        let after = line_lower[pos + "rejectunauthorized".len()..].trim_start_matches([' ', '\t']);
        after
            .strip_prefix(':')
            .is_some_and(|rest| rest.trim_start_matches([' ', '\t']).starts_with("false"))
    });
    if [
        "verifytoken",
        "jwt.",
        "bcrypt",
        "argon2",
        "pbkdf2",
        "crypto.",
        "[authorize",
        "allowanonymous",
        "eval(",
        "execsync",
        "child_process",
        "dangerouslysetinnerhtml",
    ]
    .iter()
    .any(|pat| line_lower.contains(pat))
        || has_reject_unauth_false
        || contains_two_word_sql(line_lower, "chmod", "777")
    {
        add_signal_tag(map, path_val, "auth_security");
    }

    let has_rm_rf = contains_two_word_sql(line_lower, "rm", "-rf");
    let has_remove_item_recurse = line_lower
        .find("remove-item")
        .is_some_and(|pos| line_lower[pos..].contains("-recurse"));
    let has_git_push = contains_two_word_sql(line_lower, "git", "push");
    let has_git_reset_hard = line_lower
        .find("git")
        .is_some_and(|pos| contains_two_word_sql(&line_lower[pos..], "reset", "--hard"));
    if line_lower.contains("git_index_file")
        || line_lower.contains("reparsepoint")
        || line_lower.contains("symboliclink")
        || line_lower.contains("junction")
        || has_rm_rf
        || has_remove_item_recurse
        || has_git_push
        || has_git_reset_hard
    {
        add_signal_tag(map, path_val, "fs_git_security");
    }

    let is_destructive = find_destructive_sql_lower(line_lower).is_some();
    let is_db_tx = is_destructive
        || contains_two_word_sql(line_lower, "alter", "table")
        || contains_two_word_sql(line_lower, "begin", "transaction")
        || contains_word_token(line_lower, &["isolationlevel", "savechanges", "migrate("]);
    if is_db_tx {
        add_signal_tag(map, path_val, "db_migration_tx");
        if is_destructive {
            add_signal_tag(map, path_val, "_db_destructive");
        }
    }

    if contains_word_token(
        line_lower,
        &[
            "mutex",
            "semaphore",
            "concurrentdictionary",
            "channel<",
            "promise.all",
            "abortcontroller",
            "imemorycache",
            "distributedcache",
        ],
    ) {
        add_signal_tag(map, path_val, "concurrency_state_cache");
    }

    if contains_word_token(
        line_lower,
        &[
            "useframe",
            "requestanimationframe",
            "instancedmesh",
            "webglrenderer",
            "asnotracking",
        ],
    ) {
        add_signal_tag(map, path_val, "perf_hot_path");
    }

    if contains_word_token(line_lower, &["json.stringify", "json.parse"]) {
        add_signal_tag(map, path_val, "_json_serde");
    }
    let has_tok_followed_by = |tok: &str, ch: char| {
        line_lower.find(tok).is_some_and(|p| {
            (p == 0 || !line_lower.as_bytes()[p - 1].is_ascii_alphanumeric())
                && line_lower[p + tok.len()..]
                    .trim_start_matches([' ', '\t'])
                    .starts_with(ch)
        })
    };
    let has_loop_or_stream = contains_word_token(
        line_lower,
        &[
            "foreach",
            "readline",
            "createreadstream",
            "createwritestream",
            "readable",
            "writable",
            "transform",
            "stream",
            "buffer",
            "uint8array",
            "arraybuffer",
            "chunk",
            "ndjson",
            "jsonl",
            "batch",
            "bulk",
            "maxbuffer",
        ],
    ) || line_lower.contains(".map(")
        || line_lower.contains(".flatmap(")
        || line_lower.contains(".reduce(")
        || has_tok_followed_by("for", '(')
        || has_tok_followed_by("while", '(')
        || has_tok_followed_by("1024", '*');
    if has_loop_or_stream {
        add_signal_tag(map, path_val, "_serde_hot_ctx");
    }
    if map.get(path_val).is_some_and(|tags| {
        tags.iter().any(|t| t == "_json_serde") && tags.iter().any(|t| t == "_serde_hot_ctx")
    }) {
        add_signal_tag(map, path_val, "perf_hot_path");
    }
}

fn scan_text_lines(
    file_signals: &mut HashMap<String, Vec<String>>,
    path_val: &str,
    content: &str,
    scan_risk: bool,
) -> usize {
    let mut count = 0usize;
    for line in content.lines() {
        count += 1;
        if scan_risk {
            scan_line_risk_signals(file_signals, path_val, &line.to_ascii_lowercase());
        }
    }
    count
}

/// Returns `true` when the path portion of a `git diff` header (`--- ...` / `+++ ...`,
/// before any `\t` timestamp/delimiter) is `/dev/null`.
pub(crate) fn is_diff_dev_null(raw: &str) -> bool {
    let trimmed = raw.trim_end_matches('\r');
    trimmed.split_once('\t').map_or(trimmed, |(p, _)| p) == "/dev/null"
}

/// Parses a `git diff` header path (`--- ...` / `+++ ...`), stripping trailing Git header
/// `\t` delimiters before unquoting Git C-escaped `"..."` paths (including `\"`, `\\`, `\t`,
/// `\n`, `\r`, and octal `\NNN` UTF-8 byte escapes), stripping `a/` or `b/`, and normalizing.
pub(crate) fn parse_git_diff_header_path(raw: &str, prefix: &str) -> String {
    let trimmed = raw.trim_end_matches('\r');
    let bytes = trimmed.as_bytes();
    let unquoted = if bytes.len() >= 2 && bytes[0] == b'"' {
        let mut close_idx = None;
        let mut j = 1;
        while j < bytes.len() {
            if bytes[j] == b'\\' && j + 1 < bytes.len() {
                j += 2;
                continue;
            }
            if bytes[j] == b'"' {
                close_idx = Some(j);
                break;
            }
            j += 1;
        }
        if let Some(end) = close_idx.filter(|&end| {
            let rem = &trimmed[end + 1..];
            rem.is_empty() || rem.starts_with('\t')
        }) {
            let inner = &bytes[1..end];
            let mut out = Vec::with_capacity(inner.len());
            let mut i = 0;
            while i < inner.len() {
                if inner[i] == b'\\' && i + 1 < inner.len() {
                    i += 1;
                    match inner[i] {
                        b'\\' => out.push(b'\\'),
                        b'"' => out.push(b'"'),
                        b't' => out.push(b'\t'),
                        b'n' => out.push(b'\n'),
                        b'r' => out.push(b'\r'),
                        b'a' => out.push(0x07),
                        b'b' => out.push(0x08),
                        b'f' => out.push(0x0c),
                        b'v' => out.push(0x0b),
                        d @ b'0'..=b'7' => {
                            let mut val = (d - b'0') as u16;
                            for _ in 0..2 {
                                if i + 1 < inner.len() && (b'0'..=b'7').contains(&inner[i + 1]) {
                                    i += 1;
                                    val = val * 8 + (inner[i] - b'0') as u16;
                                } else {
                                    break;
                                }
                            }
                            out.push((val & 0xFF) as u8);
                        }
                        other => out.push(other),
                    }
                } else {
                    out.push(inner[i]);
                }
                i += 1;
            }
            String::from_utf8_lossy(&out).into_owned()
        } else {
            trimmed
                .split_once('\t')
                .map_or(trimmed, |(p, _)| p)
                .to_string()
        }
    } else {
        trimmed
            .split_once('\t')
            .map_or(trimmed, |(p, _)| p)
            .to_string()
    };
    let stripped = unquoted.strip_prefix(prefix).unwrap_or(&unquoted);
    normalize_path_value(stripped)
}

#[derive(Debug, Clone)]
pub struct ScopeData {
    pub review_files: Vec<String>,
    pub noise_files: Vec<String>,
    pub file_lines: HashMap<String, usize>,
    pub file_signals: HashMap<String, Vec<String>>,
    pub total_lines: usize,
    pub change_types: String,
}

/// Collects diff/untracked scope data, line counts, noise split, and risk signals.
pub fn collect_scope_data(
    root: &Path,
    resolved_base: &str,
    target_commit_sha: &str,
    ign_paths: &[String],
    fail_prefix: &str,
) -> Result<ScopeData, B3Error> {
    collect_scope_data_with_untracked(
        root,
        resolved_base,
        target_commit_sha,
        ign_paths,
        fail_prefix,
        None,
    )
}

pub(crate) fn collect_scope_data_with_untracked(
    root: &Path,
    resolved_base: &str,
    target_commit_sha: &str,
    ign_paths: &[String],
    fail_prefix: &str,
    cached_untracked: Option<Vec<String>>,
) -> Result<ScopeData, B3Error> {
    let no_env: [(&str, &str); 0] = [];
    let mut diff_args: Vec<&str> = vec![
        "diff",
        "--no-ext-diff",
        "--no-renames",
        "--raw",
        "--numstat",
        "-z",
        resolved_base,
    ];
    if !target_commit_sha.is_empty() {
        diff_args.push(target_commit_sha);
    }
    diff_args.push("--");
    let diff_res = run_git(root, &diff_args, &no_env, None)?;
    if diff_res.exit_code != 0 {
        return Err(fail(
            format!(
                "{fail_prefix}: git diff --raw --numstat failed: {}",
                git_err_detail(&diff_res)
            ),
            1,
        ));
    }

    let untracked = if !target_commit_sha.is_empty() {
        Vec::new()
    } else if let Some(cached) = cached_untracked {
        cached
    } else {
        run_git_paths_z(
            root,
            &["ls-files", "--others", "--exclude-standard", "-z"],
            GitZMode::Names,
            "GIT_ERROR",
            &no_env,
        )?
    };

    let est = untracked.len().max(16);
    let mut review_files = Vec::with_capacity(est);
    let mut review_seen: HashSet<String> = HashSet::with_capacity(est);
    let mut noise_files = Vec::new();
    let mut noise_seen: HashSet<String> = HashSet::new();
    let mut file_lines: HashMap<String, usize> = HashMap::with_capacity(est);
    let mut file_signals: HashMap<String, Vec<String>> = HashMap::with_capacity(est / 4 + 8);
    let mut change_map: HashMap<String, char> = HashMap::with_capacity(est);
    let mut scan_content_set: HashSet<String> = HashSet::new();
    let mut total_lines = 0usize;

    // Parse combined `--raw --numstat -z`:
    // 1) `--raw -z` records: ":<meta> <status>\0<path>\0"
    // 2) `--numstat -z` records: "<added>\t<deleted>\t<path>\0"
    let mut toks = diff_res.stdout.split(|&b| b == 0);
    while let Some(tok) = toks.next() {
        if tok.is_empty() {
            continue;
        }
        if tok.starts_with(b":") {
            let Some(path_tok) = toks.next() else {
                break;
            };
            let status_byte = tok
                .rsplit(|&b| b == b' ')
                .next()
                .and_then(|s| s.first())
                .copied();
            let ch = match status_byte.map(|b| b.to_ascii_uppercase()) {
                Some(b'A') => 'A',
                Some(b'D') => 'D',
                _ => 'M',
            };
            let path_raw = String::from_utf8_lossy(path_tok);
            let fp = normalize_path_value(&path_raw);
            if !fp.is_empty()
                && !test_checkpoint_path(&fp)
                && (ign_paths.is_empty() || !test_path_match(&fp, ign_paths))
            {
                change_map.insert(fp, ch);
            }
            continue;
        }

        let line_str = String::from_utf8_lossy(tok);
        let mut cols = line_str.splitn(3, '\t');
        let (Some(added_s), Some(deleted_s), Some(raw_path)) =
            (cols.next(), cols.next(), cols.next())
        else {
            continue;
        };
        let p = normalize_path_value(raw_path);
        if p.is_empty()
            || test_checkpoint_path(&p)
            || (!ign_paths.is_empty() && test_path_match(&p, ign_paths))
        {
            continue;
        }
        scan_path_risk_signals(&mut file_signals, &p);
        let mut flc = 0usize;
        if let Ok(a) = added_s.trim().parse::<usize>() {
            flc += a;
        }
        if let Ok(d) = deleted_s.trim().parse::<usize>() {
            flc += d;
        }
        if test_noise_file(&p) {
            if noise_seen.insert(p.clone()) {
                noise_files.push(p.clone());
            }
            file_lines.insert(p.clone(), flc);
            if should_content_scan_noise(&p) {
                if added_s.trim() == "-" && deleted_s.trim() == "-" {
                    // SEC-01R-1a/1b: Tracked binary/NUL executable noise detected from NUL-delimited
                    // `--numstat -z` fails closed with `auth_security` (CRITICAL + review promotion).
                    add_signal_tag(&mut file_signals, &p, "auth_security");
                } else {
                    scan_content_set.insert(p);
                }
            }
            continue;
        }
        if review_seen.insert(p.clone()) {
            review_files.push(p.clone());
        }
        file_lines.insert(p.clone(), flc);
        total_lines += flc;
        if !(test_doc_or_asset_path(&p) || test_test_path(&p)) {
            if added_s.trim() == "-" && deleted_s.trim() == "-" && should_content_scan_noise(&p) {
                // Fail closed when a tracked executable source file is binary/NUL.
                add_signal_tag(&mut file_signals, &p, "auth_security");
            } else {
                scan_content_set.insert(p);
            }
        }
    }

    for u in untracked {
        if u.is_empty()
            || test_checkpoint_path(&u)
            || (!ign_paths.is_empty() && test_path_match(&u, ign_paths))
        {
            continue;
        }
        scan_path_risk_signals(&mut file_signals, &u);
        let full = root.join(u.replace('/', std::path::MAIN_SEPARATOR_STR));
        if test_noise_file(&u) {
            if noise_seen.insert(u.clone()) {
                noise_files.push(u.clone());
                change_map.insert(u.clone(), 'U');
                let scan_exec = should_content_scan_noise(&u);
                if scan_exec || file_signals.contains_key(&u) {
                    if let Some(bytes) = read_non_binary_file(&full) {
                        let content = String::from_utf8_lossy(&bytes);
                        let flc = scan_text_lines(&mut file_signals, &u, &content, scan_exec);
                        file_lines.insert(u, flc);
                    } else if scan_exec {
                        // Fail closed when an untracked executable noise file cannot be text-scanned.
                        add_signal_tag(&mut file_signals, &u, "auth_security");
                    }
                }
            }
            continue;
        }
        if review_seen.insert(u.clone()) {
            review_files.push(u.clone());
            change_map.insert(u.clone(), 'U');
            let is_text_code = !(test_doc_or_asset_path(&u) || test_test_path(&u));
            let flc = if let Some(bytes) = read_non_binary_file(&full) {
                let content = String::from_utf8_lossy(&bytes);
                scan_text_lines(&mut file_signals, &u, &content, is_text_code)
            } else {
                if is_text_code && should_content_scan_noise(&u) {
                    // Fail closed when an untracked executable source file is binary/unreadable.
                    add_signal_tag(&mut file_signals, &u, "auth_security");
                }
                0
            };
            file_lines.insert(u, flc);
            total_lines += flc;
        }
    }

    if !scan_content_set.is_empty() {
        let mut d_args: Vec<String> = vec![
            "diff".into(),
            "--no-ext-diff".into(),
            "--no-renames".into(),
            "-U0".into(),
            resolved_base.to_string(),
        ];
        if !target_commit_sha.is_empty() {
            d_args.push(target_commit_sha.to_string());
        }
        d_args.push("--".into());
        if scan_content_set.len() <= 200 {
            let mut scan_paths: Vec<String> = scan_content_set.iter().cloned().collect();
            scan_paths.sort();
            d_args.extend(scan_paths);
        }
        let d_res = run_git(root, &d_args, &no_env, None)?;
        if d_res.exit_code != 0 {
            return Err(fail(
                format!(
                    "{fail_prefix}: git diff -U0 failed: {}",
                    git_err_detail(&d_res)
                ),
                1,
            ));
        }
        if !d_res.stdout.is_empty() {
            let mut hdr_old_path = String::new();
            let mut cur_path = String::new();
            let mut cur_scan = false;
            let mut in_hunk = false;
            for dl in String::from_utf8_lossy(&d_res.stdout).lines() {
                if dl.starts_with("diff --git ") {
                    hdr_old_path.clear();
                    cur_path.clear();
                    cur_scan = false;
                    in_hunk = false;
                    continue;
                }
                if !in_hunk {
                    if let Some(rest) = dl.strip_prefix("--- ") {
                        hdr_old_path = if !is_diff_dev_null(rest) {
                            parse_git_diff_header_path(rest, "a/")
                        } else {
                            String::new()
                        };
                        continue;
                    }
                    if let Some(rest) = dl.strip_prefix("+++ ") {
                        cur_path = if !is_diff_dev_null(rest) {
                            parse_git_diff_header_path(rest, "b/")
                        } else {
                            hdr_old_path.clone()
                        };
                        cur_scan = !cur_path.is_empty() && scan_content_set.contains(&cur_path);
                        continue;
                    }
                    if dl.starts_with("@@ ") {
                        in_hunk = true;
                        continue;
                    }
                    continue;
                }
                if dl.starts_with("@@ ") {
                    continue;
                }
                if cur_scan && !cur_path.is_empty() && (dl.starts_with('+') || dl.starts_with('-'))
                {
                    scan_line_risk_signals(
                        &mut file_signals,
                        &cur_path,
                        &dl[1..].to_ascii_lowercase(),
                    );
                }
            }
        }
    }

    // SEC-01R: Promote CRITICAL-flagged noise files (including binary/NUL executable noise
    // tagged fail-closed with `auth_security`) into `review_files` so `review-inventory` and
    // `review-ledger check` assign them to a review unit and enforce specialists, `verify_receipt`,
    // and `unit_tree_hash`.
    let mut kept_noise = Vec::with_capacity(noise_files.len());
    for nf in noise_files {
        let single_risk =
            eval_risk_for_subset(std::slice::from_ref(&nf), Some(&file_signals), None);
        if single_risk.risk_level == "CRITICAL" {
            let flc = file_lines.get(&nf).copied().unwrap_or(0);
            if review_seen.insert(nf.clone()) {
                review_files.push(nf);
                total_lines += flc;
            }
        } else {
            kept_noise.push(nf);
        }
    }
    let noise_files = kept_noise;

    let (mut cnt_a, mut cnt_m, mut cnt_d, mut cnt_u) = (0usize, 0usize, 0usize, 0usize);
    for rf in &review_files {
        match change_map.get(rf).copied().unwrap_or('M') {
            'A' => cnt_a += 1,
            'D' => cnt_d += 1,
            'U' => cnt_u += 1,
            _ => cnt_m += 1,
        }
    }

    Ok(ScopeData {
        review_files: sort_ordinal(review_files, false),
        noise_files: sort_ordinal(noise_files, false),
        file_lines,
        file_signals,
        total_lines,
        change_types: format!("A:{cnt_a},M:{cnt_m},D:{cnt_d},U:{cnt_u}"),
    })
}

pub struct RiskResult {
    pub risk_level: &'static str,
    pub risk_signals: String,
    pub recommended_specialists: String,
}

pub fn eval_risk_for_subset(
    paths_list: &[String],
    file_signals_map: Option<&HashMap<String, Vec<String>>>,
    file_lines_map: Option<&HashMap<String, usize>>,
) -> RiskResult {
    let mut sigs = Vec::new();
    let mut has_destructive = false;
    let mut code_groups = HashSet::new();
    let mut has_contract_sig = false;
    let mut code_file_cnt = 0usize;
    let mut code_line_cnt = 0usize;

    let mut push_sig = |s: &str| {
        if s == "_db_destructive" {
            has_destructive = true;
            return;
        }
        if s.starts_with('_') {
            return;
        }
        if !sigs.iter().any(|x| x == s) {
            sigs.push(s.to_string());
        }
        if s == "public_api_contract" || s == "db_migration_tx" {
            has_contract_sig = true;
        }
    };

    for p in paths_list {
        if p.is_empty() {
            continue;
        }
        if let Some(tags) = file_signals_map.and_then(|m| m.get(p)) {
            for s in tags {
                push_sig(s);
            }
        } else {
            let mut tmp_map = HashMap::new();
            scan_path_risk_signals(&mut tmp_map, p);
            if let Some(tags) = tmp_map.get(p) {
                for s in tags {
                    push_sig(s);
                }
            }
        }
        if !(test_doc_or_asset_path(p)
            || test_test_path(p)
            || test_generated_code_path(p)
            || test_noise_file(p))
        {
            code_groups.insert(get_raw_module_group(p));
            if test_code_path(p) || test_contract_path(p) {
                code_file_cnt += 1;
                if let Some(&lc) = file_lines_map.and_then(|m| m.get(p)) {
                    code_line_cnt += lc;
                }
            }
        }
    }

    let mut cross_high = false;
    if code_groups.len() >= 4 && has_contract_sig {
        if !sigs.iter().any(|s| s == "cross_module_blast") {
            sigs.push("cross_module_blast".to_string());
        }
        cross_high = true;
    } else if code_groups.len() >= 3 && !sigs.iter().any(|s| s == "cross_module_blast") {
        sigs.push("cross_module_blast".to_string());
    }

    let mut max_sev = 1u8;
    let mut specs = Vec::new();
    let mut push_spec = |sp: &str| {
        if !specs.iter().any(|x| x == sp) {
            specs.push(sp.to_string());
        }
    };
    for s in &sigs {
        match s.as_str() {
            "auth_security" | "fs_git_security" => {
                max_sev = max_sev.max(4);
                push_spec("b3-security-reviewer");
            }
            "db_migration_tx" => {
                let db_sev = if has_destructive { 4 } else { 3 };
                max_sev = max_sev.max(db_sev);
                push_spec("b3-architecture-reviewer");
                if has_destructive {
                    push_spec("b3-security-reviewer");
                }
            }
            "public_api_contract" => {
                max_sev = max_sev.max(3);
                push_spec("b3-architecture-reviewer");
            }
            "concurrency_state_cache" => {
                max_sev = max_sev.max(3);
                push_spec("b3-architecture-reviewer");
                push_spec("b3-performance-reviewer");
            }
            "perf_hot_path" => {
                max_sev = max_sev.max(3);
                push_spec("b3-performance-reviewer");
            }
            "generated_code" => {
                max_sev = max_sev.max(2);
            }
            "cross_module_blast" => {
                let c_sev = if cross_high { 3 } else { 2 };
                max_sev = max_sev.max(c_sev);
                if cross_high {
                    push_spec("b3-architecture-reviewer");
                }
            }
            _ => {}
        }
    }

    if max_sev < 2 && (code_file_cnt > 1 || code_line_cnt > 100) {
        if !sigs.iter().any(|s| s == "general_code_change") {
            sigs.push("general_code_change".to_string());
        }
        max_sev = 2;
    }

    let risk_level = match max_sev {
        4 => "CRITICAL",
        3 => "HIGH",
        2 => "MEDIUM",
        _ => "LOW",
    };
    let join_sorted_or_none = |items: Vec<String>| {
        if items.is_empty() {
            "none".to_string()
        } else {
            sort_ordinal(items, false).join(",")
        }
    };

    RiskResult {
        risk_level,
        risk_signals: join_sorted_or_none(sigs),
        recommended_specialists: join_sorted_or_none(specs),
    }
}

/// Recommends the minimum sufficient verification scope (`scoped` vs `full`) and exact
/// deterministic rationale from diff size, risk tier, contracts, manifests, and module spread.
///
/// Never weakens `CRITICAL` risk, manifest/config, shared-contract, broad-size, or
/// multi-module escalations.
pub fn recommend_verify_scope(
    size_class: &str,
    risk_level: &str,
    review_files: &[String],
    noise_files: &[String],
) -> (&'static str, &'static str) {
    recommend_verify_scope_with_delta(size_class, risk_level, review_files, noise_files, &[], &[])
}

/// Returns `true` for behavioral instruction, rule, role, workflow, or skill contract files
/// whose edits change harness/agent runtime behavior rather than ordinary documentation.
pub(crate) fn is_behavioral_instruction_path(path_val: &str) -> bool {
    let mut low = normalize_path_value(path_val).to_ascii_lowercase();
    while let Some(stripped) = low.strip_prefix("./") {
        low = stripped.to_string();
    }
    let leaf = low.rsplit('/').next().unwrap_or("");
    if matches!(
        leaf,
        "agents.md"
            | "agents.override.md"
            | "claude.md"
            | "claude.local.md"
            | "gemini.md"
            | "gemini.override.md"
            | "copilot-instructions.md"
    ) {
        return true;
    }
    if low.ends_with(".mdc") || low.ends_with(".instructions.md") {
        return true;
    }
    let host_prefixes = [
        ".cursor/rules/",
        ".cursor/commands/",
        ".cursor/agents/",
        ".cursor/skills/",
        ".agents/rules/",
        ".agents/skills/",
        ".claude/rules/",
        ".claude/commands/",
        ".claude/agents/",
        ".claude/skills/",
        ".codex/",
        ".gemini/rules/",
        ".gemini/skills/",
        ".github/instructions/",
        ".b3/",
    ];
    let is_instr_ext = matches!(
        Path::new(&low).extension().and_then(|e| e.to_str()),
        Some("md" | "mdx" | "mdc" | "txt" | "rst" | "yaml" | "yml" | "json" | "toml")
    ) || leaf == "home";
    if is_instr_ext
        && host_prefixes
            .iter()
            .any(|prefix| low.starts_with(prefix) || low.contains(&format!("/{prefix}")))
    {
        return true;
    }
    let is_doc_text_non_readme = matches!(
        Path::new(&low).extension().and_then(|e| e.to_str()),
        Some("md" | "mdx" | "mdc" | "txt" | "rst")
    ) && leaf != "readme.md";
    if !is_doc_text_non_readme {
        return false;
    }
    let is_non_exec_doc_tree = low.starts_with("docs/")
        || low.starts_with("research/")
        || low.starts_with("knowledge/")
        || low.starts_with("evals/");
    [
        "rules/",
        "commands/",
        "agents/",
        "workflows/",
        "review-loop/",
        "skills/",
        "adapters/command-skills/",
    ]
    .iter()
    .any(|dir| low.starts_with(dir) || (!is_non_exec_doc_tree && low.contains(&format!("/{dir}"))))
}

fn is_ordinary_doc_or_asset_path(path_val: &str) -> bool {
    test_doc_or_asset_path(path_val)
        && !is_behavioral_instruction_path(path_val)
        && !test_test_path(path_val)
}

/// F13: Evaluates verification scope across both cumulative and `--prev-sha` delta paths so
/// manifest, lockfile, and shared contract changes preserve mandatory `full` verification even
/// after being reverted to baseline.
fn recommend_verify_scope_with_delta(
    size_class: &str,
    risk_level: &str,
    review_files: &[String],
    noise_files: &[String],
    delta_review_files: &[String],
    delta_noise_files: &[String],
) -> (&'static str, &'static str) {
    if risk_level.eq_ignore_ascii_case("CRITICAL") {
        return ("full", "critical_risk");
    }
    if review_files
        .iter()
        .chain(noise_files.iter())
        .chain(delta_review_files.iter())
        .chain(delta_noise_files.iter())
        .any(|p| crate::guard::verify::is_dependency_or_config_manifest(p))
    {
        return ("full", "manifest_or_config_change");
    }
    if review_files
        .iter()
        .chain(delta_review_files.iter())
        .any(|p| test_contract_path(p))
    {
        return ("full", "shared_contract_change");
    }
    if review_files
        .iter()
        .chain(delta_review_files.iter())
        .any(|p| is_behavioral_instruction_path(p))
    {
        return ("full", "instruction_contract_change");
    }
    if matches!(size_class, "NOISE_ONLY" | "CLEAN_AFTER_FIX") || review_files.is_empty() {
        return ("scoped", "noise_or_clean_only");
    }
    if review_files
        .iter()
        .all(|p| is_ordinary_doc_or_asset_path(p))
    {
        return ("scoped", "docs_or_tests_only");
    }
    if matches!(size_class, "L" | "XL" | "XXL") {
        return ("full", "broad_diff_size");
    }
    let mut code_groups = HashSet::new();
    for p in review_files {
        if !(test_doc_or_asset_path(p)
            || test_test_path(p)
            || test_generated_code_path(p)
            || test_noise_file(p))
        {
            code_groups.insert(get_raw_module_group(p));
        }
    }
    if code_groups.len() >= 3 {
        return ("full", "multi_module_code_change");
    }
    if review_files
        .iter()
        .all(|p| is_ordinary_doc_or_asset_path(p) || test_test_path(p))
    {
        return ("scoped", "docs_or_tests_only");
    }
    ("scoped", "localized_scope")
}

fn should_content_scan_noise(path_val: &str) -> bool {
    matches!(
        Path::new(path_val)
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .as_deref(),
        Some(
            "js" | "mjs" | "cjs" | "ts" | "tsx" | "jsx" | "cs" | "py" | "rs" | "go" | "sh" | "ps1"
        )
    )
}

/// Evaluates overall risk across ALL changed paths (`review_files + noise_files`) so CRITICAL
/// signals and mandatory specialist triggers on noise artifacts are never masked by benign edits.
pub(crate) fn eval_scope_overall_risk(scope: &ScopeData) -> RiskResult {
    let all_paths: Vec<String> = scope
        .review_files
        .iter()
        .chain(scope.noise_files.iter())
        .cloned()
        .collect();
    eval_risk_for_subset(
        &all_paths,
        Some(&scope.file_signals),
        Some(&scope.file_lines),
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewGuidance {
    pub recommended_perspectives: String,
    pub required_behavioral_dims: String,
    pub final_review_required: bool,
    pub final_review_triggers: String,
}

fn push_unique_str_ref(out: &mut Vec<&'static str>, val: &'static str) {
    if !out.contains(&val) {
        out.push(val);
    }
}

/// Returns `true` when a path in `noise_files` still carries review-relevant risk signals,
/// manifest/config impact, shared-contract status, or behavioral instruction rules.
pub(crate) fn is_risk_bearing_noise_file(
    path: &str,
    file_signals: Option<&HashMap<String, Vec<String>>>,
) -> bool {
    if crate::guard::verify::is_dependency_or_config_manifest(path)
        || test_contract_path(path)
        || is_behavioral_instruction_path(path)
    {
        return true;
    }
    let single = eval_risk_for_subset(std::slice::from_ref(&path.to_string()), file_signals, None);
    single.risk_level != "LOW" || single.risk_signals != "none"
}

/// Returns the sorted unique union of `scope.review_files` and any risk-bearing `scope.noise_files`
/// so evidence hashes and delta review track risky noise without losing benign noise exemptions.
pub(crate) fn tracked_review_and_risk_noise_paths(scope: &ScopeData) -> Vec<String> {
    let mut seen: HashSet<&str> = HashSet::new();
    let mut out: Vec<String> = Vec::new();
    for rf in &scope.review_files {
        if !rf.is_empty() && seen.insert(rf.as_str()) {
            out.push(rf.clone());
        }
    }
    for nf in &scope.noise_files {
        if !nf.is_empty()
            && is_risk_bearing_noise_file(nf, Some(&scope.file_signals))
            && seen.insert(nf.as_str())
        {
            out.push(nf.clone());
        }
    }
    sort_ordinal(out, false)
}

/// Derives deterministic, risk-adaptive review perspectives, behavioral coverage dimensions,
/// and independent final-review triggers from scope/inventory signals (zero LLM tokens).
pub fn derive_review_guidance(
    size_class: &str,
    risk_level: &str,
    risk_signals_csv: &str,
    review_files: &[String],
    contract_files: &[String],
    noise_files: &[String],
) -> ReviewGuidance {
    let norm_size = size_class.trim().to_ascii_uppercase();
    let risk_up = risk_level.trim().to_ascii_uppercase();
    let signals: HashSet<&str> = risk_signals_csv
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "none")
        .collect();
    let has_instruction_contract = review_files
        .iter()
        .chain(noise_files.iter())
        .any(|p| is_behavioral_instruction_path(p));
    let has_contract_path =
        !contract_files.is_empty() || noise_files.iter().any(|p| test_contract_path(p));
    let has_manifest_or_cfg = review_files
        .iter()
        .chain(noise_files.iter())
        .any(|p| crate::guard::verify::is_dependency_or_config_manifest(p));
    let has_risk_bearing_noise = !noise_files.is_empty()
        && (!matches!(risk_up.as_str(), "" | "LOW")
            || !signals.is_empty()
            || has_manifest_or_cfg
            || has_instruction_contract
            || has_contract_path
            || noise_files
                .iter()
                .any(|p| is_risk_bearing_noise_file(p, None)));
    if (review_files.is_empty() && !has_risk_bearing_noise)
        && matches!(risk_up.as_str(), "" | "LOW")
        && signals.is_empty()
        && !has_contract_path
        && !has_instruction_contract
        && !matches!(norm_size.as_str(), "L" | "XL" | "XXL")
    {
        return ReviewGuidance {
            recommended_perspectives: "none".to_string(),
            required_behavioral_dims: "none".to_string(),
            final_review_required: false,
            final_review_triggers: "none".to_string(),
        };
    }

    let module_groups: HashSet<String> = review_files
        .iter()
        .filter(|p| !(test_doc_or_asset_path(p) || test_test_path(p)))
        .map(|p| get_raw_module_group(p))
        .collect();
    let has_code_or_test =
        review_files.iter().any(|p| !test_doc_or_asset_path(p)) || has_risk_bearing_noise;

    // Adaptive perspectives (A..E; E specialists are appended by risk signals).
    let mut perspectives: Vec<&'static str> = Vec::new();
    push_unique_str_ref(&mut perspectives, "correctness_logic");
    if has_code_or_test || has_instruction_contract || has_contract_path {
        push_unique_str_ref(&mut perspectives, "regression_edge");
        push_unique_str_ref(&mut perspectives, "test_quality");
    }
    if matches!(risk_up.as_str(), "MEDIUM" | "HIGH" | "CRITICAL")
        || matches!(norm_size.as_str(), "M" | "L" | "XL" | "XXL")
        || has_contract_path
        || has_instruction_contract
        || module_groups.len() >= 2
    {
        push_unique_str_ref(&mut perspectives, "integration_boundary");
    }

    // Risk-driven behavioral coverage dimensions (only applicable subset — never all 15).
    let mut dims: Vec<&'static str> = Vec::new();
    if has_code_or_test || has_instruction_contract || has_contract_path {
        push_unique_str_ref(&mut dims, "normal_execution");
        push_unique_str_ref(&mut dims, "boundary_inputs");
    }
    if signals.contains("auth_security") {
        push_unique_str_ref(&mut dims, "authz_trust_boundaries");
    }
    if signals.contains("fs_git_security") {
        push_unique_str_ref(&mut dims, "ownership_isolation");
        push_unique_str_ref(&mut dims, "platform_filesystem");
        push_unique_str_ref(&mut dims, "cleanup_lifecycle");
    }
    if signals.contains("db_migration_tx") {
        push_unique_str_ref(&mut dims, "data_integrity");
        push_unique_str_ref(&mut dims, "failure_recovery");
        push_unique_str_ref(&mut dims, "cleanup_lifecycle");
    }
    if signals.contains("public_api_contract") || has_contract_path || has_instruction_contract {
        push_unique_str_ref(&mut dims, "compatibility_contracts");
        push_unique_str_ref(&mut dims, "cross_component_integration");
        push_unique_str_ref(&mut dims, "failure_recovery");
    }
    if signals.contains("concurrency_state_cache") {
        push_unique_str_ref(&mut dims, "concurrency_ordering");
        push_unique_str_ref(&mut dims, "state_transitions_recovery");
        push_unique_str_ref(&mut dims, "cache_freshness");
        push_unique_str_ref(&mut dims, "retry_idempotency");
    }
    if signals.contains("perf_hot_path") {
        push_unique_str_ref(&mut dims, "cleanup_lifecycle");
    }
    if has_manifest_or_cfg {
        push_unique_str_ref(&mut dims, "configuration_differences");
    }
    if module_groups.len() >= 3 {
        push_unique_str_ref(&mut dims, "cross_component_integration");
    }

    // Independent final review triggers.
    let mut triggers: Vec<&'static str> = Vec::new();
    if matches!(risk_up.as_str(), "HIGH" | "CRITICAL") {
        push_unique_str_ref(&mut triggers, "high_or_critical_risk");
    }
    if has_contract_path || has_instruction_contract {
        push_unique_str_ref(&mut triggers, "contract_or_invariant_change");
    }
    if matches!(norm_size.as_str(), "L" | "XL" | "XXL") {
        push_unique_str_ref(&mut triggers, "substantial_integrated_change");
    }
    if module_groups.len() >= 3 {
        push_unique_str_ref(&mut triggers, "cross_boundary_change");
    }

    ReviewGuidance {
        recommended_perspectives: if perspectives.is_empty() {
            "none".to_string()
        } else {
            perspectives.join(",")
        },
        required_behavioral_dims: if dims.is_empty() {
            "none".to_string()
        } else {
            dims.join(",")
        },
        final_review_required: !triggers.is_empty(),
        final_review_triggers: if triggers.is_empty() {
            "none".to_string()
        } else {
            triggers.join(",")
        },
    }
}

/// Executes `b3 guard diff-scope`.
pub fn run_diff_scope(
    repo_root_raw: &str,
    base_sha_raw: &str,
    prev_sha_raw: &str,
    target_ref_raw: &str,
    ignore_dirty_paths: &str,
) -> Result<(String, i32), B3Error> {
    let ignored = split_path_csv_checked(ignore_dirty_paths, "DIFF_SCOPE_FAIL", true, None)?;
    let repo_root = normalize_repo_root(repo_root_raw)?;
    let scope = resolve_scope_target_and_base(
        &repo_root,
        target_ref_raw,
        base_sha_raw,
        &ignored,
        "DIFF_SCOPE_FAIL",
        "object",
    )?;
    let target_trim = scope.target_ref;
    let target_commit_sha = scope.target_commit_sha;
    let resolved_base = scope.base_sha;

    let mut scope_data = collect_scope_data_with_untracked(
        &repo_root,
        &resolved_base,
        &target_commit_sha,
        &ignored,
        "DIFF_SCOPE_FAIL",
        scope.cached_untracked,
    )?;

    let mut has_prev = false;
    let mut delta_arr = Vec::new();
    let mut delta_noise_files = Vec::new();
    let prev_trim = prev_sha_raw.trim();
    if !prev_trim.is_empty() {
        has_prev = true;
        assert_valid_git_rev(
            &repo_root,
            prev_trim,
            "commit",
            "DIFF_SCOPE_FAIL",
            "--prev-sha",
        )?;
        let delta_end = if !target_trim.is_empty() {
            target_commit_sha.clone()
        } else {
            new_working_tree_oid(&repo_root, "DIFF_SCOPE_FAIL", false)?
        };
        // F08: Reuse unified `collect_scope_data` classification for delta review so CRITICAL
        // noise files (added, retained across benign edits, downgraded, or reverted) keep full
        // delta visibility, risk tier, specialist recommendations, and non-NOISE_ONLY sizing.
        let delta_scope = collect_scope_data(
            &repo_root,
            prev_trim,
            &delta_end,
            &ignored,
            "DIFF_SCOPE_FAIL",
        )?;
        let delta_promoted: HashSet<&str> = delta_scope
            .review_files
            .iter()
            .map(String::as_str)
            .collect();
        let mut kept_noise = Vec::with_capacity(scope_data.noise_files.len());
        let mut promoted_any = false;
        for nf in scope_data.noise_files {
            if delta_promoted.contains(nf.as_str()) {
                let flc = scope_data.file_lines.get(&nf).copied().unwrap_or(0);
                scope_data.review_files.push(nf);
                scope_data.total_lines += flc;
                promoted_any = true;
            } else {
                kept_noise.push(nf);
            }
        }
        scope_data.noise_files = kept_noise;
        if promoted_any {
            scope_data.review_files = sort_ordinal(scope_data.review_files, false);
        }

        let in_scope_review: HashSet<&str> =
            scope_data.review_files.iter().map(String::as_str).collect();
        let mut delta_set = delta_scope.review_files;
        for nf in delta_scope.noise_files {
            if in_scope_review.contains(nf.as_str())
                || is_risk_bearing_noise_file(&nf, Some(&delta_scope.file_signals))
            {
                delta_set.push(nf);
            } else {
                delta_noise_files.push(nf);
            }
        }
        delta_arr = sort_ordinal(delta_set, false);
        for dp in &delta_arr {
            if let Some(tags) = delta_scope.file_signals.get(dp) {
                for tag in tags {
                    add_signal_tag(&mut scope_data.file_signals, dp, tag);
                }
            }
            if let Some(&lc) = delta_scope.file_lines.get(dp) {
                scope_data.file_lines.entry(dp.clone()).or_insert(lc);
            }
        }
    }

    let review_files = &scope_data.review_files;
    let noise_files = &scope_data.noise_files;
    let total_lines = scope_data.total_lines;
    let join_or_none = |items: &[String]| {
        if items.is_empty() {
            "none".to_string()
        } else {
            items.join(",")
        }
    };
    let df_out = has_prev.then(|| join_or_none(&delta_arr));

    let has_delta_manifest = delta_arr
        .iter()
        .chain(delta_noise_files.iter())
        .any(|p| crate::guard::verify::is_dependency_or_config_manifest(p));

    if review_files.is_empty()
        && noise_files.is_empty()
        && delta_arr.is_empty()
        && !has_delta_manifest
    {
        return Err(fail("EMPTY_DIFF", 2));
    }

    let mut risk_paths: Vec<String> =
        Vec::with_capacity(review_files.len() + noise_files.len() + delta_arr.len());
    let mut risk_seen: HashSet<&str> = HashSet::new();
    for p in review_files
        .iter()
        .chain(noise_files.iter())
        .chain(delta_arr.iter())
    {
        if risk_seen.insert(p.as_str()) {
            risk_paths.push(p.clone());
        }
    }
    let risk_res = eval_risk_for_subset(
        &risk_paths,
        Some(&scope_data.file_signals),
        Some(&scope_data.file_lines),
    );

    let (size_class, file_count, lines_out) = if review_files.is_empty()
        && (!delta_arr.is_empty() || (noise_files.is_empty() && has_delta_manifest))
    {
        ("CLEAN_AFTER_FIX", 0usize, 0usize)
    } else {
        let cfg = resolve_config(Some(&repo_root), None, &[]).config;
        let fc = review_files.len();
        let sc = get_tshirt_size_with_thresholds(fc, total_lines, &cfg.review.sizing);
        (sc, fc, total_lines)
    };
    let (rec_scope, rec_reason) = recommend_verify_scope_with_delta(
        size_class,
        risk_res.risk_level,
        review_files,
        noise_files,
        &delta_arr,
        &delta_noise_files,
    );
    let mut guidance_review_files: Vec<String> = review_files.to_vec();
    for f in &delta_arr {
        if !guidance_review_files.contains(f) {
            guidance_review_files.push(f.clone());
        }
    }
    let mut guidance_noise_files: Vec<String> = noise_files.to_vec();
    for f in &delta_noise_files {
        if !guidance_noise_files.contains(f) {
            guidance_noise_files.push(f.clone());
        }
    }
    let contract_files: Vec<String> = guidance_review_files
        .iter()
        .filter(|f| test_contract_path(f))
        .cloned()
        .collect();
    let guidance = derive_review_guidance(
        size_class,
        risk_res.risk_level,
        &risk_res.risk_signals,
        &guidance_review_files,
        &contract_files,
        &guidance_noise_files,
    );

    let mut lines = vec![
        format!("size_class={size_class}"),
        format!("files={file_count}"),
        format!("lines={lines_out}"),
        format!("review_files={}", join_or_none(review_files)),
        format!("noise_files={}", join_or_none(noise_files)),
    ];
    if let Some(df) = df_out {
        lines.push(format!("delta_files={df}"));
        let (delta_aff, delta_unch) = derive_delta_affected_modules(&delta_arr, review_files);
        lines.push(format!("delta_affected_modules={delta_aff}"));
        lines.push(format!("delta_unchanged_modules={delta_unch}"));
    }
    let suggested_tests =
        derive_suggested_test_targets(&repo_root, rec_scope, rec_reason, review_files, &delta_arr);
    lines.extend([
        format!("risk_level={}", risk_res.risk_level),
        format!("risk_signals={}", risk_res.risk_signals),
        format!(
            "recommended_specialists={}",
            risk_res.recommended_specialists
        ),
        format!("recommended_verify_scope={rec_scope}"),
        format!("verify_scope_reason={rec_reason}"),
        format!("suggested_test_targets={suggested_tests}"),
        format!(
            "recommended_perspectives={}",
            guidance.recommended_perspectives
        ),
        format!(
            "required_behavioral_dims={}",
            guidance.required_behavioral_dims
        ),
        format!("final_review_required={}", guidance.final_review_required),
        format!("final_review_triggers={}", guidance.final_review_triggers),
    ]);
    Ok((lines.join("\n"), 0))
}

/// Derives sorted unique module groups touched by `--prev-sha` delta vs unchanged cumulative modules (T024).
fn derive_delta_affected_modules(
    delta_files: &[String],
    review_files: &[String],
) -> (String, String) {
    let mut delta_mods: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for p in delta_files {
        delta_mods.insert(get_raw_module_group(p));
    }
    let mut unchanged_mods: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for p in review_files {
        let g = get_raw_module_group(p);
        if !delta_mods.contains(&g) {
            unchanged_mods.insert(g);
        }
    }
    let aff = if delta_mods.is_empty() {
        "none".to_string()
    } else {
        delta_mods.into_iter().collect::<Vec<_>>().join(",")
    };
    let unch = if unchanged_mods.is_empty() {
        "none".to_string()
    } else {
        unchanged_mods.into_iter().collect::<Vec<_>>().join(",")
    };
    (aff, unch)
}

/// Derives deterministic targeted test suggestions for `scoped` diffs while preserving `full` fail-closed (T029).
fn derive_suggested_test_targets(
    repo_root: &Path,
    rec_scope: &str,
    rec_reason: &str,
    review_files: &[String],
    delta_files: &[String],
) -> String {
    if rec_scope == "full" {
        return "full".to_string();
    }
    let active: &[String] = if !delta_files.is_empty() {
        delta_files
    } else {
        review_files
    };
    if rec_reason == "noise_or_clean_only"
        || active.is_empty()
        || active.iter().all(|p| is_ordinary_doc_or_asset_path(p))
    {
        return "none".to_string();
    }
    let mut targets: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for raw in active {
        if is_ordinary_doc_or_asset_path(raw) {
            continue;
        }
        let norm = raw.replace('\\', "/");
        let low = norm.to_ascii_lowercase();
        let is_safe_target_token = |s: &str| -> bool {
            !s.is_empty()
                && !s.starts_with('-')
                && !s.chars().any(|c| {
                    c.is_whitespace()
                        || matches!(
                            c,
                            ',' | ';' | '|' | '&' | '$' | '`' | '"' | '\'' | '<' | '>' | '\0'
                        )
                })
        };
        if let Some(stem) = norm
            .strip_prefix("tests/")
            .and_then(|r| r.strip_suffix(".rs"))
        {
            if !stem.contains('/') && stem != "common" && is_safe_target_token(stem) {
                targets.insert(format!("cargo-test:{stem}"));
                continue;
            }
            return "full".to_string();
        }
        if low.starts_with("src/") && low.ends_with(".rs") {
            let mapped = if low.starts_with("src/hook/") {
                Some("hook_integration")
            } else if low.starts_with("src/adapters/") {
                Some("adapters_and_hosts")
            } else if low.starts_with("src/pr/") {
                Some("pr_feedback_lifecycle")
            } else if low == "src/guard/plan.rs" {
                Some("plan_intelligence")
            } else if low.starts_with("src/guard/runs") || low.starts_with("src/guard/packets") {
                Some("run_intelligence")
            } else if low == "src/guard/merge_policy.rs" {
                Some("merge_policy_security")
            } else if low == "src/guard/ledger.rs" {
                Some("review_convergence_acceptance")
            } else if low == "src/guard/worktree.rs" || low == "src/guard/paths.rs" {
                Some("state_home_worktrees")
            } else if low.starts_with("src/guard/") {
                Some("guard_security_and_behavior")
            } else {
                // Shared core modules (src/lib.rs, src/cli.rs, src/config.rs, src/fs.rs, src/git.rs, etc.) fail closed to full.
                None
            };
            if let Some(target) = mapped {
                if repo_root.join(format!("tests/{target}.rs")).is_file() {
                    targets.insert(format!("cargo-test:{target}"));
                    continue;
                }
            }
            return "full".to_string();
        }
        let is_js_ts_test = [
            ".test.ts",
            ".test.tsx",
            ".test.js",
            ".test.jsx",
            ".test.mts",
            ".test.cts",
            ".spec.ts",
            ".spec.tsx",
            ".spec.js",
            ".spec.jsx",
            ".spec.mts",
            ".spec.cts",
        ]
        .iter()
        .any(|ext| low.ends_with(ext));
        if is_js_ts_test && is_safe_target_token(&norm) {
            targets.insert(format!("vitest:{norm}"));
            continue;
        }
        // Fail closed on unknown stacks or non-test JS/TS modules without proven consumer closure.
        return "full".to_string();
    }
    if targets.is_empty() {
        "none".to_string()
    } else {
        targets.into_iter().collect::<Vec<_>>().join(",")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guard::test_support::{git_ok, init_test_repo};

    #[test]
    fn git_diff_header_parsing_handles_trailing_tabs_quotes_escapes_and_unicode() {
        assert_eq!(
            parse_git_diff_header_path("b/src/app.rs", "b/"),
            "src/app.rs"
        );
        assert_eq!(
            parse_git_diff_header_path("b/src/my app.rs\t", "b/"),
            "src/my app.rs"
        );
        assert_eq!(
            parse_git_diff_header_path("b/src/tài liệu tiếng Việt.rs\t", "b/"),
            "src/tài liệu tiếng Việt.rs"
        );
        assert_eq!(
            parse_git_diff_header_path(
                "\"b/src/t\\303\\240i li\\341\\273\\207u ti\\341\\272\\277ng Vi\\341\\273\\207t.rs\"\t",
                "b/",
            ),
            "src/tài liệu tiếng Việt.rs"
        );
        assert_eq!(
            parse_git_diff_header_path("\"b/src/café \\\"quoted\\\" file.rs\"\t", "b/"),
            "src/café \"quoted\" file.rs"
        );
        assert_eq!(
            parse_git_diff_header_path(
                "\"a/src/a \\\"q\\\" b.rs\"\t2026-12-16 00:00:00 +0000",
                "a/",
            ),
            "src/a \"q\" b.rs"
        );
        assert_eq!(
            parse_git_diff_header_path("\"b/src/a\\t\\\"q\\\".rs\"\t", "b/"),
            "src/a\t\"q\".rs"
        );
        assert_eq!(
            parse_git_diff_header_path("\"b/src/backslash\\\\file.rs\"\t", "b/"),
            "src/backslash/file.rs"
        );
        assert!(is_diff_dev_null("/dev/null"));
        assert!(is_diff_dev_null("/dev/null\t"));
        assert!(is_diff_dev_null("/dev/null\t2026-12-16 00:00:00 +0000"));
        assert!(!is_diff_dev_null("b/dev/null"));
    }

    #[test]
    fn real_git_diff_unicode_and_spaces_match_numstat_and_risk_signals() {
        let (repo, _state) = init_test_repo("f07-scope-prod");
        std::fs::create_dir_all(repo.path.join("src")).expect("create src");
        let space_file = "src/space mod.rs";
        let vn_file = "src/tài liệu tiếng Việt.rs";
        let del_file = "src/đã xóa file.rs";
        std::fs::write(repo.path.join(space_file), "pub fn s0() {}\n").unwrap();
        std::fs::write(repo.path.join(vn_file), "pub fn v0() {}\n").unwrap();
        std::fs::write(
            repo.path.join(del_file),
            "pub fn removed_auth() { let _ = verifyToken(); }\n",
        )
        .unwrap();
        git_ok(&repo.path, &["add", "."]);
        git_ok(&repo.path, &["commit", "-m", "base"]);
        let base_sha = git_ok(&repo.path, &["rev-parse", "HEAD"]);

        std::fs::write(
            repo.path.join(space_file),
            "pub fn s0() { let _ = requestAnimationFrame(); }\n",
        )
        .unwrap();
        std::fs::write(
            repo.path.join(vn_file),
            "pub fn v0() { let _ = verifyToken(); }\n",
        )
        .unwrap();
        std::fs::remove_file(repo.path.join(del_file)).unwrap();
        std::fs::write(
            repo.path.join("src/mới thêm file.rs"),
            "pub fn new_vn() {}\n",
        )
        .unwrap();

        let scope = collect_scope_data(&repo.path, &base_sha, "", &[], "DIFF_SCOPE_FAIL")
            .expect("collect scope");
        assert!(
            scope
                .file_signals
                .get(space_file)
                .is_some_and(|s| s.iter().any(|sig| sig == "perf_hot_path")),
            "expected perf_hot_path on '{space_file}', got {:?}",
            scope.file_signals
        );
        assert!(
            scope
                .file_signals
                .get(vn_file)
                .is_some_and(|s| s.iter().any(|sig| sig == "auth_security")),
            "expected auth_security on '{vn_file}', got {:?}",
            scope.file_signals
        );
        assert!(
            scope
                .file_signals
                .get(del_file)
                .is_some_and(|s| s.iter().any(|sig| sig == "auth_security")),
            "expected auth_security on deleted '{del_file}', got {:?}",
            scope.file_signals
        );
        assert!(scope.review_files.iter().any(|f| f == vn_file));
        assert!(scope.review_files.iter().any(|f| f == space_file));
        assert!(scope.review_files.iter().any(|f| f == del_file));
    }

    #[test]
    fn f09_real_git_diff_headers_match_numstat_for_both_quotepath_modes() {
        use std::collections::BTreeSet;
        use std::process::Command;

        let (repo, _state) = init_test_repo("f09-quotepath-modes");
        std::fs::create_dir_all(repo.path.join("src")).expect("create src");
        let normal_file = "src/normal_mod.rs";
        let space_file = "src/space mod.rs";
        let vn_file = "src/tài liệu tiếng Việt.rs";
        let del_file = "src/đã xóa file.rs";
        let add_file = "src/mới thêm file.rs";

        std::fs::write(repo.path.join(normal_file), "pub fn n0() {}\n").unwrap();
        std::fs::write(repo.path.join(space_file), "pub fn s0() {}\n").unwrap();
        std::fs::write(repo.path.join(vn_file), "pub fn v0() {}\n").unwrap();
        std::fs::write(repo.path.join(del_file), "pub fn d0() {}\n").unwrap();
        #[cfg(unix)]
        let quoted_file = "src/tài \"liệu\" file.rs";
        #[cfg(unix)]
        std::fs::write(repo.path.join(quoted_file), "pub fn q0() {}\n").unwrap();

        git_ok(&repo.path, &["add", "."]);
        git_ok(&repo.path, &["commit", "-m", "base"]);
        let base_sha = git_ok(&repo.path, &["rev-parse", "HEAD"]);

        std::fs::write(repo.path.join(normal_file), "pub fn n1() {}\n").unwrap();
        std::fs::write(repo.path.join(space_file), "pub fn s1() {}\n").unwrap();
        std::fs::write(repo.path.join(vn_file), "pub fn v1() {}\n").unwrap();
        std::fs::remove_file(repo.path.join(del_file)).unwrap();
        std::fs::write(repo.path.join(add_file), "pub fn a1() {}\n").unwrap();
        #[cfg(unix)]
        std::fs::write(repo.path.join(quoted_file), "pub fn q1() {}\n").unwrap();
        git_ok(&repo.path, &["add", "-A"]);

        // Ground truth from `--numstat -z` (always unquoted literal UTF-8 paths).
        let ns_out = Command::new("git")
            .args(["-C"])
            .arg(&repo.path)
            .args([
                "-c",
                "core.quotepath=false",
                "diff",
                "--no-ext-diff",
                "--no-renames",
                "--numstat",
                "-z",
                &base_sha,
            ])
            .output()
            .expect("git numstat -z");
        assert!(ns_out.status.success());
        let expected_paths: BTreeSet<String> = ns_out
            .stdout
            .split(|&b| b == 0)
            .filter(|tok| !tok.is_empty())
            .filter_map(|tok| {
                let s = String::from_utf8_lossy(tok);
                let p = s.splitn(3, '\t').nth(2)?;
                Some(normalize_path_value(p))
            })
            .collect();
        assert!(expected_paths.contains(normal_file));
        assert!(expected_paths.contains(space_file));
        assert!(expected_paths.contains(vn_file));
        assert!(expected_paths.contains(del_file));
        assert!(expected_paths.contains(add_file));
        #[cfg(unix)]
        assert!(expected_paths.contains(quoted_file));

        // Invoke raw `git` directly (bypassing `run_git`'s forced `core.quotepath=false`)
        // to prove both octal C-quoted (`true`) and literal UTF-8 (`false`) real Git diffs match.
        for qp in ["true", "false"] {
            let qp_arg = format!("core.quotepath={qp}");
            let diff_out = Command::new("git")
                .args(["-C"])
                .arg(&repo.path)
                .args([
                    "-c",
                    &qp_arg,
                    "-c",
                    "diff.noprefix=false",
                    "-c",
                    "diff.mnemonicPrefix=false",
                    "-c",
                    "diff.srcPrefix=a/",
                    "-c",
                    "diff.dstPrefix=b/",
                    "diff",
                    "--no-ext-diff",
                    "--no-renames",
                    "-U0",
                    &base_sha,
                ])
                .output()
                .expect("raw git diff");
            assert!(diff_out.status.success());
            let txt = String::from_utf8_lossy(&diff_out.stdout);
            if qp == "true" {
                assert!(
                    txt.contains("\\303\\240"),
                    "core.quotepath=true must actually emit octal UTF-8 quotes:\n{txt}"
                );
            } else {
                assert!(
                    txt.contains("b/src/tài liệu tiếng Việt.rs"),
                    "core.quotepath=false must emit literal UTF-8 headers:\n{txt}"
                );
                assert!(
                    txt.contains("b/src/space mod.rs\t") || txt.contains("b/src/tài "),
                    "core.quotepath=false should preserve raw space headers:\n{txt}"
                );
            }

            let mut parsed = BTreeSet::new();
            let mut old_p = String::new();
            let mut in_hunk = false;
            for line in txt.lines() {
                if line.starts_with("diff --git ") {
                    old_p.clear();
                    in_hunk = false;
                    continue;
                }
                if !in_hunk {
                    if let Some(rest) = line.strip_prefix("--- ") {
                        old_p = if !is_diff_dev_null(rest) {
                            parse_git_diff_header_path(rest, "a/")
                        } else {
                            String::new()
                        };
                    } else if let Some(rest) = line.strip_prefix("+++ ") {
                        let p = if !is_diff_dev_null(rest) {
                            parse_git_diff_header_path(rest, "b/")
                        } else {
                            old_p.clone()
                        };
                        if !p.is_empty() {
                            parsed.insert(p);
                        }
                    } else if line.starts_with("@@ ") {
                        in_hunk = true;
                    }
                }
            }
            assert_eq!(
                parsed, expected_paths,
                "F09 quotepath={qp}: diff header paths must match --numstat -z exactly"
            );
        }
    }

    #[test]
    fn verify_scope_distinguishes_ordinary_docs_800_801_from_behavioral_instructions() {
        let sizing = ReviewSizingConfig::default();
        let doc_only = vec!["docs/guide.md".to_string()];

        // Ordinary doc at 800 lines (M) and 801 lines (L) both remain scoped.
        let size_800 = get_tshirt_size_with_thresholds(1, 800, &sizing);
        let size_801 = get_tshirt_size_with_thresholds(1, 801, &sizing);
        assert_eq!(size_800, "M");
        assert_eq!(size_801, "L");
        assert_eq!(
            recommend_verify_scope(size_800, "LOW", &doc_only, &[]),
            ("scoped", "docs_or_tests_only")
        );
        assert_eq!(
            recommend_verify_scope(size_801, "LOW", &doc_only, &[]),
            ("scoped", "docs_or_tests_only")
        );

        // One-line change to reviewer or harness behavioral instructions must escalate to full.
        for path in [
            "agents/b3-reviewer.md",
            "AGENTS.md",
            "AGENTS.override.md",
            "packages/web/AGENTS.override.md",
            "CLAUDE.local.md",
            "rules/verification.md",
            "packages/api/rules/auth.md",
            "commands/b3-ship.md",
            "workflows/ship.md",
            "review-loop/strategy.md",
            "skills/engineering/code-review/SKILL.md",
            "adapters/command-skills/b3-review/SKILL.md",
            ".cursor/rules/review.mdc",
            ".cursor/skills/custom/skill.txt",
            ".github/instructions/api.instructions.md",
            "packages/web/AGENTS.md",
        ] {
            let size_1 = get_tshirt_size_with_thresholds(1, 1, &sizing);
            assert_eq!(
                recommend_verify_scope(size_1, "LOW", &[path.to_string()], &[]),
                ("full", "instruction_contract_change"),
                "expected instruction_contract_change for {path}"
            );
        }
        assert!(test_contract_path(r"src\contracts\types.rs"));

        // README files remain ordinary documentation unless combined with full triggers.
        assert_eq!(
            recommend_verify_scope("L", "LOW", &["README.md".to_string()], &[]),
            ("scoped", "docs_or_tests_only")
        );
        // Critical risk, manifests, shared contracts, and mixed broad code+doc changes stay full.
        assert_eq!(
            recommend_verify_scope("M", "CRITICAL", &doc_only, &[]),
            ("full", "critical_risk")
        );
        assert_eq!(
            recommend_verify_scope(
                "L",
                "LOW",
                &doc_only,
                &[".github/workflows/ci.yml".to_string()]
            ),
            ("full", "manifest_or_config_change")
        );
        assert_eq!(
            recommend_verify_scope(
                "L",
                "LOW",
                &["docs/guide.md".to_string(), "src/lib.rs".to_string()],
                &[]
            ),
            ("full", "broad_diff_size")
        );
    }

    #[test]
    fn v2911_w9_w10_delta_modules_and_suggested_test_targets() {
        // T024: delta affected vs unchanged modules
        let review = vec![
            "src/hook/install.rs".to_string(),
            "src/adapters/product.rs".to_string(),
            "docs/roadmap.md".to_string(),
        ];
        let delta = vec!["src/hook/install.rs".to_string()];
        let (aff, unch) = derive_delta_affected_modules(&delta, &review);
        assert_eq!(aff, "src/hook");
        assert!(unch.contains("src/adapters") && unch.contains("docs"));

        let repo_root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let external_repo = Path::new("__nonexistent_external_repo__");
        // T029: deterministic suggested_test_targets
        assert_eq!(
            derive_suggested_test_targets(repo_root, "full", "critical_risk", &review, &delta),
            "full"
        );
        assert_eq!(
            derive_suggested_test_targets(
                repo_root,
                "scoped",
                "docs_or_tests_only",
                &["docs/roadmap.md".to_string()],
                &[]
            ),
            "none"
        );
        assert_eq!(
            derive_suggested_test_targets(
                repo_root,
                "scoped",
                "localized_scope",
                &["src/hook/install.rs".to_string()],
                &[]
            ),
            "cargo-test:hook_integration"
        );
        // External Rust repo without tests/hook_integration.rs fails closed to full
        assert_eq!(
            derive_suggested_test_targets(
                external_repo,
                "scoped",
                "localized_scope",
                &["src/hook/install.rs".to_string()],
                &[]
            ),
            "full"
        );
        // Shared core modules (src/lib.rs, src/fs.rs) fail closed to full
        assert_eq!(
            derive_suggested_test_targets(
                repo_root,
                "scoped",
                "localized_scope",
                &["src/lib.rs".to_string()],
                &[]
            ),
            "full"
        );
        assert_eq!(
            derive_suggested_test_targets(
                repo_root,
                "scoped",
                "localized_scope",
                &["src/ui/Button.test.tsx".to_string()],
                &[]
            ),
            "vitest:src/ui/Button.test.tsx"
        );
        // Non-test TS/JS module without proven consumer closure fails closed to full
        assert_eq!(
            derive_suggested_test_targets(
                repo_root,
                "scoped",
                "localized_scope",
                &["src/ui/Button.tsx".to_string()],
                &[]
            ),
            "full"
        );
    }
}
