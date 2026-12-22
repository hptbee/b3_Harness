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
pub mod runs;
pub mod scope;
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
