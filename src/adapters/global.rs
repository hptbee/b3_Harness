use std::path::PathBuf;

use crate::adapters::{antigravity, common, cursor};
use crate::error::{fail, B3Error};

fn trim_child_path_arg(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let b = trimmed.as_bytes();
    if b.len() >= 3
        && b[0].is_ascii_alphabetic()
        && b[1] == b':'
        && trimmed[2..].bytes().all(|c| c == b'/' || c == b'\\')
    {
        return format!("{}:/", b[0] as char);
    }
    if trimmed.bytes().all(|c| c == b'/' || c == b'\\') {
        return trimmed[..1].to_string();
    }
    trimmed.trim_end_matches(['\\', '/']).to_string()
}

fn run_host_step<F>(
    host: &'static str,
    action: &str,
    run_fn: F,
    out: &mut Vec<String>,
    results: &mut Vec<(&'static str, i32)>,
    overall_exit: &mut i32,
) where
    F: FnOnce() -> Result<(String, i32), B3Error>,
{
    out.push(format!("=== [{host}] action={action} ==="));
    let (text, code) = match run_fn() {
        Ok((t, c)) => (t, c),
        Err(e) => (e.message, if e.code == 0 { 1 } else { e.code }),
    };
    if !text.is_empty() {
        out.push(text);
    }
    if code != 0 {
        *overall_exit = 1;
    }
    results.push((host, code));
}

/// Executes `b3 install global`.
#[allow(clippy::too_many_arguments)]
pub fn run(
    action_raw: &str,
    host_name_raw: &str,
    b3_home_raw: &str,
    cursor_home_raw: &str,
    plugin_root_raw: &str,
    user_home_raw: &str,
    dry_run: bool,
    force: bool,
) -> Result<(String, i32), B3Error> {
    let action = if action_raw.trim().is_empty() {
        "install"
    } else {
        action_raw.trim()
    };
    if !matches!(action, "install" | "update" | "verify" | "uninstall") {
        return Err(fail(format!("error: invalid action '{action}'"), 1));
    }
    let host_name = if host_name_raw.trim().is_empty() {
        "all"
    } else {
        host_name_raw.trim()
    };
    if !matches!(host_name, "cursor" | "antigravity" | "all") {
        let hint = if matches!(host_name, "codex" | "claude") {
            format!(
                "for {host_name}, use 'b3 install product --host {host_name}' or 'b3 sync --host {host_name}'"
            )
        } else {
            "for codex/claude, use 'b3 install product' or 'b3 sync'".to_string()
        };
        return Err(fail(
            format!("error: invalid --host '{host_name}' (expected cursor, antigravity, or all; {hint})"),
            1,
        ));
    }

    let b3_home_arg = trim_child_path_arg(b3_home_raw);
    let cursor_home_arg = trim_child_path_arg(cursor_home_raw);
    let plugin_root_arg = trim_child_path_arg(plugin_root_raw);
    let user_home_arg = trim_child_path_arg(user_home_raw);

    let b3_home = if action == "uninstall" {
        None
    } else {
        Some(common::resolve_b3_home_auto(&b3_home_arg)?)
    };
    if let Some(ref b3_home_path) = b3_home {
        common::warn_b3_home_version_mismatch(b3_home_path);
        let uh_override = if user_home_arg.is_empty() {
            None
        } else {
            Some(PathBuf::from(common::normalize_path_str(&user_home_arg)?))
        };
        let uh_opt = if action == "verify" || dry_run {
            Some(crate::fs::resolve_user_home_dir(uh_override.as_deref()))
        } else {
            crate::fs::resolve_user_home_checked(uh_override.as_deref()).ok()
        };
        if let Some(ref uh_resolved) = uh_opt {
            let personal_cfg = crate::config::resolve_personal_config(Some(uh_resolved));
            common::emit_personal_config_warnings(&personal_cfg.warnings);
        }
    }
    let b3_home_str = b3_home
        .as_ref()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();

    let mut out = Vec::new();
    let mut results: Vec<(&'static str, i32)> = Vec::new();
    let mut overall_exit = 0i32;

    if matches!(host_name, "cursor" | "all") {
        run_host_step(
            "cursor",
            action,
            || {
                cursor::run_with_shared_warnings(
                    action,
                    &cursor_home_arg,
                    &b3_home_str,
                    &user_home_arg,
                    dry_run,
                    force,
                    false,
                )
            },
            &mut out,
            &mut results,
            &mut overall_exit,
        );
    }

    if matches!(host_name, "antigravity" | "all") {
        run_host_step(
            "antigravity",
            action,
            || {
                antigravity::run_with_shared_warnings(
                    action,
                    &plugin_root_arg,
                    &b3_home_str,
                    &user_home_arg,
                    dry_run,
                    force,
                    false,
                )
            },
            &mut out,
            &mut results,
            &mut overall_exit,
        );
    }

    for (h, code) in &results {
        let st = if *code == 0 { "OK" } else { "FAIL" };
        out.push(format!("host={h} status={st} exit={code}"));
    }

    if overall_exit != 0 {
        out.push(format!("GLOBAL_FAIL: host={host_name} action={action}"));
        return Ok((out.join("\n"), 1));
    }

    if matches!(action, "install" | "update") {
        if let Some(ref b3_home_path) = b3_home {
            let uh_opt = if user_home_arg.is_empty() {
                None
            } else {
                Some(PathBuf::from(common::normalize_path_str(&user_home_arg)?))
            };
            if let Ok(status) = common::initialize_personal_config_file(
                b3_home_path,
                uh_opt.as_deref(),
                dry_run,
                true,
            ) {
                if let Some(msg) =
                    common::format_personal_config_status(b3_home_path, &status, false)
                {
                    out.push(msg);
                }
            }
        }
    }

    out.push(format!("GLOBAL_OK: host={host_name} action={action}"));
    Ok((out.join("\n"), 0))
}

#[cfg(test)]
mod tests {
    use super::run;
    use crate::fs::next_tmp_suffix;
    use std::fs;

    #[test]
    fn global_uninstall_succeeds_when_b3_home_missing() {
        let tmp = std::env::temp_dir().join(format!("b3-glob-uninst-{}", next_tmp_suffix()));
        let user_home = tmp.join("uh");
        let cursor_home = user_home.join(".cursor");
        let plugin_root = user_home.join(".gemini/config/plugins/b3-harness");
        let missing_b3 = tmp.join("deleted-b3-home");
        fs::create_dir_all(&user_home).unwrap();

        let (out, code) = run(
            "uninstall",
            "all",
            &missing_b3.to_string_lossy(),
            &cursor_home.to_string_lossy(),
            &plugin_root.to_string_lossy(),
            &user_home.to_string_lossy(),
            false,
            false,
        )
        .expect("uninstall must not fail on missing b3_home");
        assert_eq!(code, 0, "out={out}");
        assert!(out.contains("GLOBAL_OK: host=all action=uninstall"));

        let _ = fs::remove_dir_all(&tmp);
    }
}
