use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use crate::error::{fail, B3Error};
use crate::fs::{
    normalize_path_value, normalize_repo_root, sort_ordinal, split_path_csv_checked,
    test_checkpoint_path, test_code_path, test_noise_file, test_path_match, test_test_path,
};
use crate::git::{
    git_err_detail, resolve_scope_target_and_base, run_git, run_git_paths_z, GitZMode,
};

const SKIP_SYMBOL_NAMES: &[&str] = &[
    "main",
    "init",
    "constructor",
    "render",
    "setup",
    "teardown",
    "default",
    "handler",
    "index",
    "test",
    "describe",
];

struct SymbolDecl {
    name: String,
    exported: bool,
}

fn trim_leading_ws(s: &str) -> &str {
    s.trim_start_matches([' ', '\t'])
}

fn consume_ident_min3(s: &str, allow_hyphen: bool) -> Option<(&str, &str)> {
    let bytes = s.as_bytes();
    if bytes.is_empty() || !(bytes[0].is_ascii_alphabetic() || bytes[0] == b'_') {
        return None;
    }
    let mut len = 1;
    while len < bytes.len() {
        let b = bytes[len];
        if b.is_ascii_alphanumeric() || b == b'_' || (allow_hyphen && b == b'-') {
            len += 1;
        } else {
            break;
        }
    }
    if len < 3 {
        None
    } else {
        Some((&s[..len], &s[len..]))
    }
}

fn strip_kw<'a>(s: &'a str, kw: &str) -> Option<&'a str> {
    let rest = s.strip_prefix(kw)?;
    if rest.starts_with([' ', '\t']) {
        Some(trim_leading_ws(rest))
    } else {
        None
    }
}

// ASCII JS identifier tail; the existing declaration-name minimum is separate.
fn js_ident_tail(s: &str) -> Option<&str> {
    let mut chars = s.bytes();
    let ident_start = |b: u8| b.is_ascii_alphabetic() || b == b'_' || b == b'$';
    if !chars.next().is_some_and(ident_start) {
        return None;
    }
    let len = 1 + chars
        .take_while(|b| ident_start(*b) || b.is_ascii_digit())
        .count();
    Some(trim_leading_ws(&s[len..]))
}

// A deliberately narrow TS type name: no generic, union, nested or multiline type.
fn ts_simple_type_tail(s: &str) -> Option<&str> {
    js_ident_tail(trim_leading_ws(s))
}

// Accept only a single-parameter function-type variable annotation followed
// by a real assignment; the existing RHS arrow recognizer handles the value.
fn ts_simple_arrow_initializer(s: &str) -> Option<&str> {
    let signature = trim_leading_ws(s.strip_prefix(':')?).strip_prefix('(')?;
    let param_type = js_ident_tail(trim_leading_ws(signature))?.strip_prefix(':')?;
    let after_param = ts_simple_type_tail(param_type)?.strip_prefix(')')?;
    let result_type = trim_leading_ws(after_param).strip_prefix("=>")?;
    let rhs = ts_simple_type_tail(result_type)?.strip_prefix('=')?;
    if rhs.starts_with(['>', '=']) {
        return None;
    }
    Some(rhs)
}

// Bounded, line-oriented RHS recognition; this is not a JS/TS parser.
fn js_arrow_rhs(rhs: &str, ts: bool) -> bool {
    if let Some(params) = rhs.strip_prefix('(') {
        return params.find(')').is_some_and(|close| {
            let tail = trim_leading_ws(&params[close + 1..]);
            tail.starts_with("=>")
                || (ts
                    && tail
                        .strip_prefix(':')
                        .and_then(ts_simple_type_tail)
                        .is_some_and(|rest| rest.starts_with("=>")))
        });
    }
    js_ident_tail(rhs).is_some_and(|tail| tail.starts_with("=>"))
}

fn extract_symbol_decl(file_path: &str, line_body: &str) -> Option<SymbolDecl> {
    let lower = file_path.to_ascii_lowercase();
    let ext = Path::new(&lower).extension()?.to_str()?;

    let mut sym_name: Option<&str> = None;
    let mut is_exp = false;

    match ext {
        "js" | "jsx" | "ts" | "tsx" | "mjs" | "cjs" => {
            let mut cur = trim_leading_ws(line_body);
            if let Some(after_exp) = strip_kw(cur, "export") {
                is_exp = true;
                cur = after_exp;
            }
            if let Some(after_def) = strip_kw(cur, "default") {
                cur = after_def;
            }
            if let Some(after_async) = strip_kw(cur, "async") {
                cur = after_async;
            }
            let kw_matched = ["function", "class", "interface", "type"]
                .iter()
                .find_map(|kw| strip_kw(cur, kw));
            if let Some(after_kw) = kw_matched {
                if let Some((name, _)) = consume_ident_min3(after_kw, false) {
                    sym_name = Some(name);
                }
            } else {
                // Reset default/async and inspect a const/let declaration's RHS.
                let mut cur_v = trim_leading_ws(line_body);
                let mut exp_v = false;
                if let Some(after_exp) = strip_kw(cur_v, "export") {
                    exp_v = true;
                    cur_v = after_exp;
                }
                if let Some(after_decl) =
                    strip_kw(cur_v, "const").or_else(|| strip_kw(cur_v, "let"))
                {
                    if let Some((name, after_name)) = consume_ident_min3(after_decl, false) {
                        let after_ws = trim_leading_ws(after_name);
                        let ts = matches!(ext, "ts" | "tsx");
                        let untyped = after_ws.strip_prefix('=');
                        let initializer = untyped.or_else(|| {
                            if ts {
                                ts_simple_arrow_initializer(after_ws)
                            } else {
                                None
                            }
                        });
                        if let Some(after_eq) = initializer {
                            let rhs = trim_leading_ws(after_eq);
                            let after_async = strip_kw(rhs, "async");
                            // Try the bare parameter first: async itself may be its name.
                            let is_arrow = js_arrow_rhs(rhs, ts)
                                || after_async.is_some_and(|tail| js_arrow_rhs(tail, ts))
                                || rhs.strip_prefix("async").is_some_and(|tail| {
                                    tail.starts_with('(') && js_arrow_rhs(tail, ts)
                                });
                            let fn_rhs = after_async.unwrap_or(rhs);
                            let is_fn_expr = fn_rhs.strip_prefix("function").is_some_and(|tail| {
                                tail.is_empty()
                                    || tail.starts_with(['(', '*', '/', '<', '\u{feff}'])
                                    || tail.chars().next().is_some_and(char::is_whitespace)
                            });
                            if is_arrow || (untyped.is_some() && is_fn_expr) {
                                is_exp = exp_v;
                                sym_name = Some(name);
                            }
                        }
                    }
                }
            }
        }
        "py" => {
            let mut cur = trim_leading_ws(line_body);
            if let Some(after_async) = strip_kw(cur, "async") {
                cur = after_async;
            }
            if let Some(after_kw) = strip_kw(cur, "def").or_else(|| strip_kw(cur, "class")) {
                if let Some((name, _)) = consume_ident_min3(after_kw, false) {
                    sym_name = Some(name);
                    is_exp = !name.starts_with('_');
                }
            }
        }
        "go" => {
            if let Some(after_func) = strip_kw(line_body, "func") {
                let mut cur = after_func;
                if cur.starts_with('(') {
                    if let Some(close) = cur.find(')') {
                        let after_recv = &cur[close + 1..];
                        if after_recv.starts_with([' ', '\t']) {
                            cur = trim_leading_ws(after_recv);
                        } else {
                            cur = "";
                        }
                    } else {
                        cur = "";
                    }
                }
                if let Some((name, after_name)) = consume_ident_min3(cur, false) {
                    if trim_leading_ws(after_name).starts_with('(') {
                        sym_name = Some(name);
                        is_exp = name.as_bytes()[0].is_ascii_uppercase();
                    }
                }
            } else if let Some(after_type) = strip_kw(line_body, "type") {
                if let Some((name, after_name)) = consume_ident_min3(after_type, false) {
                    if after_name.starts_with([' ', '\t']) {
                        sym_name = Some(name);
                        is_exp = name.as_bytes()[0].is_ascii_uppercase();
                    }
                }
            }
        }
        "cs" | "java" => {
            let cur = trim_leading_ws(line_body);
            let vis = ["public", "private", "internal", "protected"]
                .iter()
                .find_map(|v| strip_kw(cur, v).map(|rest| (*v, rest)));
            if let Some((vis_kw, mut rest)) = vis {
                loop {
                    let next = [
                        "static", "async", "virtual", "override", "sealed", "abstract",
                    ]
                    .iter()
                    .find_map(|m| strip_kw(rest, m));
                    match next {
                        Some(r) => rest = r,
                        None => break,
                    }
                }
                if let Some(after_kind) = ["class", "interface", "struct", "record", "enum"]
                    .iter()
                    .find_map(|k| strip_kw(rest, k))
                {
                    if let Some((name, _)) = consume_ident_min3(after_kind, false) {
                        sym_name = Some(name);
                        is_exp = vis_kw == "public";
                    }
                }
            }
        }
        "rs" => {
            let mut cur = trim_leading_ws(line_body);
            let mut has_pub = false;
            if let Some(after_pub) = cur.strip_prefix("pub") {
                if let Some(after_paren) = after_pub.strip_prefix('(') {
                    if let Some(close) = after_paren.find(')') {
                        let tail = &after_paren[close + 1..];
                        if tail.starts_with([' ', '\t']) {
                            has_pub = true;
                            cur = trim_leading_ws(tail);
                        }
                    }
                } else if after_pub.starts_with([' ', '\t']) {
                    has_pub = true;
                    cur = trim_leading_ws(after_pub);
                }
            }
            if let Some(after_async) = strip_kw(cur, "async") {
                cur = after_async;
            }
            if let Some(after_kind) = ["fn", "struct", "enum", "trait"]
                .iter()
                .find_map(|k| strip_kw(cur, k))
            {
                if let Some((name, _)) = consume_ident_min3(after_kind, false) {
                    sym_name = Some(name);
                    is_exp = has_pub;
                }
            }
        }
        "ps1" | "sh" => {
            let cur = trim_leading_ws(line_body);
            if let Some(after_fn) = strip_kw(cur, "function") {
                if let Some((name, _)) = consume_ident_min3(after_fn, true) {
                    sym_name = Some(name);
                    is_exp = false;
                }
            } else if ext == "sh" {
                if let Some((name, after_name)) = consume_ident_min3(line_body, false) {
                    if let Some(after_parens) = after_name.strip_prefix("()") {
                        if trim_leading_ws(after_parens).starts_with('{') {
                            sym_name = Some(name);
                            is_exp = false;
                        }
                    }
                }
            }
        }
        _ => {}
    }

    let name = sym_name?;
    if SKIP_SYMBOL_NAMES.contains(&name) {
        return None;
    }
    Some(SymbolDecl {
        name: name.to_string(),
        exported: is_exp,
    })
}

fn is_diff_hunk_header(ln: &str) -> bool {
    let Some(rest) = ln.strip_prefix("@@ -") else {
        return false;
    };
    let Some(sp) = rest.find(" +") else {
        return false;
    };
    let old_part = &rest[..sp];
    let after_plus = &rest[sp + 2..];
    let Some(end_sp) = after_plus.find(" @@") else {
        return false;
    };
    let new_part = &after_plus[..end_sp];
    let valid_nums = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit() || b == b',');
    valid_nums(old_part) && valid_nums(new_part)
}

fn is_rust_test_attr(trimmed: &str) -> bool {
    trimmed == "#[test]"
        || trimmed.starts_with("#[test]")
        || trimmed.starts_with("#[tokio::test")
        || trimmed.starts_with("#[async_std::test")
        || trimmed.starts_with("#[rstest")
}

fn should_skip_symbol_file(path_val: &str, ignored: &[String]) -> bool {
    path_val.is_empty()
        || test_checkpoint_path(path_val)
        || (!ignored.is_empty() && test_path_match(path_val, ignored))
        || test_noise_file(path_val)
        || !test_code_path(path_val)
}

fn record_added_symbol_line(
    file_path: &str,
    line: &str,
    is_rs: bool,
    pending_rust_test: &mut bool,
    added_by_file: &mut BTreeMap<String, BTreeMap<String, bool>>,
) {
    let tr = line.trim();
    if is_rs {
        if is_rust_test_attr(tr) {
            *pending_rust_test = true;
            return;
        }
        if *pending_rust_test && (tr.is_empty() || tr.starts_with("#[") || tr.starts_with("//")) {
            return;
        }
    }
    let sym_opt = extract_symbol_decl(file_path, line);
    let skip_as_test = *pending_rust_test && is_rs && line.contains("fn ") && sym_opt.is_some();
    if is_rs {
        *pending_rust_test = false;
    }
    if !skip_as_test {
        if let Some(sym) = sym_opt {
            let entry = added_by_file
                .entry(file_path.to_string())
                .or_default()
                .entry(sym.name)
                .or_insert(false);
            *entry = *entry || sym.exported;
        }
    }
}

fn strip_commit_prefix<'a>(raw: &'a str, commit_prefix: &str, has_target: bool) -> &'a str {
    if has_target {
        raw.strip_prefix(commit_prefix).unwrap_or(raw)
    } else {
        raw
    }
}

/// Detects removed symbols with dangling callers and newly added unreferenced
/// internal symbols across code files.
pub fn run(
    repo_root_raw: &str,
    base_sha_raw: &str,
    target_ref_raw: &str,
    ignore_dirty_paths: &str,
) -> Result<(String, i32), B3Error> {
    let ignored = split_path_csv_checked(ignore_dirty_paths, "SYMBOL_FAIL", true, None)?;
    let repo_root = normalize_repo_root(repo_root_raw)?;
    let scope = resolve_scope_target_and_base(
        &repo_root,
        target_ref_raw,
        base_sha_raw,
        &ignored,
        "SYMBOL_FAIL",
        "object",
    )?;
    let target_trim = scope.target_ref;
    let target_commit_sha = scope.target_commit_sha;
    let resolved_base = scope.base_sha;
    let cached_untracked = scope.cached_untracked;

    let no_env: [(&str, &str); 0] = [];
    let dl_args: Vec<&str> = if !target_trim.is_empty() {
        vec![
            "diff",
            "--no-color",
            "--no-ext-diff",
            "--no-renames",
            "-U0",
            &resolved_base,
            &target_commit_sha,
            "--",
        ]
    } else {
        vec![
            "diff",
            "--no-color",
            "--no-ext-diff",
            "--no-renames",
            "-U0",
            &resolved_base,
            "--",
        ]
    };
    let dl_res = run_git(&repo_root, &dl_args, &no_env, None)?;
    if dl_res.exit_code != 0 {
        return Err(fail(
            format!(
                "SYMBOL_FAIL: git diff -U0 failed: {}",
                git_err_detail(&dl_res)
            ),
            1,
        ));
    }

    let mut removed_by_file: BTreeMap<String, BTreeMap<String, bool>> = BTreeMap::new();
    let mut added_by_file: BTreeMap<String, BTreeMap<String, bool>> = BTreeMap::new();
    let mut old_file = String::new();
    let mut new_file = String::new();
    let mut skip_old = true;
    let mut skip_new = true;
    let mut in_hunk = false;
    let mut pending_rust_test = false;

    let dl_text = String::from_utf8_lossy(&dl_res.stdout);
    for raw_line in dl_text.lines() {
        let ln = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        if ln.starts_with("diff --git ") {
            old_file.clear();
            new_file.clear();
            skip_old = true;
            skip_new = true;
            in_hunk = false;
            pending_rust_test = false;
            continue;
        }
        if !in_hunk {
            if let Some(rest) = ln.strip_prefix("--- ") {
                if crate::guard::scope::is_diff_dev_null(rest) {
                    old_file.clear();
                    skip_old = true;
                } else {
                    old_file = crate::guard::scope::parse_git_diff_header_path(rest, "a/");
                    skip_old = should_skip_symbol_file(&old_file, &ignored);
                }
                continue;
            }
            if let Some(rest) = ln.strip_prefix("+++ ") {
                if crate::guard::scope::is_diff_dev_null(rest) {
                    new_file.clear();
                    skip_new = true;
                } else {
                    new_file = crate::guard::scope::parse_git_diff_header_path(rest, "b/");
                    skip_new = should_skip_symbol_file(&new_file, &ignored);
                }
                continue;
            }
        }
        if is_diff_hunk_header(ln) {
            in_hunk = true;
            pending_rust_test = false;
            continue;
        }
        if !in_hunk {
            continue;
        }
        if let Some(body) = ln.strip_prefix('-') {
            if !skip_old {
                if let Some(sym) = extract_symbol_decl(&old_file, body) {
                    let entry = removed_by_file
                        .entry(old_file.clone())
                        .or_default()
                        .entry(sym.name)
                        .or_insert(false);
                    *entry = *entry || sym.exported;
                }
            }
        } else if let Some(body) = ln.strip_prefix('+') {
            if !skip_new {
                let is_rs = new_file.to_ascii_lowercase().ends_with(".rs");
                record_added_symbol_line(
                    &new_file,
                    body,
                    is_rs,
                    &mut pending_rust_test,
                    &mut added_by_file,
                );
            }
        } else {
            pending_rust_test = false;
        }
    }

    if target_trim.is_empty() {
        let untracked = if let Some(cached) = cached_untracked {
            cached
        } else {
            run_git_paths_z(
                &repo_root,
                &["ls-files", "--others", "--exclude-standard", "-z"],
                GitZMode::Names,
                "SYMBOL_FAIL",
                &no_env,
            )?
        };
        for u in sort_ordinal(untracked, false) {
            if should_skip_symbol_file(&u, &ignored) {
                continue;
            }
            let full = repo_root.join(u.replace('/', std::path::MAIN_SEPARATOR_STR));
            if !full.is_file() {
                continue;
            }
            if let Some(bytes) = crate::fs::read_non_binary_file(&full) {
                let content = String::from_utf8_lossy(&bytes);
                let is_rs = u.to_ascii_lowercase().ends_with(".rs");
                let mut u_pending_test = false;
                for fl in content.lines() {
                    record_added_symbol_line(
                        &u,
                        fl,
                        is_rs,
                        &mut u_pending_test,
                        &mut added_by_file,
                    );
                }
            }
        }
    }

    let mut added_anywhere: HashMap<String, bool> = HashMap::new();
    let mut removed_anywhere: HashSet<String> = HashSet::new();
    for syms in added_by_file.values() {
        for (s_name, &is_exp) in syms {
            let entry = added_anywhere.entry(s_name.clone()).or_insert(false);
            *entry = *entry || is_exp;
        }
    }
    for syms in removed_by_file.values() {
        for s_name in syms.keys() {
            removed_anywhere.insert(s_name.clone());
        }
    }

    let mut removed_syms = Vec::new();
    let mut exported_removed = Vec::new();
    let mut dangling_refs = Vec::new();
    let mut orphan_internal = Vec::new();
    let mut rem_checked = HashSet::new();
    let commit_prefix = format!("{target_commit_sha}:");
    let mut rem_candidates: Vec<(&str, bool, &str)> = Vec::new();

    for (f, syms) in &removed_by_file {
        for (s_name, &is_exp) in syms {
            let in_same_file = added_by_file.get(f).is_some_and(|m| m.contains_key(s_name));
            let same_file_exp = added_by_file
                .get(f)
                .and_then(|m| m.get(s_name))
                .copied()
                .unwrap_or(false);
            let in_any_file = added_anywhere.contains_key(s_name);
            let any_file_exp = added_anywhere.get(s_name).copied().unwrap_or(false);

            if in_same_file {
                if !is_exp || same_file_exp {
                    continue;
                }
            } else if in_any_file && (!is_exp || any_file_exp) {
                continue;
            }

            if !removed_syms.iter().any(|x| x == s_name) {
                removed_syms.push(s_name.clone());
            }
            if is_exp && !exported_removed.iter().any(|x| x == s_name) {
                exported_removed.push(s_name.clone());
            }
            if !rem_checked.insert(s_name.clone()) {
                continue;
            }
            rem_candidates.push((s_name.as_str(), in_same_file, f.as_str()));
        }
    }

    let has_target = !target_trim.is_empty();
    let run_symbol_grep = |mode_flag: &str,
                           syms: &[&str],
                           scoped_raw: Option<&[String]>|
     -> Result<crate::process::CmdOutput, B3Error> {
        let mut args: Vec<&str> = Vec::with_capacity(syms.len() * 2 + 20);
        args.extend([
            "-c",
            "grep.lineNumber=false",
            "-c",
            "grep.column=false",
            "-c",
            "grep.heading=false",
            "-c",
            "grep.break=false",
            "-c",
            "color.grep=false",
            "-c",
            "color.ui=false",
            "grep",
            "--no-color",
        ]);
        if !has_target {
            args.push("--untracked");
        }
        args.extend(["-w", "-F", mode_flag, "-z"]);
        for &sym in syms {
            args.push("-e");
            args.push(sym);
        }
        if has_target {
            args.push(&target_commit_sha);
        }
        let mut owned_literals: Vec<String> = Vec::new();
        args.push("--");
        if let Some(paths) = scoped_raw {
            owned_literals.reserve(paths.len());
            for p in paths {
                owned_literals.push(format!(":(literal){p}"));
            }
            for lp in &owned_literals {
                args.push(lp.as_str());
            }
        } else {
            args.extend([".", ":(exclude).b3", ":(exclude)*.md"]);
        }
        crate::git::run_git_pathspecs(&repo_root, &args, &no_env, None)
    };

    let parse_grep_hit_files = |stdout: &[u8]| -> Vec<(String, String)> {
        let mut hits: Vec<(String, String)> = Vec::new();
        let mut seen_norm: HashSet<String> = HashSet::new();
        for raw_bytes in stdout.split(|&b| b == b'\0') {
            if raw_bytes.is_empty() {
                continue;
            }
            let raw_lossy = String::from_utf8_lossy(raw_bytes);
            let raw_path = strip_commit_prefix(raw_lossy.as_ref(), &commit_prefix, has_target);
            if raw_path.is_empty() {
                continue;
            }
            let np = normalize_path_value(raw_path);
            if should_skip_symbol_file(&np, &ignored) {
                continue;
            }
            if seen_norm.insert(np.clone()) {
                hits.push((raw_path.to_string(), np));
            }
        }
        hits
    };

    let count_grep_c_z_hits = |stdout: &[u8]| -> usize {
        let mut total = 0usize;
        let mut pos = 0usize;
        while pos < stdout.len() {
            let nl_rel = stdout[pos..].iter().position(|&b| b == b'\n');
            let nul_rel = stdout[pos..].iter().position(|&b| b == b'\0');
            if let Some(rel_nul) = nul_rel.filter(|&nu| !nl_rel.is_some_and(|nl| nl < nu)) {
                let nul_idx = pos + rel_nul;
                let raw_lossy = String::from_utf8_lossy(&stdout[pos..nul_idx]);
                let count_start = nul_idx + 1;
                let end_idx = stdout[count_start..]
                    .iter()
                    .position(|&b| b == b'\n')
                    .map_or(stdout.len(), |r| count_start + r);
                pos = if end_idx < stdout.len() {
                    end_idx + 1
                } else {
                    stdout.len()
                };

                let raw_path = strip_commit_prefix(raw_lossy.as_ref(), &commit_prefix, has_target);
                if raw_path.is_empty() {
                    continue;
                }
                let np = normalize_path_value(raw_path);
                if should_skip_symbol_file(&np, &ignored) {
                    continue;
                }
                let count_str = String::from_utf8_lossy(&stdout[count_start..end_idx]);
                total += count_str.trim().parse::<usize>().unwrap_or(0);
            } else {
                let end_idx = nl_rel.map_or(stdout.len(), |nl| pos + nl);
                let rec = &stdout[pos..end_idx];
                pos = if end_idx < stdout.len() {
                    end_idx + 1
                } else {
                    stdout.len()
                };
                if let Some(inner) = rec
                    .strip_prefix(b"Binary file ")
                    .and_then(|s| s.strip_suffix(b" matches"))
                {
                    let raw_lossy = String::from_utf8_lossy(inner);
                    let raw_path =
                        strip_commit_prefix(raw_lossy.as_ref(), &commit_prefix, has_target);
                    if !raw_path.is_empty() {
                        let np = normalize_path_value(raw_path);
                        if !should_skip_symbol_file(&np, &ignored) {
                            total += 1;
                        }
                    }
                }
            }
        }
        total
    };

    for chunk in rem_candidates.chunks(64) {
        let syms: Vec<&str> = chunk.iter().map(|&(s, _, _)| s).collect();
        let batch_res = run_symbol_grep("-l", &syms, None)?;
        if batch_res.exit_code > 1 {
            return Err(fail(
                format!("SYMBOL_FAIL: git grep failed for '{}'", syms[0]),
                1,
            ));
        }
        if batch_res.exit_code != 0 || batch_res.stdout.is_empty() {
            continue;
        }
        let batch_hits = parse_grep_hit_files(&batch_res.stdout);
        if batch_hits.is_empty() {
            continue;
        }
        if chunk.len() == 1 {
            let (s_name, in_same_file, f) = chunk[0];
            let count = batch_hits
                .iter()
                .filter(|(_, np)| !(in_same_file && np.as_str() == f))
                .count();
            if count > 0 {
                dangling_refs.push(format!("{s_name}({count}f)"));
            }
            continue;
        }
        let raw_scope: Vec<String> = batch_hits.iter().map(|(raw, _)| raw.clone()).collect();
        let scoped = (raw_scope.len() <= 200).then_some(raw_scope.as_slice());
        for &(s_name, in_same_file, f) in chunk {
            let g_res = run_symbol_grep("-l", &[s_name], scoped)?;
            if g_res.exit_code > 1 {
                return Err(fail(
                    format!("SYMBOL_FAIL: git grep failed for '{s_name}'"),
                    1,
                ));
            }
            if g_res.exit_code == 0 && !g_res.stdout.is_empty() {
                let count = parse_grep_hit_files(&g_res.stdout)
                    .into_iter()
                    .filter(|(_, np)| !(in_same_file && np.as_str() == f))
                    .count();
                if count > 0 {
                    dangling_refs.push(format!("{s_name}({count}f)"));
                }
            }
        }
    }

    let mut added_candidates: Vec<(&str, &str)> = Vec::new();
    for (f, syms) in &added_by_file {
        if test_test_path(f) {
            continue;
        }
        for (s_name, &is_exp) in syms {
            if is_exp || removed_anywhere.contains(s_name) {
                continue;
            }
            added_candidates.push((f.as_str(), s_name.as_str()));
        }
    }

    for chunk in added_candidates.chunks(64) {
        let scoped_storage: Vec<String>;
        let scoped = if chunk.len() == 1 {
            None
        } else {
            let mut syms: Vec<&str> = Vec::with_capacity(chunk.len());
            for &(_, s_name) in chunk {
                if !syms.contains(&s_name) {
                    syms.push(s_name);
                }
            }
            let batch_res = run_symbol_grep("-l", &syms, None)?;
            if batch_res.exit_code > 1 {
                return Err(fail(
                    format!("SYMBOL_FAIL: git grep failed for '{}'", syms[0]),
                    1,
                ));
            }
            if batch_res.exit_code != 0 || batch_res.stdout.is_empty() {
                for &(f, s_name) in chunk {
                    orphan_internal.push(format!("{f}:{s_name}"));
                }
                continue;
            }
            scoped_storage = parse_grep_hit_files(&batch_res.stdout)
                .into_iter()
                .map(|(raw, _)| raw)
                .collect();
            if scoped_storage.is_empty() {
                for &(f, s_name) in chunk {
                    orphan_internal.push(format!("{f}:{s_name}"));
                }
                continue;
            }
            (scoped_storage.len() <= 200).then_some(scoped_storage.as_slice())
        };

        for &(f, s_name) in chunk {
            let gc_res = run_symbol_grep("-c", &[s_name], scoped)?;
            if gc_res.exit_code > 1 {
                return Err(fail(
                    format!("SYMBOL_FAIL: git grep failed for '{s_name}'"),
                    1,
                ));
            }
            let line_hits = if gc_res.exit_code == 0 && !gc_res.stdout.is_empty() {
                count_grep_c_z_hits(&gc_res.stdout)
            } else {
                0
            };
            if line_hits <= 1 {
                orphan_internal.push(format!("{f}:{s_name}"));
            }
        }
    }

    let rem_out = if removed_syms.is_empty() {
        "none".to_string()
    } else {
        sort_ordinal(removed_syms, false).join(",")
    };
    let exp_out = if exported_removed.is_empty() {
        "none".to_string()
    } else {
        sort_ordinal(exported_removed, false).join(",")
    };
    let dan_out = if dangling_refs.is_empty() {
        "none".to_string()
    } else {
        sort_ordinal(dangling_refs, false).join(",")
    };
    let orp_out = if orphan_internal.is_empty() {
        "none".to_string()
    } else {
        sort_ordinal(orphan_internal, false).join(",")
    };

    let (term, code) = if dan_out != "none" {
        ("SYMBOL_FINDINGS", 2)
    } else if orp_out != "none" {
        ("SYMBOL_ADVISORY", 0)
    } else {
        ("SYMBOL_OK", 0)
    };

    let output = format!(
        "removed_symbols={rem_out}\nexported_removed={exp_out}\ndangling_refs={dan_out}\norphan_internal={orp_out}\n{term}"
    );
    Ok((output, code))
}

#[cfg(test)]
mod tests {
    use super::run;
    use crate::guard::test_support::{git_ok, init_test_repo};
    use std::fs;

    #[test]
    fn git_grep_word_boundary_matches_non_ascii_delimiters() {
        let (repo, _state) = init_test_repo("sym-utf8-boundary");
        fs::create_dir_all(repo.path.join("src")).expect("create src");
        fs::write(
            repo.path.join("src/a.rs"),
            "pub fn removedAlpha() {}\npub fn removedBeta() {}\n",
        )
        .expect("write a.rs");
        fs::write(
            repo.path.join("src/b.rs"),
            "// ref legacy note: removedAlpha—bar\n",
        )
        .expect("write b.rs");
        fs::write(
            repo.path.join("src/c.rs"),
            "// sentence ref: removedBeta。\n",
        )
        .expect("write c.rs");
        git_ok(&repo.path, &["add", "."]);
        git_ok(&repo.path, &["commit", "-m", "init"]);
        let base_sha = git_ok(&repo.path, &["rev-parse", "HEAD"]);

        // Remove both symbols (multi-symbol batch chunk) while non-ASCII punctuation references stay in tree,
        // and verify an added internal function referenced only by a binary file is not flagged orphan.
        fs::write(
            repo.path.join("src/a.rs"),
            "pub fn untouched() {}\nfn addedBinUsed() {}\n",
        )
        .expect("update a.rs");
        fs::write(
            repo.path.join("src/bin_ref.rs"),
            b"// header\n\x00\x01addedBinUsed\x00\x02\n",
        )
        .expect("write binary ref");

        let root_str = repo.as_str();
        let (out, code) = run(&root_str, &base_sha, "", "").expect("symbol run");
        assert_eq!(code, 2, "{out}");
        assert!(out.contains("removedAlpha(1f)"), "{out}");
        assert!(out.contains("removedBeta(1f)"), "{out}");
        assert!(!out.contains("addedBinUsed"), "{out}");
        assert!(out.contains("SYMBOL_FINDINGS"), "{out}");
    }
}
