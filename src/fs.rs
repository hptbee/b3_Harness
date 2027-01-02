use std::collections::BTreeSet;
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Component, Path, PathBuf, Prefix};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::error::{fail, B3Error};

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// Returns a monotonic unique suffix for temporary files created in this process.
pub fn next_tmp_suffix() -> String {
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("{}.{seq}", std::process::id())
}

/// Lexically resolves a path against `base`, collapsing `.` and `..` without
/// traversing symlinks or reparse points.
pub fn resolve_unresolved_path(base: &Path, raw: &str) -> PathBuf {
    resolve_unresolved_path_inner(base, raw.trim())
}

/// Exact variant of `resolve_unresolved_path` preserving leading/trailing spaces
/// for OS-reported Git paths.
pub(crate) fn resolve_unresolved_path_exact(base: &Path, raw: &str) -> PathBuf {
    resolve_unresolved_path_inner(base, raw)
}

fn resolve_unresolved_path_inner(base: &Path, raw: &str) -> PathBuf {
    let candidate = if raw.is_empty() || raw == "." {
        base.to_path_buf()
    } else {
        let normalized = if cfg!(windows) {
            raw.replace('/', "\\")
        } else {
            raw.to_string()
        };
        let p = PathBuf::from(&normalized);
        if p.is_absolute() {
            p
        } else {
            base.join(p)
        }
    };
    lexical_normalize(&candidate)
}

fn lexical_normalize(path: &Path) -> PathBuf {
    let mut prefix_or_root: Option<PathBuf> = None;
    let mut stack: Vec<std::ffi::OsString> = Vec::new();
    let mut has_root = false;

    for comp in path.components() {
        match comp {
            Component::Prefix(p) => {
                prefix_or_root = Some(PathBuf::from(p.as_os_str()));
            }
            Component::RootDir => {
                has_root = true;
            }
            Component::CurDir => {}
            Component::ParentDir => {
                if !stack.is_empty() {
                    stack.pop();
                } else if !has_root && prefix_or_root.is_none() {
                    stack.push("..".into());
                }
            }
            Component::Normal(seg) => {
                stack.push(seg.to_os_string());
            }
        }
    }

    let mut out = prefix_or_root.unwrap_or_default();
    if has_root {
        out.push(std::path::MAIN_SEPARATOR_STR);
    }
    for seg in stack {
        out.push(seg);
    }
    if out.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        out
    }
}

/// Returns `true` if `raw` is a Windows drive-relative path like `C:foo` (drive prefix
/// without a root slash/backslash).
pub(crate) fn is_windows_drive_relative(raw: &str) -> bool {
    let b = raw.as_bytes();
    b.len() >= 2
        && b[0].is_ascii_alphabetic()
        && b[1] == b':'
        && !matches!(b.get(2), Some(b'/' | b'\\'))
}

/// Resolves `--repo-root` relative to the current working directory while preserving
/// exact OS-reported leading/trailing whitespace and Unix backslashes (`#06`).
pub fn normalize_repo_root(raw: &str) -> Result<PathBuf, B3Error> {
    let trimmed = raw.trim();
    if is_windows_drive_relative(trimmed) {
        return Err(fail(
            format!("REPO_ROOT_FAIL: Windows drive-relative path rejected: '{trimmed}'"),
            1,
        ));
    }
    let cwd = std::env::current_dir()
        .map_err(|e| fail(format!("REPO_ROOT_FAIL: unable to get cwd: {e}"), 1))?;
    if trimmed.is_empty() {
        return Ok(resolve_unresolved_path_exact(&cwd, ""));
    }
    Ok(resolve_unresolved_path_exact(&cwd, raw))
}

/// Returns `true` if `path` exists as a symlink or Windows reparse point (junction/symlink).
pub fn is_reparse_or_symlink(path: &Path) -> bool {
    let meta = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == ErrorKind::NotFound => return false,
        Err(_) => return true, // fail closed on unreadable metadata
    };
    is_reparse_or_symlink_meta(&meta)
}

/// On Windows, returns `true` when `path` has a reparse point that is a non-symlink
/// mount point / NTFS Junction (`IO_REPARSE_TAG_MOUNT_POINT = 0xA0000003`).
#[cfg(windows)]
pub fn is_windows_junction(path: &Path) -> bool {
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
    const IO_REPARSE_TAG_MOUNT_POINT: u32 = 0xA000_0003;

    let Ok(meta) = fs::symlink_metadata(path) else {
        return false;
    };
    if (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) == 0 {
        return false;
    }

    #[repr(C)]
    struct Win32FindDataW {
        dw_file_attributes: u32,
        ft_creation_time: [u32; 2],
        ft_last_access_time: [u32; 2],
        ft_last_write_time: [u32; 2],
        n_file_size_high: u32,
        n_file_size_low: u32,
        dw_reserved0: u32,
        dw_reserved1: u32,
        c_file_name: [u16; 260],
        c_alternate_file_name: [u16; 14],
    }

    extern "system" {
        fn FindFirstFileW(
            lp_file_name: *const u16,
            lp_find_file_data: *mut Win32FindDataW,
        ) -> isize;
        fn FindClose(h_find_file: isize) -> i32;
    }

    const INVALID_HANDLE_VALUE: isize = -1;
    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut data = Win32FindDataW {
        dw_file_attributes: 0,
        ft_creation_time: [0; 2],
        ft_last_access_time: [0; 2],
        ft_last_write_time: [0; 2],
        n_file_size_high: 0,
        n_file_size_low: 0,
        dw_reserved0: 0,
        dw_reserved1: 0,
        c_file_name: [0; 260],
        c_alternate_file_name: [0; 14],
    };
    // SAFETY: `wide` is NUL-terminated UTF-16 and `data` is zero-initialized on the stack.
    let handle = unsafe { FindFirstFileW(wide.as_ptr(), &mut data) };
    if handle == INVALID_HANDLE_VALUE {
        return false;
    }
    // SAFETY: `handle` is valid and non-INVALID_HANDLE_VALUE from `FindFirstFileW`.
    unsafe {
        FindClose(handle);
    }
    data.dw_reserved0 == IO_REPARSE_TAG_MOUNT_POINT
}

#[cfg(not(windows))]
pub fn is_windows_junction(_path: &Path) -> bool {
    false
}

pub(crate) fn open_atomic_temp_file(dest: &Path) -> Result<(PathBuf, fs::File), B3Error> {
    if let Ok(meta) = fs::symlink_metadata(dest) {
        if is_reparse_or_symlink_meta(&meta) || meta.is_dir() {
            return Err(fail(
                format!(
                    "WRITE_ERROR: refusing to write over directory or link: {}",
                    dest.display()
                ),
                1,
            ));
        }
    }

    if let Some(parent) = dest.parent() {
        if !parent.as_os_str().is_empty() && !parent.exists() {
            fs::create_dir_all(parent).map_err(|e| {
                fail(
                    format!(
                        "WRITE_ERROR: failed to create parent directory {}: {e}",
                        parent.display()
                    ),
                    1,
                )
            })?;
        }
    }

    let file_name = dest
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| fail("WRITE_ERROR: invalid destination file path", 1))?;
    let tmp_name = format!("{file_name}.tmp.{}", next_tmp_suffix());
    let tmp_path = dest.with_file_name(tmp_name);

    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp_path)
        .map_err(|e| fail(format!("WRITE_ERROR: failed to create temp file: {e}"), 1))?;
    Ok((tmp_path, file))
}

pub(crate) fn commit_atomic_temp_file(tmp_path: &Path, dest: &Path) -> Result<(), B3Error> {
    if let Err(e) = fs::rename(tmp_path, dest) {
        let _ = fs::remove_file(tmp_path);
        return Err(fail(
            format!("WRITE_ERROR: failed to commit atomic write: {e}"),
            1,
        ));
    }
    Ok(())
}

/// Streams caller writes directly into a sibling atomic temp file before committing to `dest`.
/// Refuses to overwrite a directory or a symlink/reparse point.
pub(crate) fn write_atomic_streamed<F>(dest: &Path, write_fn: F) -> Result<(), B3Error>
where
    F: FnOnce(&mut std::io::BufWriter<fs::File>) -> std::io::Result<()>,
{
    let (tmp_path, file) = open_atomic_temp_file(dest)?;
    let mut writer = std::io::BufWriter::with_capacity(64 * 1024, file);
    let write_res = write_fn(&mut writer).and_then(|_| writer.flush());
    drop(writer);
    if let Err(e) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(fail(
            format!("WRITE_ERROR: failed writing temp file: {e}"),
            1,
        ));
    }
    commit_atomic_temp_file(&tmp_path, dest)
}

/// Writes raw `bytes` atomically via a sibling temporary file.
/// Refuses to overwrite a directory or a symlink/reparse point.
pub(crate) fn write_atomic_bytes(dest: &Path, bytes: &[u8]) -> Result<(), B3Error> {
    let (tmp_path, mut file) = open_atomic_temp_file(dest)?;

    let write_res = file.write_all(bytes).and_then(|_| file.flush());
    drop(file);

    if let Err(e) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(fail(
            format!("WRITE_ERROR: failed writing temp file: {e}"),
            1,
        ));
    }

    commit_atomic_temp_file(&tmp_path, dest)
}

/// Writes `text` with LF (`\n`) line endings atomically via a sibling temporary file.
/// Refuses to overwrite a directory or a symlink/reparse point.
pub fn write_atomic_lf(dest: &Path, text: &str) -> Result<(), B3Error> {
    let lf_text = text.replace("\r\n", "\n").replace('\r', "\n");
    write_atomic_bytes(dest, lf_text.as_bytes())
}

/// Recursively deletes a directory tree without following symlinks or junctions.
pub fn remove_dir_tree_safely(target: &Path) -> Result<(), B3Error> {
    let meta = match fs::symlink_metadata(target) {
        Ok(m) => m,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
        Err(e) => {
            return Err(fail(
                format!(
                    "PRUNE_FAIL: unable to inspect path {}: {e}",
                    target.display()
                ),
                1,
            ))
        }
    };

    if is_reparse_or_symlink_meta(&meta) {
        return Err(fail(
            format!(
                "PRUNE_FAIL: refusing recursive delete of link path: {}",
                target.display()
            ),
            1,
        ));
    }

    if !meta.is_dir() {
        fs::remove_file(target).map_err(|e| {
            fail(
                format!(
                    "PRUNE_FAIL: failed to remove file {}: {e}",
                    target.display()
                ),
                1,
            )
        })?;
        return Ok(());
    }

    let entries = fs::read_dir(target).map_err(|e| {
        fail(
            format!(
                "PRUNE_FAIL: failed to read directory {}: {e}",
                target.display()
            ),
            1,
        )
    })?;

    for entry_res in entries {
        let entry = entry_res.map_err(|e| {
            fail(
                format!(
                    "PRUNE_FAIL: failed reading entry in {}: {e}",
                    target.display()
                ),
                1,
            )
        })?;
        let child_path = entry.path();
        let child_meta = fs::symlink_metadata(&child_path).map_err(|e| {
            fail(
                format!(
                    "PRUNE_FAIL: failed inspecting {}: {e}",
                    child_path.display()
                ),
                1,
            )
        })?;

        if is_reparse_or_symlink_meta(&child_meta) {
            #[cfg(windows)]
            let is_dir_link = {
                use std::os::windows::fs::MetadataExt;
                const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x0010;
                (child_meta.file_attributes() & FILE_ATTRIBUTE_DIRECTORY) != 0
            };
            #[cfg(not(windows))]
            let is_dir_link = child_meta.is_dir();

            if is_dir_link {
                fs::remove_dir(&child_path).map_err(|e| {
                    fail(
                        format!(
                            "PRUNE_FAIL: failed removing link dir {}: {e}",
                            child_path.display()
                        ),
                        1,
                    )
                })?;
            } else {
                fs::remove_file(&child_path).map_err(|e| {
                    fail(
                        format!(
                            "PRUNE_FAIL: failed removing symlink {}: {e}",
                            child_path.display()
                        ),
                        1,
                    )
                })?;
            }
        } else if child_meta.is_dir() {
            remove_dir_tree_safely(&child_path)?;
        } else {
            fs::remove_file(&child_path).map_err(|e| {
                fail(
                    format!(
                        "PRUNE_FAIL: failed deleting file {}: {e}",
                        child_path.display()
                    ),
                    1,
                )
            })?;
        }
    }

    fs::remove_dir(target).map_err(|e| {
        fail(
            format!(
                "PRUNE_FAIL: failed deleting directory {}: {e}",
                target.display()
            ),
            1,
        )
    })
}

/// Normalizes a path string for pattern/scope comparisons (slash conversion,
/// strips leading `./`, trims trailing `/`).
pub fn normalize_path_value(path_value: &str) -> String {
    let mut norm = path_value.trim().replace('\\', "/");
    while let Some(stripped) = norm.strip_prefix("./") {
        norm = stripped.to_string();
    }
    norm.trim_end_matches('/').to_string()
}

/// Returns `true` if `s` contains any ASCII control character (`0x00..=0x1F` or `0x7F`).
pub fn has_control_chars(s: &str) -> bool {
    s.bytes().any(|b| b < 0x20 || b == 0x7F)
}

/// Strips a single pair of balanced outer `[` and `]` around a CSV list while
/// preserving inner brackets such as Next.js dynamic routes (`src/app/[id]/page.tsx`).
///
/// Grammar contract: in bracket-wrapped CSV surfaces (`split_csv_list`, `split_path_csv_checked`,
/// and `plan.rs` `strip_csv_items_raw`), a single balanced outer `[...]` is always list-wrapper
/// syntax (matching `[src]` and `[T001]`). Bare standalone root-level bracketed names (`[id]`,
/// `[...slug]`, `[[...slug]]`) are therefore unwrapped by one pair; pass a `./` prefix
/// (`./[id]`, `./[...slug]`, `./[[...slug]]`) to name a standalone root-level dynamic-route
/// directory unambiguously across plan, dispatch/verify, and context-cache surfaces (`[id]/`
/// also works in plan and dispatch/verify, whereas `context-cache` rejects trailing slashes).
fn strip_balanced_outer_brackets(trimmed: &str) -> &str {
    if !(trimmed.starts_with('[') && trimmed.ends_with(']') && trimmed.len() >= 2) {
        return trimmed;
    }
    let mut depth = 0i32;
    for (idx, ch) in trimmed.char_indices() {
        match ch {
            '[' => depth += 1,
            ']' => {
                depth -= 1;
                if depth == 0 && idx + ch.len_utf8() < trimmed.len() {
                    // Outer `[` closes before the end (e.g. `[id]/a.tsx,[slug]/b.tsx`),
                    // so the brackets belong to items rather than wrapping the list.
                    return trimmed;
                }
            }
            _ => {}
        }
    }
    if depth == 0 {
        &trimmed[1..trimmed.len() - 1]
    } else {
        trimmed
    }
}

/// Splits a CSV list (optionally wrapped in `[...]`) into deduplicated items,
/// preserving first-seen order and skipping empty/`none` items.
pub fn split_csv_list(csv: &str) -> Vec<String> {
    let mut out = Vec::new();
    let trimmed = csv.trim();
    if trimmed.is_empty() || trimmed == "[]" || trimmed == "none" {
        return out;
    }
    let cleaned = strip_balanced_outer_brackets(trimmed);
    for part in cleaned.split(',') {
        let item = part.trim();
        if item.is_empty() || item == "none" {
            continue;
        }
        if !out.iter().any(|existing| existing == item) {
            out.push(item.to_string());
        }
    }
    out
}

/// Validates and parses a comma-separated list of repo-relative path prefixes.
pub fn split_path_csv_checked(
    csv: &str,
    err_prefix: &str,
    reject_dot: bool,
    dot_message: Option<&str>,
) -> Result<Vec<String>, B3Error> {
    split_path_csv_inner(csv, err_prefix, reject_dot, dot_message, false)
}

pub(crate) fn split_path_csv_checked_allow_abs(
    csv: &str,
    err_prefix: &str,
    reject_dot: bool,
    dot_message: Option<&str>,
) -> Result<Vec<String>, B3Error> {
    split_path_csv_inner(csv, err_prefix, reject_dot, dot_message, true)
}

pub(crate) fn reject_literal_comma_csv(
    raw: &str,
    bases: &[&Path],
    known_comma_paths: &[String],
    err_prefix: &str,
) -> Result<(), B3Error> {
    let trimmed = raw.trim();
    if !trimmed.contains(',') {
        return Ok(());
    }
    let inner = strip_balanced_outer_brackets(trimmed);
    let segs: Vec<&str> = inner.split(',').collect();
    if segs.len() < 2 {
        return Ok(());
    }
    let known_norm: Vec<String> = known_comma_paths
        .iter()
        .map(|p| normalize_path_value(p))
        .filter(|p| p.contains(','))
        .collect();
    let n = segs.len();
    for i in 0..n {
        if segs[i].trim().is_empty() {
            continue;
        }
        let max_j = n.min(i + 16);
        for j in (i + 1)..max_j {
            let joined = segs[i..=j].join(",");
            let norm = normalize_path_value(joined.trim().trim_matches('`').trim());
            if norm.is_empty()
                || has_dotdot_segment(&norm)
                || is_unc_or_network_path(&norm, Path::new(&norm))
            {
                continue;
            }
            let is_abs = norm.starts_with('/') || Path::new(&norm).is_absolute();
            let matched = if is_abs {
                bases.iter().any(|b| {
                    if let Some((full, rel)) = resolve_safe_repo_write_path(b, &norm) {
                        known_norm.iter().any(|kp| kp.eq_ignore_ascii_case(&rel))
                            || full.symlink_metadata().is_ok()
                    } else {
                        let b_eff = expand_windows_long_existing_prefix(b);
                        let rel = get_repo_relative_path(&b_eff, Path::new(&norm));
                        !rel.is_empty()
                            && rel != "."
                            && !rel.starts_with('/')
                            && !rel.contains(':')
                            && !Path::new(&rel).is_absolute()
                            && !has_dotdot_segment(&rel)
                            && (known_norm.iter().any(|kp| kp.eq_ignore_ascii_case(&rel))
                                || b_eff.join(&rel).symlink_metadata().is_ok())
                    }
                })
            } else if norm.contains(':') {
                false
            } else {
                let matched_known = known_norm.iter().any(|kp| kp.eq_ignore_ascii_case(&norm));
                let matched_fs = bases
                    .iter()
                    .any(|b| b.join(&norm).symlink_metadata().is_ok());
                matched_known || matched_fs
            };
            if matched {
                return Err(fail(
                    format!(
                        "{err_prefix}: unsupported comma path '{norm}' cannot be represented in CSV"
                    ),
                    1,
                ));
            }
        }
    }
    Ok(())
}

fn split_path_csv_inner(
    csv: &str,
    err_prefix: &str,
    reject_dot: bool,
    dot_message: Option<&str>,
    allow_abs: bool,
) -> Result<Vec<String>, B3Error> {
    let mut list = Vec::new();
    if csv.is_empty() {
        return Ok(list);
    }
    if has_control_chars(csv) {
        return Err(fail(
            format!("{err_prefix}: invalid path control character"),
            1,
        ));
    }
    let trimmed = csv.trim();
    if trimmed.is_empty() || trimmed == "[]" || trimmed == "none" {
        return Ok(list);
    }
    let cleaned = strip_balanced_outer_brackets(trimmed);

    for part in cleaned.split(',') {
        let tok = part.trim();
        if tok.is_empty() || tok == "none" {
            continue;
        }
        if tok.contains('`') {
            return Err(fail(
                format!("{err_prefix}: unsupported quoted/comma path '{tok}'"),
                1,
            ));
        }
        if tok.contains('*') || tok.contains('?') {
            return Err(fail(
                format!("{err_prefix}: invalid glob in path '{tok}'"),
                1,
            ));
        }
        let slash = tok.replace('\\', "/");
        if has_dotdot_segment(&slash) {
            return Err(fail(format!("{err_prefix}: invalid path '{tok}'"), 1));
        }
        let is_abs = allow_abs && Path::new(tok).is_absolute();
        if !is_abs && (slash.contains(':') || slash.starts_with('/')) {
            return Err(fail(format!("{err_prefix}: invalid path '{tok}'"), 1));
        }
        let item = if slash == "." || slash == "./" {
            ".".to_string()
        } else if is_abs {
            slash
        } else {
            normalize_path_value(tok)
        };
        if item.is_empty() {
            continue;
        }
        if reject_dot && item == "." {
            let msg = match dot_message {
                Some(m) if !m.is_empty() => m.to_string(),
                _ => format!("{err_prefix}: invalid ignore-dirty path '.'"),
            };
            return Err(fail(msg, 1));
        }
        if !list.iter().any(|existing| existing == &item) {
            list.push(item);
        }
    }

    Ok(list)
}

pub(crate) fn has_dotdot_segment(slash_path: &str) -> bool {
    slash_path.split('/').any(|seg| {
        let trimmed = seg.trim_end_matches(' ');
        trimmed == ".." || (trimmed.len() >= 2 && trimmed.bytes().all(|b| b == b'.'))
    })
}

/// Returns `true` if `path_val` belongs to B3's active local checkpoint directories
/// (`.b3/ship` or `.b3/research-ship`), matched case-sensitively.
pub fn test_checkpoint_path(path_val: &str) -> bool {
    test_checkpoint_staging_path(path_val, false)
}

/// Returns `true` if `path_val` belongs to B3's active local checkpoint directories
/// (`.b3/ship` or `.b3/research-ship`), matching case-insensitively when
/// `case_insensitive` is `true`.
pub fn test_checkpoint_staging_path(path_val: &str, case_insensitive: bool) -> bool {
    let candidate = if case_insensitive {
        std::borrow::Cow::Owned(path_val.to_ascii_lowercase())
    } else {
        std::borrow::Cow::Borrowed(path_val)
    };
    for prefix in [".b3/ship", ".b3/research-ship"] {
        if candidate == prefix
            || (candidate.len() > prefix.len()
                && candidate.starts_with(prefix)
                && candidate.as_bytes()[prefix.len()] == b'/')
        {
            return true;
        }
    }
    false
}

pub(crate) fn path_matches_prefix(candidate: &str, prefix: &str, case_insensitive: bool) -> bool {
    if prefix == "." {
        return true;
    }
    if prefix.is_empty() || candidate.len() < prefix.len() {
        return false;
    }
    if candidate.len() == prefix.len() {
        return if case_insensitive {
            candidate.eq_ignore_ascii_case(prefix)
        } else {
            candidate == prefix
        };
    }
    if candidate.as_bytes()[prefix.len()] == b'/' {
        let cand_pfx = &candidate[..prefix.len()];
        return if case_insensitive {
            cand_pfx.eq_ignore_ascii_case(prefix)
        } else {
            cand_pfx == prefix
        };
    }
    false
}

/// Prefix/exact match between a repo-relative `candidate` and pattern prefixes.
pub fn test_path_match(candidate: &str, patterns: &[String]) -> bool {
    if candidate.is_empty() {
        return false;
    }
    patterns
        .iter()
        .any(|p| path_matches_prefix(candidate, p, false))
}

/// Returns `true` if `path_val` refers to a sensitive file (such as `.env` or private keys).
pub fn test_secret_path(path_val: &str) -> bool {
    let leaf = path_val
        .rsplit('/')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    if leaf.is_empty() {
        return false;
    }
    if leaf == ".env" {
        return true;
    }
    if let Some(rest) = leaf.strip_prefix(".env.") {
        if matches!(rest, "example" | "sample" | "template") {
            return false;
        }
        return true;
    }
    if leaf.ends_with(".pem")
        || leaf.ends_with(".key")
        || leaf.ends_with(".p12")
        || leaf.ends_with(".pfx")
    {
        return true;
    }
    matches!(leaf.as_str(), "id_rsa" | "id_ed25519" | "credentials.json")
}

/// Deduplicates and ordinally sorts strings (ascending or descending).
pub fn sort_ordinal(items: impl IntoIterator<Item = String>, descending: bool) -> Vec<String> {
    let set: BTreeSet<String> = items.into_iter().collect();
    let mut vec: Vec<String> = set.into_iter().collect();
    if descending {
        vec.reverse();
    }
    vec
}

/// Splits a CSV list (optionally `[...]`) and normalizes each item as a slash path.
pub fn split_csv_list_as_paths(csv: &str) -> Vec<String> {
    let mut out = Vec::new();
    for item in split_csv_list(csv) {
        let norm = normalize_path_value(&item);
        if !norm.is_empty() && !out.iter().any(|existing| existing == &norm) {
            out.push(norm);
        }
    }
    out
}

/// Splits a canonical persisted CSV path list (never bracket-wrapped, e.g. receipt
/// `relevant_paths` or ledger `files_csv`) into deduplicated normalized paths, preserving
/// standalone root-level dynamic-route directories such as `[id]`, `[...slug]`, and `[[...slug]]`.
pub(crate) fn split_canonical_path_csv(csv: &str) -> Vec<String> {
    let mut out = Vec::new();
    let trimmed = csv.trim();
    if trimmed.is_empty() || trimmed == "[]" || trimmed == "none" {
        return out;
    }
    for part in trimmed.split(',') {
        let item = part.trim();
        if item.is_empty() || item == "none" {
            continue;
        }
        let norm = normalize_path_value(item);
        if !norm.is_empty() && !out.iter().any(|existing| existing == &norm) {
            out.push(norm);
        }
    }
    out
}

/// Normalizes a path lexically against `B3_LOGICAL_PWD`, `PWD`, or the current directory.
pub fn normalize_logical_path(raw: &str) -> Result<PathBuf, B3Error> {
    normalize_logical_path_inner(raw, false)
}

/// Exact variant of [`normalize_logical_path`] that preserves leading/trailing whitespace
/// and Unix backslashes in `raw` and `B3_LOGICAL_PWD`/`PWD` (`#06`).
pub(crate) fn normalize_logical_path_exact(raw: &str) -> Result<PathBuf, B3Error> {
    normalize_logical_path_inner(raw, true)
}

fn normalize_logical_path_inner(raw: &str, exact: bool) -> Result<PathBuf, B3Error> {
    let cwd = std::env::current_dir()
        .map_err(|e| fail(format!("WORKTREE_FAIL: unable to get cwd: {e}"), 1))?;
    let logical_env = std::env::var("B3_LOGICAL_PWD")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| std::env::var("PWD").ok().filter(|s| !s.trim().is_empty()));
    let base = if let Some(lpwd) = logical_env {
        let lp = if exact {
            PathBuf::from(&lpwd)
        } else {
            PathBuf::from(lpwd.trim())
        };
        if lp.is_absolute()
            && !is_reparse_or_symlink(&cwd)
            && matches!(
                (fs::canonicalize(&lp), fs::canonicalize(&cwd)),
                (Ok(a), Ok(b)) if a == b
            )
        {
            lp
        } else {
            cwd
        }
    } else {
        cwd
    };
    if exact {
        Ok(resolve_unresolved_path_exact(&base, raw))
    } else {
        Ok(resolve_unresolved_path(&base, raw))
    }
}

/// Compares two path strings using filesystem case sensitivity.
pub fn paths_equal_fs(a: &str, b: &str, case_insensitive: bool) -> bool {
    if case_insensitive {
        a.eq_ignore_ascii_case(b)
    } else {
        a == b
    }
}

/// Returns `true` if `s` is a lowercase 64-character hex SHA-256 digest.
pub fn is_hex64_lower(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Returns `true` if `ts` matches `YYYY-MM-DDTHH:MM:SSZ` with valid calendar bounds.
pub fn valid_timestamp_utc(ts: &str) -> bool {
    let b = ts.as_bytes();
    if b.len() != 20
        || !b[0..4].iter().all(|c| c.is_ascii_digit())
        || b[4] != b'-'
        || !b[5..7].iter().all(|c| c.is_ascii_digit())
        || b[7] != b'-'
        || !b[8..10].iter().all(|c| c.is_ascii_digit())
        || b[10] != b'T'
        || !b[11..13].iter().all(|c| c.is_ascii_digit())
        || b[13] != b':'
        || !b[14..16].iter().all(|c| c.is_ascii_digit())
        || b[16] != b':'
        || !b[17..19].iter().all(|c| c.is_ascii_digit())
        || b[19] != b'Z'
    {
        return false;
    }
    let parse2 = |s: &[u8]| (s[0] - b'0') * 10 + (s[1] - b'0');
    let year: u32 = ((b[0] - b'0') as u32) * 1000
        + ((b[1] - b'0') as u32) * 100
        + ((b[2] - b'0') as u32) * 10
        + ((b[3] - b'0') as u32);
    let month = parse2(&b[5..7]);
    let day = parse2(&b[8..10]);
    let hour = parse2(&b[11..13]);
    let min = parse2(&b[14..16]);
    let sec = parse2(&b[17..19]);
    let is_leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let max_day = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap => 29,
        2 => 28,
        _ => return false,
    };
    (1..=max_day).contains(&day) && hour <= 23 && min <= 59 && sec <= 59
}

/// Returns `true` if `full` lies strictly inside `root`.
pub fn test_resolved_path_within_root(root: &Path, full: &Path) -> bool {
    let root_norm = normalize_path_value(&root.to_string_lossy());
    let full_norm = normalize_path_value(&full.to_string_lossy());
    if full_norm.is_empty() {
        return false;
    }
    if root_norm.is_empty() || root_norm == "/" {
        return full_norm.starts_with('/') && full_norm != "/";
    }
    if cfg!(windows) {
        let r_low = root_norm.to_ascii_lowercase();
        let f_low = full_norm.to_ascii_lowercase();
        f_low != r_low && f_low.starts_with(&format!("{r_low}/"))
    } else {
        full_norm != root_norm && full_norm.starts_with(&format!("{root_norm}/"))
    }
}

/// Strips ANSI CSI escape sequences (`\x1b[` and C1 `\u{009B}`), C0/C1 control
/// characters (preserving `\n`, `\r`, `\t`), Unicode bidi overrides, and tag characters.
pub(crate) fn strip_unsafe_control_chars(val: &str) -> String {
    let mut cleaned = String::with_capacity(val.len());
    let mut it = val.chars().peekable();
    while let Some(ch) = it.next() {
        let is_esc_csi = ch == '\x1b' && it.peek() == Some(&'[');
        let is_c1_csi = ch == '\u{009B}';
        if is_esc_csi || is_c1_csi {
            if is_esc_csi {
                it.next();
            }
            while let Some(&c) = it.peek() {
                let code = c as u32;
                if matches!(code, 0x20..=0x3F) {
                    it.next();
                } else {
                    if matches!(code, 0x40..=0x7E) {
                        it.next();
                    }
                    break;
                }
            }
            continue;
        }
        let cp = ch as u32;
        if matches!(cp, 0x00..=0x08 | 0x0B | 0x0C | 0x0E..=0x1F | 0x7F..=0x9F)
            || matches!(
                cp,
                0x061C | 0x200E | 0x200F | 0x202A..=0x202E | 0x2066..=0x2069
            )
            || matches!(cp, 0xE0000..=0xE007F)
        {
            continue;
        }
        cleaned.push(ch);
    }
    cleaned
}

/// Checks every prefix segment of `rel_slash` under `root` to ensure none is a
/// symlink or reparse point (or unreadable).
pub fn test_no_reparse_segments(root: &Path, rel_slash: &str) -> bool {
    try_no_reparse_segments(root, rel_slash).unwrap_or(false)
}

/// Fallible variant of [`test_no_reparse_segments`] that propagates I/O errors
/// (such as `PermissionDenied` / `EACCES`) instead of collapsing them to `false` (`#08`).
pub(crate) fn try_no_reparse_segments(root: &Path, rel_slash: &str) -> std::io::Result<bool> {
    let mut cur = root.to_path_buf();
    for seg in rel_slash.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        cur.push(seg);
        match fs::symlink_metadata(&cur) {
            Ok(meta) => {
                if is_reparse_or_symlink_meta(&meta) {
                    return Ok(false);
                }
            }
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    Ok(true)
}

pub(crate) fn is_nonexempt_reparse(p: &Path) -> bool {
    #[cfg(target_os = "macos")]
    {
        if p == Path::new("/var") || p == Path::new("/tmp") {
            return false;
        }
    }
    is_reparse_or_symlink(p)
}

pub(crate) fn is_reparse_or_symlink_meta(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_type().is_symlink() || (meta.file_attributes() & 0x0400) != 0
    }
    #[cfg(not(windows))]
    {
        meta.file_type().is_symlink()
    }
}

/// Scans each component of an absolute path `abs_path` and returns the first
/// symlink/reparse segment if found.
pub fn find_reparse_in_path_hierarchy(abs_path: &Path) -> Option<PathBuf> {
    let mut cur = PathBuf::new();
    for comp in abs_path.components() {
        match comp {
            Component::Prefix(p) => cur.push(p.as_os_str()),
            Component::RootDir => cur.push(std::path::MAIN_SEPARATOR_STR),
            Component::CurDir => {}
            Component::ParentDir => {
                cur.pop();
            }
            Component::Normal(seg) => {
                cur.push(seg);
                if is_nonexempt_reparse(&cur) {
                    return Some(cur);
                }
            }
        }
    }
    None
}

/// Returns true if a string or path looks like a UNC, network, or Windows NT namespace path.
pub fn is_unc_or_network_path(raw: &str, p: &Path) -> bool {
    let raw_trimmed = raw.trim();
    let raw_bs = raw_trimmed.replace('/', "\\");
    if raw_bs.starts_with("\\\\") || raw_bs.to_ascii_uppercase().starts_with("\\??\\") {
        return true;
    }
    let s = p.to_string_lossy();
    let s_bs = s.replace('/', "\\");
    if s_bs.starts_with("\\\\") || s_bs.to_ascii_uppercase().starts_with("\\??\\") {
        return true;
    }
    p.components().any(|c| {
        matches!(
            c,
            Component::Prefix(pfx)
                if matches!(
                    pfx.kind(),
                    Prefix::UNC(..) | Prefix::VerbatimUNC(..) | Prefix::DeviceNS(..)
                )
        )
    })
}

/// Returns true if `path` or any traversed step (including uncollapsed `sym/..` prefixes and
/// resolved ancestors above `base`) is a non-exempt symlink or reparse point.
pub fn has_reparse_in_path_steps(base: &Path, path: &Path) -> bool {
    if is_nonexempt_reparse(path) {
        return true;
    }
    let s = path.to_string_lossy();
    let s_norm = if cfg!(windows) {
        s.replace('/', "\\")
    } else {
        s.into_owned()
    };
    let p_norm = PathBuf::from(&s_norm);
    let joined = if p_norm.is_absolute() {
        p_norm
    } else {
        base.join(&p_norm)
    };
    let mut cur = PathBuf::new();
    let mut saw_parent_dir = false;
    for comp in joined.components() {
        match comp {
            Component::Prefix(_) | Component::RootDir | Component::Normal(_) => {
                cur.push(comp.as_os_str());
                if is_nonexempt_reparse(&cur) {
                    return true;
                }
            }
            Component::ParentDir => {
                saw_parent_dir = true;
                if !cur.as_os_str().is_empty() && is_nonexempt_reparse(&cur) {
                    return true;
                }
                cur.push("..");
                if is_nonexempt_reparse(&cur) {
                    return true;
                }
            }
            Component::CurDir => {}
        }
    }
    if !saw_parent_dir && joined.is_absolute() {
        return false;
    }
    let resolved = resolve_unresolved_path(base, &s_norm);
    is_nonexempt_reparse(&resolved) || find_reparse_in_path_hierarchy(&resolved).is_some()
}

/// Validates repo-relative segments (optional `.git` blocking), matching
/// `Test-SafeRepoPathSegments`.
pub fn test_safe_repo_path_segments(path_val: &str, block_git: bool) -> bool {
    if path_val.is_empty() || has_control_chars(path_val) {
        return false;
    }
    let s = path_val.replace('\\', "/");
    if s.contains(':')
        || s.starts_with('/')
        || s.ends_with('/')
        || s.starts_with('~')
        || s.contains('*')
        || s.contains('?')
    {
        return false;
    }
    for seg in s.split('/') {
        if seg.is_empty() || seg == "." || seg == ".." || seg.ends_with('.') || seg.ends_with(' ') {
            return false;
        }
    }
    !(block_git && s.split('/').any(|seg| seg.eq_ignore_ascii_case(".git")))
}

/// Computes repo-relative slash path from `root` and `full`.
pub fn get_repo_relative_path(root: &Path, full: &Path) -> String {
    let root_norm = normalize_path_value(&root.to_string_lossy());
    let full_norm = normalize_path_value(&full.to_string_lossy());
    if root_norm == "." {
        return full_norm;
    }
    if cfg!(windows) {
        let r_low = root_norm.to_ascii_lowercase();
        let f_low = full_norm.to_ascii_lowercase();
        if f_low.starts_with(&format!("{r_low}/")) {
            return full_norm[root_norm.len() + 1..].to_string();
        }
        if f_low == r_low {
            return ".".to_string();
        }
    } else {
        if full_norm.len() > root_norm.len()
            && full_norm.starts_with(root_norm.as_str())
            && full_norm.as_bytes()[root_norm.len()] == b'/'
        {
            return full_norm[root_norm.len() + 1..].to_string();
        }
        if full_norm == root_norm {
            return ".".to_string();
        }
    }
    full_norm
}

pub(crate) fn expand_windows_long_existing_prefix(path: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        if path.exists() {
            return expand_windows_long_path(path);
        }
        let mut tail: Vec<std::ffi::OsString> = Vec::new();
        let mut cur = path;
        while let (Some(name), Some(parent)) = (cur.file_name(), cur.parent()) {
            tail.push(name.to_os_string());
            if parent.exists() {
                let mut out = expand_windows_long_path(parent);
                for seg in tail.into_iter().rev() {
                    out.push(seg);
                }
                return out;
            }
            cur = parent;
        }
        path.to_path_buf()
    }
    #[cfg(not(windows))]
    {
        path.to_path_buf()
    }
}

/// Validates and resolves a safe repo-contained write path (`FullPath`, `RelPath`),
/// matching `Resolve-SafeRepoWritePath`.
pub fn resolve_safe_repo_write_path(root: &Path, path_arg: &str) -> Option<(PathBuf, String)> {
    if path_arg.trim().is_empty() || has_control_chars(path_arg) || path_arg.ends_with(' ') {
        return None;
    }
    let trimmed = path_arg.trim();
    let slash_arg = trimmed.replace('\\', "/");
    if slash_arg.is_empty()
        || slash_arg == "."
        || slash_arg.starts_with('~')
        || slash_arg.ends_with('/')
    {
        return None;
    }
    let raw_tail = if cfg!(windows)
        && slash_arg.len() >= 3
        && slash_arg.as_bytes()[0].is_ascii_alphabetic()
        && &slash_arg.as_bytes()[1..3] == b":/"
    {
        &slash_arg[3..]
    } else if let Some(rest) = slash_arg.strip_prefix('/') {
        rest
    } else {
        let mut s = slash_arg.as_str();
        while let Some(rest) = s.strip_prefix("./") {
            s = rest;
        }
        s
    };
    if !test_safe_repo_path_segments(raw_tail, false) {
        return None;
    }

    let root_eff = expand_windows_long_existing_prefix(root);
    let full = expand_windows_long_existing_prefix(&resolve_unresolved_path(&root_eff, trimmed));
    if !test_resolved_path_within_root(&root_eff, &full) {
        return None;
    }
    let rel = get_repo_relative_path(&root_eff, &full);
    if rel.is_empty() || Path::new(&rel).is_absolute() || !test_safe_repo_path_segments(&rel, true)
    {
        return None;
    }
    if !test_no_reparse_segments(&root_eff, &rel) {
        return None;
    }
    Some((full, rel))
}

/// Validates a repo-relative path strictly contained in `root` (blocks wildcards,
/// backticks, leading/trailing spaces, `.git`, reparse segments). Allows
/// dynamic-route brackets such as `src/app/[id]/page.tsx`.
pub fn test_contained_repo_path(root: &Path, path_arg: &str) -> Option<(PathBuf, String)> {
    if path_arg.is_empty()
        || has_control_chars(path_arg)
        || path_arg.trim().is_empty()
        || path_arg.starts_with(' ')
        || path_arg.starts_with('\t')
        || path_arg.ends_with(' ')
    {
        return None;
    }
    let trimmed = path_arg.trim();
    if trimmed.contains(':') || trimmed.contains('`') {
        return None;
    }
    let raw_slash = trimmed.replace('\\', "/");
    if raw_slash.is_empty() || raw_slash.ends_with('/') {
        return None;
    }
    let p = normalize_path_value(trimmed);
    if !test_safe_repo_path_segments(&p, true) {
        return None;
    }
    // C3: Expand Windows 8.3 short-name aliases on existing prefixes and re-validate segments
    // so aliases like `GIT~1/config` cannot bypass `.git` / containment checks.
    let root_eff = expand_windows_long_existing_prefix(root);
    let full = expand_windows_long_existing_prefix(&resolve_unresolved_path(&root_eff, &p));
    if !test_resolved_path_within_root(&root_eff, &full) {
        return None;
    }
    let rel = get_repo_relative_path(&root_eff, &full);
    if rel.is_empty()
        || rel == "."
        || Path::new(&rel).is_absolute()
        || !test_safe_repo_path_segments(&rel, true)
    {
        return None;
    }
    if !test_no_reparse_segments(&root_eff, &rel) {
        return None;
    }
    Some((full, rel))
}

/// Returns `true` if `root_a` and `root_b` are identical or nested inside one another.
pub fn test_worktree_root_overlap(root_a: &str, root_b: &str, case_insensitive: bool) -> bool {
    let a = if case_insensitive {
        root_a.to_ascii_lowercase()
    } else {
        root_a.to_string()
    };
    let b = if case_insensitive {
        root_b.to_ascii_lowercase()
    } else {
        root_b.to_string()
    };
    if a == b {
        return true;
    }
    let a_base = a.trim_end_matches('/');
    let b_base = b.trim_end_matches('/');
    let a_is_root = a.starts_with('/') && a_base.is_empty();
    let b_is_root = b.starts_with('/') && b_base.is_empty();
    if a_is_root && b_is_root {
        return true;
    }
    if a_is_root {
        return b.starts_with('/');
    }
    if b_is_root {
        return a.starts_with('/');
    }
    if a_base.is_empty() || b_base.is_empty() {
        return false;
    }
    a.starts_with(&format!("{b_base}/")) || b.starts_with(&format!("{a_base}/"))
}

pub(crate) fn strip_windows_verbatim_prefix(raw: &str) -> String {
    let normalized = normalize_path_value(raw);
    if let Some(rest) = normalized.strip_prefix("//?/UNC/") {
        format!("//{rest}")
    } else if let Some(rest) = normalized.strip_prefix("//?/") {
        rest.to_string()
    } else {
        normalized
    }
}

#[cfg(any(target_os = "macos", test))]
pub(crate) fn collapse_macos_private_prefix(s: &str) -> String {
    for prefix in ["/private/var", "/private/tmp"] {
        if s == prefix || s.starts_with(&format!("{prefix}/")) {
            return format!("/{}", &s["/private/".len()..]);
        }
    }
    s.to_string()
}

pub(crate) fn norm_cmp_path(p: &Path) -> String {
    let expanded = expand_windows_long_existing_prefix(p);
    let s = normalize_abs_path_str(&expanded)
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_string();
    #[cfg(target_os = "macos")]
    let s = collapse_macos_private_prefix(&s);
    if cfg!(windows) {
        s.to_ascii_lowercase()
    } else {
        s
    }
}

pub(crate) fn read_small_nonlink_file(path: &Path) -> Option<String> {
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || is_reparse_or_symlink_meta(&meta) || meta.len() > 4096 {
        return None;
    }
    fs::read_to_string(path).ok()
}

/// Returns `true` if `seg` is an unambiguous dependency, cache, or virtual-env directory
/// excluded from default filesystem discovery (e.g. `b3 context resolve` traversal).
///
/// Discovery exclusions are strictly separate from diff/review exclusions (`test_noise_file`):
/// tracked source files committed under these directory names remain subject to full diff
/// review, content risk scanning, and verification gates.
pub fn is_discovery_noise_dir(seg: &str) -> bool {
    matches!(
        seg.to_ascii_lowercase().as_str(),
        "node_modules"
            | ".next"
            | ".nuxt"
            | ".svelte-kit"
            | ".turbo"
            | ".parcel-cache"
            | ".vite"
            | ".cache"
            | ".pytest_cache"
            | "__pycache__"
            | ".mypy_cache"
            | ".ruff_cache"
            | ".nyc_output"
            | "htmlcov"
            | ".gradle"
            | ".venv"
            | "venv"
    )
}

/// Returns `true` if directory segment `seg` at 0-based path depth `depth` is a default
/// filesystem discovery noise directory (`target` and `coverage` match only at repository
/// root depth `0`). Used only for filesystem discovery, never for hiding tracked Git diffs.
pub fn is_noise_dir_at(seg: &str, depth: usize) -> bool {
    is_discovery_noise_dir(seg)
        || (depth == 0 && matches!(seg.to_ascii_lowercase().as_str(), "target" | "coverage"))
}

/// Returns `true` if `path_val` is a generated, lock, minified, sourcemap, or compiled-cache
/// artifact file excluded from diff sizing noise.
///
/// Never excludes arbitrary tracked source files by directory name (discovery noise lives in
/// `is_discovery_noise_dir`/`is_noise_dir_at`) and never classifies secrets as noise.
pub fn test_noise_file(path_val: &str) -> bool {
    let norm = path_val.replace('\\', "/");
    if test_secret_path(&norm) {
        return false;
    }
    let leaf = norm.rsplit('/').next().unwrap_or("");
    let lower = leaf.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "package-lock.json"
            | "pnpm-lock.yaml"
            | "yarn.lock"
            | "bun.lockb"
            | "packages.lock.json"
            | "cargo.lock"
            | "poetry.lock"
            | "uv.lock"
            | "composer.lock"
            | "gemfile.lock"
            | "flake.lock"
    ) {
        return true;
    }
    lower.ends_with(".min.js")
        || lower.ends_with(".min.mjs")
        || lower.ends_with(".min.css")
        || lower.ends_with(".bundle.js")
        || lower.ends_with(".bundle.css")
        || lower.ends_with(".chunk.js")
        || lower.ends_with(".snap")
        || lower.ends_with(".designer.cs")
        || lower.ends_with(".g.cs")
        || lower.ends_with(".map")
        || lower.ends_with(".tsbuildinfo")
        || lower.ends_with(".pyc")
        || lower.ends_with(".pyo")
}

/// Returns `true` if `path_val` looks like a test file or test directory path.
pub fn test_test_path(path_val: &str) -> bool {
    let lower = path_val.to_ascii_lowercase();
    if lower
        .split('/')
        .any(|seg| matches!(seg, "test" | "tests" | "__tests__"))
    {
        return true;
    }
    lower.contains(".test.") || lower.contains(".spec.")
}

/// Returns `true` if `path_val` has a recognized source code file extension.
pub fn test_code_path(path_val: &str) -> bool {
    let Some(ext) = Path::new(path_val).extension().and_then(|e| e.to_str()) else {
        return false;
    };
    let low = ext.to_ascii_lowercase();
    matches!(
        low.as_str(),
        "js" | "jsx"
            | "ts"
            | "tsx"
            | "mjs"
            | "cjs"
            | "py"
            | "go"
            | "cs"
            | "java"
            | "rs"
            | "ps1"
            | "sh"
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaveOverlap {
    None,
    Equal,
    Prefix,
}

/// Computes overlap kind between two normalized wave paths.
pub fn test_wave_path_overlap(path_a: &str, path_b: &str, case_insensitive: bool) -> WaveOverlap {
    let eq = if case_insensitive {
        path_a.eq_ignore_ascii_case(path_b)
    } else {
        path_a == path_b
    };
    if eq {
        return WaveOverlap::Equal;
    }
    if path_a == "."
        || path_b == "."
        || path_matches_prefix(path_a, path_b, case_insensitive)
        || path_matches_prefix(path_b, path_a, case_insensitive)
    {
        return WaveOverlap::Prefix;
    }
    WaveOverlap::None
}

/// Validates that `norm_path` under `root` is strictly contained and has no
/// symlink/reparse segments or descendants (skipping `.git`).
pub fn test_wave_path_contained(root: &Path, norm_path: &str) -> bool {
    if !root.is_dir() || norm_path.is_empty() || norm_path == "." {
        return true;
    }
    // C3: Expand Windows 8.3 short-name aliases and re-check protected wave paths so
    // `B3~1/policy.toml` or `GIT~1/config` cannot bypass protected-path exclusion.
    let root_eff = expand_windows_long_existing_prefix(root);
    let full = expand_windows_long_existing_prefix(&resolve_unresolved_path(&root_eff, norm_path));
    if !test_resolved_path_within_root(&root_eff, &full) {
        return false;
    }
    let rel = get_repo_relative_path(&root_eff, &full);
    if rel.is_empty()
        || Path::new(&rel).is_absolute()
        || (!is_protected_wave_path(norm_path) && is_protected_wave_path(&rel))
    {
        return false;
    }
    if !test_no_reparse_segments(&root_eff, &rel) {
        return false;
    }
    if full.is_dir() {
        let mut stack = vec![full];
        while let Some(dir_cur) = stack.pop() {
            let Ok(entries) = fs::read_dir(&dir_cur) else {
                return false;
            };
            for entry_res in entries {
                let Ok(entry) = entry_res else {
                    return false;
                };
                let name = entry.file_name();
                if name.to_string_lossy().eq_ignore_ascii_case(".git") {
                    continue;
                }
                let child = entry.path();
                let Ok(meta) = fs::symlink_metadata(&child) else {
                    return false;
                };
                if is_reparse_or_symlink_meta(&meta) {
                    return false;
                }
                if meta.is_dir() {
                    stack.push(child);
                }
            }
        }
    }
    true
}

#[derive(Debug, Clone)]
pub struct ParsedWavePaths {
    pub paths: Vec<String>,
    pub explicit_empty: bool,
}

pub fn is_protected_wave_path(norm: &str) -> bool {
    let low = norm.to_ascii_lowercase();
    if low == ".b3" || low.starts_with(".b3/") {
        return true;
    }
    if low.split('/').any(|seg| seg == ".git") {
        return true;
    }
    low == ".gitmodules" || low.ends_with("/.gitmodules")
}

/// Parses and validates a CSV list of wave paths matching `ConvertTo-WavePaths`.
pub fn convert_to_wave_paths(
    csv: &str,
    reject_protected: bool,
    reject_dot: bool,
    err_prefix: &str,
) -> Result<ParsedWavePaths, B3Error> {
    if csv.is_empty() {
        return Ok(ParsedWavePaths {
            paths: Vec::new(),
            explicit_empty: false,
        });
    }
    let cleaned = csv.trim();
    if cleaned == "[]" || cleaned == "none" {
        return Ok(ParsedWavePaths {
            paths: Vec::new(),
            explicit_empty: true,
        });
    }
    let cleaned = strip_balanced_outer_brackets(cleaned);

    let mut list = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for part in cleaned.split(',') {
        if has_control_chars(part) {
            let trimmed = part.trim();
            let disp = if trimmed.is_empty() { part } else { trimmed };
            return Err(fail(format!("{err_prefix}: invalid path '{disp}'"), 1));
        }
        let tok = part.trim();
        if tok.is_empty() || tok == "none" {
            continue;
        }
        let slash = tok.replace('\\', "/");
        if slash.contains('|')
            || slash.contains(':')
            || slash.starts_with('/')
            || slash.contains("//")
            || has_dotdot_segment(&slash)
            || slash.contains('*')
            || slash.contains('?')
        {
            return Err(fail(format!("{err_prefix}: invalid path '{tok}'"), 1));
        }

        let norm = if slash == "." || slash == "./" {
            ".".to_string()
        } else {
            if slash.contains("/./") || slash.ends_with("/.") {
                return Err(fail(format!("{err_prefix}: invalid path '{tok}'"), 1));
            }
            let stripped = slash.strip_prefix("./").unwrap_or(&slash);
            let trimmed = stripped.trim_end_matches('/').to_string();
            if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
                return Err(fail(format!("{err_prefix}: invalid path '{tok}'"), 1));
            }
            for seg in trimmed.split('/') {
                if seg.is_empty()
                    || seg == "."
                    || seg == ".."
                    || seg.ends_with('.')
                    || seg.ends_with(' ')
                {
                    return Err(fail(format!("{err_prefix}: invalid path '{tok}'"), 1));
                }
            }
            trimmed
        };

        if reject_protected && is_protected_wave_path(&norm) {
            return Err(fail(
                format!("{err_prefix}: protected path '{norm}' cannot be worker-owned"),
                1,
            ));
        }
        if reject_dot && norm == "." {
            return Err(fail(
                format!(
                    "{err_prefix}: protected path '.' cannot be worker-owned in parallel partition"
                ),
                1,
            ));
        }
        if seen.insert(norm.clone()) {
            list.push(norm);
        }
    }

    Ok(ParsedWavePaths {
        paths: list,
        explicit_empty: false,
    })
}

pub struct ParsedWaveTaskMap {
    pub order: Vec<String>,
    pub map: std::collections::HashMap<String, Vec<String>>,
    pub total_paths: usize,
}

pub fn is_valid_task_id(tid: &str) -> bool {
    !tid.is_empty()
        && !tid.bytes().all(|b| b == b'.')
        && tid
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

/// Parses `TaskId=path1,path2;...` specs matching `ConvertTo-WaveTaskMap`.
#[allow(clippy::too_many_arguments)]
pub fn convert_to_wave_task_map(
    specs: &str,
    root: &Path,
    err_prefix: &str,
    spec_label: &str,
    empty_arg_label: &str,
    reject_protected: bool,
    reject_dot: bool,
    allow_empty: bool,
    allowed_task_ids: Option<&std::collections::HashSet<String>>,
) -> Result<ParsedWaveTaskMap, B3Error> {
    let mut order = Vec::new();
    let mut map = std::collections::HashMap::new();
    let mut total_paths = 0usize;
    let repo_exists = root.is_dir();
    let entry_label = if spec_label == "WaveSpecs" {
        "entry".to_string()
    } else {
        format!("{spec_label} entry")
    };

    for entry in specs.split(';') {
        let trim_entry = entry.trim();
        if trim_entry.is_empty() {
            continue;
        }
        let Some(eq_idx) = trim_entry.find('=') else {
            return Err(fail(
                format!("{err_prefix}: invalid {entry_label} '{trim_entry}' (expected TaskId=path1,path2)"),
                1,
            ));
        };
        let tid = trim_entry[..eq_idx].trim().to_string();
        let raw_csv = &trim_entry[eq_idx + 1..];
        if tid.is_empty() {
            return Err(fail(
                format!("{err_prefix}: empty task id in '{trim_entry}'"),
                1,
            ));
        }
        if !is_valid_task_id(&tid) {
            return Err(fail(format!("{err_prefix}: invalid task id '{tid}'"), 1));
        }
        if map.contains_key(&tid) {
            let dup_suffix = if spec_label == "WaveSpecs" {
                String::new()
            } else {
                format!(" in {spec_label}")
            };
            return Err(fail(
                format!("{err_prefix}: duplicate task id '{tid}'{dup_suffix}"),
                1,
            ));
        }
        if let Some(allowed) = allowed_task_ids {
            if !allowed.contains(&tid) {
                return Err(fail(
                    format!("{err_prefix}: unknown task id '{tid}' in {spec_label}"),
                    1,
                ));
            }
        }
        let parsed = convert_to_wave_paths(raw_csv, reject_protected, reject_dot, err_prefix)?;
        if parsed.paths.is_empty() && !(allow_empty && parsed.explicit_empty) {
            return Err(fail(
                format!("{err_prefix}: task '{tid}' has no owned paths"),
                1,
            ));
        }
        if repo_exists {
            for wp in &parsed.paths {
                if !test_wave_path_contained(root, wp) {
                    return Err(fail(
                        format!("{err_prefix}: unsafe symlink or junction alias in path '{wp}'"),
                        1,
                    ));
                }
            }
        }
        total_paths += parsed.paths.len();
        order.push(tid.clone());
        map.insert(tid, parsed.paths);
    }

    if order.is_empty() {
        return Err(fail(
            format!("{err_prefix}: no tasks in {empty_arg_label}"),
            1,
        ));
    }

    Ok(ParsedWaveTaskMap {
        order,
        map,
        total_paths,
    })
}

/// Opens `full_path` once, aborts (`None`) if the first 8 KiB contains NUL (`0x00`),
/// and otherwise returns the remaining bytes of the regular file.
pub(crate) fn read_non_binary_file(full_path: &Path) -> Option<Vec<u8>> {
    if !full_path.is_file() {
        return None;
    }
    use std::io::Read;
    let mut file = fs::File::open(full_path).ok()?;
    let mut head = [0u8; 8192];
    let n = file.read(&mut head).ok()?;
    if head[..n].contains(&0) {
        return None;
    }
    let mut out = Vec::with_capacity(n);
    out.extend_from_slice(&head[..n]);
    if n > 0 {
        file.read_to_end(&mut out).ok()?;
    }
    Some(out)
}

/// Case-sensitive or case-insensitive prefix/exact ownership matching,
/// matching `Test-OwnershipPathMatch`.
pub fn test_ownership_path_match(
    candidate: &str,
    patterns: &[String],
    case_insensitive: bool,
) -> bool {
    if candidate.is_empty() || patterns.is_empty() {
        return false;
    }
    patterns
        .iter()
        .any(|p| path_matches_prefix(candidate, p, case_insensitive))
}

/// Computes lowercase hex SHA-256 digest of a file (FIPS 180-4, pure `std`).
pub fn sha256_file_hex(path: &Path) -> Result<String, B3Error> {
    let bytes = fs::read(path).map_err(|e| {
        fail(
            format!(
                "MECHANICAL_FAIL: failed reading {} for sha256: {e}",
                path.display()
            ),
            1,
        )
    })?;
    Ok(sha256_bytes_hex(&bytes))
}

const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

/// Streaming FIPS 180-4 SHA-256 hasher (pure `std`, constant memory).
#[derive(Clone)]
pub struct Sha256Hasher {
    h: [u32; 8],
    buf: [u8; 64],
    buf_len: usize,
    total_len: u64,
}

impl Default for Sha256Hasher {
    fn default() -> Self {
        Self::new()
    }
}

impl Sha256Hasher {
    pub fn new() -> Self {
        Self {
            h: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
                0x5be0cd19,
            ],
            buf: [0u8; 64],
            buf_len: 0,
            total_len: 0,
        }
    }

    fn compress(h: &mut [u32; 8], block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for (i, chunk) in block.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = *h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(SHA256_K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        for (acc, val) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *acc = acc.wrapping_add(val);
        }
    }

    pub fn update(&mut self, mut data: &[u8]) {
        self.total_len = self.total_len.wrapping_add(data.len() as u64);
        if self.buf_len > 0 {
            let take = (64 - self.buf_len).min(data.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&data[..take]);
            self.buf_len += take;
            data = &data[take..];
            if self.buf_len == 64 {
                Self::compress(&mut self.h, &self.buf);
                self.buf_len = 0;
            }
        }
        while data.len() >= 64 {
            let block: &[u8; 64] = data[..64].try_into().unwrap();
            Self::compress(&mut self.h, block);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.buf_len = data.len();
        }
    }

    pub fn finalize_hex(mut self) -> String {
        let bit_len = self.total_len.wrapping_mul(8);
        self.buf[self.buf_len] = 0x80;
        self.buf_len += 1;
        if self.buf_len > 56 {
            self.buf[self.buf_len..].fill(0);
            Self::compress(&mut self.h, &self.buf);
            self.buf_len = 0;
        }
        self.buf[self.buf_len..56].fill(0);
        self.buf[56..64].copy_from_slice(&bit_len.to_be_bytes());
        Self::compress(&mut self.h, &self.buf);
        let mut hex = String::with_capacity(64);
        for word in self.h {
            hex.push_str(&format!("{word:08x}"));
        }
        hex
    }
}

/// Computes lowercase hex SHA-256 digest of a reader using a constant 8 KiB buffer.
pub fn sha256_reader_hex<R: std::io::Read>(reader: &mut R) -> std::io::Result<String> {
    let mut hasher = Sha256Hasher::new();
    let mut buf = [0u8; 8192];
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize_hex())
}

pub fn sha256_bytes_hex(data: &[u8]) -> String {
    let mut hasher = Sha256Hasher::new();
    hasher.update(data);
    hasher.finalize_hex()
}

/// Computes lowercase hex SHA-1 digest of `data` (FIPS 180-4, pure `std`).
pub fn sha1_bytes_hex(data: &[u8]) -> String {
    let mut h: [u32; 5] = [
        0x6745_2301,
        0xEFCD_AB89,
        0x98BA_DCFE,
        0x1032_5476,
        0xC3D2_E1F0,
    ];
    let bit_len = (data.len() as u64) * 8;
    let mut padded = Vec::with_capacity((data.len() + 9).div_ceil(64) * 64);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for block in padded.chunks_exact(64) {
        let mut w = [0u32; 80];
        for (i, chunk) in block.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, &wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5A82_7999u32),
                20..=39 => (b ^ c ^ d, 0x6ED9_EBA1u32),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDCu32),
                _ => (b ^ c ^ d, 0xCA62_C1D6u32),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }
        for (acc, val) in h.iter_mut().zip([a, b, c, d, e]) {
            *acc = acc.wrapping_add(val);
        }
    }

    let mut hex = String::with_capacity(40);
    for word in h {
        hex.push_str(&format!("{word:08x}"));
    }
    hex
}

/// Expands existing Windows 8.3 short path segments (e.g. `RUNNER~1`) to their
/// long names via `GetLongPathNameW` without resolving symlinks or NTFS junctions.
#[cfg(windows)]
pub fn expand_windows_long_path(path: &Path) -> PathBuf {
    use std::ffi::OsString;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};

    extern "system" {
        fn GetLongPathNameW(
            lpsz_short_path: *const u16,
            lpsz_long_path: *mut u16,
            cch_buffer: u32,
        ) -> u32;
    }

    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    // SAFETY: `wide` is NUL-terminated UTF-16; null buffer with size 0 queries the required length.
    let needed = unsafe { GetLongPathNameW(wide.as_ptr(), std::ptr::null_mut(), 0) };
    if needed == 0 {
        return path.to_path_buf();
    }
    let mut buf = vec![0u16; needed as usize];
    // SAFETY: `wide` is NUL-terminated UTF-16 and `buf` is allocated with `needed` u16 elements.
    let written = unsafe { GetLongPathNameW(wide.as_ptr(), buf.as_mut_ptr(), needed) };
    if written == 0 || written >= needed {
        return path.to_path_buf();
    }
    PathBuf::from(OsString::from_wide(&buf[..written as usize]))
}

/// Non-Windows no-op counterpart of `expand_windows_long_path`.
#[cfg(not(windows))]
pub fn expand_windows_long_path(path: &Path) -> PathBuf {
    path.to_path_buf()
}

#[cfg(all(test, windows))]
pub(crate) fn to_short_path(path: &Path) -> Option<PathBuf> {
    use std::ffi::OsString;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};

    extern "system" {
        fn GetShortPathNameW(
            lpsz_long_path: *const u16,
            lpsz_short_path: *mut u16,
            cch_buffer: u32,
        ) -> u32;
    }

    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    // SAFETY: `wide` is NUL-terminated UTF-16; null buffer queries required length.
    let needed = unsafe { GetShortPathNameW(wide.as_ptr(), std::ptr::null_mut(), 0) };
    if needed == 0 {
        return None;
    }
    let mut buf = vec![0u16; needed as usize];
    // SAFETY: `wide` is NUL-terminated UTF-16 and `buf` has `needed` elements.
    let written = unsafe { GetShortPathNameW(wide.as_ptr(), buf.as_mut_ptr(), needed) };
    if written == 0 || written >= needed {
        return None;
    }
    Some(PathBuf::from(OsString::from_wide(&buf[..written as usize])))
}

pub fn normalize_abs_path_str(p: &Path) -> String {
    let mut s = p.to_string_lossy().into_owned();
    #[cfg(windows)]
    {
        if let Some(rest) = s.strip_prefix("\\\\?\\UNC\\") {
            s = format!("\\\\{rest}");
        } else if let Some(rest) = s.strip_prefix("\\\\?\\") {
            s = rest.to_string();
        } else if let Some(rest) = s.strip_prefix("\\??\\") {
            s = rest.to_string();
        }
        s = s.replace('/', "\\");
    }
    let is_win_root = cfg!(windows)
        && s.len() == 3
        && s.as_bytes()[0].is_ascii_alphabetic()
        && s.as_bytes()[1] == b':'
        && (s.as_bytes()[2] == b'\\' || s.as_bytes()[2] == b'/');
    if s != "/" && !is_win_root {
        while s.ends_with('\\') || s.ends_with('/') {
            s.pop();
        }
    }
    #[cfg(windows)]
    {
        if s.len() >= 2 && s.as_bytes()[0].is_ascii_lowercase() && s.as_bytes()[1] == b':' {
            let upper = (s.as_bytes()[0] as char).to_ascii_uppercase();
            s = format!("{upper}{}", &s[1..]);
        }
    }
    s
}

pub fn assert_regular_dir_or_missing(dir_path: &Path, label: &str) -> Result<(), B3Error> {
    match fs::symlink_metadata(dir_path) {
        Ok(meta) => {
            if is_reparse_or_symlink_meta(&meta) {
                let desc = if label.is_empty() {
                    String::new()
                } else {
                    format!(" {label}")
                };
                return Err(fail(
                    format!(
                        "refusing to traverse link directory{desc}: {}",
                        dir_path.display()
                    ),
                    1,
                ));
            }
            if !meta.is_dir() {
                let desc = if label.is_empty() {
                    " directory".to_string()
                } else {
                    format!(" {label}")
                };
                return Err(fail(
                    format!(
                        "existing non-directory path blocks{desc}: {}",
                        dir_path.display()
                    ),
                    1,
                ));
            }
            Ok(())
        }
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        Err(e) => Err(fail(
            format!("cannot inspect directory {}: {e}", dir_path.display()),
            1,
        )),
    }
}

pub fn assert_regular_file_or_missing(file_path: &Path, label: &str) -> Result<(), B3Error> {
    match fs::symlink_metadata(file_path) {
        Ok(meta) => {
            if is_reparse_or_symlink_meta(&meta) {
                let desc = if label.is_empty() {
                    file_path.display().to_string()
                } else {
                    label.to_string()
                };
                return Err(fail(
                    format!("existing link blocks {desc}: {}", file_path.display()),
                    1,
                ));
            }
            if !meta.is_file() {
                let desc = if label.is_empty() {
                    file_path.display().to_string()
                } else {
                    label.to_string()
                };
                return Err(fail(
                    format!(
                        "existing non-file path blocks {desc}: {}",
                        file_path.display()
                    ),
                    1,
                ));
            }
            Ok(())
        }
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        Err(e) => Err(fail(
            format!("cannot inspect file {}: {e}", file_path.display()),
            1,
        )),
    }
}

pub fn resolve_user_home_dir(override_home: Option<&Path>) -> PathBuf {
    if let Some(h) = override_home {
        return PathBuf::from(normalize_abs_path_str(h));
    }
    #[cfg(windows)]
    const HOME_KEYS: &[&str] = &["USERPROFILE", "HOME"];
    #[cfg(not(windows))]
    const HOME_KEYS: &[&str] = &["HOME", "USERPROFILE"];
    let home_env = HOME_KEYS
        .iter()
        .find_map(|k| std::env::var(k).ok().filter(|s| !s.trim().is_empty()))
        .unwrap_or_else(|| ".".to_string());
    PathBuf::from(normalize_abs_path_str(Path::new(home_env.trim())))
}

/// Resolves the effective user home directory with fail-closed validation
/// (rejects missing/unset, control chars, UNC/network paths, and symlink/reparse segments).
pub(crate) fn resolve_user_home_checked(override_home: Option<&Path>) -> Result<PathBuf, B3Error> {
    let cwd = std::env::current_dir().map_err(|e| {
        fail(
            format!("HOME_FAIL: cannot resolve current directory: {e}"),
            1,
        )
    })?;
    let validate = |raw: &str, src: &str, require_abs: bool| -> Result<PathBuf, B3Error> {
        let trimmed = raw.trim();
        let p = Path::new(trimmed);
        if has_control_chars(trimmed)
            || is_unc_or_network_path(trimmed, p)
            || is_windows_drive_relative(trimmed)
        {
            return Err(fail(
                format!("HOME_FAIL: unsafe {src} path (control chars, drive-relative, or UNC/network path)"),
                1,
            ));
        }
        if require_abs && !p.is_absolute() {
            return Err(fail(
                format!("HOME_FAIL: {src} path must be absolute: {trimmed}"),
                1,
            ));
        }
        if has_reparse_in_path_steps(&cwd, p) {
            return Err(fail(
                format!("HOME_FAIL: unsafe {src} path traverses symlink or reparse point"),
                1,
            ));
        }
        let resolved = resolve_unresolved_path(&cwd, trimmed);
        Ok(PathBuf::from(normalize_abs_path_str(&resolved)))
    };

    if let Some(h) = override_home {
        let s = h.to_string_lossy();
        if !s.trim().is_empty() {
            return validate(&s, "--user-home", false);
        }
    }
    #[cfg(windows)]
    const HOME_KEYS: &[&str] = &["USERPROFILE", "HOME"];
    #[cfg(not(windows))]
    const HOME_KEYS: &[&str] = &["HOME", "USERPROFILE"];
    for key in HOME_KEYS {
        if let Ok(raw) = std::env::var(key) {
            if !raw.trim().is_empty() {
                return validate(&raw, key, true);
            }
        }
    }
    Err(fail(
        "HOME_FAIL: cannot determine user home (USERPROFILE/HOME unset)",
        1,
    ))
}

pub(crate) fn format_utc_iso8601_now() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hour = rem / 3_600;
    let minute = (rem % 3_600) / 60;
    let second = rem % 60;

    // Howard Hinnant's civil-from-days algorithm
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    format!("{year:04}-{m:02}-{d:02}T{hour:02}:{minute:02}:{second:02}Z")
}

/// Resolves `b3_home_arg` (or `default_root` if empty) to a normalized directory path.
pub fn resolve_b3_home_dir(b3_home_arg: &str, default_root: &Path) -> Result<PathBuf, B3Error> {
    let raw = if !b3_home_arg.trim().is_empty() {
        let cwd = std::env::current_dir()
            .map_err(|e| fail(format!("ADAPTER_FAIL: cannot resolve cwd: {e}"), 1))?;
        let abs = resolve_unresolved_path(&cwd, b3_home_arg.trim());
        normalize_abs_path_str(&abs)
    } else {
        normalize_abs_path_str(default_root)
    };
    let cand = PathBuf::from(&raw);
    if !cand.is_dir() {
        return Err(fail(
            format!("B3Home directory not found: {raw} (pass --b3-home <dir> or set B3_HOME)"),
            1,
        ));
    }
    Ok(PathBuf::from(normalize_abs_path_str(&cand)))
}

fn is_b3_checkout_dir(dir: &Path) -> bool {
    dir.join("skills").is_dir() && dir.join("commands").is_dir() && dir.join("AGENTS.md").is_file()
}

fn is_valid_b3_target_dir(dir: &Path) -> bool {
    dir.is_dir() && (dir.join("skills").is_dir() || dir.join("workflows").join("ship.md").is_file())
}

pub(crate) fn sanitize_pointer_diag(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let has_unsafe_char = trimmed.chars().any(|c| {
        c.is_control()
            || matches!(
                c,
                '\u{061C}'
                    | '\u{200E}'
                    | '\u{200F}'
                    | '\u{202A}'..='\u{202E}'
                    | '\u{2066}'..='\u{2069}'
                    | '\u{E0000}'..='\u{E007F}'
                    | '='
                    | '@'
                    | '?'
                    | '#'
            )
    });
    let p = Path::new(trimmed);
    let safe_local_abs = !has_unsafe_char
        && !trimmed.contains("://")
        && p.is_absolute()
        && !is_unc_or_network_path(trimmed, p);
    if !safe_local_abs {
        return "<redacted invalid pointer content>".to_string();
    }
    let mut out = String::new();
    let mut truncated = false;
    for (count, c) in trimmed.chars().enumerate() {
        if count == 160 {
            truncated = true;
            break;
        }
        out.push(c);
    }
    if truncated {
        format!("{out}...")
    } else {
        out
    }
}

pub(crate) fn read_b3_home_pointer(pointer_file: &Path, base: &Path) -> Option<PathBuf> {
    if let Some(parent) = pointer_file.parent() {
        if is_reparse_or_symlink(parent) {
            return None;
        }
    }
    let meta = fs::symlink_metadata(pointer_file).ok()?;
    if is_reparse_or_symlink_meta(&meta) || !meta.is_file() || meta.len() > 4096 {
        return None;
    }
    let raw = fs::read_to_string(pointer_file).ok()?;
    let trimmed = raw.trim();
    if trimmed.is_empty() || has_control_chars(trimmed) {
        return None;
    }
    let raw_path = Path::new(trimmed);
    if !raw_path.is_absolute()
        || raw_path
            .components()
            .any(|c| matches!(c, Component::ParentDir))
        || is_unc_or_network_path(trimmed, raw_path)
    {
        return None;
    }
    let resolved = resolve_unresolved_path(base, trimmed);
    if is_unc_or_network_path(trimmed, &resolved)
        || has_reparse_in_path_steps(base, raw_path)
        || find_reparse_in_path_hierarchy(&resolved).is_some()
    {
        return None;
    }
    if is_valid_b3_target_dir(&resolved) {
        Some(PathBuf::from(normalize_abs_path_str(&resolved)))
    } else {
        None
    }
}

/// Resolves `B3_HOME` relative to `base_root` across explicit arg, env var, `.b3/home`,
/// B3 checkout `base_root`, `current_exe()` ancestors, `~/.cursor/b3-home`, and `base_root` fallback.
fn resolve_b3_home_from(explicit: &str, base_root: &Path) -> Result<PathBuf, B3Error> {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let abs_base = if base_root.is_absolute() {
        base_root.to_path_buf()
    } else {
        resolve_unresolved_path(&cwd, &base_root.to_string_lossy())
    };
    if !explicit.trim().is_empty() {
        return resolve_b3_home_dir(explicit, &abs_base);
    }
    if let Ok(env_h) = std::env::var("B3_HOME") {
        let trimmed = env_h.trim();
        if !trimmed.is_empty() {
            return resolve_b3_home_dir(trimmed, &abs_base);
        }
    }
    if let Some(p) = read_b3_home_pointer(&abs_base.join(".b3").join("home.local"), &abs_base) {
        return Ok(p);
    }
    if let Some(p) = read_b3_home_pointer(&abs_base.join(".b3").join("home"), &abs_base) {
        return Ok(p);
    }
    if is_b3_checkout_dir(&abs_base) {
        return Ok(PathBuf::from(normalize_abs_path_str(&abs_base)));
    }
    if let Ok(exe) = std::env::current_exe() {
        for anc in exe.ancestors().skip(1).take(4) {
            if is_b3_checkout_dir(anc) {
                return Ok(PathBuf::from(normalize_abs_path_str(anc)));
            }
        }
    }
    if let Ok(user_home) = resolve_user_home_checked(None) {
        if let Some(p) =
            read_b3_home_pointer(&user_home.join(".cursor").join("b3-home"), &user_home)
        {
            return Ok(p);
        }
    }
    Ok(PathBuf::from(normalize_abs_path_str(&abs_base)))
}

/// Resolves `B3_HOME` across explicit arg, env var, project `.b3/home`, B3 checkout CWD,
/// `current_exe()` ancestors, `~/.cursor/b3-home`, and CWD fallback.
pub fn resolve_b3_home_auto(explicit: &str) -> Result<PathBuf, B3Error> {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    resolve_b3_home_from(explicit, &cwd)
}

/// Resolves canonical `B3_HOME` for an explicit product repository/worktree root.
pub fn resolve_b3_home_for_repo(repo_root: &Path) -> Result<PathBuf, B3Error> {
    let resolved = resolve_b3_home_from("", repo_root)?;
    if !is_valid_b3_target_dir(&resolved) {
        let mut pointer_hint = String::new();
        let b3_dir = repo_root.join(".b3");
        if !is_reparse_or_symlink(&b3_dir) {
            for rel in [".b3/home.local", ".b3/home"] {
                let p = repo_root.join(rel);
                if let Ok(meta) = fs::symlink_metadata(&p) {
                    if !is_reparse_or_symlink_meta(&meta) && meta.is_file() && meta.len() <= 4096 {
                        if let Ok(raw) = fs::read_to_string(&p) {
                            let safe = sanitize_pointer_diag(&raw);
                            if !safe.is_empty() {
                                pointer_hint =
                                    format!("; {rel} points to invalid or missing path '{safe}'");
                                break;
                            }
                        }
                    }
                }
            }
        }
        return Err(fail(
            format!(
                "B3Home directory invalid or missing: {}{pointer_hint} (pass --b3-home <dir>, set B3_HOME, or update .b3/home.local)",
                resolved.display()
            ),
            1,
        ));
    }
    Ok(resolved)
}

/// Resolves `--repo-root` for `b3 sync` and `b3 context measure`, preserving `"."`
/// when `explicit` is provided or CWD has B3 layout, and falling back to
/// `resolve_b3_home_auto("")` when omitted outside a B3 layout.
pub fn resolve_b3_repo_root_auto(repo_root_raw: &str) -> Result<PathBuf, B3Error> {
    let trimmed = repo_root_raw.trim();
    if !trimmed.is_empty() {
        return normalize_repo_root(trimmed);
    }
    let cwd = normalize_repo_root(".")?;
    let has_b3_layout = cwd.join("skills").is_dir()
        || (cwd.join("AGENTS.md").is_file()
            && !cwd.join(".b3").join("home").is_file()
            && !cwd.join(".b3").join("home.local").is_file());
    if has_b3_layout {
        return Ok(cwd);
    }
    resolve_b3_home_auto("")
}

#[cfg(all(test, windows))]
mod tests {
    use super::{expand_windows_long_path, to_short_path};
    use std::fs;
    use std::process::Command;

    #[test]
    fn expand_windows_long_path_expands_83_and_preserves_junctions() {
        let root = std::env::temp_dir().join(format!("b3-fs-longpath-{}", std::process::id()));
        if root.exists() {
            let _ = fs::remove_dir_all(&root);
        }
        let long_dir = root.join("long_directory_name_test");
        let target_dir = root.join("junction_target_dir");
        let junction_dir = root.join("junction_link");
        fs::create_dir_all(&long_dir).expect("create long dir");
        fs::create_dir_all(&target_dir).expect("create target dir");

        let mklink = Command::new("cmd")
            .args([
                "/d",
                "/c",
                "mklink",
                "/J",
                &junction_dir.to_string_lossy(),
                &target_dir.to_string_lossy(),
            ])
            .output()
            .expect("run mklink /J");
        assert!(mklink.status.success(), "mklink /J failed");

        let junc_expanded = expand_windows_long_path(&junction_dir);
        assert_eq!(
            junc_expanded.file_name().and_then(|n| n.to_str()),
            Some("junction_link"),
            "GetLongPathNameW must not dereference NTFS junctions: {junc_expanded:?}"
        );

        let expected_long = expand_windows_long_path(&long_dir);
        assert_eq!(
            expected_long.file_name().and_then(|n| n.to_str()),
            Some("long_directory_name_test")
        );
        if let Some(short_path) = to_short_path(&long_dir) {
            let from_short = expand_windows_long_path(&short_path);
            assert_eq!(
                from_short.to_string_lossy().to_ascii_lowercase(),
                expected_long.to_string_lossy().to_ascii_lowercase()
            );
            assert_eq!(
                from_short.file_name().and_then(|n| n.to_str()),
                Some("long_directory_name_test")
            );
        }

        let _ = fs::remove_dir(&junction_dir);
        let _ = fs::remove_dir_all(&root);
    }
}

#[cfg(all(test, unix))]
mod unix_tests {
    use super::{find_reparse_in_path_hierarchy, normalize_logical_path};
    use std::fs;

    struct EnvRestore {
        key: &'static str,
        prev: Option<std::ffi::OsString>,
    }

    impl Drop for EnvRestore {
        fn drop(&mut self) {
            match &self.prev {
                Some(v) => std::env::set_var(self.key, v),
                None => std::env::remove_var(self.key),
            }
        }
    }

    #[test]
    fn normalize_logical_path_detects_pwd_symlink_without_b3_logical_pwd() {
        let cwd = std::env::current_dir().expect("cwd");
        let root = std::env::temp_dir().join(format!("b3-fs-pwd-sym-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("create temp dir");
        let sym_cwd = root.join("sym_cwd");
        std::os::unix::fs::symlink(&cwd, &sym_cwd).expect("create symlink");

        let _g_b3 = EnvRestore {
            key: "B3_LOGICAL_PWD",
            prev: std::env::var_os("B3_LOGICAL_PWD"),
        };
        let _g_pwd = EnvRestore {
            key: "PWD",
            prev: std::env::var_os("PWD"),
        };
        std::env::remove_var("B3_LOGICAL_PWD");
        std::env::set_var("PWD", &sym_cwd);

        let resolved = normalize_logical_path(".").expect("normalize_logical_path");
        assert_eq!(resolved, sym_cwd);
        assert!(
            find_reparse_in_path_hierarchy(&resolved).is_some(),
            "expected symlinked PWD {resolved:?} to trigger reparse hierarchy detection"
        );

        let _ = fs::remove_dir_all(&root);
    }
}

#[cfg(test)]
mod common_tests {
    use super::{is_valid_task_id, reject_literal_comma_csv};
    use std::fs;

    #[test]
    fn sec7_is_valid_task_id_rejects_dot_segments() {
        assert!(!is_valid_task_id(""));
        assert!(!is_valid_task_id("."));
        assert!(!is_valid_task_id(".."));
        assert!(!is_valid_task_id("..."));
        assert!(is_valid_task_id("T001"));
        assert!(is_valid_task_id("task.1_a-b"));
    }

    #[test]
    fn reject_literal_comma_csv_bounds_probing_to_bases() {
        let root = std::env::temp_dir().join(format!(
            "b3-fs-comma-bounds-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let base = root.join("base");
        let outside = root.join("outside");
        fs::create_dir_all(base.join("src")).unwrap();
        fs::create_dir_all(&outside).unwrap();
        fs::write(base.join("src/a,b.rs"), "in base\n").unwrap();
        fs::write(outside.join("x,y.rs"), "outside\n").unwrap();

        // In-base comma path is rejected.
        let err = reject_literal_comma_csv("src/a,b.rs", &[base.as_path()], &[], "ERR")
            .expect_err("in-base comma path must fail");
        assert!(
            err.message.contains("unsupported comma path"),
            "{}",
            err.message
        );

        // Root-relative path without drive letter (e.g. "/dir/x,y.rs") and Windows drive-relative
        // ("C:x,y.rs") must never probe outside `bases`.
        assert!(reject_literal_comma_csv(
            "/nonexistent_root/x,y.rs",
            &[base.as_path()],
            &[],
            "ERR"
        )
        .is_ok());
        let outside_no_drive = outside
            .to_string_lossy()
            .replace('\\', "/")
            .trim_start_matches(|c: char| c.is_ascii_alphabetic())
            .trim_start_matches(':')
            .to_string();
        if outside_no_drive.starts_with('/') {
            let root_rel = format!("{outside_no_drive}/x,y.rs");
            assert!(
                reject_literal_comma_csv(&root_rel, &[base.as_path()], &[], "ERR").is_ok(),
                "root-relative path outside base must not be probed: {root_rel}"
            );
        }
        let colon_known = ["C:x,y.rs".to_string()];
        assert!(
            reject_literal_comma_csv("C:x,y.rs", &[base.as_path()], &colon_known, "ERR").is_ok(),
            "drive-relative path must not probe cwd or match via colon-bearing rel"
        );
        let base_slash = base.to_string_lossy().replace('\\', "/");
        let abs_with_colon_rel = format!("{base_slash}/C:x,y.rs");
        assert!(
            reject_literal_comma_csv(&abs_with_colon_rel, &[base.as_path()], &colon_known, "ERR")
                .is_ok(),
            "abs path whose repo-relative suffix contains ':' must not probe or match: {abs_with_colon_rel}"
        );
        // Positive control: safe in-base known_comma_paths still rejects even if file does not exist on disk.
        let safe_known = ["src/known,only.rs".to_string()];
        let known_err =
            reject_literal_comma_csv("src/known,only.rs", &[base.as_path()], &safe_known, "ERR")
                .expect_err("safe in-base known comma path must fail");
        assert!(
            known_err.message.contains("unsupported comma path"),
            "{}",
            known_err.message
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn ia01_convert_to_wave_paths_dynamic_routes_and_list_wrappers() {
        use super::convert_to_wave_paths;

        // Multi-item dynamic-route CSV must NOT strip outer `[` / `]` across separate items.
        let multi = convert_to_wave_paths("[id],[slug]", false, false, "WAVE_FAIL").unwrap();
        assert_eq!(multi.paths, vec!["[id]", "[slug]"]);
        assert!(!multi.explicit_empty);

        let mixed =
            convert_to_wave_paths("[id]/page.tsx,[slug]", false, false, "WAVE_FAIL").unwrap();
        assert_eq!(mixed.paths, vec!["[id]/page.tsx", "[slug]"]);

        // Explicitly wrapped CLI lists strip exactly one balanced outer bracket pair.
        let wrapped_dyn =
            convert_to_wave_paths("[[id],[slug]]", false, false, "WAVE_FAIL").unwrap();
        assert_eq!(wrapped_dyn.paths, vec!["[id]", "[slug]"]);

        let wrapped_std =
            convert_to_wave_paths("[src/a.rs,src/b.rs]", false, false, "WAVE_FAIL").unwrap();
        assert_eq!(wrapped_std.paths, vec!["src/a.rs", "src/b.rs"]);

        // CLI list-wrapper grammar parity with PR D (`split_path_csv_checked` / `plan.rs`):
        // bare single bracketed tokens unwrap one balanced pair; `./`-prefixed and trailing-slash
        // forms name standalone root-level dynamic-route directories unambiguously.
        assert_eq!(
            convert_to_wave_paths("[id]", false, false, "WAVE_FAIL")
                .unwrap()
                .paths,
            vec!["id"]
        );
        assert_eq!(
            convert_to_wave_paths("[...slug]", false, false, "WAVE_FAIL")
                .unwrap()
                .paths,
            vec!["...slug"]
        );
        assert_eq!(
            convert_to_wave_paths("[[...slug]]", false, false, "WAVE_FAIL")
                .unwrap()
                .paths,
            vec!["[...slug]"]
        );
        assert_eq!(
            convert_to_wave_paths("./[id]", false, false, "WAVE_FAIL")
                .unwrap()
                .paths,
            vec!["[id]"]
        );
        assert_eq!(
            convert_to_wave_paths("./[...slug]", false, false, "WAVE_FAIL")
                .unwrap()
                .paths,
            vec!["[...slug]"]
        );
        assert!(
            convert_to_wave_paths("././[...slug]", false, false, "WAVE_FAIL").is_err(),
            "internal /./ segment must remain rejected"
        );
        assert_eq!(
            convert_to_wave_paths("./[[...slug]]", false, false, "WAVE_FAIL")
                .unwrap()
                .paths,
            vec!["[[...slug]]"]
        );
        assert_eq!(
            convert_to_wave_paths("[id]/", false, false, "WAVE_FAIL")
                .unwrap()
                .paths,
            vec!["[id]"]
        );

        // Nested dynamic-route paths remain untouched.
        let nested = convert_to_wave_paths(
            "src/app/[id]/page.tsx,src/app/[...slug]/page.tsx,src/app/[[...slug]]/page.tsx",
            false,
            false,
            "WAVE_FAIL",
        )
        .unwrap();
        assert_eq!(
            nested.paths,
            vec![
                "src/app/[id]/page.tsx",
                "src/app/[...slug]/page.tsx",
                "src/app/[[...slug]]/page.tsx"
            ]
        );

        // Empty lists and `none`.
        let empty = convert_to_wave_paths("", false, false, "WAVE_FAIL").unwrap();
        assert!(empty.paths.is_empty() && !empty.explicit_empty);
        for tok in ["[]", "none"] {
            let parsed = convert_to_wave_paths(tok, false, false, "WAVE_FAIL").unwrap();
            assert!(parsed.paths.is_empty() && parsed.explicit_empty, "{tok}");
        }
    }
}
