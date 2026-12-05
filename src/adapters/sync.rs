use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};

use crate::adapters::common::{
    add_canonical_skills, collect_skill_md_files, create_dir_link, format_personal_config_status,
    has_active_path, initialize_personal_config_file, path_exists_or_link, remove_link_only,
    resolve_b3_repo_root_auto, split_yaml_frontmatter, test_link_target, test_path_within_root,
    warn_b3_home_version_mismatch, write_utf8_no_bom_lf,
};
use crate::error::{fail, B3Error};
use crate::fs::{
    assert_regular_dir_or_missing, assert_regular_file_or_missing,
    expand_windows_long_existing_prefix, has_reparse_in_path_steps, is_hex64_lower,
    is_reparse_or_symlink, is_reparse_or_symlink_meta, normalize_abs_path_str,
    resolve_unresolved_path, sha256_bytes_hex, sort_ordinal,
};
use crate::json::{parse_json, JsonValue};

#[derive(Debug, Clone)]
struct FlatSkill {
    name: String,
    source: PathBuf,
}

fn test_skill_source(dir: &Path) -> bool {
    if !dir.is_dir() {
        return false;
    }
    let mut files = Vec::new();
    let _ = collect_skill_md_files(dir, &mut files);
    !files.is_empty()
}

fn is_safe_flat_skill_name(name: &str) -> bool {
    if name.is_empty()
        || name == "."
        || name == ".."
        || name.contains('/')
        || name.contains('\\')
        || name.contains(':')
        || name.contains('\0')
        || name.chars().any(char::is_control)
    {
        return false;
    }
    let mut comps = Path::new(name).components();
    matches!(comps.next(), Some(Component::Normal(_))) && comps.next().is_none()
}

fn read_flat_skill_child(
    dest_root: &Path,
    child_res: std::io::Result<fs::DirEntry>,
) -> Result<(String, PathBuf), B3Error> {
    let child = child_res.map_err(|e| {
        fail(
            format!(
                "cannot read entry in skill index {}: {e}",
                dest_root.display()
            ),
            1,
        )
    })?;
    let cp = child.path();
    let meta = fs::symlink_metadata(&cp)
        .map_err(|e| fail(format!("cannot inspect entry {}: {e}", cp.display()), 1))?;
    if !is_reparse_or_symlink_meta(&meta) {
        return Err(fail(
            format!(
                "existing non-link content in {}; refusing to replace: {}",
                dest_root.display(),
                cp.display()
            ),
            1,
        ));
    }
    let raw_name = child.file_name();
    let Some(name) = raw_name.to_str() else {
        return Err(fail(
            format!(
                "non-UTF-8 entry in {}: {}",
                dest_root.display(),
                cp.display()
            ),
            1,
        ));
    };
    Ok((name.to_string(), cp))
}

fn get_expected_flat_skills(
    skills_source: &Path,
    command_skills_source: &Path,
) -> Result<Vec<FlatSkill>, B3Error> {
    let mut map: BTreeMap<String, PathBuf> = BTreeMap::new();
    let _ = add_canonical_skills(skills_source, &mut map)?;
    if command_skills_source.is_dir() {
        let _ = add_canonical_skills(command_skills_source, &mut map)?;
    }
    let keys = sort_ordinal(map.keys().cloned(), false);
    let mut list = Vec::with_capacity(keys.len());
    for k in keys {
        if !is_safe_flat_skill_name(&k) {
            return Err(fail(format!("unsafe flat skill name '{k}'"), 1));
        }
        if let Some(src) = map.get(&k) {
            list.push(FlatSkill {
                name: k,
                source: src.clone(),
            });
        }
    }
    Ok(list)
}

fn sync_directory_link(
    dest: &Path,
    src: &Path,
    label: &str,
    dry_run: bool,
    out: &mut Vec<String>,
) -> Result<(), B3Error> {
    if path_exists_or_link(dest) {
        if is_reparse_or_symlink(dest) {
            if test_link_target(dest, src, false) {
                out.push(format!(
                    "ok: {} already links to {} ({label})",
                    dest.display(),
                    src.display()
                ));
                return Ok(());
            }
            return Err(fail(
                format!(
                    "existing link {} does not resolve to {}",
                    dest.display(),
                    src.display()
                ),
                1,
            ));
        }
        let is_empty_dir = dest.is_dir()
            && fs::read_dir(dest)
                .map(|mut it| it.next().is_none())
                .unwrap_or(false);
        if is_empty_dir {
            if dry_run {
                out.push(format!(
                    "dry-run: remove empty directory {} then junction to {}",
                    dest.display(),
                    src.display()
                ));
                return Ok(());
            }
            fs::remove_dir(dest).map_err(|e| {
                fail(
                    format!("cannot remove empty directory {} : {e}", dest.display()),
                    1,
                )
            })?;
        } else {
            return Err(fail(
                format!(
                    "existing non-link path with content; refusing to replace: {}",
                    dest.display()
                ),
                1,
            ));
        }
    }

    if dry_run {
        out.push(format!(
            "dry-run: junction {} -> {}",
            dest.display(),
            src.display()
        ));
        return Ok(());
    }

    create_dir_link(dest, src)?;
    if !test_link_target(dest, src, false) {
        return Err(fail(
            format!(
                "link created but verification failed: {} -> {}",
                dest.display(),
                src.display()
            ),
            1,
        ));
    }
    out.push(format!(
        "linked: {} -> {} ({label})",
        dest.display(),
        src.display()
    ));
    Ok(())
}

fn test_flat_skill_index(dest_root: &Path, expected: &[FlatSkill]) -> bool {
    if !dest_root.is_dir() || is_reparse_or_symlink(dest_root) {
        return false;
    }
    let mut expected_names = BTreeSet::new();
    for sk in expected {
        if !is_safe_flat_skill_name(&sk.name) {
            return false;
        }
        expected_names.insert(sk.name.as_str());
        let entry_dest = dest_root.join(&sk.name);
        if !test_link_target(&entry_dest, &sk.source, false) {
            return false;
        }
        if !entry_dest.join("SKILL.md").is_file() {
            return false;
        }
    }
    let Ok(entries) = fs::read_dir(dest_root) else {
        return false;
    };
    for child in entries {
        let Ok(child) = child else {
            return false;
        };
        let name = child.file_name();
        let Some(name_str) = name.to_str() else {
            return false;
        };
        if !expected_names.contains(name_str) {
            return false;
        }
    }
    true
}

fn is_b3_owned_flat_skill_link(link_path: &Path, owned_roots: &[&Path]) -> bool {
    if !is_reparse_or_symlink(link_path) {
        return false;
    }
    let Ok(raw_target) = fs::read_link(link_path) else {
        return false;
    };
    let Some(raw_target_str) = raw_target.to_str() else {
        return false;
    };
    let abs_cand = if raw_target.is_absolute() {
        raw_target.clone()
    } else if let Some(parent) = link_path.parent() {
        resolve_unresolved_path(parent, raw_target_str)
    } else {
        raw_target.clone()
    };
    let cand_raw = normalize_abs_path_str(&abs_cand);
    let cand_norm =
        normalize_abs_path_str(&expand_windows_long_existing_prefix(Path::new(&cand_raw)));
    if cand_norm.is_empty()
        || !Path::new(&cand_raw).is_absolute()
        || !Path::new(&cand_norm).is_absolute()
    {
        return false;
    }
    let parent = link_path.parent().unwrap_or_else(|| Path::new(""));
    let raw_check_path = if raw_target.is_absolute() {
        PathBuf::from(normalize_abs_path_str(&raw_target))
    } else {
        raw_target
    };
    if has_reparse_in_path_steps(parent, &raw_check_path)
        || has_reparse_in_path_steps(parent, Path::new(&cand_raw))
        || has_reparse_in_path_steps(parent, Path::new(&cand_norm))
    {
        return false;
    }
    owned_roots.iter().any(|root| {
        let root_raw = normalize_abs_path_str(root);
        let root_norm =
            normalize_abs_path_str(&expand_windows_long_existing_prefix(Path::new(&root_raw)));
        test_path_within_root(Path::new(&root_norm), Path::new(&cand_norm))
            || test_path_within_root(Path::new(&root_raw), Path::new(&cand_raw))
    })
}

fn ensure_b3_owned_flat_link(
    dest_root: &Path,
    link_path: &Path,
    owned_roots: &[&Path],
    action: &str,
    allow_force: bool,
    force: bool,
) -> Result<(), B3Error> {
    if is_b3_owned_flat_skill_link(link_path, owned_roots) || (allow_force && force) {
        return Ok(());
    }
    let force_hint = if allow_force {
        " (pass --force to replace)"
    } else {
        ""
    };
    Err(fail(
        format!(
            "OWNERSHIP_UNKNOWN: existing unmanaged link in {}; refusing to {action}{force_hint}: {}",
            dest_root.display(),
            link_path.display()
        ),
        1,
    ))
}

fn sync_flat_skill_index(
    dest_root: &Path,
    expected: &[FlatSkill],
    owned_roots: &[&Path],
    label: &str,
    dry_run: bool,
    force: bool,
    out: &mut Vec<String>,
) -> Result<(), B3Error> {
    let mut expected_map = BTreeMap::new();
    for sk in expected {
        if !is_safe_flat_skill_name(&sk.name) {
            return Err(fail(
                format!("unsafe skill name '{}': refusing to join", sk.name),
                1,
            ));
        }
        expected_map.insert(sk.name.as_str(), sk.source.as_path());
    }

    match fs::symlink_metadata(dest_root) {
        Ok(meta) => {
            if is_reparse_or_symlink_meta(&meta) {
                if !force {
                    return Err(fail(
                        format!(
                            "existing link blocks {label} skill index at {} (pass --force to replace)",
                            dest_root.display()
                        ),
                        1,
                    ));
                }
                if dry_run {
                    out.push(format!(
                        "dry-run: remove existing link {} and flatten {}-skill index ({label})",
                        dest_root.display(),
                        expected.len()
                    ));
                    return Ok(());
                }
                remove_link_only(dest_root)?;
            } else if !meta.is_dir() {
                return Err(fail(
                    format!(
                        "existing non-directory path; refusing to replace: {}",
                        dest_root.display()
                    ),
                    1,
                ));
            } else {
                let entries = fs::read_dir(dest_root).map_err(|e| {
                    fail(
                        format!("cannot read skill index {}: {e}", dest_root.display()),
                        1,
                    )
                })?;
                for child_res in entries {
                    let (name, cp) = read_flat_skill_child(dest_root, child_res)?;
                    if let Some(&expected_src) = expected_map.get(name.as_str()) {
                        if !test_link_target(&cp, expected_src, false) {
                            ensure_b3_owned_flat_link(
                                dest_root,
                                &cp,
                                owned_roots,
                                "replace",
                                true,
                                force,
                            )?;
                        }
                    } else {
                        ensure_b3_owned_flat_link(
                            dest_root,
                            &cp,
                            owned_roots,
                            "remove",
                            false,
                            force,
                        )?;
                    }
                }
            }
        }
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => {
            return Err(fail(
                format!("cannot inspect skill index {}: {e}", dest_root.display()),
                1,
            ));
        }
    }

    if dry_run {
        out.push(format!(
            "dry-run: flatten {} with {} skill junctions ({label})",
            dest_root.display(),
            expected.len()
        ));
        return Ok(());
    }

    fs::create_dir_all(dest_root).map_err(|e| {
        fail(
            format!("cannot create skill index {}: {e}", dest_root.display()),
            1,
        )
    })?;
    for sk in expected {
        let entry_dest = dest_root.join(&sk.name);
        match fs::symlink_metadata(&entry_dest) {
            Ok(meta) => {
                if !is_reparse_or_symlink_meta(&meta) {
                    return Err(fail(
                        format!(
                            "existing non-link content in {}; refusing to replace: {}",
                            dest_root.display(),
                            entry_dest.display()
                        ),
                        1,
                    ));
                }
                if test_link_target(&entry_dest, &sk.source, false) {
                    continue;
                }
                ensure_b3_owned_flat_link(
                    dest_root,
                    &entry_dest,
                    owned_roots,
                    "replace",
                    true,
                    force,
                )?;
                remove_link_only(&entry_dest)?;
            }
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => {
                return Err(fail(
                    format!("cannot inspect entry {}: {e}", entry_dest.display()),
                    1,
                ));
            }
        }
        create_dir_link(&entry_dest, &sk.source)?;
    }
    let entries = fs::read_dir(dest_root).map_err(|e| {
        fail(
            format!("cannot read skill index {}: {e}", dest_root.display()),
            1,
        )
    })?;
    for child_res in entries {
        let (name, cp) = read_flat_skill_child(dest_root, child_res)?;
        if !expected_map.contains_key(name.as_str()) {
            ensure_b3_owned_flat_link(dest_root, &cp, owned_roots, "remove", false, force)?;
            remove_link_only(&cp)?;
        }
    }
    if !test_flat_skill_index(dest_root, expected) {
        return Err(fail(
            format!(
                "flattened skill index verification failed: {}",
                dest_root.display()
            ),
            1,
        ));
    }
    out.push(format!(
        "linked: {} ({} flattened skills; {label})",
        dest_root.display(),
        expected.len()
    ));
    Ok(())
}

fn dir_has_one_level_skill(dir: &Path) -> bool {
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if entry.file_type().is_ok_and(|ft| ft.is_dir()) && p.join("SKILL.md").is_file() {
            return true;
        }
    }
    false
}

fn get_antigravity_entry_paths(repo_root: &Path) -> Vec<String> {
    let mut entries = Vec::new();
    let core_skills = repo_root.join("skills");
    if core_skills.is_dir() {
        let mut cat_names = Vec::new();
        if let Ok(rd) = fs::read_dir(&core_skills) {
            for e in rd.flatten() {
                if e.file_type().is_ok_and(|ft| ft.is_dir()) {
                    cat_names.push(e.file_name().to_string_lossy().into_owned());
                }
            }
        }
        cat_names.sort();
        for cat in cat_names {
            if dir_has_one_level_skill(&core_skills.join(&cat)) {
                entries.push(format!("skills/{cat}"));
            }
        }
    }
    let cmd_skills = repo_root.join("adapters").join("command-skills");
    if cmd_skills.is_dir() && dir_has_one_level_skill(&cmd_skills) {
        entries.push("adapters/command-skills".to_string());
    }
    entries
}

fn test_antigravity_manifest(repo_root: &Path, manifest_path: &Path) -> Result<usize, String> {
    if !manifest_path.is_file() {
        return Err(format!("missing manifest: {}", manifest_path.display()));
    }
    let raw = fs::read_to_string(manifest_path)
        .map_err(|_| format!("invalid JSON in {}", manifest_path.display()))?;
    let parsed =
        parse_json(&raw).map_err(|_| format!("invalid JSON in {}", manifest_path.display()))?;
    let Some(entries) = parsed
        .get_exact_unique("entries")
        .map_err(|_| format!("duplicate entries key in {}", manifest_path.display()))?
        .and_then(JsonValue::as_array)
    else {
        return Err(format!(
            "manifest has no entries: {}",
            manifest_path.display()
        ));
    };
    if entries.is_empty() {
        return Err(format!(
            "manifest has no entries: {}",
            manifest_path.display()
        ));
    }

    let mut manifest_paths = Vec::new();
    let mut total_skills = 0usize;
    let mut seen_names = BTreeSet::new();

    for entry in entries {
        let rel_path = entry
            .get_exact_unique("path")
            .map_err(|_| "manifest entry has duplicate path key".to_string())?
            .and_then(JsonValue::as_str)
            .unwrap_or("")
            .to_string();
        if rel_path.is_empty() {
            return Err("manifest entry missing path".to_string());
        }
        if !rel_path.split('/').all(|seg| {
            !seg.is_empty()
                && seg != "."
                && seg != ".."
                && !seg.contains('\\')
                && !seg.contains(':')
                && !seg.contains('\0')
        }) {
            return Err(format!("manifest entry path is unsafe: {rel_path}"));
        }
        manifest_paths.push(rel_path.clone());
        let resolved = repo_root.join(rel_path.replace('/', std::path::MAIN_SEPARATOR_STR));
        if is_reparse_or_symlink(&resolved) || !resolved.is_dir() {
            return Err(format!("manifest entry path not found: {rel_path}"));
        }
        let mut entry_count = 0usize;
        if let Ok(rd) = fs::read_dir(&resolved) {
            for sub in rd.flatten() {
                if !sub.file_type().is_ok_and(|ft| ft.is_dir()) {
                    continue;
                }
                let skill_file = sub.path().join("SKILL.md");
                if !skill_file.is_file() {
                    continue;
                }
                let skill_raw = fs::read_to_string(&skill_file).unwrap_or_default();
                let fm_name = extract_exact_fm_name(&skill_raw).ok_or_else(|| {
                    format!("SKILL.md missing valid name: {}", skill_file.display())
                })?;
                let dir_name = sub.file_name().to_string_lossy().into_owned();
                if fm_name != dir_name {
                    return Err(format!(
                        "skill folder '{dir_name}' does not match frontmatter name '{fm_name}'"
                    ));
                }
                if !seen_names.insert(fm_name.clone()) {
                    return Err(format!("duplicate skill name '{fm_name}'"));
                }
                entry_count += 1;
                total_skills += 1;
            }
        }
        if entry_count < 1 {
            return Err(format!(
                "manifest entry has no 1-level SKILL.md: {rel_path}"
            ));
        }
    }

    for expected in get_antigravity_entry_paths(repo_root) {
        if !manifest_paths.contains(&expected) {
            return Err(format!("manifest missing expected entry: {expected}"));
        }
    }
    if total_skills < 1 {
        return Err("manifest resolved 0 skills".to_string());
    }
    Ok(total_skills)
}

fn render_antigravity_manifest(entries: &[String]) -> String {
    let mut json_lines = Vec::new();
    json_lines.push("{".to_string());
    json_lines.push("  \"entries\": [".to_string());
    for (i, e) in entries.iter().enumerate() {
        let comma = if i + 1 < entries.len() { "," } else { "" };
        let entry_json =
            JsonValue::obj(vec![("path".to_string(), JsonValue::str(e))]).to_json_string();
        json_lines.push(format!("    {entry_json}{comma}"));
    }
    json_lines.push("  ]".to_string());
    json_lines.push("}".to_string());
    format!("{}\n", json_lines.join("\n"))
}

fn check_antigravity_manifest_ownership(
    manifest_path: &Path,
    sidecar_path: &Path,
) -> Result<(), B3Error> {
    if !manifest_path.is_file() {
        return Ok(());
    }
    let raw = fs::read(manifest_path)
        .map_err(|e| fail(format!("cannot read {}: {e}", manifest_path.display()), 1))?;
    if sidecar_path.is_file() {
        let recorded = fs::read_to_string(sidecar_path)
            .map_err(|e| fail(format!("cannot read {}: {e}", sidecar_path.display()), 1))?;
        let recorded = recorded.trim();
        if !is_hex64_lower(recorded) {
            return Err(fail(
                format!(
                    "OWNERSHIP_UNKNOWN: corrupt B3 manifest sidecar at {}; refusing to overwrite without --force",
                    sidecar_path.display()
                ),
                1,
            ));
        }
        if sha256_bytes_hex(&raw) == recorded {
            return Ok(());
        }
        return Err(fail(
            format!(
                "OWNERSHIP_MODIFIED: .agents/skills.json at {} was modified since last B3 sync; refusing to overwrite without --force",
                manifest_path.display()
            ),
            1,
        ));
    }
    Err(fail(
        format!(
            "OWNERSHIP_UNKNOWN: existing .agents/skills.json at {} has no B3 ownership record ({}); refusing to adopt or overwrite without --force",
            manifest_path.display(),
            sidecar_path.display()
        ),
        1,
    ))
}

fn read_cursor_rules_sidecar(sidecar_path: &Path) -> Result<BTreeMap<String, String>, B3Error> {
    assert_regular_file_or_missing(sidecar_path, ".cursor/rules/.b3-rules-manifest.sha256")?;
    let mut map = BTreeMap::new();
    if !sidecar_path.is_file() {
        return Ok(map);
    }
    let raw = fs::read_to_string(sidecar_path)
        .map_err(|e| fail(format!("cannot read {}: {e}", sidecar_path.display()), 1))?;
    for line in raw.replace("\r\n", "\n").lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Some((name, hex)) = trimmed.split_once('=') else {
            return Err(fail(
                format!(
                    "OWNERSHIP_UNKNOWN: corrupt Cursor rules sidecar at {}; refusing to overwrite without --force",
                    sidecar_path.display()
                ),
                1,
            ));
        };
        if !name.ends_with(".mdc")
            || name.contains('/')
            || name.contains('\\')
            || name.contains(':')
            || name.contains('\0')
            || name == ".."
            || !is_hex64_lower(hex)
        {
            return Err(fail(
                format!(
                    "OWNERSHIP_UNKNOWN: invalid entry in Cursor rules sidecar at {}; refusing to overwrite without --force",
                    sidecar_path.display()
                ),
                1,
            ));
        }
        if map.insert(name.to_string(), hex.to_string()).is_some() {
            return Err(fail(
                format!(
                    "OWNERSHIP_UNKNOWN: duplicate entry in Cursor rules sidecar at {}; refusing to overwrite without --force",
                    sidecar_path.display()
                ),
                1,
            ));
        }
    }
    Ok(map)
}

fn write_cursor_rules_sidecar(
    sidecar_path: &Path,
    hashes: &BTreeMap<String, String>,
) -> Result<(), B3Error> {
    let mut lines = Vec::with_capacity(hashes.len());
    for (name, hex) in hashes {
        lines.push(format!("{name}={hex}"));
    }
    let body = if lines.is_empty() {
        String::new()
    } else {
        format!("{}\n", lines.join("\n"))
    };
    write_utf8_no_bom_lf(sidecar_path, &body)
}

#[derive(Debug, Clone)]
struct CanonicalRule {
    stem: String,
    always_apply: bool,
    description: String,
}

fn collect_canonical_rules(rules_dir: &Path) -> Result<Vec<CanonicalRule>, B3Error> {
    if !rules_dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut paths = Vec::new();
    let rd = fs::read_dir(rules_dir)
        .map_err(|e| fail(format!("cannot read {}: {e}", rules_dir.display()), 1))?;
    for entry in rd.flatten() {
        if !entry.file_type().is_ok_and(|ft| ft.is_file()) {
            continue;
        }
        let p = entry.path();
        if p.extension().and_then(|e| e.to_str()) != Some("md") {
            continue;
        }
        paths.push(p);
    }
    paths.sort();

    let mut rules = Vec::new();
    for p in paths {
        let sf = split_yaml_frontmatter(&p, false)?;
        if !sf.has_frontmatter {
            continue;
        }
        let mut rule_type = String::new();
        let mut strength = String::new();
        let mut scope = String::new();
        for line in &sf.fm_lines {
            if let Some((k, v)) = line.split_once(':') {
                let key = k.trim();
                let val = v.trim();
                match key {
                    "type" => rule_type = val.to_string(),
                    "strength" => strength = val.to_string(),
                    "scope" => scope = val.to_string(),
                    _ => {}
                }
            }
        }
        if rule_type != "rule" {
            continue;
        }
        let stem = p
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();
        if stem.is_empty() {
            continue;
        }
        let mut heading = String::new();
        let mut summary = String::new();
        for b in sf.body.lines() {
            let t = b.trim();
            if t.is_empty() {
                continue;
            }
            if heading.is_empty() && t.starts_with("# ") {
                heading = t.trim_start_matches("# ").trim().to_string();
                continue;
            }
            summary = t.to_string();
            break;
        }
        let raw_desc = match (heading.is_empty(), summary.is_empty()) {
            (false, false) => format!("{heading} — {summary}"),
            (false, true) => heading,
            (true, false) => summary,
            (true, true) => format!("Portable B3 rule: {stem}"),
        };
        let description: String = raw_desc.chars().take(160).collect();
        rules.push(CanonicalRule {
            stem,
            always_apply: strength == "hard" && scope == "global",
            description,
        });
    }
    Ok(rules)
}

fn render_cursor_rule_mdc(rule: &CanonicalRule) -> String {
    let escaped_desc = rule.description.replace('\\', "\\\\").replace('"', "\\\"");
    format!(
        "---\ndescription: \"{escaped_desc}\"\nalwaysApply: {}\n---\n<!-- b3-generated-cursor-rule: source=rules/{}.md -->\n\nFollow the portable {} rule:\n\n@rules/{}.md\n",
        rule.always_apply, rule.stem, rule.stem, rule.stem
    )
}

fn sync_cursor_rules(
    root: &Path,
    dry_run: bool,
    verify_only: bool,
    force: bool,
    out: &mut Vec<String>,
) -> Result<(), B3Error> {
    let rules = collect_canonical_rules(&root.join("rules"))?;
    if rules.is_empty() {
        return Err(fail(
            format!(
                "no canonical rules found under {}",
                root.join("rules").display()
            ),
            1,
        ));
    }
    let cursor_dir = root.join(".cursor");
    let rules_dest = cursor_dir.join("rules");
    let sidecar_path = rules_dest.join(".b3-rules-manifest.sha256");
    assert_regular_dir_or_missing(&cursor_dir, ".cursor")?;
    assert_regular_dir_or_missing(&rules_dest, ".cursor/rules")?;
    assert_regular_file_or_missing(&sidecar_path, ".cursor/rules/.b3-rules-manifest.sha256")?;

    let mut expected_stems = BTreeSet::new();
    for r in &rules {
        expected_stems.insert(r.stem.as_str());
    }

    if verify_only {
        if !rules_dest.is_dir() {
            return Err(fail(
                format!(
                    "verify failed: missing generated Cursor rules directory {}",
                    rules_dest.display()
                ),
                1,
            ));
        }
        let sidecar = read_cursor_rules_sidecar(&sidecar_path)?;
        for r in &rules {
            let mdc_path = rules_dest.join(format!("{}.mdc", r.stem));
            assert_regular_file_or_missing(&mdc_path, &format!(".cursor/rules/{}.mdc", r.stem))?;
            if !mdc_path.is_file() {
                return Err(fail(
                    format!("verify failed: missing {}", mdc_path.display()),
                    1,
                ));
            }
            let raw = fs::read_to_string(&mdc_path)
                .map_err(|e| fail(format!("verify failed: {}: {e}", mdc_path.display()), 1))?;
            let expected_content = render_cursor_rule_mdc(r);
            if raw != expected_content {
                return Err(fail(
                    format!(
                        "verify failed: {} does not match exact generated wrapper for canonical rules/{}.md (alwaysApply: {})",
                        mdc_path.display(),
                        r.stem,
                        r.always_apply
                    ),
                    1,
                ));
            }
        }
        if let Ok(rd) = fs::read_dir(&rules_dest) {
            for entry in rd.flatten() {
                let p = entry.path();
                if p.extension().and_then(|e| e.to_str()) != Some("mdc") {
                    continue;
                }
                let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("");
                if expected_stems.contains(stem) {
                    continue;
                }
                if is_reparse_or_symlink(&p) {
                    return Err(fail(
                        format!(
                            "verify failed: reparse link found in Cursor rules: {}",
                            p.display()
                        ),
                        1,
                    ));
                }
                let file_name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
                let has_marker = fs::read_to_string(&p)
                    .ok()
                    .is_some_and(|raw| raw.contains("<!-- b3-generated-cursor-rule:"));
                if sidecar.contains_key(file_name) || has_marker {
                    return Err(fail(
                        format!(
                            "verify failed: stale B3-generated Cursor rule wrapper found at {}",
                            p.display()
                        ),
                        1,
                    ));
                }
            }
        }
        return Ok(());
    }

    let sidecar = if force {
        read_cursor_rules_sidecar(&sidecar_path).unwrap_or_default()
    } else {
        read_cursor_rules_sidecar(&sidecar_path)?
    };

    for r in &rules {
        let file_name = format!("{}.mdc", r.stem);
        let mdc_path = rules_dest.join(&file_name);
        assert_regular_file_or_missing(&mdc_path, &format!(".cursor/rules/{file_name}"))?;
        if !force && mdc_path.is_file() {
            let desired = render_cursor_rule_mdc(r);
            let raw_bytes = fs::read(&mdc_path)
                .map_err(|e| fail(format!("cannot read {}: {e}", mdc_path.display()), 1))?;
            let exact_unchanged = raw_bytes == desired.as_bytes();
            let sidecar_unchanged = sidecar
                .get(&file_name)
                .is_some_and(|recorded| *recorded == sha256_bytes_hex(&raw_bytes));
            if !exact_unchanged && !sidecar_unchanged {
                return Err(fail(
                    format!(
                        "existing modified or unmanaged .cursor/rules/{file_name} at {}; refusing to overwrite without --force",
                        mdc_path.display()
                    ),
                    1,
                ));
            }
        }
    }

    let mut stale_paths = Vec::new();
    let mut stale_conflicts = Vec::new();
    for (file_name, recorded_sha) in &sidecar {
        let stem = file_name.strip_suffix(".mdc").unwrap_or("");
        if expected_stems.contains(stem) {
            continue;
        }
        let p = rules_dest.join(file_name);
        assert_regular_file_or_missing(&p, &format!(".cursor/rules/{file_name}"))?;
        if p.is_file() {
            if force {
                stale_paths.push(p);
            } else {
                let bytes = fs::read(&p)
                    .map_err(|e| fail(format!("cannot read {}: {e}", p.display()), 1))?;
                if sha256_bytes_hex(&bytes) == *recorded_sha {
                    stale_paths.push(p);
                } else {
                    stale_conflicts.push(p.display().to_string());
                }
            }
        }
    }
    if rules_dest.is_dir() {
        if let Ok(rd) = fs::read_dir(&rules_dest) {
            for entry in rd.flatten() {
                let p = entry.path();
                if p.extension().and_then(|e| e.to_str()) != Some("mdc") {
                    continue;
                }
                let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("");
                if expected_stems.contains(stem) {
                    continue;
                }
                let file_name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
                if sidecar.contains_key(file_name) || is_reparse_or_symlink(&p) {
                    continue;
                }
                if fs::read_to_string(&p)
                    .ok()
                    .is_some_and(|raw| raw.contains("<!-- b3-generated-cursor-rule:"))
                {
                    if force {
                        stale_paths.push(p);
                    } else {
                        stale_conflicts.push(p.display().to_string());
                    }
                }
            }
        }
    }
    if !stale_conflicts.is_empty() {
        return Err(fail(
            format!(
                "STALE_RULE_CONFLICT: modified stale B3 Cursor rule wrapper(s) preserved at {}; resolve manually by reviewing edits and removing/renaming the stale file (or re-run 'b3 sync --host cursor --force' to prune)",
                stale_conflicts.join(", ")
            ),
            1,
        ));
    }

    if dry_run {
        out.push(format!(
            "dry-run: sync {} Cursor rule wrapper(s) in {} (prune {} stale)",
            rules.len(),
            rules_dest.display(),
            stale_paths.len()
        ));
        return Ok(());
    }

    fs::create_dir_all(&rules_dest)
        .map_err(|e| fail(format!("cannot create {}: {e}", rules_dest.display()), 1))?;
    let mut written = 0usize;
    let mut next_hashes = BTreeMap::new();
    for r in &rules {
        let file_name = format!("{}.mdc", r.stem);
        let mdc_path = rules_dest.join(&file_name);
        let desired = render_cursor_rule_mdc(r);
        let unchanged = fs::read_to_string(&mdc_path).ok().as_deref() == Some(desired.as_str());
        if !unchanged {
            write_utf8_no_bom_lf(&mdc_path, &desired)?;
            written += 1;
        }
        next_hashes.insert(file_name, sha256_bytes_hex(desired.as_bytes()));
    }
    for stale in &stale_paths {
        fs::remove_file(stale)
            .map_err(|e| fail(format!("cannot prune {}: {e}", stale.display()), 1))?;
    }
    write_cursor_rules_sidecar(&sidecar_path, &next_hashes)?;
    out.push(format!(
        "synced: {} ({} Cursor rule wrappers; {} updated, {} pruned)",
        rules_dest.display(),
        rules.len(),
        written,
        stale_paths.len()
    ));
    Ok(())
}

fn extract_exact_fm_name(raw: &str) -> Option<String> {
    let clean = raw.strip_prefix('\u{FEFF}').unwrap_or(raw);
    let norm = clean.replace("\r\n", "\n").replace('\r', "\n");
    let mut lines = norm.split('\n');
    if lines.next()?.trim() != "---" {
        return None;
    }
    let mut candidate_name: Option<String> = None;
    for line in lines {
        if line.trim() == "---" {
            return candidate_name;
        }
        if candidate_name.is_none() {
            if let Some(rest) = line.trim_end().strip_prefix("name:") {
                let candidate = rest.trim();
                if !candidate.is_empty()
                    && candidate
                        .bytes()
                        .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'-'))
                {
                    candidate_name = Some(candidate.to_string());
                }
            }
        }
    }
    None
}

fn sync_personal_config(home_dir: &Path, dry_run: bool, verify_only: bool, out: &mut Vec<String>) {
    if dry_run || verify_only || std::env::var("B3_SKIP_CONFIG_INIT").ok().as_deref() == Some("1") {
        return;
    }
    if let Ok(status) = initialize_personal_config_file(home_dir, None, false, true) {
        if let Some(msg) = format_personal_config_status(home_dir, &status, true) {
            out.push(msg);
        }
    }
}

/// Executes `b3 sync` for `cursor|codex|claude|antigravity`.
pub fn run(
    repo_root_raw: &str,
    host_name: &str,
    dry_run: bool,
    verify_only: bool,
    force: bool,
) -> Result<(String, i32), B3Error> {
    if !matches!(host_name, "cursor" | "codex" | "claude" | "antigravity") {
        return Err(fail(
            "Usage: b3 sync --host cursor|codex|claude|antigravity [--repo-root <dir>] [--dry-run] [--verify-only] [--force]",
            1,
        ));
    }

    let root_resolved = resolve_b3_repo_root_auto(repo_root_raw)?;
    let root = PathBuf::from(normalize_abs_path_str(&root_resolved));
    warn_b3_home_version_mismatch(&root);
    if !verify_only && is_reparse_or_symlink(&root) {
        return Err(fail(
            format!("refusing to sync link-based repo root: {}", root.display()),
            1,
        ));
    }
    let skills_source = root.join("skills");
    let commands_source = root.join("commands");
    let agents_source = root.join("agents");
    let command_skills_source = root.join("adapters").join("command-skills");

    if !test_skill_source(&skills_source) {
        return Err(fail(
            format!(
                "Skills source missing or has no SKILL.md: {}",
                skills_source.display()
            ),
            1,
        ));
    }

    let cursor_skills_dest = root.join(".cursor").join("skills");
    let cursor_commands_dest = root.join(".cursor").join("commands");
    let cursor_agents_dest = root.join(".cursor").join("agents");
    let codex_skills_dest = root.join(".agents").join("skills");
    let claude_skills_dest = root.join(".claude").join("skills");
    let claude_agents_dest = root.join(".claude").join("agents");
    let antigravity_manifest = root.join(".agents").join("skills.json");
    let antigravity_sidecar = root.join(".agents").join(".b3-skills-manifest.sha256");

    let mut out = Vec::new();

    match host_name {
        "antigravity" => {
            if has_active_path(&codex_skills_dest) {
                eprintln!(
                    "WARNING: coexistence notice: .agents/skills exists alongside .agents/skills.json; Antigravity may double-discover skills."
                );
            }
            assert_regular_dir_or_missing(&root.join(".agents"), ".agents")?;
            assert_regular_file_or_missing(&antigravity_manifest, ".agents/skills.json")?;
            assert_regular_file_or_missing(
                &antigravity_sidecar,
                ".agents/.b3-skills-manifest.sha256",
            )?;
            let entries = get_antigravity_entry_paths(&root);
            if entries.is_empty() {
                return Err(fail(
                    format!(
                        "no 1-level skill category directories found under {}",
                        skills_source.display()
                    ),
                    1,
                ));
            }
            let json_text = render_antigravity_manifest(&entries);

            if verify_only {
                let count = test_antigravity_manifest(&root, &antigravity_manifest)
                    .map_err(|reason| fail(format!("verify failed: {reason}"), 1))?;
                check_antigravity_manifest_ownership(&antigravity_manifest, &antigravity_sidecar)?;
                let raw = fs::read(&antigravity_manifest).map_err(|e| {
                    fail(
                        format!(
                            "verify failed: cannot read {}: {e}",
                            antigravity_manifest.display()
                        ),
                        1,
                    )
                })?;
                if raw != json_text.as_bytes() {
                    return Err(fail(
                        format!(
                            "verify failed: .agents/skills.json at {} has drifted from expected canonical B3 manifest; re-run 'b3 sync --host antigravity'",
                            antigravity_manifest.display()
                        ),
                        1,
                    ));
                }
                return Ok((
                    format!(
                        "verify ok: {} (antigravity); {count} SKILL.md entries visible",
                        antigravity_manifest.display()
                    ),
                    0,
                ));
            }

            if !force {
                check_antigravity_manifest_ownership(&antigravity_manifest, &antigravity_sidecar)?;
            }

            if dry_run {
                return Ok((
                    format!(
                        "dry-run: write {} with {} entries ({})",
                        antigravity_manifest.display(),
                        entries.len(),
                        entries.join(", ")
                    ),
                    0,
                ));
            }

            write_utf8_no_bom_lf(&antigravity_manifest, &json_text)?;
            write_utf8_no_bom_lf(
                &antigravity_sidecar,
                &format!("{}\n", sha256_bytes_hex(json_text.as_bytes())),
            )?;
            let count = test_antigravity_manifest(&root, &antigravity_manifest)
                .map_err(|r| fail(format!("manifest written but verification failed: {r}"), 1))?;
            sync_personal_config(&root, dry_run, verify_only, &mut out);
            out.push(format!(
                "synced: {} (antigravity); {count} SKILL.md entries visible",
                antigravity_manifest.display()
            ));
            out.push(
                "note: this proves .agents/skills.json resolves to 1-level SKILL.md entries, not Antigravity runtime discovery"
                    .to_string(),
            );
            Ok((out.join("\n"), 0))
        }
        "cursor" => {
            if !commands_source.is_dir() {
                return Err(fail(
                    format!("Commands source missing: {}", commands_source.display()),
                    1,
                ));
            }
            if !agents_source.is_dir() {
                return Err(fail(
                    format!("Agents source missing: {}", agents_source.display()),
                    1,
                ));
            }
            assert_regular_dir_or_missing(&root.join(".cursor"), ".cursor")?;
            if verify_only {
                let ok = test_link_target(&cursor_skills_dest, &skills_source, false)
                    && test_skill_source(&cursor_skills_dest)
                    && test_link_target(&cursor_commands_dest, &commands_source, false)
                    && test_link_target(&cursor_agents_dest, &agents_source, false);
                if !ok {
                    return Err(fail(
                        "verify failed: .cursor/{skills,commands,agents} links are missing or invalid; re-run 'b3 sync --host cursor'",
                        1,
                    ));
                }
                sync_cursor_rules(&root, false, true, force, &mut out)?;
                return Ok((
                    "verify ok: .cursor/{skills,commands,agents,rules} -> canonical root (cursor)"
                        .to_string(),
                    0,
                ));
            }
            if !force {
                if has_active_path(&codex_skills_dest) {
                    return Err(fail(
                        "coexistence guard: .agents/skills exists; Cursor cross-loads it and would duplicate skills. Remove .agents/skills or re-run with --force",
                        1,
                    ));
                }
                if has_active_path(&claude_skills_dest) {
                    return Err(fail(
                        "coexistence guard: .claude/skills exists; Cursor cross-loads it and would duplicate skills. Remove .claude/skills or re-run with --force",
                        1,
                    ));
                }
            }
            if !dry_run {
                let mut rule_preflight = Vec::new();
                sync_cursor_rules(&root, true, false, force, &mut rule_preflight)?;
            }
            sync_directory_link(
                &cursor_skills_dest,
                &skills_source,
                "cursor skills",
                dry_run,
                &mut out,
            )?;
            sync_directory_link(
                &cursor_commands_dest,
                &commands_source,
                "cursor commands",
                dry_run,
                &mut out,
            )?;
            sync_directory_link(
                &cursor_agents_dest,
                &agents_source,
                "cursor agents",
                dry_run,
                &mut out,
            )?;
            sync_cursor_rules(&root, dry_run, false, force, &mut out)?;
            sync_personal_config(&root, dry_run, verify_only, &mut out);
            out.push(
                "note: this proves filesystem links, not Cursor runtime skill discovery"
                    .to_string(),
            );
            Ok((out.join("\n"), 0))
        }
        "codex" => {
            assert_regular_dir_or_missing(&root.join(".agents"), ".agents")?;
            let expected_flat = get_expected_flat_skills(&skills_source, &command_skills_source)?;
            if verify_only {
                if test_flat_skill_index(&codex_skills_dest, &expected_flat) {
                    return Ok((
                        format!(
                            "verify ok: {} ({} flattened skills; codex)",
                            codex_skills_dest.display(),
                            expected_flat.len()
                        ),
                        0,
                    ));
                }
                return Err(fail(
                    format!(
                        "verify failed: {} is not a valid flattened skill index; re-run 'b3 sync --host codex'",
                        codex_skills_dest.display()
                    ),
                    1,
                ));
            }
            if !force && has_active_path(&cursor_skills_dest) {
                return Err(fail(
                    "coexistence guard: .cursor/skills exists; Cursor cross-loads .agents/skills and would duplicate skills. Remove .cursor/skills or re-run with --force",
                    1,
                ));
            }
            if antigravity_manifest.is_file() {
                eprintln!(
                    "WARNING: coexistence notice: .agents/skills.json exists for Antigravity; if Antigravity also opens this checkout, it may read both .agents/skills.json and .agents/skills."
                );
            }
            let owned_roots = [skills_source.as_path(), command_skills_source.as_path()];
            sync_flat_skill_index(
                &codex_skills_dest,
                &expected_flat,
                &owned_roots,
                "codex",
                dry_run,
                force,
                &mut out,
            )?;
            sync_personal_config(&root, dry_run, verify_only, &mut out);
            out.push(
                "note: this proves filesystem links, not Codex runtime skill discovery".to_string(),
            );
            Ok((out.join("\n"), 0))
        }
        "claude" => {
            if !agents_source.is_dir() {
                return Err(fail(
                    format!("Agents source missing: {}", agents_source.display()),
                    1,
                ));
            }
            assert_regular_dir_or_missing(&root.join(".claude"), ".claude")?;
            let expected_flat = get_expected_flat_skills(&skills_source, &command_skills_source)?;
            if verify_only {
                if test_flat_skill_index(&claude_skills_dest, &expected_flat)
                    && test_link_target(&claude_agents_dest, &agents_source, false)
                {
                    return Ok((
                        format!(
                            "verify ok: {} ({} flattened skills) + {} -> {} (claude)",
                            claude_skills_dest.display(),
                            expected_flat.len(),
                            claude_agents_dest.display(),
                            agents_source.display()
                        ),
                        0,
                    ));
                }
                return Err(fail(
                    "verify failed: .claude/skills or .claude/agents link is missing or invalid; re-run 'b3 sync --host claude'",
                    1,
                ));
            }
            if !force && has_active_path(&cursor_skills_dest) {
                return Err(fail(
                    "coexistence guard: .cursor/skills exists; Cursor cross-loads .claude/skills and would duplicate skills. Remove .cursor/skills or re-run with --force",
                    1,
                ));
            }
            let owned_roots = [skills_source.as_path(), command_skills_source.as_path()];
            sync_flat_skill_index(
                &claude_skills_dest,
                &expected_flat,
                &owned_roots,
                "claude",
                dry_run,
                force,
                &mut out,
            )?;
            sync_directory_link(
                &claude_agents_dest,
                &agents_source,
                "claude agents",
                dry_run,
                &mut out,
            )?;
            sync_personal_config(&root, dry_run, verify_only, &mut out);
            out.push(
                "note: this proves filesystem links, not Claude Code runtime skill discovery"
                    .to_string(),
            );
            Ok((out.join("\n"), 0))
        }
        _ => unreachable!(),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        collect_canonical_rules, extract_exact_fm_name, is_safe_flat_skill_name,
        render_antigravity_manifest, sync_flat_skill_index, test_flat_skill_index, FlatSkill,
    };
    use crate::adapters::common::create_dir_link;
    use crate::json::{parse_json, JsonValue};
    use std::fs;

    #[test]
    fn collect_canonical_rules_handles_utf8_bom_frontmatter() {
        let tmp = std::env::temp_dir().join(format!(
            "b3-sync-bom-{}-{}",
            std::process::id(),
            crate::fs::next_tmp_suffix()
        ));
        let rules_dir = tmp.join("rules");
        fs::create_dir_all(&rules_dir).expect("mkdir rules");
        fs::write(
            rules_dir.join("bom-rule.md"),
            "\u{FEFF}---\ntype: rule\nstrength: hard\nscope: global\n---\n# BOM Rule\n\nStill parsed.\n",
        )
        .expect("write bom rule");

        let rules = collect_canonical_rules(&rules_dir).expect("collect rules");
        assert_eq!(rules.len(), 1);
        assert_eq!(rules[0].stem, "bom-rule");
        assert!(rules[0].always_apply);
        assert!(rules[0].description.contains("BOM Rule"));

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn render_antigravity_manifest_escapes_json_paths() {
        let entries = vec![
            "skills/a\"b\\c".to_string(),
            "adapters/command-skills".to_string(),
        ];
        let rendered = render_antigravity_manifest(&entries);
        let parsed = parse_json(&rendered).expect("valid JSON");
        let arr = parsed
            .get_exact_unique("entries")
            .unwrap()
            .and_then(JsonValue::as_array)
            .unwrap();
        assert_eq!(arr.len(), 2);
        assert_eq!(
            arr[0]
                .get_exact_unique("path")
                .unwrap()
                .and_then(JsonValue::as_str),
            Some("skills/a\"b\\c")
        );
    }

    #[test]
    fn extract_exact_fm_name_strips_bom_and_stops_at_closing_delimiter() {
        assert_eq!(
            extract_exact_fm_name("\u{FEFF}---\nname: my-skill\n---\nname: spoofed\n"),
            Some("my-skill".to_string())
        );
        assert_eq!(
            extract_exact_fm_name("---\ndescription: no name\n---\nname: spoofed-in-body\n"),
            None
        );
        assert_eq!(extract_exact_fm_name("name: no-frontmatter\n"), None);
    }

    #[test]
    fn flat_skill_index_rejects_unsafe_names_and_fails_closed_on_invalid_entries() {
        for bad in [
            "",
            ".",
            "..",
            "../escape",
            "a/b",
            "a\\b",
            "C:foo",
            "a\0b",
            "a\nb",
        ] {
            assert!(!is_safe_flat_skill_name(bad), "expected unsafe: {bad:?}");
        }
        assert!(is_safe_flat_skill_name("context-engineering"));

        let tmp = std::env::temp_dir().join(format!(
            "b3-sync-flat-{}-{}",
            std::process::id(),
            crate::fs::next_tmp_suffix()
        ));
        let skills_root = tmp.join("src");
        let skill_src = skills_root.join("my-skill");
        let owned_roots = [skills_root.as_path()];
        fs::create_dir_all(&skill_src).expect("mkdir skill_src");
        fs::write(
            skill_src.join("SKILL.md"),
            "---\nname: my-skill\ndescription: test\n---\n# test\n",
        )
        .expect("write SKILL.md");

        let dest_root = tmp.join("dest/skills");
        let unsafe_expected = vec![FlatSkill {
            name: "../escape".to_string(),
            source: skill_src.clone(),
        }];
        let mut out = Vec::new();
        let err = sync_flat_skill_index(
            &dest_root,
            &unsafe_expected,
            &owned_roots,
            "codex",
            false,
            true,
            &mut out,
        )
        .expect_err("unsafe skill name must fail closed");
        assert!(
            err.message.contains("unsafe skill name"),
            "msg={}",
            err.message
        );
        assert!(
            !dest_root.exists(),
            "unsafe skill name must not create dest_root"
        );
        assert!(!test_flat_skill_index(&dest_root, &unsafe_expected));

        // Non-link regular file in dest_root fails closed even with dry_run/force and is preserved
        fs::create_dir_all(&dest_root).expect("mkdir dest_root");
        let note_file = dest_root.join("user-note.txt");
        fs::write(&note_file, "keep-me\n").expect("write note");
        let valid_expected = vec![FlatSkill {
            name: "my-skill".to_string(),
            source: skill_src.clone(),
        }];
        for (dry_run, force) in [(false, false), (false, true), (true, true)] {
            let err = sync_flat_skill_index(
                &dest_root,
                &valid_expected,
                &owned_roots,
                "codex",
                dry_run,
                force,
                &mut out,
            )
            .expect_err("non-link file in dest_root must fail closed");
            assert!(
                err.message.contains("existing non-link content in")
                    && err.message.contains("refusing to replace:"),
                "msg={}",
                err.message
            );
            assert_eq!(fs::read_to_string(&note_file).unwrap(), "keep-me\n");
        }
        assert!(!test_flat_skill_index(&dest_root, &valid_expected));
        fs::remove_file(&note_file).expect("rm note");

        // Retired B3-owned (even dangling) link fails test_flat_skill_index and is safely pruned
        let retired_target = skills_root.join("retired-b3");
        fs::create_dir_all(&retired_target).expect("mkdir retired_target");
        let retired_link = dest_root.join("retired-b3");
        create_dir_link(&retired_link, &retired_target).expect("create retired B3 link");
        fs::remove_dir(&retired_target).expect("retire target dir so link becomes dangling");
        assert!(!test_flat_skill_index(&dest_root, &valid_expected));

        sync_flat_skill_index(
            &dest_root,
            &valid_expected,
            &owned_roots,
            "codex",
            false,
            false,
            &mut out,
        )
        .expect("sync should prune retired B3-owned link");
        assert!(!crate::adapters::common::path_exists_or_link(&retired_link));
        assert!(test_flat_skill_index(&dest_root, &valid_expected));

        // Unlisted external/user-owned link must fail closed and be preserved even with --force
        let ext_target = tmp.join("ext-target");
        fs::create_dir_all(&ext_target).expect("mkdir ext_target");
        fs::write(ext_target.join("sentinel.txt"), "safe\n").expect("write sentinel");
        let user_link = dest_root.join("user-linked");
        create_dir_link(&user_link, &ext_target).expect("create user link");
        assert!(!test_flat_skill_index(&dest_root, &valid_expected));

        for (dry_run, force) in [(false, false), (false, true), (true, true)] {
            let err = sync_flat_skill_index(
                &dest_root,
                &valid_expected,
                &owned_roots,
                "codex",
                dry_run,
                force,
                &mut out,
            )
            .expect_err("unmanaged external link must fail closed");
            assert!(
                err.message.contains("OWNERSHIP_UNKNOWN:")
                    && err.message.contains("refusing to remove:"),
                "msg={}",
                err.message
            );
            assert!(crate::adapters::common::path_exists_or_link(&user_link));
            assert_eq!(
                fs::read_to_string(ext_target.join("sentinel.txt")).unwrap(),
                "safe\n"
            );
        }
        crate::adapters::common::remove_link_only(&user_link).expect("cleanup user_link");
        assert!(test_flat_skill_index(&dest_root, &valid_expected));

        // Link whose target path traverses an intermediate symlink/junction under owned root
        // must NOT be treated as B3-owned; preserve both links and target content.
        let nested_ext = ext_target.join("nested-user-skill");
        fs::create_dir_all(&nested_ext).expect("mkdir nested_ext");
        let mid_link = skills_root.join("linked-out");
        create_dir_link(&mid_link, &ext_target).expect("create intermediate link under owned root");
        let via_mid_link = dest_root.join("user-via-intermediate");
        create_dir_link(&via_mid_link, &mid_link.join("nested-user-skill"))
            .expect("create link through intermediate symlink/junction");
        assert!(!test_flat_skill_index(&dest_root, &valid_expected));

        for (dry_run, force) in [(false, false), (false, true), (true, true)] {
            let err = sync_flat_skill_index(
                &dest_root,
                &valid_expected,
                &owned_roots,
                "codex",
                dry_run,
                force,
                &mut out,
            )
            .expect_err("link traversing intermediate symlink/junction must fail closed");
            assert!(
                err.message.contains("OWNERSHIP_UNKNOWN:")
                    && err.message.contains("refusing to remove:"),
                "msg={}",
                err.message
            );
            assert!(crate::adapters::common::path_exists_or_link(&via_mid_link));
            assert_eq!(
                fs::read_to_string(ext_target.join("sentinel.txt")).unwrap(),
                "safe\n"
            );
        }
        crate::adapters::common::remove_link_only(&via_mid_link).expect("cleanup via_mid_link");
        crate::adapters::common::remove_link_only(&mid_link).expect("cleanup mid_link");
        assert!(test_flat_skill_index(&dest_root, &valid_expected));

        // Non-UTF-8 child link in dest_root must fail closed rather than lossy-converting
        #[cfg(unix)]
        let non_utf8_name = {
            use std::ffi::OsString;
            use std::os::unix::ffi::OsStringExt;
            OsString::from_vec(b"bad-\xff-link".to_vec())
        };
        #[cfg(windows)]
        let non_utf8_name = {
            use std::ffi::OsString;
            use std::os::windows::ffi::OsStringExt;
            OsString::from_wide(&[b'b' as u16, b'a' as u16, b'd' as u16, 0xD800])
        };
        let bad_link = dest_root.join(&non_utf8_name);
        if create_dir_link(&bad_link, &ext_target).is_ok() {
            assert!(!test_flat_skill_index(&dest_root, &valid_expected));
            let err = sync_flat_skill_index(
                &dest_root,
                &valid_expected,
                &owned_roots,
                "codex",
                false,
                true,
                &mut out,
            )
            .expect_err("non-UTF-8 child link must fail closed");
            assert!(
                err.message.contains("non-UTF-8 entry in"),
                "msg={}",
                err.message
            );
            assert!(
                crate::adapters::common::path_exists_or_link(&bad_link),
                "non-UTF-8 link must not be removed via lossy conversion"
            );
            crate::adapters::common::remove_link_only(&bad_link).expect("cleanup bad_link");
        }

        let _ = crate::fs::remove_dir_tree_safely(&tmp);
    }
}
