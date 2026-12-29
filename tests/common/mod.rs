#![allow(dead_code)]

pub mod prop;

use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

type StateRootCacheKey = (PathBuf, Option<PathBuf>);

static COMMON_SEQ: AtomicU64 = AtomicU64::new(0);
static SEED_REPO: OnceLock<(PathBuf, String)> = OnceLock::new();
static DEFAULT_TEST_STATE_DIR: OnceLock<PathBuf> = OnceLock::new();
static TEST_STATE_ROOT_CACHE: OnceLock<Mutex<HashMap<StateRootCacheKey, PathBuf>>> =
    OnceLock::new();

/// A fixture that intentionally models a non-repository must not inherit a
/// real or malformed Git ancestor from the test runner's temporary root.
fn neutral_fixture_base(candidates: &[PathBuf]) -> Option<PathBuf> {
    fn absent(path: &Path) -> bool {
        matches!(fs::symlink_metadata(path), Err(e) if e.kind() == std::io::ErrorKind::NotFound)
    }
    let cwd = std::env::current_dir().ok()?;
    for candidate in candidates {
        if b3::fs::has_reparse_in_path_steps(&cwd, candidate) {
            continue;
        }
        let Ok(canonical) = fs::canonicalize(candidate) else {
            continue;
        };
        #[cfg(windows)]
        let canonical = PathBuf::from(b3::fs::normalize_abs_path_str(&canonical));
        if !canonical.is_dir() || b3::fs::has_reparse_in_path_steps(&cwd, &canonical) {
            continue;
        }
        if canonical.ancestors().all(|ancestor| {
            absent(&ancestor.join(".git"))
                && (absent(&ancestor.join("HEAD"))
                    || (absent(&ancestor.join("objects")) && absent(&ancestor.join("refs"))))
        }) {
            return Some(canonical);
        }
    }
    None
}

fn neutral_temp_candidates() -> Vec<PathBuf> {
    let mut candidates = vec![std::env::temp_dir()];
    #[cfg(unix)]
    candidates.extend([PathBuf::from("/tmp"), PathBuf::from("/var/tmp")]);
    #[cfg(target_os = "macos")]
    candidates.extend([
        PathBuf::from("/private/tmp"),
        PathBuf::from("/private/var/tmp"),
    ]);
    #[cfg(windows)]
    {
        if let Some(base) = std::env::var_os("LOCALAPPDATA") {
            candidates.push(PathBuf::from(base).join("Temp"));
        }
        if let Some(base) = std::env::var_os("SystemRoot") {
            candidates.push(PathBuf::from(base).join("Temp"));
        }
    }
    candidates
}
pub fn assert_neutral_fixture_allocator() {
    let root = TempDirGuard::new_non_git("neutral-allocator-control");
    let configured = root.path.join("configured");
    let placeholder = configured.join("placeholder");
    let valid = configured.join("valid");
    let bare = configured.join("bare");
    let fallback = root.path.join("fallback");
    for dir in [&placeholder, &valid, &bare, &fallback] {
        fs::create_dir_all(dir).unwrap();
    }
    fs::create_dir(placeholder.join(".git")).unwrap();
    fs::create_dir_all(valid.join(".git/objects")).unwrap();
    fs::write(valid.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
    fs::create_dir(bare.join("objects")).unwrap();
    fs::write(bare.join("HEAD"), "ref: refs/heads/main\n").unwrap();
    let want = |p: &Path| {
        let c = fs::canonicalize(p).unwrap();
        #[cfg(windows)]
        let c = PathBuf::from(b3::fs::normalize_abs_path_str(&c));
        c
    };
    assert_eq!(
        neutral_fixture_base(&[configured.clone(), fallback.clone()]),
        Some(want(&configured))
    );
    for hostile in [placeholder, valid, bare] {
        let nested = hostile.join("nested");
        fs::create_dir(&nested).unwrap();
        assert_eq!(
            neutral_fixture_base(&[nested.clone(), fallback.clone()]),
            Some(want(&fallback))
        );
        assert!(neutral_fixture_base(&[nested]).is_none());
    }
    assert!(neutral_fixture_base(&[root.path.join("absent")]).is_none());
    let linked = root.path.join("linked");
    create_dir_link(&linked, &fallback);
    assert!(neutral_fixture_base(&[linked]).is_none());
}
fn canonical_temp_base() -> PathBuf {
    let td = std::env::temp_dir();
    #[cfg(windows)]
    if let Ok(canon) = fs::canonicalize(&td) {
        let s = canon.to_string_lossy();
        if !s.starts_with(r"\\?\UNC\") {
            if let Some(stripped) = s.strip_prefix(r"\\?\") {
                return PathBuf::from(stripped);
            }
        }
        return canon;
    }
    td
}

pub fn default_test_state_dir() -> &'static Path {
    DEFAULT_TEST_STATE_DIR.get_or_init(|| {
        let dir = canonical_temp_base().join(format!("b3-test-state-root-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        dir
    })
}

pub fn ensure_test_run_dir(repo: &Path, state_dir: Option<&Path>, ns: &str) -> PathBuf {
    let key = (repo.to_path_buf(), state_dir.map(Path::to_path_buf));
    let cache = TEST_STATE_ROOT_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let cached_root = cache
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&key)
        .cloned();
    if let Some(state_root) = cached_root {
        if let Some(run_id) = b3::guard::runs::active_worktree_run_id_pure_fs(&state_root, repo, ns)
        {
            let candidate = state_root.join(ns).join("runs").join(&run_id);
            if candidate.is_dir() {
                return candidate;
            }
        }
    }

    let sd: &Path = state_dir.unwrap_or_else(|| default_test_state_dir());
    let sd_str = sd.to_string_lossy();
    let repo_str = repo.to_string_lossy();
    let (c, out, _) = run_b3_env(
        &[
            "guard",
            "resolve-run",
            "--repo-root",
            &repo_str,
            "--namespace",
            ns,
        ],
        None,
        &[("B3_STATE_DIR", sd_str.as_ref())],
        &[],
    );
    let resolved = if c == 0 && !out.trim().is_empty() {
        PathBuf::from(out.trim())
    } else {
        let (nc, nout, nerr) = run_b3_env(
            &[
                "guard",
                "new-run",
                "--repo-root",
                &repo_str,
                "--slug",
                "test",
                "--namespace",
                ns,
            ],
            None,
            &[("B3_STATE_DIR", sd_str.as_ref())],
            &[],
        );
        assert_eq!(nc, 0, "new-run failed: {nout}\n{nerr}");
        let (rc, rout, rerr) = run_b3_env(
            &[
                "guard",
                "resolve-run",
                "--repo-root",
                &repo_str,
                "--run-id",
                nout.trim(),
                "--namespace",
                ns,
            ],
            None,
            &[("B3_STATE_DIR", sd_str.as_ref())],
            &[],
        );
        assert_eq!(rc, 0, "resolve-run failed: {rout}\n{rerr}");
        PathBuf::from(rout.trim())
    };
    if let Some(state_root) = resolved
        .parent()
        .and_then(Path::parent)
        .and_then(Path::parent)
    {
        cache
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(key, state_root.to_path_buf());
    }
    resolved
}

pub fn canonical_test_artifact(repo: &Path, rel: &str) -> String {
    let run_dir = ensure_test_run_dir(repo, None, "ship");
    format!(
        "{}/{}",
        run_dir.to_string_lossy().replace('\\', "/"),
        rel.trim_start_matches('/')
    )
}

pub fn b3_bin() -> &'static str {
    env!("CARGO_BIN_EXE_b3")
}

// Only isolated copied-executable fixtures use this. Linux can temporarily
// reject exec while a writable handle is still open on the copied inode.
// Retry only the exact spawn I/O error; every completed child is final.
pub fn copied_executable_output(command: &mut Command) -> std::io::Result<std::process::Output> {
    retry_copied_executable_output(
        cfg!(target_os = "linux"),
        || command.output(),
        std::thread::sleep,
    )
}

// Injectable operation and delay keep the retry-policy controls deterministic.
pub fn retry_copied_executable_output(
    linux: bool,
    mut output: impl FnMut() -> std::io::Result<std::process::Output>,
    mut wait: impl FnMut(std::time::Duration),
) -> std::io::Result<std::process::Output> {
    // Linux ETXTBSY is errno 26; no newer ErrorKind or libc dependency.
    let mut delays = [20, 40, 80, 160, 320].into_iter();
    loop {
        let result = output();
        if linux && matches!(&result, Err(err) if err.raw_os_error() == Some(26)) {
            if let Some(ms) = delays.next() {
                wait(std::time::Duration::from_millis(ms));
                continue;
            }
        }
        return result;
    }
}

pub fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

pub struct TempDirGuard {
    pub path: PathBuf,
}

impl TempDirGuard {
    pub fn new_non_git(prefix: &str) -> Self {
        let base = neutral_fixture_base(&neutral_temp_candidates())
            .expect("no verified neutral temporary fixture base");
        let seq = COMMON_SEQ.fetch_add(1, Ordering::Relaxed);
        let path = base.join(format!("b3-test-{prefix}-{}-{seq}", std::process::id()));
        fs::create_dir(&path).expect("create isolated non-Git fixture");
        eprintln!("non-Git fixture {prefix}: {}", path.display());
        Self { path }
    }
    pub fn new(prefix: &str) -> Self {
        let seq = COMMON_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir =
            canonical_temp_base().join(format!("b3-test-{prefix}-{}-{seq}", std::process::id()));
        if dir.exists() {
            let _ = b3::fs::remove_dir_tree_safely(&dir);
        }
        fs::create_dir_all(&dir).expect("create temp dir");
        Self { path: dir }
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = b3::fs::remove_dir_tree_safely(&self.path);
    }
}

pub fn norm_lf(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes)
        .replace("\r\n", "\n")
        .trim_end_matches('\n')
        .to_string()
}

pub fn run_b3(args: &[&str]) -> (i32, String, String) {
    run_b3_env(args, None, &[], &[])
}

pub fn run_b3_env(
    args: &[&str],
    cwd: Option<&Path>,
    envs: &[(&str, &str)],
    unset: &[&str],
) -> (i32, String, String) {
    let mut cmd = Command::new(b3_bin());
    cmd.args(args);
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    for k in unset {
        cmd.env_remove(k);
    }
    let has_personal = envs.iter().any(|(k, _)| *k == "B3_CONFIG_PERSONAL");
    let has_state_dir =
        envs.iter().any(|(k, _)| *k == "B3_STATE_DIR") || unset.contains(&"B3_STATE_DIR");
    if !has_state_dir {
        if has_personal {
            cmd.env_remove("B3_STATE_DIR");
        } else {
            cmd.env("B3_STATE_DIR", default_test_state_dir());
        }
    }
    for (k, v) in envs {
        cmd.env(k, v);
    }
    let out = cmd.output().expect("execute b3 binary");
    (
        out.status.code().unwrap_or(-1),
        norm_lf(&out.stdout),
        norm_lf(&out.stderr),
    )
}

pub fn run_cmd_stdin(
    prog: &str,
    args: &[&str],
    cwd: Option<&Path>,
    stdin_data: &str,
    envs: &[(&str, &str)],
    unset: &[&str],
) -> (i32, String, String) {
    let mut cmd = Command::new(prog);
    cmd.args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    for k in unset {
        cmd.env_remove(k);
    }
    for (k, v) in envs {
        cmd.env(k, v);
    }
    let mut child = cmd.spawn().unwrap_or_else(|e| panic!("spawn {prog}: {e}"));
    {
        use std::io::{ErrorKind, Write};
        let mut sin = child.stdin.take().expect("stdin");
        if let Err(e) = sin.write_all(stdin_data.as_bytes()) {
            if e.kind() != ErrorKind::BrokenPipe {
                panic!("write stdin: {e}");
            }
        }
    }
    let out = child.wait_with_output().expect("wait child");
    (
        out.status.code().unwrap_or(-1),
        norm_lf(&out.stdout),
        norm_lf(&out.stderr),
    )
}

pub fn run_b3_stdin(
    args: &[&str],
    cwd: Option<&Path>,
    stdin_data: &str,
    envs: &[(&str, &str)],
    unset: &[&str],
) -> (i32, String, String) {
    run_cmd_stdin(b3_bin(), args, cwd, stdin_data, envs, unset)
}

/// Canonical absolute path for a test-logical `.b3/ship/...` or `.b3/research-ship/...` artifact.
pub fn state_path(repo: &Path, logical_rel: &str) -> String {
    let rel = logical_rel.replace('\\', "/");
    let (ns, rest) = if let Some(r) = rel.strip_prefix(".b3/research-ship/") {
        ("research-ship", r.to_string())
    } else if let Some(r) = rel.strip_prefix(".b3/ship/") {
        ("ship", r.to_string())
    } else {
        return logical_rel.to_string();
    };
    let run_dir = ensure_test_run_dir(repo, None, ns);
    format!(
        "{}/evidence/{}",
        run_dir.to_string_lossy().replace('\\', "/"),
        rest.replace('/', "_")
    )
}

fn combine_b3_output(code: i32, out: String, err: String) -> (i32, String, String) {
    let msg = if err.is_empty() {
        out
    } else if out.is_empty() {
        err
    } else {
        format!("{out}\n{err}")
    };
    (code, msg.clone(), msg)
}

pub fn run_b3_combined(args: &[&str]) -> (i32, String, String) {
    let (c, out, err) = run_b3(args);
    combine_b3_output(c, out, err)
}

pub fn run_b3_env_combined(
    args: &[&str],
    cwd: Option<&Path>,
    envs: &[(&str, &str)],
    unset: &[&str],
) -> (i32, String, String) {
    let (c, out, err) = run_b3_env(args, cwd, envs, unset);
    combine_b3_output(c, out, err)
}

pub fn prepend_path_env(dir: &Path) -> String {
    let cur = std::env::var_os("PATH").unwrap_or_default();
    let mut parts = vec![dir.to_path_buf()];
    parts.extend(std::env::split_paths(&cur));
    std::env::join_paths(parts)
        .expect("join PATH")
        .to_string_lossy()
        .into_owned()
}

pub fn sha256_file_hex(path: &Path) -> String {
    let bytes = fs::read(path).expect("read file for sha256");
    b3::fs::sha256_bytes_hex(&bytes)
}

pub fn git_in_status(dir: &Path, args: &[&str]) -> (i32, String, String) {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .expect("execute git");
    (
        out.status.code().unwrap_or(-1),
        norm_lf(&out.stdout),
        norm_lf(&out.stderr),
    )
}

pub fn git_in(dir: &Path, args: &[&str]) -> String {
    let (code, stdout, stderr) = git_in_status(dir, args);
    assert_eq!(code, 0, "git {:?} failed: {stderr}", args);
    stdout.trim().to_string()
}

pub fn write_lf(path: &Path, content: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create parent dirs");
    }
    fs::write(path, content.replace("\r\n", "\n").as_bytes()).expect("write LF file");
}

pub fn copy_dir_recursive(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).expect("create copy dst");
    for entry in fs::read_dir(src).expect("read src dir") {
        let entry = entry.expect("dir entry");
        let name = entry.file_name();
        let src_p = entry.path();
        let dst_p = dst.join(name);
        let meta = fs::symlink_metadata(&src_p).expect("symlink_metadata");
        if meta.file_type().is_symlink() || b3::fs::is_reparse_or_symlink(&src_p) {
            continue;
        }
        if meta.is_dir() {
            copy_dir_recursive(&src_p, &dst_p);
        } else {
            fs::copy(&src_p, &dst_p).expect("copy file");
        }
    }
}

pub fn init_fresh_git_repo(dir: &Path) -> String {
    fs::create_dir_all(dir).expect("create repo dir");
    let out = Command::new("git")
        .args(["init", "-b", "main"])
        .arg(dir)
        .output()
        .expect("git init");
    if !out.status.success() {
        let fallback = Command::new("git")
            .arg("init")
            .arg(dir)
            .output()
            .expect("git init fallback");
        assert!(fallback.status.success(), "git init failed");
        git_in(dir, &["symbolic-ref", "HEAD", "refs/heads/main"]);
    }
    let mut cfg = OpenOptions::new()
        .append(true)
        .open(dir.join(".git").join("config"))
        .expect("open .git/config");
    writeln!(
        cfg,
        "[user]\n\temail = test@b3.local\n\tname = B3 Tester\n[core]\n\tautocrlf = false"
    )
    .expect("write .git/config");
    write_lf(&dir.join("src/app.txt"), "v1\n");
    write_lf(&dir.join("docs/guide.md"), "doc v1\n");
    git_in(dir, &["add", "."]);
    git_in(dir, &["commit", "-m", "initial"]);
    git_in(dir, &["rev-parse", "HEAD"])
}

pub fn clone_seeded_git_repo(dest: &Path) -> String {
    let (seed_dir, seed_sha) = SEED_REPO.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("b3-seed-repo-{}", std::process::id()));
        if dir.exists() {
            let _ = b3::fs::remove_dir_tree_safely(&dir);
        }
        let sha = init_fresh_git_repo(&dir);
        (dir, sha)
    });
    if dest.exists() {
        let _ = b3::fs::remove_dir_tree_safely(dest);
    }
    copy_dir_recursive(seed_dir, dest);
    seed_sha.clone()
}

pub fn init_git_repo(dir: &Path) -> String {
    clone_seeded_git_repo(dir)
}

pub fn create_dir_link(link: &Path, target: &Path) {
    if let Some(parent) = link.parent() {
        fs::create_dir_all(parent).expect("create link parent");
    }
    b3::adapters::common::create_dir_link(link, target).expect("create_dir_link");
}

pub fn write_mock_gh(dir: &Path, stem: &str, js_body: &str) -> PathBuf {
    fs::create_dir_all(dir).expect("create mock gh dir");
    let js_path = dir.join(format!("{stem}.js"));
    write_lf(&js_path, js_body);
    if cfg!(windows) {
        let cmd_path = dir.join(format!("{stem}.cmd"));
        let cmd_body = format!("@echo off\r\nnode \"%~dp0{stem}.js\" %*\r\n");
        fs::write(&cmd_path, cmd_body.as_bytes()).expect("write mock gh cmd");
        cmd_path
    } else {
        let sh_path = dir.join(stem);
        let sh_body = format!("#!/bin/sh\nexec node \"$(dirname \"$0\")/{stem}.js\" \"$@\"\n");
        write_lf(&sh_path, &sh_body);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = fs::metadata(&sh_path).unwrap().permissions();
            perms.set_mode(0o755);
            fs::set_permissions(&sh_path, perms).unwrap();
        }
        sh_path
    }
}
