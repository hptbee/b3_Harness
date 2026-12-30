use super::common::{git_in, init_fresh_git_repo, run_b3_env_combined, write_lf, TempDirGuard};
use std::fs;

#[test]
fn archive_terminal_run_and_restore_only_quarantine() {
    let tmp = TempDirGuard::new("state-backup");
    let repo = tmp.path.join("repo");
    init_fresh_git_repo(&repo);
    write_lf(&repo.join("README.md"), "test\n");
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "init"]);
    let state = tmp.path.join("state");
    let state_s = state.to_str().unwrap();
    let root = repo.to_str().unwrap();
    let env = [("B3_STATE_DIR", state_s)];
    let call = |args: &[&str]| run_b3_env_combined(args, None, &env, &["B3_CONFIG_PERSONAL"]);
    let (rc, id, detail) = call(&["guard", "new-run", "--repo-root", root, "--slug", "backup"]);
    assert_eq!(rc, 0, "{id}\n{detail}");
    let id = id.trim();
    let (rc, path, detail) = call(&["guard", "resolve-run", "--repo-root", root, "--run-id", id]);
    assert_eq!(rc, 0, "{path}\n{detail}");
    let run = std::path::PathBuf::from(path.trim());
    let archive = tmp.path.join("archive");
    let quarantine = tmp.path.join("quarantine");
    let archive_s = archive.to_str().unwrap();
    let q_s = quarantine.to_str().unwrap();
    let backup = |action: &str, pin: &str, dest: &str| {
        call(&[
            "guard",
            "state-backup",
            "--repo-root",
            root,
            "--run-id",
            id,
            "--action",
            action,
            "--archive-dir",
            archive_s,
            "--manifest-sha256",
            pin,
            "--quarantine-dir",
            dest,
            "--private-parent-confirmed",
        ])
    };
    assert_ne!(backup("snapshot", "", "").0, 0); // no terminal progress
    write_lf(&run.join("progress.md"), "# Progress\n- run_status: PASS\n");
    fs::create_dir_all(run.join("evidence/empty")).unwrap();
    fs::write(run.join("evidence/actual.log"), b"raw\r\nbytes").unwrap();
    let lock = run.join("evidence/.state.lock");
    fs::write(&lock, b"fixture active writer").unwrap();
    assert_ne!(backup("snapshot", "", "").0, 0);
    assert!(!archive.exists());
    assert_eq!(fs::read(&lock).unwrap(), b"fixture active writer");
    fs::remove_file(&lock).unwrap(); // disposable fixture only
    let schema = run.join(".run-schema");
    let original = fs::read(&schema).unwrap();
    fs::remove_file(&schema).unwrap();
    assert_ne!(backup("snapshot", "", "").0, 0);
    assert!(!archive.exists());
    fs::write(schema, original).unwrap(); // restore actual fixture bytes
    let worker = [("B3_STATE_DIR", state_s), ("B3_PR_MUTATION_ROLE", "worker")];
    let (rc, out, detail) = run_b3_env_combined(
        &[
            "guard",
            "state-backup",
            "--repo-root",
            root,
            "--run-id",
            id,
            "--action",
            "snapshot",
            "--archive-dir",
            archive_s,
            "--private-parent-confirmed",
        ],
        None,
        &worker,
        &["B3_CONFIG_PERSONAL"],
    );
    assert_ne!(rc, 0);
    assert!(format!("{out}{detail}").contains("worker/subagent"));
    assert!(!archive.exists());
    #[cfg(windows)]
    {
        assert_ne!(
            call(&[
                "guard",
                "state-backup",
                "--repo-root",
                root,
                "--run-id",
                id,
                "--action",
                "snapshot",
                "--archive-dir",
                archive_s
            ])
            .0,
            0
        );
        assert!(!archive.exists());
    }
    let linked = tmp.path.join("peer");
    git_in(
        &repo,
        &[
            "worktree",
            "add",
            "--detach",
            linked.to_str().unwrap(),
            "HEAD",
        ],
    );
    let inside = linked.join("backup");
    assert_ne!(
        call(&[
            "guard",
            "state-backup",
            "--repo-root",
            root,
            "--run-id",
            id,
            "--action",
            "snapshot",
            "--archive-dir",
            inside.to_str().unwrap(),
            "--private-parent-confirmed"
        ])
        .0,
        0
    );
    assert!(!inside.exists());
    let partial = tmp.path.join("archive.partial");
    fs::create_dir(&partial).unwrap();
    assert_ne!(backup("snapshot", "", "").0, 0);
    assert!(!archive.exists());
    fs::remove_dir(&partial).unwrap(); // disposable fixture only
    let (rc, out, detail) = backup("snapshot", "", "");
    assert_eq!(rc, 0, "{out}\n{detail}");
    let pin = b3::fs::sha256_file_hex(&archive.join("manifest.txt")).unwrap();
    assert!(out.contains(&pin));
    let (rc, out, detail) = backup("verify", &pin, "");
    assert_eq!(rc, 0, "{out}\n{detail}");
    assert_ne!(backup("verify", &"0".repeat(64), "").0, 0);

    // Capture A is authentic but now stale as custody: advance this disposable
    // native run through an actual verification command, then capture B.
    let later = run.join("evidence/later.verify");
    let later_s = later.to_str().unwrap();
    let (rc, out, detail) = call(&[
        "guard",
        "verify-run",
        "--repo-root",
        root,
        "--verify-cmd",
        "echo custody checkpoint",
        "--receipt-path",
        later_s,
        "--relevant-paths",
        "README.md",
    ]);
    assert_eq!(rc, 0, "{out}{detail}");
    let receipt_bytes = fs::read(&later).unwrap();
    assert!(!archive.join("payload/evidence/later.verify").exists());
    let archive_b = tmp.path.join("archive-b");
    let (rc, out, detail) = call(&[
        "guard",
        "state-backup",
        "--repo-root",
        root,
        "--run-id",
        id,
        "--action",
        "snapshot",
        "--archive-dir",
        archive_b.to_str().unwrap(),
        "--private-parent-confirmed",
    ]);
    assert_eq!(rc, 0, "{out}{detail}");
    let pin_b = b3::fs::sha256_file_hex(&archive_b.join("manifest.txt")).unwrap();
    assert_ne!(pin, pin_b);
    assert_eq!(
        fs::read(archive_b.join("payload/evidence/later.verify")).unwrap(),
        receipt_bytes
    );
    // Historical custody remains verifiable, never a claim of current state.
    let (rc, out, detail) = backup("verify", &pin, "");
    assert_eq!(rc, 0, "{out}{detail}");
    let (rc, native_before, detail) = call(&["guard", "resolve-run", "--repo-root", root]);
    assert_eq!(rc, 0, "{native_before}{detail}");
    assert_ne!(
        backup("restore-quarantine", &pin, run.to_str().unwrap()).0,
        0
    );
    // Worker inspection remains read-only; both kinds of writes are denied.
    let (rc, out, detail) = run_b3_env_combined(
        &[
            "guard",
            "state-backup",
            "--repo-root",
            root,
            "--run-id",
            id,
            "--action",
            "verify",
            "--archive-dir",
            archive_s,
            "--manifest-sha256",
            &pin,
        ],
        None,
        &worker,
        &["B3_CONFIG_PERSONAL"],
    );
    assert_eq!(rc, 0, "{out}{detail}");
    let (rc, out, detail) = run_b3_env_combined(
        &[
            "guard",
            "state-backup",
            "--repo-root",
            root,
            "--run-id",
            id,
            "--action",
            "restore-quarantine",
            "--archive-dir",
            archive_s,
            "--manifest-sha256",
            &pin,
            "--quarantine-dir",
            q_s,
            "--private-parent-confirmed",
        ],
        None,
        &worker,
        &["B3_CONFIG_PERSONAL"],
    );
    assert_ne!(rc, 0);
    assert!(format!("{out}{detail}").contains("worker/subagent"));
    assert!(!quarantine.exists());
    let interrupted = tmp.path.join("quarantine.partial");
    fs::create_dir(&interrupted).unwrap();
    assert_ne!(backup("restore-quarantine", &pin, q_s).0, 0);
    assert!(!quarantine.exists());
    fs::remove_dir(&interrupted).unwrap();
    let (rc, out, detail) = backup("restore-quarantine", &pin, q_s);
    assert_eq!(rc, 0, "{out}\n{detail}");
    assert_eq!(
        fs::read(quarantine.join("payload/.run-schema")).unwrap(),
        fs::read(run.join(".run-schema")).unwrap()
    );
    assert_eq!(
        fs::read(quarantine.join("payload/evidence/actual.log")).unwrap(),
        b"raw\r\nbytes"
    );
    assert!(quarantine.join("payload/evidence/empty").is_dir());
    assert!(!quarantine.join("payload/evidence/later.verify").exists());
    assert_eq!(fs::read(&later).unwrap(), receipt_bytes);
    assert_eq!(
        fs::read(archive_b.join("payload/evidence/later.verify")).unwrap(),
        receipt_bytes
    );
    let (rc, native_after, detail) = call(&["guard", "resolve-run", "--repo-root", root]);
    assert_eq!(rc, 0, "{native_after}{detail}");
    assert_eq!(
        native_before, native_after,
        "quarantine must not change current run"
    );
    let (rc, out, detail) = call(&[
        "guard",
        "verify-check",
        "--repo-root",
        root,
        "--receipt-path",
        later_s,
        "--relevant-paths",
        "README.md",
        "--expected-cmd",
        "echo custody checkpoint",
    ]);
    assert_eq!(rc, 0, "{out}{detail}");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fn private_tree(path: &std::path::Path) {
            let meta = fs::metadata(path).unwrap();
            assert_eq!(meta.permissions().mode() & 0o077, 0, "{}", path.display());
            if meta.is_dir() {
                for e in fs::read_dir(path).unwrap() {
                    private_tree(&e.unwrap().path());
                }
            }
        }
        private_tree(&archive);
        private_tree(&quarantine);
    }
    assert_ne!(backup("snapshot", "", "").0, 0);
    assert_ne!(backup("restore-quarantine", &pin, q_s).0, 0);
    fs::write(archive.join("payload/evidence/actual.log"), b"changed").unwrap();
    assert_ne!(backup("verify", &pin, "").0, 0);
    assert_eq!(
        fs::read(run.join("evidence/actual.log")).unwrap(),
        b"raw\r\nbytes"
    );
}
