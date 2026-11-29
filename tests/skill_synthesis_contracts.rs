mod common;

use std::fs;
use std::path::Path;
use std::process::Command;

use common::repo_root;

fn extract_frontmatter(raw: &str) -> String {
    let norm = raw.replace("\r\n", "\n");
    let rest = norm
        .strip_prefix("---\n")
        .expect("markdown file missing YAML frontmatter start");
    let end = rest
        .find("\n---")
        .expect("markdown file missing YAML frontmatter end");
    rest[..end].to_string()
}

fn collect_tracked_and_canonical_files(root: &Path) -> Vec<String> {
    let out = Command::new("git")
        .args(["ls-files"])
        .current_dir(root)
        .output()
        .expect("run git ls-files");
    assert!(out.status.success(), "git ls-files failed");
    let mut files: Vec<String> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .collect();

    // Also include newly added untracked canonical files before commit.
    let untracked = Command::new("git")
        .args(["ls-files", "--others", "--exclude-standard"])
        .current_dir(root)
        .output()
        .expect("run git ls-files --others");
    assert!(untracked.status.success(), "git ls-files --others failed");
    files.extend(
        String::from_utf8_lossy(&untracked.stdout)
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned),
    );
    files.sort();
    files.dedup();
    files
}

#[test]
fn synthesis_context_budget_strictly_improves_baseline() {
    let root = repo_root();
    let root_str = root.to_str().expect("repo_root utf8");
    let (report, code) = b3::context::measure_context(root_str, true).expect("measure_context");
    assert_eq!(code, 0, "strict context budget failed:\n{report}");
    assert!(
        report.contains("warnings          : 0"),
        "expected zero warnings:\n{report}"
    );

    let always_line = report
        .lines()
        .find(|l| l.starts_with("always_on_total"))
        .expect("always_on_total line");
    let always_bytes: usize = always_line
        .split(':')
        .nth(1)
        .expect("colon")
        .split_whitespace()
        .next()
        .expect("bytes token")
        .parse()
        .expect("parse always_on_total");
    assert!(
        always_bytes <= 15_000,
        "always_on_total {always_bytes} B exceeds post-synthesis <= 15,000 B target (< 15,674 B baseline)"
    );
}

#[test]
fn zero_retired_keyword_and_zero_cross_command_slash_descriptions() {
    let root = repo_root();
    let forbidden_word = format!("{}{}", "leg", "acy");

    for rel in collect_tracked_and_canonical_files(&root) {
        if rel == "tests/guard_security_and_behavior.rs" {
            continue;
        }
        let full = root.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR));
        if !full.is_file() {
            continue;
        }
        let Ok(raw) = fs::read_to_string(&full) else {
            continue;
        };
        assert!(
            !raw.to_ascii_lowercase().contains(&forbidden_word),
            "file '{rel}' must contain zero '{forbidden_word}' occurrences"
        );
    }

    let mut fm_roots = vec![root.join("commands"), root.join("adapters/command-skills")];
    for entry in fs::read_dir(root.join("skills")).expect("read skills dir") {
        let p = entry.expect("category entry").path();
        if p.is_dir() {
            fm_roots.push(p);
        }
    }
    for dir in fm_roots {
        for entry in fs::read_dir(&dir).expect("read frontmatter root") {
            let p = entry.expect("entry").path();
            let path = if dir == root.join("commands") {
                if !p.is_file()
                    || p.extension().and_then(|e| e.to_str()) != Some("md")
                    || p.file_name().and_then(|n| n.to_str()) == Some("README.md")
                {
                    continue;
                }
                p
            } else {
                let sk = p.join("SKILL.md");
                if !p.is_dir() || !sk.is_file() {
                    continue;
                }
                sk
            };
            let raw = fs::read_to_string(&path).expect("read command/skill");
            let fm = extract_frontmatter(&raw);
            assert!(
                !fm.contains("/b3-"),
                "{} YAML frontmatter must not contain '/b3-' slash mentions:\n{fm}",
                path.display()
            );
        }
    }
}

#[test]
fn synthesis_skills_references_evals_and_provenance_exist() {
    let root = repo_root();

    let required_non_empty = [
        "skills/engineering/performance-engineering/SKILL.md",
        "skills/engineering/performance-engineering/references/benchmark-checklist.md",
        "skills/engineering/planning/references/spec-planning.md",
        "skills/architecture/simplest-correct/references/architecture-checklist.md",
        "skills/backend/ef-core/references/sql-and-migrations.md",
        "skills/backend/api-design/references/reliability-and-idempotency.md",
        "skills/backend/api-security/references/web-and-crypto-threats.md",
        "skills/backend/nodejs-runtime/references/observability.md",
        "evals/skills/performance-engineering/should-trigger/rust-cli-hot-loop-profile.yaml",
        "evals/skills/performance-engineering/should-trigger/sql-latency-ab-benchmark.yaml",
        "evals/skills/performance-engineering/should-not-trigger/cold-config-micro-opt.yaml",
        "evals/skills/performance-engineering/should-not-trigger/pure-extract-refactor.yaml",
        "evals/skills/performance-engineering/near-miss/react-rerender-waterfall.yaml",
        "evals/skills/performance-engineering/near-miss/threejs-draw-call-instancing.yaml",
        "evals/workflows/ship/synthesis-01-trivial-xs-no-spec-artifacts.yaml",
        "evals/workflows/ship/synthesis-02-multi-module-req-traceability.yaml",
        "evals/workflows/ship/synthesis-03-high-risk-authz-negative-reqs.yaml",
        "evals/workflows/ship/synthesis-04-complex-architecture-fitness.yaml",
        "evals/workflows/ship/synthesis-05-performance-profile-ab-benchmark.yaml",
        "evals/workflows/ship/synthesis-06-refactoring-consumer-cleanup.yaml",
        "evals/workflows/ship/synthesis-07-parallel-disjoint-lean-packets.yaml",
        "evals/workflows/ship/synthesis-08-mid-run-req-delta-selective-invalidation.yaml",
        "research/decisions/decision-019-full-system-skill-synthesis.md",
    ];
    for rel in required_non_empty {
        let full = root.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR));
        assert!(full.is_file(), "missing expected synthesis artifact: {rel}");
        let raw = fs::read_to_string(&full).expect("read artifact");
        assert!(
            !raw.trim().is_empty(),
            "synthesis artifact cannot be empty: {rel}"
        );
    }

    let cmp =
        fs::read_to_string(root.join("research/comparisons/full-system-skill-synthesis-2026.md"))
            .expect("read comparison doc");
    for sha in [
        "f2010547121b3351e4923fe467205079e4593a32",
        "bf31e0b5d18a225809daff8c65d2f081d5178c97",
        "22f0b463e7a5e579904dd6211a520321035526f7",
        "c96b5f6552dba32e4492307493ee613581430715",
        "4d5593ed7f5d978ab643800443aad3d8c131d289",
        "56bf97e8f6078bfada4c91c23fcf7c14b6e84a07",
        "fb1be75f5ba572f718a90e1a82dc34f0f543b7fb",
    ] {
        assert!(
            cmp.contains(sha),
            "full-system-skill-synthesis-2026.md missing pinned SHA '{sha}'"
        );
    }
}
