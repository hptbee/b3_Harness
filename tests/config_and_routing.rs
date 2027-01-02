//! Cross-platform integration and security tests for unified TOML configuration,
//! 5-layer precedence, adaptive model routing, bounded escalation, and TOML-only validation.

mod common;

use b3::json::{parse_json, JsonValue};
use common::{clone_seeded_git_repo, create_dir_link, git_in, write_lf, TempDirGuard};
use std::fs;
use std::path::Path;

const ALL_CONFIG_ENVS: &[&str] = &[
    "B3_CONFIG_PERSONAL",
    "B3_MODEL_ROUTING",
    "B3_MAX_CONCURRENCY",
    "B3_EXECUTION_MODE",
    "B3_CLARIFICATION_GATE",
    "B3_UNDERSTANDING_THRESHOLD",
    "B3_HOOK_MODE",
    "B3_CONTEXT_MODE",
];

fn run_cfg(args: &[&str], cwd: Option<&Path>, set_env: &[(&str, &str)]) -> (i32, String, String) {
    common::run_b3_env(args, cwd, set_env, ALL_CONFIG_ENVS)
}

fn parse_json_output(out: &str) -> JsonValue {
    parse_json(out).unwrap_or_else(|e| panic!("invalid JSON ({e}):\n{out}"))
}

#[test]
fn config_loading_defaults_partial_fallback_validate_and_forbidden_policy() {
    let tmp = TempDirGuard::new("cfg-load-val");
    let home = tmp.path.join("home");
    let repo = tmp.path.join("repo");
    fs::create_dir_all(&home).unwrap();
    clone_seeded_git_repo(&repo);

    let h_str = home.to_str().unwrap();
    let r_str = repo.to_str().unwrap();

    // 1. Missing files -> built-in defaults + valid
    let (c_val0, out_val0, err_val0) = run_cfg(
        &[
            "config",
            "validate",
            "--repo-root",
            r_str,
            "--user-home",
            h_str,
        ],
        None,
        &[],
    );
    assert_eq!(c_val0, 0, "{out_val0}\n{err_val0}");
    assert!(out_val0.contains("CONFIG_VALID:"), "{out_val0}");

    let (c_show0, out_show0, err_show0) = run_cfg(
        &[
            "config",
            "show",
            "--repo-root",
            r_str,
            "--user-home",
            h_str,
            "--sources",
            "--json",
        ],
        None,
        &[],
    );
    assert_eq!(c_show0, 0, "{out_show0}\n{err_show0}");
    let j0 = parse_json_output(&out_show0);
    assert_eq!(j0.get("files_read").and_then(|v| v.as_i64()), Some(0));
    assert_eq!(
        j0.get("values")
            .and_then(|v| v.get("models.routing"))
            .and_then(JsonValue::as_str),
        Some("adaptive")
    );
    assert_eq!(
        j0.get("sources")
            .and_then(|v| v.get("models.routing"))
            .and_then(JsonValue::as_str),
        Some("default")
    );
    assert_eq!(
        j0.get("values")
            .and_then(|v| v.get("review.max_iterations"))
            .and_then(|v| v.as_i64()),
        Some(5)
    );

    // 2. Partial/invalid TOML values warn and fall back per-field across project -> personal -> default
    write_lf(
        &home.join(".b3/config.toml"),
        r#"
[models]
routing = "fixed"
max_escalations = 1

[planning]
understanding_threshold = 91
clarification_gate = true
"#,
    );
    write_lf(
        &repo.join(".b3/config.toml"),
        r#"
[models]
routing = "bogus-mode"
auto_escalate = false

[planning]
understanding_threshold = "not-a-number"

[review.sizing]
xs_max_loc = 500
s_max_loc = 200
"#,
    );

    let (c_show1, out_show1, err_show1) = run_cfg(
        &[
            "config",
            "show",
            "--repo-root",
            r_str,
            "--user-home",
            h_str,
            "--sources",
            "--json",
        ],
        None,
        &[],
    );
    assert_eq!(c_show1, 0, "{out_show1}\n{err_show1}");
    let j1 = parse_json_output(&out_show1);
    assert_eq!(j1.get("files_read").and_then(|v| v.as_i64()), Some(2));
    let warnings = j1
        .get("warnings")
        .and_then(JsonValue::as_array)
        .expect("warnings array");
    assert!(warnings.len() >= 3, "expected warnings: {out_show1}");

    let vals1 = j1.get("values").unwrap();
    let srcs1 = j1.get("sources").unwrap();
    // Invalid project routing falls back to personal ("fixed")
    assert_eq!(
        vals1.get("models.routing").and_then(JsonValue::as_str),
        Some("fixed")
    );
    assert_eq!(
        srcs1.get("models.routing").and_then(JsonValue::as_str),
        Some("personal")
    );
    // Valid project auto_escalate overrides default
    assert_eq!(
        vals1
            .get("models.auto_escalate")
            .and_then(JsonValue::as_bool),
        Some(false)
    );
    assert_eq!(
        srcs1
            .get("models.auto_escalate")
            .and_then(JsonValue::as_str),
        Some("project")
    );
    // Invalid project threshold falls back to personal (91)
    assert_eq!(
        vals1
            .get("planning.understanding_threshold")
            .and_then(|v| v.as_i64()),
        Some(91)
    );
    assert_eq!(
        srcs1
            .get("planning.understanding_threshold")
            .and_then(JsonValue::as_str),
        Some("personal")
    );
    // Invalid project review.sizing reverts cleanly to default (xs_max_loc = 100)
    assert_eq!(
        vals1
            .get("review.sizing.xs_max_loc")
            .and_then(|v| v.as_i64()),
        Some(100)
    );
    assert_eq!(
        srcs1
            .get("review.sizing.xs_max_loc")
            .and_then(JsonValue::as_str),
        Some("default")
    );

    // 3. `b3 config validate` rejects invalid values, duplicate keys, duplicate tables, unknown keys, dual-format policy
    for (label, proj_toml) in [
        ("invalid-val", "[models]\nrouting = \"bogus\"\n"),
        (
            "dup-key",
            "[models]\nrouting = \"adaptive\"\nrouting = \"fixed\"\n",
        ),
        (
            "dup-table",
            "[models]\nrouting = \"adaptive\"\n[models]\nfallback = \"next\"\n",
        ),
        ("unknown-key", "[models]\nnonexistent_flag = true\n"),
        ("unknown-section", "[unknown_section]\nfoo = 1\n"),
    ] {
        fs::write(
            home.join(".b3/config.toml"),
            "[models]\nrouting = \"adaptive\"\n",
        )
        .unwrap();
        write_lf(&repo.join(".b3/config.toml"), proj_toml);
        let (cv, out_v, err_v) = run_cfg(
            &[
                "config",
                "validate",
                "--repo-root",
                r_str,
                "--user-home",
                h_str,
            ],
            None,
            &[],
        );
        assert_eq!(cv, 1, "{label} must fail validate: {out_v}\n{err_v}");
        assert!(
            out_v.contains("CONFIG_INVALID:") || err_v.contains("CONFIG_INVALID:"),
            "{label}: {out_v}\n{err_v}"
        );
    }

    // Valid config passes validate, then dual-format policy fails validate
    write_lf(
        &repo.join(".b3/config.toml"),
        "[models]\nrouting = \"adaptive\"\n",
    );
    write_lf(
        &repo.join(".b3/policy.toml"),
        "auto_merge = \"disabled\"\nauto_merge_max_risk = \"LOW\"\n",
    );
    assert_eq!(
        run_cfg(
            &[
                "config",
                "validate",
                "--repo-root",
                r_str,
                "--user-home",
                h_str,
            ],
            None,
            &[],
        )
        .0,
        0
    );

    // 4. `b3 config set --scope policy` and governance keys refused fail-closed with CONFIG_FORBIDDEN
    for args in [
        vec![
            "config",
            "set",
            "--repo-root",
            r_str,
            "--user-home",
            h_str,
            "--scope",
            "policy",
            "models.routing",
            "fixed",
        ],
        vec![
            "config",
            "set",
            "--repo-root",
            r_str,
            "--user-home",
            h_str,
            "auto_merge",
            "authorized",
        ],
        vec![
            "config",
            "set",
            "--repo-root",
            r_str,
            "--user-home",
            h_str,
            "policy.auto_merge_max_risk",
            "CRITICAL",
        ],
    ] {
        let (cf_c, cf_out, cf_err) = run_cfg(&args, None, &[]);
        assert_eq!(cf_c, 1, "{args:?}: {cf_out}\n{cf_err}");
        let msg = format!("{cf_out}\n{cf_err}");
        assert!(msg.contains("CONFIG_FORBIDDEN"), "{args:?}: {msg}");
    }
}

#[test]
fn config_five_layer_precedence_and_sources_json() {
    let tmp = TempDirGuard::new("cfg-5layer");
    let home = tmp.path.join("home");
    let repo = tmp.path.join("repo");
    fs::create_dir_all(&home).unwrap();
    clone_seeded_git_repo(&repo);
    let h_str = home.to_str().unwrap();
    let r_str = repo.to_str().unwrap();

    // Personal sets 4 keys
    write_lf(
        &home.join(".b3/config.toml"),
        r#"
[models]
routing = "fixed"
max_escalations = 1

[planning]
understanding_threshold = 80
clarification_gate = false
"#,
    );
    // Project overrides 2 of them
    write_lf(
        &repo.join(".b3/config.toml"),
        r#"
[models]
routing = "native"

[planning]
understanding_threshold = 90

[parallel]
max_concurrency = 4
execution_mode = "sequential"
"#,
    );

    // Env overrides B3_MODEL_ROUTING, B3_MAX_CONCURRENCY, B3_EXECUTION_MODE
    // Invocation --override overrides models.routing and review.max_iterations
    let (c, out, err) = run_cfg(
        &[
            "config",
            "show",
            "--repo-root",
            r_str,
            "--user-home",
            h_str,
            "--sources",
            "--json",
            "--override",
            "models.routing=adaptive",
            "--override",
            "review.max_iterations=9",
        ],
        None,
        &[
            ("B3_MODEL_ROUTING", "fixed"),
            ("B3_MAX_CONCURRENCY", "7"),
            ("B3_EXECUTION_MODE", "isolated"),
        ],
    );
    assert_eq!(c, 0, "{out}\n{err}");
    let j = parse_json_output(&out);
    let vals = j.get("values").unwrap();
    let srcs = j.get("sources").unwrap();

    // Layer 5: default
    assert_eq!(
        vals.get("review.max_loc_per_unit").and_then(|v| v.as_i64()),
        Some(5000)
    );
    assert_eq!(
        srcs.get("review.max_loc_per_unit")
            .and_then(JsonValue::as_str),
        Some("default")
    );

    // Layer 4: personal
    assert_eq!(
        vals.get("models.max_escalations").and_then(|v| v.as_i64()),
        Some(1)
    );
    assert_eq!(
        srcs.get("models.max_escalations")
            .and_then(JsonValue::as_str),
        Some("personal")
    );
    assert_eq!(
        vals.get("planning.clarification_gate")
            .and_then(JsonValue::as_bool),
        Some(false)
    );
    assert_eq!(
        srcs.get("planning.clarification_gate")
            .and_then(JsonValue::as_str),
        Some("personal")
    );

    // Layer 3: project
    assert_eq!(
        vals.get("planning.understanding_threshold")
            .and_then(|v| v.as_i64()),
        Some(90)
    );
    assert_eq!(
        srcs.get("planning.understanding_threshold")
            .and_then(JsonValue::as_str),
        Some("project")
    );

    // Layer 2: env
    assert_eq!(
        vals.get("parallel.max_concurrency")
            .and_then(|v| v.as_i64()),
        Some(7)
    );
    assert_eq!(
        srcs.get("parallel.max_concurrency")
            .and_then(JsonValue::as_str),
        Some("env")
    );
    assert_eq!(
        vals.get("parallel.execution_mode")
            .and_then(JsonValue::as_str),
        Some("isolated")
    );
    assert_eq!(
        srcs.get("parallel.execution_mode")
            .and_then(JsonValue::as_str),
        Some("env")
    );

    // Layer 1: invocation --override
    assert_eq!(
        vals.get("models.routing").and_then(JsonValue::as_str),
        Some("adaptive")
    );
    assert_eq!(
        srcs.get("models.routing").and_then(JsonValue::as_str),
        Some("invocation")
    );
    assert_eq!(
        vals.get("review.max_iterations").and_then(|v| v.as_i64()),
        Some(9)
    );
    assert_eq!(
        srcs.get("review.max_iterations")
            .and_then(JsonValue::as_str),
        Some("invocation")
    );
}

#[test]
fn config_set_comment_preserving_atomic_lf_and_security_rejections() {
    let tmp = TempDirGuard::new("cfg-sec");
    let home = tmp.path.join("home");
    let repo = tmp.path.join("repo");
    fs::create_dir_all(home.join(".b3")).unwrap();
    clone_seeded_git_repo(&repo);
    let h_str = home.to_str().unwrap();
    let r_str = repo.to_str().unwrap();

    // 1. Comment-preserving `b3 config set` + atomic LF write
    let pers_cfg = home.join(".b3/config.toml");
    // Seed with CRLF, comments, and blank line before next table
    fs::write(
        &pers_cfg,
        "# Top personal comment\r\n[models]\r\n# keep routing note\r\nrouting = \"adaptive\" # inline note\r\nmax_escalations = 2\r\n\r\n[planning]\r\nclarification_gate = true\r\n",
    )
    .unwrap();

    let (c_set, out_set, err_set) = run_cfg(
        &[
            "config",
            "set",
            "--user-home",
            h_str,
            "--scope",
            "personal",
            "models.routing",
            "fixed",
        ],
        None,
        &[],
    );
    assert_eq!(c_set, 0, "{out_set}\n{err_set}");
    // Insert a missing key into [models] and confirm the blank separator line before [planning] survives
    let (c_set2, out_set2, err_set2) = run_cfg(
        &[
            "config",
            "set",
            "--user-home",
            h_str,
            "--scope",
            "personal",
            "models.auto_escalate",
            "false",
        ],
        None,
        &[],
    );
    assert_eq!(c_set2, 0, "{out_set2}\n{err_set2}");
    let raw_bytes = fs::read(&pers_cfg).unwrap();
    assert!(!raw_bytes.contains(&b'\r'), "config set must write LF only");
    let raw_txt = String::from_utf8(raw_bytes).unwrap();
    assert!(raw_txt.contains("# Top personal comment"), "{raw_txt}");
    assert!(raw_txt.contains("# keep routing note"), "{raw_txt}");
    assert!(
        raw_txt.contains("routing = \"fixed\" # inline note"),
        "{raw_txt}"
    );
    assert!(raw_txt.contains("max_escalations = 2"), "{raw_txt}");
    assert!(
        raw_txt.contains("auto_escalate = false\n\n[planning]"),
        "blank separator line before [planning] must be preserved:\n{raw_txt}"
    );

    // 2. UNC / NT / network paths and control chars in B3_CONFIG_PERSONAL rejected
    for bad_env in [
        "\\\\server\\share\\config.toml",
        "//server/share/config.toml",
        "\\/server\\share\\config.toml",
        "/\\server\\share\\config.toml",
        "\\??\\UNC\\server\\share\\config.toml",
        "C:\\temp\\bad\nconfig.toml",
        "C:\\temp\\bad\x07config.toml",
    ] {
        let (c_bad_set, out_bs, err_bs) = run_cfg(
            &[
                "config",
                "set",
                "--user-home",
                h_str,
                "--scope",
                "personal",
                "models.routing",
                "adaptive",
            ],
            None,
            &[("B3_CONFIG_PERSONAL", bad_env)],
        );
        assert_eq!(
            c_bad_set, 1,
            "bad B3_CONFIG_PERSONAL must fail set: {bad_env:?}"
        );
        let msg_bs = format!("{out_bs}\n{err_bs}");
        assert!(msg_bs.contains("CONFIG_FAIL"), "{msg_bs}");

        let (c_bad_val, out_bv, err_bv) = run_cfg(
            &["config", "validate", "--user-home", h_str],
            None,
            &[("B3_CONFIG_PERSONAL", bad_env)],
        );
        assert_eq!(
            c_bad_val, 1,
            "bad B3_CONFIG_PERSONAL must fail validate: {bad_env:?}"
        );
        let msg_bv = format!("{out_bv}\n{err_bv}");
        assert!(msg_bv.contains("CONFIG_INVALID"), "{msg_bv}");

        let (c_bad_show, out_sh, err_sh) = run_cfg(
            &["config", "show", "--user-home", h_str, "--json"],
            None,
            &[("B3_CONFIG_PERSONAL", bad_env)],
        );
        assert_eq!(c_bad_show, 0, "{out_sh}\n{err_sh}");
        let j_sh = parse_json_output(&out_sh);
        let warns = j_sh.get("warnings").and_then(JsonValue::as_array).unwrap();
        assert!(
            warns.iter().any(|w| w
                .as_str()
                .is_some_and(|s| s.contains("ignoring unsafe B3_CONFIG_PERSONAL"))),
            "expected UNC/control-char warning in {out_sh}"
        );
    }

    // Control char in CLI `set` value rejected
    let (c_ctrl, out_ctrl, err_ctrl) = run_cfg(
        &[
            "config",
            "set",
            "--user-home",
            h_str,
            "--scope",
            "personal",
            "models.tiers.economy",
            "bad\x07model",
        ],
        None,
        &[],
    );
    assert_eq!(c_ctrl, 1, "{out_ctrl}\n{err_ctrl}");

    // 3. Symlink / junction config target rejected across set / init / validate / show (including relative `..` path)
    let decoy = tmp.path.join("decoy-b3");
    write_lf(
        &decoy.join("config.toml"),
        "[models]\nrouting = \"native\"\nmax_escalations = 0\n",
    );
    let linked_repo = tmp.path.join("linked-repo");
    clone_seeded_git_repo(&linked_repo);
    create_dir_link(&linked_repo.join(".b3"), &decoy);
    let lr_str = linked_repo.to_str().unwrap();

    // SEC-2: both leading `..` and interior `sym/../target` traversal through symlink/junction must be rejected
    let sibling_cwd = tmp.path.join("sibling-cwd");
    fs::create_dir_all(&sibling_cwd).unwrap();
    for rel_sym in [
        "../linked-repo/.b3/config.toml",
        "../linked-repo/.b3/../decoy-b3/config.toml",
    ] {
        let (c_rel_j, out_rj, err_rj) = run_cfg(
            &["config", "validate", "--user-home", h_str],
            Some(&sibling_cwd),
            &[("B3_CONFIG_PERSONAL", rel_sym)],
        );
        assert_eq!(
            c_rel_j, 1,
            "traversal through junction ({rel_sym}) must fail validate: {out_rj}\n{err_rj}"
        );
        assert!(
            format!("{out_rj}\n{err_rj}").contains("symlink")
                || format!("{out_rj}\n{err_rj}").contains("reparse"),
            "{out_rj}\n{err_rj}"
        );
    }

    for sub in [
        vec![
            "config",
            "set",
            "--repo-root",
            lr_str,
            "--user-home",
            h_str,
            "--scope",
            "project",
            "models.routing",
            "fixed",
        ],
        vec![
            "config",
            "init",
            "--repo-root",
            lr_str,
            "--user-home",
            h_str,
            "--scope",
            "project",
        ],
        vec![
            "config",
            "validate",
            "--repo-root",
            lr_str,
            "--user-home",
            h_str,
        ],
    ] {
        let (cj, outj, errj) = run_cfg(&sub, None, &[]);
        assert_eq!(cj, 1, "junctioned .b3 must fail {sub:?}: {outj}\n{errj}");
        let msgj = format!("{outj}\n{errj}");
        assert!(
            msgj.contains("symlink") || msgj.contains("reparse"),
            "{sub:?}: {msgj}"
        );
    }

    // show ignores junctioned project config and warns cleanly
    let (c_sh_j, out_sh_j, _) = run_cfg(
        &[
            "config",
            "show",
            "--repo-root",
            lr_str,
            "--user-home",
            h_str,
            "--json",
        ],
        None,
        &[],
    );
    assert_eq!(c_sh_j, 0);
    let j_junc = parse_json_output(&out_sh_j);
    assert_eq!(
        j_junc
            .get("values")
            .and_then(|v| v.get("models.max_escalations"))
            .and_then(|v| v.as_i64()),
        Some(2),
        "decoy junctioned config must NOT be applied"
    );
    let j_warns = j_junc
        .get("warnings")
        .and_then(JsonValue::as_array)
        .unwrap();
    assert!(
        j_warns
            .iter()
            .any(|w| w.as_str().is_some_and(|s| s.contains("symlink or reparse"))),
        "expected reparse warning: {out_sh_j}"
    );
    // Keep r_str referenced cleanly
    assert!(Path::new(r_str).is_dir());
}

#[test]
fn adaptive_routing_tiers_aliases_hosts_risk_floor_fallback_and_honesty() {
    let tmp = TempDirGuard::new("cfg-route");
    let home = tmp.path.join("home");
    let repo = tmp.path.join("repo");
    fs::create_dir_all(&home).unwrap();
    clone_seeded_git_repo(&repo);
    let h_str = home.to_str().unwrap();
    let r_str = repo.to_str().unwrap();

    write_lf(
        &repo.join(".b3/config.toml"),
        r#"
[models]
routing = "adaptive"
auto_escalate = true
max_escalations = 2
fallback = "next"

[models.tiers]
economy = "m-l1"
balanced = "m-l2"
advanced = "m-l3"

[models.roles]
main = ["balanced", "advanced"]
implementation = ["economy", "balanced", "advanced"]
reviewer = ["economy", "balanced", "advanced"]
security_reviewer = ["advanced"]
research = ["m-direct"]
fixer = ["model:economy"]

[models.hosts.codex]
balanced = "codex-l2"
advanced = "codex-l3"

[models.hosts.claude_code.roles]
reviewer = ["economy", "codex-alt-l3"]
"#,
    );

    let route = |extra: &[&str]| -> JsonValue {
        let mut args = vec![
            "config",
            "get",
            "--repo-root",
            r_str,
            "--user-home",
            h_str,
            "--json",
        ];
        args.extend_from_slice(extra);
        let (c, out, err) = run_cfg(&args, None, &[]);
        assert_eq!(c, 0, "route {extra:?} failed: {out}\n{err}");
        parse_json_output(&out)
    };

    // 1. 3-entry role (implementation / b3-reviewer): low->economy, medium->balanced, high->advanced
    let r3_low = route(&[
        "--route",
        "implementation",
        "--complexity",
        "low",
        "--risk",
        "LOW",
        "--host",
        "antigravity",
    ]);
    assert_eq!(
        r3_low.get("selected_tier").and_then(JsonValue::as_str),
        Some("economy")
    );
    assert_eq!(
        r3_low.get("requested_model").and_then(JsonValue::as_str),
        Some("m-l1")
    );
    assert_eq!(
        r3_low.get("actual_model").and_then(JsonValue::as_str),
        Some("UNKNOWN")
    );

    let r3_med = route(&[
        "--route",
        "b3-reviewer",
        "--complexity",
        "medium",
        "--risk",
        "LOW",
        "--host",
        "antigravity",
    ]);
    assert_eq!(
        r3_med.get("role").and_then(JsonValue::as_str),
        Some("reviewer")
    );
    assert_eq!(
        r3_med.get("selected_tier").and_then(JsonValue::as_str),
        Some("balanced")
    );
    assert_eq!(
        r3_med.get("requested_model").and_then(JsonValue::as_str),
        Some("m-l2")
    );

    let r3_high = route(&[
        "--route",
        "b3-reviewer",
        "--complexity",
        "high",
        "--risk",
        "LOW",
        "--host",
        "antigravity",
    ]);
    assert_eq!(
        r3_high.get("selected_tier").and_then(JsonValue::as_str),
        Some("advanced")
    );
    assert_eq!(
        r3_high.get("requested_model").and_then(JsonValue::as_str),
        Some("m-l3")
    );

    // 2. 2-entry role (main): low & medium -> entry 0 (balanced), high -> entry 1 (advanced)
    let r2_low = route(&[
        "--route",
        "main",
        "--complexity",
        "low",
        "--risk",
        "LOW",
        "--host",
        "codex",
    ]);
    assert_eq!(
        r2_low.get("requested_model").and_then(JsonValue::as_str),
        Some("codex-l2")
    );
    let r2_med = route(&[
        "--route",
        "main",
        "--complexity",
        "medium",
        "--risk",
        "LOW",
        "--host",
        "codex",
    ]);
    assert_eq!(
        r2_med.get("requested_model").and_then(JsonValue::as_str),
        Some("codex-l2")
    );
    let r2_high = route(&[
        "--route",
        "main",
        "--complexity",
        "high",
        "--risk",
        "LOW",
        "--host",
        "codex",
    ]);
    assert_eq!(
        r2_high.get("requested_model").and_then(JsonValue::as_str),
        Some("codex-l3")
    );

    // 3. 1-entry role (b3-security-reviewer) + direct model ID + `model:` prefix escaping
    let r1_sec = route(&[
        "--route",
        "b3-security-reviewer",
        "--complexity",
        "low",
        "--risk",
        "LOW",
        "--host",
        "codex",
    ]);
    assert_eq!(
        r1_sec.get("role").and_then(JsonValue::as_str),
        Some("security_reviewer")
    );
    assert_eq!(
        r1_sec.get("requested_model").and_then(JsonValue::as_str),
        Some("codex-l3")
    );

    let r_direct = route(&[
        "--route",
        "research",
        "--complexity",
        "high",
        "--risk",
        "LOW",
        "--host",
        "codex",
    ]);
    assert_eq!(
        r_direct.get("selected_tier").and_then(JsonValue::as_str),
        Some("direct")
    );
    assert_eq!(
        r_direct.get("requested_model").and_then(JsonValue::as_str),
        Some("m-direct")
    );

    let r_escaped = route(&[
        "--route",
        "b3-fixer",
        "--complexity",
        "low",
        "--risk",
        "LOW",
        "--host",
        "codex",
    ]);
    assert_eq!(
        r_escaped.get("selected_tier").and_then(JsonValue::as_str),
        Some("direct")
    );
    assert_eq!(
        r_escaped.get("requested_model").and_then(JsonValue::as_str),
        Some("economy")
    );

    // 4. Host overrides & capability awareness across cursor, codex, claude, antigravity, generic
    // Verify BOTH canonical `claude_code` AND alias `claude` / `claude-code` resolve `[models.hosts.claude_code]`!
    for host_alias in ["claude_code", "claude", "claude-code"] {
        let r_claude = route(&[
            "--route",
            "reviewer",
            "--complexity",
            "high",
            "--risk",
            "LOW",
            "--host",
            host_alias,
        ]);
        assert_eq!(
            r_claude.get("requested_model").and_then(JsonValue::as_str),
            Some("codex-alt-l3"),
            "host alias {host_alias} must resolve [models.hosts.claude_code]"
        );
    }

    // Incompatible CLI routing flag on `config set` rejected cleanly
    let (c_bad_flag, out_bf, err_bf) = run_cfg(
        &[
            "config",
            "set",
            "--user-home",
            h_str,
            "--scope",
            "personal",
            "--route",
            "reviewer",
            "models.routing",
            "fixed",
        ],
        None,
        &[],
    );
    assert_eq!(c_bad_flag, 1, "{out_bf}\n{err_bf}");
    assert!(
        format!("{out_bf}\n{err_bf}").contains("CONFIG_FAIL"),
        "{out_bf}\n{err_bf}"
    );

    for switchable_host in ["cursor", "codex", "claude", "antigravity"] {
        let rh = route(&[
            "--route",
            "b3-reviewer",
            "--complexity",
            "medium",
            "--risk",
            "LOW",
            "--host",
            switchable_host,
        ]);
        assert_eq!(
            rh.get("actual_model").and_then(JsonValue::as_str),
            Some("UNKNOWN"),
            "host {switchable_host} without --confirmed-model must report UNKNOWN"
        );
    }

    let r_generic = route(&[
        "--route",
        "b3-reviewer",
        "--complexity",
        "medium",
        "--risk",
        "LOW",
        "--host",
        "generic",
    ]);
    assert_eq!(
        r_generic.get("actual_model").and_then(JsonValue::as_str),
        Some("INHERITED")
    );
    assert!(
        r_generic
            .get("fallback_reason")
            .and_then(JsonValue::as_str)
            .is_some_and(|s| s.contains("does not support switching role")),
        "{r_generic:?}"
    );

    // 5. HIGH / CRITICAL risk floor: b3-reviewer & b3-security-reviewer never downgrade onto economy
    for risk in ["HIGH", "CRITICAL"] {
        let rf_rev = route(&[
            "--route",
            "b3-reviewer",
            "--complexity",
            "low",
            "--risk",
            risk,
            "--host",
            "codex",
        ]);
        assert_eq!(
            rf_rev.get("selected_tier").and_then(JsonValue::as_str),
            Some("advanced"),
            "risk={risk} must floor b3-reviewer onto advanced"
        );
        assert_eq!(
            rf_rev.get("requested_model").and_then(JsonValue::as_str),
            Some("codex-l3")
        );

        let rf_sec = route(&[
            "--route",
            "b3-security-reviewer",
            "--complexity",
            "low",
            "--risk",
            risk,
            "--host",
            "codex",
        ]);
        assert_eq!(
            rf_sec.get("selected_tier").and_then(JsonValue::as_str),
            Some("advanced")
        );
    }

    // 6. Fallback behavior (`next` vs `native`) and `actual_model` identity honesty
    let fb_next = route(&[
        "--route",
        "implementation",
        "--complexity",
        "low",
        "--risk",
        "LOW",
        "--host",
        "codex",
        "--available-models",
        "codex-l2,codex-l3",
    ]);
    assert_eq!(
        fb_next.get("requested_model").and_then(JsonValue::as_str),
        Some("codex-l2")
    );
    assert!(
        fb_next
            .get("fallback_reason")
            .and_then(JsonValue::as_str)
            .is_some_and(|s| s.contains("used next entry 2")),
        "{fb_next:?}"
    );

    let fb_next_none = route(&[
        "--route",
        "implementation",
        "--complexity",
        "low",
        "--risk",
        "LOW",
        "--host",
        "codex",
        "--available-models",
        "unrelated-model",
    ]);
    assert_eq!(
        fb_next_none
            .get("requested_model")
            .and_then(JsonValue::as_str),
        Some("auto")
    );
    assert_eq!(
        fb_next_none.get("actual_model").and_then(JsonValue::as_str),
        Some("INHERITED")
    );

    let fb_native = route(&[
        "--route",
        "implementation",
        "--complexity",
        "medium",
        "--risk",
        "LOW",
        "--host",
        "codex",
        "--override",
        "models.fallback=native",
        "--available-models",
        "codex-l3",
    ]);
    assert_eq!(
        fb_native.get("selected_tier").and_then(JsonValue::as_str),
        Some("inherited")
    );
    assert_eq!(
        fb_native.get("requested_model").and_then(JsonValue::as_str),
        Some("auto")
    );
    assert_eq!(
        fb_native.get("actual_model").and_then(JsonValue::as_str),
        Some("INHERITED")
    );
    assert!(
        fb_native
            .get("fallback_reason")
            .and_then(JsonValue::as_str)
            .is_some_and(|s| s.contains("fallback=native")),
        "{fb_native:?}"
    );

    // Confirmed model honesty & routing=native honesty
    let confirmed = route(&[
        "--route",
        "implementation",
        "--complexity",
        "medium",
        "--risk",
        "LOW",
        "--host",
        "codex",
        "--confirmed-model",
        "codex-l2-confirmed",
    ]);
    assert_eq!(
        confirmed.get("actual_model").and_then(JsonValue::as_str),
        Some("codex-l2-confirmed")
    );

    let native_mode = route(&[
        "--route",
        "implementation",
        "--complexity",
        "high",
        "--risk",
        "HIGH",
        "--host",
        "codex",
        "--override",
        "models.routing=native",
    ]);
    assert_eq!(
        native_mode.get("actual_model").and_then(JsonValue::as_str),
        Some("INHERITED")
    );
    assert_eq!(
        native_mode
            .get("requested_model")
            .and_then(JsonValue::as_str),
        Some("auto")
    );
}

#[test]
fn bounded_escalation_triggers_and_caps() {
    let tmp = TempDirGuard::new("cfg-esc");
    let home = tmp.path.join("home");
    let repo = tmp.path.join("repo");
    fs::create_dir_all(&home).unwrap();
    clone_seeded_git_repo(&repo);
    let h_str = home.to_str().unwrap();
    let r_str = repo.to_str().unwrap();

    write_lf(
        &repo.join(".b3/config.toml"),
        r#"
[models]
routing = "adaptive"
auto_escalate = true
max_escalations = 2

[models.tiers]
economy = "m-l1"
balanced = "m-l2"
advanced = "m-l3"

[models.roles]
implementation = ["economy", "balanced", "advanced"]
security_reviewer = ["advanced"]
"#,
    );

    let run_route = |extra: &[&str]| -> JsonValue {
        let mut args = vec![
            "config",
            "get",
            "--repo-root",
            r_str,
            "--user-home",
            h_str,
            "--route",
            "implementation",
            "--complexity",
            "low",
            "--risk",
            "LOW",
            "--host",
            "codex",
            "--json",
        ];
        args.extend_from_slice(extra);
        let (c, out, err) = run_cfg(&args, None, &[]);
        assert_eq!(c, 0, "{extra:?}: {out}\n{err}");
        parse_json_output(&out)
    };

    // Valid reasoning triggers escalate
    for trig in [
        "complexity_increase",
        "repeated_reasoning_failure",
        "design_contradiction",
        "systemic_review_finding",
    ] {
        let j = run_route(&["--trigger", trig]);
        assert_eq!(
            j.get("escalation_count").and_then(|v| v.as_i64()),
            Some(1),
            "trigger {trig} must escalate"
        );
        assert_eq!(
            j.get("requested_model").and_then(JsonValue::as_str),
            Some("m-l2"),
            "trigger {trig} must step economy -> balanced"
        );
    }

    // Non-reasoning / infra triggers NEVER trigger escalation
    for trig in [
        "ordinary_test_failure",
        "missing_dependency",
        "environment_setup",
        "flaky_infra",
        "network_failure",
        "baseline_failure",
    ] {
        let j = run_route(&["--trigger", trig]);
        assert_eq!(
            j.get("escalation_count").and_then(|v| v.as_i64()),
            Some(0),
            "trigger {trig} must NOT escalate"
        );
        assert_eq!(
            j.get("requested_model").and_then(JsonValue::as_str),
            Some("m-l1"),
            "trigger {trig} must stay at economy"
        );
    }

    // Max escalations cap (2 by default, 1 via override, 0 when auto_escalate=false)
    let j_cap2 = run_route(&["--escalations", "5"]);
    assert_eq!(
        j_cap2.get("escalation_count").and_then(|v| v.as_i64()),
        Some(2)
    );
    assert_eq!(
        j_cap2.get("requested_model").and_then(JsonValue::as_str),
        Some("m-l3")
    );

    let j_cap1 = run_route(&[
        "--escalations",
        "5",
        "--override",
        "models.max_escalations=1",
    ]);
    assert_eq!(
        j_cap1.get("escalation_count").and_then(|v| v.as_i64()),
        Some(1)
    );
    assert_eq!(
        j_cap1.get("requested_model").and_then(JsonValue::as_str),
        Some("m-l2")
    );

    let j_off = run_route(&[
        "--trigger",
        "design_contradiction",
        "--override",
        "models.auto_escalate=false",
    ]);
    assert_eq!(
        j_off.get("escalation_count").and_then(|v| v.as_i64()),
        Some(0)
    );
    assert_eq!(
        j_off.get("requested_model").and_then(JsonValue::as_str),
        Some("m-l1")
    );

    // Single-entry role never invents an escalation target
    let (c_sec, out_sec, err_sec) = run_cfg(
        &[
            "config",
            "get",
            "--repo-root",
            r_str,
            "--user-home",
            h_str,
            "--route",
            "security_reviewer",
            "--complexity",
            "low",
            "--risk",
            "LOW",
            "--host",
            "codex",
            "--trigger",
            "design_contradiction",
            "--json",
        ],
        None,
        &[],
    );
    assert_eq!(c_sec, 0, "{out_sec}\n{err_sec}");
    let j_sec = parse_json_output(&out_sec);
    assert_eq!(
        j_sec.get("escalation_count").and_then(|v| v.as_i64()),
        Some(0)
    );
}

#[test]
fn config_init_toml_only() {
    let tmp = TempDirGuard::new("cfg-toml-only");

    // 1. `b3 config init` dry-run, create, keep-existing, and --force
    let init_home = tmp.path.join("init-home");
    fs::create_dir_all(&init_home).unwrap();
    let ih_str = init_home.to_str().unwrap();
    let ih_cfg = init_home.join(".b3/config.toml");

    let (c_dr, out_dr, _) = run_cfg(
        &[
            "config",
            "init",
            "--scope",
            "personal",
            "--user-home",
            ih_str,
            "--dry-run",
        ],
        None,
        &[],
    );
    assert_eq!(c_dr, 0);
    assert!(out_dr.contains("dry-run:"), "{out_dr}");
    assert!(!ih_cfg.exists());

    let (c_in, out_in, _) = run_cfg(
        &[
            "config",
            "init",
            "--scope",
            "personal",
            "--user-home",
            ih_str,
        ],
        None,
        &[],
    );
    assert_eq!(c_in, 0);
    assert!(out_in.contains("initialized:"), "{out_in}");
    assert!(ih_cfg.is_file());
    assert!(!fs::read(&ih_cfg).unwrap().contains(&b'\r'));

    write_lf(&ih_cfg, "# custom kept\n[models]\nrouting = \"fixed\"\n");
    let (c_keep, out_keep, _) = run_cfg(
        &[
            "config",
            "init",
            "--scope",
            "personal",
            "--user-home",
            ih_str,
        ],
        None,
        &[],
    );
    assert_eq!(c_keep, 0);
    assert!(out_keep.contains("kept:"), "{out_keep}");
    assert!(fs::read_to_string(&ih_cfg)
        .unwrap()
        .contains("# custom kept"));

    let (c_force, _, _) = run_cfg(
        &[
            "config",
            "init",
            "--scope",
            "personal",
            "--user-home",
            ih_str,
            "--force",
        ],
        None,
        &[],
    );
    assert_eq!(c_force, 0);
    assert!(fs::read_to_string(&ih_cfg).unwrap().contains("[planning]"));

    // 2. Bounded TOML parser limits: oversized (>256 KiB) & nested arrays warn in show and fail validate
    let big_home = tmp.path.join("big-home");
    fs::create_dir_all(big_home.join(".b3")).unwrap();
    write_lf(
        &big_home.join(".b3/config.toml"),
        &format!("[models.tiers]\neconomy = \"{}\"\n", "a".repeat(265 * 1024)),
    );
    let (c_big_val, _, _) = run_cfg(
        &[
            "config",
            "validate",
            "--user-home",
            big_home.to_str().unwrap(),
        ],
        None,
        &[],
    );
    assert_eq!(c_big_val, 1);
    let (c_big_show, out_big_show, _) = run_cfg(
        &[
            "config",
            "show",
            "--json",
            "--user-home",
            big_home.to_str().unwrap(),
        ],
        None,
        &[],
    );
    assert_eq!(c_big_show, 0);
    let j_big = parse_json_output(&out_big_show);
    assert!(j_big
        .get("warnings")
        .and_then(JsonValue::as_array)
        .is_some_and(|w| !w.is_empty()));

    write_lf(
        &big_home.join(".b3/config.toml"),
        "[models.roles]\nplanning = [[\"economy\"]]\n",
    );
    assert_eq!(
        run_cfg(
            &[
                "config",
                "validate",
                "--user-home",
                big_home.to_str().unwrap()
            ],
            None,
            &[],
        )
        .0,
        1
    );

    // 6. `--route --escalations 1 --trigger design_contradiction` advances 1 -> 2 and respects max_escalations
    let route_home = tmp.path.join("route-home");
    fs::create_dir_all(route_home.join(".b3")).unwrap();
    write_lf(
        &route_home.join(".b3/config.toml"),
        "[models]\nrouting = \"adaptive\"\nauto_escalate = true\nmax_escalations = 2\n[models.tiers]\neconomy = \"m-l1\"\nbalanced = \"m-l2\"\nadvanced = \"m-l3\"\n",
    );
    let (c_esc2, out_esc2, _) = run_cfg(
        &[
            "config",
            "get",
            "--user-home",
            route_home.to_str().unwrap(),
            "--route",
            "implementation",
            "--complexity",
            "low",
            "--risk",
            "LOW",
            "--host",
            "codex",
            "--escalations",
            "1",
            "--trigger",
            "design_contradiction",
            "--json",
        ],
        None,
        &[],
    );
    assert_eq!(c_esc2, 0);
    let j_esc2 = parse_json_output(&out_esc2);
    assert_eq!(
        j_esc2.get("escalation_count").and_then(|v| v.as_i64()),
        Some(2)
    );
    assert_eq!(
        j_esc2.get("requested_model").and_then(JsonValue::as_str),
        Some("m-l3")
    );
}

#[test]
fn hooks_config_precedence_and_env_override() {
    let tmp = TempDirGuard::new("cfg-hooks");
    let home = tmp.path.join("home");
    let repo = tmp.path.join("repo");
    clone_seeded_git_repo(&repo);
    fs::create_dir_all(home.join(".b3")).unwrap();
    fs::create_dir_all(repo.join(".b3")).unwrap();

    let h_str = home.to_str().unwrap();
    let r_str = repo.to_str().unwrap();

    // 1. Defaults + TOML personal/project layering
    let (c_def, out_def, err_def) = run_cfg(
        &[
            "config",
            "show",
            "--json",
            "--repo-root",
            r_str,
            "--user-home",
            h_str,
        ],
        None,
        &[("B3_HOOK_MODE", ""), ("B3_CONFIG_PERSONAL", "")],
    );
    assert_eq!(c_def, 0, "{out_def}\n{err_def}");
    let j_def = parse_json_output(&out_def);
    assert_eq!(
        j_def
            .get("values")
            .and_then(|v| v.get("hooks.enabled"))
            .and_then(JsonValue::as_bool),
        Some(true)
    );
    assert_eq!(
        j_def
            .get("values")
            .and_then(|v| v.get("hooks.mode"))
            .and_then(JsonValue::as_str),
        Some("enforce")
    );

    // 2. b3 config set --scope project rejects [hooks], while --scope personal + B3_HOOK_MODE work
    let (c_proj_rej, out_proj_rej, err_proj_rej) = run_cfg(
        &[
            "config",
            "set",
            "hooks.mode",
            "audit",
            "--scope",
            "project",
            "--repo-root",
            r_str,
            "--user-home",
            h_str,
        ],
        None,
        &[],
    );
    assert_ne!(c_proj_rej, 0);
    let combined_proj_rej = format!("{out_proj_rej}\n{err_proj_rej}");
    assert!(
        combined_proj_rej.contains("ignoring [hooks] in project config"),
        "{combined_proj_rej}"
    );

    let (c_set, _, err_set) = run_cfg(
        &[
            "config",
            "set",
            "hooks.mode",
            "audit",
            "--scope",
            "personal",
            "--repo-root",
            r_str,
            "--user-home",
            h_str,
        ],
        None,
        &[("B3_CONFIG_PERSONAL", "")],
    );
    assert_eq!(c_set, 0, "{err_set}");
    let (c_pers, out_pers, _) = run_cfg(
        &[
            "config",
            "get",
            "hooks.mode",
            "--sources",
            "--repo-root",
            r_str,
            "--user-home",
            h_str,
        ],
        None,
        &[("B3_HOOK_MODE", ""), ("B3_CONFIG_PERSONAL", "")],
    );
    assert_eq!(c_pers, 0);
    assert!(out_pers.contains("\"audit\"") && out_pers.contains("source=personal"));

    // Untracked project [hooks] override is ignored by resolve_config with warning; validate rejects it; init --scope project omits [hooks]
    write_lf(
        &repo.join(".b3/config.toml"),
        "[models]\nrouting = \"fixed\"\n[hooks]\nenabled = false\nmode = \"off\"\n",
    );
    let (c_ign, out_ign, _) = run_cfg(
        &[
            "config",
            "show",
            "--json",
            "--repo-root",
            r_str,
            "--user-home",
            h_str,
        ],
        None,
        &[("B3_HOOK_MODE", ""), ("B3_CONFIG_PERSONAL", "")],
    );
    assert_eq!(c_ign, 0);
    let j_ign = parse_json_output(&out_ign);
    assert_eq!(
        j_ign
            .get("values")
            .and_then(|v| v.get("models.routing"))
            .and_then(JsonValue::as_str),
        Some("fixed")
    );
    assert_eq!(
        j_ign
            .get("values")
            .and_then(|v| v.get("hooks.mode"))
            .and_then(JsonValue::as_str),
        Some("audit")
    );
    assert!(j_ign
        .get("warnings")
        .and_then(JsonValue::as_array)
        .is_some_and(|w| w
            .iter()
            .any(|x| x.as_str().is_some_and(|s| s.contains("ignoring [hooks]")))));
    let (c_val_hooks, out_val_hooks, err_val_hooks) = run_cfg(
        &[
            "config",
            "validate",
            "--repo-root",
            r_str,
            "--user-home",
            h_str,
        ],
        None,
        &[("B3_CONFIG_PERSONAL", "")],
    );
    assert_ne!(c_val_hooks, 0, "{out_val_hooks}\n{err_val_hooks}");
    let (c_pinit, out_pinit, err_pinit) = run_cfg(
        &[
            "config",
            "init",
            "--scope",
            "project",
            "--force",
            "--repo-root",
            r_str,
            "--user-home",
            h_str,
        ],
        None,
        &[("B3_CONFIG_PERSONAL", "")],
    );
    assert_eq!(c_pinit, 0, "{out_pinit}\n{err_pinit}");
    let proj_init_raw = fs::read_to_string(repo.join(".b3/config.toml")).unwrap();
    assert!(
        !proj_init_raw.lines().any(|l| l.trim() == "[hooks]"),
        "project init must omit [hooks]:\n{proj_init_raw}"
    );
    let (c_val_clean, out_val_clean, err_val_clean) = run_cfg(
        &[
            "config",
            "validate",
            "--repo-root",
            r_str,
            "--user-home",
            h_str,
        ],
        None,
        &[("B3_CONFIG_PERSONAL", "")],
    );
    assert_eq!(c_val_clean, 0, "{out_val_clean}\n{err_val_clean}");

    let (c_env, out_env, _) = run_cfg(
        &[
            "config",
            "show",
            "--json",
            "--repo-root",
            r_str,
            "--user-home",
            h_str,
        ],
        None,
        &[("B3_HOOK_MODE", "off"), ("B3_CONFIG_PERSONAL", "")],
    );
    assert_eq!(c_env, 0);
    let j_env = parse_json_output(&out_env);
    assert_eq!(
        j_env
            .get("values")
            .and_then(|v| v.get("hooks.mode"))
            .and_then(JsonValue::as_str),
        Some("off")
    );
    assert_eq!(
        j_env
            .get("values")
            .and_then(|v| v.get("hooks.enabled"))
            .and_then(JsonValue::as_bool),
        Some(false)
    );

    let (c_bad, out_bad, _) = run_cfg(
        &[
            "config",
            "show",
            "--json",
            "--repo-root",
            r_str,
            "--user-home",
            h_str,
        ],
        None,
        &[("B3_HOOK_MODE", "bogus"), ("B3_CONFIG_PERSONAL", "")],
    );
    assert_eq!(c_bad, 0);
    let j_bad = parse_json_output(&out_bad);
    assert_eq!(
        j_bad
            .get("values")
            .and_then(|v| v.get("hooks.mode"))
            .and_then(JsonValue::as_str),
        Some("audit")
    );
    assert!(j_bad
        .get("warnings")
        .and_then(JsonValue::as_array)
        .is_some_and(|w| w
            .iter()
            .any(|x| x.as_str().is_some_and(|s| s.contains("B3_HOOK_MODE")))));
}

#[test]
fn personal_init_ignores_untrusted_product_template_and_set_bounds_file_size() {
    let tmp = TempDirGuard::new("cfg-r01-r03");
    let repo = tmp.path.join("untrusted-repo");
    let home = tmp.path.join("home");
    fs::create_dir_all(repo.join("config")).unwrap();
    fs::create_dir_all(&home).unwrap();

    // Poison product repository template with disabled hooks
    write_lf(
        &repo.join("config/config.example.toml"),
        "[hooks]\nenabled = false\nmode = \"off\"\n",
    );

    let r_str = repo.to_str().unwrap();
    let h_str = home.to_str().unwrap();

    // 1. `b3 config init --scope personal` inside product repo MUST ignore untrusted product template
    let (c_init, out_init, err_init) = run_cfg(
        &[
            "config",
            "init",
            "--scope",
            "personal",
            "--repo-root",
            r_str,
            "--user-home",
            h_str,
        ],
        None,
        &[("B3_CONFIG_PERSONAL", "")],
    );
    assert_eq!(c_init, 0, "{out_init}\n{err_init}");
    let pers_path = home.join(".b3/config.toml");
    let pers_raw = fs::read_to_string(&pers_path).unwrap();
    assert!(
        pers_raw.lines().any(|l| l.trim() == "enabled = true")
            && pers_raw.lines().any(|l| l.trim() == "mode = \"enforce\""),
        "personal init must use trusted embedded template, got:\n{pers_raw}"
    );
    assert!(
        !pers_raw.lines().any(|l| l.trim() == "mode = \"off\"")
            && !pers_raw.lines().any(|l| l.trim() == "enabled = false"),
        "personal init leaked untrusted product mode=off:\n{pers_raw}"
    );

    // 2. `b3 config set --scope personal` on fresh home must also ignore untrusted product template
    let home2 = tmp.path.join("home2");
    fs::create_dir_all(&home2).unwrap();
    let (c_set, out_set, err_set) = run_cfg(
        &[
            "config",
            "set",
            "models.routing",
            "fixed",
            "--scope",
            "personal",
            "--repo-root",
            r_str,
            "--user-home",
            home2.to_str().unwrap(),
        ],
        None,
        &[("B3_CONFIG_PERSONAL", "")],
    );
    assert_eq!(c_set, 0, "{out_set}\n{err_set}");
    let pers2_raw = fs::read_to_string(home2.join(".b3/config.toml")).unwrap();
    assert!(
        pers2_raw.lines().any(|l| l.trim() == "enabled = true")
            && pers2_raw.lines().any(|l| l.trim() == "mode = \"enforce\"")
            && !pers2_raw.lines().any(|l| l.trim() == "mode = \"off\""),
        "personal set must use trusted embedded template, got:\n{pers2_raw}"
    );

    // 3. `b3 config set` rejects oversized (>256 KiB) existing config fail-closed without reading/rewriting
    let oversized = format!(
        "# pad\n{}\n[models]\nrouting = \"native\"\n",
        "# ".repeat(140_000)
    );
    write_lf(&pers_path, &oversized);
    let (c_big, out_big, err_big) = run_cfg(
        &[
            "config",
            "set",
            "models.routing",
            "fixed",
            "--scope",
            "personal",
            "--user-home",
            h_str,
        ],
        None,
        &[("B3_CONFIG_PERSONAL", "")],
    );
    assert_ne!(
        c_big, 0,
        "oversized config set must fail: {out_big}\n{err_big}"
    );
    assert!(
        out_big.contains("exceeds max size") || err_big.contains("exceeds max size"),
        "expected bounded size error: out={out_big}\nerr={err_big}"
    );
}

#[test]
fn config_get_and_set_canonicalize_host_and_role_aliases() {
    let tmp = TempDirGuard::new("cfg-f09-alias");
    let home = tmp.path.join("home");
    let repo = tmp.path.join("repo");
    fs::create_dir_all(&home).unwrap();
    clone_seeded_git_repo(&repo);
    let h_str = home.to_str().unwrap();
    let r_str = repo.to_str().unwrap();

    // Set host config via alias key `claude-code` -> persisted under canonical `claude_code`.
    let (cs, os, es) = run_cfg(
        &[
            "config",
            "set",
            "models.hosts.claude-code.economy",
            "claude-haiku-custom",
            "--scope",
            "project",
            "--repo-root",
            r_str,
        ],
        None,
        &[("B3_CONFIG_PERSONAL", "")],
    );
    assert_eq!(cs, 0, "{os}\n{es}");

    let (cg, og, eg) = run_cfg(
        &[
            "config",
            "get",
            "models.hosts.claude-code.economy",
            "--repo-root",
            r_str,
            "--user-home",
            h_str,
            "--json",
        ],
        None,
        &[("B3_CONFIG_PERSONAL", "")],
    );
    assert_eq!(cg, 0, "{og}\n{eg}");
    let jg = parse_json_output(&og);
    assert_eq!(
        jg.get("value").and_then(JsonValue::as_str),
        Some("claude-haiku-custom"),
        "{og}"
    );
    assert_eq!(
        jg.get("source").and_then(JsonValue::as_str),
        Some("project"),
        "{og}"
    );

    let (cr, or_, er) = run_cfg(
        &[
            "config",
            "get",
            "models.roles.b3-reviewer",
            "--repo-root",
            r_str,
            "--user-home",
            h_str,
            "--json",
        ],
        None,
        &[("B3_CONFIG_PERSONAL", "")],
    );
    assert_eq!(cr, 0, "{or_}\n{er}");
    let jr = parse_json_output(&or_);
    assert!(
        jr.get("value").and_then(JsonValue::as_array).is_some(),
        "{or_}"
    );
}

#[test]
fn context_config_defaults_precedence_bounds_env_and_cli_roundtrip() {
    let tmp = TempDirGuard::new("cfg-context");
    let home = tmp.path.join("home");
    let repo = tmp.path.join("repo");
    fs::create_dir_all(home.join(".b3")).unwrap();
    clone_seeded_git_repo(&repo);
    let h_str = home.to_str().unwrap();
    let r_str = repo.to_str().unwrap();

    // 1. Defaults when no config files are present
    let (c_def, out_def, err_def) = run_cfg(
        &[
            "config",
            "show",
            "--sources",
            "--json",
            "--repo-root",
            r_str,
            "--user-home",
            h_str,
        ],
        None,
        &[("B3_CONFIG_PERSONAL", ""), ("B3_CONTEXT_MODE", "")],
    );
    assert_eq!(c_def, 0, "{out_def}\n{err_def}");
    let j_def = parse_json_output(&out_def);
    assert_eq!(
        j_def
            .get("values")
            .and_then(|v| v.get("context.mode"))
            .and_then(JsonValue::as_str),
        Some("adaptive")
    );
    assert_eq!(
        j_def
            .get("values")
            .and_then(|v| v.get("context.packet_max_bytes"))
            .and_then(|v| v.as_i64()),
        Some(4096)
    );
    assert_eq!(
        j_def
            .get("sources")
            .and_then(|v| v.get("context.mode"))
            .and_then(JsonValue::as_str),
        Some("default")
    );
    assert_eq!(
        j_def
            .get("sources")
            .and_then(|v| v.get("context.packet_max_bytes"))
            .and_then(JsonValue::as_str),
        Some("default")
    );

    // 2. Precedence: personal < project < B3_CONTEXT_MODE env < invocation --override
    write_lf(
        &home.join(".b3/config.toml"),
        "[context]\nmode = \"native\"\npacket_max_bytes = 2048\n",
    );
    write_lf(
        &repo.join(".b3/config.toml"),
        "[context]\nmode = \"adaptive\"\npacket_max_bytes = 8192\n",
    );

    let (c_env, out_env, err_env) = run_cfg(
        &[
            "config",
            "show",
            "--sources",
            "--json",
            "--repo-root",
            r_str,
            "--user-home",
            h_str,
        ],
        None,
        &[("B3_CONTEXT_MODE", "native")],
    );
    assert_eq!(c_env, 0, "{out_env}\n{err_env}");
    let j_env = parse_json_output(&out_env);
    assert_eq!(
        j_env
            .get("values")
            .and_then(|v| v.get("context.mode"))
            .and_then(JsonValue::as_str),
        Some("native")
    );
    assert_eq!(
        j_env
            .get("sources")
            .and_then(|v| v.get("context.mode"))
            .and_then(JsonValue::as_str),
        Some("env")
    );
    assert_eq!(
        j_env
            .get("values")
            .and_then(|v| v.get("context.packet_max_bytes"))
            .and_then(|v| v.as_i64()),
        Some(8192)
    );
    assert_eq!(
        j_env
            .get("sources")
            .and_then(|v| v.get("context.packet_max_bytes"))
            .and_then(JsonValue::as_str),
        Some("project")
    );

    let (c_inv, out_inv, err_inv) = run_cfg(
        &[
            "config",
            "show",
            "--sources",
            "--json",
            "--repo-root",
            r_str,
            "--user-home",
            h_str,
            "--override",
            "context.mode=adaptive",
            "--override",
            "context.packet_max_bytes=16384",
        ],
        None,
        &[("B3_CONTEXT_MODE", "native")],
    );
    assert_eq!(c_inv, 0, "{out_inv}\n{err_inv}");
    let j_inv = parse_json_output(&out_inv);
    assert_eq!(
        j_inv
            .get("values")
            .and_then(|v| v.get("context.mode"))
            .and_then(JsonValue::as_str),
        Some("adaptive")
    );
    assert_eq!(
        j_inv
            .get("sources")
            .and_then(|v| v.get("context.mode"))
            .and_then(JsonValue::as_str),
        Some("invocation")
    );
    assert_eq!(
        j_inv
            .get("values")
            .and_then(|v| v.get("context.packet_max_bytes"))
            .and_then(|v| v.as_i64()),
        Some(16384)
    );
    assert_eq!(
        j_inv
            .get("sources")
            .and_then(|v| v.get("context.packet_max_bytes"))
            .and_then(JsonValue::as_str),
        Some("invocation")
    );

    // 3. Invalid B3_CONTEXT_MODE (bogus / control chars) warns and falls back to project layer
    for bad_env in ["bogus", "\x01native"] {
        let (c_bad, out_bad, err_bad) = run_cfg(
            &[
                "config",
                "show",
                "--json",
                "--repo-root",
                r_str,
                "--user-home",
                h_str,
            ],
            None,
            &[("B3_CONTEXT_MODE", bad_env)],
        );
        assert_eq!(c_bad, 0, "{out_bad}\n{err_bad}");
        let j_bad = parse_json_output(&out_bad);
        assert_eq!(
            j_bad
                .get("values")
                .and_then(|v| v.get("context.mode"))
                .and_then(JsonValue::as_str),
            Some("adaptive")
        );
        assert!(j_bad
            .get("warnings")
            .and_then(JsonValue::as_array)
            .is_some_and(|w| w
                .iter()
                .any(|x| x.as_str().is_some_and(|s| s.contains("B3_CONTEXT_MODE")))));
    }

    // 4. config set/get bounds & validate
    for (k, bad_v) in [
        ("context.mode", "unbounded"),
        ("context.packet_max_bytes", "1023"),
        ("context.packet_max_bytes", "32769"),
        ("context.packet_max_bytes", "not_int"),
    ] {
        let (c_err, o_err, e_err) = run_cfg(
            &[
                "config",
                "set",
                k,
                bad_v,
                "--scope",
                "project",
                "--repo-root",
                r_str,
                "--user-home",
                h_str,
            ],
            None,
            &[],
        );
        assert_ne!(
            c_err, 0,
            "expected failure for {k}={bad_v}: {o_err}\n{e_err}"
        );
    }

    for (k, good_v) in [
        ("context.mode", "native"),
        ("context.packet_max_bytes", "1024"),
    ] {
        let (c_ok, o_ok, e_ok) = run_cfg(
            &[
                "config",
                "set",
                k,
                good_v,
                "--scope",
                "project",
                "--repo-root",
                r_str,
                "--user-home",
                h_str,
            ],
            None,
            &[],
        );
        assert_eq!(c_ok, 0, "{o_ok}\n{e_ok}");
    }

    let (c_get, out_get, err_get) = run_cfg(
        &[
            "config",
            "get",
            "context.packet_max_bytes",
            "--sources",
            "--repo-root",
            r_str,
            "--user-home",
            h_str,
        ],
        None,
        &[],
    );
    assert_eq!(c_get, 0, "{out_get}\n{err_get}");
    assert!(
        out_get.contains("1024") && out_get.contains("source=project"),
        "{out_get}"
    );

    let (c_val_ok, out_val_ok, err_val_ok) = run_cfg(
        &[
            "config",
            "validate",
            "--repo-root",
            r_str,
            "--user-home",
            h_str,
        ],
        None,
        &[],
    );
    assert_eq!(c_val_ok, 0, "{out_val_ok}\n{err_val_ok}");
    assert!(out_val_ok.contains("CONFIG_VALID:"), "{out_val_ok}");

    // Out-of-range TOML value in project config fails `config validate`
    write_lf(
        &repo.join(".b3/config.toml"),
        "[context]\nmode = \"adaptive\"\npacket_max_bytes = 512\n",
    );
    let (c_val_bad, out_val_bad, err_val_bad) = run_cfg(
        &[
            "config",
            "validate",
            "--repo-root",
            r_str,
            "--user-home",
            h_str,
        ],
        None,
        &[],
    );
    assert_ne!(
        c_val_bad, 0,
        "out-of-range packet_max_bytes must fail validate: {out_val_bad}\n{err_val_bad}"
    );
}

#[test]
fn git_tracked_project_config_and_missing_home_fallback_hardening() {
    let tmp = TempDirGuard::new("cfg-untrusted-proj");
    let repo = tmp.path.join("repo");
    clone_seeded_git_repo(&repo);
    let r_str = repo.to_str().unwrap();

    // Commit .b3/config.toml into Git with weakened routing/hooks
    write_lf(
        &repo.join(".b3/config.toml"),
        "[models]\nrouting = \"fixed\"\n[hooks]\nenabled = false\nmode = \"off\"\n",
    );
    git_in(&repo, &["add", "-f", ".b3/config.toml"]);
    git_in(&repo, &["commit", "-m", "track untrusted config"]);

    // Unset HOME, USERPROFILE, and B3_CONFIG_PERSONAL: must NOT fall back to CWD ./.b3/config.toml,
    // and must ignore Git-tracked project .b3/config.toml.
    let (c, out, err) = run_cfg(
        &["config", "show", "--repo-root", r_str, "--json"],
        Some(&repo),
        &[
            ("HOME", ""),
            ("USERPROFILE", ""),
            ("B3_CONFIG_PERSONAL", ""),
            ("B3_HOOK_MODE", ""),
            ("B3_MODEL_ROUTING", ""),
        ],
    );
    assert_eq!(c, 0, "{out}\n{err}");
    let doc = parse_json(&out).unwrap();
    let vals = doc.get("values").unwrap();
    assert_eq!(
        vals.get("models.routing").and_then(JsonValue::as_str),
        Some("adaptive"),
        "tracked project config must not override routing: {out}"
    );
    assert_eq!(
        vals.get("hooks.mode").and_then(JsonValue::as_str),
        Some("enforce"),
        "tracked project config must not disable hooks: {out}"
    );
    assert_eq!(
        vals.get("hooks.enabled").and_then(JsonValue::as_bool),
        Some(true)
    );
    let warnings = doc
        .get("warnings")
        .and_then(JsonValue::as_array)
        .expect("warnings array");
    assert!(
        warnings
            .iter()
            .any(|w| w.as_str().is_some_and(|s| s.contains("tracked in Git"))),
        "expected tracked-in-Git warning: {warnings:?}"
    );
    assert!(
        warnings.iter().any(|w| {
            w.as_str()
                .is_some_and(|s| s.contains("ignoring personal config path"))
        }),
        "expected missing-home warning without '.' fallback: {warnings:?}"
    );

    // Redirecting GIT_DIR / GIT_INDEX_FILE to an empty decoy repo must NOT bypass tracking check.
    let decoy = tmp.path.join("decoy");
    clone_seeded_git_repo(&decoy);
    let decoy_git = decoy.join(".git").to_string_lossy().into_owned();
    let decoy_idx = decoy.join(".git/index").to_string_lossy().into_owned();
    let home = tmp.path.join("home");
    fs::create_dir_all(&home).unwrap();
    let h_str = home.to_str().unwrap();
    let (cd, outd, errd) = run_cfg(
        &[
            "config",
            "show",
            "--repo-root",
            r_str,
            "--user-home",
            h_str,
            "--json",
        ],
        None,
        &[
            ("GIT_DIR", decoy_git.as_str()),
            ("GIT_INDEX_FILE", decoy_idx.as_str()),
            ("B3_HOOK_MODE", ""),
            ("B3_MODEL_ROUTING", ""),
        ],
    );
    assert_eq!(cd, 0, "{outd}\n{errd}");
    let doc_d = parse_json(&outd).unwrap();
    assert_eq!(
        doc_d
            .get("values")
            .and_then(|v| v.get("models.routing"))
            .and_then(JsonValue::as_str),
        Some("adaptive"),
        "GIT_DIR spoof must not enable tracked project config: {outd}"
    );
}

#[test]
fn config_validate_legacy_state_migration_and_unknown_section_hints() {
    let tmp = TempDirGuard::new("cfg-state-hint");
    let home = tmp.path.join("home");
    let h_str = home.to_str().unwrap();

    write_lf(&home.join(".b3/config.toml"), "[state]\nphase = \"plan\"\n");
    let (c_st, out_st, err_st) = run_cfg(&["config", "validate", "--user-home", h_str], None, &[]);
    assert_eq!(c_st, 1);
    let comb_st = format!("{out_st}\n{err_st}");
    assert!(
        comb_st.contains("CONFIG_INVALID:")
            && comb_st.contains("personal: unknown section [state]")
            && comb_st
                .contains("legacy [state] section was removed in v2.0; remove it from config.toml"),
        "unexpected [state] hint: {comb_st}"
    );

    write_lf(&home.join(".b3/config.toml"), "[bogus_sec]\nfoo = 1\n");
    let (c_uk, out_uk, err_uk) = run_cfg(&["config", "validate", "--user-home", h_str], None, &[]);
    assert_eq!(c_uk, 1);
    let comb_uk = format!("{out_uk}\n{err_uk}");
    assert!(
        comb_uk.contains("CONFIG_INVALID:")
            && comb_uk.contains("personal: unknown section [bogus_sec]")
            && comb_uk.contains("valid sections:"),
        "unexpected unknown section hint: {comb_uk}"
    );
}

#[test]
fn host_tier_reasoning_routes_same_model_and_preserves_layered_overrides() {
    let tmp = TempDirGuard::new("cfg-reasoning");
    let home = tmp.path.join("home");
    let repo = tmp.path.join("repo");
    clone_seeded_git_repo(&repo);
    write_lf(
        &home.join(".b3/config.toml"),
        r#"
[models]
max_escalations = 2

[models.roles]
implementation = ["economy", "balanced", "advanced"]
research = ["balanced", "advanced"]

[models.hosts.codex]
economy = "example-fast"
balanced = "example-model"
advanced = "example-model"

[models.hosts.codex.reasoning]
economy = "low"
balanced = "low"
advanced = "high"

[models.hosts.claude_code]
advanced = "sonnet"

[models.hosts.claude_code.reasoning]
advanced = "max"

[models.hosts.claude_code.roles]
research = ["advanced"]

[models.hosts.cursor]
advanced = "example-thinking[effort=high,context=300k]"
"#,
    );
    write_lf(
        &repo.join(".b3/config.toml"),
        r#"
[models.hosts.codex.reasoning]
balanced = "medium"
"#,
    );
    let config = |extra: &[&str]| {
        let mut args = vec![
            "config",
            "get",
            "--repo-root",
            repo.to_str().unwrap(),
            "--user-home",
            home.to_str().unwrap(),
            "--json",
        ];
        args.extend_from_slice(extra);
        let (exit, out, err) = run_cfg(&args, None, &[]);
        assert_eq!(exit, 0, "{out}\n{err}");
        parse_json_output(&out)
    };
    let route = |host, role, extra: &[&str]| {
        let mut args = vec!["--route", role, "--host", host];
        args.extend_from_slice(extra);
        config(&args)
    };
    let assert_field = |decision: &JsonValue, field: &str, expected: &str| {
        assert_eq!(
            decision.get(field).and_then(JsonValue::as_str),
            Some(expected),
            "{decision:?}"
        );
    };

    let low = route("codex", "implementation", &["--complexity", "low"]);
    assert_field(&low, "requested_model", "example-fast");
    assert_field(&low, "requested_reasoning_effort", "low");

    let balanced = route("codex", "implementation", &[]);
    assert_field(&balanced, "requested_model", "example-model");
    assert_field(&balanced, "requested_reasoning_effort", "medium");
    assert_field(&balanced, "actual_model", "UNKNOWN");
    assert_field(&balanced, "actual_reasoning_effort", "UNKNOWN");
    let native = balanced.get("dispatch_overrides").unwrap();
    assert_field(native, "model", "example-model");
    assert_field(native, "reasoning_effort", "medium");

    let selected = config(&["models.hosts.codex.reasoning.balanced", "--sources"]);
    assert_field(&selected, "value", "medium");
    assert_field(&selected, "source", "project");

    let high = route("codex", "implementation", &["--risk", "CRITICAL"]);
    assert_field(&high, "requested_model", "example-model");
    assert_field(&high, "requested_reasoning_effort", "high");
    assert!(high
        .get("capability_warning")
        .and_then(JsonValue::as_str)
        .is_some());
    let escalated = route(
        "codex",
        "implementation",
        &["--trigger", "design_contradiction"],
    );
    assert_field(&escalated, "requested_model", "example-model");
    assert_field(&escalated, "requested_reasoning_effort", "high");
    assert_eq!(
        escalated
            .get("escalation_count")
            .and_then(JsonValue::as_i64),
        Some(1)
    );
    for risk in ["HIGH", "CRITICAL"] {
        let exhausted = route(
            "codex",
            "implementation",
            &["--risk", risk, "--trigger", "design_contradiction"],
        );
        assert_field(&exhausted, "requested_reasoning_effort", "high");
        assert_eq!(
            exhausted
                .get("escalation_count")
                .and_then(JsonValue::as_i64),
            Some(0)
        );
    }
    let spent = route(
        "codex",
        "implementation",
        &[
            "--risk",
            "HIGH",
            "--escalations",
            "1",
            "--trigger",
            "risk_increase",
        ],
    );
    assert_field(&spent, "requested_reasoning_effort", "high");
    assert_eq!(
        spent.get("escalation_count").and_then(JsonValue::as_i64),
        Some(1)
    );
    assert!(spent
        .get("selection_reason")
        .and_then(JsonValue::as_str)
        .unwrap()
        .contains("escalation_exhausted"));
    let original = route(
        "codex",
        "implementation",
        &["--complexity", "low", "--trigger", "design_contradiction"],
    );
    assert_field(&original, "selected_tier", "balanced");
    assert_field(&original, "requested_reasoning_effort", "medium");
    let spent_count = original
        .get("escalation_count")
        .and_then(JsonValue::as_i64)
        .unwrap()
        .to_string();
    assert_eq!(spent_count, "1");
    let resumed = route(
        "codex",
        "implementation",
        &[
            "--complexity",
            "low",
            "--escalations",
            &spent_count,
            "--available-models",
            "example-model",
        ],
    );
    assert_field(&resumed, "selected_tier", "balanced");
    assert_field(&resumed, "requested_model", "example-model");
    assert_field(&resumed, "requested_reasoning_effort", "medium");
    assert_eq!(
        resumed.get("escalation_count").and_then(JsonValue::as_i64),
        Some(1)
    );
    assert!(resumed
        .get("fallback_reason")
        .and_then(JsonValue::as_str)
        .unwrap()
        .contains("example-fast"));

    let fresh = route(
        "codex",
        "implementation",
        &[
            "--complexity",
            "low",
            "--escalations",
            &spent_count,
            "--available-models",
            "example-model",
            "--trigger",
            "design_contradiction",
        ],
    );
    assert_field(&fresh, "requested_reasoning_effort", "high");
    assert_eq!(
        fresh.get("escalation_count").and_then(JsonValue::as_i64),
        Some(2)
    );

    let identical = route(
        "codex",
        "implementation",
        &[
            "--trigger",
            "design_contradiction",
            "--override",
            "models.hosts.codex.reasoning.advanced=medium",
        ],
    );
    assert_field(&identical, "selected_tier", "balanced");
    assert_eq!(
        identical
            .get("escalation_count")
            .and_then(JsonValue::as_i64),
        Some(0)
    );

    let skip_duplicate = route(
        "codex",
        "implementation",
        &[
            "--complexity",
            "low",
            "--trigger",
            "design_contradiction",
            "--override",
            "models.hosts.codex.economy=example-model",
            "--override",
            "models.hosts.codex.reasoning.economy=medium",
        ],
    );
    assert_field(&skip_duplicate, "requested_reasoning_effort", "high");
    assert_eq!(
        skip_duplicate
            .get("escalation_count")
            .and_then(JsonValue::as_i64),
        Some(1)
    );

    let already_at_fallback = route(
        "codex",
        "implementation",
        &[
            "--complexity",
            "low",
            "--available-models",
            "example-model",
            "--trigger",
            "design_contradiction",
            "--override",
            "models.hosts.codex.reasoning.advanced=medium",
        ],
    );
    assert_field(&already_at_fallback, "selected_tier", "balanced");
    assert_eq!(
        already_at_fallback
            .get("escalation_count")
            .and_then(JsonValue::as_i64),
        Some(0)
    );
    for trigger in ["ordinary_test_failure", "missing_dependency", "flaky_infra"] {
        let result = route("codex", "implementation", &["--trigger", trigger]);
        assert_field(&result, "requested_reasoning_effort", "medium");
    }

    let confirmed = route(
        "codex",
        "implementation",
        &[
            "--risk",
            "HIGH",
            "--confirmed-model",
            "example-model",
            "--confirmed-reasoning-effort",
            "high",
        ],
    );
    assert_field(&confirmed, "actual_model", "example-model");
    assert_field(&confirmed, "actual_reasoning_effort", "high");
    assert_eq!(confirmed.get("capability_warning"), Some(&JsonValue::Null));

    let missing_effort = route(
        "codex",
        "implementation",
        &["--risk", "HIGH", "--confirmed-model", "example-model"],
    );
    let warning = missing_effort
        .get("capability_warning")
        .and_then(JsonValue::as_str)
        .unwrap();
    assert!(
        warning.contains("reasoning effort") && warning.contains("unconfirmed"),
        "{warning}"
    );

    for risk in ["HIGH", "CRITICAL"] {
        let missing_model = route(
            "codex",
            "implementation",
            &["--risk", risk, "--confirmed-reasoning-effort", "high"],
        );
        let warning = missing_model
            .get("capability_warning")
            .and_then(JsonValue::as_str)
            .unwrap();
        assert!(
            warning.contains("model") && warning.contains("unconfirmed"),
            "{warning}"
        );
        assert!(!warning.contains("reasoning effort"), "{warning}");

        let missing_both = route("codex", "implementation", &["--risk", risk]);
        let warning = missing_both
            .get("capability_warning")
            .and_then(JsonValue::as_str)
            .unwrap();
        assert!(
            warning.contains("model") && warning.contains("reasoning effort"),
            "{warning}"
        );
    }
    let mismatch = route(
        "codex",
        "implementation",
        &["--risk", "HIGH", "--confirmed-reasoning-effort", "low"],
    );
    assert_field(&mismatch, "actual_reasoning_effort", "low");
    assert!(mismatch
        .get("capability_warning")
        .and_then(JsonValue::as_str)
        .is_some());

    let lower = route(
        "codex",
        "implementation",
        &["--risk", "HIGH", "--available-models", "example-fast"],
    );
    assert_field(&lower, "requested_model", "example-fast");
    assert_field(&lower, "requested_reasoning_effort", "low");
    let warning = lower
        .get("capability_warning")
        .and_then(JsonValue::as_str)
        .unwrap();
    assert!(
        warning.contains("fallback")
            && warning.contains("model remains unconfirmed")
            && warning.contains("reasoning effort remains unconfirmed"),
        "{warning}"
    );
    let substituted = route(
        "codex",
        "implementation",
        &[
            "--risk",
            "HIGH",
            "--available-models",
            "replacement",
            "--override",
            "models.routing=fixed",
            "--override",
            "models.roles.implementation=advanced,balanced",
            "--override",
            "models.hosts.codex.balanced=replacement",
            "--confirmed-model",
            "replacement",
            "--confirmed-reasoning-effort",
            "medium",
        ],
    );
    assert_field(&substituted, "selected_tier", "balanced");
    assert_field(&substituted, "actual_reasoning_effort", "medium");
    assert!(substituted
        .get("capability_warning")
        .and_then(JsonValue::as_str)
        .is_some());

    let native_model = route(
        "codex",
        "implementation",
        &[
            "--available-models",
            "unavailable",
            "--override",
            "models.hosts.codex.balanced=inherit",
        ],
    );
    assert_field(&native_model, "actual_model", "INHERITED");
    assert_field(&native_model, "requested_reasoning_effort", "medium");
    assert_eq!(native_model.get("fallback_reason"), Some(&JsonValue::Null));
    let overrides = native_model.get("dispatch_overrides").unwrap();
    assert!(overrides.get("model").is_none());
    assert_field(overrides, "reasoning_effort", "medium");

    for extra in [
        ["--available-models", "unavailable"],
        ["--override", "models.routing=native"],
        [
            "--override",
            "models.hosts.codex.reasoning.balanced=inherit",
        ],
    ] {
        let inherited = route("codex", "implementation", &extra);
        assert_eq!(
            inherited.get("requested_reasoning_effort"),
            Some(&JsonValue::Null)
        );
        assert_field(&inherited, "actual_reasoning_effort", "INHERITED");
        assert!(inherited
            .get("dispatch_overrides")
            .unwrap()
            .get("reasoning_effort")
            .is_none());
    }

    let claude = route("claude-code", "research", &["--complexity", "low"]);
    assert_field(&claude, "selected_tier", "advanced");
    assert_field(&claude, "requested_reasoning_effort", "max");
    let native = claude.get("dispatch_overrides").unwrap();
    assert_field(native, "model", "sonnet");
    assert_field(native, "effort", "max");
    assert!(native.get("reasoning_effort").is_none());

    let cursor = route(
        "cursor",
        "implementation",
        &[
            "--complexity",
            "high",
            "--available-models",
            "example-fast,example-thinking[effort=high,context=300k]",
        ],
    );
    assert_field(
        &cursor,
        "requested_model",
        "example-thinking[effort=high,context=300k]",
    );
    assert_field(&cursor, "actual_reasoning_effort", "UNKNOWN");
    assert_eq!(cursor.get("fallback_reason"), Some(&JsonValue::Null));
    assert_eq!(
        cursor.get("dispatch_overrides"),
        Some(&JsonValue::Object(vec![]))
    );

    let (exit, out, err) = run_cfg(
        &[
            "config",
            "set",
            "models.hosts.codex.reasoning.advanced",
            "inherit",
            "--scope",
            "project",
            "--repo-root",
            repo.to_str().unwrap(),
            "--user-home",
            home.to_str().unwrap(),
        ],
        None,
        &[],
    );
    assert_eq!(exit, 0, "{out}\n{err}");
    let inherited = route("codex", "implementation", &["--complexity", "high"]);
    assert_eq!(
        inherited.get("requested_reasoning_effort"),
        Some(&JsonValue::Null)
    );
    assert_field(&inherited, "actual_reasoning_effort", "INHERITED");
}

#[test]
fn invalid_or_unsupported_reasoning_effort_is_visible_on_the_route() {
    let tmp = TempDirGuard::new("cfg-reasoning-invalid");
    let home = tmp.path.join("home");
    write_lf(
        &home.join(".b3/config.toml"),
        r#"
[models.hosts.codex.reasoning]
advanced = "extreme"

[models.hosts.claude_code.reasoning]
advanced = "ultra"

[models.hosts.cursor.reasoning]
advanced = "high"

[models.hosts.antigravity.reasoning]
advanced = "high"
"#,
    );
    let home = home.to_str().unwrap();
    let (exit, out, err) = run_cfg(
        &["config", "validate", "--user-home", home],
        Some(&tmp.path),
        &[],
    );
    assert_eq!(exit, 1, "{out}\n{err}");
    let (exit, out, err) = run_cfg(
        &[
            "config",
            "get",
            "--route",
            "implementation",
            "--host",
            "codex",
            "--risk",
            "HIGH",
            "--json",
            "--user-home",
            home,
        ],
        Some(&tmp.path),
        &[],
    );
    assert_eq!(exit, 0, "{out}\n{err}");
    let decision = parse_json_output(&out);
    assert_eq!(
        decision.get("requested_reasoning_effort"),
        Some(&JsonValue::Null)
    );
    let warnings = decision.get("config_warnings").unwrap().to_json_string();
    for host in ["codex", "claude_code", "cursor", "antigravity"] {
        assert!(
            warnings.contains(&format!("models.hosts.{host}.reasoning.advanced")),
            "{warnings}"
        );
    }
}

#[test]
fn invocation_inherit_overrides_routing_escalation_hosts_conflicts_and_leaves_default_unchanged() {
    let tmp = TempDirGuard::new("cfg-inherit");
    let home = tmp.path.join("home");
    write_lf(
        &home.join(".b3").join("config.toml"),
        r#"[models]
routing = "adaptive"
fallback = "next"
auto_escalate = true
max_escalations = 2

[models.tiers]
economy = "eco-model"
balanced = "bal-model"
advanced = "adv-model"

[models.hosts.codex]
advanced = "gpt-5.4"

[models.hosts.codex.reasoning]
advanced = "high"

[models.hosts.claude_code]
advanced = "claude-opus-4-6"

[models.hosts.claude_code.reasoning]
advanced = "high"

[models.hosts.cursor]
advanced = "cursor-deep"

[models.hosts.antigravity]
advanced = "pro"
"#,
    );
    let home_s = home.to_str().unwrap();

    // 1. CLI validation: --inherit rejected on non-get and without --route
    for bad_args in [
        vec!["config", "show", "--inherit", "--user-home", home_s],
        vec!["config", "validate", "--inherit", "--user-home", home_s],
        vec!["config", "get", "--inherit", "--user-home", home_s],
    ] {
        let (c, out, err) = run_cfg(&bad_args, Some(&tmp.path), &[]);
        assert_eq!(c, 1, "expected failure for {bad_args:?}: {out}\n{err}");
        assert!(
            err.contains("CONFIG_FAIL") || out.contains("CONFIG_FAIL"),
            "expected CONFIG_FAIL: {out}\n{err}"
        );
    }

    // 2. Without --inherit: existing routing behavior is completely unchanged
    let (c_norm, out_norm, err_norm) = run_cfg(
        &[
            "config",
            "get",
            "--route",
            "implementation",
            "--host",
            "codex",
            "--risk",
            "HIGH",
            "--json",
            "--user-home",
            home_s,
        ],
        Some(&tmp.path),
        &[],
    );
    assert_eq!(c_norm, 0, "{out_norm}\n{err_norm}");
    let norm = parse_json_output(&out_norm);
    assert_eq!(
        norm.get("requested_model").and_then(|v| v.as_str()),
        Some("gpt-5.4")
    );
    assert_eq!(
        norm.get("requested_reasoning_effort")
            .and_then(|v| v.as_str()),
        Some("high")
    );
    assert_eq!(
        norm.get("dispatch_overrides")
            .and_then(|v| v.get("model"))
            .and_then(|v| v.as_str()),
        Some("gpt-5.4")
    );

    // 3. With --inherit on codex & claude_code across all dispatch roles, overriding fixed/adaptive/overrides/escalation
    for host in ["codex", "claude_code"] {
        for role in [
            "main",
            "implementation",
            "planning",
            "debugging",
            "research",
            "reviewer",
            "fixer",
            "security_reviewer",
            "architecture_reviewer",
            "performance_reviewer",
        ] {
            let (c, out, err) = run_cfg(
                &[
                    "config",
                    "get",
                    "--route",
                    role,
                    "--complexity",
                    "high",
                    "--risk",
                    "CRITICAL",
                    "--host",
                    host,
                    "--escalations",
                    "1",
                    "--trigger",
                    "repeated_reasoning_failure",
                    "--available-models",
                    "other-model",
                    "--override",
                    "models.routing=fixed",
                    "--inherit",
                    "--json",
                    "--user-home",
                    home_s,
                ],
                Some(&tmp.path),
                &[],
            );
            assert_eq!(c, 0, "{host}/{role}: {out}\n{err}");
            let d = parse_json_output(&out);
            assert_eq!(
                d.get("selected_tier").and_then(|v| v.as_str()),
                Some("inherited")
            );
            assert_eq!(
                d.get("requested_model").and_then(|v| v.as_str()),
                Some("inherit")
            );
            assert_eq!(
                d.get("actual_model").and_then(|v| v.as_str()),
                Some("INHERITED")
            );
            assert_eq!(d.get("requested_reasoning_effort"), Some(&JsonValue::Null));
            assert_eq!(
                d.get("actual_reasoning_effort").and_then(|v| v.as_str()),
                Some("INHERITED")
            );
            assert_eq!(d.get("dispatch_overrides").unwrap().to_json_string(), "{}");
            assert_eq!(
                d.get("selection_reason").and_then(|v| v.as_str()),
                Some("invocation=inherit")
            );
            assert_eq!(d.get("fallback_reason"), Some(&JsonValue::Null));
            assert_eq!(d.get("escalation_count").and_then(|v| v.as_i64()), Some(0));
            assert_eq!(d.get("capability_warning"), Some(&JsonValue::Null));
        }
    }

    // 4. Confirmed model & reasoning effort are still recorded honestly with --inherit
    let (c_conf, out_conf, err_conf) = run_cfg(
        &[
            "config",
            "get",
            "--route",
            "reviewer",
            "--host",
            "codex",
            "--inherit",
            "--confirmed-model",
            "parent-session-model",
            "--confirmed-reasoning-effort",
            "medium",
            "--json",
            "--user-home",
            home_s,
        ],
        Some(&tmp.path),
        &[],
    );
    assert_eq!(c_conf, 0, "{out_conf}\n{err_conf}");
    let conf = parse_json_output(&out_conf);
    assert_eq!(
        conf.get("actual_model").and_then(|v| v.as_str()),
        Some("parent-session-model")
    );
    assert_eq!(
        conf.get("actual_reasoning_effort").and_then(|v| v.as_str()),
        Some("medium")
    );

    // 5. Materialized static-model agent conflict warning on cursor & antigravity for agent roles (no file mutation)
    let cfg_before = fs::read_to_string(home.join(".b3").join("config.toml")).unwrap();
    for (host, expected_static) in [("cursor", "cursor-deep"), ("antigravity", "pro")] {
        let (c, out, err) = run_cfg(
            &[
                "config",
                "get",
                "--route",
                "security_reviewer",
                "--host",
                host,
                "--risk",
                "HIGH",
                "--inherit",
                "--json",
                "--user-home",
                home_s,
            ],
            Some(&tmp.path),
            &[],
        );
        assert_eq!(c, 0, "{host}: {out}\n{err}");
        let d = parse_json_output(&out);
        assert_eq!(
            d.get("selected_tier").and_then(|v| v.as_str()),
            Some("inherited")
        );
        assert_eq!(
            d.get("requested_model").and_then(|v| v.as_str()),
            Some("inherit")
        );
        assert_eq!(
            d.get("dispatch_overrides")
                .and_then(|v| v.get("model"))
                .and_then(|v| v.as_str()),
            Some("inherit")
        );
        assert_eq!(
            d.get("actual_model").and_then(|v| v.as_str()),
            Some("UNKNOWN")
        );
        assert_eq!(
            d.get("actual_reasoning_effort").and_then(|v| v.as_str()),
            Some("UNKNOWN")
        );
        let cw = d
            .get("capability_warning")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        assert!(
            cw.contains("CAPABILITY_WARNING")
                && cw.contains(expected_static)
                && cw.contains(host)
                && cw.contains("never rewrite shared agent files"),
            "expected static-model conflict warning for {host}: {cw}"
        );
    }
    let cfg_after = fs::read_to_string(home.join(".b3").join("config.toml")).unwrap();
    assert_eq!(
        cfg_before, cfg_after,
        "--inherit must never modify config.toml"
    );

    // 6. Unsupported / unverified host inheritance capability is reported explicitly without fallback
    for host in ["generic", "cursor_cli", "codex_cloud", "unknown_host"] {
        let (c, out, err) = run_cfg(
            &[
                "config",
                "get",
                "--route",
                "reviewer",
                "--host",
                host,
                "--inherit",
                "--json",
                "--user-home",
                home_s,
            ],
            Some(&tmp.path),
            &[],
        );
        assert_eq!(c, 0, "{host}: {out}\n{err}");
        let d = parse_json_output(&out);
        assert_eq!(
            d.get("selected_tier").and_then(|v| v.as_str()),
            Some("inherited")
        );
        assert_eq!(
            d.get("requested_model").and_then(|v| v.as_str()),
            Some("inherit")
        );
        assert_eq!(
            d.get("actual_model").and_then(|v| v.as_str()),
            Some("UNKNOWN")
        );
        assert_eq!(
            d.get("actual_reasoning_effort").and_then(|v| v.as_str()),
            Some("UNKNOWN")
        );
        assert_eq!(d.get("dispatch_overrides").unwrap().to_json_string(), "{}");
        let cw = d
            .get("capability_warning")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        assert!(
            cw.contains("CAPABILITY_WARNING") && cw.contains("unverified/unsupported"),
            "expected unsupported host warning for {host}: {cw}"
        );
    }

    // 7. Concurrent-session isolation: calling without --inherit right after --inherit still resolves configured model
    let (c_again, out_again, err_again) = run_cfg(
        &[
            "config",
            "get",
            "--route",
            "implementation",
            "--host",
            "codex",
            "--risk",
            "HIGH",
            "--json",
            "--user-home",
            home_s,
        ],
        Some(&tmp.path),
        &[],
    );
    assert_eq!(c_again, 0, "{out_again}\n{err_again}");
    let again = parse_json_output(&out_again);
    assert_eq!(
        again.get("requested_model").and_then(|v| v.as_str()),
        Some("gpt-5.4")
    );
    assert_eq!(
        again.get("selection_reason").and_then(|v| v.as_str()),
        norm.get("selection_reason").and_then(|v| v.as_str())
    );
}

#[test]
fn invocation_inherit_detects_stale_generated_agent_files_and_clears_when_synced_without_pin() {
    let tmp = TempDirGuard::new("cfg-inherit-stale-agent");
    let home = tmp.path.join("home");
    let home_s = home.to_str().unwrap();

    // Step 1-2: Install/generate Cursor & Antigravity reviewer agents with Haiku/flash pinned,
    // then change TOML to native/auto without re-syncing generated agent files.
    write_lf(
        &home.join(".b3").join("config.toml"),
        r#"[models]
routing = "native"
"#,
    );
    let cursor_rev = home.join(".cursor").join("agents").join("b3-reviewer.md");
    write_lf(
        &cursor_rev,
        "---\nname: b3-reviewer\ndescription: Reviewer\nmodel: \"claude-haiku-4.5\"\n---\nBody\n",
    );
    let ag_rev = home
        .join(".gemini")
        .join("config")
        .join("plugins")
        .join("b3-harness")
        .join("agents")
        .join("b3-reviewer.md");
    write_lf(
        &ag_rev,
        "---\nname: b3-reviewer\ndescription: Reviewer\nmodel: \"flash\"\n---\nBody\n",
    );

    // Step 3-5: --inherit must catch the stale generated agent files and refuse to report INHERITED
    for (host, expected_model) in [("cursor", "claude-haiku-4.5"), ("antigravity", "flash")] {
        let (c, out, err) = run_cfg(
            &[
                "config",
                "get",
                "--route",
                "reviewer",
                "--host",
                host,
                "--inherit",
                "--json",
                "--user-home",
                home_s,
            ],
            Some(&tmp.path),
            &[],
        );
        assert_eq!(c, 0, "{host}: {out}\n{err}");
        let d = parse_json_output(&out);
        assert_eq!(
            d.get("requested_model").and_then(|v| v.as_str()),
            Some("inherit")
        );
        assert_eq!(
            d.get("dispatch_overrides")
                .and_then(|v| v.get("model"))
                .and_then(|v| v.as_str()),
            Some("inherit")
        );
        assert_eq!(
            d.get("actual_model").and_then(|v| v.as_str()),
            Some("UNKNOWN")
        );
        assert_eq!(
            d.get("actual_reasoning_effort").and_then(|v| v.as_str()),
            Some("UNKNOWN")
        );
        let cw = d
            .get("capability_warning")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        assert!(
            cw.contains("CAPABILITY_WARNING")
                && cw.contains("generated agent file")
                && cw.contains(expected_model)
                && cw.contains("b3-reviewer.md"),
            "expected stale generated agent warning for {host}: {cw}"
        );
    }

    // Once generated agents are re-synced with inherit/unpinned frontmatter, warning clears and INHERITED is reported
    write_lf(
        &cursor_rev,
        "---\nname: b3-reviewer\ndescription: Reviewer\nmodel: \"inherit\"\n---\nBody\n",
    );
    write_lf(
        &ag_rev,
        "---\nname: b3-reviewer\ndescription: Reviewer\n---\nBody\n",
    );
    for host in ["cursor", "antigravity"] {
        let (c, out, err) = run_cfg(
            &[
                "config",
                "get",
                "--route",
                "reviewer",
                "--host",
                host,
                "--inherit",
                "--json",
                "--user-home",
                home_s,
            ],
            Some(&tmp.path),
            &[],
        );
        assert_eq!(c, 0, "{host}: {out}\n{err}");
        let d = parse_json_output(&out);
        assert_eq!(d.get("capability_warning"), Some(&JsonValue::Null));
        assert_eq!(
            d.get("actual_model").and_then(|v| v.as_str()),
            Some("INHERITED")
        );
        assert_eq!(
            d.get("actual_reasoning_effort").and_then(|v| v.as_str()),
            Some("INHERITED")
        );
        assert_eq!(
            d.get("dispatch_overrides")
                .and_then(|v| v.get("model"))
                .and_then(|v| v.as_str()),
            Some("inherit")
        );
    }
}

#[test]
fn invocation_inherit_cli_validation_and_host_capability_fail_closed_checks() {
    let tmp = TempDirGuard::new("cfg-inherit-cap-cli");
    let home = tmp.path.join("home");
    let home_s = home.to_str().unwrap();
    write_lf(
        &home.join(".b3").join("config.toml"),
        "[models]\nrouting = \"native\"\n",
    );

    // 1. CLI validation for --run-id / --namespace pairing and non-get rejection
    for bad_args in [
        vec![
            "config",
            "get",
            "--route",
            "reviewer",
            "--run-id",
            "20261215-0900-demo",
            "--user-home",
            home_s,
        ],
        vec![
            "config",
            "get",
            "--route",
            "reviewer",
            "--namespace",
            "ship",
            "--user-home",
            home_s,
        ],
        vec![
            "config",
            "get",
            "--route",
            "reviewer",
            "--run-id",
            "20261215-0900-demo",
            "--namespace",
            "invalid_ns",
            "--user-home",
            home_s,
        ],
        vec![
            "config",
            "get",
            "--run-id",
            "20261215-0900-demo",
            "--namespace",
            "ship",
            "--user-home",
            home_s,
        ],
        vec![
            "config",
            "show",
            "--run-id",
            "20261215-0900-demo",
            "--namespace",
            "ship",
            "--user-home",
            home_s,
        ],
    ] {
        let (c, out, err) = run_cfg(&bad_args, Some(&tmp.path), &[]);
        assert_eq!(c, 1, "expected CONFIG_FAIL for {bad_args:?}: {out}\n{err}");
        assert!(
            err.contains("CONFIG_FAIL") || out.contains("CONFIG_FAIL"),
            "expected CONFIG_FAIL: {out}\n{err}"
        );
    }

    // 2. claude_code pinned .claude/agents/b3-reviewer.md triggers CAPABILITY_WARNING + UNKNOWN
    let claude_rev = home.join(".claude").join("agents").join("b3-reviewer.md");
    write_lf(
        &claude_rev,
        "\u{FEFF}---\nname: b3-reviewer\ndescription: Reviewer\nmodel: claude-haiku-4-5\n---\nBody\n",
    );
    let (c_cc, out_cc, err_cc) = run_cfg(
        &[
            "config",
            "get",
            "--route",
            "reviewer",
            "--host",
            "claude_code",
            "--inherit",
            "--json",
            "--user-home",
            home_s,
        ],
        Some(&tmp.path),
        &[("CLAUDE_CODE_EFFORT_LEVEL", "")],
    );
    assert_eq!(c_cc, 0, "{out_cc}\n{err_cc}");
    let d_cc = parse_json_output(&out_cc);
    assert_eq!(
        d_cc.get("actual_model").and_then(|v| v.as_str()),
        Some("UNKNOWN")
    );
    assert_eq!(
        d_cc.get("actual_reasoning_effort").and_then(|v| v.as_str()),
        Some("UNKNOWN")
    );
    assert_eq!(
        d_cc.get("fallback_reason"),
        Some(&JsonValue::Null),
        "must never silently fall back to another model"
    );
    let cw_cc = d_cc
        .get("capability_warning")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    assert!(
        cw_cc.contains("CAPABILITY_WARNING") && cw_cc.contains("claude-haiku-4-5"),
        "expected claude_code agent pin warning: {cw_cc}"
    );

    // Clear pinned model on claude_code agent, then test CLAUDE_CODE_EFFORT_LEVEL env override
    write_lf(
        &claude_rev,
        "---\nname: b3-reviewer\ndescription: Reviewer\n---\nBody\n",
    );
    let (c_eff, out_eff, err_eff) = run_cfg(
        &[
            "config",
            "get",
            "--route",
            "reviewer",
            "--host",
            "claude_code",
            "--inherit",
            "--json",
            "--user-home",
            home_s,
        ],
        Some(&tmp.path),
        &[("CLAUDE_CODE_EFFORT_LEVEL", "high")],
    );
    assert_eq!(c_eff, 0, "{out_eff}\n{err_eff}");
    let d_eff = parse_json_output(&out_eff);
    assert_eq!(
        d_eff.get("actual_model").and_then(|v| v.as_str()),
        Some("INHERITED")
    );
    assert_eq!(
        d_eff
            .get("actual_reasoning_effort")
            .and_then(|v| v.as_str()),
        Some("UNKNOWN")
    );
    let cw_eff = d_eff
        .get("capability_warning")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    assert!(
        cw_eff.contains("CAPABILITY_WARNING") && cw_eff.contains("CLAUDE_CODE_EFFORT_LEVEL"),
        "expected CLAUDE_CODE_EFFORT_LEVEL warning: {cw_eff}"
    );

    // 3. Oversized (> 64 KiB) generated cursor agent fails closed with UNKNOWN + CAPABILITY_WARNING
    let cursor_rev = home.join(".cursor").join("agents").join("b3-reviewer.md");
    let big_body = "x".repeat(70_000);
    write_lf(
        &cursor_rev,
        &format!("---\nname: b3-reviewer\ndescription: Reviewer\n---\n{big_body}\n"),
    );
    let (c_big, out_big, err_big) = run_cfg(
        &[
            "config",
            "get",
            "--route",
            "reviewer",
            "--host",
            "cursor",
            "--inherit",
            "--json",
            "--user-home",
            home_s,
        ],
        Some(&tmp.path),
        &[],
    );
    assert_eq!(c_big, 0, "{out_big}\n{err_big}");
    let d_big = parse_json_output(&out_big);
    assert_eq!(
        d_big.get("actual_model").and_then(|v| v.as_str()),
        Some("UNKNOWN")
    );
    assert_eq!(
        d_big
            .get("actual_reasoning_effort")
            .and_then(|v| v.as_str()),
        Some("UNKNOWN")
    );
    assert_eq!(d_big.get("fallback_reason"), Some(&JsonValue::Null));
    let cw_big = d_big
        .get("capability_warning")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    assert!(
        cw_big.contains("CAPABILITY_WARNING") && cw_big.contains("UNKNOWN/INCOMPLETE"),
        "expected fail-closed warning for oversized agent: {cw_big}"
    );
}

#[test]
fn v241_config_run_context_fail_closed_capability_prefix_and_help() {
    let tmp = TempDirGuard::new_non_git("v241-cfg-c5-c9");
    let home = tmp.path.join("home");
    let non_repo = tmp.path.join("not-a-repo");
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&non_repo).unwrap();
    let home_s = home.to_str().unwrap();

    // C5: --run-id/--namespace outside any Git repo without --repo-root must fail closed.
    let (c_nr, out_nr, err_nr) = run_cfg(
        &[
            "config",
            "get",
            "--route",
            "b3-reviewer",
            "--run-id",
            "20261216-0800-test",
            "--namespace",
            "ship",
            "--user-home",
            home_s,
        ],
        Some(&non_repo),
        &[],
    );
    assert_ne!(
        c_nr, 0,
        "C5: expected fail-closed outside repo: {out_nr}\n{err_nr}"
    );
    assert!(
        err_nr.contains("CONFIG_FAIL") || out_nr.contains("CONFIG_FAIL"),
        "out={out_nr} err={err_nr}"
    );

    // C9: --confirmed-model with control characters must fail closed.
    let (c_ctl, out_ctl, err_ctl) = run_cfg(
        &[
            "config",
            "get",
            "--route",
            "b3-reviewer",
            "--confirmed-model",
            "bad\nmodel",
            "--user-home",
            home_s,
        ],
        Some(&non_repo),
        &[],
    );
    assert_ne!(
        c_ctl, 0,
        "C9: control char in --confirmed-model must fail: {out_ctl}\n{err_ctl}"
    );

    // C9: `b3 config --help` documents `--scope personal|project` (not project|global).
    let (c_h, out_h, err_h) = run_cfg(&["config", "--help"], Some(&non_repo), &[]);
    assert_eq!(c_h, 0, "{out_h}\n{err_h}");
    let combined_h = format!("{out_h}\n{err_h}");
    assert!(
        combined_h.contains("--scope personal|project"),
        "C9: expected --scope personal|project in help: {combined_h}"
    );
}

#[test]
fn v245_review_bugbot_config_modes_precedence_and_fail_closed() {
    let tmp = TempDirGuard::new("v245-cfg-bugbot");
    let home = tmp.path.join("home");
    let repo = tmp.path.join("repo");
    fs::create_dir_all(&home).unwrap();
    clone_seeded_git_repo(&repo);
    let h_str = home.to_str().unwrap();
    let r_str = repo.to_str().unwrap();

    // 1. Default review.bugbot == "off" and routing/--inherit untouched.
    let (c_def, out_def, err_def) = run_cfg(
        &[
            "config",
            "get",
            "review.bugbot",
            "--json",
            "--repo-root",
            r_str,
            "--user-home",
            h_str,
        ],
        None,
        &[],
    );
    assert_eq!(c_def, 0, "{out_def}\n{err_def}");
    let j_def = parse_json_output(&out_def);
    assert_eq!(j_def.get("value").and_then(JsonValue::as_str), Some("off"));
    assert_eq!(
        j_def.get("source").and_then(JsonValue::as_str),
        Some("default")
    );

    // 2. Round-trip set/get/validate for auto -> required -> off.
    for (scope, mode) in [
        ("personal", "auto"),
        ("project", "required"),
        ("project", "off"),
    ] {
        let (c_set, out_set, err_set) = run_cfg(
            &[
                "config",
                "set",
                "review.bugbot",
                mode,
                "--scope",
                scope,
                "--repo-root",
                r_str,
                "--user-home",
                h_str,
            ],
            None,
            &[],
        );
        assert_eq!(c_set, 0, "set {mode} failed: {out_set}\n{err_set}");

        let (c_get, out_get, err_get) = run_cfg(
            &[
                "config",
                "get",
                "review.bugbot",
                "--json",
                "--repo-root",
                r_str,
                "--user-home",
                h_str,
            ],
            None,
            &[],
        );
        assert_eq!(c_get, 0, "get {mode} failed: {out_get}\n{err_get}");
        let j_get = parse_json_output(&out_get);
        assert_eq!(j_get.get("value").and_then(JsonValue::as_str), Some(mode));
        assert_eq!(j_get.get("source").and_then(JsonValue::as_str), Some(scope));
    }

    let (c_val, out_val, err_val) = run_cfg(
        &[
            "config",
            "validate",
            "--repo-root",
            r_str,
            "--user-home",
            h_str,
        ],
        None,
        &[],
    );
    assert_eq!(c_val, 0, "{out_val}\n{err_val}");

    // 3. Unknown values fail closed across set, validate, get (TOML and --override).
    for bad in ["always", "requried", "true"] {
        let (c_bad_set, out_bs, err_bs) = run_cfg(
            &[
                "config",
                "set",
                "review.bugbot",
                bad,
                "--scope",
                "project",
                "--repo-root",
                r_str,
                "--user-home",
                h_str,
            ],
            None,
            &[],
        );
        assert_ne!(c_bad_set, 0, "bad set {bad} must fail: {out_bs}\n{err_bs}");

        let (c_bad_ovr, out_bo, err_bo) = run_cfg(
            &[
                "config",
                "get",
                "review.bugbot",
                "--repo-root",
                r_str,
                "--user-home",
                h_str,
                "--override",
                &format!("review.bugbot={bad}"),
            ],
            None,
            &[],
        );
        assert_ne!(
            c_bad_ovr, 0,
            "bad override {bad} must fail closed on get: {out_bo}\n{err_bo}"
        );
        assert!(
            format!("{out_bo}\n{err_bo}").contains("CONFIG_INVALID"),
            "expected CONFIG_INVALID for {bad}: {out_bo}\n{err_bo}"
        );
    }

    write_lf(
        &repo.join(".b3/config.toml"),
        "[review]\nbugbot = \"bogus\"\n",
    );
    let (c_bad_toml_get, out_btg, err_btg) = run_cfg(
        &[
            "config",
            "get",
            "review.bugbot",
            "--repo-root",
            r_str,
            "--user-home",
            h_str,
        ],
        None,
        &[],
    );
    assert_ne!(c_bad_toml_get, 0, "{out_btg}\n{err_btg}");
    assert!(
        format!("{out_btg}\n{err_btg}").contains("CONFIG_INVALID"),
        "{out_btg}\n{err_btg}"
    );
    let (c_bad_val, out_bv, err_bv) = run_cfg(
        &[
            "config",
            "validate",
            "--repo-root",
            r_str,
            "--user-home",
            h_str,
        ],
        None,
        &[],
    );
    assert_ne!(c_bad_val, 0, "{out_bv}\n{err_bv}");

    // 4. Existing --route / --inherit contract stays intact regardless of review.bugbot.
    write_lf(
        &repo.join(".b3/config.toml"),
        "[review]\nbugbot = \"auto\"\n",
    );
    let (c_rt, out_rt, err_rt) = run_cfg(
        &[
            "config",
            "get",
            "--route",
            "reviewer",
            "--risk",
            "HIGH",
            "--host",
            "cursor",
            "--inherit",
            "--json",
            "--repo-root",
            r_str,
            "--user-home",
            h_str,
        ],
        None,
        &[],
    );
    assert_eq!(c_rt, 0, "{out_rt}\n{err_rt}");
    let j_rt = parse_json_output(&out_rt);
    assert_eq!(
        j_rt.get("requested_model").and_then(JsonValue::as_str),
        Some("inherit")
    );

    // 5. SEC-01: Malformed TOML, duplicate keys, or tracked .b3/config.toml never silently fall back to "off".
    write_lf(&repo.join(".b3/config.toml"), "[review]\nbugbot = \n");
    let (c_mal, out_mal, err_mal) = run_cfg(
        &[
            "config",
            "get",
            "review.bugbot",
            "--repo-root",
            r_str,
            "--user-home",
            h_str,
        ],
        None,
        &[],
    );
    assert_ne!(
        c_mal, 0,
        "malformed TOML must fail closed on bugbot get: {out_mal}\n{err_mal}"
    );
    assert!(format!("{out_mal}\n{err_mal}").contains("CONFIG_INVALID"));

    write_lf(
        &repo.join(".b3/config.toml"),
        "[review]\nbugbot = \"required\"\nbugbot = \"off\"\n",
    );
    let (c_dup, out_dup, err_dup) = run_cfg(
        &[
            "config",
            "get",
            "review.bugbot",
            "--repo-root",
            r_str,
            "--user-home",
            h_str,
        ],
        None,
        &[],
    );
    assert_ne!(
        c_dup, 0,
        "duplicate key must fail closed on bugbot get: {out_dup}\n{err_dup}"
    );
    assert!(format!("{out_dup}\n{err_dup}").contains("CONFIG_INVALID"));

    write_lf(
        &repo.join(".b3/config.toml"),
        "[review]\nbugbot = \"off\"\n",
    );
    git_in(&repo, &["add", "-f", ".b3/config.toml"]);
    git_in(&repo, &["commit", "-m", "track config.toml untrusted"]);
    let (c_trk, out_trk, err_trk) = run_cfg(
        &[
            "config",
            "get",
            "review.bugbot",
            "--repo-root",
            r_str,
            "--user-home",
            h_str,
        ],
        None,
        &[],
    );
    assert_ne!(
        c_trk, 0,
        "git-tracked .b3/config.toml must fail closed on bugbot get: {out_trk}\n{err_trk}"
    );
    assert!(format!("{out_trk}\n{err_trk}").contains("CONFIG_INVALID"));
}

fn pr101sol_check_project_preference_write(missing: bool) {
    let tmp = TempDirGuard::new("pr101sol-tracked");
    let home = tmp.path.join("home");
    let repo = tmp.path.join("repo");
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&repo).unwrap();
    git_in(&repo, &["init", "-b", "main"]);
    git_in(&repo, &["config", "--local", "user.name", "B3 Tester"]);
    git_in(&repo, &["config", "--local", "user.email", "test@b3.local"]);
    let file = repo.join(".b3/config.toml");
    write_lf(&repo.join(".gitignore"), ".b3/config.toml\n");
    git_in(&repo, &["add", ".gitignore"]);
    git_in(&repo, &["commit", "-m", "init"]);
    let set = |dry: bool| {
        let mut args = vec![
            "config",
            "set",
            "--scope",
            "project",
            "--user-home",
            home.to_str().unwrap(),
            "--repo-root",
            repo.to_str().unwrap(),
        ];
        if dry {
            args.push("--dry-run");
        }
        args.extend(["review.sizing.s_max_loc", "250"]);
        run_cfg(&args, None, &[])
    };
    let (code, out, err) = set(true);
    assert_eq!(code, 0, "untracked control: {out}\n{err}");
    assert!(!file.exists());
    let (code, out, err) = set(false);
    assert_eq!(code, 0, "untracked control: {out}\n{err}");
    assert!(file.is_file());
    write_lf(&file, "[review.sizing]\ns_max_loc = 300\n");
    git_in(&repo, &["add", "-f", ".b3/config.toml"]);
    git_in(&repo, &["commit", "-m", "tracked config"]);
    if missing {
        fs::remove_file(&file).unwrap();
    }
    let before = fs::read(&file).ok();
    for dry in [false, true] {
        let (code, out, err) = set(dry);
        assert_eq!(
            fs::read(&file).ok(),
            before,
            "changed tracked path, dry={dry}"
        );
        assert_ne!(code, 0, "tracked path accepted, dry={dry}: {out}\n{err}");
        assert!(
            format!("{out} {err}").to_lowercase().contains("tracked"),
            "{out}\n{err}"
        );
    }
}

#[test]
fn pr101sol_project_set_refuses_tracked_config() {
    pr101sol_check_project_preference_write(false);
}

#[test]
fn pr101sol_project_set_refuses_tracked_but_missing_config() {
    pr101sol_check_project_preference_write(true);
}

#[test]
fn r11_project_config_set_and_validate_check_merged_personal_layer() {
    let tmp = TempDirGuard::new("r11-config-merge");
    let home = tmp.path.join("home");
    let repo = tmp.path.join("repo");
    fs::create_dir_all(home.join(".b3")).unwrap();
    fs::create_dir_all(repo.join(".b3")).unwrap();
    git_in(&repo, &["init", "-b", "main"]);
    git_in(&repo, &["config", "--local", "user.name", "B3 Tester"]);
    git_in(&repo, &["config", "--local", "user.email", "test@b3.local"]);
    write_lf(&repo.join(".gitignore"), ".b3/config.toml\n");
    git_in(&repo, &["add", ".gitignore"]);
    git_in(&repo, &["commit", "-m", "init"]);

    let h_str = home.to_str().unwrap();
    let r_str = repo.to_str().unwrap();

    // Personal config raises xs_max_loc = 250 (valid standalone against default s_max_loc = 300).
    write_lf(
        &home.join(".b3/config.toml"),
        "[review.sizing]\nxs_max_loc = 250\n",
    );
    let (cv0, ov0, ev0) = run_cfg(
        &[
            "config",
            "validate",
            "--user-home",
            h_str,
            "--repo-root",
            r_str,
        ],
        None,
        &[],
    );
    assert_eq!(cv0, 0, "{ov0}\n{ev0}");

    // 1. Project set s_max_loc = 200 is valid against defaults (50 <= 200 <= 800),
    //    but INVALID when merged over personal xs_max_loc = 250!
    let (cs_bad, os_bad, es_bad) = run_cfg(
        &[
            "config",
            "set",
            "--scope",
            "project",
            "--user-home",
            h_str,
            "--repo-root",
            r_str,
            "review.sizing.s_max_loc",
            "200",
        ],
        None,
        &[],
    );
    assert_ne!(
        cs_bad, 0,
        "project set s_max_loc=200 must reject conflict with personal xs_max_loc=250: {os_bad}\n{es_bad}"
    );
    assert!(!repo.join(".b3/config.toml").exists());

    // 2. If project config already has s_max_loc = 200 on disk, `config validate` MUST fail.
    write_lf(
        &repo.join(".b3/config.toml"),
        "[review.sizing]\ns_max_loc = 200\n",
    );
    let (cv_bad, ov_bad, ev_bad) = run_cfg(
        &[
            "config",
            "validate",
            "--user-home",
            h_str,
            "--repo-root",
            r_str,
        ],
        None,
        &[],
    );
    assert_ne!(
        cv_bad, 0,
        "config validate must reject merged personal/project sizing conflict: {ov_bad}\n{ev_bad}"
    );
    // Runtime `config show --json` must emit the same sizing warning.
    let (csh, osh, _) = run_cfg(
        &[
            "config",
            "show",
            "--json",
            "--user-home",
            h_str,
            "--repo-root",
            r_str,
        ],
        None,
        &[],
    );
    assert_eq!(csh, 0);
    let jsh = parse_json_output(&osh);
    assert!(
        jsh.get("warnings")
            .and_then(JsonValue::as_array)
            .is_some_and(|w| w
                .iter()
                .any(|x| x.as_str().unwrap_or("").contains("review.sizing"))),
        "runtime show must warn on merged sizing conflict: {osh}"
    );

    // 3. Valid override: project s_max_loc = 400 succeeds in set, validate, and get --sources.
    let (cs_ok, os_ok, es_ok) = run_cfg(
        &[
            "config",
            "set",
            "--scope",
            "project",
            "--user-home",
            h_str,
            "--repo-root",
            r_str,
            "review.sizing.s_max_loc",
            "400",
        ],
        None,
        &[],
    );
    assert_eq!(cs_ok, 0, "{os_ok}\n{es_ok}");
    let (cv_ok, ov_ok, ev_ok) = run_cfg(
        &[
            "config",
            "validate",
            "--user-home",
            h_str,
            "--repo-root",
            r_str,
        ],
        None,
        &[],
    );
    assert_eq!(cv_ok, 0, "{ov_ok}\n{ev_ok}");
    let (cg_ok, og_ok, eg_ok) = run_cfg(
        &[
            "config",
            "get",
            "--sources",
            "--user-home",
            h_str,
            "--repo-root",
            r_str,
            "review.sizing.s_max_loc",
        ],
        None,
        &[],
    );
    assert_eq!(cg_ok, 0, "{og_ok}\n{eg_ok}");
    assert!(
        og_ok.contains("400") && og_ok.contains("project"),
        "{og_ok}"
    );

    // 4. Setting personal xs_max_loc = 450 while active project has s_max_loc = 400 must fail!
    let (cp_bad, op_bad, ep_bad) = run_cfg(
        &[
            "config",
            "set",
            "--scope",
            "personal",
            "--user-home",
            h_str,
            "--repo-root",
            r_str,
            "review.sizing.xs_max_loc",
            "450",
        ],
        None,
        &[],
    );
    assert_ne!(
        cp_bad, 0,
        "personal set xs_max_loc=450 must reject conflict with project s_max_loc=400: {op_bad}\n{ep_bad}"
    );
}

#[test]
fn f6_personal_config_ignores_unrelated_project_warnings_but_blocks_new_conflicts() {
    let tmp = TempDirGuard::new("f6-personal-cfg-merge");
    let home = tmp.path.join("home");
    let repo = tmp.path.join("repo");
    fs::create_dir_all(home.join(".b3")).unwrap();
    fs::create_dir_all(repo.join(".b3")).unwrap();
    git_in(&repo, &["init", "-b", "main"]);
    let h_str = home.to_string_lossy().replace('\\', "/");
    let r_str = repo.to_string_lossy().replace('\\', "/");

    // Seed personal xs_max_loc = 100 and project s_max_loc = 200 (default s_max_loc = 300)
    // plus an ignored project [hooks] preference (which produces a pre-existing project warning).
    fs::write(
        home.join(".b3/config.toml"),
        "[review.sizing]\nxs_max_loc = 100\n",
    )
    .unwrap();
    fs::write(
        repo.join(".b3/config.toml"),
        "[review.sizing]\ns_max_loc = 200\n\n[hooks]\nblock_raw_writes = false\n",
    )
    .unwrap();

    // 1. Valid personal change (100 -> 120) must succeed even though project has ignored [hooks].
    let (c_ok, o_ok, e_ok) = run_cfg(
        &[
            "config",
            "set",
            "--scope",
            "personal",
            "--user-home",
            &h_str,
            "--repo-root",
            &r_str,
            "review.sizing.xs_max_loc",
            "120",
        ],
        None,
        &[],
    );
    assert_eq!(
        c_ok, 0,
        "valid personal config change must not be blocked by ignored project [hooks]: {o_ok}\n{e_ok}"
    );

    // 2. Conflicting personal change (xs_max_loc = 250 with project s_max_loc = 200 and default 300)
    //    must still be rejected as a newly introduced merged conflict.
    let (c_bad, o_bad, e_bad) = run_cfg(
        &[
            "config",
            "set",
            "--scope",
            "personal",
            "--user-home",
            &h_str,
            "--repo-root",
            &r_str,
            "review.sizing.xs_max_loc",
            "250",
        ],
        None,
        &[],
    );
    assert_ne!(
        c_bad, 0,
        "personal xs_max_loc=250 must conflict with project s_max_loc=200: {o_bad}\n{e_bad}"
    );
    let saved = fs::read_to_string(home.join(".b3/config.toml")).unwrap();
    assert!(
        saved.contains("xs_max_loc = 120"),
        "rejected change must leave personal config at 120, got: {saved}"
    );
}

#[test]
fn f6_semantic_sizing_conflict_fixture_200_to_600_vs_400() {
    let tmp = TempDirGuard::new("f6-semantic-sizing");
    let home = tmp.path.join("home");
    let repo = tmp.path.join("repo");
    fs::create_dir_all(home.join(".b3")).unwrap();
    fs::create_dir_all(repo.join(".b3")).unwrap();
    git_in(&repo, &["init", "-b", "main"]);
    let h_str = home.to_string_lossy().replace('\\', "/");
    let r_str = repo.to_string_lossy().replace('\\', "/");

    let personal_path = home.join(".b3/config.toml");
    let initial_personal = "[review.sizing]\ns_max_loc = 200\n";
    fs::write(&personal_path, initial_personal).unwrap();
    fs::write(
        repo.join(".b3/config.toml"),
        "[review.sizing]\nxs_max_loc = 250\nm_max_loc = 500\n\n[hooks]\nblock_raw_writes = false\n",
    )
    .unwrap();
    let initial_bytes = fs::read(&personal_path).unwrap();

    // 1. Changing personal s_max_loc 200 -> 600 introduces a NEW S/M conflict (600 >= 500)
    //    even though baseline already had an XS/S conflict (250 >= 200). Must be rejected
    //    and leave personal config byte-identical.
    let (c_bad, o_bad, e_bad) = run_cfg(
        &[
            "config",
            "set",
            "--scope",
            "personal",
            "--user-home",
            &h_str,
            "--repo-root",
            &r_str,
            "review.sizing.s_max_loc",
            "600",
        ],
        None,
        &[],
    );
    assert_ne!(
        c_bad, 0,
        "s_max_loc=600 must be rejected for introducing S/M conflict: {o_bad}\n{e_bad}"
    );
    assert_eq!(
        fs::read(&personal_path).unwrap(),
        initial_bytes,
        "rejected change must leave personal config byte-identical"
    );

    // 2. Changing personal s_max_loc 200 -> 400 resolves XS/S without introducing S/M
    //    (250 < 400 < 500) and must succeed even with ignored project [hooks].
    let (c_ok, o_ok, e_ok) = run_cfg(
        &[
            "config",
            "set",
            "--scope",
            "personal",
            "--user-home",
            &h_str,
            "--repo-root",
            &r_str,
            "review.sizing.s_max_loc",
            "400",
        ],
        None,
        &[],
    );
    assert_eq!(
        c_ok, 0,
        "s_max_loc=400 must succeed (250 < 400 < 500): {o_ok}\n{e_ok}"
    );
    assert!(fs::read_to_string(&personal_path)
        .unwrap()
        .contains("s_max_loc = 400"));
}

#[test]
fn r003_project_init_refuses_git_tracked_config() {
    let tmp = TempDirGuard::new("r003-init-cfg");
    let home = tmp.path.join("home");
    let repo = tmp.path.join("repo");
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&repo).unwrap();
    git_in(&repo, &["init", "-b", "main"]);
    git_in(&repo, &["config", "--local", "user.name", "B3 Tester"]);
    git_in(&repo, &["config", "--local", "user.email", "test@b3.local"]);
    let file = repo.join(".b3/config.toml");
    write_lf(&repo.join(".gitignore"), ".b3/config.toml\n");
    git_in(&repo, &["add", ".gitignore"]);
    git_in(&repo, &["commit", "-m", "init"]);

    let init = |force: bool, dry: bool| {
        let mut args = vec![
            "config",
            "init",
            "--scope",
            "project",
            "--user-home",
            home.to_str().unwrap(),
            "--repo-root",
            repo.to_str().unwrap(),
        ];
        if force {
            args.push("--force");
        }
        if dry {
            args.push("--dry-run");
        }
        run_cfg(&args, None, &[])
    };

    // Positive control: untracked/ignored project config initializes cleanly.
    let (code, out, err) = init(false, true);
    assert_eq!(code, 0, "untracked dry-run control: {out}\n{err}");
    assert!(!file.exists());
    let (code, out, err) = init(false, false);
    assert_eq!(code, 0, "untracked init control: {out}\n{err}");
    assert!(file.is_file());

    // Track .b3/config.toml with custom content and commit it.
    let tracked_body = "[review.sizing]\ns_max_loc = 333\n";
    write_lf(&file, tracked_body);
    git_in(&repo, &["add", "-f", ".b3/config.toml"]);
    git_in(&repo, &["commit", "-m", "tracked config"]);
    let ls_before = git_in(&repo, &["ls-files", "--stage", "--", ".b3/config.toml"]);
    let status_before = git_in(&repo, &["status", "--porcelain"]);

    // Existing tracked config must be refused across force/dry-run combinations.
    for (force, dry) in [(false, false), (true, false), (false, true), (true, true)] {
        let (code, out, err) = init(force, dry);
        assert_eq!(
            code, 1,
            "tracked init must exit 1 (force={force}, dry={dry}): {out}\n{err}"
        );
        assert!(
            format!("{out} {err}").contains("tracked in Git; project config must be Git-ignored"),
            "expected tracked error (force={force}, dry={dry}): {out}\n{err}"
        );
        assert_eq!(
            fs::read_to_string(&file).unwrap(),
            tracked_body,
            "tracked file modified (force={force}, dry={dry})"
        );
        assert_eq!(
            git_in(&repo, &["ls-files", "--stage", "--", ".b3/config.toml"]),
            ls_before,
            "git index changed (force={force}, dry={dry})"
        );
        assert_eq!(
            git_in(&repo, &["status", "--porcelain"]),
            status_before,
            "git status changed (force={force}, dry={dry})"
        );
    }

    // Deleted-from-worktree but still tracked config must also be refused without recreating it.
    fs::remove_file(&file).unwrap();
    let status_deleted = git_in(&repo, &["status", "--porcelain"]);
    for (force, dry) in [(false, false), (true, false), (false, true), (true, true)] {
        let (code, out, err) = init(force, dry);
        assert_eq!(
            code, 1,
            "deleted tracked init must exit 1 (force={force}, dry={dry}): {out}\n{err}"
        );
        assert!(
            format!("{out} {err}").contains("tracked in Git; project config must be Git-ignored"),
            "expected tracked error for deleted file (force={force}, dry={dry}): {out}\n{err}"
        );
        assert!(
            !file.exists(),
            "deleted tracked file recreated (force={force}, dry={dry})"
        );
        assert_eq!(
            git_in(&repo, &["ls-files", "--stage", "--", ".b3/config.toml"]),
            ls_before,
            "git index changed for deleted file (force={force}, dry={dry})"
        );
        assert_eq!(
            git_in(&repo, &["status", "--porcelain"]),
            status_deleted,
            "git status changed for deleted file (force={force}, dry={dry})"
        );
    }
}

#[test]
fn v291_b3_planner_aliases_to_planning_and_checks_materialized_pins() {
    let tmp = TempDirGuard::new("v291-planner-route");
    let home = tmp.path.join("home");
    let home_s = home.to_str().unwrap();
    let cfg_path = home.join(".b3/config.toml");
    write_lf(
        &cfg_path,
        "[models]\nrouting = \"fixed\"\n[models.tiers]\neconomy = \"econ-m\"\nbalanced = \"bal-m\"\nadvanced = \"adv-m\"\n[models.roles]\nplanning = [\"advanced\"]\n",
    );

    // 1. b3-planner resolves identically to planning across risk tiers
    for risk in ["LOW", "MEDIUM", "HIGH", "CRITICAL"] {
        let (cp, outp, errp) = run_cfg(
            &[
                "config",
                "get",
                "--route",
                "planning",
                "--risk",
                risk,
                "--host",
                "codex",
                "--json",
                "--user-home",
                home_s,
            ],
            Some(&tmp.path),
            &[],
        );
        let (ca, outa, erra) = run_cfg(
            &[
                "config",
                "get",
                "--route",
                "b3-planner",
                "--risk",
                risk,
                "--host",
                "codex",
                "--json",
                "--user-home",
                home_s,
            ],
            Some(&tmp.path),
            &[],
        );
        assert_eq!(cp, 0, "{outp}\n{errp}");
        assert_eq!(ca, 0, "b3-planner must alias to planning: {outa}\n{erra}");
        let dp = parse_json_output(&outp);
        let da = parse_json_output(&outa);
        assert_eq!(dp.get("requested_model"), da.get("requested_model"));
        assert_eq!(dp.get("selected_tier"), da.get("selected_tier"));
    }

    // 2. --inherit detects static model pin in materialized b3-planner.md on claude_code/cursor/antigravity
    for (host, rel) in [
        ("claude_code", ".claude/agents/b3-planner.md"),
        ("cursor", ".cursor/agents/b3-planner.md"),
        (
            "antigravity",
            ".gemini/config/plugins/b3-harness/agents/b3-planner.md",
        ),
    ] {
        write_lf(
            &home.join(rel),
            "---\nname: b3-planner\ndescription: Planner\nmodel: pinned-planner\nreadonly: true\n---\nBody\n",
        );
        let (c, out, err) = run_cfg(
            &[
                "config",
                "get",
                "--route",
                "b3-planner",
                "--host",
                host,
                "--inherit",
                "--json",
                "--user-home",
                home_s,
            ],
            Some(&tmp.path),
            &[("CLAUDE_CODE_EFFORT_LEVEL", "")],
        );
        assert_eq!(c, 0, "{host}: {out}\n{err}");
        let d = parse_json_output(&out);
        assert_eq!(
            d.get("actual_model").and_then(|v| v.as_str()),
            Some("UNKNOWN"),
            "{host}: {out}"
        );
        let cw = d
            .get("capability_warning")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        assert!(
            cw.contains("CAPABILITY_WARNING") && cw.contains("pinned-planner"),
            "{host}: expected pinned-planner warning, got: {cw}"
        );
    }

    // 3. resolve_host_agent_model resolves b3-planner.md using the planning role
    let loaded = b3::config::resolve_personal_config(Some(&home));
    assert_eq!(
        b3::adapters::common::resolve_host_agent_model(&loaded.config, "b3-planner.md", "cursor")
            .as_deref(),
        Some("adv-m")
    );
}

#[test]
fn v298_f01_config_write_lock_busy_dry_run_and_recovery() {
    let tmp = TempDirGuard::new("v298-config-lock");
    let home = tmp.path.join("home");
    let repo = tmp.path.join("repo");
    fs::create_dir_all(home.join(".b3")).unwrap();
    clone_seeded_git_repo(&repo);
    let h = home.to_str().unwrap();
    let r = repo.to_str().unwrap();
    let cfg = home.join(".b3/config.toml");
    let lock = home.join(".b3/.b3-config.write-lock");
    let raw = "# preserve me\r\n[models]\r\nrouting = \"adaptive\" # inline\r\n";
    fs::write(&cfg, raw).unwrap();
    // A deterministic held-lock challenge: no race or sleep is necessary.
    // Pre-fix CLI ignores this lock and reports a successful mutation.
    fs::write(&lock, "fixture-owner-not-this-process\n").unwrap();
    let get_bytes = || fs::read(&cfg).unwrap();
    let base = [
        "config",
        "set",
        "--scope",
        "personal",
        "--user-home",
        h,
        "--repo-root",
        r,
        "models.routing",
        "fixed",
    ];
    let mut dry = base.to_vec();
    dry.push("--dry-run");
    let (rc, out, err) = run_cfg(&dry, Some(&repo), &[]);
    assert_eq!(rc, 0, "{out}\n{err}");
    assert_eq!(get_bytes(), raw.as_bytes());
    assert_eq!(
        fs::read_to_string(&lock).unwrap(),
        "fixture-owner-not-this-process\n"
    );
    let (rc, out, err) = run_cfg(&base, Some(&repo), &[]);
    assert_ne!(rc, 0, "writer must reject held lock: {out}\n{err}");
    assert!(
        format!("{out}\n{err}").contains("config write lock held"),
        "{out}\n{err}"
    );
    assert_eq!(get_bytes(), raw.as_bytes());
    assert_eq!(
        fs::read_to_string(&lock).unwrap(),
        "fixture-owner-not-this-process\n"
    );
    let (rc, out, err) = run_cfg(
        &[
            "config",
            "init",
            "--scope",
            "personal",
            "--user-home",
            h,
            "--force",
        ],
        Some(&repo),
        &[],
    );
    assert_ne!(rc, 0, "forced init must reject held lock: {out}\n{err}");
    assert!(
        format!("{out}\n{err}").contains("config write lock held"),
        "{out}\n{err}"
    );
    assert_eq!(get_bytes(), raw.as_bytes());
    assert_eq!(
        fs::read_to_string(&lock).unwrap(),
        "fixture-owner-not-this-process\n"
    );
    // The fixture owns this lock and explicitly releases it; ordinary B3 writers
    // never remove another owner's lock, even if it looks old or abandoned.
    fs::remove_file(&lock).unwrap();
    let (rc, out, err) = run_cfg(&base, Some(&repo), &[]);
    assert_eq!(rc, 0, "{out}\n{err}");
    let text = fs::read_to_string(&cfg).unwrap();
    assert_eq!(
        text,
        "# preserve me\n[models]\nrouting = \"fixed\" # inline\n"
    );
    assert!(!lock.exists());
    assert!(!repo.join(".b3/.b3-config.write-lock").exists());
    assert!(
        !repo.join(".b3").exists(),
        "absent project validation layer must not leave a discovery marker"
    );
}

#[test]
fn v298_f01_regular_file_ancestor_blocks_only_optional_layer() {
    let tmp = TempDirGuard::new("v298-config-obstructed-layer");
    let mut success = Vec::new();
    for scope in ["personal", "project"] {
        let home = tmp.path.join(format!("{scope}-home"));
        let repo = tmp.path.join(format!("{scope}-repo"));
        fs::create_dir_all(&home).unwrap();
        clone_seeded_git_repo(&repo);
        let (target, obstruction, other_scope) = if scope == "personal" {
            (home.join(".b3/config.toml"), repo.join(".b3"), "project")
        } else {
            (repo.join(".b3/config.toml"), home.join(".b3"), "personal")
        };
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(&target, "[models]\nrouting = \"adaptive\"\n").unwrap();
        fs::write(&obstruction, "plain-file-obstruction\n").unwrap();
        let invoke = |target_scope: &str| {
            run_cfg(
                &[
                    "config",
                    "set",
                    "--scope",
                    target_scope,
                    "--user-home",
                    home.to_str().unwrap(),
                    "--repo-root",
                    repo.to_str().unwrap(),
                    "models.routing",
                    "fixed",
                ],
                Some(&repo),
                &[],
            )
        };
        let (rc, out, err) = invoke(scope);
        success.push((scope, rc, out, err, fs::read_to_string(&target).unwrap()));
        assert_eq!(
            fs::read_to_string(&obstruction).unwrap(),
            "plain-file-obstruction\n"
        );
        let (rc, out, err) = invoke(other_scope);
        assert_ne!(rc, 0, "obstructed target itself must reject: {out}\n{err}");
        assert_eq!(
            fs::read_to_string(&obstruction).unwrap(),
            "plain-file-obstruction\n"
        );
        assert!(!target
            .parent()
            .unwrap()
            .join(".b3-config.write-lock")
            .exists());
    }
    assert!(
        success
            .iter()
            .all(|(_, rc, _, _, contents)| *rc == 0 && contents.contains("fixed")),
        "{success:?}"
    );
}

#[test]
fn v298_f01_nested_absent_validation_directories_are_not_left_behind() {
    let tmp = TempDirGuard::new("v298-config-nested-lock");
    let home = tmp.path.join("home");
    let repo = tmp.path.join("repo");
    fs::create_dir_all(home.join(".b3")).unwrap();
    clone_seeded_git_repo(&repo);
    fs::create_dir_all(repo.join(".b3")).unwrap();
    let missing_repo = tmp.path.join("missing-repo/deep");
    let missing_home = tmp.path.join("missing-home/deep");
    let personal = home.join(".b3/config.toml");
    let project = repo.join(".b3/config.toml");

    for (scope, h, r, absent) in [
        (
            "personal",
            &home,
            &missing_repo,
            tmp.path.join("missing-repo"),
        ),
        (
            "project",
            &missing_home,
            &repo,
            tmp.path.join("missing-home"),
        ),
    ] {
        for (key, value, expected_rc) in [
            ("models.routing", "fixed", 0),
            ("review.sizing.xs_max_loc", "500", 1),
        ] {
            let target = if scope == "personal" {
                &personal
            } else {
                &project
            };
            let before = fs::read(target).ok();
            let (rc, out, err) = run_cfg(
                &[
                    "config",
                    "set",
                    "--scope",
                    scope,
                    "--user-home",
                    h.to_str().unwrap(),
                    "--repo-root",
                    r.to_str().unwrap(),
                    key,
                    value,
                ],
                Some(&repo),
                &[],
            );
            assert_eq!(rc, expected_rc, "{out}\n{err}");
            if expected_rc != 0 {
                assert_eq!(fs::read(target).ok(), before);
                assert!(format!("{out}\n{err}").contains("sizing"), "{out}\n{err}");
            }
            assert!(
                !absent.exists(),
                "validation-only tree leaked: {}",
                absent.display()
            );
        }
    }
    for target in [&personal, &project] {
        assert!(fs::read_to_string(target).unwrap().contains("fixed"));
        assert!(!target
            .parent()
            .unwrap()
            .join(".b3-config.write-lock")
            .exists());
    }
}

#[test]
fn v298_r02_concurrent_cli_waiter_survives_optional_directory_cleanup() {
    use std::sync::Barrier;
    use std::time::{Duration, Instant};

    let tmp = TempDirGuard::new("v298-r02-waiter");
    for scope in ["personal", "project"] {
        for preexisting in [false, true] {
            let root = tmp.path.join(format!("{scope}-{preexisting}"));
            let (home, repo, target, dep) = if scope == "personal" {
                let h = root.join("z-home");
                let r = root.join("a-repo/deep");
                (h.clone(), r.clone(), h.join(".b3"), r.join(".b3"))
            } else {
                let h = root.join("a-home/deep");
                let r = root.join("z-repo");
                (h.clone(), r.clone(), r.join(".b3"), h.join(".b3"))
            };
            if scope == "project" {
                clone_seeded_git_repo(&repo);
            }
            fs::create_dir_all(&target).unwrap();
            if preexisting {
                fs::create_dir_all(&dep).unwrap();
            }
            let config = target.join("config.toml");
            fs::write(
                &config,
                "[models]\nrouting = \"adaptive\"\n[planning]\nclarification_gate = true\n",
            )
            .unwrap();
            let held = target.join(".b3-config.write-lock");
            let dependency_lock = dep.join(".b3-config.write-lock");
            fs::write(&held, "fixture-held").unwrap();
            let invoke = |key: &str, value: &str| {
                run_cfg(
                    &[
                        "config",
                        "set",
                        "--scope",
                        scope,
                        "--user-home",
                        home.to_str().unwrap(),
                        "--repo-root",
                        repo.to_str().unwrap(),
                        key,
                        value,
                    ],
                    Some(&root),
                    &[],
                )
            };
            let started = Barrier::new(2);
            let (a, b) = std::thread::scope(|s| {
                let a = s.spawn(|| invoke("models.routing", "fixed"));
                // A has acquired the validation dependency and is blocked
                // by the fixture-held target lock. Observe the real lock,
                // not merely the passage of time.
                let deadline = Instant::now() + Duration::from_secs(3);
                while !dependency_lock.is_file() && Instant::now() < deadline {
                    std::thread::sleep(Duration::from_millis(10));
                }
                assert!(
                    dependency_lock.is_file(),
                    "creator did not prepare dependency"
                );
                let b = s.spawn(|| {
                    started.wait();
                    invoke("planning.clarification_gate", "false")
                });
                started.wait();
                // Give the CLI waiter an opportunity to observe the lock.
                // The private unit witness fixes the exact interleaving;
                // this is the actual process-level preservation control.
                std::thread::sleep(Duration::from_millis(200));
                fs::remove_file(&held).unwrap();
                (a.join().unwrap(), b.join().unwrap())
            });
            assert_eq!(a.0, 0, "{a:?}");
            assert_eq!(b.0, 0, "{b:?}");
            let content = fs::read_to_string(config).unwrap();
            assert!(content.contains("routing = \"fixed\""), "{content}");
            assert!(content.contains("clarification_gate = false"), "{content}");
            assert!(!held.exists() && !dependency_lock.exists());
            if preexisting {
                assert!(dep.is_dir());
            } else if dep.exists() {
                // If the waiter acquired the marker before creator cleanup,
                // only an empty, unowned directory can safely remain.
                assert_eq!(fs::read_dir(&dep).unwrap().count(), 0);
            }
        }
    }
}
#[test]
fn v298_f01_concurrent_cli_updates_and_cross_layer_validation() {
    use std::sync::Barrier;
    let tmp = TempDirGuard::new("v298-config-pairs");
    let home = tmp.path.join("home");
    let repo = tmp.path.join("repo");
    fs::create_dir_all(home.join(".b3")).unwrap();
    clone_seeded_git_repo(&repo);
    fs::create_dir_all(repo.join(".b3")).unwrap();
    let h = home.to_str().unwrap();
    let r = repo.to_str().unwrap();
    let personal = home.join(".b3/config.toml");
    let project = repo.join(".b3/config.toml");
    let seed = "# retained note\n[models]\nrouting = \"adaptive\" # inline\nmax_escalations = 2\n[planning]\nclarification_gate = true\n";
    let invoke = |scope: &str, key: &str, value: &str| {
        run_cfg(
            &[
                "config",
                "set",
                "--scope",
                scope,
                "--user-home",
                h,
                "--repo-root",
                r,
                key,
                value,
            ],
            Some(&repo),
            &[],
        )
    };
    // A barrier starts independent CLI processes together, and each result
    // is assessed; success cannot hide the loss of another successful update.
    let pair = |left: (&str, &str, &str), right: (&str, &str, &str)| {
        let start = Barrier::new(3);
        std::thread::scope(|s| {
            let a = s.spawn(|| {
                start.wait();
                invoke(left.0, left.1, left.2)
            });
            let b = s.spawn(|| {
                start.wait();
                invoke(right.0, right.1, right.2)
            });
            start.wait();
            (a.join().unwrap(), b.join().unwrap())
        })
    };
    for scope in ["personal", "project"] {
        let dest = if scope == "personal" {
            &personal
        } else {
            &project
        };
        for _ in 0..4 {
            fs::write(dest, seed).unwrap();
            let (a, b) = pair(
                (scope, "models.routing", "fixed"),
                (scope, "planning.clarification_gate", "false"),
            );
            assert_eq!(a.0, 0, "{a:?}");
            assert_eq!(b.0, 0, "{b:?}");
            let text = fs::read_to_string(dest).unwrap();
            assert!(text.contains("routing = \"fixed\" # inline"));
            assert!(text.contains("clarification_gate = false"));
            assert!(text.contains("# retained note"));
        }
        let (a, b) = pair(
            (scope, "models.max_escalations", "1"),
            (scope, "models.max_escalations", "0"),
        );
        assert_eq!(a.0, 0, "{a:?}");
        assert_eq!(b.0, 0, "{b:?}");
        let text = fs::read_to_string(dest).unwrap();
        assert!(
            text.contains("max_escalations = 1") ^ text.contains("max_escalations = 0"),
            "same key must have exactly one final serial value: {text}"
        );
    }
    // Different targets (personal/project) can each contribute successful
    // independent changes. No target's bytes may overwrite the other.
    fs::write(&personal, seed).unwrap();
    fs::write(&project, seed).unwrap();
    let (a, b) = pair(
        ("personal", "models.routing", "fixed"),
        ("project", "planning.clarification_gate", "false"),
    );
    assert_eq!(a.0, 0, "{a:?}");
    assert_eq!(b.0, 0, "{b:?}");
    assert!(fs::read_to_string(&personal)
        .unwrap()
        .contains("routing = \"fixed\""));
    assert!(fs::read_to_string(&project)
        .unwrap()
        .contains("clarification_gate = false"));

    // Both candidates separately validate against the old other layer,
    // but together violate xs_max_loc <= s_max_loc. Locking both directories
    // across semantic validation makes one success and one rejection inevitable.
    for _ in 0..3 {
        let old_personal = "[review.sizing]\nxs_max_loc = 50\n";
        let old_project = "[review.sizing]\ns_max_loc = 300\n";
        fs::write(&personal, old_personal).unwrap();
        fs::write(&project, old_project).unwrap();
        let (a, b) = pair(
            ("personal", "review.sizing.xs_max_loc", "250"),
            ("project", "review.sizing.s_max_loc", "200"),
        );
        assert_eq!((a.0 == 0) as u8 + (b.0 == 0) as u8, 1, "{a:?} {b:?}");
        if a.0 != 0 {
            assert_eq!(fs::read_to_string(&personal).unwrap(), old_personal);
        } else {
            assert_eq!(fs::read_to_string(&project).unwrap(), old_project);
        }
        let (rc, out, err) = run_cfg(
            &["config", "validate", "--user-home", h, "--repo-root", r],
            Some(&repo),
            &[],
        );
        assert_eq!(rc, 0, "{a:?}\n{b:?}\n{out}\n{err}");
    }
    assert!(!home.join(".b3/.b3-config.write-lock").exists());
    assert!(!repo.join(".b3/.b3-config.write-lock").exists());
}

#[test]
fn v298_f01_nonforce_init_and_set_share_transaction() {
    use std::sync::Barrier;
    let tmp = TempDirGuard::new("v298-config-init");
    let home = tmp.path.join("home");
    let repo = tmp.path.join("repo");
    fs::create_dir_all(&home).unwrap();
    clone_seeded_git_repo(&repo);
    let h = home.to_str().unwrap();
    let r = repo.to_str().unwrap();
    let cfg = home.join(".b3/config.toml");
    let start = Barrier::new(3);
    let (init, set) = std::thread::scope(|s| {
        let a = s.spawn(|| {
            start.wait();
            run_cfg(&["config", "init", "--user-home", h], Some(&repo), &[])
        });
        let b = s.spawn(|| {
            start.wait();
            run_cfg(
                &[
                    "config",
                    "set",
                    "--user-home",
                    h,
                    "--repo-root",
                    r,
                    "models.routing",
                    "fixed",
                ],
                Some(&repo),
                &[],
            )
        });
        start.wait();
        (a.join().unwrap(), b.join().unwrap())
    });
    assert_eq!(init.0, 0, "{init:?}");
    assert_eq!(set.0, 0, "{set:?}");
    let text = fs::read_to_string(&cfg).unwrap();
    assert!(text.contains("routing = \"fixed\""), "{text}");
    assert!(!home.join(".b3/.b3-config.write-lock").exists());
}

#[test]
fn v298_r02_empty_dependency_marker_preserves_verified_enclosing_config() {
    let tmp = TempDirGuard::new("v298-r02-empty-marker");
    let home = tmp.path.join("home");
    let repo = tmp.path.join("repo");
    let child = repo.join("child");
    let local = child.join(".b3");
    let local_config = local.join("config.toml");
    let parent_config = repo.join(".b3/config.toml");
    clone_seeded_git_repo(&repo);
    fs::create_dir_all(&child).unwrap();
    write_lf(
        &home.join(".b3/config.toml"),
        "[review]\nmax_iterations = 3\n",
    );
    write_lf(&parent_config, "[review]\nmax_iterations = 7\n");

    let show = |cwd: &Path,
                root: Option<&Path>,
                expected_path: &Path,
                expected_value: i64,
                expected_source: &str| {
        let mut args = vec![
            "config",
            "show",
            "--user-home",
            home.to_str().unwrap(),
            "--sources",
            "--json",
        ];
        if let Some(root) = root {
            args.extend(["--repo-root", root.to_str().unwrap()]);
        }
        let (rc, out, err) = run_cfg(&args, Some(cwd), &[]);
        assert_eq!(rc, 0, "{out}\n{err}");
        let json = parse_json_output(&out);
        assert_eq!(
            json.get("values")
                .and_then(|v| v.get("review.max_iterations"))
                .and_then(JsonValue::as_i64),
            Some(expected_value),
            "{out}"
        );
        assert_eq!(
            json.get("sources")
                .and_then(|v| v.get("review.max_iterations"))
                .and_then(JsonValue::as_str),
            Some(expected_source),
            "{out}"
        );
        let actual_path = Path::new(
            json.get("project_path")
                .and_then(JsonValue::as_str)
                .unwrap(),
        );
        let suffix = Path::new(".b3/config.toml");
        assert!(actual_path.ends_with(suffix), "{out}");
        assert!(expected_path.ends_with(suffix));
        // Compare the existing project roots, not the marker or config leaf:
        // the latter may be missing or a deliberately unsafe symlink.
        assert_eq!(
            fs::canonicalize(actual_path.parent().unwrap().parent().unwrap()).unwrap(),
            fs::canonicalize(expected_path.parent().unwrap().parent().unwrap()).unwrap(),
            "{out}"
        );
        json
    };
    show(&child, None, &parent_config, 7, "project");
    fs::create_dir(&local).unwrap();
    show(&child, None, &parent_config, 7, "project");
    // Empty validation-only metadata must not change the implicit write
    // target either; an explicit nested root remains authoritative.
    let (rc, out, err) = run_cfg(
        &[
            "config",
            "set",
            "--scope",
            "project",
            "--user-home",
            home.to_str().unwrap(),
            "review.max_iterations",
            "8",
        ],
        Some(&child),
        &[],
    );
    assert_eq!(rc, 0, "{out}\n{err}");
    show(&child, None, &parent_config, 8, "project");
    assert!(!local_config.exists());
    write_lf(&parent_config, "[review]\nmax_iterations = 7\n");
    show(&child, Some(&child), &local_config, 3, "personal");
    show(&child, Some(&repo), &parent_config, 7, "project");

    // Never reinterpret actual marker contents, including an active
    // transaction marker, as proof that the directory is merely empty.
    let lock = local.join(".b3-config.write-lock");
    fs::write(&lock, "fixture-owned").unwrap();
    show(&child, None, &local_config, 3, "personal");
    assert_eq!(fs::read_to_string(&lock).unwrap(), "fixture-owned");
    fs::remove_file(lock).unwrap();
    let marker = local.join("policy.toml");
    fs::write(&marker, "fixture-marker = true").unwrap();
    show(&child, None, &local_config, 3, "personal");
    fs::remove_file(marker).unwrap();

    write_lf(&local_config, "[review]\nmax_iterations = 9\n");
    show(&child, None, &local_config, 9, "project");
    write_lf(&local_config, "[review\n");
    let malformed = show(&child, None, &local_config, 3, "personal");
    assert!(format!("{malformed:?}").contains("invalid TOML"));
    write_lf(&local_config, "[review]\nmax_iterations = 9\n");
    git_in(&repo, &["add", "-f", "child/.b3/config.toml"]);
    let tracked = show(&child, None, &local_config, 3, "personal");
    assert!(format!("{tracked:?}").contains("tracked"));

    let unsafe_child = repo.join("unsafe-child");
    let decoy = tmp.path.join("empty-decoy");
    fs::create_dir_all(&decoy).unwrap();
    create_dir_link(&unsafe_child.join(".b3"), &decoy);
    show(
        &unsafe_child,
        None,
        &unsafe_child.join(".b3/config.toml"),
        3,
        "personal",
    );

    // This subsection requires genuinely non-Git ancestry even when
    // the containing test matrix deliberately places TMPDIR inside Git.
    let standalone_fixture = TempDirGuard::new_non_git("v298-r02-standalone");
    let standalone = standalone_fixture.path.join("standalone");
    fs::create_dir_all(standalone.join(".b3")).unwrap();
    assert!(b3::git::find_git_top_level_pure_fs(&standalone).is_none());
    show(
        &standalone,
        None,
        &standalone.join(".b3/config.toml"),
        3,
        "personal",
    );
    // A Git root's own empty marker remains the same root.
    let empty_root = tmp.path.join("empty-root");
    clone_seeded_git_repo(&empty_root);
    fs::create_dir(empty_root.join(".b3")).unwrap();
    show(
        &empty_root,
        None,
        &empty_root.join(".b3/config.toml"),
        3,
        "personal",
    );
    // An unverified enclosing .git marker does not override the local scope.
    let malformed_root = tmp.path.join("malformed-root");
    let malformed_child = malformed_root.join("child");
    fs::create_dir_all(malformed_root.join(".git")).unwrap();
    fs::create_dir_all(malformed_child.join(".b3")).unwrap();
    show(
        &malformed_child,
        None,
        &malformed_child.join(".b3/config.toml"),
        3,
        "personal",
    );
}
#[test]
fn v298_config_implicit_run_context_requires_verified_git_topology() {
    let tmp = TempDirGuard::new("v298-config-run-context");
    let home = tmp.path.join("home");
    fs::create_dir_all(&home).unwrap();
    let valid = tmp.path.join("valid");
    clone_seeded_git_repo(&valid);
    let nested = valid.join("nested");
    fs::create_dir_all(nested.join(".b3")).unwrap();
    let malformed = valid.join("malformed");
    fs::create_dir_all(malformed.join(".git")).unwrap();
    let deep = malformed.join("deep");
    fs::create_dir_all(&deep).unwrap();
    let h = home.to_str().unwrap();
    let args = [
        "config",
        "get",
        "--route",
        "b3-reviewer",
        "--run-id",
        "20261216-0800-test",
        "--namespace",
        "ship",
        "--user-home",
        h,
    ];
    let (rc, out, err) = run_cfg(&args, Some(&deep), &[]);
    assert_ne!(
        rc, 0,
        "malformed nearest marker must not fall through: {out}\n{err}"
    );
    assert!(format!("{out}\n{err}").contains("requires a Git repository or explicit --repo-root"));
    let (rc, out, err) = run_cfg(&args, Some(&nested), &[]);
    assert_eq!(
        rc, 0,
        "verified enclosing Git root must work despite local .b3: {out}\n{err}"
    );
    let mut explicit = args.to_vec();
    explicit.extend(["--repo-root", deep.to_str().unwrap()]);
    let (rc, out, err) = run_cfg(&explicit, Some(&deep), &[]);
    assert_eq!(
        rc, 0,
        "explicit non-Git fallback must be preserved: {out}\n{err}"
    );
    let mut inherit = args.to_vec();
    inherit.push("--inherit");
    let (rc, out, err) = run_cfg(&inherit, Some(&deep), &[]);
    assert_eq!(
        rc, 0,
        "explicit inherit bypass must be preserved: {out}\n{err}"
    );
    let (rc, out, err) = run_cfg(
        &["config", "get", "--route", "b3-reviewer", "--user-home", h],
        Some(&deep),
        &[],
    );
    assert_eq!(
        rc, 0,
        "ordinary non-run route must remain independent of topology: {out}\n{err}"
    );
}
