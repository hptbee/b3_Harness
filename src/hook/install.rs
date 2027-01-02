use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use crate::config::resolve_hooks_config_from_paths;
use crate::error::{fail, B3Error};
use crate::fs::{
    assert_regular_dir_or_missing, assert_regular_file_or_missing, has_control_chars,
    has_reparse_in_path_steps, is_reparse_or_symlink, is_unc_or_network_path, norm_cmp_path,
    normalize_abs_path_str, resolve_unresolved_path, resolve_unresolved_path_exact,
    resolve_user_home_checked, write_atomic_bytes, write_atomic_lf,
};
use crate::git::run_git;
use crate::json::{parse_json_strict, JsonValue};

const GIT_HOOK_MARKER: &str = "# b3-native-guard-hook";
const GIT_HOOK_NAMES: &[&str] = &["pre-commit", "pre-push", "pre-merge-commit"];
const HOST_RUNTIME_TOKEN_TELEMETRY: &str = "UNKNOWN(host_owned)";
const HOST_CAPABILITIES: &[(&str, &str)] = &[
    ("cursor", "unsupported"),
    ("claude", "PreCompact(advisory_checkpoint)"),
    ("codex", "unsupported"),
    ("antigravity", "unsupported"),
    ("git", "unsupported"),
];
const ALL_JSON_HOSTS: &[JsonHost] = &[
    JsonHost::Cursor,
    JsonHost::Claude,
    JsonHost::Codex,
    JsonHost::Antigravity,
];

fn err(msg: impl Into<String>) -> B3Error {
    fail(msg, 1)
}

/// Target host for `b3 hook install` / `uninstall` / `verify`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HookHostTarget {
    Cursor,
    Claude,
    Codex,
    Antigravity,
    Git,
    All,
}

impl HookHostTarget {
    /// Parses a host target (`cursor`, `claude`, `codex`, `antigravity`, `git`, `all`).
    pub(crate) fn parse(raw: &str) -> Result<Self, B3Error> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "cursor" => Ok(Self::Cursor),
            "claude" | "claude-code" | "claude_code" => Ok(Self::Claude),
            "codex" => Ok(Self::Codex),
            "antigravity" | "agy" => Ok(Self::Antigravity),
            "git" => Ok(Self::Git),
            "all" => Ok(Self::All),
            _ => Err(err(format!(
                "HOOK_INSTALL_FAIL: unsupported host target '{raw}'; expected cursor, claude, codex, antigravity, git, or all"
            ))),
        }
    }
}

/// Installation scope for hooks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HookScope {
    Project,
    Global,
}

impl HookScope {
    /// Parses a hook scope (`project` or `global`).
    pub(crate) fn parse(raw: &str) -> Result<Self, B3Error> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "project" | "local" => Ok(Self::Project),
            "global" | "user" => Ok(Self::Global),
            _ => Err(err(format!(
                "HOOK_INSTALL_FAIL: invalid scope '{raw}'; expected project or global"
            ))),
        }
    }

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Project => "project",
            Self::Global => "global",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HookEntryShape {
    CursorFlat,
    TypedFlat,
    Grouped,
}

#[derive(Debug, Clone, Copy)]
struct EventSpec {
    name: &'static str,
    matcher: Option<&'static str>,
    shape: HookEntryShape,
}

const fn ev(name: &'static str, matcher: Option<&'static str>, shape: HookEntryShape) -> EventSpec {
    EventSpec {
        name,
        matcher,
        shape,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum JsonHost {
    Cursor,
    Claude,
    Codex,
    Antigravity,
}

fn json_hosts_for_target(target: HookHostTarget) -> &'static [JsonHost] {
    match target {
        HookHostTarget::Cursor => &[JsonHost::Cursor],
        HookHostTarget::Claude => &[JsonHost::Claude],
        HookHostTarget::Codex => &[JsonHost::Codex],
        HookHostTarget::Antigravity => &[JsonHost::Antigravity],
        HookHostTarget::Git => &[],
        HookHostTarget::All => ALL_JSON_HOSTS,
    }
}

fn includes_git(target: HookHostTarget) -> bool {
    matches!(target, HookHostTarget::Git | HookHostTarget::All)
}

impl JsonHost {
    fn as_str(self) -> &'static str {
        match self {
            Self::Cursor => "cursor",
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Antigravity => "antigravity",
        }
    }

    fn container_key(self) -> &'static str {
        if self == Self::Antigravity {
            "b3-native-guard"
        } else {
            "hooks"
        }
    }

    fn config_path(
        self,
        scope: HookScope,
        repo_root: Option<&Path>,
        user_home: &Path,
    ) -> Result<PathBuf, B3Error> {
        let base = scope_base_dir(scope, repo_root, user_home)?;
        Ok(match (self, scope) {
            (Self::Cursor, _) => base.join(".cursor/hooks.json"),
            (Self::Claude, _) => base.join(".claude/settings.json"),
            (Self::Codex, _) => base.join(".codex/hooks.json"),
            (Self::Antigravity, HookScope::Project) => base.join(".agents/hooks.json"),
            (Self::Antigravity, HookScope::Global) => base.join(".gemini/config/hooks.json"),
        })
    }

    fn event_specs(self) -> &'static [EventSpec] {
        const CURSOR: &[EventSpec] = &[
            ev("preToolUse", None, HookEntryShape::CursorFlat),
            ev("beforeShellExecution", None, HookEntryShape::CursorFlat),
            ev("afterFileEdit", None, HookEntryShape::CursorFlat),
            ev("subagentStop", None, HookEntryShape::CursorFlat),
            ev("stop", None, HookEntryShape::CursorFlat),
        ];
        const CLAUDE: &[EventSpec] = &[
            ev(
                "PreToolUse",
                Some("Edit|Write|MultiEdit|NotebookEdit|Bash"),
                HookEntryShape::Grouped,
            ),
            ev(
                "PostToolUse",
                Some("Edit|Write|MultiEdit|NotebookEdit"),
                HookEntryShape::Grouped,
            ),
            ev("SubagentStop", None, HookEntryShape::Grouped),
            ev("Stop", None, HookEntryShape::Grouped),
            ev("PreCompact", None, HookEntryShape::Grouped),
        ];
        const CODEX: &[EventSpec] = &[
            ev(
                "PreToolUse",
                Some("apply_patch|Write|Edit|Bash|shell"),
                HookEntryShape::Grouped,
            ),
            ev(
                "PostToolUse",
                Some("apply_patch|Write|Edit"),
                HookEntryShape::Grouped,
            ),
            ev("Stop", None, HookEntryShape::Grouped),
        ];
        const AGY: &[EventSpec] = &[
            ev("PreToolUse", Some("write_file|edit_file|write_to_file|replace_file_content|multi_replace_file_content|run_command"), HookEntryShape::Grouped),
            ev("PostToolUse", Some("write_file|edit_file|write_to_file|replace_file_content|multi_replace_file_content"), HookEntryShape::Grouped),
            ev("Stop", None, HookEntryShape::TypedFlat),
        ];
        match self {
            Self::Cursor => CURSOR,
            Self::Claude => CLAUDE,
            Self::Codex => CODEX,
            Self::Antigravity => AGY,
        }
    }
}

fn scope_base_dir(
    scope: HookScope,
    repo_root: Option<&Path>,
    user_home: &Path,
) -> Result<PathBuf, B3Error> {
    match scope {
        HookScope::Project => resolve_project_root_dir(repo_root),
        HookScope::Global => Ok(user_home.to_path_buf()),
    }
}

fn resolve_project_root_dir(repo_root: Option<&Path>) -> Result<PathBuf, B3Error> {
    let raw = match repo_root {
        Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
        _ => std::env::current_dir()
            .map_err(|e| err(format!("HOOK_INSTALL_FAIL: cannot resolve cwd: {e}")))?,
    };
    let s = raw.to_string_lossy();
    if has_control_chars(&s) || is_unc_or_network_path(&s, &raw) {
        return Err(err(
            "HOOK_INSTALL_FAIL: control characters or UNC/network path rejected in repo_root",
        ));
    }
    let cwd = std::env::current_dir()
        .map_err(|e| err(format!("HOOK_INSTALL_FAIL: cannot resolve cwd: {e}")))?;
    let abs = if raw.is_absolute() {
        resolve_unresolved_path(&raw, ".")
    } else {
        resolve_unresolved_path(&cwd, &s)
    };
    if is_unc_or_network_path(&s, &abs) {
        return Err(err(
            "HOOK_INSTALL_FAIL: UNC/network path rejected in repo_root",
        ));
    }
    if has_reparse_in_path_steps(&cwd, &raw) {
        return Err(err(format!(
            "HOOK_INSTALL_FAIL: symlink/reparse point rejected in repo_root: {}",
            raw.display()
        )));
    }
    Ok(PathBuf::from(normalize_abs_path_str(&abs)))
}

fn validate_shell_bin_chars(b3_bin: &str) -> Result<(), B3Error> {
    if has_control_chars(b3_bin) {
        return Err(err(
            "HOOK_INSTALL_FAIL: control characters rejected in b3_bin",
        ));
    }
    if cfg!(windows) && b3_bin.chars().any(|c| matches!(c, '%' | '"' | '!')) {
        return Err(err(
            "HOOK_INSTALL_FAIL: unsafe character ('%', '\"', or '!') rejected in Windows b3_bin",
        ));
    }
    Ok(())
}

fn resolve_b3_bin_str(explicit: Option<&str>) -> Result<String, B3Error> {
    if let Some(raw) = explicit.map(str::trim).filter(|s| !s.is_empty()) {
        validate_shell_bin_chars(raw)?;
        return Ok(raw.to_string());
    }
    if let Ok(exe) = std::env::current_exe() {
        let norm = normalize_abs_path_str(&exe);
        if !norm.is_empty() && validate_shell_bin_chars(&norm).is_ok() {
            return Ok(norm);
        }
    }
    Ok("b3".to_string())
}

fn shell_bin_needs_quotes(bin: &str) -> bool {
    (cfg!(windows) && bin.contains('/'))
        || bin.chars().any(|c| {
            c.is_whitespace()
                || matches!(
                    c,
                    '"' | '\''
                        | '$'
                        | '`'
                        | '&'
                        | '|'
                        | ';'
                        | '('
                        | ')'
                        | '<'
                        | '>'
                        | '\\'
                        | '*'
                        | '?'
                        | '['
                        | ']'
                        | '~'
                        | '#'
                        | '{'
                        | '}'
                        | '!'
                        | '%'
                        | '^'
                        | '='
                )
                || !c.is_ascii()
        })
}

fn shell_bin_escape(ch: char) -> bool {
    matches!(ch, '"' | '\\' | '$' | '`')
}

fn format_shell_bin_for_json(b3_bin: &str) -> Result<String, B3Error> {
    validate_shell_bin_chars(b3_bin)?;
    let norm = if cfg!(windows) {
        b3_bin.replace('\\', "/")
    } else {
        b3_bin.to_string()
    };
    if !shell_bin_needs_quotes(&norm) {
        return Ok(norm);
    }
    let mut out = String::with_capacity(norm.len() + 4);
    out.push('"');
    for ch in norm.chars() {
        if shell_bin_escape(ch) {
            out.push('\\');
        }
        out.push(ch);
    }
    out.push('"');
    Ok(out)
}

fn sh_single_quote(raw: &str) -> String {
    format!("'{}'", raw.replace('\'', "'\\''"))
}

fn has_b3_basename(bin: &str) -> bool {
    bin.rsplit(std::path::is_separator)
        .next()
        .is_some_and(|base| base.eq_ignore_ascii_case("b3") || base.eq_ignore_ascii_case("b3.exe"))
}

/// Extracts the decoded executable token from a JSON hook command string (read-only).
fn extract_literal_b3_executable(input: &str) -> Option<String> {
    if input.chars().any(char::is_control) {
        return None;
    }
    if let Some(quoted) = input.strip_prefix('"') {
        let mut decoded = String::new();
        let mut chars = quoted.chars();
        while let Some(ch) = chars.next() {
            match ch {
                '"' => {
                    return (has_b3_basename(&decoded)
                        && validate_shell_bin_chars(&decoded).is_ok())
                    .then_some(decoded);
                }
                '\\' => decoded.push(chars.next().filter(|&c| shell_bin_escape(c))?),
                '$' | '`' => return None,
                _ => decoded.push(ch),
            }
        }
        None
    } else {
        let (bin, _) = input.split_at(input.find(' ').unwrap_or(input.len()));
        (has_b3_basename(bin) && !shell_bin_needs_quotes(bin)).then(|| bin.to_string())
    }
}

/// Read-only inspection of a configured hook `b3` executable path without executing it.
/// Distinguishes structural presence (`READY`) from missing/non-regular/reparse binaries (`NOT_READY`).
fn inspect_configured_b3_binary(bin: &str) -> (&'static str, String) {
    let trimmed = bin.trim();
    if trimmed.is_empty() {
        return (
            "MISSING_BINARY",
            "configured binary path is empty".to_string(),
        );
    }
    let has_path_sep = trimmed.contains('/')
        || trimmed.contains('\\')
        || (trimmed.len() >= 2
            && trimmed.as_bytes()[0].is_ascii_alphabetic()
            && trimmed.as_bytes()[1] == b':');
    if has_path_sep {
        let p = Path::new(trimmed);
        if is_unc_or_network_path(trimmed, p) {
            return (
                "UNC_BINARY",
                format!("configured binary uses disallowed UNC/network path: {trimmed}"),
            );
        }
        match fs::symlink_metadata(p) {
            Err(_) => (
                "MISSING_BINARY",
                format!("configured binary not found at {trimmed}"),
            ),
            Ok(meta) => {
                if crate::fs::is_reparse_or_symlink_meta(&meta) {
                    (
                        "REPARSE_BINARY",
                        format!("configured binary is a symlink/reparse point: {trimmed}"),
                    )
                } else if !meta.is_file() {
                    (
                        "NOT_REGULAR_FILE",
                        format!("configured binary is not a regular file: {trimmed}"),
                    )
                } else {
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::PermissionsExt;
                        if (meta.permissions().mode() & 0o111) == 0 {
                            return (
                                "NOT_EXECUTABLE",
                                format!("configured binary is not executable: {trimmed}"),
                            );
                        }
                    }
                    ("READY", format!("configured binary present: {trimmed}"))
                }
            }
        }
    } else {
        let is_ready_file = |cand: &Path| -> bool {
            let Ok(meta) = fs::symlink_metadata(cand) else {
                return false;
            };
            let base_ok = !crate::fs::is_reparse_or_symlink_meta(&meta) && meta.is_file();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                base_ok && (meta.permissions().mode() & 0o111) != 0
            }
            #[cfg(not(unix))]
            {
                base_ok
            }
        };
        if let Some(path_var) = std::env::var_os("PATH") {
            for dir in std::env::split_paths(&path_var) {
                let dir_s = dir.to_string_lossy();
                if dir_s.trim().is_empty() || is_unc_or_network_path(&dir_s, &dir) {
                    continue;
                }
                let cand = dir.join(trimmed);
                if is_ready_file(&cand) {
                    return ("READY", format!("binary '{trimmed}' found on PATH"));
                }
                #[cfg(windows)]
                if !trimmed.to_ascii_lowercase().ends_with(".exe") {
                    let cand_exe = dir.join(format!("{trimmed}.exe"));
                    if is_ready_file(&cand_exe) {
                        return ("READY", format!("binary '{trimmed}.exe' found on PATH"));
                    }
                }
            }
        }
        (
            "MISSING_ON_PATH",
            format!("binary '{trimmed}' not found on PATH"),
        )
    }
}

fn collect_json_configured_bins(host: JsonHost, root: &JsonValue) -> Vec<String> {
    let mut bins = Vec::new();
    let Some(container) = root.get(host.container_key()) else {
        return bins;
    };
    for &spec in host.event_specs() {
        let args = event_args(host, spec);
        if let Some(arr) = container.get(spec.name).and_then(JsonValue::as_array) {
            for item in arr {
                if let Some(loc) = find_spec_action(item, spec, |cmd| {
                    literal_b3_args(cmd) == Some(args.as_str())
                }) {
                    let cmd_opt = match loc {
                        ActionLocation::Flat => command(item),
                        ActionLocation::Child(ci) => item
                            .get("hooks")
                            .and_then(JsonValue::as_array)
                            .and_then(|c| c.get(ci))
                            .and_then(command),
                    };
                    if let Some(cmd) = cmd_opt {
                        if let Some(bin) = extract_literal_b3_executable(cmd) {
                            if !bins.contains(&bin) {
                                bins.push(bin);
                            }
                        }
                    }
                }
            }
        }
    }
    bins
}

fn extract_git_shim_b3_bin(shim: &str) -> Option<String> {
    for line in shim.lines() {
        if let Some(rest) = line.strip_prefix("B3_BIN=") {
            let trimmed = rest.trim();
            if let Some(inner) = trimmed
                .strip_prefix('\'')
                .and_then(|s| s.strip_suffix('\''))
            {
                return Some(inner.replace("'\\''", "'"));
            }
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

/// Recognize only the executable token grammar written by the JSON hook formatter.
fn strip_literal_b3_executable(input: &str) -> Option<&str> {
    if input.chars().any(char::is_control) {
        return None;
    }
    if let Some(quoted) = input.strip_prefix('"') {
        let mut decoded = String::new();
        let mut chars = quoted.chars();
        while let Some(ch) = chars.next() {
            match ch {
                '"' => {
                    return (has_b3_basename(&decoded)
                        && validate_shell_bin_chars(&decoded).is_ok())
                    .then_some(chars.as_str());
                }
                '\\' => decoded.push(chars.next().filter(|&c| shell_bin_escape(c))?),
                '$' | '`' => return None,
                _ => decoded.push(ch),
            }
        }
        None
    } else {
        let (bin, rest) = input.split_at(input.find(' ').unwrap_or(input.len()));
        (has_b3_basename(bin) && !shell_bin_needs_quotes(bin)).then_some(rest)
    }
}

const HOOK_HOST_ARGS: &str = "hook run --host ";
const HOOK_EVENT_ARG: &str = " --event ";

fn event_args(host: JsonHost, spec: EventSpec) -> String {
    format!(
        "{HOOK_HOST_ARGS}{}{HOOK_EVENT_ARG}{}",
        host.as_str(),
        spec.name
    )
}

fn literal_b3_args(cmd: &str) -> Option<&str> {
    Some(
        strip_literal_b3_executable(cmd)?
            .strip_prefix(' ')?
            .trim_start_matches(' '),
    )
}

fn is_b3_managed_command(cmd: &str) -> bool {
    let Some(args) = literal_b3_args(cmd) else {
        return false;
    };
    // Older standalone commands can be repaired or removed, but cannot verify an event.
    if args == "hook run" {
        return true;
    }
    let Some(host_and_event) = args.strip_prefix(HOOK_HOST_ARGS) else {
        return false;
    };
    let (host, event) = host_and_event
        .split_once(HOOK_EVENT_ARG)
        .map_or((host_and_event, None), |(host, event)| (host, Some(event)));
    ALL_JSON_HOSTS.iter().any(|jh| {
        jh.as_str() == host
            && event.map_or(true, |event| {
                jh.event_specs().iter().any(|spec| spec.name == event)
            })
    })
}

fn backup_path_for(dest: &Path) -> PathBuf {
    let mut os: OsString = dest.as_os_str().to_os_string();
    os.push(".b3-backup");
    PathBuf::from(os)
}

fn assert_safe_config_ancestors(dest: &Path, stop_at: &Path) -> Result<(), B3Error> {
    assert_regular_file_or_missing(dest, "hook config")?;
    let mut cur = dest.parent();
    while let Some(dir) = cur {
        assert_regular_dir_or_missing(dir, "hook config directory")?;
        if dir == stop_at {
            break;
        }
        cur = dir.parent();
    }
    Ok(())
}

fn upsert_json_key(entries: &mut Vec<(String, JsonValue)>, key: &str, val: JsonValue) {
    if let Some((_, existing)) = entries.iter_mut().find(|(k, _)| k == key) {
        *existing = val;
    } else {
        entries.push((key.to_string(), val));
    }
}

fn take_or_init_object_entries(
    entries: &mut [(String, JsonValue)],
    key: &str,
) -> Result<Vec<(String, JsonValue)>, B3Error> {
    match entries.iter_mut().find(|(k, _)| k == key) {
        None => Ok(Vec::new()),
        Some((_, JsonValue::Object(inner))) => Ok(std::mem::take(inner)),
        Some(_) => Err(err(format!(
            "HOOK_INSTALL_FAIL: expected JSON object at key '{key}'"
        ))),
    }
}

fn take_or_init_array(
    entries: &mut [(String, JsonValue)],
    key: &str,
) -> Result<Vec<JsonValue>, B3Error> {
    match entries.iter_mut().find(|(k, _)| k == key) {
        None => Ok(Vec::new()),
        Some((_, JsonValue::Array(arr))) => Ok(std::mem::take(arr)),
        Some(_) => Err(err(format!(
            "HOOK_INSTALL_FAIL: expected JSON array at key '{key}'"
        ))),
    }
}

fn make_hook_entry(shape: HookEntryShape, matcher: Option<&str>, command: &str) -> JsonValue {
    match shape {
        HookEntryShape::CursorFlat => {
            JsonValue::obj(vec![("command".into(), JsonValue::str(command))])
        }
        HookEntryShape::TypedFlat => JsonValue::obj(vec![
            ("type".into(), JsonValue::str("command")),
            ("command".into(), JsonValue::str(command)),
        ]),
        HookEntryShape::Grouped => {
            let inner = make_hook_entry(HookEntryShape::TypedFlat, None, command);
            let mut group = Vec::new();
            if let Some(m) = matcher {
                group.push(("matcher".into(), JsonValue::str(m)));
            }
            group.push(("hooks".into(), JsonValue::Array(vec![inner])));
            JsonValue::Object(group)
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ActionLocation {
    Flat,
    Child(usize),
}

fn command(action: &JsonValue) -> Option<&str> {
    action.get("command").and_then(JsonValue::as_str)
}

fn is_typed_command(action: &JsonValue) -> bool {
    action.get("hooks").is_none()
        && action.get("type").and_then(JsonValue::as_str) == Some("command")
}

fn find_spec_action(
    item: &JsonValue,
    spec: EventSpec,
    pred: impl Fn(&str) -> bool,
) -> Option<ActionLocation> {
    match spec.shape {
        HookEntryShape::CursorFlat => (item.get("hooks").is_none()
            && command(item).is_some_and(pred))
        .then_some(ActionLocation::Flat),
        HookEntryShape::TypedFlat => (is_typed_command(item) && command(item).is_some_and(pred))
            .then_some(ActionLocation::Flat),
        HookEntryShape::Grouped => {
            let matcher_matches = match spec.matcher {
                Some(matcher) => item.get("matcher").and_then(JsonValue::as_str) == Some(matcher),
                None => item.get("matcher").is_none(),
            };
            if !matcher_matches {
                return None;
            }
            item.get("hooks")?
                .as_array()?
                .iter()
                .position(|action| is_typed_command(action) && command(action).is_some_and(&pred))
                .map(ActionLocation::Child)
        }
    }
}

fn hook_children_mut(item: &mut JsonValue) -> Option<&mut Vec<JsonValue>> {
    if let JsonValue::Object(fields) = item {
        if let Some((_, JsonValue::Array(children))) =
            fields.iter_mut().find(|(key, _)| key == "hooks")
        {
            return Some(children);
        }
    }
    None
}

fn upsert_event_array(
    arr: &mut Vec<JsonValue>,
    host: JsonHost,
    spec: EventSpec,
    expected_cmd: &str,
) -> Result<bool, B3Error> {
    let exact = arr.iter().enumerate().find_map(|(index, item)| {
        find_spec_action(item, spec, |cmd| cmd == expected_cmd).map(|location| (index, location))
    });
    let keep = exact.or_else(|| {
        arr.iter().enumerate().find_map(|(index, item)| {
            find_spec_action(item, spec, is_b3_managed_command).map(|location| (index, location))
        })
    });
    if let (None, Some((index, location))) = (exact, keep) {
        let item = &mut arr[index];
        let action = match location {
            ActionLocation::Flat => item,
            ActionLocation::Child(child) => {
                &mut hook_children_mut(item).expect("found child")[child]
            }
        };
        if let JsonValue::Object(fields) = action {
            upsert_json_key(fields, "command", JsonValue::str(expected_cmd));
        }
    }
    let removed = remove_managed_actions(arr, host, spec, keep, "HOOK_INSTALL_FAIL")?;
    if keep.is_none() {
        arr.push(make_hook_entry(spec.shape, spec.matcher, expected_cmd));
    }
    Ok(removed > 0 || exact.is_none())
}

fn remove_managed_actions(
    arr: &mut Vec<JsonValue>,
    host: JsonHost,
    spec: EventSpec,
    keep: Option<(usize, ActionLocation)>,
    operation: &str,
) -> Result<usize, B3Error> {
    let conflict = |detail| {
        err(format!(
            "{operation}: {} {}: managed hook conflicts with user data ({detail})",
            host.as_str(),
            spec.name
        ))
    };
    let disposable_action = |action: &JsonValue, typed: bool| {
        matches!(action, JsonValue::Object(fields) if fields.iter().all(|(key, _)| {
            key == "command" || (typed && key == "type")
        }))
    };

    let mut removed = 0;
    let mut retained = Vec::with_capacity(arr.len());
    for (index, mut item) in arr.drain(..).enumerate() {
        if command(&item).is_some_and(is_b3_managed_command) {
            if item.get("hooks").is_some() {
                return Err(conflict("command and nested hooks share an object"));
            }
            if keep != Some((index, ActionLocation::Flat)) {
                if !disposable_action(&item, spec.shape != HookEntryShape::CursorFlat) {
                    return Err(conflict("action has additional fields"));
                }
                removed += 1;
                continue;
            }
        }
        if let Some(children) = hook_children_mut(&mut item) {
            let before = children.len();
            let mut retained_children = Vec::with_capacity(before);
            for (child_index, child) in children.drain(..).enumerate() {
                if keep != Some((index, ActionLocation::Child(child_index)))
                    && command(&child).is_some_and(is_b3_managed_command)
                {
                    if !disposable_action(&child, true) {
                        return Err(conflict("child action has additional fields"));
                    }
                } else {
                    retained_children.push(child);
                }
            }
            removed += before - retained_children.len();
            if before > 0 && retained_children.is_empty() {
                if matches!(&item, JsonValue::Object(fields) if fields.iter().any(|(key, _)| {
                    key != "hooks" && key != "matcher"
                })) {
                    return Err(conflict("empty hook group has additional fields"));
                }
                continue;
            }
            *children = retained_children;
        }
        retained.push(item);
    }
    *arr = retained;
    Ok(removed)
}

fn apply_json_install(
    host: JsonHost,
    root: &JsonValue,
    formatted_bin: &str,
) -> Result<(JsonValue, bool), B3Error> {
    let JsonValue::Object(mut root_entries) = root.clone() else {
        return Err(err("HOOK_INSTALL_FAIL: config root must be a JSON object"));
    };
    let mut changed = false;
    if host == JsonHost::Cursor && !root_entries.iter().any(|(k, _)| k == "version") {
        root_entries.insert(0, ("version".into(), JsonValue::num_u64(1)));
        changed = true;
    }

    let ckey = host.container_key();
    let mut container = take_or_init_object_entries(&mut root_entries, ckey)?;
    for &spec in host.event_specs() {
        let cmd = format!("{formatted_bin} {}", event_args(host, spec));
        let mut arr = take_or_init_array(&mut container, spec.name)?;
        changed |= upsert_event_array(&mut arr, host, spec, &cmd)?;
        upsert_json_key(&mut container, spec.name, JsonValue::Array(arr));
    }
    upsert_json_key(&mut root_entries, ckey, JsonValue::Object(container));
    Ok((JsonValue::Object(root_entries), changed))
}

fn apply_json_uninstall(host: JsonHost, root: &JsonValue) -> Result<(JsonValue, usize), B3Error> {
    let JsonValue::Object(mut root_entries) = root.clone() else {
        return Err(err("HOOK_INSTALL_FAIL: config root must be a JSON object"));
    };
    let ckey = host.container_key();
    let mut removed = 0usize;
    if let Some(pos) = root_entries.iter().position(|(k, _)| k == ckey) {
        if let JsonValue::Object(ref mut container) = root_entries[pos].1 {
            for &spec in host.event_specs() {
                if let Some(index) = container.iter().position(|(k, _)| k == spec.name) {
                    if let JsonValue::Array(arr) = &mut container[index].1 {
                        let count =
                            remove_managed_actions(arr, host, spec, None, "HOOK_UNINSTALL_FAIL")?;
                        removed += count;
                        if count > 0 && arr.is_empty() {
                            container.remove(index);
                        }
                    }
                }
            }
            if removed > 0 && container.is_empty() && host != JsonHost::Cursor {
                root_entries.remove(pos);
            }
        }
    }
    Ok((JsonValue::Object(root_entries), removed))
}

fn verify_json_config_value(host: JsonHost, root: &JsonValue) -> Vec<String> {
    let container = root.get(host.container_key());
    host.event_specs()
        .iter()
        .filter(|&&spec| {
            let args = event_args(host, spec);
            !container
                .and_then(|c| c.get(spec.name))
                .and_then(JsonValue::as_array)
                .is_some_and(|arr| {
                    arr.iter().any(|item| {
                        find_spec_action(item, spec, |cmd| {
                            literal_b3_args(cmd) == Some(args.as_str())
                        })
                        .is_some()
                    })
                })
        })
        .map(|spec| spec.name.to_string())
        .collect()
}

fn read_json_object(dest: &Path) -> Result<(Vec<u8>, JsonValue), B3Error> {
    let bytes = fs::read(dest).map_err(|e| {
        err(format!(
            "HOOK_INSTALL_FAIL: cannot read {}: {e}",
            dest.display()
        ))
    })?;
    let raw = std::str::from_utf8(&bytes).map_err(|_| {
        err(format!(
            "HOOK_INSTALL_FAIL: non-UTF-8 config at {}",
            dest.display()
        ))
    })?;
    let parsed = parse_json_strict(raw).map_err(|e| {
        err(format!(
            "HOOK_INSTALL_FAIL: invalid JSON in {}: {e}",
            dest.display()
        ))
    })?;
    if !parsed.is_object() {
        return Err(err(format!(
            "HOOK_INSTALL_FAIL: expected JSON object in {}",
            dest.display()
        )));
    }
    Ok((bytes, parsed))
}

fn write_json_with_backup_rollback(
    dest: &Path,
    new_json: &JsonValue,
    existing_bytes: Option<&[u8]>,
) -> Result<(), B3Error> {
    let pretty = format!("{}\n", new_json.to_json_pretty());
    if let Some(orig) = existing_bytes {
        write_atomic_bytes(&backup_path_for(dest), orig)?;
        if let Err(e) = write_atomic_lf(dest, &pretty) {
            let _ = write_atomic_bytes(dest, orig);
            return Err(e);
        }
        Ok(())
    } else {
        write_atomic_lf(dest, &pretty)
    }
}

struct PreparedJsonHostInstall {
    host: JsonHost,
    scope: HookScope,
    dest: PathBuf,
    existing_bytes: Option<Vec<u8>>,
    updated: JsonValue,
    changed: bool,
}

fn prepare_json_host_install(
    host: JsonHost,
    scope: HookScope,
    repo_root: Option<&Path>,
    user_home: &Path,
    formatted_bin: &str,
) -> Result<PreparedJsonHostInstall, B3Error> {
    let stop_at = scope_base_dir(scope, repo_root, user_home)?;
    let dest = host.config_path(scope, repo_root, user_home)?;
    assert_safe_config_ancestors(&dest, &stop_at)?;
    let (existing_bytes, current_val) = if dest.exists() {
        let (bytes, parsed) = read_json_object(&dest)?;
        (Some(bytes), parsed)
    } else {
        (None, JsonValue::Object(Vec::new()))
    };
    let (updated, changed) = apply_json_install(host, &current_val, formatted_bin)?;
    if changed && existing_bytes.is_some() {
        assert_regular_file_or_missing(&backup_path_for(&dest), "hook config backup")?;
    }
    Ok(PreparedJsonHostInstall {
        host,
        scope,
        dest,
        existing_bytes,
        updated,
        changed,
    })
}

fn apply_json_host_install(
    plan: PreparedJsonHostInstall,
    dry_run: bool,
) -> Result<String, B3Error> {
    if !plan.changed {
        return Ok(format!(
            "{} ({}): unchanged ({})",
            plan.host.as_str(),
            plan.scope.as_str(),
            plan.dest.display()
        ));
    }
    if dry_run {
        return Ok(format!(
            "dry-run: {} ({}) -> {}",
            plan.host.as_str(),
            plan.scope.as_str(),
            plan.dest.display()
        ));
    }
    write_json_with_backup_rollback(&plan.dest, &plan.updated, plan.existing_bytes.as_deref())?;
    let verb = if plan.existing_bytes.is_some() {
        "updated"
    } else {
        "created"
    };
    Ok(format!(
        "{} ({}): {verb} ({})",
        plan.host.as_str(),
        plan.scope.as_str(),
        plan.dest.display()
    ))
}

fn uninstall_json_host(
    host: JsonHost,
    scope: HookScope,
    repo_root: Option<&Path>,
    user_home: &Path,
    dry_run: bool,
) -> Result<String, B3Error> {
    let stop_at = scope_base_dir(scope, repo_root, user_home)?;
    let dest = host.config_path(scope, repo_root, user_home)?;
    assert_safe_config_ancestors(&dest, &stop_at)?;
    if !dest.exists() {
        return Ok(format!(
            "{} ({}): not installed ({})",
            host.as_str(),
            scope.as_str(),
            dest.display()
        ));
    }
    let (orig_bytes, parsed) = read_json_object(&dest)?;
    let (updated, removed) = apply_json_uninstall(host, &parsed)?;
    if removed == 0 {
        return Ok(format!(
            "{} ({}): nothing to remove ({})",
            host.as_str(),
            scope.as_str(),
            dest.display()
        ));
    }
    if dry_run {
        return Ok(format!(
            "dry-run: uninstall {} ({}) removed={removed} ({})",
            host.as_str(),
            scope.as_str(),
            dest.display()
        ));
    }
    write_json_with_backup_rollback(&dest, &updated, Some(&orig_bytes))?;
    Ok(format!(
        "{} ({}): removed={removed} ({})",
        host.as_str(),
        scope.as_str(),
        dest.display()
    ))
}

fn verify_json_host(
    host: JsonHost,
    scope: HookScope,
    repo_root: Option<&Path>,
    user_home: &Path,
) -> Result<(String, bool), B3Error> {
    let stop_at = scope_base_dir(scope, repo_root, user_home)?;
    let dest = host.config_path(scope, repo_root, user_home)?;
    let prefix = format!("{} ({})", host.as_str(), scope.as_str());
    if let Err(e) = assert_safe_config_ancestors(&dest, &stop_at) {
        return Ok((format!("VERIFY_ERROR: {prefix} {}", e.message), false));
    }
    if !dest.is_file() {
        return Ok((
            format!(
                "VERIFY_MISSING: {prefix} config not found: {}",
                dest.display()
            ),
            false,
        ));
    }
    let raw = match fs::read_to_string(&dest) {
        Ok(s) => s,
        Err(e) => {
            return Ok((
                format!("VERIFY_ERROR: {prefix} unreadable {}: {e}", dest.display()),
                false,
            ))
        }
    };
    let parsed = match parse_json_strict(&raw) {
        Ok(v) if v.is_object() => v,
        Ok(_) => {
            return Ok((
                format!(
                    "VERIFY_ERROR: {prefix} config is not a JSON object: {}",
                    dest.display()
                ),
                false,
            ))
        }
        Err(e) => {
            return Ok((
                format!(
                    "VERIFY_ERROR: {prefix} invalid JSON {}: {e}",
                    dest.display()
                ),
                false,
            ))
        }
    };
    let missing = verify_json_config_value(host, &parsed);
    if missing.is_empty() {
        let bins = collect_json_configured_bins(host, &parsed);
        let mut not_ready: Option<(&'static str, String)> = if bins.is_empty() {
            Some((
                "MISSING_BINARY",
                "no B3 executable path found in hook configuration".to_string(),
            ))
        } else {
            None
        };
        for bin in &bins {
            let (code, detail) = inspect_configured_b3_binary(bin);
            if code != "READY" {
                not_ready = Some((code, detail));
                break;
            }
        }
        let readiness = match not_ready {
            None => "effective=READY live=NOT_VERIFIED".to_string(),
            Some((code, detail)) => format!(
                "effective=NOT_READY({code}: {detail}) live=NOT_VERIFIED; fix: b3 hook install --host {} --scope {} --b3-bin <valid-b3-path>",
                host.as_str(),
                scope.as_str()
            ),
        };
        Ok((
            format!("VERIFY_OK: {prefix} ({}) [{readiness}]", dest.display()),
            true,
        ))
    } else {
        Ok((
            format!(
                "VERIFY_MISSING: {prefix} missing hooks [{}] in {}",
                missing.join(", "),
                dest.display()
            ),
            false,
        ))
    }
}

fn is_path_within_dir(candidate: &Path, parent: &Path) -> bool {
    let c = norm_cmp_path(candidate);
    let p = norm_cmp_path(parent);
    c == p || c.starts_with(&format!("{p}/"))
}

fn assert_no_reparse_ancestors_within(base: &Path, target: &Path) -> Result<(), B3Error> {
    let (base_norm, target_norm) = (norm_cmp_path(base), norm_cmp_path(target));
    let rel = if target_norm == base_norm {
        ""
    } else if let Some(rest) = target_norm.strip_prefix(&format!("{base_norm}/")) {
        rest
    } else {
        return Ok(());
    };
    let mut cur = base.to_path_buf();
    if is_reparse_or_symlink(&cur) {
        return Err(err(format!(
            "HOOK_INSTALL_FAIL: symlink/reparse point in repository path: {}",
            cur.display()
        )));
    }
    for seg in rel.split('/').filter(|s| !s.is_empty()) {
        cur.push(seg);
        if is_reparse_or_symlink(&cur) {
            return Err(err(format!(
                "HOOK_INSTALL_FAIL: symlink/reparse point in hooks ancestor path: {}",
                cur.display()
            )));
        }
        assert_regular_dir_or_missing(&cur, "hooks ancestor path")?;
    }
    Ok(())
}

fn parse_batched_git_dirs(stdout: &[u8]) -> Result<(String, String), B3Error> {
    let raw = std::str::from_utf8(stdout)
        .map_err(|_| err("HOOK_INSTALL_FAIL: non-UTF-8 git rev-parse output"))?;
    let trimmed = raw.strip_suffix('\n').unwrap_or(raw);
    let trimmed = trimmed.strip_suffix('\r').unwrap_or(trimmed);
    let mut parts = trimmed.split('\n');
    let Some(top_raw) = parts.next() else {
        return Err(err("HOOK_INSTALL_FAIL: ambiguous git rev-parse output"));
    };
    let Some(common_raw) = parts.next() else {
        return Err(err("HOOK_INSTALL_FAIL: ambiguous git rev-parse output"));
    };
    if parts.next().is_some() {
        return Err(err("HOOK_INSTALL_FAIL: ambiguous git rev-parse output"));
    }
    let top = top_raw.strip_suffix('\r').unwrap_or(top_raw);
    if top.is_empty()
        || common_raw.is_empty()
        || has_control_chars(top)
        || has_control_chars(common_raw)
        || is_unc_or_network_path(top, Path::new(top))
        || is_unc_or_network_path(common_raw, Path::new(common_raw))
    {
        return Err(err(
            "HOOK_INSTALL_FAIL: invalid git directory path in rev-parse output",
        ));
    }
    Ok((top.to_string(), common_raw.to_string()))
}

fn resolve_git_hooks_dir(repo_root: &Path) -> Result<PathBuf, B3Error> {
    let no_env: [(&str, &str); 0] = [];
    let rev_res = run_git(
        repo_root,
        &["rev-parse", "--show-toplevel", "--git-common-dir"],
        &no_env,
        None,
    )?;
    if rev_res.exit_code != 0 {
        return Err(err(format!(
            "HOOK_INSTALL_FAIL: not a git repository: {}",
            repo_root.display()
        )));
    }
    let (top_raw, common_raw) = parse_batched_git_dirs(&rev_res.stdout)?;
    let toplevel = resolve_unresolved_path_exact(repo_root, &top_raw);
    let common_dir = resolve_unresolved_path_exact(repo_root, &common_raw);
    if is_unc_or_network_path(&top_raw, &toplevel)
        || is_unc_or_network_path(&common_raw, &common_dir)
    {
        return Err(err(
            "HOOK_INSTALL_FAIL: UNC/network git directory path rejected",
        ));
    }

    // Honor only repo-local core.hooksPath; never write into global/system core.hooksPath.
    let hp_res = run_git(
        repo_root,
        &["config", "--local", "--get", "core.hooksPath"],
        &no_env,
        None,
    )?;
    if hp_res.exit_code == 0 {
        let hp_raw = std::str::from_utf8(&hp_res.stdout)
            .map_err(|_| err("HOOK_INSTALL_FAIL: non-UTF-8 core.hooksPath"))?;
        let hp = hp_raw.strip_suffix('\n').unwrap_or(hp_raw);
        let hp = hp.strip_suffix('\r').unwrap_or(hp);
        if !hp.is_empty() {
            if has_control_chars(hp)
                || hp.trim().is_empty()
                || is_unc_or_network_path(hp, Path::new(hp))
            {
                return Err(err(
                    "HOOK_INSTALL_FAIL: invalid control/whitespace-only/UNC core.hooksPath",
                ));
            }
            let resolved = resolve_unresolved_path_exact(&toplevel, hp);
            if is_unc_or_network_path(hp, &resolved) {
                return Err(err(
                    "HOOK_INSTALL_FAIL: UNC/network local core.hooksPath rejected",
                ));
            }
            if is_path_within_dir(&resolved, &toplevel) {
                assert_no_reparse_ancestors_within(&toplevel, &resolved)?;
            } else if is_path_within_dir(&resolved, &common_dir) {
                assert_no_reparse_ancestors_within(&common_dir, &resolved)?;
            } else {
                return Err(err(format!(
                    "HOOK_INSTALL_FAIL: local core.hooksPath escapes repository scope: {}",
                    resolved.display()
                )));
            }
            return Ok(PathBuf::from(normalize_abs_path_str(&resolved)));
        }
    }

    let default_hooks = common_dir.join("hooks");
    assert_no_reparse_ancestors_within(&common_dir, &default_hooks)?;
    Ok(PathBuf::from(normalize_abs_path_str(&default_hooks)))
}

fn build_git_hook_shim(hook_name: &str, b3_bin: &str, repo_root: &Path) -> String {
    let bin_sh = if cfg!(windows) && (b3_bin.contains('\\') || b3_bin.contains('/')) {
        b3_bin.replace('\\', "/")
    } else {
        b3_bin.to_string()
    };
    let root_sh = normalize_abs_path_str(repo_root).replace('\\', "/");
    let bin_q = sh_single_quote(&bin_sh);
    let root_q = sh_single_quote(&root_sh);
    let user_hook_q = sh_single_quote(&format!("{hook_name}.b3-user"));

    if hook_name == "pre-push" {
        format!(
            "#!/bin/sh\n{GIT_HOOK_MARKER} v3 ({hook_name})\n\
             B3_BIN={bin_q}\nDEFAULT_REPO_ROOT={root_q}\n\
             REPO_ROOT=\"$(git rev-parse --show-toplevel 2>/dev/null || true)\"\n\
             [ -n \"$REPO_ROOT\" ] || REPO_ROOT=\"$DEFAULT_REPO_ROOT\"\n\
             USER_HOOK=\"$(dirname \"$0\")/\"{user_hook_q}\n\
             NEED_B3=0\n\
             if [ \"${{B3_HOOK_ACTIVE:-}}\" != \"1\" ] && [ \"${{B3_HOOK_ACTIVE:-}}\" != \"true\" ]; then\n  NEED_B3=1\nfi\n\
             HAS_USER=0\n\
             [ -x \"$USER_HOOK\" ] && HAS_USER=1\n\
             if [ \"$NEED_B3\" -eq 1 ] && [ \"$HAS_USER\" -eq 0 ]; then\n\
               \"$B3_BIN\" hook run --host git --event pre-push --repo-root \"$REPO_ROOT\" -- \"$@\"\n\
               exit $?\n\
             fi\n\
             if [ \"$NEED_B3\" -eq 0 ] && [ \"$HAS_USER\" -eq 1 ]; then\n\
               env B3_HOOK_ACTIVE=1 \"$USER_HOOK\" \"$@\"\n\
               exit $?\n\
             fi\n\
             if [ \"$NEED_B3\" -eq 1 ] && [ \"$HAS_USER\" -eq 1 ]; then\n\
               TMP_DIR=\"${{TMPDIR:-/tmp}}\"\n\
               TMP_STDIN=\"$(mktemp \"${{TMP_DIR%/}}/b3-pre-push-stdin.XXXXXX\")\" || exit 1\n\
               trap 'rm -f \"$TMP_STDIN\"' EXIT INT TERM HUP\n\
               cat > \"$TMP_STDIN\" || exit 1\n\
               \"$B3_BIN\" hook run --host git --event pre-push --repo-root \"$REPO_ROOT\" -- \"$@\" < \"$TMP_STDIN\"\n\
               rc=$?\n\
               if [ \"$rc\" -ne 0 ]; then\n    exit \"$rc\"\n  fi\n\
               env B3_HOOK_ACTIVE=1 \"$USER_HOOK\" \"$@\" < \"$TMP_STDIN\"\n\
               exit $?\n\
             fi\n\
             exit 0\n"
        )
    } else {
        format!(
            "#!/bin/sh\n{GIT_HOOK_MARKER} v3 ({hook_name})\n\
             B3_BIN={bin_q}\nDEFAULT_REPO_ROOT={root_q}\n\
             REPO_ROOT=\"$(git rev-parse --show-toplevel 2>/dev/null || true)\"\n\
             [ -n \"$REPO_ROOT\" ] || REPO_ROOT=\"$DEFAULT_REPO_ROOT\"\n\
             if [ \"${{B3_HOOK_ACTIVE:-}}\" != \"1\" ] && [ \"${{B3_HOOK_ACTIVE:-}}\" != \"true\" ]; then\n\
               \"$B3_BIN\" hook run --host git --event {hook_name} --repo-root \"$REPO_ROOT\" -- \"$@\" </dev/null\n\
               rc=$?\n\
               [ \"$rc\" -eq 0 ] || exit \"$rc\"\n\
             fi\n\
             USER_HOOK=\"$(dirname \"$0\")/\"{user_hook_q}\n\
             if [ -x \"$USER_HOOK\" ]; then\n\
               env B3_HOOK_ACTIVE=1 \"$USER_HOOK\" \"$@\"\n\
               exit $?\n\
             fi\n\
             exit 0\n"
        )
    }
}

fn set_executable_if_unix(path: &Path) -> Result<(), B3Error> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).map_err(|e| {
            err(format!(
                "HOOK_INSTALL_FAIL: failed setting 0o755 on {}: {e}",
                path.display()
            ))
        })?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

fn apply_permissions_opt(path: &Path, perms: Option<&fs::Permissions>) -> Result<(), B3Error> {
    if let Some(p) = perms {
        fs::set_permissions(path, p.clone()).map_err(|e| {
            err(format!(
                "HOOK_INSTALL_FAIL: failed setting permissions on {}: {e}",
                path.display()
            ))
        })?;
    }
    Ok(())
}

struct GitHookBackup {
    orig_bytes: Vec<u8>,
    orig_perms: Option<fs::Permissions>,
    prior_backup: Option<(Vec<u8>, Option<fs::Permissions>)>,
}

struct PreparedGitHook {
    hook_name: &'static str,
    hook_path: PathBuf,
    user_backup: PathBuf,
    shim_text: String,
    unchanged: bool,
    backup_plan: Option<GitHookBackup>,
}

struct PreparedGitHooksInstall {
    hooks_dir: PathBuf,
    hooks: Vec<PreparedGitHook>,
}

fn prepare_git_hooks_install(
    repo_root: Option<&Path>,
    b3_bin: &str,
    force: bool,
) -> Result<PreparedGitHooksInstall, B3Error> {
    let root = resolve_project_root_dir(repo_root)?;
    let hooks_dir = resolve_git_hooks_dir(&root)?;
    assert_regular_dir_or_missing(&hooks_dir, "git hooks directory")?;

    let mut hooks = Vec::with_capacity(GIT_HOOK_NAMES.len());
    for &hook_name in GIT_HOOK_NAMES {
        let hook_path = hooks_dir.join(hook_name);
        let user_backup = hooks_dir.join(format!("{hook_name}.b3-user"));
        assert_regular_file_or_missing(&hook_path, "git hook")?;
        assert_regular_file_or_missing(&user_backup, "git hook backup")?;

        let shim_text = build_git_hook_shim(hook_name, b3_bin, &root);
        let mut unchanged = false;
        let mut backup_plan: Option<GitHookBackup> = None;

        if hook_path.exists() {
            let orig_perms = fs::metadata(&hook_path).ok().map(|m| m.permissions());
            let existing_bytes = fs::read(&hook_path).map_err(|e| {
                err(format!(
                    "HOOK_INSTALL_FAIL: cannot read existing hook {}: {e}",
                    hook_path.display()
                ))
            })?;
            let existing_str = String::from_utf8_lossy(&existing_bytes);
            if existing_str.contains(GIT_HOOK_MARKER) {
                if existing_str == shim_text {
                    unchanged = true;
                }
            } else {
                let prior_backup = if user_backup.exists() {
                    let prev_perms = fs::metadata(&user_backup).ok().map(|m| m.permissions());
                    let prev_bytes = fs::read(&user_backup).map_err(|e| {
                        err(format!(
                            "HOOK_INSTALL_FAIL: cannot read backup {}: {e}",
                            user_backup.display()
                        ))
                    })?;
                    if prev_bytes != existing_bytes && !force {
                        return Err(err(format!(
                            "HOOK_INSTALL_FAIL: existing user hook backup differs at {} (re-run with --force to replace)",
                            user_backup.display()
                        )));
                    }
                    Some((prev_bytes, prev_perms))
                } else {
                    None
                };
                backup_plan = Some(GitHookBackup {
                    orig_bytes: existing_bytes,
                    orig_perms,
                    prior_backup,
                });
            }
        }
        hooks.push(PreparedGitHook {
            hook_name,
            hook_path,
            user_backup,
            shim_text,
            unchanged,
            backup_plan,
        });
    }
    Ok(PreparedGitHooksInstall { hooks_dir, hooks })
}

fn apply_git_hooks_install(
    prepared: PreparedGitHooksInstall,
    dry_run: bool,
) -> Result<String, B3Error> {
    let mut details = Vec::with_capacity(prepared.hooks.len());
    for h in prepared.hooks {
        if h.unchanged {
            if !dry_run {
                set_executable_if_unix(&h.hook_path)?;
            }
            details.push(format!("{}=unchanged", h.hook_name));
            continue;
        }
        if dry_run {
            details.push(format!(
                "{}=dry-run({})",
                h.hook_name,
                if h.backup_plan.is_some() {
                    "backup+install"
                } else {
                    "install"
                }
            ));
            continue;
        }
        if let Some(ref plan) = h.backup_plan {
            write_atomic_bytes(&h.user_backup, &plan.orig_bytes)?;
            apply_permissions_opt(&h.user_backup, plan.orig_perms.as_ref())?;
        }
        if let Err(e) = write_atomic_lf(&h.hook_path, &h.shim_text)
            .and_then(|_| set_executable_if_unix(&h.hook_path))
        {
            if let Some(ref plan) = h.backup_plan {
                let _ = write_atomic_bytes(&h.hook_path, &plan.orig_bytes);
                let _ = apply_permissions_opt(&h.hook_path, plan.orig_perms.as_ref());
                match &plan.prior_backup {
                    Some((prev_bytes, prev_perms)) => {
                        let _ = write_atomic_bytes(&h.user_backup, prev_bytes);
                        let _ = apply_permissions_opt(&h.user_backup, prev_perms.as_ref());
                    }
                    None => {
                        let _ = fs::remove_file(&h.user_backup);
                    }
                }
            }
            return Err(e);
        }
        details.push(if h.backup_plan.is_some() {
            format!("{}=installed(chained .b3-user)", h.hook_name)
        } else {
            format!("{}=installed", h.hook_name)
        });
    }
    Ok(format!(
        "git (project): {} ({})",
        details.join(", "),
        prepared.hooks_dir.display()
    ))
}

fn uninstall_git_hooks(repo_root: Option<&Path>, dry_run: bool) -> Result<String, B3Error> {
    let root = resolve_project_root_dir(repo_root)?;
    let hooks_dir = resolve_git_hooks_dir(&root)?;
    if !hooks_dir.exists() {
        return Ok(format!(
            "git (project): not installed ({})",
            hooks_dir.display()
        ));
    }
    assert_regular_dir_or_missing(&hooks_dir, "git hooks directory")?;

    let mut details = Vec::new();
    for &hook_name in GIT_HOOK_NAMES {
        let hook_path = hooks_dir.join(hook_name);
        let user_backup = hooks_dir.join(format!("{hook_name}.b3-user"));
        assert_regular_file_or_missing(&hook_path, "git hook")?;
        assert_regular_file_or_missing(&user_backup, "git hook backup")?;

        let is_b3 = if hook_path.exists() {
            let bytes = fs::read(&hook_path).map_err(|e| {
                err(format!(
                    "HOOK_INSTALL_FAIL: cannot read {}: {e}",
                    hook_path.display()
                ))
            })?;
            String::from_utf8_lossy(&bytes).contains(GIT_HOOK_MARKER)
        } else {
            false
        };

        if hook_path.exists() && !is_b3 {
            details.push(format!("{hook_name}=skipped(unmanaged)"));
        } else if is_b3 || user_backup.is_file() {
            if dry_run {
                let tag = match (is_b3, user_backup.is_file()) {
                    (true, true) => "dry-run(remove+restore)",
                    (true, false) => "dry-run(remove)",
                    (false, true) => "dry-run(restore)",
                    _ => unreachable!(),
                };
                details.push(format!("{hook_name}={tag}"));
                continue;
            }
            if is_b3 {
                fs::remove_file(&hook_path).map_err(|e| {
                    err(format!(
                        "HOOK_INSTALL_FAIL: failed removing {}: {e}",
                        hook_path.display()
                    ))
                })?;
            }
            if user_backup.is_file() {
                fs::rename(&user_backup, &hook_path).map_err(|e| {
                    err(format!(
                        "HOOK_INSTALL_FAIL: failed restoring {} -> {}: {e}",
                        user_backup.display(),
                        hook_path.display()
                    ))
                })?;
                details.push(format!("{hook_name}=restored(.b3-user)"));
            } else {
                details.push(format!("{hook_name}=removed"));
            }
        } else {
            details.push(format!("{hook_name}=absent"));
        }
    }
    Ok(format!(
        "git (project): {} ({})",
        details.join(", "),
        hooks_dir.display()
    ))
}

fn verify_git_hooks(repo_root: Option<&Path>) -> Result<(String, bool), B3Error> {
    let root = resolve_project_root_dir(repo_root)?;
    let hooks_dir = resolve_git_hooks_dir(&root)?;
    if is_reparse_or_symlink(&hooks_dir) {
        return Ok((
            format!(
                "VERIFY_ERROR: git (project) hooks dir is a symlink/reparse point: {}",
                hooks_dir.display()
            ),
            false,
        ));
    }
    let mut errors = Vec::new();
    let mut hook_bins: Vec<(&'static str, Option<String>)> =
        Vec::with_capacity(GIT_HOOK_NAMES.len());
    for &hook_name in GIT_HOOK_NAMES {
        let hook_path = hooks_dir.join(hook_name);
        if is_reparse_or_symlink(&hook_path) {
            errors.push(format!("{hook_name} is a symlink/reparse point"));
        } else if !hook_path.is_file() {
            errors.push(format!("{hook_name} missing"));
        } else {
            let shim_raw = fs::read_to_string(&hook_path).unwrap_or_default();
            if !shim_raw.contains(GIT_HOOK_MARKER) {
                errors.push(format!("{hook_name} not B3-managed"));
            } else {
                hook_bins.push((hook_name, extract_git_shim_b3_bin(&shim_raw)));
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    if let Ok(meta) = fs::metadata(&hook_path) {
                        if (meta.permissions().mode() & 0o111) == 0 {
                            errors.push(format!("{hook_name} not executable"));
                        }
                    }
                }
            }
        }
    }
    if errors.is_empty() {
        let mut not_ready: Option<(&'static str, String)> = None;
        for (hook_name, bin_opt) in &hook_bins {
            match bin_opt {
                None => {
                    not_ready = Some((
                        "MISSING_BINARY",
                        format!("{hook_name}: no B3_BIN assignment found in Git hook shim"),
                    ));
                    break;
                }
                Some(bin) => {
                    let (code, detail) = inspect_configured_b3_binary(bin);
                    if code != "READY" {
                        not_ready = Some((code, format!("{hook_name}: {detail}")));
                        break;
                    }
                }
            }
        }
        let readiness = match not_ready {
            None => "effective=READY live=NOT_VERIFIED".to_string(),
            Some((code, detail)) => format!(
                "effective=NOT_READY({code}: {detail}) live=NOT_VERIFIED; fix: b3 hook install --host git --scope project --b3-bin <valid-b3-path>"
            ),
        };
        Ok((
            format!(
                "VERIFY_OK: git (project) ({}) [{readiness}]",
                hooks_dir.display()
            ),
            true,
        ))
    } else {
        Ok((
            format!(
                "VERIFY_MISSING: git (project) [{}] ({})",
                errors.join(", "),
                hooks_dir.display()
            ),
            false,
        ))
    }
}

fn reject_global_git(host: HookHostTarget, scope: HookScope) -> Result<(), B3Error> {
    if host == HookHostTarget::Git && scope == HookScope::Global {
        return Err(err(
            "HOOK_INSTALL_FAIL: git hooks are project-scope only (global scope is not supported)",
        ));
    }
    Ok(())
}

/// Installs B3 native guard hooks for `host` and `scope`.
pub(crate) fn install_hooks(
    host: HookHostTarget,
    scope: HookScope,
    repo_root: Option<&Path>,
    user_home: Option<&Path>,
    b3_bin: Option<&str>,
    dry_run: bool,
    force: bool,
) -> Result<(String, i32), B3Error> {
    reject_global_git(host, scope)?;
    let home = resolve_user_home_checked(user_home)?;
    let bin = resolve_b3_bin_str(b3_bin)?;
    let mut prepared_json = Vec::new();
    let json_hosts = json_hosts_for_target(host);
    if !json_hosts.is_empty() {
        let formatted_bin = format_shell_bin_for_json(&bin)?;
        if strip_literal_b3_executable(&formatted_bin) != Some("") {
            return Err(err(
                "HOOK_INSTALL_FAIL: JSON hooks require a literal executable named b3 or b3.exe",
            ));
        }
        for &jh in json_hosts {
            prepared_json.push(prepare_json_host_install(
                jh,
                scope,
                repo_root,
                &home,
                &formatted_bin,
            )?);
        }
    }
    let prepared_git = if includes_git(host) && scope == HookScope::Project {
        Some(prepare_git_hooks_install(repo_root, &bin, force)?)
    } else {
        None
    };

    // Preflight succeeded for all targets; apply writes now.
    let mut lines = Vec::new();
    for plan in prepared_json {
        lines.push(apply_json_host_install(plan, dry_run)?);
    }
    if includes_git(host) {
        lines.push(match prepared_git {
            Some(git_plan) => apply_git_hooks_install(git_plan, dry_run)?,
            None => "git (global): skipped (project-scope only)".to_string(),
        });
    }
    Ok((lines.join("\n"), 0))
}

/// Uninstalls B3-managed hooks for `host` and `scope` while preserving user hooks and keys.
pub(crate) fn uninstall_hooks(
    host: HookHostTarget,
    scope: HookScope,
    repo_root: Option<&Path>,
    user_home: Option<&Path>,
    dry_run: bool,
) -> Result<(String, i32), B3Error> {
    reject_global_git(host, scope)?;
    let home = resolve_user_home_checked(user_home)?;
    let mut lines: Vec<String> = json_hosts_for_target(host)
        .iter()
        .map(|&jh| uninstall_json_host(jh, scope, repo_root, &home, dry_run))
        .collect::<Result<_, _>>()?;
    if includes_git(host) {
        lines.push(if scope == HookScope::Project {
            uninstall_git_hooks(repo_root, dry_run)?
        } else {
            "git (global): skipped (project-scope only)".to_string()
        });
    }
    Ok((lines.join("\n"), 0))
}

/// Verifies that B3 native guard hooks are installed and valid for `host` and `scope`.
pub(crate) fn verify_hooks(
    host: HookHostTarget,
    scope: HookScope,
    repo_root: Option<&Path>,
    user_home: Option<&Path>,
) -> Result<(String, i32), B3Error> {
    reject_global_git(host, scope)?;
    let home = resolve_user_home_checked(user_home)?;
    let mut lines = Vec::new();
    let mut all_ok = true;
    for &jh in json_hosts_for_target(host) {
        let (msg, ok) = verify_json_host(jh, scope, repo_root, &home)?;
        all_ok &= ok;
        lines.push(msg);
    }
    if includes_git(host) {
        if scope == HookScope::Project {
            let (msg, ok) = verify_git_hooks(repo_root)?;
            all_ok &= ok;
            lines.push(msg);
        } else {
            lines.push("git (global): skipped (project-scope only)".to_string());
        }
    }
    Ok((lines.join("\n"), if all_ok { 0 } else { 1 }))
}

/// Reports effective hook configuration and installation status across project and global scopes.
pub(crate) fn status_hooks(
    repo_root: Option<&Path>,
    user_home: Option<&Path>,
) -> Result<(String, i32), B3Error> {
    let home = resolve_user_home_checked(user_home)?;
    let proj = match repo_root {
        Some(p) if !p.as_os_str().is_empty() => Some(resolve_project_root_dir(Some(p))?),
        _ => std::env::current_dir()
            .ok()
            .map(|p| PathBuf::from(normalize_abs_path_str(&p))),
    };
    let mut pre_warnings = Vec::new();
    let global_pref =
        crate::config::resolve_personal_config_path_with_fallback(Some(&home), &mut pre_warnings);
    let (cfg, warnings) = resolve_hooks_config_from_paths(global_pref.as_deref(), None);

    let mut lines = vec![format!(
        "HOOK_CONFIG: enabled={} mode={}",
        cfg.enabled,
        cfg.mode.as_str()
    )];
    for w in pre_warnings {
        if w.starts_with("HOOK_CONFIG_WARN:") {
            lines.push(w);
        } else {
            lines.push(format!("HOOK_CONFIG_WARN: {w}"));
        }
    }
    lines.extend(warnings);
    if let Some(ref p) = proj {
        for &jh in ALL_JSON_HOSTS {
            lines.push(verify_json_host(jh, HookScope::Project, Some(p), &home)?.0);
        }
        match verify_git_hooks(Some(p)) {
            Ok((msg, _)) => lines.push(msg),
            Err(e) => lines.push(format!("VERIFY_SKIP: git (project) ({})", e.message)),
        }
    }
    for &jh in ALL_JSON_HOSTS {
        lines.push(verify_json_host(jh, HookScope::Global, None, &home)?.0);
    }
    lines.push(format!(
        "HOOK_TELEMETRY: runtime_token_telemetry={HOST_RUNTIME_TOKEN_TELEMETRY}"
    ));
    for &(host, before_compact) in HOST_CAPABILITIES {
        lines.push(format!(
            "HOOK_CAPABILITY: host={host} before_compact={before_compact} runtime_token_telemetry={HOST_RUNTIME_TOKEN_TELEMETRY}"
        ));
    }
    Ok((lines.join("\n"), 0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fs::next_tmp_suffix;
    use crate::json::parse_json;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("b3_hook_inst_{name}_{}", next_tmp_suffix()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn git_ok(dir: &Path, args: &[&str]) {
        let no_env: [(&str, &str); 0] = [];
        assert_eq!(run_git(dir, args, &no_env, None).unwrap().exit_code, 0);
    }
    fn inst(
        h: HookHostTarget,
        s: HookScope,
        r: Option<&Path>,
        home: &Path,
        b: &str,
        f: bool,
    ) -> (String, i32) {
        install_hooks(h, s, r, Some(home), Some(b), false, f).unwrap()
    }
    fn uninst(h: HookHostTarget, s: HookScope, r: Option<&Path>, home: &Path) -> i32 {
        uninstall_hooks(h, s, r, Some(home), false).unwrap().1
    }
    fn ver(h: HookHostTarget, s: HookScope, r: Option<&Path>, home: &Path) -> i32 {
        verify_hooks(h, s, r, Some(home)).unwrap().1
    }

    #[test]
    fn json_hosts_preserve_keys_upgrade_codex_and_antigravity_shapes() {
        let (proj, home) = (temp_dir("json_proj"), temp_dir("json_home"));
        fs::create_dir_all(proj.join(".claude")).unwrap();
        let claude_path = proj.join(".claude/settings.json");
        let existing_claude = r#"{"model":"claude-sonnet","hooks":{"PreToolUse":[{"matcher":"Bash","hooks":[{"type":"command","command":"echo user"}]}]}}"#;
        fs::write(&claude_path, existing_claude).unwrap();

        let bin = if cfg!(windows) {
            r"C:\Program Files\B3\b3.exe"
        } else {
            "/opt/B3 Tools/José/b3"
        };
        for host in [
            HookHostTarget::Cursor,
            HookHostTarget::Claude,
            HookHostTarget::Codex,
            HookHostTarget::Antigravity,
        ] {
            assert_eq!(
                inst(host, HookScope::Project, Some(&proj), &home, bin, false).1,
                0
            );
            assert_eq!(ver(host, HookScope::Project, Some(&proj), &home), 0);
        }
        assert_eq!(
            fs::read_to_string(backup_path_for(&claude_path)).unwrap(),
            existing_claude
        );
        assert!(inst(
            HookHostTarget::Claude,
            HookScope::Project,
            Some(&proj),
            &home,
            bin,
            false
        )
        .0
        .contains("unchanged"));

        // Codex uses top-level "hooks" map for install and uninstall
        let codex_path = proj.join(".codex/hooks.json");
        let codex_json = parse_json(&fs::read_to_string(&codex_path).unwrap()).unwrap();
        assert!(
            codex_json.get("PreToolUse").is_none()
                && codex_json
                    .get("hooks")
                    .and_then(|h| h.get("PreToolUse"))
                    .is_some()
                && codex_json
                    .get("hooks")
                    .and_then(|h| h.get("Stop"))
                    .is_some()
        );
        fs::write(
            &codex_path,
            r#"{"model":"gpt-5","hooks":{"Stop":[{"hooks":[{"type":"command","command":"b3 hook run --host codex --event Stop"}]}]}}"#,
        )
        .unwrap();
        assert_eq!(
            inst(
                HookHostTarget::Codex,
                HookScope::Project,
                Some(&proj),
                &home,
                "b3",
                false
            )
            .1,
            0
        );
        assert_eq!(
            ver(
                HookHostTarget::Codex,
                HookScope::Project,
                Some(&proj),
                &home
            ),
            0
        );
        assert_eq!(
            uninst(
                HookHostTarget::Codex,
                HookScope::Project,
                Some(&proj),
                &home
            ),
            0
        );
        let codex_after = parse_json(&fs::read_to_string(&codex_path).unwrap()).unwrap();
        assert_eq!(
            codex_after.get("model").and_then(JsonValue::as_str),
            Some("gpt-5")
        );
        assert!(codex_after.get("hooks").is_none());

        // Antigravity: grouped PreToolUse/PostToolUse + TypedFlat Stop; updates TypedFlat in-place & uninstalls cleanly
        let agy_path = proj.join(".agents/hooks.json");
        let agy_guard = parse_json(&fs::read_to_string(&agy_path).unwrap())
            .unwrap()
            .get("b3-native-guard")
            .unwrap()
            .clone();
        assert!(agy_guard.get("PreToolUse").unwrap().as_array().unwrap()[0]
            .get("hooks")
            .is_some());
        let stop0 = &agy_guard.get("Stop").unwrap().as_array().unwrap()[0];
        assert_eq!(
            stop0.get("type").and_then(JsonValue::as_str),
            Some("command")
        );
        assert!(stop0.get("hooks").is_none() && stop0.get("matcher").is_none());

        assert!(inst(
            HookHostTarget::Antigravity,
            HookScope::Project,
            Some(&proj),
            &home,
            bin,
            false
        )
        .0
        .contains("unchanged"));
        assert_eq!(
            inst(
                HookHostTarget::Antigravity,
                HookScope::Project,
                Some(&proj),
                &home,
                "b3",
                false
            )
            .1,
            0
        );
        assert_eq!(
            ver(
                HookHostTarget::Antigravity,
                HookScope::Project,
                Some(&proj),
                &home
            ),
            0
        );
        let agy_updated = parse_json(&fs::read_to_string(&agy_path).unwrap()).unwrap();
        let stop_arr = agy_updated
            .get("b3-native-guard")
            .unwrap()
            .get("Stop")
            .unwrap()
            .as_array()
            .unwrap();
        assert_eq!(stop_arr.len(), 1);
        assert_eq!(
            stop_arr[0].get("command").and_then(JsonValue::as_str),
            Some("b3 hook run --host antigravity --event Stop")
        );
        assert_eq!(
            uninst(
                HookHostTarget::Antigravity,
                HookScope::Project,
                Some(&proj),
                &home
            ),
            0
        );
        let agy_after = parse_json(&fs::read_to_string(&agy_path).unwrap()).unwrap();
        assert!(agy_after.get("b3-native-guard").is_none());

        // Global Antigravity -> ~/.gemini/config/hooks.json; uninstall Claude keeps user hook
        assert_eq!(
            inst(
                HookHostTarget::Antigravity,
                HookScope::Global,
                None,
                &home,
                "b3",
                false
            )
            .1,
            0
        );
        assert!(home.join(".gemini/config/hooks.json").is_file());
        assert_eq!(
            uninst(
                HookHostTarget::Claude,
                HookScope::Project,
                Some(&proj),
                &home
            ),
            0
        );
        let claude_after = parse_json(&fs::read_to_string(&claude_path).unwrap()).unwrap();
        assert_eq!(
            claude_after
                .get("hooks")
                .unwrap()
                .get("PreToolUse")
                .unwrap()
                .as_array()
                .unwrap()
                .len(),
            1
        );
        let _ = (fs::remove_dir_all(&proj), fs::remove_dir_all(&home));
    }

    #[test]
    fn git_hooks_shim_v3_preserves_perms_and_forwards_stdin_and_args() {
        let (repo, home) = (temp_dir("git_hooks"), temp_dir("git_home"));
        git_ok(&repo, &["init"]);
        assert!(install_hooks(
            HookHostTarget::Git,
            HookScope::Global,
            Some(&repo),
            Some(&home),
            Some("b3"),
            false,
            false
        )
        .is_err());

        git_ok(&repo, &["config", "core.hooksPath", ".githooks"]);
        let hooks_dir = repo.join(".githooks");
        fs::create_dir_all(&hooks_dir).unwrap();
        let precommit_path = hooks_dir.join("pre-commit");
        fs::write(&precommit_path, "#!/bin/sh\necho user\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&precommit_path, fs::Permissions::from_mode(0o644)).unwrap();
        }
        fs::write(
            hooks_dir.join("pre-merge-commit"),
            "#!/bin/sh\n# b3-native-guard-hook v1 (pre-merge-commit)\n",
        )
        .unwrap();

        assert_eq!(
            inst(
                HookHostTarget::Git,
                HookScope::Project,
                Some(&repo),
                &home,
                "b3",
                false
            )
            .1,
            0
        );
        let backup_path = hooks_dir.join("pre-commit.b3-user");
        assert_eq!(
            fs::read_to_string(&backup_path).unwrap(),
            "#!/bin/sh\necho user\n"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&backup_path).unwrap().permissions().mode() & 0o777,
                0o644
            );
        }

        let shim = fs::read_to_string(&precommit_path).unwrap();
        assert!(
            !shim.contains('\r')
                && shim.contains("# b3-native-guard-hook v3 (pre-commit)")
                && !shim.contains("sh \"$USER_HOOK\"")
                && !shim.contains("STDIN_DATA")
                && !shim.contains("printf")
        );
        assert!(shim.contains("\"$B3_BIN\" hook run --host git --event pre-commit --repo-root \"$REPO_ROOT\" -- \"$@\" </dev/null"));
        assert!(shim.contains("env B3_HOOK_ACTIVE=1 \"$USER_HOOK\" \"$@\""));
        assert!(fs::read_to_string(hooks_dir.join("pre-merge-commit"))
            .unwrap()
            .contains("v3 (pre-merge-commit)"));

        let prepush_shim = fs::read_to_string(hooks_dir.join("pre-push")).unwrap();
        assert!(
            !prepush_shim.contains('\r')
                && prepush_shim.contains("# b3-native-guard-hook v3 (pre-push)")
                && !prepush_shim.contains("STDIN_DATA")
                && !prepush_shim.contains("printf")
        );
        assert!(prepush_shim.contains(
            "TMP_STDIN=\"$(mktemp \"${TMP_DIR%/}/b3-pre-push-stdin.XXXXXX\")\" || exit 1"
        ));
        assert!(prepush_shim.contains("cat > \"$TMP_STDIN\" || exit 1"));
        assert!(prepush_shim.contains("\"$B3_BIN\" hook run --host git --event pre-push --repo-root \"$REPO_ROOT\" -- \"$@\" < \"$TMP_STDIN\""));
        assert!(
            prepush_shim.contains("env B3_HOOK_ACTIVE=1 \"$USER_HOOK\" \"$@\" < \"$TMP_STDIN\"")
        );

        // Uninstall restores original .b3-user with 0o644 perms
        assert_eq!(
            uninst(HookHostTarget::Git, HookScope::Project, Some(&repo), &home),
            0
        );
        assert!(
            !backup_path.exists()
                && fs::read_to_string(&precommit_path).unwrap() == "#!/bin/sh\necho user\n"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&precommit_path).unwrap().permissions().mode() & 0o777,
                0o644
            );
        }

        // Re-install, then overwrite with a conflicting hook (0o644): non-force fails, --force backs up and uninstall restores 0o644
        assert_eq!(
            inst(
                HookHostTarget::Git,
                HookScope::Project,
                Some(&repo),
                &home,
                "b3",
                false
            )
            .1,
            0
        );
        fs::write(&precommit_path, "#!/bin/sh\necho diff\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&precommit_path, fs::Permissions::from_mode(0o644)).unwrap();
        }
        assert!(install_hooks(
            HookHostTarget::Git,
            HookScope::Project,
            Some(&repo),
            Some(&home),
            Some("b3"),
            false,
            false
        )
        .is_err());
        assert_eq!(
            inst(
                HookHostTarget::Git,
                HookScope::Project,
                Some(&repo),
                &home,
                "b3",
                true
            )
            .1,
            0
        );
        assert_eq!(
            uninst(HookHostTarget::Git, HookScope::Project, Some(&repo), &home),
            0
        );
        assert!(
            !backup_path.exists()
                && fs::read_to_string(&precommit_path).unwrap() == "#!/bin/sh\necho diff\n"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&precommit_path).unwrap().permissions().mode() & 0o777,
                0o644
            );
        }
        let _ = (fs::remove_dir_all(&repo), fs::remove_dir_all(&home));
    }

    #[test]
    fn worktree_common_dir_and_is_b3_managed_command() {
        assert!(is_b3_managed_command(
            r#""C:/Program Files/b3.exe" hook run --host cursor"#
        ));
        assert!(is_b3_managed_command("b3 hook run") && !is_b3_managed_command("echo user-hook"));
        assert!(!is_b3_managed_command("true # b3 hook run"));
        assert!(!is_b3_managed_command("echo b3 hook run"));
        assert!(format_shell_bin_for_json("/opt/b3*test[1]")
            .unwrap()
            .starts_with('"'));
        for bad in ["b3\nrm -rf", "b3\recho", "b3\0"] {
            assert!(
                format_shell_bin_for_json(bad).is_err(),
                "must reject control chars in b3_bin: {bad:?}"
            );
        }
        if cfg!(windows) {
            for bad_win in [
                r"C:\bin\%PATH%\b3.exe",
                r#"C:\bin\x" & calc #\b3.exe"#,
                r"C:\bin\!COMSPEC!\b3.exe",
            ] {
                assert!(
                    format_shell_bin_for_json(bad_win).is_err(),
                    "must reject unsafe Windows b3_bin: {bad_win:?}"
                );
                assert!(
                    resolve_b3_bin_str(Some(bad_win)).is_err(),
                    "must reject unsafe Windows b3_bin: {bad_win:?}"
                );
            }
        }

        let base = temp_dir("wt_José");
        let (main_repo, wt_repo, home) = (
            base.join("main repo"),
            base.join("wt repo"),
            base.join("home"),
        );
        fs::create_dir_all(&main_repo).unwrap();
        fs::create_dir_all(&home).unwrap();
        git_ok(&main_repo, &["init"]);
        git_ok(&main_repo, &["config", "user.email", "t@example.com"]);
        git_ok(&main_repo, &["config", "user.name", "Test"]);
        fs::write(main_repo.join("README.md"), "hi\n").unwrap();
        git_ok(&main_repo, &["add", "README.md"]);
        git_ok(&main_repo, &["commit", "-m", "init"]);
        git_ok(
            &main_repo,
            &["worktree", "add", "-b", "feat", &wt_repo.to_string_lossy()],
        );

        assert_eq!(
            inst(
                HookHostTarget::All,
                HookScope::Project,
                Some(&wt_repo),
                &home,
                "b3",
                false
            )
            .1,
            0
        );
        assert!(main_repo.join(".git/hooks/pre-push").is_file());
        assert_eq!(
            ver(
                HookHostTarget::All,
                HookScope::Project,
                Some(&wt_repo),
                &home
            ),
            0
        );
        assert_eq!(
            inst(
                HookHostTarget::All,
                HookScope::Global,
                None,
                &home,
                "b3",
                false
            )
            .1,
            0
        );
        assert_eq!(status_hooks(Some(&wt_repo), Some(&home)).unwrap().1, 0);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn parse_batched_git_dirs_validates_two_lines_and_fails_closed_on_newlines() {
        assert_eq!(
            parse_batched_git_dirs(b"/tmp/wt\n/tmp/wt/.git\n").unwrap(),
            ("/tmp/wt".to_string(), "/tmp/wt/.git".to_string())
        );
        assert_eq!(
            parse_batched_git_dirs(b"C:/wt repo\r\nC:/wt repo/.git\r\n").unwrap(),
            ("C:/wt repo".to_string(), "C:/wt repo/.git".to_string())
        );
        // Trailing space in directory name must not be stripped by .trim().
        assert_eq!(
            parse_batched_git_dirs(b"/tmp/wt \n/tmp/git \n").unwrap(),
            ("/tmp/wt ".to_string(), "/tmp/git ".to_string())
        );
        // Separate Git directory or toplevel containing a newline splits into >2 lines -> reject.
        assert!(parse_batched_git_dirs(b"/tmp/wt\n/tmp/sep\ngitdir\n").is_err());
        assert!(parse_batched_git_dirs(b"/tmp/wt\ndir\n/tmp/wt/.git\n").is_err());
        assert!(parse_batched_git_dirs(b"/tmp/wt\n.git\n\n").is_err());
        // Single-line, empty, non-UTF-8, or control characters -> reject.
        assert!(parse_batched_git_dirs(b"/tmp/wt\n").is_err());
        assert!(parse_batched_git_dirs(b"/tmp/wt\n\n").is_err());
        assert!(parse_batched_git_dirs(b"/tmp/wt\rbad\n.git\n").is_err());
        assert!(parse_batched_git_dirs(b"\xff\n.git\n").is_err());

        assert_eq!(
            resolve_unresolved_path_exact(Path::new("/tmp/wt "), "hooks "),
            PathBuf::from("/tmp/wt /hooks ")
        );

        let base = temp_dir("blank_hookspath");
        let repo = base.join("repo");
        fs::create_dir_all(&repo).unwrap();
        git_ok(&repo, &["init"]);
        git_ok(&repo, &["config", "--local", "core.hooksPath", "   "]);
        assert!(resolve_git_hooks_dir(&repo).is_err());
        let _ = fs::remove_dir_all(&base);
    }

    #[cfg(unix)]
    #[test]
    fn resolve_git_hooks_dir_rejects_separate_git_dir_with_newline() {
        let base = temp_dir("sep_nl_gitdir");
        let wt = base.join("wt");
        let sep_dir = base.join("sep\ngitdir");
        fs::create_dir_all(&wt).unwrap();
        let sep_str = sep_dir.to_string_lossy().into_owned();
        let wt_str = wt.to_string_lossy().into_owned();
        git_ok(&base, &["init", "--separate-git-dir", &sep_str, &wt_str]);

        let err = resolve_git_hooks_dir(&wt).unwrap_err();
        assert!(
            err.message.contains("HOOK_INSTALL_FAIL"),
            "expected fail-closed HOOK_INSTALL_FAIL, got: {}",
            err.message
        );
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn sec04_and_bug01_unc_rejection_and_non_utf8_uninstall() {
        assert!(resolve_project_root_dir(Some(Path::new(r"\\server\share\repo"))).is_err());
        assert!(parse_batched_git_dirs(b"\\\\server\\share\\wt\n.git\n").is_err());
        assert!(parse_batched_git_dirs(b"/tmp/wt\n\\\\server\\share\\.git\n").is_err());

        let base = temp_dir("non_utf8_hook");
        let repo = base.join("repo");
        fs::create_dir_all(&repo).unwrap();
        git_ok(&repo, &["init"]);
        let hooks_dir = repo.join(".git/hooks");
        fs::create_dir_all(&hooks_dir).unwrap();
        fs::write(hooks_dir.join("pre-commit"), b"#!/bin/sh\n\xff\xfe\n").unwrap();
        let res = uninstall_git_hooks(Some(&repo), false).unwrap();
        assert!(res.contains("pre-commit=skipped(unmanaged)"), "{res}");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn claude_registers_precompact_and_status_reports_capability_matrix() {
        let (proj, home) = (temp_dir("cap_proj"), temp_dir("cap_home"));

        let (status_out, status_code) = status_hooks(Some(&proj), Some(&home)).unwrap();
        assert_eq!(status_code, 0);
        assert!(status_out.contains("HOOK_CONFIG: enabled="));
        assert!(status_out.contains("HOOK_TELEMETRY: runtime_token_telemetry=UNKNOWN(host_owned)"));
        for expected in [
            "HOOK_CAPABILITY: host=cursor before_compact=unsupported runtime_token_telemetry=UNKNOWN(host_owned)",
            "HOOK_CAPABILITY: host=claude before_compact=PreCompact(advisory_checkpoint) runtime_token_telemetry=UNKNOWN(host_owned)",
            "HOOK_CAPABILITY: host=codex before_compact=unsupported runtime_token_telemetry=UNKNOWN(host_owned)",
            "HOOK_CAPABILITY: host=antigravity before_compact=unsupported runtime_token_telemetry=UNKNOWN(host_owned)",
            "HOOK_CAPABILITY: host=git before_compact=unsupported runtime_token_telemetry=UNKNOWN(host_owned)",
        ] {
            assert!(
                status_out.contains(expected),
                "missing `{expected}` in:\n{status_out}"
            );
        }
        assert!(!proj.join(".claude").exists());
        assert!(!proj.join(".b3").exists());
        assert!(!home.join(".claude").exists());

        for host in [
            HookHostTarget::Cursor,
            HookHostTarget::Claude,
            HookHostTarget::Codex,
            HookHostTarget::Antigravity,
        ] {
            assert_eq!(
                inst(host, HookScope::Project, Some(&proj), &home, "b3", false).1,
                0
            );
            assert_eq!(ver(host, HookScope::Project, Some(&proj), &home), 0);
        }

        let claude_json =
            parse_json(&fs::read_to_string(proj.join(".claude/settings.json")).unwrap()).unwrap();
        assert!(claude_json
            .get("hooks")
            .and_then(|h| h.get("PreCompact"))
            .is_some());

        let cursor_raw = fs::read_to_string(proj.join(".cursor/hooks.json")).unwrap();
        let codex_raw = fs::read_to_string(proj.join(".codex/hooks.json")).unwrap();
        let agy_raw = fs::read_to_string(proj.join(".agents/hooks.json")).unwrap();
        for raw in [&cursor_raw, &codex_raw, &agy_raw] {
            assert!(!raw.contains("Compact") && !raw.contains("compact"));
        }

        assert_eq!(
            uninst(
                HookHostTarget::Claude,
                HookScope::Project,
                Some(&proj),
                &home
            ),
            0
        );
        let claude_after =
            parse_json(&fs::read_to_string(proj.join(".claude/settings.json")).unwrap()).unwrap();
        assert!(claude_after.get("hooks").is_none());

        let _ = (fs::remove_dir_all(&proj), fs::remove_dir_all(&home));
    }

    #[test]
    fn ia22_hook_install_preflight_prevents_partial_mutation_on_conflict() {
        let (proj, home) = (temp_dir("ia22_proj"), temp_dir("ia22_home"));
        git_ok(&proj, &["init", "-q"]);
        let hooks_dir = proj.join(".git/hooks");
        fs::create_dir_all(&hooks_dir).unwrap();

        // Seed user pre-commit and a conflicting pre-push + pre-push.b3-user backup.
        let pc_orig = "#!/bin/sh\necho user-pre-commit\n";
        let pp_orig = "#!/bin/sh\necho user-pre-push-v2\n";
        let pp_bak_orig = "#!/bin/sh\necho user-pre-push-v1\n";
        fs::write(hooks_dir.join("pre-commit"), pc_orig).unwrap();
        fs::write(hooks_dir.join("pre-push"), pp_orig).unwrap();
        fs::write(hooks_dir.join("pre-push.b3-user"), pp_bak_orig).unwrap();

        // 1. Git-only install without --force must fail preflight and leave pre-commit untouched.
        let err_git = install_hooks(
            HookHostTarget::Git,
            HookScope::Project,
            Some(&proj),
            Some(&home),
            Some("b3"),
            false,
            false,
        )
        .expect_err("pre-push backup conflict must fail preflight");
        assert!(
            err_git
                .message
                .contains("existing user hook backup differs"),
            "{}",
            err_git.message
        );
        assert_eq!(
            fs::read_to_string(hooks_dir.join("pre-commit")).unwrap(),
            pc_orig,
            "pre-commit must remain untouched when pre-push fails preflight"
        );
        assert!(
            !hooks_dir.join("pre-commit.b3-user").exists(),
            "pre-commit backup must not be created on preflight failure"
        );

        // 2. `--host all` install without --force must fail preflight BEFORE writing any JSON host configs.
        let err_all = install_hooks(
            HookHostTarget::All,
            HookScope::Project,
            Some(&proj),
            Some(&home),
            Some("b3"),
            false,
            false,
        )
        .expect_err("pre-push conflict must fail --host all preflight");
        assert!(
            err_all
                .message
                .contains("existing user hook backup differs"),
            "{}",
            err_all.message
        );
        for cfg_rel in [
            ".cursor/hooks.json",
            ".claude/settings.json",
            ".codex/hooks.json",
            ".agents/hooks.json",
        ] {
            assert!(
                !proj.join(cfg_rel).exists(),
                "{cfg_rel} must not be created when git hook preflight fails"
            );
        }
        assert_eq!(
            fs::read_to_string(hooks_dir.join("pre-commit")).unwrap(),
            pc_orig
        );

        // 3. Re-running `--host all --force` succeeds cleanly and installs all hosts + git hooks.
        let (_, code) = install_hooks(
            HookHostTarget::All,
            HookScope::Project,
            Some(&proj),
            Some(&home),
            Some("b3"),
            false,
            true,
        )
        .unwrap();
        assert_eq!(code, 0);
        assert_eq!(
            ver(HookHostTarget::All, HookScope::Project, Some(&proj), &home),
            0
        );
        assert_eq!(
            fs::read_to_string(hooks_dir.join("pre-commit.b3-user")).unwrap(),
            pc_orig
        );
        assert_eq!(
            fs::read_to_string(hooks_dir.join("pre-push.b3-user")).unwrap(),
            pp_orig
        );

        let _ = (fs::remove_dir_all(&proj), fs::remove_dir_all(&home));
    }

    #[test]
    fn phase_l_f02_preflight_rejects_dir_backup_and_file_hooks_ancestor() {
        // 1. Directory at a later JSON host's .b3-backup must fail preflight (and dry-run)
        //    before mutating earlier JSON hosts on `--host all`.
        let (proj, home) = (temp_dir("f02_bak_proj"), temp_dir("f02_bak_home"));
        git_ok(&proj, &["init", "-q"]);
        let claude_dir = proj.join(".claude");
        fs::create_dir_all(&claude_dir).unwrap();
        fs::write(claude_dir.join("settings.json"), "{}\n").unwrap();
        fs::create_dir_all(claude_dir.join("settings.json.b3-backup")).unwrap();

        for dry_run in [true, false] {
            let err_bak = install_hooks(
                HookHostTarget::All,
                HookScope::Project,
                Some(&proj),
                Some(&home),
                Some("b3"),
                dry_run,
                false,
            )
            .expect_err("directory .b3-backup must fail preflight");
            assert!(
                err_bak.message.contains("hook config backup")
                    || err_bak.message.contains("not a regular file"),
                "dry_run={dry_run}: {}",
                err_bak.message
            );
            assert!(
                !proj.join(".cursor/hooks.json").exists(),
                "cursor config must not be created when claude backup preflight fails"
            );
        }

        // 2. Non-directory regular file in local core.hooksPath ancestor must fail preflight
        //    before mutating any JSON host config on `--host all`.
        let (proj2, home2) = (temp_dir("f02_anc_proj"), temp_dir("f02_anc_home"));
        git_ok(&proj2, &["init", "-q"]);
        fs::write(proj2.join("hooks-blocker"), "not a dir\n").unwrap();
        git_ok(
            &proj2,
            &["config", "--local", "core.hooksPath", "hooks-blocker/sub"],
        );

        let err_anc = install_hooks(
            HookHostTarget::All,
            HookScope::Project,
            Some(&proj2),
            Some(&home2),
            Some("b3"),
            false,
            false,
        )
        .expect_err("regular file in core.hooksPath ancestor must fail preflight");
        assert!(
            err_anc.message.contains("hooks ancestor path")
                || err_anc.message.contains("not a directory"),
            "{}",
            err_anc.message
        );
        assert!(
            !proj2.join(".cursor/hooks.json").exists(),
            "cursor config must not be created when git hooks ancestor preflight fails"
        );

        let _ = (
            fs::remove_dir_all(&proj),
            fs::remove_dir_all(&home),
            fs::remove_dir_all(&proj2),
            fs::remove_dir_all(&home2),
        );
    }
}
