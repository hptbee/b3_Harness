//! Cross-platform lifecycle and security tests for `scripts/bootstrap-b3.{ps1,sh}`.
//! Runs PowerShell on Windows and `bash` on Unix with zero PowerShell dependency on Unix.

mod common;

use common::{b3_bin, create_dir_link, norm_lf, repo_root, sha256_file_hex, TempDirGuard};
use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

fn host_target_and_names() -> (&'static str, &'static str, &'static str) {
    if cfg!(windows) {
        (
            "x86_64-pc-windows-msvc",
            "b3-x86_64-pc-windows-msvc.exe",
            "b3.exe",
        )
    } else if cfg!(target_os = "macos") && cfg!(target_arch = "aarch64") {
        ("aarch64-apple-darwin", "b3-aarch64-apple-darwin", "b3")
    } else if cfg!(target_os = "macos") {
        ("x86_64-apple-darwin", "b3-x86_64-apple-darwin", "b3")
    } else {
        (
            "x86_64-unknown-linux-gnu",
            "b3-x86_64-unknown-linux-gnu",
            "b3",
        )
    }
}

fn run_bootstrap(args: &[&str]) -> (i32, String, String) {
    run_bootstrap_env(args, None, &[])
}

fn run_bootstrap_env(
    args: &[&str],
    path_prepend: Option<&Path>,
    extra_env: &[(&str, &str)],
) -> (i32, String, String) {
    let root = repo_root();
    let mut cmd = if cfg!(windows) {
        let script = root.join("scripts/bootstrap-b3.ps1");
        let mut c = Command::new("powershell");
        c.arg("-NoProfile")
            .arg("-ExecutionPolicy")
            .arg("Bypass")
            .arg("-File")
            .arg(&script);
        c
    } else {
        let script = root.join("scripts/bootstrap-b3.sh");
        let mut c = Command::new("bash");
        c.arg(&script);
        c
    };
    cmd.args(args);
    cmd.env_remove("GH_TOKEN").env_remove("GITHUB_TOKEN");
    if let Some(prep) = path_prepend {
        let mut paths = vec![prep.to_path_buf()];
        if let Some(existing) = std::env::var_os("PATH") {
            paths.extend(std::env::split_paths(&existing));
        }
        let joined = std::env::join_paths(paths).expect("join PATH");
        cmd.env("PATH", joined);
    }
    for (k, v) in extra_env {
        cmd.env(k, v);
    }
    let out = cmd.output().expect("run bootstrap script");
    (
        out.status.code().unwrap_or(-1),
        norm_lf(&out.stdout),
        norm_lf(&out.stderr),
    )
}

fn flag_name(win: &'static str, unix: &'static str) -> &'static str {
    if cfg!(windows) {
        win
    } else {
        unix
    }
}

fn make_release_dir(dir: &Path, artifact_name: &str, bytes: &[u8]) -> String {
    fs::create_dir_all(dir).expect("create release dir");
    let art = dir.join(artifact_name);
    fs::write(&art, bytes).expect("write release artifact");
    let sha = b3::fs::sha256_bytes_hex(bytes);
    fs::write(
        dir.join("SHA256SUMS.txt"),
        format!("{sha}  {artifact_name}\n"),
    )
    .expect("write SHA256SUMS.txt");
    sha
}

fn write_prior_valid_binary_bytes() -> Vec<u8> {
    #[cfg(unix)]
    {
        b"#!/bin/sh\nif [ \"${1:-}\" = \"--version\" ]; then echo \"b3 0.0.9-prior\"; exit 0; fi\nsleep 5\n".to_vec()
    }
    #[cfg(windows)]
    {
        let mut data = fs::read(b3_bin()).expect("read b3.exe");
        data.extend_from_slice(b"\0B3PRIOR00000001\0");
        data
    }
}

#[test]
fn bootstrap_fresh_install_and_dry_run_no_mutations() {
    let rel_tmp = TempDirGuard::new("fresh-rel");
    let inst_base = TempDirGuard::new("fresh-inst");
    let inst_dir = inst_base.path.join("nested").join("bin");
    let (target, artifact_name, dest_name) = host_target_and_names();

    let b3_bytes = fs::read(b3_bin()).expect("read b3 bin");
    let expected_sha = make_release_dir(&rel_tmp.path, artifact_name, &b3_bytes);

    let rel_s = rel_tmp.path.to_str().unwrap();
    let inst_s = inst_dir.to_str().unwrap();
    let f_rel = flag_name("-ReleaseDir", "--release-dir");
    let f_inst = flag_name("-InstallDir", "--install-dir");
    let f_tgt = flag_name("-Target", "--target");
    let f_dry = flag_name("-DryRun", "--dry-run");
    let f_rb = flag_name("-Rollback", "--rollback");

    // 1. Dry-run on non-existent InstallDir must succeed and perform ZERO mutations.
    let (dc, dout, derr) = run_bootstrap(&[f_rel, rel_s, f_inst, inst_s, f_tgt, target, f_dry]);
    assert_eq!(dc, 0, "dry-run failed:\n{dout}\n{derr}");
    assert!(dout.contains("DRY_RUN:"), "dout={dout}");
    assert!(
        !inst_base.path.join("nested").exists(),
        "dry-run mutated FS"
    );

    // 2. Fresh install creates InstallDir, verifies checksum & smoke check, leaves no lock.
    let (ic, iout, ierr) = run_bootstrap(&[f_rel, rel_s, f_inst, inst_s, f_tgt, target]);
    assert_eq!(ic, 0, "fresh install failed:\n{iout}\n{ierr}");
    assert!(iout.contains("BOOTSTRAP_OK:"), "iout={iout}");

    let dest_bin = inst_dir.join(dest_name);
    assert!(dest_bin.is_file());
    assert_eq!(sha256_file_hex(&dest_bin), expected_sha);
    assert!(!inst_dir.join(".b3-bootstrap.lock").exists());

    // 3. Dry-run rollback after seeding a valid .prev leaves active binary untouched.
    let prior_bytes = write_prior_valid_binary_bytes();
    let prior_sha = make_release_dir(&rel_tmp.path.join("prior"), artifact_name, &prior_bytes);
    let rel_prior_s = rel_tmp.path.join("prior").to_str().unwrap().to_string();
    let (uc, uout, uerr) = run_bootstrap(&[f_rel, &rel_prior_s, f_inst, inst_s, f_tgt, target]);
    assert_eq!(uc, 0, "upgrade failed:\n{uout}\n{uerr}");
    assert_eq!(sha256_file_hex(&dest_bin), prior_sha);

    let (rdc, rdout, rderr) = run_bootstrap(&[f_inst, inst_s, f_tgt, target, f_rb, f_dry]);
    assert_eq!(rdc, 0, "rollback dry-run failed:\n{rdout}\n{rderr}");
    assert!(rdout.contains("DRY_RUN:"), "rdout={rdout}");
    assert_eq!(sha256_file_hex(&dest_bin), prior_sha);
}

#[test]
fn bootstrap_valid_upgrade_over_in_use_binary_and_idempotent_rollback() {
    let rel_prior = TempDirGuard::new("inuse-prior-rel");
    let rel_new = TempDirGuard::new("inuse-new-rel");
    let inst_tmp = TempDirGuard::new("inuse-inst");
    let (target, artifact_name, dest_name) = host_target_and_names();

    let prior_bytes = write_prior_valid_binary_bytes();
    let new_bytes = fs::read(b3_bin()).expect("read b3 bin");
    let prior_sha = make_release_dir(&rel_prior.path, artifact_name, &prior_bytes);
    let new_sha = make_release_dir(&rel_new.path, artifact_name, &new_bytes);
    assert_ne!(prior_sha, new_sha, "prior and new binaries must differ");

    let inst_s = inst_tmp.path.to_str().unwrap();
    let f_rel = flag_name("-ReleaseDir", "--release-dir");
    let f_inst = flag_name("-InstallDir", "--install-dir");
    let f_tgt = flag_name("-Target", "--target");
    let f_rb = flag_name("-Rollback", "--rollback");

    // Install prior binary cleanly.
    let (c1, o1, e1) = run_bootstrap(&[
        f_rel,
        rel_prior.path.to_str().unwrap(),
        f_inst,
        inst_s,
        f_tgt,
        target,
    ]);
    assert_eq!(c1, 0, "prior install failed:\n{o1}\n{e1}");
    let dest_bin = inst_tmp.path.join(dest_name);
    let prev_bin = inst_tmp.path.join(format!("{dest_name}.prev"));
    assert_eq!(sha256_file_hex(&dest_bin), prior_sha);

    // Hold dest_bin actively running in a child process during upgrade.
    let git_tmp = TempDirGuard::new("inuse-git");
    #[cfg(windows)]
    {
        fs::create_dir_all(git_tmp.path.join(".b3")).expect("create .b3 dir");
        let init = Command::new("git")
            .args(["-C", git_tmp.path.to_str().unwrap(), "init"])
            .status()
            .expect("git init");
        assert!(init.success());
        let commit = Command::new("git")
            .args([
                "-C",
                git_tmp.path.to_str().unwrap(),
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t",
                "commit",
                "--allow-empty",
                "-m",
                "init",
            ])
            .status()
            .expect("git commit");
        assert!(commit.success());
    }

    let mut child = {
        #[cfg(windows)]
        {
            let receipt = common::canonical_test_artifact(&git_tmp.path, "evidence/hold.verify");
            Command::new(&dest_bin)
                .env("B3_STATE_DIR", common::default_test_state_dir())
                .args([
                    "guard",
                    "verify-run",
                    "--repo-root",
                    git_tmp.path.to_str().unwrap(),
                    "--verify-cmd",
                    "powershell -NoProfile -Command Start-Sleep -Seconds 5",
                    "--receipt-path",
                    &receipt,
                ])
                .spawn()
                .expect("spawn running b3.exe")
        }
        #[cfg(unix)]
        {
            let _ = &git_tmp;
            Command::new(&dest_bin)
                .arg("hold")
                .spawn()
                .expect("spawn running prior script")
        }
    };

    thread::sleep(Duration::from_millis(250));
    assert!(
        child.try_wait().expect("poll child").is_none(),
        "in-use child exited prematurely before upgrade test"
    );

    let (c2, o2, e2) = run_bootstrap(&[
        f_rel,
        rel_new.path.to_str().unwrap(),
        f_inst,
        inst_s,
        f_tgt,
        target,
    ]);

    let _ = child.kill();
    let _ = child.wait();

    assert_eq!(c2, 0, "in-use upgrade failed:\n{o2}\n{e2}");
    assert!(o2.contains("BOOTSTRAP_OK:"), "o2={o2}");
    assert_eq!(sha256_file_hex(&dest_bin), new_sha);
    assert_eq!(sha256_file_hex(&prev_bin), prior_sha);

    // Idempotent rollback (two consecutive invocations produce identical result).
    for pass in 1..=2 {
        let (rc, ro, re) = run_bootstrap(&[f_inst, inst_s, f_tgt, target, f_rb]);
        assert_eq!(rc, 0, "rollback pass {pass} failed:\n{ro}\n{re}");
        assert!(ro.contains("ROLLBACK_OK:"), "ro={ro}");
        assert_eq!(sha256_file_hex(&dest_bin), prior_sha);
        assert_eq!(sha256_file_hex(&prev_bin), prior_sha);
    }

    // Missing .prev and invalid .prev must both fail cleanly.
    fs::write(&prev_bin, b"CORRUPT_NOT_A_BINARY").unwrap();
    let (bc, bo, be) = run_bootstrap(&[f_inst, inst_s, f_tgt, target, f_rb]);
    assert_ne!(bc, 0, "invalid .prev rollback must fail:\n{bo}\n{be}");
    assert!(be.contains("ROLLBACK_FAIL:"), "be={be}");
    assert_eq!(sha256_file_hex(&dest_bin), prior_sha);

    fs::remove_file(&prev_bin).unwrap();
    let (mc, mo, me) = run_bootstrap(&[f_inst, inst_s, f_tgt, target, f_rb]);
    assert_ne!(mc, 0, "missing .prev rollback must fail:\n{mo}\n{me}");
    assert!(me.contains("ROLLBACK_FAIL:"), "me={me}");
    assert_eq!(sha256_file_hex(&dest_bin), prior_sha);
}

#[test]
fn bootstrap_rejects_bad_checksum_malformed_ambiguous_missing_and_invalid_inputs() {
    let rel_tmp = TempDirGuard::new("bad-rel");
    let inst_tmp = TempDirGuard::new("bad-inst");
    let (target, artifact_name, dest_name) = host_target_and_names();

    let b3_bytes = fs::read(b3_bin()).expect("read b3 bin");
    let real_sha = make_release_dir(&rel_tmp.path, artifact_name, &b3_bytes);
    let dest_bin = inst_tmp.path.join(dest_name);
    fs::write(&dest_bin, b"ACTIVE_BINARY_SENTINEL").unwrap();
    let active_sha = sha256_file_hex(&dest_bin);

    let rel_s = rel_tmp.path.to_str().unwrap();
    let inst_s = inst_tmp.path.to_str().unwrap();
    let f_rel = flag_name("-ReleaseDir", "--release-dir");
    let f_inst = flag_name("-InstallDir", "--install-dir");
    let f_tgt = flag_name("-Target", "--target");
    let f_repo = flag_name("-Repo", "--repo");
    let f_ver = flag_name("-Version", "--version");

    // 1. Mismatched checksum
    fs::write(
        rel_tmp.path.join("SHA256SUMS.txt"),
        format!("{}  {artifact_name}\n", "0".repeat(64)),
    )
    .unwrap();
    let (c, _, e) = run_bootstrap(&[f_rel, rel_s, f_inst, inst_s, f_tgt, target]);
    assert_ne!(c, 0);
    assert!(e.contains("BOOTSTRAP_FAIL:"), "e={e}");
    assert_eq!(sha256_file_hex(&dest_bin), active_sha);

    // 2. Malformed SHA256SUMS.txt (extra garbage line)
    fs::write(
        rel_tmp.path.join("SHA256SUMS.txt"),
        format!("{real_sha}  {artifact_name}\nnot_a_valid_line_here\n"),
    )
    .unwrap();
    let (c, _, e) = run_bootstrap(&[f_rel, rel_s, f_inst, inst_s, f_tgt, target]);
    assert_ne!(c, 0);
    assert!(e.contains("BOOTSTRAP_FAIL:"), "e={e}");
    assert_eq!(sha256_file_hex(&dest_bin), active_sha);

    // 3. Duplicate/ambiguous entries for the same normalized artifact
    fs::write(
        rel_tmp.path.join("SHA256SUMS.txt"),
        format!("{real_sha}  {artifact_name}\n{real_sha}  ./{artifact_name}\n"),
    )
    .unwrap();
    let (c, _, e) = run_bootstrap(&[f_rel, rel_s, f_inst, inst_s, f_tgt, target]);
    assert_ne!(c, 0);
    assert!(e.contains("BOOTSTRAP_FAIL:"), "e={e}");
    assert_eq!(sha256_file_hex(&dest_bin), active_sha);

    // 4. Blank manifest
    fs::write(rel_tmp.path.join("SHA256SUMS.txt"), "\n  \n").unwrap();
    let (c, _, e) = run_bootstrap(&[f_rel, rel_s, f_inst, inst_s, f_tgt, target]);
    assert_ne!(c, 0);
    assert!(e.contains("BOOTSTRAP_FAIL:"), "e={e}");
    assert_eq!(sha256_file_hex(&dest_bin), active_sha);

    // Restore valid manifest, then remove artifact.
    fs::write(
        rel_tmp.path.join("SHA256SUMS.txt"),
        format!("{real_sha}  {artifact_name}\n"),
    )
    .unwrap();
    fs::remove_file(rel_tmp.path.join(artifact_name)).unwrap();
    let (c, _, e) = run_bootstrap(&[f_rel, rel_s, f_inst, inst_s, f_tgt, target]);
    assert_ne!(c, 0);
    assert!(e.contains("BOOTSTRAP_FAIL:"), "e={e}");
    assert_eq!(sha256_file_hex(&dest_bin), active_sha);

    // Restore artifact, test invalid inputs.
    fs::write(rel_tmp.path.join(artifact_name), &b3_bytes).unwrap();

    for bad_tgt in ["sparc64-unknown-solaris", "../evil"] {
        let (c, _, e) = run_bootstrap(&[f_rel, rel_s, f_inst, inst_s, f_tgt, bad_tgt]);
        assert_ne!(c, 0, "bad target {bad_tgt} must fail");
        assert!(e.contains("BOOTSTRAP_FAIL:"), "e={e}");
    }
    for bad_repo in ["../evil", "no-slash", "a/b/c", "./repo"] {
        let (c, _, e) = run_bootstrap(&[
            f_rel, rel_s, f_inst, inst_s, f_tgt, target, f_repo, bad_repo,
        ]);
        assert_ne!(c, 0, "bad repo {bad_repo} must fail");
        assert!(e.contains("BOOTSTRAP_FAIL:"), "e={e}");
    }
    for bad_ver in ["v1/../x", "not-a-tag", "v1.2.3?q=1", "v1.0.0-.."] {
        let (c, _, e) =
            run_bootstrap(&[f_rel, rel_s, f_inst, inst_s, f_tgt, target, f_ver, bad_ver]);
        assert_ne!(c, 0, "bad version {bad_ver} must fail");
        assert!(e.contains("BOOTSTRAP_FAIL:"), "e={e}");
    }
    for bad_inst in ["../evil", "   "] {
        let (c, _, e) = run_bootstrap(&[f_rel, rel_s, f_inst, bad_inst, f_tgt, target]);
        assert_ne!(c, 0, "bad install dir {bad_inst:?} must fail");
        assert!(e.contains("BOOTSTRAP_FAIL:"), "e={e}");
    }
    assert_eq!(sha256_file_hex(&dest_bin), active_sha);
}

#[cfg(any(windows, unix))]
#[test]
fn pr101sol_failed_publication_preserves_active_and_previous_versions() {
    let tmp = TempDirGuard::new("pr101sol-rollback");
    let release = tmp.path.join("release");
    let install = tmp.path.join("install");
    fs::create_dir_all(&install).unwrap();
    let (target, artifact, name) = host_target_and_names();
    let new_bytes = fs::read(b3_bin()).unwrap();
    make_release_dir(&release, artifact, &new_bytes);
    let args = [
        flag_name("-ReleaseDir", "--release-dir"),
        release.to_str().unwrap(),
        flag_name("-InstallDir", "--install-dir"),
        install.to_str().unwrap(),
        flag_name("-Target", "--target"),
        target,
    ];
    let active = install.join(name);
    let prev = install.join(format!("{name}.prev"));
    let current = write_prior_valid_binary_bytes();
    let mut older = current.clone();
    older.extend_from_slice(b"\n# older\n");
    fs::write(&active, &current).unwrap();
    fs::write(&prev, &older).unwrap();
    let unchanged = || {
        assert_eq!(sha256_file_hex(&active), b3::fs::sha256_bytes_hex(&current));
        assert_eq!(sha256_file_hex(&prev), b3::fs::sha256_bytes_hex(&older));
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for bin in [&active, &prev] {
            fs::set_permissions(bin, fs::Permissions::from_mode(0o755)).unwrap();
        }
        let shim = tmp.path.join("shim");
        fs::create_dir_all(&shim).unwrap();
        let mv = shim.join("mv");
        fs::write(
            &mv,
            r#"#!/usr/bin/env bash
if [[ "${!#}" == "$FAIL_DEST" && ! -e "$ONCE_MARK" ]]; then
    : > "$ONCE_MARK"
    exit 76
fi
exec /bin/mv "$@"
"#,
        )
        .unwrap();
        fs::set_permissions(&mv, fs::Permissions::from_mode(0o755)).unwrap();
        for dest in [&prev, &active] {
            let mark = tmp.path.join("failed-once");
            let (code, out, err) = run_bootstrap_env(
                &args,
                Some(&shim),
                &[
                    ("FAIL_DEST", dest.to_str().unwrap()),
                    ("ONCE_MARK", mark.to_str().unwrap()),
                ],
            );
            assert!(mark.exists(), "publication step not reached: {out}\n{err}");
            assert_ne!(code, 0, "unexpected success: {out}\n{err}");
            unchanged();
            fs::remove_file(mark).unwrap();
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // Deny replacement of the backup while allowing the script to read it.
        let lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&prev)
            .unwrap();
        let (code, out, err) = run_bootstrap(&args);
        drop(lock);
        assert_ne!(code, 0, "unexpected success: {out}\n{err}");
        unchanged();
    }
    let (code, out, err) = run_bootstrap(&args);
    assert_eq!(code, 0, "ordinary retry failed: {out}\n{err}");
    assert_eq!(
        sha256_file_hex(&active),
        b3::fs::sha256_bytes_hex(&new_bytes)
    );
    assert_eq!(sha256_file_hex(&prev), b3::fs::sha256_bytes_hex(&current));
}

#[test]
fn bootstrap_failed_smoke_test_preserves_active_and_prev() {
    let rel_tmp = TempDirGuard::new("smoke-rel");
    let inst_tmp = TempDirGuard::new("smoke-inst");
    let (target, artifact_name, dest_name) = host_target_and_names();

    let bad_payload: &[u8] = if cfg!(windows) {
        b"MZ\x00\x00NOT_A_VALID_PE_IMAGE"
    } else {
        b"#!/bin/sh\necho bad-version-output\n"
    };
    make_release_dir(&rel_tmp.path, artifact_name, bad_payload);

    let dest_bin = inst_tmp.path.join(dest_name);
    let prev_bin = inst_tmp.path.join(format!("{dest_name}.prev"));
    fs::write(&dest_bin, b"ACTIVE_GOOD_SENTINEL").unwrap();
    fs::write(&prev_bin, b"PREV_GOOD_SENTINEL").unwrap();

    let f_rel = flag_name("-ReleaseDir", "--release-dir");
    let f_inst = flag_name("-InstallDir", "--install-dir");
    let f_tgt = flag_name("-Target", "--target");

    let (c, o, e) = run_bootstrap(&[
        f_rel,
        rel_tmp.path.to_str().unwrap(),
        f_inst,
        inst_tmp.path.to_str().unwrap(),
        f_tgt,
        target,
    ]);
    assert_ne!(c, 0, "smoke failure must abort:\n{o}\n{e}");
    assert!(e.contains("BOOTSTRAP_FAIL:"), "e={e}");
    assert_eq!(fs::read(&dest_bin).unwrap(), b"ACTIVE_GOOD_SENTINEL");
    assert_eq!(fs::read(&prev_bin).unwrap(), b"PREV_GOOD_SENTINEL");

    // Ensure no leftover staged temp files remain in InstallDir.
    let entries: Vec<String> = fs::read_dir(&inst_tmp.path)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert!(
        !entries.iter().any(|n| n.contains(".new.")),
        "leftover staged file found: {entries:?}"
    );
}

#[test]
fn bootstrap_rejects_symlink_and_junction_destination_and_ancestor() {
    let rel_tmp = TempDirGuard::new("link-rel");
    let ext_tmp = TempDirGuard::new("link-ext");
    let host_tmp = TempDirGuard::new("link-host");
    let (target, artifact_name, dest_name) = host_target_and_names();

    let b3_bytes = fs::read(b3_bin()).expect("read b3 bin");
    make_release_dir(&rel_tmp.path, artifact_name, &b3_bytes);
    fs::write(ext_tmp.path.join("sentinel.txt"), "untouched\n").unwrap();
    let ext_file = ext_tmp.path.join("target_file");
    fs::write(&ext_file, "untouched\n").unwrap();

    let f_rel = flag_name("-ReleaseDir", "--release-dir");
    let f_inst = flag_name("-InstallDir", "--install-dir");
    let f_tgt = flag_name("-Target", "--target");
    let f_rb = flag_name("-Rollback", "--rollback");
    let rel_s = rel_tmp.path.to_str().unwrap();

    // 1. Link as ancestor directory (parent/link/bin)
    let anc_link = host_tmp.path.join("anc_link");
    create_dir_link(&anc_link, &ext_tmp.path);
    let anc_inst = anc_link.join("bin");
    let (c, _, e) = run_bootstrap(&[
        f_rel,
        rel_s,
        f_inst,
        anc_inst.to_str().unwrap(),
        f_tgt,
        target,
    ]);
    assert_ne!(c, 0, "ancestor link must be rejected");
    assert!(e.contains("BOOTSTRAP_FAIL:"), "e={e}");
    assert!(!ext_tmp.path.join("bin").exists());

    // 2. Link as InstallDir itself
    let inst_link = host_tmp.path.join("inst_link");
    create_dir_link(&inst_link, &ext_tmp.path);
    let (c, _, e) = run_bootstrap(&[
        f_rel,
        rel_s,
        f_inst,
        inst_link.to_str().unwrap(),
        f_tgt,
        target,
    ]);
    assert_ne!(c, 0, "link InstallDir must be rejected");
    assert!(e.contains("BOOTSTRAP_FAIL:"), "e={e}");

    // 3. Link as dest_bin and .prev
    let dir_case = host_tmp.path.join("dir_case");
    fs::create_dir_all(&dir_case).unwrap();
    let dest_link = dir_case.join(dest_name);
    #[cfg(unix)]
    std::os::unix::fs::symlink(&ext_file, &dest_link).unwrap();
    #[cfg(windows)]
    create_dir_link(&dest_link, &ext_tmp.path);
    let (c, _, e) = run_bootstrap(&[
        f_rel,
        rel_s,
        f_inst,
        dir_case.to_str().unwrap(),
        f_tgt,
        target,
    ]);
    assert_ne!(c, 0, "link dest_bin must be rejected");
    assert!(e.contains("BOOTSTRAP_FAIL:"), "e={e}");
    let (rc, _, re) = run_bootstrap(&[f_inst, dir_case.to_str().unwrap(), f_tgt, target, f_rb]);
    assert_ne!(rc, 0, "rollback over link dest_bin must be rejected");
    assert!(re.contains("BOOTSTRAP_FAIL:"), "re={re}");

    let prev_case = host_tmp.path.join("prev_case");
    fs::create_dir_all(&prev_case).unwrap();
    let prev_link = prev_case.join(format!("{dest_name}.prev"));
    #[cfg(unix)]
    std::os::unix::fs::symlink(&ext_file, &prev_link).unwrap();
    #[cfg(windows)]
    create_dir_link(&prev_link, &ext_tmp.path);
    let (c, _, e) = run_bootstrap(&[
        f_rel,
        rel_s,
        f_inst,
        prev_case.to_str().unwrap(),
        f_tgt,
        target,
    ]);
    assert_ne!(c, 0, "link .prev must be rejected");
    assert!(e.contains("BOOTSTRAP_FAIL:"), "e={e}");

    assert_eq!(
        fs::read_to_string(ext_tmp.path.join("sentinel.txt")).unwrap(),
        "untouched\n"
    );
}

#[test]
fn bootstrap_concurrent_installs_no_corruption() {
    let rel_tmp = TempDirGuard::new("conc-rel");
    let inst_tmp = TempDirGuard::new("conc-inst");
    let (target, artifact_name, dest_name) = host_target_and_names();

    let b3_bytes = fs::read(b3_bin()).expect("read b3 bin");
    let expected_sha = make_release_dir(&rel_tmp.path, artifact_name, &b3_bytes);

    let rel_s = Arc::new(rel_tmp.path.to_string_lossy().into_owned());
    let inst_s = Arc::new(inst_tmp.path.to_string_lossy().into_owned());

    let mut handles = Vec::new();
    for _ in 0..2 {
        let rel_c = Arc::clone(&rel_s);
        let inst_c = Arc::clone(&inst_s);
        handles.push(thread::spawn(move || {
            let f_rel = flag_name("-ReleaseDir", "--release-dir");
            let f_inst = flag_name("-InstallDir", "--install-dir");
            let f_tgt = flag_name("-Target", "--target");
            run_bootstrap(&[f_rel, &rel_c, f_inst, &inst_c, f_tgt, target])
        }));
    }

    let results: Vec<(i32, String, String)> =
        handles.into_iter().map(|h| h.join().unwrap()).collect();
    let ok_count = results.iter().filter(|(c, _, _)| *c == 0).count();
    assert!(
        ok_count >= 1,
        "at least one concurrent install must succeed: {results:?}"
    );
    for (c, o, e) in &results {
        if *c == 0 {
            assert!(o.contains("BOOTSTRAP_OK:"), "o={o}");
        } else {
            assert!(
                e.contains("concurrent bootstrap"),
                "unexpected failure in concurrent install: c={c} o={o} e={e}"
            );
        }
    }

    let dest_bin = inst_tmp.path.join(dest_name);
    assert!(dest_bin.is_file());
    assert_eq!(sha256_file_hex(&dest_bin), expected_sha);
    let ver = Command::new(&dest_bin)
        .arg("--version")
        .output()
        .expect("run installed b3 --version");
    assert!(ver.status.success());
    assert!(norm_lf(&ver.stdout).starts_with("b3 "));
    assert!(!inst_tmp.path.join(".b3-bootstrap.lock").exists());
}

fn write_fake_gh(shim_dir: &Path, release_dir: &Path, auth_ok: bool, log_file: &Path) {
    fs::create_dir_all(shim_dir).expect("create shim dir");
    #[cfg(windows)]
    {
        let rel_win = release_dir.to_string_lossy().replace('/', "\\");
        let log_win = log_file.to_string_lossy().replace('/', "\\");
        let script = format!(
            "@echo off\r\n\
set \"LOG={log_win}\"\r\n\
if \"%~1\"==\"auth\" goto do_auth\r\n\
if \"%~1\"==\"release\" goto do_release\r\n\
exit /b 1\r\n\
:do_auth\r\n\
if \"%~2\"==\"status\" (\r\n\
  >>\"%LOG%\" echo auth status\r\n\
  if \"{auth}\"==\"1\" exit /b 0\r\n\
  echo not logged in 1>&2\r\n\
  exit /b 1\r\n\
)\r\n\
exit /b 1\r\n\
:do_release\r\n\
if not \"%~2\"==\"download\" exit /b 1\r\n\
shift\r\n\
shift\r\n\
set \"REPO_ARG=\"\r\n\
set \"PAT_ARG=\"\r\n\
set \"OUT_ARG=\"\r\n\
set \"TAG_ARG=\"\r\n\
:loop\r\n\
if \"%~1\"==\"\" goto done\r\n\
if \"%~1\"==\"--repo\" goto arg_repo\r\n\
if \"%~1\"==\"--pattern\" goto arg_pat\r\n\
if \"%~1\"==\"--output\" goto arg_out\r\n\
if \"%~1\"==\"--clobber\" goto arg_clobber\r\n\
set \"TAG_ARG=%~1\"\r\n\
shift\r\n\
goto loop\r\n\
:arg_repo\r\n\
set \"REPO_ARG=%~2\"\r\n\
shift\r\n\
shift\r\n\
goto loop\r\n\
:arg_pat\r\n\
set \"PAT_ARG=%~2\"\r\n\
shift\r\n\
shift\r\n\
goto loop\r\n\
:arg_out\r\n\
set \"OUT_ARG=%~2\"\r\n\
shift\r\n\
shift\r\n\
goto loop\r\n\
:arg_clobber\r\n\
shift\r\n\
goto loop\r\n\
:done\r\n\
>>\"%LOG%\" echo download repo=%REPO_ARG% tag=%TAG_ARG% pat=%PAT_ARG%\r\n\
if not exist \"{rel_win}\\%PAT_ARG%\" (\r\n\
  echo asset missing 1>&2\r\n\
  exit /b 1\r\n\
)\r\n\
copy /y \"{rel_win}\\%PAT_ARG%\" \"%OUT_ARG%\" >nul\r\n\
exit /b %ERRORLEVEL%\r\n",
            auth = if auth_ok { "1" } else { "0" }
        );
        fs::write(shim_dir.join("gh.cmd"), script).expect("write gh.cmd");
    }
    #[cfg(not(windows))]
    {
        use std::os::unix::fs::PermissionsExt;
        let rel_s = release_dir.to_string_lossy();
        let log_s = log_file.to_string_lossy();
        let auth_flag = if auth_ok { "0" } else { "1" };
        let script = format!(
            "#!/usr/bin/env bash\n\
set -euo pipefail\n\
LOG={log_s:?}\n\
if [[ \"${{1:-}}\" == \"auth\" && \"${{2:-}}\" == \"status\" ]]; then\n\
  printf 'auth status\\n' >> \"$LOG\"\n\
  if [[ \"{auth_flag}\" == \"0\" ]]; then exit 0; fi\n\
  echo 'not logged in' >&2\n\
  exit 1\n\
fi\n\
if [[ \"${{1:-}}\" == \"release\" && \"${{2:-}}\" == \"download\" ]]; then\n\
  shift 2\n\
  repo=\"\" pat=\"\" out=\"\" tag=\"\"\n\
  while [[ $# -gt 0 ]]; do\n\
    case \"$1\" in\n\
      --repo) repo=\"$2\"; shift 2 ;;\n\
      --pattern) pat=\"$2\"; shift 2 ;;\n\
      --output) out=\"$2\"; shift 2 ;;\n\
      --clobber) shift ;;\n\
      *) tag=\"$1\"; shift ;;\n\
    esac\n\
  done\n\
  printf 'download repo=%s tag=%s pat=%s\\n' \"$repo\" \"$tag\" \"$pat\" >> \"$LOG\"\n\
  if [[ ! -f {rel_s:?}/\"$pat\" ]]; then\n\
    echo 'asset missing' >&2\n\
    exit 1\n\
  fi\n\
  cp -f {rel_s:?}/\"$pat\" \"$out\"\n\
  exit 0\n\
fi\n\
exit 1\n"
        );
        let p = shim_dir.join("gh");
        fs::write(&p, script).expect("write fake gh");
        fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).expect("chmod gh");
    }
}

#[test]
fn bootstrap_authenticated_gh_latest_pinned_rollback_and_checksum_mismatch() {
    let rel_tmp = TempDirGuard::new("gh-rel");
    let shim_tmp = TempDirGuard::new("gh-shim");
    let inst_tmp = TempDirGuard::new("gh-inst");
    let (target, artifact_name, dest_name) = host_target_and_names();
    let log_file = shim_tmp.path.join("gh.log");

    let b3_bytes = fs::read(b3_bin()).expect("read b3 bin");
    let expected_sha = make_release_dir(&rel_tmp.path, artifact_name, &b3_bytes);
    write_fake_gh(&shim_tmp.path, &rel_tmp.path, true, &log_file);

    let inst_s = inst_tmp.path.to_str().unwrap();
    let f_ver = flag_name("-Version", "--version");
    let f_inst = flag_name("-InstallDir", "--install-dir");
    let f_tgt = flag_name("-Target", "--target");
    let f_rb = flag_name("-Rollback", "--rollback");

    // 1. Default repo (hptbee/b3_Harness) + latest release via authenticated gh
    let (c1, o1, e1) =
        run_bootstrap_env(&[f_inst, inst_s, f_tgt, target], Some(&shim_tmp.path), &[]);
    assert_eq!(c1, 0, "o1={o1}\ne1={e1}");
    assert!(o1.contains("BOOTSTRAP_OK:"), "o1={o1}");
    assert_eq!(
        sha256_file_hex(&inst_tmp.path.join(dest_name)),
        expected_sha
    );

    let log_txt = fs::read_to_string(&log_file).expect("read gh log");
    let dl_lines: Vec<&str> = log_txt
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with("download "))
        .collect();
    assert_eq!(dl_lines.len(), 2, "{log_txt}");
    assert!(
        dl_lines[0].contains("repo=hptbee/b3_Harness")
            && dl_lines[0].contains("tag= ")
            && dl_lines[0].contains("pat=SHA256SUMS.txt"),
        "unexpected sums download log: {}",
        dl_lines[0]
    );
    assert!(
        dl_lines[1].contains("repo=hptbee/b3_Harness")
            && dl_lines[1].contains("tag= ")
            && dl_lines[1].contains(&format!("pat={artifact_name}")),
        "unexpected binary download log: {}",
        dl_lines[1]
    );

    // 2. Pinned tag upgrade + rollback to .prev
    let prior_bytes = write_prior_valid_binary_bytes();
    let prior_sha = make_release_dir(&rel_tmp.path, artifact_name, &prior_bytes);
    let pinned_tag = if cfg!(windows) {
        concat!("v", env!("CARGO_PKG_VERSION"))
    } else {
        "v0.0.9-prior"
    };
    let _ = fs::remove_file(&log_file);
    let (c2, o2, e2) = run_bootstrap_env(
        &[f_ver, pinned_tag, f_inst, inst_s, f_tgt, target],
        Some(&shim_tmp.path),
        &[],
    );
    assert_eq!(c2, 0, "o2={o2}\ne2={e2}");
    assert_eq!(sha256_file_hex(&inst_tmp.path.join(dest_name)), prior_sha);
    let log2 = fs::read_to_string(&log_file).expect("read pinned gh log");
    assert!(
        log2.contains(&format!(
            "repo=hptbee/b3_Harness tag={pinned_tag} pat=SHA256SUMS.txt"
        )) && log2.contains(&format!(
            "repo=hptbee/b3_Harness tag={pinned_tag} pat={artifact_name}"
        )),
        "missing pinned tag invocation in gh log:\n{log2}"
    );

    let (rb_c, rb_o, rb_e) = run_bootstrap_env(&[f_inst, inst_s, f_tgt, target, f_rb], None, &[]);
    assert_eq!(rb_c, 0, "rb_o={rb_o}\nrb_e={rb_e}");
    assert_eq!(
        sha256_file_hex(&inst_tmp.path.join(dest_name)),
        expected_sha
    );

    // 3. Tampered remote binary downloaded via gh is rejected before activation
    fs::write(rel_tmp.path.join(artifact_name), b"tampered-binary").expect("tamper asset");
    let (tc, _, te) =
        run_bootstrap_env(&[f_inst, inst_s, f_tgt, target], Some(&shim_tmp.path), &[]);
    assert_ne!(tc, 0);
    assert!(te.contains("sha256 mismatch"), "te={te}");
    assert_eq!(
        sha256_file_hex(&inst_tmp.path.join(dest_name)),
        expected_sha
    );

    // 4. Missing remote asset fails cleanly via gh
    fs::remove_file(rel_tmp.path.join("SHA256SUMS.txt")).expect("remove sums");
    let (mc, _, me) =
        run_bootstrap_env(&[f_inst, inst_s, f_tgt, target], Some(&shim_tmp.path), &[]);
    assert_ne!(mc, 0);
    assert!(
        me.contains("BOOTSTRAP_FAIL: failed to download SHA256SUMS.txt") && me.contains("via gh"),
        "me={me}"
    );
}

#[test]
fn bootstrap_gh_token_and_offline_never_invokes_gh() {
    let rel_tmp = TempDirGuard::new("gh-tok-rel");
    let shim_tmp = TempDirGuard::new("gh-tok-shim");
    let inst_tmp = TempDirGuard::new("gh-tok-inst");
    let (target, artifact_name, dest_name) = host_target_and_names();
    let log_file = shim_tmp.path.join("gh.log");

    let b3_bytes = fs::read(b3_bin()).expect("read b3 bin");
    let expected_sha = make_release_dir(&rel_tmp.path, artifact_name, &b3_bytes);
    // auth status fails, but GH_TOKEN env enables gh release download cleanly
    write_fake_gh(&shim_tmp.path, &rel_tmp.path, false, &log_file);

    let rel_s = rel_tmp.path.to_str().unwrap();
    let inst_s = inst_tmp.path.to_str().unwrap();
    let f_rel = flag_name("-ReleaseDir", "--release-dir");
    let f_inst = flag_name("-InstallDir", "--install-dir");
    let f_tgt = flag_name("-Target", "--target");

    // 1. Offline -ReleaseDir never calls gh even when fake gh is first on PATH
    let (oc, oo, oe) = run_bootstrap_env(
        &[f_rel, rel_s, f_inst, inst_s, f_tgt, target],
        Some(&shim_tmp.path),
        &[],
    );
    assert_eq!(oc, 0, "oo={oo}\noe={oe}");
    assert!(!log_file.exists(), "offline install must not invoke gh");

    // 2. GH_TOKEN enables remote download via gh even when `gh auth status` exits 1
    let inst_tok = inst_tmp.path.join("tok");
    let (tc, to, te) = run_bootstrap_env(
        &[f_inst, inst_tok.to_str().unwrap(), f_tgt, target],
        Some(&shim_tmp.path),
        &[("GH_TOKEN", "test-private-token")],
    );
    assert_eq!(tc, 0, "to={to}\nte={te}");
    assert_eq!(sha256_file_hex(&inst_tok.join(dest_name)), expected_sha);

    // 3. On Unix, unauthenticated gh falls back cleanly to curl without invoking `gh release download`
    #[cfg(not(windows))]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::remove_file(&log_file);
        let curl_p = shim_tmp.path.join("curl");
        fs::write(
            &curl_p,
            "#!/usr/bin/env bash\necho 'HTTP 404' >&2\nexit 22\n",
        )
        .expect("write fake curl");
        fs::set_permissions(&curl_p, fs::Permissions::from_mode(0o755)).expect("chmod curl");
        let inst_fail = inst_tmp.path.join("unauth");
        let (fc, _, fe) = run_bootstrap_env(
            &[f_inst, inst_fail.to_str().unwrap(), f_tgt, target],
            Some(&shim_tmp.path),
            &[],
        );
        assert_ne!(fc, 0);
        assert!(fe.contains("gh auth login"), "fe={fe}");
        let log_unauth = fs::read_to_string(&log_file).unwrap_or_default();
        assert!(
            log_unauth.contains("auth status") && !log_unauth.contains("download "),
            "unauthenticated gh must not invoke release download: {log_unauth}"
        );
    }
}

fn write_hanging_binary_bytes() -> Vec<u8> {
    #[cfg(unix)]
    {
        b"#!/bin/sh\nsh -c 'trap \"\" TERM; exec sleep 30' &\nchild=$!\nif [ -n \"${B3_HANG_PARENT_PID_FILE:-}\" ]; then\n  printf '%s\\n' \"$$\" > \"$B3_HANG_PARENT_PID_FILE\"\nfi\nif [ -n \"${B3_HANG_CHILD_PID_FILE:-}\" ]; then\n  printf '%s\\n' \"$child\" > \"$B3_HANG_CHILD_PID_FILE\"\nfi\nwait \"$child\"\n".to_vec()
    }
    #[cfg(windows)]
    {
        let build_tmp = TempDirGuard::new("hang-bin");
        let src_path = build_tmp.path.join("hang.rs");
        let exe_path = build_tmp.path.join("hang.exe");
        fs::write(
            &src_path,
            r#"use std::process::Command;
use std::thread;
use std::time::Duration;

fn main() {
    if std::env::args().any(|a| a == "--child") {
        thread::sleep(Duration::from_secs(30));
        return;
    }
    if let Some(p) = std::env::var_os("B3_HANG_PARENT_PID_FILE") {
        let _ = std::fs::write(p, std::process::id().to_string());
    }
    let exe = std::env::current_exe().expect("current_exe");
    let mut child = Command::new(exe)
        .arg("--child")
        .spawn()
        .expect("spawn hang child");
    if let Some(p) = std::env::var_os("B3_HANG_CHILD_PID_FILE") {
        let _ = std::fs::write(p, child.id().to_string());
    }
    let _ = child.wait();
}
"#,
        )
        .expect("write hang.rs");
        let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
        let out = Command::new(rustc)
            .arg(&src_path)
            .arg("-o")
            .arg(&exe_path)
            .output()
            .expect("compile hanging binary with rustc");
        assert!(
            out.status.success(),
            "rustc hang.rs failed: {}",
            norm_lf(&out.stderr)
        );
        fs::read(&exe_path).expect("read compiled hang.exe")
    }
}

fn is_pid_alive(pid: u32) -> bool {
    #[cfg(windows)]
    {
        let out = Command::new("tasklist.exe")
            .args(["/FI", &format!("PID eq {pid}"), "/NH", "/FO", "CSV"])
            .output()
            .expect("run tasklist.exe");
        let stdout = String::from_utf8_lossy(&out.stdout);
        let pid_col = format!(",\"{pid}\",");
        stdout.lines().any(|line| line.contains(&pid_col))
    }
    #[cfg(unix)]
    {
        Command::new("kill")
            .args(["-0", &pid.to_string()])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }
}

fn wait_pid_dead(pid: u32) -> bool {
    for _ in 0..20 {
        if !is_pid_alive(pid) {
            return true;
        }
        thread::sleep(Duration::from_millis(50));
    }
    !is_pid_alive(pid)
}

#[test]
fn bootstrap_pinned_version_mismatch_rejected_preserving_active_and_prev() {
    let rel_tmp = TempDirGuard::new("pin-mismatch-rel");
    let inst_tmp = TempDirGuard::new("pin-mismatch-inst");
    let (target, artifact_name, dest_name) = host_target_and_names();

    let b3_bytes = fs::read(b3_bin()).expect("read b3 bin");
    make_release_dir(&rel_tmp.path, artifact_name, &b3_bytes);

    let dest_bin = inst_tmp.path.join(dest_name);
    let prev_bin = inst_tmp.path.join(format!("{dest_name}.prev"));
    fs::write(&dest_bin, b"ACTIVE_PIN_SENTINEL").unwrap();
    fs::write(&prev_bin, b"PREV_PIN_SENTINEL").unwrap();

    let rel_s = rel_tmp.path.to_str().unwrap();
    let inst_s = inst_tmp.path.to_str().unwrap();
    let f_rel = flag_name("-ReleaseDir", "--release-dir");
    let f_inst = flag_name("-InstallDir", "--install-dir");
    let f_tgt = flag_name("-Target", "--target");
    let f_ver = flag_name("-Version", "--version");
    let f_dry = flag_name("-DryRun", "--dry-run");

    // 1. Dry-run with mismatched pinned version fails closed
    let (dc, do_, de) = run_bootstrap(&[
        f_rel, rel_s, f_inst, inst_s, f_tgt, target, f_ver, "v9.9.9", f_dry,
    ]);
    assert_ne!(dc, 0, "mismatched pinned dry-run must fail:\n{do_}\n{de}");
    assert!(de.contains("BOOTSTRAP_FAIL:"), "de={de}");
    assert_eq!(fs::read(&dest_bin).unwrap(), b"ACTIVE_PIN_SENTINEL");
    assert_eq!(fs::read(&prev_bin).unwrap(), b"PREV_PIN_SENTINEL");

    // 2. Live install with mismatched pinned version fails closed & leaves no lock/staging
    let (lc, lo, le) =
        run_bootstrap(&[f_rel, rel_s, f_inst, inst_s, f_tgt, target, f_ver, "v9.9.9"]);
    assert_ne!(lc, 0, "mismatched pinned install must fail:\n{lo}\n{le}");
    assert!(le.contains("BOOTSTRAP_FAIL:"), "le={le}");
    assert_eq!(fs::read(&dest_bin).unwrap(), b"ACTIVE_PIN_SENTINEL");
    assert_eq!(fs::read(&prev_bin).unwrap(), b"PREV_PIN_SENTINEL");
    assert!(!inst_tmp.path.join(".b3-bootstrap.lock").exists());
    let entries: Vec<String> = fs::read_dir(&inst_tmp.path)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert!(
        !entries
            .iter()
            .any(|n| n.contains(".new.") || n.contains(".prev.tmp.")),
        "leftover temp files found: {entries:?}"
    );
}

#[test]
fn bootstrap_pinned_version_exact_match_accepted_dry_run_and_live() {
    let rel_tmp = TempDirGuard::new("pin-exact-rel");
    let inst_base = TempDirGuard::new("pin-exact-inst");
    let inst_dir = inst_base.path.join("nested").join("bin");
    let (target, artifact_name, dest_name) = host_target_and_names();

    let b3_bytes = fs::read(b3_bin()).expect("read b3 bin");
    let expected_sha = make_release_dir(&rel_tmp.path, artifact_name, &b3_bytes);
    let exact_tag = concat!("v", env!("CARGO_PKG_VERSION"));

    let rel_s = rel_tmp.path.to_str().unwrap();
    let inst_s = inst_dir.to_str().unwrap();
    let f_rel = flag_name("-ReleaseDir", "--release-dir");
    let f_inst = flag_name("-InstallDir", "--install-dir");
    let f_tgt = flag_name("-Target", "--target");
    let f_ver = flag_name("-Version", "--version");
    let f_dry = flag_name("-DryRun", "--dry-run");

    // 1. Dry-run with exact pinned version succeeds without mutating filesystem
    let (dc, do_, de) = run_bootstrap(&[
        f_rel, rel_s, f_inst, inst_s, f_tgt, target, f_ver, exact_tag, f_dry,
    ]);
    assert_eq!(dc, 0, "exact pinned dry-run failed:\n{do_}\n{de}");
    assert!(do_.contains("DRY_RUN:"), "do={do_}");
    assert!(!inst_base.path.join("nested").exists());

    // 2. Live install with exact pinned version succeeds
    let (lc, lo, le) = run_bootstrap(&[
        f_rel, rel_s, f_inst, inst_s, f_tgt, target, f_ver, exact_tag,
    ]);
    assert_eq!(lc, 0, "exact pinned install failed:\n{lo}\n{le}");
    assert!(lo.contains("BOOTSTRAP_OK:"), "lo={lo}");
    assert!(
        lo.contains(concat!("version=b3 ", env!("CARGO_PKG_VERSION"))),
        "lo={lo}"
    );
    assert_eq!(sha256_file_hex(&inst_dir.join(dest_name)), expected_sha);
    assert!(!inst_dir.join(".b3-bootstrap.lock").exists());
}

#[test]
fn bootstrap_hanging_smoke_check_times_out_and_preserves_active_and_prev() {
    let rel_tmp = TempDirGuard::new("hang-rel");
    let inst_tmp = TempDirGuard::new("hang-inst");
    let stage_tmp = TempDirGuard::new("hang-stage");
    let (target, artifact_name, dest_name) = host_target_and_names();

    let hang_bytes = write_hanging_binary_bytes();
    make_release_dir(&rel_tmp.path, artifact_name, &hang_bytes);

    let dest_bin = inst_tmp.path.join(dest_name);
    let prev_bin = inst_tmp.path.join(format!("{dest_name}.prev"));
    fs::write(&dest_bin, b"ACTIVE_HANG_SENTINEL").unwrap();
    fs::write(&prev_bin, b"PREV_HANG_SENTINEL").unwrap();

    let parent_pid_file = rel_tmp.path.join("hang-parent.pid");
    let child_pid_file = rel_tmp.path.join("hang-child.pid");
    let stage_s = stage_tmp.path.to_str().unwrap();
    let parent_pid_s = parent_pid_file.to_str().unwrap();
    let child_pid_s = child_pid_file.to_str().unwrap();

    let f_rel = flag_name("-ReleaseDir", "--release-dir");
    let f_inst = flag_name("-InstallDir", "--install-dir");
    let f_tgt = flag_name("-Target", "--target");

    let start = Instant::now();
    let (c, o, e) = run_bootstrap_env(
        &[
            f_rel,
            rel_tmp.path.to_str().unwrap(),
            f_inst,
            inst_tmp.path.to_str().unwrap(),
            f_tgt,
            target,
        ],
        None,
        &[
            ("TEMP", stage_s),
            ("TMP", stage_s),
            ("TMPDIR", stage_s),
            ("B3_HANG_PARENT_PID_FILE", parent_pid_s),
            ("B3_HANG_CHILD_PID_FILE", child_pid_s),
        ],
    );
    let elapsed = start.elapsed();

    assert_ne!(c, 0, "hanging smoke check must abort:\n{o}\n{e}");
    assert!(
        elapsed >= Duration::from_secs(4) && elapsed < Duration::from_secs(15),
        "hanging smoke check outside bounded timeout window (4s..15s): {elapsed:?}"
    );
    assert!(e.contains("BOOTSTRAP_FAIL:"), "e={e}");
    assert!(
        o.contains("timed out") || e.contains("timed out"),
        "expected timeout error message in stdout/stderr:\no={o}\ne={e}"
    );

    let parent_pid: u32 = fs::read_to_string(&parent_pid_file)
        .expect("parent pid file must be written by hanging smoke binary")
        .trim()
        .parse()
        .expect("parse parent pid");
    let child_pid: u32 = fs::read_to_string(&child_pid_file)
        .expect("child pid file must be written by hanging smoke binary")
        .trim()
        .parse()
        .expect("parse child pid");
    assert_ne!(parent_pid, 0);
    assert_ne!(child_pid, 0);
    assert_ne!(parent_pid, child_pid);
    assert!(
        wait_pid_dead(parent_pid),
        "smoke-check parent process {parent_pid} is still alive after timeout"
    );
    assert!(
        wait_pid_dead(child_pid),
        "smoke-check child process {child_pid} is still alive after timeout"
    );
    assert!(
        is_pid_alive(std::process::id()),
        "unrelated test runner process must remain alive"
    );

    assert_eq!(fs::read(&dest_bin).unwrap(), b"ACTIVE_HANG_SENTINEL");
    assert_eq!(fs::read(&prev_bin).unwrap(), b"PREV_HANG_SENTINEL");
    assert!(!inst_tmp.path.join(".b3-bootstrap.lock").exists());

    let entries: Vec<String> = fs::read_dir(&inst_tmp.path)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert!(
        !entries
            .iter()
            .any(|n| n.contains(".new.") || n.contains(".prev.tmp.")),
        "leftover temp files found: {entries:?}"
    );

    let stage_entries: Vec<String> = fs::read_dir(&stage_tmp.path)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert!(
        !stage_entries
            .iter()
            .any(|n| n.starts_with("b3-bootstrap-") || n.starts_with("b3-smoke-")),
        "leftover staging/smoke entries found: {stage_entries:?}"
    );
}

#[test]
fn bootstrap_cross_target_dry_run_succeeds_and_live_install_fails_closed() {
    let rel_tmp = TempDirGuard::new("cross-rel");
    let inst_base = TempDirGuard::new("cross-inst");
    let inst_dir = inst_base.path.join("nested").join("bin");
    let (host_target, _, _) = host_target_and_names();
    let (cross_target, cross_artifact, cross_dest) = if host_target == "aarch64-apple-darwin" {
        (
            "x86_64-unknown-linux-gnu",
            "b3-x86_64-unknown-linux-gnu",
            "b3",
        )
    } else {
        ("aarch64-apple-darwin", "b3-aarch64-apple-darwin", "b3")
    };

    make_release_dir(&rel_tmp.path, cross_artifact, b"CROSS_TARGET_PAYLOAD");

    let rel_s = rel_tmp.path.to_str().unwrap();
    let inst_s = inst_dir.to_str().unwrap();
    let f_rel = flag_name("-ReleaseDir", "--release-dir");
    let f_inst = flag_name("-InstallDir", "--install-dir");
    let f_tgt = flag_name("-Target", "--target");
    let f_ver = flag_name("-Version", "--version");
    let f_dry = flag_name("-DryRun", "--dry-run");
    let f_rb = flag_name("-Rollback", "--rollback");
    let exact_tag = concat!("v", env!("CARGO_PKG_VERSION"));

    // 1. Cross-target --dry-run succeeds (with and without pinned --version) without mutating FS
    let (dc, do_, de) = run_bootstrap(&[
        f_rel,
        rel_s,
        f_inst,
        inst_s,
        f_tgt,
        cross_target,
        f_ver,
        exact_tag,
        f_dry,
    ]);
    assert_eq!(dc, 0, "cross-target dry-run failed:\n{do_}\n{de}");
    assert!(do_.contains("DRY_RUN:"), "do={do_}");
    assert!(!inst_base.path.join("nested").exists());

    // 2. Cross-target live install fails closed without creating InstallDir
    let (lc, lo, le) = run_bootstrap(&[f_rel, rel_s, f_inst, inst_s, f_tgt, cross_target]);
    assert_ne!(lc, 0, "cross-target live install must fail:\n{lo}\n{le}");
    assert!(le.contains("BOOTSTRAP_FAIL:"), "le={le}");
    assert!(!inst_base.path.join("nested").exists());

    // 3. Cross-target live rollback fails closed while preserving existing files
    let rb_dir = inst_base.path.join("existing");
    fs::create_dir_all(&rb_dir).unwrap();
    let rb_dest = rb_dir.join(cross_dest);
    let rb_prev = rb_dir.join(format!("{cross_dest}.prev"));
    fs::write(&rb_dest, b"CROSS_ACTIVE").unwrap();
    fs::write(&rb_prev, b"CROSS_PREV").unwrap();
    let (rc, ro, re) =
        run_bootstrap(&[f_inst, rb_dir.to_str().unwrap(), f_tgt, cross_target, f_rb]);
    assert_ne!(rc, 0, "cross-target live rollback must fail:\n{ro}\n{re}");
    assert!(re.contains("ROLLBACK_FAIL:"), "re={re}");
    assert_eq!(fs::read(&rb_dest).unwrap(), b"CROSS_ACTIVE");
    assert_eq!(fs::read(&rb_prev).unwrap(), b"CROSS_PREV");
}

#[test]
fn bootstrap_repeat_idempotent_offline_and_private_repo_auth_failure() {
    let rel_tmp = TempDirGuard::new("repeat-rel");
    let inst_tmp = TempDirGuard::new("repeat-inst");
    let (target, artifact_name, dest_name) = host_target_and_names();

    let b3_bytes = fs::read(b3_bin()).expect("read b3 bin");
    let expected_sha = make_release_dir(&rel_tmp.path, artifact_name, &b3_bytes);

    let rel_s = rel_tmp.path.to_str().unwrap();
    let inst_s = inst_tmp.path.to_str().unwrap();
    let f_rel = flag_name("-ReleaseDir", "--release-dir");
    let f_inst = flag_name("-InstallDir", "--install-dir");
    let f_tgt = flag_name("-Target", "--target");

    let dest_bin = inst_tmp.path.join(dest_name);
    let prev_bin = inst_tmp.path.join(format!("{dest_name}.prev"));

    // 1. Repeat idempotent offline --release-dir install produces identical binary & .prev with zero leftover temp/lock
    for pass in 1..=2 {
        let (c, o, e) = run_bootstrap(&[f_rel, rel_s, f_inst, inst_s, f_tgt, target]);
        assert_eq!(c, 0, "offline install pass {pass} failed:\n{o}\n{e}");
        assert!(o.contains("BOOTSTRAP_OK:"), "pass {pass} o={o}");
        assert_eq!(sha256_file_hex(&dest_bin), expected_sha);
        assert!(!inst_tmp.path.join(".b3-bootstrap.lock").exists());
    }
    assert_eq!(sha256_file_hex(&prev_bin), expected_sha);
    let entries: Vec<String> = fs::read_dir(&inst_tmp.path)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert!(
        !entries
            .iter()
            .any(|n| n.contains(".new.") || n.contains(".prev.tmp.")),
        "leftover temp files after repeat offline install: {entries:?}"
    );

    // 2. Private-repo auth failure preserves active binary & .prev and emits clear guidance
    let priv_inst = TempDirGuard::new("priv-fail-inst");
    let priv_dest = priv_inst.path.join(dest_name);
    let priv_prev = priv_inst.path.join(format!("{dest_name}.prev"));
    fs::write(&priv_dest, b"ACTIVE_PRIVATE_SENTINEL").unwrap();
    fs::write(&priv_prev, b"PREV_PRIVATE_SENTINEL").unwrap();
    let priv_inst_s = priv_inst.path.to_str().unwrap();

    // (a) Authenticated gh failing private-repo release download preserves active/.prev
    let empty_rel = TempDirGuard::new("priv-empty-rel");
    let shim_auth = TempDirGuard::new("priv-shim-auth");
    let log_auth = shim_auth.path.join("gh.log");
    write_fake_gh(&shim_auth.path, &empty_rel.path, true, &log_auth);
    let (fc_gh, fo_gh, fe_gh) = run_bootstrap_env(
        &[f_inst, priv_inst_s, f_tgt, target],
        Some(&shim_auth.path),
        &[],
    );
    assert_ne!(
        fc_gh, 0,
        "missing private asset via gh must fail:\n{fo_gh}\n{fe_gh}"
    );
    assert!(fe_gh.contains("BOOTSTRAP_FAIL:"), "fe_gh={fe_gh}");
    assert_eq!(fs::read(&priv_dest).unwrap(), b"ACTIVE_PRIVATE_SENTINEL");
    assert_eq!(fs::read(&priv_prev).unwrap(), b"PREV_PRIVATE_SENTINEL");
    assert!(!priv_inst.path.join(".b3-bootstrap.lock").exists());

    // (b) On Unix, unauthenticated gh + failing curl emits GH_TOKEN/GITHUB_TOKEN, gh auth login, and --release-dir guidance
    #[cfg(not(windows))]
    {
        use std::os::unix::fs::PermissionsExt;
        let shim_unauth = TempDirGuard::new("priv-shim-unauth");
        let log_unauth = shim_unauth.path.join("gh.log");
        write_fake_gh(&shim_unauth.path, &empty_rel.path, false, &log_unauth);
        let curl_p = shim_unauth.path.join("curl");
        fs::write(
            &curl_p,
            "#!/usr/bin/env bash\necho 'HTTP 401/404' >&2\nexit 22\n",
        )
        .expect("write fake curl");
        fs::set_permissions(&curl_p, fs::Permissions::from_mode(0o755)).expect("chmod curl");
        let (fc_u, fo_u, fe_u) = run_bootstrap_env(
            &[f_inst, priv_inst_s, f_tgt, target],
            Some(&shim_unauth.path),
            &[],
        );
        assert_ne!(
            fc_u, 0,
            "unauthenticated private download must fail:\n{fo_u}\n{fe_u}"
        );
        assert!(fe_u.contains("BOOTSTRAP_FAIL:"), "fe_u={fe_u}");
        assert!(
            fe_u.contains("GH_TOKEN/GITHUB_TOKEN")
                && fe_u.contains("gh auth login")
                && fe_u.contains("--release-dir"),
            "missing private-repo auth/offline guidance: {fe_u}"
        );
        assert_eq!(fs::read(&priv_dest).unwrap(), b"ACTIVE_PRIVATE_SENTINEL");
        assert_eq!(fs::read(&priv_prev).unwrap(), b"PREV_PRIVATE_SENTINEL");
        assert!(!priv_inst.path.join(".b3-bootstrap.lock").exists());
    }

    let _no_gh_mirrors = TempDirGuard::new("no-gh-path");
    let path_without_gh: std::ffi::OsString = {
        let cur = std::env::var_os("PATH").unwrap_or_default();
        let mut kept: Vec<std::path::PathBuf> = Vec::new();
        for (idx, dir) in std::env::split_paths(&cur).enumerate() {
            if !dir.join("gh").exists() && !dir.join("gh.exe").exists() {
                kept.push(dir);
                continue;
            }
            #[cfg(unix)]
            {
                let mirror = _no_gh_mirrors.path.join(format!("m{idx}"));
                fs::create_dir_all(&mirror).expect("create no-gh mirror dir");
                if let Ok(entries) = fs::read_dir(&dir) {
                    for ent in entries.flatten() {
                        let name = ent.file_name();
                        if name == "gh" || name == "gh.exe" {
                            continue;
                        }
                        let _ = std::os::unix::fs::symlink(ent.path(), mirror.join(&name));
                    }
                }
                kept.push(mirror);
            }
            #[cfg(not(unix))]
            let _ = idx;
        }
        std::env::join_paths(kept).expect("join PATH without gh")
    };
    let path_without_gh_str = path_without_gh.to_string_lossy().into_owned();

    let f_ver = flag_name("-Version", "--version");

    // (c) Missing gh + control-char/multiline GH_TOKEN fails before network/FS mutation without leaking secret
    let tok_bad = "secret-line-1\nheader = \"X-Injected: yes\"";
    let (fc_ctrl, fo_ctrl, fe_ctrl) = run_bootstrap_env(
        &[f_inst, priv_inst_s, f_tgt, target, f_ver, "v2.3.0"],
        None,
        &[
            ("PATH", path_without_gh_str.as_str()),
            ("GH_TOKEN", tok_bad),
        ],
    );
    assert_ne!(
        fc_ctrl, 0,
        "control-char/multiline GH_TOKEN must fail:\n{fo_ctrl}\n{fe_ctrl}"
    );
    assert!(
        fe_ctrl.contains("invalid GH_TOKEN/GITHUB_TOKEN"),
        "fe_ctrl={fe_ctrl}"
    );
    assert!(
        !fe_ctrl.contains("secret-line-1"),
        "token leaked: {fe_ctrl}"
    );
    assert_eq!(fs::read(&priv_dest).unwrap(), b"ACTIVE_PRIVATE_SENTINEL");
    assert_eq!(fs::read(&priv_prev).unwrap(), b"PREV_PRIVATE_SENTINEL");

    // (d) Missing gh + valid-syntax GH_TOKEN exercises GitHub Releases API fallback (Unix fake curl proves release.json cache reuse; Windows exercises API failure redaction)
    #[cfg(not(windows))]
    {
        use std::os::unix::fs::PermissionsExt;
        let api_rel = TempDirGuard::new("priv-api-rel");
        let b3_bytes = fs::read(b3_bin()).expect("read b3 bin");
        let sha_hex = make_release_dir(&api_rel.path, artifact_name, &b3_bytes);
        let shim_api = TempDirGuard::new("priv-shim-api");
        let api_log = shim_api.path.join("curl_api.log");
        let curl_api = shim_api.path.join("curl");
        let tag = concat!("v", env!("CARGO_PKG_VERSION"));
        let release_json_body = format!(
            "{{\"tag_name\":\"{tag}\",\"assets\":[{{\"name\":\"SHA256SUMS.txt\",\"url\":\"https://api.github.com/repos/hptbee/b3_Harness/releases/assets/101\"}},{{\"name\":\"{artifact_name}\",\"url\":\"https://api.github.com/repos/hptbee/b3_Harness/releases/assets/102\"}}]}}"
        );
        let script = format!(
            r#"#!/usr/bin/env bash
set -euo pipefail
out=""
url=""
cfg=""
for a in "$@"; do
  if [[ "$a" == http* ]]; then url="$a"; fi
done
args=("$@")
for ((i=0; i<${{#args[@]}}; i++)); do
  if [[ "${{args[$i]}}" == "-o" ]]; then out="${{args[$((i+1))]}}"; fi
  if [[ "${{args[$i]}}" == "-K" ]]; then cfg="$(cat)"; fi
done
printf '%s\n' "$url" >> "{log}"
case "$url" in
  *"/releases/tags/{tag}")
    printf '%s' '{json}' > "$out"
    ;;
  *"/releases/assets/101")
    cp -f "{rel}/SHA256SUMS.txt" "$out"
    ;;
  *"/releases/assets/102")
    cp -f "{rel}/{art}" "$out"
    ;;
  *)
    exit 22
    ;;
esac
"#,
            log = api_log.to_str().unwrap(),
            tag = tag,
            json = release_json_body,
            rel = api_rel.path.to_str().unwrap(),
            art = artifact_name,
        );
        fs::write(&curl_api, script).expect("write fake curl");
        fs::set_permissions(&curl_api, fs::Permissions::from_mode(0o755)).expect("chmod curl");

        let api_inst = TempDirGuard::new("priv-api-inst");
        let api_inst_s = api_inst.path.to_str().unwrap();
        let api_path = format!("{}:{path_without_gh_str}", shim_api.path.display());
        let (ac, ao, ae) = run_bootstrap_env(
            &[f_inst, api_inst_s, f_tgt, target, f_ver, tag],
            None,
            &[
                ("PATH", api_path.as_str()),
                ("GH_TOKEN", "secret-valid-token-abc"),
            ],
        );
        assert_eq!(ac, 0, "API token fallback failed:\n{ao}\n{ae}");
        assert_eq!(sha256_file_hex(&api_inst.path.join(dest_name)), sha_hex);
        let calls = fs::read_to_string(&api_log).unwrap();
        assert_eq!(
            calls.matches("/releases/tags/").count(),
            1,
            "release.json must be cached across SHA256SUMS.txt + binary: {calls}"
        );
    }
    #[cfg(windows)]
    {
        let api_rel = TempDirGuard::new("priv-win-api-rel");
        let b3_bytes = fs::read(b3_bin()).expect("read b3 bin");
        let sha_hex = make_release_dir(&api_rel.path, artifact_name, &b3_bytes);
        let mock_dir = TempDirGuard::new("priv-win-mock");
        let runner_ps1 = mock_dir.path.join("mock-api-runner.ps1");
        let api_log = mock_dir.path.join("win_api.log");
        let tag = concat!("v", env!("CARGO_PKG_VERSION"));
        let bs_script = common::repo_root().join("scripts/bootstrap-b3.ps1");
        let tok_secret = "secret-valid-token-xyz-redact";

        let runner_body = format!(
            r#"$ErrorActionPreference = 'Stop'
$logPath = '{log}'
function global:Invoke-RestMethod {{
    param([string]$Uri, [hashtable]$Headers, [string]$UserAgent, [switch]$UseBasicParsing)
    Add-Content -LiteralPath $logPath -Value "REST:$Uri"
    if ($env:B3_MOCK_AUTH_HEADER -and $Headers['Authorization'] -ne "Bearer $($env:GH_TOKEN)") {{
        throw "unexpected auth header"
    }}
    if ($env:B3_MOCK_FAIL -eq '1') {{
        throw "Response status code does not indicate success: 401 (Unauthorized) token=$($env:GH_TOKEN)"
    }}
    return [pscustomobject]@{{
        tag_name = '{tag}'
        assets   = @(
            [pscustomobject]@{{ name = 'SHA256SUMS.txt'; url = 'https://api.github.com/repos/hptbee/b3_Harness/releases/assets/101' }},
            [pscustomobject]@{{ name = '{art}'; url = 'https://api.github.com/repos/hptbee/b3_Harness/releases/assets/102' }}
        )
    }}
}}
function global:Invoke-WebRequest {{
    param([string]$Uri, [hashtable]$Headers, [string]$UserAgent, [string]$OutFile, [switch]$PassThru, [switch]$UseBasicParsing)
    Add-Content -LiteralPath $logPath -Value "WEB:$Uri"
    if ($Headers['Authorization'] -ne "Bearer $($env:GH_TOKEN)") {{
        throw "unexpected asset auth header"
    }}
    if ($Uri -like '*/releases/assets/101') {{
        Copy-Item -LiteralPath '{rel}\SHA256SUMS.txt' -Destination $OutFile -Force
    }} elseif ($Uri -like '*/releases/assets/102') {{
        Copy-Item -LiteralPath '{rel}\{art}' -Destination $OutFile -Force
    }} else {{
        throw "unexpected asset URI: $Uri"
    }}
    if ($PassThru) {{
        return [pscustomobject]@{{
            BaseResponse = [pscustomobject]@{{
                ResponseUri = [Uri]'https://objects.githubusercontent.com/b3-mock-asset'
            }}
        }}
    }}
}}
$scriptArgs = $args[1..($args.Length - 1)]
& $args[0] @scriptArgs
exit $LASTEXITCODE
"#,
            log = api_log.to_str().unwrap().replace('\'', "''"),
            tag = tag,
            art = artifact_name,
            rel = api_rel.path.to_str().unwrap().replace('\'', "''"),
        );
        fs::write(&runner_ps1, runner_body).expect("write mock-api-runner.ps1");

        // 1. Deterministic 401 auth failure: redacts token, emits API/auth guidance, preserves active/.prev & lock
        let out_fail = Command::new("powershell")
            .args([
                "-NoProfile",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
                runner_ps1.to_str().unwrap(),
                bs_script.to_str().unwrap(),
                f_inst,
                priv_inst_s,
                f_tgt,
                target,
                f_ver,
                tag,
            ])
            .env("PATH", path_without_gh_str.as_str())
            .env("GH_TOKEN", tok_secret)
            .env("B3_MOCK_FAIL", "1")
            .env("B3_MOCK_AUTH_HEADER", "1")
            .output()
            .expect("run deterministic mock auth failure");
        let ae_fail = norm_lf(&out_fail.stderr);
        assert!(
            !out_fail.status.success(),
            "mocked 401 via GitHub API fallback must fail"
        );
        assert!(ae_fail.contains("GitHub Releases API"), "ae={ae_fail}");
        assert!(ae_fail.contains("GH_TOKEN/GITHUB_TOKEN"), "ae={ae_fail}");
        assert!(ae_fail.contains("[REDACTED]"), "ae={ae_fail}");
        assert!(
            !ae_fail.contains(tok_secret),
            "token leaked in error: {ae_fail}"
        );
        assert_eq!(fs::read(&priv_dest).unwrap(), b"ACTIVE_PRIVATE_SENTINEL");
        assert_eq!(fs::read(&priv_prev).unwrap(), b"PREV_PRIVATE_SENTINEL");
        assert!(!priv_inst.path.join(".b3-bootstrap.lock").exists());

        // 2. Deterministic API success: downloads checksums + artifact, caches release.json (REST queried once)
        let _ = fs::remove_file(&api_log);
        let api_inst = TempDirGuard::new("priv-win-api-inst");
        let out_ok = Command::new("powershell")
            .args([
                "-NoProfile",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
                runner_ps1.to_str().unwrap(),
                bs_script.to_str().unwrap(),
                f_inst,
                api_inst.path.to_str().unwrap(),
                f_tgt,
                target,
                f_ver,
                tag,
            ])
            .env("PATH", path_without_gh_str.as_str())
            .env("GH_TOKEN", tok_secret)
            .env("B3_MOCK_FAIL", "0")
            .env("B3_MOCK_AUTH_HEADER", "1")
            .output()
            .expect("run deterministic mock API success");
        let ao_ok = norm_lf(&out_ok.stdout);
        let ae_ok = norm_lf(&out_ok.stderr);
        assert!(
            out_ok.status.success(),
            "mocked Windows API token fallback failed:\n{ao_ok}\n{ae_ok}"
        );
        assert_eq!(sha256_file_hex(&api_inst.path.join(dest_name)), sha_hex);
        let calls = fs::read_to_string(&api_log).unwrap();
        assert_eq!(
            calls.matches("/releases/tags/").count(),
            1,
            "release.json must be cached across SHA256SUMS.txt + binary: {calls}"
        );
        assert_eq!(calls.matches("/releases/assets/").count(), 2, "{calls}");
    }
}

#[cfg(unix)]
#[test]
fn pr101r5_failed_backup_and_restore_preserve_recovery_material_and_report_truthfully() {
    use std::os::unix::fs::PermissionsExt;

    let tmp = TempDirGuard::new("pr101r5-recovery");
    let release = tmp.path.join("release");
    let install = tmp.path.join("install");
    let shim = tmp.path.join("shim");
    fs::create_dir_all(&install).unwrap();
    fs::create_dir_all(&shim).unwrap();
    let (target, artifact, name) = host_target_and_names();
    let new_bytes = fs::read(b3_bin()).unwrap();
    make_release_dir(&release, artifact, &new_bytes);
    let active = install.join(name);
    let prev = install.join(format!("{name}.prev"));
    let current = write_prior_valid_binary_bytes();
    let mut older = current.clone();
    older.extend_from_slice(b"\n# older\n");
    fs::write(&active, &current).unwrap();
    fs::write(&prev, &older).unwrap();
    let mark = tmp.path.join("backup-failed");
    let mv = shim.join("mv");
    fs::write(
        &mv,
        r#"#!/usr/bin/env bash
if [[ "${!#}" == "$PREV" ]]; then
    : > "$MARK"
    exit 76
fi
if [[ "${!#}" == "$ACTIVE" && -f "$MARK" ]]; then
    exit 77
fi
exec /bin/mv "$@"
"#,
    )
    .unwrap();
    for p in [&active, &prev, &mv] {
        fs::set_permissions(p, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let (code, out, err) = run_bootstrap_env(
        &[
            "--release-dir",
            release.to_str().unwrap(),
            "--install-dir",
            install.to_str().unwrap(),
            "--target",
            target,
        ],
        Some(&shim),
        &[
            ("PREV", prev.to_str().unwrap()),
            ("ACTIVE", active.to_str().unwrap()),
            ("MARK", mark.to_str().unwrap()),
        ],
    );
    assert!(mark.exists(), "backup step not reached: {out} {err}");
    assert_ne!(code, 0, "{out} {err}");
    assert_eq!(fs::read(&prev).unwrap(), older);
    if fs::read(&active).unwrap() != current {
        let msg = format!("{out} {err}");
        assert!(!msg.contains("restored active binary"), "{msg}");
        let recovery = fs::read_dir(&install)
            .unwrap()
            .flatten()
            .find(|e| fs::read(e.path()).is_ok_and(|bytes| bytes == current));
        let recovery = recovery.expect("must keep the last active binary for recovery");
        let leaf = recovery.file_name().to_string_lossy().into_owned();
        assert!(msg.contains(&leaf), "missing recovery location: {msg}");
    }
}

#[cfg(windows)]
#[test]
fn v299_t008_diagnostic_cargo_log_parser_controls() {
    let root = repo_root();
    let temp = TempDirGuard::new("v299-t008-parser");
    let out = Command::new("powershell")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
        ])
        .arg(root.join("tests/fixtures/v299/test-evidence-controls.ps1"))
        .arg("-Parser")
        .arg(root.join("scripts/test-evidence.ps1"))
        .arg("-OutputDir")
        .arg(&temp.path)
        .output()
        .expect("run diagnostic Cargo log controls");
    let stdout = norm_lf(&out.stdout);
    let stderr = norm_lf(&out.stderr);
    assert!(out.status.success(), "{stdout}\n{stderr}");
    assert!(
        stdout.contains("T008_CONTROLS_OK: cases=46"),
        "{stdout}\n{stderr}"
    );
}
