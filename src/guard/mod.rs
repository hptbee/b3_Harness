pub mod cache;
pub mod evidence;
pub mod fingerprint;
pub mod freshness;
pub mod inventory;
pub mod ledger;
pub mod mechanical;
pub mod merge_policy;
pub mod plan;
pub mod precommit;
pub mod runs;
pub mod scope;
pub mod snapshot;
pub mod symbol;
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
        ffi::OsString,
        fs,
        ops::Deref,
        path::{Path, PathBuf},
        sync::MutexGuard,
    };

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
        prev: Option<OsString>,
        _lock: MutexGuard<'static, ()>,
        _dir: TempDirGuard,
    }
    impl StateDirGuard {
        pub fn new(prefix: &str) -> Self {
            let _lock = crate::hook::HOOK_ENV_LOCK
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let _dir = TempDirGuard::new(prefix);
            let prev = std::env::var_os("B3_STATE_DIR");
            std::env::set_var("B3_STATE_DIR", &_dir.path);
            Self { prev, _lock, _dir }
        }
    }
    impl Drop for StateDirGuard {
        fn drop(&mut self) {
            if let Some(p) = self.prev.take() {
                std::env::set_var("B3_STATE_DIR", p);
            } else {
                std::env::remove_var("B3_STATE_DIR");
            }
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

    pub fn init_test_repo(prefix: &str) -> (TempDirGuard, StateDirGuard) {
        let (state, repo) = (
            StateDirGuard::new(&format!("{prefix}-state")),
            TempDirGuard::new(prefix),
        );
        for args in [
            &["init"][..],
            &["config", "user.email", "t@example.com"],
            &["config", "user.name", "Test"],
        ] {
            git_ok(&repo, args);
        }
        (repo, state)
    }
}
