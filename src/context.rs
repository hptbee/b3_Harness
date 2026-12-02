use std::fs;
use std::path::{Path, PathBuf};

use crate::adapters::common::resolve_b3_repo_root_auto;
use crate::error::B3Error;

const MAX_ALWAYS_ON_BYTES: usize = 15_777;

const REQUIRED_DIRS: &[&str] = &["rules/", "skills/", "agents/"];
const REQUIRED_FILES: &[&str] = &[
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
];

fn read_lf_bytes(path: &Path) -> usize {
    match fs::read(path) {
        Ok(bytes) => bytes.iter().filter(|&&b| b != b'\r').count(),
        Err(_) => 0,
    }
}

fn read_lf_raw(path: &Path) -> Option<Vec<u8>> {
    let mut bytes = fs::read(path).ok()?;
    if bytes.contains(&b'\r') {
        bytes.retain(|&b| b != b'\r');
    }
    Some(bytes)
}

fn file_bytes(root: &Path, rel: &str) -> usize {
    read_lf_bytes(&root.join(rel))
}

fn est_tokens(bytes: usize) -> usize {
    (bytes + 2) / 4
}

fn extract_frontmatter_len(lf: &[u8]) -> Option<usize> {
    // Matches `(?s)\A---\n(.*?)\n---(?:\n|\z)`
    if !lf.starts_with(b"---\n") {
        return None;
    }
    // Search for the earliest `\n---` starting from byte 3 for `---\n\n---`
    // or byte 4 for non-empty frontmatter.
    let mut i = 3;
    while i + 4 <= lf.len() {
        if &lf[i..i + 4] == b"\n---" && (i + 4 == lf.len() || lf[i + 4] == b'\n') {
            if i == 3 {
                // `---\n---` has no content line between delimiters; Wait: regex `\A---\n(.*?)\n---`
                // cannot match `---\n---` because `\n` at byte 3 is already consumed by `---\n`.
                i += 1;
                continue;
            }
            return Some(i - 4);
        }
        i += 1;
    }
    None
}

fn collect_skill_files(base: &Path, root: &Path, out: &mut Vec<(String, PathBuf)>) {
    let entries = match fs::read_dir(base) {
        Ok(e) => e,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let meta = match fs::symlink_metadata(&path) {
            Ok(m) if !crate::fs::is_reparse_or_symlink_meta(&m) => m,
            _ => continue,
        };
        if meta.is_dir() {
            collect_skill_files(&path, root, out);
        } else if meta.is_file() && entry.file_name() == "SKILL.md" {
            if let Ok(rel) = path.strip_prefix(root) {
                let rel_slash = rel.to_string_lossy().replace('\\', "/");
                out.push((rel_slash, path));
            }
        }
    }
}

fn yaml_scalar_non_empty(val: &str, rest_lines: &[&str]) -> bool {
    let trimmed = val.trim();
    if trimmed.is_empty() {
        return false;
    }
    if matches!(trimmed, ">" | "|" | ">-" | "|-") {
        for next in rest_lines {
            let trimmed_next = next.trim();
            if trimmed_next.is_empty() {
                continue;
            }
            return next.starts_with(' ') || next.starts_with('\t');
        }
        return false;
    }
    let unquoted = if (trimmed.starts_with('"') && trimmed.ends_with('"') && trimmed.len() >= 2)
        || (trimmed.starts_with('\'') && trimmed.ends_with('\'') && trimmed.len() >= 2)
    {
        &trimmed[1..trimmed.len() - 1]
    } else {
        trimmed
    };
    !unquoted.trim().is_empty()
}

fn validate_skill_frontmatter(fm_text: &str) -> (bool, bool) {
    let lines: Vec<&str> = fm_text.lines().collect();
    let mut has_name = false;
    let mut has_description = false;
    for (idx, line) in lines.iter().enumerate() {
        if let Some(val) = line.strip_prefix("name:") {
            if yaml_scalar_non_empty(val, &lines[idx + 1..]) {
                has_name = true;
            }
        } else if let Some(val) = line.strip_prefix("description:") {
            if yaml_scalar_non_empty(val, &lines[idx + 1..]) {
                has_description = true;
            }
        }
    }
    (has_name, has_description)
}

fn check_required_paths(repo_root: &Path, warnings: &mut Vec<String>) {
    for rel in REQUIRED_DIRS {
        let p = repo_root.join(rel.trim_end_matches('/'));
        if !p.is_dir() {
            warnings.push(format!("missing required file/dir: {rel}"));
        }
    }
    for rel in REQUIRED_FILES {
        if !repo_root.join(rel).is_file() {
            warnings.push(format!("missing required file/dir: {rel}"));
        }
    }
}

/// Computes the exact B3 Context Budget Report and warnings for native
/// `b3 context measure --strict`.
pub fn measure_context(repo_root_raw: &str, strict: bool) -> Result<(String, i32), B3Error> {
    let repo_root = resolve_b3_repo_root_auto(repo_root_raw)?;
    let mut warnings: Vec<String> = Vec::new();
    check_required_paths(&repo_root, &mut warnings);

    let agents_bytes = file_bytes(&repo_root, "AGENTS.md");
    if agents_bytes > 3600 {
        warnings.push(format!("AGENTS.md ({agents_bytes} B > 3600 B)"));
    }

    let mut rules_bytes = 0usize;
    if let Ok(entries) = fs::read_dir(repo_root.join("rules")) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() && path.extension().and_then(|e| e.to_str()) == Some("md") {
                rules_bytes += read_lf_bytes(&path);
            }
        }
    }

    let mut skill_files: Vec<(String, PathBuf)> = Vec::new();
    for dir in ["skills", "adapters/command-skills"] {
        let p = repo_root.join(dir);
        if p.exists() {
            collect_skill_files(&p, &repo_root, &mut skill_files);
        }
    }
    skill_files.sort_by(|a, b| a.0.cmp(&b.0));

    let mut fm_total_bytes = 0usize;
    let mut max_fm_bytes = 0usize;
    let mut max_fm_file = String::new();
    let mut max_skill_bytes = 0usize;
    let mut max_skill_file = String::new();
    let mut skill_bytes_map: std::collections::HashMap<String, usize> =
        std::collections::HashMap::with_capacity(skill_files.len());

    for (rel, full_path) in &skill_files {
        let lf = read_lf_raw(full_path).unwrap_or_default();
        let sb = lf.len();
        skill_bytes_map.insert(rel.clone(), sb);
        if sb > max_skill_bytes {
            max_skill_bytes = sb;
            max_skill_file = rel.clone();
        }
        if sb > 4000 {
            warnings.push(format!("{rel} ({sb} B > 4000 B)"));
        }
        if let Some(fm_len) = extract_frontmatter_len(&lf) {
            fm_total_bytes += fm_len;
            if fm_len > max_fm_bytes {
                max_fm_bytes = fm_len;
                max_fm_file = rel.clone();
            }
            if fm_len > 280 {
                warnings.push(format!("{rel} frontmatter ({fm_len} B > 280 B)"));
            }
            let fm_text = String::from_utf8_lossy(&lf[4..4 + fm_len]);
            let (has_name, has_desc) = validate_skill_frontmatter(&fm_text);
            if !has_name {
                warnings.push(format!("{rel} frontmatter missing non-empty name:"));
            }
            if !has_desc {
                warnings.push(format!("{rel} frontmatter missing non-empty description:"));
            }
        } else {
            warnings.push(format!("{rel} missing YAML frontmatter"));
        }
    }

    let always_on_bytes = agents_bytes + rules_bytes + fm_total_bytes;
    if always_on_bytes > MAX_ALWAYS_ON_BYTES {
        warnings.push(format!(
            "always_on_total ({always_on_bytes} B > {MAX_ALWAYS_ON_BYTES} B)"
        ));
    }

    let wf_ship_bytes = file_bytes(&repo_root, "workflows/ship.md");
    if wf_ship_bytes > 9500 {
        warnings.push(format!("workflows/ship.md ({wf_ship_bytes} B > 9500 B)"));
    }
    let ship_core_bytes = wf_ship_bytes + file_bytes(&repo_root, "commands/b3-ship.md");

    let ship_refs_bytes = file_bytes(&repo_root, "workflows/references/ship-templates.md")
        + file_bytes(&repo_root, "workflows/references/ship-resume.md");
    if ship_refs_bytes > 6000 {
        warnings.push(format!(
            "workflows/references/ship-{{templates,resume}}.md ({ship_refs_bytes} B > 6000 B)"
        ));
    }

    let wf_rs_bytes = file_bytes(&repo_root, "workflows/research-ship.md");
    if wf_rs_bytes > 9500 {
        warnings.push(format!(
            "workflows/research-ship.md ({wf_rs_bytes} B > 9500 B)"
        ));
    }
    let rs_core_bytes = wf_rs_bytes + file_bytes(&repo_root, "commands/b3-research-ship.md");

    let rs_refs_bytes = file_bytes(
        &repo_root,
        "workflows/references/research-ship-templates.md",
    ) + file_bytes(&repo_root, "workflows/references/research-ship-resume.md")
        + file_bytes(&repo_root, "workflows/references/research-ship-gates.md");
    if rs_refs_bytes > 12000 {
        warnings.push(format!(
            "workflows/references/research-ship-{{templates,resume,gates}}.md ({rs_refs_bytes} B > 12000 B)"
        ));
    }

    let ctx_route_bytes = file_bytes(&repo_root, "workflows/references/context-routing.md");
    if ctx_route_bytes > 3000 {
        warnings.push(format!(
            "workflows/references/context-routing.md ({ctx_route_bytes} B > 3000 B)"
        ));
    }

    let disp_naming_bytes = file_bytes(&repo_root, "workflows/references/dispatch-naming.md");
    if disp_naming_bytes > 9200 {
        warnings.push(format!(
            "workflows/references/dispatch-naming.md ({disp_naming_bytes} B > 9200 B)"
        ));
    }

    let rl_strategy_bytes = file_bytes(&repo_root, "review-loop/strategy.md");
    if rl_strategy_bytes > 5200 {
        warnings.push(format!(
            "review-loop/strategy.md ({rl_strategy_bytes} B > 5200 B)"
        ));
    }

    let mut agent_roles_bytes = 0usize;
    let mut agent_role_count = 0usize;
    let mut rev_agent_bytes = 0usize;
    let mut fixer_agent_bytes = 0usize;
    if let Ok(entries) = fs::read_dir(repo_root.join("agents")) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() && path.extension().and_then(|e| e.to_str()) == Some("md") {
                let fname = path.file_name().and_then(|n| n.to_str());
                if fname != Some("README.md") {
                    let b = read_lf_bytes(&path);
                    agent_role_count += 1;
                    agent_roles_bytes += b;
                    if fname == Some("b3-reviewer.md") {
                        rev_agent_bytes = b;
                    } else if fname == Some("b3-fixer.md") {
                        fixer_agent_bytes = b;
                    }
                }
            }
        }
    }
    if agent_roles_bytes > 8500 {
        warnings.push(format!(
            "agents/*.md roles ({agent_roles_bytes} B > 8500 B)"
        ));
    }

    let cached_skill_bytes = |rel: &str| -> usize {
        skill_bytes_map
            .get(rel)
            .copied()
            .unwrap_or_else(|| file_bytes(&repo_root, rel))
    };
    let cr_skill_bytes = cached_skill_bytes("skills/engineering/code-review/SKILL.md");
    let rev_tpl_bytes = file_bytes(
        &repo_root,
        "skills/engineering/code-review/references/review-template.md",
    );
    let review_delta_bytes = rev_agent_bytes;
    let rev_iter_subag_bytes = rev_agent_bytes + fixer_agent_bytes;
    let plan_cmd_bytes = file_bytes(&repo_root, "commands/b3-plan.md")
        + cached_skill_bytes("skills/engineering/planning/SKILL.md");
    let impl_cmd_bytes = file_bytes(&repo_root, "commands/b3-implement.md")
        + cached_skill_bytes("skills/engineering/problem-solving/SKILL.md");
    let debug_cmd_bytes = file_bytes(&repo_root, "commands/b3-debug.md")
        + cached_skill_bytes("skills/engineering/debugging/SKILL.md");
    let review_cmd_bytes = file_bytes(&repo_root, "commands/b3-review.md") + cr_skill_bytes;
    let standalone_rev_all_bytes = review_cmd_bytes + rev_tpl_bytes;
    let research_cmd_bytes = file_bytes(&repo_root, "commands/b3-research.md");
    let baseline_audit_bytes = file_bytes(
        &repo_root,
        "skills/engineering/code-review/references/baseline-audit.md",
    );
    let audit_cmd_bytes =
        file_bytes(&repo_root, "commands/b3-audit.md") + cr_skill_bytes + baseline_audit_bytes;
    let refactor_cmd_bytes = file_bytes(&repo_root, "commands/b3-refactor.md")
        + cached_skill_bytes("skills/engineering/refactoring/SKILL.md");
    let verify_cmd_bytes = file_bytes(&repo_root, "commands/b3-verify.md")
        + cached_skill_bytes("skills/engineering/verification/SKILL.md");
    let pr_fb_skill_bytes = cached_skill_bytes("skills/engineering/pr-feedback/SKILL.md");
    let pr_fb_refs_bytes = file_bytes(
        &repo_root,
        "skills/engineering/pr-feedback/references/reply-template.md",
    ) + file_bytes(
        &repo_root,
        "skills/engineering/pr-feedback/references/thread-lifecycle.md",
    ) + file_bytes(
        &repo_root,
        "skills/engineering/pr-feedback/references/github-adapter.md",
    );
    let rl_hier_file_bytes = file_bytes(&repo_root, "review-loop/hierarchical.md");
    let rl_op_bytes =
        rl_strategy_bytes + file_bytes(&repo_root, "commands/b3-review-loop.md") + rev_agent_bytes;
    let rl_hier_bytes = rl_op_bytes + rl_hier_file_bytes;
    let rl_all_bytes = file_bytes(&repo_root, "review-loop/spec.md")
        + rl_strategy_bytes
        + file_bytes(&repo_root, "review-loop/sizing.md")
        + file_bytes(&repo_root, "review-loop/models.md")
        + rl_hier_file_bytes;

    let mut lines = Vec::with_capacity(20);
    lines.push("=== B3 Context Budget Report ===".to_string());
    lines.push(format!(
        "always_on_total   : {:6} B (~{:4} tok)  [AGENTS.md={} B, rules={} B, {} skill frontmatters={} B]",
        always_on_bytes,
        est_tokens(always_on_bytes),
        agents_bytes,
        rules_bytes,
        skill_files.len(),
        fm_total_bytes
    ));
    lines.push(format!(
        "ship_core_load    : {:6} B (~{:4} tok)  [ship.md={} B + commands/b3-ship.md]",
        ship_core_bytes,
        est_tokens(ship_core_bytes),
        wf_ship_bytes
    ));
    lines.push(format!(
        "ship_refs_load    : {:6} B (~{:4} tok)  [ship-templates.md + ship-resume.md]",
        ship_refs_bytes,
        est_tokens(ship_refs_bytes)
    ));
    lines.push(format!(
        "research_ship_core: {:6} B (~{:4} tok)  [research-ship.md={} B + commands/b3-research-ship.md]",
        rs_core_bytes,
        est_tokens(rs_core_bytes),
        wf_rs_bytes
    ));
    lines.push(format!(
        "research_ship_refs: {:6} B (~{:4} tok)  [research-ship-{{templates,resume,gates}}.md]",
        rs_refs_bytes,
        est_tokens(rs_refs_bytes)
    ));
    lines.push(format!(
        "context_routing   : {:6} B (~{:4} tok)  [workflows/references/context-routing.md (on-demand)]",
        ctx_route_bytes,
        est_tokens(ctx_route_bytes)
    ));
    lines.push(format!(
        "dispatch_naming   : {:6} B (~{:4} tok)  [workflows/references/dispatch-naming.md (on-demand)]",
        disp_naming_bytes,
        est_tokens(disp_naming_bytes)
    ));
    lines.push(format!(
        "review_loop_op    : {:6} B (~{:4} tok)  [strategy={} B + cmd + reviewer={} B]",
        rl_op_bytes,
        est_tokens(rl_op_bytes),
        rl_strategy_bytes,
        rev_agent_bytes
    ));
    lines.push(format!(
        "review_hier_load  : {:6} B (~{:4} tok)  [review_loop_op + hierarchical.md (L/XL/XXL on demand)]",
        rl_hier_bytes,
        est_tokens(rl_hier_bytes)
    ));
    lines.push(format!(
        "review_delta_load : {:6} B (~{:4} tok)  [b3-reviewer.md (self-contained)]",
        review_delta_bytes,
        est_tokens(review_delta_bytes)
    ));
    lines.push(format!(
        "review_iter_subag : {:6} B (~{:4} tok)  [b3-reviewer.md + b3-fixer.md (self-contained loop iter)]",
        rev_iter_subag_bytes,
        est_tokens(rev_iter_subag_bytes)
    ));
    lines.push(format!(
        "standalone_cmds   : plan={plan_cmd_bytes} B, impl={impl_cmd_bytes} B, debug={debug_cmd_bytes} B, research={research_cmd_bytes} B, audit={audit_cmd_bytes} B, review={review_cmd_bytes} B, refactor={refactor_cmd_bytes} B, verify={verify_cmd_bytes} B"
    ));
    lines.push(format!(
        "standalone_rev_all: {:6} B (~{:4} tok)  [cmd + code-review/SKILL.md + review-template.md]",
        standalone_rev_all_bytes,
        est_tokens(standalone_rev_all_bytes)
    ));
    let pr_fb_all = pr_fb_skill_bytes + pr_fb_refs_bytes;
    lines.push(format!(
        "pr_feedback_load  : {:6} B (~{:4} tok)  [pr-feedback/SKILL.md={} B + refs={} B (on-demand)]",
        pr_fb_all,
        est_tokens(pr_fb_all),
        pr_fb_skill_bytes,
        pr_fb_refs_bytes
    ));
    lines.push(format!(
        "review_loop_all   : {:6} B (~{:4} tok)  [spec+strategy+sizing+models+hierarchical (reference-only)]",
        rl_all_bytes,
        est_tokens(rl_all_bytes)
    ));
    lines.push(format!(
        "agents_roles_total: {:6} B (~{:4} tok)  [{agent_role_count} runtime subagent roles excl. README.md]",
        agent_roles_bytes,
        est_tokens(agent_roles_bytes)
    ));
    lines.push(format!(
        "max_skill_file    : {:6} B  ({max_skill_file})",
        max_skill_bytes
    ));
    lines.push(format!(
        "max_frontmatter   : {:6} B  ({max_fm_file})",
        max_fm_bytes
    ));
    lines.push("telemetry_scope   : static_file_bytes_only (runtime_tokens=UNKNOWN)".to_string());

    let exit_code = if !warnings.is_empty() {
        lines.push(format!("warnings          : {}", warnings.len()));
        for w in &warnings {
            lines.push(format!("  - {w}"));
        }
        if strict {
            1
        } else {
            0
        }
    } else {
        lines.push("warnings          : 0".to_string());
        0
    };

    Ok((lines.join("\n") + "\n", exit_code))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static CTX_TEST_SEQ: AtomicU64 = AtomicU64::new(0);

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(prefix: &str) -> Self {
            let seq = CTX_TEST_SEQ.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir()
                .join(format!("b3-ctx-unit-{prefix}-{}-{seq}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("create temp dir");
            Self { path }
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    fn write_file(root: &Path, rel: &str, body: &str) {
        let full = root.join(rel);
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent).expect("create parent");
        }
        fs::write(&full, body).expect("write file");
    }

    fn seed_valid_layout(root: &Path) {
        for dir in REQUIRED_DIRS {
            fs::create_dir_all(root.join(dir.trim_end_matches('/'))).expect("create req dir");
        }
        for file in REQUIRED_FILES {
            write_file(root, file, "# doc\n");
        }
        write_file(root, "rules/core.md", "# rules\n");
        write_file(
            root,
            "skills/sample/SKILL.md",
            "---\nname: sample\ndescription: \"Valid sample skill.\"\n---\n\n# Sample\n",
        );
    }

    #[test]
    fn valid_layout_reports_telemetry_scope_and_passes_strict() {
        let tmp = TempDir::new("valid");
        seed_valid_layout(&tmp.path);
        let root_s = tmp.path.to_str().expect("utf8 path");
        let (report, code) = measure_context(root_s, true).expect("measure_context");
        assert_eq!(code, 0, "expected strict pass:\n{report}");
        assert!(report.contains("warnings          : 0"), "{report}");
        assert!(
            report.contains("telemetry_scope   : static_file_bytes_only (runtime_tokens=UNKNOWN)"),
            "{report}"
        );
    }

    #[test]
    fn missing_required_file_and_dir_warn_and_fail_strict() {
        let tmp = TempDir::new("missing-req");
        seed_valid_layout(&tmp.path);
        fs::remove_file(tmp.path.join("workflows/references/context-routing.md")).unwrap();
        fs::remove_file(tmp.path.join("agents/b3-fixer.md")).unwrap();
        fs::remove_dir_all(tmp.path.join("rules")).unwrap();

        let root_s = tmp.path.to_str().expect("utf8 path");
        let (report, code) = measure_context(root_s, true).expect("measure_context");
        assert_eq!(
            code, 1,
            "missing required targets must fail --strict:\n{report}"
        );
        assert!(
            report.contains("missing required file/dir: workflows/references/context-routing.md"),
            "{report}"
        );
        assert!(
            report.contains("missing required file/dir: agents/b3-fixer.md"),
            "{report}"
        );
        assert!(
            report.contains("missing required file/dir: rules/"),
            "{report}"
        );

        let (_report_nonstrict, code_ns) =
            measure_context(root_s, false).expect("measure_context non-strict");
        assert_eq!(code_ns, 0);
    }

    #[test]
    fn malformed_or_missing_skill_frontmatter_warns_and_fails_strict() {
        let tmp = TempDir::new("bad-fm");
        seed_valid_layout(&tmp.path);
        write_file(&tmp.path, "skills/no-fm/SKILL.md", "# No frontmatter\n");
        write_file(
            &tmp.path,
            "skills/empty-fields/SKILL.md",
            "---\nname: \"\"\ndescription:   \n---\n\n# Empty\n",
        );

        let root_s = tmp.path.to_str().expect("utf8 path");
        let (report, code) = measure_context(root_s, true).expect("measure_context");
        assert_eq!(
            code, 1,
            "bad SKILL.md frontmatter must fail --strict:\n{report}"
        );
        assert!(
            report.contains("skills/no-fm/SKILL.md missing YAML frontmatter"),
            "{report}"
        );
        assert!(
            report.contains("skills/empty-fields/SKILL.md frontmatter missing non-empty name:"),
            "{report}"
        );
        assert!(
            report.contains(
                "skills/empty-fields/SKILL.md frontmatter missing non-empty description:"
            ),
            "{report}"
        );
    }

    #[test]
    fn aggregate_always_on_cap_failure_fails_strict() {
        let tmp = TempDir::new("always-on-cap");
        seed_valid_layout(&tmp.path);
        let big_rules = "r".repeat(16_000);
        write_file(&tmp.path, "rules/core.md", &big_rules);

        let root_s = tmp.path.to_str().expect("utf8 path");
        let (report, code) = measure_context(root_s, true).expect("measure_context");
        assert_eq!(
            code, 1,
            "always_on cap exceeded must fail --strict:\n{report}"
        );
        assert!(
            report.contains("always_on_total (")
                && report.contains(&format!("> {MAX_ALWAYS_ON_BYTES} B)")),
            "{report}"
        );
    }
}
