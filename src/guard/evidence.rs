use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::error::{fail, B3Error};
use crate::fs::{
    format_utc_iso8601_now, is_hex64_lower, normalize_repo_root, sha256_file_hex, sort_ordinal,
    split_path_csv_checked_allow_abs, valid_timestamp_utc, write_atomic_lf,
};
use crate::git::{is_hex40, run_git};
use crate::guard::paths::{
    check_run_write_target, resolve_artifact_path, ArtifactPurpose, RunWriteAccess,
};

#[derive(Debug, Clone)]
pub(crate) struct ManifestInspection {
    pub status: &'static str, // "FRESH" | "STALE" | "MISSING" | "INVALID"
    pub files: Vec<String>,
    pub missing_files: Vec<String>,
    pub stale_files: Vec<String>,
    pub detail: String,
}

impl ManifestInspection {
    fn err(status: &'static str, detail: String) -> Self {
        Self {
            status,
            files: Vec::new(),
            missing_files: Vec::new(),
            stale_files: Vec::new(),
            detail,
        }
    }

    fn with_files(mut self, files: Vec<String>) -> Self {
        self.files = files;
        self
    }

    fn with_diff(
        mut self,
        files: Vec<String>,
        missing_files: Vec<String>,
        stale_files: Vec<String>,
    ) -> Self {
        self.files = files;
        self.missing_files = missing_files;
        self.stale_files = stale_files;
        self
    }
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
    let Some((m_full, m_rel)) =
        resolve_artifact_path(repo_root, manifest_path, ArtifactPurpose::EvidenceManifest)
    else {
        return ManifestInspection::err(
            "INVALID",
            "EVIDENCE_MISSING: invalid manifest path".to_string(),
        );
    };

    let raw_manifest = match std::fs::read_to_string(&m_full) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return ManifestInspection::err(
                "MISSING",
                format!("EVIDENCE_MISSING: missing manifest ({m_rel})"),
            );
        }
        Err(e) => {
            return ManifestInspection::err(
                "INVALID",
                format!("EVIDENCE_MISSING: invalid manifest ({m_rel}): {e}"),
            );
        }
    };
    let normalized = raw_manifest.replace("\r\n", "\n");
    if normalized.contains('\r') {
        return ManifestInspection::err(
            "INVALID",
            format!("EVIDENCE_MISSING: invalid manifest ({m_rel}): bare CR"),
        );
    }

    let mut has_schema = false;
    let mut has_head = false;
    let mut has_ts = false;
    let mut opt_keys: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut manifest_map: HashMap<String, String> = HashMap::new();
    let mut manifest_order: Vec<String> = Vec::new();

    for ln in normalized.split('\n') {
        if ln.is_empty() {
            continue;
        }
        if crate::fs::has_control_chars(ln) {
            return ManifestInspection::err(
                "INVALID",
                format!("EVIDENCE_MISSING: invalid manifest ({m_rel}): control character"),
            )
            .with_files(manifest_order);
        }
        if ln == "schema=b3-evidence-v1" {
            if has_schema {
                return ManifestInspection::err(
                    "INVALID",
                    format!("EVIDENCE_MISSING: invalid manifest ({m_rel}): duplicate schema"),
                )
                .with_files(manifest_order);
            }
            has_schema = true;
            continue;
        }
        if let Some(hs) = ln.strip_prefix("head_sha=") {
            if !has_head && (hs == "NO_HEAD" || is_hex40(hs)) {
                has_head = true;
                continue;
            }
            return ManifestInspection::err(
                "INVALID",
                format!(
                    "EVIDENCE_MISSING: invalid manifest ({m_rel}): invalid or duplicate head_sha"
                ),
            )
            .with_files(manifest_order);
        }
        if let Some(ts) = ln.strip_prefix("timestamp_utc=") {
            if !has_ts && valid_timestamp_utc(ts) {
                has_ts = true;
                continue;
            }
            return ManifestInspection::err(
                "INVALID",
                format!("EVIDENCE_MISSING: invalid manifest ({m_rel}): invalid or duplicate timestamp_utc"),
            )
            .with_files(manifest_order);
        }
        if let Some(rest) = ln.strip_prefix("file=") {
            if rest.len() > 65 && rest.is_char_boundary(64) && rest.as_bytes()[64] == b' ' {
                let h = &rest[..64];
                let rp = &rest[65..];
                if is_hex64_lower(h) && !rp.is_empty() && !rp.starts_with(' ') && !rp.ends_with(' ')
                {
                    let Some((_, rel)) =
                        resolve_artifact_path(repo_root, rp, ArtifactPurpose::EvidenceSource)
                    else {
                        return ManifestInspection::err(
                            "INVALID",
                            format!("EVIDENCE_MISSING: invalid path {rp}"),
                        )
                        .with_files(manifest_order);
                    };
                    if manifest_map.contains_key(&rel) {
                        return ManifestInspection::err(
                            "INVALID",
                            format!("EVIDENCE_MISSING: duplicate entry {rel}"),
                        )
                        .with_files(manifest_order);
                    }
                    manifest_map.insert(rel.clone(), h.to_string());
                    manifest_order.push(rel);
                    continue;
                }
            }
            return ManifestInspection::err(
                "INVALID",
                format!("EVIDENCE_MISSING: invalid manifest ({m_rel})"),
            )
            .with_files(manifest_order);
        }
        // Compatible additive optional metadata keys (single-line, ASCII identifier, unique).
        if let Some((k, _v)) = ln.split_once('=') {
            let valid_opt_key = !k.is_empty()
                && k != "schema"
                && k != "head_sha"
                && k != "timestamp_utc"
                && k != "file"
                && k.bytes().next().is_some_and(|b| b.is_ascii_alphabetic())
                && k.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
            if valid_opt_key && opt_keys.insert(k.to_string()) {
                continue;
            }
        }
        return ManifestInspection::err(
            "INVALID",
            format!("EVIDENCE_MISSING: invalid manifest ({m_rel})"),
        )
        .with_files(manifest_order);
    }

    if !has_schema || !has_head || !has_ts || manifest_order.is_empty() {
        return ManifestInspection::err(
            "INVALID",
            format!("EVIDENCE_MISSING: invalid manifest ({m_rel})"),
        )
        .with_files(manifest_order);
    }

    if !required_sources.is_empty() {
        let mut uncovered = Vec::new();
        for sp in required_sources {
            let Some((_, rel)) =
                resolve_artifact_path(repo_root, sp, ArtifactPurpose::EvidenceSource)
            else {
                return ManifestInspection::err(
                    "INVALID",
                    format!("EVIDENCE_MISSING: invalid path {sp}"),
                )
                .with_files(manifest_order);
            };
            if !manifest_map.contains_key(&rel) && !uncovered.iter().any(|u| u == &rel) {
                uncovered.push(rel);
            }
        }
        if !uncovered.is_empty() {
            let sorted_unc = sort_ordinal(uncovered, false).join(",");
            return ManifestInspection::err(
                "MISSING",
                format!("EVIDENCE_MISSING: uncovered {sorted_unc}"),
            )
            .with_files(manifest_order);
        }
    }

    let mut missing_files = Vec::new();
    let mut stale_files = Vec::new();
    for rel in &manifest_order {
        let Some((c_full, _)) =
            resolve_artifact_path(repo_root, rel, ArtifactPurpose::EvidenceSource)
        else {
            return ManifestInspection::err(
                "INVALID",
                format!("EVIDENCE_MISSING: invalid path {rel}"),
            )
            .with_diff(manifest_order, missing_files, stale_files);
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
                        return ManifestInspection::err("MISSING", e.message).with_diff(
                            manifest_order,
                            missing_files,
                            stale_files,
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
        return ManifestInspection::err(
            "MISSING",
            format!("EVIDENCE_MISSING: {}", missing_sorted.join(",")),
        )
        .with_diff(manifest_order, missing_sorted, stale_sorted);
    }
    if !stale_sorted.is_empty() {
        return ManifestInspection::err(
            "STALE",
            format!("EVIDENCE_STALE: {}", stale_sorted.join(",")),
        )
        .with_diff(manifest_order, missing_sorted, stale_sorted);
    }
    let detail = format!("EVIDENCE_FRESH: {} files", manifest_order.len());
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

    let wt_root = crate::guard::paths::checked_wt_root(&repo_root).ok();
    let state_root = wt_root
        .as_deref()
        .and_then(|wt| crate::guard::paths::resolve_repo_state_root_for_wt(wt).ok());
    let mut comma_bases: Vec<&Path> = Vec::with_capacity(3);
    if let Some(ref wt) = wt_root {
        comma_bases.push(wt.as_path());
    }
    if wt_root.as_deref() != Some(repo_root.as_path()) {
        comma_bases.push(repo_root.as_path());
    }
    if let Some(ref sr) = state_root {
        comma_bases.push(sr.as_path());
    }
    crate::fs::reject_literal_comma_csv(source_paths, &comma_bases, &[], "EVIDENCE_MISSING")?;
    let src_list = split_path_csv_checked_allow_abs(
        source_paths,
        "EVIDENCE_MISSING",
        true,
        Some("EVIDENCE_MISSING: invalid path ."),
    )?;

    if write_manifest {
        let _owner_locks =
            super::paths::acquire_owner_publication_locks(&repo_root, &m_full, "EVIDENCE_MISSING")?;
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
    use crate::guard::runs::{new_run, resolve_run};
    use crate::guard::test_support::init_test_repo;
    use std::collections::HashMap;
    use std::fs;

    #[test]
    fn manifest_inspection_caches_hashes_and_matches_run_semantics() {
        let (tmp, _state) = init_test_repo("evidence-cache");
        fs::create_dir_all(tmp.join("src")).unwrap();
        write_atomic_lf(&tmp.join("src/a.rs"), "pub fn a() {}\n").unwrap();
        write_atomic_lf(&tmp.join("src/b.rs"), "pub fn b() {}\n").unwrap();

        let tmp_str = tmp.as_str();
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
    }

    #[test]
    fn evidence_manifest_256_trial_boundary_fuzz() {
        use crate::fs::sha256_bytes_hex;
        use crate::guard::runs::{new_run, resolve_run};
        use crate::guard::test_support::init_test_repo;

        let (repo_guard, _state_guard) = init_test_repo("ev-fuzz-256");
        let repo = &repo_guard.path;
        write_atomic_lf(&repo.join("src/a.rs"), "fn a() {}\n").unwrap();
        let src_sha = sha256_bytes_hex(b"fn a() {}\n");
        let repo_str = repo.to_string_lossy().to_string();
        let run_id = new_run(&repo_str, "evfuzz", "20261201-0004", "ship").unwrap();
        let run_dir = resolve_run(&repo_str, &run_id, "ship", false).unwrap();
        let m_path = format!("{run_dir}/evidence/fuzz.manifest");
        let m_pb = std::path::PathBuf::from(&m_path);
        std::fs::create_dir_all(m_pb.parent().unwrap()).unwrap();

        let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut next_u64 = || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x
        };
        for i in 0..256usize {
            let mode = (next_u64() % 7) as usize;
            let body = match mode {
                0 => format!(
                    "schema=b3-evidence-v1\nhead_sha=NO_HEAD\ntimestamp_utc=2026-12-22T00:00:00Z\n\
                     opt_k{i}=v{i}-é\nfile={src_sha} src/a.rs\n"
                ),
                1 => format!(
                    "schema=b3-evidence-v1\nschema=b3-evidence-v1\nhead_sha=NO_HEAD\n\
                     timestamp_utc=2026-12-22T00:00:00Z\nfile={src_sha} src/a.rs\n"
                ),
                2 => format!(
                    "schema=b3-evidence-v1\nhead_sha=NO_HEAD\ntimestamp_utc=2026-12-22T00:00:00Z\n\
                     dup_{i}=1\ndup_{i}=2\nfile={src_sha} src/a.rs\n"
                ),
                3 => format!(
                    "schema=b3-evidence-v1\nhead_sha=NO_HEAD\ntimestamp_utc=2026-12-22T00:00:00Z\n\
                     file={}é{} src/a.rs\n",
                    "a".repeat(63),
                    "b".repeat(1 + (i % 10))
                ),
                4 => format!(
                    "schema=b3-evidence-v1\rhead_sha=NO_HEAD\ntimestamp_utc=2026-12-22T00:00:00Z\n\
                     file={src_sha} src/a.rs\n"
                ),
                5 => format!(
                    "schema=b3-evidence-v1\nhead_sha=NO_HEAD\ntimestamp_utc=2026-12-22T00:00:00Z\n\
                     file={src_sha}  src/a.rs\n"
                ),
                _ => format!(
                    "schema=b3-evidence-v1\nhead_sha=NO_HEAD\ntimestamp_utc=2026-12-22T00:00:00Z\n\
                     file={src_sha} src/a.rs \n"
                ),
            };
            std::fs::write(&m_pb, body.as_bytes()).unwrap();
            let mut cache = HashMap::new();
            let res = inspect_manifest_with_hash_cache(repo, &m_path, &[], &mut cache);
            if mode == 0 {
                assert_eq!(res.status, "FRESH", "trial={i}: {}", res.detail);
            } else {
                assert_eq!(
                    res.status, "INVALID",
                    "trial={i} mode={mode}: {}",
                    res.detail
                );
            }
        }
    }
}
