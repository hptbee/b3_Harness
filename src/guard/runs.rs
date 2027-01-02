use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::config::RiskTier;
use crate::error::{fail, B3Error};
use crate::fs::{
    expand_windows_long_existing_prefix, find_reparse_in_path_hierarchy, format_utc_iso8601_now,
    has_control_chars, is_hex64_lower, is_protected_wave_path, is_reparse_or_symlink,
    is_reparse_or_symlink_meta, is_unc_or_network_path, is_valid_task_id, normalize_path_value,
    normalize_repo_root, path_matches_prefix, paths_equal_fs, read_small_nonlink_file,
    remove_dir_tree_safely, resolve_safe_repo_write_path, sha256_bytes_hex, sort_ordinal,
    split_csv_list, split_path_csv_checked, test_checkpoint_path, test_checkpoint_staging_path,
    test_contained_repo_path, test_secret_path, test_wave_path_contained, test_wave_path_overlap,
    test_worktree_root_overlap, write_atomic_lf, WaveOverlap,
};
use crate::git::{is_hex40, run_git, test_repo_case_insensitive, try_rev_parse_commit};
use crate::guard::cache::inspect_context_cache_with_maps;
use crate::guard::evidence::inspect_manifest_with_hash_cache;
use crate::guard::freshness::{cached_is_ancestor, check_freshness_with_snapshot};
use crate::guard::ledger::{
    evaluate_run_review_state, inspect_review_ledger_readonly, LedgerInspection, ReviewState,
    SizeClass,
};
use crate::guard::plan::{
    canonical_research_output_stage, compute_invalidation_with_fps, is_safe_plan_rel_path,
    is_unresolved_marker, parse_plan_markdown, parse_verified_outputs_csv, producer_supports_stage,
    validate_plan, CanonicalPlan, PlanCheckOptions, PlanContractContext, PlanKind,
    PreparedPlanGraph,
};
use crate::guard::push_unique_str;
use crate::guard::test_proof::parse_required_cases;
use crate::guard::verify::{
    collect_tree_fingerprint_maps, read_compact_log_excerpt, scope_satisfies,
    test_verify_receipt_with_maps_and_cases, RunVerifyPreload, TreeFingerprintMaps,
};
use crate::guard::worktree::{
    format_worktree_health_report, inspect_worktrees_health, inspect_worktrees_health_scoped,
    list_registered_linked_worktree_roots, normalize_worktree_root_for_match,
    resolve_safe_worktree_identity, run_health_standalone, KnownWorktreeHint, ScopedDirtyIgnore,
    WorktreeHealthReport, WorktreeIdentity,
};

pub use crate::guard::packets::RunCheckOptions;
use crate::guard::packets::*;
use crate::guard::paths::*;
pub use crate::guard::paths::{
    active_worktree_run_id_pure_fs, classify_state_rel_path, resolve_artifact_path,
    resolve_repo_state_root, ArtifactPurpose, StatePathClass,
};
mod state_backup;

pub(crate) use state_backup::run as state_backup_run;

static LOCK_SEQ: AtomicU64 = AtomicU64::new(0);

struct RunLayout {
    ns_dir: PathBuf,
    runs_dir: PathBuf,
    current_dir: PathBuf,
    current_file: PathBuf,
}

impl RunLayout {
    fn resolve_wt(wt_root: &Path, namespace: &str, err_prefix: &str) -> Result<Self, B3Error> {
        let trimmed = if namespace.trim().is_empty() {
            "ship"
        } else {
            namespace.trim()
        };
        if !matches!(trimmed, "ship" | "research-ship") {
            return Err(fail(format!("INVALID_NAMESPACE: {trimmed}"), 1));
        }

        let state_root = resolve_repo_state_root_for_wt(wt_root)?;
        let ns_dir = state_root.join(trimmed);
        let runs_dir = ns_dir.join("runs");
        let current_dir = ns_dir.join("current");
        let current_file = current_dir.join(worktree_key_for_wt(wt_root));
        if find_reparse_in_path_hierarchy(&state_root).is_some()
            || is_reparse_or_symlink(&ns_dir)
            || is_reparse_or_symlink(&runs_dir)
            || is_reparse_or_symlink(&current_dir)
            || is_reparse_or_symlink(&current_file)
        {
            return Err(fail(format!("{err_prefix}: runs directory is a link"), 1));
        }
        Ok(Self {
            ns_dir,
            runs_dir,
            current_dir,
            current_file,
        })
    }

    fn format_run_output(&self, run_id: &str) -> String {
        display_clean(&self.runs_dir.join(run_id))
    }
}

pub(crate) struct StateLockGuard {
    // Windows keeps a non-inheritable, delete-on-close handle for the *same*
    // sentinel path used by old binaries. No path-based cleanup can remove a
    // successor generation. File ownership is not child-writer custody.
    #[cfg(windows)]
    _file: fs::File,
    #[cfg(not(windows))]
    path: PathBuf,
    #[cfg(not(windows))]
    token: String,
}

#[cfg(not(windows))]
impl Drop for StateLockGuard {
    fn drop(&mut self) {
        if let Some(raw) = read_small_nonlink_file(&self.path) {
            if raw.trim() == self.token {
                let _ = fs::remove_file(&self.path);
            }
        }
    }
}

#[cfg(windows)]
pub(crate) fn require_local_state_lock_volume(lock_dir: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;

    const DRIVE_FIXED: u32 = 3;
    #[link(name = "kernel32")]
    extern "system" {
        fn GetVolumePathNameW(path: *const u16, volume: *mut u16, size: u32) -> i32;
        fn GetDriveTypeW(root: *const u16) -> u32;
        fn GetVolumeInformationW(
            root: *const u16,
            volume_name: *mut u16,
            name_len: u32,
            serial: *mut u32,
            component_len: *mut u32,
            flags: *mut u32,
            fs_name: *mut u16,
            fs_len: u32,
        ) -> i32;
    }

    // Limit the crash-release guarantee to checked local fixed NTFS storage.
    // A remote drive letter must not accidentally be treated as local.
    let unsupported = || {
        std::io::Error::new(
            ErrorKind::Unsupported,
            "state locks require a local fixed NTFS volume on Windows",
        )
    };
    use std::path::{Component, Prefix};
    if !lock_dir.is_absolute()
        || !matches!(
            lock_dir.components().next(),
            Some(Component::Prefix(prefix))
                if matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_))
        )
    {
        return Err(unsupported());
    }
    let path: Vec<u16> = lock_dir.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut volume = vec![0u16; 32768];
    let mut fs_name = [0u16; 32];
    // SAFETY: all input strings are NUL-terminated; both output buffers have
    // exactly the provided length. Remaining optional outputs are null.
    unsafe {
        if GetVolumePathNameW(path.as_ptr(), volume.as_mut_ptr(), volume.len() as u32) == 0 {
            return Err(std::io::Error::last_os_error());
        }
        if GetDriveTypeW(volume.as_ptr()) != DRIVE_FIXED {
            return Err(unsupported());
        }
        if GetVolumeInformationW(
            volume.as_ptr(),
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            fs_name.as_mut_ptr(),
            fs_name.len() as u32,
        ) == 0
        {
            return Err(std::io::Error::last_os_error());
        }
    }
    if !fs_name.starts_with(&[b'N' as u16, b'T' as u16, b'F' as u16, b'S' as u16, 0]) {
        return Err(unsupported());
    }
    Ok(())
}

fn create_state_lock_file(path: &Path) -> std::io::Result<fs::File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const GENERIC_WRITE: u32 = 0x40000000;
        const DELETE: u32 = 0x00010000;
        const FILE_SHARE_READ: u32 = 1;
        const FILE_FLAG_DELETE_ON_CLOSE: u32 = 0x04000000;
        // Keep token inspection possible without sharing write/delete access.
        // Rust opens non-inheritable handles. create_new preserves exclusion
        // with an existing V1 sentinel (including an abandoned one).
        options
            .access_mode(GENERIC_WRITE | DELETE)
            .share_mode(FILE_SHARE_READ)
            .custom_flags(FILE_FLAG_DELETE_ON_CLOSE);
    }
    options.open(path)
}

impl StateLockGuard {
    pub(crate) fn acquire(lock_dir: &Path, err_prefix: &str) -> Result<Self, B3Error> {
        #[cfg(windows)]
        {
            require_local_state_lock_volume(lock_dir).map_err(|e| {
                fail(
                    format!("{err_prefix}: unsupported state lock storage: {e}"),
                    1,
                )
            })?;
            if find_reparse_in_path_hierarchy(lock_dir).is_some() {
                return Err(fail(
                    format!("{err_prefix}: unsafe state lock directory"),
                    1,
                ));
            }
        }
        let lock_path = lock_dir.join(".state.lock");
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let seq = LOCK_SEQ.fetch_add(1, Ordering::Relaxed);
        let token = format!("{}-{nanos}-{seq}", std::process::id());
        let lock_body = format!("{token}\n");

        for _ in 0..200 {
            match fs::symlink_metadata(&lock_path) {
                Ok(meta) if is_reparse_or_symlink_meta(&meta) => {
                    return Err(fail(
                        format!("{err_prefix}: state lock is a symlink/reparse point"),
                        1,
                    ));
                }
                #[cfg(windows)]
                Err(e) if e.kind() == ErrorKind::PermissionDenied => {
                    // Windows raises PermissionDenied transiently while an unlinked lock is DELETE_PENDING.
                    std::thread::sleep(Duration::from_millis(25));
                    continue;
                }
                Ok(_) => {}
                Err(e) if e.kind() == ErrorKind::NotFound => {}
                Err(e) => {
                    return Err(fail(
                        format!("{err_prefix}: failed to inspect state lock: {e}"),
                        1,
                    ));
                }
            }
            match create_state_lock_file(&lock_path) {
                Ok(mut f) => {
                    if let Err(e) = f.write_all(lock_body.as_bytes()) {
                        #[cfg(not(windows))]
                        let _ = fs::remove_file(&lock_path);
                        return Err(fail(
                            format!("{err_prefix}: failed writing state lock: {e}"),
                            1,
                        ));
                    }
                    return Ok(Self {
                        #[cfg(windows)]
                        _file: f,
                        #[cfg(not(windows))]
                        path: lock_path,
                        #[cfg(not(windows))]
                        token,
                    });
                }
                Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                    std::thread::sleep(Duration::from_millis(25));
                }
                #[cfg(windows)]
                Err(e) if e.kind() == ErrorKind::PermissionDenied => {
                    // Windows raises PermissionDenied transiently while an unlinked lock is DELETE_PENDING.
                    std::thread::sleep(Duration::from_millis(25));
                }
                Err(e) => {
                    return Err(fail(
                        format!("{err_prefix}: failed to acquire state lock: {e}"),
                        1,
                    ));
                }
            }
        }
        Err(fail(
            format!(
                "{err_prefix}: state lock held by another process at {}; wait for the active command to finish; unresolved legacy sentinels require a supported recovery procedure",
                lock_path.display()
            ),
            1,
        ))
    }
}

const MAX_RUN_SUFFIX: u32 = 10_000;

fn allocate_run_dir(runs_dir: &Path, base_id: &str) -> Result<(String, PathBuf), B3Error> {
    let mut suffix = 1u32;
    loop {
        if suffix > MAX_RUN_SUFFIX {
            return Err(fail(
                format!("NEW_RUN_FAIL: exhausted run suffix attempts for '{base_id}'"),
                1,
            ));
        }
        let cand = if suffix == 1 {
            base_id.to_string()
        } else {
            format!("{base_id}-{suffix}")
        };
        let dir = runs_dir.join(&cand);
        match fs::create_dir(&dir) {
            Ok(()) => return Ok((cand, dir)),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                suffix = suffix.checked_add(1).ok_or_else(|| {
                    fail(
                        format!("NEW_RUN_FAIL: exhausted run suffix attempts for '{base_id}'"),
                        1,
                    )
                })?;
            }
            Err(e) => {
                return Err(fail(
                    format!("NEW_RUN_FAIL: failed to create run directory: {e}"),
                    1,
                ));
            }
        }
    }
}

fn valid_timestamp(ts: &str) -> bool {
    let b = ts.as_bytes();
    b.len() == 13
        && b[..8].iter().all(|c| c.is_ascii_digit())
        && b[8] == b'-'
        && b[9..13].iter().all(|c| c.is_ascii_digit())
}

fn current_local_timestamp() -> Result<String, B3Error> {
    #[cfg(windows)]
    {
        #[repr(C)]
        struct SystemTime {
            year: u16,
            month: u16,
            day_of_week: u16,
            day: u16,
            hour: u16,
            minute: u16,
            second: u16,
            milliseconds: u16,
        }
        extern "system" {
            fn GetLocalTime(lp_system_time: *mut SystemTime);
        }
        let mut st = SystemTime {
            year: 0,
            month: 0,
            day_of_week: 0,
            day: 0,
            hour: 0,
            minute: 0,
            second: 0,
            milliseconds: 0,
        };
        // SAFETY: `GetLocalTime` writes a valid `SYSTEMTIME` struct provided by caller.
        unsafe {
            GetLocalTime(&mut st);
        }
        Ok(format!(
            "{:04}{:02}{:02}-{:02}{:02}",
            st.year, st.month, st.day, st.hour, st.minute
        ))
    }

    #[cfg(unix)]
    {
        #[repr(C)]
        struct Tm {
            tm_sec: core::ffi::c_int,
            tm_min: core::ffi::c_int,
            tm_hour: core::ffi::c_int,
            tm_mday: core::ffi::c_int,
            tm_mon: core::ffi::c_int,
            tm_year: core::ffi::c_int,
            tm_wday: core::ffi::c_int,
            tm_yday: core::ffi::c_int,
            tm_isdst: core::ffi::c_int,
            tm_gmtoff: core::ffi::c_long,
            tm_zone: *const core::ffi::c_char,
        }
        extern "C" {
            fn time(tloc: *mut core::ffi::c_long) -> core::ffi::c_long;
            fn localtime_r(timep: *const core::ffi::c_long, result: *mut Tm) -> *mut Tm;
        }
        let mut now: core::ffi::c_long = 0;
        // SAFETY: `now` is a valid aligned stack slot for `time`.
        let t = unsafe { time(&mut now) };
        if t == -1 {
            return Err(fail("NEW_RUN_FAIL: unable to read clock", 1));
        }
        let mut tm = Tm {
            tm_sec: 0,
            tm_min: 0,
            tm_hour: 0,
            tm_mday: 0,
            tm_mon: 0,
            tm_year: 0,
            tm_wday: 0,
            tm_yday: 0,
            tm_isdst: 0,
            tm_gmtoff: 0,
            tm_zone: core::ptr::null(),
        };
        // SAFETY: `now` and `tm` are valid pointers for `localtime_r`.
        let ptr = unsafe { localtime_r(&now, &mut tm) };
        if ptr.is_null() {
            return Err(fail("NEW_RUN_FAIL: unable to format local timestamp", 1));
        }
        let ts = format!(
            "{:04}{:02}{:02}-{:02}{:02}",
            tm.tm_year + 1900,
            tm.tm_mon + 1,
            tm.tm_mday,
            tm.tm_hour,
            tm.tm_min
        );
        if !valid_timestamp(&ts) {
            return Err(fail("NEW_RUN_FAIL: unable to format local timestamp", 1));
        }
        Ok(ts)
    }

    #[cfg(not(any(windows, unix)))]
    {
        Err(fail(
            "NEW_RUN_FAIL: unsupported target platform for local timestamp",
            1,
        ))
    }
}

/// Release records are append-only through native lifecycle transitions. Bind a
/// newly published epoch to that history, so a former token cannot recur on
/// re-adoption even if a later process/clock nonce were repeated.
fn lifecycle_origin(run_dir: &Path) -> Result<Option<&'static str>, B3Error> {
    if !is_lifecycle_managed(run_dir)? {
        return Ok(None);
    }
    let raw = read_nonlink_file_checked(
        &run_dir.join(".worktree-lifecycle/.origin"),
        "managed origin",
        "STATE_OWNERSHIP",
    )?;
    match raw.as_str() {
        "allocated\n" => Ok(Some("allocated")),
        v if v == "legacy\n"
            || v.strip_prefix("legacy-pending:")
                .and_then(|s| s.strip_suffix('\n'))
                .is_some_and(is_hex64_lower) =>
        {
            match fs::symlink_metadata(run_dir.join(ALLOCATION_FILE)) {
                Err(e) if e.kind() == ErrorKind::NotFound => Ok(Some("legacy")),
                _ => Err(fail(
                    "STATE_OWNERSHIP: legacy origin has unexpected allocation anchor",
                    1,
                )),
            }
        }
        _ => Err(fail("STATE_OWNERSHIP: malformed managed origin", 1)),
    }
}

/// Genuine old-format transitions retain the exact pre-publication token so
/// an interrupted first release can finish but damaged modern epochs cannot.
fn legacy_pending_token(run_dir: &Path) -> Result<Option<String>, B3Error> {
    if lifecycle_origin(run_dir)? != Some("legacy") {
        return Ok(None);
    }
    let raw = read_nonlink_file_checked(
        &run_dir.join(".worktree-lifecycle/.origin"),
        "managed origin",
        "STATE_OWNERSHIP",
    )?;
    Ok(raw
        .strip_prefix("legacy-pending:")
        .and_then(|s| s.strip_suffix('\n'))
        .map(str::to_string))
}
fn lifecycle_history_digest(run_dir: &Path, run_id: &str) -> Result<String, B3Error> {
    let Some(origin) = lifecycle_origin(run_dir)? else {
        return Ok("unmanaged-legacy".into());
    };
    let dir = run_dir.join(".worktree-lifecycle");
    let namespace = run_dir
        .parent()
        .and_then(Path::parent)
        .and_then(Path::file_name)
        .and_then(|n| n.to_str())
        .ok_or_else(|| fail("STATE_OWNERSHIP: missing lifecycle namespace", 1))?;
    if origin == "allocated" {
        read_allocation_dir(run_dir, namespace, run_id)?;
    }
    let entries = fs::read_dir(&dir)
        .map_err(|e| fail(format!("STATE_OWNERSHIP: lifecycle history: {e}"), 1))?;
    let mut tokens = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| fail(format!("STATE_OWNERSHIP: lifecycle entry: {e}"), 1))?;
        let name = entry.file_name();
        if name.to_str() == Some(".origin") {
            continue;
        }
        let suffix = name
            .to_str()
            .and_then(|n| n.strip_prefix("release-"))
            .ok_or_else(|| fail("STATE_OWNERSHIP: malformed lifecycle history entry", 1))?;
        if let Some((token, temp)) = suffix.split_once(".tmp.") {
            // Interrupted atomic staging is non-proof and never contributes an epoch.
            let meta = fs::symlink_metadata(entry.path()).map_err(|e| {
                fail(
                    format!("STATE_OWNERSHIP: interrupted release staging: {e}"),
                    1,
                )
            })?;
            if !is_hex64_lower(token)
                || temp.is_empty()
                || !meta.is_file()
                || is_reparse_or_symlink_meta(&meta)
            {
                return Err(fail("STATE_OWNERSHIP: unsafe release staging", 1));
            }
            continue;
        }
        if !is_hex64_lower(suffix) {
            return Err(fail("STATE_OWNERSHIP: malformed release token", 1));
        }
        read_release_record(&entry.path(), namespace, run_id, suffix, None)?;
        tokens.push(suffix.to_string());
    }
    if let Some(pending) = legacy_pending_token(run_dir)? {
        if tokens.iter().any(|token| token != &pending) {
            return Err(fail(
                "STATE_OWNERSHIP: conflicting legacy pending history",
                2,
            ));
        }
    }
    tokens.sort();
    Ok(sha256_bytes_hex(tokens.join("\n").as_bytes()))
}
/// The prepared record freezes authority until the matching explicit
/// lifecycle transition commits. A historical corrupt record is likewise
/// never a basis for an owner/worker mutation.
pub(crate) fn validate_managed_owner_epoch(
    run_dir: &Path,
    run_id: &str,
    token: &str,
) -> Result<(), B3Error> {
    if !is_lifecycle_managed(run_dir)? {
        return Ok(());
    }
    lifecycle_history_digest(run_dir, run_id)?;
    let prepared = run_dir
        .join(".worktree-lifecycle")
        .join(format!("release-{token}"));
    match fs::symlink_metadata(&prepared) {
        Ok(_) => {
            return Err(fail(
                "STATE_OWNERSHIP: prepared release must finish explicitly; owner mutation blocked",
                2,
            ))
        }
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => {
            return Err(fail(
                format!("STATE_OWNERSHIP: cannot inspect prepared release: {e}"),
                1,
            ))
        }
    }
    if lifecycle_origin(run_dir)? == Some("allocated") {
        let ns = run_dir
            .parent()
            .and_then(Path::parent)
            .and_then(Path::file_name)
            .and_then(|n| n.to_str())
            .ok_or_else(|| fail("STATE_OWNERSHIP: managed namespace missing", 1))?;
        let raw = read_nonlink_file_checked(
            &run_dir.join("progress.md"),
            "managed progress",
            "STATE_OWNERSHIP",
        )?;
        let p = parse_progress_markdown(&raw, ns == "research-ship");
        if !p.malformed_reasons.is_empty() {
            return Err(fail("STATE_OWNERSHIP: malformed managed progress", 1));
        }
        validate_managed_allocation_progress(run_dir, &p)?;
    }
    Ok(())
}

fn write_current_pointer(layout: &RunLayout, wt_root: &Path, run_id: &str) -> Result<(), B3Error> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| fail("STATE_OWNERSHIP: clock unavailable", 1))?
        .as_nanos();
    let history = lifecycle_history_digest(&layout.runs_dir.join(run_id), run_id)?;
    let generation = sha256_bytes_hex(
        format!(
            "{nanos}:{}:{}:{run_id}:{history}",
            std::process::id(),
            LOCK_SEQ.fetch_add(1, Ordering::Relaxed)
        )
        .as_bytes(),
    );
    write_current_pointer_generation(layout, wt_root, run_id, &generation)
}

fn write_current_pointer_generation(
    layout: &RunLayout,
    wt_root: &Path,
    run_id: &str,
    generation: &str,
) -> Result<(), B3Error> {
    if !is_hex64_lower(generation) {
        return Err(fail("STATE_OWNERSHIP: invalid ownership generation", 1));
    }
    let target = layout.runs_dir.join(run_id);
    if legacy_pending_token(&target)?.is_some() {
        // Seal old-format compatibility before a modern epoch is issued.
        // An interrupted publication can retry, but the old token cannot recur.
        write_atomic_lf(&target.join(".worktree-lifecycle/.origin"), "legacy\n")?;
    }
    let content = format!(
        "{run_id}\nworktree_root={}\ngeneration={generation}\n",
        exact_worker_root_path(&wt_root.to_string_lossy())
    );
    write_atomic_lf(&layout.current_file, &content)
}

// `read_run_status`, `is_terminal_run_status`, and `is_run_completed_idle` live in `paths.rs`.

fn list_non_link_dir_names_desc(dir: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names = Vec::new();
    for entry in entries.flatten() {
        let p = entry.path();
        if let Ok(meta) = fs::symlink_metadata(&p) {
            if !is_reparse_or_symlink_meta(&meta) && meta.is_dir() {
                if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                    names.push(name.to_string());
                }
            }
        }
    }
    sort_ordinal(names, true)
}

const PTR_RECOVERY_HINT: &str = "inspect runs with 'b3 guard list-runs' or 'b3 guard run-check'";
pub(crate) const ACTIVE_DISPATCH_HINT: &str = "inspect active dispatches with 'b3 guard run-check'; only after the host confirms the worker has actually terminated, record its exit with 'b3 guard run-dispatch --action exit --task-id <task-id> --agent-id <agent-id> --host-confirmed'";

fn ensure_previous_current_replaceable(
    layout: &RunLayout,
    wt_root: &Path,
    target_run_id: Option<&str>,
    allow_managed_transition: bool,
    err_prefix: &str,
) -> Result<(), B3Error> {
    match fs::symlink_metadata(&layout.current_file) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
        Err(e) => {
            return Err(fail(
                format!("{err_prefix}: cannot inspect current pointer: {e}"),
                1,
            ));
        }
        Ok(m) if is_reparse_or_symlink_meta(&m) || !m.is_file() => {
            return Err(fail(
                format!(
                    "{err_prefix}: unsafe current pointer '{}'; {PTR_RECOVERY_HINT}",
                    layout.current_file.display()
                ),
                1,
            ));
        }
        Ok(_) => {}
    }
    let Some((prev_id, ptr_wt)) =
        read_current_pointer(&layout.current_file).filter(|(id, _)| valid_run_id(id))
    else {
        return Err(fail(
            format!(
                "{err_prefix}: corrupt or unreadable current pointer '{}'; {PTR_RECOVERY_HINT}",
                layout.current_file.display()
            ),
            1,
        ));
    };
    let belongs_to_wt = ptr_wt
        .as_deref()
        .map_or(true, |recorded| pointer_wt_matches(recorded, wt_root));
    if !belongs_to_wt {
        if let Some(ref recorded) = ptr_wt {
            if !is_worktree_missing(recorded) {
                return Err(fail(
                    format!(
                        "{err_prefix}: current pointer '{}' belongs to another live worktree '{recorded}' (run '{prev_id}')",
                        layout.current_file.display()
                    ),
                    1,
                ));
            }
        }
    }
    if belongs_to_wt
        && target_run_id.is_some_and(|tid| crate::guard::paths::run_id_eq(tid, &prev_id))
    {
        return Ok(());
    }
    let prev_dir = layout.runs_dir.join(&prev_id);
    match fs::symlink_metadata(&prev_dir) {
        Ok(m) if m.is_dir() && !is_reparse_or_symlink_meta(&m) => {}
        _ => {
            return Err(fail(
                format!(
                    "{err_prefix}: current pointer references missing or unsafe run directory '{prev_id}' (pointer: {}, run: {}); {PTR_RECOVERY_HINT}",
                    layout.current_file.display(),
                    prev_dir.display()
                ),
                1,
            ));
        }
    }
    if is_lifecycle_managed(&prev_dir)? && !allow_managed_transition {
        return Err(fail(format!("{err_prefix}: managed current run '{prev_id}' must be released or reused explicitly"), 2));
    }
    if !super::verify::active_verification_claims(&prev_dir)?.is_empty() {
        return Err(fail(
            format!("{err_prefix}: cannot replace current run '{prev_id}' while verification claims are running or abandoned; inspect run-check and recover explicitly"),
            1,
        ));
    }
    let prev_dispatches = load_dispatch_records(&prev_dir)?;
    let active: Vec<String> = prev_dispatches
        .iter()
        .filter(|d| d.state.is_active())
        .map(|d| format!("{}:{}", d.task_id, d.agent_id))
        .collect();
    if !active.is_empty() {
        return Err(fail(
            format!(
                "{err_prefix}: cannot replace current run '{prev_id}' while active dispatch(es) remain ({}) (run: {}); {ACTIVE_DISPATCH_HINT}",
                active.join(", "),
                prev_dir.display()
            ),
            1,
        ));
    }
    let is_research = layout.ns_dir.file_name().and_then(|n| n.to_str()) == Some("research-ship");
    let wt_norm = exact_worker_root_path(&wt_root.to_string_lossy());
    let owner_hint = if !belongs_to_wt {
        ptr_wt.as_deref()
    } else {
        Some(wt_norm.as_str())
    };
    let state = collect_run_reservation_state_with_dispatches(
        &prev_dir,
        is_research,
        &prev_dispatches,
        owner_hint,
        err_prefix,
    )?;
    if state.has_active_or_unreconciled_work {
        let detail = if !state.effective_records.is_empty() {
            state
                .effective_records
                .iter()
                .map(|r| format!("{}:{}", r.task_id, r.agent_id))
                .collect::<Vec<_>>()
                .join(", ")
        } else if let Some(ref err) = state.recovery_err {
            err.message.clone()
        } else {
            "unreconciled active ownership".to_string()
        };
        return Err(fail(
            format!(
                "{err_prefix}: cannot replace current run '{prev_id}' while unreconciled active ownership remains ({detail}) (run: {}); {ACTIVE_DISPATCH_HINT}",
                prev_dir.display()
            ),
            1,
        ));
    }
    Ok(())
}

pub(crate) fn acquire_repo_and_ns_locks(
    ns_dir: &Path,
    err_prefix: &str,
) -> Result<(StateLockGuard, StateLockGuard), B3Error> {
    let state_root = ns_dir.parent().ok_or_else(|| {
        fail(
            format!("{err_prefix}: invalid state namespace directory"),
            1,
        )
    })?;
    if is_reparse_or_symlink(state_root) || is_reparse_or_symlink(ns_dir) {
        return Err(fail(
            format!("{err_prefix}: unsafe state namespace directory"),
            1,
        ));
    }
    fs::create_dir_all(state_root).map_err(|e| {
        fail(
            format!("{err_prefix}: failed to create state root directory: {e}"),
            1,
        )
    })?;
    if is_reparse_or_symlink(state_root) {
        return Err(fail(
            format!("{err_prefix}: unsafe state root directory"),
            1,
        ));
    }
    let repo_lock = StateLockGuard::acquire(state_root, err_prefix)?;
    fs::create_dir_all(ns_dir).map_err(|e| {
        fail(
            format!("{err_prefix}: failed to create state namespace directory: {e}"),
            1,
        )
    })?;
    if is_reparse_or_symlink(ns_dir) {
        return Err(fail(
            format!("{err_prefix}: unsafe state namespace directory"),
            1,
        ));
    }
    let ns_lock = StateLockGuard::acquire(ns_dir, err_prefix)?;
    Ok((repo_lock, ns_lock))
}

// Claimed run ownership is authoritative only when the explicit owner root is
// safe and agrees with the native pointer key. Keep legacy no-claim behavior
// separate; uncertain metadata cannot establish disjointness for a claim.
fn claim_owner_identity_matches(pointer_key: &str, root: Option<&str>) -> bool {
    root.is_some_and(|root| {
        is_safe_abs_worker_root(root) && worktree_key_for_wt(Path::new(root)) == pointer_key
    })
}

fn collect_live_owner_map_for_ns(
    other_cur_dir: &Path,
    other_runs_dir: &Path,
    is_research: bool,
    err_prefix: &str,
) -> Result<HashMap<String, String>, B3Error> {
    let mut live_owner_by_run: HashMap<String, String> = HashMap::new();
    match fs::symlink_metadata(other_cur_dir) {
        Ok(cm) => {
            if is_reparse_or_symlink_meta(&cm) || !cm.is_dir() {
                return Err(fail(
                    format!("{err_prefix}: unsafe current pointers directory"),
                    1,
                ));
            }
            let entries = fs::read_dir(other_cur_dir).map_err(|e| {
                fail(
                    format!("{err_prefix}: failed reading current pointers: {e}"),
                    1,
                )
            })?;
            for entry_res in entries {
                let entry = entry_res.map_err(|e| {
                    fail(
                        format!("{err_prefix}: failed reading pointer entry: {e}"),
                        1,
                    )
                })?;
                let p = entry.path();
                let Some(fname) = p.file_name().and_then(|n| n.to_str()) else {
                    return Err(fail(
                        format!("{err_prefix}: invalid filename in current directory"),
                        1,
                    ));
                };
                if is_ignored_pointer_filename(fname) {
                    continue;
                }
                let pm = match fs::symlink_metadata(&p) {
                    Ok(m) => m,
                    Err(e) if e.kind() == ErrorKind::NotFound => continue,
                    Err(e) => {
                        return Err(fail(
                            format!(
                                "{err_prefix}: failed inspecting current pointer '{fname}': {e}"
                            ),
                            1,
                        ));
                    }
                };
                if is_reparse_or_symlink_meta(&pm) || !pm.is_file() {
                    return Err(fail(
                        format!("{err_prefix}: unsafe current pointer '{fname}'"),
                        1,
                    ));
                }
                let Some((ptr_rid, ptr_wt_opt)) = read_current_pointer(&p) else {
                    if !p.exists() {
                        continue;
                    }
                    return Err(fail(
                        format!("{err_prefix}: unreadable or empty current pointer '{fname}'"),
                        1,
                    ));
                };
                if !valid_run_id(&ptr_rid) {
                    return Err(fail(
                        format!("{err_prefix}: corrupt current pointer '{fname}' -> '{ptr_rid}'"),
                        1,
                    ));
                }
                if !claim_owner_identity_matches(fname, ptr_wt_opt.as_deref()) {
                    let run_dir = other_runs_dir.join(&ptr_rid);
                    // An absent run cannot hold a claim. Every other uncertain
                    // claim observation fails closed through the shared reader.
                    let run_absent = matches!(
                        fs::symlink_metadata(&run_dir),
                        Err(e) if e.kind() == ErrorKind::NotFound
                    );
                    if !run_absent
                        && !super::verify::active_verification_claims(&run_dir)?.is_empty()
                    {
                        return Err(fail(
                            format!("{err_prefix}: uncertain current owner identity for run '{ptr_rid}' with verification claims; retain ownership and recover explicitly"),
                            1,
                        ));
                    }
                }
                if let Some(ptr_wt) = ptr_wt_opt {
                    let missing = is_worktree_missing(&ptr_wt);
                    if !missing
                        || run_requires_owner_retention(
                            &other_runs_dir.join(&ptr_rid),
                            is_research,
                            Some(&ptr_wt),
                        )
                    {
                        let key = crate::guard::paths::run_id_key(&ptr_rid);
                        if let Some(previous_root) = live_owner_by_run.get(&key) {
                            if !paths_equal_fs(
                                &exact_worker_root_path(previous_root),
                                &exact_worker_root_path(&ptr_wt),
                                cfg!(any(windows, target_os = "macos")),
                            ) && !super::verify::active_verification_claims(
                                &other_runs_dir.join(&ptr_rid),
                            )?
                            .is_empty()
                            {
                                return Err(fail(
                                    format!("{err_prefix}: ambiguous current owners for run '{ptr_rid}' with verification claims; retain both pointers and recover explicitly"),
                                    1,
                                ));
                            }
                        }
                        live_owner_by_run.insert(key, ptr_wt);
                    }
                }
            }
        }
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => {
            return Err(fail(
                format!("{err_prefix}: failed inspecting current pointers directory: {e}"),
                1,
            ));
        }
    }
    Ok(live_owner_by_run)
}

fn verification_claim_conflicts(
    run_dir: &Path,
    worktree: &str,
    case_insensitive: bool,
) -> Result<bool, B3Error> {
    Ok(super::verify::active_verification_roots(run_dir)?
        .iter()
        .any(|root| {
            // Legacy reservations did not authenticate the worktree. Do not
            // infer independence from a stale progress or current pointer.
            root.as_ref().map_or(true, |root| {
                paths_equal_fs(root, worktree, case_insensitive)
                    || test_worktree_root_overlap(worktree, root, case_insensitive)
            })
        }))
}

pub(crate) fn ensure_worktree_not_reserved_by_active_dispatch(
    state_root: &Path,
    wt_root: &Path,
    self_ns_and_run: Option<(&str, &str)>,
    allow_self_isolated_dispatch: bool,
    include_progress_fallback: bool,
    err_prefix: &str,
) -> Result<(), B3Error> {
    let wt_canon = exact_worker_root_path(&wt_root.to_string_lossy());
    let case_insensitive = test_repo_case_insensitive(wt_root);
    for other_ns in ["ship", "research-ship"] {
        let other_ns_dir = state_root.join(other_ns);
        match fs::symlink_metadata(&other_ns_dir) {
            Ok(m) => {
                if is_reparse_or_symlink_meta(&m) || !m.is_dir() {
                    return Err(fail(
                        format!("{err_prefix}: unsafe state namespace directory '{other_ns}'"),
                        1,
                    ));
                }
            }
            Err(e) if e.kind() == ErrorKind::NotFound => continue,
            Err(e) => {
                return Err(fail(
                    format!("{err_prefix}: failed inspecting namespace '{other_ns}': {e}"),
                    1,
                ));
            }
        }
        let other_runs_dir = other_ns_dir.join("runs");
        let live_owner_by_run = collect_live_owner_map_for_ns(
            &other_ns_dir.join("current"),
            &other_runs_dir,
            other_ns == "research-ship",
            err_prefix,
        )?;
        match fs::symlink_metadata(&other_runs_dir) {
            Ok(m) => {
                if is_reparse_or_symlink_meta(&m) || !m.is_dir() {
                    return Err(fail(format!("{err_prefix}: unsafe runs directory"), 1));
                }
                let entries = fs::read_dir(&other_runs_dir).map_err(|e| {
                    fail(
                        format!("{err_prefix}: failed reading runs directory: {e}"),
                        1,
                    )
                })?;
                for entry_res in entries {
                    let entry = entry_res.map_err(|e| {
                        fail(format!("{err_prefix}: failed reading run entry: {e}"), 1)
                    })?;
                    let other_path = entry.path();
                    let Some(other_rid) = other_path.file_name().and_then(|n| n.to_str()) else {
                        continue;
                    };
                    if !valid_run_id(other_rid) {
                        continue;
                    }
                    let is_self_run = self_ns_and_run.is_some_and(|(sns, srid)| {
                        other_ns.eq_ignore_ascii_case(sns)
                            && crate::guard::paths::run_id_eq(other_rid, srid)
                    });
                    let meta = match fs::symlink_metadata(&other_path) {
                        Ok(m) => m,
                        Err(e) if e.kind() == ErrorKind::NotFound => continue,
                        Err(e) => {
                            return Err(fail(
                                format!("{err_prefix}: failed inspecting run '{other_rid}': {e}"),
                                1,
                            ));
                        }
                    };
                    if is_reparse_or_symlink_meta(&meta) || !meta.is_dir() {
                        return Err(fail(
                            format!("{err_prefix}: unsafe sibling run directory '{other_rid}'"),
                            1,
                        ));
                    }
                    let owner_hint = live_owner_by_run
                        .get(&crate::guard::paths::run_id_key(other_rid))
                        .map(String::as_str);
                    // Bind active verification to the actual execution worktree,
                    // not a possibly historical progress root or parent pointer.
                    if !is_self_run
                        && verification_claim_conflicts(&other_path, &wt_canon, case_insensitive)?
                    {
                        return Err(fail(
                            format!("{err_prefix}: worktree admission blocked by running or abandoned verification claims in run '{other_rid}' ({other_ns}); inspect run-check and recover explicitly"),
                            1,
                        ));
                    }
                    // Lifecycle adoption/replacement must conservatively account
                    // for unresolved progress. Verification has an independently
                    // validated write lease; check actual active native dispatch
                    // reservations here without treating legacy progress guesses as
                    // additional writer grants or revocations.
                    let records = if include_progress_fallback {
                        collect_run_reservation_state(
                            &other_path,
                            other_ns == "research-ship",
                            owner_hint,
                            err_prefix,
                        )?
                        .effective_records
                    } else {
                        load_dispatch_records(&other_path)?
                            .iter()
                            .filter(|r| r.state.is_active())
                            .map(EffectiveDispatchClaim::from_dispatch)
                            .collect()
                    };
                    for active in records.iter().filter(|r| {
                        r.mode != "SHARED_READ_ONLY"
                            && (!is_self_run
                                || (!allow_self_isolated_dispatch && r.mode == "ISOLATED_WRITES"))
                    }) {
                        let active_wr = exact_worker_root_path(&active.worker_root);
                        if !active_wr.is_empty()
                            && (paths_equal_fs(&active_wr, &wt_canon, case_insensitive)
                                || test_worktree_root_overlap(
                                    &wt_canon,
                                    &active_wr,
                                    case_insensitive,
                                ))
                        {
                            let kind = if active.from_dispatch_file {
                                "actively reserved by dispatch"
                            } else {
                                "reserved by unresolved progress state"
                            };
                            return Err(fail(
                                format!(
                                    "{err_prefix}: worktree '{wt_canon}' is {kind} ({}/{}) in run '{other_rid}' ({other_ns})",
                                    active.task_id, active.agent_id
                                ),
                                1,
                            ));
                        }
                    }
                }
            }
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => {
                return Err(fail(
                    format!("{err_prefix}: failed inspecting runs directory: {e}"),
                    1,
                ));
            }
        }
    }
    Ok(())
}

/// Creates a new run directory under `~/.b3/state/<repo-key>/<namespace>/runs/<id>`
/// (or `$B3_STATE_DIR`) and updates the worktree's `current/<wt-key>` pointer.
pub fn new_run(
    repo_root_raw: &str,
    slug: &str,
    timestamp: &str,
    namespace: &str,
) -> Result<String, B3Error> {
    crate::guard::paths::ensure_parent_mutation_allowed("STATE_OWNERSHIP")?;
    if slug.trim().is_empty() {
        return Err(fail("NEW_RUN_FAIL: missing --slug", 1));
    }
    let clean_slug = sanitized_slug(slug);
    if clean_slug.is_empty() {
        return Err(fail("NEW_RUN_FAIL: slug has no alphanumeric characters", 1));
    }

    let ts = if timestamp.is_empty() {
        current_local_timestamp()?
    } else {
        timestamp.trim().to_string()
    };
    if !valid_timestamp(&ts) {
        return Err(fail(
            format!("NEW_RUN_FAIL: invalid timestamp '{ts}' (expected YYYYMMDD-HHMM)"),
            1,
        ));
    }

    let root = normalize_repo_root(repo_root_raw)?;
    let wt_root = checked_wt_root(&root)?;
    let layout = RunLayout::resolve_wt(&wt_root, namespace, "NEW_RUN_FAIL")?;
    let base_id = format!("{ts}-{clean_slug}");

    let (_repo_lock, _lock) = acquire_repo_and_ns_locks(&layout.ns_dir, "NEW_RUN_FAIL")?;
    ensure_previous_current_replaceable(&layout, &wt_root, None, false, "NEW_RUN_FAIL")?;
    ensure_other_namespace_no_managed_current(&layout, &wt_root)?;
    if let Some(state_root) = layout.ns_dir.parent() {
        ensure_worktree_not_reserved_by_active_dispatch(
            state_root,
            &wt_root,
            None,
            false,
            true,
            "NEW_RUN_FAIL",
        )?;
    }

    fs::create_dir_all(&layout.runs_dir).map_err(|e| {
        fail(
            format!("NEW_RUN_FAIL: failed to create runs directory: {e}"),
            1,
        )
    })?;
    fs::create_dir_all(&layout.current_dir).map_err(|e| {
        fail(
            format!("NEW_RUN_FAIL: failed to create current directory: {e}"),
            1,
        )
    })?;

    let (candidate, run_dir) = allocate_run_dir(&layout.runs_dir, &base_id)?;
    if let Err(e) = write_run_schema_v2(&run_dir) {
        let _ = remove_dir_tree_safely(&run_dir);
        return Err(e);
    }
    if let Err(e) = write_current_pointer(&layout, &wt_root, &candidate) {
        let _ = remove_dir_tree_safely(&run_dir);
        return Err(e);
    }
    Ok(candidate)
}

fn validate_adopt_run(
    layout: &RunLayout,
    wt_root: &Path,
    target: &Path,
    run_id: &str,
) -> Result<(bool, Vec<PathBuf>), B3Error> {
    crate::guard::paths::ensure_parent_mutation_allowed("STATE_OWNERSHIP")?;
    ensure_previous_current_replaceable(layout, wt_root, Some(run_id), false, "RESOLVE_FAIL")?;
    let cur_ns = layout
        .ns_dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("ship");
    if let Some(state_root) = layout.ns_dir.parent() {
        ensure_worktree_not_reserved_by_active_dispatch(
            state_root,
            wt_root,
            Some((cur_ns, run_id)),
            false,
            true,
            "RESOLVE_FAIL",
        )?;
    }
    if !target.is_dir() || is_reparse_or_symlink(target) {
        return Err(fail(format!("RESOLVE_FAIL: run not found '{run_id}'"), 1));
    }
    ensure_other_namespace_no_managed_current(layout, wt_root)?;
    let managed = is_lifecycle_managed(target)?;
    validate_saved_owner_branch(wt_root, target, cur_ns == "research-ship", managed)?;
    if managed {
        lifecycle_history_digest(target, run_id)?;
        if let Some(current) = inspect_lifecycle_pointer(layout, wt_root)? {
            if run_id_eq(&current.id, run_id) {
                validate_managed_owner_epoch(target, run_id, &current.token)?;
            }
            if run_id_eq(&current.id, run_id) && current.generation.is_none() {
                return Err(fail(
                    "RESOLVE_FAIL: malformed managed current generation; finish explicit release",
                    2,
                ));
            }
        }
        let (live, _, _) = lifecycle_live_identity(wt_root)?;
        let pointer = LifecyclePointer {
            id: run_id.to_string(),
            token: String::new(),
            explicit_root: true,
            generation: None,
        };
        let p = validate_lifecycle_checkpoint(
            layout,
            wt_root,
            &live,
            &pointer,
            cur_ns == "research-ship",
        )?;
        let ancestor = run_git(
            wt_root,
            &["merge-base", "--is-ancestor", &p.run_base_sha, &live.head],
            &[] as &[(&str, &str)],
            None,
        )?;
        if ancestor.exit_code != 0 {
            return Err(fail(
                "RESOLVE_FAIL: managed run base is not an ancestor of live HEAD",
                2,
            ));
        }
    }
    let has_verification_claims = !super::verify::active_verification_claims(target)?.is_empty();
    // A legacy pointer without its recorded root cannot prove the owner
    // of a retained claim. Only the explicit existing owner may no-op adopt.
    let same_current_owner =
        read_current_pointer(&layout.current_file).is_some_and(|(id, recorded_root)| {
            crate::guard::paths::run_id_eq(&id, run_id)
                && recorded_root.is_some_and(|root| {
                    layout
                        .current_file
                        .file_name()
                        .and_then(|name| name.to_str())
                        .is_some_and(|key| claim_owner_identity_matches(key, Some(&root)))
                        && pointer_wt_matches(&root, wt_root)
                })
        });
    if has_verification_claims && !same_current_owner {
        return Err(fail(
            format!("RESOLVE_FAIL: cannot adopt run '{run_id}' while verification claims are running or abandoned; retain owner and recover explicitly"),
            1,
        ));
    }
    let own_key = worktree_key_for_wt(wt_root);
    let scan = scan_current_pointers(&layout.current_dir, &own_key, wt_root, "RESOLVE_FAIL")?;
    let rid_key = crate::guard::paths::run_id_key(run_id);
    if scan.live_peer_ids.contains(&rid_key) {
        return Err(fail(
            format!("RESOLVE_FAIL: run '{run_id}' is active in another live worktree"),
            1,
        ));
    }
    let mut stale_pointers = Vec::new();
    for stale in scan
        .stale
        .iter()
        .filter(|s| crate::guard::paths::run_id_eq(&s.run_id, run_id))
    {
        if !is_worktree_missing(&stale.wt_root) {
            return Err(fail(
                format!("RESOLVE_FAIL: run '{run_id}' is active in another live worktree"),
                1,
            ));
        }
        if has_verification_claims {
            return Err(fail(
                format!("RESOLVE_FAIL: run '{run_id}' has verification claims; retain stale owner pointer"),
                1,
            ));
        }
        stale_pointers.push(stale.pointer_path.clone());
    }
    Ok((
        has_verification_claims && same_current_owner,
        stale_pointers,
    ))
}

fn adopt_run(
    layout: &RunLayout,
    wt_root: &Path,
    target: &Path,
    run_id: &str,
) -> Result<(), B3Error> {
    crate::guard::paths::ensure_parent_mutation_allowed("STATE_OWNERSHIP")?;
    let (_repo_lock, _lock) = acquire_repo_and_ns_locks(&layout.ns_dir, "RESOLVE_FAIL")?;
    let (same_claim_owner, stale_pointers) = validate_adopt_run(layout, wt_root, target, run_id)?;
    if same_claim_owner
        || (stale_pointers.is_empty()
            && read_current_pointer(&layout.current_file).is_some_and(|(id, root)| {
                run_id_eq(&id, run_id) && root.is_some_and(|r| pointer_wt_matches(&r, wt_root))
            }))
    {
        // Idempotent same-run resolution must not rewrite ownership epoch.
        return Ok(());
    }
    fs::create_dir_all(&layout.current_dir).map_err(|e| {
        fail(
            format!("RESOLVE_FAIL: failed to create current directory: {e}"),
            1,
        )
    })?;
    for pointer in stale_pointers {
        remove_stale_pointer_file(&pointer, "RESOLVE_FAIL")?;
    }
    write_current_pointer(layout, wt_root, run_id)
}

fn ensure_other_namespace_no_managed_current(layout: &RunLayout, wt: &Path) -> Result<(), B3Error> {
    let other_ns = if layout.ns_dir.file_name().and_then(|n| n.to_str()) == Some("research-ship") {
        "ship"
    } else {
        "research-ship"
    };
    let other = RunLayout::resolve_wt(wt, other_ns, "STATE_OWNERSHIP")?;
    if let Some(ptr) = inspect_lifecycle_pointer(&other, wt)? {
        if is_lifecycle_managed(&other.runs_dir.join(&ptr.id))? {
            return Err(fail(
                format!(
                    "STATE_OWNERSHIP: other namespace has managed current run '{}' ({other_ns})",
                    ptr.id
                ),
                2,
            ));
        }
    }
    Ok(())
}

pub struct WorktreeLifecycleOptions<'a> {
    pub repo_root: &'a str,
    pub namespace: &'a str,
    pub action: &'a str,
    pub run_id: &'a str,
    pub token: &'a str,
    pub head: &'a str,
    pub branch: &'a str,
    pub slug: &'a str,
    pub reason: &'a str,
}

struct LifecyclePointer {
    id: String,
    token: String,
    explicit_root: bool,
    generation: Option<String>,
}

fn inspect_lifecycle_pointer(
    layout: &RunLayout,
    wt: &Path,
) -> Result<Option<LifecyclePointer>, B3Error> {
    match fs::symlink_metadata(&layout.current_file) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Ok(m) if m.is_file() && !is_reparse_or_symlink_meta(&m) => {}
        _ => return Err(fail("WORKTREE_LIFECYCLE_FAIL: unsafe current pointer", 1)),
    }
    let p = read_current_pointer_fields(&layout.current_file)
        .ok_or_else(|| fail("WORKTREE_LIFECYCLE_FAIL: malformed current pointer", 1))?;
    if p.worktree_root
        .as_ref()
        .is_some_and(|r| !pointer_wt_matches(r, wt))
    {
        return Err(fail(
            "WORKTREE_LIFECYCLE_FAIL: pointer belongs to another worktree",
            2,
        ));
    }
    // A damaged managed pointer must not be reinterpreted as an old
    // run-only/root-only pointer by lifecycle status or transitions.
    if is_lifecycle_managed(&layout.runs_dir.join(&p.run_id))?
        && (p.generation.is_none() || p.worktree_root.is_none())
        && !(p.generation.is_none()
            && legacy_pending_token(&layout.runs_dir.join(&p.run_id))?.as_deref()
                == Some(p.token.as_str()))
    {
        return Err(fail(
            "WORKTREE_LIFECYCLE_FAIL: malformed managed current identity",
            2,
        ));
    }
    Ok(Some(LifecyclePointer {
        id: p.run_id,
        token: p.token,
        explicit_root: p.worktree_root.is_some(),
        generation: p.generation,
    }))
}
fn lifecycle_live_identity(wt: &Path) -> Result<(WorktreeIdentity, String, bool), B3Error> {
    let id = resolve_safe_worktree_identity(
        &wt.to_string_lossy(),
        "missing_worktree",
        "not_a_git_repo",
        true,
    )?;
    let out = run_git(
        wt,
        &["symbolic-ref", "--short", "-q", "HEAD"],
        &[] as &[(&str, &str)],
        None,
    )?;
    let branch = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if out.exit_code != 0 || branch.is_empty() {
        return Err(fail("WORKTREE_LIFECYCLE_FAIL: detached or invalid HEAD", 2));
    }
    if let Some(op) = crate::git::test_git_dir_mid_operation(&id.git_dir_path) {
        return Err(fail(
            format!("WORKTREE_LIFECYCLE_FAIL: git_mid_operation({op})"),
            2,
        ));
    }
    let dirty =
        !crate::git::collect_dirty_paths_z(wt, &id.head, &[], true, "WORKTREE_LIFECYCLE_FAIL")?
            .is_empty();
    Ok((id, branch, dirty))
}

fn validate_lifecycle_checkpoint(
    layout: &RunLayout,
    wt: &Path,
    live: &WorktreeIdentity,
    pointer: &LifecyclePointer,
    is_research: bool,
) -> Result<ParsedProgress, B3Error> {
    let dir = layout.runs_dir.join(&pointer.id);
    match fs::symlink_metadata(&dir) {
        Ok(m) if m.is_dir() && !is_reparse_or_symlink_meta(&m) => {}
        _ => {
            return Err(fail(
                "WORKTREE_LIFECYCLE_FAIL: missing/unsafe run directory",
                1,
            ))
        }
    }
    let raw = read_nonlink_file_checked(
        &dir.join("progress.md"),
        "progress.md",
        "WORKTREE_LIFECYCLE_FAIL",
    )?;
    let p = parse_progress_markdown(&raw, is_research);
    lifecycle_history_digest(&dir, &pointer.id)?;
    validate_managed_allocation_progress(&dir, &p)?;
    let ci = test_repo_case_insensitive(wt);
    if !is_safe_abs_worker_root(&p.product_root)
        || !is_safe_abs_worker_root(&p.repo_common_dir)
        || !is_safe_abs_worker_root(&p.b3_home)
    {
        return Err(fail(
            "WORKTREE_LIFECYCLE_FAIL: unsafe saved identity paths",
            2,
        ));
    }
    let root_matches = pointer_wt_matches(&p.product_root, wt);
    let same_repo = resolve_repo_name_and_common_key_for_wt(Path::new(&p.product_root))
        .ok()
        .zip(resolve_repo_name_and_common_key_for_wt(wt).ok())
        .is_some_and(|(a, b)| a.1 == b.1);
    let same_home = crate::fs::resolve_b3_home_for_repo(wt)
        .ok()
        .is_some_and(|home| {
            paths_equal_fs(
                &canonical_norm_path(&p.b3_home),
                &canonical_norm_path(&home.to_string_lossy()),
                ci,
            )
        });
    if !p.malformed_reasons.is_empty() {
        return Err(fail(
            format!(
                "WORKTREE_LIFECYCLE_FAIL: malformed saved progress ({})",
                p.malformed_reasons.join(",")
            ),
            2,
        ));
    }
    if p.run_id != pointer.id
        || p.branch.is_empty()
        || p.run_status.is_empty()
        || !is_hex40(&p.run_base_sha)
        || try_rev_parse_commit(wt, &p.run_base_sha)?.is_none()
        || !paths_equal_fs(
            &canonical_norm_path(&p.repo_common_dir),
            &canonical_norm_path(&live.common_dir),
            ci,
        )
        || !same_repo
        || !same_home
        || ((!pointer.explicit_root || (pointer.generation.is_none() && !pointer.token.is_empty()))
            && !root_matches)
    {
        return Err(fail(
            "WORKTREE_LIFECYCLE_FAIL: saved checkpoint identity missing or incompatible",
            2,
        ));
    }
    let plan_path = dir.join(if is_research {
        "research-plan.md"
    } else {
        "master-plan.md"
    });
    let plan_raw = read_nonlink_file_checked(&plan_path, "plan", "WORKTREE_LIFECYCLE_FAIL")?;
    let evidence_path = dir.join("evidence-index.md");
    let evidence = match fs::symlink_metadata(&evidence_path) {
        Ok(_) => Some(read_nonlink_file_checked(
            &evidence_path,
            "evidence-index",
            "WORKTREE_LIFECYCLE_FAIL",
        )?),
        Err(e) if e.kind() == ErrorKind::NotFound => None,
        Err(e) => {
            return Err(fail(
                format!("WORKTREE_LIFECYCLE_FAIL: evidence index: {e}"),
                1,
            ))
        }
    };
    let plan = parse_plan_markdown(&plan_raw, evidence.as_deref());
    if plan.plan_id != p.plan_id
        || plan.version != p.plan_version
        || (plan.kind == PlanKind::ResearchShip) != is_research
    {
        return Err(fail("WORKTREE_LIFECYCLE_FAIL: plan identity mismatch", 2));
    }
    validate_plan(&plan, &p.mode)?;
    Ok(p)
}

fn lifecycle_fields<'a>(
    raw: &'a str,
    expected: &[&str],
) -> Result<HashMap<&'a str, &'a str>, B3Error> {
    let mut result = HashMap::new();
    for line in raw.lines() {
        let (k, v) = line.split_once('=').ok_or_else(|| {
            fail(
                "WORKTREE_LIFECYCLE_FAIL: malformed lifecycle record line",
                1,
            )
        })?;
        if !expected.contains(&k)
            || v.is_empty()
            || has_control_chars(v)
            || result.insert(k, v).is_some()
        {
            return Err(fail(
                "WORKTREE_LIFECYCLE_FAIL: invalid lifecycle record field",
                1,
            ));
        }
    }
    if result.len() != expected.len() {
        return Err(fail(
            "WORKTREE_LIFECYCLE_FAIL: incomplete lifecycle record",
            1,
        ));
    }
    Ok(result)
}

const ALLOCATION_FILE: &str = ".worktree-allocation";
struct AllocationIdentity {
    branch: String,
    head: String,
    generation: String,
    token: String,
    root: String,
    common: String,
}

fn read_allocation_dir(dir: &Path, ns: &str, run_id: &str) -> Result<AllocationIdentity, B3Error> {
    if !valid_run_id(run_id)
        || !dir.is_dir()
        || is_reparse_or_symlink(dir)
        || lifecycle_origin(dir)? != Some("allocated")
    {
        return Err(fail(
            "WORKTREE_LIFECYCLE_FAIL: unsafe or non-allocated managed run",
            1,
        ));
    }
    let raw = read_nonlink_file_checked(
        &dir.join(ALLOCATION_FILE),
        "allocation record",
        "WORKTREE_LIFECYCLE_FAIL",
    )?;
    let f = lifecycle_fields(
        &raw,
        &[
            "schema",
            "namespace",
            "run_id",
            "worktree_root",
            "repo_common_dir",
            "branch",
            "base_head",
            "generation",
        ],
    )?;
    if f["schema"] != "b3-worktree-allocation-v1"
        || f["namespace"] != ns
        || f["run_id"] != run_id
        || !is_safe_abs_worker_root(f["worktree_root"])
        || !is_safe_abs_worker_root(f["repo_common_dir"])
        || !is_hex40(f["base_head"])
        || !is_hex64_lower(f["generation"])
    {
        return Err(fail(
            "WORKTREE_LIFECYCLE_FAIL: allocation identity corrupt",
            1,
        ));
    }
    Ok(AllocationIdentity {
        branch: f["branch"].into(),
        head: f["base_head"].into(),
        generation: f["generation"].into(),
        token: sha256_bytes_hex(raw.as_bytes()),
        root: f["worktree_root"].into(),
        common: f["repo_common_dir"].into(),
    })
}
fn read_allocation(layout: &RunLayout, run_id: &str) -> Result<AllocationIdentity, B3Error> {
    let ns = layout
        .ns_dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("");
    read_allocation_dir(&layout.runs_dir.join(run_id), ns, run_id)
}
pub(crate) fn validate_managed_allocation_progress(
    run_dir: &Path,
    p: &ParsedProgress,
) -> Result<(), B3Error> {
    if lifecycle_origin(run_dir)? != Some("allocated") {
        return Ok(());
    }
    let ns = run_dir
        .parent()
        .and_then(Path::parent)
        .and_then(Path::file_name)
        .and_then(|n| n.to_str())
        .ok_or_else(|| fail("STATE_OWNERSHIP: allocation namespace missing", 1))?;
    let id = run_dir
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| fail("STATE_OWNERSHIP: allocation run id missing", 1))?;
    let a = read_allocation_dir(run_dir, ns, id)?;
    if p.run_id != id
        || p.branch != a.branch
        || p.run_base_sha != a.head
        || !pointer_wt_matches(&p.product_root, Path::new(&a.root))
        || !paths_equal_fs(
            &canonical_norm_path(&p.repo_common_dir),
            &canonical_norm_path(&a.common),
            cfg!(any(windows, target_os = "macos")),
        )
    {
        return Err(fail(
            "STATE_OWNERSHIP: initialized checkpoint conflicts with immutable allocation anchor",
            2,
        ));
    }
    Ok(())
}
fn pristine_allocation(
    layout: &RunLayout,
    run_id: &str,
    prepared: Option<&str>,
) -> Result<AllocationIdentity, B3Error> {
    let a = read_allocation(layout, run_id)?;
    let dir = layout.runs_dir.join(run_id);
    let entries = fs::read_dir(&dir).map_err(|e| {
        fail(
            format!("WORKTREE_LIFECYCLE_FAIL: allocation entries: {e}"),
            1,
        )
    })?;
    for entry in entries {
        let entry = entry
            .map_err(|e| fail(format!("WORKTREE_LIFECYCLE_FAIL: allocation entry: {e}"), 1))?;
        let name = entry.file_name();
        if !matches!(
            name.to_str(),
            Some(ALLOCATION_FILE | RUN_SCHEMA_FILENAME | ".worktree-lifecycle")
        ) {
            return Err(fail("WORKTREE_LIFECYCLE_FAIL: initialized or unknown allocation state; reconcile checkpoint",2));
        }
    }
    if read_run_schema_mode(&dir)? != RunSchemaMode::AttemptAwareV2 {
        return Err(fail(
            "WORKTREE_LIFECYCLE_FAIL: allocation schema invalid",
            2,
        ));
    }
    let ns = layout
        .ns_dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("");
    for entry in fs::read_dir(dir.join(".worktree-lifecycle")).map_err(|e| {
        fail(
            format!("WORKTREE_LIFECYCLE_FAIL: allocation history: {e}"),
            1,
        )
    })? {
        let entry = entry.map_err(|e| {
            fail(
                format!("WORKTREE_LIFECYCLE_FAIL: allocation history entry: {e}"),
                1,
            )
        })?;
        if entry.file_name().to_str() == Some(".origin") {
            continue;
        }
        let Some(token) = prepared else {
            return Err(fail(
                "WORKTREE_LIFECYCLE_FAIL: allocation has release history",
                2,
            ));
        };
        let name = entry.file_name();
        let expected = format!("release-{token}");
        if name
            .to_str()
            .is_some_and(|n| n.starts_with(&format!("{expected}.tmp.")))
        {
            let meta = fs::symlink_metadata(entry.path())
                .map_err(|e| fail(format!("WORKTREE_LIFECYCLE_FAIL: release staging: {e}"), 1))?;
            if !meta.is_file() || is_reparse_or_symlink_meta(&meta) {
                return Err(fail("WORKTREE_LIFECYCLE_FAIL: unsafe release staging", 1));
            }
            continue;
        }
        if name.to_str() != Some(expected.as_str()) {
            return Err(fail(
                "WORKTREE_LIFECYCLE_FAIL: allocation has unrelated release history",
                2,
            ));
        }
        read_release_record(&entry.path(), ns, run_id, token, None)?;
    }
    Ok(a)
}
fn allocation_matches_live(
    a: &AllocationIdentity,
    wt: &Path,
    live: &WorktreeIdentity,
    branch: &str,
) -> bool {
    pointer_wt_matches(&a.root, wt)
        && a.branch == branch
        && a.head == live.head
        && paths_equal_fs(
            &canonical_norm_path(&a.common),
            &canonical_norm_path(&live.common_dir),
            test_repo_case_insensitive(wt),
        )
}

/// Publish a fully initialized managed directory, never an unmarked canonical
/// run directory. Repository + namespace locks serialize native allocators.
fn allocate_lifecycle_run(
    layout: &RunLayout,
    base_id: &str,
    wt: &Path,
    live: &WorktreeIdentity,
    branch: &str,
) -> Result<(String, String), B3Error> {
    let nonce = sha256_bytes_hex(
        format!(
            "{}:{}:{}",
            base_id,
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(|_| fail("WORKTREE_LIFECYCLE_FAIL: clock unavailable", 1))?
                .as_nanos()
        )
        .as_bytes(),
    );
    let stage = layout.ns_dir.join(format!(".worktree-transition-{nonce}"));
    fs::create_dir(&stage)
        .map_err(|e| fail(format!("WORKTREE_LIFECYCLE_FAIL: stage create: {e}"), 1))?;
    lifecycle_record_dir(&stage, "allocated")?;
    write_run_schema_v2(&stage)?;
    for suffix in 1..=MAX_RUN_SUFFIX {
        let id = if suffix == 1 {
            base_id.to_string()
        } else {
            format!("{base_id}-{suffix}")
        };
        let dir = layout.runs_dir.join(&id);
        match fs::symlink_metadata(&dir) {
            Ok(_) => continue,
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => {
                return Err(fail(
                    format!("WORKTREE_LIFECYCLE_FAIL: inspect candidate: {e}"),
                    1,
                ))
            }
        }
        let generation = sha256_bytes_hex(format!("{nonce}:{id}").as_bytes());
        let ns = layout
            .ns_dir
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("");
        let body = format!("schema=b3-worktree-allocation-v1\nnamespace={ns}\nrun_id={id}\nworktree_root={}\nrepo_common_dir={}\nbranch={branch}\nbase_head={}\ngeneration={generation}\n",
            exact_worker_root_path(&wt.to_string_lossy()), live.common_dir, live.head);
        // Identity and the managed marker are durable before canonical rename.
        write_atomic_lf(&stage.join(ALLOCATION_FILE), &body)?;
        fs::rename(&stage, &dir)
            .map_err(|e| fail(format!("WORKTREE_LIFECYCLE_FAIL: stage publish: {e}"), 1))?;
        return Ok((id, generation));
    }
    Err(fail(
        "WORKTREE_LIFECYCLE_FAIL: exhausted run suffix attempts",
        1,
    ))
}
fn lifecycle_record_dir(run_dir: &Path, new_origin: &str) -> Result<PathBuf, B3Error> {
    let dir = run_dir.join(".worktree-lifecycle");
    if lifecycle_origin(run_dir)?.is_some() {
        return Ok(dir);
    }
    let nonce = sha256_bytes_hex(
        format!(
            "{}:{}:{}",
            run_dir.display(),
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(|_| fail("WORKTREE_LIFECYCLE_FAIL: clock unavailable", 1))?
                .as_nanos()
        )
        .as_bytes(),
    );
    let pending = run_dir.join(format!(".worktree-lifecycle-pending-{nonce}"));
    fs::create_dir(&pending)
        .map_err(|e| fail(format!("WORKTREE_LIFECYCLE_FAIL: origin staging: {e}"), 1))?;
    write_atomic_lf(&pending.join(".origin"), &format!("{new_origin}\n"))?;
    fs::rename(&pending, &dir).map_err(|e| {
        fail(
            format!("WORKTREE_LIFECYCLE_FAIL: origin publication: {e}"),
            1,
        )
    })?;
    Ok(dir)
}
fn read_release_record(
    path: &Path,
    namespace: &str,
    run_id: &str,
    token: &str,
    expected_root: Option<&Path>,
) -> Result<String, B3Error> {
    let raw = read_nonlink_file_checked(path, "release record", "WORKTREE_LIFECYCLE_FAIL")?;
    let f = lifecycle_fields(
        &raw,
        &[
            "schema",
            "namespace",
            "run_id",
            "worktree_root",
            "owner_token",
            "saved_branch",
            "run_status",
            "reason",
        ],
    )?;
    if f["schema"] != "b3-worktree-release-v1"
        || f["namespace"] != namespace
        || f["run_id"] != run_id
        || f["owner_token"] != token
        || !is_hex64_lower(token)
        || !is_safe_abs_worker_root(f["worktree_root"])
        || expected_root.is_some_and(|wt| !pointer_wt_matches(f["worktree_root"], wt))
    {
        return Err(fail(
            "WORKTREE_LIFECYCLE_FAIL: malformed release record identity",
            1,
        ));
    }
    Ok(raw)
}
fn lifecycle_release_record(
    namespace: &str,
    wt: &Path,
    pointer: &LifecyclePointer,
    saved_branch: &str,
    run_status: &str,
    reason: &str,
) -> String {
    format!("schema=b3-worktree-release-v1\nnamespace={namespace}\nrun_id={}\nworktree_root={}\nowner_token={}\nsaved_branch={saved_branch}\nrun_status={run_status}\nreason={reason}\n",
        pointer.id,exact_worker_root_path(&wt.to_string_lossy()), pointer.token)
}

/// Check an existing prepared intent without creating directories or artifacts.
/// Both preflight and publication use the same exact record comparison while
/// the caller holds the existing repository and namespace locks.
fn existing_lifecycle_release_matches(
    path: &Path,
    namespace: &str,
    wt: &Path,
    pointer: &LifecyclePointer,
    record: &str,
) -> Result<bool, B3Error> {
    match fs::symlink_metadata(path) {
        Ok(_) => {
            if read_release_record(path, namespace, &pointer.id, &pointer.token, Some(wt))?
                != record
            {
                return Err(fail(
                    "WORKTREE_LIFECYCLE_FAIL: conflicting prepared release record",
                    2,
                ));
            }
            Ok(true)
        }
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(e) => Err(fail(
            format!("WORKTREE_LIFECYCLE_FAIL: release record: {e}"),
            1,
        )),
    }
}

fn record_lifecycle_release(
    run_dir: &Path,
    namespace: &str,
    wt: &Path,
    pointer: &LifecyclePointer,
    saved_branch: &str,
    run_status: &str,
    reason: &str,
) -> Result<(), B3Error> {
    let new_origin = if pointer.generation.is_none() {
        format!("legacy-pending:{}", pointer.token)
    } else {
        "legacy".into()
    };
    let dir = lifecycle_record_dir(run_dir, &new_origin)?;
    let path = dir.join(format!("release-{}", pointer.token));
    let record = lifecycle_release_record(namespace, wt, pointer, saved_branch, run_status, reason);
    if !existing_lifecycle_release_matches(&path, namespace, wt, pointer, &record)? {
        write_atomic_lf(&path, &record)?;
    }
    Ok(())
}
pub fn worktree_lifecycle(opts: &WorktreeLifecycleOptions<'_>) -> Result<String, B3Error> {
    let wt = checked_wt_root(&normalize_repo_root(opts.repo_root)?)?;
    let namespace = if opts.namespace.trim().is_empty() {
        "ship"
    } else {
        opts.namespace.trim()
    };
    let layout = RunLayout::resolve_wt(&wt, namespace, "WORKTREE_LIFECYCLE_FAIL")?;
    let is_research = namespace == "research-ship";
    let other_ns = if is_research { "ship" } else { "research-ship" };
    let other = RunLayout::resolve_wt(&wt, other_ns, "WORKTREE_LIFECYCLE_FAIL")?;
    if opts.action == "status" {
        let identity = lifecycle_live_identity(&wt);
        let mut lines = match identity.as_ref() {
            Ok((live, branch, dirty)) => vec![format!(
                "WORKTREE_STATUS: branch={branch} head={} dirty={dirty}",
                live.head
            )],
            Err(err) => vec![format!("WORKTREE_STATUS: blocked={}", err.message)],
        };
        for (ns, l) in [(namespace, &layout), (other_ns, &other)] {
            let current = inspect_lifecycle_pointer(l, &wt)?;
            if let Some(ptr) = current.as_ref() {
                lifecycle_history_digest(&l.runs_dir.join(&ptr.id), &ptr.id)?;
                let checkpoint = identity.as_ref().ok().map(|(live, _, _)| {
                    validate_lifecycle_checkpoint(l, &wt, live, ptr, ns == "research-ship")
                });
                let allocation = pristine_allocation(l, &ptr.id, Some(&ptr.token)).ok();
                let (saved, st) = match (&checkpoint, &allocation) {
                    (Some(Ok(p)), _) => (p.branch.as_str(), p.run_status.as_str()),
                    (_, Some(a)) => (a.branch.as_str(), "UNINITIALIZED"),
                    _ => ("UNKNOWN", "UNKNOWN"),
                };
                let idle = ensure_previous_current_replaceable(
                    l,
                    &wt,
                    None,
                    true,
                    "WORKTREE_LIFECYCLE_FAIL",
                )
                .is_ok();
                let marker = l
                    .runs_dir
                    .join(&ptr.id)
                    .join(".worktree-lifecycle")
                    .join(format!("release-{}", ptr.token));
                let transition = match fs::symlink_metadata(&marker) {
                    Ok(_) => {
                        read_release_record(&marker, ns, &ptr.id, &ptr.token, Some(&wt))?;
                        "PREPARED"
                    }
                    Err(e) if e.kind() == ErrorKind::NotFound => {
                        if legacy_pending_token(&l.runs_dir.join(&ptr.id))?.as_deref()
                            == Some(ptr.token.as_str())
                        {
                            "PREPARED"
                        } else {
                            "NONE"
                        }
                    }
                    Err(e) => {
                        return Err(fail(format!("WORKTREE_LIFECYCLE_FAIL: transition: {e}"), 1))
                    }
                };
                lines.push(format!("namespace={ns} current={} token={} saved_branch={saved} run_status={st} idle={idle} transition={transition}",ptr.id,ptr.token));
                if allocation.is_none() {
                    if let Some(Err(err)) = checkpoint {
                        lines.push(format!("checkpoint_blocker={}", err.message));
                    }
                }
            } else {
                lines.push(format!("namespace={ns} current=none token=none"));
            }
            for stage in list_non_link_dir_names_desc(&l.ns_dir)
                .iter()
                .filter(|name| name.starts_with(".worktree-transition-"))
            {
                lines.push(format!("pending_transition|namespace={ns}|record={stage}"));
            }
            for id in list_non_link_dir_names_desc(&l.runs_dir) {
                if !valid_run_id(&id) {
                    continue;
                }
                if let Err(err) = lifecycle_history_digest(&l.runs_dir.join(&id), &id) {
                    lines.push(format!(
                        "history_blocker|namespace={ns}|run={id}|reason={}",
                        err.message
                    ));
                    continue;
                }
                if let Ok(a) = pristine_allocation(l, &id, None) {
                    lines.push(format!("initialization_candidate|namespace={ns}|run={id}|allocation_token={}|saved_branch={}|saved_head={}",a.token,a.branch,a.head));
                }
                let path = l.runs_dir.join(&id).join("progress.md");
                if let Ok(raw) =
                    read_nonlink_file_checked(&path, "progress.md", "WORKTREE_LIFECYCLE_FAIL")
                {
                    let p = parse_progress_markdown(&raw, ns == "research-ship");
                    if p.malformed_reasons.is_empty()
                        && p.run_id == id
                        && identity.as_ref().is_ok_and(|(_, br, _)| *br == p.branch)
                    {
                        lines.push(format!(
                            "candidate|namespace={ns}|run={id}|saved_branch={}|run_status={}",
                            p.branch, p.run_status
                        ));
                    }
                }
            }
        }
        return Ok(lines.join("\n"));
    }
    if !matches!(opts.action, "release" | "reuse" | "recover")
        || opts.run_id.is_empty()
        || opts.head.is_empty()
        || opts.branch.is_empty()
        || opts.token.is_empty()
        || has_control_chars(opts.reason)
        || opts.reason.len() > 512
    {
        return Err(fail("WORKTREE_LIFECYCLE_FAIL: require release|reuse|recover and expected run/token/HEAD/branch",1));
    }
    ensure_parent_mutation_allowed("STATE_OWNERSHIP")?;
    let (_repo_lock, _ns_lock) =
        acquire_repo_and_ns_locks(&layout.ns_dir, "WORKTREE_LIFECYCLE_FAIL")?;
    let (live, branch, dirty) = lifecycle_live_identity(&wt)?;
    if live.head != opts.head || branch != opts.branch || dirty {
        return Err(fail(
            "WORKTREE_LIFECYCLE_FAIL: live branch/HEAD changed or worktree dirty",
            2,
        ));
    }
    let previous = inspect_lifecycle_pointer(&layout, &wt)?;
    if opts.action == "recover" {
        if opts.reason.trim().is_empty() {
            return Err(fail(
                "WORKTREE_LIFECYCLE_FAIL: explicit recovery reason required",
                1,
            ));
        }
        let a = pristine_allocation(&layout, opts.run_id, None)?;
        if a.token != opts.token || !allocation_matches_live(&a, &wt, &live, &branch) {
            return Err(fail(
                "WORKTREE_LIFECYCLE_FAIL: allocation token/live identity mismatch",
                2,
            ));
        }
        if let Some(p) = previous.as_ref() {
            if p.id == opts.run_id && p.generation.as_deref() == Some(&a.generation) {
                return Ok("WORKTREE_RECOVERED: already current; initialize checkpoint".into());
            }
            return Err(fail(
                "WORKTREE_LIFECYCLE_FAIL: current owner exists; not pristine recovery",
                2,
            ));
        }
        if inspect_lifecycle_pointer(&other, &wt)?.is_some()
            || current_dir_references_run(&layout.current_dir, opts.run_id)?
        {
            return Err(fail(
                "WORKTREE_LIFECYCLE_FAIL: allocation already has an owner",
                2,
            ));
        }
        if let Some(sr) = layout.ns_dir.parent() {
            ensure_worktree_not_reserved_by_active_dispatch(
                sr,
                &wt,
                None,
                false,
                true,
                "WORKTREE_LIFECYCLE_FAIL",
            )?;
        }
        let (now, br, dirty_now) = lifecycle_live_identity(&wt)?;
        let again = pristine_allocation(&layout, opts.run_id, None)?;
        if dirty_now
            || !allocation_matches_live(&a, &wt, &now, &br)
            || again.token != a.token
            || inspect_lifecycle_pointer(&layout, &wt)?.is_some()
        {
            return Err(fail(
                "WORKTREE_LIFECYCLE_FAIL: allocation changed during recovery",
                2,
            ));
        }
        fs::create_dir_all(&layout.current_dir)
            .map_err(|e| fail(format!("WORKTREE_LIFECYCLE_FAIL: current: {e}"), 1))?;
        write_current_pointer_generation(&layout, &wt, opts.run_id, &a.generation)?;
        return Ok(format!(
            "WORKTREE_RECOVERED: run={} status=UNINITIALIZED; initialize checkpoint",
            opts.run_id
        ));
    }
    if previous.is_none()
        && opts.action == "release"
        && valid_run_id(opts.run_id)
        && is_hex64_lower(opts.token)
    {
        let prior = layout.runs_dir.join(opts.run_id);
        if is_lifecycle_managed(&prior)? {
            lifecycle_history_digest(&prior, opts.run_id)?;
            let old = prior
                .join(".worktree-lifecycle")
                .join(format!("release-{}", opts.token));
            if read_release_record(&old, namespace, opts.run_id, opts.token, Some(&wt)).is_ok() {
                return Ok("WORKTREE_RELEASED: already released".into());
            }
        }
    }
    match previous.as_ref() {
        Some(p) if p.id == opts.run_id && p.token == opts.token => {}
        None if opts.action == "reuse" && opts.run_id == "none" && opts.token == "none" => {}
        _ => {
            return Err(fail(
                "WORKTREE_LIFECYCLE_FAIL: current run or owner token changed",
                2,
            ))
        }
    }
    if opts.action == "release" && opts.reason.trim().is_empty() {
        return Err(fail(
            "WORKTREE_LIFECYCLE_FAIL: explicit release reason required",
            1,
        ));
    }
    ensure_previous_current_replaceable(&layout, &wt, None, true, "WORKTREE_LIFECYCLE_FAIL")?;
    if let Some(sr) = layout.ns_dir.parent() {
        ensure_worktree_not_reserved_by_active_dispatch(
            sr,
            &wt,
            None,
            false,
            true,
            "WORKTREE_LIFECYCLE_FAIL",
        )?;
    }
    if opts.action == "reuse" && inspect_lifecycle_pointer(&other, &wt)?.is_some() {
        return Err(fail(format!("WORKTREE_LIFECYCLE_FAIL: other namespace owns current worktree ({other_ns}); release explicitly"),2));
    }
    let old = previous
        .as_ref()
        .map(|ptr| {
            match validate_lifecycle_checkpoint(&layout, &wt, &live, ptr, is_research) {
                Ok(p) => Ok((p.branch, p.run_status)),
                Err(err) => {
                    // A run allocated before its first checkpoint can only be
                    // explicitly ended at its exact saved allocation identity.
                    let a =
                        pristine_allocation(&layout, &ptr.id, Some(&ptr.token)).map_err(|_| err)?;
                    if !allocation_matches_live(&a, &wt, &live, &branch)
                        || ptr.generation.as_deref() != Some(&a.generation)
                    {
                        return Err(fail(
                            "WORKTREE_LIFECYCLE_FAIL: uninitialized allocation identity mismatch",
                            2,
                        ));
                    }
                    Ok((a.branch, "UNINITIALIZED".into()))
                }
            }
        })
        .transpose()?;
    if opts.action == "reuse"
        && old.as_ref().is_some_and(|(_, st)| st != "PASS")
        && opts.reason.trim().is_empty()
    {
        return Err(fail(
            "WORKTREE_LIFECYCLE_FAIL: non-PASS run requires explicit reconciled release reason",
            2,
        ));
    }
    let reason = if opts.reason.trim().is_empty() {
        "PASS_IDLE_REUSE"
    } else {
        opts.reason.trim()
    };
    let revalidate = || -> Result<(), B3Error> {
        let (now, br, dirty_now) = lifecycle_live_identity(&wt)?;
        let current = inspect_lifecycle_pointer(&layout, &wt)?;
        if now.head != live.head
            || br != branch
            || dirty_now
            || current.as_ref().map(|p| &p.token) != previous.as_ref().map(|p| &p.token)
        {
            return Err(fail(
                "WORKTREE_LIFECYCLE_FAIL: concurrent worktree or pointer change",
                2,
            ));
        }
        Ok(())
    };
    if opts.action == "release" {
        let ptr = previous.as_ref().expect("validated current");
        let (saved, st) = old.as_ref().expect("validated checkpoint");
        revalidate()?;
        record_lifecycle_release(
            &layout.runs_dir.join(&ptr.id),
            namespace,
            &wt,
            ptr,
            saved,
            st,
            reason,
        )?;
        revalidate()?;
        remove_stale_pointer_file(&layout.current_file, "WORKTREE_LIFECYCLE_FAIL")?;
        return Ok(format!(
            "WORKTREE_RELEASED: run={} historical_status={st}",
            ptr.id
        ));
    }
    let slug = sanitized_slug(opts.slug);
    if slug.is_empty() {
        return Err(fail("WORKTREE_LIFECYCLE_FAIL: missing slug", 1));
    }
    // Ordinary conflicting retries must be rejected before allocating a
    // canonical run or even creating its staging directory. The commit path
    // rechecks the identical record under the same native locks.
    revalidate()?;
    if let (Some(ptr), Some((saved, st))) = (previous.as_ref(), old.as_ref()) {
        let old_run = layout.runs_dir.join(&ptr.id);
        lifecycle_origin(&old_run)?;
        let path = old_run
            .join(".worktree-lifecycle")
            .join(format!("release-{}", ptr.token));
        let record = lifecycle_release_record(namespace, &wt, ptr, saved, st, reason);
        existing_lifecycle_release_matches(&path, namespace, &wt, ptr, &record)?;
    }
    let base_id = format!("{}-{slug}", current_local_timestamp()?);
    fs::create_dir_all(&layout.runs_dir)
        .map_err(|e| fail(format!("WORKTREE_LIFECYCLE_FAIL: runs: {e}"), 1))?;
    fs::create_dir_all(&layout.current_dir)
        .map_err(|e| fail(format!("WORKTREE_LIFECYCLE_FAIL: current: {e}"), 1))?;
    let (candidate, generation) = allocate_lifecycle_run(&layout, &base_id, &wt, &live, &branch)?;
    revalidate()?;
    if let (Some(ptr), Some((saved, st))) = (previous.as_ref(), old.as_ref()) {
        record_lifecycle_release(
            &layout.runs_dir.join(&ptr.id),
            namespace,
            &wt,
            ptr,
            saved,
            st,
            reason,
        )?;
    }
    revalidate()?;
    // The canonical orphan remains explicitly recoverable if publication
    // fails before this final atomic pointer update.
    write_current_pointer_generation(&layout, &wt, &candidate, &generation)?;
    Ok(format!(
        "WORKTREE_REUSED: run={candidate} previous={}",
        previous.as_ref().map(|p| p.id.as_str()).unwrap_or("none")
    ))
}
/// Resolves the run directory path (from `current/<wt-key>` or `--run-id`).
/// When `set_current` is true (requires `--run-id`), adopts the run as the current
/// worktree's active run after verifying compatibility and confirming no live peer owns it.
pub fn resolve_run(
    repo_root_raw: &str,
    run_id: &str,
    namespace: &str,
    set_current: bool,
) -> Result<String, B3Error> {
    let root = normalize_repo_root(repo_root_raw)?;
    let wt_root = checked_wt_root(&root)?;
    let layout = RunLayout::resolve_wt(&wt_root, namespace, "RESOLVE_FAIL")?;

    if !run_id.is_empty() {
        let trimmed = run_id.trim();
        if !valid_run_id(trimmed) {
            return Err(fail(format!("RESOLVE_FAIL: invalid run id '{run_id}'"), 1));
        }
        let target = layout.runs_dir.join(trimmed);
        if target.is_dir() && !is_reparse_or_symlink(&target) {
            if set_current {
                adopt_run(&layout, &wt_root, &target, trimmed)?;
            }
            return Ok(layout.format_run_output(trimmed));
        }
        return Err(fail(format!("RESOLVE_FAIL: run not found '{trimmed}'"), 1));
    }

    if set_current {
        return Err(fail(
            "RESOLVE_FAIL: --set-current requires --run-id <id>",
            1,
        ));
    }

    if layout.current_file.is_file() {
        let Some((cur_id, ptr_wt)) = read_current_pointer(&layout.current_file) else {
            return Err(fail(
                format!(
                    "RESOLVE_FAIL: unable to read current pointer or invalid run id (pointer: {}); {PTR_RECOVERY_HINT}",
                    layout.current_file.display()
                ),
                1,
            ));
        };
        if let Some(ref recorded_wt) = ptr_wt {
            if !pointer_wt_matches(recorded_wt, &wt_root) {
                return Err(fail("NO_ACTIVE_RUN", 1));
            }
        }
        if !valid_run_id(&cur_id) {
            return Err(fail(
                format!(
                    "RESOLVE_FAIL: current pointer contains invalid run id '{cur_id}' (pointer: {}); {PTR_RECOVERY_HINT}",
                    layout.current_file.display()
                ),
                1,
            ));
        }
        let target = layout.runs_dir.join(&cur_id);
        if !target.is_dir() || is_reparse_or_symlink(&target) {
            return Err(fail(
                format!(
                    "RESOLVE_FAIL: current pointer points to missing run '{cur_id}' (pointer: {}, run: {}); {PTR_RECOVERY_HINT}",
                    layout.current_file.display(),
                    target.display()
                ),
                1,
            ));
        }
        return Ok(layout.format_run_output(&cur_id));
    }

    Err(fail("NO_ACTIVE_RUN", 1))
}

/// Lists available runs for `namespace`, marking the current worktree's active run with `* `.
pub fn list_runs(repo_root_raw: &str, namespace: &str) -> Result<String, B3Error> {
    let root = normalize_repo_root(repo_root_raw)?;
    let wt_root = checked_wt_root(&root)?;
    let layout = RunLayout::resolve_wt(&wt_root, namespace, "LIST_FAIL")?;

    let cur_id = read_current_run_id_for_wt(&layout.current_file, &wt_root);
    let dir_names = if layout.runs_dir.is_dir() {
        list_non_link_dir_names_desc(&layout.runs_dir)
    } else {
        Vec::new()
    };

    if dir_names.is_empty() {
        return Ok("NO_RUNS".to_string());
    }

    let mut lines = Vec::with_capacity(dir_names.len());
    for id in dir_names {
        let st = read_run_status(&layout.runs_dir.join(&id));
        let mark = if cur_id
            .as_deref()
            .is_some_and(|cid| crate::guard::paths::run_id_eq(cid, &id))
        {
            "* "
        } else {
            "  "
        };
        lines.push(format!("{mark}{id} [{st}]"));
    }
    Ok(lines.join("\n"))
}

fn current_dir_references_run(current_dir: &Path, run_id: &str) -> Result<bool, B3Error> {
    match fs::symlink_metadata(current_dir) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(false),
        Err(e) => {
            return Err(fail(
                format!("PRUNE_FAIL: cannot inspect current directory: {e}"),
                1,
            ));
        }
        Ok(m) if is_reparse_or_symlink_meta(&m) || !m.is_dir() => {
            return Err(fail("PRUNE_FAIL: unsafe current directory", 1));
        }
        Ok(_) => {}
    }
    let entries = fs::read_dir(current_dir).map_err(|e| {
        fail(
            format!("PRUNE_FAIL: cannot verify current directory: {e}"),
            1,
        )
    })?;
    for entry_res in entries {
        let entry = entry_res.map_err(|e| {
            fail(
                format!("PRUNE_FAIL: error verifying current directory entry: {e}"),
                1,
            )
        })?;
        let p = entry.path();
        let Some(fname) = p.file_name().and_then(|n| n.to_str()) else {
            return Err(fail("PRUNE_FAIL: invalid filename in current directory", 1));
        };
        if is_ignored_pointer_filename(fname) {
            continue;
        }
        let pm = match fs::symlink_metadata(&p) {
            Ok(m) => m,
            Err(e) if e.kind() == ErrorKind::NotFound => continue,
            Err(e) => {
                return Err(fail(
                    format!("PRUNE_FAIL: cannot inspect current pointer '{fname}': {e}"),
                    1,
                ));
            }
        };
        if is_reparse_or_symlink_meta(&pm) || !pm.is_file() {
            return Err(fail(
                format!("PRUNE_FAIL: unsafe current pointer '{fname}'"),
                1,
            ));
        }
        let Some(cur) = read_current_run_id_file(&p).filter(|id| valid_run_id(id)) else {
            return Err(fail(
                format!("PRUNE_FAIL: corrupt or unreadable current pointer '{fname}'"),
                1,
            ));
        };
        if crate::guard::paths::run_id_eq(&cur, run_id) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Removes completed (`PASS`) runs older than `keep`, never deleting active `current/`
/// pointers (from any live worktree) or runs with any non-`PASS` status.
pub fn prune(repo_root_raw: &str, keep: i32, namespace: &str) -> Result<String, B3Error> {
    crate::guard::paths::ensure_parent_mutation_allowed("STATE_OWNERSHIP")?;
    if keep < 0 {
        return Err(fail("PRUNE_FAIL: --keep must be >= 0", 1));
    }
    let keep_usize = keep as usize;
    let root = normalize_repo_root(repo_root_raw)?;
    let wt_root = checked_wt_root(&root)?;
    let layout = RunLayout::resolve_wt(&wt_root, namespace, "PRUNE_FAIL")?;

    if let Some(sr) = layout.ns_dir.parent() {
        if is_reparse_or_symlink(sr) {
            return Err(fail("PRUNE_FAIL: unsafe state root directory", 1));
        }
    }
    if is_reparse_or_symlink(&layout.ns_dir) {
        return Err(fail("PRUNE_FAIL: unsafe state namespace directory", 1));
    }

    let _repo_lock = match layout.ns_dir.parent() {
        Some(sr) if sr.is_dir() => Some(StateLockGuard::acquire(sr, "PRUNE_FAIL")?),
        _ => None,
    };
    let _lock = if layout.ns_dir.is_dir() {
        Some(StateLockGuard::acquire(&layout.ns_dir, "PRUNE_FAIL")?)
    } else {
        None
    };

    let is_research = layout.ns_dir.file_name().and_then(|n| n.to_str()) == Some("research-ship");
    let own_key = worktree_key_for_wt(&wt_root);
    let scan = scan_current_pointers(&layout.current_dir, &own_key, &wt_root, "PRUNE_FAIL")?;
    let mut protected_current_ids = scan.protected;
    // Revalidate each stale candidate immediately before removing to protect newly created runs
    // and retain recovery pointers whenever a run has active dispatches or unreconciled state.
    for StalePointerCandidate {
        pointer_path: sp,
        run_id: expected_id,
        wt_root: stale_wt_root,
    } in scan.stale
    {
        if let Some(live_id) = read_current_run_id_file(&sp) {
            if !crate::guard::paths::run_id_eq(&live_id, &expected_id)
                || !is_worktree_missing(&stale_wt_root)
            {
                if valid_run_id(&live_id) {
                    protected_current_ids.insert(crate::guard::paths::run_id_key(&live_id));
                }
                continue;
            }
            if valid_run_id(&live_id) {
                let cand_dir = layout.runs_dir.join(&live_id);
                if run_requires_owner_retention(&cand_dir, is_research, Some(&stale_wt_root)) {
                    protected_current_ids.insert(crate::guard::paths::run_id_key(&live_id));
                    continue;
                }
            }
            remove_stale_pointer_file(&sp, "PRUNE_FAIL")?;
        }
    }

    if !layout.runs_dir.is_dir() {
        return Ok("PRUNE_OK: 0 removed".to_string());
    }

    let dir_names = list_non_link_dir_names_desc(&layout.runs_dir);
    let mut pass_count = 0usize;
    let mut pruned = Vec::new();

    for id in dir_names {
        let full_dir = layout.runs_dir.join(&id);
        let is_current = protected_current_ids.contains(&crate::guard::paths::run_id_key(&id));
        if is_run_pass_idle(&full_dir) {
            pass_count += 1;
            if pass_count > keep_usize && !is_current {
                if current_dir_references_run(&layout.current_dir, &id)? {
                    continue;
                }
                remove_dir_tree_safely(&full_dir)?;
                pruned.push(id);
            }
        }
    }

    if pruned.is_empty() {
        Ok("PRUNE_OK: 0 removed".to_string())
    } else {
        let mut lines: Vec<String> = pruned.iter().map(|p| format!("pruned: {p}")).collect();
        lines.push(format!("PRUNE_OK: {} removed", pruned.len()));
        Ok(lines.join("\n"))
    }
}

struct RunTarget {
    wt_root: PathBuf,
    layout: RunLayout,
    run_id: String,
    run_dir: PathBuf,
}

fn resolve_run_target(
    repo_root_raw: &str,
    namespace: &str,
    run_id: &str,
    err_prefix: &str,
    allow_missing_current: bool,
    missing_dir_msg: &str,
) -> Result<Option<RunTarget>, B3Error> {
    let wt_root = checked_wt_root(&normalize_repo_root(repo_root_raw)?)?;
    let layout = RunLayout::resolve_wt(&wt_root, namespace, err_prefix)?;
    let target_run_id = if !run_id.trim().is_empty() {
        let rid = run_id.trim();
        if !valid_run_id(rid) {
            return Err(fail(format!("{err_prefix}: invalid run id '{rid}'"), 1));
        }
        rid.to_string()
    } else {
        match read_current_run_id_for_wt(&layout.current_file, &wt_root) {
            Some(id) if valid_run_id(&id) => id,
            Some(bad) => {
                return Err(fail(
                    format!(
                        "{err_prefix}: current pointer contains invalid run id '{bad}' (pointer: {}); {PTR_RECOVERY_HINT}",
                        layout.current_file.display()
                    ),
                    1,
                ));
            }
            None if allow_missing_current => return Ok(None),
            None => return Err(fail("NO_ACTIVE_RUN", 1)),
        }
    };
    let run_dir = layout.runs_dir.join(&target_run_id);
    match fs::symlink_metadata(&run_dir) {
        Ok(m) if m.is_dir() && !is_reparse_or_symlink_meta(&m) => Ok(Some(RunTarget {
            wt_root,
            layout,
            run_id: target_run_id,
            run_dir,
        })),
        _ => Err(fail(
            format!(
                "{missing_dir_msg} '{target_run_id}' (run: {}); {PTR_RECOVERY_HINT}",
                run_dir.display()
            ),
            1,
        )),
    }
}

/// Observe native claim state without taking a mutation lock or acquiring,
/// releasing, or recovering a reservation. Repeated observations are only
/// consistency checks; they cannot establish process quiescence.
pub fn verification_claim_status(
    repo_root_raw: &str,
    namespace: &str,
    run_id: &str,
    receipt_path: &str,
    log_path: &str,
) -> Result<(String, i32), B3Error> {
    if run_id.trim().is_empty() {
        return Err(fail("VERIFY_RECOVERY_FAIL: explicit run id required", 1));
    }
    let target = resolve_run_target(
        repo_root_raw,
        namespace,
        run_id,
        "VERIFY_RECOVERY_FAIL",
        false,
        "VERIFY_RECOVERY_FAIL: run not found",
    )?
    .expect("required run target");
    let RunTarget {
        wt_root,
        layout,
        run_id,
        run_dir,
    } = target;
    let (_, repo_key) = resolve_repo_name_and_common_key_for_wt(&wt_root)?;
    let ns = layout
        .ns_dir
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| fail("VERIFY_RECOVERY_FAIL: invalid namespace identity", 1))?;
    let ownership = || {
        let pointer = match inspect_lifecycle_pointer(&layout, &wt_root) {
            Ok(p) => p,
            Err(_) => return "AMBIGUOUS_CURRENT_POINTER",
        };
        let own = pointer.as_ref().is_some_and(|p| run_id_eq(&p.id, &run_id));
        let scan = match scan_current_pointers(
            &layout.current_dir,
            &worktree_key_for_wt(&wt_root),
            &wt_root,
            "VERIFY_RECOVERY_FAIL",
        ) {
            Ok(s) => s,
            Err(_) => return "AMBIGUOUS_PEER_POINTERS",
        };
        let peer = scan.live_peer_ids.contains(&run_id_key(&run_id));
        match (own, peer) {
            (true, true) => "AMBIGUOUS_MULTIPLE_POINTERS",
            (true, false) => "CURRENT_POINTER_OBSERVED",
            (false, true) => "PEER_POINTER_OBSERVED",
            (false, false) if scan.stale.iter().any(|s| run_id_eq(&s.run_id, &run_id)) => {
                "STALE_PEER_POINTER_OBSERVED"
            }
            _ => "NO_POINTER_OBSERVED",
        }
    };
    let candidates = || -> Result<Vec<(String, String)>, B3Error> {
        let mut paths = Vec::new();
        for (path, purpose) in [
            (receipt_path, ArtifactPurpose::VerifyReceipt),
            (log_path, ArtifactPurpose::VerifyLog),
        ] {
            if let Some(p) =
                super::verify::observation_destination_key(&wt_root, &run_dir, path, purpose)?
            {
                paths.push(p);
            }
        }
        Ok(paths)
    };
    let first_owner = ownership();
    let first = super::verify::observe_verification_claims(&run_dir);
    let dispatch = load_dispatch_records(&run_dir);
    let destinations = candidates()?;
    let stable = first == super::verify::observe_verification_claims(&run_dir)
        && first_owner == ownership()
        && dispatch == load_dispatch_records(&run_dir)
        && destinations == candidates()?;
    let mut out = vec![
        "VERIFY_CLAIMS_STATUS: read-only; supported V3 eligibility requires explicit preview"
            .to_string(),
        format!("repo_key_sha256={}", sha256_bytes_hex(repo_key.as_bytes())),
        format!("namespace={ns}"),
        format!("run_id={run_id}"),
        format!("worktree={:?}", display_clean(&wt_root)),
        format!("ownership={first_owner}"),
        "ownership_scope=SELECTED_NAMESPACE_COARSE_NON_ATOMIC".into(),
        format!(
            "snapshot={}",
            if stable {
                "REPEATED_COARSE_OBSERVATION_ONLY"
            } else {
                "UNSTABLE"
            }
        ),
    ];
    if !stable {
        out.push("state=AMBIGUOUS_CHANGED_DURING_INSPECTION".into());
        out.push("recovery=BLOCKED".into());
        return Ok((out.join("\n"), 2));
    }
    let rows = match first {
        Ok(rows) => rows,
        Err(_) => {
            out.push("state=MALFORMED_OR_UNREADABLE_CLAIM_DIRECTORY".into());
            out.push("recovery=BLOCKED".into());
            return Ok((out.join("\n"), 2));
        }
    };
    out.push(format!("claims={}", rows.len()));
    let dispatch_valid = dispatch.is_ok();
    out.push(format!(
        "dispatch_metadata={}",
        if dispatch_valid {
            "VALIDATED"
        } else {
            "AMBIGUOUS"
        }
    ));
    for row in &rows {
        let attempt = row.attempt_key.as_ref().and_then(|key| {
            let records = dispatch.as_ref().ok()?;
            let mut matches = records.iter().filter(|r| {
                r.attempt_seq.is_some()
                    && run_id_eq(&r.run_id, &run_id)
                    && sha256_bytes_hex(r.attempt_id.as_bytes()) == *key
            });
            let found = matches.next()?;
            matches.next().is_none().then_some(found)
        });
        let dest = row.key.as_ref().and_then(|key| {
            if row.kind != "destination" {
                return None;
            }
            let mut matches = destinations.iter().filter(|(digest, _)| digest == key);
            let found = matches.next()?;
            matches.next().is_none().then_some(found)
        });
        // Malformed tokens do not establish an authenticated root, attempt,
        // or destination binding; expose only valid-name identity and reason.
        let valid = row.digest.is_some();
        let root = row.root.as_deref().unwrap_or("UNKNOWN");
        let relation = if valid
            && row
                .root
                .as_ref()
                .is_some_and(|r| pointer_wt_matches(r, &wt_root))
        {
            "MATCHES_CURRENT_PATH"
        } else if valid && row.root.is_some() {
            "OTHER_PATH"
        } else {
            "UNKNOWN"
        };
        let (attempt_id, attempt_record) = if valid {
            attempt
                .map(|r| {
                    (
                        r.attempt_id.as_str(),
                        if r.state.is_active() {
                            "ACTIVE_RECORD"
                        } else {
                            "TERMINAL_RECORD"
                        },
                    )
                })
                .unwrap_or(("UNKNOWN", "UNKNOWN"))
        } else {
            ("UNKNOWN", "UNKNOWN")
        };
        let destination = if valid {
            dest.map(|(_, path)| path.as_str()).unwrap_or("UNKNOWN")
        } else {
            "UNKNOWN"
        };
        out.push(format!(
            "claim|kind={}|identity={}|digest={}|root={:?}|root_relation={}|attempt={}|attempt_record={}|destination={:?}|state={}|recovery=BLOCKED|reason={}",
            row.kind, row.identity, row.digest.as_deref().unwrap_or("UNVALIDATED"), root, relation,
            attempt_id, attempt_record, destination, if valid { "ACTIVE_OR_ABANDONED" } else { "MALFORMED" }, row.reason,
        ));
        if let (Some(digest), Some((receipt, log))) =
            (row.digest.as_deref(), row.recorded_destinations.as_ref())
        {
            out.push(format!(
                "recorded_generation={digest}|recorded_receipt={receipt:?}|recorded_log={log:?}"
            ));
        }
    }
    let no_claims = rows.is_empty();
    let ambiguous = first_owner.starts_with("AMBIGUOUS") || !dispatch_valid;
    out.push(format!(
        "state={}",
        if ambiguous {
            "AMBIGUOUS"
        } else if no_claims {
            "NO_CLAIMS_OBSERVED"
        } else if rows.iter().any(|r| r.digest.is_none()) {
            "MALFORMED_OR_AMBIGUOUS"
        } else {
            "ACTIVE_OR_ABANDONED"
        }
    ));
    out.push(format!(
        "recovery={}",
        if no_claims && !ambiguous {
            "NOT_APPLICABLE"
        } else {
            "BLOCKED_NO_QUIESCENCE_PROOF"
        }
    ));
    Ok((out.join("\n"), if no_claims && !ambiguous { 0 } else { 2 }))
}

/// Returns active `SHARED_DISJOINT_WRITES` `(task_id, agent_id)` pairs whose `worker_root`
/// matches `repo_root` across all live `ship` / `research-ship` runs for this repository.
/// Fails closed on unsafe/corrupt `current/*` pointers, symlinked state dirs, or missing state
/// env (`B3_STATE_DIR` / `HOME` / `USERPROFILE`); returns empty when no active shared writers
/// target this worktree.
pub(crate) fn active_shared_dispatches_for_repo(
    repo_root: &Path,
) -> Result<Vec<(String, String)>, B3Error> {
    let wt_root = checked_wt_root(repo_root)?;
    let wt_canon = exact_worker_root_path(&wt_root.to_string_lossy());
    let case_insensitive =
        cfg!(windows) || cfg!(target_os = "macos") || test_repo_case_insensitive(&wt_root);
    let mut active = Vec::new();
    for ns in ["ship", "research-ship"] {
        let layout = RunLayout::resolve_wt(&wt_root, ns, "PRECOMMIT_FAIL")?;
        if is_reparse_or_symlink(&layout.ns_dir) || is_reparse_or_symlink(&layout.current_dir) {
            return Err(fail(
                format!(
                    "PRECOMMIT_FAIL: unsafe current pointers directory '{}'; {PTR_RECOVERY_HINT}",
                    layout.current_dir.display()
                ),
                1,
            ));
        }
        let own_key = layout
            .current_file
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("");
        let scan = scan_current_pointers(&layout.current_dir, own_key, &wt_root, "PRECOMMIT_FAIL")?;
        let is_research = ns == "research-ship";
        let mut live_owner_by_run = scan.live_owners;
        for stale in &scan.stale {
            if run_requires_owner_retention(
                &layout.runs_dir.join(&stale.run_id),
                is_research,
                Some(&stale.wt_root),
            ) {
                live_owner_by_run.insert(
                    crate::guard::paths::run_id_key(&stale.run_id),
                    stale.wt_root.clone(),
                );
            }
        }
        let mut checked_keys = HashSet::new();
        for run_id in &scan.protected_exact_ids {
            let run_dir = layout.runs_dir.join(run_id);
            match fs::symlink_metadata(&run_dir) {
                Ok(m) if m.is_dir() && !is_reparse_or_symlink_meta(&m) => {}
                _ => {
                    return Err(fail(
                        format!(
                            "PRECOMMIT_FAIL: missing or unsafe run directory '{run_id}' ({}); {PTR_RECOVERY_HINT}",
                            run_dir.display()
                        ),
                        1,
                    ));
                }
            }
            let rkey = crate::guard::paths::run_id_key(run_id);
            let owner_hint = live_owner_by_run.get(&rkey).map(String::as_str);
            checked_keys.insert(rkey);
            let state =
                collect_run_reservation_state(&run_dir, is_research, owner_hint, "PRECOMMIT_FAIL")?;
            for d in state.effective_records {
                if d.mode == "SHARED_DISJOINT_WRITES"
                    && !d.worker_root.is_empty()
                    && paths_equal_fs(
                        &exact_worker_root_path(&d.worker_root),
                        &wt_canon,
                        case_insensitive,
                    )
                {
                    active.push((d.task_id, d.agent_id));
                }
            }
        }
        match fs::symlink_metadata(&layout.runs_dir) {
            Ok(rm) => {
                if is_reparse_or_symlink_meta(&rm) || !rm.is_dir() {
                    return Err(fail(
                        format!(
                            "PRECOMMIT_FAIL: unsafe runs directory '{}'; {PTR_RECOVERY_HINT}",
                            layout.runs_dir.display()
                        ),
                        1,
                    ));
                }
                let entries = fs::read_dir(&layout.runs_dir).map_err(|e| {
                    fail(
                        format!("PRECOMMIT_FAIL: failed reading runs directory: {e}"),
                        1,
                    )
                })?;
                for entry_res in entries {
                    let entry = entry_res.map_err(|e| {
                        fail(format!("PRECOMMIT_FAIL: failed reading run entry: {e}"), 1)
                    })?;
                    let run_dir = entry.path();
                    let Some(rid) = run_dir.file_name().and_then(|n| n.to_str()) else {
                        continue;
                    };
                    if !valid_run_id(rid)
                        || !checked_keys.insert(crate::guard::paths::run_id_key(rid))
                    {
                        continue;
                    }
                    let meta = match fs::symlink_metadata(&run_dir) {
                        Ok(m) => m,
                        Err(e) if e.kind() == ErrorKind::NotFound => continue,
                        Err(e) => {
                            return Err(fail(
                                format!("PRECOMMIT_FAIL: failed inspecting run '{rid}': {e}"),
                                1,
                            ));
                        }
                    };
                    if is_reparse_or_symlink_meta(&meta) || !meta.is_dir() {
                        return Err(fail(
                            format!(
                                "PRECOMMIT_FAIL: unsafe run directory '{rid}' ({}); {PTR_RECOVERY_HINT}",
                                run_dir.display()
                            ),
                            1,
                        ));
                    }
                    let state = collect_run_reservation_state(
                        &run_dir,
                        is_research,
                        None,
                        "PRECOMMIT_FAIL",
                    )?;
                    for d in state.effective_records {
                        if d.mode == "SHARED_DISJOINT_WRITES"
                            && !d.worker_root.is_empty()
                            && paths_equal_fs(
                                &exact_worker_root_path(&d.worker_root),
                                &wt_canon,
                                case_insensitive,
                            )
                        {
                            active.push((d.task_id, d.agent_id));
                        }
                    }
                }
            }
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => {
                return Err(fail(
                    format!("PRECOMMIT_FAIL: failed inspecting runs directory: {e}"),
                    1,
                ));
            }
        }
    }
    active.sort();
    active.dedup();
    Ok(active)
}

/// Returns `Ok(true)` only when `(namespace, run_id)` matches the current worktree's active
/// non-terminal run in that exact namespace and its `progress.md` records `invocation_inherit: true`.
pub(crate) fn run_invocation_inherit_for_context(
    repo_root: &Path,
    namespace: &str,
    run_id: &str,
) -> Result<bool, B3Error> {
    let ns = namespace.trim();
    let rid = run_id.trim();
    if !matches!(ns, "ship" | "research-ship") {
        return Err(fail(
            format!("CONFIG_FAIL: invalid --namespace '{ns}' (expected ship or research-ship)"),
            1,
        ));
    }
    if !valid_run_id(rid) {
        return Err(fail(format!("CONFIG_FAIL: invalid --run-id '{rid}'"), 1));
    }
    let Ok(wt_root) = checked_wt_root(repo_root) else {
        return Ok(false);
    };
    let Ok(layout) = RunLayout::resolve_wt(&wt_root, ns, "CONFIG_FAIL") else {
        return Ok(false);
    };
    if is_reparse_or_symlink(&layout.current_file) {
        return Ok(false);
    }
    if read_current_run_id_for_wt(&layout.current_file, &wt_root).as_deref() != Some(rid) {
        return Ok(false);
    }
    let run_dir = layout.runs_dir.join(rid);
    if is_reparse_or_symlink(&run_dir) || !run_dir.is_dir() {
        return Ok(false);
    }
    let prog_path = run_dir.join("progress.md");
    if !prog_path.is_file() {
        return Ok(false);
    }
    let Ok(raw) = read_nonlink_file_checked(&prog_path, "progress.md", "CONFIG_FAIL") else {
        return Ok(false);
    };
    let parsed = parse_progress_markdown(&raw, ns == "research-ship");
    if !parsed.malformed_reasons.is_empty() {
        return Ok(false);
    }
    let Ok(Some(hdr_status)) = read_header_run_status(&raw) else {
        return Ok(false);
    };
    let is_terminal = is_terminal_run_status(&hdr_status);
    Ok(!is_terminal && parsed.invocation_inherit)
}

/// Options for `b3 guard run-dispatch`.
#[derive(Debug, Clone, Default)]
pub struct RunDispatchOptions<'a> {
    pub repo_root: &'a str,
    pub namespace: &'a str,
    pub run_id: &'a str,
    pub action: &'a str,
    pub task_id: &'a str,
    pub agent_id: &'a str,
    pub plan_version: &'a str,
    pub fingerprint: &'a str,
    pub mode: &'a str,
    pub worker_root: &'a str,
    pub base_sha: &'a str,
    pub write_paths: &'a str,
    pub read_paths: &'a str,
    pub stage: &'a str,
    pub host_confirmed: bool,
    pub outcome: &'a str,
    pub attempt_id: &'a str,
}

fn dispatch_filename(task_id: &str, agent_id: &str) -> String {
    let h8 = &sha256_bytes_hex(format!("{task_id}\0{agent_id}").as_bytes())[..8];
    let t = sanitized_slug(task_id);
    let a = sanitized_slug(agent_id);
    format!(
        "{}__{}__{h8}.dispatch",
        if t.is_empty() { "task" } else { &t },
        if a.is_empty() { "agent" } else { &a }
    )
}

fn dispatch_filename_for_attempt(task_id: &str, attempt_seq: u64, agent_id: &str) -> String {
    let h8 = &sha256_bytes_hex(format!("{task_id}\0{attempt_seq}\0{agent_id}").as_bytes())[..8];
    let t = sanitized_slug(task_id);
    let a = sanitized_slug(agent_id);
    format!(
        "{}__a{attempt_seq:04}__{}__{h8}.dispatch",
        if t.is_empty() { "task" } else { &t },
        if a.is_empty() { "agent" } else { &a }
    )
}

fn read_attempt_seq_hwm(run_dir: &Path) -> Result<Option<u64>, B3Error> {
    let seq_path = run_dir.join(ATTEMPT_SEQ_FILENAME);
    match fs::symlink_metadata(&seq_path) {
        Ok(m) => {
            if is_reparse_or_symlink_meta(&m) || !m.is_file() {
                return Err(fail(
                    "DISPATCH_CORRUPT: .attempt-seq is not a safe regular file",
                    1,
                ));
            }
            let raw = read_nonlink_file_checked(&seq_path, ".attempt-seq", "DISPATCH_CORRUPT")?;
            let seq = parse_canonical_attempt_seq(&raw)
                .ok_or_else(|| fail("DISPATCH_CORRUPT: invalid value in .attempt-seq", 1))?;
            Ok(Some(seq))
        }
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(fail(
            format!("DISPATCH_CORRUPT: cannot inspect .attempt-seq: {e}"),
            1,
        )),
    }
}

fn serialize_dispatch_record(rec: &DispatchRecord) -> Result<String, B3Error> {
    for p in rec.write_paths.iter().chain(rec.read_paths.iter()) {
        if !is_safe_dispatch_csv_path(p) {
            return Err(fail(
                format!("DISPATCH_FAIL: unsupported dispatch path '{p}'"),
                1,
            ));
        }
    }
    if let Some(snap) = rec.read_snapshot.as_ref() {
        for p in snap {
            if !is_safe_dispatch_rel_path(p) {
                return Err(fail(
                    format!("DISPATCH_FAIL: unsupported dispatch path '{p}'"),
                    1,
                ));
            }
        }
    }
    let w = if rec.write_paths.is_empty() {
        "none".to_string()
    } else {
        rec.write_paths.join(",")
    };
    let r = if rec.read_paths.is_empty() {
        "none".to_string()
    } else {
        rec.read_paths.join(",")
    };
    if (w.starts_with('[') && w.ends_with(']')) || (r.starts_with('[') && r.ends_with(']')) {
        return Err(fail(
            "DISPATCH_FAIL: unsupported bracket-wrapped dispatch path list",
            1,
        ));
    }
    let snapshot = rec
        .read_snapshot
        .as_ref()
        .map(|paths| format!("read_snapshot={}\n", json_arr(paths).to_json_string()))
        .unwrap_or_default();
    let mut attempt_prefix = String::new();
    if !rec.run_id.is_empty() {
        attempt_prefix.push_str(&format!("run_id={}\n", rec.run_id));
    }
    if let Some(seq) = rec.attempt_seq {
        attempt_prefix.push_str(&format!("attempt_seq={seq}\n"));
        attempt_prefix.push_str(&format!("attempt_id={}\n", rec.attempt_id));
    }
    Ok(format!(
        "schema=b3-dispatch-v1\n{attempt_prefix}state={}\ntask_id={}\nagent_id={}\ndispatch_plan_version={}\ndispatch_fingerprint={}\nmode={}\nworker_root={}\nbase_sha={}\nwrite_paths={w}\nread_paths={r}\n{snapshot}stage={}\nrecorded_at_utc={}\nexit_outcome={}\nexited_at_utc={}\n",
        rec.state.wire_state(),
        rec.task_id,
        rec.agent_id,
        rec.dispatch_plan_version,
        rec.dispatch_fingerprint,
        rec.mode.as_str(),
        rec.worker_root,
        or_none(&rec.base_sha),
        or_none(&rec.stage),
        rec.recorded_at_utc,
        or_none(rec.state.wire_exit_outcome()),
        or_none(&rec.exited_at_utc)
    ))
}

fn validate_dispatch_paths_csv(
    raw: &str,
    err_prefix: &str,
    allow_empty: bool,
) -> Result<Vec<String>, B3Error> {
    let t = raw.trim();
    if t.is_empty() || t == "none" || t == "[]" {
        return if allow_empty {
            Ok(Vec::new())
        } else {
            Err(fail(format!("{err_prefix}: missing paths"), 1))
        };
    }
    let parsed = split_path_csv_checked(raw, err_prefix, true, None)?;
    if parsed.is_empty() {
        return if allow_empty {
            Ok(Vec::new())
        } else {
            Err(fail(format!("{err_prefix}: missing paths"), 1))
        };
    }
    let joined = parsed.join(",");
    if joined.starts_with('[') && joined.ends_with(']') {
        return Err(fail(
            format!("{err_prefix}: invalid bracket-wrapped dispatch path list"),
            1,
        ));
    }
    for p in &parsed {
        if is_protected_dot_b3_config_rel(p)
            || test_checkpoint_staging_path(p, true)
            || test_secret_path(p)
            || p.split('/')
                .any(|seg| seg == "." || seg.eq_ignore_ascii_case(".git"))
        {
            return Err(fail(
                format!("{err_prefix}: protected path '{p}' not allowed in dispatch scope"),
                1,
            ));
        }
        if !is_safe_dispatch_csv_path(p) {
            return Err(fail(
                format!("{err_prefix}: invalid dispatch path '{p}'"),
                1,
            ));
        }
    }
    Ok(parsed)
}

fn collect_effective_task_read_inputs(
    plan: Option<&CanonicalPlan>,
    task_id: &str,
    row_opt: Option<&ParsedProgressRow>,
    explicit_reads: &[String],
    active_table_reads: &[String],
    effective_writes: &[String],
    case_insensitive: bool,
) -> Vec<String> {
    collect_effective_task_read_inputs_with_ctx(
        plan,
        None,
        task_id,
        row_opt,
        explicit_reads,
        active_table_reads,
        effective_writes,
        case_insensitive,
    )
}

#[allow(clippy::too_many_arguments)]
fn collect_effective_task_read_inputs_with_ctx(
    plan: Option<&CanonicalPlan>,
    plan_ctx: Option<&PlanContractContext<'_>>,
    task_id: &str,
    row_opt: Option<&ParsedProgressRow>,
    explicit_reads: &[String],
    active_table_reads: &[String],
    effective_writes: &[String],
    case_insensitive: bool,
) -> Vec<String> {
    let mut out = Vec::new();
    let mut push_safe = |paths: &[String]| {
        for p in filter_safe_rel_paths(paths) {
            if p != "."
                && !effective_writes
                    .iter()
                    .any(|w| path_matches_prefix(&p, w, case_insensitive))
            {
                push_unique_str(&mut out, p);
            }
        }
    };
    push_safe(explicit_reads);
    push_safe(active_table_reads);
    if let Some(p) = plan {
        if let Some(task) = p.tasks.iter().find(|t| t.id == task_id) {
            push_safe(&task.watched_paths);
            let consumed = match plan_ctx {
                Some(ctx) => collect_task_consumed_fs_paths_with_context(ctx, task),
                None => collect_task_consumed_fs_paths(p, task),
            };
            push_safe(&consumed);
        }
    }
    if let Some(r) = row_opt {
        push_safe(&r.watched_paths);
        push_safe(&r.read_only_deps);
    }
    out
}

fn active_dispatch_read_inputs(
    rec: &DispatchRecord,
    plan: Option<&CanonicalPlan>,
    progress: Option<&ParsedProgress>,
    effective_writes: &[String],
    case_insensitive: bool,
) -> Vec<String> {
    let mut reads = rec.read_snapshot.clone().unwrap_or_default();
    let row = progress.and_then(|p| p.rows.iter().find(|r| r.id == rec.task_id));
    let at_reads = progress
        .and_then(|p| {
            p.active_table_rows
                .iter()
                .find(|r| r.work_id == rec.task_id)
        })
        .map(|r| r.read_paths.as_slice())
        .unwrap_or(&[]);
    // Preserve dispatch-time inputs while honoring later checkpoint declarations.
    for path in collect_effective_task_read_inputs(
        plan,
        &rec.task_id,
        row,
        &rec.read_paths,
        at_reads,
        effective_writes,
        case_insensitive,
    ) {
        push_unique_str(&mut reads, path);
    }
    reads
}

pub(crate) fn collect_plan_comma_paths(plan: Option<&CanonicalPlan>) -> Vec<String> {
    let Some(p) = plan else {
        return Vec::new();
    };
    let ctx = PlanContractContext::new(p);
    let mut out = Vec::new();
    for t in &p.tasks {
        for s in t
            .scope
            .iter()
            .chain(t.watched_paths.iter())
            .chain(t.consumed_outputs.iter())
            .cloned()
            .chain(collect_task_consumed_fs_paths_with_context(&ctx, t))
        {
            if s.contains(',') {
                push_unique_str(&mut out, s);
            }
        }
    }
    out
}

struct OptionalDispatchContext {
    plan: Option<CanonicalPlan>,
    progress: Option<ParsedProgress>,
    raw_progress: Option<ParsedProgress>,
}

fn load_optional_dispatch_context(
    run_dir: &Path,
    is_research: bool,
    only_task: Option<&str>,
) -> Result<OptionalDispatchContext, B3Error> {
    let read_optional_nonlink = |path: &Path, label: &str| -> Result<Option<String>, B3Error> {
        match fs::symlink_metadata(path) {
            Ok(_) => read_nonlink_file_checked(path, label, "DISPATCH_FAIL").map(Some),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(fail(
                format!("DISPATCH_FAIL: failed inspecting {label}: {e}"),
                1,
            )),
        }
    };
    let prog_file = run_dir.join("progress.md");
    let mut prog_opt = read_optional_nonlink(&prog_file, "progress.md")?
        .map(|prog_raw| parse_progress_markdown(&prog_raw, is_research));
    let mut raw_prog_opt: Option<ParsedProgress> = None;
    if prog_opt.is_some() || only_task.is_some() {
        let approach_dir = run_dir.join("approach");
        let has_approach_dir = match fs::symlink_metadata(&approach_dir) {
            Ok(m) => {
                if is_reparse_or_symlink_meta(&m) || !m.is_dir() {
                    return Err(fail("DISPATCH_FAIL: unsafe approach directory", 1));
                }
                true
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
            Err(e) => {
                return Err(fail(
                    format!("DISPATCH_FAIL: failed inspecting approach directory: {e}"),
                    1,
                ));
            }
        };
        if has_approach_dir {
            if let Some(ref p) = prog_opt {
                raw_prog_opt = Some(p.clone());
            }
            if let Some(tid) = only_task {
                if is_valid_task_id(tid)
                    && !prog_opt
                        .as_ref()
                        .is_some_and(|p| p.rows.iter().any(|r| r.id == tid))
                {
                    match fs::symlink_metadata(approach_dir.join(format!("{tid}.md"))) {
                        Ok(_) => {
                            let p = prog_opt.get_or_insert_with(|| ParsedProgress {
                                is_research,
                                ..Default::default()
                            });
                            p.rows.push(ParsedProgressRow {
                                id: tid.to_string(),
                                ..Default::default()
                            });
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                        Err(e) => {
                            return Err(fail(
                                format!("DISPATCH_FAIL: failed inspecting approach/{tid}.md: {e}"),
                                1,
                            ));
                        }
                    }
                }
            }
            if let Some(ref mut p) = prog_opt {
                for row in &mut p.rows {
                    if !is_valid_task_id(&row.id) || only_task.is_some_and(|id| id != row.id) {
                        continue;
                    }
                    let app_path = approach_dir.join(format!("{}.md", row.id));
                    match fs::symlink_metadata(&app_path) {
                        Ok(_) => {
                            let raw = read_approach_header_checked(
                                &app_path,
                                &format!("approach/{}.md", row.id),
                                "DISPATCH_FAIL",
                            )?;
                            apply_approach_file_to_row(
                                row,
                                &raw,
                                &mut p.approach_seen_keys,
                                &mut p.malformed_reasons,
                            );
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                        Err(e) => {
                            return Err(fail(
                                format!(
                                    "DISPATCH_FAIL: failed inspecting approach/{}.md: {e}",
                                    row.id
                                ),
                                1,
                            ));
                        }
                    }
                }
            }
        }
    }
    let plan_opt = if only_task.is_some() {
        // Closing one reservation (`only_task.is_some()`) needs file inputs, not the evidence
        // registry or sibling validation, so a worker can always exit cleanly and release its lock.
        let research_plan = run_dir.join("research-plan.md");
        let has_research_plan = match fs::symlink_metadata(&research_plan) {
            Ok(m) => {
                if is_reparse_or_symlink_meta(&m) || !m.is_file() {
                    return Err(fail("DISPATCH_FAIL: unsafe research-plan.md", 1));
                }
                true
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
            Err(e) => {
                return Err(fail(
                    format!("DISPATCH_FAIL: failed inspecting research-plan.md: {e}"),
                    1,
                ));
            }
        };
        let (plan_file, plan_label) = if is_research || has_research_plan {
            (research_plan, "research-plan.md")
        } else {
            (run_dir.join("master-plan.md"), "master-plan.md")
        };
        read_optional_nonlink(&plan_file, plan_label)?.and_then(|plan_raw| {
            let plan = parse_plan_markdown(&plan_raw, None);
            (!plan.tasks.is_empty()).then_some(plan)
        })
    } else {
        let mode_hint = if let Some(ref p) = prog_opt {
            if is_research
                && p.malformed_reasons
                    .iter()
                    .any(|r| r == "contradictory_header_mode")
            {
                return Err(fail(
                    "DISPATCH_FAIL: contradictory_header_mode in progress.md",
                    1,
                ));
            }
            p.mode.as_str()
        } else {
            ""
        };
        let loaded = crate::guard::paths::load_validated_run_plan(
            run_dir,
            is_research,
            "DISPATCH_FAIL",
            Some(mode_hint),
        )?;
        if let Some((ref plan, _)) = loaded {
            if plan.kind == PlanKind::ResearchShip {
                if let Some(ref p) = prog_opt {
                    if p.malformed_reasons
                        .iter()
                        .any(|r| r == "contradictory_header_mode")
                    {
                        return Err(fail(
                            "DISPATCH_FAIL: contradictory_header_mode in progress.md",
                            1,
                        ));
                    }
                }
            }
        }
        loaded.map(|(plan, _)| plan)
    };
    Ok(OptionalDispatchContext {
        plan: plan_opt,
        progress: prog_opt,
        raw_progress: raw_prog_opt,
    })
}

fn any_path_list_overlaps(a: &[String], b: &[String], case_insensitive: bool) -> Option<String> {
    for pa in a {
        for pb in b {
            if test_wave_path_overlap(pa, pb, case_insensitive) != WaveOverlap::None {
                return Some(if pa == pb {
                    pa.clone()
                } else {
                    format!("{pa}<->{pb}")
                });
            }
        }
    }
    None
}

fn check_dispatch_recovery(
    run_dir: &Path,
    is_research: bool,
    dispatches: &[DispatchRecord],
    preloaded_progress: Option<Option<&ParsedProgress>>,
    preloaded_plan: Option<&CanonicalPlan>,
    case_ins: bool,
) -> Result<(), B3Error> {
    let state = collect_run_reservation_state_with_parsed(
        run_dir,
        is_research,
        dispatches,
        preloaded_progress,
        preloaded_plan,
        None,
        "DISPATCH_FAIL",
        case_ins,
    )?;
    if let Some(err) = state.recovery_err {
        return Err(err);
    }
    Ok(())
}

/// Persists or closes an immutable `b3-dispatch-v1` worker dispatch record in `{RUN_DIR}/dispatches/`.
pub fn run_dispatch(opts: &RunDispatchOptions<'_>) -> Result<(String, i32), B3Error> {
    let act = opts.action.trim();
    if !matches!(act, "record" | "exit") {
        return Err(fail(
            format!("DISPATCH_FAIL: invalid --action '{act}' (expected record|exit)"),
            1,
        ));
    }
    let (tid, aid) = (opts.task_id.trim(), opts.agent_id.trim());
    if !is_valid_task_id(tid) || !is_valid_task_id(aid) {
        return Err(fail(
            "DISPATCH_FAIL: missing or invalid --task-id / --agent-id",
            1,
        ));
    }
    let tgt = resolve_run_target(
        opts.repo_root,
        opts.namespace,
        opts.run_id,
        "DISPATCH_FAIL",
        false,
        "STATE_RUN_MISSING: run directory does not exist for",
    )?
    .expect("required run target");
    let explicit_run_id = !opts.run_id.trim().is_empty();
    let (wt_root, layout, target_run_id, run_dir) =
        (tgt.wt_root, tgt.layout, tgt.run_id, tgt.run_dir);
    let state_root = layout
        .ns_dir
        .parent()
        .ok_or_else(|| fail("DISPATCH_FAIL: invalid state namespace directory", 1))?;
    let (_repo_lock, _lock) = acquire_repo_and_ns_locks(&layout.ns_dir, "DISPATCH_FAIL")?;
    let schema_mode = read_run_schema_mode(&run_dir)?;
    let disp_dir = run_dir.join("dispatches");
    let legacy_disp_path = disp_dir.join(dispatch_filename(tid, aid));
    check_run_write_target(&wt_root, &legacy_disp_path, RunWriteAccess::OwnerOnly).map_err(
        |err| {
            if err.message.starts_with("STATE_OWNERSHIP:") {
                fail(format!("DISPATCH_FAIL: {}", err.message), err.code)
            } else {
                err
            }
        },
    )?;

    if act == "exit" {
        if !opts.host_confirmed {
            return Err(fail(
                "DISPATCH_EXIT_UNCONFIRMED: --host-confirmed is required before releasing dispatch ownership",
                1,
            ));
        }
        let outcome = DispatchExitOutcome::parse_exit_arg(opts.outcome).ok_or_else(|| {
            fail(
                format!("DISPATCH_FAIL: invalid --outcome '{}'", opts.outcome.trim()),
                1,
            )
        })?;
        let explicit_attempt = if !opts.attempt_id.trim().is_empty() {
            let parsed = DispatchAttemptId::parse(opts.attempt_id).map_err(|_| {
                fail(
                    format!(
                        "DISPATCH_FAIL: invalid --attempt-id '{}'",
                        opts.attempt_id.trim()
                    ),
                    1,
                )
            })?;
            if parsed.task_id != tid {
                return Err(fail(
                    format!(
                        "DISPATCH_FAIL: --attempt-id '{}' does not match --task-id '{tid}'",
                        parsed.as_string()
                    ),
                    1,
                ));
            }
            Some(parsed)
        } else {
            None
        };
        if explicit_attempt.is_some() && !explicit_run_id {
            return Err(fail(
                "RUN_ID_REQUIRED: --run-id is required when exiting by --attempt-id (attempt_id is run-scoped)",
                2,
            ));
        }
        if !explicit_run_id
            && schema_mode == RunSchemaMode::AttemptAwareV2
            && has_cross_run_dispatch_collision(&layout.runs_dir, &target_run_id, tid, aid, None)?
        {
            return Err(fail(
                format!(
                    "AMBIGUOUS_RUN_IDENTITY: ({tid}, {aid}) exists in another run under this namespace; pass --run-id"
                ),
                2,
            ));
        }
        let (target_path, mut rec) = if schema_mode == RunSchemaMode::AttemptAwareV2
            || explicit_attempt.is_some()
        {
            let dispatches = load_dispatch_records_with_schema(&run_dir, schema_mode)?;
            if let Some(ref exp) = explicit_attempt {
                let Some(found) = dispatches
                    .into_iter()
                    .find(|r| r.task_id == tid && r.attempt_seq == Some(exp.seq))
                else {
                    return Err(fail(
                        format!(
                            "DISPATCH_NOT_FOUND: no dispatch record for ({tid}, {aid}, {})",
                            exp.as_string()
                        ),
                        1,
                    ));
                };
                if found.agent_id != aid {
                    return Err(fail(
                        format!(
                            "DISPATCH_IDENTITY_MISMATCH: attempt {} belongs to agent '{}', not '{aid}'",
                            exp.as_string(),
                            found.agent_id
                        ),
                        2,
                    ));
                }
                let p = found.file_path.clone();
                (p, found)
            } else {
                let matching: Vec<DispatchRecord> = dispatches
                    .into_iter()
                    .filter(|r| r.task_id == tid && r.agent_id == aid)
                    .collect();
                if matching.len() > 1 {
                    return Err(fail(
                        format!(
                            "AMBIGUOUS_ATTEMPT_IDENTITY: multiple attempts exist for ({tid}, {aid}); pass --attempt-id"
                        ),
                        2,
                    ));
                }
                if let Some(rec) = matching.into_iter().next() {
                    let p = rec.file_path.clone();
                    (p, rec)
                } else {
                    return Err(fail(
                        format!("DISPATCH_NOT_FOUND: no dispatch record for ({tid}, {aid})"),
                        1,
                    ));
                }
            }
        } else {
            if !legacy_disp_path.is_file() {
                return Err(fail(
                    format!("DISPATCH_NOT_FOUND: no dispatch record for ({tid}, {aid})"),
                    1,
                ));
            }
            let r = parse_dispatch_file(&legacy_disp_path)?;
            (legacy_disp_path.clone(), r)
        };
        if target_path.parent() != Some(disp_dir.as_path())
            || resolve_safe_repo_write_path(&disp_dir, &display_clean(&target_path)).is_none()
        {
            return Err(fail(
                "DISPATCH_FAIL: unsafe dispatch target path outside authorized run dispatches directory",
                1,
            ));
        }
        let next_state = match rec.state.transition_exit(outcome) {
            Ok(s) => s,
            Err(_) => {
                let att_label = if rec.attempt_id.is_empty() {
                    format!("({tid}, {aid})")
                } else {
                    format!("({tid}, {aid}, {})", rec.attempt_id)
                };
                return Err(fail(
                    format!(
                        "DISPATCH_ALREADY_EXITED: {att_label} already exited ({})",
                        rec.state.wire_exit_outcome()
                    ),
                    2,
                ));
            }
        };
        if outcome == DispatchExitOutcome::Completed {
            let is_research =
                layout.ns_dir.file_name().and_then(|n| n.to_str()) == Some("research-ship");
            let case_insensitive = test_repo_case_insensitive(&wt_root);
            let OptionalDispatchContext { plan, progress, .. } =
                load_optional_dispatch_context(&run_dir, is_research, Some(tid))?;
            if let Some(ref p) = progress {
                let wp_tag = format!("contradictory_approach_{tid}_watched_paths");
                let ro_tag = format!("contradictory_approach_{tid}_read_only_deps");
                if p.malformed_reasons
                    .iter()
                    .any(|r| r == &wp_tag || r == &ro_tag)
                {
                    return Err(fail(
                        format!(
                            "DISPATCH_FAIL: contradictory approach read dependencies for {tid}; resolve progress.md/approach/{tid}.md before completed exit (or exit cancelled/failed)"
                        ),
                        1,
                    ));
                }
            }
            let mut reads = active_dispatch_read_inputs(
                &rec,
                plan.as_ref(),
                progress.as_ref(),
                &rec.write_paths,
                case_insensitive,
            );
            let plan_comma_paths = collect_plan_comma_paths(plan.as_ref());
            crate::fs::reject_literal_comma_csv(
                opts.read_paths,
                &[Path::new(&rec.worker_root), wt_root.as_path()],
                &plan_comma_paths,
                "DISPATCH_FAIL",
            )?;
            // The parent can carry forward discoveries no longer listed in the checkpoint.
            let observed = validate_dispatch_paths_csv(opts.read_paths, "DISPATCH_FAIL", true)?;
            for path in observed {
                if !rec
                    .write_paths
                    .iter()
                    .any(|w| path_matches_prefix(&path, w, case_insensitive))
                {
                    push_unique_str(&mut reads, path);
                }
            }
            rec.read_snapshot = Some(reads);
        }
        rec.state = next_state;
        rec.exited_at_utc = format_utc_iso8601_now();
        let record = serialize_dispatch_record(&rec)?;
        if record.len() as u64 > MAX_CHECKPOINT_BYTES {
            return Err(fail(
                "DISPATCH_FAIL: dispatch record exceeds max size limit",
                1,
            ));
        }
        write_atomic_lf(&target_path, &record)?;
        let out_msg = if let Some(seq) = rec.attempt_seq {
            format!(
                "DISPATCH_EXITED: run_id={target_run_id} task={tid} agent={aid} attempt_seq={seq} attempt_id={} outcome={}",
                rec.attempt_id,
                outcome.as_str()
            )
        } else {
            format!(
                "DISPATCH_EXITED: run_id={target_run_id} task={tid} agent={aid} outcome={}",
                outcome.as_str()
            )
        };
        return Ok((out_msg, 0));
    }

    let (pv, fp, mode_raw, wr_raw) = (
        opts.plan_version.trim(),
        opts.fingerprint.trim(),
        opts.mode.trim(),
        opts.worker_root,
    );
    if pv.is_empty() || has_control_chars(pv) {
        return Err(fail("DISPATCH_FAIL: missing or invalid --plan-version", 1));
    }
    if !is_hex64_lower(fp) {
        return Err(fail(
            "DISPATCH_FAIL: --fingerprint must be 64-hex lowercase SHA-256",
            1,
        ));
    }
    let mode = DispatchMode::parse(mode_raw)
        .ok_or_else(|| fail(format!("DISPATCH_FAIL: invalid --mode '{mode_raw}'"), 1))?;
    let (_, parent_common_norm) = resolve_repo_name_and_common_key_for_wt(&wt_root)?;
    let (wr_id, wr_canon) = validate_safe_repo_worker_root(wr_raw, &parent_common_norm, true)
        .map_err(|e| {
            let msg = if e == "WORKER_ROOT_WRONG_REPO" {
                "DISPATCH_FAIL: --worker-root belongs to a different git repository"
            } else {
                "DISPATCH_FAIL: missing or unsafe --worker-root"
            };
            fail(msg, 1)
        })?;
    let case_insensitive = test_repo_case_insensitive(&wt_root);
    if mode.is_isolated() {
        let primary_canon = exact_worker_root_path(&wt_root.to_string_lossy());
        let is_linked = !paths_equal_fs(&wr_id.git_dir, &wr_id.common_dir, case_insensitive);
        if !is_linked
            || paths_equal_fs(&wr_canon, &primary_canon, case_insensitive)
            || test_worktree_root_overlap(&wr_canon, &primary_canon, case_insensitive)
        {
            return Err(fail(
                "DISPATCH_FAIL: ISOLATED_WRITES requires an isolated linked worktree distinct from primary worktree",
                1,
            ));
        }
    }
    let base_sha = if opts.base_sha.trim().is_empty() {
        wr_id.head.clone()
    } else {
        try_rev_parse_commit(Path::new(&wr_canon), opts.base_sha.trim())?
            .ok_or_else(|| fail("DISPATCH_FAIL: invalid --base-sha commit", 1))?
    };

    let writes = if mode.is_read_only() {
        let w = validate_dispatch_paths_csv(opts.write_paths, "DISPATCH_FAIL", true)?;
        if !w.is_empty() {
            return Err(fail(
                "DISPATCH_FAIL: SHARED_READ_ONLY cannot declare --write-paths",
                1,
            ));
        }
        w
    } else {
        validate_dispatch_paths_csv(opts.write_paths, "DISPATCH_FAIL", false)?
    };
    let reads = validate_dispatch_paths_csv(opts.read_paths, "DISPATCH_FAIL", true)?;
    let is_research = layout.ns_dir.file_name().and_then(|n| n.to_str()) == Some("research-ship");
    let stage = if is_research {
        canonical_research_stage(opts.stage).ok_or_else(|| {
            fail(
                "DISPATCH_FAIL: research dispatch requires valid --stage (A-K)",
                1,
            )
        })?
    } else {
        let s = opts.stage.trim().to_string();
        if !s.is_empty() && has_control_chars(&s) {
            return Err(fail("DISPATCH_FAIL: invalid --stage", 1));
        }
        s
    };
    if !opts.attempt_id.trim().is_empty() {
        return Err(fail(
            "DISPATCH_FAIL: --attempt-id is server-allocated on --action record and only valid on --action exit",
            1,
        ));
    }
    let dispatches = load_dispatch_records_with_schema(&run_dir, schema_mode)?;
    if schema_mode == RunSchemaMode::LegacyV1 {
        if legacy_disp_path.exists() {
            let prev = parse_dispatch_file(&legacy_disp_path)?;
            let msg = if prev.state.is_active() {
                format!("DISPATCH_IMMUTABLE: active dispatch already exists for ({tid}, {aid})")
            } else {
                format!(
                    "DISPATCH_IMMUTABLE: exited dispatch identity ({tid}, {aid}) cannot be reused"
                )
            };
            return Err(fail(msg, 2));
        }
    } else if dispatches
        .iter()
        .any(|r| r.state.is_active() && r.task_id == tid && r.agent_id == aid)
    {
        return Err(fail(
            format!("DISPATCH_IMMUTABLE: active dispatch already exists for ({tid}, {aid})"),
            2,
        ));
    }
    let OptionalDispatchContext {
        plan: disp_plan_opt,
        progress: disp_prog_opt,
        raw_progress: disp_raw_prog_opt,
    } = load_optional_dispatch_context(&run_dir, is_research, None)?;
    let plan_comma_paths = collect_plan_comma_paths(disp_plan_opt.as_ref());
    let comma_bases = [Path::new(&wr_canon), wt_root.as_path()];
    if !mode.is_read_only() {
        crate::fs::reject_literal_comma_csv(
            opts.write_paths,
            &comma_bases,
            &plan_comma_paths,
            "DISPATCH_FAIL",
        )?;
        if let Some(bad) = disp_plan_opt
            .as_ref()
            .and_then(|p| p.tasks.iter().find(|t| t.id == tid))
            .and_then(|t| t.scope.iter().find(|s| s.contains(',')))
        {
            return Err(fail(
                format!("DISPATCH_FAIL: unsupported comma in writer scope path '{bad}'"),
                1,
            ));
        }
    }
    crate::fs::reject_literal_comma_csv(
        opts.read_paths,
        &comma_bases,
        &plan_comma_paths,
        "DISPATCH_FAIL",
    )?;
    let eff_new_reads = {
        let row_opt = disp_prog_opt
            .as_ref()
            .and_then(|p| p.rows.iter().find(|r| r.id == tid));
        let at_reads = disp_prog_opt
            .as_ref()
            .and_then(|p| p.active_table_rows.iter().find(|at| at.work_id == tid))
            .map(|at| at.read_paths.as_slice())
            .unwrap_or(&[]);
        collect_effective_task_read_inputs(
            disp_plan_opt.as_ref(),
            tid,
            row_opt,
            &reads,
            at_reads,
            &writes,
            case_insensitive,
        )
    };
    let active_records = dispatches.iter().filter(|record| record.state.is_active());
    let mut active_count = 0;
    let check_worker_conflict = |active: &EffectiveDispatchClaim| -> Result<(), B3Error> {
        let active_wr = exact_worker_root_path(&active.worker_root);
        let same_wr = paths_equal_fs(&active_wr, &wr_canon, case_insensitive);
        let overlaps_wr =
            same_wr || test_worktree_root_overlap(&wr_canon, &active_wr, case_insensitive);
        if (mode.is_isolated()
            || active.mode == "ISOLATED_WRITES"
            || mode.is_sequential()
            || active.mode == "SEQUENTIAL")
            && overlaps_wr
        {
            return Err(fail(
                format!(
                    "DISPATCH_CONFLICT: isolated worker_root '{wr_canon}' overlaps active dispatch ({}/{})",
                    active.task_id, active.agent_id
                ),
                2,
            ));
        }
        if !active.from_dispatch_file && active.mode != "SHARED_READ_ONLY" && overlaps_wr {
            return Err(fail(
                format!(
                    "DISPATCH_CONFLICT: worker_root '{wr_canon}' has unresolved progress reservation ({}/{}); reconcile dispatch recovery first",
                    active.task_id, active.agent_id
                ),
                2,
            ));
        }
        if same_wr {
            for (kind, a, b) in [
                ("write-write", &writes, &active.write_paths),
                ("write-read", &writes, &active.read_paths),
                ("read-write", &eff_new_reads, &active.write_paths),
            ] {
                if let Some(hit) = any_path_list_overlaps(a, b, case_insensitive) {
                    return Err(fail(
                        format!(
                            "DISPATCH_CONFLICT: {kind} overlap '{hit}' with active dispatch ({}/{})",
                            active.task_id, active.agent_id
                        ),
                        2,
                    ));
                }
            }
        }
        Ok(())
    };
    for active in active_records {
        active_count += 1;
        if active.task_id == tid {
            return Err(fail(
                format!(
                    "DISPATCH_TASK_ALREADY_ACTIVE: task '{tid}' already has active writer '{}'",
                    active.agent_id
                ),
                2,
            ));
        }
        if mode.is_sequential() || active.mode.is_sequential() {
            return Err(fail(
                format!(
                    "DISPATCH_CONFLICT: sequential exclusivity conflicts with active dispatch ({}/{})",
                    active.task_id, active.agent_id
                ),
                2,
            ));
        }
        let mut claim = EffectiveDispatchClaim::from_dispatch(active);
        if paths_equal_fs(
            &exact_worker_root_path(&active.worker_root),
            &wr_canon,
            case_insensitive,
        ) {
            if claim.mode == "SHARED_READ_ONLY" {
                claim.write_paths.clear();
            } else if claim.write_paths.is_empty() {
                claim.write_paths = disp_plan_opt
                    .as_ref()
                    .and_then(|p| p.tasks.iter().find(|t| t.id == active.task_id))
                    .map(|t| filter_safe_rel_paths(&t.scope))
                    .unwrap_or_default();
            }
            for path in active_dispatch_read_inputs(
                active,
                disp_plan_opt.as_ref(),
                disp_prog_opt.as_ref(),
                &claim.write_paths,
                case_insensitive,
            ) {
                push_unique_str(&mut claim.read_paths, path);
            }
        }
        check_worker_conflict(&claim)?;
    }

    // An isolated writer may not claim a worktree while a verification
    // from this run is still executing there. Distinct roots remain eligible.
    if mode.is_isolated() && verification_claim_conflicts(&run_dir, &wr_canon, case_insensitive)? {
        return Err(fail(
            "DISPATCH_CONFLICT: worker_root reserved by running or abandoned verification",
            2,
        ));
    }

    // A08: Enforce cross-run and cross-namespace (`ship` + `research-ship`) worktree exclusivity.
    let cur_ns = layout
        .ns_dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("ship");
    for other_ns in ["ship", "research-ship"] {
        let other_ns_dir = state_root.join(other_ns);
        match fs::symlink_metadata(&other_ns_dir) {
            Ok(m) => {
                if is_reparse_or_symlink_meta(&m) || !m.is_dir() {
                    return Err(fail("DISPATCH_FAIL: unsafe state namespace directory", 1));
                }
            }
            Err(e) if e.kind() == ErrorKind::NotFound => continue,
            Err(e) => {
                return Err(fail(
                    format!("DISPATCH_FAIL: failed inspecting namespace '{other_ns}': {e}"),
                    1,
                ));
            }
        }
        let other_runs_dir = other_ns_dir.join("runs");
        let other_cur_dir = other_ns_dir.join("current");
        let mut live_owner_by_run: HashMap<String, String> = HashMap::new();
        match fs::symlink_metadata(&other_cur_dir) {
            Ok(cm) => {
                if is_reparse_or_symlink_meta(&cm) || !cm.is_dir() {
                    return Err(fail("DISPATCH_FAIL: unsafe current pointers directory", 1));
                }
                let entries = fs::read_dir(&other_cur_dir).map_err(|e| {
                    fail(
                        format!("DISPATCH_FAIL: failed reading current pointers: {e}"),
                        1,
                    )
                })?;
                for entry_res in entries {
                    let entry = entry_res.map_err(|e| {
                        fail(
                            format!("DISPATCH_FAIL: failed reading pointer entry: {e}"),
                            1,
                        )
                    })?;
                    let p = entry.path();
                    let Some(fname) = p.file_name().and_then(|n| n.to_str()) else {
                        return Err(fail(
                            "DISPATCH_FAIL: invalid filename in current pointers directory",
                            1,
                        ));
                    };
                    if is_ignored_pointer_filename(fname) {
                        continue;
                    }
                    let pm = match fs::symlink_metadata(&p) {
                        Ok(m) => m,
                        Err(e) if e.kind() == ErrorKind::NotFound => continue,
                        Err(e) => {
                            return Err(fail(
                                format!(
                                    "DISPATCH_FAIL: failed inspecting current pointer '{fname}': {e}"
                                ),
                                1,
                            ));
                        }
                    };
                    if is_reparse_or_symlink_meta(&pm) || !pm.is_file() {
                        return Err(fail(
                            format!("DISPATCH_FAIL: unsafe current pointer '{fname}'"),
                            1,
                        ));
                    }
                    let Some((ptr_rid, ptr_wt_opt)) = read_current_pointer(&p) else {
                        if !p.exists() {
                            continue;
                        }
                        return Err(fail(
                            format!("DISPATCH_FAIL: unreadable or empty current pointer '{fname}'"),
                            1,
                        ));
                    };
                    if !valid_run_id(&ptr_rid) {
                        return Err(fail(
                            format!(
                                "DISPATCH_FAIL: corrupt current pointer '{fname}' -> '{ptr_rid}'"
                            ),
                            1,
                        ));
                    }
                    let other_is_research = other_ns.eq_ignore_ascii_case("research-ship");
                    let ptr_run_dir = other_runs_dir.join(&ptr_rid);
                    let retain_offline = ptr_wt_opt.as_deref().is_some_and(|ptr_wt| {
                        is_worktree_missing(ptr_wt)
                            && run_requires_owner_retention(
                                &ptr_run_dir,
                                other_is_research,
                                Some(ptr_wt),
                            )
                    });
                    if let Some(ref ptr_wt) = ptr_wt_opt {
                        if !is_worktree_missing(ptr_wt) || retain_offline {
                            live_owner_by_run
                                .insert(crate::guard::paths::run_id_key(&ptr_rid), ptr_wt.clone());
                        }
                    }
                    if other_ns.eq_ignore_ascii_case(cur_ns)
                        && crate::guard::paths::run_id_eq(&ptr_rid, &target_run_id)
                    {
                        continue;
                    }
                    let overlaps_ptr = if let Some(ptr_wt) = ptr_wt_opt {
                        if is_worktree_missing(&ptr_wt) && !retain_offline {
                            continue;
                        }
                        let ptr_wr = exact_worker_root_path(&ptr_wt);
                        paths_equal_fs(&ptr_wr, &wr_canon, case_insensitive)
                            || test_worktree_root_overlap(&wr_canon, &ptr_wr, case_insensitive)
                    } else {
                        fname == worktree_key_for_wt(Path::new(&wr_canon))
                    };
                    match fs::symlink_metadata(&ptr_run_dir) {
                        Ok(rm) => {
                            if is_reparse_or_symlink_meta(&rm) || !rm.is_dir() {
                                return Err(fail(
                                    format!(
                                        "DISPATCH_FAIL: unsafe run directory '{ptr_rid}' referenced by pointer '{fname}'"
                                    ),
                                    1,
                                ));
                            }
                            if overlaps_ptr
                                && !mode.is_read_only()
                                && !is_run_completed_idle(&ptr_run_dir)
                            {
                                return Err(fail(
                                    format!(
                                        "DISPATCH_CONFLICT: worker_root '{wr_canon}' actively owns live run '{ptr_rid}' ({other_ns})"
                                    ),
                                    2,
                                ));
                            }
                        }
                        Err(e) if e.kind() == ErrorKind::NotFound => {
                            if overlaps_ptr && !mode.is_read_only() {
                                return Err(fail(
                                    format!(
                                        "DISPATCH_FAIL: current pointer '{fname}' references missing run '{ptr_rid}'"
                                    ),
                                    1,
                                ));
                            }
                        }
                        Err(e) => {
                            return Err(fail(
                                format!(
                                    "DISPATCH_FAIL: failed inspecting run '{ptr_rid}' referenced by pointer '{fname}': {e}"
                                ),
                                1,
                            ));
                        }
                    }
                }
            }
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => {
                return Err(fail(
                    format!("DISPATCH_FAIL: failed inspecting current pointers directory: {e}"),
                    1,
                ));
            }
        }

        match fs::symlink_metadata(&other_runs_dir) {
            Ok(m) => {
                if is_reparse_or_symlink_meta(&m) || !m.is_dir() {
                    return Err(fail("DISPATCH_FAIL: unsafe runs directory", 1));
                }
                let entries = fs::read_dir(&other_runs_dir).map_err(|e| {
                    fail(
                        format!("DISPATCH_FAIL: failed reading runs directory: {e}"),
                        1,
                    )
                })?;
                for entry_res in entries {
                    let entry = entry_res.map_err(|e| {
                        fail(format!("DISPATCH_FAIL: failed reading run entry: {e}"), 1)
                    })?;
                    let other_path = entry.path();
                    let Some(other_rid) = other_path.file_name().and_then(|n| n.to_str()) else {
                        continue;
                    };
                    if !valid_run_id(other_rid)
                        || (other_ns.eq_ignore_ascii_case(cur_ns)
                            && crate::guard::paths::run_id_eq(other_rid, &target_run_id))
                    {
                        continue;
                    }
                    let meta = match fs::symlink_metadata(&other_path) {
                        Ok(m) => m,
                        Err(e) if e.kind() == ErrorKind::NotFound => continue,
                        Err(e) => {
                            return Err(fail(
                                format!("DISPATCH_FAIL: failed inspecting run '{other_rid}': {e}"),
                                1,
                            ));
                        }
                    };
                    if is_reparse_or_symlink_meta(&meta) || !meta.is_dir() {
                        return Err(fail(
                            format!("DISPATCH_FAIL: unsafe sibling run directory '{other_rid}'"),
                            1,
                        ));
                    }
                    if !mode.is_read_only()
                        && verification_claim_conflicts(&other_path, &wr_canon, case_insensitive)?
                    {
                        return Err(fail("DISPATCH_CONFLICT: worker_root reserved by running or abandoned verification", 2));
                    }
                    let owner_hint = live_owner_by_run
                        .get(&crate::guard::paths::run_id_key(other_rid))
                        .map(String::as_str);
                    let state = collect_run_reservation_state(
                        &other_path,
                        other_ns == "research-ship",
                        owner_hint,
                        "DISPATCH_FAIL",
                    )?;
                    for claim in &state.effective_records {
                        check_worker_conflict(claim)?;
                    }
                }
            }
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => {
                return Err(fail(
                    format!("DISPATCH_FAIL: failed inspecting runs directory: {e}"),
                    1,
                ));
            }
        }
    }

    let other_plan_name = if is_research {
        "master-plan.md"
    } else {
        "research-plan.md"
    };
    let has_other_plan = !matches!(
        fs::symlink_metadata(run_dir.join(other_plan_name)),
        Err(e) if e.kind() == ErrorKind::NotFound
    );
    check_dispatch_recovery(
        &run_dir,
        is_research,
        &dispatches,
        Some(disp_raw_prog_opt.as_ref().or(disp_prog_opt.as_ref())),
        (!has_other_plan)
            .then_some(disp_plan_opt.as_ref())
            .flatten(),
        case_insensitive,
    )?;
    if let Some(ref prog) = disp_prog_opt {
        for row in prog.rows.iter().filter(|r| r.id == tid) {
            let cp_status = row.checkpoint_status();
            let int_state = row.integration_state();
            let ts = TaskState::from_checkpoint(&cp_status, int_state.as_ref());
            if !ts.admits_new_dispatch() {
                let reason = if IntegrationState::is_contradictory_for_status(
                    &cp_status,
                    int_state.as_ref(),
                ) {
                    "CONTRADICTORY_CHECKPOINT_INTEGRATION"
                } else {
                    ts.checkpoint_blocker().unwrap_or("INVALID_TASK_STATUS")
                };
                return Err(fail(
                    format!(
                        "DISPATCH_BLOCKED: task '{tid}' cannot be dispatched in checkpoint state ({reason}); reset or recover checkpoint first"
                    ),
                    2,
                ));
            }
        }
    }
    // Admission is only a preview. Recheck the run's cap under the reservation lock.
    let cfg = crate::config::resolve_config(Some(&wt_root), None, &[]).config;
    let max_concurrency = super::wave::resolve_wave_concurrency(0, &cfg, "DISPATCH_FAIL")?;
    if active_count >= max_concurrency as usize {
        return Err(fail(
            format!("DISPATCH_CAPACITY_EXHAUSTED: active={active_count} max={max_concurrency}"),
            2,
        ));
    }

    let (disp_path, allocated_seq, allocated_attempt_id, rec_run_id) =
        if schema_mode == RunSchemaMode::AttemptAwareV2 {
            let hwm = read_attempt_seq_hwm(&run_dir)?.unwrap_or(0);
            let max_existing = dispatches
                .iter()
                .filter_map(|r| r.attempt_seq)
                .max()
                .unwrap_or(0);
            let next_seq = hwm
                .max(max_existing)
                .checked_add(1)
                .ok_or_else(|| fail("DISPATCH_FAIL: attempt_seq overflow", 1))?;
            let att_id = DispatchAttemptId::new(tid, next_seq)?.as_string();
            let path = disp_dir.join(dispatch_filename_for_attempt(tid, next_seq, aid));
            if path.exists() {
                return Err(fail(
                    format!("DISPATCH_FAIL: dispatch record already exists for {att_id}"),
                    1,
                ));
            }
            (path, Some(next_seq), att_id, target_run_id.clone())
        } else {
            (legacy_disp_path, None, String::new(), String::new())
        };

    let rec = DispatchRecord {
        file_path: disp_path.clone(),
        run_id: rec_run_id,
        attempt_seq: allocated_seq,
        attempt_id: allocated_attempt_id.clone(),
        state: DispatchState::Active,
        task_id: tid.to_string(),
        agent_id: aid.to_string(),
        dispatch_plan_version: pv.to_string(),
        dispatch_fingerprint: fp.to_string(),
        mode,
        worker_root: wr_canon,
        base_sha,
        write_paths: writes,
        read_paths: reads,
        read_snapshot: Some(eff_new_reads),
        stage,
        recorded_at_utc: format_utc_iso8601_now(),
        exited_at_utc: String::new(),
    };

    let record = serialize_dispatch_record(&rec)?;
    // Exit replaces the two "none" fields with a timestamp and an outcome.
    let exit_growth = rec.recorded_at_utc.len() + "completed".len() - 2 * "none".len();
    if (record.len() + exit_growth) as u64 > MAX_CHECKPOINT_BYTES {
        return Err(fail(
            "DISPATCH_FAIL: dispatch record exceeds max size limit",
            1,
        ));
    }
    fs::create_dir_all(&disp_dir)
        .map_err(|e| fail(format!("DISPATCH_FAIL: create dir failed: {e}"), 1))?;
    if let Some(seq) = allocated_seq {
        // Persist monotonic high-water sequence at `{RUN_DIR}/.attempt-seq` BEFORE writing the
        // dispatch file so interrupted writes never reuse an issued attempt_seq (F03) while
        // keeping `{RUN_DIR}/dispatches/` strictly pure `*.dispatch` records.
        write_atomic_lf(&run_dir.join(ATTEMPT_SEQ_FILENAME), &format!("{seq}\n"))?;
    }
    write_atomic_lf(&disp_path, &record)?;
    let out_msg = if let Some(seq) = allocated_seq {
        format!(
            "DISPATCH_RECORDED: run_id={target_run_id} task={tid} agent={aid} attempt_seq={seq} attempt_id={allocated_attempt_id} mode={} version={pv} fp={fp}",
            mode.as_str()
        )
    } else {
        format!(
            "DISPATCH_RECORDED: run_id={target_run_id} task={tid} agent={aid} mode={} version={pv} fp={fp}",
            mode.as_str()
        )
    };
    Ok((out_msg, 0))
}

fn apply_approach_file_to_row(
    row: &mut ParsedProgressRow,
    raw: &str,
    seen_keys: &mut HashMap<(String, String), String>,
    malformed_reasons: &mut Vec<String>,
) {
    for line in raw.lines() {
        if line.trim_start().starts_with("## ") {
            break;
        }
        if let Some((k, v)) = line
            .trim()
            .strip_prefix("- ")
            .and_then(|r| r.split_once(':'))
        {
            crate::guard::paths::apply_approach_bullet_checked(
                row,
                k,
                v,
                seen_keys,
                malformed_reasons,
            );
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct FileStamp {
    rel: String,
    exists: bool,
    len: u64,
    mtime_nanos: u128,
}

fn stat_file_stamp(rel: String, path: &Path) -> Result<FileStamp, B3Error> {
    match fs::symlink_metadata(path) {
        Ok(m) if is_reparse_or_symlink_meta(&m) => {
            Err(fail(format!("STATE_UNSAFE: symlink artifact '{rel}'"), 2))
        }
        Ok(m) => Ok(FileStamp {
            rel,
            exists: true,
            len: m.len(),
            mtime_nanos: m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_nanos()),
        }),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(FileStamp {
            rel,
            exists: false,
            len: 0,
            mtime_nanos: 0,
        }),
        Err(e) => Err(fail(format!("RUN_CHECK_FAIL: stat '{rel}': {e}"), 1)),
    }
}

fn collect_dir_stamps(base: &Path, prefix: &str, out: &mut Vec<FileStamp>) -> Result<(), B3Error> {
    collect_dir_stamps_depth(base, prefix, 0, out)
}

fn collect_dir_stamps_depth(
    base: &Path,
    prefix: &str,
    depth: usize,
    out: &mut Vec<FileStamp>,
) -> Result<(), B3Error> {
    const MAX_DIR_STAMP_DEPTH: usize = 3;
    const MAX_DIR_STAMP_ENTRIES: usize = 4096;
    match fs::symlink_metadata(base) {
        Ok(m) if !is_reparse_or_symlink_meta(&m) && m.is_dir() => {}
        Ok(_) => return Err(fail(format!("STATE_UNSAFE: unsafe dir '{prefix}'"), 2)),
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(fail(format!("RUN_CHECK_FAIL: read dir '{prefix}': {e}"), 1)),
    }
    let mut entries: Vec<PathBuf> = Vec::new();
    for entry_res in fs::read_dir(base).map_err(|e| fail(format!("RUN_CHECK_FAIL: {e}"), 1))? {
        let entry = entry_res
            .map_err(|e| fail(format!("RUN_CHECK_FAIL: read entry in '{prefix}': {e}"), 1))?;
        entries.push(entry.path());
    }
    entries.sort();
    for p in entries {
        let Some(os_name) = p.file_name() else {
            continue;
        };
        let name = os_name.to_string_lossy();
        if name.starts_with('.') || name.contains(".tmp.") {
            continue;
        }
        let rel = format!("{prefix}/{name}");
        let meta = match fs::symlink_metadata(&p) {
            Ok(m) if is_reparse_or_symlink_meta(&m) => {
                return Err(fail(format!("STATE_UNSAFE: symlink artifact '{rel}'"), 2));
            }
            Ok(m) => m,
            Err(e) if e.kind() == ErrorKind::NotFound => continue,
            Err(e) => return Err(fail(format!("RUN_CHECK_FAIL: stat '{rel}': {e}"), 1)),
        };
        if out.len() >= MAX_DIR_STAMP_ENTRIES {
            return Err(fail(
                format!("STATE_UNSAFE: artifact stamp entry limit exceeded at '{rel}'"),
                2,
            ));
        }
        out.push(FileStamp {
            rel: rel.clone(),
            exists: true,
            len: meta.len(),
            mtime_nanos: meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_nanos()),
        });
        if meta.is_dir() {
            if depth + 1 >= MAX_DIR_STAMP_DEPTH {
                return Err(fail(
                    format!(
                        "STATE_UNSAFE: nested artifact directory depth limit exceeded at '{rel}'"
                    ),
                    2,
                ));
            }
            collect_dir_stamps_depth(&p, &rel, depth + 1, out)?;
        }
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct RunSnapshotStamp {
    live_head: String,
    stamps: Vec<FileStamp>,
    active_verify_claims: Vec<(String, String)>,
}

fn read_head_sha_pure_fs(git_dir: &Path, common_dir: &Path) -> Option<String> {
    let head_path = git_dir.join("HEAD");
    let head_raw = read_small_nonlink_file(&head_path)?;
    let trimmed = head_raw.trim();
    if is_hex40(trimmed) {
        return Some(trimmed.to_ascii_lowercase());
    }
    let ref_rel = trimmed.strip_prefix("ref:")?.trim();
    if ref_rel.is_empty()
        || ref_rel.starts_with('/')
        || ref_rel.contains('\\')
        || ref_rel.split('/').any(|s| s == ".." || s == ".")
        || crate::fs::has_control_chars(ref_rel)
    {
        return None;
    }
    let loose_in_git = git_dir.join(ref_rel.replace('/', std::path::MAIN_SEPARATOR_STR));
    let loose_in_common = common_dir.join(ref_rel.replace('/', std::path::MAIN_SEPARATOR_STR));
    let ref_raw = read_small_nonlink_file(&loose_in_git)
        .or_else(|| read_small_nonlink_file(&loose_in_common))?;
    let sha = ref_raw.trim();
    is_hex40(sha).then(|| sha.to_ascii_lowercase())
}

fn capture_run_snapshot_stamp_with_head(
    wt_root: &Path,
    git_dir: Option<&Path>,
    common_dir: Option<&Path>,
    known_head: Option<&str>,
    run_dir: &Path,
    plan_file: &Path,
    ev_index_file: &Path,
) -> Result<RunSnapshotStamp, B3Error> {
    let live_head = match known_head {
        Some(h) if is_hex40(h) => h.to_string(),
        _ => match git_dir
            .zip(common_dir)
            .and_then(|(g, c)| read_head_sha_pure_fs(g, c))
        {
            Some(h) => h,
            None => try_rev_parse_commit(wt_root, "HEAD")?
                .ok_or_else(|| fail("RUN_CHECK_FAIL: unborn or invalid HEAD", 1))?,
        },
    };
    let sibling_plan_name =
        if plan_file.file_name().and_then(|n| n.to_str()) == Some("research-plan.md") {
            "master-plan.md"
        } else {
            "research-plan.md"
        };
    let mut stamps = vec![
        stat_file_stamp("progress.md".into(), &run_dir.join("progress.md"))?,
        stat_file_stamp("plan".into(), plan_file)?,
        stat_file_stamp(
            format!("sibling-plan:{sibling_plan_name}"),
            &run_dir.join(sibling_plan_name),
        )?,
        stat_file_stamp("evidence-index.md".into(), ev_index_file)?,
        stat_file_stamp("findings.md".into(), &run_dir.join("findings.md"))?,
        stat_file_stamp(
            RUN_SCHEMA_FILENAME.into(),
            &run_dir.join(RUN_SCHEMA_FILENAME),
        )?,
        stat_file_stamp(
            ATTEMPT_SEQ_FILENAME.into(),
            &run_dir.join(ATTEMPT_SEQ_FILENAME),
        )?,
    ];
    collect_review_loop_stamps(run_dir, &mut stamps)?;
    for dir in ["dispatches", "evidence", "approach"] {
        collect_dir_stamps(&run_dir.join(dir), dir, &mut stamps)?;
    }
    Ok(RunSnapshotStamp {
        live_head,
        stamps,
        active_verify_claims: super::verify::active_verification_claims(run_dir)?,
    })
}

fn collect_review_ledgers(
    dir: &Path,
    rel_prefix: &str,
    depth: usize,
    reject_unsafe: bool,
    out: &mut Vec<(String, PathBuf)>,
) -> Result<(), String> {
    let mut entries: Vec<PathBuf> = fs::read_dir(dir)
        .map_err(|e| format!("RUN_CHECK_FAIL: read dir {rel_prefix}: {e}"))?
        .filter_map(|e| e.ok().map(|x| x.path()))
        .collect();
    entries.sort();
    for entry in entries {
        let Some(name) = entry.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if name.starts_with('.') || name.contains(".tmp.") {
            continue;
        }
        let rel = format!("{rel_prefix}/{name}");
        let m = match fs::symlink_metadata(&entry) {
            Ok(m) => m,
            Err(e) if !reject_unsafe && e.kind() == ErrorKind::NotFound => continue,
            Err(e) => return Err(format!("RUN_CHECK_FAIL: cannot inspect {rel}: {e}")),
        };
        if is_reparse_or_symlink_meta(&m) {
            if reject_unsafe {
                return Err(format!("RUN_CHECK_FAIL: {rel} is unsafe"));
            }
            continue;
        }
        if m.is_file() {
            if is_ledger_file_name(name) {
                out.push((rel, entry));
            }
        } else if m.is_dir() && depth < 3 && is_safe_ledger_slug(name) {
            collect_review_ledgers(&entry, &rel, depth + 1, reject_unsafe, out)?;
        }
    }
    Ok(())
}

fn collect_review_loop_stamps(run_dir: &Path, out: &mut Vec<FileStamp>) -> Result<(), B3Error> {
    let review_dir = run_dir.join("review-loop");
    out.push(stat_file_stamp(
        "review-loop/active-ledger".into(),
        &review_dir.join("active-ledger"),
    )?);
    out.push(stat_file_stamp(
        "review-loop/ledger.md".into(),
        &review_dir.join("ledger.md"),
    )?);
    match fs::symlink_metadata(&review_dir) {
        Ok(m) if !is_reparse_or_symlink_meta(&m) && m.is_dir() => {
            let mut found = Vec::new();
            collect_review_ledgers(&review_dir, "review-loop", 0, false, &mut found)
                .map_err(|msg| fail(msg, 1))?;
            for (rel, path) in found {
                if !rel.eq_ignore_ascii_case("review-loop/ledger.md") {
                    out.push(stat_file_stamp(rel, &path)?);
                }
            }
        }
        Ok(_) => return Err(fail("STATE_UNSAFE: unsafe dir 'review-loop'", 2)),
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => {
            return Err(fail(
                format!("RUN_CHECK_FAIL: inspect dir 'review-loop': {e}"),
                1,
            ))
        }
    }
    Ok(())
}

fn is_ledger_file_name(leaf: &str) -> bool {
    let lower = leaf.to_ascii_lowercase();
    lower == "ledger.md" || (lower.starts_with("review-ledger") && lower.ends_with(".md"))
}

fn is_safe_ledger_slug(slug: &str) -> bool {
    !slug.is_empty()
        && slug != "."
        && slug != ".."
        && !slug.starts_with('.')
        && slug
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

fn resolve_active_review_ledger(review_dir: &Path) -> Result<Option<PathBuf>, String> {
    match fs::symlink_metadata(review_dir) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("RUN_CHECK_FAIL: cannot inspect review-loop: {e}")),
        Ok(m) if is_reparse_or_symlink_meta(&m) || !m.is_dir() => {
            return Err("RUN_CHECK_FAIL: review-loop is not a safe directory".to_string());
        }
        Ok(_) => {}
    }

    let pointer = review_dir.join("active-ledger");
    let mut missing_pointer_rel: Option<String> = None;
    match fs::symlink_metadata(&pointer) {
        Ok(_) => {
            let raw =
                read_nonlink_file_checked(&pointer, "review-loop/active-ledger", "RUN_CHECK_FAIL")
                    .map_err(|e| e.message)?;
            let rel = raw.trim();
            if rel.is_empty()
                || rel.starts_with('/')
                || rel.contains('\\')
                || has_control_chars(rel)
            {
                return Err(
                    "RUN_CHECK_FAIL: review-loop/active-ledger pointer has invalid path"
                        .to_string(),
                );
            }
            let segs: Vec<&str> = rel.split('/').collect();
            let valid_segs = (1..=4).contains(&segs.len())
                && segs.last().is_some_and(|leaf| is_ledger_file_name(leaf))
                && segs[..segs.len() - 1]
                    .iter()
                    .all(|slug| is_safe_ledger_slug(slug));
            if !valid_segs {
                return Err(
                    "RUN_CHECK_FAIL: review-loop/active-ledger pointer has invalid depth or ledger name"
                        .to_string(),
                );
            }
            let mut cur_dir = review_dir.to_path_buf();
            let mut parent_ok = true;
            for slug in &segs[..segs.len() - 1] {
                cur_dir = cur_dir.join(slug);
                match fs::symlink_metadata(&cur_dir) {
                    Ok(m) if !is_reparse_or_symlink_meta(&m) && m.is_dir() => {}
                    Err(e) if e.kind() == ErrorKind::NotFound => {
                        parent_ok = false;
                        break;
                    }
                    _ => {
                        return Err(format!(
                            "RUN_CHECK_FAIL: active-ledger target directory '{slug}' unsafe"
                        ));
                    }
                }
            }
            let candidate = cur_dir.join(segs[segs.len() - 1]);
            if parent_ok {
                match fs::symlink_metadata(&candidate) {
                    Ok(m) if !is_reparse_or_symlink_meta(&m) && m.is_file() => {
                        open_nonlink_file_checked(
                            &candidate,
                            &format!("review-loop/{rel}"),
                            "RUN_CHECK_FAIL",
                        )
                        .map_err(|e| e.message)?;
                        return Ok(Some(candidate));
                    }
                    Err(e) if e.kind() == ErrorKind::NotFound => {
                        missing_pointer_rel = Some(rel.to_string());
                    }
                    _ => {
                        return Err(format!(
                            "RUN_CHECK_FAIL: active-ledger target 'review-loop/{rel}' is unsafe"
                        ));
                    }
                }
            } else {
                missing_pointer_rel = Some(rel.to_string());
            }
        }
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => {
            return Err(format!(
                "RUN_CHECK_FAIL: cannot inspect review-loop/active-ledger: {e}"
            ));
        }
    }

    let mut found = Vec::new();
    collect_review_ledgers(review_dir, "review-loop", 0, true, &mut found)?;
    let mut candidates: Vec<PathBuf> = found.into_iter().map(|(_, p)| p).collect();

    if let Some(rel) = missing_pointer_rel {
        if candidates.is_empty() {
            return Ok(None);
        }
        return Err(format!(
            "RUN_CHECK_FAIL: active-ledger target 'review-loop/{rel}' missing while other ledgers exist"
        ));
    }

    match candidates.len() {
        0 => Ok(None),
        1 => {
            let only = candidates.remove(0);
            open_nonlink_file_checked(&only, "review-loop ledger", "RUN_CHECK_FAIL")
                .map_err(|e| e.message)?;
            Ok(Some(only))
        }
        _ => Err(
            "RUN_CHECK_FAIL: ambiguous review-loop ledgers without review-loop/active-ledger pointer"
                .to_string(),
        ),
    }
}

#[cfg(test)]
fn capture_run_snapshot_stamp(
    wt_root: &Path,
    run_dir: &Path,
    plan_file: &Path,
    ev_index_file: &Path,
) -> Result<RunSnapshotStamp, B3Error> {
    capture_run_snapshot_stamp_with_head(
        wt_root,
        None,
        None,
        None,
        run_dir,
        plan_file,
        ev_index_file,
    )
}

fn collect_historical_artifacts(run_dir: &Path, dispatches: &[DispatchRecord]) -> Vec<String> {
    let mut out = Vec::new();
    for sub in ["history", "archive"] {
        let dir = run_dir.join(sub);
        if dir.is_dir() && !is_reparse_or_symlink(&dir) {
            if let Ok(rd) = fs::read_dir(&dir) {
                for ent in rd.flatten() {
                    if let Some(name) = ent.file_name().to_str() {
                        out.push(format!("{sub}/{name}"));
                    }
                }
            }
        }
    }
    for d in dispatches.iter().filter(|d| !d.state.is_active()) {
        if let Some(leaf) = d.file_path.file_name().and_then(|n| n.to_str()) {
            out.push(format!(
                "dispatches/{leaf}:exited({})",
                d.state.wire_exit_outcome()
            ));
        }
    }
    sort_ordinal(out, false)
}

fn parse_host_workers(raw: &str) -> Result<HashMap<String, HostWorkerState>, B3Error> {
    let mut map = HashMap::new();
    let t = raw.trim();
    if t.is_empty() || t == "none" {
        return Ok(map);
    }
    for item in split_csv_list(t) {
        let (k, v) = item.split_once('=').ok_or_else(|| {
            fail(
                format!("RUN_CHECK_FAIL: invalid --host-workers entry '{item}'"),
                1,
            )
        })?;
        let key = k.trim();
        if key.is_empty() {
            return Err(fail("RUN_CHECK_FAIL: empty worker id in --host-workers", 1));
        }
        let st = match v.trim().to_ascii_lowercase().as_str() {
            "running" | "active" => HostWorkerState::Running,
            "exited" | "done" | "stopped" | "completed" => HostWorkerState::Exited,
            "failed" | "crashed" | "killed" | "cancelled" | "aborted" | "error" => {
                HostWorkerState::Failed
            }
            "unknown" | "unavailable" | "missing" => HostWorkerState::Unavailable,
            other => {
                return Err(fail(
                    format!("RUN_CHECK_FAIL: invalid host worker status '{other}' for '{key}'"),
                    1,
                ));
            }
        };
        map.insert(key.to_string(), st);
    }
    Ok(map)
}

fn lookup_host_state(
    host_map: &HashMap<String, HostWorkerState>,
    task_id: &str,
    agent_id: &str,
) -> HostWorkerState {
    host_map
        .get(&format!("{task_id}:{agent_id}"))
        .or_else(|| host_map.get(agent_id))
        .copied()
        .unwrap_or(HostWorkerState::Unavailable)
}

#[derive(Debug, Clone, Default)]
struct AcceptResultSpec {
    run_id: String,
    task_id: String,
    agent_id: String,
    attempt_id: String,
    attempt_seq: Option<u64>,
    version: String,
    fp: String,
    stage: String,
    worker_root: String,
    mode: String,
}

fn parse_accept_result_spec(raw: &str) -> Result<AcceptResultSpec, B3Error> {
    let mut spec = AcceptResultSpec::default();
    let mut seen: HashMap<&'static str, String> = HashMap::new();
    let body = raw
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or(raw);
    for item in body.split(',').filter(|s| !s.trim().is_empty()) {
        let (k, v) = item.split_once('=').ok_or_else(|| {
            fail(
                format!(
                    "RUN_CHECK_FAIL: invalid --accept-result entry '{}'",
                    item.trim()
                ),
                1,
            )
        })?;
        let key = k.trim();
        let val = if key == "worker_root" {
            v.to_string()
        } else {
            v.trim().to_string()
        };
        let canon = match key {
            "run_id" | "run" => "run_id",
            "task" | "task_id" | "unit" => "task",
            "agent" | "agent_id" | "impl_agent" | "subagent_id" => "agent",
            "attempt_id" | "dispatch_attempt_id" => "attempt_id",
            "attempt_seq" => "attempt_seq",
            "version" | "dispatch_plan_version" => "version",
            "fp" | "fingerprint" | "dispatch_fingerprint" => "fp",
            "stage" | "phase" => "stage",
            "worker_root" => "worker_root",
            "mode" | "exec_mode" => "mode",
            other => {
                return Err(fail(
                    format!("RUN_CHECK_FAIL: unknown --accept-result key '{other}'"),
                    1,
                ));
            }
        };
        let (parsed_seq, check_val) = if canon == "attempt_seq" {
            let seq = parse_canonical_attempt_seq(&val).ok_or_else(|| {
                fail(
                    format!("RUN_CHECK_FAIL: invalid --accept-result attempt_seq '{val}'"),
                    1,
                )
            })?;
            (Some(seq), seq.to_string())
        } else {
            (None, val.clone())
        };
        if let Some(prev) = seen.get(canon) {
            if prev != &check_val {
                return Err(fail(
                    format!(
                        "RUN_CHECK_FAIL: conflicting duplicate --accept-result field '{canon}'"
                    ),
                    1,
                ));
            }
        } else {
            seen.insert(canon, check_val);
        }
        match canon {
            "run_id" => spec.run_id = val,
            "task" => spec.task_id = val,
            "agent" => spec.agent_id = val,
            "attempt_id" => spec.attempt_id = val,
            "attempt_seq" => spec.attempt_seq = parsed_seq,
            "version" => spec.version = val,
            "fp" => spec.fp = val,
            "stage" => spec.stage = val,
            "worker_root" => spec.worker_root = val,
            "mode" => spec.mode = val,
            _ => unreachable!(),
        }
    }
    if !spec.run_id.is_empty() && !valid_run_id(&spec.run_id) {
        return Err(fail(
            format!(
                "RUN_CHECK_FAIL: invalid --accept-result run_id '{}'",
                spec.run_id
            ),
            1,
        ));
    }
    if spec.task_id.is_empty()
        || spec.agent_id.is_empty()
        || spec.version.is_empty()
        || spec.fp.is_empty()
    {
        return Err(fail(
            "RUN_CHECK_FAIL: --accept-result requires task, agent, version, and fp",
            1,
        ));
    }
    if !spec.attempt_id.is_empty() {
        let parsed = DispatchAttemptId::parse(&spec.attempt_id).map_err(|_| {
            fail(
                format!(
                    "RUN_CHECK_FAIL: invalid --accept-result attempt_id '{}'",
                    spec.attempt_id
                ),
                1,
            )
        })?;
        if parsed.task_id != spec.task_id {
            return Err(fail(
                format!(
                    "RUN_CHECK_FAIL: --accept-result attempt_id '{}' does not match task '{}'",
                    spec.attempt_id, spec.task_id
                ),
                1,
            ));
        }
        if let Some(seq) = spec.attempt_seq {
            if seq != parsed.seq {
                return Err(fail(
                    "RUN_CHECK_FAIL: conflicting --accept-result attempt_id and attempt_seq",
                    1,
                ));
            }
        } else {
            spec.attempt_seq = Some(parsed.seq);
        }
        spec.attempt_id = parsed.as_string();
    }
    Ok(spec)
}

fn read_checked_baseline_file(
    wt_root: &Path,
    state_root: &Path,
    raw_path: &str,
    label: &str,
) -> Result<String, B3Error> {
    let trimmed = raw_path.trim();
    if trimmed.is_empty()
        || has_control_chars(trimmed)
        || is_unc_or_network_path(trimmed, Path::new(trimmed))
    {
        return Err(fail(format!("RUN_CHECK_FAIL: invalid {label} path"), 1));
    }
    let is_abs_or_colon = Path::new(trimmed).is_absolute() || trimmed.contains(':');
    let full = if is_abs_or_colon {
        resolve_safe_repo_write_path(state_root, trimmed)
            .map(|(f, _)| f)
            .or_else(|| resolve_safe_repo_write_path(wt_root, trimmed).map(|(f, _)| f))
            .ok_or_else(|| {
                fail(
                    format!("RUN_CHECK_FAIL: {label} escapes repo/state root"),
                    1,
                )
            })?
    } else {
        test_contained_repo_path(wt_root, trimmed)
            .map(|(f, _)| expand_windows_long_existing_prefix(&f))
            .ok_or_else(|| {
                fail(
                    format!("RUN_CHECK_FAIL: {label} escapes repository root"),
                    1,
                )
            })?
    };
    read_nonlink_file_checked(&full, label, "RUN_CHECK_FAIL")
}

fn is_claim_blocked(status: &str, class: &str) -> bool {
    let s = status.trim().to_ascii_uppercase();
    let c = class.trim().to_ascii_lowercase();
    matches!(
        s.as_str(),
        "WITHHELD" | "DISPUTED" | "UNRESOLVED" | "CONFLICTING" | "BLOCKED"
    ) || matches!(c.as_str(), "unverified" | "conflicting")
}

/// Validates worktree health with run-context hints when a run exists or is requested,
/// falling back to standalone health checks when no active run exists (`--run-id` omitted).
pub fn check_worktree_health(
    repo_root_raw: &str,
    namespace: &str,
    run_id: &str,
    format: &str,
) -> Result<(String, i32), B3Error> {
    let fmt = format.trim();
    if !fmt.is_empty() && !fmt.eq_ignore_ascii_case("compact") && !fmt.eq_ignore_ascii_case("json")
    {
        return Err(fail(
            format!("WORKTREE_FAIL: invalid --format '{format}' (expected compact|json)"),
            1,
        ));
    }
    let Some(tgt) = resolve_run_target(
        repo_root_raw,
        namespace,
        run_id,
        "WORKTREE_FAIL",
        true,
        "RESOLVE_FAIL: run not found",
    )?
    else {
        if let Ok(wt_root) = normalize_repo_root(repo_root_raw).and_then(|r| checked_wt_root(&r)) {
            if wt_root.join(".git").exists() {
                let state_root = resolve_repo_state_root_for_wt(&wt_root)?;
                let mut hints_map: BTreeMap<String, KnownWorktreeHint> = BTreeMap::new();
                collect_repo_wide_active_worktree_hints(
                    &state_root,
                    &wt_root,
                    None,
                    None,
                    &mut hints_map,
                )?;
                if !hints_map.is_empty() {
                    let hints: Vec<KnownWorktreeHint> = hints_map.into_values().collect();
                    let report = inspect_worktrees_health(repo_root_raw, &hints, &[])?;
                    return Ok(format_worktree_health_report(&report, fmt));
                }
            }
        }
        return run_health_standalone(repo_root_raw, fmt);
    };
    let hints = build_worktree_hints_for_run(
        &tgt.layout,
        &tgt.wt_root,
        &tgt.run_dir,
        &tgt.run_id,
        None,
        None,
        None,
        &[],
        None,
    )?;
    let scoped = if hints.2.is_empty() {
        Vec::new()
    } else {
        vec![ScopedDirtyIgnore {
            worktree_root: Some(hints.1.as_str()),
            paths: &hints.2,
        }]
    };
    let report = inspect_worktrees_health_scoped(repo_root_raw, &hints.0, &scoped)?;
    Ok(format_worktree_health_report(&report, fmt))
}

fn row_has_unintegrated_commits(
    row: &ParsedProgressRow,
    repo_wt: &Path,
    owner_head: &str,
    owner_root: &str,
    case_ins: bool,
    anc_cache: &mut HashMap<(String, String), bool>,
) -> Result<bool, B3Error> {
    if !matches!(
        IntegrationState::effective_for_status(
            &row.checkpoint_status(),
            row.integration_state().as_ref(),
        ),
        Some(IntegrationState::Integrated)
    ) {
        return Ok(false);
    }
    let real_shas: Vec<&str> = row
        .commit_shas
        .iter()
        .map(String::as_str)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("none"))
        .collect();
    if real_shas.is_empty() {
        let mode_opt = DispatchMode::parse_ci(&row.mode);
        let isolated = mode_opt.is_some_and(DispatchMode::is_isolated)
            || (mode_opt.is_none()
                && !owner_root.is_empty()
                && is_safe_abs_worker_root(&row.worker_root)
                && !paths_equal_fs(
                    &exact_worker_root_path(&row.worker_root),
                    owner_root,
                    case_ins,
                ));
        return Ok(isolated);
    }
    for sha in &real_shas {
        if !is_hex40(sha)
            || owner_head.is_empty()
            || !cached_is_ancestor(repo_wt, sha, owner_head, anc_cache)?
        {
            return Ok(true);
        }
    }
    Ok(false)
}

fn worktree_hint_entry<'a>(
    map: &'a mut BTreeMap<String, KnownWorktreeHint>,
    root: &str,
) -> &'a mut KnownWorktreeHint {
    let root_canon = exact_worker_root_path(root);
    let root_owned = if root_canon.is_empty() {
        root.to_string()
    } else {
        root_canon
    };
    map.entry(normalize_key_case(&root_owned))
        .or_insert_with(|| KnownWorktreeHint {
            root: root_owned,
            tasks_all_integrated: true,
            ..Default::default()
        })
}

fn collect_repo_wide_active_worktree_hints(
    state_root: &Path,
    repo_wt: &Path,
    target_ns_and_run: Option<(&str, &str)>,
    case_ins_opt: Option<bool>,
    hints_map: &mut BTreeMap<String, KnownWorktreeHint>,
) -> Result<(), B3Error> {
    let fallback_head = resolve_safe_worktree_identity(
        &repo_wt.to_string_lossy(),
        "missing_repo_root",
        "not_a_git_repo",
        true,
    )
    .map(|id| id.head)
    .unwrap_or_default();
    let mut anc_cache: HashMap<(String, String), bool> = HashMap::new();
    let mut registered_linked_wts: Option<Vec<String>> = None;
    let mut repo_case_ins_cache: Option<bool> = case_ins_opt;
    for ns in ["ship", "research-ship"] {
        let ns_dir = state_root.join(ns);
        match fs::symlink_metadata(&ns_dir) {
            Ok(m) => {
                if is_reparse_or_symlink_meta(&m) || !m.is_dir() {
                    return Err(fail("WORKTREE_FAIL: unsafe state namespace directory", 1));
                }
            }
            Err(e) if e.kind() == ErrorKind::NotFound => continue,
            Err(e) => {
                return Err(fail(
                    format!("WORKTREE_FAIL: failed inspecting namespace '{ns}': {e}"),
                    1,
                ));
            }
        }
        let is_research_ns = ns.eq_ignore_ascii_case("research-ship");
        let runs_dir = ns_dir.join("runs");
        let cur_dir = ns_dir.join("current");
        let mut live_owner_by_run: HashMap<String, String> = HashMap::new();
        match fs::symlink_metadata(&cur_dir) {
            Ok(cm) => {
                if is_reparse_or_symlink_meta(&cm) || !cm.is_dir() {
                    return Err(fail("WORKTREE_FAIL: unsafe current pointers directory", 1));
                }
                let rd = fs::read_dir(&cur_dir).map_err(|e| {
                    fail(
                        format!("WORKTREE_FAIL: failed reading current pointers: {e}"),
                        1,
                    )
                })?;
                for ent_res in rd {
                    let ent = ent_res.map_err(|e| {
                        fail(
                            format!("WORKTREE_FAIL: failed reading pointer entry: {e}"),
                            1,
                        )
                    })?;
                    let p = ent.path();
                    let Some(fname) = p.file_name().and_then(|n| n.to_str()) else {
                        return Err(fail(
                            "WORKTREE_FAIL: invalid filename in current directory",
                            1,
                        ));
                    };
                    if is_ignored_pointer_filename(fname) {
                        continue;
                    }
                    let pm = match fs::symlink_metadata(&p) {
                        Ok(m) => m,
                        Err(e) if e.kind() == ErrorKind::NotFound => continue,
                        Err(e) => {
                            return Err(fail(
                                format!("WORKTREE_FAIL: failed inspecting pointer '{fname}': {e}"),
                                1,
                            ));
                        }
                    };
                    if is_reparse_or_symlink_meta(&pm) || !pm.is_file() {
                        return Err(fail(
                            format!("WORKTREE_FAIL: unsafe current pointer '{fname}'"),
                            1,
                        ));
                    }
                    let Some((rid, ptr_wt_opt)) = read_current_pointer(&p) else {
                        if !p.exists() {
                            continue;
                        }
                        return Err(fail(
                            format!("WORKTREE_FAIL: unreadable current pointer '{fname}'"),
                            1,
                        ));
                    };
                    if !valid_run_id(&rid) {
                        return Err(fail(
                            format!("WORKTREE_FAIL: corrupt current pointer '{fname}'"),
                            1,
                        ));
                    }
                    if let Some(ptr_wt) = ptr_wt_opt {
                        let rdir = runs_dir.join(&rid);
                        let rdir_exists = match fs::symlink_metadata(&rdir) {
                            Ok(rm) if is_reparse_or_symlink_meta(&rm) || !rm.is_dir() => {
                                return Err(fail(
                                    format!("WORKTREE_FAIL: unsafe run directory '{rid}'"),
                                    1,
                                ));
                            }
                            Ok(_) => true,
                            Err(e) if e.kind() == ErrorKind::NotFound => false,
                            Err(e) => {
                                return Err(fail(
                                    format!("WORKTREE_FAIL: failed inspecting run '{rid}': {e}"),
                                    1,
                                ));
                            }
                        };
                        let missing_wt = is_worktree_missing(&ptr_wt);
                        let retain_offline = missing_wt
                            && run_requires_owner_retention(&rdir, is_research_ns, Some(&ptr_wt));
                        if !missing_wt || retain_offline {
                            live_owner_by_run
                                .insert(crate::guard::paths::run_id_key(&rid), ptr_wt.clone());
                        }
                        let is_target = target_ns_and_run.is_some_and(|(tns, trid)| {
                            ns.eq_ignore_ascii_case(tns)
                                && crate::guard::paths::run_id_eq(&rid, trid)
                        });
                        let protect_owner = if missing_wt {
                            retain_offline
                        } else {
                            is_target || (rdir_exists && !is_run_completed_idle(&rdir))
                        };
                        if protect_owner {
                            let entry = worktree_hint_entry(hints_map, &ptr_wt);
                            entry.has_active_pointer = true;
                            push_unique_str(
                                &mut entry.reasons,
                                "active_current_pointer".to_string(),
                            );
                        }
                    }
                }
            }
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => {
                return Err(fail(
                    format!("WORKTREE_FAIL: failed inspecting current pointers: {e}"),
                    1,
                ));
            }
        }
        match fs::symlink_metadata(&runs_dir) {
            Ok(rm) => {
                if is_reparse_or_symlink_meta(&rm) || !rm.is_dir() {
                    return Err(fail("WORKTREE_FAIL: unsafe runs directory", 1));
                }
                let rd = fs::read_dir(&runs_dir).map_err(|e| {
                    fail(
                        format!("WORKTREE_FAIL: failed reading runs directory: {e}"),
                        1,
                    )
                })?;
                for ent_res in rd {
                    let ent = ent_res.map_err(|e| {
                        fail(format!("WORKTREE_FAIL: failed reading run entry: {e}"), 1)
                    })?;
                    let rdir = ent.path();
                    let Some(rid) = rdir.file_name().and_then(|n| n.to_str()) else {
                        continue;
                    };
                    if !valid_run_id(rid) {
                        continue;
                    }
                    let meta = match fs::symlink_metadata(&rdir) {
                        Ok(m) => m,
                        Err(e) if e.kind() == ErrorKind::NotFound => continue,
                        Err(e) => {
                            return Err(fail(
                                format!("WORKTREE_FAIL: failed inspecting run '{rid}': {e}"),
                                1,
                            ));
                        }
                    };
                    if is_reparse_or_symlink_meta(&meta) || !meta.is_dir() {
                        return Err(fail(
                            format!("WORKTREE_FAIL: unsafe run directory '{rid}'"),
                            1,
                        ));
                    }
                    let disps = load_dispatch_records(&rdir)?;
                    let owner_hint = live_owner_by_run
                        .get(&crate::guard::paths::run_id_key(rid))
                        .map(String::as_str);
                    let prog_file = rdir.join("progress.md");
                    let prog_raw_and_parsed = match fs::symlink_metadata(&prog_file) {
                        Err(e) if e.kind() == ErrorKind::NotFound => None,
                        Err(e) => {
                            return Err(fail(
                                format!("WORKTREE_FAIL: cannot inspect progress.md: {e}"),
                                1,
                            ));
                        }
                        Ok(_) => {
                            let raw = read_nonlink_file_checked(
                                &prog_file,
                                "progress.md",
                                "WORKTREE_FAIL",
                            )?;
                            let parsed = parse_progress_markdown(&raw, is_research_ns);
                            Some((raw, parsed))
                        }
                    };
                    let ci = *repo_case_ins_cache
                        .get_or_insert_with(|| test_repo_case_insensitive(repo_wt));
                    let res_state = collect_run_reservation_state_with_parsed(
                        &rdir,
                        is_research_ns,
                        &disps,
                        Some(prog_raw_and_parsed.as_ref().map(|(_, p)| p)),
                        None,
                        owner_hint,
                        "WORKTREE_FAIL",
                        ci,
                    )?;
                    for claim in &res_state.effective_records {
                        if is_safe_abs_worker_root(&claim.worker_root) {
                            let entry = worktree_hint_entry(hints_map, &claim.worker_root);
                            entry.has_active_dispatch = true;
                            if is_valid_task_id(&claim.task_id) {
                                push_unique_str(&mut entry.owner_tasks, claim.task_id.clone());
                            }
                            let reason = if claim.from_dispatch_file {
                                format!("active_dispatch({})", claim.agent_id)
                            } else {
                                format!("unresolved_reservation({})", claim.agent_id)
                            };
                            push_unique_str(&mut entry.reasons, reason);
                        }
                    }
                    let is_target = target_ns_and_run.is_some_and(|(tns, trid)| {
                        ns.eq_ignore_ascii_case(tns) && crate::guard::paths::run_id_eq(rid, trid)
                    });
                    let is_completed_idle =
                        prog_raw_and_parsed.as_ref().is_some_and(|(raw, parsed)| {
                            read_header_run_status(raw)
                                .ok()
                                .flatten()
                                .is_some_and(|st| is_terminal_run_status(&st))
                                && parsed.malformed_reasons.is_empty()
                                && !res_state.has_active_or_unreconciled_work
                        });
                    let is_active_run = !is_completed_idle;
                    if !is_target {
                        if let Some((_, ref parsed)) = prog_raw_and_parsed {
                            let product_root_ok = !parsed
                                .malformed_reasons
                                .iter()
                                .any(|r| r == "contradictory_header_product_root")
                                && is_safe_abs_worker_root(&parsed.product_root);
                            if is_active_run
                                && res_state.has_active_or_unreconciled_work
                                && product_root_ok
                            {
                                let entry = worktree_hint_entry(hints_map, &parsed.product_root);
                                entry.has_active_pointer = true;
                                push_unique_str(&mut entry.reasons, "active_run_owner".to_string());
                            }
                            let owner_root_norm = live_owner_by_run
                                .get(&crate::guard::paths::run_id_key(rid))
                                .filter(|owt| !is_worktree_missing(owt))
                                .map(|owt| exact_worker_root_path(owt))
                                .or_else(|| {
                                    product_root_ok
                                        .then(|| exact_worker_root_path(&parsed.product_root))
                                })
                                .unwrap_or_else(|| {
                                    exact_worker_root_path(&repo_wt.to_string_lossy())
                                });
                            let owner_head = live_owner_by_run
                                .get(&crate::guard::paths::run_id_key(rid))
                                .filter(|owt| !is_worktree_missing(owt))
                                .and_then(|owt| {
                                    resolve_safe_worktree_identity(
                                        owt,
                                        "missing_repo_root",
                                        "not_a_git_repo",
                                        true,
                                    )
                                    .ok()
                                    .map(|id| id.head)
                                })
                                .unwrap_or_else(|| fallback_head.clone());
                            let case_ins = *repo_case_ins_cache
                                .get_or_insert_with(|| test_repo_case_insensitive(repo_wt));
                            for row in &parsed.rows {
                                if !is_safe_abs_worker_root(&row.worker_root) {
                                    continue;
                                }
                                if !is_active_run {
                                    let reg_roots = match registered_linked_wts.as_deref() {
                                        Some(roots) => roots,
                                        None => {
                                            let loaded =
                                                list_registered_linked_worktree_roots(repo_wt)?;
                                            registered_linked_wts.insert(loaded).as_slice()
                                        }
                                    };
                                    let row_wr_norm = normalize_worktree_root_for_match(
                                        repo_wt,
                                        &row.worker_root,
                                    );
                                    if !reg_roots
                                        .iter()
                                        .any(|reg| paths_equal_fs(&row_wr_norm, reg, case_ins))
                                    {
                                        continue;
                                    }
                                }
                                let cp_status = row.checkpoint_status();
                                let int_state = row.integration_state();
                                let unintegrated = IntegrationState::is_unintegrated_worktree_row(
                                    &cp_status,
                                    int_state.as_ref(),
                                ) || row_has_unintegrated_commits(
                                    row,
                                    repo_wt,
                                    &owner_head,
                                    &owner_root_norm,
                                    case_ins,
                                    &mut anc_cache,
                                )?;
                                if !is_active_run && !unintegrated {
                                    continue;
                                }
                                let entry = worktree_hint_entry(hints_map, &row.worker_root);
                                push_unique_str(&mut entry.owner_tasks, row.id.clone());
                                if is_active_run
                                    && cp_status.is_in_progress()
                                    && !row_has_confirmed_exit(row, parsed, &disps, is_research_ns)
                                {
                                    entry.has_active_dispatch = true;
                                }
                                if unintegrated {
                                    entry.tasks_all_integrated = false;
                                    push_unique_str(
                                        &mut entry.reasons,
                                        format!("unintegrated_task({})", row.id),
                                    );
                                }
                            }
                        }
                    }
                }
            }
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => {
                return Err(fail(
                    format!("WORKTREE_FAIL: failed inspecting runs directory: {e}"),
                    1,
                ));
            }
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn build_worktree_hints_for_run(
    layout: &RunLayout,
    wt_root: &Path,
    run_dir: &Path,
    target_run_id: &str,
    progress_opt: Option<Option<&ParsedProgress>>,
    plan_opt: Option<&CanonicalPlan>,
    dispatches_opt: Option<&[DispatchRecord]>,
    unintegrated_tasks: &[String],
    case_ins_opt: Option<bool>,
) -> Result<(Vec<KnownWorktreeHint>, String, Vec<String>), B3Error> {
    let case_ins = case_ins_opt.unwrap_or_else(|| test_repo_case_insensitive(wt_root));
    let mut hints_map: BTreeMap<String, KnownWorktreeHint> = BTreeMap::new();
    let is_research = layout.ns_dir.file_name().and_then(|n| n.to_str()) == Some("research-ship");
    let owned_progress;
    let (progress, preloaded_progress_for_res): (&ParsedProgress, Option<Option<&ParsedProgress>>) =
        match progress_opt {
            Some(Some(p)) => (p, Some(Some(p))),
            Some(None) => {
                owned_progress = ParsedProgress::default();
                (&owned_progress, Some(None))
            }
            None => {
                let p_path = run_dir.join("progress.md");
                let has_prog = match fs::symlink_metadata(&p_path) {
                    Err(e) if e.kind() == ErrorKind::NotFound => false,
                    Err(e) => {
                        return Err(fail(
                            format!("WORKTREE_FAIL: cannot inspect progress.md: {e}"),
                            1,
                        ));
                    }
                    Ok(_) => true,
                };
                if has_prog {
                    let raw = read_nonlink_file_checked(&p_path, "progress.md", "WORKTREE_FAIL")?;
                    owned_progress = parse_progress_markdown(&raw, is_research);
                    (&owned_progress, Some(Some(&owned_progress)))
                } else {
                    owned_progress = ParsedProgress::default();
                    (&owned_progress, Some(None))
                }
            }
        };
    let owned_dispatches;
    let dispatches = match dispatches_opt {
        Some(d) => d,
        None => {
            owned_dispatches = load_dispatch_records(run_dir)?;
            &owned_dispatches
        }
    };
    let cur_ns = layout
        .ns_dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("ship");
    let mut run_owner_root_norm = String::new();
    if layout.current_dir.is_dir() && !is_reparse_or_symlink(&layout.current_dir) {
        if let Ok(rd) = fs::read_dir(&layout.current_dir) {
            for ent in rd.flatten() {
                if let Some((rid, Some(ptr_wt))) = read_current_pointer(&ent.path()) {
                    if crate::guard::paths::run_id_eq(&rid, target_run_id) {
                        if is_safe_abs_worker_root(&ptr_wt) {
                            run_owner_root_norm = exact_worker_root_path(&ptr_wt);
                        }
                        if layout.ns_dir.parent().is_none()
                            && (!is_worktree_missing(&ptr_wt)
                                || run_requires_owner_retention(
                                    run_dir,
                                    is_research,
                                    Some(&ptr_wt),
                                ))
                        {
                            let entry = worktree_hint_entry(&mut hints_map, &ptr_wt);
                            entry.has_active_pointer = true;
                            push_unique_str(
                                &mut entry.reasons,
                                "active_current_pointer".to_string(),
                            );
                        }
                    }
                }
            }
        }
    }
    if run_owner_root_norm.is_empty() {
        run_owner_root_norm = if is_safe_abs_worker_root(&progress.product_root) {
            exact_worker_root_path(&progress.product_root)
        } else {
            exact_worker_root_path(&wt_root.to_string_lossy())
        };
    }
    if let Some(state_root) = layout.ns_dir.parent() {
        collect_repo_wide_active_worktree_hints(
            state_root,
            wt_root,
            Some((cur_ns, target_run_id)),
            Some(case_ins),
            &mut hints_map,
        )?;
    }

    let res_state = collect_run_reservation_state_with_parsed(
        run_dir,
        is_research,
        dispatches,
        preloaded_progress_for_res,
        plan_opt,
        Some(&run_owner_root_norm),
        "WORKTREE_FAIL",
        case_ins,
    )?;
    for claim in &res_state.effective_records {
        if is_safe_abs_worker_root(&claim.worker_root) {
            let entry = worktree_hint_entry(&mut hints_map, &claim.worker_root);
            entry.has_active_dispatch = true;
            if is_valid_task_id(&claim.task_id) {
                push_unique_str(&mut entry.owner_tasks, claim.task_id.clone());
            }
            let reason = if claim.from_dispatch_file {
                format!("active_dispatch({})", claim.agent_id)
            } else {
                format!("unresolved_reservation({})", claim.agent_id)
            };
            push_unique_str(&mut entry.reasons, reason);
        }
    }
    if res_state.has_active_or_unreconciled_work && is_safe_abs_worker_root(&progress.product_root)
    {
        let entry = worktree_hint_entry(&mut hints_map, &progress.product_root);
        entry.has_active_pointer = true;
        push_unique_str(&mut entry.reasons, "active_run_owner".to_string());
    }

    let owner_head = resolve_safe_worktree_identity(
        &run_owner_root_norm,
        "missing_repo_root",
        "not_a_git_repo",
        true,
    )
    .or_else(|_| {
        resolve_safe_worktree_identity(
            &wt_root.to_string_lossy(),
            "missing_repo_root",
            "not_a_git_repo",
            true,
        )
    })
    .map(|id| id.head)
    .unwrap_or_default();
    let mut anc_cache: HashMap<(String, String), bool> = HashMap::new();

    for row in &progress.rows {
        let wr_raw = row.worker_root.as_str();
        if !is_safe_abs_worker_root(wr_raw) {
            continue;
        }
        let entry = worktree_hint_entry(&mut hints_map, wr_raw);
        push_unique_str(&mut entry.owner_tasks, row.id.clone());
        let cp_status = row.checkpoint_status();
        let int_state = row.integration_state();
        if cp_status.is_in_progress()
            && !row_has_confirmed_exit(row, progress, dispatches, is_research)
        {
            entry.has_active_dispatch = true;
        }
        if IntegrationState::is_unintegrated_worktree_row(&cp_status, int_state.as_ref())
            || unintegrated_tasks.contains(&row.id)
            || row_has_unintegrated_commits(
                row,
                wt_root,
                &owner_head,
                &run_owner_root_norm,
                case_ins,
                &mut anc_cache,
            )?
        {
            entry.tasks_all_integrated = false;
            push_unique_str(&mut entry.reasons, format!("unintegrated_task({})", row.id));
        }
    }

    let safe_dirty: Vec<String> = progress
        .initial_dirty_paths
        .iter()
        .map(|p| normalize_path_value(p))
        .filter(|p| is_safe_dirty_ignore_token(p))
        .collect();
    Ok((
        hints_map.into_values().collect(),
        run_owner_root_norm,
        safe_dirty,
    ))
}

fn is_safe_dirty_ignore_token(norm: &str) -> bool {
    !norm.is_empty() && norm != "." && is_safe_plan_rel_path(norm)
}

fn is_valid_plan_id(s: &str) -> bool {
    !s.is_empty()
        && !s.eq_ignore_ascii_case("none")
        && !is_unresolved_marker(s)
        && s != "."
        && s != ".."
        && !has_control_chars(s)
        && s.bytes().any(|b| b.is_ascii_alphanumeric())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

fn validate_safe_repo_worker_root(
    raw: &str,
    parent_common_norm: &str,
    require_head: bool,
) -> Result<(WorktreeIdentity, String), &'static str> {
    if raw.trim().is_empty() || is_control_or_network_path(raw) {
        return Err("INVALID_WORKER_ROOT");
    }
    let id = resolve_safe_worktree_identity(
        raw,
        "missing_worker_root",
        "worker_root_not_git",
        require_head,
    )
    .map_err(|_| "INVALID_WORKER_ROOT")?;
    let canon = id.top_norm.clone();
    if resolve_repo_name_and_common_key_for_wt(Path::new(&canon))
        .map_or(true, |(_, c)| c != parent_common_norm)
    {
        return Err("WORKER_ROOT_WRONG_REPO");
    }
    Ok((id, canon))
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ReceiptBindingVerdict {
    Valid,
    TaskMismatch(String),
    RunMismatch { got: String, expected: String },
    AttemptMissing(String),
    AttemptMismatch { got: String, expected: String },
    ContractMismatch,
    PredatesDispatch(String),
}

fn evaluate_receipt_binding(
    task_id: &str,
    expected_run_id: &str,
    expected_contract_fp: &str,
    schema_mode: RunSchemaMode,
    worker_rec: Option<&DispatchRecord>,
    summary: Option<&crate::guard::verify::ReceiptSummary>,
    chronology_ok: bool,
) -> ReceiptBindingVerdict {
    let Some(s) = summary else {
        return ReceiptBindingVerdict::TaskMismatch(String::new());
    };
    let is_aggregate = (matches!(s.task_id.as_str(), "FULL" | "full")
        && scope_satisfies(&s.scope, "full"))
        || (matches!(s.task_id.as_str(), "BATCH" | "batch") && scope_satisfies(&s.scope, "batch"));
    let task_ok = s.task_id == task_id || is_aggregate;
    if !task_ok {
        return ReceiptBindingVerdict::TaskMismatch(s.task_id.clone());
    }
    if !chronology_ok {
        return ReceiptBindingVerdict::PredatesDispatch(s.head_sha.clone());
    }
    if schema_mode == RunSchemaMode::AttemptAwareV2 {
        if !s.run_id.is_empty() && !run_id_eq(&s.run_id, expected_run_id) {
            return ReceiptBindingVerdict::RunMismatch {
                got: s.run_id.clone(),
                expected: expected_run_id.to_string(),
            };
        }
        if !is_aggregate {
            match worker_rec {
                Some(rec) => {
                    if let Some(exp_seq) = rec.attempt_seq {
                        let Some(got_seq) = s.attempt_seq else {
                            return ReceiptBindingVerdict::AttemptMissing(rec.attempt_id.clone());
                        };
                        if got_seq != exp_seq || s.attempt_id != rec.attempt_id {
                            return ReceiptBindingVerdict::AttemptMismatch {
                                got: s.attempt_id.clone(),
                                expected: rec.attempt_id.clone(),
                            };
                        }
                    }
                    // SEC-04: Dispatched tasks in AttemptAwareV2 always bind contract_fingerprint;
                    // missing or mismatched contract_fingerprint fails closed.
                    if !expected_contract_fp.is_empty()
                        && s.contract_fingerprint != expected_contract_fp
                    {
                        return ReceiptBindingVerdict::ContractMismatch;
                    }
                }
                None => {
                    // P1 #1 / SEC-04: Reject receipts bound to any cancelled/failed/rejected
                    // dispatch attempt when `worker_rec` is None (e.g. `impl_agent=inline`).
                    if s.attempt_seq.is_some() || !s.attempt_id.is_empty() {
                        return ReceiptBindingVerdict::AttemptMismatch {
                            got: s.attempt_id.clone(),
                            expected: "none".to_string(),
                        };
                    }
                    if !s.contract_fingerprint.is_empty()
                        && !expected_contract_fp.is_empty()
                        && s.contract_fingerprint != expected_contract_fp
                    {
                        return ReceiptBindingVerdict::ContractMismatch;
                    }
                }
            }
        }
    }
    ReceiptBindingVerdict::Valid
}

struct RunEvaluator<'a> {
    wt_root: &'a Path,
    wt_id: &'a WorktreeIdentity,
    parent_common_norm: &'a str,
    run_dir: &'a Path,
    runs_dir: &'a Path,
    target_run_id: &'a str,
    explicit_run_id: bool,
    schema_mode: RunSchemaMode,
    live_head: &'a str,
    ownership_status: &'a str,
    is_research_ns: bool,
    case_insensitive: bool,
    is_packet_mode: bool,
    pkt_id: &'a str,
    plan_raw: &'a str,
    plan: &'a CanonicalPlan,
    progress: &'a ParsedProgress,
    dispatches: &'a [DispatchRecord],
    host_map: &'a HashMap<String, HostWorkerState>,
    combined_ignore: &'a [String],
    wt_maps: &'a TreeFingerprintMaps,
    opts: &'a RunCheckOptions<'a>,
    rev_cache: HashMap<String, String>,
    ancestry_cache: HashMap<(String, String), bool>,
    diff_cache: HashMap<String, Vec<String>>,
    file_hash_cache: HashMap<PathBuf, String>,
    evidence_index: EvidenceDirIndex,
    identity_blockers: Vec<String>,
    malformed_reasons: Vec<String>,
    ev: EvidenceSets,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FindingStatus {
    Open,
    Resolved,
    Unspecified,
}

fn match_status_edge(trimmed: &str, word: &str) -> bool {
    trimmed.starts_with(&format!("[{word}]"))
        || trimmed.starts_with(&format!("({word})"))
        || trimmed.starts_with(&format!("{word}:"))
        || trimmed.starts_with(&format!("status: {word}"))
        || trimmed.starts_with(&format!("status={word}"))
        || trimmed.ends_with(&format!("[{word}]"))
        || trimmed.ends_with(&format!("({word})"))
        || trimmed.ends_with(&format!(": {word}"))
        || trimmed.ends_with(&format!("— {word}"))
        || trimmed.ends_with(&format!("– {word}"))
        || trimmed.ends_with(&format!("- {word}"))
        || trimmed.ends_with(&format!("status: {word}"))
        || trimmed.ends_with(&format!("status={word}"))
}

fn match_status_pipe_cell(trimmed: &str, word: &str) -> bool {
    let bracket = format!("[{word}]");
    let paren = format!("({word})");
    let kv_colon = format!("status: {word}");
    let kv_eq = format!("status={word}");
    trimmed.split('|').skip(1).any(|cell| {
        let c = cell.trim();
        c == word || c == bracket || c == paren || c == kv_colon || c == kv_eq
    })
}

/// Unified explicit status classification for `findings.md` bullets. Open/reopened/unresolved
/// markers always take precedence over resolved markers (fail-closed), and arbitrary prose
/// references like `"regression of (resolved) issue"` stay `Unspecified` (treated as open).
fn classify_finding_status(lower: &str) -> FindingStatus {
    let trimmed = lower.trim();
    if trimmed.is_empty() {
        return FindingStatus::Unspecified;
    }
    if trimmed.contains("unresolved")
        || ["open", "reopened"].iter().any(|w| {
            match_status_edge(trimmed, w)
                || match_status_pipe_cell(trimmed, w)
                || trimmed.contains(&format!("[{w}]"))
                || trimmed.contains(&format!("({w})"))
                || trimmed.contains(&format!("status: {w}"))
                || trimmed.contains(&format!("status={w}"))
        })
    {
        return FindingStatus::Open;
    }
    if match_status_edge(trimmed, "resolved") || match_status_pipe_cell(trimmed, "resolved") {
        return FindingStatus::Resolved;
    }
    FindingStatus::Unspecified
}

fn is_finding_metadata_line(lower: &str) -> bool {
    const META_KEYS: &[&str] = &[
        "severity:",
        "evidence:",
        "status:",
        "file:",
        "location:",
        "impact:",
        "fix:",
        "note:",
        "notes:",
        "ref:",
        "refs:",
        "commit:",
        "verified:",
        "reason:",
        "rationale:",
        "owner:",
    ];
    META_KEYS.iter().any(|k| lower.starts_with(k))
}

/// Matches finding-ID prefixed nested items across colon, dash, pipe, and space formats
/// (e.g. `R001a: ...`, `R001b — ...`, `R001c | ...`, `SEC-01 ...`, `F02 ...`).
fn has_finding_id_prefix(body: &str) -> bool {
    let bytes = body.as_bytes();
    if bytes.is_empty() || !bytes[0].is_ascii_uppercase() {
        return false;
    }
    let id_end = bytes
        .iter()
        .position(|&b| !(b.is_ascii_alphanumeric() || b == b'-' || b == b'_'))
        .unwrap_or(bytes.len());
    if id_end == 0 || id_end > 16 {
        return false;
    }
    let id_bytes = &bytes[..id_end];
    if !id_bytes.iter().any(|b| b.is_ascii_digit()) {
        return false;
    }
    let rest = &body[id_end..];
    if rest.trim().is_empty() {
        return false;
    }
    rest.starts_with(':')
        || rest.starts_with('|')
        || rest.starts_with('—')
        || rest.starts_with('–')
        || rest.starts_with(char::is_whitespace)
}

fn row_has_dispatch_identity(row: &ParsedProgressRow) -> bool {
    !row.impl_agent.is_empty()
        || !row.dispatch_plan_version.is_empty()
        || !row.dispatch_fingerprint.is_empty()
        || !row.dispatch_attempt_id.is_empty()
}

fn push_dispatch_reads(dest: &mut Vec<String>, rec: &DispatchRecord) {
    for p in filter_safe_rel_paths(rec.read_snapshot.as_deref().unwrap_or(&rec.read_paths)) {
        push_unique_str(dest, p);
    }
}

fn plan_has_non_empty_changes(plan_raw: &str) -> bool {
    plan_raw
        .lines()
        .skip_while(|l| !l.trim().eq_ignore_ascii_case("## Plan changes"))
        .skip(1)
        .take_while(|l| !l.trim_start().starts_with("## "))
        .any(|l| {
            let t = l.trim();
            !t.is_empty() && !t.eq_ignore_ascii_case("none")
        })
}

impl<'a> RunEvaluator<'a> {
    fn is_forward_plan_bump(&self, dispatch_pv: &str) -> bool {
        if let (Ok(dpv), Ok(cpv)) = (
            dispatch_pv.trim().parse::<u64>(),
            self.plan.version.trim().parse::<u64>(),
        ) {
            dpv < cpv
                && (!self.opts.baseline_plan_path.trim().is_empty()
                    || plan_has_non_empty_changes(self.plan_raw))
        } else {
            false
        }
    }

    fn is_valid_active_dispatch_version(&self, dispatch_pv: &str) -> bool {
        let cur = self.plan.version.trim();
        let dpv = dispatch_pv.trim();
        (!cur.is_empty() && dpv == cur) || self.is_forward_plan_bump(dpv)
    }

    fn validate_identity(&mut self) {
        let p = self.progress;
        if p.run_id.is_empty() {
            self.malformed_reasons
                .push("missing_progress_run_id".to_string());
        } else if p.run_id != self.target_run_id {
            self.malformed_reasons.push(format!(
                "contradictory_run_id(progress={},dir={})",
                p.run_id, self.target_run_id
            ));
        }

        let prog_pid = p.plan_id.trim();
        let plan_pid = self.plan.plan_id.trim();
        if prog_pid.is_empty()
            || prog_pid.eq_ignore_ascii_case("none")
            || is_unresolved_marker(prog_pid)
        {
            self.identity_blockers.push("missing_plan_id".to_string());
        } else if !is_valid_plan_id(prog_pid) {
            self.malformed_reasons
                .push(format!("invalid_plan_id({prog_pid})"));
        }
        if !plan_pid.is_empty() {
            if !is_valid_plan_id(plan_pid) {
                self.malformed_reasons
                    .push(format!("invalid_plan_id({plan_pid})"));
            } else if is_valid_plan_id(prog_pid) && prog_pid != plan_pid {
                self.identity_blockers.push(format!(
                    "plan_id_mismatch(progress={prog_pid},plan={plan_pid})"
                ));
            }
        }

        let check_req_path =
            |raw: &'a str, field: &str, blockers: &mut Vec<String>| -> Option<&'a str> {
                let t = raw.trim();
                if t.is_empty() {
                    blockers.push(format!("missing_{field}"));
                    None
                } else if !is_safe_abs_worker_root(t) {
                    blockers.push(format!("unsafe_{field}"));
                    None
                } else {
                    Some(t)
                }
            };

        if let Some(common_trim) = check_req_path(
            &p.repo_common_dir,
            "repo_common_dir",
            &mut self.identity_blockers,
        ) {
            let rec_common = canonical_norm_path(common_trim);
            let act_common = canonical_norm_path(&self.wt_id.common_dir);
            if !paths_equal_fs(&rec_common, &act_common, self.case_insensitive) {
                self.identity_blockers.push(format!(
                    "common_dir_mismatch(expected={rec_common},actual={act_common})"
                ));
            }
        }

        if let Some(pr_trim) =
            check_req_path(&p.product_root, "product_root", &mut self.identity_blockers)
        {
            match fs::symlink_metadata(pr_trim) {
                Ok(m) if m.is_dir() && !is_reparse_or_symlink_meta(&m) => {
                    match resolve_repo_name_and_common_key_for_wt(Path::new(pr_trim)) {
                        Ok((_, pr_common)) if pr_common == self.parent_common_norm => {}
                        _ => self
                            .identity_blockers
                            .push("product_root_mismatch".to_string()),
                    }
                }
                Ok(_) => self
                    .identity_blockers
                    .push("unsafe_product_root".to_string()),
                Err(e) if e.kind() == ErrorKind::NotFound => self
                    .identity_blockers
                    .push("product_root_missing".to_string()),
                Err(_) => self
                    .identity_blockers
                    .push("product_root_mismatch".to_string()),
            }
        }

        if let Some(bh_trim) = check_req_path(&p.b3_home, "b3_home", &mut self.identity_blockers) {
            match crate::fs::resolve_b3_home_for_repo(self.wt_root) {
                Ok(resolved_bh) => {
                    let exp_bh = canonical_norm_path(bh_trim);
                    let act_bh = canonical_norm_path(&resolved_bh.to_string_lossy());
                    if !paths_equal_fs(&exp_bh, &act_bh, self.case_insensitive) {
                        self.identity_blockers.push("b3_home_mismatch".to_string());
                    }
                }
                Err(_) => self
                    .identity_blockers
                    .push("b3_home_resolution_failed".to_string()),
            }
        }

        let br_trim = p.branch.trim();
        if br_trim.is_empty() {
            self.identity_blockers.push("missing_branch".to_string());
        } else {
            let no_env: [(&str, &str); 0] = [];
            match run_git(
                self.wt_root,
                &["symbolic-ref", "--short", "-q", "HEAD"],
                &no_env,
                None,
            ) {
                Ok(br) => {
                    let cur_branch = String::from_utf8_lossy(&br.stdout).trim().to_string();
                    let actual = if br.exit_code == 0 && !cur_branch.is_empty() {
                        cur_branch.as_str()
                    } else {
                        "DETACHED_HEAD"
                    };
                    if br_trim != actual {
                        self.identity_blockers.push(format!(
                            "branch_mismatch(expected={br_trim},actual={actual})"
                        ));
                    }
                }
                Err(_) => self
                    .identity_blockers
                    .push("branch_probe_failed".to_string()),
            }
        }

        if let Some(mid) = crate::git::test_git_dir_mid_operation(&self.wt_id.git_dir_path) {
            self.identity_blockers
                .push(format!("git_mid_operation({mid})"));
        }
        if self.is_research_ns != (self.plan.kind == PlanKind::ResearchShip) {
            self.identity_blockers
                .push("namespace_plan_kind_mismatch".to_string());
        }
        if p.run_base_sha.is_empty() || !is_hex40(&p.run_base_sha) {
            self.malformed_reasons
                .push("missing_or_invalid_run_base_sha".to_string());
        } else if !cached_is_ancestor(
            self.wt_root,
            &p.run_base_sha,
            self.live_head,
            &mut self.ancestry_cache,
        )
        .unwrap_or(false)
        {
            self.identity_blockers.push(format!(
                "run_base_not_ancestor_of_head(base={},head={})",
                p.run_base_sha, self.live_head
            ));
        }
        if let Err(e) = validate_plan(self.plan, &p.mode) {
            self.malformed_reasons.push(e.message);
        }
        if !p.plan_version.is_empty() {
            if let (Ok(pv), Ok(cv)) = (
                p.plan_version.trim().parse::<u64>(),
                self.plan.version.trim().parse::<u64>(),
            ) {
                if pv > cv {
                    self.malformed_reasons.push(format!(
                        "contradictory_plan_version(progress={pv},plan={cv})"
                    ));
                } else if pv < cv
                    && self.opts.baseline_plan_path.trim().is_empty()
                    && !plan_has_non_empty_changes(self.plan_raw)
                {
                    self.malformed_reasons
                        .push(format!("MISSING_PLAN_CHANGES(progress={pv},plan={cv})"));
                }
            }
        }
        let plan_task_ids: HashSet<&str> = self.plan.tasks.iter().map(|t| t.id.as_str()).collect();
        for row in &p.rows {
            if !plan_task_ids.contains(row.id.as_str()) {
                self.malformed_reasons
                    .push(format!("unknown_task_in_progress({})", row.id));
            }
        }
    }

    fn validate_research_sources(&mut self) -> BTreeSet<String> {
        // F01 & F06: Validate ALL required sources across active evaluation scope (full vs packet closure).
        let pkt_closure = if self.is_packet_mode {
            collect_packet_task_closure(self.plan, self.pkt_id)
        } else {
            HashSet::new()
        };
        let mut required_sids: BTreeSet<String> = BTreeSet::new();
        for task in &self.plan.tasks {
            if !self.is_packet_mode || pkt_closure.contains(&task.id) {
                required_sids.extend(collect_required_sources(self.plan, task));
            }
        }
        if !self.is_packet_mode {
            for src in &self.plan.sources {
                if !src.source_id.trim().is_empty() {
                    required_sids.insert(src.source_id.trim().to_string());
                }
            }
        }

        let src_map: BTreeMap<&str, &_> = self
            .plan
            .sources
            .iter()
            .map(|s| (s.source_id.as_str(), s))
            .collect();
        let mut manifest_sources: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut changed_source_ids: BTreeSet<String> =
            split_csv_list(self.opts.changed_sources_csv)
                .into_iter()
                .collect();

        for sid in &required_sids {
            let mut mark_missing = |status: &str, reason: &str| {
                self.ev.manifest_counts.2 += 1;
                changed_source_ids.insert(sid.clone());
                self.ev
                    .source_status
                    .insert(sid.clone(), status.to_string());
                self.ev.missing.push(format!("source:{sid}:{reason}"));
            };
            let Some(src) = src_map.get(sid.as_str()) else {
                mark_missing("MISSING_INDEX", "missing_from_evidence_index");
                continue;
            };
            let lp = src.local_path.trim();
            if is_unresolved_marker(lp) || !is_safe_plan_rel_path(lp) {
                mark_missing("UNRESOLVED_LOCAL_PATH", "unresolved_local_path");
                continue;
            }
            let Some(m_path) = resolve_research_source_manifest(self.plan, self.run_dir, sid)
            else {
                mark_missing("MISSING_MANIFEST", "missing_manifest_ref");
                continue;
            };
            manifest_sources
                .entry(m_path)
                .or_default()
                .push(sid.clone());
        }

        for (m_path, sids) in &manifest_sources {
            let req_files: Vec<String> = sids
                .iter()
                .filter_map(|sid| {
                    src_map
                        .get(sid.as_str())
                        .map(|s| s.local_path.trim().to_string())
                })
                .collect();
            let insp = inspect_manifest_with_hash_cache(
                self.wt_root,
                m_path,
                &req_files,
                &mut self.file_hash_cache,
            );
            match insp.status {
                "FRESH" => {
                    self.ev.manifest_counts.0 += 1;
                    self.ev
                        .valid
                        .push(format!("manifest:{m_path}:{}f", insp.files.len()));
                    for sid in sids {
                        self.ev
                            .source_status
                            .insert(sid.clone(), "FRESH".to_string());
                    }
                }
                "STALE" => {
                    self.ev.manifest_counts.1 += 1;
                    self.ev
                        .stale
                        .push(format!("manifest:{m_path}:{}", insp.detail));
                    let mut mapped = false;
                    for sid in sids {
                        let lp = normalize_path_value(&src_map[sid.as_str()].local_path);
                        if insp.stale_files.iter().any(|f| {
                            paths_equal_fs(&normalize_path_value(f), &lp, self.case_insensitive)
                        }) {
                            changed_source_ids.insert(sid.clone());
                            self.ev
                                .source_status
                                .insert(sid.clone(), "STALE".to_string());
                            mapped = true;
                        } else {
                            self.ev
                                .source_status
                                .entry(sid.clone())
                                .or_insert_with(|| "STALE".to_string());
                        }
                    }
                    if !mapped {
                        changed_source_ids.extend(sids.iter().cloned());
                    }
                }
                other => {
                    self.ev.manifest_counts.2 += 1;
                    self.ev
                        .missing
                        .push(format!("manifest:{m_path}:{}", insp.detail));
                    for sid in sids {
                        changed_source_ids.insert(sid.clone());
                        self.ev.source_status.insert(sid.clone(), other.to_string());
                    }
                }
            }
            self.ev.manifest_results.insert(m_path.clone(), insp);
        }
        changed_source_ids
    }

    fn collect_context_and_ledger_evidence(
        &mut self,
    ) -> (Option<LedgerInspection>, Option<PathBuf>, Vec<String>) {
        let mut open_findings = Vec::new();
        if !self.is_packet_mode {
            if let Ok(rd) = fs::read_dir(self.run_dir) {
                let mut ctx_paths: Vec<PathBuf> = rd
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| {
                        p.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
                            n.ends_with(".ctx")
                                || (n.starts_with("context-cache") && n.ends_with(".txt"))
                        })
                    })
                    .collect();
                ctx_paths.sort();
                for cp in ctx_paths {
                    let cp_str = display_clean(&cp);
                    let ci = inspect_context_cache_with_maps(
                        self.wt_root,
                        self.live_head,
                        &cp_str,
                        self.combined_ignore,
                        self.wt_maps,
                        &mut self.ancestry_cache,
                    );
                    match ci.status {
                        "FRESH" => self.ev.valid.push(format!(
                            "context:{}:FRESH(anchor={},graph={})",
                            ci.scope_id, ci.anchor_status, ci.graph_index_status
                        )),
                        "STALE" => self.ev.stale.push(format!(
                            "context:{}:STALE({},anchor={},graph={})",
                            ci.scope_id,
                            ci.reasons.join(","),
                            ci.anchor_status,
                            ci.graph_index_status
                        )),
                        _ => self
                            .ev
                            .missing
                            .push(format!("context:{cp_str}:{}", ci.detail)),
                    }
                }
            }
        }

        let findings_path = self.run_dir.join("findings.md");
        match fs::symlink_metadata(&findings_path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => self
                .malformed_reasons
                .push(format!("RUN_CHECK_FAIL: cannot inspect findings.md: {e}")),
            Ok(_) => {
                match read_nonlink_file_checked(&findings_path, "findings.md", "RUN_CHECK_FAIL") {
                    Ok(f_raw) => {
                        let mut parent_resolved = false;
                        for line in f_raw.lines() {
                            let indent = line.len() - line.trim_start_matches([' ', '\t']).len();
                            let t = line.trim();
                            if !t.starts_with("- ") {
                                if indent == 0 && !t.is_empty() {
                                    parent_resolved = false;
                                }
                                continue;
                            }
                            let body = t.trim_start_matches("- ").trim();
                            if body.is_empty() {
                                continue;
                            }
                            let lower = body.to_ascii_lowercase();
                            let status = classify_finding_status(&lower);
                            if indent == 0 {
                                parent_resolved = status == FindingStatus::Resolved;
                                if !parent_resolved {
                                    open_findings.push(body.to_string());
                                }
                            } else {
                                let is_meta = is_finding_metadata_line(&lower);
                                let is_status_key =
                                    lower.starts_with("status:") || lower.starts_with("status=");
                                match status {
                                    FindingStatus::Resolved => {}
                                    FindingStatus::Open
                                        if is_meta && (!parent_resolved || !is_status_key) => {}
                                    FindingStatus::Open => open_findings.push(body.to_string()),
                                    FindingStatus::Unspecified => {
                                        if !is_meta
                                            && (!parent_resolved || has_finding_id_prefix(body))
                                        {
                                            open_findings.push(body.to_string());
                                        }
                                    }
                                }
                            }
                        }
                    }
                    Err(e) => self.malformed_reasons.push(e.message),
                }
            }
        }

        let review_dir = self.run_dir.join("review-loop");
        if self.is_packet_mode {
            return (None, None, open_findings);
        }
        let ledger_path = match resolve_active_review_ledger(&review_dir) {
            Ok(Some(p)) => p,
            Ok(None) => {
                if fs::symlink_metadata(review_dir.join("active-ledger")).is_ok() {
                    self.ev.missing.push(
                        "review-ledger:LEDGER_MISSING: review-loop/active-ledger points to a missing ledger"
                            .to_string(),
                    );
                }
                return (None, None, open_findings);
            }
            Err(msg) => {
                self.malformed_reasons.push(msg);
                return (None, None, open_findings);
            }
        };
        let lp_str = display_clean(&ledger_path);
        let mut li = inspect_review_ledger_readonly(
            self.wt_root,
            &lp_str,
            self.combined_ignore,
            Some((self.wt_maps, self.live_head)),
        );
        if matches!(li.state, ReviewState::Ready { .. })
            || (matches!(li.state, ReviewState::Incomplete)
                && li.blocking_units.is_empty()
                && li.detail.contains("checkout HEAD"))
        {
            if !self.live_head.is_empty()
                && !li.head_sha.is_empty()
                && li.head_sha != self.live_head
            {
                li.state = ReviewState::Stale;
                li.detail = format!(
                    "LEDGER_STALE: ledger head_sha ({}) does not match live HEAD ({})",
                    li.head_sha, self.live_head
                );
            } else if is_hex40(&self.progress.run_base_sha)
                && !li.base_sha.is_empty()
                && li.base_sha != self.progress.run_base_sha
            {
                li.state = ReviewState::Stale;
                li.detail = format!(
                    "LEDGER_STALE: ledger base_sha ({}) does not match run_base_sha ({})",
                    li.base_sha, self.progress.run_base_sha
                );
            }
        }
        match li.state {
            // Defer publishing `review-ledger:PASS(...)` into `ev.valid` until after
            // effective risk/size/independence gates run in `run_check` (F04).
            ReviewState::Ready { .. } => {}
            ReviewState::Stale => self.ev.stale.push(format!("review-ledger:{}", li.detail)),
            ReviewState::Blocked | ReviewState::Corrupt => {
                self.ev.failed.push(format!("review-ledger:{}", li.detail))
            }
            _ => self.ev.unproven.push(format!(
                "review-ledger:{}(blocking={})",
                li.detail,
                if li.blocking_units.is_empty() {
                    "none".to_string()
                } else {
                    li.blocking_units.join(",")
                }
            )),
        }
        (Some(li), Some(ledger_path), open_findings)
    }

    fn research_proof_dispatch(
        &self,
        row: &ParsedProgressRow,
        live_fp: &str,
    ) -> Result<Option<&'a DispatchRecord>, &'static str> {
        let Some(stage) = canonical_research_output_stage(&row.phase) else {
            return Ok(None);
        };
        let stage_all: Vec<&'a DispatchRecord> = self
            .dispatches
            .iter()
            .filter(|rec| rec.task_id == row.id && research_stage_matches(&stage, &rec.stage))
            .collect();
        let has_identity = row_has_dispatch_identity(row);
        if has_identity
            && (row.impl_agent.is_empty()
                || row.dispatch_plan_version.is_empty()
                || row.dispatch_fingerprint.is_empty())
        {
            return Err("INCOMPLETE_RESEARCH_DISPATCH_IDENTITY");
        }
        if stage_all.is_empty() {
            return Ok(None);
        }
        let usable: Vec<&'a DispatchRecord> = stage_all
            .iter()
            .copied()
            .filter(|rec| is_usable_dispatch(rec))
            .collect();
        if usable.is_empty() {
            if has_identity && row.impl_agent.eq_ignore_ascii_case("inline") {
                return Ok(None);
            }
            return Err("UNPROVEN_RESEARCH_DISPATCH");
        }
        let active_list: Vec<&'a DispatchRecord> = usable
            .iter()
            .copied()
            .filter(|rec| rec.state.is_active())
            .collect();
        if active_list.len() > 1 {
            return Err("AMBIGUOUS_COMPLETED_DISPATCH");
        }
        let latest_completed = select_latest_completed_dispatch(&usable)?;
        let cp_status = row.checkpoint_status();
        let int_state = row.integration_state();
        let authoritative = match (active_list.first().copied(), latest_completed) {
            (Some(active), Some(_)) => {
                if !has_identity {
                    return Err("AMBIGUOUS_COMPLETED_DISPATCH");
                }
                if cp_status.is_completed() {
                    return Err("UNPROVEN_RESEARCH_DISPATCH");
                }
                if (cp_status.is_verified()
                    || matches!(int_state, Some(IntegrationState::OutputReady)))
                    && usable
                        .iter()
                        .any(|r| !r.state.is_active() && r.agent_id == active.agent_id)
                    && row.dispatch_attempt_id.is_empty()
                {
                    return Err("UNPROVEN_RESEARCH_DISPATCH");
                }
                active
            }
            (Some(active), None) => active,
            (None, Some(comp)) => comp,
            (None, None) => unreachable!("non-empty usable"),
        };
        let matches_row = |rec: &DispatchRecord| {
            progress_matches_dispatch_ci(row, rec, true, self.case_insensitive)
                && self.is_valid_active_dispatch_version(&rec.dispatch_plan_version)
                && rec.dispatch_fingerprint == live_fp
        };
        if has_identity {
            if authoritative.attempt_seq.is_some()
                && usable
                    .iter()
                    .filter(|r| r.agent_id == authoritative.agent_id)
                    .count()
                    > 1
                && row.dispatch_attempt_id.is_empty()
            {
                return Err("UNPROVEN_RESEARCH_DISPATCH");
            }
            if matches_row(authoritative) {
                Ok(Some(authoritative))
            } else {
                Err("UNPROVEN_RESEARCH_DISPATCH")
            }
        } else {
            // Older Units tables lack the identity tuple. Only recover a unique attempt
            // corroborated by the checkpoint root/mode and the current stage contract.
            if row.worker_root.is_empty() || row.mode.is_empty() {
                return Err("UNPROVEN_RESEARCH_DISPATCH");
            }
            if usable.len() > 1 {
                return Err("AMBIGUOUS_COMPLETED_DISPATCH");
            }
            if matches_row(authoritative)
                && (row.plan_version.is_empty()
                    || authoritative.dispatch_plan_version == row.plan_version)
            {
                Ok(Some(authoritative))
            } else {
                Err("UNPROVEN_RESEARCH_DISPATCH")
            }
        }
    }

    fn ship_proof_dispatch(
        &self,
        row: &ParsedProgressRow,
        live_fp: &str,
    ) -> Result<Option<&'a DispatchRecord>, &'static str> {
        let usable: Vec<&'a DispatchRecord> = self
            .dispatches
            .iter()
            .filter(|rec| rec.task_id == row.id && is_usable_dispatch(rec))
            .collect();
        if usable.is_empty() {
            let claims_worker_dispatch =
                !row.impl_agent.eq_ignore_ascii_case("inline") && row_has_dispatch_identity(row);
            if claims_worker_dispatch && self.dispatches.iter().any(|rec| rec.task_id == row.id) {
                return Err("UNPROVEN_SHIP_DISPATCH");
            }
            return Ok(None);
        }
        let active_list: Vec<&'a DispatchRecord> = usable
            .iter()
            .copied()
            .filter(|rec| rec.state.is_active())
            .collect();
        if active_list.len() > 1 {
            return Err("AMBIGUOUS_COMPLETED_DISPATCH");
        }
        let latest_completed = select_latest_completed_dispatch(&usable)?;
        let cp_status = row.checkpoint_status();
        let int_state = row.integration_state();
        let authoritative = match (active_list.first().copied(), latest_completed) {
            (Some(active), Some(_)) => {
                if row.impl_agent.is_empty() {
                    return Err("AMBIGUOUS_COMPLETED_DISPATCH");
                }
                if cp_status.is_completed() {
                    return Err("UNPROVEN_SHIP_DISPATCH");
                }
                if (cp_status.is_verified()
                    || matches!(int_state, Some(IntegrationState::OutputReady)))
                    && usable
                        .iter()
                        .any(|r| !r.state.is_active() && r.agent_id == active.agent_id)
                    && row.dispatch_attempt_id.is_empty()
                {
                    return Err("UNPROVEN_SHIP_DISPATCH");
                }
                active
            }
            (Some(active), None) => active,
            (None, Some(comp)) => comp,
            (None, None) => unreachable!("non-empty usable"),
        };
        let matches_ship = |rec: &DispatchRecord| {
            progress_matches_dispatch_ci(row, rec, false, self.case_insensitive)
                && self.is_valid_active_dispatch_version(&rec.dispatch_plan_version)
                && rec.dispatch_fingerprint == live_fp
        };
        if !row_has_dispatch_identity(row) {
            if usable.len() > 1 {
                return Err("AMBIGUOUS_COMPLETED_DISPATCH");
            }
            if matches_ship(authoritative) {
                return Ok(Some(authoritative));
            }
            return Err("UNPROVEN_SHIP_DISPATCH");
        }
        if matches_ship(authoritative) {
            Ok(Some(authoritative))
        } else {
            Err("UNPROVEN_SHIP_DISPATCH")
        }
    }

    fn collect_prior_peer_reads(
        &mut self,
        task: &crate::guard::plan::PlanTask,
        row: &ParsedProgressRow,
        rec: Option<&DispatchRecord>,
        is_research: bool,
        checking_proof: bool,
        effective_watched: &mut Vec<String>,
    ) -> Vec<(String, Vec<String>)> {
        let mut provenance_anchors: Vec<(String, Vec<String>)> = Vec::new();
        if !checking_proof {
            return provenance_anchors;
        }
        let mut record_prov_reads = |base: &str, raw_reads: &[String]| {
            if !is_hex40(base) {
                return;
            }
            let safe = filter_safe_rel_paths(raw_reads);
            if safe.is_empty() {
                return;
            }
            if let Some((_, existing)) = provenance_anchors.iter_mut().find(|(b, _)| b == base) {
                for p in safe {
                    push_unique_str(existing, p);
                }
            } else {
                provenance_anchors.push((base.to_string(), safe));
            }
        };
        let mut peeked_rcpt: Option<Option<crate::guard::verify::PeekedReceiptBinding>> = None;
        let mut get_peeked = || {
            peeked_rcpt
                .get_or_insert_with(|| {
                    self.evidence_index
                        .find_task_receipt_candidate(self.run_dir, Some(row), &task.id)
                        .and_then(|p| {
                            crate::guard::verify::peek_receipt_attempt_binding(&p, &task.id)
                        })
                })
                .clone()
        };
        if let Some(b) = get_peeked().filter(|b| b.is_reused_receipt) {
            if !b.reused_read_paths.is_empty() {
                record_prov_reads(&b.reused_base_sha, &b.reused_read_paths);
            }
            for (hop_run_id, hop_attempt_id, hop_receipt) in [
                (
                    b.reused_from_run_id.as_str(),
                    b.reused_from_attempt_id.as_str(),
                    b.reused_from_receipt.as_str(),
                ),
                (
                    b.origin_run_id.as_str(),
                    b.origin_attempt_id.as_str(),
                    b.origin_receipt.as_str(),
                ),
            ] {
                if hop_attempt_id.is_empty() {
                    continue;
                }
                if hop_run_id.is_empty() || run_id_eq(hop_run_id, self.target_run_id) {
                    if let Some(src_rec) = self
                        .dispatches
                        .iter()
                        .find(|d| d.attempt_id == hop_attempt_id)
                    {
                        record_prov_reads(
                            &src_rec.base_sha,
                            src_rec
                                .read_snapshot
                                .as_deref()
                                .unwrap_or(&src_rec.read_paths),
                        );
                    }
                } else if let Ok(Some(hrdir)) =
                    resolve_sibling_run_dir(self.run_dir, hop_run_id, hop_receipt)
                {
                    if let Ok(hdisps) = load_dispatch_records(&hrdir) {
                        if let Some(src_rec) =
                            hdisps.iter().find(|d| d.attempt_id == hop_attempt_id)
                        {
                            record_prov_reads(
                                &src_rec.base_sha,
                                src_rec
                                    .read_snapshot
                                    .as_deref()
                                    .unwrap_or(&src_rec.read_paths),
                            );
                        }
                    }
                }
            }
        }
        let Some(rec) = rec else {
            return provenance_anchors;
        };
        if !is_research {
            if row.impl_agent.is_empty() {
                for other in self.dispatches.iter().filter(|other| {
                    other.task_id == task.id
                        && other.state.is_completed()
                        && other.dispatch_fingerprint == rec.dispatch_fingerprint
                        && (rec.attempt_seq.is_none()
                            || other.attempt_seq == rec.attempt_seq
                            || other.base_sha == rec.base_sha)
                }) {
                    push_dispatch_reads(effective_watched, other);
                }
                return provenance_anchors;
            }
            for other in self.dispatches.iter().filter(|other| {
                let is_prior_attempt = match (other.attempt_seq, rec.attempt_seq) {
                    (Some(oseq), Some(rseq)) => oseq != rseq,
                    _ => other.agent_id != rec.agent_id,
                };
                other.task_id == task.id
                    && is_prior_attempt
                    && other.state.is_completed()
                    && other.dispatch_fingerprint == rec.dispatch_fingerprint
                    && other.base_sha == rec.base_sha
            }) {
                let binding_opt = get_peeked();
                let attempt_proven_fresh = rec.attempt_seq.is_some()
                    && binding_opt.as_ref().is_some_and(|b| {
                        b.is_fresh_nonzero
                            && !b.is_reused_receipt
                            && b.reused_from_attempt_id.is_empty()
                            && b.origin_attempt_id.is_empty()
                            && b.attempt_seq == rec.attempt_seq
                    });
                let ts_opt = binding_opt.and_then(|b| b.fresh_timestamp_utc);
                let fresh_after_other = attempt_proven_fresh
                    || ts_opt.as_deref().is_some_and(|ts| {
                        crate::fs::valid_timestamp_utc(&other.exited_at_utc)
                            && crate::fs::valid_timestamp_utc(&rec.recorded_at_utc)
                            && ts > other.exited_at_utc.as_str()
                            && ts > rec.recorded_at_utc.as_str()
                    });
                if !fresh_after_other {
                    push_dispatch_reads(effective_watched, other);
                }
            }
            return provenance_anchors;
        }
        if row.commit_shas.is_empty() {
            if let Some(stage) = canonical_research_output_stage(&row.phase) {
                if !matches!(stage.as_str(), "G" | "H" | "I" | "J" | "K") {
                    for other in self.dispatches.iter().filter(|other| {
                        other.task_id == task.id
                            && research_stage_matches(&stage, &other.stage)
                            && other.state.is_completed()
                            && other.dispatch_fingerprint == rec.dispatch_fingerprint
                            && other.base_sha == rec.base_sha
                    }) {
                        push_dispatch_reads(effective_watched, other);
                    }
                }
            }
        }
        provenance_anchors
    }

    fn evaluate_task_proofs(&mut self) -> Result<TaskProofOutcome, B3Error> {
        let mut out = TaskProofOutcome {
            task_fps: BTreeMap::new(),
            changed_task_ids: super::plan::task_id_list(self.opts.changed_tasks_csv)
                .into_iter()
                .collect(),
            valid_completed_work: Vec::new(),
            stale_or_unproven_work: Vec::new(),
            proven_verified_outputs: Vec::new(),
            unintegrated_tasks: Vec::new(),
            integration_prereqs: Vec::new(),
            uncommitted_shared_outputs: BTreeMap::new(),
            next_checks: Vec::new(),
        };
        let mut seen_completed_commits: HashMap<String, String> = HashMap::new();
        let mut unverifiable_commit_diffs = HashSet::new();

        let plan_ctx = PlanContractContext::new(self.plan);
        out.task_fps = plan_ctx.compute_all_task_contract_fps()?;
        let other_plan_name = if self.is_research_ns {
            "master-plan.md"
        } else {
            "research-plan.md"
        };
        let other_plan_exists = !matches!(
            fs::symlink_metadata(self.run_dir.join(other_plan_name)),
            Err(e) if e.kind() == ErrorKind::NotFound
        );
        let preloaded_known_ids: Option<Vec<String>> = if other_plan_exists {
            None
        } else {
            let mut ids = Vec::with_capacity(self.plan.tasks.len());
            for rec in self.dispatches {
                push_unique_str(&mut ids, rec.task_id.clone());
            }
            for row in &self.progress.rows {
                push_unique_str(&mut ids, row.id.clone());
            }
            for task in &self.plan.tasks {
                push_unique_str(&mut ids, task.id.clone());
            }
            Some(ids)
        };
        let verify_preload = RunVerifyPreload {
            run_dir: self.run_dir,
            schema_mode: self.schema_mode,
            known_ids: preloaded_known_ids.as_deref(),
            dispatches: self.dispatches,
            task_fps: (!other_plan_exists
                && self.malformed_reasons.is_empty()
                && !out.task_fps.is_empty())
            .then_some(&out.task_fps),
            case_insensitive: self.case_insensitive,
        };

        let empty_row = ParsedProgressRow::default();
        for task in &self.plan.tasks {
            let fp = out.task_fps.get(&task.id).cloned().unwrap_or_default();

            let active_rec = self
                .dispatches
                .iter()
                .find(|r| r.state.is_active() && r.task_id == task.id);
            let active_at = self
                .progress
                .active_table_rows
                .iter()
                .find(|at| at.work_id == task.id);
            let row = match self.progress.rows.iter().find(|r| r.id == task.id) {
                Some(r) => r,
                None if active_rec.is_some() || active_at.is_some() => &empty_row,
                None => continue,
            };
            if !row.spec_fingerprint.is_empty() && row.spec_fingerprint != fp {
                out.changed_task_ids.insert(task.id.clone());
                out.stale_or_unproven_work
                    .push(format!("{}:CONTRACT_FINGERPRINT_CHANGED", task.id));
                continue;
            }

            let blocked_claim = plan_ctx
                .claims_for_unit(&task.id)
                .iter()
                .copied()
                .find(|c| is_claim_blocked(&c.dispute_status, &c.class));
            if let Some(bc) = blocked_claim {
                self.ev.unproven.push(format!(
                    "{}:claim:{}:{}:{}",
                    task.id, bc.claim_id, bc.dispute_status, bc.class
                ));
            }

            let task_base = if row.base_sha.is_empty() {
                self.progress.run_base_sha.as_str()
            } else {
                row.base_sha.as_str()
            };
            let cp_status = row.checkpoint_status();
            if let TaskCheckpointStatus::Unknown(ref tok) = cp_status {
                push_unique_str(
                    &mut self.malformed_reasons,
                    format!("invalid_task_status({}:{tok})", task.id),
                );
                out.changed_task_ids.insert(task.id.clone());
                continue;
            }
            let completed = cp_status.is_completed();
            let integration = row.integration_state();
            let is_done_or_ready = completed
                || matches!(
                    integration,
                    Some(IntegrationState::OutputReady | IntegrationState::Integrated)
                );
            let mut effective_watched = row.watched_paths.clone();
            let consumed_fs = collect_task_consumed_fs_paths_with_context(&plan_ctx, task);
            for p in filter_safe_rel_paths(&row.read_only_deps)
                .into_iter()
                .chain(filter_safe_rel_paths(&task.watched_paths))
                .chain(filter_safe_rel_paths(&consumed_fs))
            {
                push_unique_str(&mut effective_watched, p);
            }
            let is_research = self.plan.kind == PlanKind::ResearchShip;
            let checking_proof = is_done_or_ready || cp_status.is_verified();
            let mut worker_rec = active_rec;
            if is_research && checking_proof {
                match self.research_proof_dispatch(row, &fp) {
                    Ok(rec) => worker_rec = rec,
                    Err(reason) => {
                        out.stale_or_unproven_work
                            .push(format!("{}:{reason}", task.id));
                        out.changed_task_ids.insert(task.id.clone());
                        continue;
                    }
                }
            } else if !is_research && checking_proof {
                match self.ship_proof_dispatch(row, &fp) {
                    Ok(rec) => worker_rec = rec,
                    Err(reason) => {
                        out.stale_or_unproven_work
                            .push(format!("{}:{reason}", task.id));
                        out.changed_task_ids.insert(task.id.clone());
                        continue;
                    }
                }
            }
            let is_isolated = worker_rec
                .map(|rec| rec.mode)
                .or_else(|| DispatchMode::parse_ci(&row.mode))
                .is_some_and(DispatchMode::is_isolated);
            let effective_owned = if let Some(rec) = worker_rec {
                if rec.mode.is_read_only() {
                    Vec::new()
                } else if !rec.write_paths.is_empty() {
                    filter_safe_rel_paths(&rec.write_paths)
                } else {
                    filter_safe_rel_paths(&task.scope)
                }
            } else if DispatchMode::parse_ci(&row.mode).is_some_and(DispatchMode::is_read_only)
                && !is_done_or_ready
            {
                Vec::new()
            } else {
                filter_safe_rel_paths(&task.scope)
            };
            if let Some(rec) = worker_rec {
                push_dispatch_reads(&mut effective_watched, rec);
            }
            let provenance_anchors = self.collect_prior_peer_reads(
                task,
                row,
                worker_rec,
                is_research,
                checking_proof,
                &mut effective_watched,
            );
            if let Some(at) = active_at {
                for p in filter_safe_rel_paths(&at.read_paths) {
                    push_unique_str(&mut effective_watched, p);
                }
            }
            let mut non_iso_dispatch_base: Option<&str> = None;
            if let Some(rec) = worker_rec {
                if checking_proof && (rec.base_sha.is_empty() || !is_hex40(&rec.base_sha)) {
                    out.stale_or_unproven_work
                        .push(format!("{}:INCONSISTENT_DISPATCH_BASE_SHA", task.id));
                    out.changed_task_ids.insert(task.id.clone());
                    continue;
                }
                if checking_proof && !row.commit_shas.is_empty() {
                    let lineage_ok = !rec.mode.is_read_only()
                        && is_hex40(&rec.base_sha)
                        && row.commit_shas.iter().all(|csha| {
                            is_hex40(csha)
                                && csha != &rec.base_sha
                                && cached_is_ancestor(
                                    self.wt_root,
                                    &rec.base_sha,
                                    csha,
                                    &mut self.ancestry_cache,
                                )
                                .unwrap_or(false)
                        });
                    if !lineage_ok {
                        out.stale_or_unproven_work
                            .push(format!("{}:INCONSISTENT_DISPATCH_BASE_SHA", task.id));
                        out.changed_task_ids.insert(task.id.clone());
                        continue;
                    }
                }
                // A private isolated base can still be awaiting integration. Use it
                // for parent freshness only once it belongs to the live history.
                let isolated_base_visible = is_isolated
                    && is_hex40(&rec.base_sha)
                    && cached_is_ancestor(
                        self.wt_root,
                        &rec.base_sha,
                        self.live_head,
                        &mut self.ancestry_cache,
                    )
                    .unwrap_or(false);
                if (!is_isolated || isolated_base_visible) && !rec.base_sha.is_empty() {
                    let base_ok = is_hex40(&rec.base_sha)
                        && cached_is_ancestor(
                            self.wt_root,
                            &rec.base_sha,
                            self.live_head,
                            &mut self.ancestry_cache,
                        )
                        .unwrap_or(false);
                    let chain_ok = row.approach_at_sha.is_empty()
                        || (is_hex40(&row.approach_at_sha)
                            && (cached_is_ancestor(
                                self.wt_root,
                                &row.approach_at_sha,
                                &rec.base_sha,
                                &mut self.ancestry_cache,
                            )
                            .unwrap_or(false)
                                || cached_is_ancestor(
                                    self.wt_root,
                                    &rec.base_sha,
                                    &row.approach_at_sha,
                                    &mut self.ancestry_cache,
                                )
                                .unwrap_or(false)));
                    if !base_ok || !chain_ok {
                        out.stale_or_unproven_work
                            .push(format!("{}:INCONSISTENT_DISPATCH_BASE_SHA", task.id));
                        out.changed_task_ids.insert(task.id.clone());
                        continue;
                    }
                    non_iso_dispatch_base = Some(rec.base_sha.as_str());
                }
            }
            let fresh_anchor = if !row.approach_at_sha.is_empty() {
                if let Some(db) = non_iso_dispatch_base {
                    if db != row.approach_at_sha
                        && cached_is_ancestor(
                            self.wt_root,
                            db,
                            &row.approach_at_sha,
                            &mut self.ancestry_cache,
                        )
                        .unwrap_or(false)
                    {
                        db
                    } else {
                        row.approach_at_sha.as_str()
                    }
                } else {
                    row.approach_at_sha.as_str()
                }
            } else if let Some(db) = non_iso_dispatch_base {
                if !row.base_sha.is_empty()
                    && row.base_sha != db
                    && is_hex40(&row.base_sha)
                    && cached_is_ancestor(self.wt_root, &row.base_sha, db, &mut self.ancestry_cache)
                        .unwrap_or(false)
                {
                    row.base_sha.as_str()
                } else {
                    db
                }
            } else {
                task_base
            };
            let case_ins = self.case_insensitive;
            let check_fresh =
                |rev_c: &mut HashMap<String, String>,
                 anc_c: &mut HashMap<(String, String), bool>,
                 diff_c: &mut HashMap<String, Vec<String>>| {
                    check_freshness_with_snapshot(
                        self.wt_root,
                        self.live_head,
                        fresh_anchor,
                        if task_base.is_empty() {
                            fresh_anchor
                        } else {
                            task_base
                        },
                        &effective_watched,
                        &effective_owned,
                        self.combined_ignore,
                        &self.wt_maps.dirty_all,
                        case_ins,
                        rev_c,
                        anc_c,
                        diff_c,
                    )
                };
            let check_provenance_fresh = |rev_c: &mut HashMap<String, String>,
                                          anc_c: &mut HashMap<(String, String), bool>,
                                          diff_c: &mut HashMap<String, Vec<String>>|
             -> Vec<B3Error> {
                let mut errs = Vec::new();
                for (pbase, preads) in &provenance_anchors {
                    if let Err(e) = check_freshness_with_snapshot(
                        self.wt_root,
                        self.live_head,
                        pbase,
                        pbase,
                        preads,
                        &effective_owned,
                        self.combined_ignore,
                        &self.wt_maps.dirty_all,
                        case_ins,
                        rev_c,
                        anc_c,
                        diff_c,
                    ) {
                        errs.push(e);
                    }
                }
                errs
            };
            if !row.readiness.is_empty() && !matches!(row.readiness.as_str(), "draft" | "ready") {
                out.stale_or_unproven_work
                    .push(format!("{}:INVALID_READINESS({})", task.id, row.readiness));
                out.changed_task_ids.insert(task.id.clone());
                continue;
            }
            let has_unaffected_active_dispatch = cp_status.is_in_progress()
                && self.dispatches.iter().any(|rec| {
                    rec.state.is_active()
                        && rec.task_id == task.id
                        && rec.dispatch_fingerprint == fp
                        && self.is_valid_active_dispatch_version(&rec.dispatch_plan_version)
                        && progress_matches_dispatch_ci(
                            row,
                            rec,
                            is_research,
                            self.case_insensitive,
                        )
                        && lookup_host_state(self.host_map, &rec.task_id, &rec.agent_id)
                            != HostWorkerState::Failed
                        && match self.plan.kind {
                            PlanKind::Ship => {
                                !row.plan_version.is_empty()
                                    && row.plan_version == rec.dispatch_plan_version
                            }
                            PlanKind::ResearchShip => {
                                row.plan_version.is_empty()
                                    || row.plan_version == rec.dispatch_plan_version
                            }
                        }
                });
            if !has_unaffected_active_dispatch {
                let (expected_pv, have_pv) = match self.plan.kind {
                    PlanKind::Ship => (
                        if !self.plan.version.trim().is_empty() {
                            self.plan.version.trim()
                        } else {
                            self.progress.plan_version.trim()
                        },
                        row.plan_version.trim(),
                    ),
                    PlanKind::ResearchShip => (
                        self.plan.version.trim(),
                        if !row.plan_version.trim().is_empty() {
                            row.plan_version.trim()
                        } else {
                            self.progress.plan_version.trim()
                        },
                    ),
                };
                if !expected_pv.is_empty()
                    && ((row.readiness == "ready" && have_pv.is_empty())
                        || (!have_pv.is_empty()
                            && have_pv != expected_pv
                            && (row.readiness == "ready" || is_done_or_ready)))
                {
                    let have = if have_pv.is_empty() {
                        "missing"
                    } else {
                        have_pv
                    };
                    out.stale_or_unproven_work.push(format!(
                        "{}:STALE_APPROACH_PLAN_VERSION(have={have},need={expected_pv})",
                        task.id
                    ));
                    out.changed_task_ids.insert(task.id.clone());
                    continue;
                }
            }
            if self.plan.kind == PlanKind::ResearchShip {
                if let Some(stg) = canonical_research_output_stage(&row.phase) {
                    if !producer_supports_stage(
                        &self.progress.mode,
                        &task.implication,
                        stg.as_bytes()[0] as char,
                    ) {
                        out.stale_or_unproven_work
                            .push(format!("{}:UNSUPPORTED_RESEARCH_STAGE({stg})", task.id));
                        out.changed_task_ids.insert(task.id.clone());
                        continue;
                    }
                }
            }
            if row.readiness == "ready" {
                match self.plan.kind {
                    PlanKind::Ship => {
                        if row.spec_fingerprint.is_empty()
                            || !is_hex40(&row.approach_at_sha)
                            || !cached_is_ancestor(
                                self.wt_root,
                                &row.approach_at_sha,
                                self.live_head,
                                &mut self.ancestry_cache,
                            )
                            .unwrap_or(false)
                        {
                            out.stale_or_unproven_work
                                .push(format!("{}:UNSUPPORTED_READINESS_CLAIM", task.id));
                            out.changed_task_ids.insert(task.id.clone());
                            continue;
                        }
                    }
                    PlanKind::ResearchShip => {
                        let Some(stg) = canonical_research_output_stage(&row.phase) else {
                            out.stale_or_unproven_work
                                .push(format!("{}:UNSUPPORTED_READINESS_CLAIM", task.id));
                            out.changed_task_ids.insert(task.id.clone());
                            continue;
                        };
                        let anchor = if !row.approach_at_sha.is_empty() {
                            row.approach_at_sha.as_str()
                        } else {
                            row.base_sha.as_str()
                        };
                        if row.spec_fingerprint.is_empty()
                            || !is_hex40(anchor)
                            || !cached_is_ancestor(
                                self.wt_root,
                                anchor,
                                self.live_head,
                                &mut self.ancestry_cache,
                            )
                            .unwrap_or(false)
                        {
                            out.stale_or_unproven_work
                                .push(format!("{}:UNSUPPORTED_READINESS_CLAIM", task.id));
                            out.changed_task_ids.insert(task.id.clone());
                            continue;
                        }
                        if stg != "C" {
                            let req_sids = collect_required_sources(self.plan, task);
                            let mut blocked_reason: Option<String> = None;
                            if req_sids.is_empty() && matches!(stg.as_str(), "D" | "E" | "F") {
                                blocked_reason =
                                    Some("MISSING_RESEARCH_SOURCE_EVIDENCE".to_string());
                            } else {
                                for sid in &req_sids {
                                    match self.ev.source_status.get(sid).map(String::as_str) {
                                        Some("FRESH") => {}
                                        Some("STALE") => {
                                            blocked_reason =
                                                Some(format!("SOURCE_MANIFEST_STALE({sid})"));
                                            break;
                                        }
                                        _ => {
                                            blocked_reason = Some(format!(
                                                "MISSING_RESEARCH_SOURCE_EVIDENCE({sid})"
                                            ));
                                            break;
                                        }
                                    }
                                }
                            }
                            if let Some(reason) = blocked_reason {
                                out.stale_or_unproven_work
                                    .push(format!("{}:{reason}", task.id));
                                out.changed_task_ids.insert(task.id.clone());
                                continue;
                            }
                        }
                    }
                }
            }
            if row.readiness == "draft" && is_done_or_ready {
                out.stale_or_unproven_work
                    .push(format!("{}:READINESS_STILL_DRAFT", task.id));
                out.changed_task_ids.insert(task.id.clone());
                continue;
            }
            if let Some(cell) =
                IntegrationState::invalid_for_status(&cp_status, integration.as_ref())
            {
                out.stale_or_unproven_work
                    .push(format!("{}:INVALID_INTEGRATION({cell})", task.id));
                out.changed_task_ids.insert(task.id.clone());
                continue;
            }
            if !is_done_or_ready {
                if !effective_watched.is_empty()
                    && (active_rec.is_some()
                        || active_at.is_some()
                        || !row.approach_at_sha.is_empty()
                        || row.readiness == "ready"
                        || cp_status.is_in_progress()
                        || cp_status.is_verified())
                {
                    if let Err(e) = check_fresh(
                        &mut self.rev_cache,
                        &mut self.ancestry_cache,
                        &mut self.diff_cache,
                    ) {
                        out.stale_or_unproven_work
                            .push(format!("{}:{}", task.id, e.message));
                        out.changed_task_ids.insert(task.id.clone());
                    }
                }
                for e in check_provenance_fresh(
                    &mut self.rev_cache,
                    &mut self.ancestry_cache,
                    &mut self.diff_cache,
                ) {
                    out.stale_or_unproven_work
                        .push(format!("{}:{}", task.id, e.message));
                    out.changed_task_ids.insert(task.id.clone());
                }
                continue;
            }

            if completed && matches!(integration, Some(IntegrationState::Pending)) {
                out.stale_or_unproven_work
                    .push(format!("{}:PENDING_INTEGRATION", task.id));
                out.changed_task_ids.insert(task.id.clone());
                continue;
            }

            let mut proof_reasons: Vec<String> = Vec::new();
            let mut isolated_unintegrated = false;

            if blocked_claim.is_some() {
                proof_reasons.push("BLOCKED_RESEARCH_CLAIM".to_string());
            }
            match row.review_verdict() {
                TaskReviewVerdict::Negative(tok) => {
                    proof_reasons.push(format!("REVIEW_{}", tok.to_ascii_uppercase()));
                }
                verdict if cp_status.requires_review_evidence() => match verdict {
                    TaskReviewVerdict::Missing => {
                        proof_reasons.push("MISSING_REVIEW_EVIDENCE".to_string());
                    }
                    TaskReviewVerdict::Pass { .. } => {
                        // Valid positive task review token.
                    }
                    TaskReviewVerdict::NotApplicable => {
                        let phase_check = row.phase.trim().to_ascii_uppercase();
                        let docs_or_tests_only = !task.scope.is_empty()
                            && task.scope.iter().all(|p| {
                                p != "."
                                    && (crate::guard::scope::test_doc_or_asset_path(p)
                                        || crate::fs::test_test_path(p))
                            });
                        if !(self.plan.kind == PlanKind::ResearchShip
                            && matches!(phase_check.as_str(), "C" | "D")
                            && docs_or_tests_only)
                        {
                            proof_reasons.push(format!(
                                "REVIEW_INCOMPLETE({})",
                                row.review.trim().to_ascii_uppercase()
                            ));
                        }
                    }
                    TaskReviewVerdict::Incomplete(tok) => {
                        proof_reasons
                            .push(format!("REVIEW_INCOMPLETE({})", tok.to_ascii_uppercase()));
                    }
                    TaskReviewVerdict::Negative(_) => unreachable!(),
                },
                _ => {}
            }
            if matches!(integration, Some(IntegrationState::Integrated)) && !completed {
                proof_reasons.push("CONTRADICTORY_INTEGRATED_NOT_COMPLETED".to_string());
            }
            if !cp_status.allows_output_integration()
                && matches!(
                    integration,
                    Some(IntegrationState::OutputReady | IntegrationState::Integrated)
                )
            {
                proof_reasons.push(format!(
                    "CONTRADICTORY_{}_WITH_OUTPUT",
                    row.status.to_ascii_uppercase()
                ));
            }
            let phase_up = row.phase.trim().to_ascii_uppercase();
            let valid_research_phase =
                row.phase.trim().is_empty() || canonical_research_stage(&row.phase).is_some();
            if self.plan.kind == PlanKind::ResearchShip && !valid_research_phase {
                proof_reasons.push(format!("INVALID_RESEARCH_PHASE({})", row.phase));
            }
            // F07: Distinguish lifecycle phases (`A`, `B`, empty) from unit verified output stages (`C..=K`).
            let research_output_stage = if self.plan.kind == PlanKind::ResearchShip {
                canonical_research_output_stage(&row.phase)
            } else {
                None
            };
            if self.plan.kind == PlanKind::ResearchShip
                && valid_research_phase
                && research_output_stage.is_none()
            {
                if row.phase.trim().is_empty() {
                    proof_reasons.push("MISSING_RESEARCH_OUTPUT_STAGE".to_string());
                } else {
                    proof_reasons.push(format!("INVALID_RESEARCH_OUTPUT_STAGE({})", phase_up));
                }
            }
            let requires_commit =
                (self.plan.kind == PlanKind::Ship && completed && !task.scope.is_empty())
                    || is_isolated
                    || (self.plan.kind == PlanKind::ResearchShip
                        && completed
                        && matches!(phase_up.as_str(), "G" | "H" | "I" | "J" | "K")
                        && !task.scope.is_empty());
            if requires_commit && row.commit_shas.is_empty() {
                proof_reasons.push("MISSING_COMMIT_SHA".to_string());
            }

            for csha in &row.commit_shas {
                if !is_hex40(csha) {
                    proof_reasons.push(format!("INVALID_COMMIT_SHA({csha})"));
                    continue;
                }
                if completed {
                    if let Some(prev_tid) = seen_completed_commits.get(csha) {
                        if prev_tid != &task.id {
                            proof_reasons.push(format!("DUPLICATE_TASK_COMMIT({csha}:{prev_tid})"));
                        }
                    } else {
                        seen_completed_commits.insert(csha.clone(), task.id.clone());
                    }
                }
                for (base_ref, tag) in [
                    (&self.progress.run_base_sha, "RUN_BASE"),
                    (&row.base_sha, "TASK_BASE"),
                ] {
                    if !base_ref.is_empty()
                        && !cached_is_ancestor(
                            self.wt_root,
                            base_ref,
                            csha,
                            &mut self.ancestry_cache,
                        )
                        .unwrap_or(false)
                    {
                        proof_reasons.push(format!("COMMIT_NOT_DESCENDING_{tag}({csha})"));
                    }
                }
                if !cached_is_ancestor(self.wt_root, csha, self.live_head, &mut self.ancestry_cache)
                    .unwrap_or(false)
                {
                    if is_isolated {
                        isolated_unintegrated = true;
                        out.unintegrated_tasks.push(task.id.clone());
                        out.integration_prereqs.push(IntegrationPrereq::Integrate {
                            task_id: task.id.clone(),
                            sha: csha.clone(),
                        });
                    } else {
                        proof_reasons.push(format!("COMMIT_NOT_ANCESTOR_OF_HEAD({csha})"));
                    }
                }
            }

            if !effective_watched.is_empty() {
                if row.commit_shas.is_empty()
                    || isolated_unintegrated
                    || worker_rec.is_some_and(|rec| rec.state.is_active())
                {
                    if let Err(e) = check_fresh(
                        &mut self.rev_cache,
                        &mut self.ancestry_cache,
                        &mut self.diff_cache,
                    ) {
                        if e.code == 2 {
                            out.changed_task_ids.insert(task.id.clone());
                        }
                        proof_reasons.push(e.message);
                    }
                } else {
                    let last_sha = row.commit_shas.last().map(String::as_str).unwrap_or("");
                    let mut ro_watched = Vec::new();
                    let mut owned_watched = Vec::new();
                    for w in &effective_watched {
                        if effective_owned
                            .iter()
                            .any(|o| path_matches_prefix(w, o, self.case_insensitive))
                        {
                            owned_watched.push(w.clone());
                        } else {
                            ro_watched.push(w.clone());
                        }
                    }
                    if !ro_watched.is_empty() {
                        if let Err(e) = check_freshness_with_snapshot(
                            self.wt_root,
                            self.live_head,
                            fresh_anchor,
                            if task_base.is_empty() {
                                fresh_anchor
                            } else {
                                task_base
                            },
                            &ro_watched,
                            &effective_owned,
                            self.combined_ignore,
                            &self.wt_maps.dirty_all,
                            case_ins,
                            &mut self.rev_cache,
                            &mut self.ancestry_cache,
                            &mut self.diff_cache,
                        ) {
                            if e.code == 2 {
                                out.changed_task_ids.insert(task.id.clone());
                            }
                            proof_reasons.push(e.message);
                        }
                    }
                    if !owned_watched.is_empty() && is_hex40(last_sha) {
                        if let Err(e) = check_freshness_with_snapshot(
                            self.wt_root,
                            self.live_head,
                            last_sha,
                            last_sha,
                            &owned_watched,
                            &effective_owned,
                            self.combined_ignore,
                            &self.wt_maps.dirty_all,
                            case_ins,
                            &mut self.rev_cache,
                            &mut self.ancestry_cache,
                            &mut self.diff_cache,
                        ) {
                            if e.code == 2 {
                                out.changed_task_ids.insert(task.id.clone());
                            }
                            proof_reasons.push(e.message);
                        }
                    }
                }
            }
            for e in check_provenance_fresh(
                &mut self.rev_cache,
                &mut self.ancestry_cache,
                &mut self.diff_cache,
            ) {
                if e.code == 2 {
                    out.changed_task_ids.insert(task.id.clone());
                }
                proof_reasons.push(e.message);
            }

            if isolated_unintegrated {
                match integration {
                    None => proof_reasons.push("LEGACY_INTEGRATION_NOT_IN_CHECKOUT".to_string()),
                    Some(IntegrationState::Integrated) => {
                        proof_reasons.push("CONTRADICTORY_INTEGRATED_NOT_IN_CHECKOUT".to_string())
                    }
                    _ => {}
                }
            }
            let in_owned_scope = |path: &str| {
                !test_checkpoint_path(path)
                    && task
                        .scope
                        .iter()
                        .any(|scope| path_matches_prefix(path, scope, self.case_insensitive))
            };
            if !isolated_unintegrated && !row.commit_shas.is_empty() {
                let is_valid_commit_hex = |s: &str| -> bool {
                    (7..=64).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_hexdigit())
                };
                let last_sha = row.commit_shas.last().map(String::as_str).unwrap_or("");
                if !is_valid_commit_hex(last_sha) {
                    proof_reasons.push(format!("INVALID_COMMIT_SHA({last_sha})"));
                } else {
                    for csha in &row.commit_shas {
                        if csha == last_sha {
                            continue;
                        }
                        if !is_valid_commit_hex(csha) {
                            proof_reasons.push(format!("INVALID_COMMIT_SHA({csha})"));
                            continue;
                        }
                        match cached_is_ancestor(
                            self.wt_root,
                            csha,
                            last_sha,
                            &mut self.ancestry_cache,
                        ) {
                            Ok(true) => {}
                            Ok(false) | Err(_) => {
                                proof_reasons
                                    .push(format!("COMMIT_NOT_ANCESTOR_OF_TARGET({csha})"));
                            }
                        }
                    }
                    if last_sha != self.live_head && !task.scope.is_empty() {
                        let no_env: [(&str, &str); 0] = [];
                        let diff_key = format!("{last_sha}..{}", self.live_head);
                        let post_changed_res = if let Some(cached) = self.diff_cache.get(&diff_key)
                        {
                            Ok(cached.clone())
                        } else if unverifiable_commit_diffs.contains(&diff_key) {
                            Err(())
                        } else {
                            match crate::git::run_git_paths_z(
                                self.wt_root,
                                &[
                                    "diff",
                                    "--no-ext-diff",
                                    "--no-renames",
                                    "--name-only",
                                    "-z",
                                    last_sha,
                                    self.live_head,
                                    "--",
                                ],
                                crate::git::GitZMode::Names,
                                "GIT_ERROR",
                                &no_env,
                            ) {
                                Ok(paths) => {
                                    self.diff_cache.insert(diff_key, paths.clone());
                                    Ok(paths)
                                }
                                Err(_) => {
                                    unverifiable_commit_diffs.insert(diff_key);
                                    Err(())
                                }
                            }
                        };
                        match post_changed_res {
                            Ok(post_changed) => {
                                if post_changed.iter().any(|path| in_owned_scope(path)) {
                                    proof_reasons
                                        .push(format!("SCOPE_MODIFIED_AFTER_COMMIT({last_sha})"));
                                    out.changed_task_ids.insert(task.id.clone());
                                }
                            }
                            Err(()) => {
                                proof_reasons.push(format!("COMMIT_DIFF_UNVERIFIABLE({last_sha})"));
                                out.changed_task_ids.insert(task.id.clone());
                            }
                        }
                    }
                    if self
                        .wt_maps
                        .dirty_all
                        .iter()
                        .any(|path| in_owned_scope(path))
                    {
                        proof_reasons.push(format!("SCOPE_DIRTY_AFTER_COMMIT({last_sha})"));
                        out.changed_task_ids.insert(task.id.clone());
                    }
                }
            }

            let parsed_task_req_cases = match parse_required_cases(&task.required_cases) {
                Ok(v) => v,
                Err(e) => {
                    proof_reasons.push(format!("INVALID_REQUIRED_CASE({e})"));
                    Vec::new()
                }
            };
            let need_verify_receipt = self.plan.kind == PlanKind::Ship
                || !parsed_task_req_cases.is_empty()
                || matches!(phase_up.as_str(), "G" | "H" | "I" | "J" | "K" | "");
            if let Some(rcpt_path) =
                self.evidence_index
                    .find_task_receipt_candidate(self.run_dir, Some(row), &task.id)
            {
                let rcpt_str = display_clean(&rcpt_path);
                let target_sha = row.commit_shas.last().map(String::as_str).unwrap_or("");
                let rel_csv = task.scope.join(",");
                let (vr, sum_opt) = test_verify_receipt_with_maps_and_cases(
                    self.wt_root,
                    &rcpt_str,
                    self.combined_ignore,
                    &task.verification,
                    &rel_csv,
                    target_sha,
                    "",
                    // Pre-commit task receipts retain their pre-commit `head_sha` (an ancestor of `target_sha`);
                    // `test_verify_receipt_with_maps_and_cases` validates ancestry plus exact scoped/config `tree_hash` at `target_sha`,
                    // while exact-commit CI and merge gates remain strictly exact-head.
                    true,
                    target_sha.is_empty().then_some(self.wt_maps),
                    Some(self.live_head),
                    &parsed_task_req_cases,
                    Some(&verify_preload),
                );
                match vr.state {
                    crate::guard::verify::VerificationState::FreshPass
                    | crate::guard::verify::VerificationState::ValidatedReuse => {
                        let chronology_ok = match worker_rec {
                            Some(rec) => sum_opt.as_ref().is_some_and(|s| {
                                is_hex40(&rec.base_sha)
                                    && is_hex40(&s.head_sha)
                                    && cached_is_ancestor(
                                        self.wt_root,
                                        &rec.base_sha,
                                        &s.head_sha,
                                        &mut self.ancestry_cache,
                                    )
                                    .unwrap_or(false)
                            }),
                            None => true,
                        };
                        match evaluate_receipt_binding(
                            &task.id,
                            self.target_run_id,
                            &fp,
                            self.schema_mode,
                            worker_rec,
                            sum_opt.as_ref(),
                            chronology_ok,
                        ) {
                            ReceiptBindingVerdict::Valid => {
                                self.ev
                                    .valid
                                    .push(format!("{}:verify:{}", task.id, rcpt_str));
                            }
                            ReceiptBindingVerdict::TaskMismatch(got_id) => {
                                proof_reasons.push(format!("VERIFY_TASK_MISMATCH(got={got_id})"));
                                self.ev
                                    .unproven
                                    .push(format!("{}:verify:task_mismatch({got_id})", task.id));
                            }
                            ReceiptBindingVerdict::RunMismatch { got, expected } => {
                                proof_reasons.push(format!(
                                    "VERIFY_RUN_MISMATCH(got={got},need={expected})"
                                ));
                                self.ev
                                    .unproven
                                    .push(format!("{}:verify:run_mismatch({got})", task.id));
                            }
                            ReceiptBindingVerdict::AttemptMissing(expected) => {
                                proof_reasons
                                    .push(format!("VERIFY_ATTEMPT_MISSING(need={expected})"));
                                self.ev.unproven.push(format!(
                                    "{}:verify:attempt_missing({expected})",
                                    task.id
                                ));
                            }
                            ReceiptBindingVerdict::AttemptMismatch { got, expected } => {
                                proof_reasons.push(format!(
                                    "VERIFY_ATTEMPT_MISMATCH(got={got},need={expected})"
                                ));
                                self.ev.unproven.push(format!(
                                    "{}:verify:attempt_mismatch({got}!={expected})",
                                    task.id
                                ));
                            }
                            ReceiptBindingVerdict::ContractMismatch => {
                                proof_reasons.push("VERIFY_CONTRACT_MISMATCH".to_string());
                                self.ev
                                    .stale
                                    .push(format!("{}:VERIFY_CONTRACT_MISMATCH", task.id));
                                out.changed_task_ids.insert(task.id.clone());
                            }
                            ReceiptBindingVerdict::PredatesDispatch(got_head) => {
                                proof_reasons.push(format!(
                                    "VERIFY_STALE: receipt_predates_dispatch(head={got_head})"
                                ));
                                self.ev.stale.push(format!(
                                    "{}:VERIFY_STALE: receipt_predates_dispatch",
                                    task.id
                                ));
                                out.changed_task_ids.insert(task.id.clone());
                            }
                        }
                    }
                    crate::guard::verify::VerificationState::Stale => {
                        proof_reasons.push(vr.message.clone());
                        self.ev.stale.push(format!("{}:{}", task.id, vr.message));
                        out.changed_task_ids.insert(task.id.clone());
                    }
                    crate::guard::verify::VerificationState::Missing => {
                        proof_reasons.push(vr.message.clone());
                        self.ev.missing.push(format!("{}:{}", task.id, vr.message));
                    }
                    crate::guard::verify::VerificationState::Failed
                    | crate::guard::verify::VerificationState::Timeout
                    | crate::guard::verify::VerificationState::InputMutated
                    | crate::guard::verify::VerificationState::Corrupt => {
                        proof_reasons.push(vr.message.clone());
                        if let Some(sum) = sum_opt {
                            self.ev.failed.push(format!(
                                "{}:{}(receipt_task={},status={},exit={},kind={},log={})",
                                task.id,
                                vr.message,
                                sum.task_id,
                                sum.status,
                                sum.exit_code,
                                sum.failure_kind,
                                sum.log_path
                            ));
                            if self.opts.include_logs {
                                if let Some(exc) =
                                    read_compact_log_excerpt(self.wt_root, &sum.log_path, 35)
                                {
                                    self.ev.log_excerpts.insert(task.id.clone(), exc);
                                }
                            }
                        } else {
                            self.ev.failed.push(format!("{}:{}", task.id, vr.message));
                        }
                    }
                    crate::guard::verify::VerificationState::Unproven => {
                        proof_reasons.push(vr.message.clone());
                        self.ev.unproven.push(format!("{}:{}", task.id, vr.message));
                        if vr.message.starts_with("VERIFY_CASE_UNPROVEN")
                            && !parsed_task_req_cases.is_empty()
                        {
                            out.next_checks.push(build_verify_next_check_hint(
                                self.wt_root,
                                self.run_dir,
                                &task.id,
                                &task.verification,
                                &parsed_task_req_cases,
                            ));
                        }
                    }
                }
            } else if need_verify_receipt {
                proof_reasons.push("MISSING_VERIFY_RECEIPT".to_string());
                self.ev.missing.push(format!("{}:verify:missing", task.id));
                out.next_checks.push(build_verify_next_check_hint(
                    self.wt_root,
                    self.run_dir,
                    &task.id,
                    &task.verification,
                    &parsed_task_req_cases,
                ));
            }

            // F01: Enforce validated manifest coverage for EVERY required research source (never accept row.evidence_refs).
            if self.plan.kind == PlanKind::ResearchShip {
                let req_sids = collect_required_sources(self.plan, task);
                if req_sids.is_empty() && !need_verify_receipt {
                    proof_reasons.push("MISSING_RESEARCH_SOURCE_EVIDENCE".to_string());
                } else {
                    for sid in &req_sids {
                        match self.ev.source_status.get(sid).map(String::as_str) {
                            Some("FRESH") => {}
                            Some("STALE") => {
                                proof_reasons.push(format!("SOURCE_MANIFEST_STALE({sid})"));
                                out.changed_task_ids.insert(task.id.clone());
                            }
                            Some(other) => {
                                proof_reasons.push(format!(
                                    "MISSING_RESEARCH_SOURCE_EVIDENCE({sid}:{other})"
                                ));
                            }
                            None => {
                                proof_reasons
                                    .push(format!("MISSING_RESEARCH_SOURCE_EVIDENCE({sid})"));
                            }
                        }
                    }
                }
            }

            let task_state = TaskState::from_checkpoint_and_proof(
                &cp_status,
                integration.as_ref(),
                !proof_reasons.is_empty(),
            );
            if task_state != TaskState::Invalidated {
                let row_mode = DispatchMode::parse_ci(&row.mode).or(if is_isolated {
                    Some(DispatchMode::IsolatedWrites)
                } else {
                    None
                });
                if isolated_unintegrated
                    || (is_isolated && !task_state.unlocks_dependents_in_mode(row_mode))
                {
                    // Isolated output must be both `integrated` and current before satisfying
                    // ordinary [A] or [A@output_ready] dependencies. Keep it out of
                    // `proven_verified_outputs` and `stale_or_unproven_work` so unrelated tasks
                    // stay runnable while `A` stays `AWAITING_INTEGRATION`.
                    if !isolated_unintegrated {
                        out.unintegrated_tasks.push(task.id.clone());
                        out.integration_prereqs
                            .push(IntegrationPrereq::MarkIntegrated {
                                task_id: task.id.clone(),
                            });
                    }
                } else {
                    let eff_int = if matches!(integration, Some(IntegrationState::OutputReady)) {
                        "output_ready"
                    } else {
                        "integrated"
                    };
                    let out_val = match research_output_stage {
                        Some(ref stg) => format!("{stg}:{eff_int}"),
                        None => eff_int.to_string(),
                    };
                    out.proven_verified_outputs
                        .push(format!("{}={out_val}", task.id));
                    if self.plan.kind == PlanKind::ResearchShip {
                        for cl in &self.plan.claims {
                            if (cl.unit == task.id || task.claims.contains(&cl.claim_id))
                                && !is_claim_blocked(&cl.dispute_status, &cl.class)
                            {
                                out.proven_verified_outputs
                                    .push(format!("{}={out_val}", cl.claim_id));
                            }
                        }
                    }
                    if eff_int == "integrated" {
                        out.valid_completed_work.push(task.id.clone());
                    } else if matches!(integration, Some(IntegrationState::OutputReady)) {
                        out.integration_prereqs
                            .push(IntegrationPrereq::CommitShared {
                                task_id: task.id.clone(),
                            });
                        if row.commit_shas.is_empty()
                            && !row_mode.is_some_and(DispatchMode::is_isolated)
                        {
                            let safe_scope: Vec<String> = task
                                .scope
                                .iter()
                                .map(|p| normalize_path_value(p))
                                .filter(|norm| {
                                    !norm.is_empty()
                                        && norm != "."
                                        && !is_protected_wave_path(norm)
                                        && test_wave_path_contained(self.wt_root, norm)
                                })
                                .collect();
                            if !safe_scope.is_empty() {
                                out.uncommitted_shared_outputs
                                    .insert(task.id.clone(), safe_scope);
                            }
                        }
                    }
                }
            } else {
                out.stale_or_unproven_work
                    .push(format!("{}:{}", task.id, proof_reasons.join("+")));
            }
        }
        Ok(out)
    }

    fn reconcile_reservations(&mut self, proofs: &mut TaskProofOutcome) -> Vec<ReservationSummary> {
        let mut reservations: Vec<ReservationSummary> = Vec::new();
        let mut reserved_ids: BTreeSet<String> = BTreeSet::new();

        let is_research = self.plan.kind == PlanKind::ResearchShip;
        for rec in self.dispatches.iter().filter(|r| r.state.is_active()) {
            if is_research && canonical_research_stage(&rec.stage).is_none() {
                push_unique_str(
                    &mut self.malformed_reasons,
                    format!("invalid_research_dispatch_stage({})", rec.task_id),
                );
            }
            if !reserved_ids.insert(rec.task_id.clone()) {
                push_unique_str(
                    &mut self.malformed_reasons,
                    format!("duplicate_active_dispatch({})", rec.task_id),
                );
                continue;
            }
            let host_state = lookup_host_state(self.host_map, &rec.task_id, &rec.agent_id);
            let cur_fp = proofs
                .task_fps
                .get(&rec.task_id)
                .map(String::as_str)
                .unwrap_or("");
            let fp_matches = !cur_fp.is_empty() && cur_fp == rec.dispatch_fingerprint;
            let same_ver = rec.dispatch_plan_version.trim() == self.plan.version.trim();
            let task_stale = proofs.changed_task_ids.contains(&rec.task_id);
            let valid_bump =
                !same_ver && self.is_forward_plan_bump(&rec.dispatch_plan_version) && !task_stale;
            let stage_unsupported = self.plan.kind == PlanKind::ResearchShip
                && canonical_research_output_stage(&rec.stage).is_some_and(|stg| {
                    let imp = self
                        .plan
                        .tasks
                        .iter()
                        .find(|t| t.id == rec.task_id)
                        .map(|t| t.implication.as_str())
                        .unwrap_or("");
                    !producer_supports_stage(&self.progress.mode, imp, stg.as_bytes()[0] as char)
                });
            let cls = match host_state {
                HostWorkerState::Failed => ReservationClassification::HostFailedAwaitingExit,
                _ if !fp_matches
                    || (!same_ver && !valid_bump)
                    || task_stale
                    || stage_unsupported =>
                {
                    ReservationClassification::StaleActiveWriter
                }
                HostWorkerState::Exited => ReservationClassification::AwaitingHostExitRecord,
                _ if valid_bump => ReservationClassification::UnaffectedActiveAcrossBump,
                _ => ReservationClassification::ActiveValid,
            };
            let eff_writes = if rec.mode.is_read_only() {
                Vec::new()
            } else if !rec.write_paths.is_empty() {
                rec.write_paths.clone()
            } else {
                self.plan
                    .tasks
                    .iter()
                    .find(|t| t.id == rec.task_id)
                    .map(|t| filter_safe_rel_paths(&t.scope))
                    .unwrap_or_default()
            };
            let eff_reads = active_dispatch_read_inputs(
                rec,
                Some(self.plan),
                Some(self.progress),
                &eff_writes,
                self.case_insensitive,
            );
            reservations.push(ReservationSummary {
                task_id: rec.task_id.clone(),
                agent_id: rec.agent_id.clone(),
                attempt_seq: rec.attempt_seq,
                attempt_id: rec.attempt_id.clone(),
                mode: rec.mode.as_str().to_string(),
                worker_root: exact_worker_root_path(&rec.worker_root),
                dispatch_plan_version: rec.dispatch_plan_version.clone(),
                dispatch_fingerprint: rec.dispatch_fingerprint.clone(),
                host_state,
                classification: cls,
                write_paths: eff_writes,
                read_paths: eff_reads,
                dispatch_read_paths: rec.read_paths.clone(),
                from_dispatch_file: true,
            });
        }

        let wt_top_canon = exact_worker_root_path(&self.wt_id.top_norm);
        let active_dispatch_for = |tid: &str| {
            self.dispatches
                .iter()
                .find(|r| r.state.is_active() && r.task_id == tid)
        };

        let mut active_table_by_task: HashMap<&str, Vec<&ParsedActiveTableRow>> = HashMap::new();
        for at in &self.progress.active_table_rows {
            active_table_by_task
                .entry(at.work_id.as_str())
                .or_default()
                .push(at);
        }
        let mut phase_checked_tasks: BTreeSet<&str> = BTreeSet::new();
        for tid in self
            .dispatches
            .iter()
            .filter(|r| r.state.is_active())
            .map(|r| r.task_id.as_str())
            .chain(
                self.progress
                    .rows
                    .iter()
                    .filter(|r| r.checkpoint_status().is_in_progress())
                    .map(|r| r.id.as_str()),
            )
            .chain(active_table_by_task.keys().copied())
        {
            phase_checked_tasks.insert(tid);
        }
        for tid in phase_checked_tasks {
            let disp_rec = active_dispatch_for(tid);
            let at_rows = active_table_by_task
                .get(tid)
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            let has_active_disp = disp_rec.is_some();
            let has_at_rows = !at_rows.is_empty();
            let prog_rows: Vec<&ParsedProgressRow> = self
                .progress
                .rows
                .iter()
                .filter(|r| {
                    let st = r.checkpoint_status();
                    r.id == tid
                        && (st.is_in_progress()
                            || (st.allows_active_dispatch() && (has_active_disp || has_at_rows)))
                })
                .collect();
            if !active_table_identities_consistent_ci(at_rows, self.case_insensitive) {
                push_unique_str(
                    &mut self.malformed_reasons,
                    format!("contradictory_active_dispatch_table({tid})"),
                );
            }
            match validate_task_phase_declarations(
                disp_rec.map(|r| r.stage.as_str()),
                prog_rows.iter().map(|r| r.phase.as_str()),
                at_rows.iter().map(|e| e.phase.as_str()),
                is_research,
            ) {
                Ok(_) => {}
                Err(PhaseConsistencyError::ContradictoryPhase) => {
                    push_unique_str(
                        &mut self.malformed_reasons,
                        format!("contradictory_active_phase({tid})"),
                    );
                }
                Err(PhaseConsistencyError::InvalidResearchPhase) => {
                    let mut recorded = false;
                    if disp_rec.is_some_and(|r| canonical_research_stage(&r.stage).is_none()) {
                        push_unique_str(
                            &mut self.malformed_reasons,
                            format!("invalid_research_dispatch_stage({tid})"),
                        );
                        recorded = true;
                    }
                    if prog_rows.iter().any(|r| {
                        !r.phase.is_empty() && canonical_research_stage(&r.phase).is_none()
                    }) {
                        push_unique_str(
                            &mut self.malformed_reasons,
                            format!("invalid_research_phase({tid})"),
                        );
                        recorded = true;
                    }
                    if at_rows.iter().any(|e| {
                        !e.phase.is_empty() && canonical_research_stage(&e.phase).is_none()
                    }) {
                        push_unique_str(
                            &mut self.malformed_reasons,
                            format!("invalid_research_active_phase({tid})"),
                        );
                        recorded = true;
                    }
                    if !recorded {
                        push_unique_str(
                            &mut self.malformed_reasons,
                            format!("invalid_research_phase({tid})"),
                        );
                    }
                }
            }
        }

        for row in &self.progress.rows {
            if let Some(rec) = active_dispatch_for(&row.id) {
                if row.checkpoint_status().allows_active_dispatch()
                    && !progress_matches_dispatch_ci(row, rec, is_research, self.case_insensitive)
                {
                    push_unique_str(
                        &mut self.malformed_reasons,
                        format!("contradictory_progress_dispatch({})", row.id),
                    );
                }
                continue;
            }
            if row.checkpoint_status().is_in_progress() && !reserved_ids.contains(&row.id) {
                if !row.impl_agent.is_empty() && !row.dispatch_fingerprint.is_empty() {
                    let host_state = lookup_host_state(self.host_map, &row.id, &row.impl_agent);
                    let cur_fp = proofs
                        .task_fps
                        .get(&row.id)
                        .map(String::as_str)
                        .unwrap_or("");
                    let ver_ok = row.dispatch_plan_version.is_empty()
                        || self.is_valid_active_dispatch_version(&row.dispatch_plan_version);
                    let cls = if !cur_fp.is_empty()
                        && cur_fp == row.dispatch_fingerprint
                        && ver_ok
                        && !proofs.changed_task_ids.contains(&row.id)
                    {
                        ReservationClassification::ProgressActiveNoDispatchFile
                    } else {
                        ReservationClassification::StaleProgressActiveWriter
                    };
                    // F04: Prefer canonical task.scope over untrusted row.scope.
                    let canonical_writes = self
                        .plan
                        .tasks
                        .iter()
                        .find(|t| t.id == row.id)
                        .map(|t| t.scope.clone())
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| filter_safe_rel_paths(&row.scope));
                    let explicit_reads = filter_safe_rel_paths(&row.read_only_deps);
                    let at_reads = self
                        .progress
                        .active_table_rows
                        .iter()
                        .find(|at| at.work_id == row.id)
                        .map(|at| at.read_paths.as_slice())
                        .unwrap_or(&[]);
                    let eff_reads = collect_effective_task_read_inputs(
                        Some(self.plan),
                        &row.id,
                        Some(row),
                        &explicit_reads,
                        at_reads,
                        &canonical_writes,
                        self.case_insensitive,
                    );
                    reserved_ids.insert(row.id.clone());
                    reservations.push(ReservationSummary {
                        task_id: row.id.clone(),
                        agent_id: row.impl_agent.clone(),
                        attempt_seq: None,
                        attempt_id: row.dispatch_attempt_id.clone(),
                        mode: if row.mode.is_empty() {
                            "SHARED_DISJOINT_WRITES".to_string()
                        } else {
                            row.mode.clone()
                        },
                        worker_root: if row.worker_root.is_empty() {
                            wt_top_canon.clone()
                        } else {
                            exact_worker_root_path(&row.worker_root)
                        },
                        dispatch_plan_version: row.dispatch_plan_version.clone(),
                        dispatch_fingerprint: row.dispatch_fingerprint.clone(),
                        host_state,
                        classification: cls,
                        write_paths: canonical_writes,
                        read_paths: eff_reads,
                        dispatch_read_paths: explicit_reads,
                        from_dispatch_file: false,
                    });
                } else {
                    push_unique_str(
                        &mut self.malformed_reasons,
                        format!("contradictory_in_progress_missing_dispatch({})", row.id),
                    );
                }
            }
        }

        let merge_at_paths = |reservations: &mut Vec<ReservationSummary>,
                              at: &ParsedActiveTableRow| {
            let safe_writes = filter_safe_rel_paths(&at.write_paths);
            let safe_reads = filter_safe_rel_paths(&at.read_paths);
            if safe_writes.is_empty() && safe_reads.is_empty() {
                return;
            }
            if let Some(res) = reservations.iter_mut().find(|r| r.task_id == at.work_id) {
                for p in safe_writes {
                    push_unique_str(&mut res.write_paths, p);
                }
                for p in safe_reads {
                    push_unique_str(&mut res.read_paths, p);
                }
            }
        };

        for at in &self.progress.active_table_rows {
            if is_research && !at.phase.is_empty() && canonical_research_stage(&at.phase).is_none()
            {
                push_unique_str(
                    &mut self.malformed_reasons,
                    format!("invalid_research_active_phase({})", at.work_id),
                );
            }
            if let Some(rec) = active_dispatch_for(&at.work_id) {
                if !active_table_matches_dispatch_ci(at, rec, is_research, self.case_insensitive) {
                    push_unique_str(
                        &mut self.malformed_reasons,
                        format!("contradictory_active_dispatch_table({})", at.work_id),
                    );
                    merge_at_paths(&mut reservations, at);
                }
            } else if !reserved_ids.contains(&at.work_id) {
                let row_opt = self.progress.rows.iter().find(|r| r.id == at.work_id);
                let safe_writes = filter_safe_rel_paths(&at.write_paths);
                let safe_reads = filter_safe_rel_paths(&at.read_paths);
                let eff_reads = collect_effective_task_read_inputs(
                    Some(self.plan),
                    &at.work_id,
                    row_opt,
                    &safe_reads,
                    &[],
                    &safe_writes,
                    self.case_insensitive,
                );
                reserved_ids.insert(at.work_id.clone());
                reservations.push(ReservationSummary {
                    task_id: at.work_id.clone(),
                    agent_id: at.subagent_id.clone(),
                    attempt_seq: None,
                    attempt_id: String::new(),
                    mode: "SHARED_DISJOINT_WRITES".to_string(),
                    worker_root: wt_top_canon.clone(),
                    dispatch_plan_version: at.dispatch_plan_version.clone(),
                    dispatch_fingerprint: at.dispatch_fingerprint.clone(),
                    host_state: lookup_host_state(self.host_map, &at.work_id, &at.subagent_id),
                    classification: ReservationClassification::ActiveTableReservation,
                    write_paths: safe_writes,
                    read_paths: eff_reads,
                    dispatch_read_paths: safe_reads,
                    from_dispatch_file: false,
                });
            } else {
                merge_at_paths(&mut reservations, at);
            }
        }

        let reserved_set: HashSet<&str> = reserved_ids.iter().map(String::as_str).collect();
        let reserved_claims = claim_ids_for_units(self.plan, &reserved_set);
        proofs.prune_tasks(&reserved_set);
        if !reserved_claims.is_empty() {
            proofs.proven_verified_outputs.retain(|entry| {
                let tid = entry.split('=').next().unwrap_or("");
                !reserved_claims.contains(tid)
            });
        }
        reservations
    }

    fn reconcile_dag_and_blockers(
        &self,
        reservations: &[ReservationSummary],
        changed_source_ids: BTreeSet<String>,
        proofs: &mut TaskProofOutcome,
    ) -> Result<DagReconcileOutcome, B3Error> {
        let baseline = if !self.opts.baseline_plan_path.trim().is_empty() {
            let state_root = resolve_repo_state_root_for_wt(self.wt_root)?;
            let bp_text = read_checked_baseline_file(
                self.wt_root,
                &state_root,
                self.opts.baseline_plan_path,
                "--baseline-plan",
            )?;
            let be_text = if !self.opts.baseline_evidence_index_path.trim().is_empty() {
                Some(read_checked_baseline_file(
                    self.wt_root,
                    &state_root,
                    self.opts.baseline_evidence_index_path,
                    "--baseline-evidence-index",
                )?)
            } else {
                None
            };
            let bp = parse_plan_markdown(&bp_text, be_text.as_deref());
            validate_plan(&bp, &self.progress.mode)?;
            Some(bp)
        } else {
            None
        };

        let changed_tasks_joined = format!(
            "[{}]",
            proofs
                .changed_task_ids
                .iter()
                .cloned()
                .collect::<Vec<_>>()
                .join(",")
        );
        let changed_sources_joined: String =
            changed_source_ids.into_iter().collect::<Vec<_>>().join(",");
        let plan_ctx = PlanContractContext::new(self.plan);
        let prepared = match PreparedPlanGraph::build(self.plan, &plan_ctx) {
            Ok(g) => g,
            Err(_) if !self.malformed_reasons.is_empty() => {
                return Ok(DagReconcileOutcome {
                    inv: crate::guard::plan::InvalidationReport {
                        items: Vec::new(),
                        added: Vec::new(),
                        unaffected: Vec::new(),
                        widened_reason: None,
                    },
                    affected_transitive_deps: Vec::new(),
                    eligible_candidates: Vec::new(),
                    blocked_tasks: Vec::new(),
                });
            }
            Err(e) => return Err(e),
        };
        let fp_by_id: BTreeMap<&str, &str> = proofs
            .task_fps
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        let plan_opts = PlanCheckOptions {
            changed_tasks_csv: &changed_tasks_joined,
            changed_reqs_csv: self.opts.changed_reqs_csv,
            changed_contracts_csv: self.opts.changed_contracts_csv,
            changed_sources_csv: &changed_sources_joined,
            changed_claims_csv: self.opts.changed_claims_csv,
            changed_paths_csv: self.opts.changed_paths_csv,
            mode: &self.progress.mode,
            ..Default::default()
        };
        let inv = compute_invalidation_with_fps(
            self.plan,
            prepared.ids(),
            &fp_by_id,
            baseline.as_ref(),
            &plan_opts,
        )?;

        // F02: Revoke all directly/transitively invalidated completions & outputs BEFORE final DAG eligibility.
        let inv_by_id: BTreeMap<&str, (&str, &str)> = inv
            .items
            .iter()
            .map(|i| (i.id.as_str(), (i.kind, i.stage)))
            .collect();
        let affected_transitive_deps: Vec<String> = inv
            .items
            .iter()
            .filter(|i| i.kind != "direct")
            .map(|i| format!("{}:{}", i.id, i.stage))
            .collect();

        let inv_unit_set: HashSet<&str> = inv_by_id.keys().copied().collect();
        let inv_claims = claim_ids_for_units(self.plan, &inv_unit_set);
        let mut invalidated_reported: Vec<String> = Vec::new();
        for (&inv_tid, &(_, stage)) in &inv_by_id {
            let was_comp = proofs.valid_completed_work.iter().any(|x| x == inv_tid);
            let prefix = format!("{inv_tid}=");
            let was_out = proofs
                .proven_verified_outputs
                .iter()
                .any(|e| e.starts_with(&prefix));
            let colon_prefix = format!("{inv_tid}:");
            if (was_comp || was_out)
                && !proofs
                    .stale_or_unproven_work
                    .iter()
                    .any(|s| s.starts_with(&colon_prefix))
            {
                invalidated_reported.push(format!("{inv_tid}:INVALIDATED({stage})"));
            }
        }
        proofs.prune_tasks(&inv_unit_set);
        proofs.stale_or_unproven_work.extend(invalidated_reported);
        if !inv_claims.is_empty() {
            proofs.proven_verified_outputs.retain(|entry| {
                let key = entry.split('=').next().unwrap_or("");
                !inv_claims.contains(key)
            });
        }

        // Parse verified outputs once and update the map in place during wave-by-wave revocation.
        let mut verified_map =
            parse_verified_outputs_csv(&proofs.proven_verified_outputs.join(","), self.plan.kind)?;
        let empty_set: BTreeSet<&str> = BTreeSet::new();

        // A1/B1: Fixed-point transitive revocation reusing the canonical scheduler (`PreparedPlanGraph`)
        // wave-by-wave so research stages (C/E), cross-unit claim dependencies, claim-level proofs,
        // diamond reasons/ordering, and shared `output_ready` edges follow the exact same rules as
        // DAG eligibility. `WAITING_ORDER` (order_after) never triggers revocation.
        if !proofs.valid_completed_work.is_empty() || !verified_map.is_empty() {
            loop {
                let valid_comp_set: HashSet<&str> = proofs
                    .valid_completed_work
                    .iter()
                    .map(String::as_str)
                    .collect();
                let mut to_revoke: Vec<(String, String)> = Vec::new();
                for tid in prepared.ids() {
                    if !valid_comp_set.contains(tid.as_str())
                        && !verified_map.contains_key(tid.as_str())
                    {
                        continue;
                    }
                    let (status, reason) =
                        prepared.evaluate_task_status(tid, &verified_map, &empty_set, &empty_set);
                    if status == "blocked" && !reason.starts_with("WAITING_ORDER(") {
                        to_revoke.push((tid.clone(), reason));
                    }
                }
                if to_revoke.is_empty() {
                    break;
                }
                let revoke_set: HashSet<&str> =
                    to_revoke.iter().map(|(id, _)| id.as_str()).collect();
                let revoke_claims = claim_ids_for_units(self.plan, &revoke_set);
                for &rt in &revoke_set {
                    verified_map.remove(rt);
                }
                for rc in &revoke_claims {
                    verified_map.remove(rc.as_str());
                }
                proofs.prune_tasks(&revoke_set);
                if !revoke_claims.is_empty() {
                    proofs.proven_verified_outputs.retain(|entry| {
                        let key = entry.split('=').next().unwrap_or("");
                        !revoke_claims.contains(key)
                    });
                }
                for (tid, reason) in to_revoke {
                    let colon_prefix = format!("{tid}:");
                    if !proofs
                        .stale_or_unproven_work
                        .iter()
                        .any(|s| s.starts_with(&colon_prefix))
                    {
                        proofs
                            .stale_or_unproven_work
                            .push(format!("{tid}:DEPENDENCY_UNPROVEN({reason})"));
                    }
                }
            }
        }

        let completed_set: BTreeSet<&str> = proofs
            .valid_completed_work
            .iter()
            .map(String::as_str)
            .collect();
        let graph = prepared.evaluate_into_graph(
            &proofs.task_fps,
            &verified_map,
            &empty_set,
            &completed_set,
        );

        let res_by_task: HashMap<&str, _> = reservations
            .iter()
            .map(|r| (r.task_id.as_str(), r))
            .collect();
        let row_by_id: HashMap<&str, &ParsedProgressRow> = self
            .progress
            .rows
            .iter()
            .map(|r| (r.id.as_str(), r))
            .collect();
        let task_by_id: HashMap<&str, &crate::guard::plan::PlanTask> =
            self.plan.tasks.iter().map(|t| (t.id.as_str(), t)).collect();
        let unintegrated_set: HashSet<&str> = proofs
            .unintegrated_tasks
            .iter()
            .map(String::as_str)
            .collect();
        let output_ready_tasks: HashSet<&str> = proofs
            .proven_verified_outputs
            .iter()
            .filter_map(|e| {
                if e.ends_with("=output_ready") || e.ends_with(":output_ready") {
                    e.split('=').next()
                } else {
                    None
                }
            })
            .collect();

        let wt_top_canon = exact_worker_root_path(&self.wt_id.top_norm);
        let mut eligible_unblocked: HashSet<&str> = HashSet::new();
        let mut blocked_tasks: Vec<(String, String)> = Vec::new();
        for g in &graph.tasks {
            let active_res = res_by_task.get(g.id.as_str()).copied();
            let mut has_blocker = active_res.is_some();
            if let Some(res) = active_res {
                blocked_tasks.push((
                    g.id.clone(),
                    format!(
                        "ACTIVE_WRITER_RESERVATION({}:{})",
                        res.agent_id,
                        res.host_state.as_str()
                    ),
                ));
            }
            if active_res.is_none() && completed_set.contains(g.id.as_str()) {
                continue;
            }
            if output_ready_tasks.contains(g.id.as_str())
                || unintegrated_set.contains(g.id.as_str())
            {
                blocked_tasks.push((g.id.clone(), "AWAITING_INTEGRATION".to_string()));
                has_blocker = true;
            }
            let row_opt = row_by_id.get(g.id.as_str()).copied();
            if let Some(blocker) = row_opt.and_then(|r| {
                TaskState::from_checkpoint(&r.checkpoint_status(), r.integration_state().as_ref())
                    .checkpoint_blocker()
            }) {
                blocked_tasks.push((g.id.clone(), blocker.to_string()));
                has_blocker = true;
            }
            if !reservations.is_empty() {
                if let Some(&task) = task_by_id.get(g.id.as_str()) {
                    let own_active_wr = active_res
                        .filter(|res| !res.worker_root.trim().is_empty())
                        .map(|res| exact_worker_root_path(&res.worker_root));
                    let task_wr_norm = own_active_wr
                        .or_else(|| {
                            row_opt
                                .filter(|r| r.checkpoint_status().is_in_progress())
                                .map(|r| r.worker_root.as_str())
                                .filter(|w| !w.trim().is_empty())
                                .map(exact_worker_root_path)
                        })
                        .unwrap_or_else(|| wt_top_canon.clone());
                    let has_peer_on_same_wr = reservations.iter().any(|res| {
                        res.task_id != g.id
                            && paths_equal_fs(
                                &res.worker_root,
                                &task_wr_norm,
                                self.case_insensitive,
                            )
                    });
                    if has_peer_on_same_wr {
                        let at_reads = self
                            .progress
                            .active_table_rows
                            .iter()
                            .find(|at| at.work_id == g.id)
                            .map(|at| at.read_paths.as_slice())
                            .unwrap_or(&[]);
                        let cand_writes = if row_opt.is_some_and(|r| {
                            DispatchMode::parse_ci(&r.mode) == Some(DispatchMode::SharedReadOnly)
                        }) {
                            Vec::new()
                        } else {
                            filter_safe_rel_paths(&task.scope)
                        };
                        let task_read_inputs = collect_effective_task_read_inputs_with_ctx(
                            Some(self.plan),
                            Some(&plan_ctx),
                            &task.id,
                            row_opt,
                            &[],
                            at_reads,
                            &cand_writes,
                            self.case_insensitive,
                        );
                        if let Some(res) = reservations.iter().find(|res| {
                            res.task_id != g.id
                                && paths_equal_fs(
                                    &res.worker_root,
                                    &task_wr_norm,
                                    self.case_insensitive,
                                )
                                && [
                                    (&cand_writes, &res.write_paths),
                                    (&task_read_inputs, &res.write_paths),
                                    (&cand_writes, &res.read_paths),
                                ]
                                .iter()
                                .any(|(a, b)| {
                                    any_path_list_overlaps(a, b, self.case_insensitive).is_some()
                                })
                        }) {
                            blocked_tasks.push((
                                g.id.clone(),
                                format!(
                                    "ACTIVE_WRITER_PATH_OVERLAP({}:{})",
                                    res.task_id, res.agent_id
                                ),
                            ));
                            has_blocker = true;
                        }
                    }
                }
            }
            if plan_ctx
                .claims_for_unit(&g.id)
                .iter()
                .any(|c| is_claim_blocked(&c.dispute_status, &c.class))
            {
                blocked_tasks.push((g.id.clone(), "CLAIM_DISPUTED_OR_WITHHELD".to_string()));
                has_blocker = true;
            }
            if let Some((_, stage)) = inv_by_id.get(g.id.as_str()) {
                blocked_tasks.push((
                    g.id.clone(),
                    format!("INVALIDATED_NEEDS_RESET(stage={stage})"),
                ));
                has_blocker = true;
            }
            if g.status == "eligible" {
                if !has_blocker {
                    eligible_unblocked.insert(g.id.as_str());
                }
            } else if g.status == "blocked" {
                let mut g_reason = g.reason.clone();
                if let Some(target_id) = g_reason
                    .strip_prefix("WAITING_PREREQ(")
                    .and_then(|s| s.strip_suffix(')'))
                {
                    if unintegrated_set.contains(target_id) {
                        g_reason = format!("PREREQ_OUTPUT_UNAVAILABLE({target_id})");
                    }
                }
                blocked_tasks.push((g.id.clone(), g_reason));
            }
        }
        // Preserve `graph.eligible_ids` priority order: (on_critical_path DESC, unlock_count DESC, id ASC).
        let eligible_candidates: Vec<String> = graph
            .eligible_ids
            .iter()
            .filter(|id| eligible_unblocked.contains(id.as_str()))
            .cloned()
            .collect();
        Ok(DagReconcileOutcome {
            inv,
            affected_transitive_deps,
            eligible_candidates,
            blocked_tasks,
        })
    }

    fn evaluate_accept_result(
        &self,
        spec: &AcceptResultSpec,
        snapshot_stable: bool,
        dag: &DagReconcileOutcome,
        task_fps: &BTreeMap<String, String>,
    ) -> Result<(), String> {
        if !snapshot_stable {
            return Err("SNAPSHOT_UNSTABLE".to_string());
        }
        if self.ownership_status == "owned_by_live_peer_worktree" {
            return Err("LIVE_PEER_OWNED".to_string());
        }
        if !self.identity_blockers.is_empty() || !self.malformed_reasons.is_empty() {
            if self.identity_blockers.is_empty() {
                let pending_phase_mismatch = self.progress.rows.iter().any(|row| {
                    row.id == spec.task_id
                        && matches!(row.status.as_str(), "pending" | "")
                        && !row.phase.is_empty()
                        && if self.plan.kind == PlanKind::ResearchShip {
                            !research_stage_matches(&row.phase, &spec.stage)
                        } else {
                            !spec.stage.is_empty() && row.phase != spec.stage
                        }
                });
                let only_self_pending_reasons = pending_phase_mismatch
                    && !self
                        .progress
                        .active_table_rows
                        .iter()
                        .any(|e| e.work_id == spec.task_id)
                    && self.malformed_reasons.iter().all(|r| {
                        r == &format!("contradictory_active_phase({})", spec.task_id)
                            || r == &format!("contradictory_progress_dispatch({})", spec.task_id)
                            || r == &format!("invalid_research_phase({})", spec.task_id)
                    });
                if only_self_pending_reasons {
                    return Err("DISPATCH_IDENTITY_MISMATCH".to_string());
                }
            }
            return Err("RUN_IDENTITY_OR_CHECKPOINT_INVALID".to_string());
        }
        let Some(task) = self.plan.tasks.iter().find(|t| t.id == spec.task_id) else {
            return Err("UNKNOWN_TASK".to_string());
        };
        if !spec.run_id.is_empty() && !run_id_eq(&spec.run_id, self.target_run_id) {
            return Err("RUN_ID_MISMATCH".to_string());
        }
        let has_run_binding = self.explicit_run_id || !spec.run_id.is_empty();
        if !has_run_binding && (spec.attempt_seq.is_some() || !spec.attempt_id.is_empty()) {
            return Err("RUN_ID_REQUIRED".to_string());
        }
        if !has_run_binding
            && self.schema_mode == RunSchemaMode::AttemptAwareV2
            && has_cross_run_dispatch_collision(
                self.runs_dir,
                self.target_run_id,
                &spec.task_id,
                &spec.agent_id,
                spec.attempt_seq,
            )
            .unwrap_or(true)
        {
            return Err("AMBIGUOUS_RUN_IDENTITY".to_string());
        }
        let norm_spec_wr = if spec.worker_root.is_empty() {
            String::new()
        } else {
            validate_safe_repo_worker_root(&spec.worker_root, self.parent_common_norm, false)
                .map(|(_, canon)| canon)
                .map_err(str::to_string)?
        };
        let rec = if let Some(exp_seq) = spec.attempt_seq {
            if let Some(r) = self
                .dispatches
                .iter()
                .find(|r| r.task_id == spec.task_id && r.attempt_seq == Some(exp_seq))
            {
                if r.agent_id != spec.agent_id {
                    return Err("DISPATCH_IDENTITY_MISMATCH".to_string());
                }
                r
            } else if self
                .dispatches
                .iter()
                .any(|r| r.state.is_active() && r.task_id == spec.task_id)
            {
                return Err("DISPATCH_IDENTITY_MISMATCH".to_string());
            } else {
                return Err("NO_DISPATCH_RECORD".to_string());
            }
        } else {
            let matching_pair: Vec<&DispatchRecord> = self
                .dispatches
                .iter()
                .filter(|r| r.task_id == spec.task_id && r.agent_id == spec.agent_id)
                .collect();
            // SEC-05: Once `(task_id, agent_id)` has been retried in an AttemptAwareV2 run,
            // omitting `attempt_id` in `--accept-result` is ambiguous and fails closed so a stale
            // earlier attempt handoff can never match a newer active attempt.
            if self.schema_mode == RunSchemaMode::AttemptAwareV2 && matching_pair.len() > 1 {
                return Err("AMBIGUOUS_ATTEMPT_IDENTITY".to_string());
            }
            if let Some(&r) = matching_pair.iter().find(|r| r.state.is_active()) {
                r
            } else if let Some(&r) = matching_pair
                .iter()
                .max_by_key(|r| r.attempt_seq.unwrap_or(0))
            {
                r
            } else if self
                .dispatches
                .iter()
                .any(|r| r.state.is_active() && r.task_id == spec.task_id)
            {
                return Err("DISPATCH_IDENTITY_MISMATCH".to_string());
            } else {
                return Err("NO_DISPATCH_RECORD".to_string());
            }
        };
        if !rec.state.is_active() {
            return Err("DISPATCH_ALREADY_EXITED".to_string());
        }
        if spec.mode.is_empty() {
            return Err("MISSING_MODE".to_string());
        }
        if norm_spec_wr.is_empty() {
            return Err("MISSING_WORKER_ROOT".to_string());
        }
        // F03: Accept valid completed handoffs after host exit while immutable dispatch stays active.
        match lookup_host_state(self.host_map, &rec.task_id, &rec.agent_id) {
            HostWorkerState::Running | HostWorkerState::Exited => {}
            HostWorkerState::Failed => return Err("HOST_WORKER_FAILED".to_string()),
            HostWorkerState::Unavailable => return Err("MISSING_HOST_WORKER_STATUS".to_string()),
        }
        let (_, rec_wr) =
            validate_safe_repo_worker_root(&rec.worker_root, self.parent_common_norm, false)
                .map_err(|e| {
                    if e == "WORKER_ROOT_WRONG_REPO" {
                        "DISPATCH_IDENTITY_MISMATCH".to_string()
                    } else {
                        e.to_string()
                    }
                })?;
        if !paths_equal_fs(&rec_wr, &norm_spec_wr, self.case_insensitive) {
            return Err("DISPATCH_IDENTITY_MISMATCH".to_string());
        }
        let stage_ok = if self.plan.kind == PlanKind::ResearchShip {
            research_stage_matches(&rec.stage, &spec.stage)
        } else {
            rec.stage == spec.stage
        };
        if rec.dispatch_plan_version != spec.version
            || rec.dispatch_fingerprint != spec.fp
            || DispatchMode::parse(&spec.mode) != Some(rec.mode)
            || !stage_ok
        {
            return Err("DISPATCH_IDENTITY_MISMATCH".to_string());
        }
        if !self.is_valid_active_dispatch_version(&rec.dispatch_plan_version) {
            return Err(format!(
                "DISPATCH_PLAN_VERSION_MISMATCH(dispatch={},plan={})",
                rec.dispatch_plan_version, self.plan.version
            ));
        }
        if self.plan.kind == PlanKind::ResearchShip {
            if let Some(stg) = canonical_research_output_stage(&spec.stage) {
                if !producer_supports_stage(
                    &self.progress.mode,
                    &task.implication,
                    stg.as_bytes()[0] as char,
                ) {
                    return Err(format!("UNSUPPORTED_RESEARCH_STAGE({stg})"));
                }
            }
        }
        if let Some(row) = self.progress.rows.iter().find(|r| r.id == spec.task_id) {
            if self.plan.kind == PlanKind::ResearchShip
                && !row.phase.is_empty()
                && !research_stage_matches(&row.phase, &spec.stage)
            {
                return Err("DISPATCH_IDENTITY_MISMATCH".to_string());
            }
            if TaskState::from_checkpoint(
                &row.checkpoint_status(),
                row.integration_state().as_ref(),
            )
            .needs_attention()
            {
                return Err("TASK_FAILED".to_string());
            }
            if row.review_verdict().is_negative() {
                return Err("REVIEW_FAILED".to_string());
            }
        }
        if let Some(item) = dag.inv.items.iter().find(|i| i.id == spec.task_id) {
            return Err(format!("TASK_INVALIDATED(stage={})", item.stage));
        }
        if let Some((_, reason)) = dag
            .blocked_tasks
            .iter()
            .find(|(id, r)| id == &spec.task_id && !r.starts_with("ACTIVE_WRITER_RESERVATION("))
        {
            return Err(format!("TASK_BLOCKED({reason})"));
        }
        if task_fps.get(&task.id).map(String::as_str).unwrap_or("") != spec.fp {
            return Err("CONTRACT_FINGERPRINT_MISMATCH".to_string());
        }
        Ok(())
    }
}

/// Performs canonical read-only run inspection, reconciliation, compact context packet extraction,
/// single-snapshot evidence aggregation, and worktree health reporting.
pub fn run_check(opts: &RunCheckOptions<'_>) -> Result<(String, i32), B3Error> {
    let fmt = if opts.format.trim().is_empty() {
        "compact"
    } else {
        opts.format.trim()
    };
    if !fmt.eq_ignore_ascii_case("compact") && !fmt.eq_ignore_ascii_case("json") {
        return Err(fail(
            format!("RUN_CHECK_FAIL: invalid --format '{fmt}' (expected compact|json)"),
            1,
        ));
    }
    let pkt_id = opts.packet.trim();
    let is_packet_mode = !pkt_id.is_empty();
    if opts.resume_packet && (is_packet_mode || !opts.accept_result.trim().is_empty()) {
        return Err(fail(
            "RUN_CHECK_FAIL: --resume-packet cannot be combined with --packet or --accept-result",
            1,
        ));
    }
    if is_packet_mode && !opts.accept_result.trim().is_empty() {
        return Err(fail(
            "RUN_CHECK_FAIL: --packet cannot be combined with --accept-result",
            1,
        ));
    }

    let host_map = parse_host_workers(opts.host_workers)?;
    let accept_spec = if opts.accept_result.trim().is_empty() {
        None
    } else {
        Some(parse_accept_result_spec(opts.accept_result)?)
    };

    // Stage 1: Read target, ownership, snapshot stamp, checkpoints, plan, dispatches, and tree maps.
    let tgt = resolve_run_target(
        opts.repo_root,
        opts.namespace,
        opts.run_id,
        "RUN_CHECK_FAIL",
        false,
        "RESOLVE_FAIL: run not found",
    )?
    .expect("required run target");
    let (wt_root, layout, target_run_id, run_dir) =
        (tgt.wt_root, tgt.layout, tgt.run_id, tgt.run_dir);
    let case_insensitive = test_repo_case_insensitive(&wt_root);
    let wt_id = resolve_safe_worktree_identity(
        &wt_root.to_string_lossy(),
        "missing_repo_root",
        "not_a_git_repo",
        true,
    )?;
    let (_, parent_common_norm) = resolve_repo_name_and_common_key_for_wt(&wt_root)?;

    let own_key = worktree_key_for_wt(&wt_root);
    let own_cur_id = read_current_run_id_for_wt(&layout.current_file, &wt_root);
    let ptr_scan =
        scan_current_pointers(&layout.current_dir, &own_key, &wt_root, "RUN_CHECK_FAIL")?;
    let mut identity_blockers: Vec<String> = Vec::new();
    let ownership_status = if own_cur_id
        .as_deref()
        .is_some_and(|cid| crate::guard::paths::run_id_eq(cid, &target_run_id))
    {
        "owned_by_current_worktree".to_string()
    } else if ptr_scan
        .live_peer_ids
        .contains(&crate::guard::paths::run_id_key(&target_run_id))
    {
        identity_blockers.push("owned_by_live_peer_worktree".to_string());
        "owned_by_live_peer_worktree".to_string()
    } else if let Some(stale) = ptr_scan
        .stale
        .iter()
        .find(|s| crate::guard::paths::run_id_eq(&s.run_id, &target_run_id))
    {
        format!("owned_by_missing_peer_worktree({})", stale.wt_root)
    } else {
        "unclaimed".to_string()
    };

    let is_research_ns =
        layout.ns_dir.file_name().and_then(|s| s.to_str()) == Some("research-ship");
    let plan_file = if is_research_ns || run_dir.join("research-plan.md").is_file() {
        run_dir.join("research-plan.md")
    } else {
        run_dir.join("master-plan.md")
    };
    let ev_index_file = run_dir.join("evidence-index.md");
    let prog_file = run_dir.join("progress.md");

    let common_dir_path = PathBuf::from(&wt_id.common_dir);
    let stamp_before = capture_run_snapshot_stamp_with_head(
        &wt_root,
        Some(&wt_id.git_dir_path),
        Some(&common_dir_path),
        Some(&wt_id.head),
        &run_dir,
        &plan_file,
        &ev_index_file,
    )?;
    let live_head = stamp_before.live_head.clone();

    let mut malformed_reasons: Vec<String> = Vec::new();
    let prog_exists = prog_file.is_file();
    let mut raw_progress_opt: Option<ParsedProgress> = None;
    let progress = if prog_exists {
        let prog_raw = read_nonlink_file_checked(&prog_file, "progress.md", "RUN_CHECK_FAIL")?;
        let mut p = parse_progress_markdown(&prog_raw, is_research_ns);
        malformed_reasons.extend(p.malformed_reasons.iter().cloned());
        if run_dir.join("approach").is_dir() {
            raw_progress_opt = Some(p.clone());
        }
        for row in &mut p.rows {
            if !is_valid_task_id(&row.id) {
                malformed_reasons.push(format!("invalid_approach_task_id:{}", row.id));
                continue;
            }
            let app_path = run_dir.join("approach").join(format!("{}.md", row.id));
            if app_path.is_file() {
                let res = if opts.resume_packet && row.status == "completed" {
                    read_approach_header_checked(
                        &app_path,
                        &format!("approach/{}.md", row.id),
                        "RUN_CHECK_FAIL",
                    )
                } else {
                    read_nonlink_file_checked(
                        &app_path,
                        &format!("approach/{}.md", row.id),
                        "RUN_CHECK_FAIL",
                    )
                };
                match res {
                    Ok(raw) => apply_approach_file_to_row(
                        row,
                        &raw,
                        &mut p.approach_seen_keys,
                        &mut malformed_reasons,
                    ),
                    Err(e) => malformed_reasons.push(e.message),
                }
            }
        }
        p
    } else {
        malformed_reasons.push("missing_progress_md".to_string());
        ParsedProgress {
            is_research: is_research_ns,
            ..Default::default()
        }
    };

    if !plan_file.is_file() {
        return Err(fail(
            format!(
                "RUN_CHECK_FAIL: missing plan file at {}",
                plan_file.display()
            ),
            1,
        ));
    }
    let plan_raw = read_nonlink_file_checked(&plan_file, "plan", "RUN_CHECK_FAIL")?;
    let ev_raw = if ev_index_file.is_file() {
        Some(read_nonlink_file_checked(
            &ev_index_file,
            "evidence-index.md",
            "RUN_CHECK_FAIL",
        )?)
    } else {
        None
    };
    let plan = parse_plan_markdown(&plan_raw, ev_raw.as_deref());
    if is_packet_mode && !plan.tasks.iter().any(|t| t.id == pkt_id) {
        return Err(fail(
            format!("RUN_CHECK_FAIL: unknown task/unit '{pkt_id}' for --packet"),
            1,
        ));
    }

    let schema_mode = read_run_schema_mode(&run_dir)?;
    let dispatches = load_dispatch_records_with_schema(&run_dir, schema_mode)?;
    let historical_artifacts = collect_historical_artifacts(&run_dir, &dispatches);

    let mut combined_ignore: Vec<String> = Vec::new();
    let mut cli_ignore: Vec<String> = Vec::new();
    for p in &progress.initial_dirty_paths {
        let norm = normalize_path_value(p);
        if !is_safe_dirty_ignore_token(&norm) {
            malformed_reasons.push(format!("unsafe_initial_dirty_path({p})"));
        } else {
            push_unique_str(&mut combined_ignore, norm);
        }
    }
    if !opts.ignore_dirty_paths.trim().is_empty() {
        for p in split_path_csv_checked(opts.ignore_dirty_paths, "RUN_CHECK_FAIL", false, None)? {
            let norm = normalize_path_value(&p);
            if !is_safe_dirty_ignore_token(&norm) {
                return Err(fail(
                    format!("RUN_CHECK_FAIL: --ignore-dirty-paths cannot contain '{p}'"),
                    1,
                ));
            }
            push_unique_str(&mut combined_ignore, norm.clone());
            push_unique_str(&mut cli_ignore, norm);
        }
    }
    let wt_maps = collect_tree_fingerprint_maps(&wt_root, &[], &combined_ignore, "")?;

    let mut eval = RunEvaluator {
        wt_root: &wt_root,
        wt_id: &wt_id,
        parent_common_norm: &parent_common_norm,
        run_dir: &run_dir,
        runs_dir: &layout.runs_dir,
        target_run_id: &target_run_id,
        explicit_run_id: !opts.run_id.trim().is_empty(),
        schema_mode,
        live_head: &live_head,
        ownership_status: &ownership_status,
        is_research_ns,
        case_insensitive,
        is_packet_mode,
        pkt_id,
        plan_raw: &plan_raw,
        plan: &plan,
        progress: &progress,
        dispatches: &dispatches,
        host_map: &host_map,
        combined_ignore: &combined_ignore,
        wt_maps: &wt_maps,
        opts,
        rev_cache: {
            let mut m = HashMap::new();
            if is_hex40(&live_head) {
                m.insert(live_head.clone(), live_head.clone());
            }
            m
        },
        ancestry_cache: HashMap::new(),
        diff_cache: HashMap::new(),
        file_hash_cache: HashMap::new(),
        evidence_index: match read_run_task_ids_with_preloaded(
            &run_dir,
            Some(&dispatches),
            prog_exists.then_some(&progress),
            plan_file
                .file_name()
                .and_then(|n| n.to_str())
                .map(|name| (name, &plan)),
            Some(schema_mode),
        ) {
            Ok(ids) => EvidenceDirIndex::from_known_ids(&run_dir, ids, case_insensitive),
            Err(_) => EvidenceDirIndex::for_run_dir(&run_dir),
        },
        identity_blockers,
        malformed_reasons,
        ev: EvidenceSets::default(),
    };

    if !stamp_before.active_verify_claims.is_empty() {
        eval.ev
            .unproven
            .push("verification-coordination:RUNNING_OR_ABANDONED".to_string());
    }

    // Stage 2: Validate resume identity, research manifests, context/ledger evidence, and task proofs.
    eval.validate_identity();
    let changed_source_ids = eval.validate_research_sources();
    let (ledger_inspection, active_ledger_path, open_findings) =
        eval.collect_context_and_ledger_evidence();
    let mut proofs = eval.evaluate_task_proofs()?;
    let mut ledger_required = ledger_inspection.is_some();
    let mut needs_independent_review = false;
    let mut has_task_single_agent_limit = false;
    let mut eff_gate_state: Option<ReviewState> = None;
    let resolved_cfg_res = if !is_packet_mode {
        Some(crate::config::resolve_config(Some(&wt_root), None, &[]))
    } else {
        None
    };
    if let Some(ref cfg_res) = resolved_cfg_res {
        let risk_rank = |r: &str| -> u8 { RiskTier::parse(r).map_or(0, |t| t as u8) };
        let size_rank = |s: &str| -> u8 { SizeClass::parse(s).map_or(0, |sc| (sc as u8) + 1) };
        let all_tasks_proven =
            !plan.tasks.is_empty() && proofs.valid_completed_work.len() == plan.tasks.len();
        let finalizing = progress.run_status == "PASS" || all_tasks_proven;
        if !plan.declared_risk.is_empty() && RiskTier::parse(&plan.declared_risk).is_err() {
            eval.ev.failed.push(format!(
                "plan-risk:INVALID_DECLARED_RISK: {}",
                plan.declared_risk
            ));
            eff_gate_state = Some(ReviewState::Incomplete);
        }
        if !plan.declared_size.is_empty() && SizeClass::parse(&plan.declared_size).is_none() {
            eval.ev.failed.push(format!(
                "plan-size:INVALID_DECLARED_SIZE: {}",
                plan.declared_size
            ));
            eff_gate_state = Some(ReviewState::Incomplete);
        }
        let has_valid_run_base = is_hex40(&progress.run_base_sha);
        if !has_valid_run_base && (finalizing || ledger_inspection.is_some()) {
            ledger_required = true;
            eff_gate_state = Some(ReviewState::Incomplete);
            eval.ev.unproven.push(
                "review-scope:MISSING_RUN_BASE_SHA: valid 40-hex run_base_sha is required before PASS/readiness"
                    .to_string(),
            );
        }
        if let Some(err) = cfg_res.key_validation_error("review.bugbot") {
            eval.ev
                .failed
                .push(format!("review-config:CONFIG_INVALID: {err}"));
            eff_gate_state = Some(ReviewState::Incomplete);
        } else if finalizing && has_valid_run_base {
            {
                let push_unique = |list: &mut Vec<String>, item: String| {
                    if !item.is_empty() && item != "none" && !list.iter().any(|x| x == &item) {
                        list.push(item);
                    }
                };
                let merge_signals = |dst: &mut Vec<String>, csv: &str| {
                    for s in csv.split(',').map(str::trim) {
                        if !s.is_empty() && s != "none" && !dst.iter().any(|x| x == s) {
                            dst.push(s.to_string());
                        }
                    }
                };
                let mut live_risk = "LOW".to_string();
                let mut live_size = "XS".to_string();
                let mut live_review_files: Vec<String> = Vec::new();
                let mut live_noise_files: Vec<String> = Vec::new();
                let mut live_risk_noise_files: Vec<String> = Vec::new();
                let mut live_contract_files: Vec<String> = Vec::new();
                let mut live_risk_signals: Vec<String> = Vec::new();
                if !live_head.is_empty()
                    && (progress.run_base_sha != live_head || !wt_maps.dirty_all.is_empty())
                {
                    match crate::guard::scope::collect_scope_data(
                        &wt_root,
                        &progress.run_base_sha,
                        "",
                        &combined_ignore,
                        "RUN_CHECK_FAIL",
                    ) {
                        Ok(scope_data) => {
                            let risk_res =
                                crate::guard::scope::eval_scope_overall_risk(&scope_data);
                            let sc = crate::guard::scope::get_tshirt_size_with_thresholds(
                                scope_data.review_files.len(),
                                scope_data.total_lines,
                                &cfg_res.config.review.sizing,
                            );
                            live_risk = risk_res.risk_level.to_string();
                            live_size = sc.to_string();
                            merge_signals(&mut live_risk_signals, &risk_res.risk_signals);
                            let tracked = crate::guard::scope::tracked_review_and_risk_noise_paths(
                                &scope_data,
                            );
                            for f in &scope_data.review_files {
                                if crate::guard::scope::test_contract_path(f) {
                                    push_unique(&mut live_contract_files, f.clone());
                                }
                                push_unique(&mut live_review_files, f.clone());
                            }
                            for nf in &scope_data.noise_files {
                                push_unique(&mut live_noise_files, nf.clone());
                                if tracked.iter().any(|t| t == nf) {
                                    push_unique(&mut live_risk_noise_files, nf.clone());
                                }
                            }
                        }
                        Err(e) => {
                            eff_gate_state = Some(ReviewState::Incomplete);
                            eval.ev
                                .failed
                                .push(format!("review-scope:SCOPE_EVAL_FAILED: {}", e.message));
                        }
                    }
                }
                let mut committed_scope_opt: Option<crate::guard::scope::ScopeData> = None;
                let mut committed_ignored_overlap = false;
                if !combined_ignore.is_empty()
                    && !live_head.is_empty()
                    && progress.run_base_sha != live_head
                {
                    match crate::guard::scope::collect_scope_data(
                        &wt_root,
                        &progress.run_base_sha,
                        &live_head,
                        &[],
                        "RUN_CHECK_FAIL",
                    ) {
                        Ok(committed_scope) => {
                            let c_risk =
                                crate::guard::scope::eval_scope_overall_risk(&committed_scope);
                            if risk_rank(c_risk.risk_level) > risk_rank(&live_risk) {
                                live_risk = c_risk.risk_level.to_string();
                            }
                            let c_sc = crate::guard::scope::get_tshirt_size_with_thresholds(
                                committed_scope.review_files.len(),
                                committed_scope.total_lines,
                                &cfg_res.config.review.sizing,
                            );
                            if size_rank(c_sc) > size_rank(&live_size) {
                                live_size = c_sc.to_string();
                            }
                            merge_signals(&mut live_risk_signals, &c_risk.risk_signals);
                            let c_tracked =
                                crate::guard::scope::tracked_review_and_risk_noise_paths(
                                    &committed_scope,
                                );
                            committed_ignored_overlap = committed_scope
                                .review_files
                                .iter()
                                .chain(c_tracked.iter())
                                .any(|p| crate::fs::test_path_match(p, &combined_ignore));
                            for f in &committed_scope.review_files {
                                if crate::guard::scope::test_contract_path(f) {
                                    push_unique(&mut live_contract_files, f.clone());
                                }
                                push_unique(&mut live_review_files, f.clone());
                            }
                            for nf in &committed_scope.noise_files {
                                push_unique(&mut live_noise_files, nf.clone());
                                if c_tracked.iter().any(|t| t == nf) {
                                    push_unique(&mut live_risk_noise_files, nf.clone());
                                }
                            }
                            committed_scope_opt = Some(committed_scope);
                        }
                        Err(e) => {
                            eff_gate_state = Some(ReviewState::Incomplete);
                            eval.ev
                                .failed
                                .push(format!("review-scope:SCOPE_EVAL_FAILED: {}", e.message));
                        }
                    }
                }
                let effective_risk = if risk_rank(&plan.declared_risk) > risk_rank(&live_risk) {
                    plan.declared_risk.to_ascii_uppercase()
                } else {
                    live_risk
                };
                let effective_size = if size_rank(&plan.declared_size) > size_rank(&live_size) {
                    plan.declared_size.to_ascii_uppercase()
                } else {
                    live_size
                };
                let live_signals_csv = if live_risk_signals.is_empty() {
                    "none".to_string()
                } else {
                    live_risk_signals.join(",")
                };
                let eff_guidance = crate::guard::scope::derive_review_guidance(
                    &effective_size,
                    &effective_risk,
                    &live_signals_csv,
                    &live_review_files,
                    &live_contract_files,
                    &live_noise_files,
                );
                let mut tracked_paths = live_review_files.clone();
                for rnf in &live_risk_noise_files {
                    push_unique(&mut tracked_paths, rnf.clone());
                }
                tracked_paths.sort();
                let high_or_critical_run = matches!(
                    RiskTier::parse(&effective_risk),
                    Ok(RiskTier::High | RiskTier::Critical)
                );
                needs_independent_review =
                    high_or_critical_run || eff_guidance.final_review_required;
                has_task_single_agent_limit = progress.rows.iter().any(|r| {
                    r.checkpoint_status().requires_review_evidence()
                        && r.review_verdict().is_single_agent_limit()
                });
                if needs_independent_review
                    && (has_task_single_agent_limit
                        || ledger_inspection.as_ref().is_some_and(|l| {
                            matches!(l.state, ReviewState::Ready { .. })
                                && !l.independence.satisfies_mandatory_independent()
                        }))
                {
                    eval.ev.unproven.push(
                        "review-independence:SINGLE_AGENT_LIMIT_BLOCKS_HIGH_RISK: HIGH/CRITICAL or final-review-triggered runs require independent review"
                            .to_string(),
                    );
                }
                let broad_size = SizeClass::parse(&effective_size).is_some_and(SizeClass::is_large);
                let bugbot_required =
                    cfg_res.config.review.bugbot == crate::config::ReviewBugbotMode::Required;
                ledger_required = bugbot_required
                    || high_or_critical_run
                    || broad_size
                    || eff_guidance.final_review_required
                    || ledger_inspection.is_some();
                if ledger_required && ledger_inspection.is_none() {
                    eval.ev.unproven.push(format!(
                        "review-ledger:LEDGER_MISSING: risk={effective_risk} size={effective_size} bugbot={} final_review_required={} requires a verified review ledger before PASS/readiness",
                        cfg_res.config.review.bugbot.as_str(),
                        eff_guidance.final_review_required
                    ));
                } else if eff_gate_state.is_none()
                    && ledger_inspection
                        .as_ref()
                        .is_some_and(|l| matches!(l.state, ReviewState::Ready { .. }))
                    && (high_or_critical_run
                        || eff_guidance.final_review_required
                        || broad_size
                        || committed_ignored_overlap)
                {
                    let live_code_paths: Vec<&String> = tracked_paths
                        .iter()
                        .filter(|p| {
                            !(crate::guard::scope::test_doc_or_asset_path(p)
                                || crate::fs::test_test_path(p))
                        })
                        .collect();
                    let verified_code_scopes: Vec<&str> = plan
                        .tasks
                        .iter()
                        .filter(|t| {
                            proofs.valid_completed_work.contains(&t.id)
                                && eval
                                    .ev
                                    .valid
                                    .iter()
                                    .any(|v| v.starts_with(&format!("{}:verify:", t.id)))
                        })
                        .flat_map(|t| t.scope.iter().map(String::as_str))
                        .collect();
                    let run_verified_code_receipt_ok = !live_code_paths.is_empty()
                        && live_code_paths.iter().all(|cp| {
                            verified_code_scopes.iter().any(|sp| {
                                *sp == "." || path_matches_prefix(cp, sp, case_insensitive)
                            })
                        });
                    let ledger_res = match active_ledger_path.as_ref() {
                        Some(lp) => Ok(Some(lp.clone())),
                        None => resolve_active_review_ledger(&run_dir.join("review-loop")),
                    };
                    match ledger_res {
                        Ok(Some(lp)) => {
                            if let Err(e) = crate::guard::ledger::check_ledger_effective_run_gates(
                                &wt_root,
                                &lp,
                                &combined_ignore,
                                &effective_size,
                                &effective_risk,
                                &eff_guidance,
                                &tracked_paths,
                                committed_scope_opt.as_ref(),
                                run_verified_code_receipt_ok,
                                Some((&wt_maps, &live_head)),
                            ) {
                                let st = ReviewState::from_ledger_error_msg(&e.message);
                                eff_gate_state = Some(st);
                                match st {
                                    ReviewState::Stale => {
                                        eval.ev.stale.push(format!("review-ledger:{}", e.message));
                                    }
                                    ReviewState::Blocked | ReviewState::Corrupt => {
                                        eval.ev.failed.push(format!("review-ledger:{}", e.message));
                                    }
                                    _ => {
                                        eval.ev
                                            .unproven
                                            .push(format!("review-ledger:{}", e.message));
                                    }
                                }
                            }
                        }
                        Ok(None) => {
                            eff_gate_state = Some(ReviewState::Missing {
                                has_ledger_file: true,
                            });
                            eval.ev.missing.push(
                                "review-ledger:LEDGER_MISSING: active review ledger missing during effective gate check"
                                    .to_string(),
                            );
                        }
                        Err(msg) => {
                            eff_gate_state = Some(ReviewState::Corrupt);
                            eval.malformed_reasons.push(msg);
                        }
                    }
                } else if !ledger_required && !tracked_paths.is_empty() {
                    let completed_commits: HashSet<&str> = progress
                        .rows
                        .iter()
                        .filter(|r| proofs.valid_completed_work.contains(&r.id))
                        .flat_map(|r| r.commit_shas.iter())
                        .map(|s| s.trim())
                        .filter(|s| !s.is_empty() && *s != "none")
                        .collect();
                    let completed_scopes: Vec<&str> = plan
                        .tasks
                        .iter()
                        .filter(|t| proofs.valid_completed_work.contains(&t.id))
                        .flat_map(|t| t.scope.iter().map(String::as_str))
                        .collect();
                    let head_covered = live_head.is_empty()
                        || live_head == progress.run_base_sha
                        || completed_commits.contains(live_head.as_str());
                    let fresh_source_paths: Vec<&str> = if plan.kind == PlanKind::ResearchShip {
                        plan.sources
                            .iter()
                            .filter(|s| {
                                eval.ev
                                    .source_status
                                    .get(s.source_id.as_str())
                                    .is_some_and(|st| st == "FRESH")
                            })
                            .map(|s| s.local_path.trim())
                            .filter(|p| !p.is_empty())
                            .collect()
                    } else {
                        Vec::new()
                    };
                    let files_covered = tracked_paths.iter().all(|rf| {
                        completed_scopes
                            .iter()
                            .any(|sp| *sp == "." || path_matches_prefix(rf, sp, case_insensitive))
                            || fresh_source_paths
                                .iter()
                                .any(|sp| path_matches_prefix(rf, sp, case_insensitive))
                    });
                    if !head_covered || !files_covered {
                        eval.ev.stale.push(
                            "review-candidate:CANDIDATE_CHANGED_AFTER_REVIEW: live candidate commits or modified paths exceed reviewed task evidence"
                                .to_string(),
                        );
                    }
                }
            }
        }
    }

    // Stage 3: Reconcile reservations, transitive invalidation, worktree health, snapshot stability, and `--accept-result`.
    let reservations = eval.reconcile_reservations(&mut proofs);
    let dag = eval.reconcile_dag_and_blockers(&reservations, changed_source_ids, &mut proofs)?;

    let wt_report = if is_packet_mode {
        WorktreeHealthReport::default()
    } else {
        let sibling_plan_name = if is_research_ns {
            "master-plan.md"
        } else {
            "research-plan.md"
        };
        let has_sibling_plan = !matches!(
            fs::symlink_metadata(run_dir.join(sibling_plan_name)),
            Err(e) if e.kind() == ErrorKind::NotFound
        );
        let wt_hints = build_worktree_hints_for_run(
            &layout,
            &wt_root,
            &run_dir,
            &target_run_id,
            Some(prog_exists.then_some(raw_progress_opt.as_ref().unwrap_or(&progress))),
            (!has_sibling_plan).then_some(&plan),
            Some(&dispatches),
            &proofs.unintegrated_tasks,
            Some(case_insensitive),
        )?;
        let mut scoped_ignores = Vec::new();
        if !wt_hints.2.is_empty() {
            scoped_ignores.push(ScopedDirtyIgnore {
                worktree_root: Some(wt_hints.1.as_str()),
                paths: &wt_hints.2,
            });
        }
        if !cli_ignore.is_empty() {
            scoped_ignores.push(ScopedDirtyIgnore {
                worktree_root: Some(wt_id.top_norm.as_str()),
                paths: &cli_ignore,
            });
        }
        inspect_worktrees_health_scoped(opts.repo_root, &wt_hints.0, &scoped_ignores)?
    };

    // Advisory only: use the same read-only admission checks as the mutation.
    // resolve-run repeats them under the repo/namespace locks before writing.
    let adoption_authorized = eval.identity_blockers.is_empty()
        && eval.malformed_reasons.is_empty()
        && validate_adopt_run(&layout, &wt_root, &run_dir, &target_run_id).is_ok();

    let stamp_after = capture_run_snapshot_stamp_with_head(
        &wt_root,
        Some(&wt_id.git_dir_path),
        Some(&common_dir_path),
        None,
        &run_dir,
        &plan_file,
        &ev_index_file,
    )?;
    let snapshot_stable = stamp_before == stamp_after;
    if !snapshot_stable {
        eval.identity_blockers
            .push("CONCURRENT_STATE_CHANGE".to_string());
    }

    let can_adopt = adoption_authorized
        && ownership_status != "owned_by_live_peer_worktree"
        && snapshot_stable
        && eval.identity_blockers.is_empty()
        && eval.malformed_reasons.is_empty();

    let accept_decision = accept_spec
        .as_ref()
        .map(|spec| eval.evaluate_accept_result(spec, snapshot_stable, &dag, &proofs.task_fps));

    let mut ev = eval.ev;
    let mut evidence_index = eval.evidence_index;
    let identity_blockers = eval.identity_blockers;
    let malformed_reasons = eval.malformed_reasons;

    let wt_top_canon = exact_worker_root_path(&wt_id.top_norm);
    let has_unexpected_primary_dirty = if is_packet_mode {
        false
    } else {
        let mut expected_prefixes: Vec<&str> = Vec::new();
        for res in &reservations {
            if paths_equal_fs(&res.worker_root, &wt_top_canon, case_insensitive) {
                expected_prefixes.extend(res.write_paths.iter().map(String::as_str));
            }
        }
        for paths in proofs.uncommitted_shared_outputs.values() {
            expected_prefixes.extend(paths.iter().map(String::as_str));
        }
        wt_maps.dirty_all.iter().any(|dp| {
            is_protected_wave_path(dp)
                || !expected_prefixes
                    .iter()
                    .any(|pfx| pfx != &"." && path_matches_prefix(dp, pfx, case_insensitive))
        })
    };

    let needs_attention = !snapshot_stable
        || !identity_blockers.is_empty()
        || !malformed_reasons.is_empty()
        || !progress.blockers.is_empty()
        || progress.rows.iter().any(|r| {
            TaskState::from_checkpoint(&r.checkpoint_status(), r.integration_state().as_ref())
                .needs_attention()
        })
        || !proofs.stale_or_unproven_work.is_empty()
        || !ev.stale.is_empty()
        || !ev.missing.is_empty()
        || !ev.failed.is_empty()
        || ev.unproven.iter().any(|e| !is_claim_unproven_entry(e))
        || !dag.inv.items.is_empty()
        || wt_report.dirty_or_unintegrated_count > 0
        || wt_report.orphaned_or_missing_count > 0
        || reservations.iter().any(is_unhealthy_reservation)
        || (progress.run_status == "PASS"
            && (has_unexpected_primary_dirty || !open_findings.is_empty()))
        || matches!(accept_decision, Some(Err(_)));

    let research_state = if plan.kind == PlanKind::Ship {
        "NOT_APPLICABLE"
    } else if plan
        .claims
        .iter()
        .any(|c| is_claim_blocked(&c.dispute_status, &c.class))
    {
        "DISPUTED_OR_WITHHELD"
    } else if ev.manifest_counts.1 > 0 || ev.manifest_counts.2 > 0 {
        "STALE_OR_MISSING_EVIDENCE"
    } else if ev.manifest_counts.0 > 0 {
        "EVIDENCE_VALIDATED"
    } else {
        "UNVERIFIED"
    };
    let run_review_state = evaluate_run_review_state(
        ledger_required,
        needs_independent_review,
        has_task_single_agent_limit,
        ledger_inspection.as_ref(),
        eff_gate_state,
    );
    if matches!(run_review_state, ReviewState::Ready { .. }) {
        if let Some(ref li) = ledger_inspection {
            ev.valid.push(format!(
                "review-ledger:PASS(indep={},cross_unit={},units={})",
                li.review_independence, li.cross_unit_status, li.unit_count
            ));
        }
    }
    let review_gate_ok = run_review_state.allows_completion();
    let no_unproven_or_stale = ev.stale.is_empty()
        && ev.missing.is_empty()
        && ev.unproven.iter().all(|e| is_claim_unproven_entry(e))
        && proofs.stale_or_unproven_work.is_empty()
        && dag.inv.items.is_empty();
    let engineering_state = if !ev.failed.is_empty()
        || !identity_blockers.is_empty()
        || !malformed_reasons.is_empty()
    {
        "FAILED_OR_BLOCKED"
    } else if proofs.valid_completed_work.len() == plan.tasks.len()
        && !plan.tasks.is_empty()
        && review_gate_ok
        && no_unproven_or_stale
    {
        "VERIFIED_AND_REVIEWED"
    } else if !proofs.valid_completed_work.is_empty() {
        "PARTIAL_VERIFIED"
    } else {
        "IN_PROGRESS_OR_UNVERIFIED"
    };
    let editorial_authority_state = run_review_state.editorial_authority_label();
    let merge_state = if progress.merge_status.is_empty() {
        "NONE".to_string()
    } else {
        progress.merge_status.clone()
    };
    let release_state = if progress.run_status == "PASS"
        && engineering_state == "VERIFIED_AND_REVIEWED"
        && !needs_attention
        && open_findings.is_empty()
    {
        "CANDIDATE_READY"
    } else {
        "NOT_READY"
    };
    let header_tag = if !snapshot_stable {
        "CONCURRENT_STATE_CHANGE"
    } else if !identity_blockers.is_empty() || !malformed_reasons.is_empty() {
        "RUN_BLOCKED"
    } else if needs_attention {
        "RUN_ATTENTION"
    } else {
        "RUN_OK"
    };

    let state = RunState {
        wt_root,
        run_dir,
        run_id: target_run_id,
        live_head,
        case_insensitive,
        snapshot_stable,
        ownership_status,
        can_adopt,
        plan,
        progress,
        reservations,
        proofs,
        dag,
        ev,
        historical_artifacts,
        identity_blockers,
        malformed_reasons,
        open_findings,
        wt_report,
        has_unexpected_primary_dirty,
        accept_decision,
        research_state,
        engineering_state,
        editorial_authority_state,
        release_state,
        merge_state,
        header_tag,
        exit_code: if needs_attention { 2 } else { 0 },
    };

    // Stage 4: Report (task-scoped Context Packet, bounded Resume Packet, or full reconciliation summary).
    if is_packet_mode {
        Ok(render_context_packet(
            &state,
            &mut evidence_index,
            pkt_id,
            opts,
            fmt,
        ))
    } else if opts.resume_packet {
        let resolved_cfg = resolved_cfg_res.map(|r| r.config).unwrap_or_else(|| {
            crate::config::resolve_config(Some(&state.wt_root), None, &[]).config
        });
        let max_concurrency =
            super::wave::resolve_wave_concurrency(0, &resolved_cfg, "RUN_FAIL")? as usize;
        Ok(render_resume_packet(
            &state,
            fmt,
            &resolved_cfg.context,
            max_concurrency,
        ))
    } else {
        Ok(render_run_report(&state, opts, fmt))
    }
}

fn shell_hint_single_quote(raw: &str) -> String {
    let base = crate::fs::strip_unsafe_control_chars(raw).replace(['\r', '\n', '\t'], " ");
    let clean = if cfg!(windows) {
        // PowerShell single-quoted strings escape `'` by doubling (`''`), and treat Unicode
        // single-quote characters `\u{2018}`..`\u{201B}` as string terminators.
        base.replace(['\'', '\u{2018}', '\u{2019}', '\u{201A}', '\u{201B}'], "''")
    } else {
        base.replace(
            ['\'', '\u{2018}', '\u{2019}', '\u{201A}', '\u{201B}'],
            "'\\''",
        )
    };
    format!("'{clean}'")
}

fn build_verify_next_check_hint(
    wt_root: &Path,
    run_dir: &Path,
    task_id: &str,
    verification: &str,
    required_cases: &[super::test_proof::RequiredTestCase],
) -> String {
    let wt_q = shell_hint_single_quote(&display_clean(wt_root));
    let cmd_q = shell_hint_single_quote(verification);
    let rcpt_q = shell_hint_single_quote(&format!(
        "{}/evidence/{task_id}.verify",
        display_clean(run_dir)
    ));
    let mut flags = String::new();
    if !required_cases.is_empty() {
        for c in required_cases {
            let sel = c.cli_selector_hint_safe();
            flags.push_str(&format!(" --required-case '{sel}'"));
        }
        flags.push_str(" --test-results-format RESULTS_FORMAT");
    }
    format!(
        "b3 guard verify-run --repo-root {wt_q} --task-id {task_id} --verify-cmd {cmd_q} --receipt-path {rcpt_q}{flags}"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guard::test_support::{git_ok, init_test_repo};

    // A subprocess, not a fabricated token, acquires the production lock
    // before the parent forcibly terminates only that controlled fixture.
    #[cfg(windows)]
    #[test]
    fn f16_process_holder_helper() {
        let Ok(root) = std::env::var("B3_F16_FIXTURE_ROOT") else {
            return;
        };
        let root = PathBuf::from(root);
        let ns = root.join("ship");
        assert_eq!(
            fs::read(root.join("preserved")).unwrap(),
            b"preexisting bytes"
        );
        let mode = std::env::var("B3_F16_FIXTURE_MODE").unwrap();
        if mode == "before-metadata" {
            require_local_state_lock_volume(&root).unwrap();
            let _file = create_state_lock_file(&root.join(".state.lock")).unwrap();
            fs::write(root.join("ready"), b"acquired").unwrap();
            std::thread::sleep(Duration::from_secs(90));
            return;
        }
        let (_repo, _namespace) = match mode.as_str() {
            "repo" => (Some(StateLockGuard::acquire(&root, "TEST").unwrap()), None),
            "namespace" => (None, Some(StateLockGuard::acquire(&ns, "TEST").unwrap())),
            "both" | "surviving-child" => {
                let (repo, namespace) = acquire_repo_and_ns_locks(&ns, "TEST").unwrap();
                (Some(repo), Some(namespace))
            }
            _ => panic!("unknown fixture mode"),
        };
        // Spawn a real descendant only after both short locks are acquired.
        // It is a controlled fixture with an independent bounded exit path.
        let survivor = if mode == "surviving-child" {
            use std::process::{Command, Stdio};
            Some(
                Command::new(std::env::current_exe().unwrap())
                    .args([
                        "--exact",
                        "guard::runs::tests::f16_surviving_child_helper",
                        "--nocapture",
                    ])
                    .env("B3_F16_SURVIVOR_ROOT", &root)
                    .env_remove("B3_F16_FIXTURE_ROOT")
                    .env_remove("B3_F16_FIXTURE_MODE")
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .unwrap(),
            )
        } else {
            None
        };
        fs::write(root.join("ready"), b"acquired").unwrap();
        std::thread::sleep(Duration::from_secs(90));
        if let Some(mut survivor) = survivor {
            let _ = survivor.wait();
        }
    }

    // This fixture has no lock or managed-artifact authority. It acknowledges a
    // probe only after its former holder has been terminated and another
    // generation acquired the locks. Its bounded stop path covers test panic.
    #[cfg(windows)]
    #[test]
    fn f16_surviving_child_helper() {
        use std::time::Instant;
        let Ok(root) = std::env::var("B3_F16_SURVIVOR_ROOT") else {
            return;
        };
        let root = PathBuf::from(root);
        assert_eq!(
            fs::read(root.join("preserved")).unwrap(),
            b"preexisting bytes"
        );
        fs::write(root.join("child-ready"), b"alive").unwrap();
        let started = Instant::now();
        while root.is_dir() && started.elapsed() < Duration::from_secs(40) {
            if root.join("child-release").is_file() {
                fs::write(root.join("child-done"), b"done").unwrap();
                return;
            }
            if root.join("child-probe").is_file() && !root.join("child-response").is_file() {
                let staged = root.join("child-response-staged");
                fs::write(&staged, b"alive-after-reacquire").unwrap();
                fs::rename(&staged, root.join("child-response")).unwrap();
            }
            std::thread::sleep(Duration::from_millis(25));
        }
    }
    #[cfg(windows)]
    fn f16_interrupted_holder(mode: &str) {
        use crate::guard::test_support::TempDirGuard;
        use std::process::{Child, Command, Stdio};
        use std::time::Instant;

        struct FixtureChild(Child);
        impl Drop for FixtureChild {
            fn drop(&mut self) {
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }
        let dir = TempDirGuard::new_non_git("v2910-f16-process");
        let root = &dir.path;
        struct FixtureSurvivor<'a>(&'a Path, bool);
        impl Drop for FixtureSurvivor<'_> {
            fn drop(&mut self) {
                if !self.1 {
                    return;
                }
                let _ = fs::write(self.0.join("child-release"), b"release");
                let started = Instant::now();
                while self.0.join("child-ready").is_file()
                    && !self.0.join("child-done").is_file()
                    && started.elapsed() < Duration::from_secs(5)
                {
                    std::thread::sleep(Duration::from_millis(25));
                }
            }
        }
        let _survivor = FixtureSurvivor(root, mode == "surviving-child");
        let ns = root.join("ship");
        fs::create_dir_all(&ns).unwrap();
        let sentinel = root.join("preserved");
        fs::write(&sentinel, b"preexisting bytes").unwrap();
        let mut child = FixtureChild(
            Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "guard::runs::tests::f16_process_holder_helper",
                    "--nocapture",
                ])
                .env("B3_F16_FIXTURE_ROOT", root)
                .env("B3_F16_FIXTURE_MODE", mode)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .unwrap(),
        );
        let started = Instant::now();
        loop {
            if root.join("ready").is_file()
                && (mode != "surviving-child" || root.join("child-ready").is_file())
            {
                break;
            }
            assert!(
                child.0.try_wait().unwrap().is_none()
                    && started.elapsed() < Duration::from_secs(15),
                "native fixture holder did not reach the acquired barrier: {mode}"
            );
            std::thread::sleep(Duration::from_millis(25));
        }
        let lock_dir = if mode == "namespace" { &ns } else { root };
        let existing = fs::read(lock_dir.join(".state.lock")).unwrap();
        let lock_path = lock_dir.join(".state.lock");
        // The pre-V3 path-based create_new must also fail while the new
        // process holds the same name; never rely on two lock schemes.
        assert!(OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&lock_path)
            .is_err());
        assert!(fs::remove_file(&lock_path).is_err());
        assert!(OpenOptions::new().write(true).open(&lock_path).is_err());
        let contender = StateLockGuard::acquire(lock_dir, "TEST");
        assert!(contender.is_err(), "live holder must exclude contenders");
        assert_eq!(fs::read(lock_dir.join(".state.lock")).unwrap(), existing);
        child.0.kill().unwrap();
        assert!(!child.0.wait().unwrap().success());
        // This must succeed without opening a different path or deleting a
        // stale sentinel manually. The interrupted holder ran the real lock.
        let recovered = acquire_repo_and_ns_locks(&ns, "TEST");
        assert!(
            recovered.is_ok(),
            "interrupted {mode} lock not recoverable: {:?}",
            recovered.err()
        );
        assert_eq!(fs::read(&sentinel).unwrap(), b"preexisting bytes");
        if mode == "surviving-child" {
            fs::write(root.join("child-probe"), b"probe").unwrap();
            let started = Instant::now();
            while !root.join("child-response").is_file() {
                assert!(
                    started.elapsed() < Duration::from_secs(5),
                    "controlled child did not survive/reply after reacquisition"
                );
                std::thread::sleep(Duration::from_millis(25));
            }
            assert_eq!(
                fs::read(root.join("child-response")).unwrap(),
                b"alive-after-reacquire"
            );
            fs::write(root.join("child-release"), b"release").unwrap();
            let started = Instant::now();
            while !root.join("child-done").is_file() {
                assert!(
                    started.elapsed() < Duration::from_secs(5),
                    "controlled child did not acknowledge shutdown"
                );
                std::thread::sleep(Duration::from_millis(25));
            }
        }
    }

    #[cfg(windows)]
    #[test]
    fn v2910_f16_interrupted_repo_lock() {
        f16_interrupted_holder("repo");
    }

    #[cfg(windows)]
    #[test]
    fn v2910_f16_interrupted_namespace_lock() {
        f16_interrupted_holder("namespace");
    }

    #[cfg(windows)]
    #[test]
    fn v2910_f16_interrupted_both_locks() {
        f16_interrupted_holder("both");
    }
    #[cfg(windows)]
    #[test]
    fn v2910_f16_surviving_child_does_not_inherit_short_state_locks() {
        f16_interrupted_holder("surviving-child");
    }
    #[cfg(windows)]
    #[test]
    fn v2910_f16_interrupted_before_metadata() {
        f16_interrupted_holder("before-metadata");
    }

    #[test]
    fn v2910_f16_legacy_sentinel_remains_unchanged() {
        use crate::guard::test_support::TempDirGuard;

        let dir = TempDirGuard::new_non_git("v2910-f16-legacy");
        let lock = dir.path.join(".state.lock");
        fs::write(&lock, b"legacy-token\n").unwrap();
        let denied = StateLockGuard::acquire(&dir.path, "TEST");
        assert!(denied.is_err());
        assert!(denied
            .err()
            .unwrap()
            .message
            .contains("state lock held by another process"));
        assert_eq!(fs::read(&lock).unwrap(), b"legacy-token\n");
    }

    #[cfg(windows)]
    #[test]
    fn v2910_f16_unsafe_storage_rejected_before_io() {
        for path in [
            Path::new(r"\\fixture-only\not-a-real-share\state"),
            Path::new(r"\\?\UNC\fixture-only\not-a-real-share\state"),
            Path::new(r"relative\state"),
        ] {
            let err = require_local_state_lock_volume(path).unwrap_err();
            assert_eq!(err.kind(), ErrorKind::Unsupported);
        }
    }

    #[cfg(windows)]
    #[test]
    fn v2910_f16_concurrent_acquisition_has_one_winner() {
        use crate::guard::test_support::TempDirGuard;
        use std::sync::{mpsc, Arc, Barrier};

        let dir = TempDirGuard::new_non_git("v2910-f16-contenders");
        let barrier = Arc::new(Barrier::new(2));
        let (tx, rx) = mpsc::channel();
        std::thread::scope(|scope| {
            let mut releases = Vec::new();
            for _ in 0..2 {
                let start = Arc::clone(&barrier);
                let (release_tx, release_rx) = mpsc::channel::<()>();
                releases.push(release_tx);
                let tx = tx.clone();
                let root = &dir.path;
                scope.spawn(move || {
                    start.wait();
                    let owner = StateLockGuard::acquire(root, "TEST");
                    tx.send(owner.is_ok()).unwrap();
                    // Keep any winner alive through the loser's complete
                    // acquisition loop, not merely until it starts.
                    let _ = release_rx.recv_timeout(Duration::from_secs(20));
                    drop(owner);
                });
            }
            let first = rx.recv_timeout(Duration::from_secs(15));
            let second = rx.recv_timeout(Duration::from_secs(15));
            drop(releases);
            assert!(first.unwrap() ^ second.unwrap());
        });
        assert!(!dir.path.join(".state.lock").exists());
        assert!(StateLockGuard::acquire(&dir.path, "TEST").is_ok());
    }

    #[test]
    fn v299_f02_verification_admission_respects_active_writer_reservations() {
        let (repo, _state) = init_test_repo("verify-admission-dispatch");
        let state_root = resolve_repo_state_root_for_wt(&repo).unwrap();
        let run_id = "20261230-0000-dispatch";
        let run = state_root.join("ship/runs").join(run_id);
        let dispatches = run.join("dispatches");
        fs::create_dir_all(&dispatches).unwrap();
        let reservation = dispatches.join("t001__w1.dispatch");
        fs::write(
            &reservation,
            format!(
                "schema=b3-dispatch-v1\nstate=active\ntask_id=T001\nagent_id=w1\ndispatch_plan_version=1\ndispatch_fingerprint={}\nmode=ISOLATED_WRITES\nworker_root={}\nbase_sha={}\nwrite_paths=a.rs\nread_paths=none\nstage=execution\nrecorded_at_utc=2026-12-30T00:00:00Z\nexit_outcome=none\nexited_at_utc=none\n",
                "a".repeat(64),
                exact_worker_root_path(&repo.to_string_lossy()),
                "b".repeat(40),
            ),
        )
        .unwrap();
        let contents = fs::read(&reservation).unwrap();
        let denied = ensure_worktree_not_reserved_by_active_dispatch(
            &state_root,
            &repo,
            Some(("research-ship", run_id)),
            true,
            false,
            "TEST",
        )
        .unwrap_err();
        assert!(
            denied.message.contains("actively reserved by dispatch"),
            "{}",
            denied.message
        );
        // Verification within its authorized run may accompany the dispatch,
        // whereas adopting the worker's run as parent is still forbidden.
        assert!(ensure_worktree_not_reserved_by_active_dispatch(
            &state_root,
            &repo,
            Some(("ship", run_id)),
            true,
            false,
            "TEST",
        )
        .is_ok());
        assert!(ensure_worktree_not_reserved_by_active_dispatch(
            &state_root,
            &repo,
            Some(("ship", run_id)),
            false,
            true,
            "TEST",
        )
        .is_err());
        assert_eq!(fs::read(&reservation).unwrap(), contents);
    }

    #[test]
    fn v299_f08_verification_claim_uses_execution_root_not_historical_owner() {
        let (repo, _state) = init_test_repo("verify-actual-root");
        let state_root = resolve_repo_state_root_for_wt(&repo).unwrap();
        let run_id = "20261230-0000-verification";
        let run = state_root.join("ship/runs").join(run_id);
        fs::create_dir_all(&run).unwrap();
        let independent = repo.parent().unwrap().join("independent");
        let actual = exact_worker_root_path(&repo.to_string_lossy());
        let other = exact_worker_root_path(&independent.to_string_lossy());
        let claim = run.join(format!(".verify-active-{}.lock", "a".repeat(64)));
        fs::write(&claim, format!("b3-verify-active-v2:1:1.1\nroot={actual}")).unwrap();
        assert!(verification_claim_conflicts(&run, &actual, false).unwrap());
        assert!(!verification_claim_conflicts(&run, &other, false).unwrap());
        assert!(verification_claim_conflicts(&run, &format!("{actual}/nested"), false).unwrap());
        assert!(ensure_worktree_not_reserved_by_active_dispatch(
            &state_root,
            &repo,
            Some(("research-ship", run_id)),
            false,
            false,
            "TEST"
        )
        .is_err());
        fs::write(&claim, "b3-verify-active-v1:1:1.1").unwrap();
        assert!(verification_claim_conflicts(&run, &other, false).unwrap());
        fs::write(&claim, "b3-verify-active-v2:1:1.1\nroot=relative").unwrap();
        assert!(verification_claim_conflicts(&run, &other, false).is_err());
        fs::remove_file(&claim).unwrap();
        assert!(!verification_claim_conflicts(&run, &actual, false).unwrap());
    }

    #[test]
    fn v299_f04_read_only_adoption_authority_matches_mutation() {
        let (repo, _state) = init_test_repo("adoption-claim-parity");
        let layout = RunLayout::resolve_wt(&repo, "ship", "TEST").unwrap();
        let run_id = "20261230-0000-adopt";
        let run = layout.runs_dir.join(run_id);
        fs::create_dir_all(&run).unwrap();
        let claim = run.join(format!(".verify-active-{}.lock", "a".repeat(64)));
        fs::write(&claim, "b3-verify-active-v1:1:1.1").unwrap();
        assert!(validate_adopt_run(&layout, &repo, &run, run_id).is_err());
        assert!(adopt_run(&layout, &repo, &run, run_id).is_err());
        assert!(!layout.current_file.exists());
        fs::remove_file(&claim).unwrap(); // isolated test fixture cleanup
        assert!(validate_adopt_run(&layout, &repo, &run, run_id).is_ok());
        assert!(adopt_run(&layout, &repo, &run, run_id).is_ok());
        assert_eq!(
            read_current_run_id_for_wt(&layout.current_file, &repo).as_deref(),
            Some(run_id)
        );
    }

    #[test]
    fn v299_t009_claim_owner_metadata_requires_matching_safe_root() {
        let (tmp, _state) = init_test_repo("runs-claim-owner-metadata");
        let root = tmp.to_string_lossy();
        let key = worktree_key_for_wt(&tmp);
        assert!(claim_owner_identity_matches(&key, Some(&root)));
        assert!(!claim_owner_identity_matches(&key, None));
        assert!(!claim_owner_identity_matches(&key, Some("relative")));
        assert!(!claim_owner_identity_matches("unrecognized", Some(&root)));
    }

    #[test]
    fn shell_hint_single_quote_prevents_quote_breakout() {
        let quoted = shell_hint_single_quote("a'; calc # \u{2018}x\u{2019}");
        if cfg!(windows) {
            assert_eq!(quoted, "'a''; calc # ''x'''");
            assert!(!quoted.contains("'\\''"));
        } else {
            assert_eq!(quoted, "'a'\\''; calc # '\\''x'\\'''");
        }
    }

    #[test]
    fn parse_progress_preserves_trailing_empty_columns() {
        let md = "\
# Progress
- run_id: 20261201-2240-test
- plan_version: 1
- run_base_sha: 0123456789abcdef0123456789abcdef01234567
- run_status: running
## Tasks
| id | status | mode | worker_root | task_base | scope | commit | verification | review | integration | impl_agent | dispatch_plan_version | dispatch_fingerprint |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
|T001|in_progress|SHARED_DISJOINT_WRITES|/tmp/wt|0123456789abcdef0123456789abcdef01234567|src/a.rs|||pending|pending|a1|1||
|T002|pending||||||||||||
";
        let parsed = parse_progress_markdown(md, false);
        assert!(
            parsed.malformed_reasons.is_empty(),
            "unexpected malformed reasons: {:?}",
            parsed.malformed_reasons
        );
        assert_eq!(parsed.rows.len(), 2);
        assert_eq!(parsed.rows[0].id, "T001");
        assert_eq!(parsed.rows[0].impl_agent, "a1");
        assert_eq!(parsed.rows[1].id, "T002");
        assert_eq!(parsed.rows[1].status, "pending");
    }

    #[test]
    fn parse_progress_merges_approach_before_tasks_without_shadowing() {
        let md = "\
# Progress
- run_id: 20261202-0000-test
- plan_version: 1
- run_base_sha: 0123456789abcdef0123456789abcdef01234567
- run_status: running
## Approach
### T001
- readiness: ready
- plan_version: 1
- approach_at_sha: 0123456789abcdef0123456789abcdef01234567
- watched_paths: src/a.rs,src/b.rs
- read_only_deps: src/lib.rs
## Tasks
| id | status | mode | worker_root | task_base | scope | commit | verification | review | integration | impl_agent | dispatch_plan_version | dispatch_fingerprint |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
|T001|completed|SHARED_DISJOINT_WRITES|/tmp/wt|0123456789abcdef0123456789abcdef01234567|src/a.rs|1111111111111111111111111111111111111111|evidence/T001.verify|PASS|integrated|a1|1||
";
        let parsed = parse_progress_markdown(md, false);
        assert!(parsed.malformed_reasons.is_empty());
        assert_eq!(parsed.rows.len(), 1, "must not duplicate T001 stub row");
        let r = &parsed.rows[0];
        assert_eq!(r.id, "T001");
        assert_eq!(r.status, "completed");
        assert_eq!(r.integration.as_deref(), Some("integrated"));
        assert_eq!(r.review, "PASS");
        assert_eq!(r.verification, "evidence/T001.verify");
        assert_eq!(
            r.commit_shas,
            vec!["1111111111111111111111111111111111111111".to_string()]
        );
        assert_eq!(r.watched_paths, vec!["src/a.rs", "src/b.rs"]);
        assert_eq!(r.read_only_deps, vec!["src/lib.rs"]);
        assert_eq!(r.readiness, "ready");
    }

    #[test]
    fn v299_t009_claim_snapshot_detects_creation_change_and_removal() {
        let (tmp, _state) = init_test_repo("runs-verify-claim-stamp");
        let run_dir = tmp.join("run");
        fs::create_dir_all(&run_dir).unwrap();
        fs::write(tmp.join("a.txt"), "hello").unwrap();
        git_ok(&tmp, &["add", "a.txt"]);
        git_ok(&tmp, &["commit", "-m", "init"]);
        let plan = run_dir.join("master-plan.md");
        let ev = run_dir.join("evidence-index.md");
        let path = run_dir.join(format!(".verify-active-{}.lock", "a".repeat(64)));
        let snapshot = || capture_run_snapshot_stamp(&tmp, &run_dir, &plan, &ev);
        let empty = snapshot().unwrap();
        fs::write(&path, "b3-verify-active-v1:1:1.1").unwrap();
        let first = snapshot().unwrap();
        assert_ne!(empty, first);
        assert_eq!(first, snapshot().unwrap());
        fs::write(&path, "b3-verify-active-v1:1:1.2").unwrap();
        let changed = snapshot().unwrap();
        assert_ne!(
            first, changed,
            "same-length replacement must invalidate snapshot"
        );
        fs::write(&path, "malformed").unwrap();
        assert!(snapshot().is_err());
        fs::remove_file(&path).unwrap();
        let invalid_name = run_dir.join(".verify-active-invalid.lock");
        fs::write(&invalid_name, "b3-verify-active-v1:1:1.1").unwrap();
        assert!(snapshot().is_err());
        fs::remove_file(invalid_name).unwrap();
        assert_eq!(empty, snapshot().unwrap());
    }

    #[test]
    fn snapshot_stamp_detects_concurrent_checkpoint_modification() {
        let (tmp, _state) = init_test_repo("runs-stamp");
        let run_dir = tmp.join("run");
        fs::create_dir_all(&run_dir).unwrap();
        fs::write(tmp.join("a.txt"), "hello\n").unwrap();
        git_ok(&tmp, &["add", "a.txt"]);
        git_ok(&tmp, &["commit", "-m", "init"]);

        let prog = run_dir.join("progress.md");
        let plan = run_dir.join("master-plan.md");
        let ev = run_dir.join("evidence-index.md");
        fs::write(&prog, "# Progress\n- run_id: r1\n").unwrap();
        fs::write(&plan, "# Plan\n- version: 1\n").unwrap();

        let s1 = capture_run_snapshot_stamp(&tmp, &run_dir, &plan, &ev).unwrap();
        fs::write(&prog, "# Progress\n- run_id: r1\n- run_status: changed\n").unwrap();
        let s2 = capture_run_snapshot_stamp(&tmp, &run_dir, &plan, &ev).unwrap();
        assert_ne!(s1, s2, "stamp must detect checkpoint mutation");
    }

    #[test]
    fn v293_pre_f03_snapshot_stamp_detects_sibling_plan_interleaving() {
        let (tmp, _state) = init_test_repo("runs-stamp-sibling");
        let run_dir = tmp.join("run");
        fs::create_dir_all(&run_dir).unwrap();
        fs::write(tmp.join("a.txt"), "hello\n").unwrap();
        git_ok(&tmp, &["add", "a.txt"]);
        git_ok(&tmp, &["commit", "-m", "init"]);

        let prog = run_dir.join("progress.md");
        let master = run_dir.join("master-plan.md");
        let research = run_dir.join("research-plan.md");
        let ev = run_dir.join("evidence-index.md");
        fs::write(&prog, "# Progress\n- run_id: r1\n").unwrap();
        fs::write(&master, "# Plan\n- version: 1\n").unwrap();

        // Ship selected plan = master-plan.md; sibling = research-plan.md.
        let s1 = capture_run_snapshot_stamp(&tmp, &run_dir, &master, &ev).unwrap();
        fs::write(&research, "# Research Plan: shadow\n- version: 1\n").unwrap();
        let s2 = capture_run_snapshot_stamp(&tmp, &run_dir, &master, &ev).unwrap();
        assert_ne!(
            s1, s2,
            "snapshot stamp must detect sibling research-plan.md creation"
        );

        fs::write(
            &research,
            "# Research Plan: shadow\n- version: 2\n- extra: changed\n",
        )
        .unwrap();
        let s3 = capture_run_snapshot_stamp(&tmp, &run_dir, &master, &ev).unwrap();
        assert_ne!(
            s2, s3,
            "snapshot stamp must detect sibling research-plan.md modification"
        );

        fs::remove_file(&research).unwrap();
        let s4 = capture_run_snapshot_stamp(&tmp, &run_dir, &master, &ev).unwrap();
        assert_ne!(
            s3, s4,
            "snapshot stamp must detect sibling research-plan.md deletion"
        );

        // Symmetric check for ResearchShip selected plan = research-plan.md; sibling = master-plan.md.
        fs::write(&research, "# Research Plan: real\n- version: 1\n").unwrap();
        fs::remove_file(&master).unwrap();
        let r1 = capture_run_snapshot_stamp(&tmp, &run_dir, &research, &ev).unwrap();
        fs::write(&master, "# Plan\n- version: 9\n").unwrap();
        let r2 = capture_run_snapshot_stamp(&tmp, &run_dir, &research, &ev).unwrap();
        assert_ne!(
            r1, r2,
            "snapshot stamp must detect sibling master-plan.md creation in research runs"
        );
    }

    #[test]
    fn ia12_snapshot_stamp_detects_nested_evidence_mutation_and_rejects_nested_symlink() {
        let (tmp, _state) = init_test_repo("runs-stamp-nested");
        let run_dir = tmp.join("run");
        let nested = run_dir.join("evidence").join("sub");
        fs::create_dir_all(&nested).unwrap();
        fs::write(tmp.join("a.txt"), "hello\n").unwrap();
        git_ok(&tmp, &["add", "a.txt"]);
        git_ok(&tmp, &["commit", "-m", "init"]);

        let prog = run_dir.join("progress.md");
        let plan = run_dir.join("master-plan.md");
        let ev = run_dir.join("evidence-index.md");
        fs::write(&prog, "# Progress\n- run_id: r1\n").unwrap();
        fs::write(&plan, "# Plan\n- version: 1\n").unwrap();

        let s0 = capture_run_snapshot_stamp(&tmp, &run_dir, &plan, &ev).unwrap();
        let nested_rec = nested.join("T1.verify");
        fs::write(&nested_rec, "status=PASS\n").unwrap();
        let s1 = capture_run_snapshot_stamp(&tmp, &run_dir, &plan, &ev).unwrap();
        assert_ne!(
            s0, s1,
            "snapshot stamp must detect nested evidence file creation"
        );

        fs::write(&nested_rec, "status=PASS\nreused=1\n").unwrap();
        let s2 = capture_run_snapshot_stamp(&tmp, &run_dir, &plan, &ev).unwrap();
        assert_ne!(
            s1, s2,
            "snapshot stamp must detect nested evidence file mutation"
        );

        fs::remove_file(&nested_rec).unwrap();
        let s3 = capture_run_snapshot_stamp(&tmp, &run_dir, &plan, &ev).unwrap();
        assert_ne!(
            s2, s3,
            "snapshot stamp must detect nested evidence file deletion"
        );

        // Symlink/junction inside nested evidence directory must fail closed with STATE_UNSAFE.
        let outside = tmp.join("outside_ev_target");
        fs::create_dir_all(&outside).unwrap();
        let sym = nested.join("sym_dir");
        let linked = {
            #[cfg(windows)]
            {
                let link_win = sym.to_string_lossy().replace('/', "\\");
                let target_win = outside.to_string_lossy().replace('/', "\\");
                std::process::Command::new("cmd")
                    .args(["/C", "mklink", "/J", &link_win, &target_win])
                    .output()
                    .is_ok_and(|o| o.status.success())
            }
            #[cfg(unix)]
            {
                std::os::unix::fs::symlink(&outside, &sym).is_ok()
            }
        };
        assert!(linked, "must create junction/symlink inside evidence/sub");
        let err = capture_run_snapshot_stamp(&tmp, &run_dir, &plan, &ev)
            .expect_err("nested symlink inside evidence/ must fail closed");
        assert!(
            err.message.contains("STATE_UNSAFE"),
            "expected STATE_UNSAFE, got: {}",
            err.message
        );

        // Excessively deep nested directory under evidence/ must fail closed instead of silently truncating.
        #[cfg(windows)]
        fs::remove_dir(&sym).unwrap();
        #[cfg(unix)]
        fs::remove_file(&sym).unwrap();
        let too_deep = nested.join("d2").join("d3");
        fs::create_dir_all(&too_deep).unwrap();
        let err_depth = capture_run_snapshot_stamp(&tmp, &run_dir, &plan, &ev)
            .expect_err("nested evidence dir exceeding depth limit must fail closed");
        assert!(
            err_depth.message.contains("STATE_UNSAFE") && err_depth.message.contains("depth limit"),
            "expected STATE_UNSAFE depth limit, got: {}",
            err_depth.message
        );
    }

    #[test]
    fn packet_helpers_dedup_trim_and_measure_fixed_point() {
        let mut ro = Vec::new();
        push_unique_read_only(&mut ro, "./docs/guide.md", true);
        push_unique_read_only(&mut ro, "docs\\guide.md", true);
        push_unique_read_only(&mut ro, "Docs/guide.md", true);
        push_unique_read_only(&mut ro, "T001:api_v1", true);
        push_unique_read_only(&mut ro, "T002:api_v1", true);
        push_unique_read_only(&mut ro, "T001:api_v1", true);
        assert_eq!(ro, vec!["docs/guide.md", "T001:api_v1", "T002:api_v1"]);

        let items = vec!["a".to_string(), "b".to_string(), "c".to_string()];
        assert_eq!(build_trimmed_list(&items, 0), items);
        assert_eq!(
            build_trimmed_list(&items, 2),
            vec!["a".to_string(), "(+2 omitted; see refs)".to_string()]
        );
        assert_eq!(
            build_trimmed_list(&items, 3),
            vec!["(+3 omitted; see refs)".to_string()]
        );

        let pad = "x".repeat(990);
        let (out, len) = render_packet_with_measured_bytes(|b| format!("{pad}|bytes:{b}"));
        assert_eq!(out.len(), len);
        assert_eq!(len, 1001);

        // Binary-search adaptive trimming renders in O(log L), never quadratic O(L^2).
        let big_items: Vec<String> = (0..500).map(|i| format!("ITEM_{i:04}")).collect();
        let cfg = crate::config::ContextConfig {
            mode: crate::config::ContextMode::Adaptive,
            packet_max_bytes: 1024,
        };
        let render_calls = std::cell::Cell::new(0usize);
        let (trimmed, code) =
            render_adaptive_packet(&cfg, [big_items.len()], 0, |om, m, st, oo, _h| {
                render_calls.set(render_calls.get() + 1);
                let sub = build_trimmed_list(&big_items, om[0]);
                render_packet_with_measured_bytes(|b| {
                    format!(
                        "mode={m}|status={st}|oo={oo}|bytes={b}|items={}",
                        sub.join(",")
                    )
                })
            });
        assert_eq!(code, 0);
        assert!(trimmed.len() <= 1024, "trimmed len {}", trimmed.len());
        assert!(
            render_calls.get() <= 20,
            "expected O(log L) <= 20 outer renders, got {}",
            render_calls.get()
        );
    }

    #[test]
    fn read_approach_header_checked_skips_body_sections() {
        let (tmp, _state) = init_test_repo("runs-app-hdr");
        let app = tmp.path.join("T001.md");
        let huge_body = "BODY_SENTINEL ".repeat(500);
        fs::write(
            &app,
            format!(
                "# T001\n- depth: detailed\n- readiness: ready\n- plan_version: 2\n- task_spec_fingerprint: abc123\n- watched_paths: src/a.rs\n## Inspected\n- watched_paths: src/should_not_apply.rs\n{huge_body}\n"
            ),
        )
        .unwrap();
        let hdr = read_approach_header_checked(&app, "approach/T001.md", "RUN_CHECK_FAIL").unwrap();
        assert!(hdr.contains("task_spec_fingerprint: abc123"));
        assert!(!hdr.contains("BODY_SENTINEL"));

        // apply_approach_file_to_row stops at ## heading across all modes (R008 parity).
        let mut row = ParsedProgressRow {
            id: "T001".into(),
            status: "pending".into(),
            phase: "execution".into(),
            mode: String::new(),
            worker_root: String::new(),
            base_sha: String::new(),
            scope: Vec::new(),
            commit_shas: Vec::new(),
            verification: String::new(),
            review: String::new(),
            integration: None,
            readiness: String::new(),
            plan_version: String::new(),
            spec_fingerprint: String::new(),
            evidence_refs: Vec::new(),
            impl_agent: String::new(),
            dispatch_attempt_id: String::new(),
            dispatch_plan_version: String::new(),
            dispatch_fingerprint: String::new(),
            watched_paths: Vec::new(),
            read_only_deps: Vec::new(),
            approach_at_sha: String::new(),
        };
        let full_raw = fs::read_to_string(&app).unwrap();
        let mut seen = HashMap::new();
        let mut malformed = Vec::new();
        apply_approach_file_to_row(&mut row, &full_raw, &mut seen, &mut malformed);
        assert_eq!(row.watched_paths, vec!["src/a.rs"]);

        // Both oversized single-line and oversized-body approach files fail validate_nonlink_regular_file identically.
        let big = tmp.path.join("T002.md");
        let giant_line = "X".repeat((MAX_CHECKPOINT_BYTES as usize) + 128);
        fs::write(&big, giant_line).unwrap();
        let err =
            read_approach_header_checked(&big, "approach/T002.md", "RUN_CHECK_FAIL").unwrap_err();
        assert!(
            err.message.contains("exceeds max size limit"),
            "{}",
            err.message
        );
        let big_body = tmp.path.join("T003.md");
        fs::write(
            &big_body,
            format!(
                "# T003\n- readiness: ready\n## Inspected\n{}\n",
                "Y".repeat((MAX_CHECKPOINT_BYTES as usize) + 128)
            ),
        )
        .unwrap();
        let err_body =
            read_approach_header_checked(&big_body, "approach/T003.md", "RUN_CHECK_FAIL")
                .unwrap_err();
        assert!(
            err_body.message.contains("exceeds max size limit"),
            "{}",
            err_body.message
        );
    }

    #[test]
    fn read_run_status_rejects_oversized_progress_fail_closed() {
        let (tmp, _state) = init_test_repo("runs-status-limit");
        let run_dir = tmp.path.join("run");
        fs::create_dir_all(&run_dir).unwrap();
        let big = format!(
            "# Progress\n- run_status: PASS\n{}\n",
            "P".repeat((MAX_CHECKPOINT_BYTES as usize) + 128)
        );
        fs::write(run_dir.join("progress.md"), big).unwrap();
        assert_eq!(read_run_status(&run_dir), "unknown");
    }

    #[test]
    fn exact_worker_root_path_preserves_trailing_whitespace() {
        let plain = exact_worker_root_path("/tmp/case");
        let trailing = exact_worker_root_path("/tmp/case ");
        assert_ne!(plain, trailing);
        assert!(trailing.ends_with("case "), "got '{trailing}'");
        assert!(!paths_equal_fs(&plain, &trailing, false));
        assert!(!test_worktree_root_overlap(&plain, &trailing, false));
        assert_eq!(exact_worker_root_path(""), "");
        assert_eq!(exact_worker_root_path("   "), "");
    }

    #[test]
    fn pr104r13_dispatch_path_roundtrip_property() {
        use crate::guard::test_support::TempDirGuard;
        let dir = TempDirGuard::new("pr104r13-roundtrip");
        let fp = "a".repeat(64);
        let good_sha = "b".repeat(40);
        let mk_rec =
            |writes: Vec<String>, reads: Vec<String>, snap: Option<Vec<String>>| DispatchRecord {
                file_path: dir.path.join("rt.dispatch"),
                run_id: String::new(),
                attempt_seq: None,
                attempt_id: String::new(),
                state: DispatchState::Completed,
                task_id: "T001".to_string(),
                agent_id: "w1".to_string(),
                dispatch_plan_version: "1".to_string(),
                dispatch_fingerprint: fp.clone(),
                mode: DispatchMode::SharedDisjointWrites,
                worker_root: "/repo".to_string(),
                base_sha: good_sha.clone(),
                write_paths: writes,
                read_paths: reads,
                read_snapshot: snap,
                stage: String::new(),
                recorded_at_utc: "2026-01-01T00:00:00Z".to_string(),
                exited_at_utc: "2026-01-01T00:00:01Z".to_string(),
            };

        let prefixes = [
            "",
            "docs/",
            "src/pages/",
            "~/",
            "/",
            "../",
            ".git/",
            ".b3/ship/",
        ];
        let stems = [
            "v1..2",
            "lang=en",
            "Release - Notes",
            "[id]",
            "[bracket]",
            "a;b",
            "a|b",
            "a:b",
            "a*b",
            "a?b",
            "a`b",
            "a, b",
            "a//b",
            "a\\b",
            "..",
            ".",
            "none",
            "[]",
            ".env",
        ];
        let exts = ["", ".md", ".tsx", ".rs"];
        let mut candidates = Vec::new();
        for prefix in prefixes {
            for stem in stems {
                for ext in exts {
                    candidates.push(format!("{prefix}{stem}{ext}"));
                }
            }
        }
        candidates.extend([
            "docs/a\nb.md".to_string(),
            "docs/a\rb.md".to_string(),
            "docs/a\0b.md".to_string(),
            " docs/ok.md".to_string(),
            "docs/ok.md ".to_string(),
            "src/./a.rs".to_string(),
            "docs/v1..2.md".to_string(),
            "docs/lang=en.md".to_string(),
        ]);

        let mut admitted_count = 0usize;
        let mut rejected_count = 0usize;
        let rt_file = dir.path.join("rt.dispatch");
        for (idx, p) in candidates.iter().enumerate() {
            let admit_w = validate_dispatch_paths_csv(p, "DISPATCH_FAIL", false);
            let admit_r = validate_dispatch_paths_csv(p, "DISPATCH_FAIL", true);
            match (admit_w, admit_r) {
                (Ok(ws), Ok(rs)) => {
                    admitted_count += 1;
                    assert_eq!(ws, rs, "write/read admission mismatch for {p:?}");
                    if !p.contains(',') {
                        assert_eq!(ws.len(), 1, "unexpected split for {p:?}: {ws:?}");
                    } else {
                        assert!(!ws.is_empty(), "empty split for {p:?}");
                        assert!(
                            !is_safe_dispatch_csv_path(p),
                            "comma path must fail CSV predicate: {p:?}"
                        );
                        let direct_rec = mk_rec(vec![p.clone()], Vec::new(), None);
                        assert!(
                            serialize_dispatch_record(&direct_rec).is_err(),
                            "serialize must reject literal comma CSV path {p:?}"
                        );
                    }
                    for item in &ws {
                        assert!(
                            is_safe_dispatch_csv_path(item),
                            "admitted path failed predicate: {p:?} -> {item:?}"
                        );
                    }
                    let rec = mk_rec(ws.clone(), rs.clone(), Some(rs.clone()));
                    let serialized = serialize_dispatch_record(&rec)
                        .unwrap_or_else(|e| panic!("serialize failed for {p:?}: {}", e.message));
                    fs::write(&rt_file, serialized).unwrap();
                    let reloaded = parse_dispatch_file(&rt_file)
                        .unwrap_or_else(|e| panic!("reload failed for {p:?}: {}", e.message));
                    assert_eq!(
                        reloaded.write_paths, ws,
                        "write round-trip mismatch {idx}: {p:?}"
                    );
                    assert_eq!(
                        reloaded.read_paths, rs,
                        "read round-trip mismatch {idx}: {p:?}"
                    );
                    assert_eq!(
                        reloaded.read_snapshot,
                        Some(rs),
                        "snapshot round-trip mismatch {idx}: {p:?}"
                    );

                    // Paired with an ordinary path.
                    let paired = format!("src/ok.rs,{p}");
                    let is_bracket_wrapped = p.starts_with('[') && p.ends_with(']');
                    if is_bracket_wrapped && ws.len() == 1 && ws[0] != p.trim() {
                        assert!(
                            validate_dispatch_paths_csv(&paired, "DISPATCH_FAIL", false).is_err(),
                            "bracket-wrapped token {p:?} must be rejected when paired"
                        );
                    } else {
                        let pw =
                            validate_dispatch_paths_csv(&paired, "DISPATCH_FAIL", false).unwrap();
                        let pr =
                            validate_dispatch_paths_csv(&paired, "DISPATCH_FAIL", true).unwrap();
                        let prec = mk_rec(pw.clone(), pr.clone(), Some(pr.clone()));
                        let pser = serialize_dispatch_record(&prec).unwrap();
                        fs::write(&rt_file, pser).unwrap();
                        let pre = parse_dispatch_file(&rt_file).unwrap();
                        assert_eq!(pre.write_paths, pw);
                        assert_eq!(pre.read_paths, pr);
                        assert_eq!(pre.read_snapshot, Some(pr));
                    }
                }
                (Err(_), Err(_)) => {
                    rejected_count += 1;
                    let direct_rec = mk_rec(vec![p.clone()], Vec::new(), None);
                    assert!(
                        serialize_dispatch_record(&direct_rec).is_err(),
                        "serialize must reject unadmitted path {p:?}"
                    );
                }
                (Err(_), Ok(rs)) => {
                    assert!(
                        rs.is_empty(),
                        "read admission accepted non-empty rejected write path {p:?}: {rs:?}"
                    );
                    rejected_count += 1;
                }
                (Ok(ws), Err(_)) => {
                    panic!("write admitted {ws:?} while read rejected {p:?}");
                }
            }
        }
        assert!(admitted_count > 10 && rejected_count > 50);

        for bad_csv in [
            "[[.env,a]]",
            "[[src/a.rs,src/b.rs]]",
            "[[,]]",
            "[[none,a]]",
            "[none]",
            "src/.. /foo.rs",
            "src/.../foo.rs",
        ] {
            assert!(
                validate_dispatch_paths_csv(bad_csv, "DISPATCH_FAIL", false).is_err(),
                "validate_dispatch_paths_csv must reject {bad_csv:?}"
            );
        }
        for bad_direct in [
            " docs/ok.md",
            "docs/ok.md ",
            ".env/",
            "keys/id_rsa/",
            "src/.. /foo.rs",
            "src/.../foo.rs",
        ] {
            let direct_rec = mk_rec(vec![bad_direct.to_string()], Vec::new(), None);
            assert!(
                serialize_dispatch_record(&direct_rec).is_err(),
                "serialize_dispatch_record must reject {bad_direct:?}"
            );
        }
        let joined_bracket_rec = mk_rec(
            vec!["[src/a.rs".to_string(), "src/b.rs]".to_string()],
            Vec::new(),
            None,
        );
        assert!(
            serialize_dispatch_record(&joined_bracket_rec).is_err(),
            "serialize_dispatch_record must reject split-bracket CSV"
        );
        let raw_bracket = format!(
            "schema=b3-dispatch-v1\nstate=exited\ntask_id=T001\nagent_id=w1\n\
             dispatch_plan_version=1\ndispatch_fingerprint={fp}\n\
             mode=SHARED_DISJOINT_WRITES\nworker_root=/repo\nbase_sha={good_sha}\n\
             write_paths=[src/a.rs,src/b.rs]\nread_paths=none\n\
             recorded_at_utc=2026-01-01T00:00:00Z\nexit_outcome=completed\n\
             exited_at_utc=2026-01-01T00:00:01Z\n"
        );
        fs::write(&rt_file, raw_bracket).unwrap();
        assert!(
            parse_dispatch_file(&rt_file).is_err(),
            "parse_dispatch_file must reject bracket-wrapped CSV"
        );
        for valid in ["docs/v1..2.md", "docs/lang=en.md", "src/pages/[id].tsx"] {
            let rev_paired = format!("{valid},src/ok.rs");
            let pw = validate_dispatch_paths_csv(&rev_paired, "DISPATCH_FAIL", false).unwrap();
            let rec = mk_rec(pw.clone(), pw.clone(), Some(pw.clone()));
            fs::write(&rt_file, serialize_dispatch_record(&rec).unwrap()).unwrap();
            let pre = parse_dispatch_file(&rt_file).unwrap();
            assert_eq!(pre.write_paths, pw);
        }

        let good_snap = vec![
            "docs/a, b.md".to_string(),
            "docs/v1..2.md".to_string(),
            "docs/lang=en.md".to_string(),
        ];
        let good_rec = mk_rec(
            vec!["src/ok.rs".to_string()],
            Vec::new(),
            Some(good_snap.clone()),
        );
        let ser = serialize_dispatch_record(&good_rec).unwrap();
        fs::write(&rt_file, ser).unwrap();
        let reloaded = parse_dispatch_file(&rt_file).unwrap();
        assert_eq!(reloaded.read_snapshot, Some(good_snap));

        for bad in [
            ".env",
            ".env/",
            "keys/id_rsa/",
            ".git/config",
            "../escape",
            "src/.. /foo.rs",
            "src/.../foo.rs",
            "docs/a;b.md",
            "src\\a.rs",
            "docs/a|b.md",
            "~secret/a.md",
            "src//a.rs",
            "docs/`a`.md",
        ] {
            let bad_rec = mk_rec(
                vec!["src/ok.rs".to_string()],
                Vec::new(),
                Some(vec![bad.to_string()]),
            );
            assert!(
                serialize_dispatch_record(&bad_rec).is_err(),
                "serialize_dispatch_record must reject bad read_snapshot item {bad:?}"
            );
            let raw = format!(
                "schema=b3-dispatch-v1\nstate=exited\ntask_id=T001\nagent_id=w1\n\
                 dispatch_plan_version=1\ndispatch_fingerprint={fp}\n\
                 mode=SHARED_DISJOINT_WRITES\nworker_root=/repo\nbase_sha={good_sha}\n\
                 write_paths=src/ok.rs\nread_paths=none\n\
                 read_snapshot=[\"{}\"]\n\
                 recorded_at_utc=2026-01-01T00:00:00Z\nexit_outcome=completed\n\
                 exited_at_utc=2026-01-01T00:00:01Z\n",
                bad.replace('\\', "\\\\")
            );
            fs::write(&rt_file, raw).unwrap();
            assert!(
                parse_dispatch_file(&rt_file).is_err(),
                "parse_dispatch_file must reject bad read_snapshot item {bad:?}"
            );
        }
    }
}
