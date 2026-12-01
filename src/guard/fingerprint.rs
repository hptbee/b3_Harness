use std::fmt::Write as _;

use crate::error::{fail, B3Error};
use crate::fs::{normalize_path_value, sha256_bytes_hex, sort_ordinal, split_csv_list};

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
}

fn push_unique_sorted(items: &[String], path_mode: bool) -> Vec<String> {
    let mut out = Vec::new();
    for raw in items {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed == "[]" || trimmed == "none" {
            continue;
        }
        let norm = if path_mode {
            normalize_path_value(trimmed)
        } else {
            trimmed.replace("\r\n", "\n")
        };
        if !norm.is_empty() && !out.iter().any(|x| x == &norm) {
            out.push(norm);
        }
    }
    sort_ordinal(out, false)
}

fn push_ordered_items(items: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for raw in items {
        let norm = raw.trim().replace("\r\n", "\n");
        if !norm.is_empty() {
            out.push(norm);
        }
    }
    out
}

fn write_framed_field(buf: &mut Vec<u8>, key: &str, values: &[String]) {
    let mut header = String::new();
    let _ = writeln!(header, "{key}:{}", values.len());
    buf.extend_from_slice(header.as_bytes());
    for v in values {
        let mut prefix = String::new();
        let _ = write!(prefix, "{}:", v.len());
        buf.extend_from_slice(prefix.as_bytes());
        buf.extend_from_slice(v.as_bytes());
        buf.push(b'\n');
    }
}

/// Produces canonical, length-prefixed bytes with unambiguous field and element boundaries.
pub fn canonical_contract_bytes(input: &ContractFingerprintInput) -> Vec<u8> {
    let depends_on = push_unique_sorted(&input.depends_on, false);
    let scope = push_unique_sorted(&input.scope, true);
    let acceptance_criteria = push_ordered_items(&input.acceptance_criteria);
    let reqs = push_unique_sorted(&input.reqs, false);
    let interfaces = push_unique_sorted(&input.interfaces, false);
    let consumed_outputs = push_unique_sorted(&input.consumed_outputs, false);
    let watched_paths = push_unique_sorted(&input.watched_paths, true);
    let claims = push_unique_sorted(&input.claims, false);
    let sources = push_unique_sorted(&input.sources, false);
    let evidence_conditions = push_unique_sorted(&input.evidence_conditions, false);
    let verification = push_ordered_items(&input.verification);

    let mut buf = Vec::with_capacity(256);
    buf.extend_from_slice(b"b3-contract-v1\n");
    write_framed_field(&mut buf, "depends_on", &depends_on);
    write_framed_field(&mut buf, "scope", &scope);
    write_framed_field(&mut buf, "acceptance_criteria", &acceptance_criteria);
    write_framed_field(&mut buf, "reqs", &reqs);
    write_framed_field(&mut buf, "interfaces", &interfaces);
    write_framed_field(&mut buf, "consumed_outputs", &consumed_outputs);
    write_framed_field(&mut buf, "watched_paths", &watched_paths);
    write_framed_field(&mut buf, "claims", &claims);
    write_framed_field(&mut buf, "sources", &sources);
    write_framed_field(&mut buf, "evidence_conditions", &evidence_conditions);
    write_framed_field(&mut buf, "verification", &verification);
    buf
}

/// Computes the lowercase 64-hex SHA-256 contract fingerprint after validating required contract fields.
pub fn hash_contract(input: &ContractFingerprintInput) -> Result<String, B3Error> {
    let has_scope_or_claims = !push_unique_sorted(&input.scope, true).is_empty()
        || !push_unique_sorted(&input.claims, false).is_empty();
    if !has_scope_or_claims {
        return Err(fail("FINGERPRINT_FAIL: missing --scope", 1));
    }
    if push_ordered_items(&input.acceptance_criteria).is_empty() {
        return Err(fail("FINGERPRINT_FAIL: missing --criteria", 1));
    }
    Ok(sha256_bytes_hex(&canonical_contract_bytes(input)))
}

/// Generates a canonical 64-hex SHA-256 task fingerprint from CSV `depends_on`, CSV `scope`, and `criteria`.
pub fn run(depends_on: &str, scope: &str, criteria: &[String]) -> Result<String, B3Error> {
    let input = ContractFingerprintInput {
        depends_on: split_csv_list(depends_on),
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
}
