use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::config::{
    resolve_effective_state_config, resolve_effective_state_from_config, StateConfig, StateLocation,
};
use crate::error::{fail, B3Error};
use crate::fs::{
    expand_windows_long_existing_prefix, find_reparse_in_path_hierarchy, has_reparse_in_path_steps,
    is_reparse_or_symlink, norm_cmp_path, normalize_repo_root, read_small_nonlink_file,
    remove_dir_tree_safely, resolve_safe_repo_write_path, sha256_bytes_hex, sort_ordinal,
    strip_windows_verbatim_prefix, write_atomic_lf,
};
use crate::git::{find_git_top_level_pure_fs, resolve_verified_git_common_dir_pure_fs, run_git};
use crate::json::{parse_json, JsonValue};

/// Ownership classification of a relative path inside a repository's shared state directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StatePathClass {
    /// Managed exclusively by native `b3` commands (`repo.json`, `current/*`, `meta.json`, root files).
    NativeOwned,
    /// Verification or evidence manifest path (`<ns>/runs/<run_id>/evidence/...`, `*.verify`, `review-ledger*.md`, `sources.manifest`).
    Evidence,
    /// Worktree-owned agent artifact inside `<ns>/runs/<run_id>/...` (excluding protected proof/native files).
    AgentRunFile { namespace: String, run_id: String },
}

fn is_protected_run_proof_file(leaf: &str) -> bool {
    let lower = leaf.to_ascii_lowercase();
    lower.ends_with(".verify")
        || (lower.starts_with("review-ledger") && lower.ends_with(".md"))
        || lower == "sources.manifest"
}

/// Classifies a normalized forward-slash path relative to `<state_root>`.
pub fn classify_state_rel_path(rel_slash: &str) -> StatePathClass {
    let segs: Vec<&str> = rel_slash.split('/').filter(|s| !s.is_empty()).collect();
    if segs.len() >= 4
        && (segs[0].eq_ignore_ascii_case("ship") || segs[0].eq_ignore_ascii_case("research-ship"))
        && segs[1].eq_ignore_ascii_case("runs")
        && valid_run_id(segs[2])
    {
        if segs[3].eq_ignore_ascii_case("evidence")
            || (segs.len() == 4 && is_protected_run_proof_file(segs[3]))
        {
            return StatePathClass::Evidence;
        }
        if segs[3].eq_ignore_ascii_case("meta.json") && segs.len() == 4 {
            return StatePathClass::NativeOwned;
        }
        return StatePathClass::AgentRunFile {
            namespace: segs[0].to_ascii_lowercase(),
            run_id: segs[2].to_string(),
        };
    }
    StatePathClass::NativeOwned
}

fn canonical_key_string(path: &Path) -> String {
    let resolved =
        fs::canonicalize(path).unwrap_or_else(|_| expand_windows_long_existing_prefix(path));
    let s = strip_windows_verbatim_prefix(&resolved.to_string_lossy());
    if cfg!(windows) {
        s.to_ascii_lowercase()
    } else {
        s
    }
}

fn effective_wt_root(repo_root: &Path) -> PathBuf {
    find_git_top_level_pure_fs(repo_root).unwrap_or_else(|| repo_root.to_path_buf())
}

fn resolve_repo_name_and_common_key(
    repo_root: &Path,
) -> Result<(String, Option<String>, String), B3Error> {
    let wt_root = effective_wt_root(repo_root);
    let dot_git_exists = fs::symlink_metadata(wt_root.join(".git")).is_ok();
    if let Some(common_dir) = resolve_verified_git_common_dir_pure_fs(&wt_root) {
        let common_disp = strip_windows_verbatim_prefix(
            &fs::canonicalize(&common_dir)
                .unwrap_or_else(|_| expand_windows_long_existing_prefix(&common_dir))
                .to_string_lossy(),
        );
        let common_norm = if cfg!(windows) {
            common_disp.to_ascii_lowercase()
        } else {
            common_disp.clone()
        };
        let raw_name = if common_dir
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case(".git"))
        {
            common_dir
                .parent()
                .unwrap_or(&wt_root)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("repo")
        } else {
            let leaf = common_dir
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("repo");
            leaf.strip_suffix(".git")
                .or_else(|| leaf.strip_suffix(".GIT"))
                .filter(|s| !s.is_empty())
                .unwrap_or(leaf)
        };
        let clean = sanitized_slug(raw_name);
        let repo_name = if clean.is_empty() {
            "repo".to_string()
        } else {
            clean
        };
        return Ok((repo_name, Some(common_disp), common_norm));
    }

    if dot_git_exists {
        return Err(fail(
            "STATE_UNSAFE: invalid or unverified git repository/worktree identity",
            1,
        ));
    }

    let key = canonical_key_string(&wt_root);
    let raw_name = wt_root
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("repo");
    let clean = sanitized_slug(raw_name);
    let repo_name = if clean.is_empty() {
        "repo".to_string()
    } else {
        clean
    };
    Ok((repo_name, None, key))
}

fn state_root_from_location(
    repo_root: &Path,
    loc: StateLocation,
    base_state_dir: PathBuf,
) -> Result<Option<PathBuf>, B3Error> {
    if loc == StateLocation::Repo {
        return Ok(None);
    }

    if has_reparse_in_path_steps(&base_state_dir, &base_state_dir) {
        return Err(fail(
            format!(
                "STATE_UNSAFE: base state directory has symlink/reparse point: {}",
                base_state_dir.display()
            ),
            1,
        ));
    }

    let (repo_name, common_disp, key_input) = resolve_repo_name_and_common_key(repo_root)?;
    let digest = sha256_bytes_hex(key_input.as_bytes());
    let repo_key = format!("{repo_name}-{}", &digest[..16]);
    let state_root = base_state_dir.join(&repo_key);
    if is_reparse_or_symlink(&state_root) {
        return Err(fail(
            format!(
                "STATE_UNSAFE: repo state directory is a symlink/reparse point: {}",
                state_root.display()
            ),
            1,
        ));
    }
    let repo_json = state_root.join("repo.json");
    if let (Some(expected_common), Some(raw_json)) =
        (common_disp.as_deref(), read_small_nonlink_file(&repo_json))
    {
        if let Ok(JsonValue::Object(entries)) = parse_json(&raw_json) {
            if let Some(JsonValue::String(recorded_common)) = entries
                .iter()
                .find(|(k, _)| k == "gitCommonDir")
                .map(|(_, v)| v)
            {
                if norm_cmp_path(Path::new(recorded_common))
                    != norm_cmp_path(Path::new(expected_common))
                {
                    return Err(fail(
                        format!(
                            "STATE_UNSAFE: repo state directory belongs to another repository ({})",
                            state_root.display()
                        ),
                        1,
                    ));
                }
            }
        }
    }
    Ok(Some(state_root))
}

/// Resolves the shared per-repo directory under `~/.b3/state/<repo-key>` when
/// `[state].location == "home"`; returns `Ok(None)` in `"repo"` mode (0 Git subprocesses).
pub fn resolve_repo_state_root(repo_root: &Path) -> Result<Option<PathBuf>, B3Error> {
    let (loc, base_state_dir) = resolve_effective_state_config(Some(repo_root))?;
    state_root_from_location(repo_root, loc, base_state_dir)
}

/// Resolves the shared repo state root from an already-parsed `StateConfig` (0 extra TOML reads,
/// 0 Git subprocesses, suitable for Tier-0 hot-path hooks).
pub fn resolve_repo_state_root_with_config(
    repo_root: &Path,
    state_cfg: &StateConfig,
) -> Result<Option<PathBuf>, B3Error> {
    let (loc, base_state_dir) = resolve_effective_state_from_config(state_cfg)?;
    state_root_from_location(repo_root, loc, base_state_dir)
}

/// Resolves an artifact path contained either inside `repo_root` OR inside a run directory under
/// this repository's configured `[state]` directory (never native-owned `repo.json`/`current/`/`meta.json`).
pub fn resolve_safe_artifact_path(repo_root: &Path, path_arg: &str) -> Option<(PathBuf, String)> {
    let state_root = resolve_repo_state_root(repo_root).ok().flatten();
    if let Some((full, rel)) = resolve_safe_repo_write_path(repo_root, path_arg) {
        if let Some(ref sr) = state_root {
            let full_slash = strip_windows_verbatim_prefix(&full.to_string_lossy());
            if let Some((_, sr_rel)) = resolve_safe_repo_write_path(sr, &full_slash) {
                if classify_state_rel_path(&sr_rel) == StatePathClass::NativeOwned {
                    return None;
                }
            }
        }
        return Some((full, rel));
    }
    if !Path::new(path_arg.trim()).is_absolute() {
        return None;
    }
    let state_root = state_root?;
    let (full, rel) = resolve_safe_repo_write_path(&state_root, path_arg)?;
    if classify_state_rel_path(&rel) == StatePathClass::NativeOwned {
        return None;
    }
    let full_slash = strip_windows_verbatim_prefix(&full.to_string_lossy());
    Some((full, full_slash))
}

fn worktree_key(repo_root: &Path) -> String {
    let wt_root = effective_wt_root(repo_root);
    let norm = canonical_key_string(&wt_root);
    sha256_bytes_hex(norm.as_bytes())[..12].to_string()
}

/// Pure-FS lookup returning the active run ID owned by `repo_root` inside `state_root`.
pub fn active_worktree_run_id_pure_fs(
    state_root: &Path,
    repo_root: &Path,
    namespace: &str,
) -> Option<String> {
    let ns_dir = state_root.join(namespace);
    let current_dir = ns_dir.join("current");
    let cur_file = current_dir.join(worktree_key(repo_root));
    if is_reparse_or_symlink(state_root)
        || is_reparse_or_symlink(&ns_dir)
        || is_reparse_or_symlink(&current_dir)
        || is_reparse_or_symlink(&cur_file)
    {
        return None;
    }
    let id = read_current_run_id_file(&cur_file)?;
    valid_run_id(&id).then_some(id)
}

struct RunLayout {
    ns_trim: String,
    ns_dir: PathBuf,
    runs_dir: PathBuf,
    current_file: PathBuf,
    current_dir: Option<PathBuf>,
    state_root: Option<PathBuf>,
    legacy_rel_prefix: Option<String>,
}

impl RunLayout {
    fn resolve(repo_root: &Path, namespace: &str, err_prefix: &str) -> Result<Self, B3Error> {
        let trimmed = if namespace.trim().is_empty() {
            "ship"
        } else {
            namespace.trim()
        };
        if !matches!(trimmed, "ship" | "research-ship") {
            return Err(fail(format!("INVALID_NAMESPACE: {trimmed}"), 1));
        }
        let ns_trim = trimmed.to_string();

        if let Some(state_root) = resolve_repo_state_root(repo_root)? {
            let ns_dir = state_root.join(&ns_trim);
            let runs_dir = ns_dir.join("runs");
            let current_dir = ns_dir.join("current");
            let current_file = current_dir.join(worktree_key(repo_root));
            if is_reparse_or_symlink(&state_root)
                || find_reparse_in_path_hierarchy(&state_root).is_some()
                || is_reparse_or_symlink(&ns_dir)
                || is_reparse_or_symlink(&runs_dir)
                || is_reparse_or_symlink(&current_dir)
                || is_reparse_or_symlink(&current_file)
            {
                return Err(fail(format!("{err_prefix}: runs directory is a link"), 1));
            }
            Ok(Self {
                ns_trim,
                ns_dir,
                runs_dir,
                current_file,
                current_dir: Some(current_dir),
                state_root: Some(state_root),
                legacy_rel_prefix: None,
            })
        } else {
            let dot_b3 = repo_root.join(".b3");
            let ns_dir = dot_b3.join(&ns_trim);
            let runs_dir = ns_dir.join("runs");
            let current_file = ns_dir.join("CURRENT");
            if is_reparse_or_symlink(&dot_b3)
                || is_reparse_or_symlink(&ns_dir)
                || is_reparse_or_symlink(&runs_dir)
                || is_reparse_or_symlink(&current_file)
            {
                return Err(fail(format!("{err_prefix}: runs directory is a link"), 1));
            }
            let legacy_rel_prefix = Some(format!(".b3/{ns_trim}"));
            Ok(Self {
                ns_trim,
                ns_dir,
                runs_dir,
                current_file,
                current_dir: None,
                state_root: None,
                legacy_rel_prefix,
            })
        }
    }

    fn format_run_output(&self, run_id: &str) -> String {
        if let Some(ref rel) = self.legacy_rel_prefix {
            format!("{rel}/runs/{run_id}")
        } else {
            strip_windows_verbatim_prefix(&self.runs_dir.join(run_id).to_string_lossy())
        }
    }
}

struct StateLockGuard {
    path: PathBuf,
    token: String,
}

impl StateLockGuard {
    fn acquire(lock_dir: &Path, err_prefix: &str) -> Result<Self, B3Error> {
        let lock_path = lock_dir.join(".state.lock");
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let token = format!("pid={};nonce={nanos}", std::process::id());
        for _ in 0..200 {
            if is_reparse_or_symlink(&lock_path) {
                return Err(fail(
                    format!("{err_prefix}: state lock is a symlink/reparse point"),
                    1,
                ));
            }
            match OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&lock_path)
            {
                Ok(mut f) => {
                    let _ = f.write_all(token.as_bytes());
                    return Ok(Self {
                        path: lock_path,
                        token,
                    });
                }
                Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                    if let Ok(meta) = fs::symlink_metadata(&lock_path) {
                        let stale = meta
                            .modified()
                            .ok()
                            .and_then(|m| SystemTime::now().duration_since(m).ok())
                            .is_some_and(|age| age > Duration::from_secs(30));
                        if stale {
                            let stale_tok = read_small_nonlink_file(&lock_path);
                            if stale_tok.is_some()
                                && read_small_nonlink_file(&lock_path) == stale_tok
                            {
                                let _ = fs::remove_file(&lock_path);
                                continue;
                            }
                        }
                    }
                    std::thread::sleep(Duration::from_millis(25));
                }
                Err(e) => {
                    return Err(fail(
                        format!("{err_prefix}: failed to acquire state lock: {e}"),
                        1,
                    ));
                }
            }
        }
        Err(fail(
            format!("{err_prefix}: timed out waiting for state lock"),
            1,
        ))
    }
}

impl Drop for StateLockGuard {
    fn drop(&mut self) {
        if read_small_nonlink_file(&self.path).as_deref() == Some(self.token.as_str()) {
            let _ = fs::remove_file(&self.path);
        }
    }
}

const MAX_RUN_SUFFIX: u32 = 10_000;

fn allocate_run_dir(runs_dir: &Path, base_id: &str) -> Result<(String, PathBuf), B3Error> {
    let mut suffix = 1u32;
    loop {
        if suffix > MAX_RUN_SUFFIX {
            return Err(fail(
                format!("NEW_RUN_FAIL: exhausted run suffix attempts for '{base_id}'"),
                1,
            ));
        }
        let cand = if suffix == 1 {
            base_id.to_string()
        } else {
            format!("{base_id}-{suffix}")
        };
        let dir = runs_dir.join(&cand);
        match fs::create_dir(&dir) {
            Ok(()) => return Ok((cand, dir)),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                suffix = suffix.checked_add(1).ok_or_else(|| {
                    fail(
                        format!("NEW_RUN_FAIL: exhausted run suffix attempts for '{base_id}'"),
                        1,
                    )
                })?;
            }
            Err(e) => {
                return Err(fail(
                    format!("NEW_RUN_FAIL: failed to create run directory: {e}"),
                    1,
                ));
            }
        }
    }
}

fn sanitized_slug(raw_slug: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = true;
    for ch in raw_slug.chars() {
        let lower = ch.to_ascii_lowercase();
        if lower.is_ascii_alphanumeric() {
            out.push(lower);
            prev_dash = false;
        } else if !prev_dash {
            out.push('-');
            prev_dash = true;
        }
    }
    let trimmed = out.trim_matches('-');
    let truncated = if trimmed.len() > 40 {
        &trimmed[..40]
    } else {
        trimmed
    };
    truncated.trim_matches('-').to_string()
}

fn valid_run_id(id: &str) -> bool {
    if id.is_empty() || id.contains("..") || id.contains('/') || id.contains('\\') {
        return false;
    }
    let mut chars = id.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_alphanumeric() {
        return false;
    }
    chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

fn valid_timestamp(ts: &str) -> bool {
    let b = ts.as_bytes();
    b.len() == 13
        && b[..8].iter().all(|c| c.is_ascii_digit())
        && b[8] == b'-'
        && b[9..13].iter().all(|c| c.is_ascii_digit())
}

fn current_local_timestamp() -> Result<String, B3Error> {
    #[cfg(windows)]
    {
        #[repr(C)]
        struct SystemTime {
            year: u16,
            month: u16,
            day_of_week: u16,
            day: u16,
            hour: u16,
            minute: u16,
            second: u16,
            milliseconds: u16,
        }
        extern "system" {
            fn GetLocalTime(lp_system_time: *mut SystemTime);
        }
        let mut st = SystemTime {
            year: 0,
            month: 0,
            day_of_week: 0,
            day: 0,
            hour: 0,
            minute: 0,
            second: 0,
            milliseconds: 0,
        };
        // SAFETY: `GetLocalTime` writes a valid `SYSTEMTIME` struct provided by caller.
        unsafe {
            GetLocalTime(&mut st);
        }
        Ok(format!(
            "{:04}{:02}{:02}-{:02}{:02}",
            st.year, st.month, st.day, st.hour, st.minute
        ))
    }

    #[cfg(unix)]
    {
        #[repr(C)]
        struct Tm {
            tm_sec: core::ffi::c_int,
            tm_min: core::ffi::c_int,
            tm_hour: core::ffi::c_int,
            tm_mday: core::ffi::c_int,
            tm_mon: core::ffi::c_int,
            tm_year: core::ffi::c_int,
            tm_wday: core::ffi::c_int,
            tm_yday: core::ffi::c_int,
            tm_isdst: core::ffi::c_int,
            tm_gmtoff: core::ffi::c_long,
            tm_zone: *const core::ffi::c_char,
        }
        extern "C" {
            fn time(tloc: *mut core::ffi::c_long) -> core::ffi::c_long;
            fn localtime_r(timep: *const core::ffi::c_long, result: *mut Tm) -> *mut Tm;
        }
        let mut now: core::ffi::c_long = 0;
        // SAFETY: `now` is a valid aligned stack slot for `time`.
        let t = unsafe { time(&mut now) };
        if t == -1 {
            return Err(fail("NEW_RUN_FAIL: unable to read clock", 1));
        }
        let mut tm = Tm {
            tm_sec: 0,
            tm_min: 0,
            tm_hour: 0,
            tm_mday: 0,
            tm_mon: 0,
            tm_year: 0,
            tm_wday: 0,
            tm_yday: 0,
            tm_isdst: 0,
            tm_gmtoff: 0,
            tm_zone: core::ptr::null(),
        };
        // SAFETY: `now` and `tm` are valid pointers for `localtime_r`.
        let ptr = unsafe { localtime_r(&now, &mut tm) };
        if ptr.is_null() {
            return Err(fail("NEW_RUN_FAIL: unable to format local timestamp", 1));
        }
        let ts = format!(
            "{:04}{:02}{:02}-{:02}{:02}",
            tm.tm_year + 1900,
            tm.tm_mon + 1,
            tm.tm_mday,
            tm.tm_hour,
            tm.tm_min
        );
        if !valid_timestamp(&ts) {
            return Err(fail("NEW_RUN_FAIL: unable to format local timestamp", 1));
        }
        Ok(ts)
    }

    #[cfg(not(any(windows, unix)))]
    {
        Err(fail(
            "NEW_RUN_FAIL: unsupported target platform for local timestamp",
            1,
        ))
    }
}

fn read_current_run_id_file(cur_file: &Path) -> Option<String> {
    if !cur_file.is_file() || is_reparse_or_symlink(cur_file) {
        return None;
    }
    fs::read_to_string(cur_file)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn read_meta_worktree_root(run_dir: &Path) -> Option<String> {
    let raw = read_small_nonlink_file(&run_dir.join("meta.json"))?;
    let val = parse_json(&raw).ok()?;
    let wt = val.get("worktreeRoot")?.as_str()?.trim().to_string();
    (!wt.is_empty()).then_some(wt)
}

fn is_worktree_missing(wt_root: &str) -> bool {
    matches!(fs::symlink_metadata(wt_root), Err(e) if e.kind() == ErrorKind::NotFound)
}

fn read_git_head_info(repo_root: &Path) -> (Option<String>, Option<String>) {
    let no_env: [(&str, &str); 0] = [];
    let branch = run_git(
        repo_root,
        &["rev-parse", "--abbrev-ref", "HEAD"],
        &no_env,
        None,
    )
    .ok()
    .filter(|r| r.exit_code == 0)
    .map(|r| String::from_utf8_lossy(&r.stdout).trim().to_string())
    .filter(|s| !s.is_empty());
    let base_sha = run_git(repo_root, &["rev-parse", "HEAD"], &no_env, None)
        .ok()
        .filter(|r| r.exit_code == 0)
        .map(|r| String::from_utf8_lossy(&r.stdout).trim().to_string())
        .filter(|s| !s.is_empty());
    (branch, base_sha)
}

fn write_run_metadata(
    repo_root: &Path,
    state_root: &Path,
    ns_trim: &str,
    run_id: &str,
    run_dir: &Path,
    branch: Option<String>,
    base_sha: Option<String>,
) -> Result<(), B3Error> {
    let wt_root = effective_wt_root(repo_root);
    let (repo_name, common_dir, _) = resolve_repo_name_and_common_key(&wt_root)?;
    let repo_json_path = state_root.join("repo.json");
    if !repo_json_path.exists() && !is_reparse_or_symlink(&repo_json_path) {
        let repo_obj = JsonValue::Object(vec![
            ("repoName".to_string(), JsonValue::String(repo_name)),
            (
                "gitCommonDir".to_string(),
                common_dir.map(JsonValue::String).unwrap_or(JsonValue::Null),
            ),
        ]);
        let _ = write_atomic_lf(&repo_json_path, &(repo_obj.to_json_pretty() + "\n"));
    }

    let wt_disp = strip_windows_verbatim_prefix(
        &fs::canonicalize(&wt_root)
            .unwrap_or_else(|_| wt_root.clone())
            .to_string_lossy(),
    );

    let meta_obj = JsonValue::Object(vec![
        ("runId".to_string(), JsonValue::String(run_id.to_string())),
        (
            "namespace".to_string(),
            JsonValue::String(ns_trim.to_string()),
        ),
        ("worktreeRoot".to_string(), JsonValue::String(wt_disp)),
        (
            "branch".to_string(),
            branch.map(JsonValue::String).unwrap_or(JsonValue::Null),
        ),
        (
            "baseSha".to_string(),
            base_sha.map(JsonValue::String).unwrap_or(JsonValue::Null),
        ),
    ]);
    write_atomic_lf(
        &run_dir.join("meta.json"),
        &(meta_obj.to_json_pretty() + "\n"),
    )
}

fn read_run_status(run_dir: &Path) -> String {
    let prog = run_dir.join("progress.md");
    let Ok(raw) = fs::read_to_string(prog) else {
        return "unknown".to_string();
    };
    for line in raw.lines() {
        if let Some(after_dash) = line.strip_prefix('-') {
            let trimmed = after_dash.trim_start_matches([' ', '\t']);
            if let Some(after_key) = trimmed.strip_prefix("run_status:") {
                let val = after_key.trim();
                if !val.is_empty() {
                    return val.to_string();
                }
            }
        }
    }
    "unknown".to_string()
}

fn list_non_link_dir_names_desc(dir: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names = Vec::new();
    for entry in entries.flatten() {
        let p = entry.path();
        if is_reparse_or_symlink(&p) {
            continue;
        }
        if let Ok(meta) = fs::symlink_metadata(&p) {
            if meta.is_dir() {
                if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                    names.push(name.to_string());
                }
            }
        }
    }
    sort_ordinal(names, true)
}

/// Creates a new run directory under `.b3/<namespace>/runs/<id>` (or
/// `~/.b3/state/<repo-key>/<namespace>/runs/<id>` when `[state].location == "home"`)
/// and updates the worktree's `CURRENT` pointer.
pub fn new_run(
    repo_root_raw: &str,
    slug: &str,
    timestamp: &str,
    namespace: &str,
) -> Result<String, B3Error> {
    if slug.trim().is_empty() {
        return Err(fail("NEW_RUN_FAIL: missing --slug", 1));
    }
    let clean_slug = sanitized_slug(slug);
    if clean_slug.is_empty() {
        return Err(fail("NEW_RUN_FAIL: slug has no alphanumeric characters", 1));
    }

    let ts = if timestamp.is_empty() {
        current_local_timestamp()?
    } else {
        timestamp.trim().to_string()
    };
    if !valid_timestamp(&ts) {
        return Err(fail(
            format!("NEW_RUN_FAIL: invalid timestamp '{ts}' (expected YYYYMMDD-HHMM)"),
            1,
        ));
    }

    let root = normalize_repo_root(repo_root_raw)?;
    let layout = RunLayout::resolve(&root, namespace, "NEW_RUN_FAIL")?;
    let base_id = format!("{ts}-{clean_slug}");

    fs::create_dir_all(&layout.runs_dir).map_err(|e| {
        fail(
            format!("NEW_RUN_FAIL: failed to create runs directory: {e}"),
            1,
        )
    })?;
    if let Some(ref cdir) = layout.current_dir {
        fs::create_dir_all(cdir).map_err(|e| {
            fail(
                format!("NEW_RUN_FAIL: failed to create current directory: {e}"),
                1,
            )
        })?;
    }

    let (branch, base_sha) = if layout.state_root.is_some() {
        read_git_head_info(&root)
    } else {
        (None, None)
    };

    let _lock = if layout.state_root.is_some() {
        Some(StateLockGuard::acquire(&layout.ns_dir, "NEW_RUN_FAIL")?)
    } else {
        None
    };

    let (candidate, run_dir) = allocate_run_dir(&layout.runs_dir, &base_id)?;
    if let Some(ref sr) = layout.state_root {
        write_run_metadata(
            &root,
            sr,
            &layout.ns_trim,
            &candidate,
            &run_dir,
            branch,
            base_sha,
        )?;
    }
    write_atomic_lf(&layout.current_file, &format!("{candidate}\n"))?;
    Ok(candidate)
}

/// Resolves the run directory path (from `CURRENT` or `--run-id`).
/// When `set_current` is true (requires `--run-id`), adopts the run as the current
/// worktree's active run after verifying no other live worktree owns it.
pub fn resolve_run(
    repo_root_raw: &str,
    run_id: &str,
    namespace: &str,
    set_current: bool,
) -> Result<String, B3Error> {
    let root = normalize_repo_root(repo_root_raw)?;
    let layout = RunLayout::resolve(&root, namespace, "RESOLVE_FAIL")?;

    if !run_id.is_empty() {
        let trimmed = run_id.trim();
        if !valid_run_id(trimmed) {
            return Err(fail(format!("RESOLVE_FAIL: invalid run id '{run_id}'"), 1));
        }
        let target = layout.runs_dir.join(trimmed);
        if target.is_dir() && !is_reparse_or_symlink(&target) {
            if set_current {
                if let Some(ref cdir) = layout.current_dir {
                    fs::create_dir_all(cdir).map_err(|e| {
                        fail(
                            format!("RESOLVE_FAIL: failed to create current directory: {e}"),
                            1,
                        )
                    })?;
                }
                let _lock = if layout.state_root.is_some() {
                    Some(StateLockGuard::acquire(&layout.ns_dir, "RESOLVE_FAIL")?)
                } else {
                    None
                };
                if let Some(ref cdir) = layout.current_dir {
                    let own_key = worktree_key(&root);
                    let (_, stale_ptrs) = scan_current_pointers(cdir, &layout.runs_dir, &own_key)
                        .map_err(|e| {
                        fail(e.message.replace("PRUNE_FAIL:", "RESOLVE_FAIL:"), e.code)
                    })?;
                    if let Ok(entries) = fs::read_dir(cdir) {
                        for entry in entries.flatten() {
                            let p = entry.path();
                            let Some(fname) = p.file_name().and_then(|n| n.to_str()) else {
                                continue;
                            };
                            if fname == own_key || fname.starts_with('.') || fname.contains(".tmp.")
                            {
                                continue;
                            }
                            if read_current_run_id_file(&p).as_deref() == Some(trimmed) {
                                if let Some(stale) = stale_ptrs.iter().find(|s| s.pointer_path == p)
                                {
                                    let _ = fs::remove_file(&stale.pointer_path);
                                } else {
                                    return Err(fail(
                                        format!("RESOLVE_FAIL: run '{trimmed}' is active in another live worktree"),
                                        1,
                                    ));
                                }
                            }
                        }
                    }
                    if let Some(ref sr) = layout.state_root {
                        let (branch, base_sha) = read_git_head_info(&root);
                        write_run_metadata(
                            &root,
                            sr,
                            &layout.ns_trim,
                            trimmed,
                            &target,
                            branch,
                            base_sha,
                        )?;
                    }
                }
                write_atomic_lf(&layout.current_file, &format!("{trimmed}\n"))?;
            }
            return Ok(layout.format_run_output(trimmed));
        }
        return Err(fail(format!("RESOLVE_FAIL: run not found '{trimmed}'"), 1));
    }

    if set_current {
        return Err(fail(
            "RESOLVE_FAIL: --set-current requires --run-id <id>",
            1,
        ));
    }

    if layout.current_file.is_file() {
        let cur_id = fs::read_to_string(&layout.current_file)
            .map_err(|e| fail(format!("RESOLVE_FAIL: unable to read CURRENT: {e}"), 1))?
            .trim()
            .to_string();
        if !valid_run_id(&cur_id) {
            return Err(fail(
                format!("RESOLVE_FAIL: CURRENT contains invalid run id '{cur_id}'"),
                1,
            ));
        }
        let target = layout.runs_dir.join(&cur_id);
        if !target.is_dir() || is_reparse_or_symlink(&target) {
            return Err(fail(
                format!("RESOLVE_FAIL: CURRENT points to missing run '{cur_id}'"),
                1,
            ));
        }
        return Ok(layout.format_run_output(&cur_id));
    }

    Err(fail("NO_ACTIVE_RUN", 1))
}

/// Lists available runs for `namespace`, marking the `CURRENT` run with `* `.
pub fn list_runs(repo_root_raw: &str, namespace: &str) -> Result<String, B3Error> {
    let root = normalize_repo_root(repo_root_raw)?;
    let layout = RunLayout::resolve(&root, namespace, "LIST_FAIL")?;

    let cur_id = read_current_run_id_file(&layout.current_file);
    let dir_names = if layout.runs_dir.is_dir() {
        list_non_link_dir_names_desc(&layout.runs_dir)
    } else {
        Vec::new()
    };

    if dir_names.is_empty() {
        return Ok("NO_RUNS".to_string());
    }

    let mut lines = Vec::with_capacity(dir_names.len());
    for id in dir_names {
        let st = read_run_status(&layout.runs_dir.join(&id));
        let mark = if cur_id.as_deref() == Some(id.as_str()) {
            "* "
        } else {
            "  "
        };
        lines.push(format!("{mark}{id} [{st}]"));
    }
    Ok(lines.join("\n"))
}

struct StalePointerCandidate {
    pointer_path: PathBuf,
    run_id: String,
    wt_root: String,
}

fn scan_current_pointers(
    current_dir: &Path,
    runs_dir: &Path,
    own_key: &str,
) -> Result<(HashSet<String>, Vec<StalePointerCandidate>), B3Error> {
    let mut protected = HashSet::new();
    let mut stale_candidates = Vec::new();
    if !current_dir.exists() {
        return Ok((protected, stale_candidates));
    }
    let entries = fs::read_dir(current_dir)
        .map_err(|e| fail(format!("PRUNE_FAIL: cannot read current directory: {e}"), 1))?;
    for entry_res in entries {
        let entry = entry_res.map_err(|e| {
            fail(
                format!("PRUNE_FAIL: error reading current directory entry: {e}"),
                1,
            )
        })?;
        let p = entry.path();
        let Some(fname) = p.file_name().and_then(|n| n.to_str()) else {
            return Err(fail("PRUNE_FAIL: invalid filename in current directory", 1));
        };
        if fname.starts_with('.') || fname.contains(".tmp.") {
            continue;
        }
        if is_reparse_or_symlink(&p) || !p.is_file() {
            return Err(fail(
                format!("PRUNE_FAIL: unsafe or non-file current pointer '{fname}'"),
                1,
            ));
        }
        let Some(id) = read_current_run_id_file(&p) else {
            return Err(fail(
                format!("PRUNE_FAIL: unreadable or empty current pointer '{fname}'"),
                1,
            ));
        };
        if !valid_run_id(&id) {
            return Err(fail(
                format!("PRUNE_FAIL: corrupt current pointer '{fname}' -> '{id}'"),
                1,
            ));
        }
        if fname == own_key {
            protected.insert(id);
            continue;
        }
        let run_path = runs_dir.join(&id);
        if let Some(wt_root) = read_meta_worktree_root(&run_path) {
            if is_worktree_missing(&wt_root) {
                stale_candidates.push(StalePointerCandidate {
                    pointer_path: p,
                    run_id: id,
                    wt_root,
                });
                continue;
            }
        }
        protected.insert(id);
    }
    Ok((protected, stale_candidates))
}

fn current_dir_references_run(current_dir: &Path, run_id: &str) -> Result<bool, B3Error> {
    if !current_dir.exists() {
        return Ok(false);
    }
    let entries = fs::read_dir(current_dir).map_err(|e| {
        fail(
            format!("PRUNE_FAIL: cannot verify current directory: {e}"),
            1,
        )
    })?;
    for entry_res in entries {
        let entry = entry_res.map_err(|e| {
            fail(
                format!("PRUNE_FAIL: error verifying current directory entry: {e}"),
                1,
            )
        })?;
        let p = entry.path();
        let Some(fname) = p.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if fname.starts_with('.') || fname.contains(".tmp.") || is_reparse_or_symlink(&p) {
            continue;
        }
        if read_current_run_id_file(&p).as_deref() == Some(run_id) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Removes completed (`PASS`) runs older than `keep`, never deleting `CURRENT`
/// (from any active worktree) or runs with any non-`PASS` status.
pub fn prune(repo_root_raw: &str, keep: i32, namespace: &str) -> Result<String, B3Error> {
    if keep < 0 {
        return Err(fail("PRUNE_FAIL: --keep must be >= 0", 1));
    }
    let keep_usize = keep as usize;
    let root = normalize_repo_root(repo_root_raw)?;
    let layout = RunLayout::resolve(&root, namespace, "PRUNE_FAIL")?;

    let _lock = if layout.state_root.is_some() && layout.ns_dir.is_dir() {
        Some(StateLockGuard::acquire(&layout.ns_dir, "PRUNE_FAIL")?)
    } else {
        None
    };

    let mut protected_current_ids = HashSet::new();
    if let Some(ref current_dir) = layout.current_dir {
        let own_key = worktree_key(&root);
        let (mut protected, stale_candidates) =
            scan_current_pointers(current_dir, &layout.runs_dir, &own_key)?;
        // Revalidate each stale candidate immediately before removing to protect newly created runs.
        for StalePointerCandidate {
            pointer_path: sp,
            run_id: expected_id,
            wt_root,
        } in stale_candidates
        {
            if let Some(live_id) = read_current_run_id_file(&sp) {
                if live_id != expected_id || !is_worktree_missing(&wt_root) {
                    if valid_run_id(&live_id) {
                        protected.insert(live_id);
                    }
                    continue;
                }
                if let Err(e) = fs::remove_file(&sp) {
                    if e.kind() != ErrorKind::NotFound {
                        return Err(fail(
                            format!("PRUNE_FAIL: failed removing stale pointer: {e}"),
                            1,
                        ));
                    }
                }
            }
        }
        protected_current_ids = protected;
    } else if let Some(cid) = read_current_run_id_file(&layout.current_file) {
        if !valid_run_id(&cid) {
            return Err(fail(
                format!("PRUNE_FAIL: corrupt CURRENT file -> '{cid}'"),
                1,
            ));
        }
        protected_current_ids.insert(cid);
    }

    if !layout.runs_dir.is_dir() {
        return Ok("PRUNE_OK: 0 removed".to_string());
    }

    let dir_names = list_non_link_dir_names_desc(&layout.runs_dir);
    let mut pass_count = 0usize;
    let mut pruned = Vec::new();

    for id in dir_names {
        let full_dir = layout.runs_dir.join(&id);
        let st = read_run_status(&full_dir);
        let is_current = protected_current_ids.contains(&id);
        if st == "PASS" {
            pass_count += 1;
            if pass_count > keep_usize && !is_current {
                if let Some(ref current_dir) = layout.current_dir {
                    if current_dir_references_run(current_dir, &id)? {
                        continue;
                    }
                }
                remove_dir_tree_safely(&full_dir)?;
                pruned.push(id);
            }
        }
    }

    if pruned.is_empty() {
        Ok("PRUNE_OK: 0 removed".to_string())
    } else {
        let mut lines: Vec<String> = pruned.iter().map(|p| format!("pruned: {p}")).collect();
        lines.push(format!("PRUNE_OK: {} removed", pruned.len()));
        Ok(lines.join("\n"))
    }
}
