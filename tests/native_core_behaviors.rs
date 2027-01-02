//! Fast native Rust behavioral tests for deterministic `b3` core contracts.
//! Replaces duplicated PowerShell/Bash wrapper loops with direct `b3` invocations
//! backed by cached git fixtures.

mod common;

use common::{git_in, init_git_repo, repo_root, run_b3, TempDirGuard};
use std::fs;
use std::path::Path;

fn commit_file(repo: &Path, rel: &str, content: &str, msg: &str) -> String {
    let p = repo.join(rel);
    if let Some(parent) = p.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(&p, content).unwrap();
    git_in(repo, &["add", rel]);
    git_in(repo, &["commit", "-m", msg]);
    git_in(repo, &["rev-parse", "HEAD"])
}

#[test]
fn core_diff_scope_tshirt_tiers_noise_and_risk_signals() {
    let tmp = TempDirGuard::new("diff-scope");
    let repo = tmp.path.join("repo");
    let base = init_git_repo(&repo);
    let r = repo.to_str().unwrap();

    // 1. NOISE_ONLY when only lockfiles change
    commit_file(
        &repo,
        "package-lock.json",
        "{\n  \"lockfileVersion\": 3\n}\n",
        "lock",
    );
    let (c, out, _) = run_b3(&["guard", "diff-scope", "--repo-root", r, "--base-sha", &base]);
    assert_eq!(c, 0, "{out}");
    assert!(out.contains("size_class=NOISE_ONLY"), "{out}");

    // 2. XS + HIGH risk signal on auth path
    commit_file(
        &repo,
        "src/auth/login.ts",
        "export const login = () => true;\n",
        "auth",
    );
    let (c, out, _) = run_b3(&["guard", "diff-scope", "--repo-root", r, "--base-sha", &base]);
    assert_eq!(c, 0, "{out}");
    assert!(out.contains("size_class=XS"), "{out}");
    assert!(out.contains("risk_level=CRITICAL"), "{out}");
    assert!(out.contains("b3-security-reviewer"), "{out}");

    // 3. M tier by LOC (>300 lines)
    let big_body: String = (0..350)
        .map(|i| format!("export const v{i} = {i};\n"))
        .collect();
    commit_file(&repo, "src/module.ts", &big_body, "big");
    let (c, out, _) = run_b3(&["guard", "diff-scope", "--repo-root", r, "--base-sha", &base]);
    assert_eq!(c, 0, "{out}");
    assert!(
        out.contains("size_class=M") || out.contains("size_class=L"),
        "{out}"
    );
}

#[test]
fn core_review_inventory_xxl_and_unit_cap() {
    let tmp = TempDirGuard::new("rev-inv");
    let repo = tmp.path.join("repo");
    let base = init_git_repo(&repo);
    let r = repo.to_str().unwrap();

    // Generate 25,000+ LOC across 120 files across 4 areas to trigger XXL + <=4 unit cap
    let chunk: String = (0..220)
        .map(|i| format!("pub fn f{i}() -> i32 {{ {i} }}\n"))
        .collect();
    for i in 0..120 {
        let area = match i % 4 {
            0 => "api",
            1 => "core",
            2 => "data",
            _ => "ui",
        };
        let p = repo.join(format!("src/{area}/m{i:03}.rs"));
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, &chunk).unwrap();
    }
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-m", "xxl"]);

    let (c, out, _) = run_b3(&[
        "guard",
        "review-inventory",
        "--repo-root",
        r,
        "--base-sha",
        &base,
        "--max-concurrency",
        "8",
    ]);
    assert_eq!(c, 0, "{out}");
    assert!(out.contains("size_class=XXL"), "{out}");
    assert!(out.contains("split_recommended=true"), "{out}");
    assert!(out.contains("max_concurrency=8"), "{out}");
    let unit_count = out.lines().filter(|l| l.starts_with("unit|")).count();
    assert!(
        unit_count >= 4,
        "expected >=4 units for XXL, got {unit_count}"
    );
}

#[test]
fn core_review_ledger_fail_closed_gates_and_tamper_detection() {
    let tmp = TempDirGuard::new("rev-ledger");
    let repo = tmp.path.join("repo");
    let base = init_git_repo(&repo);
    let head = commit_file(&repo, "src/auth/token.rs", "pub fn verify() {}\n", "auth");
    let r = repo.to_str().unwrap();
    let lp_s = common::canonical_test_artifact(&repo, "evidence/review-ledger.md");
    let lp = lp_s.as_str();
    let ledger = std::path::PathBuf::from(lp);

    // Init ledger -> defaults review_independence=UNKNOWN
    let (c, out, _) = run_b3(&[
        "guard",
        "review-ledger",
        "--action",
        "init",
        "--repo-root",
        r,
        "--ledger-path",
        lp,
        "--base-sha",
        &base,
    ]);
    assert_eq!(c, 0, "{out}");
    let raw = fs::read_to_string(&ledger).unwrap();
    assert!(raw.contains("review_independence=UNKNOWN"), "{raw}");

    // Check fails closed on UNKNOWN / incomplete units
    let (c, out, _) = run_b3(&[
        "guard",
        "review-ledger",
        "--action",
        "check",
        "--repo-root",
        r,
        "--ledger-path",
        lp,
        "--base-sha",
        &base,
    ]);
    assert_eq!(c, 2, "{out}");

    // Self-waiver on CRITICAL specialist is accepted on update but blocked on check (exit 2)
    let (c, out, _) = run_b3(&[
        "guard",
        "review-ledger",
        "--action",
        "update",
        "--repo-root",
        r,
        "--ledger-path",
        lp,
        "--unit-id",
        "U01",
        "--status",
        "REVIEWED",
        "--specialists",
        "WAIVER:self-waived",
        "--review-independence",
        "INDEPENDENT",
        "--passes-used",
        "1",
    ]);
    assert_eq!(c, 0, "{out}");
    let (c, out, _) = run_b3(&[
        "guard",
        "review-ledger",
        "--action",
        "check",
        "--repo-root",
        r,
        "--ledger-path",
        lp,
        "--base-sha",
        &base,
    ]);
    assert_eq!(c, 2, "expected self-waiver block on check, got {c}: {out}");
    let _ = head;
}

#[test]
fn core_check_wave_rw_protected_and_partition() {
    let tmp = TempDirGuard::new("wave");
    let repo = tmp.path.join("repo");
    let base = init_git_repo(&repo);
    let r = repo.to_str().unwrap();

    // Disjoint writes + shared reader
    let (c, out, _) = run_b3(&[
        "guard",
        "check-wave",
        "--repo-root",
        r,
        "--expected-base-sha",
        &base,
        "--wave-specs",
        "T001=src/a.rs;T002=src/b.rs;T003=none",
    ]);
    assert_eq!(c, 0, "{out}");
    assert!(out.contains("WAVE_OK"), "{out}");

    // Read-write conflict triggers WAVE_CONFLICT (exit 2)
    let (c, out, _) = run_b3(&[
        "guard",
        "check-wave",
        "--repo-root",
        r,
        "--wave-specs",
        "T001=src/a.rs;T002=src/b.rs",
        "--wave-reads",
        "T002=src/a.rs",
    ]);
    assert_eq!(c, 2, "{out}");
    assert!(out.contains("WAVE_CONFLICT"), "{out}");

    // ProtectedPaths conflict triggers exit 1 (WAVE_FAIL)
    let (c, out, _) = run_b3(&[
        "guard",
        "check-wave",
        "--repo-root",
        r,
        "--wave-specs",
        "T001=src/a.rs",
        "--protected-paths",
        "src/a.rs",
    ]);
    assert_eq!(c, 1, "{out}");
    assert!(out.contains("WAVE_FAIL"), "{out}");

    // Partition respects MaxConcurrency
    let (c, out, _) = run_b3(&[
        "guard",
        "check-wave",
        "--repo-root",
        r,
        "--wave-specs",
        "T001=a.rs;T002=b.rs;T003=c.rs;T004=d.rs",
        "--partition",
        "--max-concurrency",
        "2",
    ]);
    assert_eq!(c, 0, "{out}");
    assert!(out.contains("WAVE_PARTITIONED"), "{out}");
}

#[test]
fn core_mechanical_check_dirty_digests_and_context_cache() {
    let tmp = TempDirGuard::new("mech-ctx");
    let repo = tmp.path.join("repo");
    let base = init_git_repo(&repo);
    let r = repo.to_str().unwrap();

    // DirtyDigests tamper detection
    fs::write(repo.join("src/app.txt"), "tampered\n").unwrap();
    let (c, out, _) = run_b3(&[
        "guard",
        "mechanical-check",
        "--repo-root",
        r,
        "--base-sha",
        &base,
        "--allowed-paths",
        "docs/guide.md",
        "--dirty-digests",
        "src/app.txt=0000000000000000000000000000000000000000000000000000000000000000",
    ]);
    assert_eq!(c, 2, "{out}");
    assert!(out.contains("dirty_tamper"), "{out}");

    // Context-cache record -> fresh -> tamper fail-closed
    fs::write(repo.join("src/app.txt"), "v1\n").unwrap();
    let run_dir = common::ensure_test_run_dir(&repo, None, "ship");
    let summary = run_dir.join("summary.md");
    fs::create_dir_all(summary.parent().unwrap()).unwrap();
    fs::write(&summary, "# Summary\n").unwrap();
    let cache = run_dir.join("context-cache.txt");
    let cp_s = cache.to_string_lossy().replace('\\', "/");
    let sp_s = summary.to_string_lossy().replace('\\', "/");
    let cp = cp_s.as_str();
    let sp = sp_s.as_str();

    let (c, out, _) = run_b3(&[
        "guard",
        "context-cache",
        "--action",
        "record",
        "--repo-root",
        r,
        "--cache-path",
        cp,
        "--scope-id",
        "T001",
        "--anchor-paths",
        "src/app.txt",
        "--scope-paths",
        "docs/guide.md",
        "--summary-ref",
        sp,
    ]);
    assert_eq!(c, 0, "{out}");
    assert!(out.contains("CONTEXT_RECORDED"), "{out}");

    let (c, out, _) = run_b3(&[
        "guard",
        "context-cache",
        "--action",
        "check",
        "--repo-root",
        r,
        "--cache-path",
        cp,
        "--scope-id",
        "T001",
        "--anchor-paths",
        "src/app.txt",
        "--scope-paths",
        "docs/guide.md",
        "--summary-ref",
        sp,
    ]);
    assert_eq!(c, 0, "{out}");
    assert!(out.contains("CONTEXT_FRESH"), "{out}");

    // Tamper cache file -> fail closed (exit 1)
    let mut raw = fs::read_to_string(&cache).unwrap();
    raw.push_str("tamper=1\n");
    fs::write(&cache, raw).unwrap();
    let (c, _, _) = run_b3(&[
        "guard",
        "context-cache",
        "--action",
        "check",
        "--repo-root",
        r,
        "--cache-path",
        cp,
        "--scope-id",
        "T001",
    ]);
    assert_eq!(c, 1);
}

#[test]
fn core_evidence_check_containment_and_staleness() {
    let tmp = TempDirGuard::new("evidence");
    let repo = tmp.path.join("repo");
    init_git_repo(&repo);
    let r = repo.to_str().unwrap();
    let rdir = common::ensure_test_run_dir(&repo, None, "research-ship");
    let manifest = rdir.join("evidence/sources.manifest");
    fs::create_dir_all(manifest.parent().unwrap()).unwrap();
    let mp_s = manifest.to_string_lossy().replace('\\', "/");
    let mp = mp_s.as_str();

    let (c, out, _) = run_b3(&[
        "guard",
        "evidence-check",
        "--repo-root",
        r,
        "--manifest-path",
        mp,
        "--source-paths",
        "src/app.txt,docs/guide.md",
        "--write-manifest",
    ]);
    assert_eq!(c, 0, "{out}");
    assert!(out.contains("EVIDENCE_WRITTEN"), "{out}");

    let (c, out, _) = run_b3(&[
        "guard",
        "evidence-check",
        "--repo-root",
        r,
        "--manifest-path",
        mp,
    ]);
    assert_eq!(c, 0, "{out}");
    assert!(out.contains("EVIDENCE_FRESH"), "{out}");

    // Modify source -> EVIDENCE_STALE (exit 2)
    fs::write(repo.join("src/app.txt"), "v2\n").unwrap();
    let (c, out, _) = run_b3(&[
        "guard",
        "evidence-check",
        "--repo-root",
        r,
        "--manifest-path",
        mp,
    ]);
    assert_eq!(c, 2, "{out}");
    assert!(out.contains("EVIDENCE_STALE"), "{out}");

    // Path traversal rejected (exit 1)
    let (c, _, _) = run_b3(&[
        "guard",
        "evidence-check",
        "--repo-root",
        r,
        "--manifest-path",
        mp,
        "--source-paths",
        "../outside.txt",
        "--write-manifest",
    ]);
    assert_eq!(c, 1);
}

#[test]
fn core_context_cache_graph_index_and_path_traversal() {
    let tmp = TempDirGuard::new("ctx-r3");
    let repo = tmp.path.join("repo");
    let base = init_git_repo(&repo);
    let r = repo.to_str().unwrap();

    let run_dir = common::ensure_test_run_dir(&repo, None, "ship");
    let summary = run_dir.join("summary.md");
    fs::create_dir_all(summary.parent().unwrap()).unwrap();
    fs::write(&summary, "# Summary v1\n").unwrap();
    let cp_s = run_dir
        .join("context-cache.txt")
        .to_string_lossy()
        .replace('\\', "/");
    let sp_s = summary.to_string_lossy().replace('\\', "/");
    let cp = cp_s.as_str();
    let sp = sp_s.as_str();

    let (c, out, _) = run_b3(&[
        "guard",
        "context-cache",
        "--action",
        "record",
        "--repo-root",
        r,
        "--cache-path",
        cp,
        "--scope-id",
        "T002",
        "--anchor-paths",
        "src/app.txt",
        "--scope-paths",
        "docs/guide.md",
        "--graph-index-sha",
        &base,
        "--summary-ref",
        sp,
    ]);
    assert_eq!(c, 0, "{out}");

    let head2 = commit_file(&repo, "docs/guide.md", "doc v2\n", "c2");

    // Mismatched graph-index-sha -> exit 2 (CONTEXT_STALE: graph_index_mismatch)
    let (c, out, _) = run_b3(&[
        "guard",
        "context-cache",
        "--action",
        "check",
        "--repo-root",
        r,
        "--cache-path",
        cp,
        "--scope-id",
        "T002",
        "--graph-index-sha",
        &head2,
    ]);
    assert_eq!(c, 2, "{out}");
    assert!(out.contains("graph_index_mismatch"), "{out}");

    // CRLF tamper, empty cache tamper, and MERGE_HEAD -> fail closed (exit 1)
    let cache_full = std::path::PathBuf::from(cp);
    let raw = fs::read_to_string(&cache_full).unwrap();
    fs::write(&cache_full, raw.replace('\n', "\r\n")).unwrap();
    let (c, _, _) = run_b3(&[
        "guard",
        "context-cache",
        "--action",
        "check",
        "--repo-root",
        r,
        "--cache-path",
        cp,
        "--scope-id",
        "T002",
    ]);
    assert_eq!(c, 1);
    fs::write(&cache_full, "").unwrap();
    let (c, _, _) = run_b3(&[
        "guard",
        "context-cache",
        "--action",
        "check",
        "--repo-root",
        r,
        "--cache-path",
        cp,
        "--scope-id",
        "T002",
    ]);
    assert_eq!(c, 1);

    // Anchor change -> CONTEXT_STALE (exit 2)
    let cp2_s = run_dir
        .join("context-cache-2.txt")
        .to_string_lossy()
        .replace('\\', "/");
    let cp2 = cp2_s.as_str();
    let (c, _, _) = run_b3(&[
        "guard",
        "context-cache",
        "--action",
        "record",
        "--repo-root",
        r,
        "--cache-path",
        cp2,
        "--scope-id",
        "T002",
        "--anchor-paths",
        "src/app.txt",
        "--summary-ref",
        sp,
    ]);
    assert_eq!(c, 0);
    fs::write(repo.join("src/app.txt"), "v2\n").unwrap();
    let (c, out, _) = run_b3(&[
        "guard",
        "context-cache",
        "--action",
        "check",
        "--repo-root",
        r,
        "--cache-path",
        cp2,
        "--scope-id",
        "T002",
        "--anchor-paths",
        "src/app.txt",
        "--summary-ref",
        sp,
    ]);
    assert_eq!(c, 2, "{out}");
    assert!(out.contains("CONTEXT_STALE"), "{out}");

    // Path traversal rejected (exit 1)
    let (c, _, _) = run_b3(&[
        "guard",
        "context-cache",
        "--action",
        "record",
        "--repo-root",
        r,
        "--cache-path",
        "../escape.txt",
        "--scope-id",
        "T002",
    ]);
    assert_eq!(c, 1);
}

#[test]
fn core_review_ledger_monotonic_passes_and_init_overwrite_guard() {
    let tmp = TempDirGuard::new("ledger-r3");
    let repo = tmp.path.join("repo");
    let base = init_git_repo(&repo);
    commit_file(&repo, "src/lib.rs", "pub fn a() -> i32 { 1 }\n", "c1");
    let r = repo.to_str().unwrap();
    let lp_s = common::canonical_test_artifact(&repo, "evidence/review-ledger.md");
    let lp = lp_s.as_str();

    let (c, out, _) = run_b3(&[
        "guard",
        "review-ledger",
        "--action",
        "init",
        "--repo-root",
        r,
        "--ledger-path",
        lp,
        "--base-sha",
        &base,
    ]);
    assert_eq!(c, 0, "{out}");

    // Update U01 with passes_used=2, then attempt init overwrite without --force and bypass with passes_used=1 -> exit 1
    let (c, out, _) = run_b3(&[
        "guard",
        "review-ledger",
        "--action",
        "update",
        "--repo-root",
        r,
        "--ledger-path",
        lp,
        "--unit-id",
        "U01",
        "--status",
        "REVIEWED",
        "--review-independence",
        "INDEPENDENT",
        "--passes-used",
        "2",
    ]);
    assert_eq!(c, 0, "{out}");

    let (c, out, _) = run_b3(&[
        "guard",
        "review-ledger",
        "--action",
        "init",
        "--repo-root",
        r,
        "--ledger-path",
        lp,
        "--base-sha",
        &base,
    ]);
    assert_eq!(c, 1, "{out}");

    let (c, out, _) = run_b3(&[
        "guard",
        "review-ledger",
        "--action",
        "update",
        "--repo-root",
        r,
        "--ledger-path",
        lp,
        "--unit-id",
        "U01",
        "--status",
        "REVIEWED",
        "--passes-used",
        "1",
    ]);
    assert_eq!(c, 1, "{out}");
    assert!(out.contains("passes_used cannot be reduced"), "{out}");

    // Advancing head_sha resets review_independence=INDEPENDENT -> UNKNOWN on check (exit 2)
    commit_file(&repo, "src/lib.rs", "pub fn a() -> i32 { 2 }\n", "c2");
    let (c, out, _) = run_b3(&[
        "guard",
        "review-ledger",
        "--action",
        "check",
        "--repo-root",
        r,
        "--ledger-path",
        lp,
        "--base-sha",
        &base,
    ]);
    assert_eq!(c, 2, "{out}");
}

#[test]
fn core_mechanical_worker_changes_symbol_check_and_evidence_tamper() {
    let tmp = TempDirGuard::new("mech-sym-ev");
    let repo = tmp.path.join("repo");
    let base = init_git_repo(&repo);
    commit_file(
        &repo,
        "src/mod.rs",
        "pub fn exported_api() -> i32 { 1 }\nfn internal_dead() -> i32 { 2 }\n",
        "add syms",
    );
    commit_file(
        &repo,
        "src/caller.rs",
        "pub fn call() -> i32 { exported_api() }\n",
        "add caller",
    );
    let r = repo.to_str().unwrap();

    // Remove exported_api while caller.rs references it -> symbol-check flags dangling_refs (exit 2)
    let base2 = git_in(&repo, &["rev-parse", "HEAD"]);
    commit_file(
        &repo,
        "src/mod.rs",
        "fn internal_dead() -> i32 { 2 }\n",
        "drop api",
    );
    let (c, out, _) = run_b3(&[
        "guard",
        "symbol-check",
        "--repo-root",
        r,
        "--base-sha",
        &base2,
    ]);
    assert_eq!(c, 2, "{out}");
    assert!(out.contains("exported_removed"), "{out}");
    assert!(out.contains("dangling_refs"), "{out}");

    // WorkerChanges attribution violation -> exit 2
    let (c, out, _) = run_b3(&[
        "guard",
        "mechanical-check",
        "--repo-root",
        r,
        "--base-sha",
        &base,
        "--allowed-paths",
        "src/mod.rs",
        "--wave-specs",
        "T001=docs/guide.md",
        "--worker-changes",
        "T001=src/mod.rs",
    ]);
    assert_eq!(c, 2, "{out}");
    assert!(out.contains("VIOLATION"), "{out}");

    // Evidence manifest tamper -> fail closed (exit 1)
    let rdir = common::ensure_test_run_dir(&repo, None, "research-ship");
    let manifest = rdir.join("evidence/sources.manifest");
    fs::create_dir_all(manifest.parent().unwrap()).unwrap();
    let mp_s = manifest.to_string_lossy().replace('\\', "/");
    let mp = mp_s.as_str();
    let (c, out, _) = run_b3(&[
        "guard",
        "evidence-check",
        "--repo-root",
        r,
        "--manifest-path",
        mp,
        "--source-paths",
        "src/app.txt",
        "--write-manifest",
    ]);
    assert_eq!(c, 0, "{out}");
    fs::write(&manifest, "corrupt-manifest\n").unwrap();
    let (c, _, _) = run_b3(&[
        "guard",
        "evidence-check",
        "--repo-root",
        r,
        "--manifest-path",
        mp,
    ]);
    assert_eq!(c, 1);
}

#[test]
fn core_r006_junction_symlink_guards_and_verify_containment() {
    let tmp = TempDirGuard::new("r006");
    let repo = tmp.path.join("repo");
    let head = init_git_repo(&repo);
    let r = repo.to_str().unwrap();

    let decoy = tmp.path.join("decoy");
    fs::create_dir_all(&decoy).unwrap();
    fs::write(decoy.join("secret.txt"), "keep\n").unwrap();

    // 1. check-worktree rejects junction/symlink worktree (exit 2)
    let linked_wt = tmp.path.join("linked-wt");
    common::create_dir_link(&linked_wt, &repo);
    let (c, _, _) = run_b3(&[
        "guard",
        "check-worktree",
        "--repo-root",
        linked_wt.to_str().unwrap(),
        "--expected-root",
        r,
        "--expected-base-sha",
        &head,
    ]);
    assert_ne!(c, 0);

    // 2. verify-run rejects junction/symlink receipt parent & R016 traversal containment
    let run_dir = common::ensure_test_run_dir(&repo, None, "ship");
    let b3_link = run_dir.join("evidence/junc");
    fs::create_dir_all(b3_link.parent().unwrap()).unwrap();
    common::create_dir_link(&b3_link, &decoy);
    let junc_rec = b3_link
        .join("r.verify")
        .to_string_lossy()
        .replace('\\', "/");
    let junc_cache = b3_link
        .join("cache.txt")
        .to_string_lossy()
        .replace('\\', "/");
    let junc_ev = b3_link
        .join("ev.manifest")
        .to_string_lossy()
        .replace('\\', "/");
    let (c, _, _) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r,
        "--task-id",
        "T001",
        "--verify-cmd",
        "echo ok",
        "--receipt-path",
        &junc_rec,
    ]);
    assert_eq!(c, 1);

    let (c, _, _) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r,
        "--task-id",
        "T001",
        "--verify-cmd",
        "echo ok",
        "--receipt-path",
        "../outside.verify",
    ]);
    assert_eq!(c, 1);

    // 3. context-cache & evidence-check reject junction path
    let (c, _, _) = run_b3(&[
        "guard",
        "context-cache",
        "--action",
        "record",
        "--repo-root",
        r,
        "--cache-path",
        &junc_cache,
        "--scope-id",
        "T001",
    ]);
    assert_eq!(c, 1);

    let (c, _, _) = run_b3(&[
        "guard",
        "evidence-check",
        "--repo-root",
        r,
        "--manifest-path",
        &junc_ev,
        "--source-paths",
        "src/app.txt",
        "--write-manifest",
    ]);
    assert_eq!(c, 1);
    assert!(decoy.join("secret.txt").exists());
}

#[test]
fn core_precommit_adversarial_and_malformed_policy_guards() {
    let tmp = TempDirGuard::new("precommit-adv");
    let repo = tmp.path.join("repo");
    init_git_repo(&repo);
    let r = repo.to_str().unwrap();

    // 1. Secret .env staging rejected when not exact-declared
    fs::write(repo.join(".env"), "SECRET=123\n").unwrap();
    git_in(&repo, &["add", "-f", ".env"]);
    let (c, _, _) = run_b3(&[
        "guard",
        "precommit",
        "--repo-root",
        r,
        "--allowed-paths",
        "src/app.txt",
    ]);
    assert_eq!(c, 1);
    git_in(&repo, &["reset", "-q", "HEAD", ".env"]);
    fs::remove_file(repo.join(".env")).unwrap();

    // 2. Checkpoint .b3/ship/ staging rejected
    fs::create_dir_all(repo.join(".b3/ship")).unwrap();
    fs::write(repo.join(".b3/ship/progress.md"), "cp\n").unwrap();
    git_in(&repo, &["add", "-f", ".b3/ship/progress.md"]);
    let (c, _, _) = run_b3(&[
        "guard",
        "precommit",
        "--repo-root",
        r,
        "--allowed-paths",
        ".b3/ship/progress.md",
    ]);
    assert_eq!(c, 1);
    git_in(&repo, &["reset", "-q", "HEAD", ".b3/ship/progress.md"]);

    // 3. Partial-staged R006: staged src/app.txt + unstaged edit in src/app.txt with receipt -> fail
    let t1_rec = common::canonical_test_artifact(&repo, "evidence/T001.verify");
    fs::write(repo.join("src/app.txt"), "v2\n").unwrap();
    let (c, _, _) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r,
        "--task-id",
        "T001",
        "--verify-cmd",
        "echo ok",
        "--receipt-path",
        &t1_rec,
        "--relevant-paths",
        "src/app.txt",
    ]);
    assert_eq!(c, 0);
    git_in(&repo, &["add", "src/app.txt"]);
    fs::write(repo.join("src/app.txt"), "v3-unstaged\n").unwrap();
    let (c, _, _) = run_b3(&[
        "guard",
        "precommit",
        "--repo-root",
        r,
        "--allowed-paths",
        "src/app.txt",
        "--require-verify-receipt",
        &t1_rec,
    ]);
    assert_eq!(c, 1);
    git_in(&repo, &["reset", "-q", "--hard", "HEAD"]);
}

#[test]
fn core_review_inventory_subdivides_oversized_test_only_directory() {
    let tmp = TempDirGuard::new("rev-inv-tests-only");
    let repo = tmp.path.join("repo");
    let base = init_git_repo(&repo);
    let r = repo.to_str().unwrap();

    let body_2k: String = (0..2000)
        .map(|i| format!("pub fn case_{i}() -> i32 {{ {i} }}\n"))
        .collect();
    for suite in ["alpha_suite.rs", "beta_suite.rs", "gamma_suite.rs"] {
        let p = repo.join(format!("tests/{suite}"));
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, &body_2k).unwrap();
    }
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-m", "add three 2k test suites"]);

    let (scope_exit, scope, scope_err) =
        run_b3(&["guard", "diff-scope", "--repo-root", r, "--base-sha", &base]);
    assert_eq!(scope_exit, 0, "{scope}\n{scope_err}");
    assert!(scope.contains("size_class=XXL"), "{scope}");

    let (c, out, err) = run_b3(&[
        "guard",
        "review-inventory",
        "--repo-root",
        r,
        "--base-sha",
        &base,
    ]);
    assert_eq!(c, 0, "expected partitioned inventory exit 0: {out}\n{err}");
    assert!(out.contains("size_class=XXL"), "{out}");
    let units: Vec<&str> = out.lines().filter(|l| l.starts_with("unit|")).collect();
    assert!(units.len() >= 2, "expected >= 2 subdivided units: {out}");
    for ul in &units {
        let cols: Vec<&str> = ul.split('|').collect();
        let lines_cnt: usize = cols[4].parse().expect("unit lines count");
        assert!(lines_cnt <= 5000, "oversized unit emitted: {ul}");
    }

    let body_5100: String = (0..5100)
        .map(|i| format!("pub fn giant_{i}() -> i32 {{ {i} }}\n"))
        .collect();
    fs::write(repo.join("tests/giant_suite.rs"), &body_5100).unwrap();
    let (scope_exit, scope, scope_err) =
        run_b3(&["guard", "diff-scope", "--repo-root", r, "--base-sha", &base]);
    assert_eq!(scope_exit, 0, "{scope}\n{scope_err}");
    assert!(scope.contains("size_class=XXL"), "{scope}");

    let (gc, gout, gerr) = run_b3(&[
        "guard",
        "review-inventory",
        "--repo-root",
        r,
        "--base-sha",
        &base,
    ]);
    assert_eq!(
        gc, 2,
        "single >5000L test file must fail exit 2: {gout}\n{gerr}"
    );
    assert!(
        gerr.contains("PARTITION_INCOMPLETE:") || gout.contains("PARTITION_INCOMPLETE:"),
        "{gout}\n{gerr}"
    );
}

#[test]
fn core_symbol_check_batch_preserves_leading_space_and_special_filenames() {
    let tmp = TempDirGuard::new("sym-batch-special-names");
    let repo = tmp.path.join("repo");
    init_git_repo(&repo);
    let r = repo.to_str().unwrap();

    commit_file(
        &repo,
        "src/api.rs",
        "pub fn alpha_removed() {}\npub fn beta_removed() {}\n",
        "add api",
    );
    commit_file(
        &repo,
        " caller.rs",
        "fn call_a() { alpha_removed(); }\n",
        "add leading-space caller",
    );
    let base_head = commit_file(
        &repo,
        "src/[id]/special caller.rs",
        "fn call_b() { beta_removed(); }\n",
        "add special caller",
    );

    fs::write(
        repo.join("src/api.rs"),
        "fn helper_used_fn() {}\nfn orphan_only_fn() {}\n",
    )
    .unwrap();
    fs::write(
        repo.join(" caller.rs"),
        "fn call_a() { alpha_removed(); helper_used_fn(); }\n",
    )
    .unwrap();

    let (c1, out1, err1) = run_b3(&[
        "guard",
        "symbol-check",
        "--repo-root",
        r,
        "--base-sha",
        &base_head,
    ]);
    assert_eq!(c1, 2, "working-tree symbol-check failed: {out1}\n{err1}");
    assert!(out1.contains("alpha_removed(1f)"), "{out1}");
    assert!(out1.contains("beta_removed(1f)"), "{out1}");
    assert!(out1.contains("src/api.rs:orphan_only_fn"), "{out1}");
    assert!(!out1.contains("helper_used_fn"), "{out1}");

    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-m", "remove exports and add privs"]);

    let (c2, out2, err2) = run_b3(&[
        "guard",
        "symbol-check",
        "--repo-root",
        r,
        "--base-sha",
        &base_head,
        "--target-ref",
        "HEAD",
    ]);
    assert_eq!(c2, 2, "commit-ref symbol-check failed: {out2}\n{err2}");
    assert!(out2.contains("alpha_removed(1f)"), "{out2}");
    assert!(out2.contains("beta_removed(1f)"), "{out2}");
    assert!(out2.contains("src/api.rs:orphan_only_fn"), "{out2}");
    assert!(!out2.contains("helper_used_fn"), "{out2}");
}

#[test]
fn core_precommit_consolidated_expected_cmd_relevant_paths_and_manifest_invalidation() {
    let tmp = TempDirGuard::new("precommit-consolidated");
    let repo = tmp.path.join("repo");
    init_git_repo(&repo);
    let r = repo.to_str().unwrap();

    commit_file(
        &repo,
        "Cargo.toml",
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n",
        "add cargo manifest",
    );
    commit_file(
        &repo,
        "src/app.rs",
        "pub fn run() -> i32 { 1 }\n",
        "add app",
    );
    commit_file(
        &repo,
        "tests/shared.rs",
        "pub fn shared_assert() {}\n",
        "add shared test",
    );

    fs::write(repo.join("src/app.rs"), "pub fn run() -> i32 { 2 }\n").unwrap();
    git_in(&repo, &["add", "src/app.rs"]);

    let receipt_s = common::canonical_test_artifact(&repo, "evidence/T1.verify");
    let receipt_rel = receipt_s.as_str();
    let (vc, vout, verr) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r,
        "--task-id",
        "T1",
        "--relevant-paths",
        "src/app.rs,tests/shared.rs",
        "--receipt-path",
        receipt_rel,
        "--verify-cmd",
        "echo ok",
    ]);
    assert_eq!(vc, 0, "verify-run failed: {vout}\n{verr}");

    // Flags without --require-verify-receipt fail closed
    let (nf_c, nf_out, _) = run_b3(&[
        "guard",
        "precommit",
        "--repo-root",
        r,
        "--allowed-paths",
        "src/app.rs",
        "--expected-cmd",
        "echo ok",
    ]);
    assert_eq!(nf_c, 1);
    assert!(
        nf_out.contains("require --require-verify-receipt"),
        "{nf_out}"
    );

    // Wrong expected-cmd rejected cleanly
    let (wc, w_out, _) = run_b3(&[
        "guard",
        "precommit",
        "--repo-root",
        r,
        "--allowed-paths",
        "src/app.rs",
        "--require-verify-receipt",
        receipt_rel,
        "--expected-cmd",
        "echo wrong",
    ]);
    assert_eq!(wc, 1);
    assert!(w_out.contains("VERIFY_MISMATCH"), "{w_out}");

    // Uncovered required non-staged path rejected cleanly
    let (rc, r_out, _) = run_b3(&[
        "guard",
        "precommit",
        "--repo-root",
        r,
        "--allowed-paths",
        "src/app.rs",
        "--require-verify-receipt",
        receipt_rel,
        "--relevant-paths",
        "src/app.rs,tests/other.rs",
    ]);
    assert_eq!(rc, 1);
    assert!(r_out.contains("VERIFY_SCOPE_MISMATCH"), "{r_out}");

    // Valid consolidated precommit passes (without separate verify-check)
    let (okc, okout, okerr) = run_b3(&[
        "guard",
        "precommit",
        "--repo-root",
        r,
        "--allowed-paths",
        "src/app.rs",
        "--require-verify-receipt",
        receipt_rel,
        "--expected-cmd",
        "echo ok",
        "--relevant-paths",
        "src/app.rs,tests/shared.rs",
    ]);
    assert_eq!(okc, 0, "consolidated precommit failed: {okout}\n{okerr}");

    // Modifying Cargo.toml invalidates scoped receipt in both verify-check and precommit
    fs::write(
        repo.join("Cargo.toml"),
        "[package]\nname = \"demo\"\nversion = \"0.2.0\"\n",
    )
    .unwrap();
    let (vsc, vs_out, _) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r,
        "--receipt-path",
        receipt_rel,
        "--expected-cmd",
        "echo ok",
    ]);
    assert_eq!(vsc, 2);
    assert!(vs_out.contains("VERIFY_STALE"), "{vs_out}");

    let (psc, ps_out, _) = run_b3(&[
        "guard",
        "precommit",
        "--repo-root",
        r,
        "--allowed-paths",
        "src/app.rs",
        "--require-verify-receipt",
        receipt_rel,
        "--expected-cmd",
        "echo ok",
    ]);
    assert_eq!(psc, 1);
    assert!(ps_out.contains("VERIFY_STALE"), "{ps_out}");

    // Untracked nested manifest creation also invalidates scoped receipt via ls-files pathspecs
    git_in(&repo, &["add", "Cargo.toml"]);
    let (vc2, _, verr2) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r,
        "--task-id",
        "T2",
        "--relevant-paths",
        "src/app.rs,tests/shared.rs",
        "--receipt-path",
        receipt_rel,
        "--verify-cmd",
        "echo ok",
    ]);
    assert_eq!(vc2, 0, "re-verify failed: {verr2}");
    fs::create_dir_all(repo.join("packages/web")).unwrap();
    fs::write(
        repo.join("packages/web/package.json"),
        "{\"name\":\"web\",\"version\":\"1.0.0\"}\n",
    )
    .unwrap();
    let (u_vc, u_out, _) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r,
        "--receipt-path",
        receipt_rel,
        "--expected-cmd",
        "echo ok",
    ]);
    assert_eq!(u_vc, 2);
    assert!(u_out.contains("VERIFY_STALE"), "{u_out}");
}

#[test]
fn core_mechanical_and_symbol_advisory_vs_confirmed_blockers() {
    let tmp = TempDirGuard::new("advisory-vs-blocker");
    let repo = tmp.path.join("repo");
    init_git_repo(&repo);
    let r = repo.to_str().unwrap();

    let base = commit_file(
        &repo,
        "src/mod_x.rs",
        "pub fn exported_removed_sym() -> i32 { 1 }\npub fn kept() -> i32 { 2 }\n",
        "seed",
    );
    commit_file(
        &repo,
        "src/caller.rs",
        "pub fn use_it() -> i32 { exported_removed_sym() }\n",
        "caller",
    );
    let base2 = git_in(&repo, &["rev-parse", "HEAD"]);

    // 1. Advisory-only signals (eslint-disable, @ts-ignore, empty TODO) -> exit 0 MECHANICAL_ADVISORY
    fs::write(
        repo.join("src/adv.ts"),
        "// eslint-disable-next-line\n// @ts-ignore\n// TODO:\nexport const ok = 1;\n",
    )
    .unwrap();
    let (mac, maout, maerr) = run_b3(&[
        "guard",
        "mechanical-check",
        "--repo-root",
        r,
        "--base-sha",
        &base2,
        "--allowed-paths",
        "src/adv.ts",
    ]);
    assert_eq!(mac, 0, "advisory-only should exit 0: {maout}\n{maerr}");
    assert!(maout.contains("MECHANICAL_ADVISORY"), "{maout}");
    assert!(maout.contains("advisory_hits="), "{maout}");
    assert!(maout.contains("eslint-disable"), "{maout}");

    // 2. Confirmed blocker (debugger / .only() alongside advisory -> exit 2 MECHANICAL_FINDINGS
    fs::write(
        repo.join("src/adv.ts"),
        "// @ts-ignore\ndebugger;\nexport const ok = 1;\n",
    )
    .unwrap();
    let (mbc, mbout, _) = run_b3(&[
        "guard",
        "mechanical-check",
        "--repo-root",
        r,
        "--base-sha",
        &base2,
        "--allowed-paths",
        "src/adv.ts",
    ]);
    assert_eq!(mbc, 2, "{mbout}");
    assert!(mbout.contains("MECHANICAL_FINDINGS"), "{mbout}");
    assert!(mbout.contains("debugger"), "{mbout}");
    fs::remove_file(repo.join("src/adv.ts")).unwrap();

    // 3. symbol-check: orphan_internal-only -> exit 0 SYMBOL_ADVISORY; dangling_refs -> exit 2 SYMBOL_FINDINGS
    fs::write(
        repo.join("src/mod_x.rs"),
        "pub fn exported_removed_sym() -> i32 { 1 }\npub fn kept() -> i32 { 2 }\nfn unreferenced_priv() -> i32 { 3 }\n",
    )
    .unwrap();
    let (sac, saout, saerr) = run_b3(&[
        "guard",
        "symbol-check",
        "--repo-root",
        r,
        "--base-sha",
        &base2,
    ]);
    assert_eq!(sac, 0, "orphan_internal-only must exit 0: {saout}\n{saerr}");
    assert!(saout.contains("SYMBOL_ADVISORY"), "{saout}");
    assert!(
        saout.contains("orphan_internal=src/mod_x.rs:unreferenced_priv"),
        "{saout}"
    );

    let _ = base;
    fs::write(
        repo.join("src/mod_x.rs"),
        "pub fn kept() -> i32 { 2 }\nfn unreferenced_priv() -> i32 { 3 }\n",
    )
    .unwrap();
    let (sbc, sbout, _) = run_b3(&[
        "guard",
        "symbol-check",
        "--repo-root",
        r,
        "--base-sha",
        &base2,
    ]);
    assert_eq!(sbc, 2, "dangling_refs must exit 2: {sbout}");
    assert!(sbout.contains("SYMBOL_FINDINGS"), "{sbout}");
    assert!(
        sbout.contains("dangling_refs=exported_removed_sym(1f)"),
        "{sbout}"
    );
}

#[test]
fn core_scoped_verify_and_ledger_pass_log_resist_env_and_counter_tampering() {
    let tmp = TempDirGuard::new("f39-reg");
    let repo = tmp.path.join("repo");
    init_git_repo(&repo);
    let r = repo.to_str().unwrap();

    commit_file(
        &repo,
        "Cargo.toml",
        "[package]\nname=\"demo\"\nversion=\"0.1.0\"\n",
        "manifest",
    );
    commit_file(&repo, "src/app.rs", "pub fn val() -> i32 { 1 }\n", "app");
    let base = git_in(&repo, &["rev-parse", "HEAD"]);

    // F39-01: Scoped verify receipt -> edit -> stage -> verify-check & precommit MUST reject even under GIT_LITERAL_PATHSPECS=1
    let receipt_s = common::canonical_test_artifact(&repo, "evidence/scoped.verify");
    let receipt_rel = receipt_s.as_str();
    let (vrc, _, vrerr) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r,
        "--task-id",
        "T1",
        "--relevant-paths",
        "src/app.rs",
        "--receipt-path",
        receipt_rel,
        "--verify-cmd",
        "echo ok",
    ]);
    assert_eq!(vrc, 0, "verify-run failed: {vrerr}");

    fs::write(repo.join("src/app.rs"), "pub fn val() -> i32 { 999 }\n").unwrap();
    git_in(&repo, &["add", "src/app.rs"]);

    let bin = common::b3_bin();
    let vc_out = std::process::Command::new(bin)
        .args([
            "guard",
            "verify-check",
            "--repo-root",
            r,
            "--receipt-path",
            receipt_rel,
            "--expected-cmd",
            "echo ok",
            "--relevant-paths",
            "src/app.rs",
        ])
        .env("B3_STATE_DIR", common::default_test_state_dir())
        .env("GIT_LITERAL_PATHSPECS", "1")
        .env("GIT_NOGLOB_PATHSPECS", "1")
        .output()
        .expect("run verify-check under GIT_LITERAL_PATHSPECS=1");
    assert_eq!(
        vc_out.status.code(),
        Some(2),
        "verify-check under GIT_LITERAL_PATHSPECS=1 must return 2 (VERIFY_STALE): stdout={} stderr={}",
        String::from_utf8_lossy(&vc_out.stdout),
        String::from_utf8_lossy(&vc_out.stderr)
    );

    let pc_out = std::process::Command::new(bin)
        .args([
            "guard",
            "precommit",
            "--repo-root",
            r,
            "--allowed-paths",
            "src/app.rs",
            "--require-verify-receipt",
            receipt_rel,
            "--expected-cmd",
            "echo ok",
            "--relevant-paths",
            "src/app.rs",
        ])
        .env("B3_STATE_DIR", common::default_test_state_dir())
        .env("GIT_LITERAL_PATHSPECS", "1")
        .env("GIT_NOGLOB_PATHSPECS", "1")
        .output()
        .expect("run precommit under GIT_LITERAL_PATHSPECS=1");
    assert_eq!(
        pc_out.status.code(),
        Some(1),
        "precommit under GIT_LITERAL_PATHSPECS=1 must reject stale scoped receipt: stdout={} stderr={}",
        String::from_utf8_lossy(&pc_out.stdout),
        String::from_utf8_lossy(&pc_out.stderr)
    );

    // F39-03: 4 REVIEWED updates -> passes_used=4 -> tamper header passes_used=1 -> check & update must reject LEDGER_CORRUPT
    let ledger_s = common::canonical_test_artifact(&repo, "evidence/f39-ledger.md");
    let ledger_rel = ledger_s.as_str();
    assert_eq!(
        run_b3(&[
            "guard",
            "review-ledger",
            "--repo-root",
            r,
            "--action",
            "init",
            "--ledger-path",
            ledger_rel,
            "--base-sha",
            &base,
            "--max-passes",
            "5",
            "--review-independence",
            "INDEPENDENT",
        ])
        .0,
        0
    );
    for _ in 0..4 {
        let (uc, _, uerr) = run_b3(&[
            "guard",
            "review-ledger",
            "--repo-root",
            r,
            "--action",
            "update",
            "--ledger-path",
            ledger_rel,
            "--unit-id",
            "U01",
            "--status",
            "REVIEWED",
        ]);
        assert_eq!(uc, 0, "ledger update failed: {uerr}");
    }
    let ledger_full = std::path::PathBuf::from(ledger_rel);
    let raw_ledger = fs::read_to_string(&ledger_full).unwrap();
    assert!(raw_ledger.contains("passes_used=4"), "{raw_ledger}");
    let tampered_ledger = raw_ledger.replacen("passes_used=4", "passes_used=1", 1);
    fs::write(&ledger_full, tampered_ledger).unwrap();

    let (chk_c, chk_out, chk_err) = run_b3(&[
        "guard",
        "review-ledger",
        "--repo-root",
        r,
        "--action",
        "check",
        "--ledger-path",
        ledger_rel,
    ]);
    let chk_all = format!("{chk_out}\n{chk_err}");
    assert_eq!(chk_c, 1, "{chk_all}");
    assert!(chk_all.contains("LEDGER_CORRUPT:"), "{chk_all}");

    let (upd_c, upd_out, upd_err) = run_b3(&[
        "guard",
        "review-ledger",
        "--repo-root",
        r,
        "--action",
        "update",
        "--ledger-path",
        ledger_rel,
        "--unit-id",
        "U01",
        "--status",
        "REVIEWED",
    ]);
    let upd_all = format!("{upd_out}\n{upd_err}");
    assert_eq!(upd_c, 1, "{upd_all}");
    assert!(upd_all.contains("LEDGER_CORRUPT:"), "{upd_all}");
}

#[test]
fn incremental_isolated_worktree_integration_with_worker_bases_succeeds() {
    let tmp = TempDirGuard::new("inc-wt-worker-bases");
    let repo = tmp.path.join("repo");
    init_git_repo(&repo);
    let r = repo.to_str().unwrap();

    commit_file(&repo, "src/a.txt", "a-v0\n", "seed a");
    commit_file(&repo, "src/b.txt", "b-v0\n", "seed b");
    let sha_0 = commit_file(&repo, "src/e.txt", "e-v0\n", "seed e at sha_0");

    let wt_a = tmp.path.join("wt-a");
    let wt_e = tmp.path.join("wt-e");
    let wt_a_s = wt_a.to_str().unwrap();
    let wt_e_s = wt_e.to_str().unwrap();
    git_in(&repo, &["worktree", "add", "-b", "wt-a", wt_a_s, &sha_0]);
    git_in(&repo, &["worktree", "add", "-b", "wt-e", wt_e_s, &sha_0]);

    // Validate both linked isolated worktrees against Parent and each other
    let (ca, out_a, err_a) = run_b3(&[
        "guard",
        "check-worktree",
        "--repo-root",
        wt_a_s,
        "--require-isolated",
        "--expected-root",
        r,
        "--expected-base-sha",
        &sha_0,
        "--peer-roots",
        wt_e_s,
    ]);
    assert_eq!(ca, 0, "{out_a}\n{err_a}");
    assert!(out_a.contains("WORKTREE_OK"), "{out_a}");

    let (ce, out_e, err_e) = run_b3(&[
        "guard",
        "check-worktree",
        "--repo-root",
        wt_e_s,
        "--require-isolated",
        "--expected-root",
        r,
        "--expected-base-sha",
        &sha_0,
        "--peer-roots",
        wt_a_s,
    ]);
    assert_eq!(ce, 0, "{out_e}\n{err_e}");
    assert!(out_e.contains("WORKTREE_OK"), "{out_e}");

    // Worker A edits wt_a/src/a.txt while Worker E concurrently edits wt_e/src/e.txt
    fs::write(wt_a.join("src/a.txt"), "a-v1-worker-A\n").unwrap();
    fs::write(wt_e.join("src/e.txt"), "e-v1-worker-E\n").unwrap();

    // TASK_VERIFIED != DEPENDENCY_OUTPUT_AVAILABLE: before Parent integrates wt_a, Parent is still at sha_0
    let (pre_c, pre_out, pre_err) = run_b3(&[
        "guard",
        "mechanical-check",
        "--repo-root",
        r,
        "--base-sha",
        &sha_0,
        "--allowed-paths",
        "src/a.txt",
        "--wave-specs",
        "A=src/a.txt",
        "--worker-roots",
        &format!("A={wt_a_s}"),
    ]);
    assert_eq!(pre_c, 2, "{pre_out}\n{pre_err}");
    assert!(
        pre_out.contains("ownership_verification=VIOLATION"),
        "{pre_out}"
    );
    assert!(
        pre_out.contains("src/a.txt(A->content_mismatch)"),
        "{pre_out}"
    );

    // Parent integrates A from wt_a into Parent and commits sha_A to unlock dependent B; wt_e stays at sha_0
    fs::write(repo.join("src/a.txt"), "a-v1-worker-A\n").unwrap();
    let (int_a_c, int_a_out, int_a_err) = run_b3(&[
        "guard",
        "mechanical-check",
        "--repo-root",
        r,
        "--base-sha",
        &sha_0,
        "--allowed-paths",
        "src/a.txt",
        "--wave-specs",
        "A=src/a.txt",
        "--worker-roots",
        &format!("A={wt_a_s}"),
    ]);
    assert_eq!(int_a_c, 0, "{int_a_out}\n{int_a_err}");
    assert!(
        int_a_out.contains("ownership_verification=VERIFIED_PER_WORKER"),
        "{int_a_out}"
    );

    git_in(&repo, &["add", "src/a.txt"]);
    git_in(&repo, &["commit", "-m", "integrate A"]);
    let sha_a = git_in(&repo, &["rev-parse", "HEAD"]);
    assert_eq!(git_in(&wt_e, &["rev-parse", "HEAD"]), sha_0);

    // Later, Parent copies E's output into Parent (now at sha_A)
    fs::write(repo.join("src/e.txt"), "e-v1-worker-E\n").unwrap();

    // WITHOUT --worker-bases, --base-sha sha_A is not an ancestor of wt_e (still at sha_0) -> exit 2
    let (no_wb_c, no_wb_out, no_wb_err) = run_b3(&[
        "guard",
        "mechanical-check",
        "--repo-root",
        r,
        "--base-sha",
        &sha_a,
        "--allowed-paths",
        "src/e.txt",
        "--wave-specs",
        "E=src/e.txt",
        "--worker-roots",
        &format!("E={wt_e_s}"),
    ]);
    let no_wb_all = format!("{no_wb_out}\n{no_wb_err}");
    assert_eq!(no_wb_c, 2, "{no_wb_all}");
    assert!(
        no_wb_all.contains("WORKTREE_UNSAFE: base_not_ancestor_of_worker"),
        "{no_wb_all}"
    );

    // WITH --worker-bases E=<sha_0>, disjoint intervening commit sha_0..sha_A succeeds cleanly -> exit 0
    let (wb_c, wb_out, wb_err) = run_b3(&[
        "guard",
        "mechanical-check",
        "--repo-root",
        r,
        "--base-sha",
        &sha_a,
        "--allowed-paths",
        "src/e.txt",
        "--wave-specs",
        "E=src/e.txt",
        "--worker-roots",
        &format!("E={wt_e_s}"),
        "--worker-bases",
        &format!("E={sha_0}"),
    ]);
    assert_eq!(wb_c, 0, "{wb_out}\n{wb_err}");
    assert!(
        wb_out.contains("ownership_verification=VERIFIED_PER_WORKER"),
        "{wb_out}"
    );
    assert!(wb_out.contains("ownership_violations=none"), "{wb_out}");
}

#[test]
fn incremental_isolated_worktree_worker_bases_detects_stale_base_conflict_and_bad_args() {
    let tmp = TempDirGuard::new("inc-wt-stale-conflict");
    let repo = tmp.path.join("repo");
    init_git_repo(&repo);
    let r = repo.to_str().unwrap();

    commit_file(&repo, "src/a.txt", "a-v0\n", "seed a");
    let sha_0 = commit_file(&repo, "src/e.txt", "e-v0\n", "seed e at sha_0");

    let wt_e = tmp.path.join("wt-e");
    let wt_e_s = wt_e.to_str().unwrap();
    git_in(&repo, &["worktree", "add", "-b", "wt-e", wt_e_s, &sha_0]);
    fs::write(wt_e.join("src/e.txt"), "e-v1-worker-E\n").unwrap();

    // Intervening commit sha_0..sha_A on Parent ALSO modifies src/e.txt
    fs::write(repo.join("src/a.txt"), "a-v1-parent\n").unwrap();
    fs::write(repo.join("src/e.txt"), "e-intervening-parent\n").unwrap();
    git_in(&repo, &["add", "src/a.txt", "src/e.txt"]);
    git_in(
        &repo,
        &["commit", "-m", "intervening commit touching e.txt"],
    );
    let sha_a = git_in(&repo, &["rev-parse", "HEAD"]);

    // Even if Parent overwrites src/e.txt with wt_e's content, stale_base_conflict MUST fail closed (exit 2)
    fs::write(repo.join("src/e.txt"), "e-v1-worker-E\n").unwrap();
    let (sc_c, sc_out, sc_err) = run_b3(&[
        "guard",
        "mechanical-check",
        "--repo-root",
        r,
        "--base-sha",
        &sha_a,
        "--allowed-paths",
        "src/e.txt",
        "--wave-specs",
        "E=src/e.txt",
        "--worker-roots",
        &format!("E={wt_e_s}"),
        "--worker-bases",
        &format!("E={sha_0}"),
    ]);
    assert_eq!(sc_c, 2, "{sc_out}\n{sc_err}");
    assert!(
        sc_out.contains("ownership_verification=VIOLATION"),
        "{sc_out}"
    );
    assert!(
        sc_out.contains("src/e.txt(E->stale_base_conflict)"),
        "{sc_out}"
    );

    // --worker-bases without --worker-roots MUST fail closed with exit 1
    let (bad_c, bad_out, bad_err) = run_b3(&[
        "guard",
        "mechanical-check",
        "--repo-root",
        r,
        "--base-sha",
        &sha_a,
        "--allowed-paths",
        "src/e.txt",
        "--wave-specs",
        "E=src/e.txt",
        "--worker-bases",
        &format!("E={sha_0}"),
    ]);
    let bad_all = format!("{bad_out}\n{bad_err}");
    assert_eq!(bad_c, 1, "{bad_all}");
    assert!(
        bad_all.contains("MECHANICAL_FAIL: --worker-bases requires --worker-roots"),
        "{bad_all}"
    );

    // Divergent worker_base (ancestor of wt_e HEAD, but NOT ancestor of Parent sha_A) -> exit 2
    let sha_div = commit_file(&wt_e, "src/e.txt", "e-diverged-branch\n", "divergent wt-e");
    let (na_c, na_out, na_err) = run_b3(&[
        "guard",
        "mechanical-check",
        "--repo-root",
        r,
        "--base-sha",
        &sha_a,
        "--allowed-paths",
        "src/e.txt",
        "--wave-specs",
        "E=src/e.txt",
        "--worker-roots",
        &format!("E={wt_e_s}"),
        "--worker-bases",
        &format!("E={sha_div}"),
    ]);
    let na_all = format!("{na_out}\n{na_err}");
    assert_eq!(na_c, 2, "{na_all}");
    assert!(
        na_all.contains("worker_base_not_ancestor_of_parent"),
        "{na_all}"
    );
}

#[test]
fn mid_wave_resume_preserves_fresh_receipts_and_invalidates_only_stale_approaches() {
    let tmp = TempDirGuard::new("mid-wave-resume");
    let repo = tmp.path.join("repo");
    init_git_repo(&repo);
    let r = repo.to_str().unwrap();

    commit_file(&repo, "src/a.txt", "a-v0\n", "seed a");
    commit_file(&repo, "src/b.txt", "b-v0\n", "seed b");
    commit_file(&repo, "src/c.txt", "c-v0\n", "seed c");
    let sha_0 = commit_file(&repo, "src/e.txt", "e-v0\n", "seed e at sha_0");

    // Task A modifies src/a.txt and records scoped verification receipt a.verify
    fs::write(repo.join("src/a.txt"), "a-v1-verified\n").unwrap();
    let a_receipt_s = common::canonical_test_artifact(&repo, "evidence/a.verify");
    let a_receipt = a_receipt_s.as_str();
    let (vr_c, vr_out, vr_err) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r,
        "--task-id",
        "A",
        "--verify-cmd",
        "echo ok",
        "--receipt-path",
        a_receipt,
        "--relevant-paths",
        "src/a.txt",
    ]);
    assert_eq!(vr_c, 0, "{vr_out}\n{vr_err}");

    // Task E is active mid-wave and modifies src/e.txt (uncommitted)
    fs::write(repo.join("src/e.txt"), "e-v1-in-flight\n").unwrap();

    // 1. Resume check on A's receipt stays VERIFY_VALID despite E's uncommitted edit in src/e.txt
    let (vc_c, vc_out, vc_err) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r,
        "--receipt-path",
        a_receipt,
        "--expected-cmd",
        "echo ok",
        "--relevant-paths",
        "src/a.txt",
    ]);
    assert_eq!(vc_c, 0, "{vc_out}\n{vc_err}");
    assert!(vc_out.contains("VERIFY_VALID"), "{vc_out}");

    // 2. Task C (approach at sha_0, watching src/c.txt) stays FRESH when ignoring A & E's wave edits
    let (fc_c, fc_out, fc_err) = run_b3(&[
        "guard",
        "check-freshness",
        "--repo-root",
        r,
        "--approach-at-sha",
        &sha_0,
        "--task-base-sha",
        &sha_0,
        "--watched-paths",
        "src/c.txt",
        "--owned-files",
        "src/c.txt",
        "--ignore-dirty-paths",
        "src/a.txt,src/e.txt",
    ]);
    assert_eq!(fc_c, 0, "{fc_out}\n{fc_err}");
    assert!(fc_out.contains("FRESH"), "{fc_out}");

    // 3. Task B (approach at sha_0, watching src/a.txt,src/b.txt) is STALE because src/a.txt changed since sha_0
    let (fb_c, fb_out, fb_err) = run_b3(&[
        "guard",
        "check-freshness",
        "--repo-root",
        r,
        "--approach-at-sha",
        &sha_0,
        "--task-base-sha",
        &sha_0,
        "--watched-paths",
        "src/a.txt,src/b.txt",
        "--owned-files",
        "src/b.txt",
        "--ignore-dirty-paths",
        "src/e.txt",
    ]);
    let fb_all = format!("{fb_out}\n{fb_err}");
    assert_eq!(fb_c, 2, "{fb_all}");
    assert!(fb_all.contains("STALE"), "{fb_all}");
    assert!(fb_all.contains("src/a.txt"), "{fb_all}");

    // Even after A commits (sha_0 -> sha_A) while E remains dirty, C stays FRESH and B stays STALE
    git_in(&repo, &["add", "src/a.txt"]);
    git_in(&repo, &["commit", "-m", "commit A"]);

    let (fc2_c, fc2_out, fc2_err) = run_b3(&[
        "guard",
        "check-freshness",
        "--repo-root",
        r,
        "--approach-at-sha",
        &sha_0,
        "--task-base-sha",
        &sha_0,
        "--watched-paths",
        "src/c.txt",
        "--owned-files",
        "src/c.txt",
        "--ignore-dirty-paths",
        "src/e.txt",
    ]);
    assert_eq!(fc2_c, 0, "{fc2_out}\n{fc2_err}");
    assert!(fc2_out.contains("FRESH"), "{fc2_out}");

    let (fb2_c, fb2_out, fb2_err) = run_b3(&[
        "guard",
        "check-freshness",
        "--repo-root",
        r,
        "--approach-at-sha",
        &sha_0,
        "--task-base-sha",
        &sha_0,
        "--watched-paths",
        "src/a.txt,src/b.txt",
        "--owned-files",
        "src/b.txt",
        "--ignore-dirty-paths",
        "src/e.txt",
    ]);
    let fb2_all = format!("{fb2_out}\n{fb2_err}");
    assert_eq!(fb2_c, 2, "{fb2_all}");
    assert!(fb2_all.contains("STALE"), "{fb2_all}");
    assert!(fb2_all.contains("src/a.txt"), "{fb2_all}");
}

#[test]
fn core_lint_analyzer_config_manifest_invalidation_and_doc_isolation() {
    let tmp = TempDirGuard::new("lint-manifest-inval");
    let repo = tmp.path.join("repo");
    init_git_repo(&repo);
    let r = repo.to_str().unwrap();

    commit_file(
        &repo,
        "clippy.toml",
        "cognitive-complexity-threshold = 25\n",
        "add clippy config",
    );
    commit_file(
        &repo,
        "tsconfig.app.json",
        "{\"compilerOptions\":{\"strict\":true}}\n",
        "add tsconfig app",
    );
    commit_file(&repo, "ruff.toml", "line-length = 100\n", "add ruff config");
    commit_file(
        &repo,
        "src/app.rs",
        "pub fn run() -> i32 { 1 }\n",
        "add app rs",
    );
    commit_file(
        &repo,
        "src/web.ts",
        "export const value = 1;\n",
        "add web ts",
    );
    commit_file(&repo, "docs/notes.md", "initial notes\n", "add notes");

    // Stage a scoped source change and record verify-run receipt covering code paths
    fs::write(repo.join("src/app.rs"), "pub fn run() -> i32 { 2 }\n").unwrap();
    git_in(&repo, &["add", "src/app.rs"]);

    let receipt_s = common::canonical_test_artifact(&repo, "evidence/lint-cfg.verify");
    let receipt_rel = receipt_s.as_str();
    let (vr_c, vr_out, vr_err) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r,
        "--task-id",
        "T1",
        "--relevant-paths",
        "src/app.rs,src/web.ts",
        "--receipt-path",
        receipt_rel,
        "--verify-cmd",
        "echo lint-ok",
    ]);
    assert_eq!(vr_c, 0, "initial verify-run failed: {vr_out}\n{vr_err}");

    let (vc0, vc0_out, vc0_err) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r,
        "--receipt-path",
        receipt_rel,
        "--expected-cmd",
        "echo lint-ok",
    ]);
    assert_eq!(vc0, 0, "initial verify-check failed: {vc0_out}\n{vc0_err}");
    assert!(vc0_out.contains("VERIFY_VALID"), "{vc0_out}");

    // Modifying clippy.toml invalidates receipt -> verify-check exits 2 (VERIFY_STALE) & precommit blocks
    fs::write(
        repo.join("clippy.toml"),
        "cognitive-complexity-threshold = 10\n",
    )
    .unwrap();
    let (vc_clippy, clippy_out, clippy_err) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r,
        "--receipt-path",
        receipt_rel,
        "--expected-cmd",
        "echo lint-ok",
    ]);
    let clippy_all = format!("{clippy_out}\n{clippy_err}");
    assert_eq!(vc_clippy, 2, "{clippy_all}");
    assert!(clippy_all.contains("VERIFY_STALE"), "{clippy_all}");

    let (pc_clippy, pc_clippy_out, pc_clippy_err) = run_b3(&[
        "guard",
        "precommit",
        "--repo-root",
        r,
        "--allowed-paths",
        "src/app.rs",
        "--require-verify-receipt",
        receipt_rel,
        "--expected-cmd",
        "echo lint-ok",
    ]);
    let pc_clippy_all = format!("{pc_clippy_out}\n{pc_clippy_err}");
    assert_ne!(pc_clippy, 0, "{pc_clippy_all}");
    assert!(pc_clippy_all.contains("VERIFY_STALE"), "{pc_clippy_all}");

    // Re-verifying after auto-fixing src/web.ts and staging clippy.toml restores VERIFY_VALID and precommit passes
    fs::write(repo.join("src/web.ts"), "export const value: number = 2;\n").unwrap();
    git_in(&repo, &["add", "clippy.toml", "src/web.ts"]);
    let (vr2_c, vr2_out, vr2_err) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r,
        "--task-id",
        "T2",
        "--relevant-paths",
        "src/app.rs,src/web.ts,clippy.toml",
        "--receipt-path",
        receipt_rel,
        "--verify-cmd",
        "echo lint-ok",
    ]);
    assert_eq!(vr2_c, 0, "re-verify failed: {vr2_out}\n{vr2_err}");

    let (vc_restored, vc_res_out, vc_res_err) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r,
        "--receipt-path",
        receipt_rel,
        "--expected-cmd",
        "echo lint-ok",
    ]);
    assert_eq!(vc_restored, 0, "{vc_res_out}\n{vc_res_err}");
    assert!(vc_res_out.contains("VERIFY_VALID"), "{vc_res_out}");

    let (pc_ok, pc_ok_out, pc_ok_err) = run_b3(&[
        "guard",
        "precommit",
        "--repo-root",
        r,
        "--allowed-paths",
        "src/app.rs,src/web.ts,clippy.toml",
        "--require-verify-receipt",
        receipt_rel,
        "--expected-cmd",
        "echo lint-ok",
    ]);
    assert_eq!(pc_ok, 0, "{pc_ok_out}\n{pc_ok_err}");
    assert!(pc_ok_out.contains("PRECOMMIT_OK"), "{pc_ok_out}");

    // Creating a nested glob lint config (packages/web/eslint.config.mjs) invalidates receipt too
    fs::create_dir_all(repo.join("packages/web")).unwrap();
    fs::write(
        repo.join("packages/web/eslint.config.mjs"),
        "export default [{ rules: { 'no-console': 'error' } }];\n",
    )
    .unwrap();
    let (vc_eslint, es_out, es_err) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r,
        "--receipt-path",
        receipt_rel,
        "--expected-cmd",
        "echo lint-ok",
    ]);
    let es_all = format!("{es_out}\n{es_err}");
    assert_eq!(vc_eslint, 2, "{es_all}");
    assert!(es_all.contains("VERIFY_STALE"), "{es_all}");

    let (pc_eslint, pc_es_out, pc_es_err) = run_b3(&[
        "guard",
        "precommit",
        "--repo-root",
        r,
        "--allowed-paths",
        "src/app.rs,src/web.ts,clippy.toml",
        "--require-verify-receipt",
        receipt_rel,
        "--expected-cmd",
        "echo lint-ok",
    ]);
    let pc_es_all = format!("{pc_es_out}\n{pc_es_err}");
    assert_ne!(pc_eslint, 0, "{pc_es_all}");
    assert!(pc_es_all.contains("VERIFY_STALE"), "{pc_es_all}");

    // Also test tsconfig.*.json and ruff.toml invalidation, then clean re-verify
    git_in(&repo, &["add", "packages/web/eslint.config.mjs"]);
    let (vr3_c, _, vr3_err) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r,
        "--task-id",
        "T3",
        "--relevant-paths",
        "src/app.rs,src/web.ts,clippy.toml,packages/web/eslint.config.mjs",
        "--receipt-path",
        receipt_rel,
        "--verify-cmd",
        "echo lint-ok",
    ]);
    assert_eq!(vr3_c, 0, "{vr3_err}");

    fs::write(
        repo.join("tsconfig.app.json"),
        "{\"compilerOptions\":{\"strict\":true,\"noUnusedLocals\":true}}\n",
    )
    .unwrap();
    let (vc_ts, ts_out, ts_err) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r,
        "--receipt-path",
        receipt_rel,
        "--expected-cmd",
        "echo lint-ok",
    ]);
    let ts_all = format!("{ts_out}\n{ts_err}");
    assert_eq!(vc_ts, 2, "{ts_all}");
    assert!(ts_all.contains("VERIFY_STALE"), "{ts_all}");

    git_in(&repo, &["add", "tsconfig.app.json"]);
    fs::write(repo.join("ruff.toml"), "line-length = 120\n").unwrap();
    let (vc_ruff, ruff_out, ruff_err) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r,
        "--receipt-path",
        receipt_rel,
        "--expected-cmd",
        "echo lint-ok",
    ]);
    let ruff_all = format!("{ruff_out}\n{ruff_err}");
    assert_eq!(vc_ruff, 2, "{ruff_all}");
    assert!(ruff_all.contains("VERIFY_STALE"), "{ruff_all}");

    // Re-verify all modified code/config files, then edit unrelated doc files -> NO false invalidation
    git_in(&repo, &["add", "ruff.toml"]);
    let (vr4_c, vr4_out, vr4_err) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r,
        "--task-id",
        "T4",
        "--relevant-paths",
        "src/app.rs,src/web.ts,clippy.toml,packages/web/eslint.config.mjs,tsconfig.app.json,ruff.toml",
        "--receipt-path",
        receipt_rel,
        "--verify-cmd",
        "echo lint-ok",
    ]);
    assert_eq!(vr4_c, 0, "{vr4_out}\n{vr4_err}");

    fs::write(repo.join("docs/notes.md"), "updated documentation only\n").unwrap();
    fs::write(
        repo.join("docs/clippy.toml.md"),
        "# not a clippy manifest\n",
    )
    .unwrap();

    let (vc_doc, doc_out, doc_err) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r,
        "--receipt-path",
        receipt_rel,
        "--expected-cmd",
        "echo lint-ok",
    ]);
    assert_eq!(
        vc_doc, 0,
        "unrelated doc edit must not invalidate scoped receipt: {doc_out}\n{doc_err}"
    );
    assert!(doc_out.contains("VERIFY_VALID"), "{doc_out}");

    let (pc_doc, pc_doc_out, pc_doc_err) = run_b3(&[
        "guard",
        "precommit",
        "--repo-root",
        r,
        "--allowed-paths",
        "src/app.rs,src/web.ts,clippy.toml,packages/web/eslint.config.mjs,tsconfig.app.json,ruff.toml",
        "--require-verify-receipt",
        receipt_rel,
        "--expected-cmd",
        "echo lint-ok",
    ]);
    assert_eq!(
        pc_doc, 0,
        "unrelated doc edit must not block precommit for verified code/config: {pc_doc_out}\n{pc_doc_err}"
    );
    assert!(pc_doc_out.contains("PRECOMMIT_OK"), "{pc_doc_out}");
}

#[test]
fn core_real_rustc_lint_receipt_reuse_closure_and_no_lint_fallback() {
    // 1. Real project-native compiler/linter execution via rustc + receipt reuse + fail attribution
    let tmp = TempDirGuard::new("real-rustc-lint");
    let repo = tmp.path.join("crate_repo");
    init_git_repo(&repo);
    let r = repo.to_str().unwrap();

    commit_file(&repo, ".gitignore", ".b3/\ntarget_out/\n", "ignore");
    commit_file(
        &repo,
        "clippy.toml",
        "too-many-arguments-threshold = 7\n",
        "clippy",
    );
    commit_file(
        &repo,
        "src/lib.rs",
        "pub fn add(a: i32, b: i32) -> i32 {\n    a + b\n}\n",
        "clean lib",
    );

    // Edit src/lib.rs cleanly and run real rustc with lint denials
    fs::write(
        repo.join("src/lib.rs"),
        "pub fn add(a: i32, b: i32) -> i32 {\n    a.saturating_add(b)\n}\n",
    )
    .unwrap();
    fs::create_dir_all(repo.join("target_out")).unwrap();

    let rustc_cmd =
        "rustc --crate-type lib -D unused_imports -D dead_code --out-dir target_out src/lib.rs";
    let receipt_s = common::canonical_test_artifact(&repo, "evidence/rustc-lint.verify");
    let receipt_rel = receipt_s.as_str();
    let (vr_c, vr_out, vr_err) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r,
        "--task-id",
        "T1",
        "--relevant-paths",
        "src/lib.rs",
        "--receipt-path",
        receipt_rel,
        "--verify-cmd",
        rustc_cmd,
    ]);
    assert_eq!(
        vr_c, 0,
        "real rustc lint should pass cleanly: {vr_out}\n{vr_err}"
    );
    assert!(vr_out.contains("VERIFY_PASS"), "{vr_out}");

    // Receipt reuse on unchanged tree
    let (vc_c, vc_out, vc_err) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r,
        "--receipt-path",
        receipt_rel,
        "--expected-cmd",
        rustc_cmd,
        "--relevant-paths",
        "src/lib.rs",
    ]);
    assert_eq!(vc_c, 0, "{vc_out}\n{vc_err}");
    assert!(vc_out.contains("VERIFY_VALID"), "{vc_out}");

    // Lint/ignore/workspace supplementary manifest edits trigger VERIFY_STALE
    for (rel, body) in [
        (".eslintignore", "dist/\n"),
        ("pnpm-workspace.yaml", "packages:\n  - 'apps/*'\n"),
        ("Makefile", "lint:\n\techo check\n"),
    ] {
        fs::write(repo.join(rel), body).unwrap();
        let (st_c, st_out, st_err) = run_b3(&[
            "guard",
            "verify-check",
            "--repo-root",
            r,
            "--receipt-path",
            receipt_rel,
            "--expected-cmd",
            rustc_cmd,
        ]);
        let st_all = format!("{st_out}\n{st_err}");
        assert_eq!(st_c, 2, "{rel} should trigger VERIFY_STALE: {st_all}");
        assert!(st_all.contains("VERIFY_STALE"), "{rel}: {st_all}");
        git_in(&repo, &["add", rel]);
        // Refresh clean receipt before next check
        let (rx_c, rx_out, rx_err) = run_b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            r,
            "--task-id",
            "T_REF",
            "--relevant-paths",
            &format!("src/lib.rs,{rel}"),
            "--receipt-path",
            receipt_rel,
            "--verify-cmd",
            rustc_cmd,
        ]);
        assert_eq!(rx_c, 0, "{rx_out}\n{rx_err}");
    }

    // F03 closure: custom imported script omitted from manifest patterns is invalidated under ALL scope
    fs::create_dir_all(repo.join("tools")).unwrap();
    fs::write(
        repo.join("tools/custom-lint-rules.cjs"),
        "module.exports = { strict: true };\n",
    )
    .unwrap();
    let (all_c, all_out, all_err) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r,
        "--task-id",
        "T_ALL",
        "--receipt-path",
        receipt_rel,
        "--verify-cmd",
        rustc_cmd,
    ]);
    assert_eq!(all_c, 0, "{all_out}\n{all_err}");
    fs::write(
        repo.join("tools/custom-lint-rules.cjs"),
        "module.exports = { strict: false };\n",
    )
    .unwrap();
    let (cust_c, cust_out, cust_err) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r,
        "--receipt-path",
        receipt_rel,
        "--expected-cmd",
        rustc_cmd,
    ]);
    let cust_all = format!("{cust_out}\n{cust_err}");
    assert_eq!(
        cust_c, 2,
        "custom lint rule edit under ALL must invalidate receipt: {cust_all}"
    );
    assert!(cust_all.contains("VERIFY_STALE"), "{cust_all}");

    // Inject real unused import & dead private helper -> rustc exits non-zero -> VERIFY_FAIL & verify-check rejects
    fs::write(
        repo.join("src/lib.rs"),
        "use std::fmt;\nfn dead_helper() -> i32 { 1 }\npub fn add(a: i32, b: i32) -> i32 {\n    a.saturating_add(b)\n}\n",
    )
    .unwrap();
    let (vf_c, vf_out, vf_err) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r,
        "--task-id",
        "T_FAIL",
        "--receipt-path",
        receipt_rel,
        "--verify-cmd",
        rustc_cmd,
    ]);
    let vf_all = format!("{vf_out}\n{vf_err}");
    assert_ne!(
        vf_c, 0,
        "unused import + dead_code should fail real rustc: {vf_all}"
    );
    assert!(vf_all.contains("VERIFY_FAIL"), "{vf_all}");

    let (fc_c, fc_out, fc_err) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r,
        "--receipt-path",
        receipt_rel,
        "--expected-cmd",
        rustc_cmd,
    ]);
    assert_ne!(
        fc_c, 0,
        "failed lint receipt must never pass verify-check: {fc_out}\n{fc_err}"
    );

    // 2. No-lint JS fallback: zero config churn, mechanical-check + symbol-check catch removed exported symbol
    let no_lint = tmp.path.join("no_lint_js");
    init_git_repo(&no_lint);
    let nl = no_lint.to_str().unwrap();
    commit_file(
        &no_lint,
        "src/api.js",
        "export function computeTax(x) { return x * 0.1; }\n",
        "api",
    );
    let nl_base = commit_file(
        &no_lint,
        "src/app.js",
        "import { computeTax } from './api.js';\nexport const total = computeTax(100);\n",
        "app",
    );

    // Clean update without adding any lint config
    fs::write(
        no_lint.join("src/api.js"),
        "export function computeTax(x) { return x * 0.2; }\n",
    )
    .unwrap();
    let (mc_ok, mc_out, mc_err) = run_b3(&[
        "guard",
        "mechanical-check",
        "--repo-root",
        nl,
        "--base-sha",
        &nl_base,
        "--allowed-paths",
        "src/api.js",
    ]);
    assert_eq!(mc_ok, 0, "{mc_out}\n{mc_err}");
    let (sc_ok, sc_out, sc_err) = run_b3(&[
        "guard",
        "symbol-check",
        "--repo-root",
        nl,
        "--base-sha",
        &nl_base,
    ]);
    assert_eq!(sc_ok, 0, "{sc_out}\n{sc_err}");

    // Removing referenced export in no-lint repo fails symbol-check fallback cleanly
    fs::write(
        no_lint.join("src/api.js"),
        "export function otherFn() { return 1; }\n",
    )
    .unwrap();
    let (sc_fail, sc_fout, sc_ferr) = run_b3(&[
        "guard",
        "symbol-check",
        "--repo-root",
        nl,
        "--base-sha",
        &nl_base,
    ]);
    let sc_fall = format!("{sc_fout}\n{sc_ferr}");
    assert_eq!(
        sc_fail, 2,
        "no-lint fallback should catch dangling_refs: {sc_fall}"
    );
    assert!(sc_fall.contains("dangling_refs=computeTax"), "{sc_fall}");
}

#[test]
fn version_and_fingerprint_contracts() {
    let (v_code, v_out, _) = run_b3(&["--version"]);
    assert_eq!(v_code, 0);
    assert_eq!(v_out, concat!("b3 ", env!("CARGO_PKG_VERSION")));

    let (f_code, f_out, _) = run_b3(&[
        "guard",
        "fingerprint",
        "--depends-on",
        "T002,T001",
        "--scope",
        "src\\a.ts, src/b.ts",
        "--criteria",
        "AC1: ok",
        "--criteria",
        "AC2: done",
    ]);
    assert_eq!(f_code, 0);
    assert_eq!(f_out.len(), 64);
    assert!(f_out
        .bytes()
        .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')));
    let (f_norm_code, f_norm_out, _) = run_b3(&[
        "guard",
        "fingerprint",
        "--depends-on",
        "T001, T002",
        "--scope",
        "./src/b.ts, src/a.ts",
        "--criteria",
        "AC1: ok",
        "--criteria",
        "AC2: done",
    ]);
    assert_eq!(f_norm_code, 0);
    assert_eq!(f_out, f_norm_out);

    let (e_code, e_out, _) = run_b3(&["guard", "fingerprint", "--depends-on", "[]"]);
    assert_eq!(e_code, 1);
    assert!(e_out.contains("FINGERPRINT_FAIL:"), "out={e_out}");
}

#[test]
fn r008_mechanical_self_match_and_symbol_check_test_fn_regressions() {
    let tmp = TempDirGuard::new("r008-regressions");
    let repo = tmp.path.join("repo");
    let base_sha = init_git_repo(&repo);
    let r = repo.to_str().unwrap();

    // R008 regressions: mechanical-check does not false-trigger on src/guard/mechanical.rs,
    // and symbol-check skips #[test] functions while catching dead non-test functions.
    fs::copy(
        repo_root().join("src/guard/mechanical.rs"),
        repo.join("src/mechanical_self.rs"),
    )
    .unwrap();
    let (mc_self, mc_self_out, _) = run_b3(&[
        "guard",
        "mechanical-check",
        "--repo-root",
        r,
        "--base-sha",
        &base_sha,
        "--allowed-paths",
        ".",
    ]);
    assert_eq!(
        mc_self, 0,
        "mechanical.rs must not self-match its own leftover scanner: {mc_self_out}"
    );
    assert!(
        !mc_self_out.contains("src/mechanical_self.rs:"),
        "mechanical.rs must not self-match its own leftover scanner: {mc_self_out}"
    );
    fs::remove_file(repo.join("src/mechanical_self.rs")).unwrap();

    let rs_code = r#"
#[test]
fn unit_test_should_not_be_orphan() {
    assert_eq!(1 + 1, 2);
}

fn dead_non_test_helper() -> i32 {
    42
}
"#;
    fs::write(repo.join("src/mod_check.rs"), rs_code).unwrap();
    let (sym_c, sym_out, _) = run_b3(&[
        "guard",
        "symbol-check",
        "--repo-root",
        r,
        "--base-sha",
        &base_sha,
    ]);
    assert_eq!(
        sym_c, 0,
        "orphan_internal-only should emit SYMBOL_ADVISORY exit 0: {sym_out}"
    );
    assert!(
        sym_out.contains("SYMBOL_ADVISORY") && sym_out.contains("dead_non_test_helper"),
        "missing real dead helper advisory: {sym_out}"
    );
    assert!(
        !sym_out.contains("unit_test_should_not_be_orphan"),
        "#[test] fn must not be reported as orphan_internal: {sym_out}"
    );
}

#[test]
fn f06_lifecycle_selective_replanning_and_decomposition_scenarios() {
    let tmp = TempDirGuard::new("f06-lifecycle");
    let repo = tmp.path.join("repo");
    let base = init_git_repo(&repo);
    let r = repo.to_str().unwrap();

    // 1. XS HIGH-risk authorization change: tiny localized change still triggers HIGH/CRITICAL risk + security review.
    let xs_auth_sha = commit_file(
        &repo,
        "src/auth/guard.rs",
        "pub fn authorize(role: &str) -> bool { role == \"admin\" }\n",
        "xs authz change",
    );
    let (dc, dout, _) = run_b3(&["guard", "diff-scope", "--repo-root", r, "--base-sha", &base]);
    assert_eq!(dc, 0, "{dout}");
    assert!(
        dout.contains("size_class=XS")
            && (dout.contains("risk_level=HIGH") || dout.contains("risk_level=CRITICAL"))
            && dout.contains("b3-security-reviewer"),
        "XS authz must retain HIGH/CRITICAL risk & security reviewer: {dout}"
    );

    // Establish baseline files for 3 independent modules + shared contract for Scenarios 2-8.
    commit_file(
        &repo,
        "src/contracts/types.rs",
        "pub struct Req { pub v: u8 }\n",
        "contract",
    );
    commit_file(&repo, "src/mod_a/a.rs", "pub fn a() -> u8 { 1 }\n", "mod_a");
    commit_file(&repo, "src/mod_b/b.rs", "pub fn b() -> u8 { 2 }\n", "mod_b");
    let graph_base = commit_file(&repo, "src/mod_c/c.rs", "pub fn c() -> u8 { 3 }\n", "mod_c");

    // Record baseline verify receipts for A and B on separate files (for selective invalidation vs reuse metrics).
    let t00a_v = common::canonical_test_artifact(&repo, "evidence/T00A.verify");
    let t00b_v = common::canonical_test_artifact(&repo, "evidence/T00B.verify");
    let full_v = common::canonical_test_artifact(&repo, "evidence/full.verify");
    let full_reused_v = common::canonical_test_artifact(&repo, "evidence/full-reused.verify");
    let full_reuse_from = format!("{full_v},self");
    let lp_s = common::canonical_test_artifact(&repo, "evidence/f06-ledger.md");
    let lp = lp_s.as_str();
    let (vc_a, va_out, _) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r,
        "--verify-cmd",
        "echo ok-a",
        "--receipt-path",
        &t00a_v,
        "--relevant-paths",
        "src/mod_a/a.rs",
    ]);
    assert_eq!(vc_a, 0, "{va_out}");
    let (vc_b, vb_out, _) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r,
        "--verify-cmd",
        "echo ok-b",
        "--receipt-path",
        &t00b_v,
        "--relevant-paths",
        "src/mod_b/b.rs",
    ]);
    assert_eq!(vc_b, 0, "{vb_out}");

    let (fc_a, fp_a_v1, _) = run_b3(&[
        "guard",
        "fingerprint",
        "--scope",
        "src/mod_a/a.rs",
        "--criteria",
        "AC1: mod_a returns 1",
    ]);
    let (fc_b, fp_b_v1, _) = run_b3(&[
        "guard",
        "fingerprint",
        "--scope",
        "src/mod_b/b.rs",
        "--criteria",
        "AC1: mod_b returns 2",
    ]);
    assert_eq!(fc_a, 0);
    assert_eq!(fc_b, 0);

    // 2 & 4. Localized requirement change + unrelated plan-version update:
    // Only T00B requirement/file changes (1/2 invalidated); T00A keeps identical fingerprint, FRESH state, and VERIFY_VALID (0 redundant runs).
    let (_, fp_a_v2, _) = run_b3(&[
        "guard",
        "fingerprint",
        "--scope",
        "src/mod_a/a.rs",
        "--criteria",
        "AC1: mod_a returns 1",
    ]);
    let (_, fp_b_v2, _) = run_b3(&[
        "guard",
        "fingerprint",
        "--scope",
        "src/mod_b/b.rs",
        "--criteria",
        "AC1: mod_b validates header != empty",
    ]);
    assert_eq!(
        fp_a_v1, fp_a_v2,
        "unrelated plan update must preserve T00A fingerprint"
    );
    assert_ne!(
        fp_b_v1, fp_b_v2,
        "localized requirement change must alter T00B fingerprint"
    );

    let (fr_a, fr_a_out, _) = run_b3(&[
        "guard",
        "check-freshness",
        "--repo-root",
        r,
        "--approach-at-sha",
        &graph_base,
        "--task-base-sha",
        &graph_base,
        "--watched-paths",
        "src/mod_a/a.rs",
    ]);
    assert_eq!(fr_a, 0, "{fr_a_out}");
    assert!(fr_a_out.contains("FRESH"), "{fr_a_out}");

    let (chk_a, chk_a_out, _) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r,
        "--receipt-path",
        &t00a_v,
        "--expected-cmd",
        "echo ok-a",
        "--relevant-paths",
        "src/mod_a/a.rs",
    ]);
    assert_eq!(chk_a, 0, "{chk_a_out}");

    // 3. Shared contract change affecting transitive dependents: editing shared contract marks producer + consumer STALE while unrelated module A stays FRESH.
    let shared_edit_sha = commit_file(
        &repo,
        "src/contracts/types.rs",
        "pub struct Req { pub v: u8, pub tenant: String }\n",
        "bump shared contract",
    );
    let (fr_dep, fr_dep_out, _) = run_b3(&[
        "guard",
        "check-freshness",
        "--repo-root",
        r,
        "--approach-at-sha",
        &graph_base,
        "--task-base-sha",
        &shared_edit_sha,
        "--watched-paths",
        "src/mod_b/b.rs,src/contracts/types.rs",
    ]);
    assert_eq!(
        fr_dep, 2,
        "transitive contract consumer must become STALE: {fr_dep_out}"
    );
    assert!(fr_dep_out.contains("STALE"), "{fr_dep_out}");

    let (fr_unrel, fr_unrel_out, _) = run_b3(&[
        "guard",
        "check-freshness",
        "--repo-root",
        r,
        "--approach-at-sha",
        &graph_base,
        "--task-base-sha",
        &shared_edit_sha,
        "--watched-paths",
        "src/mod_a/a.rs",
    ]);
    assert_eq!(
        fr_unrel, 0,
        "unrelated task stays FRESH across shared contract edit: {fr_unrel_out}"
    );

    // 5. Active worker executing an outdated task contract: stale_base_conflict fails closed (exit 2) when worker base lags shared contract change.
    let wt_stale = tmp.path.join("wt-stale");
    let wt_stale_s = wt_stale.to_str().unwrap();
    git_in(
        &repo,
        &["worktree", "add", "--detach", wt_stale_s, &graph_base],
    );
    fs::write(
        wt_stale.join("src/contracts/types.rs"),
        "pub struct Req { pub v: u16 }\n",
    )
    .unwrap();
    let (mc_stale, mc_stale_out, _) = run_b3(&[
        "guard",
        "mechanical-check",
        "--repo-root",
        r,
        "--base-sha",
        &shared_edit_sha,
        "--allowed-paths",
        "src/contracts/types.rs",
        "--wave-specs",
        "T00W=src/contracts/types.rs",
        &format!("--worker-roots=T00W={wt_stale_s}"),
        &format!("--worker-bases=T00W={graph_base}"),
    ]);
    assert_eq!(
        mc_stale, 2,
        "stale worker on modified contract must fail closed: {mc_stale_out}"
    );
    assert!(
        mc_stale_out.contains("stale_base_conflict"),
        "{mc_stale_out}"
    );
    git_in(&repo, &["worktree", "remove", "--force", wt_stale_s]);

    // 6. Partial worker failure + preserved verified dirty sibling, & 8. Shared prereq unlocking 3 parallel workers:
    // Contract prereq T001 produced output_ready (`--verified-dirty-paths`), unlocking T002, T003, T004 in wave 1 (`agents=3` -> critical path 2 steps vs 4 sequential).
    fs::write(
        repo.join("src/contracts/types.rs"),
        "pub struct Req { pub v: u8, pub tenant: String, pub ok: bool }\n",
    )
    .unwrap();
    let (w_code, w_out, _) = run_b3(&[
        "guard",
        "check-wave",
        "--repo-root",
        r,
        "--partition",
        "--max-concurrency",
        "4",
        "--wave-specs",
        "T002=src/mod_a/a.rs;T003=src/mod_b/b.rs;T004=src/mod_c/c.rs",
        "--wave-reads",
        "T002=src/contracts/types.rs;T003=src/contracts/types.rs;T004=src/contracts/types.rs",
        "--verified-dirty-paths",
        "src/contracts/types.rs",
        "--check-dirty-scope",
    ]);
    assert_eq!(w_code, 0, "shared prereq unlock wave failed: {w_out}");
    assert!(
        w_out.contains("wave|1|PARALLEL|agents=3|"),
        "expected 3 unlocked workers in wave 1: {w_out}"
    );

    // Isolate failed T003 cleanly while preserving verified dirty output from T002 (`src/mod_a/a.rs`).
    fs::write(repo.join("src/mod_a/a.rs"), "pub fn a() -> u8 { 11 }\n").unwrap();
    let (pw_code, pw_out, _) = run_b3(&[
        "guard",
        "check-wave",
        "--repo-root",
        r,
        "--partition",
        "--wave-specs",
        "T004=src/mod_c/c.rs",
        "--verified-dirty-paths",
        "src/contracts/types.rs,src/mod_a/a.rs",
        "--check-dirty-scope",
    ]);
    assert_eq!(pw_code, 0, "partial-failure continuation failed: {pw_out}");
    assert!(
        pw_out.contains("admitted_tasks=T004")
            || pw_out.contains("wave|1|PARALLEL|agents=1|tasks=T004"),
        "{pw_out}"
    );

    // 7. Interrupted & resumed execution: modified file makes T00A verify receipt VERIFY_STALE (exit 2) while untouched T00B remains VERIFY_VALID (exit 0).
    let (chk_a2, chk_a2_out, _) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r,
        "--receipt-path",
        &t00a_v,
        "--expected-cmd",
        "echo ok-a",
        "--relevant-paths",
        "src/mod_a/a.rs",
    ]);
    assert_eq!(
        chk_a2, 2,
        "edited interrupted task must fail verify-check as VERIFY_STALE: {chk_a2_out}"
    );
    assert!(chk_a2_out.contains("VERIFY_STALE"), "{chk_a2_out}");

    let (chk_b_ok, chk_b_out, _) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r,
        "--receipt-path",
        &t00b_v,
        "--expected-cmd",
        "echo ok-b",
        "--relevant-paths",
        "src/mod_b/b.rs",
    ]);
    assert_eq!(
        chk_b_ok, 0,
        "untouched completed receipt remains VERIFY_VALID: {chk_b_out}"
    );

    // 9. Complex dependency graph & independent verification: verify-run --reuse-from reuses clean full receipt without re-running + independent review ledger PASS.
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-m", "integrate wave"]);
    let (vr_full, vr_full_out, _) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r,
        "--verify-cmd",
        "echo full-ok",
        "--receipt-path",
        &full_v,
        "--scope",
        "full",
    ]);
    assert_eq!(vr_full, 0, "{vr_full_out}");
    let (vr_reuse, vr_reuse_out, _) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r,
        "--verify-cmd",
        "echo full-ok",
        "--receipt-path",
        &full_reused_v,
        "--scope",
        "full",
        "--reuse-from",
        &full_reuse_from,
    ]);
    assert_eq!(vr_reuse, 0, "{vr_reuse_out}");
    assert!(
        vr_reuse_out.contains("VERIFY_REUSED"),
        "expected receipt reuse avoiding redundant verify execution: {vr_reuse_out}"
    );

    let (li, li_out, _) = run_b3(&[
        "guard",
        "review-ledger",
        "--repo-root",
        r,
        "--action",
        "init",
        "--ledger-path",
        lp,
        "--base-sha",
        &xs_auth_sha,
        "--target-ref",
        "HEAD",
        // Four units, the whole-scope cross review already exercised here,
        // and the required final review cost six. Set the disposable
        // fixture's initial cap to that exact known obligation; never raise it.
        "--max-passes",
        "6",
        "--review-independence",
        "INDEPENDENT",
    ]);
    assert_eq!(li, 0, "{li_out}");
    let led_txt = fs::read_to_string(lp).unwrap();
    let reviewed_snapshot = led_txt
        .lines()
        .find_map(|line| line.strip_prefix("snapshot_sha="))
        .expect("native reviewed snapshot");
    let unit_ids: Vec<String> = led_txt
        .lines()
        .filter(|l| l.starts_with("| U"))
        .filter_map(|l| l.split('|').nth(1).map(|s| s.trim().to_string()))
        .collect();
    assert!(!unit_ids.is_empty(), "{led_txt}");
    for uid in unit_ids {
        let (uc, uo, _) = run_b3(&[
            "guard",
            "review-ledger",
            "--repo-root",
            r,
            "--action",
            "update",
            "--ledger-path",
            lp,
            "--target-ref",
            reviewed_snapshot,
            "--unit-id",
            &uid,
            "--status",
            "REVIEWED",
            "--findings",
            "none",
            "--rationale",
            "checked contract boundaries",
            "--receipt-path",
            &full_reused_v,
        ]);
        assert_eq!(uc, 0, "{uo}");
    }
    // Preserve the receipt-reuse/independent-review demonstration while
    // explicitly completing the native mandatory review obligations.
    let coverage = led_txt
        .lines()
        .find_map(|line| line.strip_prefix("behavioral_coverage="))
        .expect("native required coverage")
        .replace("=UNVERIFIED", "=INSPECTED");
    let (cu_c, cu_out, _) = run_b3(&[
        "guard",
        "review-ledger",
        "--repo-root",
        r,
        "--action",
        "update",
        "--ledger-path",
        lp,
        "--target-ref",
        reviewed_snapshot,
        "--cross-unit-status",
        "REVIEWED",
        "--behavioral-coverage",
        &coverage,
        "--final-review-status",
        "REVIEWED",
        "--review-independence",
        "INDEPENDENT",
        "--receipt-path",
        &full_reused_v,
    ]);
    assert_eq!(cu_c, 0, "{cu_out}");
    let (chk_l, chk_l_out, _) = run_b3(&[
        "guard",
        "review-ledger",
        "--repo-root",
        r,
        "--action",
        "check",
        "--ledger-path",
        lp,
        "--review-independence",
        "INDEPENDENT",
    ]);
    assert_eq!(chk_l, 0, "{chk_l_out}");
    assert!(chk_l_out.contains("LEDGER_GATE_PASS"), "{chk_l_out}");
    let reviewed = fs::read_to_string(lp).unwrap();
    assert!(
        reviewed.lines().any(|line| line == "passes_used=6"),
        "{reviewed}"
    );
    assert!(
        reviewed.lines().any(|line| line == "max_passes=6"),
        "{reviewed}"
    );
}

#[test]
fn f07_stale_worker_contract_binding_and_redispatch_guard() {
    let tmp = TempDirGuard::new("f07-stale-worker-guard");
    let repo = tmp.path.join("repo");
    let _base = init_git_repo(&repo);
    let r = repo.to_str().unwrap();

    commit_file(
        &repo,
        "src/orders.rs",
        "pub fn total() -> u32 { 10 }\n",
        "orders",
    );
    commit_file(
        &repo,
        "src/audit.rs",
        "pub fn ok() -> bool { true }\n",
        "audit",
    );

    // Baseline verification receipt on unaffected task T003.
    let t003_v = common::canonical_test_artifact(&repo, "evidence/T003.verify");
    let (vc3, v3_out, _) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r,
        "--verify-cmd",
        "echo ok-t003",
        "--receipt-path",
        &t003_v,
        "--relevant-paths",
        "src/audit.rs",
    ]);
    assert_eq!(vc3, 0, "{v3_out}");

    // 1. Contract update changes effective task_spec_fingerprint (binding old worker vs new contract).
    let (f1, fp_v1, _) = run_b3(&[
        "guard",
        "fingerprint",
        "--scope",
        "src/orders.rs",
        "--criteria",
        "AC1: total includes tax",
    ]);
    let (f2, fp_v2, _) = run_b3(&[
        "guard",
        "fingerprint",
        "--scope",
        "src/orders.rs",
        "--criteria",
        "AC1: total includes tax and discount; AC2: reject negative",
    ]);
    assert_eq!(f1, 0);
    assert_eq!(f2, 0);
    assert_ne!(fp_v1, fp_v2, "contract change must change fingerprint");

    // 2. While stale worker T002 can still mutate src/orders.rs (--active-specs), duplicate redispatch
    // of T002 fails closed, overlapping T002_v2 is deferred, and unaffected T003 is admitted immediately.
    let (dup_code, dup_out, dup_err) = run_b3(&[
        "guard",
        "check-wave",
        "--repo-root",
        r,
        "--partition",
        "--max-concurrency",
        "4",
        "--active-specs",
        "T002=src/orders.rs",
        "--wave-specs",
        "T002=src/orders.rs;T003=src/audit.rs",
    ]);
    assert_ne!(
        dup_code, 0,
        "re-dispatching active/stale TaskId T002 must fail closed"
    );
    let dup_combined = format!("{dup_out}\n{dup_err}");
    assert!(
        dup_combined.contains("WAVE_FAIL"),
        "expected duplicate active task WAVE_FAIL: {dup_combined}"
    );

    let (w_code, w_out, w_err) = run_b3(&[
        "guard",
        "check-wave",
        "--repo-root",
        r,
        "--partition",
        "--max-concurrency",
        "4",
        "--active-specs",
        "T002=src/orders.rs",
        "--wave-specs",
        "T002_v2=src/orders.rs;T003=src/audit.rs",
    ]);
    assert_eq!(w_code, 0, "partition failed: {w_out}\n{w_err}");
    assert!(
        w_out.contains("admitted_tasks=T003") && w_out.contains("deferred_tasks=T002_v2"),
        "stale active T002 must block overlapping T002_v2 while admitting unaffected T003: {w_out}"
    );
    assert!(
        w_out.contains("active:src/orders.rs(T002,T002_v2)"),
        "missing active-worker conflict trace: {w_out}"
    );

    // Unaffected T003 verification receipt stays valid across sibling replanning.
    let (chk3, chk3_out, _) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r,
        "--receipt-path",
        &t003_v,
        "--expected-cmd",
        "echo ok-t003",
        "--relevant-paths",
        "src/audit.rs",
    ]);
    assert_eq!(
        chk3, 0,
        "unaffected T003 receipt must remain VERIFY_VALID: {chk3_out}"
    );

    // 3. Once stale T002 stops and drains from --active-specs, T002_v2 is admitted safely.
    let (rel_code, rel_out, rel_err) = run_b3(&[
        "guard",
        "check-wave",
        "--repo-root",
        r,
        "--partition",
        "--max-concurrency",
        "4",
        "--wave-specs",
        "T002_v2=src/orders.rs",
    ]);
    assert_eq!(
        rel_code, 0,
        "post-drain admission failed: {rel_out}\n{rel_err}"
    );
    assert!(
        rel_out.contains("tasks=T002_v2") && rel_out.contains("WAVE_OK"),
        "drained replacement task must be admitted: {rel_out}"
    );
}

#[test]
fn f10_f11_dependency_invalidation_and_immutable_dispatch_identity() {
    let tmp = TempDirGuard::new("f10-f11-reconcile");
    let repo = tmp.path.join("repo");
    let _init_sha = init_git_repo(&repo);
    let r = repo.to_str().unwrap();

    commit_file(
        &repo,
        "src/prereq.rs",
        "pub fn api() -> u8 { 1 }\n",
        "base prereq",
    );
    let sha_base = commit_file(
        &repo,
        "src/unaffected.rs",
        "pub fn ok() -> bool { true }\n",
        "base unaffected",
    );

    // Dispatch T003 at immutable dispatch_plan_version=1 in an isolated worktree before any bump.
    let (fp_t3_v1_code, fp_t3_v1, _) = run_b3(&[
        "guard",
        "fingerprint",
        "--scope",
        "src/unaffected.rs",
        "--criteria",
        "AC1: ok() stays true",
    ]);
    assert_eq!(fp_t3_v1_code, 0);
    let wt_t3 = tmp.path.join("wt-t003");
    let wt_t3_s = wt_t3.to_str().unwrap();
    git_in(&repo, &["worktree", "add", "--detach", wt_t3_s, &sha_base]);
    fs::write(
        wt_t3.join("src/unaffected.rs"),
        "pub fn ok() -> bool { 2 + 2 == 4 }\n",
    )
    .unwrap();

    // T001 integrated on Parent at plan_version=1, with historical commit & T001_v1.verify receipt,
    // plus an active legacy worker wt_t1_old still holding dispatch_plan_version=1 / fp_t1_v1.
    let (fp_t1_v1_c, fp_t1_v1, _) = run_b3(&[
        "guard",
        "fingerprint",
        "--scope",
        "src/prereq.rs",
        "--criteria",
        "AC1: api returns 1",
    ]);
    assert_eq!(fp_t1_v1_c, 0);
    let wt_t1_old = tmp.path.join("wt-t001-old");
    let wt_t1_old_s = wt_t1_old.to_str().unwrap();
    git_in(
        &repo,
        &["worktree", "add", "--detach", wt_t1_old_s, &sha_base],
    );
    fs::write(
        wt_t1_old.join("src/prereq.rs"),
        "pub fn api() -> u8 { 99 }\n",
    )
    .unwrap();

    let sha_t1_v1 = commit_file(
        &repo,
        "src/prereq.rs",
        "pub fn api() -> u8 { 10 }\n",
        "T001 v1",
    );
    let t001_v1 = common::canonical_test_artifact(&repo, "evidence/T001_v1.verify");
    let t001_v2 = common::canonical_test_artifact(&repo, "evidence/T001_v2.verify");
    let (v1_c, v1_out, _) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r,
        "--verify-cmd",
        "echo ok-t001-v1",
        "--receipt-path",
        &t001_v1,
        "--relevant-paths",
        "src/prereq.rs",
    ]);
    assert_eq!(v1_c, 0, "{v1_out}");

    // 1. F10: Requirement change invalidates integrated prerequisite T001 (plan_version 1 -> 2).
    // Historical commit sha_t1_v1 and T001_v1.verify remain on disk, but new contract produces a
    // distinct fingerprint and the prerequisite source edit makes prior receipt & freshness STALE.
    let (fp_t1_v2_c, fp_t1_v2, _) = run_b3(&[
        "guard",
        "fingerprint",
        "--scope",
        "src/prereq.rs",
        "--criteria",
        "AC1: api returns 20; AC2: validate caller",
    ]);
    assert_eq!(fp_t1_v2_c, 0);
    assert_ne!(
        fp_t1_v1, fp_t1_v2,
        "F10 requires updated fingerprint on req delta"
    );

    let sha_t1_v2_edit = commit_file(
        &repo,
        "src/prereq.rs",
        "pub fn api() -> u8 { 20 }\n",
        "T001 v2 change",
    );
    assert!(Path::new(&t001_v1).is_file());
    let (v1_stale_c, v1_stale_out, v1_stale_err) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r,
        "--receipt-path",
        &t001_v1,
        "--expected-cmd",
        "echo ok-t001-v1",
        "--relevant-paths",
        "src/prereq.rs",
    ]);
    let v1_stale = format!("{v1_stale_out}\n{v1_stale_err}");
    assert_eq!(
        v1_stale_c, 2,
        "old receipt must become VERIFY_STALE: {v1_stale}"
    );
    assert!(v1_stale.contains("VERIFY_STALE"), "{v1_stale}");

    let (fr_t1_c, fr_t1_out, _) = run_b3(&[
        "guard",
        "check-freshness",
        "--repo-root",
        r,
        "--approach-at-sha",
        &sha_t1_v1,
        "--task-base-sha",
        &sha_base,
        "--watched-paths",
        "src/prereq.rs",
    ]);
    assert_eq!(
        fr_t1_c, 2,
        "invalidated prereq freshness must be STALE: {fr_t1_out}"
    );
    assert!(fr_t1_out.contains("STALE"), "{fr_t1_out}");

    // 2 & 4. F10 downstream gate + F11 late-worker / overlapping-redispatch block:
    // While invalidated/stale T001_old is active (--active-specs), neither replacement T001_v2
    // nor dependent T002 (reading src/prereq.rs) can be admitted, and late T001_old edits fail closed.
    let (blk_c, blk_out, blk_err) = run_b3(&[
        "guard",
        "check-wave",
        "--repo-root",
        r,
        "--partition",
        "--max-concurrency",
        "4",
        "--active-specs",
        "T001_old=src/prereq.rs",
        "--wave-specs",
        "T001_v2=src/prereq.rs",
        "--wave-reads",
        "T001_v2=src/prereq.rs",
    ]);
    assert_eq!(
        blk_c, 2,
        "blocked partition expected exit 2: {blk_out}\n{blk_err}"
    );
    assert!(
        blk_out.contains("admitted_tasks=none")
            && blk_out.contains("deferred_tasks=T001_v2")
            && blk_out.contains("active:src/prereq.rs"),
        "overlapping replacement must remain blocked while old worker can write: {blk_out}"
    );

    let (late_c, late_out, late_err) = run_b3(&[
        "guard",
        "mechanical-check",
        "--repo-root",
        r,
        "--base-sha",
        &sha_t1_v2_edit,
        "--allowed-paths",
        "src/prereq.rs",
        "--wave-specs",
        "T001_old=src/prereq.rs",
        &format!("--worker-roots=T001_old={wt_t1_old_s}"),
        &format!("--worker-bases=T001_old={sha_base}"),
    ]);
    let late_msg = format!("{late_out}\n{late_err}");
    assert_eq!(
        late_c, 2,
        "late result from invalidated worker must fail closed: {late_msg}"
    );
    assert!(late_msg.contains("stale_base_conflict"), "{late_msg}");
    git_in(&repo, &["worktree", "remove", "--force", wt_t1_old_s]);

    // While T001_v2 is executing (output not yet verified/output_ready), downstream T002 is blocked.
    let (ds_blk_c, ds_blk_out, ds_blk_err) = run_b3(&[
        "guard",
        "check-wave",
        "--repo-root",
        r,
        "--partition",
        "--max-concurrency",
        "4",
        "--active-specs",
        "T001_v2=src/prereq.rs",
        "--wave-specs",
        "T002=src/downstream.rs",
        "--wave-reads",
        "T002=src/prereq.rs",
    ]);
    assert_eq!(
        ds_blk_c, 2,
        "blocked downstream expected exit 2: {ds_blk_out}\n{ds_blk_err}"
    );
    assert!(
        ds_blk_out.contains("admitted_tasks=none")
            && ds_blk_out.contains("deferred_tasks=T002")
            && ds_blk_out.contains("active_rw"),
        "downstream T002 must stay blocked until re-verified prerequisite exits & is output_ready: {ds_blk_out}"
    );

    // After T001_v2 passes fresh verification and supplies output_ready, T002 is admitted cleanly.
    let (v2_c, v2_out, _) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r,
        "--verify-cmd",
        "echo ok-t001-v2",
        "--receipt-path",
        &t001_v2,
        "--relevant-paths",
        "src/prereq.rs",
    ]);
    assert_eq!(v2_c, 0, "{v2_out}");
    let (ds_ok_c, ds_ok_out, _) = run_b3(&[
        "guard",
        "check-wave",
        "--repo-root",
        r,
        "--partition",
        "--max-concurrency",
        "4",
        "--wave-specs",
        "T002=src/downstream.rs",
        "--wave-reads",
        "T002=src/prereq.rs",
        "--verified-dirty-paths",
        "src/prereq.rs",
        "--check-dirty-scope",
    ]);
    assert_eq!(ds_ok_c, 0, "{ds_ok_out}");
    assert!(
        ds_ok_out.contains("admitted_tasks=T002") && ds_ok_out.contains("WAVE_SEQUENTIAL"),
        "downstream T002 must unlock after verified T001_v2 becomes output_ready: {ds_ok_out}"
    );

    // 3. F11: Unaffected active worker T003 (immutable dispatch_plan_version=1) still matches its
    // effective contract and passes freshness + per-worker ownership validation across plan_version=2.
    let (fp_t3_v2_c, fp_t3_v2, _) = run_b3(&[
        "guard",
        "fingerprint",
        "--scope",
        "src/unaffected.rs",
        "--criteria",
        "AC1: ok() stays true",
    ]);
    assert_eq!(fp_t3_v2_c, 0);
    assert_eq!(
        fp_t3_v1, fp_t3_v2,
        "unaffected task fingerprint unchanged across bump"
    );

    let (fr_t3_c, fr_t3_out, _) = run_b3(&[
        "guard",
        "check-freshness",
        "--repo-root",
        r,
        "--approach-at-sha",
        &sha_base,
        "--task-base-sha",
        &sha_base,
        "--watched-paths",
        "src/unaffected.rs",
    ]);
    assert_eq!(
        fr_t3_c, 0,
        "unaffected worker must stay FRESH across bump: {fr_t3_out}"
    );

    fs::copy(
        wt_t3.join("src/unaffected.rs"),
        repo.join("src/unaffected.rs"),
    )
    .unwrap();
    let (mc_t3_c, mc_t3_out, mc_t3_err) = run_b3(&[
        "guard",
        "mechanical-check",
        "--repo-root",
        r,
        "--base-sha",
        &sha_t1_v2_edit,
        "--allowed-paths",
        "src/unaffected.rs",
        "--wave-specs",
        "T003=src/unaffected.rs",
        &format!("--worker-roots=T003={wt_t3_s}"),
        &format!("--worker-bases=T003={sha_base}"),
    ]);
    assert_eq!(
        mc_t3_c, 0,
        "unaffected worker at dispatch_plan_version=1 must be accepted across unrelated bump: {mc_t3_out}\n{mc_t3_err}"
    );
    assert!(
        mc_t3_out.contains("VERIFIED_PER_WORKER") && mc_t3_out.contains("MECHANICAL_OK"),
        "{mc_t3_out}"
    );
    git_in(&repo, &["worktree", "remove", "--force", wt_t3_s]);
}

#[test]
fn f12_canonical_ship_progress_template_works_with_list_runs_and_prune() {
    let tpl = fs::read_to_string(repo_root().join("workflows/references/ship-templates.md"))
        .expect("read ship-templates.md")
        .replace("\r\n", "\n");
    let prog_block = tpl
        .split("## 2. Progress")
        .nth(1)
        .and_then(|s| s.split("```markdown\n").nth(1))
        .and_then(|s| s.split("\n```").next())
        .expect("fenced Progress template in ship-templates.md");
    let header = prog_block
        .split("\n## Tasks")
        .next()
        .expect("header section in Progress template");
    assert!(
        header.lines().any(|l| l == "- run_status: running"),
        "canonical template must keep standalone '- run_status: running' line:\n{header}"
    );
    for line in header.lines().filter(|l| l.starts_with("- ")) {
        assert!(
            !line.contains(" | "),
            "canonical Progress metadata line must not combine multiple fields with ' | ': {line}"
        );
    }

    let tmp = TempDirGuard::new("f12-canonical-progress-template");
    let repo = tmp.path.join("repo");
    let _init = init_git_repo(&repo);
    let r = repo.to_str().unwrap();

    for (ts, slug, st) in [
        ("20261129-0001", "old-pass", "PASS"),
        ("20261129-0002", "new-pass", "PASS"),
        ("20261129-0003", "active", "running"),
    ] {
        let (nc, nout, nerr) = run_b3(&[
            "guard",
            "new-run",
            "--repo-root",
            r,
            "--timestamp",
            ts,
            "--slug",
            slug,
        ]);
        assert_eq!(nc, 0, "new-run failed: {nout}\n{nerr}");
        let run_id = nout.trim();
        let (rc, rout, rerr) =
            run_b3(&["guard", "resolve-run", "--repo-root", r, "--run-id", run_id]);
        assert_eq!(rc, 0, "resolve-run failed: {rout}\n{rerr}");
        let run_dir = std::path::PathBuf::from(rout.trim());
        let body = if st == "running" {
            prog_block.to_string()
        } else {
            prog_block.replacen(
                "\n- run_status: running\n",
                &format!("\n- run_status: {st}\n"),
                1,
            )
        };
        fs::write(run_dir.join("progress.md"), format!("{body}\n")).unwrap();
    }
    let (rc, rout, rerr) = run_b3(&["guard", "resolve-run", "--repo-root", r]);
    assert_eq!(rc, 0, "resolve-run active failed: {rout}\n{rerr}");
    let runs_dir = std::path::PathBuf::from(rout.trim())
        .parent()
        .unwrap()
        .to_path_buf();

    let (lc, lout, lerr) = run_b3(&["guard", "list-runs", "--repo-root", r]);
    assert_eq!(lc, 0, "list-runs failed: {lout}\n{lerr}");
    assert!(
        !lout.contains("[unknown]"),
        "canonical ship-templates Progress format must not parse as [unknown]:\n{lout}"
    );
    assert!(
        lout.contains("* 20261129-0003-active [running]")
            && lout.contains("  20261129-0002-new-pass [PASS]")
            && lout.contains("  20261129-0001-old-pass [PASS]"),
        "unexpected list-runs output:\n{lout}"
    );

    let (pc, pout, perr) = run_b3(&["guard", "prune", "--repo-root", r, "--keep", "1"]);
    assert_eq!(pc, 0, "prune failed: {pout}\n{perr}");
    assert!(
        pout.contains("pruned: 20261129-0001-old-pass") && pout.contains("PRUNE_OK: 1 removed"),
        "unexpected prune output:\n{pout}"
    );
    assert!(!runs_dir.join("20261129-0001-old-pass").exists());
    assert!(runs_dir.join("20261129-0002-new-pass").is_dir());
    assert!(runs_dir.join("20261129-0003-active").is_dir());
}

#[test]
fn pr62_review_fixes_ancestry_and_dispatch_fingerprint_resume() {
    // P1: Completed task commit precedes HEAD in a multi-commit run (ancestor of HEAD, not descendant of HEAD).
    let tmp_p1 = TempDirGuard::new("pr62-p1-ancestry");
    let repo_p1 = tmp_p1.path.join("repo");
    let _init = init_git_repo(&repo_p1);
    let r1 = repo_p1.to_str().unwrap();

    commit_file(
        &repo_p1,
        "src/mod_a.rs",
        "pub fn a() -> u8 { 1 }\n",
        "base a",
    );
    let sha_t1_done = commit_file(
        &repo_p1,
        "src/mod_a.rs",
        "pub fn a() -> u8 { 2 }\n",
        "complete T001",
    );
    let t1_rec = common::canonical_test_artifact(&repo_p1, "evidence/T001.verify");
    let (v_c, v_out, _) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r1,
        "--verify-cmd",
        "echo t1-ok",
        "--receipt-path",
        &t1_rec,
        "--relevant-paths",
        "src/mod_a.rs",
    ]);
    assert_eq!(v_c, 0, "{v_out}");

    // Advance HEAD with another completed commit (T002).
    let _sha_t2_head = commit_file(
        &repo_p1,
        "src/mod_b.rs",
        "pub fn b() -> u8 { 3 }\n",
        "complete T002",
    );
    let anc_ok = std::process::Command::new("git")
        .args(["merge-base", "--is-ancestor", &sha_t1_done, "HEAD"])
        .current_dir(&repo_p1)
        .status()
        .unwrap();
    assert!(
        anc_ok.success(),
        "completed T001 commit {sha_t1_done} preceding HEAD must pass git merge-base --is-ancestor <sha> HEAD"
    );
    let wrong_dir = std::process::Command::new("git")
        .args(["merge-base", "--is-ancestor", "HEAD", &sha_t1_done])
        .current_dir(&repo_p1)
        .status()
        .unwrap();
    assert!(
        !wrong_dir.success(),
        "HEAD must not be an ancestor of earlier completed commit {sha_t1_done}"
    );
    let (vc_c, vc_out, vc_err) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r1,
        "--receipt-path",
        &t1_rec,
        "--expected-cmd",
        "echo t1-ok",
        "--relevant-paths",
        "src/mod_a.rs",
    ]);
    assert_eq!(
        vc_c, 0,
        "T001 receipt stays valid across unrelated T002 commit: {vc_out}\n{vc_err}"
    );

    // P2: Separate `dispatch_fingerprint` column in canonical Tasks checkpoint table preserves worker identity
    // across approach replan (`task_spec_fingerprint` change) with 1 unaffected worker and 1 invalidated worker.
    let tpl = fs::read_to_string(repo_root().join("workflows/references/ship-templates.md"))
        .expect("read ship-templates.md")
        .replace("\r\n", "\n");
    assert!(
        tpl.contains("| impl_agent | dispatch_plan_version | dispatch_fingerprint |"),
        "canonical Tasks checkpoint table must persist dispatch_fingerprint separately from Approach"
    );

    let tmp_p2 = TempDirGuard::new("pr62-p2-dispatch-fp");
    let repo = tmp_p2.path.join("repo");
    let _init2 = init_git_repo(&repo);
    let r2 = repo.to_str().unwrap();
    commit_file(
        &repo,
        "src/prereq.rs",
        "pub fn prereq() -> u8 { 1 }\n",
        "base prereq",
    );
    let sha_base = commit_file(
        &repo,
        "src/unaffected.rs",
        "pub fn keep() -> bool { true }\n",
        "base unaffected",
    );

    let (c1, dp_t1_v1, _) = run_b3(&[
        "guard",
        "fingerprint",
        "--scope",
        "src/prereq.rs",
        "--criteria",
        "AC1: prereq v1",
    ]);
    assert_eq!(c1, 0);
    let (c3, dp_t3_v1, _) = run_b3(&[
        "guard",
        "fingerprint",
        "--scope",
        "src/unaffected.rs",
        "--criteria",
        "AC1: keep stays true",
    ]);
    assert_eq!(c3, 0);

    let wt_t1_old = tmp_p2.path.join("wt-t001-old");
    let wt_t1_old_s = wt_t1_old.to_str().unwrap();
    git_in(
        &repo,
        &["worktree", "add", "--detach", wt_t1_old_s, &sha_base],
    );
    fs::write(
        wt_t1_old.join("src/prereq.rs"),
        "pub fn prereq() -> u8 { 9 }\n",
    )
    .unwrap();

    let wt_t3 = tmp_p2.path.join("wt-t003");
    let wt_t3_s = wt_t3.to_str().unwrap();
    git_in(&repo, &["worktree", "add", "--detach", wt_t3_s, &sha_base]);
    fs::write(
        wt_t3.join("src/unaffected.rs"),
        "pub fn keep() -> bool { 1 == 1 }\n",
    )
    .unwrap();

    // Replan mutates T001 approach `task_spec_fingerprint` while T001_old's persisted `dispatch_fingerprint` stays dp_t1_v1;
    // T003's approach fingerprint equals its persisted `dispatch_fingerprint` dp_t3_v1.
    let (c1_new, approach_fp_t1_v2, _) = run_b3(&[
        "guard",
        "fingerprint",
        "--scope",
        "src/prereq.rs",
        "--criteria",
        "AC1: prereq v2; AC2: audit",
    ]);
    assert_eq!(c1_new, 0);
    assert_ne!(dp_t1_v1, approach_fp_t1_v2);
    let (c3_new, approach_fp_t3_v2, _) = run_b3(&[
        "guard",
        "fingerprint",
        "--scope",
        "src/unaffected.rs",
        "--criteria",
        "AC1: keep stays true",
    ]);
    assert_eq!(c3_new, 0);
    assert_eq!(dp_t3_v1, approach_fp_t3_v2);

    let sha_replan = commit_file(
        &repo,
        "src/prereq.rs",
        "pub fn prereq() -> u8 { 2 }\n",
        "replan prereq v2",
    );

    // Overlapping replacement for T001 stays blocked while invalidated worker T001_old is still active,
    // and late edits from T001_old fail closed.
    let (blk_c, blk_out, blk_err) = run_b3(&[
        "guard",
        "check-wave",
        "--repo-root",
        r2,
        "--partition",
        "--max-concurrency",
        "4",
        "--active-specs",
        "T001_old=src/prereq.rs",
        "--wave-specs",
        "T001_v2=src/prereq.rs",
    ]);
    assert_eq!(blk_c, 2, "{blk_out}\n{blk_err}");
    assert!(blk_out.contains("deferred_tasks=T001_v2"), "{blk_out}");

    let (late_c, late_out, late_err) = run_b3(&[
        "guard",
        "mechanical-check",
        "--repo-root",
        r2,
        "--base-sha",
        &sha_replan,
        "--allowed-paths",
        "src/prereq.rs",
        "--wave-specs",
        "T001_old=src/prereq.rs",
        &format!("--worker-roots=T001_old={wt_t1_old_s}"),
        &format!("--worker-bases=T001_old={sha_base}"),
    ]);
    let late_msg = format!("{late_out}\n{late_err}");
    assert_eq!(late_c, 2, "{late_msg}");
    assert!(late_msg.contains("stale_base_conflict"), "{late_msg}");
    git_in(&repo, &["worktree", "remove", "--force", wt_t1_old_s]);

    // Unaffected worker T003 remains FRESH and passes per-worker ownership validation across the replan.
    let (fr_c, fr_out, _) = run_b3(&[
        "guard",
        "check-freshness",
        "--repo-root",
        r2,
        "--approach-at-sha",
        &sha_base,
        "--task-base-sha",
        &sha_base,
        "--watched-paths",
        "src/unaffected.rs",
    ]);
    assert_eq!(fr_c, 0, "{fr_out}");
    fs::copy(
        wt_t3.join("src/unaffected.rs"),
        repo.join("src/unaffected.rs"),
    )
    .unwrap();
    let (mc_c, mc_out, mc_err) = run_b3(&[
        "guard",
        "mechanical-check",
        "--repo-root",
        r2,
        "--base-sha",
        &sha_replan,
        "--allowed-paths",
        "src/unaffected.rs",
        "--wave-specs",
        "T003=src/unaffected.rs",
        &format!("--worker-roots=T003={wt_t3_s}"),
        &format!("--worker-bases=T003={sha_base}"),
    ]);
    assert_eq!(mc_c, 0, "{mc_out}\n{mc_err}");
    assert!(
        mc_out.contains("VERIFIED_PER_WORKER") && mc_out.contains("MECHANICAL_OK"),
        "{mc_out}"
    );
    git_in(&repo, &["worktree", "remove", "--force", wt_t3_s]);
}

#[test]
fn core_context_measure_strict_hardening() {
    let tmp = TempDirGuard::new("ctx-measure-strict");
    let repo = tmp.path.join("repo");
    for dir in [
        "rules",
        "skills/demo",
        "agents",
        "workflows/references",
        "review-loop",
    ] {
        fs::create_dir_all(repo.join(dir)).unwrap();
    }
    for rel in [
        "AGENTS.md",
        "workflows/ship.md",
        "workflows/references/ship-templates.md",
        "workflows/references/ship-resume.md",
        "workflows/research-ship.md",
        "workflows/references/research-ship-templates.md",
        "workflows/references/research-ship-resume.md",
        "workflows/references/research-ship-gates.md",
        "workflows/references/context-routing.md",
        "workflows/references/dispatch-naming.md",
        "review-loop/strategy.md",
        "agents/b3-reviewer.md",
        "agents/b3-fixer.md",
    ] {
        fs::write(repo.join(rel), "# doc\n").unwrap();
    }
    fs::write(repo.join("rules/core.md"), "# rules\n").unwrap();
    fs::write(
        repo.join("skills/demo/SKILL.md"),
        "---\nname: demo\ndescription: \"Valid demo skill.\"\n---\n\n# Demo\n",
    )
    .unwrap();

    let r = repo.to_str().unwrap();

    // 1. Clean baseline passes --strict and emits static-only telemetry scope.
    let (c_ok, out_ok, err_ok) = run_b3(&["context", "measure", "--repo-root", r, "--strict"]);
    assert_eq!(c_ok, 0, "expected strict pass:\n{out_ok}\n{err_ok}");
    assert!(out_ok.contains("warnings          : 0"), "{out_ok}");
    assert!(
        out_ok.contains("telemetry_scope   : static_file_bytes_only (runtime_tokens=UNKNOWN)"),
        "{out_ok}"
    );

    // 2. Missing required file fails --strict explicitly instead of silent 0 B.
    let missing_target = repo.join("workflows/references/dispatch-naming.md");
    fs::remove_file(&missing_target).unwrap();
    let (c_miss, out_miss, _) = run_b3(&["context", "measure", "--repo-root", r, "--strict"]);
    assert_eq!(c_miss, 1, "{out_miss}");
    assert!(
        out_miss.contains("missing required file/dir: workflows/references/dispatch-naming.md"),
        "{out_miss}"
    );
    fs::write(&missing_target, "# doc\n").unwrap();

    // 3. SKILL.md without frontmatter fails --strict.
    let bad_skill = repo.join("skills/bad/SKILL.md");
    fs::create_dir_all(bad_skill.parent().unwrap()).unwrap();
    fs::write(&bad_skill, "# Missing frontmatter\n").unwrap();
    let (c_fm, out_fm, _) = run_b3(&["context", "measure", "--repo-root", r, "--strict"]);
    assert_eq!(c_fm, 1, "{out_fm}");
    assert!(
        out_fm.contains("skills/bad/SKILL.md missing YAML frontmatter"),
        "{out_fm}"
    );
    fs::remove_dir_all(bad_skill.parent().unwrap()).unwrap();

    // 4. Aggregate always_on_total > 15777 B fails --strict.
    fs::write(repo.join("rules/core.md"), "r".repeat(16_000)).unwrap();
    let (c_cap, out_cap, _) = run_b3(&["context", "measure", "--repo-root", r, "--strict"]);
    assert_eq!(c_cap, 1, "{out_cap}");
    assert!(
        out_cap.contains("always_on_total (") && out_cap.contains("> 15777 B)"),
        "{out_cap}"
    );
}

#[test]
fn core_review_ledger_rejects_reviewed_with_unresolved_findings() {
    let tmp = TempDirGuard::new("rev-unresolved");
    let repo = tmp.path.join("repo");
    let base = init_git_repo(&repo);
    let _head = commit_file(&repo, "src/auth/token.rs", "pub fn verify() {}\n", "auth");
    let r = repo.to_str().unwrap();
    let lp_s = common::canonical_test_artifact(&repo, "evidence/review-ledger.md");
    let lp = lp_s.as_str();

    assert_eq!(
        run_b3(&[
            "guard",
            "review-ledger",
            "--action",
            "init",
            "--repo-root",
            r,
            "--ledger-path",
            lp,
            "--base-sha",
            &base,
        ])
        .0,
        0
    );

    // 1. Cannot mark unit REVIEWED while unresolved findings are supplied.
    let (c_bad, out_bad, err_bad) = run_b3(&[
        "guard",
        "review-ledger",
        "--action",
        "update",
        "--repo-root",
        r,
        "--ledger-path",
        lp,
        "--unit-id",
        "U01",
        "--status",
        "REVIEWED",
        "--findings",
        "F01: OPEN missing check",
    ]);
    assert_eq!(c_bad, 1, "{out_bad}\n{err_bad}");
    assert!(
        format!("{out_bad}\n{err_bad}")
            .contains("cannot mark unit 'U01' REVIEWED while unresolved findings remain"),
        "{out_bad}\n{err_bad}"
    );

    // 2. Updating with unresolved findings blocks ledger check until resolved.
    assert_eq!(
        run_b3(&[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r,
            "--ledger-path",
            lp,
            "--unit-id",
            "U01",
            "--status",
            "INCOMPLETE",
            "--findings",
            "F01: OPEN missing check",
            "--review-independence",
            "INDEPENDENT",
            "--passes-used",
            "1",
        ])
        .0,
        0
    );
    let (c_chk, out_chk, err_chk) = run_b3(&[
        "guard",
        "review-ledger",
        "--action",
        "check",
        "--repo-root",
        r,
        "--ledger-path",
        lp,
        "--base-sha",
        &base,
    ]);
    assert_eq!(c_chk, 2, "{out_chk}\n{err_chk}");

    // 3. Resolving findings permits REVIEWED without extra convergence_status metadata.
    assert_eq!(
        run_b3(&[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r,
            "--ledger-path",
            lp,
            "--unit-id",
            "U01",
            "--status",
            "REVIEWED",
            "--findings",
            "none",
            "--passes-used",
            "2",
        ])
        .0,
        0
    );
    let raw = fs::read_to_string(&lp_s).unwrap();
    assert!(!raw.contains("convergence_status="), "{raw}");
}

#[test]
fn core_context_resolve_zero_git_and_noise_boundaries() {
    common::assert_neutral_fixture_allocator();
    let tmp = TempDirGuard::new("ctx-resolve-noise");
    let non_git = TempDirGuard::new_non_git("ctx-resolve-non-git");
    let repo = non_git.path.join("monorepo");
    fs::create_dir_all(repo.join("apps/web/src")).unwrap();
    fs::create_dir_all(repo.join("libs/core/src")).unwrap();
    fs::create_dir_all(repo.join("apps/mobile/src")).unwrap();
    // Intentionally NOT a Git repository (0-Git pure-FS fast-path proof).
    fs::write(repo.join("AGENTS.md"), "# root\n").unwrap();
    fs::write(repo.join("apps/AGENTS.md"), "# apps\n").unwrap();
    fs::write(repo.join("apps/web/AGENTS.md"), "# web\n").unwrap();
    fs::write(repo.join("apps/mobile/AGENTS.md"), "# mobile unrelated\n").unwrap();
    fs::write(repo.join("libs/core/AGENTS.md"), "# core ro\n").unwrap();
    fs::write(
        repo.join("apps/web/src/App.tsx"),
        "export const App = () => null;\n",
    )
    .unwrap();
    fs::write(
        repo.join("libs/core/src/schema.sql"),
        "CREATE TABLE t(id INT);\n",
    )
    .unwrap();

    let r = repo.to_str().unwrap();
    let (c_json, out_json, err_json) = run_b3(&[
        "context",
        "resolve",
        "--repo-root",
        r,
        "--paths",
        "apps/web/src/App.tsx",
        "--read-only-paths",
        "libs/core/src/schema.sql",
        "--format",
        "json",
    ]);
    assert_eq!(c_json, 0, "{out_json}\n{err_json}");
    assert!(out_json.contains("\"status\":\"CONTEXT_OK\""), "{out_json}");
    assert!(out_json.contains("apps/AGENTS.md"), "{out_json}");
    assert!(out_json.contains("apps/web/AGENTS.md"), "{out_json}");
    assert!(out_json.contains("libs/core/AGENTS.md"), "{out_json}");
    assert!(
        !out_json.contains("apps/mobile/AGENTS.md"),
        "unrelated subsystem must not load: {out_json}"
    );
    assert!(out_json.contains("react-components"), "{out_json}");
    assert!(out_json.contains("database-engineering"), "{out_json}");

    // Escape attempt must fail closed.
    let (c_esc, out_esc, err_esc) = run_b3(&[
        "context",
        "resolve",
        "--repo-root",
        r,
        "--paths",
        "../../etc/passwd",
    ]);
    assert_eq!(c_esc, 1);
    let combined_esc = format!("{out_esc}\n{err_esc}");
    assert!(
        combined_esc.contains("CONTEXT_RESOLVE_FAIL"),
        "{combined_esc}"
    );

    // F01: Discovery noise directories (`is_noise_dir_at`) are strictly separated from diff/review
    // noise (`test_noise_file`), so tracked source files committed inside `node_modules/`, `target/`,
    // or `coverage/` remain subject to review & content scanning while true artifacts stay noise.
    assert!(b3::fs::is_noise_dir_at("node_modules", 1));
    assert!(b3::fs::is_noise_dir_at("target", 0));
    assert!(!b3::fs::is_noise_dir_at("target", 1));
    assert!(b3::fs::is_noise_dir_at("coverage", 0));
    assert!(!b3::fs::is_noise_dir_at("coverage", 1));

    assert!(!b3::fs::test_noise_file("node_modules/pkg/index.js"));
    assert!(!b3::fs::test_noise_file("target/auth.rs"));
    assert!(!b3::fs::test_noise_file("coverage/report.ts"));
    assert!(b3::fs::test_noise_file("web/app.bundle.js"));
    assert!(b3::fs::test_noise_file("web/app.min.js"));
    assert!(b3::fs::test_noise_file("uv.lock"));
    assert!(!b3::fs::test_noise_file("src/auth/login.ts"));
    assert!(!b3::fs::test_noise_file("src/target/auth.rs"));
    assert!(!b3::fs::test_noise_file("src/coverage/report.ts"));
    assert!(!b3::fs::test_noise_file("proto/orders.pb.go"));
    assert!(!b3::fs::test_noise_file("gen/openapi/v1.yaml"));
    assert!(!b3::fs::test_noise_file("node_modules/pkg/.env"));
    assert!(!b3::fs::test_noise_file(".env"));

    // F02 + F03 + F05 CLI end-to-end: nested subdir root discovery (0-Git via valid `.git` dir),
    // AGENTS.override.md precedence, `@AGENTS.md.` bridge dedup, `--host` selection, and fail-closed errors.
    let git_repo = tmp.path.join("nested-git-repo");
    fs::create_dir_all(git_repo.join(".git/objects")).unwrap();
    fs::write(git_repo.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
    fs::create_dir_all(git_repo.join("apps/web/src")).unwrap();
    fs::write(git_repo.join("AGENTS.md"), "# root\n").unwrap();
    fs::write(git_repo.join("CLAUDE.md"), "Follow @AGENTS.md.\n").unwrap();
    fs::write(git_repo.join("apps/AGENTS.md"), "# apps\n").unwrap();
    fs::write(git_repo.join("apps/web/AGENTS.md"), "# base web\n").unwrap();
    fs::write(
        git_repo.join("apps/web/AGENTS.override.md"),
        "# override web\n",
    )
    .unwrap();
    fs::write(
        git_repo.join("apps/web/CLAUDE.md"),
        "# claude web specifics\nUse strict CSP.\n",
    )
    .unwrap();
    fs::write(
        git_repo.join("apps/web/src/App.tsx"),
        "export const App = () => null;\n",
    )
    .unwrap();
    let nested_dir = git_repo.join("apps/web");
    let nested_out = std::process::Command::new(common::b3_bin())
        .current_dir(&nested_dir)
        .args([
            "context",
            "resolve",
            "--paths",
            "src/App.tsx",
            "--host",
            "antigravity",
            "--format",
            "json",
        ])
        .output()
        .expect("run b3 context resolve from nested cwd");
    assert!(
        nested_out.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&nested_out.stdout),
        String::from_utf8_lossy(&nested_out.stderr)
    );
    let nested_stdout = String::from_utf8_lossy(&nested_out.stdout);
    assert!(
        nested_stdout.contains("\"host\":\"antigravity\"")
            && nested_stdout.contains("\"root_instructions\":[\"AGENTS.md\"]")
            && nested_stdout.contains("apps/AGENTS.md")
            && nested_stdout.contains("apps/web/AGENTS.override.md")
            && !nested_stdout.contains("apps/web/AGENTS.md")
            && !nested_stdout.contains("apps/web/CLAUDE.md"),
        "nested cwd resolution + antigravity host precedence failed: {nested_stdout}"
    );

    // F03: Non-regular instruction file (`CLAUDE.md` as directory) fails closed via CLI.
    fs::create_dir_all(git_repo.join("badmod/CLAUDE.md")).unwrap();
    fs::write(git_repo.join("badmod/mod.rs"), "pub fn x() {}\n").unwrap();
    let (c_bad, out_bad, err_bad) = run_b3(&[
        "context",
        "resolve",
        "--repo-root",
        git_repo.to_str().unwrap(),
        "--paths",
        "badmod/mod.rs",
    ]);
    assert_eq!(c_bad, 1, "{out_bad}\n{err_bad}");
    assert!(
        format!("{out_bad}\n{err_bad}").contains("non-regular instruction rejected"),
        "{out_bad}\n{err_bad}"
    );

    // F09 + F10 CLI end-to-end: explicit target/ path retains ancestor AGENTS.md, and
    // substantive CLAUDE.md mentioning `@AGENTS.md` or `b3 sync` is preserved under `--host auto|claude`.
    fs::create_dir_all(git_repo.join("target/custom")).unwrap();
    fs::write(git_repo.join("target/AGENTS.md"), "# target rules\n").unwrap();
    fs::write(
        git_repo.join("target/custom/CLAUDE.md"),
        "Follow @AGENTS.md and never run b3 sync inside production containers.\n",
    )
    .unwrap();
    fs::write(git_repo.join("target/custom/AGENTS.md"), "# custom\n").unwrap();
    fs::write(git_repo.join("target/custom/mod.rs"), "pub fn ok() {}\n").unwrap();
    let (c_f09, out_f09, err_f09) = run_b3(&[
        "context",
        "resolve",
        "--repo-root",
        git_repo.to_str().unwrap(),
        "--paths",
        "target/custom/mod.rs",
        "--host",
        "claude",
        "--format",
        "compact",
    ]);
    assert_eq!(c_f09, 0, "{out_f09}\n{err_f09}");
    assert!(
        out_f09.contains("target/AGENTS.md:writable")
            && out_f09.contains("target/custom/AGENTS.md:writable")
            && out_f09.contains("target/custom/CLAUDE.md:writable"),
        "F09/F10 CLI must preserve ancestor instructions under target/ and substantive CLAUDE.md: {out_f09}"
    );

    // F12 CLI: When AGENTS.override.md is selected alongside AGENTS.md, a CLAUDE.md bridge
    // importing `@AGENTS.md` targets a different file and MUST be preserved under `--host auto|claude`.
    fs::create_dir_all(git_repo.join("svc_f12")).unwrap();
    fs::write(git_repo.join("svc_f12/AGENTS.md"), "# base\n").unwrap();
    fs::write(git_repo.join("svc_f12/AGENTS.override.md"), "# override\n").unwrap();
    fs::write(git_repo.join("svc_f12/CLAUDE.md"), "@AGENTS.md\n").unwrap();
    fs::write(git_repo.join("svc_f12/mod.rs"), "pub fn ok() {}\n").unwrap();
    let (c_f12, out_f12, err_f12) = run_b3(&[
        "context",
        "resolve",
        "--repo-root",
        git_repo.to_str().unwrap(),
        "--paths",
        "svc_f12/mod.rs",
        "--host",
        "auto",
        "--format",
        "compact",
    ]);
    assert_eq!(c_f12, 0, "{out_f12}\n{err_f12}");
    assert!(
        out_f12.contains("svc_f12/AGENTS.override.md:writable")
            && out_f12.contains("svc_f12/CLAUDE.md:writable")
            && !out_f12.contains("svc_f12/AGENTS.md"),
        "F12 CLI must preserve CLAUDE.md importing @AGENTS.md when AGENTS.override.md is selected: {out_f12}"
    );
}

#[test]
fn v25_verify_scope_cli_doc_boundary_reviewer_instruction_and_reuse_freshness() {
    let tmp = TempDirGuard::new("v25-verify-scope");
    let repo = tmp.path.join("repo");
    let base = init_git_repo(&repo);
    let r = repo.to_str().unwrap();

    fs::create_dir_all(repo.join("docs")).unwrap();
    fs::create_dir_all(repo.join("agents")).unwrap();
    fs::create_dir_all(repo.join(".github/workflows")).unwrap();
    fs::write(repo.join("agents/b3-reviewer.md"), "# Reviewer\n").unwrap();
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-m", "seed"]);
    let seed = String::from_utf8_lossy(
        &std::process::Command::new("git")
            .args(["-C", r, "rev-parse", "HEAD"])
            .output()
            .unwrap()
            .stdout,
    )
    .trim()
    .to_string();

    // 1. 800-line ordinary doc (M) and 801-line ordinary doc (L) both stay scoped.
    // Note: an added file without a base blob counts trailing newline boundary as +1 in diff-scope.
    for (repeat_cnt, expected_size, expected_lines) in [
        (799usize, "size_class=M", "lines=800"),
        (800usize, "size_class=L", "lines=801"),
    ] {
        let body = "line\n".repeat(repeat_cnt);
        fs::write(repo.join("docs/guide.md"), body).unwrap();
        let (c, out, err) = run_b3(&["guard", "diff-scope", "--repo-root", r, "--base-sha", &seed]);
        assert_eq!(c, 0, "{out}\n{err}");
        assert!(
            out.contains(expected_size)
                && out.contains(expected_lines)
                && out.contains("recommended_verify_scope=scoped")
                && out.contains("verify_scope_reason=docs_or_tests_only"),
            "repeat={repeat_cnt}: {out}"
        );
    }

    // 2. Removing doc and touching 1 line of reviewer instruction forces full scope.
    fs::remove_file(repo.join("docs/guide.md")).unwrap();
    fs::write(
        repo.join("agents/b3-reviewer.md"),
        "# Reviewer\nAlways check invariants.\n",
    )
    .unwrap();
    let (c_inst, out_inst, err_inst) =
        run_b3(&["guard", "diff-scope", "--repo-root", r, "--base-sha", &seed]);
    assert_eq!(c_inst, 0, "{out_inst}\n{err_inst}");
    assert!(
        out_inst.contains("size_class=XS")
            && out_inst.contains("recommended_verify_scope=full")
            && out_inst.contains("verify_scope_reason=instruction_contract_change"),
        "{out_inst}"
    );

    // 3. Adding mandatory CI workflow alongside 801-line doc preserves full verification.
    fs::write(repo.join("agents/b3-reviewer.md"), "# Reviewer\n").unwrap();
    fs::write(repo.join("docs/guide.md"), "line\n".repeat(801)).unwrap();
    fs::write(repo.join(".github/workflows/ci.yml"), "name: CI\n").unwrap();
    let (c_ci, out_ci, err_ci) =
        run_b3(&["guard", "diff-scope", "--repo-root", r, "--base-sha", &seed]);
    assert_eq!(c_ci, 0, "{out_ci}\n{err_ci}");
    assert!(
        out_ci.contains("recommended_verify_scope=full")
            && out_ci.contains("verify_scope_reason=manifest_or_config_change"),
        "{out_ci}"
    );

    // 4. Receipt reuse succeeds when unchanged and invalidates after an edit.
    let _ = base;
    let rec1 = common::canonical_test_artifact(&repo, "evidence/v25-r1.verify");
    let rec2 = common::canonical_test_artifact(&repo, "evidence/v25-r2.verify");
    let (v1, v1_out, v1_err) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r,
        "--verify-cmd",
        "echo verified-v25",
        "--receipt-path",
        &rec1,
        "--scope",
        "full",
    ]);
    assert_eq!(v1, 0, "{v1_out}\n{v1_err}");
    let (v2, v2_out, v2_err) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r,
        "--verify-cmd",
        "echo verified-v25",
        "--receipt-path",
        &rec2,
        "--scope",
        "full",
        "--reuse-from",
        &rec1,
    ]);
    assert_eq!(v2, 0, "{v2_out}\n{v2_err}");
    assert!(
        v2_out.contains("VERIFY_REUSED:") && v2_out.contains("from="),
        "{v2_out}"
    );

    fs::write(repo.join(".github/workflows/ci.yml"), "name: CI-updated\n").unwrap();
    let (chk_c, chk_out, chk_err) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r,
        "--receipt-path",
        &rec2,
        "--expected-cmd",
        "echo verified-v25",
        "--relevant-paths",
        "ALL",
    ]);
    assert_ne!(
        chk_c, 0,
        "CI edit must invalidate receipt: {chk_out}\n{chk_err}"
    );
}

#[test]
fn v25_f01_f02_xs_low_full_escalation_and_scoped_manifest_ignored_cfg_freshness() {
    let tmp = TempDirGuard::new("v25-f01-f02");
    let repo = tmp.path.join("repo");
    let base = init_git_repo(&repo);
    let r = repo.to_str().unwrap();

    fs::create_dir_all(repo.join("src")).unwrap();
    fs::create_dir_all(repo.join("agents")).unwrap();
    fs::write(repo.join(".gitignore"), ".b3/config.toml\n").unwrap();
    fs::write(repo.join("src/mod_x.rs"), "pub fn x() -> i32 { 1 }\n").unwrap();
    fs::write(repo.join("agents/b3-reviewer.md"), "# Reviewer\n").unwrap();
    git_in(
        &repo,
        &["add", ".gitignore", "src/mod_x.rs", "agents/b3-reviewer.md"],
    );
    git_in(&repo, &["commit", "-m", "seed"]);
    let seed = String::from_utf8_lossy(
        &std::process::Command::new("git")
            .args(["-C", r, "rev-parse", "HEAD"])
            .output()
            .unwrap()
            .stdout,
    )
    .trim()
    .to_string();

    // F01: XS + LOW with recommended_verify_scope=full rejects scoped receipt and accepts full.
    fs::write(
        repo.join("agents/b3-reviewer.md"),
        "# Reviewer\nCheck boundaries.\n",
    )
    .unwrap();
    let (dc, dout, derr) = run_b3(&["guard", "diff-scope", "--repo-root", r, "--base-sha", &seed]);
    assert_eq!(dc, 0, "{dout}\n{derr}");
    assert!(
        dout.contains("size_class=XS")
            && dout.contains("risk_level=LOW")
            && dout.contains("recommended_verify_scope=full")
            && dout.contains("verify_scope_reason=instruction_contract_change"),
        "{dout}"
    );
    let rec_scoped_bad = common::canonical_test_artifact(&repo, "evidence/f01-scoped.verify");
    let (vs, vs_out, vs_err) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r,
        "--verify-cmd",
        "echo ok",
        "--receipt-path",
        &rec_scoped_bad,
        "--scope",
        "scoped",
        "--relevant-paths",
        "agents/b3-reviewer.md",
    ]);
    assert_eq!(vs, 0, "{vs_out}\n{vs_err}");
    let (vcs, vcs_out, _) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r,
        "--receipt-path",
        &rec_scoped_bad,
        "--expected-cmd",
        "echo ok",
        "--expected-scope",
        "full",
        "--relevant-paths",
        "ALL",
    ]);
    assert_ne!(vcs, 0, "expected full scope gate rejection: {vcs_out}");
    assert!(
        vcs_out.contains("VERIFY_MISMATCH") || vcs_out.contains("VERIFY_SCOPE_MISMATCH"),
        "{vcs_out}"
    );

    let rec_full_ok = common::canonical_test_artifact(&repo, "evidence/f01-full.verify");
    let (vf, vf_out, vf_err) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r,
        "--verify-cmd",
        "echo ok",
        "--receipt-path",
        &rec_full_ok,
        "--scope",
        "full",
    ]);
    assert_eq!(vf, 0, "{vf_out}\n{vf_err}");
    let (vcf, vcf_out, vcf_err) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r,
        "--receipt-path",
        &rec_full_ok,
        "--expected-cmd",
        "echo ok",
        "--expected-scope",
        "full",
        "--relevant-paths",
        "ALL",
    ]);
    assert_eq!(vcf, 0, "{vcf_out}\n{vcf_err}");

    // F02: Scoped verify-run on src/mod_x.rs detects nested .b3/hooks/**, nested
    // .github/workflows/**/*.yml, and gitignored .b3/config.toml across untracked/staged/unstaged/tracked.
    let mut rec_idx = 0usize;
    let run_scoped = |rec_idx: &mut usize, reuse: Option<&str>| -> (i32, String) {
        *rec_idx += 1;
        let rec = common::canonical_test_artifact(&repo, &format!("evidence/f02-{rec_idx}.verify"));
        let mut args = vec![
            "guard",
            "verify-run",
            "--repo-root",
            r,
            "--verify-cmd",
            "echo scoped-ok",
            "--receipt-path",
            &rec,
            "--scope",
            "scoped",
            "--relevant-paths",
            "src/mod_x.rs",
        ];
        if let Some(prev) = reuse {
            args.extend(["--reuse-from", prev]);
        }
        let (c, out, err) = run_b3(&args);
        assert_eq!(c, 0, "{out}\n{err}");
        (c, format!("{rec}\n{out}"))
    };
    let check_scoped = |rec_path: &str| -> (i32, String) {
        let (c, out, err) = run_b3(&[
            "guard",
            "verify-check",
            "--repo-root",
            r,
            "--receipt-path",
            rec_path,
            "--expected-cmd",
            "echo scoped-ok",
            "--expected-scope",
            "scoped",
            "--relevant-paths",
            "src/mod_x.rs",
        ]);
        (c, format!("{out}\n{err}"))
    };

    let (_, r1_full) = run_scoped(&mut rec_idx, None);
    let rec1 = r1_full.lines().next().unwrap().to_string();
    let (_, r2_full) = run_scoped(&mut rec_idx, Some(&rec1));
    assert!(r2_full.contains("VERIFY_REUSED:"), "{r2_full}");

    // (a) Untracked -> staged -> unstaged -> tracked nested .b3/hooks/sub/pre-push invalidates scoped receipt.
    fs::create_dir_all(repo.join(".b3/hooks/sub")).unwrap();
    fs::write(repo.join(".b3/hooks/sub/pre-push"), "#!/bin/sh\nexit 0\n").unwrap();
    let (cu, out_u) = check_scoped(&rec1);
    assert_ne!(
        cu, 0,
        "untracked nested .b3/hooks must invalidate scoped receipt: {out_u}"
    );

    git_in(&repo, &["add", ".b3/hooks/sub/pre-push"]);
    let (_, r3_full) = run_scoped(&mut rec_idx, None);
    let rec3 = r3_full.lines().next().unwrap().to_string();
    fs::write(repo.join(".b3/hooks/sub/pre-push"), "#!/bin/sh\nexit 1\n").unwrap();
    let (cus, out_us) = check_scoped(&rec3);
    assert_ne!(
        cus, 0,
        "unstaged edit over staged nested .b3/hooks must invalidate: {out_us}"
    );

    git_in(&repo, &["add", ".b3/hooks/sub/pre-push"]);
    git_in(&repo, &["commit", "-m", "commit nested hook"]);
    let (_, r4_full) = run_scoped(&mut rec_idx, None);
    let rec4 = r4_full.lines().next().unwrap().to_string();
    fs::write(repo.join(".b3/hooks/sub/pre-push"), "#!/bin/sh\nexit 2\n").unwrap();
    let (ct, out_t) = check_scoped(&rec4);
    assert_ne!(
        ct, 0,
        "tracked nested .b3/hooks edit must invalidate: {out_t}"
    );

    // (b) Nested .github/workflows/sub/ci.yml invalidates a fresh scoped receipt.
    let (_, r4b_full) = run_scoped(&mut rec_idx, None);
    let rec4b = r4b_full.lines().next().unwrap().to_string();
    let (cwf_pre, out_wf_pre) = check_scoped(&rec4b);
    assert_eq!(
        cwf_pre, 0,
        "fresh scoped receipt after hook edit must be valid before workflow change: {out_wf_pre}"
    );
    assert!(
        out_wf_pre.contains("VERIFY_VALID:"),
        "expected VERIFY_VALID before workflow change: {out_wf_pre}"
    );
    fs::create_dir_all(repo.join(".github/workflows/sub")).unwrap();
    fs::write(repo.join(".github/workflows/sub/ci.yml"), "name: nested\n").unwrap();
    let (cwf, out_wf) = check_scoped(&rec4b);
    assert_ne!(cwf, 0, "nested workflow file must invalidate: {out_wf}");
    assert!(
        out_wf.contains("VERIFY_STALE:"),
        "expected VERIFY_STALE after workflow change: {out_wf}"
    );

    // (c) Gitignored .b3/config.toml creation, reuse when unchanged, edit, deletion, without leaking secrets.
    let (_, r5_full) = run_scoped(&mut rec_idx, None);
    let rec5 = r5_full.lines().next().unwrap().to_string();
    let private_secret = "[review]\nbugbot = \"required\"\n# private_token_should_never_leak\n";
    fs::write(repo.join(".b3/config.toml"), private_secret).unwrap();
    let (cc1, out_cc1) = check_scoped(&rec5);
    assert_ne!(
        cc1, 0,
        "creating ignored .b3/config.toml must invalidate: {out_cc1}"
    );

    let (_, r6_full) = run_scoped(&mut rec_idx, Some(&rec5));
    let rec6 = r6_full.lines().next().unwrap().to_string();
    assert!(
        !r6_full.contains("VERIFY_REUSED:"),
        "must not reuse after ignored config change: {r6_full}"
    );
    let (_, r7_full) = run_scoped(&mut rec_idx, Some(&rec6));
    assert!(
        r7_full.contains("VERIFY_REUSED:"),
        "unchanged ignored .b3/config.toml should reuse: {r7_full}"
    );
    let rec_body = fs::read_to_string(&rec6).unwrap();
    assert!(
        !out_cc1.contains("private_token_should_never_leak")
            && !r7_full.contains("private_token_should_never_leak")
            && !rec_body.contains("private_token_should_never_leak"),
        "private ignored config contents must never leak"
    );

    fs::write(repo.join(".b3/config.toml"), "[review]\nbugbot = \"off\"\n").unwrap();
    let (cc2, out_cc2) = check_scoped(&rec6);
    assert_ne!(
        cc2, 0,
        "editing ignored .b3/config.toml must invalidate: {out_cc2}"
    );

    let (_, r8_full) = run_scoped(&mut rec_idx, None);
    let rec8 = r8_full.lines().next().unwrap().to_string();
    fs::remove_file(repo.join(".b3/config.toml")).unwrap();
    let (cc3, out_cc3) = check_scoped(&rec8);
    assert_ne!(
        cc3, 0,
        "deleting ignored .b3/config.toml must invalidate: {out_cc3}"
    );

    // (d) R001 regression: clean committed tree + gitignored .b3/config.toml passes
    // verify-check --target-commit-sha <HEAD> for both scoped and full receipts,
    // and fails VERIFY_STALE once .b3/config.toml changes.
    git_in(&repo, &["add", "-A"]);
    git_in(&repo, &["commit", "-m", "clean before r001"]);
    let r001_head = String::from_utf8_lossy(
        &std::process::Command::new("git")
            .args(["-C", r, "rev-parse", "HEAD"])
            .output()
            .unwrap()
            .stdout,
    )
    .trim()
    .to_string();
    fs::write(repo.join(".b3/config.toml"), "[review]\nbugbot = \"off\"\n").unwrap();
    let (_, r9_full) = run_scoped(&mut rec_idx, None);
    let rec9_scoped = r9_full.lines().next().unwrap().to_string();
    let rec9_full = common::canonical_test_artifact(&repo, "evidence/f02-r001-full.verify");
    let (rf9, out_rf9, err_rf9) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r,
        "--verify-cmd",
        "echo full-ok",
        "--receipt-path",
        &rec9_full,
        "--scope",
        "full",
    ]);
    assert_eq!(rf9, 0, "{out_rf9}\n{err_rf9}");
    for (rcpt, cmd, scope, paths) in [
        (&rec9_scoped, "echo scoped-ok", "scoped", "src/mod_x.rs"),
        (&rec9_full, "echo full-ok", "full", "ALL"),
    ] {
        let (ok_c, ok_out, ok_err) = run_b3(&[
            "guard",
            "verify-check",
            "--repo-root",
            r,
            "--receipt-path",
            rcpt,
            "--expected-cmd",
            cmd,
            "--expected-scope",
            scope,
            "--relevant-paths",
            paths,
            "--target-commit-sha",
            &r001_head,
        ]);
        assert_eq!(
            ok_c, 0,
            "target-commit verify-check must pass with unchanged ignored config: {ok_out}\n{ok_err}"
        );
    }
    fs::write(
        repo.join(".b3/config.toml"),
        "[review]\nbugbot = \"required\"\n",
    )
    .unwrap();
    for (rcpt, cmd, scope, paths) in [
        (&rec9_scoped, "echo scoped-ok", "scoped", "src/mod_x.rs"),
        (&rec9_full, "echo full-ok", "full", "ALL"),
    ] {
        let (st_c, st_out, _) = run_b3(&[
            "guard",
            "verify-check",
            "--repo-root",
            r,
            "--receipt-path",
            rcpt,
            "--expected-cmd",
            cmd,
            "--expected-scope",
            scope,
            "--relevant-paths",
            paths,
            "--target-commit-sha",
            &r001_head,
        ]);
        assert_ne!(
            st_c, 0,
            "target-commit verify-check must stale after ignored config edit: {st_out}"
        );
    }
    let _ = base;
}

#[test]
fn v299_verification_tiers_preserve_scope_and_equivalent_execution() {
    let root = repo_root();
    let contract =
        fs::read_to_string(root.join("workflows/references/static-analysis.md")).unwrap();
    let skill = fs::read_to_string(root.join("skills/engineering/verification/SKILL.md")).unwrap();
    for tier in [
        "| L1 Development |",
        "| L2 Task completion |",
        "| L3 Wave integration |",
        "| L4 Final candidate |",
        "| L5 Post-merge |",
    ] {
        assert!(contract.contains(tier), "missing lifecycle tier: {tier}");
    }
    for invariant in [
        "not new native receipt scopes",
        "unproved closure requires FULL",
        "never certifies a FULL gate",
        "one equivalent full execution",
        "actual full execution evidence and receipt",
        "distinct platform, architecture, toolchain, environment or required-case obligations",
    ] {
        assert!(
            contract.contains(invariant),
            "missing tier acceptance invariant: {invariant}"
        );
    }
    assert!(skill.contains("L1-L5 lifecycle tiers"));

    // These probes exercise native scope and receipt semantics in a disposable
    // repository; echo commands are synthetic evidence, not product test suites.
    let tmp = TempDirGuard::new("v299-verification-tiers");
    let repo = tmp.path.join("repo");
    init_git_repo(&repo);
    let seed = commit_file(
        &repo,
        "src/feature/value.ts",
        "export const value = 1;\n",
        "seed local behavior",
    );
    let r = repo.to_str().unwrap();
    let local = commit_file(
        &repo,
        "src/feature/value.ts",
        "export const value = 2;\n",
        "small local behavior",
    );
    let (rc, out, err) = run_b3(&["guard", "diff-scope", "--repo-root", r, "--base-sha", &seed]);
    assert_eq!(rc, 0, "{out}\n{err}");
    assert!(
        out.contains("recommended_verify_scope=scoped")
            && out.contains("verify_scope_reason=localized_scope"),
        "{out}"
    );

    let scoped = common::canonical_test_artifact(&repo, "evidence/tier-local.verify");
    let (rc, out, err) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r,
        "--verify-cmd",
        "echo v299-local-proof",
        "--receipt-path",
        &scoped,
        "--scope",
        "scoped",
        "--relevant-paths",
        "src/feature/value.ts",
    ]);
    assert_eq!(rc, 0, "{out}\n{err}");
    assert!(out.contains("VERIFY_PASS:"), "{out}");
    let (rc, out, err) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r,
        "--receipt-path",
        &scoped,
        "--expected-scope",
        "full",
        "--relevant-paths",
        "ALL",
    ]);
    assert_ne!(rc, 0, "scoped probe certified full: {out}\n{err}");
    assert!(
        out.contains("VERIFY_MISMATCH") || out.contains("VERIFY_SCOPE_MISMATCH"),
        "{out}\n{err}"
    );

    commit_file(
        &repo,
        "src/contracts/value.ts",
        "export interface Value { amount: number; }\n",
        "shared contract",
    );
    let (rc, out, err) = run_b3(&[
        "guard",
        "diff-scope",
        "--repo-root",
        r,
        "--base-sha",
        &local,
    ]);
    assert_eq!(rc, 0, "{out}\n{err}");
    assert!(
        out.contains("recommended_verify_scope=full")
            && out.contains("verify_scope_reason=shared_contract_change"),
        "{out}"
    );

    // Model the same completed full execution obligation twice, then a changed
    // command. Existing native reuse must avoid the equivalent second execution
    // and must execute the distinct obligation. This is not concurrent ownership.
    let full = common::canonical_test_artifact(&repo, "evidence/tier-full.verify");
    let reused = common::canonical_test_artifact(&repo, "evidence/tier-reused.verify");
    let distinct = common::canonical_test_artifact(&repo, "evidence/tier-distinct.verify");
    let full_cmd = "echo v299-full-proof";
    for (dest, cmd, reuse, marker) in [
        (&full, full_cmd, None, "VERIFY_PASS:"),
        (&reused, full_cmd, Some(&full), "VERIFY_REUSED:"),
        (
            &distinct,
            "echo v299-distinct-proof",
            Some(&full),
            "VERIFY_PASS:",
        ),
    ] {
        let mut args = vec![
            "guard",
            "verify-run",
            "--repo-root",
            r,
            "--verify-cmd",
            cmd,
            "--receipt-path",
            dest.as_str(),
            "--scope",
            "full",
        ];
        if let Some(source) = reuse {
            args.extend(["--reuse-from", source.as_str()]);
        }
        let (rc, out, err) = run_b3(&args);
        assert_eq!(rc, 0, "{out}\n{err}");
        assert!(out.contains(marker), "{out}\n{err}");
        if marker == "VERIFY_PASS:" {
            assert!(!out.contains("VERIFY_REUSED:"), "{out}");
        }
    }
    let (rc, out, err) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r,
        "--receipt-path",
        &reused,
        "--expected-cmd",
        full_cmd,
        "--expected-scope",
        "full",
        "--relevant-paths",
        "ALL",
    ]);
    assert_eq!(rc, 0, "{out}\n{err}");
    assert!(out.contains("VERIFY_VALID:"), "{out}");
}

#[test]
fn v2911_r09_t032_verification_reuse_controls_and_negative_proofs() {
    // T032 / R09: deterministic end-to-end reuse & invalidation coverage closing:
    // (1) unchanged-input reuse, (2) changed test input with unchanged prod source,
    // (3) dependency manifest/lockfile invalidation, (4) single nonexistent --reuse-from,
    // (5) same-tier partial path subset refusal, and (6) TIMEOUT receipt reuse refusal.
    let tmp = TempDirGuard::new("v2911-r09-t032");
    let repo = tmp.path.join("repo");
    init_git_repo(&repo);
    for (rel, body) in [
        (
            "Cargo.toml",
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n",
        ),
        ("Cargo.lock", "# lock v1\n"),
        ("src/a.rs", "pub fn a() -> i32 { 1 }\n"),
        ("src/b.rs", "pub fn b() -> i32 { 2 }\n"),
        (
            "tests/widget_test.rs",
            "#[test] fn ok() { assert_eq!(1, 1); }\n",
        ),
    ] {
        commit_file(&repo, rel, body, &format!("seed {rel}"));
    }
    let r = repo.to_str().unwrap();
    let base_rec = common::canonical_test_artifact(&repo, "evidence/t032-base.verify");
    let reuse_ok = common::canonical_test_artifact(&repo, "evidence/t032-reuse-ok.verify");
    let partial_rec = common::canonical_test_artifact(&repo, "evidence/t032-partial.verify");
    let test_chg = common::canonical_test_artifact(&repo, "evidence/t032-test-chg.verify");
    let dep_chg = common::canonical_test_artifact(&repo, "evidence/t032-dep-chg.verify");
    let miss_rec = common::canonical_test_artifact(&repo, "evidence/t032-missing.verify");
    let missing_src = common::canonical_test_artifact(&repo, "evidence/does-not-exist.verify");
    let timeout_src = common::canonical_test_artifact(&repo, "evidence/t032-timeout.verify");
    let timeout_dest = common::canonical_test_artifact(&repo, "evidence/t032-timeout-dest.verify");
    let cmd = "echo t032-ok";

    // 1. Fresh scoped receipt covering src/a.rs + tests/widget_test.rs -> PASS
    let (rc, out, err) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r,
        "--verify-cmd",
        cmd,
        "--receipt-path",
        &base_rec,
        "--scope",
        "scoped",
        "--relevant-paths",
        "src/a.rs,tests/widget_test.rs",
    ]);
    assert_eq!(rc, 0, "{out}\n{err}");
    assert!(
        out.contains("VERIFY_PASS:") && !out.contains("VERIFY_REUSED:"),
        "{out}"
    );

    // 2. Unchanged inputs -> legitimate VERIFY_REUSED
    let (rc, out, err) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r,
        "--verify-cmd",
        cmd,
        "--receipt-path",
        &reuse_ok,
        "--scope",
        "scoped",
        "--relevant-paths",
        "src/a.rs,tests/widget_test.rs",
        "--reuse-from",
        &base_rec,
    ]);
    assert_eq!(rc, 0, "{out}\n{err}");
    assert!(
        out.contains("VERIFY_REUSED:"),
        "unchanged inputs must reuse: {out}"
    );

    // 3. Partial coverage (same tier: requesting src/a.rs,src/b.rs against src/a.rs,tests/widget_test.rs) -> declines reuse
    let (rc, out, err) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r,
        "--verify-cmd",
        cmd,
        "--receipt-path",
        &partial_rec,
        "--scope",
        "scoped",
        "--relevant-paths",
        "src/a.rs,src/b.rs",
        "--reuse-from",
        &base_rec,
    ]);
    assert_eq!(rc, 0, "{out}\n{err}");
    assert!(
        out.contains("VERIFY_PASS:") && !out.contains("VERIFY_REUSED:"),
        "partial path coverage must decline reuse and execute fresh: {out}"
    );

    // 4. Single nonexistent --reuse-from receipt -> declines reuse cleanly and runs fresh
    let (rc, out, err) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r,
        "--verify-cmd",
        cmd,
        "--receipt-path",
        &miss_rec,
        "--scope",
        "scoped",
        "--relevant-paths",
        "src/a.rs,tests/widget_test.rs",
        "--reuse-from",
        &missing_src,
    ]);
    assert_eq!(rc, 0, "{out}\n{err}");
    assert!(
        out.contains("VERIFY_PASS:") && !out.contains("VERIFY_REUSED:"),
        "missing source receipt must not reuse: {out}"
    );

    // 5. Changed test input alone (prod src/a.rs untouched) -> declines reuse and re-executes
    fs::write(
        repo.join("tests/widget_test.rs"),
        "#[test] fn ok() { assert_eq!(2, 2); }\n",
    )
    .unwrap();
    let (rc, out, err) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r,
        "--verify-cmd",
        cmd,
        "--receipt-path",
        &test_chg,
        "--scope",
        "scoped",
        "--relevant-paths",
        "src/a.rs,tests/widget_test.rs",
        "--reuse-from",
        &base_rec,
    ]);
    assert_eq!(rc, 0, "{out}\n{err}");
    assert!(
        out.contains("VERIFY_PASS:") && !out.contains("VERIFY_REUSED:"),
        "changed test file must invalidate reuse: {out}"
    );

    // 6. Dependency lockfile change (Cargo.lock mutated while src/a.rs & tests/widget_test.rs unchanged since test_chg) -> declines reuse
    fs::write(repo.join("Cargo.lock"), "# lock v2\n").unwrap();
    let (rc, out, err) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r,
        "--verify-cmd",
        cmd,
        "--receipt-path",
        &dep_chg,
        "--scope",
        "scoped",
        "--relevant-paths",
        "src/a.rs,tests/widget_test.rs",
        "--reuse-from",
        &test_chg,
    ]);
    assert_eq!(rc, 0, "{out}\n{err}");
    assert!(
        out.contains("VERIFY_PASS:") && !out.contains("VERIFY_REUSED:"),
        "Cargo.lock dependency mutation must invalidate reuse: {out}"
    );

    // 7. Interrupted / TIMEOUT receipt cannot be reused by --reuse-from
    let timeout_cmd = if cfg!(windows) {
        "Start-Sleep -Seconds 5"
    } else {
        "sleep 5"
    };
    let (rc_to, out_to, err_to) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r,
        "--verify-cmd",
        timeout_cmd,
        "--receipt-path",
        &timeout_src,
        "--scope",
        "scoped",
        "--relevant-paths",
        "src/a.rs",
        "--timeout-ms",
        "250",
    ]);
    assert_ne!(rc_to, 0, "expected timeout non-zero: {out_to}\n{err_to}");
    let raw_to = fs::read_to_string(&timeout_src).unwrap();
    assert!(raw_to.contains("status=TIMEOUT\n"), "{raw_to}");

    let (rc_chk, out_chk, err_chk) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r,
        "--receipt-path",
        &timeout_src,
        "--expected-cmd",
        timeout_cmd,
        "--expected-scope",
        "scoped",
        "--relevant-paths",
        "src/a.rs",
    ]);
    assert_ne!(
        rc_chk, 0,
        "TIMEOUT receipt must fail verify-check: {out_chk}\n{err_chk}"
    );

    let (rc_re, out_re, err_re) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r,
        "--verify-cmd",
        timeout_cmd,
        "--receipt-path",
        &timeout_dest,
        "--scope",
        "scoped",
        "--relevant-paths",
        "src/a.rs",
        "--timeout-ms",
        "250",
        "--reuse-from",
        &timeout_src,
    ]);
    assert_ne!(
        rc_re, 0,
        "TIMEOUT receipt must never supply reuse for identical command: {out_re}\n{err_re}"
    );
    assert!(
        !out_re.contains("VERIFY_REUSED:"),
        "TIMEOUT receipt must never emit VERIFY_REUSED: {out_re}"
    );
}
