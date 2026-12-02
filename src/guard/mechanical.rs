use std::collections::{HashMap, HashSet};
use std::path::Path;

use crate::error::{fail, B3Error};
use crate::fs::{
    convert_to_wave_paths, convert_to_wave_task_map, has_control_chars, is_hex64_lower,
    is_protected_wave_path, is_reparse_or_symlink, is_reparse_or_symlink_meta, is_valid_task_id,
    is_windows_junction, normalize_path_value, normalize_repo_root, path_matches_prefix,
    paths_equal_fs, read_non_binary_file, sha256_file_hex, sort_ordinal, split_csv_list,
    split_path_csv_checked, test_checkpoint_path, test_noise_file, test_ownership_path_match,
    test_path_match, test_secret_path, test_test_path, test_wave_path_contained,
    test_wave_path_overlap, test_worktree_root_overlap, WaveOverlap,
};
use crate::git::{
    assert_valid_git_rev, git_err_detail, is_hex40, merge_base_is_ancestor, new_working_tree_oid,
    resolve_scope_target_and_base, run_git, run_git_name_status_z, run_git_paths_z,
    test_git_dir_mid_operation, test_git_mid_operation, test_repo_case_insensitive, GitZMode,
};
use crate::guard::push_unique_str;
use crate::guard::scope::find_destructive_sql;
use crate::guard::verify::{
    get_submodule_entry_identity, get_symlink_blob_oid, git_hash_object_files_batch,
};
use crate::guard::worktree::resolve_safe_worktree_identity;

fn find_leftover_tag(line: &str) -> Option<&'static str> {
    let bytes = line.as_bytes();
    let is_w = |b: u8| b.is_ascii_alphanumeric() || b == b'_';

    let dbg_tok = concat!("deb", "ugger");
    let mut start = 0;
    while let Some(pos) = line[start..].find(dbg_tok) {
        let abs = start + pos;
        let left_ok = abs == 0 || !is_w(bytes[abs - 1]);
        let right = abs + dbg_tok.len();
        let right_ok = right == bytes.len() || !is_w(bytes[right]);
        if left_ok && right_ok {
            return Some(dbg_tok);
        }
        start = abs + 1;
    }

    let only_tok = concat!(".on", "ly(");
    if line.contains(only_tok) {
        return Some(only_tok);
    }

    None
}

fn find_advisory_tag(line: &str) -> Option<&'static str> {
    let ts_tok = concat!("@ts-", "ignore");
    if line.contains(ts_tok) {
        return Some(ts_tok);
    }
    let eslint_tok = concat!("eslint-", "disable");
    if line.contains(eslint_tok) {
        return Some(eslint_tok);
    }

    let bytes = line.as_bytes();
    let is_w = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    for kw in ["TODO", "FIXME"] {
        let mut s = 0;
        while let Some(pos) = line[s..].find(kw) {
            let abs = s + pos;
            let left_ok = abs == 0 || !is_w(bytes[abs - 1]);
            if left_ok {
                let mut rest = line[abs + kw.len()..].trim_start_matches([' ', '\t']);
                if let Some(after_colon) = rest.strip_prefix(':') {
                    rest = after_colon.trim_start_matches([' ', '\t']);
                }
                if rest.is_empty() {
                    return Some("empty-todo");
                }
            }
            s = abs + 1;
        }
    }

    None
}

fn parse_added_hunk_start(ln: &str) -> Option<usize> {
    let rest = ln.strip_prefix("@@ -")?;
    let sp = rest.find(" +")?;
    let old_part = &rest[..sp];
    if old_part.is_empty() || !old_part.bytes().all(|b| b.is_ascii_digit() || b == b',') {
        return None;
    }
    let after_plus = &rest[sp + 2..];
    let end_sp = after_plus.find(" @@")?;
    let new_part = &after_plus[..end_sp];
    let line_str = new_part.split(',').next()?;
    if line_str.is_empty() || !line_str.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    line_str.parse::<usize>().ok()
}

struct RepoEffectiveStateBatch {
    states: HashMap<String, String>,
}

impl RepoEffectiveStateBatch {
    fn build(
        root: &Path,
        rel_paths: &[String],
        fail_prefix: &str,
        known_has_head: Option<bool>,
    ) -> Result<Self, B3Error> {
        let mut states = HashMap::new();
        if rel_paths.is_empty() {
            return Ok(Self { states });
        }

        let mut seen = HashSet::with_capacity(rel_paths.len());
        let mut contained_paths: Vec<(String, std::path::PathBuf, bool)> = Vec::new();
        for rel_path in rel_paths {
            if !seen.insert(rel_path.clone()) {
                continue;
            }
            let full = root.join(rel_path.replace('/', std::path::MAIN_SEPARATOR_STR));
            let exists_now = std::fs::symlink_metadata(&full).is_ok() || full.exists();

            if !test_wave_path_contained(root, rel_path) {
                let mut resolved = None;
                if is_reparse_or_symlink(&full) && !is_windows_junction(&full) {
                    let parent_rel = rel_path.rsplit_once('/').map(|(p, _)| p).unwrap_or("");
                    if parent_rel.is_empty()
                        || parent_rel == "."
                        || test_wave_path_contained(root, parent_rel)
                    {
                        if let Some(l_sha) = get_symlink_blob_oid(root, rel_path)? {
                            resolved = Some(format!("120000:{l_sha}"));
                        }
                    }
                }
                states.insert(
                    rel_path.clone(),
                    resolved.unwrap_or_else(|| "UNSAFE_REPARSE".to_string()),
                );
                continue;
            }
            contained_paths.push((rel_path.clone(), full, exists_now));
        }

        if contained_paths.is_empty() {
            return Ok(Self { states });
        }

        let no_env: [(&str, &str); 0] = [];
        let has_head = match known_has_head {
            Some(v) => v,
            None => run_git(
                root,
                &["rev-parse", "--verify", "--quiet", "HEAD"],
                &no_env,
                None,
            )
            .map(|r| r.exit_code == 0)
            .unwrap_or(false),
        };

        let mut cached_all: Vec<String> = Vec::new();
        let mut cached_del_set: HashSet<String> = HashSet::new();
        let mut wt_dirty: Vec<String> = Vec::new();
        if has_head {
            let cached_ns = run_git_name_status_z(
                root,
                &[
                    "diff",
                    "--no-ext-diff",
                    "--cached",
                    "--no-renames",
                    "--name-status",
                    "-z",
                    "HEAD",
                    "--",
                ],
                fail_prefix,
                &no_env,
            )?;
            if !cached_ns.all.is_empty() {
                let any_contained_hit = contained_paths.iter().any(|(rp, _, _)| {
                    cached_ns
                        .all
                        .iter()
                        .any(|ep| path_matches_prefix(ep, rp, false))
                });
                if any_contained_hit {
                    wt_dirty = run_git_paths_z(
                        root,
                        &[
                            "diff",
                            "--no-ext-diff",
                            "--no-renames",
                            "--name-only",
                            "-z",
                            "--",
                        ],
                        GitZMode::Names,
                        fail_prefix,
                        &no_env,
                    )?;
                }
                cached_all = cached_ns.all;
                cached_del_set = cached_ns.deleted.into_iter().collect();
            }
        }

        let mut regular_cands = Vec::new();
        for (rel_path, full, exists_now) in contained_paths {
            if let Some(first_cached) = cached_all
                .iter()
                .find(|ep| path_matches_prefix(ep, &rel_path, false))
            {
                let ca_del = cached_del_set.contains(first_cached.as_str());
                let has_wt_dirty = wt_dirty
                    .iter()
                    .any(|wp| path_matches_prefix(wp, &rel_path, false));
                if has_wt_dirty || (ca_del && exists_now) {
                    states.insert(rel_path, "INDEX_WT_DIVERGED".to_string());
                    continue;
                }
            }

            if !exists_now {
                states.insert(rel_path, "DELETED".to_string());
                continue;
            }
            if is_reparse_or_symlink(&full) {
                if !is_windows_junction(&full) {
                    if let Some(l_sha) = get_symlink_blob_oid(root, &rel_path)? {
                        states.insert(rel_path, format!("120000:{l_sha}"));
                        continue;
                    }
                }
                states.insert(rel_path, "UNSAFE_REPARSE".to_string());
                continue;
            }
            if full.is_file() {
                regular_cands.push(rel_path);
                continue;
            }
            if full.is_dir() {
                if full.join(".git").exists() {
                    if let Some(sub_id) = get_submodule_entry_identity(root, &rel_path, "", 0)? {
                        states.insert(rel_path, format!("sub:{sub_id}"));
                        continue;
                    }
                }
                states.insert(rel_path, "DIR".to_string());
                continue;
            }
            states.insert(rel_path, "DELETED".to_string());
        }

        if !regular_cands.is_empty() {
            let hashes =
                git_hash_object_files_batch(root, &regular_cands, "git hash-object failed")
                    .map_err(|e| {
                        fail(
                            e.message
                                .replacen("GIT_ERROR:", &format!("{fail_prefix}:"), 1),
                            e.code,
                        )
                    })?;
            for rel_path in regular_cands {
                let Some(h_sha) = hashes.get(&rel_path) else {
                    return Err(fail(
                        format!("{fail_prefix}: missing hash-object result for {rel_path}"),
                        1,
                    ));
                };
                states.insert(rel_path, format!("blob:{h_sha}"));
            }
        }

        Ok(Self { states })
    }

    fn state_for(&self, rel_path: &str, fail_prefix: &str) -> Result<&str, B3Error> {
        self.states
            .get(rel_path)
            .map(String::as_str)
            .ok_or_else(|| {
                fail(
                    format!("{fail_prefix}: missing precomputed state for {rel_path}"),
                    1,
                )
            })
    }
}

#[allow(clippy::too_many_arguments)]
pub fn run(
    repo_root_raw: &str,
    base_sha_raw: &str,
    target_ref_raw: &str,
    allowed_paths_raw: &str,
    ignore_dirty_raw: &str,
    obsoletes_raw: &str,
    allow_mass_delete: bool,
    wave_specs_raw: &str,
    worker_changes_raw: &str,
    worker_roots_raw: &str,
    worker_bases_raw: &str,
    protected_paths_raw: &str,
    dirty_digests_raw: &str,
    has_dirty_digests_arg: bool,
) -> Result<(String, i32), B3Error> {
    let repo_root = normalize_repo_root(repo_root_raw)?;
    let case_insensitive = test_repo_case_insensitive(&repo_root);
    let repo_exists_mc = repo_root.is_dir();

    let has_wave_specs = !wave_specs_raw.trim().is_empty();
    let has_worker_changes = !worker_changes_raw.trim().is_empty();
    let has_worker_roots = !worker_roots_raw.trim().is_empty();
    let has_worker_bases = !worker_bases_raw.trim().is_empty();
    let has_protected_arg = !protected_paths_raw.trim().is_empty();

    if has_worker_bases && !has_worker_roots {
        return Err(fail(
            "MECHANICAL_FAIL: --worker-bases requires --worker-roots",
            1,
        ));
    }
    if has_worker_changes && has_worker_roots {
        return Err(fail(
            "MECHANICAL_FAIL: cannot specify both --worker-changes and --worker-roots",
            1,
        ));
    }
    if has_worker_changes && !has_wave_specs {
        return Err(fail(
            "MECHANICAL_FAIL: --worker-changes requires --wave-specs",
            1,
        ));
    }
    if has_worker_roots && !has_wave_specs {
        return Err(fail(
            "MECHANICAL_FAIL: --worker-roots requires --wave-specs",
            1,
        ));
    }
    if has_worker_roots && !target_ref_raw.trim().is_empty() {
        return Err(fail(
            "MECHANICAL_FAIL: --worker-roots cannot be combined with --target-ref",
            1,
        ));
    }

    let mut protected_list = Vec::new();
    if has_protected_arg {
        let parsed_prot =
            convert_to_wave_paths(protected_paths_raw, false, false, "MECHANICAL_FAIL")?;
        for prot in &parsed_prot.paths {
            if prot == "." {
                return Err(fail("MECHANICAL_FAIL: invalid protected path '.'", 1));
            }
            if repo_exists_mc && !test_wave_path_contained(&repo_root, prot) {
                return Err(fail(
                    format!("MECHANICAL_FAIL: unsafe symlink or junction alias in path '{prot}'"),
                    1,
                ));
            }
        }
        protected_list = parsed_prot.paths;
    }

    let mut dirty_digest_map: HashMap<String, String> = HashMap::new();
    let mut dirty_digest_key_map: HashMap<String, String> = HashMap::new();
    if has_dirty_digests_arg {
        if has_control_chars(dirty_digests_raw) {
            return Err(fail("MECHANICAL_FAIL: invalid --dirty-digests", 1));
        }
        let dd_trim = dirty_digests_raw.trim();
        if !dd_trim.is_empty() && dd_trim != "none" && dd_trim != "[]" {
            for dd_entry in dd_trim.split(';') {
                let dd_part = dd_entry.trim();
                if dd_part.is_empty() {
                    continue;
                }
                let Some(eq_idx) = dd_part.find('=') else {
                    return Err(fail(
                        format!("MECHANICAL_FAIL: invalid DirtyDigests entry '{dd_part}'"),
                        1,
                    ));
                };
                if eq_idx < 1 {
                    return Err(fail(
                        format!("MECHANICAL_FAIL: invalid DirtyDigests entry '{dd_part}'"),
                        1,
                    ));
                }
                let raw_dp = dd_part[..eq_idx].trim();
                let raw_dig = dd_part[eq_idx + 1..].trim();
                if raw_dp.contains(',') {
                    return Err(fail(
                        format!("MECHANICAL_FAIL: invalid DirtyDigests path '{raw_dp}'"),
                        1,
                    ));
                }
                let parsed_dp = convert_to_wave_paths(raw_dp, false, true, "MECHANICAL_FAIL")
                    .map_err(|_| {
                        fail(
                            format!("MECHANICAL_FAIL: invalid DirtyDigests path '{raw_dp}'"),
                            1,
                        )
                    })?;
                if parsed_dp.paths.len() != 1 {
                    return Err(fail(
                        format!("MECHANICAL_FAIL: invalid DirtyDigests path '{raw_dp}'"),
                        1,
                    ));
                }
                let dp_norm = parsed_dp.paths[0].clone();
                if test_checkpoint_path(&dp_norm) {
                    return Err(fail(
                        format!("MECHANICAL_FAIL: invalid DirtyDigests path '{dp_norm}'"),
                        1,
                    ));
                }
                if repo_exists_mc && !test_wave_path_contained(&repo_root, &dp_norm) {
                    return Err(fail(
                        format!(
                            "MECHANICAL_FAIL: unsafe symlink or junction alias in path '{dp_norm}'"
                        ),
                        1,
                    ));
                }
                let norm_dig = if raw_dig == "DELETED" {
                    "DELETED".to_string()
                } else {
                    raw_dig.to_ascii_lowercase()
                };
                if norm_dig != "DELETED" && !is_hex64_lower(&norm_dig) {
                    return Err(fail(
                        format!("MECHANICAL_FAIL: invalid DirtyDigests digest for '{dp_norm}'"),
                        1,
                    ));
                }
                let dd_key = if case_insensitive {
                    dp_norm.to_ascii_lowercase()
                } else {
                    dp_norm.clone()
                };
                if dirty_digest_key_map.contains_key(&dd_key) {
                    return Err(fail(
                        format!("MECHANICAL_FAIL: duplicate DirtyDigests path '{dp_norm}'"),
                        1,
                    ));
                }
                dirty_digest_key_map.insert(dd_key, dp_norm.clone());
                dirty_digest_map.insert(dp_norm, norm_dig);
            }
        }
    }

    let is_attributing = has_worker_changes || has_worker_roots;
    let mut ws_order: Vec<String> = Vec::new();
    let mut ws_map: HashMap<String, Vec<String>> = HashMap::new();
    let mut wc_order: Vec<String> = Vec::new();
    let mut wc_map: HashMap<String, Vec<String>> = HashMap::new();
    let mut wr_order: Vec<String> = Vec::new();
    let mut wr_map: HashMap<String, String> = HashMap::new();
    let mut wb_map: HashMap<String, String> = HashMap::new();

    if has_wave_specs {
        let ws_parsed = convert_to_wave_task_map(
            wave_specs_raw,
            &repo_root,
            "MECHANICAL_FAIL",
            "WaveSpecs",
            "--wave-specs",
            true,
            true,
            true,
            None,
        )?;
        for ti in &ws_parsed.order {
            for pi in &ws_parsed.map[ti] {
                for prot in &protected_list {
                    if test_wave_path_overlap(pi, prot, case_insensitive) != WaveOverlap::None {
                        return Err(fail(
                            format!(
                                "MECHANICAL_FAIL: protected path '{pi}' overlaps single-writer boundary '{prot}'"
                            ),
                            1,
                        ));
                    }
                }
            }
        }
        if is_attributing {
            let b_trim = base_sha_raw.trim();
            if !is_hex40(&b_trim.to_ascii_lowercase()) {
                return Err(fail(
                    "MECHANICAL_FAIL: worker attribution requires explicit 40-hex --base-sha",
                    1,
                ));
            }
            if let Some(mid_op) = test_git_mid_operation(&repo_root) {
                return Err(fail(
                    format!("MECHANICAL_FAIL: git operation in progress ({mid_op})"),
                    1,
                ));
            }
            for i in 0..ws_parsed.order.len() {
                for j in (i + 1)..ws_parsed.order.len() {
                    let ti = &ws_parsed.order[i];
                    let tj = &ws_parsed.order[j];
                    for pi in &ws_parsed.map[ti] {
                        for pj in &ws_parsed.map[tj] {
                            if test_wave_path_overlap(pi, pj, case_insensitive) != WaveOverlap::None
                            {
                                return Err(fail(
                                    format!(
                                        "MECHANICAL_FAIL: overlapping WaveSpecs '{pi}' and '{pj}' ({ti},{tj})"
                                    ),
                                    1,
                                ));
                            }
                        }
                    }
                }
            }
        }
        let ws_allowed_ids: HashSet<String> = ws_parsed.map.keys().cloned().collect();
        if has_worker_changes {
            let wc_parsed = convert_to_wave_task_map(
                worker_changes_raw,
                &repo_root,
                "MECHANICAL_FAIL",
                "WorkerChanges",
                "--worker-changes",
                false,
                true,
                true,
                Some(&ws_allowed_ids),
            )?;
            wc_order = wc_parsed.order;
            wc_map = wc_parsed.map;
        }
        if has_worker_roots {
            if has_control_chars(worker_roots_raw) {
                return Err(fail("MECHANICAL_FAIL: invalid --worker-roots", 1));
            }
            for wr_entry in worker_roots_raw.split(';') {
                let wr_trim = wr_entry.trim();
                if wr_trim.is_empty() {
                    continue;
                }
                let Some(eq_idx) = wr_trim.find('=') else {
                    return Err(fail(
                        format!(
                            "MECHANICAL_FAIL: invalid WorkerRoots entry '{wr_trim}' (expected TaskId=worktree_path)"
                        ),
                        1,
                    ));
                };
                let tid = wr_trim[..eq_idx].trim().to_string();
                let wt_val = wr_trim[eq_idx + 1..].trim().to_string();
                if tid.is_empty() || !is_valid_task_id(&tid) {
                    return Err(fail(
                        format!("MECHANICAL_FAIL: invalid task id '{tid}' in WorkerRoots"),
                        1,
                    ));
                }
                if wr_map.contains_key(&tid) {
                    return Err(fail(
                        format!("MECHANICAL_FAIL: duplicate task id '{tid}' in WorkerRoots"),
                        1,
                    ));
                }
                if !ws_parsed.map.contains_key(&tid) {
                    return Err(fail(
                        format!("MECHANICAL_FAIL: unknown task id '{tid}' in WorkerRoots"),
                        1,
                    ));
                }
                if wt_val.is_empty() {
                    return Err(fail(
                        format!(
                            "MECHANICAL_FAIL: empty worktree root for task '{tid}' in WorkerRoots"
                        ),
                        1,
                    ));
                }
                wr_order.push(tid.clone());
                let mapped = if wt_val == "none" || wt_val == "[]" {
                    String::new()
                } else {
                    wt_val
                };
                wr_map.insert(tid, mapped);
            }
            if wr_order.is_empty() {
                return Err(fail("MECHANICAL_FAIL: no tasks in --worker-roots", 1));
            }
            if has_worker_bases {
                if has_control_chars(worker_bases_raw) {
                    return Err(fail("MECHANICAL_FAIL: invalid --worker-bases", 1));
                }
                for wb_entry in worker_bases_raw.split(';') {
                    let wb_trim = wb_entry.trim();
                    if wb_trim.is_empty() {
                        continue;
                    }
                    let Some(eq_idx) = wb_trim.find('=') else {
                        return Err(fail(
                            format!(
                                "MECHANICAL_FAIL: invalid --worker-bases entry '{wb_trim}' (expected TaskId=sha)"
                            ),
                            1,
                        ));
                    };
                    let tid = wb_trim[..eq_idx].trim().to_string();
                    let sha_raw = wb_trim[eq_idx + 1..].trim();
                    if tid.is_empty() || !is_valid_task_id(&tid) {
                        return Err(fail(
                            format!("MECHANICAL_FAIL: invalid task id '{tid}' in --worker-bases"),
                            1,
                        ));
                    }
                    if wb_map.contains_key(&tid) {
                        return Err(fail(
                            format!("MECHANICAL_FAIL: duplicate task '{tid}' in --worker-bases"),
                            1,
                        ));
                    }
                    if !wr_map.contains_key(&tid) {
                        return Err(fail(
                            format!(
                                "MECHANICAL_FAIL: --worker-bases task '{tid}' missing from --worker-roots"
                            ),
                            1,
                        ));
                    }
                    if sha_raw.len() != 40 || !sha_raw.bytes().all(|b| b.is_ascii_hexdigit()) {
                        return Err(fail(
                            format!(
                                "MECHANICAL_FAIL: --worker-bases invalid 40-hex SHA for task '{tid}'"
                            ),
                            1,
                        ));
                    }
                    let sha_lower = sha_raw.to_ascii_lowercase();
                    let resolved_wb = assert_valid_git_rev(
                        &repo_root,
                        &sha_lower,
                        "commit",
                        "MECHANICAL_FAIL",
                        "--worker-bases",
                    )?;
                    wb_map.insert(tid, resolved_wb);
                }
                if wb_map.is_empty() {
                    return Err(fail("MECHANICAL_FAIL: no tasks in --worker-bases", 1));
                }
            }
        }
        ws_order = ws_parsed.order;
        ws_map = ws_parsed.map;
    }

    let allowed = split_path_csv_checked(allowed_paths_raw, "MECHANICAL_FAIL", false, None)?;
    let ignored = split_path_csv_checked(ignore_dirty_raw, "MECHANICAL_FAIL", true, None)?;
    let obsoletes_list = split_csv_list(obsoletes_raw);
    let base_kind = if is_attributing { "commit" } else { "object" };
    let scope = resolve_scope_target_and_base(
        &repo_root,
        target_ref_raw,
        base_sha_raw,
        &ignored,
        "MECHANICAL_FAIL",
        base_kind,
    )?;
    let target_trim = scope.target_ref;
    let target_commit_sha = scope.target_commit_sha;
    let resolved_base = scope.base_sha;
    let base_is_head = scope.base_is_head;
    let cached_untracked = scope.cached_untracked;

    let no_env: [(&str, &str); 0] = [];
    let ch_args: Vec<&str> = if !target_trim.is_empty() {
        vec![
            "diff",
            "--no-ext-diff",
            "--no-renames",
            "--name-status",
            "-z",
            &resolved_base,
            &target_commit_sha,
            "--",
        ]
    } else {
        vec![
            "diff",
            "--no-ext-diff",
            "--no-renames",
            "--name-status",
            "-z",
            &resolved_base,
            "--",
        ]
    };
    let ch_ns = run_git_name_status_z(&repo_root, &ch_args, "MECHANICAL_FAIL", &no_env)?;
    let ch_paths = ch_ns.all;
    let non_del_paths = ch_ns.non_deleted;

    let untracked = if !target_trim.is_empty() {
        Vec::new()
    } else if let Some(cached) = cached_untracked {
        cached
    } else {
        run_git_paths_z(
            &repo_root,
            &["ls-files", "--others", "--exclude-standard", "-z"],
            GitZMode::Names,
            "MECHANICAL_FAIL",
            &no_env,
        )?
    };

    let mut ca_base_ch_paths = Vec::new();
    let mut ca_base_non_del_paths = Vec::new();
    if target_trim.is_empty() {
        let ca_ns = run_git_name_status_z(
            &repo_root,
            &[
                "diff",
                "--no-color",
                "--no-ext-diff",
                "--cached",
                "--no-renames",
                "--name-status",
                "-z",
                &resolved_base,
                "--",
            ],
            "MECHANICAL_FAIL",
            &no_env,
        )?;
        ca_base_ch_paths = ca_ns.all;
        ca_base_non_del_paths = ca_ns.non_deleted;
    }

    let mut raw_changed_before_ign: HashSet<String> = HashSet::new();
    for rp in ch_paths
        .iter()
        .chain(ca_base_ch_paths.iter())
        .chain(untracked.iter())
    {
        if !rp.is_empty() && !test_checkpoint_path(rp) {
            raw_changed_before_ign.insert(rp.clone());
        }
    }
    if target_trim.is_empty() && !base_is_head && (has_protected_arg || has_dirty_digests_arg) {
        let hd_dirty = run_git_paths_z(
            &repo_root,
            &[
                "diff",
                "--no-ext-diff",
                "--no-renames",
                "--name-only",
                "-z",
                "HEAD",
                "--",
            ],
            GitZMode::Names,
            "MECHANICAL_FAIL",
            &no_env,
        )?;
        let ca_dirty = run_git_paths_z(
            &repo_root,
            &[
                "diff",
                "--no-ext-diff",
                "--no-renames",
                "--cached",
                "--name-only",
                "-z",
                "--",
            ],
            GitZMode::Names,
            "MECHANICAL_FAIL",
            &no_env,
        )?;
        for rp in hd_dirty.into_iter().chain(ca_dirty) {
            if !rp.is_empty() && !test_checkpoint_path(&rp) {
                raw_changed_before_ign.insert(rp);
            }
        }
    }

    let mut protected_violations = Vec::new();
    if !protected_list.is_empty() {
        for rp in &raw_changed_before_ign {
            if test_ownership_path_match(rp, &protected_list, case_insensitive) {
                protected_violations.push(rp.clone());
            }
        }
    }

    let mut dirty_tamper_list = Vec::new();
    if has_dirty_digests_arg {
        for dp in sort_ordinal(dirty_digest_map.keys().cloned(), false) {
            let exp_dig = &dirty_digest_map[&dp];
            let full_dp = repo_root.join(dp.replace('/', std::path::MAIN_SEPARATOR_STR));
            let meta_opt = std::fs::symlink_metadata(&full_dp).ok();
            if exp_dig == "DELETED" {
                if meta_opt.is_some() {
                    dirty_tamper_list.push(dp);
                }
            } else {
                let valid = match meta_opt {
                    Some(meta) => {
                        !is_reparse_or_symlink_meta(&meta)
                            && meta.is_file()
                            && !sha256_file_hex(&full_dp).map_or(true, |h| &h != exp_dig)
                    }
                    None => false,
                };
                if !valid {
                    dirty_tamper_list.push(dp);
                }
            }
        }
        if !ignored.is_empty() {
            for rp in &raw_changed_before_ign {
                if test_ownership_path_match(rp, &ignored, case_insensitive) {
                    let rp_key = if case_insensitive {
                        rp.to_ascii_lowercase()
                    } else {
                        rp.clone()
                    };
                    if !dirty_digest_key_map.contains_key(&rp_key)
                        && !dirty_tamper_list.iter().any(|x| x == rp)
                    {
                        dirty_tamper_list.push(rp.clone());
                    }
                }
            }
        }
    }

    let mut all_changed = Vec::new();
    let mut all_changed_keys: HashSet<String> = HashSet::new();
    for p in ch_paths
        .iter()
        .chain(untracked.iter())
        .chain(ca_base_ch_paths.iter())
    {
        if p.is_empty()
            || test_checkpoint_path(p)
            || test_ownership_path_match(p, &ignored, case_insensitive)
        {
            continue;
        }
        let k = if case_insensitive {
            p.to_ascii_lowercase()
        } else {
            p.clone()
        };
        if all_changed_keys.insert(k) {
            all_changed.push(p.clone());
        }
    }

    let mut non_del_changed = Vec::new();
    let mut non_del_set: HashSet<String> = HashSet::new();
    for p in non_del_paths
        .iter()
        .chain(untracked.iter())
        .chain(ca_base_non_del_paths.iter())
    {
        if p.is_empty()
            || test_checkpoint_path(p)
            || test_ownership_path_match(p, &ignored, case_insensitive)
        {
            continue;
        }
        if non_del_set.insert(p.clone()) {
            non_del_changed.push(p.clone());
        }
    }

    let mut scope_creep = Vec::new();
    if !allowed.is_empty() {
        for p in &all_changed {
            if !test_path_match(p, &allowed) {
                scope_creep.push(p.clone());
            }
        }
    }

    let mut leftover_hits: Vec<String> = Vec::new();
    let mut advisory_hits: Vec<String> = Vec::new();
    let mut safety_hits: Vec<String> = Vec::new();
    for p in &non_del_changed {
        if test_secret_path(p) {
            safety_hits.push(format!("secret_path:{p}"));
        }
    }
    let mut sql_hit_count = 0usize;

    let mut diff_texts: Vec<String> = Vec::new();
    let literal_diff_specs = |paths: &[String]| -> Vec<String> {
        let filtered: Vec<String> = paths
            .iter()
            .filter(|p| {
                !p.is_empty()
                    && !test_checkpoint_path(p)
                    && !test_ownership_path_match(p, &ignored, case_insensitive)
            })
            .cloned()
            .collect();
        if filtered.len() <= 200 {
            filtered
        } else {
            Vec::new()
        }
    };
    if !ch_paths.is_empty() {
        let mut dl_args: Vec<String> = if !target_trim.is_empty() {
            vec![
                "diff".into(),
                "--no-color".into(),
                "--no-ext-diff".into(),
                "--no-renames".into(),
                "-U0".into(),
                resolved_base.clone(),
                target_commit_sha.clone(),
                "--".into(),
            ]
        } else {
            vec![
                "diff".into(),
                "--no-color".into(),
                "--no-ext-diff".into(),
                "--no-renames".into(),
                "-U0".into(),
                resolved_base.clone(),
                "--".into(),
            ]
        };
        dl_args.extend(literal_diff_specs(&ch_paths));
        let dl_res = run_git(&repo_root, &dl_args, &no_env, None)?;
        if dl_res.exit_code != 0 {
            return Err(fail(
                format!(
                    "MECHANICAL_FAIL: git diff -U0 failed: {}",
                    git_err_detail(&dl_res)
                ),
                1,
            ));
        }
        if !dl_res.stdout.is_empty() {
            diff_texts.push(String::from_utf8_lossy(&dl_res.stdout).into_owned());
        }
    }
    if target_trim.is_empty() && !ca_base_ch_paths.is_empty() {
        let mut dl_ca_args: Vec<String> = vec![
            "diff".into(),
            "--no-color".into(),
            "--no-ext-diff".into(),
            "--cached".into(),
            "--no-renames".into(),
            "-U0".into(),
            resolved_base.clone(),
            "--".into(),
        ];
        dl_ca_args.extend(literal_diff_specs(&ca_base_ch_paths));
        let dl_ca_res = run_git(&repo_root, &dl_ca_args, &no_env, None)?;
        if dl_ca_res.exit_code != 0 {
            return Err(fail(
                format!(
                    "MECHANICAL_FAIL: git diff --cached -U0 failed: {}",
                    git_err_detail(&dl_ca_res)
                ),
                1,
            ));
        }
        if !dl_ca_res.stdout.is_empty() {
            diff_texts.push(String::from_utf8_lossy(&dl_ca_res.stdout).into_owned());
        }
    }

    for diff_txt in &diff_texts {
        let mut cur_file = String::new();
        let mut cur_line = 0usize;
        let mut skip_file = true;
        let mut in_hunk = false;
        for raw_line in diff_txt.lines() {
            let ln = raw_line.strip_suffix('\r').unwrap_or(raw_line);
            if ln.starts_with("diff --git ") {
                cur_file.clear();
                skip_file = true;
                in_hunk = false;
                continue;
            }
            if !in_hunk && ln.starts_with("+++ ") {
                if ln == "+++ /dev/null" {
                    cur_file.clear();
                    skip_file = true;
                } else {
                    let cand = ln[4..].strip_prefix("b/").unwrap_or(&ln[4..]);
                    cur_file = normalize_path_value(cand);
                    skip_file = cur_file.is_empty()
                        || test_checkpoint_path(&cur_file)
                        || test_path_match(&cur_file, &ignored)
                        || test_noise_file(&cur_file)
                        || cur_file.to_ascii_lowercase().ends_with(".md");
                }
                continue;
            }
            if let Some(start_line) = parse_added_hunk_start(ln) {
                cur_line = start_line;
                in_hunk = true;
                continue;
            }
            if !in_hunk || skip_file {
                continue;
            }
            if let Some(body) = ln.strip_prefix('+') {
                if let Some(tag) = find_leftover_tag(body) {
                    if leftover_hits.len() < 10 {
                        let entry = format!("{cur_file}:{cur_line}:{tag}");
                        if !leftover_hits.iter().any(|x| x == &entry) {
                            leftover_hits.push(entry);
                        }
                    }
                }
                if let Some(tag) = find_advisory_tag(body) {
                    if advisory_hits.len() < 10 {
                        let entry = format!("{cur_file}:{cur_line}:{tag}");
                        if !advisory_hits.iter().any(|x| x == &entry) {
                            advisory_hits.push(entry);
                        }
                    }
                }
                if !test_test_path(&cur_file)
                    && find_destructive_sql(body).is_some()
                    && sql_hit_count < 10
                {
                    let entry = format!("destructive_sql:{cur_file}:{cur_line}");
                    if !safety_hits.iter().any(|x| x == &entry) {
                        safety_hits.push(entry);
                        sql_hit_count += 1;
                    }
                }
                cur_line += 1;
            }
        }
    }

    for u in sort_ordinal(untracked.clone(), false) {
        if leftover_hits.len() >= 10 && advisory_hits.len() >= 10 && sql_hit_count >= 10 {
            break;
        }
        if u.is_empty()
            || test_checkpoint_path(&u)
            || test_path_match(&u, &ignored)
            || test_noise_file(&u)
            || u.to_ascii_lowercase().ends_with(".md")
        {
            continue;
        }
        let full = repo_root.join(u.replace('/', std::path::MAIN_SEPARATOR_STR));
        let Some(bytes) = read_non_binary_file(&full) else {
            continue;
        };
        let is_u_test = test_test_path(&u);
        if let Ok(content) = std::str::from_utf8(&bytes) {
            for (idx, fl) in content.lines().enumerate() {
                if leftover_hits.len() >= 10 && advisory_hits.len() >= 10 && sql_hit_count >= 10 {
                    break;
                }
                let lno = idx + 1;
                if leftover_hits.len() < 10 {
                    if let Some(tag) = find_leftover_tag(fl) {
                        leftover_hits.push(format!("{u}:{lno}:{tag}"));
                    }
                }
                if advisory_hits.len() < 10 {
                    if let Some(tag) = find_advisory_tag(fl) {
                        advisory_hits.push(format!("{u}:{lno}:{tag}"));
                    }
                }
                if !is_u_test && sql_hit_count < 10 && find_destructive_sql(fl).is_some() {
                    safety_hits.push(format!("destructive_sql:{u}:{lno}"));
                    sql_hit_count += 1;
                }
            }
        }
    }

    let mut candidate_del_set = HashSet::new();
    for dp in &ch_paths {
        if dp.is_empty()
            || test_checkpoint_path(dp)
            || test_ownership_path_match(dp, &ignored, case_insensitive)
            || test_noise_file(dp)
        {
            continue;
        }
        if !non_del_set.contains(dp) {
            candidate_del_set.insert(dp.clone());
        }
    }
    if !allow_mass_delete && candidate_del_set.len() >= 10 {
        let del_target = if !target_trim.is_empty() {
            target_commit_sha.clone()
        } else {
            new_working_tree_oid(&repo_root, "MECHANICAL_FAIL", true)?
        };
        let del_paths = run_git_paths_z(
            &repo_root,
            &[
                "diff",
                "--no-ext-diff",
                "-M",
                "--diff-filter=D",
                "--name-only",
                "-z",
                &resolved_base,
                &del_target,
                "--",
            ],
            GitZMode::Names,
            "MECHANICAL_FAIL",
            &no_env,
        )?;
        let mut deleted_list = Vec::new();
        for dp in del_paths {
            if !dp.is_empty()
                && !test_checkpoint_path(&dp)
                && !test_ownership_path_match(&dp, &ignored, case_insensitive)
                && !test_noise_file(&dp)
                && !deleted_list.iter().any(|x| x == &dp)
            {
                deleted_list.push(dp);
            }
        }
        if deleted_list.len() >= 10 {
            safety_hits.push(format!("mass_delete:{}f", deleted_list.len()));
        }
    }

    let mut obsolete_hits = Vec::new();
    if !obsoletes_list.is_empty() {
        let mut target_existing_paths = HashSet::new();
        if !target_trim.is_empty() {
            let mut ls_path_args = Vec::new();
            for tok in &obsoletes_list {
                let nt = normalize_path_value(tok);
                if !nt.is_empty()
                    && !nt.starts_with('-')
                    && !nt.contains(':')
                    && !nt.split('/').any(|s| s == "..")
                    && !ls_path_args.iter().any(|x| x == &nt)
                {
                    ls_path_args.push(nt);
                }
            }
            if !ls_path_args.is_empty() {
                let mut args: Vec<String> = vec![
                    "ls-tree".into(),
                    "--name-only".into(),
                    "-z".into(),
                    target_commit_sha.clone(),
                    "--".into(),
                ];
                args.extend(ls_path_args);
                for lp in run_git_paths_z(
                    &repo_root,
                    &args,
                    GitZMode::Names,
                    "MECHANICAL_FAIL",
                    &no_env,
                )? {
                    if !lp.is_empty() {
                        target_existing_paths.insert(lp);
                    }
                }
            }
        }

        let obs_prefix = format!("{target_commit_sha}:");
        let has_target = !target_trim.is_empty();
        let parse_obsolete_line = |rec: &[u8]| -> Option<(String, String)> {
            let mut parts = rec.splitn(3, |&b| b == 0);
            let path_bytes = parts.next()?;
            let lineno_bytes = parts.next()?;
            let line_bytes = parts.next()?;
            if !lineno_bytes.iter().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let raw_lossy = String::from_utf8_lossy(path_bytes);
            let mut gp = raw_lossy.as_ref();
            if has_target {
                gp = gp.strip_prefix(&obs_prefix).unwrap_or(gp);
            }
            let gp_norm = normalize_path_value(gp);
            if gp_norm.is_empty()
                || test_checkpoint_path(&gp_norm)
                || (!ignored.is_empty() && test_path_match(&gp_norm, &ignored))
            {
                return None;
            }
            Some((gp_norm, String::from_utf8_lossy(line_bytes).into_owned()))
        };
        let parse_obsolete_binary_path = |rec: &[u8]| -> Option<(String, String)> {
            let inner = rec
                .strip_prefix(b"Binary file ")?
                .strip_suffix(b" matches")?;
            let raw_lossy = String::from_utf8_lossy(inner);
            let mut gp = raw_lossy.as_ref();
            if has_target {
                gp = gp.strip_prefix(&obs_prefix).unwrap_or(gp);
            }
            let gp_norm = normalize_path_value(gp);
            if gp_norm.is_empty()
                || test_checkpoint_path(&gp_norm)
                || (!ignored.is_empty() && test_path_match(&gp_norm, &ignored))
            {
                return None;
            }
            Some((gp.to_string(), gp_norm))
        };
        let run_obsolete_grep = |mode_flag: &str,
                                 tokens: &[&str],
                                 scoped_raw: Option<&[(String, String)]>|
         -> Result<crate::process::CmdOutput, B3Error> {
            let mut args: Vec<String> = vec![
                "-c".into(),
                if mode_flag == "-n" {
                    "grep.lineNumber=true".into()
                } else {
                    "grep.lineNumber=false".into()
                },
                "-c".into(),
                "grep.column=false".into(),
                "-c".into(),
                "grep.heading=false".into(),
                "-c".into(),
                "grep.break=false".into(),
                "-c".into(),
                "color.grep=false".into(),
                "-c".into(),
                "color.ui=false".into(),
                "grep".into(),
                "--no-color".into(),
            ];
            if !has_target {
                args.push("--untracked".into());
            }
            args.extend([mode_flag.into(), "-F".into(), "-z".into()]);
            for tok in tokens {
                args.push("-e".into());
                args.push((*tok).to_string());
            }
            if has_target {
                args.push(target_commit_sha.clone());
            }
            args.push("--".into());
            if let Some(paths) = scoped_raw {
                for (raw, _) in paths {
                    args.push(format!(":(literal){raw}"));
                }
            } else {
                args.extend(
                    [".", ":(exclude).b3/ship", ":(exclude).b3/research-ship"]
                        .into_iter()
                        .map(String::from),
                );
            }
            crate::git::run_git_pathspecs(&repo_root, &args, &no_env, None)
        };

        let mut hit_files_by_tok: HashMap<&str, HashSet<String>> =
            HashMap::with_capacity(obsoletes_list.len());
        for chunk in obsoletes_list.chunks(64) {
            let toks: Vec<&str> = chunk.iter().map(String::as_str).collect();
            let batch_res = run_obsolete_grep("-n", &toks, None)?;
            if batch_res.exit_code > 1 {
                return Err(fail("MECHANICAL_FAIL: git grep failed for obsoletes", 1));
            }
            if batch_res.exit_code == 0 && !batch_res.stdout.is_empty() {
                let mut binary_hits: Vec<(String, String)> = Vec::new();
                for rec in batch_res.stdout.split(|&b| b == b'\n') {
                    if rec.is_empty() {
                        continue;
                    }
                    if let Some((gp_norm, line_text)) = parse_obsolete_line(rec) {
                        for &tok in &toks {
                            if line_text.contains(tok) {
                                hit_files_by_tok
                                    .entry(tok)
                                    .or_default()
                                    .insert(gp_norm.clone());
                            }
                        }
                    } else if let Some((raw, gp_norm)) = parse_obsolete_binary_path(rec) {
                        if !binary_hits.iter().any(|(_, n)| n == &gp_norm) {
                            binary_hits.push((raw, gp_norm));
                        }
                    }
                }
                if !binary_hits.is_empty() {
                    if toks.len() == 1 {
                        let set = hit_files_by_tok.entry(toks[0]).or_default();
                        for (_, gp_norm) in binary_hits {
                            set.insert(gp_norm);
                        }
                    } else {
                        for &tok in &toks {
                            let b_res = run_obsolete_grep("-l", &[tok], Some(&binary_hits))?;
                            if b_res.exit_code > 1 {
                                return Err(fail(
                                    format!(
                                        "MECHANICAL_FAIL: git grep failed for obsolete '{tok}'"
                                    ),
                                    1,
                                ));
                            }
                            if b_res.exit_code == 0 && !b_res.stdout.is_empty() {
                                let set = hit_files_by_tok.entry(tok).or_default();
                                for raw_b in
                                    b_res.stdout.split(|&b| b == 0).filter(|s| !s.is_empty())
                                {
                                    let raw_s = String::from_utf8_lossy(raw_b);
                                    let gp = if has_target {
                                        raw_s.strip_prefix(&obs_prefix).unwrap_or(raw_s.as_ref())
                                    } else {
                                        raw_s.as_ref()
                                    };
                                    let gp_norm = normalize_path_value(gp);
                                    if !gp_norm.is_empty() {
                                        set.insert(gp_norm);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        for tok in &obsoletes_list {
            let norm_tok = normalize_path_value(tok);
            let exists_path = if norm_tok.is_empty() {
                false
            } else if !target_trim.is_empty() {
                if norm_tok.starts_with('-')
                    || norm_tok.contains(':')
                    || norm_tok.split('/').any(|s| s == "..")
                {
                    let obj = format!("{target_commit_sha}:{norm_tok}");
                    run_git(&repo_root, &["cat-file", "-e", &obj], &no_env, None)
                        .map(|r| r.exit_code == 0)
                        .unwrap_or(false)
                } else {
                    target_existing_paths.contains(&norm_tok)
                }
            } else {
                let full_t = repo_root.join(norm_tok.replace('/', std::path::MAIN_SEPARATOR_STR));
                std::fs::symlink_metadata(&full_t).is_ok()
            };

            let grep_count = hit_files_by_tok.get(tok.as_str()).map_or(0, HashSet::len);
            if exists_path && grep_count > 0 {
                obsolete_hits.push(format!("{tok}(exists+{grep_count}f)"));
            } else if exists_path {
                obsolete_hits.push(format!("{tok}(exists)"));
            } else if grep_count > 0 {
                obsolete_hits.push(format!("{tok}({grep_count}f)"));
            }
        }
    }

    let mut ov_status = String::new();
    let mut ov_violations_out = String::new();
    if has_wave_specs {
        if !is_attributing {
            ov_status = "UNVERIFIED_COMBINED_ONLY".to_string();
            ov_violations_out = "unverified".to_string();
        } else {
            let resolve_misowned = |path_arg: &str, owner_tid: &str| -> String {
                let mut other_owners = Vec::new();
                for other_tid in &ws_order {
                    if other_tid == owner_tid {
                        continue;
                    }
                    if test_ownership_path_match(path_arg, &ws_map[other_tid], case_insensitive) {
                        other_owners.push(other_tid.clone());
                    }
                }
                if !other_owners.is_empty() {
                    let sorted_other = sort_ordinal(other_owners, false);
                    format!("{path_arg}({owner_tid}->{})", sorted_other[0])
                } else {
                    format!("{path_arg}({owner_tid}->unowned)")
                }
            };

            let mut ov_violations = Vec::new();
            let mut attributed_paths: Vec<String> = Vec::new();
            let present_tasks: HashSet<String>;

            if has_worker_changes {
                present_tasks = wc_map.keys().cloned().collect();
                for tid in &wc_order {
                    let tid_owned = &ws_map[tid];
                    for wp in &wc_map[tid] {
                        attributed_paths.push(wp.clone());
                        if is_protected_wave_path(wp)
                            || test_ownership_path_match(wp, &protected_list, case_insensitive)
                        {
                            ov_violations.push(format!("{wp}({tid}->protected)"));
                            continue;
                        }
                        if test_ownership_path_match(wp, &ignored, case_insensitive) {
                            ov_violations.push(format!("{wp}({tid}->user_dirty)"));
                            continue;
                        }
                        let wp_key = if case_insensitive {
                            wp.to_ascii_lowercase()
                        } else {
                            wp.clone()
                        };
                        if test_ownership_path_match(wp, tid_owned, case_insensitive) {
                            if !all_changed_keys.contains(&wp_key) {
                                ov_violations.push(format!("{wp}({tid}->phantom)"));
                            }
                            continue;
                        }
                        ov_violations.push(resolve_misowned(wp, tid));
                    }
                }
            } else {
                present_tasks = wr_map.keys().cloned().collect();
                let parent_wt_id = resolve_safe_worktree_identity(
                    repo_root_raw,
                    "missing_repo_root",
                    "not_a_git_repo",
                    true,
                )?;
                let parent_top_norm = parent_wt_id.top_norm;
                let parent_common = parent_wt_id.common_dir;
                let mut seen_wt_tops = vec![parent_top_norm.clone()];

                struct ValidatedWorker {
                    tid: String,
                    w_top_norm: String,
                    w_base: String,
                    w_changed: Vec<String>,
                    eligible_paths: Vec<String>,
                }

                let mut validated_workers: Vec<ValidatedWorker> = Vec::new();
                let mut all_root_eligible: Vec<String> = Vec::new();
                let mut intervening_cache: HashMap<String, Vec<String>> = HashMap::new();

                for tid in &wr_order {
                    let w_base = wb_map
                        .get(tid)
                        .map(|s| s.as_str())
                        .unwrap_or(&resolved_base);
                    let wt_raw = &wr_map[tid];
                    if wt_raw.is_empty() {
                        if w_base != resolved_base {
                            if !merge_base_is_ancestor(
                                &repo_root,
                                w_base,
                                &resolved_base,
                                "WORKTREE_UNSAFE",
                            )
                            .unwrap_or(false)
                            {
                                return Err(fail(
                                    format!(
                                        "WORKTREE_UNSAFE: worker_base_not_ancestor_of_parent(task={tid},worker_base={w_base},parent_base={resolved_base})"
                                    ),
                                    2,
                                ));
                            }
                            if !intervening_cache.contains_key(w_base) {
                                let paths = run_git_paths_z(
                                    &repo_root,
                                    &[
                                        "diff",
                                        "--no-ext-diff",
                                        "--no-renames",
                                        "--name-only",
                                        "-z",
                                        w_base,
                                        &resolved_base,
                                        "--",
                                    ],
                                    GitZMode::Names,
                                    "MECHANICAL_FAIL",
                                    &no_env,
                                )?;
                                intervening_cache.insert(w_base.to_string(), paths);
                            }
                            let intervening = &intervening_cache[w_base];
                            let tid_owned = &ws_map[tid];
                            for ip in intervening {
                                if !ip.is_empty()
                                    && !test_checkpoint_path(ip)
                                    && test_ownership_path_match(ip, tid_owned, case_insensitive)
                                {
                                    push_unique_str(
                                        &mut ov_violations,
                                        format!("{ip}({tid}->stale_base_conflict)"),
                                    );
                                }
                            }
                        }
                        continue;
                    }
                    let w_id = resolve_safe_worktree_identity(
                        wt_raw,
                        "missing_worker_root",
                        "worker_not_git",
                        true,
                    )?;
                    if let Some(w_mid) = test_git_dir_mid_operation(&w_id.git_dir_path) {
                        return Err(fail(
                            format!("WORKTREE_UNSAFE: git_op_in_progress({w_mid})"),
                            2,
                        ));
                    }
                    if !paths_equal_fs(&w_id.common_dir, &parent_common, case_insensitive) {
                        return Err(fail(
                            format!(
                                "WORKTREE_UNSAFE: peer_repo_mismatch(expected={parent_common},actual={})",
                                w_id.common_dir
                            ),
                            2,
                        ));
                    }
                    let wt_same_git =
                        paths_equal_fs(&w_id.git_dir, &w_id.common_dir, case_insensitive);
                    if wt_same_git
                        || test_worktree_root_overlap(
                            &w_id.top_norm,
                            &parent_top_norm,
                            case_insensitive,
                        )
                    {
                        return Err(fail(
                            format!(
                                "WORKTREE_UNSAFE: not_isolated_linked_worktree(parent={parent_top_norm},worker={})",
                                w_id.top_norm
                            ),
                            2,
                        ));
                    }
                    for prev_top in &seen_wt_tops {
                        if test_worktree_root_overlap(&w_id.top_norm, prev_top, case_insensitive) {
                            return Err(fail(
                                format!(
                                    "WORKTREE_UNSAFE: duplicate_or_nested_worktree({})",
                                    w_id.top_norm
                                ),
                                2,
                            ));
                        }
                    }
                    seen_wt_tops.push(w_id.top_norm.clone());

                    let w_top_path = Path::new(&w_id.top_norm);
                    if !merge_base_is_ancestor(w_top_path, w_base, &w_id.head, "WORKTREE_UNSAFE")
                        .unwrap_or(false)
                    {
                        return Err(fail(
                            format!(
                                "WORKTREE_UNSAFE: base_not_ancestor_of_worker(task={tid},base={w_base},head={})",
                                w_id.head
                            ),
                            2,
                        ));
                    }
                    if w_base != resolved_base
                        && !merge_base_is_ancestor(
                            &repo_root,
                            w_base,
                            &resolved_base,
                            "WORKTREE_UNSAFE",
                        )
                        .unwrap_or(false)
                    {
                        return Err(fail(
                            format!(
                                "WORKTREE_UNSAFE: worker_base_not_ancestor_of_parent(task={tid},worker_base={w_base},parent_base={resolved_base})"
                            ),
                            2,
                        ));
                    }

                    let w_diff = run_git_paths_z(
                        w_top_path,
                        &[
                            "diff",
                            "--no-ext-diff",
                            "--no-renames",
                            "--name-only",
                            "-z",
                            w_base,
                            "--",
                        ],
                        GitZMode::Names,
                        "MECHANICAL_FAIL",
                        &no_env,
                    )?;
                    let w_ca = run_git_paths_z(
                        w_top_path,
                        &[
                            "diff",
                            "--no-ext-diff",
                            "--cached",
                            "--no-renames",
                            "--name-only",
                            "-z",
                            w_base,
                            "--",
                        ],
                        GitZMode::Names,
                        "MECHANICAL_FAIL",
                        &no_env,
                    )?;
                    let w_un = run_git_paths_z(
                        w_top_path,
                        &["ls-files", "--others", "--exclude-standard", "-z"],
                        GitZMode::Names,
                        "MECHANICAL_FAIL",
                        &no_env,
                    )?;
                    let mut w_changed = Vec::new();
                    let mut w_seen = HashSet::new();
                    for wp in w_diff.into_iter().chain(w_ca).chain(w_un) {
                        if !wp.is_empty() && !test_checkpoint_path(&wp) && w_seen.insert(wp.clone())
                        {
                            w_changed.push(wp);
                        }
                    }

                    let tid_owned = &ws_map[tid];
                    let mut eligible_paths = Vec::new();
                    for wp in &w_changed {
                        attributed_paths.push(wp.clone());
                        if is_protected_wave_path(wp)
                            || test_ownership_path_match(wp, &protected_list, case_insensitive)
                        {
                            ov_violations.push(format!("{wp}({tid}->protected)"));
                            continue;
                        }
                        if test_ownership_path_match(wp, &ignored, case_insensitive) {
                            ov_violations.push(format!("{wp}({tid}->user_dirty)"));
                            continue;
                        }
                        if !test_ownership_path_match(wp, tid_owned, case_insensitive) {
                            ov_violations.push(resolve_misowned(wp, tid));
                            continue;
                        }
                        let wp_key = if case_insensitive {
                            wp.to_ascii_lowercase()
                        } else {
                            wp.clone()
                        };
                        if !all_changed_keys.contains(&wp_key) {
                            ov_violations.push(format!("{wp}({tid}->content_mismatch)"));
                            continue;
                        }
                        eligible_paths.push(wp.clone());
                        all_root_eligible.push(wp.clone());
                    }

                    validated_workers.push(ValidatedWorker {
                        tid: tid.clone(),
                        w_top_norm: w_id.top_norm,
                        w_base: w_base.to_string(),
                        w_changed,
                        eligible_paths,
                    });
                }

                let mut root_state_batch: Option<RepoEffectiveStateBatch> = None;
                for vw in &validated_workers {
                    if !vw.eligible_paths.is_empty() {
                        let w_top_path = Path::new(&vw.w_top_norm);
                        let wt_state_batch = RepoEffectiveStateBatch::build(
                            w_top_path,
                            &vw.eligible_paths,
                            "MECHANICAL_FAIL",
                            Some(true),
                        )?;
                        if root_state_batch.is_none() {
                            root_state_batch = Some(RepoEffectiveStateBatch::build(
                                &repo_root,
                                &all_root_eligible,
                                "MECHANICAL_FAIL",
                                Some(true),
                            )?);
                        }
                        let root_batch = root_state_batch.as_ref().expect("root_state_batch");
                        for wp in &vw.eligible_paths {
                            let wt_state = wt_state_batch.state_for(wp, "MECHANICAL_FAIL")?;
                            let root_state = root_batch.state_for(wp, "MECHANICAL_FAIL")?;
                            if wt_state == "UNSAFE_REPARSE"
                                || root_state == "UNSAFE_REPARSE"
                                || wt_state == "INDEX_WT_DIVERGED"
                                || root_state == "INDEX_WT_DIVERGED"
                                || wt_state != root_state
                            {
                                ov_violations.push(format!("{wp}({}->content_mismatch)", vw.tid));
                            }
                        }
                    }

                    if vw.w_base != resolved_base {
                        if !intervening_cache.contains_key(&vw.w_base) {
                            let paths = run_git_paths_z(
                                &repo_root,
                                &[
                                    "diff",
                                    "--no-ext-diff",
                                    "--no-renames",
                                    "--name-only",
                                    "-z",
                                    &vw.w_base,
                                    &resolved_base,
                                    "--",
                                ],
                                GitZMode::Names,
                                "MECHANICAL_FAIL",
                                &no_env,
                            )?;
                            intervening_cache.insert(vw.w_base.clone(), paths);
                        }
                        let intervening = &intervening_cache[&vw.w_base];
                        let tid_owned = &ws_map[&vw.tid];
                        for ip in intervening {
                            if ip.is_empty() || test_checkpoint_path(ip) {
                                continue;
                            }
                            if test_ownership_path_match(ip, tid_owned, case_insensitive)
                                || vw
                                    .w_changed
                                    .iter()
                                    .any(|wp| paths_equal_fs(wp, ip, case_insensitive))
                            {
                                push_unique_str(
                                    &mut ov_violations,
                                    format!("{ip}({}->stale_base_conflict)", vw.tid),
                                );
                            }
                        }
                    }
                }
            }

            for gp in &all_changed {
                if !attributed_paths
                    .iter()
                    .any(|ap| paths_equal_fs(gp, ap, case_insensitive))
                {
                    ov_violations.push(format!("{gp}(unattributed)"));
                }
            }
            for pv in &protected_violations {
                ov_violations.push(format!("{pv}(protected)"));
            }
            for dt in &dirty_tamper_list {
                ov_violations.push(format!("{dt}(dirty_tamper)"));
            }

            let mut missing_workers = Vec::new();
            for tid in &ws_order {
                if !present_tasks.contains(tid) {
                    missing_workers.push(format!("{tid}(missing_worker)"));
                }
            }

            if !ov_violations.is_empty() {
                ov_status = "VIOLATION".to_string();
                ov_violations_out = sort_ordinal(ov_violations, false).join(",");
            } else if !missing_workers.is_empty() {
                ov_status = "PARTIAL_ATTRIBUTION".to_string();
                ov_violations_out = sort_ordinal(missing_workers, false).join(",");
            } else {
                ov_status = if has_worker_changes {
                    "CALLER_ATTRIBUTED".to_string()
                } else {
                    "VERIFIED_PER_WORKER".to_string()
                };
                ov_violations_out = "none".to_string();
            }
        }
    }

    let sc_out = if scope_creep.is_empty() {
        "none".to_string()
    } else {
        sort_ordinal(scope_creep, false).join(",")
    };
    let lo_out = if leftover_hits.is_empty() {
        "none".to_string()
    } else {
        leftover_hits.join(",")
    };
    let adv_out = if advisory_hits.is_empty() {
        "none".to_string()
    } else {
        advisory_hits.join(",")
    };
    let ob_out = if obsolete_hits.is_empty() {
        "none".to_string()
    } else {
        sort_ordinal(obsolete_hits, false).join(",")
    };
    let sf_out = if safety_hits.is_empty() {
        "none".to_string()
    } else {
        sort_ordinal(safety_hits, false).join(",")
    };
    let pv_out = if protected_violations.is_empty() {
        "none".to_string()
    } else {
        sort_ordinal(protected_violations, false).join(",")
    };
    let dt_out = if dirty_tamper_list.is_empty() {
        "none".to_string()
    } else {
        sort_ordinal(dirty_tamper_list, false).join(",")
    };

    let mut lines = vec![
        format!("scope_creep={sc_out}"),
        format!("leftovers={lo_out}"),
        format!("advisory_hits={adv_out}"),
        format!("obsolete_hits={ob_out}"),
        format!("safety_hits={sf_out}"),
    ];
    if has_protected_arg {
        lines.push(format!("protected_violations={pv_out}"));
    }
    if has_dirty_digests_arg {
        lines.push(format!("dirty_tamper={dt_out}"));
    }
    if has_wave_specs {
        lines.push(format!("ownership_verification={ov_status}"));
        lines.push(format!("ownership_violations={ov_violations_out}"));
    }

    let ov_ok = !has_wave_specs
        || matches!(
            ov_status.as_str(),
            "UNVERIFIED_COMBINED_ONLY" | "CALLER_ATTRIBUTED" | "VERIFIED_PER_WORKER"
        );
    let has_blockers = !(sc_out == "none"
        && lo_out == "none"
        && ob_out == "none"
        && sf_out == "none"
        && pv_out == "none"
        && dt_out == "none"
        && ov_ok);
    let (term, code) = if has_blockers {
        ("MECHANICAL_FINDINGS", 2)
    } else if adv_out != "none" {
        ("MECHANICAL_ADVISORY", 0)
    } else {
        ("MECHANICAL_OK", 0)
    };
    lines.push(term.to_string());
    Ok((lines.join("\n"), code))
}

#[cfg(test)]
mod tests {
    use super::run;
    use crate::git::run_git;
    use std::fs;
    use std::path::Path;

    fn git_ok(root: &Path, args: &[&str]) -> String {
        let no_env: [(&str, &str); 0] = [];
        let res = run_git(root, args, &no_env, None).expect("run_git");
        assert_eq!(
            res.exit_code,
            0,
            "git {:?} failed: {}",
            args,
            String::from_utf8_lossy(&res.stderr)
        );
        String::from_utf8_lossy(&res.stdout).trim().to_string()
    }

    #[test]
    fn worker_bases_validation_and_incremental_integration() {
        let tmp = std::env::temp_dir().join(format!(
            "b3-mech-wb-test-{}-{}",
            std::process::id(),
            crate::fs::next_tmp_suffix()
        ));
        let parent = tmp.join("parent");
        let wt_e = tmp.join("wt-e");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(parent.join("src")).expect("mkdir");
        fs::write(parent.join("src/a.rs"), "pub fn a() -> i32 { 1 }\n").expect("write a");
        fs::write(parent.join("src/e.rs"), "pub fn e() -> i32 { 1 }\n").expect("write e");

        git_ok(&parent, &["init"]);
        git_ok(&parent, &["config", "user.email", "t@example.com"]);
        git_ok(&parent, &["config", "user.name", "Test"]);
        git_ok(&parent, &["add", "."]);
        git_ok(&parent, &["commit", "-m", "sha_0"]);
        let sha_0 = git_ok(&parent, &["rev-parse", "HEAD"]);

        let parent_str = parent.to_string_lossy().into_owned();
        let wt_e_str = wt_e.to_string_lossy().into_owned();
        git_ok(&parent, &["worktree", "add", "--detach", &wt_e_str, &sha_0]);

        // Validation: --worker-bases requires --worker-roots
        let err_no_wr = run(
            &parent_str,
            &sha_0,
            "",
            "src/e.rs",
            "",
            "",
            false,
            "E=src/e.rs",
            "",
            "",
            &format!("E={sha_0}"),
            "",
            "",
            false,
        )
        .unwrap_err();
        assert_eq!(err_no_wr.code, 1);
        assert_eq!(
            err_no_wr.message,
            "MECHANICAL_FAIL: --worker-bases requires --worker-roots"
        );

        // Validation: invalid 40-hex SHA
        let err_hex = run(
            &parent_str,
            &sha_0,
            "",
            "src/e.rs",
            "",
            "",
            false,
            "E=src/e.rs",
            "",
            &format!("E={wt_e_str}"),
            "E=shortsha",
            "",
            "",
            false,
        )
        .unwrap_err();
        assert_eq!(err_hex.code, 1);
        assert_eq!(
            err_hex.message,
            "MECHANICAL_FAIL: --worker-bases invalid 40-hex SHA for task 'E'"
        );

        // Worker A integrates into Parent (HEAD -> sha_a) while wt-e stays on sha_0
        fs::write(parent.join("src/a.rs"), "pub fn a() -> i32 { 2 }\n").expect("update a");
        git_ok(&parent, &["add", "src/a.rs"]);
        git_ok(&parent, &["commit", "-m", "sha_a"]);
        let sha_a = git_ok(&parent, &["rev-parse", "HEAD"]);

        // Worker E edits src/e.rs in wt-e (still based on sha_0), staged into Parent WT
        fs::write(wt_e.join("src/e.rs"), "pub fn e() -> i32 { 42 }\n").expect("update wt-e");
        fs::write(parent.join("src/e.rs"), "pub fn e() -> i32 { 42 }\n").expect("apply e");

        let (out_ok, code_ok) = run(
            &parent_str,
            &sha_a,
            "",
            "src/e.rs",
            "",
            "",
            false,
            "E=src/e.rs",
            "",
            &format!("E={wt_e_str}"),
            &format!("E={sha_0}"),
            "",
            "",
            false,
        )
        .expect("incremental mechanical-check");
        assert_eq!(code_ok, 0, "out={out_ok}");
        assert!(
            out_ok.contains("ownership_verification=VERIFIED_PER_WORKER"),
            "out={out_ok}"
        );
        assert!(out_ok.contains("MECHANICAL_OK"), "out={out_ok}");

        // Now simulate intervening commit in Parent touching E's owned file (sha_a -> sha_conflict)
        fs::write(parent.join("src/e.rs"), "pub fn e() -> i32 { 99 }\n").expect("intervene e");
        git_ok(&parent, &["add", "src/e.rs"]);
        git_ok(&parent, &["commit", "-m", "intervening_e"]);
        let sha_conflict = git_ok(&parent, &["rev-parse", "HEAD"]);
        fs::write(parent.join("src/e.rs"), "pub fn e() -> i32 { 42 }\n").expect("reapply e");

        let (out_stale, code_stale) = run(
            &parent_str,
            &sha_conflict,
            "",
            "src/e.rs",
            "",
            "",
            false,
            "E=src/e.rs",
            "",
            &format!("E={wt_e_str}"),
            &format!("E={sha_0}"),
            "",
            "",
            false,
        )
        .expect("stale base mechanical-check");
        assert_eq!(code_stale, 2, "out={out_stale}");
        assert!(
            out_stale.contains("ownership_verification=VIOLATION"),
            "out={out_stale}"
        );
        assert!(
            out_stale.contains("src/e.rs(E->stale_base_conflict)"),
            "out={out_stale}"
        );

        let no_env: [(&str, &str); 0] = [];
        let _ = run_git(
            &parent,
            &["worktree", "remove", "--force", &wt_e_str],
            &no_env,
            None,
        );
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn worker_roots_multi_file_batch_preserves_diverged_deleted_and_valid_states() {
        let tmp = std::env::temp_dir().join(format!(
            "b3-mech-batch-wr-{}-{}",
            std::process::id(),
            crate::fs::next_tmp_suffix()
        ));
        let parent = tmp.join("parent");
        let wt_a = tmp.join("wt-a");
        let wt_b = tmp.join("wt-b");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(parent.join("src/a")).expect("mkdir a");
        fs::create_dir_all(parent.join("src/b")).expect("mkdir b");

        fs::write(
            parent.join("src/a/keep.rs"),
            "pub fn a_keep() -> i32 { 1 }\n",
        )
        .expect("w");
        fs::write(parent.join("src/a/del.rs"), "pub fn a_del() -> i32 { 1 }\n").expect("w");
        fs::write(parent.join("src/a/div.rs"), "pub fn a_div() -> i32 { 1 }\n").expect("w");
        fs::write(
            parent.join("src/a/with space.rs"),
            "pub fn sp() -> i32 { 1 }\n",
        )
        .expect("w");
        fs::write(parent.join("src/b/b1.rs"), "pub fn b1() -> i32 { 1 }\n").expect("w");
        fs::write(
            parent.join("src/b/b_del.rs"),
            "pub fn b_del() -> i32 { 1 }\n",
        )
        .expect("w");

        git_ok(&parent, &["init"]);
        git_ok(&parent, &["config", "user.email", "t@example.com"]);
        git_ok(&parent, &["config", "user.name", "Test"]);
        git_ok(&parent, &["add", "."]);
        git_ok(&parent, &["commit", "-m", "init"]);
        let sha_0 = git_ok(&parent, &["rev-parse", "HEAD"]);

        let parent_str = parent.to_string_lossy().into_owned();
        let wt_a_str = wt_a.to_string_lossy().into_owned();
        let wt_b_str = wt_b.to_string_lossy().into_owned();
        git_ok(&parent, &["worktree", "add", "--detach", &wt_a_str, &sha_0]);
        git_ok(&parent, &["worktree", "add", "--detach", &wt_b_str, &sha_0]);

        // 1. Valid multi-file batch across 2 linked worktrees (mod, untracked, spaces, deleted)
        fs::write(wt_a.join("src/a/keep.rs"), "pub fn a_keep() -> i32 { 2 }\n").expect("w");
        fs::write(
            wt_a.join("src/a/with space.rs"),
            "pub fn sp() -> i32 { 2 }\n",
        )
        .expect("w");
        fs::write(wt_a.join("src/a/new_a.rs"), "pub fn new_a() -> i32 { 3 }\n").expect("w");
        fs::remove_file(wt_a.join("src/a/del.rs")).expect("rm");

        fs::write(wt_b.join("src/b/b1.rs"), "pub fn b1() -> i32 { 10 }\n").expect("w");
        fs::write(
            wt_b.join("src/b/new_b.rs"),
            "pub fn new_b() -> i32 { 20 }\n",
        )
        .expect("w");
        fs::remove_file(wt_b.join("src/b/b_del.rs")).expect("rm");

        // Mirror same changes in parent
        fs::write(
            parent.join("src/a/keep.rs"),
            "pub fn a_keep() -> i32 { 2 }\n",
        )
        .expect("w");
        fs::write(
            parent.join("src/a/with space.rs"),
            "pub fn sp() -> i32 { 2 }\n",
        )
        .expect("w");
        fs::write(
            parent.join("src/a/new_a.rs"),
            "pub fn new_a() -> i32 { 3 }\n",
        )
        .expect("w");
        fs::remove_file(parent.join("src/a/del.rs")).expect("rm");

        fs::write(parent.join("src/b/b1.rs"), "pub fn b1() -> i32 { 10 }\n").expect("w");
        fs::write(
            parent.join("src/b/new_b.rs"),
            "pub fn new_b() -> i32 { 20 }\n",
        )
        .expect("w");
        fs::remove_file(parent.join("src/b/b_del.rs")).expect("rm");

        let wave_specs = "A=src/a;B=src/b";
        let worker_roots = format!("A={wt_a_str};B={wt_b_str}");

        let (out_ok, code_ok) = run(
            &parent_str,
            &sha_0,
            "",
            "src/a,src/b",
            "",
            "",
            false,
            wave_specs,
            "",
            &worker_roots,
            "",
            "",
            "",
            false,
        )
        .expect("valid batch run");
        assert_eq!(code_ok, 0, "out={out_ok}");
        assert!(
            out_ok.contains("ownership_verification=VERIFIED_PER_WORKER"),
            "out={out_ok}"
        );
        assert!(out_ok.contains("MECHANICAL_OK"), "out={out_ok}");

        // 2. INDEX_WT_DIVERGED in wt_a (staged != working tree for src/a/div.rs)
        fs::write(wt_a.join("src/a/div.rs"), "pub fn a_div() -> i32 { 2 }\n").expect("w");
        git_ok(&wt_a, &["add", "src/a/div.rs"]);
        fs::write(wt_a.join("src/a/div.rs"), "pub fn a_div() -> i32 { 3 }\n").expect("w");
        fs::write(parent.join("src/a/div.rs"), "pub fn a_div() -> i32 { 3 }\n").expect("w");

        let (out_div, code_div) = run(
            &parent_str,
            &sha_0,
            "",
            "src/a,src/b",
            "",
            "",
            false,
            wave_specs,
            "",
            &worker_roots,
            "",
            "",
            "",
            false,
        )
        .expect("diverged run");
        assert_eq!(code_div, 2, "out={out_div}");
        assert!(
            out_div.contains("ownership_verification=VIOLATION"),
            "out={out_div}"
        );
        assert!(
            out_div.contains("src/a/div.rs(A->content_mismatch)"),
            "out={out_div}"
        );

        // Reset src/a/div.rs back to clean, and test DELETED mismatch (deleted in wt_a, present in parent)
        git_ok(&wt_a, &["reset", "HEAD", "--", "src/a/div.rs"]);
        git_ok(&wt_a, &["checkout", "--", "src/a/div.rs"]);
        git_ok(&parent, &["checkout", "--", "src/a/div.rs"]);

        fs::write(
            parent.join("src/a/del.rs"),
            "pub fn a_del() -> i32 { 99 }\n",
        )
        .expect("w");
        let (out_del, code_del) = run(
            &parent_str,
            &sha_0,
            "",
            "src/a,src/b",
            "",
            "",
            false,
            wave_specs,
            "",
            &worker_roots,
            "",
            "",
            "",
            false,
        )
        .expect("deleted mismatch run");
        assert_eq!(code_del, 2, "out={out_del}");
        assert!(
            out_del.contains("src/a/del.rs(A->content_mismatch)"),
            "out={out_del}"
        );

        let no_env: [(&str, &str); 0] = [];
        let _ = run_git(
            &parent,
            &["worktree", "remove", "--force", &wt_a_str],
            &no_env,
            None,
        );
        let _ = run_git(
            &parent,
            &["worktree", "remove", "--force", &wt_b_str],
            &no_env,
            None,
        );
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn state_for_fails_closed_when_state_missing() {
        let batch = super::RepoEffectiveStateBatch {
            states: std::collections::HashMap::new(),
        };
        let err = batch
            .state_for("src/missing.rs", "MECHANICAL_FAIL")
            .expect_err("missing precomputed state must fail closed");
        assert_eq!(err.code, 1);
        assert!(
            err.message
                .contains("MECHANICAL_FAIL: missing precomputed state for src/missing.rs"),
            "unexpected err: {}",
            err.message
        );
    }

    #[test]
    fn batch_matches_git_pathspec_for_case_rename_dir_transition_and_submodule() {
        let tmp = std::env::temp_dir().join(format!(
            "b3-mech-f02-test-{}-{}",
            std::process::id(),
            crate::fs::next_tmp_suffix()
        ));
        let repo = tmp.join("repo");
        let sub_upstream = tmp.join("sub_upstream");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(repo.join("src/box_dir")).expect("mkdir");
        fs::create_dir_all(&sub_upstream).expect("mkdir sub");

        fs::write(repo.join("src/foo.rs"), "pub fn f() -> i32 { 1 }\n").expect("w foo");
        fs::write(repo.join("src/item"), "file before transition\n").expect("w item");
        fs::write(repo.join("src/box_dir/a.rs"), "pub fn b() -> i32 { 2 }\n").expect("w box");

        git_ok(&sub_upstream, &["init"]);
        git_ok(&sub_upstream, &["config", "user.email", "t@example.com"]);
        git_ok(&sub_upstream, &["config", "user.name", "Test"]);
        fs::write(sub_upstream.join("lib.rs"), "pub fn s() -> i32 { 7 }\n").expect("w sub");
        git_ok(&sub_upstream, &["add", "."]);
        git_ok(&sub_upstream, &["commit", "-m", "sub init"]);
        let sub_sha = git_ok(&sub_upstream, &["rev-parse", "HEAD"]);

        git_ok(&repo, &["init"]);
        git_ok(&repo, &["config", "user.email", "t@example.com"]);
        git_ok(&repo, &["config", "user.name", "Test"]);
        git_ok(
            &repo,
            &[
                "-c",
                "protocol.file.allow=always",
                "submodule",
                "add",
                &sub_upstream.to_string_lossy(),
                "deps/sub",
            ],
        );
        git_ok(&repo, &["add", "."]);
        git_ok(&repo, &["commit", "-m", "init"]);

        // 1. Case-only rename in index (src/foo.rs -> src/Foo.rs) must NOT trip INDEX_WT_DIVERGED
        git_ok(&repo, &["mv", "-f", "src/foo.rs", "src/Foo.rs"]);

        // 2. Directory transition: file -> dir (src/item -> src/item/child.rs) triggers INDEX_WT_DIVERGED
        fs::remove_file(repo.join("src/item")).expect("rm item");
        fs::create_dir_all(repo.join("src/item")).expect("mkdir item");
        fs::write(repo.join("src/item/child.rs"), "pub fn c() -> i32 { 3 }\n").expect("w child");
        git_ok(&repo, &["add", "-A", "src/item"]);

        // 3. Directory transition: dir -> file (src/box_dir/a.rs -> src/box_dir) resolves cleanly when WT matches index
        fs::remove_dir_all(repo.join("src/box_dir")).expect("rm box_dir");
        fs::write(repo.join("src/box_dir"), "file replacing dir\n").expect("w box_dir file");
        git_ok(&repo, &["add", "-A", "src/box_dir"]);

        let queried = vec![
            "src/Foo.rs".to_string(),
            "src/item".to_string(),
            "src/box_dir".to_string(),
            "deps/sub".to_string(),
        ];
        let b1 = super::RepoEffectiveStateBatch::build(&repo, &queried, "MECHANICAL_FAIL", None)
            .expect("batch build 1");

        let st_case = b1.state_for("src/Foo.rs", "MECHANICAL_FAIL").unwrap();
        assert!(st_case.starts_with("blob:"), "case rename st={st_case}");
        assert_eq!(
            b1.state_for("src/item", "MECHANICAL_FAIL").unwrap(),
            "INDEX_WT_DIVERGED"
        );
        let st_dir2file = b1.state_for("src/box_dir", "MECHANICAL_FAIL").unwrap();
        assert!(
            st_dir2file.starts_with("blob:"),
            "clean dir->file st={st_dir2file}"
        );
        assert_eq!(
            b1.state_for("deps/sub", "MECHANICAL_FAIL").unwrap(),
            format!("sub:160000 commit {sub_sha}")
        );

        // Dir -> file diverges when WT edits staged file; dirty submodule reports +dirty
        fs::write(repo.join("src/box_dir"), "diverged wt\n").expect("div box_dir");
        fs::write(repo.join("deps/sub/dirty.txt"), "dirty\n").expect("dirty sub");
        let b2 = super::RepoEffectiveStateBatch::build(&repo, &queried, "MECHANICAL_FAIL", None)
            .expect("batch build 2");
        assert_eq!(
            b2.state_for("src/box_dir", "MECHANICAL_FAIL").unwrap(),
            "INDEX_WT_DIVERGED"
        );
        let st_sub_dirty = b2.state_for("deps/sub", "MECHANICAL_FAIL").unwrap();
        assert!(
            st_sub_dirty.starts_with(&format!("sub:160000 commit {sub_sha}+dirty:")),
            "dirty sub st={st_sub_dirty}"
        );

        let _ = fs::remove_dir_all(&tmp);
    }
}
