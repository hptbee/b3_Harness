//! Advisory presentation helpers for `b3 guard diff-scope` (T024, T029, R04, R05, C6).
//!
//! Kept separate from `src/guard/scope.rs` so core classification/partitioning identity
//! (`adaptive_policy_sha256` hashing `include_str!("scope.rs")` and `include_str!("inventory.rs")`)
//! remains cryptographically faithful to v2.9.10 when only advisory presentation changes.

use crate::error::B3Error;
use crate::fs::normalize_repo_root;
use crate::git::{assert_valid_git_rev, run_git};
use crate::guard::scope::{
    get_raw_module_group, is_behavioral_instruction_path, run_diff_scope as core_run_diff_scope,
    test_contract_path, test_doc_or_asset_path,
};
use std::path::Path;

fn is_ordinary_doc_or_asset_path(rel_path: &str) -> bool {
    test_doc_or_asset_path(rel_path)
        && !is_behavioral_instruction_path(rel_path)
        && !crate::guard::verify::is_dependency_or_config_manifest(rel_path)
}

fn parse_csv_or_none(val: &str) -> Vec<String> {
    let t = val.trim();
    if t.is_empty() || t == "none" {
        Vec::new()
    } else {
        t.split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect()
    }
}

/// Executes `b3 guard diff-scope` by delegating authoritative classification to
/// `guard::scope::run_diff_scope` and splicing additive advisory fields (`delta_affected_modules`,
/// `delta_unchanged_modules`, `delta_review_hint`, `suggested_test_targets`).
pub fn run_diff_scope(
    repo_root_arg: &str,
    base_sha_arg: &str,
    prev_sha_arg: &str,
    target_ref_arg: &str,
    ignore_dirty_paths_arg: &str,
) -> Result<(String, i32), B3Error> {
    // Pin any non-working-tree target ref to an exact commit SHA once before calling
    // `core_run_diff_scope` so core classification and advisory helpers inspect the exact same commit.
    let target_trim = target_ref_arg.trim();
    let (pinned_target_arg, target_commit_sha) =
        if !target_trim.is_empty() && target_trim != "working_tree" {
            let repo_root = normalize_repo_root(repo_root_arg)?;
            let sha = assert_valid_git_rev(
                &repo_root,
                target_trim,
                "commit",
                "DIFF_SCOPE_FAIL",
                "target_ref",
            )?;
            (sha.clone(), sha)
        } else {
            (target_ref_arg.to_string(), String::new())
        };

    let (base_out, rc) = core_run_diff_scope(
        repo_root_arg,
        base_sha_arg,
        prev_sha_arg,
        &pinned_target_arg,
        ignore_dirty_paths_arg,
    )?;
    if rc != 0 {
        return Ok((base_out, rc));
    }

    let repo_root = normalize_repo_root(repo_root_arg)?;
    let mut review_files: Vec<String> = Vec::new();
    let mut delta_files: Vec<String> = Vec::new();
    let mut has_delta_line = false;
    let mut risk_level = String::new();
    let mut rec_scope = String::new();
    let mut rec_reason = String::new();
    let mut final_review_required = false;

    for line in base_out.lines() {
        if let Some(v) = line.strip_prefix("review_files=") {
            review_files = parse_csv_or_none(v);
        } else if let Some(v) = line.strip_prefix("delta_files=") {
            has_delta_line = true;
            delta_files = parse_csv_or_none(v);
        } else if let Some(v) = line.strip_prefix("risk_level=") {
            risk_level = v.trim().to_string();
        } else if let Some(v) = line.strip_prefix("recommended_verify_scope=") {
            rec_scope = v.trim().to_string();
        } else if let Some(v) = line.strip_prefix("verify_scope_reason=") {
            rec_reason = v.trim().to_string();
        } else if let Some(v) = line.strip_prefix("final_review_required=") {
            final_review_required = v.trim() == "true";
        }
    }

    let suggested_tests = derive_suggested_test_targets(
        &repo_root,
        &target_commit_sha,
        &rec_scope,
        &rec_reason,
        &review_files,
        &delta_files,
    );
    let delta_block = if has_delta_line {
        let (delta_aff, delta_unch) = derive_delta_affected_modules(&delta_files, &review_files);
        let delta_hint = derive_delta_review_hint(
            &repo_root,
            &target_commit_sha,
            &rec_scope,
            &risk_level,
            final_review_required,
            &delta_files,
        );
        Some((delta_aff, delta_unch, delta_hint))
    } else {
        None
    };

    let mut out_lines: Vec<String> = Vec::new();
    for line in base_out.lines() {
        out_lines.push(line.to_string());
        if line.starts_with("delta_files=") {
            if let Some((ref aff, ref unch, ref hint)) = delta_block {
                out_lines.push(format!("delta_affected_modules={aff}"));
                out_lines.push(format!("delta_unchanged_modules={unch}"));
                out_lines.push(format!("delta_review_hint={hint}"));
            }
        } else if line.starts_with("verify_scope_reason=") {
            out_lines.push(format!("suggested_test_targets={suggested_tests}"));
        }
    }
    Ok((out_lines.join("\n"), 0))
}

/// Derives sorted unique lexical module groups touched by `--prev-sha` delta vs unchanged cumulative modules (T024).
/// ADVISORY ONLY: lexical path grouping does NOT prove dependency closure or override `review-ledger` invalidation (R04).
fn derive_delta_affected_modules(
    delta_files: &[String],
    review_files: &[String],
) -> (String, String) {
    let mut delta_mods: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for p in delta_files {
        delta_mods.insert(get_raw_module_group(p));
    }
    let mut unchanged_mods: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for p in review_files {
        let g = get_raw_module_group(p);
        if !delta_mods.contains(&g) {
            unchanged_mods.insert(g);
        }
    }
    let aff = if delta_mods.is_empty() {
        "none".to_string()
    } else {
        delta_mods.into_iter().collect::<Vec<_>>().join(",")
    };
    let unch = if unchanged_mods.is_empty() {
        "none".to_string()
    } else {
        unchanged_mods.into_iter().collect::<Vec<_>>().join(",")
    };
    (aff, unch)
}

/// Classifies whether `--prev-sha` delta path-group hints require conservative widening (R04).
fn derive_delta_review_hint(
    repo_root: &Path,
    target_commit_sha: &str,
    rec_scope: &str,
    risk_level: &str,
    final_review_required: bool,
    delta_files: &[String],
) -> String {
    if delta_files.is_empty() {
        return "advisory_path_groups_only".to_string();
    }
    if risk_level == "CRITICAL" {
        return "widen_cumulative:critical_risk".to_string();
    }
    if delta_files
        .iter()
        .any(|p| crate::guard::verify::is_dependency_or_config_manifest(p))
    {
        return "widen_cumulative:manifest_or_config".to_string();
    }
    if delta_files.iter().any(|p| test_contract_path(p)) {
        return "widen_cumulative:shared_contract".to_string();
    }
    if delta_files
        .iter()
        .any(|p| is_behavioral_instruction_path(p))
    {
        return "widen_cumulative:behavioral_instructions".to_string();
    }
    let deleted_in_delta = if target_commit_sha.is_empty() {
        delta_files
            .iter()
            .any(|p| !std::fs::symlink_metadata(repo_root.join(p)).is_ok_and(|m| m.is_file()))
    } else {
        delta_files.iter().any(|p| {
            run_git(
                repo_root,
                &["cat-file", "-e", &format!("{target_commit_sha}:{p}")],
                &[] as &[(&str, &str)],
                None,
            )
            .map(|o| o.exit_code != 0)
            .unwrap_or(true)
        })
    };
    if deleted_in_delta {
        return "widen_cumulative:deleted_or_renamed".to_string();
    }
    if rec_scope == "full" {
        return "widen_cumulative:full_verify_scope".to_string();
    }
    if final_review_required {
        return "widen_cumulative:final_review_trigger".to_string();
    }
    "advisory_path_groups_only".to_string()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum JsTestRunner {
    Vitest,
    Jest,
    NodeTest,
    UnknownOrAmbiguous,
}

#[derive(Default)]
struct JsRunnerSignals {
    vitest: bool,
    jest: bool,
    node_test: bool,
    other_unit: bool,
    e2e_spec_conflict: bool,
}

enum SafeFileCheck {
    Regular(std::path::PathBuf),
    Missing,
    Unsafe,
}

fn is_safe_repo_rel_path(rel: &str) -> bool {
    !rel.is_empty()
        && !rel.starts_with('/')
        && !rel.starts_with('\\')
        && !rel.contains('\\')
        && !Path::new(rel).is_absolute()
        && !rel
            .split('/')
            .any(|seg| seg.is_empty() || seg == "." || seg == ".." || seg.contains(':'))
}

fn check_safe_regular_file(repo_root: &Path, rel: &str) -> SafeFileCheck {
    if !is_safe_repo_rel_path(rel) || !crate::fs::test_no_reparse_segments(repo_root, rel) {
        return SafeFileCheck::Unsafe;
    }
    let full = repo_root.join(rel);
    match std::fs::symlink_metadata(&full) {
        Ok(meta) => {
            if crate::fs::is_reparse_or_symlink_meta(&meta) || !meta.is_file() {
                SafeFileCheck::Unsafe
            } else {
                SafeFileCheck::Regular(full)
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => SafeFileCheck::Missing,
        Err(_) => SafeFileCheck::Unsafe,
    }
}

fn read_bounded_utf8_file(path: &Path, max_bytes: usize) -> Option<String> {
    use std::io::Read;
    let file = std::fs::File::open(path).ok()?;
    let mut buf = Vec::new();
    file.take((max_bytes + 1) as u64)
        .read_to_end(&mut buf)
        .ok()?;
    if buf.len() > max_bytes {
        return None;
    }
    String::from_utf8(buf).ok()
}

fn inspect_js_runner_dir(repo_root: &Path, dir_rel: &str) -> Option<JsRunnerSignals> {
    let join_rel = |leaf: &str| -> String {
        if dir_rel.is_empty() {
            leaf.to_string()
        } else {
            format!("{dir_rel}/{leaf}")
        }
    };
    let mut sig = JsRunnerSignals::default();
    let check_any = |names: &[&str]| -> Option<bool> {
        let mut found = false;
        for n in names {
            match check_safe_regular_file(repo_root, &join_rel(n)) {
                SafeFileCheck::Regular(_) => found = true,
                SafeFileCheck::Missing => {}
                SafeFileCheck::Unsafe => return None,
            }
        }
        Some(found)
    };
    if check_any(&[
        "vitest.config.ts",
        "vitest.config.mts",
        "vitest.config.cts",
        "vitest.config.js",
        "vitest.config.mjs",
        "vitest.config.cjs",
        "vitest.workspace.ts",
        "vitest.workspace.mts",
        "vitest.workspace.cts",
        "vitest.workspace.js",
        "vitest.workspace.mjs",
        "vitest.workspace.cjs",
        "vitest.workspace.json",
    ])? {
        sig.vitest = true;
    }
    if check_any(&[
        "jest.config.ts",
        "jest.config.mts",
        "jest.config.cts",
        "jest.config.js",
        "jest.config.mjs",
        "jest.config.cjs",
        "jest.config.json",
    ])? {
        sig.jest = true;
    }
    if check_any(&[
        ".mocharc.json",
        ".mocharc.js",
        ".mocharc.cjs",
        ".mocharc.yml",
        ".mocharc.yaml",
        "ava.config.js",
        "ava.config.mjs",
        "ava.config.cjs",
        "karma.conf.js",
        "bunfig.toml",
    ])? {
        sig.other_unit = true;
    }
    if check_any(&[
        "playwright.config.ts",
        "playwright.config.mts",
        "playwright.config.cts",
        "playwright.config.js",
        "playwright.config.mjs",
        "playwright.config.cjs",
        "cypress.config.ts",
        "cypress.config.mts",
        "cypress.config.cts",
        "cypress.config.js",
        "cypress.config.mjs",
        "cypress.config.cjs",
    ])? {
        sig.e2e_spec_conflict = true;
    }

    let pkg_rel = join_rel("package.json");
    match check_safe_regular_file(repo_root, &pkg_rel) {
        SafeFileCheck::Unsafe => return None,
        SafeFileCheck::Missing => {}
        SafeFileCheck::Regular(pkg_full) => {
            let raw = read_bounded_utf8_file(&pkg_full, 262_144)?;
            let val = crate::json::parse_json(&raw).ok()?;
            if !val.is_object() {
                return None;
            }
            if val.get("jest").is_some() {
                sig.jest = true;
            }
            for dep_key in ["dependencies", "devDependencies"] {
                if let Some(deps) = val.get(dep_key).filter(|v| v.is_object()) {
                    if deps.get("vitest").is_some() {
                        sig.vitest = true;
                    }
                    if deps.get("jest").is_some()
                        || deps.get("ts-jest").is_some()
                        || deps.get("@jest/globals").is_some()
                    {
                        sig.jest = true;
                    }
                    for other in [
                        "mocha",
                        "ava",
                        "jasmine",
                        "karma",
                        "tap",
                        "uvu",
                        "react-scripts",
                    ] {
                        if deps.get(other).is_some() {
                            sig.other_unit = true;
                        }
                    }
                    if deps.get("@playwright/test").is_some() || deps.get("cypress").is_some() {
                        sig.e2e_spec_conflict = true;
                    }
                }
            }
            if let Some(test_script) = val
                .get("scripts")
                .and_then(|s| s.get("test"))
                .and_then(|v| v.as_str())
            {
                let tokens: Vec<String> = test_script
                    .split(|c: char| c.is_whitespace() || matches!(c, '&' | '|' | ';'))
                    .filter(|t| !t.is_empty())
                    .map(|t| t.to_ascii_lowercase())
                    .collect();
                if tokens
                    .iter()
                    .any(|t| t == "vitest" || t.ends_with("/vitest"))
                {
                    sig.vitest = true;
                }
                if tokens.iter().any(|t| t == "jest" || t.ends_with("/jest")) {
                    sig.jest = true;
                }
                if tokens.iter().any(|t| t == "node" || t == "node.exe")
                    && tokens.iter().any(|t| t == "--test")
                {
                    sig.node_test = true;
                }
                if tokens.iter().any(|t| {
                    matches!(
                        t.as_str(),
                        "mocha" | "ava" | "tap" | "react-scripts" | "bun" | "deno"
                    )
                }) {
                    sig.other_unit = true;
                }
                if tokens.iter().any(|t| t == "playwright" || t == "cypress") {
                    sig.e2e_spec_conflict = true;
                }
            }
        }
    }
    Some(sig)
}

fn classify_js_signals(sig: &JsRunnerSignals) -> JsTestRunner {
    if sig.other_unit {
        return JsTestRunner::UnknownOrAmbiguous;
    }
    let count = usize::from(sig.vitest) + usize::from(sig.jest) + usize::from(sig.node_test);
    if count != 1 {
        return JsTestRunner::UnknownOrAmbiguous;
    }
    if sig.vitest {
        JsTestRunner::Vitest
    } else if sig.jest {
        JsTestRunner::Jest
    } else {
        JsTestRunner::NodeTest
    }
}

/// Detects the unambiguous JS/TS test runner read-only from `package.json` and runner configs (R05).
/// Fails closed to `UnknownOrAmbiguous` on missing config, symlinks, malformed JSON, or conflicts.
fn detect_js_test_runner_for_path(repo_root: &Path, norm: &str) -> (JsTestRunner, bool) {
    let mut cur = Path::new(norm).parent();
    let mut pkg_dir: Option<String> = None;
    loop {
        let dir_rel = match cur {
            Some(p) => p.to_string_lossy().replace('\\', "/"),
            None => String::new(),
        };
        let pkg_rel = if dir_rel.is_empty() {
            "package.json".to_string()
        } else {
            format!("{dir_rel}/package.json")
        };
        match check_safe_regular_file(repo_root, &pkg_rel) {
            SafeFileCheck::Regular(_) => {
                pkg_dir = Some(dir_rel);
                break;
            }
            SafeFileCheck::Unsafe => return (JsTestRunner::UnknownOrAmbiguous, true),
            SafeFileCheck::Missing => {}
        }
        if dir_rel.is_empty() {
            break;
        }
        cur = cur.and_then(Path::parent);
    }
    let Some(pkg_rel_dir) = pkg_dir else {
        return (JsTestRunner::UnknownOrAmbiguous, false);
    };
    let Some(local_sig) = inspect_js_runner_dir(repo_root, &pkg_rel_dir) else {
        return (JsTestRunner::UnknownOrAmbiguous, false);
    };
    let root_sig_opt = if !pkg_rel_dir.is_empty() {
        let Some(root_sig) = inspect_js_runner_dir(repo_root, "") else {
            return (JsTestRunner::UnknownOrAmbiguous, true);
        };
        Some(root_sig)
    } else {
        None
    };
    let combined_e2e =
        local_sig.e2e_spec_conflict || root_sig_opt.as_ref().is_some_and(|r| r.e2e_spec_conflict);
    let local_any =
        local_sig.vitest || local_sig.jest || local_sig.node_test || local_sig.other_unit;
    if local_any {
        return (classify_js_signals(&local_sig), combined_e2e);
    }
    if let Some(root_sig) = root_sig_opt {
        return (classify_js_signals(&root_sig), combined_e2e);
    }
    (JsTestRunner::UnknownOrAmbiguous, combined_e2e)
}

/// Derives deterministic advisory targeted test suggestions for `scoped` diffs while preserving `full` fail-closed (T029, R05).
/// Advisory hint only — never certifies coverage or overrides `recommended_verify_scope=full`.
fn derive_suggested_test_targets(
    repo_root: &Path,
    target_commit_sha: &str,
    rec_scope: &str,
    rec_reason: &str,
    review_files: &[String],
    delta_files: &[String],
) -> String {
    if rec_scope == "full" {
        return "full".to_string();
    }
    let active: &[String] = if !delta_files.is_empty() {
        delta_files
    } else {
        review_files
    };
    if rec_reason == "noise_or_clean_only"
        || active.is_empty()
        || active.iter().all(|p| is_ordinary_doc_or_asset_path(p))
    {
        return "none".to_string();
    }
    let mut targets: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let mut seen_js_runner: Option<JsTestRunner> = None;
    for raw in active {
        if is_ordinary_doc_or_asset_path(raw) {
            continue;
        }
        let norm = raw.replace('\\', "/");
        let low = norm.to_ascii_lowercase();
        let is_safe_target_token = |s: &str| -> bool {
            !s.is_empty()
                && !s.starts_with('-')
                && !s.contains("..")
                && s.bytes().all(|b| {
                    b.is_ascii_alphanumeric() || matches!(b, b'/' | b'.' | b'_' | b'-' | b'@')
                })
        };
        if let Some(stem) = norm
            .strip_prefix("tests/")
            .and_then(|r| r.strip_suffix(".rs"))
        {
            if !stem.contains('/') && stem != "common" && is_safe_target_token(stem) {
                targets.insert(format!("cargo-test:{stem}"));
                continue;
            }
            return "full".to_string();
        }
        if low.starts_with("src/") && low.ends_with(".rs") {
            let mapped = if low.starts_with("src/hook/") {
                Some("hook_integration")
            } else if low.starts_with("src/adapters/") {
                Some("adapters_and_hosts")
            } else if low.starts_with("src/pr/") {
                Some("pr_feedback_lifecycle")
            } else if low == "src/guard/plan.rs" {
                Some("plan_intelligence")
            } else if low.starts_with("src/guard/runs") || low.starts_with("src/guard/packets") {
                Some("run_intelligence")
            } else if low == "src/guard/merge_policy.rs" {
                Some("merge_policy_security")
            } else if low == "src/guard/ledger.rs" || low == "src/guard/ledger/reconcile_dep.rs" {
                Some("review_convergence_acceptance")
            } else if low == "src/guard/worktree.rs" || low == "src/guard/paths.rs" {
                Some("state_home_worktrees")
            } else if low.starts_with("src/guard/") {
                Some("guard_security_and_behavior")
            } else {
                None
            };
            if target_commit_sha.is_empty() {
                if let Some(target) = mapped {
                    if matches!(
                        check_safe_regular_file(repo_root, &format!("tests/{target}.rs")),
                        SafeFileCheck::Regular(_)
                    ) {
                        targets.insert(format!("cargo-test:{target}"));
                        continue;
                    }
                }
            }
            return "full".to_string();
        }
        let is_js_ts_ext = [".ts", ".tsx", ".js", ".jsx", ".mjs", ".cjs", ".mts", ".cts"]
            .iter()
            .any(|ext| low.ends_with(ext));
        if is_js_ts_ext {
            if !target_commit_sha.is_empty()
                || !is_safe_target_token(&norm)
                || !matches!(
                    check_safe_regular_file(repo_root, &norm),
                    SafeFileCheck::Regular(_)
                )
            {
                return "full".to_string();
            }
            if low.ends_with(".d.ts")
                || low.ends_with(".d.mts")
                || low.ends_with(".d.cts")
                || test_contract_path(&norm)
            {
                return "full".to_string();
            }
            let (runner, e2e_conflict) = detect_js_test_runner_for_path(repo_root, &norm);
            if runner == JsTestRunner::UnknownOrAmbiguous {
                return "full".to_string();
            }
            if let Some(prev_runner) = seen_js_runner {
                if prev_runner != runner {
                    return "full".to_string();
                }
            } else {
                seen_js_runner = Some(runner);
            }
            let is_js_ts_spec = [
                ".spec.ts",
                ".spec.tsx",
                ".spec.js",
                ".spec.jsx",
                ".spec.mjs",
                ".spec.cjs",
                ".spec.mts",
                ".spec.cts",
            ]
            .iter()
            .any(|ext| low.ends_with(ext));
            let is_js_ts_test = is_js_ts_spec
                || [
                    ".test.ts",
                    ".test.tsx",
                    ".test.js",
                    ".test.jsx",
                    ".test.mjs",
                    ".test.cjs",
                    ".test.mts",
                    ".test.cts",
                ]
                .iter()
                .any(|ext| low.ends_with(ext));
            if e2e_conflict && (is_js_ts_spec || low.starts_with("e2e/") || low.contains("/e2e/")) {
                return "full".to_string();
            }
            if is_js_ts_test {
                match runner {
                    JsTestRunner::Vitest => {
                        targets.insert(format!("vitest:{norm}"));
                        continue;
                    }
                    JsTestRunner::Jest => {
                        targets.insert(format!("jest:{norm}"));
                        continue;
                    }
                    JsTestRunner::NodeTest => {
                        if low.ends_with(".js") || low.ends_with(".mjs") || low.ends_with(".cjs") {
                            targets.insert(format!("node-test:{norm}"));
                            continue;
                        }
                        return "full".to_string();
                    }
                    JsTestRunner::UnknownOrAmbiguous => return "full".to_string(),
                }
            }
            let leaf = Path::new(&low)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("");
            if leaf.starts_with("setuptests.")
                || leaf.starts_with("test-setup.")
                || low.contains("/__mocks__/")
                || low.starts_with("__mocks__/")
                || low.contains("/__tests__/")
                || low.starts_with("__tests__/")
                || low.contains("/tests/")
                || low.starts_with("tests/")
                || low.contains("/test/")
                || low.starts_with("test/")
            {
                return "full".to_string();
            }
            match runner {
                JsTestRunner::Vitest => {
                    targets.insert(format!("vitest-related:{norm}"));
                    continue;
                }
                JsTestRunner::Jest => {
                    targets.insert(format!("jest-related:{norm}"));
                    continue;
                }
                JsTestRunner::NodeTest | JsTestRunner::UnknownOrAmbiguous => {
                    return "full".to_string();
                }
            }
        }
        return "full".to_string();
    }
    if targets.is_empty() {
        "none".to_string()
    } else {
        targets.into_iter().collect::<Vec<_>>().join(",")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v2911_w9_w10_delta_modules_and_suggested_test_targets() {
        let review = vec![
            "src/hook/install.rs".to_string(),
            "src/adapters/product.rs".to_string(),
            "docs/roadmap.md".to_string(),
        ];
        let delta = vec!["src/hook/install.rs".to_string()];
        let (aff, unch) = derive_delta_affected_modules(&delta, &review);
        assert_eq!(aff, "src/hook");
        assert!(unch.contains("src/adapters") && unch.contains("docs"));

        let repo_root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let external_repo = Path::new("__nonexistent_external_repo__");
        assert_eq!(
            derive_suggested_test_targets(repo_root, "", "full", "critical_risk", &review, &delta),
            "full"
        );
        assert_eq!(
            derive_suggested_test_targets(
                repo_root,
                "",
                "scoped",
                "docs_or_tests_only",
                &["docs/roadmap.md".to_string()],
                &[]
            ),
            "none"
        );
        assert_eq!(
            derive_suggested_test_targets(
                repo_root,
                "",
                "scoped",
                "localized_scope",
                &["src/hook/install.rs".to_string()],
                &[]
            ),
            "cargo-test:hook_integration"
        );
        assert_eq!(
            derive_suggested_test_targets(
                external_repo,
                "",
                "scoped",
                "localized_scope",
                &["src/hook/install.rs".to_string()],
                &[]
            ),
            "full"
        );
        assert_eq!(
            derive_suggested_test_targets(
                repo_root,
                "",
                "scoped",
                "localized_scope",
                &["src/lib.rs".to_string()],
                &[]
            ),
            "full"
        );
        assert_eq!(
            derive_suggested_test_targets(
                repo_root,
                "",
                "scoped",
                "localized_scope",
                &["src/ui/Button.test.tsx".to_string()],
                &[]
            ),
            "full"
        );
    }

    #[test]
    fn v2911_r04_r05_advisory_hint_and_js_runner_matrix() {
        let base_tmp = std::env::temp_dir().join(format!("b3_r04_r05_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base_tmp);
        std::fs::create_dir_all(&base_tmp).unwrap();

        let write_f = |root: &Path, rel: &str, content: &str| {
            let p = root.join(rel);
            if let Some(parent) = p.parent() {
                std::fs::create_dir_all(parent).unwrap();
            }
            std::fs::write(p, content).unwrap();
        };

        let vitest_dir = base_tmp.join("vitest_app");
        write_f(
            &vitest_dir,
            "package.json",
            r#"{"devDependencies":{"vitest":"^3.0.0"},"scripts":{"test":"vitest run"}}"#,
        );
        write_f(
            &vitest_dir,
            "src/components/Button.tsx",
            "export const Button = () => null;\n",
        );
        write_f(
            &vitest_dir,
            "src/components/Button.test.tsx",
            "test('btn', () => {});\n",
        );
        write_f(
            &vitest_dir,
            "src/utils/format.ts",
            "export const fmt = (x: string) => x;\n",
        );
        write_f(&vitest_dir, "src/types/global.d.ts", "declare global {}\n");
        write_f(&vitest_dir, "src/setupTests.ts", "export {};\n");
        assert_eq!(
            derive_suggested_test_targets(
                &vitest_dir,
                "",
                "scoped",
                "localized_scope",
                &["src/components/Button.tsx".to_string()],
                &[]
            ),
            "vitest-related:src/components/Button.tsx"
        );
        assert_eq!(
            derive_suggested_test_targets(
                &vitest_dir,
                "",
                "scoped",
                "localized_scope",
                &["src/utils/format.ts".to_string()],
                &[]
            ),
            "vitest-related:src/utils/format.ts"
        );
        assert_eq!(
            derive_suggested_test_targets(
                &vitest_dir,
                "",
                "scoped",
                "localized_scope",
                &["src/components/Button.test.tsx".to_string()],
                &[]
            ),
            "vitest:src/components/Button.test.tsx"
        );
        for fail_closed_file in [
            "src/components/Deleted.tsx",
            "src/types/global.d.ts",
            "src/setupTests.ts",
        ] {
            assert_eq!(
                derive_suggested_test_targets(
                    &vitest_dir,
                    "",
                    "scoped",
                    "localized_scope",
                    &[fail_closed_file.to_string()],
                    &[]
                ),
                "full",
                "expected fail-closed full for {fail_closed_file}"
            );
        }
        assert_eq!(
            derive_suggested_test_targets(
                &vitest_dir,
                "0123456789abcdef",
                "scoped",
                "localized_scope",
                &["src/components/Button.tsx".to_string()],
                &[]
            ),
            "full"
        );

        let jest_dir = base_tmp.join("jest_app");
        write_f(
            &jest_dir,
            "package.json",
            r#"{"devDependencies":{"jest":"^29.7.0"},"scripts":{"test":"jest"}}"#,
        );
        write_f(
            &jest_dir,
            "src/Button.tsx",
            "export const Button = () => null;\n",
        );
        write_f(&jest_dir, "src/Button.test.tsx", "test('btn', () => {});\n");
        assert_eq!(
            derive_suggested_test_targets(
                &jest_dir,
                "",
                "scoped",
                "localized_scope",
                &["src/Button.test.tsx".to_string()],
                &[]
            ),
            "jest:src/Button.test.tsx"
        );
        assert_eq!(
            derive_suggested_test_targets(
                &jest_dir,
                "",
                "scoped",
                "localized_scope",
                &["src/Button.tsx".to_string()],
                &[]
            ),
            "jest-related:src/Button.tsx"
        );

        let node_dir = base_tmp.join("node_app");
        write_f(
            &node_dir,
            "package.json",
            r#"{"scripts":{"test":"node --test"}}"#,
        );
        write_f(&node_dir, "lib/math.test.mjs", "export {};\n");
        write_f(
            &node_dir,
            "lib/math.mjs",
            "export const add = (a, b) => a + b;\n",
        );
        write_f(&node_dir, "lib/math.test.ts", "export {};\n");
        assert_eq!(
            derive_suggested_test_targets(
                &node_dir,
                "",
                "scoped",
                "localized_scope",
                &["lib/math.test.mjs".to_string()],
                &[]
            ),
            "node-test:lib/math.test.mjs"
        );
        assert_eq!(
            derive_suggested_test_targets(
                &node_dir,
                "",
                "scoped",
                "localized_scope",
                &["lib/math.mjs".to_string()],
                &[]
            ),
            "full"
        );
        assert_eq!(
            derive_suggested_test_targets(
                &node_dir,
                "",
                "scoped",
                "localized_scope",
                &["lib/math.test.ts".to_string()],
                &[]
            ),
            "full"
        );

        let ambig_dir = base_tmp.join("ambig_app");
        write_f(
            &ambig_dir,
            "package.json",
            r#"{"devDependencies":{"vitest":"^3.0.0","jest":"^29.7.0"}}"#,
        );
        write_f(&ambig_dir, "src/a.test.ts", "export {};\n");
        assert_eq!(
            derive_suggested_test_targets(
                &ambig_dir,
                "",
                "scoped",
                "localized_scope",
                &["src/a.test.ts".to_string()],
                &[]
            ),
            "full"
        );
        let e2e_dir = base_tmp.join("e2e_app");
        write_f(
            &e2e_dir,
            "package.json",
            r#"{"devDependencies":{"vitest":"^3.0.0","@playwright/test":"^1.45.0"}}"#,
        );
        write_f(&e2e_dir, "e2e/login.spec.ts", "export {};\n");
        write_f(&e2e_dir, "src/unit.test.ts", "export {};\n");
        assert_eq!(
            derive_suggested_test_targets(
                &e2e_dir,
                "",
                "scoped",
                "localized_scope",
                &["e2e/login.spec.ts".to_string()],
                &[]
            ),
            "full"
        );
        assert_eq!(
            derive_suggested_test_targets(
                &e2e_dir,
                "",
                "scoped",
                "localized_scope",
                &["src/unit.test.ts".to_string()],
                &[]
            ),
            "vitest:src/unit.test.ts"
        );

        let ws_dir = base_tmp.join("workspace_app");
        write_f(
            &ws_dir,
            "package.json",
            r#"{"private":true,"devDependencies":{"vitest":"^3.0.0"}}"#,
        );
        write_f(&ws_dir, "packages/ui/package.json", r#"{"name":"@app/ui"}"#);
        write_f(
            &ws_dir,
            "packages/ui/src/Card.tsx",
            "export const Card = () => null;\n",
        );
        assert_eq!(
            derive_suggested_test_targets(
                &ws_dir,
                "",
                "scoped",
                "localized_scope",
                &["packages/ui/src/Card.tsx".to_string()],
                &[]
            ),
            "vitest-related:packages/ui/src/Card.tsx"
        );

        assert_eq!(
            derive_delta_review_hint(
                &vitest_dir,
                "",
                "scoped",
                "LOW",
                false,
                &["src/components/Button.tsx".to_string()]
            ),
            "advisory_path_groups_only"
        );
        assert_eq!(
            derive_delta_review_hint(
                &vitest_dir,
                "",
                "scoped",
                "LOW",
                false,
                &["vitest.config.ts".to_string()]
            ),
            "widen_cumulative:manifest_or_config"
        );
        assert_eq!(
            derive_delta_review_hint(
                &vitest_dir,
                "",
                "scoped",
                "LOW",
                false,
                &["src/components/Deleted.tsx".to_string()]
            ),
            "widen_cumulative:deleted_or_renamed"
        );
        assert_eq!(
            derive_delta_review_hint(
                &vitest_dir,
                "",
                "scoped",
                "CRITICAL",
                false,
                &["src/components/Button.tsx".to_string()]
            ),
            "widen_cumulative:critical_risk"
        );
        assert_eq!(
            derive_delta_review_hint(
                &vitest_dir,
                "",
                "full",
                "LOW",
                false,
                &["src/components/Button.tsx".to_string()]
            ),
            "widen_cumulative:full_verify_scope"
        );

        assert_eq!(
            derive_suggested_test_targets(
                Path::new(env!("CARGO_MANIFEST_DIR")),
                "",
                "scoped",
                "",
                &["src/guard/ledger/reconcile_dep.rs".to_string()],
                &[]
            ),
            "cargo-test:review_convergence_acceptance"
        );

        let _ = std::fs::remove_dir_all(&base_tmp);
    }
}
