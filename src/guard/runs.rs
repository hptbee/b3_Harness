use std::collections::HashSet;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use crate::config::{resolve_effective_state_config, StateLocation};
use crate::error::{fail, B3Error};
use crate::fs::{
    expand_windows_long_existing_prefix, find_reparse_in_path_hierarchy, has_reparse_in_path_steps,
    is_reparse_or_symlink, normalize_path_value, normalize_repo_root, remove_dir_tree_safely,
    resolve_safe_repo_write_path, resolve_unresolved_path, sha256_bytes_hex, sort_ordinal,
    write_atomic_lf,
};
use crate::git::run_git;
use crate::json::{parse_json, JsonValue};

fn strip_windows_verbatim_prefix(raw: &str) -> String {
    let normalized = normalize_path_value(raw);
    if let Some(rest) = normalized.strip_prefix("//?/UNC/") {
        format!("//{rest}")
    } else if let Some(rest) = normalized.strip_prefix("//?/") {
        rest.to_string()
    } else {
        normalized
    }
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

fn read_bounded_small_file(path: &Path) -> Option<String> {
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || crate::fs::is_reparse_or_symlink_meta(&meta) || meta.len() > 4096 {
        return None;
    }
    fs::read_to_string(path).ok()
}

fn resolve_git_common_dir_pure_fs(repo_root: &Path) -> Option<PathBuf> {
    let dot_git = repo_root.join(".git");
    if is_reparse_or_symlink(&dot_git) {
        return None;
    }
    let meta = fs::symlink_metadata(&dot_git).ok()?;
    if meta.is_dir() {
        return Some(dot_git);
    }
    if meta.is_file() {
        let content = read_bounded_small_file(&dot_git)?;
        let gd_raw = content.trim().strip_prefix("gitdir:")?.trim();
        if gd_raw.is_empty() {
            return None;
        }
        let gd = resolve_unresolved_path(repo_root, gd_raw);
        let common_file = gd.join("commondir");
        if let Some(cd_raw) = read_bounded_small_file(&common_file) {
            let trimmed = cd_raw.trim();
            if !trimmed.is_empty() {
                return Some(resolve_unresolved_path(&gd, trimmed));
            }
        }
        return Some(gd);
    }
    None
}

fn resolve_git_common_dir(repo_root: &Path, allow_git_subprocess: bool) -> Option<PathBuf> {
    if let Some(pure) = resolve_git_common_dir_pure_fs(repo_root) {
        return Some(pure);
    }
    if !allow_git_subprocess {
        return None;
    }
    let no_env: [(&str, &str); 0] = [];
    let res = run_git(repo_root, &["rev-parse", "--git-common-dir"], &no_env, None).ok()?;
    if res.exit_code != 0 {
        return None;
    }
    let raw = String::from_utf8_lossy(&res.stdout).trim().to_string();
    if raw.is_empty() {
        return None;
    }
    Some(resolve_unresolved_path(repo_root, &raw))
}

fn resolve_repo_name_and_common_key(
    repo_root: &Path,
    allow_git_subprocess: bool,
) -> (String, Option<String>, String) {
    if let Some(common_dir) = resolve_git_common_dir(repo_root, allow_git_subprocess) {
        let common_norm = canonical_key_string(&common_dir);
        let common_disp = strip_windows_verbatim_prefix(
            &fs::canonicalize(&common_dir)
                .unwrap_or_else(|_| common_dir.clone())
                .to_string_lossy(),
        );
        let raw_name = if common_dir
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case(".git"))
        {
            common_dir
                .parent()
                .unwrap_or(repo_root)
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
        return (repo_name, Some(common_disp), common_norm);
    }

    let key = canonical_key_string(repo_root);
    let raw_name = repo_root
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("repo");
    let clean = sanitized_slug(raw_name);
    let repo_name = if clean.is_empty() {
        "repo".to_string()
    } else {
        clean
    };
    (repo_name, None, key)
}

fn resolve_repo_state_root_inner(
    repo_root: &Path,
    allow_git_subprocess: bool,
) -> Result<Option<PathBuf>, B3Error> {
    let (loc, base_state_dir) = resolve_effective_state_config(Some(repo_root))?;
    if loc == StateLocation::Repo {
        return Ok(None);
    }

    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    if has_reparse_in_path_steps(&cwd, &base_state_dir) {
        return Err(fail(
            format!(
                "STATE_UNSAFE: base state directory has symlink/reparse point: {}",
                base_state_dir.display()
            ),
            1,
        ));
    }

    let (repo_name, _, key_input) =
        resolve_repo_name_and_common_key(repo_root, allow_git_subprocess);
    let digest = sha256_bytes_hex(key_input.as_bytes());
    let repo_key = format!("{repo_name}-{}", &digest[..8]);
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
    Ok(Some(state_root))
}

/// Resolves the shared per-repo directory under `~/.b3/state/<repo-key>` when
/// `[state].location == "home"`; returns `Ok(None)` in `"repo"` mode.
pub fn resolve_repo_state_root(repo_root: &Path) -> Result<Option<PathBuf>, B3Error> {
    resolve_repo_state_root_inner(repo_root, true)
}

/// Pure-FS variant of `resolve_repo_state_root` (0 Git subprocesses, for Tier-0 hooks).
pub fn resolve_repo_state_root_pure_fs(repo_root: &Path) -> Result<Option<PathBuf>, B3Error> {
    resolve_repo_state_root_inner(repo_root, false)
}

/// Resolves an artifact path contained either inside `repo_root` OR inside this
/// repository's configured `[state]` directory (`~/.b3/state/<repo-key>`).
pub fn resolve_safe_artifact_path(repo_root: &Path, path_arg: &str) -> Option<(PathBuf, String)> {
    if let Some(in_repo) = resolve_safe_repo_write_path(repo_root, path_arg) {
        return Some(in_repo);
    }
    if !Path::new(path_arg.trim()).is_absolute() {
        return None;
    }
    let state_root = resolve_repo_state_root(repo_root).ok().flatten()?;
    let (full, _rel) = resolve_safe_repo_write_path(&state_root, path_arg)?;
    let full_slash = strip_windows_verbatim_prefix(&full.to_string_lossy());
    Some((full, full_slash))
}

fn worktree_key(repo_root: &Path) -> String {
    let norm = canonical_key_string(repo_root);
    sha256_bytes_hex(norm.as_bytes())[..12].to_string()
}

fn resolve_namespace_dir(root: &Path, ns: &str) -> Result<(String, PathBuf), B3Error> {
    let trimmed = if ns.trim().is_empty() {
        "ship"
    } else {
        ns.trim()
    };
    match trimmed {
        "ship" => Ok(("ship".to_string(), root.join(".b3").join("ship"))),
        "research-ship" => Ok((
            "research-ship".to_string(),
            root.join(".b3").join("research-ship"),
        )),
        _ => Err(fail(format!("INVALID_NAMESPACE: {trimmed}"), 1)),
    }
}

fn resolve_state_namespace_dir(state_root: &Path, ns: &str) -> Result<(String, PathBuf), B3Error> {
    let trimmed = if ns.trim().is_empty() {
        "ship"
    } else {
        ns.trim()
    };
    match trimmed {
        "ship" | "research-ship" => Ok((trimmed.to_string(), state_root.join(trimmed))),
        _ => Err(fail(format!("INVALID_NAMESPACE: {trimmed}"), 1)),
    }
}

fn assert_runs_dirs_not_links(
    root: &Path,
    ns_dir: &Path,
    runs_dir: &Path,
    err_prefix: &str,
) -> Result<(), B3Error> {
    let dot_b3 = root.join(".b3");
    if is_reparse_or_symlink(&dot_b3)
        || is_reparse_or_symlink(ns_dir)
        || is_reparse_or_symlink(runs_dir)
    {
        return Err(fail(format!("{err_prefix}: runs directory is a link"), 1));
    }
    Ok(())
}

fn assert_state_dirs_not_links(
    state_root: &Path,
    ns_dir: &Path,
    runs_dir: &Path,
    current_dir: &Path,
    err_prefix: &str,
) -> Result<(), B3Error> {
    if is_reparse_or_symlink(state_root)
        || find_reparse_in_path_hierarchy(state_root).is_some()
        || is_reparse_or_symlink(ns_dir)
        || is_reparse_or_symlink(runs_dir)
        || is_reparse_or_symlink(current_dir)
    {
        return Err(fail(format!("{err_prefix}: runs directory is a link"), 1));
    }
    Ok(())
}

fn sanitized_slug(raw_slug: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = true; // suppresses leading '-'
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

fn read_current_run_id(ns_dir: &Path) -> Option<String> {
    read_current_run_id_file(&ns_dir.join("CURRENT"))
}

fn read_meta_worktree_root(run_dir: &Path) -> Option<String> {
    let raw = read_bounded_small_file(&run_dir.join("meta.json"))?;
    let val = parse_json(&raw).ok()?;
    let wt = val.get("worktreeRoot")?.as_str()?.trim().to_string();
    (!wt.is_empty()).then_some(wt)
}

fn write_run_metadata(
    repo_root: &Path,
    state_root: &Path,
    ns_trim: &str,
    run_id: &str,
    run_dir: &Path,
) -> Result<(), B3Error> {
    let (repo_name, common_dir, _) = resolve_repo_name_and_common_key(repo_root, true);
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
        &fs::canonicalize(repo_root)
            .unwrap_or_else(|_| repo_root.to_path_buf())
            .to_string_lossy(),
    );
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
    let state_root_opt = resolve_repo_state_root(&root)?;
    let base_id = format!("{ts}-{clean_slug}");

    if let Some(state_root) = state_root_opt {
        let (ns_trim, ns_dir) = resolve_state_namespace_dir(&state_root, namespace)?;
        let runs_dir = ns_dir.join("runs");
        let current_dir = ns_dir.join("current");
        assert_state_dirs_not_links(
            &state_root,
            &ns_dir,
            &runs_dir,
            &current_dir,
            "NEW_RUN_FAIL",
        )?;

        fs::create_dir_all(&runs_dir).map_err(|e| {
            fail(
                format!("NEW_RUN_FAIL: failed to create runs directory: {e}"),
                1,
            )
        })?;
        fs::create_dir_all(&current_dir).map_err(|e| {
            fail(
                format!("NEW_RUN_FAIL: failed to create current directory: {e}"),
                1,
            )
        })?;

        let mut suffix = 1u32;
        let (candidate, run_dir) = loop {
            let cand = if suffix == 1 {
                base_id.clone()
            } else {
                format!("{base_id}-{suffix}")
            };
            let dir = runs_dir.join(&cand);
            match fs::create_dir(&dir) {
                Ok(()) => break (cand, dir),
                Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                    suffix += 1;
                }
                Err(e) => {
                    return Err(fail(
                        format!("NEW_RUN_FAIL: failed to create run directory: {e}"),
                        1,
                    ));
                }
            }
        };

        write_run_metadata(&root, &state_root, &ns_trim, &candidate, &run_dir)?;
        let cur_file = current_dir.join(worktree_key(&root));
        write_atomic_lf(&cur_file, &format!("{candidate}\n"))?;
        return Ok(candidate);
    }

    let (_, ns_dir) = resolve_namespace_dir(&root, namespace)?;
    let runs_dir = ns_dir.join("runs");
    assert_runs_dirs_not_links(&root, &ns_dir, &runs_dir, "NEW_RUN_FAIL")?;

    fs::create_dir_all(&runs_dir).map_err(|e| {
        fail(
            format!("NEW_RUN_FAIL: failed to create runs directory: {e}"),
            1,
        )
    })?;

    let mut suffix = 1u32;
    let candidate = loop {
        let cand = if suffix == 1 {
            base_id.clone()
        } else {
            format!("{base_id}-{suffix}")
        };
        let run_dir = runs_dir.join(&cand);
        match fs::create_dir(&run_dir) {
            Ok(()) => break cand,
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                suffix += 1;
            }
            Err(e) => {
                return Err(fail(
                    format!("NEW_RUN_FAIL: failed to create run directory: {e}"),
                    1,
                ));
            }
        }
    };

    write_atomic_lf(&ns_dir.join("CURRENT"), &format!("{candidate}\n"))?;

    Ok(candidate)
}

fn resolve_run_legacy(
    root: &Path,
    ns_dir: &Path,
    ns_rel: &str,
    run_id: &str,
) -> Result<String, B3Error> {
    let runs_dir = ns_dir.join("runs");
    assert_runs_dirs_not_links(root, ns_dir, &runs_dir, "RESOLVE_FAIL")?;

    if !run_id.is_empty() {
        let trimmed = run_id.trim();
        if !valid_run_id(trimmed) {
            return Err(fail(format!("RESOLVE_FAIL: invalid run id '{run_id}'"), 1));
        }
        let target = runs_dir.join(trimmed);
        if target.is_dir() && !is_reparse_or_symlink(&target) {
            return Ok(format!("{ns_rel}/runs/{trimmed}"));
        }
        return Err(fail(format!("RESOLVE_FAIL: run not found '{trimmed}'"), 1));
    }

    let cur_file = ns_dir.join("CURRENT");
    if cur_file.is_file() && !is_reparse_or_symlink(&cur_file) {
        let cur_id = fs::read_to_string(&cur_file)
            .map_err(|e| fail(format!("RESOLVE_FAIL: unable to read CURRENT: {e}"), 1))?
            .trim()
            .to_string();
        if !valid_run_id(&cur_id) {
            return Err(fail(
                format!("RESOLVE_FAIL: CURRENT contains invalid run id '{cur_id}'"),
                1,
            ));
        }
        let target = runs_dir.join(&cur_id);
        if !target.is_dir() || is_reparse_or_symlink(&target) {
            return Err(fail(
                format!("RESOLVE_FAIL: CURRENT points to missing run '{cur_id}'"),
                1,
            ));
        }
        return Ok(format!("{ns_rel}/runs/{cur_id}"));
    }

    Err(fail("NO_ACTIVE_RUN", 1))
}

/// Resolves the run directory path (from `CURRENT` or `--run-id`).
pub fn resolve_run(repo_root_raw: &str, run_id: &str, namespace: &str) -> Result<String, B3Error> {
    let root = normalize_repo_root(repo_root_raw)?;
    let state_root_opt = resolve_repo_state_root(&root)?;

    if let Some(state_root) = state_root_opt {
        let (ns_trim, ns_dir) = resolve_state_namespace_dir(&state_root, namespace)?;
        let runs_dir = ns_dir.join("runs");
        let current_dir = ns_dir.join("current");
        assert_state_dirs_not_links(
            &state_root,
            &ns_dir,
            &runs_dir,
            &current_dir,
            "RESOLVE_FAIL",
        )?;
        let (_, legacy_ns_dir) = resolve_namespace_dir(&root, namespace)?;
        let legacy_rel = format!(".b3/{ns_trim}");

        if !run_id.is_empty() {
            let trimmed = run_id.trim();
            if !valid_run_id(trimmed) {
                return Err(fail(format!("RESOLVE_FAIL: invalid run id '{run_id}'"), 1));
            }
            let target = runs_dir.join(trimmed);
            if target.is_dir() && !is_reparse_or_symlink(&target) {
                return Ok(strip_windows_verbatim_prefix(&target.to_string_lossy()));
            }
            return resolve_run_legacy(&root, &legacy_ns_dir, &legacy_rel, trimmed);
        }

        let cur_file = current_dir.join(worktree_key(&root));
        if is_reparse_or_symlink(&cur_file) {
            return Err(fail("RESOLVE_FAIL: CURRENT file is a link", 1));
        }
        if cur_file.is_file() {
            let cur_id = fs::read_to_string(&cur_file)
                .map_err(|e| fail(format!("RESOLVE_FAIL: unable to read CURRENT: {e}"), 1))?
                .trim()
                .to_string();
            if !valid_run_id(&cur_id) {
                return Err(fail(
                    format!("RESOLVE_FAIL: CURRENT contains invalid run id '{cur_id}'"),
                    1,
                ));
            }
            let target = runs_dir.join(&cur_id);
            if !target.is_dir() || is_reparse_or_symlink(&target) {
                return Err(fail(
                    format!("RESOLVE_FAIL: CURRENT points to missing run '{cur_id}'"),
                    1,
                ));
            }
            return Ok(strip_windows_verbatim_prefix(&target.to_string_lossy()));
        }

        return resolve_run_legacy(&root, &legacy_ns_dir, &legacy_rel, "");
    }

    let (ns_trim, ns_dir) = resolve_namespace_dir(&root, namespace)?;
    let ns_rel = format!(".b3/{ns_trim}");
    resolve_run_legacy(&root, &ns_dir, &ns_rel, run_id)
}

/// Lists available runs for `namespace`, marking the `CURRENT` run with `* `.
pub fn list_runs(repo_root_raw: &str, namespace: &str) -> Result<String, B3Error> {
    let root = normalize_repo_root(repo_root_raw)?;
    let state_root_opt = resolve_repo_state_root(&root)?;

    if let Some(state_root) = state_root_opt {
        let (_, ns_dir) = resolve_state_namespace_dir(&state_root, namespace)?;
        let runs_dir = ns_dir.join("runs");
        let current_dir = ns_dir.join("current");
        assert_state_dirs_not_links(&state_root, &ns_dir, &runs_dir, &current_dir, "LIST_FAIL")?;

        let (_, legacy_ns_dir) = resolve_namespace_dir(&root, namespace)?;
        let legacy_runs_dir = legacy_ns_dir.join("runs");
        let legacy_ok = legacy_runs_dir.is_dir()
            && assert_runs_dirs_not_links(&root, &legacy_ns_dir, &legacy_runs_dir, "LIST_FAIL")
                .is_ok();

        let cur_id = read_current_run_id_file(&current_dir.join(worktree_key(&root)))
            .or_else(|| read_current_run_id(&legacy_ns_dir));

        let home_names = if runs_dir.is_dir() {
            list_non_link_dir_names_desc(&runs_dir)
        } else {
            Vec::new()
        };
        let home_set: HashSet<String> = home_names.iter().cloned().collect();
        let legacy_names = if legacy_ok {
            list_non_link_dir_names_desc(&legacy_runs_dir)
                .into_iter()
                .filter(|id| !home_set.contains(id))
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        };

        let mut all_names = Vec::with_capacity(home_names.len() + legacy_names.len());
        all_names.extend(home_names);
        all_names.extend(legacy_names);
        all_names = sort_ordinal(all_names, true);

        if !all_names.is_empty() {
            let mut lines = Vec::with_capacity(all_names.len());
            for id in all_names {
                let run_path = if home_set.contains(&id) {
                    runs_dir.join(&id)
                } else {
                    legacy_runs_dir.join(&id)
                };
                let st = read_run_status(&run_path);
                let mark = if cur_id.as_deref() == Some(id.as_str()) {
                    "* "
                } else {
                    "  "
                };
                lines.push(format!("{mark}{id} [{st}]"));
            }
            return Ok(lines.join("\n"));
        }
        return Ok("NO_RUNS".to_string());
    }

    let (_, ns_dir) = resolve_namespace_dir(&root, namespace)?;
    let runs_dir = ns_dir.join("runs");
    assert_runs_dirs_not_links(&root, &ns_dir, &runs_dir, "LIST_FAIL")?;

    let cur_id = read_current_run_id(&ns_dir);
    let dir_names = if runs_dir.is_dir() {
        list_non_link_dir_names_desc(&runs_dir)
    } else {
        Vec::new()
    };

    if !dir_names.is_empty() {
        let mut lines = Vec::with_capacity(dir_names.len());
        for id in dir_names {
            let st = read_run_status(&runs_dir.join(&id));
            let mark = if cur_id.as_deref() == Some(id.as_str()) {
                "* "
            } else {
                "  "
            };
            lines.push(format!("{mark}{id} [{st}]"));
        }
        return Ok(lines.join("\n"));
    }

    Ok("NO_RUNS".to_string())
}

/// Removes completed (`PASS`) runs older than `keep`, never deleting `CURRENT`
/// (from any active worktree) or runs with any non-`PASS` status.
pub fn prune(repo_root_raw: &str, keep: i32, namespace: &str) -> Result<String, B3Error> {
    if keep < 0 {
        return Err(fail("PRUNE_FAIL: --keep must be >= 0", 1));
    }
    let keep_usize = keep as usize;
    let root = normalize_repo_root(repo_root_raw)?;
    let state_root_opt = resolve_repo_state_root(&root)?;

    let (runs_dir, protected_current_ids, own_cur_file) = if let Some(state_root) = state_root_opt {
        let (_, ns_dir) = resolve_state_namespace_dir(&state_root, namespace)?;
        let runs_dir = ns_dir.join("runs");
        let current_dir = ns_dir.join("current");
        assert_state_dirs_not_links(&state_root, &ns_dir, &runs_dir, &current_dir, "PRUNE_FAIL")?;

        let own_key = worktree_key(&root);
        let mut protected = HashSet::new();
        let mut stale_pointers = Vec::new();
        if current_dir.is_dir() {
            if let Ok(entries) = fs::read_dir(&current_dir) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    let Some(fname) = p.file_name().and_then(|n| n.to_str()) else {
                        continue;
                    };
                    if fname.starts_with('.')
                        || fname.contains(".tmp.")
                        || is_reparse_or_symlink(&p)
                        || !p.is_file()
                    {
                        continue;
                    }
                    let Some(id) = read_current_run_id_file(&p) else {
                        continue;
                    };
                    if !valid_run_id(&id) {
                        continue;
                    }
                    let is_own = fname == own_key.as_str();
                    if is_own {
                        protected.insert(id);
                        continue;
                    }
                    // If this run's worktree no longer exists on disk, its CURRENT pointer is stale;
                    // otherwise protect the active worktree's CURRENT run across concurrent tasks.
                    let run_path = runs_dir.join(&id);
                    if let Some(wt_root) = read_meta_worktree_root(&run_path) {
                        if !Path::new(&wt_root).exists() {
                            stale_pointers.push(p);
                            continue;
                        }
                    }
                    protected.insert(id);
                }
            }
        }
        for sp in stale_pointers {
            let _ = fs::remove_file(sp);
        }
        (runs_dir, protected, None)
    } else {
        let (_, ns_dir) = resolve_namespace_dir(&root, namespace)?;
        let runs_dir = ns_dir.join("runs");
        assert_runs_dirs_not_links(&root, &ns_dir, &runs_dir, "PRUNE_FAIL")?;
        let mut protected = HashSet::new();
        if let Some(cid) = read_current_run_id(&ns_dir) {
            protected.insert(cid);
        }
        (runs_dir, protected, Some(()))
    };
    let _ = own_cur_file;

    if !runs_dir.is_dir() {
        return Ok("PRUNE_OK: 0 removed".to_string());
    }

    let dir_names = list_non_link_dir_names_desc(&runs_dir);
    let mut pass_count = 0usize;
    let mut pruned = Vec::new();

    for id in dir_names {
        let full_dir = runs_dir.join(&id);
        let st = read_run_status(&full_dir);
        let is_current = protected_current_ids.contains(&id);
        if st == "PASS" {
            pass_count += 1;
            if pass_count > keep_usize && !is_current {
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
