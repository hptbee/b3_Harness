use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};

use crate::error::{fail, B3Error};
use crate::fs::{
    expand_windows_long_existing_prefix, has_control_chars, has_reparse_in_path_steps,
    is_reparse_or_symlink_meta, is_unc_or_network_path, normalize_repo_root,
    resolve_b3_repo_root_auto, strip_windows_verbatim_prefix, test_safe_repo_path_segments,
};
use crate::json::JsonValue;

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

fn read_lf_bytes_checked(path: &Path) -> std::io::Result<usize> {
    let bytes = fs::read(path)?;
    Ok(bytes.iter().filter(|&&b| b != b'\r').count())
}

fn read_lf_raw(path: &Path) -> std::io::Result<Vec<u8>> {
    let mut bytes = fs::read(path)?;
    if bytes.contains(&b'\r') {
        bytes.retain(|&b| b != b'\r');
    }
    Ok(bytes)
}

fn file_bytes_checked(root: &Path, rel: &str, warnings: &mut Vec<String>) -> usize {
    if !crate::fs::test_no_reparse_segments(root, rel) {
        warnings.push(format!("{rel}: symlink/reparse rejected"));
        return 0;
    }
    let path = root.join(rel);
    match fs::symlink_metadata(&path) {
        Ok(meta) if is_reparse_or_symlink_meta(&meta) => {
            warnings.push(format!("{rel}: symlink/reparse rejected"));
            0
        }
        Ok(meta) if meta.is_file() => match read_lf_bytes_checked(&path) {
            Ok(b) => b,
            Err(e) => {
                warnings.push(format!("{rel}: read failed ({e})"));
                0
            }
        },
        Ok(_) => 0,
        Err(e) if e.kind() == ErrorKind::NotFound => 0,
        Err(e) => {
            warnings.push(format!("{rel}: cannot stat ({e})"));
            0
        }
    }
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

fn collect_skill_files(
    base: &Path,
    root: &Path,
    out: &mut Vec<(String, PathBuf)>,
    warnings: &mut Vec<String>,
) {
    let entries = match fs::read_dir(base) {
        Ok(e) => e,
        Err(e) => {
            let rel = base
                .strip_prefix(root)
                .map(|r| r.to_string_lossy().replace('\\', "/"))
                .unwrap_or_else(|_| base.display().to_string());
            warnings.push(format!("{rel}: cannot read dir ({e})"));
            return;
        }
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let rel_slash = path
            .strip_prefix(root)
            .map(|r| r.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|_| path.display().to_string());
        let meta = match fs::symlink_metadata(&path) {
            Ok(m) if is_reparse_or_symlink_meta(&m) => {
                warnings.push(format!("{rel_slash}: symlink/reparse rejected"));
                continue;
            }
            Ok(m) => m,
            Err(e) => {
                warnings.push(format!("{rel_slash}: cannot stat ({e})"));
                continue;
            }
        };
        if meta.is_dir() {
            collect_skill_files(&path, root, out, warnings);
        } else if meta.is_file() && entry.file_name() == "SKILL.md" {
            out.push((rel_slash, path));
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
        let trimmed = rel.trim_end_matches('/');
        if !crate::fs::test_no_reparse_segments(repo_root, trimmed) {
            warnings.push(format!("{rel}: symlink/reparse rejected"));
            continue;
        }
        let p = repo_root.join(trimmed);
        match fs::symlink_metadata(&p) {
            Ok(meta) if is_reparse_or_symlink_meta(&meta) => {
                warnings.push(format!("{rel}: symlink/reparse rejected"));
            }
            Ok(meta) if meta.is_dir() => {}
            _ => warnings.push(format!("missing required file/dir: {rel}")),
        }
    }
    for rel in REQUIRED_FILES {
        if !crate::fs::test_no_reparse_segments(repo_root, rel) {
            warnings.push(format!("{rel}: symlink/reparse rejected"));
            continue;
        }
        let p = repo_root.join(rel);
        match fs::symlink_metadata(&p) {
            Ok(meta) if is_reparse_or_symlink_meta(&meta) => {
                warnings.push(format!("{rel}: symlink/reparse rejected"));
            }
            Ok(meta) if meta.is_file() => {}
            _ => warnings.push(format!("missing required file/dir: {rel}")),
        }
    }
}

/// Computes the exact B3 Context Budget Report and warnings for native
/// `b3 context measure --strict`.
pub fn measure_context(repo_root_raw: &str, strict: bool) -> Result<(String, i32), B3Error> {
    let repo_root = resolve_b3_repo_root_auto(repo_root_raw)?;
    let mut warnings: Vec<String> = Vec::new();
    check_required_paths(&repo_root, &mut warnings);

    let agents_bytes = file_bytes_checked(&repo_root, "AGENTS.md", &mut warnings);
    if agents_bytes > 3600 {
        warnings.push(format!("AGENTS.md ({agents_bytes} B > 3600 B)"));
    }

    let mut rules_bytes = 0usize;
    match fs::read_dir(repo_root.join("rules")) {
        Ok(entries) => {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) != Some("md") {
                    continue;
                }
                let name = entry.file_name().to_string_lossy().to_string();
                match fs::symlink_metadata(&path) {
                    Ok(meta) if is_reparse_or_symlink_meta(&meta) => {
                        warnings.push(format!("rules/{name}: symlink/reparse rejected"));
                    }
                    Ok(meta) if meta.is_file() => match read_lf_bytes_checked(&path) {
                        Ok(b) => rules_bytes += b,
                        Err(e) => warnings.push(format!("rules/{name}: read failed ({e})")),
                    },
                    Ok(_) => {}
                    Err(e) => warnings.push(format!("rules/{name}: cannot stat ({e})")),
                }
            }
        }
        Err(e) if repo_root.join("rules").is_dir() => {
            warnings.push(format!("rules/: cannot read dir ({e})"));
        }
        Err(_) => {}
    }

    let mut skill_files: Vec<(String, PathBuf)> = Vec::new();
    for dir in ["skills", "adapters/command-skills"] {
        if !crate::fs::test_no_reparse_segments(&repo_root, dir) {
            warnings.push(format!("{dir}: symlink/reparse rejected"));
            continue;
        }
        let p = repo_root.join(dir);
        match fs::symlink_metadata(&p) {
            Ok(m) if is_reparse_or_symlink_meta(&m) => {
                warnings.push(format!("{dir}: symlink/reparse rejected"));
            }
            Ok(m) if m.is_dir() => {
                collect_skill_files(&p, &repo_root, &mut skill_files, &mut warnings);
            }
            _ => {}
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
        let lf = match read_lf_raw(full_path) {
            Ok(b) => b,
            Err(e) => {
                warnings.push(format!("{rel}: read failed ({e})"));
                continue;
            }
        };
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

    fn check_cap(warnings: &mut Vec<String>, label: &str, bytes: usize, limit: usize) {
        if bytes > limit {
            warnings.push(format!("{label} ({bytes} B > {limit} B)"));
        }
    }

    let always_on_bytes = agents_bytes + rules_bytes + fm_total_bytes;
    check_cap(
        &mut warnings,
        "always_on_total",
        always_on_bytes,
        MAX_ALWAYS_ON_BYTES,
    );

    let wf_ship_bytes = file_bytes_checked(&repo_root, "workflows/ship.md", &mut warnings);
    check_cap(&mut warnings, "workflows/ship.md", wf_ship_bytes, 9500);
    let ship_core_bytes =
        wf_ship_bytes + file_bytes_checked(&repo_root, "commands/b3-ship.md", &mut warnings);

    let ship_refs_bytes = file_bytes_checked(
        &repo_root,
        "workflows/references/ship-templates.md",
        &mut warnings,
    ) + file_bytes_checked(
        &repo_root,
        "workflows/references/ship-resume.md",
        &mut warnings,
    );
    check_cap(
        &mut warnings,
        "workflows/references/ship-{templates,resume}.md",
        ship_refs_bytes,
        6000,
    );

    let wf_rs_bytes = file_bytes_checked(&repo_root, "workflows/research-ship.md", &mut warnings);
    check_cap(
        &mut warnings,
        "workflows/research-ship.md",
        wf_rs_bytes,
        9500,
    );
    let rs_core_bytes =
        wf_rs_bytes + file_bytes_checked(&repo_root, "commands/b3-research-ship.md", &mut warnings);

    let rs_refs_bytes = file_bytes_checked(
        &repo_root,
        "workflows/references/research-ship-templates.md",
        &mut warnings,
    ) + file_bytes_checked(
        &repo_root,
        "workflows/references/research-ship-resume.md",
        &mut warnings,
    ) + file_bytes_checked(
        &repo_root,
        "workflows/references/research-ship-gates.md",
        &mut warnings,
    );
    check_cap(
        &mut warnings,
        "workflows/references/research-ship-{templates,resume,gates}.md",
        rs_refs_bytes,
        12000,
    );

    let ctx_route_bytes = file_bytes_checked(
        &repo_root,
        "workflows/references/context-routing.md",
        &mut warnings,
    );
    check_cap(
        &mut warnings,
        "workflows/references/context-routing.md",
        ctx_route_bytes,
        3000,
    );

    let disp_naming_bytes = file_bytes_checked(
        &repo_root,
        "workflows/references/dispatch-naming.md",
        &mut warnings,
    );
    check_cap(
        &mut warnings,
        "workflows/references/dispatch-naming.md",
        disp_naming_bytes,
        9200,
    );

    let rl_strategy_bytes =
        file_bytes_checked(&repo_root, "review-loop/strategy.md", &mut warnings);
    check_cap(
        &mut warnings,
        "review-loop/strategy.md",
        rl_strategy_bytes,
        5200,
    );

    let mut agent_roles_bytes = 0usize;
    let mut agent_role_count = 0usize;
    let mut rev_agent_bytes = 0usize;
    let mut fixer_agent_bytes = 0usize;
    match fs::read_dir(repo_root.join("agents")) {
        Ok(entries) => {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) != Some("md") {
                    continue;
                }
                let fname = path.file_name().and_then(|n| n.to_str());
                if fname == Some("README.md") {
                    continue;
                }
                let name = entry.file_name().to_string_lossy().to_string();
                match fs::symlink_metadata(&path) {
                    Ok(meta) if is_reparse_or_symlink_meta(&meta) => {
                        warnings.push(format!("agents/{name}: symlink/reparse rejected"));
                    }
                    Ok(meta) if meta.is_file() => match read_lf_bytes_checked(&path) {
                        Ok(b) => {
                            agent_role_count += 1;
                            agent_roles_bytes += b;
                            if fname == Some("b3-reviewer.md") {
                                rev_agent_bytes = b;
                            } else if fname == Some("b3-fixer.md") {
                                fixer_agent_bytes = b;
                            }
                        }
                        Err(e) => warnings.push(format!("agents/{name}: read failed ({e})")),
                    },
                    Ok(_) => {}
                    Err(e) => warnings.push(format!("agents/{name}: cannot stat ({e})")),
                }
            }
        }
        Err(e) if repo_root.join("agents").is_dir() => {
            warnings.push(format!("agents/: cannot read dir ({e})"));
        }
        Err(_) => {}
    }
    if agent_roles_bytes > 10800 {
        warnings.push(format!(
            "agents/*.md roles ({agent_roles_bytes} B > 10800 B)"
        ));
    }

    let mut cached_skill_bytes = |rel: &str| -> usize {
        skill_bytes_map
            .get(rel)
            .copied()
            .unwrap_or_else(|| file_bytes_checked(&repo_root, rel, &mut warnings))
    };
    let cr_skill_bytes = cached_skill_bytes("skills/engineering/code-review/SKILL.md");
    let plan_skill_bytes = cached_skill_bytes("skills/engineering/planning/SKILL.md");
    let impl_skill_bytes = cached_skill_bytes("skills/engineering/problem-solving/SKILL.md");
    let debug_skill_bytes = cached_skill_bytes("skills/engineering/debugging/SKILL.md");
    let refactor_skill_bytes = cached_skill_bytes("skills/engineering/refactoring/SKILL.md");
    let verify_skill_bytes = cached_skill_bytes("skills/engineering/verification/SKILL.md");
    let pr_fb_skill_bytes = cached_skill_bytes("skills/engineering/pr-feedback/SKILL.md");
    let rev_tpl_bytes = file_bytes_checked(
        &repo_root,
        "skills/engineering/code-review/references/review-template.md",
        &mut warnings,
    );
    let review_delta_bytes = rev_agent_bytes;
    let rev_iter_subag_bytes = rev_agent_bytes + fixer_agent_bytes;
    let plan_cmd_bytes =
        file_bytes_checked(&repo_root, "commands/b3-plan.md", &mut warnings) + plan_skill_bytes;
    let impl_cmd_bytes = file_bytes_checked(&repo_root, "commands/b3-implement.md", &mut warnings)
        + impl_skill_bytes;
    let debug_cmd_bytes =
        file_bytes_checked(&repo_root, "commands/b3-debug.md", &mut warnings) + debug_skill_bytes;
    let review_cmd_bytes =
        file_bytes_checked(&repo_root, "commands/b3-review.md", &mut warnings) + cr_skill_bytes;
    let standalone_rev_all_bytes = review_cmd_bytes + rev_tpl_bytes;
    let research_cmd_bytes =
        file_bytes_checked(&repo_root, "commands/b3-research.md", &mut warnings);
    let baseline_audit_bytes = file_bytes_checked(
        &repo_root,
        "skills/engineering/code-review/references/baseline-audit.md",
        &mut warnings,
    );
    let audit_cmd_bytes = file_bytes_checked(&repo_root, "commands/b3-audit.md", &mut warnings)
        + cr_skill_bytes
        + baseline_audit_bytes;
    let refactor_cmd_bytes =
        file_bytes_checked(&repo_root, "commands/b3-refactor.md", &mut warnings)
            + refactor_skill_bytes;
    let verify_cmd_bytes =
        file_bytes_checked(&repo_root, "commands/b3-verify.md", &mut warnings) + verify_skill_bytes;
    let pr_fb_refs_bytes = file_bytes_checked(
        &repo_root,
        "skills/engineering/pr-feedback/references/reply-template.md",
        &mut warnings,
    ) + file_bytes_checked(
        &repo_root,
        "skills/engineering/pr-feedback/references/thread-lifecycle.md",
        &mut warnings,
    ) + file_bytes_checked(
        &repo_root,
        "skills/engineering/pr-feedback/references/github-adapter.md",
        &mut warnings,
    );
    let rl_hier_file_bytes =
        file_bytes_checked(&repo_root, "review-loop/hierarchical.md", &mut warnings);
    let rl_op_bytes = rl_strategy_bytes
        + file_bytes_checked(&repo_root, "commands/b3-review-loop.md", &mut warnings)
        + rev_agent_bytes;
    let rl_hier_bytes = rl_op_bytes + rl_hier_file_bytes;
    let rl_all_bytes = file_bytes_checked(&repo_root, "review-loop/spec.md", &mut warnings)
        + rl_strategy_bytes
        + file_bytes_checked(&repo_root, "review-loop/sizing.md", &mut warnings)
        + file_bytes_checked(&repo_root, "review-loop/models.md", &mut warnings)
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

/// Target host for native instruction precedence & deduplication (`b3 context resolve --host`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ContextHost {
    #[default]
    Auto,
    Cursor,
    Codex,
    Claude,
    Antigravity,
}

impl ContextHost {
    pub fn parse(raw: &str) -> Result<Self, B3Error> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "" | "auto" => Ok(Self::Auto),
            "cursor" => Ok(Self::Cursor),
            "codex" => Ok(Self::Codex),
            "claude" => Ok(Self::Claude),
            "antigravity" => Ok(Self::Antigravity),
            other => Err(fail(
                format!(
                    "CONTEXT_RESOLVE_FAIL: unsupported --host '{other}' (expected auto|cursor|codex|claude|antigravity)"
                ),
                1,
            )),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Cursor => "cursor",
            Self::Codex => "codex",
            Self::Claude => "claude",
            Self::Antigravity => "antigravity",
        }
    }
}

/// One discovered directory-local native instruction file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedInstruction {
    pub path: String,
    pub scope: &'static str,
    pub depth: usize,
}

/// Result of pure-FS, 0-Git hierarchical context & advisory skill-hint resolution.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ResolvedContext {
    pub root_instructions: Vec<String>,
    pub local_instructions: Vec<ResolvedInstruction>,
    pub suggested_skills: Vec<String>,
    pub rejected_paths: Vec<String>,
    pub instruction_errors: Vec<String>,
}

fn is_windows_drive_relative(raw: &str) -> bool {
    let b = raw.as_bytes();
    b.len() >= 2
        && b[0].is_ascii_alphabetic()
        && b[1] == b':'
        && !matches!(b.get(2), Some(b'/' | b'\\'))
}

pub(crate) fn safe_canonical_dir(dir: &Path) -> Result<PathBuf, B3Error> {
    let raw_s = dir.to_string_lossy();
    let trimmed = raw_s.trim();
    if trimmed.is_empty()
        || has_control_chars(&raw_s)
        || is_unc_or_network_path(trimmed, dir)
        || is_windows_drive_relative(trimmed)
    {
        return Err(fail(
            "CONTEXT_RESOLVE_FAIL: invalid or unsafe repo_root path",
            1,
        ));
    }
    let cwd = std::env::current_dir()
        .map_err(|e| fail(format!("CONTEXT_RESOLVE_FAIL: cannot read cwd: {e}"), 1))?;
    if has_reparse_in_path_steps(&cwd, Path::new(trimmed)) {
        return Err(fail(
            "CONTEXT_RESOLVE_FAIL: repo_root traverses a symlink/reparse point",
            1,
        ));
    }
    let abs = if dir.is_absolute() {
        dir.to_path_buf()
    } else {
        cwd.join(dir)
    };
    let target = if abs.components().any(|c| matches!(c, Component::ParentDir)) {
        normalize_repo_root(&abs.to_string_lossy())?
    } else {
        abs
    };
    let meta = fs::symlink_metadata(&target).map_err(|e| {
        fail(
            format!(
                "CONTEXT_RESOLVE_FAIL: cannot inspect repo_root '{}': {e}",
                target.display()
            ),
            1,
        )
    })?;
    if is_reparse_or_symlink_meta(&meta)
        || !meta.is_dir()
        || has_reparse_in_path_steps(&target, &target)
    {
        return Err(fail(
            "CONTEXT_RESOLVE_FAIL: repo_root is not a safe non-link directory",
            1,
        ));
    }
    let canon = fs::canonicalize(&target).unwrap_or(target);
    Ok(PathBuf::from(strip_windows_verbatim_prefix(
        &canon.to_string_lossy(),
    )))
}

/// Discovers `(repo_root, start_dir)` using pure-FS 0-Git upward `.git` lookup
/// (`crate::git::find_git_top_level_pure_fs`) verified via `resolve_verified_git_dirs_pure_fs`
/// (failing closed on spoofed/corrupt `.git`), falling back to `start_dir` in non-Git directories.
fn resolve_context_repo_root(start_dir: &Path) -> Result<(PathBuf, PathBuf), B3Error> {
    let canon_start = safe_canonical_dir(start_dir)?;
    if let Some(top) = crate::git::find_git_top_level_pure_fs(&canon_start) {
        if crate::git::resolve_verified_git_dirs_pure_fs(&top).is_none() {
            return Err(fail(
                format!(
                    "CONTEXT_RESOLVE_FAIL: invalid, spoofed, or symlinked enclosing .git at '{}'",
                    top.display()
                ),
                1,
            ));
        }
        let canon_top = safe_canonical_dir(&top)?;
        return Ok((canon_top, canon_start));
    }
    Ok((canon_start.clone(), canon_start))
}

fn normalize_prefix_path(p: &Path) -> String {
    let expanded = expand_windows_long_existing_prefix(p);
    let s = strip_windows_verbatim_prefix(&expanded.to_string_lossy())
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_string();
    #[cfg(target_os = "macos")]
    let s = crate::fs::collapse_macos_private_prefix(&s);
    s
}

fn strip_dir_prefix(root: &Path, raw: &str) -> Option<String> {
    let root_str = normalize_prefix_path(root);
    let raw_clean = strip_windows_verbatim_prefix(raw);
    let cand_str = normalize_prefix_path(Path::new(&raw_clean));
    let rest = if cfg!(windows) {
        let root_low = root_str.to_ascii_lowercase();
        let cand_low = cand_str.to_ascii_lowercase();
        cand_low
            .starts_with(&format!("{root_low}/"))
            .then(|| &cand_str[root_str.len() + 1..])
    } else {
        cand_str.strip_prefix(&format!("{root_str}/"))
    }?;
    Some(rest.to_string())
}

fn validate_contained_context_path(canon_root: &Path, raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || has_control_chars(trimmed)
        || is_unc_or_network_path(trimmed, Path::new(trimmed))
        || trimmed.contains('*')
        || trimmed.contains('?')
    {
        return Err(trimmed.to_string());
    }
    // Reject any raw `..` segment BEFORE lexical collapse so `symlink/../outside` cannot slip past.
    let norm_slashes = trimmed.replace('\\', "/");
    if norm_slashes.split('/').any(|seg| seg == "..") {
        return Err(trimmed.to_string());
    }
    let trimmed_trail = norm_slashes.trim_end_matches('/');
    if trimmed_trail.is_empty() || trimmed_trail == "." {
        return Err(trimmed.to_string());
    }

    let rel = if Path::new(trimmed_trail).is_absolute() {
        strip_dir_prefix(canon_root, trimmed_trail).ok_or_else(|| trimmed.to_string())?
    } else {
        // Reject Windows drive-relative paths like `C:foo` or leading root `/foo`.
        if trimmed_trail.starts_with('/') || trimmed_trail.as_bytes().get(1) == Some(&b':') {
            return Err(trimmed.to_string());
        }
        trimmed_trail
            .split('/')
            .filter(|seg| !seg.is_empty() && *seg != ".")
            .collect::<Vec<_>>()
            .join("/")
    };

    if rel.is_empty() || rel == "." || !test_safe_repo_path_segments(&rel, true) {
        return Err(trimmed.to_string());
    }
    if has_reparse_in_path_steps(canon_root, &canon_root.join(&rel)) {
        return Err(trimmed.to_string());
    }
    Ok(rel)
}

fn suggest_skills_for_rel_path(rel: &str, out: &mut BTreeSet<String>) {
    let lower = rel.to_ascii_lowercase();
    let segments: Vec<&str> = lower.split('/').filter(|s| !s.is_empty()).collect();
    let leaf = *segments.last().unwrap_or(&"");
    let ext = Path::new(leaf)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("");
    let is_code_or_spec = matches!(
        ext,
        "ts" | "tsx"
            | "mts"
            | "cts"
            | "js"
            | "jsx"
            | "mjs"
            | "cjs"
            | "cs"
            | "csproj"
            | "sln"
            | "rs"
            | "go"
            | "py"
            | "java"
            | "sql"
            | "prisma"
            | "yaml"
            | "yml"
            | "json"
            | "glsl"
            | "wgsl"
    );

    if matches!(ext, "tsx" | "jsx") {
        out.insert("react-components".to_string());
    }
    if matches!(ext, "ts" | "tsx" | "mts" | "cts") {
        out.insert("typescript-contracts".to_string());
    }
    if matches!(ext, "cs" | "csproj" | "sln") {
        out.insert("dotnet-backend".to_string());
    }
    if matches!(ext, "sql" | "prisma") {
        out.insert("database-engineering".to_string());
    }
    if matches!(ext, "glsl" | "wgsl") {
        out.insert("threejs".to_string());
    }
    if is_code_or_spec {
        for (keys, skill) in [
            (
                &["migrations", "prisma", "drizzle"][..],
                "database-engineering",
            ),
            (&["three", "threejs", "r3f", "shaders"][..], "threejs"),
            (
                &[
                    "openapi",
                    "swagger",
                    "routes",
                    "controllers",
                    "endpoints",
                    "webhooks",
                ][..],
                "api-design",
            ),
            (
                &[
                    "auth", "authz", "oauth", "jwt", "rbac", "csrf", "cors", "security",
                ][..],
                "api-security",
            ),
            (&["a11y", "accessibility"][..], "accessibility"),
            (
                &[
                    "node", "nodejs", "express", "fastify", "koa", "hono", "streams", "server",
                ][..],
                "nodejs-runtime",
            ),
            (
                &[
                    "lock",
                    "locks",
                    "mutex",
                    "concurrency",
                    "atomic",
                    "cas",
                    "scheduler",
                    "queue",
                ][..],
                "concurrency-safety",
            ),
            (
                &[
                    "telemetry",
                    "metrics",
                    "tracing",
                    "otel",
                    "logging",
                    "logger",
                    "probes",
                    "health",
                    "circuit",
                    "dlq",
                    "outbox",
                ][..],
                "observability-reliability",
            ),
        ] {
            if segments.iter().any(|s| keys.contains(s)) {
                out.insert(skill.to_string());
            }
        }
    }
}

fn format_rel_instr(dir_rel: &str, name: &str) -> String {
    if dir_rel.is_empty() {
        name.to_string()
    } else {
        format!("{dir_rel}/{name}")
    }
}

fn push_unique_error(errors: &mut Vec<String>, msg: String) {
    if !errors.contains(&msg) {
        errors.push(msg);
    }
}

/// Probes one candidate native instruction file.
/// Distinguishes clean `NotFound` (`Ok(None)`) from symlink/reparse, non-file, or I/O errors
/// (recorded into `errors` so resolution fails closed instead of silently dropping instructions).
fn probe_instruction_file(
    dir: &Path,
    dir_rel: &str,
    name: &str,
    errors: &mut Vec<String>,
) -> Option<(PathBuf, fs::Metadata)> {
    let cand = dir.join(name);
    let rel = format_rel_instr(dir_rel, name);
    match fs::symlink_metadata(&cand) {
        Ok(meta) => {
            if is_reparse_or_symlink_meta(&meta) {
                push_unique_error(
                    errors,
                    format!("symlink/reparse instruction rejected: {rel}"),
                );
                return None;
            }
            if !meta.is_file() {
                push_unique_error(errors, format!("non-regular instruction rejected: {rel}"));
                return None;
            }
            Some((cand, meta))
        }
        Err(e) if e.kind() == ErrorKind::NotFound => None,
        Err(e) => {
            push_unique_error(errors, format!("cannot inspect instruction {rel}: {e}"));
            None
        }
    }
}

fn is_unambiguous_bridge_target(raw: &str, selected_agents: &str) -> bool {
    let cleaned = raw.trim_matches(|c: char| matches!(c, '`' | '"' | '\'' | '.'));
    let Some(target) = cleaned.strip_prefix('@') else {
        return false;
    };
    let target = target.strip_prefix("./").unwrap_or(target);
    // Exact case match so `@agents.md` never deduplicates `AGENTS.md` on case-sensitive filesystems.
    target == selected_agents
}

fn is_unambiguous_bridge_heading(line: &str) -> bool {
    let Some(rest) = line.strip_prefix('#') else {
        return false;
    };
    let title = rest.trim_start_matches('#').trim().to_ascii_lowercase();
    matches!(
        title.as_str(),
        "project"
            | "project instructions"
            | "instructions"
            | "claude"
            | "claude.md"
            | "agents"
            | "agent instructions"
    )
}

fn is_unambiguous_bridge_line(line: &str, selected_agents: &str) -> bool {
    let trimmed = line.trim().trim_start_matches(['-', '*']).trim();
    if is_unambiguous_bridge_target(trimmed, selected_agents) {
        return true;
    }
    let mut parts = trimmed.split_whitespace();
    if let (Some(verb), Some(target), None) = (parts.next(), parts.next(), parts.next()) {
        if matches!(
            verb.to_ascii_lowercase().as_str(),
            "follow" | "see" | "read" | "use"
        ) && is_unambiguous_bridge_target(target, selected_agents)
        {
            return true;
        }
    }
    selected_agents == "AGENTS.md"
        && trimmed.contains("@AGENTS.md")
        && trimmed.eq_ignore_ascii_case(
            "Follow @AGENTS.md for operating context, precedence, canonical paths, and review standards.",
        )
}

fn is_b3_claude_activation_note(line: &str) -> bool {
    let norm = line.trim().replace('→', "->");
    norm.eq_ignore_ascii_case(
        "- Local Claude Code activation (gitignored): run `b3 sync --host claude` to expose `.claude/skills/<name>` (core skills + `adapters/command-skills/`) and `.claude/agents` -> `agents/`.",
    )
}

/// F10 + F12: Returns `true` ONLY when `CLAUDE.md` is strictly an unambiguous delegation bridge
/// referencing the exact `selected_agents` file (`AGENTS.md` or `AGENTS.override.md`) picked in
/// the same directory (`<= 512 B`, `<= 4` non-empty lines, optional generic title heading, exact
/// delegation line, optional exact B3 local Claude activation note). Any substantive instruction
/// or reference to a different file preserves `CLAUDE.md`.
fn is_thin_agents_bridge_claude_md(
    path: &Path,
    meta: &fs::Metadata,
    rel: &str,
    selected_agents: &str,
    errors: &mut Vec<String>,
) -> bool {
    if is_reparse_or_symlink_meta(meta) {
        push_unique_error(
            errors,
            format!("symlink/reparse instruction rejected: {rel}"),
        );
        return false;
    }
    if meta.len() > 512 {
        return false;
    }
    let raw = match fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) => {
            push_unique_error(errors, format!("cannot read instruction {rel}: {e}"));
            return false;
        }
    };
    let non_empty: Vec<&str> = raw
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    if non_empty.is_empty() || non_empty.len() > 4 {
        return false;
    }
    let mut saw_bridge_ref = false;
    for line in non_empty {
        if is_unambiguous_bridge_heading(line) {
            continue;
        }
        if is_unambiguous_bridge_line(line, selected_agents) {
            saw_bridge_ref = true;
            continue;
        }
        if is_b3_claude_activation_note(line) {
            continue;
        }
        return false;
    }
    saw_bridge_ref
}

/// Resolves effective native instruction filenames within a single directory applying:
/// - `AGENTS.override.md` overrides/replaces `AGENTS.md` in the same directory
/// - Thin bridge `CLAUDE.md` is deduplicated only when it references the exact selected `AGENTS*.md`
/// - Host-native precedence (`cursor|codex|antigravity` prefer `AGENTS*.md` with `CLAUDE.md` fallback;
///   `claude` and `auto` include substantive non-bridge `CLAUDE.md` alongside `AGENTS*.md`)
fn resolve_dir_instructions(
    dir: &Path,
    dir_rel: &str,
    host: ContextHost,
    errors: &mut Vec<String>,
) -> Vec<&'static str> {
    let has_override = probe_instruction_file(dir, dir_rel, "AGENTS.override.md", errors).is_some();
    let has_agents = probe_instruction_file(dir, dir_rel, "AGENTS.md", errors).is_some();
    let claude_path = probe_instruction_file(dir, dir_rel, "CLAUDE.md", errors);

    let agents_pick = if has_override {
        Some("AGENTS.override.md")
    } else if has_agents {
        Some("AGENTS.md")
    } else {
        None
    };

    let mut out = Vec::new();
    if let Some(a) = agents_pick {
        out.push(a);
    }
    if let Some((cpath, cmeta)) = claude_path {
        let include_claude = match host {
            ContextHost::Cursor | ContextHost::Codex | ContextHost::Antigravity => {
                agents_pick.is_none()
            }
            ContextHost::Claude | ContextHost::Auto => match agents_pick {
                None => true,
                Some(selected) => {
                    let rel = format_rel_instr(dir_rel, "CLAUDE.md");
                    !is_thin_agents_bridge_claude_md(&cpath, &cmeta, &rel, selected, errors)
                }
            },
        };
        if include_claude {
            out.push("CLAUDE.md");
        }
    }
    out
}

fn collect_local_instructions_for_rel(
    repo_root: &Path,
    rel: &str,
    scope: &'static str,
    host: ContextHost,
    dir_cache: &mut std::collections::HashMap<PathBuf, (Option<Vec<&'static str>>, Vec<String>)>,
    found: &mut BTreeMap<(usize, String), (String, &'static str)>,
    errors: &mut Vec<String>,
) {
    let segs: Vec<&str> = rel.split('/').filter(|s| !s.is_empty()).collect();
    if segs.is_empty() {
        return;
    }
    let full_target = repo_root.join(rel);
    let target_is_dir = match fs::symlink_metadata(&full_target) {
        Ok(m) => {
            if is_reparse_or_symlink_meta(&m) {
                push_unique_error(errors, format!("symlink/reparse target rejected: {rel}"));
                return;
            }
            m.is_dir()
        }
        Err(e) if e.kind() == ErrorKind::NotFound => false,
        Err(e) => {
            push_unique_error(errors, format!("cannot inspect path {rel}: {e}"));
            return;
        }
    };
    let dir_depth_limit = if target_is_dir {
        segs.len()
    } else {
        segs.len().saturating_sub(1)
    };
    if dir_depth_limit == 0 {
        return;
    }

    let mut cur_dir = repo_root.to_path_buf();
    let mut prefix = String::new();
    // F09: Walk every ancestor directory of explicitly scoped paths without discovery-noise
    // pruning; unreferenced subtrees are never visited. Memoize per directory to avoid
    // repeated symlink_metadata and CLAUDE.md bridge reads across sibling files.
    for (idx, seg) in segs.iter().take(dir_depth_limit).enumerate() {
        cur_dir.push(seg);
        if !prefix.is_empty() {
            prefix.push('/');
        }
        prefix.push_str(seg);

        let names = if let Some((cached, cached_errs)) = dir_cache.get(&cur_dir) {
            for err in cached_errs {
                push_unique_error(errors, err.clone());
            }
            match cached {
                Some(v) => v.clone(),
                None => break,
            }
        } else {
            let mut dir_errors: Vec<String> = Vec::new();
            let valid_dir = match fs::symlink_metadata(&cur_dir) {
                Ok(dir_meta) => {
                    if is_reparse_or_symlink_meta(&dir_meta) {
                        push_unique_error(
                            &mut dir_errors,
                            format!("symlink/reparse directory rejected: {prefix}"),
                        );
                        false
                    } else {
                        dir_meta.is_dir()
                    }
                }
                Err(e) if e.kind() == ErrorKind::NotFound => false,
                Err(e) => {
                    push_unique_error(
                        &mut dir_errors,
                        format!("cannot inspect directory {prefix}: {e}"),
                    );
                    false
                }
            };
            if !valid_dir {
                for err in &dir_errors {
                    push_unique_error(errors, err.clone());
                }
                dir_cache.insert(cur_dir.clone(), (None, dir_errors));
                break;
            }
            let resolved = resolve_dir_instructions(&cur_dir, &prefix, host, &mut dir_errors);
            for err in &dir_errors {
                push_unique_error(errors, err.clone());
            }
            dir_cache.insert(cur_dir.clone(), (Some(resolved.clone()), dir_errors));
            resolved
        };

        let depth = idx + 1;
        for name in names {
            let instr_rel = format!("{prefix}/{name}");
            let dedup_key = if cfg!(any(windows, target_os = "macos")) {
                instr_rel.to_ascii_lowercase()
            } else {
                instr_rel.clone()
            };
            let entry = found
                .entry((depth, dedup_key))
                .or_insert_with(|| (instr_rel, scope));
            if scope == "writable" {
                entry.1 = "writable";
            }
        }
    }
}

fn normalize_nested_cli_paths(repo_root: &Path, start_dir: &Path, paths: &[String]) -> Vec<String> {
    let start_rel = strip_dir_prefix(repo_root, &start_dir.to_string_lossy()).unwrap_or_default();
    if start_rel.is_empty() {
        return paths.to_vec();
    }
    paths
        .iter()
        .map(|raw| {
            let t = raw.trim();
            if t.is_empty()
                || t.eq_ignore_ascii_case("none")
                || has_control_chars(t)
                || is_unc_or_network_path(t, Path::new(t))
                || is_windows_drive_relative(t)
                || Path::new(t).is_absolute()
                || t.starts_with('/')
                || t.starts_with('\\')
            {
                return t.to_string();
            }
            let norm = t.replace('\\', "/");
            if norm.split('/').any(|seg| seg == "..") {
                return t.to_string();
            }
            let explicit_cwd_rel = norm.starts_with("./");
            let stripped = norm.trim_start_matches("./").trim_end_matches('/');
            if stripped.is_empty() || stripped == "." {
                return start_rel.clone();
            }
            // Explicit `./...` always resolves relative to nested start_dir; otherwise prefer
            // start_dir when present locally or absent at repo_root, allowing repo-root paths.
            if explicit_cwd_rel {
                return format!("{start_rel}/{stripped}");
            }
            let in_start = fs::symlink_metadata(start_dir.join(stripped)).is_ok();
            let in_root = fs::symlink_metadata(repo_root.join(stripped)).is_ok();
            if in_start {
                return format!("{start_rel}/{stripped}");
            }
            if in_root {
                return stripped.to_string();
            }
            // New or deleted path: check deepest existing ancestor so repo-root-relative paths
            // (e.g. `packages/billing/new.ts` or `packages/app/new.ts`) are not double-prefixed.
            let mut anc = stripped;
            while let Some((parent, _)) = anc.rsplit_once('/') {
                if fs::symlink_metadata(start_dir.join(parent)).is_ok() {
                    return format!("{start_rel}/{stripped}");
                }
                if fs::symlink_metadata(repo_root.join(parent)).is_ok() {
                    return stripped.to_string();
                }
                anc = parent;
            }
            format!("{start_rel}/{stripped}")
        })
        .collect()
}

#[derive(Default)]
struct CachedRootContext {
    canon_root: PathBuf,
    canon_start: PathBuf,
    dir_cache: std::collections::HashMap<PathBuf, (Option<Vec<&'static str>>, Vec<String>)>,
}

/// Invocation-scoped per-root directory cache for `resolve_context_paths_cached`.
/// Keys strictly by `(repo_root, host)` and never persists across invocations or worktrees.
#[derive(Default)]
pub(crate) struct ContextResolutionCache {
    roots: std::collections::HashMap<(PathBuf, u8), CachedRootContext>,
}

fn host_cache_key(host: ContextHost) -> u8 {
    match host {
        ContextHost::Auto => 0,
        ContextHost::Cursor => 1,
        ContextHost::Codex => 2,
        ContextHost::Claude => 3,
        ContextHost::Antigravity => 4,
    }
}

/// Resolves root vs ancestor-to-descendant directory-local native instructions and
/// deterministic path-derived advisory skill hints using pure filesystem traversal (`0` Git calls).
pub fn resolve_context_paths(
    repo_root: &Path,
    writable_paths: &[String],
    read_only_paths: &[String],
    host: ContextHost,
) -> Result<ResolvedContext, B3Error> {
    let mut local_cache = ContextResolutionCache::default();
    resolve_context_paths_cached(
        repo_root,
        writable_paths,
        read_only_paths,
        host,
        &mut local_cache,
    )
}

pub(crate) fn resolve_context_paths_cached(
    repo_root: &Path,
    writable_paths: &[String],
    read_only_paths: &[String],
    host: ContextHost,
    cache: &mut ContextResolutionCache,
) -> Result<ResolvedContext, B3Error> {
    let key = (repo_root.to_path_buf(), host_cache_key(host));
    if !cache.roots.contains_key(&key) {
        let (canon_root, canon_start) = resolve_context_repo_root(repo_root)?;
        cache.roots.insert(
            key.clone(),
            CachedRootContext {
                canon_root,
                canon_start,
                dir_cache: std::collections::HashMap::new(),
            },
        );
    }
    let entry = cache
        .roots
        .get_mut(&key)
        .expect("root cache entry just inserted");
    let eff_writable =
        normalize_nested_cli_paths(&entry.canon_root, &entry.canon_start, writable_paths);
    let eff_read_only =
        normalize_nested_cli_paths(&entry.canon_root, &entry.canon_start, read_only_paths);

    let mut instruction_errors: Vec<String> = Vec::new();
    let root_instructions: Vec<String> =
        resolve_dir_instructions(&entry.canon_root, "", host, &mut instruction_errors)
            .into_iter()
            .map(str::to_string)
            .collect();

    let mut found: BTreeMap<(usize, String), (String, &'static str)> = BTreeMap::new();
    let mut suggested_set: BTreeSet<String> = BTreeSet::new();
    let mut rejected_paths: Vec<String> = Vec::new();

    for (raw_list, scope) in [(&eff_writable, "writable"), (&eff_read_only, "read_only")] {
        for raw in raw_list {
            let trimmed = raw.trim();
            if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("none") {
                continue;
            }
            match validate_contained_context_path(&entry.canon_root, trimmed) {
                Ok(rel) => {
                    collect_local_instructions_for_rel(
                        &entry.canon_root,
                        &rel,
                        scope,
                        host,
                        &mut entry.dir_cache,
                        &mut found,
                        &mut instruction_errors,
                    );
                    suggest_skills_for_rel_path(&rel, &mut suggested_set);
                }
                Err(bad) => rejected_paths.push(bad),
            }
        }
    }

    let local_instructions = found
        .into_iter()
        .map(|((depth, _), (path, scope))| ResolvedInstruction { path, scope, depth })
        .collect();

    Ok(ResolvedContext {
        root_instructions,
        local_instructions,
        suggested_skills: suggested_set.into_iter().collect(),
        rejected_paths,
        instruction_errors,
    })
}

/// Computes a deterministic pure-FS SHA-256 fingerprint of all applicable root and
/// hierarchical local instruction files for `writable_paths` + `read_only_paths`.
/// Fails closed on rejected paths, symlink/reparse instruction files, or unreadable files.
pub(crate) fn compute_instructions_fingerprint(
    repo_root: &Path,
    writable_paths: &[String],
    read_only_paths: &[String],
    host: ContextHost,
) -> Result<String, B3Error> {
    let (canon_root, _) = resolve_context_repo_root(repo_root)?;
    let res = resolve_context_paths(&canon_root, writable_paths, read_only_paths, host)?;
    if !res.rejected_paths.is_empty() {
        return Err(fail(
            format!(
                "CONTEXT_ERROR: invalid instruction scope path: {}",
                res.rejected_paths.join(", ")
            ),
            1,
        ));
    }
    if !res.instruction_errors.is_empty() {
        return Err(fail(
            format!(
                "CONTEXT_ERROR: unsafe instruction file: {}",
                res.instruction_errors.join("; ")
            ),
            1,
        ));
    }
    const MAX_INSTRUCTION_BYTES: u64 = 2 * 1024 * 1024;
    let mut buf = String::new();
    for rel in &res.root_instructions {
        let full = canon_root.join(rel);
        let meta = fs::symlink_metadata(&full)
            .map_err(|e| fail(format!("CONTEXT_ERROR: cannot stat {rel}: {e}"), 1))?;
        if is_reparse_or_symlink_meta(&meta) || !meta.is_file() {
            return Err(fail(
                format!("CONTEXT_ERROR: unsafe root instruction: {rel}"),
                1,
            ));
        }
        if meta.len() > MAX_INSTRUCTION_BYTES {
            return Err(fail(
                format!("CONTEXT_ERROR: instruction file exceeds size limit: {rel}"),
                1,
            ));
        }
        let digest = crate::fs::sha256_file_hex(&full)
            .map_err(|e| fail(format!("CONTEXT_ERROR: cannot hash {rel}: {e}"), 1))?;
        buf.push_str(&format!("R:{rel}:{digest}\n"));
    }
    for instr in &res.local_instructions {
        let full = canon_root.join(instr.path.replace('/', std::path::MAIN_SEPARATOR_STR));
        let meta = fs::symlink_metadata(&full)
            .map_err(|e| fail(format!("CONTEXT_ERROR: cannot stat {}: {e}", instr.path), 1))?;
        if is_reparse_or_symlink_meta(&meta) || !meta.is_file() {
            return Err(fail(
                format!("CONTEXT_ERROR: unsafe local instruction: {}", instr.path),
                1,
            ));
        }
        if meta.len() > MAX_INSTRUCTION_BYTES {
            return Err(fail(
                format!(
                    "CONTEXT_ERROR: instruction file exceeds size limit: {}",
                    instr.path
                ),
                1,
            ));
        }
        let digest = crate::fs::sha256_file_hex(&full)
            .map_err(|e| fail(format!("CONTEXT_ERROR: cannot hash {}: {e}", instr.path), 1))?;
        buf.push_str(&format!("L:{}:{}:{digest}\n", instr.scope, instr.path));
    }
    if buf.is_empty() {
        buf.push_str("EMPTY\n");
    }
    Ok(crate::fs::sha256_bytes_hex(buf.as_bytes()))
}

fn split_context_path_csv(csv: &str) -> Vec<String> {
    csv.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("none"))
        .map(str::to_string)
        .collect()
}

/// CLI entrypoint for `b3 context resolve --paths <csv> [--read-only-paths <csv>] [--repo-root <path>] [--host auto|cursor|codex|claude|antigravity] [--format compact|json]`.
pub fn resolve_context_cli(
    repo_root_raw: &str,
    paths_csv: &str,
    read_only_csv: &str,
    host_raw: &str,
    format: &str,
) -> Result<(String, i32), B3Error> {
    let fmt = if format.trim().is_empty() {
        "compact"
    } else {
        format.trim()
    };
    if !fmt.eq_ignore_ascii_case("compact") && !fmt.eq_ignore_ascii_case("json") {
        return Err(fail(
            format!("CONTEXT_RESOLVE_FAIL: unsupported --format '{fmt}' (expected compact|json)"),
            1,
        ));
    }
    let host = ContextHost::parse(host_raw)?;

    let root_arg = if repo_root_raw.trim().is_empty() {
        "."
    } else {
        repo_root_raw.trim()
    };
    let writable = split_context_path_csv(paths_csv);
    let read_only = split_context_path_csv(read_only_csv);
    if writable.is_empty() && read_only.is_empty() {
        return Err(fail(
            "CONTEXT_RESOLVE_FAIL: provide at least one path via --paths or --read-only-paths",
            1,
        ));
    }

    let res = resolve_context_paths(Path::new(root_arg), &writable, &read_only, host)?;
    if !res.rejected_paths.is_empty() {
        return Err(fail(
            format!(
                "CONTEXT_RESOLVE_FAIL: rejected unsafe or outside-repo path(s): {}",
                res.rejected_paths.join(", ")
            ),
            1,
        ));
    }
    if !res.instruction_errors.is_empty() {
        return Err(fail(
            format!(
                "CONTEXT_RESOLVE_FAIL: instruction resolution error(s): {}",
                res.instruction_errors.join("; ")
            ),
            1,
        ));
    }

    if fmt.eq_ignore_ascii_case("json") {
        let obj = JsonValue::obj(vec![
            ("status".to_string(), JsonValue::str("CONTEXT_OK")),
            ("host".to_string(), JsonValue::str(host.as_str())),
            (
                "root_instructions".to_string(),
                JsonValue::Array(res.root_instructions.iter().map(JsonValue::str).collect()),
            ),
            (
                "local_instructions".to_string(),
                JsonValue::Array(
                    res.local_instructions
                        .iter()
                        .map(|i| {
                            JsonValue::obj(vec![
                                ("path".to_string(), JsonValue::str(&i.path)),
                                ("scope".to_string(), JsonValue::str(i.scope)),
                                ("depth".to_string(), JsonValue::num_u64(i.depth as u64)),
                            ])
                        })
                        .collect(),
                ),
            ),
            (
                "suggested_skills".to_string(),
                JsonValue::Array(res.suggested_skills.iter().map(JsonValue::str).collect()),
            ),
            (
                "note".to_string(),
                JsonValue::str("host_root_deduped;advisory_skill_hints;zero_git"),
            ),
        ]);
        return Ok((obj.to_json_string() + "\n", 0));
    }

    let join_or_none = |items: &[String]| {
        if items.is_empty() {
            "none".to_string()
        } else {
            items.join(",")
        }
    };
    let local_items: Vec<String> = res
        .local_instructions
        .iter()
        .map(|i| format!("{}:{}", i.path, i.scope))
        .collect();
    let out = format!(
        "CONTEXT_OK: root_instructions={}\nlocal_instructions={}\nsuggested_skills={}\n",
        join_or_none(&res.root_instructions),
        join_or_none(&local_items),
        join_or_none(&res.suggested_skills),
    );
    Ok((out, 0))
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

    #[test]
    fn hierarchical_context_discovers_ancestors_excludes_siblings_and_tags_scopes() {
        let tmp = crate::guard::test_support::TempDirGuard::new_non_git("hier-monorepo");
        write_file(&tmp.path, "AGENTS.md", "# root\n");
        write_file(&tmp.path, "CLAUDE.md", "@AGENTS.md\n");
        write_file(&tmp.path, "services/AGENTS.md", "# services\n");
        write_file(&tmp.path, "services/payments/AGENTS.md", "# payments\n");
        write_file(
            &tmp.path,
            "services/payments/CLAUDE.md",
            "# payments claude\n",
        );
        write_file(
            &tmp.path,
            "services/billing/AGENTS.md",
            "# unrelated billing\n",
        );
        write_file(&tmp.path, "packages/shared/AGENTS.md", "# shared\n");
        write_file(
            &tmp.path,
            "services/payments/node_modules/pkg/AGENTS.md",
            "# noise\n",
        );
        write_file(
            &tmp.path,
            "services/payments/src/auth/charge.tsx",
            "export const Charge = () => null;\n",
        );
        write_file(
            &tmp.path,
            "packages/shared/types/money.ts",
            "export type Money = number;\n",
        );

        let res = resolve_context_paths(
            &tmp.path,
            &["services\\payments\\src\\auth\\charge.tsx".to_string()],
            &["packages/shared/types/money.ts".to_string()],
            ContextHost::Auto,
        )
        .expect("resolve_context_paths");

        assert!(res.rejected_paths.is_empty(), "{:?}", res.rejected_paths);
        assert!(
            res.instruction_errors.is_empty(),
            "{:?}",
            res.instruction_errors
        );
        // F05: root CLAUDE.md (`@AGENTS.md`) is a thin bridge and deduplicated against AGENTS.md.
        assert_eq!(res.root_instructions, vec!["AGENTS.md"]);
        let local_pairs: Vec<(&str, &str, usize)> = res
            .local_instructions
            .iter()
            .map(|i| (i.path.as_str(), i.scope, i.depth))
            .collect();
        assert_eq!(
            local_pairs,
            vec![
                ("services/AGENTS.md", "writable", 1),
                ("packages/shared/AGENTS.md", "read_only", 2),
                ("services/payments/AGENTS.md", "writable", 2),
                ("services/payments/CLAUDE.md", "writable", 2),
            ],
            "expected root->leaf ordering, writable/read_only split, no billing or node_modules bleed"
        );
        assert!(
            res.suggested_skills
                .contains(&"react-components".to_string())
                && res
                    .suggested_skills
                    .contains(&"typescript-contracts".to_string())
                && res.suggested_skills.contains(&"api-security".to_string())
                && !res.suggested_skills.contains(&"dotnet-backend".to_string())
                && !res.suggested_skills.contains(&"threejs".to_string()),
            "unexpected skill hints: {:?}",
            res.suggested_skills
        );
    }

    #[test]
    fn hierarchical_context_rejects_escape_and_keeps_unrelated_docs_skill_free() {
        let tmp = crate::guard::test_support::TempDirGuard::new_non_git("hier-escape");
        write_file(&tmp.path, "AGENTS.md", "# root\n");
        write_file(&tmp.path, "docs/guide.md", "# guide\n");

        let root_s = tmp.path.to_str().unwrap();
        let (out_ok, code_ok) =
            resolve_context_cli(root_s, "docs/guide.md", "", "auto", "compact").expect("valid doc");
        assert_eq!(code_ok, 0);
        assert!(out_ok.contains("root_instructions=AGENTS.md"), "{out_ok}");
        assert!(out_ok.contains("local_instructions=none"), "{out_ok}");
        assert!(out_ok.contains("suggested_skills=none"), "{out_ok}");

        let err = resolve_context_cli(root_s, "../outside.ts", "", "auto", "compact")
            .expect_err("traversal must fail closed");
        assert!(
            err.message.contains("CONTEXT_RESOLVE_FAIL"),
            "{}",
            err.message
        );

        // R002: UNC / control-char repo_root and raw `..` segments must fail closed before FS lookup.
        let unc_err = resolve_context_cli(
            "\\\\server\\share\\repo",
            "docs/guide.md",
            "",
            "auto",
            "compact",
        )
        .expect_err("UNC repo_root must fail closed");
        assert!(
            unc_err.message.contains("CONTEXT_RESOLVE_FAIL"),
            "{}",
            unc_err.message
        );
        let dotdot_err =
            resolve_context_cli(root_s, "docs/../docs/guide.md", "", "auto", "compact")
                .expect_err("raw .. segment must fail closed before collapse");
        assert!(
            dotdot_err.message.contains("CONTEXT_RESOLVE_FAIL"),
            "{}",
            dotdot_err.message
        );
        // S003 & S004: Windows drive-relative repo_root, trailing-dot/space Win32 segments, and ADS colons fail closed.
        let drive_rel_err = resolve_context_cli("C:sub", "docs/guide.md", "", "auto", "compact")
            .expect_err("drive-relative repo_root must fail closed");
        assert!(
            drive_rel_err.message.contains("CONTEXT_RESOLVE_FAIL"),
            "{}",
            drive_rel_err.message
        );
        for bad_seg in [".git./config", "docs/.. /x.ts", "docs/guide.md:ads"] {
            let seg_err = resolve_context_cli(root_s, bad_seg, "", "auto", "compact")
                .expect_err("Win32 trailing-dot/space or colon segment must fail closed");
            assert!(
                seg_err.message.contains("CONTEXT_RESOLVE_FAIL"),
                "expected failure for {bad_seg}: {}",
                seg_err.message
            );
        }
    }

    #[test]
    fn hierarchical_context_supports_trailing_slash_dirs_bracket_routes_and_nested_target_src() {
        let tmp = crate::guard::test_support::TempDirGuard::new_non_git("hier-routes-r001-r003");
        write_file(&tmp.path, "AGENTS.md", "# root\n");
        write_file(&tmp.path, "services/payments/AGENTS.md", "# payments\n");
        write_file(&tmp.path, "apps/web/AGENTS.md", "# web\n");
        write_file(
            &tmp.path,
            "src/target/AGENTS.md",
            "# nested target module\n",
        );
        write_file(
            &tmp.path,
            "apps/web/src/app/users/[id]/page.tsx",
            "export default function Page() { return null; }\n",
        );
        write_file(&tmp.path, "src/target/auth.rs", "pub fn check() {}\n");

        let res = resolve_context_paths(
            &tmp.path,
            &[
                "services/payments/".to_string(),
                "apps/web/src/app/users/[id]/page.tsx".to_string(),
                "src/target/auth.rs".to_string(),
            ],
            &[],
            ContextHost::Auto,
        )
        .expect("trailing slash dir, bracketed route, and nested src/target must succeed");

        assert!(res.rejected_paths.is_empty(), "{:?}", res.rejected_paths);
        let paths: Vec<&str> = res
            .local_instructions
            .iter()
            .map(|i| i.path.as_str())
            .collect();
        assert!(
            paths.contains(&"services/payments/AGENTS.md")
                && paths.contains(&"apps/web/AGENTS.md")
                && paths.contains(&"src/target/AGENTS.md"),
            "missing expected local instructions: {paths:?}"
        );
        assert!(
            res.suggested_skills
                .contains(&"react-components".to_string())
                && res
                    .suggested_skills
                    .contains(&"typescript-contracts".to_string()),
            "expected bracketed TSX route skills: {:?}",
            res.suggested_skills
        );
    }

    #[test]
    fn nested_subdir_root_discovery_host_precedence_and_fail_closed_instructions() {
        let tmp = TempDir::new("f02-f03-f05");
        // Seed a valid pure-FS `.git` directory (`HEAD` + `objects/`, 0 Git subprocesses invoked).
        fs::create_dir_all(tmp.path.join(".git/objects")).unwrap();
        write_file(&tmp.path, ".git/HEAD", "ref: refs/heads/main\n");
        write_file(&tmp.path, "AGENTS.md", "# root agents\n");
        write_file(&tmp.path, "CLAUDE.md", "# Project\nFollow @AGENTS.md.\n");
        write_file(&tmp.path, "services/AGENTS.md", "# services\n");
        write_file(
            &tmp.path,
            "services/payments/AGENTS.md",
            "# payments base (overridden)\n",
        );
        write_file(
            &tmp.path,
            "services/payments/AGENTS.override.md",
            "# payments override\n",
        );
        write_file(
            &tmp.path,
            "services/payments/CLAUDE.md",
            "Follow @AGENTS.md.\nNever disable idempotency keys or TLS checks.\n",
        );
        write_file(
            &tmp.path,
            "packages/claude-only/CLAUDE.md",
            "# fallback claude-only\n",
        );
        write_file(&tmp.path, "src/new_file.ts", "export const root = 1;\n");
        write_file(
            &tmp.path,
            "services/payments/src/charge.tsx",
            "export const Charge = () => null;\n",
        );
        write_file(
            &tmp.path,
            "packages/claude-only/index.ts",
            "export const ok = true;\n",
        );

        // F02 + A2/R4/SEC-06: Resolving from nested `services/payments` (including `..` segment
        // and explicit `./src/new_file.ts` even when repo-root `src/new_file.ts` exists) discovers
        // enclosing repo root + ancestors!
        let nested = tmp.path.join("services/payments/../payments");
        let nested_s = nested.to_str().unwrap();
        let (out_ag, code_ag) = resolve_context_cli(
            nested_s,
            "./src/new_file.ts,src/charge.tsx",
            "packages/claude-only/index.ts",
            "antigravity",
            "compact",
        )
        .expect("nested resolution with antigravity host");
        assert_eq!(code_ag, 0);
        // F05: antigravity suppresses substantive CLAUDE.md when AGENTS.override.md exists,
        // replaces AGENTS.md with AGENTS.override.md, and falls back to CLAUDE.md when no AGENTS*.md exists.
        assert!(
            out_ag.contains("root_instructions=AGENTS.md\n"),
            "root bridge CLAUDE.md must be deduped: {out_ag}"
        );
        assert!(
            out_ag.contains("services/AGENTS.md:writable")
                && out_ag.contains("services/payments/AGENTS.override.md:writable")
                && !out_ag.contains("services/payments/AGENTS.md")
                && !out_ag.contains("services/payments/CLAUDE.md")
                && out_ag.contains("packages/claude-only/CLAUDE.md:read_only"),
            "unexpected antigravity nested precedence: {out_ag}"
        );

        // F05 + R6 + SEC-05: `--host claude` deduplicates thin trailing-period `@AGENTS.md.` bridge
        // at root while PRESERVING substantive `CLAUDE.md` that mentions `@AGENTS.md.` + extra rules!
        let (out_cl, code_cl) =
            resolve_context_cli(nested_s, "src/charge.tsx", "", "claude", "compact")
                .expect("nested resolution with claude host");
        assert_eq!(code_cl, 0);
        assert!(
            out_cl.contains("root_instructions=AGENTS.md\n")
                && out_cl.contains("services/payments/AGENTS.override.md:writable")
                && out_cl.contains("services/payments/CLAUDE.md:writable")
                && !out_cl.contains("services/payments/AGENTS.md"),
            "unexpected claude precedence: {out_cl}"
        );

        // SEC-02: Spoofed empty `.git` inside a nested subdir must fail closed (never silently truncate root).
        let spoof_sub = tmp.path.join("spoofed");
        fs::create_dir_all(spoof_sub.join(".git")).unwrap();
        write_file(&tmp.path, "spoofed/app.rs", "pub fn s() {}\n");
        let spoof_err =
            resolve_context_cli(spoof_sub.to_str().unwrap(), "app.rs", "", "auto", "compact")
                .expect_err("spoofed empty .git must fail closed");
        assert!(
            spoof_err
                .message
                .contains("invalid, spoofed, or symlinked enclosing .git"),
            "{}",
            spoof_err.message
        );

        // Invalid `--host` fails closed.
        let bad_host = resolve_context_cli(nested_s, "src/charge.tsx", "", "bogus", "compact")
            .expect_err("unknown host must fail closed");
        assert!(bad_host.message.contains("unsupported --host"));

        // F03: Non-regular instruction (directory named `AGENTS.md`) fails closed instead of silently skipping.
        fs::create_dir_all(tmp.path.join("broken/AGENTS.md")).unwrap();
        write_file(&tmp.path, "broken/app.rs", "pub fn f() {}\n");
        let root_s = tmp.path.to_str().unwrap();
        let err_dir_instr = resolve_context_cli(root_s, "broken/app.rs", "", "auto", "compact")
            .expect_err("non-regular AGENTS.md directory must fail closed");
        assert!(
            err_dir_instr
                .message
                .contains("non-regular instruction rejected: broken/AGENTS.md"),
            "{}",
            err_dir_instr.message
        );
    }

    #[test]
    fn f09_explicit_paths_under_discovery_noise_dirs_retain_ancestor_instructions() {
        let tmp = crate::guard::test_support::TempDirGuard::new_non_git("f09-explicit-authority");
        write_file(&tmp.path, "AGENTS.md", "# root\n");
        write_file(&tmp.path, "target/AGENTS.md", "# target root\n");
        write_file(&tmp.path, "target/custom/AGENTS.md", "# target custom\n");
        write_file(&tmp.path, "target/custom/auth.rs", "pub fn check() {}\n");
        write_file(&tmp.path, "coverage/AGENTS.md", "# coverage rules\n");
        write_file(&tmp.path, "coverage/sub/app.ts", "export const x = 1;\n");
        write_file(
            &tmp.path,
            "services/payments/node_modules/pkg/AGENTS.md",
            "# vendored pkg instructions\n",
        );
        write_file(
            &tmp.path,
            "services/payments/node_modules/pkg/index.js",
            "module.exports = {};\n",
        );
        write_file(
            &tmp.path,
            "node_modules/unreferenced/AGENTS.md",
            "# unreferenced must not bleed\n",
        );

        let res = resolve_context_paths(
            &tmp.path,
            &[
                "target/custom/auth.rs".to_string(),
                "coverage/sub/app.ts".to_string(),
            ],
            &["services/payments/node_modules/pkg/index.js".to_string()],
            ContextHost::Auto,
        )
        .expect("explicit noise-dir paths must resolve");

        assert!(res.rejected_paths.is_empty(), "{:?}", res.rejected_paths);
        assert!(
            res.instruction_errors.is_empty(),
            "{:?}",
            res.instruction_errors
        );
        let pairs: Vec<(&str, &str)> = res
            .local_instructions
            .iter()
            .map(|i| (i.path.as_str(), i.scope))
            .collect();
        assert_eq!(
            pairs,
            vec![
                ("coverage/AGENTS.md", "writable"),
                ("target/AGENTS.md", "writable"),
                ("target/custom/AGENTS.md", "writable"),
                ("services/payments/node_modules/pkg/AGENTS.md", "read_only"),
            ],
            "F09: explicit paths must retain ancestor instructions without bleeding unreferenced noise subtrees: {pairs:?}"
        );
        assert!(
            res.suggested_skills
                .contains(&"typescript-contracts".to_string()),
            "F09: explicit path skills preserved: {:?}",
            res.suggested_skills
        );
    }

    #[test]
    fn f10_bridge_dedup_only_unambiguous_and_preserves_substantive_instructions() {
        let tmp = crate::guard::test_support::TempDirGuard::new_non_git("f10-bridge-dedup");
        write_file(&tmp.path, "AGENTS.md", "# root\n");
        // Unambiguous B3 canonical root bridge (heading + exact delegation + exact activation note)
        write_file(
            &tmp.path,
            "CLAUDE.md",
            "# Project instructions\n\nFollow @AGENTS.md for operating context, precedence, canonical paths, and review standards.\n\n- Local Claude Code activation (gitignored): run `b3 sync --host claude` to expose `.claude/skills/<name>` (core skills + `adapters/command-skills/`) and `.claude/agents` → `agents/`.\n",
        );
        // 1. Substantive instruction on the SAME line as `@AGENTS.md` -> MUST preserve!
        write_file(&tmp.path, "svc_inline/AGENTS.md", "# svc\n");
        write_file(
            &tmp.path,
            "svc_inline/CLAUDE.md",
            "# Project\nFollow @AGENTS.md and never disable TLS certificate verification.\n",
        );
        write_file(&tmp.path, "svc_inline/a.rs", "pub fn a() {}\n");

        // 2. Substantive instruction on a line containing `b3 sync` -> MUST preserve!
        write_file(&tmp.path, "svc_sync/AGENTS.md", "# svc\n");
        write_file(
            &tmp.path,
            "svc_sync/CLAUDE.md",
            "@AGENTS.md\nAlways run b3 sync and never alter prod migrations without DBA signoff.\n",
        );
        write_file(&tmp.path, "svc_sync/a.rs", "pub fn a() {}\n");

        // 3. Substantive instruction inside a `#` heading -> MUST preserve!
        write_file(&tmp.path, "svc_hdr/AGENTS.md", "# svc\n");
        write_file(
            &tmp.path,
            "svc_hdr/CLAUDE.md",
            "# Never bypass auth checks or rate limiting\n@AGENTS.md\n",
        );
        write_file(&tmp.path, "svc_hdr/a.rs", "pub fn a() {}\n");

        // 4. Unambiguous bare shim -> MUST deduplicate!
        write_file(&tmp.path, "svc_shim/AGENTS.md", "# svc\n");
        write_file(&tmp.path, "svc_shim/CLAUDE.md", "See @./AGENTS.md.\n");
        write_file(&tmp.path, "svc_shim/a.rs", "pub fn a() {}\n");

        let res = resolve_context_paths(
            &tmp.path,
            &[
                "svc_inline/a.rs".to_string(),
                "svc_sync/a.rs".to_string(),
                "svc_hdr/a.rs".to_string(),
                "svc_shim/a.rs".to_string(),
            ],
            &[],
            ContextHost::Claude,
        )
        .expect("resolve f10");

        assert_eq!(
            res.root_instructions,
            vec!["AGENTS.md"],
            "unambiguous root bridge must deduplicate"
        );
        let paths: Vec<&str> = res
            .local_instructions
            .iter()
            .map(|i| i.path.as_str())
            .collect();
        assert!(
            paths.contains(&"svc_inline/CLAUDE.md")
                && paths.contains(&"svc_sync/CLAUDE.md")
                && paths.contains(&"svc_hdr/CLAUDE.md")
                && !paths.contains(&"svc_shim/CLAUDE.md"),
            "F10: substantive CLAUDE.md files must be preserved while unambiguous shim dedupes: {paths:?}"
        );
    }

    #[test]
    fn f12_bridge_dedup_requires_exact_selected_instruction_target() {
        let tmp = crate::guard::test_support::TempDirGuard::new_non_git("f12-bridge-target");
        write_file(&tmp.path, "AGENTS.md", "# root\n");

        // 1. Both AGENTS.md + AGENTS.override.md present -> resolver selects AGENTS.override.md;
        //    CLAUDE.md importing `@AGENTS.md` targets a DIFFERENT file and MUST be preserved!
        write_file(&tmp.path, "svc_mismatch/AGENTS.md", "# base rules\n");
        write_file(
            &tmp.path,
            "svc_mismatch/AGENTS.override.md",
            "# override rules\n",
        );
        write_file(&tmp.path, "svc_mismatch/CLAUDE.md", "@AGENTS.md\n");
        write_file(&tmp.path, "svc_mismatch/a.rs", "pub fn a() {}\n");

        // 2. Both AGENTS.md + AGENTS.override.md present; CLAUDE.md imports `@AGENTS.override.md`
        //    -> exact match with selected file, so CLAUDE.md MUST deduplicate!
        write_file(&tmp.path, "svc_match_ovr/AGENTS.md", "# base rules\n");
        write_file(
            &tmp.path,
            "svc_match_ovr/AGENTS.override.md",
            "# override rules\n",
        );
        write_file(
            &tmp.path,
            "svc_match_ovr/CLAUDE.md",
            "Follow @./AGENTS.override.md.\n",
        );
        write_file(&tmp.path, "svc_match_ovr/a.rs", "pub fn a() {}\n");

        // 3. Only AGENTS.md present; CLAUDE.md imports `@AGENTS.override.md` -> mismatch -> preserve!
        write_file(&tmp.path, "svc_only_base/AGENTS.md", "# base only\n");
        write_file(
            &tmp.path,
            "svc_only_base/CLAUDE.md",
            "@AGENTS.override.md\n",
        );
        write_file(&tmp.path, "svc_only_base/a.rs", "pub fn a() {}\n");

        let res = resolve_context_paths(
            &tmp.path,
            &[
                "svc_mismatch/a.rs".to_string(),
                "svc_match_ovr/a.rs".to_string(),
                "svc_only_base/a.rs".to_string(),
            ],
            &[],
            ContextHost::Auto,
        )
        .expect("resolve f12");

        let paths: Vec<&str> = res
            .local_instructions
            .iter()
            .map(|i| i.path.as_str())
            .collect();
        assert!(
            paths.contains(&"svc_mismatch/AGENTS.override.md")
                && paths.contains(&"svc_mismatch/CLAUDE.md")
                && !paths.contains(&"svc_mismatch/AGENTS.md"),
            "F12(1): CLAUDE.md importing @AGENTS.md must be preserved when AGENTS.override.md is selected: {paths:?}"
        );
        assert!(
            paths.contains(&"svc_match_ovr/AGENTS.override.md")
                && !paths.contains(&"svc_match_ovr/CLAUDE.md"),
            "F12(2): CLAUDE.md importing @./AGENTS.override.md must deduplicate when AGENTS.override.md is selected: {paths:?}"
        );
        assert!(
            paths.contains(&"svc_only_base/AGENTS.md")
                && paths.contains(&"svc_only_base/CLAUDE.md"),
            "F12(3): CLAUDE.md importing @AGENTS.override.md must be preserved when AGENTS.md is selected: {paths:?}"
        );
    }

    #[test]
    fn d1_d3_bridge_case_sensitivity_and_nested_new_repo_root_paths() {
        let tmp = TempDir::new("d1-d3-context");
        fs::create_dir_all(tmp.path.join(".git/objects")).unwrap();
        write_file(&tmp.path, ".git/HEAD", "ref: refs/heads/main\n");
        write_file(&tmp.path, "AGENTS.md", "# root\n");

        // D1: Lowercase `@agents.md` or wrong-case `@AGENTS.OVERRIDE.md` must NOT deduplicate!
        write_file(&tmp.path, "svc_case/AGENTS.md", "# svc\n");
        write_file(&tmp.path, "svc_case/CLAUDE.md", "@agents.md\n");
        write_file(&tmp.path, "svc_case/a.rs", "pub fn a() {}\n");

        write_file(&tmp.path, "svc_root_phrase/AGENTS.md", "# svc\n");
        write_file(
            &tmp.path,
            "svc_root_phrase/CLAUDE.md",
            "Follow @agents.md for operating context, precedence, canonical paths, and review standards.\n",
        );
        write_file(&tmp.path, "svc_root_phrase/a.rs", "pub fn a() {}\n");

        let res = resolve_context_paths(
            &tmp.path,
            &[
                "svc_case/a.rs".to_string(),
                "svc_root_phrase/a.rs".to_string(),
            ],
            &[],
            ContextHost::Auto,
        )
        .expect("resolve d1");
        let paths: Vec<&str> = res
            .local_instructions
            .iter()
            .map(|i| i.path.as_str())
            .collect();
        assert!(
            paths.contains(&"svc_case/CLAUDE.md") && paths.contains(&"svc_root_phrase/CLAUDE.md"),
            "D1: case-mismatched @agents.md bridge must be preserved: {paths:?}"
        );

        // D3: Nested subdir resolving new/deleted repo-root-relative paths
        write_file(&tmp.path, "packages/app/AGENTS.md", "# app\n");
        write_file(
            &tmp.path,
            "packages/app/src/existing.ts",
            "export const a = 1;\n",
        );
        write_file(&tmp.path, "packages/billing/AGENTS.md", "# billing\n");
        write_file(
            &tmp.path,
            "packages/billing/mod.ts",
            "export const b = 1;\n",
        );

        let nested_res = resolve_context_paths(
            &tmp.path.join("packages/app"),
            &[
                "packages/billing/brand_new.ts".to_string(),
                "packages/app/brand_new.ts".to_string(),
                "src/new_local.ts".to_string(),
            ],
            &[],
            ContextHost::Auto,
        )
        .expect("resolve d3 nested");
        assert!(
            nested_res.rejected_paths.is_empty(),
            "{:?}",
            nested_res.rejected_paths
        );
        let nested_paths: Vec<&str> = nested_res
            .local_instructions
            .iter()
            .map(|i| i.path.as_str())
            .collect();
        assert!(
            nested_paths.contains(&"packages/billing/AGENTS.md")
                && nested_paths.contains(&"packages/app/AGENTS.md"),
            "D3: nested new repo-root paths must discover ancestor instructions: {nested_paths:?}"
        );
    }

    #[test]
    fn v27_instructions_fingerprint_memoized_resolution_and_override_detection() {
        let tmp = TempDir::new("v27-instr-fp");
        fs::create_dir_all(tmp.path.join(".git/objects")).unwrap();
        write_file(&tmp.path, ".git/HEAD", "ref: refs/heads/main\n");
        write_file(&tmp.path, "AGENTS.md", "# root v1\n");
        write_file(&tmp.path, "svc/AGENTS.md", "# svc v1\n");
        write_file(&tmp.path, "svc/CLAUDE.md", "@AGENTS.md\n");
        write_file(&tmp.path, "svc/a.rs", "pub fn a() {}\n");
        write_file(&tmp.path, "svc/b.rs", "pub fn b() {}\n");
        write_file(&tmp.path, "svc/sub/c.rs", "pub fn c() {}\n");

        let paths = vec![
            "svc/a.rs".to_string(),
            "svc/b.rs".to_string(),
            "svc/sub/c.rs".to_string(),
        ];
        let fp1 = compute_instructions_fingerprint(&tmp.path, &paths, &[], ContextHost::Auto)
            .expect("fp1");
        let fp1_again = compute_instructions_fingerprint(&tmp.path, &paths, &[], ContextHost::Auto)
            .expect("fp1_again");
        assert_eq!(fp1, fp1_again);

        // Editing local AGENTS.md changes fingerprint.
        write_file(&tmp.path, "svc/AGENTS.md", "# svc v2\n");
        let fp2 = compute_instructions_fingerprint(&tmp.path, &paths, &[], ContextHost::Auto)
            .expect("fp2");
        assert_ne!(fp1, fp2);

        // Adding AGENTS.override.md changes fingerprint.
        write_file(&tmp.path, "svc/AGENTS.override.md", "# override\n");
        let fp3 = compute_instructions_fingerprint(&tmp.path, &paths, &[], ContextHost::Auto)
            .expect("fp3");
        assert_ne!(fp2, fp3);
    }

    #[test]
    fn ia14_suggest_skills_covers_nodejs_concurrency_and_observability() {
        let mut out = BTreeSet::new();
        suggest_skills_for_rel_path("src/server/streams.ts", &mut out);
        assert!(out.contains("nodejs-runtime"), "{out:?}");
        assert!(out.contains("typescript-contracts"), "{out:?}");

        let mut out2 = BTreeSet::new();
        suggest_skills_for_rel_path("src/concurrency/lock.rs", &mut out2);
        assert!(out2.contains("concurrency-safety"), "{out2:?}");

        let mut out3 = BTreeSet::new();
        suggest_skills_for_rel_path("src/telemetry/otel.ts", &mut out3);
        assert!(out3.contains("observability-reliability"), "{out3:?}");

        // Non-code docs should not trigger code-only path cues.
        let mut out4 = BTreeSet::new();
        suggest_skills_for_rel_path("docs/server/lock.md", &mut out4);
        assert!(out4.is_empty(), "{out4:?}");
    }

    #[test]
    fn phase_l_f01_context_resolution_cache_replays_dir_errors_across_units() {
        let tmp = TempDir::new("phase-l-f01-cache-errs");
        fs::create_dir_all(tmp.path.join(".git/objects")).unwrap();
        write_file(&tmp.path, ".git/HEAD", "ref: refs/heads/main\n");
        // Make svc/AGENTS.md a directory so probe_instruction_file records a non-regular error.
        fs::create_dir_all(tmp.path.join("svc/AGENTS.md")).unwrap();
        write_file(&tmp.path, "svc/a.rs", "pub fn a() {}\n");
        write_file(&tmp.path, "svc/b.rs", "pub fn b() {}\n");

        let mut cache = ContextResolutionCache::default();
        let u1 = resolve_context_paths_cached(
            &tmp.path,
            &["svc/a.rs".to_string()],
            &[],
            ContextHost::Auto,
            &mut cache,
        )
        .expect("u1 resolve");
        let u2 = resolve_context_paths_cached(
            &tmp.path,
            &["svc/b.rs".to_string()],
            &[],
            ContextHost::Auto,
            &mut cache,
        )
        .expect("u2 resolve");
        let uncached =
            resolve_context_paths(&tmp.path, &["svc/b.rs".to_string()], &[], ContextHost::Auto)
                .expect("uncached resolve");

        assert!(
            u1.instruction_errors
                .iter()
                .any(|e| e.contains("svc/AGENTS.md")),
            "u1 must report broken instruction file: {:?}",
            u1.instruction_errors
        );
        assert_eq!(
            u2.instruction_errors, uncached.instruction_errors,
            "cache hit on u2 must replay the exact directory instruction_errors"
        );
        assert_eq!(u2.instruction_errors, u1.instruction_errors);
    }
}
