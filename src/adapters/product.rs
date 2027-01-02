use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::adapters::common::{
    add_canonical_skills, collect_skill_md_files, create_dir_link, format_personal_config_status,
    get_canonical_markdown_names, initialize_personal_config_file, is_b3_owned_link,
    normalize_path_str, path_exists_or_link, remove_link_only, resolve_b3_home_auto,
    resolve_b3_home_for_repo, test_link_target, text_sha256_lf, warn_b3_home_version_mismatch,
    write_utf8_no_bom_lf,
};
use crate::error::{fail, B3Error};
use crate::fs::{
    assert_regular_dir_or_missing, assert_regular_file_or_missing, is_hex64_lower,
    is_reparse_or_symlink, normalize_abs_path_str, paths_equal_fs, sort_ordinal, write_atomic_lf,
};

const MANAGED_CMD_PREFIX: &str = "<!-- b3-managed-command: sha256=";
const MANAGED_CMD_SUFFIX: &str = " -->";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ManagedCmdState {
    Missing,
    Current,
    ManagedStale,
    UserModified,
}

impl ManagedCmdState {
    fn as_str(self) -> &'static str {
        match self {
            ManagedCmdState::Missing => "missing",
            ManagedCmdState::Current => "current",
            ManagedCmdState::ManagedStale => "managed-stale",
            ManagedCmdState::UserModified => "user-modified",
        }
    }
}

struct CommandEntry {
    src: PathBuf,
    dest: PathBuf,
    rendered: String,
    state: ManagedCmdState,
}

fn compute_command_payload(src_path: &Path) -> Result<String, B3Error> {
    let raw = fs::read_to_string(src_path).map_err(|e| {
        fail(
            format!("ADAPTER_FAIL: cannot read {}: {e}", src_path.display()),
            1,
        )
    })?;
    let clean = raw.strip_prefix('\u{FEFF}').unwrap_or(&raw);
    let body_lf = format!(
        "{}\n",
        clean
            .replace("\r\n", "\n")
            .replace('\r', "\n")
            .trim_end_matches('\n')
    );
    let body_sha = text_sha256_lf(&body_lf);
    Ok(format!(
        "{body_lf}{MANAGED_CMD_PREFIX}{body_sha}{MANAGED_CMD_SUFFIX}\n"
    ))
}

fn inspect_command_state(dest_path: &Path, rendered: &str) -> ManagedCmdState {
    if !dest_path.is_file() {
        return ManagedCmdState::Missing;
    }
    let Ok(dest_raw) = fs::read_to_string(dest_path) else {
        return ManagedCmdState::UserModified;
    };
    let clean = dest_raw.strip_prefix('\u{FEFF}').unwrap_or(&dest_raw);
    let dest_lf = clean.replace("\r\n", "\n").replace('\r', "\n");
    if dest_lf == rendered {
        return ManagedCmdState::Current;
    }
    let no_trail_nl = dest_lf.strip_suffix('\n').unwrap_or(&dest_lf);
    if let Some(before_suffix) = no_trail_nl.strip_suffix(MANAGED_CMD_SUFFIX) {
        if let Some(marker_pos) = before_suffix.rfind(MANAGED_CMD_PREFIX) {
            let sha_part = &before_suffix[marker_pos + MANAGED_CMD_PREFIX.len()..];
            let prefix = &before_suffix[..marker_pos];
            if is_hex64_lower(sha_part) && prefix.ends_with('\n') {
                if text_sha256_lf(prefix) == sha_part {
                    return ManagedCmdState::ManagedStale;
                }
                return ManagedCmdState::UserModified;
            }
        }
    }
    ManagedCmdState::UserModified
}

fn preflight_skill_junction(
    dest: &Path,
    target: &Path,
    owned_roots: &[&Path],
    force: bool,
) -> Result<(), B3Error> {
    if path_exists_or_link(dest) {
        if is_reparse_or_symlink(dest) {
            if test_link_target(dest, target, false) {
                return Ok(());
            }
            if !force {
                return Err(fail(
                    format!(
                        "refusing to replace existing link {} (pass --force to update)",
                        dest.display()
                    ),
                    1,
                ));
            }
            if !is_b3_owned_link(dest, owned_roots) {
                return Err(fail(
                    format!(
                        "OWNERSHIP_UNKNOWN: refusing to replace non-B3 link {} even with --force",
                        dest.display()
                    ),
                    1,
                ));
            }
        } else {
            return Err(fail(
                format!("refusing to replace existing non-link {}", dest.display()),
                1,
            ));
        }
    }
    Ok(())
}

fn preflight_flat_skill_index(
    dest_root: &Path,
    skills_src: &Path,
    cmd_skills_src: &Path,
    owned_roots: &[&Path],
    force: bool,
) -> Result<(), B3Error> {
    let mut skill_map = BTreeMap::new();
    let _ = add_canonical_skills(skills_src, &mut skill_map)?;
    if cmd_skills_src.is_dir() {
        let _ = add_canonical_skills(cmd_skills_src, &mut skill_map)?;
    }
    if path_exists_or_link(dest_root) {
        if is_reparse_or_symlink(dest_root) {
            if !force {
                return Err(fail(
                    format!(
                        "refusing to replace existing link {} (pass --force to update)",
                        dest_root.display()
                    ),
                    1,
                ));
            }
            if !is_b3_owned_link(dest_root, owned_roots) {
                return Err(fail(
                    format!(
                        "OWNERSHIP_UNKNOWN: refusing to replace non-B3 link {} even with --force",
                        dest_root.display()
                    ),
                    1,
                ));
            }
            // Replacing a symlinked root directory starts from an empty index directory.
            return Ok(());
        } else if !dest_root.is_dir() {
            return Err(fail(
                format!("refusing to replace existing {}", dest_root.display()),
                1,
            ));
        }
    }
    for name in sort_ordinal(skill_map.keys().cloned(), false) {
        preflight_skill_junction(
            &dest_root.join(&name),
            &skill_map[&name],
            owned_roots,
            force,
        )?;
    }
    Ok(())
}

fn install_skill_junction(
    dest: &Path,
    target: &Path,
    owned_roots: &[&Path],
    force: bool,
) -> Result<(), B3Error> {
    if path_exists_or_link(dest) {
        if is_reparse_or_symlink(dest) {
            if test_link_target(dest, target, false) {
                return Ok(());
            }
            if !force {
                return Err(fail(
                    format!(
                        "refusing to replace existing link {} (pass --force to update)",
                        dest.display()
                    ),
                    1,
                ));
            }
            if !is_b3_owned_link(dest, owned_roots) {
                return Err(fail(
                    format!(
                        "OWNERSHIP_UNKNOWN: refusing to replace non-B3 link {} even with --force",
                        dest.display()
                    ),
                    1,
                ));
            }
            remove_link_only(dest)?;
        } else {
            return Err(fail(
                format!("refusing to replace existing non-link {}", dest.display()),
                1,
            ));
        }
    }
    create_dir_link(dest, target)
}

fn install_flat_skill_index(
    dest_root: &Path,
    skills_src: &Path,
    cmd_skills_src: &Path,
    owned_roots: &[&Path],
    force: bool,
) -> Result<(), B3Error> {
    if path_exists_or_link(dest_root) {
        if is_reparse_or_symlink(dest_root) {
            if !force {
                return Err(fail(
                    format!(
                        "refusing to replace existing link {} (pass --force to update)",
                        dest_root.display()
                    ),
                    1,
                ));
            }
            if !is_b3_owned_link(dest_root, owned_roots) {
                return Err(fail(
                    format!(
                        "OWNERSHIP_UNKNOWN: refusing to replace non-B3 link {} even with --force",
                        dest_root.display()
                    ),
                    1,
                ));
            }
            remove_link_only(dest_root)?;
        } else if !dest_root.is_dir() {
            return Err(fail(
                format!("refusing to replace existing {}", dest_root.display()),
                1,
            ));
        }
    }
    fs::create_dir_all(dest_root)
        .map_err(|e| fail(format!("cannot create {}: {e}", dest_root.display()), 1))?;

    let mut skill_map = BTreeMap::new();
    let _ = add_canonical_skills(skills_src, &mut skill_map)?;
    if cmd_skills_src.is_dir() {
        let _ = add_canonical_skills(cmd_skills_src, &mut skill_map)?;
    }
    // Prune stale B3-owned skill links that no longer exist in canonical B3_HOME.
    // A3: Only treat links pointing into `<b3_home>/skills` or `<b3_home>/adapters/command-skills`
    // as B3-owned skill links so user-owned links into other subdirs of B3_HOME are preserved.
    let skill_owned_roots: Vec<PathBuf> = owned_roots
        .iter()
        .flat_map(|r| [r.join("skills"), r.join("adapters").join("command-skills")])
        .collect();
    let skill_owned_refs: Vec<&Path> = skill_owned_roots.iter().map(PathBuf::as_path).collect();
    if let Ok(entries) = fs::read_dir(dest_root) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(name_str) = name.to_str() else {
                continue;
            };
            if !skill_map.contains_key(name_str) {
                let child = entry.path();
                // #9/A3: Deterministic B3 skill link ownership check — only prune when:
                // 1) target is at exact canonical skill depth (`skills/<cat>/<name>` or
                //    `adapters/command-skills/<name>`) under an owned B3_HOME root,
                // 2) link leaf name matches `<name>`, AND
                // 3) if target still exists on disk, it contains `SKILL.md` (so user links to
                //    non-skill subdirs like `skills/engineering/verification/references` are
                //    never pruned, while genuinely retired B3 skills still prune cleanly).
                let is_canonical_b3_skill_link = fs::read_link(&child).ok().is_some_and(|raw_t| {
                    let Some(raw_t_str) = raw_t.to_str() else {
                        return false;
                    };
                    let abs_cand = crate::fs::resolve_unresolved_path(dest_root, raw_t_str);
                    let cand_raw = normalize_abs_path_str(&abs_cand);
                    let cand_exp =
                        crate::fs::expand_windows_long_existing_prefix(Path::new(&cand_raw));
                    if cand_exp.exists() && !cand_exp.join("SKILL.md").is_file() {
                        return false;
                    }
                    let cand_norm = normalize_abs_path_str(&cand_exp).replace('\\', "/");
                    let ci = cfg!(windows) || cfg!(target_os = "macos");
                    owned_roots.iter().any(|root| {
                        let root_raw = normalize_abs_path_str(root);
                        let root_norm = normalize_abs_path_str(
                            &crate::fs::expand_windows_long_existing_prefix(Path::new(&root_raw)),
                        )
                        .replace('\\', "/")
                        .trim_end_matches('/')
                        .to_string();
                        let rel = if ci {
                            let c_low = cand_norm.to_ascii_lowercase();
                            let r_low = root_norm.to_ascii_lowercase();
                            c_low
                                .strip_prefix(&format!("{r_low}/"))
                                .map(|s| s.to_string())
                        } else {
                            cand_norm
                                .strip_prefix(&format!("{root_norm}/"))
                                .map(|s| s.to_string())
                        };
                        let Some(rel) = rel else {
                            return false;
                        };
                        let segs: Vec<&str> = rel
                            .trim_end_matches('/')
                            .split('/')
                            .filter(|s| !s.is_empty())
                            .collect();
                        let canonical_layout = (segs.len() == 3
                            && segs[0].eq_ignore_ascii_case("skills"))
                            || (segs.len() == 3
                                && segs[0].eq_ignore_ascii_case("adapters")
                                && segs[1].eq_ignore_ascii_case("command-skills"));
                        if !canonical_layout {
                            return false;
                        }
                        if ci {
                            segs[2].eq_ignore_ascii_case(name_str)
                        } else {
                            segs[2] == name_str
                        }
                    })
                });
                if is_canonical_b3_skill_link && is_b3_owned_link(&child, &skill_owned_refs) {
                    remove_link_only(&child)?;
                }
            }
        }
    }
    for name in sort_ordinal(skill_map.keys().cloned(), false) {
        let src_dir = &skill_map[&name];
        install_skill_junction(&dest_root.join(&name), src_dir, owned_roots, force)?;
    }
    Ok(())
}

fn has_exact_trimmed_line(text: &str, target: &str) -> bool {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .split('\n')
        .any(|line| line.trim() == target)
}

fn update_product_gitignore(
    root: &Path,
    target_host: &str,
) -> Result<(&'static str, &'static str), B3Error> {
    let mut skill_lines = Vec::new();
    if matches!(target_host, "codex" | "antigravity" | "all") {
        skill_lines.push(".agents/skills");
    }
    if matches!(target_host, "claude" | "all") {
        skill_lines.push(".claude/skills");
        skill_lines.push(".claude/agents");
    }

    let gi = root.join(".gitignore");
    assert_regular_file_or_missing(&gi, ".gitignore")?;
    let b3_block = "\n# B3: commit .b3/policy.toml; keep machine-local pointers and preferences private\n.b3/pr-feedback/\n.b3/config.toml\n.b3/home.local\n";

    if !path_exists_or_link(&gi) {
        let mut content = b3_block.trim_start().to_string();
        let skill_plan = if skill_lines.is_empty() {
            "n/a"
        } else {
            content.push_str("\n# B3: local host links (do not commit)\n");
            content.push_str(&skill_lines.join("\n"));
            content.push('\n');
            "created"
        };
        write_atomic_lf(&gi, &content)?;
        return Ok(("created", skill_plan));
    }

    let text = fs::read_to_string(&gi)
        .map_err(|e| fail(format!("cannot read {}: {e}", gi.display()), 1))?;
    let has_pr_fb = has_exact_trimmed_line(&text, ".b3/pr-feedback/");
    let has_config = has_exact_trimmed_line(&text, ".b3/config.toml");
    let has_home_local = has_exact_trimmed_line(&text, ".b3/home.local");

    let mut combined = text.clone();
    let mut changed = false;

    let b3_plan = if has_pr_fb && has_config && has_home_local {
        "present"
    } else if has_pr_fb || has_config || has_home_local {
        if !combined.ends_with('\n') && !combined.is_empty() {
            combined.push('\n');
        }
        if !has_pr_fb {
            combined.push_str(".b3/pr-feedback/\n");
        }
        if !has_config {
            combined.push_str(".b3/config.toml\n");
        }
        if !has_home_local {
            combined.push_str(".b3/home.local\n");
        }
        changed = true;
        "upgraded"
    } else {
        combined.push_str(b3_block);
        changed = true;
        "appended"
    };

    let skill_plan = if skill_lines.is_empty() {
        "n/a"
    } else {
        let missing: Vec<&str> = skill_lines
            .into_iter()
            .filter(|ln| !has_exact_trimmed_line(&text, ln))
            .collect();
        if missing.is_empty() {
            "present"
        } else {
            if !combined.ends_with('\n') && !combined.is_empty() {
                combined.push('\n');
            }
            combined.push_str("\n# B3: local host links (do not commit)\n");
            combined.push_str(&missing.join("\n"));
            combined.push('\n');
            changed = true;
            "appended"
        }
    };

    if changed {
        write_atomic_lf(&gi, &combined)?;
    }
    Ok((b3_plan, skill_plan))
}

/// Executes `b3 install product`.
pub fn run(
    product_root_raw: &str,
    b3_home_raw: &str,
    host_name_raw: &str,
    dry_run: bool,
    force: bool,
) -> Result<(String, i32), B3Error> {
    let host_name = if host_name_raw.trim().is_empty() {
        "cursor"
    } else {
        host_name_raw.trim()
    };
    if !matches!(
        host_name,
        "cursor" | "codex" | "claude" | "antigravity" | "all"
    ) {
        return Err(fail(
            format!("invalid --host '{host_name}' (expected cursor|codex|claude|antigravity|all)"),
            1,
        ));
    }
    if product_root_raw.trim().is_empty() {
        return Err(fail("--product-root is required", 1));
    }
    let prod_norm = normalize_path_str(product_root_raw)?;
    let prod_cand = PathBuf::from(&prod_norm);
    if !prod_cand.exists() {
        return Err(fail(
            format!("ProductRoot not found: {product_root_raw}"),
            1,
        ));
    }
    let product_root = PathBuf::from(normalize_abs_path_str(&prod_cand));
    if is_reparse_or_symlink(&product_root) {
        return Err(fail(
            format!(
                "refusing to install into link-based ProductRoot: {}",
                product_root.display()
            ),
            1,
        ));
    }

    let b3_home = if b3_home_raw.trim().is_empty() {
        resolve_b3_home_for_repo(&product_root)?
    } else {
        resolve_b3_home_auto(b3_home_raw)?
    };
    warn_b3_home_version_mismatch(&b3_home);
    let b3_home_str = b3_home.to_string_lossy().into_owned();

    let workflow = b3_home.join("workflows").join("ship.md");
    let b3_commands = b3_home.join("commands");
    let template = b3_commands.join("b3-ship.md");
    let skills = b3_home.join("skills");
    let b3_agents = b3_home.join("agents");
    let cmd_skills_src = b3_home.join("adapters").join("command-skills");
    let adapters_dir = b3_home.join("adapters");

    if !workflow.exists() {
        return Err(fail(
            format!("B3_HOME missing workflow: {}", workflow.display()),
            1,
        ));
    }
    if !template.exists() {
        return Err(fail(format!("missing template: {}", template.display()), 1));
    }
    let mut b3_skill_files = Vec::new();
    let _ = collect_skill_md_files(&skills, &mut b3_skill_files);
    if b3_skill_files.is_empty() {
        return Err(fail(
            format!("B3_HOME has no SKILL.md under skills: {}", skills.display()),
            1,
        ));
    }

    let use_cursor = matches!(host_name, "cursor" | "all");
    let use_flat_agents_skills = matches!(host_name, "codex" | "antigravity" | "all");
    let use_claude = matches!(host_name, "claude" | "all");

    let product_skills = product_root.join(".cursor").join("skills");
    let cursor_dir = product_root.join(".cursor");
    let cursor_commands_dir = cursor_dir.join("commands");
    let command_dest = cursor_commands_dir.join("b3-ship.md");
    let home_dest = product_root.join(".b3").join("home");
    let home_local_dest = product_root.join(".b3").join("home.local");
    let agents_dest = product_root.join(".agents").join("skills");
    let claude_skills_dest = product_root.join(".claude").join("skills");
    let claude_agents_dest = product_root.join(".claude").join("agents");
    let claude_md_dest = product_root.join("CLAUDE.md");
    let cursor_readme_template = adapters_dir.join("product-cursor-readme.md");
    let agents_md_template = adapters_dir.join("product-agents.md");
    let claude_md_template = adapters_dir.join("product-claude.md");
    let cursor_readme_dest = cursor_dir.join("README.md");
    let agents_md_dest = product_root.join("AGENTS.md");

    if product_skills.is_dir() {
        let mut prod_skill_files = Vec::new();
        let _ = collect_skill_md_files(&product_skills, &mut prod_skill_files);
        if !prod_skill_files.is_empty() {
            return Err(fail(
                format!(
                    "product already has {} SKILL.md under .cursor/skills; refusing to install a duplicate skill tree",
                    prod_skill_files.len()
                ),
                1,
            ));
        }
    }

    if host_name == "cursor" && !force {
        if path_exists_or_link(&agents_dest) {
            return Err(fail(
                "product has .agents/skills; Cursor would duplicate discovery. Remove it, use --force, or install with --host codex only in a Codex-only checkout",
                1,
            ));
        }
        if path_exists_or_link(&claude_skills_dest) {
            return Err(fail(
                "product has .claude/skills; Cursor would duplicate discovery. Remove it or pass --force before a Cursor install",
                1,
            ));
        }
    }

    assert_regular_dir_or_missing(&product_root.join(".b3"), ".b3")?;
    assert_regular_file_or_missing(&home_dest, ".b3/home")?;
    assert_regular_file_or_missing(&home_local_dest, ".b3/home.local")?;
    assert_regular_file_or_missing(&product_root.join(".gitignore"), ".gitignore")?;
    assert_regular_file_or_missing(&agents_md_dest, "AGENTS.md")?;
    if use_claude {
        assert_regular_file_or_missing(&claude_md_dest, "CLAUDE.md")?;
        assert_regular_dir_or_missing(&product_root.join(".claude"), ".claude")?;
        if !force {
            assert_regular_dir_or_missing(&claude_skills_dest, ".claude/skills")?;
        }
    }
    if use_flat_agents_skills {
        assert_regular_dir_or_missing(&product_root.join(".agents"), ".agents")?;
        if !force {
            assert_regular_dir_or_missing(&agents_dest, ".agents/skills")?;
        }
    }
    let home_is_tracked = if home_dest.is_file() && product_root.join(".git").exists() {
        let no_env: [(&str, &str); 0] = [];
        let res = crate::git::run_git(
            &product_root,
            &[
                "--no-optional-locks",
                "ls-files",
                "--error-unmatch",
                "--",
                ".b3/home",
            ],
            &no_env,
            None,
        )
        .map_err(|e| {
            fail(
                format!(
                    "ADAPTER_FAIL: cannot verify Git tracking status of .b3/home (failing closed): {}",
                    e.message
                ),
                1,
            )
        })?;
        match res.exit_code {
            0 => true,
            1 => false,
            code => {
                return Err(fail(
                    format!(
                        "ADAPTER_FAIL: git ls-files failed (exit {code}) while checking .b3/home tracking status (failing closed)"
                    ),
                    1,
                ));
            }
        }
    } else {
        false
    };
    let parse_safe_prev_b3_home = |raw: &str| -> Option<PathBuf> {
        let t = raw.trim();
        if t.is_empty()
            || t.len() > 4096
            || t.chars().any(char::is_control)
            || crate::fs::has_control_chars(t)
        {
            return None;
        }
        let p = Path::new(t);
        if !p.is_absolute()
            || crate::fs::is_unc_or_network_path(t, p)
            || p.components()
                .any(|c| matches!(c, std::path::Component::ParentDir))
            || p.parent().is_none()
        {
            return None;
        }
        let norm = normalize_path_str(t).ok()?;
        let norm_p = PathBuf::from(&norm);
        if norm.is_empty()
            || crate::fs::is_unc_or_network_path(&norm, &norm_p)
            || norm_p.parent().is_none()
            || crate::fs::find_reparse_in_path_hierarchy(&norm_p).is_some()
        {
            return None;
        }
        Some(norm_p)
    };
    let mut prev_b3_home: Option<PathBuf> = None;
    let mut legacy_tracked_notice: Option<String> = None;
    let mut write_local_pointer = false;
    let mut rewrite_home = !home_dest.is_file() || force;

    if home_is_tracked {
        let existing_tracked = fs::read_to_string(&home_dest)
            .ok()
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
        let tracked_same = if let Some(prev_p) = parse_safe_prev_b3_home(&existing_tracked) {
            let norm_ex = normalize_abs_path_str(&prev_p);
            let norm_req = normalize_abs_path_str(&b3_home);
            prev_b3_home = Some(prev_p);
            paths_equal_fs(&norm_ex, &norm_req, cfg!(windows))
        } else {
            false
        };
        if !tracked_same {
            // F05: Never dirty a Git-tracked legacy .b3/home pointer across checkouts.
            // Write the machine-local path to untracked .b3/home.local and emit migration guidance.
            write_local_pointer = true;
            rewrite_home = false;
            let safe_tracked = crate::fs::sanitize_pointer_diag(&existing_tracked);
            legacy_tracked_notice = Some(format!(
                "LEGACY_POINTER_NOTICE: tracked .b3/home points to '{safe_tracked}'; using untracked .b3/home.local for this checkout (Git index and tracked .b3/home untouched). To untrack legacy pointer: git rm --cached .b3/home"
            ));
        } else {
            // Tracked .b3/home already matches requested B3_HOME; never rewrite tracked file.
            rewrite_home = false;
        }
    }

    if write_local_pointer || home_local_dest.is_file() {
        // Post-migration (`.b3/home.local` exists without `.b3/home`): never resurrect `.b3/home`.
        rewrite_home = false;
        if home_local_dest.is_file() {
            let existing_local = fs::read_to_string(&home_local_dest)
                .ok()
                .map(|s| s.trim().to_string())
                .unwrap_or_default();
            if existing_local.is_empty() {
                if !force {
                    return Err(fail(
                        format!(
                            "refusing to overwrite empty or invalid {}. Pass --force to update",
                            home_local_dest.display()
                        ),
                        1,
                    ));
                }
                write_local_pointer = true;
            } else {
                let same_local = if let Some(prev_p) = parse_safe_prev_b3_home(&existing_local) {
                    let norm_ex = normalize_abs_path_str(&prev_p);
                    let norm_req = normalize_abs_path_str(&b3_home);
                    prev_b3_home = Some(prev_p);
                    paths_equal_fs(&norm_ex, &norm_req, cfg!(windows))
                } else {
                    false
                };
                if !same_local && !force {
                    let safe_local = crate::fs::sanitize_pointer_diag(&existing_local);
                    return Err(fail(
                        format!(
                            "refusing to overwrite {} (points to {safe_local}, requested {b3_home_str}). Pass --force to update",
                            home_local_dest.display()
                        ),
                        1,
                    ));
                }
                write_local_pointer = !same_local && force;
            }
        }
    } else if home_dest.is_file() {
        let existing_home = fs::read_to_string(&home_dest)
            .ok()
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
        if existing_home.is_empty() {
            if !force {
                return Err(fail(
                    format!(
                        "refusing to overwrite empty or invalid {}. Pass --force to update",
                        home_dest.display()
                    ),
                    1,
                ));
            }
        } else {
            let same_home = if let Some(prev_p) = parse_safe_prev_b3_home(&existing_home) {
                let norm_ex = normalize_abs_path_str(&prev_p);
                let norm_req = normalize_abs_path_str(&b3_home);
                prev_b3_home = Some(prev_p);
                paths_equal_fs(&norm_ex, &norm_req, cfg!(windows))
            } else {
                false
            };
            if !same_home && !force {
                let safe_home = crate::fs::sanitize_pointer_diag(&existing_home);
                return Err(fail(
                    format!(
                        "refusing to overwrite {} (points to {safe_home}, requested {b3_home_str}). Pass --force to update",
                        home_dest.display()
                    ),
                    1,
                ));
            }
        }
    }

    let mut command_entries = Vec::new();
    if use_cursor {
        assert_regular_dir_or_missing(&cursor_dir, ".cursor")?;
        assert_regular_dir_or_missing(&cursor_commands_dir, ".cursor/commands")?;
        assert_regular_file_or_missing(&cursor_readme_dest, ".cursor/README.md")?;

        for name in get_canonical_markdown_names(&b3_commands) {
            let src_p = b3_commands.join(&name);
            let dest_p = cursor_commands_dir.join(&name);
            assert_regular_file_or_missing(&dest_p, &name)?;
            let rendered = compute_command_payload(&src_p)?;
            let state = inspect_command_state(&dest_p, &rendered);
            if state == ManagedCmdState::UserModified && !force {
                return Err(fail(
                    format!(
                        "refusing to overwrite modified command pointer {}. Re-run with --force to overwrite",
                        dest_p.display()
                    ),
                    1,
                ));
            }
            command_entries.push(CommandEntry {
                src: src_p,
                dest: dest_p,
                rendered,
                state,
            });
        }
    }

    let mut owned_roots: Vec<&Path> = vec![b3_home.as_path()];
    if let Some(ref prev) = prev_b3_home {
        owned_roots.push(prev.as_path());
        // A2/B5: Relocating `.b3/home` to a new B3_HOME while another host's B3-managed links
        // still point to `prev_b3_home` would strand that host. Fail closed before any mutation
        // unless `--host all` is used.
        if host_name != "all"
            && crate::fs::norm_cmp_path(prev) != crate::fs::norm_cmp_path(&b3_home)
        {
            let prev_slice = [prev.as_path()];
            let has_prev_links = |dir: &Path| -> Result<bool, B3Error> {
                match fs::symlink_metadata(dir) {
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
                    Err(e) => {
                        return Err(fail(
                            format!(
                                "RELOCATE_CONFLICT: cannot inspect {} ({e}); fix permissions or rerun with --host all",
                                dir.display()
                            ),
                            1,
                        ));
                    }
                    Ok(meta) => {
                        if crate::fs::is_reparse_or_symlink_meta(&meta) {
                            return super::common::try_is_b3_owned_link(dir, &prev_slice).map_err(
                                |e| {
                                    fail(
                                        format!(
                                            "RELOCATE_CONFLICT: cannot inspect link {} ({e}); fix permissions or rerun with --host all",
                                            dir.display()
                                        ),
                                        1,
                                    )
                                },
                            );
                        }
                        if !meta.is_dir() {
                            return Ok(false);
                        }
                    }
                }
                let rd = fs::read_dir(dir).map_err(|e| {
                    fail(
                        format!(
                            "RELOCATE_CONFLICT: cannot read {} ({e}); fix permissions or rerun with --host all",
                            dir.display()
                        ),
                        1,
                    )
                })?;
                for ent_res in rd {
                    let ent = ent_res.map_err(|e| {
                        fail(
                            format!(
                                "RELOCATE_CONFLICT: cannot read entry in {} ({e}); fix permissions or rerun with --host all",
                                dir.display()
                            ),
                            1,
                        )
                    })?;
                    let ep = ent.path();
                    if super::common::try_is_b3_owned_link(&ep, &prev_slice).map_err(|e| {
                        fail(
                            format!(
                                "RELOCATE_CONFLICT: cannot inspect link {} ({e}); fix permissions or rerun with --host all",
                                ep.display()
                            ),
                            1,
                        )
                    })? {
                        return Ok(true);
                    }
                }
                Ok(false)
            };
            let stranded_agents = !use_flat_agents_skills && has_prev_links(&agents_dest)?;
            let stranded_claude = !use_claude
                && (has_prev_links(&claude_skills_dest)? || has_prev_links(&claude_agents_dest)?);
            if stranded_agents || stranded_claude {
                return Err(fail(
                    "RELOCATE_CONFLICT: other installed host links still point to previous B3_HOME; rerun with --host all to relocate all hosts consistently",
                    1,
                ));
            }
        }
    }
    // Pre-validate every skill/agent destination before mutating .gitignore, .b3/home,
    // commands, or any existing link so a conflict leaves the previous home pointer intact
    // and retry after moving the conflicting path recovers cleanly (R10).
    if use_flat_agents_skills {
        preflight_flat_skill_index(&agents_dest, &skills, &cmd_skills_src, &owned_roots, force)?;
    }
    if use_claude {
        preflight_flat_skill_index(
            &claude_skills_dest,
            &skills,
            &cmd_skills_src,
            &owned_roots,
            force,
        )?;
        if b3_agents.is_dir() {
            preflight_skill_junction(&claude_agents_dest, &b3_agents, &owned_roots, force)?;
        }
    }

    let mut out = Vec::new();
    if host_name == "all" {
        out.push(
            "COEXISTENCE_WARNING: --host all creates .cursor/commands alongside .agents/skills and .claude/skills; Cursor cross-loads .agents/skills and .claude/skills and may duplicate discovery."
                .to_string(),
        );
    }
    let should_write_cursor_readme =
        use_cursor && cursor_readme_template.is_file() && (force || !cursor_readme_dest.is_file());
    if let Some(ref notice) = legacy_tracked_notice {
        out.push(notice.clone());
    }
    if dry_run {
        let ptr_target = if write_local_pointer || home_local_dest.is_file() {
            &home_local_dest
        } else {
            &home_dest
        };
        out.push(format!(
            "dry-run: write {} = {b3_home_str}",
            ptr_target.display()
        ));
        if use_cursor {
            for entry in &command_entries {
                match entry.state {
                    ManagedCmdState::Current => out.push(format!(
                        "dry-run: keep existing {} (up to date)",
                        entry.dest.display()
                    )),
                    ManagedCmdState::Missing => out.push(format!(
                        "dry-run: write {} from {}",
                        entry.dest.display(),
                        entry.src.display()
                    )),
                    other => out.push(format!(
                        "dry-run: refresh {} from {} ({})",
                        entry.dest.display(),
                        entry.src.display(),
                        other.as_str()
                    )),
                }
            }
            if cursor_readme_template.is_file() {
                if should_write_cursor_readme {
                    out.push(format!("dry-run: write {}", cursor_readme_dest.display()));
                } else {
                    out.push(format!(
                        "dry-run: keep existing {} (user-modified)",
                        cursor_readme_dest.display()
                    ));
                }
            }
        }
        if agents_md_dest.exists() {
            out.push(format!(
                "dry-run: keep existing {}",
                agents_md_dest.display()
            ));
        } else if agents_md_template.is_file() {
            out.push(format!(
                "dry-run: write {} from {}",
                agents_md_dest.display(),
                agents_md_template.display()
            ));
        }
        if use_claude {
            if claude_md_dest.exists() {
                out.push(format!(
                    "dry-run: keep existing {}",
                    claude_md_dest.display()
                ));
            } else if claude_md_template.is_file() {
                out.push(format!(
                    "dry-run: write {} from {}",
                    claude_md_dest.display(),
                    claude_md_template.display()
                ));
            }
        }
        out.push(
            "dry-run: gitignore .b3/pr-feedback/, .b3/config.toml, and .b3/home.local".to_string(),
        );
        if use_flat_agents_skills {
            out.push("dry-run: gitignore .agents/skills".to_string());
            out.push(format!(
                "dry-run: flatten {} (one junction per skill + command-skills linked)",
                agents_dest.display()
            ));
        }
        if use_claude {
            out.push("dry-run: gitignore .claude/skills and .claude/agents".to_string());
            out.push(format!(
                "dry-run: flatten {} (one junction per skill + command-skills linked)",
                claude_skills_dest.display()
            ));
            out.push(format!(
                "dry-run: junction {} -> {}",
                claude_agents_dest.display(),
                b3_agents.display()
            ));
        }
        if let Ok(cs) = initialize_personal_config_file(&b3_home, None, true, true) {
            if let Some(msg) = format_personal_config_status(&b3_home, &cs, false) {
                out.push(msg);
            }
        }
        return Ok((out.join("\n"), 0));
    }

    let (ignore_plan, skill_ignore_plan) = update_product_gitignore(&product_root, host_name)?;

    fs::create_dir_all(product_root.join(".b3")).map_err(|e| {
        fail(
            format!("cannot create {}: {e}", product_root.join(".b3").display()),
            1,
        )
    })?;
    if !path_exists_or_link(&agents_md_dest) && agents_md_template.is_file() {
        fs::copy(&agents_md_template, &agents_md_dest)
            .map_err(|e| fail(format!("cannot copy {}: {e}", agents_md_dest.display()), 1))?;
    }
    if use_claude && !path_exists_or_link(&claude_md_dest) && claude_md_template.is_file() {
        fs::copy(&claude_md_template, &claude_md_dest)
            .map_err(|e| fail(format!("cannot copy {}: {e}", claude_md_dest.display()), 1))?;
    }

    if use_cursor {
        fs::create_dir_all(&cursor_commands_dir).map_err(|e| {
            fail(
                format!("cannot create {}: {e}", cursor_commands_dir.display()),
                1,
            )
        })?;
        for entry in &command_entries {
            if entry.state != ManagedCmdState::Current {
                write_utf8_no_bom_lf(&entry.dest, &entry.rendered)?;
            }
        }
        if should_write_cursor_readme {
            fs::copy(&cursor_readme_template, &cursor_readme_dest).map_err(|e| {
                fail(
                    format!("cannot copy {}: {e}", cursor_readme_dest.display()),
                    1,
                )
            })?;
        }
    }

    if use_flat_agents_skills {
        install_flat_skill_index(&agents_dest, &skills, &cmd_skills_src, &owned_roots, force)?;
    }
    if use_claude {
        install_flat_skill_index(
            &claude_skills_dest,
            &skills,
            &cmd_skills_src,
            &owned_roots,
            force,
        )?;
        if b3_agents.is_dir() {
            if let Some(parent) = claude_agents_dest.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| fail(format!("cannot create {}: {e}", parent.display()), 1))?;
            }
            install_skill_junction(&claude_agents_dest, &b3_agents, &owned_roots, force)?;
        }
    }
    // Commit pointer last so an interrupted relocation retains the previous owned root for retry.
    if write_local_pointer {
        write_atomic_lf(&home_local_dest, &b3_home_str)?;
    } else if rewrite_home {
        write_atomic_lf(&home_dest, &b3_home_str)?;
    }

    let config_pref_status =
        initialize_personal_config_file(&b3_home, None, false, true).unwrap_or_default();

    out.push(format!(
        "installed B3 pointer in {}",
        product_root.display()
    ));
    out.push(format!("B3_HOME={b3_home_str}"));
    if use_cursor {
        out.push(format!("command={}", command_dest.display()));
    } else if matches!(host_name, "codex" | "antigravity") {
        out.push(format!(
            "command=command-skills ({})",
            agents_dest.display()
        ));
    } else {
        out.push(format!(
            "command=command-skills ({})",
            claude_skills_dest.display()
        ));
    }
    out.push(format!("agents.md={}", agents_md_dest.display()));
    if use_claude {
        out.push(format!("claude.md={}", claude_md_dest.display()));
    }
    out.push(format!("gitignore.b3={ignore_plan}"));
    out.push(format!("gitignore.skills={skill_ignore_plan}"));
    out.push(format!("model_preferences={config_pref_status}"));
    out.push(format!("host={host_name}"));
    match host_name {
        "codex" => out.push(format!(
            "skills={} (flattened junctions + command-skills linked incl. $b3-ship; gitignored, not copied)",
            agents_dest.display()
        )),
        "antigravity" => out.push(format!(
            "skills={} (flattened junctions + command-skills linked; gitignored, not copied; use b3 install global --host antigravity if Cursor also opens this repo)",
            agents_dest.display()
        )),
        "claude" => out.push(format!(
            "skills={} (flattened junctions + command-skills linked) + {} -> {} (gitignored, not copied)",
            claude_skills_dest.display(),
            claude_agents_dest.display(),
            b3_agents.display()
        )),
        "all" => out.push(format!(
            "skills={} + {} (flattened junctions + command-skills linked incl. $b3-ship) + .cursor/commands",
            agents_dest.display(),
            claude_skills_dest.display()
        )),
        _ => out.push(
            "skills=user-level ~/.cursor/skills/<name> via b3 install global --host cursor (not copied into product)"
                .to_string(),
        ),
    }
    out.push(
        "note: this proves files were written, not host slash-command or skill discovery"
            .to_string(),
    );

    Ok((out.join("\n"), 0))
}
