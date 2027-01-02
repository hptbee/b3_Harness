pub mod cache;
pub mod evidence;
pub mod fingerprint;
pub mod freshness;
pub mod inventory;
pub mod ledger;
pub mod mechanical;
pub mod merge_policy;
pub(crate) mod packets;
pub mod paths;
pub mod plan;
pub mod precommit;
pub(crate) mod reconcile_dep;
pub mod runs;
pub mod scope;
pub(crate) mod scope_advisory;
pub mod snapshot;
pub mod symbol;
pub mod test_proof;
pub mod verify;
pub mod wave;
pub mod worktree;

pub(crate) fn push_unique_str(vec: &mut Vec<String>, val: String) {
    if !vec.iter().any(|x| x == &val) {
        vec.push(val);
    }
}

#[cfg(test)]
pub(crate) mod test_support {
    use std::{
        fs,
        ops::Deref,
        path::{Path, PathBuf},
        sync::OnceLock,
    };

    static SEED_EMPTY_REPO: OnceLock<PathBuf> = OnceLock::new();

    /// A fixture that intentionally models a non-repository must not inherit a
    /// real or malformed Git ancestor from the test runner's temporary root.
    fn neutral_fixture_base(candidates: &[PathBuf]) -> Option<PathBuf> {
        fn absent(path: &Path) -> bool {
            matches!(fs::symlink_metadata(path), Err(e) if e.kind() == std::io::ErrorKind::NotFound)
        }
        let cwd = std::env::current_dir().ok()?;
        for candidate in candidates {
            if crate::fs::has_reparse_in_path_steps(&cwd, candidate) {
                continue;
            }
            let Ok(canonical) = fs::canonicalize(candidate) else {
                continue;
            };
            #[cfg(windows)]
            let canonical = PathBuf::from(crate::fs::normalize_abs_path_str(&canonical));
            if !canonical.is_dir() || crate::fs::has_reparse_in_path_steps(&cwd, &canonical) {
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

    pub struct TempDirGuard {
        pub path: PathBuf,
    }
    impl TempDirGuard {
        pub fn new(prefix: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "b3-{prefix}-{}-{}",
                std::process::id(),
                crate::fs::next_tmp_suffix()
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            Self { path }
        }
        pub fn new_non_git(prefix: &str) -> Self {
            let base = neutral_fixture_base(&neutral_temp_candidates())
                .expect("no verified neutral temporary fixture base");
            let path = base.join(format!("b3-{prefix}-{}", crate::fs::next_tmp_suffix()));
            fs::create_dir(&path).expect("create isolated non-Git fixture");
            eprintln!("non-Git fixture {prefix}: {}", path.display());
            Self { path }
        }
        pub fn as_str(&self) -> String {
            self.path.to_string_lossy().into_owned()
        }
    }
    impl Deref for TempDirGuard {
        type Target = Path;
        fn deref(&self) -> &Path {
            &self.path
        }
    }
    impl Drop for TempDirGuard {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    #[test]
    fn assert_neutral_fixture_allocator() {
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
            let c = PathBuf::from(crate::fs::normalize_abs_path_str(&c));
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
        crate::adapters::common::create_dir_link(&linked, &fallback).unwrap();
        assert!(neutral_fixture_base(&[linked]).is_none());
    }

    pub struct StateDirGuard {
        prev: Option<PathBuf>,
        _dir: TempDirGuard,
    }
    impl StateDirGuard {
        pub fn new(prefix: &str) -> Self {
            let _dir = TempDirGuard::new(prefix);
            let prev = crate::guard::paths::swap_test_state_dir_override(Some(_dir.path.clone()));
            Self { prev, _dir }
        }
    }
    impl Drop for StateDirGuard {
        fn drop(&mut self) {
            crate::guard::paths::swap_test_state_dir_override(self.prev.take());
        }
    }

    pub fn git_ok(repo: &Path, args: &[&str]) -> String {
        let no_env: [(&str, &str); 0] = [];
        let r = crate::git::run_git(repo, args, &no_env, None).unwrap();
        assert_eq!(
            r.exit_code,
            0,
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&r.stderr)
        );
        String::from_utf8_lossy(&r.stdout).trim().to_string()
    }

    fn copy_dir_recursive(src: &Path, dst: &Path) {
        fs::create_dir_all(dst).unwrap();
        for entry in fs::read_dir(src).unwrap() {
            let entry = entry.unwrap();
            let sp = entry.path();
            let dp = dst.join(entry.file_name());
            if entry.file_type().unwrap().is_dir() {
                copy_dir_recursive(&sp, &dp);
            } else {
                fs::copy(&sp, &dp).unwrap();
            }
        }
    }

    pub fn init_test_repo(prefix: &str) -> (TempDirGuard, StateDirGuard) {
        let seed = SEED_EMPTY_REPO.get_or_init(|| {
            let dir = std::env::temp_dir().join(format!("b3-unit-seed-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            for args in [
                &["init"][..],
                &["config", "user.email", "t@example.com"],
                &["config", "user.name", "Test"],
            ] {
                git_ok(&dir, args);
            }
            dir
        });
        let (state, repo) = (
            StateDirGuard::new(&format!("{prefix}-state")),
            TempDirGuard::new(prefix),
        );
        copy_dir_recursive(seed, &repo.path);
        (repo, state)
    }
}
