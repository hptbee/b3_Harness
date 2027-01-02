//! Executable contracts migrating `scripts/validate-evals.sh`, guarding
//! always-on context budgets & keyword isolation, validating all 14 command +
//! command-skill contracts, and exercising native `b3` orchestration invariants.

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use common::{repo_root, run_b3};

const EXPECTED_EVAL_CATEGORIES: &[&str] = &[
    "skills",
    "agents",
    "review-loop",
    "workflows",
    "commands",
    "rules",
];

const EXPECTED_COMMANDS: &[&str] = &[
    "b3-audit",
    "b3-debug",
    "b3-implement",
    "b3-plan",
    "b3-pr-comment",
    "b3-pr-reply",
    "b3-pr-resolve",
    "b3-refactor",
    "b3-research",
    "b3-research-ship",
    "b3-review",
    "b3-review-loop",
    "b3-ship",
    "b3-verify",
];

const EXPECTED_NEW_ORCHESTRATION_EVALS: &[&str] = &[
    "evals/workflows/orchestration/inline-simple-task.yaml",
    "evals/workflows/orchestration/concurrent-independent-tasks.yaml",
    "evals/workflows/orchestration/dependency-pruning-wait.yaml",
    "evals/workflows/orchestration/continuous-unblocked-dispatch.yaml",
    "evals/workflows/orchestration/shared-read-only-no-worktree.yaml",
    "evals/workflows/orchestration/shared-disjoint-writes.yaml",
    "evals/workflows/orchestration/conflicting-writes-isolated-or-serialized.yaml",
    "evals/workflows/orchestration/external-pr-single-writer.yaml",
    "evals/workflows/orchestration/partial-worker-failure-isolation.yaml",
    "evals/workflows/orchestration/stale-evidence-rejected.yaml",
    "evals/workflows/orchestration/host-limitation-sequential-fallback.yaml",
    "evals/workflows/orchestration/resource-contention-adaptive-throttle.yaml",
    "evals/workflows/orchestration/avoid-duplicate-investigations.yaml",
    "evals/workflows/orchestration/independent-reviewers-preserved.yaml",
    "evals/workflows/orchestration/abcde-continuous-release.yaml",
    "evals/workflows/orchestration/cross-wave-write-conflict.yaml",
    "evals/workflows/orchestration/cross-wave-rw-conflict.yaml",
    "evals/workflows/orchestration/concurrency-slot-saturation.yaml",
    "evals/workflows/orchestration/isolated-output-unintegrated-gate.yaml",
    "evals/workflows/orchestration/resume-mid-wave-active-workers.yaml",
    "evals/workflows/orchestration/task-decomposition-shared-prereq.yaml",
    "evals/workflows/orchestration/research-ship-parallel-disputed-isolation.yaml",
    "evals/commands/standalone-commands-scope-preserved.yaml",
    "evals/commands/all-commands-canonical-policy.yaml",
    "evals/commands/future-commands-inheritance.yaml",
    "evals/commands/b3-research-local-explanation-no-ship-state.yaml",
    "evals/commands/b3-research-preserves-missing-conflicting-evidence.yaml",
    "evals/commands/b3-audit-unchanged-file-empty-diff.yaml",
    "evals/commands/b3-audit-missing-target-or-incomplete-coverage.yaml",
    "evals/commands/b3-refactor-preserves-behavior.yaml",
    "evals/commands/b3-refactor-cleanup-preserves-intentional-complexity.yaml",
    "evals/commands/b3-refactor-optimize-measured-guidance.yaml",
    "evals/commands/daily-commands-canonical-wrapper-parity.yaml",
];

const EXPECTED_HOOK_EVALS: &[&str] = &[
    "evals/workflows/hooks/tier0-fast-containment.yaml",
    "evals/workflows/hooks/tier1-canonical-precommit-reuse.yaml",
    "evals/workflows/hooks/disabled-preserves-workflow-guards.yaml",
    "evals/workflows/hooks/audit-mode-non-blocking.yaml",
    "evals/workflows/hooks/host-protocol-honesty-and-fallback.yaml",
    "evals/workflows/hooks/opt-in-install-preserves-user-hooks.yaml",
    "evals/workflows/hooks/recursion-and-parallel-isolation.yaml",
    "evals/workflows/hooks/clarification-boundary-separation.yaml",
];

const EXPECTED_STATIC_ANALYSIS_EVALS: &[&str] = &[
    "evals/workflows/static-analysis/01-project-lint-discovery-and-reuse.yaml",
    "evals/workflows/static-analysis/02-no-lint-fallback-and-explicit-bootstrap.yaml",
    "evals/workflows/static-analysis/03-dead-code-levels-and-prod-consumer.yaml",
    "evals/workflows/static-analysis/04-unused-deps-duplicates-and-complexity.yaml",
    "evals/workflows/static-analysis/05-security-and-boundary-offloading.yaml",
    "evals/workflows/static-analysis/06-scoped-safe-autofix-and-verify-stale.yaml",
    "evals/workflows/static-analysis/07-baseline-regression-attribution.yaml",
    "evals/workflows/static-analysis/08-workflow-only-hook-and-guard-boundary.yaml",
];

const EXPECTED_CLARIFICATION_EVALS: &[&str] = &[
    "evals/workflows/clarification/enabled-clear-proceeds.yaml",
    "evals/workflows/clarification/enabled-below-96-asks.yaml",
    "evals/workflows/clarification/enabled-exact-96-proceeds.yaml",
    "evals/workflows/clarification/critical-ambiguity-blocks-regardless-of-score.yaml",
    "evals/workflows/clarification/discoverable-info-no-question.yaml",
    "evals/workflows/clarification/disabled-mode-documented-assumptions.yaml",
    "evals/workflows/clarification/disabled-mode-preserves-mandatory-auth.yaml",
    "evals/workflows/clarification/partial-ambiguity-parallel-safe-workstreams.yaml",
    "evals/workflows/clarification/user-clarification-releases-dependents.yaml",
    "evals/workflows/clarification/execution-reassessment-targeted-invalidation.yaml",
    "evals/workflows/clarification/simple-task-lightweight.yaml",
    "evals/workflows/clarification/all-commands-inherit-policy.yaml",
    "evals/workflows/clarification/config-precedence-resolution.yaml",
    "evals/workflows/clarification/unsupported-host-graceful-degradation.yaml",
    "evals/workflows/clarification/no-duplicate-clarification-implementation.yaml",
    "evals/workflows/clarification/low-score-no-material-ambiguity-proceeds.yaml",
    "evals/workflows/clarification/parent-consolidates-worker-uncertainties.yaml",
];

fn normalize_lf(raw: &str) -> String {
    raw.replace("\r\n", "\n")
}

fn rel_slash(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .expect("path inside root")
        .to_string_lossy()
        .replace('\\', "/")
}

fn collect_eval_files(
    dir: &Path,
    evals_root: &Path,
    yaml_files: &mut Vec<PathBuf>,
    readme_files: &mut Vec<PathBuf>,
    errors: &mut Vec<String>,
) {
    let mut entries: Vec<_> = match fs::read_dir(dir) {
        Ok(rd) => rd.filter_map(Result::ok).collect(),
        Err(e) => {
            errors.push(format!("cannot read dir {}: {e}", dir.display()));
            return;
        }
    };
    entries.sort_by_key(|e| e.file_name());

    for entry in entries {
        let path = entry.path();
        let meta = match fs::symlink_metadata(&path) {
            Ok(m) => m,
            Err(e) => {
                errors.push(format!("cannot stat {}: {e}", path.display()));
                continue;
            }
        };
        if meta.file_type().is_symlink() || b3::fs::is_reparse_or_symlink(&path) {
            errors.push(format!(
                "unexpected symlink/reparse point under evals/: {}",
                rel_slash(evals_root, &path)
            ));
            continue;
        }
        if meta.is_dir() {
            collect_eval_files(&path, evals_root, yaml_files, readme_files, errors);
        } else if meta.is_file() {
            let name = entry.file_name();
            let name_str = name.to_string_lossy();
            if name_str == "README.md" {
                readme_files.push(path);
            } else if name_str.ends_with(".yaml") {
                yaml_files.push(path);
            } else {
                errors.push(format!(
                    "unexpected non-.yaml/non-README.md file under evals/: {}",
                    rel_slash(evals_root, &path)
                ));
            }
        } else {
            errors.push(format!(
                "unexpected filesystem entry under evals/: {}",
                rel_slash(evals_root, &path)
            ));
        }
    }
}

fn strip_unquoted_comment(raw: &str) -> &str {
    let trimmed = raw.trim_start();
    if trimmed.starts_with('#') {
        return "";
    }
    let bytes = trimmed.as_bytes();
    for (idx, &b) in bytes.iter().enumerate() {
        if b == b'#' && idx > 0 && bytes[idx - 1].is_ascii_whitespace() {
            return trimmed[..idx].trim_end();
        }
    }
    trimmed.trim_end()
}

fn parse_single_line_yaml_scalar(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return Ok(String::new());
    }
    let first = trimmed.as_bytes()[0];
    if first == b'"' || first == b'\'' {
        let quote = first as char;
        let mut out = String::new();
        let mut chars = trimmed[1..].chars().peekable();
        let mut closed = false;
        while let Some(ch) = chars.next() {
            if quote == '"' {
                if ch == '\\' {
                    if let Some(esc) = chars.next() {
                        match esc {
                            'n' => out.push('\n'),
                            'r' => out.push('\r'),
                            't' => out.push('\t'),
                            '"' => out.push('"'),
                            '\\' => out.push('\\'),
                            other => {
                                out.push('\\');
                                out.push(other);
                            }
                        }
                    } else {
                        return Err(format!("unterminated escape in double-quoted value: {raw}"));
                    }
                    continue;
                }
                if ch == '"' {
                    closed = true;
                    break;
                }
            } else if ch == '\'' {
                if chars.peek() == Some(&'\'') {
                    chars.next();
                    out.push('\'');
                    continue;
                }
                closed = true;
                break;
            }
            out.push(ch);
        }
        if !closed {
            return Err(format!("unmatched {quote} quote in scalar: {raw}"));
        }
        let remainder: String = chars.collect();
        let rem_trimmed = remainder.trim();
        if !rem_trimmed.is_empty() && !rem_trimmed.starts_with('#') {
            return Err(format!("unexpected trailing tokens after quote: {raw}"));
        }
        return Ok(out.trim().to_string());
    }
    Ok(strip_unquoted_comment(trimmed).trim().to_string())
}

fn is_block_scalar_header(raw: &str) -> Option<bool> {
    let no_comment = strip_unquoted_comment(raw).trim();
    match no_comment {
        "|" | "|-" | "|+" => Some(false),
        ">" | ">-" | ">+" => Some(true),
        _ => None,
    }
}

fn finish_block_scalar(folded: bool, lines: &[String]) -> String {
    let min_indent = lines
        .iter()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.len() - l.trim_start_matches([' ', '\t']).len())
        .min()
        .unwrap_or(0);

    let stripped: Vec<&str> = lines
        .iter()
        .map(|l| {
            if l.trim().is_empty() {
                ""
            } else {
                &l[min_indent.min(l.len())..]
            }
        })
        .collect();

    let joined = if folded {
        stripped
            .into_iter()
            .map(str::trim)
            .collect::<Vec<_>>()
            .join(" ")
    } else {
        stripped.join("\n")
    };
    joined.trim().to_string()
}

fn parse_eval_yaml_scalars(raw: &str) -> Result<BTreeMap<String, String>, String> {
    let text = normalize_lf(raw);
    let mut map: BTreeMap<String, String> = BTreeMap::new();
    let mut block: Option<(String, bool, Vec<String>)> = None;

    for line in text.lines() {
        if let Some((ref key, folded, ref mut acc)) = block {
            if line.trim().is_empty() || line.starts_with(' ') || line.starts_with('\t') {
                acc.push(line.to_string());
                continue;
            }
            let finished = finish_block_scalar(folded, acc);
            map.entry(key.clone()).or_insert(finished);
            block = None;
        }

        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if line.starts_with(' ') || line.starts_with('\t') {
            continue;
        }
        let Some((raw_key, raw_val)) = line.split_once(':') else {
            continue;
        };
        let key = raw_key.trim();
        if key.is_empty()
            || !key
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        {
            continue;
        }
        if let Some(folded) = is_block_scalar_header(raw_val) {
            block = Some((key.to_string(), folded, Vec::new()));
        } else {
            let val = parse_single_line_yaml_scalar(raw_val)?;
            map.entry(key.to_string()).or_insert(val);
        }
    }

    if let Some((key, folded, acc)) = block {
        let finished = finish_block_scalar(folded, &acc);
        map.entry(key).or_insert(finished);
    }

    Ok(map)
}

fn is_unsafe_artifact_path(artifact: &str) -> bool {
    if artifact.starts_with('/') || artifact.contains('\\') {
        return true;
    }
    let bytes = artifact.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return true;
    }
    artifact.split('/').any(|seg| seg == "..")
}

fn find_pascal_case_cli_flag(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    for i in 0..bytes.len() {
        if bytes[i] != b'-' {
            continue;
        }
        let prev_ok = i == 0
            || bytes[i - 1].is_ascii_whitespace()
            || matches!(bytes[i - 1], b'(' | b'`' | b'"' | b'\'' | b'/');
        if !prev_ok || i + 2 >= bytes.len() {
            continue;
        }
        if bytes[i + 1].is_ascii_uppercase() && bytes[i + 2].is_ascii_lowercase() {
            let mut end = i + 3;
            while end < bytes.len() && bytes[end].is_ascii_alphanumeric() {
                end += 1;
            }
            return Some(text[i..end].to_string());
        }
    }
    None
}

fn extract_skill_frontmatter(raw: &str) -> Option<String> {
    let lf = normalize_lf(raw);
    let rest = lf.strip_prefix("---\n")?;
    let end = rest.find("\n---")?;
    let tail = &rest[end + 4..];
    if tail.is_empty() || tail.starts_with('\n') {
        Some(rest[..end].to_string())
    } else {
        None
    }
}

fn contains_forbidden_always_on_routing_keyword(text: &str) -> Option<&'static str> {
    let lower = text.to_ascii_lowercase();
    [
        "context-routing.md",
        "context-cache",
        "codebase-memory",
        "codebase memory",
        "serena",
    ]
    .into_iter()
    .find(|&pat| lower.contains(pat))
}

fn collect_skill_md_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<_> = fs::read_dir(dir)
        .expect("read skill dir")
        .filter_map(Result::ok)
        .collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let p = entry.path();
        let meta = fs::symlink_metadata(&p).expect("stat skill path");
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            collect_skill_md_files(&p, out);
        } else if meta.is_file() && entry.file_name() == "SKILL.md" {
            out.push(p);
        }
    }
}

#[test]
fn eval_fixtures_schema_uniqueness_and_artifact_safety() {
    let root = repo_root();
    let canon_root = fs::canonicalize(&root).expect("canonicalize repo_root");
    let evals_dir = root.join("evals");
    assert!(
        evals_dir.is_dir(),
        "evals directory missing: {}",
        evals_dir.display()
    );

    let mut errors: Vec<String> = Vec::new();
    let mut top_dirs = BTreeSet::new();
    for entry in fs::read_dir(&evals_dir).expect("read evals dir") {
        let entry = entry.expect("evals dir entry");
        let p = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        let meta = fs::symlink_metadata(&p).expect("stat top-level eval entry");
        if meta.file_type().is_symlink() || b3::fs::is_reparse_or_symlink(&p) {
            errors.push(format!("top-level eval entry cannot be symlink: {name}"));
        } else if meta.is_dir() {
            if !EXPECTED_EVAL_CATEGORIES.contains(&name.as_str()) {
                errors.push(format!("unknown top-level eval category directory: {name}"));
            }
            top_dirs.insert(name);
        } else if meta.is_file() && name != "README.md" {
            errors.push(format!("unexpected top-level file in evals/: {name}"));
        }
    }

    for &cat in EXPECTED_EVAL_CATEGORIES {
        if !top_dirs.contains(cat) {
            errors.push(format!("missing required eval category directory: {cat}"));
        }
    }

    let mut yaml_files = Vec::new();
    let mut readme_files = Vec::new();
    collect_eval_files(
        &evals_dir,
        &evals_dir,
        &mut yaml_files,
        &mut readme_files,
        &mut errors,
    );

    let mut category_counts: BTreeMap<&str, usize> =
        EXPECTED_EVAL_CATEGORIES.iter().map(|&c| (c, 0)).collect();
    let mut seen_ids: BTreeMap<String, String> = BTreeMap::new();

    for path in &yaml_files {
        let rel_eval = rel_slash(&evals_dir, path);
        let rel_repo = rel_slash(&root, path);
        let raw = match fs::read_to_string(path) {
            Ok(s) => s,
            Err(e) => {
                errors.push(format!("{rel_repo}: failed to read: {e}"));
                continue;
            }
        };

        if let Some(pascal_flag) = find_pascal_case_cli_flag(&raw) {
            errors.push(format!(
                "{rel_repo}: contains stale PascalCase CLI flag '{pascal_flag}'"
            ));
        }

        let scalars = match parse_eval_yaml_scalars(&raw) {
            Ok(m) => m,
            Err(e) => {
                errors.push(format!("{rel_repo}: YAML parse error: {e}"));
                continue;
            }
        };

        let require_non_empty = |key: &str, errs: &mut Vec<String>| -> Option<String> {
            match scalars.get(key) {
                None => {
                    errs.push(format!("{rel_repo}: missing required key '{key}'"));
                    None
                }
                Some(v) if v.trim().is_empty() => {
                    errs.push(format!("{rel_repo}: empty value for required key '{key}'"));
                    None
                }
                Some(v) => Some(v.trim().to_string()),
            }
        };

        if let Some(id_val) = require_non_empty("id", &mut errors) {
            if let Some(prev) = seen_ids.get(&id_val) {
                errors.push(format!(
                    "{rel_repo}: duplicate id '{id_val}' (already seen in {prev})"
                ));
            } else {
                seen_ids.insert(id_val, rel_repo.clone());
            }
        }

        let artifact_opt = require_non_empty("artifact", &mut errors);
        let _ = require_non_empty("intent", &mut errors);

        let category = rel_eval.split('/').next().unwrap_or("");
        match category {
            "skills" | "agents" => {
                let _ = require_non_empty("expected_bucket", &mut errors);
                *category_counts.get_mut(category).unwrap() += 1;
            }
            "review-loop" | "workflows" | "commands" | "rules" => {
                let _ = require_non_empty("expected_outcome", &mut errors);
                *category_counts.get_mut(category).unwrap() += 1;
            }
            other => {
                errors.push(format!("{rel_repo}: unknown eval category '{other}'"));
            }
        }

        if let Some(artifact) = artifact_opt {
            if is_unsafe_artifact_path(&artifact) {
                errors.push(format!("{rel_repo}: unsafe artifact path '{artifact}'"));
            } else {
                let target = root.join(artifact.replace('/', std::path::MAIN_SEPARATOR_STR));
                let meta = fs::symlink_metadata(&target);
                match meta {
                    Ok(m)
                        if m.is_file()
                            && !m.file_type().is_symlink()
                            && !b3::fs::is_reparse_or_symlink(&target) =>
                    {
                        match fs::canonicalize(&target) {
                            Ok(canon_target) => {
                                if !canon_target.starts_with(&canon_root) {
                                    errors.push(format!(
                                        "{rel_repo}: artifact escapes repo_root: '{artifact}'"
                                    ));
                                }
                            }
                            Err(e) => {
                                errors.push(format!(
                                    "{rel_repo}: cannot canonicalize artifact '{artifact}': {e}"
                                ));
                            }
                        }
                    }
                    _ => {
                        errors.push(format!(
                            "{rel_repo}: artifact is not a regular contained file: '{artifact}'"
                        ));
                    }
                }
            }
        }
    }

    for readme in &readme_files {
        let rel_repo = rel_slash(&root, readme);
        let raw = fs::read_to_string(readme).expect("read eval README.md");
        if let Some(pascal_flag) = find_pascal_case_cli_flag(&raw) {
            errors.push(format!(
                "{rel_repo}: README contains stale PascalCase flag '{pascal_flag}'"
            ));
        }
    }

    for (&cat, &cnt) in &category_counts {
        if cnt == 0 {
            errors.push(format!("eval category '{cat}/' has 0 .yaml fixtures"));
        }
    }

    for expected_rel in EXPECTED_NEW_ORCHESTRATION_EVALS
        .iter()
        .chain(EXPECTED_CLARIFICATION_EVALS.iter())
        .chain(EXPECTED_HOOK_EVALS.iter())
        .chain(EXPECTED_STATIC_ANALYSIS_EVALS.iter())
    {
        let full = root.join(expected_rel.replace('/', std::path::MAIN_SEPARATOR_STR));
        if !full.is_file() {
            errors.push(format!(
                "missing required semantic orchestration/clarification/hook/static-analysis eval: {expected_rel}"
            ));
        }
    }

    // Security-role activation designs must retain all three boundaries.
    // These are static checks, not proof of live agent behavior.
    let security_role = fs::read_to_string(root.join("agents/b3-security-reviewer.md"))
        .expect("read security reviewer role");
    assert!(security_role.contains("readonly: true"));
    assert!(security_role.contains("tools: Read, Glob, Grep"));
    assert!(security_role.contains("Reports only; never implements fixes."));
    assert!(security_role.contains("**Read-only.**"));
    for (rel, bucket) in [
        ("should-trigger/auth-boundary-diff.yaml", "should-trigger"),
        ("should-not-trigger/copy-only.yaml", "should-not-trigger"),
        ("near-miss/fix-in-review.yaml", "near-miss"),
    ] {
        let raw = fs::read_to_string(evals_dir.join("agents/b3-security-reviewer").join(rel))
            .expect("read security reviewer fixture");
        let fields = parse_eval_yaml_scalars(&raw).expect("parse security reviewer fixture");
        assert_eq!(
            fields.get("artifact").map(String::as_str),
            Some("agents/b3-security-reviewer.md")
        );
        assert_eq!(
            fields.get("expected_bucket").map(String::as_str),
            Some(bucket)
        );
    }

    // 473 prior fixtures + 3 (v2.9.10 security reviewer boundaries) = 476.
    assert_eq!(
        yaml_files.len(),
        476,
        "expected 476 eval fixtures, found {}",
        yaml_files.len()
    );
    assert!(
        errors.is_empty(),
        "eval validation failed with {} error(s):\n{}",
        errors.len(),
        errors.join("\n")
    );
}

#[test]
fn yaml_scalar_parser_handles_multiline_blocks_and_quotes() {
    let sample = "\
id: \"test-001\" # trailing comment
artifact: 'workflows/ship.md'
intent: |
  First line
  Second line
scenario: >-
  Folded line one
  line two
expected_outcome: PASS
";
    let parsed = parse_eval_yaml_scalars(sample).expect("parse sample yaml");
    assert_eq!(parsed.get("id").map(String::as_str), Some("test-001"));
    assert_eq!(
        parsed.get("artifact").map(String::as_str),
        Some("workflows/ship.md")
    );
    assert_eq!(
        parsed.get("intent").map(String::as_str),
        Some("First line\nSecond line")
    );
    assert_eq!(
        parsed.get("scenario").map(String::as_str),
        Some("Folded line one line two")
    );
    assert_eq!(
        parsed.get("expected_outcome").map(String::as_str),
        Some("PASS")
    );
}

fn assert_always_on_context_budget(root: &Path) {
    let root_str = root.to_str().expect("repo_root utf8");
    let (report, code) = b3::context::measure_context(root_str, true).expect("measure_context");
    assert_eq!(code, 0, "strict context budget failed:\n{report}");
    assert!(
        report.contains("warnings          : 0"),
        "expected zero context warnings:\n{report}"
    );

    let always_line = report
        .lines()
        .find(|l| l.starts_with("always_on_total"))
        .expect("always_on_total line");
    let after_colon = always_line.split(':').nth(1).expect("colon in line").trim();
    let bytes_str = after_colon.split_whitespace().next().expect("bytes number");
    let always_on_bytes: usize = bytes_str.parse().expect("parse always_on_total bytes");
    assert!(
        always_on_bytes < 15_731,
        "always_on_total {always_on_bytes} B must be < 15731 B:\n{report}"
    );
}

fn assert_yaml_frontmatter_description_quoted(fm: &str, display_path: &str) {
    let mut found_desc = false;
    for line in fm.lines() {
        if let Some(val) = line.strip_prefix("description:") {
            found_desc = true;
            let v = val.trim();
            let quoted = (v.starts_with('"') && v.ends_with('"'))
                || (v.starts_with('\'') && v.ends_with('\''))
                || v == ">"
                || v == "|";
            assert!(
                quoted || !v.contains(": "),
                "{display_path} frontmatter description YAML must quote values containing ': '"
            );
        }
    }
    assert!(
        found_desc,
        "{display_path} frontmatter missing description:"
    );
}

#[test]
fn always_on_context_budget_and_no_forbidden_routing_leaks() {
    let root = repo_root();
    assert_always_on_context_budget(&root);

    let root_str = root.to_str().expect("repo_root utf8");
    let (cli_code, cli_out, _) =
        run_b3(&["context", "measure", "--repo-root", root_str, "--strict"]);
    assert_eq!(cli_code, 0, "strict budget failed:\n{cli_out}");
    assert!(cli_out.contains("always_on_total   :"), "out={cli_out}");
    assert!(cli_out.contains("warnings          : 0"), "out={cli_out}");

    let agents_raw = fs::read_to_string(root.join("AGENTS.md")).expect("read AGENTS.md");
    assert_eq!(
        contains_forbidden_always_on_routing_keyword(&agents_raw),
        None,
        "AGENTS.md leaked forbidden context-routing/MCP keyword"
    );

    for entry in fs::read_dir(root.join("rules")).expect("read rules/") {
        let p = entry.expect("rule entry").path();
        if p.is_file() && p.extension().and_then(|e| e.to_str()) == Some("md") {
            let raw = fs::read_to_string(&p).expect("read rule file");
            assert_eq!(
                contains_forbidden_always_on_routing_keyword(&raw),
                None,
                "{} leaked forbidden context-routing/MCP keyword",
                rel_slash(&root, &p)
            );
        }
    }

    let mut skill_files = Vec::new();
    collect_skill_md_files(&root.join("skills"), &mut skill_files);
    collect_skill_md_files(&root.join("adapters/command-skills"), &mut skill_files);
    assert_eq!(
        skill_files.len(),
        39,
        "expected 39 SKILL.md files (25 skills + 14 command-skills), found {}",
        skill_files.len()
    );

    for sf in skill_files {
        let raw = fs::read_to_string(&sf).expect("read SKILL.md");
        let fm = extract_skill_frontmatter(&raw)
            .unwrap_or_else(|| panic!("missing YAML frontmatter in {}", rel_slash(&root, &sf)));
        assert_eq!(
            contains_forbidden_always_on_routing_keyword(&fm),
            None,
            "{} frontmatter leaked forbidden context-routing/MCP keyword",
            rel_slash(&root, &sf)
        );
        assert!(
            !fm.contains("/b3-"),
            "{} frontmatter must not contain '/b3-' slash mentions:\n{fm}",
            rel_slash(&root, &sf)
        );
        assert_yaml_frontmatter_description_quoted(&fm, &rel_slash(&root, &sf));
    }

    let ce_path = root.join("skills/engineering/context-engineering/SKILL.md");
    assert!(
        ce_path.is_file(),
        "missing skills/engineering/context-engineering/SKILL.md"
    );
    let ce_raw =
        normalize_lf(&fs::read_to_string(&ce_path).expect("read context-engineering SKILL.md"));
    let ce_fm = extract_skill_frontmatter(&ce_raw).expect("context-engineering frontmatter");
    assert!(
        ce_fm.len() <= 125,
        "context-engineering frontmatter ({} B) exceeds 125 B cap",
        ce_fm.len()
    );
    let ce_body = ce_raw
        .strip_prefix(&format!("---\n{ce_fm}\n---"))
        .expect("context-engineering body after frontmatter")
        .trim_start_matches('\n');
    assert!(
        ce_body.len() <= 2_400,
        "context-engineering body ({} B) exceeds 2400 B cap",
        ce_body.len()
    );
    for token in [
        "workflows/references/context-routing.md",
        "b3 guard context-cache",
        "resolve-run",
        "run-check --resume-packet",
        "/b3-ship",
    ] {
        assert!(
            ce_body.contains(token),
            "context-engineering/SKILL.md missing '{token}'"
        );
    }

    for routed_skill in [
        "skills/engineering/planning/SKILL.md",
        "skills/engineering/problem-solving/SKILL.md",
        "skills/engineering/refactoring/SKILL.md",
        "skills/engineering/verification/SKILL.md",
    ] {
        let body =
            normalize_lf(&fs::read_to_string(root.join(routed_skill)).expect("read routed skill"));
        assert!(
            body.len() <= 4_000,
            "{routed_skill} ({} B) exceeds 4000 B cap",
            body.len()
        );
        assert!(
            body.contains("workflows/references/context-routing.md"),
            "{routed_skill} missing command-independent context-routing.md cue"
        );
    }

    for bucket in ["should-trigger", "should-not-trigger", "near-miss"] {
        let dir = root.join("evals/skills/context-engineering").join(bucket);
        let cnt = fs::read_dir(&dir)
            .unwrap_or_else(|e| panic!("read {}: {e}", dir.display()))
            .filter_map(Result::ok)
            .filter(|e| e.path().is_file() && e.file_name().to_string_lossy().ends_with(".yaml"))
            .count();
        assert!(
            cnt >= 2,
            "evals/skills/context-engineering/{bucket} must have >= 2 yaml fixtures, found {cnt}"
        );
    }
}

#[test]
fn commands_and_command_skills_canonical_contracts() {
    let root = repo_root();

    let mut cmd_names: Vec<String> = fs::read_dir(root.join("commands"))
        .expect("read commands/")
        .filter_map(Result::ok)
        .filter_map(|e| {
            let p = e.path();
            if p.is_file() && p.extension().and_then(|x| x.to_str()) == Some("md") {
                let stem = p.file_stem()?.to_string_lossy().into_owned();
                if stem != "README" {
                    return Some(stem);
                }
            }
            None
        })
        .collect();
    cmd_names.sort();
    assert_eq!(cmd_names, EXPECTED_COMMANDS, "commands/*.md mismatch");

    let mut cs_names: Vec<String> = fs::read_dir(root.join("adapters/command-skills"))
        .expect("read adapters/command-skills/")
        .filter_map(Result::ok)
        .filter_map(|e| {
            let p = e.path();
            if p.is_dir() && p.join("SKILL.md").is_file() {
                Some(e.file_name().to_string_lossy().into_owned())
            } else {
                None
            }
        })
        .collect();
    cs_names.sort();
    assert_eq!(
        cs_names, EXPECTED_COMMANDS,
        "adapters/command-skills/*/SKILL.md mismatch"
    );

    for name in EXPECTED_COMMANDS {
        let cmd_path = root.join("commands").join(format!("{name}.md"));
        let cs_path = root
            .join("adapters/command-skills")
            .join(name)
            .join("SKILL.md");

        for (label, path) in [("command", &cmd_path), ("command-skill", &cs_path)] {
            let raw = fs::read_to_string(path).expect("read command file");
            if label == "command" {
                let fm = extract_skill_frontmatter(&raw).unwrap_or_else(|| {
                    panic!("missing YAML frontmatter in {}", rel_slash(&root, path))
                });
                assert!(
                    !fm.contains("/b3-"),
                    "{} YAML frontmatter must not contain '/b3-' slash mentions:\n{fm}",
                    rel_slash(&root, path)
                );
                assert_yaml_frontmatter_description_quoted(&fm, &rel_slash(&root, path));
            }
            assert!(
                !raw.contains(".ps1") && !raw.contains(".sh"),
                "{label} {name} must not reference retired .ps1/.sh wrappers"
            );
            assert!(
                !raw.contains("b3-guard") && !raw.contains("b3-pr-github"),
                "{label} {name} must not reference retired b3-guard/b3-pr-github"
            );
            assert_eq!(
                find_pascal_case_cli_flag(&raw),
                None,
                "{label} {name} must not contain -PascalCase flags"
            );
            let dispatch_owner = match *name {
                "b3-audit" => Some("skills/engineering/code-review/references/baseline-audit.md"),
                "b3-research-ship" => Some("workflows/research-ship.md"),
                "b3-pr-resolve" | "b3-pr-reply" | "b3-pr-comment" => {
                    Some("skills/engineering/pr-feedback/SKILL.md")
                }
                _ => None,
            };
            let owner_body = dispatch_owner.map(|owner| {
                fs::read_to_string(root.join(owner)).expect("read canonical dispatch owner")
            });
            assert!(
                owner_body
                    .as_deref()
                    .unwrap_or(&raw)
                    .contains("dispatch-naming.md"),
                "{label} {name} or its canonical owner must reference dispatch-naming.md"
            );
            assert!(
                !raw.contains("AGENTS.md"),
                "{label} {name} must bootstrap B3_HOME self-contained without assuming root AGENTS.md"
            );
            if matches!(
                *name,
                "b3-implement" | "b3-ship" | "b3-review" | "b3-review-loop" | "b3-verify"
            ) {
                assert!(
                    raw.contains(".b3/home") && raw.contains("host fallback"),
                    "{label} {name} missing self-contained B3_HOME fallback chain"
                );
            }
        }
    }

    let read_pair = |name: &str| -> (String, String) {
        let cmd = fs::read_to_string(root.join("commands").join(format!("{name}.md")))
            .expect("read command");
        let cs = fs::read_to_string(
            root.join("adapters/command-skills")
                .join(name)
                .join("SKILL.md"),
        )
        .expect("read command-skill");
        (cmd, cs)
    };

    // Entry points share one method contract across hosts. Their discovery metadata stays separate.
    // Ship and review-loop intentionally differ in host entrypoint wording; retain their
    // specific contract checks below rather than requiring exact body equality.
    for name in [
        "b3-audit",
        "b3-debug",
        "b3-implement",
        "b3-plan",
        "b3-pr-comment",
        "b3-pr-reply",
        "b3-pr-resolve",
        "b3-refactor",
        "b3-research",
        "b3-research-ship",
        "b3-review",
        "b3-verify",
    ] {
        let (command, skill) = read_pair(name);
        let (_, command_body) = command.split_once("\n# ").expect("command body");
        let (_, skill_body) = skill.split_once("\n# ").expect("skill body");
        assert_eq!(
            normalize_lf(command_body),
            normalize_lf(skill_body),
            "{name}"
        );
    }

    let (plan_cmd, plan_cs) = read_pair("b3-plan");
    for body in [&plan_cmd, &plan_cs] {
        assert!(
            body.contains("plan-only")
                && body.contains("planning/SKILL.md")
                && body.contains("--route planning")
                && body.contains("explicit supported preference")
                && body.contains("safe parallelism"),
            "both Plan entrypoints must preserve plan-only, routing and independent dispatch decisions"
        );
    }

    let (impl_cmd, impl_cs) = read_pair("b3-implement");
    assert!(impl_cmd.contains("skips `workflows/feature-implementation.md`"));
    assert!(impl_cs.contains("skips `workflows/feature-implementation.md`"));
    assert!(impl_cmd.contains("/b3-review-loop") && impl_cmd.contains("/b3-ship"));

    let (dbg_cmd, dbg_cs) = read_pair("b3-debug");
    assert!(
        dbg_cmd.contains("debugging/SKILL.md")
            && dbg_cmd.contains("verification/SKILL.md")
            && dbg_cmd.contains("3 failed")
            && !dbg_cmd.contains("inline on `main`")
            && dbg_cmd.contains("independent of model routing")
            && dbg_cmd.contains("--route debugging")
    );
    assert!(
        dbg_cs.contains("debugging/SKILL.md")
            && dbg_cs.contains("verification/SKILL.md")
            && dbg_cs.contains("3 failed")
            && !dbg_cs.contains("inline on `main`")
            && dbg_cs.contains("independent of model routing")
            && dbg_cs.contains("--route debugging")
    );

    let (rev_cmd, rev_cs) = read_pair("b3-review");
    assert!(
        rev_cmd.contains("review-template.md")
            && rev_cmd.contains("code-review/SKILL.md")
            && rev_cmd.contains("single-pass")
    );
    assert!(
        rev_cs.contains("review-template.md")
            && rev_cs.contains("code-review/SKILL.md")
            && rev_cs.contains("single-pass")
    );

    let (rl_cmd, rl_cs) = read_pair("b3-review-loop");
    for body in [&rl_cmd, &rl_cs] {
        assert!(body.contains("review-loop/strategy.md"));
        assert!(body.contains("resolve-run") && body.contains("{RUN_DIR}/review-loop/"));
    }

    let strategy =
        fs::read_to_string(root.join("review-loop/strategy.md")).expect("read strategy.md");
    assert!(
        strategy.contains("SINGLE_AGENT_LIMIT")
            && strategy.contains("cannot emit `PASS` on `HIGH`/`CRITICAL`"),
        "review-loop/strategy.md must enforce SINGLE_AGENT_LIMIT blocking HIGH/CRITICAL PASS"
    );

    let (ship_cmd, _) = read_pair("b3-ship");
    assert!(ship_cmd.contains("SINGLE_AGENT_LIMIT") && ship_cmd.contains("workflows/ship.md"));

    let (ver_cmd, ver_cs) = read_pair("b3-verify");
    assert!(
        ver_cmd.contains("verify-run")
            && ver_cmd.contains("verify-check")
            && ver_cmd.contains("verification/SKILL.md")
    );
    assert!(
        ver_cs.contains("verify-run")
            && ver_cs.contains("verify-check")
            && ver_cs.contains("verification/SKILL.md")
    );

    let (res_cmd, res_cs) = read_pair("b3-research");
    for (label, body) in [
        ("command", res_cmd.as_str()),
        ("command-skill", res_cs.as_str()),
    ] {
        let low = body.to_ascii_lowercase();
        assert!(
            body.contains("~/.b3/state/<repo-key>/research-ship/")
                && body.contains("research-engineering-patterns/SKILL.md")
                && body.contains("workflows/research-ship.md")
                && low.contains("read-only")
                && low.contains("stop when"),
            "b3-research {label} missing lightweight/read-only/routing boundaries"
        );
    }

    let (aud_cmd, aud_cs) = read_pair("b3-audit");
    for body in [&aud_cmd, &aud_cs] {
        assert!(
            body.contains("references/baseline-audit.md")
                && body.contains("read-only")
                && body.contains("unchanged files")
                && body.contains("empty diffs"),
            "both Audit entrypoints must route directly to the baseline procedure"
        );
    }
    let baseline_ref = fs::read_to_string(
        root.join("skills/engineering/code-review/references/baseline-audit.md"),
    )
    .expect("read baseline-audit.md");
    assert!(
        baseline_ref.contains("EMPTY_DIFF")
            && baseline_ref.contains("UNKNOWN / INCOMPLETE")
            && baseline_ref.contains("SINGLE_AGENT_LIMIT")
            && baseline_ref.contains("review-template.md")
            && baseline_ref.contains("**Allowed read-only verification & checks")
            && baseline_ref.contains("b3 guard verify-check")
            && baseline_ref.contains("**Disallowed artifact-creating operations")
            && baseline_ref.contains("never invoke `b3 guard verify-run`")
            && baseline_ref.contains("no unauthorized side effects")
            && baseline_ref.contains("~/.b3/state/"),
        "baseline-audit.md missing strict read-only vs artifact-creating boundary"
    );

    let (ref_cmd, ref_cs) = read_pair("b3-refactor");
    for (label, body) in [
        ("command", ref_cmd.as_str()),
        ("command-skill", ref_cs.as_str()),
    ] {
        assert!(
            body.contains("problem-solving/SKILL.md")
                && body.contains("verification/SKILL.md")
                && body.contains("refactoring/SKILL.md")
                && body.contains("residue-checklist.md")
                && body.contains("INTENTIONAL COMPLEXITY")
                && body.contains("b3-performance-reviewer.md")
                && body.contains("Refactor")
                && body.contains("Cleanup")
                && body.contains("Optimize")
                && body.contains("Stop after scoped verification")
                && body.contains("In every mode")
                && body.contains("b3 guard diff-scope")
                && body.contains("mechanical-check")
                && body.contains("symbol-check")
                && body.contains("risk-triggered specialists on `HIGH`/`CRITICAL`")
                && body.contains("`SINGLE_AGENT_LIMIT` and `INCOMPLETE`"),
            "b3-refactor {label} missing refactor/cleanup/optimize routing or non-escalation contracts"
        );
    }

    for pr_cmd_name in ["b3-pr-resolve", "b3-pr-reply", "b3-pr-comment"] {
        let (c, s) = read_pair(pr_cmd_name);
        assert!(
            c.contains("pr-feedback/SKILL.md") && c.contains("PR_MUTATION_OWNER_REQUIRED"),
            "{pr_cmd_name} command missing pr-feedback/SKILL.md or PR_MUTATION_OWNER_REQUIRED"
        );
        assert!(
            s.contains("pr-feedback/SKILL.md") && s.contains("PR_MUTATION_OWNER_REQUIRED"),
            "{pr_cmd_name} command-skill missing pr-feedback/SKILL.md or PR_MUTATION_OWNER_REQUIRED"
        );
    }
    let (pr_cmt_cmd, pr_cmt_cs) = read_pair("b3-pr-comment");
    for (label, body) in [("command", &pr_cmt_cmd), ("command-skill", &pr_cmt_cs)] {
        assert!(
            body.contains("default mode `both`")
                && body.contains("never silently downgrade to summary-only"),
            "b3-pr-comment {label} missing default both / no silent downgrade contract"
        );
    }
    let pr_fb_skill = fs::read_to_string(root.join("skills/engineering/pr-feedback/SKILL.md"))
        .expect("read pr-feedback/SKILL.md");
    assert!(
        pr_fb_skill.contains("Default publication mode is `both`")
            && pr_fb_skill.contains("silently downgrade to summary-only")
            && pr_fb_skill.contains("skills/engineering/code-review/references/review-template.md")
            && pr_fb_skill.contains("../code-review/references/review-template.md"),
        "pr-feedback/SKILL.md missing default both, no silent downgrade, or explicit review-template.md path"
    );

    // Workstream B: shared invocation-level --inherit documented once in canonical dispatch contract + host/config docs
    let dispatch_md = fs::read_to_string(root.join("workflows/references/dispatch-naming.md"))
        .expect("read dispatch-naming.md");
    assert!(
        dispatch_md.contains("[--inherit]")
            && dispatch_md.contains("invocation_inherit: true")
            && dispatch_md.contains("dispatch_overrides: {}"),
        "dispatch-naming.md missing canonical --inherit contract"
    );
    let adapters_md =
        fs::read_to_string(root.join("adapters/README.md")).expect("read adapters/README.md");
    assert!(
        adapters_md.contains("Invocation-level `--inherit` per host")
            && adapters_md.contains("Codex Desktop / CLI")
            && adapters_md.contains("Claude Code")
            && adapters_md.contains("Cursor")
            && adapters_md.contains("Antigravity"),
        "adapters/README.md missing per-host --inherit documentation"
    );
    let config_doc =
        fs::read_to_string(root.join("docs/configuration.md")).expect("read docs/configuration.md");
    assert!(
        config_doc.contains("Invocation-level `--inherit`")
            && config_doc.contains("[--inherit] [--json]"),
        "docs/configuration.md missing --inherit documentation"
    );

    // Items B, E, H: proportional escalation, advisory vs blocker triage, anti-overengineering parity
    let ship_wf = fs::read_to_string(root.join("workflows/ship.md")).expect("read ship.md");
    assert!(
        !ship_wf.contains("`>=4` tasks"),
        "workflows/ship.md must not escalate to detailed purely on task count"
    );
    assert!(
        ship_wf.contains("SYMBOL_ADVISORY") && ship_wf.contains("MECHANICAL_ADVISORY"),
        "workflows/ship.md must distinguish advisory heuristic signals from confirmed blockers"
    );
    let rev_role =
        fs::read_to_string(root.join("agents/b3-reviewer.md")).expect("read b3-reviewer");
    let fix_role = fs::read_to_string(root.join("agents/b3-fixer.md")).expect("read b3-fixer");
    let arch_role =
        fs::read_to_string(root.join("agents/b3-architecture-reviewer.md")).expect("read arch");
    for (name, body) in [
        ("b3-reviewer", rev_role.as_str()),
        ("b3-fixer", fix_role.as_str()),
        ("b3-architecture-reviewer", arch_role.as_str()),
        ("review-loop/strategy", strategy.as_str()),
    ] {
        assert!(
            body.contains("INTENTIONAL COMPLEXITY"),
            "{name} must recognize INTENTIONAL COMPLEXITY consistently"
        );
    }
}

#[test]
fn continuous_scheduling_and_incremental_integration_contracts() {
    let root = repo_root();
    let read_lf = |rel: &str| -> String {
        let raw = fs::read_to_string(root.join(rel))
            .unwrap_or_else(|e| panic!("failed to read {rel}: {e}"));
        normalize_lf(&raw)
    };

    // 1. Canonical planning: 3-way dependency classification, early shared-contract extraction,
    //    critical-path ordering, and strict <= 4,000 B caps.
    let planning_skill = read_lf("skills/engineering/planning/SKILL.md");
    let plan_cmd = read_lf("commands/b3-plan.md");
    let plan_cs = read_lf("adapters/command-skills/b3-plan/SKILL.md");

    for (rel, body) in [
        (
            "skills/engineering/planning/SKILL.md",
            planning_skill.as_str(),
        ),
        ("commands/b3-plan.md", plan_cmd.as_str()),
        ("adapters/command-skills/b3-plan/SKILL.md", plan_cs.as_str()),
    ] {
        assert!(
            body.len() <= 4_000,
            "{rel} ({} B) exceeds 4000 B cap",
            body.len()
        );
    }
    let planning_low = planning_skill.to_ascii_lowercase();
    assert!(
        planning_skill.contains("depends_on")
            && planning_skill.contains("read_only_deps")
            && planning_low.contains("integration constraint")
            && planning_low.contains("3-way")
            && planning_low.contains("shared")
            && planning_low.contains("early")
            && planning_low.contains("critical path"),
        "canonical planning method must define dependency classes, shared prerequisites and critical path"
    );

    // 2. Canonical scheduling (`workflows/references/dispatch-naming.md` <= 9,200 B).
    let dispatch_doc = read_lf("workflows/references/dispatch-naming.md");
    assert!(
        dispatch_doc.len() <= 9_200,
        "workflows/references/dispatch-naming.md ({} B) exceeds 9200 B cap",
        dispatch_doc.len()
    );
    for token in [
        "14 B3 commands",
        "TASK_VERIFIED != DEPENDENCY_OUTPUT_AVAILABLE",
        "--active-specs",
        "--active-reads",
        "--verified-dirty-paths",
        "admitted_tasks",
        "deferred_tasks",
        "--worker-bases",
        "stale_base_conflict",
    ] {
        assert!(
            dispatch_doc.contains(token),
            "workflows/references/dispatch-naming.md missing '{token}'"
        );
    }

    // 3. Workflows (`ship.md`, `research-ship.md`), resume procedures, and templates
    //    wire `output_ready` / `integrated`, `--active-specs`, `--verified-dirty-paths`,
    //    and `--worker-bases` within strict byte caps.
    let ship_wf = read_lf("workflows/ship.md");
    let rs_wf = read_lf("workflows/research-ship.md");
    for (name, workflow) in [("Ship", &ship_wf), ("Research Ship", &rs_wf)] {
        assert!(
            workflow.contains("references/dispatch-naming.md"),
            "{name} must use the common host dispatch contract"
        );
    }
    for token in [
        "dispatch_overrides",
        "reasoning_effort",
        "config_warnings",
        "capability_warning",
    ] {
        assert!(
            dispatch_doc.contains(token),
            "host routing contract missing {token}"
        );
    }
    let fast_path = dispatch_doc
        .lines()
        .find(|line| line.contains("**Fast-path:**"))
        .expect("missing shared dispatch fast-path");
    assert!(
        fast_path.contains("Eligible inline work")
            && fast_path.contains("requested_reasoning_effort")
            && fast_path.contains("confirmed active")
    );
    assert_eq!(
        dispatch_doc.matches("**Fast-path:**").count(),
        1,
        "model-and-effort fast-path must have one canonical definition"
    );
    assert!(!dispatch_doc.contains("Run 1-unit `XS` inline"));
    let guide = read_lf("docs/ship-and-review-guide.md");
    assert_eq!(guide.matches("model-and-effort fast-path").count(), 2);
    assert!(!guide.contains("unset/auto or == main"));
    assert!(ship_wf.contains("shared fast-path for model and effort"));
    for path in [
        "commands/b3-implement.md",
        "adapters/command-skills/b3-implement/SKILL.md",
    ] {
        assert!(
            read_lf(path).contains("workflows/references/dispatch-naming.md"),
            "{path}"
        );
    }
    let ship_resume = read_lf("workflows/references/ship-resume.md");
    let rs_resume = read_lf("workflows/references/research-ship-resume.md");
    let ship_tpl = read_lf("workflows/references/ship-templates.md");
    let rs_tpl = read_lf("workflows/references/research-ship-templates.md");
    let rs_gates = read_lf("workflows/references/research-ship-gates.md");
    let phase_k = rs_wf
        .lines()
        .find(|line| line.contains("**K. Authorized merge:**"))
        .expect("missing Research Ship Phase K");
    let (_, after_authorization) = phase_k
        .split_once("`MERGE_AUTHORIZED`")
        .expect("Phase K must require Phase J authorization");
    let (merge_step, post_merge_step) = after_authorization
        .split_once("`merge-policy-check --post-merge`")
        .expect("Phase K must verify the completed merge");
    assert!(merge_step.contains("merge the authorized HEAD into the approved target"));
    assert!(post_merge_step.contains("`POST_MERGE_VERIFIED`"));

    assert!(
        ship_wf.len() <= 9_500,
        "workflows/ship.md ({} B) exceeds 9500 B cap",
        ship_wf.len()
    );
    assert!(
        rs_wf.len() <= 9_500,
        "workflows/research-ship.md ({} B) exceeds 9500 B cap",
        rs_wf.len()
    );
    assert!(
        ship_tpl.len() + ship_resume.len() <= 6_000,
        "ship-templates.md + ship-resume.md ({} B) exceeds 6000 B cap",
        ship_tpl.len() + ship_resume.len()
    );
    assert!(
        rs_tpl.len() + rs_resume.len() + rs_gates.len() <= 12_000,
        "research-ship-{{templates,resume,gates}}.md ({} B) exceeds 12000 B cap",
        rs_tpl.len() + rs_resume.len() + rs_gates.len()
    );

    for (rel, body) in [
        ("workflows/ship.md", ship_wf.as_str()),
        ("workflows/research-ship.md", rs_wf.as_str()),
        ("workflows/references/ship-resume.md", ship_resume.as_str()),
        (
            "workflows/references/research-ship-resume.md",
            rs_resume.as_str(),
        ),
    ] {
        for token in [
            "output_ready",
            "integrated",
            "--active-specs",
            "--active-reads",
            "--verified-dirty-paths",
            "--worker-bases",
        ] {
            assert!(body.contains(token), "{rel} missing '{token}'");
        }
    }

    for (rel, body) in [
        ("workflows/references/ship-templates.md", ship_tpl.as_str()),
        (
            "workflows/references/research-ship-templates.md",
            rs_tpl.as_str(),
        ),
    ] {
        assert!(
            body.contains("pending|output_ready|integrated") && body.contains("| integration |"),
            "{rel} missing integration state column or pending|output_ready|integrated enum"
        );
    }

    for token in [
        "transitively",
        "dispatch_fingerprint",
        "earliest invalid stage",
    ] {
        assert!(
            rs_resume.contains(token),
            "Research Ship resume missing {token}"
        );
    }

    // 4. All 10 mandatory orchestration scenarios exist in `evals/workflows/orchestration/`
    //    (full YAML schema + artifact containment checked in eval_fixtures_schema_uniqueness_and_artifact_safety)
    //    and match `evals/README.md` (`404` / `22`).
    const MANDATORY_ORCHESTRATION_SCENARIOS: &[&str] = &[
        "abcde-continuous-release.yaml",
        "cross-wave-write-conflict.yaml",
        "cross-wave-rw-conflict.yaml",
        "concurrency-slot-saturation.yaml",
        "isolated-output-unintegrated-gate.yaml",
        "partial-worker-failure-isolation.yaml",
        "resume-mid-wave-active-workers.yaml",
        "task-decomposition-shared-prereq.yaml",
        "research-ship-parallel-disputed-isolation.yaml",
        "host-limitation-sequential-fallback.yaml",
    ];

    let orch_dir = root.join("evals/workflows/orchestration");
    for fname in MANDATORY_ORCHESTRATION_SCENARIOS {
        assert!(
            orch_dir.join(fname).is_file(),
            "missing mandatory orchestration scenario: evals/workflows/orchestration/{fname}"
        );
    }

    let orch_yaml_count = fs::read_dir(&orch_dir)
        .expect("read evals/workflows/orchestration")
        .filter_map(Result::ok)
        .filter(|e| e.path().is_file() && e.file_name().to_string_lossy().ends_with(".yaml"))
        .count();
    assert_eq!(
        orch_yaml_count, 23,
        "expected 23 YAML fixtures in evals/workflows/orchestration/, found {orch_yaml_count}"
    );

    let evals_readme = read_lf("evals/README.md");
    assert!(
        evals_readme.contains("`476` YAML")
            && evals_readme.contains("| `skills/` | 222 |")
            && evals_readme.contains("| `agents/` | 18 |")
            && evals_readme.contains("| `workflows/ship/` | 76 |")
            && evals_readme.contains("| `workflows/clarification/` | 17 |")
            && evals_readme.contains("| `workflows/orchestration/` | 23 |")
            && evals_readme.contains("| `workflows/hooks/` | 8 |")
            && evals_readme.contains("| `workflows/static-analysis/` | 8 |")
            && evals_readme.contains("| `workflows/context-intelligence/` | 8 |"),
        "evals/README.md inventory out of sync with 476 total / 222 skills / 18 agents / 76 workflows/ship"
    );

    // 5. `scripts/README.md` flag documentation.
    let scripts_readme = read_lf("scripts/README.md");
    for flag in [
        "--active-specs",
        "--active-reads",
        "--verified-dirty-paths",
        "--worker-bases",
        "--reuse-from",
        "--expected-scope",
    ] {
        assert!(
            scripts_readme.contains(flag),
            "scripts/README.md missing CLI flag documentation for '{flag}'"
        );
    }
}

#[test]
fn hook_integration_canonical_contract_and_no_duplication() {
    let root = repo_root();

    let hook_ref = fs::read_to_string(root.join("workflows/references/hook-integration.md"))
        .expect("read workflows/references/hook-integration.md");
    for required in [
        "[hooks]",
        "enabled = true",
        "mode = \"enforce\"",
        "Tier 0",
        "Tier 1",
        "Tier 2",
        "B3_HOOK_ACTIVE",
        "clarification-gate.md",
    ] {
        assert!(
            hook_ref.contains(required),
            "workflows/references/hook-integration.md missing '{required}'"
        );
    }

    let hooks_doc = fs::read_to_string(root.join("docs/hooks.md")).expect("read docs/hooks.md");
    for required in [
        "EVENT_BLOCKING",
        "NATIVE_BLOCKING",
        "NOT_VERIFIED",
        "Cursor",
        "Claude Code",
        "Codex",
        "Antigravity",
        "Git",
        "mermaid",
    ] {
        assert!(
            hooks_doc.contains(required),
            "docs/hooks.md missing '{required}'"
        );
    }

    let adr = fs::read_to_string(
        root.join("research/decisions/decision-015-native-guard-event-hooks.md"),
    )
    .expect("read decision-015");
    assert!(adr.contains("hook-integration.md") || adr.contains("b3 hook"));

    let disp = fs::read_to_string(root.join("workflows/references/dispatch-naming.md"))
        .expect("read dispatch-naming.md");
    assert!(disp.contains("hook-integration.md"));

    let ex_path = root.join("config/config.example.toml");
    let config_ex = fs::read_to_string(&ex_path).expect("read config.example.toml");
    let (parsed_hooks, parsed_warnings) =
        b3::config::resolve_hooks_config_from_paths(Some(&ex_path), None);
    assert!(
        parsed_warnings.is_empty(),
        "unexpected warnings parsing config.example.toml: {parsed_warnings:?}"
    );
    assert!(parsed_hooks.enabled);
    assert_eq!(parsed_hooks.mode, b3::config::HookMode::Enforce);
    assert!(
        config_ex.contains("clarification_gate = true")
            && config_ex.contains("understanding_threshold = 96"),
        "config/config.example.toml must include planning clarification keys alongside [hooks]"
    );
}

#[test]
fn clarification_gate_canonical_contract_and_no_duplication() {
    // Static contract & anti-bloat checks only (NOT live AI behavioral verification).
    let root = repo_root();

    let rule_raw = fs::read_to_string(root.join("rules/engineering-principles.md"))
        .expect("read rules/engineering-principles.md");
    assert!(
        rule_raw.contains("workflows/references/clarification-gate.md"),
        "rules/engineering-principles.md must defer clarification policy to clarification-gate.md"
    );

    let contract = fs::read_to_string(root.join("workflows/references/clarification-gate.md"))
        .expect("read workflows/references/clarification-gate.md");
    let contract_lf = normalize_lf(&contract);
    assert!(
        contract_lf.len() <= 5_800,
        "workflows/references/clarification-gate.md ({} B) exceeds 5800 B static cap",
        contract_lf.len()
    );
    for required_fragment in [
        "clarification_gate = true",
        "understanding_threshold = 96",
        "clarification_gate = false",
        "next valid layer",
        "evidence-grounded heuristic trigger",
        "block solely on score",
        "Parent-Only Ownership & Maximum Safe Parallelism",
        "sole clarification owner",
        "Workers **must NOT** load `clarification-gate.md`",
        "`XS` | `S` | `M` | `L` | `XL` | `XXL`",
        "`XS` / `S`",
        "**7-Step Contract:**",
        "**10 Dimensions:**",
        "Critical, irreversible, security, or authz ambiguity:",
        "**regardless of score**",
        "Targeted Reassessment & Inheritance",
        "Reassess **only** on material triggers",
        "Continuous isolation (`A..F`):",
    ] {
        assert!(
            contract_lf.contains(required_fragment),
            "workflows/references/clarification-gate.md missing '{required_fragment}'"
        );
    }

    for rel in [
        "workflows/references/dispatch-naming.md",
        "skills/engineering/planning/SKILL.md",
        "workflows/ship.md",
        "workflows/research-ship.md",
        "workflows/feature-implementation.md",
    ] {
        let raw = fs::read_to_string(root.join(rel)).unwrap_or_else(|e| panic!("read {rel}: {e}"));
        assert!(
            raw.contains("clarification-gate.md"),
            "{rel} must cross-link clarification-gate.md"
        );
    }

    // F03 regression guards on workflows/ship.md.
    let ship_wf =
        fs::read_to_string(root.join("workflows/ship.md")).expect("read workflows/ship.md");
    assert!(
        ship_wf.contains("skip immediate `verify-check` after `verify-run` `0` w/ 0 edits"),
        "workflows/ship.md must preserve skip immediate verify-check after verify-run 0 with 0 edits"
    );
    assert!(
        ship_wf.contains("Unignored run-dirty files block `PASS`"),
        "workflows/ship.md must preserve 'Unignored run-dirty files block `PASS`'"
    );

    let config_example = fs::read_to_string(root.join("config/config.example.toml"))
        .expect("read config/config.example.toml");
    assert!(
        config_example.contains("[planning]")
            && config_example.contains("clarification_gate = true")
            && config_example.contains("understanding_threshold = 96"),
        "config/config.example.toml missing canonical planning config"
    );

    let policy_example = fs::read_to_string(root.join("config/policy.example.toml"))
        .expect("read config/policy.example.toml");
    assert!(
        policy_example.contains("auto_merge = \"disabled\"")
            && policy_example.contains("auto_merge_max_risk = \"LOW\""),
        "config/policy.example.toml missing canonical governance policy defaults"
    );

    let cfg_doc =
        fs::read_to_string(root.join("docs/configuration.md")).expect("read docs/configuration.md");
    for required_doc_fragment in [
        "Field-level precedence:",
        "next valid layer",
        "understanding_threshold = 90",
        "clarification_gate = false",
    ] {
        assert!(
            cfg_doc.contains(required_doc_fragment),
            "docs/configuration.md missing '{required_doc_fragment}'"
        );
    }

    assert_eq!(
        EXPECTED_CLARIFICATION_EVALS.len(),
        17,
        "expected 17 clarification eval entries"
    );
    let clarif_yaml_count = fs::read_dir(root.join("evals/workflows/clarification"))
        .expect("read evals/workflows/clarification")
        .filter_map(Result::ok)
        .filter(|e| e.path().is_file() && e.file_name().to_string_lossy().ends_with(".yaml"))
        .count();
    assert_eq!(
        clarif_yaml_count, 17,
        "expected 17 YAML fixtures in evals/workflows/clarification/, found {clarif_yaml_count}"
    );

    // Ensure no command or command-skill duplicates the clarification rubric.
    for name in EXPECTED_COMMANDS {
        for path in [
            root.join("commands").join(format!("{name}.md")),
            root.join("adapters/command-skills")
                .join(name)
                .join("SKILL.md"),
        ] {
            let raw = fs::read_to_string(&path).expect("read command/skill file");
            assert!(
                !raw.contains("understanding_threshold")
                    && !raw.contains("10 Understanding Assessment Dimensions")
                    && !raw.contains("**10 Dimensions:**"),
                "{} must not duplicate clarification rubric",
                rel_slash(&root, &path)
            );
        }
    }

    // Ensure 6 canonical b3-*.md roles (planner + reviewer + fixer + 3 specialists).
    let mut role_count = 0usize;
    for entry in fs::read_dir(root.join("agents")).expect("read agents/") {
        let p = entry.expect("agent entry").path();
        if p.is_file()
            && p.extension().and_then(|e| e.to_str()) == Some("md")
            && p.file_name().and_then(|n| n.to_str()) != Some("README.md")
        {
            role_count += 1;
        }
    }
    assert_eq!(role_count, 6, "expected 6 canonical agent roles");
}

#[test]
fn static_analysis_canonical_contract_and_anti_bloat() {
    let root = repo_root();

    // (a) Canonical static-analysis contract size & required tokens.
    let contract_raw = fs::read_to_string(root.join("workflows/references/static-analysis.md"))
        .expect("read workflows/references/static-analysis.md");
    let contract = normalize_lf(&contract_raw);
    assert!(
        contract.len() <= 6_500,
        "workflows/references/static-analysis.md ({} B) exceeds 6500 B static cap",
        contract.len()
    );

    // F08: tree equality alone is insufficient for guard/lint reuse.
    let proof_line = contract
        .lines()
        .find(|line| line.starts_with("- Pre-review verify-run/check/"))
        .expect("pre-review reuse proof");
    for witness in [
        "Guard/lint exact base/HEAD/tree/scope/options",
        "verify §1+HEAD if required",
        "B3 binary/policy",
        "resolved sizing/unit limits/concurrency",
        "b3 config show --json",
        "same root/home/env",
        "Git/index/FS/case/worktree/ownership",
        "cmd/OS/arch/runner/toolchain/version/env/config(+ext)/deps/cases",
        "Hash valid inputs, no secrets",
        "invalid/missing/mismatch: rerun affected check",
        "verify-run without `--reuse-from`",
    ] {
        assert!(
            proof_line.contains(witness),
            "reuse proof missing '{witness}'"
        );
    }
    assert!(contract.contains("§6: matching"));
    assert!(!proof_line.contains("Reuse exact base/HEAD/tree/scope"));
    for (rel, witness, obsolete) in [
        (
            "workflows/ship.md",
            "Reuse guard per static-analysis §6 input proof",
            "Reuse guard w/ matching base/tree/scope/options",
        ),
        (
            "review-loop/strategy.md",
            "with equivalent §6 input proof",
            "if fresh base/HEAD/tree/scope/options",
        ),
    ] {
        let body = normalize_lf(&fs::read_to_string(root.join(rel)).expect("read reuse guidance"));
        assert!(body.contains(witness), "{rel}: missing input proof");
        assert!(!body.contains(obsolete), "{rel}: obsolete tree-only reuse");
    }
    for required in [
        "REUSE",
        "FALLBACK",
        "BOOTSTRAP",
        "L1",
        "L2",
        "L3",
        "L4",
        "Production-consumer verification",
        "unit tests != runtime/production caller",
        "VERIFY_STALE",
        "PREEXISTING_BASELINE",
        "WORKFLOW_ONLY",
        "allowed-paths",
        "Adaptive Scope",
        "Coverage-gap",
        "XS",
        "XXL",
        "Inline / Sequential",
        "Shared Disjoint Writes",
        "Isolated Writes",
        "supplementary protection",
        "unrelated, unchanged, non-blocking",
        "only when",
        "owns the entire affected scope",
        "Compare individual diagnostics",
        "LOCAL",
        "BATCH",
        "FULL",
        "pending_shared_checks",
        "--reuse-from",
        "--expected-scope",
    ] {
        assert!(
            contract.contains(required),
            "workflows/references/static-analysis.md missing '{required}'"
        );
    }

    let ver_skill = normalize_lf(
        &fs::read_to_string(root.join("skills/engineering/verification/SKILL.md"))
            .expect("read verification/SKILL.md"),
    );
    for required in [
        "REUSE",
        "LOCAL",
        "BATCH",
        "FULL",
        "--reuse-from",
        "--expected-scope",
        "pending_shared_checks",
    ] {
        assert!(
            ver_skill.contains(required),
            "skills/engineering/verification/SKILL.md missing '{required}'"
        );
    }
    for (rel, reqs) in [
        (
            "workflows/references/static-analysis.md",
            &[
                "diff-scope` before accepting",
                "recommended_verify_scope=full",
                "instruction_contract_change",
                ".,.b3/config.toml",
                "orchestration-only reuse",
            ][..],
        ),
        (
            "skills/engineering/verification/SKILL.md",
            &[
                "b3 guard diff-scope` before accepting",
                "recommended_verify_scope=full",
                ".,.b3/config.toml",
            ][..],
        ),
        (
            "skills/engineering/problem-solving/SKILL.md",
            &[
                "diff-scope + mechanical-check",
                "recommended_verify_scope=full",
                "any `review.bugbot` `off|auto|required`",
            ][..],
        ),
        (
            "workflows/feature-implementation.md",
            &[
                "diff-scope` + `mechanical-check",
                "recommended_verify_scope=full",
                "any `review.bugbot` `off\\|auto\\|required`",
            ][..],
        ),
        (
            "workflows/ship.md",
            &[
                "diff-scope` before accepting",
                "recommended_verify_scope=full` independently of size/risk",
                ".,.b3/config.toml",
                "any `review.bugbot`",
            ][..],
        ),
    ] {
        let body = normalize_lf(&fs::read_to_string(root.join(rel)).expect("read F01 guidance"));
        for tok in reqs {
            assert!(body.contains(tok), "{rel} missing F01 guard '{tok}'");
        }
    }
    for rel in [
        "workflows/ship.md",
        "workflows/feature-implementation.md",
        "skills/engineering/problem-solving/SKILL.md",
    ] {
        let body = normalize_lf(&fs::read_to_string(root.join(rel)).expect("read fast-path doc"));
        assert!(
            !body.contains("bugbot=\"off\""),
            "{rel} must not gate XS/S low-risk fast-path on bugbot=\"off\""
        );
    }
    let cursor_readme = normalize_lf(
        &fs::read_to_string(root.join("adapters/cursor/README.md")).expect("read cursor README"),
    );
    assert!(
        cursor_readme.contains("/b3-implement"),
        "adapters/cursor/README.md handoff rule must include /b3-implement"
    );
    // Validate Markdown table column integrity (no unescaped '|' inside cells).
    let count_unescaped_pipes = |line: &str| -> usize {
        let mut count = 0usize;
        let mut prev_bs = false;
        for ch in line.chars() {
            if ch == '|' && !prev_bs {
                count += 1;
            }
            prev_bs = ch == '\\' && !prev_bs;
        }
        count
    };
    for rel in [
        "workflows/feature-implementation.md",
        "docs/system-lifecycle.md",
        "docs/roadmap.md",
        "docs/ci-architecture.md",
        "adapters/cursor/README.md",
    ] {
        let body = normalize_lf(&fs::read_to_string(root.join(rel)).expect("read markdown"));
        let mut expected_pipes: Option<usize> = None;
        for (idx, line) in body.lines().enumerate() {
            let trimmed = line.trim();
            if trimmed.starts_with('|') && trimmed.ends_with('|') {
                let pipes = count_unescaped_pipes(trimmed);
                match expected_pipes {
                    None => expected_pipes = Some(pipes),
                    Some(exp) => assert_eq!(
                        pipes,
                        exp,
                        "{rel}:{} broken Markdown table column count (got {pipes} unescaped pipes, expected {exp}): {trimmed}",
                        idx + 1
                    ),
                }
            } else {
                expected_pipes = None;
            }
        }
    }

    // Pure planning, research, audit, and PR-communication commands must not require write-verification runs.
    for pure_cmd in [
        "b3-plan",
        "b3-research",
        "b3-pr-comment",
        "b3-pr-reply",
        "b3-audit",
    ] {
        let cmd_raw = fs::read_to_string(root.join("commands").join(format!("{pure_cmd}.md")))
            .expect("read pure command");
        let cs_raw = fs::read_to_string(
            root.join("adapters/command-skills")
                .join(pure_cmd)
                .join("SKILL.md"),
        )
        .expect("read pure command-skill");
        for (label, body) in [("command", cmd_raw), ("command-skill", cs_raw)] {
            assert!(
                !body.contains("verify-run"),
                "{pure_cmd} {label} must not require verify-run overhead"
            );
        }
    }

    // Review-loop strategy & conditional dispatch-naming & narrow baseline reviewer checks
    let rl_strategy = normalize_lf(
        &fs::read_to_string(root.join("review-loop/strategy.md")).expect("read strategy.md"),
    );
    assert!(
        rl_strategy.len() <= 5_200,
        "review-loop/strategy.md ({} B) exceeds 5200 B cap",
        rl_strategy.len()
    );
    assert!(
        rl_strategy.contains("static-analysis.md")
            && rl_strategy.contains("skip Iter-1 guards & lint"),
        "review-loop/strategy.md must reference static-analysis.md and reuse fresh Iter-1 guards & lint"
    );
    let disp_ref = normalize_lf(
        &fs::read_to_string(root.join("workflows/references/dispatch-naming.md"))
            .expect("read dispatch-naming.md"),
    );
    assert!(
        disp_ref.len() <= 9_200 && disp_ref.contains("only when") && disp_ref.contains("static-analysis.md"),
        "workflows/references/dispatch-naming.md must load static-analysis.md conditionally within 9200 B"
    );
    let rev_agent = normalize_lf(
        &fs::read_to_string(root.join("agents/b3-reviewer.md")).expect("read b3-reviewer.md"),
    );
    assert!(
        !rev_agent.contains("ignore `PREEXISTING_BASELINE`")
            && !rev_agent.contains("ignore PREEXISTING_BASELINE"),
        "agents/b3-reviewer.md must not instruct blanket ignoring PREEXISTING_BASELINE"
    );
    assert!(
        rev_agent.contains("unrelated unchanged non-blocking `PREEXISTING_BASELINE`"),
        "agents/b3-reviewer.md must qualify baseline skipping narrowly"
    );

    // (b) Cross-links across workflows, review-loop, skills, reviewer agent, and docs.
    for rel in [
        "workflows/ship.md",
        "workflows/research-ship.md",
        "workflows/feature-implementation.md",
        "review-loop/strategy.md",
        "skills/engineering/verification/SKILL.md",
        "skills/engineering/code-review/SKILL.md",
        "skills/engineering/refactoring/SKILL.md",
        "agents/b3-reviewer.md",
        "docs/hooks.md",
        "docs/ship-and-review-guide.md",
    ] {
        let raw = fs::read_to_string(root.join(rel)).unwrap_or_else(|e| panic!("read {rel}: {e}"));
        assert!(
            raw.contains("static-analysis.md"),
            "{rel} must cross-link static-analysis.md"
        );
    }

    // Eval suite inventory for workflows/static-analysis/.
    assert_eq!(
        EXPECTED_STATIC_ANALYSIS_EVALS.len(),
        8,
        "expected 8 static-analysis eval entries"
    );
    let sa_yaml_count = fs::read_dir(root.join("evals/workflows/static-analysis"))
        .expect("read evals/workflows/static-analysis")
        .filter_map(Result::ok)
        .filter(|e| e.path().is_file() && e.file_name().to_string_lossy().ends_with(".yaml"))
        .count();
    assert_eq!(
        sa_yaml_count, 8,
        "expected 8 YAML fixtures in evals/workflows/static-analysis/, found {sa_yaml_count}"
    );

    // (c) Strict anti-bloat counts: commands, agents, guard modules, Cargo.toml deps, and context budget.
    let count_md_excl_readme = |dir: &Path| -> usize {
        fs::read_dir(dir)
            .unwrap_or_else(|e| panic!("read {}: {e}", dir.display()))
            .filter_map(Result::ok)
            .filter(|e| {
                let p = e.path();
                p.is_file()
                    && p.extension().and_then(|x| x.to_str()) == Some("md")
                    && p.file_name().and_then(|n| n.to_str()) != Some("README.md")
            })
            .count()
    };

    let cmd_count = count_md_excl_readme(&root.join("commands"));
    assert_eq!(
        cmd_count, 14,
        "expected 14 commands/*.md, found {cmd_count}"
    );

    let agent_count = count_md_excl_readme(&root.join("agents"));
    assert_eq!(
        agent_count, 6,
        "expected 6 runtime agent files in agents/*.md (excl. README.md), found {agent_count}"
    );

    let guard_module_count = fs::read_dir(root.join("src/guard"))
        .expect("read src/guard")
        .filter_map(Result::ok)
        .filter(|e| {
            let p = e.path();
            p.is_file()
                && p.extension().and_then(|x| x.to_str()) == Some("rs")
                && p.file_name().and_then(|n| n.to_str()) != Some("mod.rs")
        })
        .count();
    assert_eq!(
        guard_module_count, 20,
        "expected 20 guard modules under src/guard/*.rs (excl. mod.rs), found {guard_module_count}"
    );
    let context_rs =
        normalize_lf(&fs::read_to_string(root.join("src/context.rs")).expect("context.rs"));
    let runs_rs =
        normalize_lf(&fs::read_to_string(root.join("src/guard/runs.rs")).expect("runs.rs"));
    let paths_rs =
        normalize_lf(&fs::read_to_string(root.join("src/guard/paths.rs")).expect("paths.rs"));
    assert!(
        !context_rs.contains("crate::adapters"),
        "src/context.rs must not depend on adapters"
    );
    assert!(
        !runs_rs.contains("crate::adapters"),
        "src/guard/runs.rs must not depend on adapters"
    );
    for forbidden in [
        "guard::runs",
        "guard::packets",
        "guard::cache",
        "guard::evidence",
        "guard::ledger",
        "guard::verify",
        "guard::merge_policy",
    ] {
        assert!(
            !paths_rs.contains(forbidden),
            "leaf src/guard/paths.rs must not depend on {forbidden}"
        );
    }
    for pr_file in ["gh_exec.rs", "state.rs", "verify.rs", "github.rs"] {
        let src_text = normalize_lf(
            &fs::read_to_string(root.join("src/pr").join(pr_file)).expect("read pr file"),
        );
        let prod_text = src_text.split("#[cfg(test)]").next().unwrap_or(&src_text);
        assert!(
            !prod_text.contains("crate::guard"),
            "src/pr/{pr_file} production code must not depend on crate::guard"
        );
        assert!(
            !prod_text.contains("crate::cli"),
            "src/pr/{pr_file} production code must not depend on crate::cli"
        );
    }
    let mp_rs =
        normalize_lf(&fs::read_to_string(root.join("src/guard/merge_policy.rs")).expect("mp.rs"));
    let mp_prod = mp_rs.split("#[cfg(test)]").next().unwrap_or(&mp_rs);
    assert!(
        !mp_prod.contains("crate::pr::verify::run("),
        "src/guard/merge_policy.rs must consume structured verify_github_state, not stdout run()"
    );

    let cargo_toml =
        normalize_lf(&fs::read_to_string(root.join("Cargo.toml")).expect("read Cargo.toml"));
    let mut in_deps = false;
    let mut found_deps_header = false;
    let mut dep_lines = Vec::new();
    for line in cargo_toml.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            if trimmed == "[dependencies]" {
                in_deps = true;
                found_deps_header = true;
                continue;
            }
            if in_deps {
                break;
            }
        } else if in_deps && !trimmed.is_empty() && !trimmed.starts_with('#') {
            dep_lines.push(trimmed.to_string());
        }
    }
    assert!(
        found_deps_header,
        "Cargo.toml missing [dependencies] section"
    );
    assert!(
        dep_lines.is_empty(),
        "Cargo.toml must retain zero external dependencies, found: {dep_lines:?}"
    );
}

#[test]
fn adaptive_implementation_and_debugging_contracts() {
    let root = repo_root();
    let read =
        |path: &str| normalize_lf(&fs::read_to_string(root.join(path)).expect("read contract"));
    let implementation = read("skills/engineering/problem-solving/SKILL.md");
    assert!(implementation.contains("reuse current specs, contracts, plans, and discovery"));
    assert!(implementation.contains("reuse fresh matching worker receipts"));
    assert!(implementation.contains("review is clean and inputs remain unchanged"));
    assert!(implementation.contains("reverify the affected closure"));
    assert!(implementation.contains("broaden checks when closure is unproven"));
    assert!(implementation.contains("max 2 fix-verify rounds"));

    let debugging = read("skills/engineering/debugging/SKILL.md");
    assert!(debugging.contains("diagnostic hypothesis checks do not count as fix attempts"));
    assert!(debugging.contains("3 failed fix attempts"));
    assert!(debugging.contains("reproduction, diagnostics, and ruled-out hypotheses"));
    assert!(debugging.contains("stop redundant work"));
    assert!(debugging.contains("checks are safe to run concurrently"));
    let risk_gate = concat!(
        "require `mechanical-check` and one fresh independent `b3-reviewer` ",
        "(plus triggered specialists; report `SINGLE_AGENT_LIMIT` and `INCOMPLETE` ",
        "if unavailable) before declaring `PASS`"
    );
    assert!(
        debugging.contains(&format!(
            "On `HIGH`/`CRITICAL` diffs (`b3 guard diff-scope`), also {risk_gate}"
        )),
        "direct debugging skill missing HIGH/CRITICAL independent review and triggered specialist gate"
    );
    for path in [
        "commands/b3-debug.md",
        "adapters/command-skills/b3-debug/SKILL.md",
    ] {
        let command = read(path);
        assert!(command.contains("debugging/SKILL.md"), "{path}");
        assert!(
            command.contains(&format!(
                "For `HIGH`/`CRITICAL` fixes (`b3 guard diff-scope`), {risk_gate}"
            )),
            "{path}: missing HIGH/CRITICAL independent review and triggered specialist gate"
        );
    }
}

#[test]
fn adaptive_planning_replanning_and_ownership_contracts() {
    let root = repo_root();
    let read_lf = |rel: &str| -> String {
        normalize_lf(
            &fs::read_to_string(root.join(rel)).unwrap_or_else(|e| panic!("read {rel}: {e}")),
        )
    };

    // F01, F07/F08, & F10/F11: effective-contract selective replanning, grounded criteria (no 25%/50%),
    // contract revocation before downstream admission (keeping history as non-proof), and immutable dispatch identity.
    let resume = read_lf("workflows/references/ship-resume.md");
    assert!(
        resume.contains("Effective-Contract Reconciliation")
            && resume.contains("block redispatch")
            && resume.contains("git merge-base --is-ancestor <sha> HEAD")
            && !resume.contains("commit descends `HEAD`")
            && resume.contains("impl_agent, dispatch_plan_version, dispatch_fingerprint")
            && resume.contains("revoke **task+dependents** `readiness: draft`, `status: pending`, `integration: pending`")
            && resume.contains("non-proof")
            && resume.contains("Plan changes")
            && !resume.contains("Plan `version` == `plan_version`"),
        "ship-resume.md missing F01/F07/F10/F11/P1/P2 state revocation, ancestry, immutable dispatch identity, or non-proof history contract"
    );

    let ship = read_lf("workflows/ship.md");
    let dispatch = read_lf("workflows/references/dispatch-naming.md");
    let decision_019 = read_lf("research/decisions/decision-019-full-system-skill-synthesis.md");
    assert!(
        ship.contains("Selective Replanning")
            && ship.contains("block redispatch via `--active-specs` while old workers write")
            && ship.contains("Save `impl_agent`, `dispatch_plan_version`, `dispatch_fingerprint`")
            && ship.contains("impl_agent, dispatch_plan_version, dispatch_fingerprint")
            && ship.contains("revoke `readiness: draft`, `integration: pending`")
            && ship.contains("non-proof")
            && ship.contains("specification-engineering")
            && !ship.contains(">25%")
            && !ship.contains(">50%")
            && !decision_019.contains(">25%")
            && !decision_019.contains(">50%"),
        "ship.md or decision-019 failed F07/F08/F09/F10/F11/P2 contract assertions"
    );
    assert!(
        dispatch.contains("impl_agent, dispatch_plan_version, dispatch_fingerprint")
            && dispatch.contains("write `files`")
            && dispatch
                .contains("revoke `readiness`/`integration`/stale evidence before downstream use")
            && dispatch.contains("--active-specs"),
        "dispatch-naming.md missing F07/F10/F11/P2 immutable dispatch identity or invalidation guard"
    );

    // F02, F09 & M:N traceability: XS/S HIGH/CRITICAL keeps spec+checks across commands & problem-solving;
    // trivial XS/S+LOW skips spec/planning; M:N REQ/INV <-> Task <-> Check supported cleanly.
    let spec_skill = read_lf("skills/engineering/specification-engineering/SKILL.md");
    let spec_check =
        read_lf("skills/engineering/specification-engineering/references/spec-checklist.md");
    let decomp = read_lf("skills/engineering/planning/references/decomposition-strategies.md");
    let planning = read_lf("skills/engineering/planning/SKILL.md");
    let problem_solving = read_lf("skills/engineering/problem-solving/SKILL.md");
    let impl_cmd = read_lf("commands/b3-implement.md");
    let impl_cs = read_lf("adapters/command-skills/b3-implement/SKILL.md");
    let plan_cmd = read_lf("commands/b3-plan.md");
    let plan_cs = read_lf("adapters/command-skills/b3-plan/SKILL.md");
    assert!(
        spec_skill.contains("`XS`/`S` `HIGH`/`CRITICAL`")
            && spec_check.contains("`XS`/`S` `HIGH`/`CRITICAL`")
            && spec_check.contains("REQ/INV -> Task -> Check")
            && spec_check.contains("M:N"),
        "specification-engineering missing F02 XS/S HIGH/CRITICAL parity or M:N traceability"
    );
    assert!(
        planning.contains("`XS`/`S` `HIGH`/`CRITICAL`")
            && planning.contains("vertical/behavior slices")
            && planning.contains("M:N")
            && !planning.contains("1:1 REQ/INV")
            && !planning.contains("1:1 AC-to-check")
            && !plan_cs.contains("1:1")
            && decomp.contains("Task Decomposition & Verification Discipline"),
        "planning or b3-plan missing F02/F04/M:N traceability assertions or still forces 1:1"
    );
    assert!(
        problem_solving.contains("specification-engineering")
            && problem_solving.contains("on `>=M`, `>=MEDIUM` risk, or unclear behavior")
            && problem_solving.contains("else inline (`XS`/`S`+`LOW`)")
            && impl_cmd.contains("problem-solving/SKILL.md")
            && impl_cs.contains("problem-solving/SKILL.md")
            && plan_cmd.contains("planning/SKILL.md")
            && plan_cs.contains("planning/SKILL.md"),
        "F09 adaptive specification triggers or trivial bypass missing in problem-solving/b3-implement/b3-plan"
    );

    // F03 & F07 Context Packet binding: canonical ownership + (impl_agent, plan_version, task_spec_fingerprint).
    let tpl = read_lf("workflows/references/ship-templates.md");
    let mp_section = tpl
        .split("## 1. Master plan")
        .nth(1)
        .and_then(|s| s.split("## 2. Progress").next())
        .expect("master-plan section in ship-templates.md");
    assert!(
        !mp_section.contains("- status:") && !tpl.contains("<title + version>"),
        "ship-templates.md must keep live task status out of master-plan.md and keep plan_id stable across version bumps"
    );
    assert!(
        tpl.contains("Omit `## Approach` entry for `notes`/`detailed`")
            && tpl.contains("plan_id: <stable slug>")
            && tpl.contains("active_tasks:")
            && tpl.contains("Context Packet")
            && tpl.contains("impl_agent: <id>")
            && tpl.contains("| dispatch_plan_version | dispatch_fingerprint |")
            && tpl.contains("dispatch_plan_version: <v>")
            && tpl.contains("task_spec_fingerprint: <sha>")
            && tpl.contains("\n- run_status: running\n")
            && !tpl.contains("| run_status:")
            && tpl.contains("Invalidated contract revokes `readiness: draft`, `status: pending`, `integration: pending`"),
        "ship-templates.md missing single-owner approach, active_tasks, Context Packet F11/P2 binding, F10 revocation, or stable plan_id rules"
    );

    let db_skill = read_lf("skills/backend/database-engineering/SKILL.md");
    let db_sql_ref =
        read_lf("skills/backend/database-engineering/references/sql-and-migrations.md");
    assert!(
        db_skill.contains("write skew")
            && db_skill.contains("`Serializable` + whole-transaction retry")
            && db_sql_ref.contains("write skew")
            && db_sql_ref.contains("`SERIALIZABLE` with whole-transaction `40001` retries"),
        "database-engineering SKILL.md and sql-and-migrations.md must warn against REPEATABLE READ write skew for cross-row invariants"
    );

    // Provenance & synthesis artifacts exist across WS1-WS9 + WS-G (and moved redundant files remain deleted).
    for rel in [
        "skills/engineering/specification-engineering/SKILL.md",
        "skills/engineering/specification-engineering/references/spec-checklist.md",
        "skills/engineering/planning/references/decomposition-strategies.md",
        "skills/engineering/performance-engineering/SKILL.md",
        "skills/engineering/performance-engineering/references/benchmark-checklist.md",
        "skills/engineering/observability-reliability/SKILL.md",
        "skills/engineering/concurrency-safety/SKILL.md",
        "skills/engineering/verification/references/runtime-verification.md",
        "skills/engineering/refactoring/references/dependency-hygiene.md",
        "skills/architecture/simplest-correct/references/architecture-checklist.md",
        "skills/backend/database-engineering/SKILL.md",
        "skills/backend/database-engineering/references/sql-and-migrations.md",
        "skills/backend/api-design/references/reliability-and-idempotency.md",
        "skills/backend/api-security/references/web-and-crypto-threats.md",
        "research/decisions/decision-019-full-system-skill-synthesis.md",
    ] {
        assert!(
            root.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR))
                .is_file(),
            "missing synthesis artifact: {rel}"
        );
    }
    for removed in [
        "skills/engineering/planning/references/spec-planning.md",
        "skills/backend/ef-core/references/sql-and-migrations.md",
        "skills/backend/ef-core/SKILL.md",
        "skills/backend/ef-core",
        "evals/skills/ef-core",
        "skills/backend/nodejs-runtime/references/observability.md",
    ] {
        assert!(
            !root
                .join(removed.replace('/', std::path::MAIN_SEPARATOR_STR))
                .exists(),
            "superseded file should remain deleted to prevent duplicate ownership: {removed}"
        );
    }

    // Zero active `ef-core` references outside historical `research/` & `knowledge/personal/`.
    let mut active_ef_core_hits: Vec<String> = Vec::new();
    let mut stack: Vec<PathBuf> = [
        "AGENTS.md",
        "CLAUDE.md",
        "README.md",
        "rules",
        "skills",
        "commands",
        "agents",
        "workflows",
        "review-loop",
        "adapters",
        "evals",
        "docs",
        "scripts",
    ]
    .into_iter()
    .map(|rel| root.join(rel))
    .collect();
    while let Some(p) = stack.pop() {
        let Ok(meta) = fs::symlink_metadata(&p) else {
            continue;
        };
        if meta.file_type().is_symlink() || b3::fs::is_reparse_or_symlink(&p) {
            continue;
        }
        let rel = rel_slash(&root, &p);
        if rel.to_ascii_lowercase().contains("ef-core") {
            active_ef_core_hits.push(format!("path:{rel}"));
        }
        if meta.is_dir() {
            if let Ok(rd) = fs::read_dir(&p) {
                for entry in rd.flatten() {
                    stack.push(entry.path());
                }
            }
        } else if meta.is_file() {
            let bytes = fs::read(&p).unwrap_or_else(|e| panic!("read {rel}: {e}"));
            let txt = String::from_utf8_lossy(&bytes);
            if txt.to_ascii_lowercase().contains("ef-core") {
                active_ef_core_hits.push(format!("content:{rel}"));
            }
        }
    }
    assert!(
        active_ef_core_hits.is_empty(),
        "found stale active ef-core references outside research/ & knowledge/personal/: {active_ef_core_hits:?}"
    );

    let cmp = read_lf("research/comparisons/full-system-skill-synthesis-2026.md");
    for needle in [
        "WS8 Decomposition",
        "WS9 Independent Synthesis Review",
        "f2010547121b3351e4923fe467205079e4593a32",
        "bf31e0b5d18a225809daff8c65d2f081d5178c97",
        "22f0b463e7a5e579904dd6211a520321035526f7",
        "c96b5f6552dba32e4492307493ee613581430715",
        "4d5593ed7f5d978ab643800443aad3d8c131d289",
        "56bf97e8f6078bfada4c91c23fcf7c14b6e84a07",
        "fb1be75f5ba572f718a90e1a82dc34f0f543b7fb",
    ] {
        assert!(
            cmp.contains(needle),
            "full-system-skill-synthesis-2026.md missing '{needle}'"
        );
    }
}

#[test]
fn incremental_verified_commits_principle_and_workflow_contracts() {
    let root = repo_root();
    assert_always_on_context_budget(&root);
    let read_lf = |rel: &str| -> String {
        normalize_lf(
            &fs::read_to_string(root.join(rel)).unwrap_or_else(|e| panic!("read {rel}: {e}")),
        )
    };

    // 1. Canonical global rule (applies universally, incl. standalone execution)
    let principles = read_lf("rules/engineering-principles.md");
    for needle in [
        "Incremental, verified commits",
        "logical, verifiable units",
        "earliest safe opportunity",
        "single-writer ownership",
        "never wait for unrelated tasks",
        "never commit while shared-WT peers write",
        "force splits",
        "auto-push/merge",
    ] {
        assert!(
            principles.contains(needle),
            "rules/engineering-principles.md missing '{needle}'"
        );
    }

    // 2. Canonical workflows & skills enforce safe earliest commit, isolation, batching,
    //    cumulative cross-cutting review, and no quotas/auto-push/merge.
    let feat_wf = read_lf("workflows/feature-implementation.md");
    let ship_wf = read_lf("workflows/ship.md");
    let rs_wf = read_lf("workflows/research-ship.md");
    let dispatch = read_lf("workflows/references/dispatch-naming.md");
    let prob = read_lf("skills/engineering/problem-solving/SKILL.md");
    let plan = read_lf("skills/engineering/planning/SKILL.md");
    let decomp = read_lf("skills/engineering/planning/references/decomposition-strategies.md");
    let refact = read_lf("skills/engineering/refactoring/SKILL.md");
    let phil = read_lf("docs/engineering-philosophy.md");
    let guide = read_lf("docs/ship-and-review-guide.md");

    for (rel, body) in [
        ("workflows/ship.md", ship_wf.as_str()),
        ("workflows/research-ship.md", rs_wf.as_str()),
    ] {
        assert!(
            body.len() <= 9_500,
            "{rel} ({} B) exceeds 9500 B cap",
            body.len()
        );
    }
    assert!(
        dispatch.len() <= 9_200,
        "dispatch-naming.md ({} B) exceeds 9200 B cap",
        dispatch.len()
    );
    for (rel, body) in [
        ("skills/engineering/problem-solving/SKILL.md", prob.as_str()),
        ("skills/engineering/planning/SKILL.md", plan.as_str()),
        ("skills/engineering/refactoring/SKILL.md", refact.as_str()),
    ] {
        assert!(
            body.len() <= 4_000,
            "{rel} ({} B) exceeds 4000 B cap",
            body.len()
        );
    }

    assert!(
        feat_wf.contains("Scope → Plan → Build → Verify → Review → Fix → Verify → Commit")
            && feat_wf.contains("earliest safe opportunity")
            && feat_wf
                .contains("never commit in a shared worktree while peer writers remain active")
            && feat_wf.contains("cumulative final review")
            && feat_wf.contains("without repeating review of unchanged verified work"),
        "workflows/feature-implementation.md missing incremental verified commit contract"
    );
    assert!(
        ship_wf.contains("earliest safe opportunity")
            && ship_wf.contains("ISOLATED_WRITES` when independent commits boost throughput")
            && ship_wf.contains("without delaying commits")
            && ship_wf.contains("skip unchanged verified work"),
        "workflows/ship.md missing incremental verified commit contract"
    );
    assert!(
        rs_wf.contains("earliest safe opportunity")
            && rs_wf.contains("without delaying commits")
            && rs_wf.contains("never re-review unchanged verified units"),
        "workflows/research-ship.md missing incremental verified commit contract"
    );
    assert!(
        dispatch.contains("Incremental verified commits")
            && dispatch.contains("Never `git commit` in a shared WT while peer writers run")
            && dispatch.contains("independent incremental commits materially boost throughput"),
        "workflows/references/dispatch-naming.md missing incremental verified commit contract"
    );
    assert!(
        prob.contains("standalone without B3 commands")
            && prob.contains("earliest safe opportunity")
            && prob.contains("never commit while shared-WT peers write")
            && prob.contains("no re-review of unchanged verified work"),
        "problem-solving/SKILL.md missing standalone incremental verified commit contract"
    );
    assert!(
        plan.contains("Choose cohesive commit units")
            && plan.contains("Never commit in a shared worktree while peer writers run")
            && decomp.contains("Incremental commit units"),
        "planning skill/decomposition-strategies missing incremental commit unit contract"
    );
    assert!(
        refact.contains("Verify behavior preservation & commit")
            && refact.contains("earliest safe opportunity")
            && refact.contains("never commit while shared-worktree peers write"),
        "refactoring/SKILL.md missing incremental verified commit contract"
    );
    assert!(
        phil.contains("Incremental, verified commits")
            && phil.contains("standalone work without B3 commands")
            && guide.contains("Incremental Commit")
            && guide.contains("skip unchanged verified work"),
        "docs missing incremental verified commit principle or guide alignment"
    );
}

#[test]
fn v295_route_owner_and_freshness_contract() {
    let root = repo_root();
    let read = |path: &str| normalize_lf(&fs::read_to_string(root.join(path)).unwrap());
    let dispatch = read("workflows/references/dispatch-naming.md");
    for token in [
        "Standalone resolves once; Parent resolves per dispatch, including inline",
        "identical role/complexity/risk/host/preferences/authorization/requested model-effort/capability/trigger/escalation/inheritance inputs",
        "incl. resume",
        "Dispatched worker consumes assigned route",
        "report drift/missing/ambiguous route to Parent for reevaluation",
        "no silent reroute or assumed inheritance",
        "requested_reasoning_effort` is unset or confirmed active",
        "Else dispatch",
        "Requested/inherited != actual confirmed by host metadata; unconfirmed actual UNKNOWN",
        "--inherit",
        "No bypass of authorization, risk, actual capability, independent review or verification",
        "Unresolved mandatory HIGH/CRITICAL model/effort/review capability is `INCOMPLETE`",
    ] {
        assert!(dispatch.contains(token), "route contract missing {token}");
    }
    let solving = read("skills/engineering/problem-solving/SKILL.md");
    assert!(solving.contains("Standalone resolves route once"));
    assert!(solving
        .contains("dispatched worker consumes assigned route, reports drift/missing to Parent"));
    assert!(solving.contains("capability gates even on `--inherit`"));
    assert!(!solving.contains("Skip routing lookup"));
    let planning = read("skills/engineering/planning/SKILL.md");
    assert!(planning.contains("Standalone/Parent owns route"));
    assert!(planning
        .contains("dispatched planner reuses assigned route, reports drift/missing to Parent"));
    let ship = read("workflows/ship.md");
    assert!(ship.contains("Parent routes"));
    assert!(ship.contains("workers reuse brief, report drift"));
    assert!(ship.contains("shared fast-path for model and effort"));
    assert!(ship.contains("promote even `XS`/`S`+`LOW` to `detailed`"));
    assert!(ship.contains("SINGLE_AGENT_LIMIT` blocks `PASS` on `HIGH`/`CRITICAL`"));
    let guide = read("docs/ship-and-review-guide.md");
    assert!(
        guide.contains("L0 Direct, L1 Guided, L2 Coordinated, L3 Critical describe compositions")
    );
    assert!(guide.contains("not new runtime enums or hierarchical review L0-L4"));
}

#[test]
fn context_optimization_roadmap_end_to_end_contracts() {
    let root = repo_root();
    let read_lf = |rel: &str| -> String {
        normalize_lf(
            &fs::read_to_string(root.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR)))
                .unwrap_or_else(|e| panic!("read {rel}: {e}")),
        )
    };

    // 1. Authorized removal: ef-core skill & eval fixtures remain absent with zero active references.
    assert!(
        !root.join("skills/backend/ef-core/SKILL.md").exists(),
        "skills/backend/ef-core/SKILL.md must remain absent"
    );
    assert!(
        !root.join("evals/skills/ef-core").exists(),
        "evals/skills/ef-core/ must remain absent"
    );
    for dir in ["skills", "commands", "adapters", "agents", "docs"] {
        let mut stack = vec![root.join(dir)];
        while let Some(p) = stack.pop() {
            let Ok(meta) = fs::symlink_metadata(&p) else {
                continue;
            };
            if meta.file_type().is_symlink() || b3::fs::is_reparse_or_symlink(&p) {
                continue;
            }
            let rel = rel_slash(&root, &p);
            assert!(
                !rel.to_ascii_lowercase().contains("ef-core"),
                "stale ef-core path under {dir}: {rel}"
            );
            if meta.is_dir() {
                if let Ok(rd) = fs::read_dir(&p) {
                    for entry in rd.flatten() {
                        stack.push(entry.path());
                    }
                }
            } else if meta.is_file() {
                let raw = fs::read(&p).expect("read audited file");
                let txt = String::from_utf8_lossy(&raw);
                assert!(
                    !txt.to_ascii_lowercase().contains("ef-core"),
                    "stale active ef-core content reference in {rel}"
                );
            }
        }
    }

    // 2. Consolidated and retained domain skills exist; retired split skills remain absent.
    for retained in [
        "skills/backend/dotnet-backend/SKILL.md",
        "skills/backend/nodejs-runtime/SKILL.md",
        "skills/frontend/react-components/SKILL.md",
        "skills/frontend/react-performance/SKILL.md",
        "skills/frontend/typescript-contracts/SKILL.md",
        "skills/threejs/threejs/SKILL.md",
        "skills/threejs/threejs/references/r3f-and-performance.md",
    ] {
        assert!(
            root.join(retained.replace('/', std::path::MAIN_SEPARATOR_STR))
                .is_file(),
            "retained/consolidated domain skill missing: {retained}"
        );
    }
    for retired in [
        "skills/backend/aspnet-core",
        "skills/backend/csharp-async",
        "skills/frontend/react-hooks",
        "skills/threejs/react-three-fiber",
        "skills/threejs/threejs-performance",
        "skills/threejs/threejs-resources",
        "evals/skills/aspnet-core",
        "evals/skills/csharp-async",
        "evals/skills/react-hooks",
        "evals/skills/react-three-fiber",
        "evals/skills/threejs-performance",
        "evals/skills/threejs-resources",
    ] {
        assert!(
            !root
                .join(retired.replace('/', std::path::MAIN_SEPARATOR_STR))
                .exists(),
            "retired domain skill/eval dir must remain absent: {retired}"
        );
    }

    // 3. context-engineering skill exists with all 3 activation eval buckets.
    assert!(
        root.join("skills/engineering/context-engineering/SKILL.md")
            .is_file(),
        "missing skills/engineering/context-engineering/SKILL.md"
    );
    for bucket in ["should-trigger", "should-not-trigger", "near-miss"] {
        let dir = root.join("evals/skills/context-engineering").join(bucket);
        let cnt = fs::read_dir(&dir)
            .unwrap_or_else(|e| panic!("read {}: {e}", dir.display()))
            .filter_map(Result::ok)
            .filter(|e| e.path().is_file() && e.file_name().to_string_lossy().ends_with(".yaml"))
            .count();
        assert!(
            cnt >= 1,
            "evals/skills/context-engineering/{bucket} must have >= 1 yaml fixture, found {cnt}"
        );
    }

    // 4. Zero forbidden always-on keywords across AGENTS.md, rules/*.md, and all 39 SKILL.md frontmatters.
    assert_eq!(
        contains_forbidden_always_on_routing_keyword(&read_lf("AGENTS.md")),
        None,
        "AGENTS.md leaked forbidden always-on keyword"
    );
    for entry in fs::read_dir(root.join("rules")).expect("read rules/") {
        let p = entry.expect("rule entry").path();
        if p.is_file() && p.extension().and_then(|e| e.to_str()) == Some("md") {
            let rel = rel_slash(&root, &p);
            let raw = normalize_lf(&fs::read_to_string(&p).expect("read rule"));
            assert_eq!(
                contains_forbidden_always_on_routing_keyword(&raw),
                None,
                "{rel} leaked forbidden always-on keyword"
            );
        }
    }
    let mut skill_files = Vec::new();
    collect_skill_md_files(&root.join("skills"), &mut skill_files);
    collect_skill_md_files(&root.join("adapters/command-skills"), &mut skill_files);
    assert_eq!(skill_files.len(), 39, "expected 39 SKILL.md files");
    for sf in skill_files {
        let rel = rel_slash(&root, &sf);
        let raw = fs::read_to_string(&sf).expect("read SKILL.md");
        let fm = extract_skill_frontmatter(&raw)
            .unwrap_or_else(|| panic!("missing YAML frontmatter in {rel}"));
        assert_eq!(
            contains_forbidden_always_on_routing_keyword(&fm),
            None,
            "{rel} frontmatter leaked forbidden always-on keyword"
        );
    }

    // 5. b3 context measure --strict succeeds with net always_on_total < 15731 and static telemetry scope.
    assert_always_on_context_budget(&root);
    let root_str = root.to_str().expect("repo_root utf8");
    let (cli_code, cli_out, cli_err) =
        run_b3(&["context", "measure", "--repo-root", root_str, "--strict"]);
    assert_eq!(
        cli_code, 0,
        "b3 context measure --strict failed:\nout={cli_out}\nerr={cli_err}"
    );
    assert!(
        cli_out.contains("telemetry_scope   : static_file_bytes_only (runtime_tokens=UNKNOWN)"),
        "missing static telemetry_scope in b3 context measure output:\n{cli_out}"
    );

    // 6. Canonical doc and workflow reference alignment assertions.
    let doc_checks: &[(&str, &[&str])] = &[
        (
            "docs/context-routing.md",
            &[
                "context-engineering",
                "context-cache --action check --reuse-from",
                "CONTEXT_REUSE_HIT",
                "CONTEXT_REUSE_MISS",
                "live_lsp_eligible=true",
            ],
        ),
        (
            "docs/configuration.md",
            &[
                "context.mode",
                "context.packet_max_bytes",
                "1024..=32768",
                "4096",
                "B3_CONTEXT_MODE",
            ],
        ),
        (
            "docs/hooks.md",
            &[
                "PreCompact",
                "BeforeCompact",
                "run-check --resume-packet",
                "Unsupported",
                "b3 hook status",
                "UNKNOWN(host_owned)",
                "NOT_VERIFIED",
            ],
        ),
        (
            "workflows/references/hook-integration.md",
            &[
                "PreCompact",
                "BeforeCompact",
                "run-check --resume-packet",
                "Unsupported",
                "b3 hook status",
                "UNKNOWN(host_owned)",
                "NOT_VERIFIED",
            ],
        ),
        (
            "docs/architecture.md",
            &[
                "--resume-packet",
                "--reuse-from",
                "[context]",
                "512 B",
                "8192 B",
            ],
        ),
        (
            "docs/ship-and-review-guide.md",
            &[
                "--resume-packet",
                "--reuse-from",
                "[context]",
                "B3_CONTEXT_MODE",
                "512 B",
                "8192 B",
                "telemetry_scope: static_file_bytes_only (runtime_tokens=UNKNOWN)",
            ],
        ),
        (
            "docs/evaluation.md",
            &[
                "telemetry_scope: static_file_bytes_only (runtime_tokens=UNKNOWN)",
                "NOT_VERIFIED",
                "--resume-packet",
                "--reuse-from",
                "PreCompact",
                "UNKNOWN(host_owned)",
                "dotnet-backend",
                "nodejs-runtime",
                "typescript-contracts",
                "decision-020",
            ],
        ),
        (
            "docs/roadmap.md",
            &[
                "0A",
                "0B",
                "telemetry_scope: static_file_bytes_only (runtime_tokens=UNKNOWN)",
                "NOT_VERIFIED",
                "--resume-packet",
                "--reuse-from",
                "[context]",
                "PreCompact",
                "UNKNOWN(host_owned)",
                "dotnet-backend",
                "nodejs-runtime",
                "typescript-contracts",
                "decision-020",
            ],
        ),
    ];

    for (rel, required_tokens) in doc_checks {
        let body = read_lf(rel);
        for token in *required_tokens {
            assert!(
                body.contains(token),
                "{rel} missing aligned roadmap contract token '{token}'"
            );
        }
    }

    let scripts_readme = read_lf("scripts/README.md");
    let run_check_row = scripts_readme
        .lines()
        .find(|line| line.starts_with("| `run-check` |"))
        .expect("scripts/README.md missing | `run-check` | row");
    for token in [
        "--resume-packet",
        "RESUME_OK",
        "RESUME_ATTENTION",
        "RESUME_BLOCKED",
    ] {
        assert!(
            run_check_row.contains(token),
            "scripts/README.md run-check row missing '{token}': {run_check_row}"
        );
    }
    let context_cache_row = scripts_readme
        .lines()
        .find(|line| line.starts_with("| `context-cache` |"))
        .expect("scripts/README.md missing | `context-cache` | row");
    for token in [
        "--scope-id",
        "--ignore-dirty-paths",
        "--reuse-from",
        "CONTEXT_REUSE_HIT",
        "CONTEXT_REUSE_MISS",
    ] {
        assert!(
            context_cache_row.contains(token),
            "scripts/README.md context-cache row missing '{token}': {context_cache_row}"
        );
    }
}

#[test]
fn ci_workflow_verify_shards_cover_all_integration_test_targets() {
    let ci_yml = fs::read_to_string(repo_root().join(".github/workflows/ci.yml"))
        .expect("read .github/workflows/ci.yml")
        .replace("\r\n", "\n");
    let tests_dir = repo_root().join("tests");
    let mut stems = Vec::new();
    for entry in fs::read_dir(&tests_dir).expect("read tests/") {
        let entry = entry.expect("dir entry");
        let path = entry.path();
        if path.is_file() && path.extension().and_then(|e| e.to_str()) == Some("rs") {
            let stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .expect("utf-8 test stem")
                .to_string();
            stems.push(stem);
        }
    }
    stems.sort();
    assert!(!stems.is_empty(), "expected integration tests under tests/");

    fn validate_windows_ci_shards(ci_yml: &str, stems: &[String]) -> Result<(), String> {
        let mut windows_cmds: Vec<&str> = Vec::new();
        let mut in_windows_entry = false;
        for raw_line in ci_yml.lines() {
            let line = raw_line.trim();
            if let Some(os_val) = line
                .strip_prefix("- os:")
                .or_else(|| line.strip_prefix("os:"))
            {
                in_windows_entry = os_val.trim().trim_matches('"') == "windows-latest";
                continue;
            }
            if in_windows_entry {
                if let Some(cmd) = line.strip_prefix("test_cmd:") {
                    windows_cmds.push(cmd.trim());
                } else if line == "steps:" {
                    in_windows_entry = false;
                }
            }
        }
        if windows_cmds.len() < 2 {
            return Err("expected at least 2 Windows verify shard commands".to_string());
        }
        let mut covered_tests = std::collections::BTreeSet::new();
        let mut has_lib = false;
        for cmd in &windows_cmds {
            // #13/B10: Strip trailing YAML comments and stop at Cargo's `--` test-binary separator
            // so only effective Cargo target arguments count toward coverage.
            let effective = cmd.split('#').next().unwrap_or("");
            let tokens: Vec<&str> = effective.split_whitespace().collect();
            let mut i = 0;
            while i < tokens.len() {
                if tokens[i] == "--" {
                    break;
                }
                if tokens[i] == "--lib" {
                    has_lib = true;
                } else if tokens[i] == "--test" {
                    if let Some(&name) = tokens.get(i + 1) {
                        if name != "--" {
                            covered_tests.insert(name.to_string());
                            i += 1;
                        }
                    }
                }
                i += 1;
            }
        }
        for stem in stems {
            if !covered_tests.contains(stem) {
                return Err(format!(
                    "Windows verify shards missing exact '--test {stem}' for tests/{stem}.rs"
                ));
            }
        }
        if !has_lib {
            return Err("Windows verify shards missing '--lib' unit tests".to_string());
        }
        Ok(())
    }

    validate_windows_ci_shards(&ci_yml, &stems)
        .unwrap_or_else(|e| panic!(".github/workflows/ci.yml: {e}"));

    // In a plain YAML scalar, an inline comment never reaches the runner.
    // Cargo forwards everything after "--" to the test binary.
    let fixture = "\
- os: windows-latest
  test_cmd: cargo test --lib --test alpha
- os: windows-latest
  test_cmd: cargo test --test beta
";
    let targets = ["alpha".to_string(), "beta".to_string()];
    validate_windows_ci_shards(fixture, &targets).expect("valid two-shard control");
    for change in [
        "cargo test --lib # --test alpha",
        "cargo test --lib -- --test alpha",
        "cargo test --test alpha # --lib",
    ] {
        let broken = fixture.replace("cargo test --lib --test alpha", change);
        assert!(
            validate_windows_ci_shards(&broken, &targets).is_err(),
            "only effective cargo arguments provide coverage: {change}"
        );
    }

    // Negative controls (B10): moving a suite to Linux, prefix-colliding a suite name,
    // or removing --lib from Windows shards must all fail validation.
    let first_stem = &stems[0];
    let moved_to_linux = ci_yml.replace(&format!("--test {first_stem}"), "");
    assert!(
        validate_windows_ci_shards(&moved_to_linux, &stems).is_err(),
        "removing a Windows shard test must fail even if another OS runs cargo test"
    );
    let prefix_collided = ci_yml.replace(
        &format!("--test {first_stem}"),
        &format!("--test {first_stem}_extra"),
    );
    assert!(
        validate_windows_ci_shards(&prefix_collided, &stems).is_err(),
        "prefix-colliding test name must not satisfy exact '--test {first_stem}'"
    );
    let no_win_lib = ci_yml.replace(" --lib ", " ");
    assert!(
        validate_windows_ci_shards(&no_win_lib, &stems).is_err(),
        "removing --lib from Windows shards must fail even if fast-gate runs --lib"
    );
    let rel_yml = fs::read_to_string(repo_root().join(".github/workflows/release.yml"))
        .expect("read .github/workflows/release.yml")
        .replace("\r\n", "\n");
    validate_windows_ci_shards(&rel_yml, &stems)
        .unwrap_or_else(|e| panic!(".github/workflows/release.yml: {e}"));
}

#[test]
fn anti_overengineering_v2_contracts() {
    let root = repo_root();
    let read_lf = |rel: &str| -> String {
        normalize_lf(
            &fs::read_to_string(root.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR)))
                .unwrap_or_else(|e| panic!("read {rel}: {e}")),
        )
    };

    // 1. Pre-implementation prevention & risk-based pre-code triggers
    let principles = read_lf("rules/engineering-principles.md");
    assert!(
        principles.contains("stdlib")
            && principles.contains("native tools")
            && principles.contains("delete/simplify before adding")
            && principles.contains("bottleneck evidence"),
        "rules/engineering-principles.md missing pre-implementation prevention contract"
    );
    let prob = read_lf("skills/engineering/problem-solving/SKILL.md");
    assert!(
        prob.contains("existing")
            && prob.contains("stdlib")
            && prob.contains("native tools")
            && prob.contains("delete/simplify before adding")
            && prob.contains("Delete → Simplify → Optimize"),
        "problem-solving/SKILL.md missing prevention or fix-order contract"
    );
    let ship = read_lf("workflows/ship.md");
    assert!(
        ship.contains("promote even `XS`/`S`+`LOW` to `detailed`")
            && ship.contains("subsystem/cache/custom algo or parser")
            && ship.contains("Pre-code Review (`detailed`, Ship canonical owner)")
            && ship.contains("boundaries/coupling/state ownership/concurrency")
            && ship.contains("disproportionate arch/algo complexity")
            && ship.contains("`XS`/`S`+`LOW`"),
        "workflows/ship.md missing depth promotion, architecture risk coverage, or canonical pre-code ownership"
    );
    let plan = read_lf("skills/engineering/planning/SKILL.md");
    assert!(
        plan.contains("under `/b3-ship`, JIT Scope/Gate in `workflows/ship.md` owns pre-code review"),
        "planning/SKILL.md must defer /b3-ship pre-code review to JIT Scope/Gate to avoid duplicate review"
    );
    let precode_eval = read_lf("evals/workflows/ship/pre-code-complexity-trigger.yaml");
    assert!(
        precode_eval.contains("initially planned as S + LOW")
            && precode_eval.contains("promotes depth to detailed"),
        "pre-code-complexity-trigger.yaml must test depth promotion from S + LOW at JIT Scope"
    );

    // 2. Reviewer & fixer anti-overengineering detection, classification, and Delete -> Simplify -> Optimize
    let rev = read_lf("agents/b3-reviewer.md");
    for needle in [
        "fix-iteration complexity",
        "stdlib/native",
        "unnecessary defensive layers",
        "disproportionate impl/test scaffolding",
        "CONFIRMED",
        "SPECULATIVE",
        "INTENTIONAL COMPLEXITY",
        "UNKNOWN",
    ] {
        assert!(
            rev.contains(needle),
            "agents/b3-reviewer.md missing '{needle}'"
        );
    }
    let fixer = read_lf("agents/b3-fixer.md");
    assert!(
        fixer.contains("Delete → Simplify → Optimize")
            && fixer.contains("correctness/security")
            && fixer.contains("INTENTIONAL COMPLEXITY"),
        "agents/b3-fixer.md missing Delete -> Simplify -> Optimize or safety preservation"
    );
    let arch_rev = read_lf("agents/b3-architecture-reviewer.md");
    assert!(
        arch_rev.contains("speculative abstractions") && arch_rev.contains("stdlib/native"),
        "agents/b3-architecture-reviewer.md missing speculative abstraction/reimplementation check"
    );
    let perf_rev = read_lf("agents/b3-performance-reviewer.md");
    assert!(
        perf_rev.contains("speculative caches") && perf_rev.contains("bottleneck evidence"),
        "agents/b3-performance-reviewer.md missing speculative optimization/cache check"
    );

    // 3. New eval fixtures exist and context budget stays strictly within bounds (<= baseline)
    for rel in [
        "evals/skills/problem-solving/should-trigger/reuse-before-custom.yaml",
        "evals/skills/code-review/should-trigger/native-tool-reimplementation.yaml",
        "evals/agents/b3-architecture-reviewer/should-not-trigger/security-boundary-intentional.yaml",
        "evals/agents/b3-performance-reviewer/should-trigger/speculative-cache-on-hot-path.yaml",
        "evals/review-loop/orchestration/fix-delete-simplify-optimize.yaml",
        "evals/workflows/ship/pre-code-complexity-trigger.yaml",
        "evals/workflows/ship/routine-xs-no-extra-gates.yaml",
    ] {
        assert!(
            root.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR))
                .is_file(),
            "missing anti-overengineering eval fixture: {rel}"
        );
    }
    assert_always_on_context_budget(&root);
}

#[test]
fn v2_1_intelligent_minimalism_portfolio_and_invariant_contracts() {
    let root = repo_root();
    let read_lf = |rel: &str| -> String {
        normalize_lf(
            &fs::read_to_string(root.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR)))
                .unwrap_or_else(|e| panic!("read {rel}: {e}")),
        )
    };

    // 1. Canonical skill standard & provenance ADR cover value bar, triggers, ownership, pruning & DEFER.
    let standard = read_lf("docs/skill-standard.md");
    for needle in [
        "Value bar:",
        "Single canonical owner:",
        "Model-neutral outcomes:",
        "Evidence-gated pruning & merging:",
        "DEFER",
        "positive discriminating triggers",
        "Preserve legitimate multi-skill composition",
    ] {
        assert!(
            standard.contains(needle),
            "docs/skill-standard.md missing '{needle}'"
        );
    }
    let adr = read_lf("research/decisions/decision-020-v2-1-intelligent-minimalism.md");
    for needle in [
        "dotnet-backend",
        "react-components",
        "threejs",
        "typescript-contracts",
        "DEFER",
        "NOT_VERIFIED",
    ] {
        assert!(
            adr.contains(needle),
            "decision-020-v2-1-intelligent-minimalism.md missing '{needle}'"
        );
    }

    // 2. Every canonical skill (25) has >=2/2/2 activation eval fixtures and appears in skills/README.md.
    let mut canonical_skills = Vec::new();
    collect_skill_md_files(&root.join("skills"), &mut canonical_skills);
    assert_eq!(
        canonical_skills.len(),
        25,
        "expected 25 canonical skills, found {}",
        canonical_skills.len()
    );
    let skills_readme = read_lf("skills/README.md");
    for sf in &canonical_skills {
        let skill_dir = sf.parent().expect("skill parent dir");
        let skill_name = skill_dir
            .file_name()
            .and_then(|n| n.to_str())
            .expect("skill dir name");
        let cat_name = skill_dir
            .parent()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .expect("category dir name");
        assert!(
            skills_readme.contains(&format!("`{cat_name}/{skill_name}`")),
            "skills/README.md missing canonical entry `{cat_name}/{skill_name}`"
        );
        for bucket in ["should-trigger", "should-not-trigger", "near-miss"] {
            let bdir = root.join("evals/skills").join(skill_name).join(bucket);
            let cnt = fs::read_dir(&bdir)
                .unwrap_or_else(|e| panic!("read {}: {e}", bdir.display()))
                .filter_map(Result::ok)
                .filter(|e| {
                    e.path().is_file() && e.file_name().to_string_lossy().ends_with(".yaml")
                })
                .count();
            assert!(
                cnt >= 2,
                "evals/skills/{skill_name}/{bucket} must have >= 2 yaml fixtures, found {cnt}"
            );
        }
    }

    // 3. Zero stale active references to the 6 retired split skills across operational dirs.
    let retired_names = [
        "react-hooks",
        "aspnet-core",
        "csharp-async",
        "threejs-resources",
        "threejs-performance",
        "react-three-fiber",
    ];
    let mut stale_hits = Vec::new();
    let mut stack: Vec<PathBuf> = [
        "AGENTS.md",
        "CLAUDE.md",
        "README.md",
        "rules",
        "skills",
        "commands",
        "agents",
        "workflows",
        "review-loop",
        "adapters",
        "evals",
    ]
    .into_iter()
    .map(|rel| root.join(rel))
    .collect();
    while let Some(p) = stack.pop() {
        let Ok(meta) = fs::symlink_metadata(&p) else {
            continue;
        };
        if meta.file_type().is_symlink() || b3::fs::is_reparse_or_symlink(&p) {
            continue;
        }
        let rel = rel_slash(&root, &p);
        for &ret in &retired_names {
            if rel.contains(ret) {
                stale_hits.push(format!("path:{rel} ({ret})"));
            }
        }
        if meta.is_dir() {
            if let Ok(rd) = fs::read_dir(&p) {
                for entry in rd.flatten() {
                    stack.push(entry.path());
                }
            }
        } else if meta.is_file() {
            let raw = fs::read(&p).expect("read operational file");
            let txt = String::from_utf8_lossy(&raw);
            for &ret in &retired_names {
                if txt.contains(ret) {
                    stale_hits.push(format!("content:{rel} ({ret})"));
                }
            }
        }
    }
    assert!(
        stale_hits.is_empty(),
        "found stale references to retired split skills in operational dirs: {stale_hits:?}"
    );

    // 4. Transferred unique invariants remain present in consolidated owners.
    let react = read_lf("skills/frontend/react-components/SKILL.md");
    for needle in ["useEffect", "abort", "stale", "references/composition.md"] {
        assert!(
            react
                .to_ascii_lowercase()
                .contains(&needle.to_ascii_lowercase()),
            "react-components/SKILL.md missing transferred invariant '{needle}'"
        );
    }
    let dotnet = read_lf("skills/backend/dotnet-backend/SKILL.md");
    for needle in [
        "IHttpClientFactory",
        "ValidateOnStart",
        "StoppingToken",
        "CancellationToken",
        "IDisposable",
    ] {
        assert!(
            dotnet.contains(needle),
            "dotnet-backend/SKILL.md missing transferred invariant '{needle}'"
        );
    }
    let three = read_lf("skills/threejs/threejs/SKILL.md");
    let three_ref = read_lf("skills/threejs/threejs/references/r3f-and-performance.md");
    for needle in [
        "BufferGeometry",
        "WebGLRenderTarget",
        "renderer.dispose()",
        "r3f-and-performance.md",
    ] {
        assert!(
            three.contains(needle),
            "threejs/SKILL.md missing transferred invariant '{needle}'"
        );
    }
    for needle in ["useFrame", "InstancedMesh", "frameloop=\"demand\""] {
        assert!(
            three_ref.contains(needle),
            "threejs/references/r3f-and-performance.md missing transferred invariant '{needle}'"
        );
    }
}

#[test]
fn v2_4_adaptive_context_intelligence_contracts() {
    let root = repo_root();
    let read_lf = |rel: &str| -> String {
        normalize_lf(&fs::read_to_string(root.join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}")))
    };

    // 1. All 8 representative v2.4 evaluation corpus fixtures exist.
    for fixture in [
        "evals/workflows/context-intelligence/01-xs-single-file-fix.yaml",
        "evals/workflows/context-intelligence/02-s-local-refactor.yaml",
        "evals/workflows/context-intelligence/03-m-multi-file-feature.yaml",
        "evals/workflows/context-intelligence/04-l-cross-module-change.yaml",
        "evals/workflows/context-intelligence/05-monorepo-hierarchical-context.yaml",
        "evals/workflows/context-intelligence/06-general-chat-no-command.yaml",
        "evals/workflows/context-intelligence/07-context-resume-and-compaction.yaml",
        "evals/workflows/context-intelligence/08-concurrent-subagent-execution.yaml",
    ] {
        assert!(
            root.join(fixture).is_file(),
            "missing v2.4 corpus fixture {fixture}"
        );
    }

    // 2. Roadmap, ADRs (decision-021 preserved DEFER + decision-022 v2.4), and validation evidence align.
    let d21 = read_lf("research/decisions/decision-021-v2-4-runtime-portability-defer.md");
    assert!(
        d21.contains("DEFER") && d21.contains("T001"),
        "decision-021 missing T001 DEFER"
    );
    let d22 = read_lf("research/decisions/decision-022-v2-4-adaptive-context-intelligence.md");
    for tok in [
        "ALREADY_SUFFICIENT",
        "OPTIMIZE",
        "SIMPLIFY",
        "EXTEND",
        "MISSING",
        "DEFER",
        "NOT_APPLICABLE",
        "b3 context resolve",
        "recommended_verify_scope",
    ] {
        assert!(d22.contains(tok), "decision-022 missing '{tok}'");
    }
    let roadmap = read_lf("docs/roadmap.md");
    assert!(
        roadmap.contains("Adaptive Execution & Context Intelligence")
            && roadmap.contains("decision-021")
            && roadmap.contains("decision-022"),
        "docs/roadmap.md missing v2.4 reconciliation tokens"
    );
    let eval_doc = read_lf("research/validation/v2-4-adaptive-context-eval.md");
    for tok in [
        "CLI_VERIFIED",
        "FIXTURE_VERIFIED",
        "UNSUPPORTED_BY_HOST",
        "NOT_VERIFIED",
        "UNKNOWN",
    ] {
        assert!(
            eval_doc.contains(tok),
            "v2-4-adaptive-context-eval.md missing '{tok}'"
        );
    }

    // 3. Canonical routing, context-engineering, and static-analysis contracts carry v2.4 invariants.
    let cr = read_lf("workflows/references/context-routing.md");
    for tok in [
        "5-Tier Live-First",
        "b3 context resolve",
        "local_instructions",
        "suggested_skills",
        "not** security permissions",
        "path:line",
        "symbol identity",
        "re-exports",
        "callers/tests",
        "reject unrelated namesakes",
        "unresolved matches",
        "Unavailable tool != zero refs",
    ] {
        assert!(cr.contains(tok), "context-routing.md missing '{tok}'");
    }
    let sa = read_lf("workflows/references/static-analysis.md");
    assert!(
        sa.contains("recommended_verify_scope") && sa.contains("--reuse-from auto|<csv>"),
        "static-analysis.md missing v2.4 adaptive verification tokens"
    );

    // 4. Static always-on context stays <= 13779 B (reconciled v2.3.2 baseline) with 0 warnings.
    let (mc, mout, merr) = run_b3(&[
        "context",
        "measure",
        "--repo-root",
        root.to_str().unwrap(),
        "--strict",
    ]);
    assert_eq!(mc, 0, "b3 context measure --strict failed:\n{mout}\n{merr}");
    let always_on = mout
        .lines()
        .find(|l| l.starts_with("always_on_total"))
        .and_then(|l| l.split(':').nth(1))
        .and_then(|rhs| rhs.split_whitespace().next())
        .and_then(|n| n.parse::<usize>().ok())
        .expect("parse always_on_total");
    assert!(
        always_on <= 13_779,
        "v2.4 always_on_total ({always_on} B) must not regress above reconciled v2.3.2 baseline (13779 B)"
    );

    // 5. Live CLI smoke test for 0-Git `b3 context resolve` on this repository.
    let (rc, rout, rerr) = run_b3(&[
        "context",
        "resolve",
        "--repo-root",
        root.to_str().unwrap(),
        "--paths",
        "src/context.rs",
        "--format",
        "compact",
    ]);
    assert_eq!(rc, 0, "b3 context resolve smoke failed:\n{rout}\n{rerr}");
    assert!(
        rout.contains("CONTEXT_OK: root_instructions=AGENTS.md\n"),
        "thin @AGENTS.md bridge CLAUDE.md must deduplicate cleanly: {rout}"
    );
    assert!(rout.contains("suggested_skills=none"), "{rout}");

    // 6. Fitness check (A001): every advisory skill name emitted by `src/context.rs` exists in canonical `skills/`.
    let mut canonical_skills = BTreeSet::new();
    let mut skill_mds = Vec::new();
    collect_skill_md_files(&root.join("skills"), &mut skill_mds);
    for p in skill_mds {
        if let Some(name) = p
            .parent()
            .and_then(|d| d.file_name())
            .and_then(|n| n.to_str())
        {
            canonical_skills.insert(name.to_string());
        }
    }
    for hinted in [
        "react-components",
        "typescript-contracts",
        "dotnet-backend",
        "database-engineering",
        "threejs",
        "api-design",
        "api-security",
        "accessibility",
    ] {
        assert!(
            canonical_skills.contains(hinted),
            "src/context.rs skill hint '{hinted}' has no matching canonical skills/*/{hinted}/SKILL.md"
        );
    }
}

#[test]
fn v2_4_5_review_intelligence_and_convergence_contracts() {
    let root = common::repo_root();
    let read_lf = |rel: &str| {
        fs::read_to_string(root.join(rel))
            .unwrap_or_else(|e| panic!("read {rel}: {e}"))
            .replace("\r\n", "\n")
    };

    // 1. Canonical convergence & review-intelligence protocol anchors exist cleanly on-demand.
    let conv = read_lf("review-loop/convergence.md");
    for tok in [
        "Immutable initial snapshot (`S0`)",
        "**Origin**",
        "**Discovery**",
        "**Relationship**",
        "**Evidence**",
        "root cause",
        "Single dispatch owner",
        "Cross-stage reuse",
        "`off`",
        "`auto`",
        "`required`",
    ] {
        assert!(conv.contains(tok), "convergence.md missing '{tok}'");
    }

    // 2. Always-on context must contain zero bugbot prose or instructions (<= 13779 B).
    let agents_md = read_lf("AGENTS.md");
    assert!(
        !agents_md.to_ascii_lowercase().contains("bugbot"),
        "AGENTS.md must not leak optional bugbot prose into always-on context"
    );
    for entry in fs::read_dir(root.join("rules")).expect("read rules") {
        let p = entry.expect("entry").path();
        if p.extension().and_then(|e| e.to_str()) == Some("md") {
            let txt = fs::read_to_string(&p).expect("read rule");
            assert!(
                !txt.to_ascii_lowercase().contains("bugbot"),
                "{} must not leak optional bugbot prose into always-on context",
                p.display()
            );
        }
    }
    let mut skill_mds = Vec::new();
    collect_skill_md_files(&root.join("skills"), &mut skill_mds);
    collect_skill_md_files(&root.join("adapters/command-skills"), &mut skill_mds);
    for p in skill_mds {
        let txt = fs::read_to_string(&p).expect("read SKILL.md");
        let fm = txt
            .split("---")
            .nth(1)
            .unwrap_or_else(|| panic!("missing YAML frontmatter in {}", p.display()));
        assert!(
            !fm.to_ascii_lowercase().contains("bugbot"),
            "{} frontmatter must not contain bugbot keywords",
            p.display()
        );
    }

    // 3. Config example, docs, and Cursor adapter migration/acceptance guidance match v2.4.5 contracts.
    let cfg_ex = read_lf("config/config.example.toml");
    assert!(
        cfg_ex.contains("bugbot = \"off\""),
        "config.example.toml missing default bugbot = \"off\""
    );
    let cfg_doc = read_lf("docs/configuration.md");
    assert!(
        cfg_doc.contains("`review.bugbot`")
            && cfg_doc.contains("`\"off\"`")
            && cfg_doc.contains("`\"auto\"`")
            && cfg_doc.contains("`\"required\"`"),
        "docs/configuration.md missing review.bugbot documentation"
    );
    let cursor_doc = read_lf("adapters/cursor/README.md");
    assert!(
        !cursor_doc
            .to_ascii_lowercase()
            .contains("when a b3 review ledger exists"),
        "adapters/cursor/README.md must never suppress standalone Bugbot merely because a ledger exists"
    );
    for tok in [
        "Prevent double dispatch",
        "Minimal Live Cursor Acceptance Procedure",
        "NOT_VERIFIED",
        "git hook",
        "NEW",
        "IN_FLIGHT",
        "REUSED",
        "BUDGET_EXHAUSTED",
        "review.bugbot",
        "alwaysApply: true",
    ] {
        assert!(
            cursor_doc
                .to_ascii_lowercase()
                .contains(&tok.to_ascii_lowercase()),
            "adapters/cursor/README.md missing '{tok}'"
        );
    }
}

/// Local release policy separates live IDE and conditional macOS evidence;
/// mandatory native, verification and exact-candidate release checks remain independent.
#[test]
fn v297_live_ide_optional_release_policy_preserves_mandatory_gates() {
    let root = repo_root();
    let read = |path: &str| {
        normalize_lf(&fs::read_to_string(root.join(path)).expect("read release-policy contract"))
    };
    let roadmap = read("docs/roadmap.md");
    let section = roadmap
        .split_once("##### Release validation policy\n")
        .expect("canonical release validation policy")
        .1
        .split_once("\n### Proposed follow-up milestones")
        .expect("bounded policy section")
        .0;
    for clause in [
        "Starting with v2.9.7, representative live IDE workflow validation for Cursor, Codex, Claude Code and Antigravity is OPTIONAL.",
        "DEFERRED_BY_OWNER / NOT_VERIFIED",
        "Missing optional live IDE evidence alone does not block release readiness and must not be reported as PASS.",
        "making it mandatory again requires explicit owner approval.",
        "Windows and Linux native validation are always mandatory.",
        "macOS native validation is conditional for local release readiness",
        "Any mandatory trigger takes precedence; investigate material uncertainty and keep readiness blocked until resolved.",
        "When no trigger applies, record NOT_VERIFIED, false and DEFERRED_WITH_RATIONALE with the source-backed decision; this is not a native PASS.",
        "Cross-compilation, Windows/Linux results, inspection or a skipped suite cannot establish native macOS PASS.",
        "Preserve MSRV, packaging, installation, upgrade and rollback, and exact-candidate evidence.",
        "A local decision does not weaken the configured hosted CI/release contract, including its macOS matrix and required release assets.",
        "Native adapter tests, installation and configuration correctness, skill/command/rule contracts, filesystem discovery and mapping, host-neutral compatibility, deterministic regressions, verification, independent review, security and authorization gates remain required.",
        "Hosted GitHub Actions remain DEFERRED_BY_OWNER and their deferral is not a platform waiver.",
    ] {
        assert!(
            section.contains(clause),
            "required release policy clause: {clause}"
        );
    }
    for old in [
        "Complete representative product-repo workflows across the supported hosts;",
        "required regression, platform and live workflow checks",
        "platform checks, and real workflow validation in normal development",
    ] {
        assert!(
            !roadmap.contains(old),
            "contradictory live IDE requirement: {old}"
        );
    }
    for (path, link, clause) in [
        (
            "docs/evaluation.md",
            "roadmap.md#release-validation-policy",
            "Windows/Linux native and applicable macOS platform validation and native adapter validation remain mandatory",
        ),
        (
            "docs/system-lifecycle.md",
            "roadmap.md#release-validation-policy",
            "does not waive required platform validation (Windows/Linux mandatory, macOS conditional under that policy)",
        ),
        (
            "docs/ci-architecture.md",
            "roadmap.md#release-validation-policy",
            "Windows and Linux native validation, MSRV and exact-candidate release gates remain mandatory",
        ),
        (
            "docs/ship-and-review-guide.md",
            "roadmap.md#release-validation-policy",
            "not a waiver of mandatory native, platform or independent review gates",
        ),
        (
            "adapters/README.md",
            "../docs/roadmap.md#release-validation-policy",
            "Windows/Linux native validation and applicable macOS platform validation remain mandatory",
        ),
        (
            "CHANGELOG.md",
            "docs/roadmap.md#release-validation-policy",
            "Unresolved applicability blocks readiness; deferred, unexecuted evidence is NOT_VERIFIED, not PASS.",
        ),
        (
            "research/validation/v2-9-7-field-results.md",
            "../../docs/roadmap.md#release-validation-policy",
            "Historical T011 policy:",
        ),
        (
            "research/validation/v2-9-7-integrated-audit.md",
            "../../docs/roadmap.md#release-validation-policy",
            "Historical T010 policy:",
        ),
    ] {
        let doc = read(path);
        assert!(doc.contains(link), "{path}: missing canonical policy link");
        assert!(doc.contains(clause), "{path}: policy boundary missing");
    }
    let evaluation = read("docs/evaluation.md");
    assert!(
        !evaluation.contains(
            "Continue to run regression tests, static context checks and real workflow validation"
        ),
        "evaluation reintroduces mandatory live IDE checks"
    );
    let checklist = read("research/validation/v2-9-7-release-readiness.md");
    let platform_row = checklist
        .lines()
        .find(|line| line.starts_with("| macOS native source/platform (conditional"))
        .expect("separate conditional macOS validation row");
    for clause in [
        "If required, exact native macOS execution is mandatory; missing evidence blocks.",
        "Material uncertainty blocks.",
        "MACOS_REQUIRED=false",
        "MACOS_NATIVE=NOT_VERIFIED",
        "MACOS_DISPOSITION=DEFERRED_WITH_RATIONALE",
        "source-backed rationale",
    ] {
        assert!(
            platform_row.contains(clause),
            "T013 platform row missing: {clause}"
        );
    }
    let live_row = checklist
        .lines()
        .find(|line| line.starts_with("| Optional live IDE workflows |"))
        .expect("separate optional live IDE validation row");
    assert!(
        live_row.contains("OPTIONAL / DEFERRED_BY_OWNER / NOT_VERIFIED")
            && live_row.contains("missing live workflow evidence alone does not block readiness.")
            && live_row.contains("No live workflows in this campaign."),
        "optional T013 live IDE evidence must not block readiness or be run"
    );
    let plan = read("research/validation/v2-9-7-master-plan.md");
    let policy_amendment = plan
        .lines()
        .find(|line| {
            line.trim_start()
                .starts_with("- AC6 (owner-authorized release policy effective v2.9.7):")
        })
        .expect("master plan v9 policy amendment");
    assert!(
        policy_amendment.contains("OPTIONAL / DEFERRED_BY_OWNER / NOT_VERIFIED")
            && policy_amendment.contains("This supersedes only the historical T011 AC2 live-host release prerequisite, not its results or native platform obligations.")
            && policy_amendment.contains("mandatory platform validation, including macOS"),
        "AC6 must explicitly supersede historical T011 live-host prerequisite only"
    );
    // The current version-specific exception does not rewrite the preceding
    // canonical conditional-policy row or AC6's historical live-host rule.
    for clause in [
        "For v2.9.7 only",
        "defers actual execution without claiming PASS",
        "waiving stronger publication requirements",
        "not an active local owner-readiness blocker",
    ] {
        assert!(
            platform_row.contains(clause),
            "T013 version-scoped owner exception missing: {clause}"
        );
    }
    let v17_amendment = plan
        .lines()
        .find(|line| {
            line.trim_start()
                .starts_with("- AC12 (owner v17 amendment superseding v16):")
        })
        .expect("current T013 policy amendment");
    for clause in [
        "Windows/Linux mandatory",
        "Reassess macOS platform trigger, material filesystem applicability and stronger contracts",
        "actual macOS execution v2.9.7 only DEFERRED_BY_OWNER/NOT_VERIFIED",
        "not local owner-readiness blocker",
        "no future policy or independently enforced publication waiver",
        "Keep static macOS CI",
        "representative live IDE optional/DEFERRED_BY_OWNER/NOT_VERIFIED",
        "hosted Actions deferred",
        "maintain Draft even if technically ready",
    ] {
        assert!(
            v17_amendment.contains(clause),
            "v17 amendment missing: {clause}"
        );
    }
}

/// Parse only the canonical policy table. This is a test of documented decisions,
/// not a runtime release classifier or evidence that a platform executed.
fn v297_platform_policy_rows(roadmap: &str) -> Result<BTreeMap<&str, (&str, &str)>, String> {
    let section = roadmap
        .split_once("##### Release validation policy\n")
        .and_then(|(_, tail)| tail.split_once("\n### Proposed follow-up milestones"))
        .map(|(section, _)| section)
        .ok_or("missing canonical release validation policy")?;
    let table = section
        .split_once(
            "| Local release policy case | Applicability | Missing evidence disposition |\n",
        )
        .map(|(_, tail)| tail)
        .ok_or("missing local platform decision table")?;
    let mut lines = table.lines();
    if lines.next() != Some("| --- | --- | --- |") {
        return Err("invalid decision table header".into());
    }
    let mut rows = BTreeMap::new();
    for row in lines.take_while(|line| line.starts_with('|')) {
        let cells: Vec<_> = row.trim_matches('|').split('|').map(str::trim).collect();
        if cells.len() != 3 || rows.insert(cells[0], (cells[1], cells[2])).is_some() {
            return Err(format!("malformed or duplicate platform policy row: {row}"));
        }
        // NOT_REQUIRED is not PASS. Unresolved applicability cannot be waived.
        if !matches!(
            (cells[1], cells[2]),
            ("REQUIRED" | "UNRESOLVED", "BLOCK")
                | ("NOT_REQUIRED", "DEFERRED_WITH_RATIONALE / NOT_VERIFIED")
                | ("NOT_REQUIRED", "DEFERRED_BY_OWNER / NOT_VERIFIED")
        ) {
            return Err(format!("invalid platform evidence disposition: {row}"));
        }
    }
    if rows.len() != 14 {
        return Err(format!(
            "expected all 14 platform policy rows, got {}",
            rows.len()
        ));
    }
    Ok(rows)
}

/// Sixteen owner-requested cases plus additional contract/precedence witnesses.
/// The mapping is from independently selected source/distribution conditions
/// to the canonical table, not a filename/keyword classifier. A clear result
/// means only no platform-evidence blocker in the synthetic case, never release
/// readiness or native execution.
fn v297_check_platform_policy_matrix(roadmap: &str) -> Result<usize, String> {
    let rows = v297_platform_policy_rows(roadmap)?;
    const NO_MAC: &str = "No macOS trigger, with source-backed rationale";
    const REQUIRED: (&str, &str) = ("REQUIRED", "BLOCK");
    const UNCERTAIN: (&str, &str) = ("UNRESOLVED", "BLOCK");
    const DEFERRED: (&str, &str) = ("NOT_REQUIRED", "DEFERRED_WITH_RATIONALE / NOT_VERIFIED");
    const IDE_DEFERRED: (&str, &str) = ("NOT_REQUIRED", "DEFERRED_BY_OWNER / NOT_VERIFIED");
    let get = |key: &str| {
        rows.get(key)
            .copied()
            .ok_or_else(|| format!("missing expected platform policy row: {key}"))
    };
    if get("Windows native")? != REQUIRED || get("Linux native")? != REQUIRED {
        return Err("Windows and Linux native checks must remain mandatory".into());
    }
    if get("Optional representative live IDE workflows")? != IDE_DEFERRED {
        return Err("optional live IDE missing evidence must be deferred, not PASS".into());
    }
    // name, macOS applicability condition, Windows/Linux/macOS/IDE evidence
    // present, expected macOS missing-evidence policy, expected platform block
    let cases = [
        (
            "Windows-only prebuilt, portable source",
            NO_MAC,
            [true, true, false, false],
            DEFERRED,
            false,
        ),
        (
            "Linux source build, portable source",
            NO_MAC,
            [true, true, false, false],
            DEFERRED,
            false,
        ),
        (
            "macOS binary/package",
            "macOS prebuilt binary or platform-specific package",
            [true, true, false, false],
            REQUIRED,
            true,
        ),
        (
            "macOS-specific source",
            "macOS-specific runtime or filesystem behavior change",
            [true, true, false, false],
            REQUIRED,
            true,
        ),
        (
            "shared platform-sensitive filesystem change",
            "Material platform-dependent behavior not established by Windows/Linux evidence",
            [true, true, false, false],
            REQUIRED,
            true,
        ),
        (
            "material case sensitivity change",
            "Material macOS case-sensitivity change",
            [true, true, false, false],
            REQUIRED,
            true,
        ),
        (
            "macOS-specific installation change",
            "macOS-specific installation, rollback or adapter integration change",
            [true, true, false, false],
            REQUIRED,
            true,
        ),
        (
            "confirmed macOS regression",
            "Confirmed macOS regression",
            [true, true, false, false],
            REQUIRED,
            true,
        ),
        (
            "documentation-only, no other trigger",
            NO_MAC,
            [true, true, false, false],
            DEFERRED,
            false,
        ),
        (
            "test-only fixture, no other trigger",
            NO_MAC,
            [true, true, false, false],
            DEFERRED,
            false,
        ),
        (
            "missing Windows native",
            NO_MAC,
            [false, true, false, true],
            DEFERRED,
            true,
        ),
        (
            "missing Linux native",
            NO_MAC,
            [true, false, false, true],
            DEFERRED,
            true,
        ),
        (
            "missing optional IDE",
            NO_MAC,
            [true, true, true, false],
            DEFERRED,
            false,
        ),
        (
            "missing required macOS, live IDE evidence cannot substitute",
            "macOS prebuilt binary or platform-specific package",
            [true, true, false, true],
            REQUIRED,
            true,
        ),
        (
            "unknown macOS applicability even with native evidence",
            "Material macOS applicability uncertain",
            [true, true, true, true],
            UNCERTAIN,
            true,
        ),
        (
            "claims/assets contradictory even with native evidence",
            "Contradictory platform claims and release assets",
            [true, true, true, true],
            UNCERTAIN,
            true,
        ),
        (
            "macOS-specific executable resolution, permission or path change",
            "macOS-specific executable resolution, permissions or path handling change",
            [true, true, false, false],
            REQUIRED,
            true,
        ),
        (
            "stronger hosted or other applicable release contract",
            "Stronger applicable release contract",
            [true, true, false, false],
            REQUIRED,
            true,
        ),
        (
            "required macOS with actual native evidence, optional IDE missing",
            "macOS-specific runtime or filesystem behavior change",
            [true, true, true, false],
            REQUIRED,
            false,
        ),
    ];
    for (name, condition, evidence, expected, blocked) in cases {
        let actual = get(condition)?;
        if actual != expected {
            return Err(format!(
                "{name}: incorrect macOS applicability/disposition: {actual:?}"
            ));
        }
        let actual_block = [
            get("Windows native")?,
            get("Linux native")?,
            actual,
            get("Optional representative live IDE workflows")?,
        ]
        .iter()
        .zip(evidence)
        .any(|(&(applicability, disposition), observed)| {
            applicability == "UNRESOLVED" || (!observed && disposition == "BLOCK")
        });
        if actual_block != blocked {
            return Err(format!(
                "{name}: incorrect platform evidence blocking: {actual_block}"
            ));
        }
    }
    Ok(cases.len())
}

#[test]
fn v297_platform_aware_release_policy_decision_matrix() {
    let roadmap = normalize_lf(
        &fs::read_to_string(repo_root().join("docs/roadmap.md")).expect("read release policy"),
    );
    let cases = v297_check_platform_policy_matrix(&roadmap).expect("platform decision matrix");
    assert_eq!(
        cases, 19,
        "16 required scenarios and 3 additional witnesses"
    );
    eprintln!("T023 platform policy: {cases}/19 deterministic decision scenarios");
}

#[test]
fn v297_platform_aware_release_policy_negative_controls() {
    let roadmap = normalize_lf(
        &fs::read_to_string(repo_root().join("docs/roadmap.md")).expect("read release policy"),
    );
    assert_eq!(v297_check_platform_policy_matrix(&roadmap), Ok(19));
    let mutations = [
        ("Windows native | REQUIRED | BLOCK", "Windows native | NOT_REQUIRED | DEFERRED_WITH_RATIONALE / NOT_VERIFIED"),
        ("Linux native | REQUIRED | BLOCK", "Linux native | NOT_REQUIRED | DEFERRED_WITH_RATIONALE / NOT_VERIFIED"),
        ("macOS prebuilt binary or platform-specific package | REQUIRED | BLOCK", "macOS prebuilt binary or platform-specific package | NOT_REQUIRED | DEFERRED_WITH_RATIONALE / NOT_VERIFIED"),
        ("Material macOS applicability uncertain | UNRESOLVED | BLOCK", "Material macOS applicability uncertain | NOT_REQUIRED | DEFERRED_WITH_RATIONALE / NOT_VERIFIED"),
        ("Optional representative live IDE workflows | NOT_REQUIRED | DEFERRED_BY_OWNER / NOT_VERIFIED", "Optional representative live IDE workflows | REQUIRED | BLOCK"),
        ("No macOS trigger, with source-backed rationale | NOT_REQUIRED | DEFERRED_WITH_RATIONALE / NOT_VERIFIED", "No macOS trigger, with source-backed rationale | NOT_REQUIRED | PASS"),
        ("| Material macOS case-sensitivity change | REQUIRED | BLOCK |\n", ""),
        ("| Windows native | REQUIRED | BLOCK |\n", "| Windows native | REQUIRED | BLOCK |\n| Windows native | REQUIRED | BLOCK |\n"),
        ("Contradictory platform claims and release assets | UNRESOLVED | BLOCK", "Contradictory platform claims and release assets | NOT_REQUIRED | DEFERRED_WITH_RATIONALE / NOT_VERIFIED"),
        ("Stronger applicable release contract | REQUIRED | BLOCK", "Stronger applicable release contract | NOT_REQUIRED | DEFERRED_WITH_RATIONALE / NOT_VERIFIED"),
    ];
    for (old, new) in mutations {
        assert!(roadmap.contains(old), "mutation target missing: {old}");
        let changed = roadmap.replacen(old, new, 1);
        assert_ne!(roadmap, changed);
        assert!(
            v297_check_platform_policy_matrix(&changed).is_err(),
            "invalid policy accepted: {new}"
        );
    }
    assert_eq!(v297_check_platform_policy_matrix(&roadmap), Ok(19));
    eprintln!("T023 platform policy: 10/10 in-memory negative mutations rejected; original 19/19");
}

#[test]
fn v251_f03_release_pipeline_sha_pinning_and_preflight_proof_contracts() {
    let root = repo_root();
    // 1. All GitHub Actions in ci.yml and release.yml must be pinned to 40-char immutable commit SHAs.
    for wf in [".github/workflows/ci.yml", ".github/workflows/release.yml"] {
        let raw = normalize_lf(&fs::read_to_string(root.join(wf)).expect("read workflow"));
        let mut uses_count = 0usize;
        for line in raw.lines() {
            let t = line.trim();
            if let Some(rest) = t
                .strip_prefix("- uses:")
                .or_else(|| t.strip_prefix("uses:"))
            {
                uses_count += 1;
                let spec = rest.trim().split('#').next().unwrap_or("").trim();
                let (_, rev) = spec
                    .split_once('@')
                    .unwrap_or_else(|| panic!("{wf}: unpinned uses line '{t}'"));
                assert!(
                    rev.len() == 40 && rev.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')),
                    "{wf}: action '{spec}' must be pinned to a 40-char lowercase hex SHA"
                );
            }
        }
        assert!(uses_count >= 4, "{wf}: expected pinned actions");
    }

    // 2. release.yml must gate publish on exact-SHA verify-release + package.
    let rel_yml = normalize_lf(
        &fs::read_to_string(root.join(".github/workflows/release.yml")).expect("read release.yml"),
    );
    for req in [
        "verify-release:",
        "verify-release-matrix:",
        "needs: verify-version",
        "EXACT_SHA: ${{ github.sha }}",
        "needs: [verify-release, package]",
        "cargo fmt --all -- --check",
        "cargo clippy --locked --all-targets -- -D warnings",
        "b3 context measure --strict",
        "cargo test --locked",
        "macos-latest",
        "windows-latest",
        "1.75.0",
    ] {
        assert!(
            rel_yml.contains(req),
            "release.yml missing F03/IA-05 release-integrity guard '{req}'"
        );
    }

    let ci_yml = normalize_lf(
        &fs::read_to_string(root.join(".github/workflows/ci.yml")).expect("read ci.yml"),
    );
    for req in [
        "msrv:",
        "toolchain: \"1.75.0\"",
        "cargo check --locked --all-targets",
        "cargo test --locked --lib",
        "needs: [fast-gate, msrv, verify]",
        "timeout-minutes: 25",
    ] {
        assert!(
            ci_yml.contains(req),
            "ci.yml missing IA-06/IA-25 MSRV or CI-hardening guard '{req}'"
        );
    }

    // 3. Local ci-preflight script rejects missing or stale/mismatched SHA release proofs and
    //    disallows combining fast mode with release proof emission.
    let tmp = common::TempDirGuard::new("v251-f03-proof");
    let stale_proof = tmp.path.join("stale.proof");
    fs::write(
        &stale_proof,
        "schema=b3-release-proof-v1\nhead_sha=0000000000000000000000000000000000000000\nversion=0.0.0\ndirty=false\nfmt=PASS\nclippy=PASS\ncontext_strict=PASS\ncargo_test=PASS\n",
    )
    .unwrap();
    #[cfg(windows)]
    {
        let script = root.join("scripts/ci-preflight.ps1");
        let out_stale = std::process::Command::new("powershell")
            .args([
                "-NoProfile",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
                script.to_str().unwrap(),
                "-VerifyReleaseProof",
                stale_proof.to_str().unwrap(),
            ])
            .output()
            .expect("run ci-preflight.ps1 -VerifyReleaseProof");
        assert!(
            !out_stale.status.success(),
            "stale proof must be rejected: stdout={} stderr={}",
            String::from_utf8_lossy(&out_stale.stdout),
            String::from_utf8_lossy(&out_stale.stderr)
        );
        let out_fast = std::process::Command::new("powershell")
            .args([
                "-NoProfile",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
                script.to_str().unwrap(),
                "-Fast",
                "-ReleaseProof",
                stale_proof.to_str().unwrap(),
            ])
            .output()
            .expect("run ci-preflight.ps1 -Fast -ReleaseProof");
        assert!(
            !out_fast.status.success(),
            "-Fast + -ReleaseProof must be rejected"
        );
    }
    #[cfg(not(windows))]
    {
        let script = root.join("scripts/ci-preflight.sh");
        let out_stale = std::process::Command::new("bash")
            .args([
                script.to_str().unwrap(),
                "--verify-release-proof",
                stale_proof.to_str().unwrap(),
            ])
            .output()
            .expect("run ci-preflight.sh --verify-release-proof");
        assert!(!out_stale.status.success(), "stale proof must be rejected");
        let out_fast = std::process::Command::new("bash")
            .args([
                script.to_str().unwrap(),
                "--fast",
                "--release-proof",
                stale_proof.to_str().unwrap(),
            ])
            .output()
            .expect("run ci-preflight.sh --fast --release-proof");
        assert!(
            !out_fast.status.success(),
            "--fast + --release-proof must be rejected"
        );
    }
}

#[test]
fn v251_f01_release_ci_check_fail_closed_and_event_semantics() {
    let root = repo_root();
    let rel_yml = normalize_lf(
        &fs::read_to_string(root.join(".github/workflows/release.yml")).expect("read release.yml"),
    );
    // Extract the exact bash `run: |` body of `Check existing passing CI run for exact release SHA`.
    let marker = "- name: Check existing passing CI run for exact release SHA";
    let start_idx = rel_yml
        .find(marker)
        .expect("missing ci_check step in release.yml");
    let after_marker = &rel_yml[start_idx..];
    let run_idx = after_marker.find("run: |\n").expect("missing run: |");
    let body_raw = &after_marker[run_idx + "run: |\n".len()..];
    let mut script_lines = Vec::new();
    for line in body_raw.lines() {
        if let Some(stripped) = line.strip_prefix("          ") {
            script_lines.push(stripped);
        } else if line.trim().is_empty() {
            script_lines.push("");
        } else {
            break;
        }
    }
    let step_script = script_lines.join("\n");
    assert!(
        step_script.contains("gh api") && step_script.contains("ci_verified="),
        "extracted script unexpected:\n{step_script}"
    );

    let bash_bin = if cfg!(windows) {
        let git_bash = std::path::PathBuf::from(r"C:\Program Files\Git\bin\bash.exe");
        assert!(
            git_bash.is_file(),
            "Git Bash required for Windows release.yml behavioral test"
        );
        git_bash
    } else {
        std::path::PathBuf::from("bash")
    };

    let tmp = common::TempDirGuard::new("v251-f01-ci-check");
    let script_file = tmp.path.join("ci_check.sh");
    fs::write(&script_file, format!("{step_script}\n")).unwrap();
    let mock_bin = tmp.path.join("mock-bin");
    fs::create_dir_all(&mock_bin).unwrap();
    // Portable mock `gh` shell script executed by Git Bash / POSIX bash.
    let mock_gh = mock_bin.join("gh");
    fs::write(
        &mock_gh,
        "#!/usr/bin/env bash\ncat \"$MOCK_GH_BODY\"\nexit \"$MOCK_GH_EXIT\"\n",
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&mock_gh, fs::Permissions::from_mode(0o755)).unwrap();
    }

    let exact_sha = "1111111111111111111111111111111111111111";
    let other_sha = "2222222222222222222222222222222222222222";
    let cases: &[(&str, &str, &str, &str)] = &[
        (
            "http_403_fail_closed",
            "1",
            r#"{"message":"Resource not accessible by integration","status":"403"}"#,
            "ci_verified=false",
        ),
        (
            "http_404_fail_closed",
            "1",
            r#"{"message":"Not Found","status":"404"}"#,
            "ci_verified=false",
        ),
        (
            "http_503_fail_closed",
            "1",
            r#"{"message":"Service Unavailable","status":"503"}"#,
            "ci_verified=false",
        ),
        (
            "empty_workflow_runs",
            "0",
            r#"{"total_count":0,"workflow_runs":[]}"#,
            "ci_verified=false",
        ),
        (
            "malformed_json",
            "0",
            "{malformed-json",
            "ci_verified=false",
        ),
        (
            "missing_workflow_runs_array",
            "0",
            r#"{"workflow_runs":null}"#,
            "ci_verified=false",
        ),
        (
            "mismatched_sha",
            "0",
            &format!(
                r#"{{"workflow_runs":[{{"id":101,"head_sha":"{other_sha}","status":"completed","conclusion":"success","event":"push"}}]}}"#
            ),
            "ci_verified=false",
        ),
        (
            "wrong_event_pull_request",
            "0",
            &format!(
                r#"{{"workflow_runs":[{{"id":102,"head_sha":"{exact_sha}","status":"completed","conclusion":"success","event":"pull_request"}}]}}"#
            ),
            "ci_verified=false",
        ),
        (
            "failed_ci_conclusion",
            "0",
            &format!(
                r#"{{"workflow_runs":[{{"id":103,"head_sha":"{exact_sha}","status":"completed","conclusion":"failure","event":"push"}}]}}"#
            ),
            "ci_verified=false",
        ),
        (
            "valid_exact_sha_push",
            "0",
            &format!(
                r#"{{"workflow_runs":[{{"id":104,"head_sha":"{exact_sha}","status":"completed","conclusion":"success","event":"push"}}]}}"#
            ),
            "ci_verified=true",
        ),
        (
            "valid_exact_sha_workflow_dispatch",
            "0",
            &format!(
                r#"{{"workflow_runs":[{{"id":105,"head_sha":"{exact_sha}","status":"completed","conclusion":"success","event":"workflow_dispatch"}}]}}"#
            ),
            "ci_verified=true",
        ),
    ];

    let cur_path = std::env::var("PATH").unwrap_or_default();
    let sep = if cfg!(windows) { ";" } else { ":" };
    let test_path = format!("{}{sep}{cur_path}", mock_bin.display());

    for (name, exit_code, body, expected_out) in cases {
        let body_file = tmp.path.join(format!("{name}.json"));
        let gh_out = tmp.path.join(format!("{name}.github_output"));
        fs::write(&body_file, body).unwrap();
        fs::write(&gh_out, "").unwrap();
        let out = std::process::Command::new(&bash_bin)
            .arg(&script_file)
            .env("PATH", &test_path)
            .env("EXACT_SHA", exact_sha)
            .env("REPO", "hptbee/b3_Harness")
            .env("GITHUB_OUTPUT", &gh_out)
            .env("MOCK_GH_BODY", &body_file)
            .env("MOCK_GH_EXIT", exit_code)
            .output()
            .expect("run extracted release.yml ci_check step");
        assert!(
            out.status.success(),
            "case {name} step crashed: stdout={} stderr={}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let gh_out_body = normalize_lf(&fs::read_to_string(&gh_out).unwrap());
        assert_eq!(
            gh_out_body.trim(),
            *expected_out,
            "case {name}: expected {expected_out}, got '{gh_out_body}' (stdout={})",
            String::from_utf8_lossy(&out.stdout)
        );
    }
}

#[test]
fn v251_f04_release_proof_parsing_consistency_ps1_and_sh() {
    let root = repo_root();
    let tmp = common::TempDirGuard::new("v251-f04-proof");
    let repo = tmp.path.join("repo");
    fs::create_dir_all(&repo).unwrap();
    common::init_git_repo(&repo);
    fs::write(
        repo.join("Cargo.toml"),
        "[package]\nname = \"b3\"\nversion = \"2.5.1\"\n",
    )
    .unwrap();
    fs::write(
        repo.join("Cargo.lock"),
        "[[package]]\nname = \"b3\"\nversion = \"2.5.1\"\n",
    )
    .unwrap();
    common::git_in(&repo, &["add", "Cargo.toml", "Cargo.lock"]);
    common::git_in(&repo, &["commit", "-m", "seed"]);
    let head = common::git_in(&repo, &["rev-parse", "HEAD"]);
    let other_sha = "ffffffffffffffffffffffffffffffffffffffff";

    let valid_body = format!(
        "schema=b3-release-proof-v1\nhead_sha={head}\nversion=2.5.1\ndirty=false\nfmt=PASS\nclippy=PASS\ncontext_strict=PASS\ncargo_test=PASS\n"
    );
    let cases: Vec<(&str, String, bool)> = vec![
        ("valid_lf", valid_body.clone(), true),
        ("valid_crlf", valid_body.replace('\n', "\r\n"), true),
        (
            "duplicate_head_sha",
            format!("{valid_body}head_sha={head}\n"),
            false,
        ),
        ("duplicate_fmt", format!("{valid_body}fmt=PASS\n"), false),
        (
            "missing_dirty",
            valid_body.replace("dirty=false\n", ""),
            false,
        ),
        (
            "missing_cargo_test",
            valid_body.replace("cargo_test=PASS\n", ""),
            false,
        ),
        (
            "dirty_true",
            valid_body.replace("dirty=false", "dirty=true"),
            false,
        ),
        (
            "invalid_schema",
            valid_body.replace("b3-release-proof-v1", "b3-release-proof-v99"),
            false,
        ),
        (
            "malformed_line_no_eq",
            format!("{valid_body}garbage_line\n"),
            false,
        ),
        ("unknown_field", format!("{valid_body}extra=1\n"), false),
        (
            "malformed_sha",
            valid_body.replace(&head, "not-a-sha"),
            false,
        ),
        (
            "contradictory_cargo_test_fail",
            valid_body.replace("cargo_test=PASS", "cargo_test=FAIL"),
            false,
        ),
        ("stale_sha", valid_body.replace(&head, other_sha), false),
        (
            "mismatched_version",
            valid_body.replace("version=2.5.1", "version=2.5.0"),
            false,
        ),
        (
            "uppercase_dirty_case_parity",
            valid_body.replace("dirty=false", "dirty=FALSE"),
            false,
        ),
        (
            "lowercase_pass_case_parity",
            valid_body.replace("fmt=PASS", "fmt=pass"),
            false,
        ),
        (
            "uppercase_sha_case_parity",
            valid_body.replace(&head, &head.to_ascii_uppercase()),
            false,
        ),
    ];

    let sh_script = root.join("scripts/ci-preflight.sh");
    let bash_bin = if cfg!(windows) {
        std::path::PathBuf::from(r"C:\Program Files\Git\bin\bash.exe")
    } else {
        std::path::PathBuf::from("bash")
    };
    let ps1_script = root.join("scripts/ci-preflight.ps1");

    for (name, body, expect_ok) in &cases {
        let pf = tmp.path.join(format!("{name}.proof"));
        fs::write(&pf, body).unwrap();

        let out_sh = std::process::Command::new(&bash_bin)
            .args([
                sh_script.to_str().unwrap(),
                "--repo-root",
                repo.to_str().unwrap(),
                "--verify-release-proof",
                pf.to_str().unwrap(),
            ])
            .output()
            .expect("run ci-preflight.sh");
        assert_eq!(
            out_sh.status.success(),
            *expect_ok,
            "ci-preflight.sh case={name}: expected ok={expect_ok}, stdout={} stderr={}",
            String::from_utf8_lossy(&out_sh.stdout),
            String::from_utf8_lossy(&out_sh.stderr)
        );

        #[cfg(windows)]
        {
            let out_ps = std::process::Command::new("powershell")
                .args([
                    "-NoProfile",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-File",
                    ps1_script.to_str().unwrap(),
                    "-RepoRoot",
                    repo.to_str().unwrap(),
                    "-VerifyReleaseProof",
                    pf.to_str().unwrap(),
                ])
                .output()
                .expect("run ci-preflight.ps1");
            assert_eq!(
                out_ps.status.success(),
                *expect_ok,
                "ci-preflight.ps1 case={name}: expected ok={expect_ok}, stdout={} stderr={}",
                String::from_utf8_lossy(&out_ps.stdout),
                String::from_utf8_lossy(&out_ps.stderr)
            );
        }
        #[cfg(not(windows))]
        let _ = &ps1_script;
    }
}

#[test]
fn v251_f02_release_proof_revision_binding_and_drift_protection() {
    let root = repo_root();
    let tmp = common::TempDirGuard::new("v251-f02-bind");
    let repo = tmp.path.join("repo");
    fs::create_dir_all(&repo).unwrap();
    common::init_git_repo(&repo);
    fs::write(
        repo.join("Cargo.toml"),
        "[package]\nname = \"b3\"\nversion = \"2.5.1\"\n",
    )
    .unwrap();
    fs::write(
        repo.join("Cargo.lock"),
        "[[package]]\nname = \"b3\"\nversion = \"2.5.1\"\n",
    )
    .unwrap();
    common::git_in(&repo, &["add", "Cargo.toml", "Cargo.lock"]);
    common::git_in(&repo, &["commit", "-m", "seed"]);

    // Prepare mock cargo + fake target/release/b3 binary so preflight runs fast without compiling.
    let target_dir = tmp.path.join("mock-target");
    let rel_dir = target_dir.join("release");
    fs::create_dir_all(&rel_dir).unwrap();
    let mock_bin = tmp.path.join("mock-bin");
    fs::create_dir_all(&mock_bin).unwrap();
    let marker_file = tmp.path.join("cargo-invoked.txt");

    // On Windows, copy the real compiled b3.exe for `b3 context measure --strict`? Even simpler:
    // mock `b3` in `target/release` via a tiny script/exe, OR use mock `cargo` + mock `b3.cmd`/`b3`.
    let mock_cargo_sh = mock_bin.join("cargo");
    fs::write(
        &mock_cargo_sh,
        "#!/usr/bin/env bash\nset -e\necho \"$*\" >> \"$MOCK_MARKER\"\nif [[ \"${MOCK_MUTATE_REPO:-}\" == \"1\" && \"$1\" == \"test\" ]]; then\n  echo \"drift\" > \"$MOCK_REPO/drift.txt\"\n  git -C \"$MOCK_REPO\" add drift.txt\n  git -C \"$MOCK_REPO\" commit -m \"concurrent commit\" >/dev/null\nfi\nexit 0\n",
    )
    .unwrap();
    let mock_b3_sh = rel_dir.join(if cfg!(windows) { "b3.exe" } else { "b3" });
    #[cfg(windows)]
    {
        // Copy a tiny valid native exe (the b3 binary itself) or use real b3.exe? No, a temp repo
        // lacks AGENTS.md/rules so real `b3 context measure --strict` would fail! Instead, create
        // a valid b3 mock for bash and test ps1 with a .cmd/.exe shim or test `ci-preflight.sh`
        // (and ps1 dirty-start + non-git + verify).
        let _ = &mock_b3_sh;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::write(&mock_b3_sh, "#!/usr/bin/env bash\nexit 0\n").unwrap();
        fs::set_permissions(&mock_b3_sh, fs::Permissions::from_mode(0o755)).unwrap();
        fs::set_permissions(&mock_cargo_sh, fs::Permissions::from_mode(0o755)).unwrap();
    }

    let bash_bin = if cfg!(windows) {
        std::path::PathBuf::from(r"C:\Program Files\Git\bin\bash.exe")
    } else {
        std::path::PathBuf::from("bash")
    };
    let sh_script = root.join("scripts/ci-preflight.sh");
    let ps1_script = root.join("scripts/ci-preflight.ps1");
    let cur_path = std::env::var("PATH").unwrap_or_default();
    let sep = if cfg!(windows) { ";" } else { ":" };
    let test_path = format!("{}{sep}{cur_path}", mock_bin.display());

    // On Windows Git Bash, make `b3.exe` a bash script (Git Bash executes shebang scripts even named b3.exe).
    #[cfg(windows)]
    fs::write(&mock_b3_sh, "#!/usr/bin/env bash\nexit 0\n").unwrap();

    // 1. Dirty-start is rejected BEFORE running cargo (mock cargo never invoked).
    fs::write(repo.join("dirty.txt"), "untracked\n").unwrap();
    let dirty_proof = tmp.path.join("dirty.proof");
    let out_dirty = std::process::Command::new(&bash_bin)
        .args([
            sh_script.to_str().unwrap(),
            "--repo-root",
            repo.to_str().unwrap(),
            "--release-proof",
            dirty_proof.to_str().unwrap(),
        ])
        .env("PATH", &test_path)
        .env("CARGO_TARGET_DIR", &target_dir)
        .env("MOCK_MARKER", &marker_file)
        .env("MOCK_REPO", &repo)
        .output()
        .expect("run dirty-start");
    assert!(!out_dirty.status.success(), "dirty-start must fail");
    assert!(
        !dirty_proof.exists() && !marker_file.exists(),
        "dirty-start must abort before cargo and never emit proof"
    );
    #[cfg(windows)]
    {
        let out_ps_dirty = std::process::Command::new("powershell")
            .args([
                "-NoProfile",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
                ps1_script.to_str().unwrap(),
                "-RepoRoot",
                repo.to_str().unwrap(),
                "-ReleaseProof",
                dirty_proof.to_str().unwrap(),
            ])
            .output()
            .expect("ps1 dirty-start");
        assert!(
            !out_ps_dirty.status.success(),
            "ps1 dirty-start must fail before verification"
        );
        assert!(!dirty_proof.exists());
    }
    fs::remove_file(repo.join("dirty.txt")).unwrap();

    // 2. Non-git directory (failed git command) fails closed and never emits proof.
    let non_git = tmp.path.join("non-git");
    fs::create_dir_all(&non_git).unwrap();
    let ng_proof = tmp.path.join("nongit.proof");
    let out_ng = std::process::Command::new(&bash_bin)
        .args([
            sh_script.to_str().unwrap(),
            "--repo-root",
            non_git.to_str().unwrap(),
            "--release-proof",
            ng_proof.to_str().unwrap(),
        ])
        .env("PATH", &test_path)
        .output()
        .expect("run non-git");
    assert!(!out_ng.status.success(), "non-git must fail");
    assert!(!ng_proof.exists());

    // 3. Valid unchanged clean execution with a RELATIVE proof path resolves against caller CWD,
    //    survives isolated worktree cleanup, and passes relative --verify-release-proof.
    let caller_dir = tmp.path.join("caller-cwd");
    fs::create_dir_all(&caller_dir).unwrap();
    let rel_proof_arg = "sub/ok.proof";
    let ok_proof = caller_dir.join("sub/ok.proof");
    let out_ok = std::process::Command::new(&bash_bin)
        .current_dir(&caller_dir)
        .args([
            sh_script.to_str().unwrap(),
            "--repo-root",
            repo.to_str().unwrap(),
            "--release-proof",
            rel_proof_arg,
        ])
        .env("PATH", &test_path)
        .env("CARGO_TARGET_DIR", &target_dir)
        .env("MOCK_MARKER", &marker_file)
        .env("MOCK_REPO", &repo)
        .output()
        .expect("run valid clean preflight");
    assert!(
        out_ok.status.success(),
        "valid clean preflight failed: stdout={} stderr={}",
        String::from_utf8_lossy(&out_ok.stdout),
        String::from_utf8_lossy(&out_ok.stderr)
    );
    assert!(
        ok_proof.is_file(),
        "expected relative ok.proof written under caller CWD and preserved after worktree cleanup"
    );
    let out_ver = std::process::Command::new(&bash_bin)
        .current_dir(&caller_dir)
        .args([
            sh_script.to_str().unwrap(),
            "--repo-root",
            repo.to_str().unwrap(),
            "--verify-release-proof",
            rel_proof_arg,
        ])
        .output()
        .expect("verify ok.proof");
    assert!(
        out_ver.status.success(),
        "verify ok.proof failed: stdout={} stderr={}",
        String::from_utf8_lossy(&out_ver.stdout),
        String::from_utf8_lossy(&out_ver.stderr)
    );

    // 4. Concurrent revision change during verification fails RELEASE_PROOF_DRIFT and never writes proof.
    let drift_proof = tmp.path.join("drift.proof");
    let out_drift = std::process::Command::new(&bash_bin)
        .args([
            sh_script.to_str().unwrap(),
            "--repo-root",
            repo.to_str().unwrap(),
            "--release-proof",
            drift_proof.to_str().unwrap(),
        ])
        .env("PATH", &test_path)
        .env("CARGO_TARGET_DIR", &target_dir)
        .env("MOCK_MARKER", &marker_file)
        .env("MOCK_REPO", &repo)
        .env("MOCK_MUTATE_REPO", "1")
        .output()
        .expect("run drift preflight");
    assert!(
        !out_drift.status.success(),
        "concurrent revision change must fail: stdout={} stderr={}",
        String::from_utf8_lossy(&out_drift.stdout),
        String::from_utf8_lossy(&out_drift.stderr)
    );
    assert!(
        String::from_utf8_lossy(&out_drift.stderr).contains("RELEASE_PROOF_DRIFT"),
        "expected RELEASE_PROOF_DRIFT: {}",
        String::from_utf8_lossy(&out_drift.stderr)
    );
    assert!(
        !drift_proof.exists(),
        "drifted verification must never emit proof"
    );
    #[cfg(not(windows))]
    let _ = &ps1_script;
}

#[test]
fn v251_f07_release_proof_detects_untracked_when_show_untracked_files_no() {
    let root = repo_root();
    let tmp = common::TempDirGuard::new("v251-f07-untracked");
    let repo = tmp.path.join("repo");
    fs::create_dir_all(&repo).unwrap();
    common::init_git_repo(&repo);
    fs::write(
        repo.join("Cargo.toml"),
        "[package]\nname = \"b3\"\nversion = \"2.5.1\"\n",
    )
    .unwrap();
    fs::write(
        repo.join("Cargo.lock"),
        "[[package]]\nname = \"b3\"\nversion = \"2.5.1\"\n",
    )
    .unwrap();
    common::git_in(&repo, &["add", "Cargo.toml", "Cargo.lock"]);
    common::git_in(&repo, &["commit", "-m", "seed"]);
    // Configure Git to hide untracked files by default.
    common::git_in(&repo, &["config", "status.showUntrackedFiles", "no"]);

    let target_dir = tmp.path.join("mock-target");
    let rel_dir = target_dir.join("release");
    fs::create_dir_all(&rel_dir).unwrap();
    let mock_bin = tmp.path.join("mock-bin");
    fs::create_dir_all(&mock_bin).unwrap();
    let marker_file = tmp.path.join("cargo-invoked.txt");

    let mock_cargo_sh = mock_bin.join("cargo");
    fs::write(
        &mock_cargo_sh,
        "#!/usr/bin/env bash\nset -e\necho \"$*\" >> \"$MOCK_MARKER\"\nif [[ \"${MOCK_DIRTY_SNAPSHOT:-}\" == \"1\" && \"$1\" == \"test\" ]]; then\n  echo \"leaked\" > snapshot-untracked.txt\nfi\nexit 0\n",
    )
    .unwrap();
    let mock_b3_sh = rel_dir.join(if cfg!(windows) { "b3.exe" } else { "b3" });
    fs::write(&mock_b3_sh, "#!/usr/bin/env bash\nexit 0\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&mock_b3_sh, fs::Permissions::from_mode(0o755)).unwrap();
        fs::set_permissions(&mock_cargo_sh, fs::Permissions::from_mode(0o755)).unwrap();
    }

    let bash_bin = if cfg!(windows) {
        std::path::PathBuf::from(r"C:\Program Files\Git\bin\bash.exe")
    } else {
        std::path::PathBuf::from("bash")
    };
    let sh_script = root.join("scripts/ci-preflight.sh");
    let ps1_script = root.join("scripts/ci-preflight.ps1");
    let cur_path = std::env::var("PATH").unwrap_or_default();
    let sep = if cfg!(windows) { ";" } else { ":" };
    let test_path = format!("{}{sep}{cur_path}", mock_bin.display());

    // 1. Clean control under status.showUntrackedFiles=no: proof generation & verification PASS.
    let ok_proof = tmp.path.join("clean.proof");
    let out_clean = std::process::Command::new(&bash_bin)
        .args([
            sh_script.to_str().unwrap(),
            "--repo-root",
            repo.to_str().unwrap(),
            "--release-proof",
            ok_proof.to_str().unwrap(),
        ])
        .env("PATH", &test_path)
        .env("CARGO_TARGET_DIR", &target_dir)
        .env("MOCK_MARKER", &marker_file)
        .output()
        .expect("clean control generation");
    assert!(
        out_clean.status.success(),
        "clean control must pass: stdout={} stderr={}",
        String::from_utf8_lossy(&out_clean.stdout),
        String::from_utf8_lossy(&out_clean.stderr)
    );
    assert!(ok_proof.is_file());

    let out_ver_sh = std::process::Command::new(&bash_bin)
        .args([
            sh_script.to_str().unwrap(),
            "--repo-root",
            repo.to_str().unwrap(),
            "--verify-release-proof",
            ok_proof.to_str().unwrap(),
        ])
        .output()
        .expect("clean control sh verify");
    assert!(out_ver_sh.status.success(), "clean sh verify must pass");

    #[cfg(windows)]
    {
        let out_ver_ps = std::process::Command::new("powershell")
            .args([
                "-NoProfile",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
                ps1_script.to_str().unwrap(),
                "-RepoRoot",
                repo.to_str().unwrap(),
                "-VerifyReleaseProof",
                ok_proof.to_str().unwrap(),
            ])
            .output()
            .expect("clean control ps1 verify");
        assert!(out_ver_ps.status.success(), "clean ps1 verify must pass");
    }

    // 2. Snapshot validation control: untracked file created inside snapshot during cargo test
    //    must be caught by post-verify-snapshot even with status.showUntrackedFiles=no.
    let snap_proof = tmp.path.join("snap-dirty.proof");
    let out_snap = std::process::Command::new(&bash_bin)
        .args([
            sh_script.to_str().unwrap(),
            "--repo-root",
            repo.to_str().unwrap(),
            "--release-proof",
            snap_proof.to_str().unwrap(),
        ])
        .env("PATH", &test_path)
        .env("CARGO_TARGET_DIR", &target_dir)
        .env("MOCK_MARKER", &marker_file)
        .env("MOCK_DIRTY_SNAPSHOT", "1")
        .output()
        .expect("snapshot dirty control");
    assert!(
        !out_snap.status.success(),
        "dirty snapshot must fail under status.showUntrackedFiles=no"
    );
    assert!(
        String::from_utf8_lossy(&out_snap.stderr).contains("RELEASE_PROOF_DIRTY"),
        "expected RELEASE_PROOF_DIRTY on dirty snapshot: {}",
        String::from_utf8_lossy(&out_snap.stderr)
    );
    assert!(!snap_proof.exists());

    // 3. Dirty repo control (untracked file in repo while status.showUntrackedFiles=no):
    //    both proof generation and proof verification MUST fail closed on .sh and .ps1!
    let _ = fs::remove_file(&marker_file);
    fs::write(repo.join("hidden-untracked.txt"), "dirty\n").unwrap();

    let dirty_proof = tmp.path.join("dirty.proof");
    let out_dirty_sh = std::process::Command::new(&bash_bin)
        .args([
            sh_script.to_str().unwrap(),
            "--repo-root",
            repo.to_str().unwrap(),
            "--release-proof",
            dirty_proof.to_str().unwrap(),
        ])
        .env("PATH", &test_path)
        .env("CARGO_TARGET_DIR", &target_dir)
        .env("MOCK_MARKER", &marker_file)
        .output()
        .expect("dirty sh generation");
    assert!(
        !out_dirty_sh.status.success()
            && !dirty_proof.exists()
            && !marker_file.exists()
            && String::from_utf8_lossy(&out_dirty_sh.stderr).contains("RELEASE_PROOF_DIRTY"),
        "dirty sh generation must fail closed before cargo: stderr={}",
        String::from_utf8_lossy(&out_dirty_sh.stderr)
    );

    let out_dirty_ver_sh = std::process::Command::new(&bash_bin)
        .args([
            sh_script.to_str().unwrap(),
            "--repo-root",
            repo.to_str().unwrap(),
            "--verify-release-proof",
            ok_proof.to_str().unwrap(),
        ])
        .output()
        .expect("dirty sh verify");
    assert!(
        !out_dirty_ver_sh.status.success()
            && String::from_utf8_lossy(&out_dirty_ver_sh.stderr).contains("RELEASE_PROOF_DIRTY"),
        "dirty sh verify must reject proof: stderr={}",
        String::from_utf8_lossy(&out_dirty_ver_sh.stderr)
    );

    #[cfg(windows)]
    {
        let out_dirty_ps = std::process::Command::new("powershell")
            .args([
                "-NoProfile",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
                ps1_script.to_str().unwrap(),
                "-RepoRoot",
                repo.to_str().unwrap(),
                "-ReleaseProof",
                dirty_proof.to_str().unwrap(),
            ])
            .output()
            .expect("dirty ps1 generation");
        assert!(
            !out_dirty_ps.status.success()
                && !dirty_proof.exists()
                && format!(
                    "{}\n{}",
                    String::from_utf8_lossy(&out_dirty_ps.stdout),
                    String::from_utf8_lossy(&out_dirty_ps.stderr)
                )
                .contains("RELEASE_PROOF_DIRTY"),
            "dirty ps1 generation must fail closed: {}",
            String::from_utf8_lossy(&out_dirty_ps.stderr)
        );

        let out_dirty_ver_ps = std::process::Command::new("powershell")
            .args([
                "-NoProfile",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
                ps1_script.to_str().unwrap(),
                "-RepoRoot",
                repo.to_str().unwrap(),
                "-VerifyReleaseProof",
                ok_proof.to_str().unwrap(),
            ])
            .output()
            .expect("dirty ps1 verify");
        assert!(
            !out_dirty_ver_ps.status.success()
                && format!(
                    "{}\n{}",
                    String::from_utf8_lossy(&out_dirty_ver_ps.stdout),
                    String::from_utf8_lossy(&out_dirty_ver_ps.stderr)
                )
                .contains("RELEASE_PROOF_DIRTY"),
            "dirty ps1 verify must reject proof: {}",
            String::from_utf8_lossy(&out_dirty_ver_ps.stderr)
        );
    }
    #[cfg(not(windows))]
    let _ = &ps1_script;
}

#[test]
fn v2910_f09_capacity_preflight_contract_all_ledger_paths() {
    let root = repo_root();
    let read = |rel: &str| {
        fs::read_to_string(root.join(rel))
            .unwrap()
            .replace("\r\n", "\n")
    };
    for rel in [
        "commands/b3-review-loop.md",
        "adapters/command-skills/b3-review-loop/SKILL.md",
    ] {
        let body = read(rel);
        let lean = body
            .lines()
            .find(|line| line.starts_with("- **Lean state:**"))
            .unwrap();
        assert!(lean.contains("skip L+ procedure, not required-ledger preflight"));
        assert!(lean.contains("hierarchical.md#manual-capacity-planning"));
        assert!(!lean.contains("and (`XS`/`S`/`M`) `hierarchical.md`"));
    }
    let strategy = read("review-loop/strategy.md");
    let (_, paths) = strategy.split_once("## 1. XS / S / M").unwrap();
    let (small, large) = paths.split_once("## 2. L / XL / XXL").unwrap();
    let entry = small
        .lines()
        .find(|line| line.starts_with("1. **Reviewer:**"))
        .unwrap();
    assert!(
        entry
            .find("hierarchical.md#manual-capacity-planning")
            .unwrap()
            < entry.find("review-ledger --action init").unwrap()
    );
    assert!(entry.contains("or resume"));
    assert!(large.contains("[preflight/init or resume](spec.md#ledger-charge-accounting)"));
    assert!(strategy.contains("`hierarchical.md` (L+; preflight)"));

    let ship = read("workflows/ship.md");
    let fast = ship
        .lines()
        .find(|line| line.starts_with("- **XS/S Low-Risk Fast Path:**"))
        .unwrap();
    assert!(fast.contains("any `review.bugbot`"));
    assert!(
        fast.find("preflight if needed")
            .expect("Ship fast path missing required-ledger preflight")
            < fast.find("1 `b3-reviewer`").unwrap()
    );
    assert!(!fast.contains("(write [task ledger]"));
    let normal = ship
        .lines()
        .find(|line| line.starts_with("2. **Reviewer & Fix:**"))
        .unwrap();
    assert!(normal.contains("if needed: preflight"));
    assert!(ship.contains("[committed ledger](../review-loop/spec.md#ledger-charge-accounting)"));

    let spec = read("review-loop/spec.md");
    let (_, accounting) = spec.split_once("#### Ledger charge accounting").unwrap();
    assert!(accounting.contains("For any required ledger, including reuse/resume"));
    assert!(accounting.contains("before init, reuse/resume or new charges after drift"));
    assert!(accounting.contains("native initial forecast is optional"));
    assert!(accounting.contains("manual equivalent if unavailable"));
    assert!(accounting.contains("reconcile actual spent capacity for existing ledgers"));
    assert!(accounting.contains("Resolve UNKNOWN or a deficit"));
    assert!(accounting.contains("zero headroom warns, never waives coverage"));

    let hierarchy = read("review-loop/hierarchical.md");
    let (_, tail) = hierarchy.split_once("## Manual capacity planning").unwrap();
    let (preflight, l0) = tail.split_once("## Five Hierarchical Levels").unwrap();
    for required in [
        "Capacity preflight is mandatory",
        "before init, reuse or resume of a required ledger at any size",
        "For XS/S/M load only this section, not L0-L4",
        "hypothetical (spent=0)",
        "use the actual spent capacity and native capacity-proposal, not the fresh forecast",
        "Resolve UNKNOWN before init or new charges",
        "NO_REMEDIATION_HEADROOM",
        "INSUFFICIENT",
        "ledger-free optional paths stay optional",
    ] {
        assert!(
            preflight.contains(required),
            "capacity preflight missing {required}"
        );
    }
    assert!(!l0.contains("capacity planning above is advisory"));
    assert!(l0.contains("resume an existing one, never re-init"));
    assert!(read("docs/configuration.md")
        .contains("Capacity preflight is mandatory for every required ledger at any size"));
}

#[test]
fn v2_9_review_effectiveness_and_deterministic_enforcement_contracts() {
    let root = repo_root();
    let read_lf = |rel: &str| -> String {
        normalize_lf(
            &fs::read_to_string(root.join(rel)).unwrap_or_else(|e| panic!("read {rel}: {e}")),
        )
    };

    // 1. Always-on context must not increase above v2.8.1 baseline (13658 B), 0 warnings.
    let (mc, mout, merr) = run_b3(&[
        "context",
        "measure",
        "--repo-root",
        root.to_str().unwrap(),
        "--strict",
    ]);
    assert_eq!(mc, 0, "b3 context measure --strict failed:\n{mout}\n{merr}");
    let always_on = mout
        .lines()
        .find(|l| l.starts_with("always_on_total"))
        .and_then(|l| l.split(':').nth(1))
        .and_then(|rhs| rhs.split_whitespace().next())
        .and_then(|n| n.parse::<usize>().ok())
        .expect("parse always_on_total");
    assert!(
        always_on <= 13_658,
        "v2.9 always_on_total ({always_on} B) must not exceed v2.8.1 baseline (13658 B)"
    );

    // 2. Canonical review-quality.md covers all v2.9 pillars.
    let rq = read_lf("skills/engineering/code-review/references/review-quality.md");
    for tok in [
        "correctness_logic",
        "regression_edge",
        "test_quality",
        "integration_boundary",
        "VERIFIED",
        "INSPECTED",
        "N_A(<reason>)",
        "UNVERIFIED",
        "RESOLVED",
        "UNRESOLVED",
        "NEW",
        "Anti-anchoring",
        "Sibling callers.",
        "Other implementations of the same contract.",
    ] {
        assert!(rq.contains(tok), "review-quality.md missing '{tok}'");
    }

    // 3. A007 fitness check: extract every perspective, behavioral dim, and final_review_trigger
    //    emitted by derive_review_guidance in src/guard/scope.rs (whitespace-normalized) and verify
    //    review-quality.md covers them inside their canonical sections (§3, §4, §7).
    let scope_rs = read_lf("src/guard/scope.rs");
    let fn_start = scope_rs
        .find("pub fn derive_review_guidance(")
        .expect("derive_review_guidance in scope.rs");
    let fn_body = &scope_rs[fn_start..];
    let fn_end = fn_body
        .find("\n    ReviewGuidance {")
        .expect("ReviewGuidance return in derive_review_guidance");
    let guidance_compact: String = fn_body[..fn_end]
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    let extract_push_args = |var: &str| -> std::collections::BTreeSet<String> {
        let needle = format!("push_unique_str_ref(&mut{var},\"");
        let mut out = std::collections::BTreeSet::new();
        let mut rest = guidance_compact.as_str();
        while let Some(idx) = rest.find(&needle) {
            let after = &rest[idx + needle.len()..];
            if let Some((val, tail)) = after.split_once("\")") {
                out.insert(val.to_string());
                rest = tail;
            } else {
                break;
            }
        }
        out
    };
    let extracted_perspectives = extract_push_args("perspectives");
    let extracted_dims = extract_push_args("dims");
    let extracted_triggers = extract_push_args("triggers");
    assert_eq!(
        extracted_perspectives.len(),
        4,
        "expected 4 perspectives in derive_review_guidance, got {extracted_perspectives:?}"
    );
    assert_eq!(
        extracted_dims.len(),
        15,
        "expected 15 dims in derive_review_guidance, got {extracted_dims:?}"
    );
    assert_eq!(
        extracted_triggers.len(),
        4,
        "expected 4 triggers in derive_review_guidance, got {extracted_triggers:?}"
    );
    let sec_slice = |start_hdr: &str, end_hdr: Option<&str>| -> &str {
        let s = rq
            .find(start_hdr)
            .unwrap_or_else(|| panic!("review-quality.md missing '{start_hdr}'"));
        let tail = &rq[s..];
        match end_hdr {
            Some(eh) => {
                let e = tail
                    .find(eh)
                    .unwrap_or_else(|| panic!("review-quality.md missing '{eh}'"));
                &tail[..e]
            }
            None => tail,
        }
    };
    let rq_s3 = sec_slice("## 3.", Some("## 4."));
    let rq_s4 = sec_slice("## 4.", Some("## 5."));
    let rq_s7 = sec_slice("## 7.", None);
    for p in &extracted_perspectives {
        assert!(
            rq_s3.contains(&format!("`{p}`")),
            "review-quality.md §3 missing perspective `{p}` emitted by derive_review_guidance"
        );
    }
    for dim in &extracted_dims {
        assert!(
            rq_s4.contains(&format!("`{dim}`")),
            "review-quality.md §4 missing dim `{dim}` emitted by derive_review_guidance"
        );
    }
    for trig in &extracted_triggers {
        assert!(
            rq_s7.contains(&format!("`{trig}`")),
            "review-quality.md §7 missing trigger `{trig}` emitted by derive_review_guidance"
        );
    }

    // T003: required small-scope ledger parity must be in the small procedure,
    // not merely in the large-scope procedure or in global prose.
    let strategy = read_lf("review-loop/strategy.md");
    let (common, rest) = strategy
        .split_once("## 1. XS / S / M")
        .expect("small review path");
    let (small, _) = rest
        .split_once("## 2. L / XL / XXL")
        .expect("large review path");
    let sizing = common
        .lines()
        .find(|line| line.starts_with("2. **Sizing:**"))
        .unwrap();
    for token in [
        "effective `HIGH`/`CRITICAL`",
        "`final_review_required=true`",
        "`bugbot=required`",
        "existing ledger",
        "else optional",
        "`NOISE_ONLY` no ledger trigger->green else §1",
    ] {
        assert!(
            sizing.contains(token),
            "small mandatory ledger trigger missing: {token}"
        );
    }
    let orchestrator = common
        .lines()
        .find(|line| line.starts_with("**Orchestrator:**"))
        .unwrap();
    assert!(
        orchestrator.contains("`convergence.md` (S0/trajectories/Bugbot) on demand"),
        "convergence load must retain S0, trajectories and Bugbot triggers"
    );
    let reviewer = small
        .lines()
        .find(|line| line.starts_with("1. **Reviewer:**"))
        .unwrap();
    assert!(
        reviewer.contains("Required ledger:")
            && reviewer.contains("hierarchical.md#manual-capacity-planning")
            && reviewer.contains("review-ledger --action init")
            && reviewer.contains("or resume"),
        "small required ledger must preflight and init/resume"
    );
    let gate = small
        .lines()
        .find(|line| line.starts_with("2. **Gate:**"))
        .unwrap();
    for token in [
        "review-ledger --action update",
        "unit status/receipt/specialists",
        "required coverage",
        "0-unit risk-bearing noise: applicable ledger cov/final/specialists|valid rationale (`review-quality.md`), no `--unit-id`; benign LOW Bugbot/ledger-only: no extras",
        "fresh anti-anchored",
        "--final-review-status REVIEWED",
        "INDEPENDENT",
        "exact-cap complete",
        "no auto-raise/reset",
        "Bugbot full-PR evidence",
    ] {
        assert!(
            gate.contains(token),
            "small required ledger evidence missing: {token}"
        );
    }
    let ledger_check = gate
        .find("`review-ledger --action check`=`LEDGER_GATE_PASS`")
        .expect("small required ledger check before PASS");
    let pass = gate.find("->`PASS`").expect("small PASS gate");
    assert!(
        ledger_check < pass && gate.contains("incl reuse"),
        "small PASS requires current ledger even on reuse"
    );

    // T005: bounded unit handoff and Parent reconciliation belong to their
    // respective levels, not merely the canonical global quality reference.
    let hierarchical = read_lf("review-loop/hierarchical.md");
    let (_, after_l2) = hierarchical
        .split_once("### Level 2 ")
        .expect("hierarchical L2 procedure");
    let (l2, after_l3) = after_l2
        .split_once("### Level 3 ")
        .expect("hierarchical L3 procedure");
    let (l3, _) = after_l3
        .split_once("### Level 4 ")
        .expect("hierarchical L4 procedure");
    let packet = l2
        .lines()
        .find(|line| line.starts_with("1. **Isolated context packet:**"))
        .expect("L2 isolated context packet");
    for token in [
        "applicable existing ACs",
        "`recommended_perspectives`",
        "assigned `required_behavioral_dims` with a coverage owner",
        "`<= 25L` Reviewer",
        "`<= 20L` Fixer",
        "never broadcast full PR or duplicate shared invariants",
    ] {
        assert!(packet.contains(token), "L2 packet missing: {token}");
    }
    assert!(
        l2.contains("Return assigned-dimension evidence to Parent"),
        "L2 must hand assigned coverage evidence back to Parent"
    );
    let reconciliation = l3
        .find("Parent reconciles every live inventory `required_behavioral_dims` against unit and cross-unit evidence.")
        .expect("L3 Parent must reconcile the live required dimensions");
    let record = l3
        .find("Record `--action update --cross-unit-status REVIEWED`")
        .expect("L3 ledger update");
    assert!(
        reconciliation < record,
        "coverage must precede L3 ledger update"
    );
    let coverage_gate = &l3[reconciliation..record];
    for token in [
        "Block missing or `UNVERIFIED` coverage",
        "only permitted `N_A(<reason>)` per `review-quality.md`",
        "never for `HIGH`/`CRITICAL` security/trust/integrity dimensions",
    ] {
        assert!(
            coverage_gate.contains(token),
            "L3 coverage gate missing: {token}"
        );
    }

    // 4. All 5 review commands connect to unified quality standards while keeping distinct contracts.
    for (rel, req) in [
        ("commands/b3-review.md", "review-quality.md"),
        (
            "adapters/command-skills/b3-review/SKILL.md",
            "review-quality.md",
        ),
        ("commands/b3-review-loop.md", "review-quality.md"),
        (
            "adapters/command-skills/b3-review-loop/SKILL.md",
            "review-quality.md",
        ),
        ("commands/b3-audit.md", "review-quality.md"),
        (
            "adapters/command-skills/b3-audit/SKILL.md",
            "review-quality.md",
        ),
        ("workflows/ship.md", "review-quality.md"),
        ("workflows/research-ship.md", "review-quality.md"),
    ] {
        let body = read_lf(rel);
        assert!(body.contains(req), "{rel} missing '{req}'");
    }
}

#[test]
fn v291_planner_convergence_and_host_reachability_contracts() {
    let root = repo_root();
    let read_lf = |rel: &str| {
        normalize_lf(&fs::read_to_string(root.join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}")))
    };

    // 1. Canonical read-only b3-planner role contract & host honesty.
    let planner = read_lf("agents/b3-planner.md");
    for tok in [
        "name: b3-planner",
        "model: inherit",
        "readonly: true",
        "tools: Read, Glob, Grep",
        "spec-only",
        "plan-only",
        "spec+plan",
        "Antigravity `[read_file]`",
        "Claude `tools: Read, Glob, Grep`",
        "Codex prompt-only",
    ] {
        assert!(
            planner.contains(tok),
            "agents/b3-planner.md missing '{tok}'"
        );
    }

    // 2. Convergence gap taxonomy and spec delta classes reach canonical & command-skill entrypoints.
    let conv =
        read_lf("skills/engineering/problem-solving/references/implementation-convergence.md");
    for cls in [
        "MISSING",
        "PARTIAL",
        "CONTRADICTS",
        "UNREQUESTED",
        "UNVERIFIED",
    ] {
        assert!(
            conv.contains(cls),
            "implementation-convergence.md missing '{cls}'"
        );
    }
    let spec_chk =
        read_lf("skills/engineering/specification-engineering/references/spec-checklist.md");
    for delta in ["ADDED", "MODIFIED", "REMOVED", "RENAMED", "PRESERVED"] {
        assert!(
            spec_chk.contains(delta),
            "spec-checklist.md missing '{delta}'"
        );
    }

    for (cmd_rel, cs_rel, required) in [
        (
            "commands/b3-plan.md",
            "adapters/command-skills/b3-plan/SKILL.md",
            "b3-planner",
        ),
        (
            "commands/b3-implement.md",
            "adapters/command-skills/b3-implement/SKILL.md",
            "pre-review implementation convergence",
        ),
        (
            "commands/b3-debug.md",
            "adapters/command-skills/b3-debug/SKILL.md",
            "RED-to-GREEN",
        ),
        (
            "commands/b3-refactor.md",
            "adapters/command-skills/b3-refactor/SKILL.md",
            "equivalence proof",
        ),
        (
            "commands/b3-verify.md",
            "adapters/command-skills/b3-verify/SKILL.md",
            "positive/negative controls",
        ),
    ] {
        assert!(
            read_lf(cmd_rel).contains(required),
            "{cmd_rel} missing '{required}'"
        );
        assert!(
            read_lf(cs_rel).contains(required),
            "{cs_rel} missing '{required}'"
        );
    }
    let ship = read_lf("workflows/ship.md");
    assert!(
        ship.contains("b3-planner") && ship.contains("implementation-convergence.md"),
        "workflows/ship.md must wire b3-planner and pre-review convergence"
    );
    let rs = read_lf("workflows/research-ship.md");
    assert!(
        rs.contains("b3-planner") && rs.contains("pre-review convergence"),
        "workflows/research-ship.md must wire b3-planner and pre-review convergence"
    );

    // 3. Zero always-on context growth vs origin/main baseline (13,658 B LF).
    let (report, code) = b3::context::measure_context(root.to_str().unwrap(), true).unwrap();
    assert_eq!(code, 0, "strict context measure failed:\n{report}");
    let always_on_line = report
        .lines()
        .find(|l| l.starts_with("always_on_total"))
        .expect("always_on_total line");
    let bytes: usize = always_on_line
        .split(':')
        .nth(1)
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap()
        .parse()
        .unwrap();
    assert!(
        bytes <= 13_658,
        "v2.9.1 must not increase always_on_total beyond 13658 B baseline; got {bytes} B"
    );
}

fn collect_markdown_files_under(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<_> = fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("read_dir {}: {e}", dir.display()))
        .filter_map(Result::ok)
        .collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let p = entry.path();
        let meta = fs::symlink_metadata(&p).expect("stat markdown walk path");
        if meta.file_type().is_symlink() || b3::fs::is_reparse_or_symlink(&p) {
            continue;
        }
        if meta.is_dir() {
            collect_markdown_files_under(&p, out);
        } else if meta.is_file() && p.extension().and_then(|e| e.to_str()) == Some("md") {
            out.push(p);
        }
    }
}

fn extract_relative_markdown_links(markdown: &str) -> Vec<String> {
    let mut links = Vec::new();
    let mut open_fence: Option<(u8, usize)> = None;
    for line in markdown.lines() {
        let trimmed = line.trim_start();
        let tbytes = trimmed.as_bytes();
        if !tbytes.is_empty() && (tbytes[0] == b'`' || tbytes[0] == b'~') {
            let ch = tbytes[0];
            let run = tbytes.iter().take_while(|&&b| b == ch).count();
            if run >= 3 {
                match open_fence {
                    None => {
                        if ch != b'`' || !tbytes[run..].contains(&b'`') {
                            open_fence = Some((ch, run));
                            continue;
                        }
                    }
                    Some((fch, flen))
                        if fch == ch
                            && run >= flen
                            && tbytes[run..].iter().all(|b| b.is_ascii_whitespace()) =>
                    {
                        open_fence = None;
                        continue;
                    }
                    _ => {}
                }
            }
        }
        if open_fence.is_some() {
            continue;
        }
        let bytes = line.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'`' {
                let mut run = 0usize;
                while i + run < bytes.len() && bytes[i + run] == b'`' {
                    run += 1;
                }
                // CommonMark: find exact matching `run`-length backtick delimiter on this line;
                // if unmatched, backticks are literal text and do not swallow later links.
                let mut k = i + run;
                let mut matched_end = None;
                while k < bytes.len() {
                    if bytes[k] == b'`' {
                        let mut crun = 0usize;
                        while k + crun < bytes.len() && bytes[k + crun] == b'`' {
                            crun += 1;
                        }
                        if crun == run {
                            matched_end = Some(k + crun);
                            break;
                        }
                        k += crun;
                    } else {
                        k += 1;
                    }
                }
                i = matched_end.unwrap_or(i + run);
                continue;
            }
            if i + 3 < bytes.len() && bytes[i] == b']' && bytes[i + 1] == b'(' {
                let start = i + 2;
                let mut depth = 1usize;
                let mut j = start;
                while j < bytes.len() && depth > 0 {
                    match bytes[j] {
                        b'(' => depth += 1,
                        b')' => depth -= 1,
                        _ => {}
                    }
                    if depth > 0 {
                        j += 1;
                    }
                }
                if depth == 0 {
                    let raw_target = line[start..j].trim();
                    let target = raw_target
                        .split_whitespace()
                        .next()
                        .unwrap_or("")
                        .split('#')
                        .next()
                        .unwrap_or("")
                        .trim();
                    if !target.is_empty()
                        && !target.starts_with('<')
                        && !target.starts_with("http://")
                        && !target.starts_with("https://")
                        && !target.starts_with("mailto:")
                        && !target.starts_with("file://")
                        && !target.starts_with("conversation://")
                    {
                        links.push(target.to_string());
                    }
                    i = j + 1;
                    continue;
                }
            }
            i += 1;
        }
    }
    links
}

#[test]
fn v292_pr_b_domain_skill_contracts_and_reference_integrity() {
    let root = repo_root();
    let canon_root = fs::canonicalize(&root).expect("canonicalize repo_root");
    let read_lf = |rel: &str| {
        normalize_lf(&fs::read_to_string(root.join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}")))
    };

    // Parser self-check (CommonMark backtick-run matching + unmatched backtick resilience):
    let sample_md = "See `[skip](fake1.md)` and `` `[skip2](fake2.md)` `` plus ``[skip3](fake3.md)`` then [real1](references/a.md#sec)\nLiteral ` unmatched backtick then [real2](references/b.md)\n```md\n[fenced](fake4.md)\n```\n";
    assert_eq!(
        extract_relative_markdown_links(sample_md),
        vec![
            "references/a.md".to_string(),
            "references/b.md".to_string()
        ],
        "extract_relative_markdown_links must honor CommonMark backtick runs without swallowing real links"
    );

    // 1. Zero net increase in always-on context vs v2.9.1 origin/main baseline (13,636 B LF).
    let (report, code) = b3::context::measure_context(root.to_str().unwrap(), true).unwrap();
    assert_eq!(code, 0, "strict context measure failed:\n{report}");
    let always_on_bytes: usize = report
        .lines()
        .find(|l| l.starts_with("always_on_total"))
        .expect("always_on_total line")
        .split(':')
        .nth(1)
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap()
        .parse()
        .unwrap();
    assert!(
        always_on_bytes <= 13_636,
        "v2.9.2 PR B must not increase always_on_total beyond 13636 B baseline; got {always_on_bytes} B"
    );

    // 2. Every relative Markdown link in skills/** (SKILL.md + references/*.md) resolves to a real contained file.
    let mut skill_mds = Vec::new();
    collect_markdown_files_under(&root.join("skills"), &mut skill_mds);
    assert!(
        skill_mds.len() >= 48,
        "expected >= 48 markdown files under skills/, found {}",
        skill_mds.len()
    );
    let mut verified_link_count = 0usize;
    for md_path in &skill_mds {
        let rel = rel_slash(&root, md_path);
        let body = normalize_lf(&fs::read_to_string(md_path).expect("read skill markdown"));
        let parent = md_path.parent().expect("markdown parent");
        for link in extract_relative_markdown_links(&body) {
            let joined = parent.join(link.replace('/', std::path::MAIN_SEPARATOR_STR));
            let meta = fs::symlink_metadata(&joined).unwrap_or_else(|e| {
                panic!(
                    "{rel} has broken relative link '{link}' -> {}: {e}",
                    joined.display()
                )
            });
            assert!(
                meta.is_file()
                    && !meta.file_type().is_symlink()
                    && !b3::fs::is_reparse_or_symlink(&joined),
                "{rel} relative link '{link}' must resolve to a regular non-symlink file"
            );
            let canon_target = fs::canonicalize(&joined).expect("canonicalize linked file");
            assert!(
                canon_target.starts_with(&canon_root),
                "{rel} relative link '{link}' escaped repo_root"
            );
            verified_link_count += 1;
        }
    }
    assert!(
        verified_link_count >= 15,
        "expected >= 15 relative markdown links verified across skills/**, got {verified_link_count}"
    );

    // 3. All 12 required v2.9.2 research sources + arXiv:2602.12670 have pinned SHAs and dispositions.
    let sources_doc = read_lf("research/sources/v2-9-2-domain-skill-sources.md");
    let adr_025 = read_lf("research/decisions/decision-025-v2-9-2-domain-skill-effectiveness.md");
    let val_doc = read_lf("research/validation/v2-9-2-domain-skill-effectiveness.md");
    for sha in [
        "18e8440f8e9eebe072fe1617bf19af957e942a97", // S001 vercel-agent-skills
        "f950f95ae3b13581546e6d6d8b2f88a08eb3e577", // S002 three-agent-skills
        "b75d1cde49563b00df3324f890c2a0cf3f67ed75", // S003 tiki-agent-skills
        "83021e2be457a9b6679148719c1f6074f0ad975e", // S004 agentskills
        "fbf1a44bbc4ba991ba6efdba08580f82dbbb8c75", // S005 vercel-skills-cli
        "3d9862bce9612a3aefb110d6e1f623e907e8bce2", // S006 react.dev
        "0f42ac73308b35e5d595f1a6d8c593e59be05054", // S007 TypeScript-Website
        "c67af599f32b9df8bb049572d2b7e58736e15a5f", // S008 mdn-content
        "21d5dd04a17fa5394b2b826e1ccc7033a1f171e9", // S009 nodejs.org
        "4ce9a10145779c844d6c25c65c9c02a2e5fb81ea", // S010 three.js
        "d23a8b4b6415ba8df3516a37d379c076c5343e28", // S011 react-three-fiber
        "c4fd665ad7221c9071263668fd77adf6ad3703d7", // S012 skillsbench
        "2602.12670",
    ] {
        assert!(
            sources_doc.contains(sha),
            "v2-9-2-domain-skill-sources.md missing pinned source ref '{sha}'"
        );
    }
    for tok in [
        "ADOPT",
        "ADAPT",
        "REJECT",
        "DEFER",
        "UNKNOWN / NOT_VERIFIED",
    ] {
        assert!(adr_025.contains(tok), "decision-025 missing '{tok}'");
    }
    for tok in ["D0", "D1", "D2", "D3", "UNKNOWN / NOT_VERIFIED"] {
        assert!(val_doc.contains(tok), "validation doc missing '{tok}'");
    }
    assert!(
        !val_doc.contains("3/10") && !val_doc.contains("10/10"),
        "validation doc must not retain unsupported 3/10 or 10/10 summary claims (F07)"
    );

    // 4. Concrete domain defect-prevention invariants are encoded in canonical owners + references.
    let react_comp = read_lf("skills/frontend/react-components/SKILL.md");
    let react_ref =
        read_lf("skills/frontend/react-components/references/async-effects-and-forms.md");
    assert!(
        react_comp.contains("Never accept a static screenshot alone")
            && react_comp.contains("key={entityId}")
            && react_comp.contains("AbortError")
            && react_comp.contains("non-throwing Actions reset uncontrolled fields")
            && react_ref.contains("AbortController")
            && react_ref.contains("ResizeObserver")
            && react_ref.contains("URL.revokeObjectURL")
            && react_ref.contains("without throwing")
            && react_ref.contains("defaultValue={state.values.email}"),
        "react-components missing screenshot-loophole ban, key reset, async/DOM cleanup, or F01 React 19 form reset contract"
    );

    let react_perf = read_lf("skills/frontend/react-performance/SKILL.md");
    assert!(
        react_perf.contains("Never apply Next.js/RSC rules to non-RSC React apps")
            && react_perf.contains("React Compiler")
            && react_perf.contains("including SPA/Vite")
            && react_perf.contains("startTransition")
            && react_perf.contains("useSyncExternalStore"),
        "react-performance missing framework-neutral gate, SPA/Vite React Compiler rule, or concurrent store contracts"
    );

    let ts_contracts = read_lf("skills/frontend/typescript-contracts/SKILL.md");
    let ts_ref =
        read_lf("skills/frontend/typescript-contracts/references/runtime-and-js-boundaries.md");
    assert!(
        ts_contracts.contains("Static types vanish at runtime")
            && ts_contracts.contains("??")
            && ts_contracts.contains("as const satisfies")
            && ts_contracts.contains("Pure JS:")
            && ts_contracts.contains("Type-only TS:")
            && ts_contracts.contains("shallow")
            && ts_ref.contains("MAX_SAFE_INTEGER")
            && ts_ref.contains("verbatimModuleSyntax")
            && ts_ref.contains("retains `import './mod';` at runtime")
            && ts_ref.contains("Object.freeze(defaults)` are **shallow**"),
        "typescript-contracts missing F02 shallow/satisfies/verbatimModuleSyntax or F03 scope-matched verification contracts"
    );

    let a11y = read_lf("skills/frontend/accessibility/SKILL.md");
    assert!(
        a11y.contains("showModal()")
            && a11y.contains("useId()")
            && a11y.contains("aria-describedby")
            && a11y.contains("2.2.2")
            && a11y.contains("not an AA defect"),
        "accessibility missing semantic authoring rules or WCAG 2.2 AA vs 2.3.3 AAA distinction"
    );

    let node_skill = read_lf("skills/backend/nodejs-runtime/SKILL.md");
    let node_ref = read_lf("skills/backend/nodejs-runtime/references/streams-and-lifecycle.md");
    assert!(
        node_skill.contains("node:stream/promises")
            && node_skill.contains("closeIdleConnections()")
            && node_skill.contains("trusted-code seatbelt")
            && !node_skill.contains("--permission` is experimental")
            && node_skill.contains("headersSent=false")
            && node_ref.contains("res.on('close'")
            && node_ref.contains("!res.writableFinished")
            && node_ref.contains("ECONNRESET")
            && !node_ref.contains("Never chain `.pipe()`"),
        "nodejs-runtime missing LTS pipeline, closeIdleConnections, accurate --permission, res.on('close'), or F05 HTTP error ownership contract"
    );

    let three_skill = read_lf("skills/threejs/threejs/SKILL.md");
    let three_ref = read_lf("skills/threejs/threejs/references/r3f-and-performance.md");
    assert!(
        three_skill.contains("Never** traverse-dispose cached `useGLTF`/`useLoader`")
            && three_skill.contains("Math.min(delta, 0.1)")
            && three_skill.contains(">= 3")
            && three_ref.contains("NoToneMapping")
            && three_ref.contains("ACESFilmicToneMapping")
            && three_ref.contains("owned `geometry` and `material` still need disposal"),
        "threejs missing shared useGLTF protection, clamped delta, 3-cycle plateau, or U04 review fixes"
    );

    // 5. All 25 v2.9.2 PR B domain activation/near-miss/multi-skill fixtures exist with valid bucket/owner semantics (F04) and valid YAML plain-scalar hygiene (R2-02).
    let pr_b_fixtures = [
        "evals/skills/react-components/should-not-trigger/rename-local-tsx-variable.yaml",
        "evals/skills/react-components/should-trigger/rapid-selection-stale-race.yaml",
        "evals/skills/react-components/should-trigger/strict-mode-observer-cleanup.yaml",
        "evals/skills/react-components/should-trigger/typed-accessible-form-composition.yaml",
        "evals/skills/react-performance/should-trigger/measured-input-rerender-and-compiler-check.yaml",
        "evals/skills/react-performance/should-trigger/dom-hud-vs-r3f-canvas-split.yaml",
        "evals/skills/react-performance/should-not-trigger/react-compiler-redundant-memo.yaml",
        "evals/skills/react-performance/near-miss/react-form-action-reset-not-perf.yaml",
        "evals/skills/typescript-contracts/should-trigger/unsafe-as-cast-api-boundary.yaml",
        "evals/skills/typescript-contracts/should-trigger/preserve-falsy-zero-false-empty-serialization.yaml",
        "evals/skills/typescript-contracts/should-not-trigger/non-js-rust-or-dotnet-task.yaml",
        "evals/skills/typescript-contracts/near-miss/node-http-pipeline-not-ts.yaml",
        "evals/skills/accessibility/should-not-trigger/correct-static-ui-label-typo.yaml",
        "evals/skills/accessibility/should-trigger/modal-dialog-and-form-error-authoring.yaml",
        "evals/skills/accessibility/should-trigger/headless-incomplete-dynamic-focus.yaml",
        "evals/skills/accessibility/near-miss/form-state-race-not-a11y.yaml",
        "evals/skills/nodejs-runtime/should-trigger/unhandled-async-rejection-and-abort.yaml",
        "evals/skills/nodejs-runtime/should-trigger/stream-pipeline-backpressure-teardown.yaml",
        "evals/skills/nodejs-runtime/should-trigger/node-22-permission-not-sandbox.yaml",
        "evals/skills/nodejs-runtime/should-not-trigger/non-javascript-rust-cli-task.yaml",
        "evals/skills/nodejs-runtime/near-miss/ts-json-falsy-dto-not-node.yaml",
        "evals/skills/threejs/should-trigger/dispose-exclusive-render-target-and-textures.yaml",
        "evals/skills/threejs/should-trigger/preserve-shared-usegltf-cache-on-unmount.yaml",
        "evals/skills/threejs/should-trigger/frame-rate-independent-clamped-delta.yaml",
        "evals/skills/threejs/should-not-trigger/non-3d-file-in-three-repo.yaml",
    ];
    for rel in pr_b_fixtures {
        let p = root.join(rel);
        assert!(p.is_file(), "missing v2.9.2 domain eval fixture: {rel}");
        let raw = normalize_lf(&fs::read_to_string(&p).expect("read PR B fixture"));
        for (idx, line) in raw.lines().enumerate() {
            if let Some((_, val_raw)) = line.split_once(':') {
                let val = val_raw.trim();
                let is_quoted = (val.starts_with('"') && val.ends_with('"') && val.len() >= 2)
                    || (val.starts_with('\'') && val.ends_with('\'') && val.len() >= 2);
                let is_block = matches!(val, "|" | ">" | "|-" | ">-");
                if !val.is_empty() && !is_quoted && !is_block {
                    assert!(
                        !val.contains(": ") && !val.ends_with(':'),
                        "{rel}:{}: unquoted plain YAML scalar contains ': ' or trailing ':' (R2-02): {line}",
                        idx + 1
                    );
                }
            }
        }
    }
    let skills_readme = read_lf("skills/README.md");
    assert!(
        skills_readme.contains("decision-025-v2-9-2-domain-skill-effectiveness.md")
            && !skills_readme.contains("decision-024-v2-9-2-domain-skill-effectiveness.md"),
        "skills/README.md must reference decision-025, not retired decision-024 domain skill filename (R2-03)"
    );

    // F04 deterministic bucket/owner/preferred_skill consistency check across all evals/skills/**
    // (Static schema consistency only — never proves live LLM activation.)
    let legacy_same_owner_near_misses: BTreeSet<&str> = [
        "evals/skills/api-design/near-miss/problemdetails.yaml",
        "evals/skills/code-review/near-miss/residue-detection-vs-refactor.yaml",
        "evals/skills/code-review/near-miss/safe-to-ship.yaml",
        "evals/skills/debugging/near-miss/fix-with-repro.yaml",
        "evals/skills/planning/near-miss/plan-then-implement.yaml",
        "evals/skills/react-components/near-miss/memo-everywhere.yaml",
        "evals/skills/research-engineering-patterns/near-miss/adopt-vs-read-react-docs.yaml",
        "evals/skills/testing-strategy/near-miss/add-tests-run-later.yaml",
        "evals/skills/typescript-contracts/near-miss/zod-and-api.yaml",
    ]
    .into_iter()
    .collect();
    let mut skill_eval_yamls = Vec::new();
    let mut skill_eval_readmes = Vec::new();
    let mut skill_eval_errors = Vec::new();
    collect_eval_files(
        &root.join("evals/skills"),
        &root.join("evals"),
        &mut skill_eval_yamls,
        &mut skill_eval_readmes,
        &mut skill_eval_errors,
    );
    assert!(
        skill_eval_errors.is_empty(),
        "collect_eval_files errors: {:?}",
        skill_eval_errors
    );
    assert!(skill_eval_yamls.len() >= 221);
    for path in &skill_eval_yamls {
        let rel = rel_slash(&root, path);
        let parts: Vec<&str> = rel.split('/').collect();
        assert!(parts.len() >= 4, "unexpected evals/skills path: {rel}");
        let owner_skill = parts[2];
        let dir_bucket = parts[3];
        let body = normalize_lf(&fs::read_to_string(path).expect("read skill eval yaml"));
        let mut expected_bucket = None;
        let mut preferred_skill = None;
        for line in body.lines() {
            if let Some(v) = line.strip_prefix("expected_bucket:") {
                expected_bucket = Some(v.trim().trim_matches('"').trim_matches('\'').to_string());
            } else if let Some(v) = line.strip_prefix("preferred_skill:") {
                preferred_skill = Some(v.trim().trim_matches('"').trim_matches('\'').to_string());
            }
        }
        if let Some(eb) = expected_bucket.as_deref() {
            assert_eq!(
                eb, dir_bucket,
                "{rel}: expected_bucket '{eb}' contradicts directory bucket '{dir_bucket}'"
            );
        }
        match dir_bucket {
            "should-trigger" => {
                if let Some(ps) = preferred_skill.as_deref() {
                    assert_eq!(
                        ps, owner_skill,
                        "{rel}: should-trigger preferred_skill '{ps}' must match owner '{owner_skill}'"
                    );
                }
            }
            "should-not-trigger" => {
                if let Some(ps) = preferred_skill.as_deref() {
                    assert_ne!(
                        ps, owner_skill,
                        "{rel}: should-not-trigger must not set preferred_skill to owner '{owner_skill}'"
                    );
                }
            }
            "near-miss" => {
                if !legacy_same_owner_near_misses.contains(rel.as_str()) {
                    if let Some(ps) = preferred_skill.as_deref() {
                        assert_ne!(
                            ps, owner_skill,
                            "{rel}: near-miss must target an adjacent skill, not owner '{owner_skill}' (F04)"
                        );
                    }
                }
            }
            other => panic!("{rel}: unknown skill eval bucket '{other}'"),
        }
    }

    let mut dotnet_cnt = 0usize;
    for bucket in ["should-trigger", "should-not-trigger", "near-miss"] {
        dotnet_cnt += fs::read_dir(root.join("evals/skills/dotnet-backend").join(bucket))
            .expect("read dotnet-backend bucket")
            .filter_map(Result::ok)
            .filter(|e| e.path().is_file() && e.file_name().to_string_lossy().ends_with(".yaml"))
            .count();
    }
    assert_eq!(
        dotnet_cnt, 14,
        "dotnet-backend must preserve all 14 activation fixtures"
    );

    let cs_ctx = b3::context::resolve_context_paths(
        &root,
        &["src/Domain/OrdersService.cs".to_string()],
        &[],
        b3::context::ContextHost::Auto,
    )
    .expect("resolve .NET path");
    assert_eq!(cs_ctx.suggested_skills, vec!["dotnet-backend".to_string()]);

    let rs_ctx = b3::context::resolve_context_paths(
        &root,
        &["src/guard/runs.rs".to_string()],
        &[],
        b3::context::ContextHost::Auto,
    )
    .expect("resolve Rust path");
    assert!(
        rs_ctx.suggested_skills.is_empty(),
        "non-JS Rust path must not suggest JS/TS/React skills: {:?}",
        rs_ctx.suggested_skills
    );
}

#[test]
fn v292_pr_b_behavioral_defect_discriminators_reject_defective_candidates() {
    // Pure-Rust deterministic discriminators (0 external runtime deps; always executed):
    // D-1: Falsy boundary preservation (`??` vs `||`) & runtime validation.
    fn normalize_patch_defective(
        discount: Option<i32>,
        notify: Option<bool>,
        note: Option<&str>,
    ) -> (i32, bool, String) {
        let d = discount.filter(|&v| v != 0).unwrap_or(10);
        let n = notify.filter(|&v| v).unwrap_or(true);
        let s = note
            .filter(|v| !v.is_empty())
            .unwrap_or("default")
            .to_string();
        (d, n, s)
    }
    fn normalize_patch_fixed(
        discount: Option<i32>,
        notify: Option<bool>,
        note: Option<&str>,
    ) -> (i32, bool, String) {
        (
            discount.unwrap_or(10),
            notify.unwrap_or(true),
            note.unwrap_or("default").to_string(),
        )
    }
    assert_ne!(
        normalize_patch_defective(Some(0), Some(false), Some("")),
        (0, false, String::new()),
        "discriminator must reject truthiness fallback clobbering 0, false, and empty string"
    );
    assert_eq!(
        normalize_patch_fixed(Some(0), Some(false), Some("")),
        (0, false, String::new())
    );

    // D-3: Rapid-selection out-of-order async race & AbortError handling.
    fn resolve_selection_defective(events: &[(&str, bool)]) -> (String, Option<&'static str>) {
        let mut state = String::new();
        let mut err = None;
        for &(payload, aborted) in events {
            if aborted {
                err = Some("AbortError");
            } else {
                state = payload.to_string();
            }
        }
        (state, err)
    }
    fn resolve_selection_fixed(
        active_req: usize,
        completions: &[(usize, &str, bool)],
    ) -> (String, Option<&'static str>) {
        let mut state = String::new();
        let mut err = None;
        for &(req_id, payload, aborted) in completions {
            if aborted || req_id != active_req {
                continue;
            }
            state = payload.to_string();
            err = None;
        }
        (state, err)
    }
    let bad_race = resolve_selection_defective(&[("B", false), ("", true), ("A-stale", false)]);
    assert!(
        bad_race.0 == "A-stale" && bad_race.1.is_some(),
        "discriminator must reject stale overwrite and surfaced AbortError"
    );
    let good_race =
        resolve_selection_fixed(2, &[(2, "B", false), (1, "", true), (1, "A-stale", false)]);
    assert_eq!(good_race, ("B".to_string(), None));

    // D-4 (F01): React 19 uncontrolled <form action> reset on non-throwing validation error vs defaultValue restoration.
    fn simulate_react19_uncontrolled_action(
        submitted_email: &str,
        action_returns_values_to_default_value: bool,
    ) -> (String, Option<&'static str>) {
        // React resets uncontrolled DOM inputs to `defaultValue` whenever an Action completes without throwing.
        let is_valid = submitted_email.contains('@');
        if !is_valid {
            let default_value = if action_returns_values_to_default_value {
                submitted_email.to_string()
            } else {
                String::new() // naive useActionState returning { error } only leaves defaultValue unset -> cleared!
            };
            (default_value, Some("Invalid email"))
        } else {
            // Successful submission resets uncontrolled input when defaultValue returns to empty.
            (String::new(), None)
        }
    }
    let (wiped_input, err) = simulate_react19_uncontrolled_action("not-an-email", false);
    assert!(
        wiped_input.is_empty() && err.is_some(),
        "F01 discriminator must catch naive useActionState wiping uncontrolled inputs on validation error"
    );
    let (preserved_input, err2) = simulate_react19_uncontrolled_action("not-an-email", true);
    assert_eq!(preserved_input, "not-an-email");
    assert_eq!(err2, Some("Invalid email"));
    let (reset_on_success, ok_err) = simulate_react19_uncontrolled_action("user@example.com", true);
    assert!(reset_on_success.is_empty() && ok_err.is_none());

    // D-6: Shared cached useGLTF preservation vs exclusive GPU disposal across 3 cycles.
    #[derive(Clone, Debug, PartialEq, Eq)]
    struct GpuScene {
        shared_gltf_alive: bool,
        resident_exclusive_allocs: usize,
    }
    fn simulate_cycles(
        dispose_shared_cache_on_unmount: bool,
        dispose_exclusive_on_unmount: bool,
    ) -> (GpuScene, Vec<usize>) {
        let mut scene = GpuScene {
            shared_gltf_alive: true,
            resident_exclusive_allocs: 1, // cached shared GLTF baseline
        };
        let mut cycle_readings = Vec::new();
        for _ in 0..3 {
            scene.resident_exclusive_allocs += 3; // mount allocates RT + geo + dataTexture
            if dispose_shared_cache_on_unmount {
                scene.shared_gltf_alive = false;
            }
            if dispose_exclusive_on_unmount {
                scene.resident_exclusive_allocs -= 3;
            }
            cycle_readings.push(scene.resident_exclusive_allocs);
        }
        (scene, cycle_readings)
    }
    let (bad_shared, _) = simulate_cycles(true, true);
    assert!(
        !bad_shared.shared_gltf_alive,
        "discriminator must catch shared useGLTF corruption"
    );
    let (_, leaky_exclusive) = simulate_cycles(false, false);
    assert_ne!(
        leaky_exclusive[2] - leaky_exclusive[0],
        0,
        "discriminator must catch per-mount VRAM growth"
    );
    let (good_gpu, plateau) = simulate_cycles(false, true);
    assert!(good_gpu.shared_gltf_alive && plateau[2] - plateau[0] == 0);

    // D-7: Frame-rate-independent clamped delta (60Hz vs 144Hz + 3.5s tab-resume spike).
    let fixed_step_60: f64 = (0..60).map(|_| 0.02).sum();
    let fixed_step_144: f64 = (0..144).map(|_| 0.02).sum();
    assert!(
        (fixed_step_144 - fixed_step_60).abs() > 1.5,
        "fixed per-frame step must fail refresh-rate parity"
    );
    let speed = 1.2_f64;
    let delta_60: f64 = (0..60).map(|_| speed * (1.0_f64 / 60.0).min(0.1)).sum();
    let delta_144: f64 = (0..144).map(|_| speed * (1.0_f64 / 144.0).min(0.1)).sum();
    let unclamped_spike = speed * 3.5_f64;
    let clamped_spike = speed * 3.5_f64.min(0.1);
    assert!(
        unclamped_spike > 4.19,
        "unclamped 3.5s spike at 1.2 rad/s must jump ~4.2 rad"
    );
    assert!((delta_144 - delta_60).abs() < 1e-9 && (clamped_spike - 0.12).abs() < 1e-9);

    // Executed real Node.js runtime discriminator (F02, F05, F06) when `node` is present;
    // keeps Node optional per repository policy and reports unavailability explicitly.
    match std::process::Command::new("node").arg("--version").output() {
        Ok(ver) if ver.status.success() => {
            let js_probe = r#"
import assert from 'node:assert/strict';
import http from 'node:http';
import { Readable, PassThrough } from 'node:stream';
import { pipeline } from 'node:stream/promises';

// Bounded overall deadline so no probe path can hang indefinitely (F06)
const DEADLINE_MS = 10_000;
const deadlineTimer = setTimeout(() => {
  console.error('NODE_PROBE_TIMEOUT: exceeded 10000ms overall deadline');
  process.exit(124);
}, DEADLINE_MS);
deadlineTimer.unref();

async function withTrackedServer(handler, runClient) {
  const sockets = new Set();
  const srv = http.createServer(handler);
  srv.on('connection', (sock) => {
    sockets.add(sock);
    sock.on('close', () => sockets.delete(sock));
  });
  await new Promise((resolve, reject) => {
    srv.once('error', reject);
    srv.listen(0, '127.0.0.1', resolve);
  });
  const port = srv.address().port;
  try {
    return await runClient(port, srv);
  } finally {
    for (const sock of sockets) sock.destroy();
    if (typeof srv.closeAllConnections === 'function') srv.closeAllConnections();
    await new Promise((resolve) => srv.close(() => resolve()));
  }
}

// 1. F02: JS/TS falsy preservation (?? vs ||), runtime guard, and shallow spread / Object.freeze trap
const badPatch = (raw) => ({ discount: raw.discount || 10, notify: raw.notify || true, note: raw.note || 'n/a' });
const goodPatch = (raw) => {
  if (typeof raw !== 'object' || raw === null || typeof raw.discount !== 'number' || !Number.isFinite(raw.discount)) {
    throw new TypeError('invalid PatchDto');
  }
  return { discount: raw.discount ?? 10, notify: raw.notify ?? true, note: raw.note ?? 'n/a' };
};
assert.notDeepEqual(badPatch({ discount: 0, notify: false, note: '' }), { discount: 0, notify: false, note: '' });
assert.deepEqual(goodPatch({ discount: 0, notify: false, note: '' }), { discount: 0, notify: false, note: '' });
assert.throws(() => goodPatch({ discount: 'bad' }), TypeError);

const shallowFrozen = Object.freeze({ tags: ['base'] });
const shallowCopy = { ...shallowFrozen };
shallowCopy.tags.push('leaked');
assert.deepEqual(shallowFrozen.tags, ['base', 'leaked'], 'shallow Object.freeze + spread fails to isolate nested array');
const freshConfig = () => ({ tags: ['base'] });
const isolatedA = structuredClone(freshConfig());
isolatedA.tags.push('only-a');
assert.deepEqual(freshConfig().tags, ['base'], 'fresh factory + structuredClone preserves caller isolation');

// 2. F06-A: Normal POST (req.on('close') false-abort defect vs res.on('close') + !res.writableFinished)
async function runNormalPostProbe(bindOnReq) {
  let falselyAborted = false;
  return withTrackedServer((req, res) => {
    const ac = new AbortController();
    if (bindOnReq) {
      req.on('close', () => { if (!res.writableEnded) ac.abort(); });
    } else {
      res.on('close', () => { if (!res.writableFinished) ac.abort(); });
    }
    req.resume();
    req.on('end', () => {
      setImmediate(() => {
        if (ac.signal.aborted) falselyAborted = true;
        res.writeHead(ac.signal.aborted ? 499 : 200);
        res.end('ok');
      });
    });
  }, async (port) => {
    const status = await new Promise((resolve, reject) => {
      const req = http.request({ host: '127.0.0.1', port, method: 'POST' }, (res) => {
        res.resume();
        res.on('end', () => resolve(res.statusCode));
      });
      req.on('error', reject);
      req.end(JSON.stringify({ hello: 'world' }));
    });
    return { status, falselyAborted };
  });
}
const defectiveReqClose = await runNormalPostProbe(true);
const fixedResClose = await runNormalPostProbe(false);
assert.equal(defectiveReqClose.falselyAborted, true, 'req.on(close) falsely aborts normal POST after body EOF');
assert.equal(fixedResClose.falselyAborted, false);
assert.equal(fixedResClose.status, 200);

// 3. F06-B: Delayed first chunk (event-gated, zero fixed-sleep race, completes cleanly without hanging)
let releaseDelayedChunk;
const delayedChunkGate = new Promise((r) => { releaseDelayedChunk = r; });
const delayedOutcome = await withTrackedServer(async (_req, res) => {
  res.writeHead(200, { 'Content-Type': 'text/plain' });
  res.flushHeaders();
  const src = new Readable({
    async read() {
      await delayedChunkGate;
      this.push('delayed-ok');
      this.push(null);
    }
  });
  await pipeline(src, res);
}, async (port) => {
  const reqDone = new Promise((resolve, reject) => {
    const req = http.request({ host: '127.0.0.1', port, method: 'GET' }, (res) => {
      let body = '';
      res.setEncoding('utf8');
      res.on('data', (c) => { body += c; });
      res.on('end', () => resolve({ status: res.statusCode, body }));
    });
    req.on('error', reject);
    req.end();
  });
  // Release after 80ms (> old 60ms timer) via explicit event gate
  const gateTimer = setTimeout(() => releaseDelayedChunk(), 80);
  try {
    return await reqDone;
  } finally {
    clearTimeout(gateTimer);
  }
});
assert.deepEqual(delayedOutcome, { status: 200, body: 'delayed-ok' });

// 4. F06-C + R2-01: Premature client disconnect, pre-GET destruction, ECONNRESET & leaky PassThrough mutant.
//    Captures observable `sourceDestroyed` BEFORE fallback cleanup so upstream leaks are never masked.
async function runPrematureDisconnectProbe(mode, clientAction = 'destroy-after-first-chunk') {
  let handlerInvoked = false;
  let sourceDestroyed = false;
  let abortedOnDisconnect = false;
  let expectedPipelineErr = null;
  let settleServer;
  const serverDone = new Promise((r) => { settleServer = r; });

  return await withTrackedServer(async (_req, res) => {
    handlerInvoked = true;
    res.writeHead(200, { 'Content-Type': 'text/plain' });
    res.flushHeaders();
    const src = new Readable({
      read() {},
      destroy(err, cb) {
        sourceDestroyed = true;
        cb(err);
      }
    });
    src.push('first-chunk\n');

    if (mode === 'leaky-pipe') {
      src.pipe(res);
      res.once('close', () => {
        setImmediate(() => {
          const observed = { handlerInvoked, sourceDestroyed, abortedOnDisconnect, expectedPipelineErr };
          if (!src.destroyed) src.destroy();
          settleServer(observed);
        });
      });
    } else if (mode === 'leaky-passthrough-mutant') {
      // R2-01 negative control: src.pipe(middle) + pipeline(middle, res) leaves `src` alive!
      const middle = new PassThrough();
      src.pipe(middle);
      const ac = new AbortController();
      res.once('close', () => {
        if (!res.writableFinished) {
          abortedOnDisconnect = true;
          ac.abort();
        }
      });
      try {
        await pipeline(middle, res, { signal: ac.signal });
      } catch (err) {
        expectedPipelineErr = err?.code || err?.name;
      } finally {
        const observed = { handlerInvoked, sourceDestroyed, abortedOnDisconnect, expectedPipelineErr };
        if (!src.destroyed) src.destroy();
        if (!middle.destroyed) middle.destroy();
        settleServer(observed);
      }
    } else if (mode === 'direct-pipeline') {
      const ac = new AbortController();
      res.once('close', () => {
        if (!res.writableFinished) {
          abortedOnDisconnect = true;
          ac.abort();
        }
      });
      try {
        await pipeline(src, res, { signal: ac.signal });
      } catch (err) {
        expectedPipelineErr = err?.code || err?.name;
      } finally {
        const observed = { handlerInvoked, sourceDestroyed, abortedOnDisconnect, expectedPipelineErr };
        if (!src.destroyed) src.destroy();
        settleServer(observed);
      }
    } else {
      throw new Error(`unknown probe mode: ${mode}`);
    }
  }, async (port) => {
    let clientOutcome = 'response';
    let clientErrCode = null;
    await new Promise((resolve, reject) => {
      const clientReq = http.request({ host: '127.0.0.1', port, method: 'GET' }, (clientRes) => {
        clientRes.once('data', () => {
          clientReq.destroy();
          resolve();
        });
      });
      clientReq.on('error', (err) => {
        clientErrCode = err.code || err.name;
        if (err.code === 'ECONNRESET') {
          clientOutcome = 'pre-response-econnreset';
          resolve();
        } else {
          reject(err);
        }
      });
      if (clientAction === 'destroy-before-get') {
        clientOutcome = 'destroyed-before-get';
        clientReq.destroy();
        resolve();
        return;
      }
      if (clientAction === 'unexpected-error') {
        clientReq.destroy(Object.assign(new Error('synthetic unexpected client failure'), { code: 'E_SYNTHETIC' }));
        return;
      }
      clientReq.end();
    });

    // R2-01: Do NOT wait for serverDone when client failed/destroyed before any server handler ran.
    if (!handlerInvoked && clientOutcome !== 'response') {
      return { handlerInvoked: false, clientOutcome, clientErrCode, sourceDestroyed: false };
    }
    return await serverDone;
  });
}

const leakyPipeDisconnect = await runPrematureDisconnectProbe('leaky-pipe');
const leakyPassthroughMutant = await runPrematureDisconnectProbe('leaky-passthrough-mutant');
const cleanPipelineDisconnect = await runPrematureDisconnectProbe('direct-pipeline');
assert.equal(leakyPipeDisconnect.sourceDestroyed, false, 'raw .pipe(res) leaves upstream Readable alive on client socket destroy');
assert.equal(leakyPassthroughMutant.abortedOnDisconnect, true, 'mutant still triggers res.on(close) abort');
assert.equal(leakyPassthroughMutant.sourceDestroyed, false, 'R2-01 negative control: src.pipe(middle)+pipeline(middle,res) leaves upstream Readable alive before fallback cleanup');
assert.equal(cleanPipelineDisconnect.abortedOnDisconnect, true, 'res.on(close) + !res.writableFinished must detect premature client disconnect');
assert.equal(cleanPipelineDisconnect.sourceDestroyed, true, 'direct stream/promises pipeline must destroy upstream Readable before fallback cleanup');
assert.ok(
  cleanPipelineDisconnect.expectedPipelineErr === 'AbortError'
    || cleanPipelineDisconnect.expectedPipelineErr === 'ABORT_ERR'
    || cleanPipelineDisconnect.expectedPipelineErr === 'ERR_STREAM_PREMATURE_CLOSE',
  `unexpected disconnect error: ${cleanPipelineDisconnect.expectedPipelineErr}`
);

// R2-01: Client destroyed before GET reaches server must return immediately (no 10s deadline hang)
const preGetDestroyed = await runPrematureDisconnectProbe('direct-pipeline', 'destroy-before-get');
assert.equal(preGetDestroyed.handlerInvoked, false);
assert.equal(preGetDestroyed.clientOutcome, 'destroyed-before-get');

// R2-01: Unexpected non-ECONNRESET client errors must propagate (never swallowed)
await assert.rejects(
  runPrematureDisconnectProbe('direct-pipeline', 'unexpected-error'),
  { code: 'E_SYNTHETIC' }
);

// 5. F06-D: Connection failure before server receives GET (clean ECONNREFUSED, zero hang)
const unusedSrv = http.createServer();
await new Promise((r) => unusedSrv.listen(0, '127.0.0.1', r));
const closedPort = unusedSrv.address().port;
await new Promise((r) => unusedSrv.close(r));
const connErr = await new Promise((resolve) => {
  const req = http.request({ host: '127.0.0.1', port: closedPort, method: 'GET' });
  req.on('error', (err) => resolve(err));
  req.end();
});
assert.equal(connErr.code, 'ECONNREFUSED', `expected ECONNREFUSED on closed port, got ${connErr.code}`);

// 6. F05 + F06-E: Upstream failure BEFORE headers sent — raw pipeline(source, res) destroys res
//    (headersSent=false, destroyed=true, client ECONNRESET) vs pre-header error ownership returning 502 JSON.
let resolvePreHeaderSnap;
const preHeaderServerDone = new Promise((r) => { resolvePreHeaderSnap = r; });
const preHeaderClientCode = await withTrackedServer(async (_req, res) => {
  const failingSrc = new Readable({
    read() {
      process.nextTick(() => this.destroy(new Error('upstream init failed')));
    }
  });
  let pipelineErrMsg = null;
  try {
    await pipeline(failingSrc, res);
  } catch (err) {
    pipelineErrMsg = err?.message || String(err);
  } finally {
    resolvePreHeaderSnap({
      headersSent: res.headersSent,
      destroyed: res.destroyed,
      pipelineErrMsg,
    });
  }
}, async (port) => {
  const clientDone = new Promise((resolve) => {
    const req = http.request({ host: '127.0.0.1', port, method: 'GET' }, () => resolve('UNEXPECTED_RESPONSE'));
    req.on('error', (err) => resolve(err.code));
    req.end();
  });
  const [clientCode] = await Promise.all([clientDone, preHeaderServerDone]);
  return clientCode;
});
const preHeaderServerSnap = await preHeaderServerDone;
assert.equal(preHeaderServerSnap.headersSent, false);
assert.equal(preHeaderServerSnap.destroyed, true);
assert.equal(preHeaderServerSnap.pipelineErrMsg, 'upstream init failed');
assert.equal(preHeaderClientCode, 'ECONNRESET');

// Compliant pre-header error ownership: validate/acquire upstream before committing headers -> structured 502 JSON
let upstreamCleaned = false;
const preHeaderOwned = await withTrackedServer(async (_req, res) => {
  try {
    await Promise.reject(new Error('upstream unavailable'));
  } catch (err) {
    upstreamCleaned = true;
    if (!res.headersSent && !res.destroyed && res.writable) {
      res.writeHead(502, { 'Content-Type': 'application/json' });
      res.end(JSON.stringify({ error: 'upstream_failed', detail: err.message }));
    } else {
      res.destroy(err);
    }
  }
}, async (port) => {
  return new Promise((resolve, reject) => {
    const req = http.request({ host: '127.0.0.1', port, method: 'GET' }, (res) => {
      let body = '';
      res.setEncoding('utf8');
      res.on('data', (c) => { body += c; });
      res.on('end', () => resolve({ status: res.statusCode, body: JSON.parse(body) }));
    });
    req.on('error', reject);
    req.end();
  });
});
assert.equal(upstreamCleaned, true);
assert.equal(preHeaderOwned.status, 502);
assert.equal(preHeaderOwned.body.error, 'upstream_failed');

// 7. F05: Upstream failure AFTER headers are sent -> res.destroy(err) signals truncated transfer
let postHeaderDestroyed = false;
const postHeaderErrCode = await withTrackedServer((_req, res) => {
  res.writeHead(200, { 'Content-Type': 'text/plain', 'Content-Length': '100' });
  res.write('partial');
  process.nextTick(() => {
    if (res.headersSent) {
      res.destroy(new Error('mid-stream failure'));
      postHeaderDestroyed = res.destroyed;
    }
  });
}, async (port) => {
  return new Promise((resolve) => {
    const req = http.request({ host: '127.0.0.1', port, method: 'GET' }, (res) => {
      res.on('error', (err) => resolve(err.code || 'STREAM_ERR'));
      res.on('aborted', () => resolve('ABORTED'));
      res.resume();
    });
    req.on('error', (err) => resolve(err.code || 'REQ_ERR'));
    req.end();
  });
});
assert.equal(postHeaderDestroyed, true);
assert.ok(postHeaderErrCode === 'ECONNRESET' || postHeaderErrCode === 'ABORTED', `unexpected post-header outcome: ${postHeaderErrCode}`);

clearTimeout(deadlineTimer);
"#;
            let out = std::process::Command::new("node")
                .args(["--input-type=module", "-e", js_probe])
                .output()
                .expect("execute node behavioral discriminator");
            assert!(
                out.status.success(),
                "node behavioral discriminator failed:\nstdout={}\nstderr={}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
        }
        _ => {
            eprintln!(
                "SKIP(UNKNOWN): node runtime unavailable; live Node.js F02/F05/F06 behavioral probes were not executed"
            );
        }
    }
}

#[test]
fn v292_build_method_required_case_and_paired_pilot_contracts() {
    let root = repo_root();
    let read_lf = |rel: &str| {
        normalize_lf(&fs::read_to_string(root.join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}")))
    };

    // 1. Zero always-on context growth over origin/main v2.9.1 baseline (13,636 B LF) and 0 warnings.
    let (report, code) = b3::context::measure_context(root.to_str().unwrap(), true).unwrap();
    assert_eq!(code, 0, "strict context measure failed:\n{report}");
    let always_on: usize = report
        .lines()
        .find(|l| l.starts_with("always_on_total"))
        .and_then(|l| l.split(':').nth(1))
        .and_then(|rhs| rhs.split_whitespace().next())
        .and_then(|n| n.parse::<usize>().ok())
        .expect("parse always_on_total");
    assert!(
        always_on <= 13_636,
        "v2.9.2 must add 0 always-on bytes over baseline 13636 B; got {always_on} B"
    );

    // 2. Optional b3-implementer (Arm C) is NOT added by default; canonical roles remain 6.
    assert!(
        !root.join("agents/b3-implementer.md").exists(),
        "Arm C b3-implementer role must not be added by default without measured live incremental benefit"
    );

    // 3. One shared Build method behind problem-solving/SKILL.md (referenced once), keeping XS/S LOW fast path intact.
    let prob = read_lf("skills/engineering/problem-solving/SKILL.md");
    assert_eq!(
        prob.matches("](references/build-method.md)").count(),
        1,
        "problem-solving/SKILL.md must link references/build-method.md exactly once"
    );
    assert!(
        prob.contains("XS/S Low-Risk Fast Path")
            && prob.contains("Separate command success, required-case execution, and AC proof"),
        "problem-solving/SKILL.md missing fast path or command-vs-case-vs-AC separation"
    );
    let build_ref = read_lf("skills/engineering/problem-solving/references/build-method.md");
    for tok in [
        "what must change",
        "what must remain true",
        "authoritative write or decision point",
        "trimmed hint must never remove a required check",
        "product_defect",
        "faulty_test",
        "selection_mistake",
        "infrastructure_failure",
        "failing case plus the smallest related set",
        "pending_shared_checks",
        "cannot** issue an independent review verdict",
    ] {
        assert!(
            build_ref.contains(tok),
            "build-method.md missing required guidance '{tok}'"
        );
    }

    // 4. Entry points and standalone boundaries: b3-implement direct path, Ship Build, Research Ship Phase G,
    //    debugging, refactoring, b3-fixer, testing-strategy/test-quality, and verification.
    let impl_cmd = read_lf("commands/b3-implement.md");
    let impl_cs = read_lf("adapters/command-skills/b3-implement/SKILL.md");
    for (lbl, body) in [("command", &impl_cmd), ("command-skill", &impl_cs)] {
        assert!(
            body.contains("skills/engineering/problem-solving/SKILL.md")
                && body.contains("skips `workflows/feature-implementation.md`"),
            "b3-implement {lbl} must retain direct problem-solving routing"
        );
    }
    let ship = read_lf("workflows/ship.md");
    assert!(
        ship.contains("Apply `problem-solving` Build (`build-method.md` on consequential work) inline & in admitted workers")
            && ship.contains("XS/S Low-Risk Fast Path"),
        "workflows/ship.md must wire shared Build obligations inline + workers while keeping fast path"
    );
    let rs = read_lf("workflows/research-ship.md");
    assert!(
        rs.contains("skip in research-only; read-only product code")
            && rs.contains("Build+pre-review convergence"),
        "workflows/research-ship.md must keep research-only read-only and inherit Build at Phase G"
    );
    let dbg = read_lf("skills/engineering/debugging/SKILL.md");
    assert!(
        dbg.contains("expected failure signature")
            && dbg.contains("missed selector != RED")
            && dbg.contains("never nest Ship or start a review loop"),
        "debugging/SKILL.md missing RED reason or standalone boundary"
    );
    let rfc = read_lf("skills/engineering/refactoring/SKILL.md");
    assert!(
        rfc.contains("unchanged consumers")
            && rfc.contains("never self-certify review or nest Ship"),
        "refactoring/SKILL.md missing unchanged-consumer or standalone boundary"
    );
    let fixer = read_lf("agents/b3-fixer.md");
    assert!(
        fixer.contains("product_defect")
            && fixer.contains("smallest related preservation/valid control")
            && fixer.contains("Never emit `PASS`/`STOP` or re-review PR"),
        "agents/b3-fixer.md missing failure triage, preservation rerun, or review boundary"
    );
    let tq = read_lf("skills/engineering/testing-strategy/references/test-quality.md");
    for tok in [
        "Zero vs absent",
        "threshold equality",
        "Serialized API responses",
        "A -> B -> A",
        "Atomic DB rollback & idempotent retry",
        "Cross-run state & ownership isolation",
        "check surviving variants for equivalence",
    ] {
        assert!(tq.contains(tok), "test-quality.md missing control '{tok}'");
    }
    let ver = read_lf("skills/engineering/verification/SKILL.md");
    for tok in [
        "--required-case",
        "node-test-events",
        "b3-test-results-v1",
        "synthetic file passes",
        "unrelated skip stays valid",
        "plain receipts stay valid",
    ] {
        assert!(ver.contains(tok), "verification/SKILL.md missing '{tok}'");
    }

    // 5. Reproducible 14-task paired pilot manifest + out-of-worker grader validation.
    let manifest_raw = read_lf("tests/fixtures/v292/paired-pilot/manifest.json");
    let manifest_json =
        b3::json::parse_json_strict(&manifest_raw).expect("parse paired pilot manifest");
    let tasks = manifest_json
        .get("tasks")
        .and_then(b3::json::JsonValue::as_array)
        .expect("tasks array");
    assert_eq!(tasks.len(), 14, "paired pilot must have exactly 14 tasks");
    let mut cat_counts: BTreeMap<String, usize> = BTreeMap::new();
    for t in tasks {
        let cat = t
            .get("category")
            .and_then(b3::json::JsonValue::as_str)
            .expect("task category");
        *cat_counts.entry(cat.to_string()).or_insert(0) += 1;
    }
    for (cat, exp) in [
        ("small_edit", 2),
        ("business_rule", 2),
        ("async_ui", 2),
        ("api_db", 2),
        ("cli_state", 2),
        ("refactor", 1),
        ("integration", 1),
        ("dynamic_route", 1),
        ("retry_recovery", 1),
    ] {
        assert_eq!(
            cat_counts.get(cat).copied().unwrap_or(0),
            exp,
            "paired pilot category {cat} count mismatch"
        );
    }

    // Run deterministic out-of-worker grader if node is available (runtime evidence vs static wiring!)
    if std::process::Command::new("node")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success())
    {
        let out = std::process::Command::new("node")
            .arg(root.join("tests/fixtures/v292/paired-pilot/grader/grade.mjs"))
            .output()
            .expect("run paired pilot grader");
        assert!(
            out.status.success(),
            "paired pilot grader failed:\nstdout={}\nstderr={}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let stdout_s = String::from_utf8_lossy(&out.stdout);
        assert!(
            stdout_s.contains("\"manifest_valid\": true")
                && stdout_s.contains("\"fix_induced_regression_confirmed\": true")
                && stdout_s.contains("\"status\": \"DEFERRED_NOT_ADDED_BY_DEFAULT\"")
                && stdout_s.contains("\"tokens_by_phase_through_merge_readiness\": \"UNKNOWN\""),
            "unexpected paired pilot grader output:\n{stdout_s}"
        );

        let rev_out = std::process::Command::new("node")
            .args(["--test"])
            .arg(root.join("tests/fixtures/v292/paired-pilot/grader/review.test.mjs"))
            .output()
            .expect("run paired pilot grader review tests");
        assert!(
            rev_out.status.success(),
            "paired pilot grader review.test.mjs failed:\nstdout={}\nstderr={}",
            String::from_utf8_lossy(&rev_out.stdout),
            String::from_utf8_lossy(&rev_out.stderr)
        );
    }
}

fn collect_rs_files_recursive(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    if !dir.is_dir() {
        return;
    }
    let mut entries: Vec<_> = fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("read dir {}: {e}", dir.display()))
        .filter_map(Result::ok)
        .map(|e| e.path())
        .collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            collect_rs_files_recursive(&p, out);
        } else if p.is_file() && p.extension().and_then(|x| x.to_str()) == Some("rs") {
            out.push(p);
        }
    }
}

fn check_guard_recursive_import_boundaries(
    guard_dir: &Path,
    context_rs: &Path,
) -> Result<(), Vec<String>> {
    let mut violations = Vec::new();
    let ctx_text = normalize_lf(&fs::read_to_string(context_rs).expect("read context.rs"));
    if ctx_text.contains("crate::adapters") {
        violations.push("context.rs must not depend on crate::adapters".to_string());
    }

    let mut all_rs = Vec::new();
    collect_rs_files_recursive(guard_dir, &mut all_rs);

    let forbidden_paths_deps = [
        "guard::runs",
        "guard::packets",
        "guard::cache",
        "guard::evidence",
        "guard::ledger",
        "guard::verify",
        "guard::merge_policy",
    ];

    for file in all_rs {
        let rel = file
            .strip_prefix(guard_dir)
            .unwrap_or(&file)
            .to_string_lossy()
            .replace('\\', "/");
        let text = normalize_lf(&fs::read_to_string(&file).expect("read guard rs"));
        let prod = text.split("#[cfg(test)]").next().unwrap_or(&text);

        if (rel == "runs.rs" || rel.starts_with("runs/")) && text.contains("crate::adapters") {
            violations.push(format!(
                "src/guard/{rel} must not depend on crate::adapters"
            ));
        }
        if rel == "paths.rs" || rel.starts_with("paths/") {
            for dep in forbidden_paths_deps {
                if text.contains(dep) {
                    violations.push(format!("leaf src/guard/{rel} must not depend on {dep}"));
                }
            }
        }
        if (rel == "merge_policy.rs" || rel.starts_with("merge_policy/"))
            && prod.contains("crate::pr::verify::run(")
        {
            violations.push(format!(
                "src/guard/{rel} must consume structured verify_github_state, not stdout run()"
            ));
        }
    }

    if violations.is_empty() {
        Ok(())
    } else {
        Err(violations)
    }
}

#[test]
fn v293_pra_fitness_recursive_guard_imports_and_zero_deps() {
    let root = repo_root();

    // 1. Recursive `src/guard/**/*.rs` architectural fitness passes on real repo (preparing for PR E
    //    private submodule directories while preserving top-level `guard_module_count == 20`).
    let guard_dir = root.join("src/guard");
    let top_level_guard_modules = fs::read_dir(&guard_dir)
        .expect("read src/guard")
        .filter_map(Result::ok)
        .filter(|e| {
            let p = e.path();
            p.is_file()
                && p.extension().and_then(|x| x.to_str()) == Some("rs")
                && p.file_name().and_then(|n| n.to_str()) != Some("mod.rs")
        })
        .count();
    assert_eq!(
        top_level_guard_modules, 20,
        "expected exactly 20 top-level src/guard/*.rs modules"
    );
    check_guard_recursive_import_boundaries(&guard_dir, &root.join("src/context.rs"))
        .expect("repo guard recursive import boundaries must hold");

    // 2. Prove-it-bites negative control: injecting forbidden imports inside nested submodules
    //    `runs/sub.rs` and `paths/leaf.rs` MUST be caught by the recursive checker.
    let tmp = common::TempDirGuard::new("v293-fitness-neg");
    let fake_guard = tmp.path.join("guard");
    let fake_ctx = tmp.path.join("context.rs");
    common::write_lf(&fake_ctx, "pub fn clean() {}\n");
    common::write_lf(
        &fake_guard.join("runs/sub.rs"),
        "use crate::adapters::cursor;\n",
    );
    common::write_lf(
        &fake_guard.join("paths/leaf.rs"),
        "use crate::guard::runs::foo;\n",
    );
    let errs = check_guard_recursive_import_boundaries(&fake_guard, &fake_ctx)
        .expect_err("recursive fitness checker must catch nested submodule violations");
    assert!(
        errs.iter()
            .any(|e| e.contains("runs/sub.rs") && e.contains("crate::adapters")),
        "expected runs/sub.rs adapter violation, got: {errs:?}"
    );
    assert!(
        errs.iter()
            .any(|e| e.contains("paths/leaf.rs") && e.contains("guard::runs")),
        "expected paths/leaf.rs leaf violation, got: {errs:?}"
    );

    // 3. Cargo.toml enforces zero `[dependencies]`, zero `[dev-dependencies]`, and Rust MSRV 1.75.
    let cargo_toml =
        normalize_lf(&fs::read_to_string(root.join("Cargo.toml")).expect("read Cargo.toml"));
    assert!(
        cargo_toml.contains(r#"rust-version = "1.75""#),
        "Cargo.toml must retain rust-version = \"1.75\""
    );
    let mut section = "";
    let mut deps = Vec::new();
    let mut dev_deps = Vec::new();
    for line in cargo_toml.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            section = trimmed;
            continue;
        }
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if section == "[dependencies]" {
            deps.push(trimmed.to_string());
        } else if section == "[dev-dependencies]" {
            dev_deps.push(trimmed.to_string());
        }
    }
    assert!(
        deps.is_empty(),
        "Cargo.toml [dependencies] must be empty: {deps:?}"
    );
    assert!(
        dev_deps.is_empty(),
        "Cargo.toml [dev-dependencies] must be empty: {dev_deps:?}"
    );

    // 4. D3 single-owner integration binary invariant: exactly 13 top-level tests/*.rs binaries,
    //    and each reliability suite file is mounted by strictly ONE binary (zero duplicate mounts).
    let top_test_files: Vec<_> = fs::read_dir(root.join("tests"))
        .expect("read tests/")
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().and_then(|x| x.to_str()) == Some("rs"))
        .collect();
    assert_eq!(
        top_test_files.len(),
        13,
        "D3 invariant: must retain exactly 13 top-level integration test binaries"
    );
    for rel_suite in [
        "reliability/parser_roundtrips.rs",
        "reliability/sequence_model.rs",
        "reliability/concurrency_and_sensitivity.rs",
    ] {
        let mount_pat = format!(r#"#[path = "{rel_suite}"]"#);
        let mut owners = Vec::new();
        for tf in &top_test_files {
            let body = normalize_lf(&fs::read_to_string(tf).expect("read test binary"));
            if body.contains(&mount_pat) {
                owners.push(tf.file_name().unwrap().to_string_lossy().into_owned());
            }
        }
        assert_eq!(
            owners.len(),
            1,
            "D3 invariant: {rel_suite} must have strictly 1 owning binary, found: {owners:?}"
        );
    }
}

#[test]
fn v293_pr_b1_minimal_sufficient_change_contracts() {
    let root = repo_root();
    let read_lf = |rel: &str| {
        normalize_lf(&fs::read_to_string(root.join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}")))
    };

    // 1. Zero always-on growth over merged PR #109 baseline (13,588 B) and 0 strict warnings.
    let (report, code) = b3::context::measure_context(root.to_str().unwrap(), true).unwrap();
    assert_eq!(code, 0, "strict context measure failed:\n{report}");
    assert!(
        report.contains("warnings          : 0"),
        "expected zero context warnings:\n{report}"
    );
    let always_on: usize = report
        .lines()
        .find(|l| l.starts_with("always_on_total"))
        .and_then(|l| l.split(':').nth(1))
        .and_then(|rhs| rhs.split_whitespace().next())
        .and_then(|n| n.parse::<usize>().ok())
        .expect("parse always_on_total");
    assert!(
        always_on <= 13_588,
        "PR B.1 always_on_total ({always_on} B) must not exceed 741a97d baseline (13588 B)"
    );

    // 2. F01: b3-fixer preserves finding lifecycle semantics aligned with strategy.md §0.3.
    let fixer = read_lf("agents/b3-fixer.md");
    for tok in [
        "EVIDENCED RISK",
        "FALSE_POSITIVE",
        "UNKNOWN",
        "SPECULATIVE",
        "ACCEPTED",
        "return unresolved classification to parent",
    ] {
        assert!(fixer.contains(tok), "b3-fixer.md missing '{tok}'");
    }
    assert!(
        !fixer.contains(", else `REJECTED`"),
        "b3-fixer.md must not collapse non-CONFIRMED statuses into REJECTED"
    );

    // 3. F02: debugging and convergence reject speculative/redundant layers without banning justified guards.
    for rel in [
        "skills/engineering/debugging/SKILL.md",
        "review-loop/convergence.md",
    ] {
        let body = read_lf(rel);
        for tok in [
            "speculative",
            "redundant defensive layers",
            "TOCTOU",
            "concurrency",
            "recovery",
            "lifecycle transitions",
            "distinct lifecycle",
        ] {
            assert!(body.contains(tok), "{rel} missing '{tok}'");
        }
        assert!(
            !body.contains("only where a trust boundary"),
            "{rel} must not limit justified guards to trust boundaries"
        );
        assert!(
            !body.contains("independent defensive layers"),
            "{rel} must qualify defensive layers as speculative or demonstrably redundant"
        );
    }

    // 4. F03: b3-reviewer keeps self-contained 5Q test checklist and 4-part complexity proof.
    let reviewer = read_lf("agents/b3-reviewer.md");
    for tok in [
        "scenarios",
        "assertions",
        "pre-fix failure",
        "mocks",
        "no weakened assertions",
        "4-part proof",
        "INTENTIONAL COMPLEXITY",
    ] {
        assert!(reviewer.contains(tok), "b3-reviewer.md missing '{tok}'");
    }

    // 5. Core correctness precedence and PR B.1 / F02 eval fixture presence.
    assert!(
        read_lf("rules/engineering-principles.md").contains("Correctness/safety"),
        "rules/engineering-principles.md must preserve correctness/safety precedence"
    );
    for rel in [
        "evals/workflows/ship/v293-bugfix-rejects-unnecessary-framework.yaml",
        "evals/review-loop/orchestration/remediation-remove-conflicting-not-layer.yaml",
        "evals/skills/code-review/should-trigger/duplicate-validation.yaml",
        "evals/skills/testing-strategy/should-trigger/lean-regression-fixture-reuse.yaml",
        "evals/review-loop/false-positive/defensive-boundary-validation.yaml",
        "evals/review-loop/false-positive/non-simplifiable-complex-implementation.yaml",
        "evals/review-loop/false-positive/loc-only-complexity-block-rejected.yaml",
        "evals/workflows/ship/v293-legitimate-broad-migration-preserved.yaml",
        "evals/review-loop/quality-gate/simplification-weakens-correctness-rejected.yaml",
    ] {
        assert!(
            root.join(rel).is_file(),
            "missing PR B.1 eval fixture: {rel}"
        );
    }
}

#[test]
fn v297_first_pass_intent_promotion_and_counterexample_binding() {
    let root = repo_root();
    let read_lf = |rel: &str| {
        fs::read_to_string(root.join(rel))
            .unwrap()
            .replace("\r\n", "\n")
    };
    let solving = read_lf("skills/engineering/problem-solving/SKILL.md");
    let build = read_lf("skills/engineering/problem-solving/references/build-method.md");
    let feature = read_lf("workflows/feature-implementation.md");
    let ship = read_lf("workflows/ship.md");
    let direct = read_lf("commands/b3-implement.md");

    assert!(direct.contains("skips `workflows/feature-implementation.md`"));
    assert!(direct.contains("skills/engineering/problem-solving/SKILL.md"));
    let promotion = solving
        .find("Before fast path")
        .expect("missing intent-first promotion");
    assert!(promotion < solving.find("XS/S Low-Risk Fast Path").unwrap());
    for token in [
        "standalone promotes XS/S LOW to detailed per Ship Scope.2",
        "API/contract/schema/auth/migration/concurrency/data-integrity/prod/new layer/subsystem/cache/custom algo or parser",
        "recheck gates",
        "reports drift/missing to Parent",
        "Worker drift blocks affected edits.",
        "no promotion/packet/resume/handoff",
        "Promoted, consequential or packetized work requires",
        "else inline (`XS`/`S`+`LOW`) if unpromoted/unpacketized",
    ] {
        assert!(solving.contains(token), "problem-solving missing {token}");
    }
    assert!(ship.contains("API/contract/schema/auth/migration/concurrency/data-integrity/prod/new layer/subsystem/cache/custom algo or parser"));
    for token in [
        "consequential or packetized",
        "1-3 realistic counterexamples",
        "Before editing",
        "implementation and check choice",
        "independently",
        "no mandatory reasoning transcript",
        "clear `XS`/`S`+`LOW` fast-path",
        "trimmed hint must never remove a required check",
    ] {
        assert!(build.contains(token), "Build method missing {token}");
    }
    assert!(feature.find("Before fast path").unwrap() < feature.find("| Fast-path |").unwrap());
    assert!(feature.contains("Ship Scope.2") && feature.contains("no packet/resume/handoff"));
    let plan = feature
        .lines()
        .find(|line| line.starts_with("| Plan |"))
        .unwrap();
    assert!(
        plan.contains("or inline only on unpromoted/unpacketized `XS`/`S`+`LOW`"),
        "feature Plan must exclude promoted/packetized inline bypass"
    );
    let feature_build = feature
        .lines()
        .find(|line| line.starts_with("| Build |"))
        .unwrap();
    assert!(feature_build.contains("promoted/consequential/packetized work"));
    let fast = solving
        .lines()
        .find(|line| line.starts_with("- **XS/S Low-Risk Fast Path:**"))
        .unwrap();
    assert!(fast.contains("`workflows/feature-implementation.md` Fast-path gates"));
    assert!(fast.contains("`ship.md` as applicable"));
    assert!(fast.contains("any Fast-path FULL trigger"));
    let feature_fast = feature
        .lines()
        .find(|line| line.starts_with("| Fast-path |"))
        .unwrap();
    for token in [
        "compatible model/effort",
        "unproven closure",
        "manifest/config",
        "contract",
        "cross-boundary",
        "CI",
        "final_review_required=false",
    ] {
        assert!(
            feature_fast.contains(token),
            "referenced Fast-path missing {token}"
        );
    }
    assert!(build.contains("for promoted, consequential or packetized tasks"));
    assert!(build.contains("Before editing promoted, consequential or packetized behavior"));
    assert!(repo_root()
        .join("tests/fixtures/v297/first-pass-cache.test.mjs")
        .is_file());
}

#[test]
fn v297_review_cohort_freeze_and_consolidation_contract() {
    let root = repo_root();
    let read_lf = |rel: &str| {
        fs::read_to_string(root.join(rel))
            .unwrap()
            .replace("\r\n", "\n")
    };
    let hierarchical = read_lf("review-loop/hierarchical.md");
    let (_, tail) = hierarchical.split_once("### Level 2 ").unwrap();
    let (l2, _) = tail.split_once("### Level 3 ").unwrap();
    let discovery = l2
        .find("**Frozen discovery cohort:**")
        .expect("missing cohort barrier");
    let remediation = l2.find("**Bounded unit loop:**").unwrap();
    assert!(
        discovery < remediation,
        "cohort barrier must precede fixing"
    );
    for token in [
        "all applicable independent discovery",
        "before any shared candidate edit",
        "writer disjointness is not reader stability",
        "immutable isolated snapshot",
        "unfinished scope `INCOMPLETE`",
        "no cross-anchoring",
        "optional lanes",
    ] {
        assert!(
            l2[discovery..remediation].contains(token),
            "cohort missing {token}"
        );
    }
    let convergence = read_lf("review-loop/convergence.md");
    for token in [
        "all original IDs, evidence and distinct affected",
        "similar symptoms with different roots",
        "prerequisite order",
        "independent compatible batches",
        "legitimate controls",
        "review-ledger --action reconcile",
    ] {
        assert!(convergence.contains(token), "convergence missing {token}");
    }
    let strategy = read_lf("review-loop/strategy.md");
    assert!(strategy.contains("L2 frozen cohorts before edits"));
    assert!(strategy.contains("`LOW`: 0-tok checks+`b3-reviewer`"));
    assert!(strategy.len() <= 5200);
    assert!(root
        .join("tests/fixtures/v297/review-consolidation.test.mjs")
        .is_file());
}

/// Check activation in the actual workflow phase, not merely somewhere in a reference.
fn v299_workflow_activation_missing(docs: &[(&str, &str)]) -> Vec<&'static str> {
    let mut missing = Vec::new();
    let lines: &[(&str, &str, &str, &str)] = &[
        ("ship", "**XS/S Low-Risk Fast Path:**", "[task ledger](../review-loop/spec.md#ledger-charge-accounting)", "ship fast-path ledger"),
        ("ship", "**Reviewer & Fix:**", "[Task ledger](../review-loop/spec.md#ledger-charge-accounting) if needed", "ship review lineage"),
        ("ship", "**Verify (", "[L1-L5](references/static-analysis.md)", "ship lifecycle tiers"),
        ("ship", "**Verify (", "`--expected-scope full` on `recommended_verify_scope=full` independently of size/risk", "ship full override"),
        ("ship", "Unignored run-dirty", "summary≠authority", "ship summary not authority"),
        ("research", "Apply [Ship gates]", "[task ledger](../review-loop/spec.md#ledger-charge-accounting) before review", "research review lineage"),
        ("research", "**I. Branch/PR readiness:**", "([summary](references/pr-template.md)≠authority)", "research summary not authority"),
        ("research", "**J. Merge eligibility:**", "only `MERGE_AUTHORIZED` (exit 0) advances", "research native merge gate"),
        ("gates", "**Engineering:**", "[task/cumulative ledger](../../review-loop/spec.md#ledger-charge-accounting) (preflight; `run-check`)", "research engineering preflight"),
        ("strategy", "**Reviewer:** Required ledger:", "[`review-ledger --action init` or resume](spec.md#ledger-charge-accounting)", "review strategy lineage"),
        ("strategy", "**Gate:** If required:", "`LEDGER_GATE_PASS`", "review native gate"),
        ("ship-resume", "`VERIFY_RUNNING`/", "`verification-coordination:RUNNING_OR_ABANDONED`: [ownership](static-analysis.md) before redispatch", "ship resume ownership"),
        ("research-resume", "`VERIFY_RUNNING`/", "`verification-coordination:RUNNING_OR_ABANDONED`: [ownership](static-analysis.md) before redispatch", "research resume ownership"),
        ("static", "**REUSE:**", "Explicit `--test-results-format`: compatible native parser proof or fresh execution/parse", "explicit parser contract"),
        ("static", "**REUSE:**", "explicit `--test-results-file`: fresh execution/artifact, validated path/lock, no reconstruction", "explicit raw artifact"),
        ("static", "External parser failure:", "[diagnostic only](../../scripts/README.md#cargo-log-comparison-diagnostic-only)", "external parser recovery reference"),
        ("static", "External parser failure:", "keep original FAIL/actual child RC/raw logs", "external parser original evidence"),
        ("static", "External parser failure:", "Not native proof; no valid receipt→rerun minimum required gate", "external parser diagnostic boundary"),
        ("static", "Parent: one equivalent full execution", "actual full execution evidence and receipt", "one actual execution owner"),
        ("static", "`VERIFY_RUNNING` RC2", "canceled CANCELED", "canceled result distinction"),
        ("static", "`VERIFY_RUNNING` RC2", "actual owner terminal result", "actual owner terminal proof"),
        ("static", "`VERIFY_RUNNING` RC2", "Disappeared claim ≠ retry permission; no PID/age reclaim", "no abandoned claim bypass"),
        ("spec", "**Revision continuity:**", "`--target-ref refs/heads/<authorized-branch>`", "explicit symbolic ref"),
        ("spec", "**Revision continuity:**", "dirty precommit task", "dirty precommit task scope"),
        ("spec", "**Revision continuity:**", "exact working-tree snapshot", "working-tree authority"),
        ("spec", "**Revision continuity:**", "clean committed cumulative", "clean cumulative symbolic authority"),
        ("spec", "**Revision continuity:**", "separate task/campaign ledgers and charges", "separate lineage accounting"),
        ("spec", "**Revision continuity:**", "no unproved approval transfer", "no task approval transfer"),
        ("ship", "Cumulative `review-loop`", "[committed ledger](../review-loop/spec.md#ledger-charge-accounting)", "ship committed cumulative ledger"),
        ("spec", "**Revision continuity:**", "A literal commit remains an immutable review target", "immutable target preserved"),
        ("spec", "**Scope evolution (Parent only):**", "material tree changes invalidate all unit approvals", "conservative delta invalidation"),
        ("spec", "**Adaptive Review Budget (explicit transition):**", "absolute ceiling is `max(current_cap, current_scope_default)`", "native cap authority"),
        ("pr", "Before costly gates,", "`PR_READY` RC2 is not merge authority", "summary native-not-authority"),
    ];
    for (doc, prefix, clause, label) in lines {
        let body = docs
            .iter()
            .find(|(name, _)| name == doc)
            .map(|(_, body)| *body);
        if !body.is_some_and(|body| {
            body.lines()
                .any(|line| line.contains(prefix) && line.contains(clause))
        }) {
            missing.push(*label);
        }
    }
    missing
}

#[test]
fn v299_t021_workflow_activation_and_omission_controls() {
    let root = repo_root();
    let paths = [
        ("ship", "workflows/ship.md"),
        ("research", "workflows/research-ship.md"),
        ("gates", "workflows/references/research-ship-gates.md"),
        ("ship-resume", "workflows/references/ship-resume.md"),
        (
            "research-resume",
            "workflows/references/research-ship-resume.md",
        ),
        ("strategy", "review-loop/strategy.md"),
        ("static", "workflows/references/static-analysis.md"),
        ("spec", "review-loop/spec.md"),
        ("pr", "workflows/references/pr-template.md"),
    ];
    let docs: Vec<_> = paths
        .iter()
        .map(|(name, path)| {
            (
                *name,
                normalize_lf(&fs::read_to_string(root.join(path)).unwrap()),
            )
        })
        .collect();
    fn read_refs<'a>(docs: &'a [(&'a str, String)]) -> Vec<(&'a str, &'a str)> {
        docs.iter()
            .map(|(name, body)| (*name, body.as_str()))
            .collect()
    }
    assert_eq!(
        v299_workflow_activation_missing(&read_refs(&docs)),
        Vec::<&str>::new()
    );
    // Omit one specific binding at a time from a disposable text fixture; no
    // live workflow, state, or reviewer is simulated as having passed.
    for (doc, clause, expected) in [
        (
            "ship",
            "[task ledger](../review-loop/spec.md#ledger-charge-accounting)",
            "ship fast-path ledger",
        ),
        (
            "ship",
            "[Task ledger](../review-loop/spec.md#ledger-charge-accounting) if needed",
            "ship review lineage",
        ),
        (
            "ship",
            "[L1-L5](references/static-analysis.md)",
            "ship lifecycle tiers",
        ),
        (
            "ship",
            "`--expected-scope full` on `recommended_verify_scope=full` independently of size/risk",
            "ship full override",
        ),
        (
            "research",
            "[task ledger](../review-loop/spec.md#ledger-charge-accounting) before review",
            "research review lineage",
        ),
        (
            "ship-resume",
            "[ownership](static-analysis.md) before redispatch",
            "ship resume ownership",
        ),
        (
            "research-resume",
            "[ownership](static-analysis.md) before redispatch",
            "research resume ownership",
        ),
        (
            "static",
            "compatible native parser proof or fresh execution/parse",
            "explicit parser contract",
        ),
        (
            "static",
            "fresh execution/artifact, validated path/lock, no reconstruction",
            "explicit raw artifact",
        ),
        (
            "static",
            "[diagnostic only](../../scripts/README.md#cargo-log-comparison-diagnostic-only)",
            "external parser recovery reference",
        ),
        (
            "static",
            "keep original FAIL/actual child RC/raw logs",
            "external parser original evidence",
        ),
        (
            "static",
            "Not native proof; no valid receipt→rerun minimum required gate",
            "external parser diagnostic boundary",
        ),
        (
            "static",
            "actual full execution evidence and receipt",
            "one actual execution owner",
        ),
        ("static", "canceled CANCELED", "canceled result distinction"),
        (
            "static",
            "Disappeared claim ≠ retry permission; no PID/age reclaim",
            "no abandoned claim bypass",
        ),
        (
            "strategy",
            "[`review-ledger --action init` or resume](spec.md#ledger-charge-accounting)",
            "review strategy lineage",
        ),
        (
            "research",
            "([summary](references/pr-template.md)≠authority)",
            "research summary not authority",
        ),
        (
            "spec",
            "`--target-ref refs/heads/<authorized-branch>`",
            "explicit symbolic ref",
        ),
        ("spec", "dirty precommit task", "dirty precommit task scope"),
        (
            "spec",
            "exact working-tree snapshot",
            "working-tree authority",
        ),
        (
            "spec",
            "clean committed cumulative",
            "clean cumulative symbolic authority",
        ),
        (
            "spec",
            "separate task/campaign ledgers and charges",
            "separate lineage accounting",
        ),
        (
            "spec",
            "no unproved approval transfer",
            "no task approval transfer",
        ),
        (
            "ship",
            "[committed ledger](../review-loop/spec.md#ledger-charge-accounting)",
            "ship committed cumulative ledger",
        ),
        (
            "pr",
            "`PR_READY` RC2 is not merge authority",
            "summary native-not-authority",
        ),
    ] {
        let mut mutant = docs.clone();
        let body = &mut mutant.iter_mut().find(|(name, _)| *name == doc).unwrap().1;
        assert_eq!(
            body.matches(clause).count(),
            1,
            "ambiguous omission: {doc}/{clause}"
        );
        *body = body.replacen(clause, "", 1);
        let missing = v299_workflow_activation_missing(&read_refs(&mutant));
        assert!(missing.contains(&expected), "{doc}/{clause}: {missing:?}");
    }
}

#[test]
fn v2910_t024_worktree_lifecycle_workflow_contract() {
    let root = repo_root();
    let read = |rel: &str| {
        fs::read_to_string(root.join(rel))
            .unwrap()
            .replace("\r\n", "\n")
    };
    for (rel, status) in [
        ("commands/b3-ship.md", "worktree-lifecycle --action status"),
        (
            "adapters/command-skills/b3-ship/SKILL.md",
            "worktree-lifecycle --action status",
        ),
        (
            "commands/b3-research-ship.md",
            "worktree-lifecycle --namespace research-ship --action status",
        ),
        (
            "adapters/command-skills/b3-research-ship/SKILL.md",
            "worktree-lifecycle --namespace research-ship --action status",
        ),
    ] {
        let body = read(rel);
        let lifecycle = body
            .find(status)
            .expect("frontdoor lifecycle status missing");
        assert!(lifecycle < body.find("resolve-run --set-current").unwrap());
        assert!(body.contains("`PREPARED` blocks resume/writes"));
        assert!(body.contains("`status [<run_id>|--all]`/no work item → read-only"));
        assert!(
            !body.contains("b3 guard new-run"),
            "{rel}: blind allocation"
        );
        assert!(body.contains("verify") && body.contains("--set-current"));
    }
    let native = read("scripts/README.md");
    let row = native
        .lines()
        .find(|line| line.starts_with("| `worktree-lifecycle`"))
        .unwrap();
    for token in [
        "status\\|release\\|reuse\\|recover",
        "--expected-token",
        "--expected-head",
        "--expected-branch",
        "--slug",
        "--reason",
        "Parent only, status read-only",
        "../docs/configuration.md#worktree-reuse",
    ] {
        assert!(
            row.contains(token),
            "native lifecycle reference missing {token}"
        );
    }
    let ship = read("workflows/ship.md");
    let research = read("workflows/research-ship.md");
    let (_, ship_entry) = ship.split_once("## Input & Preflight").unwrap();
    let (ship_entry, _) = ship_entry.split_once("## Execution").unwrap();
    let (_, research_entry) = research.split_once("## A. Preflight").unwrap();
    let (research_entry, _) = research_entry.split_once("## B. Plan").unwrap();
    for body in [ship_entry, research_entry] {
        assert!(body.contains("../docs/configuration.md#worktree-reuse"));
        assert!(!body.contains("guard new-run"), "blind allocation bypass");
    }
    for (body, status) in [
        (ship_entry, "worktree-lifecycle --action status"),
        (
            research.as_str(),
            "worktree-lifecycle --namespace research-ship --action status",
        ),
    ] {
        let status_line = body
            .lines()
            .find(|line| line.contains("Status/no work item: read-only"))
            .expect("missing read-only status route");
        assert!(status_line.contains(status));
        assert!(status_line.contains("no allocate/adopt"));
    }
    for (rel, status) in [
        (
            "workflows/references/ship-resume.md",
            "worktree-lifecycle --action status",
        ),
        (
            "workflows/references/research-ship-resume.md",
            "worktree-lifecycle --namespace research-ship --action status",
        ),
    ] {
        let body = read(rel);
        assert!(body.find(status).unwrap() < body.find("--set-current").unwrap());
        assert!(body.contains("`PREPARED`→BLOCKED"));
    }
    assert!(ship_entry.contains("same-branch unfinished"));
    assert!(ship_entry.contains("verify before `--set-current`"));
    assert!(research.contains("`resume [<run_id>]`: [reconcile]"));
    let doc = read("docs/configuration.md");
    let (_, section) = doc.split_once("#### Worktree reuse").unwrap();
    let (section, _) = section.split_once("### 2.2").unwrap();
    for required in [
        "--action status",
        "--action reuse",
        "--action release",
        "--action recover",
        "--expected-token",
        "--expected-head",
        "--expected-branch",
        "wrong-branch resume blocks",
        "clean idle PASS",
        "both namespaces",
        "owner-free first allocation",
        "before reuse",
        "initialization_candidate",
        "pristine allocation",
        "A→B→A",
        "not an authorization",
        "older binaries concurrently",
        "binary lacking the lifecycle guard MUST NOT mutate managed state",
        "Status-only or no clear work item is read-only",
        "`transition=PREPARED` blocks normal resume and writes",
        "explicit validated retry or recovery",
        "caches, dependencies or build outputs",
        "automatically checkout branches",
        "preserve its actual historical status",
    ] {
        assert!(
            section.contains(required),
            "lifecycle guidance missing {required}"
        );
    }
    assert!(read("CHANGELOG.md").contains("## [Unreleased]"));
}

#[test]
fn v2911_r09_t038_evidence_based_completion_contract() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let read = |rel: &str| fs::read_to_string(root.join(rel)).expect(rel);
    let feat = read("workflows/feature-implementation.md");
    assert!(
        feat.contains("`output_ready`")
            && feat.contains("`verified`")
            && feat.contains("`completed`")
            && feat.contains("blocked tasks never halt independent eligible tasks"),
        "T038: workflows/feature-implementation.md must separate output_ready vs verified vs completed"
    );
    let verify_rule = read("rules/verification.md");
    assert!(
        verify_rule.contains("UNKNOWN / INCOMPLETE")
            && verify_rule
                .contains("never claim a check passed unless that check was actually executed"),
        "T038: rules/verification.md must forbid claiming PASS without executed evidence"
    );
    let ship_tpl = read("workflows/references/ship-templates.md");
    assert!(
        ship_tpl.contains("DISPOSITION")
            || ship_tpl.contains("VERIFIED")
            || ship_tpl.contains("BLOCKED"),
        "T038: workflows/references/ship-templates.md must retain structured status vocabulary"
    );
}
