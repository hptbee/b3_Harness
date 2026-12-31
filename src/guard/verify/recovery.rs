//! Windows-only recovery of an interrupted inline Parent before any writer is admitted.
//! The marker reserves the complete cohort even while acquisition/recovery is partial.
//! An ordinary process exit is not proof of descendant termination after MAY_WRITE.
use super::verification_claim_filename_parts;
use crate::error::{fail, B3Error};
use crate::fs::{is_hex64_lower, is_valid_task_id, sha256_bytes_hex};
use std::path::Path;

pub(super) struct Cohort<'a> {
    pub(super) root: &'a str,
    run: &'a str,
    #[cfg(windows)]
    owner: &'a str,
    #[cfg(windows)]
    branch: &'a str,
    receipt: &'a str,
    log: &'a str,
    pub(super) receipt_path: &'a str,
    pub(super) log_path: &'a str,
    #[cfg(windows)]
    task: &'a str,
    token: &'a str,
}

impl<'a> Cohort<'a> {
    pub(super) fn parse(token: &'a str) -> Option<Self> {
        let mut lines = token.lines();
        if lines.next()? != "b3-verify-cohort-v3" || token.contains('\r') {
            return None;
        }
        let root = lines.next()?.strip_prefix("root=")?;
        let run = lines.next()?.strip_prefix("run=")?;
        let owner = lines.next()?.strip_prefix("owner=")?;
        let branch = lines.next()?.strip_prefix("branch=")?;
        let receipt = lines.next()?.strip_prefix("receipt=")?;
        let log = lines.next()?.strip_prefix("log=")?;
        let receipt_path = lines.next()?.strip_prefix("receipt_path=")?;
        let log_path = lines.next()?.strip_prefix("log_path=")?;
        let task = lines.next()?.strip_prefix("task=")?;
        let request = lines.next()?.strip_prefix("request=")?;
        let nonce = lines.next()?.strip_prefix("nonce=")?;
        let (nanos, tail) = nonce.split_once(':')?;
        let (pid, seq) = tail.split_once('.')?;
        if lines.next().is_some()
            || !crate::guard::paths::is_safe_abs_worker_root(root)
            || ![run, owner, branch, receipt, log, request]
                .into_iter()
                .all(is_hex64_lower)
            || receipt == log
            || sha256_bytes_hex(receipt_path.to_lowercase().as_bytes()) != receipt
            || sha256_bytes_hex(log_path.to_lowercase().as_bytes()) != log
            || ![receipt_path, log_path]
                .into_iter()
                .all(|p| Path::new(p).is_absolute() && !p.chars().any(char::is_control))
            || !is_valid_task_id(task)
            || nanos.parse::<u128>().is_err()
            || pid.parse::<u32>().is_err()
            || seq.parse::<u64>().is_err()
        {
            return None;
        }
        Some(Self {
            root,
            run,
            #[cfg(windows)]
            owner,
            #[cfg(windows)]
            branch,
            receipt,
            log,
            receipt_path,
            log_path,
            #[cfg(windows)]
            task,
            token,
        })
    }

    fn generation(&self) -> String {
        sha256_bytes_hex(self.token.as_bytes())
    }

    pub(super) fn valid_name(&self, name: &str) -> bool {
        match verification_claim_filename_parts(name) {
            Some(("execution", key, None)) => key == self.generation(),
            Some(("destination", key, None)) => key == self.receipt || key == self.log,
            _ => false,
        }
    }

    #[cfg(windows)]
    fn marker_name(&self) -> String {
        format!(".verify-active-{}.lock", self.generation())
    }

    pub(super) fn logical_keys(&self, run: &Path) -> Option<(String, String)> {
        (self.run == run_key(run)).then(|| (self.receipt.to_owned(), self.log.to_owned()))
    }
}

#[cfg(windows)]
fn marker_reserves(run: &Path, key: &str) -> Result<bool, B3Error> {
    Ok(super::read_verification_claims(run)?
        .iter()
        .any(|(_, _, _, keys)| keys.as_ref().is_some_and(|(r, l)| r == key || l == key)))
}
fn run_key(run: &Path) -> String {
    let identity = crate::guard::paths::canonical_display_path(run)
        .replace('\\', "/")
        .to_lowercase();
    sha256_bytes_hex(identity.as_bytes())
}

#[cfg(windows)]
mod windows {
    use super::super::{active_verification_claims, is_safe_existing_nonlink_dir};
    use super::*;
    use crate::fs::{
        has_reparse_in_path_steps, is_reparse_or_symlink_meta, read_small_nonlink_file,
    };
    use crate::guard::paths::{self, ArtifactPurpose, VerifyWriteLease};
    use std::fs::{self, File, OpenOptions};
    use std::io::{ErrorKind, Read, Write};
    use std::os::windows::fs::OpenOptionsExt;
    use std::path::PathBuf;

    fn err(reason: &str) -> B3Error {
        fail(format!("VERIFY_RECOVERY_FAIL: {reason}"), 2)
    }

    fn safe_path(run: &Path, path: &Path) -> Result<(), B3Error> {
        if !is_safe_existing_nonlink_dir(run) || has_reparse_in_path_steps(run, path) {
            return Err(err("unsafe generation path"));
        }
        Ok(())
    }

    fn destination_name(key: &str) -> String {
        format!(".verify-dest-{key}.lock")
    }

    fn sidecar(run: &Path, kind: &str, generation: &str) -> PathBuf {
        run.join(format!(".verify-cohort-{generation}.{kind}"))
    }

    fn private_create(run: &Path, path: &Path, bytes: &str) -> Result<(), B3Error> {
        safe_path(run, path)?;
        if present(path)?.is_some() {
            return Err(err("generation record already exists"));
        }
        // Staging is native-owned but not an active claim filename. A process
        // interrupted before atomic publication cannot expose a torn token.
        let tmp = run.join(format!(
            ".verify-cohort-staging-{}",
            crate::fs::next_tmp_suffix()
        ));
        safe_path(run, &tmp)?;
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
            .map_err(|e| err(&format!("cannot create generation record: {e}")))?;
        f.write_all(bytes.as_bytes())
            .and_then(|_| f.sync_all())
            .map_err(|e| err(&format!("cannot persist generation record: {e}")))?;
        drop(f);
        if present(path)?.is_some() {
            return Err(err("generation record appeared before publication"));
        }
        crate::fs::commit_atomic_temp_file(&tmp, path)
    }

    // A separate existing, non-inheritable file handle denies all other access
    // (including replacement/deletion) while the owner holds it. Unlike an
    // absent sentinel, opening and validating this exact existing object is
    // affirmative release of the process-owned exclusion.
    fn custody(run: &Path, path: &Path, create: bool) -> Result<File, B3Error> {
        safe_path(run, path)?;
        crate::guard::runs::require_local_state_lock_volume(run)
            .map_err(|e| err(&format!("unsupported custody volume: {e}")))?;
        const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x00200000;
        let f = OpenOptions::new()
            .read(true)
            .write(create)
            .create_new(create)
            .share_mode(0)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)
            .map_err(|e| {
                err(&format!(
                    "custody unavailable (live, missing or ambiguous): {e}"
                ))
            })?;
        let meta = f
            .metadata()
            .map_err(|_| err("cannot inspect custody handle"))?;
        if !meta.is_file() || is_reparse_or_symlink_meta(&meta) {
            return Err(err("unsafe custody handle"));
        }
        Ok(f)
    }

    fn durable_atomic_write(path: &Path, text: &str) -> Result<(), B3Error> {
        let run = path
            .parent()
            .ok_or_else(|| err("missing transaction parent"))?;
        safe_path(run, path)?;
        let tmp = run.join(format!(
            ".verify-cohort-staging-{}",
            crate::fs::next_tmp_suffix()
        ));
        safe_path(run, &tmp)?;
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
            .map_err(|e| err(&format!("cannot stage transaction: {e}")))?;
        f.write_all(text.as_bytes())
            .and_then(|_| f.sync_all())
            .map_err(|e| err(&format!("cannot persist transaction: {e}")))?;
        drop(f);
        crate::fs::commit_atomic_temp_file(&tmp, path)
    }

    fn present(path: &Path) -> Result<Option<String>, B3Error> {
        match fs::symlink_metadata(path) {
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Ok(m) if m.is_file() && !is_reparse_or_symlink_meta(&m) => {
                read_small_nonlink_file(path)
                    .map(Some)
                    .ok_or_else(|| err("invalid or unreadable generation record"))
            }
            _ => Err(err("unsafe generation record")),
        }
    }

    fn branch_identity(root: &Path) -> Result<String, B3Error> {
        let no_env: [(&str, &str); 0] = [];
        let git = crate::git::run_git(root, &["symbolic-ref", "-q", "HEAD"], &no_env, None)?;
        let name = std::str::from_utf8(&git.stdout)
            .ok()
            .map(str::trim)
            .filter(|s| s.starts_with("refs/heads/") && !s.chars().any(char::is_control))
            .ok_or_else(|| err("exact symbolic branch required"))?;
        if git.exit_code != 0 {
            return Err(err("cannot verify symbolic branch"));
        }
        Ok(sha256_bytes_hex(name.as_bytes()))
    }

    fn owner_epoch(run: &Path, root: &Path) -> Result<String, B3Error> {
        let ns_dir = run
            .parent()
            .and_then(Path::parent)
            .ok_or_else(|| err("missing namespace"))?;
        let run_id = run
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| err("missing run identity"))?;
        let current = ns_dir
            .join("current")
            .join(paths::worktree_key_for_wt(root));
        if has_reparse_in_path_steps(ns_dir, &current) {
            return Err(err("unsafe owner pointer path"));
        }
        let ptr = paths::read_current_pointer_fields(&current)
            .ok_or_else(|| err("current owner pointer unavailable"))?;
        if ptr.run_id != run_id
            || ptr.generation.is_none()
            || !ptr
                .worktree_root
                .as_ref()
                .is_some_and(|r| paths::pointer_wt_matches(r, root))
        {
            return Err(err("modern exact current owner epoch required"));
        }
        crate::guard::runs::validate_managed_owner_epoch(run, run_id, &ptr.token)?;
        Ok(ptr.token)
    }

    pub(in crate::guard::verify) struct Guard {
        marker: PathBuf,
        receipt: PathBuf,
        log: PathBuf,
        phase: PathBuf,
        token: String,
        _custody: File,
    }

    impl Guard {
        pub(in crate::guard::verify) fn create(
            run: &Path,
            root: &Path,
            receipt: &Path,
            log: &Path,
            task: &str,
            request: &str,
        ) -> Result<Self, B3Error> {
            paths::ensure_parent_mutation_allowed("VERIFY_RECOVERY_FAIL")?;
            let owner = owner_epoch(run, root)?;
            let branch = branch_identity(root)?;
            if !is_hex64_lower(request) {
                return Err(err("invalid invocation digest"));
            }
            let root = root
                .to_str()
                .map(paths::exact_worker_root_path)
                .filter(|r| paths::is_safe_abs_worker_root(r))
                .ok_or_else(|| err("invalid worktree identity"))?;
            let receipt_path = paths::canonical_display_path(receipt).replace('\\', "/");
            let log_path = paths::canonical_display_path(log).replace('\\', "/");
            let receipt_key = sha256_bytes_hex(receipt_path.to_lowercase().as_bytes());
            let log_key = sha256_bytes_hex(log_path.to_lowercase().as_bytes());
            if !is_valid_task_id(task) || receipt_key == log_key {
                return Err(err("distinct receipt/log and canonical task id required"));
            }
            for key in [&receipt_key, &log_key] {
                let base = format!(".verify-dest-{key}");
                if marker_reserves(run, key)?
                    || active_verification_claims(run)?.iter().any(|(name, _)| {
                        name == &format!("{base}.lock") || name.starts_with(&format!("{base}-"))
                    })
                {
                    return Err(fail("VERIFY_RUNNING: artifact destination reserved", 2));
                }
            }
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_err(|_| err("clock unavailable"))?
                .as_nanos();
            let token = format!(
                "b3-verify-cohort-v3\nroot={root}\nrun={}\nowner={owner}\nbranch={branch}\nreceipt={receipt_key}\nlog={log_key}\nreceipt_path={receipt_path}\nlog_path={log_path}\ntask={task}\nrequest={}\nnonce={nanos}:{}",
                run_key(run), request, crate::fs::next_tmp_suffix()
            );
            let c = Cohort::parse(&token).ok_or_else(|| err("invalid generated cohort"))?;
            if token.len() > 3900 {
                return Err(err("oversized cohort"));
            }
            let generation = c.generation();
            let marker = run.join(c.marker_name());
            let phase = sidecar(run, "phase", &generation);
            let custody_path = sidecar(run, "custody", &generation);
            let mut lease = custody(run, &custody_path, true)?;
            lease
                .write_all(token.as_bytes())
                .and_then(|_| lease.sync_all())
                .map_err(|_| err("cannot persist custody identity"))?;
            private_create(run, &phase, &format!("PRELAUNCH:{generation}"))?;
            // The V3 marker is visible to both new and old claim scanners
            // before any individual destination is reserved. Old binaries
            // reject the unknown token rather than entering partial cohorts.
            private_create(run, &marker, &token)?;
            Ok(Self {
                marker,
                receipt: run.join(destination_name(&receipt_key)),
                log: run.join(destination_name(&log_key)),
                phase,
                token,
                _custody: lease,
            })
        }

        pub(in crate::guard::verify) fn acquire_members(
            &self,
            run: &Path,
        ) -> Result<
            (
                super::super::VerifyExecutionClaim,
                super::super::VerifyExecutionClaim,
            ),
            B3Error,
        > {
            let create = |path: &Path| {
                private_create(run, path, &self.token)?;
                Ok(super::super::VerifyExecutionClaim {
                    path: path.to_path_buf(),
                    token: self.token.clone(),
                })
            };
            let receipt = create(&self.receipt)?;
            let log = create(&self.log)?;
            Ok((receipt, log))
        }

        pub(in crate::guard::verify) fn arm(&self) -> Result<(), B3Error> {
            if !self.cohort_current()? {
                return Err(err("original cohort changed before arm"));
            }
            let generation = sha256_bytes_hex(self.token.as_bytes());
            if present(&self.phase)?.as_deref() != Some(&format!("PRELAUNCH:{generation}")) {
                return Err(err("prelaunch phase missing or changed"));
            }
            // This transition is irreversible and persisted BEFORE any
            // managed artifact mutation or external command invocation.
            durable_atomic_write(&self.phase, &format!("MAY_WRITE:{generation}"))
        }
        fn cohort_current(&self) -> Result<bool, B3Error> {
            let c = Cohort::parse(&self.token).ok_or_else(|| err("invalid original cohort"))?;
            let run = self
                .marker
                .parent()
                .ok_or_else(|| err("missing run identity"))?;
            if owner_epoch(run, Path::new(c.root))? != c.owner
                || branch_identity(Path::new(c.root))? != c.branch
            {
                return Ok(false);
            }
            for path in [&self.marker, &self.receipt, &self.log] {
                if present(path)?.as_deref() != Some(&self.token) {
                    return Ok(false);
                }
            }
            Ok(true)
        }

        pub(in crate::guard::verify) fn validate_armed(&self) -> Result<(), B3Error> {
            let generation = sha256_bytes_hex(self.token.as_bytes());
            if !self.cohort_current()?
                || present(&self.phase)?.as_deref() != Some(&format!("MAY_WRITE:{generation}"))
            {
                return Err(err(
                    "exact verification reservation set changed or is unavailable",
                ));
            }
            Ok(())
        }
    }

    impl Drop for Guard {
        fn drop(&mut self) {
            // The caller declares this guard before its member claim guards,
            // so the original custody stays held through all member cleanup.
            // Never clear the logical blocker if any member remains.
            if matches!(present(&self.receipt), Ok(None))
                && matches!(present(&self.log), Ok(None))
                && matches!(present(&self.marker), Ok(Some(ref s)) if s == &self.token)
            {
                let _ = fs::remove_file(&self.marker);
            }
        }
    }

    fn member_state(path: &Path, token: &str) -> Result<bool, B3Error> {
        match present(path)? {
            Some(s) if s == token => Ok(true),
            Some(_) => Err(err("claim member changed")),
            None => Ok(false),
        }
    }

    // Record both initial member-presence bits alongside exact common bytes.
    // The audit is published before either member is removed.
    fn audit_content(token: &str, receipt: bool, log: bool) -> String {
        format!("b3-prelaunch-recovery-v1\nreceipt_present={receipt}\nlog_present={log}\n{token}")
    }

    fn audit_token(audit: &str) -> Option<(&str, bool, bool)> {
        let mut lines = audit.splitn(4, '\n');
        if lines.next()? != "b3-prelaunch-recovery-v1" {
            return None;
        }
        let receipt = lines
            .next()?
            .strip_prefix("receipt_present=")?
            .parse::<bool>()
            .ok()?;
        let log = lines
            .next()?
            .strip_prefix("log_present=")?
            .parse::<bool>()
            .ok()?;
        Some((lines.next()?, receipt, log))
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn recover(
        repo: &Path,
        namespace: &str,
        run_id: &str,
        receipt_arg: &str,
        log_arg: &str,
        generation: &str,
        preview: bool,
    ) -> Result<(String, i32), B3Error> {
        paths::ensure_parent_mutation_allowed("VERIFY_RECOVERY_FAIL")?;
        if !is_hex64_lower(generation)
            || !paths::valid_run_id(run_id)
            || !matches!(namespace, "ship" | "research-ship")
            || receipt_arg.trim().is_empty()
            || log_arg.trim().is_empty()
            || std::env::var_os("B3_DISPATCH_ATTEMPT_ID").is_some_and(|s| !s.is_empty())
        {
            return Err(err(
                "explicit generation, namespace, run and both destinations required; Parent only",
            ));
        }
        let root = paths::checked_wt_root(repo)?;
        let (receipt, _) =
            paths::resolve_artifact_path(repo, receipt_arg, ArtifactPurpose::VerifyReceipt)
                .ok_or_else(|| err("invalid receipt destination"))?;
        let (log, _) = paths::resolve_artifact_path(repo, log_arg, ArtifactPurpose::VerifyLog)
            .ok_or_else(|| err("invalid log destination"))?;
        let run = paths::run_dir_for_artifact(repo, &receipt)
            .ok_or_else(|| err("receipt is not run-local"))?;
        if paths::run_dir_for_artifact(repo, &log).as_deref() != Some(&run) {
            return Err(err("destinations belong to different runs"));
        }
        let ns_dir = paths::verify_run_lock_dir(repo, &receipt)?
            .ok_or_else(|| err("missing namespace lock"))?;
        if run.file_name().and_then(|n| n.to_str()) != Some(run_id)
            || ns_dir.file_name().and_then(|n| n.to_str()) != Some(namespace)
        {
            return Err(err("selected run/namespace mismatch"));
        }
        let (_repo_lock, _ns_lock) =
            crate::guard::runs::acquire_repo_and_ns_locks(&ns_dir, "VERIFY_RECOVERY_FAIL")?;
        let marker = run.join(format!(".verify-active-{generation}.lock"));
        let phase = sidecar(&run, "phase", generation);
        let custody_path = sidecar(&run, "custody", generation);
        let audit_path = sidecar(&run, "recovery", generation);
        for path in [&marker, &phase, &custody_path, &audit_path] {
            safe_path(&run, path)?;
        }
        let observed = present(&marker)?;
        let audit = present(&audit_path)?;
        let token = match (&observed, &audit) {
            (Some(s), _) => s.as_str(),
            (None, Some(a)) => {
                audit_token(a)
                    .ok_or_else(|| err("invalid recovery audit"))?
                    .0
            }
            (None, None) => {
                return Err(err("unknown generation; legacy claims are not recoverable"))
            }
        };
        let c = Cohort::parse(token).ok_or_else(|| err("not a recoverable V3 cohort"))?;
        if c.generation() != generation
            || c.run != run_key(&run)
            || Some(c.root) != root.to_str().map(paths::exact_worker_root_path).as_deref()
            || owner_epoch(&run, &root)? != c.owner
            || branch_identity(&root)? != c.branch
        {
            return Err(err("generation/worktree identity mismatch"));
        }
        let dest = |p: &Path| {
            sha256_bytes_hex(
                paths::canonical_display_path(p)
                    .replace('\\', "/")
                    .to_lowercase()
                    .as_bytes(),
            )
        };
        if dest(&receipt) != c.receipt
            || dest(&log) != c.log
            || paths::canonical_display_path(&receipt).replace('\\', "/") != c.receipt_path
            || paths::canonical_display_path(&log).replace('\\', "/") != c.log_path
        {
            return Err(err("exact receipt/log identities do not match cohort"));
        }
        let auth = paths::authorize_verify_write_targets_with_attempt(
            repo,
            &receipt,
            &log,
            Some(c.task),
            None,
            None,
            crate::git::test_repo_case_insensitive(repo),
        )?;
        if !matches!(
            auth.lease,
            VerifyWriteLease::Parent {
                bound_attempt: None,
                ..
            }
        ) || !auth.same_canonical_run
            || auth.run_dir.as_deref() != Some(&run)
        {
            return Err(err("current inline Parent lease required"));
        }
        crate::guard::runs::ensure_worktree_not_reserved_by_active_dispatch(
            ns_dir
                .parent()
                .ok_or_else(|| err("missing repository state root"))?,
            &root,
            Some((namespace, run_id)),
            false,
            false,
            "VERIFY_RECOVERY_FAIL",
        )?;
        // Only an existing exact custody file held by the original writer can
        // grant recovery; never create a missing custody record.
        let lease = custody(&run, &custody_path, false)?;
        let mut actual = String::new();
        (&lease)
            .take(4097)
            .read_to_string(&mut actual)
            .map_err(|_| err("cannot read custody identity"))?;
        if actual != token
            || present(&phase)?.as_deref() != Some(&format!("PRELAUNCH:{generation}"))
        {
            return Err(err(
                "prelaunch custody unproven or external writer may have been admitted",
            ));
        }
        let rp = run.join(destination_name(c.receipt));
        let lp = run.join(destination_name(c.log));
        safe_path(&run, &rp)?;
        safe_path(&run, &lp)?;
        if observed.is_none() {
            // Completed recovery replay must not touch a successor, even at
            // the exact same destination paths.
            if present(&rp)?.as_deref() == Some(token) || present(&lp)?.as_deref() == Some(token) {
                return Err(err("missing marker with original member still present"));
            }
            return Ok((
                format!("VERIFY_RECOVERY_ALREADY_COMPLETE: generation={generation}"),
                0,
            ));
        }
        let r = member_state(&rp, token)?;
        let l = member_state(&lp, token)?;
        if let Some(a) = &audit {
            let (prior, had_r, had_l) =
                audit_token(a).ok_or_else(|| err("invalid recovery audit"))?;
            if prior != token || (r && !had_r) || (l && !had_l) {
                return Err(err("recovery audit/member identity mismatch"));
            }
        }
        if preview {
            return Ok((format!("VERIFY_RECOVERY_PREVIEW_OK: generation={generation}; prelaunch only; receipt={r}; log={l}"), 0));
        }
        if audit.is_none() {
            durable_atomic_write(&audit_path, &audit_content(token, r, l))?;
        }
        // Old binaries cannot enter while marker survives, and new admission
        // checks its logical reservation even if a member has been removed.
        // Under both native mutation locks, no competing recovery can race.
        for path in [&lp, &rp] {
            if member_state(path, token)? {
                fs::remove_file(path)
                    .map_err(|e| err(&format!("cannot release exact member: {e}")))?;
            }
            #[cfg(test)]
            super::super::recovery_test_release_barrier();
        }
        if present(&marker)?.as_deref() != Some(token) {
            return Err(err("marker changed during recovery"));
        }
        fs::remove_file(&marker).map_err(|e| err(&format!("cannot release exact marker: {e}")))?;
        drop(lease);
        Ok((format!("VERIFY_RECOVERY_OK: generation={generation}; previous verification interrupted before writers; fresh execution required"), 0))
    }
}

#[cfg(windows)]
pub(super) use windows::Guard;

#[allow(clippy::too_many_arguments)]
pub(super) fn recover(
    repo: &Path,
    namespace: &str,
    run_id: &str,
    receipt: &str,
    log: &str,
    generation: &str,
    preview: bool,
) -> Result<(String, i32), B3Error> {
    #[cfg(windows)]
    {
        windows::recover(repo, namespace, run_id, receipt, log, generation, preview)
    }
    #[cfg(not(windows))]
    {
        let _ = (repo, namespace, run_id, receipt, log, generation, preview);
        Err(fail(
            "VERIFY_RECOVERY_FAIL: prelaunch recovery requires supported local Windows custody",
            2,
        ))
    }
}
