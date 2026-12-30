//! Quiescent run custody. Archives and restored copies are deliberately non-authoritative.
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use super::acquire_repo_and_ns_locks;
use crate::error::{fail, B3Error};
use crate::fs::{
    find_reparse_in_path_hierarchy, is_hex64_lower, is_reparse_or_symlink_meta,
    normalize_repo_root, sha256_bytes_hex, sha256_file_hex, test_safe_repo_path_segments,
};
use crate::git::assert_valid_git_rev;
use crate::guard::paths::{
    checked_wt_root, display_clean, is_run_completed_idle, parse_safe_abs_dir,
    read_run_schema_mode, resolve_repo_name_and_common_key_for_wt, resolve_repo_state_root_for_wt,
    valid_run_id, RunSchemaMode,
};

const PREFIX: &str = "STATE_BACKUP_FAIL";
const MANIFEST: &str = "manifest.txt";
const PAYLOAD: &str = "payload";
type Inventory = BTreeMap<String, String>;

fn err(detail: impl std::fmt::Display) -> B3Error {
    fail(format!("{PREFIX}: {detail}"), 1)
}
fn io<T>(r: std::io::Result<T>) -> Result<T, B3Error> {
    r.map_err(err)
}
fn private_dir(p: &Path) -> Result<(), B3Error> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    io(builder.create(p))
}
fn private_file(p: &Path) -> Result<fs::File, B3Error> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    io(options.open(p))
}
fn write_manifest(p: &Path, raw: &str) -> Result<(), B3Error> {
    use std::io::Write;
    let mut file = private_file(p)?;
    io(file.write_all(raw.as_bytes()))?;
    io(file.sync_all())
}
fn absent(p: &Path) -> Result<(), B3Error> {
    match fs::symlink_metadata(p) {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        _ => Err(err(format!(
            "destination already exists or is unreadable: {}",
            p.display()
        ))),
    }
}
fn checked_dir(p: &Path) -> Result<(), B3Error> {
    let m = io(fs::symlink_metadata(p))?;
    if is_reparse_or_symlink_meta(&m) || !m.is_dir() || find_reparse_in_path_hierarchy(p).is_some()
    {
        return Err(err("unsafe directory"));
    }
    Ok(())
}
fn checked_file(p: &Path) -> Result<(), B3Error> {
    let m = io(fs::symlink_metadata(p))?;
    if is_reparse_or_symlink_meta(&m) || !m.is_file() {
        return Err(err("unsafe file"));
    }
    Ok(())
}
fn overlaps(a: &Path, b: &Path) -> bool {
    let mut a = display_clean(a).replace('\\', "/");
    let mut b = display_clean(b).replace('\\', "/");
    if cfg!(any(windows, target_os = "macos")) {
        a = a.to_lowercase();
        b = b.to_lowercase();
    }
    a == b || a.starts_with(&format!("{b}/")) || b.starts_with(&format!("{a}/"))
}
fn external_dir(
    raw: &str,
    repo: &Path,
    state: &Path,
    protected: &[PathBuf],
) -> Result<PathBuf, B3Error> {
    let p = parse_safe_abs_dir(raw, "archive/quarantine directory")?;
    if p.file_name()
        .and_then(|s| s.to_str())
        .is_some_and(|n| n.to_ascii_lowercase().ends_with(".partial"))
    {
        return Err(err("partial staging is not an archive"));
    }
    let parent = p
        .parent()
        .ok_or_else(|| err("destination needs a parent"))?;
    checked_dir(parent)?;
    // Canonicalize the existing parent to avoid aliasing the authority root.
    let path = PathBuf::from(display_clean(&io(fs::canonicalize(parent))?))
        .join(p.file_name().ok_or_else(|| err("missing name"))?);
    let state_parent = state.parent().ok_or_else(|| err("invalid state root"))?;
    if overlaps(&path, &io(fs::canonicalize(repo))?)
        || overlaps(&path, state_parent)
        || protected.iter().any(|p| overlaps(&path, p))
    {
        return Err(err(
            "archive/quarantine must be outside repository and native state",
        ));
    }
    Ok(path)
}
fn inventory(root: &Path) -> Result<Inventory, B3Error> {
    fn visit(
        root: &Path,
        dir: &Path,
        out: &mut Inventory,
        names: &mut HashSet<String>,
        depth: usize,
    ) -> Result<(), B3Error> {
        if depth > 32 || out.len() > 100_000 {
            return Err(err("backup exceeds inventory bound"));
        }
        checked_dir(dir)?;
        for e in io(fs::read_dir(dir))? {
            let p = io(e)?.path();
            let rel = p
                .strip_prefix(root)
                .map_err(err)?
                .to_str()
                .ok_or_else(|| err("non UTF-8 path"))?
                .replace('\\', "/");
            let leaf = p
                .file_name()
                .and_then(|s| s.to_str())
                .ok_or_else(|| err("invalid filename"))?;
            let low = leaf.to_ascii_lowercase();
            if !test_safe_repo_path_segments(&rel, true)
                || !names.insert(rel.to_lowercase())
                || low.ends_with(".lock")
                || low.contains(".tmp.")
                || low.ends_with(".partial")
                || crate::guard::verify::is_verification_claim_filename(leaf)
            {
                return Err(err(format!(
                    "unsafe, ambiguous or active state entry: {rel}"
                )));
            }
            let m = io(fs::symlink_metadata(&p))?;
            if is_reparse_or_symlink_meta(&m) {
                return Err(err("link/reparse state entry"));
            }
            if m.is_dir() {
                out.insert(rel, "D".into());
                visit(root, &p, out, names, depth + 1)?;
            } else if m.is_file() {
                out.insert(rel, format!("F\t{}\t{}", m.len(), sha256_file_hex(&p)?));
            } else {
                return Err(err("unsupported state entry"));
            }
        }
        Ok(())
    }
    let mut out = BTreeMap::new();
    visit(root, root, &mut out, &mut HashSet::new(), 0)?;
    Ok(out)
}
fn manifest(header: &str, inv: &Inventory) -> String {
    let mut result = header.to_string();
    for (p, v) in inv {
        result.push_str(&format!("{v}\t{p}\n"));
    }
    result
}
fn copy_tree(src: &Path, dst: &Path, inv: &Inventory) -> Result<(), B3Error> {
    private_dir(dst)?;
    for (path, value) in inv {
        let s = src.join(path);
        let d = dst.join(path);
        if value == "D" {
            checked_dir(&s)?;
            private_dir(&d)?;
        } else {
            checked_file(&s)?;
            let mut input = io(fs::File::open(s))?;
            let mut output = private_file(&d)?;
            io(std::io::copy(&mut input, &mut output))?;
            io(output.sync_all())?;
        }
    }
    if inventory(dst)? != *inv {
        return Err(err("copy does not match inventory"));
    }
    Ok(())
}
fn publish_paths(dst: &Path) -> Result<PathBuf, B3Error> {
    absent(dst)?;
    let mut name = dst
        .file_name()
        .ok_or_else(|| err("invalid destination"))?
        .to_os_string();
    name.push(".partial");
    let stage = dst.with_file_name(name);
    absent(&stage)?;
    Ok(stage)
}
fn publish(stage: &Path, dest: &Path) -> Result<(), B3Error> {
    // create_dir reserves a previously absent destination even on platforms where
    // renaming a directory can overwrite an existing empty directory. Manifest
    // is the commit marker, published last. Interrupted output cannot verify.
    private_dir(dest)?;
    io(fs::rename(stage.join(PAYLOAD), dest.join(PAYLOAD)))?;
    io(fs::rename(stage.join(MANIFEST), dest.join(MANIFEST)))?;
    io(fs::remove_dir(stage))?;
    Ok(())
}
fn verify_archive(
    archive: &Path,
    header_prefix: &str,
    pin: &str,
) -> Result<(String, Inventory), B3Error> {
    checked_dir(archive)?;
    let entries = io(fs::read_dir(archive))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(err)?;
    if entries.len() != 2 {
        return Err(err("unexpected archive entries"));
    }
    checked_file(&archive.join(MANIFEST))?;
    let raw_bytes = io(fs::read(archive.join(MANIFEST)))?;
    if !is_hex64_lower(pin) || sha256_bytes_hex(&raw_bytes) != pin {
        return Err(err(
            "manifest digest mismatch; supply independently retained digest",
        ));
    }
    let raw = String::from_utf8(raw_bytes).map_err(err)?;
    let rest = raw
        .strip_prefix(header_prefix)
        .ok_or_else(|| err("archive identity mismatch"))?;
    let head_line = rest
        .lines()
        .next()
        .ok_or_else(|| err("missing recorded HEAD"))?;
    let head = head_line
        .strip_prefix("capture_head=")
        .ok_or_else(|| err("invalid recorded HEAD"))?;
    if !crate::git::is_hex40(head) {
        return Err(err("invalid recorded HEAD"));
    }
    let header = format!("{header_prefix}capture_head={head}\n");
    let inv = inventory(&archive.join(PAYLOAD))?;
    if raw != manifest(&header, &inv) {
        return Err(err("archive payload mismatch"));
    }
    if read_run_schema_mode(&archive.join(PAYLOAD))? != RunSchemaMode::AttemptAwareV2 {
        return Err(err("missing attempt-aware schema"));
    }
    Ok((raw, inv))
}
#[allow(clippy::too_many_arguments)]
pub fn run(
    repo_root: &str,
    namespace: &str,
    run_id: &str,
    action: &str,
    archive_dir: &str,
    manifest_sha256: &str,
    quarantine_dir: &str,
    private_parent_confirmed: bool,
) -> Result<String, B3Error> {
    if !matches!(namespace, "ship" | "research-ship")
        || !valid_run_id(run_id)
        || !matches!(action, "snapshot" | "verify" | "restore-quarantine")
    {
        return Err(err("invalid namespace/run/action"));
    }
    if action != "verify" {
        crate::guard::paths::ensure_parent_mutation_allowed(PREFIX)?;
        if cfg!(windows) && !private_parent_confirmed {
            return Err(err("Windows writes require --private-parent-confirmed and a private ACL-inheriting parent"));
        }
    }
    let repo = checked_wt_root(&normalize_repo_root(repo_root)?)?;
    let state = resolve_repo_state_root_for_wt(&repo)?;
    let (_, key) = resolve_repo_name_and_common_key_for_wt(&repo)?;
    let ns = state.join(namespace);
    let source = ns.join("runs").join(run_id);
    let common = crate::git::resolve_verified_git_common_dir_pure_fs(&repo)
        .ok_or_else(|| err("cannot establish Git common directory"))?;
    let primary = common
        .parent()
        .filter(|_| common.file_name().is_some_and(|s| s == ".git"))
        .ok_or_else(|| err("unsupported primary worktree layout"))?;
    let mut protected = vec![common.clone(), primary.to_path_buf()];
    for linked in crate::guard::worktree::list_registered_linked_worktree_roots(&repo)? {
        protected.push(PathBuf::from(linked));
    }
    let archive = external_dir(archive_dir, &repo, &state, &protected)?;
    let header_prefix = format!(
        "schema=b3-state-backup-v1\nrepo_key_sha256={}\nrun_path_sha256={}\nnamespace={namespace}\nrun_id={run_id}\n",
        sha256_bytes_hex(key.as_bytes()), sha256_bytes_hex(display_clean(&source).as_bytes())
    );
    if action == "snapshot" {
        checked_dir(&source)?;
        let (_repo_lock, _ns_lock) = acquire_repo_and_ns_locks(&ns, PREFIX)?;
        if read_run_schema_mode(&source)? != RunSchemaMode::AttemptAwareV2
            || !is_run_completed_idle(&source)
        {
            return Err(err("only genuine terminal idle v2 runs can be archived"));
        }
        let head = assert_valid_git_rev(&repo, "HEAD", "commit", PREFIX, "HEAD")?;
        let inv = inventory(&source)?;
        let stage = publish_paths(&archive)?;
        private_dir(&stage)?;
        copy_tree(&source, &stage.join(PAYLOAD), &inv)?;
        let raw = manifest(&format!("{header_prefix}capture_head={head}\n"), &inv);
        write_manifest(&stage.join(MANIFEST), &raw)?;
        // A second complete scan detects drift from non-namespace artifact writers.
        if inventory(&source)? != inv
            || !is_run_completed_idle(&source)
            || assert_valid_git_rev(&repo, "HEAD", "commit", PREFIX, "HEAD")? != head
        {
            return Err(err(
                "state or HEAD changed during capture; partial archive retained",
            ));
        }
        verify_archive(&stage, &header_prefix, &sha256_bytes_hex(raw.as_bytes()))?;
        publish(&stage, &archive)?;
        return Ok(format!(
            "STATE_BACKUP_OK: manifest_sha256={} files_and_dirs={} authority=NONE\n",
            sha256_bytes_hex(raw.as_bytes()),
            inv.len()
        ));
    }
    let (raw, inv) = verify_archive(&archive, &header_prefix, manifest_sha256)?;
    if action == "verify" {
        return Ok("STATE_BACKUP_VALID: authority=NONE\n".into());
    }
    let quarantine = external_dir(quarantine_dir, &repo, &state, &protected)?;
    if overlaps(&quarantine, &archive) {
        return Err(err("quarantine must not overlap source archive"));
    }
    let stage = publish_paths(&quarantine)?;
    private_dir(&stage)?;
    copy_tree(&archive.join(PAYLOAD), &stage.join(PAYLOAD), &inv)?;
    write_manifest(&stage.join(MANIFEST), &raw)?;
    verify_archive(&archive, &header_prefix, manifest_sha256)?;
    verify_archive(&stage, &header_prefix, manifest_sha256)?;

    publish(&stage, &quarantine)?;
    Ok("STATE_BACKUP_QUARANTINED: authority=NONE activation=REFUSED\n".into())
}
