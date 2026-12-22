//! Zero-dependency deterministic property and boundary-fuzzing helpers for B3 Harness v2.9.3
//! reliability suites (Rust MSRV 1.75, stdlib only).
//!
//! Single-owner integration binary mount convention (`D3`, `F01`):
//! - `tests/guard_security_and_behavior.rs` owns `tests/reliability/parser_roundtrips.rs`
//! - `tests/run_intelligence.rs` owns `tests/reliability/sequence_model.rs`
//! - `tests/plan_intelligence.rs` owns `tests/reliability/concurrency_and_sensitivity.rs`
//! - `tests/eval_contracts.rs` owns recursive `src/guard/**/*.rs` & zero-dep fitness checks

#![allow(dead_code)]

use std::panic::{self, AssertUnwindSafe};

pub const DEFAULT_BASE_SEED: u64 = 0xB302_0903_0000_0001;

/// Cross-platform deterministic SplitMix64 PRNG (identical output on Windows, Linux, and macOS).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SeededRng {
    state: u64,
}

impl SeededRng {
    pub const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    pub fn gen_range(&mut self, upper: usize) -> usize {
        assert!(upper > 0, "gen_range upper bound must be > 0");
        (self.next_u64() % (upper as u64)) as usize
    }

    pub fn gen_inclusive(&mut self, lo: usize, hi: usize) -> usize {
        assert!(lo <= hi, "gen_inclusive requires lo <= hi");
        lo + self.gen_range(hi - lo + 1)
    }

    pub fn gen_bool(&mut self, numerator: u32, denominator: u32) -> bool {
        assert!(denominator > 0, "gen_bool denominator must be > 0");
        (self.next_u64() % (denominator as u64)) < (numerator as u64)
    }

    pub fn choose<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        assert!(!items.is_empty(), "choose requires non-empty slice");
        &items[self.gen_range(items.len())]
    }

    pub fn gen_ascii_ident(&mut self, min_len: usize, max_len: usize) -> String {
        const ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";
        let len = self.gen_inclusive(min_len.max(1), max_len.max(min_len.max(1)));
        let mut out = String::with_capacity(len);
        // First char is always alphabetic so identifiers are valid across tokens/paths.
        out.push((b'a' + (self.gen_range(26) as u8)) as char);
        for _ in 1..len {
            let b = ALPHABET[self.gen_range(ALPHABET.len())];
            out.push(b as char);
        }
        out
    }

    /// Generates a mix of valid, boundary, and malformed path/token strings for parser fuzzing.
    pub fn gen_boundary_input(&mut self) -> String {
        const BOUNDARY_CORPUS: &[&str] = &[
            "",
            "   ",
            "src/app/[id]/page.tsx",
            "src/routes/[...slug]/+page.ts",
            "src/my file/with spaces.rs",
            "src/trailing-space.rs ",
            " src/leading-space.rs",
            "src/has,comma.rs",
            "src/has|pipe.rs",
            "src/has;semi.rs",
            "src/has:colon.rs",
            "src/tệp/日本語/模块.rs",
            "../escape/secret.rs",
            "/abs/unix/path.rs",
            "/private/var/folders/ab/repo/src/lib.rs",
            r"\\?\C:\repo\src\lib.rs",
            r"\\?\UNC\server\share\src\lib.rs",
            r"C:relative\drive.rs",
            r"C:\abs\win\path.rs",
            "src/crlf\r\nline.rs",
            "src/nul\0byte.rs",
            "src/ctrl\x07bell.rs",
            "[src/a.rs,src/b.rs]",
            "src/a/../b/./c.rs",
        ];
        if self.gen_bool(2, 3) {
            (*self.choose(BOUNDARY_CORPUS)).to_string()
        } else {
            let a = *self.choose(BOUNDARY_CORPUS);
            let b = *self.choose(BOUNDARY_CORPUS);
            let sep = *self.choose(&["/", "\\", "|", ",", "\r\n", "\n", " ", "="]);
            format!("{a}{sep}{b}")
        }
    }

    /// Generates an acyclic task dependency list (`deps[i]` only references `j < i`).
    pub fn gen_dag(&mut self, task_count: usize) -> Vec<Vec<usize>> {
        let mut deps = Vec::with_capacity(task_count);
        for i in 0..task_count {
            let mut task_deps = Vec::new();
            for j in 0..i {
                if self.gen_bool(1, 3) {
                    task_deps.push(j);
                }
            }
            deps.push(task_deps);
        }
        deps
    }
}

/// Deterministic FNV-1a-64 + SplitMix64 finalizer (cross-platform; never uses randomized `DefaultHasher`).
pub fn derive_trial_seed(base_seed: u64, suite: &str, trial_idx: usize) -> u64 {
    let mut h: u64 = 0xCBF2_9CE4_8422_2325 ^ base_seed;
    for &b in suite.as_bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01B3);
    }
    h ^= (trial_idx as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let mut rng = SeededRng::new(h);
    rng.next_u64()
}

pub fn parse_seed_str(raw: &str) -> Result<u64, String> {
    let trimmed = raw.trim();
    if let Some(hex) = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
    {
        u64::from_str_radix(hex, 16).map_err(|e| format!("invalid hex seed '{trimmed}': {e}"))
    } else {
        trimmed
            .parse::<u64>()
            .map_err(|e| format!("invalid decimal seed '{trimmed}': {e}"))
    }
}

pub fn env_test_seed() -> Option<u64> {
    std::env::var("B3_TEST_SEED")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(|s| parse_seed_str(&s).expect("valid B3_TEST_SEED"))
}

/// Returns `B3_PROP_CASES` when set, otherwise `default_cases` (separating fast deterministic CI
/// defaults from opt-in extended stress/fuzz sweeps per F06).
pub fn configured_cases(default_cases: usize) -> usize {
    match std::env::var("B3_PROP_CASES") {
        Ok(raw) if !raw.trim().is_empty() => raw
            .trim()
            .parse::<usize>()
            .expect("valid positive usize B3_PROP_CASES")
            .max(1),
        _ => default_cases.max(1),
    }
}

fn panic_payload_to_string(payload: Box<dyn std::any::Any + Send>) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "non-string panic payload".to_string()
    }
}

/// Runs `default_cases` (or `B3_PROP_CASES`) deterministic seeded trials, or exactly 1 replay trial
/// when `B3_TEST_SEED` is set. Any failure panics with exact `REPRO_SEED=0x...` / `B3_TEST_SEED=0x...`.
pub fn run_seeded_trials<F>(suite: &str, default_cases: usize, mut f: F) -> usize
where
    F: FnMut(usize, u64, &mut SeededRng),
{
    if let Some(exact_seed) = env_test_seed() {
        let mut rng = SeededRng::new(exact_seed);
        let res = panic::catch_unwind(AssertUnwindSafe(|| f(0, exact_seed, &mut rng)));
        if let Err(payload) = res {
            let msg = panic_payload_to_string(payload);
            panic!(
                "seeded trial failed: suite={suite} trial=0/1 REPRO_SEED=0x{exact_seed:016x} \
                 B3_TEST_SEED=0x{exact_seed:016x}\n{msg}"
            );
        }
        return 1;
    }

    let cases = configured_cases(default_cases);
    for idx in 0..cases {
        let seed = derive_trial_seed(DEFAULT_BASE_SEED, suite, idx);
        let mut rng = SeededRng::new(seed);
        let res = panic::catch_unwind(AssertUnwindSafe(|| f(idx, seed, &mut rng)));
        if let Err(payload) = res {
            let msg = panic_payload_to_string(payload);
            panic!(
                "seeded trial failed: suite={suite} trial={idx}/{cases} \
                 REPRO_SEED=0x{seed:016x} B3_TEST_SEED=0x{seed:016x}\n{msg}"
            );
        }
    }
    cases
}
