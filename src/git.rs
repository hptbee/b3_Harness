use std::collections::HashSet;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use crate::error::{fail, B3Error};
use crate::fs::{
    find_reparse_in_path_hierarchy, has_control_chars, has_reparse_in_path_steps,
    is_reparse_or_symlink, is_reparse_or_symlink_meta, is_unc_or_network_path, next_tmp_suffix,
    normalize_path_value, resolve_unresolved_path, test_checkpoint_path, test_path_match,
    test_secret_path,
};
use crate::process::{run_command, CmdOutput};

static GIT_BIN: OnceLock<OsString> = OnceLock::new();

/// Resolves the canonical `git` executable path cleanly across platforms.
pub fn git_program() -> &'static OsStr {
    GIT_BIN
        .get_or_init(|| {
            #[cfg(windows)]
            {
                if let Some(cmd_git) = find_windows_cmd_git() {
                    return cmd_git.into_os_string();
                }
            }
            OsString::from("git")
        })
        .as_os_str()
}

#[cfg(windows)]
fn find_windows_cmd_git() -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join("git.exe");
        if candidate.is_file() {
            let lower = candidate
                .to_string_lossy()
                .to_ascii_lowercase()
                .replace('\\', "/");
            if lower.ends_with("/mingw64/bin/git.exe") || lower.ends_with("/mingw32/bin/git.exe") {
                if let Some(cmd_wrap) = candidate
                    .parent()
                    .and_then(|p| p.parent())
                    .and_then(|p| p.parent())
                    .map(|p| p.join("cmd").join("git.exe"))
                {
                    if cmd_wrap.is_file() {
                        return Some(cmd_wrap);
                    }
                }
            }
            return Some(candidate);
        }
        // C7: Never return `.cmd` / `.bat` shims (which invoke cmd.exe and risk metacharacter
        // injection); continue scanning PATH strictly for `git.exe`.
    }
    None
}

/// Parsing mode for NUL-delimited (`-z`) Git commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GitZMode {
    Names,
    NameStatus,
    Status,
    LsTreeFull,
    LsFilesStage,
}

fn run_git_inner<S, K, V>(
    root: &Path,
    git_args: &[S],
    extra_env: &[(K, V)],
    stdin_bytes: Option<&[u8]>,
    allow_pathspec_magic: bool,
) -> Result<CmdOutput, B3Error>
where
    S: AsRef<OsStr>,
    K: AsRef<OsStr>,
    V: AsRef<OsStr>,
{
    let mut use_lit_ps = !allow_pathspec_magic;
    if use_lit_ps {
        let mut skip_next = false;
        for arg in git_args {
            if skip_next {
                skip_next = false;
                continue;
            }
            let s = arg.as_ref().to_string_lossy();
            if s == "--" {
                break;
            }
            if matches!(
                s.as_ref(),
                "-c" | "-C" | "--git-dir" | "--work-tree" | "--namespace" | "--exec-path"
            ) {
                skip_next = true;
                continue;
            }
            if s.starts_with('-') {
                continue;
            }
            // Only the git subcommand token disables `--literal-pathspecs`.
            if s == "grep" {
                use_lit_ps = false;
            }
            break;
        }
    }

    let mut all_args: Vec<OsString> = Vec::with_capacity(git_args.len() + 14);
    if use_lit_ps {
        all_args.push(OsString::from("--literal-pathspecs"));
    } else if allow_pathspec_magic {
        all_args.push(OsString::from("--no-literal-pathspecs"));
    }
    all_args.push(OsString::from("-C"));
    all_args.push(root.as_os_str().to_os_string());
    for cfg_arg in [
        "-c",
        "core.quotepath=false",
        "-c",
        "diff.noprefix=false",
        "-c",
        "diff.mnemonicPrefix=false",
        "-c",
        "diff.srcPrefix=a/",
        "-c",
        "diff.dstPrefix=b/",
    ] {
        all_args.push(OsString::from(cfg_arg));
    }
    for arg in git_args {
        all_args.push(arg.as_ref().to_os_string());
    }

    run_command(
        git_program(),
        &all_args,
        None,
        extra_env,
        &[
            "MSYS2_ARG_CONV_EXCL",
            "GIT_LITERAL_PATHSPECS",
            "GIT_NOGLOB_PATHSPECS",
            "GIT_GLOB_PATHSPECS",
            "GIT_ICASE_PATHSPECS",
        ],
        stdin_bytes,
    )
}

/// Executes Git with canonical non-interpolating flags (`--literal-pathspecs`,
/// `-C <root>`, `core.quotepath=false`, consistent diff prefixes).
pub fn run_git<S, K, V>(
    root: &Path,
    git_args: &[S],
    extra_env: &[(K, V)],
    stdin_bytes: Option<&[u8]>,
) -> Result<CmdOutput, B3Error>
where
    S: AsRef<OsStr>,
    K: AsRef<OsStr>,
    V: AsRef<OsStr>,
{
    run_git_inner(root, git_args, extra_env, stdin_bytes, false)
}

/// Executes Git allowing explicit pathspec magic (callers must wrap user paths with `:(literal)`).
pub fn run_git_pathspecs<S, K, V>(
    root: &Path,
    git_args: &[S],
    extra_env: &[(K, V)],
    stdin_bytes: Option<&[u8]>,
) -> Result<CmdOutput, B3Error>
where
    S: AsRef<OsStr>,
    K: AsRef<OsStr>,
    V: AsRef<OsStr>,
{
    run_git_inner(root, git_args, extra_env, stdin_bytes, true)
}

pub fn git_err_detail(out: &CmdOutput) -> String {
    let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if !err.is_empty() {
        err
    } else {
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }
}

/// Validates a Git revision (`commit`, `tree`, `object`, ...) and resolves its SHA.
pub fn assert_valid_git_rev(
    root: &Path,
    rev: &str,
    kind: &str,
    fail_prefix: &str,
    option_name: &str,
) -> Result<String, B3Error> {
    if rev.is_empty() || rev.starts_with('-') {
        return Err(fail(
            format!("{fail_prefix}: invalid {option_name} '{rev}'"),
            1,
        ));
    }
    let spec = format!("{rev}^{{{kind}}}");
    let no_env: [(&str, &str); 0] = [];
    let res = run_git(
        root,
        &["rev-parse", "--verify", "--quiet", &spec],
        &no_env,
        None,
    )?;
    let sha = String::from_utf8_lossy(&res.stdout).trim().to_string();
    if res.exit_code != 0 || sha.is_empty() {
        return Err(fail(
            format!("{fail_prefix}: invalid {option_name} '{rev}'"),
            1,
        ));
    }
    Ok(sha)
}

/// Resolves `rev^{commit}` via `git rev-parse --verify --quiet`, returning `Ok(None)` if missing.
pub fn try_rev_parse_commit(root: &Path, rev: &str) -> Result<Option<String>, B3Error> {
    if rev.is_empty() || rev.starts_with('-') {
        return Ok(None);
    }
    let spec = format!("{rev}^{{commit}}");
    let no_env: [(&str, &str); 0] = [];
    let res = run_git(
        root,
        &["rev-parse", "--verify", "--quiet", &spec],
        &no_env,
        None,
    )?;
    if res.exit_code != 0 {
        return Ok(None);
    }
    let sha = String::from_utf8_lossy(&res.stdout).trim().to_string();
    if is_hex40(&sha) {
        Ok(Some(sha))
    } else {
        Ok(None)
    }
}

/// Result of parsing `git diff --name-status -z` in one pass.
pub(crate) struct NameStatusZ {
    pub all: Vec<String>,
    pub non_deleted: Vec<String>,
    pub deleted: Vec<String>,
}

/// Validates literal repo-relative Git paths returned by `-z` queries.
pub fn test_valid_literal_git_path(path_val: &str) -> bool {
    if path_val.is_empty() || has_control_chars(path_val) || path_val.starts_with('/') {
        return false;
    }
    for seg in path_val.split('/') {
        if seg.is_empty() || seg == "." || seg == ".." {
            return false;
        }
    }
    true
}

/// Runs a NUL-delimited (`-z`) Git command and extracts deduplicated literal paths.
/// Fails closed on Git command failure, malformed records, non-UTF-8 bytes, or
/// unsafe literal path components.
pub fn run_git_paths_z<S, K, V>(
    root: &Path,
    git_args: &[S],
    mode: GitZMode,
    fail_prefix: &str,
    extra_env: &[(K, V)],
) -> Result<Vec<String>, B3Error>
where
    S: AsRef<OsStr>,
    K: AsRef<OsStr>,
    V: AsRef<OsStr>,
{
    run_git_paths_z_inner(root, git_args, mode, fail_prefix, extra_env, false)
}

/// Runs a NUL-delimited (`-z`) Git command with explicit pathspec magic allowed.
pub fn run_git_pathspecs_z<S, K, V>(
    root: &Path,
    git_args: &[S],
    mode: GitZMode,
    fail_prefix: &str,
    extra_env: &[(K, V)],
) -> Result<Vec<String>, B3Error>
where
    S: AsRef<OsStr>,
    K: AsRef<OsStr>,
    V: AsRef<OsStr>,
{
    run_git_paths_z_inner(root, git_args, mode, fail_prefix, extra_env, true)
}

/// Shared parser for NUL-delimited `git ... --name-status -z` tokens.
fn for_each_name_status_z(
    toks: &[String],
    fail_prefix: &str,
    mut on_path: impl FnMut(&str, bool) -> Result<(), B3Error>,
) -> Result<(), B3Error> {
    let mut i = 0;
    while i < toks.len() {
        let st = &toks[i];
        i += 1;
        if st.is_empty() || has_control_chars(st) || i >= toks.len() {
            return Err(fail(
                format!("{fail_prefix}: git_parser_failed(name-status)"),
                1,
            ));
        }
        let is_del = st.starts_with('D');
        let mut emit = |raw: &str| -> Result<(), B3Error> {
            let p_val = raw
                .strip_suffix('/')
                .filter(|_| raw.len() > 1)
                .unwrap_or(raw);
            if !test_valid_literal_git_path(p_val) {
                return Err(fail(
                    format!("{fail_prefix}: unsupported_literal_git_path"),
                    1,
                ));
            }
            on_path(p_val, is_del)
        };
        emit(&toks[i])?;
        i += 1;
        if st.starts_with('R') || st.starts_with('C') {
            if i >= toks.len() {
                return Err(fail(
                    format!("{fail_prefix}: git_parser_failed(name-status-rename)"),
                    1,
                ));
            }
            emit(&toks[i])?;
            i += 1;
        }
    }
    Ok(())
}

/// Runs a NUL-delimited (`-z`) Git command with `--name-status` and splits paths into
/// all, non-deleted, and deleted lists in one pass.
pub(crate) fn run_git_name_status_z<S, K, V>(
    root: &Path,
    git_args: &[S],
    fail_prefix: &str,
    extra_env: &[(K, V)],
) -> Result<NameStatusZ, B3Error>
where
    S: AsRef<OsStr>,
    K: AsRef<OsStr>,
    V: AsRef<OsStr>,
{
    let toks = run_git_z_tokens(root, git_args, fail_prefix, extra_env, false)?;
    let mut all = Vec::new();
    let mut non_deleted = Vec::new();
    let mut deleted = Vec::new();
    let mut seen_all = HashSet::new();
    let mut seen_non_del = HashSet::new();
    let mut seen_del = HashSet::new();

    for_each_name_status_z(&toks, fail_prefix, |p_val, is_del| {
        if seen_all.insert(p_val.to_string()) {
            all.push(p_val.to_string());
        }
        if is_del {
            if seen_del.insert(p_val.to_string()) {
                deleted.push(p_val.to_string());
            }
        } else if seen_non_del.insert(p_val.to_string()) {
            non_deleted.push(p_val.to_string());
        }
        Ok(())
    })?;
    Ok(NameStatusZ {
        all,
        non_deleted,
        deleted,
    })
}

fn run_git_z_tokens<S, K, V>(
    root: &Path,
    git_args: &[S],
    fail_prefix: &str,
    extra_env: &[(K, V)],
    allow_pathspec_magic: bool,
) -> Result<Vec<String>, B3Error>
where
    S: AsRef<OsStr>,
    K: AsRef<OsStr>,
    V: AsRef<OsStr>,
{
    let res = run_git_inner(root, git_args, extra_env, None, allow_pathspec_magic)?;
    if res.exit_code != 0 {
        let joined: Vec<String> = git_args
            .iter()
            .map(|a| a.as_ref().to_string_lossy().into_owned())
            .collect();
        return Err(fail(
            format!(
                "{fail_prefix}: git {} failed: {}",
                joined.join(" "),
                git_err_detail(&res)
            ),
            1,
        ));
    }
    if res.stdout.is_empty() {
        return Ok(Vec::new());
    }

    let mut raw_tokens: Vec<&[u8]> = res.stdout.split(|&b| b == 0).collect();
    if matches!(raw_tokens.last(), Some(last) if last.is_empty()) {
        raw_tokens.pop();
    }

    let mut toks: Vec<String> = Vec::with_capacity(raw_tokens.len());
    for t in raw_tokens {
        let s = std::str::from_utf8(t)
            .map_err(|_| fail(format!("{fail_prefix}: unsupported_literal_git_path"), 1))?;
        toks.push(s.to_string());
    }
    Ok(toks)
}

fn run_git_paths_z_inner<S, K, V>(
    root: &Path,
    git_args: &[S],
    mode: GitZMode,
    fail_prefix: &str,
    extra_env: &[(K, V)],
    allow_pathspec_magic: bool,
) -> Result<Vec<String>, B3Error>
where
    S: AsRef<OsStr>,
    K: AsRef<OsStr>,
    V: AsRef<OsStr>,
{
    let toks = run_git_z_tokens(root, git_args, fail_prefix, extra_env, allow_pathspec_magic)?;
    if toks.is_empty() {
        return Ok(Vec::new());
    }

    let mut paths = Vec::new();
    let mut seen = HashSet::new();
    let mut add_lit = |mut p_val: String| -> Result<(), B3Error> {
        if p_val.len() > 1 && p_val.ends_with('/') {
            p_val.pop();
        }
        if !test_valid_literal_git_path(&p_val) {
            return Err(fail(
                format!("{fail_prefix}: unsupported_literal_git_path"),
                1,
            ));
        }
        if seen.insert(p_val.clone()) {
            paths.push(p_val);
        }
        Ok(())
    };

    match mode {
        GitZMode::Names => {
            for t in toks {
                add_lit(t)?;
            }
        }
        GitZMode::NameStatus => {
            for_each_name_status_z(&toks, fail_prefix, |p_val, _| {
                if seen.insert(p_val.to_string()) {
                    paths.push(p_val.to_string());
                }
                Ok(())
            })?;
        }
        GitZMode::Status => {
            let mut i = 0;
            while i < toks.len() {
                let rec = &toks[i];
                i += 1;
                let bytes = rec.as_bytes();
                if bytes.len() < 4 || bytes[2] != b' ' {
                    return Err(fail(
                        format!("{fail_prefix}: git_parser_failed(status-z)"),
                        1,
                    ));
                }
                let x = bytes[0];
                let y = bytes[1];
                let p1 = rec[3..].to_string();
                add_lit(p1)?;
                if x == b'R' || x == b'C' || y == b'R' || y == b'C' {
                    if i >= toks.len() {
                        return Err(fail(
                            format!("{fail_prefix}: git_parser_failed(status-z-rename)"),
                            1,
                        ));
                    }
                    let p2 = toks[i].clone();
                    i += 1;
                    add_lit(p2)?;
                }
            }
        }
        GitZMode::LsTreeFull | GitZMode::LsFilesStage => {
            for rec in toks {
                let tab = rec.find('\t').ok_or_else(|| {
                    let label = match mode {
                        GitZMode::LsTreeFull => "ls-tree-full-z",
                        GitZMode::LsFilesStage => "ls-files-stage-z",
                        _ => unreachable!(),
                    };
                    fail(format!("{fail_prefix}: git_parser_failed({label})"), 1)
                })?;
                if tab == 0 {
                    return Err(fail(format!("{fail_prefix}: git_parser_failed(tab)"), 1));
                }
                add_lit(rec[tab + 1..].to_string())?;
            }
        }
    }

    Ok(paths)
}

/// Checks whether `ancestor` is an ancestor commit of `descendant`.
pub fn merge_base_is_ancestor(
    root: &Path,
    ancestor: &str,
    descendant: &str,
    fail_prefix: &str,
) -> Result<bool, B3Error> {
    let no_env: [(&str, &str); 0] = [];
    let res = run_git(
        root,
        &["merge-base", "--is-ancestor", ancestor, descendant],
        &no_env,
        None,
    )?;
    match res.exit_code {
        0 => Ok(true),
        1 => Ok(false),
        _ => Err(fail(
            format!(
                "{fail_prefix}: git merge-base failed: {}",
                git_err_detail(&res)
            ),
            1,
        )),
    }
}

struct TempIndexGuard {
    path: PathBuf,
}

impl TempIndexGuard {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("b3-snap-idx-{}.tmp", next_tmp_suffix()));
        Self { path }
    }
}

impl Drop for TempIndexGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

fn assert_snapshot_safe(root: &Path, fail_prefix: &str) -> Result<Vec<String>, B3Error> {
    let no_env: [(&str, &str); 0] = [];
    let changed = run_git_paths_z(
        root,
        &[
            "diff",
            "--no-ext-diff",
            "--no-renames",
            "--diff-filter=d",
            "--name-only",
            "-z",
            "HEAD",
            "--",
        ],
        GitZMode::Names,
        fail_prefix,
        &no_env,
    )?;
    let untracked = run_git_paths_z(
        root,
        &["ls-files", "--others", "--exclude-standard", "-z"],
        GitZMode::Names,
        fail_prefix,
        &no_env,
    )?;
    for p in changed.iter().chain(untracked.iter()) {
        if !p.is_empty() && test_secret_path(p) {
            return Err(fail(
                format!("{fail_prefix}: sensitive path cannot be snapshotted ({p})"),
                1,
            ));
        }
    }

    let stage_res = run_git(root, &["ls-files", "--stage", "-z"], &no_env, None)?;
    if stage_res.exit_code != 0 {
        return Err(fail(
            format!("{fail_prefix}: unable to inspect submodules"),
            1,
        ));
    }
    if !stage_res.stdout.is_empty() {
        for raw_entry in stage_res.stdout.split(|&b| b == 0) {
            if raw_entry.is_empty() {
                continue;
            }
            let entry = std::str::from_utf8(raw_entry)
                .map_err(|_| fail(format!("{fail_prefix}: unsupported_literal_git_path"), 1))?;
            // Match `^160000 [0-9a-f]{40} [0-3]\t(.+)$`
            if let Some(rest) = entry.strip_prefix("160000 ") {
                if rest.len() > 43 {
                    let sha = &rest[..40];
                    let bytes = rest.as_bytes();
                    if sha.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
                        && bytes[40] == b' '
                        && matches!(bytes[41], b'0'..=b'3')
                        && bytes[42] == b'\t'
                    {
                        let rel = &rest[43..];
                        if !rel.is_empty() {
                            if !test_valid_literal_git_path(rel) {
                                return Err(fail(
                                    format!("{fail_prefix}: unsupported_literal_git_path"),
                                    1,
                                ));
                            }
                            let sub_path =
                                root.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR));
                            if sub_path.join(".git").exists() {
                                let sub_dirty = run_git_paths_z(
                                    &sub_path,
                                    &[
                                        "status",
                                        "--porcelain",
                                        "--untracked-files=all",
                                        "--ignore-submodules=none",
                                        "-z",
                                    ],
                                    GitZMode::Status,
                                    fail_prefix,
                                    &no_env,
                                )?;
                                if !sub_dirty.is_empty() {
                                    return Err(fail(
                                        format!(
                                            "{fail_prefix}: dirty submodule cannot be snapshotted ({rel})"
                                        ),
                                        1,
                                    ));
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    Ok(untracked)
}

fn run_chunked_git_with_index(
    root: &Path,
    env_map: &[(OsString, OsString)],
    fail_prefix: &str,
    fail_label: &str,
    base_args: &[&str],
    paths: &[String],
) -> Result<(), B3Error> {
    let mut stdin_buf = Vec::new();
    for p in paths {
        if !p.is_empty() && !p.contains('\0') {
            stdin_buf.extend_from_slice(p.as_bytes());
            stdin_buf.push(0);
        }
    }
    if stdin_buf.is_empty() {
        return Ok(());
    }
    let trimmed_base = base_args.strip_suffix(&["--"]).unwrap_or(base_args);
    let mut args: Vec<OsString> = Vec::with_capacity(trimmed_base.len() + 2);
    args.extend(trimmed_base.iter().map(OsString::from));
    args.push(OsString::from("--pathspec-from-file=-"));
    args.push(OsString::from("--pathspec-file-nul"));
    let res = run_git(root, &args, env_map, Some(&stdin_buf))?;
    if res.exit_code != 0 {
        return Err(fail(
            format!("{fail_prefix}: {fail_label}: {}", git_err_detail(&res)),
            1,
        ));
    }
    Ok(())
}

/// Builds a Git tree OID representing the working tree while excluding `.b3/`
/// checkpoint directories (and validating or excluding secrets).
pub fn new_working_tree_oid(
    root: &Path,
    fail_prefix: &str,
    exclude_sensitive: bool,
) -> Result<String, B3Error> {
    new_working_tree_oid_with_head(root, fail_prefix, exclude_sensitive, None)
}

pub(crate) fn new_working_tree_oid_with_head(
    root: &Path,
    fail_prefix: &str,
    exclude_sensitive: bool,
    known_has_head: Option<bool>,
) -> Result<String, B3Error> {
    let no_env: [(&str, &str); 0] = [];
    let has_head = match known_has_head {
        Some(v) => v,
        None => run_git(
            root,
            &["rev-parse", "--verify", "--quiet", "HEAD"],
            &no_env,
            None,
        )
        .map(|r| r.exit_code == 0)
        .unwrap_or(false),
    };

    let mut tracked_secrets = Vec::new();
    let mut unborn_staged_secrets = Vec::new();
    let untracked_all = if exclude_sensitive {
        if has_head {
            for sp in run_git_paths_z(
                root,
                &[
                    "diff",
                    "--no-ext-diff",
                    "--no-renames",
                    "--diff-filter=d",
                    "--name-only",
                    "-z",
                    "HEAD",
                    "--",
                ],
                GitZMode::Names,
                fail_prefix,
                &no_env,
            )? {
                if !sp.is_empty() && test_secret_path(&sp) {
                    tracked_secrets.push(sp);
                }
            }
        } else {
            for sp in run_git_paths_z(
                root,
                &["ls-files", "--cached", "-z"],
                GitZMode::Names,
                fail_prefix,
                &no_env,
            )? {
                if !sp.is_empty() && test_secret_path(&sp) {
                    unborn_staged_secrets.push(sp);
                }
            }
        }
        run_git_paths_z(
            root,
            &["ls-files", "--others", "--exclude-standard", "-z"],
            GitZMode::Names,
            fail_prefix,
            &no_env,
        )?
    } else {
        assert_snapshot_safe(root, fail_prefix)?
    };
    let untracked_to_add: Vec<String> = untracked_all
        .into_iter()
        .filter(|p| {
            !(p.is_empty() || test_checkpoint_path(p) || (exclude_sensitive && test_secret_path(p)))
        })
        .collect();

    let idx_res = run_git(root, &["rev-parse", "--git-path", "index"], &no_env, None)?;
    if idx_res.exit_code != 0 {
        return Err(fail(
            format!("{fail_prefix}: failed to locate git index"),
            1,
        ));
    }
    let real_idx_raw = String::from_utf8_lossy(&idx_res.stdout).trim().to_string();
    let real_idx = resolve_unresolved_path(root, &real_idx_raw);

    let tmp_guard = TempIndexGuard::new();
    if real_idx.is_file() {
        let mut src = std::fs::File::open(&real_idx)
            .map_err(|e| fail(format!("{fail_prefix}: failed to copy git index: {e}"), 1))?;
        let mut dst = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp_guard.path)
            .map_err(|e| fail(format!("{fail_prefix}: failed to copy git index: {e}"), 1))?;
        let source_mtime = src.metadata().and_then(|m| m.modified()).map_err(|e| {
            fail(
                format!("{fail_prefix}: failed to read git index mtime: {e}"),
                1,
            )
        })?;
        std::io::copy(&mut src, &mut dst)
            .map_err(|e| fail(format!("{fail_prefix}: failed to copy git index: {e}"), 1))?;
        // Git uses the index timestamp to detect racy-clean stat entries. A fresh
        // timestamp on the copy can make an edited file look clean. Preserve the
        // source timestamp exactly, or fail rather than producing an incorrect tree.
        dst.set_times(std::fs::FileTimes::new().set_modified(source_mtime))
            .map_err(|e| {
                fail(
                    format!("{fail_prefix}: failed to preserve git index mtime: {e}"),
                    1,
                )
            })?;
        drop(dst);
        let copied_mtime = std::fs::metadata(&tmp_guard.path)
            .and_then(|m| m.modified())
            .map_err(|e| {
                fail(
                    format!("{fail_prefix}: failed to verify copied git index mtime: {e}"),
                    1,
                )
            })?;
        if copied_mtime != source_mtime {
            return Err(fail(
                format!("{fail_prefix}: copied git index mtime differs from source"),
                1,
            ));
        }
    }

    let env_map = [(
        OsString::from("GIT_INDEX_FILE"),
        tmp_guard.path.as_os_str().to_os_string(),
    )];

    if exclude_sensitive && !unborn_staged_secrets.is_empty() {
        run_chunked_git_with_index(
            root,
            &env_map,
            fail_prefix,
            "git rm cached secrets failed",
            &["rm", "-r", "--cached", "--ignore-unmatch", "-q", "--"],
            &unborn_staged_secrets,
        )?;
    }

    if exclude_sensitive && !tracked_secrets.is_empty() {
        let wt_diff_paths = run_git_paths_z(
            root,
            &[
                "diff",
                "--no-ext-diff",
                "--no-renames",
                "--name-only",
                "-z",
                "--",
            ],
            GitZMode::Names,
            fail_prefix,
            &env_map,
        )?;
        let secret_set: HashSet<String> = tracked_secrets.iter().cloned().collect();
        let non_secret_tracked: Vec<String> = wt_diff_paths
            .into_iter()
            .filter(|sp| !sp.is_empty() && !secret_set.contains(sp))
            .collect();
        run_chunked_git_with_index(
            root,
            &env_map,
            fail_prefix,
            "git add -u filtered failed",
            &["add", "-u", "--"],
            &non_secret_tracked,
        )?;
        run_chunked_git_with_index(
            root,
            &env_map,
            fail_prefix,
            "git reset HEAD failed",
            &["reset", "-q", "HEAD", "--"],
            &tracked_secrets,
        )?;
    } else {
        let add_u_res = run_git(root, &["add", "-u"], &env_map, None)?;
        if add_u_res.exit_code != 0 {
            return Err(fail(
                format!(
                    "{fail_prefix}: git add -u failed: {}",
                    git_err_detail(&add_u_res)
                ),
                1,
            ));
        }
    }

    run_chunked_git_with_index(
        root,
        &env_map,
        fail_prefix,
        "git add untracked failed",
        &["add", "--"],
        &untracked_to_add,
    )?;

    let rm_res = run_git(
        root,
        &[
            "rm",
            "-r",
            "--cached",
            "--ignore-unmatch",
            "--quiet",
            "--",
            ".b3/ship",
            ".b3/research-ship",
        ],
        &env_map,
        None,
    )?;
    if rm_res.exit_code != 0 {
        return Err(fail(
            format!(
                "{fail_prefix}: git rm checkpoint failed: {}",
                git_err_detail(&rm_res)
            ),
            1,
        ));
    }

    let wt_res = run_git(root, &["write-tree"], &env_map, None)?;
    let tree_sha = String::from_utf8_lossy(&wt_res.stdout).trim().to_string();
    if wt_res.exit_code != 0 || tree_sha.is_empty() {
        return Err(fail(
            format!(
                "{fail_prefix}: git write-tree failed: {}",
                git_err_detail(&wt_res)
            ),
            1,
        ));
    }
    Ok(tree_sha)
}

/// Normalizes a Git-resolved path against `base`, expanding Windows 8.3 short names
/// and macOS `/var`/`/tmp` `/private` prefixes.
pub fn normalize_resolved_git_path(base: &Path, raw_path: &str) -> String {
    let resolved = resolve_unresolved_path(base, raw_path);
    let resolved = crate::fs::expand_windows_long_existing_prefix(&resolved);
    let norm = normalize_path_value(&resolved.to_string_lossy());
    #[cfg(target_os = "macos")]
    {
        if norm == "/var"
            || norm.starts_with("/var/")
            || norm == "/tmp"
            || norm.starts_with("/tmp/")
        {
            return format!("/private{norm}");
        }
    }
    norm
}

/// Resolves the active `.git` directory for `root`.
pub fn get_resolved_git_dir(root: &Path) -> Option<PathBuf> {
    let no_env: [(&str, &str); 0] = [];
    let res = run_git(root, &["rev-parse", "--git-dir"], &no_env, None).ok()?;
    let gd = String::from_utf8_lossy(&res.stdout).trim().to_string();
    if res.exit_code != 0 || gd.is_empty() {
        return None;
    }
    Some(resolve_unresolved_path(root, &gd))
}

/// Checks an already-resolved `.git` directory for in-progress merge, rebase,
/// cherry-pick, revert, or bisect operations without spawning `git`.
pub fn test_git_dir_mid_operation(git_dir: &Path) -> Option<&'static str> {
    [
        "MERGE_HEAD",
        "REBASE_HEAD",
        "rebase-merge",
        "rebase-apply",
        "CHERRY_PICK_HEAD",
        "REVERT_HEAD",
        "BISECT_LOG",
    ]
    .into_iter()
    .find(|&marker| git_dir.join(marker).exists())
}

/// Checks for in-progress merge, rebase, cherry-pick, revert, or bisect operations.
pub fn test_git_mid_operation(root: &Path) -> Option<&'static str> {
    let git_dir = get_resolved_git_dir(root)?;
    test_git_dir_mid_operation(&git_dir)
}

/// Computes canonical Git blob OID for UTF-8 `text` (`SHA1("blob <len>\0" + text)`).
pub fn git_hash_text(text: &str) -> Result<String, B3Error> {
    let bytes = text.as_bytes();
    let header = format!("blob {}\0", bytes.len());
    let mut buf = Vec::with_capacity(header.len() + bytes.len());
    buf.extend_from_slice(header.as_bytes());
    buf.extend_from_slice(bytes);
    Ok(crate::fs::sha1_bytes_hex(&buf))
}

/// Returns `true` if `s` is a lowercase 40-character hex SHA-1 OID.
pub fn is_hex40(s: &str) -> bool {
    s.len() == 40 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Checks whether the repository treats paths case-insensitively (`core.ignorecase`).
pub fn test_repo_case_insensitive(root: &Path) -> bool {
    if root.is_dir() {
        let no_env: [(&str, &str); 0] = [];
        if let Ok(cfg) = run_git(
            root,
            &["config", "--bool", "core.ignorecase"],
            &no_env,
            None,
        ) {
            if cfg.exit_code == 0 {
                let v = String::from_utf8_lossy(&cfg.stdout)
                    .trim()
                    .to_ascii_lowercase();
                if v == "true" {
                    return true;
                }
                if v == "false" {
                    return false;
                }
            }
        }
    }
    cfg!(windows) || cfg!(target_os = "macos")
}

fn resolve_auto_base_sha_with_untracked(
    root: &Path,
    ignored_paths: &[String],
) -> Result<(String, Option<Vec<String>>), B3Error> {
    let no_env: [(&str, &str); 0] = [];
    let head_res = run_git(
        root,
        &["rev-parse", "--verify", "--quiet", "HEAD"],
        &no_env,
        None,
    )?;
    let head_sha = String::from_utf8_lossy(&head_res.stdout).trim().to_string();
    let has_head = head_res.exit_code == 0 && is_hex40(&head_sha);

    let mut candidates = Vec::new();
    if has_head {
        candidates.extend(run_git_paths_z(
            root,
            &[
                "diff",
                "--no-ext-diff",
                "--no-renames",
                "--name-only",
                "-z",
                "HEAD",
                "--",
            ],
            GitZMode::Names,
            "GIT_ERROR",
            &no_env,
        )?);
    }
    let untracked = run_git_paths_z(
        root,
        &["ls-files", "--others", "--exclude-standard", "-z"],
        GitZMode::Names,
        "GIT_ERROR",
        &no_env,
    )?;
    candidates.extend(untracked.iter().cloned());

    for p in candidates {
        if test_checkpoint_path(&p) {
            continue;
        }
        if !ignored_paths.is_empty() && test_path_match(&p, ignored_paths) {
            continue;
        }
        return Ok(("HEAD".to_string(), Some(untracked)));
    }

    if has_head {
        for r in [
            "origin/HEAD",
            "origin/main",
            "origin/master",
            "main",
            "master",
        ] {
            let ref_res = run_git(
                root,
                &["rev-parse", "--verify", "--quiet", r],
                &no_env,
                None,
            )?;
            if ref_res.exit_code == 0 {
                let mb_res = run_git(root, &["merge-base", r, "HEAD"], &no_env, None)?;
                let mb = String::from_utf8_lossy(&mb_res.stdout).trim().to_string();
                if mb_res.exit_code == 0 && !mb.is_empty() && mb != head_sha {
                    return Ok((mb, Some(untracked)));
                }
            }
        }
    }

    Ok(("HEAD".to_string(), Some(untracked)))
}

pub fn resolve_auto_base_for_target(
    root: &Path,
    target_commit_sha: &str,
) -> Result<String, B3Error> {
    let no_env: [(&str, &str); 0] = [];
    for r in [
        "origin/HEAD",
        "origin/main",
        "origin/master",
        "main",
        "master",
        "HEAD",
    ] {
        let ref_res = run_git(
            root,
            &["rev-parse", "--verify", "--quiet", r],
            &no_env,
            None,
        )?;
        if ref_res.exit_code == 0 {
            let mb_res = run_git(root, &["merge-base", r, target_commit_sha], &no_env, None)?;
            let mb = String::from_utf8_lossy(&mb_res.stdout).trim().to_string();
            if mb_res.exit_code == 0 && !mb.is_empty() && mb != target_commit_sha {
                return Ok(mb);
            }
        }
    }
    let parent_spec = format!("{target_commit_sha}^");
    let par_res = run_git(
        root,
        &["rev-parse", "--verify", "--quiet", &parent_spec],
        &no_env,
        None,
    )?;
    let par = String::from_utf8_lossy(&par_res.stdout).trim().to_string();
    if par_res.exit_code == 0 && !par.is_empty() {
        return Ok(par);
    }
    Ok(target_commit_sha.to_string())
}

/// Collects dirty paths (`diff <base_rev>`, `diff --cached`, `ls-files --others`) optionally scoped to `pathspecs`.
pub(crate) fn collect_dirty_paths_z(
    root: &Path,
    base_rev: &str,
    pathspecs: &[String],
    ignore_submodules_none: bool,
    err_prefix: &str,
) -> Result<Vec<String>, B3Error> {
    let no_env: [(&str, &str); 0] = [];
    let mut w_args: Vec<String> = vec![
        "diff".into(),
        "--no-ext-diff".into(),
        "--no-renames".into(),
        "--name-only".into(),
    ];
    if ignore_submodules_none {
        w_args.push("--ignore-submodules=none".into());
    }
    w_args.push("-z".into());
    w_args.push(base_rev.into());
    w_args.push("--".into());
    w_args.extend(pathspecs.iter().cloned());
    let w_list = run_git_paths_z(root, &w_args, GitZMode::Names, err_prefix, &no_env)?;

    let mut c_args: Vec<String> = vec![
        "diff".into(),
        "--no-ext-diff".into(),
        "--no-renames".into(),
        "--cached".into(),
        "--name-only".into(),
    ];
    if ignore_submodules_none {
        c_args.push("--ignore-submodules=none".into());
    }
    c_args.push("-z".into());
    c_args.push("--".into());
    c_args.extend(pathspecs.iter().cloned());
    let c_list = run_git_paths_z(root, &c_args, GitZMode::Names, err_prefix, &no_env)?;

    let mut u_args: Vec<String> = vec![
        "ls-files".into(),
        "--others".into(),
        "--exclude-standard".into(),
        "-z".into(),
    ];
    if !pathspecs.is_empty() {
        u_args.push("--".into());
        u_args.extend(pathspecs.iter().cloned());
    }
    let u_list = run_git_paths_z(root, &u_args, GitZMode::Names, err_prefix, &no_env)?;

    let mut combined = w_list;
    combined.extend(c_list);
    combined.extend(u_list);
    Ok(combined)
}

#[derive(Debug, Clone)]
pub struct ResolvedScopeTarget {
    pub target_ref: String,
    pub target_commit_sha: String,
    pub base_sha: String,
    pub base_is_head: bool,
    pub cached_untracked: Option<Vec<String>>,
}

/// Shared resolution for `--target-ref` and `--base-sha` (`auto` or explicit rev).
pub fn resolve_scope_target_and_base(
    root: &Path,
    target_ref_raw: &str,
    base_sha_raw: &str,
    ignored_paths: &[String],
    fail_prefix: &str,
    base_rev_kind: &str,
) -> Result<ResolvedScopeTarget, B3Error> {
    let target_trim = target_ref_raw.trim().to_string();
    let mut target_commit_sha = String::new();
    if !target_trim.is_empty() {
        if target_trim.contains('\r') || target_trim.contains('\n') {
            return Err(fail(
                format!("{fail_prefix}: invalid --target-ref '{target_trim}'"),
                1,
            ));
        }
        target_commit_sha =
            assert_valid_git_rev(root, &target_trim, "commit", fail_prefix, "--target-ref")?;
    }

    let mut resolved_base = base_sha_raw.trim().to_string();
    let mut cached_untracked = None;
    if resolved_base.is_empty() || resolved_base == "auto" {
        if !target_trim.is_empty() {
            resolved_base = resolve_auto_base_for_target(root, &target_commit_sha)?;
        } else {
            let (base, untracked) = resolve_auto_base_sha_with_untracked(root, ignored_paths)?;
            resolved_base = base;
            cached_untracked = untracked;
        }
    }

    let base_is_head = resolved_base == "HEAD";
    let valid_base_sha = assert_valid_git_rev(
        root,
        &resolved_base,
        base_rev_kind,
        fail_prefix,
        "--base-sha",
    )?;
    Ok(ResolvedScopeTarget {
        target_ref: target_trim,
        target_commit_sha,
        base_sha: if base_rev_kind == "commit" {
            valid_base_sha
        } else {
            resolved_base
        },
        base_is_head,
        cached_untracked,
    })
}

/// Pure-FS check (0 Git subprocesses) that `dir` is a real non-reparse Git administrative directory.
pub fn is_valid_git_dir_pure_fs(dir: &Path) -> bool {
    if is_reparse_or_symlink(dir) || !dir.is_dir() {
        return false;
    }
    let head = dir.join("HEAD");
    if !head.is_file() || is_reparse_or_symlink(&head) {
        return false;
    }
    let objects = dir.join("objects");
    let refs = dir.join("refs");
    (objects.is_dir() && !is_reparse_or_symlink(&objects))
        || (refs.is_dir() && !is_reparse_or_symlink(&refs))
}

fn resolve_git_pointer_path(base: &Path, raw: &str) -> Option<PathBuf> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || has_control_chars(trimmed) {
        return None;
    }
    let resolved = resolve_unresolved_path(base, trimmed);
    if is_unc_or_network_path(trimmed, &resolved)
        || has_reparse_in_path_steps(base, Path::new(trimmed))
        || find_reparse_in_path_hierarchy(&resolved).is_some()
    {
        return None;
    }
    Some(resolved)
}

/// Fail-closed cold check ensuring `path` is not tracked in Git using sanitized `git ls-files`.
pub fn ensure_worktree_path_untracked(path: &Path, label: &str) -> Result<(), String> {
    let abs = if path.is_absolute() {
        resolve_unresolved_path(path, ".")
    } else if let Ok(cwd) = std::env::current_dir() {
        resolve_unresolved_path(&cwd, &path.to_string_lossy())
    } else {
        return Err(format!(
            "ignoring {label} at {} (cannot resolve current directory for Git-ignored check)",
            path.display()
        ));
    };
    let mut cur = abs.parent();
    while let Some(anc) = cur {
        // C2: Fail closed on non-exempt symlink/reparse ancestors instead of breaking out to Ok(()).
        if crate::fs::is_nonexempt_reparse(anc) {
            return Err(format!(
                "ignoring {label} at {} (ancestor {} is a symlink or reparse point)",
                path.display(),
                anc.display()
            ));
        }
        let dot_git = anc.join(".git");
        match std::fs::symlink_metadata(&dot_git) {
            Ok(git_meta) => {
                if is_reparse_or_symlink_meta(&git_meta) {
                    return Err(format!(
                        "ignoring {label} at {} (.git at {} is a symlink or reparse point)",
                        path.display(),
                        anc.display()
                    ));
                }
                let Ok(rel) = abs.strip_prefix(anc) else {
                    return Err(format!(
                        "ignoring {label} at {} (outside Git worktree root)",
                        path.display()
                    ));
                };
                let rel_fwd = rel.to_string_lossy().replace('\\', "/");
                if rel_fwd.is_empty() {
                    return Ok(());
                }
                let icase = cfg!(any(windows, target_os = "macos"));
                let pathspec = if icase {
                    format!(":(literal,icase){rel_fwd}")
                } else {
                    format!(":(literal){rel_fwd}")
                };
                let args = [
                    OsStr::new("-C"),
                    anc.as_os_str(),
                    OsStr::new("-c"),
                    OsStr::new("core.quotepath=false"),
                    OsStr::new("ls-files"),
                    OsStr::new("-z"),
                    OsStr::new("--"),
                    OsStr::new(pathspec.as_str()),
                ];
                let remove_env = [
                    "GIT_DIR",
                    "GIT_WORK_TREE",
                    "GIT_INDEX_FILE",
                    "GIT_COMMON_DIR",
                    "GIT_OBJECT_DIRECTORY",
                    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
                    "GIT_LITERAL_PATHSPECS",
                    "GIT_NOGLOB_PATHSPECS",
                    "GIT_GLOB_PATHSPECS",
                    "GIT_ICASE_PATHSPECS",
                    "MSYS2_ARG_CONV_EXCL",
                ];
                let no_env: [(&str, &str); 0] = [];
                let res = match run_command(git_program(), &args, None, &no_env, &remove_env, None)
                {
                    Ok(r) => r,
                    Err(e) => {
                        return Err(format!(
                            "ignoring {label} at {} (cannot verify Git-ignored status: {})",
                            path.display(),
                            e.message
                        ));
                    }
                };
                if res.exit_code != 0 {
                    let detail = String::from_utf8_lossy(&res.stderr).trim().to_string();
                    return Err(format!(
                        "ignoring {label} at {} (git ls-files failed with exit {}: {})",
                        path.display(),
                        res.exit_code,
                        detail
                    ));
                }
                let is_tracked = res
                    .stdout
                    .split(|&b| b == 0)
                    .filter(|raw| !raw.is_empty())
                    .any(|raw| {
                        let entry = String::from_utf8_lossy(raw);
                        if icase {
                            entry.eq_ignore_ascii_case(&rel_fwd)
                        } else {
                            entry == rel_fwd
                        }
                    });
                return if is_tracked {
                    Err(format!(
                        "ignoring {label} at {} (tracked in Git; {label} must be Git-ignored)",
                        path.display()
                    ))
                } else {
                    Ok(())
                };
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                cur = anc.parent();
            }
            Err(e) => {
                return Err(format!(
                    "ignoring {label} at {} (cannot inspect {}: {e})",
                    path.display(),
                    dot_git.display()
                ));
            }
        }
    }
    Ok(())
}

fn has_valid_gitdir_backlink(gd: &Path, dot_git: &Path) -> bool {
    let Some(back_raw) = crate::fs::read_small_nonlink_file(&gd.join("gitdir")) else {
        return false;
    };
    let Some(back_target) = resolve_git_pointer_path(gd, &back_raw) else {
        return false;
    };
    crate::fs::norm_cmp_path(&back_target) == crate::fs::norm_cmp_path(dot_git)
}

/// Parses a Git config boolean (`true`/`yes`/`on`/`false`/`no`/`off`/empty, signed 32-bit
/// decimal, `0x` hex, `0` octal, optional `k`/`m`/`g` suffix). Does NOT trim leading/trailing
/// whitespace so quoted values like `"true "` or `" false"` fail closed (`None`) matching Git (`#04`).
fn parse_git_config_bool(raw: &str) -> Option<bool> {
    let low = raw.to_ascii_lowercase();
    match low.as_str() {
        "" | "false" | "no" | "off" => return Some(false),
        "true" | "yes" | "on" => return Some(true),
        _ => {}
    }
    let (neg, rest) = if let Some(r) = low.strip_prefix('-') {
        (true, r)
    } else if let Some(r) = low.strip_prefix('+') {
        (false, r)
    } else {
        (false, low.as_str())
    };
    let (digits, mult): (&str, u128) = match rest.as_bytes().last() {
        Some(b'k') => (&rest[..rest.len() - 1], 1024),
        Some(b'm') => (&rest[..rest.len() - 1], 1024 * 1024),
        Some(b'g') => (&rest[..rest.len() - 1], 1024 * 1024 * 1024),
        _ => (rest, 1),
    };
    if digits.is_empty() {
        return None;
    }
    // Reject repeated signs (e.g. `++1`, `0x+1`, `0+1`) that Rust's `from_str_radix`/`parse`
    // would otherwise accept as a leading `+`.
    let parsed = if let Some(hex) = digits.strip_prefix("0x") {
        if hex.is_empty() || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        u128::from_str_radix(hex, 16).ok()?
    } else if digits.starts_with('0') && digits.len() > 1 {
        let oct = &digits[1..];
        if !oct.bytes().all(|b| matches!(b, b'0'..=b'7')) {
            return None;
        }
        u128::from_str_radix(oct, 8).ok()?
    } else {
        if !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        digits.parse::<u128>().ok()?
    };
    let scaled = parsed.checked_mul(mult)?;
    // Git's `git_config_bool` parses integer booleans within signed 32-bit `int` bounds.
    if neg && scaled > (i32::MAX as u128) + 1 {
        return None;
    }
    if !neg && scaled > i32::MAX as u128 {
        return None;
    }
    Some(scaled != 0)
}

/// Parses the remainder of a Git config `[section ...]` line after the leading `[`.
/// Returns `(lowercased_section_name, has_subsection, trailing_text)` or `None` on
/// unclosed `[` / unclosed subsection quotes.
fn parse_git_config_section_header(rest: &str) -> Option<(String, bool, &str)> {
    let mut end = None;
    let mut in_quotes = false;
    let mut escaped = false;
    for (idx, ch) in rest.char_indices() {
        if in_quotes {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_quotes = false;
            }
        } else if ch == '"' {
            in_quotes = true;
        } else if ch == ']' {
            end = Some(idx);
            break;
        }
    }
    let end = end?;
    let header = rest[..end].trim();
    let after = rest[end + 1..].trim();
    let name = header
        .split(|c: char| c.is_ascii_whitespace() || c == '"' || c == '.')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    let has_subsection = header.len() > name.len();
    Some((name, has_subsection, after))
}

/// Parses a Git config value after `=`: strips inline `#`/`;` comments only outside double
/// quotes (respecting `\"`, `\\`, `\n`, `\t`, `\b` escapes), and rejects unclosed quotes,
/// unknown escapes, unquoted `"`, or trailing non-whitespace junk after a closing quote.
fn parse_git_config_value(raw: &str) -> Option<String> {
    let s = raw.trim_start();
    if let Some(after_open) = s.strip_prefix('"') {
        let mut out = String::new();
        let mut chars = after_open.chars();
        let mut closed = false;
        while let Some(ch) = chars.next() {
            match ch {
                '\\' => match chars.next()? {
                    '\\' => out.push('\\'),
                    '"' => out.push('"'),
                    'n' => out.push('\n'),
                    't' => out.push('\t'),
                    'b' => out.push('\x08'),
                    _ => return None,
                },
                '"' => {
                    closed = true;
                    break;
                }
                c => out.push(c),
            }
        }
        if !closed {
            return None;
        }
        let rest = chars.as_str().trim();
        if !rest.is_empty() && !rest.starts_with('#') && !rest.starts_with(';') {
            return None;
        }
        Some(out)
    } else {
        let mut out = String::new();
        for ch in s.chars() {
            if ch == '#' || ch == ';' {
                break;
            }
            if ch == '"' {
                return None;
            }
            out.push(ch);
        }
        Some(out.trim_end().to_string())
    }
}

/// Reads `[core] worktree = ...` from `<common_dir>/config` and, ONLY when
/// `extensions.worktreeConfig = true` is enabled in `<common_dir>/config`, from
/// `<git_dir>/config.worktree` (so linked worktrees read their own `<gd>/config.worktree`
/// and never inherit `<common_dir>/config.worktree`). Supports inline `[section] key = val`
/// assignments (H02). Returns `None` on symlink/reparse, `[include]`/`[includeIf]`, unclosed
/// section header, malformed quoted value, uninterpretable boolean, or read/UTF-8 error
/// (fail-closed), `Some(None)` when absent or unset, and `Some(Some(val))` when set.
fn read_git_core_worktree(git_dir: &Path, common_dir: &Path) -> Option<Option<String>> {
    read_git_core_layout(git_dir, common_dir, false).map(|(worktree, _)| worktree)
}

// Bare ancestor discovery additionally inspects core.bare. Keep the pre-existing
// direct verifier's worktree-only parsing contract for ordinary callers.
fn read_git_core_layout(
    git_dir: &Path,
    common_dir: &Path,
    detect_bare: bool,
) -> Option<(Option<String>, Option<bool>)> {
    use std::io::Read;
    let parse_cfg = |cfg: &Path,
                     worktree: &mut Option<String>,
                     bare: &mut Option<bool>,
                     wt_cfg_enabled: Option<&mut bool>|
     -> Option<()> {
        let meta = match std::fs::symlink_metadata(cfg) {
            Ok(m) => {
                if is_reparse_or_symlink_meta(&m) || !m.is_file() || m.len() > 65_536 {
                    return None;
                }
                m
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Some(()),
            Err(_) => return None,
        };
        let mut buf = Vec::with_capacity(meta.len() as usize);
        let file = std::fs::File::open(cfg).ok()?;
        file.take(65_537).read_to_end(&mut buf).ok()?;
        if buf.len() > 65_536 {
            return None;
        }
        let text = String::from_utf8(buf).ok()?;
        // Join Git config line continuations (an unescaped trailing `\` outside comments)
        // before scanning section headers so `editor = test\\\n[alias]` stays inside `[core]`,
        // while `editor = test # note\\\nworktree = ...` ends at the inline comment.
        let mut logical_lines: Vec<String> = Vec::new();
        let mut cur_line = String::new();
        let mut continuing = false;
        let mut in_quotes = false;
        for phys in text.lines() {
            let trimmed_start = phys.trim_start_matches('\u{FEFF}').trim_start();
            if !continuing
                && (trimmed_start.is_empty()
                    || trimmed_start.starts_with('#')
                    || trimmed_start.starts_with(';'))
            {
                continue;
            }
            let mut escaped = false;
            let mut in_comment = false;
            for ch in phys.chars() {
                if escaped {
                    escaped = false;
                    continue;
                }
                match ch {
                    '\\' => escaped = true,
                    '"' => in_quotes = !in_quotes,
                    '#' | ';' if !in_quotes => {
                        in_comment = true;
                        break;
                    }
                    _ => {}
                }
            }
            if !in_comment && escaped {
                cur_line.push_str(&phys[..phys.len() - 1]);
                continuing = true;
            } else {
                if in_quotes {
                    // Unclosed double quote across a non-continued line: fail closed.
                    return None;
                }
                cur_line.push_str(phys);
                logical_lines.push(std::mem::take(&mut cur_line));
                continuing = false;
            }
        }
        if continuing || in_quotes {
            // Dangling trailing backslash or unclosed quote at EOF: fail closed.
            return None;
        }
        let mut section = String::new();
        let mut wt_flag = wt_cfg_enabled;
        for raw_line in &logical_lines {
            let mut line = raw_line.trim_start_matches('\u{FEFF}').trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
                continue;
            }
            while let Some(rest) = line.strip_prefix('[') {
                let (header_name, has_subsection, after) = parse_git_config_section_header(rest)?;
                if header_name.is_empty()
                    || header_name == "include"
                    || header_name.starts_with("includeif")
                {
                    return None;
                }
                section = if has_subsection {
                    String::new()
                } else {
                    header_name
                };
                line = after;
            }
            if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                let k_trim = k.trim();
                if section == "core" && k_trim.eq_ignore_ascii_case("worktree") {
                    let v_clean = parse_git_config_value(v)?;
                    *worktree = Some(v_clean);
                } else if detect_bare && section == "core" && k_trim.eq_ignore_ascii_case("bare") {
                    let v_clean = parse_git_config_value(v)?;
                    *bare = Some(parse_git_config_bool(&v_clean)?);
                } else if section == "extensions" && k_trim.eq_ignore_ascii_case("worktreeconfig") {
                    if let Some(flag) = wt_flag.as_deref_mut() {
                        let v_clean = parse_git_config_value(v)?;
                        *flag = parse_git_config_bool(&v_clean)?;
                    }
                }
            } else {
                let k_only = line.split(['#', ';']).next().unwrap_or("").trim();
                if section == "core" && k_only.eq_ignore_ascii_case("worktree") {
                    // Git rejects a valueless `core.worktree` (exit 128: missing value).
                    return None;
                }
                if detect_bare && section == "core" && k_only.eq_ignore_ascii_case("bare") {
                    *bare = Some(true);
                }
                if section == "extensions" && k_only.eq_ignore_ascii_case("worktreeconfig") {
                    if let Some(flag) = wt_flag.as_deref_mut() {
                        // Git treats a valueless boolean key as true.
                        *flag = true;
                    }
                }
            }
        }
        Some(())
    };
    let mut worktree: Option<String> = None;
    let mut bare: Option<bool> = None;
    let mut wt_cfg_enabled = false;
    parse_cfg(
        &common_dir.join("config"),
        &mut worktree,
        &mut bare,
        Some(&mut wt_cfg_enabled),
    )?;
    if wt_cfg_enabled {
        parse_cfg(
            &git_dir.join("config.worktree"),
            &mut worktree,
            &mut bare,
            None,
        )?;
    }
    Some((worktree, bare))
}

/// A newly discovered bare ancestor needs the standard Git administrative shape
/// (not only a coincidental HEAD/objects or refs marker). No subprocesses or
/// environment overrides. Direct existing worktree verification is unchanged.
fn has_bare_admin_shape_pure_fs(dir: &Path) -> bool {
    if !is_valid_git_dir_pure_fs(dir)
        || !["objects", "refs"].into_iter().all(|name| {
            let entry = dir.join(name);
            entry.is_dir() && !is_reparse_or_symlink(&entry)
        })
    {
        return false;
    }
    let Some(raw_head) = crate::fs::read_small_nonlink_file(&dir.join("HEAD")) else {
        return false;
    };
    let head = raw_head.trim_end_matches(['\r', '\n']);
    head.strip_prefix("ref:")
        .and_then(|rest| {
            rest.trim_start_matches(|c: char| c.is_ascii_whitespace())
                .strip_prefix("refs/")
        })
        .is_some_and(|name| !name.is_empty() && !has_control_chars(name))
        || (matches!(head.len(), 40 | 64) && head.bytes().all(|b| b.is_ascii_hexdigit()))
}

// Structural recognition is intentionally broader than supported verification.
// A complete administrative shape with opaque or unsafe marker representations
// must stop ancestor discovery rather than redirecting state to another repo.
fn has_bare_admin_boundary_shape_pure_fs(dir: &Path) -> bool {
    let marker = |name: &str, directory: bool| {
        std::fs::symlink_metadata(dir.join(name))
            .ok()
            .is_some_and(|meta| {
                is_reparse_or_symlink_meta(&meta)
                    || if directory {
                        meta.is_dir()
                    } else {
                        meta.is_file()
                    }
            })
    };
    if !marker("HEAD", false) || !marker("objects", true) || !marker("refs", true) {
        return false;
    }
    let Some(raw_head) = crate::fs::read_small_nonlink_file(&dir.join("HEAD")) else {
        // Includes non-UTF-8 and link-backed HEAD: verification still rejects.
        return true;
    };
    let head = raw_head.trim_end_matches(['\r', '\n']);
    head.strip_prefix("ref:").is_some_and(|rest| {
        rest.trim_start_matches(|c: char| c.is_ascii_whitespace())
            .starts_with("refs/")
    }) || (matches!(head.len(), 40 | 64) && head.bytes().all(|b| b.is_ascii_hexdigit()))
}
fn is_dot_git_admin(dir: &Path) -> bool {
    dir.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.eq_ignore_ascii_case(".git"))
}

fn is_verified_bare_ancestor_pure_fs(dir: &Path) -> bool {
    if !has_bare_admin_shape_pure_fs(dir) {
        return false;
    }
    match read_git_core_layout(dir, dir, true) {
        Some((None, Some(true))) => true,
        // Git recognizes a genuine bare administrative root without core.bare
        // or even without a config. Do not reinterpret an ordinary .git admin
        // directory (where the worktree marker still owns discovery).
        Some((None, None)) => !is_dot_git_admin(dir),
        _ => false,
    }
}

/// An inner complete administrative shape is a discovery boundary even when its
/// configuration is unsupported. Ordinary .git directories remain owned by their
/// enclosing worktree unless they are positively identified as bare.
pub(crate) fn is_bare_admin_boundary_pure_fs(dir: &Path) -> bool {
    if is_dot_git_admin(dir) {
        is_verified_bare_ancestor_pure_fs(dir)
    } else {
        has_bare_admin_boundary_shape_pure_fs(dir)
    }
}

/// Bounded pure-FS upward walk (0 Git subprocesses) to locate the nearest
/// worktree .git marker or bare administrative boundary (within 64 parent hops).
pub fn find_git_top_level_pure_fs(start: &Path) -> Option<PathBuf> {
    let cwd = std::env::current_dir().ok();
    let base = cwd.as_deref().unwrap_or(start);
    if has_reparse_in_path_steps(base, start) {
        return None;
    }
    let abs_start = if start.is_absolute() {
        resolve_unresolved_path(start, ".")
    } else {
        resolve_unresolved_path(cwd.as_deref()?, &start.to_string_lossy())
    };
    let mut cur = Some(abs_start.as_path());
    for _ in 0..64 {
        let dir = cur?;
        if crate::fs::is_nonexempt_reparse(dir) {
            return None;
        }
        let dot_git = dir.join(".git");
        match std::fs::symlink_metadata(&dot_git) {
            // Preserve the marker even when malformed: callers verify/fail closed.
            Ok(_) => return Some(dir.to_path_buf()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                // A complete bare administrative shape is a boundary before
                // an enclosing worktree; verification must reject unsupported layouts.
                if is_bare_admin_boundary_pure_fs(dir) {
                    return Some(dir.to_path_buf());
                }
            }
            Err(_) => {}
        }
        cur = dir.parent();
    }
    None
}

/// Pure-FS verified resolver (0 Git subprocesses) returning `(git_dir, common_dir)` for a
/// repository, linked worktree, or verified submodule. Unsupported topologies (`--separate-git-dir`,
/// custom `core.worktree` detached layouts) fail closed (`None`); env overrides are ignored.
pub fn resolve_verified_git_dirs_pure_fs(repo_root: &Path) -> Option<(PathBuf, PathBuf)> {
    let cwd = std::env::current_dir().ok();
    let base = cwd.as_deref().unwrap_or(repo_root);
    if has_reparse_in_path_steps(base, repo_root) {
        return None;
    }
    let abs_root = if repo_root.is_absolute() {
        resolve_unresolved_path(repo_root, ".")
    } else {
        resolve_unresolved_path(cwd.as_deref()?, &repo_root.to_string_lossy())
    };
    let dot_git = abs_root.join(".git");
    let meta = match std::fs::symlink_metadata(&dot_git) {
        Ok(m) => {
            if is_reparse_or_symlink_meta(&m) {
                return None;
            }
            m
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if !is_dot_git_admin(&abs_root)
                && has_bare_admin_boundary_shape_pure_fs(&abs_root)
                && !is_verified_bare_ancestor_pure_fs(&abs_root)
            {
                return None;
            }
            if !is_reparse_or_symlink(&abs_root)
                && is_valid_git_dir_pure_fs(&abs_root)
                && matches!(read_git_core_worktree(&abs_root, &abs_root), Some(None))
            {
                return Some((abs_root.clone(), abs_root));
            }
            return None;
        }
        Err(_) => return None,
    };
    if meta.is_dir() {
        if !is_valid_git_dir_pure_fs(&dot_git) {
            return None;
        }
        // C4: Reject detached custom `core.worktree` in standard `.git/config`.
        if !matches!(read_git_core_worktree(&dot_git, &dot_git), Some(None)) {
            return None;
        }
        return Some((dot_git.clone(), dot_git));
    }
    if !meta.is_file() || meta.len() > 4096 {
        return None;
    }

    let content = crate::fs::read_small_nonlink_file(&dot_git)?;
    let gd_raw = content.trim().strip_prefix("gitdir:")?;
    let gd = resolve_git_pointer_path(&abs_root, gd_raw)?;
    if has_reparse_in_path_steps(&abs_root, &gd) || !gd.is_dir() {
        return None;
    }

    let common_file = gd.join("commondir");
    if std::fs::symlink_metadata(&common_file).is_ok() {
        // C4: Linked worktree requires a regular non-link `<gd>/HEAD` and no custom `core.worktree`.
        let gd_head = gd.join("HEAD");
        if !gd_head.is_file() || is_reparse_or_symlink(&gd_head) {
            return None;
        }
        let cd_raw = crate::fs::read_small_nonlink_file(&common_file)?;
        let common_dir = resolve_git_pointer_path(&gd, &cd_raw)?;
        if has_reparse_in_path_steps(&gd, &common_dir)
            || !is_valid_git_dir_pure_fs(&common_dir)
            || !matches!(read_git_core_worktree(&gd, &common_dir), Some(None))
        {
            return None;
        }
        let expected_worktrees = common_dir.join("worktrees");
        if is_reparse_or_symlink(&expected_worktrees)
            || !gd.parent().is_some_and(|p| {
                crate::fs::norm_cmp_path(p) == crate::fs::norm_cmp_path(&expected_worktrees)
            })
        {
            return None;
        }
        return has_valid_gitdir_backlink(&gd, &dot_git).then_some((gd, common_dir));
    }

    if !is_valid_git_dir_pure_fs(&gd) {
        return None;
    }
    // Non-commondir `.git` file: accept either verified mutual `<gd>/gitdir` backlink, OR a
    // real Git submodule (`.../.git/modules/...`) whose `core.worktree` points back to `abs_root`.
    if has_valid_gitdir_backlink(&gd, &dot_git) {
        return Some((gd.clone(), gd));
    }
    let gd_slash = gd.to_string_lossy().replace('\\', "/");
    if gd_slash.contains("/.git/modules/") {
        if let Some(Some(wt_raw)) = read_git_core_worktree(&gd, &gd) {
            if let Some(wt_back) = resolve_git_pointer_path(&gd, &wt_raw) {
                if crate::fs::norm_cmp_path(&wt_back) == crate::fs::norm_cmp_path(&abs_root) {
                    return Some((gd.clone(), gd));
                }
            }
        }
    }
    None
}

/// Pure-FS verified resolver (0 Git subprocesses) for a repository/worktree's common Git directory.
/// Unsupported topologies (`--separate-git-dir`, custom `core.worktree` detached layouts) fail
/// closed (`None`); `GIT_DIR`/`GIT_COMMON_DIR` env overrides are ignored instead of spawning `git`.
pub fn resolve_verified_git_common_dir_pure_fs(repo_root: &Path) -> Option<PathBuf> {
    resolve_verified_git_dirs_pure_fs(repo_root).map(|(_, common)| common)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn git_hash_text_matches_git_hash_object_bit_for_bit() {
        let cwd = std::env::current_dir().expect("cwd");
        let no_env: [(&str, &str); 0] = [];
        let big_8k = "a".repeat(8192);
        let cases = [
            "",
            "hello world\n",
            big_8k.as_str(),
            "こんにちは🦀\r\nline2",
        ];
        for text in cases {
            let ours = git_hash_text(text).expect("git_hash_text");
            let git_out = run_git(
                &cwd,
                &["hash-object", "-t", "blob", "--stdin"],
                &no_env,
                Some(text.as_bytes()),
            )
            .expect("git hash-object");
            assert_eq!(git_out.exit_code, 0);
            let expected = String::from_utf8_lossy(&git_out.stdout).trim().to_string();
            assert_eq!(ours, expected, "mismatch for len={}", text.len());
        }
    }

    #[test]
    fn new_working_tree_oid_handles_large_path_batch_via_pathspec_stdin() {
        let tmp = std::env::temp_dir().join(format!("b3-git-pathspec-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).expect("mkdir");
        let no_env: [(&str, &str); 0] = [];
        for args in [
            &["init", "-q"][..],
            &["config", "user.name", "b3"][..],
            &["config", "user.email", "b3@example.com"][..],
        ] {
            assert_eq!(run_git(&tmp, args, &no_env, None).unwrap().exit_code, 0);
        }
        std::fs::write(tmp.join("tracked.txt"), "base\n").unwrap();
        assert_eq!(
            run_git(&tmp, &["add", "tracked.txt"], &no_env, None)
                .unwrap()
                .exit_code,
            0
        );
        assert_eq!(
            run_git(&tmp, &["commit", "-qm", "init"], &no_env, None)
                .unwrap()
                .exit_code,
            0
        );

        for i in 0..65 {
            std::fs::write(tmp.join(format!("extra_{i:02}.txt")), format!("v{i}\n")).unwrap();
        }
        std::fs::write(tmp.join(".env"), "SECRET=1\n").unwrap();

        let tree_oid = new_working_tree_oid(&tmp, "SNAPSHOT_FAIL", true).expect("working tree oid");
        let ls = run_git(
            &tmp,
            &["ls-tree", "-r", "--name-only", &tree_oid],
            &no_env,
            None,
        )
        .expect("ls-tree");
        assert_eq!(ls.exit_code, 0);
        let listed = String::from_utf8_lossy(&ls.stdout);
        assert!(listed.contains("extra_00.txt"), "{listed}");
        assert!(listed.contains("extra_64.txt"), "{listed}");
        assert!(
            !listed.contains(".env"),
            "secret leaked into tree: {listed}"
        );
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn v298_snapshot_preserves_racy_index_mtime() {
        use std::fs::{self, File, FileTimes};
        use std::time::{Duration, UNIX_EPOCH};

        let tmp = crate::guard::test_support::TempDirGuard::new("v298-racy-index");
        let no_env: [(&str, &str); 0] = [];
        let git = |args: &[&str]| {
            let out = run_git(&tmp, args, &no_env, None).unwrap();
            assert_eq!(out.exit_code, 0, "{args:?}: {}", git_err_detail(&out));
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        };
        git(&["init", "-q"]);
        git(&["config", "user.name", "b3"]);
        git(&["config", "user.email", "b3@example.com"]);
        git(&["config", "core.trustctime", "false"]);
        git(&["config", "core.autocrlf", "false"]);
        git(&["config", "core.checkStat", "minimal"]);
        let file = tmp.join("racy.txt");
        let index = tmp.join(".git/index");
        let t = UNIX_EPOCH + Duration::from_secs(1_600_000_000);
        let file_time = t + Duration::from_millis(750);
        let index_time = t + Duration::from_millis(100);
        let set_mtime = |path: &Path, time| {
            File::options()
                .write(true)
                .open(path)
                .unwrap()
                .set_times(FileTimes::new().set_modified(time))
                .unwrap();
            assert_eq!(fs::metadata(path).unwrap().modified().unwrap(), time);
        };
        fs::write(&file, "old\n").unwrap();
        set_mtime(&file, file_time);
        git(&["add", "racy.txt"]);
        git(&["commit", "-qm", "init"]);
        let head_blob = git(&["rev-parse", "HEAD:racy.txt"]);
        // The cached stat still matches, but Git must content-check same-second
        // index entries whose mtime is newer than the index's mtime.
        fs::write(&file, "new\n").unwrap();
        set_mtime(&file, file_time);
        set_mtime(&index, index_time);
        let bytes = fs::read(&index).unwrap();
        let actual = git(&["hash-object", "racy.txt"]);
        assert_ne!(head_blob, actual);
        assert_eq!(git(&["diff", "--name-only", "HEAD", "--"]), "racy.txt");
        let naive = tmp.join("naive.index");
        fs::write(&naive, &bytes).unwrap();
        assert!(fs::metadata(&naive).unwrap().modified().unwrap() > file_time);
        let naive_env = [(
            OsString::from("GIT_INDEX_FILE"),
            naive.as_os_str().to_os_string(),
        )];
        let naive_git = |args: &[&str]| {
            let out = run_git(&tmp, args, &naive_env, None).unwrap();
            assert_eq!(out.exit_code, 0, "{args:?}: {}", git_err_detail(&out));
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        };
        naive_git(&["add", "-u"]);
        let naive_tree = naive_git(&["write-tree"]);
        assert_eq!(
            git(&["rev-parse", &format!("{naive_tree}:racy.txt")]),
            head_blob
        );
        fs::remove_file(naive).unwrap();
        for excluded in [false, true] {
            let tree = new_working_tree_oid(&tmp, "SNAPSHOT_FAIL", excluded).unwrap();
            assert_eq!(git(&["rev-parse", &format!("{tree}:racy.txt")]), actual);
            assert_eq!(
                git(&["diff", "--name-only", "HEAD", &tree, "--"]),
                "racy.txt"
            );
            assert_eq!(fs::read(&index).unwrap(), bytes);
            assert_eq!(
                fs::metadata(&index).unwrap().modified().unwrap(),
                index_time
            );
        }
    }

    #[test]
    fn v298_snapshot_copy_preserves_normal_and_unborn_index_behavior() {
        let tmp = crate::guard::test_support::TempDirGuard::new("v298-index-controls");
        let no_env: [(&str, &str); 0] = [];
        let git = |args: &[&str]| {
            let out = run_git(&tmp, args, &no_env, None).unwrap();
            assert_eq!(out.exit_code, 0, "{args:?}: {}", git_err_detail(&out));
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        };
        git(&["init", "-q"]);
        git(&["config", "user.name", "b3"]);
        git(&["config", "user.email", "b3@example.com"]);
        git(&["config", "core.autocrlf", "false"]);
        let index = tmp.join(".git/index");
        let assert_index = |bytes: &[u8], mtime| {
            assert_eq!(std::fs::read(&index).unwrap(), bytes);
            assert_eq!(
                std::fs::metadata(&index).unwrap().modified().unwrap(),
                mtime
            );
        };
        std::fs::write(tmp.join("unborn.txt"), "unborn\n").unwrap();
        assert!(!index.exists());
        let tree = new_working_tree_oid(&tmp, "SNAPSHOT_FAIL", true).unwrap();
        assert_eq!(git(&["ls-tree", "-r", "--name-only", &tree]), "unborn.txt");
        assert!(!index.exists());
        std::fs::write(tmp.join(".env"), "test-secret\n").unwrap();
        git(&["add", "unborn.txt", ".env"]);
        let bytes = std::fs::read(&index).unwrap();
        let mtime = std::fs::metadata(&index).unwrap().modified().unwrap();
        let tree = new_working_tree_oid(&tmp, "SNAPSHOT_FAIL", true).unwrap();
        assert_eq!(git(&["ls-tree", "-r", "--name-only", &tree]), "unborn.txt");
        assert_index(&bytes, mtime);
        git(&["rm", "--cached", ".env"]);
        std::fs::remove_file(tmp.join(".env")).unwrap();
        std::fs::write(tmp.join("deleted.txt"), "delete\n").unwrap();
        git(&["add", "deleted.txt"]);
        git(&["commit", "-qm", "initial"]);
        let head_tree = git(&["rev-parse", "HEAD^{tree}"]);
        assert_eq!(
            new_working_tree_oid(&tmp, "SNAPSHOT_FAIL", false).unwrap(),
            head_tree
        );
        std::fs::write(tmp.join("staged.txt"), "staged\n").unwrap();
        git(&["add", "staged.txt"]);
        std::fs::write(tmp.join("untracked.txt"), "untracked\n").unwrap();
        std::fs::remove_file(tmp.join("deleted.txt")).unwrap();
        std::fs::create_dir_all(tmp.join(".b3/ship")).unwrap();
        std::fs::write(tmp.join(".b3/ship/control.md"), "checkpoint\n").unwrap();
        git(&["add", "-f", ".b3/ship/control.md"]);
        let bytes = std::fs::read(&index).unwrap();
        let mtime = std::fs::metadata(&index).unwrap().modified().unwrap();
        let tree = new_working_tree_oid(&tmp, "SNAPSHOT_FAIL", true).unwrap();
        assert_eq!(
            git(&["ls-tree", "-r", "--name-only", &tree]),
            "staged.txt\nunborn.txt\nuntracked.txt"
        );
        for file in ["staged.txt", "unborn.txt", "untracked.txt"] {
            assert_eq!(
                git(&["rev-parse", &format!("{tree}:{file}")]),
                git(&["hash-object", file])
            );
        }
        assert_index(&bytes, mtime);
        std::fs::write(tmp.join(".env"), "different-test-secret\n").unwrap();
        assert!(new_working_tree_oid(&tmp, "SNAPSHOT_FAIL", false).is_err());
        assert_index(&bytes, mtime);
    }

    #[test]
    fn v298_bare_discovery_preserves_normal_admin_and_invalid_markers() {
        let tmp = crate::guard::test_support::TempDirGuard::new("v298-bare-discovery");
        let parent = tmp.join("parent");
        let parent_git = parent.join(".git");
        let make_git_dir = |dir: &Path| {
            std::fs::create_dir_all(dir.join("objects")).unwrap();
            std::fs::create_dir_all(dir.join("refs/heads")).unwrap();
            std::fs::write(dir.join("HEAD"), "ref: refs/heads/main\n").unwrap();
        };
        make_git_dir(&parent_git);
        std::fs::write(parent_git.join("config"), "[core]\nbare = false\n").unwrap();

        // The ordinary administrative directory must not itself become a bare root.
        assert_eq!(
            find_git_top_level_pure_fs(&parent_git),
            Some(parent.clone())
        );
        std::fs::remove_file(parent_git.join("config")).unwrap();
        assert_eq!(
            find_git_top_level_pure_fs(&parent_git),
            Some(parent.clone())
        );
        std::fs::write(parent_git.join("config"), "[core]\nbare = invalid\n").unwrap();
        assert_eq!(
            find_git_top_level_pure_fs(&parent_git),
            Some(parent.clone())
        );
        std::fs::write(parent_git.join("config"), "[core]\nbare = false\n").unwrap();

        let bare = parent.join("bare.git");
        make_git_dir(&bare);
        for config in [
            None,
            Some("[core]\nrepositoryformatversion = 0\n"),
            Some("[core]\nbare = true\n"),
            Some("[CORE] bare = \"yes\" # boolean\n"),
            Some("[core]\n bare\n"),
            Some("[core]\nbare = false\nbare = true\n"),
        ] {
            let cfg = bare.join("config");
            if let Some(content) = config {
                std::fs::write(&cfg, content).unwrap();
            } else if cfg.exists() {
                std::fs::remove_file(&cfg).unwrap();
            }
            assert_eq!(
                find_git_top_level_pure_fs(&bare),
                Some(bare.clone()),
                "{config:?}"
            );
            assert_eq!(
                find_git_top_level_pure_fs(&bare.join("objects")),
                Some(bare.clone()),
                "{config:?}"
            );
        }
        for config in [
            "[core]\nbare = false\n",
            "[core]\nbare = true\nbare = false\n",
            "[core]\nbare = invalid\n",
            "[core]\nbare = true\nworktree = ../elsewhere\n",
            "[core]\nbare = true\n[include]\npath = external\n",
            "[core]\nbare = true\n[extensions]\nworktreeConfig = true\n",
        ] {
            std::fs::write(bare.join("config"), config).unwrap();
            // A per-worktree override must be honored when enabled.
            std::fs::write(bare.join("config.worktree"), "[core]\nbare = false\n").unwrap();
            assert_eq!(
                find_git_top_level_pure_fs(&bare),
                Some(bare.clone()),
                "{config}"
            );
            assert!(
                resolve_verified_git_dirs_pure_fs(&bare).is_none(),
                "{config}"
            );
        }

        // Git does not discover these partial administrative shapes as bare repos.
        let partial = parent.join("partial.git");
        make_git_dir(&partial);
        std::fs::remove_dir(partial.join("refs/heads")).unwrap();
        std::fs::remove_dir(partial.join("refs")).unwrap();
        assert_eq!(find_git_top_level_pure_fs(&partial), Some(parent.clone()));
        std::fs::create_dir_all(partial.join("refs/heads")).unwrap();
        std::fs::remove_dir(partial.join("objects")).unwrap();
        assert_eq!(find_git_top_level_pure_fs(&partial), Some(parent.clone()));
        std::fs::create_dir(partial.join("objects")).unwrap();
        for bad_head in ["not a ref", "ref: other"] {
            std::fs::write(partial.join("HEAD"), bad_head).unwrap();
            assert_eq!(find_git_top_level_pure_fs(&partial), Some(parent.clone()));
        }
        // Git recognizes the empty refs/ prefix as an administrative boundary,
        // but B3 does not verify its unsupported symbolic HEAD.
        std::fs::write(partial.join("HEAD"), "ref: refs/\n").unwrap();
        assert_eq!(find_git_top_level_pure_fs(&partial), Some(partial.clone()));
        assert!(resolve_verified_git_dirs_pure_fs(&partial).is_none());
        for head in [
            "ref:refs/heads/main",
            "ref:\trefs/heads/main",
            "ref:  refs/heads/main",
        ] {
            std::fs::write(partial.join("HEAD"), head).unwrap();
            assert_eq!(find_git_top_level_pure_fs(&partial), Some(partial.clone()));
        }
        std::fs::write(partial.join("HEAD"), "a".repeat(40)).unwrap();
        assert_eq!(find_git_top_level_pure_fs(&partial), Some(partial));

        // A nearer .git marker remains the fail-closed boundary, even when malformed.
        std::fs::write(bare.join("config"), "[core]\nbare = true\n").unwrap();
        let malformed = bare.join("malformed");
        std::fs::create_dir_all(&malformed).unwrap();
        std::fs::write(malformed.join(".git"), "not a Git pointer\n").unwrap();
        assert_eq!(
            find_git_top_level_pure_fs(&malformed),
            Some(malformed.clone())
        );
        assert!(resolve_verified_git_dirs_pure_fs(&malformed).is_none());
    }

    #[test]
    fn c4_pure_fs_git_dirs_rejects_core_worktree_and_accepts_verified_submodule() {
        let base = std::env::temp_dir().join(format!("b3-c4-git-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let repo = base.join("repo");
        std::fs::create_dir_all(repo.join(".git/objects")).unwrap();
        std::fs::write(repo.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
        assert!(resolve_verified_git_dirs_pure_fs(&repo).is_some());

        // Custom core.worktree in .git/config must fail closed.
        std::fs::write(
            repo.join(".git/config"),
            "[core]\n\tworktree = ../detached\n",
        )
        .unwrap();
        assert!(
            resolve_verified_git_dirs_pure_fs(&repo).is_none(),
            "C4: custom core.worktree must fail closed"
        );
        let _ = std::fs::remove_file(repo.join(".git/config"));

        // Linked worktree without <gd>/HEAD must fail closed.
        let wt = base.join("wt");
        let wt_gd = repo.join(".git/worktrees/wt");
        std::fs::create_dir_all(&wt).unwrap();
        std::fs::create_dir_all(&wt_gd).unwrap();
        std::fs::write(wt.join(".git"), format!("gitdir: {}\n", wt_gd.display())).unwrap();
        std::fs::write(wt_gd.join("commondir"), "../..\n").unwrap();
        std::fs::write(
            wt_gd.join("gitdir"),
            format!("{}\n", wt.join(".git").display()),
        )
        .unwrap();
        assert!(
            resolve_verified_git_dirs_pure_fs(&wt).is_none(),
            "C4: linked worktree without HEAD must fail closed"
        );
        std::fs::write(wt_gd.join("HEAD"), "ref: refs/heads/wt\n").unwrap();
        assert!(resolve_verified_git_dirs_pure_fs(&wt).is_some());

        // Real Git submodule (.git/modules/<name> with mutual core.worktree backlink) is accepted.
        let sub = repo.join("libs/sub");
        let sub_gd = repo.join(".git/modules/libs/sub");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::create_dir_all(sub_gd.join("objects")).unwrap();
        std::fs::write(sub_gd.join("HEAD"), "ref: refs/heads/main\n").unwrap();
        std::fs::write(sub.join(".git"), "gitdir: ../../.git/modules/libs/sub\n").unwrap();
        std::fs::write(
            sub_gd.join("config"),
            "[core]\n\tworktree = ../../../../libs/sub\n",
        )
        .unwrap();
        assert!(
            resolve_verified_git_dirs_pure_fs(&sub).is_some(),
            "C4: genuine submodule with mutual core.worktree must resolve"
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    fn pr101b_h02_layout(tag: &str, config: &str, per_worktree: bool) {
        let temp = crate::guard::test_support::TempDirGuard::new(tag);
        let repo = temp.join("repo");
        let gd = repo.join(".git");
        std::fs::create_dir_all(gd.join("objects")).unwrap();
        std::fs::create_dir_all(gd.join("refs/heads")).unwrap();
        std::fs::create_dir_all(temp.join("alternate")).unwrap();
        std::fs::write(gd.join("HEAD"), "ref: refs/heads/main\n").unwrap();
        assert!(resolve_verified_git_dirs_pure_fs(&repo).is_some());
        let header = "[core]\nrepositoryformatversion = 0\nbare = false\n";
        std::fs::write(gd.join("config"), format!("{header}{config}")).unwrap();
        if per_worktree {
            std::fs::write(
                gd.join("config.worktree"),
                "[core]\nworktree = ../../alternate\n",
            )
            .unwrap();
        }
        assert!(
            resolve_verified_git_dirs_pure_fs(&repo).is_none(),
            "custom detached worktree must be rejected for {tag}"
        );
    }

    #[test]
    fn pr101b_h02_inline_core_worktree() {
        pr101b_h02_layout(
            "pr101b-inline",
            "[core] worktree = ../../alternate\n",
            false,
        );
    }

    #[test]
    fn pr101b_h02_per_worktree_config() {
        pr101b_h02_layout("pr101b-wtc", "[extensions]\nworktreeConfig = true\n", true);
    }

    fn pr101c_git_fixture(tag: &str) -> crate::guard::test_support::TempDirGuard {
        use crate::guard::test_support::{git_ok, TempDirGuard};

        let temp = TempDirGuard::new(tag);
        let root = temp.join("repo");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(temp.join("alternate")).unwrap();
        git_ok(&root, &["init", "-q"]);
        git_ok(&root, &["config", "user.name", "Test"]);
        git_ok(&root, &["config", "user.email", "test@example.invalid"]);
        git_ok(&root, &["commit", "--allow-empty", "-qm", "seed"]);
        let wt = temp.join("linked");
        git_ok(
            &root,
            &["worktree", "add", "--detach", wt.to_str().unwrap(), "HEAD"],
        );
        assert!(resolve_verified_git_dirs_pure_fs(&root).is_some());
        assert!(resolve_verified_git_dirs_pure_fs(&wt).is_some());
        temp
    }

    #[test]
    fn pr101c_h02_read_active_linked_worktree_config() {
        use crate::guard::test_support::git_ok;

        let tmp = pr101c_git_fixture("pr101c-h02-linked");
        let root = tmp.join("repo");
        let wt = tmp.join("linked");
        let alt = tmp.join("alternate");
        git_ok(
            &root,
            &["config", "--local", "extensions.worktreeConfig", "true"],
        );
        git_ok(
            &wt,
            &[
                "config",
                "--worktree",
                "core.worktree",
                alt.to_str().unwrap(),
            ],
        );
        let actual = git_ok(&wt, &["rev-parse", "--show-toplevel"]);
        assert_eq!(
            std::fs::canonicalize(actual).unwrap(),
            alt.canonicalize().unwrap()
        );
        assert!(resolve_verified_git_dirs_pure_fs(&root).is_some());
        assert!(
            resolve_verified_git_dirs_pure_fs(&wt).is_none(),
            "a detached core.worktree in the linked gitdir must be detected"
        );
    }

    #[test]
    fn pr101c_h02_primary_settings_are_not_inherited_by_linked_worktree() {
        use crate::guard::test_support::git_ok;

        let tmp = pr101c_git_fixture("pr101c-h02-primary");
        let root = tmp.join("repo");
        let wt = tmp.join("linked");
        let alt = tmp.join("alternate");
        git_ok(
            &root,
            &["config", "--local", "extensions.worktreeConfig", "true"],
        );
        git_ok(
            &root,
            &[
                "config",
                "--worktree",
                "core.worktree",
                alt.to_str().unwrap(),
            ],
        );
        let actual = git_ok(&wt, &["rev-parse", "--show-toplevel"]);
        assert_eq!(
            std::fs::canonicalize(actual).unwrap(),
            wt.canonicalize().unwrap()
        );
        assert!(resolve_verified_git_dirs_pure_fs(&root).is_none());
        assert!(resolve_verified_git_dirs_pure_fs(&wt).is_some());
    }

    fn pr101r5_active_git_worktree_config(flag: &str) {
        use crate::guard::test_support::git_ok;

        let tmp = pr101c_git_fixture("pr101r5-config");
        let root = tmp.join("repo");
        let wt = tmp.join("linked");
        let alt = tmp.join("alternate");
        let cfg = root.join(".git/config");
        let text = std::fs::read_to_string(&cfg).unwrap();
        std::fs::write(&cfg, format!("{text}\n[extensions]\n\t{flag}\n")).unwrap();
        git_ok(
            &wt,
            &[
                "config",
                "--worktree",
                "core.worktree",
                alt.to_str().unwrap(),
            ],
        );
        let actual = git_ok(&wt, &["rev-parse", "--show-toplevel"]);
        assert_eq!(
            std::fs::canonicalize(actual).unwrap(),
            alt.canonicalize().unwrap(),
            "control for {flag}"
        );
        assert!(resolve_verified_git_dirs_pure_fs(&root).is_some());
        assert!(
            resolve_verified_git_dirs_pure_fs(&wt).is_none(),
            "the linked checkout has an active detached core.worktree with {flag}"
        );
    }

    #[test]
    fn pr101r5_valueless_git_boolean_enables_config() {
        pr101r5_active_git_worktree_config("worktreeConfig");
    }

    #[test]
    fn pr101r5_numeric_git_boolean_enables_config() {
        pr101r5_active_git_worktree_config("worktreeConfig = 2");
    }

    #[test]
    fn pr101r6_hex_git_boolean_enables_linked_config() {
        pr101r5_active_git_worktree_config("worktreeConfig = 0x1");
    }

    #[test]
    fn pr101r7_git_boolean_rejects_out_of_range_and_repeated_signs() {
        use crate::guard::test_support::git_ok;

        // Unit checks against Git 32-bit signed integer semantics (INT_MIN..=INT_MAX)
        assert_eq!(parse_git_config_bool("1g"), Some(true));
        assert_eq!(parse_git_config_bool("-1g"), Some(true));
        assert_eq!(parse_git_config_bool("2147483647"), Some(true));
        assert_eq!(parse_git_config_bool("-2147483648"), Some(true));
        assert_eq!(parse_git_config_bool("0x7fffffff"), Some(true));
        assert_eq!(parse_git_config_bool("+1"), Some(true));
        assert_eq!(parse_git_config_bool("-0"), Some(false));

        for invalid in [
            "2g",
            "2147483648",
            "-2147483649",
            "++1",
            "--1",
            "+-1",
            "-+1",
            "0x+1",
            "0+1",
            "0x80000000",
        ] {
            assert_eq!(
                parse_git_config_bool(invalid),
                None,
                "invalid Git boolean `{invalid}` must fail closed"
            );
        }

        // End-to-end check with real Git: when Git rejects extensions.worktreeConfig,
        // resolve_verified_git_dirs_pure_fs must also refuse verification (fail closed).
        for bad_val in ["2g", "2147483648", "-2147483649", "++1"] {
            let tmp = pr101c_git_fixture("pr101r7-bad-bool");
            let root = tmp.join("repo");
            let wt = tmp.join("linked");
            let cfg = root.join(".git/config");
            let text = std::fs::read_to_string(&cfg).unwrap();
            std::fs::write(
                &cfg,
                format!("{text}\n[extensions]\n\tworktreeConfig = {bad_val}\n"),
            )
            .unwrap();
            let git_res = std::process::Command::new("git")
                .args(["rev-parse", "--show-toplevel"])
                .current_dir(&wt)
                .output()
                .unwrap();
            assert_eq!(
                git_res.status.code(),
                Some(128),
                "real Git should reject worktreeConfig = {bad_val}"
            );
            assert!(
                resolve_verified_git_dirs_pure_fs(&wt).is_none(),
                "pure-FS resolver must fail closed for Git-rejected worktreeConfig = {bad_val}"
            );
            assert!(
                resolve_verified_git_dirs_pure_fs(&root).is_none(),
                "pure-FS resolver must fail closed on main root too for worktreeConfig = {bad_val}"
            );
        }

        // Positive control: 1g is accepted by both real Git and pure-FS resolver.
        let tmp = pr101c_git_fixture("pr101r7-valid-1g");
        let root = tmp.join("repo");
        let wt = tmp.join("linked");
        let cfg = root.join(".git/config");
        let text = std::fs::read_to_string(&cfg).unwrap();
        std::fs::write(
            &cfg,
            format!("{text}\n[extensions]\n\tworktreeConfig = 1g\n"),
        )
        .unwrap();
        let actual = git_ok(&wt, &["rev-parse", "--show-toplevel"]);
        assert_eq!(
            std::fs::canonicalize(actual).unwrap(),
            wt.canonicalize().unwrap()
        );
        assert!(resolve_verified_git_dirs_pure_fs(&wt).is_some());
    }

    #[test]
    fn pr101r6_scaled_git_boolean_enables_linked_config() {
        pr101r5_active_git_worktree_config("worktreeConfig = 1k");
    }

    #[test]
    fn pr101c_h02_disabled_extension_ignores_inactive_worktree_config() {
        use crate::guard::test_support::git_ok;

        let tmp = pr101c_git_fixture("pr101c-h02-inactive");
        let root = tmp.join("repo");
        git_ok(
            &root,
            &["config", "--local", "extensions.worktreeConfig", "false"],
        );
        std::fs::write(
            root.join(".git/config.worktree"),
            "[core]\nworktree = ../../alternate\n",
        )
        .unwrap();
        let actual = git_ok(&root, &["rev-parse", "--show-toplevel"]);
        assert_eq!(
            std::fs::canonicalize(actual).unwrap(),
            root.canonicalize().unwrap()
        );
        assert!(resolve_verified_git_dirs_pure_fs(&root).is_some());
    }

    #[test]
    fn pr101r9_continuation_cannot_hide_a_detached_core_worktree() {
        use crate::guard::test_support::git_ok;

        let tmp = pr101c_git_fixture("pr101r9-continuation");
        let root = tmp.join("repo");
        let cfg = root.join(".git/config");
        let original = std::fs::read_to_string(&cfg).unwrap();
        // Git joins the physical lines into "editor = test[alias]" under [core].
        let extra = "[core]\n  editor = test\\\n[alias]\n  worktree = ../../alternate\n";
        std::fs::write(&cfg, format!("{original}\n{extra}")).unwrap();
        assert_eq!(
            git_ok(&root, &["config", "--get", "core.editor"]),
            "test[alias]"
        );
        let actual = git_ok(&root, &["rev-parse", "--show-toplevel"]);
        assert_eq!(
            std::fs::canonicalize(actual).unwrap(),
            tmp.join("alternate").canonicalize().unwrap()
        );
        assert!(resolve_verified_git_dirs_pure_fs(&root).is_none());

        std::fs::write(&cfg, original).unwrap();
        assert!(resolve_verified_git_dirs_pure_fs(&root).is_some());
    }

    #[test]
    fn pr101r9_invalid_identity_config_must_not_verify() {
        let tmp = pr101c_git_fixture("pr101r9-values");
        let root = tmp.join("repo");
        let cfg = root.join(".git/config");
        let original = std::fs::read_to_string(&cfg).unwrap();
        let env: [(&str, &str); 0] = [];
        for (extra, valid) in [
            ("[extensions]\nworktreeConfig = \"yes\" # enabled", true),
            ("[extensions]\nworktreeConfig = \"true \"", false),
            ("[extensions]\nworktreeConfig = \" false\"", false),
            ("[core]\nworktree", false),
        ] {
            std::fs::write(&cfg, format!("{original}\n{extra}\n")).unwrap();
            let result = run_git(&root, &["rev-parse", "--show-toplevel"], &env, None).unwrap();
            assert_eq!(result.exit_code == 0, valid, "Git control for {extra:?}");
            assert_eq!(
                resolve_verified_git_dirs_pure_fs(&root).is_some(),
                valid,
                "pure FS resolver and Git disagree for {extra:?}"
            );
        }
    }

    #[test]
    fn pr101r10_inline_comment_backslash_does_not_continue_a_value() {
        use crate::guard::test_support::git_ok;

        let tmp = pr101c_git_fixture("pr101r10-comments");
        let root = tmp.join("repo");
        let cfg = root.join(".git/config");
        let original = std::fs::read_to_string(&cfg).unwrap();
        for marker in ['#', ';'] {
            for quoted in [true, false] {
                let value = if quoted {
                    format!("\"test {marker} note\"")
                } else {
                    format!("test {marker} note")
                };
                let extra = format!("[core]\n  editor = {value}\\\n  worktree = ../../alternate\n");
                std::fs::write(&cfg, format!("{original}\n{extra}")).unwrap();

                // Inside quotes the marker is data. Outside quotes it starts a comment.
                let actual = git_ok(&root, &["rev-parse", "--show-toplevel"]);
                let expected = if quoted {
                    root.clone()
                } else {
                    tmp.join("alternate")
                };
                assert_eq!(
                    std::fs::canonicalize(actual).unwrap(),
                    expected.canonicalize().unwrap(),
                    "Git control for {extra:?}"
                );
                assert_eq!(
                    resolve_verified_git_dirs_pure_fs(&root).is_some(),
                    quoted,
                    "pure FS disagrees with Git for {extra:?}"
                );
            }
        }
        // Additional edge cases: escaped quote inside quoted value, multi-line quoted `#`,
        // and quoted value followed by inline `#` comment ending with `\`.
        let cases: &[(&str, bool)] = &[
            (
                "[core]\n  editor = \"test \\\" # note\"\\\n  worktree = ../../alternate\n",
                true,
            ),
            (
                "[core]\n  editor = \"line1\\\n# still quoted\\\n  worktree = ../../alternate\"\n",
                true,
            ),
            (
                "[core]\n  editor = \"test\" # comment\\\n  worktree = ../../alternate\n",
                false,
            ),
        ];
        for (extra, expect_root_valid) in cases {
            std::fs::write(&cfg, format!("{original}\n{extra}")).unwrap();
            let actual = git_ok(&root, &["rev-parse", "--show-toplevel"]);
            let expected = if *expect_root_valid {
                root.clone()
            } else {
                tmp.join("alternate")
            };
            assert_eq!(
                std::fs::canonicalize(actual).unwrap(),
                expected.canonicalize().unwrap(),
                "Git control for {extra:?}"
            );
            assert_eq!(
                resolve_verified_git_dirs_pure_fs(&root).is_some(),
                *expect_root_valid,
                "pure FS disagrees with Git for {extra:?}"
            );
        }
    }

    #[test]
    fn r002_git_config_parser_hardening() {
        let tmp = crate::guard::test_support::TempDirGuard::new("r002-git-cfg");
        let gd = tmp.join("gd");
        std::fs::create_dir_all(&gd).unwrap();
        let cfg = gd.join("config");

        // Fail closed on [include], [includeIf "..."], unclosed [, and malformed quoted values.
        for bad_cfg in [
            "[include]\n\tpath = extra.cfg\n",
            "[INCLUDE]\n\tpath = extra.cfg\n",
            "[include \"sub\"]\n\tpath = extra.cfg\n",
            "[include.path]\n\tpath = extra.cfg\n",
            "[includeIf \"gitdir:/tmp/\"]\n\tpath = extra.cfg\n",
            "[IncludeIf \"gitdir:a]b\"]\n\tpath = extra.cfg\n",
            "[includeif]\n\tpath = extra.cfg\n",
            "[foo] [include]\npath = x\n",
            "\u{FEFF}[include]\npath = x\n",
            "[core\n\tworktree = ../other\n",
            "[remote \"unclosed]\n\turl = x\n",
            "[extensions]\n\tworktreeConfig = \"false#bad\"\n",
            "[extensions]\n\tworktreeConfig = \"0;junk\"\n",
            "[extensions]\n\tworktreeConfig = \"false\n",
            "[extensions]\n\tworktreeConfig = \"false\"junk\n",
            "[core]\n\tworktree = \"../unclosed\n",
            "[core]\n\tworktree = \"../ok\"junk\n",
            "[core]\n\tworktree = ../a\"b\n",
        ] {
            std::fs::write(&cfg, bad_cfg).unwrap();
            assert_eq!(
                read_git_core_worktree(&gd, &gd),
                None,
                "expected fail-closed None for config:\n{bad_cfg}"
            );
        }

        // Quoted core.worktree preserves `#`, `;`, and escaped quotes/backslashes; trailing
        // comments outside quotes are stripped.
        std::fs::write(
            &cfg,
            "[core]\n\tworktree = \"../dir#1;two\\\"three\\\\four\" # trailing ok\n",
        )
        .unwrap();
        assert_eq!(
            read_git_core_worktree(&gd, &gd),
            Some(Some("../dir#1;two\"three\\four".to_string()))
        );

        // Positive controls: clean config, unquoted trailing comment, quoted boolean + comment,
        // and valid non-include subsection header.
        std::fs::write(
            &cfg,
            "[core]\n\trepositoryformatversion = 0\n\tbare = false # ok\n[remote \"origin\"]\n\turl = https://example.com/repo.git\n[extensions]\n\tworktreeConfig = false # ok\n",
        )
        .unwrap();
        assert_eq!(read_git_core_worktree(&gd, &gd), Some(None));

        std::fs::write(
            &cfg,
            "[core]\n\trepositoryformatversion = 0\n[extensions]\n\tworktreeConfig = \"false\" ; ok\n",
        )
        .unwrap();
        assert_eq!(read_git_core_worktree(&gd, &gd), Some(None));

        // Chained section headers on one line must all be parsed.
        std::fs::write(&cfg, "[foo] [core]\nworktree = ../other\n").unwrap();
        assert_eq!(
            read_git_core_worktree(&gd, &gd),
            Some(Some("../other".to_string()))
        );

        // Subsection on [core "..."] must not match plain [core] worktree.
        std::fs::write(&cfg, "[core \"sub\"]\n\tworktree = ../ignored\n").unwrap();
        assert_eq!(read_git_core_worktree(&gd, &gd), Some(None));
    }
}
