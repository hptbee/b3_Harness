//! Deterministic dependency-applicability witness and selective-invalidation helpers (Option C: C2/C3).
//!
//! Kept separate from `src/guard/scope.rs` and `src/guard/inventory.rs` so `adaptive_policy_sha256`
//! remains cryptographically faithful to v2.9.10. All proof checks fail closed to `unknown:<reason>`
//! whenever dependency closure cannot be established deterministically from committed Git trees.

use crate::error::B3Error;
use crate::fs::sha256_bytes_hex;
use crate::git::run_git;
use crate::guard::scope::{is_behavioral_instruction_path, test_contract_path};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::path::Path;

pub const WITNESS_VERSION: &str = "v1";
const MAX_RUST_SOURCE_BYTES: usize = 2 * 1024 * 1024;
const MAX_CLOSURE_FILES: usize = 512;
const MAX_USE_TREE_DEPTH: usize = 32;
const MAX_USE_TREE_PATHS: usize = 2048;
const MAX_DELTA_RS_INSPECT: usize = 128;

fn fail(msg: impl Into<String>, code: i32) -> B3Error {
    B3Error::new(msg, code)
}

fn is_hex40(s: &str) -> bool {
    s.len() == 40
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

#[derive(Debug, Default, Clone)]
pub struct DeltaFacts {
    pub changed_paths: BTreeSet<String>,
    pub has_delete_or_rename: bool,
    pub has_manifest_or_build: bool,
    pub has_shared_contract: bool,
    pub has_behavioral_instruction: bool,
    pub has_crate_root_change: bool,
    pub has_macro_or_external_impl: bool,
    pub changed_non_rs_paths: Vec<String>,
}

/// Inspects exact file-level delta between two committed snapshots via `git diff --raw --no-renames -z`.
pub fn inspect_git_delta_between(
    repo_root: &Path,
    old_commit: &str,
    new_commit: &str,
) -> Result<DeltaFacts, B3Error> {
    if !is_hex40(old_commit) || !is_hex40(new_commit) {
        return Err(fail(
            "LEDGER_FAIL: inspect_git_delta_between requires 40-char commit SHAs",
            1,
        ));
    }
    let out = run_git(
        repo_root,
        &[
            "diff",
            "--raw",
            "--no-renames",
            "-z",
            old_commit,
            new_commit,
            "--",
        ],
        &[] as &[(&str, &str)],
        None,
    )?;
    if out.exit_code != 0 {
        return Err(fail(
            format!(
                "LEDGER_FAIL: failed to inspect git delta {}..{}: {}",
                old_commit,
                new_commit,
                String::from_utf8_lossy(&out.stderr).trim()
            ),
            1,
        ));
    }
    let mut facts = DeltaFacts::default();
    let mut changed_rs_paths: Vec<(String, bool)> = Vec::new();
    let fields: Vec<&[u8]> = out.stdout.split(|&b| b == 0).collect();
    let mut i = 0usize;
    while i + 1 < fields.len() {
        let meta = String::from_utf8_lossy(fields[i]);
        let path_bytes = fields[i + 1];
        i += 2;
        if meta.is_empty() || path_bytes.is_empty() {
            continue;
        }
        let status_tok = meta.split_whitespace().last().unwrap_or("");
        let path = String::from_utf8_lossy(path_bytes).replace('\\', "/");
        // Fail closed on delete, rename, copy, typechange (symlink/submodule), or any unknown status.
        if !matches!(status_tok, "A" | "M") {
            facts.has_delete_or_rename = true;
        }
        let low = path.to_ascii_lowercase();
        if crate::guard::verify::is_dependency_or_config_manifest(&path)
            || low == "build.rs"
            || low.ends_with("/build.rs")
        {
            facts.has_manifest_or_build = true;
        }
        if test_contract_path(&path) {
            facts.has_shared_contract = true;
        }
        if is_behavioral_instruction_path(&path) {
            facts.has_behavioral_instruction = true;
        }
        if path == "src/lib.rs" || path == "src/main.rs" {
            facts.has_crate_root_change = true;
        }
        if low.ends_with(".rs") {
            changed_rs_paths.push((path.clone(), status_tok == "M"));
        } else {
            facts.changed_non_rs_paths.push(path.clone());
        }
        facts.changed_paths.insert(path);
    }
    facts.changed_non_rs_paths.sort();
    facts.changed_non_rs_paths.dedup();
    changed_rs_paths.sort();
    changed_rs_paths.dedup();

    // Check changed Rust files in both old (when modified) and new snapshots for global-impact definitions
    // (`#[macro_export]`, `#[macro_use]`, `macro_rules!`, or cross-module `impl` on a type not
    // declared in that file) which can affect consumers without a direct path import.
    if !facts.has_delete_or_rename
        && !facts.has_manifest_or_build
        && !facts.has_shared_contract
        && !facts.has_behavioral_instruction
    {
        if changed_rs_paths.len() > MAX_DELTA_RS_INSPECT {
            facts.has_macro_or_external_impl = true;
        } else {
            'outer: for (rs_path, is_modified) in &changed_rs_paths {
                let revs_mod = [old_commit, new_commit];
                let revs_add = [new_commit];
                let revs: &[&str] = if *is_modified { &revs_mod } else { &revs_add };
                for rev in revs {
                    let spec = format!("{rev}:{rs_path}");
                    let blob = run_git(
                        repo_root,
                        &["cat-file", "blob", &spec],
                        &[] as &[(&str, &str)],
                        None,
                    )?;
                    if blob.exit_code != 0 {
                        // Fail closed when an expected `.rs` blob cannot be read (SEC-07/R9).
                        facts.has_macro_or_external_impl = true;
                        break 'outer;
                    }
                    if blob.stdout.len() > MAX_RUST_SOURCE_BYTES {
                        facts.has_macro_or_external_impl = true;
                        break 'outer;
                    }
                    let Ok(src) = String::from_utf8(blob.stdout) else {
                        facts.has_macro_or_external_impl = true;
                        break 'outer;
                    };
                    if changed_rs_has_macro_or_external_impl(&src) {
                        facts.has_macro_or_external_impl = true;
                        break 'outer;
                    }
                }
            }
        }
    }

    Ok(facts)
}

/// Returns `true` (fail closed) if a changed `.rs` file cannot be tokenized cleanly, defines
/// `macro_rules!` / `#[macro_export]` / `#[macro_use]`, or defines an `impl` targeting a type
/// not unambiguously declared at top level (`brace_depth == 0`, non-`#[cfg]`, non-imported) in the same file.
fn changed_rs_has_macro_or_external_impl(src: &str) -> bool {
    let Ok(toks) = tokenize_rust(src) else {
        return true;
    };
    let len = toks.len();
    let mut local_types: HashSet<String> = HashSet::new();
    let mut imported_idents: HashSet<String> = HashSet::new();
    let mut has_glob_use = false;
    let mut brace_depth = 0usize;
    let mut pending_cfg = false;
    let mut i = 0usize;
    while i < len {
        match &toks[i] {
            Tok::Punct('#') => {
                let mut j = i + 1;
                if j < len && toks[j] == Tok::Punct('!') {
                    j += 1;
                }
                if j < len && toks[j] == Tok::Punct('[') {
                    let mut depth = 1usize;
                    j += 1;
                    while j < len && depth > 0 {
                        match &toks[j] {
                            Tok::Punct('[') => depth += 1,
                            Tok::Punct(']') => depth -= 1,
                            Tok::Ident(id) if id == "cfg" || id == "cfg_attr" => {
                                pending_cfg = true;
                            }
                            _ => {}
                        }
                        j += 1;
                    }
                    i = j;
                    continue;
                }
                i += 1;
            }
            Tok::Punct('{') => {
                brace_depth += 1;
                pending_cfg = false;
                i += 1;
            }
            Tok::Punct('}') => {
                brace_depth = brace_depth.saturating_sub(1);
                pending_cfg = false;
                i += 1;
            }
            Tok::Punct(';') => {
                pending_cfg = false;
                i += 1;
            }
            Tok::Ident(id) if id == "use" => {
                // Collect every identifier imported by a `use` item (and detect glob `*`).
                let mut j = i + 1;
                while j < len && toks[j] != Tok::Punct(';') {
                    if toks[j] == Tok::Punct('*') {
                        has_glob_use = true;
                    } else if let Tok::Ident(ref name) = toks[j] {
                        if !matches!(name.as_str(), "crate" | "super" | "self" | "as") {
                            imported_idents.insert(name.clone());
                        }
                    }
                    j += 1;
                }
                pending_cfg = false;
                i = j.saturating_add(1);
            }
            Tok::Ident(id)
                if brace_depth == 0
                    && !pending_cfg
                    && matches!(id.as_str(), "struct" | "enum" | "union" | "trait")
                    && i + 1 < len =>
            {
                if let Tok::Ident(ref name) = toks[i + 1] {
                    local_types.insert(name.clone());
                }
                i += 1;
            }
            _ => i += 1,
        }
    }
    if has_glob_use {
        local_types.clear();
    } else {
        for imp in &imported_idents {
            local_types.remove(imp);
        }
    }

    i = 0;
    while i < len {
        match &toks[i] {
            Tok::Punct('#') => {
                // Scan balanced `[...]` attribute for `macro_export` or `macro_use`.
                let mut j = i + 1;
                if j < len && toks[j] == Tok::Punct('!') {
                    j += 1;
                }
                if j < len && toks[j] == Tok::Punct('[') {
                    let mut depth = 1usize;
                    j += 1;
                    while j < len && depth > 0 {
                        match &toks[j] {
                            Tok::Punct('[') => depth += 1,
                            Tok::Punct(']') => depth -= 1,
                            Tok::Ident(id) if id == "macro_export" || id == "macro_use" => {
                                return true;
                            }
                            _ => {}
                        }
                        j += 1;
                    }
                    i = j;
                    continue;
                }
                i += 1;
            }
            Tok::Ident(id)
                if id == "extern"
                    && i + 1 < len
                    && matches!(&toks[i + 1], Tok::Ident(kw) if kw == "crate") =>
            {
                return true;
            }
            Tok::Ident(id)
                if id == "macro_rules" && i + 1 < len && toks[i + 1] == Tok::Punct('!') =>
            {
                return true;
            }
            Tok::Ident(id) if id == "impl" => {
                // Walk impl header up to `{` or `;` to locate the target type.
                let mut j = i + 1;
                // Collect generic type parameter names in `<...>` after `impl` so `impl<Foo> T for Foo`
                // cannot shadow a local `struct Foo` and masquerade as an inherent/local impl (SEC-01).
                let mut impl_generic_params: HashSet<&str> = HashSet::new();
                if j < len && toks[j] == Tok::Punct('<') {
                    let mut angle = 1usize;
                    j += 1;
                    while j < len && angle > 0 {
                        match &toks[j] {
                            Tok::Punct('<') => angle += 1,
                            Tok::Punct('>') => angle -= 1,
                            Tok::Ident(param) => {
                                impl_generic_params.insert(param.as_str());
                            }
                            _ => {}
                        }
                        j += 1;
                    }
                }
                // Find the target type slice: after `for` (trait impl) if present at angle=0, else start of type.
                let header_start = j;
                let mut target_start = header_start;
                let mut angle = 0usize;
                let mut header_end = len;
                while j < len {
                    match &toks[j] {
                        Tok::Punct('<') => angle += 1,
                        Tok::Punct('>') => angle = angle.saturating_sub(1),
                        Tok::Punct('{') | Tok::Punct(';') if angle == 0 => {
                            header_end = j;
                            break;
                        }
                        Tok::Ident(w) if w == "where" && angle == 0 => {
                            header_end = j;
                            break;
                        }
                        Tok::Ident(w) if w == "for" && angle == 0 => {
                            target_start = j + 1;
                        }
                        _ => {}
                    }
                    j += 1;
                }
                // Inspect the target type tokens `[target_start..header_end]`.
                // If it contains `::` (qualified external type) or a head identifier not in `local_types`,
                // fail closed as a potential cross-module / blanket impl.
                let mut k = target_start;
                while k < header_end && matches!(toks[k], Tok::Punct('&') | Tok::Ident(_)) {
                    if let Tok::Ident(ref kw) = toks[k] {
                        if kw == "mut" || kw == "dyn" {
                            k += 1;
                            continue;
                        }
                    } else {
                        k += 1;
                        continue;
                    }
                    break;
                }
                if k >= header_end {
                    return true;
                }
                if k + 1 < header_end && toks[k + 1] == Tok::ColonColon {
                    return true;
                }
                match &toks[k] {
                    Tok::Ident(ty_name)
                        if local_types.contains(ty_name)
                            && !impl_generic_params.contains(ty_name.as_str()) => {}
                    _ => return true,
                }
                i = header_end.saturating_add(1);
            }
            _ => i += 1,
        }
    }
    false
}

#[derive(Debug, Clone)]
pub struct SnapshotWitnessBundle {
    pub snapshot_sha: String,
    pub unit_witnesses: BTreeMap<String, String>,
    pub witness_sha256: String,
    pub rust_closures: HashMap<String, Vec<String>>,
    pub rust_string_literals: HashMap<String, (bool, Vec<String>)>,
}

pub fn serialize_unit_witnesses(map: &BTreeMap<String, String>) -> String {
    if map.is_empty() {
        return "none".to_string();
    }
    map.iter()
        .map(|(uid, w)| format!("{uid}:{w}"))
        .collect::<Vec<_>>()
        .join(";")
}

pub fn parse_unit_witnesses(raw: &str) -> Result<BTreeMap<String, String>, String> {
    let trim = raw.trim();
    if trim.is_empty() {
        return Err("empty reconcile_unit_witnesses".to_string());
    }
    if trim == "none" {
        return Ok(BTreeMap::new());
    }
    let mut out = BTreeMap::new();
    for part in trim.split(';') {
        let seg = part.trim();
        let Some((uid, rest)) = seg.split_once(':') else {
            return Err(format!("malformed witness entry '{seg}'"));
        };
        if uid.is_empty()
            || !uid
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        {
            return Err(format!("invalid witness unit_id '{uid}'"));
        }
        let Some((kind, detail)) = rest.split_once(':') else {
            return Err(format!("malformed witness value '{rest}'"));
        };
        match kind {
            "pure_doc" | "rust_module" => {
                if detail.len() != 64
                    || !detail
                        .bytes()
                        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
                {
                    return Err(format!("invalid witness digest for {uid}"));
                }
            }
            "unknown" => {
                if detail.is_empty()
                    || !detail
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
                {
                    return Err(format!("invalid unknown witness reason for {uid}"));
                }
            }
            _ => return Err(format!("unsupported witness kind '{kind}' for {uid}")),
        }
        if out.insert(uid.to_string(), rest.to_string()).is_some() {
            return Err(format!("duplicate witness unit_id '{uid}'"));
        }
    }
    Ok(out)
}

pub fn compute_witness_sha256(
    snapshot_sha: &str,
    unit_witnesses: &BTreeMap<String, String>,
    unit_files_and_hashes: &[(String, String, String)],
) -> String {
    let mut sorted_units = unit_files_and_hashes.to_vec();
    sorted_units.sort_by(|a, b| a.0.cmp(&b.0));
    let mut payload = format!(
        "b3-reconcile-dep-witness-{WITNESS_VERSION}\n{snapshot_sha}\n{}\n",
        serialize_unit_witnesses(unit_witnesses)
    );
    for (uid, files_csv, tree_hash) in sorted_units {
        // Length-prefix `files_csv` to eliminate delimiter ambiguity on arbitrary POSIX paths.
        payload.push_str(&format!(
            "{uid}|{}:{files_csv}|{tree_hash}\n",
            files_csv.len()
        ));
    }
    sha256_bytes_hex(payload.as_bytes())
}

fn is_pure_doc_path(rel_path: &str) -> bool {
    let low = rel_path.to_ascii_lowercase();
    let doc_ext = [".md", ".mdx", ".txt", ".rst", ".adoc"]
        .iter()
        .any(|ext| low.ends_with(ext));
    doc_ext
        && !is_behavioral_instruction_path(rel_path)
        && !test_contract_path(rel_path)
        && !crate::fs::test_test_path(rel_path)
        && !crate::guard::verify::is_dependency_or_config_manifest(rel_path)
}

struct CommittedTree {
    blobs: BTreeMap<String, String>,
    non_regular_paths: HashSet<String>,
    cache: HashMap<String, Option<String>>,
    scan_cache: HashMap<String, RustScanResult>,
    remap_cache: HashMap<String, Option<&'static str>>,
    crate_info: CrateEligibility,
}

#[derive(Debug, Clone)]
enum CrateEligibility {
    SingleCrate { pkg_idents: Vec<String> },
    Ineligible(&'static str),
}

impl CommittedTree {
    fn load(repo_root: &Path, commit_sha: &str) -> Result<Self, B3Error> {
        if !is_hex40(commit_sha) {
            return Err(fail(
                "LEDGER_FAIL: CommittedTree::load requires a 40-char commit SHA",
                1,
            ));
        }
        let out = run_git(
            repo_root,
            &["ls-tree", "-r", "-z", commit_sha],
            &[] as &[(&str, &str)],
            None,
        )?;
        if out.exit_code != 0 {
            return Err(fail(
                format!(
                    "LEDGER_FAIL: failed to list tree for {commit_sha}: {}",
                    String::from_utf8_lossy(&out.stderr).trim()
                ),
                1,
            ));
        }
        let mut blobs = BTreeMap::new();
        let mut non_regular_paths = HashSet::new();
        for rec in out.stdout.split(|&b| b == 0) {
            if rec.is_empty() {
                continue;
            }
            let Some(tab) = rec.iter().position(|&b| b == b'\t') else {
                continue;
            };
            let head = String::from_utf8_lossy(&rec[..tab]);
            let path = String::from_utf8_lossy(&rec[tab + 1..]).replace('\\', "/");
            let mut parts = head.split_whitespace();
            let mode = parts.next().unwrap_or("");
            let kind = parts.next().unwrap_or("");
            let oid = parts.next().unwrap_or("");
            if mode == "120000" || mode == "160000" {
                non_regular_paths.insert(path);
            } else if kind == "blob" && oid.len() == 40 {
                blobs.insert(path, oid.to_string());
            }
        }
        let mut tree = Self {
            blobs,
            non_regular_paths,
            cache: HashMap::new(),
            scan_cache: HashMap::new(),
            remap_cache: HashMap::new(),
            crate_info: CrateEligibility::Ineligible("no_cargo_crate_root"),
        };
        tree.crate_info = tree.detect_crate_eligibility(repo_root, commit_sha);
        Ok(tree)
    }

    fn read_blob_text(&mut self, repo_root: &Path, rel_path: &str) -> Option<String> {
        if let Some(cached) = self.cache.get(rel_path) {
            return cached.clone();
        }
        let oid = self.blobs.get(rel_path)?.clone();
        let out = run_git(
            repo_root,
            &["cat-file", "blob", &oid],
            &[] as &[(&str, &str)],
            None,
        )
        .ok()?;
        let val = if out.exit_code == 0 && out.stdout.len() <= MAX_RUST_SOURCE_BYTES {
            String::from_utf8(out.stdout).ok()
        } else {
            None
        };
        self.cache.insert(rel_path.to_string(), val.clone());
        val
    }

    fn scan_cached(
        &mut self,
        repo_root: &Path,
        rel_path: &str,
        pkg_idents: &[String],
    ) -> RustScanResult {
        if let Some(cached) = self.scan_cache.get(rel_path) {
            return cached.clone();
        }
        let res = match self.read_blob_text(repo_root, rel_path) {
            Some(src) => scan_rust_source(&src, pkg_idents),
            None => RustScanResult {
                fail_reason: Some("unreadable_rust_source"),
                ..RustScanResult::default()
            },
        };
        self.scan_cache.insert(rel_path.to_string(), res.clone());
        res
    }

    fn check_module_remap_cached(
        &mut self,
        repo_root: &Path,
        rel_path: &str,
    ) -> Option<&'static str> {
        if let Some(&cached) = self.remap_cache.get(rel_path) {
            return cached;
        }
        let res = match self.read_blob_text(repo_root, rel_path) {
            Some(src) => match file_has_module_remap_or_macro_use(&src) {
                Ok(reason) => reason,
                Err(lex_err) => Some(lex_err),
            },
            None => Some("unreadable_rust_source"),
        };
        self.remap_cache.insert(rel_path.to_string(), res);
        res
    }

    fn detect_crate_eligibility(
        &mut self,
        repo_root: &Path,
        snapshot_sha: &str,
    ) -> CrateEligibility {
        if !self.blobs.contains_key("Cargo.toml") {
            return CrateEligibility::Ineligible("no_cargo_crate_root");
        }
        if self
            .blobs
            .keys()
            .filter(|p| *p == "Cargo.toml" || p.ends_with("/Cargo.toml"))
            .count()
            > 1
        {
            return CrateEligibility::Ineligible("multiple_cargo_manifests");
        }
        if !self.blobs.contains_key("src/lib.rs") && !self.blobs.contains_key("src/main.rs") {
            return CrateEligibility::Ineligible("no_cargo_crate_root");
        }
        if self
            .blobs
            .keys()
            .chain(self.non_regular_paths.iter())
            .any(|p| p == "build.rs" || p.ends_with("/build.rs"))
        {
            return CrateEligibility::Ineligible("build_script_present");
        }
        // Fail closed if crate roots declare custom module mapping (`#[path = ...]`,
        // `#![path = ...]`, `#[cfg_attr(..., path = ...)]`), `include!(...)`, `#[macro_use]`,
        // or lexical `macro_rules!` / `#[macro_export]`.
        for root_rs in ["src/lib.rs", "src/main.rs"] {
            if self.blobs.contains_key(root_rs) {
                if let Some(reason) = self.check_module_remap_cached(repo_root, root_rs) {
                    return CrateEligibility::Ineligible(reason);
                }
            }
        }
        // SEC-03 / R7: Scan all `src/**/*.rs` files via a single NUL-delimited `git grep -a`
        // for any `#[path = ...]` / `#[cfg_attr(..., path = ...)]` that could mount a file outside
        // a module container's own directory (or inside any non-`mod.rs` file). Strictly local
        // `#[path = "helper.rs"]` inside `*/mod.rs` is already handled locally per subtree by
        // `ancestor_module_containers` + `scan_rust_source`, preserving unrelated sibling reuse.
        let grep_out = match run_git(
            repo_root,
            &[
                "grep",
                "-a",
                "-l",
                "-z",
                "-E",
                "path|cfg_attr",
                snapshot_sha,
                "--",
                "src",
            ],
            &[] as &[(&str, &str)],
            None,
        ) {
            Ok(o) => o,
            Err(_) => return CrateEligibility::Ineligible("crate_remap_scan_failed"),
        };
        if grep_out.exit_code != 0 && grep_out.exit_code != 1 {
            return CrateEligibility::Ineligible("crate_remap_scan_failed");
        }
        if grep_out.exit_code == 0 {
            let prefix = format!("{snapshot_sha}:");
            let mut candidates: Vec<String> = Vec::new();
            for rec in grep_out.stdout.split(|&b| b == 0) {
                if rec.is_empty() {
                    continue;
                }
                let s = String::from_utf8_lossy(rec);
                let rel = s.strip_prefix(&prefix).unwrap_or(&s).replace('\\', "/");
                if rel.starts_with("src/") && rel.ends_with(".rs") && self.blobs.contains_key(&rel)
                {
                    candidates.push(rel);
                }
            }
            for cand in candidates {
                let Some(src) = self.read_blob_text(repo_root, &cand) else {
                    return CrateEligibility::Ineligible("unreadable_rust_source");
                };
                match file_has_cross_dir_or_non_mod_path_remap(&cand, &src) {
                    Ok(true) => return CrateEligibility::Ineligible("custom_mod_path_attr"),
                    Ok(false) => {}
                    Err(lex_err) => return CrateEligibility::Ineligible(lex_err),
                }
            }
        }
        let Some(cargo_toml) = self.read_blob_text(repo_root, "Cargo.toml") else {
            return CrateEligibility::Ineligible("unreadable_cargo_toml");
        };
        let mut section = String::new();
        let mut pkg_name: Option<String> = None;
        let mut lib_name: Option<String> = None;
        for raw_line in cargo_toml.lines() {
            let line = strip_toml_comment(raw_line).trim();
            if line.is_empty() {
                continue;
            }
            if line.starts_with('[') && line.ends_with(']') {
                let sec = line
                    .trim_start_matches('[')
                    .trim_end_matches(']')
                    .trim()
                    .to_string();
                if sec == "workspace" || sec.starts_with("workspace.") {
                    return CrateEligibility::Ineligible("workspace_repo");
                }
                section = sec;
                continue;
            }
            let Some((k_raw, v_raw)) = line.split_once('=') else {
                continue;
            };
            let k = k_raw.trim();
            let v = v_raw.trim();
            if section == "package" {
                if k == "name" {
                    let trimmed = v.trim_matches('"').trim_matches('\'');
                    if !trimmed.is_empty() {
                        pkg_name = Some(trimmed.replace('-', "_"));
                    }
                } else if k == "build" && v != "false" {
                    return CrateEligibility::Ineligible("custom_build_script");
                }
            } else if section == "lib" {
                if k == "name" {
                    let trimmed = v.trim_matches('"').trim_matches('\'');
                    if !trimmed.is_empty() {
                        lib_name = Some(trimmed.replace('-', "_"));
                    }
                } else if k == "path" {
                    let trimmed = v.trim_matches('"').trim_matches('\'').replace('\\', "/");
                    if trimmed != "src/lib.rs" {
                        return CrateEligibility::Ineligible("custom_lib_path");
                    }
                } else if k == "proc-macro" && v == "true" {
                    return CrateEligibility::Ineligible("proc_macro_crate");
                }
            } else if section == "bin" && k == "path" {
                let trimmed = v.trim_matches('"').trim_matches('\'').replace('\\', "/");
                if trimmed != "src/main.rs" {
                    return CrateEligibility::Ineligible("custom_bin_path");
                }
            } else if matches!(section.as_str(), "test" | "bench" | "example") && k == "path" {
                let trimmed = v
                    .trim_matches('"')
                    .trim_matches('\'')
                    .replace('\\', "/")
                    .trim_start_matches("./")
                    .to_string();
                if trimmed.starts_with("src/") {
                    return CrateEligibility::Ineligible("custom_target_path");
                }
            } else if (section.contains("dependencies")
                || section == "patch"
                || section.starts_with("patch.")
                || section == "replace")
                && (k == "path" || k.ends_with(".path") || has_inline_toml_path_key(v))
            {
                return CrateEligibility::Ineligible("local_path_dependency");
            }
        }
        let mut idents = Vec::new();
        if let Some(p) = pkg_name {
            idents.push(p);
        }
        if let Some(l) = lib_name {
            if !idents.contains(&l) {
                idents.push(l);
            }
        }
        if idents.is_empty() {
            CrateEligibility::Ineligible("missing_package_name")
        } else {
            CrateEligibility::SingleCrate { pkg_idents: idents }
        }
    }
}

#[derive(Debug, Default, Clone)]
struct RustScanResult {
    fail_reason: Option<&'static str>,
    mod_decls: Vec<String>,
    qualified_paths: Vec<Vec<String>>,
    included_assets: Vec<String>,
    string_literals: Vec<String>,
    has_io_token: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Tok {
    Ident(String),
    StrLit(String),
    ColonColon,
    Punct(char),
}

fn is_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_'
}

fn is_ident_cont(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// Comment- and string-aware Rust lexer sufficient for module/use/path/include/attribute extraction.
fn tokenize_rust(src: &str) -> Result<Vec<Tok>, &'static str> {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut toks = Vec::new();
    let mut i = 0usize;
    while i < len {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        // Line comment
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            i += 2;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        // Nested block comment
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            let mut depth = 1usize;
            i += 2;
            while i + 1 < len && depth > 0 {
                if bytes[i] == b'/' && bytes[i + 1] == b'*' {
                    depth += 1;
                    i += 2;
                } else if bytes[i] == b'*' && bytes[i + 1] == b'/' {
                    depth -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
            }
            if depth > 0 {
                return Err("unterminated_rust_comment");
            }
            continue;
        }
        // Raw string literal: r"...", r#"..."#, br"...", br#"..."#, cr"...", cr#"..."#
        let raw_prefix = if b == b'r' {
            Some(1usize)
        } else if (b == b'b' || b == b'c') && i + 1 < len && bytes[i + 1] == b'r' {
            Some(2usize)
        } else {
            None
        };
        if let Some(plen) = raw_prefix {
            let mut j = i + plen;
            let mut hashes = 0usize;
            while j < len && bytes[j] == b'#' {
                hashes += 1;
                j += 1;
            }
            if j < len && bytes[j] == b'"' {
                j += 1;
                let start = j;
                let mut found_end = None;
                while j < len {
                    if bytes[j] == b'"' {
                        let mut h = 0usize;
                        while h < hashes && j + 1 + h < len && bytes[j + 1 + h] == b'#' {
                            h += 1;
                        }
                        if h == hashes {
                            found_end = Some((j, j + 1 + hashes));
                            break;
                        }
                        j += 1 + h;
                        continue;
                    }
                    j += 1;
                }
                let Some((end_str, next_i)) = found_end else {
                    return Err("unterminated_raw_string");
                };
                toks.push(Tok::StrLit(src[start..end_str].to_string()));
                i = next_i;
                continue;
            }
        }
        // Normal string, byte string, or C-string: "..." / b"..." / c"..."
        if b == b'"' || ((b == b'b' || b == b'c') && i + 1 < len && bytes[i + 1] == b'"') {
            let mut j = if b == b'"' { i + 1 } else { i + 2 };
            let mut val = String::new();
            let mut closed = false;
            while j < len {
                let c = bytes[j];
                if c == b'\\' && j + 1 < len {
                    let esc = bytes[j + 1];
                    if !esc.is_ascii() {
                        return Err("invalid_non_ascii_string_escape");
                    }
                    match esc {
                        b'n' => val.push('\n'),
                        b'r' => val.push('\r'),
                        b't' => val.push('\t'),
                        b'\\' => val.push('\\'),
                        b'"' => val.push('"'),
                        _ => val.push(esc as char),
                    }
                    j += 2;
                    continue;
                }
                if c == b'"' {
                    closed = true;
                    j += 1;
                    break;
                }
                if let Some(ch) = src[j..].chars().next() {
                    val.push(ch);
                    j += ch.len_utf8();
                } else {
                    break;
                }
            }
            if !closed {
                return Err("unterminated_string_literal");
            }
            toks.push(Tok::StrLit(val));
            i = j;
            continue;
        }
        // Char literal vs lifetime
        if b == b'\'' {
            if i + 2 < len && bytes[i + 1] == b'\\' {
                let mut j = i + 3;
                while j < len && bytes[j] != b'\'' && j - i < 16 {
                    j += 1;
                }
                if j < len && bytes[j] == b'\'' {
                    i = j + 1;
                    continue;
                }
            } else if i + 1 < len {
                if let Some(ch) = src[i + 1..].chars().next() {
                    let next_pos = i + 1 + ch.len_utf8();
                    if next_pos < len && bytes[next_pos] == b'\'' {
                        i = next_pos + 1;
                        continue;
                    }
                }
            }
            // Lifetime like `'a`
            i += 1;
            while i < len && is_ident_cont(bytes[i]) {
                i += 1;
            }
            continue;
        }
        // Raw identifier `r#ident`
        if b == b'r' && i + 2 < len && bytes[i + 1] == b'#' && is_ident_start(bytes[i + 2]) {
            let start = i + 2;
            let mut j = start + 1;
            while j < len && is_ident_cont(bytes[j]) {
                j += 1;
            }
            toks.push(Tok::Ident(src[start..j].to_string()));
            i = j;
            continue;
        }
        if is_ident_start(b) {
            let start = i;
            i += 1;
            while i < len && is_ident_cont(bytes[i]) {
                i += 1;
            }
            toks.push(Tok::Ident(src[start..i].to_string()));
            continue;
        }
        if b == b':' && i + 1 < len && bytes[i + 1] == b':' {
            toks.push(Tok::ColonColon);
            i += 2;
            continue;
        }
        if b.is_ascii_punctuation() {
            toks.push(Tok::Punct(b as char));
            i += 1;
            continue;
        }
        if let Some(ch) = src[i..].chars().next() {
            i += ch.len_utf8();
        } else {
            i += 1;
        }
    }
    Ok(toks)
}

fn skip_balanced_attr(toks: &[Tok], mut idx: usize) -> Result<usize, &'static str> {
    while idx < toks.len() && toks[idx] == Tok::Punct('#') {
        let mut j = idx + 1;
        if j < toks.len() && toks[j] == Tok::Punct('!') {
            j += 1;
        }
        if j >= toks.len() || toks[j] != Tok::Punct('[') {
            return Err("malformed_attribute_in_use_tree");
        }
        let mut depth = 1usize;
        j += 1;
        while j < toks.len() && depth > 0 {
            if toks[j] == Tok::Punct('[') {
                depth += 1;
            } else if toks[j] == Tok::Punct(']') {
                depth -= 1;
            }
            j += 1;
        }
        if depth > 0 {
            return Err("unterminated_attribute_in_use_tree");
        }
        idx = j;
    }
    Ok(idx)
}

fn expand_use_tree(
    toks: &[Tok],
    mut idx: usize,
    prefix: &[String],
    out_paths: &mut Vec<Vec<String>>,
    depth: usize,
) -> Result<usize, &'static str> {
    if depth > MAX_USE_TREE_DEPTH {
        return Err("use_tree_too_deep");
    }
    if out_paths.len() > MAX_USE_TREE_PATHS {
        return Err("use_tree_too_large");
    }
    idx = skip_balanced_attr(toks, idx)?;
    let mut cur = prefix.to_vec();
    while idx < toks.len() {
        if out_paths.len() > MAX_USE_TREE_PATHS {
            return Err("use_tree_too_large");
        }
        match &toks[idx] {
            Tok::Punct('*') => return Err("glob_import_unresolved"),
            Tok::Ident(id) => {
                if id == "as" {
                    idx += 1;
                    if idx < toks.len() {
                        idx += 1;
                    }
                    if !cur.is_empty() {
                        out_paths.push(cur);
                    }
                    return Ok(idx);
                }
                cur.push(id.clone());
                idx += 1;
                if idx < toks.len() && toks[idx] == Tok::ColonColon {
                    idx += 1;
                    if idx < toks.len() && toks[idx] == Tok::Punct('{') {
                        idx += 1;
                        while idx < toks.len() && toks[idx] != Tok::Punct('}') {
                            idx = skip_balanced_attr(toks, idx)?;
                            if idx < toks.len() && toks[idx] == Tok::Punct('}') {
                                break;
                            }
                            let before = idx;
                            idx = expand_use_tree(toks, idx, &cur, out_paths, depth + 1)?;
                            if idx == before {
                                return Err("unsupported_use_tree_syntax");
                            }
                            if idx < toks.len() && toks[idx] == Tok::Punct(',') {
                                idx += 1;
                            }
                        }
                        if idx < toks.len() && toks[idx] == Tok::Punct('}') {
                            idx += 1;
                        }
                        return Ok(idx);
                    }
                } else {
                    if !cur.is_empty() {
                        out_paths.push(cur);
                    }
                    return Ok(idx);
                }
            }
            Tok::Punct('{') => {
                idx += 1;
                while idx < toks.len() && toks[idx] != Tok::Punct('}') {
                    idx = skip_balanced_attr(toks, idx)?;
                    if idx < toks.len() && toks[idx] == Tok::Punct('}') {
                        break;
                    }
                    let before = idx;
                    idx = expand_use_tree(toks, idx, &cur, out_paths, depth + 1)?;
                    if idx == before {
                        return Err("unsupported_use_tree_syntax");
                    }
                    if idx < toks.len() && toks[idx] == Tok::Punct(',') {
                        idx += 1;
                    }
                }
                if idx < toks.len() && toks[idx] == Tok::Punct('}') {
                    idx += 1;
                }
                return Ok(idx);
            }
            Tok::ColonColon => {
                idx += 1;
            }
            _ => {
                if !cur.is_empty() {
                    out_paths.push(cur);
                }
                return Ok(idx);
            }
        }
    }
    if !cur.is_empty() {
        out_paths.push(cur);
    }
    Ok(idx)
}

fn is_crate_root_ident(id: &str, pkg_idents: &[String]) -> bool {
    id == "crate" || pkg_idents.iter().any(|p| p == id)
}

fn scan_rust_source(src: &str, pkg_idents: &[String]) -> RustScanResult {
    let mut res = RustScanResult::default();
    let toks = match tokenize_rust(src) {
        Ok(t) => t,
        Err(reason) => {
            res.fail_reason = Some(reason);
            return res;
        }
    };
    let len = toks.len();
    let mut i = 0usize;
    let mut brace_depth: usize = 0;
    let mut inline_mod_brace_depths: Vec<usize> = Vec::new();

    while i < len {
        match &toks[i] {
            Tok::Punct('{') => {
                brace_depth += 1;
                i += 1;
            }
            Tok::Punct('}') => {
                brace_depth = brace_depth.saturating_sub(1);
                while inline_mod_brace_depths
                    .last()
                    .is_some_and(|&d| brace_depth < d)
                {
                    inline_mod_brace_depths.pop();
                }
                i += 1;
            }
            Tok::StrLit(s) => {
                if s.starts_with("CARGO_BIN_EXE_") {
                    res.fail_reason = Some("black_box_bin_exe");
                    return res;
                }
                if !s.is_empty() {
                    res.string_literals.push(s.clone());
                }
                i += 1;
            }
            // Fail closed on `#[path = ...]`, `#![path = ...]`, and `#[cfg_attr(..., path = "...")]`
            Tok::Punct('#') => {
                let mut j = i + 1;
                if j < len && toks[j] == Tok::Punct('!') {
                    j += 1;
                }
                if j < len && toks[j] == Tok::Punct('[') {
                    let mut depth = 1usize;
                    j += 1;
                    while j < len && depth > 0 {
                        match &toks[j] {
                            Tok::Punct('[') => depth += 1,
                            Tok::Punct(']') => depth -= 1,
                            Tok::Ident(id)
                                if id == "path"
                                    && j + 1 < len
                                    && toks[j + 1] == Tok::Punct('=') =>
                            {
                                res.fail_reason = Some("custom_mod_path_attr");
                                return res;
                            }
                            Tok::Ident(id)
                                if matches!(
                                    id.as_str(),
                                    "include" | "include_str" | "include_bytes"
                                ) && j + 1 < len
                                    && toks[j + 1] == Tok::Punct('!') =>
                            {
                                res.fail_reason = Some("attr_include_macro");
                                return res;
                            }
                            _ => {}
                        }
                        j += 1;
                    }
                    i = j;
                    continue;
                }
                i += 1;
            }
            // `$crate::...` inside `macro_rules!` bodies
            Tok::Punct('$')
                if i + 2 < len
                    && matches!(&toks[i + 1], Tok::Ident(id) if id == "crate")
                    && toks[i + 2] == Tok::ColonColon =>
            {
                let mut segs = vec!["crate".to_string()];
                let mut j = i + 2;
                while j + 1 < len && toks[j] == Tok::ColonColon {
                    if let Tok::Ident(ref next_seg) = toks[j + 1] {
                        segs.push(next_seg.clone());
                        j += 2;
                    } else {
                        break;
                    }
                }
                if segs.len() >= 2 {
                    res.qualified_paths.push(segs);
                }
                i = j;
            }
            Tok::Ident(id) => {
                if matches!(
                    id.as_str(),
                    "read_to_string"
                        | "read"
                        | "open"
                        | "read_dir"
                        | "include_str"
                        | "include_bytes"
                        | "CARGO_MANIFEST_DIR"
                        | "metadata"
                        | "symlink_metadata"
                        | "exists"
                        | "try_exists"
                        | "read_link"
                        | "canonicalize"
                        | "copy"
                        | "OpenOptions"
                        | "File"
                        | "Command"
                        | "fs"
                ) {
                    res.has_io_token = true;
                }
                // `macro_rules! name { ... }` — check body for `mod` / `include*!` AND do NOT
                // skip scanning the macro body so `crate::`/`$crate::`/`super::`/literals are captured.
                if id == "macro_rules" && i + 1 < len && toks[i + 1] == Tok::Punct('!') {
                    let mut j = i + 2;
                    while j < len
                        && !matches!(toks[j], Tok::Punct('{') | Tok::Punct('(') | Tok::Punct('['))
                    {
                        j += 1;
                    }
                    if j < len {
                        let (open, close) = match toks[j] {
                            Tok::Punct('{') => ('{', '}'),
                            Tok::Punct('(') => ('(', ')'),
                            Tok::Punct('[') => ('[', ']'),
                            _ => ('{', '}'),
                        };
                        let mut depth = 1usize;
                        j += 1;
                        while j < len && depth > 0 {
                            if toks[j] == Tok::Punct(open) {
                                depth += 1;
                            } else if toks[j] == Tok::Punct(close) {
                                depth -= 1;
                            } else if let Tok::Ident(ref inner) = toks[j] {
                                if inner == "mod"
                                    || (matches!(
                                        inner.as_str(),
                                        "include" | "include_str" | "include_bytes"
                                    ) && j + 1 < len
                                        && toks[j + 1] == Tok::Punct('!'))
                                {
                                    res.fail_reason = Some("macro_module_or_include");
                                    return res;
                                }
                            }
                            j += 1;
                        }
                    }
                    i += 2;
                    continue;
                }
                // `include!(...)`, `include_str!(...)`, `include_bytes!(...)`
                if matches!(id.as_str(), "include" | "include_str" | "include_bytes")
                    && i + 2 < len
                    && toks[i + 1] == Tok::Punct('!')
                    && matches!(
                        toks[i + 2],
                        Tok::Punct('(') | Tok::Punct('[') | Tok::Punct('{')
                    )
                {
                    if id == "include" {
                        res.fail_reason = Some("opaque_include_macro");
                        return res;
                    }
                    let close = match toks[i + 2] {
                        Tok::Punct('(') => ')',
                        Tok::Punct('[') => ']',
                        _ => '}',
                    };
                    if i + 4 < len && toks[i + 4] == Tok::Punct(close) {
                        if let Tok::StrLit(ref rel) = toks[i + 3] {
                            res.included_assets.push(rel.clone());
                            res.string_literals.push(rel.clone());
                            i += 5;
                            continue;
                        }
                    }
                    res.fail_reason = Some("dynamic_include_asset");
                    return res;
                }
                // `mod foo;` (external module declaration) or `mod foo { ... }` (inline module)
                // SEC-02: `extern crate self as alias;` / `extern crate pkg as alias;` can introduce
                // a hidden crate root alias not tracked by lexical `crate::` / `pkg::` matching.
                if id == "extern" && i + 1 < len {
                    if let Tok::Ident(ref next_kw) = toks[i + 1] {
                        if next_kw == "crate" {
                            res.fail_reason = Some("extern_crate_alias");
                            return res;
                        }
                    }
                }
                // `mod <name>;` or `mod <name> { ... }`
                if id == "mod" && i + 2 < len {
                    if let Tok::Ident(ref mod_name) = toks[i + 1] {
                        if toks[i + 2] == Tok::Punct(';') {
                            if !inline_mod_brace_depths.is_empty() {
                                res.fail_reason = Some("inline_mod_scope_unresolved");
                                return res;
                            }
                            res.mod_decls.push(mod_name.clone());
                            i += 3;
                            continue;
                        }
                        if toks[i + 2] == Tok::Punct('{') {
                            brace_depth += 1;
                            inline_mod_brace_depths.push(brace_depth);
                            i += 3;
                            continue;
                        }
                    }
                }
                // `use <tree>;`
                if id == "use" {
                    let mut use_paths = Vec::new();
                    match expand_use_tree(&toks, i + 1, &[], &mut use_paths, 0) {
                        Ok(next_i) => {
                            for p in use_paths {
                                if let Some(first) = p.first() {
                                    if first == "super" && !inline_mod_brace_depths.is_empty() {
                                        res.fail_reason = Some("inline_mod_scope_unresolved");
                                        return res;
                                    }
                                    if is_crate_root_ident(first, pkg_idents)
                                        || first == "super"
                                        || first == "self"
                                    {
                                        res.qualified_paths.push(p);
                                    }
                                }
                            }
                            i = next_i;
                            continue;
                        }
                        Err(reason) => {
                            res.fail_reason = Some(reason);
                            return res;
                        }
                    }
                }
                // Inline qualified paths: `crate::...`, `super::...`, `self::...`, `<pkg_ident>::...`
                if (is_crate_root_ident(id, pkg_idents) || id == "super" || id == "self")
                    && i + 1 < len
                    && toks[i + 1] == Tok::ColonColon
                {
                    if id == "super" && !inline_mod_brace_depths.is_empty() {
                        res.fail_reason = Some("inline_mod_scope_unresolved");
                        return res;
                    }
                    let mut segs = vec![id.clone()];
                    let mut j = i + 1;
                    while j + 1 < len && toks[j] == Tok::ColonColon {
                        if let Tok::Ident(ref next_seg) = toks[j + 1] {
                            segs.push(next_seg.clone());
                            j += 2;
                        } else {
                            break;
                        }
                    }
                    if segs.len() >= 2 {
                        res.qualified_paths.push(segs);
                    }
                    i = j;
                    continue;
                }
                i += 1;
            }
            _ => i += 1,
        }
    }
    res
}

fn resolve_relative_asset(from_rs: &str, rel_arg: &str) -> Option<String> {
    if rel_arg.is_empty() || rel_arg.starts_with('/') || rel_arg.contains('\\') {
        return None;
    }
    let mut stack: Vec<String> = Path::new(from_rs)
        .parent()
        .map(|p| {
            p.to_string_lossy()
                .replace('\\', "/")
                .split('/')
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    for seg in rel_arg.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                stack.pop()?;
            }
            other => stack.push(other.to_string()),
        }
    }
    if stack.is_empty() {
        None
    } else {
        Some(stack.join("/"))
    }
}

fn module_dir_for_rs(rs_path: &str) -> Vec<String> {
    if rs_path == "src/lib.rs" || rs_path == "src/main.rs" {
        return vec!["src".to_string()];
    }
    if let Some(stem) = rs_path.strip_suffix("/mod.rs") {
        return stem.split('/').map(str::to_string).collect();
    }
    if let Some(stem) = rs_path.strip_suffix(".rs") {
        return stem.split('/').map(str::to_string).collect();
    }
    Vec::new()
}

fn resolve_mod_decl(
    from_rs: &str,
    mod_name: &str,
    blobs: &BTreeMap<String, String>,
) -> Option<String> {
    let base_parts = module_dir_for_rs(from_rs);
    let prefix = if base_parts.is_empty() {
        String::new()
    } else {
        format!("{}/", base_parts.join("/"))
    };
    let cand1 = format!("{prefix}{mod_name}.rs");
    if blobs.contains_key(&cand1) {
        return Some(cand1);
    }
    let cand2 = format!("{prefix}{mod_name}/mod.rs");
    if blobs.contains_key(&cand2) {
        return Some(cand2);
    }
    if let Some(parent) = Path::new(from_rs).parent() {
        let p_str = parent.to_string_lossy().replace('\\', "/");
        let sib1 = if p_str.is_empty() {
            format!("{mod_name}.rs")
        } else {
            format!("{p_str}/{mod_name}.rs")
        };
        if blobs.contains_key(&sib1) {
            return Some(sib1);
        }
        let sib2 = if p_str.is_empty() {
            format!("{mod_name}/mod.rs")
        } else {
            format!("{p_str}/{mod_name}/mod.rs")
        };
        if blobs.contains_key(&sib2) {
            return Some(sib2);
        }
    }
    None
}

/// Resolves a Rust qualified path (`crate::...`, `super::...`, `self::...`, `<pkg>::...`) to the
/// file(s) in `blobs` that define or re-export it. Returns `None` if no valid target can be proved.
fn resolve_qualified_path(
    from_rs: &str,
    segs: &[String],
    pkg_idents: &[String],
    blobs: &BTreeMap<String, String>,
) -> Option<Vec<String>> {
    let first = segs.first()?.as_str();
    let mut base: Vec<String> = Vec::new();
    let mut idx = 0usize;
    if is_crate_root_ident(first, pkg_idents) {
        base.push("src".to_string());
        idx = 1;
    } else if first == "self" {
        base = module_dir_for_rs(from_rs);
        idx = 1;
    } else if first == "super" {
        base = module_dir_for_rs(from_rs);
        while idx < segs.len() && segs[idx] == "super" {
            if base.len() <= 1 {
                return None;
            }
            base.pop();
            idx += 1;
        }
    } else {
        return None;
    }

    let rest: Vec<&str> = segs[idx..]
        .iter()
        .map(String::as_str)
        .filter(|s| *s != "self")
        .collect();
    if rest.is_empty() {
        let mut found = Vec::new();
        let dir = base.join("/");
        for cand in [format!("{dir}/mod.rs"), format!("{dir}.rs")] {
            if blobs.contains_key(&cand) {
                found.push(cand);
                break;
            }
        }
        if found.is_empty() && dir == "src" {
            for root_f in ["src/lib.rs", "src/main.rs"] {
                if blobs.contains_key(root_f) {
                    found.push(root_f.to_string());
                }
            }
        }
        return (!found.is_empty()).then_some(found);
    }

    let mut resolved = Vec::new();
    for take_len in (1..=rest.len()).rev() {
        let mut full = base.clone();
        for s in &rest[..take_len] {
            full.push((*s).to_string());
        }
        let joined = full.join("/");
        let mod_rs = format!("{joined}/mod.rs");
        let file_rs = format!("{joined}.rs");
        let hit = if blobs.contains_key(&file_rs) {
            Some(file_rs)
        } else if blobs.contains_key(&mod_rs) {
            Some(mod_rs)
        } else {
            None
        };
        if let Some(target_file) = hit {
            // Add any intermediate Rust-2018 `{walk}.rs` OR `{walk}/mod.rs` containers along the path.
            let mut walk = base.clone();
            for s in &rest[..take_len.saturating_sub(1)] {
                walk.push((*s).to_string());
                let w_joined = walk.join("/");
                for mid in [format!("{w_joined}/mod.rs"), format!("{w_joined}.rs")] {
                    if blobs.contains_key(&mid) && !resolved.contains(&mid) {
                        resolved.push(mid);
                    }
                }
            }
            if !resolved.contains(&target_file) {
                resolved.push(target_file);
            }
            return Some(resolved);
        }
    }

    let dir = base.join("/");
    for cand in [format!("{dir}/mod.rs"), format!("{dir}.rs")] {
        if blobs.contains_key(&cand) {
            resolved.push(cand);
            return Some(resolved);
        }
    }
    if dir == "src" {
        for root_f in ["src/lib.rs", "src/main.rs"] {
            if blobs.contains_key(root_f) {
                resolved.push(root_f.to_string());
            }
        }
        if !resolved.is_empty() {
            return Some(resolved);
        }
    }
    None
}

fn strip_toml_comment(raw_line: &str) -> &str {
    let bytes = raw_line.as_bytes();
    let mut in_double = false;
    let mut in_single = false;
    let mut escaped = false;
    for (idx, &b) in bytes.iter().enumerate() {
        if in_double {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_double = false;
            }
        } else if in_single {
            if b == b'\'' {
                in_single = false;
            }
        } else {
            match b {
                b'"' => in_double = true,
                b'\'' => in_single = true,
                b'#' => return &raw_line[..idx],
                _ => {}
            }
        }
    }
    raw_line
}

fn has_inline_toml_path_key(val: &str) -> bool {
    let bytes = val.as_bytes();
    let mut i = 0usize;
    while i + 4 <= bytes.len() {
        if &bytes[i..i + 4] == b"path" {
            let prev_ok = i == 0
                || !(bytes[i - 1].is_ascii_alphanumeric()
                    || bytes[i - 1] == b'_'
                    || bytes[i - 1] == b'-');
            if prev_ok {
                let mut j = i + 4;
                while j < bytes.len() && matches!(bytes[j], b' ' | b'\t') {
                    j += 1;
                }
                if j < bytes.len() && bytes[j] == b'=' {
                    return true;
                }
            }
        }
        i += 1;
    }
    false
}

/// Comment- and string-safe check for crate-wide escaping module-remapping attributes (SEC-03/R7):
/// - Any `#[path = ...]` / `#![path = ...]` / `#[cfg_attr(..., path = ...)]` in a non-`mod.rs` file
///   (e.g. `src/foo.rs` or `src/lib.rs`) returns `Ok(true)`.
/// - Inside a `*/mod.rs` file, returns `Ok(true)` if the `path = <val>` target escapes its own
///   directory (`..`, leading `/` or `\`, `:`, empty, or non-string-literal), while allowing strictly
///   subtree-local `#[path = "helper.rs"]` to remain handled per-subtree by `ancestor_module_containers`
///   and `scan_rust_source`.
fn file_has_cross_dir_or_non_mod_path_remap(
    rel_path: &str,
    src: &str,
) -> Result<bool, &'static str> {
    let is_subdir_mod_rs = rel_path.ends_with("/mod.rs");
    let toks = tokenize_rust(src)?;
    let len = toks.len();
    let mut i = 0usize;
    while i < len {
        if toks[i] == Tok::Punct('#') {
            let mut j = i + 1;
            if j < len && toks[j] == Tok::Punct('!') {
                j += 1;
            }
            if j < len && toks[j] == Tok::Punct('[') {
                let mut depth = 1usize;
                j += 1;
                while j < len && depth > 0 {
                    match &toks[j] {
                        Tok::Punct('[') => depth += 1,
                        Tok::Punct(']') => depth -= 1,
                        Tok::Ident(id)
                            if id == "path" && j + 1 < len && toks[j + 1] == Tok::Punct('=') =>
                        {
                            if !is_subdir_mod_rs {
                                return Ok(true);
                            }
                            match toks.get(j + 2) {
                                Some(Tok::StrLit(target)) => {
                                    let t = target.trim();
                                    let escapes = t.is_empty()
                                        || t.starts_with('/')
                                        || t.starts_with('\\')
                                        || t.contains(':')
                                        || t.split(['/', '\\']).any(|seg| seg == "..");
                                    if escapes {
                                        return Ok(true);
                                    }
                                }
                                _ => return Ok(true),
                            }
                        }
                        _ => {}
                    }
                    j += 1;
                }
                i = j;
                continue;
            }
        }
        i += 1;
    }
    Ok(false)
}

/// Comment- and string-safe check for module-remapping attributes (`#[path = ...]`,
/// `#![path = ...]`, `#[cfg_attr(..., path = ...)]`), `#[macro_use]`, `#[macro_export]`,
/// lexical `macro_rules!`, or `include!(...)` in crate roots and ancestor module containers.
fn file_has_module_remap_or_macro_use(src: &str) -> Result<Option<&'static str>, &'static str> {
    let toks = tokenize_rust(src)?;
    let len = toks.len();
    let mut i = 0usize;
    while i < len {
        match &toks[i] {
            Tok::Punct('#') => {
                let mut j = i + 1;
                if j < len && toks[j] == Tok::Punct('!') {
                    j += 1;
                }
                if j < len && toks[j] == Tok::Punct('[') {
                    let mut depth = 1usize;
                    j += 1;
                    while j < len && depth > 0 {
                        match &toks[j] {
                            Tok::Punct('[') => depth += 1,
                            Tok::Punct(']') => depth -= 1,
                            Tok::Ident(id)
                                if id == "path"
                                    && j + 1 < len
                                    && toks[j + 1] == Tok::Punct('=') =>
                            {
                                return Ok(Some("custom_mod_path_attr"));
                            }
                            Tok::Ident(id) if id == "macro_use" => {
                                return Ok(Some("macro_use_attr"));
                            }
                            Tok::Ident(id) if id == "macro_export" => {
                                return Ok(Some("ancestor_macro_rules"));
                            }
                            _ => {}
                        }
                        j += 1;
                    }
                    i = j;
                    continue;
                }
                i += 1;
            }
            Tok::Ident(id)
                if id == "extern"
                    && i + 1 < len
                    && matches!(&toks[i + 1], Tok::Ident(kw) if kw == "crate") =>
            {
                return Ok(Some("extern_crate_alias"));
            }
            Tok::Ident(id)
                if id == "macro_rules" && i + 1 < len && toks[i + 1] == Tok::Punct('!') =>
            {
                return Ok(Some("ancestor_macro_rules"));
            }
            Tok::Ident(id)
                if id == "include"
                    && i + 2 < len
                    && toks[i + 1] == Tok::Punct('!')
                    && matches!(
                        toks[i + 2],
                        Tok::Punct('(') | Tok::Punct('[') | Tok::Punct('{')
                    ) =>
            {
                return Ok(Some("opaque_include_macro"));
            }
            _ => i += 1,
        }
    }
    Ok(None)
}

/// Returns filesystem ancestor module containers under `src/` (`{dir}/mod.rs` and `{dir}.rs`)
/// for a Rust source path, excluding crate roots (`src/lib.rs`/`src/main.rs`, checked at crate
/// eligibility) and excluding `rs_path` itself.
fn ancestor_module_containers(rs_path: &str, blobs: &BTreeMap<String, String>) -> Vec<String> {
    let mut out = Vec::new();
    let parts: Vec<&str> = rs_path.split('/').collect();
    if parts.len() < 3 || parts[0] != "src" {
        return out;
    }
    // Walk intermediate directories under `src/` (e.g. `src/billing/sub/other.rs` -> `src/billing`, `src/billing/sub`).
    for end in 2..parts.len() {
        let dir = parts[..end].join("/");
        for cand in [format!("{dir}/mod.rs"), format!("{dir}.rs")] {
            if cand != rs_path && blobs.contains_key(&cand) && !out.contains(&cand) {
                out.push(cand);
            }
        }
    }
    out
}

fn is_separate_compilation_root_rs(rel_path: &str) -> bool {
    rel_path.starts_with("tests/")
        || rel_path.starts_with("benches/")
        || rel_path.starts_with("examples/")
        || rel_path.starts_with("src/bin/")
}

fn compute_rust_unit_witness(
    repo_root: &Path,
    unit_files: &[String],
    tree: &mut CommittedTree,
) -> (String, Option<Vec<String>>) {
    let pkg_idents = match &tree.crate_info {
        CrateEligibility::SingleCrate { pkg_idents } => pkg_idents.clone(),
        CrateEligibility::Ineligible(reason) => return (format!("unknown:{reason}"), None),
    };

    if unit_files
        .iter()
        .any(|f| tree.non_regular_paths.contains(f))
    {
        return ("unknown:symlink_or_gitlink_in_unit".to_string(), None);
    }

    // Separate compilation roots (`tests/`, `benches/`, `examples/`, `src/bin/`) have their own
    // `crate::` namespace and often execute the compiled binary via `CARGO_BIN_EXE_*`. Fail closed.
    if unit_files
        .iter()
        .any(|f| is_separate_compilation_root_rs(f))
    {
        return ("unknown:black_box_binary_or_bin_test".to_string(), None);
    }

    let mut closure: BTreeSet<String> = BTreeSet::new();
    let mut queue: VecDeque<String> = VecDeque::new();
    let mut visited_rs: HashSet<String> = HashSet::new();
    for f in unit_files {
        if !tree.blobs.contains_key(f) {
            return ("unknown:missing_unit_blob".to_string(), None);
        }
        closure.insert(f.clone());
        queue.push_back(f.clone());
    }

    // If a unit directly contains the crate root (`src/lib.rs` or `src/main.rs`), seed all
    // `src/**/*.rs` files into the BFS queue (still enforcing MAX_CLOSURE_FILES & scanning).
    if unit_files
        .iter()
        .any(|f| f == "src/lib.rs" || f == "src/main.rs")
    {
        let src_rs_files: Vec<String> = tree
            .blobs
            .keys()
            .filter(|p| p.starts_with("src/") && p.ends_with(".rs"))
            .cloned()
            .collect();
        for p in src_rs_files {
            if closure.insert(p.clone()) {
                queue.push_back(p);
            }
        }
    }

    while let Some(cur_rs) = queue.pop_front() {
        if !visited_rs.insert(cur_rs.clone()) {
            continue;
        }
        if closure.len() > MAX_CLOSURE_FILES {
            return ("unknown:closure_bound_exceeded".to_string(), None);
        }
        // Fail closed if any ancestor module container declares custom `#[path = ...]`,
        // `#[cfg_attr(..., path = ...)]`, `include!(...)`, or `#[macro_use]`, closing
        // `super::` / sibling resolution divergence without pulling unrelated siblings into closure.
        let ancestors = ancestor_module_containers(&cur_rs, &tree.blobs);
        for anc in ancestors {
            if let Some(reason) = tree.check_module_remap_cached(repo_root, &anc) {
                return (format!("unknown:{reason}"), None);
            }
        }
        let scan = tree.scan_cached(repo_root, &cur_rs, &pkg_idents);
        if let Some(reason) = scan.fail_reason {
            return (format!("unknown:{reason}"), None);
        }
        for asset_rel in scan.included_assets {
            let Some(resolved_asset) = resolve_relative_asset(&cur_rs, &asset_rel) else {
                return ("unknown:invalid_include_asset_path".to_string(), None);
            };
            if tree.non_regular_paths.contains(&resolved_asset) {
                return ("unknown:symlink_or_gitlink_in_closure".to_string(), None);
            }
            if !tree.blobs.contains_key(&resolved_asset) {
                return ("unknown:missing_include_asset".to_string(), None);
            }
            closure.insert(resolved_asset);
        }
        for mod_name in scan.mod_decls {
            let Some(target) = resolve_mod_decl(&cur_rs, &mod_name, &tree.blobs) else {
                return ("unknown:unresolved_mod_decl".to_string(), None);
            };
            if tree.non_regular_paths.contains(&target) {
                return ("unknown:symlink_or_gitlink_in_closure".to_string(), None);
            }
            if closure.insert(target.clone()) {
                queue.push_back(target);
            }
        }
        for segs in scan.qualified_paths {
            let Some(targets) = resolve_qualified_path(&cur_rs, &segs, &pkg_idents, &tree.blobs)
            else {
                return ("unknown:unresolved_rust_path".to_string(), None);
            };
            for t in targets {
                if tree.non_regular_paths.contains(&t) {
                    return ("unknown:symlink_or_gitlink_in_closure".to_string(), None);
                }
                if closure.insert(t.clone()) {
                    queue.push_back(t);
                }
            }
        }
    }

    if closure.len() > MAX_CLOSURE_FILES {
        return ("unknown:closure_bound_exceeded".to_string(), None);
    }

    let mut payload = String::from("rust_module_v1\n");
    for p in &closure {
        let Some(oid) = tree.blobs.get(p) else {
            return ("unknown:missing_blob_in_tree".to_string(), None);
        };
        payload.push_str(&format!("{}:{p}|{oid}\n", p.len()));
    }
    (
        format!("rust_module:{}", sha256_bytes_hex(payload.as_bytes())),
        Some(closure.into_iter().collect()),
    )
}

/// Computes deterministic v1 dependency witnesses for all units at a committed snapshot.
pub fn compute_snapshot_witnesses(
    repo_root: &Path,
    snapshot_sha: &str,
    units: &[(String, Vec<String>, String)], // (unit_id, files, unit_tree_hash)
) -> Result<SnapshotWitnessBundle, B3Error> {
    let mut tree = CommittedTree::load(repo_root, snapshot_sha)?;
    let mut unit_witnesses = BTreeMap::new();
    let mut rust_closures = HashMap::new();
    let mut rust_string_literals: HashMap<String, (bool, Vec<String>)> = HashMap::new();
    let mut digest_rows = Vec::with_capacity(units.len());

    let pkg_idents_for_lit = match &tree.crate_info {
        CrateEligibility::SingleCrate { pkg_idents } => pkg_idents.clone(),
        CrateEligibility::Ineligible(_) => Vec::new(),
    };

    for (uid, files, unit_tree_hash) in units {
        let files_csv = files.join(",");
        digest_rows.push((uid.clone(), files_csv, unit_tree_hash.clone()));

        if files.is_empty() {
            unit_witnesses.insert(uid.clone(), "unknown:empty_unit".to_string());
            continue;
        }
        if files.iter().any(|f| tree.non_regular_paths.contains(f)) {
            unit_witnesses.insert(
                uid.clone(),
                "unknown:symlink_or_gitlink_in_unit".to_string(),
            );
            continue;
        }
        if files.iter().all(|f| is_pure_doc_path(f)) {
            let mut payload = String::from("pure_doc_v1\n");
            let mut ok = true;
            let mut sorted_files = files.clone();
            sorted_files.sort();
            for f in &sorted_files {
                if let Some(oid) = tree.blobs.get(f) {
                    payload.push_str(&format!("{}:{f}|{oid}\n", f.len()));
                } else {
                    ok = false;
                    break;
                }
            }
            if ok {
                unit_witnesses.insert(
                    uid.clone(),
                    format!("pure_doc:{}", sha256_bytes_hex(payload.as_bytes())),
                );
            } else {
                unit_witnesses.insert(uid.clone(), "unknown:missing_doc_blob".to_string());
            }
            continue;
        }
        if files.iter().all(|f| f.ends_with(".rs")) {
            let (witness, closure_opt) = compute_rust_unit_witness(repo_root, files, &mut tree);
            unit_witnesses.insert(uid.clone(), witness);
            if let Some(closure) = closure_opt {
                for p in &closure {
                    if p.ends_with(".rs") && !rust_string_literals.contains_key(p) {
                        let scan = tree.scan_cached(repo_root, p, &pkg_idents_for_lit);
                        rust_string_literals
                            .insert(p.clone(), (scan.has_io_token, scan.string_literals));
                    }
                }
                rust_closures.insert(uid.clone(), closure);
            }
            continue;
        }
        let reason = if files.iter().any(|f| is_behavioral_instruction_path(f)) {
            "behavioral_instruction_unit"
        } else if files.iter().any(|f| f.ends_with(".rs")) {
            "mixed_code_and_non_rust"
        } else {
            "unsupported_lang_or_asset"
        };
        unit_witnesses.insert(uid.clone(), format!("unknown:{reason}"));
    }

    let witness_sha256 = compute_witness_sha256(snapshot_sha, &unit_witnesses, &digest_rows);
    Ok(SnapshotWitnessBundle {
        snapshot_sha: snapshot_sha.to_string(),
        unit_witnesses,
        witness_sha256,
        rust_closures,
        rust_string_literals,
    })
}

/// Reverse non-`.rs` literal-reference guard: if ANY `.rs` file in `unit_id`'s closure contains
/// file-I/O tokens, checks ALL string literals across the entire closure for matches against any
/// changed non-`.rs` path, its basename (when >= 4 chars), or a directory/template reference.
pub fn unit_references_changed_non_rs(
    bundle: &SnapshotWitnessBundle,
    unit_id: &str,
    changed_non_rs_paths: &[String],
) -> bool {
    if changed_non_rs_paths.is_empty() {
        return false;
    }
    let Some(closure) = bundle.rust_closures.get(unit_id) else {
        return false;
    };
    let closure_has_io = closure.iter().any(|p| {
        p.ends_with(".rs")
            && bundle
                .rust_string_literals
                .get(p)
                .is_some_and(|(has_io, _)| *has_io)
    });
    if !closure_has_io {
        return false;
    }
    for p in closure {
        if !p.ends_with(".rs") {
            continue;
        }
        let Some((_, lits)) = bundle.rust_string_literals.get(p) else {
            continue;
        };
        for changed in changed_non_rs_paths {
            let basename = Path::new(changed)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("");
            let parent_dir = Path::new(changed)
                .parent()
                .map(|d| d.to_string_lossy().replace('\\', "/"))
                .filter(|d| !d.is_empty());
            for lit in lits {
                let norm_lit = lit.replace('\\', "/");
                if norm_lit == changed.as_str() || norm_lit.contains(changed.as_str()) {
                    return true;
                }
                if basename.len() >= 4 && (norm_lit == basename || norm_lit.contains(basename)) {
                    return true;
                }
                if let Some(ref pdir) = parent_dir {
                    let slash_dir = format!("{pdir}/");
                    let tail_dir = format!("/{pdir}");
                    let is_dir_or_template_ref = norm_lit == pdir.as_str()
                        || norm_lit.ends_with(&tail_dir)
                        || norm_lit.ends_with(&slash_dir)
                        || (norm_lit.contains(&slash_dir)
                            && (norm_lit.contains('{') || norm_lit.contains('*')));
                    if is_dir_or_template_ref {
                        return true;
                    }
                }
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v2911_c2_rust_scanner_handles_inline_paths_comments_and_fail_closed_macros() {
        let pkg = vec!["b3".to_string()];
        let src = r##"
            // crate::fake_in_comment::x
            /* nested /* crate::also_fake::y */ comment */
            const MSG: &str = "crate::fake_in_string::z";
            const CSTR: &std::ffi::CStr = cr#"raw c string with "" quotes"#;
            mod helper;
            use crate::guard::{#[cfg(unix)] ledger, verify::run};
            fn f() {
                crate::config::resolve();
                let s = include_str!("../docs/consumed.md");
                let _ = s;
            }
        "##;
        let scan = scan_rust_source(src, &pkg);
        assert_eq!(scan.fail_reason, None);
        assert_eq!(scan.mod_decls, vec!["helper".to_string()]);
        assert!(scan.qualified_paths.contains(&vec![
            "crate".into(),
            "guard".into(),
            "ledger".into()
        ]));
        assert!(scan.qualified_paths.contains(&vec![
            "crate".into(),
            "guard".into(),
            "verify".into(),
            "run".into()
        ]));
        assert!(scan.qualified_paths.contains(&vec![
            "crate".into(),
            "config".into(),
            "resolve".into()
        ]));
        assert!(!scan
            .qualified_paths
            .iter()
            .any(|p| p.iter().any(|s| s.contains("fake"))));
        assert_eq!(
            scan.included_assets,
            vec!["../docs/consumed.md".to_string()]
        );
        assert!(scan.has_io_token);

        // Fail closed on `include!`, `#[path = ...]`, `#[cfg_attr(..., path = "...")]`, glob imports, inline mod `super::`
        assert_eq!(
            scan_rust_source("include!(\"gen.rs\");", &pkg).fail_reason,
            Some("opaque_include_macro")
        );
        assert_eq!(
            scan_rust_source("#[path = \"alt.rs\"] mod a;", &pkg).fail_reason,
            Some("custom_mod_path_attr")
        );
        assert_eq!(
            scan_rust_source("#[cfg_attr(unix, path = \"unix.rs\")] mod a;", &pkg).fail_reason,
            Some("custom_mod_path_attr")
        );
        assert_eq!(
            scan_rust_source("use crate::guard::*;", &pkg).fail_reason,
            Some("glob_import_unresolved")
        );
        assert_eq!(
            scan_rust_source("mod inner { use super::x; }", &pkg).fail_reason,
            Some("inline_mod_scope_unresolved")
        );
        // Macro body paths MUST be captured (not skipped!)
        let macro_scan = scan_rust_source(
            "macro_rules! call_dep { () => { $crate::alpha::val() }; }",
            &pkg,
        );
        assert_eq!(macro_scan.fail_reason, None);
        assert!(macro_scan.qualified_paths.contains(&vec![
            "crate".into(),
            "alpha".into(),
            "val".into()
        ]));
        // Cross-module impl detector: local struct impl allowed; external impl fails closed.
        assert!(!changed_rs_has_macro_or_external_impl(
            "pub struct Foo; impl Foo { pub fn a() {} }"
        ));
        assert!(changed_rs_has_macro_or_external_impl(
            "impl crate::alpha::Foo { pub fn ext() {} }"
        ));
        assert!(changed_rs_has_macro_or_external_impl(
            "use crate::alpha::Foo; impl Foo { pub fn ext() {} }"
        ));
        assert!(changed_rs_has_macro_or_external_impl(
            "type Alias = crate::alpha::Foo; impl Alias { pub fn ext() {} }"
        ));
        assert!(changed_rs_has_macro_or_external_impl(
            "#[macro_export] macro_rules! m { () => {} }"
        ));
        // UTF-8 escape safety: non-ASCII after `\` fails closed without panicking.
        assert_eq!(
            tokenize_rust("\"\\é\""),
            Err("invalid_non_ascii_string_escape")
        );
        // R1: escaped single-quote char literal adjacent to `'"'` must not swallow subsequent `use`.
        let esc_quote_scan = scan_rust_source(
            "fn q(c: char) -> bool { matches!(c, '\\''|'\"') }\nuse crate::alpha::val;\n",
            &pkg,
        );
        assert_eq!(esc_quote_scan.fail_reason, None);
        assert!(esc_quote_scan.qualified_paths.contains(&vec![
            "crate".into(),
            "alpha".into(),
            "val".into()
        ]));
        // N1: `#[doc = include_str!("...")]` fails closed.
        assert_eq!(
            scan_rust_source("#![doc = include_str!(\"../README.md\")]\n", &pkg).fail_reason,
            Some("attr_include_macro")
        );
        // Workstream A: token-aware `file_has_module_remap_or_macro_use` catches crate-root/ancestor
        // `#[path]`, `#[cfg_attr(..., path=...)]`, `#[macro_use]`, `include!`, while ignoring comments/strings.
        assert_eq!(
            file_has_module_remap_or_macro_use(
                "#[path = \"pricing_v2.rs\"]\npub mod pricing;\npub mod checkout;\n"
            ),
            Ok(Some("custom_mod_path_attr"))
        );
        assert_eq!(
            file_has_module_remap_or_macro_use(
                "#[cfg_attr(all(), path = \"pricing_v2.rs\")]\npub mod pricing;\n"
            ),
            Ok(Some("custom_mod_path_attr"))
        );
        assert_eq!(
            file_has_module_remap_or_macro_use(
                "// #[path = \"ignored_in_comment.rs\"]\nconst S: &str = \"#[path = \\\"ignored\\\"]\";\npub mod pricing;\n"
            ),
            Ok(None)
        );
        // R3: lexical `macro_rules!` and `#[macro_export]` in crate root / ancestor fail closed.
        assert_eq!(
            file_has_module_remap_or_macro_use(
                "macro_rules! call_pricing { () => { crate::pricing::calculate() }; }\npub mod pricing;\n"
            ),
            Ok(Some("ancestor_macro_rules"))
        );
        assert_eq!(
            file_has_module_remap_or_macro_use("#[macro_export]\npub mod pricing;\n"),
            Ok(Some("ancestor_macro_rules"))
        );
        // SEC-02: inner-fn / #[cfg] / use-imported shadowing MUST NOT disguise external impls.
        assert!(changed_rs_has_macro_or_external_impl(
            "use crate::u1::{Foo, Run};\nfn _s() { struct Foo; }\nimpl Run for Foo { fn run(&self) {} }\n"
        ));
        assert!(changed_rs_has_macro_or_external_impl(
            "use crate::u1::Foo;\n#[cfg(any())]\nstruct Foo;\nimpl Foo { pub fn f(&self) {} }\n"
        ));
        assert!(changed_rs_has_macro_or_external_impl(
            "use crate::u1::*;\nstruct Local;\nimpl Local { pub fn f(&self) {} }\n"
        ));
        assert!(!changed_rs_has_macro_or_external_impl(
            "pub struct Local;\nimpl Local { pub fn f(&self) {} }\n"
        ));
        // Final Security SEC-01/SEC-02/SEC-03 regressions:
        assert!(changed_rs_has_macro_or_external_impl(
            "pub struct Foo;\nimpl<Foo> crate::u2::T for Foo { fn f(&self) {} }\n"
        ));
        assert!(changed_rs_has_macro_or_external_impl(
            "pub struct Foo;\nimpl<Foo> crate::u2::T for &mut Foo { fn f(&self) {} }\n"
        ));
        assert_eq!(
            scan_rust_source("extern crate self as alias;\nuse alias::u1::x;\n", &pkg).fail_reason,
            Some("extern_crate_alias")
        );
        assert_eq!(
            file_has_module_remap_or_macro_use("extern crate self as alias;\npub mod u1;\n"),
            Ok(Some("extern_crate_alias"))
        );
        assert_eq!(
            strip_toml_comment("foo = { git = \"https://ex/r#ref\", path = \"../dep\" } # cmt"),
            "foo = { git = \"https://ex/r#ref\", path = \"../dep\" } "
        );
        // SEC-03 / R7 & SEC-07: crate-wide escaping path remap & inline TOML path key helpers.
        assert_eq!(
            file_has_cross_dir_or_non_mod_path_remap(
                "src/b/mod.rs",
                "#[path = \"../a.rs\"]\npub mod sneaky;\n"
            ),
            Ok(true)
        );
        assert_eq!(
            file_has_cross_dir_or_non_mod_path_remap(
                "src/opaque/mod.rs",
                "#[path = \"helper.rs\"]\npub mod helper;\n"
            ),
            Ok(false)
        );
        assert_eq!(
            file_has_cross_dir_or_non_mod_path_remap(
                "src/foo.rs",
                "#[path = \"helper.rs\"]\npub mod helper;\n"
            ),
            Ok(true)
        );
        assert!(has_inline_toml_path_key("{ path\t= \"../dep\" }"));
        assert!(!has_inline_toml_path_key("{ filepath = \"foo\" }"));
    }

    #[test]
    fn v2911_c2_witness_serialization_roundtrip_and_tamper_rejection() {
        let mut map = BTreeMap::new();
        map.insert("U01".to_string(), format!("pure_doc:{}", "a".repeat(64)));
        map.insert("U02".to_string(), format!("rust_module:{}", "b".repeat(64)));
        map.insert("U03".to_string(), "unknown:workspace_repo".to_string());
        let ser = serialize_unit_witnesses(&map);
        let parsed = parse_unit_witnesses(&ser).expect("roundtrip");
        assert_eq!(parsed, map);
        assert!(parse_unit_witnesses("U01:pure_doc:short").is_err());
        assert!(parse_unit_witnesses("U01:bogus:abc").is_err());
        assert!(parse_unit_witnesses("U01:unknown:a;U01:unknown:b").is_err());
    }
}
