use std::io::Write as _;

use crate::error::{fail, B3Error};
use crate::fs::{normalize_path_value, sha256_bytes_hex, sort_ordinal, split_csv_list};

/// Version tag for the canonical B3 fingerprint contract shared across PR B, PR D, and PR E (F05).
pub const CANONICAL_FINGERPRINT_VERSION: &str = "b3-fp-v1";

/// Distinct canonical fingerprint layers separating whole-plan identity from task-local
/// contract identity, relevant input closure, and verified output identity (F05).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CanonicalFingerprintBundle {
    pub version: String,
    pub plan_fingerprint: String,
    pub task_contract_fingerprint: String,
    pub input_closure_hash: String,
    pub output_identity: String,
}

/// Computes the versioned 64-hex whole-plan fingerprint from normalized plan Markdown
/// and optional evidence index Markdown.
pub fn compute_whole_plan_fingerprint(plan_md: &str, evidence_md: Option<&str>) -> String {
    let norm_plan = plan_md.replace("\r\n", "\n");
    let norm_ev = evidence_md.map(|e| e.replace("\r\n", "\n"));
    let mut buf =
        Vec::with_capacity(norm_plan.len() + norm_ev.as_ref().map_or(0, String::len) + 64);
    buf.extend_from_slice(CANONICAL_FINGERPRINT_VERSION.as_bytes());
    buf.extend_from_slice(b"\nkind=whole-plan\n");
    let _ = write!(buf, "plan:{}:", norm_plan.len());
    buf.extend_from_slice(norm_plan.as_bytes());
    buf.push(b'\n');
    match norm_ev {
        Some(ref ev) => {
            let _ = write!(buf, "evidence:{}:", ev.len());
            buf.extend_from_slice(ev.as_bytes());
            buf.push(b'\n');
        }
        None => {
            buf.extend_from_slice(b"evidence:none\n");
        }
    }
    sha256_bytes_hex(&buf)
}

/// Computes a versioned 64-hex input closure hash from normalized relevant paths.
pub fn compute_input_closure_hash(items: &[String]) -> String {
    let norm = push_unique_sorted(items, true, true);
    let mut buf = Vec::with_capacity(128);
    buf.extend_from_slice(CANONICAL_FINGERPRINT_VERSION.as_bytes());
    buf.extend_from_slice(b"\nkind=input-closure\n");
    write_framed_field(&mut buf, "inputs", &norm);
    sha256_bytes_hex(&buf)
}

/// Formats a canonical verified output identity binding `(head_sha, tree_hash)`.
pub fn format_output_identity(head_sha: &str, tree_hash: &str) -> String {
    format!("{}:{}", head_sha.trim(), tree_hash.trim())
}

/// Structured inputs defining an effective task or research-unit contract.
/// Global plan version and unrelated prose are intentionally excluded.
#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub struct ContractFingerprintInput {
    pub depends_on: Vec<String>,
    pub scope: Vec<String>,
    pub acceptance_criteria: Vec<String>,
    pub reqs: Vec<String>,
    pub interfaces: Vec<String>,
    pub consumed_outputs: Vec<String>,
    pub watched_paths: Vec<String>,
    pub claims: Vec<String>,
    pub sources: Vec<String>,
    pub evidence_conditions: Vec<String>,
    pub verification: Vec<String>,
    pub required_cases: Vec<String>,
}

fn push_unique_sorted(items: &[String], path_mode: bool, drop_none_sentinel: bool) -> Vec<String> {
    let mut out = Vec::with_capacity(items.len());
    for raw in items {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed == "[]" || (drop_none_sentinel && trimmed == "none") {
            continue;
        }
        let norm = if path_mode {
            normalize_path_value(trimmed)
        } else {
            trimmed.replace("\r\n", "\n")
        };
        if !norm.is_empty() {
            out.push(norm);
        }
    }
    let mut out = sort_ordinal(out, false);
    out.dedup();
    out
}

fn push_ordered_items(items: &[String]) -> Vec<String> {
    let mut out = Vec::with_capacity(items.len());
    for raw in items {
        let norm = raw.trim().replace("\r\n", "\n");
        if !norm.is_empty() {
            out.push(norm);
        }
    }
    out
}

fn write_framed_field(buf: &mut Vec<u8>, key: &str, values: &[String]) {
    let _ = writeln!(buf, "{key}:{}", values.len());
    for v in values {
        let _ = write!(buf, "{}:", v.len());
        buf.extend_from_slice(v.as_bytes());
        buf.push(b'\n');
    }
}

struct NormalizedContractFields {
    depends_on: Vec<String>,
    scope: Vec<String>,
    acceptance_criteria: Vec<String>,
    reqs: Vec<String>,
    interfaces: Vec<String>,
    consumed_outputs: Vec<String>,
    watched_paths: Vec<String>,
    claims: Vec<String>,
    sources: Vec<String>,
    evidence_conditions: Vec<String>,
    verification: Vec<String>,
    required_cases: Vec<String>,
}

fn normalize_contract_fields(input: &ContractFingerprintInput) -> NormalizedContractFields {
    NormalizedContractFields {
        depends_on: push_unique_sorted(&input.depends_on, false, false),
        scope: push_unique_sorted(&input.scope, true, true),
        acceptance_criteria: push_ordered_items(&input.acceptance_criteria),
        reqs: push_unique_sorted(&input.reqs, false, true),
        interfaces: push_unique_sorted(&input.interfaces, false, true),
        consumed_outputs: push_unique_sorted(&input.consumed_outputs, false, true),
        watched_paths: push_unique_sorted(&input.watched_paths, true, true),
        claims: push_unique_sorted(&input.claims, false, true),
        sources: push_unique_sorted(&input.sources, false, true),
        evidence_conditions: push_unique_sorted(&input.evidence_conditions, false, true),
        verification: push_ordered_items(&input.verification),
        required_cases: push_unique_sorted(
            &input
                .required_cases
                .iter()
                .map(|raw| {
                    crate::guard::test_proof::RequiredTestCase::parse(raw)
                        .map(|c| c.canonical_id())
                        .unwrap_or_else(|_| raw.clone())
                })
                .collect::<Vec<_>>(),
            false,
            true,
        ),
    }
}

fn encode_normalized_contract(fields: &NormalizedContractFields) -> Vec<u8> {
    let mut buf = Vec::with_capacity(256);
    buf.extend_from_slice(b"b3-contract-v1\n");
    write_framed_field(&mut buf, "depends_on", &fields.depends_on);
    write_framed_field(&mut buf, "scope", &fields.scope);
    write_framed_field(&mut buf, "acceptance_criteria", &fields.acceptance_criteria);
    write_framed_field(&mut buf, "reqs", &fields.reqs);
    write_framed_field(&mut buf, "interfaces", &fields.interfaces);
    write_framed_field(&mut buf, "consumed_outputs", &fields.consumed_outputs);
    write_framed_field(&mut buf, "watched_paths", &fields.watched_paths);
    write_framed_field(&mut buf, "claims", &fields.claims);
    write_framed_field(&mut buf, "sources", &fields.sources);
    write_framed_field(&mut buf, "evidence_conditions", &fields.evidence_conditions);
    write_framed_field(&mut buf, "verification", &fields.verification);
    if !fields.required_cases.is_empty() {
        write_framed_field(&mut buf, "required_cases", &fields.required_cases);
    }
    buf
}

/// Produces canonical, length-prefixed bytes with unambiguous field and element boundaries.
pub fn canonical_contract_bytes(input: &ContractFingerprintInput) -> Vec<u8> {
    encode_normalized_contract(&normalize_contract_fields(input))
}

/// Computes the lowercase 64-hex SHA-256 contract fingerprint after validating required contract fields.
pub fn hash_contract(input: &ContractFingerprintInput) -> Result<String, B3Error> {
    let fields = normalize_contract_fields(input);
    let has_scope_or_claims = !fields.scope.is_empty() || !fields.claims.is_empty();
    if !has_scope_or_claims {
        return Err(fail("FINGERPRINT_FAIL: missing --scope", 1));
    }
    if fields.acceptance_criteria.is_empty() {
        return Err(fail("FINGERPRINT_FAIL: missing --criteria", 1));
    }
    Ok(sha256_bytes_hex(&encode_normalized_contract(&fields)))
}

/// Generates a canonical 64-hex SHA-256 task fingerprint from CSV `depends_on`, CSV `scope`, and `criteria`.
pub fn run(depends_on: &str, scope: &str, criteria: &[String]) -> Result<String, B3Error> {
    let input = ContractFingerprintInput {
        depends_on: crate::guard::plan::task_id_list(depends_on),
        scope: split_csv_list(scope),
        acceptance_criteria: criteria.to_vec(),
        ..Default::default()
    };
    hash_contract(&input)
}

/// Generates a canonical 64-hex SHA-256 task/unit fingerprint for extended structured contracts.
pub fn run_extended(input: &ContractFingerprintInput) -> Result<String, B3Error> {
    hash_contract(input)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fs::is_hex64_lower;

    #[test]
    fn canonical_normalization_and_collision_resistance() {
        let a = run("T002, T001", "src\\a.ts, ./src/b.ts", &["AC1: ok".into()]).unwrap();
        let b = run("T001,T002", "src/b.ts, src/a.ts", &[" AC1: ok ".into()]).unwrap();
        assert!(is_hex64_lower(&a));
        assert_eq!(a, b);

        // Field boundary collisions (`|`, `;`, `,`, newlines) cannot collide under length-prefixed framing
        let pipe1 = hash_contract(&ContractFingerprintInput {
            scope: vec!["a|b".into()],
            acceptance_criteria: vec!["c".into()],
            ..Default::default()
        })
        .unwrap();
        let pipe2 = hash_contract(&ContractFingerprintInput {
            scope: vec!["a".into()],
            acceptance_criteria: vec!["b|c".into()],
            ..Default::default()
        })
        .unwrap();
        assert_ne!(pipe1, pipe2);

        let semi1 = hash_contract(&ContractFingerprintInput {
            scope: vec!["src/a.rs".into()],
            acceptance_criteria: vec!["a; b".into()],
            ..Default::default()
        })
        .unwrap();
        let semi2 = hash_contract(&ContractFingerprintInput {
            scope: vec!["src/a.rs".into()],
            acceptance_criteria: vec!["a".into(), "b".into()],
            ..Default::default()
        })
        .unwrap();
        assert_ne!(semi1, semi2);

        let inj1 = canonical_contract_bytes(&ContractFingerprintInput {
            scope: vec!["a\nreqs:1\n1:X".into()],
            acceptance_criteria: vec!["AC1".into()],
            ..Default::default()
        });
        let inj2 = canonical_contract_bytes(&ContractFingerprintInput {
            scope: vec!["a".into()],
            reqs: vec!["X".into()],
            acceptance_criteria: vec!["AC1".into()],
            ..Default::default()
        });
        assert_ne!(inj1, inj2);
        assert_ne!(sha256_bytes_hex(&inj1), sha256_bytes_hex(&inj2));
    }

    #[test]
    fn extended_fields_change_fingerprint_and_reject_empty_inputs() {
        let base = ContractFingerprintInput {
            depends_on: vec!["T001@output_ready".into()],
            scope: vec!["src/a.rs".into()],
            acceptance_criteria: vec!["AC1: ok".into()],
            reqs: vec!["REQ-1".into()],
            interfaces: vec!["Produces: fn run()".into()],
            consumed_outputs: vec!["T001:schema".into()],
            watched_paths: vec!["Cargo.toml".into()],
            claims: vec!["C001".into()],
            sources: vec!["S001@abc".into()],
            evidence_conditions: vec!["OS=linux".into()],
            verification: vec!["cargo test".into()],
            required_cases: Vec::new(),
        };
        let fp_base = run_extended(&base).unwrap();

        let mut mod_req = base.clone();
        mod_req.reqs = vec!["REQ-2".into()];
        assert_ne!(fp_base, run_extended(&mod_req).unwrap());

        let mut mod_src = base.clone();
        mod_src.sources = vec!["S001@def".into()];
        assert_ne!(fp_base, run_extended(&mod_src).unwrap());

        assert!(run("[]", "", &["AC1".into()]).is_err());
        assert!(run("[]", "src/a.rs", &[]).is_err());
    }

    #[test]
    fn depends_on_preserves_case_sensitive_none_and_explicit_bracketed_none() {
        let empty = run("none", "src/a.rs", &["AC1".into()]).unwrap();
        let lower_explicit = run("[none]", "src/a.rs", &["AC1".into()]).unwrap();
        let upper = run("NONE", "src/a.rs", &["AC1".into()]).unwrap();
        let title = run("None", "src/a.rs", &["AC1".into()]).unwrap();
        assert_eq!(empty, run("[]", "src/a.rs", &["AC1".into()]).unwrap());
        assert_ne!(empty, lower_explicit);
        assert_ne!(empty, upper);
        assert_ne!(empty, title);
        assert_ne!(lower_explicit, upper);
        assert_ne!(lower_explicit, title);
        assert_ne!(upper, title);
    }

    #[test]
    fn canonical_whole_plan_and_input_closure_fingerprints_are_versioned_and_distinct() {
        let p_lf = compute_whole_plan_fingerprint("# Plan\n- version: 1\n", None);
        let p_crlf = compute_whole_plan_fingerprint("# Plan\r\n- version: 1\r\n", None);
        assert!(is_hex64_lower(&p_lf));
        assert_eq!(p_lf, p_crlf);

        let p_with_ev =
            compute_whole_plan_fingerprint("# Plan\n- version: 1\n", Some("| S01 | a.md |\n"));
        assert_ne!(p_lf, p_with_ev);

        let c1 = compute_input_closure_hash(&["src\\b.rs".into(), "./src/a.rs".into()]);
        let c2 = compute_input_closure_hash(&["src/a.rs".into(), "src/b.rs".into()]);
        assert!(is_hex64_lower(&c1));
        assert_eq!(c1, c2);
        assert_eq!(
            format_output_identity("a".repeat(40).as_str(), "b".repeat(40).as_str()),
            format!("{}:{}", "a".repeat(40), "b".repeat(40))
        );
    }
}
