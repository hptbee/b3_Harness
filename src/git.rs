use std::collections::HashSet;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use crate::error::{fail, B3Error};
use crate::fs::{
    has_control_chars, has_reparse_in_path_steps, is_reparse_or_symlink, is_unc_or_network_path,
    next_tmp_suffix, normalize_path_value, resolve_unresolved_path, test_checkpoint_path,
    test_path_match, test_secret_path,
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
        for shim_name in ["git.cmd", "git.bat"] {
            let shim = dir.join(shim_name);
            if shim.is_file() {
                return Some(shim);
            }
        }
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
        for arg in git_args {
            let s = arg.as_ref().to_string_lossy();
            if s == "--" {
                break;
            }
            if s == "grep" {
                use_lit_ps = false;
                break;
            }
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
    if paths.is_empty() {
        return Ok(());
    }
    for chunk in paths.chunks(50) {
        let mut args: Vec<OsString> = base_args.iter().map(OsString::from).collect();
        for p in chunk {
            args.push(OsString::from(p));
        }
        let res = run_git(root, &args, env_map, None)?;
        if res.exit_code != 0 {
            return Err(fail(
                format!("{fail_prefix}: {fail_label}: {}", git_err_detail(&res)),
                1,
            ));
        }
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
        std::io::copy(&mut src, &mut dst)
            .map_err(|e| fail(format!("{fail_prefix}: failed to copy git index: {e}"), 1))?;
    }

    let env_map = [(
        OsString::from("GIT_INDEX_FILE"),
        tmp_guard.path.as_os_str().to_os_os_string_or_lossy(),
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
    let resolved = crate::fs::expand_windows_long_path(&resolved);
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

/// Computes canonical Git blob OID for UTF-8 `text` in-process (`SHA1("blob <len>\0" + text)`).
pub fn git_hash_text(text: &str) -> Result<String, B3Error> {
    let header = format!("blob {}\0", text.len());
    let mut buf = Vec::with_capacity(header.len() + text.len());
    buf.extend_from_slice(header.as_bytes());
    buf.extend_from_slice(text.as_bytes());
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

pub fn resolve_auto_base_sha(root: &Path, ignored_paths: &[String]) -> Result<String, B3Error> {
    Ok(resolve_auto_base_sha_with_untracked(root, ignored_paths)?.0)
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

fn parse_git_core_worktree(config_text: &str) -> Option<String> {
    let mut in_core = false;
    for raw_line in config_text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            let section = line[1..line.len() - 1].trim();
            in_core = section.eq_ignore_ascii_case("core");
            continue;
        }
        if in_core {
            if let Some((k, v)) = line.split_once('=') {
                if k.trim().eq_ignore_ascii_case("worktree") {
                    let val = v.trim();
                    let unquoted = val
                        .strip_prefix('"')
                        .and_then(|s| s.strip_suffix('"'))
                        .unwrap_or(val);
                    return Some(unquoted.to_string());
                }
            }
        }
    }
    None
}

/// Bounded pure-FS upward walk (0 Git subprocesses) to locate the enclosing worktree/repo root
/// containing a non-reparse `.git` entry (within 64 parent hops).
pub fn find_git_top_level_pure_fs(start: &Path) -> Option<PathBuf> {
    if has_reparse_in_path_steps(start, start) {
        return None;
    }
    let mut cur = Some(start);
    for _ in 0..64 {
        let dir = cur?;
        if is_reparse_or_symlink(dir) {
            return None;
        }
        let dot_git = dir.join(".git");
        if std::fs::symlink_metadata(&dot_git).is_ok() {
            if is_reparse_or_symlink(&dot_git) {
                return None;
            }
            return Some(dir.to_path_buf());
        }
        cur = dir.parent();
    }
    None
}

/// Pure-FS verified resolver (0 Git subprocesses) for a repository/worktree's common Git directory.
/// Verifies `.git`, `gitdir`, `commondir`, structural `worktrees/<name>` ancestry, and mutual backlink.
pub fn resolve_verified_git_common_dir_pure_fs(repo_root: &Path) -> Option<PathBuf> {
    let dot_git = repo_root.join(".git");
    if is_reparse_or_symlink(&dot_git) {
        return None;
    }
    let meta = match std::fs::symlink_metadata(&dot_git) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if !is_reparse_or_symlink(repo_root) && is_valid_git_dir_pure_fs(repo_root) {
                return Some(repo_root.to_path_buf());
            }
            return None;
        }
        Err(_) => return None,
    };
    if meta.is_dir() {
        return is_valid_git_dir_pure_fs(&dot_git).then_some(dot_git);
    }
    if !meta.is_file() || meta.len() > 4096 {
        return None;
    }

    let content = crate::fs::read_small_nonlink_file(&dot_git)?;
    let gd_raw = content.trim().strip_prefix("gitdir:")?.trim();
    if gd_raw.is_empty()
        || has_control_chars(gd_raw)
        || is_unc_or_network_path(gd_raw, Path::new(gd_raw))
        || has_reparse_in_path_steps(repo_root, Path::new(gd_raw))
    {
        return None;
    }
    let gd = resolve_unresolved_path(repo_root, gd_raw);
    if has_reparse_in_path_steps(repo_root, &gd) || !gd.is_dir() {
        return None;
    }

    let common_file = gd.join("commondir");
    if std::fs::symlink_metadata(&common_file).is_ok() {
        let cd_raw = crate::fs::read_small_nonlink_file(&common_file)?;
        let cd_trim = cd_raw.trim();
        if cd_trim.is_empty()
            || has_control_chars(cd_trim)
            || is_unc_or_network_path(cd_trim, Path::new(cd_trim))
            || has_reparse_in_path_steps(&gd, Path::new(cd_trim))
        {
            return None;
        }
        let common_dir = resolve_unresolved_path(&gd, cd_trim);
        if has_reparse_in_path_steps(&gd, &common_dir) || !is_valid_git_dir_pure_fs(&common_dir) {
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
        let back_raw = crate::fs::read_small_nonlink_file(&gd.join("gitdir"))?;
        let back_trim = back_raw.trim();
        if back_trim.is_empty()
            || has_control_chars(back_trim)
            || is_unc_or_network_path(back_trim, Path::new(back_trim))
        {
            return None;
        }
        let back_target = resolve_unresolved_path(&gd, back_trim);
        if crate::fs::norm_cmp_path(&back_target) != crate::fs::norm_cmp_path(&dot_git) {
            return None;
        }
        return Some(common_dir);
    }

    if !is_valid_git_dir_pure_fs(&gd) {
        return None;
    }
    // Non-commondir `.git` file (e.g., submodule or `--separate-git-dir`): require verified mutual backlink
    // via `<gd>/gitdir` -> `dot_git` OR `[core] worktree` in `<gd>/config` -> `repo_root`.
    let back = gd.join("gitdir");
    let mut verified_backlink = false;
    if std::fs::symlink_metadata(&back).is_ok() {
        let back_raw = crate::fs::read_small_nonlink_file(&back)?;
        let back_trim = back_raw.trim();
        if back_trim.is_empty()
            || has_control_chars(back_trim)
            || is_unc_or_network_path(back_trim, Path::new(back_trim))
        {
            return None;
        }
        let back_target = resolve_unresolved_path(&gd, back_trim);
        if crate::fs::norm_cmp_path(&back_target) == crate::fs::norm_cmp_path(&dot_git) {
            verified_backlink = true;
        }
    }
    if !verified_backlink {
        let cfg_raw = crate::fs::read_small_nonlink_file(&gd.join("config"))?;
        let wt_raw = parse_git_core_worktree(&cfg_raw)?;
        let wt_trim = wt_raw.trim();
        if wt_trim.is_empty()
            || has_control_chars(wt_trim)
            || is_unc_or_network_path(wt_trim, Path::new(wt_trim))
            || has_reparse_in_path_steps(&gd, Path::new(wt_trim))
        {
            return None;
        }
        let wt_target = resolve_unresolved_path(&gd, wt_trim);
        if crate::fs::norm_cmp_path(&wt_target) != crate::fs::norm_cmp_path(repo_root) {
            return None;
        }
        verified_backlink = true;
    }
    verified_backlink.then_some(gd)
}

trait OsStrExtHelper {
    fn to_os_os_string_or_lossy(&self) -> OsString;
}

impl OsStrExtHelper for OsStr {
    fn to_os_os_string_or_lossy(&self) -> OsString {
        self.to_os_string()
    }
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
}
