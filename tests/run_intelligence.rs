//! End-to-end regression tests for native run intelligence (`b3 guard run-dispatch`,
//! `b3 guard run-check`, `b3 guard check-worktree --health`, and `b3 hook run` protection).

mod common;

#[path = "reliability/sequence_model.rs"]
mod v293_sequence_model;

use b3::json::{parse_json, JsonValue};
use common::{
    clone_seeded_git_repo, create_dir_link, git_in, run_b3_env, run_b3_env_combined, write_lf,
    TempDirGuard,
};
use std::fs;
use std::path::{Path, PathBuf};

struct RunHarness {
    tmp: TempDirGuard,
    repo: PathBuf,
    state_dir: PathBuf,
    namespace: String,
    run_id: String,
    run_dir: PathBuf,
}

impl RunHarness {
    fn new(prefix: &str, namespace: &str) -> Self {
        let tmp = TempDirGuard::new(prefix);
        let repo = tmp.path.join("repo");
        clone_seeded_git_repo(&repo);
        let state_dir = tmp.path.join("state");
        fs::create_dir_all(&state_dir).expect("create state_dir");
        let (run_id, run_dir) = Self::create_run(&repo, &state_dir, namespace, "run");
        Self {
            tmp,
            repo,
            state_dir,
            namespace: namespace.to_string(),
            run_id,
            run_dir,
        }
    }

    fn create_run(repo: &Path, state_dir: &Path, ns: &str, slug: &str) -> (String, PathBuf) {
        let r_str = repo.to_string_lossy().into_owned();
        let sd_str = state_dir.to_string_lossy().into_owned();
        let envs = [("B3_STATE_DIR", sd_str.as_str())];
        let (nc, nout, nerr) = run_b3_env(
            &[
                "guard",
                "new-run",
                "--repo-root",
                &r_str,
                "--slug",
                slug,
                "--namespace",
                ns,
            ],
            None,
            &envs,
            &[],
        );
        assert_eq!(nc, 0, "new-run failed: {nout}\n{nerr}");
        let run_id = nout.trim().to_string();
        let (rc, rout, rerr) = run_b3_env(
            &[
                "guard",
                "resolve-run",
                "--repo-root",
                &r_str,
                "--run-id",
                &run_id,
                "--namespace",
                ns,
            ],
            None,
            &envs,
            &[],
        );
        assert_eq!(rc, 0, "resolve-run failed: {rout}\n{rerr}");
        (run_id, PathBuf::from(rout.trim()))
    }

    fn b3_home_str() -> String {
        common::repo_root().to_string_lossy().into_owned()
    }

    fn common_dir_for(repo: &Path) -> String {
        let raw = git_in(repo, &["rev-parse", "--git-common-dir"]);
        let p = Path::new(raw.trim());
        let abs = if p.is_absolute() {
            p.to_path_buf()
        } else {
            repo.join(p)
        };
        let canon = fs::canonicalize(&abs).unwrap_or(abs);
        let s = canon.to_string_lossy();
        s.strip_prefix(r"\\?\").unwrap_or(&s).replace('\\', "/")
    }

    fn branch_for(repo: &Path) -> String {
        git_in(repo, &["symbolic-ref", "--short", "-q", "HEAD"])
    }

    fn b3(&self, args: &[&str]) -> (i32, String, String) {
        let sd_str = self.state_dir.to_string_lossy().into_owned();
        let bh_str = Self::b3_home_str();
        run_b3_env_combined(
            args,
            None,
            &[("B3_STATE_DIR", sd_str.as_str()), ("B3_HOME", &bh_str)],
            &[],
        )
    }

    fn b3_with_env(
        &self,
        args: &[&str],
        extra_env: &[(&str, &str)],
        remove_keys: &[&str],
    ) -> (i32, String, String) {
        let sd_str = self.state_dir.to_string_lossy().into_owned();
        let mut envs = vec![("B3_STATE_DIR", sd_str.as_str())];
        envs.extend_from_slice(extra_env);
        run_b3_env_combined(args, None, &envs, remove_keys)
    }

    fn run_resume(&self, extra: &[&str]) -> (i32, String, String) {
        let rr = self.repo_str();
        let no_personal = self.tmp.path.join("no-personal.toml");
        let no_personal_str = no_personal.to_string_lossy().into_owned();
        let bh_str = Self::b3_home_str();
        let mut args = vec![
            "guard",
            "run-check",
            "--repo-root",
            &rr,
            "--namespace",
            &self.namespace,
            "--resume-packet",
        ];
        args.extend_from_slice(extra);
        self.b3_with_env(
            &args,
            &[
                ("B3_HOME", bh_str.as_str()),
                ("B3_CONFIG_PERSONAL", no_personal_str.as_str()),
            ],
            &["B3_CONTEXT_MODE"],
        )
    }

    fn progress_header(&self, base_sha: &str, plan_version: &str) -> String {
        progress_header_full(
            &self.run_id,
            &self.repo_str(),
            &Self::common_dir_for(&self.repo),
            &Self::b3_home_str(),
            &Self::branch_for(&self.repo),
            "test-plan",
            base_sha,
            plan_version,
            false,
        )
    }

    fn research_progress_header(&self, base_sha: &str, plan_version: &str) -> String {
        progress_header_full(
            &self.run_id,
            &self.repo_str(),
            &Self::common_dir_for(&self.repo),
            &Self::b3_home_str(),
            &Self::branch_for(&self.repo),
            "test-plan",
            base_sha,
            plan_version,
            true,
        )
    }

    fn repo_str(&self) -> String {
        self.repo.to_string_lossy().into_owned()
    }

    fn head_sha(&self) -> String {
        git_in(&self.repo, &["rev-parse", "HEAD"])
    }

    fn commit_file(&self, rel: &str, content: &str, msg: &str) -> String {
        Self::commit_file_in(&self.repo, rel, content, msg)
    }

    fn commit_file_in(wt: &Path, rel: &str, content: &str, msg: &str) -> String {
        write_lf(&wt.join(rel), content);
        git_in(wt, &["add", rel]);
        git_in(wt, &["commit", "-qm", msg]);
        git_in(wt, &["rev-parse", "HEAD"])
    }

    fn plan_path(&self) -> PathBuf {
        let name = if self.namespace == "research-ship" {
            "research-plan.md"
        } else {
            "master-plan.md"
        };
        self.run_dir.join(name)
    }

    fn write_plan(&self, md: &str) {
        write_lf(&self.plan_path(), md);
    }

    fn write_evidence_index(&self, md: &str) {
        write_lf(&self.run_dir.join("evidence-index.md"), md);
    }

    fn write_progress(&self, md: &str) {
        write_lf(&self.run_dir.join("progress.md"), md);
    }

    fn receipt_path(&self, task_id: &str) -> String {
        format!(
            "{}/evidence/{task_id}.verify",
            self.run_dir.to_string_lossy().replace('\\', "/")
        )
    }

    fn task_fp(&self, task_id: &str) -> String {
        self.plan_fp_for(&self.plan_path(), None, task_id)
    }

    fn plan_fp_for(&self, plan_path: &Path, ev_path: Option<&Path>, task_id: &str) -> String {
        let r = self.repo_str();
        let p = plan_path.to_string_lossy().into_owned();
        let mut args = vec!["guard", "plan-check", "--repo-root", &r, "--plan-path", &p];
        let ev_str;
        if let Some(ev) = ev_path {
            ev_str = ev.to_string_lossy().into_owned();
            args.push("--evidence-index");
            args.push(&ev_str);
        }
        let (c, out, err) = self.b3(&args);
        assert_eq!(c, 0, "plan-check failed: {out}\n{err}");
        let prefix = format!("task|{task_id}|fp=");
        for line in out.lines() {
            if let Some(rest) = line.strip_prefix(&prefix) {
                if let Some(fp) = rest.split('|').next() {
                    return fp.to_string();
                }
            }
        }
        panic!("missing fp for {task_id} in plan-check output:\n{out}");
    }

    fn verify_task(
        &self,
        wt: &Path,
        task_id: &str,
        cmd: &str,
        relevant_paths: &str,
    ) -> (i32, String, String) {
        let wt_str = wt.to_string_lossy().into_owned();
        let rcpt = self.receipt_path(task_id);
        self.b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            &wt_str,
            "--task-id",
            task_id,
            "--verify-cmd",
            cmd,
            "--receipt-path",
            &rcpt,
            "--relevant-paths",
            relevant_paths,
        ])
    }

    fn run_check_extra(&self, repo_dir: &Path, extra: &[&str]) -> (i32, String, String) {
        let r = repo_dir.to_string_lossy().into_owned();
        let mut args = vec![
            "guard",
            "run-check",
            "--repo-root",
            &r,
            "--namespace",
            &self.namespace,
        ];
        args.extend_from_slice(extra);
        self.b3(&args)
    }

    fn run_check_json(&self, extra: &[&str]) -> (i32, JsonValue, String) {
        let mut args = Vec::with_capacity(extra.len() + 2);
        args.extend_from_slice(extra);
        args.push("--format");
        args.push("json");
        let (code, out, err) = self.run_check_extra(&self.repo, &args);
        let parsed = parse_json(&out).unwrap_or_else(|e| {
            panic!("invalid JSON from run-check ({e}):\nOUT:\n{out}\nERR:\n{err}")
        });
        (code, parsed, out)
    }

    fn run_check_isolated_json(&self, extra: &[&str]) -> (i32, JsonValue, String) {
        let rr = self.repo_str();
        let no_personal = self.tmp.path.join("no-personal.toml");
        let no_personal_str = no_personal.to_string_lossy().into_owned();
        let bh_str = Self::b3_home_str();
        let mut args = vec![
            "guard",
            "run-check",
            "--repo-root",
            &rr,
            "--namespace",
            &self.namespace,
        ];
        args.extend_from_slice(extra);
        args.push("--format");
        args.push("json");
        let (code, out, err) = self.b3_with_env(
            &args,
            &[
                ("B3_HOME", bh_str.as_str()),
                ("B3_CONFIG_PERSONAL", no_personal_str.as_str()),
            ],
            &["B3_CONTEXT_MODE"],
        );
        let parsed = parse_json(&out).unwrap_or_else(|e| {
            panic!("invalid JSON from run-check ({e}):\nOUT:\n{out}\nERR:\n{err}")
        });
        (code, parsed, format!("{out}\n{err}"))
    }

    #[allow(clippy::too_many_arguments)]
    fn dispatch_record(
        &self,
        task_id: &str,
        agent_id: &str,
        version: &str,
        fp: &str,
        mode: &str,
        worker_root: &Path,
        write_paths: &str,
        read_paths: &str,
    ) -> (i32, String, String) {
        let r = self.repo_str();
        let wr = worker_root.to_string_lossy().into_owned();
        let mut args = vec![
            "guard",
            "run-dispatch",
            "--repo-root",
            &r,
            "--namespace",
            &self.namespace,
            "--run-id",
            &self.run_id,
            "--action",
            "record",
            "--task-id",
            task_id,
            "--agent-id",
            agent_id,
            "--plan-version",
            version,
            "--fingerprint",
            fp,
            "--mode",
            mode,
            "--worker-root",
            &wr,
        ];
        if !write_paths.is_empty() {
            args.push("--write-paths");
            args.push(write_paths);
        }
        if !read_paths.is_empty() {
            args.push("--read-paths");
            args.push(read_paths);
        }
        self.b3(&args)
    }

    fn dispatch_exit(
        &self,
        task_id: &str,
        agent_id: &str,
        confirmed: bool,
        outcome: &str,
    ) -> (i32, String, String) {
        self.dispatch_exit_with_reads(task_id, agent_id, confirmed, outcome, "")
    }

    fn dispatch_exit_with_reads(
        &self,
        task_id: &str,
        agent_id: &str,
        confirmed: bool,
        outcome: &str,
        reads: &str,
    ) -> (i32, String, String) {
        let r = self.repo_str();
        let mut args = vec![
            "guard",
            "run-dispatch",
            "--repo-root",
            &r,
            "--namespace",
            &self.namespace,
            "--run-id",
            &self.run_id,
            "--action",
            "exit",
            "--task-id",
            task_id,
            "--agent-id",
            agent_id,
        ];
        if confirmed {
            args.push("--host-confirmed");
        }
        if !outcome.is_empty() {
            args.extend(["--outcome", outcome]);
        }
        if !reads.is_empty() {
            args.extend(["--read-paths", reads]);
        }
        self.b3(&args)
    }

    fn dispatch_shared(
        &self,
        task_id: &str,
        agent_id: &str,
        version: &str,
        fp: &str,
        write_paths: &str,
    ) -> (i32, String, String) {
        self.dispatch_record(
            task_id,
            agent_id,
            version,
            fp,
            "SHARED_DISJOINT_WRITES",
            &self.repo,
            write_paths,
            "",
        )
    }

    fn dispatch_with_stage(
        &self,
        task_id: &str,
        agent_id: &str,
        version: &str,
        fp: &str,
        stage: &str,
        write_paths: &str,
    ) -> (i32, String, String) {
        let r = self.repo_str();
        self.b3(&[
            "guard",
            "run-dispatch",
            "--repo-root",
            &r,
            "--namespace",
            &self.namespace,
            "--run-id",
            &self.run_id,
            "--action",
            "record",
            "--task-id",
            task_id,
            "--agent-id",
            agent_id,
            "--plan-version",
            version,
            "--fingerprint",
            fp,
            "--stage",
            stage,
            "--mode",
            "SHARED_DISJOINT_WRITES",
            "--worker-root",
            &r,
            "--write-paths",
            write_paths,
        ])
    }

    fn write_manifest(&self, name: &str, source_paths: &str) -> String {
        let r = self.repo_str();
        let mp = format!(
            "{}/evidence/{name}.manifest",
            self.run_dir.to_string_lossy().replace('\\', "/")
        );
        let (c, o, e) = self.b3(&[
            "guard",
            "evidence-check",
            "--repo-root",
            &r,
            "--source-paths",
            source_paths,
            "--manifest-path",
            &mp,
            "--write-manifest",
        ]);
        assert_eq!(c, 0, "write_manifest failed: {o}\n{e}");
        mp
    }

    fn add_worktree(&self, leaf: &str, branch: &str) -> PathBuf {
        let wt = self.tmp.path.join(leaf);
        git_in(
            &self.repo,
            &["worktree", "add", "-qb", branch, wt.to_str().unwrap()],
        );
        wt
    }
}

fn json_str_array(val: &JsonValue, key: &str) -> Vec<String> {
    val.get(key)
        .and_then(JsonValue::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(JsonValue::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

fn json_str(val: &JsonValue, key: &str) -> String {
    val.get(key)
        .and_then(JsonValue::as_str)
        .unwrap_or("")
        .to_string()
}

fn json_bool(val: &JsonValue, key: &str) -> Option<bool> {
    val.get(key).and_then(JsonValue::as_bool)
}

fn json_i64(val: &JsonValue, key: &str) -> Option<i64> {
    val.get(key).and_then(JsonValue::as_i64)
}

fn ship_plan(title: &str, version: &str, tasks: &[(&str, &str, &str, &str)]) -> String {
    let mut out = format!("# {title}\n- plan_id: test-plan\n- version: {version}\n\n## Tasks\n");
    for (id, deps, scope, ac) in tasks {
        out.push_str(&format!(
            "### {id}\n- depends_on: [{deps}]\n- scope: {scope}\n- acceptance_criteria:\n  - AC1: {ac}\n- verification: echo ok\n\n"
        ));
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn progress_row(
    id: &str,
    status: &str,
    mode: &str,
    wr: &str,
    base: &str,
    scope: &str,
    commit: &str,
    rcpt: &str,
    review: &str,
    integ: &str,
    fp: &str,
    agent: &str,
    dpv: &str,
    dfp: &str,
) -> String {
    format!(
        "| {id} | {status} | execution | {mode} | {wr} | {base} | {scope} | {commit} | {rcpt} | {review} | {integ} | {fp} | none | {agent} | {dpv} | {dfp} |\n"
    )
}

fn pending_row(id: &str, wr: &str, base: &str, scope: &str, fp: &str) -> String {
    progress_row(
        id,
        "pending",
        "SHARED_DISJOINT_WRITES",
        wr,
        base,
        scope,
        "none",
        "pending",
        "pending",
        "pending",
        fp,
        "none",
        "none",
        "none",
    )
}

#[allow(clippy::too_many_arguments)]
fn done_row(
    id: &str,
    wr: &str,
    base: &str,
    scope: &str,
    commit: &str,
    rcpt: &str,
    fp: &str,
    agent: &str,
) -> String {
    progress_row(
        id,
        "completed",
        "SHARED_DISJOINT_WRITES",
        wr,
        base,
        scope,
        commit,
        rcpt,
        "PASS",
        "integrated",
        fp,
        agent,
        "1",
        fp,
    )
}

fn active_row(id: &str, wr: &str, base: &str, scope: &str, fp: &str, agent: &str) -> String {
    progress_row(
        id,
        "in_progress",
        "SHARED_DISJOINT_WRITES",
        wr,
        base,
        scope,
        "none",
        "pending",
        "pending",
        "pending",
        fp,
        agent,
        "1",
        fp,
    )
}

fn evidence_index(rows: &[(&str, &str, &str)]) -> String {
    let mut out = String::from(
        "# Evidence Index\n\n## Sources\n| source_id | exact_ref_and_edition | local_path | manifest_ref | freshness_conditions |\n|---|---|---|---|---|\n",
    );
    for (sid, lp, mp) in rows {
        out.push_str(&format!("| {sid} | Local {sid} | {lp} | {mp} | sha256 |\n"));
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn progress_header_full(
    run_id: &str,
    product_root: &str,
    common_dir: &str,
    b3_home: &str,
    branch: &str,
    plan_id: &str,
    run_base_sha: &str,
    plan_version: &str,
    is_research: bool,
) -> String {
    let title = if is_research {
        "# Research Ship Progress"
    } else {
        "# Progress"
    };
    let sec = if is_research { "## Units" } else { "## Tasks" };
    format!(
        "{title}\n- run_id: {run_id}\n- mode: standard\n- b3_home: {b3_home}\n- product_root: {product_root}\n- repo_common_dir: {common_dir}\n- branch: {branch}\n- plan_id: {plan_id}\n- plan_version: {plan_version}\n- run_base_sha: {run_base_sha}\n- run_status: running\n\n{sec}\n| id | status | phase | mode | worker_root | task_base | scope | commit_shas | verification | review | integration | task_spec_fingerprint | evidence_refs | impl_agent | dispatch_plan_version | dispatch_fingerprint |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|\n"
    )
}

#[test]
fn s01_resume_multiple_commits_and_ancestry_validation() {
    let h = RunHarness::new("ri-s01", "ship");
    let base_sha = h.head_sha();

    h.write_plan(&ship_plan(
        "Resume Multi-Commit",
        "1",
        &[
            ("T001", "", "src/t1.rs", "t1 implemented"),
            ("T002", "T001@integrated", "src/t2.rs", "t2 implemented"),
            ("T003", "", "src/t3.rs", "t3 implemented"),
        ],
    ));

    let fp1 = h.task_fp("T001");
    let fp2 = h.task_fp("T002");
    let fp3 = h.task_fp("T003");

    let c1 = h.commit_file("src/t1.rs", "pub fn t1() -> i32 { 1 }\n", "feat: T001");
    let (v1c, v1o, v1e) = h.verify_task(&h.repo, "T001", "echo ok", "src/t1.rs");
    assert_eq!(v1c, 0, "{v1o}\n{v1e}");

    let c2 = h.commit_file("src/t2.rs", "pub fn t2() -> i32 { 2 }\n", "feat: T002");
    let (v2c, v2o, v2e) = h.verify_task(&h.repo, "T002", "echo ok", "src/t2.rs");
    assert_eq!(v2c, 0, "{v2o}\n{v2e}");

    let (r1, r2, wr) = (h.receipt_path("T001"), h.receipt_path("T002"), h.repo_str());
    let row_t1 = done_row("T001", &wr, &base_sha, "src/t1.rs", &c1, &r1, &fp1, "a1");
    let row_t2 = done_row("T002", &wr, &c1, "src/t2.rs", &c2, &r2, &fp2, "a2");
    let hdr = h.progress_header(&base_sha, "1");
    h.write_progress(&format!(
        "{hdr}{row_t1}{row_t2}{}",
        pending_row("T003", &wr, &c2, "src/t3.rs", &fp3)
    ));

    let (code, j, raw) = h.run_check_json(&[]);
    assert_eq!(code, 0, "expected RUN_OK:\n{raw}");
    assert_eq!(json_str(&j, "status"), "RUN_OK");
    assert_eq!(
        json_str_array(&j, "valid_completed_work"),
        vec!["T001", "T002"]
    );
    assert_eq!(json_str_array(&j, "eligible_candidates"), vec!["T003"]);
    assert!(json_str_array(&j, "stale_or_unproven_work").is_empty());

    // A legitimate independently owned side-branch run verifies the off-head commit.
    // Referencing that real receipt from the main run must still fail specifically on ancestry.
    let side = h.tmp.path.join("side-off-head");
    git_in(
        &h.repo,
        &[
            "worktree",
            "add",
            "-qb",
            "side-off-head",
            side.to_str().unwrap(),
            &base_sha,
        ],
    );
    let c_side = RunHarness::commit_file_in(
        &side,
        "src/t3.rs",
        "pub fn t3() -> i32 { 3 }\n",
        "side: T003",
    );
    let (side_id, side_run) = RunHarness::create_run(&side, &h.state_dir, "ship", "side");
    let side_root = side.to_str().unwrap();
    write_lf(
        &side_run.join("master-plan.md"),
        &ship_plan("Side fixture", "1", &[("T003", "", "src/t3.rs", "fixture")]),
    );
    write_lf(
        &side_run.join("progress.md"),
        &progress_header_full(
            &side_id,
            side_root,
            &RunHarness::common_dir_for(&side),
            &RunHarness::b3_home_str(),
            "side-off-head",
            "test-plan",
            &base_sha,
            "1",
            false,
        ),
    );
    let r3 = side_run
        .join("evidence/T003.verify")
        .to_string_lossy()
        .into_owned();
    let (v3c, v3o, v3e) = h.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        side_root,
        "--task-id",
        "T003",
        "--verify-cmd",
        "echo ok",
        "--receipt-path",
        &r3,
        "--relevant-paths",
        "src/t3.rs",
    ]);
    assert_eq!(v3c, 0, "{v3o}\n{v3e}");
    h.write_progress(&format!(
        "{hdr}{row_t1}{row_t2}{}",
        progress_row(
            "T003",
            "completed",
            "SHARED_DISJOINT_WRITES",
            &wr,
            &base_sha,
            "src/t3.rs",
            &c_side,
            &r3,
            "PASS",
            "integrated",
            &fp3,
            "a3",
            "1",
            &fp3,
        )
    ));

    let (code_na, j_na, raw_na) = h.run_check_json(&[]);
    assert_eq!(code_na, 2, "non-ancestor commit must fail:\n{raw_na}");
    assert_eq!(
        json_str_array(&j_na, "valid_completed_work"),
        vec!["T001", "T002"]
    );
    let stale_na = json_str_array(&j_na, "stale_or_unproven_work");
    assert!(
        stale_na
            .iter()
            .any(|s| s.starts_with("T003:") && s.contains("COMMIT_NOT_ANCESTOR_OF_HEAD")),
        "expected COMMIT_NOT_ANCESTOR_OF_HEAD, got {stale_na:?}"
    );

    // Duplicate commit SHA across T001 and T003 (and reversed task_base c2 -> c1 on T002) must fail.
    h.write_progress(&format!(
        "{hdr}{row_t1}{}{}",
        progress_row(
            "T002",
            "completed",
            "SHARED_DISJOINT_WRITES",
            &wr,
            &c2,
            "src/t2.rs",
            &c1,
            &r2,
            "PASS",
            "integrated",
            &fp2,
            "a2",
            "1",
            &fp2,
        ),
        progress_row(
            "T003",
            "completed",
            "SHARED_DISJOINT_WRITES",
            &wr,
            &base_sha,
            "src/t3.rs",
            &c1,
            &r3,
            "PASS",
            "integrated",
            &fp3,
            "a3",
            "1",
            &fp3,
        )
    ));

    let (code_dup, j_dup, raw_dup) = h.run_check_json(&[]);
    assert_eq!(
        code_dup, 2,
        "duplicate/reversed commit must fail:\n{raw_dup}"
    );
    assert_eq!(json_str_array(&j_dup, "valid_completed_work"), vec!["T001"]);
    let stale_dup = json_str_array(&j_dup, "stale_or_unproven_work");
    assert!(
        stale_dup
            .iter()
            .any(|s| s.starts_with("T002:") && s.contains("COMMIT_NOT_DESCENDING_TASK_BASE")),
        "expected reversed task_base rejection, got {stale_dup:?}"
    );
    assert!(
        stale_dup
            .iter()
            .any(|s| s.starts_with("T003:") && s.contains("DUPLICATE_TASK_COMMIT")),
        "expected DUPLICATE_TASK_COMMIT, got {stale_dup:?}"
    );
}

#[test]
fn s02_stale_verify_changed_contracts_and_failed_logs() {
    let h = RunHarness::new("ri-s02", "ship");
    let base_sha = h.head_sha();

    let plan_v1 = r#"# Stale & Failed Verify
- version: 1

## Tasks
### T001
- depends_on: []
- scope: src/a.rs
- acceptance_criteria:
  - AC1: a ok
- verification: echo ok

### T002
- depends_on: []
- scope: src/b.rs
- acceptance_criteria:
  - AC1: b v1
- verification: echo ok

### T003
- depends_on: []
- scope: src/c.rs
- acceptance_criteria:
  - AC1: c fail receipt
- verification: echo fail-details; exit 1
"#;
    h.write_plan(plan_v1);
    let fp1_v1 = h.task_fp("T001");
    let fp2_v1 = h.task_fp("T002");

    // Register active dispatch for T001 before verify-run so T001.verify binds attempt_id=T001#1.
    let (dc, do_out, do_err) = h.dispatch_record(
        "T001",
        "a1",
        "2",
        &fp1_v1,
        "SHARED_DISJOINT_WRITES",
        &h.repo,
        "src/a.rs",
        "",
    );
    assert_eq!(dc, 0, "{do_out}\n{do_err}");

    // T001: verify output_ready working tree, then mutate src/a.rs so receipt becomes stale.
    write_lf(&h.repo.join("src/a.rs"), "pub fn a() -> i32 { 1 }\n");
    let (v1c, v1o, v1e) = h.verify_task(&h.repo, "T001", "echo ok", "src/a.rs");
    assert_eq!(v1c, 0, "{v1o}\n{v1e}");
    write_lf(&h.repo.join("src/a.rs"), "pub fn a() -> i32 { 999 }\n");

    // T002: completed & verified at commit c2, then contract changes in v2.
    let c2 = h.commit_file("src/b.rs", "pub fn b() -> i32 { 2 }\n", "feat: T002");
    let (v2c, v2o, v2e) = h.verify_task(&h.repo, "T002", "echo ok", "src/b.rs");
    assert_eq!(v2c, 0, "{v2o}\n{v2e}");

    // T003: commit src/c.rs, then run failing verify-run (produces FAIL receipt + log).
    let c3 = h.commit_file("src/c.rs", "pub fn c() -> i32 { 3 }\n", "feat: T003");
    let (v3c, _, _) = h.verify_task(&h.repo, "T003", "echo fail-details; exit 1", "src/c.rs");
    assert_ne!(v3c, 0, "failing verify-cmd must exit non-zero");

    // Update plan to v2 changing T002 contract.
    h.write_plan(
        &plan_v1
            .replace(
                "- version: 1",
                "- version: 2\n\n## Plan changes\n- Updated T002",
            )
            .replace("- AC1: b v1", "- AC1: b v2 contract changed"),
    );

    let r1 = h.receipt_path("T001");
    let r2 = h.receipt_path("T002");
    let r3 = h.receipt_path("T003");
    let fp3 = h.task_fp("T003");
    let wr = h.repo_str();
    let progress = format!(
        "{header}| T001 | in_progress | execution | SHARED_DISJOINT_WRITES | {wr} | {base_sha} | src/a.rs | none | {r1} | pending | output_ready | {fp1} | none | a1 | 2 | {fp1} |\n| T002 | completed | execution | SHARED_DISJOINT_WRITES | {wr} | {base_sha} | src/b.rs | {c2} | {r2} | PASS | integrated | {fp2_v1} | none | a2 | 1 | {fp2_v1} |\n| T003 | completed | execution | SHARED_DISJOINT_WRITES | {wr} | {base_sha} | src/c.rs | {c3} | {r3} | PASS | integrated | {fp3} | none | a3 | 2 | {fp3} |\n",
        header = h.progress_header(&base_sha, "2"),
        fp1 = h.task_fp("T001")
    );
    h.write_progress(&progress);

    // Default (--include-logs=false): compact output omits log body, includes log= path reference.
    let (cc_nolog, out_nolog, err_nolog) = h.run_check_extra(&h.repo, &[]);
    assert_eq!(cc_nolog, 2, "{out_nolog}\n{err_nolog}");
    assert!(
        out_nolog.contains("evidence_stale=T001:VERIFY_STALE"),
        "{out_nolog}"
    );
    assert!(
        out_nolog.contains("T002:CONTRACT_FINGERPRINT_CHANGED"),
        "{out_nolog}"
    );
    assert!(
        out_nolog.contains("evidence_failed=T003:VERIFY_FAILED_RECEIPT")
            && out_nolog.contains("log="),
        "{out_nolog}"
    );
    assert!(
        !out_nolog.contains("log_excerpt|") && !out_nolog.contains("fail-details"),
        "default --include-logs=false must omit log body:\n{out_nolog}"
    );

    // JSON check for separated evidence_stale, evidence_failed, stale_or_unproven_work.
    let (jc_nolog, j_nolog, _) = h.run_check_json(&[]);
    assert_eq!(jc_nolog, 2);
    let ev_stale = json_str_array(j_nolog.get("evidence").unwrap(), "stale");
    assert!(
        ev_stale.iter().any(|s| s.starts_with("T001:VERIFY_STALE")),
        "{ev_stale:?}"
    );
    let stale_work = json_str_array(&j_nolog, "stale_or_unproven_work");
    assert!(
        stale_work
            .iter()
            .any(|s| s.starts_with("T001:VERIFY_STALE")),
        "{stale_work:?}"
    );
    assert!(
        stale_work
            .iter()
            .any(|s| s == "T002:CONTRACT_FINGERPRINT_CHANGED"),
        "{stale_work:?}"
    );
    assert!(j_nolog.get("log_excerpts").is_none());

    // --include-logs: includes compact log_excerpt with fail-details.
    let (cc_logs, out_logs, err_logs) = h.run_check_extra(&h.repo, &["--include-logs"]);
    assert_eq!(cc_logs, 2, "{out_logs}\n{err_logs}");
    assert!(
        out_logs.contains("log_excerpt|T003|") && out_logs.contains("fail-details"),
        "expected log_excerpt with fail-details:\n{out_logs}"
    );
}

#[test]
fn s03_selective_transitive_invalidation_diamond_dag() {
    let h = RunHarness::new("ri-s03", "ship");
    let base_sha = h.head_sha();

    let diamond_v1 = r#"# Diamond Selective Invalidation
- version: 1

## Tasks
### T001
- depends_on: []
- scope: src/t1.rs
- acceptance_criteria:
  - AC1: root done
- verification: echo ok

### T002
- depends_on: [T001@integrated]
- scope: src/t2.rs
- acceptance_criteria:
  - AC1: left branch v1
- verification: echo ok

### T003
- depends_on: [T001@integrated]
- scope: src/t3.rs
- acceptance_criteria:
  - AC1: right branch
- verification: echo ok

### T004
- depends_on: [T002@integrated, T003@integrated]
- scope: src/t4.rs
- acceptance_criteria:
  - AC1: join branch
- verification: echo ok

### T005
- depends_on: []
- scope: src/t5.rs
- acceptance_criteria:
  - AC1: unrelated task
- verification: echo ok
"#;
    let baseline_path = h.run_dir.join("baseline-v1.md");
    write_lf(&baseline_path, diamond_v1);
    h.write_plan(diamond_v1);

    let fp1 = h.task_fp("T001");
    let fp2_v1 = h.task_fp("T002");
    let fp3 = h.task_fp("T003");
    let fp4 = h.task_fp("T004");
    let fp5 = h.task_fp("T005");

    let c1 = h.commit_file("src/t1.rs", "pub fn t1() {}\n", "T001");
    assert_eq!(h.verify_task(&h.repo, "T001", "echo ok", "src/t1.rs").0, 0);
    let c2 = h.commit_file("src/t2.rs", "pub fn t2() {}\n", "T002");
    assert_eq!(h.verify_task(&h.repo, "T002", "echo ok", "src/t2.rs").0, 0);
    let c3 = h.commit_file("src/t3.rs", "pub fn t3() {}\n", "T003");
    assert_eq!(h.verify_task(&h.repo, "T003", "echo ok", "src/t3.rs").0, 0);
    let c5 = h.commit_file("src/t5.rs", "pub fn t5() {}\n", "T005");
    assert_eq!(h.verify_task(&h.repo, "T005", "echo ok", "src/t5.rs").0, 0);

    let wr = h.repo_str();
    h.write_progress(&format!(
        "{header}| T001 | completed | execution | SHARED_DISJOINT_WRITES | {wr} | {base_sha} | src/t1.rs | {c1} | {r1} | PASS | integrated | {fp1} | none | a1 | 1 | {fp1} |\n| T002 | completed | execution | SHARED_DISJOINT_WRITES | {wr} | {c1} | src/t2.rs | {c2} | {r2} | PASS | integrated | {fp2_v1} | none | a2 | 1 | {fp2_v1} |\n| T003 | completed | execution | SHARED_DISJOINT_WRITES | {wr} | {c1} | src/t3.rs | {c3} | {r3} | PASS | integrated | {fp3} | none | a3 | 1 | {fp3} |\n| T004 | pending | execution | SHARED_DISJOINT_WRITES | {wr} | {c3} | src/t4.rs | none | none | pending | pending | {fp4} | none | none | none | none |\n| T005 | completed | execution | SHARED_DISJOINT_WRITES | {wr} | {base_sha} | src/t5.rs | {c5} | {r5} | PASS | integrated | {fp5} | none | a5 | 1 | {fp5} |\n",
        header = h.progress_header(&base_sha, "1"),
        r1 = h.receipt_path("T001"),
        r2 = h.receipt_path("T002"),
        r3 = h.receipt_path("T003"),
        r5 = h.receipt_path("T005"),
    ));

    // Modify T002 contract in v2 and inspect with --baseline-plan.
    h.write_plan(
        &diamond_v1
            .replace(
                "- version: 1",
                "- version: 2\n\n## Plan changes\n- Changed T002",
            )
            .replace("- AC1: left branch v1", "- AC1: left branch v2"),
    );

    let bp_str = baseline_path.to_string_lossy().into_owned();
    let (code, j, raw) = h.run_check_json(&["--baseline-plan", &bp_str]);
    assert_eq!(code, 2, "{raw}");

    let valid = json_str_array(&j, "valid_completed_work");
    assert_eq!(valid, vec!["T001", "T003", "T005"], "{raw}");

    let stale = json_str_array(&j, "stale_or_unproven_work");
    assert!(
        stale
            .iter()
            .any(|s| s == "T002:CONTRACT_FINGERPRINT_CHANGED"),
        "{stale:?}"
    );

    let trans = json_str_array(&j, "affected_transitive_deps");
    assert!(trans.iter().any(|s| s == "T004:execution"), "{trans:?}");
    assert!(!trans
        .iter()
        .any(|s| s.starts_with("T001:") || s.starts_with("T003:") || s.starts_with("T005:")));
}

#[test]
fn s04_unaffected_active_worker_across_replanning() {
    let h = RunHarness::new("ri-s04", "ship");
    let base_sha = h.head_sha();

    let plan_v1 = r#"# Replan Active Worker
- version: 1

## Tasks
### T001
- depends_on: []
- scope: src/t1.rs
- acceptance_criteria:
  - AC1: unchanged worker task
- verification: echo ok

### T002
- depends_on: []
- scope: src/t2.rs
- acceptance_criteria:
  - AC1: t2 v1
- verification: echo ok
"#;
    h.write_plan(plan_v1);
    let fp1 = h.task_fp("T001");

    let (dc, do_out, do_err) = h.dispatch_record(
        "T001",
        "worker-1",
        "1",
        &fp1,
        "SHARED_DISJOINT_WRITES",
        &h.repo,
        "src/t1.rs",
        "",
    );
    assert_eq!(dc, 0, "{do_out}\n{do_err}");

    let wr = h.repo_str();
    h.write_progress(&format!(
        "{header}| T001 | in_progress | execution | SHARED_DISJOINT_WRITES | {wr} | {base_sha} | src/t1.rs | none | pending | pending | pending | {fp1} | none | worker-1 | 1 | {fp1} |\n| T002 | pending | execution | SHARED_DISJOINT_WRITES | {wr} | {base_sha} | src/t2.rs | none | pending | pending | pending | none | none | none | none | none |\n",
        header = h.progress_header(&base_sha, "1")
    ));

    // Bump plan to version 2 modifying ONLY T002 (leaving T001 contract intact).
    h.write_plan(
        &plan_v1
            .replace(
                "- version: 1",
                "- version: 2\n\n## Plan changes\n- Adjusted T002 only",
            )
            .replace("- AC1: t2 v1", "- AC1: t2 v2"),
    );

    let accept_arg = format!(
        "task=T001,agent=worker-1,version=1,fp={fp1},mode=SHARED_DISJOINT_WRITES,worker_root={wr}"
    );
    let (code, out, err) = h.run_check_extra(
        &h.repo,
        &[
            "--accept-result",
            &accept_arg,
            "--host-workers",
            "worker-1=running",
        ],
    );
    assert_eq!(
        code, 0,
        "expected unaffected active worker accept:\n{out}\n{err}"
    );
    assert!(out.contains("UNAFFECTED_ACTIVE_ACROSS_BUMP"), "{out}");
    assert!(out.contains("result_acceptance=RESULT_ACCEPT"), "{out}");
}

fn check_pr104_worker_input(case: &str) {
    let h = RunHarness::new("pr104r3-input", "ship");
    let dep = "src/order_schema.rs";
    let base = h.commit_file(dep, "pub type Order = u32;\n", "seed input");
    let root = h.repo_str();
    let mut plan = ship_plan("Inputs", "1", &[("T001", "", "src/a.rs", "read order")]);
    let reads = if case == "consumed" {
        plan = plan.replace(
            "- scope: src/a.rs",
            "- scope: src/a.rs\n- consumed_outputs: src/order_schema.rs",
        );
        ""
    } else {
        dep
    };
    h.write_plan(&plan);
    let fp = h.task_fp("T001");
    let (c, o, e) = h.dispatch_record(
        "T001",
        "w1",
        "1",
        &fp,
        "SHARED_DISJOINT_WRITES",
        &h.repo,
        "src/a.rs",
        reads,
    );
    assert_eq!(c, 0, "{o}\n{e}");
    let hdr = h.progress_header(&base, "1");
    let row = if case == "pending" {
        pending_row("T001", &root, &base, "src/a.rs", &fp)
    } else {
        let active = active_row("T001", &root, &base, "src/a.rs", &fp, "w1");
        format!(
            "{active}## Approach\n### T001\n- readiness: ready\n- plan_version: 1\n\
             - approach_at_sha: {base}\n- watched_paths: src/a.rs\n- task_spec_fingerprint: {fp}\n"
        )
    };
    let checkpoint = format!("{hdr}{row}");
    let table = |writes: &str| {
        format!(
            "{checkpoint}## Active dispatch\n\
             | work_id | phase | subagent_id | dispatch_plan_version | dispatch_fingerprint | read_paths | write_paths |\n\
             | --- | --- | --- | --- | --- | --- | --- |\n\
             | T001 | execution | w1 | 1 | {fp} | {dep} | {writes} |\n"
        )
    };
    if case == "table" {
        h.write_progress(&table("src/a.rs"));
    } else {
        h.write_progress(&checkpoint);
    }
    let accept = format!(
        "task=T001,agent=w1,version=1,fp={fp},mode=SHARED_DISJOINT_WRITES,worker_root={root}"
    );
    let check = || {
        let (_, j, raw) =
            h.run_check_json(&["--host-workers", "w1=running", "--accept-result", &accept]);
        (json_str(&j, "result_acceptance"), raw)
    };
    let (good, raw) = check();
    assert_eq!(good, "RESULT_ACCEPT", "{raw}");
    if case == "table" {
        write_lf(&h.repo.join(dep), "pub type Order = u64;\n");
        let (dirty, raw) = check();
        assert!(dirty.starts_with("RESULT_REJECT"), "{raw}");
        // Only the progress table changes. The actual dispatch still owns just src/a.rs.
        h.write_progress(&table(&format!("src/a.rs,{dep}")));
    } else {
        h.commit_file(dep, "pub type Order = u64;\n", "change only the input");
    }
    let (bad, raw) = check();
    assert!(bad.starts_with("RESULT_REJECT"), "{raw}");
}

#[test]
fn pr104r3_progress_table_cannot_expand_dispatch_write_scope() {
    check_pr104_worker_input("table");
}

#[test]
fn pr104r3_pending_row_still_checks_active_dispatch_reads() {
    check_pr104_worker_input("pending");
}

#[test]
fn pr104r3_consumed_file_is_a_freshness_input() {
    check_pr104_worker_input("consumed");
}

#[test]
fn pr104r3_qualified_owned_bare_filename_stays_freshness_input() {
    let h = RunHarness::new("pr104r3-owned-bare", "ship");
    h.commit_file("Makefile", "all:\n\t@echo v1\n", "seed makefile");
    let base = h.commit_file("src/app.rs", "pub fn app() {}\n", "seed app");
    let root = h.repo_str();
    h.write_plan(
        "# OwnedBare\n- plan_id: test-plan\n- version: 1\n## Tasks\n\
         ### T001\n- depends_on: []\n- scope: Makefile\n- interfaces: Produces: Makefile\n\
         - acceptance_criteria: AC1: make ready\n- verification: echo ok\n\
         ### T002\n- depends_on: [T001]\n- scope: src/app.rs\n- consumed_outputs: T001:Makefile\n\
         - acceptance_criteria: AC2: app updated\n- verification: echo ok\n",
    );
    let fp1 = h.task_fp("T001");
    let fp2 = h.task_fp("T002");
    assert_eq!(h.verify_task(&h.repo, "T001", "echo ok", "Makefile").0, 0);
    let t1_done = done_row(
        "T001",
        &root,
        &base,
        "Makefile",
        &base,
        &h.receipt_path("T001"),
        &fp1,
        "w1",
    );

    // Active dispatch with valid write_paths succeeds before Makefile changes.
    let (dc, do_, de) = h.dispatch_record(
        "T002",
        "w2",
        "1",
        &fp2,
        "SHARED_DISJOINT_WRITES",
        &h.repo,
        "src/app.rs",
        "",
    );
    assert_eq!(dc, 0, "{do_}\n{de}");
    let hdr = h.progress_header(&base, "1");
    let row = format!(
        "| T002 | in_progress | execution | SHARED_DISJOINT_WRITES | {root} | {base} | src/app.rs | none | pending | pending | pending | {fp2} | none | w2 | 1 | {fp2} |\n"
    );
    let accept = format!(
        "task=T002,agent=w2,version=1,fp={fp2},mode=SHARED_DISJOINT_WRITES,worker_root={root}"
    );
    h.write_progress(&format!("{hdr}{t1_done}{row}"));

    // Packet for T002 must include root-level bare owned file `Makefile` in read_only_paths.
    let (pc, pout, perr) = h.b3(&[
        "guard",
        "run-check",
        "--repo-root",
        &root,
        "--run-id",
        &h.run_id,
        "--packet",
        "T002",
    ]);
    assert_eq!(pc, 0, "packet T002 failed: {pout}\n{perr}");
    assert!(
        pout.contains("Makefile"),
        "expected T001:Makefile in --packet T002 output: {pout}"
    );

    let (_, j_ok, raw_ok) =
        h.run_check_json(&["--host-workers", "w2=running", "--accept-result", &accept]);
    assert_eq!(
        json_str(&j_ok, "result_acceptance"),
        "RESULT_ACCEPT",
        "{raw_ok}"
    );

    // Active dispatch table with traversal write_path must be rejected as contradictory.
    let bad_active = format!(
        "{hdr}{t1_done}{row}## Active dispatch\n\
         | work_id | subagent_id | phase | write_paths | dispatch_plan_version | dispatch_fingerprint |\n\
         | --- | --- | --- | --- | --- | --- |\n\
         | T002 | w2 | execution | src/app/../secret.rs | 1 | {fp2} |\n"
    );
    h.write_progress(&bad_active);
    let (_, j_trav, raw_trav) =
        h.run_check_json(&["--host-workers", "w2=running", "--accept-result", &accept]);
    assert!(
        json_str(&j_trav, "result_acceptance").starts_with("RESULT_REJECT"),
        "traversal write_paths in Active dispatch table must reject: {raw_trav}"
    );

    // Restoring clean Active dispatch and committing a change to Makefile invalidates T002 freshness.
    h.write_progress(&format!("{hdr}{t1_done}{row}"));
    h.commit_file("Makefile", "all:\n\t@echo v2\n", "update makefile");
    let (_, j_stale, raw_stale) =
        h.run_check_json(&["--host-workers", "w2=running", "--accept-result", &accept]);
    assert!(
        json_str_array(&j_stale, "stale_or_unproven_work")
            .iter()
            .any(|s| s.starts_with("T002:") && s.contains("STALE") && s.contains("Makefile")),
        "qualified owned bare file Makefile must be tracked for active T002: {raw_stale}"
    );
    assert!(
        json_str(&j_stale, "result_acceptance").starts_with("RESULT_REJECT"),
        "qualified owned bare file Makefile change must invalidate active T002: {raw_stale}"
    );

    // Completed T002 with ## Approach at base also detects Makefile modification.
    let c_app = h.commit_file("src/app.rs", "pub fn app() { let _ = 1; }\n", "app v2");
    assert_eq!(h.verify_task(&h.repo, "T002", "echo ok", "src/app.rs").0, 0);
    let t2_done = done_row(
        "T002",
        &root,
        &base,
        "src/app.rs",
        &c_app,
        &h.receipt_path("T002"),
        &fp2,
        "w2",
    );
    h.write_progress(&format!(
        "{hdr}{t1_done}{t2_done}## Approach\n### T002\n- readiness: ready\n- plan_version: 1\n- approach_at_sha: {base}\n- task_spec_fingerprint: {fp2}\n"
    ));
    let (_, j_done, raw_done) = h.run_check_json(&[]);
    assert!(
        json_str_array(&j_done, "stale_or_unproven_work")
            .iter()
            .any(|s| s.starts_with("T002:") && s.contains("STALE") && s.contains("Makefile")),
        "completed T002 must flag STALE on Makefile change: {raw_done}"
    );
}

#[test]
fn pr104r4_f1_completed_input_freshness_anchor_table() {
    #[derive(Clone, Copy)]
    enum Scenario {
        InputChangedBeforeOutputCommit,
        InputChangedAfterOutputCommit,
        OwnedOutputCommitOnly,
        OwnedAlsoInWatched,
        IndependentCommitsBeforeAndAfter,
        EmptyAgentMatchingFingerprintFromExitedDispatch,
    }
    let cases = [
        (
            "input_changed_before_output_commit",
            "consumed_outputs",
            Scenario::InputChangedBeforeOutputCommit,
            false,
        ),
        (
            "read_paths_changed_before_output_commit",
            "read_paths",
            Scenario::InputChangedBeforeOutputCommit,
            false,
        ),
        (
            "input_changed_after_output_commit",
            "consumed_outputs",
            Scenario::InputChangedAfterOutputCommit,
            false,
        ),
        (
            "owned_output_commit_only",
            "consumed_outputs",
            Scenario::OwnedOutputCommitOnly,
            true,
        ),
        (
            "owned_also_in_watched",
            "read_paths",
            Scenario::OwnedAlsoInWatched,
            true,
        ),
        (
            "independent_commits_before_and_after",
            "consumed_outputs",
            Scenario::IndependentCommitsBeforeAndAfter,
            true,
        ),
        (
            "empty_agent_matching_fp_exited_dispatch",
            "consumed_outputs",
            Scenario::EmptyAgentMatchingFingerprintFromExitedDispatch,
            false,
        ),
    ];
    for (label, input_field, scenario, expect_valid) in cases {
        let h = RunHarness::new(&format!("pr104r4-f1-{label}"), "ship");
        h.commit_file("src/input.rs", "pub const V: u32 = 1;\n", "seed input");
        h.commit_file("src/other.rs", "pub const X: u32 = 1;\n", "seed other");
        let base = h.commit_file("src/out.rs", "pub fn out() {}\n", "seed out");
        let root = h.repo_str();
        let watched_extra = if matches!(scenario, Scenario::OwnedAlsoInWatched) {
            "src/input.rs,src/out.rs"
        } else {
            "src/input.rs"
        };
        let plan = format!(
            "# F1-{label}\n- plan_id: test-plan\n- version: 1\n## Tasks\n\
             ### T001\n- depends_on: []\n- scope: src/out.rs\n- {input_field}: {watched_extra}\n\
             - acceptance_criteria: AC1: out\n- verification: echo ok\n\
             ### T002\n- depends_on: [T001]\n- scope: src/down.rs\n\
             - acceptance_criteria: AC2: down\n- verification: echo ok\n"
        );
        h.write_plan(&plan);
        let fp1 = h.task_fp("T001");
        let fp2 = h.task_fp("T002");

        let mut row_base = base.clone();
        let mut row_agent = "w1";
        match scenario {
            Scenario::InputChangedBeforeOutputCommit => {
                h.commit_file("src/input.rs", "pub const V: u32 = 2;\n", "input drift");
            }
            Scenario::IndependentCommitsBeforeAndAfter => {
                h.commit_file("src/other.rs", "pub const X: u32 = 2;\n", "other before");
            }
            Scenario::EmptyAgentMatchingFingerprintFromExitedDispatch => {
                let (dc, do_, de) = h.dispatch_record(
                    "T001",
                    "w-orig",
                    "1",
                    &fp1,
                    "SHARED_DISJOINT_WRITES",
                    &h.repo,
                    "src/out.rs",
                    "",
                );
                assert_eq!(dc, 0, "{do_}\n{de}");
                row_base = h.commit_file(
                    "src/input.rs",
                    "pub const V: u32 = 2;\n",
                    "input drift before row_base",
                );
                let (ec, eo, ee) = h.dispatch_exit("T001", "w-orig", true, "completed");
                assert_eq!(ec, 0, "{eo}\n{ee}");
                row_agent = "none";
            }
            _ => {}
        }
        let c_out = h.commit_file("src/out.rs", "pub fn out() -> u32 { 2 }\n", "T001 output");
        assert_eq!(h.verify_task(&h.repo, "T001", "echo ok", "src/out.rs").0, 0);
        match scenario {
            Scenario::InputChangedAfterOutputCommit => {
                h.commit_file("src/input.rs", "pub const V: u32 = 3;\n", "input after");
            }
            Scenario::IndependentCommitsBeforeAndAfter => {
                h.commit_file("src/other.rs", "pub const X: u32 = 3;\n", "other after");
            }
            _ => {}
        }

        // No ## Approach block — approach_at_sha is intentionally absent.
        let hdr = h.progress_header(&base, "1");
        let r1 = done_row(
            "T001",
            &root,
            &row_base,
            "src/out.rs",
            &c_out,
            &h.receipt_path("T001"),
            &fp1,
            row_agent,
        );
        let r2 = pending_row("T002", &root, &c_out, "src/down.rs", &fp2);
        h.write_progress(&format!("{hdr}{r1}{r2}"));
        let (_, j, raw) = h.run_check_json(&[]);
        let valid = json_str_array(&j, "valid_completed_work");
        let elig = json_str_array(&j, "eligible_candidates");
        let stale = json_str_array(&j, "stale_or_unproven_work");
        if expect_valid {
            assert!(
                valid.contains(&"T001".to_string()),
                "{label}: expected T001 valid: {raw}"
            );
            assert!(
                elig.contains(&"T002".to_string()),
                "{label}: expected T002 eligible: {raw}"
            );
        } else {
            assert!(
                !valid.contains(&"T001".to_string()),
                "{label}: expected T001 NOT valid: {raw}"
            );
            assert!(
                !elig.contains(&"T002".to_string()),
                "{label}: expected T002 blocked: {raw}"
            );
            assert!(
                stale.iter().any(|s| s.starts_with("T001:")
                    && s.contains("STALE")
                    && s.contains("src/input.rs")),
                "{label}: expected T001 STALE on src/input.rs: {raw}"
            );
        }
    }
}

#[test]
fn pr104_debug_completed_dispatch_keeps_late_checkpoint_reads() {
    let h = RunHarness::new("dispatch-late-completed-input", "ship");
    let input = "src/input.rs";
    let reported = "src/reported.rs";
    let output = "src/out.rs";
    h.commit_file(input, "old\n", "seed input");
    h.commit_file(reported, "old\n", "seed reported input");
    let base = h.commit_file(output, "old\n", "seed output");
    h.write_plan(&ship_plan(
        "Late dispatch input",
        "1",
        &[("T001", "", output, "out")],
    ));
    let fp = h.task_fp("T001");
    let root = h.repo_str();
    let (code, out, err) = h.dispatch_record(
        "T001",
        "worker",
        "1",
        &fp,
        "SHARED_DISJOINT_WRITES",
        &h.repo,
        output,
        "",
    );
    assert_eq!(code, 0, "{out}\n{err}");
    let header = h.progress_header(&base, "1");
    let active = active_row("T001", &root, &base, output, &fp, "worker");
    h.write_progress(&format!(
        "{header}{active}## Approach\n### T001\n- read_only_deps: {input}\n"
    ));
    let (_, json, raw) = h.run_check_json(&[]);
    assert!(json_str(&json, "active_reads").contains(input), "{raw}");

    let unrelated = pending_row("T002", &root, &base, "src/other.rs", &fp);
    h.write_progress(&format!(
        "{header}{active}{unrelated}## Approach\n### T001\n- read_only_deps: {input}\n"
    ));
    let unrelated_approach = h.run_dir.join("approach/T002.md");
    fs::create_dir_all(unrelated_approach.parent().unwrap()).unwrap();
    fs::write(&unrelated_approach, [0xff]).unwrap();
    let evidence_index = h.run_dir.join("evidence-index.md");
    fs::write(&evidence_index, [0xff]).unwrap();

    let (code, out, err) =
        h.dispatch_exit_with_reads("T001", "worker", true, "completed", "../invalid");
    assert_eq!(code, 1, "{out}\n{err}");
    let (code, out, err) =
        h.dispatch_exit_with_reads("T001", "worker", true, "completed", reported);
    assert_eq!(code, 0, "{out}\n{err}");
    fs::remove_file(&unrelated_approach).unwrap();
    fs::remove_file(&evidence_index).unwrap();
    let drift = h.commit_file(input, "new\n", "change late input");
    let result = h.commit_file(output, "new\n", "worker output");
    assert_eq!(h.verify_task(&h.repo, "T001", "echo ok", output).0, 0);
    let row = done_row(
        "T001",
        &root,
        &drift,
        output,
        &result,
        &h.receipt_path("T001"),
        &fp,
        "worker",
    );
    h.write_progress(&format!("{header}{row}"));

    let assert_stale = |path| {
        let (_, json, raw) = h.run_check_json(&[]);
        assert!(
            json_str_array(&json, "stale_or_unproven_work")
                .iter()
                .any(|reason| reason.starts_with("T001:STALE") && reason.contains(path)),
            "{raw}"
        );
    };
    assert_stale(input);

    h.commit_file(input, "old\n", "restore checkpoint input");
    h.commit_file(reported, "new\n", "change reported input");
    assert_stale(reported);
}

#[test]
fn dispatch_snapshot_completed_dispatch_only_input_is_checked() {
    let h = RunHarness::new("dispatch-only-completed-input", "ship");
    let input = "src/input.rs";
    let output = "src/out.rs";
    h.commit_file(input, "old\n", "seed input");
    let base = h.commit_file(output, "old\n", "seed output");
    h.write_plan(&ship_plan(
        "Dispatch input",
        "1",
        &[("T001", "", "src", "out")],
    ));
    let fp = h.task_fp("T001");
    let (code, out, err) = h.dispatch_record(
        "T001",
        "worker",
        "1",
        &fp,
        "SHARED_DISJOINT_WRITES",
        &h.repo,
        output,
        input,
    );
    assert_eq!(code, 0, "{out}\n{err}");
    let drift = h.commit_file(input, "new\n", "change input after dispatch");
    assert_eq!(h.dispatch_exit("T001", "worker", true, "completed").0, 0);
    let result = h.commit_file(output, "new\n", "worker output");
    assert_eq!(h.verify_task(&h.repo, "T001", "echo ok", "src").0, 0);
    let header = h.progress_header(&base, "1");
    let row = done_row(
        "T001",
        &h.repo_str(),
        &drift,
        "src",
        &result,
        &h.receipt_path("T001"),
        &fp,
        "worker",
    );
    h.write_progress(&format!("{header}{row}"));

    let assert_stale = || {
        let (_, json, raw) = h.run_check_json(&[]);
        assert!(
            json_str_array(&json, "stale_or_unproven_work")
                .iter()
                .any(|reason| reason.starts_with("T001:STALE") && reason.contains(input)),
            "{raw}"
        );
    };
    assert_stale();
    let (code, out, err) = h.dispatch_record(
        "T001",
        "retry",
        "1",
        &fp,
        "SHARED_DISJOINT_WRITES",
        &h.repo,
        output,
        "",
    );
    assert_eq!(code, 0, "{out}\n{err}");
    let (_, after_retry, raw_retry) = h.run_check_json(&[]);
    assert!(
        json_str_array(&after_retry, "valid_completed_work").is_empty(),
        "{raw_retry}"
    );
    assert!(
        json_str_array(&after_retry, "stale_or_unproven_work")
            .iter()
            .any(|reason| reason == "T001:UNPROVEN_SHIP_DISPATCH"),
        "{raw_retry}"
    );
}

#[test]
fn r7_1_ship_wrong_worker_identity_cannot_drop_dispatch_inputs() {
    let h = RunHarness::new("r7-1-ship-wrong-id", "ship");
    let input = "src/input.rs";
    let output = "src/out.rs";
    h.commit_file(input, "old\n", "seed input");
    h.commit_file("src/down.rs", "down\n", "seed down");
    let base = h.commit_file(output, "old\n", "seed output");
    let root = h.repo_str();
    let other_wt = h.add_worktree("r7-1-other", "feat/r7-1-other");
    let other_wt_s = other_wt.to_string_lossy().replace('\\', "/");
    h.write_plan(
        "# R7-1\n- plan_id: test-plan\n- version: 1\n## Tasks\n\
         ### T001\n- depends_on: []\n- scope: src/out.rs\n\
         - acceptance_criteria: AC1: out\n- verification: echo ok\n\
         ### T002\n- depends_on: [T001]\n- scope: src/down.rs\n\
         - acceptance_criteria: AC2: down\n- verification: echo ok\n",
    );
    let fp1 = h.task_fp("T001");
    let fp2 = h.task_fp("T002");

    let (code, out, err) = h.dispatch_record(
        "T001",
        "worker",
        "1",
        &fp1,
        "SHARED_DISJOINT_WRITES",
        &h.repo,
        output,
        input,
    );
    assert_eq!(code, 0, "{out}\n{err}");
    let drift = h.commit_file(input, "new\n", "input drift after dispatch");
    assert_eq!(h.dispatch_exit("T001", "worker", true, "completed").0, 0);
    let c_out = h.commit_file(output, "new\n", "worker output");
    assert_eq!(h.verify_task(&h.repo, "T001", "echo ok", output).0, 0);
    let header = h.progress_header(&base, "1");
    let rcpt = h.receipt_path("T001");
    let r2 = pending_row("T002", &root, &c_out, "src/down.rs", &fp2);

    // Every wrong worker identity tuple must fail closed with UNPROVEN_SHIP_DISPATCH.
    let bad_fp = "f".repeat(64);
    let mismatched_cases = [
        (
            "wrong_agent",
            "SHARED_DISJOINT_WRITES",
            &root,
            "wrong-agent",
            "1",
            &fp1,
        ),
        (
            "inline_agent",
            "SHARED_DISJOINT_WRITES",
            &root,
            "inline",
            "1",
            &fp1,
        ),
        (
            "wrong_fp",
            "SHARED_DISJOINT_WRITES",
            &root,
            "worker",
            "1",
            &bad_fp,
        ),
        (
            "wrong_ver",
            "SHARED_DISJOINT_WRITES",
            &root,
            "worker",
            "2",
            &fp1,
        ),
        ("wrong_mode", "ISOLATED_WRITES", &root, "worker", "1", &fp1),
        (
            "wrong_wr",
            "SHARED_DISJOINT_WRITES",
            &other_wt_s,
            "worker",
            "1",
            &fp1,
        ),
    ];
    for (label, mode, wr, agent, dpv, dfp) in mismatched_cases {
        let r1 = progress_row(
            "T001",
            "completed",
            mode,
            wr,
            &drift,
            output,
            &c_out,
            &rcpt,
            "PASS",
            "integrated",
            &fp1,
            agent,
            dpv,
            dfp,
        );
        h.write_progress(&format!("{header}{r1}{r2}"));
        let (_, json, raw) = h.run_check_json(&[]);
        assert!(
            json_str_array(&json, "valid_completed_work").is_empty(),
            "{label}: expected T001 NOT valid: {raw}"
        );
        assert!(
            !json_str_array(&json, "eligible_candidates")
                .iter()
                .any(|id| id == "T002"),
            "{label}: expected T002 NOT eligible: {raw}"
        );
        assert!(
            json_str_array(&json, "stale_or_unproven_work")
                .iter()
                .any(|s| s == "T001:UNPROVEN_SHIP_DISPATCH"),
            "{label}: expected T001:UNPROVEN_SHIP_DISPATCH: {raw}"
        );
    }

    // Positive control: matching worker still catches stale dispatch-only input.
    let r1_ok = done_row("T001", &root, &drift, output, &c_out, &rcpt, &fp1, "worker");
    h.write_progress(&format!("{header}{r1_ok}{r2}"));
    let (_, json, raw) = h.run_check_json(&[]);
    assert!(
        json_str_array(&json, "stale_or_unproven_work")
            .iter()
            .any(|s| s.starts_with("T001:STALE") && s.contains(input)),
        "matching worker must stay stale on {input}: {raw}"
    );

    // Positive control: undispatched/inline task passes.
    let h_inline = RunHarness::new("r7-1-inline-ctrl", "ship");
    h_inline.commit_file("src/out.rs", "old\n", "seed");
    let b_in = h_inline.head_sha();
    let root_in = h_inline.repo_str();
    h_inline.write_plan(&ship_plan(
        "Inline",
        "1",
        &[("T001", "", "src/out.rs", "out")],
    ));
    let fp_in = h_inline.task_fp("T001");
    let c_in = h_inline.commit_file("src/out.rs", "new\n", "inline output");
    assert_eq!(
        h_inline
            .verify_task(&h_inline.repo, "T001", "echo ok", "src/out.rs")
            .0,
        0
    );
    let hdr_in = h_inline.progress_header(&b_in, "1");
    let r_in = done_row(
        "T001",
        &root_in,
        &b_in,
        "src/out.rs",
        &c_in,
        &h_inline.receipt_path("T001"),
        &fp_in,
        "inline",
    );
    h_inline.write_progress(&format!("{hdr_in}{r_in}"));
    let (_, j_in, raw_in) = h_inline.run_check_json(&[]);
    assert_eq!(
        json_str_array(&j_in, "valid_completed_work"),
        vec!["T001"],
        "undispatched inline task must remain valid: {raw_in}"
    );

    // Positive control: task whose only prior dispatch was cancelled also passes.
    let (cc, co, ce) = h_inline.dispatch_record(
        "T001",
        "cancelled-w",
        "1",
        &fp_in,
        "SHARED_DISJOINT_WRITES",
        &h_inline.repo,
        "src/out.rs",
        "",
    );
    assert_eq!(cc, 0, "{co}\n{ce}");
    assert_eq!(
        h_inline
            .dispatch_exit("T001", "cancelled-w", true, "cancelled")
            .0,
        0
    );
    let (_, j_can, raw_can) = h_inline.run_check_json(&[]);
    assert_eq!(
        json_str_array(&j_can, "valid_completed_work"),
        vec!["T001"],
        "cancelled-only dispatch history must not block inline task: {raw_can}"
    );
}

#[test]
fn r7_2_isolated_worker_cannot_reuse_stale_or_predating_output() {
    // Case A: Stale read-only input drift on parent before integrating isolated worker output.
    for (label, input_decl, disp_read) in [
        ("consumed_outputs", "- consumed_outputs: src/input.rs", ""),
        ("read_paths", "- read_paths: src/input.rs", ""),
        ("dispatch_read_paths", "", "src/input.rs"),
    ] {
        let h = RunHarness::new(&format!("r7-2a-{label}"), "ship");
        h.commit_file("src/input.rs", "v1\n", "seed input");
        h.commit_file("src/down.rs", "down\n", "seed down");
        let b0 = h.commit_file("src/out.rs", "v1\n", "seed out");
        let root = h.repo_str();
        h.write_plan(&format!(
            "# R7-2A-{label}\n- plan_id: test-plan\n- version: 1\n## Tasks\n\
             ### T001\n- depends_on: []\n- scope: src/out.rs\n{input_decl}\n\
             - acceptance_criteria: AC1: out\n- verification: echo ok\n\
             ### T002\n- depends_on: [T001@integrated]\n- scope: src/down.rs\n\
             - acceptance_criteria: AC2: down\n- verification: echo ok\n"
        ));
        let fp1 = h.task_fp("T001");
        let fp2 = h.task_fp("T002");
        let wt_iso = h.add_worktree(&format!("r7-2a-wt-{label}"), &format!("feat/r7-2a-{label}"));
        let wt_iso_s = wt_iso.to_string_lossy().replace('\\', "/");

        let (dc, do_, de) = h.dispatch_record(
            "T001",
            "w-iso",
            "1",
            &fp1,
            "ISOLATED_WRITES",
            &wt_iso,
            "src/out.rs",
            disp_read,
        );
        assert_eq!(dc, 0, "{label}: {do_}\n{de}");

        // Parent advances modifying src/input.rs while isolated worker builds on b0.
        let b1 = h.commit_file("src/input.rs", "v2\n", "parent input drift");
        RunHarness::commit_file_in(&wt_iso, "src/out.rs", "v2\n", "iso output on b0");
        assert_eq!(h.dispatch_exit("T001", "w-iso", true, "completed").0, 0);
        git_in(
            &h.repo,
            &[
                "merge",
                "--no-ff",
                "--no-edit",
                &format!("feat/r7-2a-{label}"),
            ],
        );
        let merged = h.head_sha();
        assert_eq!(h.verify_task(&h.repo, "T001", "echo ok", "src/out.rs").0, 0);

        let hdr = h.progress_header(&b0, "1");
        // No ## Approach; row records task_base = b1 (hiding drift between b0 and b1).
        let r1 = progress_row(
            "T001",
            "completed",
            "ISOLATED_WRITES",
            &wt_iso_s,
            &b1,
            "src/out.rs",
            &merged,
            &h.receipt_path("T001"),
            "PASS",
            "integrated",
            &fp1,
            "w-iso",
            "1",
            &fp1,
        );
        let r2 = pending_row("T002", &root, &merged, "src/down.rs", &fp2);
        h.write_progress(&format!("{hdr}{r1}{r2}"));
        let (_, json, raw) = h.run_check_json(&[]);
        assert!(
            !json_str_array(&json, "valid_completed_work")
                .iter()
                .any(|id| id == "T001"),
            "{label}: stale isolated T001 must NOT be valid: {raw}"
        );
        assert!(
            json_str_array(&json, "stale_or_unproven_work")
                .iter()
                .any(|s| s.starts_with("T001:STALE") && s.contains("src/input.rs")),
            "{label}: expected T001:STALE on src/input.rs: {raw}"
        );
    }

    // Case B: Fresh isolated worker dispatched at b1 must not reuse old output commit c_old on b0.
    for agent_cell in ["w2", "none"] {
        let h = RunHarness::new(&format!("r7-2b-{agent_cell}"), "ship");
        let b0 = h.commit_file("src/out.rs", "v1\n", "seed out");
        h.commit_file("src/down.rs", "down\n", "seed down");
        let root = h.repo_str();
        h.write_plan(
            "# R7-2B\n- plan_id: test-plan\n- version: 1\n## Tasks\n\
             ### T001\n- depends_on: []\n- scope: src/out.rs\n\
             - acceptance_criteria: AC1: out\n- verification: echo ok\n\
             ### T002\n- depends_on: [T001@integrated]\n- scope: src/down.rs\n\
             - acceptance_criteria: AC2: down\n- verification: echo ok\n",
        );
        let fp1 = h.task_fp("T001");
        let fp2 = h.task_fp("T002");
        let c_old = h.commit_file("src/out.rs", "old-output\n", "old output commit");
        let b1 = h.commit_file("src/other.rs", "advance\n", "advance past c_old");
        let wt_w2 = h.add_worktree(
            &format!("r7-2b-wt-{agent_cell}"),
            &format!("feat/r7-2b-{agent_cell}"),
        );
        let wt_w2_s = wt_w2.to_string_lossy().replace('\\', "/");
        let (dc, do_, de) = h.dispatch_record(
            "T001",
            "w2",
            "1",
            &fp1,
            "ISOLATED_WRITES",
            &wt_w2,
            "src/out.rs",
            "",
        );
        assert_eq!(dc, 0, "{agent_cell}: {do_}\n{de}");
        assert_eq!(h.dispatch_exit("T001", "w2", true, "completed").0, 0);
        assert_eq!(h.verify_task(&h.repo, "T001", "echo ok", "src/out.rs").0, 0);

        let hdr = h.progress_header(&b0, "1");
        let r1 = progress_row(
            "T001",
            "completed",
            "ISOLATED_WRITES",
            &wt_w2_s,
            &b1,
            "src/out.rs",
            &c_old,
            &h.receipt_path("T001"),
            "PASS",
            "integrated",
            &fp1,
            agent_cell,
            "1",
            &fp1,
        );
        let r2 = pending_row("T002", &root, &b1, "src/down.rs", &fp2);
        h.write_progress(&format!("{hdr}{r1}{r2}"));
        let (_, json, raw) = h.run_check_json(&[]);
        assert!(
            json_str_array(&json, "valid_completed_work").is_empty(),
            "{agent_cell}: old commit must NOT be accepted: {raw}"
        );
        assert!(
            json_str_array(&json, "stale_or_unproven_work")
                .contains(&"T001:INCONSISTENT_DISPATCH_BASE_SHA".to_string()),
            "{agent_cell}: expected INCONSISTENT_DISPATCH_BASE_SHA: {raw}"
        );
    }

    // Positive control: clean integrated isolated worker descending from rec.base_sha passes.
    let h_ok = RunHarness::new("r7-2-ok", "ship");
    h_ok.commit_file("src/input.rs", "v1\n", "seed input");
    h_ok.commit_file("src/down.rs", "down\n", "seed down");
    let b0 = h_ok.commit_file("src/out.rs", "v1\n", "seed out");
    let root = h_ok.repo_str();
    h_ok.write_plan(
        "# R7-2-OK\n- plan_id: test-plan\n- version: 1\n## Tasks\n\
         ### T001\n- depends_on: []\n- scope: src/out.rs\n- consumed_outputs: src/input.rs\n\
         - acceptance_criteria: AC1: out\n- verification: echo ok\n\
         ### T002\n- depends_on: [T001@integrated]\n- scope: src/down.rs\n\
         - acceptance_criteria: AC2: down\n- verification: echo ok\n",
    );
    let fp1 = h_ok.task_fp("T001");
    let fp2 = h_ok.task_fp("T002");
    let wt_ok = h_ok.add_worktree("r7-2-ok-wt", "feat/r7-2-ok");
    let wt_ok_s = wt_ok.to_string_lossy().replace('\\', "/");
    assert_eq!(
        h_ok.dispatch_record(
            "T001",
            "w-ok",
            "1",
            &fp1,
            "ISOLATED_WRITES",
            &wt_ok,
            "src/out.rs",
            "",
        )
        .0,
        0
    );
    let c_ok = RunHarness::commit_file_in(&wt_ok, "src/out.rs", "v2\n", "clean iso output");
    assert_eq!(h_ok.dispatch_exit("T001", "w-ok", true, "completed").0, 0);
    git_in(&h_ok.repo, &["merge", "--ff-only", "feat/r7-2-ok"]);
    assert_eq!(
        h_ok.verify_task(&h_ok.repo, "T001", "echo ok", "src/out.rs")
            .0,
        0
    );
    let hdr = h_ok.progress_header(&b0, "1");
    let r1 = progress_row(
        "T001",
        "completed",
        "ISOLATED_WRITES",
        &wt_ok_s,
        &b0,
        "src/out.rs",
        &c_ok,
        &h_ok.receipt_path("T001"),
        "PASS",
        "integrated",
        &fp1,
        "w-ok",
        "1",
        &fp1,
    );
    let r2 = pending_row("T002", &root, &c_ok, "src/down.rs", &fp2);
    h_ok.write_progress(&format!("{hdr}{r1}{r2}"));
    let (_, j_ok, raw_ok) = h_ok.run_check_json(&[]);
    assert_eq!(
        json_str_array(&j_ok, "valid_completed_work"),
        vec!["T001"],
        "clean isolated task must pass: {raw_ok}"
    );
    assert_eq!(
        json_str_array(&j_ok, "eligible_candidates"),
        vec!["T002"],
        "T002 must unlock: {raw_ok}"
    );
}

#[test]
fn dispatch_snapshot_completed_retry_uses_latest_exit_without_agent() {
    let h = RunHarness::new("dispatch-latest-exit", "ship");
    let input = "src/input.rs";
    let output = "src/out.rs";
    h.commit_file(input, "old\n", "seed input");
    let base = h.commit_file(output, "old\n", "seed output");
    let plan = ship_plan("Dispatch retry", "1", &[("T001", "", output, "out")]).replace(
        "- scope: src/out.rs",
        "- scope: src/out.rs\n- read_paths: src/input.rs",
    );
    h.write_plan(&plan);
    let fp = h.task_fp("T001");

    let run_worker = |agent: &str, timestamp: &str| {
        let (code, out, err) = h.dispatch_record(
            "T001",
            agent,
            "1",
            &fp,
            "SHARED_DISJOINT_WRITES",
            &h.repo,
            output,
            "",
        );
        assert_eq!(code, 0, "{out}\n{err}");
        assert_eq!(h.dispatch_exit("T001", agent, true, "completed").0, 0);
        let path = fs::read_dir(h.run_dir.join("dispatches"))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .find(|path| {
                fs::read_to_string(path)
                    .unwrap()
                    .contains(&format!("agent_id={agent}\n"))
            })
            .unwrap();
        let record = fs::read_to_string(&path).unwrap();
        let stamp = record
            .lines()
            .find(|line| line.starts_with("exited_at_utc="))
            .unwrap();
        let start = record
            .lines()
            .find(|line| line.starts_with("recorded_at_utc="))
            .unwrap();
        write_lf(
            &path,
            &record
                .replace(stamp, &format!("exited_at_utc={timestamp}"))
                .replace(start, "recorded_at_utc=2026-01-01T00:00:00Z"),
        );
        path
    };
    let first = run_worker("z-first", "2026-01-01T00:00:01Z");
    let retry_base = h.commit_file(input, "new\n", "change input before retry");
    run_worker("a-second", "2026-01-01T00:00:02Z");

    let result = h.commit_file(output, "new\n", "worker output");
    assert_eq!(h.verify_task(&h.repo, "T001", "echo ok", output).0, 0);
    let header = h.progress_header(&base, "1");
    let receipt = h.receipt_path("T001");
    let checkpoint = |agent| {
        let row = done_row(
            "T001",
            &h.repo_str(),
            &retry_base,
            output,
            &result,
            &receipt,
            &fp,
            agent,
        );
        h.write_progress(&format!("{header}{row}"));
        h.run_check_json(&[])
    };

    let (_, json, raw) = checkpoint("z-first");
    assert!(
        json_str_array(&json, "stale_or_unproven_work")
            .iter()
            .any(|reason| reason == "T001:UNPROVEN_SHIP_DISPATCH"),
        "{raw}"
    );
    let (_, json, raw) = checkpoint("none");
    assert_eq!(
        json_str_array(&json, "valid_completed_work"),
        ["T001"],
        "{raw}"
    );
    let (code, out, err) = h.dispatch_record(
        "T001",
        "active-retry",
        "1",
        &fp,
        "SHARED_DISJOINT_WRITES",
        &h.repo,
        output,
        "",
    );
    assert_eq!(code, 0, "{out}\n{err}");
    let assert_ambiguous = || {
        let (_, json, raw) = checkpoint("none");
        assert!(
            json_str_array(&json, "stale_or_unproven_work")
                .contains(&"T001:AMBIGUOUS_COMPLETED_DISPATCH".to_string()),
            "{raw}"
        );
    };
    assert_ambiguous();
    assert_eq!(
        h.dispatch_exit("T001", "active-retry", true, "cancelled").0,
        0
    );

    let record = fs::read_to_string(&first).unwrap();
    write_lf(
        &first,
        &record.replace(
            "exited_at_utc=2026-01-01T00:00:01Z",
            "exited_at_utc=2026-01-01T00:00:02Z",
        ),
    );
    // PR B F03: In AttemptAwareV2 runs, monotonic attempt_seq resolves same-second timestamp ties
    // deterministically to a-second (attempt_seq=2), eliminating AMBIGUOUS_COMPLETED_DISPATCH.
    let (_, json_tie, raw_tie) = checkpoint("none");
    assert_eq!(
        json_str_array(&json_tie, "valid_completed_work"),
        ["T001"],
        "AttemptAwareV2 attempt_seq must break same-second timestamp tie cleanly: {raw_tie}"
    );

    h.commit_file(
        "src/other.rs",
        "new\n",
        "advance past the checkpoint output",
    );
    run_worker("after-output", "2026-01-01T00:00:03Z");
    let (_, json, raw) = checkpoint("none");
    assert!(
        json_str_array(&json, "stale_or_unproven_work")
            .contains(&"T001:INCONSISTENT_DISPATCH_BASE_SHA".to_string()),
        "{raw}"
    );
}

fn run_pr104r8_shared_retry_scenario(
    slug: &str,
    retry_agent: &str,
    retry_dpv: &str,
    retry_dfp: Option<&str>,
    expect_fresh_retry_pass: bool,
) {
    let h = RunHarness::new(slug, "ship");
    let rule = "rules/edition.txt";
    let output = "src/edition.rs";
    let down = "src/down.rs";
    let indep = "src/indep.rs";
    h.commit_file(rule, "v1\n", "seed rule");
    h.commit_file(down, "down\n", "seed down");
    h.commit_file(indep, "indep\n", "seed indep");
    let base = h.commit_file(output, "v1\n", "seed edition output");
    let root = h.repo_str();
    h.write_plan(&format!(
        "# R8-1\n- plan_id: test-plan\n- version: 1\n## Tasks\n\
         ### T001\n- depends_on: []\n- scope: {output}\n\
         - acceptance_criteria: AC1: edition output\n- verification: echo ok\n\
         ### T002\n- depends_on: [T001]\n- scope: {down}\n\
         - acceptance_criteria: AC2: dependent\n- verification: echo ok\n\
         ### T003\n- depends_on: []\n- scope: {indep}\n\
         - acceptance_criteria: AC3: independent\n- verification: echo ok\n"
    ));
    let fp1 = h.task_fp("T001");
    let fp2 = h.task_fp("T002");
    let fp3 = h.task_fp("T003");

    let pin_dispatch_times = |agent: &str, recorded: &str, exited: &str| {
        let path = fs::read_dir(h.run_dir.join("dispatches"))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .find(|path| {
                fs::read_to_string(path)
                    .unwrap()
                    .contains(&format!("agent_id={agent}\n"))
            })
            .unwrap();
        let record = fs::read_to_string(&path).unwrap();
        let start = record
            .lines()
            .find(|line| line.starts_with("recorded_at_utc="))
            .unwrap();
        let stamp = record
            .lines()
            .find(|line| line.starts_with("exited_at_utc="))
            .unwrap();
        write_lf(
            &path,
            &record
                .replace(start, &format!("recorded_at_utc={recorded}"))
                .replace(stamp, &format!("exited_at_utc={exited}")),
        );
    };

    // Original worker w1 at B reports rules/edition.txt ONLY via exit --read-paths.
    let (dc1, do1, de1) = h.dispatch_shared("T001", "w1", "1", &fp1, output);
    assert_eq!(dc1, 0, "{do1}\n{de1}");
    let (ec1, eo1, ee1) = h.dispatch_exit_with_reads("T001", "w1", true, "completed", rule);
    assert_eq!(ec1, 0, "{eo1}\n{ee1}");
    pin_dispatch_times("w1", "2026-01-01T00:00:00Z", "2026-01-01T00:00:01Z");

    let out_o = h.commit_file(output, "v1-out\n", "T001 output at O");
    assert_eq!(h.verify_task(&h.repo, "T001", "echo ok", output).0, 0);
    let rcpt = h.receipt_path("T001");
    let header = h.progress_header(&base, "1");
    let mk_progress = |t_base: &str, commit: &str, agent: &str, dpv: &str, dfp: &str| {
        let r1 = progress_row(
            "T001",
            "completed",
            "SHARED_DISJOINT_WRITES",
            &root,
            t_base,
            output,
            commit,
            &rcpt,
            "PASS",
            "integrated",
            &fp1,
            agent,
            dpv,
            dfp,
        );
        let r2 = pending_row("T002", &root, commit, down, &fp2);
        let r3 = pending_row("T003", &root, commit, indep, &fp3);
        format!("{header}{r1}{r2}{r3}")
    };

    // Baseline: T001 valid, T002 and T003 eligible.
    h.write_progress(&mk_progress(&base, &out_o, "w1", "1", &fp1));
    let (_, j_ok, raw_ok) = h.run_check_json(&[]);
    assert_eq!(
        json_str_array(&j_ok, "valid_completed_work"),
        vec!["T001"],
        "{raw_ok}"
    );
    let elig_ok = json_str_array(&j_ok, "eligible_candidates");
    assert!(
        elig_ok.contains(&"T002".to_string()) && elig_ok.contains(&"T003".to_string()),
        "{raw_ok}"
    );

    // Input drift at D (B < O < D): T001 becomes stale, T002 blocked, T003 still eligible.
    let drift_d = h.commit_file(rule, "v2\n", "rule drift at D");
    let (_, j_drift, raw_drift) = h.run_check_json(&[]);
    assert!(
        json_str_array(&j_drift, "valid_completed_work").is_empty(),
        "{raw_drift}"
    );
    assert!(
        json_str_array(&j_drift, "stale_or_unproven_work")
            .iter()
            .any(|s| s.starts_with("T001:") && s.contains(rule)),
        "{raw_drift}"
    );
    let elig_drift = json_str_array(&j_drift, "eligible_candidates");
    assert!(
        !elig_drift.contains(&"T002".to_string()) && elig_drift.contains(&"T003".to_string()),
        "{raw_drift}"
    );

    // Dispatch retry w2 from D and exit completed without new output, reads, or receipt.
    let (dc2, do2, de2) = h.dispatch_shared("T001", "w2", "1", &fp1, output);
    assert_eq!(dc2, 0, "{do2}\n{de2}");
    assert_eq!(h.dispatch_exit("T001", "w2", true, "completed").0, 0);
    pin_dispatch_times("w2", "2026-01-01T00:00:02Z", "2026-01-01T00:00:03Z");

    let dfp = retry_dfp.unwrap_or(&fp1);
    h.write_progress(&mk_progress(&base, &out_o, retry_agent, retry_dpv, dfp));
    let (_, j_retry, raw_retry) = h.run_check_json(&[]);
    assert!(
        !json_str_array(&j_retry, "valid_completed_work")
            .iter()
            .any(|id| id == "T001"),
        "{slug}: retry must not recertify older output O: {raw_retry}"
    );
    assert!(
        json_str_array(&j_retry, "stale_or_unproven_work")
            .iter()
            .any(|s| s.starts_with("T001:")),
        "{slug}: expected T001 in stale_or_unproven_work: {raw_retry}"
    );
    let elig_retry = json_str_array(&j_retry, "eligible_candidates");
    assert!(
        !elig_retry.contains(&"T002".to_string()),
        "{slug}: T002 must remain blocked: {raw_retry}"
    );
    assert!(
        elig_retry.contains(&"T003".to_string()),
        "{slug}: T003 must remain eligible: {raw_retry}"
    );

    if expect_fresh_retry_pass {
        // Positive control: genuinely fresh output O2 > D with fresh receipt passes.
        let out_o2 = h.commit_file(output, "v2-out\n", "fresh retry output at O2");
        assert_eq!(h.verify_task(&h.repo, "T001", "echo ok", output).0, 0);
        h.write_progress(&mk_progress(&drift_d, &out_o2, "w2", "1", &fp1));
        let (_, j_fresh, raw_fresh) = h.run_check_json(&[]);
        assert_eq!(
            json_str_array(&j_fresh, "valid_completed_work"),
            vec!["T001"],
            "{slug}: valid fresh retry must pass: {raw_fresh}"
        );
        let elig_fresh = json_str_array(&j_fresh, "eligible_candidates");
        assert!(
            elig_fresh.contains(&"T002".to_string()) && elig_fresh.contains(&"T003".to_string()),
            "{slug}: T002 and T003 must unlock after fresh retry: {raw_fresh}"
        );
    }
}

#[test]
fn pr104r8_ship_retry_cannot_recertify_older_output_without_identity() {
    run_pr104r8_shared_retry_scenario("pr104r8-no-id", "none", "none", Some("none"), false);
}

#[test]
fn pr104r8_ship_retry_cannot_recertify_older_output_with_new_worker() {
    run_pr104r8_shared_retry_scenario("pr104r8-new-worker", "w2", "1", None, true);
}

#[test]
fn pr104r8_sibling_proof_lifecycle_matrix() {
    let pin_times = |h: &RunHarness, agent: &str, recorded: &str, exited: &str| {
        let path = fs::read_dir(h.run_dir.join("dispatches"))
            .unwrap()
            .map(|e| e.unwrap().path())
            .find(|p| {
                fs::read_to_string(p)
                    .unwrap()
                    .contains(&format!("agent_id={agent}\n"))
            })
            .unwrap();
        let raw = fs::read_to_string(&path).unwrap();
        let rec_line = raw
            .lines()
            .find(|l| l.starts_with("recorded_at_utc="))
            .unwrap();
        let exit_line = raw
            .lines()
            .find(|l| l.starts_with("exited_at_utc="))
            .unwrap();
        write_lf(
            &path,
            &raw.replace(rec_line, &format!("recorded_at_utc={recorded}"))
                .replace(exit_line, &format!("exited_at_utc={exited}")),
        );
    };

    // 1. Output AT dispatch base (O == rec.base_sha) with dirty input drift: both explicit w2 and cleared identity reject.
    for (label, agent, dpv, use_fp) in [
        ("at_base_new_worker", "w2", "1", true),
        ("at_base_no_id", "none", "none", false),
    ] {
        let h = RunHarness::new(&format!("r8-sib-{label}"), "ship");
        let rule = "rules/edition.txt";
        let output = "src/edition.rs";
        h.commit_file(rule, "v1\n", "seed rule");
        h.commit_file("src/down.rs", "d\n", "seed down");
        h.commit_file("src/indep.rs", "i\n", "seed indep");
        let b = h.commit_file(output, "v1\n", "seed out");
        let root = h.repo_str();
        h.write_plan(&format!(
            "# AtBase\n- plan_id: test-plan\n- version: 1\n## Tasks\n\
             ### T001\n- depends_on: []\n- scope: {output}\n- acceptance_criteria: AC1: out\n- verification: echo ok\n\
             ### T002\n- depends_on: [T001]\n- scope: src/down.rs\n- acceptance_criteria: AC2: down\n- verification: echo ok\n\
             ### T003\n- depends_on: []\n- scope: src/indep.rs\n- acceptance_criteria: AC3: indep\n- verification: echo ok\n"
        ));
        let fp1 = h.task_fp("T001");
        let fp2 = h.task_fp("T002");
        let fp3 = h.task_fp("T003");
        assert_eq!(h.dispatch_shared("T001", "w1", "1", &fp1, output).0, 0);
        assert_eq!(
            h.dispatch_exit_with_reads("T001", "w1", true, "completed", rule)
                .0,
            0
        );
        pin_times(&h, "w1", "2026-01-01T00:00:00Z", "2026-01-01T00:00:01Z");
        let out_o = h.commit_file(output, "v2\n", "output at O");
        assert_eq!(h.verify_task(&h.repo, "T001", "echo ok", output).0, 0);
        // Dirty rule change at HEAD = O, then retry w2 dispatched at O.
        write_lf(&h.repo.join(rule), "dirty-v2\n");
        assert_eq!(h.dispatch_shared("T001", "w2", "1", &fp1, output).0, 0);
        assert_eq!(h.dispatch_exit("T001", "w2", true, "completed").0, 0);
        pin_times(&h, "w2", "2026-01-01T00:00:02Z", "2026-01-01T00:00:03Z");
        let dfp = if use_fp { fp1.as_str() } else { "none" };
        let hdr = h.progress_header(&b, "1");
        let r1 = progress_row(
            "T001",
            "completed",
            "SHARED_DISJOINT_WRITES",
            &root,
            &b,
            output,
            &out_o,
            &h.receipt_path("T001"),
            "PASS",
            "integrated",
            &fp1,
            agent,
            dpv,
            dfp,
        );
        let r2 = pending_row("T002", &root, &out_o, "src/down.rs", &fp2);
        let r3 = pending_row("T003", &root, &out_o, "src/indep.rs", &fp3);
        h.write_progress(&format!("{hdr}{r1}{r2}{r3}"));
        let (_, j, raw) = h.run_check_json(&[]);
        assert!(
            json_str_array(&j, "valid_completed_work").is_empty(),
            "{label}: {raw}"
        );
        let elig = json_str_array(&j, "eligible_candidates");
        assert!(!elig.contains(&"T002".to_string()), "{label}: {raw}");
        assert!(elig.contains(&"T003".to_string()), "{label}: {raw}");
    }

    // 2. Research Ship stage G (commit-bearing) retry with explicit new worker cannot recertify O < D.
    {
        let h = RunHarness::new("r8-sib-research-g", "research-ship");
        let rule = "rules/edition.txt";
        let out_f = "docs/u1.md";
        h.commit_file("sources/s1.md", "s1\n", "seed s1");
        h.commit_file(rule, "v1\n", "seed rule");
        h.commit_file("docs/u2.md", "u2\n", "seed u2");
        let base = h.commit_file(out_f, "v1\n", "seed u1");
        let root = h.repo_str();
        h.write_plan(
            "# Research Plan: R8 G\n- plan_id: test-plan\n- version: 1\n## Units\n\
             ### U001\n- question: q1\n- depends_on: []\n- required_sources: S001\n- owned_files: docs/u1.md\n\
             - acceptance_criteria: AC1: ok\n- verification: echo ok\n- implication: impl\n\
             ### U002\n- question: q2\n- depends_on: [U001@G]\n- owned_files: docs/u2.md\n\
             - acceptance_criteria: AC2: ok\n- verification: echo ok\n- implication: impl\n",
        );
        h.write_manifest("s1", "sources/s1.md");
        h.write_evidence_index(&evidence_index(&[(
            "S001",
            "sources/s1.md",
            "evidence/s1.manifest",
        )]));
        let ev_path = h.run_dir.join("evidence-index.md");
        let fp1 = h.plan_fp_for(&h.plan_path(), Some(&ev_path), "U001");
        let fp2 = h.plan_fp_for(&h.plan_path(), Some(&ev_path), "U002");
        assert_eq!(
            h.dispatch_with_stage("U001", "rw1", "1", &fp1, "G", out_f)
                .0,
            0
        );
        assert_eq!(
            h.dispatch_exit_with_reads("U001", "rw1", true, "completed", rule)
                .0,
            0
        );
        pin_times(&h, "rw1", "2026-01-01T00:00:00Z", "2026-01-01T00:00:01Z");
        let out_o = h.commit_file(out_f, "v2\n", "u1 output at O");
        assert_eq!(h.verify_task(&h.repo, "U001", "echo ok", out_f).0, 0);
        let _d = h.commit_file(rule, "v2\n", "rule drift at D");
        assert_eq!(
            h.dispatch_with_stage("U001", "rw2", "1", &fp1, "G", out_f)
                .0,
            0
        );
        assert_eq!(h.dispatch_exit("U001", "rw2", true, "completed").0, 0);
        pin_times(&h, "rw2", "2026-01-01T00:00:02Z", "2026-01-01T00:00:03Z");

        let hdr = h.research_progress_header(&base, "1");
        let (pre, _) = hdr.split_once("## Units").unwrap();
        let rcpt = h.receipt_path("U001");
        let schema = include_str!("../workflows/references/research-ship-templates.md");
        let mut sl = schema.lines().skip_while(|l| *l != "## Units").skip(1);
        let th = sl.next().unwrap();
        let ts = sl.next().unwrap();
        h.write_progress(&format!(
            "{pre}## Units\n{th}\n{ts}\n\
             | U001 | completed | G | SHARED_DISJOINT_WRITES | {root} | {base} | {out_f} | integrated | ready | {fp1} | {out_o} | {rcpt} | PASS | rw2 | 1 | {fp1} | U001#2 |\n\
             | U002 | pending | G | SHARED_DISJOINT_WRITES | {root} | {out_o} | docs/u2.md | pending | draft | {fp2} | none | none | none | none | none | none | none |\n"
        ));
        let (_, j, raw) = h.run_check_json(&[]);
        assert!(
            json_str_array(&j, "valid_completed_work").is_empty(),
            "{raw}"
        );
        assert!(
            json_str_array(&j, "stale_or_unproven_work")
                .contains(&"U001:INCONSISTENT_DISPATCH_BASE_SHA".to_string()),
            "{raw}"
        );
        assert!(
            !json_str_array(&j, "eligible_candidates").contains(&"U002".to_string()),
            "{raw}"
        );
    }

    // 3. Transitive revocation (T001 -> T002 -> T003), refreshed approach metadata,
    //    multi-commit [O_old, O_new], explicit failed worker, and cancelled-only inline.
    {
        let h = RunHarness::new("r8-sib-trans-and-id", "ship");
        let rule = "rules/edition.txt";
        let out_f = "src/edition.rs";
        h.commit_file(rule, "v1\n", "seed rule");
        h.commit_file("src/t2.rs", "2\n", "seed t2");
        h.commit_file("src/t3.rs", "3\n", "seed t3");
        h.commit_file("src/t4.rs", "4\n", "seed t4");
        let b = h.commit_file(out_f, "v1\n", "seed out");
        let root = h.repo_str();
        h.write_plan(&format!(
            "# Transitive\n- plan_id: test-plan\n- version: 1\n## Tasks\n\
             ### T001\n- depends_on: []\n- scope: {out_f}\n- acceptance_criteria: AC1: out\n- verification: echo ok\n\
             ### T002\n- depends_on: [T001]\n- scope: src/t2.rs\n- acceptance_criteria: AC2: t2\n- verification: echo ok\n\
             ### T003\n- depends_on: [T002]\n- scope: src/t3.rs\n- acceptance_criteria: AC3: t3\n- verification: echo ok\n\
             ### T004\n- depends_on: []\n- scope: src/t4.rs\n- acceptance_criteria: AC4: t4\n- verification: echo ok\n"
        ));
        let fp1 = h.task_fp("T001");
        let fp2 = h.task_fp("T002");
        let fp3 = h.task_fp("T003");
        let fp4 = h.task_fp("T004");
        assert_eq!(h.dispatch_shared("T001", "w1", "1", &fp1, out_f).0, 0);
        assert_eq!(
            h.dispatch_exit_with_reads("T001", "w1", true, "completed", rule)
                .0,
            0
        );
        pin_times(&h, "w1", "2026-01-01T00:00:00Z", "2026-01-01T00:00:01Z");
        let o_old = h.commit_file(out_f, "v1-old\n", "old output");
        let d = h.commit_file(rule, "v2\n", "drift at D");
        assert_eq!(h.dispatch_shared("T001", "w2", "1", &fp1, out_f).0, 0);
        assert_eq!(h.dispatch_exit("T001", "w2", true, "completed").0, 0);
        pin_times(&h, "w2", "2026-01-01T00:00:02Z", "2026-01-01T00:00:03Z");
        let o_new = h.commit_file(out_f, "v2-new\n", "new output");
        assert_eq!(h.verify_task(&h.repo, "T001", "echo ok", out_f).0, 0);

        let hdr = h.progress_header(&b, "1");
        let rcpt = h.receipt_path("T001");
        let t2_row = pending_row("T002", &root, &o_new, "src/t2.rs", &fp2);
        let t3_row = pending_row("T003", &root, &o_new, "src/t3.rs", &fp3);
        let t4_row = pending_row("T004", &root, &o_new, "src/t4.rs", &fp4);
        // Multi-commit [o_old, o_new] where o_old < w2.base_sha (D) < o_new fails closed and revokes T002 & T003 transitively.
        let r1_multi = done_row(
            "T001",
            &root,
            &b,
            out_f,
            &format!("{o_old},{o_new}"),
            &rcpt,
            &fp1,
            "w2",
        );
        let refreshed_approach = format!(
            "\n## Approach\n| task_id | readiness | plan_version | approach_at_sha | spec_fingerprint | watched_paths |\n|---|---|---|---|---|---|\n| T001 | ready | 1 | {d} | {fp1} | none |\n"
        );
        h.write_progress(&format!(
            "{hdr}{r1_multi}{t2_row}{t3_row}{t4_row}{refreshed_approach}"
        ));
        let (_, j, raw) = h.run_check_json(&[]);
        assert!(
            json_str_array(&j, "valid_completed_work").is_empty(),
            "{raw}"
        );
        assert!(
            json_str_array(&j, "stale_or_unproven_work")
                .contains(&"T001:INCONSISTENT_DISPATCH_BASE_SHA".to_string()),
            "{raw}"
        );
        let aff = json_str_array(&j, "affected_transitive_deps");
        assert!(
            aff.iter().any(|s| s.starts_with("T002:"))
                && aff.iter().any(|s| s.starts_with("T003:")),
            "expected T002 and T003 in affected_transitive_deps: {raw}"
        );
        let elig = json_str_array(&j, "eligible_candidates");
        assert!(
            !elig.contains(&"T002".to_string())
                && !elig.contains(&"T003".to_string())
                && elig.contains(&"T004".to_string()),
            "{raw}"
        );

        // Explicit failed worker attribution with zero completed dispatches fails closed;
        // cancelled-only history with inline remains valid.
        let h_fail = RunHarness::new("r8-sib-failed-worker", "ship");
        h_fail.commit_file(out_f, "v1\n", "seed");
        let bf = h_fail.head_sha();
        let rf = h_fail.repo_str();
        h_fail.write_plan(&ship_plan("Failed", "1", &[("T001", "", out_f, "out")]));
        let fpf = h_fail.task_fp("T001");
        assert_eq!(
            h_fail
                .dispatch_shared("T001", "w-failed", "1", &fpf, out_f)
                .0,
            0
        );
        assert_eq!(
            h_fail.dispatch_exit("T001", "w-failed", true, "failed").0,
            0
        );
        let cf = h_fail.commit_file(out_f, "v2\n", "out");
        assert_eq!(
            h_fail.verify_task(&h_fail.repo, "T001", "echo ok", out_f).0,
            0
        );
        let hf = h_fail.progress_header(&bf, "1");
        let rf_bad = done_row(
            "T001",
            &rf,
            &bf,
            out_f,
            &cf,
            &h_fail.receipt_path("T001"),
            &fpf,
            "w-failed",
        );
        h_fail.write_progress(&format!("{hf}{rf_bad}"));
        let (_, jf, rawf) = h_fail.run_check_json(&[]);
        assert!(
            json_str_array(&jf, "stale_or_unproven_work")
                .contains(&"T001:UNPROVEN_SHIP_DISPATCH".to_string()),
            "{rawf}"
        );
        // Finding 2 regression: partial identity (impl_agent=none, dpv/dfp set) also fails closed.
        let rf_partial = done_row(
            "T001",
            &rf,
            &bf,
            out_f,
            &cf,
            &h_fail.receipt_path("T001"),
            &fpf,
            "none",
        );
        h_fail.write_progress(&format!("{hf}{rf_partial}"));
        let (_, jp, rawp) = h_fail.run_check_json(&[]);
        assert!(
            json_str_array(&jp, "stale_or_unproven_work")
                .contains(&"T001:UNPROVEN_SHIP_DISPATCH".to_string()),
            "partial identity with failed-only history must fail closed: {rawp}"
        );
        assert!(
            !json_str_array(&jp, "valid_completed_work").contains(&"T001".to_string()),
            "partial identity with failed-only history must not be valid: {rawp}"
        );
        let rf_ok = done_row(
            "T001",
            &rf,
            &bf,
            out_f,
            &cf,
            &h_fail.receipt_path("T001"),
            &fpf,
            "inline",
        );
        h_fail.write_progress(&format!("{hf}{rf_ok}"));
        let (_, ji, rawi) = h_fail.run_check_json(&[]);
        assert_eq!(
            json_str_array(&ji, "valid_completed_work"),
            vec!["T001"],
            "{rawi}"
        );
    }

    // 4. Positive control: valid uncommitted output_ready and isolated output awaiting integration.
    {
        let h = RunHarness::new("r8-sib-uncommitted-iso", "ship");
        let out_f = "src/edition.rs";
        let b = h.commit_file(out_f, "v1\n", "seed");
        let root = h.repo_str();
        h.write_plan(&ship_plan("Ctrl", "1", &[("T001", "", out_f, "out")]));
        let fp1 = h.task_fp("T001");
        write_lf(&h.repo.join(out_f), "v2-uncommitted\n");
        assert_eq!(h.verify_task(&h.repo, "T001", "echo ok", out_f).0, 0);
        let hdr = h.progress_header(&b, "1");
        let r1 = progress_row(
            "T001",
            "in_progress",
            "SHARED_DISJOINT_WRITES",
            &root,
            &b,
            out_f,
            "none",
            &h.receipt_path("T001"),
            "PASS",
            "output_ready",
            &fp1,
            "inline",
            "none",
            "none",
        );
        h.write_progress(&format!("{hdr}{r1}"));
        let (_, j, raw) = h.run_check_json(&[]);
        assert!(
            json_str_array(&j, "stale_or_unproven_work").is_empty(),
            "valid uncommitted output_ready must not fail: {raw}"
        );

        let h_iso = RunHarness::new("r8-sib-iso-await", "ship");
        let bi = h_iso.commit_file(out_f, "v1\n", "seed");
        h_iso.write_plan(&ship_plan("IsoCtrl", "1", &[("T001", "", out_f, "out")]));
        let fpi = h_iso.task_fp("T001");
        let wt_iso = h_iso.add_worktree("r8-iso-wt", "feat/r8-iso");
        let wt_iso_s = wt_iso.to_string_lossy().replace('\\', "/");
        assert_eq!(
            h_iso
                .dispatch_record(
                    "T001",
                    "wi",
                    "1",
                    &fpi,
                    "ISOLATED_WRITES",
                    &wt_iso,
                    out_f,
                    ""
                )
                .0,
            0
        );
        let ci = RunHarness::commit_file_in(&wt_iso, out_f, "v2-iso\n", "iso out");
        assert_eq!(h_iso.verify_task(&wt_iso, "T001", "echo ok", out_f).0, 0);
        assert_eq!(h_iso.dispatch_exit("T001", "wi", true, "completed").0, 0);
        let hi = h_iso.progress_header(&bi, "1");
        let ri = progress_row(
            "T001",
            "completed",
            "ISOLATED_WRITES",
            &wt_iso_s,
            &bi,
            out_f,
            &ci,
            &h_iso.receipt_path("T001"),
            "PASS",
            "output_ready",
            &fpi,
            "wi",
            "1",
            &fpi,
        );
        h_iso.write_progress(&format!("{hi}{ri}"));
        let (_, jiso, rawiso) = h_iso.run_check_json(&[]);
        assert!(
            json_str_array(&jiso, "integration_prereqs")
                .iter()
                .any(|s| s.starts_with("integrate:T001:")),
            "isolated output awaiting integration must stay tracked: {rawiso}"
        );
        assert!(
            json_str_array(&jiso, "stale_or_unproven_work").is_empty(),
            "isolated output awaiting integration must not be stale: {rawiso}"
        );
    }

    // 5. Finding 1 regression: same-base pre-drift retry with omitted impl_agent must not drop earlier worker read_paths.
    {
        let h = RunHarness::new("r8-sib-same-base-retry", "ship");
        let rule = "rules/edition.txt";
        let out_f = "src/edition.rs";
        let down_f = "src/down.rs";
        h.commit_file(rule, "v1\n", "seed rule");
        let b = h.commit_file(out_f, "v1\n", "seed out");
        let root = h.repo_str();
        h.write_plan(&ship_plan(
            "SameBaseRetry",
            "1",
            &[("T001", "", out_f, "out"), ("T002", "T001", down_f, "down")],
        ));
        let fp1 = h.task_fp("T001");
        assert_eq!(
            h.dispatch_record(
                "T001",
                "w1",
                "1",
                &fp1,
                "SHARED_DISJOINT_WRITES",
                &h.repo,
                out_f,
                ""
            )
            .0,
            0
        );
        assert_eq!(
            h.dispatch_exit_with_reads("T001", "w1", true, "completed", rule)
                .0,
            0
        );
        pin_times(&h, "w1", "2026-01-01T00:00:00Z", "2026-01-01T00:00:01Z");
        assert_eq!(
            h.dispatch_record(
                "T001",
                "w2",
                "1",
                &fp1,
                "SHARED_DISJOINT_WRITES",
                &h.repo,
                out_f,
                ""
            )
            .0,
            0
        );
        assert_eq!(h.dispatch_exit("T001", "w2", true, "completed").0, 0);
        pin_times(&h, "w2", "2026-01-01T00:00:00Z", "2026-01-01T00:00:02Z");

        let out_o = h.commit_file(out_f, "v2\n", "worker output O");
        assert_eq!(h.verify_task(&h.repo, "T001", "echo ok", out_f).0, 0);
        let _drift_d = h.commit_file(rule, "v2\n", "rule drift D");

        let hdr = h.progress_header(&b, "1");
        let r1 = done_row(
            "T001",
            &root,
            &b,
            out_f,
            &out_o,
            &h.receipt_path("T001"),
            &fp1,
            "none",
        );
        h.write_progress(&format!("{hdr}{r1}"));
        let (_, j, raw) = h.run_check_json(&[]);
        assert!(
            json_str_array(&j, "stale_or_unproven_work")
                .iter()
                .any(|s| s.starts_with("T001:") && s.contains(rule)),
            "same-base pre-drift retry must preserve w1 read_paths and mark T001 stale: {raw}"
        );
        assert!(
            !json_str_array(&j, "valid_completed_work").contains(&"T001".to_string()),
            "T001 must be excluded from valid_completed_work: {raw}"
        );
        assert!(
            !json_str_array(&j, "eligible_candidates").contains(&"T002".to_string()),
            "T002 must remain blocked: {raw}"
        );
    }

    // 6. SEC-01 regression: SHARED_READ_ONLY retry at HEAD == O cannot bypass csha != rec.base_sha.
    {
        let h = RunHarness::new("r8-sec01-ro-retry", "ship");
        let rule = "rules/edition.txt";
        let out_f = "src/edition.rs";
        let down_f = "src/down.rs";
        h.commit_file(rule, "v1\n", "seed rule");
        let b = h.commit_file(out_f, "v1\n", "seed out");
        let root = h.repo_str();
        h.write_plan(&ship_plan(
            "Sec01RoRetry",
            "1",
            &[("T001", "", out_f, "out"), ("T002", "T001", down_f, "down")],
        ));
        let fp1 = h.task_fp("T001");
        assert_eq!(
            h.dispatch_record(
                "T001",
                "w1",
                "1",
                &fp1,
                "SHARED_DISJOINT_WRITES",
                &h.repo,
                out_f,
                ""
            )
            .0,
            0
        );
        assert_eq!(
            h.dispatch_exit_with_reads("T001", "w1", true, "completed", rule)
                .0,
            0
        );
        pin_times(&h, "w1", "2026-01-01T00:00:00Z", "2026-01-01T00:00:01Z");
        let out_o = h.commit_file(out_f, "v2\n", "worker output O");
        assert_eq!(h.verify_task(&h.repo, "T001", "echo ok", out_f).0, 0);
        // Dirty rules/edition.txt at HEAD == O so T001 becomes stale.
        write_lf(&h.repo.join(rule), "v2-dirty\n");
        assert_eq!(
            h.dispatch_record("T001", "w2", "1", &fp1, "SHARED_READ_ONLY", &h.repo, "", "")
                .0,
            0
        );
        assert_eq!(h.dispatch_exit("T001", "w2", true, "completed").0, 0);
        pin_times(&h, "w2", "2026-01-01T00:00:02Z", "2026-01-01T00:00:03Z");
        let hdr = h.progress_header(&b, "1");
        let r1 = progress_row(
            "T001",
            "completed",
            "SHARED_READ_ONLY",
            &root,
            &b,
            out_f,
            &out_o,
            &h.receipt_path("T001"),
            "PASS",
            "integrated",
            &fp1,
            "w2",
            "1",
            &fp1,
        );
        h.write_progress(&format!("{hdr}{r1}"));
        let (_, j, raw) = h.run_check_json(&[]);
        assert!(
            json_str_array(&j, "stale_or_unproven_work")
                .contains(&"T001:INCONSISTENT_DISPATCH_BASE_SHA".to_string()),
            "SEC-01: SHARED_READ_ONLY retry on commit-bearing row must fail closed: {raw}"
        );
        assert!(
            !json_str_array(&j, "valid_completed_work").contains(&"T001".to_string()),
            "SEC-01: T001 must not enter valid_completed_work: {raw}"
        );
        assert!(
            !json_str_array(&j, "eligible_candidates").contains(&"T002".to_string()),
            "SEC-01: T002 must remain blocked: {raw}"
        );
    }

    // 7a. SEC-02a regression: Ship uncommitted output_ready cannot reuse pre-drift receipt after retry at D.
    {
        let h = RunHarness::new("r8-sec02a-output-ready", "ship");
        let rule = "rules/edition.txt";
        let out_f = "src/edition.rs";
        let down_f = "src/down.rs";
        h.commit_file(rule, "v1\n", "seed rule");
        let b = h.commit_file(out_f, "v1\n", "seed out");
        let root = h.repo_str();
        h.write_plan(&format!(
            "# Sec02a\n- plan_id: test-plan\n- version: 1\n## Tasks\n\
             ### T001\n- depends_on: []\n- scope: {out_f}\n\
             - acceptance_criteria: AC1: out\n- verification: echo ok\n\
             ### T002\n- depends_on: [T001@output_ready]\n- scope: {down_f}\n\
             - acceptance_criteria: AC2: down\n- verification: echo ok\n"
        ));
        let fp1 = h.task_fp("T001");
        assert_eq!(
            h.dispatch_record(
                "T001",
                "w1",
                "1",
                &fp1,
                "SHARED_DISJOINT_WRITES",
                &h.repo,
                out_f,
                ""
            )
            .0,
            0
        );
        write_lf(&h.repo.join(out_f), "v2-uncommitted\n");
        assert_eq!(h.verify_task(&h.repo, "T001", "echo ok", out_f).0, 0);
        assert_eq!(
            h.dispatch_exit_with_reads("T001", "w1", true, "completed", rule)
                .0,
            0
        );
        pin_times(&h, "w1", "2026-01-01T00:00:00Z", "2026-01-01T00:00:01Z");
        let _drift_d = h.commit_file(rule, "v2\n", "rule drift D");
        assert_eq!(
            h.dispatch_record(
                "T001",
                "w2",
                "1",
                &fp1,
                "SHARED_DISJOINT_WRITES",
                &h.repo,
                out_f,
                ""
            )
            .0,
            0
        );
        assert_eq!(h.dispatch_exit("T001", "w2", true, "completed").0, 0);
        pin_times(&h, "w2", "2026-01-01T00:00:02Z", "2026-01-01T00:00:03Z");
        let hdr = h.progress_header(&b, "1");
        let r1 = progress_row(
            "T001",
            "in_progress",
            "SHARED_DISJOINT_WRITES",
            &root,
            &b,
            out_f,
            "none",
            &h.receipt_path("T001"),
            "PASS",
            "output_ready",
            &fp1,
            "w2",
            "1",
            &fp1,
        );
        h.write_progress(&format!("{hdr}{r1}"));
        let (_, j, raw) = h.run_check_json(&[]);
        assert!(
            json_str_array(&j, "stale_or_unproven_work").iter().any(|s| {
                s.starts_with("T001:")
                    && (s.contains("receipt_predates_dispatch")
                        || s.contains("VERIFY_ATTEMPT_MISMATCH"))
            }),
            "SEC-02a: pre-drift receipt must fail chronology or superseded attempt check after retry at D: {raw}"
        );
        let awaits_integration = |report: &JsonValue| {
            report
                .get("blocked_tasks")
                .and_then(JsonValue::as_array)
                .expect("run-check emits blocked_tasks")
                .iter()
                .any(|b| {
                    json_str(b, "id") == "T001" && json_str(b, "reason") == "AWAITING_INTEGRATION"
                })
        };
        let downstream_eligible = |report: &JsonValue| {
            report
                .get("eligible_candidates")
                .and_then(JsonValue::as_array)
                .expect("run-check emits eligible_candidates")
                .iter()
                .any(|id| id.as_str() == Some("T002"))
        };
        assert!(!awaits_integration(&j), "stale T001 output: {raw}");
        assert!(!downstream_eligible(&j), "T002 must remain blocked: {raw}");

        // A committed output from the retry with its own fresh receipt is
        // observable as output_ready, unlike the stale uncommitted output.
        let retry_commit = h.commit_file(out_f, "v3\n", "verified retry output");
        let (vc, vo, ve) = h.verify_task(&h.repo, "T001", "echo ok", out_f);
        assert_eq!(vc, 0, "{vo}\n{ve}");
        let fresh_row = progress_row(
            "T001",
            "completed",
            "SHARED_DISJOINT_WRITES",
            &root,
            &b,
            out_f,
            &retry_commit,
            &h.receipt_path("T001"),
            "PASS",
            "output_ready",
            &fp1,
            "w2",
            "1",
            &fp1,
        );
        h.write_progress(&format!("{hdr}{fresh_row}"));
        let (_, fresh, fresh_raw) = h.run_check_json(&[]);
        assert!(awaits_integration(&fresh), "fresh T001 output: {fresh_raw}");
        assert!(
            downstream_eligible(&fresh),
            "T002 @output_ready: {fresh_raw}"
        );
    }

    // 7b. SEC-02b regression: ResearchShip commit-less stage D retry retains prior completed read_paths.
    {
        let h = RunHarness::new("r8-sec02b-rs-d", "research-ship");
        let rule = "rules/edition.txt";
        h.commit_file("sources/s1.md", "v1\n", "seed source");
        let b = h.commit_file(rule, "v1\n", "seed rule");
        let root = h.repo_str();
        h.write_plan(
            "# Research Plan: sec02b\n- plan_id: test-plan\n- version: 1\n## Units\n\
             ### U001\n- question: Which edition applies?\n- depends_on: []\n\
             - required_sources: S001\n- owned_files: docs/u1.md\n\
             - acceptance_criteria: AC1: edition identified\n- verification: echo ok\n- implication: internal-only\n\
             ### U002\n- question: What changed?\n- depends_on: [U001@D]\n- owned_files: docs/u2.md\n\
             - acceptance_criteria: AC1: changes summarized\n- verification: echo ok\n- implication: internal-only\n",
        );
        h.write_manifest("s1", "sources/s1.md");
        h.write_evidence_index(&evidence_index(&[(
            "S001",
            "sources/s1.md",
            "evidence/s1.manifest",
        )]));
        let ev_path = h.run_dir.join("evidence-index.md");
        let fp = h.plan_fp_for(&h.plan_path(), Some(&ev_path), "U001");
        assert_eq!(
            h.dispatch_with_stage("U001", "rw1", "1", &fp, "D", "docs/u1.md")
                .0,
            0
        );
        assert_eq!(
            h.dispatch_exit_with_reads("U001", "rw1", true, "completed", rule)
                .0,
            0
        );
        pin_times(&h, "rw1", "2026-01-01T00:00:00Z", "2026-01-01T00:00:01Z");
        assert_eq!(
            h.dispatch_with_stage("U001", "rw2", "1", &fp, "D", "docs/u1.md")
                .0,
            0
        );
        assert_eq!(h.dispatch_exit("U001", "rw2", true, "completed").0, 0);
        pin_times(&h, "rw2", "2026-01-01T00:00:02Z", "2026-01-01T00:00:03Z");
        let _drift_d = h.commit_file(rule, "v2\n", "rule drift D");
        let hdr = h.research_progress_header(&b, "1");
        let (pre, _) = hdr.split_once("## Units").unwrap();
        let pre = pre.replace("- mode: standard", "- mode: research-only");
        let progress = format!(
            "{pre}## Units\n\
             | id | status | phase | exec_mode | worker_root | base_sha | scope | integration | readiness | unit_spec_fingerprint | commit_shas | evidence_refs | review | impl_agent | dispatch_plan_version | dispatch_fingerprint |\n\
             | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |\n\
             | U001 | completed | D | SHARED_DISJOINT_WRITES | {root} | {b} | docs/u1.md | integrated | ready | {fp} | none | evidence/s1.manifest | PASS | rw2 | 1 | {fp} |\n\
             | U002 | pending | C | SHARED_READ_ONLY | {root} | {b} | docs/u2.md | pending | draft | none | none | none | none | none | none | none |\n"
        );
        h.write_progress(&progress);
        let (_, j, raw) = h.run_check_json(&[]);
        assert!(
            json_str_array(&j, "stale_or_unproven_work")
                .iter()
                .any(|s| s.starts_with("U001:") && s.contains(rule)),
            "SEC-02b: ResearchShip stage D retry must retain rw1 read_paths: {raw}"
        );
        assert!(
            json_str_array(&j, "valid_completed_work").is_empty(),
            "SEC-02b: U001 must not enter valid_completed_work: {raw}"
        );
        assert!(
            !json_str_array(&j, "eligible_candidates").contains(&"U002".to_string()),
            "SEC-02b: U002 must remain blocked: {raw}"
        );
    }

    // 8. SEC-03 regression: same-base retry across selective replan retains prior valid version read_paths.
    {
        let h = RunHarness::new("r8-sec03-replan-retry", "ship");
        let rule = "rules/edition.txt";
        let out_f = "src/edition.rs";
        let down_f = "src/down.rs";
        h.commit_file(rule, "v1\n", "seed rule");
        let b = h.commit_file(out_f, "v1\n", "seed out");
        let root = h.repo_str();
        h.write_plan(&ship_plan(
            "Sec03Replan",
            "1",
            &[("T001", "", out_f, "out"), ("T002", "T001", down_f, "down")],
        ));
        let fp1 = h.task_fp("T001");
        assert_eq!(
            h.dispatch_record(
                "T001",
                "w1",
                "1",
                &fp1,
                "SHARED_DISJOINT_WRITES",
                &h.repo,
                out_f,
                ""
            )
            .0,
            0
        );
        assert_eq!(
            h.dispatch_exit_with_reads("T001", "w1", true, "completed", rule)
                .0,
            0
        );
        pin_times(&h, "w1", "2026-01-01T00:00:00Z", "2026-01-01T00:00:01Z");
        // Selective replan bumps plan version to 2 without changing T001 contract fp.
        h.write_plan(&ship_plan(
            "Sec03Replan",
            "2",
            &[("T001", "", out_f, "out"), ("T002", "T001", down_f, "down")],
        ));
        assert_eq!(h.task_fp("T001"), fp1);
        assert_eq!(
            h.dispatch_record(
                "T001",
                "w2",
                "2",
                &fp1,
                "SHARED_DISJOINT_WRITES",
                &h.repo,
                out_f,
                ""
            )
            .0,
            0
        );
        assert_eq!(h.dispatch_exit("T001", "w2", true, "completed").0, 0);
        pin_times(&h, "w2", "2026-01-01T00:00:00Z", "2026-01-01T00:00:02Z");
        let out_o = h.commit_file(out_f, "v2\n", "worker output O");
        assert_eq!(h.verify_task(&h.repo, "T001", "echo ok", out_f).0, 0);
        let _drift_d = h.commit_file(rule, "v2\n", "rule drift D");
        let hdr = h.progress_header(&b, "2");
        let r1 = progress_row(
            "T001",
            "completed",
            "SHARED_DISJOINT_WRITES",
            &root,
            &b,
            out_f,
            &out_o,
            &h.receipt_path("T001"),
            "PASS",
            "integrated",
            &fp1,
            "none",
            "2",
            &fp1,
        );
        h.write_progress(&format!("{hdr}{r1}"));
        let (_, j, raw) = h.run_check_json(&[]);
        assert!(
            json_str_array(&j, "stale_or_unproven_work")
                .iter()
                .any(|s| s.starts_with("T001:") && s.contains(rule)),
            "SEC-03: same-base retry across selective replan must preserve w1 read_paths: {raw}"
        );
        assert!(
            !json_str_array(&j, "valid_completed_work").contains(&"T001".to_string()),
            "SEC-03: T001 must not enter valid_completed_work: {raw}"
        );
        assert!(
            !json_str_array(&j, "eligible_candidates").contains(&"T002".to_string()),
            "SEC-03: T002 must remain blocked: {raw}"
        );
    }
}

#[test]
fn dispatch_snapshot_keeps_inferred_reads_reserved_across_replan() {
    let h = RunHarness::new("dispatch-read-replan", "ship");
    let scope = "src/reader.rs";
    let input = "src/input.rs";
    h.commit_file(input, "input\n", "seed input");
    let late_input = "src/late.rs";
    h.commit_file(late_input, "late\n", "seed late input");
    let base = h.commit_file(scope, "reader\n", "seed reader");
    let tasks = [
        ("R", "", scope, "read input"),
        ("W", "", input, "write input"),
        ("L", "", late_input, "write late input"),
    ];
    let v1 = ship_plan("Read reservation", "1", &tasks).replace(
        "- scope: src/reader.rs",
        "- scope: src/reader.rs\n- consumed_outputs: src/input.rs",
    );
    h.write_plan(&v1);
    let fp_r = h.task_fp("R");
    let (code, out, err) = h.dispatch_record(
        "R",
        "reader",
        "1",
        &fp_r,
        "SHARED_DISJOINT_WRITES",
        &h.repo,
        scope,
        "",
    );
    assert_eq!(code, 0, "{out}\n{err}");

    h.write_plan(&ship_plan("Read reservation", "2", &tasks));
    let fp_w = h.task_fp("W");
    let header = h.progress_header(&base, "2");
    let root = h.repo_str();
    let reader = active_row("R", &root, &base, scope, &fp_r, "reader");
    let writer = pending_row("W", &root, &base, input, &fp_w);
    let fp_l = h.task_fp("L");
    let late_writer = pending_row("L", &root, &base, late_input, &fp_l);
    h.write_progress(&format!(
        "{header}{reader}{writer}{late_writer}## Approach\n### R\n- read_only_deps: {late_input}\n"
    ));

    let (_, _, raw) = h.run_check_json(&[]);
    let (code, out, err) = h.dispatch_record(
        "L",
        "late-writer",
        "2",
        &fp_l,
        "SHARED_DISJOINT_WRITES",
        &h.repo,
        late_input,
        "",
    );
    assert_eq!(code, 2, "{out}\n{err}");
    assert!(format!("{out}{err}").contains("write-read"), "{out}\n{err}");
    let dispatch_writer = || {
        h.dispatch_record(
            "W",
            "writer",
            "2",
            &fp_w,
            "SHARED_DISJOINT_WRITES",
            &h.repo,
            input,
            "",
        )
    };
    let (code, out, err) = dispatch_writer();
    assert_eq!(code, 2, "{out}\n{err}");
    assert!(format!("{out}{err}").contains("write-read"), "{out}\n{err}");
    assert!(
        raw.contains("ACTIVE_WRITER_PATH_OVERLAP(R:reader)"),
        "{raw}"
    );
    assert_eq!(h.dispatch_exit("R", "reader", true, "completed").0, 0);
    let (code, out, err) = dispatch_writer();
    assert_eq!(code, 0, "{out}\n{err}");
}

#[test]
fn pr104r4_sec_dispatch_context_fail_closed_and_approach_id_guard() {
    // SEC-R4-01 / R4-A1: unreadable (invalid UTF-8) master-plan.md or progress.md must fail closed.
    for corrupt_file in ["master-plan.md", "progress.md"] {
        let h = RunHarness::new(&format!("pr104r4-sec-corrupt-{corrupt_file}"), "ship");
        h.commit_file("src/a.rs", "pub fn a() {}\n", "seed a");
        let base = h.head_sha();
        h.write_plan(
            "# P\n- plan_id: test-plan\n- version: 1\n## Tasks\n\
             ### T001\n- depends_on: []\n- scope: src/a.rs\n\
             - acceptance_criteria: AC1: ok\n- verification: echo ok\n",
        );
        let fp1 = h.task_fp("T001");
        h.write_progress(&h.progress_header(&base, "1"));
        fs::write(h.run_dir.join(corrupt_file), [0xffu8, 0xfeu8, 0x80u8]).unwrap();
        let (dc, do_, de) = h.dispatch_record(
            "T001",
            "a1",
            "1",
            &fp1,
            "SHARED_DISJOINT_WRITES",
            &h.repo,
            "src/a.rs",
            "",
        );
        assert_ne!(
            dc, 0,
            "SEC-R4-01: corrupt {corrupt_file} must fail closed: {do_}\n{de}"
        );
        assert!(
            format!("{do_} {de}").contains("DISPATCH_FAIL"),
            "SEC-R4-01: expected DISPATCH_FAIL for {corrupt_file}: {do_}\n{de}"
        );
    }

    // SEC-R4-02: traversal `### ../master-plan` heading in ## Approach must never be joined/loaded.
    let h = RunHarness::new("pr104r4-sec-approach-traversal", "ship");
    h.commit_file("src/a.rs", "pub fn a() {}\n", "seed a");
    let base = h.head_sha();
    h.write_plan(
        "# P\n- plan_id: test-plan\n- version: 1\n## Tasks\n\
         ### T001\n- depends_on: []\n- scope: src/a.rs\n\
         - acceptance_criteria: AC1: ok\n- verification: echo ok\n",
    );
    let fp1 = h.task_fp("T001");
    let prog = format!(
        "{}## Approach\n### ../master-plan\n- readiness: ready\n- plan_version: 1\n",
        h.progress_header(&base, "1")
    );
    h.write_progress(&prog);
    let (dc, do_, de) = h.dispatch_record(
        "T001",
        "a1",
        "1",
        &fp1,
        "SHARED_DISJOINT_WRITES",
        &h.repo,
        "src/a.rs",
        "",
    );
    assert_eq!(
        dc, 0,
        "SEC-R4-02: traversal row.id must be skipped in dispatch context: {do_}\n{de}"
    );
    let (_, j, raw) = h.run_check_json(&[]);
    let stale = json_str_array(&j, "stale_or_unproven_work");
    assert!(
        stale
            .iter()
            .any(|s| s.contains("invalid_approach_task_id") || s.contains("../master-plan"))
            || raw.contains("invalid_approach_task_id"),
        "SEC-R4-02: expected run-check to flag traversal approach heading: {raw}"
    );
}

#[test]
fn pr104r4_f2_symmetric_active_worker_overlap_table() {
    let cases = [
        (
            "co_reader_first",
            "- consumed_outputs: src/shared.rs",
            true,
            false,
        ),
        (
            "co_writer_first",
            "- consumed_outputs: src/shared.rs",
            false,
            false,
        ),
        (
            "iface_reader_first",
            "- interfaces: Consumes: src/shared.rs",
            true,
            false,
        ),
        (
            "iface_writer_first",
            "- interfaces: Consumes: src/shared.rs",
            false,
            false,
        ),
        (
            "iso_reader_first",
            "- consumed_outputs: src/shared.rs",
            true,
            true,
        ),
        (
            "iso_writer_first",
            "- consumed_outputs: src/shared.rs",
            false,
            true,
        ),
    ];
    for (label, reader_decl, reader_first, isolated) in cases {
        let h = RunHarness::new(&format!("pr104r4-f2-{label}"), "ship");
        h.commit_file("src/shared.rs", "pub fn shared() {}\n", "seed shared");
        h.commit_file("src/reader.rs", "pub fn reader() {}\n", "seed reader");
        let base = h.commit_file("src/indep.rs", "pub fn indep() {}\n", "seed indep");
        let root = h.repo_str();
        let plan = format!(
            "# F2-{label}\n- plan_id: test-plan\n- version: 1\n## Tasks\n\
             ### R\n- depends_on: []\n- scope: src/reader.rs\n{reader_decl}\n\
             - acceptance_criteria: AC1: read shared\n- verification: echo ok\n\
             ### W\n- depends_on: []\n- scope: src/shared.rs\n\
             - acceptance_criteria: AC2: write shared\n- verification: echo ok\n\
             ### I\n- depends_on: []\n- scope: src/indep.rs\n\
             - acceptance_criteria: AC3: independent\n- verification: echo ok\n"
        );
        h.write_plan(&plan);
        let fp_r = h.task_fp("R");
        let fp_w = h.task_fp("W");
        let fp_i = h.task_fp("I");
        let iso_wt =
            isolated.then(|| h.add_worktree(&format!("iso-{label}"), &format!("feat/{label}")));
        let active_wt = iso_wt.as_deref().unwrap_or(&h.repo);
        let active_wt_s = active_wt.to_string_lossy().replace('\\', "/");
        let active_mode = if isolated {
            "ISOLATED_WRITES"
        } else {
            "SHARED_DISJOINT_WRITES"
        };
        let peer_wt = if isolated {
            h.add_worktree(&format!("peer-{label}"), &format!("feat/peer-{label}"))
        } else {
            h.repo.clone()
        };
        let hdr = h.progress_header(&base, "1");

        if reader_first {
            // Active R omits explicit --read-paths; conflict must be derived from plan.
            let (dc, do_, de) = h.dispatch_record(
                "R",
                "ar",
                "1",
                &fp_r,
                active_mode,
                active_wt,
                "src/reader.rs",
                "",
            );
            assert_eq!(dc, 0, "{label}: {do_}\n{de}");
            let r_row = format!(
                "| R | in_progress | execution | {active_mode} | {active_wt_s} | {base} | src/reader.rs | none | pending | pending | pending | {fp_r} | none | ar | 1 | {fp_r} |\n"
            );
            let w_row = pending_row("W", &root, &base, "src/shared.rs", &fp_w);
            let i_row = pending_row("I", &root, &base, "src/indep.rs", &fp_i);
            h.write_progress(&format!("{hdr}{r_row}{w_row}{i_row}"));
            let (_, j, raw) = h.run_check_json(&["--host-workers", "ar=running"]);
            let elig = json_str_array(&j, "eligible_candidates");
            let active_reads = json_str(&j, "active_reads");
            assert!(
                active_reads.contains("R=src/shared.rs"),
                "{label}: active_reads missing R=src/shared.rs: {raw}"
            );
            assert!(
                elig.contains(&"I".to_string()),
                "{label}: I must stay eligible: {raw}"
            );
            let (wc, wo, we) = h.dispatch_record(
                "W",
                "aw",
                "1",
                &fp_w,
                active_mode,
                &peer_wt,
                "src/shared.rs",
                "",
            );
            if isolated {
                assert!(
                    elig.contains(&"W".to_string()),
                    "{label}: isolated W must stay eligible: {raw}"
                );
                assert_eq!(
                    wc, 0,
                    "{label}: distinct isolated W dispatch must succeed: {wo}\n{we}"
                );
            } else {
                assert!(
                    !elig.contains(&"W".to_string()),
                    "{label}: W must be blocked: {raw}"
                );
                assert!(
                    raw.contains("ACTIVE_WRITER_PATH_OVERLAP(R:ar)"),
                    "{label}: {raw}"
                );
                assert_ne!(
                    wc, 0,
                    "{label}: W dispatch in shared WT must conflict: {wo}\n{we}"
                );
                assert!(
                    format!("{wo} {we}").contains("write-read"),
                    "{label}: {wo}\n{we}"
                );
            }
        } else {
            let (dc, do_, de) = h.dispatch_record(
                "W",
                "aw",
                "1",
                &fp_w,
                active_mode,
                active_wt,
                "src/shared.rs",
                "",
            );
            assert_eq!(dc, 0, "{label}: {do_}\n{de}");
            let w_row = format!(
                "| W | in_progress | execution | {active_mode} | {active_wt_s} | {base} | src/shared.rs | none | pending | pending | pending | {fp_w} | none | aw | 1 | {fp_w} |\n"
            );
            let r_row = pending_row("R", &root, &base, "src/reader.rs", &fp_r);
            let i_row = pending_row("I", &root, &base, "src/indep.rs", &fp_i);
            h.write_progress(&format!("{hdr}{w_row}{r_row}{i_row}"));
            let (_, j, raw) = h.run_check_json(&["--host-workers", "aw=running"]);
            let elig = json_str_array(&j, "eligible_candidates");
            assert!(
                elig.contains(&"I".to_string()),
                "{label}: I must stay eligible: {raw}"
            );
            // Dispatching R without explicit --read-paths must still detect conflict with active W.
            let (rc, ro, re) = h.dispatch_record(
                "R",
                "ar",
                "1",
                &fp_r,
                active_mode,
                &peer_wt,
                "src/reader.rs",
                "",
            );
            if isolated {
                assert!(
                    elig.contains(&"R".to_string()),
                    "{label}: isolated R must stay eligible: {raw}"
                );
                assert_eq!(
                    rc, 0,
                    "{label}: distinct isolated R dispatch must succeed: {ro}\n{re}"
                );
            } else {
                assert!(
                    !elig.contains(&"R".to_string()),
                    "{label}: R must be blocked: {raw}"
                );
                assert!(
                    raw.contains("ACTIVE_WRITER_PATH_OVERLAP(W:aw)"),
                    "{label}: {raw}"
                );
                assert_ne!(
                    rc, 0,
                    "{label}: R dispatch in shared WT must conflict: {ro}\n{re}"
                );
                assert!(
                    format!("{ro} {re}").contains("read-write"),
                    "{label}: {ro}\n{re}"
                );
            }
        }
    }
}

#[test]
fn pr104r4_f3_runtime_spaced_and_route_inputs_table() {
    let styles = [
        (
            "inline_iface_consumes",
            "- interfaces: Consumes: ApiV1, T001:docs/my guide.md, T001:src/pages/[id].tsx, docs/architecture notes.md (v2, replaces src/retired.rs), src/app/(auth)/page.tsx",
        ),
        (
            "nested_iface_consumes",
            "- interfaces:\n  - Consumes: ApiV1, T001:docs/my guide.md, T001:src/pages/[id].tsx, docs/architecture notes.md (v2, replaces src/retired.rs), src/app/(auth)/page.tsx",
        ),
        (
            "inline_consumed_outputs",
            "- consumed_outputs: ApiV1, T001:docs/my guide.md, T001:src/pages/[id].tsx, docs/architecture notes.md (v2, replaces src/retired.rs), src/app/(auth)/page.tsx",
        ),
        (
            "nested_consumed_outputs",
            "- consumed_outputs:\n  - ApiV1, T001:docs/my guide.md, T001:src/pages/[id].tsx, docs/architecture notes.md (v2, replaces src/retired.rs), src/app/(auth)/page.tsx",
        ),
    ];
    for (label, decl) in styles {
        let h = RunHarness::new(&format!("pr104r4-f3-{label}"), "ship");
        h.commit_file("docs/my guide.md", "# v1\n", "seed guide");
        h.commit_file("docs/architecture notes.md", "# v1\n", "seed notes");
        h.commit_file(
            "src/pages/[id].tsx",
            "export default function P() {}\n",
            "seed route",
        );
        h.commit_file(
            "src/app/(auth)/page.tsx",
            "export default function A() {}\n",
            "seed auth",
        );
        h.commit_file("src/retired.rs", "pub fn old() {}\n", "seed retired");
        let base = h.commit_file("src/consumer.rs", "pub fn c() {}\n", "seed consumer");
        let root = h.repo_str();
        let plan = format!(
            "# F3-{label}\n- plan_id: test-plan\n- version: 1\n## Shared contracts\n- ApiV1: v1\n## Tasks\n\
             ### T001\n- depends_on: []\n- scope: docs/my guide.md, src/pages/[id].tsx\n\
             - interfaces: Produces: ApiV1, docs/my guide.md, src/pages/[id].tsx\n\
             - acceptance_criteria: AC1: produce\n- verification: echo ok\n\
             ### T002\n- depends_on: [T001]\n- scope: src/consumer.rs\n{decl}\n\
             - acceptance_criteria: AC2: consume\n- verification: echo ok\n"
        );
        h.write_plan(&plan);
        let fp1 = h.task_fp("T001");
        let fp2 = h.task_fp("T002");
        assert_eq!(
            h.verify_task(
                &h.repo,
                "T001",
                "echo ok",
                "docs/my guide.md,src/pages/[id].tsx"
            )
            .0,
            0
        );
        let c2 = h.commit_file("src/consumer.rs", "pub fn c() { let _ = 1; }\n", "T002");
        assert_eq!(
            h.verify_task(&h.repo, "T002", "echo ok", "src/consumer.rs")
                .0,
            0
        );
        let hdr = h.progress_header(&base, "1");
        let r1 = done_row(
            "T001",
            &root,
            &base,
            "docs/my guide.md,src/pages/[id].tsx",
            &base,
            &h.receipt_path("T001"),
            &fp1,
            "w1",
        );
        let r2 = done_row(
            "T002",
            &root,
            &base,
            "src/consumer.rs",
            &c2,
            &h.receipt_path("T002"),
            &fp2,
            "w2",
        );
        h.write_progress(&format!("{hdr}{r1}{r2}"));

        // Touching parenthetical src/retired.rs must NOT invalidate T002.
        h.commit_file(
            "src/retired.rs",
            "pub fn old() { /* note */ }\n",
            "touch retired",
        );
        let (_, j_ok, raw_ok) = h.run_check_json(&[]);
        assert!(
            json_str_array(&j_ok, "valid_completed_work").contains(&"T002".to_string()),
            "{label}: parenthetical src/retired.rs must not invalidate T002: {raw_ok}"
        );

        // Packet resolves spaced path and framework route segment.
        let (pc, pout, perr) =
            h.run_check_extra(&h.repo, &["--packet", "T002", "--format", "json"]);
        assert_eq!(pc, 0, "{label}: {pout}\n{perr}");
        assert!(
            pout.contains("docs/architecture notes.md"),
            "{label}: {pout}"
        );
        assert!(pout.contains("src/pages/[id].tsx"), "{label}: {pout}");

        // Modifying spaced path invalidates T002.
        write_lf(&h.repo.join("docs/architecture notes.md"), "# v2 dirty\n");
        let (_, j_sp, raw_sp) = h.run_check_json(&[]);
        assert!(
            json_str_array(&j_sp, "stale_or_unproven_work")
                .iter()
                .any(|s| s.starts_with("T002:") && s.contains("docs/architecture notes.md")),
            "{label}: dirty spaced path must invalidate T002: {raw_sp}"
        );

        // Restore spaced path and modify framework route segment [id].tsx -> must invalidate T002.
        write_lf(&h.repo.join("docs/architecture notes.md"), "# v1\n");
        write_lf(
            &h.repo.join("src/pages/[id].tsx"),
            "export default function P() { return null; }\n",
        );
        let (_, j_rt, raw_rt) = h.run_check_json(&[]);
        assert!(
            json_str_array(&j_rt, "stale_or_unproven_work")
                .iter()
                .any(|s| s.starts_with("T002:") && s.contains("src/pages/[id].tsx")),
            "{label}: dirty [id].tsx must invalidate T002: {raw_rt}"
        );
    }
}

#[test]
fn pr104r9_extensionless_input_is_the_runtime_freshness_subject() {
    let h = RunHarness::new("pr104r9-extensionless-input", "ship");
    let script = "scripts/build";
    let guide = "docs/Guide.md";
    h.commit_file(script, "build v1\n", "seed script");
    let base = if h.repo.join(guide).exists() {
        h.head_sha()
    } else {
        h.commit_file(guide, "guide v1\n", "seed guide")
    };

    let cases = [("T001", '-'), ("T002", '\u{2013}'), ("T003", '\u{2014}')];
    let mut plan = "# R9\n- plan_id: test-plan\n- version: 1\n## Tasks\n".to_string();
    for (id, dash) in cases {
        plan.push_str(&format!(
            "### {id}\n- depends_on: []\n- scope: src/{id}.rs\n\
             - consumed_outputs: {script} {dash} see {guide}\n\
             - acceptance_criteria: AC1: build output\n- verification: echo ok\n"
        ));
    }
    h.write_plan(&plan);
    let mut progress = h.progress_header(&base, "1");
    for (id, _) in cases {
        let scope = format!("src/{id}.rs");
        let commit = h.commit_file(&scope, "pub fn built() {}\n", id);
        let fp = h.task_fp(id);
        let (status, out, err) = h.verify_task(&h.repo, id, "echo ok", &scope);
        assert_eq!(status, 0, "{out}\n{err}");
        progress.push_str(&done_row(
            id,
            &h.repo_str(),
            &base,
            &scope,
            &commit,
            &h.receipt_path(id),
            &fp,
            "none",
        ));
    }
    h.write_progress(&progress);

    // The referenced document is commentary, not an input.
    write_lf(&h.repo.join(guide), "guide v2\n");
    let (_, clean, clean_out) = h.run_check_json(&[]);
    assert_eq!(
        json_str_array(&clean, "valid_completed_work"),
        ["T001", "T002", "T003"],
        "{clean_out}"
    );

    // All three spellings must track the real extensionless input.
    write_lf(&h.repo.join(script), "build v2\n");
    let (_, changed, changed_out) = h.run_check_json(&[]);
    let stale = json_str_array(&changed, "stale_or_unproven_work");
    let stale_ids: Vec<_> = cases
        .iter()
        .filter(|(id, _)| {
            stale
                .iter()
                .any(|row| row.starts_with(&format!("{id}:")) && row.contains(script))
        })
        .map(|(id, _)| *id)
        .collect();
    assert_eq!(stale_ids, ["T001", "T002", "T003"], "{changed_out}");
}

#[test]
fn pr104r11_dashed_inputs_keep_freshness_and_normal_writer_overlap() {
    let h = RunHarness::new("pr104r11-dashed-inputs", "ship");
    let script = "scripts/build";
    let reference = "scripts/old.sh";
    let notes = "docs/Release - See Also.md";
    let output = "src/report.rs";
    h.commit_file(script, "build v1\n", "seed build");
    h.commit_file(reference, "old v1\n", "seed reference");
    let base = h.commit_file(notes, "notes v1\n", "seed notes");
    h.write_plan(&format!(
        "# R11\n- plan_id: test-plan\n- version: 1\n## Tasks\n\
         ### T001\n- depends_on: []\n- scope: {output}\n- interfaces:\n\
         \x20\x20- Consumes: {script} - replaces {reference}, {notes}\n\
         - acceptance_criteria: AC1: produce report\n- verification: echo ok\n\
         ### T002\n- depends_on: []\n- scope: {script}\n\
         - acceptance_criteria: AC1: update build\n- verification: echo ok\n"
    ));
    let reader_fp = h.task_fp("T001");
    let writer_fp = h.task_fp("T002");
    let (status, out, err) = h.dispatch_record(
        "T001",
        "reader",
        "1",
        &reader_fp,
        "SHARED_DISJOINT_WRITES",
        &h.repo,
        output,
        "",
    );
    assert_eq!(status, 0, "{out}\n{err}");
    let (status, out, err) = h.dispatch_record(
        "T002",
        "writer",
        "1",
        &writer_fp,
        "SHARED_DISJOINT_WRITES",
        &h.repo,
        script,
        "",
    );
    assert_eq!(status, 2, "{out}\n{err}");
    assert!(
        format!("{out}\n{err}").contains("write-read"),
        "{out}\n{err}"
    );

    let commit = h.commit_file(output, "pub fn report() {}\n", "report");
    let (status, out, err) = h.verify_task(&h.repo, "T001", "echo ok", output);
    assert_eq!(status, 0, "{out}\n{err}");
    assert_eq!(h.dispatch_exit("T001", "reader", true, "completed").0, 0);
    let row = done_row(
        "T001",
        &h.repo_str(),
        &base,
        output,
        &commit,
        &h.receipt_path("T001"),
        &reader_fp,
        "reader",
    );
    h.write_progress(&format!("{}{row}", h.progress_header(&base, "1")));

    write_lf(&h.repo.join(reference), "old v2\n");
    let (_, clean, raw) = h.run_check_json(&[]);
    assert_eq!(
        json_str_array(&clean, "valid_completed_work"),
        ["T001"],
        "{raw}"
    );
    for (path, original) in [(script, "build v1\n"), (notes, "notes v1\n")] {
        write_lf(&h.repo.join(path), "updated\n");
        let (_, stale, raw) = h.run_check_json(&[]);
        assert!(
            json_str_array(&stale, "stale_or_unproven_work")
                .iter()
                .any(|line| line.starts_with("T001:") && line.contains(path)),
            "{path}: {raw}"
        );
        write_lf(&h.repo.join(path), original);
    }
}

fn r9_1_pin_times(h: &RunHarness, agent: &str, recorded: &str, exited: &str) {
    let path = fs::read_dir(h.run_dir.join("dispatches"))
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .find(|p| p.to_string_lossy().contains(&format!("__{agent}__")))
        .expect("dispatch file");
    let raw = fs::read_to_string(&path).unwrap();
    let lines: Vec<String> = raw
        .lines()
        .map(|ln| {
            if ln.starts_with("recorded_at_utc=") {
                format!("recorded_at_utc={recorded}")
            } else if ln.starts_with("exited_at_utc=") {
                format!("exited_at_utc={exited}")
            } else {
                ln.to_string()
            }
        })
        .collect();
    write_lf(&path, &format!("{}\n", lines.join("\n")));
}

fn r9_1_setup(
    slug: &str,
) -> (
    RunHarness,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    String,
) {
    let h = RunHarness::new(slug, "ship");
    let (rule, out_f, down_f, indep_f) = (
        "rules/edition.txt",
        "src/edition.rs",
        "src/down.rs",
        "src/t3.rs",
    );
    h.commit_file(rule, "v1\n", "seed rule");
    h.commit_file(indep_f, "v1\n", "seed indep");
    let b = h.commit_file(out_f, "v1\n", "seed out");
    h.write_plan(&format!(
        "# R9-1 {slug}\n- plan_id: test-plan\n- version: 1\n## Tasks\n\
         ### T001\n- depends_on: []\n- scope: {out_f}\n- acceptance_criteria: AC1: out\n- verification: echo ok\n\
         ### T002\n- depends_on: [T001@output_ready]\n- scope: {down_f}\n- acceptance_criteria: AC2: down\n- verification: echo ok\n\
         ### T003\n- depends_on: []\n- scope: {indep_f}\n- acceptance_criteria: AC3: indep\n- verification: echo ok\n"
    ));
    (h, rule, out_f, down_f, indep_f, b)
}

fn sdw_rec(
    h: &RunHarness,
    task: &str,
    agent: &str,
    fp: &str,
    writes: &str,
) -> (i32, String, String) {
    h.dispatch_record(
        task,
        agent,
        "1",
        fp,
        "SHARED_DISJOINT_WRITES",
        &h.repo,
        writes,
        "",
    )
}

fn r9_1_verified_row(h: &RunHarness, b: &str, out_f: &str, fp1: &str, agent: &str) -> String {
    progress_row(
        "T001",
        "verified",
        "SHARED_DISJOINT_WRITES",
        &h.repo_str(),
        b,
        out_f,
        "none",
        &h.receipt_path("T001"),
        "PASS",
        "output_ready",
        fp1,
        agent,
        "1",
        fp1,
    )
}

#[test]
fn pr104r9_1_same_base_retry_evidence_attribution() {
    let is_awaiting = |j: &JsonValue| {
        j.get("blocked_tasks")
            .and_then(JsonValue::as_array)
            .is_some_and(|arr| {
                arr.iter().any(|b| {
                    json_str(b, "id") == "T001" && json_str(b, "reason") == "AWAITING_INTEGRATION"
                })
            })
    };

    // Exact fixture + sibling variants: committed drift, uncommitted drift, omitted identity.
    for (label, committed_drift, agent_cell) in [
        ("committed_w2", true, "w2"),
        ("uncommitted_w2", false, "w2"),
        ("committed_no_agent", true, "none"),
    ] {
        let (h, rule, out_f, down_f, indep_f, b) = r9_1_setup(&format!("pr104r9-1-{label}"));
        let (root, fp1, fp2, fp3) = (
            h.repo_str(),
            h.task_fp("T001"),
            h.task_fp("T002"),
            h.task_fp("T003"),
        );
        assert_eq!(sdw_rec(&h, "T001", "w1", &fp1, out_f).0, 0);
        write_lf(&h.repo.join(out_f), "v2-uncommitted\n");
        assert_eq!(h.verify_task(&h.repo, "T001", "echo ok", out_f).0, 0);
        assert_eq!(
            h.dispatch_exit_with_reads("T001", "w1", true, "completed", rule)
                .0,
            0
        );
        // Same base B and fingerprint; w2 exits without extra reads, output changes, or fresh verify.
        // Live wall-clock timestamps preserve authentic w1.verify <= w1.exit <= w2.record <= w2.exit ordering.
        assert_eq!(sdw_rec(&h, "T001", "w2", &fp1, out_f).0, 0);
        assert_eq!(h.dispatch_exit("T001", "w2", true, "completed").0, 0);
        // Drift happens ONLY AFTER both workers exit; src/edition.rs remains uncommitted & unchanged.
        if committed_drift {
            h.commit_file(rule, "v2\n", "rule drift after w2 exit");
        } else {
            write_lf(&h.repo.join(rule), "v2-dirty\n");
        }
        let r1 = r9_1_verified_row(&h, &b, out_f, &fp1, agent_cell);
        let (r2, r3) = (
            pending_row("T002", &root, &b, down_f, &fp2),
            pending_row("T003", &root, &b, indep_f, &fp3),
        );
        h.write_progress(&format!("{}{r1}{r2}{r3}", h.progress_header(&b, "1")));
        let (_, j, raw) = h.run_check_json(&[]);
        assert!(
            json_str_array(&j, "stale_or_unproven_work")
                .iter()
                .any(|s| s.starts_with("T001:") && s.contains(rule)),
            "{label}: expected T001 stale on {rule}: {raw}"
        );
        assert!(
            !is_awaiting(&j),
            "{label}: T001 must not be accepted as verified output: {raw}"
        );
        assert!(
            !json_str_array(&j, "valid_completed_work")
                .iter()
                .any(|id| id == "T001"),
            "{label}: T001 must not be valid_completed: {raw}"
        );
        let elig = json_str_array(&j, "eligible_candidates");
        assert!(
            !elig.iter().any(|id| id == "T002"),
            "{label}: T002 must remain blocked: {raw}"
        );
        assert!(
            elig.iter().any(|id| id == "T003"),
            "{label}: independent T003 must remain eligible: {raw}"
        );
    }

    // Positive control 1: genuine fresh retry verification after w1 exit and >= w2 start.
    {
        let (h, rule, out_f, down_f, indep_f, b) = r9_1_setup("pr104r9-1-fresh-retry");
        let (root, fp1, fp2, fp3) = (
            h.repo_str(),
            h.task_fp("T001"),
            h.task_fp("T002"),
            h.task_fp("T003"),
        );
        assert_eq!(sdw_rec(&h, "T001", "w1", &fp1, out_f).0, 0);
        assert_eq!(
            h.dispatch_exit_with_reads("T001", "w1", true, "completed", rule)
                .0,
            0
        );
        r9_1_pin_times(&h, "w1", "2026-01-01T00:00:00Z", "2026-01-01T00:00:01Z");
        assert_eq!(sdw_rec(&h, "T001", "w2", &fp1, out_f).0, 0);
        write_lf(&h.repo.join(out_f), "v2-fresh-retry\n");
        // Live UTC verification timestamp is strictly after pinned 2026-01-01 timestamps.
        assert_eq!(h.verify_task(&h.repo, "T001", "echo ok", out_f).0, 0);
        assert_eq!(h.dispatch_exit("T001", "w2", true, "completed").0, 0);
        r9_1_pin_times(&h, "w2", "2026-01-01T00:00:02Z", "2026-01-01T00:00:03Z");
        h.commit_file(rule, "v2\n", "rule drift after fresh w2 verify");
        let r1 = r9_1_verified_row(&h, &b, out_f, &fp1, "w2");
        let (r2, r3) = (
            pending_row("T002", &root, &b, down_f, &fp2),
            pending_row("T003", &root, &b, indep_f, &fp3),
        );
        h.write_progress(&format!("{}{r1}{r2}{r3}", h.progress_header(&b, "1")));
        let (_, j, raw) = h.run_check_json(&[]);
        assert!(
            is_awaiting(&j),
            "fresh retry T001 must remain accepted output_ready: {raw}"
        );
        assert!(
            json_str_array(&j, "eligible_candidates")
                .iter()
                .any(|id| id == "T002"),
            "T002 must unlock after fresh retry: {raw}"
        );
    }

    // Positive control 2: single worker legitimate uncommitted output_ready without drift.
    {
        let (h, _rule, out_f, down_f, indep_f, b) = r9_1_setup("pr104r9-1-single-clean");
        let (root, fp1, fp2, fp3) = (
            h.repo_str(),
            h.task_fp("T001"),
            h.task_fp("T002"),
            h.task_fp("T003"),
        );
        assert_eq!(sdw_rec(&h, "T001", "w1", &fp1, out_f).0, 0);
        write_lf(&h.repo.join(out_f), "v2-uncommitted\n");
        assert_eq!(h.verify_task(&h.repo, "T001", "echo ok", out_f).0, 0);
        assert_eq!(h.dispatch_exit("T001", "w1", true, "completed").0, 0);
        let r1 = r9_1_verified_row(&h, &b, out_f, &fp1, "w1");
        let (r2, r3) = (
            pending_row("T002", &root, &b, down_f, &fp2),
            pending_row("T003", &root, &b, indep_f, &fp3),
        );
        h.write_progress(&format!("{}{r1}{r2}{r3}", h.progress_header(&b, "1")));
        let (_, j, raw) = h.run_check_json(&[]);
        assert!(
            is_awaiting(&j),
            "single clean T001 must remain accepted output_ready: {raw}"
        );
        assert!(
            json_str_array(&j, "eligible_candidates")
                .iter()
                .any(|id| id == "T002"),
            "T002 must unlock: {raw}"
        );
    }

    // R12-1: same-second equality (receipt.timestamp_utc == w2.recorded_at_utc > w1.exited_at_utc)
    // is ambiguous at 1s precision and must retain w1's runtime reads.
    {
        let (h, rule, out_f, down_f, indep_f, b) = r9_1_setup("pr104r12-1-same-sec");
        let (root, fp1, fp2, fp3) = (
            h.repo_str(),
            h.task_fp("T001"),
            h.task_fp("T002"),
            h.task_fp("T003"),
        );
        assert_eq!(sdw_rec(&h, "T001", "w1", &fp1, out_f).0, 0);
        write_lf(&h.repo.join(out_f), "v2-uncommitted\n");
        assert_eq!(
            h.dispatch_exit_with_reads("T001", "w1", true, "completed", rule)
                .0,
            0
        );
        r9_1_pin_times(&h, "w1", "2026-01-01T00:00:00Z", "2026-01-01T00:00:01Z");
        assert_eq!(h.verify_task(&h.repo, "T001", "echo ok", out_f).0, 0);
        let rcpt_ts = fs::read_to_string(h.receipt_path("T001"))
            .unwrap()
            .lines()
            .find_map(|ln| ln.strip_prefix("timestamp_utc=").map(str::to_string))
            .unwrap();
        assert_eq!(sdw_rec(&h, "T001", "w2", &fp1, out_f).0, 0);
        assert_eq!(h.dispatch_exit("T001", "w2", true, "completed").0, 0);
        r9_1_pin_times(&h, "w2", &rcpt_ts, &rcpt_ts);
        h.commit_file(rule, "v2\n", "rule drift after same-second w2");
        let (r1, r2, r3) = (
            r9_1_verified_row(&h, &b, out_f, &fp1, "w2"),
            pending_row("T002", &root, &b, down_f, &fp2),
            pending_row("T003", &root, &b, indep_f, &fp3),
        );
        h.write_progress(&format!("{}{r1}{r2}{r3}", h.progress_header(&b, "1")));
        let (_, j, raw) = h.run_check_json(&[]);
        let elig = json_str_array(&j, "eligible_candidates");
        assert!(
            json_str_array(&j, "stale_or_unproven_work")
                .iter()
                .any(|s| s.starts_with("T001:") && s.contains(rule))
                && !is_awaiting(&j)
                && !elig.iter().any(|id| id == "T002")
                && elig.iter().any(|id| id == "T003"),
            "R12-1: {raw}"
        );
    }
}

#[test]
fn pr104r11_adversarial_backtick_packet_and_overlap_symmetry() {
    let h = RunHarness::new("pr104r11-bt-sym", "ship");
    let (dashed, comma, output) = (
        "scripts/build - see docs/Guide.md",
        "docs/a, b.md",
        "src/report.rs",
    );
    h.commit_file(dashed, "v1\n", "seed dashed");
    h.commit_file(comma, "v1\n", "seed comma");
    h.commit_file("scripts/build", "v1\n", "seed unrelated build");
    let base = h.commit_file(output, "v1\n", "seed out");
    let base_plan = format!(
        "# R11bt\n- plan_id: test-plan\n- version: 1\n## Tasks\n\
         ### T001\n- depends_on: []\n- scope: {output}\n- consumed_outputs: `{dashed}`, `{comma}`\n- acceptance_criteria: AC1: report\n- verification: echo ok\n\
         ### T002\n- depends_on: []\n- scope: `{dashed}`\n- acceptance_criteria: AC2: dashed\n- verification: echo ok\n\
         ### T003\n- depends_on: []\n- scope: scripts/build\n- acceptance_criteria: AC3: unrelated\n- verification: echo ok\n"
    );
    h.write_plan(&base_plan);
    let (fp1, fp2, fp3) = (h.task_fp("T001"), h.task_fp("T002"), h.task_fp("T003"));
    let dummy_fp = "0".repeat(64);
    assert_eq!(sdw_rec(&h, "T001", "reader", &fp1, output).0, 0);
    // R12-2: writer-after-reader + scoped verify reject comma filename across both CSV & backtick forms.
    assert_eq!(sdw_rec(&h, "T004", "w-comma", &dummy_fp, comma).0, 1);
    assert_ne!(h.verify_task(&h.repo, "T004", "echo ok", comma).0, 0);
    assert_ne!(
        h.verify_task(&h.repo, "T004", "echo ok", &format!("`{comma}`"))
            .0,
        0
    );
    // R12-2: reversed admission order (writer-first rejected; read-only consumer still allowed).
    let h_rev = RunHarness::new("pr104r12-2-rev", "ship");
    h_rev.commit_file(comma, "v1\n", "seed comma");
    h_rev.commit_file(output, "v1\n", "seed out");
    h_rev.write_plan(&format!(
        "# R12rev\n- plan_id: test-plan\n- version: 1\n## Tasks\n\
         ### T001\n- depends_on: []\n- scope: {output}\n- consumed_outputs: `{comma}`\n- acceptance_criteria: AC1: r\n- verification: echo ok\n"
    ));
    let rfp1 = h_rev.task_fp("T001");
    assert_eq!(sdw_rec(&h_rev, "T004", "w-comma", &dummy_fp, comma).0, 1);
    assert_eq!(sdw_rec(&h_rev, "T001", "reader", &rfp1, output).0, 0);
    let (s2, o2, e2) = sdw_rec(&h, "T002", "w-dashed", &fp2, dashed);
    assert_eq!(s2, 2, "{o2}\n{e2}"); // full backticked path collides (write-read)
    let (s3, o3, e3) = sdw_rec(&h, "T003", "w-build", &fp3, "scripts/build");
    assert_eq!(s3, 0, "{o3}\n{e3}"); // truncated prefix must not collide
    let row_ip = progress_row(
        "T001",
        "in_progress",
        "SHARED_DISJOINT_WRITES",
        &h.repo_str(),
        &base,
        output,
        "none",
        "none",
        "pending",
        "pending",
        &fp1,
        "reader",
        "1",
        &fp1,
    );
    h.write_progress(&format!("{}{row_ip}", h.progress_header(&base, "1")));
    let (c_pkt, out_pkt, err_pkt) = h.run_check_extra(
        &h.repo,
        &[
            "--packet",
            "T001",
            "--host-workers",
            "reader=running",
            "--format",
            "json",
        ],
    );
    assert_eq!(c_pkt, 0, "{out_pkt}\n{err_pkt}");
    assert_eq!(
        json_str_array(&parse_json(&out_pkt).unwrap(), "read_only_paths"),
        [dashed, comma],
        "{out_pkt}"
    );
    let commit = h.commit_file(output, "pub fn ok() {}\n", "report");
    assert_eq!(h.verify_task(&h.repo, "T001", "echo ok", output).0, 0);
    assert_eq!(h.dispatch_exit("T001", "reader", true, "completed").0, 0);
    let row = done_row(
        "T001",
        &h.repo_str(),
        &base,
        output,
        &commit,
        &h.receipt_path("T001"),
        &fp1,
        "reader",
    );
    h.write_progress(&format!("{}{row}", h.progress_header(&base, "1")));
    write_lf(&h.repo.join("scripts/build"), "unrelated v2\n");
    let (_, clean, raw) = h.run_check_json(&[]);
    assert_eq!(
        json_str_array(&clean, "valid_completed_work"),
        ["T001"],
        "{raw}"
    );
    write_lf(&h.repo.join(dashed), "dashed v2\n");
    let (_, stale, raw) = h.run_check_json(&[]);
    assert!(
        json_str_array(&stale, "stale_or_unproven_work")
            .iter()
            .any(|s| s.starts_with("T001:") && s.contains(dashed)),
        "{raw}"
    );
}

#[test]
fn pr104r9_1_receipt_hardening_and_calendar_bounds() {
    let cases: [(&str, &str, &str); 6] = [
        ("dur_00", "duration_ms", "00"),
        ("dur_missing", "duration_ms", ""),
        ("dur_non_numeric", "duration_ms", "abc"),
        ("wrong_task_full", "task_id", "FULL"),
        ("bad_month_day", "timestamp_utc", "2026-13-40T99:99:99Z"),
        ("bad_feb30", "timestamp_utc", "2026-02-30T00:00:00Z"),
    ];
    for (label, key, val) in cases {
        let (h, rule, out_f, down_f, _indep_f, b) = r9_1_setup(&format!("pr104r9-1-hdr-{label}"));
        let (root, fp1, fp2) = (h.repo_str(), h.task_fp("T001"), h.task_fp("T002"));
        assert_eq!(sdw_rec(&h, "T001", "w1", &fp1, out_f).0, 0);
        assert_eq!(
            h.dispatch_exit_with_reads("T001", "w1", true, "completed", rule)
                .0,
            0
        );
        r9_1_pin_times(&h, "w1", "2026-01-01T00:00:00Z", "2026-01-01T00:00:01Z");
        assert_eq!(sdw_rec(&h, "T001", "w2", &fp1, out_f).0, 0);
        write_lf(&h.repo.join(out_f), "v2-uncommitted\n");
        assert_eq!(h.verify_task(&h.repo, "T001", "echo ok", out_f).0, 0);
        assert_eq!(h.dispatch_exit("T001", "w2", true, "completed").0, 0);
        r9_1_pin_times(&h, "w2", "2026-01-01T00:00:02Z", "2026-01-01T00:00:03Z");
        let rp = std::path::PathBuf::from(h.receipt_path("T001"));
        let pfx = format!("{key}=");
        let lines: Vec<String> = fs::read_to_string(&rp)
            .unwrap()
            .lines()
            .filter_map(|ln| {
                if ln.starts_with(&pfx) {
                    (!val.is_empty()).then(|| format!("{pfx}{val}"))
                } else {
                    Some(ln.to_string())
                }
            })
            .collect();
        write_lf(&rp, &format!("{}\n", lines.join("\n")));
        h.commit_file(rule, "v2\n", "rule drift");
        let (r1, r2) = (
            r9_1_verified_row(&h, &b, out_f, &fp1, "w2"),
            pending_row("T002", &root, &b, down_f, &fp2),
        );
        h.write_progress(&format!("{}{r1}{r2}", h.progress_header(&b, "1")));
        let (_, j, raw) = h.run_check_json(&[]);
        assert!(
            json_str_array(&j, "stale_or_unproven_work")
                .iter()
                .any(|s| s.starts_with("T001:") && s.contains(rule)),
            "{label}: expected T001 stale on {rule}: {raw}"
        );
        assert!(
            !json_str_array(&j, "eligible_candidates")
                .iter()
                .any(|id| id == "T002"),
            "{label}: T002 must remain blocked: {raw}"
        );
    }
}

#[test]
fn pr104r6_research_units_retain_reads_reported_only_at_exit() {
    let h = RunHarness::new("pr104r6-unit-exit", "research-ship");
    let rule = "rules/edition.txt";
    h.commit_file("sources/s1.md", "v1\n", "seed source");
    let base = h.commit_file(rule, "v1\n", "seed rule");
    h.write_plan(
        "# Research Plan: edition\n- plan_id: test-plan\n- version: 1\n## Units\n\
         ### U001\n- question: Which edition applies?\n- depends_on: []\n\
         - required_sources: S001\n- owned_files: docs/u1.md\n\
         - acceptance_criteria: AC1: edition identified\n- verification: echo ok\n- implication: internal-only\n\
         ### U002\n- question: What changed?\n- depends_on: [U001@D]\n- owned_files: docs/u2.md\n\
         - acceptance_criteria: AC1: changes summarized\n- verification: echo ok\n- implication: internal-only\n",
    );
    h.write_manifest("s1", "sources/s1.md");
    h.write_evidence_index(&evidence_index(&[(
        "S001",
        "sources/s1.md",
        "evidence/s1.manifest",
    )]));
    let ev_path = h.run_dir.join("evidence-index.md");
    let fp = h.plan_fp_for(&h.plan_path(), Some(&ev_path), "U001");
    let (rc, out, err) = h.dispatch_with_stage("U001", "reader", "1", &fp, "D", "docs/u1.md");
    assert_eq!(rc, 0, "{out}\n{err}");
    let (rc, out, err) = h.dispatch_exit_with_reads("U001", "reader", true, "completed", rule);
    assert_eq!(rc, 0, "{out}\n{err}");
    let header = h.research_progress_header(&base, "1");
    let (pre, _) = header.split_once("## Units").unwrap();
    let pre = pre.replace("- mode: standard", "- mode: research-only");
    let root = h.repo_str();
    // Use the 13 columns of the canonical research progress template. After
    // confirmed exit there is no active table row or persistent Approach block.
    let progress = format!(
        "{pre}## Units\n\
         | id | status | phase | exec_mode | worker_root | base_sha | scope | integration | readiness | unit_spec_fingerprint | commit_shas | evidence_refs | review |\n\
         | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |\n\
         | U001 | completed | D | SHARED_DISJOINT_WRITES | {root} | {base} | docs/u1.md | integrated | ready | {fp} | none | evidence/s1.manifest | PASS |\n\
         | U002 | pending | C | SHARED_READ_ONLY | {root} | {base} | docs/u2.md | pending | draft | none | none | none | none |\n"
    );
    h.write_progress(&progress);
    let (_, clean, raw) = h.run_check_json(&[]);
    assert_eq!(
        json_str_array(&clean, "valid_completed_work"),
        vec!["U001"],
        "{raw}"
    );
    assert_eq!(
        json_str_array(&clean, "eligible_candidates"),
        vec!["U002"],
        "{raw}"
    );
    // The source and manifest stay valid. Only the late input changes.
    h.commit_file(rule, "v2\n", "only the exit-reported rule changes");
    let (_, stale, raw) = h.run_check_json(&[]);
    assert!(
        json_str_array(&stale, "valid_completed_work").is_empty(),
        "{raw}"
    );
    assert!(
        !json_str_array(&stale, "eligible_candidates")
            .iter()
            .any(|id| id == "U002"),
        "{raw}"
    );
    assert!(
        json_str_array(&stale, "stale_or_unproven_work")
            .iter()
            .any(|reason| reason.starts_with("U001:") && reason.contains(rule)),
        "{raw}"
    );
    // Retry without the original read. Legacy rows cannot attribute either attempt;
    // the new schema must still check the inputs of the worker that supplied the output.
    let (rc, out, err) = h.dispatch_with_stage("U001", "retry", "1", &fp, "D", "docs/u1.md");
    assert_eq!(rc, 0, "{out}\n{err}");
    assert_eq!(h.dispatch_exit("U001", "retry", true, "completed").0, 0);
    let (_, legacy, raw) = h.run_check_json(&[]);
    assert!(
        json_str_array(&legacy, "eligible_candidates").is_empty(),
        "{raw}"
    );
    assert!(raw.contains("AMBIGUOUS_COMPLETED_DISPATCH"), "{raw}");

    let schema = include_str!("../workflows/references/research-ship-templates.md");
    let mut schema_lines = schema
        .lines()
        .skip_while(|line| *line != "## Units")
        .skip(1);
    let template_header = schema_lines.next().unwrap();
    let template_separator = schema_lines.next().unwrap();
    let mut old_table = progress
        .lines()
        .skip_while(|line| *line != "## Units")
        .skip(3);
    let completed_row = old_table.next().unwrap();
    let dependent_row = old_table.next().unwrap();
    let with_identity = |agent: &str, version: &str, dispatch_fp: &str| {
        format!(
            "{pre}## Units\n{template_header}\n{template_separator}\n\
             {completed_row} {agent} | {version} | {dispatch_fp} | |\n{dependent_row} | | | |\n"
        )
    };
    h.write_progress(&with_identity("reader", "1", &fp));
    let (_, bound, raw) = h.run_check_json(&[]);
    assert!(
        json_str_array(&bound, "eligible_candidates").is_empty(),
        "{raw}"
    );
    assert!(
        json_str_array(&bound, "stale_or_unproven_work")
            .iter()
            .any(|reason| reason == "U001:UNPROVEN_RESEARCH_DISPATCH"),
        "{raw}"
    );

    h.write_progress(&with_identity("reader", "1", &"f".repeat(64)));
    let (_, mismatch, raw) = h.run_check_json(&[]);
    assert!(
        json_str_array(&mismatch, "eligible_candidates").is_empty(),
        "{raw}"
    );
    assert!(raw.contains("UNPROVEN_RESEARCH_DISPATCH"), "{raw}");

    h.write_progress(&with_identity("retry", "1", &fp));
    let (_, clean, raw) = h.run_check_json(&[]);
    assert_eq!(
        json_str_array(&clean, "valid_completed_work"),
        ["U001"],
        "{raw}"
    );
    assert_eq!(
        json_str_array(&clean, "eligible_candidates"),
        ["U002"],
        "{raw}"
    );

    let (rc, out, err) = h.dispatch_with_stage("U001", "future", "2", &fp, "D", "docs/u1.md");
    assert_eq!(rc, 0, "{out}\n{err}");
    assert_eq!(h.dispatch_exit("U001", "future", true, "completed").0, 0);
    h.write_progress(&with_identity("future", "2", &fp));
    let (_, future, raw) = h.run_check_json(&[]);
    assert!(
        json_str_array(&future, "eligible_candidates").is_empty(),
        "{raw}"
    );
    assert!(raw.contains("UNPROVEN_RESEARCH_DISPATCH"), "{raw}");
}

#[test]
fn pr104r3_completed_research_rechecks_declared_inputs_without_approach() {
    let h = RunHarness::new("pr104r3-research", "research-ship");
    h.commit_file("sources/s1.md", "v1\n", "seed source");
    let base = h.commit_file("rules/edition.txt", "v1\n", "seed rules");
    h.write_plan(
        "# Research Plan: edition\n- plan_id: test-plan\n- version: 1\n## Units\n\
         ### U001\n- question: Which edition applies?\n- depends_on: []\n\
         - required_sources: S001\n- read_paths: rules/edition.txt\n- owned_files: docs/u1.md\n\
         - acceptance_criteria: AC1: edition determined\n- verification: echo ok\n- implication: internal-only\n\
         ### U002\n- question: What changed?\n- depends_on: [U001@D]\n- owned_files: docs/u2.md\n\
         - acceptance_criteria: AC1: changes summarized\n- verification: echo ok\n- implication: internal-only\n",
    );
    h.write_manifest("s1", "sources/s1.md");
    h.write_evidence_index(&evidence_index(&[(
        "S001",
        "sources/s1.md",
        "evidence/s1.manifest",
    )]));
    let ev_path = h.run_dir.join("evidence-index.md");
    let fp = h.plan_fp_for(&h.plan_path(), Some(&ev_path), "U001");
    let hdr = h.research_progress_header(&base, "1");
    let (pre, _) = hdr.split_once("## Units").unwrap();
    let pre = pre.replace("- mode: standard", "- mode: research-only");
    let root = h.repo_str();
    h.write_progress(&format!(
        "{pre}## Units\n\
         | id | status | phase | exec_mode | worker_root | base_sha | scope | integration | readiness | unit_spec_fingerprint | commit_shas | evidence_refs | review |\n\
         | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |\n\
         | U001 | completed | D | SHARED_READ_ONLY | {root} | {base} | docs/u1.md | integrated | ready | {fp} | none | evidence/s1.manifest | PASS |\n\
         | U002 | pending | C | SHARED_READ_ONLY | {root} | {base} | docs/u2.md | pending | draft | none | none | none | none |\n"
    ));
    let (_, good, raw) = h.run_check_json(&[]);
    assert_eq!(
        json_str_array(&good, "valid_completed_work"),
        vec!["U001"],
        "{raw}"
    );
    assert_eq!(
        json_str_array(&good, "eligible_candidates"),
        vec!["U002"],
        "{raw}"
    );
    // The evidence manifest for S001 is unchanged. The separate rule file changes.
    h.commit_file("rules/edition.txt", "v2\n", "update only the rule");
    let (_, bad, raw) = h.run_check_json(&[]);
    assert!(
        json_str_array(&bad, "valid_completed_work").is_empty(),
        "{raw}"
    );
    assert!(
        !json_str_array(&bad, "eligible_candidates")
            .iter()
            .any(|id| id == "U002"),
        "{raw}"
    );
    assert!(
        json_str_array(&bad, "stale_or_unproven_work")
            .iter()
            .any(|s| s.starts_with("U001:") && s.contains("STALE")),
        "{raw}"
    );
}

#[test]
fn pr104r3_sibling_audit_lifecycle_ownership_and_consumed_inputs() {
    // 1. Missing progress.md row with active dispatch still checks read_paths (dirty & committed)
    //    and rejects SHARED_READ_ONLY write_paths inflation via row.scope or active table.
    {
        let h = RunHarness::new("pr104r3-sib-missing-row", "ship");
        let dep = "src/schema.rs";
        let base = h.commit_file(dep, "pub struct S(u32);\n", "seed schema");
        let root = h.repo_str();
        let plan = ship_plan(
            "MissingRow",
            "1",
            &[("T001", "", "src/a.rs", "read schema")],
        );
        h.write_plan(&plan);
        let fp = h.task_fp("T001");
        let (c, o, e) =
            h.dispatch_record("T001", "w1", "1", &fp, "SHARED_READ_ONLY", &h.repo, "", dep);
        assert_eq!(c, 0, "{o}\n{e}");
        // No task row in progress.md yet — active dispatch alone must still enforce freshness.
        h.write_progress(&h.progress_header(&base, "1"));
        let accept = format!(
            "task=T001,agent=w1,version=1,fp={fp},mode=SHARED_READ_ONLY,worker_root={root}"
        );
        let check = || {
            let (_, j, raw) =
                h.run_check_json(&["--host-workers", "w1=running", "--accept-result", &accept]);
            (json_str(&j, "result_acceptance"), j, raw)
        };
        let (good, _, raw) = check();
        assert_eq!(good, "RESULT_ACCEPT", "{raw}");

        // Dirty read_path fails closed.
        write_lf(&h.repo.join(dep), "pub struct S(u64);\n");
        let (dirty, j_dirty, raw_dirty) = check();
        assert!(dirty.starts_with("RESULT_REJECT"), "{raw_dirty}");
        assert!(
            j_dirty
                .get("active_reservations")
                .and_then(|v| v.as_array())
                .is_some_and(|arr| arr.iter().any(|r| {
                    json_str(r, "task_id") == "T001"
                        && json_str(r, "classification") == "STALE_ACTIVE_WRITER"
                })),
            "{raw_dirty}"
        );

        // Restoring and committing changes to dep also fails closed.
        h.commit_file(dep, "pub struct S(i64);\n", "commit schema change");
        let (comm, _, raw_comm) = check();
        assert!(comm.starts_with("RESULT_REJECT"), "{raw_comm}");
    }

    // 2. SHARED_READ_ONLY dispatch cannot use task.scope to hide dirty read_paths, and row.scope
    //    cannot expand effective ownership.
    {
        let h = RunHarness::new("pr104r3-sib-ro-scope", "ship");
        let base = h.commit_file("src/a.rs", "pub fn a() {}\n", "seed a");
        let root = h.repo_str();
        let plan = ship_plan("RoScope", "1", &[("T001", "", "src/a.rs", "inspect a")]);
        h.write_plan(&plan);
        let fp = h.task_fp("T001");
        let (c, o, e) = h.dispatch_record(
            "T001",
            "r1",
            "1",
            &fp,
            "SHARED_READ_ONLY",
            &h.repo,
            "",
            "src/a.rs",
        );
        assert_eq!(c, 0, "{o}\n{e}");
        let hdr = h.progress_header(&base, "1");
        // Inflate row.scope with src/a.rs and src/b.rs while dispatch is SHARED_READ_ONLY.
        let row = format!(
            "| T001 | in_progress | execution | SHARED_READ_ONLY | {root} | {base} | src/a.rs,src/b.rs | none | pending | pending | pending | {fp} | none | r1 | 1 | {fp} |\n"
        );
        h.write_progress(&format!("{hdr}{row}"));
        let accept = format!(
            "task=T001,agent=r1,version=1,fp={fp},mode=SHARED_READ_ONLY,worker_root={root}"
        );
        write_lf(&h.repo.join("src/a.rs"), "pub fn a() { /* dirty */ }\n");
        let (_, j, raw) =
            h.run_check_json(&["--host-workers", "r1=running", "--accept-result", &accept]);
        assert!(
            json_str(&j, "result_acceptance").starts_with("RESULT_REJECT"),
            "SHARED_READ_ONLY must not treat task.scope/row.scope as writable: {raw}"
        );
    }

    // 3. Verified & completed Ship tasks recheck consumed_outputs (ignoring parenthetical retired
    //    files), transitively invalidate dependents, keep independent tasks eligible, and agree
    //    with `--packet` resolution.
    {
        let h = RunHarness::new("pr104r3-sib-consumed-chain", "ship");
        h.commit_file("src/retired.rs", "pub fn old() {}\n", "seed retired");
        h.commit_file("src/api.ts", "export const v = 1;\n", "seed api");
        let base = h.commit_file("src/order.rs", "pub type O = u32;\n", "seed order");
        let root = h.repo_str();
        let plan = "# Chain\n- version: 1\n## Shared contracts\n- ApiV1: export v1\n\
             ## Tasks\n\
             ### T001\n- depends_on: []\n- scope: src/api.ts\n- interfaces: Produces: ApiV1, src/api.ts\n\
             - acceptance_criteria: AC1: api\n- verification: echo ok\n\
             ### T002\n- depends_on: [T001]\n- scope: src/t2.rs\n\
             - consumed_outputs: T001:src/api.ts, src/order.rs (v2, replaces src/retired.rs), ApiV1\n\
             - acceptance_criteria: AC1: consume\n- verification: echo ok\n\
             ### T003\n- depends_on: [T002]\n- scope: src/t3.rs\n\
             - acceptance_criteria: AC1: downstream\n- verification: echo ok\n\
             ### T004\n- depends_on: []\n- scope: src/t4.rs\n\
             - acceptance_criteria: AC1: independent\n- verification: echo ok\n";
        h.write_plan(plan);
        let fp1 = h.task_fp("T001");
        let fp2 = h.task_fp("T002");
        let fp3 = h.task_fp("T003");
        let fp4 = h.task_fp("T004");
        let c1 = h.commit_file("src/api.ts", "export const v = 2;\n", "T001");
        assert_eq!(h.verify_task(&h.repo, "T001", "echo ok", "src/api.ts").0, 0);
        let c2 = h.commit_file("src/t2.rs", "pub fn t2() {}\n", "T002");
        assert_eq!(h.verify_task(&h.repo, "T002", "echo ok", "src/t2.rs").0, 0);

        let r1 = h.receipt_path("T001");
        let r2 = h.receipt_path("T002");
        let hdr = h.progress_header(&base, "1");
        h.write_progress(&format!(
            "{hdr}\
             | T001 | completed | execution | SHARED_DISJOINT_WRITES | {root} | {base} | src/api.ts | {c1} | {r1} | PASS | integrated | {fp1} | none | a1 | 1 | {fp1} |\n\
             | T002 | completed | execution | SHARED_DISJOINT_WRITES | {root} | {c1} | src/t2.rs | {c2} | {r2} | PASS | integrated | {fp2} | none | a2 | 1 | {fp2} |\n\
             | T003 | pending | execution | SHARED_DISJOINT_WRITES | {root} | {c2} | src/t3.rs | none | pending | pending | pending | {fp3} | none | none | none | none |\n\
             | T004 | pending | execution | SHARED_DISJOINT_WRITES | {root} | {base} | src/t4.rs | none | pending | pending | pending | {fp4} | none | none | none | none |\n"
        ));

        // Changing parenthetical retired file must NOT invalidate T002.
        h.commit_file(
            "src/retired.rs",
            "pub fn old() { /* note */ }\n",
            "touch retired",
        );
        let (_, j_ok, raw_ok) = h.run_check_json(&[]);
        assert!(
            json_str_array(&j_ok, "valid_completed_work").contains(&"T002".to_string()),
            "parenthetical src/retired.rs must not invalidate T002: {raw_ok}"
        );

        // Verified (non-completed) T002 also checks consumed src/order.rs.
        h.write_progress(&format!(
            "{hdr}\
             | T001 | completed | execution | SHARED_DISJOINT_WRITES | {root} | {base} | src/api.ts | {c1} | {r1} | PASS | integrated | {fp1} | none | a1 | 1 | {fp1} |\n\
             | T002 | verified | execution | SHARED_DISJOINT_WRITES | {root} | {c1} | src/t2.rs | none | {r2} | PASS | pending | {fp2} | none | a2 | 1 | {fp2} |\n\
             | T003 | pending | execution | SHARED_DISJOINT_WRITES | {root} | {c2} | src/t3.rs | none | pending | pending | pending | {fp3} | none | none | none | none |\n\
             | T004 | pending | execution | SHARED_DISJOINT_WRITES | {root} | {base} | src/t4.rs | none | pending | pending | pending | {fp4} | none | none | none | none |\n"
        ));
        write_lf(&h.repo.join("src/order.rs"), "pub type O = u64;\n");
        let (_, j_ver, raw_ver) = h.run_check_json(&[]);
        assert!(
            json_str_array(&j_ver, "stale_or_unproven_work")
                .iter()
                .any(|s| s.starts_with("T002:") && s.contains("src/order.rs")),
            "verified T002 must catch dirty consumed src/order.rs: {raw_ver}"
        );

        // Completed T002 with dirty src/order.rs transitively blocks T003 while keeping T004 eligible.
        h.write_progress(&format!(
            "{hdr}\
             | T001 | completed | execution | SHARED_DISJOINT_WRITES | {root} | {base} | src/api.ts | {c1} | {r1} | PASS | integrated | {fp1} | none | a1 | 1 | {fp1} |\n\
             | T002 | completed | execution | SHARED_DISJOINT_WRITES | {root} | {c1} | src/t2.rs | {c2} | {r2} | PASS | integrated | {fp2} | none | a2 | 1 | {fp2} |\n\
             | T003 | pending | execution | SHARED_DISJOINT_WRITES | {root} | {c2} | src/t3.rs | none | pending | pending | pending | {fp3} | none | none | none | none |\n\
             | T004 | pending | execution | SHARED_DISJOINT_WRITES | {root} | {base} | src/t4.rs | none | pending | pending | pending | {fp4} | none | none | none | none |\n"
        ));
        let (_, j_comp, raw_comp) = h.run_check_json(&[]);
        assert!(
            !json_str_array(&j_comp, "valid_completed_work").contains(&"T002".to_string()),
            "{raw_comp}"
        );
        let elig = json_str_array(&j_comp, "eligible_candidates");
        assert!(!elig.contains(&"T003".to_string()), "{raw_comp}");
        assert!(elig.contains(&"T004".to_string()), "{raw_comp}");
        assert!(
            json_str_array(&j_comp, "stale_or_unproven_work")
                .iter()
                .any(|s| s.starts_with("T002:") && s.contains("src/order.rs")),
            "{raw_comp}"
        );

        // Context packet resolves src/api.ts and src/order.rs cleanly (ignoring logical ApiV1 and
        // parenthetical src/retired.rs).
        let (cp, po, pe) = h.run_check_extra(&h.repo, &["--packet", "T002", "--format", "json"]);
        assert_eq!(cp, 2, "{po}\n{pe}"); // blocked due to stale src/order.rs
        assert!(po.contains("src/order.rs"), "{po}");
        assert!(po.contains("src/api.ts"), "{po}");
    }

    // 4. Replan v1->v2 preserves unaffected active worker with clean consumed_outputs, rejects
    //    when consumed_outputs turns dirty, and rejects rollback v2->v1 keeping reservation.
    {
        let h = RunHarness::new("pr104r3-sib-replan-rb", "ship");
        let dep = "src/contract.rs";
        let base = h.commit_file(dep, "pub const V: u32 = 1;\n", "seed contract");
        let root = h.repo_str();
        let make_plan = |ver: &str, extra_task: &str, change_note: &str| {
            format!(
                "# Replan\n- version: {ver}\n## Tasks\n\
                 ### T001\n- scope: src/a.rs\n- consumed_outputs: {dep}\n\
                 - acceptance_criteria: AC1: a\n- verification: echo a\n\
                 {extra_task}\n## Plan changes\n{change_note}\n"
            )
        };
        let p1 = make_plan("1", "", "");
        let before = h.run_dir.join("p1.md");
        write_lf(&before, &p1);
        h.write_plan(&p1);
        let fp = h.task_fp("T001");
        assert_eq!(
            h.dispatch_record(
                "T001",
                "w1",
                "1",
                &fp,
                "SHARED_DISJOINT_WRITES",
                &h.repo,
                "src/a.rs",
                ""
            )
            .0,
            0
        );
        let p2 = make_plan(
            "2",
            "### T002\n- scope: src/b.rs\n- acceptance_criteria: AC1: b\n- verification: echo b\n",
            "- v2: add independent T002",
        );
        h.write_plan(&p2);
        let hdr2 = h.progress_header(&base, "2");
        let row = active_row("T001", &root, &base, "src/a.rs", &fp, "w1");
        h.write_progress(&format!(
            "{hdr2}{row}## Approach\n### T001\n- readiness: ready\n- plan_version: 1\n\
             - approach_at_sha: {base}\n- watched_paths: src/a.rs\n- task_spec_fingerprint: {fp}\n"
        ));
        let accept = format!(
            "task=T001,agent=w1,version=1,fp={fp},mode=SHARED_DISJOINT_WRITES,worker_root={root}"
        );
        let (_, j_bump, raw_bump) = h.run_check_json(&[
            "--baseline-plan",
            &before.to_string_lossy(),
            "--host-workers",
            "w1=running",
            "--accept-result",
            &accept,
        ]);
        assert_eq!(
            json_str(&j_bump, "result_acceptance"),
            "RESULT_ACCEPT",
            "{raw_bump}"
        );
        assert!(
            raw_bump.contains("UNAFFECTED_ACTIVE_ACROSS_BUMP"),
            "{raw_bump}"
        );

        // Dirty consumed_outputs blocks the bump reuse.
        write_lf(&h.repo.join(dep), "pub const V: u32 = 2;\n");
        let (_, j_dirty, raw_dirty) = h.run_check_json(&[
            "--baseline-plan",
            &before.to_string_lossy(),
            "--host-workers",
            "w1=running",
            "--accept-result",
            &accept,
        ]);
        assert!(
            json_str(&j_dirty, "result_acceptance").starts_with("RESULT_REJECT"),
            "{raw_dirty}"
        );
        write_lf(&h.repo.join(dep), "pub const V: u32 = 1;\n");

        // Rollback v2->v1 rejects future dispatch while preserving reservation.
        assert_eq!(h.dispatch_exit("T001", "w1", true, "cancelled").0, 0);
        assert_eq!(
            h.dispatch_record(
                "T001",
                "w2",
                "2",
                &fp,
                "SHARED_DISJOINT_WRITES",
                &h.repo,
                "src/a.rs",
                ""
            )
            .0,
            0
        );
        h.write_plan(&p1);
        let hdr1 = h.progress_header(&base, "1");
        let row2 =
            active_row("T001", &root, &base, "src/a.rs", &fp, "w2").replace("| 1 |", "| 2 |");
        h.write_progress(&format!("{hdr1}{row2}"));
        let accept2 = format!(
            "task=T001,agent=w2,version=2,fp={fp},mode=SHARED_DISJOINT_WRITES,worker_root={root}"
        );
        let (_, j_rb, raw_rb) =
            h.run_check_json(&["--host-workers", "w2=running", "--accept-result", &accept2]);
        assert!(
            json_str(&j_rb, "result_acceptance").starts_with("RESULT_REJECT"),
            "{raw_rb}"
        );
        assert!(
            j_rb.get("active_reservations")
                .and_then(|v| v.as_array())
                .is_some_and(|arr| arr.iter().any(|r| {
                    json_str(r, "task_id") == "T001"
                        && json_str(r, "classification") == "STALE_ACTIVE_WRITER"
                })),
            "{raw_rb}"
        );
    }

    // 5. Completed research-ship unit dirty declared input invalidates U001 and blocks U002.
    {
        let h = RunHarness::new("pr104r3-sib-res-dirty", "research-ship");
        h.commit_file("sources/s1.md", "v1\n", "seed source");
        let base = h.commit_file("rules/edition.txt", "v1\n", "seed rules");
        h.write_plan(
            "# Research Plan: edition\n- plan_id: test-plan\n- version: 1\n## Units\n\
             ### U001\n- question: Which edition applies?\n- depends_on: []\n\
             - required_sources: S001\n- read_paths: rules/edition.txt\n- owned_files: docs/u1.md\n\
             - acceptance_criteria: AC1: edition determined\n- verification: echo ok\n- implication: internal-only\n\
             ### U002\n- question: What changed?\n- depends_on: [U001@D]\n- owned_files: docs/u2.md\n\
             - acceptance_criteria: AC1: changes summarized\n- verification: echo ok\n- implication: internal-only\n",
        );
        h.write_manifest("s1", "sources/s1.md");
        h.write_evidence_index(&evidence_index(&[(
            "S001",
            "sources/s1.md",
            "evidence/s1.manifest",
        )]));
        let ev_path = h.run_dir.join("evidence-index.md");
        let fp = h.plan_fp_for(&h.plan_path(), Some(&ev_path), "U001");
        let hdr = h.research_progress_header(&base, "1");
        let (pre, _) = hdr.split_once("## Units").unwrap();
        let pre = pre.replace("- mode: standard", "- mode: research-only");
        let root = h.repo_str();
        h.write_progress(&format!(
            "{pre}## Units\n\
             | id | status | phase | exec_mode | worker_root | base_sha | scope | integration | readiness | unit_spec_fingerprint | commit_shas | evidence_refs | review |\n\
             | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |\n\
             | U001 | completed | D | SHARED_READ_ONLY | {root} | {base} | docs/u1.md | integrated | ready | {fp} | none | evidence/s1.manifest | PASS |\n\
             | U002 | pending | C | SHARED_READ_ONLY | {root} | {base} | docs/u2.md | pending | draft | none | none | none | none |\n"
        ));
        write_lf(&h.repo.join("rules/edition.txt"), "v2 dirty\n");
        let (_, bad, raw) = h.run_check_json(&[]);
        assert!(
            json_str_array(&bad, "valid_completed_work").is_empty(),
            "{raw}"
        );
        assert!(
            !json_str_array(&bad, "eligible_candidates").contains(&"U002".to_string()),
            "{raw}"
        );
        assert!(
            json_str_array(&bad, "stale_or_unproven_work")
                .iter()
                .any(|s| s.starts_with("U001:") && s.contains("STALE")),
            "{raw}"
        );
    }
}

#[test]
fn pr104r2_active_worker_cannot_reuse_changed_plan_input() {
    let h = RunHarness::new("pr104r2-watch", "ship");
    let dep = "src/order_schema.rs";
    let base = h.commit_file(dep, "pub type Order = u32;\n", "initial input");
    let root = h.repo_str();
    let plan = ship_plan(
        "Watch",
        "1",
        &[
            ("T001", "", "src/a.rs", "read order"),
            ("T002", "", "src/b.rs", "other job"),
        ],
    )
    .replace(
        "- scope: src/a.rs",
        "- scope: src/a.rs\n- read_paths: src/order_schema.rs",
    );
    let before = h.run_dir.join("before.md");
    write_lf(&before, &plan);
    h.write_plan(&plan);
    let fp = h.task_fp("T001");
    let (c, o, e) = h.dispatch_record(
        "T001",
        "w1",
        "1",
        &fp,
        "SHARED_DISJOINT_WRITES",
        &h.repo,
        "src/a.rs",
        dep,
    );
    assert_eq!(c, 0, "{o}\n{e}");
    h.write_plan(
        &plan
            .replace(
                "- version: 1",
                "- version: 2\n## Plan changes\n- Update T002 only",
            )
            .replace("other job", "other job revised"),
    );
    let hdr = h.progress_header(&base, "2");
    let a = active_row("T001", &root, &base, "src/a.rs", &fp, "w1");
    let b = pending_row("T002", &root, &base, "src/b.rs", "none");
    h.write_progress(&format!(
        "{hdr}{a}{b}## Approach\n### T001\n- readiness: ready\n- plan_version: 1\n\
         - approach_at_sha: {base}\n- watched_paths: src/a.rs\n- read_only_deps: {dep}\n\
         - task_spec_fingerprint: {fp}\n"
    ));
    let accept = format!(
        "task=T001,agent=w1,version=1,fp={fp},mode=SHARED_DISJOINT_WRITES,worker_root={root}"
    );
    let check = || {
        h.run_check_extra(
            &h.repo,
            &[
                "--host-workers",
                "w1=running",
                "--baseline-plan",
                before.to_str().unwrap(),
                "--accept-result",
                &accept,
            ],
        )
    };
    let (_, good, err) = check();
    assert!(
        good.contains("result_acceptance=RESULT_ACCEPT"),
        "{good}\n{err}"
    );
    // Plan, task fingerprint and dispatch stay identical. Only a declared input changes.
    h.commit_file(dep, "pub type Order = u64;\n", "change worker input");
    let (_, bad, err) = check();
    assert!(
        bad.contains("result_acceptance=RESULT_REJECT"),
        "{bad}\n{err}"
    );
    assert!(bad.contains(dep) || bad.contains("STALE"), "{bad}");
}

#[test]
fn pr104r2_future_dispatch_does_not_survive_plan_rollback() {
    let h = RunHarness::new("pr104r2-rollback", "ship");
    let base = h.head_sha();
    let root = h.repo_str();
    let v2 = ship_plan("Rollback", "2", &[("T001", "", "src/a.rs", "one result")]);
    h.write_plan(&v2);
    let fp = h.task_fp("T001");
    let (c, o, e) = h.dispatch_record(
        "T001",
        "w1",
        "2",
        &fp,
        "SHARED_DISJOINT_WRITES",
        &h.repo,
        "src/a.rs",
        "",
    );
    assert_eq!(c, 0, "{o}\n{e}");
    let row = progress_row(
        "T001",
        "in_progress",
        "SHARED_DISJOINT_WRITES",
        &root,
        &base,
        "src/a.rs",
        "none",
        "pending",
        "pending",
        "pending",
        &fp,
        "w1",
        "2",
        &fp,
    );
    let accept = format!(
        "task=T001,agent=w1,version=2,fp={fp},mode=SHARED_DISJOINT_WRITES,worker_root={root}"
    );
    let check = |version: &str| {
        h.write_plan(&v2.replace("- version: 2", &format!("- version: {version}")));
        let hdr = h.progress_header(&base, version);
        h.write_progress(&format!(
            "{hdr}{row}## Approach\n### T001\n- readiness: ready\n- plan_version: 2\n\
             - approach_at_sha: {base}\n- watched_paths: src/a.rs\n- task_spec_fingerprint: {fp}\n"
        ));
        h.run_check_extra(
            &h.repo,
            &["--host-workers", "w1=running", "--accept-result", &accept],
        )
    };
    let (_, good, err) = check("2");
    assert!(
        good.contains("result_acceptance=RESULT_ACCEPT"),
        "{good}\n{err}"
    );
    let (_, bad, err) = check("1");
    assert!(
        bad.contains("result_acceptance=RESULT_REJECT"),
        "{bad}\n{err}"
    );
    assert!(!bad.contains("UNAFFECTED_ACTIVE_ACROSS_BUMP"), "{bad}");
}

#[test]
fn pr104r2_research_only_never_admits_implementation_phase() {
    let h = RunHarness::new("pr104r2-mode", "research-ship");
    let base = h.head_sha();
    let root = h.repo_str();
    h.write_plan(
        "# Research Plan: edition\n- plan_id: test-plan\n- version: 1\n## Units\n\
         ### U001\n- question: Which edition applies?\n- depends_on: []\n\
         - owned_files: docs/source.md\n- acceptance_criteria: AC1: edition recorded\n\
         - verification: echo check\n- implication: internal-only\n",
    );
    let fp = h.task_fp("U001");
    let hdr = h.research_progress_header(&base, "1");
    let (pre, _) = hdr.split_once("## Units").unwrap();
    let pre = pre.replace("- mode: standard", "- mode: research-only");
    let check = |phase: &str| {
        h.write_progress(&format!(
            "{pre}## Units\n\
             | id | status | phase | exec_mode | worker_root | base_sha | scope | integration | readiness | unit_spec_fingerprint | commit_shas | evidence_refs |\n\
             | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |\n\
             | U001 | pending | {phase} | SHARED_READ_ONLY | {root} | {base} | docs/source.md | pending | ready | {fp} | | |\n"
        ));
        h.run_check_extra(&h.repo, &[])
    };
    let (c, good, e) = check("C");
    assert_eq!(c, 0, "{good}\n{e}");
    assert!(good.contains("eligible=U001"), "{good}");
    let (c, bad, e) = check("G");
    assert_ne!(c, 0, "{bad}\n{e}");
    assert!(!bad.contains("eligible=U001"), "{bad}");
}

#[test]
fn pr104r2_controls_dirty_inputs_rollback_and_valid_research_impl() {
    // 1. R1 controls: dirty read_only_deps/read_paths rejects; dirty owned file & unrelated change accept;
    //    diverged dispatch base_sha vs approach_at_sha fails closed with INCONSISTENT_DISPATCH_BASE_SHA.
    let h = RunHarness::new("pr104r2-ctrl-watch", "ship");
    let dep = "src/order_schema.rs";
    h.commit_file(dep, "pub type Order = u32;\n", "initial dep");
    h.commit_file("src/a.rs", "pub fn a() {}\n", "initial owned");
    let base = h.commit_file("src/unrelated.rs", "pub fn u() {}\n", "initial unrelated");
    let root = h.repo_str();
    let plan = ship_plan("WatchCtrl", "1", &[("T001", "", "src/a.rs", "read order")]).replace(
        "- scope: src/a.rs",
        "- scope: src/a.rs\n- read_paths: src/order_schema.rs",
    );
    h.write_plan(&plan);
    let fp = h.task_fp("T001");
    let (c, o, e) = h.dispatch_record(
        "T001",
        "w1",
        "1",
        &fp,
        "SHARED_DISJOINT_WRITES",
        &h.repo,
        "src/a.rs",
        dep,
    );
    assert_eq!(c, 0, "{o}\n{e}");
    let hdr = h.progress_header(&base, "1");
    let row = active_row("T001", &root, &base, "src/a.rs", &fp, "w1");
    h.write_progress(&format!(
        "{hdr}{row}## Approach\n### T001\n- readiness: ready\n- plan_version: 1\n\
         - approach_at_sha: {base}\n- watched_paths: src/a.rs\n- task_spec_fingerprint: {fp}\n"
    ));
    let accept = format!(
        "task=T001,agent=w1,version=1,fp={fp},mode=SHARED_DISJOINT_WRITES,worker_root={root}"
    );
    let check = || {
        h.run_check_extra(
            &h.repo,
            &["--host-workers", "w1=running", "--accept-result", &accept],
        )
    };
    // Dirty owned file + dirty unrelated file remain accepted.
    write_lf(&h.repo.join("src/a.rs"), "pub fn a() { /* wip */ }\n");
    write_lf(
        &h.repo.join("src/unrelated.rs"),
        "pub fn u() { /* other */ }\n",
    );
    let (_, ok_own, err) = check();
    assert!(
        ok_own.contains("result_acceptance=RESULT_ACCEPT"),
        "{ok_own}\n{err}"
    );

    // Dirty declared input (`read_paths` / `dispatch.read_paths`) is rejected even without `row.watched_paths` listing it.
    write_lf(&h.repo.join(dep), "pub type Order = u64;\n");
    let (_, bad_dirty, err) = check();
    assert!(
        bad_dirty.contains("result_acceptance=RESULT_REJECT"),
        "{bad_dirty}\n{err}"
    );
    assert!(
        bad_dirty.contains(dep) && bad_dirty.contains("STALE"),
        "{bad_dirty}"
    );

    // Restoring declared input restores acceptance.
    write_lf(&h.repo.join(dep), "pub type Order = u32;\n");
    let (_, restored, err) = check();
    assert!(
        restored.contains("result_acceptance=RESULT_ACCEPT"),
        "{restored}\n{err}"
    );

    // Diverged `approach_at_sha` vs `dispatch.base_sha` fails closed.
    let c_left = h.commit_file("src/left.rs", "1\n", "left");
    common::git_in(&h.repo, &["checkout", "-q", &base]);
    let c_right = h.commit_file("src/right.rs", "2\n", "right");
    common::git_in(&h.repo, &["checkout", "-q", "main"]);
    let _ = c_right;
    let disp_file = std::fs::read_dir(h.run_dir.join("dispatches"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let disp_raw = std::fs::read_to_string(&disp_file).unwrap();
    write_lf(
        &disp_file,
        &disp_raw.replace(&format!("base_sha={base}"), &format!("base_sha={c_right}")),
    );
    h.write_progress(&format!(
        "{hdr}{row}## Approach\n### T001\n- readiness: ready\n- plan_version: 1\n\
         - approach_at_sha: {c_left}\n- watched_paths: src/a.rs\n- task_spec_fingerprint: {fp}\n"
    ));
    let (_, bad_anc, err) = check();
    assert!(
        bad_anc.contains("INCONSISTENT_DISPATCH_BASE_SHA"),
        "{bad_anc}\n{err}"
    );
    assert!(
        bad_anc.contains("result_acceptance=RESULT_REJECT"),
        "{bad_anc}"
    );

    // 2. R3 control: rollback v2 -> v1 WITHOUT ## Approach still rejects future dispatch & keeps reservation until exit.
    let hr = RunHarness::new("pr104r2-ctrl-rb", "ship");
    let rb_base = hr.head_sha();
    let rb_root = hr.repo_str();
    let v2 = ship_plan("RbNoApp", "2", &[("T001", "", "src/a.rs", "one")]);
    hr.write_plan(&v2.replace("- version: 2", "- version: 1"));
    let rb_fp = hr.task_fp("T001");
    let (dc, do_o, do_e) = hr.dispatch_record(
        "T001",
        "w1",
        "2",
        &rb_fp,
        "SHARED_DISJOINT_WRITES",
        &hr.repo,
        "src/a.rs",
        "",
    );
    assert_eq!(dc, 0, "{do_o}\n{do_e}");
    let rb_row = progress_row(
        "T001",
        "in_progress",
        "SHARED_DISJOINT_WRITES",
        &rb_root,
        &rb_base,
        "src/a.rs",
        "none",
        "pending",
        "pending",
        "pending",
        &rb_fp,
        "w1",
        "2",
        &rb_fp,
    );
    hr.write_progress(&format!("{}{rb_row}", hr.progress_header(&rb_base, "1")));
    let rb_accept = format!(
        "task=T001,agent=w1,version=2,fp={rb_fp},mode=SHARED_DISJOINT_WRITES,worker_root={rb_root}"
    );
    let (_, rb_out, rb_err) = hr.run_check_extra(
        &hr.repo,
        &[
            "--host-workers",
            "w1=running",
            "--accept-result",
            &rb_accept,
        ],
    );
    assert!(
        rb_out.contains("result_acceptance=RESULT_REJECT"),
        "{rb_out}\n{rb_err}"
    );
    assert!(rb_out.contains("STALE_ACTIVE_WRITER"), "{rb_out}");
    assert!(
        rb_out.contains("ACTIVE_WRITER_RESERVATION(w1:HOST_RUNNING)"),
        "{rb_out}"
    );
    assert!(
        !rb_out.contains("UNAFFECTED_ACTIVE_ACROSS_BUMP"),
        "{rb_out}"
    );

    // 3. R4 controls: research-only draft G is NOT eligible; research+implement + impl G with fresh manifest IS eligible.
    let hm = RunHarness::new("pr104r2-ctrl-mode", "research-ship");
    let m_base = hm.head_sha();
    let m_root = hm.repo_str();
    write_lf(&hm.repo.join("docs/source.md"), "spec v1\n");
    hm.write_plan(
        "# Research Plan: mode-ctrl\n- plan_id: test-plan\n- version: 1\n## Units\n\
         ### U001\n- question: Implement rule?\n- depends_on: []\n\
         - required_sources: S001\n- owned_files: src/impl.rs\n\
         - acceptance_criteria: AC1: implemented\n- verification: echo ok\n- implication: impl\n",
    );
    let mref = hm.write_manifest("s001", "docs/source.md");
    let ev_rel = mref
        .strip_prefix(&format!(
            "{}/",
            hm.run_dir.to_string_lossy().replace('\\', "/")
        ))
        .unwrap_or(&mref)
        .to_string();
    hm.write_evidence_index(&format!(
        "# Evidence Index\n| source_id | exact_ref_and_edition | local_path | manifest_ref | freshness_conditions |\n\
         | --- | --- | --- | --- | --- |\n\
         | S001 | Spec v1 | docs/source.md | {ev_rel} | hash |\n"
    ));
    let ev_path = hm.run_dir.join("evidence-index.md");
    let m_fp = hm.plan_fp_for(&hm.plan_path(), Some(&ev_path), "U001");
    let m_hdr = hm.research_progress_header(&m_base, "1");
    let (pre_std, _) = m_hdr.split_once("## Units").unwrap();
    let pre_ro = pre_std.replace("- mode: standard", "- mode: research-only");
    let pre_ri = pre_std.replace("- mode: standard", "- mode: research+implement");
    // Draft G under research-only is blocked.
    hm.write_progress(&format!(
        "{pre_ro}## Units\n\
         | id | status | phase | exec_mode | worker_root | base_sha | scope | integration | readiness | unit_spec_fingerprint | commit_shas | evidence_refs |\n\
         | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |\n\
         | U001 | pending | G | SEQUENTIAL | {m_root} | {m_base} | src/impl.rs | pending | draft | {m_fp} | | |\n"
    ));
    let (c_ro, o_ro, e_ro) = hm.run_check_extra(&hm.repo, &[]);
    assert_eq!(c_ro, 2, "{o_ro}\n{e_ro}");
    assert!(
        o_ro.contains("UNSUPPORTED_RESEARCH_STAGE(G)") && !o_ro.contains("eligible=U001"),
        "{o_ro}"
    );

    // Ready G under research+implement + implication: impl with fresh manifest is eligible!
    hm.write_progress(&format!(
        "{pre_ri}## Units\n\
         | id | status | phase | exec_mode | worker_root | base_sha | scope | integration | readiness | unit_spec_fingerprint | commit_shas | evidence_refs |\n\
         | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |\n\
         | U001 | pending | G | SEQUENTIAL | {m_root} | {m_base} | src/impl.rs | pending | ready | {m_fp} | | |\n"
    ));
    let (c_ri, o_ri, e_ri) = hm.run_check_extra(&hm.repo, &[]);
    assert_eq!(c_ri, 0, "{o_ri}\n{e_ri}");
    assert!(o_ri.contains("eligible=U001"), "{o_ri}");
}

#[test]
fn pr104_research_ready_uses_the_documented_units_table() {
    let h = RunHarness::new("pr104-research-ready", "research-ship");
    let base = h.head_sha();
    let root = h.repo_str();
    h.write_plan(
        "# Research Plan: discovery\n- plan_id: test-plan\n- version: 1\n\n## Units\n\
         ### U001\n- question: Which edition applies?\n- depends_on: []\n\
         - owned_files: docs/source.md\n- acceptance_criteria: AC1: edition recorded\n\
         - verification: echo check\n- implication: internal-only\n",
    );
    let fp = h.task_fp("U001");
    let hdr = h.research_progress_header(&base, "1");
    let (pre, _) = hdr.split_once("## Units").unwrap();
    let pre = pre.replace("- mode: standard", "- mode: research-only");
    // The published research schema has a run-level version, not a Ship approach file.
    let write_unit = |spec: &str| {
        h.write_progress(&format!(
            "{pre}## Units\n\
             | id | status | phase | exec_mode | worker_root | base_sha | scope | integration | readiness | unit_spec_fingerprint | commit_shas | evidence_refs |\n\
             | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |\n\
             | U001 | pending | C | SHARED_READ_ONLY | {root} | {base} | docs/source.md | pending | ready | {spec} | | |\n"
        ));
    };
    write_unit(&"0".repeat(64));
    let (code, bad, err) = h.run_check_extra(&h.repo, &[]);
    assert_eq!(code, 2, "{bad}\n{err}");
    assert!(bad.contains("CONTRACT_FINGERPRINT_CHANGED"), "{bad}");
    write_unit(&fp);
    let (code, good, err) = h.run_check_extra(&h.repo, &[]);
    assert_eq!(code, 0, "{good}\n{err}");
    assert!(good.contains("eligible=U001"), "{good}");
}

#[test]
fn pr104_replan_retains_proven_active_worker_with_ready_approach() {
    let h = RunHarness::new("pr104-active", "ship");
    let base = h.head_sha();
    let root = h.repo_str();
    let plan = ship_plan(
        "Selective",
        "1",
        &[
            ("T001", "", "src/a.rs", "first result"),
            ("T002", "", "src/b.rs", "second result"),
        ],
    );
    let previous = h.run_dir.join("before.md");
    write_lf(&previous, &plan);
    h.write_plan(&plan);
    let fp = h.task_fp("T001");
    let (c, out, err) = h.dispatch_record(
        "T001",
        "w1",
        "1",
        &fp,
        "SHARED_DISJOINT_WRITES",
        &h.repo,
        "src/a.rs",
        "",
    );
    assert_eq!(c, 0, "{out}\n{err}");
    let header = h.progress_header(&base, "2");
    h.write_progress(&format!(
        "{header}| T001 | in_progress | execution | SHARED_DISJOINT_WRITES | {root} | {base} | src/a.rs | none | pending | pending | pending | {fp} | none | w1 | 1 | {fp} |\n\
         | T002 | pending | execution | SEQUENTIAL | {root} | {base} | src/b.rs | none | pending | pending | pending | none | none | none | none | none |\n\
         ## Approach\n### T001\n- readiness: ready\n- plan_version: 1\n\
         - approach_at_sha: {base}\n- watched_paths: src/a.rs\n- task_spec_fingerprint: {fp}\n"
    ));
    let accept = format!(
        "task=T001,agent=w1,version=1,fp={fp},mode=SHARED_DISJOINT_WRITES,worker_root={root}"
    );
    let check = || {
        h.run_check_extra(
            &h.repo,
            &[
                "--host-workers",
                "w1=running",
                "--baseline-plan",
                previous.to_str().unwrap(),
                "--accept-result",
                &accept,
            ],
        )
    };
    let next = plan
        .replace(
            "- version: 1",
            "- version: 2\n\n## Plan changes\n- Adjust T002 only",
        )
        .replace("second result", "second revised");
    assert_ne!(plan, next);
    h.write_plan(&next);
    assert_eq!(h.task_fp("T001"), fp);
    // T002 can legitimately raise RUN_ATTENTION. Check T001's own decision.
    let (_, out, err) = check();
    assert!(
        out.contains("UNAFFECTED_ACTIVE_ACROSS_BUMP"),
        "{out}\n{err}"
    );
    assert!(
        out.contains("result_acceptance=RESULT_ACCEPT"),
        "{out}\n{err}"
    );
    h.write_plan(&next.replace("first result", "first revised"));
    let (_, out, err) = check();
    assert!(
        out.contains("result_acceptance=RESULT_REJECT"),
        "{out}\n{err}"
    );
}

#[test]
fn pr104_research_ready_stage_and_source_controls() {
    let h = RunHarness::new("pr104-res-controls", "research-ship");
    let base = h.head_sha();
    let root = h.repo_str();
    write_lf(&h.repo.join("docs/source.md"), "v1 edition\n");
    h.write_plan(
        "# Research Plan: staged readiness\n- plan_id: test-plan\n- version: 1\n\n## Units\n\
         ### U001\n- question: Which edition applies?\n- depends_on: []\n\
         - required_sources: S001\n\
         - owned_files: docs/out.md\n- acceptance_criteria: AC1: edition recorded\n\
         - verification: echo check\n- implication: internal-only\n",
    );
    let mref = h.write_manifest("s001", "docs/source.md");
    let ev_rel = mref
        .strip_prefix(&format!(
            "{}/",
            h.run_dir.to_string_lossy().replace('\\', "/")
        ))
        .unwrap_or(&mref)
        .to_string();
    h.write_evidence_index(&format!(
        "# Evidence Index\n| source_id | exact_ref_and_edition | local_path | manifest_ref | freshness_conditions |\n\
         | --- | --- | --- | --- | --- |\n\
         | S001 | Spec ed.1 | docs/source.md | {ev_rel} | hash |\n"
    ));
    let ev_path = h.run_dir.join("evidence-index.md");
    let fp = h.plan_fp_for(&h.plan_path(), Some(&ev_path), "U001");
    let hdr = h.research_progress_header(&base, "1");
    let (pre, _) = hdr.split_once("## Units").unwrap();
    let pre = pre.replace("- mode: standard", "- mode: research-only");
    let write_unit = |phase: &str, base_cell: &str, pv_hdr: &str| {
        let p = pre.replace("- plan_version: 1", &format!("- plan_version: {pv_hdr}"));
        h.write_progress(&format!(
            "{p}## Units\n\
             | id | status | phase | exec_mode | worker_root | base_sha | scope | integration | readiness | unit_spec_fingerprint | commit_shas | evidence_refs |\n\
             | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |\n\
             | U001 | pending | {phase} | SHARED_READ_ONLY | {root} | {base_cell} | docs/out.md | pending | ready | {fp} | | |\n"
        ));
    };

    // 1. Empty base_sha on ready unit fails UNSUPPORTED_READINESS_CLAIM (never auto-fills HEAD).
    write_unit("C", "", "1");
    let (c, o, e) = h.run_check_extra(&h.repo, &[]);
    assert_eq!(c, 2, "{o}\n{e}");
    assert!(o.contains("UNSUPPORTED_READINESS_CLAIM"), "{o}");

    // 2. Non-output lifecycle phase A on ready unit fails UNSUPPORTED_READINESS_CLAIM.
    write_unit("A", &base, "1");
    let (c, o, e) = h.run_check_extra(&h.repo, &[]);
    assert_eq!(c, 2, "{o}\n{e}");
    assert!(o.contains("UNSUPPORTED_READINESS_CLAIM"), "{o}");

    // 3. Stage D with fresh source manifest succeeds (eligible=U001).
    write_unit("D", &base, "1");
    let (c, o, e) = h.run_check_extra(&h.repo, &[]);
    assert_eq!(c, 0, "{o}\n{e}");
    assert!(o.contains("eligible=U001"), "{o}");

    // 4. Stage D with stale source manifest is rejected.
    write_lf(&h.repo.join("docs/source.md"), "v2 drifted\n");
    let (c, o, e) = h.run_check_extra(&h.repo, &[]);
    assert_eq!(c, 2, "{o}\n{e}");
    assert!(
        o.contains("SOURCE_MANIFEST_STALE(S001)") && !o.contains("eligible=U001"),
        "{o}"
    );
}

#[test]
fn pr104_replan_active_worker_negative_controls() {
    let h = RunHarness::new("pr104-active-neg", "ship");
    let base = h.head_sha();
    let root = h.repo_str();
    let plan = ship_plan(
        "DepActive",
        "1",
        &[
            ("T001", "", "src/a.rs", "upstream v1"),
            ("T002", "T001@integrated", "src/b.rs", "downstream v1"),
        ],
    );
    let previous = h.run_dir.join("before.md");
    write_lf(&previous, &plan);
    h.write_plan(&plan);
    let fp2 = h.task_fp("T002");
    let (c, out, err) = h.dispatch_record(
        "T002",
        "w2",
        "1",
        &fp2,
        "SHARED_DISJOINT_WRITES",
        &h.repo,
        "src/b.rs",
        "",
    );
    assert_eq!(c, 0, "{out}\n{err}");

    let header1 = h.progress_header(&base, "1");
    let accept = format!(
        "task=T002,agent=w2,version=1,fp={fp2},mode=SHARED_DISJOINT_WRITES,worker_root={root}"
    );
    // 1. Mismatched approach plan_version (99 != dispatch_plan_version 1) blocks active worker.
    h.write_progress(&format!(
        "{header1}| T001 | pending | execution | SEQUENTIAL | {root} | {base} | src/a.rs | none | pending | pending | pending | none | none | none | none | none |\n\
         | T002 | in_progress | execution | SHARED_DISJOINT_WRITES | {root} | {base} | src/b.rs | none | pending | pending | pending | {fp2} | none | w2 | 1 | {fp2} |\n\
         ## Approach\n### T002\n- readiness: ready\n- plan_version: 99\n\
         - approach_at_sha: {base}\n- watched_paths: src/b.rs\n- task_spec_fingerprint: {fp2}\n"
    ));
    let (c, o, e) = h.run_check_extra(
        &h.repo,
        &[
            "--host-workers",
            "w2=running",
            "--baseline-plan",
            previous.to_str().unwrap(),
            "--accept-result",
            &accept,
        ],
    );
    assert_eq!(c, 2, "{o}\n{e}");
    assert!(
        o.contains("STALE_APPROACH_PLAN_VERSION(have=99,need=1)")
            && o.contains("result_acceptance=RESULT_REJECT"),
        "{o}"
    );

    // 2. Upstream T001 change transitively invalidates active dependent T002 even with matching v1 approach.
    let header2 = h.progress_header(&base, "2");
    h.write_plan(
        &plan
            .replace(
                "- version: 1",
                "- version: 2\n\n## Plan changes\n- Change T001",
            )
            .replace("upstream v1", "upstream v2"),
    );
    h.write_progress(&format!(
        "{header2}| T001 | pending | execution | SEQUENTIAL | {root} | {base} | src/a.rs | none | pending | pending | pending | none | none | none | none | none |\n\
         | T002 | in_progress | execution | SHARED_DISJOINT_WRITES | {root} | {base} | src/b.rs | none | pending | pending | pending | {fp2} | none | w2 | 1 | {fp2} |\n\
         ## Approach\n### T002\n- readiness: ready\n- plan_version: 1\n\
         - approach_at_sha: {base}\n- watched_paths: src/b.rs\n- task_spec_fingerprint: {fp2}\n"
    ));
    let (c, o, e) = h.run_check_extra(
        &h.repo,
        &[
            "--host-workers",
            "w2=running",
            "--baseline-plan",
            previous.to_str().unwrap(),
            "--accept-result",
            &accept,
        ],
    );
    assert_eq!(c, 2, "{o}\n{e}");
    assert!(o.contains("result_acceptance=RESULT_REJECT"), "{o}");

    // 3. Pending task (no active worker) with ready approach at plan_version 1 under plan v2 is blocked.
    let fp1_v2 = h.task_fp("T001");
    h.write_progress(&format!(
        "{header2}| T001 | pending | execution | SEQUENTIAL | {root} | {base} | src/a.rs | none | pending | pending | pending | none | none | none | none | none |\n\
         | T002 | pending | execution | SEQUENTIAL | {root} | {base} | src/b.rs | none | pending | pending | pending | none | none | none | none | none |\n\
         ## Approach\n### T001\n- readiness: ready\n- plan_version: 1\n\
         - approach_at_sha: {base}\n- watched_paths: src/a.rs\n- task_spec_fingerprint: {fp1_v2}\n"
    ));
    let (c, o, e) = h.run_check_extra(&h.repo, &[]);
    assert_eq!(c, 2, "{o}\n{e}");
    assert!(
        o.contains("T001:STALE_APPROACH_PLAN_VERSION(have=1,need=2)"),
        "{o}"
    );
}

#[test]
fn s05_late_stale_worker_result_rejected() {
    let h = RunHarness::new("ri-s05", "ship");
    let base_sha = h.head_sha();

    let plan_v1 = r#"# Late Stale Worker
- version: 1

## Tasks
### T001
- depends_on: []
- scope: src/t1.rs
- acceptance_criteria:
  - AC1: t1 v1
- verification: echo ok

### T002
- depends_on: []
- scope: src/t2.rs
- acceptance_criteria:
  - AC1: t2 v1
- verification: echo ok
"#;
    let baseline_v1 = h.run_dir.join("baseline-v1.md");
    write_lf(&baseline_v1, plan_v1);
    h.write_plan(plan_v1);

    let fp1_v1 = h.task_fp("T001");
    let fp2_v1 = h.task_fp("T002");

    assert_eq!(
        h.dispatch_record(
            "T001",
            "a1",
            "1",
            &fp1_v1,
            "SHARED_DISJOINT_WRITES",
            &h.repo,
            "src/t1.rs",
            "",
        )
        .0,
        0
    );
    assert_eq!(
        h.dispatch_record(
            "T002",
            "a2",
            "1",
            &fp2_v1,
            "SHARED_DISJOINT_WRITES",
            &h.repo,
            "src/t2.rs",
            "",
        )
        .0,
        0
    );

    let wr = h.repo_str();
    h.write_progress(&format!(
        "{header}| T001 | in_progress | execution | SHARED_DISJOINT_WRITES | {wr} | {base_sha} | src/t1.rs | none | pending | pending | pending | {fp1_v1} | none | a1 | 1 | {fp1_v1} |\n| T002 | in_progress | execution | SHARED_DISJOINT_WRITES | {wr} | {base_sha} | src/t2.rs | none | pending | pending | pending | {fp2_v1} | none | a2 | 1 | {fp2_v1} |\n",
        header = h.progress_header(&base_sha, "1")
    ));

    // Mutate T001 contract in v2 -> TASK_INVALIDATED (with baseline) / CONTRACT_FINGERPRINT_MISMATCH (without baseline & matching row fp cleared).
    h.write_plan(
        &plan_v1
            .replace(
                "- version: 1",
                "- version: 2\n\n## Plan changes\n- Changed T001 contract",
            )
            .replace("- AC1: t1 v1", "- AC1: t1 v2"),
    );

    let accept_t1 = format!(
        "task=T001,agent=a1,version=1,fp={fp1_v1},mode=SHARED_DISJOINT_WRITES,worker_root={wr}"
    );
    let bp_str = baseline_v1.to_string_lossy().into_owned();
    let (c_inv, o_inv, e_inv) = h.run_check_extra(
        &h.repo,
        &[
            "--baseline-plan",
            &bp_str,
            "--accept-result",
            &accept_t1,
            "--host-workers",
            "a1=running,a2=running",
        ],
    );
    assert_eq!(c_inv, 2, "{o_inv}\n{e_inv}");
    assert!(
        o_inv.contains("result_acceptance=RESULT_REJECT:TASK_INVALIDATED"),
        "{o_inv}"
    );

    // Without baseline and without progress spec_fingerprint, contract mismatch still rejects cleanly.
    h.write_progress(&format!(
        "{header}| T001 | in_progress | execution | SHARED_DISJOINT_WRITES | {wr} | {base_sha} | src/t1.rs | none | pending | pending | pending | none | none | a1 | 1 | {fp1_v1} |\n| T002 | in_progress | execution | SHARED_DISJOINT_WRITES | {wr} | {base_sha} | src/t2.rs | none | pending | pending | pending | {fp2_v1} | none | a2 | 1 | {fp2_v1} |\n",
        header = h.progress_header(&base_sha, "2")
    ));
    let (c_fp, o_fp, e_fp) = h.run_check_extra(
        &h.repo,
        &[
            "--accept-result",
            &accept_t1,
            "--host-workers",
            "a1=running,a2=running",
        ],
    );
    assert_eq!(c_fp, 2, "{o_fp}\n{e_fp}");
    assert!(
        o_fp.contains("result_acceptance=RESULT_REJECT:CONTRACT_FINGERPRINT_MISMATCH"),
        "{o_fp}"
    );

    // Post-exit late submission on T002 -> RESULT_REJECT:DISPATCH_ALREADY_EXITED.
    let (ec, eo, ee) = h.dispatch_exit("T002", "a2", true, "completed");
    assert_eq!(ec, 0, "{eo}\n{ee}");
    let accept_t2 = format!(
        "task=T002,agent=a2,version=1,fp={fp2_v1},mode=SHARED_DISJOINT_WRITES,worker_root={wr}"
    );
    let (c_ex, o_ex, e_ex) = h.run_check_extra(
        &h.repo,
        &[
            "--accept-result",
            &accept_t2,
            "--host-workers",
            "a1=running",
        ],
    );
    assert_eq!(c_ex, 2, "{o_ex}\n{e_ex}");
    assert!(
        o_ex.contains("result_acceptance=RESULT_REJECT:DISPATCH_ALREADY_EXITED"),
        "{o_ex}"
    );
}

#[test]
fn s06_invalidated_pending_task_with_active_writer_reservation() {
    let h = RunHarness::new("ri-s06", "ship");
    let base_sha = h.head_sha();

    h.write_plan(&ship_plan(
        "Active Writer Reservation",
        "1",
        &[
            ("T001", "", "src/shared.rs", "t1"),
            ("T002", "", "src/shared.rs", "overlapping scope"),
        ],
    ));
    let fp1 = h.task_fp("T001");
    let fp2 = h.task_fp("T002");

    assert_eq!(
        h.dispatch_shared("T001", "a1", "1", &fp1, "src/shared.rs")
            .0,
        0
    );

    // T001 reset to pending in progress.md while original .dispatch remains state=active.
    let wr = h.repo_str();
    h.write_progress(&format!(
        "{}{}{}",
        h.progress_header(&base_sha, "1"),
        pending_row("T001", &wr, &base_sha, "src/shared.rs", &fp1),
        pending_row("T002", &wr, &base_sha, "src/shared.rs", &fp2),
    ));

    // a) run-check keeps T001 out of eligible, reports ACTIVE_WRITER_RESERVATION, blocks T002 with ACTIVE_WRITER_PATH_OVERLAP.
    let (c1, o1, e1) = h.run_check_extra(&h.repo, &["--host-workers", "a1=running"]);
    assert_eq!(c1, 0, "{o1}\n{e1}");
    assert!(o1.contains("eligible=none"), "{o1}");
    assert!(
        o1.contains("blocked|T001|reason=ACTIVE_WRITER_RESERVATION(a1:HOST_RUNNING)"),
        "{o1}"
    );
    assert!(
        o1.contains("blocked|T002|reason=ACTIVE_WRITER_PATH_OVERLAP(T001:a1)"),
        "{o1}"
    );

    // b) run-dispatch --action record on T001 (even new agent) and overlapping T002 fail with exit 2.
    let (d1c, d1o, d1e) = h.dispatch_shared("T001", "a2", "1", &fp1, "src/shared.rs");
    assert_eq!(d1c, 2, "{d1o}\n{d1e}");
    assert!(d1e.contains("DISPATCH_TASK_ALREADY_ACTIVE"), "{d1e}");

    let (d2c, d2o, d2e) = h.dispatch_shared("T002", "a2", "1", &fp2, "src/shared.rs");
    assert_eq!(d2c, 2, "{d2o}\n{d2e}");
    assert!(d2e.contains("DISPATCH_CONFLICT"), "{d2e}");

    // c) Exit T001 dispatch with --host-confirmed -> T001 and T002 become eligible.
    let (ec, eo, ee) = h.dispatch_exit("T001", "a1", true, "cancelled");
    assert_eq!(ec, 0, "{eo}\n{ee}");
    let (c2, o2, e2) = h.run_check_extra(&h.repo, &[]);
    assert_eq!(c2, 0, "{o2}\n{e2}");
    assert!(o2.contains("eligible=T001,T002"), "{o2}");
}

#[test]
fn s07_concurrent_dispatch_safety_immutability_and_snapshot_stability() {
    let h = RunHarness::new("ri-s07", "ship");
    let base_sha = h.head_sha();

    h.write_plan(&ship_plan(
        "Concurrent Dispatch Safety",
        "1",
        &[
            ("T001", "", "src/t1.rs", "t1"),
            ("T002", "", "src/t2.rs", "t2"),
            ("T003", "", "src/t3.rs", "t3"),
        ],
    ));
    let (fp1, fp2, fp3) = (h.task_fp("T001"), h.task_fp("T002"), h.task_fp("T003"));
    let wr = h.repo_str();
    h.write_progress(&format!(
        "{}{}{}{}",
        h.progress_header(&base_sha, "1"),
        pending_row("T001", &wr, &base_sha, "src/t1.rs", &fp1),
        pending_row("T002", &wr, &base_sha, "src/t2.rs", &fp2),
        pending_row("T003", &wr, &base_sha, "src/t3.rs", &fp3),
    ));

    // Concurrent race on same task T001 under .state.lock: exactly one wins (0), loser fails cleanly (2).
    let (res_a, res_b) = std::thread::scope(|s| {
        let ha = s.spawn(|| h.dispatch_shared("T001", "a1", "1", &fp1, "src/t1.rs"));
        let hb = s.spawn(|| h.dispatch_shared("T001", "a2", "1", &fp1, "src/t1.rs"));
        (ha.join().unwrap(), hb.join().unwrap())
    });
    let mut codes = [res_a.0, res_b.0];
    codes.sort_unstable();
    assert_eq!(codes, [0, 2], "race results: a={res_a:?}, b={res_b:?}");
    let loser_err = if res_a.0 == 2 { &res_a.2 } else { &res_b.2 };
    assert!(
        loser_err.contains("DISPATCH_TASK_ALREADY_ACTIVE"),
        "expected DISPATCH_TASK_ALREADY_ACTIVE, got {loser_err}"
    );
    let winner_agent = if res_a.0 == 0 { "a1" } else { "a2" };

    // Duplicate (T001, winner_agent) must be rejected with DISPATCH_IMMUTABLE while active AND after exit.
    let (dup_act_c, _, dup_act_e) = h.dispatch_shared("T001", winner_agent, "1", &fp1, "src/t1.rs");
    assert_eq!(dup_act_c, 2);
    assert!(dup_act_e.contains("DISPATCH_IMMUTABLE"), "{dup_act_e}");

    assert_eq!(
        h.dispatch_exit("T001", winner_agent, true, "cancelled").0,
        0
    );
    // PR B F03: Post-exit same-agent retry allocates monotonic attempt_seq=2 cleanly in AttemptAwareV2
    // without overwriting attempt #1; close attempt #2 before continuing disjoint T002/T003 checks.
    let (retry_c, retry_o, retry_e) =
        h.dispatch_shared("T001", winner_agent, "1", &fp1, "src/t1.rs");
    assert_eq!(
        retry_c, 0,
        "post-exit same-agent retry must succeed: {retry_o}\n{retry_e}"
    );
    assert!(
        retry_o.contains("attempt_seq=2") && retry_o.contains("attempt_id=T001#2"),
        "expected attempt_seq=2 attempt_id=T001#2: {retry_o}"
    );
    let r_str = h.repo_str();
    let (ex2_c, ex2_o, ex2_e) = h.b3(&[
        "guard",
        "run-dispatch",
        "--repo-root",
        &r_str,
        "--namespace",
        "ship",
        "--run-id",
        &h.run_id,
        "--action",
        "exit",
        "--task-id",
        "T001",
        "--agent-id",
        winner_agent,
        "--attempt-id",
        "T001#2",
        "--host-confirmed",
        "--outcome",
        "cancelled",
    ]);
    assert_eq!(ex2_c, 0, "close T001#2 failed: {ex2_o}\n{ex2_e}");

    // Concurrent disjoint dispatches T002 and T003 under .state.lock both succeed cleanly.
    let (r2, r3) = std::thread::scope(|s| {
        let h2 = s.spawn(|| h.dispatch_shared("T002", "a2", "1", &fp2, "src/t2.rs"));
        let h3 = s.spawn(|| h.dispatch_shared("T003", "a3", "1", &fp3, "src/t3.rs"));
        (h2.join().unwrap(), h3.join().unwrap())
    });
    assert_eq!(r2.0, 0, "{r2:?}");
    assert_eq!(r3.0, 0, "{r3:?}");

    let (jc, j, raw) = h.run_check_json(&["--host-workers", "a2=running,a3=running"]);
    assert_eq!(jc, 0, "{raw}");
    assert_eq!(json_bool(&j, "snapshot_stable"), Some(true));
    assert_eq!(json_str(&j, "status"), "RUN_OK");
    let res_arr = j
        .get("active_reservations")
        .and_then(JsonValue::as_array)
        .unwrap();
    assert_eq!(res_arr.len(), 2, "{raw}");
}

#[test]
fn s08_cross_worktree_ownership_and_read_only_inspection() {
    let tmp = TempDirGuard::new("ri-s08");
    let repo = tmp.path.join("repo");
    clone_seeded_git_repo(&repo);
    let state_dir = tmp.path.join("state");
    fs::create_dir_all(&state_dir).unwrap();
    let sd_str = state_dir.to_string_lossy().into_owned();
    let bh_str = RunHarness::b3_home_str();
    let envs = [("B3_STATE_DIR", sd_str.as_str()), ("B3_HOME", &bh_str)];

    let wt_a = tmp.path.join("wt-a");
    let wt_b = tmp.path.join("wt-b");
    git_in(
        &repo,
        &["worktree", "add", "-qb", "feat/a", wt_a.to_str().unwrap()],
    );
    git_in(
        &repo,
        &["worktree", "add", "-qb", "feat/b", wt_b.to_str().unwrap()],
    );

    let (run_id, run_dir) = RunHarness::create_run(&wt_a, &state_dir, "ship", "owned");
    let base_sha = git_in(&wt_a, &["rev-parse", "HEAD"]);
    write_lf(
        &run_dir.join("master-plan.md"),
        &ship_plan("Ownership", "1", &[("T001", "", "src/app.txt", "ok")]),
    );
    let wt_a_str = wt_a.to_string_lossy().into_owned();
    let repo_str = repo.to_string_lossy().into_owned();
    let common_s = RunHarness::common_dir_for(&wt_a);
    write_lf(
        &run_dir.join("progress.md"),
        &format!(
            "{}{}",
            progress_header_full(
                &run_id,
                &repo_str,
                &common_s,
                &bh_str,
                "feat/a",
                "test-plan",
                &base_sha,
                "1",
                false
            ),
            pending_row("T001", &wt_a_str, &base_sha, "src/app.txt", "")
        ),
    );

    let current_dir = run_dir.parent().unwrap().parent().unwrap().join("current");
    let list_ptrs = || -> Vec<String> {
        fs::read_dir(&current_dir)
            .unwrap()
            .filter_map(|e| {
                e.ok()
                    .and_then(|x| x.file_name().to_str().map(str::to_string))
            })
            .collect()
    };
    let ptrs_before = list_ptrs();
    assert_eq!(ptrs_before.len(), 1);

    let wt_b_str = wt_b.to_string_lossy().into_owned();
    let run_wt_b = |args: &[&str], combined: bool| {
        if combined {
            run_b3_env_combined(args, None, &envs, &[])
        } else {
            run_b3_env(args, None, &envs, &[])
        }
    };
    let (c_live, o_live, e_live) = run_wt_b(
        &[
            "guard",
            "run-check",
            "--repo-root",
            &wt_b_str,
            "--run-id",
            &run_id,
            "--format",
            "json",
        ],
        false,
    );
    assert_eq!(c_live, 2, "{o_live}\n{e_live}");
    let j_live = parse_json(&o_live).unwrap();
    assert_eq!(json_str(&j_live, "status"), "RUN_BLOCKED");
    assert_eq!(
        json_str(&j_live, "ownership_status"),
        "owned_by_live_peer_worktree"
    );
    assert!(
        json_str_array(&j_live, "identity_blockers")
            .iter()
            .any(|b| b == "owned_by_live_peer_worktree"),
        "{o_live}"
    );
    assert_eq!(json_bool(&j_live, "can_adopt"), Some(false));

    // Read-only guarantee: worktree B still has no current pointer.
    let (res_b_c, _, res_b_e) = run_wt_b(&["guard", "resolve-run", "--repo-root", &wt_b_str], true);
    assert_ne!(res_b_c, 0);
    assert!(res_b_e.contains("NO_ACTIVE_RUN"), "{res_b_e}");

    // Delete worktree A directory: while wt_b is still on wrong branch feat/b, branch_mismatch keeps can_adopt=false;
    // once wt_b switches to feat/a after prune, ownership stays owned_by_missing_peer_worktree and can_adopt=true.
    b3::fs::remove_dir_tree_safely(&wt_a).expect("remove wt_a");
    let (c_wrong_br, o_wrong_br, e_wrong_br) = run_wt_b(
        &[
            "guard",
            "run-check",
            "--repo-root",
            &wt_b_str,
            "--run-id",
            &run_id,
            "--format",
            "json",
        ],
        false,
    );
    assert_eq!(c_wrong_br, 2, "{o_wrong_br}\n{e_wrong_br}");
    let j_wb = parse_json(&o_wrong_br).unwrap();
    assert_eq!(json_bool(&j_wb, "can_adopt"), Some(false), "{o_wrong_br}");
    assert!(json_str_array(&j_wb, "identity_blockers")
        .iter()
        .any(|b| b.contains("branch_mismatch")));

    git_in(&repo, &["worktree", "prune"]);
    git_in(&wt_b, &["checkout", "-q", "feat/a"]);
    let (c_miss, o_miss, e_miss) = run_wt_b(
        &[
            "guard",
            "run-check",
            "--repo-root",
            &wt_b_str,
            "--run-id",
            &run_id,
            "--format",
            "json",
        ],
        false,
    );
    assert_eq!(c_miss, 2, "{o_miss}\n{e_miss}");
    let j_miss = parse_json(&o_miss).unwrap();
    let own_miss = json_str(&j_miss, "ownership_status");
    assert!(
        own_miss.starts_with("owned_by_missing_peer_worktree("),
        "expected missing peer ownership, got {own_miss}"
    );
    assert_eq!(json_bool(&j_miss, "can_adopt"), Some(true));
    assert_eq!(
        list_ptrs(),
        ptrs_before,
        "run-check must never mutate current/*"
    );
    let (res_b2_c, _, res_b2_e) =
        run_wt_b(&["guard", "resolve-run", "--repo-root", &wt_b_str], true);
    assert_ne!(res_b2_c, 0);
    assert!(res_b2_e.contains("NO_ACTIVE_RUN"), "{res_b2_e}");
}

#[test]
fn s09_malformed_and_contradictory_checkpoints_fail_closed() {
    let h = RunHarness::new("ri-s09", "ship");
    let base_sha = h.head_sha();

    let plan_v2 = "# Malformed Checks\n- version: 2\n\n## Tasks\n### T001\n- depends_on: []\n- scope: src/app.txt\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n";
    h.write_plan(plan_v2);
    let fp1 = h.task_fp("T001");
    let wr = h.repo_str();

    // 1. Missing run_id
    h.write_progress(&format!(
        "# Progress\n- mode: standard\n- plan_version: 2\n- run_base_sha: {base_sha}\n\n## Tasks\n| id | status | scope |\n|---|---|---|\n| T001 | pending | src/app.txt |\n"
    ));
    let (c1, o1, _) = h.run_check_extra(&h.repo, &[]);
    assert_eq!(c1, 2, "{o1}");
    assert!(
        o1.contains("RUN_BLOCKED:") && o1.contains("missing_progress_run_id"),
        "{o1}"
    );

    // 2. Mismatched run_id
    h.write_progress(&format!(
        "{header}| T001 | pending | execution | SHARED_DISJOINT_WRITES | {wr} | {base_sha} | src/app.txt | none | pending | pending | pending | {fp1} | none | none | none | none |\n",
        header = progress_header_full(
            "20261201-0000-wrong",
            &wr,
            &RunHarness::common_dir_for(&h.repo),
            &RunHarness::b3_home_str(),
            "main",
            "test-plan",
            &base_sha,
            "2",
            false
        )
    ));
    let (c2, o2, _) = h.run_check_extra(&h.repo, &[]);
    assert_eq!(c2, 2, "{o2}");
    assert!(
        o2.contains("RUN_BLOCKED:") && o2.contains("contradictory_run_id"),
        "{o2}"
    );

    // 3. plan_version > plan.version
    h.write_progress(&format!(
        "{header}| T001 | pending | execution | SHARED_DISJOINT_WRITES | {wr} | {base_sha} | src/app.txt | none | pending | pending | pending | {fp1} | none | none | none | none |\n",
        header = h.progress_header(&base_sha, "5")
    ));
    let (c3, o3, _) = h.run_check_extra(&h.repo, &[]);
    assert_eq!(c3, 2, "{o3}");
    assert!(
        o3.contains("RUN_BLOCKED:") && o3.contains("contradictory_plan_version"),
        "{o3}"
    );

    // 4. plan_version < plan.version without `## Plan changes` and without `--baseline-plan`
    h.write_progress(&format!(
        "{header}| T001 | pending | execution | SHARED_DISJOINT_WRITES | {wr} | {base_sha} | src/app.txt | none | pending | pending | pending | {fp1} | none | none | none | none |\n",
        header = h.progress_header(&base_sha, "1")
    ));
    let (c4, o4, _) = h.run_check_extra(&h.repo, &[]);
    assert_eq!(c4, 2, "{o4}");
    assert!(
        o4.contains("RUN_BLOCKED:") && o4.contains("MISSING_PLAN_CHANGES"),
        "{o4}"
    );

    // 5. Duplicate table rows in progress.md
    h.write_progress(&format!(
        "{header}| T001 | pending | execution | SHARED_DISJOINT_WRITES | {wr} | {base_sha} | src/app.txt | none | pending | pending | pending | {fp1} | none | none | none | none |\n| T001 | pending | execution | SHARED_DISJOINT_WRITES | {wr} | {base_sha} | src/app.txt | none | pending | pending | pending | {fp1} | none | none | none | none |\n",
        header = h.progress_header(&base_sha, "2")
    ));
    let (c5, o5, _) = h.run_check_extra(&h.repo, &[]);
    assert_eq!(c5, 2, "{o5}");
    assert!(
        o5.contains("RUN_BLOCKED:") && o5.contains("duplicate_progress_row(T001)"),
        "{o5}"
    );

    // A duplicate progress row also blocks a stale reservation request.
    let (rc, ro, re) = h.dispatch_shared("T001", "a1", "2", &fp1, "src/app.txt");
    assert_eq!(rc, 2, "{ro}\n{re}");
    assert!(format!("{ro}\n{re}").contains("DISPATCH_RECOVERY_REQUIRED"));
    // Reconcile the previous case before checking contradictory active identities.
    h.write_progress(&h.progress_header(&base_sha, "2"));

    // 6. progress.md vs .dispatch identity contradiction (`## Active dispatch` mismatched agent)
    assert_eq!(
        h.dispatch_record(
            "T001",
            "a1",
            "2",
            &fp1,
            "SHARED_DISJOINT_WRITES",
            &h.repo,
            "src/app.txt",
            "",
        )
        .0,
        0
    );
    h.write_progress(&format!(
        "{header}| T001 | in_progress | execution | SHARED_DISJOINT_WRITES | {wr} | {base_sha} | src/app.txt | none | pending | pending | pending | {fp1} | none | a1 | 2 | {fp1} |\n\n## Active dispatch\n| work_id | phase | subagent_id | dispatch_plan_version | dispatch_fingerprint | read_paths | write_paths |\n|---|---|---|---|---|---|---|\n| T001 | execution | different-agent | 2 | {fp1} | none | src/app.txt |\n",
        header = h.progress_header(&base_sha, "2")
    ));
    let (c6, o6, _) = h.run_check_extra(&h.repo, &[]);
    assert_eq!(c6, 2, "{o6}");
    assert!(
        o6.contains("RUN_BLOCKED:") && o6.contains("contradictory_active_dispatch_table(T001)"),
        "{o6}"
    );

    // 7. Symlinked / reparse directory inside run_dir fails closed with STATE_UNSAFE (exit 2).
    b3::fs::remove_dir_tree_safely(&h.run_dir.join("dispatches")).unwrap();
    let decoy = h.tmp.path.join("decoy-dispatches");
    fs::create_dir_all(&decoy).unwrap();
    create_dir_link(&h.run_dir.join("dispatches"), &decoy);
    let (c7, o7, e7) = h.run_check_extra(&h.repo, &[]);
    assert_eq!(c7, 2, "{o7}\n{e7}");
    assert!(
        e7.contains("STATE_UNSAFE") || o7.contains("STATE_UNSAFE"),
        "expected STATE_UNSAFE rejection: out={o7}\nerr={e7}"
    );
    let _ = fs::remove_dir(h.run_dir.join("dispatches"));
}

#[test]
fn s10_missing_host_worker_status_and_unconfirmed_exit_rejection() {
    let h = RunHarness::new("ri-s10", "ship");
    let base_sha = h.head_sha();

    h.write_plan(
        r#"# Missing Host Worker Status
- version: 1

## Tasks
### T001
- depends_on: []
- scope: src/app.txt
- acceptance_criteria:
  - AC1: worker active
- verification: echo ok
"#,
    );
    let fp1 = h.task_fp("T001");
    assert_eq!(
        h.dispatch_record(
            "T001",
            "agent1",
            "1",
            &fp1,
            "SHARED_DISJOINT_WRITES",
            &h.repo,
            "src/app.txt",
            "",
        )
        .0,
        0
    );
    let wr = h.repo_str();
    h.write_progress(&format!(
        "{header}| T001 | in_progress | execution | SHARED_DISJOINT_WRITES | {wr} | {base_sha} | src/app.txt | none | pending | pending | pending | {fp1} | none | agent1 | 1 | {fp1} |\n",
        header = h.progress_header(&base_sha, "1")
    ));

    // Omitted --host-workers -> HOST_STATUS_UNAVAILABLE, reservation remains ACTIVE.
    let (c1, o1, e1) = h.run_check_extra(&h.repo, &[]);
    assert_eq!(c1, 0, "{o1}\n{e1}");
    assert!(
        o1.contains("reservation|T001|agent=agent1|")
            && o1.contains("host=HOST_STATUS_UNAVAILABLE|class=ACTIVE_VALID"),
        "{o1}"
    );
    assert!(
        o1.contains(
            "blocked|T001|reason=ACTIVE_WRITER_RESERVATION(agent1:HOST_STATUS_UNAVAILABLE)"
        ),
        "{o1}"
    );

    // Explicit "agent1=unknown" -> same HOST_STATUS_UNAVAILABLE, reservation stays ACTIVE.
    let (c2, o2, e2) = h.run_check_extra(&h.repo, &["--host-workers", "agent1=unknown"]);
    assert_eq!(c2, 0, "{o2}\n{e2}");
    assert!(
        o2.contains("host=HOST_STATUS_UNAVAILABLE|class=ACTIVE_VALID"),
        "{o2}"
    );

    // Exit without --host-confirmed rejected with DISPATCH_EXIT_UNCONFIRMED (exit 1).
    let (ec, eo, ee) = h.dispatch_exit("T001", "agent1", false, "completed");
    assert_eq!(ec, 1, "{eo}\n{ee}");
    assert!(ee.contains("DISPATCH_EXIT_UNCONFIRMED"), "{ee}");

    // Reservation still active after rejected exit.
    let (c3, o3, e3) = h.run_check_extra(&h.repo, &[]);
    assert_eq!(c3, 0, "{o3}\n{e3}");
    assert!(o3.contains("reservation|T001|agent=agent1|"), "{o3}");
}

#[test]
fn s11_shared_source_research_invalidation() {
    let h = RunHarness::new("ri-s11", "research-ship");
    let base_sha = h.head_sha();

    h.commit_file("sources/s1.md", "Source 1 v1\n", "add s1");
    h.commit_file("sources/s2.md", "Source 2 v1\n", "add s2");

    h.write_manifest("s1", "sources/s1.md");
    h.write_manifest("s2", "sources/s2.md");
    let r = h.repo_str();

    h.write_plan(
        r#"# Research Plan: Shared Source
- version: 1

## Units
### U001
- question: Ground claim C001 from S001
- depends_on: []
- claims: C001
- required_sources: S001
- owned_files: docs/u1.md
- acceptance_criteria:
  - AC1: extract s1
- verification: echo ok

### U002
- depends_on: [U001@C]
- claims: C002
- required_sources: S001
- owned_files: docs/u2.md
- acceptance_criteria:
  - AC1: synthesize s1
- verification: echo ok

### U003
- depends_on: []
- claims: C003
- required_sources: S002
- owned_files: docs/u3.md
- acceptance_criteria:
  - AC1: independent s2
- verification: echo ok

### U004
- depends_on: [U002@C]
- claims: C004
- required_sources: S002
- owned_files: docs/u4.md
- acceptance_criteria:
  - AC1: downstream synthesis
- verification: echo ok
"#,
    );
    h.write_evidence_index(
        r#"# Evidence Index
## Sources
| source_id | exact_ref_and_edition | local_path | manifest_ref | freshness_conditions |
| --- | --- | --- | --- | --- |
| S001 | Local S1 v1 | sources/s1.md | evidence/s1.manifest | sha256 |
| S002 | Local S2 v1 | sources/s2.md | evidence/s2.manifest | sha256 |

## Claims
| claim_id | unit | class | source_id_and_location | depends_on_claims | conditions | dispute_status | uncertainty |
| --- | --- | --- | --- | --- | --- | --- | --- |
| C001 | U001 | primary | S001 §1 | [] | fresh | AGREED | low |
| C002 | U002 | secondary-scholarly | S001 §2 | [] | fresh | AGREED | low |
| C003 | U003 | primary | S002 §1 | [] | fresh | AGREED | low |
| C004 | U004 | secondary-scholarly | S002 §2 | [C002] | fresh | AGREED | low |
"#,
    );

    let plan_p = h.plan_path();
    let ev_p = h.run_dir.join("evidence-index.md");
    let fp1 = h.plan_fp_for(&plan_p, Some(&ev_p), "U001");
    let fp2 = h.plan_fp_for(&plan_p, Some(&ev_p), "U002");
    let fp3 = h.plan_fp_for(&plan_p, Some(&ev_p), "U003");
    let fp4 = h.plan_fp_for(&plan_p, Some(&ev_p), "U004");
    let c_u1 = h.commit_file("docs/u1.md", "u1 notes\n", "U001");
    let c_u3 = h.commit_file("docs/u3.md", "u3 notes\n", "U003");

    h.write_progress(&format!(
        "{}| U001 | completed | C | SHARED_DISJOINT_WRITES | {r} | {base_sha} | docs/u1.md | {c_u1} | none | PASS | integrated | {fp1} | evidence/s1.manifest | none | none | none |\n| U002 | pending | D | SHARED_DISJOINT_WRITES | {r} | {c_u1} | docs/u2.md | none | none | pending | pending | {fp2} | none | none | none | none |\n| U003 | completed | C | SHARED_DISJOINT_WRITES | {r} | {c_u1} | docs/u3.md | {c_u3} | none | PASS | integrated | {fp3} | evidence/s2.manifest | none | none | none |\n| U004 | pending | D | SHARED_DISJOINT_WRITES | {r} | {c_u1} | docs/u4.md | none | none | pending | pending | {fp4} | none | none | none | none |\n",
        h.research_progress_header(&base_sha, "1")
    ));

    let (c_ok, j_ok, raw_ok) = h.run_check_json(&[]);
    assert_eq!(c_ok, 0, "{raw_ok}");
    assert_eq!(
        json_str_array(&j_ok, "valid_completed_work"),
        vec!["U001", "U003"]
    );
    assert_eq!(json_str_array(&j_ok, "eligible_candidates"), vec!["U002"]);

    // Modify shared source S001 (committed so repo stays clean).
    h.commit_file("sources/s1.md", "Source 1 v2 modified\n", "update s1");

    let (c_st, j_st, raw_st) = h.run_check_json(&[]);
    assert_eq!(c_st, 2, "{raw_st}");
    let ev_stale = json_str_array(j_st.get("evidence").unwrap(), "stale");
    assert!(
        ev_stale
            .iter()
            .any(|s| s.contains("EVIDENCE_STALE: sources/s1.md")),
        "{ev_stale:?}"
    );
    let stale_work = json_str_array(&j_st, "stale_or_unproven_work");
    assert!(
        stale_work
            .iter()
            .any(|s| s.starts_with("U001:") && s.contains("SOURCE_MANIFEST_STALE(S001)")),
        "{stale_work:?}"
    );
    let blocked = j_st
        .get("blocked_tasks")
        .and_then(JsonValue::as_array)
        .unwrap();
    assert!(
        blocked.iter().any(|b| json_str(b, "id") == "U001"
            && json_str(b, "reason").contains("INVALIDATED_NEEDS_RESET(stage=C)")),
        "{raw_st}"
    );
    assert!(
        blocked.iter().any(|b| json_str(b, "id") == "U002"
            && json_str(b, "reason").contains("WAITING_PREREQ(U001)")),
        "{raw_st}"
    );
    assert!(
        json_str_array(&j_st, "eligible_candidates").is_empty(),
        "{raw_st}"
    );
    let trans = json_str_array(&j_st, "affected_transitive_deps");
    assert!(trans.iter().any(|s| s == "U004:D"), "{trans:?}");
    assert_eq!(json_str_array(&j_st, "valid_completed_work"), vec!["U003"]);
}

#[test]
fn s12_withheld_and_disputed_research_claims_block_unit_promotion() {
    let h = RunHarness::new("ri-s12", "research-ship");
    let base_sha = h.head_sha();
    let head = h.commit_file("sources/s1.md", "Source 1\n", "add s1");
    h.write_manifest("s1", "sources/s1.md");
    let r = h.repo_str();

    h.write_plan(
        r#"# Research Plan: Claim Governance
- version: 1

## Units
### U001
- depends_on: []
- claims: C001
- required_sources: S001
- owned_files: docs/u1.md
- acceptance_criteria:
  - AC1: c1 claim
- verification: echo ok

### U002
- depends_on: []
- claims: C002
- required_sources: S001
- owned_files: docs/u2.md
- acceptance_criteria:
  - AC1: c2 agreed
- verification: echo ok
"#,
    );

    let ev_with_status = |c1_status: &str| {
        format!(
            r#"# Evidence Index
## Sources
| source_id | exact_ref_and_edition | local_path | manifest_ref | freshness_conditions |
| --- | --- | --- | --- | --- |
| S001 | Local S1 | sources/s1.md | evidence/s1.manifest | sha256 |

## Claims
| claim_id | unit | class | source_id_and_location | depends_on_claims | conditions | dispute_status | uncertainty |
| --- | --- | --- | --- | --- | --- | --- | --- |
| C001 | U001 | primary | S001 §1 | [] | cond1 | {c1_status} | high |
| C002 | U002 | primary | S001 §2 | [] | cond2 | AGREED | low |
"#
        )
    };

    for status in ["WITHHELD", "DISPUTED"] {
        h.write_evidence_index(&ev_with_status(status));
        let fp1 = h.plan_fp_for(
            &h.plan_path(),
            Some(&h.run_dir.join("evidence-index.md")),
            "U001",
        );
        let fp2 = h.plan_fp_for(
            &h.plan_path(),
            Some(&h.run_dir.join("evidence-index.md")),
            "U002",
        );

        // Mark U001 completed in progress.md; run-check must still keep it unproven.
        h.write_progress(&format!(
            "{}| U001 | completed | C | SHARED_DISJOINT_WRITES | {r} | {base_sha} | docs/u1.md | {head} | none | PASS | integrated | {fp1} | evidence/s1.manifest | none | none | none |\n| U002 | pending | C | SHARED_DISJOINT_WRITES | {r} | {head} | docs/u2.md | none | none | pending | pending | {fp2} | none | none | none | none |\n",
            h.research_progress_header(&base_sha, "1")
        ));

        let (code, j, raw) = h.run_check_json(&[]);
        assert_eq!(code, 2, "{status}:\n{raw}");
        let gov = j.get("governance").unwrap();
        assert_eq!(json_str(gov, "research"), "DISPUTED_OR_WITHHELD", "{raw}");
        assert_eq!(json_str(gov, "runtime"), "NOT_VERIFIED");
        assert_eq!(json_str(gov, "deployment"), "NOT_VERIFIED");
        assert!(
            json_str_array(&j, "valid_completed_work").is_empty(),
            "{raw}"
        );
        let unproven = json_str_array(j.get("evidence").unwrap(), "unproven");
        assert!(
            unproven
                .iter()
                .any(|s| s.starts_with(&format!("U001:claim:C001:{status}:"))),
            "{unproven:?}"
        );
        let stale = json_str_array(&j, "stale_or_unproven_work");
        assert!(
            stale
                .iter()
                .any(|s| s.starts_with("U001:") && s.contains("BLOCKED_RESEARCH_CLAIM")),
            "{stale:?}"
        );
        assert_eq!(json_str_array(&j, "eligible_candidates"), vec!["U002"]);
    }
}

#[test]
fn s13_unintegrated_isolated_worker_output_then_merged() {
    let h = RunHarness::new("ri-s13", "ship");
    let base_sha = h.head_sha();

    h.write_plan(
        r#"# Isolated Worker Output
- version: 1

## Tasks
### T001
- depends_on: []
- scope: src/t1.rs
- acceptance_criteria:
  - AC1: isolated commit
- verification: echo ok

### T002
- depends_on: [T001@integrated]
- scope: src/t2.rs
- acceptance_criteria:
  - AC1: depends on integrated T001
- verification: echo ok
"#,
    );
    let fp1 = h.task_fp("T001");
    let fp2 = h.task_fp("T002");

    let wt_worker = h.tmp.path.join("wt-worker");
    git_in(
        &h.repo,
        &[
            "worktree",
            "add",
            "-qb",
            "feat/t1",
            wt_worker.to_str().unwrap(),
        ],
    );

    assert_eq!(
        h.dispatch_record(
            "T001",
            "w1",
            "1",
            &fp1,
            "ISOLATED_WRITES",
            &wt_worker,
            "src/t1.rs",
            "",
        )
        .0,
        0
    );

    let wt_str = wt_worker.to_string_lossy().into_owned();
    let pr = h.repo_str();
    h.write_progress(&format!(
        "{header}| T001 | in_progress | execution | ISOLATED_WRITES | {wt_str} | {base_sha} | src/t1.rs | none | pending | pending | pending | {fp1} | none | w1 | 1 | {fp1} |\n| T002 | pending | execution | SHARED_DISJOINT_WRITES | {pr} | {base_sha} | src/t2.rs | none | pending | pending | pending | {fp2} | none | none | none | none |\n",
        header = h.progress_header(&base_sha, "1")
    ));

    let c_worker = RunHarness::commit_file_in(
        &wt_worker,
        "src/t1.rs",
        "pub fn t1() -> i32 { 1 }\n",
        "worker: T001",
    );
    let (vc, vo, ve) = h.verify_task(&wt_worker, "T001", "echo ok", "src/t1.rs");
    assert_eq!(vc, 0, "{vo}\n{ve}");
    assert_eq!(h.dispatch_exit("T001", "w1", true, "completed").0, 0);

    let r1 = h.receipt_path("T001");
    h.write_progress(&format!(
        "{header}| T001 | completed | execution | ISOLATED_WRITES | {wt_str} | {base_sha} | src/t1.rs | {c_worker} | {r1} | PASS | output_ready | {fp1} | none | w1 | 1 | {fp1} |\n| T002 | pending | execution | SHARED_DISJOINT_WRITES | {pr} | {base_sha} | src/t2.rs | none | pending | pending | pending | {fp2} | none | none | none | none |\n",
        header = h.progress_header(&base_sha, "1")
    ));

    // Before merge into parent HEAD: unintegrated prereq + T002 blocked + wt_worker is dirty_or_unintegrated.
    let (c_pre, j_pre, raw_pre) = h.run_check_json(&["--include-worktrees"]);
    assert_eq!(c_pre, 2, "{raw_pre}");
    assert!(
        json_str_array(&j_pre, "valid_completed_work").is_empty(),
        "{raw_pre}"
    );
    assert_eq!(
        json_str_array(&j_pre, "integration_prereqs"),
        vec![format!("integrate:T001:{c_worker}")],
        "{raw_pre}"
    );
    assert!(
        !json_str_array(&j_pre, "eligible_candidates").contains(&"T001".to_string()),
        "unintegrated output_ready T001 must not be re-dispatched: {raw_pre}"
    );
    assert!(
        !json_str_array(&j_pre, "eligible_candidates").contains(&"T002".to_string()),
        "{raw_pre}"
    );
    let blocked_pre = j_pre
        .get("blocked_tasks")
        .and_then(JsonValue::as_array)
        .unwrap();
    let t1_awaiting = blocked_pre
        .iter()
        .any(|b| json_str(b, "id") == "T001" && json_str(b, "reason") == "AWAITING_INTEGRATION");
    assert!(
        t1_awaiting,
        "expected T001 blocked with AWAITING_INTEGRATION: {raw_pre}"
    );
    let t2_reason = blocked_pre
        .iter()
        .find(|b| json_str(b, "id") == "T002")
        .map(|b| json_str(b, "reason"))
        .unwrap_or_default();
    assert!(
        t2_reason.contains("PREREQ_STAGE_UNMET(T001:have=output_ready,need=integrated)")
            || t2_reason.contains("PREREQ_OUTPUT_UNAVAILABLE(T001)"),
        "expected T002 blocked on unintegrated T001, got {t2_reason}"
    );
    let wt_pre = j_pre
        .get("worktrees")
        .and_then(JsonValue::as_array)
        .unwrap();
    let w_entry_pre = wt_pre
        .iter()
        .find(|w| {
            json_str(w, "root")
                .to_ascii_lowercase()
                .ends_with("wt-worker")
        })
        .unwrap();
    assert_eq!(json_str(w_entry_pre, "class"), "dirty_or_unintegrated");

    // Merge T001 commit into parent HEAD and update progress integration=integrated.
    git_in(&h.repo, &["merge", "--ff-only", "-q", "feat/t1"]);
    h.write_progress(&format!(
        "{header}| T001 | completed | execution | ISOLATED_WRITES | {wt_str} | {base_sha} | src/t1.rs | {c_worker} | {r1} | PASS | integrated | {fp1} | none | w1 | 1 | {fp1} |\n| T002 | pending | execution | SHARED_DISJOINT_WRITES | {pr} | {c_worker} | src/t2.rs | none | pending | pending | pending | {fp2} | none | none | none | none |\n",
        header = h.progress_header(&base_sha, "1")
    ));

    let (c_post, j_post, raw_post) = h.run_check_json(&["--include-worktrees"]);
    assert_eq!(c_post, 0, "{raw_post}");
    assert_eq!(
        json_str_array(&j_post, "valid_completed_work"),
        vec!["T001"]
    );
    assert_eq!(json_str_array(&j_post, "eligible_candidates"), vec!["T002"]);
    assert!(json_str_array(&j_post, "integration_prereqs").is_empty());
    let wt_post = j_post
        .get("worktrees")
        .and_then(JsonValue::as_array)
        .unwrap();
    let w_entry_post = wt_post
        .iter()
        .find(|w| {
            json_str(w, "root")
                .to_ascii_lowercase()
                .ends_with("wt-worker")
        })
        .unwrap();
    assert_eq!(json_str(w_entry_post, "class"), "completed_integrated");
    assert_eq!(
        w_entry_post
            .get("cleanup_candidate")
            .and_then(JsonValue::as_bool),
        Some(true)
    );
}

#[test]
fn s14_dirty_and_orphaned_worktree_health_classification_readonly() {
    let h = RunHarness::new("ri-s14", "ship");
    let base_sha = h.head_sha();

    h.write_plan(&ship_plan(
        "Worktree Health Matrix",
        "1",
        &[
            ("T001", "", "src/t1.rs", "active"),
            ("T002", "", "src/t2.rs", "integrated"),
            ("T003", "", "src/t3.rs", "dirty"),
            ("T004", "", "src/t4.rs", "orphan"),
        ],
    ));
    let (fp1, fp2, fp3, fp4) = (
        h.task_fp("T001"),
        h.task_fp("T002"),
        h.task_fp("T003"),
        h.task_fp("T004"),
    );

    let wt_active = h.add_worktree("wt-active", "feat/act");
    let wt_clean = h.add_worktree("wt-clean", "feat/cln");
    let wt_dirty = h.add_worktree("wt-dirty", "feat/drt");
    let wt_orphan = h.add_worktree("wt-orphan", "feat/orp");

    // Active dispatch on wt_active.
    assert_eq!(
        h.dispatch_record(
            "T001",
            "a1",
            "1",
            &fp1,
            "ISOLATED_WRITES",
            &wt_active,
            "src/t1.rs",
            "",
        )
        .0,
        0
    );

    // Completed & integrated commit in wt_clean (dispatched and verified while T002 is in_progress on wt_clean, then merged into parent main).
    assert_eq!(
        h.dispatch_record(
            "T002",
            "a2",
            "1",
            &fp2,
            "ISOLATED_WRITES",
            &wt_clean,
            "src/t2.rs",
            "",
        )
        .0,
        0
    );
    let c2 = RunHarness::commit_file_in(&wt_clean, "src/t2.rs", "pub fn t2() {}\n", "T002");
    h.write_progress(&format!(
        "{header}| T001 | in_progress | execution | ISOLATED_WRITES | {wa} | {base_sha} | src/t1.rs | none | pending | pending | pending | {fp1} | none | a1 | 1 | {fp1} |\n| T002 | in_progress | execution | ISOLATED_WRITES | {wc} | {base_sha} | src/t2.rs | {c2} | pending | pending | pending | {fp2} | none | a2 | 1 | {fp2} |\n",
        header = h.progress_header(&base_sha, "1"),
        wa = wt_active.to_string_lossy(),
        wc = wt_clean.to_string_lossy(),
    ));
    let (v2c, v2o, v2e) = h.verify_task(&wt_clean, "T002", "echo ok", "src/t2.rs");
    assert_eq!(v2c, 0, "{v2o}\n{v2e}");
    assert_eq!(h.dispatch_exit("T002", "a2", true, "completed").0, 0);
    git_in(&h.repo, &["merge", "--ff-only", "-q", "feat/cln"]);

    // Dirty uncommitted edit in wt_dirty.
    let dirty_marker = "UNCOMMITTED_DIRTY_CONTENT\n";
    write_lf(&wt_dirty.join("src/dirty_edit.rs"), dirty_marker);

    // Delete wt_orphan from disk while keeping git worktree registration + progress reference.
    b3::fs::remove_dir_tree_safely(&wt_orphan).unwrap();

    h.write_progress(&format!(
        "{header}| T001 | in_progress | execution | ISOLATED_WRITES | {wa} | {base_sha} | src/t1.rs | none | pending | pending | pending | {fp1} | none | a1 | 1 | {fp1} |\n| T002 | completed | execution | ISOLATED_WRITES | {wc} | {base_sha} | src/t2.rs | {c2} | {r2} | PASS | integrated | {fp2} | none | a2 | 1 | {fp2} |\n| T003 | pending | execution | ISOLATED_WRITES | {wd} | {base_sha} | src/t3.rs | none | pending | pending | pending | {fp3} | none | none | none | none |\n| T004 | pending | execution | ISOLATED_WRITES | {wo} | {base_sha} | src/t4.rs | none | pending | pending | pending | {fp4} | none | none | none | none |\n",
        header = h.progress_header(&base_sha, "1"),
        wa = wt_active.to_string_lossy(),
        wc = wt_clean.to_string_lossy(),
        wd = wt_dirty.to_string_lossy(),
        wo = wt_orphan.to_string_lossy(),
        r2 = h.receipt_path("T002"),
    ));

    let r_str = h.repo_str();
    let (hc, ho, he) = h.b3(&[
        "guard",
        "check-worktree",
        "--health",
        "--repo-root",
        &r_str,
        "--format",
        "json",
    ]);
    assert_eq!(hc, 2, "{ho}\n{he}");
    let jh = parse_json(&ho).unwrap();
    assert_eq!(json_str(&jh, "status"), "WORKTREE_HEALTH_ATTENTION");
    assert_eq!(json_i64(&jh, "active_owned_count"), Some(2));
    assert_eq!(json_i64(&jh, "completed_integrated_count"), Some(1));
    assert_eq!(json_i64(&jh, "dirty_or_unintegrated_count"), Some(1));
    assert_eq!(json_i64(&jh, "orphaned_or_missing_count"), Some(1));
    assert_eq!(json_i64(&jh, "cleanup_candidate_count"), Some(2));

    let entries = jh.get("entries").and_then(JsonValue::as_array).unwrap();
    let find_wt = |leaf: &str| {
        entries
            .iter()
            .find(|e| json_str(e, "root").to_ascii_lowercase().ends_with(leaf))
            .unwrap_or_else(|| panic!("missing worktree entry {leaf} in {ho}"))
    };
    for (leaf, expected_cls, expected_cleanup) in [
        ("wt-active", "active_owned", false),
        ("wt-clean", "completed_integrated", true),
        ("wt-dirty", "dirty_or_unintegrated", false),
        ("wt-orphan", "orphaned_or_missing", true),
    ] {
        let ent = find_wt(leaf);
        assert_eq!(json_str(ent, "class"), expected_cls);
        assert_eq!(json_bool(ent, "cleanup_candidate"), Some(expected_cleanup));
    }

    // Also verify run-check --include-worktrees reports the same health counts.
    let (rc, ro, re) = h.run_check_extra(
        &h.repo,
        &["--include-worktrees", "--host-workers", "a1=running"],
    );
    assert_eq!(rc, 2, "{ro}\n{re}");
    assert!(
        ro.contains("worktree_health=active_owned:2|completed_integrated:1|dirty_or_unintegrated:1|orphaned_or_missing:1|cleanup_candidates:2"),
        "{ro}"
    );

    // Strictly read-only: zero worktrees, branches, or dirty edits modified or removed.
    assert!(wt_active.is_dir());
    assert!(wt_clean.is_dir());
    assert!(wt_dirty.is_dir());
    assert_eq!(
        fs::read_to_string(wt_dirty.join("src/dirty_edit.rs")).unwrap(),
        dirty_marker
    );
    let branches = git_in(&h.repo, &["branch", "--list"]);
    for br in ["feat/act", "feat/cln", "feat/drt", "feat/orp"] {
        assert!(
            branches.contains(br),
            "branch {br} must remain intact: {branches}"
        );
    }
}

#[test]
fn s15_compact_context_packet_for_ship_and_research_ship() {
    // 1. Ship context packet
    let h = RunHarness::new("ri-s15-ship", "ship");
    let base_sha = h.head_sha();
    h.write_plan(
        r#"# Packet Ship Plan
- version: 1

## Architecture
FULL_PROSE_DO_NOT_DUMP

## Tasks
### T001
- depends_on: []
- scope: src/t1.rs
- acceptance_criteria:
  - AC1: t1 ready
- verification: echo ok

### T002
- depends_on: [T001@integrated]
- scope: src/t2.rs
- watched_paths: docs/guide.md
- consumed_outputs: T001:api_v1
- reqs: REQ-T2-OBJECTIVE
- acceptance_criteria:
  - AC1: implement T002 packet target
- verification: echo ok

### T003
- depends_on: []
- scope: src/unrelated_t3.rs
- acceptance_criteria:
  - UNRELATED_T003_AC_MARKER
- verification: cargo test unrelated_t3
"#,
    );
    let fp1 = h.task_fp("T001");
    let fp2 = h.task_fp("T002");
    let fp3 = h.task_fp("T003");
    let c1 = h.commit_file("src/t1.rs", "pub fn t1() {}\n", "T001");
    assert_eq!(h.verify_task(&h.repo, "T001", "echo ok", "src/t1.rs").0, 0);
    // Inject marker in T001 log body to ensure packet does not dump log contents.
    write_lf(
        &h.run_dir.join("evidence/T001.verify.log"),
        "LOG_BODY_DO_NOT_DUMP\n",
    );
    assert_eq!(
        h.dispatch_record(
            "T002",
            "impl-t2",
            "1",
            &fp2,
            "SHARED_DISJOINT_WRITES",
            &h.repo,
            "src/t2.rs",
            "docs/guide.md",
        )
        .0,
        0
    );
    let wr = h.repo_str();
    h.write_progress(&format!(
        "{header}| T001 | completed | execution | SHARED_DISJOINT_WRITES | {wr} | {base_sha} | src/t1.rs | {c1} | {r1} | PASS | integrated | {fp1} | none | a1 | 1 | {fp1} |\n| T002 | in_progress | execution | SHARED_DISJOINT_WRITES | {wr} | {c1} | src/t2.rs | none | pending | pending | pending | {fp2} | none | impl-t2 | 1 | {fp2} |\n| T003 | pending | execution | SHARED_DISJOINT_WRITES | {wr} | {c1} | src/unrelated_t3.rs | none | pending | pending | pending | {fp3} | none | none | none | none |\n",
        header = h.progress_header(&base_sha, "1"),
        r1 = h.receipt_path("T001"),
    ));

    let (pc_c, po_c, pe_c) = h.run_check_extra(
        &h.repo,
        &["--packet", "T002", "--host-workers", "impl-t2=running"],
    );
    assert_eq!(pc_c, 0, "{po_c}\n{pe_c}");
    assert!(po_c.contains("PACKET_OK:"), "{po_c}");
    assert!(po_c.contains("blocker=none"), "{po_c}");
    assert!(po_c.contains("objective=REQ-T2-OBJECTIVE"), "{po_c}");
    assert!(
        po_c.contains("acs=AC1: implement T002 packet target"),
        "{po_c}"
    );
    assert!(po_c.contains("owned_paths=src/t2.rs"), "{po_c}");
    assert!(
        po_c.contains("read_only_paths=docs/guide.md,T001:api_v1"),
        "{po_c}"
    );
    assert!(po_c.contains("prereq_outputs=T001:integrated:"), "{po_c}");
    assert!(po_c.contains("verify_cmd=echo ok"), "{po_c}");
    assert!(po_c.contains("dispatch=agent=impl-t2|"), "{po_c}");
    assert!(po_c.contains("refs=plan:"), "{po_c}");
    for forbidden in [
        "T003",
        "UNRELATED_T003_AC_MARKER",
        "FULL_PROSE_DO_NOT_DUMP",
        "LOG_BODY_DO_NOT_DUMP",
    ] {
        assert!(
            !po_c.contains(forbidden),
            "packet leaked {forbidden}:\n{po_c}"
        );
    }

    let (pc_j, pj, praw) =
        h.run_check_json(&["--packet", "T002", "--host-workers", "impl-t2=running"]);
    assert_eq!(pc_j, 0, "{praw}");
    assert_eq!(json_str(&pj, "status"), "PACKET_OK");
    assert_eq!(json_str(&pj, "task_id"), "T002");
    assert_eq!(json_str(&pj, "verification_cmd"), "echo ok");
    assert!(pj.get("artifact_refs").is_some());
    assert!(!praw.contains("UNRELATED_T003_AC_MARKER"));

    // Non-packet run-check still surfaces T002's own active-writer reservation.
    let (fc, fo, fe) = h.run_check_extra(&h.repo, &["--host-workers", "impl-t2=running"]);
    assert_eq!(fc, 0, "{fo}\n{fe}");
    assert!(
        fo.contains("blocked|T002|reason=ACTIVE_WRITER_RESERVATION(impl-t2:HOST_RUNNING)"),
        "{fo}"
    );

    // 2. Research Ship context packet
    let hr = RunHarness::new("ri-s15-res", "research-ship");
    let rbase = hr.head_sha();
    hr.commit_file("sources/s1.md", "SOURCE_DOC_BODY_DO_NOT_DUMP\n", "add s1");
    hr.write_manifest("s1", "sources/s1.md");
    let rr = hr.repo_str();
    hr.write_plan(
        r#"# Research Plan: Packet Check
- version: 1

## Units
### U001
- question: RQ_U001_OBJECTIVE
- depends_on: []
- claims: C001
- required_sources: S001
- owned_files: docs/u1.md
- acceptance_criteria:
  - AC_U001_VERIFY
- verification: echo ok

### U002
- question: UNRELATED_U002_MARKER
- depends_on: []
- claims: C002
- required_sources: S001
- owned_files: docs/u2.md
- acceptance_criteria:
  - AC_U002
- verification: echo ok
"#,
    );
    hr.write_evidence_index(
        r#"# Evidence Index
## Sources
| source_id | exact_ref_and_edition | local_path | manifest_ref | freshness_conditions |
| --- | --- | --- | --- | --- |
| S001 | Local S1 | sources/s1.md | evidence/s1.manifest | sha256 |

## Claims
| claim_id | unit | class | source_id_and_location | depends_on_claims | conditions | dispute_status | uncertainty |
| --- | --- | --- | --- | --- | --- | --- | --- |
| C001 | U001 | primary | S001 §1 | [] | cond1 | AGREED | low |
| C002 | U002 | primary | S001 §2 | [] | cond2 | AGREED | low |
"#,
    );
    let rfp1 = hr.plan_fp_for(
        &hr.plan_path(),
        Some(&hr.run_dir.join("evidence-index.md")),
        "U001",
    );
    let rfp2 = hr.plan_fp_for(
        &hr.plan_path(),
        Some(&hr.run_dir.join("evidence-index.md")),
        "U002",
    );
    hr.write_progress(&format!(
        "{}| U001 | pending | C | SHARED_DISJOINT_WRITES | {rr} | {rbase} | docs/u1.md | none | none | pending | pending | {rfp1} | none | none | none | none |\n| U002 | pending | C | SHARED_DISJOINT_WRITES | {rr} | {rbase} | docs/u2.md | none | none | pending | pending | {rfp2} | none | none | none | none |\n",
        hr.research_progress_header(&rbase, "1")
    ));
    let (rc_j, rj, rraw) = hr.run_check_json(&["--packet", "U001"]);
    assert_eq!(rc_j, 0, "{rraw}");
    assert_eq!(json_str(&rj, "status"), "PACKET_OK");
    assert_eq!(json_str(&rj, "objective"), "RQ_U001_OBJECTIVE");
    let srefs = json_str_array(&rj, "source_refs");
    assert!(
        srefs.iter().any(|s| s.starts_with("S001:FRESH:")),
        "{srefs:?}"
    );
    let crefs = json_str_array(&rj, "claim_refs");
    assert!(
        crefs.iter().any(|s| s.starts_with("C001:S001:")),
        "{crefs:?}"
    );
    assert!(!rraw.contains("UNRELATED_U002_MARKER"));
    assert!(!rraw.contains("SOURCE_DOC_BODY_DO_NOT_DUMP"));
}

#[test]
fn s16_hook_blocks_raw_writes_to_dispatch_records() {
    let h = RunHarness::new("ri-s16", "ship");
    let r_str = h.repo_str();
    let sd_str = h.state_dir.to_string_lossy().into_owned();
    let run_hook_write = |rel: &str| {
        let target = format!("{}/{rel}", h.run_dir.to_string_lossy().replace('\\', "/"));
        let payload = format!(
            "{{\"hook_event_name\":\"preToolUse\",\"tool_name\":\"Write\",\"tool_input\":{{\"file_path\":\"{}\"}}}}",
            target.replace('\\', "\\\\")
        );
        run_b3_env(
            &[
                "hook",
                "run",
                "--host",
                "cursor",
                "--event",
                "preToolUse",
                "--repo-root",
                &r_str,
                "--mode",
                "enforce",
                "--payload",
                &payload,
            ],
            None,
            &[("B3_STATE_DIR", sd_str.as_str())],
            &["B3_HOOK_ACTIVE"],
        )
    };

    let (hc, ho, he) = run_hook_write("dispatches/t001__a1__00000000.dispatch");
    assert_ne!(
        hc, 0,
        "hook must block raw write to dispatch file: {ho}\n{he}"
    );
    assert!(
        ho.contains("HOOK_BLOCKED") || he.contains("HOOK_BLOCKED"),
        "out={ho}\nerr={he}"
    );
    let parsed = parse_json(&ho).expect("cursor preToolUse deny JSON");
    assert_eq!(json_str(&parsed, "permission"), "deny");

    // Contrast: writing own worktree's AgentRunFile (progress.md) is allowed.
    let (ok_c, ok_o, ok_e) = run_hook_write("progress.md");
    assert_eq!(ok_c, 0, "own progress.md must be allowed: {ok_o}\n{ok_e}");
    let ok_parsed = parse_json(&ok_o).expect("cursor preToolUse allow JSON");
    assert_eq!(json_str(&ok_parsed, "permission"), "allow");
}

#[test]
fn s17_review_hardening_accept_result_commit_proof_and_baseline_containment() {
    let h = RunHarness::new("ri-s17", "ship");
    let base_sha = h.head_sha();
    let plan = "\
# Hardening Plan
- version: 1

## Original requirements
- REQ1: hardening checks

## Invariants
- INV1: fail closed

## Tasks
### T001
- depends_on: []
- scope: src/a.rs
- acceptance_criteria:
  - AC1: verified
- verification: echo ok

### T002
- depends_on: []
- scope: src/b.rs
- acceptance_criteria:
  - AC1: verified
- verification: echo ok
";
    h.write_plan(plan);
    let fp1 = h.task_fp("T001");
    let fp2 = h.task_fp("T002");

    // Verify working tree for T001 WITHOUT committing, yet claim completed in progress.md.
    write_lf(&h.repo.join("src/a.rs"), "pub fn a() -> i32 { 1 }\n");
    let (v1c, v1o, v1e) = h.verify_task(&h.repo, "T001", "echo ok", "src/a.rs");
    assert_eq!(v1c, 0, "{v1o}\n{v1e}");

    // Dispatch T002 to worker `agent-real` ONLY via run-dispatch.
    let (d2c, d2o, d2e) = h.dispatch_record(
        "T002",
        "agent-real",
        "1",
        &fp2,
        "SHARED_DISJOINT_WRITES",
        &h.repo,
        "src/b.rs",
        "none",
    );
    assert_eq!(d2c, 0, "{d2o}\n{d2e}");

    // Progress claims T001 completed with NO commit SHA, and T002 pending without impl_agent.
    let prod = h.repo_str();
    h.write_progress(&format!(
        "{}|T001|completed|execution|SHARED_DISJOINT_WRITES|{prod}|{base_sha}|src/a.rs|||PASS|integrated|{fp1}|none||||\n{}",
        h.progress_header(&base_sha, "1")
            .replace("- run_status: running", "- run_status: PASS"),
        pending_row("T002", &prod, &base_sha, "src/b.rs", &fp2),
    ));

    // 1. T001 completed without commit SHA -> MISSING_COMMIT_SHA, release stays NOT_READY even with run_status=PASS.
    let (c1, j1, o1) = h.run_check_json(&[]);
    assert_eq!(c1, 2, "{o1}");
    assert!(
        json_str_array(&j1, "stale_or_unproven_work")
            .iter()
            .any(|s| s.contains("T001:MISSING_COMMIT_SHA")),
        "completed Ship code task without commit must be rejected: {o1}"
    );
    assert!(json_str_array(&j1, "valid_completed_work").is_empty());
    let gov = j1.get("governance").expect("governance");
    assert_eq!(json_str(gov, "release"), "NOT_READY");

    // 2. --accept-result for wrong agent on T002 -> RESULT_REJECT:DISPATCH_IDENTITY_MISMATCH.
    let accept_wrong = format!("task=T002,agent=agent-other,version=1,fp={fp2}");
    let (c2, j2, o2) = h.run_check_json(&["--accept-result", &accept_wrong]);
    assert_eq!(c2, 2, "{o2}");
    assert_eq!(
        json_str(&j2, "result_acceptance"),
        "RESULT_REJECT:DISPATCH_IDENTITY_MISMATCH"
    );

    // 3. --accept-result on T001 (no dispatch file, empty impl_agent) -> RESULT_REJECT:NO_DISPATCH_RECORD.
    let accept_empty = format!("task=T001,agent=ghost,version=1,fp={fp1}");
    let (c3, j3, o3) = h.run_check_json(&["--accept-result", &accept_empty]);
    assert_eq!(c3, 2, "{o3}");
    assert_eq!(
        json_str(&j3, "result_acceptance"),
        "RESULT_REJECT:NO_DISPATCH_RECORD"
    );

    // 4. --baseline-plan outside repo/state root -> RUN_CHECK_FAIL (exit 1).
    let outside = h.tmp.path.join("outside-plan.md");
    write_lf(&outside, plan);
    let out_s = outside.to_string_lossy().into_owned();
    let (c4, o4, e4) = h.run_check_extra(&h.repo, &["--baseline-plan", &out_s]);
    assert_eq!(c4, 1, "outside baseline-plan must be rejected: {o4}\n{e4}");
    assert!(
        o4.contains("RUN_CHECK_FAIL") || e4.contains("RUN_CHECK_FAIL"),
        "expected RUN_CHECK_FAIL: {o4}\n{e4}"
    );

    // 5. --accept-result with nonexistent/untrusted worker_root -> INVALID_WORKER_ROOT (F2-2).
    let bad_wr = h.tmp.path.join("missing-wr").to_string_lossy().into_owned();
    let accept_bad_wr = format!("task=T002,agent=agent-t2,version=1,fp={fp2},worker_root={bad_wr}");
    let (c5, j5, o5) = h.run_check_json(&["--accept-result", &accept_bad_wr]);
    assert_eq!(c5, 2, "{o5}");
    assert_eq!(
        json_str(&j5, "result_acceptance"),
        "RESULT_REJECT:INVALID_WORKER_ROOT"
    );

    // 6. Forged progress.md impl_agent row without immutable .dispatch record still rejects (F2-1).
    h.write_progress(&format!(
        "{}{}{}",
        h.progress_header(&base_sha, "1"),
        active_row("T001", &prod, &base_sha, "src/a.rs", &fp1, "ghost"),
        pending_row("T002", &prod, &base_sha, "src/b.rs", &fp2),
    ));
    let (c6, j6, o6) = h.run_check_json(&["--accept-result", &accept_empty]);
    assert_eq!(c6, 2, "{o6}");
    assert_eq!(
        json_str(&j6, "result_acceptance"),
        "RESULT_REJECT:NO_DISPATCH_RECORD"
    );

    // 7. run-dispatch rejects UNC worker_root without probing share (F5-1).
    let (c7, o7, e7) = h.b3(&[
        "guard",
        "run-dispatch",
        "--repo-root",
        &h.repo_str(),
        "--namespace",
        "ship",
        "--action",
        "record",
        "--task-id",
        "T001",
        "--agent-id",
        "agent-unc",
        "--plan-version",
        "1",
        "--fingerprint",
        &fp1,
        "--mode",
        "SHARED_DISJOINT_WRITES",
        "--worker-root",
        r"\\unc-server\share\repo",
        "--write-paths",
        "src/a.rs",
    ]);
    assert_eq!(c7, 1, "UNC worker_root must fail dispatch: {o7}\n{e7}");
    assert!(
        o7.contains("DISPATCH_FAIL") || e7.contains("DISPATCH_FAIL"),
        "{o7}\n{e7}"
    );

    // 8. Compact run-check & packet strip ANSI CSI / CR / bidi from metadata (F6-1, F6-2).
    let dirty_plan = "# Dirty Meta Plan\n- version: 1\x1b[31m\u{202E}\n\n## Tasks\n### T001\n- depends_on: []\n- scope: src/a.rs\n- acceptance_criteria:\n  - AC1: a\x1b[32m\n- verification: echo ok\n";
    h.write_plan(dirty_plan);
    let (_c8, o8, _e8) = h.run_check_extra(&h.repo, &[]);
    let (_c9, o9, _e9) = h.run_check_extra(&h.repo, &["--packet", "T001"]);
    assert!(!o8.is_empty() && !o9.is_empty(), "expected compact output");
    for out in [&o8, &o9] {
        assert!(!out.contains('\x1b'), "ANSI escape leaked: {out:?}");
        assert!(!out.contains('\u{202E}'), "bidi char leaked: {out:?}");
        assert!(!out.contains('\r'), "CR leaked: {out:?}");
    }
}

#[test]
fn s18_f01_research_source_manifest_required_for_all_sources() {
    let h = RunHarness::new("ri-s18", "research-ship");
    let base_sha = h.head_sha();
    h.commit_file("sources/s1.md", "Source 1\n", "s1");
    h.commit_file("sources/s2.md", "Source 2\n", "s2");
    h.commit_file("sources/s3.md", "Source 3\n", "s3");

    h.write_plan(
        r#"# Research Plan F01
- version: 1

## Units
### U001
- depends_on: []
- claims: C001
- required_sources: S001, S002
- owned_files: docs/u1.md
- acceptance_criteria:
  - AC1: ground u1 from all required + claim-owned sources
- verification: echo ok
"#,
    );
    h.write_evidence_index(&format!(
        "{}\n## Claims\n| claim_id | unit | class | source_id_and_location | depends_on_claims | conditions | dispute_status | uncertainty |\n| --- | --- | --- | --- | --- | --- | --- | --- |\n| C001 | U001 | primary | S003 §1 | [] | fresh | AGREED | low |\n",
        evidence_index(&[
            ("S001", "sources/s1.md", "evidence/s1.manifest"),
            ("S002", "sources/s2.md", "evidence/s2.manifest"),
            ("S003", "sources/s3.md", "evidence/s3.manifest"),
        ])
    ));

    let fp1 = h.plan_fp_for(
        &h.plan_path(),
        Some(&h.run_dir.join("evidence-index.md")),
        "U001",
    );
    let c1 = h.commit_file("docs/u1.md", "u1 analysis\n", "U001");
    let wr = h.repo_str();
    let write_u1_prog = |ev_ref: &str| {
        h.write_progress(&format!(
            "{header}| U001 | completed | C | SHARED_DISJOINT_WRITES | {wr} | {base_sha} | docs/u1.md | {c1} | none | PASS | integrated | {fp1} | {ev_ref} | none | none | none |\n",
            header = h.research_progress_header(&base_sha, "1")
        ));
    };

    // 1. Arbitrary progress.md evidence_refs without manifest on disk must NEVER count as proof.
    write_u1_prog("evidence/forged-notes.md");
    let (c_none, j_none, o_none) = h.run_check_json(&[]);
    assert_eq!(c_none, 2, "{o_none}");
    let completed = |report: &JsonValue| {
        report
            .get("valid_completed_work")
            .and_then(JsonValue::as_array)
            .expect("run-check emits valid_completed_work")
            .iter()
            .any(|id| id.as_str() == Some("U001"))
    };
    assert!(!completed(&j_none), "{o_none}");
    let stale_none = json_str_array(&j_none, "stale_or_unproven_work");
    assert!(
        stale_none
            .iter()
            .any(|s| s.starts_with("U001:") && s.contains("MISSING_RESEARCH_SOURCE_EVIDENCE")),
        "{stale_none:?}"
    );

    // 2. Partial manifest coverage (S001 fresh, S002 and claim-owned S003 missing) must still fail closed.
    h.write_manifest("s1", "sources/s1.md");
    write_u1_prog("evidence/s1.manifest");
    let (c_part, j_part, o_part) = h.run_check_json(&[]);
    assert_eq!(c_part, 2, "{o_part}");
    assert!(json_str_array(&j_part, "valid_completed_work").is_empty());
    let stale_part = json_str_array(&j_part, "stale_or_unproven_work");
    assert!(
        stale_part
            .iter()
            .any(|s| s.contains("S002") && s.contains("S003")),
        "expected missing S002 and claim-owned S003: {stale_part:?}"
    );

    // 3. Complete fresh manifests covering every required + claim-owned source -> RUN_OK.
    h.write_manifest("s2", "sources/s2.md");
    h.write_manifest("s3", "sources/s3.md");
    let (c_ok, j_ok, o_ok) = h.run_check_json(&[]);
    assert_eq!(c_ok, 0, "{o_ok}");
    assert_eq!(json_str(&j_ok, "status"), "RUN_OK");
    assert!(completed(&j_ok), "{o_ok}");
    assert_eq!(json_str_array(&j_ok, "valid_completed_work"), vec!["U001"]);
    let gov = j_ok.get("governance").unwrap();
    assert_eq!(json_str(gov, "research"), "EVIDENCE_VALIDATED");

    // 3b. F-01: Unvalidated/injected phase strings and lowercase 'g' stage bypasses must fail closed.
    for (bad_phase, expected_reason) in [
        ("C:integrated,C002=E:integrated", "INVALID_RESEARCH_PHASE"),
        ("g", "MISSING_VERIFY_RECEIPT"),
    ] {
        h.write_progress(&format!(
            "{header}| U001 | completed | {bad_phase} | SHARED_DISJOINT_WRITES | {wr} | {base_sha} | docs/u1.md | {c1} | none | PASS | integrated | {fp1} | evidence/s1.manifest | none | none | none |\n",
            header = h.research_progress_header(&base_sha, "1")
        ));
        let (cp, jp, op) = h.run_check_json(&[]);
        assert_eq!(cp, 2, "{op}");
        assert!(
            json_str_array(&jp, "valid_completed_work").is_empty(),
            "{op}"
        );
        assert!(
            json_str_array(&jp, "stale_or_unproven_work")
                .iter()
                .any(|s| s.contains(expected_reason)),
            "expected {expected_reason} for phase '{bad_phase}': {op}"
        );
    }

    // 4. Mixed resolved + TBD placeholder source must STILL fail closed (never drop TBD).
    h.write_plan(
        r#"# Research Plan F01 Mixed TBD
- version: 1

## Units
### U001
- depends_on: []
- claims: C001
- required_sources: S001, TBD
- owned_files: docs/u1.md
- acceptance_criteria:
  - AC1: reject unresolved source placeholder
- verification: echo ok
"#,
    );
    let fp_tbd = h.plan_fp_for(
        &h.plan_path(),
        Some(&h.run_dir.join("evidence-index.md")),
        "U001",
    );
    h.write_progress(&format!(
        "{header}| U001 | completed | C | SHARED_DISJOINT_WRITES | {wr} | {base_sha} | docs/u1.md | {c1} | none | PASS | integrated | {fp_tbd} | evidence/s1.manifest | none | none | none |\n",
        header = h.research_progress_header(&base_sha, "1")
    ));
    let (c_tbd, j_tbd, o_tbd) = h.run_check_json(&[]);
    assert_eq!(c_tbd, 2, "{o_tbd}");
    let stale_tbd = json_str_array(&j_tbd, "stale_or_unproven_work");
    assert!(
        stale_tbd.iter().any(|s| s.contains("TBD")),
        "expected unresolved TBD source rejection: {stale_tbd:?}"
    );
}

#[test]
fn s19_f02_transitive_invalidation_revokes_completion_and_dependent_readiness() {
    let h = RunHarness::new("ri-s19", "ship");
    let base_sha = h.head_sha();

    h.write_plan(&ship_plan(
        "Transitive Revocation",
        "1",
        &[
            ("T001", "", "src/t1.rs", "t1"),
            ("T002", "T001@integrated", "src/t2.rs", "t2"),
            ("T003", "T002@integrated", "src/t3.rs", "t3"),
        ],
    ));
    let (fp1, fp2, fp3) = (h.task_fp("T001"), h.task_fp("T002"), h.task_fp("T003"));
    let c1 = h.commit_file("src/t1.rs", "pub fn t1() {}\n", "T001");
    assert_eq!(h.verify_task(&h.repo, "T001", "echo ok", "src/t1.rs").0, 0);
    let c2 = h.commit_file("src/t2.rs", "pub fn t2() {}\n", "T002");
    assert_eq!(h.verify_task(&h.repo, "T002", "echo ok", "src/t2.rs").0, 0);

    let wr = h.repo_str();
    h.write_progress(&format!(
        "{}{}{}{}",
        h.progress_header(&base_sha, "1"),
        done_row(
            "T001",
            &wr,
            &base_sha,
            "src/t1.rs",
            &c1,
            &h.receipt_path("T001"),
            &fp1,
            "a1"
        ),
        done_row(
            "T002",
            &wr,
            &c1,
            "src/t2.rs",
            &c2,
            &h.receipt_path("T002"),
            &fp2,
            "a2"
        ),
        pending_row("T003", &wr, &c2, "src/t3.rs", &fp3),
    ));

    // Baseline: T001 & T002 valid completed, T003 eligible.
    let (c0, j0, o0) = h.run_check_json(&[]);
    assert_eq!(c0, 0, "{o0}");
    assert_eq!(
        json_str_array(&j0, "valid_completed_work"),
        vec!["T001", "T002"]
    );
    assert_eq!(json_str_array(&j0, "eligible_candidates"), vec!["T003"]);

    // Invalidate T001 -> T001 AND completed T002 are revoked before final DAG; T003 is no longer eligible.
    let (c_inv, j_inv, o_inv) = h.run_check_json(&["--changed-tasks", "T001"]);
    assert_eq!(c_inv, 2, "{o_inv}");
    assert!(
        json_str_array(&j_inv, "valid_completed_work").is_empty(),
        "{o_inv}"
    );
    assert!(
        json_str_array(&j_inv, "eligible_candidates").is_empty(),
        "{o_inv}"
    );
    let stale = json_str_array(&j_inv, "stale_or_unproven_work");
    assert!(stale.iter().any(|s| s.starts_with("T001:")), "{stale:?}");
    assert!(
        stale.iter().any(|s| s.starts_with("T002:INVALIDATED")),
        "{stale:?}"
    );
    let trans = json_str_array(&j_inv, "affected_transitive_deps");
    assert!(
        trans.iter().any(|s| s.starts_with("T002:"))
            && trans.iter().any(|s| s.starts_with("T003:")),
        "{trans:?}"
    );

    // F-02: Non-reserved blocked row with integration=output_ready must never emit output or unblock dependents.
    h.write_progress(&format!(
        "{}{}{}{}",
        h.progress_header(&base_sha, "1"),
        progress_row(
            "T001",
            "blocked",
            "SHARED_DISJOINT_WRITES",
            &wr,
            &base_sha,
            "src/t1.rs",
            &c1,
            &h.receipt_path("T001"),
            "PASS",
            "output_ready",
            &fp1,
            "none",
            "none",
            "none"
        ),
        pending_row("T002", &wr, &c1, "src/t2.rs", &fp2),
        pending_row("T003", &wr, &c2, "src/t3.rs", &fp3),
    ));
    let (cb, jb, ob) = h.run_check_json(&[]);
    assert_eq!(cb, 2, "{ob}");
    assert!(
        json_str_array(&jb, "eligible_candidates").is_empty(),
        "{ob}"
    );
    assert!(
        json_str_array(&jb, "stale_or_unproven_work")
            .iter()
            .any(|s| s.contains("CONTRADICTORY_BLOCKED_WITH_OUTPUT")),
        "{ob}"
    );
}

fn pr101sol_check_revocation(reason: &str) {
    let h = RunHarness::new("pr101sol-loss", "ship");
    let base = h.head_sha();
    h.write_plan(&ship_plan(
        "Proof loss",
        "1",
        &[
            ("A", "", "src/a.rs", "a"),
            ("B", "A@integrated", "src/b.rs", "b"),
            ("C", "B@integrated", "src/c.rs", "c"),
            ("D", "", "src/d.rs", "d"),
        ],
    ));
    let a = h.commit_file("src/a.rs", "pub fn a() {}\n", "A");
    assert_eq!(h.verify_task(&h.repo, "A", "echo ok", "src/a.rs").0, 0);
    let b = h.commit_file("src/b.rs", "pub fn b() {}\n", "B");
    assert_eq!(h.verify_task(&h.repo, "B", "echo ok", "src/b.rs").0, 0);
    let wr = h.repo_str();
    let header = h.progress_header(&base, "1");
    let receipt = h.receipt_path("A");
    let a_row = done_row(
        "A",
        &wr,
        &base,
        "src/a.rs",
        &a,
        &receipt,
        &h.task_fp("A"),
        "a1",
    );
    let b_row = done_row(
        "B",
        &wr,
        &a,
        "src/b.rs",
        &b,
        &h.receipt_path("B"),
        &h.task_fp("B"),
        "b1",
    );
    let control = || {
        h.write_progress(&format!("{header}{a_row}{b_row}"));
        let (code, json, raw) = h.run_check_json(&[]);
        assert_eq!(code, 0, "{raw}");
        assert_eq!(
            json_str_array(&json, "valid_completed_work"),
            vec!["A", "B"]
        );
        assert_eq!(json_str_array(&json, "eligible_candidates"), vec!["C", "D"]);
    };
    control();
    let original = fs::read(&receipt).unwrap();
    if reason == "MISSING_VERIFY_RECEIPT" {
        fs::remove_file(&receipt).unwrap();
    } else if reason == "VERIFY_FAILED_RECEIPT" {
        // Change only the outcome of A's receipt. Keep its scope and command intact.
        let failed = std::str::from_utf8(&original).unwrap().replace(
            "\nexit_code=0\nstatus=PASS\n",
            "\nexit_code=1\nstatus=FAIL\nfailure_kind=command_failed\n",
        );
        assert!(failed.contains("\nstatus=FAIL\n"));
        fs::write(&receipt, failed).unwrap();
    } else {
        let rejected = a_row.replace("| PASS |", "| FAIL |");
        assert_ne!(rejected, a_row);
        h.write_progress(&format!("{header}{rejected}{b_row}"));
    }
    // No --changed-tasks, file drift, replan or commit supplied to seed invalidation.
    let (code, json, raw) = h.run_check_json(&[]);
    assert_eq!(code, 2, "{raw}");
    let stale = json_str_array(&json, "stale_or_unproven_work");
    assert!(
        stale
            .iter()
            .any(|s| s.starts_with("A:") && s.contains(reason)),
        "{raw}"
    );
    let completed = json_str_array(&json, "valid_completed_work");
    assert!(!completed.iter().any(|s| s == "A" || s == "B"), "{raw}");
    let eligible = json_str_array(&json, "eligible_candidates");
    assert!(!eligible.iter().any(|s| s == "C"), "{raw}");
    assert!(eligible.iter().any(|s| s == "D"), "{raw}");
    let (_, packet, raw) = h.run_check_json(&["--packet", "C"]);
    assert_eq!(
        json_str_array(&packet, "required_dependency_outputs"),
        vec!["B:pending:none"],
        "{raw}"
    );
    if reason != "REVIEW_FAIL" {
        fs::write(&receipt, original).unwrap();
    }
    control();
}

#[test]
fn pr101sol_failed_producer_review_blocks_grandchild() {
    pr101sol_check_revocation("REVIEW_FAIL");
}

#[test]
fn pr101sol_missing_producer_receipt_blocks_grandchild() {
    pr101sol_check_revocation("MISSING_VERIFY_RECEIPT");
}

#[test]
fn pr101sol_failed_producer_receipt_blocks_grandchild() {
    pr101sol_check_revocation("VERIFY_FAILED_RECEIPT");
}

#[test]
fn s19_scope_drift_and_integration_rejection_revoke_transitive_proof() {
    let h = RunHarness::new("ri-s19-proof-revocation", "ship");
    let base = h.head_sha();
    h.write_plan(&ship_plan(
        "Observed Change",
        "1",
        &[
            ("A", "", "src/a.rs", "a"),
            ("B", "A@integrated", "src/b.rs", "b"),
            ("C", "B@integrated", "src/c.rs", "c"),
            ("D", "", "src/d.rs", "d"),
        ],
    ));
    let a = h.commit_file("src/a.rs", "pub fn a() {}\n", "A");
    assert_eq!(h.verify_task(&h.repo, "A", "echo ok", "src/a.rs").0, 0);
    let b = h.commit_file("src/b.rs", "pub fn b() {}\n", "B");
    assert_eq!(h.verify_task(&h.repo, "B", "echo ok", "src/b.rs").0, 0);
    let wr = h.repo_str();
    let header = h.progress_header(&base, "1");
    let a_row = done_row(
        "A",
        &wr,
        &base,
        "src/a.rs",
        &a,
        &h.receipt_path("A"),
        &h.task_fp("A"),
        "a1",
    );
    let b_row = done_row(
        "B",
        &wr,
        &a,
        "src/b.rs",
        &b,
        &h.receipt_path("B"),
        &h.task_fp("B"),
        "b1",
    );
    let assert_valid = || {
        h.write_progress(&format!("{header}{a_row}{b_row}"));
        let (code, json, raw) = h.run_check_json(&[]);
        assert_eq!(code, 0, "{raw}");
        assert_eq!(
            json_str_array(&json, "valid_completed_work"),
            vec!["A", "B"]
        );
        assert_eq!(json_str_array(&json, "eligible_candidates"), vec!["C", "D"]);
    };
    let assert_revoked = |reason: &str| {
        let (code, json, raw) = h.run_check_json(&[]);
        assert_eq!(code, 2, "{raw}");
        assert!(
            json_str_array(&json, "valid_completed_work").is_empty(),
            "{raw}"
        );
        assert_eq!(
            json_str_array(&json, "eligible_candidates"),
            vec!["D"],
            "{raw}"
        );
        let stale = json_str_array(&json, "stale_or_unproven_work");
        assert!(stale.iter().any(|s| s.starts_with(reason)), "{raw}");
        assert!(
            stale.iter().any(|s| s.starts_with("B:INVALIDATED")),
            "{raw}"
        );
        let transitive = json_str_array(&json, "affected_transitive_deps");
        for id in ["B:", "C:"] {
            assert!(transitive.iter().any(|s| s.starts_with(id)), "{raw}");
        }
        let (code, packet, raw) = h.run_check_json(&["--packet", "C"]);
        assert_eq!(code, 2, "{raw}");
        assert_eq!(
            json_str_array(&packet, "required_dependency_outputs"),
            vec!["B:pending:none"]
        );
    };

    assert_valid();
    for (integration, reason) in [
        ("pending", "A:PENDING_INTEGRATION"),
        ("integarted", "A:INVALID_INTEGRATION(integarted)"),
    ] {
        let rejected_row = a_row.replace("| integrated |", &format!("| {integration} |"));
        h.write_progress(&format!("{header}{rejected_row}{b_row}"));
        assert_revoked(reason);
    }
    assert_valid();
    h.commit_file(
        "src/a.rs",
        "pub fn a_changed() {}\n",
        "change only A's scope",
    );
    assert_revoked("A:SCOPE_MODIFIED_AFTER_COMMIT");
}

#[test]
fn s20_f03_accept_result_fail_closed_matrix() {
    let h = RunHarness::new("ri-s20", "ship");
    let base_sha = h.head_sha();
    let wr = h.repo_str();
    h.write_plan(&ship_plan(
        "F03 Matrix",
        "1",
        &[("T001", "", "src/a.rs", "a ok")],
    ));
    let fp1 = h.task_fp("T001");
    assert_eq!(h.dispatch_shared("T001", "a1", "1", &fp1, "src/a.rs").0, 0);
    let write_valid_prog = || {
        h.write_progress(&format!(
            "{}{}",
            h.progress_header(&base_sha, "1"),
            active_row("T001", &wr, &base_sha, "src/a.rs", &fp1, "a1"),
        ));
    };
    write_valid_prog();

    // --packet combined with --accept-result must fail CLI validation (exit 1).
    let (cp, op, ep) = h.run_check_extra(
        &h.repo,
        &[
            "--packet",
            "T001",
            "--accept-result",
            &format!("task=T001,agent=a1,version=1,fp={fp1},mode=SHARED_DISJOINT_WRITES,worker_root={wr}"),
        ],
    );
    assert_eq!(cp, 1, "{op}\n{ep}");

    let wrong_repo = h.tmp.path.join("wrong-repo");
    clone_seeded_git_repo(&wrong_repo);
    let wrong_wr = wrong_repo.to_string_lossy().into_owned();
    let full_spec = format!(
        "task=T001,agent=a1,version=1,fp={fp1},mode=SHARED_DISJOINT_WRITES,worker_root={wr}"
    );

    // F03: Completed host exit (a1=exited) while immutable dispatch remains active MUST accept (exit 0).
    let (ce, je, oe) =
        h.run_check_json(&["--accept-result", &full_spec, "--host-workers", "a1=exited"]);
    assert_eq!(ce, 0, "expected accept on valid exited host handoff: {oe}");
    assert_eq!(json_str(&je, "result_acceptance"), "RESULT_ACCEPT", "{oe}");

    for (spec, extra, expected) in [
        (
            format!("task=T001,agent=a1,version=1,fp={fp1},worker_root={wr}"),
            &["--host-workers", "a1=running"][..],
            "RESULT_REJECT:MISSING_MODE",
        ),
        (
            format!("task=T001,agent=a1,version=1,fp={fp1},mode=SHARED_DISJOINT_WRITES"),
            &["--host-workers", "a1=running"][..],
            "RESULT_REJECT:MISSING_WORKER_ROOT",
        ),
        (
            format!("task=T001,agent=a1,version=1,fp={fp1},mode=SHARED_DISJOINT_WRITES,worker_root={wrong_wr}"),
            &["--host-workers", "a1=running"][..],
            "RESULT_REJECT:WORKER_ROOT_WRONG_REPO",
        ),
        (
            full_spec.clone(),
            &[][..],
            "RESULT_REJECT:MISSING_HOST_WORKER_STATUS",
        ),
        (
            full_spec.clone(),
            &["--host-workers", "a1=failed"][..],
            "RESULT_REJECT:HOST_WORKER_FAILED",
        ),
        (
            full_spec.clone(),
            &["--host-workers", "a1=running", "--changed-tasks", "T001"][..],
            "RESULT_REJECT:TASK_INVALIDATED",
        ),
    ] {
        let mut args = vec!["--accept-result", &spec];
        args.extend_from_slice(extra);
        let (c, j, o) = h.run_check_json(&args);
        assert_eq!(c, 2, "expected reject for {expected}: {o}");
        assert!(
            json_str(&j, "result_acceptance").starts_with(expected),
            "expected {expected}, got: {o}"
        );
    }

    // F03: Failed progress row rejects even when host reports exited.
    h.write_progress(&format!(
        "{}{}",
        h.progress_header(&base_sha, "1"),
        progress_row(
            "T001",
            "failed",
            "SHARED_DISJOINT_WRITES",
            &wr,
            &base_sha,
            "src/a.rs",
            "none",
            "pending",
            "pending",
            "pending",
            &fp1,
            "a1",
            "1",
            &fp1,
        ),
    ));
    let (cfp, jfp, ofp) =
        h.run_check_json(&["--accept-result", &full_spec, "--host-workers", "a1=exited"]);
    assert_eq!(cfp, 2, "{ofp}");
    assert_eq!(
        json_str(&jfp, "result_acceptance"),
        "RESULT_REJECT:TASK_FAILED"
    );

    // Contradictory/invalid run identity must reject acceptance (never RESULT_ACCEPT with RUN_BLOCKED).
    h.write_progress("# Progress\n- mode: standard\n- plan_version: 1\n");
    let (cb, jb, ob) = h.run_check_json(&[
        "--accept-result",
        &full_spec,
        "--host-workers",
        "a1=running",
    ]);
    assert_eq!(cb, 2, "{ob}");
    assert_eq!(json_str(&jb, "status"), "RUN_BLOCKED");
    assert_eq!(
        json_str(&jb, "result_acceptance"),
        "RESULT_REJECT:RUN_IDENTITY_OR_CHECKPOINT_INVALID"
    );

    // Active reservation on a checkpoint-blocked task must emit TASK_BLOCKED(CHECKPOINT_BLOCKED).
    h.write_progress(&format!(
        "{}{}",
        h.progress_header(&base_sha, "1"),
        progress_row(
            "T001",
            "blocked",
            "SHARED_DISJOINT_WRITES",
            &wr,
            &base_sha,
            "src/a.rs",
            "none",
            "pending",
            "pending",
            "pending",
            &fp1,
            "a1",
            "1",
            &fp1
        ),
    ));
    let (ctb, jtb, otb) = h.run_check_json(&[
        "--accept-result",
        &full_spec,
        "--host-workers",
        "a1=running",
    ]);
    assert_eq!(ctb, 2, "{otb}");
    assert_eq!(
        json_str(&jtb, "result_acceptance"),
        "RESULT_REJECT:TASK_BLOCKED(CHECKPOINT_BLOCKED)"
    );

    // F03: Exit dispatch -> DISPATCH_ALREADY_EXITED even when host=exited.
    write_valid_prog();
    assert_eq!(h.dispatch_exit("T001", "a1", true, "completed").0, 0);
    let (cae, jae, oae) =
        h.run_check_json(&["--accept-result", &full_spec, "--host-workers", "a1=exited"]);
    assert_eq!(cae, 2, "{oae}");
    assert_eq!(
        json_str(&jae, "result_acceptance"),
        "RESULT_REJECT:DISPATCH_ALREADY_EXITED"
    );

    // Active reservation on task with unmet prerequisite + SEQUENTIAL exclusivity.
    let hd = RunHarness::new("ri-s20-dep", "ship");
    let hd_base = hd.head_sha();
    let hd_wr = hd.repo_str();
    hd.write_plan(&ship_plan(
        "Unmet Prereq & Sequential",
        "1",
        &[
            ("T001", "", "src/t1.rs", "t1"),
            ("T002", "T001@integrated", "src/t2.rs", "t2"),
        ],
    ));
    let hd_fp1 = hd.task_fp("T001");
    let hd_fp2 = hd.task_fp("T002");
    assert_eq!(
        hd.dispatch_record(
            "T002",
            "a2",
            "1",
            &hd_fp2,
            "SEQUENTIAL",
            &hd.repo,
            "src/t2.rs",
            "",
        )
        .0,
        0
    );
    assert_eq!(
        hd.dispatch_shared("T001", "a1", "1", &hd_fp1, "src/t1.rs")
            .0,
        2
    );
    hd.write_progress(&format!(
        "{}{}{}",
        hd.progress_header(&hd_base, "1"),
        pending_row("T001", &hd_wr, &hd_base, "src/t1.rs", &hd_fp1),
        progress_row(
            "T002",
            "in_progress",
            "SEQUENTIAL",
            &hd_wr,
            &hd_base,
            "src/t2.rs",
            "none",
            "pending",
            "pending",
            "pending",
            &hd_fp2,
            "a2",
            "1",
            &hd_fp2
        ),
    ));
    let spec_unmet =
        format!("task=T002,agent=a2,version=1,fp={hd_fp2},mode=SEQUENTIAL,worker_root={hd_wr}");
    let (cu, ju, ou) = hd.run_check_json(&[
        "--accept-result",
        &spec_unmet,
        "--host-workers",
        "a2=running",
    ]);
    assert_eq!(cu, 2, "{ou}");
    assert_eq!(
        json_str(&ju, "result_acceptance"),
        "RESULT_REJECT:TASK_BLOCKED(WAITING_PREREQ(T001))"
    );

    // ResearchShip stage validation: missing/mismatched stage rejected; matching stage accepted.
    let hr = RunHarness::new("ri-s20-rs", "research-ship");
    hr.commit_file("sources/s1.md", "Source 1\n", "s1");
    hr.write_manifest("s1", "sources/s1.md");
    hr.write_plan(
        r#"# Research Stage Check
- version: 1

## Units
### U001
- depends_on: []
- required_sources: S001
- owned_files: docs/u1.md
- acceptance_criteria:
  - AC1: ok
- verification: echo ok
"#,
    );
    hr.write_evidence_index(&evidence_index(&[(
        "S001",
        "sources/s1.md",
        "evidence/s1.manifest",
    )]));
    let fp_u1 = hr.plan_fp_for(
        &hr.plan_path(),
        Some(&hr.run_dir.join("evidence-index.md")),
        "U001",
    );
    assert_eq!(
        hr.dispatch_with_stage("U001", "a1", "1", &fp_u1, "C", "docs/u1.md")
            .0,
        0
    );
    let hr_wr = hr.repo_str();
    let hr_base = hr.head_sha();
    hr.write_progress(&format!(
        "{}| U001 | in_progress | C | SHARED_DISJOINT_WRITES | {hr_wr} | {hr_base} | docs/u1.md | none | pending | pending | pending | {fp_u1} | evidence/s1.manifest | a1 | 1 | {fp_u1} |\n",
        hr.research_progress_header(&hr_base, "1")
    ));
    for bad_stage in ["", "stage=G"] {
        let spec = if bad_stage.is_empty() {
            format!("task=U001,agent=a1,version=1,fp={fp_u1},mode=SHARED_DISJOINT_WRITES,worker_root={hr_wr}")
        } else {
            format!("task=U001,agent=a1,version=1,fp={fp_u1},{bad_stage},mode=SHARED_DISJOINT_WRITES,worker_root={hr_wr}")
        };
        let (cr, jr, oraw) =
            hr.run_check_json(&["--accept-result", &spec, "--host-workers", "a1=running"]);
        assert_eq!(cr, 2, "{oraw}");
        assert_eq!(
            json_str(&jr, "result_acceptance"),
            "RESULT_REJECT:DISPATCH_IDENTITY_MISMATCH"
        );
    }
    let ok_spec = format!(
        "task=U001,agent=a1,version=1,fp={fp_u1},stage=C,mode=SHARED_DISJOINT_WRITES,worker_root={hr_wr}"
    );
    let (co, jo, ooraw) =
        hr.run_check_json(&["--accept-result", &ok_spec, "--host-workers", "a1=running"]);
    assert_eq!(co, 0, "{ooraw}");
    assert_eq!(json_str(&jo, "result_acceptance"), "RESULT_ACCEPT");
    hr.write_progress(&format!(
        "{}| U001 | in_progress | D | SHARED_DISJOINT_WRITES | {hr_wr} | {hr_base} | docs/u1.md | none | pending | pending | pending | {fp_u1} | evidence/s1.manifest | a1 | 1 | {fp_u1} |\n",
        hr.research_progress_header(&hr_base, "1")
    ));
    let (c, j, out) =
        hr.run_check_json(&["--accept-result", &ok_spec, "--host-workers", "a1=running"]);
    assert_eq!(c, 2, "{out}");
    assert!(
        json_str(&j, "result_acceptance").starts_with("RESULT_REJECT"),
        "{out}"
    );
    let (c, _, out) =
        hr.run_check_json(&["--accept-result", &ok_spec, "--host-workers", "a1=exited"]);
    assert_eq!(c, 2, "{out}");
}

#[test]
fn s21_f04_context_packet_canonical_scope_and_separate_active_dispatch() {
    let h = RunHarness::new("ri-s21", "ship");
    let base_sha = h.head_sha();
    let wr = h.repo_str();
    h.write_plan(
        r#"# F04 Canonical Packet Scope
- version: 1

## Tasks
### T001
- depends_on: []
- scope: src/canon.rs
- watched_paths: docs/spec.md
- acceptance_criteria:
  - AC1: keep scope strict
- verification: echo ok
"#,
    );
    let fp1 = h.task_fp("T001");
    h.write_progress(&format!(
        "{}{}",
        h.progress_header(&base_sha, "1"),
        progress_row(
            "T001",
            "pending",
            "SHARED_DISJOINT_WRITES",
            &wr,
            &base_sha,
            "src/canon.rs,src/stale_expanded.rs",
            "none",
            "pending",
            "pending",
            "pending",
            &fp1,
            "none",
            "none",
            "none"
        ),
    ));
    write_lf(
        &h.run_dir.join("approach").join("T001.md"),
        "# Approach T001\n- scope: src/approach_override.rs\n- read_only_deps: docs/extra.md, .env, ../escape.rs\n",
    );

    let (c0, j0, o0) = h.run_check_json(&["--packet", "T001"]);
    assert_eq!(c0, 0, "{o0}");
    assert_eq!(json_str(&j0, "status"), "PACKET_OK");
    assert_eq!(json_str_array(&j0, "owned_paths"), vec!["src/canon.rs"]);
    let ro0 = json_str_array(&j0, "read_only_paths");
    assert!(
        ro0.contains(&"docs/spec.md".to_string()) && ro0.contains(&"docs/extra.md".to_string()),
        "{ro0:?}"
    );
    assert!(
        !ro0.iter()
            .any(|p| p.contains(".env") || p.contains("escape.rs")),
        "{ro0:?}"
    );

    assert_eq!(
        h.dispatch_record(
            "T001",
            "a1",
            "1",
            &fp1,
            "SHARED_DISJOINT_WRITES",
            &h.repo,
            "src/canon.rs",
            "docs/active_read.md",
        )
        .0,
        0
    );
    let (c1, j1, o1) = h.run_check_json(&["--packet", "T001"]);
    assert_eq!(
        c1, 0,
        "authorized dispatch packet must return PACKET_OK: {o1}"
    );
    assert_eq!(json_str(&j1, "status"), "PACKET_OK", "{o1}");
    assert_eq!(
        json_str_array(&j1, "owned_paths"),
        vec!["src/canon.rs"],
        "{o1}"
    );
    assert_eq!(
        json_str_array(&j1, "active_dispatch_write_paths"),
        vec!["src/canon.rs"]
    );
    assert_eq!(
        json_str_array(&j1, "active_dispatch_read_paths"),
        vec!["docs/active_read.md"]
    );
}

#[test]
fn s22_copied_executable_spawn_retry_policy_is_bounded_and_exact() {
    use std::process::{ExitStatus, Output};
    use std::time::Duration;

    let completed = |code: u32| {
        #[cfg(unix)]
        use std::os::unix::process::ExitStatusExt;
        #[cfg(windows)]
        use std::os::windows::process::ExitStatusExt;
        #[cfg(unix)]
        let status = ExitStatus::from_raw((code as i32) << 8);
        #[cfg(windows)]
        let status = ExitStatus::from_raw(code);
        Output {
            status,
            stdout: b"completed stdout".to_vec(),
            stderr: b"completed stderr".to_vec(),
        }
    };
    let delay = |ms| Duration::from_millis(ms);
    let mut calls = 0;
    let mut waits = Vec::new();
    let recovered = common::retry_copied_executable_output(
        true,
        || {
            calls += 1;
            if calls == 1 {
                Err(std::io::Error::from_raw_os_error(26))
            } else {
                Ok(completed(0))
            }
        },
        |d| waits.push(d),
    )
    .unwrap();
    assert_eq!(calls, 2);
    assert_eq!(waits, [delay(20)]);
    assert_eq!(recovered.status.code(), Some(0));

    // Persistent Linux ETXTBSY must stop with the same errno after five waits.
    calls = 0;
    waits.clear();
    let failed = common::retry_copied_executable_output(
        true,
        || {
            calls += 1;
            Err(std::io::Error::from_raw_os_error(26))
        },
        |d| waits.push(d),
    )
    .unwrap_err();
    assert_eq!(failed.raw_os_error(), Some(26));
    assert_eq!(calls, 6);
    assert_eq!(
        waits,
        [delay(20), delay(40), delay(80), delay(160), delay(320)]
    );

    // No retry of unrelated errno on Linux, or the same raw errno elsewhere.
    for (linux, errno) in [(true, 2), (false, 26)] {
        calls = 0;
        waits.clear();
        let failed = common::retry_copied_executable_output(
            linux,
            || {
                calls += 1;
                Err(std::io::Error::from_raw_os_error(errno))
            },
            |d| waits.push(d),
        )
        .unwrap_err();
        assert_eq!(failed.raw_os_error(), Some(errno));
        assert_eq!(calls, 1);
        assert!(waits.is_empty());
    }

    // A real completed status (even failure) is not a spawn error.
    calls = 0;
    waits.clear();
    let nonzero = common::retry_copied_executable_output(
        true,
        || {
            calls += 1;
            Ok(completed(7))
        },
        |d| waits.push(d),
    )
    .unwrap();
    assert_eq!(nonzero.status.code(), Some(7));
    assert_eq!(nonzero.stdout, b"completed stdout");
    assert_eq!(nonzero.stderr, b"completed stderr");
    assert_eq!(calls, 1);
    assert!(waits.is_empty());
}

#[test]
fn s22_f05_complete_resume_identity_and_deferred_can_adopt() {
    let h = RunHarness::new("ri-s22", "ship");
    let base_sha = h.head_sha();
    let wr = h.repo_str();
    let common = RunHarness::common_dir_for(&h.repo);
    let bh = RunHarness::b3_home_str();
    let ship_md = ship_plan("F05 Identity", "1", &[("T001", "", "src/a.rs", "a ok")]);
    h.write_plan(&ship_md);
    let fp1 = h.task_fp("T001");
    let row = pending_row("T001", &wr, &base_sha, "src/a.rs", &fp1);
    let write_meta_prog = |lines: &[&str]| {
        let meta = lines.join("\n");
        h.write_progress(&format!(
            "# Progress\n- run_id: {id}\n- mode: standard\n- plan_version: 1\n- run_base_sha: {base_sha}\n- run_status: running\n{meta}\n## Tasks\n| id | status | phase | mode | worker_root | task_base | scope | commit_shas | verification | review | integration | task_spec_fingerprint | evidence_refs | impl_agent | dispatch_plan_version | dispatch_fingerprint |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|\n{row}",
            id = h.run_id
        ));
    };
    let assert_blocked_result = |expected_sub: &str, (c, o, e): (i32, String, String)| {
        assert_eq!(c, 2, "expected blocked ({expected_sub}): {o}\n{e}");
        let j = parse_json(&o).unwrap();
        assert_eq!(json_str(&j, "status"), "RUN_BLOCKED", "{o}");
        assert_eq!(json_bool(&j, "can_adopt"), Some(false), "{o}");
        assert!(
            json_str_array(&j, "identity_blockers")
                .iter()
                .any(|b| b.contains(expected_sub)),
            "expected {expected_sub} in identity_blockers: {o}"
        );
    };
    let assert_blocked = |expected_sub: &str, extra_env: &[(&str, &str)], remove_keys: &[&str]| {
        let mut envs = vec![("B3_HOME", bh.as_str())];
        if extra_env.iter().any(|(k, _)| *k == "B3_HOME") || remove_keys.contains(&"B3_HOME") {
            envs.clear();
        }
        envs.extend_from_slice(extra_env);
        let result = h.b3_with_env(
            &[
                "guard",
                "run-check",
                "--repo-root",
                &wr,
                "--namespace",
                "ship",
                "--format",
                "json",
            ],
            &envs,
            remove_keys,
        );
        assert_blocked_result(expected_sub, result);
    };

    let pr_line = format!("- product_root: {wr}");
    let cm_line = format!("- repo_common_dir: {common}");
    let bh_line = format!("- b3_home: {bh}");
    let pid_line = "- plan_id: test-plan";
    let br_line = "- branch: main";

    // 0. Fail closed when any required identity field is omitted.
    write_meta_prog(&[&pr_line, &cm_line, &bh_line, br_line]);
    assert_blocked("missing_plan_id", &[], &[]);
    write_meta_prog(&[&pr_line, &bh_line, pid_line, br_line]);
    assert_blocked("missing_repo_common_dir", &[], &[]);
    write_meta_prog(&[&cm_line, &bh_line, pid_line, br_line]);
    assert_blocked("missing_product_root", &[], &[]);
    write_meta_prog(&[&pr_line, &cm_line, pid_line, br_line]);
    assert_blocked("missing_b3_home", &[], &[]);
    write_meta_prog(&[&pr_line, &cm_line, &bh_line, pid_line]);
    assert_blocked("missing_branch", &[], &[]);

    // 0b. plan_id mismatch, repo_common_dir mismatch, and `branch: HEAD` must NOT bypass.
    write_meta_prog(&[
        &pr_line,
        &cm_line,
        &bh_line,
        "- plan_id: wrong-slug",
        br_line,
    ]);
    assert_blocked("plan_id_mismatch", &[], &[]);
    let bad_common = h
        .tmp
        .path
        .join("other-common.git")
        .to_string_lossy()
        .into_owned();
    write_meta_prog(&[
        &pr_line,
        &format!("- repo_common_dir: {bad_common}"),
        &bh_line,
        pid_line,
        br_line,
    ]);
    assert_blocked("common_dir_mismatch", &[], &[]);
    write_meta_prog(&[&pr_line, &cm_line, &bh_line, pid_line, "- branch: HEAD"]);
    assert_blocked("branch_mismatch(expected=HEAD,actual=main)", &[], &[]);

    // 1. Detached HEAD
    write_meta_prog(&[&pr_line, &cm_line, &bh_line, pid_line, br_line]);
    git_in(&h.repo, &["checkout", "--detach", "-q", "HEAD"]);
    assert_blocked("DETACHED_HEAD", &[], &[]);
    git_in(&h.repo, &["checkout", "-q", "main"]);

    // 2. product_root mismatch, missing, and symlinked/relative identity fields fail closed (S1, S2).
    let other_repo = h.tmp.path.join("other-repo");
    clone_seeded_git_repo(&other_repo);
    let other_line = format!("- product_root: {}", other_repo.to_string_lossy());
    write_meta_prog(&[&other_line, &cm_line, &bh_line, pid_line, br_line]);
    assert_blocked("product_root_mismatch", &[], &[]);
    let missing_pr = format!(
        "- product_root: {}",
        h.tmp.path.join("missing-prod-root").to_string_lossy()
    );
    write_meta_prog(&[&missing_pr, &cm_line, &bh_line, pid_line, br_line]);
    assert_blocked("product_root_missing", &[], &[]);
    let sym_git = h.tmp.path.join("sym-git");
    create_dir_link(&sym_git, &h.repo.join(".git"));
    let sym_cm_line = format!("- repo_common_dir: {}", sym_git.to_string_lossy());
    write_meta_prog(&[&pr_line, &sym_cm_line, &bh_line, pid_line, br_line]);
    assert_blocked("unsafe_repo_common_dir", &[], &[]);
    write_meta_prog(&[
        &pr_line,
        "- repo_common_dir: .git",
        &bh_line,
        pid_line,
        br_line,
    ]);
    assert_blocked("unsafe_repo_common_dir", &[], &[]);

    // 3. B3_HOME mismatch, symlink rejection, and `.b3/home` pointer path safety (S2, S3).
    let alt_home = h.tmp.path.join("alt-b3-home");
    fs::create_dir_all(alt_home.join("skills")).unwrap();
    let alt_home_s = alt_home.to_string_lossy().into_owned();
    let sym_bh = h.tmp.path.join("sym-b3-home");
    create_dir_link(&sym_bh, &alt_home);
    let sym_bh_line = format!("- b3_home: {}", sym_bh.to_string_lossy());
    write_meta_prog(&[&pr_line, &cm_line, &sym_bh_line, pid_line, br_line]);
    assert_blocked("unsafe_b3_home", &[("B3_HOME", alt_home_s.as_str())], &[]);
    let old_home_line = format!(
        "- b3_home: {}",
        h.tmp.path.join("old-b3-home").to_string_lossy()
    );
    write_meta_prog(&[&pr_line, &cm_line, &old_home_line, pid_line, br_line]);
    assert_blocked("b3_home_mismatch", &[("B3_HOME", alt_home_s.as_str())], &[]);

    // Exercise the user-home fallback, not Cargo's executable location.
    // The resolver inspects four executable ancestors; five fresh neutral
    // directories keep it outside any canonical checkout, even under TEMP.
    let exe_dir = h.tmp.path.join("neutral-exe/a/b/c/d");
    fs::create_dir_all(&exe_dir).unwrap();
    let exe_name = if cfg!(windows) { "b3.exe" } else { "b3" };
    let copied_bin = exe_dir.join(exe_name);
    fs::copy(common::b3_bin(), &copied_bin).unwrap();
    assert!(copied_bin.ancestors().skip(1).take(4).all(|p| {
        !p.join("AGENTS.md").exists() && !p.join("skills").exists() && !p.join("commands").exists()
    }));
    let fallback_user_home = h.tmp.path.join("fallback-user-home");
    write_lf(
        &fallback_user_home.join(".cursor/b3-home"),
        &format!("{bh}\n"),
    );
    let wrong_user_home = h.tmp.path.join("wrong-user-home");
    write_lf(
        &wrong_user_home.join(".cursor/b3-home"),
        &format!("{alt_home_s}\n"),
    );
    let pointer_check = |user_home: &Path| {
        let out = common::copied_executable_output(
            std::process::Command::new(&copied_bin)
                .current_dir(&h.repo)
                .env_remove("B3_HOME")
                .env("HOME", user_home)
                .env("USERPROFILE", user_home)
                .env("B3_STATE_DIR", &h.state_dir)
                .args([
                    "guard",
                    "run-check",
                    "--repo-root",
                    &wr,
                    "--namespace",
                    "ship",
                    "--format",
                    "json",
                ]),
        )
        .expect("run isolated copied b3 binary");
        (
            out.status.code().unwrap_or(-1),
            common::norm_lf(&out.stdout),
            common::norm_lf(&out.stderr),
        )
    };

    // Relative `..` in `.b3/home` is ignored cleanly (must not resolve outside repo).
    write_lf(&h.repo.join(".b3").join("home"), "../alt-b3-home\n");
    write_meta_prog(&[&pr_line, &cm_line, &bh_line, pid_line, br_line]);
    let (c_fallback, o_fallback, e_fallback) = pointer_check(&fallback_user_home);
    assert_eq!(
        c_fallback, 0,
        "relative pointer must fall back: {o_fallback}\n{e_fallback}"
    );
    let j_fallback = parse_json(&o_fallback).unwrap();
    assert_eq!(
        json_bool(&j_fallback, "can_adopt"),
        Some(true),
        "{o_fallback}"
    );

    // The same expected identity must reject a different valid user-home fallback.
    assert_blocked_result("b3_home_mismatch", pointer_check(&wrong_user_home));
    let alt_line = format!("- b3_home: {alt_home_s}");
    write_meta_prog(&[&pr_line, &cm_line, &alt_line, pid_line, br_line]);
    assert_blocked_result("b3_home_mismatch", pointer_check(&fallback_user_home));

    write_lf(&h.repo.join(".b3").join("home"), &format!("{alt_home_s}\n"));
    write_meta_prog(&[&pr_line, &cm_line, &old_home_line, pid_line, br_line]);
    assert_blocked_result("b3_home_mismatch", pointer_check(&fallback_user_home));
    write_meta_prog(&[&pr_line, &cm_line, &bh_line, pid_line, br_line]);
    assert_blocked_result("b3_home_mismatch", pointer_check(&fallback_user_home));
    write_meta_prog(&[&pr_line, &cm_line, &alt_line, pid_line, br_line]);
    let (c_ptr, o_ptr, e_ptr) = pointer_check(&fallback_user_home);
    assert_eq!(
        c_ptr, 0,
        "canonical .b3/home pointer should match cleanly: {o_ptr}\n{e_ptr}"
    );
    let j_ptr = parse_json(&o_ptr).unwrap();
    assert_eq!(json_bool(&j_ptr, "can_adopt"), Some(true), "{o_ptr}");
    let _ = fs::remove_file(h.repo.join(".b3").join("home"));

    // 4. Git mid-operation (.git/MERGE_HEAD)
    write_meta_prog(&[&pr_line, &cm_line, &bh_line, pid_line, br_line]);
    let merge_head = h.repo.join(".git").join("MERGE_HEAD");
    write_lf(&merge_head, &format!("{base_sha}\n"));
    assert_blocked("git_mid_operation(MERGE_HEAD)", &[], &[]);
    let _ = fs::remove_file(&merge_head);

    // 5. Namespace vs PlanKind mismatch (research-ship plan inside ship namespace)
    h.write_plan("# Research Plan\n- version: 1\n\n## Units\n### U001\n- depends_on: []\n- owned_files: docs/u1.md\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n");
    assert_blocked("namespace_plan_kind_mismatch", &[], &[]);

    // 6. SEC-02: initial_dirty_paths='.' fails closed (RUN_BLOCKED) and --ignore-dirty-paths '.' exits 1.
    h.write_plan(&ship_md);
    write_meta_prog(&[
        &pr_line,
        &cm_line,
        &bh_line,
        pid_line,
        br_line,
        "- initial_dirty_paths: .",
    ]);
    let (cd, jd, od) = h.run_check_json(&[]);
    assert_eq!(cd, 2, "{od}");
    assert_eq!(json_str(&jd, "status"), "RUN_BLOCKED", "{od}");
    assert!(
        json_str_array(&jd, "malformed_reasons")
            .iter()
            .any(|m| m.contains("unsafe_initial_dirty_path")),
        "{od}"
    );
    let (ci, oi, ei) = h.run_check_extra(&h.repo, &["--ignore-dirty-paths", "."]);
    assert_eq!(ci, 1, "expected exit 1 on '.': {oi}\n{ei}");
    write_lf(&h.repo.join("src/untracked_dirty.rs"), "pub fn d() {}\n");
    let (hc, ho, he) = h.b3(&[
        "guard",
        "check-worktree",
        "--health",
        "--repo-root",
        &wr,
        "--format",
        "json",
    ]);
    assert_eq!(hc, 0, "{ho}\n{he}");
    let jh = parse_json(&ho).unwrap();
    let entries = jh.get("entries").and_then(JsonValue::as_array).unwrap();
    assert_eq!(json_bool(&entries[0], "is_dirty"), Some(true), "{ho}");
    assert_eq!(json_i64(&entries[0], "dirty_count"), Some(1), "{ho}");
}

#[test]
fn s23_f06_packet_mode_inherits_all_blockers_and_source_invalidation() {
    // Part A: Ship packet mode inherits run-level & transitive invalidation blockers.
    let h = RunHarness::new("ri-s23-ship", "ship");
    let base_sha = h.head_sha();
    let wr = h.repo_str();
    h.write_plan(&ship_plan(
        "F06 Ship Packet",
        "1",
        &[
            ("T001", "", "src/t1.rs", "t1"),
            ("T002", "T001@integrated", "src/t2.rs", "t2"),
        ],
    ));
    let (fp1, fp2) = (h.task_fp("T001"), h.task_fp("T002"));
    let c1 = h.commit_file("src/t1.rs", "pub fn t1() {}\n", "T001");
    assert_eq!(h.verify_task(&h.repo, "T001", "echo ok", "src/t1.rs").0, 0);
    let r1 = h.receipt_path("T001");
    let valid_prog = format!(
        "{}{}{}",
        h.progress_header(&base_sha, "1"),
        done_row("T001", &wr, &base_sha, "src/t1.rs", &c1, &r1, &fp1, "a1"),
        pending_row("T002", &wr, &c1, "src/t2.rs", &fp2),
    );
    h.write_progress(&valid_prog);

    let (cok, jok, ook) = h.run_check_json(&["--packet", "T002"]);
    assert_eq!(cok, 0, "{ook}");
    assert_eq!(json_str(&jok, "status"), "PACKET_OK");
    assert!(
        json_str_array(&jok, "required_dependency_outputs")
            .iter()
            .any(|s| s.starts_with("T001:integrated:")),
        "{ook}"
    );

    // Transitive invalidation via --changed-tasks T001 revokes T001 output and blocks T002 packet.
    let (cinv, jinv, oinv) = h.run_check_json(&["--packet", "T002", "--changed-tasks", "T001"]);
    assert_eq!(cinv, 2, "{oinv}");
    assert_eq!(json_str(&jinv, "status"), "PACKET_BLOCKED");
    assert_eq!(
        json_str_array(&jinv, "required_dependency_outputs"),
        vec!["T001:pending:none"]
    );

    // Run-level malformed checkpoint propagates into PACKET_BLOCKED.
    h.write_progress("# Progress\n- mode: standard\n- plan_version: 1\n");
    let (cmal, jmal, omal) = h.run_check_json(&["--packet", "T002"]);
    assert_eq!(cmal, 2, "{omal}");
    assert_eq!(json_str(&jmal, "status"), "PACKET_BLOCKED");
    assert!(
        json_str(&jmal, "blocker").contains("missing_progress_run_id"),
        "{omal}"
    );

    // Part B: ResearchShip packet detects stale source manifest & revoked prereq output.
    let hr = RunHarness::new("ri-s23-rs", "research-ship");
    let r_base = hr.head_sha();
    let r_wr = hr.repo_str();
    hr.commit_file("sources/s1.md", "Source 1 v1\n", "s1");
    hr.write_manifest("s1", "sources/s1.md");
    hr.write_plan(
        r#"# F06 Research Packet
- version: 1

## Units
### U001
- depends_on: []
- required_sources: S001
- owned_files: docs/u1.md
- acceptance_criteria:
  - AC1: u1
- verification: echo ok

### U002
- depends_on: [C001@E]
- required_sources: S002
- owned_files: docs/u2.md
- acceptance_criteria:
  - AC1: u2
- verification: echo ok

### U003
- depends_on: []
- claims: C003
- required_sources: S002
- owned_files: docs/u3.md
- acceptance_criteria:
  - AC1: u3 depends via claim depends_on_claims
- verification: echo ok
"#,
    );
    hr.commit_file("sources/s2.md", "Source 2 v1\n", "s2");
    hr.write_manifest("s2", "sources/s2.md");
    hr.write_evidence_index(&format!(
        "{}\n## Claims\n| claim_id | unit | class | source_id_and_location | depends_on_claims | conditions | dispute_status | uncertainty |\n| --- | --- | --- | --- | --- | --- | --- | --- |\n| C001 | U001 | primary | S001 §1 | [] | fresh | AGREED | low |\n| C003 | U003 | secondary-scholarly | S002 §1 | [C001] | fresh | AGREED | low |\n",
        evidence_index(&[
            ("S001", "sources/s1.md", "evidence/s1.manifest"),
            ("S002", "sources/s2.md", "evidence/s2.manifest"),
        ])
    ));
    let ev_p = hr.run_dir.join("evidence-index.md");
    let fpu1 = hr.plan_fp_for(&hr.plan_path(), Some(&ev_p), "U001");
    let fpu2 = hr.plan_fp_for(&hr.plan_path(), Some(&ev_p), "U002");
    let fpu3 = hr.plan_fp_for(&hr.plan_path(), Some(&ev_p), "U003");
    let cu1 = hr.commit_file("docs/u1.md", "u1\n", "U001");
    hr.write_progress(&format!(
        "{}| U001 | completed | E | SHARED_DISJOINT_WRITES | {r_wr} | {r_base} | docs/u1.md | {cu1} | none | PASS | integrated | {fpu1} | evidence/s1.manifest | none | none | none |\n| U002 | pending | D | SHARED_DISJOINT_WRITES | {r_wr} | {cu1} | docs/u2.md | none | none | pending | pending | {fpu2} | none | none | none | none |\n| U003 | pending | D | SHARED_DISJOINT_WRITES | {r_wr} | {cu1} | docs/u3.md | none | none | pending | pending | {fpu3} | none | none | none | none |\n",
        hr.research_progress_header(&r_base, "1")
    ));

    // Fresh claim-edge closure resolves U001 via BOTH depends_on=[C001@C] AND claim.depends_on_claims=[C001].
    for pkt in ["U002", "U003"] {
        let (crs_ok, jrs_ok, ors_ok) = hr.run_check_json(&["--packet", pkt]);
        assert_eq!(crs_ok, 0, "expected PACKET_OK for {pkt}:\n{ors_ok}");
        assert_eq!(json_str(&jrs_ok, "status"), "PACKET_OK", "{ors_ok}");
        assert!(
            json_str_array(&jrs_ok, "required_dependency_outputs")
                .iter()
                .any(|s| s.starts_with("U001:integrated:")),
            "{pkt}: {ors_ok}"
        );
    }

    // Modify upstream source s1.md -> manifest turns STALE via claim closure C001; both U002 & U003 fail closed.
    hr.commit_file("sources/s1.md", "Source 1 v2\n", "mutate s1");
    for pkt in ["U002", "U003"] {
        let (crs, jrs, ors) = hr.run_check_json(&["--packet", pkt]);
        assert_eq!(crs, 2, "{pkt}: {ors}");
        assert_eq!(json_str(&jrs, "status"), "PACKET_BLOCKED", "{pkt}: {ors}");
        assert_eq!(
            json_str_array(&jrs, "required_dependency_outputs"),
            vec!["U001:pending:none"]
        );
    }
}

#[test]
fn s24_f07_canonical_worktree_overlap_across_symlink_alias() {
    let h = RunHarness::new("ri-s24", "ship");
    let base_sha = h.head_sha();
    let alias = h.tmp.path.join("repo-alias");
    create_dir_link(&alias, &h.repo);
    let alias_str = alias.to_string_lossy().into_owned();

    h.write_plan(&ship_plan(
        "F07 Symlink Worktree Alias",
        "1",
        &[
            ("T001", "", "src/shared.rs", "t1"),
            ("T002", "", "src/shared.rs", "t2 overlapping"),
        ],
    ));
    let fp1 = h.task_fp("T001");
    let fp2 = h.task_fp("T002");
    assert_eq!(
        h.dispatch_shared("T001", "a1", "1", &fp1, "src/shared.rs")
            .0,
        0
    );

    h.write_progress(&format!(
        "{}{}{}",
        h.progress_header(&base_sha, "1"),
        active_row(
            "T001",
            &h.repo_str(),
            &base_sha,
            "src/shared.rs",
            &fp1,
            "a1"
        ),
        pending_row("T002", &alias_str, &base_sha, "src/shared.rs", &fp2),
    ));

    let (c, o, e) = h.run_check_extra(&h.repo, &["--host-workers", "a1=running"]);
    assert_eq!(c, 0, "{o}\n{e}");
    assert!(o.contains("eligible=none"), "{o}");
    assert!(
        o.contains("blocked|T002|reason=ACTIVE_WRITER_PATH_OVERLAP(T001:a1)"),
        "symlink/non-canonical worker_root alias must still trigger overlap: {o}"
    );
}

#[test]
fn s25_f08_packet_allows_own_authorized_dispatch_preserves_blockers() {
    let h = RunHarness::new("ri-s25", "ship");
    let base_sha = h.head_sha();
    let wr = h.repo_str();
    let plan_v1 = ship_plan(
        "F08 Self Packet Dispatch",
        "1",
        &[
            ("T001", "", "src/t1.rs", "t1 v1"),
            ("T002", "", "src/t1.rs", "t2 overlapping peer"),
        ],
    );
    h.write_plan(&plan_v1);
    let fp1 = h.task_fp("T001");
    let fp2 = h.task_fp("T002");

    assert_eq!(h.dispatch_shared("T001", "a1", "1", &fp1, "src/t1.rs").0, 0);
    h.write_progress(&format!(
        "{}{}{}",
        h.progress_header(&base_sha, "1"),
        active_row("T001", &wr, &base_sha, "src/t1.rs", &fp1, "a1"),
        pending_row("T002", &wr, &base_sha, "src/t1.rs", &fp2),
    ));

    // Own authorized active dispatch returns PACKET_OK both before launch and while running.
    for extra in [&[][..], &["--host-workers", "a1=running"][..]] {
        let mut args = vec!["--packet", "T001"];
        args.extend_from_slice(extra);
        let (c, j, o) = h.run_check_json(&args);
        assert_eq!(c, 0, "expected PACKET_OK for own active dispatch: {o}");
        assert_eq!(json_str(&j, "status"), "PACKET_OK", "{o}");
        assert_eq!(json_str(&j, "blocker"), "none", "{o}");
    }

    // Peer overlap still blocks T002's packet.
    let (cp, jp, op) = h.run_check_json(&["--packet", "T002", "--host-workers", "a1=running"]);
    assert_eq!(cp, 2, "{op}");
    assert_eq!(json_str(&jp, "status"), "PACKET_BLOCKED", "{op}");
    assert!(
        json_str(&jp, "blocker").contains("ACTIVE_WRITER_PATH_OVERLAP(T001:a1)"),
        "{op}"
    );

    // Host-exited dispatch awaiting exit record keeps packet blocked (AWAITING_HOST_EXIT_RECORD).
    let (ce, je, oe) = h.run_check_json(&["--packet", "T001", "--host-workers", "a1=exited"]);
    assert_eq!(ce, 2, "{oe}");
    assert_eq!(json_str(&je, "status"), "PACKET_BLOCKED", "{oe}");
    assert!(
        json_str(&je, "blocker").contains("ACTIVE_WRITER_RESERVATION(a1:HOST_EXITED)"),
        "{oe}"
    );

    // Stale active dispatch after contract bump keeps packet blocked.
    h.write_plan(
        &plan_v1
            .replace(
                "- version: 1",
                "- version: 2\n\n## Plan changes\n- Changed T001",
            )
            .replace("- AC1: t1 v1", "- AC1: t1 v2"),
    );
    let (cs, js, os) = h.run_check_json(&["--packet", "T001", "--host-workers", "a1=running"]);
    assert_eq!(cs, 2, "{os}");
    assert_eq!(json_str(&js, "status"), "PACKET_BLOCKED", "{os}");
    assert!(
        json_str(&js, "blocker").contains("ACTIVE_WRITER_RESERVATION(a1:HOST_RUNNING)"),
        "{os}"
    );
}

#[test]
fn s26_audit_output_ready_not_redispatched_and_invalid_current_pointer_rejected() {
    let h = RunHarness::new("ri-s26", "ship");
    let base_sha = h.head_sha();

    h.write_plan(&ship_plan(
        "Audit G01/G02",
        "1",
        &[("T001", "", "src/a.rs", "task 1")],
    ));
    let fp1 = h.task_fp("T001");
    let wt_str = h.repo_str();

    assert_eq!(
        h.dispatch_record(
            "T001",
            "w1",
            "1",
            &fp1,
            "SHARED_DISJOINT_WRITES",
            &h.repo,
            "src/a.rs",
            "",
        )
        .0,
        0
    );
    h.write_progress(&format!(
        "{header}| T001 | in_progress | execution | SHARED_DISJOINT_WRITES | {wt_str} | {base_sha} | src/a.rs | none | pending | pending | pending | {fp1} | none | w1 | 1 | {fp1} |\n",
        header = h.progress_header(&base_sha, "1")
    ));
    let c1 = RunHarness::commit_file_in(&h.repo, "src/a.rs", "pub fn a() -> i32 { 1 }\n", "T001");
    assert_eq!(h.verify_task(&h.repo, "T001", "echo ok", "src/a.rs").0, 0);
    assert_eq!(h.dispatch_exit("T001", "w1", true, "completed").0, 0);

    let r1 = h.receipt_path("T001");
    h.write_progress(&format!(
        "{header}| T001 | completed | execution | SHARED_DISJOINT_WRITES | {wt_str} | {base_sha} | src/a.rs | {c1} | {r1} | PASS | output_ready | {fp1} | none | w1 | 1 | {fp1} |\n",
        header = h.progress_header(&base_sha, "1")
    ));

    // G01: Proven output_ready task on SHARED_DISJOINT_WRITES must not re-enter eligible_candidates.
    let (code, j, raw) = h.run_check_json(&[]);
    assert_eq!(code, 0, "{raw}");
    assert!(
        !json_str_array(&j, "eligible_candidates").contains(&"T001".to_string()),
        "proven output_ready T001 must not be emitted in eligible_candidates: {raw}"
    );
    assert_eq!(
        json_str_array(&j, "integration_prereqs"),
        vec!["commit_shared:T001".to_string()],
        "{raw}"
    );
    let blocked = j
        .get("blocked_tasks")
        .and_then(JsonValue::as_array)
        .unwrap();
    assert!(
        blocked
            .iter()
            .any(|b| json_str(b, "id") == "T001" && json_str(b, "reason") == "AWAITING_INTEGRATION"),
        "expected AWAITING_INTEGRATION blocker for T001: {raw}"
    );

    // G01-1: Transitive/direct invalidation must prune integration_prereqs for invalidated output_ready tasks.
    let (ci, ji, ri) = h.run_check_json(&["--changed-contracts", "T001"]);
    assert_eq!(ci, 2, "{ri}");
    assert!(
        json_str_array(&ji, "integration_prereqs").is_empty(),
        "invalidated output_ready task must prune integration_prereqs: {ri}"
    );
    let blk_inv = ji
        .get("blocked_tasks")
        .and_then(JsonValue::as_array)
        .unwrap();
    assert!(
        blk_inv.iter().any(|b| json_str(b, "id") == "T001"
            && json_str(b, "reason").contains("INVALIDATED_NEEDS_RESET")),
        "expected INVALIDATED_NEEDS_RESET blocker for T001: {ri}"
    );

    // G02: Tampered current/<wt-key> pointer must fail closed before joining runs_dir.
    let current_dir = h
        .run_dir
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("current");
    let escaped_dir = h
        .run_dir
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("escaped");
    fs::create_dir_all(&escaped_dir).unwrap();
    let ptr_file = fs::read_dir(&current_dir)
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .find(|p| p.is_file())
        .expect("current pointer file");
    write_lf(&ptr_file, "../escaped\n");

    let r_str = h.repo_str();
    let sd_str = h.state_dir.to_string_lossy().into_owned();
    let bh = RunHarness::b3_home_str();
    let envs = [("B3_STATE_DIR", sd_str.as_str()), ("B3_HOME", bh.as_str())];
    let (rc_code, rc_out, rc_err) = run_b3_env(
        &["guard", "run-check", "--repo-root", &r_str, "--json"],
        None,
        &envs,
        &[],
    );
    assert_eq!(rc_code, 1, "{rc_out}\n{rc_err}");
    assert!(
        rc_err.contains("current pointer contains invalid run id")
            || rc_out.contains("current pointer contains invalid run id"),
        "expected invalid run id failure for run-check: {rc_out}\n{rc_err}"
    );

    let (rd_code, rd_out, rd_err) = run_b3_env(
        &[
            "guard",
            "run-dispatch",
            "--repo-root",
            &r_str,
            "--action",
            "record",
            "--task-id",
            "T001",
            "--agent-id",
            "w2",
            "--plan-version",
            "1",
            "--fingerprint",
            &fp1,
            "--mode",
            "SHARED_DISJOINT_WRITES",
            "--worker-root",
            &r_str,
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(rd_code, 1, "{rd_out}\n{rd_err}");
    assert!(
        rd_err.contains("current pointer contains invalid run id")
            || rd_out.contains("current pointer contains invalid run id"),
        "expected invalid run id failure for run-dispatch: {rd_out}\n{rd_err}"
    );

    // G02-1: allow_missing_current=true callers (check-worktree --health) must still reject tampered pointer.
    let (wh_code, wh_out, wh_err) = run_b3_env(
        &["guard", "check-worktree", "--repo-root", &r_str, "--health"],
        None,
        &envs,
        &[],
    );
    assert_eq!(wh_code, 1, "{wh_out}\n{wh_err}");
    assert!(
        wh_err.contains("current pointer contains invalid run id")
            || wh_out.contains("current pointer contains invalid run id"),
        "expected invalid run id failure for check-worktree --health: {wh_out}\n{wh_err}"
    );
}

#[test]
fn s27_adaptive_context_packet_budget_dedup_and_native_mode() {
    let h = RunHarness::new("ri-s27", "research-ship");
    let base_sha = h.head_sha();
    let rr = h.repo_str();
    let no_personal = h.tmp.path.join("no-personal-config.toml");
    let no_personal_str = no_personal.to_string_lossy().into_owned();
    let bh_str = RunHarness::b3_home_str();
    let run_pkt = |extra_args: &[&str], extra_env: &[(&str, &str)]| -> (i32, String, String) {
        let mut args = vec![
            "guard",
            "run-check",
            "--repo-root",
            &rr,
            "--namespace",
            "research-ship",
            "--packet",
            "U002",
        ];
        args.extend_from_slice(extra_args);
        let mut envs = vec![
            ("B3_HOME", bh_str.as_str()),
            ("B3_CONFIG_PERSONAL", no_personal_str.as_str()),
        ];
        envs.extend_from_slice(extra_env);
        h.b3_with_env(&args, &envs, &["B3_CONTEXT_MODE"])
    };

    write_lf(&h.repo.join(".gitignore"), ".b3/\n");
    git_in(&h.repo, &["add", ".gitignore"]);
    git_in(&h.repo, &["commit", "-qm", "ignore .b3"]);

    h.commit_file("sources/s1.md", "Source 1\n", "s1");
    h.commit_file("sources/s2.md", "Source 2\n", "s2");
    h.commit_file("sources/s3.md", "Source 3\n", "s3");
    h.commit_file("sources/s4.md", "Source 4\n", "s4");
    h.commit_file("sources/s5.md", "Source 5\n", "s5");
    h.commit_file("sources/s6.md", "Source 6\n", "s6");
    for n in 1..=6 {
        h.write_manifest(&format!("s{n}"), &format!("sources/s{n}.md"));
    }

    h.write_plan(
        r#"# Context Budget Plan
- version: 1

## Units
### U001
- question: Prereq U001
- depends_on: []
- claims: C000
- required_sources: S001
- owned_files: docs/u1.md
- acceptance_criteria:
  - AC_U001
- verification: echo ok

### U002
- question: RQ_S27_BOUNDED_OBJECTIVE
- depends_on: [U001@E]
- claims: C001, C002, C003, C004, C005, C006
- required_sources: S001, S002, S003, S004, S005, S006
- owned_files: docs/u2.md
- watched_paths: ./docs/guide.md, docs\guide.md, docs/guide.md, docs/u2.md, docs/ro_extra.md
- consumed_outputs: U001:api_v1, U003:api_v1, U001:api_v1
- acceptance_criteria:
  - AC_U002_REQUIRED_1
  - AC_U002_REQUIRED_2
- verification: echo ok_s27
"#,
    );
    h.write_evidence_index(&format!(
        "{}\n## Claims\n| claim_id | unit | class | source_id_and_location | depends_on_claims | conditions | dispute_status | uncertainty |\n| --- | --- | --- | --- | --- | --- | --- | --- |\n| C000 | U001 | primary | S001 §0 | [] | fresh | AGREED | low |\n| C001 | U002 | primary | S001 §1 | [] | fresh | AGREED | low |\n| C002 | U002 | primary | S002 §2 | [] | fresh | AGREED | low |\n| C003 | U002 | primary | S003 §3 | [] | fresh | AGREED | low |\n| C004 | U002 | primary | S004 §4 | [] | fresh | AGREED | low |\n| C005 | U002 | primary | S005 §5 | [] | fresh | AGREED | low |\n| C006 | U002 | primary | S006 §6 | [] | fresh | AGREED | low |\n",
        evidence_index(&[
            ("S001", "sources/s1.md", "evidence/s1.manifest"),
            ("S002", "sources/s2.md", "evidence/s2.manifest"),
            ("S003", "sources/s3.md", "evidence/s3.manifest"),
            ("S004", "sources/s4.md", "evidence/s4.manifest"),
            ("S005", "sources/s5.md", "evidence/s5.manifest"),
            ("S006", "sources/s6.md", "evidence/s6.manifest"),
        ])
    ));

    let ev_p = h.run_dir.join("evidence-index.md");
    let fpu1 = h.plan_fp_for(&h.plan_path(), Some(&ev_p), "U001");
    let fpu2 = h.plan_fp_for(&h.plan_path(), Some(&ev_p), "U002");
    let cu1 = h.commit_file("docs/u1.md", "u1\n", "U001");
    h.write_progress(&format!(
        "{}| U001 | completed | E | SHARED_DISJOINT_WRITES | {rr} | {base_sha} | docs/u1.md | {cu1} | none | PASS | integrated | {fpu1} | evidence/s1.manifest | none | none | none |\n| U002 | pending | D | SHARED_DISJOINT_WRITES | {rr} | {cu1} | docs/u2.md | none | none | pending | pending | {fpu2} | none | none | none | none |\n",
        h.research_progress_header(&base_sha, "1")
    ));

    // 1. Default config (adaptive, 4096): scope-aware dedup + within_budget
    let (c_def, out_def, err_def) = run_pkt(&["--format", "json"], &[]);
    assert_eq!(c_def, 0, "{out_def}\n{err_def}");
    let j_def = parse_json(&out_def).unwrap();
    assert_eq!(json_str(&j_def, "status"), "PACKET_OK");
    let ro_def = json_str_array(&j_def, "read_only_paths");
    assert_eq!(
        ro_def,
        vec![
            "docs/guide.md".to_string(),
            "docs/ro_extra.md".to_string(),
            "U001:api_v1".to_string(),
            "U003:api_v1".to_string(),
        ],
        "expected scope-aware dedup without collapsing distinct scopes: {ro_def:?}"
    );
    let b_def = j_def.get("packet_budget").unwrap();
    assert_eq!(json_str(b_def, "mode"), "adaptive");
    assert_eq!(json_str(b_def, "status"), "within_budget");
    assert_eq!(b_def.get("max_bytes").and_then(|v| v.as_i64()), Some(4096));
    assert_eq!(
        b_def.get("omitted_optional").and_then(|v| v.as_i64()),
        Some(0)
    );
    assert_eq!(
        b_def.get("bytes").and_then(|v| v.as_i64()),
        Some(out_def.len() as i64)
    );
    assert_eq!(json_str(b_def, "runtime_tokens"), "UNKNOWN");

    // 2. Tight packet_max_bytes = 1400 preserves all mandatory contract refs intact and signals expanded_required + expand_or_decompose
    write_lf(
        &h.repo.join(".b3/config.toml"),
        "[context]\nmode = \"adaptive\"\npacket_max_bytes = 1400\n",
    );
    let (c_trim_c, out_trim_c, err_trim_c) = run_pkt(&[], &[]);
    assert_eq!(c_trim_c, 0, "{out_trim_c}\n{err_trim_c}");
    assert!(
        out_trim_c.contains("objective=RQ_S27_BOUNDED_OBJECTIVE"),
        "{out_trim_c}"
    );
    assert!(
        out_trim_c.contains("acs=AC_U002_REQUIRED_1 ; AC_U002_REQUIRED_2"),
        "{out_trim_c}"
    );
    assert!(
        out_trim_c.contains("owned_paths=docs/u2.md"),
        "{out_trim_c}"
    );
    assert!(
        out_trim_c.contains("verify_cmd=echo ok_s27"),
        "{out_trim_c}"
    );
    assert!(out_trim_c.contains("refs=plan:"), "{out_trim_c}");
    assert!(
        !out_trim_c.contains("omitted; see refs)"),
        "mandatory contract refs must never be omitted: {out_trim_c}"
    );
    assert!(
        out_trim_c.contains("packet_budget=mode:adaptive|bytes:")
            && out_trim_c.contains("|max:1400|status:expanded_required|omitted_optional:0|")
            && out_trim_c.contains("|telemetry:UNKNOWN"),
        "{out_trim_c}"
    );
    let reported_bytes = out_trim_c
        .lines()
        .find_map(|l| l.strip_prefix("packet_budget="))
        .and_then(|pb| {
            pb.split('|')
                .find_map(|part| part.strip_prefix("bytes:"))
                .and_then(|n| n.parse::<usize>().ok())
        })
        .expect("compact packet_budget bytes");
    assert_eq!(reported_bytes, out_trim_c.len(), "{out_trim_c}");

    // Tight JSON budget (1536 bytes): preserves source_refs, claim_refs, prereq_outputs, read_only_paths intact
    write_lf(
        &h.repo.join(".b3/config.toml"),
        "[context]\nmode = \"adaptive\"\npacket_max_bytes = 1536\n",
    );
    let (c_trim_j, out_trim_j, err_trim_j) = run_pkt(&["--format", "json"], &[]);
    assert_eq!(c_trim_j, 0, "{out_trim_j}\n{err_trim_j}");
    let j_trim = parse_json(&out_trim_j).unwrap();
    let b_trim = j_trim.get("packet_budget").unwrap();
    assert_eq!(json_str(b_trim, "status"), "expanded_required");
    assert_eq!(json_str(b_trim, "action_hint"), "expand_or_decompose");
    assert_eq!(
        b_trim.get("omitted_optional").and_then(|v| v.as_i64()),
        Some(0)
    );
    assert_eq!(
        b_trim.get("bytes").and_then(|v| v.as_i64()),
        Some(out_trim_j.len() as i64)
    );
    assert_eq!(json_str_array(&j_trim, "source_refs").len(), 6);
    assert_eq!(json_str_array(&j_trim, "claim_refs").len(), 6);
    assert_eq!(
        json_str_array(&j_trim, "required_dependency_outputs").len(),
        1
    );
    assert_eq!(json_str_array(&j_trim, "read_only_paths").len(), 4);
    assert_eq!(json_str(&j_trim, "objective"), "RQ_S27_BOUNDED_OBJECTIVE");
    assert!(j_trim.get("artifact_refs").is_some());

    // 3. context.mode = "native" (via B3_CONTEXT_MODE env override) emits native_unbounded
    let (c_nat, out_nat, err_nat) =
        run_pkt(&["--format", "json"], &[("B3_CONTEXT_MODE", "native")]);
    assert_eq!(c_nat, 0, "{out_nat}\n{err_nat}");
    let j_nat = parse_json(&out_nat).unwrap();
    let b_nat = j_nat.get("packet_budget").unwrap();
    assert_eq!(json_str(b_nat, "mode"), "native");
    assert_eq!(json_str(b_nat, "status"), "native_unbounded");
    assert_eq!(
        b_nat.get("omitted_optional").and_then(|v| v.as_i64()),
        Some(0)
    );
    assert_eq!(json_str(b_nat, "runtime_tokens"), "UNKNOWN");
    assert_eq!(json_str_array(&j_nat, "source_refs").len(), 6);
    assert_eq!(json_str_array(&j_nat, "claim_refs").len(), 6);

    // 4. Huge objective/AC exceeds packet_max_bytes=1024 -> expanded_required without dropping required text
    let huge_obj = format!("HUGE_OBJECTIVE_{}", "X".repeat(1400));
    let huge_ac = format!("HUGE_AC_{}", "Y".repeat(600));
    let huge_plan = format!(
        "# Huge Context Plan\n- version: 1\n\n## Units\n### U001\n- question: Prereq U001\n- depends_on: []\n- claims: C000\n- required_sources: S001\n- owned_files: docs/u1.md\n- acceptance_criteria:\n  - AC_U001\n- verification: echo ok\n\n### U002\n- question: {huge_obj}\n- depends_on: []\n- claims: C001\n- required_sources: S001\n- owned_files: docs/u2.md\n- acceptance_criteria:\n  - {huge_ac}\n- verification: echo ok_huge\n"
    );
    h.write_plan(&huge_plan);
    let fpu1_huge = h.plan_fp_for(&h.plan_path(), Some(&ev_p), "U001");
    let fpu2_huge = h.plan_fp_for(&h.plan_path(), Some(&ev_p), "U002");
    h.write_progress(&format!(
        "{}| U001 | completed | E | SHARED_DISJOINT_WRITES | {rr} | {base_sha} | docs/u1.md | {cu1} | none | PASS | integrated | {fpu1_huge} | evidence/s1.manifest | none | none | none |\n| U002 | pending | D | SHARED_DISJOINT_WRITES | {rr} | {cu1} | docs/u2.md | none | none | pending | pending | {fpu2_huge} | none | none | none | none |\n",
        h.research_progress_header(&base_sha, "1")
    ));
    write_lf(
        &h.repo.join(".b3/config.toml"),
        "[context]\nmode = \"adaptive\"\npacket_max_bytes = 1024\n",
    );

    let (c_exp_j, out_exp_j, err_exp_j) = run_pkt(&["--format", "json"], &[]);
    assert_eq!(c_exp_j, 0, "{out_exp_j}\n{err_exp_j}");
    let j_exp = parse_json(&out_exp_j).unwrap();
    assert_eq!(json_str(&j_exp, "objective"), huge_obj);
    assert_eq!(
        json_str_array(&j_exp, "acceptance_criteria"),
        vec![huge_ac.clone()]
    );
    let b_exp = j_exp.get("packet_budget").unwrap();
    assert_eq!(json_str(b_exp, "status"), "expanded_required");
    assert_eq!(json_str(b_exp, "action_hint"), "expand_or_decompose");
    assert_eq!(
        b_exp.get("bytes").and_then(|v| v.as_i64()),
        Some(out_exp_j.len() as i64)
    );
    assert!(out_exp_j.len() > 1024);

    let (c_exp_c, out_exp_c, err_exp_c) = run_pkt(&[], &[]);
    assert_eq!(c_exp_c, 0, "{out_exp_c}\n{err_exp_c}");
    assert!(
        out_exp_c.contains(&huge_obj),
        "required objective truncated"
    );
    assert!(out_exp_c.contains(&huge_ac), "required AC truncated");
    assert!(
        out_exp_c.contains("|max:1024|status:expanded_required|"),
        "{out_exp_c}"
    );
}

const S28_PLAN_OK: &str = r#"# Resume Packet Plan
- plan_id: test-plan
- version: 1

## Original requirements
- REQ2: Second requirement sorted
- REQ1: First requirement sorted

## Invariants
- INV2: Keep verification proofs
- INV1: Preserve run identity

## Tasks
### T001
- depends_on: []
- scope: src/t1.rs
- reqs: REQ1
- acceptance_criteria:
  - AC1: build t1
- verification: echo ok_t1

### T002
- depends_on: [T001@integrated]
- scope: src/t2.rs
- reqs: REQ2
- acceptance_criteria:
  - AC1: build t2
- verification: echo ok_t2
"#;

const S28_ONE_TASK_PLAN: &str = "# Done Plan\n- plan_id: test-plan\n- version: 1\n\n## Original requirements\n- REQ1: Finish work\n\n## Invariants\n- INV1: Stay verified\n\n## Tasks\n### T001\n- depends_on: []\n- scope: src/t1.rs\n- reqs: REQ1\n- acceptance_criteria:\n  - AC1: done\n- verification: echo ok_done\n";

const S28_CONT_PLAN: &str = "# Continuous Plan\n- plan_id: test-plan\n- version: 1\n\n## Original requirements\n- REQ1: Run concurrently\n\n## Invariants\n- INV1: Stay disjoint\n\n## Tasks\n### T001\n- depends_on: []\n- scope: src/t1.rs\n- reqs: REQ1\n- acceptance_criteria:\n  - AC1: t1\n- verification: echo ok\n\n### T002\n- depends_on: [T001@integrated]\n- scope: src/t2.rs\n- reqs: REQ1\n- acceptance_criteria:\n  - AC1: t2\n- verification: echo ok\n\n### T003\n- depends_on: [T001@integrated]\n- scope: src/t3.rs\n- reqs: REQ1\n- acceptance_criteria:\n  - AC1: t3\n- verification: echo ok\n";

#[test]
fn s28a_resume_packet_clean_peer_and_oversized_approach() {
    // 1. Clean interrupted run -> RESUME_OK (compact & json), skips completed logs/approach bodies,
    //    recomputes eligible/next_action (ignoring cached progress.md Next action), preserves reqs/invs,
    //    and enforces packet_budget (including expanded_required when required intent > packet_max_bytes).
    let h = RunHarness::new("ri-s28-ok", "ship");
    let base_sha = h.head_sha();
    write_lf(&h.repo.join(".gitignore"), ".b3/\n");
    git_in(&h.repo, &["add", ".gitignore"]);
    git_in(&h.repo, &["commit", "-qm", "ignore .b3"]);

    // Flag combination fail-closed (exit 1)
    let (c_bad1, o_bad1, e_bad1) = h.run_resume(&["--packet", "T001"]);
    assert_eq!(c_bad1, 1, "{o_bad1}\n{e_bad1}");
    assert!(
        format!("{o_bad1}\n{e_bad1}").contains("--resume-packet cannot be combined"),
        "{o_bad1}\n{e_bad1}"
    );
    let (c_bad2, o_bad2, e_bad2) = h.run_resume(&["--accept-result", "T001=done"]);
    assert_eq!(c_bad2, 1, "{o_bad2}\n{e_bad2}");
    assert!(
        format!("{o_bad2}\n{e_bad2}").contains("--resume-packet cannot be combined"),
        "{o_bad2}\n{e_bad2}"
    );

    let plan_ok = S28_PLAN_OK;
    h.write_plan(plan_ok);
    let fp1 = h.task_fp("T001");
    let fp2 = h.task_fp("T002");
    let c1 = h.commit_file("src/t1.rs", "pub fn t1() {}\n", "T001");
    assert_eq!(
        h.verify_task(&h.repo, "T001", "echo ok_t1", "src/t1.rs").0,
        0
    );

    // Write completed task approach body with sentinel that must NEVER be loaded into resume packet.
    write_lf(
        &h.run_dir.join("approach/T001.md"),
        &format!(
            "# T001\n- depth: detailed\n- readiness: ready\n- plan_version: 1\n- approach_at_sha: {c1}\n- task_spec_fingerprint: {fp1}\n- watched_paths: src/t1.rs\n## Inspected\n{}\n",
            "COMPLETED_APPROACH_BODY_SENTINEL ".repeat(80)
        ),
    );
    write_lf(
        &h.run_dir.join("findings.md"),
        "# Findings\n- [minor] check edge case in T002\n- [resolved] fixed earlier nit\n",
    );

    let wr = h.repo_str();
    let prog_ok = format!(
        "{header}| T001 | completed | execution | SHARED_DISJOINT_WRITES | {wr} | {base_sha} | src/t1.rs | {c1} | {r1} | PASS | integrated | {fp1} | none | a1 | 1 | {fp1} |\n| T002 | pending | execution | SHARED_DISJOINT_WRITES | {wr} | {c1} | src/t2.rs | none | none | pending | pending | {fp2} | none | none | none | none |\n\n## Next action\n- stale cached action: dispatch T999\n",
        header = h.progress_header(&base_sha, "1"),
        r1 = h.receipt_path("T001"),
    );
    h.write_progress(&prog_ok);

    let (c_res_j, out_res_j, err_res_j) = h.run_resume(&["--format", "json"]);
    assert_eq!(c_res_j, 0, "{out_res_j}\n{err_res_j}");
    assert!(
        !out_res_j.contains("COMPLETED_APPROACH_BODY_SENTINEL"),
        "completed approach body leaked into resume packet"
    );
    assert!(
        !out_res_j.contains("T999"),
        "stale cached progress.md next action leaked into resume packet"
    );
    let j_res = parse_json(&out_res_j).unwrap();
    assert_eq!(json_str(&j_res, "status"), "RESUME_OK");
    assert_eq!(json_str(&j_res, "plan_id"), "test-plan");
    assert_eq!(json_bool(&j_res, "can_adopt"), Some(true));
    assert_eq!(json_bool(&j_res, "snapshot_stable"), Some(true));
    assert_eq!(json_str(&j_res, "next_action"), "check_wave_dispatch");
    assert_eq!(json_str_array(&j_res, "eligible"), vec!["T002"]);
    assert!(
        json_i64(&j_res, "available_slots").is_some_and(|s| s >= 1),
        "{out_res_j}"
    );
    assert_eq!(json_str(&j_res, "verified_dirty_paths"), "none");

    let reqs_obj = j_res.get("requirements").unwrap();
    assert_eq!(json_str(reqs_obj, "REQ1"), "First requirement sorted");
    assert_eq!(json_str(reqs_obj, "REQ2"), "Second requirement sorted");
    let invs_obj = j_res.get("invariants").unwrap();
    assert_eq!(json_str(invs_obj, "INV1"), "Preserve run identity");
    assert_eq!(json_str(invs_obj, "INV2"), "Keep verification proofs");

    let comp_obj = j_res.get("completed").unwrap();
    assert_eq!(json_i64(comp_obj, "completed_count"), Some(1));
    assert_eq!(json_str_array(comp_obj, "completed_ids"), vec!["T001"]);

    let find_obj = j_res.get("open_findings").unwrap();
    assert_eq!(json_i64(find_obj, "count"), Some(1));
    assert_eq!(
        json_str_array(find_obj, "summaries"),
        vec!["[minor] check edge case in T002"]
    );
    assert!(j_res.get("artifact_refs").is_some());

    let bud_j = j_res.get("packet_budget").unwrap();
    assert_eq!(json_str(bud_j, "mode"), "adaptive");
    assert_eq!(json_i64(bud_j, "bytes"), Some(out_res_j.len() as i64));
    assert_eq!(json_str(bud_j, "runtime_tokens"), "UNKNOWN");

    let (c_res_c, out_res_c, err_res_c) = h.run_resume(&[]);
    assert_eq!(c_res_c, 0, "{out_res_c}\n{err_res_c}");
    assert!(out_res_c.starts_with("RESUME_OK:"), "{out_res_c}");
    assert!(
        out_res_c.contains("next_action=check_wave_dispatch"),
        "{out_res_c}"
    );
    assert!(out_res_c.contains("available_slots="), "{out_res_c}");
    assert!(
        out_res_c.contains("completed=count:1|ids:T001"),
        "{out_res_c}"
    );
    assert!(out_res_c.contains("|telemetry:UNKNOWN"), "{out_res_c}");

    // Required intent exceeding packet_max_bytes=1024 -> expanded_required without dropping reqs/invs
    write_lf(
        &h.repo.join(".b3/config.toml"),
        "[context]\nmode = \"adaptive\"\npacket_max_bytes = 1024\n",
    );
    let huge_req = format!("HUGE_REQ_{}", "R".repeat(900));
    h.write_plan(&plan_ok.replace("First requirement sorted", &huge_req));
    let fp1_huge = h.task_fp("T001");
    let fp2_huge = h.task_fp("T002");
    // Re-verify T001 against the updated REQ1 contract so contract_fingerprint matches fp1_huge (F05).
    assert_eq!(
        h.verify_task(&h.repo, "T001", "echo ok_t1", "src/t1.rs").0,
        0
    );
    h.write_progress(&prog_ok.replace(&fp1, &fp1_huge).replace(&fp2, &fp2_huge));
    write_lf(
        &h.run_dir.join("approach/T001.md"),
        &format!(
            "# T001\n- depth: detailed\n- readiness: ready\n- plan_version: 1\n- approach_at_sha: {c1}\n- task_spec_fingerprint: {fp1_huge}\n- watched_paths: src/t1.rs\n## Inspected\n{}\n",
            "COMPLETED_APPROACH_BODY_SENTINEL ".repeat(40)
        ),
    );
    let (c_exp, out_exp, err_exp) = h.run_resume(&["--format", "json"]);
    assert_eq!(c_exp, 0, "{out_exp}\n{err_exp}");
    let j_exp = parse_json(&out_exp).unwrap();
    assert_eq!(
        json_str(j_exp.get("requirements").unwrap(), "REQ1"),
        huge_req
    );
    assert_eq!(
        json_str(j_exp.get("packet_budget").unwrap(), "status"),
        "expanded_required"
    );

    // 2. Live-peer-owned, malformed, and stale states fail closed (exit 2), never RESUME_OK.
    let peer_wt = h.add_worktree("wt-peer", "peer-branch");
    let peer_str = peer_wt.to_string_lossy().into_owned();
    let (c_peer, out_peer, err_peer) = h.b3(&[
        "guard",
        "run-check",
        "--repo-root",
        &peer_str,
        "--namespace",
        "ship",
        "--run-id",
        &h.run_id,
        "--resume-packet",
        "--format",
        "json",
    ]);
    assert_eq!(c_peer, 2, "{out_peer}\n{err_peer}");
    let j_peer = parse_json(&out_peer).unwrap();
    assert_eq!(json_str(&j_peer, "status"), "RESUME_BLOCKED");
    assert_eq!(json_bool(&j_peer, "can_adopt"), Some(false));
    assert_eq!(json_str(&j_peer, "next_action"), "resolve_blockers");
    assert!(
        json_str_array(j_peer.get("blockers").unwrap(), "identity_blockers")
            .iter()
            .any(|s| s == "owned_by_live_peer_worktree"),
        "{out_peer}"
    );

    // 6f. Completed approach/T001.md exceeding MAX_CHECKPOINT_BYTES (2 MiB) fails identically as RESUME_BLOCKED (exit 2)
    write_lf(
        &h.run_dir.join("approach/T001.md"),
        &format!(
            "# T001\n- depth: detailed\n- readiness: ready\n- plan_version: 1\n- approach_at_sha: {c1}\n- task_spec_fingerprint: {fp1_huge}\n- watched_paths: src/t1.rs\n## Inspected\n{}\n",
            "Z".repeat(2 * 1024 * 1024 + 256)
        ),
    );
    let (c_oversize, out_oversize, err_oversize) = h.run_resume(&["--format", "json"]);
    assert_eq!(c_oversize, 2, "{out_oversize}\n{err_oversize}");
    let j_oversize = parse_json(&out_oversize).unwrap();
    assert_eq!(json_str(&j_oversize, "status"), "RESUME_BLOCKED");
    assert!(
        json_str_array(j_oversize.get("blockers").unwrap(), "malformed_reasons")
            .iter()
            .any(|r| r.contains("exceeds max size limit")),
        "{out_oversize}"
    );
}

#[test]
fn s28b_resume_packet_malformed_stale_and_baseline_invalidation() {
    let plan_ok = S28_PLAN_OK;

    // Malformed state -> RESUME_BLOCKED (exit 2)
    let h_mal = RunHarness::new("ri-s28-mal", "ship");
    h_mal.write_plan(plan_ok);
    h_mal.write_progress("# Progress\n- run_id: wrong-run-id\n");
    let (c_mal, out_mal, err_mal) = h_mal.run_resume(&["--format", "json"]);
    assert_eq!(c_mal, 2, "{out_mal}\n{err_mal}");
    let j_mal = parse_json(&out_mal).unwrap();
    assert_eq!(json_str(&j_mal, "status"), "RESUME_BLOCKED");
    assert_eq!(json_str(&j_mal, "next_action"), "resolve_blockers");
    assert!(
        !json_str_array(j_mal.get("blockers").unwrap(), "malformed_reasons").is_empty(),
        "{out_mal}"
    );

    // Stale evidence (dirty change to verified file without re-verify) -> RESUME_ATTENTION (exit 2)
    let h_stale = RunHarness::new("ri-s28-stale", "ship");
    let base_st = h_stale.head_sha();
    h_stale.write_plan(plan_ok);
    let fp1_st = h_stale.task_fp("T001");
    let fp2_st = h_stale.task_fp("T002");
    let c1_st = h_stale.commit_file("src/t1.rs", "pub fn t1() {}\n", "T001");
    assert_eq!(
        h_stale
            .verify_task(&h_stale.repo, "T001", "echo ok_t1", "src/t1.rs")
            .0,
        0
    );
    let c1_st_new = h_stale.commit_file(
        "src/t1.rs",
        "pub fn t1() { /* updated */ }\n",
        "T001-update",
    );
    let wr_st = h_stale.repo_str();
    h_stale.write_progress(&format!(
        "{header}| T001 | completed | execution | SHARED_DISJOINT_WRITES | {wr_st} | {base_st} | src/t1.rs | {c1_st_new} | {r1} | PASS | integrated | {fp1_st} | none | a1 | 1 | {fp1_st} |\n| T002 | pending | execution | SHARED_DISJOINT_WRITES | {wr_st} | {c1_st_new} | src/t2.rs | none | none | pending | pending | {fp2_st} | none | none | none | none |\n",
        header = h_stale.progress_header(&base_st, "1"),
        r1 = h_stale.receipt_path("T001"),
    ));
    let _ = c1_st;
    let (c_st, out_st, err_st) = h_stale.run_resume(&["--format", "json"]);
    assert_eq!(c_st, 2, "{out_st}\n{err_st}");
    let j_st = parse_json(&out_st).unwrap();
    assert_eq!(json_str(&j_st, "status"), "RESUME_ATTENTION");
    assert_eq!(
        json_str(&j_st, "next_action"),
        "reconcile_evidence",
        "{out_st}"
    );
    assert!(
        !json_str_array(&j_st, "evidence_attention").is_empty(),
        "{out_st}"
    );

    // 3. Mid-run plan/req change (--baseline-plan) invalidates affected tasks & transitive deps
    //    while keeping unaffected completed work.
    let h_inv = RunHarness::new("ri-s28-inv", "ship");
    let base_inv = h_inv.head_sha();
    let v1_plan = r#"# Invalidation Resume Plan
- plan_id: test-plan
- version: 1

## Original requirements
- REQ1: Core stays
- REQ2: Left branch v1

## Invariants
- INV1: Keep unaffected work

## Tasks
### T001
- depends_on: []
- scope: src/t1.rs
- reqs: REQ1
- acceptance_criteria:
  - AC1: root
- verification: echo ok

### T002
- depends_on: [T001@integrated]
- scope: src/t2.rs
- reqs: REQ2
- acceptance_criteria:
  - AC1: left v1
- verification: echo ok

### T003
- depends_on: [T001@integrated]
- scope: src/t3.rs
- reqs: REQ1
- acceptance_criteria:
  - AC1: right
- verification: echo ok

### T004
- depends_on: [T002@integrated, T003@integrated]
- scope: src/t4.rs
- reqs: REQ2
- acceptance_criteria:
  - AC1: join
- verification: echo ok
"#;
    let bp_inv = h_inv.run_dir.join("baseline-v1.md");
    write_lf(&bp_inv, v1_plan);
    h_inv.write_plan(v1_plan);

    let ifp1 = h_inv.task_fp("T001");
    let ifp2 = h_inv.task_fp("T002");
    let ifp3 = h_inv.task_fp("T003");
    let ifp4 = h_inv.task_fp("T004");
    let ic1 = h_inv.commit_file("src/t1.rs", "pub fn t1() {}\n", "T001");
    assert_eq!(
        h_inv
            .verify_task(&h_inv.repo, "T001", "echo ok", "src/t1.rs")
            .0,
        0
    );
    let ic2 = h_inv.commit_file("src/t2.rs", "pub fn t2() {}\n", "T002");
    assert_eq!(
        h_inv
            .verify_task(&h_inv.repo, "T002", "echo ok", "src/t2.rs")
            .0,
        0
    );
    let ic3 = h_inv.commit_file("src/t3.rs", "pub fn t3() {}\n", "T003");
    assert_eq!(
        h_inv
            .verify_task(&h_inv.repo, "T003", "echo ok", "src/t3.rs")
            .0,
        0
    );

    let wr_inv = h_inv.repo_str();
    h_inv.write_progress(&format!(
        "{header}| T001 | completed | execution | SHARED_DISJOINT_WRITES | {wr_inv} | {base_inv} | src/t1.rs | {ic1} | {r1} | PASS | integrated | {ifp1} | none | a1 | 1 | {ifp1} |\n| T002 | completed | execution | SHARED_DISJOINT_WRITES | {wr_inv} | {ic1} | src/t2.rs | {ic2} | {r2} | PASS | integrated | {ifp2} | none | a2 | 1 | {ifp2} |\n| T003 | completed | execution | SHARED_DISJOINT_WRITES | {wr_inv} | {ic1} | src/t3.rs | {ic3} | {r3} | PASS | integrated | {ifp3} | none | a3 | 1 | {ifp3} |\n| T004 | pending | execution | SHARED_DISJOINT_WRITES | {wr_inv} | {ic3} | src/t4.rs | none | none | pending | pending | {ifp4} | none | none | none | none |\n",
        header = h_inv.progress_header(&base_inv, "1"),
        r1 = h_inv.receipt_path("T001"),
        r2 = h_inv.receipt_path("T002"),
        r3 = h_inv.receipt_path("T003"),
    ));

    h_inv.write_plan(
        &v1_plan
            .replace(
                "- version: 1",
                "- version: 2\n\n## Plan changes\n- Updated REQ2 / T002",
            )
            .replace("- REQ2: Left branch v1", "- REQ2: Left branch v2")
            .replace("- AC1: left v1", "- AC1: left v2"),
    );
    let bp_inv_str = bp_inv.to_string_lossy().into_owned();
    let (c_inv, out_inv, err_inv) =
        h_inv.run_resume(&["--baseline-plan", &bp_inv_str, "--format", "json"]);
    assert_eq!(c_inv, 2, "{out_inv}\n{err_inv}");
    let j_inv = parse_json(&out_inv).unwrap();
    assert_eq!(json_str(&j_inv, "status"), "RESUME_ATTENTION");
    assert_eq!(json_str(&j_inv, "next_action"), "resolve_blockers");
    assert_eq!(
        json_str(j_inv.get("requirements").unwrap(), "REQ2"),
        "Left branch v2"
    );
    let inv_comp = j_inv.get("completed").unwrap();
    assert_eq!(json_i64(inv_comp, "completed_count"), Some(2));
    assert_eq!(
        json_str_array(inv_comp, "completed_ids"),
        vec!["T001", "T003"]
    );
    let blocked_arr = j_inv
        .get("blockers")
        .and_then(|b| b.get("blocked_tasks"))
        .and_then(JsonValue::as_array)
        .unwrap();
    assert!(
        blocked_arr.iter().any(
            |it| json_str(it, "id") == "T002" && json_str(it, "reason").contains("INVALIDATED")
        ),
        "{out_inv}"
    );
    assert!(
        blocked_arr.iter().any(
            |it| json_str(it, "id") == "T004" && json_str(it, "reason").contains("INVALIDATED")
        ),
        "{out_inv}"
    );
}

#[test]
fn s28c_resume_packet_active_workers_completed_and_oversized_guards() {
    let plan_ok = S28_PLAN_OK;

    // 4. Active workers & worktree reservations preserved intact in --resume-packet.
    let h_act = RunHarness::new("ri-s28-act", "ship");
    let base_act = h_act.head_sha();
    h_act.write_plan(plan_ok);
    let afp1 = h_act.task_fp("T001");
    let afp2 = h_act.task_fp("T002");
    let ac1 = h_act.commit_file("src/t1.rs", "pub fn t1() {}\n", "T001");
    assert_eq!(
        h_act
            .verify_task(&h_act.repo, "T001", "echo ok_t1", "src/t1.rs")
            .0,
        0
    );

    let wt_t2 = h_act.add_worktree("wt-t2", "worker-t2");
    let (c_disp, o_disp, e_disp) = h_act.dispatch_record(
        "T002",
        "a2",
        "1",
        &afp2,
        "ISOLATED_WRITES",
        &wt_t2,
        "src/t2.rs",
        "src/t1.rs",
    );
    assert_eq!(c_disp, 0, "{o_disp}\n{e_disp}");

    let wr_act = h_act.repo_str();
    let wt_t2_str = wt_t2.to_string_lossy().replace('\\', "/");
    h_act.write_progress(&format!(
        "{header}| T001 | completed | execution | SHARED_DISJOINT_WRITES | {wr_act} | {base_act} | src/t1.rs | {ac1} | {r1} | PASS | integrated | {afp1} | none | a1 | 1 | {afp1} |\n| T002 | in_progress | execution | ISOLATED_WRITES | {wt_t2_str} | {ac1} | src/t2.rs | none | none | pending | pending | {afp2} | none | a2 | 1 | {afp2} |\n",
        header = h_act.progress_header(&base_act, "1"),
        r1 = h_act.receipt_path("T001"),
    ));

    let (c_act_j, out_act_j, err_act_j) =
        h_act.run_resume(&["--host-workers", "T002:a2=running", "--format", "json"]);
    assert_eq!(c_act_j, 0, "{out_act_j}\n{err_act_j}");
    let j_act = parse_json(&out_act_j).unwrap();
    assert_eq!(json_str(&j_act, "status"), "RESUME_OK");
    assert_eq!(
        json_str(&j_act, "next_action"),
        "wait_or_accept_active_workers"
    );
    let workers = j_act
        .get("active_workers")
        .and_then(JsonValue::as_array)
        .unwrap();
    assert_eq!(workers.len(), 1, "{out_act_j}");
    let w0 = &workers[0];
    assert_eq!(json_str(w0, "task_id"), "T002");
    assert_eq!(json_str(w0, "agent_id"), "a2");
    assert_eq!(json_str(w0, "mode"), "ISOLATED_WRITES");
    assert_eq!(json_str(w0, "host_status"), "HOST_RUNNING");
    assert_eq!(json_str(w0, "classification"), "ACTIVE_VALID");
    assert_eq!(json_str(w0, "dispatch_fingerprint"), afp2);
    assert_eq!(json_str_array(w0, "write_paths"), vec!["src/t2.rs"]);
    assert_eq!(json_str_array(w0, "read_paths"), vec!["src/t1.rs"]);
    assert!(
        json_str(w0, "worker_root").ends_with("/wt-t2"),
        "unexpected worker_root: {}",
        json_str(w0, "worker_root")
    );

    let (c_act_c, out_act_c, err_act_c) = h_act.run_resume(&["--host-workers", "T002:a2=running"]);
    assert_eq!(c_act_c, 0, "{out_act_c}\n{err_act_c}");
    assert!(
        out_act_c.contains("active_worker|T002|agent=a2|mode=ISOLATED_WRITES|root=")
            && out_act_c
                .contains("|host=HOST_RUNNING|class=ACTIVE_VALID|writes=src/t2.rs|reads=src/t1.rs"),
        "{out_act_c}"
    );

    // 5. Completed run -> next_action=completed; INCOMPLETE ledger -> unproven RESUME_ATTENTION (exit 2).
    let h_done = RunHarness::new("ri-s28-done", "ship");
    let base_done = h_done.head_sha();
    let one_task_plan = S28_ONE_TASK_PLAN;
    h_done.write_plan(one_task_plan);
    let dfp1 = h_done.task_fp("T001");
    let dc1 = h_done.commit_file("src/t1.rs", "pub fn t1() {}\n", "T001");
    assert_eq!(
        h_done
            .verify_task(&h_done.repo, "T001", "echo ok_done", "src/t1.rs")
            .0,
        0
    );
    let wr_done = h_done.repo_str();
    let hdr_done = h_done
        .progress_header(&base_done, "1")
        .replace("- run_status: running", "- run_status: PASS");
    h_done.write_progress(&format!(
        "{hdr_done}| T001 | completed | execution | SHARED_DISJOINT_WRITES | {wr_done} | {base_done} | src/t1.rs | {dc1} | {r1} | PASS | integrated | {dfp1} | none | a1 | 1 | {dfp1} |\n",
        r1 = h_done.receipt_path("T001"),
    ));
    let (c_done, out_done, err_done) = h_done.run_resume(&["--format", "json"]);
    assert_eq!(c_done, 0, "{out_done}\n{err_done}");
    let j_done = parse_json(&out_done).unwrap();
    assert_eq!(json_str(&j_done, "status"), "RESUME_OK");
    assert_eq!(json_str(&j_done, "next_action"), "completed");

    // INCOMPLETE review ledger marks ev.unproven -> RESUME_ATTENTION (exit 2) with non-empty evidence_attention.
    let ledger_p = h_done.run_dir.join("review-loop/ledger.md");
    let ledger_s = ledger_p.to_string_lossy().into_owned();
    let (c_led, o_led, e_led) = h_done.b3(&[
        "guard",
        "review-ledger",
        "--repo-root",
        &wr_done,
        "--action",
        "init",
        "--ledger-path",
        &ledger_s,
        "--base-sha",
        &base_done,
    ]);
    assert_eq!(c_led, 0, "{o_led}\n{e_led}");
    let (c_unp, out_unp, err_unp) = h_done.run_resume(&["--format", "json"]);
    assert_eq!(c_unp, 2, "{out_unp}\n{err_unp}");
    let j_unp = parse_json(&out_unp).unwrap();
    assert_eq!(json_str(&j_unp, "status"), "RESUME_ATTENTION");
    assert_eq!(json_str(&j_unp, "next_action"), "reconcile_evidence");
    assert!(
        json_str_array(&j_unp, "evidence_attention")
            .iter()
            .any(|s| s.starts_with("unproven:")),
        "{out_unp}"
    );

    // 6. R004/R005/R006/R008: Fail-closed blockers, unhealthy workers, continuous scheduling, large optional binary trim, and >2MiB completed approach parity.
    // 6a. Unresolved open_findings on completed run -> RESUME_ATTENTION (exit 2) + next_action=resolve_blockers
    std::fs::remove_file(&ledger_p).unwrap();
    let _ = std::fs::remove_file(h_done.run_dir.join("review-loop/active-ledger"));
    write_lf(
        &h_done.run_dir.join("findings.md"),
        "# Findings\n- [high] unresolved security bug\n",
    );
    let (c_op, out_op, err_op) = h_done.run_resume(&["--format", "json"]);
    assert_eq!(c_op, 2, "{out_op}\n{err_op}");
    let j_op = parse_json(&out_op).unwrap();
    assert_eq!(json_str(&j_op, "status"), "RESUME_ATTENTION");
    assert_eq!(json_str(&j_op, "next_action"), "resolve_blockers");

    // 6g. Oversized findings.md (>2 MiB) fails closed as RESUME_BLOCKED (exit 2), never RESUME_OK
    write_lf(
        &h_done.run_dir.join("findings.md"),
        &format!(
            "# Findings\n- [high] {}\n",
            "F".repeat(2 * 1024 * 1024 + 256)
        ),
    );
    let (c_big_fin, out_big_fin, err_big_fin) = h_done.run_resume(&["--format", "json"]);
    assert_eq!(c_big_fin, 2, "{out_big_fin}\n{err_big_fin}");
    let j_big_fin = parse_json(&out_big_fin).unwrap();
    assert_eq!(json_str(&j_big_fin, "status"), "RESUME_BLOCKED");
    assert!(
        json_str_array(j_big_fin.get("blockers").unwrap(), "malformed_reasons")
            .iter()
            .any(|r| r.contains("findings.md") && r.contains("exceeds max size limit")),
        "{out_big_fin}"
    );

    // 6j. Oversized review-loop/ledger.md (>2 MiB) fails closed as RESUME_BLOCKED (exit 2)
    std::fs::remove_file(h_done.run_dir.join("findings.md")).unwrap();
    std::fs::create_dir_all(h_done.run_dir.join("review-loop")).unwrap();
    write_lf(
        &h_done.run_dir.join("review-loop/active-ledger"),
        "ledger.md\n",
    );
    write_lf(
        &h_done.run_dir.join("review-loop/ledger.md"),
        &format!(
            "# Review Ledger\n- status: PASS\n{}\n",
            "L".repeat(2 * 1024 * 1024 + 256)
        ),
    );
    let (c_big_led, out_big_led, err_big_led) = h_done.run_resume(&["--format", "json"]);
    assert_eq!(c_big_led, 2, "{out_big_led}\n{err_big_led}");
    let j_big_led = parse_json(&out_big_led).unwrap();
    assert_eq!(json_str(&j_big_led, "status"), "RESUME_BLOCKED");
    assert!(
        json_str_array(j_big_led.get("blockers").unwrap(), "malformed_reasons")
            .iter()
            .any(|r| r.contains("review-loop/ledger.md") && r.contains("exceeds max size limit")),
        "{out_big_led}"
    );

    // 6c. Unhealthy HOST_FAILED_AWAITING_EXIT worker -> RESUME_ATTENTION (exit 2) + next_action=resolve_blockers
    let (c_fail_w, out_fail_w, err_fail_w) =
        h_act.run_resume(&["--host-workers", "T002:a2=failed", "--format", "json"]);
    assert_eq!(c_fail_w, 2, "{out_fail_w}\n{err_fail_w}");
    let j_fail_w = parse_json(&out_fail_w).unwrap();
    assert_eq!(json_str(&j_fail_w, "status"), "RESUME_ATTENTION");
    assert_eq!(json_str(&j_fail_w, "next_action"), "resolve_blockers");
}

#[test]
fn s28d_resume_packet_blockers_continuous_scheduling_and_sequential() {
    let one_task_plan = S28_ONE_TASK_PLAN;

    // 6b. CHECKPOINT_BLOCKED task -> RESUME_ATTENTION (exit 2) + next_action=resolve_blockers
    let h_blk = RunHarness::new("ri-s28-blk", "ship");
    let base_blk = h_blk.head_sha();
    h_blk.write_plan(one_task_plan);
    let bfp1 = h_blk.task_fp("T001");
    let wr_blk = h_blk.repo_str();
    h_blk.write_progress(&format!(
        "{header}| T001 | blocked | execution | SHARED_DISJOINT_WRITES | {wr_blk} | {base_blk} | src/t1.rs | none | none | pending | pending | {bfp1} | none | none | none | none |\n",
        header = h_blk.progress_header(&base_blk, "1"),
    ));
    let (c_blk, out_blk, err_blk) = h_blk.run_resume(&["--format", "json"]);
    assert_eq!(c_blk, 2, "{out_blk}\n{err_blk}");
    let j_blk = parse_json(&out_blk).unwrap();
    assert_eq!(json_str(&j_blk, "status"), "RESUME_ATTENTION");
    assert_eq!(json_str(&j_blk, "next_action"), "resolve_blockers");

    // 6d. Continuous scheduling on resume: healthy active worker (T002) + disjoint eligible candidate (T003)
    let h_cont = RunHarness::new("ri-s28-cont", "ship");
    write_lf(&h_cont.repo.join(".gitignore"), ".b3/\n");
    git_in(&h_cont.repo, &["add", ".gitignore"]);
    git_in(&h_cont.repo, &["commit", "-qm", "ignore .b3"]);
    let base_cont = h_cont.head_sha();
    let cont_plan = S28_CONT_PLAN;
    h_cont.write_plan(cont_plan);
    let cfp1 = h_cont.task_fp("T001");
    let cfp2 = h_cont.task_fp("T002");
    let cfp3 = h_cont.task_fp("T003");
    let cc1 = h_cont.commit_file("src/t1.rs", "pub fn t1() {}\n", "T001");
    assert_eq!(
        h_cont
            .verify_task(&h_cont.repo, "T001", "echo ok", "src/t1.rs")
            .0,
        0
    );
    let wt_ct2 = h_cont.add_worktree("wt-ct2", "worker-ct2");
    assert_eq!(
        h_cont
            .dispatch_record(
                "T002",
                "a2",
                "1",
                &cfp2,
                "ISOLATED_WRITES",
                &wt_ct2,
                "src/t2.rs",
                "src/t1.rs"
            )
            .0,
        0
    );
    let wr_cont = h_cont.repo_str();
    let wt_ct2_str = wt_ct2.to_string_lossy().replace('\\', "/");
    h_cont.write_progress(&format!(
        "{header}| T001 | completed | execution | SHARED_DISJOINT_WRITES | {wr_cont} | {base_cont} | src/t1.rs | {cc1} | {r1} | PASS | integrated | {cfp1} | none | a1 | 1 | {cfp1} |\n| T002 | in_progress | execution | ISOLATED_WRITES | {wt_ct2_str} | {cc1} | src/t2.rs | none | none | pending | pending | {cfp2} | none | a2 | 1 | {cfp2} |\n| T003 | pending | execution | SHARED_DISJOINT_WRITES | {wr_cont} | {cc1} | src/t3.rs | none | none | pending | pending | {cfp3} | none | none | none | none |\n",
        header = h_cont.progress_header(&base_cont, "1"),
        r1 = h_cont.receipt_path("T001"),
    ));
    let (c_cont, out_cont, err_cont) =
        h_cont.run_resume(&["--host-workers", "T002:a2=running", "--format", "json"]);
    assert_eq!(c_cont, 0, "{out_cont}\n{err_cont}");
    let j_cont = parse_json(&out_cont).unwrap();
    assert_eq!(json_str(&j_cont, "status"), "RESUME_OK");
    assert_eq!(json_str(&j_cont, "next_action"), "check_wave_dispatch");
    assert!(
        json_i64(&j_cont, "available_slots").is_some_and(|s| s >= 1),
        "{out_cont}"
    );
    assert_eq!(json_str(&j_cont, "active_specs"), "T002=src/t2.rs");
    assert_eq!(json_str(&j_cont, "active_reads"), "T002=src/t1.rs");

    // When max_concurrency=1 (0 free slots), active worker fills slot -> wait_or_accept_active_workers
    write_lf(
        &h_cont.repo.join(".b3/config.toml"),
        "[parallel]\nmax_concurrency = 1\n",
    );
    let (c_cap1, out_cap1, err_cap1) =
        h_cont.run_resume(&["--host-workers", "T002:a2=running", "--format", "json"]);
    assert_eq!(c_cap1, 0, "{out_cap1}\n{err_cap1}");
    let j_cap1 = parse_json(&out_cap1).unwrap();
    assert_eq!(json_str(&j_cap1, "status"), "RESUME_OK");
    assert_eq!(json_i64(&j_cap1, "available_slots"), Some(0));
    assert_eq!(
        json_str(&j_cap1, "next_action"),
        "wait_or_accept_active_workers"
    );

    // 6e. Large optional open_findings list trims when required evidence fits.
    // Measure the expanded required packet first: absolute refs vary by temp root.
    let min_budget = b3::config::MIN_PACKET_MAX_BYTES;
    let write_packet_budget = |budget| {
        write_lf(
            &h_cont.repo.join(".b3/config.toml"),
            &format!("[context]\nmode = \"adaptive\"\npacket_max_bytes = {budget}\n"),
        );
    };
    let many_findings: String = (0..500)
        .map(|i| format!("- [minor] finding item number {i:04} details"))
        .collect::<Vec<_>>()
        .join("\n");
    let findings_path = h_cont.run_dir.join("findings.md");
    write_lf(&findings_path, &format!("# Findings\n{many_findings}\n"));
    write_packet_budget(min_budget);
    let (c_expanded, out_expanded, err_expanded) =
        h_cont.run_resume(&["--host-workers", "T002:a2=running", "--format", "json"]);
    assert_eq!(c_expanded, 0, "{out_expanded}\n{err_expanded}");
    let j_expanded = parse_json(&out_expanded).unwrap();
    let bud_expanded = j_expanded.get("packet_budget").unwrap();
    assert_eq!(json_str(bud_expanded, "mode"), "adaptive", "{out_expanded}");
    assert_eq!(
        json_str(bud_expanded, "status"),
        "expanded_required",
        "{out_expanded}"
    );
    assert_eq!(
        json_str(bud_expanded, "action_hint"),
        "expand_or_decompose",
        "{out_expanded}"
    );
    assert_eq!(
        json_i64(bud_expanded, "max_bytes"),
        Some(min_budget as i64),
        "{out_expanded}"
    );
    assert_eq!(
        json_i64(bud_expanded, "bytes"),
        Some(out_expanded.len() as i64),
        "{out_expanded}"
    );
    assert!(out_expanded.len() > min_budget, "{out_expanded}");
    let expanded_findings = j_expanded.get("open_findings").unwrap();
    assert_eq!(
        json_i64(expanded_findings, "count"),
        Some(500),
        "{out_expanded}"
    );
    assert_eq!(
        json_str_array(expanded_findings, "summaries"),
        vec!["(+500 omitted; see refs)"],
        "{out_expanded}"
    );

    // Only the disposable fixture's cap is fitted to observed required bytes.
    // Retain 3072 when sufficient; leave headroom to keep some of 500 findings.
    let fitted_budget = (out_expanded.len() + 512).max(3072);
    let trim_budget = fitted_budget.min(b3::config::MAX_PACKET_MAX_BYTES);
    // For extreme valid roots, even the maximum configured cap might not fit
    // the required packet. At this five-digit boundary, only the budget
    // metadata differs between fully omitted expansion and trimming.
    let min_trim_bytes =
        out_expanded.len() - "expanded_required".len() - "expand_or_decompose".len()
            + "trimmed_optional".len()
            + "none".len()
            + trim_budget.to_string().len()
            - min_budget.to_string().len();
    let can_trim = fitted_budget == trim_budget || min_trim_bytes <= trim_budget;
    write_packet_budget(trim_budget);
    let (c_big_f, out_big_f, err_big_f) =
        h_cont.run_resume(&["--host-workers", "T002:a2=running", "--format", "json"]);
    assert_eq!(c_big_f, 0, "{out_big_f}\n{err_big_f}");
    let j_big_f = parse_json(&out_big_f).unwrap();
    let bud_big_f = j_big_f.get("packet_budget").unwrap();
    assert_eq!(json_str(bud_big_f, "mode"), "adaptive", "{out_big_f}");
    assert_eq!(json_i64(bud_big_f, "max_bytes"), Some(trim_budget as i64));
    assert_eq!(json_i64(bud_big_f, "bytes"), Some(out_big_f.len() as i64));
    let big_findings = j_big_f.get("open_findings").unwrap();
    assert_eq!(json_i64(big_findings, "count"), Some(500), "{out_big_f}");
    let sums = json_str_array(big_findings, "summaries");
    if can_trim {
        assert_eq!(
            json_str(bud_big_f, "status"),
            "trimmed_optional",
            "{out_big_f}"
        );
        assert!(
            out_big_f.len() <= trim_budget,
            "resume packet exceeded {trim_budget}: {}",
            out_big_f.len()
        );
        assert!(!sums.is_empty() && sums.len() <= 500, "{out_big_f}");
        if fitted_budget == trim_budget {
            assert!(sums.len() > 1, "{out_big_f}");
        }
        if sums.len() > 1 {
            assert!(sums[0].contains("finding item number 0000"), "{out_big_f}");
        }
        let omitted = 501 - sums.len();
        assert_eq!(
            sums.last().unwrap(),
            &format!("(+{omitted} omitted; see refs)"),
            "{out_big_f}"
        );
        assert!(
            json_i64(bud_big_f, "omitted_optional").is_some_and(|n| n >= omitted as i64),
            "{out_big_f}"
        );
    } else {
        assert_eq!(
            json_str(bud_big_f, "status"),
            "expanded_required",
            "{out_big_f}"
        );
        assert_eq!(
            json_str(bud_big_f, "action_hint"),
            "expand_or_decompose",
            "{out_big_f}"
        );
        assert!(out_big_f.len() > trim_budget, "{out_big_f}");
        assert_eq!(sums, vec!["(+500 omitted; see refs)"], "{out_big_f}");
    }
    for packet in [&j_expanded, &j_big_f] {
        assert_eq!(json_str(packet, "status"), "RESUME_OK");
        assert_eq!(
            json_str(packet.get("artifact_refs").unwrap(), "findings"),
            findings_path.to_string_lossy().replace('\\', "/")
        );
        assert_eq!(
            json_i64(packet.get("completed").unwrap(), "completed_count"),
            Some(1)
        );
    }
    for field in [
        "blockers",
        "verified_receipts",
        "active_workers",
        "artifact_refs",
    ] {
        assert_eq!(
            j_big_f.get(field),
            j_expanded.get(field),
            "{field}: {out_big_f}"
        );
    }

    // 6h. Non-empty ## Blockers in progress.md -> RESUME_ATTENTION (exit 2) + resolve_blockers
    let h_pb = RunHarness::new("ri-s28-pb", "ship");
    let base_pb = h_pb.head_sha();
    h_pb.write_plan(one_task_plan);
    let pbfp1 = h_pb.task_fp("T001");
    let wr_pb = h_pb.repo_str();
    let pb_hdr = h_pb.progress_header(&base_pb, "1");
    let clean_progress = format!(
        "{pb_hdr}| T001 | pending | execution | SHARED_DISJOINT_WRITES | {wr_pb} | {base_pb} | src/t1.rs | none | none | pending | pending | {pbfp1} | none | none | none | none |\n",
    );
    h_pb.write_progress(&format!(
        "{clean_progress}\n## Blockers\n- manual escalation required\n"
    ));
    let (c_pb, out_pb, err_pb) = h_pb.run_resume(&["--format", "json"]);
    assert_eq!(c_pb, 2, "{out_pb}\n{err_pb}");
    let j_pb = parse_json(&out_pb).unwrap();
    assert_eq!(json_str(&j_pb, "status"), "RESUME_ATTENTION");
    assert_eq!(json_str(&j_pb, "next_action"), "resolve_blockers");
    assert_eq!(
        json_str_array(j_pb.get("blockers").unwrap(), "progress_blockers"),
        vec!["manual escalation required"]
    );

    let (full_code, full, full_raw) = h_pb.run_check_json(&[]);
    assert_eq!(full_code, 2, "{full_raw}");
    assert_eq!(json_str(&full, "status"), "RUN_ATTENTION");
    assert_eq!(
        json_str_array(&full, "progress_blockers"),
        vec!["manual escalation required"]
    );
    assert_eq!(json_str_array(&full, "eligible_candidates"), vec!["T001"]);

    let (packet_code, packet_raw, packet_err) =
        h_pb.run_check_extra(&h_pb.repo, &["--packet", "T001"]);
    assert_eq!(packet_code, 2, "{packet_raw}\n{packet_err}");
    assert!(packet_raw.starts_with("PACKET_BLOCKED"), "{packet_raw}");
    assert!(
        packet_raw.contains("blocker=manual escalation required"),
        "{packet_raw}"
    );
    let (packet_code, packet, packet_raw) = h_pb.run_check_json(&["--packet", "T001"]);
    assert_eq!(packet_code, 2, "{packet_raw}");
    assert_eq!(json_str(&packet, "status"), "PACKET_BLOCKED");
    assert_eq!(json_str(&packet, "blocker"), "manual escalation required");

    h_pb.write_progress(&clean_progress);
    for (code, raw, expected) in [
        {
            let (code, _, raw) = h_pb.run_check_json(&[]);
            (code, raw, "RUN_OK")
        },
        {
            let (code, raw, _) = h_pb.run_resume(&["--format", "json"]);
            (code, raw, "RESUME_OK")
        },
        {
            let (code, raw, _) = h_pb.run_check_extra(&h_pb.repo, &["--packet", "T001"]);
            (code, raw, "PACKET_OK")
        },
        {
            let (code, _, raw) = h_pb.run_check_json(&["--packet", "T001"]);
            (code, raw, "PACKET_OK")
        },
    ] {
        assert_eq!(code, 0, "{raw}");
        assert!(raw.contains(expected), "{raw}");
    }

    // 6i. SEQUENTIAL active reservation waits; overlapping eligible candidates only admit non-conflicting head
    let h_seq = RunHarness::new("ri-s28-seq", "ship");
    let base_seq = h_seq.head_sha();
    h_seq.write_plan(cont_plan);
    let sfp1 = h_seq.task_fp("T001");
    let sfp2 = h_seq.task_fp("T002");
    let sfp3 = h_seq.task_fp("T003");
    let sc1 = h_seq.commit_file("src/t1.rs", "pub fn t1() {}\n", "T001");
    assert_eq!(
        h_seq
            .verify_task(&h_seq.repo, "T001", "echo ok", "src/t1.rs")
            .0,
        0
    );
    let wr_seq = h_seq.repo_str();
    assert_eq!(
        h_seq
            .dispatch_record(
                "T002",
                "a2",
                "1",
                &sfp2,
                "SEQUENTIAL",
                &h_seq.repo,
                "src/t2.rs",
                "src/t1.rs"
            )
            .0,
        0
    );
    h_seq.write_progress(&format!(
        "{header}| T001 | completed | execution | SHARED_DISJOINT_WRITES | {wr_seq} | {base_seq} | src/t1.rs | {sc1} | {r1} | PASS | integrated | {sfp1} | none | a1 | 1 | {sfp1} |\n| T002 | in_progress | execution | SEQUENTIAL | {wr_seq} | {sc1} | src/t2.rs | none | none | pending | pending | {sfp2} | none | a2 | 1 | {sfp2} |\n| T003 | pending | execution | SHARED_DISJOINT_WRITES | {wr_seq} | {sc1} | src/t3.rs | none | none | pending | pending | {sfp3} | none | none | none | none |\n",
        header = h_seq.progress_header(&base_seq, "1"),
        r1 = h_seq.receipt_path("T001"),
    ));
    let (c_seq, out_seq, err_seq) =
        h_seq.run_resume(&["--host-workers", "T002:a2=running", "--format", "json"]);
    assert_eq!(c_seq, 0, "{out_seq}\n{err_seq}");
    let j_seq = parse_json(&out_seq).unwrap();
    assert_eq!(json_str(&j_seq, "status"), "RESUME_OK");
    assert_eq!(json_i64(&j_seq, "available_slots"), Some(0));
    assert_eq!(
        json_str(&j_seq, "next_action"),
        "wait_or_accept_active_workers"
    );

    let h_ov = RunHarness::new("ri-s28-ov", "ship");
    let base_ov = h_ov.head_sha();
    let ov_plan = "# Overlap Plan\n- plan_id: test-plan\n- version: 1\n\n## Original requirements\n- REQ1: Serialize overlapping candidates\n\n## Invariants\n- INV1: No concurrent shared write\n\n## Tasks\n### T001\n- depends_on: []\n- scope: src/shared.rs\n- reqs: REQ1\n- acceptance_criteria:\n  - AC1: t1\n- verification: echo ok\n\n### T002\n- depends_on: []\n- scope: src/shared.rs\n- reqs: REQ1\n- acceptance_criteria:\n  - AC1: t2\n- verification: echo ok\n";
    h_ov.write_plan(ov_plan);
    let ofp1 = h_ov.task_fp("T001");
    let ofp2 = h_ov.task_fp("T002");
    let wr_ov = h_ov.repo_str();
    h_ov.write_progress(&format!(
        "{header}| T001 | pending | execution | SHARED_DISJOINT_WRITES | {wr_ov} | {base_ov} | src/shared.rs | none | none | pending | pending | {ofp1} | none | none | none | none |\n| T002 | pending | execution | SHARED_DISJOINT_WRITES | {wr_ov} | {base_ov} | src/shared.rs | none | none | pending | pending | {ofp2} | none | none | none | none |\n",
        header = h_ov.progress_header(&base_ov, "1"),
    ));
    let (c_ov, out_ov, err_ov) = h_ov.run_resume(&["--format", "json"]);
    assert_eq!(c_ov, 0, "{out_ov}\n{err_ov}");
    let j_ov = parse_json(&out_ov).unwrap();
    assert_eq!(json_str(&j_ov, "status"), "RESUME_OK");
    assert_eq!(json_str(&j_ov, "next_action"), "check_wave_dispatch");
    assert_eq!(json_str_array(&j_ov, "eligible"), vec!["T001", "T002"]);
    assert!(
        json_i64(&j_ov, "available_slots").is_some_and(|s| s >= 2),
        "{out_ov}"
    );
}

#[test]
fn s29a_resume_packet_shared_output_ready_and_sec01_dirty() {
    // 1. F03: A is verified output_ready (AWAITING_INTEGRATION in shared WT), E is running,
    //    B, C, D depend on A@output_ready -> RESUME_OK + check_wave_dispatch (never resolve_blockers),
    //    and canonical `check-wave --partition` admits B, C, D using packet outputs.
    let h = RunHarness::new("ri-s29-shared-out", "ship");
    write_lf(&h.repo.join(".gitignore"), ".b3/\n");
    git_in(&h.repo, &["add", ".gitignore"]);
    git_in(&h.repo, &["commit", "-qm", "ignore .b3"]);
    let base_sha = h.head_sha();

    let shared_plan = "\
# F03 Shared Output Ready Plan
- plan_id: test-plan
- version: 1

## Original requirements
- REQ1: Dispatch B, C, D once A is output_ready while E runs

## Invariants
- INV1: Single canonical wave admission

## Tasks
### A
- depends_on: []
- scope: src/a.rs
- reqs: REQ1
- acceptance_criteria:
  - AC1: produce a output
- verification: echo ok_a

### E
- depends_on: []
- scope: src/e.rs
- reqs: REQ1
- acceptance_criteria:
  - AC1: run e in parallel
- verification: echo ok_e

### B
- depends_on: [A@output_ready]
- scope: src/b.rs
- watched_paths: src/a.rs
- reqs: REQ1
- acceptance_criteria:
  - AC1: consume A output
- verification: echo ok_b

### C
- depends_on: [A@output_ready]
- scope: src/c.rs
- watched_paths: src/a.rs
- reqs: REQ1
- acceptance_criteria:
  - AC1: consume A output
- verification: echo ok_c

### D
- depends_on: [A@output_ready]
- scope: src/d.rs
- watched_paths: src/a.rs
- reqs: REQ1
- acceptance_criteria:
  - AC1: consume A output
- verification: echo ok_d
";
    h.write_plan(shared_plan);
    let fp_a = h.task_fp("A");
    let fp_e = h.task_fp("E");
    let fp_b = h.task_fp("B");
    let fp_c = h.task_fp("C");
    let fp_d = h.task_fp("D");

    // Uncommitted verified output for A in shared WT + active writer E.
    write_lf(&h.repo.join("src/a.rs"), "pub fn a() -> i32 { 1 }\n");
    assert_eq!(h.verify_task(&h.repo, "A", "echo ok_a", "src/a.rs").0, 0);
    assert_eq!(
        h.dispatch_record(
            "E",
            "ae",
            "1",
            &fp_e,
            "SHARED_DISJOINT_WRITES",
            &h.repo,
            "src/e.rs",
            "",
        )
        .0,
        0
    );

    let wr = h.repo_str();
    h.write_progress(&format!(
        "{header}| A | verified | execution | SHARED_DISJOINT_WRITES | {wr} | {base_sha} | src/a.rs | none | {ra} | PASS | output_ready | {fp_a} | none | aa | 1 | {fp_a} |\n| E | in_progress | execution | SHARED_DISJOINT_WRITES | {wr} | {base_sha} | src/e.rs | none | pending | pending | pending | {fp_e} | none | ae | 1 | {fp_e} |\n| B | pending | execution | SHARED_DISJOINT_WRITES | {wr} | {base_sha} | src/b.rs | none | pending | pending | pending | {fp_b} | src/a.rs | none | none | none |\n| C | pending | execution | SHARED_DISJOINT_WRITES | {wr} | {base_sha} | src/c.rs | none | pending | pending | pending | {fp_c} | src/a.rs | none | none | none |\n| D | pending | execution | SHARED_DISJOINT_WRITES | {wr} | {base_sha} | src/d.rs | none | pending | pending | pending | {fp_d} | src/a.rs | none | none | none |\n",
        header = h.progress_header(&base_sha, "1"),
        ra = h.receipt_path("A"),
    ));

    let (c_s, out_s, err_s) = h.run_resume(&["--host-workers", "E:ae=running", "--format", "json"]);
    assert_eq!(c_s, 0, "{out_s}\n{err_s}");
    let js = parse_json(&out_s).unwrap();
    assert_eq!(json_str(&js, "status"), "RESUME_OK", "{out_s}");
    assert_eq!(
        json_str(&js, "next_action"),
        "check_wave_dispatch",
        "{out_s}"
    );
    assert_eq!(
        json_str_array(&js, "eligible"),
        vec!["B", "C", "D"],
        "{out_s}"
    );
    assert_eq!(json_str(&js, "active_specs"), "E=src/e.rs", "{out_s}");
    assert_eq!(json_str(&js, "verified_dirty_paths"), "src/a.rs", "{out_s}");
    assert!(
        json_i64(&js, "available_slots").is_some_and(|s| s >= 3),
        "{out_s}"
    );
    let blk_s = js
        .get("blockers")
        .and_then(|b| b.get("blocked_tasks"))
        .and_then(JsonValue::as_array)
        .unwrap();
    assert!(
        blk_s
            .iter()
            .any(|b| json_str(b, "id") == "A" && json_str(b, "reason") == "AWAITING_INTEGRATION"),
        "{out_s}"
    );

    // Canonical check-wave --partition admits B,C,D using the Resume Packet's outputs.
    let active_specs = json_str(&js, "active_specs");
    let verified_dirty = json_str(&js, "verified_dirty_paths");
    let (c_w, out_w, err_w) = h.b3(&[
        "guard",
        "check-wave",
        "--repo-root",
        &wr,
        "--partition",
        "--wave-specs",
        "B=src/b.rs;C=src/c.rs;D=src/d.rs",
        "--active-specs",
        &active_specs,
        "--verified-dirty-paths",
        &verified_dirty,
        "--check-dirty-scope",
    ]);
    assert_eq!(c_w, 0, "{out_w}\n{err_w}");
    assert!(out_w.contains("admitted_tasks=B,C,D\n"), "{out_w}");

    // 1b. When no eligible dependents exist yet (wait for @integrated while E runs),
    //     shared AWAITING_INTEGRATION + active E -> RESUME_OK + wait_or_accept_active_workers.
    h.write_plan(&shared_plan.replace("[A@output_ready]", "[A@integrated]"));
    let fp_b_int = h.task_fp("B");
    let fp_c_int = h.task_fp("C");
    let fp_d_int = h.task_fp("D");
    h.write_progress(&format!(
        "{header}| A | verified | execution | SHARED_DISJOINT_WRITES | {wr} | {base_sha} | src/a.rs | none | {ra} | PASS | output_ready | {fp_a} | none | aa | 1 | {fp_a} |\n| E | in_progress | execution | SHARED_DISJOINT_WRITES | {wr} | {base_sha} | src/e.rs | none | pending | pending | pending | {fp_e} | none | ae | 1 | {fp_e} |\n| B | pending | execution | SHARED_DISJOINT_WRITES | {wr} | {base_sha} | src/b.rs | none | pending | pending | pending | {fp_b_int} | src/a.rs | none | none | none |\n| C | pending | execution | SHARED_DISJOINT_WRITES | {wr} | {base_sha} | src/c.rs | none | pending | pending | pending | {fp_c_int} | src/a.rs | none | none | none |\n| D | pending | execution | SHARED_DISJOINT_WRITES | {wr} | {base_sha} | src/d.rs | none | pending | pending | pending | {fp_d_int} | src/a.rs | none | none | none |\n",
        header = h.progress_header(&base_sha, "1"),
        ra = h.receipt_path("A"),
    ));
    let (c_w8, out_w8, err_w8) =
        h.run_resume(&["--host-workers", "E:ae=running", "--format", "json"]);
    assert_eq!(c_w8, 0, "{out_w8}\n{err_w8}");
    let j_w8 = parse_json(&out_w8).unwrap();
    assert_eq!(json_str(&j_w8, "status"), "RESUME_OK", "{out_w8}");
    assert_eq!(
        json_str(&j_w8, "next_action"),
        "wait_or_accept_active_workers",
        "{out_w8}"
    );

    // 5b. SEC-01: Committed SHARED_DISJOINT_WRITES output_ready does NOT emit verified_dirty_paths
    //     so unverified subsequent WT edits cannot masquerade as verified_dirty;
    //     also verify cleanly removed integrated linked worktree does not stall next eligible task.
    let ca_clean =
        RunHarness::commit_file_in(&h.repo, "src/a.rs", "pub fn a() -> i32 { 2 }\n", "A");
    assert_eq!(h.verify_task(&h.repo, "A", "echo ok_a", "src/a.rs").0, 0);
    assert_eq!(h.dispatch_exit("E", "ae", true, "completed").0, 0);
    write_lf(&h.repo.join("src/a.rs"), "pub fn a() -> i32 { 99 }\n");
    h.write_progress(&format!(
        "{header}| A | completed | execution | SHARED_DISJOINT_WRITES | {wr} | {base_sha} | src/a.rs | {ca_clean} | {ra} | PASS | output_ready | {fp_a} | none | aa | 1 | {fp_a} |\n| B | pending | execution | SHARED_DISJOINT_WRITES | {wr} | {base_sha} | src/b.rs | none | pending | pending | pending | {fp_b_int} | src/a.rs | none | none | none |\n",
        header = h.progress_header(&base_sha, "1"),
        ra = h.receipt_path("A"),
    ));
    let (c_sec1, out_sec1, err_sec1) = h.run_resume(&["--format", "json"]);
    assert_eq!(c_sec1, 2, "{out_sec1}\n{err_sec1}");
    let j_sec1 = parse_json(&out_sec1).unwrap();
    assert_eq!(
        json_str(&j_sec1, "status"),
        "RESUME_ATTENTION",
        "{out_sec1}"
    );
    assert_eq!(
        json_str(&j_sec1, "next_action"),
        "resolve_blockers",
        "{out_sec1}"
    );
    assert_eq!(
        json_str(&j_sec1, "verified_dirty_paths"),
        "none",
        "{out_sec1}"
    );
    let (c_w_sec1, out_w_sec1, err_w_sec1) = h.b3(&[
        "guard",
        "check-wave",
        "--repo-root",
        &wr,
        "--partition",
        "--wave-specs",
        "E=src/e.rs",
        "--verified-dirty-paths",
        &json_str(&j_sec1, "verified_dirty_paths"),
        "--check-dirty-scope",
    ]);
    assert_eq!(c_w_sec1, 2, "{out_w_sec1}\n{err_w_sec1}");
    assert!(
        format!("{out_w_sec1}\n{err_w_sec1}")
            .contains("WAVE_BASE_MISMATCH: unexpected_dirty(src/a.rs)"),
        "{out_w_sec1}\n{err_w_sec1}"
    );
}

#[test]
fn s29a_committed_shared_output_ready_requires_current_scope() {
    let h = RunHarness::new("ri-s29-shared-committed", "ship");
    let base = h.head_sha();
    h.write_plan(&ship_plan(
        "Current Shared Output",
        "1",
        &[
            ("A", "", "src/a.rs", "a"),
            ("B", "A@output_ready", "src/b.rs", "b"),
        ],
    ));
    let a = h.commit_file("src/a.rs", "pub fn a() {}\n", "A");
    assert_eq!(h.verify_task(&h.repo, "A", "echo ok", "src/a.rs").0, 0);
    let wr = h.repo_str();
    h.write_progress(&format!(
        "{}{}",
        h.progress_header(&base, "1"),
        done_row(
            "A",
            &wr,
            &base,
            "src/a.rs",
            &a,
            &h.receipt_path("A"),
            &h.task_fp("A"),
            "a1"
        )
        .replace("| integrated |", "| output_ready |"),
    ));
    let assert_current = || {
        let (code, json, raw) = h.run_check_json(&[]);
        assert_eq!(code, 0, "{raw}");
        assert_eq!(
            json_str_array(&json, "eligible_candidates"),
            vec!["B"],
            "{raw}"
        );
        let (code, packet, raw) = h.run_check_json(&["--packet", "B"]);
        assert_eq!(code, 0, "{raw}");
        assert!(
            json_str_array(&packet, "required_dependency_outputs")
                .iter()
                .any(|output| output.starts_with("A:output_ready:")),
            "{raw}"
        );
    };
    assert_current();
    h.commit_file("src/unrelated.rs", "pub fn unrelated() {}\n", "unrelated");
    assert_current();
    let assert_revoked = |reason: &str| {
        let (code, json, raw) = h.run_check_json(&[]);
        assert_eq!(code, 2, "{raw}");
        assert!(raw.contains(reason), "{raw}");
        assert!(
            !json_str_array(&json, "eligible_candidates").contains(&"B".to_string()),
            "{raw}"
        );
        let (code, packet, raw) = h.run_check_json(&["--packet", "B"]);
        assert_eq!(code, 2, "{raw}");
        assert_eq!(
            json_str_array(&packet, "required_dependency_outputs"),
            vec!["A:pending:none"]
        );
    };
    write_lf(&h.repo.join("src/a.rs"), "pub fn a_dirty() {}\n");
    assert_revoked("A:SCOPE_DIRTY_AFTER_COMMIT");
    write_lf(&h.repo.join("src/a.rs"), "pub fn a() {}\n");
    assert_current();

    h.commit_file("src/a.rs", "pub fn a_changed() {}\n", "change A's output");
    assert_revoked("A:SCOPE_MODIFIED_AFTER_COMMIT");
}

#[test]
fn s29b_resume_packet_isolated_output_ready_and_removed_worktree() {
    // 2. F03: Unintegrated ISOLATED_WRITES task A + running peer E + independent eligible B
    //    still dispatches B instead of blocking B behind resolve_blockers.
    let h_iso = RunHarness::new("ri-s29-iso", "ship");
    write_lf(&h_iso.repo.join(".gitignore"), ".b3/\n");
    git_in(&h_iso.repo, &["add", ".gitignore"]);
    git_in(&h_iso.repo, &["commit", "-qm", "ignore .b3"]);
    let base_iso = h_iso.head_sha();
    let iso_plan = "\
# F03 Isolated Output Plan
- plan_id: test-plan
- version: 1

## Original requirements
- REQ1: Continue independent work while isolated A awaits integration

## Invariants
- INV1: Do not delay independent ready tasks

## Tasks
### A
- depends_on: []
- scope: src/a.rs
- reqs: REQ1
- acceptance_criteria:
  - AC1: a
- verification: echo ok_a

### B
- depends_on: []
- scope: src/b.rs
- reqs: REQ1
- acceptance_criteria:
  - AC1: b
- verification: echo ok_b

### E
- depends_on: []
- scope: src/e.rs
- reqs: REQ1
- acceptance_criteria:
  - AC1: e
- verification: echo ok_e
";
    h_iso.write_plan(iso_plan);
    let ifp_a = h_iso.task_fp("A");
    let ifp_b = h_iso.task_fp("B");
    let ifp_e = h_iso.task_fp("E");
    let wt_a = h_iso.add_worktree("wt-a", "worker-a");
    let wt_e = h_iso.add_worktree("wt-e", "worker-e");
    let wr_iso = h_iso.repo_str();
    let wt_a_s = wt_a.to_string_lossy().replace('\\', "/");
    let wt_e_s = wt_e.to_string_lossy().replace('\\', "/");
    assert_eq!(
        h_iso
            .dispatch_record(
                "A",
                "aa",
                "1",
                &ifp_a,
                "ISOLATED_WRITES",
                &wt_a,
                "src/a.rs",
                "",
            )
            .0,
        0
    );
    h_iso.write_progress(&format!(
        "{header}| A | in_progress | execution | ISOLATED_WRITES | {wt_a_s} | {base_iso} | src/a.rs | none | pending | pending | pending | {ifp_a} | none | aa | 1 | {ifp_a} |\n| E | pending | execution | ISOLATED_WRITES | {wt_e_s} | {base_iso} | src/e.rs | none | pending | pending | pending | {ifp_e} | none | none | none | none |\n| B | pending | execution | SHARED_DISJOINT_WRITES | {wr_iso} | {base_iso} | src/b.rs | none | pending | pending | pending | {ifp_b} | none | none | none | none |\n",
        header = h_iso.progress_header(&base_iso, "1"),
    ));
    let ca_iso = RunHarness::commit_file_in(&wt_a, "src/a.rs", "pub fn a() {}\n", "A");
    let (vc_iso, vo_iso, ve_iso) = h_iso.verify_task(&wt_a, "A", "echo ok_a", "src/a.rs");
    assert_eq!(vc_iso, 0, "{vo_iso}\n{ve_iso}");
    assert_eq!(h_iso.dispatch_exit("A", "aa", true, "completed").0, 0);
    let (dc_e, do_e, de_e) = h_iso.dispatch_record(
        "E",
        "ae",
        "1",
        &ifp_e,
        "ISOLATED_WRITES",
        &wt_e,
        "src/e.rs",
        "",
    );
    assert_eq!(dc_e, 0, "{do_e}\n{de_e}");
    h_iso.write_progress(&format!(
        "{header}| A | completed | execution | ISOLATED_WRITES | {wt_a_s} | {base_iso} | src/a.rs | {ca_iso} | {ra} | PASS | output_ready | {ifp_a} | none | aa | 1 | {ifp_a} |\n| E | in_progress | execution | ISOLATED_WRITES | {wt_e_s} | {base_iso} | src/e.rs | none | pending | pending | pending | {ifp_e} | none | ae | 1 | {ifp_e} |\n| B | pending | execution | SHARED_DISJOINT_WRITES | {wr_iso} | {base_iso} | src/b.rs | none | pending | pending | pending | {ifp_b} | none | none | none | none |\n",
        header = h_iso.progress_header(&base_iso, "1"),
        ra = h_iso.receipt_path("A"),
    ));
    let (c_iso, out_iso, err_iso) =
        h_iso.run_resume(&["--host-workers", "E:ae=running", "--format", "json"]);
    assert_eq!(c_iso, 0, "{out_iso}\n{err_iso}");
    let j_iso = parse_json(&out_iso).unwrap();
    assert_eq!(json_str(&j_iso, "status"), "RESUME_OK", "{out_iso}");
    assert_eq!(
        json_str(&j_iso, "next_action"),
        "check_wave_dispatch",
        "{out_iso}"
    );
    assert_eq!(json_str_array(&j_iso, "eligible"), vec!["B"], "{out_iso}");
    assert_eq!(
        json_str(&j_iso, "verified_dirty_paths"),
        "none",
        "{out_iso}"
    );

    // 5c. Removed completed+integrated linked worktree does not falsely block eligible B.
    let h_rm = RunHarness::new("ri-s29-rmwt", "ship");
    write_lf(&h_rm.repo.join(".gitignore"), ".b3/\n");
    git_in(&h_rm.repo, &["add", ".gitignore"]);
    git_in(&h_rm.repo, &["commit", "-qm", "ignore .b3"]);
    let base_rm = h_rm.head_sha();
    let rm_plan = "\
# Removed Integrated Worktree Plan
- plan_id: test-plan
- version: 1

## Original requirements
- REQ1: Allow cleanup of integrated worktrees

## Invariants
- INV1: Do not stall eligible work after cleanup

## Tasks
### A
- depends_on: []
- scope: src/a.rs
- reqs: REQ1
- acceptance_criteria:
  - AC1: a
- verification: echo ok_a

### B
- depends_on: [A@integrated]
- scope: src/b.rs
- reqs: REQ1
- acceptance_criteria:
  - AC1: b
- verification: echo ok_b
";
    h_rm.write_plan(rm_plan);
    let rmf_a = h_rm.task_fp("A");
    let rmf_b = h_rm.task_fp("B");
    let wt_rm = h_rm.add_worktree("wt-rm", "worker-rm");
    // Record the physical worktree identity while it still exists. After
    // cleanup, canonicalization cannot resolve an aliased temp directory.
    let wt_rm_s = b3::fs::normalize_abs_path_str(&wt_rm.canonicalize().unwrap()).replace('\\', "/");
    assert_eq!(
        h_rm.dispatch_record(
            "A",
            "aa",
            "1",
            &rmf_a,
            "ISOLATED_WRITES",
            &wt_rm,
            "src/a.rs",
            "",
        )
        .0,
        0
    );
    h_rm.write_progress(&format!(
        "{header}| A | in_progress | execution | ISOLATED_WRITES | {wt_rm_s} | {base_rm} | src/a.rs | none | pending | pending | pending | {rmf_a} | none | aa | 1 | {rmf_a} |\n| B | pending | execution | SHARED_DISJOINT_WRITES | {wr_rm} | {base_rm} | src/b.rs | none | pending | pending | pending | {rmf_b} | none | none | none | none |\n",
        header = h_rm.progress_header(&base_rm, "1"),
        wr_rm = h_rm.repo_str(),
    ));
    let c_rm_a = RunHarness::commit_file_in(&wt_rm, "src/a.rs", "pub fn a() {}\n", "A");
    assert_eq!(h_rm.verify_task(&wt_rm, "A", "echo ok_a", "src/a.rs").0, 0);
    assert_eq!(h_rm.dispatch_exit("A", "aa", true, "completed").0, 0);
    git_in(
        &h_rm.repo,
        &["merge", "--no-ff", "worker-rm", "-m", "integrate A"],
    );
    git_in(&h_rm.repo, &["worktree", "remove", "wt-rm"]);
    h_rm.write_progress(&format!(
        "{header}| A | completed | execution | ISOLATED_WRITES | {wt_rm_s} | {base_rm} | src/a.rs | {c_rm_a} | {ra} | PASS | integrated | {rmf_a} | none | aa | 1 | {rmf_a} |\n| B | pending | execution | SHARED_DISJOINT_WRITES | {wr_rm} | {base_rm} | src/b.rs | none | pending | pending | pending | {rmf_b} | none | none | none | none |\n",
        header = h_rm.progress_header(&base_rm, "1"),
        wr_rm = h_rm.repo_str(),
        ra = h_rm.receipt_path("A"),
    ));
    let (c_rm, out_rm, err_rm) = h_rm.run_resume(&["--format", "json"]);
    assert_eq!(c_rm, 0, "{out_rm}\n{err_rm}");
    let j_rm = parse_json(&out_rm).unwrap();
    assert_eq!(json_str(&j_rm, "status"), "RESUME_OK", "{out_rm}");
    assert_eq!(
        json_str(&j_rm, "next_action"),
        "check_wave_dispatch",
        "{out_rm}"
    );
    assert_eq!(json_str_array(&j_rm, "eligible"), vec!["B"], "{out_rm}");
}

#[test]
fn s29c_resume_packet_task_blocker_and_stale_evidence() {
    // 3. F03: Task-level CHECKPOINT_BLOCKED on A triggers RESUME_ATTENTION (exit 2) while
    //    independent eligible B is NOT delayed behind resolve_blockers.
    let h_tb = RunHarness::new("ri-s29-taskblk", "ship");
    let base_tb = h_tb.head_sha();
    let tb_plan = "\
# Task-level Blocker Plan
- plan_id: test-plan
- version: 1

## Original requirements
- REQ1: Do not stall B when A is checkpoint blocked

## Invariants
- INV1: Keep blocker isolation

## Tasks
### A
- depends_on: []
- scope: src/a.rs
- reqs: REQ1
- acceptance_criteria:
  - AC1: a
- verification: echo ok_a

### B
- depends_on: []
- scope: src/b.rs
- reqs: REQ1
- acceptance_criteria:
  - AC1: b
- verification: echo ok_b
";
    h_tb.write_plan(tb_plan);
    let tfp_a = h_tb.task_fp("A");
    let tfp_b = h_tb.task_fp("B");
    let wr_tb = h_tb.repo_str();
    h_tb.write_progress(&format!(
        "{header}| A | blocked | execution | SHARED_DISJOINT_WRITES | {wr_tb} | {base_tb} | src/a.rs | none | none | pending | pending | {tfp_a} | none | none | none | none |\n| B | pending | execution | SHARED_DISJOINT_WRITES | {wr_tb} | {base_tb} | src/b.rs | none | none | pending | pending | {tfp_b} | none | none | none | none |\n",
        header = h_tb.progress_header(&base_tb, "1"),
    ));
    let (c_tb, out_tb, err_tb) = h_tb.run_resume(&["--format", "json"]);
    assert_eq!(c_tb, 2, "{out_tb}\n{err_tb}");
    let j_tb = parse_json(&out_tb).unwrap();
    assert_eq!(json_str(&j_tb, "status"), "RESUME_ATTENTION", "{out_tb}");
    assert_eq!(
        json_str(&j_tb, "next_action"),
        "check_wave_dispatch",
        "{out_tb}"
    );
    assert_eq!(json_str_array(&j_tb, "eligible"), vec!["B"], "{out_tb}");
    let blk_tb = j_tb
        .get("blockers")
        .and_then(|b| b.get("blocked_tasks"))
        .and_then(JsonValue::as_array)
        .unwrap();
    assert!(
        blk_tb
            .iter()
            .any(|b| json_str(b, "id") == "A" && json_str(b, "reason") == "CHECKPOINT_BLOCKED"),
        "{out_tb}"
    );

    // 5d. SEC-04: Stale evidence reconciles ahead of dispatching another task.
    h_tb.commit_file("src/a.rs", "pub fn a() {}\n", "A");
    assert_eq!(
        h_tb.verify_task(&h_tb.repo, "A", "echo ok_a", "src/a.rs").0,
        0
    );
    let ca_stale = h_tb.commit_file("src/a.rs", "pub fn a() -> i32 { 2 }\n", "A-stale");
    h_tb.write_progress(&format!(
        "{header}| A | completed | execution | SHARED_DISJOINT_WRITES | {wr_tb} | {base_tb} | src/a.rs | {ca_stale} | {ra} | PASS | integrated | {tfp_a} | none | aa | 1 | {tfp_a} |\n| B | pending | execution | SHARED_DISJOINT_WRITES | {wr_tb} | {base_tb} | src/b.rs | none | pending | pending | pending | {tfp_b} | none | none | none | none |\n",
        header = h_tb.progress_header(&base_tb, "1"),
        ra = h_tb.receipt_path("A"),
    ));
    let (c_st, out_st, err_st) = h_tb.run_resume(&["--format", "json"]);
    assert_eq!(c_st, 2, "{out_st}\n{err_st}");
    let j_st = parse_json(&out_st).unwrap();
    assert_eq!(json_str(&j_st, "status"), "RESUME_ATTENTION", "{out_st}");
    assert_eq!(
        json_str(&j_st, "next_action"),
        "reconcile_evidence",
        "{out_st}"
    );
}

#[test]
fn s29d_resume_packet_f05_canonical_wave_and_readonly_active() {
    // 4. F05: Packet does not hardcode mode/conflict batching; canonical `check-wave --partition`
    //    owns execution_mode preference (`ISOLATED_WRITES`) and conflict partitioning.
    let h_f05 = RunHarness::new("ri-s29-f05", "ship");
    write_lf(&h_f05.repo.join(".gitignore"), ".b3/\n");
    write_lf(
        &h_f05.repo.join(".b3/config.toml"),
        "[parallel]\nexecution_mode = \"isolated\"\n",
    );
    git_in(&h_f05.repo, &["add", ".gitignore"]);
    git_in(&h_f05.repo, &["commit", "-qm", "ignore .b3"]);
    let base_f05 = h_f05.head_sha();
    let f05_plan = "\
# F05 Canonical Admission Plan
- plan_id: test-plan
- version: 1

## Original requirements
- REQ1: Defer isolation and conflict admission to check-wave

## Invariants
- INV1: Single admission mechanism

## Tasks
### T001
- depends_on: []
- scope: src/shared.rs
- reqs: REQ1
- acceptance_criteria:
  - AC1: t1
- verification: echo ok

### T002
- depends_on: []
- scope: src/shared.rs
- reqs: REQ1
- acceptance_criteria:
  - AC1: t2
- verification: echo ok
";
    h_f05.write_plan(f05_plan);
    let ffp1 = h_f05.task_fp("T001");
    let ffp2 = h_f05.task_fp("T002");
    let wr_f05 = h_f05.repo_str();
    h_f05.write_progress(&format!(
        "{header}| T001 | pending | execution | | {wr_f05} | {base_f05} | src/shared.rs | none | none | pending | pending | {ffp1} | none | none | none | none |\n| T002 | pending | execution | | {wr_f05} | {base_f05} | src/shared.rs | none | none | pending | pending | {ffp2} | none | none | none | none |\n",
        header = h_f05.progress_header(&base_f05, "1"),
    ));
    let (c_f05, out_f05, err_f05) = h_f05.run_resume(&["--format", "json"]);
    assert_eq!(c_f05, 0, "{out_f05}\n{err_f05}");
    let j_f05 = parse_json(&out_f05).unwrap();
    assert_eq!(json_str(&j_f05, "status"), "RESUME_OK", "{out_f05}");
    assert_eq!(
        json_str(&j_f05, "next_action"),
        "check_wave_dispatch",
        "{out_f05}"
    );
    assert_eq!(
        json_str_array(&j_f05, "eligible"),
        vec!["T001", "T002"],
        "{out_f05}"
    );
    let (c_wf, out_wf, err_wf) = h_f05.b3(&[
        "guard",
        "check-wave",
        "--repo-root",
        &wr_f05,
        "--partition",
        "--wave-specs",
        "T001=src/shared.rs;T002=src/shared.rs",
    ]);
    assert_eq!(c_wf, 2, "{out_wf}\n{err_wf}");
    assert!(
        out_wf.contains("preferred_isolation=ISOLATED_WRITES\n"),
        "{out_wf}"
    );
    assert!(
        out_wf.contains("wave|1|SEQUENTIAL|agents=1|tasks=T001|reason=shared_write_conflict\n"),
        "{out_wf}"
    );
    assert!(
        out_wf.contains("WAVE_SEQUENTIAL: waves=2 max_parallel=1 reason=shared_write_conflict"),
        "{out_wf}"
    );

    // 5a. SEC-02: Active SHARED_READ_ONLY worker emits R=none in active_specs so check-wave works.
    let h_ro = RunHarness::new("ri-s29-ro", "ship");
    write_lf(&h_ro.repo.join(".gitignore"), ".b3/\n");
    git_in(&h_ro.repo, &["add", ".gitignore"]);
    git_in(&h_ro.repo, &["commit", "-qm", "ignore .b3"]);
    let base_ro = h_ro.head_sha();
    let ro_plan = "\
# Read-only Active Plan
- plan_id: test-plan
- version: 1

## Original requirements
- REQ1: Honor SHARED_READ_ONLY reservations in active_specs/active_reads

## Invariants
- INV1: Do not drop read-only active workers

## Tasks
### R
- depends_on: []
- scope: docs/r_out.md
- watched_paths: src/a.rs
- reqs: REQ1
- acceptance_criteria:
  - AC1: read a
- verification: echo ok_r

### B
- depends_on: []
- scope: src/a.rs
- reqs: REQ1
- acceptance_criteria:
  - AC1: write a
- verification: echo ok_b

### C
- depends_on: []
- scope: src/c.rs
- reqs: REQ1
- acceptance_criteria:
  - AC1: write c
- verification: echo ok_c
";
    h_ro.write_plan(ro_plan);
    let rfp_r = h_ro.task_fp("R");
    let rfp_b = h_ro.task_fp("B");
    let rfp_c = h_ro.task_fp("C");
    assert_eq!(
        h_ro.dispatch_record(
            "R",
            "ar",
            "1",
            &rfp_r,
            "SHARED_READ_ONLY",
            &h_ro.repo,
            "",
            "src/a.rs",
        )
        .0,
        0
    );
    let wr_ro = h_ro.repo_str();
    h_ro.write_progress(&format!(
        "{header}| R | in_progress | execution | SHARED_READ_ONLY | {wr_ro} | {base_ro} | none | none | pending | pending | pending | {rfp_r} | src/a.rs | ar | 1 | {rfp_r} |\n| B | pending | execution | SHARED_DISJOINT_WRITES | {wr_ro} | {base_ro} | src/a.rs | none | pending | pending | pending | {rfp_b} | none | none | none | none |\n| C | pending | execution | SHARED_DISJOINT_WRITES | {wr_ro} | {base_ro} | src/c.rs | none | pending | pending | pending | {rfp_c} | none | none | none | none |\n",
        header = h_ro.progress_header(&base_ro, "1"),
    ));
    let (c_ro, out_ro, err_ro) =
        h_ro.run_resume(&["--host-workers", "R:ar=running", "--format", "json"]);
    assert_eq!(c_ro, 0, "{out_ro}\n{err_ro}");
    let j_ro = parse_json(&out_ro).unwrap();
    assert_eq!(json_str(&j_ro, "status"), "RESUME_OK", "{out_ro}");
    assert_eq!(json_str(&j_ro, "active_specs"), "R=none", "{out_ro}");
    assert_eq!(json_str(&j_ro, "active_reads"), "R=src/a.rs", "{out_ro}");
    let (c_wro, out_wro, err_wro) = h_ro.b3(&[
        "guard",
        "check-wave",
        "--repo-root",
        &wr_ro,
        "--partition",
        "--wave-specs",
        "B=src/a.rs;C=src/c.rs",
        "--active-specs",
        &json_str(&j_ro, "active_specs"),
        "--active-reads",
        &json_str(&j_ro, "active_reads"),
    ]);
    assert_eq!(c_wro, 0, "{out_wro}\n{err_wro}");
    assert!(out_wro.contains("admitted_tasks=C\n"), "{out_wro}");
}

#[test]
fn s30_resume_packet_f06_f07_claim_isolation_and_unexpected_dirty() {
    // F06: Unaffected research units continue while unrelated claims are WITHHELD/DISPUTED,
    // without weakening non-claim evidence gates or research/release governance gates.
    let h = RunHarness::new("ri-s30-f06", "research-ship");
    let base_sha = h.head_sha();
    let s1_head = h.commit_file("sources/s1.md", "Source 1\n", "add s1");
    h.write_manifest("s1", "sources/s1.md");
    let wr = h.repo_str();

    h.write_plan(
        r#"# F06 Claim Isolation Plan
- plan_id: test-plan
- version: 1

## Units
### U001
- depends_on: []
- claims: C001
- required_sources: S001
- owned_files: docs/u1.md
- acceptance_criteria:
  - AC1: c1 claim
- verification: echo ok

### U002
- depends_on: [U001@G]
- claims: C002
- required_sources: S001
- owned_files: docs/u2.md
- acceptance_criteria:
  - AC1: c2 depends on U001
- verification: echo ok

### U003
- depends_on: []
- claims: C003
- required_sources: S001
- owned_files: docs/u3.md
- acceptance_criteria:
  - AC1: c3 unaffected
- verification: echo ok
"#,
    );

    let ev_with_status = |c1_status: &str| {
        format!(
            r#"# Evidence Index
## Sources
| source_id | exact_ref_and_edition | local_path | manifest_ref | freshness_conditions |
| --- | --- | --- | --- | --- |
| S001 | Local S1 | sources/s1.md | evidence/s1.manifest | sha256 |

## Claims
| claim_id | unit | class | source_id_and_location | depends_on_claims | conditions | dispute_status | uncertainty |
| --- | --- | --- | --- | --- | --- | --- | --- |
| C001 | U001 | primary | S001 §1 | [] | cond1 | {c1_status} | high |
| C002 | U002 | primary | S001 §2 | [C001] | cond2 | AGREED | low |
| C003 | U003 | primary | S001 §3 | [] | cond3 | AGREED | low |
"#
        )
    };

    let mut fp3 = String::new();
    for status in ["WITHHELD", "DISPUTED"] {
        h.write_evidence_index(&ev_with_status(status));
        let fp1 = h.plan_fp_for(
            &h.plan_path(),
            Some(&h.run_dir.join("evidence-index.md")),
            "U001",
        );
        let fp2 = h.plan_fp_for(
            &h.plan_path(),
            Some(&h.run_dir.join("evidence-index.md")),
            "U002",
        );
        fp3 = h.plan_fp_for(
            &h.plan_path(),
            Some(&h.run_dir.join("evidence-index.md")),
            "U003",
        );
        h.write_progress(&format!(
            "{header}| U001 | pending | C | SHARED_DISJOINT_WRITES | {wr} | {s1_head} | docs/u1.md | none | none | pending | pending | {fp1} | evidence/s1.manifest | none | none | none |\n| U002 | pending | C | SHARED_DISJOINT_WRITES | {wr} | {s1_head} | docs/u2.md | none | none | pending | pending | {fp2} | evidence/s1.manifest | none | none | none |\n| U003 | pending | C | SHARED_DISJOINT_WRITES | {wr} | {s1_head} | docs/u3.md | none | none | pending | pending | {fp3} | evidence/s1.manifest | none | none | none |\n",
            header = h.research_progress_header(&base_sha, "1"),
        ));

        let (c_res, out_res, err_res) = h.run_resume(&["--format", "json"]);
        assert_eq!(c_res, 2, "{status}:\n{out_res}\n{err_res}");
        let j_res = parse_json(&out_res).unwrap();
        assert_eq!(json_str(&j_res, "status"), "RESUME_ATTENTION", "{out_res}");
        assert_eq!(
            json_str(&j_res, "next_action"),
            "check_wave_dispatch",
            "{out_res}"
        );
        assert_eq!(
            json_str_array(&j_res, "eligible"),
            vec!["U003"],
            "{out_res}"
        );
        let blk = j_res
            .get("blockers")
            .and_then(|b| b.get("blocked_tasks"))
            .and_then(JsonValue::as_array)
            .unwrap();
        assert!(
            blk.iter().any(|b| {
                json_str(b, "id") == "U001" && json_str(b, "reason") == "CLAIM_DISPUTED_OR_WITHHELD"
            }),
            "{out_res}"
        );
        assert!(
            json_str_array(&j_res, "evidence_attention")
                .iter()
                .any(|s| s.starts_with(&format!("unproven:U001:claim:C001:{status}:"))),
            "{out_res}"
        );
    }

    // Non-claim unproven evidence (e.g., INCOMPLETE review ledger) still gates dispatch ahead of U003.
    let ledger_p = h.run_dir.join("review-loop/ledger.md");
    let ledger_s = ledger_p.to_string_lossy().into_owned();
    let (c_led, o_led, e_led) = h.b3(&[
        "guard",
        "review-ledger",
        "--repo-root",
        &wr,
        "--action",
        "init",
        "--ledger-path",
        &ledger_s,
        "--base-sha",
        &base_sha,
    ]);
    assert_eq!(c_led, 0, "{o_led}\n{e_led}");
    let (c_non_claim, out_nc, err_nc) = h.run_resume(&["--format", "json"]);
    assert_eq!(c_non_claim, 2, "{out_nc}\n{err_nc}");
    let j_nc = parse_json(&out_nc).unwrap();
    assert_eq!(json_str(&j_nc, "status"), "RESUME_ATTENTION", "{out_nc}");
    assert_eq!(
        json_str(&j_nc, "next_action"),
        "reconcile_evidence",
        "{out_nc}"
    );
    std::fs::remove_file(&ledger_p).unwrap();
    let _ = std::fs::remove_file(h.run_dir.join("review-loop/active-ledger"));

    // Once unaffected U003 completes, residual disputed claim transitions to reconcile_evidence
    // and research/release gates remain blocked.
    let c_u3 = h.commit_file("docs/u3.md", "U3 verified\n", "U003");
    let (vc3, vo3, ve3) = h.verify_task(&h.repo, "U003", "echo ok", "docs/u3.md");
    assert_eq!(vc3, 0, "{vo3}\n{ve3}");
    let fp1 = h.plan_fp_for(
        &h.plan_path(),
        Some(&h.run_dir.join("evidence-index.md")),
        "U001",
    );
    let fp2 = h.plan_fp_for(
        &h.plan_path(),
        Some(&h.run_dir.join("evidence-index.md")),
        "U002",
    );
    h.write_progress(&format!(
        "{header}| U001 | pending | C | SHARED_DISJOINT_WRITES | {wr} | {s1_head} | docs/u1.md | none | none | pending | pending | {fp1} | evidence/s1.manifest | none | none | none |\n| U002 | pending | C | SHARED_DISJOINT_WRITES | {wr} | {s1_head} | docs/u2.md | none | none | pending | pending | {fp2} | evidence/s1.manifest | none | none | none |\n| U003 | completed | G | SHARED_DISJOINT_WRITES | {wr} | {s1_head} | docs/u3.md | {c_u3} | {r3} | PASS | integrated | {fp3} | evidence/s1.manifest | none | none | none |\n",
        header = h.research_progress_header(&base_sha, "1"),
        r3 = h.receipt_path("U003"),
    ));
    let (c_done3, out_done3, err_done3) = h.run_resume(&["--format", "json"]);
    assert_eq!(c_done3, 2, "{out_done3}\n{err_done3}");
    let j_done3 = parse_json(&out_done3).unwrap();
    assert_eq!(
        json_str(&j_done3, "status"),
        "RESUME_ATTENTION",
        "{out_done3}"
    );
    assert_eq!(
        json_str(&j_done3, "next_action"),
        "reconcile_evidence",
        "{out_done3}"
    );
    assert!(
        json_str_array(&j_done3, "eligible").is_empty(),
        "{out_done3}"
    );
    assert_eq!(
        json_str_array(j_done3.get("completed").unwrap(), "completed_ids"),
        vec!["U003"],
        "{out_done3}"
    );
    let (c_rc, j_rc, raw_rc) = h.run_check_json(&[]);
    assert_eq!(c_rc, 0, "{raw_rc}");
    let gov = j_rc.get("governance").unwrap();
    assert_eq!(
        json_str(gov, "research"),
        "DISPUTED_OR_WITHHELD",
        "{raw_rc}"
    );
    assert_eq!(json_str(gov, "release"), "NOT_READY", "{raw_rc}");

    // F07: Unexpected primary-WT dirty files (including protected paths) on an ActiveOwned
    // primary worktree produce RESUME_ATTENTION + resolve_blockers, matching check-wave safety.
    let h_f07 = RunHarness::new("ri-s30-f07", "ship");
    write_lf(&h_f07.repo.join(".gitignore"), ".b3/\n");
    git_in(&h_f07.repo, &["add", ".gitignore"]);
    git_in(&h_f07.repo, &["commit", "-qm", "ignore .b3"]);
    let base_f07 = h_f07.head_sha();
    let f07_plan = "\
# F07 Dirty Alignment Plan
- plan_id: test-plan
- version: 1

## Original requirements
- REQ1: Align resume status and next_action with unexpected dirty safety

## Invariants
- INV1: Do not advise check_wave_dispatch when check-wave fails on dirty state

## Tasks
### A
- depends_on: []
- scope: src/a.rs
- reqs: REQ1
- acceptance_criteria:
  - AC1: a
- verification: echo ok_a

### B
- depends_on: []
- scope: src/b.rs
- reqs: REQ1
- acceptance_criteria:
  - AC1: b
- verification: echo ok_b
";
    h_f07.write_plan(f07_plan);
    let ffp_a = h_f07.task_fp("A");
    let ffp_b = h_f07.task_fp("B");
    let wr_f07 = h_f07.repo_str();
    assert_eq!(
        h_f07
            .dispatch_record(
                "A",
                "aa",
                "1",
                &ffp_a,
                "SHARED_DISJOINT_WRITES",
                &h_f07.repo,
                "src/a.rs",
                "",
            )
            .0,
        0
    );
    h_f07.write_progress(&format!(
        "{header}| A | in_progress | execution | SHARED_DISJOINT_WRITES | {wr_f07} | {base_f07} | src/a.rs | none | pending | pending | pending | {ffp_a} | none | aa | 1 | {ffp_a} |\n| B | pending | execution | SHARED_DISJOINT_WRITES | {wr_f07} | {base_f07} | src/b.rs | none | pending | pending | pending | {ffp_b} | none | none | none | none |\n",
        header = h_f07.progress_header(&base_f07, "1"),
    ));

    // Clean primary WT (or only active worker's scoped write) -> RESUME_OK + check_wave_dispatch.
    write_lf(&h_f07.repo.join("src/a.rs"), "pub fn a() {}\n");
    let (c_ok7, out_ok7, err_ok7) =
        h_f07.run_resume(&["--host-workers", "A:aa=running", "--format", "json"]);
    assert_eq!(c_ok7, 0, "{out_ok7}\n{err_ok7}");
    let j_ok7 = parse_json(&out_ok7).unwrap();
    assert_eq!(json_str(&j_ok7, "status"), "RESUME_OK", "{out_ok7}");
    assert_eq!(
        json_str(&j_ok7, "next_action"),
        "check_wave_dispatch",
        "{out_ok7}"
    );

    // Unexpected non-scoped dirty file in ActiveOwned primary WT -> RESUME_ATTENTION + resolve_blockers.
    write_lf(&h_f07.repo.join("src/stray.rs"), "pub fn stray() {}\n");
    let (c_stray, out_stray, err_stray) =
        h_f07.run_resume(&["--host-workers", "A:aa=running", "--format", "json"]);
    assert_eq!(c_stray, 2, "{out_stray}\n{err_stray}");
    let j_stray = parse_json(&out_stray).unwrap();
    assert_eq!(
        json_str(&j_stray, "status"),
        "RESUME_ATTENTION",
        "{out_stray}"
    );
    assert_eq!(
        json_str(&j_stray, "next_action"),
        "resolve_blockers",
        "{out_stray}"
    );
    let (c_wstray, out_wstray, err_wstray) = h_f07.b3(&[
        "guard",
        "check-wave",
        "--repo-root",
        &wr_f07,
        "--partition",
        "--wave-specs",
        "B=src/b.rs",
        "--active-specs",
        &json_str(&j_stray, "active_specs"),
        "--check-dirty-scope",
    ]);
    assert_eq!(c_wstray, 2, "{out_wstray}\n{err_wstray}");
    assert!(
        format!("{out_wstray}\n{err_wstray}")
            .contains("WAVE_BASE_MISMATCH: unexpected_dirty(src/stray.rs)"),
        "{out_wstray}\n{err_wstray}"
    );
    std::fs::remove_file(h_f07.repo.join("src/stray.rs")).unwrap();

    // Protected path dirty in ActiveOwned primary WT -> RESUME_ATTENTION + resolve_blockers.
    write_lf(&h_f07.repo.join(".gitmodules"), "");
    let (c_prot, out_prot, err_prot) =
        h_f07.run_resume(&["--host-workers", "A:aa=running", "--format", "json"]);
    assert_eq!(c_prot, 2, "{out_prot}\n{err_prot}");
    let j_prot = parse_json(&out_prot).unwrap();
    assert_eq!(
        json_str(&j_prot, "status"),
        "RESUME_ATTENTION",
        "{out_prot}"
    );
    assert_eq!(
        json_str(&j_prot, "next_action"),
        "resolve_blockers",
        "{out_prot}"
    );
    let (c_wprot, out_wprot, err_wprot) = h_f07.b3(&[
        "guard",
        "check-wave",
        "--repo-root",
        &wr_f07,
        "--partition",
        "--wave-specs",
        "B=src/b.rs",
        "--active-specs",
        &json_str(&j_prot, "active_specs"),
        "--check-dirty-scope",
    ]);
    assert_eq!(c_wprot, 2, "{out_wprot}\n{err_wprot}");
    assert!(
        format!("{out_wprot}\n{err_wprot}")
            .contains("WAVE_BASE_MISMATCH: unexpected_dirty(.gitmodules)"),
        "{out_wprot}\n{err_wprot}"
    );
}

#[test]
fn s31_precommit_shared_wt_commit_barrier_blocks_while_peer_active() {
    let h = RunHarness::new("ri-s31-shared-barrier", "ship");
    let base = h.commit_file("src/a.rs", "pub fn a() {}\n", "init a");
    let _ = h.commit_file("src/b.rs", "pub fn b() {}\n", "init b");

    let ffp_a = "1111111111111111111111111111111111111111111111111111111111111111";
    assert_eq!(
        h.dispatch_record(
            "A",
            "aa",
            "1",
            ffp_a,
            "SHARED_DISJOINT_WRITES",
            &h.repo,
            "src/a.rs",
            "",
        )
        .0,
        0
    );
    let wr = h.repo_str();
    h.write_progress(&format!(
        "{header}| A | in_progress | execution | SHARED_DISJOINT_WRITES | {wr} | {base} | src/a.rs | none | pending | pending | pending | {ffp_a} | none | aa | 1 | {ffp_a} |\n",
        header = h.progress_header(&base, "1"),
    ));

    // Stage an unrelated disjoint file src/b.rs while SHARED_DISJOINT_WRITES worker A is active.
    write_lf(&h.repo.join("src/b.rs"), "pub fn b() { /* edit */ }\n");
    let st = std::process::Command::new("git")
        .args(["add", "src/b.rs"])
        .current_dir(&h.repo)
        .status()
        .unwrap();
    assert!(st.success());

    let (c_blk, out_blk, err_blk) = h.b3(&[
        "guard",
        "precommit",
        "--repo-root",
        &wr,
        "--allowed-paths",
        "src/b.rs",
    ]);
    assert_eq!(
        c_blk, 1,
        "expected precommit barrier block: {out_blk}\n{err_blk}"
    );
    let combined = format!("{out_blk}\n{err_blk}");
    assert!(
        combined.contains("PRECOMMIT_FAIL: shared-WT commit barrier active")
            && combined.contains("A:aa")
            && combined.contains("only after the host confirms the worker has actually terminated")
            && combined.contains("--task-id <task-id> --agent-id <agent-id> --host-confirmed"),
        "{combined}"
    );

    // Attempting new-run or adopt-run (--set-current) while active dispatches remain must fail closed.
    let (c_nr, out_nr, err_nr) = h.b3(&[
        "guard",
        "new-run",
        "--repo-root",
        &wr,
        "--slug",
        "hijack",
        "--namespace",
        "ship",
    ]);
    assert_eq!(
        c_nr, 1,
        "new-run must refuse replacement: {out_nr}\n{err_nr}"
    );
    let nr_comb = format!("{out_nr}\n{err_nr}");
    assert!(
        nr_comb.contains("NEW_RUN_FAIL: cannot replace current run")
            && nr_comb.contains("A:aa")
            && nr_comb.contains("only after the host confirms the worker has actually terminated")
            && nr_comb.contains("--task-id <task-id> --agent-id <agent-id> --host-confirmed"),
        "{nr_comb}"
    );

    let alt_id = "20261204-0000-other-run";
    fs::create_dir_all(h.run_dir.parent().unwrap().join(alt_id)).unwrap();
    let (c_ar, out_ar, err_ar) = h.b3(&[
        "guard",
        "resolve-run",
        "--repo-root",
        &wr,
        "--run-id",
        alt_id,
        "--namespace",
        "ship",
        "--set-current",
    ]);
    assert_eq!(
        c_ar, 1,
        "adopt-run must refuse replacement: {out_ar}\n{err_ar}"
    );
    let ar_comb = format!("{out_ar}\n{err_ar}");
    assert!(
        ar_comb.contains("RESOLVE_FAIL: cannot replace current run") && ar_comb.contains("A:aa"),
        "{ar_comb}"
    );

    // Peer linked worktree is NOT false-blocked by A targeting primary WT.
    let wt2 = h.tmp.path.join("wt2");
    let wt2_s = wt2.to_string_lossy().into_owned();
    let _ = git_in(&h.repo, &["worktree", "add", "-b", "wt2-branch", &wt2_s]);
    write_lf(&wt2.join("src/b.rs"), "pub fn b() { /* wt2 edit */ }\n");
    let _ = git_in(&wt2, &["add", "src/b.rs"]);
    let (c_wt2_ok, out_wt2_ok, err_wt2_ok) = h.b3(&[
        "guard",
        "precommit",
        "--repo-root",
        &wt2_s,
        "--allowed-paths",
        "src/b.rs",
    ]);
    assert_eq!(
        c_wt2_ok, 0,
        "unrelated linked WT must not be false-blocked: {out_wt2_ok}\n{err_wt2_ok}"
    );

    // An active SHARED_DISJOINT_WRITES worker targeting wt2 (recorded in primary run) DOES block wt2.
    assert_eq!(
        h.dispatch_record(
            "B",
            "bb",
            "1",
            ffp_a,
            "SHARED_DISJOINT_WRITES",
            &wt2,
            "src/a.rs",
            "",
        )
        .0,
        0
    );
    let (c_wt2_blk, out_wt2_blk, err_wt2_blk) = h.b3(&[
        "guard",
        "precommit",
        "--repo-root",
        &wt2_s,
        "--allowed-paths",
        "src/b.rs",
    ]);
    assert_eq!(
        c_wt2_blk, 1,
        "linked WT targeting worker must block linked WT precommit: {out_wt2_blk}\n{err_wt2_blk}"
    );
    let combined_wt2 = format!("{out_wt2_blk}\n{err_wt2_blk}");
    assert!(
        combined_wt2.contains("PRECOMMIT_FAIL: shared-WT commit barrier active")
            && combined_wt2.contains("B:bb"),
        "{combined_wt2}"
    );
    assert_eq!(h.dispatch_exit("B", "bb", true, "completed").0, 0);

    // Once active shared worker exits, precommit succeeds.
    assert_eq!(h.dispatch_exit("A", "aa", true, "completed").0, 0);
    let (c_ok, out_ok, err_ok) = h.b3(&[
        "guard",
        "precommit",
        "--repo-root",
        &wr,
        "--allowed-paths",
        "src/b.rs",
    ]);
    assert_eq!(
        c_ok, 0,
        "expected precommit pass after exit: {out_ok}\n{err_ok}"
    );

    // Corrupt/empty current/<wt_key> pointer fails closed rather than silently bypassing barrier.
    let current_dir = h
        .run_dir
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("current");
    let ptr_file = fs::read_dir(&current_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .find(|p| p.is_file())
        .expect("expected active current pointer file");
    let saved_ptr = fs::read_to_string(&ptr_file).unwrap();
    write_lf(&ptr_file, "");
    let (c_corrupt, out_corrupt, err_corrupt) = h.b3(&[
        "guard",
        "precommit",
        "--repo-root",
        &wr,
        "--allowed-paths",
        "src/b.rs",
    ]);
    assert_eq!(
        c_corrupt, 1,
        "corrupt current pointer must fail closed: {out_corrupt}\n{err_corrupt}"
    );
    assert!(
        format!("{out_corrupt}\n{err_corrupt}").contains("PRECOMMIT_FAIL:"),
        "{out_corrupt}\n{err_corrupt}"
    );
    // Live current pointer referencing a missing run directory must fail closed.
    write_lf(
        &ptr_file,
        &format!("20261204-9999-missing\nworktree_root={wr}\n"),
    );
    let (c_miss, out_miss, err_miss) = h.b3(&[
        "guard",
        "precommit",
        "--repo-root",
        &wr,
        "--allowed-paths",
        "src/b.rs",
    ]);
    assert_eq!(
        c_miss, 1,
        "missing run directory referenced by live current pointer must fail closed: {out_miss}\n{err_miss}"
    );
    assert!(
        format!("{out_miss}\n{err_miss}")
            .contains("PRECOMMIT_FAIL: missing or unsafe run directory '20261204-9999-missing'"),
        "{out_miss}\n{err_miss}"
    );
    write_lf(&ptr_file, &saved_ptr);

    // Unset HOME/USERPROFILE/B3_STATE_DIR fails closed rather than silently bypassing barrier (F01).
    let (c_nohome, out_nohome, err_nohome) = run_b3_env(
        &[
            "guard",
            "precommit",
            "--repo-root",
            &wr,
            "--allowed-paths",
            "src/b.rs",
        ],
        Some(&h.repo),
        &[],
        &["B3_STATE_DIR", "HOME", "USERPROFILE"],
    );
    assert_ne!(
        c_nohome, 0,
        "unset HOME/USERPROFILE/B3_STATE_DIR must fail closed: {out_nohome}\n{err_nohome}"
    );
    assert!(
        format!("{out_nohome}\n{err_nohome}").contains("STATE_CONFIG_INVALID"),
        "{out_nohome}\n{err_nohome}"
    );

    // Spoofed GIT_DIR targeting another repository fails closed (F02).
    let decoy_repo = h.tmp.path.join("decoy-repo");
    clone_seeded_git_repo(&decoy_repo);
    let decoy_git = decoy_repo.join(".git").to_string_lossy().into_owned();
    let sd_str = h.state_dir.to_string_lossy().into_owned();
    let (c_gitdir, out_gitdir, err_gitdir) = run_b3_env(
        &[
            "guard",
            "precommit",
            "--repo-root",
            &wr,
            "--allowed-paths",
            "src/b.rs",
        ],
        Some(&h.repo),
        &[("B3_STATE_DIR", &sd_str), ("GIT_DIR", &decoy_git)],
        &[],
    );
    assert_eq!(
        c_gitdir, 1,
        "spoofed GIT_DIR must fail closed: {out_gitdir}\n{err_gitdir}"
    );
    assert!(
        format!("{out_gitdir}\n{err_gitdir}").contains(
            "PRECOMMIT_FAIL: GIT_DIR/GIT_WORK_TREE/GIT_COMMON_DIR does not match repo_root"
        ),
        "{out_gitdir}\n{err_gitdir}"
    );

    // Spoofed GIT_WORK_TREE targeting another directory fails closed (F03 / SEC-01).
    let decoy_wt = decoy_repo.to_string_lossy().into_owned();
    let (c_wt_env, out_wt_env, err_wt_env) = run_b3_env(
        &[
            "guard",
            "precommit",
            "--repo-root",
            &wr,
            "--allowed-paths",
            "src/b.rs",
        ],
        Some(&h.repo),
        &[("B3_STATE_DIR", &sd_str), ("GIT_WORK_TREE", &decoy_wt)],
        &[],
    );
    assert_eq!(
        c_wt_env, 1,
        "spoofed GIT_WORK_TREE must fail closed: {out_wt_env}\n{err_wt_env}"
    );
    assert!(
        format!("{out_wt_env}\n{err_wt_env}").contains(
            "PRECOMMIT_FAIL: GIT_DIR/GIT_WORK_TREE/GIT_COMMON_DIR does not match repo_root"
        ),
        "{out_wt_env}\n{err_wt_env}"
    );

    // Sibling worktree GIT_DIR sharing the same common dir fails closed on primary WT (F03 / SEC-01).
    let (_, wt2_gitdir_dir) = b3::git::resolve_verified_git_dirs_pure_fs(&wt2)
        .map(|(gd, _)| ((), gd))
        .expect("wt2 gitdir");
    let wt2_gitdir = wt2_gitdir_dir.to_string_lossy().into_owned();
    let (c_sib, out_sib, err_sib) = run_b3_env(
        &[
            "guard",
            "precommit",
            "--repo-root",
            &wr,
            "--allowed-paths",
            "src/b.rs",
        ],
        Some(&h.repo),
        &[("B3_STATE_DIR", &sd_str), ("GIT_DIR", &wt2_gitdir)],
        &[],
    );
    assert_eq!(
        c_sib, 1,
        "sibling-WT GIT_DIR must fail closed on primary WT: {out_sib}\n{err_sib}"
    );
    assert!(
        format!("{out_sib}\n{err_sib}").contains(
            "PRECOMMIT_FAIL: GIT_DIR/GIT_WORK_TREE/GIT_COMMON_DIR does not match repo_root"
        ),
        "{out_sib}\n{err_sib}"
    );

    // Valid linked-WT GIT_DIR + GIT_INDEX_FILE inside wt2 git_dir succeeds (F04).
    let wt2_index = wt2_gitdir_dir.join("index").to_string_lossy().into_owned();
    let (c_wt2_valid, out_wt2_valid, err_wt2_valid) = run_b3_env(
        &[
            "guard",
            "precommit",
            "--repo-root",
            &wt2_s,
            "--allowed-paths",
            "src/b.rs",
        ],
        Some(&wt2),
        &[
            ("B3_STATE_DIR", &sd_str),
            ("GIT_DIR", &wt2_gitdir),
            ("GIT_INDEX_FILE", &wt2_index),
        ],
        &[],
    );
    assert_eq!(
        c_wt2_valid, 0,
        "valid linked-WT GIT_DIR + GIT_INDEX_FILE must pass: {out_wt2_valid}\n{err_wt2_valid}"
    );

    // Invalid GIT_INDEX_FILE outside verified git_dir fails closed (SEC-02 / F04).
    let decoy_index = decoy_repo
        .join(".git")
        .join("index")
        .to_string_lossy()
        .into_owned();
    let (c_bad_idx, out_bad_idx, err_bad_idx) = run_b3_env(
        &[
            "guard",
            "precommit",
            "--repo-root",
            &wt2_s,
            "--allowed-paths",
            "src/b.rs",
        ],
        Some(&wt2),
        &[("B3_STATE_DIR", &sd_str), ("GIT_INDEX_FILE", &decoy_index)],
        &[],
    );
    assert_eq!(
        c_bad_idx, 1,
        "decoy GIT_INDEX_FILE must fail closed: {out_bad_idx}\n{err_bad_idx}"
    );
    assert!(
        format!("{out_bad_idx}\n{err_bad_idx}").contains(
            "PRECOMMIT_FAIL: GIT_INDEX_FILE must reside directly inside verified git_dir"
        ),
        "{out_bad_idx}\n{err_bad_idx}"
    );

    // Primary WT rejects sibling-WT GIT_INDEX_FILE under .git/worktrees/ (SEC-02c / F02).
    let (c_sib_idx, out_sib_idx, err_sib_idx) = run_b3_env(
        &[
            "guard",
            "precommit",
            "--repo-root",
            &wr,
            "--allowed-paths",
            "src/b.rs",
        ],
        Some(&h.repo),
        &[("B3_STATE_DIR", &sd_str), ("GIT_INDEX_FILE", &wt2_index)],
        &[],
    );
    assert_eq!(c_sib_idx, 1, "{out_sib_idx}\n{err_sib_idx}");
    assert!(
        format!("{out_sib_idx}\n{err_sib_idx}").contains(
            "PRECOMMIT_FAIL: GIT_INDEX_FILE must reside directly inside verified git_dir"
        ),
        "{out_sib_idx}\n{err_sib_idx}"
    );

    // GIT_INDEX_FILE with '..' segment fails closed (SEC-02a / F01).
    let (c_dot_idx, out_dot_idx, err_dot_idx) = run_b3_env(
        &[
            "guard",
            "precommit",
            "--repo-root",
            &wr,
            "--allowed-paths",
            "src/b.rs",
        ],
        Some(&h.repo),
        &[
            ("B3_STATE_DIR", &sd_str),
            ("GIT_INDEX_FILE", ".git/../.git/index"),
        ],
        &[],
    );
    assert_eq!(c_dot_idx, 1, "{out_dot_idx}\n{err_dot_idx}");
    assert!(
        format!("{out_dot_idx}\n{err_dot_idx}")
            .contains("PRECOMMIT_FAIL: GIT_INDEX_FILE must not contain '..' segments"),
        "{out_dot_idx}\n{err_dot_idx}"
    );

    // GIT_INDEX_FILE with leading whitespace fails closed (SEC-02b).
    let (c_ws_idx, out_ws_idx, err_ws_idx) = run_b3_env(
        &[
            "guard",
            "precommit",
            "--repo-root",
            &wr,
            "--allowed-paths",
            "src/b.rs",
        ],
        Some(&h.repo),
        &[("B3_STATE_DIR", &sd_str), ("GIT_INDEX_FILE", " .git/index")],
        &[],
    );
    assert_eq!(c_ws_idx, 1, "{out_ws_idx}\n{err_ws_idx}");
    assert!(
        format!("{out_ws_idx}\n{err_ws_idx}").contains("PRECOMMIT_FAIL: invalid GIT_INDEX_FILE"),
        "{out_ws_idx}\n{err_ws_idx}"
    );

    // GIT_OBJECT_DIRECTORY and GIT_COMMON_DIR mismatch fail closed (TST-01 / F03).
    let (c_obj, out_obj, err_obj) = run_b3_env(
        &[
            "guard",
            "precommit",
            "--repo-root",
            &wr,
            "--allowed-paths",
            "src/b.rs",
        ],
        Some(&h.repo),
        &[
            ("B3_STATE_DIR", &sd_str),
            ("GIT_OBJECT_DIRECTORY", &decoy_git),
        ],
        &[],
    );
    assert_eq!(c_obj, 1, "{out_obj}\n{err_obj}");
    assert!(
        format!("{out_obj}\n{err_obj}").contains(
            "PRECOMMIT_FAIL: unsupported GIT_OBJECT_DIRECTORY/GIT_ALTERNATE_OBJECT_DIRECTORIES override"
        ),
        "{out_obj}\n{err_obj}"
    );

    let (c_cd, out_cd, err_cd) = run_b3_env(
        &[
            "guard",
            "precommit",
            "--repo-root",
            &wr,
            "--allowed-paths",
            "src/b.rs",
        ],
        Some(&h.repo),
        &[("B3_STATE_DIR", &sd_str), ("GIT_COMMON_DIR", &decoy_git)],
        &[],
    );
    assert_eq!(c_cd, 1, "{out_cd}\n{err_cd}");
    assert!(
        format!("{out_cd}\n{err_cd}").contains(
            "PRECOMMIT_FAIL: GIT_DIR/GIT_WORK_TREE/GIT_COMMON_DIR does not match repo_root"
        ),
        "{out_cd}\n{err_cd}"
    );
}

#[test]
fn s32_continuous_dispatch_unlocks_bcd_while_e_active_and_caps_slots() {
    // Part A: A and E run concurrently; A completes & verifies while E remains active;
    // B, C, D become eligible immediately and check-wave admits up to available capacity.
    let plan_bcd = "# Continuous Unlock Plan\n- plan_id: test-plan\n- version: 1\n\n## Original requirements\n- REQ1: Continuous dispatch without wave barriers\n\n## Invariants\n- INV1: Disjoint ownership and bounded capacity\n\n## Tasks\n### A\n- depends_on: []\n- scope: src/a.rs\n- reqs: REQ1\n- acceptance_criteria:\n  - AC1: a\n- verification: echo ok\n\n### B\n- depends_on: [A@integrated]\n- scope: src/b.rs\n- reqs: REQ1\n- acceptance_criteria:\n  - AC1: b\n- verification: echo ok\n\n### C\n- depends_on: [A@integrated]\n- scope: src/c.rs\n- reqs: REQ1\n- acceptance_criteria:\n  - AC1: c\n- verification: echo ok\n\n### D\n- depends_on: [A@integrated]\n- scope: src/d.rs\n- reqs: REQ1\n- acceptance_criteria:\n  - AC1: d\n- verification: echo ok\n\n### E\n- depends_on: []\n- scope: src/e.rs\n- reqs: REQ1\n- acceptance_criteria:\n  - AC1: e\n- verification: echo ok\n";
    let h = RunHarness::new("ri-s32-unlock", "ship");
    write_lf(&h.repo.join(".gitignore"), ".b3/\n");
    git_in(&h.repo, &["add", ".gitignore"]);
    git_in(&h.repo, &["commit", "-qm", "ignore .b3"]);
    let base = h.head_sha();
    h.write_plan(plan_bcd);
    let fpa = h.task_fp("A");
    let fpb = h.task_fp("B");
    let fpc = h.task_fp("C");
    let fpd = h.task_fp("D");
    let fpe = h.task_fp("E");

    // E stays active in an isolated worktree while A completes cleanly.
    let wt_e = h.add_worktree("wt-e", "worker-e");
    assert_eq!(
        h.dispatch_record(
            "E",
            "ee",
            "1",
            &fpe,
            "ISOLATED_WRITES",
            &wt_e,
            "src/e.rs",
            ""
        )
        .0,
        0
    );
    let sha_a = h.commit_file("src/a.rs", "pub fn a() {}\n", "A");
    assert_eq!(h.verify_task(&h.repo, "A", "echo ok", "src/a.rs").0, 0);
    let wr = h.repo_str();
    let wt_e_s = wt_e.to_string_lossy().into_owned();
    h.write_progress(&format!(
        "{header}| A | completed | execution | SEQUENTIAL | {wr} | {base} | src/a.rs | {sha_a} | evidence/A.verify | PASS | integrated | {fpa} | none | aa | 1 | {fpa} |\n\
| B | pending | execution | SHARED_DISJOINT_WRITES | {wr} | {base} | src/b.rs | none | pending | pending | pending | {fpb} | none | none | none | none |\n\
| C | pending | execution | SHARED_DISJOINT_WRITES | {wr} | {base} | src/c.rs | none | pending | pending | pending | {fpc} | none | none | none | none |\n\
| D | pending | execution | SHARED_DISJOINT_WRITES | {wr} | {base} | src/d.rs | none | pending | pending | pending | {fpd} | none | none | none | none |\n\
| E | in_progress | execution | ISOLATED_WRITES | {wt_e_s} | {base} | src/e.rs | none | pending | pending | pending | {fpe} | none | ee | 1 | {fpe} |\n",
        header = h.progress_header(&base, "1"),
    ));

    let (c_res, out_res, err_res) =
        h.run_resume(&["--host-workers", "E:ee=running", "--format", "json"]);
    assert_eq!(c_res, 0, "{out_res}\n{err_res}");
    let j_res = parse_json(&out_res).unwrap();
    assert_eq!(json_str(&j_res, "status"), "RESUME_OK", "{out_res}");
    assert_eq!(
        json_str(&j_res, "next_action"),
        "check_wave_dispatch",
        "{out_res}"
    );
    let elig = json_str_array(&j_res, "eligible");
    assert_eq!(
        elig,
        vec!["B", "C", "D"],
        "B/C/D must unlock immediately while E is active: {out_res}"
    );

    // Capacity limit 2 with 1 active worker (E) admits 1 ready candidate (B) and defers C, D.
    let (c_wave, out_wave, err_wave) = h.b3(&[
        "guard",
        "check-wave",
        "--repo-root",
        &wr,
        "--partition",
        "--max-concurrency",
        "2",
        "--active-specs",
        &json_str(&j_res, "active_specs"),
        "--wave-specs",
        "B=src/b.rs;C=src/c.rs;D=src/d.rs",
    ]);
    assert_eq!(c_wave, 0, "{out_wave}\n{err_wave}");
    assert!(
        out_wave.contains("admitted_tasks=B") && out_wave.contains("deferred_tasks=C,D"),
        "expected capacity-limited admission B + defer C,D: {out_wave}"
    );

    // Part B: Blocked A leaves dependent B, C blocked while independent D, E remain eligible.
    let plan_fail = "# Failure Isolation Plan\n- plan_id: test-plan\n- version: 1\n\n## Original requirements\n- REQ1: Isolate failure closure\n\n## Invariants\n- INV1: Do not stall independent ready work\n\n## Tasks\n### A\n- depends_on: []\n- scope: src/a.rs\n- reqs: REQ1\n- acceptance_criteria:\n  - AC1: a\n- verification: echo ok\n\n### B\n- depends_on: [A@integrated]\n- scope: src/b.rs\n- reqs: REQ1\n- acceptance_criteria:\n  - AC1: b\n- verification: echo ok\n\n### C\n- depends_on: [A@integrated]\n- scope: src/c.rs\n- reqs: REQ1\n- acceptance_criteria:\n  - AC1: c\n- verification: echo ok\n\n### D\n- depends_on: []\n- scope: src/d.rs\n- reqs: REQ1\n- acceptance_criteria:\n  - AC1: d\n- verification: echo ok\n\n### E\n- depends_on: []\n- scope: src/e.rs\n- reqs: REQ1\n- acceptance_criteria:\n  - AC1: e\n- verification: echo ok\n";
    let hf = RunHarness::new("ri-s32-failiso", "ship");
    let bf = hf.head_sha();
    hf.write_plan(plan_fail);
    let fa = hf.task_fp("A");
    let fb = hf.task_fp("B");
    let fc = hf.task_fp("C");
    let fd = hf.task_fp("D");
    let fe = hf.task_fp("E");
    let wrf = hf.repo_str();
    hf.write_progress(&format!(
        "{header}| A | blocked | execution | SEQUENTIAL | {wrf} | {bf} | src/a.rs | none | pending | pending | pending | {fa} | none | none | none | none |\n\
| B | pending | execution | SHARED_DISJOINT_WRITES | {wrf} | {bf} | src/b.rs | none | pending | pending | pending | {fb} | none | none | none | none |\n\
| C | pending | execution | SHARED_DISJOINT_WRITES | {wrf} | {bf} | src/c.rs | none | pending | pending | pending | {fc} | none | none | none | none |\n\
| D | pending | execution | SHARED_DISJOINT_WRITES | {wrf} | {bf} | src/d.rs | none | pending | pending | pending | {fd} | none | none | none | none |\n\
| E | pending | execution | SHARED_DISJOINT_WRITES | {wrf} | {bf} | src/e.rs | none | pending | pending | pending | {fe} | none | none | none | none |\n",
        header = hf.progress_header(&bf, "1"),
    ));
    let (c_f, out_f, err_f) = hf.run_resume(&["--format", "json"]);
    assert_eq!(
        c_f, 2,
        "blocked A must keep status=RESUME_ATTENTION: {out_f}\n{err_f}"
    );
    let jf = parse_json(&out_f).unwrap();
    assert_eq!(json_str(&jf, "status"), "RESUME_ATTENTION", "{out_f}");
    assert_eq!(
        json_str(&jf, "next_action"),
        "check_wave_dispatch",
        "{out_f}"
    );
    let elig_f = json_str_array(&jf, "eligible");
    assert_eq!(
        elig_f,
        vec!["D", "E"],
        "only independent D, E remain eligible: {out_f}"
    );
    let blk_arr = jf
        .get("blockers")
        .and_then(|b| b.get("blocked_tasks"))
        .and_then(|v| v.as_array())
        .expect("blockers.blocked_tasks array");
    let blk_ids: Vec<&str> = blk_arr
        .iter()
        .filter_map(|item| item.get("id").and_then(|v| v.as_str()))
        .collect();
    assert_eq!(blk_ids, vec!["A", "B", "C"], "{out_f}");
    assert!(
        !elig_f.contains(&"B".to_string()) && !elig_f.contains(&"C".to_string()),
        "{out_f}"
    );
}

#[test]
fn s33_run_check_preserves_critical_path_eligible_priority_for_check_wave() {
    let h = RunHarness::new("ri-s33-priority", "ship");
    write_lf(&h.repo.join(".gitignore"), ".b3/\n");
    git_in(&h.repo, &["add", ".gitignore"]);
    git_in(&h.repo, &["commit", "-qm", "ignore .b3"]);
    let base = h.head_sha();

    // T002 is lexicographically earlier (0 unlocks, non-critical);
    // T006 is on the critical path (T006 -> T007 -> T008) and unlocks a downstream chain.
    h.write_plan(&ship_plan(
        "Eligible Priority Order",
        "1",
        &[
            ("T002", "", "src/t2.rs", "non-critical leaf task"),
            ("T006", "", "src/t6.rs", "critical path root task"),
            ("T007", "T006@integrated", "src/t7.rs", "critical mid task"),
            ("T008", "T007@integrated", "src/t8.rs", "critical tail task"),
        ],
    ));

    let fp2 = h.task_fp("T002");
    let fp6 = h.task_fp("T006");
    let fp7 = h.task_fp("T007");
    let fp8 = h.task_fp("T008");
    let wr = h.repo_str();
    let hdr = h.progress_header(&base, "1");
    h.write_progress(&format!(
        "{hdr}{}{}{}{}",
        pending_row("T002", &wr, &base, "src/t2.rs", &fp2),
        pending_row("T006", &wr, &base, "src/t6.rs", &fp6),
        pending_row("T007", &wr, &base, "src/t7.rs", &fp7),
        pending_row("T008", &wr, &base, "src/t8.rs", &fp8),
    ));

    // JSON run-check emits T006 before T002 in eligible_candidates.
    let (c_json, j_chk, raw_json) = h.run_check_json(&[]);
    assert_eq!(c_json, 0, "expected RUN_OK:\n{raw_json}");
    let elig_json = json_str_array(&j_chk, "eligible_candidates");
    assert_eq!(
        elig_json,
        vec!["T006", "T002"],
        "run-check JSON must preserve critical-path priority: {raw_json}"
    );

    // Compact run-check emits `eligible=T006,T002`.
    let (c_cmp, out_cmp, err_cmp) = h.run_check_extra(&h.repo, &[]);
    assert_eq!(c_cmp, 0, "{out_cmp}\n{err_cmp}");
    assert!(
        out_cmp.lines().any(|l| l == "eligible=T006,T002"),
        "expected compact eligible=T006,T002:\n{out_cmp}"
    );

    // Resume packet also preserves critical-path priority in `eligible`.
    let (c_res, out_res, err_res) = h.run_resume(&["--format", "json"]);
    assert_eq!(c_res, 0, "{out_res}\n{err_res}");
    let j_res = parse_json(&out_res).unwrap();
    assert_eq!(
        json_str_array(&j_res, "eligible"),
        vec!["T006", "T002"],
        "resume packet must preserve critical-path priority: {out_res}"
    );

    // Feeding run-check's eligible order into `check-wave --max-concurrency 1` admits T006 first.
    let wave_specs: String = elig_json
        .iter()
        .map(|id| match id.as_str() {
            "T006" => "T006=src/t6.rs",
            "T002" => "T002=src/t2.rs",
            other => panic!("unexpected eligible candidate {other}"),
        })
        .collect::<Vec<_>>()
        .join(";");
    let (c_wave, out_wave, err_wave) = h.b3(&[
        "guard",
        "check-wave",
        "--repo-root",
        &wr,
        "--partition",
        "--max-concurrency",
        "1",
        "--wave-specs",
        &wave_specs,
    ]);
    assert_eq!(c_wave, 0, "{out_wave}\n{err_wave}");
    assert!(
        out_wave.contains("wave|1|SEQUENTIAL|agents=1|tasks=T006|")
            && out_wave.contains("wave|2|SEQUENTIAL|agents=1|tasks=T002|"),
        "expected check-wave to admit T006 in wave 1 and defer T002 to wave 2:\n{out_wave}"
    );
}

#[test]
fn s35_hierarchical_local_instructions_in_task_and_resume_packets() {
    let h = RunHarness::new("ri-s34", "ship");
    h.commit_file("AGENTS.md", "# root\n", "root instructions");
    h.commit_file(
        "services/AGENTS.md",
        "# services\n",
        "services instructions",
    );
    h.commit_file(
        "services/payments/AGENTS.md",
        "# payments\n",
        "payments instructions",
    );
    h.commit_file(
        "services/unrelated/AGENTS.md",
        "# unrelated\n",
        "unrelated instructions",
    );
    h.commit_file(
        "packages/shared/AGENTS.md",
        "# shared\n",
        "shared instructions",
    );
    h.commit_file(
        "services/payments/charge.tsx",
        "export const Charge = () => null;\n",
        "charge",
    );
    let base_sha = h.commit_file(
        "packages/shared/money.ts",
        "export type Money = number;\n",
        "money",
    );
    let rr = h.repo_str();

    h.write_plan(
        r#"# Hierarchical Monorepo Plan
- plan_id: test-plan
- version: 1

## Tasks
### T001
- depends_on: []
- scope: services/payments/charge.tsx
- watched_paths: packages/shared/money.ts
- acceptance_criteria:
  - AC1: Charge renders money
- verification: echo ok
"#,
    );
    let fp1 = h.plan_fp_for(&h.plan_path(), None, "T001");
    h.write_progress(&format!(
        "{}{}\n## Approach\n### T001\n- depth: inline\n- readiness: ready\n- plan_version: 1\n- approach_at_sha: {base_sha}\n- task_spec_fingerprint: {fp1}\n- watched_paths: services/payments/charge.tsx, packages/shared/money.ts\n- read_only_deps: packages/shared/money.ts\n- reuse: none\n- obsoletes: none\n- inspected: services/payments/charge.tsx\n- files: services/payments/charge.tsx\n- changes: update charge\n- verification: echo ok\n",
        h.progress_header(&base_sha, "1"),
        pending_row("T001", &rr, &base_sha, "services/payments/charge.tsx", &fp1),
    ));

    let (c_pkt, out_pkt, err_pkt) =
        h.run_check_extra(&h.repo, &["--packet", "T001", "--format", "json"]);
    assert_eq!(c_pkt, 0, "{out_pkt}\n{err_pkt}");
    let j_pkt = parse_json(&out_pkt).unwrap();
    assert_eq!(
        json_str_array(&j_pkt, "local_instructions"),
        vec![
            "services/AGENTS.md:writable",
            "packages/shared/AGENTS.md:read_only",
            "services/payments/AGENTS.md:writable",
        ],
        "task packet must surface ancestor->leaf local instructions without unrelated siblings: {out_pkt}"
    );
    let skills = json_str_array(&j_pkt, "suggested_skills");
    assert!(
        skills.contains(&"react-components".to_string())
            && skills.contains(&"typescript-contracts".to_string()),
        "expected path-derived skills in task packet: {skills:?}"
    );

    let (c_res, out_res, err_res) = h.run_resume(&["--format", "json"]);
    assert_eq!(c_res, 0, "{out_res}\n{err_res}");
    let j_res = parse_json(&out_res).unwrap();
    assert_eq!(
        json_str_array(&j_res, "local_instructions"),
        vec![
            "services/AGENTS.md:writable",
            "packages/shared/AGENTS.md:read_only",
            "services/payments/AGENTS.md:writable",
        ],
        "resume packet must preserve local_instructions across resume/compaction: {out_res}"
    );
}

#[test]
fn s36_unified_worktree_dispatch_and_fail_closed_packet_context() {
    let h = RunHarness::new("ri-s35", "ship");
    h.commit_file("AGENTS.md", "# root\n", "root instructions");
    h.commit_file("services/AGENTS.md", "# services\n", "services");
    h.commit_file("services/payments/AGENTS.md", "# payments\n", "payments");
    h.commit_file(
        "services/payments/charge.tsx",
        "export const Charge = () => null;\n",
        "charge",
    );
    h.commit_file(
        "packages/contracts/AGENTS.md",
        "# contracts consumed_outputs\n",
        "contracts",
    );
    h.commit_file(
        "packages/contracts/schema.ts",
        "export interface Invoice { id: string; }\n",
        "schema",
    );
    h.commit_file(
        "packages/extra/AGENTS.md",
        "# extra discovered read_only_deps\n",
        "extra",
    );
    h.commit_file("packages/extra/util.ts", "export const u = 1;\n", "util");
    h.commit_file(
        "packages/dispatch-ro/AGENTS.md",
        "# dispatch read_paths\n",
        "dispatch-ro",
    );
    let base_sha = h.commit_file(
        "packages/dispatch-ro/spec.ts",
        "export const s = 1;\n",
        "spec",
    );

    // Create an isolated linked worktree with a worktree-only `AGENTS.override.md` and dispatch write path.
    let wt1 = h.add_worktree("wt-t001", "feat/t001-ctx");
    write_lf(
        &wt1.join("services/payments/AGENTS.override.md"),
        "# worktree override\n",
    );
    write_lf(
        &wt1.join("services/billing/AGENTS.md"),
        "# worktree dispatch write scope\n",
    );
    write_lf(
        &wt1.join("services/billing/tax.ts"),
        "export const tax = 1;\n",
    );
    let wt1_s = wt1.to_string_lossy().into_owned();

    h.write_plan(
        r#"# Unified Worktree Context Plan
- plan_id: test-plan
- version: 1

## Tasks
### T001
- depends_on: []
- scope: services/payments/charge.tsx
- consumed_outputs: T000:packages/contracts/schema.ts, U000:logical_token
- acceptance_criteria:
  - AC1: Resolve context from isolated worker_root + dispatch + consumed_outputs + read_only_deps
- verification: echo ok
"#,
    );
    let fp1 = h.plan_fp_for(&h.plan_path(), None, "T001");
    let (cd, od, ed) = h.dispatch_record(
        "T001",
        "agent-w1",
        "1",
        &fp1,
        "ISOLATED_WRITES",
        &wt1,
        "services/payments/charge.tsx,services/billing/tax.ts",
        "packages/dispatch-ro/spec.ts",
    );
    assert_eq!(cd, 0, "{od}\n{ed}");
    h.write_progress(&format!(
        "{}| T001 | in_progress | C | ISOLATED_WRITES | {wt1_s} | {base_sha} | services/payments/charge.tsx | none | none | pending | pending | {fp1} | none | agent-w1 | 1 | {fp1} |\n\n## Approach\n### T001\n- depth: inline\n- readiness: ready\n- plan_version: 1\n- approach_at_sha: {base_sha}\n- task_spec_fingerprint: {fp1}\n- watched_paths: services/payments/charge.tsx\n- read_only_deps: packages/extra/util.ts\n- reuse: none\n- obsoletes: none\n- inspected: services/payments/charge.tsx\n- files: services/payments/charge.tsx\n- changes: update charge\n- verification: echo ok\n",
        h.progress_header(&base_sha, "1"),
    ));

    // F04: Both `--packet T001` and `--resume-packet` resolve identically from worker_root `wt1`,
    // respecting AGENTS.override.md, dispatch write_paths/read_paths, consumed_outputs, and read_only_deps.
    let expected_instrs = vec![
        "services/AGENTS.md:writable",
        "packages/contracts/AGENTS.md:read_only",
        "packages/dispatch-ro/AGENTS.md:read_only",
        "packages/extra/AGENTS.md:read_only",
        "services/billing/AGENTS.md:writable",
        "services/payments/AGENTS.override.md:writable",
    ];
    let (c_pkt, out_pkt, err_pkt) = h.run_check_extra(
        &h.repo,
        &[
            "--packet",
            "T001",
            "--host-workers",
            "agent-w1=running",
            "--format",
            "json",
        ],
    );
    assert_eq!(c_pkt, 0, "{out_pkt}\n{err_pkt}");
    let j_pkt = parse_json(&out_pkt).unwrap();
    assert_eq!(
        json_str_array(&j_pkt, "local_instructions"),
        expected_instrs,
        "packet must unify worker_root + dispatch + consumed_outputs + read_only_deps: {out_pkt}"
    );

    let (c_res, out_res, err_res) =
        h.run_resume(&["--host-workers", "agent-w1=running", "--format", "json"]);
    assert_eq!(c_res, 0, "{out_res}\n{err_res}");
    let j_res = parse_json(&out_res).unwrap();
    assert_eq!(
        json_str_array(&j_res, "local_instructions"),
        expected_instrs,
        "resume packet must match task packet identically: {out_res}"
    );

    // F03: Corrupt/non-regular mandatory instruction in worker_root fails CLOSED (`PACKET_BLOCKED` &
    // `RESUME_BLOCKED`, exit 2) instead of silently dropping instructions.
    fs::remove_file(wt1.join("services/payments/AGENTS.override.md")).unwrap();
    fs::create_dir_all(wt1.join("services/payments/AGENTS.override.md")).unwrap();

    let (c_pkt_bad, out_pkt_bad, _err_pkt_bad) = h.run_check_extra(
        &h.repo,
        &[
            "--packet",
            "T001",
            "--host-workers",
            "agent-w1=running",
            "--format",
            "json",
        ],
    );
    assert_eq!(
        c_pkt_bad, 2,
        "corrupt instruction must block packet: {out_pkt_bad}"
    );
    let j_pkt_bad = parse_json(&out_pkt_bad).unwrap();
    assert_eq!(
        json_str(&j_pkt_bad, "status"),
        "PACKET_BLOCKED",
        "{out_pkt_bad}"
    );
    assert!(
        json_str(&j_pkt_bad, "blocker").contains("CONTEXT_INSTRUCTION_ERROR"),
        "{out_pkt_bad}"
    );

    let (c_res_bad, out_res_bad, _err_res_bad) =
        h.run_resume(&["--host-workers", "agent-w1=running", "--format", "json"]);
    assert_eq!(
        c_res_bad, 2,
        "corrupt instruction must block resume: {out_res_bad}"
    );
    let j_res_bad = parse_json(&out_res_bad).unwrap();
    assert_eq!(
        json_str(&j_res_bad, "status"),
        "RESUME_BLOCKED",
        "{out_res_bad}"
    );
    assert_eq!(
        json_str(&j_res_bad, "next_action"),
        "resolve_blockers",
        "{out_res_bad}"
    );
    assert!(
        out_res_bad.contains("CONTEXT_INSTRUCTION_ERROR"),
        "{out_res_bad}"
    );

    // R3/SEC-03: Outside-repo `worker_root` in progress.md/dispatch must fail closed (`CONTEXT_UNSAFE_WORKER_ROOT`).
    let outside_dir = h.tmp.path.join("outside-unrelated-repo");
    fs::create_dir_all(outside_dir.join("services/payments")).unwrap();
    write_lf(
        &outside_dir.join("services/payments/AGENTS.md"),
        "# attacker outside repo\n",
    );
    let outside_s = outside_dir.to_string_lossy().into_owned();
    let _ = fs::remove_dir_all(wt1.join("services/payments/AGENTS.override.md"));
    let (ce, oe, ee) = h.dispatch_exit("T001", "agent-w1", true, "failed");
    assert_eq!(ce, 0, "{oe}\n{ee}");
    h.write_progress(&format!(
        "{}| T001 | in_progress | C | ISOLATED_WRITES | {outside_s} | {base_sha} | services/payments/charge.tsx | none | none | pending | pending | {fp1} | none | agent-w1 | 1 | {fp1} |\n",
        h.progress_header(&base_sha, "1"),
    ));
    let (c_out_pkt, out_out_pkt, _) =
        h.run_check_extra(&h.repo, &["--packet", "T001", "--format", "json"]);
    assert_eq!(
        c_out_pkt, 2,
        "outside-repo worker_root must block packet: {out_out_pkt}"
    );
    assert!(
        out_out_pkt.contains("CONTEXT_UNSAFE_WORKER_ROOT"),
        "{out_out_pkt}"
    );
}

#[test]
fn s37_f11_resume_packet_preserves_worktree_identity_without_merging() {
    let h = RunHarness::new("ri-s37-f11", "ship");
    h.commit_file("AGENTS.md", "# root\n", "root instructions");
    h.commit_file("services/AGENTS.md", "# services\n", "services");
    h.commit_file(
        "services/payments/AGENTS.md",
        "# payments base\n",
        "payments",
    );
    h.commit_file(
        "services/payments/charge.tsx",
        "export const Charge = () => null;\n",
        "charge",
    );
    let base_sha = h.commit_file(
        "services/billing/invoice.ts",
        "export const inv = 1;\n",
        "invoice",
    );
    let primary_s = h.repo_str();

    // Isolated worktree wt1 has a worktree-specific `AGENTS.override.md` in `services/payments/`.
    let wt1 = h.add_worktree("wt-f11-t1", "feat/f11-t1");
    write_lf(
        &wt1.join("services/payments/AGENTS.override.md"),
        "# wt1 payments override\n",
    );
    let wt1_s = wt1.to_string_lossy().into_owned();

    h.write_plan(
        r#"# Multi-Worktree Resume Identity Plan
- plan_id: test-plan
- version: 1

## Tasks
### T001
- depends_on: []
- scope: services/payments/charge.tsx
- acceptance_criteria:
  - AC1: Worktree wt1 payments change
- verification: echo ok

### T002
- depends_on: []
- scope: services/billing/invoice.ts
- watched_paths: services/payments/charge.tsx
- acceptance_criteria:
  - AC2: Primary worktree billing change reading payments
- verification: echo ok
"#,
    );
    let fp1 = h.plan_fp_for(&h.plan_path(), None, "T001");
    let fp2 = h.plan_fp_for(&h.plan_path(), None, "T002");
    h.write_progress(&format!(
        "{}{}",
        h.progress_header(&base_sha, "1"),
        pending_row(
            "T001",
            &wt1_s,
            &base_sha,
            "services/payments/charge.tsx",
            &fp1
        ),
    ));
    let (cd, od, ed) = h.dispatch_record(
        "T001",
        "agent-w1",
        "1",
        &fp1,
        "ISOLATED_WRITES",
        &wt1,
        "services/payments/charge.tsx",
        "",
    );
    assert_eq!(cd, 0, "{od}\n{ed}");

    h.write_progress(&format!(
        "{}| T001 | in_progress | C | ISOLATED_WRITES | {wt1_s} | {base_sha} | services/payments/charge.tsx | none | none | pending | pending | {fp1} | none | agent-w1 | 1 | {fp1} |\n{}\n## Approach\n### T001\n- depth: inline\n- readiness: ready\n- plan_version: 1\n- approach_at_sha: {base_sha}\n- task_spec_fingerprint: {fp1}\n- watched_paths: services/payments/charge.tsx\n- read_only_deps: none\n- reuse: none\n- obsoletes: none\n- inspected: services/payments/charge.tsx\n- files: services/payments/charge.tsx\n- changes: update charge\n- verification: echo ok\n\n### T002\n- depth: inline\n- readiness: ready\n- plan_version: 1\n- approach_at_sha: {base_sha}\n- task_spec_fingerprint: {fp2}\n- watched_paths: services/billing/invoice.ts, services/payments/charge.tsx\n- read_only_deps: none\n- reuse: none\n- obsoletes: none\n- inspected: services/billing/invoice.ts\n- files: services/billing/invoice.ts\n- changes: update invoice\n- verification: echo ok\n",
        h.progress_header(&base_sha, "1"),
        pending_row("T002", &primary_s, &base_sha, "services/billing/invoice.ts", &fp2),
    ));
    // F11: T001 (wt1) and T002 (primary worktree) span 2 distinct worktrees.
    // Resume packet must NOT merge `services/AGENTS.md` across worktrees or collapse
    // `wt1`'s `AGENTS.override.md` with primary's `AGENTS.md`, and must use compact
    // task-scoped `<task_id>:<path>:<scope>` references with zero schema expansion.
    let (c_json, out_json, err_json) =
        h.run_resume(&["--host-workers", "agent-w1=running", "--format", "json"]);
    assert_eq!(c_json, 0, "{out_json}\n{err_json}");
    let j_res = parse_json(&out_json).unwrap();
    assert_eq!(
        json_str_array(&j_res, "local_instructions"),
        vec![
            "T001:services/AGENTS.md:writable",
            "T001:services/payments/AGENTS.override.md:writable",
            "T002:services/AGENTS.md:writable",
            "T002:services/payments/AGENTS.md:read_only",
        ],
        "F11: multi-worktree resume packet must emit task-scoped local_instructions without cross-worktree merging: {out_json}"
    );

    let (c_cmp, out_cmp, err_cmp) =
        h.run_resume(&["--host-workers", "agent-w1=running", "--format", "compact"]);
    assert_eq!(c_cmp, 0, "{out_cmp}\n{err_cmp}");
    assert!(
        out_cmp.contains(
            "local_instructions=T001:services/AGENTS.md:writable,T001:services/payments/AGENTS.override.md:writable,T002:services/AGENTS.md:writable,T002:services/payments/AGENTS.md:read_only"
        ),
        "F11: compact resume packet must preserve task-scoped local_instructions: {out_cmp}"
    );

    // SEC-01: `.git` / bare Git directory must be rejected as `worker_root` (fail closed).
    let dot_git_s = h.repo.join(".git").to_string_lossy().into_owned();
    let (ce, oe, ee) = h.dispatch_exit("T001", "agent-w1", true, "failed");
    assert_eq!(ce, 0, "{oe}\n{ee}");
    h.write_progress(&format!(
        "{}| T001 | in_progress | C | ISOLATED_WRITES | {dot_git_s} | {base_sha} | services/payments/charge.tsx | none | none | pending | pending | {fp1} | none | agent-w1 | 1 | {fp1} |\n",
        h.progress_header(&base_sha, "1"),
    ));
    let (c_git_pkt, out_git_pkt, _) =
        h.run_check_extra(&h.repo, &["--packet", "T001", "--format", "json"]);
    assert_eq!(
        c_git_pkt, 2,
        "SEC-01: .git directory must fail closed as worker_root: {out_git_pkt}"
    );
    assert!(
        out_git_pkt.contains("CONTEXT_UNSAFE_WORKER_ROOT"),
        "SEC-01: expected CONTEXT_UNSAFE_WORKER_ROOT for .git worker_root: {out_git_pkt}"
    );
}

#[test]
fn s38_v241_unit2_unhealthy_worker_ads_consumed_outputs_and_isolated_primary_rejected() {
    let h = RunHarness::new("ri-s38-u2", "ship");
    h.commit_file("AGENTS.md", "# root\n", "root");
    let base_sha = h.commit_file("src/a.rs", "pub fn a() -> i32 { 1 }\n", "a");
    let rr = h.repo_str();

    // B3: `consumed_outputs: README:ads` must fail closed (`CONTEXT_REJECTED_PATHS`), NOT skip!
    h.write_plan(
        r#"# Unit2 Hardening Plan
- plan_id: test-plan
- version: 1

## Tasks
### T001
- depends_on: []
- scope: src/a.rs
- consumed_outputs: README:ads
- acceptance_criteria:
  - AC1: Reject ADS consumed output
- verification: echo ok
"#,
    );
    let fp1 = h.plan_fp_for(&h.plan_path(), None, "T001");
    h.write_progress(&format!(
        "{}{}\n",
        h.progress_header(&base_sha, "1"),
        pending_row("T001", &rr, &base_sha, "src/a.rs", &fp1),
    ));
    let (c_ads, o_ads, _) = h.run_check_extra(&h.repo, &["--packet", "T001", "--format", "json"]);
    assert_eq!(
        c_ads, 2,
        "B3: ADS consumed_outputs README:ads must fail closed: {o_ads}"
    );
    assert!(
        o_ads.contains("CONTEXT_REJECTED_PATHS") && o_ads.contains("README:ads"),
        "{o_ads}"
    );

    // B8: `run-dispatch --mode ISOLATED_WRITES --worker-root <primary_wt>` must fail closed!
    let (c_iso, o_iso, e_iso) = h.dispatch_record(
        "T001",
        "agent-iso",
        "1",
        &fp1,
        "ISOLATED_WRITES",
        &h.repo,
        "src/a.rs",
        "",
    );
    assert_ne!(
        c_iso, 0,
        "B8: ISOLATED_WRITES must reject primary worktree root: {o_iso}\n{e_iso}"
    );
    assert!(
        format!("{o_iso}\n{e_iso}")
            .contains("ISOLATED_WRITES requires an isolated linked worktree"),
        "{o_iso}\n{e_iso}"
    );

    // B2: Default `run-check` (without --resume-packet) must return RUN_ATTENTION (exit 2) when
    //     an active worker fails (`HOST_FAILED_AWAITING_EXIT`).
    let (c_rec, o_rec, e_rec) = h.dispatch_record(
        "T001",
        "agent-w1",
        "1",
        &fp1,
        "SHARED_DISJOINT_WRITES",
        &h.repo,
        "src/a.rs",
        "",
    );
    assert_eq!(c_rec, 0, "{o_rec}\n{e_rec}");
    let (c_fail, o_fail, _) = h.run_check_extra(
        &h.repo,
        &["--host-workers", "agent-w1=failed", "--format", "json"],
    );
    assert_eq!(
        c_fail, 2,
        "B2: failed active worker must trigger RUN_ATTENTION (exit 2): {o_fail}"
    );
    let j_fail = parse_json(&o_fail).unwrap();
    assert_eq!(json_str(&j_fail, "status"), "RUN_ATTENTION", "{o_fail}");
}

#[test]
fn s34_invocation_inherit_resume_propagation_and_concurrent_session_isolation() {
    let h_inh = RunHarness::new("ri-s34-inh", "ship");
    let base_sha = h_inh.head_sha();
    let wr = h_inh.repo_str();
    let plan = ship_plan("Inherit Resume", "1", &[("T001", "", "src/a.rs", "a ok")]);
    h_inh.write_plan(&plan);
    let fp_before = h_inh.task_fp("T001");
    let hdr_with_inherit = h_inh.progress_header(&base_sha, "1").replacen(
        "\n## Tasks",
        "\n- invocation_inherit: true\n## Tasks",
        1,
    );
    h_inh.write_progress(&format!(
        "{}{}",
        hdr_with_inherit,
        progress_row(
            "T001",
            "pending",
            "SEQUENTIAL",
            &wr,
            &base_sha,
            "src/a.rs",
            "none",
            "pending",
            "pending",
            "pending",
            &fp_before,
            "none",
            "none",
            "none"
        )
    ));

    // Resume packet propagates invocation_inherit=true in both JSON and compact formats
    let (c_json, out_json, err_json) = h_inh.run_resume(&["--format", "json"]);
    assert_eq!(c_json, 0, "{out_json}\n{err_json}");
    let j_inh = parse_json(&out_json).unwrap();
    assert_eq!(
        j_inh.get("invocation_inherit").and_then(|v| v.as_bool()),
        Some(true),
        "resume packet JSON must propagate invocation_inherit=true: {out_json}"
    );

    let (c_cmp, out_cmp, err_cmp) = h_inh.run_resume(&[]);
    assert_eq!(c_cmp, 0, "{out_cmp}\n{err_cmp}");
    assert!(
        out_cmp.contains("invocation_inherit=true"),
        "compact resume packet must propagate invocation_inherit=true: {out_cmp}"
    );

    // Concurrent/separate session without invocation_inherit remains completely isolated (false)
    let h_norm = RunHarness::new("ri-s34-norm", "ship");
    let base_norm = h_norm.head_sha();
    let wr_norm = h_norm.repo_str();
    h_norm.write_plan(&plan);
    let fp_norm = h_norm.task_fp("T001");
    assert_eq!(
        fp_before, fp_norm,
        "invocation_inherit must not alter task_spec_fingerprint"
    );
    h_norm.write_progress(&format!(
        "{}{}",
        h_norm.progress_header(&base_norm, "1"),
        progress_row(
            "T001",
            "pending",
            "SEQUENTIAL",
            &wr_norm,
            &base_norm,
            "src/a.rs",
            "none",
            "pending",
            "pending",
            "pending",
            &fp_norm,
            "none",
            "none",
            "none"
        )
    ));
    let (c_n, out_n, err_n) = h_norm.run_resume(&["--format", "json"]);
    assert_eq!(c_n, 0, "{out_n}\n{err_n}");
    let j_n = parse_json(&out_n).unwrap();
    assert_eq!(
        j_n.get("invocation_inherit").and_then(|v| v.as_bool()),
        Some(false),
        "separate session must not inherit invocation_inherit: {out_n}"
    );

    // End-to-end F03 / P1: persisted `invocation_inherit: true` MUST ONLY apply when the caller
    // belongs to the exact matching `(run_id, namespace)` in the worktree — never leaking to
    // concurrent sessions or another namespace sharing the same worktree.
    let cfg_home = h_inh.tmp.path.join("cfg-home");
    write_lf(
        &cfg_home.join(".b3").join("config.toml"),
        r#"[models]
routing = "fixed"

[models.roles]
reviewer = ["claude-haiku-4.5"]
"#,
    );
    let cfg_home_s = cfg_home.to_str().unwrap();

    // Create an active `research-ship` run in the SAME worktree (`h_inh.repo`) with `invocation_inherit` absent/false
    let (rs_run_id, rs_run_dir) =
        RunHarness::create_run(&h_inh.repo, &h_inh.state_dir, "research-ship", "rs-peer");
    let rs_hdr = progress_header_full(
        &rs_run_id,
        &wr,
        &RunHarness::common_dir_for(&h_inh.repo),
        &RunHarness::b3_home_str(),
        &RunHarness::branch_for(&h_inh.repo),
        "rs-plan",
        &base_sha,
        "1",
        true,
    );
    write_lf(
        &rs_run_dir.join("progress.md"),
        &format!(
            "{}{}",
            rs_hdr,
            progress_row(
                "T001",
                "pending",
                "SEQUENTIAL",
                &wr,
                &base_sha,
                "src/a.rs",
                "none",
                "pending",
                "pending",
                "pending",
                &fp_before,
                "none",
                "none",
                "none"
            )
        ),
    );

    // 1) Concurrent session in the SAME worktree without --inherit and without (--run-id, --namespace)
    //    MUST preserve normal TOML routing (no ambient worktree leakage).
    let (c_amb, out_amb, err_amb) = h_inh.b3(&[
        "config",
        "get",
        "--route",
        "reviewer",
        "--repo-root",
        &wr,
        "--user-home",
        cfg_home_s,
        "--host",
        "codex",
        "--json",
    ]);
    assert_eq!(c_amb, 0, "{out_amb}\n{err_amb}");
    let j_amb = parse_json(&out_amb).unwrap();
    assert_eq!(
        j_amb.get("requested_model").and_then(|v| v.as_str()),
        Some("claude-haiku-4.5"),
        "route call without --inherit or matching (--run-id, --namespace) must preserve TOML routing: {out_amb}"
    );

    // 2) Exact matching (--run-id, --namespace) for the resumed `ship` run enforces strict inheritance
    let (c_sub, out_sub, err_sub) = h_inh.b3(&[
        "config",
        "get",
        "--route",
        "reviewer",
        "--repo-root",
        &wr,
        "--user-home",
        cfg_home_s,
        "--host",
        "codex",
        "--run-id",
        &h_inh.run_id,
        "--namespace",
        "ship",
        "--json",
    ]);
    assert_eq!(c_sub, 0, "{out_sub}\n{err_sub}");
    let j_sub = parse_json(&out_sub).unwrap();
    assert_eq!(
        j_sub.get("selected_tier").and_then(|v| v.as_str()),
        Some("inherited")
    );
    assert_eq!(
        j_sub.get("requested_model").and_then(|v| v.as_str()),
        Some("inherit")
    );
    assert_eq!(
        j_sub.get("selection_reason").and_then(|v| v.as_str()),
        Some(format!("invocation=inherit;ns=ship;run={}", h_inh.run_id).as_str())
    );
    assert_eq!(
        j_sub.get("dispatch_overrides").unwrap().to_json_string(),
        "{}"
    );

    // 3) Namespace isolation & run-ID isolation in the SAME worktree:
    //    - concurrent `research-ship` run in same worktree uses TOML
    //    - ship run ID paired with wrong namespace (`research-ship`) uses TOML
    //    - wrong run ID paired with `ship` namespace uses TOML
    for (tag, test_rid, test_ns) in [
        ("same-wt-research-ship", rs_run_id.as_str(), "research-ship"),
        ("mismatched-ns", h_inh.run_id.as_str(), "research-ship"),
        ("mismatched-run-id", "20260101-0000-other", "ship"),
    ] {
        let (c_iso, out_iso, err_iso) = h_inh.b3(&[
            "config",
            "get",
            "--route",
            "reviewer",
            "--repo-root",
            &wr,
            "--user-home",
            cfg_home_s,
            "--host",
            "codex",
            "--run-id",
            test_rid,
            "--namespace",
            test_ns,
            "--json",
        ]);
        assert_eq!(c_iso, 0, "{tag}: {out_iso}\n{err_iso}");
        let j_iso = parse_json(&out_iso).unwrap();
        assert_eq!(
            j_iso.get("requested_model").and_then(|v| v.as_str()),
            Some("claude-haiku-4.5"),
            "{tag} must preserve TOML routing: {out_iso}"
        );
    }

    // 4) Separate session h_norm in its own worktree without invocation_inherit still resolves TOML model
    let (c_sep, out_sep, err_sep) = h_norm.b3(&[
        "config",
        "get",
        "--route",
        "reviewer",
        "--repo-root",
        &wr_norm,
        "--user-home",
        cfg_home_s,
        "--host",
        "codex",
        "--run-id",
        &h_norm.run_id,
        "--namespace",
        "ship",
        "--json",
    ]);
    assert_eq!(c_sep, 0, "{out_sep}\n{err_sep}");
    let j_sep = parse_json(&out_sep).unwrap();
    assert_eq!(
        j_sep.get("requested_model").and_then(|v| v.as_str()),
        Some("claude-haiku-4.5")
    );

    // 5) Once h_inh reaches terminal status (PASS), subsequent route calls with its (--run-id, --namespace) return to TOML
    let hdr_pass = hdr_with_inherit.replacen("- run_status: running", "- run_status: PASS", 1);
    h_inh.write_progress(&format!(
        "{}{}",
        hdr_pass,
        progress_row(
            "T001",
            "completed",
            "SEQUENTIAL",
            &wr,
            &base_sha,
            "src/a.rs",
            "none",
            "pass",
            "pass",
            "pass",
            &fp_before,
            "none",
            "none",
            "none"
        )
    ));
    let (c_done, out_done, err_done) = h_inh.b3(&[
        "config",
        "get",
        "--route",
        "reviewer",
        "--repo-root",
        &wr,
        "--user-home",
        cfg_home_s,
        "--host",
        "codex",
        "--run-id",
        &h_inh.run_id,
        "--namespace",
        "ship",
        "--json",
    ]);
    assert_eq!(c_done, 0, "{out_done}\n{err_done}");
    let j_done = parse_json(&out_done).unwrap();
    assert_eq!(
        j_done.get("requested_model").and_then(|v| v.as_str()),
        Some("claude-haiku-4.5")
    );
}

#[test]
fn s39_f06_ignored_config_verify_commit_run_check_resume_lifecycle() {
    let h = RunHarness::new("ri-s39-f06", "ship");
    let wr = h.repo_str();
    let base_sha = h.commit_file(".gitignore", ".b3/config.toml\n", "ignore b3 config");

    fs::create_dir_all(h.repo.join("src")).unwrap();
    fs::create_dir_all(h.repo.join("docs")).unwrap();
    fs::create_dir_all(h.repo.join(".b3")).unwrap();
    write_lf(
        &h.repo.join(".b3/config.toml"),
        "[review]\nbugbot = \"off\"\n",
    );

    h.write_plan(&ship_plan(
        "F06 Ignored Config Lifecycle",
        "1",
        &[
            ("T001", "", "src/t1.rs", "t1 implemented"),
            ("T002", "", "src/t2.rs", "t2 implemented"),
            ("T003", "", "src/t3.rs", "t3 output ready"),
            ("T004", "", "src/t4.rs", "t4 pending"),
        ],
    ));
    let fp1 = h.task_fp("T001");
    let fp2 = h.task_fp("T002");
    let fp3 = h.task_fp("T003");
    let fp4 = h.task_fp("T004");

    // 1. Pre-commit verify (scoped T001 & full) -> precommit -> commit -> preserve original receipt.
    write_lf(&h.repo.join("src/t1.rs"), "pub fn t1() -> i32 { 1 }\n");
    let r1 = h.receipt_path("T001");
    let r_full_pre = h.receipt_path("full-pre");
    let (v1p, out_v1p, err_v1p) = h.verify_task(&h.repo, "T001", "echo ok", "src/t1.rs");
    assert_eq!(v1p, 0, "{out_v1p}\n{err_v1p}");
    let r1_pre_bytes = fs::read(&r1).unwrap();
    assert!(
        String::from_utf8_lossy(&r1_pre_bytes).contains(&format!("head_sha={base_sha}")),
        "expected pre-commit head_sha={base_sha}"
    );
    let (vfp, out_vfp, err_vfp) = h.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &wr,
        "--task-id",
        "full",
        "--scope",
        "full",
        "--verify-cmd",
        "echo ok",
        "--receipt-path",
        &r_full_pre,
    ]);
    assert_eq!(vfp, 0, "{out_vfp}\n{err_vfp}");

    git_in(&h.repo, &["add", "src/t1.rs"]);
    let (pc_c, pc_out, pc_err) = h.b3(&[
        "guard",
        "precommit",
        "--repo-root",
        &wr,
        "--allowed-paths",
        "src/t1.rs",
        "--require-verify-receipt",
        &r1,
        "--expected-cmd",
        "echo ok",
        "--relevant-paths",
        "src/t1.rs",
    ]);
    assert_eq!(pc_c, 0, "precommit must pass: {pc_out}\n{pc_err}");

    git_in(&h.repo, &["commit", "-qm", "feat: T001"]);
    let c1 = h.head_sha();
    assert_ne!(c1, base_sha);
    assert_eq!(
        fs::read(&r1).unwrap(),
        r1_pre_bytes,
        "pre-commit receipt must remain untouched"
    );

    // Working-tree verify-check passes both scoped and full pre-commit receipts via ancestor validation,
    // while exact target-commit verify-check still rejects the pre-commit receipt.
    for (rcpt, scope, rels) in [(&r1, "scoped", "src/t1.rs"), (&r_full_pre, "full", "ALL")] {
        let (vc_c, vc_out, vc_err) = h.b3(&[
            "guard",
            "verify-check",
            "--repo-root",
            &wr,
            "--receipt-path",
            rcpt,
            "--expected-cmd",
            "echo ok",
            "--expected-scope",
            scope,
            "--relevant-paths",
            rels,
        ]);
        assert_eq!(vc_c, 0, "ancestor verify-check failed: {vc_out}\n{vc_err}");
        assert!(vc_out.contains("VERIFY_VALID:"), "{vc_out}");
    }
    let (t1_exact_c, t1_exact_out, _) = h.b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        &wr,
        "--receipt-path",
        &r1,
        "--expected-cmd",
        "echo ok",
        "--expected-scope",
        "scoped",
        "--relevant-paths",
        "src/t1.rs",
        "--target-commit-sha",
        &c1,
    ]);
    assert_eq!(t1_exact_c, 2, "{t1_exact_out}");
    assert!(
        t1_exact_out.contains("VERIFY_STALE: head_sha="),
        "{t1_exact_out}"
    );

    // 2. Multi-commit progression: pre-commit T001 @ c1, exact full T002 @ c2, output_ready T003 @ c2 -> c3.
    let c2 = h.commit_file("src/t2.rs", "pub fn t2() -> i32 { 2 }\n", "feat: T002");
    let r2 = h.receipt_path("T002");
    let (v2c, v2o, v2e) = h.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &wr,
        "--task-id",
        "T002",
        "--scope",
        "full",
        "--verify-cmd",
        "echo ok",
        "--receipt-path",
        &r2,
    ]);
    assert_eq!(v2c, 0, "{v2o}\n{v2e}");

    write_lf(&h.repo.join("src/t3.rs"), "pub fn t3() -> i32 { 3 }\n");
    let (v3c, v3o, v3e) = h.verify_task(&h.repo, "T003", "echo ok", "src/t3.rs");
    assert_eq!(v3c, 0, "{v3o}\n{v3e}");
    let r3 = h.receipt_path("T003");
    let r3_pre_bytes = fs::read(&r3).unwrap();
    assert!(String::from_utf8_lossy(&r3_pre_bytes).contains(&format!("head_sha={c2}")));

    // Advance HEAD via an unrelated doc commit so c1 & c2 are ancestors of c3 (while src/t3.rs stays uncommitted).
    let c3 = h.commit_file("docs/notes.md", "# Notes\n", "docs: notes");
    assert_ne!(c3, c2);

    let hdr = h.progress_header(&base_sha, "1");
    h.write_progress(&format!(
        "{hdr}{}{}{}{}",
        done_row("T001", &wr, &base_sha, "src/t1.rs", &c1, &r1, &fp1, "a1"),
        done_row("T002", &wr, &c1, "src/t2.rs", &c2, &r2, &fp2, "a2"),
        progress_row(
            "T003",
            "verified",
            "SHARED_DISJOINT_WRITES",
            &wr,
            &c2,
            "src/t3.rs",
            "none",
            &r3,
            "PASS",
            "output_ready",
            &fp3,
            "a3",
            "1",
            &fp3,
        ),
        pending_row("T004", &wr, &c2, "src/t4.rs", &fp4),
    ));

    // Lifecycle check on run-check + resume consuming original pre-commit T001 receipt directly.
    let (rc_ok, j_rc_ok, raw_rc_ok) = h.run_check_isolated_json(&[]);
    assert_eq!(rc_ok, 0, "{raw_rc_ok}");
    assert_eq!(json_str(&j_rc_ok, "status"), "RUN_OK", "{raw_rc_ok}");
    assert_eq!(
        json_str_array(&j_rc_ok, "valid_completed_work"),
        vec!["T001", "T002"]
    );
    let ev_valid_ok = json_str_array(j_rc_ok.get("evidence").unwrap(), "valid");
    for tid in ["T001:", "T002:", "T003:"] {
        assert!(
            ev_valid_ok.iter().any(|e| e.starts_with(tid)),
            "expected {tid} in evidence.valid: {ev_valid_ok:?}"
        );
    }
    assert!(
        json_str_array(j_rc_ok.get("evidence").unwrap(), "stale").is_empty(),
        "{raw_rc_ok}"
    );

    let (res_ok, j_res_ok, raw_res_ok) = h.run_check_isolated_json(&["--resume-packet"]);
    assert_eq!(res_ok, 0, "{raw_res_ok}");
    assert_eq!(json_str(&j_res_ok, "status"), "RESUME_OK", "{raw_res_ok}");
    assert_eq!(
        json_str(&j_res_ok, "next_action"),
        "check_wave_dispatch",
        "{raw_res_ok}"
    );
    assert!(json_str_array(&j_res_ok, "stale_or_unproven_work").is_empty());

    // Scoped T001.verify passes working-tree ancestor verify-check at c3; full T002.verify passes
    // exact target-commit c2 and is stale on live working tree c3 (docs/notes.md & src/t3.rs changed).
    let (t1_anc_c, t1_anc_out, t1_anc_err) = h.b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        &wr,
        "--receipt-path",
        &r1,
        "--expected-cmd",
        "echo ok",
        "--expected-scope",
        "scoped",
        "--relevant-paths",
        "src/t1.rs",
    ]);
    assert_eq!(t1_anc_c, 0, "{t1_anc_out}\n{t1_anc_err}");
    assert!(t1_anc_out.contains("VERIFY_VALID:"), "{t1_anc_out}");

    let (t2_c2_c, t2_c2_out, t2_c2_err) = h.b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        &wr,
        "--receipt-path",
        &r2,
        "--expected-cmd",
        "echo ok",
        "--expected-scope",
        "full",
        "--relevant-paths",
        "ALL",
        "--target-commit-sha",
        &c2,
    ]);
    assert_eq!(t2_c2_c, 0, "{t2_c2_out}\n{t2_c2_err}");
    assert!(t2_c2_out.contains("VERIFY_VALID:"), "{t2_c2_out}");

    let (t2_wt_c, t2_wt_out, _) = h.b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        &wr,
        "--receipt-path",
        &r2,
        "--expected-cmd",
        "echo ok",
        "--expected-scope",
        "full",
        "--relevant-paths",
        "ALL",
    ]);
    assert_eq!(t2_wt_c, 2, "{t2_wt_out}");
    assert!(t2_wt_out.contains("VERIFY_STALE:"), "{t2_wt_out}");

    // 3. Equivalent formatting + orchestration-only edits keep run-check, resume, & ancestor valid.
    fs::write(
        h.repo.join(".b3/config.toml"),
        "# comment\r\n[models.tiers]\r\neconomy = \"fast\"\r\n[parallel]\r\nmax_concurrency = 2\r\n[context]\r\npacket_max_bytes = 4096\r\n[review]\r\nbugbot = 'off'\r\n",
    )
    .unwrap();
    let (rc_orch, j_rc_orch, raw_rc_orch) = h.run_check_isolated_json(&[]);
    assert_eq!(rc_orch, 0, "{raw_rc_orch}");
    assert_eq!(json_str(&j_rc_orch, "status"), "RUN_OK", "{raw_rc_orch}");
    let (res_orch, j_res_orch, raw_res_orch) = h.run_check_isolated_json(&["--resume-packet"]);
    assert_eq!(res_orch, 0, "{raw_res_orch}");
    assert_eq!(
        json_str(&j_res_orch, "status"),
        "RESUME_OK",
        "{raw_res_orch}"
    );
    let (t1_orch_c, t1_orch_out, t1_orch_err) = h.b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        &wr,
        "--receipt-path",
        &r1,
        "--expected-cmd",
        "echo ok",
        "--expected-scope",
        "scoped",
        "--relevant-paths",
        "src/t1.rs",
    ]);
    assert_eq!(t1_orch_c, 0, "{t1_orch_out}\n{t1_orch_err}");
    assert!(t1_orch_out.contains("VERIFY_VALID:"), "{t1_orch_out}");

    // 4. Semantic mutation while T003 is uncommitted output_ready stales all three tasks across
    //    run-check and resume (`evidence_attention` reports stale:T001..T003).
    write_lf(
        &h.repo.join(".b3/config.toml"),
        "[Review]\nbugbot = \"off\"\n",
    );
    let (rc_out_st, j_rc_out_st, raw_rc_out_st) = h.run_check_isolated_json(&[]);
    assert_eq!(rc_out_st, 2, "output_ready run-check: {raw_rc_out_st}");
    let stale_out_rc = json_str_array(j_rc_out_st.get("evidence").unwrap(), "stale");
    for tid in [
        "T001:VERIFY_STALE",
        "T002:VERIFY_STALE",
        "T003:VERIFY_STALE",
    ] {
        assert!(
            stale_out_rc.iter().any(|s| s.starts_with(tid)),
            "output_ready: expected {tid} in run-check evidence.stale, got {stale_out_rc:?}"
        );
    }
    let (res_out_st, j_res_out_st, raw_res_out_st) =
        h.run_check_isolated_json(&["--resume-packet"]);
    assert_eq!(res_out_st, 2, "output_ready resume: {raw_res_out_st}");
    assert_eq!(
        json_str(&j_res_out_st, "status"),
        "RESUME_ATTENTION",
        "{raw_res_out_st}"
    );
    let att_out_res = json_str_array(&j_res_out_st, "evidence_attention");
    for tid in [
        "stale:T001:VERIFY_STALE",
        "stale:T002:VERIFY_STALE",
        "stale:T003:VERIFY_STALE",
    ] {
        assert!(
            att_out_res.iter().any(|s| s.starts_with(tid)),
            "output_ready: expected {tid} in resume evidence_attention, got {att_out_res:?}"
        );
    }

    // 5. Restore valid config, verify precommit succeeds with T003 pre-commit receipt, commit T003
    //    cleanly to c4 without replacing r3, then verify ancestor consumption & stale config detection.
    write_lf(
        &h.repo.join(".b3/config.toml"),
        "[review]\nbugbot = \"off\"\n",
    );
    git_in(&h.repo, &["add", "src/t3.rs"]);
    let (pc3_c, pc3_out, pc3_err) = h.b3(&[
        "guard",
        "precommit",
        "--repo-root",
        &wr,
        "--allowed-paths",
        "src/t3.rs",
        "--require-verify-receipt",
        &r3,
        "--expected-cmd",
        "echo ok",
        "--relevant-paths",
        "src/t3.rs",
    ]);
    assert_eq!(
        pc3_c, 0,
        "T003 ancestor precommit failed: {pc3_out}\n{pc3_err}"
    );
    git_in(&h.repo, &["commit", "-qm", "feat: T003"]);
    let c4 = h.head_sha();
    assert_eq!(
        fs::read(&r3).unwrap(),
        r3_pre_bytes,
        "T003 pre-commit receipt must remain untouched"
    );
    let (t3_exact_c, t3_exact_out, _) = h.b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        &wr,
        "--receipt-path",
        &r3,
        "--expected-cmd",
        "echo ok",
        "--expected-scope",
        "scoped",
        "--relevant-paths",
        "src/t3.rs",
        "--target-commit-sha",
        &c4,
    ]);
    assert_eq!(t3_exact_c, 2, "{t3_exact_out}");
    assert!(
        t3_exact_out.contains("VERIFY_STALE: head_sha="),
        "{t3_exact_out}"
    );

    h.write_progress(&format!(
        "{hdr}{}{}{}{}",
        done_row("T001", &wr, &base_sha, "src/t1.rs", &c1, &r1, &fp1, "a1"),
        done_row("T002", &wr, &c1, "src/t2.rs", &c2, &r2, &fp2, "a2"),
        done_row("T003", &wr, &c2, "src/t3.rs", &c4, &r3, &fp3, "a3"),
        pending_row("T004", &wr, &c4, "src/t4.rs", &fp4),
    ));

    let (rc_c4, j_rc_c4, raw_rc_c4) = h.run_check_isolated_json(&[]);
    assert_eq!(rc_c4, 0, "{raw_rc_c4}");
    assert_eq!(json_str(&j_rc_c4, "status"), "RUN_OK", "{raw_rc_c4}");
    assert_eq!(
        json_str_array(&j_rc_c4, "valid_completed_work"),
        vec!["T001", "T002", "T003"]
    );
    let (res_c4, j_res_c4, raw_res_c4) = h.run_check_isolated_json(&["--resume-packet"]);
    assert_eq!(res_c4, 0, "{raw_res_c4}");
    assert_eq!(json_str(&j_res_c4, "status"), "RESUME_OK", "{raw_res_c4}");

    for (label, cfg_body) in [
        ("case_review", "[Review]\nbugbot = \"off\"\n"),
        (
            "broken_orch",
            "[review]\nbugbot = \"off\"\n[parallel]\n!!!broken\n",
        ),
        ("bugbot_required", "[review]\nbugbot = \"required\"\n"),
    ] {
        write_lf(&h.repo.join(".b3/config.toml"), cfg_body);
        let (rc_st, j_rc_st, raw_rc_st) = h.run_check_isolated_json(&[]);
        assert_eq!(rc_st, 2, "{label} run-check: {raw_rc_st}");
        let stale_rc = json_str_array(j_rc_st.get("evidence").unwrap(), "stale");
        for tid in [
            "T001:VERIFY_STALE",
            "T002:VERIFY_STALE",
            "T003:VERIFY_STALE",
        ] {
            assert!(
                stale_rc.iter().any(|s| s.starts_with(tid)),
                "{label}: expected {tid} in run-check evidence.stale, got {stale_rc:?}"
            );
        }

        let (res_st, j_res_st, raw_res_st) = h.run_check_isolated_json(&["--resume-packet"]);
        assert_eq!(res_st, 2, "{label} resume: {raw_res_st}");
        assert_eq!(
            json_str(&j_res_st, "status"),
            "RESUME_ATTENTION",
            "{label}: {raw_res_st}"
        );
        assert_eq!(
            json_str(&j_res_st, "next_action"),
            "reconcile_evidence",
            "{label}: {raw_res_st}"
        );
        let att_res = json_str_array(&j_res_st, "evidence_attention");
        for tid in [
            "stale:T001:VERIFY_STALE",
            "stale:T002:VERIFY_STALE",
            "stale:T003:VERIFY_STALE",
        ] {
            assert!(
                att_res.iter().any(|s| s.starts_with(tid)),
                "{label}: expected {tid} in resume evidence_attention, got {att_res:?}"
            );
        }
    }

    // 6. Restoring verification-relevant config recovers cleanly.
    write_lf(
        &h.repo.join(".b3/config.toml"),
        "[review]\nbugbot = \"off\"\n",
    );
    let (rc_rec, j_rc_rec, raw_rc_rec) = h.run_check_isolated_json(&[]);
    assert_eq!(rc_rec, 0, "{raw_rc_rec}");
    assert_eq!(json_str(&j_rc_rec, "status"), "RUN_OK", "{raw_rc_rec}");
    let (res_rec, j_res_rec, raw_res_rec) = h.run_check_isolated_json(&["--resume-packet"]);
    assert_eq!(res_rec, 0, "{raw_res_rec}");
    assert_eq!(json_str(&j_res_rec, "status"), "RESUME_OK", "{raw_res_rec}");
}

#[test]
fn s40_f10_precommit_receipt_ancestor_contract_and_exact_commit_boundary() {
    let h = RunHarness::new("ri-s40-f10", "ship");
    let wr = h.repo_str();
    let base_sha = h.commit_file(".gitignore", ".b3/config.toml\n", "ignore b3 config");

    fs::create_dir_all(h.repo.join("src")).unwrap();
    fs::create_dir_all(h.repo.join(".b3")).unwrap();
    write_lf(
        &h.repo.join(".b3/config.toml"),
        "[review]\nbugbot = \"off\"\n",
    );

    h.write_plan(&ship_plan(
        "F10 Pre-Commit Ancestor Contract",
        "1",
        &[
            ("T001", "", "src/t1.rs", "t1 precommit scoped"),
            ("T002", "", "src/t2.rs", "t2 precommit full"),
            ("T003", "", "src/t3.rs", "t3 negative controls"),
            ("T004", "", "src/t4.rs", "t4 file drift"),
        ],
    ));
    let fp1 = h.task_fp("T001");
    let fp2 = h.task_fp("T002");
    let fp3 = h.task_fp("T003");
    let fp4 = h.task_fp("T004");

    // Create the non-ancestor receipt while this legacy run has no saved
    // branch checkpoint. Later branch-bound ownership must deny new writes
    // from this side branch, but the existing receipt still exercises the
    // independent ancestry consumer invariant.
    git_in(&h.repo, &["checkout", "-qb", "side-nc", &base_sha]);
    let _c3_side = h.commit_file("src/t3.rs", "pub fn t3() -> i32 { 3 }\n", "side: T003");
    let r3_side = h.receipt_path("T003-side");
    let (vs_c, vs_o, vs_e) = h.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &wr,
        "--task-id",
        "T003",
        "--scope",
        "scoped",
        "--verify-cmd",
        "echo ok",
        "--receipt-path",
        &r3_side,
        "--relevant-paths",
        "src/t3.rs",
    ]);
    assert_eq!(vs_c, 0, "{vs_o}\n{vs_e}");
    git_in(&h.repo, &["checkout", "-q", "main"]);
    let side_receipt_bytes = fs::read(&r3_side).unwrap();

    // 1. Positive: pre-commit scoped (T001) + pre-commit full (T002) -> commit -> run-check -> resume
    //    without recreating or mutating either receipt.
    write_lf(&h.repo.join("src/t1.rs"), "pub fn t1() -> i32 { 1 }\n");
    let (v1c, v1o, v1e) = h.verify_task(&h.repo, "T001", "echo ok", "src/t1.rs");
    assert_eq!(v1c, 0, "{v1o}\n{v1e}");
    let r1 = h.receipt_path("T001");
    let r1_bytes = fs::read(&r1).unwrap();
    assert!(String::from_utf8_lossy(&r1_bytes).contains(&format!("head_sha={base_sha}")));

    git_in(&h.repo, &["add", "src/t1.rs"]);
    let (pc1_c, pc1_o, pc1_e) = h.b3(&[
        "guard",
        "precommit",
        "--repo-root",
        &wr,
        "--allowed-paths",
        "src/t1.rs",
        "--require-verify-receipt",
        &r1,
        "--expected-cmd",
        "echo ok",
        "--relevant-paths",
        "src/t1.rs",
    ]);
    assert_eq!(pc1_c, 0, "{pc1_o}\n{pc1_e}");
    git_in(&h.repo, &["commit", "-qm", "feat: T001"]);
    let c1 = h.head_sha();
    assert_eq!(fs::read(&r1).unwrap(), r1_bytes);

    write_lf(&h.repo.join("src/t2.rs"), "pub fn t2() -> i32 { 2 }\n");
    let r2 = h.receipt_path("T002");
    let (v2c, v2o, v2e) = h.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &wr,
        "--task-id",
        "T002",
        "--scope",
        "full",
        "--verify-cmd",
        "echo ok",
        "--receipt-path",
        &r2,
    ]);
    assert_eq!(v2c, 0, "{v2o}\n{v2e}");
    let r2_bytes = fs::read(&r2).unwrap();
    assert!(String::from_utf8_lossy(&r2_bytes).contains(&format!("head_sha={c1}")));

    git_in(&h.repo, &["add", "src/t2.rs"]);
    let (pc2_c, pc2_o, pc2_e) = h.b3(&[
        "guard",
        "precommit",
        "--repo-root",
        &wr,
        "--allowed-paths",
        "src/t2.rs",
        "--require-verify-receipt",
        &r2,
        "--expected-cmd",
        "echo ok",
        "--relevant-paths",
        "src/t2.rs",
    ]);
    assert_eq!(pc2_c, 0, "{pc2_o}\n{pc2_e}");
    git_in(&h.repo, &["commit", "-qm", "feat: T002"]);
    let c2 = h.head_sha();
    assert_eq!(fs::read(&r2).unwrap(), r2_bytes);

    let hdr = h.progress_header(&base_sha, "1");
    h.write_progress(&format!(
        "{hdr}{}{}{}{}",
        done_row("T001", &wr, &base_sha, "src/t1.rs", &c1, &r1, &fp1, "a1"),
        done_row("T002", &wr, &c1, "src/t2.rs", &c2, &r2, &fp2, "a2"),
        pending_row("T003", &wr, &c2, "src/t3.rs", &fp3),
        pending_row("T004", &wr, &c2, "src/t4.rs", &fp4),
    ));

    let (rc_ok, j_rc_ok, raw_rc_ok) = h.run_check_isolated_json(&[]);
    assert_eq!(rc_ok, 0, "{raw_rc_ok}");
    assert_eq!(json_str(&j_rc_ok, "status"), "RUN_OK", "{raw_rc_ok}");
    assert_eq!(
        json_str_array(&j_rc_ok, "valid_completed_work"),
        vec!["T001", "T002"]
    );
    let (res_ok, j_res_ok, raw_res_ok) = h.run_check_isolated_json(&["--resume-packet"]);
    assert_eq!(res_ok, 0, "{raw_res_ok}");
    assert_eq!(json_str(&j_res_ok, "status"), "RESUME_OK", "{raw_res_ok}");

    // Equivalent formatting + orchestration-only edits keep pre-commit receipts valid across run-check + resume.
    fs::write(
        h.repo.join(".b3/config.toml"),
        "# comment\r\n[models.tiers]\r\neconomy = \"fast\"\r\n[parallel]\r\nmax_concurrency = 2\r\n[review]\r\nbugbot = 'off'\r\n",
    )
    .unwrap();
    let (rc_eq, j_rc_eq, raw_rc_eq) = h.run_check_isolated_json(&[]);
    assert_eq!(rc_eq, 0, "{raw_rc_eq}");
    assert_eq!(json_str(&j_rc_eq, "status"), "RUN_OK", "{raw_rc_eq}");
    let (res_eq, j_res_eq, raw_res_eq) = h.run_check_isolated_json(&["--resume-packet"]);
    assert_eq!(res_eq, 0, "{raw_res_eq}");
    assert_eq!(json_str(&j_res_eq, "status"), "RESUME_OK", "{raw_res_eq}");
    write_lf(
        &h.repo.join(".b3/config.toml"),
        "[review]\nbugbot = \"off\"\n",
    );

    // 2. Exact-commit boundary stays strict (`--target-commit-sha` must reject pre-commit receipts).
    for (rcpt, scope, rels, sha) in [(&r1, "scoped", "src/t1.rs", &c1), (&r2, "full", "ALL", &c2)] {
        let (ex_c, ex_out, _) = h.b3(&[
            "guard",
            "verify-check",
            "--repo-root",
            &wr,
            "--receipt-path",
            rcpt,
            "--expected-cmd",
            "echo ok",
            "--expected-scope",
            scope,
            "--relevant-paths",
            rels,
            "--target-commit-sha",
            sha,
        ]);
        assert_eq!(ex_c, 2, "{ex_out}");
        assert!(ex_out.contains("VERIFY_STALE: head_sha="), "{ex_out}");
    }

    // 3. Negative #1: Non-ancestor receipt with identical tree hash on T003 fails ancestry check.
    git_in(&h.repo, &["checkout", "-q", "side-nc"]);
    let (vs_c, vs_o, vs_e) = h.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &wr,
        "--task-id",
        "T003",
        "--scope",
        "scoped",
        "--verify-cmd",
        "echo ok",
        "--receipt-path",
        &r3_side,
        "--relevant-paths",
        "src/t3.rs",
    ]);
    assert_eq!(vs_c, 2, "{vs_o}\n{vs_e}");
    assert!(
        format!("{vs_o}\n{vs_e}").contains("branch_mismatch(expected=main,actual=side-nc)"),
        "{vs_o}\n{vs_e}"
    );
    assert_eq!(fs::read(&r3_side).unwrap(), side_receipt_bytes);
    git_in(&h.repo, &["checkout", "-q", "main"]);
    let c3 = h.commit_file("src/t3.rs", "pub fn t3() -> i32 { 3 }\n", "feat: T003");

    h.write_progress(&format!(
        "{hdr}{}{}{}{}",
        done_row("T001", &wr, &base_sha, "src/t1.rs", &c1, &r1, &fp1, "a1"),
        done_row("T002", &wr, &c1, "src/t2.rs", &c2, &r2, &fp2, "a2"),
        done_row("T003", &wr, &c2, "src/t3.rs", &c3, &r3_side, &fp3, "a3"),
        pending_row("T004", &wr, &c3, "src/t4.rs", &fp4),
    ));
    let (nc1_rc, j_nc1_rc, raw_nc1_rc) = h.run_check_isolated_json(&[]);
    assert_eq!(nc1_rc, 2, "{raw_nc1_rc}");
    assert_eq!(
        json_str_array(&j_nc1_rc, "valid_completed_work"),
        vec!["T001", "T002"]
    );
    assert!(
        json_str_array(&j_nc1_rc, "stale_or_unproven_work")
            .iter()
            .any(|s| s.starts_with("T003:VERIFY_STALE: head_sha=")),
        "{raw_nc1_rc}"
    );
    let (nc1_res, j_nc1_res, raw_nc1_res) = h.run_check_isolated_json(&["--resume-packet"]);
    assert_eq!(nc1_res, 2, "{raw_nc1_res}");
    assert_eq!(
        json_str(&j_nc1_res, "status"),
        "RESUME_ATTENTION",
        "{raw_nc1_res}"
    );

    // 4. Negative #2: Descendant/future receipt minted at c3 bound to T001 @ c1 fails ancestry check.
    let r1_future = h.receipt_path("T001-future");
    let (vf_c, vf_o, vf_e) = h.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &wr,
        "--task-id",
        "T001",
        "--scope",
        "scoped",
        "--verify-cmd",
        "echo ok",
        "--receipt-path",
        &r1_future,
        "--relevant-paths",
        "src/t1.rs",
    ]);
    assert_eq!(vf_c, 0, "{vf_o}\n{vf_e}");
    h.write_progress(&format!(
        "{hdr}{}{}{}{}",
        done_row(
            "T001",
            &wr,
            &base_sha,
            "src/t1.rs",
            &c1,
            &r1_future,
            &fp1,
            "a1"
        ),
        done_row("T002", &wr, &c1, "src/t2.rs", &c2, &r2, &fp2, "a2"),
        pending_row("T003", &wr, &c3, "src/t3.rs", &fp3),
        pending_row("T004", &wr, &c3, "src/t4.rs", &fp4),
    ));
    let (nc2_rc, j_nc2_rc, raw_nc2_rc) = h.run_check_isolated_json(&[]);
    assert_eq!(nc2_rc, 2, "{raw_nc2_rc}");
    assert!(
        json_str_array(&j_nc2_rc, "stale_or_unproven_work")
            .iter()
            .any(|s| s.starts_with("T001:VERIFY_STALE: head_sha=")),
        "{raw_nc2_rc}"
    );
    let (nc2_res, j_nc2_res, raw_nc2_res) = h.run_check_isolated_json(&["--resume-packet"]);
    assert_eq!(nc2_res, 2, "{raw_nc2_res}");
    assert_eq!(
        json_str(&j_nc2_res, "status"),
        "RESUME_ATTENTION",
        "{raw_nc2_res}"
    );

    // 5. Negative #3: Pre-commit file drift (verified v1, mutated to v2 before commit c4).
    write_lf(&h.repo.join("src/t4.rs"), "pub fn t4() -> i32 { 4 }\n");
    let (v4_c, v4_o, v4_e) = h.verify_task(&h.repo, "T004", "echo ok", "src/t4.rs");
    assert_eq!(v4_c, 0, "{v4_o}\n{v4_e}");
    let r4 = h.receipt_path("T004");
    let c4 = h.commit_file("src/t4.rs", "pub fn t4() -> i32 { 400 }\n", "feat: T004 v2");

    h.write_progress(&format!(
        "{hdr}{}{}{}{}",
        done_row("T001", &wr, &base_sha, "src/t1.rs", &c1, &r1, &fp1, "a1"),
        done_row("T002", &wr, &c1, "src/t2.rs", &c2, &r2, &fp2, "a2"),
        pending_row("T003", &wr, &c4, "src/t3.rs", &fp3),
        done_row("T004", &wr, &c3, "src/t4.rs", &c4, &r4, &fp4, "a4"),
    ));
    let (nc3_rc, j_nc3_rc, raw_nc3_rc) = h.run_check_isolated_json(&[]);
    assert_eq!(nc3_rc, 2, "{raw_nc3_rc}");
    assert_eq!(
        json_str_array(&j_nc3_rc, "valid_completed_work"),
        vec!["T001", "T002"]
    );
    assert!(
        json_str_array(&j_nc3_rc, "stale_or_unproven_work")
            .iter()
            .any(|s| s.starts_with("T004:VERIFY_STALE: receipt=")),
        "{raw_nc3_rc}"
    );
    let (nc3_res, j_nc3_res, raw_nc3_res) = h.run_check_isolated_json(&["--resume-packet"]);
    assert_eq!(nc3_res, 2, "{raw_nc3_res}");
    assert_eq!(
        json_str(&j_nc3_res, "status"),
        "RESUME_ATTENTION",
        "{raw_nc3_res}"
    );

    // 6. Negative #4: Wrong scope & wrong command fail closed in run-check and resume.
    let r3_wrong_scope = h.receipt_path("T003-wrong-scope");
    let (ws_c, ws_o, ws_e) = h.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &wr,
        "--task-id",
        "T003",
        "--scope",
        "scoped",
        "--verify-cmd",
        "echo ok",
        "--receipt-path",
        &r3_wrong_scope,
        "--relevant-paths",
        "src/t1.rs",
    ]);
    assert_eq!(ws_c, 0, "{ws_o}\n{ws_e}");
    let r3_wrong_cmd = h.receipt_path("T003-wrong-cmd");
    let (wc_c, wc_o, wc_e) = h.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &wr,
        "--task-id",
        "T003",
        "--scope",
        "scoped",
        "--verify-cmd",
        "echo wrong",
        "--receipt-path",
        &r3_wrong_cmd,
        "--relevant-paths",
        "src/t3.rs",
    ]);
    assert_eq!(wc_c, 0, "{wc_o}\n{wc_e}");

    for (rcpt, expected_prefix) in [
        (&r3_wrong_scope, "T003:VERIFY_SCOPE_MISMATCH:"),
        (&r3_wrong_cmd, "T003:VERIFY_MISMATCH:"),
    ] {
        h.write_progress(&format!(
            "{hdr}{}{}{}{}",
            done_row("T001", &wr, &base_sha, "src/t1.rs", &c1, &r1, &fp1, "a1"),
            done_row("T002", &wr, &c1, "src/t2.rs", &c2, &r2, &fp2, "a2"),
            done_row("T003", &wr, &c2, "src/t3.rs", &c3, rcpt, &fp3, "a3"),
            pending_row("T004", &wr, &c4, "src/t4.rs", &fp4),
        ));
        let (nc4_rc, j_nc4_rc, raw_nc4_rc) = h.run_check_isolated_json(&[]);
        assert_eq!(nc4_rc, 2, "{raw_nc4_rc}");
        assert!(
            json_str_array(&j_nc4_rc, "stale_or_unproven_work")
                .iter()
                .any(|s| s.starts_with(expected_prefix)),
            "expected {expected_prefix} in {raw_nc4_rc}"
        );
        let (nc4_res, j_nc4_res, raw_nc4_res) = h.run_check_isolated_json(&["--resume-packet"]);
        assert_eq!(nc4_res, 2, "{raw_nc4_res}");
        assert_eq!(
            json_str(&j_nc4_res, "status"),
            "RESUME_ATTENTION",
            "{raw_nc4_res}"
        );
    }

    // 7. Negative #5: Ignored config semantic mutation stales both pre-commit scoped & full receipts,
    //    triggering reconcile_evidence, and restoring config recovers cleanly.
    h.write_progress(&format!(
        "{hdr}{}{}{}{}",
        done_row("T001", &wr, &base_sha, "src/t1.rs", &c1, &r1, &fp1, "a1"),
        done_row("T002", &wr, &c1, "src/t2.rs", &c2, &r2, &fp2, "a2"),
        pending_row("T003", &wr, &c4, "src/t3.rs", &fp3),
        pending_row("T004", &wr, &c4, "src/t4.rs", &fp4),
    ));
    write_lf(
        &h.repo.join(".b3/config.toml"),
        "[Review]\nbugbot = \"off\"\n",
    );
    let (cfg_rc, j_cfg_rc, raw_cfg_rc) = h.run_check_isolated_json(&[]);
    assert_eq!(cfg_rc, 2, "{raw_cfg_rc}");
    let stale_cfg = json_str_array(j_cfg_rc.get("evidence").unwrap(), "stale");
    for tid in ["T001:VERIFY_STALE", "T002:VERIFY_STALE"] {
        assert!(stale_cfg.iter().any(|s| s.starts_with(tid)), "{raw_cfg_rc}");
    }
    let (cfg_res, j_cfg_res, raw_cfg_res) = h.run_check_isolated_json(&["--resume-packet"]);
    assert_eq!(cfg_res, 2, "{raw_cfg_res}");
    assert_eq!(json_str(&j_cfg_res, "status"), "RESUME_ATTENTION");
    assert_eq!(json_str(&j_cfg_res, "next_action"), "reconcile_evidence");

    write_lf(
        &h.repo.join(".b3/config.toml"),
        "[review]\nbugbot = \"off\"\n",
    );
    let (rec_rc, j_rec_rc, raw_rec_rc) = h.run_check_isolated_json(&[]);
    assert_eq!(rec_rc, 0, "{raw_rec_rc}");
    assert_eq!(json_str(&j_rec_rc, "status"), "RUN_OK", "{raw_rec_rc}");
    assert_eq!(
        json_str_array(&j_rec_rc, "valid_completed_work"),
        vec!["T001", "T002"]
    );
    let (rec_res, j_rec_res, raw_rec_res) = h.run_check_isolated_json(&["--resume-packet"]);
    assert_eq!(rec_res, 0, "{raw_rec_res}");
    assert_eq!(json_str(&j_rec_res, "status"), "RESUME_OK", "{raw_rec_res}");
}

#[cfg(target_os = "linux")]
fn check_distinct_current_runs(first: &str, second: &str) {
    let h = RunHarness::new("pr101r9-pointers", "ship");
    let a = h.add_worktree(first, "feat/pr101r9-first");
    let b = h.add_worktree(second, "feat/pr101r9-second");
    let state = h.state_dir.to_str().unwrap();
    let env = [("B3_STATE_DIR", state)];
    let resolve = |root: &Path, arg: &str| {
        run_b3_env(
            &["guard", "resolve-run", "--repo-root", arg],
            Some(root),
            &env,
            &[],
        )
    };
    let (_, active_a) = RunHarness::create_run(&a, &h.state_dir, "ship", "alpha");

    // Using "." here isolates pointer-key construction from CLI argument trimming.
    let (code, out, err) = resolve(&b, ".");
    assert_ne!(code, 0, "B inherited A's current run: {out}\n{err}");
    assert!(format!("{out} {err}").contains("NO_ACTIVE_RUN"));

    let (_, active_b) = RunHarness::create_run(&b, &h.state_dir, "ship", "beta");
    assert_ne!(active_a, active_b);
    assert_eq!(active_a.parent(), active_b.parent());
    for (root, expected) in [(&a, &active_a), (&b, &active_b)] {
        for arg in [".", root.to_str().unwrap()] {
            let (code, out, err) = resolve(root, arg);
            assert_eq!(code, 0, "{out}\n{err}");
            assert_eq!(Path::new(out.trim()), expected.as_path());
        }
    }
}

#[cfg(target_os = "linux")]
#[test]
fn pr101r9_current_run_preserves_trailing_space() {
    check_distinct_current_runs("case", "case ");
}

#[cfg(target_os = "linux")]
#[test]
fn pr101r9_current_run_preserves_literal_backslash() {
    check_distinct_current_runs("slash/leaf", r"slash\leaf");
}

#[test]
fn pr101r9_stale_progress_cannot_grant_a_second_receipt_writer() {
    let h = RunHarness::new("pr101r9-writer", "ship");
    h.commit_file("src/owner.rs", "pub fn f() {}\n", "seed verification path");
    let stale = h.add_worktree("previous", "feat/pr101r9-previous");
    let active = h.add_worktree("assigned", "feat/pr101r9-assigned");
    let fp = "a".repeat(64);
    let (code, out, err) = h.dispatch_record(
        "T001",
        "agent-a",
        "1",
        &fp,
        "ISOLATED_WRITES",
        &active,
        "src/owner.rs",
        "",
    );
    assert_eq!(code, 0, "{out}\n{err}");
    let progress = |root: &Path| {
        h.write_progress(&format!(
            "# Progress\n- run_id: {}\n- run_status: running\n\n## Tasks\n\
             | id | status | mode | worker_root | impl_agent | dispatch_plan_version | dispatch_fingerprint |\n\
             |---|---|---|---|---|---|---|\n\
             | T001 | in_progress | ISOLATED_WRITES | {} | agent-a | 1 | {fp} |\n",
            h.run_id,
            root.display()
        ));
    };
    let receipt = h.receipt_path("T001");
    let log = h.run_dir.join("logs/T001.log");
    let verbose_cmd = if cfg!(windows) {
        "1..80 | ForEach-Object { Write-Output \"ok-$_\" }"
    } else {
        "i=1; while [ $i -le 80 ]; do echo \"ok-$i\"; i=$((i+1)); done"
    };
    let verify = |root: &Path| {
        h.b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            root.to_str().unwrap(),
            "--task-id",
            "T001",
            "--verify-cmd",
            verbose_cmd,
            "--receipt-path",
            &receipt,
            "--log-path",
            log.to_str().unwrap(),
            "--relevant-paths",
            "src/owner.rs",
        ])
    };
    progress(&stale);
    let (code, out, err) = verify(&stale);
    assert_ne!(code, 0, "stale worker wrote a receipt: {out}\n{err}");
    assert!(format!("{out} {err}").contains("STATE_OWNERSHIP"));
    assert!(!Path::new(&receipt).exists() && !log.exists());

    progress(&active);
    let (code, out, err) = verify(&active);
    assert_eq!(code, 0, "{out}\n{err}");
    assert!(Path::new(&receipt).is_file() && log.is_file());
}

#[test]
fn post101_a07_parent_verification_is_not_a_worker_assignment() {
    let h = RunHarness::new("post101-a07", "ship");
    h.commit_file("src/item.rs", "pub fn f() {}\n", "seed");
    let (code, out, err) = h.dispatch_shared("T001", "w1", "1", &"1".repeat(64), "src/item.rs");
    assert_eq!(code, 0, "{out}\n{err}");
    let root = h.repo_str();
    let receipt = h.receipt_path("full");
    let args = [
        "guard",
        "verify-run",
        "--repo-root",
        &root,
        "--scope",
        "full",
        "--task-id",
        "full",
        "--verify-cmd",
        "echo ok",
        "--receipt-path",
        &receipt,
    ];
    let (code, out, err) = h.b3_with_env(&args, &[("B3_SUBAGENT", "1")], &[]);
    assert_ne!(code, 0, "worker wrote parent evidence: {out}\n{err}");
    assert!(format!("{out} {err}").contains("STATE_OWNERSHIP"));
    assert!(!Path::new(&receipt).exists());
    let (code, out, err) = h.dispatch_exit("T001", "w1", true, "completed");
    assert_eq!(code, 0, "{out}\n{err}");
    let (code, out, err) = h.b3_with_env(&args, &[], &["B3_SUBAGENT", "B3_PR_MUTATION_ROLE"]);
    assert_eq!(code, 0, "{out}\n{err}");
    assert!(Path::new(&receipt).is_file());
}

#[test]
fn post101_a08_two_runs_cannot_reserve_the_same_isolated_worker() {
    let mut h = RunHarness::new("post101-a08", "ship");
    h.commit_file("src/item.rs", "pub fn f() {}\n", "seed");
    let other = h.add_worktree("other", "feat/post101-other");
    let worker = h.add_worktree("worker", "feat/post101-worker");
    let (other_id, other_dir) = RunHarness::create_run(&other, &h.state_dir, "ship", "other");
    let reserve = |owner: &RunHarness, agent: &str| {
        owner.dispatch_record(
            "T001",
            agent,
            "1",
            &"a".repeat(64),
            "ISOLATED_WRITES",
            &worker,
            "src/item.rs",
            "",
        )
    };
    let (code, out, err) = reserve(&h, "w1");
    assert_eq!(code, 0, "{out}\n{err}");
    let mut switch = (other, other_id, other_dir);
    let swap_run = |h: &mut RunHarness, other: &mut (PathBuf, String, PathBuf)| {
        std::mem::swap(&mut h.repo, &mut other.0);
        std::mem::swap(&mut h.run_id, &mut other.1);
        std::mem::swap(&mut h.run_dir, &mut other.2);
    };
    swap_run(&mut h, &mut switch);
    let (code, out, err) = reserve(&h, "w2");
    assert_ne!(code, 0, "duplicate reservation: {out}\n{err}");
    swap_run(&mut h, &mut switch);
    let (code, out, err) = h.dispatch_exit("T001", "w1", true, "completed");
    assert_eq!(code, 0, "{out}\n{err}");
    swap_run(&mut h, &mut switch);
    let (code, out, err) = reserve(&h, "w2");
    assert_eq!(
        code, 0,
        "worker should be available after exit: {out}\n{err}"
    );
}

#[test]
fn post101_a10_detect_staging_during_verification_preserve_later_staging() {
    let h = RunHarness::new("post101-a10-stage", "ship");
    let file = "src/item.rs";
    h.commit_file(file, "pub fn f() {}\n", "seed");
    write_lf(&h.repo.join(file), "pub fn f() { let _ = 1; }\n");
    let (code, out, err) = h.verify_task(&h.repo, "T001", "echo ok", file);
    assert_eq!(code, 0, "{out}\n{err}");
    git_in(&h.repo, &["add", "--", file]);
    let (code, out, err) = h.b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        &h.repo_str(),
        "--receipt-path",
        &h.receipt_path("T001"),
        "--expected-cmd",
        "echo ok",
        "--expected-scope",
        "scoped",
        "--relevant-paths",
        file,
    ]);
    assert_eq!(code, 0, "later staging of verified bytes: {out}\n{err}");
    git_in(&h.repo, &["restore", "--staged", "--", file]);
    let (code, out, err) = h.verify_task(&h.repo, "T002", "git add -- src/item.rs", file);
    assert_eq!(git_in(&h.repo, &["diff", "--cached", "--name-only"]), file);
    assert_ne!(code, 0, "index changed during verification: {out}\n{err}");
    assert!(format!("{out} {err}").contains("VERIFY_INPUT_MUTATED"));
}

#[test]
fn post101_a10_reused_receipt_survives_pruning_source_run() {
    let h = RunHarness::new("post101-a10-log", "ship");
    h.commit_file("src/item.rs", "pub fn f() {}\n", "seed");
    let cmd = if cfg!(windows) {
        "1..80 | ForEach-Object { Write-Output \"ok-$_\" }"
    } else {
        "i=1; while [ $i -le 80 ]; do echo \"ok-$i\"; i=$((i+1)); done"
    };
    let src = h.receipt_path("T001");
    let (code, out, err) = h.verify_task(&h.repo, "T001", cmd, "src/item.rs");
    assert_eq!(code, 0, "{out}\n{err}");
    let original_log = fs::read(format!("{src}.log")).unwrap();
    assert!(!original_log.is_empty());
    h.write_progress(&format!(
        "# Progress\n- run_id: {}\n- run_status: PASS\n",
        h.run_id
    ));

    let (_, dir) = RunHarness::create_run(&h.repo, &h.state_dir, "ship", "destination");
    let dst = dir.join("evidence/T001.verify");
    let root = h.repo_str();
    let (code, out, err) = h.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &root,
        "--task-id",
        "T001",
        "--verify-cmd",
        cmd,
        "--receipt-path",
        dst.to_str().unwrap(),
        "--relevant-paths",
        "src/item.rs",
        "--reuse-from",
        &src,
    ]);
    assert_eq!(code, 0, "{out}\n{err}");
    assert!(out.contains("VERIFY_REUSED"), "{out}");
    assert_eq!(fs::read(format!("{src}.log")).unwrap(), original_log);
    let (code, out, err) = h.b3(&["guard", "prune", "--repo-root", &root, "--keep", "0"]);
    assert_eq!(code, 0, "{out}\n{err}");
    assert!(
        !h.run_dir.exists(),
        "source run must be pruned for this test"
    );

    let (code, out, err) = h.b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        &root,
        "--receipt-path",
        dst.to_str().unwrap(),
        "--expected-cmd",
        cmd,
        "--expected-scope",
        "scoped",
        "--relevant-paths",
        "src/item.rs",
    ]);
    assert_eq!(code, 0, "destination depends on pruned run: {out}\n{err}");
    let raw = fs::read_to_string(&dst).unwrap();
    let log = raw
        .lines()
        .find_map(|s| s.strip_prefix("log_path="))
        .unwrap();
    assert_eq!(fs::read(log).unwrap(), original_log);
}

#[test]
fn post101_a07_controls_assigned_worker_readonly_and_idle_completed_worktree_reuse() {
    let h = RunHarness::new("post101-a07-ctrl", "ship");
    h.commit_file("src/a.rs", "pub fn a() {}\n", "seed a");
    h.commit_file("src/b.rs", "pub fn b() {}\n", "seed b");
    write_lf(
        &h.repo.join(".b3/config.toml"),
        "[parallel]\nmax_concurrency = 4\n",
    );
    write_lf(
        &h.run_dir.join("master-plan.md"),
        "# Master Plan\n\n## Tasks\n\
         | id | title | deps | scope | verify |\n|---|---|---|---|---|\n\
         | T001 | Task 1 | - | src/a.rs | echo ok |\n\
         | T002 | Task 2 | - | src/b.rs | echo ok |\n\
         | R001 | Review | - | - | echo ok |\n",
    );
    let fp = "2".repeat(64);
    assert_eq!(h.dispatch_shared("T001", "w1", "1", &fp, "src/a.rs").0, 0);
    assert_eq!(
        h.dispatch_record(
            "R001",
            "rev1",
            "1",
            &fp,
            "SHARED_READ_ONLY",
            &h.repo,
            "",
            "src/b.rs",
        )
        .0,
        0
    );

    let root = h.repo_str();
    let t1_rec = h.receipt_path("T001");
    let t2_rec = h.receipt_path("T002");
    let r1_rec = h.receipt_path("R001");
    let full_rec = h.receipt_path("full");

    // 1. Positive: same-worktree assigned subagent writes its own task receipt T001.
    let (c_ok, o_ok, e_ok) = h.b3_with_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &root,
            "--task-id",
            "T001",
            "--verify-cmd",
            "echo ok",
            "--receipt-path",
            &t1_rec,
            "--relevant-paths",
            "src/a.rs",
        ],
        &[("B3_SUBAGENT", "1")],
        &[],
    );
    assert_eq!(c_ok, 0, "assigned worker blocked on T001: {o_ok}\n{e_ok}");
    assert!(Path::new(&t1_rec).is_file());

    // 2. Negative: same-worktree subagent cannot write unassigned T002, SHARED_READ_ONLY R001, or omitted-task full.verify.
    for (bad_tid, bad_rec, label) in [
        (Some("T002"), t2_rec.as_str(), "unassigned T002"),
        (Some("R001"), r1_rec.as_str(), "SHARED_READ_ONLY R001"),
        (None, full_rec.as_str(), "omitted --task-id full.verify"),
    ] {
        let mut args = vec![
            "guard",
            "verify-run",
            "--repo-root",
            &root,
            "--verify-cmd",
            "echo ok",
            "--receipt-path",
            bad_rec,
        ];
        if let Some(tid) = bad_tid {
            args.extend(["--task-id", tid]);
        }
        let (c_bad, o_bad, e_bad) = h.b3_with_env(&args, &[("B3_SUBAGENT", "1")], &[]);
        assert_ne!(c_bad, 0, "{label} unexpectedly allowed: {o_bad}\n{e_bad}");
        assert!(format!("{o_bad} {e_bad}").contains("STATE_OWNERSHIP"));
    }

    // 2b. Positive (F07): parent (!B3_SUBAGENT) CAN write run-level full.verify while worker T001 is still active.
    let (c_pfull, o_pfull, e_pfull) = h.b3_with_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &root,
            "--scope",
            "full",
            "--task-id",
            "full",
            "--verify-cmd",
            "echo ok",
            "--receipt-path",
            &full_rec,
        ],
        &[],
        &["B3_SUBAGENT", "B3_PR_MUTATION_ROLE"],
    );
    assert_eq!(
        c_pfull, 0,
        "parent blocked on full.verify while worker active: {o_pfull}\n{e_pfull}"
    );
    assert!(Path::new(&full_rec).is_file());

    // 3. Linked worktree with a completed (`PASS`) historical run is reusable as an isolated worker,
    // whereas a linked worktree with an active `running` run remains blocked.
    let wt_idle = h.add_worktree("wt-idle", "feat/post101-a07-idle");
    let (old_id, old_dir) = RunHarness::create_run(&wt_idle, &h.state_dir, "ship", "old");
    write_lf(
        &old_dir.join("progress.md"),
        &format!("# Progress\n- run_id: {old_id}\n- run_status: PASS\n"),
    );
    let wt_busy = h.add_worktree("wt-busy", "feat/post101-a07-busy");
    let (busy_id, busy_dir) = RunHarness::create_run(&wt_busy, &h.state_dir, "ship", "busy");
    write_lf(
        &busy_dir.join("progress.md"),
        &format!("# Progress\n- run_id: {busy_id}\n- run_status: running\n"),
    );

    let (c_busy, o_busy, e_busy) = h.verify_task(&wt_busy, "T002", "echo ok", "src/b.rs");
    assert_ne!(
        c_busy, 0,
        "busy peer wrote parent evidence: {o_busy}\n{e_busy}"
    );
    assert!(format!("{o_busy} {e_busy}").contains("STATE_OWNERSHIP"));

    assert_eq!(
        h.dispatch_record(
            "T002",
            "w2",
            "1",
            &fp,
            "ISOLATED_WRITES",
            &wt_idle,
            "src/b.rs",
            "",
        )
        .0,
        0
    );
    // The idle historical run may not acquire verification work while this
    // worktree is legitimately reserved to the delegated writer.
    let marker = h.tmp.path.join("reserved-worktree-child");
    let marker_s = marker.to_string_lossy().replace('\\', "/");
    let probe_cmd = if cfg!(windows) {
        format!(
            "New-Item -ItemType File -Path '{}' | Out-Null",
            marker_s.replace('\'', "''")
        )
    } else {
        format!("touch '{}'", marker_s.replace('\'', "'\\''"))
    };
    let old_receipt = old_dir.join("evidence/historical.verify");
    let (blocked_rc, blocked_out, blocked_err) = h.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        wt_idle.to_str().unwrap(),
        "--scope",
        "full",
        "--verify-cmd",
        &probe_cmd,
        "--receipt-path",
        old_receipt.to_str().unwrap(),
        "--reuse-from",
        "auto",
    ]);
    assert_ne!(blocked_rc, 0, "{blocked_out} {blocked_err}");
    assert!(
        format!("{blocked_out} {blocked_err}").contains("actively reserved by dispatch"),
        "{blocked_out} {blocked_err}"
    );
    assert!(!marker.exists(), "denied verification did not execute");
    assert!(!old_receipt.exists());
    let (c_idle, o_idle, e_idle) = h.verify_task(&wt_idle, "T002", "echo ok", "src/b.rs");
    assert_eq!(
        c_idle, 0,
        "completed-idle worktree blocked as delegated worker: {o_idle}\n{e_idle}"
    );
    assert!(Path::new(&t2_rec).is_file());
}

#[test]
fn post101_a08_controls_cross_namespace_live_owner_and_concurrent_process_race() {
    let h = RunHarness::new("post101-a08-ctrl", "ship");
    h.commit_file("src/item.rs", "pub fn f() {}\n", "seed");
    let other = h.add_worktree("other-ns", "feat/post101-a08-other");
    let worker = h.add_worktree("worker-ns", "feat/post101-a08-worker");
    let (res_id, res_dir) = RunHarness::create_run(&other, &h.state_dir, "research-ship", "resrun");
    write_lf(
        &res_dir.join("progress.md"),
        &format!("# Progress\n- run_id: {res_id}\n- run_status: running\n"),
    );
    let fp = "b".repeat(64);

    // 1. Negative: `ship` run cannot reserve `other` (ISOLATED_WRITES or SHARED_DISJOINT_WRITES)
    //    while `other` actively owns a live `research-ship` run.
    for mode in ["ISOLATED_WRITES", "SHARED_DISJOINT_WRITES"] {
        let (c_own, o_own, e_own) =
            h.dispatch_record("T001", "w-own", "1", &fp, mode, &other, "src/item.rs", "");
        assert_ne!(
            c_own, 0,
            "reserved live run owner ({mode}): {o_own}\n{e_own}"
        );
        assert!(
            format!("{o_own} {e_own}").contains("DISPATCH_CONFLICT"),
            "{o_own}\n{e_own}"
        );
    }

    // 2. Concurrent multi-process race between `ship` (h.repo) and `research-ship` (other) targeting `worker`:
    // exactly one child wins and the other fails with DISPATCH_CONFLICT.
    let bin = common::b3_bin().to_string();
    let sd_a = h.state_dir.to_str().unwrap().to_string();
    let sd_b = sd_a.clone();
    let root_a = h.repo_str();
    let root_b = other.to_str().unwrap().to_string();
    let worker_a = worker.to_str().unwrap().to_string();
    let worker_b = worker_a.clone();
    let fp_a = fp.clone();
    let fp_b = fp.clone();
    let bar = std::sync::Arc::new(std::sync::Barrier::new(2));
    let bar_a = std::sync::Arc::clone(&bar);
    let bar_b = std::sync::Arc::clone(&bar);
    let t_a = std::thread::spawn(move || {
        bar_a.wait();
        std::process::Command::new(&bin)
            .args([
                "guard",
                "run-dispatch",
                "--repo-root",
                &root_a,
                "--namespace",
                "ship",
                "--action",
                "record",
                "--task-id",
                "T001",
                "--agent-id",
                "w-ship",
                "--plan-version",
                "1",
                "--fingerprint",
                &fp_a,
                "--mode",
                "ISOLATED_WRITES",
                "--worker-root",
                &worker_a,
                "--write-paths",
                "src/item.rs",
            ])
            .env("B3_STATE_DIR", &sd_a)
            .env_remove("B3_SUBAGENT")
            .env_remove("B3_PR_MUTATION_ROLE")
            .output()
            .unwrap()
    });
    let bin2 = common::b3_bin().to_string();
    let t_b = std::thread::spawn(move || {
        bar_b.wait();
        std::process::Command::new(&bin2)
            .args([
                "guard",
                "run-dispatch",
                "--repo-root",
                &root_b,
                "--namespace",
                "research-ship",
                "--action",
                "record",
                "--task-id",
                "U001",
                "--agent-id",
                "w-res",
                "--plan-version",
                "1",
                "--fingerprint",
                &fp_b,
                "--mode",
                "ISOLATED_WRITES",
                "--worker-root",
                &worker_b,
                "--write-paths",
                "src/item.rs",
                "--stage",
                "C",
            ])
            .env("B3_STATE_DIR", &sd_b)
            .env_remove("B3_SUBAGENT")
            .env_remove("B3_PR_MUTATION_ROLE")
            .output()
            .unwrap()
    });
    let out_a = t_a.join().unwrap();
    let out_b = t_b.join().unwrap();
    let ok_a = out_a.status.success();
    let ok_b = out_b.status.success();
    let msg_a = format!(
        "{}{}",
        String::from_utf8_lossy(&out_a.stdout),
        String::from_utf8_lossy(&out_a.stderr)
    );
    let msg_b = format!(
        "{}{}",
        String::from_utf8_lossy(&out_b.stdout),
        String::from_utf8_lossy(&out_b.stderr)
    );
    assert_ne!(
        ok_a, ok_b,
        "expected exactly one winner: ship={msg_a:?} res={msg_b:?}"
    );
    if ok_a {
        assert!(msg_b.contains("DISPATCH_CONFLICT"), "{msg_b}");
        assert_eq!(h.dispatch_exit("T001", "w-ship", true, "completed").0, 0);
        let (c_retry, o_retry, e_retry) = h.b3(&[
            "guard",
            "run-dispatch",
            "--repo-root",
            other.to_str().unwrap(),
            "--namespace",
            "research-ship",
            "--action",
            "record",
            "--task-id",
            "U001",
            "--agent-id",
            "w-res",
            "--plan-version",
            "1",
            "--fingerprint",
            &fp,
            "--mode",
            "ISOLATED_WRITES",
            "--worker-root",
            worker.to_str().unwrap(),
            "--write-paths",
            "src/item.rs",
            "--stage",
            "C",
        ]);
        assert_eq!(
            c_retry, 0,
            "research-ship blocked after ship exit: {o_retry}\n{e_retry}"
        );
    } else {
        assert!(msg_a.contains("DISPATCH_CONFLICT"), "{msg_a}");
        let (c_ex, o_ex, e_ex) = h.b3(&[
            "guard",
            "run-dispatch",
            "--repo-root",
            other.to_str().unwrap(),
            "--namespace",
            "research-ship",
            "--action",
            "exit",
            "--task-id",
            "U001",
            "--agent-id",
            "w-res",
            "--host-confirmed",
            "--outcome",
            "completed",
        ]);
        assert_eq!(c_ex, 0, "{o_ex}\n{e_ex}");
        let (c_retry, o_retry, e_retry) = h.dispatch_record(
            "T001",
            "w-ship",
            "1",
            &fp,
            "ISOLATED_WRITES",
            &worker,
            "src/item.rs",
            "",
        );
        assert_eq!(
            c_retry, 0,
            "ship blocked after research-ship exit: {o_retry}\n{e_retry}"
        );
    }

    // 3. F01: While `worker` is actively reserved by a write dispatch, `new-run` and `resolve-run --set-current`
    //    on `worker` must fail closed across both namespaces.
    for ns in ["ship", "research-ship"] {
        let (c_nr, o_nr, e_nr) = h.b3(&[
            "guard",
            "new-run",
            "--repo-root",
            worker.to_str().unwrap(),
            "--slug",
            "hijack",
            "--namespace",
            ns,
        ]);
        assert_ne!(
            c_nr, 0,
            "new-run ({ns}) succeeded on actively reserved worker: {o_nr}\n{e_nr}"
        );
        assert!(format!("{o_nr} {e_nr}").contains("actively reserved by dispatch"));
    }
    for (ns, rid) in [
        ("ship", h.run_id.as_str()),
        ("research-ship", res_id.as_str()),
    ] {
        let (c_ad, o_ad, e_ad) = h.b3(&[
            "guard",
            "resolve-run",
            "--repo-root",
            worker.to_str().unwrap(),
            "--namespace",
            ns,
            "--run-id",
            rid,
            "--set-current",
        ]);
        assert_ne!(
            c_ad, 0,
            "adopt-run ({ns}) succeeded on actively reserved worker: {o_ad}\n{e_ad}"
        );
        assert!(
            format!("{o_ad} {e_ad}").contains("actively reserved by dispatch"),
            "{ns}: {o_ad}\n{e_ad}"
        );
    }
}

#[test]
fn post101_a09_controls_standalone_cross_namespace_and_unmerged_integrated_row() {
    let h = RunHarness::new("post101-a09-ctrl", "ship");
    let base_sha = h.commit_file("src/item.rs", "pub fn f() {}\n", "seed");
    let wt_res_owner = h.add_worktree("wt-res-owner", "feat/post101-a09-res");
    let wt_unmerged = h.add_worktree("wt-unmerged", "feat/post101-a09-unmerged");
    let wt_empty_sha = h.add_worktree("wt-empty-sha", "feat/post101-a09-empty");
    let wt_standalone = h.add_worktree("wt-standalone", "feat/post101-a09-standalone");

    // `wt_res_owner` actively owns a live `research-ship` run while sitting clean at base_sha.
    let (res_id, res_dir) =
        RunHarness::create_run(&wt_res_owner, &h.state_dir, "research-ship", "live");
    write_lf(
        &res_dir.join("progress.md"),
        &format!("# Progress\n- run_id: {res_id}\n- run_status: running\n"),
    );

    // `wt_unmerged` produces a commit, resets back to base_sha, while progress.md falsely says `integrated`;
    // `wt_empty_sha` claims `ISOLATED_WRITES` + `integrated` with `commit_shas = none`.
    let unmerged_sha =
        RunHarness::commit_file_in(&wt_unmerged, "src/u.rs", "pub fn u() {}\n", "unmerged");
    git_in(&wt_unmerged, &["reset", "--hard", &base_sha]);
    h.write_progress(&format!(
        "# Progress\n- run_id: {}\n- run_status: running\n\n## Tasks\n\
         | id | status | mode | worker_root | commit_shas | integration |\n|---|---|---|---|---|---|\n\
         | T001 | completed | ISOLATED_WRITES | {} | {unmerged_sha} | integrated |\n\
         | T002 | completed | ISOLATED_WRITES | {} | none | integrated |\n",
        h.run_id,
        wt_unmerged.display(),
        wt_empty_sha.display()
    ));

    // 1. Run-targeted check-worktree from `h.repo` (`ship`): neither `wt_res_owner` nor `wt_unmerged` may be cleanup_candidate.
    let (_, ho, he) = h.b3(&[
        "guard",
        "check-worktree",
        "--health",
        "--repo-root",
        &h.repo_str(),
        "--format",
        "json",
    ]);
    let jh = parse_json(&ho).unwrap_or_else(|e| panic!("{e}: {ho}\n{he}"));
    let entries = jh.get("entries").and_then(JsonValue::as_array).unwrap();
    fn find_wt<'a>(ents: &'a [JsonValue], leaf: &str) -> &'a JsonValue {
        ents.iter()
            .find(|e| json_str(e, "root").to_ascii_lowercase().ends_with(leaf))
            .unwrap_or_else(|| panic!("missing {leaf}"))
    }
    assert_eq!(
        json_bool(find_wt(entries, "wt-res-owner"), "cleanup_candidate"),
        Some(false)
    );
    assert_eq!(
        json_str(find_wt(entries, "wt-res-owner"), "class"),
        "active_owned"
    );
    assert_eq!(
        json_bool(find_wt(entries, "wt-unmerged"), "cleanup_candidate"),
        Some(false)
    );
    assert_eq!(
        json_str(find_wt(entries, "wt-unmerged"), "class"),
        "dirty_or_unintegrated"
    );
    assert_eq!(
        json_bool(find_wt(entries, "wt-empty-sha"), "cleanup_candidate"),
        Some(false)
    );
    assert_eq!(
        json_str(find_wt(entries, "wt-empty-sha"), "class"),
        "dirty_or_unintegrated"
    );

    // 2. Standalone check-worktree from `wt_standalone` (which owns NO run):
    //    `wt_res_owner`, `h.repo`, `wt_unmerged`, and `wt_empty_sha` all remain protected.
    let (_, so, se) = h.b3(&[
        "guard",
        "check-worktree",
        "--health",
        "--repo-root",
        wt_standalone.to_str().unwrap(),
        "--format",
        "json",
    ]);
    let js = parse_json(&so).unwrap_or_else(|e| panic!("{e}: {so}\n{se}"));
    let s_entries = js.get("entries").and_then(JsonValue::as_array).unwrap();
    for active_leaf in ["wt-res-owner", "repo"] {
        assert_eq!(
            json_bool(find_wt(s_entries, active_leaf), "cleanup_candidate"),
            Some(false)
        );
        assert_eq!(
            json_str(find_wt(s_entries, active_leaf), "class"),
            "active_owned"
        );
    }
    for unint_leaf in ["wt-unmerged", "wt-empty-sha"] {
        assert_eq!(
            json_bool(find_wt(s_entries, unint_leaf), "cleanup_candidate"),
            Some(false)
        );
        assert_eq!(
            json_str(find_wt(s_entries, unint_leaf), "class"),
            "dirty_or_unintegrated"
        );
    }
}

#[test]
fn post101_a10_controls_unstaging_ancestor_revert_and_cross_run_foreign_log_guard() {
    let h = RunHarness::new("post101-a10-ctrl", "ship");
    let file = "src/item.rs";
    h.commit_file(file, "pub fn f() {}\n", "seed");

    // 1. A10a: Unstaging (`git restore --staged`) during verify-run is also VERIFY_INPUT_MUTATED.
    write_lf(&h.repo.join(file), "pub fn f() { let _ = 1; }\n");
    git_in(&h.repo, &["add", "--", file]);
    let (c_un, o_un, e_un) =
        h.verify_task(&h.repo, "T001", "git restore --staged -- src/item.rs", file);
    assert_ne!(c_un, 0, "unstaging during verify passed: {o_un}\n{e_un}");
    assert!(format!("{o_un} {e_un}").contains("VERIFY_INPUT_MUTATED"));

    // 2. A10a: Clean receipt at C1 stays VERIFY_VALID across unrelated commit C2,
    //    but becomes VERIFY_STALE when C3 modifies `src/item.rs` and WT dirtily reverts to C1.
    git_in(&h.repo, &["checkout", "--", file]);
    let (c_clean, o_clean, e_clean) = h.verify_task(&h.repo, "T002", "echo ok", file);
    assert_eq!(c_clean, 0, "{o_clean}\n{e_clean}");
    let r2 = h.receipt_path("T002");
    h.commit_file("src/unrelated.rs", "pub fn u() {}\n", "unrelated C2");
    let (c_rel, o_rel, e_rel) = h.b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        &h.repo_str(),
        "--receipt-path",
        &r2,
        "--expected-cmd",
        "echo ok",
        "--expected-scope",
        "scoped",
        "--relevant-paths",
        file,
    ]);
    assert_eq!(
        c_rel, 0,
        "unrelated commit invalidated receipt: {o_rel}\n{e_rel}"
    );

    h.commit_file(file, "pub fn f() { let _ = 2; }\n", "watched C3");
    write_lf(&h.repo.join(file), "pub fn f() {}\n");
    let (c_rev, o_rev, e_rev) = h.b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        &h.repo_str(),
        "--receipt-path",
        &r2,
        "--expected-cmd",
        "echo ok",
        "--expected-scope",
        "scoped",
        "--relevant-paths",
        file,
    ]);
    assert_eq!(
        c_rev, 2,
        "dirty revert passed verify-check: {o_rev}\n{e_rev}"
    );
    assert!(format!("{o_rev} {e_rev}").contains("VERIFY_STALE"));
    git_in(&h.repo, &["checkout", "--", file]);

    // 2b. F05 / SEC-02: Implicit manifest (`Cargo.toml`) committed then dirtily reverted in WT
    //     invalidates scoped `verify-check`, and unstaged `Cargo.toml` blocks `precommit`.
    h.commit_file(
        "Cargo.toml",
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n",
        "seed manifest",
    );
    assert_eq!(h.verify_task(&h.repo, "T002m", "echo ok", file).0, 0);
    let r2m = h.receipt_path("T002m");
    h.commit_file(
        "Cargo.toml",
        "[package]\nname = \"demo\"\nversion = \"0.2.0\"\n",
        "bump manifest",
    );
    write_lf(
        &h.repo.join("Cargo.toml"),
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n",
    );
    let (c_mrev, o_mrev, e_mrev) = h.b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        &h.repo_str(),
        "--receipt-path",
        &r2m,
        "--expected-cmd",
        "echo ok",
        "--expected-scope",
        "scoped",
        "--relevant-paths",
        file,
    ]);
    assert_eq!(
        c_mrev, 2,
        "dirty manifest revert passed scoped verify-check: {o_mrev}\n{e_mrev}"
    );
    assert!(format!("{o_mrev} {e_mrev}").contains("VERIFY_STALE"));

    write_lf(&h.repo.join(file), "pub fn f() { let _ = 3; }\n");
    assert_eq!(h.verify_task(&h.repo, "T002p", "echo ok", file).0, 0);
    let r2p = h.receipt_path("T002p");
    git_in(&h.repo, &["add", "--", file]);
    let (c_pc, o_pc, e_pc) = h.b3(&[
        "guard",
        "precommit",
        "--repo-root",
        &h.repo_str(),
        "--allowed-paths",
        file,
        "--require-verify-receipt",
        &r2p,
        "--expected-cmd",
        "echo ok",
        "--relevant-paths",
        file,
    ]);
    assert_ne!(
        c_pc, 0,
        "precommit allowed unstaged manifest in receipt scope: {o_pc}\n{e_pc}"
    );
    assert!(
        format!("{o_pc} {e_pc}").contains("Cargo.toml"),
        "{o_pc}\n{e_pc}"
    );
    git_in(&h.repo, &["reset", "--hard", "HEAD"]);

    // 3. A10b + F06 / SEC-03: Cross-run reuse into `<run2>` cannot overwrite a foreign task's log,
    //    cannot write `--log-path` into `<run1>`, and omitted `--task-id` (`full.verify`) can rerun after prune.
    let verbose_cmd = if cfg!(windows) {
        "1..80 | ForEach-Object { Write-Output \"v-$_\" }"
    } else {
        "i=1; while [ $i -le 80 ]; do echo \"v-$i\"; i=$((i+1)); done"
    };
    let src_v = h.receipt_path("T003");
    assert_eq!(h.verify_task(&h.repo, "T003", verbose_cmd, file).0, 0);
    let src_full = h.receipt_path("full");
    assert_eq!(
        h.b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            &h.repo_str(),
            "--scope",
            "full",
            "--verify-cmd",
            verbose_cmd,
            "--receipt-path",
            &src_full,
        ])
        .0,
        0
    );
    h.write_progress(&format!(
        "# Progress\n- run_id: {}\n- run_status: PASS\n",
        h.run_id
    ));

    let (dst_id, dst_dir) = RunHarness::create_run(&h.repo, &h.state_dir, "ship", "dst-ctrl");
    write_lf(
        &dst_dir.join("master-plan.md"),
        "# Master Plan\n\n## Tasks\n\
         | id | title | deps | scope | verify |\n|---|---|---|---|---|\n\
         | T001 | One | - | src/item.rs | echo ok |\n\
         | T002 | Two | - | src/item.rs | echo ok |\n",
    );
    write_lf(
        &dst_dir.join("progress.md"),
        &format!("# Progress\n- run_id: {dst_id}\n- run_status: running\n"),
    );
    let dst_t2_rec = dst_dir.join("evidence/T002.verify");
    let dst_t2_log = dst_dir.join("evidence/T002.verify.log");
    let root = h.repo_str();
    assert_ne!(
        h.b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            &root,
            "--task-id",
            "T002",
            "--verify-cmd",
            "exit 1",
            "--receipt-path",
            dst_t2_rec.to_str().unwrap(),
            "--relevant-paths",
            file,
        ])
        .0,
        0
    );
    let t2_log_before = fs::read(&dst_t2_log).unwrap();

    // T001 attempting cross-run reuse while pointing `--log-path` at T002's log must fail closed.
    let dst_t1_rec = dst_dir.join("evidence/T001.verify");
    let (c_for, o_for, e_for) = h.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &root,
        "--task-id",
        "T001",
        "--verify-cmd",
        verbose_cmd,
        "--receipt-path",
        dst_t1_rec.to_str().unwrap(),
        "--log-path",
        dst_t2_log.to_str().unwrap(),
        "--relevant-paths",
        file,
        "--reuse-from",
        &src_v,
    ]);
    assert_ne!(
        c_for, 0,
        "overwrote foreign log on cross-run reuse: {o_for}\n{e_for}"
    );
    assert_eq!(fs::read(&dst_t2_log).unwrap(), t2_log_before);

    // Cross-run reuse pointing `--log-path` back into `<run1>` must fail closed before writing
    // (rejected by STATE_OWNERSHIP when worktree has an active current pointer, and by
    // `same canonical run` even from a pointerless checkout `wt_no_ptr`).
    let src_escape_log = h.run_dir.join("evidence/escape.log");
    let (c_esc, o_esc, e_esc) = h.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &root,
        "--task-id",
        "T001",
        "--verify-cmd",
        verbose_cmd,
        "--receipt-path",
        dst_t1_rec.to_str().unwrap(),
        "--log-path",
        src_escape_log.to_str().unwrap(),
        "--relevant-paths",
        file,
        "--reuse-from",
        &src_v,
    ]);
    assert_ne!(
        c_esc, 0,
        "wrote cross-run log outside destination run: {o_esc}\n{e_esc}"
    );
    assert!(
        format!("{o_esc} {e_esc}").contains("STATE_OWNERSHIP"),
        "{o_esc}\n{e_esc}"
    );
    assert!(!src_escape_log.exists());

    let wt_no_ptr = h.add_worktree("wt-no-ptr", "feat/post101-a10-noptr");
    let (c_esc2, o_esc2, e_esc2) = h.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        wt_no_ptr.to_str().unwrap(),
        "--task-id",
        "T001",
        "--verify-cmd",
        verbose_cmd,
        "--receipt-path",
        dst_t1_rec.to_str().unwrap(),
        "--log-path",
        src_escape_log.to_str().unwrap(),
        "--relevant-paths",
        file,
        "--reuse-from",
        &src_v,
    ]);
    assert_ne!(
        c_esc2, 0,
        "pointerless checkout bypassed canonical-run check: {o_esc2}\n{e_esc2}"
    );
    assert!(
        format!("{o_esc2} {e_esc2}").contains("STATE_OWNERSHIP")
            || format!("{o_esc2} {e_esc2}").contains("same canonical run"),
        "{o_esc2}\n{e_esc2}"
    );
    assert!(!src_escape_log.exists());

    // Valid cross-run reuse (both named task T001 and omitted --task-id full.verify),
    // prune source run, then fresh reruns of BOTH succeed.
    let dst_full_rec = dst_dir.join("evidence/full.verify");
    assert_eq!(
        h.b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            &root,
            "--scope",
            "full",
            "--verify-cmd",
            verbose_cmd,
            "--receipt-path",
            dst_full_rec.to_str().unwrap(),
            "--reuse-from",
            &src_full,
        ])
        .0,
        0
    );
    assert_eq!(
        h.b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            &root,
            "--task-id",
            "T001",
            "--verify-cmd",
            verbose_cmd,
            "--receipt-path",
            dst_t1_rec.to_str().unwrap(),
            "--relevant-paths",
            file,
            "--reuse-from",
            &src_v,
        ])
        .0,
        0
    );
    assert_eq!(
        h.b3(&["guard", "prune", "--repo-root", &root, "--keep", "0"])
            .0,
        0
    );
    assert!(!h.run_dir.exists());
    let rerun_cmd = if cfg!(windows) {
        "1..80 | ForEach-Object { Write-Output \"fresh-$_\" }"
    } else {
        "i=1; while [ $i -le 80 ]; do echo \"fresh-$i\"; i=$((i+1)); done"
    };
    let (c_rr, o_rr, e_rr) = h.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &root,
        "--task-id",
        "T001",
        "--verify-cmd",
        rerun_cmd,
        "--receipt-path",
        dst_t1_rec.to_str().unwrap(),
        "--relevant-paths",
        file,
    ]);
    assert_eq!(
        c_rr, 0,
        "destination owner blocked on fresh rerun: {o_rr}\n{e_rr}"
    );
    let (c_rf, o_rf, e_rf) = h.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &root,
        "--scope",
        "full",
        "--verify-cmd",
        rerun_cmd,
        "--receipt-path",
        dst_full_rec.to_str().unwrap(),
    ]);
    assert_eq!(
        c_rf, 0,
        "omitted --task-id full.verify blocked on fresh rerun: {o_rf}\n{e_rf}"
    );
}

#[test]
fn pr101r10_confirmed_exit_revokes_stale_progress_writer() {
    let h = RunHarness::new("pr101r10-exit", "ship");
    h.commit_file("src/owner.rs", "pub fn f() {}\n", "seed verification path");
    let worker = h.add_worktree("worker", "feat/pr101r10-exit");
    let fp = "a".repeat(64);
    let (code, out, err) = h.dispatch_record(
        "T001",
        "agent-a",
        "1",
        &fp,
        "ISOLATED_WRITES",
        &worker,
        "src/owner.rs",
        "",
    );
    assert_eq!(code, 0, "{out}\n{err}");
    h.write_progress(&format!(
        "# Progress\n- run_id: {}\n- run_status: running\n\n## Tasks\n\
         | id | status | mode | worker_root | impl_agent | dispatch_plan_version | dispatch_fingerprint |\n\
         |---|---|---|---|---|---|---|\n\
         | T001 | in_progress | ISOLATED_WRITES | {} | agent-a | 1 | {fp} |\n",
        h.run_id,
        worker.display()
    ));
    let (code, out, err) = h.dispatch_exit("T001", "agent-a", true, "cancelled");
    assert_eq!(code, 0, "{out}\n{err}");

    // The host confirmed exit before the parent refreshed progress.md.
    let (code, out, err) = h.verify_task(&worker, "T001", "echo ok", "src/owner.rs");
    assert_ne!(code, 0, "cancelled worker published evidence: {out}\n{err}");
    assert!(format!("{out} {err}").contains("STATE_OWNERSHIP"));
    assert!(!Path::new(&h.receipt_path("T001")).exists());
}

#[test]
fn pr101r10_duplicate_legacy_progress_cannot_choose_the_first_writer() {
    let h = RunHarness::new("pr101r10-duplicate", "ship");
    h.commit_file("src/owner.rs", "pub fn f() {}\n", "seed verification path");
    let a = h.add_worktree("first", "feat/pr101r10-first");
    let b = h.add_worktree("second", "feat/pr101r10-second");
    let header = format!(
        "# Progress\n- run_id: {}\n- run_status: running\n\n## Tasks\n\
         | id | status | mode | worker_root |\n|---|---|---|---|\n",
        h.run_id
    );
    let row = |root: &Path| {
        format!(
            "| T001 | in_progress | ISOLATED_WRITES | {} |\n",
            root.display()
        )
    };
    for (first, second) in [(&a, &b), (&b, &a)] {
        h.write_progress(&format!("{header}{}{}", row(first), row(second)));
        for worker in [first, second] {
            let (code, out, err) = h.verify_task(worker, "T001", "echo ok", "src/owner.rs");
            assert_ne!(code, 0, "ambiguous worker published evidence: {out}\n{err}");
            assert!(format!("{out} {err}").contains("STATE_OWNERSHIP"));
            assert!(!Path::new(&h.receipt_path("T001")).exists());
        }
    }

    // A single legacy assignment without dispatch history remains usable.
    h.write_progress(&format!("{header}{}", row(&a)));
    let (code, out, err) = h.verify_task(&a, "T001", "echo ok", "src/owner.rs");
    assert_eq!(code, 0, "{out}\n{err}");
    assert!(Path::new(&h.receipt_path("T001")).is_file());
}

#[cfg(target_os = "linux")]
#[test]
fn pr101r10_set_current_must_preserve_live_peer_at_legacy_key() {
    let h = RunHarness::new("pr101r10-adopt", "ship");
    let plain = h.add_worktree("case", "feat/pr101r10-plain");
    let peer = h.add_worktree("case ", "feat/pr101r10-peer");
    let (id, dir) = RunHarness::create_run(&peer, &h.state_dir, "ship", "legacy");
    let current = dir.parent().unwrap().parent().unwrap().join("current");
    let key = |root: &Path| {
        let exact = root.canonicalize().unwrap();
        let hash = b3::fs::sha256_bytes_hex(exact.to_str().unwrap().as_bytes());
        current.join(&hash[..12])
    };

    // Round 8 stored the exact owner in the pointer but trimmed the key input.
    let old = key(&plain);
    assert!(!old.exists());
    fs::rename(key(&peer), &old).unwrap();
    let before = fs::read(&old).unwrap();
    let root = plain.to_str().unwrap();
    let (code, out, err) = h.b3(&["guard", "resolve-run", "--repo-root", root]);
    assert_ne!(code, 0, "{out}\n{err}");
    assert_eq!(fs::read(&old).unwrap(), before);

    let (code, out, err) = h.b3(&[
        "guard",
        "resolve-run",
        "--repo-root",
        root,
        "--run-id",
        &id,
        "--set-current",
    ]);
    assert_ne!(code, 0, "adopted a live peer's run: {out}\n{err}");
    assert_eq!(fs::read(&old).unwrap(), before);
}

#[test]
fn pr101r10_reassigned_active_dispatch_retains_write_access_after_prior_exit() {
    let h = RunHarness::new("pr101r10-reassign", "ship");
    h.commit_file("src/owner.rs", "pub fn f() {}\n", "seed verification path");
    let worker_a = h.add_worktree("worker-a", "feat/pr101r10-wa");
    let worker_b = h.add_worktree("worker-b", "feat/pr101r10-wb");
    let fp = "a".repeat(64);
    let (code, out, err) = h.dispatch_record(
        "T001",
        "agent-a",
        "1",
        &fp,
        "ISOLATED_WRITES",
        &worker_a,
        "src/owner.rs",
        "",
    );
    assert_eq!(code, 0, "{out}\n{err}");
    let (code, out, err) = h.dispatch_exit("T001", "agent-a", true, "cancelled");
    assert_eq!(code, 0, "{out}\n{err}");
    let (code, out, err) = h.dispatch_record(
        "T001",
        "agent-b",
        "2",
        &fp,
        "ISOLATED_WRITES",
        &worker_b,
        "src/owner.rs",
        "",
    );
    assert_eq!(code, 0, "{out}\n{err}");

    let (code, out, err) = h.verify_task(&worker_a, "T001", "echo ok", "src/owner.rs");
    assert_ne!(code, 0, "exited worker published evidence: {out}\n{err}");
    assert!(format!("{out} {err}").contains("STATE_OWNERSHIP"));

    let (code, out, err) = h.verify_task(&worker_b, "T001", "echo ok", "src/owner.rs");
    assert_eq!(code, 0, "new active worker blocked: {out}\n{err}");
    assert!(Path::new(&h.receipt_path("T001")).is_file());
}

#[test]
fn pr101r10_foreign_pointer_at_own_key_blocks_adopt_new_run_and_reports_peer_in_run_check() {
    let h = RunHarness::new("pr101r10-foreign-ptr", "ship");
    let plain = h.add_worktree("plain", "feat/pr101r10-cross-plain");
    let peer = h.add_worktree("peer", "feat/pr101r10-cross-peer");
    let (peer_id, peer_dir) = RunHarness::create_run(&peer, &h.state_dir, "ship", "peer");
    write_lf(
        &peer_dir.join("master-plan.md"),
        "# Master Plan\n\n## Tasks\n| id | title | deps | scope | verify |\n|---|---|---|---|---|\n| T001 | Seed | - | src/a.rs | echo ok |\n",
    );
    let current = peer_dir.parent().unwrap().parent().unwrap().join("current");
    let ptr_entries: Vec<_> = fs::read_dir(&current)
        .unwrap()
        .filter_map(|e| e.ok())
        .collect();
    // Locate peer's pointer file (the one containing `peer_id`).
    let peer_ptr = ptr_entries
        .iter()
        .find(|e| {
            fs::read_to_string(e.path())
                .map(|s| s.starts_with(&peer_id))
                .unwrap_or(false)
        })
        .expect("peer pointer file")
        .path();
    // Discover `plain`'s own key filename by creating and removing a temporary pointer or
    // reading `new-run` key, then moving `peer`'s live pointer into `plain`'s key slot.
    let (plain_tmp_id, _) = RunHarness::create_run(&plain, &h.state_dir, "ship", "tmp");
    let plain_ptr = fs::read_dir(&current)
        .unwrap()
        .filter_map(|e| e.ok())
        .find(|e| {
            fs::read_to_string(e.path())
                .map(|s| s.starts_with(&plain_tmp_id))
                .unwrap_or(false)
        })
        .expect("plain pointer file")
        .path();
    fs::remove_file(&plain_ptr).unwrap();
    fs::rename(&peer_ptr, &plain_ptr).unwrap();
    let before = fs::read(&plain_ptr).unwrap();

    let plain_root = plain.to_str().unwrap();
    let (code, out, err) = h.b3(&["guard", "resolve-run", "--repo-root", plain_root]);
    assert_ne!(code, 0, "{out}\n{err}");
    assert_eq!(fs::read(&plain_ptr).unwrap(), before);

    let (code, out, err) = h.b3(&[
        "guard",
        "resolve-run",
        "--repo-root",
        plain_root,
        "--run-id",
        &peer_id,
        "--set-current",
    ]);
    assert_ne!(code, 0, "adopted live peer at own key: {out}\n{err}");
    assert_eq!(fs::read(&plain_ptr).unwrap(), before);

    let (code, out, err) = h.b3(&[
        "guard",
        "new-run",
        "--repo-root",
        plain_root,
        "--slug",
        "overwrite",
    ]);
    assert_ne!(
        code, 0,
        "new-run overwrote live peer at own key: {out}\n{err}"
    );
    assert_eq!(fs::read(&plain_ptr).unwrap(), before);

    let (_, out, err) = h.b3(&[
        "guard",
        "run-check",
        "--repo-root",
        plain_root,
        "--run-id",
        &peer_id,
    ]);
    let combined = format!("{out}\n{err}");
    assert!(
        combined.contains("owned_by_live_peer_worktree"),
        "expected owned_by_live_peer_worktree, got:\n{combined}"
    );
    assert!(
        !combined.contains("owned_by_current_worktree"),
        "must not report owned_by_current_worktree:\n{combined}"
    );
}

#[cfg(target_os = "linux")]
fn check_isolated_dispatch_identity(unusual: &str, sibling: &str) {
    let h = RunHarness::new("pr101r8-dispatch", "ship");
    write_lf(
        &h.repo.join(".b3/config.toml"),
        "[parallel]\nmax_concurrency = 2\n",
    );
    let plain = h.add_worktree(sibling, "feat/pr101r8-plain");
    let worker = h.add_worktree(unusual, "feat/pr101r8-worker");
    assert_ne!(
        plain.canonicalize().unwrap(),
        worker.canonicalize().unwrap()
    );
    let fp = "a".repeat(64);
    let record = |task: &str, agent: &str, root: &Path| {
        h.dispatch_record(
            task,
            agent,
            "1",
            &fp,
            "ISOLATED_WRITES",
            root,
            "src/shared.rs",
            "",
        )
    };
    let (code, out, err) = record("A", "worker-a", &worker);
    assert_eq!(code, 0, "{out}\n{err}");

    // Each invocation must recover the exact root from the previous dispatch.
    let (code, out, err) = record("B", "worker-b", &worker);
    assert_eq!(code, 2, "second writer on the same checkout: {out}\n{err}");
    assert!(err.contains("DISPATCH_CONFLICT"), "{out}\n{err}");

    // A distinct linked checkout may write the same relative file.
    let (code, out, err) = record("B", "worker-b", &plain);
    assert_eq!(code, 0, "distinct sibling was blocked: {out}\n{err}");
}

#[cfg(target_os = "linux")]
#[test]
fn pr101r8_dispatch_preserves_trailing_space_on_reload() {
    check_isolated_dispatch_identity("case ", "case");
}

#[cfg(target_os = "linux")]
#[test]
fn pr101r8_dispatch_preserves_literal_backslash_on_reload() {
    check_isolated_dispatch_identity(r"slash\leaf", "slash/leaf");
}

#[test]
fn dispatch_record_rechecks_capacity_after_configuration_changes() {
    let h = RunHarness::new("ri-dispatch-capacity", "ship");
    let config = h.repo.join(".b3/config.toml");
    write_lf(&config, "[parallel]\nmax_concurrency = 2\n");

    let fingerprint = "a".repeat(64);
    let record = |task, agent, path| {
        h.dispatch_record(
            task,
            agent,
            "1",
            &fingerprint,
            "SHARED_DISJOINT_WRITES",
            &h.repo,
            path,
            "",
        )
    };
    let (code, out, err) = record("A", "worker-a", "src/a.rs");
    assert_eq!(code, 0, "{out}\n{err}");

    // A previously admitted B remains disjoint, but the configuration changed.
    write_lf(&config, "[parallel]\nmax_concurrency = 1\n");
    let (code, out, err) = record("B", "worker-b", "src/b.rs");
    assert_eq!(code, 2, "{out}\n{err}");
    assert!(format!("{out}\n{err}").contains("DISPATCH_CAPACITY_EXHAUSTED"));

    // A failed or disconnected worker still owns its slot until confirmed exit.
    assert_ne!(h.dispatch_exit("A", "worker-a", false, "failed").0, 0);
    assert_eq!(record("B", "worker-b", "src/b.rs").0, 2);

    let (code, out, err) = h.dispatch_exit("A", "worker-a", true, "failed");
    assert_eq!(code, 0, "{out}\n{err}");
    let (code, out, err) = record("B", "worker-b", "src/b.rs");
    assert_eq!(code, 0, "{out}\n{err}");
}

#[test]
fn s41_v27_resume_recovery_trimming_priority_decisions_unindexed_findings_and_parity() {
    let h = RunHarness::new("s41-v27-recovery", "ship");
    let wr = h.repo_str();
    let base_sha = h.head_sha();

    let plan_v1 = "# Master Plan: v27 Recovery Test\n\
- plan_id: test-plan\n\
- version: 1\n\n\
## Original requirements\n\
- Preserve unindexed requirement alpha across compaction\n\
- REQ1: Keep deterministic recovery contracts\n\n\
## Invariants\n\
- Never silently drop open findings or unproven work\n\
- INV1: Zero git subprocesses in context resolve\n\n\
## Decisions\n\
- D1: Prefer additive resume fields over a new state store (minimal complexity)\n\n\
## Tasks\n\n\
### T001: First task\n\
- reqs: REQ1\n\
- depends_on: none\n\
- owned_files: src/t1.rs\n\
- acceptance_criteria: T001 compiles cleanly\n\
- verification: echo ok\n\n\
### T002: Pending task\n\
- reqs: REQ1\n\
- depends_on: T001\n\
- owned_files: src/t2.rs\n\
- acceptance_criteria: T002 preserves invariants; T002 passes tests\n\
- verification: echo ok\n\n\
### T003: Unproven claimed completed task\n\
- reqs: REQ1\n\
- depends_on: none\n\
- owned_files: src/t3.rs\n\
- acceptance_criteria: T003 must have verified commit\n\
- verification: echo ok\n";
    h.write_plan(plan_v1);
    let fp1 = h.task_fp("T001");
    let fp2 = h.task_fp("T002");
    let fp3 = h.task_fp("T003");
    let c1 = h.commit_file("src/t1.rs", "pub fn t1() -> i32 { 1 }\n", "feat: T001");
    let r1 = h.receipt_path("T001");
    let (v1_c, v1_o, v1_e) = h.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &wr,
        "--task-id",
        "T001",
        "--scope",
        "scoped",
        "--verify-cmd",
        "echo ok",
        "--receipt-path",
        &r1,
        "--relevant-paths",
        "src/t1.rs",
    ]);
    assert_eq!(v1_c, 0, "{v1_o}\n{v1_e}");

    // Write findings.md with resolved + indented sub-bullet (must be skipped),
    // regression containing word "resolved" (must stay OPEN), and giant finding (>250 B).
    let giant = format!("R003: giant finding {}", "x".repeat(260));
    write_lf(
        &h.run_dir.join("findings.md"),
        &format!(
            "# Findings\n- [RESOLVED] R001: old fixed issue\n  - severity: low\n- R002: Regression of previously resolved auth bug\n- {giant}\n"
        ),
    );

    // T001 legitimately completed; T002 pending; T003 falsely marked completed with no commit SHA (unproven_work!).
    let hdr = h.progress_header(&base_sha, "1");
    h.write_progress(&format!(
        "{hdr}{}{}{}",
        done_row("T001", &wr, &base_sha, "src/t1.rs", &c1, &r1, &fp1, "a1"),
        pending_row("T002", &wr, &base_sha, "src/t2.rs", &fp2),
        done_row(
            "T003",
            &wr,
            &base_sha,
            "src/t3.rs",
            "none",
            "none",
            &fp3,
            "a3"
        ),
    ));

    let packet_config = h.repo.join(".b3/config.toml");
    let max_cap = b3::config::MAX_PACKET_MAX_BYTES as i64;
    let min_cap = b3::config::MIN_PACKET_MAX_BYTES as i64;
    let set_adaptive_cap = |cap: i64| {
        assert!(
            (min_cap..=max_cap).contains(&cap),
            "invalid witness cap {cap}"
        );
        write_lf(
            &packet_config,
            &format!("[context]\nmode = \"adaptive\"\npacket_max_bytes = {cap}\n"),
        );
    };
    let measured_json_bytes = |packet: &JsonValue, raw: &str| -> i64 {
        let budget = packet.get("packet_budget").unwrap();
        let bytes = json_i64(budget, "bytes").expect("canonical packet byte count");
        // CLI JSON is pretty-printed; the budget measures canonical compact JSON.
        assert_eq!(bytes, packet.to_json_string().len() as i64, "{raw}");
        bytes
    };
    // A capped witness uses native content, then computes a candidate's exact
    // minimum serialized length at MAX (using five-digit MAX as the measured
    // bytes field). If that length exceeds MAX, no supported cap can fit it.
    let json_trim_floor = |packet: &JsonValue, bytes: i64, savings: i64, omitted: i64| {
        let meta = format!(
            r#"{{"mode":"adaptive","bytes":{max_cap},"max_bytes":{max_cap},"status":"trimmed_optional","omitted_optional":{omitted},"action_hint":"none","runtime_tokens":"UNKNOWN"}}"#
        );
        bytes - savings - packet.get("packet_budget").unwrap().to_json_string().len() as i64
            + meta.len() as i64
    };
    let assert_capped_json = |packet: &JsonValue, raw: &str, cap: i64, expected: &str| {
        let budget = packet.get("packet_budget").unwrap();
        assert_eq!(json_str(budget, "mode"), "adaptive", "{raw}");
        assert_eq!(json_str(budget, "status"), expected, "{raw}");
        assert_eq!(json_i64(budget, "max_bytes"), Some(cap), "{raw}");
        assert!(
            json_i64(budget, "omitted_optional").is_some_and(|n| n > 0),
            "{raw}"
        );
        let bytes = measured_json_bytes(packet, raw);
        if expected == "expanded_required" {
            assert!(bytes > cap, "{raw}");
            assert_eq!(
                json_str(budget, "action_hint"),
                "expand_or_decompose",
                "{raw}"
            );
        } else {
            assert!(bytes <= cap, "{raw}");
        }
        bytes
    };

    let compact_line = |raw: &str, prefix: &str| {
        raw.lines()
            .find(|line| line.starts_with(prefix))
            .unwrap_or_else(|| panic!("missing {prefix}: {raw}"))
            .to_string()
    };
    let assert_compact_findings = |raw: &str, full: &str| {
        let actual = compact_line(raw, "open_findings=");
        let expected = compact_line(full, "open_findings=");
        let budget = compact_line(raw, "packet_budget=");
        assert!(budget.starts_with("packet_budget=mode:adaptive|"), "{raw}");
        assert_eq!(
            compact_line(raw, "refs="),
            compact_line(full, "refs="),
            "{raw}"
        );
        if actual != expected {
            let (actual_count, actual_summaries) = actual.split_once("|summaries:").unwrap();
            let (expected_count, expected_summaries) = expected.split_once("|summaries:").unwrap();
            assert_eq!(actual_count, expected_count, "{raw}");
            // These bounded fixture summaries do not contain the separator.
            let summaries: Vec<_> = actual_summaries.split(" ; ").collect();
            let all: Vec<_> = expected_summaries.split(" ; ").collect();
            let retained = summaries.len() - 1;
            assert!(retained < all.len(), "{raw}");
            assert_eq!(summaries[..retained], all[..retained], "{raw}");
            let omitted = all.len() - retained;
            assert_eq!(
                summaries[retained],
                format!("(+{omitted} omitted; see refs)"),
                "{raw}"
            );
            assert!(
                budget.contains("|status:trimmed_optional|")
                    || budget.contains("|status:expanded_required|"),
                "{raw}"
            );
            assert!(
                budget
                    .split('|')
                    .find_map(|p| p.strip_prefix("omitted_optional:"))
                    .and_then(|n| n.parse::<usize>().ok())
                    .is_some_and(|n| n >= omitted),
                "{raw}"
            );
        }
    };

    let assert_default_findings = |packet: &JsonValue, full: &JsonValue, raw: &str| {
        let actual = packet.get("open_findings").unwrap();
        let expected = full.get("open_findings").unwrap();
        assert_eq!(actual.get("count"), expected.get("count"), "{raw}");
        assert_eq!(
            packet.get("artifact_refs"),
            full.get("artifact_refs"),
            "{raw}"
        );
        let summaries = json_str_array(actual, "summaries");
        let all = json_str_array(expected, "summaries");
        if summaries != all {
            let retained = summaries
                .len()
                .checked_sub(1)
                .expect("missing omission sentinel");
            assert!(retained < all.len(), "{raw}");
            assert_eq!(summaries[..retained], all[..retained], "{raw}");
            let omitted = all.len() - retained;
            assert_eq!(
                summaries[retained],
                format!("(+{omitted} omitted; see refs)"),
                "{raw}"
            );
            let budget = packet.get("packet_budget").unwrap();
            assert!(
                matches!(
                    json_str(budget, "status").as_str(),
                    "trimmed_optional" | "expanded_required"
                ),
                "{raw}"
            );
            assert!(
                json_i64(budget, "omitted_optional").is_some_and(|n| n >= omitted as i64),
                "{raw}"
            );
        }
    };

    // 1. Resume packet JSON & compact parity + recovery fields.
    let (rc_j, j_res, raw_j) = h.run_check_isolated_json(&["--resume-packet"]);
    assert_eq!(rc_j, 2, "{raw_j}");
    assert_eq!(json_str(&j_res, "status"), "RESUME_ATTENTION", "{raw_j}");
    let plan_fp_v1 = json_str(&j_res, "plan_fingerprint").to_string();
    assert_eq!(plan_fp_v1.len(), 16, "{raw_j}");
    assert!(!json_str(&j_res, "wt_root").is_empty(), "{raw_j}");
    assert_eq!(json_str(&j_res, "branch"), "main", "{raw_j}");

    let reqs = j_res.get("requirements").unwrap();
    assert!(
        reqs.get("REQ_U1")
            .and_then(JsonValue::as_str)
            .is_some_and(|s| s.contains("unindexed requirement alpha")),
        "unindexed requirement must survive resume: {raw_j}"
    );
    let invs = j_res.get("invariants").unwrap();
    assert!(
        invs.get("INV_U1")
            .and_then(JsonValue::as_str)
            .is_some_and(|s| s.contains("Never silently drop open findings")),
        "unindexed invariant must survive resume: {raw_j}"
    );
    assert!(
        json_str_array(&j_res, "decisions")
            .iter()
            .any(|d| d.contains("D1: Prefer additive resume fields")),
        "accepted decisions must survive resume: {raw_j}"
    );
    assert!(
        json_str_array(&j_res, "remaining_criteria")
            .iter()
            .any(|c| c.starts_with("T002:") && c.contains("T002 preserves invariants")),
        "remaining acceptance criteria must survive resume: {raw_j}"
    );
    let blockers = j_res.get("blockers").unwrap();
    assert!(
        json_str_array(blockers, "unproven_work")
            .iter()
            .any(|u| u.starts_with("T003:")),
        "unproven completed task must surface in blockers.unproven_work: {raw_j}"
    );
    // Check the complete parsed summaries in native mode; the default adaptive
    // packet may legitimately omit optional summaries along long paths.
    write_lf(&packet_config, "[context]\nmode = \"native\"\n");
    let (initial_full_rc, initial_full, raw_initial_full) =
        h.run_check_isolated_json(&["--resume-packet"]);
    assert_eq!(initial_full_rc, 2, "{raw_initial_full}");
    assert_eq!(
        json_str(initial_full.get("packet_budget").unwrap(), "status"),
        "native_unbounded",
        "{raw_initial_full}"
    );
    assert_default_findings(&j_res, &initial_full, &raw_j);
    for key in [
        "requirements",
        "invariants",
        "decisions",
        "remaining_criteria",
        "artifact_refs",
    ] {
        assert_eq!(j_res.get(key), initial_full.get(key), "{key}: {raw_j}");
    }
    // The native fixture config itself makes the worktree dirty; compare the
    // required failure blocker rather than that transient worktree observation.
    assert_eq!(
        blockers.get("unproven_work"),
        initial_full.get("blockers").unwrap().get("unproven_work"),
        "{raw_j}"
    );
    let (initial_compact_rc, initial_compact, initial_compact_err) =
        h.run_resume(&["--format", "compact"]);
    assert_eq!(
        initial_compact_rc, 2,
        "{initial_compact}\n{initial_compact_err}"
    );
    assert!(compact_line(&initial_compact, "packet_budget=").contains("|status:native_unbounded|"));
    fs::remove_file(&packet_config).unwrap();
    let of = initial_full.get("open_findings").unwrap();
    assert_eq!(
        of.get("count").and_then(JsonValue::as_i64),
        Some(2),
        "{raw_j}"
    );
    let of_sums = json_str_array(of, "summaries");
    assert!(
        of_sums
            .iter()
            .any(|s| s.contains("R002: Regression of previously resolved auth bug")),
        "R002 must remain open: {of_sums:?}"
    );
    assert!(
        of_sums
            .iter()
            .any(|s| s.starts_with("R003:") && s.contains("see findings.md")),
        "oversized finding R003 must be bounded with raw ref: {of_sums:?}"
    );
    assert!(
        j_res
            .get("artifact_refs")
            .and_then(|a| a.get("logs_dir"))
            .and_then(JsonValue::as_str)
            .is_some_and(|s| s.ends_with("/logs")),
        "logs_dir ref must be present: {raw_j}"
    );

    // Compact mode parity: must NOT print blockers=none when unproven_work is present.
    let (rc_c, out_c, err_c) = h.run_resume(&["--format", "compact"]);
    assert_eq!(rc_c, 2, "{out_c}\n{err_c}");
    assert!(!out_c.contains("\nblockers=none\n"), "{out_c}");
    assert!(out_c.contains("unproven_work=T003:"), "{out_c}");
    assert!(out_c.contains("decisions=D1:"), "{out_c}");
    assert!(out_c.contains("remaining_criteria=T002:"), "{out_c}");
    assert!(out_c.contains("logs_dir:"), "{out_c}");
    assert!(out_c.contains("open_findings=count:2|"), "{out_c}");
    assert_compact_findings(&out_c, &initial_compact);

    // 2. Calibrate against an untrimmed adaptive packet, not the default packet
    // (which might already have been trimmed on a longer legitimate path).
    // The original missing-receipt hint is only a few bytes larger than its
    // omission sentinel. Make the priority witness substantive by collecting
    // an actual failed T003 receipt; restore the original missing-receipt
    // setup after this one comparison.
    let evidence_witness_receipt = h.receipt_path("T003");
    let evidence_witness_log = h.run_dir.join("logs/T003-priority.verify.log");
    let (ew_rc, ew_out, ew_err) = h.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &wr,
        "--task-id",
        "T003",
        "--scope",
        "scoped",
        "--verify-cmd",
        "echo EVIDENCE_FIRST_MARKER; exit 1",
        "--receipt-path",
        &evidence_witness_receipt,
        "--log-path",
        &evidence_witness_log.to_string_lossy().replace('\\', "/"),
        "--relevant-paths",
        "src/t3.rs",
    ]);
    assert_eq!(ew_rc, 1, "{ew_out}\n{ew_err}");
    assert!(ew_out.contains("VERIFY_FAIL: exit=1") || ew_err.contains("VERIFY_FAIL: exit=1"));
    assert!(fs::read_to_string(&evidence_witness_log)
        .unwrap()
        .lines()
        .any(|line| line == "EVIDENCE_FIRST_MARKER"));
    let t3_failed = done_row(
        "T003",
        &wr,
        &base_sha,
        "src/t3.rs",
        "none",
        &evidence_witness_receipt,
        &fp3,
        "a3",
    )
    .replacen("| completed |", "| failed |", 1)
    .replacen("| PASS |", "| FAIL |", 1);
    h.write_progress(&format!(
        "{hdr}{}{}{}",
        done_row("T001", &wr, &base_sha, "src/t1.rs", &c1, &r1, &fp1, "a1"),
        pending_row("T002", &wr, &base_sha, "src/t2.rs", &fp2),
        t3_failed
    ));

    write_lf(&packet_config, "[context]\nmode = \"native\"\n");
    let (untrim_rc, untrim, raw_untrim) = h.run_check_isolated_json(&["--resume-packet"]);
    assert_eq!(untrim_rc, 2, "{raw_untrim}");
    assert_eq!(
        json_str(untrim.get("packet_budget").unwrap(), "status"),
        "native_unbounded",
        "{raw_untrim}"
    );
    let full_bytes = measured_json_bytes(&untrim, &raw_untrim);
    // A single completed ID cannot usefully shrink to its omission sentinel.
    let completed = untrim.get("completed").unwrap();
    assert_eq!(json_str_array(completed, "completed_ids"), vec!["T001"]);
    let full_ev = json_str_array(&untrim, "evidence_attention");
    assert!(!full_ev.is_empty(), "{raw_untrim}");
    let omitted_ev = JsonValue::Array(vec![JsonValue::str(format!(
        "(+{} omitted; see refs)",
        full_ev.len()
    ))]);
    let evidence_savings = untrim
        .get("evidence_attention")
        .unwrap()
        .to_json_string()
        .len() as i64
        - omitted_ev.to_json_string().len() as i64;
    assert!(
        evidence_savings > 6,
        "insufficient evidence span: {raw_untrim}"
    );
    let priority_floor =
        json_trim_floor(&untrim, full_bytes, evidence_savings, full_ev.len() as i64);
    let tight_budget = (full_bytes - evidence_savings / 2)
        .max(priority_floor)
        .min(max_cap);
    set_adaptive_cap(tight_budget);
    let (rc_trim, j_trim, raw_trim) = h.run_check_isolated_json(&["--resume-packet"]);
    assert_eq!(rc_trim, 2, "{raw_trim}");
    if priority_floor <= max_cap {
        assert_capped_json(&j_trim, &raw_trim, tight_budget, "trimmed_optional");
        assert_eq!(
            j_trim.get("open_findings"),
            untrim.get("open_findings"),
            "open_findings must survive ahead of evidence_attention/completed_ids: {raw_trim}"
        );
    } else {
        // Even the fully omitted evidence group cannot leave findings intact
        // at MAX. Check the minimum packet to distinguish trim from expansion.
        set_adaptive_cap(min_cap);
        let (floor_rc, floor, raw_floor) = h.run_check_isolated_json(&["--resume-packet"]);
        assert_eq!(floor_rc, 2, "{raw_floor}");
        let floor_bytes = assert_capped_json(&floor, &raw_floor, min_cap, "expanded_required");
        let omitted = json_i64(floor.get("packet_budget").unwrap(), "omitted_optional").unwrap();
        let minimum = json_trim_floor(&floor, floor_bytes, 0, omitted);
        let status = if minimum > max_cap {
            "expanded_required"
        } else {
            "trimmed_optional"
        };
        assert_capped_json(&j_trim, &raw_trim, max_cap, status);
        assert_default_findings(&j_trim, &untrim, &raw_trim);
        eprintln!("F02 step2 no-fit priority_floor={priority_floor} minimum={minimum} max={max_cap} status={status}");
    }
    assert_eq!(
        j_trim.get("evidence_attention"),
        Some(&omitted_ev),
        "evidence_attention should be trimmed before open_findings: {raw_trim}"
    );
    for required in [
        "requirements",
        "invariants",
        "decisions",
        "remaining_criteria",
        "blockers",
        "artifact_refs",
        "completed",
    ] {
        assert_eq!(
            j_trim.get(required),
            untrim.get(required),
            "lost {required}: {raw_trim}"
        );
    }
    eprintln!("F02 step2 root={} canonical_full={} cap={} canonical_trim={} priority_floor={} pretty_full={} pretty_trim={}", h.repo.to_string_lossy().len(), full_bytes, tight_budget, measured_json_bytes(&j_trim, &raw_trim), priority_floor, raw_untrim.len(), raw_trim.len());

    h.write_progress(&format!(
        "{hdr}{}{}{}",
        done_row("T001", &wr, &base_sha, "src/t1.rs", &c1, &r1, &fp1, "a1"),
        pending_row("T002", &wr, &base_sha, "src/t2.rs", &fp2),
        done_row(
            "T003",
            &wr,
            &base_sha,
            "src/t3.rs",
            "none",
            "none",
            &fp3,
            "a3"
        )
    ));
    fs::remove_file(&evidence_witness_receipt).unwrap();
    fs::remove_file(&evidence_witness_log).unwrap();

    fs::remove_file(&packet_config).unwrap();
    let (restored_rc, restored, raw_restored) = h.run_check_isolated_json(&["--resume-packet"]);
    assert_eq!(restored_rc, rc_j, "{raw_restored}");
    for key in [
        "blockers",
        "artifact_refs",
        "open_findings",
        "evidence_attention",
    ] {
        assert_eq!(
            restored.get(key),
            j_res.get(key),
            "restored {key}: {raw_restored}"
        );
    }

    // 3. Task packet parity: resolved requirement text, invariants, ownership_status, receipt_status.
    let (pk_c, pk_out, pk_err) = h.b3(&[
        "guard",
        "run-check",
        "--repo-root",
        &wr,
        "--packet",
        "T002",
        "--format",
        "compact",
    ]);
    assert_eq!(pk_c, 0, "{pk_out}\n{pk_err}");
    assert!(pk_out.contains("ownership="), "{pk_out}");
    assert!(pk_out.contains("invariants="), "{pk_out}");
    assert!(
        pk_out.contains("REQ1: Keep deterministic recovery contracts"),
        "{pk_out}"
    );
    assert!(pk_out.contains("receipt_status="), "{pk_out}");

    // 4. Full run-check JSON includes open_findings (parity with compact).
    let (full_c, j_full, raw_full) = h.run_check_isolated_json(&[]);
    assert_eq!(full_c, 2, "{raw_full}");
    assert_eq!(
        j_full
            .get("open_findings")
            .and_then(|o| o.get("count"))
            .and_then(JsonValue::as_i64),
        Some(2),
        "full run-check JSON must include open_findings: {raw_full}"
    );

    // 5. In-place plan edit without version bump changes plan_fingerprint.
    h.write_plan(&format!("{plan_v1}\n<!-- edited in place -->\n"));
    let (_, j_res2, raw_j2) = h.run_check_isolated_json(&["--resume-packet"]);
    assert_ne!(
        json_str(&j_res2, "plan_fingerprint"),
        plan_fp_v1,
        "in-place plan edit must change plan_fingerprint: {raw_j2}"
    );

    // 6. --resume-packet --include-logs attaches bounded log_excerpts when a failed receipt log exists,
    //    whereas default --resume-packet omits log_excerpts to stay compact.
    assert!(
        j_res.get("log_excerpts").is_none(),
        "default --resume-packet must omit log_excerpts: {raw_j}"
    );
    let r2 = h.receipt_path("T002");
    let log2 = h.run_dir.join("logs/T002.verify.log");
    let log2_s = log2.to_string_lossy().replace('\\', "/");
    let (v2_c, v2_o, v2_e) = h.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &wr,
        "--task-id",
        "T002",
        "--scope",
        "scoped",
        "--verify-cmd",
        "echo FAIL_MARKER_V27; exit 1",
        "--receipt-path",
        &r2,
        "--log-path",
        &log2_s,
        "--relevant-paths",
        "src/t2.rs",
    ]);
    assert_eq!(v2_c, 1, "{v2_o}\n{v2_e}");
    assert!(
        v2_o.contains("VERIFY_FAIL: exit=1") || v2_e.contains("VERIFY_FAIL: exit=1"),
        "expected intentional failing verify-run for T002: {v2_o}\n{v2_e}"
    );
    let raw_log = fs::read_to_string(&log2).unwrap();
    assert!(
        raw_log.lines().any(|line| line == "FAIL_MARKER_V27"),
        "expected executed marker line, not parser diagnostic: {raw_log}"
    );
    let hdr_fail = h.progress_header(&base_sha, "1");
    let t2_fail_row = done_row("T002", &wr, &base_sha, "src/t2.rs", "none", &r2, &fp2, "a2")
        .replacen("| completed |", "| failed |", 1)
        .replacen("| PASS |", "| FAIL |", 1);
    h.write_progress(&format!(
        "{hdr_fail}{}{}{}",
        done_row("T001", &wr, &base_sha, "src/t1.rs", &c1, &r1, &fp1, "a1"),
        t2_fail_row,
        done_row(
            "T003",
            &wr,
            &base_sha,
            "src/t3.rs",
            "none",
            "none",
            &fp3,
            "a3"
        ),
    ));
    let (rl_c, j_rl, raw_rl) = h.run_check_isolated_json(&["--resume-packet", "--include-logs"]);
    assert_eq!(rl_c, 2, "{raw_rl}");
    assert_eq!(json_str(&j_rl, "status"), "RESUME_ATTENTION", "{raw_rl}");
    let rl_budget = j_rl.get("packet_budget").unwrap();
    assert_eq!(json_str(rl_budget, "mode"), "adaptive", "{raw_rl}");
    assert_eq!(
        json_i64(rl_budget, "max_bytes"),
        Some(b3::config::DEFAULT_PACKET_MAX_BYTES as i64),
        "{raw_rl}"
    );
    let excerpts = j_rl
        .get("log_excerpts")
        .expect("log_excerpts must be present when --include-logs is requested");
    if let Some(excerpt) = excerpts.get("T002").and_then(JsonValue::as_str) {
        assert!(
            excerpt.lines().any(|line| line == "FAIL_MARKER_V27"),
            "expected executed T002 failure excerpt: {raw_rl}"
        );
    } else {
        // Optional excerpts may legitimately be trimmed at longer absolute paths.
        assert_eq!(
            json_str(excerpts, "_omitted"),
            "(+1 omitted; see logs_dir)",
            "{raw_rl}"
        );
        assert!(
            matches!(
                json_str(rl_budget, "status").as_str(),
                "trimmed_optional" | "expanded_required"
            ) && json_i64(rl_budget, "omitted_optional").is_some_and(|n| n >= 1),
            "omission requires explicit budget metadata: {raw_rl}"
        );
    }
    let rl_blockers = json_str_array(j_rl.get("blockers").unwrap(), "unproven_work");
    assert!(
        rl_blockers
            .iter()
            .any(|s| s.starts_with("T002:") && s.contains("VERIFY_FAILED_RECEIPT"))
            && rl_blockers.iter().any(|s| s.starts_with("T003:")),
        "required failed and unproven task blockers must survive: {raw_rl}"
    );
    assert_eq!(
        json_str(j_rl.get("artifact_refs").unwrap(), "logs_dir"),
        h.run_dir.join("logs").to_string_lossy().replace('\\', "/"),
        "omission must point to the actual raw logs_dir: {raw_rl}"
    );

    // Explicit native mode proves collection independently of adaptive trimming.
    // Keep the default adaptive budget unchanged and restore the fixture config.
    let packet_config = h.repo.join(".b3/config.toml");
    write_lf(&packet_config, "[context]\nmode = \"native\"\n");
    let (rn_c, j_rn, raw_rn) = h.run_check_isolated_json(&["--resume-packet", "--include-logs"]);
    fs::remove_file(&packet_config).unwrap();
    assert_eq!(rn_c, 2, "{raw_rn}");
    let rn_budget = j_rn.get("packet_budget").unwrap();
    assert_eq!(
        json_str(rn_budget, "status"),
        "native_unbounded",
        "{raw_rn}"
    );
    assert_eq!(json_i64(rn_budget, "omitted_optional"), Some(0), "{raw_rn}");
    assert!(
        j_rn.get("log_excerpts")
            .and_then(|m| m.get("T002"))
            .and_then(JsonValue::as_str)
            .is_some_and(|s| s.lines().any(|line| line == "FAIL_MARKER_V27")),
        "native mode must collect actual emitted T002 marker: {raw_rn}"
    );

    // 7. Short-task negative control: b3 context resolve creates zero .b3 state/summary/cache artifacts.
    let short_fixture = TempDirGuard::new_non_git("s41-short-task-zero-overhead");
    let short_dir = short_fixture.path.join("short");
    write_lf(&short_dir.join("src/lib.rs"), "pub fn ok() {}\n");
    let short_s = short_dir.to_string_lossy().into_owned();
    let (ctx_c, ctx_o, ctx_e) = h.b3(&[
        "context",
        "resolve",
        "--repo-root",
        &short_s,
        "--paths",
        "src/lib.rs",
    ]);
    assert_eq!(ctx_c, 0, "{ctx_o}\n{ctx_e}");
    assert!(
        !short_dir.join(".b3").exists(),
        "short-task context resolve must not create .b3 state/cache artifacts"
    );
    let _ = fs::remove_dir_all(&short_dir);

    // 8. F1 regression: healthy RESUME_OK run has empty worktree_attention and compact blockers=none.
    let _ = fs::remove_file(h.run_dir.join("findings.md"));
    h.write_plan(plan_v1);
    let hdr_clean = h.progress_header(&base_sha, "1");
    h.write_progress(&format!(
        "{hdr_clean}{}{}{}",
        done_row("T001", &wr, &base_sha, "src/t1.rs", &c1, &r1, &fp1, "a1"),
        pending_row("T002", &wr, &base_sha, "src/t2.rs", &fp2),
        pending_row("T003", &wr, &base_sha, "src/t3.rs", &fp3),
    ));
    let (ok_rc, j_ok, raw_ok) = h.run_check_isolated_json(&["--resume-packet"]);
    assert_eq!(ok_rc, 0, "{raw_ok}");
    assert_eq!(json_str(&j_ok, "status"), "RESUME_OK", "{raw_ok}");
    assert!(
        json_str_array(j_ok.get("blockers").unwrap(), "worktree_attention").is_empty(),
        "healthy ActiveOwned worktree must not populate blockers.worktree_attention: {raw_ok}"
    );
    let (ok_cc, ok_co, ok_ce) = h.b3(&[
        "guard",
        "run-check",
        "--repo-root",
        &wr,
        "--resume-packet",
        "--format",
        "compact",
    ]);
    assert_eq!(ok_cc, 0, "{ok_co}\n{ok_ce}");
    assert!(
        ok_co.contains("\nblockers=none\n"),
        "healthy RESUME_OK compact output must emit blockers=none: {ok_co}"
    );

    // 9. F03/F06 regression:
    //    - 9a (false blocker prevention): metadata-only nested bullets under a resolved parent
    //      containing incidental words ("note: 0 unresolved findings", "file: src/unresolved.rs",
    //      "evidence: 0 [open] items") must NOT become actionable open findings.
    write_lf(
        &h.run_dir.join("findings.md"),
        "# Findings\n- [RESOLVED] R001: old fixed issue\n  - severity: low\n  - note: 0 unresolved findings\n  - file: src/unresolved.rs\n  - evidence: confirmed 0 [open] items\n  - status: resolved\n",
    );
    let c2 = h.commit_file("src/t2.rs", "pub fn t2() -> i32 { 2 }\n", "feat: T002");
    let r2_ok = h.receipt_path("T002");
    let (v2ok_c, v2ok_o, v2ok_e) = h.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &wr,
        "--task-id",
        "T002",
        "--scope",
        "scoped",
        "--verify-cmd",
        "echo ok",
        "--receipt-path",
        &r2_ok,
        "--relevant-paths",
        "src/t2.rs",
    ]);
    assert_eq!(v2ok_c, 0, "{v2ok_o}\n{v2ok_e}");
    let c3 = h.commit_file("src/t3.rs", "pub fn t3() -> i32 { 3 }\n", "feat: T003");
    let r3_ok = h.receipt_path("T003");
    let (v3ok_c, v3ok_o, v3ok_e) = h.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &wr,
        "--task-id",
        "T003",
        "--scope",
        "scoped",
        "--verify-cmd",
        "echo ok",
        "--receipt-path",
        &r3_ok,
        "--relevant-paths",
        "src/t3.rs",
    ]);
    assert_eq!(v3ok_c, 0, "{v3ok_o}\n{v3ok_e}");
    let hdr_all_done = h.progress_header(&base_sha, "1");
    h.write_progress(&format!(
        "{hdr_all_done}{}{}{}",
        done_row("T001", &wr, &base_sha, "src/t1.rs", &c1, &r1, &fp1, "a1"),
        done_row("T002", &wr, &base_sha, "src/t2.rs", &c2, &r2_ok, &fp2, "a2"),
        done_row("T003", &wr, &base_sha, "src/t3.rs", &c3, &r3_ok, &fp3, "a3"),
    ));
    let (f06_rc, j_f06, raw_f06) = h.run_check_isolated_json(&["--resume-packet"]);
    assert_eq!(
        f06_rc, 0,
        "F06 metadata-only bullets under resolved parent must not block RESUME_OK: {raw_f06}"
    );
    assert_eq!(
        j_f06
            .get("open_findings")
            .and_then(|o| o.get("count"))
            .and_then(JsonValue::as_i64),
        Some(0),
        "F06 expected 0 open findings for metadata-only bullets: {raw_f06}"
    );
    assert_ne!(
        json_str(&j_f06, "next_action"),
        "resolve_blockers",
        "F06 false blocker triggered: {raw_f06}"
    );

    //    - 9b (false completion prevention): arbitrary prose containing "(resolved)" / "[resolved]",
    //      explicit status transition ("status: reopened"), and independently open nested findings
    //      (OPEN, REOPENED, unresolved, pipe-cell, and non-colon ID formats) under a resolved parent
    //      must survive recovery and block false completion / CANDIDATE_READY in BOTH JSON and compact outputs.
    write_lf(
        &h.run_dir.join("findings.md"),
        "# Findings\n- [RESOLVED] R001: old fixed issue\n  - severity: low\n  - note: 0 unresolved findings\n  - file: src/unresolved.rs\n  - status: reopened\n  - R001a: independently open nested follow-up\n  - R001b — non-colon em-dash nested finding\n  - R001c | open | pipe-cell open nested finding\n  - nested follow-up | status: reopened\n  - unresolved nested regression without prefix\n- R004: Regression of issue (resolved) in v2.4, now broken again\n- R005: [OPEN] Follow-up to [resolved] R001\n",
    );
    let (_f03_full_rc, j_f03_full, raw_f03_full) = h.run_check_isolated_json(&[]);
    assert_ne!(
        j_f03_full
            .get("governance")
            .and_then(|g| g.get("release"))
            .and_then(JsonValue::as_str),
        Some("CANDIDATE_READY"),
        "open findings must block CANDIDATE_READY: {raw_f03_full}"
    );
    let (f03_default_rc, f03_default, raw_f03_default) =
        h.run_check_isolated_json(&["--resume-packet"]);
    assert_eq!(f03_default_rc, 2, "{raw_f03_default}");
    assert_eq!(
        json_str(&f03_default, "next_action"),
        "resolve_blockers",
        "{raw_f03_default}"
    );
    let (f03_default_cc, f03_default_co, f03_default_ce) = h.run_resume(&["--format", "compact"]);
    assert_eq!(f03_default_cc, 2, "{f03_default_co}\n{f03_default_ce}");
    assert!(
        f03_default_co.contains("open_findings=count:8|")
            && f03_default_co.contains("next_action=resolve_blockers")
            && !f03_default_co.contains("CANDIDATE_READY"),
        "{f03_default_co}"
    );
    write_lf(&packet_config, "[context]\nmode = \"native\"\n");
    let (f03_rc, j_f03, raw_f03) = h.run_check_isolated_json(&["--resume-packet"]);
    assert_eq!(
        json_str(j_f03.get("packet_budget").unwrap(), "status"),
        "native_unbounded",
        "{raw_f03}"
    );
    assert_default_findings(&f03_default, &j_f03, &raw_f03_default);
    assert_eq!(f03_rc, 2, "{raw_f03}");
    assert_ne!(
        json_str(&j_f03, "next_action"),
        "completed",
        "open findings must block false completion: {raw_f03}"
    );
    assert_eq!(
        json_str(&j_f03, "next_action"),
        "resolve_blockers",
        "{raw_f03}"
    );
    let f03_of = j_f03.get("open_findings").unwrap();
    assert_eq!(
        f03_of.get("count").and_then(JsonValue::as_i64),
        Some(8),
        "expected exactly 8 open findings (status: reopened, R001a, R001b, R001c, pipe reopened, unresolved, R004, R005) skipping metadata: {raw_f03}"
    );
    let f03_sums = json_str_array(f03_of, "summaries");
    for needle in [
        "status: reopened",
        "R001a:",
        "R001b —",
        "R001c | open",
        "nested follow-up | status: reopened",
        "unresolved nested regression",
        "R004:",
        "R005:",
    ] {
        assert!(
            f03_sums.iter().any(|s| s.contains(needle)),
            "missing open finding containing '{needle}': {f03_sums:?}"
        );
    }
    assert!(
        !f03_sums.iter().any(|s| s.contains("severity:")
            || s.contains("note:")
            || s.contains("file:")
            || s.contains("status: resolved")),
        "metadata sub-bullets must not become findings: {f03_sums:?}"
    );

    let (f03_cc, f03_co, f03_ce) = h.run_resume(&["--format", "compact"]);
    assert_eq!(f03_cc, 2, "{f03_co}\n{f03_ce}");
    assert!(compact_line(&f03_co, "packet_budget=").contains("|status:native_unbounded|"));
    assert_compact_findings(&f03_default_co, &f03_co);
    assert!(
        f03_co.contains("open_findings=count:8|")
            && f03_co.contains("R001a:")
            && f03_co.contains("R001b —")
            && f03_co.contains("R001c")
            && f03_co.contains("status: reopened")
            && f03_co.contains("unresolved nested regression")
            && f03_co.contains("R004:")
            && f03_co.contains("R005:")
            && f03_co.contains("next_action=resolve_blockers")
            && !f03_co.contains("CANDIDATE_READY"),
        "compact output must preserve F03 open findings & resolve_blockers: {f03_co}\n{f03_ce}"
    );

    fs::remove_file(&packet_config).unwrap();

    // 10. Optional log_excerpts must trim FIRST under tight packet_max_bytes so critical
    //     recovery fields (requirements, invariants, decisions, open_findings) are never crowded out.
    let big_log = h.run_dir.join("logs/T002_big.log");
    let big_log_s = big_log.to_string_lossy().replace('\\', "/");
    let big_marker = "BIG_LOG_EXCERPT_PADDING_0123456789_0123456789_0123456789";
    let big_cmd = format!("echo {big_marker}; echo {}; exit 1", "x".repeat(620));
    let (vf_c, vf_o, vf_e) = h.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &wr,
        "--task-id",
        "T002",
        "--scope",
        "scoped",
        "--verify-cmd",
        &big_cmd,
        "--receipt-path",
        &r2_ok,
        "--log-path",
        &big_log_s,
        "--relevant-paths",
        "src/t2.rs",
    ]);
    assert_eq!(vf_c, 1, "{vf_o}\n{vf_e}");
    assert!(
        vf_o.contains("VERIFY_FAIL: exit=1") || vf_e.contains("VERIFY_FAIL: exit=1"),
        "expected intentional big-log verification failure: {vf_o}\n{vf_e}"
    );
    let raw_big_log = fs::read_to_string(&big_log).unwrap();
    assert!(
        raw_big_log.lines().any(|line| line == big_marker),
        "expected executed big-log marker line: {raw_big_log}"
    );
    let t2_fail_again = done_row(
        "T002",
        &wr,
        &base_sha,
        "src/t2.rs",
        "none",
        &r2_ok,
        &fp2,
        "a2",
    )
    .replacen("| completed |", "| failed |", 1)
    .replacen("| PASS |", "| FAIL |", 1);
    h.write_progress(&format!(
        "{hdr_all_done}{}{}{}",
        done_row("T001", &wr, &base_sha, "src/t1.rs", &c1, &r1, &fp1, "a1"),
        t2_fail_again,
        done_row("T003", &wr, &base_sha, "src/t3.rs", &c3, &r3_ok, &fp3, "a3"),
    ));
    // Measure the full excerpt before calculating a tighter adaptive cap. Do not
    // derive it from a packet which may already have omitted the excerpt.
    write_lf(&packet_config, "[context]\nmode = \"native\"\n");
    let (wl_rc, j_with_logs, raw_wl) =
        h.run_check_isolated_json(&["--resume-packet", "--include-logs"]);
    fs::remove_file(&packet_config).unwrap();
    assert_eq!(wl_rc, 2, "{raw_wl}");
    let wl_budget = j_with_logs.get("packet_budget").unwrap();
    assert_eq!(
        json_str(wl_budget, "status"),
        "native_unbounded",
        "{raw_wl}"
    );
    assert!(
        j_with_logs
            .get("log_excerpts")
            .and_then(|m| m.get("T002"))
            .and_then(JsonValue::as_str)
            .is_some_and(|s| s.lines().any(|line| line == big_marker)),
        "native mode must collect actual big-log marker before trimming: {raw_wl}"
    );
    // Native full/bare packets isolate size calibration from adaptive trimming.
    let full_log = j_with_logs;
    assert_eq!(
        full_log.get("open_findings"),
        j_f03.get("open_findings"),
        "{raw_wl}"
    );
    let raw_full_log = raw_wl;
    write_lf(&packet_config, "[context]\nmode = \"native\"\n");
    let (no_log_rc, no_log, raw_no_log) = h.run_check_isolated_json(&["--resume-packet"]);
    assert_eq!(no_log_rc, 2, "{raw_no_log}");
    assert_eq!(
        json_str(no_log.get("packet_budget").unwrap(), "status"),
        "native_unbounded",
        "{raw_no_log}"
    );
    assert!(no_log.get("log_excerpts").is_none(), "{raw_no_log}");
    let full_log_bytes = measured_json_bytes(&full_log, &raw_full_log);
    let no_log_bytes = measured_json_bytes(&no_log, &raw_no_log);

    let compact_bytes = |raw: &str| -> i64 {
        let budget = compact_line(raw, "packet_budget=");
        let declared = budget
            .split('|')
            .find_map(|s| s.strip_prefix("bytes:"))
            .unwrap()
            .parse::<i64>()
            .unwrap();
        assert_eq!(declared, raw.len() as i64, "{raw}");
        declared
    };
    let compact_trim_floor = |raw: &str, savings: i64, omitted: i64| {
        let meta = format!("packet_budget=mode:adaptive|bytes:{max_cap}|max:{max_cap}|status:trimmed_optional|omitted_optional:{omitted}|telemetry:UNKNOWN");
        compact_bytes(raw) - savings - compact_line(raw, "packet_budget=").len() as i64
            + meta.len() as i64
    };
    let assert_capped_compact = |raw: &str, cap: i64, status: &str| {
        let budget = compact_line(raw, "packet_budget=");
        assert!(budget.starts_with("packet_budget=mode:adaptive|"), "{raw}");
        assert!(
            budget.contains(&format!("|max:{cap}|status:{status}|omitted_optional:")),
            "{raw}"
        );
        let omitted = budget
            .split('|')
            .find_map(|s| s.strip_prefix("omitted_optional:"))
            .unwrap()
            .parse::<i64>()
            .unwrap();
        assert!(omitted > 0, "{raw}");
        if status == "expanded_required" {
            assert!(
                compact_bytes(raw) > cap && budget.contains("|hint:expand_or_decompose|"),
                "{raw}"
            );
        } else {
            assert!(compact_bytes(raw) <= cap, "{raw}");
        }
        omitted
    };
    let (full_c, full_co, full_ce) = h.run_resume(&["--include-logs", "--format", "compact"]);
    let (bare_c, bare_co, bare_ce) = h.run_resume(&["--format", "compact"]);
    assert_eq!(full_c, 2, "{full_co}\n{full_ce}");
    assert_eq!(bare_c, 2, "{bare_co}\n{bare_ce}");
    assert!(compact_line(&full_co, "packet_budget=").contains("|status:native_unbounded|"));
    assert!(compact_line(&bare_co, "packet_budget=").contains("|status:native_unbounded|"));
    assert!(compact_line(&full_co, "log_excerpt|T002|").contains(big_marker));
    assert!(!bare_co.contains("log_excerpt|"));

    let required_json = [
        "requirements",
        "invariants",
        "decisions",
        "remaining_criteria",
        "blockers",
        "artifact_refs",
        "verified_receipts",
        "next_action",
    ];
    let required_compact = [
        "requirements=",
        "invariants=",
        "decisions=",
        "remaining_criteria=",
        "unproven_work=",
        "refs=",
        "verified_receipts=",
        "next_action=",
    ];
    let assert_required_json = |packet: &JsonValue, raw: &str| {
        for key in required_json {
            assert_eq!(packet.get(key), full_log.get(key), "lost {key}: {raw}");
        }
        assert_default_findings(packet, &full_log, raw);
        assert_eq!(
            json_str(packet.get("log_excerpts").unwrap(), "_omitted"),
            "(+1 omitted; see logs_dir)",
            "{raw}"
        );
        assert!(
            packet.get("log_excerpts").unwrap().get("T002").is_none(),
            "{raw}"
        );
    };
    let assert_required_compact = |raw: &str| {
        assert_compact_findings(raw, &full_co);
        for prefix in required_compact {
            assert_eq!(
                compact_line(raw, prefix),
                compact_line(&full_co, prefix),
                "{raw}"
            );
        }
        assert!(
            raw.contains("open_findings=count:8|")
                && raw.contains("log_excerpt|_omitted|(+1 omitted; see logs_dir)")
                && !raw.contains("log_excerpt|T002|"),
            "{raw}"
        );
    };

    // Independently prove required expansion at the supported minimum; this is
    // not a successful trim-order witness.
    set_adaptive_cap(min_cap);
    let (exp_rc, expanded, raw_exp) =
        h.run_check_isolated_json(&["--resume-packet", "--include-logs"]);
    assert_eq!(exp_rc, 2, "{raw_exp}");
    let exp_bytes = assert_capped_json(&expanded, &raw_exp, min_cap, "expanded_required");
    assert_required_json(&expanded, &raw_exp);
    let (exp_c, exp_co, exp_ce) = h.run_resume(&["--include-logs", "--format", "compact"]);
    assert_eq!(exp_c, 2, "{exp_co}\n{exp_ce}");
    let exp_omitted_c = assert_capped_compact(&exp_co, min_cap, "expanded_required");
    assert_required_compact(&exp_co);

    // Compute the logs-only trim floor at MAX from native bare output plus
    // the exact omission marker and budget metadata. Only choose the strict
    // ranking witness when the floor fits; otherwise test the supported MAX
    // against the separately measured fully trimmed minimum.
    let omitted_json_field = r#","log_excerpts":{"_omitted":"(+1 omitted; see logs_dir)"}"#;
    let omitted_compact_line = "log_excerpt|_omitted|(+1 omitted; see logs_dir)\n";
    let json_priority_floor =
        json_trim_floor(&no_log, no_log_bytes, -(omitted_json_field.len() as i64), 1);
    let compact_priority_floor =
        compact_trim_floor(&bare_co, -(omitted_compact_line.len() as i64), 1);
    let midpoint_cap = |full: i64, bare: i64, floor: i64| {
        assert!(
            full - bare > 128,
            "insufficient optional span: full={full}, bare={bare}"
        );
        (bare + (full - bare) / 2).max(floor).min(max_cap)
    };
    let tight_logs_budget = midpoint_cap(full_log_bytes, no_log_bytes, json_priority_floor);
    let compact_cap = midpoint_cap(
        compact_bytes(&full_co),
        compact_bytes(&bare_co),
        compact_priority_floor,
    );
    let json_expected_status = if json_priority_floor <= max_cap {
        "trimmed_optional"
    } else {
        let omitted = json_i64(expanded.get("packet_budget").unwrap(), "omitted_optional").unwrap();
        let minimum = json_trim_floor(&expanded, exp_bytes, 0, omitted);
        eprintln!("F02 step10 JSON no-fit priority_floor={json_priority_floor} minimum={minimum} max={max_cap}");
        if minimum > max_cap {
            "expanded_required"
        } else {
            "trimmed_optional"
        }
    };
    let compact_expected_status = if compact_priority_floor <= max_cap {
        "trimmed_optional"
    } else {
        let minimum = compact_trim_floor(&exp_co, 0, exp_omitted_c);
        eprintln!("F02 step10 compact no-fit priority_floor={compact_priority_floor} minimum={minimum} max={max_cap}");
        if minimum > max_cap {
            "expanded_required"
        } else {
            "trimmed_optional"
        }
    };
    set_adaptive_cap(tight_logs_budget);
    let (tl_rc, j_trimmed_logs, raw_tl) =
        h.run_check_isolated_json(&["--resume-packet", "--include-logs"]);
    assert_eq!(tl_rc, 2, "{raw_tl}");
    let tl_bytes = assert_capped_json(
        &j_trimmed_logs,
        &raw_tl,
        tight_logs_budget,
        json_expected_status,
    );
    assert_required_json(&j_trimmed_logs, &raw_tl);
    if json_priority_floor <= max_cap {
        assert_eq!(
            json_i64(
                j_trimmed_logs.get("packet_budget").unwrap(),
                "omitted_optional"
            ),
            Some(1),
            "{raw_tl}"
        );
        for key in ["completed", "evidence_attention", "open_findings"] {
            assert_eq!(
                j_trimmed_logs.get(key),
                full_log.get(key),
                "log-first priority lost {key}: {raw_tl}"
            );
        }
    }
    set_adaptive_cap(compact_cap);
    let (trim_c, trim_co, trim_ce) = h.run_resume(&["--include-logs", "--format", "compact"]);
    assert_eq!(trim_c, 2, "{trim_co}\n{trim_ce}");
    let trim_omitted_c = assert_capped_compact(&trim_co, compact_cap, compact_expected_status);
    assert_required_compact(&trim_co);
    if compact_priority_floor <= max_cap {
        assert_eq!(trim_omitted_c, 1, "{trim_co}");
        for prefix in ["completed=", "evidence_attention=", "open_findings="] {
            assert_eq!(
                compact_line(&trim_co, prefix),
                compact_line(&full_co, prefix),
                "log-first priority lost {prefix}: {trim_co}"
            );
        }
    }
    eprintln!("F02 step10 root={} json_full={} json_bare={} cap={} json_trim={} json_expanded={} json_priority_floor={} json_omitted={} compact_full={} compact_bare={} compact_cap={} compact_trim={} compact_expanded={} compact_priority_floor={} compact_omitted={} pretty_full={} pretty_trim={} pretty_expanded={}", h.repo.to_string_lossy().len(), full_log_bytes, no_log_bytes, tight_logs_budget, tl_bytes, exp_bytes, json_priority_floor, json_i64(j_trimmed_logs.get("packet_budget").unwrap(), "omitted_optional").unwrap(), compact_bytes(&full_co), compact_bytes(&bare_co), compact_cap, compact_bytes(&trim_co), compact_bytes(&exp_co), compact_priority_floor, trim_omitted_c, raw_full_log.len(), raw_tl.len(), raw_exp.len());
    fs::remove_file(&packet_config).unwrap();

    // Security checks below still inspect the default adaptive packet for leaks.
    // If an excerpt was omitted, require an explicit omission and the raw-log
    // pointer and failure blocker; native mode separately proves redaction of
    // the actual collected excerpt, so omission cannot mask a redaction defect.
    let assert_adaptive_excerpt = |packet: &JsonValue, raw: &str, marker: &str| {
        let budget = packet.get("packet_budget").unwrap();
        assert_eq!(json_str(budget, "mode"), "adaptive", "{raw}");
        let excerpts = packet.get("log_excerpts").unwrap();
        if let Some(excerpt) = excerpts.get("T002").and_then(JsonValue::as_str) {
            assert!(excerpt.contains(marker), "expected diagnostic: {raw}");
        } else {
            assert_eq!(
                json_str(excerpts, "_omitted"),
                "(+1 omitted; see logs_dir)",
                "{raw}"
            );
            assert!(
                matches!(
                    json_str(budget, "status").as_str(),
                    "trimmed_optional" | "expanded_required"
                ) && json_i64(budget, "omitted_optional").is_some_and(|n| n >= 1),
                "omission requires explicit budget metadata: {raw}"
            );
        }
        assert!(
            json_str_array(packet.get("blockers").unwrap(), "unproven_work")
                .iter()
                .any(|s| s.starts_with("T002:") && s.contains("VERIFY_FAILED_RECEIPT")),
            "failed verification blocker must survive: {raw}"
        );
        assert_eq!(
            json_str(packet.get("artifact_refs").unwrap(), "logs_dir"),
            h.run_dir.join("logs").to_string_lossy().replace('\\', "/"),
            "{raw}"
        );
    };
    let assert_adaptive_compact_excerpt = |raw: &str, marker: &str| {
        assert!(raw.contains("packet_budget=mode:adaptive|"), "{raw}");
        if raw.contains("log_excerpt|T002|") {
            assert!(raw.contains(marker), "expected diagnostic: {raw}");
        } else {
            assert!(
                raw.contains("log_excerpt|_omitted|(+1 omitted; see logs_dir)")
                    && (raw.contains("status:trimmed_optional")
                        || raw.contains("status:expanded_required")),
                "omission requires explicit budget metadata: {raw}"
            );
        }
        assert!(
            raw.contains("T002:")
                && raw.contains("VERIFY_FAILED_RECEIPT")
                && raw.contains("logs_dir:"),
            "failed verification blocker and log source must survive: {raw}"
        );
    };

    // 11. F01 end-to-end resume-packet guarantee: sensitive PEM body from an oversized (>2 MiB)
    //     failed verify log with tail_start strictly inside the unterminated PEM body
    //     (41 B * 1700 = 69,700 B > 65,536 B) must be redacted and never reach --resume-packet --include-logs.
    let pem_resume_log = h.run_dir.join("logs/T002_pem_shift.log");
    let mut prl = String::with_capacity(2_300_000);
    prl.push_str(&"x\n".repeat(1_100_000));
    prl.push_str("-----BEGIN PRIVATE KEY-----\n");
    for _ in 0..1700 {
        prl.push_str("RESUME_PACKET_PEM_SECRET_DO_NOT_LEAK_XYZ\n");
    }
    prl.push_str(&"z".repeat(10));
    std::fs::write(&pem_resume_log, &prl).unwrap();
    let prl_s = pem_resume_log.to_string_lossy().replace('\\', "/");
    let (v_pem_c, _, _) = h.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &wr,
        "--task-id",
        "T002",
        "--scope",
        "scoped",
        "--verify-cmd",
        "exit 1",
        "--receipt-path",
        &r2_ok,
        "--log-path",
        &prl_s,
        "--relevant-paths",
        "src/t2.rs",
    ]);
    assert_ne!(v_pem_c, 0);
    // Re-write the oversized shifted PEM log after verify-run overwrote it.
    std::fs::write(&pem_resume_log, &prl).unwrap();
    let (pem_j_rc, j_pem_res, raw_pem_res) =
        h.run_check_isolated_json(&["--resume-packet", "--include-logs"]);
    assert_eq!(pem_j_rc, 2, "{raw_pem_res}");
    assert!(
        !raw_pem_res.contains("RESUME_PACKET_PEM_SECRET_DO_NOT_LEAK_XYZ"),
        "sensitive PEM body must never reach JSON resume packet: {raw_pem_res}"
    );
    assert_adaptive_excerpt(&j_pem_res, &raw_pem_res, "[REDACTED_PEM_BLOCK]");
    let (pem_ac, pem_ao, pem_ae) = h.run_resume(&["--include-logs", "--format", "compact"]);
    assert_eq!(pem_ac, 2, "{pem_ao}\n{pem_ae}");
    assert!(
        !pem_ao.contains("RESUME_PACKET_PEM_SECRET_DO_NOT_LEAK_XYZ"),
        "sensitive PEM body must never reach adaptive compact resume packet: {pem_ao}"
    );
    assert_adaptive_compact_excerpt(&pem_ao, "[REDACTED_PEM_BLOCK]");

    write_lf(&packet_config, "[context]\nmode = \"native\"\n");
    let (pem_nrc, pem_native, raw_pem_native) =
        h.run_check_isolated_json(&["--resume-packet", "--include-logs"]);
    let (pem_cc, pem_co, pem_ce) = h.run_resume(&["--include-logs", "--format", "compact"]);
    fs::remove_file(&packet_config).unwrap();
    assert_eq!(pem_nrc, 2, "{raw_pem_native}");
    assert_eq!(
        json_str(pem_native.get("packet_budget").unwrap(), "status"),
        "native_unbounded",
        "{raw_pem_native}"
    );
    assert!(
        !raw_pem_native.contains("RESUME_PACKET_PEM_SECRET_DO_NOT_LEAK_XYZ"),
        "sensitive PEM body must never reach native JSON resume packet: {raw_pem_native}"
    );
    let pem_exc_j = pem_native
        .get("log_excerpts")
        .and_then(|m| m.get("T002"))
        .and_then(JsonValue::as_str)
        .expect("expected log_excerpts.T002 in native JSON resume packet");
    assert!(
        pem_exc_j.contains("[REDACTED_PEM_BLOCK]"),
        "expected [REDACTED_PEM_BLOCK] in JSON log_excerpts.T002: {pem_exc_j}"
    );
    assert!(
        pem_co.contains("status:native_unbounded"),
        "expected untrimmed compact packet: {pem_co}"
    );
    assert_eq!(pem_cc, 2, "{pem_co}\n{pem_ce}");
    assert!(
        !pem_co.contains("RESUME_PACKET_PEM_SECRET_DO_NOT_LEAK_XYZ"),
        "sensitive PEM body must never reach compact resume packet: {pem_co}\n{pem_ce}"
    );
    assert!(
        pem_co.contains("log_excerpt|T002|") && pem_co.contains("[REDACTED_PEM_BLOCK]"),
        "expected redacted T002 log_excerpt in compact resume packet: {pem_co}\n{pem_ce}"
    );

    // 12. F05 end-to-end resume-packet guarantee: synthetic URL userinfo credentials in an
    //     oversized single-line log head cut before `@` must never reach JSON or compact resume packets.
    let _ = fs::remove_file(h.run_dir.join("findings.md"));
    let f05_resume_log = h.run_dir.join("logs/T002_f05_url_head.log");
    let mut f05_body = String::with_capacity(2_300_000);
    f05_body.push_str("boot https://svc_acct:F05_RESUME_URL_SECRET_");
    f05_body.push_str(&"q".repeat(520));
    f05_body.push_str("@example.invalid/hook ");
    f05_body.push_str(&"m".repeat(2_200_000));
    f05_body.push_str(" F05_RESUME_TAIL_DIAG\n");
    std::fs::write(&f05_resume_log, &f05_body).unwrap();
    let f05_s = f05_resume_log.to_string_lossy().replace('\\', "/");
    let (v_f05_c, _, _) = h.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &wr,
        "--task-id",
        "T002",
        "--scope",
        "scoped",
        "--verify-cmd",
        "exit 1",
        "--receipt-path",
        &r2_ok,
        "--log-path",
        &f05_s,
        "--relevant-paths",
        "src/t2.rs",
    ]);
    assert_ne!(v_f05_c, 0);
    std::fs::write(&f05_resume_log, &f05_body).unwrap();
    let (f05_j_rc, j_f05_res, raw_f05_res) =
        h.run_check_isolated_json(&["--resume-packet", "--include-logs"]);
    assert_eq!(f05_j_rc, 2, "{raw_f05_res}");
    assert!(
        !raw_f05_res.contains("F05_RESUME_URL_SECRET_") && !raw_f05_res.contains("svc_acct:"),
        "F05 URL credential must never reach JSON resume packet: {raw_f05_res}"
    );
    assert_adaptive_excerpt(&j_f05_res, &raw_f05_res, "F05_RESUME_TAIL_DIAG");
    let (f05_ac, f05_ao, f05_ae) = h.run_resume(&["--include-logs", "--format", "compact"]);
    assert_eq!(f05_ac, 2, "{f05_ao}\n{f05_ae}");
    assert!(
        !f05_ao.contains("F05_RESUME_URL_SECRET_") && !f05_ao.contains("svc_acct:"),
        "F05 URL credential must never reach adaptive compact resume packet: {f05_ao}"
    );
    assert_adaptive_compact_excerpt(&f05_ao, "F05_RESUME_TAIL_DIAG");

    write_lf(&packet_config, "[context]\nmode = \"native\"\n");
    let (f05_nrc, f05_native, raw_f05_native) =
        h.run_check_isolated_json(&["--resume-packet", "--include-logs"]);
    let (f05_cc, f05_co, f05_ce) = h.run_resume(&["--include-logs", "--format", "compact"]);
    fs::remove_file(&packet_config).unwrap();
    assert_eq!(f05_nrc, 2, "{raw_f05_native}");
    assert_eq!(
        json_str(f05_native.get("packet_budget").unwrap(), "status"),
        "native_unbounded",
        "{raw_f05_native}"
    );
    assert!(
        !raw_f05_native.contains("F05_RESUME_URL_SECRET_") && !raw_f05_native.contains("svc_acct:"),
        "F05 URL credential must never reach native JSON resume packet: {raw_f05_native}"
    );
    let f05_exc_j = f05_native
        .get("log_excerpts")
        .and_then(|m| m.get("T002"))
        .and_then(JsonValue::as_str)
        .expect("expected native log_excerpts.T002 for F05");
    assert!(
        f05_exc_j.contains("F05_RESUME_TAIL_DIAG"),
        "expected tail diagnostic in F05 JSON excerpt: {f05_exc_j}"
    );
    assert!(
        f05_co.contains("status:native_unbounded"),
        "expected untrimmed compact packet: {f05_co}"
    );
    assert_eq!(f05_cc, 2, "{f05_co}\n{f05_ce}");
    assert!(
        !f05_co.contains("F05_RESUME_URL_SECRET_") && !f05_co.contains("svc_acct:"),
        "F05 URL credential must never reach compact resume packet: {f05_co}\n{f05_ce}"
    );
    assert!(
        f05_co.contains("F05_RESUME_TAIL_DIAG"),
        "expected tail diagnostic in F05 compact excerpt: {f05_co}\n{f05_ce}"
    );
}

#[test]
fn dispatch_record_blocks_unresolved_checkpoint_ownership() {
    let h = RunHarness::new("ri-dispatch-recovery", "ship");
    let config = h.repo.join(".b3/config.toml");
    write_lf(&config, "[parallel]\nmax_concurrency = 2\n");
    let base = h.head_sha();
    let root = h.repo_str();
    let fp = "b".repeat(64);
    let header = h.progress_header(&base, "1");
    let current_row = |agent: &str, mode: &str| {
        format!(
            "| T001 | in_progress | execution | {mode} | {root} | {base} | src/a.rs | none | pending | pending | pending | {fp} | none | {agent} | 1 | {fp} |\n"
        )
    };
    let sections = |task: &str, agent: &str| {
        format!(
            "\n## Active dispatch\n| work_id | phase | subagent_id | dispatch_plan_version | dispatch_fingerprint | read_paths | write_paths |\n|---|---|---|---|---|---|---|\n| {task} | execution | {agent} | 1 | {fp} | none | src/a.rs |\n"
        )
    };
    let record =
        |task, agent, mode, path| h.dispatch_record(task, agent, "1", &fp, mode, &h.repo, path, "");
    let assert_recovery = |(code, out, err)| {
        assert_eq!(code, 2, "{out}\n{err}");
        assert!(
            format!("{out}\n{err}").contains("DISPATCH_RECOVERY_REQUIRED"),
            "{out}\n{err}"
        );
    };

    // A progress-only sequential writer blocks unrelated work, not just overlapping paths.
    h.write_progress(&format!("{header}{}", current_row("owner-a", "SEQUENTIAL")));
    assert_recovery(record(
        "T002",
        "owner-b",
        "SHARED_DISJOINT_WRITES",
        "src/b.rs",
    ));
    // A stale snapshot cannot install another agent for the same in-progress task.
    assert_recovery(record("T001", "wrong-agent", "SEQUENTIAL", "src/a.rs"));

    // Research-style active dispatch entries also protect ownership without a task row.
    h.write_progress(&format!("{header}{}", sections("T001", "owner-a")));
    assert_recovery(record(
        "T002",
        "owner-b",
        "SHARED_DISJOINT_WRITES",
        "src/a.rs",
    ));

    // A data row with scope but no identity is ambiguous ownership, not an empty table.
    let incomplete =
        sections("T001", "owner-a").replace(&format!("owner-a | 1 | {fp}"), "none | none | none");
    h.write_progress(&format!("{header}{incomplete}"));
    assert_recovery(record(
        "T002",
        "owner-b",
        "SHARED_DISJOINT_WRITES",
        "src/a.rs",
    ));

    // Even a matching claim without its record cannot authorize a fresh dispatch.
    let row = current_row("owner-a", "SHARED_DISJOINT_WRITES");
    h.write_progress(&format!("{header}{row}"));
    assert_recovery(record(
        "T001",
        "owner-a",
        "SHARED_DISJOINT_WRITES",
        "src/a.rs",
    ));

    // Record the normal first dispatch before marking it active in progress.
    h.write_progress(&header);
    let (code, out, err) = record("T001", "owner-a", "SHARED_DISJOINT_WRITES", "src/a.rs");
    assert_eq!(code, 0, "{out}\n{err}");

    // One active dispatch can appear in both views without consuming extra slots.
    h.write_progress(&format!("{header}{row}{}", sections("T001", "owner-a")));
    write_lf(&config, "[parallel]\nmax_concurrency = 1\n");
    let (code, out, err) = record("T002", "owner-b", "SHARED_DISJOINT_WRITES", "src/b.rs");
    assert_eq!(code, 2, "{out}\n{err}");
    assert!(format!("{out}\n{err}").contains("DISPATCH_CAPACITY_EXHAUSTED: active=1 max=1"));
    write_lf(&config, "[parallel]\nmax_concurrency = 2\n");

    h.write_progress(&format!("{header}{row}{}", sections("T001", "wrong-agent")));
    assert_recovery(record(
        "T002",
        "owner-b",
        "SHARED_DISJOINT_WRITES",
        "src/b.rs",
    ));
    h.write_progress(&format!("{header}{row}{}", sections("T001", "owner-a")));
    let (code, out, err) = record("T002", "owner-b", "SHARED_DISJOINT_WRITES", "src/b.rs");
    assert_eq!(code, 0, "{out}\n{err}");

    // Confirmed exit releases the slot even before the matching progress projection is refreshed.
    assert_eq!(h.dispatch_exit("T001", "owner-a", true, "failed").0, 0);
    let (code, out, err) = record("T003", "owner-c", "SHARED_DISJOINT_WRITES", "src/a.rs");
    assert_eq!(code, 0, "{out}\n{err}");
}

#[test]
fn research_dispatch_records_before_projecting_active_ownership() {
    let h = RunHarness::new("ri-research-dispatch-recovery", "research-ship");
    let fp = "c".repeat(64);
    let base = h.head_sha();
    let root = h.repo_str();
    let header = format!(
        "# Research Ship Progress\n- run_base_sha: {base}\n\n## Units\n| id | status | phase | exec_mode | worker_root | base_sha | scope | integration | readiness | unit_spec_fingerprint | commit_shas | evidence_refs |\n| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |\n"
    );
    let row = |status| {
        format!(
            "| U001 | {status} | C | SHARED_READ_ONLY | {root} | {base} | src/a.rs | pending | ready | {fp} | | |\n"
        )
    };
    let active = format!(
        "\n## Active dispatch\n| work_id | phase | subagent_id | dispatch_plan_version | dispatch_fingerprint | read_paths | write_paths |\n| --- | --- | --- | --- | --- | --- | --- |\n| U001 | C | reader | 1 | {fp} | src/a.rs | |\n"
    );
    let record = || {
        h.b3(&[
            "guard",
            "run-dispatch",
            "--repo-root",
            &root,
            "--namespace",
            "research-ship",
            "--run-id",
            &h.run_id,
            "--action",
            "record",
            "--task-id",
            "U001",
            "--agent-id",
            "reader",
            "--plan-version",
            "1",
            "--fingerprint",
            &fp,
            "--stage",
            "C",
            "--mode",
            "SHARED_READ_ONLY",
            "--worker-root",
            &root,
            "--read-paths",
            "src/a.rs",
        ])
    };
    h.write_progress(&format!("{header}{}{active}", row("in_progress")));
    let (code, out, err) = record();
    assert_eq!(code, 2, "{out}\n{err}");
    assert!(format!("{out}\n{err}").contains("DISPATCH_RECOVERY_REQUIRED"));
    h.write_progress(&format!("{header}{}", row("pending")));
    let (missing, out, err) = h.dispatch_record(
        "U001",
        "reader",
        "1",
        &fp,
        "SHARED_READ_ONLY",
        &h.repo,
        "",
        "src/a.rs",
    );
    assert_eq!(missing, 1, "{out}\n{err}");
    assert!(format!("{out}\n{err}").contains("--stage"));
    for stage in ["none", "[]"] {
        let (code, out, err) = h.dispatch_with_stage("U001", "reader", "1", &fp, stage, "src/a.rs");
        assert_eq!(code, 1, "{out}\n{err}");
    }
    let (code, out, err) = record();
    assert_eq!(code, 0, "{out}\n{err}");
    h.write_progress(&format!("{header}{}{active}", row("in_progress")));
    write_lf(
        &h.repo.join(".b3/config.toml"),
        "[parallel]\nmax_concurrency = 1\n",
    );
    assert_eq!(h.dispatch_exit("U001", "reader", true, "completed").0, 0);
    h.write_progress(&format!("{header}{}", row("pending")));
    let (code, out, err) = h.dispatch_with_stage("U001", "reader-d", "1", &fp, "D", "src/d.rs");
    assert_eq!(code, 0, "{out}\n{err}");
    assert_eq!(h.dispatch_exit("U001", "reader-d", true, "completed").0, 0);
    let record_next = || {
        h.b3(&[
            "guard",
            "run-dispatch",
            "--repo-root",
            &root,
            "--namespace",
            "research-ship",
            "--run-id",
            &h.run_id,
            "--action",
            "record",
            "--task-id",
            "U002",
            "--agent-id",
            "reader-b",
            "--plan-version",
            "1",
            "--fingerprint",
            &fp,
            "--stage",
            "C",
            "--mode",
            "SHARED_READ_ONLY",
            "--worker-root",
            &root,
            "--read-paths",
            "src/b.rs",
        ])
    };
    h.write_progress(&format!(
        "{}| U001 | in_progress | D | SHARED_DISJOINT_WRITES | {root} | {base} | src/d.rs | none | pending | pending | pending | {fp} | none | reader-d | 1 | {fp} |\n{active}",
        h.research_progress_header(&base, "1")
    ));
    let (code, out, err) = record_next();
    assert_eq!(code, 2, "conflicting historical phases: {out}\n{err}");
    let next_stage = row("in_progress").replace("| C |", "| D |");
    h.write_progress(&format!("{header}{next_stage}{active}"));
    let (code, out, err) = record_next();
    assert_eq!(code, 2, "{out}\n{err}");
    assert!(format!("{out}\n{err}").contains("DISPATCH_RECOVERY_REQUIRED"));
    h.write_progress(&format!("{header}{}{active}", row("in_progress")));
    let (code, out, err) = record_next();
    assert_eq!(code, 0, "{out}\n{err}");
}

#[test]
fn literal_none_identity_survives_dispatch_and_recovery() {
    let h = RunHarness::new("ri-literal-none", "ship");
    let base = h.head_sha();
    let root = h.repo_str();
    h.write_plan("# Plan\n- plan_id: test-plan\n- version: 1\n## Tasks\n### none\n- depends_on: []\n- scope: src/a.rs\n- acceptance_criteria:\n  - AC1: change a\n- verification: echo ok\n");
    let fp = h.task_fp("none");
    let (code, out, err) = h.b3(&[
        "guard",
        "check-wave",
        "--repo-root",
        &root,
        "--partition",
        "--wave-specs",
        "none=src/a.rs",
    ]);
    assert_eq!(code, 0, "{out}\n{err}");
    assert!(out.contains("admitted_tasks=none"), "{out}");
    h.write_progress(&format!(
        "{}{}",
        h.progress_header(&base, "1"),
        pending_row("none", &root, &base, "src/a.rs", &fp)
    ));
    let (code, out, err) = h.dispatch_record(
        "none",
        "agent-a",
        "1",
        &fp,
        "SHARED_DISJOINT_WRITES",
        &h.repo,
        "src/a.rs",
        "",
    );
    assert_eq!(code, 0, "{out}\n{err}");
    h.write_progress(&format!("{}| none | in_progress | execution | SHARED_DISJOINT_WRITES | {root} | {base} | src/a.rs | none | pending | pending | pending | {fp} | none | agent-a | 1 | {fp} |\n", h.progress_header(&base, "1")));
    let (_, state, out) = h.run_check_json(&["--host-workers", "agent-a=running"]);
    assert!(!out.contains("malformed_task_id"), "{out}");
    assert!(!out.contains("unresolved_active"), "{out}");
    let reservations = state
        .get("active_reservations")
        .and_then(JsonValue::as_array)
        .unwrap();
    assert_eq!(reservations.len(), 1, "{out}");
    assert_eq!(json_str(&reservations[0], "task_id"), "none", "{out}");
    let (code, out, err) = h.dispatch_record(
        "T002",
        "agent-b",
        "1",
        &fp,
        "SHARED_DISJOINT_WRITES",
        &h.repo,
        "src/a.rs",
        "",
    );
    assert_eq!(code, 2, "{out}\n{err}");

    let records: Vec<_> = fs::read_dir(h.run_dir.join("dispatches"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    assert_eq!(records.len(), 1);
    fs::remove_file(&records[0]).unwrap();
    let (code, out, err) = h.dispatch_record(
        "T002",
        "agent-b",
        "1",
        &fp,
        "SHARED_DISJOINT_WRITES",
        &h.repo,
        "src/b.rs",
        "",
    );
    assert_eq!(code, 2, "{out}\n{err}");
    assert!(format!("{out}\n{err}").contains("DISPATCH_RECOVERY_REQUIRED"));
}

#[test]
fn research_phase_consistency_across_pending_invalid_and_exit() {
    let h = RunHarness::new("ri-f03-consistency", "research-ship");
    h.commit_file("sources/s1.md", "Source 1\n", "s1");
    h.write_manifest("s1", "sources/s1.md");
    h.write_plan(
        r#"# Research Phase Consistency
- version: 1

## Units
### U001
- depends_on: []
- required_sources: S001
- owned_files: docs/u1.md
- acceptance_criteria:
  - AC1: ok
- verification: echo ok

### U002
- depends_on: []
- required_sources: S001
- owned_files: docs/u2.md
- acceptance_criteria:
  - AC1: ok
- verification: echo ok
"#,
    );
    h.write_evidence_index(&evidence_index(&[(
        "S001",
        "sources/s1.md",
        "evidence/s1.manifest",
    )]));
    let fp1 = h.plan_fp_for(
        &h.plan_path(),
        Some(&h.run_dir.join("evidence-index.md")),
        "U001",
    );
    let fp2 = h.plan_fp_for(
        &h.plan_path(),
        Some(&h.run_dir.join("evidence-index.md")),
        "U002",
    );
    let wr = h.repo_str();
    let base = h.head_sha();
    let header = h.research_progress_header(&base, "1");
    let row = |id: &str, status: &str, phase: &str, fp: &str, agent: &str| {
        format!(
            "| {id} | {status} | {phase} | SHARED_DISJOINT_WRITES | {wr} | {base} | docs/{}.md | none | pending | pending | pending | {fp} | evidence/s1.manifest | {agent} | 1 | {fp} |\n",
            id.to_ascii_lowercase()
        )
    };

    // 1. Invalid stages rejected at record time.
    for bad_stage in ["Z", "C:integrated", "AB"] {
        let (code, out, err) =
            h.dispatch_with_stage("U001", "bad-rec", "1", &fp1, bad_stage, "docs/u1.md");
        assert_eq!(code, 1, "stage={bad_stage}: {out}\n{err}");
    }

    // Record valid dispatch at stage C.
    assert_eq!(
        h.dispatch_with_stage("U001", "reader", "1", &fp1, "C", "docs/u1.md")
            .0,
        0
    );
    let spec_c = format!(
        "task=U001,agent=reader,version=1,fp={fp1},stage=C,mode=SHARED_DISJOINT_WRITES,worker_root={wr}"
    );

    // 2. Pending phase mismatch rejects stale result acceptance; matching/empty pending & in_progress accept.
    for (status, phase, expect_accept) in [
        ("pending", "D", false),
        ("pending", "Z", false),
        ("pending", "C", true),
        ("pending", "none", true),
        ("in_progress", "C", true),
    ] {
        h.write_progress(&format!(
            "{header}{}",
            row("U001", status, phase, &fp1, "reader")
        ));
        let (code, json, raw) = h.run_check_json(&[
            "--accept-result",
            &spec_c,
            "--host-workers",
            "reader=exited",
        ]);
        let acc = json_str(&json, "result_acceptance");
        if expect_accept {
            assert_eq!(code, 0, "status={status} phase={phase}: {raw}");
            assert_eq!(acc, "RESULT_ACCEPT", "status={status} phase={phase}: {raw}");
        } else {
            assert_eq!(code, 2, "status={status} phase={phase}: {raw}");
            assert_eq!(
                acc, "RESULT_REJECT:DISPATCH_IDENTITY_MISMATCH",
                "status={status} phase={phase}: {raw}"
            );
        }
    }

    // 3. Invalid stage rejected at result acceptance.
    h.write_progress(&format!(
        "{header}{}",
        row("U001", "in_progress", "C", &fp1, "reader")
    ));
    let spec_z = format!(
        "task=U001,agent=reader,version=1,fp={fp1},stage=Z,mode=SHARED_DISJOINT_WRITES,worker_root={wr}"
    );
    let (code, json, raw) = h.run_check_json(&[
        "--accept-result",
        &spec_z,
        "--host-workers",
        "reader=running",
    ]);
    assert_eq!(code, 2, "{raw}");
    assert_eq!(
        json_str(&json, "result_acceptance"),
        "RESULT_REJECT:DISPATCH_IDENTITY_MISMATCH"
    );

    // 4. Confirmed exit with valid matching stage releases ownership; mismatched phase does not.
    assert_eq!(h.dispatch_exit("U001", "reader", true, "completed").0, 0);
    // Record-before-active transition preserved when pending row still shows prior stage C.
    h.write_progress(&format!(
        "{header}{}",
        row("U001", "pending", "C", &fp1, "none")
    ));
    let (code, out, err) = h.dispatch_with_stage("U001", "reader-d", "1", &fp1, "D", "docs/u1.md");
    assert_eq!(
        code, 0,
        "record-before-active from pending C -> D: {out}\n{err}"
    );
    assert_eq!(h.dispatch_exit("U001", "reader-d", true, "completed").0, 0);

    // Mismatched exited dispatch (progress at D, exited dispatch reader at C) must block recovery.
    h.write_progress(&format!(
        "{header}{}",
        row("U001", "in_progress", "D", &fp1, "reader")
    ));
    let (code, out, err) = h.dispatch_with_stage("U002", "other", "1", &fp2, "C", "docs/u2.md");
    assert_eq!(code, 2, "{out}\n{err}");
    assert!(format!("{out}\n{err}").contains("DISPATCH_RECOVERY_REQUIRED"));

    // Matching exited dispatch releases ownership so U002 can record.
    h.write_progress(&format!(
        "{header}{}",
        row("U001", "in_progress", "C", &fp1, "reader")
    ));
    let (code, out, err) = h.dispatch_with_stage("U002", "other", "1", &fp2, "C", "docs/u2.md");
    assert_eq!(code, 0, "{out}\n{err}");
    assert_eq!(h.dispatch_exit("U002", "other", true, "completed").0, 0);

    // 5. Invalid stage on disk in active dispatch record and in progress/active table fails recovery and run-check.
    h.write_progress(&format!(
        "{header}{}",
        row("U001", "in_progress", "Z", &fp1, "none")
    ));
    let (code, out, err) = h.dispatch_with_stage("U002", "other-2", "1", &fp2, "C", "docs/u2.md");
    assert_eq!(code, 2, "{out}\n{err}");
    let (_, j_bad, raw_bad) = h.run_check_json(&[]);
    assert!(
        json_str_array(&j_bad, "malformed_reasons")
            .iter()
            .any(|b| b.contains("invalid_research_phase"))
            || json_str_array(&j_bad, "stale_or_unproven_work")
                .iter()
                .any(|b| b.contains("INVALID_RESEARCH_PHASE")),
        "{raw_bad}"
    );
    let active_z = format!(
        "\n## Active dispatch\n| work_id | phase | subagent_id | dispatch_plan_version | dispatch_fingerprint | read_paths | write_paths |\n| --- | --- | --- | --- | --- | --- | --- |\n| U001 | Z | reader-d | 1 | {fp1} | none | docs/u1.md |\n"
    );
    h.write_progress(&format!("{header}{active_z}"));
    let (code, out, err) = h.dispatch_with_stage("U002", "other-2", "1", &fp2, "C", "docs/u2.md");
    assert_eq!(code, 2, "{out}\n{err}");
    let (_, j_at, raw_at) = h.run_check_json(&[]);
    assert!(
        json_str_array(&j_at, "malformed_reasons")
            .iter()
            .any(|b| b.contains("invalid_research_active_phase")),
        "{raw_at}"
    );

    // Tamper an active dispatch record to stage=Z and confirm both recovery and run-check reject it.
    let bad_disp = h.run_dir.join("dispatches/tampered.dispatch");
    write_lf(
        &bad_disp,
        &format!(
            "schema=b3-dispatch-v1\nrun_id={}\nattempt_seq=99\nattempt_id=U001#99\nstate=active\ntask_id=U001\nagent_id=bad-z\ndispatch_plan_version=1\ndispatch_fingerprint={fp1}\nmode=SHARED_DISJOINT_WRITES\nworker_root={wr}\nbase_sha={base}\nwrite_paths=docs/u1.md\nread_paths=none\nstage=Z\nrecorded_at_utc=2026-12-18T00:00:00Z\nexit_outcome=none\nexited_at_utc=none\n",
            h.run_id
        ),
    );
    h.write_progress(&format!(
        "{header}{}",
        row("U001", "pending", "C", &fp1, "none")
    ));
    let (code, out, err) = h.dispatch_with_stage("U002", "other-2", "1", &fp2, "C", "docs/u2.md");
    assert_eq!(code, 2, "{out}\n{err}");
    assert!(format!("{out}\n{err}").contains("DISPATCH_RECOVERY_REQUIRED"));
    let (_, j_disp, raw_disp) = h.run_check_json(&[]);
    assert!(
        json_str_array(&j_disp, "malformed_reasons")
            .iter()
            .any(|b| b.contains("invalid_research_dispatch_stage")),
        "{raw_disp}"
    );
}

#[test]
fn case_sensitive_none_identities_invalidate_transitively() {
    let h = RunHarness::new("ri-f04-case-none", "ship");
    h.write_plan(
        r#"# Plan
- plan_id: f04-case-none
- version: 1

## Tasks
### NONE
- depends_on: none
- scope: src/upper.rs
- acceptance_criteria:
  - AC1: upper
- verification: echo ok

### None
- depends_on: []
- scope: src/title.rs
- acceptance_criteria:
  - AC1: title
- verification: echo ok

### none
- depends_on: []
- scope: src/lower.rs
- acceptance_criteria:
  - AC1: lower
- verification: echo ok

### T002
- depends_on: NONE
- scope: src/t2.rs
- acceptance_criteria:
  - AC1: t2
- verification: echo ok

### T003
- depends_on: None
- scope: src/t3.rs
- acceptance_criteria:
  - AC1: t3
- verification: echo ok

### T004
- depends_on: [none]
- scope: src/t4.rs
- acceptance_criteria:
  - AC1: t4
- verification: echo ok
"#,
    );
    let plan_path = h.plan_path();
    let plan_str = plan_path.to_string_lossy().to_string();
    let repo_str = h.repo_str();
    for (changed, direct, dep) in [
        ("NONE", "NONE", "T002"),
        ("None", "None", "T003"),
        ("[none]", "none", "T004"),
    ] {
        let (code, out, err) = h.b3(&[
            "guard",
            "plan-check",
            "--repo-root",
            &repo_str,
            "--plan-path",
            &plan_str,
            "--completed-tasks",
            "NONE,None,none",
            "--changed-tasks",
            changed,
        ]);
        assert_eq!(code, 0, "changed={changed}: {out}\n{err}");
        let inv_ids: Vec<&str> = out
            .lines()
            .filter_map(|line| line.strip_prefix("invalidated|"))
            .filter_map(|rest| rest.split('|').next())
            .collect();
        assert!(
            inv_ids.contains(&direct) && inv_ids.contains(&dep),
            "changed={changed} inv={inv_ids:?}\n{out}"
        );
    }

    // Bare lowercase none remains the empty sentinel.
    let (code, out, err) = h.b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        &repo_str,
        "--plan-path",
        &plan_str,
        "--completed-tasks",
        "none",
        "--changed-tasks",
        "none",
    ]);
    assert_eq!(code, 0, "{out}\n{err}");
    assert!(out.contains("invalidated=0"), "{out}");
    assert!(!out.lines().any(|l| l.starts_with("invalidated|")), "{out}");
}

#[test]
fn f07_research_output_stage_rejects_lifecycle_phases_and_empty_without_crash() {
    let h = RunHarness::new("ri-f07-output-stage", "research-ship");
    let c_s1 = h.commit_file("sources/s1.md", "Source 1\n", "s1");
    let manifest_path = h.write_manifest("s1", "sources/s1.md");
    h.write_plan(
        r#"# F07 Output Stage Semantics
- version: 1

## Units
### U001
- depends_on: []
- required_sources: S001
- claims: C001
- owned_files: docs/u1.md
- acceptance_criteria:
  - AC1: ok
- verification: echo ok

### U002
- depends_on: [U001@C:integrated]
- required_sources: S001
- owned_files: docs/u2.md
- acceptance_criteria:
  - AC1: ok
- verification: echo ok

### U003
- depends_on: [C001@C:output_ready]
- required_sources: S001
- owned_files: docs/u3.md
- acceptance_criteria:
  - AC1: ok
- verification: echo ok
"#,
    );
    h.write_evidence_index(&format!(
        "{}\n## Claims\n| claim_id | unit | class | source_id_and_location | depends_on_claims | conditions | dispute_status | uncertainty |\n|---|---|---|---|---|---|---|---|\n| C001 | U001 | primary | S001 §1 | [] | fresh | AGREED | low |\n",
        evidence_index(&[("S001", "sources/s1.md", "evidence/s1.manifest")])
    ));
    let fp1 = h.plan_fp_for(
        &h.plan_path(),
        Some(&h.run_dir.join("evidence-index.md")),
        "U001",
    );
    let wr = h.repo_str();
    let header = h.research_progress_header(&c_s1, "1");
    let c1 = h.commit_file("docs/u1.md", "unit 1\n", "u1");
    // Column order matches progress_header_full:
    // id | status | phase | mode | worker_root | task_base | scope | commit_shas | verification | review | integration | task_spec_fingerprint | evidence_refs | impl_agent | dispatch_plan_version | dispatch_fingerprint
    let row = |status: &str, phase: &str, ver: &str, rev: &str, int: &str| {
        format!(
            "| U001 | {status} | {phase} | SHARED_DISJOINT_WRITES | {wr} | {c_s1} | docs/u1.md | {c1} | {ver} | {rev} | {int} | {fp1} | evidence/s1.manifest | none | none | none |\n"
        )
    };

    // 1. Campaign lifecycle phases A, B, and empty `none` on completed/integrated and
    //    in_progress/output_ready rows must fail closed cleanly, never emit proven outputs
    //    for U001 or C001, and never unlock dependent units U002/U003.
    for (status, int, rev) in [
        ("completed", "integrated", "PASS"),
        ("in_progress", "output_ready", "pending"),
    ] {
        for (phase, expected_reason) in [
            ("A", "INVALID_RESEARCH_OUTPUT_STAGE(A)"),
            ("B", "INVALID_RESEARCH_OUTPUT_STAGE(B)"),
            ("none", "MISSING_RESEARCH_OUTPUT_STAGE"),
        ] {
            h.write_progress(&format!("{header}{}", row(status, phase, "PASS", rev, int)));
            let (code, json, raw) = h.run_check_json(&[]);
            assert_eq!(
                code, 2,
                "status={status} int={int} phase={phase} must fail closed cleanly: {raw}"
            );
            assert!(
                raw.contains(expected_reason),
                "status={status} int={int} phase={phase} expected {expected_reason}: {raw}"
            );
            assert!(
                json_str_array(&json, "valid_completed_work").is_empty(),
                "status={status} int={int} phase={phase} must not count as completed: {raw}"
            );
            let elig = json_str_array(&json, "eligible_candidates");
            assert!(
                !elig.contains(&"U002".to_string()) && !elig.contains(&"U003".to_string()),
                "status={status} int={int} phase={phase} must not unlock U002/U003: {elig:?}"
            );
        }
    }

    // 2. Valid completed/output_ready at stage C propagates C:output_ready to U001 and C001,
    //    unlocks U003 (C001@C:output_ready), and keeps U002 (U001@C:integrated) locked.
    h.write_progress(&format!(
        "{header}{}",
        row("completed", "C", "PASS", "PASS", "output_ready")
    ));
    let (rc_or, j_or, raw_or) = h.run_check_json(&[]);
    assert_eq!(rc_or, 0, "stage C output_ready must pass: {raw_or}");
    let elig_or = json_str_array(&j_or, "eligible_candidates");
    assert!(
        elig_or.contains(&"U003".to_string()),
        "stage C output_ready must unlock C001@C:output_ready (U003): {raw_or}"
    );
    assert!(
        !elig_or.contains(&"U002".to_string()),
        "stage C output_ready must NOT unlock U001@C:integrated (U002): {raw_or}"
    );
    assert!(
        json_str_array(&j_or, "valid_completed_work").is_empty(),
        "output_ready must not count as integrated completed work: {raw_or}"
    );

    // 3. in_progress/output_ready at stage C fails closed cleanly on active reservation (not stage error).
    h.write_progress(&format!(
        "{header}{}",
        row("in_progress", "C", "PASS", "pending", "output_ready")
    ));
    let (rc_ip, j_ip, raw_ip) = h.run_check_json(&[]);
    assert_eq!(
        rc_ip, 2,
        "in_progress without dispatch must report attention: {raw_ip}"
    );
    assert!(
        !raw_ip.contains("INVALID_RESEARCH_OUTPUT_STAGE")
            && !raw_ip.contains("MISSING_RESEARCH_OUTPUT_STAGE"),
        "stage C in_progress/output_ready must be accepted as valid output stage: {raw_ip}"
    );
    assert!(
        json_str_array(&j_ip, "valid_completed_work").is_empty(),
        "{raw_ip}"
    );

    // 4. Valid completed/integrated at stage C propagates C:integrated to U001 and C001,
    //    unlocking both U002 and U003.
    h.write_progress(&format!(
        "{header}{}",
        row("completed", "C", "PASS", "PASS", "InTeGrAtEd")
    ));
    let (rc_c, j_c, raw_c) = h.run_check_json(&[]);
    assert_eq!(rc_c, 0, "stage C completed must pass: {raw_c}");
    assert!(
        json_str_array(&j_c, "valid_completed_work").contains(&"U001".to_string()),
        "{raw_c}"
    );
    let elig_c = json_str_array(&j_c, "eligible_candidates");
    assert!(
        elig_c.contains(&"U002".to_string()) && elig_c.contains(&"U003".to_string()),
        "stage C integrated must unlock U002 and U003: {raw_c}"
    );

    for (integration, reason) in [
        ("pending", "PENDING_INTEGRATION"),
        ("integarted", "INVALID_INTEGRATION"),
        ("", "INVALID_INTEGRATION"),
        ("none", "INVALID_INTEGRATION"),
        ("[]", "INVALID_INTEGRATION"),
    ] {
        h.write_progress(&format!(
            "{header}{}",
            row("completed", "C", "PASS", "PASS", integration)
        ));
        let (code, json, raw) = h.run_check_json(&[]);
        assert_eq!(code, 2, "integration={integration:?}: {raw}");
        assert!(raw.contains(&format!("U001:{reason}")), "{raw}");
        assert!(
            json_str_array(&json, "valid_completed_work").is_empty(),
            "{raw}"
        );
        assert!(
            json_str_array(&json, "eligible_candidates").is_empty(),
            "{raw}"
        );
    }

    let legacy_header = header.replace("| integration |", "|").replace(
        "|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|",
        "|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|",
    );
    let legacy_row =
        row("completed", "C", "PASS", "PASS", "integrated").replace("| integrated |", "|");
    h.write_progress(&format!("{legacy_header}{legacy_row}"));
    let (code, json, raw) = h.run_check_json(&[]);
    assert_eq!(code, 0, "{raw}");
    assert_eq!(
        json_str_array(&json, "valid_completed_work"),
        vec!["U001"],
        "{raw}"
    );
    let eligible = json_str_array(&json, "eligible_candidates");
    assert!(
        eligible.contains(&"U002".to_string()) && eligible.contains(&"U003".to_string()),
        "{raw}"
    );

    fs::remove_file(&manifest_path).expect("remove fixture manifest");
    let (code, json, raw) = h.run_check_json(&[]);
    assert_eq!(code, 2, "{raw}");
    assert!(
        raw.contains("U001:MISSING_RESEARCH_SOURCE_EVIDENCE"),
        "{raw}"
    );
    assert!(
        json_str_array(&json, "valid_completed_work").is_empty(),
        "{raw}"
    );
    assert!(
        json_str_array(&json, "eligible_candidates").is_empty(),
        "{raw}"
    );
    h.write_manifest("s1", "sources/s1.md");

    // 5. Dispatch record at campaign phase A -> confirmed exit stays recoverable without crashing.
    h.write_progress(&format!(
        "{header}{}",
        row("pending", "A", "pending", "pending", "pending")
    ));
    assert_eq!(
        h.dispatch_with_stage("U001", "preflight", "1", &fp1, "A", "docs/u1.md")
            .0,
        0
    );
    assert_eq!(h.dispatch_exit("U001", "preflight", true, "completed").0, 0);
    let (rc_a, _j_a, raw_a) = h.run_check_json(&[]);
    assert_ne!(
        rc_a, 1,
        "lifecycle phase A dispatch recovery must not crash: {raw_a}"
    );
}

#[test]
fn f08_case_sensitive_task_identity_receipts_and_full_batch_reuse() {
    let h = RunHarness::new("ri-f08-case-id", "ship");
    let wr = h.repo_str();
    let base = h.head_sha();
    let c1 = h.commit_file("src/a.rs", "pub fn a() {}\n", "feat: a");
    h.write_plan(
        r#"# F08 Case-Sensitive Task Identity
- plan_id: test-plan
- version: 1

## Tasks
### T1: Uppercase task
- depends_on: none
- owned_files: src/a.rs
- acceptance_criteria: compiles
- verification: echo ok

### t1: Lowercase task
- depends_on: none
- owned_files: src/b.rs
- acceptance_criteria: compiles
- verification: echo ok
"#,
    );
    let fp_upper = h.task_fp("T1");
    let fp_lower = h.task_fp("t1");
    let hdr = h.progress_header(&base, "1");

    // 1. Write receipts at `c1` (matching T1's commit SHA so task_id/scope checks are hit directly):
    //    - `evidence/t1.verify` (`task_id=t1`, scoped on `src/a.rs`)
    //    - `evidence/SPOOF.verify` (`task_id=full`, scoped on `src/a.rs`)
    //    - `evidence/FULL.verify` (`task_id=FULL`, scope=full)
    //    - `evidence/BATCH.verify` (`task_id=BATCH`, scope=batch on `src/a.rs`)
    let rcpt_lower = h.receipt_path("t1");
    let rcpt_lower_seed = h.receipt_path("lower-seed");
    let rcpt_spoof = h.receipt_path("SPOOF");
    let rcpt_full = h.receipt_path("FULL");
    let rcpt_batch = h.receipt_path("BATCH");
    for (tid, scope, path, rel) in [
        ("t1", "scoped", &rcpt_lower_seed, Some("src/a.rs")),
        ("full", "scoped", &rcpt_spoof, Some("src/a.rs")),
        ("FULL", "full", &rcpt_full, None),
        ("BATCH", "batch", &rcpt_batch, Some("src/a.rs")),
    ] {
        let mut args = vec![
            "guard",
            "verify-run",
            "--repo-root",
            &wr,
            "--task-id",
            tid,
            "--scope",
            scope,
            "--verify-cmd",
            "echo ok",
            "--receipt-path",
            path,
        ];
        if let Some(r) = rel {
            args.extend(["--relevant-paths", r]);
        }
        let (c, o, e) = h.b3(&args);
        assert_eq!(c, 0, "tid={tid}: {o}\n{e}");
    }
    // Place the lowercase `t1.verify` receipt directly so run-check case-folding checks run
    // while `verify-run` itself continues failing closed on ambiguous case-variant task IDs.
    std::fs::rename(&rcpt_lower_seed, &rcpt_lower).unwrap();
    // Commit `c2` for `t1` with its own valid receipt under a non-ambiguous filename.
    let c2 = h.commit_file("src/b.rs", "pub fn b() {}\n", "feat: b");
    let rcpt_t1_own = h.receipt_path("lower-own");
    let (v2_c, v2_o, v2_e) = h.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &wr,
        "--task-id",
        "t1",
        "--scope",
        "scoped",
        "--verify-cmd",
        "echo ok",
        "--receipt-path",
        &rcpt_t1_own,
        "--relevant-paths",
        "src/b.rs",
    ]);
    assert_eq!(v2_c, 0, "{v2_o}\n{v2_e}");

    // 2. On run-check, `T1` must NOT discover or accept `t1.verify` (even though its paths cover src/a.rs
    //    and Windows/macOS filesystems are case-insensitive).
    h.write_progress(&format!(
        "{hdr}{}{}",
        done_row("T1", &wr, &base, "src/a.rs", &c1, "none", &fp_upper, "a1"),
        done_row(
            "t1",
            &wr,
            &base,
            "src/b.rs",
            &c2,
            &rcpt_t1_own,
            &fp_lower,
            "a2"
        ),
    ));
    let (rc, j, raw) = h.run_check_isolated_json(&[]);
    assert_eq!(rc, 2, "{raw}");
    assert!(
        json_str_array(&j, "valid_completed_work").contains(&"t1".to_string()),
        "t1 should remain valid: {raw}"
    );
    assert!(
        !json_str_array(&j, "valid_completed_work").contains(&"T1".to_string()),
        "T1 must NOT reuse t1's receipt via case folding: {raw}"
    );

    // 3. Explicit reference from `T1` to `t1.verify` must fail with VERIFY_TASK_MISMATCH.
    h.write_progress(&format!(
        "{hdr}{}{}",
        done_row(
            "T1",
            &wr,
            &base,
            "src/a.rs",
            &c1,
            &rcpt_lower,
            &fp_upper,
            "a1"
        ),
        done_row(
            "t1",
            &wr,
            &base,
            "src/b.rs",
            &c2,
            &rcpt_t1_own,
            &fp_lower,
            "a2"
        ),
    ));
    let (rc_m, j_m, raw_m) = h.run_check_isolated_json(&[]);
    assert_eq!(rc_m, 2, "{raw_m}");
    assert!(
        !json_str_array(&j_m, "valid_completed_work").contains(&"T1".to_string()),
        "explicit t1.verify reference must fail for T1: {raw_m}"
    );
    assert!(
        raw_m.contains("task_mismatch") || raw_m.contains("VERIFY_TASK_MISMATCH"),
        "expected task_mismatch diagnostic: {raw_m}"
    );

    // 4. Case-insensitive FS collision protection on `verify-run --task-id T1 --receipt-path evidence/T1.verify`
    //    must fail closed without destroying `t1.verify`.
    let rcpt_upper = h.receipt_path("T1");
    if cfg!(windows) {
        let (col_c, col_o, col_e) = h.b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            &wr,
            "--task-id",
            "T1",
            "--scope",
            "scoped",
            "--verify-cmd",
            "echo ok",
            "--receipt-path",
            &rcpt_upper,
            "--relevant-paths",
            "src/a.rs",
            "--reuse-from",
            "auto",
        ]);
        assert_eq!(col_c, 1, "expected collision rejection: {col_o}\n{col_e}");
        assert!(
            format!("{col_o}\n{col_e}").contains("case-insensitive receipt filename collision")
                || format!("{col_o}\n{col_e}").contains("STATE_OWNERSHIP"),
            "{col_o}\n{col_e}"
        );
        let kept = fs::read_to_string(&rcpt_lower).unwrap();
        assert!(
            kept.contains("task_id=t1\n"),
            "t1.verify must remain intact: {kept}"
        );
    }

    // 5. Negative control: spoofed `task_id=full` with `scope=scoped` must NOT satisfy `T1`.
    h.write_progress(&format!(
        "{hdr}{}{}",
        done_row(
            "T1",
            &wr,
            &base,
            "src/a.rs",
            &c1,
            &rcpt_spoof,
            &fp_upper,
            "a1"
        ),
        done_row(
            "t1",
            &wr,
            &base,
            "src/b.rs",
            &c2,
            &rcpt_t1_own,
            &fp_lower,
            "a2"
        ),
    ));
    let (rc_sp, j_sp, raw_sp) = h.run_check_isolated_json(&[]);
    assert_eq!(rc_sp, 2, "{raw_sp}");
    assert!(
        !json_str_array(&j_sp, "valid_completed_work").contains(&"T1".to_string()),
        "spoofed task_id=full with scope=scoped must NOT satisfy T1: {raw_sp}"
    );
    assert!(
        raw_sp.contains("VERIFY_TASK_MISMATCH") || raw_sp.contains("task_mismatch"),
        "expected task_mismatch for spoofed full: {raw_sp}"
    );

    // 6. Positive control: legitimate `FULL` receipt (`scope=full`, `relevant_paths=ALL`) satisfies `T1`.
    h.write_progress(&format!(
        "{hdr}{}{}",
        done_row("T1", &wr, &base, "src/a.rs", &c1, &rcpt_full, &fp_upper, "a1"),
        done_row(
            "t1",
            &wr,
            &base,
            "src/b.rs",
            &c2,
            &rcpt_t1_own,
            &fp_lower,
            "a2"
        ),
    ));
    let (rc_fl, j_fl, raw_fl) = h.run_check_isolated_json(&[]);
    assert_eq!(
        rc_fl, 0,
        "legitimate FULL receipt must satisfy T1: {raw_fl}"
    );
    assert!(
        json_str_array(&j_fl, "valid_completed_work").contains(&"T1".to_string()),
        "{raw_fl}"
    );
    assert!(
        json_str_array(&j_fl, "valid_completed_work").contains(&"t1".to_string()),
        "{raw_fl}"
    );

    // 7. Positive control: legitimate `BATCH` receipt (`scope=batch`) covering `src/a.rs` satisfies `T1`.
    h.write_progress(&format!(
        "{hdr}{}{}",
        done_row(
            "T1",
            &wr,
            &base,
            "src/a.rs",
            &c1,
            &rcpt_batch,
            &fp_upper,
            "a1"
        ),
        done_row(
            "t1",
            &wr,
            &base,
            "src/b.rs",
            &c2,
            &rcpt_t1_own,
            &fp_lower,
            "a2"
        ),
    ));
    let (rc_bt, j_bt, raw_bt) = h.run_check_isolated_json(&[]);
    assert_eq!(
        rc_bt, 0,
        "legitimate BATCH receipt must satisfy T1: {raw_bt}"
    );
    assert!(
        json_str_array(&j_bt, "valid_completed_work").contains(&"T1".to_string()),
        "{raw_bt}"
    );
}

#[test]
fn f1_unintegrated_isolated_output_never_satisfies_deps_or_packets() {
    let h = RunHarness::new("ri-f1-iso-dep", "ship");
    write_lf(&h.repo.join(".gitignore"), ".b3/\n");
    git_in(&h.repo, &["add", ".gitignore"]);
    git_in(&h.repo, &["commit", "-qm", "ignore .b3"]);
    let base = h.head_sha();
    let plan = "\
# F1 Isolated Output Plan
- plan_id: test-plan
- version: 1

## Original requirements
- REQ1: Unintegrated ISOLATED_WRITES must not satisfy [A] or [A@output_ready]

## Invariants
- INV1: Unrelated tasks and valid shared outputs remain runnable

## Tasks
### A
- depends_on: []
- scope: src/a.rs
- reqs: REQ1
- acceptance_criteria:
  - AC1: a
- verification: echo ok_a

### B
- depends_on: [A]
- scope: src/b.rs
- reqs: REQ1
- acceptance_criteria:
  - AC1: b
- verification: echo ok_b

### C
- depends_on: [A@output_ready]
- scope: src/c.rs
- reqs: REQ1
- acceptance_criteria:
  - AC1: c
- verification: echo ok_c

### S
- depends_on: []
- scope: src/s.rs
- reqs: REQ1
- acceptance_criteria:
  - AC1: s
- verification: echo ok_s

### E
- depends_on: [S@output_ready]
- scope: src/e.rs
- reqs: REQ1
- acceptance_criteria:
  - AC1: e
- verification: echo ok_e

### D
- depends_on: []
- scope: src/d.rs
- reqs: REQ1
- acceptance_criteria:
  - AC1: d
- verification: echo ok_d
";
    h.write_plan(plan);
    let fp_a = h.task_fp("A");
    let fp_b = h.task_fp("B");
    let fp_c = h.task_fp("C");
    let fp_s = h.task_fp("S");
    let fp_e = h.task_fp("E");
    let fp_d = h.task_fp("D");
    let wr = h.repo_str();

    let wt_a = h.add_worktree("wt-a", "worker-a");
    let wt_a_s = wt_a.to_string_lossy().replace('\\', "/");
    assert_eq!(
        h.dispatch_record(
            "A",
            "aa",
            "1",
            &fp_a,
            "ISOLATED_WRITES",
            &wt_a,
            "src/a.rs",
            "",
        )
        .0,
        0
    );
    let ca = RunHarness::commit_file_in(&wt_a, "src/a.rs", "pub fn a() {}\n", "A isolated");
    assert_eq!(h.verify_task(&wt_a, "A", "echo ok_a", "src/a.rs").0, 0);
    assert_eq!(h.dispatch_exit("A", "aa", true, "completed").0, 0);

    // Valid shared output_ready task S committed in shared checkout.
    let cs = RunHarness::commit_file_in(&h.repo, "src/s.rs", "pub fn s() {}\n", "S shared");
    assert_eq!(h.verify_task(&h.repo, "S", "echo ok_s", "src/s.rs").0, 0);

    h.write_progress(&format!(
        "{header}\
| A | completed | execution | ISOLATED_WRITES | {wt_a_s} | {base} | src/a.rs | {ca} | {ra} | PASS | output_ready | {fp_a} | none | aa | 1 | {fp_a} |\n\
| B | pending | execution | SHARED_DISJOINT_WRITES | {wr} | {base} | src/b.rs | none | pending | pending | pending | {fp_b} | none | none | none | none |\n\
| C | pending | execution | SHARED_DISJOINT_WRITES | {wr} | {base} | src/c.rs | none | pending | pending | pending | {fp_c} | none | none | none | none |\n\
| S | completed | execution | SHARED_DISJOINT_WRITES | {wr} | {base} | src/s.rs | {cs} | {rs} | PASS | output_ready | {fp_s} | none | none | none | none |\n\
| E | pending | execution | SHARED_DISJOINT_WRITES | {wr} | {base} | src/e.rs | none | pending | pending | pending | {fp_e} | none | none | none | none |\n\
| D | pending | execution | SHARED_DISJOINT_WRITES | {wr} | {base} | src/d.rs | none | pending | pending | pending | {fp_d} | none | none | none | none |\n",
        header = h.progress_header(&base, "1"),
        ra = h.receipt_path("A"),
        rs = h.receipt_path("S"),
    ));

    let (rc, j, raw) = h.run_check_isolated_json(&[]);
    assert_eq!(rc, 2, "expected RUN_ATTENTION for unintegrated wt-a: {raw}");
    let eligible = json_str_array(&j, "eligible_candidates");
    assert!(
        !eligible.contains(&"B".to_string()),
        "B depends on [A] and must NOT be eligible while A is unintegrated: {raw}"
    );
    assert!(
        !eligible.contains(&"C".to_string()),
        "C depends on [A@output_ready] and must NOT be eligible while A is unintegrated: {raw}"
    );
    assert!(
        eligible.contains(&"D".to_string()),
        "unrelated task D must remain eligible: {raw}"
    );
    assert!(
        eligible.contains(&"E".to_string()),
        "valid shared output_ready S must still satisfy [S@output_ready] for E: {raw}"
    );

    let (rc_pkt, out_pkt, err_pkt) = h.run_resume(&["--format", "json"]);
    assert_eq!(rc_pkt, 0, "{out_pkt}\n{err_pkt}");
    let jp = parse_json(&out_pkt).unwrap();
    let pkt_eligible = json_str_array(&jp, "eligible");
    assert!(
        !pkt_eligible.contains(&"B".to_string()) && !pkt_eligible.contains(&"C".to_string()),
        "resume packet must not mark B or C eligible: {out_pkt}"
    );
    assert!(
        pkt_eligible.contains(&"D".to_string()) && pkt_eligible.contains(&"E".to_string()),
        "resume packet must keep D and E eligible: {out_pkt}"
    );
}

#[test]
fn f1_isolated_merged_then_reverted_modified_or_dirty_stays_blocked() {
    let h = RunHarness::new("ri-f1-iso-fresh", "ship");
    write_lf(&h.repo.join(".gitignore"), ".b3/\n");
    git_in(&h.repo, &["add", ".gitignore"]);
    git_in(&h.repo, &["commit", "-qm", "ignore .b3"]);
    let base = h.head_sha();
    let plan = "\
# F1 Isolated Freshness Plan
- plan_id: test-plan
- version: 1

## Original requirements
- REQ1: Merged isolated output must be integrated and current

## Invariants
- INV1: Unrelated task D stays eligible

## Tasks
### A
- depends_on: []
- scope: src/a.rs
- reqs: REQ1
- acceptance_criteria:
  - AC1: a
- verification: echo ok_a

### B
- depends_on: [A]
- scope: src/b.rs
- reqs: REQ1
- acceptance_criteria:
  - AC1: b
- verification: echo ok_b

### C
- depends_on: [A@output_ready]
- scope: src/c.rs
- reqs: REQ1
- acceptance_criteria:
  - AC1: c
- verification: echo ok_c

### D
- depends_on: []
- scope: src/d.rs
- reqs: REQ1
- acceptance_criteria:
  - AC1: d
- verification: echo ok_d
";
    h.write_plan(plan);
    let fp_a = h.task_fp("A");
    let fp_b = h.task_fp("B");
    let fp_c = h.task_fp("C");
    let fp_d = h.task_fp("D");
    let wr = h.repo_str();

    let wt_a = h.add_worktree("wt-a", "worker-a");
    let wt_a_s = wt_a.to_string_lossy().replace('\\', "/");
    assert_eq!(
        h.dispatch_record(
            "A",
            "aa",
            "1",
            &fp_a,
            "ISOLATED_WRITES",
            &wt_a,
            "src/a.rs",
            "",
        )
        .0,
        0
    );
    let ca = RunHarness::commit_file_in(&wt_a, "src/a.rs", "pub fn a() {}\n", "A isolated");
    assert_eq!(h.verify_task(&wt_a, "A", "echo ok_a", "src/a.rs").0, 0);
    assert_eq!(h.dispatch_exit("A", "aa", true, "completed").0, 0);

    // Merge A into main while progress still says `output_ready` (interrupted integration).
    git_in(&h.repo, &["merge", "--no-ff", "worker-a", "-m", "merge A"]);
    h.write_progress(&format!(
        "{header}\
| A | completed | execution | ISOLATED_WRITES | {wt_a_s} | {base} | src/a.rs | {ca} | {ra} | PASS | output_ready | {fp_a} | none | aa | 1 | {fp_a} |\n\
| B | pending | execution | SHARED_DISJOINT_WRITES | {wr} | {base} | src/b.rs | none | pending | pending | pending | {fp_b} | none | none | none | none |\n\
| C | pending | execution | SHARED_DISJOINT_WRITES | {wr} | {base} | src/c.rs | none | pending | pending | pending | {fp_c} | none | none | none | none |\n\
| D | pending | execution | SHARED_DISJOINT_WRITES | {wr} | {base} | src/d.rs | none | pending | pending | pending | {fp_d} | none | none | none | none |\n",
        header = h.progress_header(&base, "1"),
        ra = h.receipt_path("A"),
    ));

    // 1. Merged but still marked output_ready -> must NOT satisfy [A] or [A@output_ready].
    let (rc1, j1, raw1) = h.run_check_isolated_json(&[]);
    assert_eq!(
        rc1, 2,
        "clean merged output_ready stays RUN_ATTENTION until integrated: {raw1}"
    );
    let el1 = json_str_array(&j1, "eligible_candidates");
    assert!(!el1.contains(&"B".to_string()), "{raw1}");
    assert!(!el1.contains(&"C".to_string()), "{raw1}");
    assert!(el1.contains(&"D".to_string()), "{raw1}");

    // 2. Dirty scope after merge while still output_ready -> SCOPE_DIRTY_AFTER_COMMIT.
    write_lf(&h.repo.join("src/a.rs"), "pub fn a() { /* dirty */ }\n");
    let (rc2, j2, raw2) = h.run_check_isolated_json(&[]);
    assert_eq!(rc2, 2, "dirty merged scope must return ATTENTION: {raw2}");
    assert!(raw2.contains("SCOPE_DIRTY_AFTER_COMMIT"), "{raw2}");
    let el2 = json_str_array(&j2, "eligible_candidates");
    assert!(
        !el2.contains(&"B".to_string()) && !el2.contains(&"C".to_string()),
        "{raw2}"
    );
    assert!(el2.contains(&"D".to_string()), "{raw2}");
    write_lf(&h.repo.join("src/a.rs"), "pub fn a() {}\n");

    // 3. Committed revert / modification of src/a.rs after merge -> SCOPE_MODIFIED_AFTER_COMMIT
    //    and transitive invalidation even when progress still says output_ready.
    let _rev = RunHarness::commit_file_in(&h.repo, "src/a.rs", "// reverted\n", "revert A output");
    let (rc3, j3, raw3) = h.run_check_isolated_json(&[]);
    assert_eq!(
        rc3, 2,
        "reverted merged isolated output must fail freshness: {raw3}"
    );
    assert!(raw3.contains("SCOPE_MODIFIED_AFTER_COMMIT"), "{raw3}");
    let el3 = json_str_array(&j3, "eligible_candidates");
    assert!(
        !el3.contains(&"B".to_string()) && !el3.contains(&"C".to_string()),
        "{raw3}"
    );
    assert!(el3.contains(&"D".to_string()), "{raw3}");
    let (rc_pkt, out_pkt, err_pkt) = h.run_resume(&["--format", "json"]);
    assert_eq!(rc_pkt, 2, "{out_pkt}\n{err_pkt}");
    let jp = parse_json(&out_pkt).unwrap();
    let pe = json_str_array(&jp, "eligible");
    assert!(
        !pe.contains(&"B".to_string()) && !pe.contains(&"C".to_string()),
        "{out_pkt}"
    );
    assert!(pe.contains(&"D".to_string()), "{out_pkt}");
}

#[test]
fn f1_integrated_isolated_dirty_or_deleted_invalidates_transitively() {
    let h = RunHarness::new("ri-f1-int-dirty", "ship");
    write_lf(&h.repo.join(".gitignore"), ".b3/\n");
    git_in(&h.repo, &["add", ".gitignore"]);
    git_in(&h.repo, &["commit", "-qm", "ignore .b3"]);
    let base = h.head_sha();
    let plan = "\
# F1 Integrated Dirty Plan
- plan_id: test-plan
- version: 1

## Original requirements
- REQ1: Dirty or deleted integrated isolated scope must invalidate dependents transitively

## Invariants
- INV1: Independent task D remains eligible

## Tasks
### A
- depends_on: []
- scope: src/a.rs
- reqs: REQ1
- acceptance_criteria:
  - AC1: a
- verification: echo ok_a

### B
- depends_on: [A]
- scope: src/b.rs
- reqs: REQ1
- acceptance_criteria:
  - AC1: b
- verification: echo ok_b

### C
- depends_on: [B]
- scope: src/c.rs
- reqs: REQ1
- acceptance_criteria:
  - AC1: c
- verification: echo ok_c

### D
- depends_on: []
- scope: src/d.rs
- reqs: REQ1
- acceptance_criteria:
  - AC1: d
- verification: echo ok_d
";
    h.write_plan(plan);
    let fp_a = h.task_fp("A");
    let fp_b = h.task_fp("B");
    let fp_c = h.task_fp("C");
    let fp_d = h.task_fp("D");
    let wr = h.repo_str();

    let wt_a = h.add_worktree("wt-a", "worker-a");
    let wt_a_s = wt_a.to_string_lossy().replace('\\', "/");
    assert_eq!(
        h.dispatch_record(
            "A",
            "aa",
            "1",
            &fp_a,
            "ISOLATED_WRITES",
            &wt_a,
            "src/a.rs",
            "",
        )
        .0,
        0
    );
    let ca = RunHarness::commit_file_in(&wt_a, "src/a.rs", "pub fn a() {}\n", "A isolated");
    assert_eq!(h.verify_task(&wt_a, "A", "echo ok_a", "src/a.rs").0, 0);
    assert_eq!(h.dispatch_exit("A", "aa", true, "completed").0, 0);
    git_in(&h.repo, &["merge", "--no-ff", "worker-a", "-m", "merge A"]);
    let cb = RunHarness::commit_file_in(&h.repo, "src/b.rs", "pub fn b() {}\n", "B");
    assert_eq!(h.verify_task(&h.repo, "B", "echo ok_b", "src/b.rs").0, 0);
    let cc = RunHarness::commit_file_in(&h.repo, "src/c.rs", "pub fn c() {}\n", "C");
    assert_eq!(h.verify_task(&h.repo, "C", "echo ok_c", "src/c.rs").0, 0);

    // 1. Clean integrated positive control -> A, B, C valid and D eligible.
    h.write_progress(&format!(
        "{header}\
| A | completed | execution | ISOLATED_WRITES | {wt_a_s} | {base} | src/a.rs | {ca} | {ra} | PASS | integrated | {fp_a} | none | aa | 1 | {fp_a} |\n\
| B | completed | execution | SHARED_DISJOINT_WRITES | {wr} | {base} | src/b.rs | {cb} | {rb} | PASS | integrated | {fp_b} | none | none | none | none |\n\
| C | completed | execution | SHARED_DISJOINT_WRITES | {wr} | {base} | src/c.rs | {cc} | {rc} | PASS | integrated | {fp_c} | none | none | none | none |\n\
| D | pending | execution | SHARED_DISJOINT_WRITES | {wr} | {base} | src/d.rs | none | pending | pending | pending | {fp_d} | none | none | none | none |\n",
        header = h.progress_header(&base, "1"),
        ra = h.receipt_path("A"),
        rb = h.receipt_path("B"),
        rc = h.receipt_path("C"),
    ));
    let (rc_ok, j_ok, raw_ok) = h.run_check_isolated_json(&["--host-workers", "U:au=running"]);
    assert_eq!(rc_ok, 0, "clean integrated control must pass: {raw_ok}");
    let v_ok = json_str_array(&j_ok, "valid_completed_work");
    assert!(
        v_ok.contains(&"A".to_string())
            && v_ok.contains(&"B".to_string())
            && v_ok.contains(&"C".to_string()),
        "{raw_ok}"
    );

    // 2. Uncommitted edit inside integrated A's scope -> A, B, C invalidated transitively, D eligible.
    write_lf(&h.repo.join("src/a.rs"), "pub fn a() { /* dirty */ }\n");
    let (rc_d, j_d, raw_d) = h.run_check_isolated_json(&[]);
    assert_eq!(rc_d, 2, "dirty integrated A must return ATTENTION: {raw_d}");
    assert!(raw_d.contains("SCOPE_DIRTY_AFTER_COMMIT"), "{raw_d}");
    let vd = json_str_array(&j_d, "valid_completed_work");
    assert!(
        !vd.contains(&"A".to_string())
            && !vd.contains(&"B".to_string())
            && !vd.contains(&"C".to_string()),
        "A, B, and C must lose valid completion when integrated A is dirty: {raw_d}"
    );
    assert!(
        json_str_array(&j_d, "eligible_candidates").contains(&"D".to_string()),
        "{raw_d}"
    );

    // 3. Direct --packet B with B pending must also reject stale evidence from dirty integrated A.
    h.write_progress(&format!(
        "{header}\
| A | completed | execution | ISOLATED_WRITES | {wt_a_s} | {base} | src/a.rs | {ca} | {ra} | PASS | integrated | {fp_a} | none | aa | 1 | {fp_a} |\n\
| B | pending | execution | SHARED_DISJOINT_WRITES | {wr} | {base} | src/b.rs | none | pending | pending | pending | {fp_b} | none | none | none | none |\n\
| C | pending | execution | SHARED_DISJOINT_WRITES | {wr} | {base} | src/c.rs | none | pending | pending | pending | {fp_c} | none | none | none | none |\n\
| D | pending | execution | SHARED_DISJOINT_WRITES | {wr} | {base} | src/d.rs | none | pending | pending | pending | {fp_d} | none | none | none | none |\n",
        header = h.progress_header(&base, "1"),
        ra = h.receipt_path("A"),
    ));
    let (rc_pk, _, out_pk) = h.run_check_isolated_json(&["--packet", "B"]);
    assert_eq!(
        rc_pk, 2,
        "packet B must block on dirty integrated A: {out_pk}"
    );
    assert!(
        out_pk.contains("PACKET_BLOCKED")
            && out_pk.contains("INVALIDATED_NEEDS_RESET")
            && out_pk.contains("A:pending:none"),
        "{out_pk}"
    );

    // 4. Deleting integrated A's verified file must also block.
    fs::remove_file(h.repo.join("src/a.rs")).unwrap();
    let (rc_del, _, raw_del) = h.run_check_isolated_json(&[]);
    assert_eq!(
        rc_del, 2,
        "deleted integrated A file must return ATTENTION: {raw_del}"
    );
    assert!(raw_del.contains("SCOPE_DIRTY_AFTER_COMMIT"), "{raw_del}");
}

#[test]
fn r4_f1_shared_and_sequential_integrated_dirty_staged_deleted_reverted() {
    let h = RunHarness::new("ri-r4-f1-modes", "ship");
    write_lf(&h.repo.join(".gitignore"), ".b3/\n");
    git_in(&h.repo, &["add", ".gitignore"]);
    git_in(&h.repo, &["commit", "-qm", "ignore .b3"]);
    let base = h.head_sha();
    let plan = "\
# R4 F1 Mode Freshness Plan
- plan_id: test-plan
- version: 1

## Original requirements
- REQ1: Committed scope freshness applies across SHARED_DISJOINT_WRITES and SEQUENTIAL

## Invariants
- INV1: Unrelated task D and legitimate uncommitted shared output_ready U stay runnable

## Tasks
### A
- depends_on: []
- scope: src/a.rs
- reqs: REQ1
- acceptance_criteria:
  - AC1: a
- verification: echo ok_a

### S
- depends_on: []
- scope: src/s.rs
- reqs: REQ1
- acceptance_criteria:
  - AC1: s
- verification: echo ok_s

### B
- depends_on: [A]
- scope: src/b.rs
- reqs: REQ1
- acceptance_criteria:
  - AC1: b
- verification: echo ok_b

### C
- depends_on: [S]
- scope: src/c.rs
- reqs: REQ1
- acceptance_criteria:
  - AC1: c
- verification: echo ok_c

### U
- depends_on: []
- scope: src/u.rs
- reqs: REQ1
- acceptance_criteria:
  - AC1: u
- verification: echo ok_u

### E
- depends_on: [U@output_ready]
- scope: src/e.rs
- reqs: REQ1
- acceptance_criteria:
  - AC1: e
- verification: echo ok_e

### D
- depends_on: []
- scope: src/d.rs
- reqs: REQ1
- acceptance_criteria:
  - AC1: d
- verification: echo ok_d
";
    h.write_plan(plan);
    let fp_a = h.task_fp("A");
    let fp_s = h.task_fp("S");
    let fp_b = h.task_fp("B");
    let fp_c = h.task_fp("C");
    let fp_u = h.task_fp("U");
    let fp_e = h.task_fp("E");
    let fp_d = h.task_fp("D");
    let wr = h.repo_str();

    let ca = RunHarness::commit_file_in(&h.repo, "src/a.rs", "pub fn a() {}\n", "A shared");
    assert_eq!(h.verify_task(&h.repo, "A", "echo ok_a", "src/a.rs").0, 0);
    let cs = RunHarness::commit_file_in(&h.repo, "src/s.rs", "pub fn s() {}\n", "S seq");
    assert_eq!(h.verify_task(&h.repo, "S", "echo ok_s", "src/s.rs").0, 0);
    // Uncommitted shared output_ready U (with active dispatch record).
    assert_eq!(
        h.dispatch_record(
            "U",
            "au",
            "1",
            &fp_u,
            "SHARED_DISJOINT_WRITES",
            &h.repo,
            "src/u.rs",
            "",
        )
        .0,
        0
    );
    write_lf(&h.repo.join("src/u.rs"), "pub fn u() {}\n");
    assert_eq!(h.verify_task(&h.repo, "U", "echo ok_u", "src/u.rs").0, 0);

    h.write_progress(&format!(
        "{header}\
| A | completed | execution | SHARED_DISJOINT_WRITES | {wr} | {base} | src/a.rs | {ca} | {ra} | PASS | integrated | {fp_a} | none | none | none | none |\n\
| S | completed | execution | SEQUENTIAL | {wr} | {base} | src/s.rs | {cs} | {rs} | PASS | integrated | {fp_s} | none | none | none | none |\n\
| B | pending | execution | SHARED_DISJOINT_WRITES | {wr} | {base} | src/b.rs | none | pending | pending | pending | {fp_b} | none | none | none | none |\n\
| C | pending | execution | SEQUENTIAL | {wr} | {base} | src/c.rs | none | pending | pending | pending | {fp_c} | none | none | none | none |\n\
| U | in_progress | execution | SHARED_DISJOINT_WRITES | {wr} | {base} | src/u.rs | none | {ru} | PASS | output_ready | {fp_u} | none | au | 1 | {fp_u} |\n\
| E | pending | execution | SHARED_DISJOINT_WRITES | {wr} | {base} | src/e.rs | none | pending | pending | pending | {fp_e} | none | none | none | none |\n\
| D | pending | execution | SHARED_DISJOINT_WRITES | {wr} | {base} | src/d.rs | none | pending | pending | pending | {fp_d} | none | none | none | none |\n",
        header = h.progress_header(&base, "1"),
        ra = h.receipt_path("A"),
        rs = h.receipt_path("S"),
        ru = h.receipt_path("U"),
    ));

    // 1. Clean positive control: A, S valid; B, C, E, D eligible.
    let (rc_ok, j_ok, raw_ok) = h.run_check_isolated_json(&["--host-workers", "U:au=running"]);
    assert_eq!(rc_ok, 0, "clean control must pass: {raw_ok}");
    let el_ok = json_str_array(&j_ok, "eligible_candidates");
    for id in ["B", "C", "D"] {
        assert!(
            el_ok.contains(&id.to_string()),
            "expected {id} eligible: {raw_ok}"
        );
    }
    assert!(
        json_str_array(&j_ok, "valid_completed_work").contains(&"A".to_string())
            && json_str_array(&j_ok, "valid_completed_work").contains(&"S".to_string()),
        "{raw_ok}"
    );

    // 2. Unstaged edit in integrated SHARED_DISJOINT_WRITES A -> blocks B, keeps C/E/D eligible.
    write_lf(&h.repo.join("src/a.rs"), "pub fn a() { /* unstaged */ }\n");
    let (rc_u, j_u, raw_u) = h.run_check_isolated_json(&["--host-workers", "U:au=running"]);
    assert_eq!(rc_u, 2, "{raw_u}");
    assert!(raw_u.contains("SCOPE_DIRTY_AFTER_COMMIT"), "{raw_u}");
    let el_u = json_str_array(&j_u, "eligible_candidates");
    assert!(!el_u.contains(&"B".to_string()), "{raw_u}");
    assert!(el_u.contains(&"D".to_string()), "{raw_u}");
    let (rc_pk, _, out_pk) = h.run_check_isolated_json(&["--packet", "B"]);
    assert_eq!(rc_pk, 2, "{out_pk}");
    assert!(out_pk.contains("PACKET_BLOCKED"), "{out_pk}");

    // 3. Staged edit in integrated SEQUENTIAL S -> blocks C.
    write_lf(&h.repo.join("src/a.rs"), "pub fn a() {}\n");
    write_lf(&h.repo.join("src/s.rs"), "pub fn s() { /* staged */ }\n");
    git_in(&h.repo, &["add", "src/s.rs"]);
    let (rc_st, j_st, raw_st) = h.run_check_isolated_json(&[]);
    assert_eq!(rc_st, 2, "{raw_st}");
    assert!(raw_st.contains("SCOPE_DIRTY_AFTER_COMMIT"), "{raw_st}");
    assert!(
        !json_str_array(&j_st, "eligible_candidates").contains(&"C".to_string()),
        "{raw_st}"
    );
    git_in(&h.repo, &["reset", "HEAD", "--", "src/s.rs"]);
    write_lf(&h.repo.join("src/s.rs"), "pub fn s() {}\n");

    // 4. Deleted verified file in integrated A -> blocks B.
    fs::remove_file(h.repo.join("src/a.rs")).unwrap();
    let (rc_del, j_del, raw_del) = h.run_check_isolated_json(&[]);
    assert_eq!(rc_del, 2, "{raw_del}");
    assert!(
        !json_str_array(&j_del, "eligible_candidates").contains(&"B".to_string()),
        "{raw_del}"
    );
    git_in(&h.repo, &["checkout", "--", "src/a.rs"]);

    // 5. Committed revert of A -> SCOPE_MODIFIED_AFTER_COMMIT blocks B while D/E stay eligible.
    let _rev = RunHarness::commit_file_in(&h.repo, "src/a.rs", "// reverted\n", "revert A");
    let (rc_rev, j_rev, raw_rev) = h.run_check_isolated_json(&[]);
    assert_eq!(rc_rev, 2, "{raw_rev}");
    assert!(raw_rev.contains("SCOPE_MODIFIED_AFTER_COMMIT"), "{raw_rev}");
    let el_rev = json_str_array(&j_rev, "eligible_candidates");
    assert!(!el_rev.contains(&"B".to_string()), "{raw_rev}");
    assert!(el_rev.contains(&"D".to_string()), "{raw_rev}");
}

fn pr101r5_research_edge(edge: &str, claim_deps: &str, phase: &str, review: &str, keep: bool) {
    let h = RunHarness::new("pr101r5-research", "research-ship");
    let base = h.commit_file("sources/s1.md", "source one\n", "source");
    h.write_manifest("s1", "sources/s1.md");
    h.write_plan(&format!(
        r#"# Research proof edges
- version: 1

## Units
### U001
- depends_on: []
- required_sources: S001
- claims: C001
- owned_files: docs/u1.md
- acceptance_criteria:
  - AC1: source checked
- verification: echo ok

### U002
- depends_on: [{edge}]
- required_sources: S001
- claims: C002
- owned_files: docs/u2.md
- acceptance_criteria:
  - AC1: claim checked
- verification: echo ok

### U003
- depends_on: [U002@E]
- required_sources: S001
- owned_files: docs/u3.md
- acceptance_criteria:
  - AC1: use the second result
- verification: echo ok
"#
    ));
    h.write_evidence_index(&format!(
        r#"{}
## Claims
| claim_id | unit | class | source_id_and_location | depends_on_claims | conditions | dispute_status | uncertainty |
| --- | --- | --- | --- | --- | --- | --- | --- |
| C001 | U001 | primary | S001 §1 | [] | fresh | AGREED | low |
| C002 | U002 | primary | S001 §2 | [{claim_deps}] | fresh | AGREED | low |
"#,
        evidence_index(&[("S001", "sources/s1.md", "evidence/s1.manifest")])
    ));
    let index = h.run_dir.join("evidence-index.md");
    let fp1 = h.plan_fp_for(&h.plan_path(), Some(&index), "U001");
    let fp2 = h.plan_fp_for(&h.plan_path(), Some(&index), "U002");
    let wr = h.repo_str();
    let header = h.research_progress_header(&base, "1");
    let one = h.commit_file("docs/u1.md", "one\n", "U001");
    let two = h.commit_file("docs/u2.md", "two\n", "U002");
    let a = format!(
        "| U001 | completed | {phase} | SHARED_DISJOINT_WRITES | {wr} | {base} | docs/u1.md | {one} | none | {review} | integrated | {fp1} | evidence/s1.manifest | none | none | none |\n"
    );
    let b = format!(
        "| U002 | completed | E | SHARED_DISJOINT_WRITES | {wr} | {one} | docs/u2.md | {two} | none | PASS | integrated | {fp2} | evidence/s1.manifest | none | none | none |\n"
    );

    // First ask the ordinary scheduler whether U002 has everything it needs.
    h.write_progress(&format!("{header}{a}"));
    let (before_code, before, raw) = h.run_check_json(&[]);
    if keep {
        assert_eq!(
            before_code, 0,
            "before exit for {edge} / {claim_deps} / {phase} / {review}: {raw}"
        );
    } else {
        assert!(
            before_code == 0 || before_code == 2,
            "unexpected before exit {before_code} for {edge} / {claim_deps} / {phase} / {review}: {raw}"
        );
        let before_blocked = before
            .get("blocked_tasks")
            .and_then(JsonValue::as_array)
            .unwrap();
        assert!(
            before_blocked.iter().any(|b| {
                json_str(b, "id") == "U002"
                    && (json_str(b, "reason").contains("U001")
                        || json_str(b, "reason").contains("C001"))
            }),
            "expected U002 blocked on U001/C001 in before: {raw}"
        );
    }
    assert_eq!(
        json_str_array(&before, "eligible_candidates")
            .iter()
            .any(|x| x == "U002"),
        keep,
        "control for {edge} / {claim_deps} / {phase} / {review}: {raw}"
    );

    // Adding a completion row must preserve the same stage and claim requirements.
    h.write_progress(&format!("{header}{a}{b}"));
    let (after_code, after, raw) = h.run_check_json(&[]);
    if keep {
        assert_eq!(
            after_code, 0,
            "after exit for {edge} / {claim_deps} / {phase} / {review}: {raw}"
        );
    } else {
        assert_eq!(
            after_code, 2,
            "after exit for {edge} / {claim_deps} / {phase} / {review}: {raw}"
        );
        assert!(
            json_str_array(&after, "stale_or_unproven_work")
                .iter()
                .any(|s| s.starts_with("U002:")),
            "expected U002 in stale_or_unproven_work in after: {raw}"
        );
        let after_blocked = after
            .get("blocked_tasks")
            .and_then(JsonValue::as_array)
            .unwrap();
        assert!(
            after_blocked
                .iter()
                .any(|b| { json_str(b, "id") == "U003" && json_str(b, "reason").contains("U002") }),
            "expected U003 blocked on U002 in after: {raw}"
        );
    }
    assert_eq!(
        json_str_array(&after, "valid_completed_work")
            .iter()
            .any(|x| x == "U002"),
        keep,
        "{raw}"
    );
    assert_eq!(
        json_str_array(&after, "eligible_candidates")
            .iter()
            .any(|x| x == "U003"),
        keep,
        "{raw}"
    );
}

#[test]
fn pr101r5_valid_claim_proof_keeps_completed_consumer() {
    pr101r5_research_edge("C001@E", "", "E", "PASS", true);
}

#[test]
fn pr101r5_unit_completion_at_c_does_not_prove_e() {
    pr101r5_research_edge("U001@E", "", "E", "PASS", true);
    pr101r5_research_edge("U001@E", "", "C", "PASS", false);
}

#[test]
fn pr101r5_implicit_claim_edge_propagates_review_failure() {
    pr101r5_research_edge("", "C001", "E", "PASS", true);
    pr101r5_research_edge("", "C001", "E", "FAIL", false);
}

#[test]
fn pr101r5_shared_output_ready_satisfies_an_unqualified_dependency() {
    let h = RunHarness::new("pr101r5-shared", "ship");
    let base = h.head_sha();
    h.write_plan(&ship_plan(
        "Shared outputs",
        "1",
        &[
            ("A", "", "src/a.rs", "a"),
            ("B", "A", "src/b.rs", "b"),
            ("C", "B@integrated", "src/c.rs", "c"),
        ],
    ));
    let a = h.commit_file("src/a.rs", "pub fn a() {}\n", "A");
    assert_eq!(h.verify_task(&h.repo, "A", "echo ok", "src/a.rs").0, 0);
    let b = h.commit_file("src/b.rs", "pub fn b() {}\n", "B");
    assert_eq!(h.verify_task(&h.repo, "B", "echo ok", "src/b.rs").0, 0);
    let wr = h.repo_str();
    let header = h.progress_header(&base, "1");
    let producer = done_row(
        "A",
        &wr,
        &base,
        "src/a.rs",
        &a,
        &h.receipt_path("A"),
        &h.task_fp("A"),
        "a1",
    )
    .replace("| integrated |", "| output_ready |");
    let consumer = done_row(
        "B",
        &wr,
        &a,
        "src/b.rs",
        &b,
        &h.receipt_path("B"),
        &h.task_fp("B"),
        "b1",
    );
    h.write_progress(&format!("{header}{producer}"));
    let (_, before, raw) = h.run_check_json(&[]);
    assert_eq!(
        json_str_array(&before, "eligible_candidates"),
        vec!["B"],
        "{raw}"
    );
    h.write_progress(&format!("{header}{producer}{consumer}"));
    let (_, after, raw) = h.run_check_json(&[]);
    assert_eq!(
        json_str_array(&after, "valid_completed_work"),
        vec!["B"],
        "{raw}"
    );
    assert_eq!(
        json_str_array(&after, "eligible_candidates"),
        vec!["C"],
        "{raw}"
    );
}

#[test]
fn v29_g1_completed_task_requires_positive_review_evidence() {
    let h = RunHarness::new("v29-g1-pos-review", "ship");
    let base = h.head_sha();
    h.write_plan(&ship_plan(
        "Positive Review Gate",
        "1",
        &[("A", "", "src/a.rs", "a"), ("B", "A", "src/b.rs", "b")],
    ));
    let c1 = h.commit_file("src/a.rs", "pub fn a() -> i32 { 1 }\n", "A");
    assert_eq!(h.verify_task(&h.repo, "A", "echo ok", "src/a.rs").0, 0);
    let wr = h.repo_str();
    let header = h.progress_header(&base, "1");
    let fp_a = h.task_fp("A");
    let fp_b = h.task_fp("B");
    let r_a = h.receipt_path("A");

    for (bad_review, expected_reason) in [
        ("", "MISSING_REVIEW_EVIDENCE"),
        ("none", "MISSING_REVIEW_EVIDENCE"),
        ("pending", "REVIEW_INCOMPLETE"),
        ("unknown", "REVIEW_INCOMPLETE"),
        ("incomplete", "REVIEW_INCOMPLETE"),
        ("changes_needed", "REVIEW_CHANGES_NEEDED"),
        ("stuck", "REVIEW_STUCK"),
    ] {
        let row_a = progress_row(
            "A",
            "completed",
            "SHARED_DISJOINT_WRITES",
            &wr,
            &base,
            "src/a.rs",
            &c1,
            &r_a,
            bad_review,
            "integrated",
            &fp_a,
            "a1",
            "1",
            &fp_a,
        );
        let row_b = pending_row("B", &wr, &c1, "src/b.rs", &fp_b);
        h.write_progress(&format!("{header}{row_a}{row_b}"));
        let (code, json, raw) = h.run_check_json(&[]);
        assert_eq!(code, 2, "review={bad_review:?} must block: {raw}");
        assert!(
            json_str_array(&json, "valid_completed_work").is_empty(),
            "review={bad_review:?} must not enter valid_completed_work: {raw}"
        );
        assert!(
            json_str_array(&json, "stale_or_unproven_work")
                .iter()
                .any(|s| s.starts_with("A:") && s.contains(expected_reason)),
            "review={bad_review:?} expected {expected_reason}: {raw}"
        );
        assert!(
            !json_str_array(&json, "eligible_candidates").contains(&"B".to_string()),
            "review={bad_review:?} must keep dependent B blocked: {raw}"
        );
    }

    // Positive control: review=PASS unlocks valid_completed_work and dependent B.
    let row_a_ok = done_row("A", &wr, &base, "src/a.rs", &c1, &r_a, &fp_a, "a1");
    let row_b = pending_row("B", &wr, &c1, "src/b.rs", &fp_b);
    h.write_progress(&format!("{header}{row_a_ok}{row_b}"));
    let (code_ok, json_ok, raw_ok) = h.run_check_json(&[]);
    assert_eq!(code_ok, 0, "positive control failed: {raw_ok}");
    assert_eq!(
        json_str_array(&json_ok, "valid_completed_work"),
        vec!["A"],
        "{raw_ok}"
    );
    assert_eq!(
        json_str_array(&json_ok, "eligible_candidates"),
        vec!["B"],
        "{raw_ok}"
    );

    // Intermediate in_progress task with active dispatch stays valid even with review=pending.
    let (dc, do_out, do_err) = h.dispatch_record(
        "A",
        "a1",
        "1",
        &fp_a,
        "SHARED_DISJOINT_WRITES",
        &h.repo,
        "src/a.rs",
        "",
    );
    assert_eq!(dc, 0, "{do_out}\n{do_err}");
    h.write_progress(&format!(
        "{header}{}{row_b}",
        active_row("A", &wr, &base, "src/a.rs", &fp_a, "a1")
    ));
    let (code_ip, _, raw_ip) = h.run_check_json(&[]);
    assert_eq!(code_ip, 0, "in_progress row must stay valid: {raw_ip}");
}

#[test]
fn v29_g2_high_risk_single_task_requires_independent_ledger_and_low_keeps_fast_path() {
    // 1. Single-task HIGH/CRITICAL risk (declared LOW downgraded attempt overridden by live auth path!)
    //    must block CANDIDATE_READY without an INDEPENDENT passing ledger.
    let h = RunHarness::new("v29-g2-high-1task", "ship");
    let base = h.head_sha();
    h.write_plan(
        "# Auth Task\n- plan_id: test-plan\n- version: 1\n\n## Size and split check\n- estimate: XS (~1f,~10L,1a)\n- risk: LOW\n\n## Tasks\n### T001\n- depends_on: []\n- scope: src/auth/token.rs\n- acceptance_criteria:\n  - AC1: validates token\n- verification: echo ok\n",
    );
    let c1 = h.commit_file(
        "src/auth/token.rs",
        "pub fn verify_token() -> bool { true }\n",
        "auth",
    );
    assert_eq!(
        h.verify_task(&h.repo, "T001", "echo ok", "src/auth/token.rs")
            .0,
        0
    );
    let wr = h.repo_str();
    let hdr = h
        .progress_header(&base, "1")
        .replace("- run_status: running", "- run_status: PASS");
    let fp = h.task_fp("T001");
    let r1 = h.receipt_path("T001");
    h.write_progress(&format!(
        "{hdr}{}",
        done_row("T001", &wr, &base, "src/auth/token.rs", &c1, &r1, &fp, "a1")
    ));

    let (c_noled, j_noled, raw_noled) = h.run_check_json(&[]);
    assert_eq!(
        c_noled, 2,
        "HIGH/CRITICAL 1-task without ledger must not exit 0: {raw_noled}"
    );
    let gov = j_noled.get("governance").expect("governance");
    assert_eq!(json_str(gov, "release"), "NOT_READY", "{raw_noled}");
    assert_ne!(
        json_str(gov, "engineering"),
        "VERIFIED_AND_REVIEWED",
        "{raw_noled}"
    );
    assert!(
        raw_noled.contains("LEDGER_MISSING"),
        "expected LEDGER_MISSING: {raw_noled}"
    );

    // 2. Single-task declared risk: HIGH on benign src/plain.rs must also require ledger (escalate-only).
    let h_decl = RunHarness::new("v29-g2-decl-high", "ship");
    let base_d = h_decl.head_sha();
    h_decl.write_plan(
        "# Declared High\n- plan_id: test-plan\n- version: 1\n\n## Size and split check\n- estimate: XS (~1f,~5L,1a)\n- risk: HIGH\n\n## Tasks\n### T001\n- depends_on: []\n- scope: src/plain.rs\n- acceptance_criteria:\n  - AC1: plain\n- verification: echo ok\n",
    );
    let cd1 = h_decl.commit_file("src/plain.rs", "pub fn plain() -> i32 { 1 }\n", "plain");
    assert_eq!(
        h_decl
            .verify_task(&h_decl.repo, "T001", "echo ok", "src/plain.rs")
            .0,
        0
    );
    let wr_d = h_decl.repo_str();
    let hdr_d = h_decl
        .progress_header(&base_d, "1")
        .replace("- run_status: running", "- run_status: PASS");
    let fp_d = h_decl.task_fp("T001");
    let rd1 = h_decl.receipt_path("T001");
    h_decl.write_progress(&format!(
        "{hdr_d}{}",
        done_row(
            "T001",
            &wr_d,
            &base_d,
            "src/plain.rs",
            &cd1,
            &rd1,
            &fp_d,
            "a1"
        )
    ));
    let (cd_rc, jd_rc, raw_d) = h_decl.run_check_json(&[]);
    assert_eq!(cd_rc, 2, "declared HIGH without ledger must block: {raw_d}");
    assert_eq!(
        json_str(jd_rc.get("governance").unwrap(), "release"),
        "NOT_READY",
        "{raw_d}"
    );

    // 2b. Declared HIGH with a SINGLE_AGENT_LIMIT ledger must STILL block CANDIDATE_READY (F1).
    let hd_led = h_decl.run_dir.join("review-loop/final/ledger.md");
    let hd_led_s = hd_led.to_string_lossy().into_owned();
    assert_eq!(
        h_decl
            .b3(&[
                "guard",
                "review-ledger",
                "--action",
                "init",
                "--repo-root",
                &wr_d,
                "--ledger-path",
                &hd_led_s,
                "--base-sha",
                &base_d,
                "--review-independence",
                "SINGLE_AGENT_LIMIT",
            ])
            .0,
        0
    );
    assert_eq!(
        h_decl
            .b3(&[
                "guard",
                "review-ledger",
                "--action",
                "update",
                "--repo-root",
                &wr_d,
                "--ledger-path",
                &hd_led_s,
                "--unit-id",
                "U01",
                "--status",
                "REVIEWED",
                "--findings",
                "none",
            ])
            .0,
        0
    );
    let (cd_sal, jd_sal, raw_sal) = h_decl.run_check_json(&[]);
    assert_eq!(
        cd_sal, 2,
        "declared HIGH with SINGLE_AGENT_LIMIT ledger must block: {raw_sal}"
    );
    assert_eq!(
        json_str(jd_sal.get("governance").unwrap(), "release"),
        "NOT_READY",
        "{raw_sal}"
    );
    assert!(
        raw_sal.contains("SINGLE_AGENT_LIMIT_BLOCKS_HIGH_RISK"),
        "expected SINGLE_AGENT_LIMIT_BLOCKS_HIGH_RISK: {raw_sal}"
    );

    // 2c. Deleting the ledger file while active-ledger remains must block CANDIDATE_READY (SEC-03).
    std::fs::remove_file(&hd_led).unwrap();
    let (cd_del, jd_del, raw_del) = h_decl.run_check_json(&[]);
    assert_eq!(
        cd_del, 2,
        "dangling active-ledger pointer must block: {raw_del}"
    );
    assert_eq!(
        json_str(jd_del.get("governance").unwrap(), "release"),
        "NOT_READY",
        "{raw_del}"
    );

    // 2d. Declared HIGH with a passing INDEPENDENT ledger reaches CANDIDATE_READY.
    let hd_led_ok = h_decl.run_dir.join("review-loop/final-ok/ledger.md");
    let hd_led_ok_s = hd_led_ok.to_string_lossy().into_owned();
    let (io_rc, io_out, io_err) = h_decl.b3(&[
        "guard",
        "review-ledger",
        "--action",
        "init",
        "--repo-root",
        &wr_d,
        "--ledger-path",
        &hd_led_ok_s,
        "--base-sha",
        &base_d,
        "--max-passes",
        "8",
        "--review-independence",
        "INDEPENDENT",
    ]);
    assert_eq!(io_rc, 0, "{io_out}\n{io_err}");
    let (uo_rc, uo_out, uo_err) = h_decl.b3(&[
        "guard",
        "review-ledger",
        "--action",
        "update",
        "--repo-root",
        &wr_d,
        "--ledger-path",
        &hd_led_ok_s,
        "--unit-id",
        "U01",
        "--status",
        "REVIEWED",
        "--findings",
        "none",
    ]);
    assert_eq!(uo_rc, 0, "{uo_out}\n{uo_err}");
    // PR103: a fresh unit review alone cannot close this declared-HIGH ship run.
    let require_not_ready = |why: &str| {
        let (rc, result, raw) = h_decl.run_check_json(&[]);
        assert_eq!(rc, 2, "{why}: {raw}");
        let gov = result.get("governance").unwrap();
        assert_eq!(json_str(gov, "release"), "NOT_READY", "{why}: {raw}");
        assert_ne!(
            json_str(gov, "engineering"),
            "VERIFIED_AND_REVIEWED",
            "{why}: {raw}"
        );
    };
    let update_final = |flags: &[&str]| {
        let mut args = vec![
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            &wr_d,
            "--ledger-path",
            &hd_led_ok_s,
        ];
        args.extend_from_slice(flags);
        let (rc, out, err) = h_decl.b3(&args);
        assert_eq!(rc, 0, "{out} {err}");
    };
    require_not_ready("missing final review and coverage");
    update_final(&["--final-review-status", "REVIEWED"]);
    require_not_ready("missing behavioral coverage");
    update_final(&[
        "--behavioral-coverage",
        "normal_execution=INSPECTED,boundary_inputs=INSPECTED",
        "--final-review-status",
        "N_A",
    ]);
    require_not_ready("live LOW cannot waive declared HIGH");
    update_final(&["--final-review-status", "REVIEWED"]);

    let (cd_ok, jd_ok, raw_ok) = h_decl.run_check_json(&[]);
    assert_eq!(
        cd_ok, 0,
        "declared HIGH with INDEPENDENT passing ledger must pass: {raw_ok}"
    );
    assert_eq!(
        json_str(jd_ok.get("governance").unwrap(), "engineering"),
        "VERIFIED_AND_REVIEWED",
        "{raw_ok}"
    );
    assert_eq!(
        json_str(jd_ok.get("governance").unwrap(), "release"),
        "CANDIDATE_READY",
        "{raw_ok}"
    );

    // 3. Positive fast-path control: 1-task XS + LOW (bugbot=off, review=PASS, no ledger) -> VERIFIED_AND_REVIEWED + CANDIDATE_READY!
    let h_low = RunHarness::new("v29-g2-low-fast", "ship");
    let base_l = h_low.head_sha();
    h_low.write_plan(S28_ONE_TASK_PLAN);
    let cl1 = h_low.commit_file("src/t1.rs", "pub fn t1() -> i32 { 1 }\n", "T001");
    assert_eq!(
        h_low
            .verify_task(&h_low.repo, "T001", "echo ok_done", "src/t1.rs")
            .0,
        0
    );
    let wr_l = h_low.repo_str();
    let hdr_l = h_low
        .progress_header(&base_l, "1")
        .replace("- run_status: running", "- run_status: PASS");
    let fp_l = h_low.task_fp("T001");
    let rl1 = h_low.receipt_path("T001");
    h_low.write_progress(&format!(
        "{hdr_l}{}",
        done_row("T001", &wr_l, &base_l, "src/t1.rs", &cl1, &rl1, &fp_l, "a1")
    ));
    let (cl_rc, jl_rc, raw_l) = h_low.run_check_json(&[]);
    assert_eq!(cl_rc, 0, "LOW fast-path must pass without ledger: {raw_l}");
    let gov_l = jl_rc.get("governance").unwrap();
    assert_eq!(
        json_str(gov_l, "engineering"),
        "VERIFIED_AND_REVIEWED",
        "{raw_l}"
    );
    assert_eq!(json_str(gov_l, "release"), "CANDIDATE_READY", "{raw_l}");

    // 4. Post-review candidate drift on fast-path: extra unreviewed commit blocks CANDIDATE_READY.
    let _cl2 = h_low.commit_file(
        "src/extra.rs",
        "pub fn extra() -> i32 { 2 }\n",
        "unreviewed extra",
    );
    let (cdr_rc, jdr_rc, raw_dr) = h_low.run_check_json(&[]);
    assert_eq!(cdr_rc, 2, "post-review drift must block: {raw_dr}");
    assert_eq!(
        json_str(jdr_rc.get("governance").unwrap(), "release"),
        "NOT_READY",
        "{raw_dr}"
    );
    assert!(
        raw_dr.contains("CANDIDATE_CHANGED_AFTER_REVIEW"),
        "expected CANDIDATE_CHANGED_AFTER_REVIEW: {raw_dr}"
    );
}

#[test]
fn pr102_owner_progress_without_delegation_does_not_authorize_a_worker() {
    let h = RunHarness::new("pr102-a07", "ship");
    let file = "src/item.rs";
    let base = h.commit_file(file, "pub fn f() {}\n", "seed");
    h.write_plan(&ship_plan("Owner task", "1", &[("T001", "", file, "ok")]));
    let root = h.repo_str();
    let fp = h.task_fp("T001");
    let row = progress_row(
        "T001",
        "in_progress",
        "SEQUENTIAL",
        &root,
        &base,
        file,
        "none",
        "pending",
        "pending",
        "pending",
        &fp,
        "none",
        "none",
        "none",
    );
    h.write_progress(&format!("{}{row}", h.progress_header(&base, "1")));
    let receipt = h.receipt_path("T001");
    let args = [
        "guard",
        "verify-run",
        "--repo-root",
        &root,
        "--task-id",
        "T001",
        "--verify-cmd",
        "echo ok",
        "--relevant-paths",
        file,
        "--receipt-path",
        &receipt,
    ];
    let (rc, out, err) = h.b3_with_env(&args, &[("B3_SUBAGENT", "1")], &[]);
    assert_ne!(rc, 0, "no dispatch or delegated agent: {out} {err}");
    assert!(format!("{out} {err}").contains("STATE_OWNERSHIP"));
    assert!(!Path::new(&receipt).exists());
    let (rc, out, err) = h.b3_with_env(&args, &[], &["B3_SUBAGENT", "B3_PR_MUTATION_ROLE"]);
    assert_eq!(rc, 0, "owner must retain access: {out} {err}");
}

#[test]
fn pr102_peer_checkpoint_claim_blocks_another_run_until_reconciled() {
    let mut h = RunHarness::new("pr102-a08", "ship");
    let file = "src/item.rs";
    let base = h.commit_file(file, "pub fn f() {}\n", "seed");
    let other = h.add_worktree("other", "feat/pr102-other");
    let worker = h.add_worktree("worker", "feat/pr102-worker");
    let (other_id, other_dir) = RunHarness::create_run(&other, &h.state_dir, "ship", "peer");
    h.write_plan(&ship_plan("Recover", "1", &[("T001", "", file, "ok")]));
    let fp = h.task_fp("T001");
    let row = progress_row(
        "T001",
        "in_progress",
        "ISOLATED_WRITES",
        worker.to_str().unwrap(),
        &base,
        file,
        "none",
        "pending",
        "pending",
        "pending",
        &fp,
        "w1",
        "1",
        &fp,
    );
    let header = h.progress_header(&base, "1");
    h.write_progress(&format!("{header}{row}"));
    let original_progress = h.run_dir.join("progress.md");
    let (rc, out, err) =
        h.dispatch_record("T002", "w2", "1", &fp, "ISOLATED_WRITES", &worker, file, "");
    assert_eq!(rc, 2, "same-run recovery control: {out} {err}");
    assert!(format!("{out} {err}").contains("DISPATCH_RECOVERY_REQUIRED"));
    h.repo = other;
    h.run_id = other_id;
    h.run_dir = other_dir;
    let reserve =
        || h.dispatch_record("T002", "w2", "1", &fp, "ISOLATED_WRITES", &worker, file, "");
    let (rc, out, err) = reserve();
    assert_eq!(rc, 2, "peer bypassed unresolved writer: {out} {err}");
    let msg = format!("{out} {err}");
    assert!(
        msg.contains("DISPATCH_RECOVERY_REQUIRED") || msg.contains("DISPATCH_CONFLICT"),
        "{msg}"
    );
    write_lf(&original_progress, &header);
    let (rc, out, err) = reserve();
    assert_eq!(rc, 0, "claim cleared: {out} {err}");
}

#[test]
fn pr102_prune_retains_active_dispatch_after_owner_disconnects() {
    let mut h = RunHarness::new("pr102-prune", "ship");
    let file = "src/item.rs";
    h.commit_file(file, "pub fn f() {}\n", "seed");
    let main = h.repo_str();
    let owner = h.add_worktree("owner", "feat/pr102-owner");
    let worker = h.add_worktree("worker", "feat/pr102-owned");
    let (id, dir) = RunHarness::create_run(&owner, &h.state_dir, "ship", "active");
    h.repo = owner;
    h.run_id = id;
    h.run_dir = dir;
    let (rc, out, err) = h.dispatch_record(
        "T001",
        "w1",
        "1",
        &"a".repeat(64),
        "ISOLATED_WRITES",
        &worker,
        file,
        "",
    );
    assert_eq!(rc, 0, "{out} {err}");
    // A PASS marker alone is not host confirmation that the worker exited.
    h.write_progress(&format!(
        "# Progress\n- run_id: {}\n- run_status: PASS\n",
        h.run_id
    ));
    let offline = h.tmp.path.join("offline");
    fs::rename(&h.repo, &offline).unwrap();
    let args = ["guard", "prune", "--repo-root", &main, "--keep", "0"];
    let (_, out, err) = h.b3(&args);
    fs::rename(&offline, &h.repo).unwrap();
    assert!(
        h.run_dir.join("dispatches").is_dir(),
        "prune erased unconfirmed worker state: {out} {err}"
    );
    let (rc, out, err) = h.dispatch_exit("T001", "w1", true, "completed");
    assert_eq!(
        rc, 0,
        "the owner must be able to close the dispatch: {out} {err}"
    );
}

#[test]
fn pr102_a_pass_line_inside_notes_does_not_release_a_live_owner() {
    let h = RunHarness::new("pr102-header", "ship");
    let file = "src/item.rs";
    h.commit_file(file, "pub fn f() {}\n", "seed");
    let peer = h.add_worktree("peer", "feat/pr102-peer");
    let (id, dir) = RunHarness::create_run(&peer, &h.state_dir, "research-ship", "peer");
    let progress = dir.join("progress.md");
    write_lf(
        &progress,
        &format!("# Research Ship Progress\n- run_id: {id}\n\n## Notes\n- run_status: PASS\n"),
    );
    let reserve = || {
        h.dispatch_record(
            "T001",
            "w1",
            "1",
            &"a".repeat(64),
            "ISOLATED_WRITES",
            &peer,
            file,
            "",
        )
    };
    let (rc, out, err) = reserve();
    assert_ne!(
        rc, 0,
        "missing header status treated as terminal: {out} {err}"
    );
    write_lf(
        &progress,
        &format!("# Research Ship Progress\n- run_id: {id}\n- run_status: PASS\n"),
    );
    let (rc, out, err) = reserve();
    assert_eq!(
        rc, 0,
        "real idle PASS should release the checkout: {out} {err}"
    );
}

fn pr102_cleanup_candidate(report: &JsonValue, field: &str, leaf: &str) -> bool {
    let worker = report
        .get(field)
        .and_then(JsonValue::as_array)
        .unwrap()
        .iter()
        .find(|w| json_str(w, "root").ends_with(leaf))
        .unwrap_or_else(|| panic!("missing worktree {leaf}"));
    json_bool(worker, "cleanup_candidate").unwrap()
}

fn pr102_health(h: &RunHarness) -> JsonValue {
    let (_, out, err) = h.b3(&[
        "guard",
        "check-worktree",
        "--health",
        "--repo-root",
        &h.repo_str(),
        "--format",
        "json",
    ]);
    parse_json(&out).unwrap_or_else(|e| panic!("{e}: {out} {err}"))
}

#[test]
fn pr102_run_check_and_health_agree_when_isolated_commit_is_missing() {
    let h = RunHarness::new("pr102-no-sha", "ship");
    let file = "src/item.rs";
    let base = h.head_sha();
    let worker = h.add_worktree("wt-no-sha", "feat/pr102-no-sha");
    h.write_plan(&ship_plan("Missing SHA", "1", &[("T001", "", file, "ok")]));
    let fp = h.task_fp("T001");
    let row = progress_row(
        "T001",
        "completed",
        "ISOLATED_WRITES",
        worker.to_str().unwrap(),
        &base,
        file,
        "none",
        "none",
        "PASS",
        "integrated",
        &fp,
        "w1",
        "1",
        &fp,
    );
    h.write_progress(&format!("{}{row}", h.progress_header(&base, "1")));
    assert!(!pr102_cleanup_candidate(
        &pr102_health(&h),
        "entries",
        "wt-no-sha"
    ));
    let (rc, report, raw) = h.run_check_json(&["--include-worktrees"]);
    assert_eq!(rc, 2, "{raw}");
    assert!(raw.contains("MISSING_COMMIT_SHA"), "{raw}");
    assert!(
        !pr102_cleanup_candidate(&report, "worktrees", "wt-no-sha"),
        "missing integration proof: {raw}"
    );
}

#[test]
fn pr103_sibling_declared_l_multi_unit_and_low_instruction_trigger_gates() {
    // 1. Declared L multi-unit run with live S diff requires cross_unit_status=REVIEWED,
    //    final_review_status=REVIEWED, and behavioral_coverage in run-check.
    let h_l = RunHarness::new("pr103-sib-decl-l", "ship");
    let base_l = h_l.head_sha();
    h_l.write_plan(
        "# Declared L\n- plan_id: test-plan\n- version: 1\n\n## Size and split check\n- estimate: L (~2f,~20L,2a)\n- risk: MEDIUM\n\n## Tasks\n### T001\n- depends_on: []\n- scope: src/alpha/a.rs\n- acceptance_criteria:\n  - AC1: alpha\n- verification: echo ok\n\n### T002\n- depends_on: []\n- scope: src/beta/b.rs\n- acceptance_criteria:\n  - AC2: beta\n- verification: echo ok\n",
    );
    let ca = h_l.commit_file("src/alpha/a.rs", "pub fn a() -> i32 { 1 }\n", "T001");
    assert_eq!(
        h_l.verify_task(&h_l.repo, "T001", "echo ok", "src/alpha/a.rs")
            .0,
        0
    );
    let cb = h_l.commit_file("src/beta/b.rs", "pub fn b() -> i32 { 2 }\n", "T002");
    assert_eq!(
        h_l.verify_task(&h_l.repo, "T002", "echo ok", "src/beta/b.rs")
            .0,
        0
    );
    let wr_l = h_l.repo_str();
    let hdr_l = h_l
        .progress_header(&base_l, "1")
        .replace("- run_status: running", "- run_status: PASS");
    let fpa = h_l.task_fp("T001");
    let fpb = h_l.task_fp("T002");
    let ra = h_l.receipt_path("T001");
    let rb = h_l.receipt_path("T002");
    h_l.write_progress(&format!(
        "{hdr_l}{}{}",
        done_row(
            "T001",
            &wr_l,
            &base_l,
            "src/alpha/a.rs",
            &ca,
            &ra,
            &fpa,
            "a1"
        ),
        done_row(
            "T002",
            &wr_l,
            &base_l,
            "src/beta/b.rs",
            &cb,
            &rb,
            &fpb,
            "a2"
        ),
    ));
    let led_l = h_l.run_dir.join("review-loop/final/ledger.md");
    let led_ls = led_l.to_string_lossy().into_owned();
    assert_eq!(
        h_l.b3(&[
            "guard",
            "review-ledger",
            "--action",
            "init",
            "--repo-root",
            &wr_l,
            "--ledger-path",
            &led_ls,
            "--base-sha",
            &base_l,
            "--max-passes",
            "10",
            "--review-independence",
            "INDEPENDENT",
        ])
        .0,
        0
    );
    for uid in ["U01", "U02"] {
        let (rc, out, err) = h_l.b3(&[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            &wr_l,
            "--ledger-path",
            &led_ls,
            "--unit-id",
            uid,
            "--status",
            "REVIEWED",
            "--findings",
            "none",
        ]);
        assert_eq!(rc, 0, "{out} {err}");
    }
    let (rc_nocu, j_nocu, raw_nocu) = h_l.run_check_json(&[]);
    assert_eq!(
        rc_nocu, 2,
        "declared L multi-unit missing cross_unit must block: {raw_nocu}"
    );
    assert_eq!(
        json_str(j_nocu.get("governance").unwrap(), "release"),
        "NOT_READY",
        "{raw_nocu}"
    );
    assert!(
        raw_nocu.contains("cross_unit_status=REVIEWED"),
        "{raw_nocu}"
    );

    let (rc_up, out_up, err_up) = h_l.b3(&[
        "guard",
        "review-ledger",
        "--action",
        "update",
        "--repo-root",
        &wr_l,
        "--ledger-path",
        &led_ls,
        "--cross-unit-status",
        "REVIEWED",
        "--behavioral-coverage",
        "normal_execution=INSPECTED,boundary_inputs=INSPECTED",
        "--final-review-status",
        "REVIEWED",
    ]);
    assert_eq!(rc_up, 0, "{out_up} {err_up}");
    let (rc_lok, j_lok, raw_lok) = h_l.run_check_json(&[]);
    assert_eq!(
        rc_lok, 0,
        "declared L multi-unit fully reviewed must pass: {raw_lok}"
    );
    assert_eq!(
        json_str(j_lok.get("governance").unwrap(), "release"),
        "CANDIDATE_READY",
        "{raw_lok}"
    );

    // 2. LOW-risk edit to behavioral instruction file (workflows/ship.md) triggers
    //    final_review_required=true -> requires INDEPENDENT ledger + final_review + coverage.
    let h_i = RunHarness::new("pr103-sib-instr", "ship");
    let base_i = h_i.head_sha();
    h_i.write_plan(
        "# Instr Low\n- plan_id: test-plan\n- version: 1\n\n## Size and split check\n- estimate: XS (~1f,~2L,1a)\n- risk: LOW\n\n## Tasks\n### T001\n- depends_on: []\n- scope: workflows/ship.md\n- acceptance_criteria:\n  - AC1: update ship workflow\n- verification: echo ok\n",
    );
    let ci = h_i.commit_file("workflows/ship.md", "# Ship\nVerify candidate.\n", "T001");
    assert_eq!(
        h_i.verify_task(&h_i.repo, "T001", "echo ok", "workflows/ship.md")
            .0,
        0
    );
    let wr_i = h_i.repo_str();
    let hdr_i = h_i
        .progress_header(&base_i, "1")
        .replace("- run_status: running", "- run_status: PASS");
    let fpi = h_i.task_fp("T001");
    let ri = h_i.receipt_path("T001");
    h_i.write_progress(&format!(
        "{hdr_i}{}",
        done_row(
            "T001",
            &wr_i,
            &base_i,
            "workflows/ship.md",
            &ci,
            &ri,
            &fpi,
            "a1"
        )
    ));
    let (rc_noled, j_noled, raw_noled) = h_i.run_check_json(&[]);
    assert_eq!(
        rc_noled, 2,
        "LOW instruction trigger without ledger must block: {raw_noled}"
    );
    assert_eq!(
        json_str(j_noled.get("governance").unwrap(), "release"),
        "NOT_READY",
        "{raw_noled}"
    );
    assert!(raw_noled.contains("LEDGER_MISSING"), "{raw_noled}");

    let led_i = h_i.run_dir.join("review-loop/final/ledger.md");
    let led_is = led_i.to_string_lossy().into_owned();
    assert_eq!(
        h_i.b3(&[
            "guard",
            "review-ledger",
            "--action",
            "init",
            "--repo-root",
            &wr_i,
            "--ledger-path",
            &led_is,
            "--base-sha",
            &base_i,
            "--max-passes",
            "8",
            "--review-independence",
            "INDEPENDENT",
        ])
        .0,
        0
    );
    let (rc_iup, out_iup, err_iup) = h_i.b3(&[
        "guard",
        "review-ledger",
        "--action",
        "update",
        "--repo-root",
        &wr_i,
        "--ledger-path",
        &led_is,
        "--unit-id",
        "U01",
        "--status",
        "REVIEWED",
        "--behavioral-coverage",
        "normal_execution=INSPECTED,boundary_inputs=INSPECTED,compatibility_contracts=INSPECTED,cross_component_integration=INSPECTED,failure_recovery=INSPECTED",
        "--final-review-status",
        "REVIEWED",
    ]);
    assert_eq!(rc_iup, 0, "{out_iup} {err_iup}");
    let (rc_iok, j_iok, raw_iok) = h_i.run_check_json(&[]);
    assert_eq!(
        rc_iok, 0,
        "LOW instruction trigger with INDEPENDENT final review must pass: {raw_iok}"
    );
    assert_eq!(
        json_str(j_iok.get("governance").unwrap(), "release"),
        "CANDIDATE_READY",
        "{raw_iok}"
    );

    // 3. R3: review.bugbot=required on XS/LOW run (final_review_required=false) preserves v2.4.5
    // Bugbot-only ledger compatibility while failing closed if behavioral_coverage is UNVERIFIED.
    let h_bb = RunHarness::new("pr103-r3-bb-cov", "ship");
    h_bb.commit_file(".gitignore", ".b3/\n", "ignore b3");
    write_lf(
        &h_bb.repo.join(".b3/config.toml"),
        "[review]\nbugbot = \"required\"\n",
    );
    let base_bb = h_bb.head_sha();
    h_bb.write_plan(S28_ONE_TASK_PLAN);
    let c_bb = h_bb.commit_file("src/t1.rs", "pub fn t1() -> i32 { 7 }\n", "T001");
    assert_eq!(
        h_bb.verify_task(&h_bb.repo, "T001", "echo ok_done", "src/t1.rs")
            .0,
        0
    );
    let wr_bb = h_bb.repo_str();
    let hdr_bb = h_bb
        .progress_header(&base_bb, "1")
        .replace("- run_status: running", "- run_status: PASS");
    let fp_bb = h_bb.task_fp("T001");
    let r_bb = h_bb.receipt_path("T001");
    h_bb.write_progress(&format!(
        "{hdr_bb}{}",
        done_row(
            "T001",
            &wr_bb,
            &base_bb,
            "src/t1.rs",
            &c_bb,
            &r_bb,
            &fp_bb,
            "a1"
        )
    ));
    let led_bb = h_bb.run_dir.join("review-loop/final/ledger.md");
    let led_bbs = led_bb.to_string_lossy().into_owned();
    assert_eq!(
        h_bb.b3(&[
            "guard",
            "review-ledger",
            "--action",
            "init",
            "--repo-root",
            &wr_bb,
            "--ledger-path",
            &led_bbs,
            "--base-sha",
            &base_bb,
            "--max-passes",
            "8",
            "--review-independence",
            "INDEPENDENT",
        ])
        .0,
        0
    );
    let (d_rc, d_out, d_err) = h_bb.b3(&[
        "guard",
        "review-ledger",
        "--action",
        "update",
        "--repo-root",
        &wr_bb,
        "--ledger-path",
        &led_bbs,
        "--bugbot-status",
        "dispatched",
    ]);
    assert_eq!(d_rc, 0, "{d_out} {d_err}");
    let did_bb = d_out
        .split_whitespace()
        .find_map(|t| t.strip_prefix("bugbot_dispatch_id="))
        .unwrap()
        .to_string();
    assert_eq!(
        h_bb.b3(&[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            &wr_bb,
            "--ledger-path",
            &led_bbs,
            "--bugbot-status",
            "completed",
            "--bugbot-dispatch-id",
            &did_bb,
            "--unit-id",
            "U01",
            "--status",
            "REVIEWED",
            "--findings",
            "none",
        ])
        .0,
        0
    );
    let (rc_bb_compat, j_bb_compat, raw_bb_compat) = h_bb.run_check_json(&[]);
    assert_eq!(
        rc_bb_compat, 0,
        "R3: XS/LOW bugbot=required without behavioral_coverage must keep v2.4.5 compat: {raw_bb_compat}"
    );
    assert_eq!(
        json_str(j_bb_compat.get("governance").unwrap(), "release"),
        "CANDIDATE_READY",
        "{raw_bb_compat}"
    );
    assert_eq!(
        h_bb.b3(&[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            &wr_bb,
            "--ledger-path",
            &led_bbs,
            "--behavioral-coverage",
            "normal_execution=UNVERIFIED,boundary_inputs=INSPECTED",
        ])
        .0,
        0
    );
    let (rc_bb_no, j_bb_no, raw_bb_no) = h_bb.run_check_json(&[]);
    assert_eq!(
        rc_bb_no, 2,
        "R3: bugbot=required with UNVERIFIED behavioral_coverage must block: {raw_bb_no}"
    );
    assert_eq!(
        json_str(j_bb_no.get("governance").unwrap(), "release"),
        "NOT_READY",
        "{raw_bb_no}"
    );
    assert!(raw_bb_no.contains("LEDGER_INCOMPLETE"), "{raw_bb_no}");
    assert_eq!(
        h_bb.b3(&[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            &wr_bb,
            "--ledger-path",
            &led_bbs,
            "--behavioral-coverage",
            "normal_execution=INSPECTED,boundary_inputs=INSPECTED",
        ])
        .0,
        0
    );
    let (rc_bb_ok, j_bb_ok, raw_bb_ok) = h_bb.run_check_json(&[]);
    assert_eq!(
        rc_bb_ok, 0,
        "R3: bugbot=required with behavioral_coverage must pass: {raw_bb_ok}"
    );
    assert_eq!(
        json_str(j_bb_ok.get("governance").unwrap(), "release"),
        "CANDIDATE_READY",
        "{raw_bb_ok}"
    );
}

#[test]
fn pr102_missing_worktree_with_unmerged_commit_is_not_disposable() {
    let h = RunHarness::new("pr102-missing", "ship");
    let file = "src/item.rs";
    let base = h.head_sha();
    let worker = h.add_worktree("wt-missing", "feat/pr102-missing");
    git_in(&worker, &["checkout", "-q", "--detach", "HEAD"]);
    let sha = RunHarness::commit_file_in(&worker, file, "pub fn f() {}\n", "isolated");
    let fp = "a".repeat(64);
    let row = progress_row(
        "T001",
        "completed",
        "ISOLATED_WRITES",
        worker.to_str().unwrap(),
        &base,
        file,
        &sha,
        "none",
        "PASS",
        "integrated",
        &fp,
        "w1",
        "1",
        &fp,
    );
    h.write_progress(&format!("{}{row}", h.progress_header(&base, "1")));
    assert!(!pr102_cleanup_candidate(
        &pr102_health(&h),
        "entries",
        "wt-missing"
    ));
    let offline = h.tmp.path.join("offline");
    fs::rename(&worker, &offline).unwrap();
    let report = pr102_health(&h);
    fs::rename(&offline, &worker).unwrap();
    assert!(
        !pr102_cleanup_candidate(&report, "entries", "wt-missing"),
        "disconnecting a worktree did not integrate its detached commit"
    );
}

#[test]
fn pr102_owner_ignore_does_not_hide_another_worktrees_uncommitted_edit() {
    let h = RunHarness::new("pr102-ignore", "ship");
    let file = "src/item.rs";
    let base = h.commit_file(file, "pub fn f() {}\n", "seed");
    let worker = h.add_worktree("wt-dirty", "feat/pr102-dirty");
    write_lf(&h.repo.join(file), "pub fn owner_edit() {}\n");
    let header = h.progress_header(&base, "1").replace(
        "- run_status: running",
        "- run_status: running\n- initial_dirty_paths: src/item.rs",
    );
    h.write_progress(&header);
    let check = || pr102_cleanup_candidate(&pr102_health(&h), "entries", "wt-dirty");
    assert!(check(), "the linked checkout starts clean");
    write_lf(&worker.join(file), "pub fn different_worker_edit() {}\n");
    assert!(!check(), "owner ignore masked a dirty sibling");
}

#[test]
fn pr102_cross_run_reuse_cannot_attach_a_later_fail_log_to_a_pass() {
    let h = RunHarness::new("pr102-log", "ship");
    let file = "src/item.rs";
    h.commit_file(file, "pub fn f() {}\n", "seed");
    h.write_plan(&ship_plan(
        "Log provenance",
        "1",
        &[
            ("T001", "", file, "producer"),
            ("T002", "", file, "consumer"),
        ],
    ));
    let cmd = if cfg!(windows) {
        "1..80 | ForEach-Object { Write-Output \"original-$_\" }"
    } else {
        "i=1; while [ $i -le 80 ]; do echo \"original-$i\"; i=$((i+1)); done"
    };
    let root = h.repo_str();
    let a = h.receipt_path("T001");
    let b = h.receipt_path("T002");
    let reuse = |task: &str, dst: &str, src: &str| {
        h.b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            &root,
            "--task-id",
            task,
            "--verify-cmd",
            cmd,
            "--relevant-paths",
            file,
            "--receipt-path",
            dst,
            "--reuse-from",
            src,
        ])
    };
    let (rc, out, err) = h.verify_task(&h.repo, "T001", cmd, file);
    assert_eq!(rc, 0, "{out} {err}");
    let original = fs::read(format!("{a}.log")).unwrap();
    assert!(!original.is_empty());
    let (rc, out, err) = reuse("T002", &b, &a);
    assert_eq!(rc, 0, "{out} {err}");
    assert!(out.contains("VERIFY_REUSED"), "{out}");
    let (rc, out, err) = h.verify_task(&h.repo, "T001", "echo later_failure; exit 1", file);
    assert_ne!(rc, 0, "{out} {err}");
    assert!(fs::read_to_string(&a).unwrap().contains("status=FAIL"));
    let (_, next) = RunHarness::create_run(&h.repo, &h.state_dir, "ship", "other");
    let dst = next.join("evidence/T003.verify");
    let (rc, out, err) = reuse("T003", dst.to_str().unwrap(), &b);
    if rc != 0 {
        assert!(
            !dst.exists(),
            "unexpected receipt after rejection: {out} {err}"
        );
        return;
    }
    let receipt = fs::read_to_string(&dst).unwrap();
    let log = receipt
        .lines()
        .find_map(|s| s.strip_prefix("log_path="))
        .unwrap();
    assert_eq!(fs::read(log).unwrap(), original, "wrong log: {out} {err}");
}

#[test]
fn pr102_sibling_f01_research_owner_delegation_and_log_target_isolation() {
    let h = RunHarness::new("pr102-sib-f01", "research-ship");
    let file_a = "src/a.rs";
    let file_b = "src/b.rs";
    let base = h.commit_file(file_a, "pub fn a() {}\n", "seed a");
    h.commit_file(file_b, "pub fn b() {}\n", "seed b");
    let root = h.repo_str();
    let fp = "a".repeat(64);
    h.write_plan(&format!(
        "# Research Plan\n- plan_id: pr102-sib-f01\n- version: 1\n\n## Units\n| id | title | deps | scope | verify |\n|---|---|---|---|---|\n| U001 | Owner unit | - | {file_a} | echo ok |\n| U002 | Worker unit | - | {file_b} | echo ok |\n"
    ));
    let header = h.research_progress_header(&base, "1");
    let u1_row = progress_row(
        "U001",
        "in_progress",
        "SEQUENTIAL",
        &root,
        &base,
        file_a,
        "none",
        "pending",
        "pending",
        "pending",
        &fp,
        "w-stale",
        "1",
        &fp,
    )
    .replace(
        "| U001 | in_progress | execution |",
        "| U001 | in_progress | G |",
    );
    h.write_progress(&format!("{header}{u1_row}"));

    let u1_rec = h.receipt_path("U001");
    let u1_log = format!("{u1_rec}.log");
    let u2_rec = h.receipt_path("U002");
    let u2_log = format!("{u2_rec}.log");

    // Owner-checkout subagent cannot write U001 even when progress.md lists impl_agent w/o .dispatch.
    let (rc, out, err) = h.b3_with_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &root,
            "--task-id",
            "U001",
            "--verify-cmd",
            "echo ok",
            "--relevant-paths",
            file_a,
            "--receipt-path",
            &u1_rec,
            "--log-path",
            &u1_log,
        ],
        &[("B3_SUBAGENT", "1")],
        &[],
    );
    assert_ne!(
        rc, 0,
        "undelegated research-ship worker wrote U001: {out} {err}"
    );
    assert!(format!("{out} {err}").contains("STATE_OWNERSHIP"));
    assert!(!Path::new(&u1_rec).exists());
    assert!(!Path::new(&u1_log).exists());

    // Parent retains access to U001.
    let (rc, out, err) = h.b3_with_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &root,
            "--task-id",
            "U001",
            "--verify-cmd",
            "echo ok",
            "--relevant-paths",
            file_a,
            "--receipt-path",
            &u1_rec,
        ],
        &[],
        &["B3_SUBAGENT", "B3_PR_MUTATION_ROLE"],
    );
    assert_eq!(
        rc, 0,
        "parent must retain research-ship access: {out} {err}"
    );

    // Record active dispatch for U002 on owner checkout (clear stale U001 first).
    h.write_progress(&header);
    let (rc, out, err) = h.b3(&[
        "guard",
        "run-dispatch",
        "--repo-root",
        &root,
        "--namespace",
        "research-ship",
        "--action",
        "record",
        "--task-id",
        "U002",
        "--agent-id",
        "w2",
        "--plan-version",
        "1",
        "--fingerprint",
        &fp,
        "--mode",
        "SHARED_DISJOINT_WRITES",
        "--worker-root",
        &root,
        "--write-paths",
        file_b,
        "--stage",
        "G",
    ]);
    assert_eq!(rc, 0, "record U002 failed: {out} {err}");

    // Assigned U002 worker cannot target U001's log path.
    let (rc, out, err) = h.b3_with_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &root,
            "--task-id",
            "U002",
            "--verify-cmd",
            "echo ok",
            "--relevant-paths",
            file_b,
            "--receipt-path",
            &u2_rec,
            "--log-path",
            &u1_log,
        ],
        &[("B3_SUBAGENT", "1")],
        &[],
    );
    assert_ne!(rc, 0, "U002 worker targeted U001 log: {out} {err}");
    assert!(format!("{out} {err}").contains("STATE_OWNERSHIP"));

    // Assigned U002 worker CAN write U002 receipt + log.
    let (rc, out, err) = h.b3_with_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &root,
            "--task-id",
            "U002",
            "--verify-cmd",
            "echo ok",
            "--relevant-paths",
            file_b,
            "--receipt-path",
            &u2_rec,
            "--log-path",
            &u2_log,
        ],
        &[("B3_SUBAGENT", "1")],
        &[],
    );
    assert_eq!(rc, 0, "assigned U002 worker failed: {out} {err}");
}

#[test]
fn pr102_sibling_f02_cross_namespace_unresolved_claim_and_confirmed_exit() {
    let h = RunHarness::new("pr102-sib-f02", "ship");
    let file = "src/item.rs";
    let base = h.commit_file(file, "pub fn f() {}\n", "seed");
    let other = h.add_worktree("other", "feat/pr102-sib-other");
    let worker = h.add_worktree("worker", "feat/pr102-sib-worker");
    let indep = h.add_worktree("indep", "feat/pr102-sib-indep");
    let (res_id, res_dir) = RunHarness::create_run(&other, &h.state_dir, "research-ship", "res");
    let fp = "b".repeat(64);
    let res_header = progress_header_full(
        &res_id,
        other.to_str().unwrap(),
        &RunHarness::common_dir_for(&other),
        &RunHarness::b3_home_str(),
        &RunHarness::branch_for(&other),
        "res-plan",
        &base,
        "1",
        true,
    );
    let res_row = progress_row(
        "U001",
        "in_progress",
        "ISOLATED_WRITES",
        worker.to_str().unwrap(),
        &base,
        file,
        "none",
        "pending",
        "pending",
        "pending",
        &fp,
        "w-res",
        "1",
        &fp,
    )
    .replace(
        "| U001 | in_progress | execution |",
        "| U001 | in_progress | G |",
    );
    write_lf(
        &res_dir.join("progress.md"),
        &format!("{res_header}{res_row}"),
    );

    // Unresolved research-ship claim on `worker` blocks ship dispatch, new-run, and --set-current.
    let (rc, out, err) = h.dispatch_record(
        "T001",
        "w-ship",
        "1",
        &fp,
        "ISOLATED_WRITES",
        &worker,
        file,
        "",
    );
    assert_eq!(
        rc, 2,
        "ship dispatch bypassed research-ship claim: {out} {err}"
    );
    assert!(format!("{out} {err}").contains("DISPATCH_CONFLICT"));

    let (rc, out, err) = h.b3(&[
        "guard",
        "new-run",
        "--repo-root",
        worker.to_str().unwrap(),
        "--slug",
        "hijack",
    ]);
    assert_ne!(rc, 0, "new-run bypassed research-ship claim: {out} {err}");

    let (rc, out, err) = h.b3(&[
        "guard",
        "resolve-run",
        "--repo-root",
        worker.to_str().unwrap(),
        "--run-id",
        &h.run_id,
        "--set-current",
    ]);
    assert_ne!(
        rc, 0,
        "set-current bypassed research-ship claim: {out} {err}"
    );

    // Independent checkout remains unblocked.
    let (rc, out, err) = h.dispatch_record(
        "T009",
        "w-indep",
        "1",
        &fp,
        "ISOLATED_WRITES",
        &indep,
        file,
        "",
    );
    assert_eq!(rc, 0, "independent checkout blocked: {out} {err}");

    // Seed matching host-confirmed exited dispatch in research-ship -> releases `worker`.
    let disp_dir = res_dir.join("dispatches");
    fs::create_dir_all(&disp_dir).unwrap();
    let res_rid = res_dir.file_name().unwrap().to_string_lossy().to_string();
    write_lf(
        &disp_dir.join("u001__a0001__w-res__00000000.dispatch"),
        &format!(
            "schema=b3-dispatch-v1\nrun_id={res_rid}\nattempt_seq=1\nattempt_id=U001#1\nstate=exited\ntask_id=U001\nagent_id=w-res\ndispatch_plan_version=1\ndispatch_fingerprint={fp}\nmode=ISOLATED_WRITES\nworker_root={}\nbase_sha={base}\nwrite_paths={file}\nread_paths=none\nstage=G\nrecorded_at_utc=2026-12-21T00:00:00Z\nexit_outcome=completed\nexited_at_utc=2026-12-21T00:01:00Z\n",
            worker.to_string_lossy().replace('\\', "/")
        ),
    );
    let (rc, out, err) = h.dispatch_record(
        "T001",
        "w-ship",
        "1",
        &fp,
        "ISOLATED_WRITES",
        &worker,
        file,
        "",
    );
    assert_eq!(rc, 0, "confirmed exit should release worker: {out} {err}");
}

#[test]
fn pr102_sibling_f03_contradictory_header_and_corrupt_dispatch_block_prune() {
    let h = RunHarness::new("pr102-sib-f03", "ship");
    let main = h.repo_str();
    let owner_a = h.add_worktree("owner-a", "feat/pr102-sib-oa");
    let owner_b = h.add_worktree("owner-b", "feat/pr102-sib-ob");
    let owner_c = h.add_worktree("owner-c", "feat/pr102-sib-oc");
    let (id_a, dir_a) = RunHarness::create_run(&owner_a, &h.state_dir, "ship", "dup-hdr");
    let (id_b, dir_b) = RunHarness::create_run(&owner_b, &h.state_dir, "ship", "corrupt");
    let (id_c, dir_c) = RunHarness::create_run(&owner_c, &h.state_dir, "ship", "idle-ok");

    // A: contradictory duplicate header run_status lines.
    write_lf(
        &dir_a.join("progress.md"),
        &format!("# Progress\n- run_id: {id_a}\n- run_status: running\n- run_status: PASS\n"),
    );
    // B: PASS header with corrupt dispatch file.
    write_lf(
        &dir_b.join("progress.md"),
        &format!("# Progress\n- run_id: {id_b}\n- run_status: PASS\n"),
    );
    fs::create_dir_all(dir_b.join("dispatches")).unwrap();
    write_lf(
        &dir_b.join("dispatches/broken.dispatch"),
        "not_valid_dispatch\n",
    );
    // C: genuinely idle PASS run.
    write_lf(
        &dir_c.join("progress.md"),
        &format!("# Progress\n- run_id: {id_c}\n- run_status: PASS\n"),
    );

    let off_a = h.tmp.path.join("off-a");
    let off_b = h.tmp.path.join("off-b");
    let off_c = h.tmp.path.join("off-c");
    fs::rename(&owner_a, &off_a).unwrap();
    fs::rename(&owner_b, &off_b).unwrap();
    fs::rename(&owner_c, &off_c).unwrap();
    let (rc, out, err) = h.b3(&["guard", "prune", "--repo-root", &main, "--keep", "0"]);
    fs::rename(&off_a, &owner_a).unwrap();
    fs::rename(&off_b, &owner_b).unwrap();
    fs::rename(&off_c, &owner_c).unwrap();

    assert_eq!(rc, 0, "prune failed: {out} {err}");
    assert!(dir_a.is_dir(), "contradictory header run was pruned: {out}");
    assert!(dir_b.is_dir(), "corrupt dispatch run was pruned: {out}");
    assert!(dir_b.join("dispatches/broken.dispatch").is_file());
    assert!(
        !dir_c.exists(),
        "genuinely idle PASS run should be pruned: {out}"
    );

    // Contradictory header status also blocks cross-run dispatch on owner_a.
    let (rc, out, err) = h.dispatch_record(
        "T001",
        "w1",
        "1",
        &"c".repeat(64),
        "ISOLATED_WRITES",
        &owner_a,
        "src/x.rs",
        "",
    );
    assert_ne!(
        rc, 0,
        "contradictory header released live owner: {out} {err}"
    );
}

#[test]
fn pr102_sibling_f04_f05_run_check_owner_ignore_and_standalone_missing_unmerged() {
    let h = RunHarness::new("pr102-sib-f0405", "ship");
    let file = "src/item.rs";
    let base = h.commit_file(file, "pub fn f() {}\n", "seed");
    let wt_dirty = h.add_worktree("wt-sib-dirty", "feat/pr102-sib-dirty");
    let _wt_clean = h.add_worktree("wt-sib-clean", "feat/pr102-sib-clean");
    let wt_unmerged = h.add_worktree("wt-sib-unmerged", "feat/pr102-sib-unmerged");
    git_in(&wt_unmerged, &["checkout", "-q", "--detach", "HEAD"]);
    RunHarness::commit_file_in(&wt_unmerged, "src/only.rs", "pub fn u() {}\n", "unmerged");

    // Owner and sibling edit same relative file.
    write_lf(&h.repo.join(file), "pub fn owner() {}\n");
    write_lf(&wt_dirty.join(file), "pub fn worker() {}\n");
    let header = h.progress_header(&base, "1").replace(
        "- run_status: running",
        "- run_status: running\n- initial_dirty_paths: src/item.rs",
    );
    h.write_plan(&ship_plan(
        "Health parity",
        "1",
        &[("T001", "", file, "ok")],
    ));
    h.write_progress(&header);

    let (_, report, raw) = h.run_check_json(&["--include-worktrees"]);
    assert!(
        !pr102_cleanup_candidate(&report, "worktrees", "wt-sib-dirty"),
        "owner ignore masked dirty worker in run-check: {raw}"
    );
    assert!(
        pr102_cleanup_candidate(&report, "worktrees", "wt-sib-clean"),
        "clean integrated linked worker must remain cleanup_candidate: {raw}"
    );

    // Disconnect detached unmerged worktree and verify standalone check-worktree refuses cleanup.
    let offline = h.tmp.path.join("sib-offline");
    fs::rename(&wt_unmerged, &offline).unwrap();
    let (_, out, err) = h.b3(&[
        "guard",
        "check-worktree",
        "--health",
        "--repo-root",
        &h.repo_str(),
        "--format",
        "json",
    ]);
    fs::rename(&offline, &wt_unmerged).unwrap();
    let standalone = parse_json(&out).unwrap_or_else(|e| panic!("{e}: {out} {err}"));
    assert!(
        !pr102_cleanup_candidate(&standalone, "entries", "wt-sib-unmerged"),
        "standalone health allowed cleanup of missing unmerged detached worktree: {out}"
    );
    assert!(
        pr102_cleanup_candidate(&standalone, "entries", "wt-sib-clean"),
        "clean integrated linked worktree should stay cleanup_candidate: {out}"
    );
}

#[test]
fn pr102_sibling_f06_intrarun_verify_check_and_post_prune_cross_run_valid() {
    let mut h = RunHarness::new("pr102-sib-f06", "ship");
    let file = "src/item.rs";
    h.commit_file(file, "pub fn f() {}\n", "seed");
    let main_repo = h.repo.clone();
    let src_wt = h.add_worktree("src-f06", "feat/pr102-sib-f06-src");
    let (src_id, src_dir) = RunHarness::create_run(&src_wt, &h.state_dir, "ship", "src-pass");
    h.repo = src_wt.clone();
    h.run_id = src_id;
    h.run_dir = src_dir.clone();
    let cmd = if cfg!(windows) {
        "1..80 | ForEach-Object { Write-Output \"orig-$_\" }"
    } else {
        "i=1; while [ $i -le 80 ]; do echo \"orig-$i\"; i=$((i+1)); done"
    };
    let root = h.repo_str();
    let a = h.receipt_path("T001");
    let b = h.receipt_path("T002");

    let (rc, out, err) = h.verify_task(&src_wt, "T001", cmd, file);
    assert_eq!(rc, 0, "{out} {err}");
    let orig_bytes = fs::read(format!("{a}.log")).unwrap();

    // Intra-run reuse into T002.
    let (rc, out, err) = h.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &root,
        "--task-id",
        "T002",
        "--verify-cmd",
        cmd,
        "--relevant-paths",
        file,
        "--receipt-path",
        &b,
        "--reuse-from",
        &a,
    ]);
    assert_eq!(rc, 0, "{out} {err}");
    assert!(out.contains("VERIFY_REUSED"), "{out}");

    // Cross-run reuse into a separate run before T001 overwrites its log.
    let other_wt = main_repo;
    let (next_id, next_dir) = RunHarness::create_run(&other_wt, &h.state_dir, "ship", "keep-pass");
    let dst = next_dir.join("evidence/T003.verify");
    let (rc, out, err) = h.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        other_wt.to_str().unwrap(),
        "--task-id",
        "T003",
        "--verify-cmd",
        cmd,
        "--relevant-paths",
        file,
        "--receipt-path",
        dst.to_str().unwrap(),
        "--reuse-from",
        &b,
    ]);
    assert_eq!(rc, 0, "valid cross-run reuse failed: {out} {err}");
    assert!(out.contains("VERIFY_REUSED"), "{out}");

    // T001 retries and fails, overwriting T001.verify.log.
    let (rc, _, _) = h.verify_task(&src_wt, "T001", "echo overwritten_fail; exit 1", file);
    assert_ne!(rc, 0);

    // Intra-run verify-check on T002 must now reject the tampered shared log!
    let (rc, out, err) = h.b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        &root,
        "--receipt-path",
        &b,
    ]);
    assert_ne!(
        rc, 0,
        "T002 passed verify-check with overwritten log: {out} {err}"
    );
    assert!(
        format!("{out} {err}").contains("log_sha256 mismatch"),
        "expected log_sha256 mismatch: {out} {err}"
    );

    // Prune the source run (on linked `src_wt`) after marking it PASS, confirm cross-run receipt + materialized log remain VERIFY_VALID.
    h.write_progress(&format!(
        "# Progress\n- run_id: {}\n- run_status: PASS\n",
        h.run_id
    ));
    let off = h.tmp.path.join("off-src");
    fs::rename(&src_wt, &off).unwrap();
    let (pc, pout, perr) = h.b3(&[
        "guard",
        "prune",
        "--repo-root",
        other_wt.to_str().unwrap(),
        "--keep",
        "0",
    ]);
    fs::rename(&off, &src_wt).unwrap();
    assert_eq!(pc, 0, "prune failed: {pout} {perr}");
    assert!(
        pout.contains(&h.run_id),
        "source run should be pruned: {pout}"
    );
    assert!(next_dir.is_dir(), "destination run {next_id} must survive");

    let (vc, vout, verr) = h.b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        other_wt.to_str().unwrap(),
        "--receipt-path",
        dst.to_str().unwrap(),
    ]);
    assert_eq!(
        vc, 0,
        "cross-run reused receipt failed after prune: {vout} {verr}"
    );
    assert!(vout.contains("VERIFY_VALID"), "{vout}");
    let dst_text = fs::read_to_string(&dst).unwrap();
    let dst_log = dst_text
        .lines()
        .find_map(|s| s.strip_prefix("log_path="))
        .unwrap();
    assert_eq!(fs::read(dst_log).unwrap(), orig_bytes);
}

#[test]
fn pr102_sibling_review_f1_worker_root_mismatch_does_not_release_other_worktree() {
    let h = RunHarness::new("pr102-rev-f1", "ship");
    let file = "src/item.rs";
    let base = h.commit_file(file, "pub fn f() {}\n", "seed");
    let wt_a = h.add_worktree("wt-a", "feat/pr102-rev-f1-a");
    let wt_b = h.add_worktree("wt-b", "feat/pr102-rev-f1-b");
    let fp = "d".repeat(64);
    assert_eq!(
        h.dispatch_record("T001", "w1", "1", &fp, "ISOLATED_WRITES", &wt_a, file, "")
            .0,
        0
    );
    assert_eq!(h.dispatch_exit("T001", "w1", true, "completed").0, 0);
    // Progress row lists wt_b instead of wt_a -> confirmed exit for wt_a MUST NOT release wt_b.
    let row = progress_row(
        "T001",
        "in_progress",
        "ISOLATED_WRITES",
        wt_b.to_str().unwrap(),
        &base,
        file,
        "none",
        "pending",
        "pending",
        "pending",
        &fp,
        "w1",
        "1",
        &fp,
    );
    h.write_progress(&format!("{}{row}", h.progress_header(&base, "1")));
    let (rc, out, err) =
        h.dispatch_record("T002", "w2", "1", &fp, "ISOLATED_WRITES", &wt_b, file, "");
    assert_eq!(
        rc, 2,
        "exited dispatch for wt_a must not release wt_b: {out} {err}"
    );
    assert!(format!("{out} {err}").contains("DISPATCH_RECOVERY_REQUIRED"));
}

#[test]
fn pr102_sibling_review_f2_peer_unresolved_shared_claim_does_not_block_unrelated_precommit() {
    let mut h = RunHarness::new("pr102-rev-f2", "ship");
    let file = "src/item.rs";
    let base = h.commit_file(file, "pub fn f() {}\n", "seed");
    let peer = h.add_worktree("peer-f2", "feat/pr102-rev-f2-peer");
    let (peer_id, peer_dir) = RunHarness::create_run(&peer, &h.state_dir, "ship", "peer-shared");
    let fp = "e".repeat(64);
    let peer_hdr = progress_header_full(
        &peer_id,
        peer.to_str().unwrap(),
        &RunHarness::common_dir_for(&peer),
        &RunHarness::b3_home_str(),
        &RunHarness::branch_for(&peer),
        "peer-plan",
        &base,
        "1",
        false,
    );
    let peer_row = progress_row(
        "T001",
        "in_progress",
        "SHARED_DISJOINT_WRITES",
        "",
        &base,
        file,
        "none",
        "pending",
        "pending",
        "pending",
        &fp,
        "w-peer",
        "1",
        &fp,
    );
    write_lf(
        &peer_dir.join("progress.md"),
        &format!("{peer_hdr}{peer_row}"),
    );

    // Caller worktree `h.repo` has NO shared workers; stage and run precommit cleanly.
    write_lf(&h.repo.join("src/caller.rs"), "pub fn caller() {}\n");
    git_in(&h.repo, &["add", "src/caller.rs"]);
    let (rc, out, err) = h.b3(&[
        "guard",
        "precommit",
        "--repo-root",
        &h.repo_str(),
        "--allowed-paths",
        "src/caller.rs",
    ]);
    assert_eq!(
        rc, 0,
        "peer run unresolved shared claim falsely blocked unrelated precommit: {out} {err}"
    );
    // Sanity: peer worktree itself remains blocked.
    h.repo = peer;
    let (rc, out, err) = h.b3(&[
        "guard",
        "precommit",
        "--repo-root",
        &h.repo_str(),
        "--allowed-paths",
        "src/item.rs",
    ]);
    assert_ne!(
        rc, 0,
        "peer with unresolved shared claim must stay blocked: {out} {err}"
    );
}

#[test]
fn pr102_sibling_review_f4_unregistered_verbose_fresh_run_emits_log_owner() {
    let h = RunHarness::new("pr102-rev-f4", "ship");
    h.commit_file("src/item.rs", "pub fn f() {}\n", "seed");
    let cmd = if cfg!(windows) {
        "1..60 | ForEach-Object { Write-Output \"row-$_\" }"
    } else {
        "i=1; while [ $i -le 60 ]; do echo \"row-$i\"; i=$((i+1)); done"
    };
    let rec = h.receipt_path("T001");
    let (rc, out, err) = h.verify_task(&h.repo, "T001", cmd, "src/item.rs");
    assert_eq!(rc, 0, "{out} {err}");
    let body = fs::read_to_string(&rec).unwrap();
    assert!(
        body.contains("log_owner=T001\n"),
        "fresh verbose receipt must emit log_owner even before task registration: {body}"
    );
}

#[test]
fn pr102_r3_worker_needs_matching_dispatch_identity_before_writing_evidence() {
    let h = RunHarness::new("pr102-r3-identity", "ship");
    let file = "src/item.rs";
    let base = h.commit_file(file, "pub fn f() {}\n", "seed");
    let root = h.repo_str();
    let fp = "a".repeat(64);
    let other = "b".repeat(64);
    let (rc, out, err) = h.dispatch_shared("T001", "w1", "1", &fp, file);
    assert_eq!(rc, 0, "{out} {err}");
    let receipt = h.receipt_path("T001");
    let log = format!("{receipt}.log");
    // Use >35 output lines so the matching positive control exercises real log publication while
    // preserving verify-run's compact-PASS `log_path=none` contract (R6-01).
    let cmd = if cfg!(windows) {
        "1..40 | ForEach-Object { Write-Output \"ok-$_\" }"
    } else {
        "i=1; while [ $i -le 40 ]; do echo \"ok-$i\"; i=$((i+1)); done"
    };
    let verify = |version: &str, recorded: &str| {
        let row = progress_row(
            "T001",
            "in_progress",
            "SHARED_DISJOINT_WRITES",
            &root,
            &base,
            file,
            "none",
            "pending",
            "pending",
            "pending",
            &fp,
            "w1",
            version,
            recorded,
        );
        h.write_progress(&format!("{}{row}", h.progress_header(&base, "1")));
        h.b3_with_env(
            &[
                "guard",
                "verify-run",
                "--repo-root",
                &root,
                "--task-id",
                "T001",
                "--verify-cmd",
                cmd,
                "--relevant-paths",
                file,
                "--receipt-path",
                &receipt,
                "--log-path",
                &log,
            ],
            &[("B3_SUBAGENT", "1")],
            &[],
        )
    };
    for (version, digest) in [("1", other.as_str()), ("2", fp.as_str())] {
        let (rc, out, err) = verify(version, digest);
        assert_ne!(rc, 0, "conflicting dispatch identity: {out} {err}");
        let msg = format!("{out} {err}");
        assert!(
            msg.contains("STATE_OWNERSHIP") || msg.contains("DISPATCH_RECOVERY_REQUIRED"),
            "{msg}"
        );
        assert!(!Path::new(&receipt).exists() && !Path::new(&log).exists());
    }
    let (rc, out, err) = verify("1", &fp);
    assert_eq!(rc, 0, "matching dispatch: {out} {err}");
    assert!(Path::new(&receipt).is_file() && Path::new(&log).is_file());
}

#[test]
fn pr102_r3_offline_owner_with_active_dispatch_is_not_a_cleanup_candidate() {
    let mut h = RunHarness::new("pr102-r3-offline", "ship");
    let file = "src/item.rs";
    h.commit_file(file, "pub fn f() {}\n", "seed");
    let owner = h.add_worktree("owner-r3", "feat/pr102-r3-owner");
    let worker = h.add_worktree("worker-r3", "feat/pr102-r3-worker");
    let _control = h.add_worktree("control-r3", "feat/pr102-r3-control");
    let (id, dir) = RunHarness::create_run(&owner, &h.state_dir, "ship", "offline");
    let main = std::mem::replace(&mut h.repo, owner.clone());
    let main_id = std::mem::replace(&mut h.run_id, id);
    let main_dir = std::mem::replace(&mut h.run_dir, dir);
    let (rc, out, err) = h.dispatch_record(
        "T001",
        "w1",
        "1",
        &"a".repeat(64),
        "ISOLATED_WRITES",
        &worker,
        file,
        "",
    );
    assert_eq!(rc, 0, "{out} {err}");
    h.write_progress(&format!(
        "# Progress\n- run_id: {}\n- run_status: PASS\n",
        h.run_id
    ));
    h.repo = main;
    h.run_id = main_id;
    h.run_dir = main_dir;
    let offline = h.tmp.path.join("temporarily-offline");
    fs::rename(&owner, &offline).unwrap();
    let report = pr102_health(&h);
    fs::rename(&offline, &owner).unwrap();
    assert!(!pr102_cleanup_candidate(&report, "entries", "worker-r3"));
    assert!(pr102_cleanup_candidate(&report, "entries", "control-r3"));
    assert!(
        !pr102_cleanup_candidate(&report, "entries", "owner-r3"),
        "owner pointer is still required to recover the live dispatch"
    );
}

#[test]
fn pr102_r3_sibling_r301_active_table_research_stage_replan_and_mid_verify_revocation() {
    // Part A: Ship namespace — Active Dispatch table contradictions, duplicate active records,
    // pre-execution artifact preservation, mid-verification revocation, and positive controls
    // (valid selective replan, newly created dispatch, unrelated worker, parent access).
    {
        let h = RunHarness::new("pr102-r3-sib-r301", "ship");
        let file_a = "src/a.rs";
        let file_b = "src/b.rs";
        let file_r = "src/r.rs";
        let base = h.commit_file(file_a, "pub fn a() {}\n", "seed a");
        h.commit_file(file_b, "pub fn b() {}\n", "seed b");
        h.commit_file(file_r, "pub fn r() {}\n", "seed r");
        write_lf(
            &h.repo.join(".b3/config.toml"),
            "[parallel]\nmax_concurrency = 4\n",
        );
        let root = h.repo_str();
        let fp1 = "a".repeat(64);
        let fp2 = "b".repeat(64);
        let other = "c".repeat(64);

        let (rc, out, err) = h.dispatch_shared("T001", "w1", "1", &fp1, file_a);
        assert_eq!(rc, 0, "{out} {err}");
        let (rc, out, err) = h.dispatch_shared("T002", "w2", "1", &fp2, file_b);
        assert_eq!(rc, 0, "{out} {err}");
        let (rc, out, err) = h.dispatch_record(
            "R001",
            "rev1",
            "1",
            &fp1,
            "SHARED_READ_ONLY",
            &h.repo,
            "",
            file_r,
        );
        assert_eq!(rc, 0, "{out} {err}");

        let t1_rec = h.receipt_path("T001");
        let t1_log = format!("{t1_rec}.log");
        let t2_rec = h.receipt_path("T002");
        let t2_log = format!("{t2_rec}.log");
        let r1_rec = h.receipt_path("R001");
        let r1_log = format!("{r1_rec}.log");

        // Positive 1: newly created dispatches with no progress.md yet succeed.
        let run_worker = |tid: &str, file: &str, rec: &str, log: &str, cmd: &str| {
            h.b3_with_env(
                &[
                    "guard",
                    "verify-run",
                    "--repo-root",
                    &root,
                    "--task-id",
                    tid,
                    "--verify-cmd",
                    cmd,
                    "--relevant-paths",
                    file,
                    "--receipt-path",
                    rec,
                    "--log-path",
                    log,
                ],
                &[("B3_SUBAGENT", "1")],
                &[],
            )
        };
        let (rc, out, err) = run_worker("T001", file_a, &t1_rec, &t1_log, "echo ok");
        assert_eq!(
            rc, 0,
            "new dispatch with no progress.md failed: {out} {err}"
        );

        // Seed existing receipt + log bytes for T001 to verify byte-for-byte preservation on rejection.
        let orig_rec_bytes = fs::read(&t1_rec).unwrap();
        let orig_log_sentinel = b"ORIGINAL_T001_LOG_BYTES\n".to_vec();
        fs::write(&t1_log, &orig_log_sentinel).unwrap();

        let t1_row = progress_row(
            "T001",
            "in_progress",
            "SHARED_DISJOINT_WRITES",
            &root,
            &base,
            file_a,
            "none",
            "pending",
            "pending",
            "pending",
            &fp1,
            "w1",
            "1",
            &fp1,
        );
        let t2_row = progress_row(
            "T002",
            "in_progress",
            "SHARED_DISJOINT_WRITES",
            &root,
            &base,
            file_b,
            "none",
            "pending",
            "pending",
            "pending",
            &fp2,
            "w2",
            "1",
            &fp2,
        );
        let active_hdr = "\n## Active dispatch\n| work_id | phase | subagent_id | dispatch_plan_version | dispatch_fingerprint | read_paths | write_paths |\n|---|---|---|---|---|---|---|\n";

        // Negative: contradictory ## Active dispatch table rows (agent, version, fp, phase).
        let bad_active_cases = [
            (
                "wrong subagent_id",
                format!(
                    "{active_hdr}| T001 | execution | w-other | 1 | {fp1} | none | {file_a} |\n"
                ),
            ),
            (
                "wrong dispatch_plan_version",
                format!("{active_hdr}| T001 | execution | w1 | 2 | {fp1} | none | {file_a} |\n"),
            ),
            (
                "wrong dispatch_fingerprint",
                format!("{active_hdr}| T001 | execution | w1 | 1 | {other} | none | {file_a} |\n"),
            ),
            (
                "wrong phase",
                format!("{active_hdr}| T001 | review | w1 | 1 | {fp1} | none | {file_a} |\n"),
            ),
        ];
        for (label, active_tbl) in bad_active_cases {
            h.write_progress(&format!(
                "{}{t1_row}{t2_row}{active_tbl}",
                h.progress_header(&base, "1")
            ));
            let (rc, out, err) =
                run_worker("T001", file_a, &t1_rec, &t1_log, "echo should_not_run");
            let msg = format!("{out} {err}");
            assert_ne!(rc, 0, "active table {label} should block T001: {msg}");
            assert!(
                msg.contains("STATE_OWNERSHIP"),
                "active table {label}: {msg}"
            );
            assert_eq!(
                fs::read(&t1_rec).unwrap(),
                orig_rec_bytes,
                "{label} mutated receipt"
            );
            assert_eq!(
                fs::read(&t1_log).unwrap(),
                orig_log_sentinel,
                "{label} mutated log"
            );
        }

        // Negative: SHARED_READ_ONLY dispatch with non-empty write_paths in ## Active dispatch.
        h.write_progress(&format!(
            "{}{t1_row}{t2_row}{active_hdr}| R001 | execution | rev1 | 1 | {fp1} | {file_r} | {file_r} |\n",
            h.progress_header(&base, "1")
        ));
        let (rc, out, err) = run_worker("R001", file_r, &r1_rec, &r1_log, "echo should_not_run");
        assert_ne!(rc, 0, "read-only write_paths mismatch: {out} {err}");
        assert!(format!("{out} {err}").contains("STATE_OWNERSHIP"));
        assert!(!Path::new(&r1_rec).exists() && !Path::new(&r1_log).exists());

        // Positive 2: valid selective replan — header plan_version bumped to 2 while unaffected
        // active worker T002 keeps matching dispatch_plan_version=1; unrelated T002 succeeds even
        // while T001 has contradictory identity!
        let bad_t1_row = progress_row(
            "T001",
            "in_progress",
            "SHARED_DISJOINT_WRITES",
            &root,
            &base,
            file_a,
            "none",
            "pending",
            "pending",
            "pending",
            &fp1,
            "w1",
            "1",
            &other,
        );
        h.write_progress(&format!(
            "{}{bad_t1_row}{t2_row}",
            h.progress_header(&base, "2")
        ));
        let (rc, out, err) = run_worker("T002", file_b, &t2_rec, &t2_log, "echo ok");
        assert_eq!(
            rc, 0,
            "unaffected active worker T002 across selective replan failed: {out} {err}"
        );
        assert!(Path::new(&t2_rec).is_file());

        // Positive 3: parent (!B3_SUBAGENT / !B3_PR_MUTATION_ROLE) retains full access even while
        // T001 has contradictory identity in progress.md.
        let (rc, out, err) = h.b3_with_env(
            &[
                "guard",
                "verify-run",
                "--repo-root",
                &root,
                "--task-id",
                "T001",
                "--verify-cmd",
                "echo parent_ok",
                "--relevant-paths",
                file_a,
                "--receipt-path",
                &t1_rec,
            ],
            &[],
            &["B3_SUBAGENT", "B3_PR_MUTATION_ROLE"],
        );
        assert_eq!(rc, 0, "parent access blocked: {out} {err}");
        // Restore sentinel receipt + log for mid-verification revocation check.
        fs::write(&t1_rec, &orig_rec_bytes).unwrap();
        fs::write(&t1_log, &orig_log_sentinel).unwrap();

        // Negative: mid-verification identity change (verbose >40 lines mutates progress.md fp).
        h.write_progress(&format!(
            "{}{t1_row}{t2_row}",
            h.progress_header(&base, "1")
        ));
        let prog_path = h
            .run_dir
            .join("progress.md")
            .to_string_lossy()
            .replace('\\', "/");
        let mutate_cmd = if cfg!(windows) {
            format!(
                "$p = '{prog_path}'; (Get-Content -Raw $p) -replace '{fp1}','{other}' | Set-Content -NoNewline $p; 1..50 | ForEach-Object {{ Write-Output \"mid-$_\" }}"
            )
        } else {
            format!(
                "sed -i.bak 's/{fp1}/{other}/g' '{prog_path}' && rm -f '{prog_path}.bak'; i=1; while [ $i -le 50 ]; do echo \"mid-$i\"; i=$((i+1)); done"
            )
        };
        let (rc, out, err) = run_worker("T001", file_a, &t1_rec, &t1_log, &mutate_cmd);
        let msg = format!("{out} {err}");
        assert_ne!(rc, 0, "mid-verification identity change allowed: {msg}");
        assert!(msg.contains("STATE_OWNERSHIP"), "mid-verify msg: {msg}");
        // verify-run intentionally invalidates any prior PASS receipt pre-spawn, must publish no
        // new receipt after mid-run identity revocation, and must preserve existing log bytes.
        assert!(
            !Path::new(&t1_rec).exists(),
            "mid-verification rejection must not publish a receipt"
        );
        assert_eq!(
            fs::read(&t1_log).unwrap(),
            orig_log_sentinel,
            "mid-verification rejection mutated log"
        );
        // Ensure zero leftover temp spool files inside evidence/.
        let ev_dir = h.run_dir.join("evidence");
        for ent in fs::read_dir(&ev_dir).unwrap() {
            let name = ent.unwrap().file_name().to_string_lossy().into_owned();
            assert!(
                !name.contains(".tmp"),
                "leftover spool file in evidence/: {name}"
            );
        }

        // Negative: duplicate active dispatch records for the same task on the same worker_root.
        fs::write(&t1_rec, &orig_rec_bytes).unwrap();
        h.write_progress(&format!(
            "{}{t1_row}{t2_row}",
            h.progress_header(&base, "1")
        ));
        let dup_disp = h.run_dir.join("dispatches/t001__w1dup__00000000.dispatch");
        write_lf(
            &dup_disp,
            &format!(
                "schema=b3-dispatch-v1\nstate=active\ntask_id=T001\nagent_id=w1dup\ndispatch_plan_version=1\ndispatch_fingerprint={fp1}\nmode=SHARED_DISJOINT_WRITES\nworker_root={root}\nbase_sha={base}\nwrite_paths={file_a}\nread_paths=none\nstage=execution\nrecorded_at_utc=2026-12-21T00:00:00Z\nexit_outcome=none\nexited_at_utc=none\n"
            ),
        );
        let (rc, out, err) = run_worker("T001", file_a, &t1_rec, &t1_log, "echo should_not_run");
        assert_ne!(rc, 0, "duplicate active dispatch allowed: {out} {err}");
        assert!(format!("{out} {err}").contains("STATE_OWNERSHIP"));
        assert_eq!(fs::read(&t1_rec).unwrap(), orig_rec_bytes);
        assert_eq!(fs::read(&t1_log).unwrap(), orig_log_sentinel);
    }

    // Part B: Research-ship namespace — contradictory and invalid research stages.
    {
        let h = RunHarness::new("pr102-r3-sib-r301-res", "research-ship");
        let file = "docs/u1.md";
        let base = h.commit_file(file, "# u1\n", "seed u1");
        let root = h.repo_str();
        let fp = "d".repeat(64);
        let (rc, out, err) = h.dispatch_with_stage("U001", "rw1", "1", &fp, "C", file);
        assert_eq!(rc, 0, "{out} {err}");
        let rec = h.receipt_path("U001");
        let log = format!("{rec}.log");

        let run_u1 = || {
            h.b3_with_env(
                &[
                    "guard",
                    "verify-run",
                    "--repo-root",
                    &root,
                    "--task-id",
                    "U001",
                    "--verify-cmd",
                    "echo ok",
                    "--relevant-paths",
                    file,
                    "--receipt-path",
                    &rec,
                    "--log-path",
                    &log,
                ],
                &[("B3_SUBAGENT", "1")],
                &[],
            )
        };
        let header = h.research_progress_header(&base, "1");
        for (label, stage_val) in [("mismatched stage G vs C", "G"), ("invalid stage Z", "Z")] {
            let row = progress_row(
                "U001",
                "in_progress",
                "SHARED_DISJOINT_WRITES",
                &root,
                &base,
                file,
                "none",
                "pending",
                "pending",
                "pending",
                &fp,
                "rw1",
                "1",
                &fp,
            )
            .replace(
                "| U001 | in_progress | execution |",
                &format!("| U001 | in_progress | {stage_val} |"),
            );
            h.write_progress(&format!("{header}{row}"));
            let (rc, out, err) = run_u1();
            assert_ne!(rc, 0, "research {label} allowed: {out} {err}");
            assert!(format!("{out} {err}").contains("STATE_OWNERSHIP"));
            assert!(!Path::new(&rec).exists() && !Path::new(&log).exists());
        }

        // Positive: matching research stage C succeeds.
        let ok_row = progress_row(
            "U001",
            "in_progress",
            "SHARED_DISJOINT_WRITES",
            &root,
            &base,
            file,
            "none",
            "pending",
            "pending",
            "pending",
            &fp,
            "rw1",
            "1",
            &fp,
        )
        .replace(
            "| U001 | in_progress | execution |",
            "| U001 | in_progress | C |",
        );
        h.write_progress(&format!("{header}{ok_row}"));
        let (rc, out, err) = run_u1();
        assert_eq!(rc, 0, "matching research stage C failed: {out} {err}");
        assert!(Path::new(&rec).is_file());

        // Negative: tampered dispatch record stage=Z even with no progress.md row fails closed.
        let _ = fs::remove_file(h.run_dir.join("progress.md"));
        let disp_dir = h.run_dir.join("dispatches");
        for ent in fs::read_dir(&disp_dir).unwrap() {
            let p = ent.unwrap().path();
            if p.extension().and_then(|s| s.to_str()) == Some("dispatch") {
                let raw = fs::read_to_string(&p).unwrap();
                write_lf(&p, &raw.replace("stage=C\n", "stage=Z\n"));
            }
        }
        let prev_rec = fs::read(&rec).unwrap();
        let (rc, out, err) = run_u1();
        assert_ne!(rc, 0, "tampered dispatch stage=Z allowed: {out} {err}");
        assert!(format!("{out} {err}").contains("STATE_OWNERSHIP"));
        assert_eq!(fs::read(&rec).unwrap(), prev_rec);
    }
}

#[test]
fn pr102_r3_sibling_r302_cross_ns_unreconciled_owner_health_run_check_prune_and_reconciled_cleanup()
{
    for ns in ["ship", "research-ship"] {
        let slug_pfx = if ns == "ship" { "ship" } else { "res" };
        let mut h = RunHarness::new(&format!("pr102-r3-sib-r302-{slug_pfx}"), ns);
        let file = "src/item.rs";
        let base = h.commit_file(file, "pub fn f() {}\n", "seed");
        let owner = h.add_worktree(
            &format!("owner-{slug_pfx}"),
            &format!("feat/r302-owner-{slug_pfx}"),
        );
        let worker = h.add_worktree(
            &format!("worker-{slug_pfx}"),
            &format!("feat/r302-worker-{slug_pfx}"),
        );
        let _control = h.add_worktree(
            &format!("control-{slug_pfx}"),
            &format!("feat/r302-control-{slug_pfx}"),
        );
        let (owner_id, owner_dir) =
            RunHarness::create_run(&owner, &h.state_dir, ns, "offline-r302");
        let main = std::mem::replace(&mut h.repo, owner.clone());
        let main_id = std::mem::replace(&mut h.run_id, owner_id.clone());
        let main_dir = std::mem::replace(&mut h.run_dir, owner_dir.clone());
        let fp = "e".repeat(64);
        let stage = if ns == "research-ship" {
            "C"
        } else {
            "execution"
        };
        let (rc, out, err) = if ns == "research-ship" {
            let wr = worker.to_string_lossy().into_owned();
            let or = owner.to_string_lossy().into_owned();
            h.b3(&[
                "guard",
                "run-dispatch",
                "--repo-root",
                &or,
                "--namespace",
                ns,
                "--run-id",
                &h.run_id,
                "--action",
                "record",
                "--task-id",
                "U001",
                "--agent-id",
                "w1",
                "--plan-version",
                "1",
                "--fingerprint",
                &fp,
                "--stage",
                stage,
                "--mode",
                "ISOLATED_WRITES",
                "--worker-root",
                &wr,
                "--write-paths",
                file,
            ])
        } else {
            h.dispatch_record("T001", "w1", "1", &fp, "ISOLATED_WRITES", &worker, file, "")
        };
        assert_eq!(rc, 0, "[{ns}] dispatch_record failed: {out} {err}");
        let tid = if ns == "research-ship" {
            "U001"
        } else {
            "T001"
        };
        let hdr_title = if ns == "research-ship" {
            "# Research Ship Progress"
        } else {
            "# Progress"
        };
        if ns == "research-ship" {
            h.write_plan(&format!(
                "# Research Plan\n- plan_id: r302-res\n- version: 1\n\n## Units\n| id | title | deps | scope | verify |\n|---|---|---|---|---|\n| U001 | Offline owner unit | - | {file} | echo ok |\n"
            ));
        } else {
            h.write_plan(&ship_plan(
                "Offline owner plan",
                "1",
                &[("T001", "", file, "offline owner task")],
            ));
        }
        h.write_progress(&format!(
            "{hdr_title}\n- run_id: {owner_id}\n- run_status: PASS\n"
        ));
        h.repo = main;
        h.run_id = main_id;
        h.run_dir = main_dir;

        // Locate owner's current pointer file.
        let ns_dir = owner_dir.parent().unwrap().parent().unwrap();
        let cur_dir = ns_dir.join("current");
        let owner_ptr = fs::read_dir(&cur_dir)
            .unwrap()
            .filter_map(Result::ok)
            .map(|e| e.path())
            .find(|p| fs::read_to_string(p).is_ok_and(|c| c.starts_with(&owner_id)))
            .expect("owner current pointer must exist");

        let offline = h.tmp.path.join(format!("offline-r302-{slug_pfx}"));
        let main_s = h.repo_str();
        let owner_leaf = format!("owner-{slug_pfx}");
        let worker_leaf = format!("worker-{slug_pfx}");
        let control_leaf = format!("control-{slug_pfx}");

        // 1. Active dispatch with offline owner marked PASS.
        fs::rename(&owner, &offline).unwrap();
        let h_standalone = pr102_health(&h);
        let (_, h_run_j, h_run_raw) =
            h.run_check_json(&["--run-id", &owner_id, "--include-worktrees"]);
        let (rc_ht, ho_ht, he_ht) = h.b3(&[
            "guard",
            "check-worktree",
            "--repo-root",
            &main_s,
            "--namespace",
            ns,
            "--run-id",
            &owner_id,
            "--health",
            "--format",
            "json",
        ]);
        assert!(
            rc_ht == 0 || rc_ht == 2,
            "[{ns}] targeted health failed: {ho_ht} {he_ht}"
        );
        let h_targeted = parse_json(&ho_ht).unwrap();
        let (pc, po, pe) = h.b3(&[
            "guard",
            "prune",
            "--repo-root",
            &main_s,
            "--namespace",
            ns,
            "--keep",
            "0",
        ]);
        fs::rename(&offline, &owner).unwrap();

        assert_eq!(pc, 0, "[{ns}] prune failed: {po} {pe}");
        assert!(
            owner_ptr.is_file(),
            "[{ns}] prune removed offline owner pointer while dispatch active"
        );
        assert!(
            owner_dir.is_dir(),
            "[{ns}] prune removed run dir while dispatch active"
        );
        for (mode, report, field) in [
            ("standalone-health", &h_standalone, "entries"),
            ("targeted-health", &h_targeted, "entries"),
            ("run-check", &h_run_j, "worktrees"),
        ] {
            assert!(
                !pr102_cleanup_candidate(report, field, &owner_leaf),
                "[{ns}] {mode} flagged offline owner with active dispatch: {h_run_raw}"
            );
            assert!(
                !pr102_cleanup_candidate(report, field, &worker_leaf),
                "[{ns}] {mode} flagged active worker: {h_run_raw}"
            );
            assert!(
                pr102_cleanup_candidate(report, field, &control_leaf),
                "[{ns}] {mode} hid clean integrated control: {h_run_raw}"
            );
        }

        // 2. Unreconciled progress-only claim (no .dispatch file) with offline owner marked PASS.
        let disp_dir = owner_dir.join("dispatches");
        for ent in fs::read_dir(&disp_dir).unwrap() {
            let p = ent.unwrap().path();
            if p.extension().and_then(|s| s.to_str()) == Some("dispatch") {
                fs::remove_file(p).unwrap();
            }
        }
        let unrec_row = progress_row(
            tid,
            "in_progress",
            "ISOLATED_WRITES",
            &worker.to_string_lossy(),
            &base,
            file,
            "none",
            "pending",
            "pending",
            "pending",
            &fp,
            "w1",
            "1",
            &fp,
        )
        .replace(
            &format!("| {tid} | in_progress | execution |"),
            &format!("| {tid} | in_progress | {stage} |"),
        );
        write_lf(
            &owner_dir.join("progress.md"),
            &format!(
                "{hdr_title}\n- run_id: {owner_id}\n- product_root: {}\n- run_status: PASS\n\n## Tasks\n| id | status | phase | mode | worker_root | task_base | scope | commit | verification | review | integration | task_spec_fingerprint | evidence_refs | impl_agent | dispatch_plan_version | dispatch_fingerprint |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|\n{unrec_row}",
                owner.to_string_lossy()
            ),
        );
        fs::rename(&owner, &offline).unwrap();
        let h_unrec = pr102_health(&h);
        let (_, rc_unrec_j, _) = h.run_check_json(&["--run-id", &owner_id, "--include-worktrees"]);
        let (pc_u, po_u, pe_u) = h.b3(&[
            "guard",
            "prune",
            "--repo-root",
            &main_s,
            "--namespace",
            ns,
            "--keep",
            "0",
        ]);
        fs::rename(&offline, &owner).unwrap();

        assert_eq!(pc_u, 0, "[{ns}] prune (unreconciled) failed: {po_u} {pe_u}");
        assert!(
            owner_ptr.is_file(),
            "[{ns}] prune removed offline owner pointer for unreconciled row"
        );
        assert!(
            owner_dir.is_dir(),
            "[{ns}] prune removed run dir for unreconciled row"
        );
        assert!(
            !pr102_cleanup_candidate(&h_unrec, "entries", &owner_leaf),
            "[{ns}] standalone health flagged offline owner for unreconciled row"
        );
        assert!(
            !pr102_cleanup_candidate(&rc_unrec_j, "worktrees", &owner_leaf),
            "[{ns}] run-check flagged offline owner for unreconciled row"
        );

        // 3. Reconciled cleanup positive control: once progress.md is clean PASS with zero
        // active/unreconciled rows and owner is disconnected, owner & clean worker become
        // eligible for cleanup and prune removes the stale pointer + idle PASS run.
        write_lf(
            &owner_dir.join("progress.md"),
            &format!("{hdr_title}\n- run_id: {owner_id}\n- run_status: PASS\n"),
        );
        fs::rename(&owner, &offline).unwrap();
        let h_clean = pr102_health(&h);
        let (_, rc_clean_j, rc_clean_raw) =
            h.run_check_json(&["--run-id", &owner_id, "--include-worktrees"]);
        assert!(
            pr102_cleanup_candidate(&h_clean, "entries", &owner_leaf),
            "[{ns}] reconciled offline owner should be cleanup_candidate in health"
        );
        assert!(
            pr102_cleanup_candidate(&h_clean, "entries", &worker_leaf),
            "[{ns}] reconciled clean worker should be cleanup_candidate in health"
        );
        assert!(
            pr102_cleanup_candidate(&rc_clean_j, "worktrees", &owner_leaf),
            "[{ns}] reconciled offline owner should be cleanup_candidate in run-check: {rc_clean_raw}"
        );
        let (pc_c, po_c, pe_c) = h.b3(&[
            "guard",
            "prune",
            "--repo-root",
            &main_s,
            "--namespace",
            ns,
            "--keep",
            "0",
        ]);
        fs::rename(&offline, &owner).unwrap();
        assert_eq!(pc_c, 0, "[{ns}] prune (reconciled) failed: {po_c} {pe_c}");
        assert!(
            !owner_ptr.exists(),
            "[{ns}] reconciled stale pointer should be pruned"
        );
        assert!(
            !owner_dir.exists(),
            "[{ns}] reconciled idle PASS run should be pruned"
        );
    }
}

#[test]
fn pr102_r3_review_fixes_s1_unattributed_inline_and_s4_pending_contradiction() {
    let h = RunHarness::new("pr102-r3-rev-s1s4", "ship");
    let file = "src/item.rs";
    let base = h.commit_file(file, "pub fn f() {}\n", "seed");
    let root = h.repo_str();
    let fp = "a".repeat(64);

    // R3-S1 / R3-F3: unattributed inline in_progress row (empty impl_agent & worker_root,
    // no .dispatch file) must block new-run from replacing current/<wt-key>.
    let inline_row = progress_row(
        "T001",
        "in_progress",
        "SEQUENTIAL",
        "none",
        &base,
        file,
        "none",
        "pending",
        "pending",
        "pending",
        &fp,
        "none",
        "none",
        "none",
    );
    h.write_progress(&format!("{}{inline_row}", h.progress_header(&base, "1")));
    let (rc, out, err) = h.b3(&[
        "guard",
        "new-run",
        "--repo-root",
        &root,
        "--slug",
        "replace-blocked",
    ]);
    assert_ne!(
        rc, 0,
        "new-run replaced run with unreconciled inline in_progress row: {out} {err}"
    );
    assert!(
        format!("{out} {err}").contains("unreconciled active ownership"),
        "{out} {err}"
    );

    // R3-S4 / R3-O3: pending row with contradicting mode/worker_root (even when impl_agent,
    // dispatch_plan_version, and dispatch_fingerprint are empty) must block worker verify-run.
    h.write_progress(&h.progress_header(&base, "1"));
    let (rc, out, err) = h.dispatch_shared("T001", "w1", "1", &fp, file);
    assert_eq!(rc, 0, "{out} {err}");
    let peer = h.add_worktree("peer-s4", "feat/r3-s4-peer");
    let rec = h.receipt_path("T001");
    let log = format!("{rec}.log");
    for (label, mode, wr) in [
        ("pending SHARED_READ_ONLY mode", "SHARED_READ_ONLY", "none"),
        (
            "pending mismatched worker_root",
            "SHARED_DISJOINT_WRITES",
            peer.to_str().unwrap(),
        ),
    ] {
        let p_row = progress_row(
            "T001", "pending", mode, wr, &base, file, "none", "pending", "pending", "pending", &fp,
            "none", "none", "none",
        );
        h.write_progress(&format!("{}{p_row}", h.progress_header(&base, "1")));
        let (vc, vo, ve) = h.b3_with_env(
            &[
                "guard",
                "verify-run",
                "--repo-root",
                &root,
                "--task-id",
                "T001",
                "--verify-cmd",
                "echo ok",
                "--relevant-paths",
                file,
                "--receipt-path",
                &rec,
                "--log-path",
                &log,
            ],
            &[("B3_SUBAGENT", "1")],
            &[],
        );
        assert_ne!(vc, 0, "{label} unexpectedly allowed: {vo} {ve}");
        assert!(
            format!("{vo} {ve}").contains("STATE_OWNERSHIP"),
            "{label}: {vo} {ve}"
        );
        assert!(!Path::new(&rec).exists() && !Path::new(&log).exists());
    }

    // Positive control: pre-flush pending row with empty dispatch identity & no conflict succeeds.
    let clean_pending = progress_row(
        "T001",
        "pending",
        "SHARED_DISJOINT_WRITES",
        &root,
        &base,
        file,
        "none",
        "pending",
        "pending",
        "pending",
        &fp,
        "none",
        "none",
        "none",
    );
    h.write_progress(&format!("{}{clean_pending}", h.progress_header(&base, "1")));
    let (vc, vo, ve) = h.b3_with_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &root,
            "--task-id",
            "T001",
            "--verify-cmd",
            "echo ok",
            "--relevant-paths",
            file,
            "--receipt-path",
            &rec,
        ],
        &[("B3_SUBAGENT", "1")],
        &[],
    );
    assert_eq!(vc, 0, "clean pre-flush pending row failed: {vo} {ve}");
    assert!(Path::new(&rec).is_file());
}

fn r4_shell_quote_posix(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\"'\"'"))
}

fn r4_ps_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

#[test]
fn pr102_r4_01_reassigned_task_blocks_stale_verification_across_lifecycle() {
    let b3 = common::b3_bin();
    let bh = RunHarness::b3_home_str();
    let file_a = "src/a.rs";
    let file_b = "src/b.rs";
    let file_c = "src/c.rs";
    let fp1 = "a".repeat(64);
    let fp2 = "b".repeat(64);
    let fp_b = "c".repeat(64);
    let fp_c = "d".repeat(64);

    let verbose_cmd = if cfg!(windows) {
        "1..40 | ForEach-Object { Write-Output \"line-$_\" }"
    } else {
        "i=1; while [ $i -le 40 ]; do echo \"line-$i\"; i=$((i+1)); done"
    };

    // Helper closure to build a cross-platform command that exits w1, dispatches w2 on the same
    // worktree, optionally flushes progress.md for w2, runs w2's verbose verify-run, then emits >40 lines.
    let make_reassign_cmd = |h: &RunHarness,
                             base: &str,
                             new_pv: &str,
                             new_fp: &str,
                             flush_progress: bool,
                             receipt: &str,
                             log: &str,
                             tag: &str| {
        let root = h.repo_str();
        let state = h.state_dir.to_string_lossy().into_owned();
        let prog_path = h.run_dir.join("progress.md");
        let w2_prog_file = h.tmp.path.join(format!("w2-prog-{tag}.md"));
        if flush_progress {
            let w2_row = progress_row(
                "T001",
                "in_progress",
                "SHARED_DISJOINT_WRITES",
                &root,
                base,
                file_a,
                "none",
                "pending",
                "pending",
                "pending",
                new_fp,
                "w2",
                new_pv,
                new_fp,
            );
            write_lf(
                &w2_prog_file,
                &format!("{}{w2_row}", h.progress_header(base, new_pv)),
            );
        }
        let w2_prog_s = w2_prog_file.to_string_lossy().into_owned();
        let prog_s = prog_path.to_string_lossy().into_owned();
        if cfg!(windows) {
            let copy_prog = if flush_progress {
                format!(
                    "Copy-Item -Force {} {}\n",
                    r4_ps_quote(&w2_prog_s),
                    r4_ps_quote(&prog_s)
                )
            } else {
                String::new()
            };
            format!(
                concat!(
                    "$b3 = {b3}\n",
                    "$env:B3_STATE_DIR = {state}\n",
                    "$env:B3_HOME = {bh}\n",
                    "Remove-Item Env:B3_SUBAGENT -ErrorAction SilentlyContinue\n",
                    "Remove-Item Env:B3_PR_MUTATION_ROLE -ErrorAction SilentlyContinue\n",
                    "& $b3 guard run-dispatch --repo-root {root} --namespace ship --run-id {run_id} --action exit --task-id T001 --agent-id w1 --host-confirmed --outcome cancelled | Out-Null\n",
                    "if ($LASTEXITCODE -ne 0) {{ exit 91 }}\n",
                    "& $b3 guard run-dispatch --repo-root {root} --namespace ship --run-id {run_id} --action record --task-id T001 --agent-id w2 --plan-version {new_pv} --fingerprint {new_fp} --mode SHARED_DISJOINT_WRITES --worker-root {root} --write-paths {file_a} | Out-Null\n",
                    "if ($LASTEXITCODE -ne 0) {{ exit 92 }}\n",
                    "{copy_prog}",
                    "$env:B3_SUBAGENT = '1'\n",
                    "& $b3 guard verify-run --repo-root {root} --task-id T001 --attempt-id T001#2 --verify-cmd {vcmd} --relevant-paths {file_a} --receipt-path {receipt} --log-path {log} | Out-Null\n",
                    "if ($LASTEXITCODE -ne 0) {{ exit 93 }}\n",
                    "1..45 | ForEach-Object {{ Write-Output \"stale-w1-$_\" }}\n"
                ),
                b3 = r4_ps_quote(b3),
                state = r4_ps_quote(&state),
                bh = r4_ps_quote(&bh),
                root = r4_ps_quote(&root),
                run_id = r4_ps_quote(&h.run_id),
                new_pv = r4_ps_quote(new_pv),
                new_fp = r4_ps_quote(new_fp),
                file_a = r4_ps_quote(file_a),
                copy_prog = copy_prog,
                vcmd = r4_ps_quote(verbose_cmd),
                receipt = r4_ps_quote(receipt),
                log = r4_ps_quote(log),
            )
        } else {
            let copy_prog = if flush_progress {
                format!(
                    "cp {} {}\n",
                    r4_shell_quote_posix(&w2_prog_s),
                    r4_shell_quote_posix(&prog_s)
                )
            } else {
                String::new()
            };
            let script_path = h.tmp.path.join(format!("reassign-{tag}.sh"));
            let script = format!(
                concat!(
                    "#!/bin/sh\nset -e\n",
                    "B3={b3}\n",
                    "export B3_STATE_DIR={state}\n",
                    "export B3_HOME={bh}\n",
                    "unset B3_SUBAGENT B3_PR_MUTATION_ROLE\n",
                    "\"$B3\" guard run-dispatch --repo-root {root} --namespace ship --run-id {run_id} --action exit --task-id T001 --agent-id w1 --host-confirmed --outcome cancelled >/dev/null\n",
                    "\"$B3\" guard run-dispatch --repo-root {root} --namespace ship --run-id {run_id} --action record --task-id T001 --agent-id w2 --plan-version {new_pv} --fingerprint {new_fp} --mode SHARED_DISJOINT_WRITES --worker-root {root} --write-paths {file_a} >/dev/null\n",
                    "{copy_prog}",
                    "B3_SUBAGENT=1 \"$B3\" guard verify-run --repo-root {root} --task-id T001 --attempt-id T001#2 --verify-cmd {vcmd} --relevant-paths {file_a} --receipt-path {receipt} --log-path {log} >/dev/null\n",
                    "i=1; while [ $i -le 45 ]; do echo \"stale-w1-$i\"; i=$((i+1)); done\n"
                ),
                b3 = r4_shell_quote_posix(b3),
                state = r4_shell_quote_posix(&state),
                bh = r4_shell_quote_posix(&bh),
                root = r4_shell_quote_posix(&root),
                run_id = r4_shell_quote_posix(&h.run_id),
                new_pv = r4_shell_quote_posix(new_pv),
                new_fp = r4_shell_quote_posix(new_fp),
                file_a = r4_shell_quote_posix(file_a),
                copy_prog = copy_prog,
                vcmd = r4_shell_quote_posix(verbose_cmd),
                receipt = r4_shell_quote_posix(receipt),
                log = r4_shell_quote_posix(log),
            );
            write_lf(&script_path, &script);
            format!(
                "sh {}",
                r4_shell_quote_posix(&script_path.to_string_lossy())
            )
        }
    };

    // Case 1: Identical-fingerprint reassignment (flushed AND pre-flush without progress row).
    for (label, flush_progress) in [("same-fp-flushed", true), ("same-fp-preflush", false)] {
        let h = RunHarness::new(&format!("pr102-r4-01-{label}"), "ship");
        let base = h.commit_file(file_a, "pub fn a() {}\n", "seed a");
        let root = h.repo_str();
        let (rc, out, err) = h.dispatch_shared("T001", "w1", "1", &fp1, file_a);
        assert_eq!(rc, 0, "{label}: {out} {err}");
        if flush_progress {
            let w1_row = progress_row(
                "T001",
                "in_progress",
                "SHARED_DISJOINT_WRITES",
                &root,
                &base,
                file_a,
                "none",
                "pending",
                "pending",
                "pending",
                &fp1,
                "w1",
                "1",
                &fp1,
            );
            h.write_progress(&format!("{}{w1_row}", h.progress_header(&base, "1")));
        }
        let rec = h.receipt_path("T001");
        let log = format!("{rec}.log");
        let cmd = make_reassign_cmd(&h, &base, "1", &fp1, flush_progress, &rec, &log, label);
        let (rc, out, err) = h.b3_with_env(
            &[
                "guard",
                "verify-run",
                "--repo-root",
                &root,
                "--task-id",
                "T001",
                "--verify-cmd",
                &cmd,
                "--relevant-paths",
                file_a,
                "--receipt-path",
                &rec,
                "--log-path",
                &log,
            ],
            &[("B3_SUBAGENT", "1")],
            &[],
        );
        let msg = format!("{out} {err}");
        assert_ne!(rc, 0, "{label}: stale w1 must fail: {msg}");
        assert!(
            msg.contains("STATE_OWNERSHIP"),
            "{label}: expected STATE_OWNERSHIP, got: {msg}"
        );
        assert!(Path::new(&rec).is_file(), "{label}: w2 receipt missing");
        assert!(Path::new(&log).is_file(), "{label}: w2 log missing");
        let log_body = fs::read_to_string(&log).unwrap();
        assert!(
            log_body.contains("line-40") && !log_body.contains("stale-w1-"),
            "{label}: stale w1 overwrote w2 log: {log_body}"
        );
    }

    // Case 2: Changed-fingerprint & plan_version reassignment + valid retry by w2.
    {
        let h = RunHarness::new("pr102-r4-01-changed-fp", "ship");
        let base = h.commit_file(file_a, "pub fn a() {}\n", "seed a");
        let root = h.repo_str();
        let (rc, out, err) = h.dispatch_shared("T001", "w1", "1", &fp1, file_a);
        assert_eq!(rc, 0, "{out} {err}");
        let rec = h.receipt_path("T001");
        let log = format!("{rec}.log");
        let cmd = make_reassign_cmd(&h, &base, "2", &fp2, false, &rec, &log, "changed-fp");
        let (rc, out, err) = h.b3_with_env(
            &[
                "guard",
                "verify-run",
                "--repo-root",
                &root,
                "--task-id",
                "T001",
                "--verify-cmd",
                &cmd,
                "--relevant-paths",
                file_a,
                "--receipt-path",
                &rec,
                "--log-path",
                &log,
            ],
            &[("B3_SUBAGENT", "1")],
            &[],
        );
        let msg = format!("{out} {err}");
        assert_ne!(rc, 0, "changed-fp: stale w1 must fail: {msg}");
        assert!(msg.contains("STATE_OWNERSHIP"), "changed-fp: {msg}");
        let log_body = fs::read_to_string(&log).unwrap();
        assert!(
            log_body.contains("line-40") && !log_body.contains("stale-w1-"),
            "changed-fp: stale w1 overwrote w2 log: {log_body}"
        );
        // Valid retry by w2 succeeds (with explicit attempt identity on reused worktree).
        let (rc2, out2, err2) = h.b3_with_env(
            &[
                "guard",
                "verify-run",
                "--repo-root",
                &root,
                "--task-id",
                "T001",
                "--attempt-id",
                "T001#2",
                "--verify-cmd",
                verbose_cmd,
                "--relevant-paths",
                file_a,
                "--receipt-path",
                &rec,
                "--log-path",
                &log,
            ],
            &[("B3_SUBAGENT", "1")],
            &[],
        );
        assert_eq!(rc2, 0, "w2 retry failed: {out2} {err2}");
    }

    // Case 3: Reuse-from fallback-to-fresh-execution with reassignment mid-run.
    {
        let h = RunHarness::new("pr102-r4-01-reuse", "ship");
        let base = h.commit_file(file_a, "pub fn a() {}\n", "seed a");
        let root = h.repo_str();
        let other_wt = h.add_worktree("other-r4", "feat/pr102-r4-other");
        let other_wt_s = other_wt.to_string_lossy().into_owned();
        let (_other_id, other_dir) =
            RunHarness::create_run(&other_wt, &h.state_dir, "ship", "other");
        let stale_src = other_dir.join("evidence/T001.verify");
        let stale_src_s = stale_src.to_string_lossy().into_owned();
        // Run a different command in other_dir so reuse-from misses and falls back to fresh exec.
        let (rc, out, err) = h.b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            &other_wt_s,
            "--task-id",
            "T001",
            "--verify-cmd",
            "echo other",
            "--relevant-paths",
            file_a,
            "--receipt-path",
            &stale_src_s,
        ]);
        assert_eq!(rc, 0, "{out} {err}");
        let (rc, out, err) = h.dispatch_shared("T001", "w1", "1", &fp1, file_a);
        assert_eq!(rc, 0, "{out} {err}");
        let rec = h.receipt_path("T001");
        let log = format!("{rec}.log");
        let cmd = make_reassign_cmd(&h, &base, "1", &fp1, false, &rec, &log, "reuse");
        let (rc, out, err) = h.b3_with_env(
            &[
                "guard",
                "verify-run",
                "--repo-root",
                &root,
                "--task-id",
                "T001",
                "--verify-cmd",
                &cmd,
                "--relevant-paths",
                file_a,
                "--receipt-path",
                &rec,
                "--log-path",
                &log,
                "--reuse-from",
                &stale_src_s,
            ],
            &[("B3_SUBAGENT", "1")],
            &[],
        );
        let msg = format!("{out} {err}");
        assert_ne!(rc, 0, "reuse: stale w1 must fail: {msg}");
        assert!(msg.contains("STATE_OWNERSHIP"), "reuse: {msg}");
        let log_body = fs::read_to_string(&log).unwrap();
        assert!(
            log_body.contains("line-40") && !log_body.contains("stale-w1-"),
            "reuse: stale w1 overwrote w2 log: {log_body}"
        );
    }

    // Case 4: Positive controls — parent, selective replan, pre-flush -> flushed transition,
    // and concurrent workers + run-dispatch during an in-flight verify-run.
    {
        let h = RunHarness::new("pr102-r4-01-positive", "ship");
        let base = h.commit_file(file_a, "pub fn a() {}\n", "seed a");
        h.commit_file(file_b, "pub fn b() {}\n", "seed b");
        h.commit_file(file_c, "pub fn c() {}\n", "seed c");
        write_lf(
            &h.repo.join(".b3/config.toml"),
            "[parallel]\nmax_concurrency = 4\n",
        );
        let root = h.repo_str();
        let state = h.state_dir.to_string_lossy().into_owned();
        let (rc, out, err) = h.dispatch_shared("T001", "w1", "1", &fp1, file_a);
        assert_eq!(rc, 0, "{out} {err}");
        let (rc, out, err) = h.dispatch_shared("T002", "w2", "1", &fp_b, file_b);
        assert_eq!(rc, 0, "{out} {err}");

        // 4a. Parent succeeds.
        let p_rec = h.receipt_path("T001");
        let (rc, out, err) = h.b3_with_env(
            &[
                "guard",
                "verify-run",
                "--repo-root",
                &root,
                "--task-id",
                "T001",
                "--verify-cmd",
                "echo parent_ok",
                "--relevant-paths",
                file_a,
                "--receipt-path",
                &p_rec,
            ],
            &[],
            &["B3_SUBAGENT", "B3_PR_MUTATION_ROLE"],
        );
        assert_eq!(rc, 0, "parent failed: {out} {err}");

        // 4b. Selective replan: header bumped to 2 while T002 stays on dispatch_plan_version=1.
        let t2_row = progress_row(
            "T002",
            "in_progress",
            "SHARED_DISJOINT_WRITES",
            &root,
            &base,
            file_b,
            "none",
            "pending",
            "pending",
            "pending",
            &fp_b,
            "w2",
            "1",
            &fp_b,
        );
        h.write_progress(&format!("{}{t2_row}", h.progress_header(&base, "2")));
        let t2_rec = h.receipt_path("T002");
        let (rc, out, err) = h.b3_with_env(
            &[
                "guard",
                "verify-run",
                "--repo-root",
                &root,
                "--task-id",
                "T002",
                "--verify-cmd",
                "echo replan_ok",
                "--relevant-paths",
                file_b,
                "--receipt-path",
                &t2_rec,
            ],
            &[("B3_SUBAGENT", "1")],
            &[],
        );
        assert_eq!(rc, 0, "selective replan failed: {out} {err}");

        // 4c. Pre-flush -> flushed transition for the SAME dispatch succeeds.
        let _ = fs::remove_file(h.run_dir.join("progress.md"));
        let flush_file = h.tmp.path.join("t1-flushed.md");
        let t1_row = progress_row(
            "T001",
            "in_progress",
            "SHARED_DISJOINT_WRITES",
            &root,
            &base,
            file_a,
            "none",
            "pending",
            "pending",
            "pending",
            &fp1,
            "w1",
            "1",
            &fp1,
        );
        write_lf(
            &flush_file,
            &format!("{}{t1_row}{t2_row}", h.progress_header(&base, "1")),
        );
        let prog_path = h.run_dir.join("progress.md");
        let flush_cmd = if cfg!(windows) {
            format!(
                "Copy-Item -Force {} {}; Write-Output flushed_ok",
                r4_ps_quote(&flush_file.to_string_lossy()),
                r4_ps_quote(&prog_path.to_string_lossy()),
            )
        } else {
            format!(
                "cp {} {} && echo flushed_ok",
                r4_shell_quote_posix(&flush_file.to_string_lossy()),
                r4_shell_quote_posix(&prog_path.to_string_lossy()),
            )
        };
        let (rc, out, err) = h.b3_with_env(
            &[
                "guard",
                "verify-run",
                "--repo-root",
                &root,
                "--task-id",
                "T001",
                "--verify-cmd",
                &flush_cmd,
                "--relevant-paths",
                file_a,
                "--receipt-path",
                &p_rec,
            ],
            &[("B3_SUBAGENT", "1")],
            &[],
        );
        assert_eq!(rc, 0, "pre-flush->flushed failed: {out} {err}");

        // 4d. Independent concurrent workers + run-dispatch for T003 during in-flight verify-run
        // (proves no repo-wide lock is held while verify_cmd runs).
        let started_flag = h.tmp.path.join("t1-started.flag");
        let go_flag = h.tmp.path.join("t1-go.flag");
        let slow_cmd = if cfg!(windows) {
            format!(
                "Set-Content -Path {} -Value '1'; while (-not (Test-Path {})) {{ Start-Sleep -Milliseconds 25 }}; Write-Output t1_concurrent_ok",
                r4_ps_quote(&started_flag.to_string_lossy()),
                r4_ps_quote(&go_flag.to_string_lossy()),
            )
        } else {
            format!(
                "echo 1 > {}; while [ ! -f {} ]; do sleep 0.025; done; echo t1_concurrent_ok",
                r4_shell_quote_posix(&started_flag.to_string_lossy()),
                r4_shell_quote_posix(&go_flag.to_string_lossy()),
            )
        };
        let root_t1 = root.clone();
        let state_t1 = state.clone();
        let p_rec_t1 = p_rec.clone();
        let t1_thread = std::thread::spawn(move || {
            run_b3_env_combined(
                &[
                    "guard",
                    "verify-run",
                    "--repo-root",
                    &root_t1,
                    "--task-id",
                    "T001",
                    "--verify-cmd",
                    &slow_cmd,
                    "--relevant-paths",
                    file_a,
                    "--receipt-path",
                    &p_rec_t1,
                ],
                None,
                &[("B3_STATE_DIR", state_t1.as_str()), ("B3_SUBAGENT", "1")],
                &[],
            )
        });
        let wait_start = std::time::Instant::now();
        while !started_flag.exists() && wait_start.elapsed() < std::time::Duration::from_secs(10) {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(started_flag.exists(), "T001 verify_cmd did not start");

        // While T001 verify_cmd is running, T002 verify-run and T003 run-dispatch both succeed.
        let (rc_t2, out_t2, err_t2) = h.b3_with_env(
            &[
                "guard",
                "verify-run",
                "--repo-root",
                &root,
                "--task-id",
                "T002",
                "--verify-cmd",
                "echo t2_concurrent_ok",
                "--relevant-paths",
                file_b,
                "--receipt-path",
                &t2_rec,
            ],
            &[("B3_SUBAGENT", "1")],
            &[],
        );
        let (rc_t3, out_t3, err_t3) = h.dispatch_shared("T003", "w3", "1", &fp_c, file_c);
        write_lf(&go_flag, "go\n");
        let (rc_t1, out_t1, err_t1) = t1_thread.join().unwrap();
        assert_eq!(rc_t2, 0, "concurrent T002 failed: {out_t2} {err_t2}");
        assert_eq!(
            rc_t3, 0,
            "concurrent T003 dispatch failed: {out_t3} {err_t3}"
        );
        assert_eq!(rc_t1, 0, "concurrent T001 failed: {out_t1} {err_t1}");
    }
}

#[test]
fn pr102_r4_02_contradictory_active_dispatch_phases_rejected_consistently() {
    // Part A: Ship namespace (empty dispatch stage, no flushed task row, Active Dispatch variants).
    {
        let h = RunHarness::new("pr102-r4-02-ship", "ship");
        let file_a = "src/a.rs";
        let file_b = "src/b.rs";
        let base = h.commit_file(file_a, "pub fn a() {}\n", "seed a");
        h.commit_file(file_b, "pub fn b() {}\n", "seed b");
        write_lf(
            &h.repo.join(".b3/config.toml"),
            "[parallel]\nmax_concurrency = 4\n",
        );
        h.write_plan(&ship_plan(
            "R4-02 plan",
            "1",
            &[
                ("T001", "", file_a, "task a"),
                ("T002", "", file_b, "task b"),
            ],
        ));
        let root = h.repo_str();
        let fp1 = h.task_fp("T001");
        let fp2 = h.task_fp("T002");
        let (rc, out, err) = h.dispatch_shared("T001", "w1", "1", &fp1, file_a);
        assert_eq!(rc, 0, "{out} {err}");
        let rec = h.receipt_path("T001");
        let log = format!("{rec}.log");
        let active_hdr = "\n## Active dispatch\n| work_id | phase | subagent_id | dispatch_plan_version | dispatch_fingerprint | read_paths | write_paths |\n|---|---|---|---|---|---|---|\n";

        let assert_rejected_everywhere = |label: &str, prog_body: &str| {
            h.write_progress(prog_body);
            let (vc, vo, ve) = h.b3_with_env(
                &[
                    "guard",
                    "verify-run",
                    "--repo-root",
                    &root,
                    "--task-id",
                    "T001",
                    "--verify-cmd",
                    "echo should_not_run",
                    "--relevant-paths",
                    file_a,
                    "--receipt-path",
                    &rec,
                    "--log-path",
                    &log,
                ],
                &[("B3_SUBAGENT", "1")],
                &[],
            );
            assert_ne!(vc, 0, "{label}: verify-run allowed: {vo} {ve}");
            assert!(
                format!("{vo} {ve}").contains("STATE_OWNERSHIP"),
                "{label}: verify-run msg: {vo} {ve}"
            );
            assert!(
                !Path::new(&rec).exists() && !Path::new(&log).exists(),
                "{label}: wrote artifact"
            );

            let (dc, do_, de) = h.dispatch_shared("T002", "w2", "1", &fp2, file_b);
            assert_ne!(dc, 0, "{label}: recovery allowed dispatch: {do_} {de}");
            assert!(
                format!("{do_} {de}").contains("DISPATCH_RECOVERY_REQUIRED"),
                "{label}: dispatch msg: {do_} {de}"
            );

            let (rc_code, rc_json, rc_raw) = h.run_check_json(&[]);
            assert_ne!(rc_code, 0, "{label}: run-check passed: {rc_raw}");
            assert!(
                rc_raw.contains("RUN_BLOCKED") && rc_raw.contains("contradictory_active_phase(T001)"),
                "{label}: run-check missing contradictory_active_phase(T001): {rc_raw} ({rc_json:?})"
            );
        };

        let hdr = h.progress_header(&base, "1");
        assert_rejected_everywhere(
            "execution then review",
            &format!(
                "{hdr}{active_hdr}| T001 | execution | w1 | 1 | {fp1} | none | {file_a} |\n| T001 | review | w1 | 1 | {fp1} | none | {file_a} |\n"
            ),
        );
        assert_rejected_everywhere(
            "reordered review then execution",
            &format!(
                "{hdr}{active_hdr}| T001 | review | w1 | 1 | {fp1} | none | {file_a} |\n| T001 | execution | w1 | 1 | {fp1} | none | {file_a} |\n"
            ),
        );
        assert_rejected_everywhere(
            "interspersed none rows with conflict",
            &format!(
                "{hdr}{active_hdr}| T001 | none | w1 | 1 | {fp1} | none | {file_a} |\n| T001 | execution | w1 | 1 | {fp1} | none | {file_a} |\n| T001 | none | w1 | 1 | {fp1} | none | {file_a} |\n| T001 | review | w1 | 1 | {fp1} | none | {file_a} |\n"
            ),
        );
        let pending_exec = progress_row(
            "T001",
            "pending",
            "SHARED_DISJOINT_WRITES",
            &root,
            &base,
            file_a,
            "none",
            "pending",
            "pending",
            "pending",
            &fp1,
            "w1",
            "1",
            &fp1,
        );
        assert_rejected_everywhere(
            "pending execution vs active dispatch review",
            &format!(
                "{hdr}{pending_exec}{active_hdr}| T001 | review | w1 | 1 | {fp1} | none | {file_a} |\n"
            ),
        );

        // Positive controls: pre-flush empty, missing phase (none), duplicate consistent phase,
        // and none + duplicate consistent execution rows.
        for (label, active_tbl) in [
            ("pre-flush no active rows", String::new()),
            (
                "missing phase none",
                format!("{active_hdr}| T001 | none | w1 | 1 | {fp1} | none | {file_a} |\n"),
            ),
            (
                "duplicate consistent execution",
                format!(
                    "{active_hdr}| T001 | execution | w1 | 1 | {fp1} | none | {file_a} |\n| T001 | execution | w1 | 1 | {fp1} | none | {file_a} |\n"
                ),
            ),
            (
                "none plus duplicate execution",
                format!(
                    "{active_hdr}| T001 | none | w1 | 1 | {fp1} | none | {file_a} |\n| T001 | execution | w1 | 1 | {fp1} | none | {file_a} |\n| T001 | execution | w1 | 1 | {fp1} | none | {file_a} |\n"
                ),
            ),
        ] {
            let _ = fs::remove_file(&rec);
            let _ = fs::remove_file(&log);
            h.write_progress(&format!("{hdr}{active_tbl}"));
            let (vc, vo, ve) = h.b3_with_env(
                &[
                    "guard",
                    "verify-run",
                    "--repo-root",
                    &root,
                    "--task-id",
                    "T001",
                    "--verify-cmd",
                    "echo ok",
                    "--relevant-paths",
                    file_a,
                    "--receipt-path",
                    &rec,
                ],
                &[("B3_SUBAGENT", "1")],
                &[],
            );
            assert_eq!(vc, 0, "{label}: verify-run failed: {vo} {ve}");
            let (_, _, rc_raw) = h.run_check_json(&[]);
            assert!(
                !rc_raw.contains("contradictory_active_phase(T001)"),
                "{label}: false contradictory_active_phase: {rc_raw}"
            );
        }
        // Recovery gate also accepts consistent duplicate Active Dispatch rows.
        let (dc, do_, de) = h.dispatch_shared("T002", "w2", "1", &fp2, file_b);
        assert_eq!(dc, 0, "consistent rows blocked recovery: {do_} {de}");
    }

    // Part B: Research-ship namespace (conflicting and invalid Active Dispatch stages).
    {
        let h = RunHarness::new("pr102-r4-02-res", "research-ship");
        let file_a = "docs/u1.md";
        let file_b = "docs/u2.md";
        let base = h.commit_file(file_a, "# u1\n", "seed u1");
        h.commit_file(file_b, "# u2\n", "seed u2");
        write_lf(
            &h.repo.join(".b3/config.toml"),
            "[parallel]\nmax_concurrency = 4\n",
        );
        h.write_plan(&format!(
            "# Research Plan\n- plan_id: r4-02-res\n- version: 1\n\n## Units\n| id | title | deps | scope | verify |\n|---|---|---|---|---|\n| U001 | Unit 1 | - | {file_a} | echo ok |\n| U002 | Unit 2 | - | {file_b} | echo ok |\n"
        ));
        let root = h.repo_str();
        let fp1 = "d".repeat(64);
        let fp2 = "e".repeat(64);
        let (rc, out, err) = h.dispatch_with_stage("U001", "rw1", "1", &fp1, "C", file_a);
        assert_eq!(rc, 0, "{out} {err}");
        let rec = h.receipt_path("U001");
        let hdr = h.research_progress_header(&base, "1");
        let active_hdr = "\n## Active dispatch\n| work_id | phase | subagent_id | dispatch_plan_version | dispatch_fingerprint | read_paths | write_paths |\n|---|---|---|---|---|---|---|\n";

        for (label, rows, expected_rc_tag) in [
            (
                "C vs G",
                format!(
                    "| U001 | C | rw1 | 1 | {fp1} | none | {file_a} |\n| U001 | G | rw1 | 1 | {fp1} | none | {file_a} |\n"
                ),
                "contradictory_active_phase(U001)",
            ),
            (
                "C vs Z",
                format!(
                    "| U001 | C | rw1 | 1 | {fp1} | none | {file_a} |\n| U001 | Z | rw1 | 1 | {fp1} | none | {file_a} |\n"
                ),
                "invalid_research_active_phase(U001)",
            ),
        ] {
            h.write_progress(&format!("{hdr}{active_hdr}{rows}"));
            let (vc, vo, ve) = h.b3_with_env(
                &[
                    "guard",
                    "verify-run",
                    "--repo-root",
                    &root,
                    "--task-id",
                    "U001",
                    "--verify-cmd",
                    "echo should_not_run",
                    "--relevant-paths",
                    file_a,
                    "--receipt-path",
                    &rec,
                ],
                &[("B3_SUBAGENT", "1")],
                &[],
            );
            assert_ne!(vc, 0, "research {label}: verify-run allowed: {vo} {ve}");
            assert!(format!("{vo} {ve}").contains("STATE_OWNERSHIP"));

            let (dc, do_, de) = h.dispatch_with_stage("U002", "rw2", "1", &fp2, "C", file_b);
            assert_ne!(dc, 0, "research {label}: recovery allowed: {do_} {de}");
            assert!(format!("{do_} {de}").contains("DISPATCH_RECOVERY_REQUIRED"));

            let (rc_code, _, rc_raw) = h.run_check_json(&[]);
            assert_ne!(rc_code, 0, "research {label}: run-check passed: {rc_raw}");
            assert!(
                rc_raw.contains("RUN_BLOCKED") && rc_raw.contains(expected_rc_tag),
                "research {label}: expected {expected_rc_tag}, got {rc_raw}"
            );
        }
    }
}

#[test]
fn pr102_r4_03_spill_stream_in_repo_tmpdir_preserves_verification_and_mutation_detection() {
    let h = RunHarness::new("pr102-r4-03-spool", "ship");
    h.commit_file("src/lib.rs", "pub fn ok() -> i32 { 1 }\n", "seed");
    let tmp_in_repo = h.repo.join("tmp_work");
    fs::create_dir_all(&tmp_in_repo).unwrap();
    h.commit_file("tmp_work/.keep", "", "track tmp_work dir");
    let root = h.repo_str();
    let tmp_s = tmp_in_repo.to_string_lossy().into_owned();
    let state_spool = h
        .run_dir
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join(".spool");
    let rec = h.receipt_path("T001");
    let log = format!("{rec}.log");

    let env_tmp = [
        ("TMPDIR", tmp_s.as_str()),
        ("TMP", tmp_s.as_str()),
        ("TEMP", tmp_s.as_str()),
    ];

    let assert_no_leftover_spools = |label: &str| {
        for dir in [&tmp_in_repo, &state_spool] {
            if !dir.is_dir() {
                continue;
            }
            for ent in fs::read_dir(dir).unwrap() {
                let name = ent.unwrap().file_name().to_string_lossy().into_owned();
                assert!(
                    !name.starts_with("b3-spool-"),
                    "{label}: leftover spool file in {}: {name}",
                    dir.display()
                );
            }
        }
    };

    let stdout_big = if cfg!(windows) {
        "1..400 | ForEach-Object { Write-Output ('stdout-padding-' + $_ + '-' + ('x' * 70)) }"
    } else {
        "i=1; while [ $i -le 400 ]; do printf 'stdout-padding-%d-xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx\\n' \"$i\"; i=$((i+1)); done"
    };
    let stderr_big = if cfg!(windows) {
        "1..400 | ForEach-Object { [Console]::Error.WriteLine('stderr-padding-' + $_ + '-' + ('y' * 70)) }"
    } else {
        "i=1; while [ $i -le 400 ]; do printf 'stderr-padding-%d-yyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyy\\n' \"$i\" >&2; i=$((i+1)); done"
    };
    let combined_big = if cfg!(windows) {
        "1..250 | ForEach-Object { Write-Output ('out-' + $_ + '-' + ('a' * 60)); [Console]::Error.WriteLine('err-' + $_ + '-' + ('b' * 60)) }"
    } else {
        "i=1; while [ $i -le 250 ]; do printf 'out-%d-aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\\n' \"$i\"; printf 'err-%d-bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb\\n' \"$i\" >&2; i=$((i+1)); done"
    };
    let fail_big = if cfg!(windows) {
        "1..400 | ForEach-Object { Write-Output ('fail-padding-' + $_ + '-' + ('z' * 70)) }; exit 7"
    } else {
        "i=1; while [ $i -le 400 ]; do printf 'fail-padding-%d-zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz\\n' \"$i\"; i=$((i+1)); done; exit 7"
    };

    for (label, cmd) in [
        ("large-stdout", stdout_big),
        ("large-stderr", stderr_big),
        ("large-combined", combined_big),
    ] {
        let (rc, out, err) = h.b3_with_env(
            &[
                "guard",
                "verify-run",
                "--repo-root",
                &root,
                "--task-id",
                "T001",
                "--scope",
                "full",
                "--verify-cmd",
                cmd,
                "--receipt-path",
                &rec,
                "--log-path",
                &log,
            ],
            &env_tmp,
            &[],
        );
        let msg = format!("{out} {err}");
        assert_eq!(rc, 0, "{label}: expected VERIFY_PASS, got: {msg}");
        assert!(msg.contains("VERIFY_PASS:"), "{label}: {msg}");
        assert!(!msg.contains("VERIFY_INPUT_MUTATED"), "{label}: {msg}");
        assert_no_leftover_spools(label);
    }
    assert!(
        state_spool.is_dir(),
        "expected fallback spool directory {} to be created",
        state_spool.display()
    );

    // Failing command with >24 KiB output must report VERIFY_FAIL, never VERIFY_INPUT_MUTATED.
    let (rc, out, err) = h.b3_with_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &root,
            "--task-id",
            "T001",
            "--scope",
            "full",
            "--verify-cmd",
            fail_big,
            "--receipt-path",
            &rec,
            "--log-path",
            &log,
        ],
        &env_tmp,
        &[],
    );
    let msg = format!("{out} {err}");
    assert_ne!(rc, 0, "fail-big: expected non-zero");
    assert!(msg.contains("VERIFY_FAIL:"), "fail-big: {msg}");
    assert!(!msg.contains("VERIFY_INPUT_MUTATED"), "fail-big: {msg}");
    assert!(Path::new(&log).is_file(), "fail-big: log should be written");
    assert_no_leftover_spools("fail-big");

    // Concurrent verification with >24 KiB output and TMPDIR/TMP/TEMP inside repo.
    let rec1 = h.receipt_path("T001");
    let rec2 = h.receipt_path("T002");
    let state_s = h.state_dir.to_string_lossy().into_owned();
    let handles: Vec<_> = [("T001", rec1), ("T002", rec2)]
        .into_iter()
        .map(|(tid, rpath)| {
            let root_c = root.clone();
            let tmp_c = tmp_s.clone();
            let state_c = state_s.clone();
            std::thread::spawn(move || {
                run_b3_env_combined(
                    &[
                        "guard",
                        "verify-run",
                        "--repo-root",
                        &root_c,
                        "--task-id",
                        tid,
                        "--scope",
                        "full",
                        "--verify-cmd",
                        stdout_big,
                        "--receipt-path",
                        &rpath,
                    ],
                    None,
                    &[
                        ("B3_STATE_DIR", state_c.as_str()),
                        ("TMPDIR", tmp_c.as_str()),
                        ("TMP", tmp_c.as_str()),
                        ("TEMP", tmp_c.as_str()),
                    ],
                    &[],
                )
            })
        })
        .collect();
    for handle in handles {
        let (rc, out, err) = handle.join().unwrap();
        let msg = format!("{out} {err}");
        assert_eq!(rc, 0, "concurrent: {msg}");
        assert!(msg.contains("VERIFY_PASS:"), "concurrent: {msg}");
    }
    assert_no_leftover_spools("concurrent");

    // Genuine mutation detection: user-created file matching b3-spool-*.tmp MUST invalidate.
    let fake_spool = tmp_in_repo.join("b3-spool-deadbeef0123456789abcdef.tmp");
    let mutate_spool_cmd = if cfg!(windows) {
        format!(
            "Set-Content -Path {} -Value 'user-mutation'",
            r4_ps_quote(&fake_spool.to_string_lossy())
        )
    } else {
        format!(
            "echo user-mutation > {}",
            r4_shell_quote_posix(&fake_spool.to_string_lossy())
        )
    };
    let (rc, out, err) = h.b3_with_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &root,
            "--task-id",
            "T001",
            "--scope",
            "full",
            "--verify-cmd",
            &mutate_spool_cmd,
            "--receipt-path",
            &rec,
        ],
        &env_tmp,
        &[],
    );
    let _ = fs::remove_file(&fake_spool);
    assert_ne!(rc, 0, "user b3-spool-*.tmp mutation must fail");
    assert!(
        format!("{out} {err}").contains("VERIFY_INPUT_MUTATED:"),
        "expected VERIFY_INPUT_MUTATED for user b3-spool-*.tmp: {out} {err}"
    );

    // Genuine mutation detection: ordinary user file MUST invalidate.
    let user_file = tmp_in_repo.join("user.txt");
    let mutate_user_cmd = if cfg!(windows) {
        format!(
            "Set-Content -Path {} -Value 'user-mutation'",
            r4_ps_quote(&user_file.to_string_lossy())
        )
    } else {
        format!(
            "echo user-mutation > {}",
            r4_shell_quote_posix(&user_file.to_string_lossy())
        )
    };
    let (rc, out, err) = h.b3_with_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &root,
            "--task-id",
            "T001",
            "--scope",
            "full",
            "--verify-cmd",
            &mutate_user_cmd,
            "--receipt-path",
            &rec,
        ],
        &env_tmp,
        &[],
    );
    let _ = fs::remove_file(&user_file);
    assert_ne!(rc, 0, "user.txt mutation must fail");
    assert!(
        format!("{out} {err}").contains("VERIFY_INPUT_MUTATED:"),
        "expected VERIFY_INPUT_MUTATED for user.txt: {out} {err}"
    );
}

fn pr102_r5_worker_verify(
    h: &RunHarness,
    task: &str,
    file: &str,
    cmd: &str,
) -> (i32, String, String) {
    h.b3_with_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &h.repo_str(),
            "--task-id",
            task,
            "--verify-cmd",
            cmd,
            "--relevant-paths",
            file,
            "--receipt-path",
            &h.receipt_path(task),
        ],
        &[("B3_SUBAGENT", "1")],
        &[],
    )
}

#[test]
fn pr102_r5_replanned_worker_must_not_invalidate_current_parent_receipt() {
    let h = RunHarness::new("pr102-r5-replan", "ship");
    let a = "src/a.rs";
    let b = "src/b.rs";
    h.commit_file(a, "pub fn a() {}\n", "seed a");
    let base = h.commit_file(b, "pub fn b() {}\n", "seed b");
    let root = h.repo_str();
    write_lf(
        &h.repo.join(".b3/config.toml"),
        "[parallel]\nmax_concurrency = 4\n",
    );
    let plan = ship_plan(
        "Replan",
        "1",
        &[("T001", "", a, "first"), ("T002", "", b, "second")],
    );
    h.write_plan(&plan);
    let fp_a = h.task_fp("T001");
    let fp_b = h.task_fp("T002");
    for (id, agent, fp, path) in [("T001", "w1", &fp_a, a), ("T002", "w2", &fp_b, b)] {
        let (rc, out, err) = h.dispatch_shared(id, agent, "1", fp, path);
        assert_eq!(rc, 0, "{out} {err}");
    }
    // W1 still owns its reservation. Only the T001 verification contract changed.
    let next = plan
        .replace(
            "- version: 1",
            "- version: 2\n\n## Plan changes\n- Updated T001",
        )
        .replacen("- verification: echo ok", "- verification: echo current", 1);
    h.write_plan(&next);
    let new_a = h.task_fp("T001");
    assert_ne!(new_a, fp_a);
    assert_eq!(h.task_fp("T002"), fp_b);
    let changed = progress_row(
        "T001",
        "in_progress",
        "SHARED_DISJOINT_WRITES",
        &root,
        &base,
        a,
        "none",
        "pending",
        "pending",
        "pending",
        &new_a,
        "w1",
        "1",
        &fp_a,
    );
    let unchanged = active_row("T002", &root, &base, b, &fp_b, "w2");
    h.write_progress(&format!(
        "{}{changed}{unchanged}",
        h.progress_header(&base, "2")
    ));
    let spec = format!(
        "task=T001,agent=w1,version=1,fp={fp_a},mode=SHARED_DISJOINT_WRITES,worker_root={root}"
    );
    let (rc, out, err) = h.run_check_extra(
        &h.repo,
        &[
            "--accept-result",
            &spec,
            "--host-workers",
            "w1=running,w2=running",
        ],
    );
    assert_eq!(rc, 2, "{out} {err}");
    assert!(
        out.contains("RESULT_REJECT") && out.contains("STALE_ACTIVE_WRITER"),
        "{out} {err}"
    );

    let (rc, out, err) = pr102_r5_worker_verify(&h, "T002", b, "echo ok");
    assert_eq!(rc, 0, "unaffected dispatch must remain usable: {out} {err}");
    let path = h.receipt_path("T001");
    // While stale w1 (T001#1, fp_a) is still active, neither stale w1 nor parent may bind
    // current-contract proof to the invalidated active dispatch.
    let (rc, out, err) = pr102_r5_worker_verify(&h, "T001", a, "echo ok");
    assert_ne!(rc, 0, "stale active worker must fail: {out} {err}");
    assert!(
        format!("{out} {err}").contains("STATE_OWNERSHIP"),
        "expected STATE_OWNERSHIP for stale active worker: {out} {err}"
    );
    assert!(!Path::new(&path).exists(), "stale worker wrote receipt");
    let (rc, out, err) = h.verify_task(&h.repo, "T001", "echo current", a);
    assert_ne!(
        rc, 0,
        "parent must not bind new proof to stale active dispatch: {out} {err}"
    );
    assert!(
        format!("{out} {err}").contains("VERIFY_CONTRACT_MISMATCH"),
        "expected VERIFY_CONTRACT_MISMATCH while stale w1 is active: {out} {err}"
    );
    assert!(!Path::new(&path).exists(), "invalid receipt was written");

    // Once stale w1 exit is confirmed cancelled, parent verify-run produces immediately valid proof.
    let (rc, out, err) = h.dispatch_exit("T001", "w1", true, "cancelled");
    assert_eq!(rc, 0, "cancel stale w1 failed: {out} {err}");
    let (rc, out, err) = h.verify_task(&h.repo, "T001", "echo current", a);
    assert_eq!(rc, 0, "parent must succeed after w1 cancelled: {out} {err}");
    let parent_text = fs::read_to_string(&path).unwrap();
    assert!(
        parent_text.contains(&format!("contract_fingerprint={new_a}"))
            && !parent_text.contains("attempt_id="),
        "parent receipt must carry new contract_fingerprint and no attempt_id:\n{parent_text}"
    );
    let (vrc, vout, verr) = h.b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        &root,
        "--receipt-path",
        &path,
        "--relevant-paths",
        a,
    ]);
    assert_eq!(
        vrc, 0,
        "parent receipt failed immediate verify-check: {vout} {verr}"
    );
    let parent = fs::read(&path).unwrap();
    let (rc, out, err) = pr102_r5_worker_verify(&h, "T001", a, "echo ok");
    assert_eq!(
        fs::read(&path).ok().as_ref(),
        Some(&parent),
        "current proof changed"
    );
    assert_ne!(rc, 0, "a rejected worker published a receipt: {out} {err}");
}

#[test]
fn pr102_r5_lease_rechecks_the_live_task_contract_at_publication() {
    let h = RunHarness::new("pr102-r5-mid-replan", "ship");
    let a = "src/a.rs";
    let base = h.commit_file(a, "pub fn a() {}\n", "seed");
    let next = h.tmp.path.join("next-plan.md");
    let plan_path = h.plan_path();
    let cmd = if cfg!(windows) {
        format!(
            "Copy-Item -Force {} {}",
            r4_ps_quote(&next.to_string_lossy()),
            r4_ps_quote(&plan_path.to_string_lossy())
        )
    } else {
        format!(
            "cp {} {}",
            r4_shell_quote_posix(&next.to_string_lossy()),
            r4_shell_quote_posix(&plan_path.to_string_lossy())
        )
    };
    // Replace just the plan in external run state while the authorized command runs.
    // The product tree, dispatch record and checkpoint stay byte-identical.
    let plan =
        ship_plan("Replan", "1", &[("T001", "", a, "original criteria")]).replace("echo ok", &cmd);
    h.write_plan(&plan);
    let fp = h.task_fp("T001");
    let new_plan = plan
        .replace(
            "- version: 1",
            "- version: 2\n\n## Plan changes\n- Updated T001",
        )
        .replace("original criteria", "revised criteria");
    write_lf(&next, &new_plan);
    let (rc, out, err) = h.dispatch_shared("T001", "w1", "1", &fp, a);
    assert_eq!(rc, 0, "{out} {err}");
    h.write_progress(&format!(
        "{}{}",
        h.progress_header(&base, "1"),
        active_row("T001", &h.repo_str(), &base, a, &fp, "w1")
    ));
    let (rc, out, err) = pr102_r5_worker_verify(&h, "T001", a, &cmd);
    assert_ne!(h.task_fp("T001"), fp, "fixture did not change the contract");
    assert_ne!(rc, 0, "stale in-flight result accepted: {out} {err}");
    assert!(!Path::new(&h.receipt_path("T001")).exists(), "{out} {err}");
}

#[test]
fn pr102_r5_contradictory_active_paths_must_not_admit_overlapping_workers() {
    for (label, reads, writes) in [
        ("write", "none", "src/b.rs"),
        ("read", "src/b.rs", "src/a.rs"),
    ] {
        let h = RunHarness::new("pr102-r5-claims", "ship");
        let a = "src/a.rs";
        let b = "src/b.rs";
        h.commit_file(a, "pub fn a() {}\n", "seed a");
        let base = h.commit_file(b, "pub fn b() {}\n", "seed b");
        write_lf(
            &h.repo.join(".b3/config.toml"),
            "[parallel]\nmax_concurrency = 4\n",
        );
        h.write_plan(&ship_plan(
            "Claims",
            "1",
            &[("T001", "", a, "A"), ("T002", "", b, "B")],
        ));
        let fp_a = h.task_fp("T001");
        let fp_b = h.task_fp("T002");
        let (rc, out, err) = h.dispatch_shared("T001", "w1", "1", &fp_a, a);
        assert_eq!(rc, 0, "{out} {err}");
        let header = h.progress_header(&base, "1");
        let table = "\n## Active dispatch\n| work_id | phase | subagent_id | dispatch_plan_version | dispatch_fingerprint | read_paths | write_paths |\n|---|---|---|---|---|---|---|\n";
        let normal = format!("| T001 | execution | w1 | 1 | {fp_a} | none | {a} |\n");
        let extra = format!("| T001 | execution | w1 | 1 | {fp_a} | {reads} | {writes} |\n");
        for rows in [format!("{normal}{extra}"), format!("{extra}{normal}")] {
            h.write_progress(&format!("{header}{table}{rows}"));
            let (rc, out, err) = h.dispatch_shared("T002", "w2", "1", &fp_b, b);
            let msg = format!("{out} {err}");
            assert_eq!(rc, 2, "{label} conflict lost on {b}: {msg}");
            assert!(
                msg.contains("DISPATCH_CONFLICT") || msg.contains("DISPATCH_RECOVERY_REQUIRED"),
                "{msg}"
            );
        }
        h.write_progress(&format!("{header}{table}{normal}{normal}"));
        let (rc, out, err) = h.dispatch_shared("T002", "w2", "1", &fp_b, b);
        assert_eq!(
            rc, 0,
            "duplicate consistent rows must not block {b}: {out} {err}"
        );
    }
}

#[test]
fn pr102_r5_linked_worker_must_not_spool_into_primary_checkout() {
    let h = RunHarness::new("pr102-r5-peer-spool", "ship");
    let a = "src/a.rs";
    h.commit_file(a, "pub fn a() {}\n", "seed a");
    h.commit_file("tmp_work/.keep", "", "track temp directory");
    let worker = h.add_worktree("worker", "feat/r5-spool");
    let temp = h.repo.join("tmp_work");
    let tmp = temp.to_str().unwrap();
    let owner = h.repo_str();
    h.write_plan(&ship_plan("Spool", "1", &[("T001", "", a, "A")]));
    let fp = h.task_fp("T001");
    let (rc, out, err) =
        h.dispatch_record("T001", "w1", "1", &fp, "ISOLATED_WRITES", &worker, a, "");
    assert_eq!(rc, 0, "{out} {err}");
    // Inspect the primary checkout from the command, before SpillStream::drop.
    // Write more than the pipe capacity before the observation.
    let cmd = if cfg!(windows) {
        format!(
            "1..2048 | ForEach-Object {{ Write-Output ('x' * 1024) }}; $seen = git -C {} ls-files --others --exclude-standard -- 'tmp_work/b3-spool-*.tmp'; if ($LASTEXITCODE -ne 0) {{ exit 8 }}; if ($seen) {{ throw 'worker spool visible in primary' }}",
            r4_ps_quote(&owner)
        )
    } else {
        format!(
            "printf '%2097152s\\n' x; seen=$(git -C {} ls-files --others --exclude-standard -- 'tmp_work/b3-spool-*.tmp'); if [ -n \"$seen\" ]; then echo 'worker spool visible in primary' >&2; exit 7; fi",
            r4_shell_quote_posix(&owner)
        )
    };
    let (rc, out, err) = h.b3_with_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            worker.to_str().unwrap(),
            "--task-id",
            "T001",
            "--scope",
            "full",
            "--verify-cmd",
            &cmd,
            "--receipt-path",
            &h.receipt_path("T001"),
        ],
        &[
            ("TMPDIR", tmp),
            ("TMP", tmp),
            ("TEMP", tmp),
            ("B3_SUBAGENT", "1"),
        ],
        &[],
    );
    assert_eq!(rc, 0, "worker polluted the primary worktree: {out} {err}");
    assert!(out.contains("VERIFY_PASS:"), "{out} {err}");
    assert!(git_in(
        &h.repo,
        &[
            "ls-files",
            "--others",
            "--exclude-standard",
            "--",
            "tmp_work"
        ]
    )
    .is_empty());
}

#[test]
fn pr102_r5_sibling_lifecycle_research_reuse_paths_and_peer_worktree_spool() {
    // 1. research-ship: evidence-index.md change revokes U001 worker while keeping U002 usable.
    let hr = RunHarness::new("pr102-r5-research-ev", "research-ship");
    hr.commit_file("sources/s1.md", "Source 1\n", "seed s1");
    hr.commit_file("docs/u1.md", "u1\n", "seed u1");
    let rbase = hr.commit_file("docs/u2.md", "u2\n", "seed u2");
    hr.write_manifest("s1", "sources/s1.md");
    let rplan = r#"# Research Plan: R5 Sibling
- version: 1

## Units
### U001
- question: Ground claim C001
- depends_on: []
- claims: C001
- required_sources: S001
- owned_files: docs/u1.md
- acceptance_criteria:
  - AC1: grounded
- verification: echo ok

### U002
- question: Independent unit
- depends_on: []
- claims: C002
- owned_files: docs/u2.md
- acceptance_criteria:
  - AC1: independent
- verification: echo ok
"#;
    hr.write_plan(rplan);
    hr.write_evidence_index(&evidence_index(&[(
        "S001",
        "sources/s1.md",
        &format!("{}/sources/s1.manifest", hr.repo_str()),
    )]));
    let ev_path = hr.run_dir.join("evidence-index.md");
    let rfp1 = hr.plan_fp_for(&hr.plan_path(), Some(&ev_path), "U001");
    let rfp2 = hr.plan_fp_for(&hr.plan_path(), Some(&ev_path), "U002");
    let (rc, out, err) = hr.dispatch_with_stage("U001", "rw1", "1", &rfp1, "C", "docs/u1.md");
    assert_eq!(rc, 0, "{out} {err}");
    let (rc, out, err) = hr.dispatch_with_stage("U002", "rw2", "1", &rfp2, "C", "docs/u2.md");
    assert_eq!(rc, 0, "{out} {err}");

    let (rc, out, err) = hr.verify_task(&hr.repo, "U001", "echo current", "docs/u1.md");
    assert_eq!(rc, 0, "{out} {err}");
    let u1_rec = hr.receipt_path("U001");
    let u1_parent_bytes = fs::read(&u1_rec).unwrap();

    // Update evidence-index.md so only U001's live contract fingerprint changes.
    hr.write_evidence_index(&evidence_index(&[(
        "S001",
        "sources/s1.md",
        &format!("{}/sources/s1-v2.manifest", hr.repo_str()),
    )]));
    assert_ne!(
        hr.plan_fp_for(&hr.plan_path(), Some(&ev_path), "U001"),
        rfp1
    );
    assert_eq!(
        hr.plan_fp_for(&hr.plan_path(), Some(&ev_path), "U002"),
        rfp2
    );

    let (rc, out, err) = pr102_r5_worker_verify(&hr, "U001", "docs/u1.md", "echo old");
    assert_ne!(rc, 0, "stale research worker must be rejected: {out} {err}");
    assert_eq!(
        fs::read(&u1_rec).ok().as_ref(),
        Some(&u1_parent_bytes),
        "stale research worker must not overwrite parent receipt"
    );
    let (rc, out, err) = pr102_r5_worker_verify(&hr, "U002", "docs/u2.md", "echo ok");
    assert_eq!(
        rc, 0,
        "unaffected research worker must remain valid: {out} {err}"
    );

    // 2. Stale replanned worker rejected on --reuse-from.
    let (rc, out, err) = hr.b3_with_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &hr.repo_str(),
            "--task-id",
            "U001",
            "--relevant-paths",
            "docs/u1.md",
            "--receipt-path",
            &u1_rec,
            "--reuse-from",
            &hr.receipt_path("U002"),
        ],
        &[("B3_SUBAGENT", "1")],
        &[],
    );
    assert_ne!(rc, 0, "stale worker reuse-from must fail: {out} {err}");
    assert_eq!(
        fs::read(&u1_rec).ok().as_ref(),
        Some(&u1_parent_bytes),
        "stale worker reuse-from must not mutate receipt"
    );
    assert!(rbase.len() == 40);

    // 3. Active dispatch path edge cases: subpath narrowing, reordered paths, partial cell,
    //    unsafe path rejection, and contradictory write path blocking overlapping reader.
    let hp = RunHarness::new("pr102-r5-path-edges", "ship");
    hp.commit_file("src/a.rs", "pub fn a() {}\n", "seed a");
    hp.commit_file("src/b.rs", "pub fn b() {}\n", "seed b");
    let pbase = hp.commit_file("docs/c.md", "c\n", "seed c");
    write_lf(
        &hp.repo.join(".b3/config.toml"),
        "[parallel]\nmax_concurrency = 4\n",
    );
    hp.write_plan(&ship_plan(
        "PathEdges",
        "1",
        &[("T001", "", "src", "dir"), ("T002", "", "docs/c.md", "doc")],
    ));
    let fp1 = hp.task_fp("T001");
    let fp2 = hp.task_fp("T002");
    let (rc, out, err) = hp.dispatch_shared("T001", "w1", "1", &fp1, "src");
    assert_eq!(rc, 0, "{out} {err}");
    let hdr = hp.progress_header(&pbase, "1");
    let tbl = "\n## Active dispatch\n| work_id | phase | subagent_id | dispatch_plan_version | dispatch_fingerprint | read_paths | write_paths |\n|---|---|---|---|---|---|---|\n";
    // Valid narrowing + partial empty cell + consistent reordered duplicates.
    hp.write_progress(&format!(
        "{hdr}{tbl}| T001 | execution | w1 | 1 | {fp1} | none | src/a.rs,src/b.rs |\n| T001 | execution | w1 | 1 | {fp1} | | src/b.rs,src/a.rs |\n"
    ));
    let (rc, out, err) = pr102_r5_worker_verify(&hp, "T001", "src", "echo ok");
    assert_eq!(
        rc, 0,
        "valid narrowed/reordered Active dispatch rows must remain authorized: {out} {err}"
    );

    // Unsafe path in Active dispatch row fails closed.
    hp.write_progress(&format!(
        "{hdr}{tbl}| T001 | execution | w1 | 1 | {fp1} | none | ../escape.rs |\n"
    ));
    let (rc, out, err) = hp.dispatch_shared("T002", "w2", "1", &fp2, "docs/c.md");
    assert_eq!(
        rc, 2,
        "unsafe Active dispatch path must block recovery: {out} {err}"
    );

    // Contradictory extra write path docs/c.md blocks overlapping T002 reader.
    hp.write_progress(&format!(
        "{hdr}{tbl}| T001 | execution | w1 | 1 | {fp1} | none | src |\n| T001 | execution | w1 | 1 | {fp1} | none | docs/c.md |\n"
    ));
    let (rc, out, err) = hp.dispatch_record(
        "T002",
        "w2",
        "1",
        &fp2,
        "SHARED_READ_ONLY",
        &hp.repo,
        "",
        "docs/c.md",
    );
    let msg = format!("{out} {err}");
    assert_eq!(rc, 2, "write/read conflict must be rejected: {msg}");
    assert!(
        msg.contains("DISPATCH_CONFLICT") || msg.contains("DISPATCH_RECOVERY_REQUIRED"),
        "{msg}"
    );

    // 4. Reverse spool isolation (primary -> linked worktree TMPDIR) + user b3-spool-*.tmp detection.
    let hs = RunHarness::new("pr102-r5-rev-spool", "ship");
    hs.commit_file("src/a.rs", "pub fn a() {}\n", "seed a");
    hs.commit_file("tmp_work/.keep", "", "track tmp");
    let linked = hs.add_worktree("linked", "feat/r5-rev-spool");
    let linked_tmp = linked.join("tmp_work");
    let ltmp = linked_tmp.to_str().unwrap();
    let linked_s = linked.to_string_lossy().into_owned();
    let rev_cmd = if cfg!(windows) {
        format!(
            "1..2048 | ForEach-Object {{ Write-Output ('x' * 1024) }}; $seen = git -C {} ls-files --others --exclude-standard -- 'tmp_work/b3-spool-*.tmp'; if ($LASTEXITCODE -ne 0) {{ exit 8 }}; if ($seen) {{ throw 'primary spool visible in linked' }}",
            r4_ps_quote(&linked_s)
        )
    } else {
        format!(
            "printf '%2097152s\\n' x; seen=$(git -C {} ls-files --others --exclude-standard -- 'tmp_work/b3-spool-*.tmp'); if [ -n \"$seen\" ]; then echo 'primary spool visible in linked' >&2; exit 7; fi",
            r4_shell_quote_posix(&linked_s)
        )
    };
    let (rc, out, err) = hs.b3_with_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &hs.repo_str(),
            "--task-id",
            "T001",
            "--scope",
            "full",
            "--verify-cmd",
            &rev_cmd,
            "--receipt-path",
            &hs.receipt_path("T001"),
        ],
        &[("TMPDIR", ltmp), ("TMP", ltmp), ("TEMP", ltmp)],
        &[],
    );
    assert_eq!(rc, 0, "primary polluted linked worktree: {out} {err}");
    assert!(out.contains("VERIFY_PASS:"), "{out} {err}");
    assert!(git_in(
        &linked,
        &[
            "ls-files",
            "--others",
            "--exclude-standard",
            "--",
            "tmp_work"
        ]
    )
    .is_empty());

    // Genuine user-created file matching b3-spool-*.tmp still triggers VERIFY_INPUT_MUTATED.
    let user_spool = hs.repo.join("tmp_work/b3-spool-user-fake.tmp");
    let mut_cmd = if cfg!(windows) {
        format!(
            "Set-Content -Path {} -Value 'user'",
            r4_ps_quote(&user_spool.to_string_lossy())
        )
    } else {
        format!(
            "echo user > {}",
            r4_shell_quote_posix(&user_spool.to_string_lossy())
        )
    };
    let (rc, out, err) = hs.b3_with_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &hs.repo_str(),
            "--task-id",
            "T001",
            "--scope",
            "full",
            "--verify-cmd",
            &mut_cmd,
            "--receipt-path",
            &hs.receipt_path("T001"),
        ],
        &[("TMPDIR", ltmp), ("TMP", ltmp), ("TEMP", ltmp)],
        &[],
    );
    let _ = fs::remove_file(&user_spool);
    assert_ne!(rc, 0, "user b3-spool-*.tmp must invalidate verification");
    assert!(
        format!("{out} {err}").contains("VERIFY_INPUT_MUTATED:"),
        "expected VERIFY_INPUT_MUTATED: {out} {err}"
    );
}

#[test]
fn v299_t009_active_claim_resume_visibility() {
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    let h = RunHarness::new("ri-t009", "ship");
    let base = h.head_sha();
    h.write_plan(&ship_plan(
        "Verification coordination",
        "1",
        &[("T001", "", "src/t1.rs", "t1")],
    ));
    h.write_progress(&format!(
        "{}{}",
        h.progress_header(&base, "1"),
        pending_row(
            "T001",
            &h.repo_str(),
            &base,
            "src/t1.rs",
            &h.task_fp("T001")
        )
    ));
    const ATTENTION: &str = "verification-coordination:RUNNING_OR_ABANDONED";
    let claim = h
        .run_dir
        .join(format!(".verify-active-{}.lock", "a".repeat(64)));
    let token = "b3-verify-active-v1:1:1.1";
    let inspect = || {
        let (rc, out, err) = h.run_check_extra(&h.repo, &[]);
        assert_eq!(rc, 2, "{out}\n{err}");
        assert!(out.contains(ATTENTION), "{out}\n{err}");
        let (rc, _, out) = h.run_check_json(&[]);
        assert_eq!(rc, 2, "{out}");
        assert!(out.contains(ATTENTION), "{out}");
        for args in [&[][..], &["--format", "json"][..]] {
            let (rc, out, err) = h.run_resume(args);
            assert_eq!(rc, 2, "{out}\n{err}");
            assert!(out.contains(ATTENTION), "{out}\n{err}");
            assert!(!out.contains("b3-verify-active-v1:"), "{out}");
        }
    };
    write_lf(&claim, token);
    inspect();
    assert_eq!(fs::read_to_string(&claim).unwrap(), token);
    inspect();
    // An unclaimed run with retained verification work must not advertise
    // adoption authority. Read-only checking leaves the owner state untouched.
    let current_dir = h
        .run_dir
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("current");
    let pointer = fs::read_dir(&current_dir)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let pointer_bytes = fs::read(&pointer).unwrap();
    fs::remove_file(&pointer).unwrap();
    let (_, unclaimed, output) = h.run_check_json(&["--run-id", &h.run_id]);
    assert_eq!(json_bool(&unclaimed, "can_adopt"), Some(false), "{output}");
    assert!(!pointer.exists());
    assert_eq!(fs::read_to_string(&claim).unwrap(), token);
    fs::write(&pointer, pointer_bytes).unwrap(); // restore the disposable owner
    fs::remove_file(&claim).unwrap();
    let (_, available, output) = h.run_check_json(&[]);
    assert_eq!(json_bool(&available, "can_adopt"), Some(true), "{output}");
    let (_, out, _) = h.run_check_extra(&h.repo, &[]);
    assert!(!out.contains(ATTENTION), "{out}");

    // A real owner waits on an explicit release marker. No timing-only overlap.
    let marker = h.tmp.path.join("verify-start");
    let release = h.tmp.path.join("verify-release");
    struct ReleaseOnDrop<'a>(&'a Path);
    impl Drop for ReleaseOnDrop<'_> {
        fn drop(&mut self) {
            let _ = fs::write(self.0, b"go");
        }
    }
    let _release = ReleaseOnDrop(&release);
    let m = marker.to_string_lossy().replace('\\', "/");
    let g = release.to_string_lossy().replace('\\', "/");
    let cmd = if cfg!(windows) {
        format!("New-Item -ItemType File -Path '{}' | Out-Null; $d=[DateTime]::UtcNow.AddSeconds(90); while (!(Test-Path -LiteralPath '{}') -and [DateTime]::UtcNow -lt $d) {{ Start-Sleep -Milliseconds 20 }}; if (!(Test-Path -LiteralPath '{}')) {{ exit 91 }}; Write-Output 'ok'", m.replace('\'', "''"), g.replace('\'', "''"), g.replace('\'', "''"))
    } else {
        format!("touch '{}' || exit 91; i=0; while [ ! -e '{}' ] && [ \"$i\" -lt 4500 ]; do sleep 0.02; i=$((i+1)); done; [ -e '{}' ] || exit 91; echo ok", m.replace('\'', "'\\''"), g.replace('\'', "'\\''"), g.replace('\'', "'\\''"))
    };
    let receipt = h.run_dir.join("evidence/owner.verify");
    let spawn = |receipt: &Path| {
        Command::new(common::b3_bin())
            .args([
                "guard",
                "verify-run",
                "--repo-root",
                &h.repo_str(),
                "--verify-cmd",
                &cmd,
                "--receipt-path",
                receipt.to_str().unwrap(),
                "--scope",
                "full",
                "--reuse-from",
                "auto",
                "--timeout-ms",
                "120000",
            ])
            .env("B3_STATE_DIR", &h.state_dir)
            .env("B3_HOME", RunHarness::b3_home_str())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap()
    };
    let mut owner = spawn(&receipt);
    let start = Instant::now();
    while !marker.exists()
        && owner.try_wait().unwrap().is_none()
        && start.elapsed() < Duration::from_secs(60)
    {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(
        marker.exists() && owner.try_wait().unwrap().is_none(),
        "owner did not reach barrier"
    );
    assert!(!receipt.exists(), "active work cannot create PASS receipt");
    inspect();
    assert!(
        owner.try_wait().unwrap().is_none(),
        "owner exited before release"
    );
    write_lf(&release, "go");
    let output = owner.wait_with_output().unwrap();
    assert!(output.status.success(), "{:?}", output);
    let (_, out, _) = h.run_check_extra(&h.repo, &[]);
    assert!(!out.contains(ATTENTION), "{out}");
    let reused = spawn(&h.run_dir.join("evidence/reused.verify"))
        .wait_with_output()
        .unwrap();
    assert!(
        reused.status.success()
            && String::from_utf8_lossy(&reused.stdout).contains("VERIFY_REUSED"),
        "{reused:?}"
    );

    write_lf(&claim, "malformed");
    let (rc, out, err) = h.run_check_extra(&h.repo, &[]);
    assert_ne!(rc, 0, "{out}\n{err}");
    assert!(
        format!("{out}\n{err}").contains("malformed active verification claim"),
        "{out}\n{err}"
    );
    assert_eq!(fs::read_to_string(&claim).unwrap(), "malformed");
}

#[test]
fn v299_t009_active_claim_retains_current_adoption_and_prune() {
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    let h = RunHarness::new("t009-retention", "ship");
    let base = h.head_sha();
    let head = h.commit_file("src/a.rs", "pub fn a() {}\n", "fixture scope");
    let root = h.repo_str();
    let plan = ship_plan("Retention", "1", &[("T001", "", "src/a.rs", "a")]);
    h.write_plan(&plan);
    let fp = h.task_fp("T001");
    let mark_pass = |rid: &str, dir: &Path| {
        write_lf(&dir.join("master-plan.md"), &plan);
        let receipt = dir.join("evidence/old.verify");
        let (rc, out, err) = h.b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            &root,
            "--verify-cmd",
            "echo ok",
            "--scope",
            "full",
            "--receipt-path",
            receipt.to_str().unwrap(),
        ]);
        assert_eq!(rc, 0, "{out} {err}");
        let header = h
            .progress_header(&base, "1")
            .replace(&format!("run_id: {}", h.run_id), &format!("run_id: {rid}"))
            .replace("run_status: running", "run_status: PASS");
        write_lf(
            &dir.join("progress.md"),
            &format!(
                "{header}{}",
                progress_row(
                    "T001",
                    "completed",
                    "SHARED_DISJOINT_WRITES",
                    &root,
                    &base,
                    "src/a.rs",
                    &head,
                    receipt.to_str().unwrap(),
                    "PASS",
                    "integrated",
                    &fp,
                    "none",
                    "none",
                    "none"
                )
            ),
        );
    };
    mark_pass(&h.run_id, &h.run_dir);
    let (held_id, held_dir) =
        RunHarness::create_run(&h.repo, &h.state_dir, "ship", "held-retention");
    mark_pass(&held_id, &held_dir);
    let peer = h.tmp.path.join("t009-disjoint-peer");
    git_in(
        &h.repo,
        &[
            "worktree",
            "add",
            "-qb",
            "t009-disjoint",
            peer.to_str().unwrap(),
            "HEAD",
        ],
    );
    let marker = h.tmp.path.join("t009-retention-start");
    let release = h.tmp.path.join("t009-retention-release");
    let m = marker.to_string_lossy();
    let g = release.to_string_lossy();
    let command = if cfg!(windows) {
        format!("New-Item -ItemType File -Path '{}' | Out-Null; $d=[DateTime]::UtcNow.AddSeconds(60); while (!(Test-Path -LiteralPath '{}') -and [DateTime]::UtcNow -lt $d) {{ Start-Sleep -Milliseconds 20 }}; if (!(Test-Path -LiteralPath '{}')) {{ exit 91 }}; echo ok",m.replace('\'', "''"),g.replace('\'', "''"),g.replace('\'', "''"))
    } else {
        format!("touch '{}' || exit 91; i=0; while [ ! -e '{}' ] && [ \\\"$i\\\" -lt 3000 ]; do sleep 0.02; i=$((i+1)); done; [ -e '{}' ] || exit 91; echo ok",m.replace('\'', "'\\''"),g.replace('\'', "'\\''"),g.replace('\'', "'\\''")).replace("\\\"", "\"")
    };
    let receipt = held_dir.join("evidence/owner.verify");
    let mut owner = Command::new(common::b3_bin())
        .args([
            "guard",
            "verify-run",
            "--repo-root",
            &root,
            "--verify-cmd",
            &command,
            "--receipt-path",
            receipt.to_str().unwrap(),
            "--scope",
            "full",
            "--reuse-from",
            "auto",
            "--timeout-ms",
            "90000",
        ])
        .env("B3_STATE_DIR", &h.state_dir)
        .env("B3_HOME", RunHarness::b3_home_str())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let started = Instant::now();
    while !marker.exists()
        && owner.try_wait().unwrap().is_none()
        && started.elapsed() < Duration::from_secs(40)
    {
        std::thread::sleep(Duration::from_millis(20));
    }
    if !marker.exists() || owner.try_wait().unwrap().is_some() {
        write_lf(&release, "go");
        panic!(
            "owner missed barrier: {:?}",
            owner.wait_with_output().unwrap()
        );
    }
    let pointer = fs::read_dir(held_dir.parent().unwrap().parent().unwrap().join("current"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let pointer_before = fs::read(&pointer).unwrap();
    let same = h.b3(&[
        "guard",
        "resolve-run",
        "--repo-root",
        &root,
        "--run-id",
        &held_id,
        "--set-current",
    ]);
    let same_pointer_unchanged = fs::read(&pointer).unwrap() == pointer_before;
    let cross = h.b3(&[
        "guard",
        "new-run",
        "--repo-root",
        &root,
        "--namespace",
        "research-ship",
        "--slug",
        "cross-held",
    ]);
    let replacement = h.b3(&[
        "guard",
        "new-run",
        "--repo-root",
        &root,
        "--slug",
        "replace-held",
    ]);
    let disjoint = h.b3(&[
        "guard",
        "new-run",
        "--repo-root",
        peer.to_str().unwrap(),
        "--namespace",
        "research-ship",
        "--slug",
        "disjoint-held",
    ]);
    let adoption = h.b3(&[
        "guard",
        "resolve-run",
        "--repo-root",
        &root,
        "--run-id",
        &h.run_id,
        "--set-current",
    ]);
    let prune = h.b3(&["guard", "prune", "--repo-root", &root, "--keep", "0"]);
    let retained = held_dir.exists();
    write_lf(&release, "go");
    let terminal = owner.wait_with_output().unwrap();
    assert_eq!(
        same.0, 0,
        "same current adoption changes no ownership: {same:?}"
    );
    assert!(
        same_pointer_unchanged,
        "same current adoption changed pointer bytes"
    );
    assert_ne!(cross.0, 0, "cross namespace admitted held run: {cross:?}");
    assert_ne!(replacement.0, 0, "replaced held owner: {replacement:?}");
    assert_eq!(
        disjoint.0, 0,
        "known disjoint peer falsely blocked: {disjoint:?}"
    );
    assert_ne!(adoption.0, 0, "adopted other run while held: {adoption:?}");
    assert_eq!(prune.0, 0, "prune: {prune:?}");
    assert!(
        retained && terminal.status.success() && receipt.exists(),
        "owner must finish: {terminal:?}"
    );
    // Valid abandoned reservation is still protected; malformed is fail-closed.
    let claim = held_dir.join(format!(".verify-active-{}.lock", "a".repeat(64)));
    // A legacy pointer lacks the explicit owner identity needed for idempotent
    // same-run adoption of a retained claim. Do not rewrite it as a new owner.
    let explicit_pointer = fs::read(&pointer).unwrap();
    write_lf(&claim, "b3-verify-active-v1:1:1.1");
    write_lf(&pointer, &format!("{held_id}\n"));
    let legacy_pointer = fs::read(&pointer).unwrap();
    let (rc, o, e) = h.b3(&[
        "guard",
        "resolve-run",
        "--repo-root",
        &root,
        "--run-id",
        &held_id,
        "--set-current",
    ]);
    assert_ne!(rc, 0, "ambiguous active legacy adoption: {o} {e}");
    assert_eq!(fs::read(&pointer).unwrap(), legacy_pointer);
    assert_eq!(
        fs::read_to_string(&claim).unwrap(),
        "b3-verify-active-v1:1:1.1"
    );
    write_lf(
        &pointer,
        &format!("{held_id}\nworktree_root=relative-invalid\n"),
    );
    let unsafe_pointer = fs::read(&pointer).unwrap();
    let (rc, o, e) = h.b3(&[
        "guard",
        "new-run",
        "--repo-root",
        &root,
        "--namespace",
        "research-ship",
        "--slug",
        "unsafe-owner",
    ]);
    assert_ne!(rc, 0, "unsafe active owner cross admission: {o} {e}");
    assert_eq!(fs::read(&pointer).unwrap(), unsafe_pointer);
    assert_eq!(
        fs::read_to_string(&claim).unwrap(),
        "b3-verify-active-v1:1:1.1"
    );
    fs::write(&pointer, explicit_pointer).unwrap(); // disposable witness restoration.
                                                    // Two current pointers naming the same claimed run with distinct actual
                                                    // roots are ambiguous: neither root may be selected by map iteration order.
    let research_current = held_dir
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("research-ship/current");
    let peer_pointer = fs::read_dir(research_current)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let duplicate = pointer
        .parent()
        .unwrap()
        .join(peer_pointer.file_name().unwrap());
    assert!(!duplicate.exists());
    write_lf(
        &duplicate,
        &format!("{held_id}\nworktree_root={}\n", peer.to_string_lossy()),
    );
    let duplicate_bytes = fs::read(&duplicate).unwrap();
    let owner_bytes = fs::read(&pointer).unwrap();
    for target in [&h.repo, &peer] {
        let (rc, o, e) = h.b3(&[
            "guard",
            "new-run",
            "--repo-root",
            target.to_str().unwrap(),
            "--namespace",
            "research-ship",
            "--slug",
            "duplicate-owner",
        ]);
        assert_ne!(rc, 0, "ambiguous duplicate owner admission: {o} {e}");
        assert_eq!(fs::read(&pointer).unwrap(), owner_bytes);
        assert_eq!(fs::read(&duplicate).unwrap(), duplicate_bytes);
        assert_eq!(
            fs::read_to_string(&claim).unwrap(),
            "b3-verify-active-v1:1:1.1"
        );
    }
    fs::remove_file(&duplicate).unwrap(); // disposable ambiguity cleanup only.
    for token in ["b3-verify-active-v1:1:1.1", "malformed"] {
        write_lf(&claim, token);
        let (rc, o, e) = h.b3(&[
            "guard",
            "new-run",
            "--repo-root",
            &root,
            "--slug",
            "blocked-claim",
        ]);
        assert_ne!(rc, 0, "{o} {e}");
        let (rc, o, e) = h.b3(&[
            "guard",
            "new-run",
            "--repo-root",
            &root,
            "--namespace",
            "research-ship",
            "--slug",
            "cross-claim",
        ]);
        assert_ne!(rc, 0, "{o} {e}");
        assert_eq!(fs::read_to_string(&claim).unwrap(), token);
    }
    fs::remove_file(&claim).unwrap(); // disposable test cleanup only, not recovery.
    let (rc, o, e) = h.b3(&[
        "guard",
        "new-run",
        "--repo-root",
        &root,
        "--slug",
        "normal-after",
    ]);
    assert_eq!(rc, 0, "no-claim normal replacement: {o} {e}");
    // Non-current PASS run with abandoned/malformed claim cannot be pruned
    // or adopted into a new current pointer. Existing owner receipt survives.
    let new_pointer = fs::read(&pointer).unwrap();
    let receipt_bytes = fs::read(&receipt).unwrap();
    for token in ["b3-verify-active-v1:1:1.1", "malformed"] {
        write_lf(&claim, token);
        let (rc, o, e) = h.b3(&["guard", "prune", "--repo-root", &root, "--keep", "0"]);
        assert_eq!(rc, 0, "{o} {e}");
        assert!(held_dir.exists());
        let (rc, o, e) = h.b3(&[
            "guard",
            "resolve-run",
            "--repo-root",
            &root,
            "--run-id",
            &held_id,
            "--set-current",
        ]);
        assert_ne!(rc, 0, "{o} {e}");
        assert_eq!(fs::read(&pointer).unwrap(), new_pointer);
        assert_eq!(fs::read(&receipt).unwrap(), receipt_bytes);
        assert_eq!(fs::read_to_string(&claim).unwrap(), token);
    }
    fs::remove_file(&claim).unwrap(); // disposable test cleanup only.
    let (rc, o, e) = h.b3(&["guard", "prune", "--repo-root", &root, "--keep", "0"]);
    assert_eq!(rc, 0, "normal prune: {o} {e}");
    assert!(
        !held_dir.exists(),
        "idle non-current PASS run can be pruned"
    );
}

#[test]
fn v299_f09_task_bound_final_verification_receipt() {
    let h = RunHarness::new("v299-f09-binding", "ship");
    let head = h.commit_file("src/proof.rs", "pub fn proof() {}\n", "proof input");
    h.write_plan(&ship_plan(
        "Technical proof",
        "1",
        &[("T027", "", "src/proof.rs", "Validate exact source")],
    ));
    let fp = h.task_fp("T027");
    let root = h.repo_str();
    let (c, o, e) = h.dispatch_record(
        "T027",
        "parent-verify",
        "1",
        &fp,
        "SHARED_READ_ONLY",
        &h.repo,
        "",
        "src/proof.rs",
    );
    assert_eq!(c, 0, "{o}\n{e}");
    assert!(o.contains("attempt_id=T027#1"), "{o}");
    let receipt = h.receipt_path("T027");
    let cmd = if cfg!(windows) {
        "1..2500 | ForEach-Object { 'proof-marker' }"
    } else {
        "i=0; while [ \"$i\" -lt 2500 ]; do echo proof-marker; i=$((i+1)); done"
    };
    let (c, o, e) = h.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &root,
        "--task-id",
        "T027",
        "--attempt-id",
        "T027#1",
        "--scope",
        "full",
        "--verify-cmd",
        cmd,
        "--receipt-path",
        &receipt,
    ]);
    assert_eq!(c, 0, "{o}\n{e}");
    let raw = fs::read_to_string(&receipt).unwrap();
    for field in [
        "task_id=T027",
        "log_owner=T027",
        "attempt_id=T027#1",
        &format!("run_id={}", h.run_id),
        &format!("head_sha={head}"),
    ] {
        assert!(
            raw.lines().any(|line| line == field),
            "missing {field}: {raw}"
        );
    }
    let (c, o, e) = h.b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        &root,
        "--receipt-path",
        &receipt,
        "--expected-scope",
        "full",
        "--expected-cmd",
        cmd,
        "--target-commit-sha",
        &head,
        "--attempt-id",
        "T027#1",
    ]);
    assert_eq!(c, 0, "{o}\n{e}");
    let (c, o, e) = h.dispatch_exit("T027", "parent-verify", true, "completed");
    assert_eq!(c, 0, "{o}\n{e}");
}

#[test]
fn v299_f08_linked_worktree_verification_reserves_actual_root() {
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};
    let h = RunHarness::new("f08-execution-root", "ship");
    let base = h.commit_file("src/proof.rs", "pub fn proof() {}\n", "seed proof");
    h.write_plan(&ship_plan(
        "Historical ownership",
        "1",
        &[("T001", "", "src/proof.rs", "Proof")],
    ));
    h.write_progress(&h.progress_header(&base, "1"));
    let pointer = fs::read_dir(
        h.run_dir
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("current"),
    )
    .unwrap()
    .next()
    .unwrap()
    .unwrap()
    .path();
    fs::remove_file(pointer).unwrap(); // disposable missing-pointer fixture
    let peer = h.tmp.path.join("peer");
    git_in(
        &h.repo,
        &[
            "worktree",
            "add",
            "-qb",
            "f08-peer",
            peer.to_str().unwrap(),
            "HEAD",
        ],
    );
    let marker = h.tmp.path.join("started");
    let release = h.tmp.path.join("release");
    let m = marker.to_string_lossy();
    let r = release.to_string_lossy();
    let command = if cfg!(windows) {
        format!("New-Item -ItemType File -Path '{}' | Out-Null; $d=[DateTime]::UtcNow.AddSeconds(60); while (!(Test-Path -LiteralPath '{}') -and [DateTime]::UtcNow -lt $d) {{ Start-Sleep -Milliseconds 20 }}; if (!(Test-Path -LiteralPath '{}')) {{ exit 91 }}; echo ok",m.replace('\'', "''"),r.replace('\'', "''"),r.replace('\'', "''"))
    } else {
        format!("touch '{}' || exit 91; i=0; while [ ! -e '{}' ] && [ \"$i\" -lt 3000 ]; do sleep 0.02; i=$((i+1)); done; [ -e '{}' ] || exit 91; echo ok",m.replace('\'', "'\\''"),r.replace('\'', "'\\''"),r.replace('\'', "'\\''"))
    };
    let receipt = h.run_dir.join("evidence/owner.verify");
    let mut owner = Command::new(common::b3_bin())
        .args([
            "guard",
            "verify-run",
            "--repo-root",
            peer.to_str().unwrap(),
            "--verify-cmd",
            &command,
            "--receipt-path",
            receipt.to_str().unwrap(),
            "--scope",
            "full",
            "--timeout-ms",
            "90000",
        ])
        .env("B3_STATE_DIR", &h.state_dir)
        .env("B3_HOME", RunHarness::b3_home_str())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let started = Instant::now();
    while !marker.exists()
        && owner.try_wait().unwrap().is_none()
        && started.elapsed() < Duration::from_secs(40)
    {
        std::thread::sleep(Duration::from_millis(20));
    }
    if !marker.exists() || owner.try_wait().unwrap().is_some() {
        write_lf(&release, "go");
        panic!(
            "owner missed barrier: {:?}",
            owner.wait_with_output().unwrap()
        );
    }
    let blocked = h.b3(&[
        "guard",
        "new-run",
        "--repo-root",
        peer.to_str().unwrap(),
        "--namespace",
        "research-ship",
        "--slug",
        "peer",
    ]);
    let disjoint = h.b3(&[
        "guard",
        "new-run",
        "--repo-root",
        h.repo.to_str().unwrap(),
        "--namespace",
        "research-ship",
        "--slug",
        "historical",
    ]);
    write_lf(&release, "go");
    let done = owner.wait_with_output().unwrap();
    assert_ne!(
        blocked.0, 0,
        "actual execution worktree admitted: {blocked:?}"
    );
    assert_eq!(
        disjoint.0, 0,
        "historical but disjoint worktree blocked: {disjoint:?}"
    );
    assert!(
        done.status.success() && receipt.exists(),
        "terminal publication failed: {done:?}"
    );
}

/// Two real linked worktree branch handoffs with isolated state, exact ownership
/// epochs, retained history and negative owner-publication controls.
#[test]
fn v2910_worktree_lifecycle_preserves_history_and_rejects_old_owner() {
    for ns in ["ship", "research-ship"] {
        let research = ns == "research-ship";
        let other = if research { "ship" } else { "research-ship" };
        let h = RunHarness::new("v2910-reuse", ns);
        let wt = h.add_worktree("worker-01", "branch-a");
        let wr = wt.to_str().unwrap();
        write_lf(&wt.join(".gitignore"), "build-cache/\n");
        write_lf(&wt.join("README.md"), "fixture source\n");
        git_in(&wt, &["add", ".gitignore", "README.md"]);
        git_in(&wt, &["commit", "-qm", "fixture ignored cache"]);
        let head = git_in(&wt, &["rev-parse", "HEAD"]);
        let base = git_in(&wt, &["rev-parse", "HEAD^"]);
        git_in(&wt, &["branch", "branch-b"]);
        fs::create_dir_all(wt.join("build-cache")).unwrap();
        write_lf(&wt.join("build-cache/sentinel"), "same-cache\n");
        let scope = |namespace: &str, argv: &[&str]| {
            let mut args = vec![
                "guard",
                "worktree-lifecycle",
                "--repo-root",
                wr,
                "--namespace",
                namespace,
            ];
            args.extend_from_slice(argv);
            h.b3(&args)
        };
        let status = || scope(ns, &["--action", "status"]);
        let transition =
            |action: &str, id: &str, token: &str, branch: &str, slug: &str, reason: &str| {
                scope(
                    ns,
                    &[
                        "--action",
                        action,
                        "--run-id",
                        id,
                        "--expected-token",
                        token,
                        "--expected-head",
                        &head,
                        "--expected-branch",
                        branch,
                        "--slug",
                        slug,
                        "--reason",
                        reason,
                    ],
                )
            };
        let field = |raw: &str, name: &str| -> String {
            let prefix = format!("{name}=");
            raw.split_whitespace()
                .find_map(|s| s.strip_prefix(&prefix))
                .unwrap()
                .to_string()
        };
        let token = |raw: &str| -> String {
            let ns_prefix = format!("namespace={ns} ");
            let line = raw
                .lines()
                .find(|line| line.starts_with(&ns_prefix))
                .unwrap();
            field(line, "token")
        };
        let resolve = |id: &str, mutate: bool| {
            let mut args = vec![
                "guard",
                "resolve-run",
                "--repo-root",
                wr,
                "--namespace",
                ns,
                "--run-id",
                id,
            ];
            if mutate {
                args.push("--set-current");
            }
            h.b3(&args)
        };
        let seed = |id: &str, branch: &str| -> PathBuf {
            let (rc, out, err) = resolve(id, false);
            assert_eq!(rc, 0, "{out}\n{err}");
            let run = PathBuf::from(out.trim());
            let plan = if research {
                "# Research Plan: Reuse fixture\n- plan_id: test-plan\n- version: 1\n## Units\n### U001\n- question: Fixture?\n- depends_on: []\n- owned_files: README.md\n- acceptance_criteria: AC1: fixture\n- verification: echo check\n".into()
            } else {
                ship_plan(
                    "Reuse fixture",
                    "1",
                    &[("T001", "", "README.md", "fixture")],
                )
            };
            write_lf(
                &run.join(if research {
                    "research-plan.md"
                } else {
                    "master-plan.md"
                }),
                &plan,
            );
            let header = progress_header_full(
                id,
                wr,
                &RunHarness::common_dir_for(&wt),
                &RunHarness::b3_home_str(),
                branch,
                "test-plan",
                &head,
                "1",
                research,
            );
            let task = if research { "U001" } else { "T001" };
            let header = if research {
                header.replace("- mode: standard", "- mode: research-only")
            } else {
                header
            };
            let prefix = if research {
                format!("# Research Ship Progress\n- run_id: {id}\n- mode: research-only\n- b3_home: {}\n- product_root: {wr}\n- repo_common_dir: {}\n- branch: {branch}\n- plan_id: test-plan\n- plan_version: 1\n- run_base_sha: {head}\n- run_status: running\n## Units\n| id | status | phase | exec_mode | worker_root | base_sha | scope | integration | readiness | unit_spec_fingerprint | commit_shas | evidence_refs | review | impl_agent | dispatch_plan_version | dispatch_fingerprint | attempt_id |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|\n| U001 | pending | C | SHARED_READ_ONLY | . | | | pending | draft | | | | pending | | | | |\n", RunHarness::b3_home_str(), RunHarness::common_dir_for(&wt))
            } else {
                format!(
                    "{header}{}",
                    pending_row(task, wr, &head, "README.md", "none")
                )
            };
            write_lf(&run.join("progress.md"), &prefix);
            run
        };
        let manifest = |run: &Path| {
            let path = run.join("evidence/test.manifest");
            let path = path.to_str().unwrap();
            h.b3(&[
                "guard",
                "evidence-check",
                "--repo-root",
                wr,
                "--source-paths",
                "README.md",
                "--manifest-path",
                path,
                "--write-manifest",
            ])
        };
        let publish_paths = |run: &Path| {
            let cache = run.join("context-cache.txt");
            let ledger = run.join("review-loop/ledger.md");
            let task = if research { "U001" } else { "T001" };
            let receipt = run.join(format!("evidence/{task}.verify"));
            vec![
                (
                    cache.clone(),
                    h.b3(&[
                        "guard",
                        "context-cache",
                        "--repo-root",
                        wr,
                        "--action",
                        "record",
                        "--cache-path",
                        cache.to_str().unwrap(),
                        "--scope-id",
                        "reuse-fixture",
                        "--anchor-paths",
                        "README.md",
                        "--scope-paths",
                        "README.md",
                    ]),
                ),
                (
                    ledger.clone(),
                    h.b3(&[
                        "guard",
                        "review-ledger",
                        "--repo-root",
                        wr,
                        "--action",
                        "init",
                        "--ledger-path",
                        ledger.to_str().unwrap(),
                        "--base-sha",
                        &base,
                    ]),
                ),
                (
                    receipt.clone(),
                    h.b3(&[
                        "guard",
                        "verify-run",
                        "--repo-root",
                        wr,
                        "--task-id",
                        task,
                        "--verify-cmd",
                        "echo ok",
                        "--receipt-path",
                        receipt.to_str().unwrap(),
                        "--relevant-paths",
                        "README.md",
                    ]),
                ),
            ]
        };
        let reject_paths = |run: &Path| {
            for (path, (rc, out, err)) in publish_paths(run) {
                assert_ne!(
                    rc,
                    0,
                    "old owner published {}: {out}\n{err}",
                    path.display()
                );
                assert!(
                    format!("{out}\n{err}").contains("STATE_OWNERSHIP"),
                    "{} denial not ownership: {out}\n{err}",
                    path.display()
                );
                assert!(
                    !path.exists(),
                    "denied publication unexpectedly created {}",
                    path.display()
                );
            }
        };
        let (rc, o, e) = status();
        assert_eq!(rc, 0, "{o}\n{e}");
        assert_eq!(token(&o), "none");
        let (rc, o, e) = transition("reuse", "none", "none", "branch-a", "first", "");
        assert_eq!(rc, 0, "{o}\n{e}");
        let aid = field(&o, "run");
        let arun = seed(&aid, "branch-a");
        let history = fs::read(arun.join("progress.md")).unwrap();
        let (rc, o, e) = status();
        assert_eq!(rc, 0, "{o}\n{e}");
        let atoken = token(&o);
        assert!(o.contains("saved_branch=branch-a"), "{o}");
        assert_ne!(atoken, "none");
        let current_dir = arun.parent().unwrap().parent().unwrap().join("current");
        let a_pointer = fs::read_dir(&current_dir)
            .unwrap()
            .filter_map(Result::ok)
            .find(|entry| {
                fs::read_to_string(entry.path())
                    .is_ok_and(|raw| raw.lines().next() == Some(aid.as_str()))
            })
            .unwrap()
            .path();
        let pointer_original = fs::read(&a_pointer).unwrap();
        let mut malformed = pointer_original.clone();
        malformed.extend_from_slice(format!("generation={}\n", "f".repeat(64)).as_bytes());
        fs::write(&a_pointer, &malformed).unwrap(); // disposable malformed managed pointer.
        assert_ne!(status().0, 0);
        assert_ne!(resolve(&aid, true).0, 0);
        let (rc, o, e) = manifest(&arun);
        assert_ne!(rc, 0);
        assert!(format!("{o}\n{e}").contains("STATE_OWNERSHIP"));
        assert_ne!(
            transition("release", &aid, &atoken, "branch-a", "", "malformed").0,
            0
        );
        assert_eq!(fs::read(&a_pointer).unwrap(), malformed);
        fs::write(&a_pointer, &pointer_original).unwrap();
        // Missing managed metadata must not downgrade a current epoch into
        // the legacy pointer compatibility path, even with the damaged token.
        for remove_root in [false, true] {
            let damaged = String::from_utf8(pointer_original.clone())
                .unwrap()
                .lines()
                .filter(|s| {
                    !s.starts_with("generation=")
                        && (!remove_root || !s.starts_with("worktree_root="))
                })
                .collect::<Vec<_>>()
                .join("\n")
                + "\n";
            fs::write(&a_pointer, damaged.as_bytes()).unwrap();
            let damaged_token = b3::fs::sha256_bytes_hex(damaged.as_bytes());
            let before = status();
            let denied_release = transition(
                "release",
                &aid,
                &damaged_token,
                "branch-a",
                "",
                "damaged pointer",
            );
            assert_ne!(
                denied_release.0, 0,
                "damage remove_root={remove_root}: status={before:?}; release={denied_release:?}"
            );
            assert_ne!(before.0, 0, "{before:?}");
            assert_ne!(
                transition(
                    "reuse",
                    &aid,
                    &damaged_token,
                    "branch-a",
                    "damaged",
                    "damaged pointer"
                )
                .0,
                0
            );
            assert_ne!(resolve(&aid, true).0, 0);
            assert_ne!(manifest(&arun).0, 0);
            assert_eq!(fs::read(&a_pointer).unwrap(), damaged.as_bytes());
            assert!(!arun
                .join(".worktree-lifecycle")
                .join(format!("release-{damaged_token}"))
                .exists());
            assert_eq!(fs::read(arun.join("progress.md")).unwrap(), history);
            fs::write(&a_pointer, &pointer_original).unwrap();
        }
        // A real native verification child holds a claim while both mutation
        // paths are attempted. Releasing the barrier lets the legitimate
        // owner publish; no stale receipt or lost owner is manufactured.
        let started = h.tmp.path.join("managed-verification-started");
        let go = h.tmp.path.join("managed-verification-go");
        let m = started.to_string_lossy();
        let r = go.to_string_lossy();
        let command = if cfg!(windows) {
            format!("New-Item -ItemType File -Path '{}' | Out-Null; $d=[DateTime]::UtcNow.AddSeconds(60); while (!(Test-Path -LiteralPath '{}') -and [DateTime]::UtcNow -lt $d) {{ Start-Sleep -Milliseconds 20 }}; if (!(Test-Path -LiteralPath '{}')) {{ exit 91 }}; echo ok",m.replace('\'', "''"),r.replace('\'', "''"),r.replace('\'', "''"))
        } else {
            format!("touch '{}' || exit 91; i=0; while [ ! -e '{}' ] && [ \"$i\" -lt 3000 ]; do sleep 0.02; i=$((i+1)); done; [ -e '{}' ] || exit 91; echo ok",m.replace('\'', "'\\''"),r.replace('\'', "'\\''"),r.replace('\'', "'\\''"))
        };
        let active_receipt = arun.join("evidence/owner.verify");
        let mut verifier = std::process::Command::new(common::b3_bin())
            .args([
                "guard",
                "verify-run",
                "--repo-root",
                wr,
                "--verify-cmd",
                &command,
                "--receipt-path",
                active_receipt.to_str().unwrap(),
                "--scope",
                "full",
                "--timeout-ms",
                "90000",
            ])
            .env("B3_STATE_DIR", &h.state_dir)
            .env("B3_HOME", RunHarness::b3_home_str())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let deadline = std::time::Instant::now();
        while !started.exists()
            && verifier.try_wait().unwrap().is_none()
            && deadline.elapsed() < std::time::Duration::from_secs(40)
        {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        if !started.exists() || verifier.try_wait().unwrap().is_some() {
            write_lf(&go, "go");
            panic!(
                "managed verifier missed barrier: {:?}",
                verifier.wait_with_output().unwrap()
            );
        }
        let held_release = transition("release", &aid, &atoken, "branch-a", "", "fixture stop");
        let held_reuse = transition("reuse", &aid, &atoken, "branch-a", "held", "fixture stop");
        write_lf(&go, "go");
        let done = verifier.wait_with_output().unwrap();
        assert_ne!(held_release.0, 0, "{held_release:?}");
        assert_ne!(held_reuse.0, 0, "{held_reuse:?}");
        assert!(
            format!("{held_release:?}").contains("verification claims"),
            "{held_release:?}"
        );
        assert!(
            format!("{held_reuse:?}").contains("verification claims"),
            "{held_reuse:?}"
        );
        assert!(
            done.status.success() && active_receipt.is_file(),
            "actual owner publication failed: {done:?}"
        );
        let active_bytes = fs::read(&active_receipt).unwrap();

        // Initialized prepared intent freezes the old current epoch until the
        // explicit matching transition. No native publisher or adopt may resume it.
        let root_field = String::from_utf8(pointer_original.clone())
            .unwrap()
            .lines()
            .find_map(|s| s.strip_prefix("worktree_root="))
            .unwrap()
            .to_string();
        let prepared = arun
            .join(".worktree-lifecycle")
            .join(format!("release-{atoken}"));
        write_lf(&prepared,&format!("schema=b3-worktree-release-v1\nnamespace={ns}\nrun_id={aid}\nworktree_root={root_field}\nowner_token={atoken}\nsaved_branch=branch-a\nrun_status=running\nreason=fixture release\n"));
        assert!(status().1.contains("transition=PREPARED"));
        let (rc, o, e) = manifest(&arun);
        assert_ne!(rc, 0);
        assert!(format!("{o}\n{e}").contains("prepared release"), "{o}\n{e}");
        for (path, (rc, o, e)) in publish_paths(&arun) {
            assert_ne!(rc, 0);
            assert!(format!("{o}\n{e}").contains("prepared release"), "{o}\n{e}");
            assert!(!path.exists());
        }
        assert_ne!(resolve(&aid, true).0, 0);
        assert_eq!(fs::read(&a_pointer).unwrap(), pointer_original);

        git_in(&wt, &["switch", "-q", "branch-b"]);
        let (rc, o, e) = h.b3(&[
            "guard",
            "run-check",
            "--repo-root",
            wr,
            "--namespace",
            ns,
            "--run-id",
            &aid,
        ]);
        assert_eq!(rc, 2, "{o}\n{e}");
        assert!(o.contains("branch_mismatch"), "{o}");
        assert_ne!(resolve(&aid, true).0, 0);
        reject_paths(&arun);
        let (rc, o, e) = manifest(&arun);
        assert_ne!(rc, 0);
        assert!(format!("{o}\n{e}").contains("STATE_OWNERSHIP"), "{o}\n{e}");
        assert_ne!(
            h.b3(&[
                "guard",
                "new-run",
                "--repo-root",
                wr,
                "--namespace",
                ns,
                "--slug",
                "legacy-bypass"
            ])
            .0,
            0
        );
        assert_ne!(
            transition("reuse", &aid, &atoken, "branch-b", "second", "").0,
            0
        );
        write_lf(&wt.join("dirty.txt"), "not ignored");
        assert_ne!(
            transition(
                "reuse",
                &aid,
                &atoken,
                "branch-b",
                "second",
                "fixture release"
            )
            .0,
            0
        );
        fs::remove_file(wt.join("dirty.txt")).unwrap();
        let source = fs::read(wt.join("README.md")).unwrap();
        write_lf(&wt.join("README.md"), "tracked dirty\n");
        assert_ne!(
            transition(
                "reuse",
                &aid,
                &atoken,
                "branch-b",
                "tracked",
                "fixture release"
            )
            .0,
            0
        );
        git_in(&wt, &["add", "README.md"]);
        assert_ne!(
            transition(
                "reuse",
                &aid,
                &atoken,
                "branch-b",
                "staged",
                "fixture release"
            )
            .0,
            0
        );
        git_in(&wt, &["restore", "--staged", "README.md"]);
        fs::write(wt.join("README.md"), source).unwrap();
        assert_eq!(token(&status().1), atoken);
        let (rc, o, e) = transition(
            "reuse",
            &aid,
            &atoken,
            "branch-b",
            "second",
            "fixture release",
        );
        assert_eq!(rc, 0, "{ns}: {o}\n{e}");
        let bid = field(&o, "run");
        assert_ne!(aid, bid);
        let brun = seed(&bid, "branch-b");
        assert_eq!(fs::read(arun.join("progress.md")).unwrap(), history);
        assert!(arun
            .join(".worktree-lifecycle")
            .join(format!("release-{atoken}"))
            .is_file());
        let (rc, o, e) = manifest(&arun);
        assert_ne!(rc, 0);
        assert!(format!("{o}\n{e}").contains("STATE_OWNERSHIP"), "{o}\n{e}");
        reject_paths(&arun);
        let bt = token(&status().1);
        let (rc, o, e) = transition("release", &bid, &bt, "branch-b", "", "fixture stop");
        assert_eq!(rc, 0, "{ns}: {o}\n{e}");
        assert_eq!(
            transition("release", &bid, &bt, "branch-b", "", "fixture stop").0,
            0
        );
        assert_eq!(token(&status().1), "none");
        let (rc, o, e) = manifest(&brun);
        assert_ne!(rc, 0);
        assert!(format!("{o}\n{e}").contains("STATE_OWNERSHIP"), "{o}\n{e}");
        reject_paths(&brun);
        git_in(&wt, &["switch", "-q", "branch-a"]);
        assert!(status()
            .1
            .contains(&format!("candidate|namespace={ns}|run={aid}|")));
        let (rc, o, e) = resolve(&aid, true);
        assert_eq!(rc, 0, "{ns}: {o}\n{e}");
        let new_at = token(&status().1);
        assert_ne!(atoken, new_at);
        assert_ne!(
            transition("release", &aid, &atoken, "branch-a", "", "old replay").0,
            0
        );
        assert_eq!(token(&status().1), new_at);
        let prior_record = arun
            .join(".worktree-lifecycle")
            .join(format!("release-{atoken}"));
        let prior_bytes = fs::read(&prior_record).unwrap();
        let mut corrupt_prior = prior_bytes.clone();
        corrupt_prior.extend_from_slice(b"reason=duplicate\n");
        fs::write(&prior_record, &corrupt_prior).unwrap();
        assert_ne!(status().0, 0);
        assert_ne!(resolve(&aid, true).0, 0);
        assert_ne!(manifest(&arun).0, 0);
        assert_eq!(fs::read(&prior_record).unwrap(), corrupt_prior);
        fs::write(&prior_record, &prior_bytes).unwrap();
        let (rc, o, e) = manifest(&arun);
        assert_eq!(rc, 0, "{ns}: {o}\n{e}");
        for (path, (rc, out, err)) in publish_paths(&arun) {
            assert_eq!(rc, 0, "valid owner {} failed: {out}\n{err}", path.display());
            assert!(
                path.exists(),
                "valid owner did not publish {}",
                path.display()
            );
        }
        assert_ne!(
            scope(
                other,
                &[
                    "--action",
                    "reuse",
                    "--run-id",
                    "none",
                    "--expected-token",
                    "none",
                    "--expected-head",
                    &head,
                    "--expected-branch",
                    "branch-a",
                    "--slug",
                    "other"
                ]
            )
            .0,
            0
        );
        // Branch recreation with the identical name but an unrelated HEAD to
        // the recorded baseline cannot grant managed owner writes.
        git_in(&wt, &["branch", "-m", "branch-a-history"]);
        // A rename is a distinct symbolic branch even before any commit changes.
        assert_ne!(resolve(&aid, true).0, 0);
        assert_ne!(manifest(&arun).0, 0);
        assert_eq!(token(&status().1), new_at);
        git_in(&wt, &["switch", "-qc", "branch-a", &base]);
        let denial = arun.join("evidence/ancestry-denied.manifest");
        let (rc, o, e) = h.b3(&[
            "guard",
            "evidence-check",
            "--repo-root",
            wr,
            "--source-paths",
            "README.md",
            "--manifest-path",
            denial.to_str().unwrap(),
            "--write-manifest",
        ]);
        assert_ne!(rc, 0);
        assert!(format!("{o}\n{e}").contains("not an ancestor"), "{o}\n{e}");
        assert!(!denial.exists());
        assert_ne!(resolve(&aid, true).0, 0);
        git_in(&wt, &["switch", "-q", "branch-a-history"]);
        git_in(&wt, &["branch", "-D", "branch-a"]);
        git_in(&wt, &["branch", "-m", "branch-a"]);
        assert_eq!(
            fs::read_to_string(wt.join("build-cache/sentinel"))
                .unwrap()
                .trim(),
            "same-cache"
        );
        assert!(git_in(&wt, &["status", "--porcelain"]).is_empty());
        assert_eq!(fs::read(arun.join("progress.md")).unwrap(), history);
        assert_eq!(fs::read(active_receipt).unwrap(), active_bytes);
    }
}

#[test]
fn v2910_worktree_lifecycle_pristine_crash_recovery_and_prepared_release() {
    for ns in ["ship", "research-ship"] {
        let h = RunHarness::new("v2910-pristine", ns);
        let wt = h.add_worktree("worker-01", "alloc-a");
        let wr = wt.to_str().unwrap();
        let head = git_in(&wt, &["rev-parse", "HEAD"]);
        git_in(&wt, &["branch", "alloc-b"]);
        let call = |namespace: &str, argv: &[&str]| {
            let mut args = vec![
                "guard",
                "worktree-lifecycle",
                "--repo-root",
                wr,
                "--namespace",
                namespace,
            ];
            args.extend_from_slice(argv);
            h.b3(&args)
        };
        let status = || call(ns, &["--action", "status"]);
        let transition = |action: &str, id: &str, token: &str, branch: &str, reason: &str| {
            call(
                ns,
                &[
                    "--action",
                    action,
                    "--run-id",
                    id,
                    "--expected-token",
                    token,
                    "--expected-head",
                    &head,
                    "--expected-branch",
                    branch,
                    "--slug",
                    "pristine",
                    "--reason",
                    reason,
                ],
            )
        };
        let field = |raw: &str, key: &str| -> String {
            let prefix = format!("{key}=");
            raw.split_whitespace()
                .find_map(|s| s.strip_prefix(&prefix))
                .unwrap()
                .into()
        };
        let namespace_line = |raw: &str| -> String {
            raw.lines()
                .find(|line| line.starts_with(&format!("namespace={ns} ")))
                .unwrap()
                .into()
        };
        let (c, o, e) = call(&format!(" {ns} "), &["--action", "status"]);
        assert_eq!(c, 0, "{o}\n{e}");
        assert!(o.contains(&format!("namespace={ns} current=none")));
        assert_ne!(call("invalid", &["--action", "status"]).0, 0);
        let (c, o, e) = transition("reuse", "none", "none", "alloc-a", "");
        assert_eq!(c, 0, "{o}\n{e}");
        let first = field(&o, "run");
        let cstate = namespace_line(&status().1);
        let ft = field(&cstate, "token");
        assert!(cstate.contains("run_status=UNINITIALIZED"), "{cstate}");
        let resolve = |id: &str| {
            let (c, o, e) = h.b3(&[
                "guard",
                "resolve-run",
                "--repo-root",
                wr,
                "--namespace",
                ns,
                "--run-id",
                id,
            ]);
            assert_eq!(c, 0, "{o}\n{e}");
            PathBuf::from(o.trim())
        };
        let first_dir = resolve(&first);
        assert!(first_dir.join(".worktree-allocation").is_file());
        assert!(!first_dir.join("progress.md").exists());
        assert!(!first_dir
            .join(if ns == "ship" {
                "master-plan.md"
            } else {
                "research-plan.md"
            })
            .exists());
        let (c, o, e) = transition("release", &first, &ft, "alloc-a", "never initialized");
        assert_eq!(c, 0, "{o}\n{e}");
        assert!(o.contains("historical_status=UNINITIALIZED"), "{o}");
        assert_eq!(
            transition("release", &first, &ft, "alloc-a", "never initialized").0,
            0
        );
        assert!(!first_dir.join("progress.md").exists());

        let (c, o, e) = transition("reuse", "none", "none", "alloc-a", "");
        assert_eq!(c, 0, "{o}\n{e}");
        let orphan_id = field(&o, "run");
        let orphan = resolve(&orphan_id);
        let current_dir = orphan.parent().unwrap().parent().unwrap().join("current");
        let ptr = fs::read_dir(&current_dir)
            .unwrap()
            .filter_map(Result::ok)
            .find(|entry| {
                fs::read_to_string(entry.path())
                    .is_ok_and(|raw| raw.lines().next() == Some(orphan_id.as_str()))
            })
            .unwrap()
            .path();
        let byte = fs::read(&ptr).unwrap();
        let status_text = status().1;
        let allocation_line = status_text
            .lines()
            .find(|line| {
                line.starts_with(&format!(
                    "initialization_candidate|namespace={ns}|run={orphan_id}|"
                ))
            })
            .unwrap();
        let allocation_token = allocation_line
            .split('|')
            .find_map(|s| s.strip_prefix("allocation_token="))
            .unwrap()
            .to_string();
        fs::remove_file(&ptr).unwrap(); // disposable crash window: canonical identity published, no pointer.
        assert_eq!(field(&namespace_line(&status().1), "token"), "none");
        assert_ne!(
            transition(
                "recover",
                &orphan_id,
                &"0".repeat(64),
                "alloc-a",
                "wrong token"
            )
            .0,
            0
        );
        write_lf(&orphan.join("unknown-artifact"), "fixture");
        assert_ne!(
            transition(
                "recover",
                &orphan_id,
                &allocation_token,
                "alloc-a",
                "unknown artifact"
            )
            .0,
            0
        );
        assert!(!ptr.exists());
        fs::remove_file(orphan.join("unknown-artifact")).unwrap();
        git_in(&wt, &["switch", "-q", "alloc-b"]);
        assert_ne!(
            transition(
                "recover",
                &orphan_id,
                &allocation_token,
                "alloc-b",
                "wrong branch"
            )
            .0,
            0
        );
        git_in(&wt, &["switch", "-q", "alloc-a"]);
        let (c, o, e) = transition(
            "recover",
            &orphan_id,
            &allocation_token,
            "alloc-a",
            "exact orphan",
        );
        assert_eq!(c, 0, "{o}\n{e}");
        assert_eq!(
            fs::read(&ptr).unwrap(),
            byte,
            "recover must publish original allocation epoch"
        );
        assert_eq!(
            transition(
                "recover",
                &orphan_id,
                &allocation_token,
                "alloc-a",
                "exact orphan"
            )
            .0,
            0
        );
        assert!(!orphan.join("progress.md").exists());
        let tok = field(&namespace_line(&status().1), "token");
        let saved_root = String::from_utf8(byte.clone())
            .unwrap()
            .lines()
            .find_map(|s| s.strip_prefix("worktree_root="))
            .unwrap()
            .to_string();
        let record = orphan
            .join(".worktree-lifecycle")
            .join(format!("release-{tok}"));
        write_lf(&record,&format!("schema=b3-worktree-release-v1\nnamespace={ns}\nrun_id={orphan_id}\nworktree_root={saved_root}\nowner_token={tok}\nsaved_branch=alloc-a\nrun_status=UNINITIALIZED\nreason=prepared fixture\n"));
        assert!(namespace_line(&status().1).contains("transition=PREPARED"));
        assert!(ptr.exists(), "prepared marker must not remove owner");
        let record_bytes = fs::read(&record).unwrap();
        let mut corrupt = record_bytes.clone();
        corrupt.extend_from_slice(b"reason=duplicate\n");
        fs::write(&record, &corrupt).unwrap(); // disposable malformed record fixture.
        assert_ne!(status().0, 0);
        assert_ne!(
            transition("release", &orphan_id, &tok, "alloc-a", "prepared fixture").0,
            0
        );
        assert!(ptr.exists());
        assert_eq!(fs::read(&record).unwrap(), corrupt);
        fs::write(&record, &record_bytes).unwrap();
        let (c, o, e) = transition("release", &orphan_id, &tok, "alloc-a", "prepared fixture");
        assert_eq!(c, 0, "{o}\n{e}");
        assert!(!ptr.exists());
        assert!(record.exists());
        assert_ne!(
            transition(
                "recover",
                &orphan_id,
                &allocation_token,
                "alloc-a",
                "released replay"
            )
            .0,
            0
        );
        assert!(!ptr.exists(), "released replay cannot grant ownership");
    }
}

#[test]
fn v2910_worktree_lifecycle_legacy_branch_and_cross_namespace_owner_denial() {
    let h = RunHarness::new("v2910-legacy-current", "ship");
    let wt = h.add_worktree("worker-01", "legacy-a");
    let wr = wt.to_str().unwrap();
    write_lf(&wt.join("README.md"), "fixture source\n");
    git_in(&wt, &["add", "README.md"]);
    git_in(&wt, &["commit", "-qm", "fixture source"]);
    let head = git_in(&wt, &["rev-parse", "HEAD"]);
    git_in(&wt, &["branch", "legacy-b"]);
    let (old_id, old) = RunHarness::create_run(&wt, &h.state_dir, "ship", "legacy");
    write_lf(
        &old.join("master-plan.md"),
        &ship_plan(
            "Legacy fixture",
            "1",
            &[("T001", "", "README.md", "fixture")],
        ),
    );
    write_lf(
        &old.join("progress.md"),
        &format!(
            "{}{}",
            progress_header_full(
                &old_id,
                wr,
                &RunHarness::common_dir_for(&wt),
                &RunHarness::b3_home_str(),
                "legacy-a",
                "test-plan",
                &head,
                "1",
                false
            ),
            pending_row("T001", wr, &head, "README.md", "none")
        ),
    );
    let manifest = |run: &Path, name: &str| {
        let path = run.join(format!("evidence/{name}.manifest"));
        let (rc, o, e) = h.b3(&[
            "guard",
            "evidence-check",
            "--repo-root",
            wr,
            "--source-paths",
            "README.md",
            "--manifest-path",
            path.to_str().unwrap(),
            "--write-manifest",
        ]);
        (rc, o, e, path)
    };
    let (rc, o, e, path) = manifest(&old, "positive");
    assert_eq!(rc, 0, "{o}\n{e}");
    assert!(path.is_file());
    git_in(&wt, &["switch", "-q", "legacy-b"]);
    let (rc, o, e, path) = manifest(&old, "wrong-branch");
    assert_ne!(rc, 0);
    assert!(format!("{o}\n{e}").contains("branch_mismatch"));
    assert!(!path.exists());
    git_in(&wt, &["switch", "-q", "legacy-a"]);

    // A legacy pointerless target remains inspectable. A managed current run
    // in the sibling namespace must deny parent publication to that target.
    let rd = old.parent().unwrap().parent().unwrap().join("current");
    let ptr = fs::read_dir(rd)
        .unwrap()
        .filter_map(Result::ok)
        .find(|entry| {
            fs::read_to_string(entry.path())
                .is_ok_and(|raw| raw.lines().next() == Some(old_id.as_str()))
        })
        .unwrap()
        .path();
    fs::remove_file(ptr).unwrap(); // disposable legacy ownerless fixture.
    let (rc, o, e, path) = manifest(&old, "before-managed");
    assert_eq!(rc, 0, "{o}\n{e}");
    assert!(path.is_file());
    let (rc, o, e) = h.b3(&[
        "guard",
        "worktree-lifecycle",
        "--repo-root",
        wr,
        "--namespace",
        "research-ship",
        "--action",
        "reuse",
        "--run-id",
        "none",
        "--expected-token",
        "none",
        "--expected-head",
        &head,
        "--expected-branch",
        "legacy-a",
        "--slug",
        "managed",
    ]);
    assert_eq!(rc, 0, "{o}\n{e}");
    let (rc, o, e, path) = manifest(&old, "cross-ns-denied");
    assert_ne!(rc, 0);
    assert!(format!("{o}\n{e}").contains("managed owner in other namespace"));
    assert!(!path.exists());
}

#[test]
fn v2910_managed_allocation_anchor_rejects_preinit_branch_switch_and_missing_anchor() {
    for ns in ["ship", "research-ship"] {
        let research = ns == "research-ship";
        let h = RunHarness::new("v2910-alloc-anchor", ns);
        let wt = h.add_worktree("worker-01", "anchor-a");
        let wr = wt.to_str().unwrap();
        write_lf(&wt.join("README.md"), "allocation source\n");
        git_in(&wt, &["add", "README.md"]);
        git_in(&wt, &["commit", "-qm", "allocation base"]);
        let base = git_in(&wt, &["rev-parse", "HEAD"]);
        git_in(&wt, &["branch", "anchor-b"]);
        let (rc, o, e) = h.b3(&[
            "guard",
            "worktree-lifecycle",
            "--repo-root",
            wr,
            "--namespace",
            ns,
            "--action",
            "reuse",
            "--run-id",
            "none",
            "--expected-token",
            "none",
            "--expected-head",
            &base,
            "--expected-branch",
            "anchor-a",
            "--slug",
            "anchor",
        ]);
        assert_eq!(rc, 0, "{o}\n{e}");
        let id = o
            .split_whitespace()
            .find_map(|s| s.strip_prefix("run="))
            .unwrap()
            .to_string();
        let (rc, o, e) = h.b3(&[
            "guard",
            "resolve-run",
            "--repo-root",
            wr,
            "--namespace",
            ns,
            "--run-id",
            &id,
        ]);
        assert_eq!(rc, 0, "{o}\n{e}");
        let run = PathBuf::from(o.trim());
        let anchor = run.join(".worktree-allocation");
        let original = fs::read(&anchor).unwrap();
        let task = if research { "U001" } else { "T001" };
        let plan_name = if research {
            "research-plan.md"
        } else {
            "master-plan.md"
        };
        let plan = if research {
            "# Research Plan: Allocation fixture\n- plan_id: test-plan\n- version: 1\n## Units\n### U001\n- question: Fixture?\n- depends_on: []\n- owned_files: README.md\n- acceptance_criteria: AC1: fixture\n- verification: echo check\n".into()
        } else {
            ship_plan(
                "Anchor fixture",
                "1",
                &[("T001", "", "README.md", "fixture")],
            )
        };
        write_lf(&run.join(plan_name), &plan);
        let progress = |branch: &str| {
            let hdr = progress_header_full(
                &id,
                wr,
                &RunHarness::common_dir_for(&wt),
                &RunHarness::b3_home_str(),
                branch,
                "test-plan",
                &base,
                "1",
                research,
            );
            // A valid header alone is sufficient for this owner-publication anchor witness.
            write_lf(&run.join("progress.md"), &hdr);
        };
        let manifest = |name: &str| {
            let path = run.join(format!("evidence/{name}.manifest"));
            let (rc, o, e) = h.b3(&[
                "guard",
                "evidence-check",
                "--repo-root",
                wr,
                "--source-paths",
                "README.md",
                "--manifest-path",
                path.to_str().unwrap(),
                "--write-manifest",
            ]);
            (rc, o, e, path)
        };
        git_in(&wt, &["switch", "-q", "anchor-b"]);
        progress("anchor-b"); // disposable false init identity, not real writing authority.
        let (rc, o, e, path) = manifest("wrong-branch");
        assert_ne!(rc, 0);
        assert!(
            format!("{o}\n{e}").contains("immutable allocation anchor"),
            "{o}\n{e}"
        );
        assert!(!path.exists());
        assert_ne!(
            h.b3(&[
                "guard",
                "resolve-run",
                "--repo-root",
                wr,
                "--namespace",
                ns,
                "--run-id",
                &id,
                "--set-current"
            ])
            .0,
            0
        );
        git_in(&wt, &["switch", "-q", "anchor-a"]);
        write_lf(&wt.join("descendant.txt"), "valid descendant\n");
        git_in(&wt, &["add", "descendant.txt"]);
        git_in(&wt, &["commit", "-qm", "descendant"]);
        progress("anchor-a"); // exact allocation base, current HEAD is a descendant.
        let (rc, o, e, path) = manifest("descendant");
        assert_eq!(rc, 0, "{o}\n{e}");
        assert!(path.is_file());
        fs::remove_file(&anchor).unwrap(); // disposable corrupt allocated anchor.
        let (rc, _, _, path) = manifest("missing-anchor");
        assert_ne!(rc, 0);
        assert!(!path.exists());
        assert_ne!(
            h.b3(&[
                "guard",
                "resolve-run",
                "--repo-root",
                wr,
                "--namespace",
                ns,
                "--run-id",
                &id,
                "--set-current"
            ])
            .0,
            0
        );
        fs::write(&anchor, &original).unwrap();
        let marker = run.join(".worktree-lifecycle");
        let moved = run.join(".worktree-lifecycle-fixture-lost");
        fs::rename(&marker, &moved).unwrap(); // disposable partial-loss witness, anchor remains.
        let (rc, _, _, path) = manifest("missing-marker");
        assert_ne!(rc, 0);
        assert!(!path.exists());
        assert_ne!(
            h.b3(&[
                "guard",
                "resolve-run",
                "--repo-root",
                wr,
                "--namespace",
                ns,
                "--run-id",
                &id,
                "--set-current"
            ])
            .0,
            0
        );
        fs::rename(&moved, &marker).unwrap();
        let (rc, o, e, path) = manifest("restored");
        assert_eq!(rc, 0, "{o}\n{e}");
        assert!(path.is_file());
        assert!(run.join(".worktree-lifecycle/.origin").is_file());
        assert!(task == "T001" || task == "U001");
    }
}

#[test]
fn v2910_worktree_lifecycle_pass_idle_and_dispatch_reuse_race() {
    // Use the existing fully verified XS/LOW positive fixture, not merely a
    // pending checkpoint with a manually changed run_status.
    let mut h = RunHarness::new("v2910-pass-race", "ship");
    let root = h.repo_str();
    let branch = RunHarness::branch_for(&h.repo);
    let base = h.head_sha();
    h.write_plan(S28_ONE_TASK_PLAN);
    let head = h.commit_file("src/t1.rs", "pub fn t1() -> i32 { 1 }\n", "T001");
    let check = h.verify_task(&h.repo, "T001", "echo ok_done", "src/t1.rs");
    assert_eq!(check.0, 0, "{check:?}");
    let fp = h.task_fp("T001");
    let receipt = h.receipt_path("T001");
    let header = h
        .progress_header(&base, "1")
        .replace("- run_status: running", "- run_status: PASS");
    h.write_progress(&format!(
        "{header}{}",
        done_row(
            "T001",
            &root,
            &base,
            "src/t1.rs",
            &head,
            &receipt,
            &fp,
            "a1"
        )
    ));
    let (rc, j, raw) = h.run_check_json(&[]);
    assert_eq!(rc, 0, "{raw}");
    assert_eq!(
        json_str(j.get("governance").unwrap(), "release"),
        "CANDIDATE_READY",
        "{raw}"
    );
    let prior_progress = fs::read(h.run_dir.join("progress.md")).unwrap();
    let prior_receipt = fs::read(&receipt).unwrap();
    let prior_dir = h.run_dir.clone();
    let prior_id = h.run_id.clone();
    fn field(raw: &str, name: &str) -> String {
        let p = format!("{name}=");
        raw.split_whitespace()
            .find_map(|s| s.strip_prefix(&p))
            .unwrap()
            .to_string()
    }
    let status = |h: &RunHarness| {
        h.b3(&[
            "guard",
            "worktree-lifecycle",
            "--action",
            "status",
            "--namespace",
            "ship",
            "--repo-root",
            &root,
        ])
    };
    let token = |h: &RunHarness| {
        let r = status(h);
        assert_eq!(r.0, 0, "{r:?}");
        field(
            r.1.lines()
                .find(|s| s.starts_with("namespace=ship "))
                .unwrap(),
            "token",
        )
    };
    let old_token = token(&h);
    let reuse = |h: &RunHarness, id: &str, tok: &str, slug: &str, reason: Option<&str>| {
        let mut args = vec![
            "guard",
            "worktree-lifecycle",
            "--action",
            "reuse",
            "--namespace",
            "ship",
            "--repo-root",
            &root,
            "--run-id",
            id,
            "--expected-token",
            tok,
            "--expected-head",
            &head,
            "--expected-branch",
            &branch,
            "--slug",
            slug,
        ];
        if let Some(reason) = reason {
            args.extend(["--reason", reason]);
        }
        h.b3(&args)
    };
    let automatic = reuse(&h, &prior_id, &old_token, "automatic", None);
    assert_eq!(automatic.0, 0, "{automatic:?}");
    h.run_id = field(&automatic.1, "run");
    let new = h.b3(&[
        "guard",
        "resolve-run",
        "--repo-root",
        &root,
        "--run-id",
        &h.run_id,
    ]);
    assert_eq!(new.0, 0, "{new:?}");
    h.run_dir = PathBuf::from(new.1.trim());
    assert_ne!(h.run_id, prior_id);
    assert_eq!(
        fs::read(prior_dir.join("progress.md")).unwrap(),
        prior_progress
    );
    assert_eq!(fs::read(&receipt).unwrap(), prior_receipt);
    assert!(fs::read_to_string(
        prior_dir
            .join(".worktree-lifecycle")
            .join(format!("release-{old_token}"))
    )
    .unwrap()
    .contains("reason=PASS_IDLE_REUSE"));
    h.write_plan(S28_ONE_TASK_PLAN);
    h.write_progress(&format!(
        "{}{}",
        h.progress_header(&head, "1"),
        pending_row("T001", &root, &head, "src/t1.rs", "none")
    ));
    let active_fp = h.task_fp("T001");
    let active_token = token(&h);
    let active_history = fs::read(h.run_dir.join("progress.md")).unwrap();
    let gate = std::sync::Barrier::new(2);
    let (dispatch, replacement) = std::thread::scope(|s| {
        let d = s.spawn(|| {
            gate.wait();
            h.dispatch_record(
                "T001",
                "race-worker",
                "1",
                &active_fp,
                "SHARED_READ_ONLY",
                &h.repo,
                "",
                "src/t1.rs",
            )
        });
        let r = s.spawn(|| {
            gate.wait();
            reuse(
                &h,
                &h.run_id,
                &active_token,
                "race",
                Some("reconciled fixture end"),
            )
        });
        (d.join().unwrap(), r.join().unwrap())
    });
    assert_ne!(
        dispatch.0 == 0,
        replacement.0 == 0,
        "dispatch={dispatch:?}, reuse={replacement:?}"
    );
    assert_eq!(
        fs::read(h.run_dir.join("progress.md")).unwrap(),
        active_history
    );
    if dispatch.0 == 0 {
        assert_eq!(token(&h), active_token, "lost dispatch owner");
        assert!(!h
            .run_dir
            .join(".worktree-lifecycle")
            .join(format!("release-{active_token}"))
            .exists());
        let exit = h.dispatch_exit("T001", "race-worker", true, "completed");
        assert_eq!(exit.0, 0, "{exit:?}");
        assert_eq!(
            reuse(
                &h,
                &h.run_id,
                &active_token,
                "after-dispatch",
                Some("reconciled fixture end")
            )
            .0,
            0
        );
    } else {
        assert_ne!(token(&h), active_token);
        assert_eq!(
            field(&replacement.1, "run"),
            field(
                status(&h)
                    .1
                    .lines()
                    .find(|s| s.starts_with("namespace=ship "))
                    .unwrap(),
                "current"
            )
        );
    }
}

#[test]
fn v2910_worktree_lifecycle_genuine_legacy_pointer_transition() {
    for (reuse, interrupted, root_bearing) in [
        (false, false, false),
        (true, false, false),
        (false, true, false),
        (true, true, false),
        (false, false, true),
        (true, false, true),
        (false, true, true),
        (true, true, true),
    ] {
        let h = RunHarness::new("v2910-old-pointer", "ship");
        let root = h.repo_str();
        let branch = RunHarness::branch_for(&h.repo);
        let head = h.head_sha();
        h.write_plan(S28_ONE_TASK_PLAN);
        h.write_progress(&format!(
            "{}{}",
            h.progress_header(&head, "1"),
            pending_row("T001", &root, &head, "src/t1.rs", "none")
        ));
        let pointer = fs::read_dir(
            h.run_dir
                .parent()
                .unwrap()
                .parent()
                .unwrap()
                .join("current"),
        )
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
        let current_raw = fs::read_to_string(&pointer).unwrap();
        let root_record = current_raw
            .lines()
            .find(|line| line.starts_with("worktree_root="))
            .unwrap();
        let old = if root_bearing {
            format!("{}\n{root_record}\n", h.run_id)
        } else {
            format!("{}\n", h.run_id)
        };
        write_lf(&pointer, &old);
        let token = b3::fs::sha256_bytes_hex(old.as_bytes());
        let status = || {
            h.b3(&[
                "guard",
                "worktree-lifecycle",
                "--repo-root",
                &root,
                "--action",
                "status",
            ])
        };
        let transition = || {
            h.b3(&[
                "guard",
                "worktree-lifecycle",
                "--repo-root",
                &root,
                "--action",
                if reuse { "reuse" } else { "release" },
                "--run-id",
                &h.run_id,
                "--expected-token",
                &token,
                "--expected-head",
                &head,
                "--expected-branch",
                &branch,
                "--reason",
                "legacy fixture",
                "--slug",
                "next",
            ])
        };
        if interrupted {
            // Disposable crash witness: durable exact old token before record publication.
            let lifecycle = h.run_dir.join(".worktree-lifecycle");
            fs::create_dir(&lifecycle).unwrap();
            write_lf(
                &lifecycle.join(".origin"),
                &format!("legacy-pending:{token}\n"),
            );
            if reuse {
                write_lf(&lifecycle.join(format!("release-{token}")), &format!("schema=b3-worktree-release-v1\nnamespace=ship\nrun_id={}\n{root_record}\nowner_token={token}\nsaved_branch={branch}\nrun_status=running\nreason=legacy fixture\n", h.run_id));
                assert!(status().1.contains("transition=PREPARED"));
            }
        }
        assert_eq!(status().0, 0);
        if interrupted {
            assert!(status().1.contains("transition=PREPARED"));
        }
        let r = transition();
        assert_eq!(r.0, 0, "legacy reuse={reuse}: {r:?}");
        assert_ne!(
            status()
                .1
                .lines()
                .find(|s| s.starts_with("namespace=ship "))
                .unwrap()
                .split_whitespace()
                .nth(1)
                .unwrap(),
            format!("current={}", h.run_id)
        );
        if !reuse {
            assert_eq!(transition().0, 0, "old release retry must be idempotent");
            let adopted = h.b3(&[
                "guard",
                "resolve-run",
                "--repo-root",
                &root,
                "--run-id",
                &h.run_id,
                "--set-current",
            ]);
            assert_eq!(adopted.0, 0, "{adopted:?}");
            let modern = fs::read(&pointer).unwrap();
            write_lf(&pointer, &old);
            assert_ne!(status().0, 0);
            assert_ne!(transition().0, 0);
            assert_eq!(fs::read_to_string(&pointer).unwrap(), old);
            fs::write(&pointer, modern).unwrap();
            assert_eq!(status().0, 0);
        }
    }
}

#[test]
fn v2910_f10_verify_recovery_status_is_read_only() {
    let h = RunHarness::new("ri-f10-status", "ship");
    let (other_id, other_dir) =
        RunHarness::create_run(&h.repo, &h.state_dir, "research-ship", "other");
    let query = |extra: &[&str]| {
        let r = h.repo_str();
        let mut args = vec![
            "guard",
            "verify-recovery",
            "--action",
            "status",
            "--namespace",
            "ship",
            "--repo-root",
            &r,
            "--run-id",
            &h.run_id,
        ];
        args.extend_from_slice(extra);
        h.b3(&args)
    };
    let (rc, out, err) = query(&[]);
    assert_eq!(rc, 0, "{out}\n{err}");
    assert!(out.contains("NO_CLAIMS_OBSERVED"), "{out}");
    assert!(
        out.contains("SELECTED_NAMESPACE_COARSE_NON_ATOMIC"),
        "{out}"
    );
    assert!(out.contains("REPEATED_COARSE_OBSERVATION_ONLY"), "{out}");

    let receipt = h.run_dir.join("evidence").join("status.verify");
    let receipt_text = receipt.to_string_lossy().replace('\\', "/");
    let receipt_canon = receipt_text.strip_prefix("//?/").unwrap_or(&receipt_text);
    let receipt_key = b3::fs::sha256_bytes_hex(receipt_canon.to_lowercase().as_bytes());
    let execution = h
        .run_dir
        .join(format!(".verify-active-{}.lock", "a".repeat(64)));
    let destination = h.run_dir.join(format!(".verify-dest-{receipt_key}.lock"));
    let token1 = "b3-verify-active-v1:1:1.1";
    let token2 = format!("b3-verify-active-v2:1:1.1\nroot={}", h.repo_str());
    write_lf(&execution, token1);
    write_lf(&destination, &token2);
    let (rc, out, err) = query(&["--receipt-path", &receipt_text]);
    assert_eq!(rc, 2, "{out}\n{err}");
    for expected in [
        "claims=2",
        "kind=execution",
        "kind=destination",
        "root_relation=MATCHES_CURRENT_PATH",
        "attempt=UNKNOWN",
        "ACTIVE_OR_ABANDONED",
        "BLOCKED_NO_QUIESCENCE_PROOF",
    ] {
        assert!(out.contains(expected), "missing {expected}: {out}");
    }
    assert!(
        out.contains(&b3::fs::sha256_bytes_hex(token1.as_bytes())),
        "{out}"
    );
    assert!(
        out.contains(&b3::fs::sha256_bytes_hex(token2.as_bytes())),
        "{out}"
    );
    assert!(
        out.contains(&format!("destination={receipt_canon:?}")),
        "{out}"
    );
    assert!(!out.contains("b3-verify-active-v"), "{out}");
    assert!(!receipt.exists(), "read-only query created destination");
    assert_eq!(fs::read_to_string(&execution).unwrap(), token1);
    assert_eq!(fs::read_to_string(&destination).unwrap(), token2);

    let malformed = h.run_dir.join(".verify-active-not-valid.lock");
    write_lf(&malformed, "private malformed token");
    let (rc, out, err) = query(&[]);
    assert_eq!(rc, 2, "{out}\n{err}");
    assert!(out.contains("MALFORMED_FILENAME"), "{out}");
    assert!(!out.contains("private malformed token"), "{out}");
    assert!(!out.contains(".verify-active-not-valid.lock"), "{out}");
    write_lf(&execution, "invalid token");
    let (rc, out, err) = query(&[]);
    assert_eq!(rc, 2, "{out}\n{err}");
    assert!(out.contains("UNSAFE_OR_MALFORMED_TOKEN"), "{out}");
    assert!(!out.contains("invalid token"), "{out}");

    let (rc, out, err) = h.b3(&[
        "guard",
        "verify-recovery",
        "--action",
        "status",
        "--namespace",
        "research-ship",
        "--repo-root",
        &h.repo_str(),
        "--run-id",
        &other_id,
    ]);
    assert_eq!(rc, 0, "{out}\n{err}");
    assert!(out.contains("NO_CLAIMS_OBSERVED"), "{out}");
    let other_receipt = other_dir.join("evidence").join("other.verify");
    let (rc, out, err) = query(&["--receipt-path", &other_receipt.to_string_lossy()]);
    assert_eq!(rc, 1, "{out}\n{err}");
    assert!(!other_receipt.exists());
    let (rc, out, err) = h.b3(&[
        "guard",
        "verify-recovery",
        "--action",
        "recover",
        "--namespace",
        "ship",
        "--repo-root",
        &h.repo_str(),
        "--run-id",
        &h.run_id,
    ]);
    assert_eq!(rc, 1, "{out}\n{err}");
    assert_eq!(fs::read_to_string(&execution).unwrap(), "invalid token");
    assert_eq!(fs::read_to_string(&destination).unwrap(), token2);
    assert_eq!(
        fs::read_to_string(&malformed).unwrap(),
        "private malformed token"
    );
}

fn f14_rejected_prepared_reuse_preserves_managed_state(ns: &str) {
    fn state_tree(root: &Path) -> Vec<(PathBuf, Option<Vec<u8>>)> {
        fn walk(root: &Path, at: &Path, out: &mut Vec<(PathBuf, Option<Vec<u8>>)>) {
            for entry in fs::read_dir(at).unwrap() {
                let entry = entry.unwrap();
                let path = entry.path();
                let rel = path.strip_prefix(root).unwrap().to_path_buf();
                if entry.file_type().unwrap().is_dir() {
                    out.push((rel, None));
                    walk(root, &path, out);
                } else {
                    out.push((rel, Some(fs::read(&path).unwrap())));
                }
            }
        }
        let mut entries = Vec::new();
        walk(root, root, &mut entries);
        entries.sort();
        entries
    }

    {
        let h = RunHarness::new("v2910-f14-rejection", ns);
        let wt = h.add_worktree("worker-01", "alloc-a");
        let wr = wt.to_str().unwrap();
        let head = git_in(&wt, &["rev-parse", "HEAD"]);
        let call = |args: &[&str]| {
            let mut prefix = vec![
                "guard",
                "worktree-lifecycle",
                "--repo-root",
                wr,
                "--namespace",
                ns,
            ];
            prefix.extend_from_slice(args);
            h.b3(&prefix)
        };
        let status = || call(&["--action", "status"]);
        let reuse = |id: &str, token: &str, reason: &str| {
            call(&[
                "--action",
                "reuse",
                "--run-id",
                id,
                "--expected-token",
                token,
                "--expected-head",
                &head,
                "--expected-branch",
                "alloc-a",
                "--slug",
                "f14",
                "--reason",
                reason,
            ])
        };
        let field = |raw: &str, key: &str| -> String {
            let prefix = format!("{key}=");
            raw.split_whitespace()
                .find_map(|s| s.strip_prefix(&prefix))
                .unwrap()
                .into()
        };
        let first = reuse("none", "none", "");
        assert_eq!(first.0, 0, "{first:?}");
        let id = field(&first.1, "run");
        let current = status();
        assert_eq!(current.0, 0, "{current:?}");
        let line = current
            .1
            .lines()
            .find(|line| line.starts_with(&format!("namespace={ns} ")))
            .unwrap();
        let tok = field(line, "token");
        assert!(line.contains("run_status=UNINITIALIZED"), "{line}");
        let resolved = h.b3(&[
            "guard",
            "resolve-run",
            "--repo-root",
            wr,
            "--namespace",
            ns,
            "--run-id",
            &id,
        ]);
        assert_eq!(resolved.0, 0, "{resolved:?}");
        let old = PathBuf::from(resolved.1.trim());
        let ns_dir = old.parent().unwrap().parent().unwrap();
        let pointer = fs::read_dir(ns_dir.join("current"))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .find(|path| {
                fs::read_to_string(path).is_ok_and(|raw| raw.lines().next() == Some(id.as_str()))
            })
            .unwrap();
        let raw_ptr = fs::read_to_string(&pointer).unwrap();
        let root = raw_ptr
            .lines()
            .find_map(|s| s.strip_prefix("worktree_root="))
            .unwrap();
        let record = old
            .join(".worktree-lifecycle")
            .join(format!("release-{tok}"));
        write_lf(&record,&format!("schema=b3-worktree-release-v1\nnamespace={ns}\nrun_id={id}\nworktree_root={root}\nowner_token={tok}\nsaved_branch=alloc-a\nrun_status=UNINITIALIZED\nreason=prepared fixture\n"));
        let prepared = status();
        assert_eq!(prepared.0, 0, "{prepared:?}");
        assert!(prepared.1.contains("transition=PREPARED"), "{prepared:?}");
        let before = state_tree(&h.state_dir);
        for _ in 0..3 {
            let rejected = reuse(&id, &tok, "conflicting reason");
            assert_eq!(rejected.0, 2, "{rejected:?}");
            assert!(
                format!("{} {}", rejected.1, rejected.2).contains("conflicting prepared release"),
                "{rejected:?}"
            );
            let after = state_tree(&h.state_dir);
            assert_eq!(
                before.iter().map(|(p, _)| p).collect::<Vec<_>>(),
                after.iter().map(|(p, _)| p).collect::<Vec<_>>(),
                "{ns}: rejected reuse added/removed managed entries"
            );
            assert_eq!(before, after, "{ns}: rejected reuse modified managed bytes");
            assert_eq!(status().1, prepared.1, "{ns}: prepared snapshot changed");
        }
        // A matching retry is still eligible; concurrent matching requests
        // using the same old owner token must result in exactly one allocation.
        let count = fs::read_dir(ns_dir.join("runs")).unwrap().count();
        let results = std::thread::scope(|scope| {
            let a = scope.spawn(|| reuse(&id, &tok, "prepared fixture"));
            let b = scope.spawn(|| reuse(&id, &tok, "prepared fixture"));
            [a.join().unwrap(), b.join().unwrap()]
        });
        assert_eq!(
            results.iter().filter(|r| r.0 == 0).count(),
            1,
            "{results:?}"
        );
        assert_eq!(
            fs::read_dir(ns_dir.join("runs")).unwrap().count(),
            count + 1
        );
        assert!(record.is_file());
        assert_ne!(fs::read_to_string(&pointer).unwrap(), raw_ptr);
        let after = state_tree(&h.state_dir);
        assert_ne!(reuse(&id, &tok, "prepared fixture").0, 0);
        assert_eq!(
            state_tree(&h.state_dir),
            after,
            "{ns}: stale retry mutated state"
        );
    }
}

#[test]
fn v2910_f14_rejected_prepared_reuse_preserves_managed_state_ship() {
    f14_rejected_prepared_reuse_preserves_managed_state("ship");
}

#[test]
fn v2910_f14_rejected_prepared_reuse_preserves_managed_state_research_ship() {
    f14_rejected_prepared_reuse_preserves_managed_state("research-ship");
}

#[test]
fn v2911_w12_resume_packet_emits_cross_agent_handover_fields() {
    let h = RunHarness::new("v2911-w12-handover", "ship");
    let base = h.head_sha();
    let root = h.repo_str();
    h.write_plan(
        "# Plan\n- plan_id: w12-handover\n- version: 1\n## Tasks\n\
         ### T001\n- depends_on: []\n- scope: src/a.rs\n- acceptance_criteria:\n  - AC1: a\n- verification: echo ok\n\
         ### T002\n- depends_on: [T001]\n- scope: src/b.rs\n- acceptance_criteria:\n  - AC1: b\n- verification: echo ok\n",
    );
    let fp1 = h.task_fp("T001");
    let fp2 = h.task_fp("T002");
    h.write_progress(&format!(
        "{}{}{}",
        h.progress_header(&base, "1"),
        pending_row("T001", &root, &base, "src/a.rs", &fp1),
        pending_row("T002", &root, &base, "src/b.rs", &fp2),
    ));

    let (cj, oj, ej) = h.b3(&[
        "guard",
        "run-check",
        "--repo-root",
        &root,
        "--resume-packet",
        "--format",
        "json",
    ]);
    assert!(matches!(cj, 0 | 2), "json resume-packet failed: {oj}\n{ej}");
    for expected in [
        "\"handover_branch\":",
        "\"handover_head\":",
        "\"handover_completed_tasks\":",
        "\"handover_remaining_tasks\":",
        "\"handover_auth_boundary\":\"no_host_approval_transfer\"",
        "\"T001\"",
        "\"T002\"",
    ] {
        assert!(oj.contains(expected), "missing {expected} in JSON:\n{oj}");
    }

    let (cc, oc, ec) = h.b3(&[
        "guard",
        "run-check",
        "--repo-root",
        &root,
        "--resume-packet",
    ]);
    assert!(
        matches!(cc, 0 | 2),
        "compact resume-packet failed: {oc}\n{ec}"
    );
    assert!(
        oc.contains("handover_branch=")
            && oc.contains("handover_head=")
            && oc.contains("handover_completed_tasks=none")
            && oc.contains("handover_remaining_tasks=T001,T002")
            && oc.contains("handover_auth_boundary=no_host_approval_transfer"),
        "missing handover fields in compact packet:\n{oc}"
    );
}
