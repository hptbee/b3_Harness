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

fn fail(msg: impl Into<String>, code: i32) -> B3Error {
    B3Error::new(msg, code)
}

#[derive(Debug, Default, Clone)]
pub struct DeltaFacts {
    pub changed_paths: BTreeSet<String>,
    pub has_delete_or_rename: bool,
    pub has_manifest_or_build: bool,
    pub has_shared_contract: bool,
    pub has_behavioral_instruction: bool,
    pub has_crate_root_change: bool,
    pub changed_non_rs_paths: Vec<String>,
}

/// Inspects exact file-level delta between two committed snapshots via `git diff --raw --no-renames -z`.
pub fn inspect_git_delta_between(
    repo_root: &Path,
    old_commit: &str,
    new_commit: &str,
) -> Result<DeltaFacts, B3Error> {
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
        if status_tok.starts_with('D') || status_tok.starts_with('R') || status_tok.starts_with('C')
        {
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
        if !low.ends_with(".rs") {
            facts.changed_non_rs_paths.push(path.clone());
        }
        facts.changed_paths.insert(path);
    }
    facts.changed_non_rs_paths.sort();
    facts.changed_non_rs_paths.dedup();
    Ok(facts)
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
        payload.push_str(&format!("{uid}|{files_csv}|{tree_hash}\n"));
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
    cache: HashMap<String, Option<String>>,
    crate_info: CrateEligibility,
}

#[derive(Debug, Clone)]
enum CrateEligibility {
    SingleCrate { pkg_ident: String },
    Ineligible(&'static str),
}

impl CommittedTree {
    fn load(repo_root: &Path, commit_sha: &str) -> Result<Self, B3Error> {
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
            let _mode = parts.next();
            let kind = parts.next().unwrap_or("");
            let oid = parts.next().unwrap_or("");
            if kind == "blob" && oid.len() == 40 {
                blobs.insert(path, oid.to_string());
            }
        }
        let mut tree = Self {
            blobs,
            cache: HashMap::new(),
            crate_info: CrateEligibility::Ineligible("no_cargo_crate_root"),
        };
        tree.crate_info = tree.detect_crate_eligibility(repo_root);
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

    fn detect_crate_eligibility(&mut self, repo_root: &Path) -> CrateEligibility {
        if !self.blobs.contains_key("Cargo.toml") {
            return CrateEligibility::Ineligible("no_cargo_crate_root");
        }
        if !self.blobs.contains_key("src/lib.rs") && !self.blobs.contains_key("src/main.rs") {
            return CrateEligibility::Ineligible("no_cargo_crate_root");
        }
        if self
            .blobs
            .keys()
            .any(|p| p == "build.rs" || p.ends_with("/build.rs"))
        {
            return CrateEligibility::Ineligible("build_script_present");
        }
        let Some(cargo_toml) = self.read_blob_text(repo_root, "Cargo.toml") else {
            return CrateEligibility::Ineligible("unreadable_cargo_toml");
        };
        let mut in_package = false;
        let mut pkg_name: Option<String> = None;
        for raw_line in cargo_toml.lines() {
            let line = raw_line.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            if line.starts_with('[') && line.ends_with(']') {
                let sec = line[1..line.len() - 1].trim();
                if sec == "workspace" || sec.starts_with("workspace.") {
                    return CrateEligibility::Ineligible("workspace_repo");
                }
                in_package = sec == "package";
                continue;
            }
            if in_package {
                if let Some((k, v)) = line.split_once('=') {
                    if k.trim() == "name" {
                        let trimmed = v.trim().trim_matches('"').trim_matches('\'');
                        if !trimmed.is_empty() {
                            pkg_name = Some(trimmed.replace('-', "_"));
                        }
                    }
                }
            }
        }
        match pkg_name {
            Some(pkg_ident) => CrateEligibility::SingleCrate { pkg_ident },
            None => CrateEligibility::Ineligible("missing_package_name"),
        }
    }
}

#[derive(Debug, Default)]
struct RustScanResult {
    fail_reason: Option<&'static str>,
    mod_decls: Vec<String>,
    qualified_paths: Vec<Vec<String>>, // e.g. ["crate", "guard", "ledger"] or ["super", "paths"]
    included_assets: Vec<String>,
    string_literals: Vec<String>,
    has_io_token: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Tok {
    Ident(String),
    StrLit(String),
    Punct(char),
    ColonColon,
}

fn tokenize_rust(src: &str) -> Result<Vec<Tok>, &'static str> {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut toks = Vec::new();
    while i < len {
        let b = bytes[i];
        // Whitespace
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
            i += 2;
            let mut depth = 1usize;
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
        // Raw string literal: r"...", r#"..."#, br"...", br#"..."#
        let raw_prefix = if b == b'r' {
            Some(1usize)
        } else if b == b'b' && i + 1 < len && bytes[i + 1] == b'r' {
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
        // Normal string or byte string: "..." / b"..."
        if b == b'"' || (b == b'b' && i + 1 < len && bytes[i + 1] == b'"') {
            let mut j = if b == b'b' { i + 2 } else { i + 1 };
            let mut val = String::new();
            let mut closed = false;
            while j < len {
                let c = bytes[j];
                if c == b'\\' && j + 1 < len {
                    let esc = bytes[j + 1];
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
        if b == b'\'' || (b == b'b' && i + 1 < len && bytes[i + 1] == b'\'') {
            let start = if b == b'b' { i + 2 } else { i + 1 };
            if start < len {
                if bytes[start] == b'\\' {
                    let mut j = start + 2;
                    while j < len && bytes[j] != b'\'' && j - start < 16 {
                        j += 1;
                    }
                    if j < len && bytes[j] == b'\'' {
                        i = j + 1;
                        continue;
                    }
                } else if let Some(ch) = src[start..].chars().next() {
                    let after = start + ch.len_utf8();
                    if after < len && bytes[after] == b'\'' {
                        i = after + 1;
                        continue;
                    }
                }
            }
            // Lifetime token `'ident` -> skip `'`, next iteration handles ident
            i += 1;
            continue;
        }
        // Identifier (including raw identifier `r#ident`)
        if b == b'r'
            && i + 2 < len
            && bytes[i + 1] == b'#'
            && (bytes[i + 2].is_ascii_alphabetic() || bytes[i + 2] == b'_')
        {
            let mut j = i + 2;
            while j < len && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'_') {
                j += 1;
            }
            toks.push(Tok::Ident(src[i + 2..j].to_string()));
            i = j;
            continue;
        }
        if b.is_ascii_alphabetic() || b == b'_' {
            let mut j = i + 1;
            while j < len && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'_') {
                j += 1;
            }
            toks.push(Tok::Ident(src[i..j].to_string()));
            i = j;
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

fn expand_use_tree(
    toks: &[Tok],
    mut idx: usize,
    prefix: &[String],
    out_paths: &mut Vec<Vec<String>>,
) -> Result<usize, &'static str> {
    let mut cur = prefix.to_vec();
    while idx < toks.len() {
        match &toks[idx] {
            Tok::Punct('*') => return Err("glob_import_unresolved"),
            Tok::Ident(id) => {
                if id == "as" {
                    // Skip alias `as foo`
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
                            idx = expand_use_tree(toks, idx, &cur, out_paths)?;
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
                    idx = expand_use_tree(toks, idx, &cur, out_paths)?;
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

fn scan_rust_source(src: &str, pkg_ident: &str) -> RustScanResult {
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
    while i < len {
        match &toks[i] {
            Tok::StrLit(s) => {
                if !s.is_empty() {
                    res.string_literals.push(s.clone());
                }
                i += 1;
            }
            // Fail closed on `#[path = ...]`
            Tok::Punct('#') => {
                if i + 2 < len
                    && toks[i + 1] == Tok::Punct('[')
                    && matches!(&toks[i + 2], Tok::Ident(id) if id == "path")
                {
                    res.fail_reason = Some("custom_mod_path_attr");
                    return res;
                }
                i += 1;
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
                ) {
                    res.has_io_token = true;
                }
                // `macro_rules! name { ... }` — fail closed if macro body mentions `mod` or `include*!`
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
                        i = j;
                        continue;
                    }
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
                // `mod foo;` (external module declaration)
                if id == "mod" && i + 2 < len {
                    if let Tok::Ident(ref mod_name) = toks[i + 1] {
                        if toks[i + 2] == Tok::Punct(';') {
                            res.mod_decls.push(mod_name.clone());
                            i += 3;
                            continue;
                        }
                    }
                }
                // `use <tree>;`
                if id == "use" {
                    let mut use_paths = Vec::new();
                    match expand_use_tree(&toks, i + 1, &[], &mut use_paths) {
                        Ok(next_i) => {
                            for p in use_paths {
                                if let Some(first) = p.first() {
                                    if first == "crate"
                                        || first == "super"
                                        || first == "self"
                                        || first == pkg_ident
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
                if (id == "crate" || id == "super" || id == "self" || id == pkg_ident)
                    && i + 1 < len
                    && toks[i + 1] == Tok::ColonColon
                {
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
        let mut parts: Vec<String> = stem.split('/').map(str::to_string).collect();
        if rs_path.starts_with("tests/") && parts.len() == 2 {
            // Integration test root `tests/foo.rs` resolves `mod common;` under `tests/`.
            parts.pop();
        }
        return parts;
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
    // Sibling file fallback (e.g. `src/foo/bar.rs` with `mod baz;` when `bar` is a submodule dir or sibling)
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
    pkg_ident: &str,
    blobs: &BTreeMap<String, String>,
) -> Option<Vec<String>> {
    let first = segs.first()?.as_str();
    let mut base: Vec<String> = Vec::new();
    let mut idx = 0usize;
    if first == "crate" || first == pkg_ident {
        base.push("src".to_string());
        idx = 1;
    } else if first == "self" {
        base = module_dir_for_rs(from_rs);
        idx = 1;
    } else if first == "super" {
        base = module_dir_for_rs(from_rs);
        while idx < segs.len() && segs[idx] == "super" {
            if base.len() <= 1 {
                // Already at `src` (or `tests`); cannot climb above crate root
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
        // Bare `super` / `crate` / `self` -> points to container file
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

    // Try longest matching module prefix down to length 1, recording parent `mod.rs` files too.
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
            // Add any intermediate `mod.rs` containers along the path
            let mut walk = base.clone();
            for s in &rest[..take_len.saturating_sub(1)] {
                walk.push((*s).to_string());
                let mid = format!("{}/mod.rs", walk.join("/"));
                if blobs.contains_key(&mid) && !resolved.contains(&mid) {
                    resolved.push(mid);
                }
            }
            if !resolved.contains(&target_file) {
                resolved.push(target_file);
            }
            return Some(resolved);
        }
    }

    // Fallback: item defined directly inside the container module (`base/mod.rs`, `base.rs`, or `src/lib.rs`/`src/main.rs`).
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

fn compute_rust_unit_witness(
    repo_root: &Path,
    unit_files: &[String],
    tree: &mut CommittedTree,
) -> (String, Option<Vec<String>>) {
    let pkg_ident = match &tree.crate_info {
        CrateEligibility::SingleCrate { pkg_ident } => pkg_ident.clone(),
        CrateEligibility::Ineligible(reason) => return (format!("unknown:{reason}"), None),
    };

    // If a unit directly contains the crate root (`src/lib.rs` or `src/main.rs`), include ALL
    // `src/**/*.rs` files in its closure because crate roots declare every crate module.
    if unit_files
        .iter()
        .any(|f| f == "src/lib.rs" || f == "src/main.rs")
    {
        let mut closure: BTreeSet<String> = unit_files.iter().cloned().collect();
        for p in tree.blobs.keys() {
            if p.starts_with("src/") && p.ends_with(".rs") {
                closure.insert(p.clone());
            }
        }
        let mut payload = String::from("rust_module_v1\n");
        for p in &closure {
            let Some(oid) = tree.blobs.get(p) else {
                return ("unknown:missing_blob_in_tree".to_string(), None);
            };
            payload.push_str(&format!("{p}|{oid}\n"));
        }
        return (
            format!("rust_module:{}", sha256_bytes_hex(payload.as_bytes())),
            Some(closure.into_iter().collect()),
        );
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

    while let Some(cur_rs) = queue.pop_front() {
        if !visited_rs.insert(cur_rs.clone()) {
            continue;
        }
        if closure.len() > MAX_CLOSURE_FILES {
            return ("unknown:closure_bound_exceeded".to_string(), None);
        }
        let Some(src) = tree.read_blob_text(repo_root, &cur_rs) else {
            return ("unknown:unreadable_rust_source".to_string(), None);
        };
        let scan = scan_rust_source(&src, &pkg_ident);
        if let Some(reason) = scan.fail_reason {
            return (format!("unknown:{reason}"), None);
        }
        for asset_rel in scan.included_assets {
            let Some(resolved_asset) = resolve_relative_asset(&cur_rs, &asset_rel) else {
                return ("unknown:invalid_include_asset_path".to_string(), None);
            };
            if !tree.blobs.contains_key(&resolved_asset) {
                return ("unknown:missing_include_asset".to_string(), None);
            }
            closure.insert(resolved_asset);
        }
        for mod_name in scan.mod_decls {
            let Some(target) = resolve_mod_decl(&cur_rs, &mod_name, &tree.blobs) else {
                return ("unknown:unresolved_mod_decl".to_string(), None);
            };
            if closure.insert(target.clone()) {
                queue.push_back(target);
            }
        }
        for qpath in scan.qualified_paths {
            let Some(targets) = resolve_qualified_path(&cur_rs, &qpath, &pkg_ident, &tree.blobs)
            else {
                return ("unknown:unresolved_rust_dep".to_string(), None);
            };
            for target in targets {
                if closure.insert(target.clone()) {
                    queue.push_back(target);
                }
            }
        }
    }

    let mut payload = String::from("rust_module_v1\n");
    for p in &closure {
        let Some(oid) = tree.blobs.get(p) else {
            return ("unknown:missing_blob_in_tree".to_string(), None);
        };
        payload.push_str(&format!("{p}|{oid}\n"));
    }
    (
        format!("rust_module:{}", sha256_bytes_hex(payload.as_bytes())),
        Some(closure.into_iter().collect()),
    )
}

/// Builds deterministic v1 unit dependency witnesses for a committed snapshot.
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

    let pkg_ident_for_lit = match &tree.crate_info {
        CrateEligibility::SingleCrate { pkg_ident } => pkg_ident.clone(),
        CrateEligibility::Ineligible(_) => String::new(),
    };

    for (uid, files, unit_tree_hash) in units {
        let files_csv = files.join(",");
        digest_rows.push((uid.clone(), files_csv, unit_tree_hash.clone()));

        if files.is_empty() {
            unit_witnesses.insert(uid.clone(), "unknown:empty_unit".to_string());
            continue;
        }
        if files.iter().all(|f| is_pure_doc_path(f)) {
            let mut payload = String::from("pure_doc_v1\n");
            let mut ok = true;
            let mut sorted_files = files.clone();
            sorted_files.sort();
            for f in &sorted_files {
                if let Some(oid) = tree.blobs.get(f) {
                    payload.push_str(&format!("{f}|{oid}\n"));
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
                        if let Some(src) = tree.read_blob_text(repo_root, p) {
                            let scan = scan_rust_source(&src, &pkg_ident_for_lit);
                            rust_string_literals
                                .insert(p.clone(), (scan.has_io_token, scan.string_literals));
                        }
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

/// Reverse non-`.rs` literal-reference guard: returns true if any `.rs` file in `unit_id`'s
/// closure contains file-I/O tokens AND a string literal matching any changed non-`.rs` path,
/// its basename (when >= 4 chars), or its parent directory prefix.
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
    for p in closure {
        if !p.ends_with(".rs") {
            continue;
        }
        let Some((has_io, lits)) = bundle.rust_string_literals.get(p) else {
            continue;
        };
        if !*has_io {
            continue;
        }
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
        let src = r#"
            // crate::fake_in_comment::x
            /* nested /* crate::also_fake::y */ comment */
            const MSG: &str = "crate::fake_in_string::z";
            mod helper;
            use crate::guard::{ledger, verify::run};
            fn f() {
                crate::config::resolve();
                let s = include_str!("../docs/consumed.md");
                let _ = s;
            }
        "#;
        let scan = scan_rust_source(src, "b3");
        assert_eq!(scan.fail_reason, None);
        assert_eq!(scan.mod_decls, vec!["helper".to_string()]);
        assert_eq!(
            scan.included_assets,
            vec!["../docs/consumed.md".to_string()]
        );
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

        // Fail-closed constructs
        assert_eq!(
            scan_rust_source("include!(concat!(env!(\"OUT_DIR\"), \"/gen.rs\"));", "b3")
                .fail_reason,
            Some("opaque_include_macro")
        );
        assert_eq!(
            scan_rust_source("#[path = \"other.rs\"] mod x;", "b3").fail_reason,
            Some("custom_mod_path_attr")
        );
        assert_eq!(
            scan_rust_source("const X: &str = include_str!(env!(\"P\"));", "b3").fail_reason,
            Some("dynamic_include_asset")
        );
        assert_eq!(
            scan_rust_source("use crate::guard::*;", "b3").fail_reason,
            Some("glob_import_unresolved")
        );
        assert_eq!(
            scan_rust_source("macro_rules! m { () => { mod hidden; }; }", "b3").fail_reason,
            Some("macro_module_or_include")
        );
    }

    #[test]
    fn v2911_c2_witness_roundtrip_and_validation() {
        let mut w = BTreeMap::new();
        w.insert("U01".to_string(), format!("pure_doc:{}", "a".repeat(64)));
        w.insert("U02".to_string(), format!("rust_module:{}", "b".repeat(64)));
        w.insert("U03".to_string(), "unknown:no_cargo_crate_root".to_string());
        let s = serialize_unit_witnesses(&w);
        let parsed = parse_unit_witnesses(&s).expect("valid witnesses");
        assert_eq!(parsed, w);
        assert!(parse_unit_witnesses("U01:pure_doc:short").is_err());
        assert!(parse_unit_witnesses("U01:bogus:abc").is_err());
    }
}
