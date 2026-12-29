use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use crate::config::{resolve_hooks_config_from_paths, HookMode, HooksConfig as HookConfig};
use crate::error::{fail, B3Error};
use crate::fs::{
    find_reparse_in_path_hierarchy, has_control_chars, is_reparse_or_symlink,
    is_reparse_or_symlink_meta, is_unc_or_network_path, norm_cmp_path, normalize_abs_path_str,
    normalize_path_value, path_matches_prefix, resolve_safe_repo_write_path,
    resolve_unresolved_path, split_path_csv_checked, test_checkpoint_path, test_path_match,
    test_secret_path,
};
use crate::guard::{
    merge_policy,
    paths::{
        active_worktree_run_id_pure_fs, canonical_repo_root, classify_state_rel_path,
        is_protected_dot_b3_config_rel, resolve_artifact_path, resolve_repo_state_root,
        worktree_key_for_wt, ArtifactPurpose, StatePathClass,
    },
    precommit,
    verify::test_verify_receipt,
};
use crate::hook::event::{
    normalize_event, EventKind, HostId, NormalizedEvent, MAX_HOOK_PAYLOAD_BYTES,
};
use crate::hook::response::{format_response, HookOutcome, HostResponse};

#[cfg(test)]
thread_local! {
    static TEST_HOOK_ENV: std::cell::RefCell<std::collections::HashMap<&'static str, Option<String>>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

fn env_nonempty(name: &str) -> Option<String> {
    #[cfg(test)]
    if let Some(ov) = TEST_HOOK_ENV.with(|cell| cell.borrow().get(name).cloned()) {
        return ov.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    }
    std::env::var(name)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn env_is_true(name: &str) -> bool {
    env_nonempty(name).is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"))
}

fn is_hook_recursion_active() -> bool {
    env_is_true("B3_HOOK_ACTIVE")
}

fn resolve_lexical_root(raw: &str) -> PathBuf {
    let trimmed = raw.trim();
    let p = Path::new(trimmed);
    let abs = if p.is_absolute() {
        resolve_unresolved_path(p, ".")
    } else if let Ok(cwd) = std::env::current_dir() {
        resolve_unresolved_path(&cwd, trimmed)
    } else {
        PathBuf::from(trimmed)
    };
    PathBuf::from(normalize_abs_path_str(&abs))
}

fn resolve_event_project_root(event: &NormalizedEvent) -> Option<PathBuf> {
    let raw = event
        .project_root
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            event
                .cwd
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
        })?;
    if has_control_chars(raw) || is_unc_or_network_path(raw, Path::new(raw)) {
        return None;
    }
    let resolved = resolve_lexical_root(raw);
    if is_reparse_or_symlink(&resolved) {
        return None;
    }
    Some(resolved)
}

#[cfg(not(test))]
struct HookActiveEnvGuard {
    prev: Option<std::ffi::OsString>,
}

#[cfg(not(test))]
impl HookActiveEnvGuard {
    fn activate() -> Self {
        let prev = std::env::var_os("B3_HOOK_ACTIVE");
        std::env::set_var("B3_HOOK_ACTIVE", "1");
        Self { prev }
    }
}

#[cfg(not(test))]
impl Drop for HookActiveEnvGuard {
    fn drop(&mut self) {
        match &self.prev {
            Some(v) => std::env::set_var("B3_HOOK_ACTIVE", v),
            None => std::env::remove_var("B3_HOOK_ACTIVE"),
        }
    }
}

#[cfg(test)]
struct HookActiveEnvGuard {
    prev: Option<Option<String>>,
}

#[cfg(test)]
impl HookActiveEnvGuard {
    fn activate() -> Self {
        let prev = TEST_HOOK_ENV.with(|cell| {
            cell.borrow_mut()
                .insert("B3_HOOK_ACTIVE", Some("1".to_string()))
        });
        Self { prev }
    }
}

#[cfg(test)]
impl Drop for HookActiveEnvGuard {
    fn drop(&mut self) {
        TEST_HOOK_ENV.with(|cell| {
            let mut map = cell.borrow_mut();
            match self.prev.take() {
                Some(v) => {
                    map.insert("B3_HOOK_ACTIVE", v);
                }
                None => {
                    map.remove("B3_HOOK_ACTIVE");
                }
            }
        });
    }
}

fn guess_event_kind(host: HostId, event_hint: Option<&str>) -> EventKind {
    match event_hint.unwrap_or("").trim() {
        "PreCompact" if host == HostId::Claude => EventKind::BeforeCompact,
        "PreCompact" | "preCompact" | "BeforeCompact" | "beforeCompact" | "compact"
        | "before_compact" => EventKind::Unsupported,
        "Stop" | "stop" | "SubagentStop" | "subagentStop" => EventKind::TaskCompletion,
        "PostToolUse"
        | "postToolUse"
        | "PostInvocation"
        | "afterFileEdit"
        | "afterShellExecution" => EventKind::AfterFileWrite,
        "SessionStart" | "sessionStart" => EventKind::SessionStart,
        "SessionEnd" | "sessionEnd" => EventKind::SessionEnd,
        "pre-commit" => EventKind::BeforeCommit,
        "pre-push" => EventKind::BeforePush,
        "pre-merge-commit" => EventKind::BeforeMerge,
        _ => EventKind::BeforeCommand,
    }
}

fn read_hook_stdin_bounded() -> Result<String, B3Error> {
    let limit = MAX_HOOK_PAYLOAD_BYTES as u64 + 1;
    let mut buf = Vec::new();
    std::io::stdin()
        .take(limit)
        .read_to_end(&mut buf)
        .map_err(|e| fail(format!("HOOK_IO_FAIL: cannot read stdin: {e}"), 1))?;
    if buf.len() > MAX_HOOK_PAYLOAD_BYTES {
        return Err(fail(
            format!("HOOK_PAYLOAD_TOO_LARGE: stdin exceeds {MAX_HOOK_PAYLOAD_BYTES} bytes"),
            1,
        ));
    }
    String::from_utf8(buf)
        .map_err(|e| fail(format!("HOOK_INVALID_UTF8: invalid UTF-8 on stdin: {e}"), 1))
}

fn resolve_hook_cfg(mode_ov: Option<HookMode>) -> (HookConfig, Vec<String>) {
    let mut pre_warnings = Vec::new();
    let global_pref =
        crate::config::resolve_personal_config_path_with_fallback(None, &mut pre_warnings);
    let (cfg, mut warnings) = resolve_hooks_config_from_paths(global_pref.as_deref(), mode_ov);
    for msg in pre_warnings.into_iter().rev() {
        let prefixed = if msg.starts_with("HOOK_CONFIG_WARN:") {
            msg
        } else {
            format!("HOOK_CONFIG_WARN: {msg}")
        };
        warnings.insert(0, prefixed);
    }
    (cfg, warnings)
}

fn mode_outcome_for_error(mode: HookMode, message: &str) -> HookOutcome {
    match mode {
        HookMode::Off => HookOutcome::Allow,
        HookMode::Audit => HookOutcome::Advisory {
            message: format!("[audit] {message}"),
        },
        HookMode::Enforce => HookOutcome::Deny {
            message: message.to_string(),
        },
    }
}

/// CLI entrypoint for `b3 hook run` with early mode resolution (F05),
/// bounded stdin reading, and host-protocol formatting.
pub(crate) fn run_hook_cli(
    host_raw: &str,
    event_hint: Option<&str>,
    repo_root_raw: Option<&str>,
    mode_override: Option<&str>,
    payload_opt: Option<&str>,
    git_args: &[String],
) -> Result<HostResponse, B3Error> {
    let (resp, _) = run_hook_internal(
        host_raw,
        event_hint,
        repo_root_raw,
        mode_override,
        payload_opt,
        git_args,
    )?;
    Ok(resp)
}

/// Evaluates an in-memory hook payload and returns both `HostResponse` and `HookOutcome`.
#[cfg(test)]
fn run_hook(
    host_raw: &str,
    event_hint: Option<&str>,
    repo_root_raw: Option<&str>,
    mode_override: Option<&str>,
    payload_raw: &str,
) -> Result<(HostResponse, HookOutcome), B3Error> {
    run_hook_internal(
        host_raw,
        event_hint,
        repo_root_raw,
        mode_override,
        Some(payload_raw),
        &[],
    )
}

fn run_hook_internal(
    host_raw: &str,
    event_hint: Option<&str>,
    repo_root_raw: Option<&str>,
    mode_override: Option<&str>,
    payload_opt: Option<&str>,
    git_args: &[String],
) -> Result<(HostResponse, HookOutcome), B3Error> {
    let host = HostId::parse(host_raw)?;
    let mode_ov = match mode_override.map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => Some(HookMode::parse(raw)?),
        None => None,
    };
    let explicit_repo = repo_root_raw.map(str::trim).filter(|s| !s.is_empty());
    if let Some(r) = explicit_repo {
        if has_control_chars(r) || is_unc_or_network_path(r, Path::new(r)) {
            return Err(fail(
                "HOOK_INVALID_FIELD: control characters or UNC/network path rejected in repo_root",
                1,
            ));
        }
    }

    let raw_ev_hint = event_hint.unwrap_or("").trim();
    let kind_hint = guess_event_kind(host, event_hint);

    if is_hook_recursion_active() || mode_ov == Some(HookMode::Off) {
        let resp = format_response(host, raw_ev_hint, kind_hint, &HookOutcome::Allow);
        return Ok((resp, HookOutcome::Allow));
    }
    if mode_ov.is_none() && env_nonempty("B3_HOOK_MODE").is_some_and(|m| m == "off") {
        let resp = format_response(host, raw_ev_hint, kind_hint, &HookOutcome::Allow);
        return Ok((resp, HookOutcome::Allow));
    }

    let explicit_cfg = if explicit_repo.is_some() {
        let (cfg, warnings) = resolve_hook_cfg(mode_ov);
        if cfg.effective_mode() == HookMode::Off {
            let resp = format_response(host, raw_ev_hint, kind_hint, &HookOutcome::Allow);
            return Ok((resp, HookOutcome::Allow));
        }
        Some((cfg, warnings))
    } else {
        None
    };

    let cwd_fallback = if explicit_repo.is_none() {
        std::env::current_dir()
            .ok()
            .map(|p| p.to_string_lossy().into_owned())
    } else {
        None
    };
    let early_root = explicit_repo.or(cwd_fallback.as_deref());

    let resolve_error_cfg = || {
        explicit_cfg
            .clone()
            .unwrap_or_else(|| resolve_hook_cfg(mode_ov))
    };

    let owned_stdin;
    let payload_raw = match payload_opt {
        Some(p) => p,
        None => match read_hook_stdin_bounded() {
            Ok(s) => {
                owned_stdin = s;
                &owned_stdin
            }
            Err(e) => {
                let (err_cfg, err_warnings) = resolve_error_cfg();
                let outcome = mode_outcome_for_error(err_cfg.effective_mode(), &e.message);
                let mut resp = format_response(host, raw_ev_hint, kind_hint, &outcome);
                append_warnings_to_stderr(&mut resp, &err_warnings, err_cfg.effective_mode());
                return Ok((resp, outcome));
            }
        },
    };

    let mut event = match normalize_event(host, event_hint, payload_raw, early_root) {
        Ok(ev) => ev,
        Err(e) => {
            let (err_cfg, err_warnings) = resolve_error_cfg();
            let outcome = mode_outcome_for_error(err_cfg.effective_mode(), &e.message);
            let mut resp = format_response(host, raw_ev_hint, kind_hint, &outcome);
            append_warnings_to_stderr(&mut resp, &err_warnings, err_cfg.effective_mode());
            return Ok((resp, outcome));
        }
    };

    if matches!(
        event.event,
        EventKind::SessionStart
            | EventKind::AfterCommand
            | EventKind::SessionEnd
            | EventKind::Unsupported
    ) || (event.event == EventKind::AfterFileWrite
        && env_nonempty("B3_VERIFY_RECEIPT").is_none())
    {
        let resp = format_response(
            host,
            &event.raw_event_name,
            event.event,
            &HookOutcome::Allow,
        );
        return Ok((resp, HookOutcome::Allow));
    }

    if let Some(r) = explicit_repo {
        event.project_root = Some(r.to_string());
    }
    event.git_args = git_args.to_vec();

    let (cfg, warnings) = explicit_cfg.unwrap_or_else(|| resolve_hook_cfg(mode_ov));

    if cfg.effective_mode() == HookMode::Off {
        let resp = format_response(
            host,
            &event.raw_event_name,
            event.event,
            &HookOutcome::Allow,
        );
        return Ok((resp, HookOutcome::Allow));
    }

    let _active_guard = HookActiveEnvGuard::activate();
    let outcome = dispatch_event_inner(&event, &cfg);
    let mut resp = format_response(host, &event.raw_event_name, event.event, &outcome);
    append_warnings_to_stderr(&mut resp, &warnings, cfg.effective_mode());
    Ok((resp, outcome))
}

fn append_warnings_to_stderr(resp: &mut HostResponse, warnings: &[String], mode: HookMode) {
    if mode == HookMode::Off || warnings.is_empty() {
        return;
    }
    for w in warnings {
        if !resp.stderr.is_empty() && !resp.stderr.ends_with('\n') {
            resp.stderr.push('\n');
        }
        resp.stderr.push_str(w);
    }
}

/// Evaluates a normalized hook event against `cfg` without host-specific serialization.
#[cfg(test)]
fn dispatch_event(event: &NormalizedEvent, cfg: &HookConfig) -> HookOutcome {
    if is_hook_recursion_active() || cfg.effective_mode() == HookMode::Off {
        return HookOutcome::Allow;
    }
    let _active_guard = HookActiveEnvGuard::activate();
    dispatch_event_inner(event, cfg)
}

fn dispatch_event_inner(event: &NormalizedEvent, cfg: &HookConfig) -> HookOutcome {
    if cfg.effective_mode() == HookMode::Off {
        return HookOutcome::Allow;
    }

    let raw = match event.event {
        EventKind::BeforeCompact => eval_before_compact(event),
        EventKind::BeforeFileWrite => eval_before_file_write(event),
        EventKind::BeforeCommand => eval_before_command(event),
        EventKind::BeforeCommit => eval_before_commit(event),
        EventKind::BeforePush | EventKind::BeforeMerge => eval_before_push_or_merge(event),
        EventKind::AfterFileWrite => eval_after_file_write(event),
        EventKind::WorkerCompletion | EventKind::TaskCompletion => eval_completion(event),
        EventKind::SessionStart
        | EventKind::AfterCommand
        | EventKind::SessionEnd
        | EventKind::Unsupported => HookOutcome::Allow,
    };

    if cfg.mode == HookMode::Audit {
        if let HookOutcome::Deny { message } = raw {
            return HookOutcome::Advisory {
                message: format!("[audit] {message}"),
            };
        }
    }
    raw
}

fn is_git_internal_path(rel_slash: &str) -> bool {
    rel_slash
        .split('/')
        .any(|seg| seg.eq_ignore_ascii_case(".git"))
}

fn parse_optional_env_paths(env_name: &str) -> Result<Option<Vec<String>>, B3Error> {
    let Some(raw) = env_nonempty(env_name) else {
        return Ok(None);
    };
    let parsed = split_path_csv_checked(&raw, "HOOK_BLOCKED", false, None)?;
    Ok(Some(parsed))
}

/// Pure-FS check (0 Git subprocesses) that recognizes a sibling linked worktree
/// whose `.git` file points to `<main_root>/.git/worktrees/<name>` and whose
/// corresponding `<main_root>/.git/worktrees/<name>/gitdir` points back to `<wt>/.git`.
fn valid_worktrees_dir(main_root: &Path) -> Option<PathBuf> {
    if is_reparse_or_symlink(main_root) {
        return None;
    }
    let common_git = crate::git::resolve_verified_git_common_dir_pure_fs(main_root)
        .unwrap_or_else(|| main_root.join(".git"));
    let wt_dir = common_git.join("worktrees");
    (!is_reparse_or_symlink(&common_git) && wt_dir.is_dir() && !is_reparse_or_symlink(&wt_dir))
        .then_some(wt_dir)
}

fn find_linked_worktree_root(
    main_root: &Path,
    main_reparse_anc: Option<&Path>,
    worktrees_dir: Option<&Path>,
    raw_path: &str,
) -> Option<PathBuf> {
    if has_control_chars(raw_path) || is_unc_or_network_path(raw_path, Path::new(raw_path)) {
        return None;
    }
    let wt_dir = worktrees_dir?;
    let wt_dir_norm = norm_cmp_path(wt_dir);

    let abs_target = resolve_unresolved_path(main_root, raw_path);
    if is_unc_or_network_path(raw_path, &abs_target) {
        return None;
    }
    let mut cur = abs_target.parent();
    while let Some(dir) = cur {
        let dot_git = dir.join(".git");
        if let Ok(meta) = fs::symlink_metadata(&dot_git) {
            if meta.is_file() && !is_reparse_or_symlink_meta(&meta) && meta.len() <= 4096 {
                if let Ok(content) = fs::read_to_string(&dot_git) {
                    if let Some(rest) = content.trim().strip_prefix("gitdir:") {
                        let raw_gd = rest.trim();
                        if has_control_chars(raw_gd)
                            || is_unc_or_network_path(raw_gd, Path::new(raw_gd))
                        {
                            return None;
                        }
                        let gd = resolve_unresolved_path(dir, raw_gd);
                        if is_unc_or_network_path(raw_gd, &gd) {
                            return None;
                        }
                        let parent_matches =
                            gd.parent().is_some_and(|p| norm_cmp_path(p) == wt_dir_norm);
                        if parent_matches
                            && fs::symlink_metadata(&gd)
                                .is_ok_and(|gm| gm.is_dir() && !is_reparse_or_symlink_meta(&gm))
                        {
                            let back = gd.join("gitdir");
                            let back_ok = fs::symlink_metadata(&back).is_ok_and(|bm| {
                                bm.is_file() && !is_reparse_or_symlink_meta(&bm) && bm.len() <= 4096
                            }) && fs::read_to_string(&back).is_ok_and(|bp| {
                                let bp_trim = bp.trim();
                                !has_control_chars(bp_trim)
                                    && !is_unc_or_network_path(bp_trim, Path::new(bp_trim))
                                    && norm_cmp_path(&resolve_unresolved_path(&gd, bp_trim))
                                        == norm_cmp_path(&dot_git)
                            });
                            let reparse_ok = !is_reparse_or_symlink(dir)
                                && match (main_reparse_anc, find_reparse_in_path_hierarchy(dir)) {
                                    (_, None) => true,
                                    (Some(ma), Some(da)) => norm_cmp_path(ma) == norm_cmp_path(&da),
                                    (None, Some(_)) => false,
                                };
                            if back_ok && reparse_ok {
                                return Some(dir.to_path_buf());
                            }
                        }
                    }
                }
            }
            // Do not walk past an unrelated git boundary.
            return None;
        }
        cur = dir.parent();
    }
    None
}

fn check_resolved_target(
    full: &Path,
    rel: &str,
    worker_allowed: Option<&[String]>,
) -> Option<String> {
    if is_reparse_or_symlink(full) {
        return Some(format!(
            "HOOK_BLOCKED: target is a symlink or reparse point: {rel}"
        ));
    }
    if is_git_internal_path(rel) {
        return Some(format!("HOOK_BLOCKED: protected path '.git': {rel}"));
    }
    let rel_low = rel.to_ascii_lowercase();
    if rel_low == ".b3/policy.toml" || rel_low.ends_with("/.b3/policy.toml") {
        return Some(format!(
            "HOOK_BLOCKED: protected governance policy path: {rel}"
        ));
    }
    if is_protected_dot_b3_config_rel(rel) {
        return Some(format!("HOOK_BLOCKED: protected configuration path: {rel}"));
    }
    if test_secret_path(rel) {
        return Some(format!("HOOK_BLOCKED: protected secret path: {rel}"));
    }
    if let Some(allowed) = worker_allowed {
        if !test_path_match(rel, allowed) {
            return Some(format!(
                "HOOK_BLOCKED: write outside B3_WORKER_ALLOWED_PATHS: {rel}"
            ));
        }
    }
    None
}

fn check_state_target(
    sr: &Path,
    repo_root: &Path,
    full: &Path,
    rel: &str,
    worker_allowed: Option<&[String]>,
) -> Option<String> {
    if is_reparse_or_symlink(full) {
        return Some(format!(
            "HOOK_BLOCKED: target is a symlink or reparse point: {rel}"
        ));
    }
    if test_secret_path(rel) {
        return Some(format!("HOOK_BLOCKED: protected secret path: {rel}"));
    }
    match classify_state_rel_path(rel) {
        StatePathClass::Evidence => {
            return Some(format!("HOOK_BLOCKED: protected ship evidence path: {rel}"));
        }
        StatePathClass::NativeOwned => {
            return Some(format!(
                "HOOK_BLOCKED: protected native-owned state path: {rel}"
            ));
        }
        StatePathClass::AgentRunFile { namespace, run_id } => {
            let owned = active_worktree_run_id_pure_fs(sr, repo_root, &namespace);
            if owned.as_deref() != Some(run_id.as_str()) {
                return Some(format!(
                    "HOOK_BLOCKED: write to state run '{run_id}' not owned by current worktree"
                ));
            }
        }
    }
    if let Some(allowed) = worker_allowed {
        if !allowed.iter().any(|p| p == ".") {
            return Some(format!(
                "HOOK_BLOCKED: write outside B3_WORKER_ALLOWED_PATHS: {rel}"
            ));
        }
    }
    None
}

fn eval_before_file_write(event: &NormalizedEvent) -> HookOutcome {
    let Some(root) = resolve_event_project_root(event) else {
        return HookOutcome::Deny {
            message: "HOOK_BLOCKED: BeforeFileWrite requires resolved project_root".to_string(),
        };
    };
    if event.affected_paths.is_empty() {
        return HookOutcome::Deny {
            message: "HOOK_BLOCKED: BeforeFileWrite payload did not specify a target path"
                .to_string(),
        };
    }

    let wt_root = canonical_repo_root(&root);
    let worker_allowed = match parse_optional_env_paths("B3_WORKER_ALLOWED_PATHS") {
        Ok(v) => v,
        Err(e) => return HookOutcome::Deny { message: e.message },
    };

    let state_root = match resolve_repo_state_root(&wt_root) {
        Ok(sr) => sr,
        Err(e) => {
            return HookOutcome::Deny {
                message: format!("HOOK_BLOCKED: {}", e.message),
            };
        }
    };
    let state_guard_cmp = state_root
        .parent()
        .map(norm_cmp_path)
        .unwrap_or_else(|| norm_cmp_path(&state_root));
    let mut main_reparse_anc: Option<Option<PathBuf>> = None;
    let mut worktrees_dir: Option<Option<PathBuf>> = None;

    let check_contained_state = |full: &Path| -> Option<String> {
        let full_cmp = norm_cmp_path(full);
        if !path_matches_prefix(&full_cmp, &state_guard_cmp, cfg!(windows)) {
            return None;
        }
        let full_clean = crate::fs::strip_windows_verbatim_prefix(&full.to_string_lossy());
        if let Some((sr_full, sr_rel)) = resolve_safe_repo_write_path(&state_root, &full_clean) {
            return check_state_target(
                &state_root,
                &wt_root,
                &sr_full,
                &sr_rel,
                worker_allowed.as_deref(),
            );
        }
        if let Some(bsd) = state_root.parent() {
            if resolve_safe_repo_write_path(bsd, &full_clean).is_some() {
                return Some(
                    "HOOK_BLOCKED: protected native-owned state path outside active repository state root"
                        .to_string(),
                );
            }
        }
        None
    };

    for raw_path in &event.affected_paths {
        if let Some((full, rel)) = resolve_safe_repo_write_path(&root, raw_path) {
            let (canon_full, canon_rel) = if wt_root == root {
                (full, rel)
            } else {
                let full_clean = crate::fs::strip_windows_verbatim_prefix(&full.to_string_lossy());
                let Some((cf, cr)) = resolve_safe_repo_write_path(&wt_root, &full_clean) else {
                    return HookOutcome::Deny {
                        message: format!(
                            "HOOK_BLOCKED: unsafe write path (outside repository root, traversal, or symlink/reparse): {raw_path}"
                        ),
                    };
                };
                (cf, cr)
            };
            if let Some(msg) =
                check_resolved_target(&canon_full, &canon_rel, worker_allowed.as_deref())
            {
                return HookOutcome::Deny { message: msg };
            }
            if let Some(msg) = check_contained_state(&canon_full) {
                return HookOutcome::Deny { message: msg };
            }
            continue;
        }

        let raw_clean = crate::fs::strip_windows_verbatim_prefix(raw_path);
        let raw_cmp = norm_cmp_path(Path::new(&raw_clean));
        if path_matches_prefix(&raw_cmp, &state_guard_cmp, cfg!(windows)) {
            if let Some(msg) = check_contained_state(Path::new(&raw_clean)) {
                return HookOutcome::Deny { message: msg };
            }
        }

        // D6: Only the unconstrained primary worktree (`wt_root/.git` dir + no worker scope)
        // may address sibling linked worktrees; scoped workers and linked worktrees stay isolated.
        if worker_allowed.is_none() && wt_root.join(".git").is_dir() {
            let mra =
                main_reparse_anc.get_or_insert_with(|| find_reparse_in_path_hierarchy(&wt_root));
            let wd = worktrees_dir.get_or_insert_with(|| valid_worktrees_dir(&wt_root));
            if let Some(linked_wt) =
                find_linked_worktree_root(&wt_root, mra.as_deref(), wd.as_deref(), raw_path)
            {
                if let Some((full, rel)) = resolve_safe_repo_write_path(&linked_wt, raw_path) {
                    if let Some(msg) = check_resolved_target(&full, &rel, worker_allowed.as_deref())
                    {
                        return HookOutcome::Deny { message: msg };
                    }
                    if let Some(msg) = check_contained_state(&full) {
                        return HookOutcome::Deny { message: msg };
                    }
                    continue;
                }
            }
        }

        if Path::new(raw_path.trim()).is_absolute() {
            if let Some((full, rel)) = resolve_safe_repo_write_path(&state_root, raw_path) {
                if let Some(msg) = check_state_target(
                    &state_root,
                    &wt_root,
                    &full,
                    &rel,
                    worker_allowed.as_deref(),
                ) {
                    return HookOutcome::Deny { message: msg };
                }
                continue;
            }
        }

        let norm_raw = normalize_path_value(raw_path);
        let msg = if is_git_internal_path(&norm_raw) {
            format!("HOOK_BLOCKED: protected path '.git' cannot be modified: {raw_path}")
        } else {
            format!(
                "HOOK_BLOCKED: unsafe write path (outside project_root, traversal, or symlink/reparse): {raw_path}"
            )
        };
        return HookOutcome::Deny { message: msg };
    }

    HookOutcome::Allow
}

// Lightweight lexical Git command tripwire (Tier 0, 0 Git subprocesses, not a security sandbox).
fn tokenize_shell_segments(cmd: &str) -> Vec<Vec<String>> {
    let mut chars = cmd.chars().peekable();
    let mut segments: Vec<Vec<String>> = Vec::new();
    let mut cur_seg: Vec<String> = Vec::new();
    let mut cur_tok = String::new();
    let mut in_tok = false;
    let mut quote: Option<char> = None;
    let mut prev_redir = false;

    let flush_tok = |tok: &mut String, in_t: &mut bool, seg: &mut Vec<String>| {
        if *in_t {
            seg.push(std::mem::take(tok));
            *in_t = false;
        }
    };
    let flush_seg =
        |tok: &mut String, in_t: &mut bool, seg: &mut Vec<String>, segs: &mut Vec<Vec<String>>| {
            flush_tok(tok, in_t, seg);
            if !seg.is_empty() {
                segs.push(std::mem::take(seg));
            }
        };

    while let Some(ch) = chars.next() {
        match quote {
            Some('\'') => {
                if ch == '\'' {
                    quote = None;
                } else {
                    cur_tok.push(ch);
                }
                prev_redir = false;
            }
            Some('"') => {
                if ch == '\\' && matches!(chars.peek(), Some('"' | '\\' | '$' | '`' | '\n')) {
                    if let Some(next_ch) = chars.next() {
                        if next_ch != '\n' {
                            cur_tok.push(next_ch);
                        }
                    }
                } else if ch == '"' {
                    quote = None;
                } else {
                    cur_tok.push(ch);
                }
                prev_redir = false;
            }
            _ => match ch {
                ' ' | '\t' | '\r' => {
                    flush_tok(&mut cur_tok, &mut in_tok, &mut cur_seg);
                    prev_redir = false;
                }
                '\n' | ';' | '(' | ')' => {
                    flush_seg(&mut cur_tok, &mut in_tok, &mut cur_seg, &mut segments);
                    prev_redir = false;
                }
                '{' | '}' if !in_tok => {
                    flush_seg(&mut cur_tok, &mut in_tok, &mut cur_seg, &mut segments);
                    prev_redir = false;
                }
                '|' => {
                    flush_seg(&mut cur_tok, &mut in_tok, &mut cur_seg, &mut segments);
                    let _ = chars.next_if_eq(&'|');
                    prev_redir = false;
                }
                '&' if prev_redir => {
                    cur_tok.push('&');
                    in_tok = true;
                    prev_redir = false;
                }
                '&' => {
                    flush_seg(&mut cur_tok, &mut in_tok, &mut cur_seg, &mut segments);
                    let _ = chars.next_if_eq(&'&');
                    prev_redir = false;
                }
                '#' if !in_tok => {
                    for c in chars.by_ref() {
                        if c == '\n' {
                            break;
                        }
                    }
                    prev_redir = false;
                }
                '\'' | '"' => {
                    quote = Some(ch);
                    in_tok = true;
                    prev_redir = false;
                }
                '\\' => {
                    if let Some(next_ch) = chars.next() {
                        if next_ch != '\n' {
                            // D8: Preserve unquoted Windows path separators (`C:\Git\bin\git.exe`,
                            // `.b3\ship\runs\r1`) while still unescaping shell metacharacters.
                            let preserve_win_sep = !cur_tok.starts_with('-')
                                && !matches!(
                                    next_ch,
                                    '-' | ' '
                                        | '\t'
                                        | '\r'
                                        | '\''
                                        | '"'
                                        | ';'
                                        | '|'
                                        | '&'
                                        | '('
                                        | ')'
                                        | '<'
                                        | '>'
                                        | '$'
                                        | '`'
                                        | '#'
                                )
                                && (cfg!(windows)
                                    || cur_tok.contains('\\')
                                    || cur_tok.starts_with('.')
                                    || (cur_tok.len() >= 2
                                        && cur_tok.as_bytes()[0].is_ascii_alphabetic()
                                        && cur_tok.as_bytes()[1] == b':'));
                            if preserve_win_sep {
                                cur_tok.push('\\');
                            }
                            cur_tok.push(next_ch);
                            in_tok = true;
                        }
                    }
                    prev_redir = false;
                }
                _ => {
                    cur_tok.push(ch);
                    in_tok = true;
                    prev_redir = matches!(ch, '>' | '<');
                }
            },
        }
    }
    flush_seg(&mut cur_tok, &mut in_tok, &mut cur_seg, &mut segments);
    segments
}

fn is_env_assignment(tok: &str) -> bool {
    tok.split_once('=').is_some_and(|(name, _)| {
        let mut ch = name.chars();
        ch.next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && ch.all(|c| c.is_ascii_alphanumeric() || c == '_')
    })
}

fn command_basename(raw: &str) -> String {
    let leaf = raw
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(raw)
        .to_ascii_lowercase();
    leaf.strip_suffix(".exe")
        .or_else(|| leaf.strip_suffix(".cmd"))
        .or_else(|| leaf.strip_suffix(".bat"))
        .unwrap_or(&leaf)
        .to_string()
}

enum GitSubcmdParse<'a> {
    Subcommand(&'a str, &'a [String]),
    Blocked(String),
    None,
}

fn is_blocked_git_config_override(val: &str) -> bool {
    let key = val.split_once('=').map_or(val, |(k, _)| k).trim();
    key.eq_ignore_ascii_case("core.hookspath")
}

fn parse_git_subcommand(args: &[String]) -> GitSubcmdParse<'_> {
    let mut i = 0usize;
    while i < args.len() {
        let a = args[i].as_str();
        if !a.starts_with('-') {
            return GitSubcmdParse::Subcommand(a, &args[i + 1..]);
        }
        if a == "--" {
            return GitSubcmdParse::None;
        }
        if a == "-c" || a == "--config-env" {
            if let Some(val) = args.get(i + 1) {
                if is_blocked_git_config_override(val) {
                    return GitSubcmdParse::Blocked(
                        "HOOK_BLOCKED: overriding 'core.hooksPath' via git -c / --config-env is blocked"
                            .to_string(),
                    );
                }
            }
            i += 2;
            continue;
        }
        if let Some(val) = a
            .strip_prefix("-c=")
            .or_else(|| a.strip_prefix("--config-env="))
            .or_else(|| (a.starts_with("-c") && a.len() > 2).then(|| &a[2..]))
        {
            if is_blocked_git_config_override(val) {
                return GitSubcmdParse::Blocked(
                    "HOOK_BLOCKED: overriding 'core.hooksPath' via git -c / --config-env is blocked"
                        .to_string(),
                );
            }
            i += 1;
            continue;
        }
        i += if matches!(
            a,
            "-C" | "--git-dir" | "--work-tree" | "--namespace" | "--super-prefix" | "--exec-path"
        ) {
            2
        } else {
            1
        };
    }
    GitSubcmdParse::None
}

fn short_cluster_has(arg: &str, needle: char, value_flags: &[char]) -> bool {
    arg.starts_with('-')
        && !arg.starts_with("--")
        && arg.len() >= 2
        && arg[1..]
            .chars()
            .take_while(|c| !value_flags.contains(c))
            .any(|c| c == needle)
}

fn eval_git_command(
    subcmd: &str,
    args: &[String],
    event: &NormalizedEvent,
    project_root_cache: &mut Option<Option<PathBuf>>,
) -> Option<String> {
    match subcmd {
        "push" => {
            for arg in args {
                if arg == "--" {
                    break;
                }
                if arg == "--force" || short_cluster_has(arg, 'f', &['o', 'C']) {
                    return Some("HOOK_BLOCKED: 'git push --force' / '-f' is blocked (use --force-with-lease if intentional)".to_string());
                }
                if arg == "--no-verify" {
                    return Some("HOOK_BLOCKED: 'git push --no-verify' is blocked".to_string());
                }
            }
        }
        "merge" => {
            // Note: `-S`/`--gpg-sign` is OPT_OPTARG in Git (optional attached value only,
            // never consumes next argv token), so it must NOT be in `value_long`/`value_short`.
            let value_long = [
                "-m",
                "--message",
                "-F",
                "--file",
                "-s",
                "--strategy",
                "-X",
                "--strategy-option",
                "--cleanup",
                "--into-name",
            ];
            let value_short = ['m', 'F', 's', 'X'];
            let mut skip_next = false;
            for arg in args {
                if skip_next {
                    skip_next = false;
                    continue;
                }
                if arg == "--" {
                    break;
                }
                if arg == "--no-verify" {
                    return Some("HOOK_BLOCKED: 'git merge --no-verify' is blocked".to_string());
                }
                let consumes_next = arg.starts_with('-') && !arg.starts_with("--") && {
                    let mut iter = arg[1..].chars();
                    let mut needs_next = false;
                    while let Some(c) = iter.next() {
                        if value_short.contains(&c) {
                            needs_next = iter.next().is_none();
                            break;
                        }
                    }
                    needs_next
                };
                if value_long.contains(&arg.as_str()) || consumes_next {
                    skip_next = true;
                }
            }
        }
        "reset" => {
            for arg in args {
                if arg == "--" {
                    break;
                }
                if arg == "--hard" {
                    return Some("HOOK_BLOCKED: 'git reset --hard' is blocked".to_string());
                }
            }
        }
        "commit" => {
            // Note: `-S`/`--gpg-sign` and `-u`/`--untracked-files` are OPT_OPTARG in Git
            // (optional attached value only, never consume next argv token).
            let value_long = [
                "-m",
                "--message",
                "-F",
                "--file",
                "-C",
                "--reuse-message",
                "-c",
                "--reedit-message",
                "--fixup",
                "--squash",
                "--author",
                "--date",
                "--cleanup",
                "--pathspec-from-file",
                "-t",
                "--template",
            ];
            let value_short = ['m', 'F', 'C', 'c', 't'];
            let mut skip_next = false;
            for arg in args {
                if skip_next {
                    skip_next = false;
                    continue;
                }
                if arg == "--" {
                    break;
                }
                if arg == "--no-verify" || short_cluster_has(arg, 'n', &value_short) {
                    return Some(
                        "HOOK_BLOCKED: 'git commit --no-verify' / '-n' is blocked".to_string(),
                    );
                }
                // D8: Only consume the next argv token when the FIRST value-taking short flag
                // appears at the end of the cluster (so `-m"init"` does NOT skip `--no-verify`).
                let consumes_next = arg.starts_with('-') && !arg.starts_with("--") && {
                    let mut iter = arg[1..].chars();
                    let mut needs_next = false;
                    while let Some(c) = iter.next() {
                        if value_short.contains(&c) {
                            needs_next = iter.next().is_none();
                            break;
                        }
                    }
                    needs_next
                };
                if value_long.contains(&arg.as_str()) || consumes_next {
                    skip_next = true;
                }
            }
        }
        "add" => {
            let mut has_all = false;
            let mut after_dd = false;
            let mut skip_next = false;
            let mut has_dot = false;
            for arg in args {
                if skip_next {
                    skip_next = false;
                    continue;
                }
                if !after_dd && arg == "--" {
                    after_dd = true;
                    continue;
                }
                if !after_dd && arg.starts_with('-') {
                    if arg == "--all" || short_cluster_has(arg, 'A', &[]) {
                        has_all = true;
                    } else if matches!(arg.as_str(), "--chmod" | "--pathspec-from-file") {
                        skip_next = true;
                    }
                    continue;
                }
                let trimmed = arg.trim_end_matches(['/', '\\']);
                let norm = normalize_path_value(if trimmed.is_empty() { arg } else { trimmed })
                    .to_ascii_lowercase();
                if norm == "." || norm == "./" {
                    has_dot = true;
                }
                if norm == ".b3" || test_checkpoint_path(&norm) {
                    return Some(format!(
                        "HOOK_BLOCKED: staging B3 checkpoint path is blocked: {arg}"
                    ));
                }
            }
            if has_all || has_dot {
                let project_root = project_root_cache
                    .get_or_insert_with(|| resolve_event_project_root(event))
                    .as_deref();
                if project_root.is_some_and(|r| r.join(".b3").is_dir()) {
                    return Some("HOOK_BLOCKED: 'git add -A' / 'git add .' is blocked when .b3/ exists (stage explicit paths instead)".to_string());
                }
            }
        }
        _ => {}
    }
    None
}

fn is_protected_hook_env_name(name: &str) -> bool {
    matches!(name, "B3_HOOK_ACTIVE" | "B3_HOOK_MODE")
}

fn scan_command_segment(mut seg: &[String]) -> (bool, &[String]) {
    loop {
        while let Some(first) = seg.first() {
            if let Some((k, _)) = first.split_once('=') {
                if is_protected_hook_env_name(k) {
                    return (true, &[]);
                }
                if is_env_assignment(first) {
                    seg = &seg[1..];
                    continue;
                }
            }
            break;
        }
        let Some(first) = seg.first() else {
            return (false, seg);
        };
        match command_basename(first).as_str() {
            "command" | "exec" | "nohup" | "time" => {
                seg = &seg[1..];
                while let Some(a) = seg.first() {
                    if a == "--" {
                        seg = &seg[1..];
                        break;
                    }
                    if a.starts_with('-') {
                        seg = &seg[1..];
                    } else {
                        break;
                    }
                }
            }
            "env" => {
                seg = &seg[1..];
                while let Some(a) = seg.first() {
                    if a == "--" {
                        seg = &seg[1..];
                        break;
                    }
                    if let Some((k, _)) = a.split_once('=') {
                        if is_protected_hook_env_name(k) {
                            return (true, &[]);
                        }
                        if is_env_assignment(a) {
                            seg = &seg[1..];
                            continue;
                        }
                    }
                    if matches!(a.as_str(), "-u" | "--unset" | "-C" | "--chdir") {
                        seg = if seg.len() >= 2 { &seg[2..] } else { &[] };
                    } else if a.starts_with('-') {
                        seg = &seg[1..];
                    } else {
                        break;
                    }
                }
            }
            "export" => {
                let sets_prot = seg[1..].iter().any(|a| {
                    is_protected_hook_env_name(a)
                        || a.split_once('=')
                            .is_some_and(|(k, _)| is_protected_hook_env_name(k))
                });
                return (sets_prot, seg);
            }
            _ => return (false, seg),
        }
    }
}

fn eval_before_command(event: &NormalizedEvent) -> HookOutcome {
    let Some(cmd_raw) = event.command.as_deref().filter(|s| !s.trim().is_empty()) else {
        return HookOutcome::Allow;
    };
    let mut project_root_cache: Option<Option<PathBuf>> = None;
    for seg in &tokenize_shell_segments(cmd_raw) {
        let (sets_prot, stripped) = scan_command_segment(seg);
        if sets_prot {
            return HookOutcome::Deny {
                message: "HOOK_BLOCKED: setting B3_HOOK_ACTIVE or B3_HOOK_MODE in shell commands is blocked"
                    .to_string(),
            };
        }
        let Some((prog_raw, args)) = stripped.split_first() else {
            continue;
        };
        if command_basename(prog_raw) == "git" {
            match parse_git_subcommand(args) {
                GitSubcmdParse::Blocked(msg) => return HookOutcome::Deny { message: msg },
                GitSubcmdParse::Subcommand(subcmd, sub_args) => {
                    if let Some(msg) =
                        eval_git_command(subcmd, sub_args, event, &mut project_root_cache)
                    {
                        return HookOutcome::Deny { message: msg };
                    }
                }
                GitSubcmdParse::None => {}
            }
        }
    }
    HookOutcome::Allow
}

fn eval_before_commit(event: &NormalizedEvent) -> HookOutcome {
    let Some(root) = resolve_event_project_root(event) else {
        return HookOutcome::Deny {
            message: "HOOK_BLOCKED: BeforeCommit requires resolved project_root".to_string(),
        };
    };
    let root_str = root.to_string_lossy().into_owned();
    let receipt = env_nonempty("B3_VERIFY_RECEIPT").unwrap_or_default();
    let allowed = env_nonempty("B3_ALLOWED_PATHS");

    match precommit::run_for_hook(&root_str, allowed.as_deref(), &receipt) {
        Ok(_) => HookOutcome::Allow,
        Err(e) => HookOutcome::Deny { message: e.message },
    }
}

fn eval_before_push_or_merge(event: &NormalizedEvent) -> HookOutcome {
    let Some(root) = resolve_event_project_root(event) else {
        return HookOutcome::Deny {
            message: format!(
                "HOOK_BLOCKED: {} requires resolved project_root",
                event.event.as_str()
            ),
        };
    };
    let root_str = root.to_string_lossy().into_owned();
    let ledger_path = env_nonempty("B3_LEDGER_PATH").unwrap_or_default();
    let receipt_path = env_nonempty("B3_VERIFY_RECEIPT").unwrap_or_default();
    let is_push = event.event == EventKind::BeforePush;

    match merge_policy::check_git_hook_operation(
        &root_str,
        is_push,
        &event.git_args,
        &event.git_stdin,
        &ledger_path,
        &receipt_path,
    ) {
        Ok(None) => HookOutcome::Allow,
        Ok(Some(message)) => HookOutcome::Advisory { message },
        Err(e) => HookOutcome::Deny { message: e.message },
    }
}

fn receipt_scope_covers_edited_paths(
    root: &Path,
    rec_scope: &str,
    edited_paths: &[String],
) -> bool {
    if edited_paths.is_empty() {
        return false;
    }
    let mut main_reparse_anc: Option<Option<PathBuf>> = None;
    let mut worktrees_dir: Option<Option<PathBuf>> = None;
    let rel_paths: Vec<String> = edited_paths
        .iter()
        .filter_map(|p| {
            resolve_safe_repo_write_path(root, p)
                .map(|(_, rel)| rel)
                .or_else(|| {
                    let mra = main_reparse_anc
                        .get_or_insert_with(|| find_reparse_in_path_hierarchy(root));
                    let wd = worktrees_dir.get_or_insert_with(|| valid_worktrees_dir(root));
                    find_linked_worktree_root(root, mra.as_deref(), wd.as_deref(), p)
                        .and_then(|wt| resolve_safe_repo_write_path(&wt, p))
                        .map(|(_, rel)| rel)
                })
        })
        .collect();
    let rec_scope = rec_scope.trim();
    if rec_scope == "ALL" {
        !rel_paths.is_empty()
    } else {
        let patterns = crate::fs::split_canonical_path_csv(rec_scope);
        rel_paths.iter().any(|p| test_path_match(p, &patterns))
    }
}

fn read_bounded_nonlink_file(path: &Path, max_bytes: usize) -> Option<String> {
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || is_reparse_or_symlink_meta(&meta) || meta.len() > max_bytes as u64 {
        return None;
    }
    let file = fs::File::open(path).ok()?;
    let mut buf = Vec::new();
    file.take(max_bytes as u64 + 1).read_to_end(&mut buf).ok()?;
    if buf.len() > max_bytes {
        return None;
    }
    String::from_utf8(buf).ok()
}

fn resolve_pure_fs_receipt_path(root: &Path, receipt_path: &str) -> Option<PathBuf> {
    let trimmed = receipt_path.trim();
    if trimmed.is_empty()
        || has_control_chars(trimmed)
        || is_unc_or_network_path(trimmed, Path::new(trimmed))
    {
        return None;
    }
    resolve_artifact_path(root, trimmed, ArtifactPurpose::VerifyReceipt)
        .map(|(p, _)| p)
        .or_else(|| resolve_safe_repo_write_path(root, trimmed).map(|(p, _)| p))
}

fn check_receipt_freshness_advisory(root: &Path, receipt_path: &str) -> HookOutcome {
    let vr = test_verify_receipt(root, receipt_path, &[], "", "", "");
    if vr.code != 0 {
        return HookOutcome::Advisory {
            message: format!(
                "HOOK_ADVISORY: verification receipt '{}' is not fresh ({}); re-verify before commit",
                receipt_path, vr.message
            ),
        };
    }
    HookOutcome::Allow
}

fn eval_after_file_write(event: &NormalizedEvent) -> HookOutcome {
    let Some(receipt_path) = env_nonempty("B3_VERIFY_RECEIPT") else {
        return HookOutcome::Allow;
    };
    let Some(root) = resolve_event_project_root(event) else {
        return HookOutcome::Allow;
    };
    let Some(full_receipt) = resolve_pure_fs_receipt_path(&root, &receipt_path) else {
        return HookOutcome::Advisory {
            message: format!(
                "HOOK_ADVISORY: verification receipt '{}' is not fresh (missing or unsafe path); re-verify before commit",
                receipt_path
            ),
        };
    };
    let Some(raw_text) = read_bounded_nonlink_file(&full_receipt, 65_536) else {
        return HookOutcome::Advisory {
            message: format!(
                "HOOK_ADVISORY: verification receipt '{}' is not fresh (missing or unreadable); re-verify before commit",
                receipt_path
            ),
        };
    };

    let mut status: Option<&str> = None;
    let mut relevant_paths = "";
    for raw_line in raw_text.lines() {
        let ln = raw_line.trim();
        if ln.is_empty() {
            continue;
        }
        let Some((k, v)) = ln.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim();
        if key == "status" {
            status = Some(val);
        } else if key == "relevant_paths" {
            relevant_paths = val;
        }
    }
    if status != Some("PASS") {
        return HookOutcome::Advisory {
            message: format!(
                "HOOK_ADVISORY: verification receipt '{}' is not fresh (status is not PASS); re-verify before commit",
                receipt_path
            ),
        };
    }
    if receipt_scope_covers_edited_paths(&root, relevant_paths, &event.affected_paths) {
        return HookOutcome::Advisory {
            message: format!(
                "HOOK_ADVISORY: edited file(s) fall within verification receipt '{}' scope; re-verify if behavior changed",
                receipt_path
            ),
        };
    }
    HookOutcome::Allow
}

fn eval_completion(event: &NormalizedEvent) -> HookOutcome {
    if event.continuation_active {
        return HookOutcome::Allow;
    }
    let Some(receipt_path) = env_nonempty("B3_VERIFY_RECEIPT") else {
        return HookOutcome::Allow;
    };
    let Some(root) = resolve_event_project_root(event) else {
        return HookOutcome::Allow;
    };
    check_receipt_freshness_advisory(&root, &receipt_path)
}

fn current_pointer_mtime(
    state_root: &Path,
    wt_root: &Path,
    ns: &str,
    run_id: &str,
) -> Option<std::time::SystemTime> {
    let ptr = state_root
        .join(ns)
        .join("current")
        .join(worktree_key_for_wt(wt_root));
    let meta = fs::symlink_metadata(&ptr).ok()?;
    if is_reparse_or_symlink_meta(&meta) || !meta.is_file() {
        return None;
    }
    let raw = read_bounded_nonlink_file(&ptr, 4096)?;
    if raw.lines().next().map(str::trim) == Some(run_id) {
        return meta.modified().ok();
    }
    None
}

fn inspect_active_run_readonly(event: &NormalizedEvent) -> Option<(String, &'static str)> {
    let root = resolve_event_project_root(event)?;
    let wt_root = canonical_repo_root(&root);
    let state_root = resolve_repo_state_root(&wt_root).ok()?;
    let mut best: Option<(String, &'static str, Option<std::time::SystemTime>)> = None;
    for ns in ["ship", "research-ship"] {
        let Some(run_id) = active_worktree_run_id_pure_fs(&state_root, &wt_root, ns) else {
            continue;
        };
        let runs_dir = state_root.join(ns).join("runs");
        if is_reparse_or_symlink(&runs_dir) {
            continue;
        }
        let run_dir = runs_dir.join(&run_id);
        let Ok(run_meta) = fs::symlink_metadata(&run_dir) else {
            continue;
        };
        if is_reparse_or_symlink_meta(&run_meta) || !run_meta.is_dir() {
            continue;
        }
        let prog_path = run_dir.join("progress.md");
        if let Ok(prog_meta) = fs::symlink_metadata(&prog_path) {
            if is_reparse_or_symlink_meta(&prog_meta) || !prog_meta.is_file() {
                continue;
            }
            if let Some(prog_raw) = read_bounded_nonlink_file(&prog_path, 65_536) {
                if crate::guard::paths::read_header_run_status(&prog_raw)
                    .ok()
                    .flatten()
                    .is_some_and(|st| st.eq_ignore_ascii_case("PASS"))
                {
                    continue;
                }
            }
        }
        let ptr_mtime = current_pointer_mtime(&state_root, &wt_root, ns, &run_id)
            .or_else(|| run_meta.modified().ok());
        match &best {
            None => best = Some((run_id, ns, ptr_mtime)),
            Some((_, _, best_mtime)) => {
                let is_newer = match (ptr_mtime, *best_mtime) {
                    (Some(cur), Some(prev)) => cur > prev,
                    (Some(_), None) => true,
                    _ => false,
                };
                if is_newer {
                    best = Some((run_id, ns, ptr_mtime));
                }
            }
        }
    }
    best.map(|(run_id, ns, _)| (run_id, ns))
}

fn eval_before_compact(event: &NormalizedEvent) -> HookOutcome {
    let message = match inspect_active_run_readonly(event) {
        Some((run_id, "ship")) => format!(
            "HOOK_ADVISORY: before_compact (read-only): active_run={run_id} (ship); after compaction, run 'b3 guard run-check --resume-packet --run-id {run_id}' to restore validated run state"
        ),
        Some((run_id, ns)) => format!(
            "HOOK_ADVISORY: before_compact (read-only): active_run={run_id} ({ns}); after compaction, run 'b3 guard run-check --resume-packet --run-id {run_id} --namespace {ns}' to restore validated run state"
        ),
        None => "HOOK_ADVISORY: before_compact (read-only): active_run=none; after compaction, run 'b3 guard run-check --resume-packet' if resuming an active B3 run".to_string(),
    };
    HookOutcome::Advisory { message }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fs::next_tmp_suffix;
    use crate::git::run_git;
    use crate::json::parse_json;

    enum SavedEnvSlot {
        HookVar(&'static str, Option<Option<String>>),
        StateDir(Option<PathBuf>),
        PersonalConfig(Option<Option<String>>),
        HookModeConfig(Option<Option<String>>),
    }

    struct EnvGuard {
        saved: Vec<SavedEnvSlot>,
    }

    impl EnvGuard {
        fn new(vars: &[(&'static str, Option<&str>)]) -> Self {
            let mut saved = Vec::with_capacity(vars.len() + 1);
            for &(k, v) in vars {
                let val_owned = v.map(str::to_string);
                match k {
                    "B3_STATE_DIR" => {
                        let prev = crate::guard::paths::swap_test_state_dir_override(
                            val_owned.map(PathBuf::from),
                        );
                        saved.push(SavedEnvSlot::StateDir(prev));
                    }
                    "B3_CONFIG_PERSONAL" => {
                        let prev =
                            crate::config::swap_test_config_personal_override(Some(val_owned));
                        saved.push(SavedEnvSlot::PersonalConfig(prev));
                    }
                    "B3_HOOK_MODE" => {
                        let prev =
                            crate::config::swap_test_hook_mode_override(Some(val_owned.clone()));
                        saved.push(SavedEnvSlot::HookModeConfig(prev));
                        let prev_h =
                            TEST_HOOK_ENV.with(|cell| cell.borrow_mut().insert(k, val_owned));
                        saved.push(SavedEnvSlot::HookVar(k, prev_h));
                    }
                    _ => {
                        let prev =
                            TEST_HOOK_ENV.with(|cell| cell.borrow_mut().insert(k, val_owned));
                        saved.push(SavedEnvSlot::HookVar(k, prev));
                    }
                }
            }
            Self { saved }
        }
    }

    impl Drop for EnvGuard {
        fn drop(&mut self) {
            for slot in self.saved.drain(..).rev() {
                match slot {
                    SavedEnvSlot::HookVar(k, prev) => {
                        TEST_HOOK_ENV.with(|cell| {
                            let mut map = cell.borrow_mut();
                            match prev {
                                Some(v) => {
                                    map.insert(k, v);
                                }
                                None => {
                                    map.remove(k);
                                }
                            }
                        });
                    }
                    SavedEnvSlot::StateDir(prev) => {
                        crate::guard::paths::swap_test_state_dir_override(prev);
                    }
                    SavedEnvSlot::PersonalConfig(prev) => {
                        crate::config::swap_test_config_personal_override(prev);
                    }
                    SavedEnvSlot::HookModeConfig(prev) => {
                        crate::config::swap_test_hook_mode_override(prev);
                    }
                }
            }
        }
    }

    fn clear_hook_env() -> EnvGuard {
        EnvGuard::new(&[
            ("B3_HOOK_ACTIVE", None),
            ("B3_HOOK_MODE", None),
            ("B3_WORKER_ALLOWED_PATHS", None),
            ("B3_ALLOWED_PATHS", None),
            ("B3_VERIFY_RECEIPT", None),
            ("B3_LEDGER_PATH", None),
            ("B3_CONFIG_PERSONAL", None),
            ("B3_STATE_DIR", None),
        ])
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("b3_hook_disp_{name}_{}", next_tmp_suffix()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn make_write_event(root: Option<&str>, paths: &[&str]) -> NormalizedEvent {
        NormalizedEvent {
            event: EventKind::BeforeFileWrite,
            raw_event_name: "preToolUse".to_string(),
            project_root: root.map(str::to_string),
            cwd: root.map(str::to_string),
            affected_paths: paths.iter().map(|s| (*s).to_string()).collect(),
            command: None,
            continuation_active: false,
            git_args: Vec::new(),
            git_stdin: String::new(),
        }
    }

    fn make_cmd_event(root: Option<&str>, cmd: &str) -> NormalizedEvent {
        NormalizedEvent {
            event: EventKind::BeforeCommand,
            raw_event_name: "beforeShellExecution".to_string(),
            project_root: root.map(str::to_string),
            cwd: root.map(str::to_string),
            affected_paths: Vec::new(),
            command: Some(cmd.to_string()),
            continuation_active: false,
            git_args: Vec::new(),
            git_stdin: String::new(),
        }
    }

    #[test]
    fn recursion_guard_and_off_mode_allow_immediately() {
        let _env = clear_hook_env();

        let dir = temp_dir("recursion");
        let deny_ev = make_write_event(Some(&dir.to_string_lossy()), &[".git/config"]);
        assert!(matches!(
            dispatch_event(&deny_ev, &HookConfig::default()),
            HookOutcome::Deny { .. }
        ));

        {
            let _rec = EnvGuard::new(&[("B3_HOOK_ACTIVE", Some("1"))]);
            assert_eq!(
                dispatch_event(&deny_ev, &HookConfig::default()),
                HookOutcome::Allow
            );
            let payload = r#"{"hookEventName":"PreToolUse","toolCall":{"name":"run_command","args":{"CommandLine":"git push --force"}}}"#;
            let (resp, out) = run_hook("antigravity", None, None, None, payload).unwrap();
            assert_eq!(out, HookOutcome::Allow);
            assert_eq!(
                parse_json(&resp.stdout)
                    .unwrap()
                    .get("decision")
                    .and_then(|v| v.as_str()),
                Some("allow")
            );
        }

        let off_cfg = HookConfig {
            enabled: false,
            mode: HookMode::Enforce,
        };
        assert_eq!(dispatch_event(&deny_ev, &off_cfg), HookOutcome::Allow);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn before_file_write_enforces_containment_and_linked_worktrees() {
        let _env = clear_hook_env();
        let cfg = HookConfig::default();

        // Missing root or missing target path -> Deny in enforce, Advisory in audit, Allow in off
        assert!(matches!(
            dispatch_event(&make_write_event(None, &["src/lib.rs"]), &cfg),
            HookOutcome::Deny { .. }
        ));
        let fixture = crate::guard::test_support::TempDirGuard::new_non_git("write-rules");
        let root = fixture.join("root");
        fs::create_dir(&root).unwrap();
        let root_str = root.to_string_lossy().into_owned();
        assert!(matches!(
            dispatch_event(&make_write_event(Some(&root_str), &[]), &cfg),
            HookOutcome::Deny { .. }
        ));
        let audit_cfg = HookConfig {
            enabled: true,
            mode: HookMode::Audit,
        };
        assert!(matches!(
            dispatch_event(&make_write_event(None, &["src/lib.rs"]), &audit_cfg),
            HookOutcome::Advisory { .. }
        ));

        let outside = fixture.join("outside");
        fs::create_dir(&outside).unwrap();
        let outside_file = outside.join("escape.txt").to_string_lossy().into_owned();
        assert_eq!(
            dispatch_event(&make_write_event(Some(&root_str), &["src/main.rs"]), &cfg),
            HookOutcome::Allow
        );
        for blocked in [
            "../outside.txt",
            "src/../../outside.txt",
            &outside_file,
            ".git/config",
            ".b3/config.toml",
            ".b3/policy.toml",
            ".b3/home",
            ".env",
            "keys/id_rsa",
        ] {
            assert!(
                matches!(
                    dispatch_event(&make_write_event(Some(&root_str), &[blocked]), &cfg),
                    HookOutcome::Deny { .. }
                ),
                "expected Deny for {blocked}"
            );
        }
        assert_eq!(
            dispatch_event(&make_write_event(Some(&root_str), &[".env.example"]), &cfg),
            HookOutcome::Allow
        );

        // B3_WORKER_ALLOWED_PATHS
        {
            let _g = EnvGuard::new(&[("B3_WORKER_ALLOWED_PATHS", Some("src/hook"))]);
            assert!(matches!(
                dispatch_event(&make_write_event(Some(&root_str), &["src/lib.rs"]), &cfg),
                HookOutcome::Deny { .. }
            ));
            assert_eq!(
                dispatch_event(
                    &make_write_event(Some(&root_str), &["src/hook/dispatch.rs"]),
                    &cfg
                ),
                HookOutcome::Allow
            );
        }

        // Sibling linked worktree validation (0 Git subprocesses, requires bidirectional gitdir link)
        let wt_meta = root.join(".git/worktrees/wt1");
        let wt_sibling = fixture.join("wt_sibling");
        fs::create_dir(&wt_sibling).unwrap();
        let wt_spoof = fixture.join("wt_spoof");
        fs::create_dir(&wt_spoof).unwrap();
        fs::create_dir_all(&wt_meta).unwrap();
        fs::create_dir_all(root.join(".git/objects")).unwrap();
        fs::write(root.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
        let wt_git = wt_sibling.join(".git");
        fs::write(
            &wt_git,
            format!("gitdir: {}\n", wt_meta.to_string_lossy().replace('\\', "/")),
        )
        .unwrap();
        fs::write(
            wt_meta.join("gitdir"),
            format!("{}\n", wt_git.to_string_lossy().replace('\\', "/")),
        )
        .unwrap();
        fs::write(
            wt_spoof.join(".git"),
            format!(
                "gitdir: {}\n",
                root.join(".git/worktrees/missing")
                    .to_string_lossy()
                    .replace('\\', "/")
            ),
        )
        .unwrap();
        let wt_ok = wt_sibling.join("src/ok.rs").to_string_lossy().into_owned();
        let wt_env = wt_sibling.join(".env").to_string_lossy().into_owned();
        let spoof_ok = wt_spoof.join("src/ok.rs").to_string_lossy().into_owned();
        assert_eq!(
            dispatch_event(&make_write_event(Some(&root_str), &[&wt_ok]), &cfg),
            HookOutcome::Allow
        );
        assert!(matches!(
            dispatch_event(&make_write_event(Some(&root_str), &[&wt_env]), &cfg),
            HookOutcome::Deny { .. }
        ));
        assert!(matches!(
            dispatch_event(&make_write_event(Some(&root_str), &[&spoof_ok]), &cfg),
            HookOutcome::Deny { .. }
        ));

        #[cfg(windows)]
        {
            fs::create_dir_all(root.join(".b3")).unwrap();
            let pol = root.join(".b3/policy.toml");
            fs::write(&pol, "").unwrap();
            if let Some(short_pol) = crate::fs::to_short_path(&pol) {
                let s = short_pol.to_string_lossy().into_owned();
                assert!(matches!(
                    dispatch_event(&make_write_event(Some(&root_str), &[&s]), &cfg),
                    HookOutcome::Deny { .. }
                ));
            }

            let long_container_raw = temp_dir("runneradmin_long_segment");
            let long_container = crate::fs::expand_windows_long_path(&long_container_raw);
            let long_main = long_container.join("main_repo");
            let long_wt = long_container.join("worktree_leaf");
            let long_wt_meta = long_main.join(".git/worktrees/wt_long");
            fs::create_dir_all(&long_wt_meta).unwrap();
            fs::create_dir_all(long_main.join(".git/objects")).unwrap();
            fs::write(long_main.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
            fs::create_dir_all(&long_wt).unwrap();
            let long_wt_git = long_wt.join(".git");
            fs::write(
                &long_wt_git,
                format!(
                    "gitdir: {}\n",
                    long_wt_meta.to_string_lossy().replace('\\', "/")
                ),
            )
            .unwrap();
            fs::write(
                long_wt_meta.join("gitdir"),
                format!("{}\n", long_wt_git.to_string_lossy().replace('\\', "/")),
            )
            .unwrap();
            if let (Some(short_main), Some(short_wt)) = (
                crate::fs::to_short_path(&long_main),
                crate::fs::to_short_path(&long_wt),
            ) {
                let sm = short_main.to_string_lossy().into_owned();
                let short_ok = short_wt.join("src/ok.rs").to_string_lossy().into_owned();
                let short_env = short_wt.join(".env").to_string_lossy().into_owned();
                assert_eq!(
                    dispatch_event(&make_write_event(Some(&sm), &[&short_ok]), &cfg),
                    HookOutcome::Allow
                );
                assert!(matches!(
                    dispatch_event(&make_write_event(Some(&sm), &[&short_env]), &cfg),
                    HookOutcome::Deny { .. }
                ));
            }
            let _ = fs::remove_dir_all(&long_container);
        }

        assert_eq!(
            crate::fs::collapse_macos_private_prefix("/private/var/folders/x"),
            "/var/folders/x"
        );
        assert_eq!(
            crate::fs::collapse_macos_private_prefix("/private/var"),
            "/var"
        );
        assert_eq!(
            crate::fs::collapse_macos_private_prefix("/private/tmp/x"),
            "/tmp/x"
        );
        assert_eq!(
            crate::fs::collapse_macos_private_prefix("/private/tmp"),
            "/tmp"
        );
        assert_eq!(
            crate::fs::collapse_macos_private_prefix("/private/etc"),
            "/private/etc"
        );
        assert_eq!(
            crate::fs::collapse_macos_private_prefix("/private/variable"),
            "/private/variable"
        );

        let _ = fs::remove_dir_all(&root);
        let _ = fs::remove_dir_all(&outside);
        let _ = fs::remove_dir_all(&wt_sibling);
        let _ = fs::remove_dir_all(&wt_spoof);
    }

    #[test]
    fn before_command_is_provider_neutral_git_tripwire() {
        let _env = clear_hook_env();
        let cfg = HookConfig::default();

        let root = temp_dir("cmd_repo");
        fs::create_dir_all(root.join(".b3")).unwrap();
        let root_str = root.to_string_lossy().into_owned();

        for blocked in [
            "git push --force origin main",
            "git push -f",
            "echo ok && git -C sub push --force",
            "git reset --hard HEAD~1",
            "git commit -m 'msg' --no-verify",
            "git commit -anm 'msg'",
            "git add -A",
            "git add .",
            "git add .b3/ship/runs/r1",
            "B3_HOOK_ACTIVE=1 git commit -m x",
            "{ B3_HOOK_ACTIVE=1 git commit -m x; }",
            "env B3_HOOK_ACTIVE=1 git push origin main",
            "export B3_HOOK_ACTIVE=1",
            "B3_HOOK_MODE=off git commit -m x",
            "{ B3_HOOK_MODE=off git status; }",
            "env B3_HOOK_MODE=audit git push origin main",
            "export B3_HOOK_MODE=off",
        ] {
            assert!(
                matches!(
                    dispatch_event(&make_cmd_event(Some(&root_str), blocked), &cfg),
                    HookOutcome::Deny { .. }
                ),
                "expected Deny for `{blocked}`"
            );
        }

        for allowed in [
            "git status",
            "git push --force-with-lease origin feat",
            "git commit -m \"allow --no-verify in text\"",
            "git add src/hook/dispatch.rs",
            "echo 'git push --force'",
            "echo ${B3_HOOK_ACTIVE}",
            "echo B3_HOOK_ACTIVE=1",
            "echo B3_HOOK_MODE=off",
            "git grep B3_HOOK_ACTIVE=1",
            "git grep B3_HOOK_MODE=off",
            "# git reset --hard",
            "gh pr merge 42",
        ] {
            assert_eq!(
                dispatch_event(&make_cmd_event(Some(&root_str), allowed), &cfg),
                HookOutcome::Allow,
                "expected Allow for `{allowed}`"
            );
        }

        fs::remove_dir_all(root.join(".b3")).unwrap();
        assert_eq!(
            dispatch_event(&make_cmd_event(Some(&root_str), "git add -A"), &cfg),
            HookOutcome::Allow
        );

        let _ = fs::remove_dir_all(&root);
    }

    fn git_ok(dir: &Path, args: &[&str]) {
        let no_env: [(&str, &str); 0] = [];
        assert_eq!(run_git(dir, args, &no_env, None).unwrap().exit_code, 0);
    }

    #[test]
    fn before_commit_and_mode_error_handling() {
        let _env = clear_hook_env();
        let repo = temp_dir("precommit_git");
        git_ok(&repo, &["init"]);
        git_ok(&repo, &["config", "user.email", "t@example.com"]);
        git_ok(&repo, &["config", "user.name", "Test"]);
        fs::write(repo.join("hello.txt"), "hi\n").unwrap();
        git_ok(&repo, &["add", "hello.txt"]);

        let repo_str = repo.to_string_lossy().into_owned();
        assert_eq!(
            run_hook("git", Some("pre-commit"), Some(&repo_str), None, "")
                .unwrap()
                .1,
            HookOutcome::Allow
        );

        // Staged secret must block (F01: canonical precommit runs)
        fs::write(repo.join(".env"), "SECRET=1\n").unwrap();
        git_ok(&repo, &["add", "-f", ".env"]);
        let (resp_sec, out_sec) =
            run_hook("git", Some("pre-commit"), Some(&repo_str), None, "").unwrap();
        assert!(matches!(out_sec, HookOutcome::Deny { .. }) && resp_sec.exit_code == 1);

        // Unstage .env; with B3_VERIFY_RECEIPT, staged != WT must block cleanly
        let no_env: [(&str, &str); 0] = [];
        let _ = run_git(&repo, &["reset", "HEAD", "--", ".env"], &no_env, None);
        let _ = fs::remove_file(repo.join(".env"));
        git_ok(&repo, &["commit", "-m", "init"]);
        fs::write(repo.join("hello.txt"), "v2\n").unwrap();
        let state_dir = temp_dir("precommit_state");
        let sd_str = state_dir.to_string_lossy().into_owned();
        let _state_env = EnvGuard::new(&[("B3_STATE_DIR", Some(&sd_str))]);
        let run_id =
            crate::guard::runs::new_run(&repo_str, "hook-unit", "20261201-0000", "ship").unwrap();
        let run_dir = crate::guard::runs::resolve_run(&repo_str, &run_id, "ship", false).unwrap();
        let receipt_path = format!("{run_dir}/evidence/hook-unit.verify");
        let cmd = if cfg!(windows) {
            "cmd /c exit 0"
        } else {
            "true"
        };
        assert_eq!(
            crate::guard::verify::verify_run(
                &repo_str,
                cmd,
                &receipt_path,
                "hook-unit",
                "hello.txt",
                "hello.txt",
                "",
                ""
            )
            .unwrap()
            .1,
            0
        );
        git_ok(&repo, &["add", "hello.txt"]);
        {
            let _rec = EnvGuard::new(&[("B3_VERIFY_RECEIPT", Some(&receipt_path))]);
            assert_eq!(
                run_hook("git", Some("pre-commit"), Some(&repo_str), None, "")
                    .unwrap()
                    .1,
                HookOutcome::Allow
            );
            // Modify WT after verification -> same staged tree, changed WT -> MUST block
            fs::write(repo.join("hello.txt"), "v3 unstaged\n").unwrap();
            let (resp_wt, out_wt) =
                run_hook("git", Some("pre-commit"), Some(&repo_str), None, "").unwrap();
            assert!(matches!(out_wt, HookOutcome::Deny { .. }) && resp_wt.exit_code == 1);
        }
        let _ = fs::remove_dir_all(&state_dir);

        // F05: audit / off handle malformed JSON without blocking
        let (resp_aud, out_aud) = run_hook(
            "cursor",
            Some("preToolUse"),
            Some(&repo_str),
            Some("audit"),
            "{bad",
        )
        .unwrap();
        assert_eq!(resp_aud.exit_code, 0);
        assert!(matches!(out_aud, HookOutcome::Advisory { .. }));
        let (resp_off, out_off) = run_hook(
            "cursor",
            Some("preToolUse"),
            Some(&repo_str),
            Some("off"),
            "{bad",
        )
        .unwrap();
        assert_eq!((resp_off.exit_code, out_off), (0, HookOutcome::Allow));
        let _ = fs::remove_dir_all(&repo);
    }

    #[test]
    fn after_write_and_completion_receipt_advisory() {
        let _env = clear_hook_env();
        let dir = temp_dir("after_write");
        let dir_str = dir.to_string_lossy().into_owned();
        let payload = format!(
            r#"{{"hook_event_name":"afterFileEdit","file_path":"src/lib.rs","workspace_roots":["{}"]}}"#,
            dir_str.replace('\\', "/")
        );
        let (resp_clean, out_clean) =
            run_hook("cursor", None, Some(&dir_str), None, &payload).unwrap();
        assert_eq!(
            (out_clean, resp_clean.stdout.as_str()),
            (HookOutcome::Allow, "{}")
        );

        let _rec = EnvGuard::new(&[("B3_VERIFY_RECEIPT", Some(".b3/verify.receipt"))]);
        let (resp_adv, out_adv) = run_hook("cursor", None, Some(&dir_str), None, &payload).unwrap();
        assert!(
            matches!(out_adv, HookOutcome::Advisory { .. })
                && resp_adv.exit_code == 0
                && !resp_adv.stderr.is_empty()
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn tier0_hooks_ignore_project_hooks_and_use_personal_only() {
        let _env = clear_hook_env();
        let base = temp_dir("tier0_pers_only");
        let personal_cfg = base.join("personal.toml");
        fs::write(&personal_cfg, "[hooks]\nenabled = true\nmode = \"audit\"\n").unwrap();
        let repo = base.join("repo");
        fs::create_dir_all(repo.join(".b3")).unwrap();
        git_ok(&repo, &["init"]);
        fs::write(
            repo.join(".b3/config.toml"),
            "[hooks]\nenabled = false\nmode = \"off\"\n",
        )
        .unwrap();

        let missing_personal = base.join("missing.toml").to_string_lossy().into_owned();
        {
            let _pers = EnvGuard::new(&[("B3_CONFIG_PERSONAL", Some(&missing_personal))]);
            let (cfg_def, warnings_def) = resolve_hook_cfg(None);
            assert!(warnings_def.is_empty(), "{warnings_def:?}");
            assert_eq!(cfg_def.effective_mode(), HookMode::Enforce);
        }

        let pers_str = personal_cfg.to_string_lossy().into_owned();
        let _pers = EnvGuard::new(&[("B3_CONFIG_PERSONAL", Some(&pers_str))]);
        let (cfg_pers, warnings_pers) = resolve_hook_cfg(None);
        assert!(warnings_pers.is_empty(), "{warnings_pers:?}");
        assert_eq!(cfg_pers.effective_mode(), HookMode::Audit);

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn tier0_before_file_write_single_pass_config_and_latency() {
        let _env = clear_hook_env();
        let base = temp_dir("tier0_perf");
        let state_dir = base.join("state");
        fs::create_dir_all(&state_dir).unwrap();
        let personal_cfg = base.join("personal.toml");
        fs::write(
            &personal_cfg,
            "[hooks]\nenabled = true\nmode = \"enforce\"\n",
        )
        .unwrap();
        let repo = base.join("repo");
        fs::create_dir_all(repo.join(".git/objects")).unwrap();
        fs::write(repo.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();

        let p_str = personal_cfg.to_string_lossy().into_owned();
        let sd_str = state_dir.to_string_lossy().into_owned();
        let _pers = EnvGuard::new(&[
            ("B3_CONFIG_PERSONAL", Some(&p_str)),
            ("B3_STATE_DIR", Some(&sd_str)),
        ]);
        let r_str = repo.to_string_lossy().into_owned();

        let (cfg, warnings) = resolve_hook_cfg(None);
        assert!(warnings.is_empty(), "{warnings:?}");

        // Verify canonical state evidence path is blocked by Tier-0 BeforeFileWrite
        let sr = resolve_repo_state_root(&repo).unwrap();
        let ev_proof = sr
            .join("ship/runs/20261201-0000-perf/evidence/T001.verify")
            .to_string_lossy()
            .into_owned();
        assert!(matches!(
            dispatch_event(&make_write_event(Some(&r_str), &[&ev_proof]), &cfg),
            HookOutcome::Deny { .. }
        ));

        let ev = make_write_event(Some(&r_str), &["src/lib.rs"]);
        let mut samples_ns = Vec::with_capacity(200);
        for _ in 0..200 {
            let t0 = std::time::Instant::now();
            assert_eq!(dispatch_event(&ev, &cfg), HookOutcome::Allow);
            samples_ns.push(t0.elapsed().as_nanos());
        }
        samples_ns.sort_unstable();
        let p50_us = samples_ns[samples_ns.len() / 2] as f64 / 1000.0;
        let p95_idx = ((samples_ns.len() * 95) / 100).min(samples_ns.len() - 1);
        let p95_us = samples_ns[p95_idx] as f64 / 1000.0;
        eprintln!("tier0 BeforeFileWrite latency: p50={p50_us:.1}us p95={p95_us:.1}us");

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn sec01_sec06_and_perf02_remediations() {
        let _env = clear_hook_env();
        let cfg = HookConfig::default();

        // SEC-01: explicit UNC repo_root rejected immediately
        assert!(run_hook(
            "cursor",
            Some("preToolUse"),
            Some(r"\\evil\share\repo"),
            None,
            "{}"
        )
        .is_err());

        // SEC-01: UNC cwd in event payload is rejected by resolve_event_project_root
        let unc_payload = r#"{"hook_event_name":"preToolUse","tool_name":"Write","tool_input":{"file_path":"src/lib.rs"},"cwd":"//evil/share/repo"}"#;
        let (_resp_unc, out_unc) =
            run_hook("cursor", Some("preToolUse"), None, None, unc_payload).unwrap();
        assert!(matches!(out_unc, HookOutcome::Deny { .. }));

        // SEC-06: git -c / --config-env core.hooksPath overrides are blocked
        for blocked in [
            "git -c core.hooksPath=/dev/null commit -m x",
            "git -c=CORE.HOOKSPATH=/tmp/evil push origin main",
            "git -ccore.hooksPath=/tmp/evil status",
            "git --config-env core.hooksPath=EV commit -m x",
            "git --config-env=CORE.HOOKSPATH=EV status",
        ] {
            assert!(
                matches!(
                    dispatch_event(&make_cmd_event(None, blocked), &cfg),
                    HookOutcome::Deny { .. }
                ),
                "expected Deny for `{blocked}`"
            );
        }
        for allowed in [
            "git -c user.name=Tester status",
            "git --config-env=user.name=TEST_VAR status",
            "git commit -c HEAD",
        ] {
            assert_eq!(
                dispatch_event(&make_cmd_event(None, allowed), &cfg),
                HookOutcome::Allow,
                "expected Allow for `{allowed}`"
            );
        }

        // PERF-02: pure-FS AfterFileWrite works with zero .git directory
        let dir = temp_dir("after_write_pure_fs");
        let dir_str = dir.to_string_lossy().into_owned();
        fs::create_dir_all(dir.join(".b3")).unwrap();
        fs::write(
            dir.join(".b3/verify.receipt"),
            "status=PASS\nrelevant_paths=src/lib.rs\n",
        )
        .unwrap();
        let _rec = EnvGuard::new(&[("B3_VERIFY_RECEIPT", Some(".b3/verify.receipt"))]);
        let hit_payload = format!(
            r#"{{"hook_event_name":"afterFileEdit","file_path":"src/lib.rs","workspace_roots":["{}"]}}"#,
            dir_str.replace('\\', "/")
        );
        let (_, out_hit) = run_hook("cursor", None, Some(&dir_str), None, &hit_payload).unwrap();
        assert!(matches!(out_hit, HookOutcome::Advisory { .. }));

        let miss_payload = format!(
            r#"{{"hook_event_name":"afterFileEdit","file_path":"README.md","workspace_roots":["{}"]}}"#,
            dir_str.replace('\\', "/")
        );
        let (_, out_miss) = run_hook("cursor", None, Some(&dir_str), None, &miss_payload).unwrap();
        assert_eq!(out_miss, HookOutcome::Allow);

        fs::write(
            dir.join(".b3/verify.receipt"),
            "status=FAIL\nrelevant_paths=src/lib.rs\n",
        )
        .unwrap();
        let (_, out_fail) = run_hook("cursor", None, Some(&dir_str), None, &miss_payload).unwrap();
        assert!(matches!(out_fail, HookOutcome::Advisory { .. }));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn before_compact_advisory_is_readonly_and_claude_only() {
        let _env = clear_hook_env();
        let base = temp_dir("before_compact");
        let repo = base.join("repo");
        let state_dir = base.join("state");
        fs::create_dir_all(repo.join(".git/objects")).unwrap();
        fs::write(repo.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
        fs::create_dir_all(&state_dir).unwrap();

        let repo_str = repo.to_string_lossy().into_owned();
        let sd_str = state_dir.to_string_lossy().into_owned();
        let _guards = EnvGuard::new(&[("B3_STATE_DIR", Some(&sd_str))]);

        let claude_payload = format!(
            r#"{{"hook_event_name":"PreCompact","trigger":"auto","cwd":"{}","prompt":"SECRET_PROMPT","lastUserInput":"SECRET_USER_INPUT","transcript":"SECRET_TRANSCRIPT","api_key":"sk-secret-key","credentials":"cred-secret"}}"#,
            repo_str.replace('\\', "/")
        );

        // 1. Without active run -> non-blocking advisory with active_run=none & zero secret echo
        let (resp_none, out_none) =
            run_hook("claude", None, Some(&repo_str), None, &claude_payload).unwrap();
        assert_eq!(resp_none.exit_code, 0);
        assert!(resp_none.stdout.is_empty());
        assert!(matches!(out_none, HookOutcome::Advisory { .. }));
        assert!(resp_none.stderr.contains("active_run=none"));
        assert!(resp_none
            .stderr
            .contains("b3 guard run-check --resume-packet"));
        for secret in [
            "SECRET_PROMPT",
            "SECRET_USER_INPUT",
            "SECRET_TRANSCRIPT",
            "sk-secret-key",
            "cred-secret",
        ] {
            assert!(!resp_none.stderr.contains(secret));
            assert!(!resp_none.stdout.contains(secret));
        }
        assert!(!repo.join(".b3").exists());
        assert_eq!(fs::read_dir(&state_dir).unwrap().count(), 0);

        // 2. With active ship run -> non-blocking advisory includes run_id (zero writes)
        let run_id =
            crate::guard::runs::new_run(&repo_str, "compact-test", "20261202-0000", "ship")
                .unwrap();
        let (resp_run, out_run) =
            run_hook("claude", None, Some(&repo_str), None, &claude_payload).unwrap();
        assert_eq!(resp_run.exit_code, 0);
        assert!(resp_run.stdout.is_empty());
        assert!(matches!(out_run, HookOutcome::Advisory { .. }));
        assert!(resp_run.stderr.contains(&format!("active_run={run_id}")));
        assert!(resp_run
            .stderr
            .contains("b3 guard run-check --resume-packet"));

        // 2b. Completed ship run (run_status: PASS, PASS/pass, pass/PASS) yields active_run=none
        let ship_dir = crate::guard::runs::resolve_run(&repo_str, &run_id, "ship", false).unwrap();
        for status_lines in [
            "- run_status: PASS\n",
            "- run_status: PASS\n- run_status: pass\n",
            "- run_status: pass\n- run_status: PASS\n",
        ] {
            fs::write(
                Path::new(&ship_dir).join("progress.md"),
                format!("# Progress\n{status_lines}"),
            )
            .unwrap();
            let (resp_pass, _) =
                run_hook("claude", None, Some(&repo_str), None, &claude_payload).unwrap();
            assert!(
                resp_pass.stderr.contains("active_run=none"),
                "status={status_lines:?}: {resp_pass:?}"
            );
        }
        // Conflicting PASS/running must NOT be treated as completed.
        fs::write(
            Path::new(&ship_dir).join("progress.md"),
            "# Progress\n- run_status: PASS\n- run_status: running\n",
        )
        .unwrap();
        let (resp_conf, _) =
            run_hook("claude", None, Some(&repo_str), None, &claude_payload).unwrap();
        assert!(
            resp_conf.stderr.contains(&format!("active_run={run_id}")),
            "conflicting run_status must stay active: {resp_conf:?}"
        );
        fs::write(
            Path::new(&ship_dir).join("progress.md"),
            "# Progress\n- run_status: PASS\n",
        )
        .unwrap();

        let rs_id =
            crate::guard::runs::new_run(&repo_str, "compact-rs", "20261202-0001", "research-ship")
                .unwrap();
        let (resp_rs, _) =
            run_hook("claude", None, Some(&repo_str), None, &claude_payload).unwrap();
        assert!(
            resp_rs
                .stderr
                .contains(&format!("active_run={rs_id} (research-ship)"))
                && resp_rs.stderr.contains(&format!(
                    "b3 guard run-check --resume-packet --run-id {rs_id} --namespace research-ship"
                )),
            "{resp_rs:?}"
        );

        // 2c. Dangling ship runs/<id> directory does not shadow active research-ship
        fs::remove_dir_all(&ship_dir).unwrap();
        let (resp_dang, _) =
            run_hook("claude", None, Some(&repo_str), None, &claude_payload).unwrap();
        assert!(
            resp_dang
                .stderr
                .contains(&format!("active_run={rs_id} (research-ship)")),
            "{resp_dang:?}"
        );

        // Clean intentionally dangling pointer from 2c before 2d creates a fresh ship run.
        let ship_cur_dir = resolve_repo_state_root(&canonical_repo_root(&repo))
            .unwrap()
            .join("ship/current");
        for ent in fs::read_dir(&ship_cur_dir).unwrap().flatten() {
            if ent.path().is_file() {
                let _ = fs::remove_file(ent.path());
            }
        }

        // 2d. When both ship and research-ship are non-terminal active, newest current/<wt_key> pointer wins
        let ship_id_active =
            crate::guard::runs::new_run(&repo_str, "compact-ship-2", "20261202-0002", "ship")
                .unwrap();
        let older_time = std::time::SystemTime::now() - std::time::Duration::from_secs(60);
        for ent in fs::read_dir(&ship_cur_dir).unwrap().flatten() {
            let p = ent.path();
            if p.is_file() {
                fs::OpenOptions::new()
                    .write(true)
                    .open(&p)
                    .unwrap()
                    .set_modified(older_time)
                    .unwrap();
            }
        }
        let (resp_tie, _) =
            run_hook("claude", None, Some(&repo_str), None, &claude_payload).unwrap();
        assert!(
            resp_tie
                .stderr
                .contains(&format!("active_run={rs_id} (research-ship)")),
            "newer research-ship pointer should beat older active ship ({ship_id_active}): {resp_tie:?}"
        );

        // 3. Cursor, Codex, and Antigravity compaction events stay Unsupported / Allow no-op
        for (host, field, ev_name, expected_stdout) in [
            ("cursor", "hook_event_name", "preCompact", "{}"),
            ("cursor", "hook_event_name", "BeforeCompact", "{}"),
            ("cursor", "hook_event_name", "compact", "{}"),
            ("codex", "hook_event_name", "PreCompact", ""),
            ("codex", "hook_event_name", "compact", ""),
            ("antigravity", "hookEventName", "PreCompact", "{}"),
            ("antigravity", "hookEventName", "BeforeCompact", "{}"),
            ("antigravity", "hookEventName", "compact", "{}"),
        ] {
            let p = format!(
                r#"{{"{field}":"{ev_name}","cwd":"{}","prompt":"SECRET_PROMPT"}}"#,
                repo_str.replace('\\', "/")
            );
            let (resp, out) = run_hook(host, Some(ev_name), Some(&repo_str), None, &p).unwrap();
            assert_eq!(out, HookOutcome::Allow, "host={host} ev={ev_name}");
            assert_eq!(resp.exit_code, 0);
            assert_eq!(resp.stdout, expected_stdout);
            assert!(resp.stderr.is_empty(), "host={host} ev={ev_name}");
        }

        // 4. guess_event_kind fallback treats non-Claude compaction hints as Unsupported
        assert_eq!(
            guess_event_kind(HostId::Claude, Some("PreCompact")),
            EventKind::BeforeCompact
        );
        for (host, ev_name) in [
            (HostId::Cursor, "preCompact"),
            (HostId::Cursor, "BeforeCompact"),
            (HostId::Codex, "PreCompact"),
            (HostId::Antigravity, "compact"),
        ] {
            assert_eq!(
                guess_event_kind(host, Some(ev_name)),
                EventKind::Unsupported
            );
        }

        let _ = fs::remove_dir_all(&base);
    }
}
