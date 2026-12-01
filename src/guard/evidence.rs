use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::error::{fail, B3Error};
use crate::fs::{
    is_hex64_lower, normalize_repo_root, sha256_file_hex, sort_ordinal,
    split_path_csv_checked_allow_abs, valid_timestamp_utc, write_atomic_lf,
};
use crate::git::{is_hex40, run_git};
use crate::guard::runs::{
    check_run_write_target, resolve_artifact_path, ArtifactPurpose, RunWriteAccess,
};
use crate::guard::verify::format_utc_iso8601_now;

#[derive(Debug, Clone)]
pub(crate) struct ManifestInspection {
    pub status: &'static str, // "FRESH" | "STALE" | "MISSING" | "INVALID"
    pub files: Vec<String>,
    pub missing_files: Vec<String>,
    pub stale_files: Vec<String>,
    pub detail: String,
}

fn sha256_file_for_evidence(path: &Path) -> Result<String, B3Error> {
    sha256_file_hex(path).map_err(|e| {
        fail(
            format!("EVIDENCE_MISSING: failed reading file: {}", e.message),
            1,
        )
    })
}

/// Parses and validates a `b3-evidence-v1` manifest against `required_sources` on disk,
/// caching SHA-256 digests in `hash_cache` keyed by canonical `PathBuf`.
pub(crate) fn inspect_manifest_with_hash_cache(
    repo_root: &Path,
    manifest_path: &str,
    required_sources: &[String],
    hash_cache: &mut HashMap<PathBuf, String>,
) -> ManifestInspection {
    let make_err = |_m_disp: String,
                    status: &'static str,
                    _head_sha: String,
                    files: Vec<String>,
                    missing_files: Vec<String>,
                    stale_files: Vec<String>,
                    detail: String| ManifestInspection {
        status,
        files,
        missing_files,
        stale_files,
        detail,
    };

    let Some((m_full, m_rel)) =
        resolve_artifact_path(repo_root, manifest_path, ArtifactPurpose::EvidenceManifest)
    else {
        return make_err(
            manifest_path.trim().to_string(),
            "INVALID",
            String::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            "EVIDENCE_MISSING: invalid manifest path".to_string(),
        );
    };

    if !m_full.is_file() {
        return make_err(
            m_rel.clone(),
            "MISSING",
            String::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            format!("EVIDENCE_MISSING: missing manifest ({m_rel})"),
        );
    }
    let Ok(raw_manifest) = std::fs::read_to_string(&m_full) else {
        return make_err(
            m_rel.clone(),
            "MISSING",
            String::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            format!("EVIDENCE_MISSING: missing manifest ({m_rel})"),
        );
    };

    let mut has_schema = false;
    let mut has_head = false;
    let mut head_sha = String::new();
    let mut has_ts = false;
    let mut manifest_map: HashMap<String, String> = HashMap::new();
    let mut manifest_order: Vec<String> = Vec::new();

    for raw_line in raw_manifest.lines() {
        let ln = raw_line.trim();
        if ln.is_empty() {
            continue;
        }
        if ln == "schema=b3-evidence-v1" {
            has_schema = true;
            continue;
        }
        if let Some(hs) = ln.strip_prefix("head_sha=") {
            if hs == "NO_HEAD" || is_hex40(hs) {
                has_head = true;
                head_sha = hs.to_string();
                continue;
            }
        }
        if let Some(ts) = ln.strip_prefix("timestamp_utc=") {
            if valid_timestamp_utc(ts) {
                has_ts = true;
                continue;
            }
        }
        if let Some(rest) = ln.strip_prefix("file=") {
            if rest.len() > 65 {
                let h = &rest[..64];
                let sep_and_rp = &rest[64..];
                if is_hex64_lower(h)
                    && (sep_and_rp.starts_with(' ') || sep_and_rp.starts_with('\t'))
                {
                    let rp = sep_and_rp.trim_start_matches([' ', '\t']).trim();
                    if !rp.is_empty() {
                        let Some((_, rel)) =
                            resolve_artifact_path(repo_root, rp, ArtifactPurpose::EvidenceSource)
                        else {
                            return make_err(
                                m_rel,
                                "INVALID",
                                head_sha,
                                manifest_order,
                                Vec::new(),
                                Vec::new(),
                                format!("EVIDENCE_MISSING: invalid path {rp}"),
                            );
                        };
                        if manifest_map.contains_key(&rel) {
                            return make_err(
                                m_rel,
                                "INVALID",
                                head_sha,
                                manifest_order,
                                Vec::new(),
                                Vec::new(),
                                format!("EVIDENCE_MISSING: duplicate entry {rel}"),
                            );
                        }
                        manifest_map.insert(rel.clone(), h.to_string());
                        manifest_order.push(rel);
                        continue;
                    }
                }
            }
        }
        return make_err(
            m_rel.clone(),
            "INVALID",
            head_sha,
            manifest_order,
            Vec::new(),
            Vec::new(),
            format!("EVIDENCE_MISSING: invalid manifest ({m_rel})"),
        );
    }

    if !has_schema || !has_head || !has_ts || manifest_order.is_empty() {
        return make_err(
            m_rel.clone(),
            "INVALID",
            head_sha,
            manifest_order,
            Vec::new(),
            Vec::new(),
            format!("EVIDENCE_MISSING: invalid manifest ({m_rel})"),
        );
    }

    if !required_sources.is_empty() {
        let mut uncovered = Vec::new();
        for sp in required_sources {
            let Some((_, rel)) =
                resolve_artifact_path(repo_root, sp, ArtifactPurpose::EvidenceSource)
            else {
                return make_err(
                    m_rel,
                    "INVALID",
                    head_sha,
                    manifest_order,
                    Vec::new(),
                    Vec::new(),
                    format!("EVIDENCE_MISSING: invalid path {sp}"),
                );
            };
            if !manifest_map.contains_key(&rel) && !uncovered.iter().any(|u| u == &rel) {
                uncovered.push(rel);
            }
        }
        if !uncovered.is_empty() {
            let sorted_unc = sort_ordinal(uncovered, false).join(",");
            return make_err(
                m_rel,
                "MISSING",
                head_sha,
                manifest_order,
                Vec::new(),
                Vec::new(),
                format!("EVIDENCE_MISSING: uncovered {sorted_unc}"),
            );
        }
    }

    let mut missing_files = Vec::new();
    let mut stale_files = Vec::new();
    for rel in &manifest_order {
        let Some((c_full, _)) =
            resolve_artifact_path(repo_root, rel, ArtifactPurpose::EvidenceSource)
        else {
            let detail = format!("EVIDENCE_MISSING: invalid path {rel}");
            return make_err(
                m_rel,
                "INVALID",
                head_sha,
                manifest_order.clone(),
                missing_files,
                stale_files,
                detail,
            );
        };
        if !c_full.is_file() {
            missing_files.push(rel.clone());
        } else {
            let canon_key = std::fs::canonicalize(&c_full).unwrap_or_else(|_| c_full.clone());
            let cur_hash = if let Some(cached) = hash_cache.get(&canon_key) {
                cached.clone()
            } else {
                match sha256_file_for_evidence(&c_full) {
                    Ok(h) => {
                        hash_cache.insert(canon_key, h.clone());
                        h
                    }
                    Err(e) => {
                        return make_err(
                            m_rel,
                            "MISSING",
                            head_sha,
                            manifest_order.clone(),
                            missing_files,
                            stale_files,
                            e.message,
                        );
                    }
                }
            };
            if cur_hash != manifest_map[rel] {
                stale_files.push(rel.clone());
            }
        }
    }

    let missing_sorted = sort_ordinal(missing_files, false);
    let stale_sorted = sort_ordinal(stale_files, false);
    if !missing_sorted.is_empty() {
        let detail = format!("EVIDENCE_MISSING: {}", missing_sorted.join(","));
        return make_err(
            m_rel,
            "MISSING",
            head_sha,
            manifest_order,
            missing_sorted,
            stale_sorted,
            detail,
        );
    }
    if !stale_sorted.is_empty() {
        let detail = format!("EVIDENCE_STALE: {}", stale_sorted.join(","));
        return make_err(
            m_rel,
            "STALE",
            head_sha,
            manifest_order,
            missing_sorted,
            stale_sorted,
            detail,
        );
    }
    let detail = format!("EVIDENCE_FRESH: {} files", manifest_order.len());
    let _ = head_sha;
    let _ = m_rel;
    ManifestInspection {
        status: "FRESH",
        files: manifest_order,
        missing_files: missing_sorted,
        stale_files: stale_sorted,
        detail,
    }
}

/// Executes `b3 guard evidence-check`.
pub fn run(
    repo_root_raw: &str,
    source_paths: &str,
    manifest_path: &str,
    write_manifest: bool,
) -> Result<(String, i32), B3Error> {
    let repo_root = normalize_repo_root(repo_root_raw)?;
    let Some((m_full, m_rel)) =
        resolve_artifact_path(&repo_root, manifest_path, ArtifactPurpose::EvidenceManifest)
    else {
        return Err(fail("EVIDENCE_MISSING: invalid manifest path", 1));
    };

    let src_list = split_path_csv_checked_allow_abs(
        source_paths,
        "EVIDENCE_MISSING",
        true,
        Some("EVIDENCE_MISSING: invalid path ."),
    )?;

    if write_manifest {
        check_run_write_target(&repo_root, &m_full, RunWriteAccess::OwnerOnly)?;
        if src_list.is_empty() {
            return Err(fail("EVIDENCE_MISSING: missing --source-paths", 1));
        }
        let mut checked_map: HashMap<String, PathBuf> = HashMap::with_capacity(src_list.len());
        let mut checked = Vec::with_capacity(src_list.len());
        for sp in &src_list {
            let Some((full, rel)) =
                resolve_artifact_path(&repo_root, sp, ArtifactPurpose::EvidenceSource)
            else {
                return Err(fail(format!("EVIDENCE_MISSING: invalid path {sp}"), 1));
            };
            if let std::collections::hash_map::Entry::Vacant(entry) = checked_map.entry(rel) {
                checked.push(entry.key().clone());
                entry.insert(full);
            }
        }
        let sorted_src = sort_ordinal(checked, false);
        let mut missing_list = Vec::new();
        let mut entries = Vec::with_capacity(sorted_src.len());
        for rel in &sorted_src {
            let full = &checked_map[rel];
            if !full.is_file() {
                missing_list.push(rel.clone());
            } else {
                let hash_hex = sha256_file_for_evidence(full)?;
                entries.push(format!("file={hash_hex} {rel}"));
            }
        }
        if !missing_list.is_empty() {
            return Err(fail(
                format!("EVIDENCE_MISSING: {}", missing_list.join(",")),
                1,
            ));
        }

        let no_env: [(&str, &str); 0] = [];
        let head_res = run_git(
            &repo_root,
            &["rev-parse", "--verify", "--quiet", "HEAD"],
            &no_env,
            None,
        )?;
        let raw_head = String::from_utf8_lossy(&head_res.stdout).trim().to_string();
        let head_sha = if head_res.exit_code == 0 && is_hex40(&raw_head) {
            raw_head
        } else {
            "NO_HEAD".to_string()
        };
        let ts_utc = format_utc_iso8601_now();
        let mut body_lines = vec![
            "schema=b3-evidence-v1".to_string(),
            format!("head_sha={head_sha}"),
            format!("timestamp_utc={ts_utc}"),
        ];
        let count = entries.len();
        body_lines.extend(entries);
        let body = body_lines.join("\n") + "\n";
        write_atomic_lf(&m_full, &body)?;
        return Ok((format!("EVIDENCE_WRITTEN: {count} files -> {m_rel}"), 0));
    }

    let mut hash_cache = HashMap::new();
    let insp =
        inspect_manifest_with_hash_cache(&repo_root, manifest_path, &src_list, &mut hash_cache);
    match insp.status {
        "FRESH" => Ok((insp.detail, 0)),
        "STALE" => Err(fail(insp.detail, 2)),
        _ => Err(fail(insp.detail, 1)),
    }
}

#[cfg(test)]
mod tests {
    use super::{inspect_manifest_with_hash_cache, run as evidence_run};
    use crate::fs::write_atomic_lf;
    use crate::git::run_git;
    use crate::guard::runs::{new_run, resolve_run};
    use std::collections::HashMap;
    use std::fs;

    #[test]
    fn manifest_inspection_caches_hashes_and_matches_run_semantics() {
        let tmp = std::env::temp_dir().join(format!(
            "b3-evidence-cache-{}-{}",
            std::process::id(),
            crate::fs::next_tmp_suffix()
        ));
        let state_dir = std::env::temp_dir().join(format!(
            "b3-evidence-state-{}-{}",
            std::process::id(),
            crate::fs::next_tmp_suffix()
        ));
        let _ = fs::remove_dir_all(&tmp);
        let _ = fs::remove_dir_all(&state_dir);
        fs::create_dir_all(tmp.join("src")).unwrap();
        fs::create_dir_all(&state_dir).unwrap();
        let no_env: [(&str, &str); 0] = [];
        assert_eq!(
            run_git(&tmp, &["init"], &no_env, None).unwrap().exit_code,
            0
        );
        write_atomic_lf(&tmp.join("src/a.rs"), "pub fn a() {}\n").unwrap();
        write_atomic_lf(&tmp.join("src/b.rs"), "pub fn b() {}\n").unwrap();

        struct StateDirGuard {
            prev: Option<std::ffi::OsString>,
        }
        impl Drop for StateDirGuard {
            fn drop(&mut self) {
                match self.prev.take() {
                    Some(prev) => std::env::set_var("B3_STATE_DIR", prev),
                    None => std::env::remove_var("B3_STATE_DIR"),
                }
            }
        }
        let _env_lock = crate::hook::HOOK_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let _state_guard = StateDirGuard {
            prev: std::env::var_os("B3_STATE_DIR"),
        };
        std::env::set_var("B3_STATE_DIR", &state_dir);

        let tmp_str = tmp.to_string_lossy().into_owned();
        let run_id = new_run(&tmp_str, "evcache", "20261201-0003", "ship").unwrap();
        let run_dir = resolve_run(&tmp_str, &run_id, "ship", false).unwrap();
        let m1 = format!("{run_dir}/evidence/m1.manifest");
        let m2 = format!("{run_dir}/evidence/m2.manifest");

        assert_eq!(
            evidence_run(&tmp_str, "src/a.rs,src/b.rs", &m1, true)
                .unwrap()
                .1,
            0
        );
        assert_eq!(evidence_run(&tmp_str, "src/a.rs", &m2, true).unwrap().1, 0);

        let mut hash_cache = HashMap::new();
        let i1 = inspect_manifest_with_hash_cache(&tmp, &m1, &[], &mut hash_cache);
        assert_eq!(i1.status, "FRESH");
        assert_eq!(i1.files.len(), 2);
        assert_eq!(hash_cache.len(), 2);

        let i2 = inspect_manifest_with_hash_cache(&tmp, &m2, &[], &mut hash_cache);
        assert_eq!(i2.status, "FRESH");
        assert_eq!(hash_cache.len(), 2);

        write_atomic_lf(&tmp.join("src/a.rs"), "pub fn a() { /* changed */ }\n").unwrap();
        let mut stale_cache = HashMap::new();
        let i_stale = inspect_manifest_with_hash_cache(&tmp, &m1, &[], &mut stale_cache);
        assert_eq!(i_stale.status, "STALE");
        assert_eq!(i_stale.stale_files, vec!["src/a.rs".to_string()]);
        assert_eq!(evidence_run(&tmp_str, "", &m1, false).unwrap_err().code, 2);

        drop(_state_guard);
        drop(_env_lock);
        let _ = fs::remove_dir_all(&tmp);
        let _ = fs::remove_dir_all(&state_dir);
    }
}
