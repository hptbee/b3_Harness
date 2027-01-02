//! Cross-platform native integration tests for B3 global & product adapters,
//! `b3 sync`, smart `B3_HOME` auto-discovery, and `B3_CONFIG_PERSONAL` /
//! `B3_SKIP_CONFIG_INIT` lifecycle with zero PowerShell/Bash script dependencies.

mod common;

use std::fs;
use std::path::Path;
use std::process::Command;

use b3::adapters::common::{create_dir_link, to_forward_path};
use b3::fs::{remove_dir_tree_safely, sha256_bytes_hex};
use b3::json::{parse_json, JsonValue};
use common::{
    b3_bin, clone_seeded_git_repo, copy_dir_recursive, git_in, repo_root, run_b3, run_b3_env,
    sha256_file_hex as sha256_file, write_lf, TempDirGuard,
};

fn copy_b3_snapshot(dest: &Path, include_command_skills: bool) {
    let root = repo_root();
    copy_dir_recursive(&root.join("skills"), &dest.join("skills"));
    copy_dir_recursive(&root.join("commands"), &dest.join("commands"));
    copy_dir_recursive(&root.join("agents"), &dest.join("agents"));
    copy_dir_recursive(&root.join("rules"), &dest.join("rules"));
    copy_dir_recursive(&root.join("workflows"), &dest.join("workflows"));
    copy_dir_recursive(&root.join("config"), &dest.join("config"));
    fs::copy(root.join("AGENTS.md"), dest.join("AGENTS.md")).expect("copy AGENTS.md");

    let ad_dst = dest.join("adapters");
    fs::create_dir_all(&ad_dst).expect("create adapters dir");
    for f in [
        "product-agents.md",
        "product-claude.md",
        "product-cursor-readme.md",
    ] {
        let src_f = root.join("adapters").join(f);
        if src_f.is_file() {
            fs::copy(&src_f, ad_dst.join(f)).expect("copy adapter template");
        }
    }
    if include_command_skills {
        copy_dir_recursive(
            &root.join("adapters/command-skills"),
            &ad_dst.join("command-skills"),
        );
    }
}

fn count_skill_md(dir: &Path) -> usize {
    let mut files = Vec::new();
    b3::adapters::common::collect_skill_md_files(dir, &mut files).unwrap();
    files.len()
}

fn count_canonical_md(dir: &Path) -> usize {
    b3::adapters::common::get_canonical_markdown_names(dir).len()
}

fn add_custom_cursor_artifacts(cursor_home: &Path) {
    write_lf(
        &cursor_home.join("skills/my-custom-skill/SKILL.md"),
        "---\nname: my-custom-skill\ndescription: user custom\n---\n# user\n",
    );
    write_lf(&cursor_home.join("commands/my-cmd.md"), "# user cmd\n");
    write_lf(&cursor_home.join("agents/my-agent.md"), "# user agent\n");
}

fn manifest_bad_variants(
    clean: &str,
    entry_prefix: &str,
    link_prefix: &str,
    valid_sha: &str,
) -> Vec<(&'static str, String)> {
    let replace_line = |prefix: &str, new_val: &str| -> String {
        clean
            .lines()
            .map(|ln| {
                if ln.starts_with(prefix) {
                    format!("{prefix}{new_val}")
                } else {
                    ln.to_string()
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
            + "\n"
    };
    let replace_schema = clean
        .lines()
        .map(|ln| {
            if ln.starts_with("schema=") {
                "schema="
            } else {
                ln
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";

    vec![
        ("empty-hash", replace_line(entry_prefix, "")),
        ("non-hex-hash", replace_line(entry_prefix, "not-a-sha256")),
        ("empty-target", replace_line(link_prefix, "")),
        ("rel-target", replace_line(link_prefix, "relative/path")),
        ("trav-target", replace_line(link_prefix, "C:/ok/../escape")),
        ("pipe-target", replace_line(link_prefix, "C:/ok|extra")),
        (
            "dup-entry",
            format!(
                "{}\n{}{valid_sha}\n",
                clean.trim_end_matches('\n'),
                entry_prefix
            ),
        ),
        ("empty-schema", replace_schema),
        (
            "dup-header",
            format!("{}\nb3_home=C:/other\n", clean.trim_end_matches('\n')),
        ),
    ]
}

#[test]
fn cursor_global_lifecycle_links_guards_and_manifest_hardening() {
    let root = repo_root();
    let root_str = root.to_str().unwrap();
    let expected_skills = count_skill_md(&root.join("skills"));
    let expected_cmds = count_canonical_md(&root.join("commands"));
    let tmp = TempDirGuard::new("cur-glob");

    // 1. Dry-run zero mutation
    let uh1 = tmp.path.join("u1");
    let ch1 = uh1.join(".cursor");
    let (c_dr, out_dr, _) = run_b3_env(
        &[
            "install",
            "cursor",
            "install",
            "--b3-home",
            root_str,
            "--cursor-home",
            ch1.to_str().unwrap(),
            "--user-home",
            uh1.to_str().unwrap(),
            "--dry-run",
        ],
        None,
        &[],
        &[],
    );
    assert_eq!(c_dr, 0);
    assert!(out_dr.contains("DRY_RUN_OK:"), "out={out_dr}");
    assert!(!ch1.exists());

    // 2. Fresh install + verify + model-neutrality + <=1200B user rules + idempotency
    let uh2 = tmp.path.join("u2");
    let ch2 = uh2.join(".cursor");
    let (c_in2, out_in2, err_in2) = run_b3_env(
        &[
            "install",
            "cursor",
            "install",
            "--b3-home",
            root_str,
            "--cursor-home",
            ch2.to_str().unwrap(),
            "--user-home",
            uh2.to_str().unwrap(),
        ],
        None,
        &[],
        &[],
    );
    assert_eq!(c_in2, 0, "fresh install: {out_in2}\n{err_in2}");
    let (c_ver2, out_ver2, _) = run_b3_env(
        &[
            "install",
            "cursor",
            "verify",
            "--b3-home",
            root_str,
            "--cursor-home",
            ch2.to_str().unwrap(),
            "--user-home",
            uh2.to_str().unwrap(),
        ],
        None,
        &[],
        &[],
    );
    assert_eq!(c_ver2, 0, "fresh verify: {out_ver2}");
    assert!(out_ver2.contains("VERIFY_OK:"));
    assert!(out_ver2.contains("UNKNOWN / INCOMPLETE"));

    assert_eq!(
        fs::read_dir(ch2.join("skills")).unwrap().count(),
        expected_skills
    );
    assert!(ch2.join("skills/context-engineering/SKILL.md").is_file());
    assert!(!ch2.join("skills/ef-core").exists());
    assert!(!ch2.join("skills/b3-ship").exists());
    assert!(!ch2.join("skills/b3-plan").exists());
    assert!(!ch2.join("skills/b3-research-ship").exists());
    let cmd_count = fs::read_dir(ch2.join("commands"))
        .unwrap()
        .filter(|e| {
            e.as_ref()
                .is_ok_and(|d| d.file_name().to_string_lossy().starts_with("b3-"))
        })
        .count();
    assert_eq!(cmd_count, expected_cmds);
    assert!(ch2.join("commands/b3-research-ship.md").is_file());
    for new_cmd in ["b3-research", "b3-audit", "b3-refactor"] {
        assert!(
            ch2.join("commands").join(format!("{new_cmd}.md")).is_file(),
            "missing Cursor global command {new_cmd}"
        );
        assert!(
            !ch2.join("skills").join(new_cmd).exists(),
            "Cursor global must not duplicate command-skill {new_cmd} under skills/"
        );
    }

    let ag_files: Vec<_> = fs::read_dir(ch2.join("agents"))
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().starts_with("b3-"))
        .collect();
    assert_eq!(ag_files.len(), 6);
    let rev_txt = fs::read_to_string(ch2.join("agents/b3-reviewer.md")).unwrap();
    assert!(rev_txt.lines().any(|l| l.trim() == "model: inherit"));
    assert!(
        !rev_txt.contains("claude-") && !rev_txt.contains("gpt-") && !rev_txt.contains("gemini-")
    );
    let rules_bytes = fs::read(ch2.join("b3-user-rules.txt")).unwrap();
    assert!(rules_bytes.len() <= 1200, "rules len={}", rules_bytes.len());

    // Idempotent repeat preserves custom artifacts
    add_custom_cursor_artifacts(&ch2);
    assert_eq!(
        run_b3_env(
            &[
                "install",
                "cursor",
                "install",
                "--b3-home",
                root_str,
                "--cursor-home",
                ch2.to_str().unwrap(),
                "--user-home",
                uh2.to_str().unwrap(),
            ],
            None,
            &[],
            &[],
        )
        .0,
        0
    );
    assert!(fs::read_to_string(ch2.join("commands/my-cmd.md"))
        .unwrap()
        .contains("user cmd"));
    assert!(ch2.join("skills/my-custom-skill/SKILL.md").is_file());
    assert!(ch2.join("agents/my-agent.md").is_file());

    // 3. Broken link & tampered command detection + update repair
    let wrong_target = tmp.path.join("wrong-skill-dir");
    fs::create_dir_all(&wrong_target).unwrap();
    b3::adapters::common::remove_link_only(&ch2.join("skills/debugging")).unwrap();
    create_dir_link(&ch2.join("skills/debugging"), &wrong_target).unwrap();
    let dbg_cmd = ch2.join("commands/b3-debug.md");
    let orig_dbg = fs::read_to_string(&dbg_cmd).unwrap();
    write_lf(&dbg_cmd, &format!("{orig_dbg}\n<!-- tampered -->\n"));

    let (c_bad, out_bad, _) = run_b3_env(
        &[
            "install",
            "cursor",
            "verify",
            "--b3-home",
            root_str,
            "--cursor-home",
            ch2.to_str().unwrap(),
            "--user-home",
            uh2.to_str().unwrap(),
        ],
        None,
        &[],
        &[],
    );
    assert_eq!(c_bad, 1);
    assert!(out_bad.contains("VERIFY_FAIL:"));

    assert_eq!(
        run_b3_env(
            &[
                "install",
                "cursor",
                "update",
                "--b3-home",
                root_str,
                "--cursor-home",
                ch2.to_str().unwrap(),
                "--user-home",
                uh2.to_str().unwrap(),
            ],
            None,
            &[],
            &[],
        )
        .0,
        1,
        "update without --force must refuse retargeted skill link and modified managed command"
    );
    assert!(fs::read_to_string(&dbg_cmd).unwrap().contains("tampered"));
    assert_eq!(
        run_b3_env(
            &[
                "install",
                "cursor",
                "update",
                "--b3-home",
                root_str,
                "--cursor-home",
                ch2.to_str().unwrap(),
                "--user-home",
                uh2.to_str().unwrap(),
                "--force",
            ],
            None,
            &[],
            &[],
        )
        .0,
        0
    );
    assert_eq!(
        run_b3_env(
            &[
                "install",
                "cursor",
                "verify",
                "--b3-home",
                root_str,
                "--cursor-home",
                ch2.to_str().unwrap(),
                "--user-home",
                uh2.to_str().unwrap(),
            ],
            None,
            &[],
            &[],
        )
        .0,
        0
    );

    // 4. Update + obsolete skill pruning + custom preservation using snapshot B3_HOME
    let b3_copy = tmp.path.join("b3-copy");
    copy_b3_snapshot(&b3_copy, false);
    let uh4 = tmp.path.join("u4");
    let ch4 = uh4.join(".cursor");
    assert_eq!(
        run_b3_env(
            &[
                "install",
                "cursor",
                "install",
                "--b3-home",
                b3_copy.to_str().unwrap(),
                "--cursor-home",
                ch4.to_str().unwrap(),
                "--user-home",
                uh4.to_str().unwrap(),
            ],
            None,
            &[],
            &[],
        )
        .0,
        0
    );
    add_custom_cursor_artifacts(&ch4);
    write_lf(
        &b3_copy.join("skills/engineering/demo-extra/SKILL.md"),
        "---\nname: demo-extra\ndescription: extra skill\n---\n# demo\n",
    );
    let plan_src = b3_copy.join("commands/b3-plan.md");
    let plan_orig = fs::read_to_string(&plan_src).unwrap();
    write_lf(&plan_src, &format!("{plan_orig}\n<!-- updated line -->\n"));
    remove_dir_tree_safely(&b3_copy.join("skills/engineering/refactoring")).unwrap();

    assert_eq!(
        run_b3_env(
            &[
                "install",
                "cursor",
                "update",
                "--b3-home",
                b3_copy.to_str().unwrap(),
                "--cursor-home",
                ch4.to_str().unwrap(),
                "--user-home",
                uh4.to_str().unwrap(),
            ],
            None,
            &[],
            &[],
        )
        .0,
        0
    );
    assert_eq!(
        run_b3_env(
            &[
                "install",
                "cursor",
                "verify",
                "--b3-home",
                b3_copy.to_str().unwrap(),
                "--cursor-home",
                ch4.to_str().unwrap(),
                "--user-home",
                uh4.to_str().unwrap(),
            ],
            None,
            &[],
            &[],
        )
        .0,
        0
    );
    assert!(ch4.join("skills/demo-extra/SKILL.md").is_file());
    assert!(!ch4.join("skills/refactoring").exists());
    assert!(fs::read_to_string(ch4.join("commands/b3-plan.md"))
        .unwrap()
        .contains("updated line"));
    assert!(ch4.join("skills/my-custom-skill/SKILL.md").is_file());

    // 5. Unmanaged conflict protection & non-skill dir refusal
    let uh5 = tmp.path.join("u5");
    let ch5 = uh5.join(".cursor");
    write_lf(
        &ch5.join("commands/b3-ship.md"),
        "# user custom ship override\n",
    );
    write_lf(&ch5.join("commands/keep-me.md"), "# keep\n");
    write_lf(
        &ch5.join("agents/b3-reviewer.md"),
        "# user custom reviewer\n",
    );
    write_lf(
        &ch5.join("skills/code-review/SKILL.md"),
        "---\nname: code-review\ndescription: local copy\n---\n",
    );

    let (c_ref5, _, _) = run_b3_env(
        &[
            "install",
            "cursor",
            "install",
            "--b3-home",
            root_str,
            "--cursor-home",
            ch5.to_str().unwrap(),
            "--user-home",
            uh5.to_str().unwrap(),
        ],
        None,
        &[],
        &[],
    );
    assert_eq!(c_ref5, 1);
    assert!(fs::read_to_string(ch5.join("commands/b3-ship.md"))
        .unwrap()
        .contains("user custom ship override"));
    assert!(ch5.join("commands/keep-me.md").is_file());

    // Non-skill dir under skills/ must be rejected even with --force
    let uh_ns = tmp.path.join("u-nonskill");
    let ch_ns = uh_ns.join(".cursor");
    write_lf(
        &ch_ns.join("skills/debugging/not-a-skill.txt"),
        "not a skill\n",
    );
    let (c_ns, out_ns, err_ns) = run_b3_env(
        &[
            "install",
            "cursor",
            "install",
            "--b3-home",
            root_str,
            "--cursor-home",
            ch_ns.to_str().unwrap(),
            "--user-home",
            uh_ns.to_str().unwrap(),
            "--force",
        ],
        None,
        &[],
        &[],
    );
    assert_eq!(c_ns, 1);
    let combined_ns = format!("{out_ns}\n{err_ns}");
    assert!(combined_ns.contains("non-skill"), "out={combined_ns}");

    // 6. Paths containing spaces & '&' special chars
    let uh_sp = tmp.path.join("u15 amp & space dir");
    let ch_sp = uh_sp.join(".cursor");
    assert_eq!(
        run_b3_env(
            &[
                "install",
                "cursor",
                "install",
                "--b3-home",
                root_str,
                "--cursor-home",
                ch_sp.to_str().unwrap(),
                "--user-home",
                uh_sp.to_str().unwrap(),
            ],
            None,
            &[],
            &[],
        )
        .0,
        0
    );
    assert_eq!(
        run_b3_env(
            &[
                "install",
                "cursor",
                "verify",
                "--b3-home",
                root_str,
                "--cursor-home",
                ch_sp.to_str().unwrap(),
                "--user-home",
                uh_sp.to_str().unwrap(),
            ],
            None,
            &[],
            &[],
        )
        .0,
        0
    );
    assert_eq!(
        run_b3_env(
            &[
                "install",
                "cursor",
                "uninstall",
                "--cursor-home",
                ch_sp.to_str().unwrap(),
                "--user-home",
                uh_sp.to_str().unwrap(),
            ],
            None,
            &[],
            &[],
        )
        .0,
        0
    );
    assert!(!ch_sp.join("skills/debugging").exists());
    assert!(!ch_sp.join(".b3-global-manifest").exists());

    // 7. Coexistence warning + uninstall keeping custom & ~/.agents/skills
    let uh8 = tmp.path.join("u8");
    let ch8 = uh8.join(".cursor");
    assert_eq!(
        run_b3_env(
            &[
                "install",
                "cursor",
                "install",
                "--b3-home",
                root_str,
                "--cursor-home",
                ch8.to_str().unwrap(),
                "--user-home",
                uh8.to_str().unwrap(),
            ],
            None,
            &[],
            &[],
        )
        .0,
        0
    );
    write_lf(
        &uh8.join(".agents/skills/code-review/SKILL.md"),
        "---\nname: code-review\ndescription: codex copy\n---\n",
    );
    let (c_coex, out_coex, _) = run_b3_env(
        &[
            "install",
            "cursor",
            "verify",
            "--b3-home",
            root_str,
            "--cursor-home",
            ch8.to_str().unwrap(),
            "--user-home",
            uh8.to_str().unwrap(),
        ],
        None,
        &[],
        &[],
    );
    assert_eq!(c_coex, 0);
    assert!(out_coex.contains("COEXISTENCE_WARNING:"));
    add_custom_cursor_artifacts(&ch8);
    assert_eq!(
        run_b3_env(
            &[
                "install",
                "cursor",
                "uninstall",
                "--cursor-home",
                ch8.to_str().unwrap(),
                "--user-home",
                uh8.to_str().unwrap(),
            ],
            None,
            &[],
            &[],
        )
        .0,
        0
    );
    assert!(ch8.join("skills/my-custom-skill/SKILL.md").is_file());
    assert!(ch8.join("commands/my-cmd.md").is_file());
    assert!(ch8.join("agents/my-agent.md").is_file());
    assert!(uh8.join(".agents/skills/code-review/SKILL.md").is_file());

    // 8. Symlink/junction destination & subdir parent rejection
    let uh11 = tmp.path.join("u11");
    let live_target = uh11.join("live-cu-target");
    let live_link = uh11.join("live-cu-link");
    fs::create_dir_all(&live_target).unwrap();
    create_dir_link(&live_link, &live_target).unwrap();
    for act in ["install", "verify", "uninstall"] {
        let mut args = vec![
            "install",
            "cursor",
            act,
            "--b3-home",
            root_str,
            "--cursor-home",
            live_link.to_str().unwrap(),
            "--user-home",
            uh11.to_str().unwrap(),
        ];
        if act == "install" {
            args.push("--force");
        }
        assert_eq!(
            run_b3_env(&args, None, &[], &[]).0,
            1,
            "link cursor_home {act}"
        );
    }
    assert_eq!(fs::read_dir(&live_target).unwrap().count(), 0);

    let sub_cu = uh11.join("sub-cu");
    let ext_cmd = uh11.join("ext-cmd");
    fs::create_dir_all(&sub_cu).unwrap();
    fs::create_dir_all(&ext_cmd).unwrap();
    create_dir_link(&sub_cu.join("commands"), &ext_cmd).unwrap();
    assert_eq!(
        run_b3_env(
            &[
                "install",
                "cursor",
                "install",
                "--b3-home",
                root_str,
                "--cursor-home",
                sub_cu.to_str().unwrap(),
                "--user-home",
                uh11.to_str().unwrap(),
                "--force",
            ],
            None,
            &[],
            &[],
        )
        .0,
        1
    );
    assert!(!ext_cmd.join("b3-ship.md").exists());

    // 9. F4 modified managed file protection on uninstall
    let uh12 = tmp.path.join("u12");
    let ch12 = uh12.join(".cursor");
    let dbg_tgt = uh12.join("custom-dbg");
    fs::create_dir_all(&dbg_tgt).unwrap();
    assert_eq!(
        run_b3_env(
            &[
                "install",
                "cursor",
                "install",
                "--b3-home",
                root_str,
                "--cursor-home",
                ch12.to_str().unwrap(),
                "--user-home",
                uh12.to_str().unwrap(),
            ],
            None,
            &[],
            &[],
        )
        .0,
        0
    );
    let plan12 = ch12.join("commands/b3-plan.md");
    write_lf(
        &plan12,
        &format!(
            "{}\n<!-- user edit -->\n",
            fs::read_to_string(&plan12).unwrap()
        ),
    );
    b3::adapters::common::remove_link_only(&ch12.join("skills/debugging")).unwrap();
    create_dir_link(&ch12.join("skills/debugging"), &dbg_tgt).unwrap();

    let (c_uc, out_uc, _) = run_b3_env(
        &[
            "install",
            "cursor",
            "uninstall",
            "--cursor-home",
            ch12.to_str().unwrap(),
            "--user-home",
            uh12.to_str().unwrap(),
        ],
        None,
        &[],
        &[],
    );
    assert_eq!(c_uc, 1);
    assert!(out_uc.contains("UNINSTALL_CONFLICT:"));
    assert!(fs::read_to_string(&plan12).unwrap().contains("user edit"));
    assert!(ch12.join(".b3-global-manifest").is_file());

    assert_eq!(
        run_b3_env(
            &[
                "install",
                "cursor",
                "uninstall",
                "--cursor-home",
                ch12.to_str().unwrap(),
                "--user-home",
                uh12.to_str().unwrap(),
                "--force",
            ],
            None,
            &[],
            &[],
        )
        .0,
        0
    );
    assert!(!plan12.exists() && !ch12.join(".b3-global-manifest").exists());
    assert!(dbg_tgt.is_dir());

    // 10. Manifest corruption, path traversal refusal, & R025 9-variant malformed manifest parser tests
    let uh13 = tmp.path.join("u13");
    let ch13 = uh13.join(".cursor");
    assert_eq!(
        run_b3_env(
            &[
                "install",
                "cursor",
                "install",
                "--b3-home",
                root_str,
                "--cursor-home",
                ch13.to_str().unwrap(),
                "--user-home",
                uh13.to_str().unwrap(),
            ],
            None,
            &[],
            &[],
        )
        .0,
        0
    );
    let m13 = ch13.join(".b3-global-manifest");
    let clean_m13 = fs::read_to_string(&m13).unwrap();

    let decoy_file = uh13.join("outside-decoy.txt");
    let decoy_dir = uh13.join("outside-dir");
    write_lf(&decoy_file, "keep outside decoy\n");
    fs::create_dir_all(&decoy_dir).unwrap();
    let decoy_sha = sha256_file(&decoy_file);
    let trav_manifest = format!(
        "{}\ncommand|../../outside-decoy.txt|{decoy_sha}\nskill|../outside-dir|{}\nfile|C:/outside.txt|{decoy_sha}\nagent|..\\outside.md|{decoy_sha}\n",
        clean_m13.trim_end(),
        to_forward_path(&decoy_dir),
    );
    write_lf(&m13, &trav_manifest);
    for act in ["install", "update", "verify", "uninstall"] {
        assert_ne!(
            run_b3_env(
                &[
                    "install",
                    "cursor",
                    act,
                    "--b3-home",
                    root_str,
                    "--cursor-home",
                    ch13.to_str().unwrap(),
                    "--user-home",
                    uh13.to_str().unwrap(),
                ],
                None,
                &[],
                &[],
            )
            .0,
            0,
            "traversal manifest must block {act}"
        );
    }
    assert!(
        decoy_file.is_file() && decoy_dir.is_dir() && ch13.join("commands/b3-plan.md").is_file()
    );

    // R025 9-variant malformed manifest tests + general corrupt manifest
    let mut bad_cases: Vec<(&str, String)> = manifest_bad_variants(
        &clean_m13,
        "command|b3-plan.md|",
        "skill|debugging|",
        &"a".repeat(64),
    );
    bad_cases.push((
        "corrupt-line",
        "schema=corrupt\nbad_line_without_equals\n".to_string(),
    ));
    for (vname, body) in bad_cases {
        write_lf(&m13, &body);
        for act in ["install", "update", "verify", "uninstall"] {
            let (c_bad, out_bad, err_bad) = run_b3_env(
                &[
                    "install",
                    "cursor",
                    act,
                    "--b3-home",
                    root_str,
                    "--cursor-home",
                    ch13.to_str().unwrap(),
                    "--user-home",
                    uh13.to_str().unwrap(),
                ],
                None,
                &[],
                &[],
            );
            assert_ne!(c_bad, 0, "R025 {vname} must block {act}");
            let comb_bad = format!("{out_bad}\n{err_bad}");
            assert!(
                comb_bad.contains("do not delete the manifest")
                    && !comb_bad.contains("remove the corrupt manifest"),
                "R025 {vname} {act} must emit safe manifest hint: {comb_bad}"
            );
        }
        assert!(
            ch13.join("commands/b3-plan.md").is_file(),
            "R025 {vname} deleted managed file"
        );
    }
}

#[test]
fn antigravity_plugin_and_unified_global_lifecycle() {
    let root = repo_root();
    let root_str = root.to_str().unwrap();
    let core_skills = count_skill_md(&root.join("skills"));
    let cmd_skills = count_skill_md(&root.join("adapters/command-skills"));
    let total_skills = core_skills + cmd_skills;
    let tmp = TempDirGuard::new("ag-glob");

    // 1. Dry-run zero mutation
    let uh1 = tmp.path.join("u1");
    let pr1 = uh1.join(".gemini/config/plugins/b3-harness");
    let (c_dr, out_dr, _) = run_b3_env(
        &[
            "install",
            "antigravity",
            "install",
            "--b3-home",
            root_str,
            "--plugin-root",
            pr1.to_str().unwrap(),
            "--user-home",
            uh1.to_str().unwrap(),
            "--dry-run",
        ],
        None,
        &[],
        &[],
    );
    assert_eq!(c_dr, 0);
    assert!(out_dr.contains("DRY_RUN_OK:"));
    assert!(!pr1.exists());

    // 2. Fresh install + 6-surface verify + strict 5-key plugin.json + <24KB frontmatter-stripped rules + subagent tools
    let uh2 = tmp.path.join("u2");
    let pr2 = uh2.join(".gemini/config/plugins/b3-harness");
    assert_eq!(
        run_b3_env(
            &[
                "install",
                "antigravity",
                "install",
                "--b3-home",
                root_str,
                "--plugin-root",
                pr2.to_str().unwrap(),
                "--user-home",
                uh2.to_str().unwrap(),
            ],
            None,
            &[],
            &[],
        )
        .0,
        0
    );
    let (c_v2, out_v2, _) = run_b3_env(
        &[
            "install",
            "antigravity",
            "verify",
            "--b3-home",
            root_str,
            "--plugin-root",
            pr2.to_str().unwrap(),
            "--user-home",
            uh2.to_str().unwrap(),
        ],
        None,
        &[],
        &[],
    );
    assert_eq!(c_v2, 0, "verify: {out_v2}");
    for surf in [
        "check.plugin=OK",
        "check.rules=OK",
        "check.skills=OK",
        "check.commands=OK",
        "check.agents=OK",
        "check.skills_json=OK",
    ] {
        assert!(out_v2.contains(surf), "missing {surf} in {out_v2}");
    }
    assert!(out_v2.contains("UNKNOWN / INCOMPLETE"));
    assert_eq!(
        fs::read_dir(pr2.join("skills")).unwrap().count(),
        total_skills
    );
    assert!(pr2.join("skills/context-engineering/SKILL.md").is_file());
    assert!(!pr2.join("skills/ef-core").exists());
    for new_cmd in ["b3-research", "b3-audit", "b3-refactor"] {
        assert!(
            pr2.join("skills").join(new_cmd).join("SKILL.md").is_file(),
            "missing Antigravity plugin skill {new_cmd}"
        );
    }

    // Strict 5-key plugin.json
    let pj_val = parse_json(&fs::read_to_string(pr2.join("plugin.json")).unwrap()).unwrap();
    let JsonValue::Object(pj_props) = &pj_val else {
        panic!("plugin.json must be object");
    };
    assert_eq!(pj_props.len(), 5);
    assert_eq!(
        pj_val.get("name").and_then(JsonValue::as_str),
        Some("b3-harness")
    );
    assert_eq!(
        pj_val.get("displayName").and_then(JsonValue::as_str),
        Some("B3 Harness")
    );
    assert_eq!(
        pj_val.get("version").and_then(JsonValue::as_str),
        Some(env!("CARGO_PKG_VERSION"))
    );
    assert_eq!(
        pj_val
            .get("suggestedPrompts")
            .and_then(JsonValue::as_array)
            .unwrap()
            .len(),
        3
    );

    // <24KB frontmatter-stripped rules/AGENTS.md
    let rules_bytes = fs::read(pr2.join("rules/AGENTS.md")).unwrap();
    assert!(
        rules_bytes.len() < 24_000,
        "rules_bytes={}",
        rules_bytes.len()
    );
    let rules_txt = String::from_utf8(rules_bytes).unwrap();
    assert!(!rules_txt.trim_start().starts_with("---"));
    assert!(rules_txt.contains("Project-level AGENTS.md"));
    assert!(rules_txt.contains("install-product is optional"));
    for slash in ["/b3-research", "/b3-audit", "/b3-refactor"] {
        assert!(
            rules_txt.contains(slash),
            "Antigravity rules/AGENTS.md missing {slash}"
        );
    }

    // Subagent tools: mapping (readonly=true -> [read_file]; b3-fixer readonly=false -> full tools)
    let rev_ag = fs::read_to_string(pr2.join("agents/b3-reviewer.md")).unwrap();
    assert!(rev_ag.contains("subagent: true") && rev_ag.contains("mainAgent: false"));
    assert!(rev_ag.contains("tools: [read_file]"));
    assert!(!rev_ag.lines().any(|l| l.starts_with("model:")));
    let fix_ag = fs::read_to_string(pr2.join("agents/b3-fixer.md")).unwrap();
    assert!(fix_ag.contains("tools: [read_file, edit_file, write_file, run_command, manage_task]"));

    // 3. P1 modified managed file -> UPDATE_CONFLICT pre-write abort; untracked custom skill survival
    let uh_p1 = tmp.path.join("u-p1");
    let pr_p1 = uh_p1.join(".gemini/config/plugins/b3-harness");
    assert_eq!(
        run_b3_env(
            &[
                "install",
                "antigravity",
                "install",
                "--b3-home",
                root_str,
                "--plugin-root",
                pr_p1.to_str().unwrap(),
                "--user-home",
                uh_p1.to_str().unwrap(),
            ],
            None,
            &[],
            &[],
        )
        .0,
        0
    );
    let ext_skill = uh_p1.join("external-user-skill");
    write_lf(
        &ext_skill.join("SKILL.md"),
        "---\nname: user-custom\ndescription: user\n---\n",
    );
    create_dir_link(&pr_p1.join("skills/user-custom"), &ext_skill).unwrap();
    write_lf(
        &pr_p1.join("agents/user-generated.md"),
        "<!-- Generated from /other/agents/user-generated.md -->\n",
    );

    let pj_sha0 = sha256_file(&pr_p1.join("plugin.json"));
    let man_sha0 = sha256_file(&pr_p1.join(".b3-plugin-manifest"));
    let ag_p1 = pr_p1.join("agents/b3-reviewer.md");
    write_lf(
        &ag_p1,
        &format!(
            "{}\n<!-- personal edit -->\n",
            fs::read_to_string(&ag_p1).unwrap()
        ),
    );
    let (c_uc1, out_uc1, err_uc1) = run_b3_env(
        &[
            "install",
            "antigravity",
            "update",
            "--b3-home",
            root_str,
            "--plugin-root",
            pr_p1.to_str().unwrap(),
            "--user-home",
            uh_p1.to_str().unwrap(),
        ],
        None,
        &[],
        &[],
    );
    assert_eq!(c_uc1, 1);
    assert!(format!("{out_uc1}\n{err_uc1}").contains("UPDATE_CONFLICT"));
    assert_eq!(sha256_file(&pr_p1.join("plugin.json")), pj_sha0);
    assert_eq!(sha256_file(&pr_p1.join(".b3-plugin-manifest")), man_sha0);
    assert!(fs::read_to_string(&ag_p1)
        .unwrap()
        .contains("personal edit"));

    assert_eq!(
        run_b3_env(
            &[
                "install",
                "antigravity",
                "update",
                "--b3-home",
                root_str,
                "--plugin-root",
                pr_p1.to_str().unwrap(),
                "--user-home",
                uh_p1.to_str().unwrap(),
                "--force",
            ],
            None,
            &[],
            &[],
        )
        .0,
        0
    );
    assert!(pr_p1.join("skills/user-custom/SKILL.md").is_file());
    assert!(pr_p1.join("agents/user-generated.md").is_file());

    // 4. --force preserves non-b3 custom skills while rejecting non-skill dir overwrite + extra-key plugin.json rejection
    let uh_f = tmp.path.join("u-force");
    let pr_f = uh_f.join(".gemini/config/plugins/b3-harness");
    write_lf(
        &pr_f.join("skills/verification/SKILL.md"),
        "---\nname: verification\ndescription: local\n---\n",
    );
    write_lf(
        &pr_f.join("skills/my-custom-skill/SKILL.md"),
        "---\nname: my-custom-skill\ndescription: user\n---\n",
    );
    write_lf(&pr_f.join("skills/user-note.txt"), "keep me\n");
    write_lf(
        &pr_f.join("skills/debugging/not-a-skill.txt"),
        "not a skill\n",
    );
    assert_eq!(
        run_b3_env(
            &[
                "install",
                "antigravity",
                "install",
                "--b3-home",
                root_str,
                "--plugin-root",
                pr_f.to_str().unwrap(),
                "--user-home",
                uh_f.to_str().unwrap(),
                "--force",
            ],
            None,
            &[],
            &[],
        )
        .0,
        1
    );
    remove_dir_tree_safely(&pr_f.join("skills/debugging")).unwrap();
    assert_eq!(
        run_b3_env(
            &[
                "install",
                "antigravity",
                "install",
                "--b3-home",
                root_str,
                "--plugin-root",
                pr_f.to_str().unwrap(),
                "--user-home",
                uh_f.to_str().unwrap(),
                "--force",
            ],
            None,
            &[],
            &[],
        )
        .0,
        0
    );
    assert!(pr_f.join("skills/my-custom-skill/SKILL.md").is_file());
    assert!(pr_f.join("skills/user-note.txt").is_file());
    assert!(pr_f.join("skills/verification/SKILL.md").is_file());

    // Extra-key plugin.json must not pass verify/unforced install
    let pr_extra = uh_f.join("extra-key-plugin");
    write_lf(
        &pr_extra.join("plugin.json"),
        "{\"name\":\"b3-harness\",\"skills\":\"./x\"}\n",
    );
    assert_eq!(
        run_b3_env(
            &[
                "install",
                "antigravity",
                "install",
                "--b3-home",
                root_str,
                "--plugin-root",
                pr_extra.to_str().unwrap(),
                "--user-home",
                uh_f.to_str().unwrap(),
            ],
            None,
            &[],
            &[],
        )
        .0,
        1
    );

    // 5. Drift diagnostics (check.plugin=FAIL, check.rules=FAIL, stale agent, skills.json)
    let b3_drift = tmp.path.join("b3-drift");
    copy_b3_snapshot(&b3_drift, true);
    let stale_ag = b3_drift.join("agents/b3-stale-generated.md");
    write_lf(
        &stale_ag,
        "---\nname: b3-stale\ndescription: temp\nreadonly: true\n---\nTemp.\n",
    );
    let uh_dr = tmp.path.join("u-drift");
    let pr_dr = uh_dr.join(".gemini/config/plugins/b3-harness");
    assert_eq!(
        run_b3_env(
            &[
                "install",
                "antigravity",
                "install",
                "--b3-home",
                b3_drift.to_str().unwrap(),
                "--plugin-root",
                pr_dr.to_str().unwrap(),
                "--user-home",
                uh_dr.to_str().unwrap(),
            ],
            None,
            &[],
            &[],
        )
        .0,
        0
    );
    write_lf(
        &pr_dr.join("plugin.json"),
        &format!(
            "{} \n",
            fs::read_to_string(pr_dr.join("plugin.json")).unwrap()
        ),
    );
    let (cvp, ovp, _) = run_b3_env(
        &[
            "install",
            "antigravity",
            "verify",
            "--b3-home",
            b3_drift.to_str().unwrap(),
            "--plugin-root",
            pr_dr.to_str().unwrap(),
            "--user-home",
            uh_dr.to_str().unwrap(),
        ],
        None,
        &[],
        &[],
    );
    assert_eq!(cvp, 1);
    assert!(ovp.contains("check.plugin=FAIL") && ovp.contains("check.rules=OK"));
    fs::remove_file(&stale_ag).unwrap();
    assert_eq!(
        run_b3_env(
            &[
                "install",
                "antigravity",
                "update",
                "--b3-home",
                b3_drift.to_str().unwrap(),
                "--plugin-root",
                pr_dr.to_str().unwrap(),
                "--user-home",
                uh_dr.to_str().unwrap(),
                "--force",
            ],
            None,
            &[],
            &[],
        )
        .0,
        0
    );
    assert!(!pr_dr.join("agents/b3-stale-generated.md").exists());

    // 6. skills.json merge, dedup, custom-key preservation, corrupt refusal, symlink refusal, & pure uninstall removal
    let uh22 = tmp.path.join("u22");
    let pr22 = uh22.join(".gemini/config/plugins/b3-harness");
    let sj22 = uh22.join(".gemini/config/skills.json");
    let b3_fwd = to_forward_path(&root);
    let seed_sj = format!(
        "{{\n  \"inherits\": [\"./shared.json\"],\n  \"note\": \"keep-top\",\n  \"entries\": [\n    {{ \"path\": \"D:/my-custom-skills\", \"include_only\": [\"foo\"] }},\n    {{ \"path\": \"{b3_fwd}/skills/removed-cat\" }},\n    {{ \"path\": \"{b3_fwd}/adapters/command-skills\" }}\n  ]\n}}\n"
    );
    write_lf(&sj22, &seed_sj);
    assert_eq!(
        run_b3_env(
            &[
                "install",
                "antigravity",
                "install",
                "--b3-home",
                root_str,
                "--plugin-root",
                pr22.to_str().unwrap(),
                "--user-home",
                uh22.to_str().unwrap(),
            ],
            None,
            &[],
            &[],
        )
        .0,
        0
    );
    let sj_parsed = parse_json(&fs::read_to_string(&sj22).unwrap()).unwrap();
    assert_eq!(
        sj_parsed.get("note").and_then(JsonValue::as_str),
        Some("keep-top")
    );
    assert_eq!(
        sj_parsed
            .get("inherits")
            .and_then(JsonValue::as_array)
            .unwrap()
            .len(),
        1
    );
    let sj_paths: Vec<String> = sj_parsed
        .get("entries")
        .and_then(JsonValue::as_array)
        .unwrap()
        .iter()
        .filter_map(|e| {
            e.get("path")
                .and_then(JsonValue::as_str)
                .map(str::to_string)
        })
        .collect();
    assert!(sj_paths.iter().any(|p| p == "D:/my-custom-skills"));
    assert!(!sj_paths.iter().any(|p| p.ends_with("/skills/removed-cat")));
    assert_eq!(
        sj_paths
            .iter()
            .filter(|p| p.ends_with("/adapters/command-skills"))
            .count(),
        1
    );
    assert!(sj_paths.iter().any(|p| p.ends_with("/skills/engineering")));

    // Corrupt skills.json refused without --force, healed with --force
    write_lf(&sj22, "{bad json\n");
    let (c_sjc, o_sjc, e_sjc) = run_b3_env(
        &[
            "install",
            "antigravity",
            "update",
            "--b3-home",
            root_str,
            "--plugin-root",
            pr22.to_str().unwrap(),
            "--user-home",
            uh22.to_str().unwrap(),
        ],
        None,
        &[],
        &[],
    );
    assert_eq!(c_sjc, 1);
    let combined_sjc = format!("{o_sjc}\n{e_sjc}");
    assert!(
        combined_sjc.contains("UPDATE_CONFLICT"),
        "out={combined_sjc}"
    );
    assert_eq!(
        run_b3_env(
            &[
                "install",
                "antigravity",
                "update",
                "--b3-home",
                root_str,
                "--plugin-root",
                pr22.to_str().unwrap(),
                "--user-home",
                uh22.to_str().unwrap(),
                "--force",
            ],
            None,
            &[],
            &[],
        )
        .0,
        0
    );

    // Re-seed custom skills.json, update, then uninstall removes only B3 entries & preserves custom
    write_lf(&sj22, &seed_sj);
    assert_eq!(
        run_b3_env(
            &[
                "install",
                "antigravity",
                "update",
                "--b3-home",
                root_str,
                "--plugin-root",
                pr22.to_str().unwrap(),
                "--user-home",
                uh22.to_str().unwrap(),
            ],
            None,
            &[],
            &[],
        )
        .0,
        0
    );
    assert_eq!(
        run_b3_env(
            &[
                "install",
                "antigravity",
                "uninstall",
                "--plugin-root",
                pr22.to_str().unwrap(),
                "--user-home",
                uh22.to_str().unwrap(),
            ],
            None,
            &[],
            &[],
        )
        .0,
        0
    );
    let sj_post = parse_json(&fs::read_to_string(&sj22).unwrap()).unwrap();
    assert_eq!(
        sj_post.get("note").and_then(JsonValue::as_str),
        Some("keep-top")
    );
    let post_entries = sj_post
        .get("entries")
        .and_then(JsonValue::as_array)
        .unwrap();
    assert_eq!(post_entries.len(), 1);
    assert_eq!(
        post_entries[0].get("path").and_then(JsonValue::as_str),
        Some("D:/my-custom-skills")
    );

    // Pure B3-only install then uninstall deletes skills.json completely
    let uh_pure = tmp.path.join("u22pure");
    let pr_pure = uh_pure.join(".gemini/config/plugins/b3-harness");
    assert_eq!(
        run_b3_env(
            &[
                "install",
                "antigravity",
                "install",
                "--b3-home",
                root_str,
                "--plugin-root",
                pr_pure.to_str().unwrap(),
                "--user-home",
                uh_pure.to_str().unwrap(),
            ],
            None,
            &[],
            &[],
        )
        .0,
        0
    );
    assert!(uh_pure.join(".gemini/config/skills.json").is_file());
    assert_eq!(
        run_b3_env(
            &[
                "install",
                "antigravity",
                "uninstall",
                "--plugin-root",
                pr_pure.to_str().unwrap(),
                "--user-home",
                uh_pure.to_str().unwrap(),
            ],
            None,
            &[],
            &[],
        )
        .0,
        0
    );
    assert!(!uh_pure.join(".gemini/config/skills.json").exists());

    // Symlinked skills.json refused even with --force
    let uh_sym = tmp.path.join("u22sym");
    let pr_sym = uh_sym.join(".gemini/config/plugins/b3-harness");
    let sym_tgt = uh_sym.join("sym-target");
    fs::create_dir_all(&sym_tgt).unwrap();
    create_dir_link(&uh_sym.join(".gemini/config/skills.json"), &sym_tgt).unwrap();
    assert_eq!(
        run_b3_env(
            &[
                "install",
                "antigravity",
                "install",
                "--b3-home",
                root_str,
                "--plugin-root",
                pr_sym.to_str().unwrap(),
                "--user-home",
                uh_sym.to_str().unwrap(),
                "--force",
            ],
            None,
            &[],
            &[],
        )
        .0,
        1
    );

    // 7. R025 9-variant plugin manifest hardening on Antigravity
    let uh_m = tmp.path.join("u-ag-m");
    let pr_m = uh_m.join(".gemini/config/plugins/b3-harness");
    assert_eq!(
        run_b3_env(
            &[
                "install",
                "antigravity",
                "install",
                "--b3-home",
                root_str,
                "--plugin-root",
                pr_m.to_str().unwrap(),
                "--user-home",
                uh_m.to_str().unwrap(),
            ],
            None,
            &[],
            &[],
        )
        .0,
        0
    );
    let ag_man = pr_m.join(".b3-plugin-manifest");
    let ag_clean = fs::read_to_string(&ag_man).unwrap();
    for (vname, body) in manifest_bad_variants(
        &ag_clean,
        "file|plugin.json|",
        "link|skills/debugging|",
        &"b".repeat(64),
    ) {
        write_lf(&ag_man, &body);
        for act in ["verify", "update", "uninstall"] {
            let (c_bad, out_bad, err_bad) = run_b3_env(
                &[
                    "install",
                    "antigravity",
                    act,
                    "--b3-home",
                    root_str,
                    "--plugin-root",
                    pr_m.to_str().unwrap(),
                    "--user-home",
                    uh_m.to_str().unwrap(),
                ],
                None,
                &[],
                &[],
            );
            assert_ne!(c_bad, 0, "ag R025 {vname} must block {act}");
            let comb_bad = format!("{out_bad}\n{err_bad}");
            assert!(
                comb_bad.contains("do not delete the manifest")
                    && !comb_bad.contains("remove the corrupt manifest"),
                "ag R025 {vname} {act} must emit safe manifest hint: {comb_bad}"
            );
        }
        assert!(pr_m.join("plugin.json").is_file());
    }

    // 8. Unified `b3 install global` (trailing-slash --b3-home, --host all partial failure, full lifecycle)
    let uh_tr = tmp.path.join("User Trail Space");
    fs::create_dir_all(&uh_tr).unwrap();
    let sep = std::path::MAIN_SEPARATOR;
    let b3_trail = format!("{root_str}{sep}");
    let uh_trail = format!("{}{sep}", uh_tr.display());
    let ch_trail = format!("{}{sep}", uh_tr.join(".cursor").display());
    let pr_trail = format!(
        "{}{sep}",
        uh_tr
            .join(".gemini/config/plugins/Ag Trail Space")
            .display()
    );
    for act in ["install", "verify", "uninstall"] {
        let (c, out, err) = run_b3_env(
            &[
                "install",
                "global",
                act,
                "--host",
                "all",
                "--b3-home",
                &b3_trail,
                "--cursor-home",
                &ch_trail,
                "--plugin-root",
                &pr_trail,
                "--user-home",
                &uh_trail,
            ],
            None,
            &[("B3_SKIP_CONFIG_INIT", "1")],
            &[],
        );
        assert_eq!(c, 0, "trailing-slash global {act}: {out}\n{err}");
        assert!(out.contains("GLOBAL_OK:"));
    }

    // Mixed-host partial failure propagation: Cursor fails (unmanaged command), Antigravity still succeeds, overall exits 1
    let uh_mix = tmp.path.join("u-mix");
    write_lf(
        &uh_mix.join(".cursor/commands/b3-ship.md"),
        "unmanaged custom\n",
    );
    let (c_mix, out_mix, _) = run_b3_env(
        &[
            "install",
            "global",
            "install",
            "--host",
            "all",
            "--b3-home",
            root_str,
            "--user-home",
            uh_mix.to_str().unwrap(),
        ],
        None,
        &[],
        &["B3_SKIP_CONFIG_INIT", "B3_CONFIG_PERSONAL"],
    );
    assert_eq!(c_mix, 1);
    assert!(out_mix.contains("host=cursor status=FAIL"));
    assert!(out_mix.contains("host=antigravity status=OK"));
    assert!(out_mix.contains("GLOBAL_FAIL:"));
}

#[test]
fn product_attach_sync_smart_b3_home_and_model_preferences() {
    let root = repo_root();
    let tmp = TempDirGuard::new("prod-sync");

    // 0. Source repo has no committed .cursor/rules or .agents/skills.json; verify-only fails cleanly before sync
    let tracked_host_cfg = std::process::Command::new("git")
        .arg("-C")
        .arg(&root)
        .args(["ls-files", ".cursor/rules", ".agents/skills.json"])
        .output()
        .expect("git ls-files");
    assert!(tracked_host_cfg.status.success());
    assert!(
        String::from_utf8_lossy(&tracked_host_cfg.stdout)
            .trim()
            .is_empty(),
        "source repo must not commit .cursor/rules or .agents/skills.json"
    );

    // 1. b3 sync across cursor/codex/claude/antigravity + verify-only + unmanaged conflict + empty vs non-empty replacement + coexistence guard
    let sync_fx = tmp.path.join("sync-fx");
    copy_b3_snapshot(&sync_fx, true);
    assert!(!sync_fx.join(".cursor/rules").exists());
    assert!(!sync_fx.join(".agents/skills.json").exists());
    let sync_s = sync_fx.to_str().unwrap();

    // Antigravity & Cursor verify-only report missing activation before sync
    let (c_agv_pre, out_agv_pre, err_agv_pre) = run_b3_env(
        &[
            "sync",
            "--repo-root",
            sync_s,
            "--host",
            "antigravity",
            "--verify-only",
        ],
        None,
        &[],
        &[],
    );
    assert_eq!(c_agv_pre, 1);
    assert!(
        format!("{out_agv_pre}\n{err_agv_pre}").contains("missing manifest"),
        "expected missing manifest, got: {out_agv_pre}\n{err_agv_pre}"
    );
    assert_eq!(
        run_b3_env(
            &[
                "sync",
                "--repo-root",
                sync_s,
                "--host",
                "cursor",
                "--verify-only",
            ],
            None,
            &[],
            &[],
        )
        .0,
        1
    );

    // Path-traversal entry in .agents/skills.json is rejected by --verify-only and refused by sync without --force
    let ag_manifest = sync_fx.join(".agents/skills.json");
    write_lf(
        &ag_manifest,
        "{\n  \"entries\": [{ \"path\": \"../outside\" }]\n}\n",
    );
    assert_eq!(
        run_b3_env(
            &[
                "sync",
                "--repo-root",
                sync_s,
                "--host",
                "antigravity",
                "--verify-only",
            ],
            None,
            &[],
            &[],
        )
        .0,
        1
    );

    // Unmanaged .agents/skills.json (extra top-level key or extra per-entry key) refused without --force, overwritten with --force
    write_lf(
        &ag_manifest,
        "{\n  \"entries\": [{ \"path\": \"custom\", \"note\": \"keep\" }],\n  \"inherits\": true\n}\n",
    );
    let (c_ag_unmanaged, out_ag_unmanaged, err_ag_unmanaged) = run_b3_env(
        &["sync", "--repo-root", sync_s, "--host", "antigravity"],
        None,
        &[("B3_SKIP_CONFIG_INIT", "1")],
        &[],
    );
    assert_eq!(c_ag_unmanaged, 1);
    assert!(
        format!("{out_ag_unmanaged}\n{err_ag_unmanaged}").contains("OWNERSHIP_UNKNOWN"),
        "got: {out_ag_unmanaged}\n{err_ag_unmanaged}"
    );
    assert!(fs::read_to_string(&ag_manifest)
        .unwrap()
        .contains("inherits"));

    // Antigravity sync (--force overwrites unmanaged, repeated sync is idempotent, verify-only passes)
    assert_eq!(
        run_b3_env(
            &[
                "sync",
                "--repo-root",
                sync_s,
                "--host",
                "antigravity",
                "--force"
            ],
            None,
            &[("B3_SKIP_CONFIG_INIT", "1")],
            &[],
        )
        .0,
        0
    );
    assert_eq!(
        run_b3_env(
            &["sync", "--repo-root", sync_s, "--host", "antigravity"],
            None,
            &[("B3_SKIP_CONFIG_INIT", "1")],
            &[],
        )
        .0,
        0
    );
    let (c_agv, out_agv, _) = run_b3_env(
        &[
            "sync",
            "--repo-root",
            sync_s,
            "--host",
            "antigravity",
            "--verify-only",
        ],
        None,
        &[],
        &[],
    );
    assert_eq!(c_agv, 0);
    assert!(out_agv.contains("verify ok:"));
    let ag_manifest_txt = fs::read_to_string(&ag_manifest).unwrap();
    assert!(
        ag_manifest_txt.contains("skills/engineering") && !ag_manifest_txt.contains("ef-core"),
        "Antigravity skills.json must expose engineering skills (incl. context-engineering) without ef-core"
    );
    assert!(sync_fx
        .join("skills/engineering/context-engineering/SKILL.md")
        .is_file());

    // Codex sync + verify-only
    assert_eq!(
        run_b3_env(
            &["sync", "--repo-root", sync_s, "--host", "codex"],
            None,
            &[("B3_SKIP_CONFIG_INIT", "1")],
            &[],
        )
        .0,
        0
    );
    assert_eq!(
        run_b3_env(
            &[
                "sync",
                "--repo-root",
                sync_s,
                "--host",
                "codex",
                "--verify-only"
            ],
            None,
            &[],
            &[],
        )
        .0,
        0
    );
    for new_cmd in ["b3-research", "b3-audit", "b3-refactor"] {
        assert!(
            sync_fx
                .join(".agents/skills")
                .join(new_cmd)
                .join("SKILL.md")
                .is_file(),
            "missing Codex synced skill {new_cmd}"
        );
    }
    assert!(sync_fx
        .join(".agents/skills/context-engineering/SKILL.md")
        .is_file());
    assert!(!sync_fx.join(".agents/skills/ef-core").exists());

    // Cursor coexistence guard against .agents/skills, then clean empty dir replacement vs non-empty refusal
    assert_eq!(
        run_b3_env(
            &["sync", "--repo-root", sync_s, "--host", "cursor"],
            None,
            &[("B3_SKIP_CONFIG_INIT", "1")],
            &[],
        )
        .0,
        1
    );
    remove_dir_tree_safely(&sync_fx.join(".agents/skills")).unwrap();

    // Empty .cursor/commands replaced; non-empty .cursor/agents refused
    fs::create_dir_all(sync_fx.join(".cursor/commands")).unwrap();
    write_lf(&sync_fx.join(".cursor/agents/keep.md"), "non-empty\n");
    let (c_nonempty, out_nonempty, err_nonempty) = run_b3_env(
        &["sync", "--repo-root", sync_s, "--host", "cursor"],
        None,
        &[("B3_SKIP_CONFIG_INIT", "1")],
        &[],
    );
    assert_eq!(c_nonempty, 1);
    let combined_nonempty = format!("{out_nonempty}\n{err_nonempty}");
    assert!(
        combined_nonempty.contains("refusing to replace"),
        "out={combined_nonempty}"
    );
    remove_dir_tree_safely(&sync_fx.join(".cursor/agents")).unwrap();

    assert_eq!(
        run_b3_env(
            &["sync", "--repo-root", sync_s, "--host", "cursor"],
            None,
            &[("B3_SKIP_CONFIG_INIT", "1")],
            &[],
        )
        .0,
        0
    );
    // Repeated cursor sync is idempotent and generates thin .cursor/rules/*.mdc wrappers without duplicating rule bodies
    assert_eq!(
        run_b3_env(
            &["sync", "--repo-root", sync_s, "--host", "cursor"],
            None,
            &[("B3_SKIP_CONFIG_INIT", "1")],
            &[],
        )
        .0,
        0
    );
    for (stem, expected_apply) in [
        ("engineering-principles", true),
        ("evidence-and-provenance", true),
        ("portability", true),
        ("verification", true),
        ("simplest-correct", false),
    ] {
        let mdc = fs::read_to_string(sync_fx.join(format!(".cursor/rules/{stem}.mdc"))).unwrap();
        assert!(
            mdc.contains(&format!("alwaysApply: {expected_apply}")),
            "{stem}.mdc missing alwaysApply: {expected_apply}:\n{mdc}"
        );
        assert!(
            mdc.contains(&format!("@rules/{stem}.md")),
            "{stem}.mdc missing @rules/{stem}.md:\n{mdc}"
        );
        assert!(
            mdc.lines().count() <= 10 && !mdc.contains("Record tradeoffs"),
            "{stem}.mdc must stay a thin wrapper without duplicating canonical rule body:\n{mdc}"
        );
    }
    assert_eq!(
        run_b3_env(
            &[
                "sync",
                "--repo-root",
                sync_s,
                "--host",
                "cursor",
                "--verify-only"
            ],
            None,
            &[],
            &[],
        )
        .0,
        0
    );
    assert!(sync_fx
        .join(".cursor/skills/engineering/context-engineering/SKILL.md")
        .is_file());
    assert!(!sync_fx.join(".cursor/skills/backend/ef-core").exists());

    // Cursor rules ownership, stale pruning, user-edit preservation, and honest --verify-only
    let custom_mdc = sync_fx.join(".cursor/rules/my-custom.mdc");
    write_lf(
        &custom_mdc,
        "---\nalwaysApply: false\n---\n# custom user rule\n",
    );

    // Unrelated user .mdc passes --verify-only and is never touched
    assert_eq!(
        run_b3_env(
            &[
                "sync",
                "--repo-root",
                sync_s,
                "--host",
                "cursor",
                "--verify-only"
            ],
            None,
            &[],
            &[],
        )
        .0,
        0
    );

    // 1) Generated wrapper modified while RETAINING B3 marker -> refused without --force and preserved
    let eng_mdc = sync_fx.join(".cursor/rules/engineering-principles.mdc");
    let eng_orig = fs::read_to_string(&eng_mdc).unwrap();
    write_lf(&eng_mdc, &format!("{eng_orig}# user local tweak\n"));
    assert_eq!(
        run_b3_env(
            &["sync", "--repo-root", sync_s, "--host", "cursor"],
            None,
            &[("B3_SKIP_CONFIG_INIT", "1")],
            &[],
        )
        .0,
        1
    );
    assert!(fs::read_to_string(&eng_mdc)
        .unwrap()
        .contains("# user local tweak"));

    // 2) Unmarked / modified rule wrapper -> refused without --force and preserved
    write_lf(
        &eng_mdc,
        "---\ndescription: custom\nalwaysApply: true\n---\nFollow the portable engineering-principles rule:\n@rules/engineering-principles.md\n# unmarked user note\n",
    );
    assert_eq!(
        run_b3_env(
            &["sync", "--repo-root", sync_s, "--host", "cursor"],
            None,
            &[("B3_SKIP_CONFIG_INIT", "1")],
            &[],
        )
        .0,
        1
    );
    assert!(fs::read_to_string(&eng_mdc)
        .unwrap()
        .contains("# unmarked user note"));

    // 3) Explicit --force replaces conflicting wrapper while preserving custom my-custom.mdc
    assert_eq!(
        run_b3_env(
            &["sync", "--repo-root", sync_s, "--host", "cursor", "--force"],
            None,
            &[("B3_SKIP_CONFIG_INIT", "1")],
            &[],
        )
        .0,
        0
    );
    assert_eq!(fs::read_to_string(&eng_mdc).unwrap(), eng_orig);
    assert!(custom_mdc.is_file(), "user custom .mdc must be preserved");

    // 4) Stale unmodified B3 wrapper fails --verify-only and is pruned on sync; stale modified wrapper is NOT deleted
    let tmp_rule_src = sync_fx.join("rules/temp-b3-rule.md");
    write_lf(
        &tmp_rule_src,
        "---\ntype: rule\nstrength: hard\nscope: global\n---\n# Temp rule\nTemp constraint.\n",
    );
    assert_eq!(
        run_b3_env(
            &["sync", "--repo-root", sync_s, "--host", "cursor"],
            None,
            &[("B3_SKIP_CONFIG_INIT", "1")],
            &[],
        )
        .0,
        0
    );
    let tmp_rule_mdc = sync_fx.join(".cursor/rules/temp-b3-rule.mdc");
    assert!(tmp_rule_mdc.is_file());
    fs::remove_file(&tmp_rule_src).unwrap();
    // Stale managed wrapper fails --verify-only
    assert_eq!(
        run_b3_env(
            &[
                "sync",
                "--repo-root",
                sync_s,
                "--host",
                "cursor",
                "--verify-only"
            ],
            None,
            &[],
            &[],
        )
        .0,
        1
    );
    // Normal sync prunes unmodified stale B3 wrapper
    assert_eq!(
        run_b3_env(
            &["sync", "--repo-root", sync_s, "--host", "cursor"],
            None,
            &[("B3_SKIP_CONFIG_INIT", "1")],
            &[],
        )
        .0,
        0
    );
    assert!(
        !tmp_rule_mdc.exists(),
        "unmodified stale B3 wrapper must be pruned"
    );

    // Stale modified wrapper must NOT be deleted and must fail sync with STALE_RULE_CONFLICT + preserve sidecar
    write_lf(
        &tmp_rule_src,
        "---\ntype: rule\nstrength: hard\nscope: global\n---\n# Temp rule 2\nTemp constraint.\n",
    );
    assert_eq!(
        run_b3_env(
            &["sync", "--repo-root", sync_s, "--host", "cursor"],
            None,
            &[("B3_SKIP_CONFIG_INIT", "1")],
            &[],
        )
        .0,
        0
    );
    fs::remove_file(&tmp_rule_src).unwrap();
    fs::write(
        &tmp_rule_mdc,
        format!(
            "{}\n# user kept\n",
            fs::read_to_string(&tmp_rule_mdc).unwrap()
        ),
    )
    .unwrap();
    let rules_sidecar = sync_fx.join(".cursor/rules/.b3-rules-manifest.sha256");
    let sidecar_before_conflict = fs::read_to_string(&rules_sidecar).unwrap();
    assert!(sidecar_before_conflict.contains("temp-b3-rule.mdc="));
    let (c_stale_mod, out_stale_mod, err_stale_mod) = run_b3_env(
        &["sync", "--repo-root", sync_s, "--host", "cursor"],
        None,
        &[("B3_SKIP_CONFIG_INIT", "1")],
        &[],
    );
    assert_eq!(
        c_stale_mod, 1,
        "modified stale wrapper must fail sync: {out_stale_mod}\n{err_stale_mod}"
    );
    let stale_msg = format!("{out_stale_mod}\n{err_stale_mod}");
    assert!(
        stale_msg.contains("STALE_RULE_CONFLICT") && stale_msg.contains("temp-b3-rule.mdc"),
        "expected STALE_RULE_CONFLICT naming temp-b3-rule.mdc, got: {stale_msg}"
    );
    assert!(
        tmp_rule_mdc.is_file()
            && fs::read_to_string(&tmp_rule_mdc)
                .unwrap()
                .contains("# user kept"),
        "stale wrapper modified by user must NOT be deleted"
    );
    assert_eq!(
        fs::read_to_string(&rules_sidecar).unwrap(),
        sidecar_before_conflict,
        "sidecar ownership evidence must be preserved until conflict is resolved"
    );
    assert_eq!(
        run_b3_env(
            &[
                "sync",
                "--repo-root",
                sync_s,
                "--host",
                "cursor",
                "--verify-only"
            ],
            None,
            &[],
            &[],
        )
        .0,
        1
    );
    assert!(custom_mdc.is_file(), "unrelated user .mdc must stay intact");
    // Manual resolution -> sync, idempotent repeat sync, and --verify-only all pass and prune sidecar entry
    fs::remove_file(&tmp_rule_mdc).unwrap();
    assert_eq!(
        run_b3_env(
            &["sync", "--repo-root", sync_s, "--host", "cursor"],
            None,
            &[("B3_SKIP_CONFIG_INIT", "1")],
            &[],
        )
        .0,
        0
    );
    assert_eq!(
        run_b3_env(
            &["sync", "--repo-root", sync_s, "--host", "cursor"],
            None,
            &[("B3_SKIP_CONFIG_INIT", "1")],
            &[],
        )
        .0,
        0
    );
    assert_eq!(
        run_b3_env(
            &[
                "sync",
                "--repo-root",
                sync_s,
                "--host",
                "cursor",
                "--verify-only"
            ],
            None,
            &[],
            &[],
        )
        .0,
        0
    );
    assert!(
        !fs::read_to_string(&rules_sidecar)
            .unwrap()
            .contains("temp-b3-rule.mdc"),
        "resolved stale wrapper must be removed from sidecar"
    );

    // 5) Honest --verify-only checks (no false PASS from substring spoofing, duplicate frontmatter, missing hard rule, or empty rules/)
    for bad_eng in [
        "---\nalwaysApply: false\n---\n@rules/engineering-principles.md\n",
        "---\nalwaysApply: false\n---\n# body spoof\nalwaysApply: true\n@rules/engineering-principles.md\n",
        "---\nalwaysApply: true\nalwaysApply: false\n---\n@rules/engineering-principles.md\n",
    ] {
        write_lf(&eng_mdc, bad_eng);
        assert_eq!(
            run_b3_env(
                &[
                    "sync",
                    "--repo-root",
                    sync_s,
                    "--host",
                    "cursor",
                    "--verify-only"
                ],
                None,
                &[],
                &[],
            )
            .0,
            1
        );
    }
    // Missing hard rule wrapper fails --verify-only
    fs::remove_file(&eng_mdc).unwrap();
    assert_eq!(
        run_b3_env(
            &[
                "sync",
                "--repo-root",
                sync_s,
                "--host",
                "cursor",
                "--verify-only"
            ],
            None,
            &[],
            &[],
        )
        .0,
        1
    );
    // Restore clean Cursor rules via --force
    assert_eq!(
        run_b3_env(
            &["sync", "--repo-root", sync_s, "--host", "cursor", "--force"],
            None,
            &[("B3_SKIP_CONFIG_INIT", "1")],
            &[],
        )
        .0,
        0
    );

    // Empty canonical rules/ directory fails --verify-only
    let empty_rules_fx = tmp.path.join("sync-empty-rules");
    copy_b3_snapshot(&empty_rules_fx, true);
    for entry in fs::read_dir(empty_rules_fx.join("rules")).unwrap() {
        fs::remove_file(entry.unwrap().path()).unwrap();
    }
    assert_eq!(
        run_b3_env(
            &[
                "sync",
                "--repo-root",
                empty_rules_fx.to_str().unwrap(),
                "--host",
                "cursor",
                "--verify-only"
            ],
            None,
            &[],
            &[],
        )
        .0,
        1
    );

    // Junctioned .cursor/rules is refused even with --force (isolated repo so sync_fx remains valid)
    let junc_fx = tmp.path.join("sync-cursor-junc");
    copy_b3_snapshot(&junc_fx, true);
    let decoy_rules = tmp.path.join("decoy-rules");
    fs::create_dir_all(&decoy_rules).unwrap();
    create_dir_link(&junc_fx.join(".cursor/rules"), &decoy_rules).unwrap();
    assert_eq!(
        run_b3_env(
            &[
                "sync",
                "--repo-root",
                junc_fx.to_str().unwrap(),
                "--host",
                "cursor",
                "--force"
            ],
            None,
            &[("B3_SKIP_CONFIG_INIT", "1")],
            &[],
        )
        .0,
        1
    );

    // Claude sync + verify-only (using clean snapshot)
    let sync_cl = tmp.path.join("sync-cl");
    copy_b3_snapshot(&sync_cl, true);
    let cl_s = sync_cl.to_str().unwrap();
    assert_eq!(
        run_b3_env(
            &["sync", "--repo-root", cl_s, "--host", "claude"],
            None,
            &[("B3_SKIP_CONFIG_INIT", "1")],
            &[],
        )
        .0,
        0
    );
    assert_eq!(
        run_b3_env(
            &[
                "sync",
                "--repo-root",
                cl_s,
                "--host",
                "claude",
                "--verify-only"
            ],
            None,
            &[],
            &[],
        )
        .0,
        0
    );
    for new_cmd in ["b3-research", "b3-audit", "b3-refactor"] {
        assert!(
            sync_cl
                .join(".claude/skills")
                .join(new_cmd)
                .join("SKILL.md")
                .is_file(),
            "missing Claude synced skill {new_cmd}"
        );
    }
    assert!(sync_cl
        .join(".claude/skills/context-engineering/SKILL.md")
        .is_file());
    assert!(!sync_cl.join(".claude/skills/ef-core").exists());
}

#[test]
fn product_attach_coexistence_gitignore_and_refresh() {
    let root = repo_root();
    let root_str = root.to_str().unwrap();
    let tmp = TempDirGuard::new("prod-attach");

    // 2. Product attach: Cursor coexistence guard, customized b3-ship.md protection, CF-13 empty .b3/home refusal & --force refresh without .cursor/commands leak, .gitignore .b3/ dedup
    let prod = tmp.path.join("prod");
    clone_seeded_git_repo(&prod);
    let prod_s = prod.to_str().unwrap();

    // Cursor coexistence guard against .agents/skills & .claude/skills
    fs::create_dir_all(prod.join(".agents/skills")).unwrap();
    assert_eq!(
        run_b3_env(
            &[
                "install",
                "product",
                "--product-root",
                prod_s,
                "--b3-home",
                root_str,
                "--host",
                "cursor"
            ],
            None,
            &[("B3_SKIP_CONFIG_INIT", "1")],
            &[],
        )
        .0,
        1
    );
    fs::remove_dir(prod.join(".agents/skills")).unwrap();
    fs::remove_dir(prod.join(".agents")).unwrap();

    // .gitignore population + dedup
    write_lf(&prod.join(".gitignore"), ".b3/config.toml\n");
    assert_eq!(
        run_b3_env(
            &[
                "install",
                "product",
                "--product-root",
                prod_s,
                "--b3-home",
                root_str,
                "--host",
                "cursor"
            ],
            None,
            &[("B3_SKIP_CONFIG_INIT", "1")],
            &[],
        )
        .0,
        0
    );
    let gi_lines: Vec<String> = fs::read_to_string(prod.join(".gitignore"))
        .unwrap()
        .lines()
        .map(|l| l.trim().to_string())
        .collect();
    assert_eq!(
        gi_lines.iter().filter(|l| *l == ".b3/pr-feedback/").count(),
        1
    );
    assert_eq!(
        gi_lines.iter().filter(|l| *l == ".b3/config.toml").count(),
        1
    );
    assert_eq!(
        git_in(&prod, &["check-ignore", "-q", ".b3/config.toml"]),
        ""
    );
    for new_cmd in ["b3-research", "b3-audit", "b3-refactor"] {
        assert!(
            prod.join(".cursor/commands")
                .join(format!("{new_cmd}.md"))
                .is_file(),
            "missing Cursor product command {new_cmd}"
        );
    }

    // Customized .cursor/commands/b3-ship.md overwrite protection
    let ship_cmd = prod.join(".cursor/commands/b3-ship.md");
    write_lf(&ship_cmd, "# user customized ship command\n");
    assert_eq!(
        run_b3_env(
            &[
                "install",
                "product",
                "--product-root",
                prod_s,
                "--b3-home",
                root_str,
                "--host",
                "cursor"
            ],
            None,
            &[("B3_SKIP_CONFIG_INIT", "1")],
            &[],
        )
        .0,
        1
    );
    assert!(fs::read_to_string(&ship_cmd)
        .unwrap()
        .contains("user customized"));
    assert_eq!(
        run_b3_env(
            &[
                "install",
                "product",
                "--product-root",
                prod_s,
                "--b3-home",
                root_str,
                "--host",
                "cursor",
                "--force"
            ],
            None,
            &[("B3_SKIP_CONFIG_INIT", "1")],
            &[],
        )
        .0,
        0
    );

    // CF-13: empty .b3/home refusal + --force pointer refresh with --host codex without .cursor/commands leak
    let prod_cf13 = tmp.path.join("prod-cf13");
    clone_seeded_git_repo(&prod_cf13);
    write_lf(&prod_cf13.join(".b3/home"), "\n");
    let (c_emp, out_emp, err_emp) = run_b3_env(
        &[
            "install",
            "product",
            "--product-root",
            prod_cf13.to_str().unwrap(),
            "--b3-home",
            root_str,
            "--host",
            "codex",
        ],
        None,
        &[("B3_SKIP_CONFIG_INIT", "1")],
        &[],
    );
    assert_eq!(c_emp, 1);
    let combined_emp = format!("{out_emp}\n{err_emp}");
    assert!(
        combined_emp.contains("empty or invalid"),
        "out={combined_emp}"
    );
    assert_eq!(
        run_b3_env(
            &[
                "install",
                "product",
                "--product-root",
                prod_cf13.to_str().unwrap(),
                "--b3-home",
                root_str,
                "--host",
                "codex",
                "--force",
            ],
            None,
            &[("B3_SKIP_CONFIG_INIT", "1")],
            &[],
        )
        .0,
        0
    );
    assert_eq!(
        fs::read_to_string(prod_cf13.join(".b3/home"))
            .unwrap()
            .trim(),
        root_str
    );
    assert!(
        !prod_cf13.join(".cursor/commands").exists(),
        "codex refresh leaked .cursor/commands"
    );
}

#[test]
fn smart_b3_home_auto_discovery() {
    let tmp = TempDirGuard::new("smart-b3-home");

    // 3. Smart B3_HOME auto-discovery when --b3-home is omitted (B3_HOME env, <cwd>/.b3/home, executable ancestors)
    let snap_env = tmp.path.join("b3-snap-env");
    copy_b3_snapshot(&snap_env, true);
    let unrelated_cwd = tmp.path.join("unrelated-cwd");
    fs::create_dir_all(&unrelated_cwd).unwrap();

    // 3a. Via B3_HOME env var
    let uh_env = tmp.path.join("uh-env");
    let (c_ae, out_ae, _) = run_b3_env(
        &[
            "install",
            "cursor",
            "install",
            "--user-home",
            uh_env.to_str().unwrap(),
        ],
        Some(&unrelated_cwd),
        &[
            ("B3_HOME", snap_env.to_str().unwrap()),
            ("B3_SKIP_CONFIG_INIT", "1"),
        ],
        &[],
    );
    assert_eq!(c_ae, 0, "auto B3_HOME env: {out_ae}");
    assert_eq!(
        fs::read_to_string(uh_env.join(".cursor/b3-home"))
            .unwrap()
            .trim(),
        to_forward_path(&snap_env)
    );

    // 3b. Via <cwd>/.b3/home pointer file (B3_HOME unset!)
    let cwd_ptr = tmp.path.join("cwd-with-ptr");
    fs::create_dir_all(cwd_ptr.join(".b3")).unwrap();
    write_lf(
        &cwd_ptr.join(".b3/home"),
        &format!("{}\n", snap_env.display()),
    );
    let uh_ptr = tmp.path.join("uh-ptr");
    let (c_ap, out_ap, _) = run_b3_env(
        &[
            "install",
            "cursor",
            "install",
            "--user-home",
            uh_ptr.to_str().unwrap(),
        ],
        Some(&cwd_ptr),
        &[("B3_SKIP_CONFIG_INIT", "1")],
        &["B3_HOME"],
    );
    assert_eq!(c_ap, 0, "auto .b3/home pointer: {out_ap}");
    assert_eq!(
        fs::read_to_string(uh_ptr.join(".cursor/b3-home"))
            .unwrap()
            .trim(),
        to_forward_path(&snap_env)
    );

    // 3c. Via executable ancestor when B3_HOME is unset and CWD has no .b3/home
    let snap_exe = tmp.path.join("b3-snap-exe");
    copy_b3_snapshot(&snap_exe, true);
    let exe_dir = snap_exe.join("target/debug");
    fs::create_dir_all(&exe_dir).unwrap();
    let exe_name = if cfg!(windows) { "b3.exe" } else { "b3" };
    let copied_bin = exe_dir.join(exe_name);
    fs::copy(b3_bin(), &copied_bin).unwrap();
    let uh_exe = tmp.path.join("uh-exe");
    let exe_out = common::copied_executable_output(
        Command::new(&copied_bin)
            .current_dir(&unrelated_cwd)
            .env_remove("B3_HOME")
            .env("B3_SKIP_CONFIG_INIT", "1")
            .args([
                "install",
                "cursor",
                "install",
                "--user-home",
                uh_exe.to_str().unwrap(),
            ]),
    )
    .expect("run copied b3 binary");
    assert_eq!(
        exe_out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&exe_out.stderr)
    );
    assert_eq!(
        fs::read_to_string(uh_exe.join(".cursor/b3-home"))
            .unwrap()
            .trim(),
        to_forward_path(&snap_exe)
    );
}

#[test]
fn config_personal_and_skip_config_init_lifecycle() {
    let root = repo_root();
    let root_str = root.to_str().unwrap();
    let tmp = TempDirGuard::new("cfg-pers");
    let sync_fx = tmp.path.join("sync-fx");
    copy_b3_snapshot(&sync_fx, true);
    let sync_s = sync_fx.to_str().unwrap();

    // 4. B3_CONFIG_PERSONAL & B3_SKIP_CONFIG_INIT lifecycle across install product, install global, & sync
    let pers = tmp.path.join("home-pers/.b3/config.toml");
    let pers_s = pers.to_str().unwrap();
    let prod_m = tmp.path.join("prod-m");
    clone_seeded_git_repo(&prod_m);
    let prod_ms = prod_m.to_str().unwrap();

    // --dry-run does not create
    assert_eq!(
        run_b3_env(
            &[
                "install",
                "product",
                "--product-root",
                prod_ms,
                "--b3-home",
                root_str,
                "--host",
                "cursor",
                "--dry-run"
            ],
            None,
            &[("B3_CONFIG_PERSONAL", pers_s)],
            &["B3_SKIP_CONFIG_INIT", "B3_CONFIG_PERSONAL"],
        )
        .0,
        0
    );
    assert!(!pers.exists());

    // B3_SKIP_CONFIG_INIT=1 skips creation
    assert_eq!(
        run_b3_env(
            &[
                "install",
                "product",
                "--product-root",
                prod_ms,
                "--b3-home",
                root_str,
                "--host",
                "cursor"
            ],
            None,
            &[("B3_CONFIG_PERSONAL", pers_s), ("B3_SKIP_CONFIG_INIT", "1")],
            &[],
        )
        .0,
        0
    );
    assert!(!pers.exists());

    // Normal install product creates B3_CONFIG_PERSONAL from config/config.example.toml (and NOT inside product/.b3/config.toml)
    assert_eq!(
        run_b3_env(
            &[
                "install",
                "product",
                "--product-root",
                prod_ms,
                "--b3-home",
                root_str,
                "--host",
                "cursor"
            ],
            None,
            &[("B3_CONFIG_PERSONAL", pers_s)],
            &["B3_SKIP_CONFIG_INIT", "B3_CONFIG_PERSONAL"],
        )
        .0,
        0
    );
    let seeded_pers = fs::read_to_string(&pers).unwrap();
    assert!(seeded_pers.contains("[models]") && seeded_pers.contains("[planning]"));
    assert!(!prod_m.join(".b3/config.toml").exists());

    // Custom edit preserved on subsequent install product & b3 sync
    write_lf(&pers, "[models.roles]\nplanning = [\"custom-reasoner\"]\n");
    assert_eq!(
        run_b3_env(
            &[
                "install",
                "product",
                "--product-root",
                prod_ms,
                "--b3-home",
                root_str,
                "--host",
                "cursor"
            ],
            None,
            &[("B3_CONFIG_PERSONAL", pers_s)],
            &["B3_SKIP_CONFIG_INIT", "B3_CONFIG_PERSONAL"],
        )
        .0,
        0
    );
    assert!(fs::read_to_string(&pers)
        .unwrap()
        .contains("custom-reasoner"));

    let sync_pers = tmp.path.join("sync-pers/.b3/config.toml");
    let sync_pers_s = sync_pers.to_str().unwrap();
    assert_eq!(
        run_b3_env(
            &["sync", "--repo-root", sync_s, "--host", "cursor"],
            None,
            &[
                ("B3_CONFIG_PERSONAL", sync_pers_s),
                ("B3_SKIP_CONFIG_INIT", "1")
            ],
            &[],
        )
        .0,
        0
    );
    assert!(!sync_pers.exists());
    // --verify-only does not create
    assert_eq!(
        run_b3_env(
            &[
                "sync",
                "--repo-root",
                sync_s,
                "--host",
                "cursor",
                "--verify-only"
            ],
            None,
            &[("B3_CONFIG_PERSONAL", sync_pers_s)],
            &["B3_SKIP_CONFIG_INIT", "B3_CONFIG_PERSONAL"],
        )
        .0,
        0
    );
    assert!(!sync_pers.exists());
    // Normal sync seeds, then preserves
    assert_eq!(
        run_b3_env(
            &["sync", "--repo-root", sync_s, "--host", "cursor"],
            None,
            &[("B3_CONFIG_PERSONAL", sync_pers_s)],
            &["B3_SKIP_CONFIG_INIT", "B3_CONFIG_PERSONAL"],
        )
        .0,
        0
    );
    assert!(sync_pers.is_file());
    write_lf(
        &sync_pers,
        "[models.roles]\nplanning = [\"keep-sync-custom\"]\n",
    );
    assert_eq!(
        run_b3_env(
            &["sync", "--repo-root", sync_s, "--host", "cursor"],
            None,
            &[("B3_CONFIG_PERSONAL", sync_pers_s)],
            &["B3_SKIP_CONFIG_INIT", "B3_CONFIG_PERSONAL"],
        )
        .0,
        0
    );
    assert!(fs::read_to_string(&sync_pers)
        .unwrap()
        .contains("keep-sync-custom"));

    // install global --host all seeds ~/.b3/config.toml and preserves across update & uninstall
    let uh_gm = tmp.path.join("uh-gm");
    let gm_file = uh_gm.join(".b3/config.toml");
    assert_eq!(
        run_b3_env(
            &[
                "install",
                "global",
                "install",
                "--host",
                "all",
                "--b3-home",
                root_str,
                "--user-home",
                uh_gm.to_str().unwrap()
            ],
            None,
            &[],
            &["B3_SKIP_CONFIG_INIT", "B3_CONFIG_PERSONAL"],
        )
        .0,
        0
    );
    assert!(gm_file.is_file());
    write_lf(&gm_file, "# global personal preference - keep\n");
    assert_eq!(
        run_b3_env(
            &[
                "install",
                "global",
                "update",
                "--host",
                "all",
                "--b3-home",
                root_str,
                "--user-home",
                uh_gm.to_str().unwrap()
            ],
            None,
            &[],
            &["B3_SKIP_CONFIG_INIT", "B3_CONFIG_PERSONAL"],
        )
        .0,
        0
    );
    assert_eq!(
        run_b3_env(
            &[
                "install",
                "global",
                "uninstall",
                "--host",
                "all",
                "--user-home",
                uh_gm.to_str().unwrap()
            ],
            None,
            &[],
            &["B3_SKIP_CONFIG_INIT", "B3_CONFIG_PERSONAL"],
        )
        .0,
        0
    );
    assert!(fs::read_to_string(&gm_file)
        .unwrap()
        .contains("global personal preference - keep"));
}

#[test]
fn b3_home_pointer_rejects_unc_and_reparse_parents() {
    let tmp = TempDirGuard::new("b3-home-sec");
    let decoy_snap = tmp.path.join("b3-decoy");
    copy_b3_snapshot(&decoy_snap, true);

    // Keep executable-ancestor fallback deterministic even with an external
    // CARGO_TARGET_DIR and an ambient home without a B3 install.
    let fallback_snap = tmp.path.join("b3-fallback");
    copy_b3_snapshot(&fallback_snap, true);
    let exe_dir = fallback_snap.join("target/debug");
    fs::create_dir_all(&exe_dir).unwrap();
    let exe_name = if cfg!(windows) { "b3.exe" } else { "b3" };
    let copied_bin = exe_dir.join(exe_name);
    fs::copy(b3_bin(), &copied_bin).unwrap();
    let ambient_home = tmp.path.join("ambient-home");
    fs::create_dir_all(&ambient_home).unwrap();
    let install = |cwd: &Path, user_home: &Path| {
        common::copied_executable_output(
            Command::new(&copied_bin)
                .current_dir(cwd)
                .env_remove("B3_HOME")
                .env("HOME", &ambient_home)
                .env("USERPROFILE", &ambient_home)
                .env("B3_SKIP_CONFIG_INIT", "1")
                .env("B3_STATE_DIR", common::default_test_state_dir())
                .args(["install", "cursor", "install", "--user-home"])
                .arg(user_home),
        )
        .expect("run copied b3 binary")
    };

    // 1. UNC / network paths inside `.b3/home` must be ignored without failing CLI execution.
    for (idx, unc) in ["\\\\127.0.0.1\\share\\b3", "//127.0.0.1/share/b3"]
        .into_iter()
        .enumerate()
    {
        let cwd_unc = tmp.path.join(format!("cwd-unc-{idx}"));
        let uh_unc = tmp.path.join(format!("uh-unc-{idx}"));
        fs::create_dir_all(cwd_unc.join(".b3")).unwrap();
        write_lf(&cwd_unc.join(".b3/home"), &format!("{unc}\n"));
        let out = install(&cwd_unc, &uh_unc);
        assert_eq!(
            out.status.code(),
            Some(0),
            "auto-discovery should fall back cleanly: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let recorded = fs::read_to_string(uh_unc.join(".cursor/b3-home")).unwrap();
        assert_eq!(
            recorded.trim(),
            to_forward_path(&fallback_snap),
            "UNC path from .b3/home must be ignored in favor of the isolated fallback"
        );
    }

    // 2. `.b3` directory being a symlink/junction must ignore `.b3/home` cleanly.
    let target_b3_dir = tmp.path.join("real-dot-b3");
    fs::create_dir_all(&target_b3_dir).unwrap();
    write_lf(
        &target_b3_dir.join("home"),
        &format!("{}\n", decoy_snap.display()),
    );

    let cwd_junc = tmp.path.join("cwd-junc");
    let uh_junc = tmp.path.join("uh-junc");
    fs::create_dir_all(&cwd_junc).unwrap();
    create_dir_link(&cwd_junc.join(".b3"), &target_b3_dir).unwrap();

    let out_j = install(&cwd_junc, &uh_junc);
    assert_eq!(
        out_j.status.code(),
        Some(0),
        "junctioned .b3 fallback failed: {}",
        String::from_utf8_lossy(&out_j.stderr)
    );
    let recorded_j = fs::read_to_string(uh_junc.join(".cursor/b3-home")).unwrap();
    assert_eq!(
        recorded_j.trim(),
        to_forward_path(&fallback_snap),
        "pointer inside reparse .b3 dir must be ignored in favor of the isolated fallback"
    );
}

#[test]
fn antigravity_manifest_upgrades_and_security_guards() {
    let tmp = TempDirGuard::new("ag-manifest-upg");
    let fx = tmp.path.join("b3-fx");
    copy_b3_snapshot(&fx, true);
    let fx_s = fx.to_str().unwrap();
    let manifest = fx.join(".agents/skills.json");

    // 1. Dry-run and verify-only without mutation on fresh checkout
    assert_eq!(
        run_b3_env(
            &[
                "sync",
                "--repo-root",
                fx_s,
                "--host",
                "antigravity",
                "--verify-only"
            ],
            None,
            &[],
            &[],
        )
        .0,
        1
    );
    assert_eq!(
        run_b3_env(
            &[
                "sync",
                "--repo-root",
                fx_s,
                "--host",
                "antigravity",
                "--dry-run"
            ],
            None,
            &[],
            &[],
        )
        .0,
        0
    );
    assert!(
        !manifest.exists(),
        "--dry-run must not create .agents/skills.json"
    );

    // 2. Fresh generation + repeated idempotent sync + verify-only
    assert_eq!(
        run_b3_env(
            &["sync", "--repo-root", fx_s, "--host", "antigravity"],
            None,
            &[("B3_SKIP_CONFIG_INIT", "1")],
            &[],
        )
        .0,
        0
    );
    let initial_raw = fs::read_to_string(&manifest).unwrap();
    assert!(initial_raw.contains("adapters/command-skills"));
    assert_eq!(
        run_b3_env(
            &["sync", "--repo-root", fx_s, "--host", "antigravity"],
            None,
            &[("B3_SKIP_CONFIG_INIT", "1")],
            &[],
        )
        .0,
        0
    );
    assert_eq!(fs::read_to_string(&manifest).unwrap(), initial_raw);
    let (vc0, vout0, _) = run_b3_env(
        &[
            "sync",
            "--repo-root",
            fx_s,
            "--host",
            "antigravity",
            "--verify-only",
        ],
        None,
        &[],
        &[],
    );
    assert_eq!(vc0, 0, "{vout0}");

    // 3. Adding a new canonical skill category upgrades manifest WITHOUT --force
    write_lf(
        &fx.join("skills/devops/ci-check/SKILL.md"),
        "---\nname: ci-check\ndescription: ci check\n---\n# ci\n",
    );
    assert_eq!(
        run_b3_env(
            &["sync", "--repo-root", fx_s, "--host", "antigravity"],
            None,
            &[("B3_SKIP_CONFIG_INIT", "1")],
            &[],
        )
        .0,
        0
    );
    assert!(fs::read_to_string(&manifest)
        .unwrap()
        .contains("skills/devops"));

    // 4. Removing a canonical skill category upgrades manifest WITHOUT --force
    remove_dir_tree_safely(&fx.join("skills/devops")).unwrap();
    assert_eq!(
        run_b3_env(
            &["sync", "--repo-root", fx_s, "--host", "antigravity"],
            None,
            &[("B3_SKIP_CONFIG_INIT", "1")],
            &[],
        )
        .0,
        0
    );
    assert!(!fs::read_to_string(&manifest)
        .unwrap()
        .contains("skills/devops"));

    // 5. B3-looking user-authored manifest & unmanaged manifest (no sidecar) fail safely with OWNERSHIP_UNKNOWN
    let sidecar = fx.join(".agents/.b3-skills-manifest.sha256");
    assert!(sidecar.is_file(), "B3 sync must record manifest sidecar");
    let before_verify_raw = fs::read_to_string(&manifest).unwrap();
    let before_verify_sc = fs::read_to_string(&sidecar).unwrap();
    assert_eq!(
        run_b3_env(
            &[
                "sync",
                "--repo-root",
                fx_s,
                "--host",
                "antigravity",
                "--dry-run"
            ],
            None,
            &[],
            &[],
        )
        .0,
        0
    );
    assert_eq!(fs::read_to_string(&manifest).unwrap(), before_verify_raw);
    assert_eq!(fs::read_to_string(&sidecar).unwrap(), before_verify_sc);

    // 5b. Exact-match user manifest WITHOUT sidecar must NOT be silently adopted (sync + verify-only fail; --force adopts)
    let exact_raw = fs::read_to_string(&manifest).unwrap();
    let orig_sidecar = fs::read_to_string(&sidecar).unwrap();
    fs::remove_file(&sidecar).unwrap();
    write_lf(&manifest, &exact_raw);
    let (c_exact_noside, out_exact_noside, err_exact_noside) = run_b3_env(
        &["sync", "--repo-root", fx_s, "--host", "antigravity"],
        None,
        &[("B3_SKIP_CONFIG_INIT", "1")],
        &[],
    );
    assert_eq!(c_exact_noside, 1);
    assert!(format!("{out_exact_noside}\n{err_exact_noside}").contains("OWNERSHIP_UNKNOWN"));
    assert_eq!(fs::read_to_string(&manifest).unwrap(), exact_raw);
    assert!(!sidecar.exists(), "refused sync must not mint sidecar");
    let (cv_exact_noside, outv_exact_noside, errv_exact_noside) = run_b3_env(
        &[
            "sync",
            "--repo-root",
            fx_s,
            "--host",
            "antigravity",
            "--verify-only",
        ],
        None,
        &[],
        &[],
    );
    assert_eq!(cv_exact_noside, 1);
    assert!(format!("{outv_exact_noside}\n{errv_exact_noside}").contains("OWNERSHIP_UNKNOWN"));
    assert!(!sidecar.exists(), "--verify-only must not create sidecar");
    assert_eq!(
        run_b3_env(
            &[
                "sync",
                "--repo-root",
                fx_s,
                "--host",
                "antigravity",
                "--force"
            ],
            None,
            &[("B3_SKIP_CONFIG_INIT", "1")],
            &[],
        )
        .0,
        0
    );
    assert!(sidecar.is_file());
    assert_eq!(
        run_b3_env(
            &["sync", "--repo-root", fx_s, "--host", "antigravity"],
            None,
            &[("B3_SKIP_CONFIG_INIT", "1")],
            &[],
        )
        .0,
        0
    );
    assert_eq!(
        run_b3_env(
            &[
                "sync",
                "--repo-root",
                fx_s,
                "--host",
                "antigravity",
                "--verify-only"
            ],
            None,
            &[],
            &[],
        )
        .0,
        0
    );

    // 5c. Modified manifest retaining ALL expected entries + added top-level metadata + corrupt sidecar fail BOTH sync & verify-only
    let drifted_manifest = format!(
        "{{\n  \"inherits\": true,\n{}",
        exact_raw.strip_prefix("{\n").unwrap()
    );
    write_lf(&manifest, &drifted_manifest);
    let (c_drift_sync, out_drift_sync, err_drift_sync) = run_b3_env(
        &["sync", "--repo-root", fx_s, "--host", "antigravity"],
        None,
        &[("B3_SKIP_CONFIG_INIT", "1")],
        &[],
    );
    assert_eq!(c_drift_sync, 1);
    assert!(format!("{out_drift_sync}\n{err_drift_sync}").contains("OWNERSHIP_MODIFIED"));
    let (c_drift_ver, out_drift_ver, err_drift_ver) = run_b3_env(
        &[
            "sync",
            "--repo-root",
            fx_s,
            "--host",
            "antigravity",
            "--verify-only",
        ],
        None,
        &[],
        &[],
    );
    assert_eq!(c_drift_ver, 1);
    assert!(format!("{out_drift_ver}\n{err_drift_ver}").contains("OWNERSHIP_MODIFIED"));
    assert_eq!(fs::read_to_string(&manifest).unwrap(), drifted_manifest);

    // Even if sidecar matches drifted top-level metadata manifest, --verify-only still fails on drift without mutating files
    write_lf(
        &sidecar,
        &format!("{}\n", sha256_bytes_hex(drifted_manifest.as_bytes())),
    );
    let (c_drift_ms_ver, out_drift_ms_ver, err_drift_ms_ver) = run_b3_env(
        &[
            "sync",
            "--repo-root",
            fx_s,
            "--host",
            "antigravity",
            "--verify-only",
        ],
        None,
        &[],
        &[],
    );
    assert_eq!(c_drift_ms_ver, 1);
    assert!(format!("{out_drift_ms_ver}\n{err_drift_ms_ver}").contains("drifted"));
    assert_eq!(fs::read_to_string(&manifest).unwrap(), drifted_manifest);

    // Corrupt sidecar with canonical manifest fails both normal sync and --verify-only without mutating files
    write_lf(&manifest, &exact_raw);
    write_lf(&sidecar, "not-a-valid-sha256\n");
    assert_eq!(
        run_b3_env(
            &["sync", "--repo-root", fx_s, "--host", "antigravity"],
            None,
            &[("B3_SKIP_CONFIG_INIT", "1")],
            &[],
        )
        .0,
        1
    );
    assert_eq!(
        run_b3_env(
            &[
                "sync",
                "--repo-root",
                fx_s,
                "--host",
                "antigravity",
                "--verify-only"
            ],
            None,
            &[],
            &[],
        )
        .0,
        1
    );
    assert_eq!(
        fs::read_to_string(&sidecar).unwrap(),
        "not-a-valid-sha256\n"
    );

    // Restoring original valid sidecar makes both --verify-only and normal sync pass again
    write_lf(&sidecar, &orig_sidecar);
    assert_eq!(
        run_b3_env(
            &[
                "sync",
                "--repo-root",
                fx_s,
                "--host",
                "antigravity",
                "--verify-only"
            ],
            None,
            &[],
            &[],
        )
        .0,
        0
    );

    // Modified generated manifest (sidecar mismatch) -> refused with OWNERSHIP_MODIFIED and preserved
    write_lf(
        &manifest,
        "{\n  \"entries\": [\n    { \"path\": \"skills/engineering\" }\n  ]\n}\n",
    );
    let (c_mod, out_mod, err_mod) = run_b3_env(
        &["sync", "--repo-root", fx_s, "--host", "antigravity"],
        None,
        &[("B3_SKIP_CONFIG_INIT", "1")],
        &[],
    );
    assert_eq!(c_mod, 1);
    assert!(format!("{out_mod}\n{err_mod}").contains("OWNERSHIP_MODIFIED"));
    assert!(!fs::read_to_string(&manifest)
        .unwrap()
        .contains("skills/backend"));

    // B3-looking user-authored manifest without sidecar (e.g. skills/internal) -> refused with OWNERSHIP_UNKNOWN
    fs::remove_file(&sidecar).unwrap();
    write_lf(
        &manifest,
        "{\n  \"entries\": [\n    { \"path\": \"skills/internal\" }\n  ]\n}\n",
    );
    let (c_unk, out_unk, err_unk) = run_b3_env(
        &["sync", "--repo-root", fx_s, "--host", "antigravity"],
        None,
        &[("B3_SKIP_CONFIG_INIT", "1")],
        &[],
    );
    assert_eq!(c_unk, 1);
    assert!(format!("{out_unk}\n{err_unk}").contains("OWNERSHIP_UNKNOWN"));
    assert!(fs::read_to_string(&manifest)
        .unwrap()
        .contains("skills/internal"));

    // Explicit --force overwrites and restores sidecar
    assert_eq!(
        run_b3_env(
            &[
                "sync",
                "--repo-root",
                fx_s,
                "--host",
                "antigravity",
                "--force"
            ],
            None,
            &[("B3_SKIP_CONFIG_INIT", "1")],
            &[],
        )
        .0,
        0
    );
    assert!(fs::read_to_string(&manifest)
        .unwrap()
        .contains("skills/backend"));
    assert!(sidecar.is_file());

    // 6. Customized user manifest refused WITHOUT --force, overwritten WITH --force
    write_lf(
        &manifest,
        "{\n  \"entries\": [\n    { \"path\": \"skills/engineering\" },\n    { \"path\": \"custom/my-skills\" }\n  ]\n}\n",
    );
    assert_eq!(
        run_b3_env(
            &["sync", "--repo-root", fx_s, "--host", "antigravity"],
            None,
            &[("B3_SKIP_CONFIG_INIT", "1")],
            &[],
        )
        .0,
        1
    );
    assert!(fs::read_to_string(&manifest)
        .unwrap()
        .contains("custom/my-skills"));
    assert_eq!(
        run_b3_env(
            &[
                "sync",
                "--repo-root",
                fx_s,
                "--host",
                "antigravity",
                "--force"
            ],
            None,
            &[("B3_SKIP_CONFIG_INIT", "1")],
            &[],
        )
        .0,
        0
    );

    // 7. Duplicate JSON keys & unsafe traversal paths rejected by --verify-only and refused without --force
    for bad in [
        "{\"entries\":[{\"path\":\"skills/engineering\"}],\"entries\":[{\"path\":\"skills/backend\"}]}",
        "{\"entries\":[{\"path\":\"skills/engineering\",\"path\":\"skills/backend\"}]}",
        "{\"entries\":[{\"path\":\"../outside\"}]}",
    ] {
        write_lf(&manifest, bad);
        assert_eq!(
            run_b3_env(
                &["sync", "--repo-root", fx_s, "--host", "antigravity", "--verify-only"],
                None,
                &[],
                &[],
            )
            .0,
            1
        );
        assert_eq!(
            run_b3_env(
                &["sync", "--repo-root", fx_s, "--host", "antigravity"],
                None,
                &[("B3_SKIP_CONFIG_INIT", "1")],
                &[],
            )
            .0,
            1
        );
    }

    // 8. Symlink/junction .agents/skills.json refused even with --force
    let decoy_file = tmp.path.join("decoy-skills");
    fs::create_dir_all(&decoy_file).unwrap();
    fs::remove_file(&manifest).unwrap();
    create_dir_link(&manifest, &decoy_file).unwrap();
    assert_eq!(
        run_b3_env(
            &[
                "sync",
                "--repo-root",
                fx_s,
                "--host",
                "antigravity",
                "--force"
            ],
            None,
            &[("B3_SKIP_CONFIG_INIT", "1")],
            &[],
        )
        .0,
        1
    );
}

#[test]
fn config_toml_initializes_on_install_and_sync_with_gitignore() {
    let root = repo_root();
    let root_str = root.to_str().unwrap();
    let tmp = TempDirGuard::new("toml-init-gi");

    // 1. When ~/.b3/config.toml does NOT exist:
    //    `b3 install global`, `b3 install product`, and `b3 sync` initialize config.toml.
    let uh = tmp.path.join("user-home");
    let new_cfg = uh.join(".b3/config.toml");

    // 1a. `b3 install global install --host all`
    let (cg, out_g, err_g) = run_b3_env(
        &[
            "install",
            "global",
            "install",
            "--host",
            "all",
            "--b3-home",
            root_str,
            "--user-home",
            uh.to_str().unwrap(),
        ],
        None,
        &[],
        &["B3_SKIP_CONFIG_INIT", "B3_CONFIG_PERSONAL"],
    );
    assert_eq!(cg, 0, "{out_g}\n{err_g}");
    assert!(
        out_g.contains("created from example"),
        "install global must initialize config.toml: {out_g}"
    );
    assert!(new_cfg.is_file(), "must create config.toml");

    // 1b. `b3 install product` + check .gitignore ignores `.b3/config.toml` and `.b3/pr-feedback/`
    //     while leaving `.b3/policy.toml` and `.b3/home` trackable (`!check-ignore`)
    let alt_cfg = tmp.path.join("alt-home/.b3/config.toml");
    let prod = tmp.path.join("prod");
    clone_seeded_git_repo(&prod);
    let (cp, out_p, err_p) = run_b3_env(
        &[
            "install",
            "product",
            "--product-root",
            prod.to_str().unwrap(),
            "--b3-home",
            root_str,
            "--host",
            "cursor",
        ],
        None,
        &[("B3_CONFIG_PERSONAL", alt_cfg.to_str().unwrap())],
        &["B3_SKIP_CONFIG_INIT"],
    );
    assert_eq!(cp, 0, "{out_p}\n{err_p}");
    assert!(
        alt_cfg.is_file(),
        "install product must initialize B3_CONFIG_PERSONAL"
    );

    for ignored_path in [".b3/config.toml", ".b3/pr-feedback/x"] {
        let st = Command::new("git")
            .arg("-C")
            .arg(&prod)
            .args(["check-ignore", "-q", ignored_path])
            .status()
            .expect("git check-ignore");
        assert!(st.success(), "{ignored_path} must be gitignored");
    }
    for trackable_path in [".b3/policy.toml", ".b3/home"] {
        let st = Command::new("git")
            .arg("-C")
            .arg(&prod)
            .args(["check-ignore", "-q", trackable_path])
            .status()
            .expect("git check-ignore");
        assert!(
            !st.success(),
            "{trackable_path} must remain trackable (not gitignored)"
        );
    }

    // 1c. `b3 sync`
    let sync_cfg = tmp.path.join("sync-home/.b3/config.toml");
    let sync_fx = tmp.path.join("sync-fx");
    copy_b3_snapshot(&sync_fx, true);
    let (cs, out_s, err_s) = run_b3_env(
        &[
            "sync",
            "--repo-root",
            sync_fx.to_str().unwrap(),
            "--host",
            "antigravity",
        ],
        None,
        &[("B3_CONFIG_PERSONAL", sync_cfg.to_str().unwrap())],
        &["B3_SKIP_CONFIG_INIT"],
    );
    assert_eq!(cs, 0, "{out_s}\n{err_s}");
    assert!(sync_cfg.is_file(), "b3 sync must create config.toml");
}

#[test]
fn installer_and_sync_refuse_r006_symlink_and_junction_escapes() {
    let tmp = TempDirGuard::new("r006-install-sync");
    let b3_home = tmp.path.join("b3-home");
    copy_b3_snapshot(&b3_home, false);
    let ext_dir = tmp.path.join("outside");
    fs::create_dir_all(&ext_dir).unwrap();
    write_lf(&ext_dir.join("sentinel.txt"), "untouched\n");

    let bad_prod = tmp.path.join("prod-agents-junc");
    clone_seeded_git_repo(&bad_prod);
    create_dir_link(&bad_prod.join(".agents"), &ext_dir).unwrap();
    let (bc, bout, berr) = run_b3(&[
        "install",
        "product",
        "--product-root",
        bad_prod.to_str().unwrap(),
        "--b3-home",
        b3_home.to_str().unwrap(),
        "--host",
        "codex",
    ]);
    assert_ne!(
        bc, 0,
        "symlink/junction .agents must be refused: {bout}\n{berr}"
    );
    assert_eq!(
        fs::read_to_string(ext_dir.join("sentinel.txt")).unwrap(),
        "untouched\n"
    );

    let file_link_prod = tmp.path.join("prod-gi-link");
    clone_seeded_git_repo(&file_link_prod);
    let _ = fs::remove_file(file_link_prod.join(".gitignore"));
    let ext_gi = ext_dir.join("external_gi");
    write_lf(&ext_gi, "preserve-me\n");
    let link_gi = file_link_prod.join(".gitignore");
    let created_file_link = {
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&ext_gi, &link_gi).is_ok()
        }
        #[cfg(windows)]
        {
            std::os::windows::fs::symlink_file(&ext_gi, &link_gi).is_ok()
        }
    };
    if created_file_link {
        let (fc, fout, ferr) = run_b3(&[
            "install",
            "product",
            "--product-root",
            file_link_prod.to_str().unwrap(),
            "--b3-home",
            b3_home.to_str().unwrap(),
            "--host",
            "cursor",
        ]);
        assert_ne!(fc, 0, "symlink .gitignore must be refused: {fout}\n{ferr}");
        assert_eq!(fs::read_to_string(&ext_gi).unwrap(), "preserve-me\n");
    }

    let sync_repo = tmp.path.join("sync-agents-junc");
    copy_b3_snapshot(&sync_repo, true);
    create_dir_link(&sync_repo.join(".agents"), &ext_dir).unwrap();
    let (sc, sout, serr) = run_b3(&[
        "sync",
        "--repo-root",
        sync_repo.to_str().unwrap(),
        "--host",
        "antigravity",
    ]);
    assert_ne!(
        sc, 0,
        "junctioned .agents must be refused by sync: {sout}\n{serr}"
    );
    assert!(!ext_dir.join("skills.json").exists());
}

#[test]
fn global_uninstall_cli_without_b3_home_and_sync_json_manifest() {
    let tmp = TempDirGuard::new("adp-global-uninst");
    let home = tmp.path.join("home");
    let missing_b3_home = tmp.path.join("deleted_b3_home");
    fs::create_dir_all(&home).unwrap();

    // BUG-01: global uninstall works even when --b3-home does not exist.
    let (uc, uo, ue) = run_b3_env(
        &[
            "install",
            "global",
            "--action",
            "uninstall",
            "--host",
            "all",
            "--user-home",
            home.to_str().unwrap(),
            "--b3-home",
            missing_b3_home.to_str().unwrap(),
        ],
        None,
        &[
            ("HOME", home.to_str().unwrap()),
            ("USERPROFILE", home.to_str().unwrap()),
        ],
        &["B3_HOME"],
    );
    assert_eq!(
        uc, 0,
        "global uninstall should succeed without B3_HOME: {uo}\n{ue}"
    );

    // SEC-05: antigravity sync emits valid parsed JSON in .agents/skills.json.
    let sync_repo = tmp.path.join("sync-json");
    copy_b3_snapshot(&sync_repo, true);
    let (sc, so, se) = run_b3(&[
        "sync",
        "--repo-root",
        sync_repo.to_str().unwrap(),
        "--host",
        "antigravity",
    ]);
    assert_eq!(sc, 0, "sync antigravity failed: {so}\n{se}");
    let manifest_raw = fs::read_to_string(sync_repo.join(".agents/skills.json")).unwrap();
    let parsed = parse_json(&manifest_raw).expect("valid JSON in .agents/skills.json");
    assert!(parsed
        .get("entries")
        .and_then(JsonValue::as_array)
        .is_some());
}

fn run_sync_repo(fx: &Path, host: &str, extra: &[&str]) -> (i32, String, String) {
    let fx_s = fx.to_str().unwrap();
    let mut args = vec!["sync", "--repo-root", fx_s, "--host", host];
    args.extend(extra.iter().copied());
    run_b3_env(&args, None, &[("B3_SKIP_CONFIG_INIT", "1")], &[])
}

#[test]
fn sync_prunes_stale_b3_skill_junction_and_preserves_custom_non_link_skill_dir() {
    let tmp = TempDirGuard::new("sync-stale-custom");
    let fx = tmp.path.join("sync-repo");
    copy_b3_snapshot(&fx, true);

    // 1. Simulate a B3-owned skill (ef-core) present before removal, then sync Codex flat skill index.
    let stale_src = fx.join("skills/backend/ef-core");
    write_lf(
        &stale_src.join("SKILL.md"),
        "---\nname: ef-core\ndescription: \"legacy test skill\"\n---\n# legacy\n",
    );
    let (c_init, out_init, err_init) = run_sync_repo(&fx, "codex", &[]);
    assert_eq!(
        c_init, 0,
        "initial codex sync failed: {out_init}\n{err_init}"
    );

    let stale_junc = fx.join(".agents/skills/ef-core");
    assert!(
        b3::fs::is_reparse_or_symlink(&stale_junc),
        "expected B3-owned skill junction at {}",
        stale_junc.display()
    );
    assert!(stale_junc.join("SKILL.md").is_file());

    // 2. Delete the canonical skill directory so the junction becomes stale/dangling.
    //    Before re-syncing, --verify-only must fail closed on the stale/dangling junction.
    remove_dir_tree_safely(&stale_src).unwrap();
    let (c_pre_ver, out_pre_ver, err_pre_ver) = run_sync_repo(&fx, "codex", &["--verify-only"]);
    assert_eq!(
        c_pre_ver, 1,
        "codex --verify-only must fail closed when stale B3 skill junction remains: {out_pre_ver}\n{err_pre_ver}"
    );
    let (c_prune, out_prune, err_prune) = run_sync_repo(&fx, "codex", &[]);
    assert_eq!(
        c_prune, 0,
        "codex sync after skill removal failed: {out_prune}\n{err_prune}"
    );
    assert!(
        !b3::adapters::common::path_exists_or_link(&stale_junc),
        "b3 sync must remove stale B3-owned skill junction at {}",
        stale_junc.display()
    );
    assert_eq!(run_sync_repo(&fx, "codex", &["--verify-only"]).0, 0);
    // Repeated sync is safe/idempotent
    assert_eq!(run_sync_repo(&fx, "codex", &[]).0, 0);
    assert!(fx.join(".agents/skills/dotnet-backend/SKILL.md").is_file());
    assert!(fx.join(".agents/skills/threejs/SKILL.md").is_file());
    assert!(fx
        .join(".agents/skills/react-components/SKILL.md")
        .is_file());

    // 2b. Verify identical retire -> fail-closed --verify-only -> prune -> pass cycle for Claude flat index.
    let stale_claude_src = fx.join("skills/frontend/react-hooks");
    write_lf(
        &stale_claude_src.join("SKILL.md"),
        "---\nname: react-hooks\ndescription: \"retired skill test\"\n---\n# retired\n",
    );
    assert_eq!(run_sync_repo(&fx, "claude", &[]).0, 0);
    let stale_claude_junc = fx.join(".claude/skills/react-hooks");
    assert!(b3::fs::is_reparse_or_symlink(&stale_claude_junc));
    remove_dir_tree_safely(&stale_claude_src).unwrap();
    assert_eq!(
        run_sync_repo(&fx, "claude", &["--verify-only"]).0,
        1,
        "claude --verify-only must fail closed when stale B3 skill junction remains"
    );
    assert_eq!(run_sync_repo(&fx, "claude", &[]).0, 0);
    assert!(!b3::adapters::common::path_exists_or_link(
        &stale_claude_junc
    ));
    assert_eq!(run_sync_repo(&fx, "claude", &["--verify-only"]).0, 0);

    // 3. A user-authored non-link custom skill directory must NEVER be deleted by b3 sync (even with --force).
    let custom_skill_md = fx.join(".agents/skills/my-custom-skill/SKILL.md");
    write_lf(
        &custom_skill_md,
        "---\nname: my-custom-skill\ndescription: \"user-authored custom skill\"\n---\n# custom\n",
    );
    for extra in [&[][..], &["--force"][..]] {
        let (c_refuse, out_refuse, err_refuse) = run_sync_repo(&fx, "codex", extra);
        assert_eq!(
            c_refuse, 1,
            "sync must refuse when non-link custom skill dir exists ({extra:?}): {out_refuse}\n{err_refuse}"
        );
        let combined = format!("{out_refuse}\n{err_refuse}");
        assert!(
            combined.contains("refusing to replace"),
            "expected 'refusing to replace', got: {combined}"
        );
        assert!(
            custom_skill_md.is_file(),
            "user-authored custom skill dir must be preserved"
        );
    }
}

#[test]
fn global_install_materializes_host_models_from_config_toml() {
    let tmp = TempDirGuard::new("host-model-mat");
    let fx = tmp.path.join("b3-fx");
    copy_b3_snapshot(&fx, true);
    let user_home = tmp.path.join("home");
    let cfg_path = user_home.join(".b3").join("config.toml");
    write_lf(
        &cfg_path,
        r#"[models.tiers]
economy = "flash_lite"
balanced = "flash"
advanced = "pro"

[models.hosts.cursor]
economy = "cursor-fast"
balanced = "cursor-balanced"
advanced = "cursor-deep"

[models.hosts.cursor.roles]
reviewer = ["cursor-custom-reviewer"]
"#,
    );

    let fx_s = fx.to_str().unwrap();
    let uh_s = user_home.to_str().unwrap();

    // 1. Project config inside B3_HOME and transient env overrides must NOT leak into global agents.
    write_lf(
        &fx.join(".b3").join("config.toml"),
        r#"[models.tiers]
economy = "project-leaked-eco"
balanced = "project-leaked-bal"
advanced = "project-leaked-adv"
"#,
    );

    // Install cursor and antigravity using isolated user_home config.toml with B3_MODEL_ROUTING=native set
    let (c_cur, out_cur, err_cur) = run_b3_env(
        &["install", "cursor", "--b3-home", fx_s, "--user-home", uh_s],
        None,
        &[("B3_MODEL_ROUTING", "native")],
        &["B3_CONFIG_PERSONAL", "B3_HOME"],
    );
    assert_eq!(c_cur, 0, "cursor install failed: {out_cur}\n{err_cur}");

    let (c_ag, out_ag, err_ag) = run_b3_env(
        &[
            "install",
            "antigravity",
            "--b3-home",
            fx_s,
            "--user-home",
            uh_s,
        ],
        None,
        &[("B3_MODEL_ROUTING", "native")],
        &["B3_CONFIG_PERSONAL", "B3_HOME"],
    );
    assert_eq!(c_ag, 0, "antigravity install failed: {out_ag}\n{err_ag}");

    // Cursor: single-model role override is materialized; multi-model adaptive role (fixer) keeps inherit;
    // single-tier security-reviewer gets host advanced tier (JSON/YAML-quoted).
    let cur_rev = fs::read_to_string(user_home.join(".cursor/agents/b3-reviewer.md")).unwrap();
    assert!(
        cur_rev
            .lines()
            .any(|l| l.trim() == r#"model: "cursor-custom-reviewer""#),
        "expected quoted cursor-custom-reviewer in b3-reviewer.md:\n{cur_rev}"
    );
    let cur_fix = fs::read_to_string(user_home.join(".cursor/agents/b3-fixer.md")).unwrap();
    assert!(
        cur_fix.lines().any(|l| l.trim() == "model: inherit"),
        "expected multi-model adaptive b3-fixer.md to keep model: inherit:\n{cur_fix}"
    );
    let cur_sec =
        fs::read_to_string(user_home.join(".cursor/agents/b3-security-reviewer.md")).unwrap();
    assert!(
        cur_sec
            .lines()
            .any(|l| l.trim() == r#"model: "cursor-deep""#),
        "expected quoted cursor-deep in b3-security-reviewer.md:\n{cur_sec}"
    );

    // Running `b3 config get --route ... --inherit` reports the conflict and NEVER rewrites materialized agent files
    let (c_inh_cur, out_inh_cur, err_inh_cur) = run_b3_env(
        &[
            "config",
            "get",
            "--route",
            "security_reviewer",
            "--host",
            "cursor",
            "--inherit",
            "--json",
            "--user-home",
            uh_s,
        ],
        None,
        &[],
        &["B3_CONFIG_PERSONAL", "B3_HOME"],
    );
    assert_eq!(c_inh_cur, 0, "{out_inh_cur}\n{err_inh_cur}");
    assert!(
        out_inh_cur.contains("cursor-deep") && out_inh_cur.contains("CAPABILITY_WARNING"),
        "expected static-model conflict warning on cursor: {out_inh_cur}"
    );
    assert_eq!(
        fs::read_to_string(user_home.join(".cursor/agents/b3-security-reviewer.md")).unwrap(),
        cur_sec,
        "--inherit must never rewrite materialized cursor agent files at runtime"
    );

    // Antigravity: multi-model adaptive reviewer omits model:, single-tier security-reviewer gets "pro"
    let ag_agents_dir = user_home.join(".gemini/config/plugins/b3-harness/agents");
    let ag_rev = fs::read_to_string(ag_agents_dir.join("b3-reviewer.md")).unwrap();
    assert!(
        !ag_rev.lines().any(|l| l.starts_with("model:")),
        "expected multi-model adaptive antigravity b3-reviewer.md to omit model:\n{ag_rev}"
    );
    let ag_sec = fs::read_to_string(ag_agents_dir.join("b3-security-reviewer.md")).unwrap();
    assert!(
        ag_sec.lines().any(|l| l.trim() == r#"model: "pro""#),
        "expected model: \"pro\" in antigravity b3-security-reviewer.md:\n{ag_sec}"
    );

    // Verify succeeds for both hosts with materialized models
    assert_eq!(
        run_b3_env(
            &[
                "install",
                "cursor",
                "verify",
                "--b3-home",
                fx_s,
                "--user-home",
                uh_s,
            ],
            None,
            &[],
            &["B3_CONFIG_PERSONAL", "B3_HOME"],
        )
        .0,
        0
    );
    assert_eq!(
        run_b3_env(
            &[
                "install",
                "antigravity",
                "verify",
                "--b3-home",
                fx_s,
                "--user-home",
                uh_s,
            ],
            None,
            &[],
            &["B3_CONFIG_PERSONAL", "B3_HOME"],
        )
        .0,
        0
    );

    // 2. Updating config.toml and running `update` refreshes materialized models cleanly
    write_lf(
        &cfg_path,
        r#"[models.hosts.cursor.roles]
reviewer = ["cursor-v2-reviewer"]
"#,
    );
    let (c_upd, out_upd, err_upd) = run_b3_env(
        &[
            "install",
            "cursor",
            "update",
            "--b3-home",
            fx_s,
            "--user-home",
            uh_s,
        ],
        None,
        &[],
        &["B3_CONFIG_PERSONAL", "B3_HOME"],
    );
    assert_eq!(c_upd, 0, "cursor update failed: {out_upd}\n{err_upd}");
    let cur_rev_v2 = fs::read_to_string(user_home.join(".cursor/agents/b3-reviewer.md")).unwrap();
    assert!(
        cur_rev_v2
            .lines()
            .any(|l| l.trim() == r#"model: "cursor-v2-reviewer""#),
        "expected cursor-v2-reviewer after update:\n{cur_rev_v2}"
    );
    // Unconfigured security-reviewer reverts to model: inherit
    let cur_sec_v2 =
        fs::read_to_string(user_home.join(".cursor/agents/b3-security-reviewer.md")).unwrap();
    assert!(
        cur_sec_v2.lines().any(|l| l.trim() == "model: inherit"),
        "expected model: inherit after clearing tier override:\n{cur_sec_v2}"
    );

    // 3. YAML-unsafe model strings (reserved words, hex/bin ints, colons, brackets) are JSON-quoted in both hosts,
    //    and routing = "fixed" materializes multi-tier roles to their configured first entry.
    write_lf(
        &cfg_path,
        r#"[models]
routing = "fixed"

[models.hosts.cursor.roles]
reviewer = ["vendor: model"]
fixer = ["0x10"]

[models.hosts.antigravity.roles]
reviewer = ["0b10"]
fixer = ["[fast, deep]"]
"#,
    );
    assert_eq!(
        run_b3_env(
            &[
                "install",
                "cursor",
                "update",
                "--b3-home",
                fx_s,
                "--user-home",
                uh_s,
            ],
            None,
            &[],
            &["B3_CONFIG_PERSONAL", "B3_HOME"],
        )
        .0,
        0
    );
    assert_eq!(
        run_b3_env(
            &[
                "install",
                "antigravity",
                "update",
                "--b3-home",
                fx_s,
                "--user-home",
                uh_s,
            ],
            None,
            &[],
            &["B3_CONFIG_PERSONAL", "B3_HOME"],
        )
        .0,
        0
    );
    let cur_rev_q = fs::read_to_string(user_home.join(".cursor/agents/b3-reviewer.md")).unwrap();
    assert!(
        cur_rev_q
            .lines()
            .any(|l| l.trim() == r#"model: "vendor: model""#),
        "expected quoted YAML scalar in cursor b3-reviewer.md:\n{cur_rev_q}"
    );
    let cur_fix_q = fs::read_to_string(user_home.join(".cursor/agents/b3-fixer.md")).unwrap();
    assert!(
        cur_fix_q.lines().any(|l| l.trim() == r#"model: "0x10""#),
        "expected quoted YAML scalar in cursor b3-fixer.md:\n{cur_fix_q}"
    );
    let ag_rev_q = fs::read_to_string(ag_agents_dir.join("b3-reviewer.md")).unwrap();
    assert!(
        ag_rev_q.lines().any(|l| l.trim() == r#"model: "0b10""#),
        "expected quoted YAML scalar in antigravity b3-reviewer.md:\n{ag_rev_q}"
    );
    let ag_fix_q = fs::read_to_string(ag_agents_dir.join("b3-fixer.md")).unwrap();
    assert!(
        ag_fix_q
            .lines()
            .any(|l| l.trim() == r#"model: "[fast, deep]""#),
        "expected quoted YAML scalar in antigravity b3-fixer.md:\n{ag_fix_q}"
    );
}

#[test]
fn sync_verify_only_and_dry_run_refuse_symlink_and_junction_parents() {
    let tmp = TempDirGuard::new("sync-parent-link");
    for (host, parent_dir) in [
        ("codex", ".agents"),
        ("claude", ".claude"),
        ("cursor", ".cursor"),
    ] {
        let fx = tmp.path.join(format!("fx-{host}"));
        copy_b3_snapshot(&fx, true);

        let (c_init, out_init, err_init) = run_sync_repo(&fx, host, &[]);
        assert_eq!(
            c_init, 0,
            "{host} initial sync failed: {out_init}\n{err_init}"
        );
        let (c_ver, out_ver, err_ver) = run_sync_repo(&fx, host, &["--verify-only"]);
        assert_eq!(
            c_ver, 0,
            "{host} baseline verify failed: {out_ver}\n{err_ver}"
        );

        let host_parent = fx.join(parent_dir);
        let ext_dir = tmp.path.join(format!("ext-{host}"));
        fs::rename(&host_parent, &ext_dir).expect("move host parent outside repo");
        write_lf(&ext_dir.join("sentinel.txt"), "untouched\n");
        create_dir_link(&host_parent, &ext_dir).expect("create parent link");

        for extra_args in [
            &["--verify-only"][..],
            &["--dry-run"][..],
            &["--dry-run", "--force"][..],
            &[][..],
        ] {
            let (code, out, err) = run_sync_repo(&fx, host, extra_args);
            assert_ne!(
                code, 0,
                "{host} sync {extra_args:?} must refuse link parent {parent_dir}: {out}\n{err}",
            );
            let combined = format!("{out}\n{err}");
            assert!(
                combined.contains("refusing to traverse link directory"),
                "{host} {extra_args:?} unexpected error: {combined}",
            );
            assert_eq!(
                fs::read_to_string(ext_dir.join("sentinel.txt")).unwrap(),
                "untouched\n"
            );
        }

        b3::adapters::common::remove_link_only(&host_parent).expect("remove parent link");
        write_lf(&host_parent, "not-a-dir\n");
        for flag in ["--verify-only", "--dry-run"] {
            let (code, out, err) = run_sync_repo(&fx, host, &[flag]);
            assert_ne!(
                code, 0,
                "{host} {flag} must refuse non-dir parent {parent_dir}: {out}\n{err}"
            );
            let combined = format!("{out}\n{err}");
            assert!(
                combined.contains("existing non-directory path blocks"),
                "{host} {flag} unexpected error: {combined}"
            );
        }
    }
}

#[test]
fn sync_flat_skill_index_preserves_non_link_content_and_fails_closed_on_invalid_links() {
    let tmp = TempDirGuard::new("sync-flat-links");
    for (host, skills_rel) in [("codex", ".agents/skills"), ("claude", ".claude/skills")] {
        let fx = tmp.path.join(format!("fx-{host}"));
        copy_b3_snapshot(&fx, true);
        let dest_root = fx.join(skills_rel);

        // 1. Non-link regular file and directory inside dest_root fail closed and are preserved.
        let user_note = dest_root.join("user-note.txt");
        write_lf(&user_note, "keep-note\n");
        let user_skill = dest_root.join("user-custom/SKILL.md");
        write_lf(
            &user_skill,
            "---\nname: user-custom\ndescription: custom\n---\n# custom\n",
        );

        for extra_args in [&[][..], &["--force"][..], &["--dry-run"][..]] {
            let (code, out, err) = run_sync_repo(&fx, host, extra_args);
            assert_ne!(
                code, 0,
                "{host} sync {extra_args:?} must refuse non-link content: {out}\n{err}",
            );
            let combined = format!("{out}\n{err}");
            assert!(
                combined.contains("existing non-link content in")
                    && combined.contains("refusing to replace:"),
                "{host} {extra_args:?} unexpected error: {combined}",
            );
            assert_eq!(fs::read_to_string(&user_note).unwrap(), "keep-note\n");
            assert!(user_skill.is_file());
        }
        assert_eq!(run_sync_repo(&fx, host, &["--verify-only"]).0, 1);
        assert_eq!(fs::read_to_string(&user_note).unwrap(), "keep-note\n");

        remove_dir_tree_safely(&dest_root).unwrap();

        // 2. Link at dest_root itself fails closed without --force, dry-run --force stays non-mutating,
        //    and --force safely unlinks without deleting target contents.
        let ext_target = tmp.path.join(format!("ext-{host}"));
        fs::create_dir_all(&ext_target).unwrap();
        write_lf(&ext_target.join("sentinel.txt"), "untouched\n");
        create_dir_link(&dest_root, &ext_target).unwrap();

        for flag in ["--verify-only", "--dry-run"] {
            assert_eq!(
                run_sync_repo(&fx, host, &[flag]).0,
                1,
                "{host} {flag} must fail when {skills_rel} is a link"
            );
        }
        assert_eq!(run_sync_repo(&fx, host, &[]).0, 1);
        let (c_dr_f, out_dr_f, err_dr_f) = run_sync_repo(&fx, host, &["--dry-run", "--force"]);
        assert_eq!(
            c_dr_f, 0,
            "{host} --dry-run --force failed: {out_dr_f}\n{err_dr_f}"
        );
        assert!(out_dr_f.contains("dry-run: remove existing link"));
        assert!(b3::fs::is_reparse_or_symlink(&dest_root));
        assert_eq!(
            fs::read_to_string(ext_target.join("sentinel.txt")).unwrap(),
            "untouched\n"
        );

        let (c_force, out_force, err_force) = run_sync_repo(&fx, host, &["--force"]);
        assert_eq!(
            c_force, 0,
            "{host} --force sync failed: {out_force}\n{err_force}"
        );
        assert!(!b3::fs::is_reparse_or_symlink(&dest_root));
        assert_eq!(
            fs::read_to_string(ext_target.join("sentinel.txt")).unwrap(),
            "untouched\n"
        );
        assert_eq!(run_sync_repo(&fx, host, &["--verify-only"]).0, 0);

        // 3a. Unlisted external/user-owned link fails closed without deleting link or target content.
        let user_link = dest_root.join("user-linked-skill");
        create_dir_link(&user_link, &ext_target).unwrap();
        assert_eq!(run_sync_repo(&fx, host, &["--verify-only"]).0, 1);
        for extra_args in [&[][..], &["--force"][..], &["--dry-run"][..]] {
            let (c_ext, out_ext, err_ext) = run_sync_repo(&fx, host, extra_args);
            assert_ne!(
                c_ext, 0,
                "{host} sync {extra_args:?} must refuse unmanaged external link: {out_ext}\n{err_ext}",
            );
            let combined = format!("{out_ext}\n{err_ext}");
            assert!(
                combined.contains("OWNERSHIP_UNKNOWN:") && combined.contains("refusing to remove:"),
                "{host} {extra_args:?} unexpected error: {combined}",
            );
            assert!(b3::adapters::common::path_exists_or_link(&user_link));
            assert_eq!(
                fs::read_to_string(ext_target.join("sentinel.txt")).unwrap(),
                "untouched\n"
            );
        }
        b3::adapters::common::remove_link_only(&user_link).unwrap();

        // 3a-bis. Unlisted link traversing an intermediate link under fx/skills fails closed.
        let nested_ext = ext_target.join("nested-user-skill");
        fs::create_dir_all(&nested_ext).unwrap();
        let mid_link = fx.join("skills/linked-out");
        create_dir_link(&mid_link, &ext_target).unwrap();
        let via_mid_link = dest_root.join("user-via-intermediate");
        create_dir_link(&via_mid_link, &mid_link.join("nested-user-skill")).unwrap();
        assert_eq!(run_sync_repo(&fx, host, &["--verify-only"]).0, 1);
        for extra_args in [&[][..], &["--force"][..], &["--dry-run"][..]] {
            let (c_mid, out_mid, err_mid) = run_sync_repo(&fx, host, extra_args);
            assert_ne!(
                c_mid, 0,
                "{host} sync {extra_args:?} must refuse link via intermediate symlink/junction: {out_mid}\n{err_mid}",
            );
            let combined = format!("{out_mid}\n{err_mid}");
            assert!(
                combined.contains("OWNERSHIP_UNKNOWN:") && combined.contains("refusing to remove:"),
                "{host} {extra_args:?} unexpected error: {combined}",
            );
            assert!(b3::adapters::common::path_exists_or_link(&via_mid_link));
            assert_eq!(
                fs::read_to_string(ext_target.join("sentinel.txt")).unwrap(),
                "untouched\n"
            );
        }
        b3::adapters::common::remove_link_only(&via_mid_link).unwrap();
        b3::adapters::common::remove_link_only(&mid_link).unwrap();

        // 3b. Retired B3-owned (even dangling) link fails --verify-only and is safely pruned on sync.
        let retired_b3_dir = fx.join("skills/retired/retired-b3-skill");
        fs::create_dir_all(&retired_b3_dir).unwrap();
        let retired_b3_link = dest_root.join("retired-b3-skill");
        create_dir_link(&retired_b3_link, &retired_b3_dir).unwrap();
        fs::remove_dir(&retired_b3_dir).unwrap();
        assert_eq!(run_sync_repo(&fx, host, &["--verify-only"]).0, 1);
        let (c_ret, out_ret, err_ret) = run_sync_repo(&fx, host, &[]);
        assert_eq!(
            c_ret, 0,
            "{host} sync must prune retired B3-owned link: {out_ret}\n{err_ret}"
        );
        assert!(!b3::adapters::common::path_exists_or_link(&retired_b3_link));
        assert_eq!(run_sync_repo(&fx, host, &["--verify-only"]).0, 0);

        // 3c. Colliding skill name pointing to external target requires --force and preserves target content.
        let wrong_child = dest_root.join("context-engineering");
        b3::adapters::common::remove_link_only(&wrong_child).unwrap();
        create_dir_link(&wrong_child, &ext_target).unwrap();

        assert_eq!(run_sync_repo(&fx, host, &["--verify-only"]).0, 1);
        let (c_no_force, out_no_force, err_no_force) = run_sync_repo(&fx, host, &[]);
        assert_ne!(
            c_no_force, 0,
            "{host} sync without --force must refuse colliding unmanaged link: {out_no_force}\n{err_no_force}"
        );
        let combined = format!("{out_no_force}\n{err_no_force}");
        assert!(
            combined.contains("OWNERSHIP_UNKNOWN:") && combined.contains("refusing to replace"),
            "{host} unexpected collision error: {combined}"
        );
        assert!(b3::adapters::common::path_exists_or_link(&wrong_child));
        assert_eq!(
            fs::read_to_string(ext_target.join("sentinel.txt")).unwrap(),
            "untouched\n"
        );

        let (c_fix, out_fix, err_fix) = run_sync_repo(&fx, host, &["--force"]);
        assert_eq!(
            c_fix, 0,
            "{host} --force repair sync failed: {out_fix}\n{err_fix}"
        );
        assert_eq!(
            fs::read_to_string(ext_target.join("sentinel.txt")).unwrap(),
            "untouched\n"
        );
        assert_eq!(run_sync_repo(&fx, host, &["--verify-only"]).0, 0);
    }
}

#[test]
fn uninstall_after_deleted_b3_home_and_antigravity_relocation() {
    let tmp = TempDirGuard::new("uninstall-deleted-home");
    let b3_snap = tmp.path.join("b3-snap");
    copy_b3_snapshot(&b3_snap, true);
    let snap_str = b3_snap.to_str().unwrap();

    let uh = tmp.path.join("user-home");
    let ch = uh.join(".cursor");
    let pr = uh.join(".gemini/config/plugins/b3-harness");
    assert_eq!(
        run_b3_env(
            &[
                "install",
                "global",
                "install",
                "--host",
                "all",
                "--b3-home",
                snap_str,
                "--cursor-home",
                ch.to_str().unwrap(),
                "--plugin-root",
                pr.to_str().unwrap(),
                "--user-home",
                uh.to_str().unwrap(),
            ],
            None,
            &[("B3_SKIP_CONFIG_INIT", "1")],
            &[],
        )
        .0,
        0
    );

    // Delete B3_HOME completely so skill junctions become dangling, then uninstall without --force.
    remove_dir_tree_safely(&b3_snap).unwrap();

    let (c_cu, out_cu, err_cu) = run_b3_env(
        &[
            "install",
            "cursor",
            "uninstall",
            "--cursor-home",
            ch.to_str().unwrap(),
            "--user-home",
            uh.to_str().unwrap(),
        ],
        None,
        &[],
        &[],
    );
    assert_eq!(
        c_cu, 0,
        "cursor uninstall after deleted B3_HOME: {out_cu}\n{err_cu}"
    );
    assert!(out_cu.contains("UNINSTALL_OK:"), "{out_cu}");
    assert!(!ch.join("skills/debugging").exists());
    assert!(!ch.join(".b3-global-manifest").exists());

    let (c_ag, out_ag, err_ag) = run_b3_env(
        &[
            "install",
            "antigravity",
            "uninstall",
            "--plugin-root",
            pr.to_str().unwrap(),
            "--user-home",
            uh.to_str().unwrap(),
        ],
        None,
        &[],
        &[],
    );
    assert_eq!(
        c_ag, 0,
        "antigravity uninstall after deleted B3_HOME: {out_ag}\n{err_ag}"
    );
    assert!(out_ag.contains("UNINSTALL_OK:"), "{out_ag}");
    assert!(!pr.join("skills/debugging").exists());
    assert!(!uh.join(".gemini/config/skills.json").exists());

    // Relocation: antigravity update from b3_a -> b3_b replaces old entries in skills.json.
    let b3_a = tmp.path.join("b3-a");
    let b3_b = tmp.path.join("b3-b");
    copy_b3_snapshot(&b3_a, true);
    copy_b3_snapshot(&b3_b, true);
    let uh_reloc = tmp.path.join("uh-reloc");
    let pr_reloc = uh_reloc.join(".gemini/config/plugins/b3-harness");
    assert_eq!(
        run_b3_env(
            &[
                "install",
                "antigravity",
                "install",
                "--b3-home",
                b3_a.to_str().unwrap(),
                "--plugin-root",
                pr_reloc.to_str().unwrap(),
                "--user-home",
                uh_reloc.to_str().unwrap(),
            ],
            None,
            &[("B3_SKIP_CONFIG_INIT", "1")],
            &[],
        )
        .0,
        0
    );
    assert_eq!(
        run_b3_env(
            &[
                "install",
                "antigravity",
                "update",
                "--b3-home",
                b3_b.to_str().unwrap(),
                "--plugin-root",
                pr_reloc.to_str().unwrap(),
                "--user-home",
                uh_reloc.to_str().unwrap(),
            ],
            None,
            &[("B3_SKIP_CONFIG_INIT", "1")],
            &[],
        )
        .0,
        0
    );
    let sj_raw = fs::read_to_string(uh_reloc.join(".gemini/config/skills.json")).unwrap();
    let b3_a_fwd = to_forward_path(&b3_a);
    let b3_b_fwd = to_forward_path(&b3_b);
    assert!(
        !sj_raw.contains(&b3_a_fwd),
        "old b3_home leaked in skills.json: {sj_raw}"
    );
    assert!(
        sj_raw.contains(&b3_b_fwd),
        "new b3_home missing in skills.json: {sj_raw}"
    );
}

#[test]
fn cursor_verify_detects_stale_managed_commands_and_agents() {
    let tmp = TempDirGuard::new("cursor-verify-stale");
    let b3_snap = tmp.path.join("b3-snap");
    copy_b3_snapshot(&b3_snap, false);
    let snap_str = b3_snap.to_str().unwrap();

    let uh = tmp.path.join("uh");
    let ch = uh.join(".cursor");
    assert_eq!(
        run_b3_env(
            &[
                "install",
                "cursor",
                "install",
                "--b3-home",
                snap_str,
                "--cursor-home",
                ch.to_str().unwrap(),
                "--user-home",
                uh.to_str().unwrap(),
            ],
            None,
            &[("B3_SKIP_CONFIG_INIT", "1")],
            &[],
        )
        .0,
        0
    );

    // Remove one command and one agent from canonical B3_HOME.
    fs::remove_file(b3_snap.join("commands/b3-research.md")).unwrap();
    fs::remove_file(b3_snap.join("agents/b3-performance-reviewer.md")).unwrap();

    let (c_ver, out_ver, _) = run_b3_env(
        &[
            "install",
            "cursor",
            "verify",
            "--b3-home",
            snap_str,
            "--cursor-home",
            ch.to_str().unwrap(),
            "--user-home",
            uh.to_str().unwrap(),
        ],
        None,
        &[],
        &[],
    );
    assert_eq!(
        c_ver, 1,
        "verify must detect stale managed command/agent: {out_ver}"
    );
    assert!(
        out_ver.contains("stale managed command entry present:"),
        "{out_ver}"
    );
    assert!(
        out_ver.contains("stale managed agent entry present:"),
        "{out_ver}"
    );
    assert!(out_ver.contains("VERIFY_FAIL:"), "{out_ver}");
    assert!(
        out_ver.contains("re-run 'b3 install cursor update'"),
        "{out_ver}"
    );

    assert_eq!(
        run_b3_env(
            &[
                "install",
                "cursor",
                "update",
                "--b3-home",
                snap_str,
                "--cursor-home",
                ch.to_str().unwrap(),
                "--user-home",
                uh.to_str().unwrap(),
            ],
            None,
            &[("B3_SKIP_CONFIG_INIT", "1")],
            &[],
        )
        .0,
        0
    );
    assert_eq!(
        run_b3_env(
            &[
                "install",
                "cursor",
                "verify",
                "--b3-home",
                snap_str,
                "--cursor-home",
                ch.to_str().unwrap(),
                "--user-home",
                uh.to_str().unwrap(),
            ],
            None,
            &[],
            &[],
        )
        .0,
        0
    );
}

#[test]
fn product_preserves_modified_cursor_readme_and_emits_host_all_coexistence_warning() {
    let root = repo_root();
    let root_str = root.to_str().unwrap();
    let tmp = TempDirGuard::new("prod-readme-coex");

    let prod = tmp.path.join("prod");
    clone_seeded_git_repo(&prod);
    let prod_s = prod.to_str().unwrap();

    assert_eq!(
        run_b3_env(
            &[
                "install",
                "product",
                "--product-root",
                prod_s,
                "--b3-home",
                root_str,
                "--host",
                "cursor",
            ],
            None,
            &[("B3_SKIP_CONFIG_INIT", "1")],
            &[],
        )
        .0,
        0
    );
    let readme = prod.join(".cursor/README.md");
    assert!(readme.is_file());
    write_lf(&readme, "# User custom .cursor/README.md\n");

    let (c_keep, out_keep, err_keep) = run_b3_env(
        &[
            "install",
            "product",
            "--product-root",
            prod_s,
            "--b3-home",
            root_str,
            "--host",
            "cursor",
        ],
        None,
        &[("B3_SKIP_CONFIG_INIT", "1")],
        &[],
    );
    assert_eq!(
        c_keep, 0,
        "re-install without --force failed: {out_keep}\n{err_keep}"
    );
    assert_eq!(
        fs::read_to_string(&readme).unwrap(),
        "# User custom .cursor/README.md\n"
    );

    assert_eq!(
        run_b3_env(
            &[
                "install",
                "product",
                "--product-root",
                prod_s,
                "--b3-home",
                root_str,
                "--host",
                "cursor",
                "--force",
            ],
            None,
            &[("B3_SKIP_CONFIG_INIT", "1")],
            &[],
        )
        .0,
        0
    );
    assert_ne!(
        fs::read_to_string(&readme).unwrap(),
        "# User custom .cursor/README.md\n"
    );

    // --host all emits COEXISTENCE_WARNING
    let prod_all = tmp.path.join("prod-all");
    clone_seeded_git_repo(&prod_all);
    let (c_all, out_all, err_all) = run_b3_env(
        &[
            "install",
            "product",
            "--product-root",
            prod_all.to_str().unwrap(),
            "--b3-home",
            root_str,
            "--host",
            "all",
        ],
        None,
        &[("B3_SKIP_CONFIG_INIT", "1")],
        &[],
    );
    assert_eq!(c_all, 0, "product --host all failed: {out_all}\n{err_all}");
    assert!(out_all.contains("COEXISTENCE_WARNING:"), "{out_all}");
}

#[test]
fn install_surfaces_personal_config_warnings_version_mismatch_and_recovery_hints() {
    let tmp = TempDirGuard::new("install-warnings-hints");
    let b3_snap = tmp.path.join("b3-snap");
    copy_b3_snapshot(&b3_snap, true);
    write_lf(
        &b3_snap.join("Cargo.toml"),
        "[package]\nname = \"b3\"\nversion = \"0.0.1-mismatch\"\nedition = \"2021\"\n",
    );
    let snap_str = b3_snap.to_str().unwrap();

    let uh = tmp.path.join("uh");
    write_lf(
        &uh.join(".b3/config.toml"),
        "[models]\nrouting = \"bogus-mode\"\n",
    );
    let ch = uh.join(".cursor");
    let pr = uh.join(".gemini/config/plugins/b3-harness");

    let (c_cu, out_cu, err_cu) = run_b3_env(
        &[
            "install",
            "cursor",
            "install",
            "--b3-home",
            snap_str,
            "--cursor-home",
            ch.to_str().unwrap(),
            "--user-home",
            uh.to_str().unwrap(),
        ],
        None,
        &[],
        &["B3_CONFIG_PERSONAL", "B3_SKIP_CONFIG_INIT"],
    );
    assert_eq!(c_cu, 0, "cursor install: {out_cu}\n{err_cu}");
    assert!(
        err_cu.contains("invalid models.routing"),
        "expected personal_cfg warning on stderr: {err_cu}"
    );
    assert!(
        err_cu.contains("version mismatch:"),
        "expected version mismatch warning on stderr: {err_cu}"
    );

    let (c_ag, out_ag, err_ag) = run_b3_env(
        &[
            "install",
            "antigravity",
            "install",
            "--b3-home",
            snap_str,
            "--plugin-root",
            pr.to_str().unwrap(),
            "--user-home",
            uh.to_str().unwrap(),
        ],
        None,
        &[],
        &["B3_CONFIG_PERSONAL", "B3_SKIP_CONFIG_INIT"],
    );
    assert_eq!(c_ag, 0, "antigravity install: {out_ag}\n{err_ag}");
    assert!(
        err_ag.contains("invalid models.routing"),
        "expected personal_cfg warning on stderr: {err_ag}"
    );
    assert!(
        err_ag.contains("version mismatch:"),
        "expected version mismatch warning on stderr: {err_ag}"
    );

    // Recovery hints on global --host codex and missing B3_HOME
    let (c_glob, out_glob, err_glob) = run_b3_env(
        &["install", "global", "install", "--host", "codex"],
        None,
        &[],
        &[],
    );
    assert_eq!(c_glob, 1);
    let comb_glob = format!("{out_glob}\n{err_glob}");
    assert!(
        comb_glob.contains("b3 install product") && comb_glob.contains("b3 sync"),
        "{comb_glob}"
    );

    let missing_dir = tmp.path.join("does-not-exist");
    let (c_miss, out_miss, err_miss) = run_b3_env(
        &[
            "install",
            "cursor",
            "verify",
            "--b3-home",
            missing_dir.to_str().unwrap(),
        ],
        None,
        &[],
        &[],
    );
    assert_eq!(c_miss, 1);
    let comb_miss = format!("{out_miss}\n{err_miss}");
    assert!(
        comb_miss.contains("pass --b3-home <dir> or set B3_HOME"),
        "{comb_miss}"
    );
}

#[test]
fn cursor_global_ownership_safety_protects_modified_and_retargeted_entries() {
    let tmp = TempDirGuard::new("cur-own-safety");
    let b3_snap = tmp.path.join("b3-snap");
    copy_b3_snapshot(&b3_snap, false);
    let snap_str = b3_snap.to_str().unwrap();

    let uh = tmp.path.join("uh");
    let ch = uh.join(".cursor");
    assert_eq!(
        run_b3_env(
            &[
                "install",
                "cursor",
                "install",
                "--b3-home",
                snap_str,
                "--cursor-home",
                ch.to_str().unwrap(),
                "--user-home",
                uh.to_str().unwrap(),
            ],
            None,
            &[("B3_SKIP_CONFIG_INIT", "1")],
            &[],
        )
        .0,
        0
    );

    let man_path = ch.join(".b3-global-manifest");
    let man_sha0 = sha256_file(&man_path);
    let ship_sha0 = sha256_file(&ch.join("commands/b3-ship.md"));

    // (a) User-modified command, agent, b3-user-rules.txt, and b3-home are rejected without --force with zero partial mutation
    let cases = [
        (ch.join("commands/b3-plan.md"), "<!-- user cmd edit -->"),
        (ch.join("agents/b3-reviewer.md"), "<!-- user agent edit -->"),
        (ch.join("b3-user-rules.txt"), "# user rules edit"),
        (ch.join("b3-home"), " # user home comment"),
    ];
    for (target, marker) in &cases {
        let orig = fs::read_to_string(target).unwrap();
        write_lf(target, &format!("{orig}{marker}\n"));
        for act in ["install", "update"] {
            let (c, out, err) = run_b3_env(
                &[
                    "install",
                    "cursor",
                    act,
                    "--b3-home",
                    snap_str,
                    "--cursor-home",
                    ch.to_str().unwrap(),
                    "--user-home",
                    uh.to_str().unwrap(),
                ],
                None,
                &[("B3_SKIP_CONFIG_INIT", "1")],
                &[],
            );
            assert_eq!(
                c,
                1,
                "modified {} must fail {act} without --force: {out}\n{err}",
                target.display()
            );
            assert_eq!(sha256_file(&man_path), man_sha0);
            assert_eq!(sha256_file(&ch.join("commands/b3-ship.md")), ship_sha0);
            assert!(fs::read_to_string(target).unwrap().contains(marker));
        }
        write_lf(target, &orig);
    }

    // (b) User-modified stale managed command/agent protected from pruning without --force
    let orig_research = fs::read_to_string(ch.join("commands/b3-research.md")).unwrap();
    let orig_perf_ag = fs::read_to_string(ch.join("agents/b3-performance-reviewer.md")).unwrap();
    fs::remove_file(b3_snap.join("commands/b3-research.md")).unwrap();
    fs::remove_file(b3_snap.join("agents/b3-performance-reviewer.md")).unwrap();
    write_lf(
        &ch.join("commands/b3-research.md"),
        &format!("{orig_research}\n<!-- keep stale cmd -->\n"),
    );
    let (c_sc, _, _) = run_b3_env(
        &[
            "install",
            "cursor",
            "update",
            "--b3-home",
            snap_str,
            "--cursor-home",
            ch.to_str().unwrap(),
            "--user-home",
            uh.to_str().unwrap(),
        ],
        None,
        &[("B3_SKIP_CONFIG_INIT", "1")],
        &[],
    );
    assert_eq!(c_sc, 1);
    assert!(ch.join("commands/b3-research.md").is_file());
    assert!(ch.join("agents/b3-performance-reviewer.md").is_file());
    assert_eq!(sha256_file(&man_path), man_sha0);

    // Restore stale command, modify stale agent instead -> still protected
    write_lf(&ch.join("commands/b3-research.md"), &orig_research);
    write_lf(
        &ch.join("agents/b3-performance-reviewer.md"),
        &format!("{orig_perf_ag}\n<!-- keep stale agent -->\n"),
    );
    let (c_sa, _, _) = run_b3_env(
        &[
            "install",
            "cursor",
            "update",
            "--b3-home",
            snap_str,
            "--cursor-home",
            ch.to_str().unwrap(),
            "--user-home",
            uh.to_str().unwrap(),
        ],
        None,
        &[("B3_SKIP_CONFIG_INIT", "1")],
        &[],
    );
    assert_eq!(c_sa, 1);
    assert!(ch.join("commands/b3-research.md").is_file());
    assert!(ch.join("agents/b3-performance-reviewer.md").is_file());
    assert_eq!(sha256_file(&man_path), man_sha0);

    // (c) Retargeted active & stale skill links protected without --force
    write_lf(&ch.join("agents/b3-performance-reviewer.md"), &orig_perf_ag);
    let custom_dbg = uh.join("custom-dbg");
    let custom_ref = uh.join("custom-ref");
    fs::create_dir_all(&custom_dbg).unwrap();
    fs::create_dir_all(&custom_ref).unwrap();
    b3::adapters::common::remove_link_only(&ch.join("skills/debugging")).unwrap();
    create_dir_link(&ch.join("skills/debugging"), &custom_dbg).unwrap();
    // Make refactoring stale and retarget its link
    remove_dir_tree_safely(&b3_snap.join("skills/engineering/refactoring")).unwrap();
    b3::adapters::common::remove_link_only(&ch.join("skills/refactoring")).unwrap();
    create_dir_link(&ch.join("skills/refactoring"), &custom_ref).unwrap();

    let (c_rl, _, _) = run_b3_env(
        &[
            "install",
            "cursor",
            "update",
            "--b3-home",
            snap_str,
            "--cursor-home",
            ch.to_str().unwrap(),
            "--user-home",
            uh.to_str().unwrap(),
        ],
        None,
        &[("B3_SKIP_CONFIG_INIT", "1")],
        &[],
    );
    assert_eq!(c_rl, 1);
    assert!(b3::adapters::common::test_link_target(
        &ch.join("skills/debugging"),
        &custom_dbg,
        true
    ));
    assert!(b3::adapters::common::test_link_target(
        &ch.join("skills/refactoring"),
        &custom_ref,
        true
    ));
    assert_eq!(sha256_file(&man_path), man_sha0);

    // (d) --force succeeds cleanly and repairs/prunes everything
    let (c_force, out_force, err_force) = run_b3_env(
        &[
            "install",
            "cursor",
            "update",
            "--b3-home",
            snap_str,
            "--cursor-home",
            ch.to_str().unwrap(),
            "--user-home",
            uh.to_str().unwrap(),
            "--force",
        ],
        None,
        &[("B3_SKIP_CONFIG_INIT", "1")],
        &[],
    );
    assert_eq!(c_force, 0, "force update: {out_force}\n{err_force}");
    assert!(!ch.join("commands/b3-research.md").exists());
    assert!(!ch.join("agents/b3-performance-reviewer.md").exists());
    assert!(!ch.join("skills/refactoring").exists());
    assert_eq!(
        run_b3_env(
            &[
                "install",
                "cursor",
                "verify",
                "--b3-home",
                snap_str,
                "--cursor-home",
                ch.to_str().unwrap(),
                "--user-home",
                uh.to_str().unwrap(),
            ],
            None,
            &[],
            &[],
        )
        .0,
        0
    );
}

#[test]
fn antigravity_partial_update_retry_reconciles_without_force() {
    let tmp = TempDirGuard::new("ag-partial-retry");
    let b3_old = tmp.path.join("b3-old");
    let b3_new = tmp.path.join("b3-new");
    copy_b3_snapshot(&b3_old, true);
    copy_b3_snapshot(&b3_new, true);

    // Diverge b3_new: add a new skill + command-skill, remove a skill, add a new agent, remove an agent, change rules
    write_lf(
        &b3_new.join("skills/engineering/new-retry-skill/SKILL.md"),
        "---\nname: new-retry-skill\ndescription: new skill\n---\n# New\n",
    );
    remove_dir_tree_safely(&b3_new.join("skills/engineering/refactoring")).unwrap();
    write_lf(
        &b3_new.join("agents/b3-new-agent.md"),
        "---\nname: b3-new-agent\ndescription: added in new\nreadonly: true\n---\nNew agent.\n",
    );
    fs::remove_file(b3_new.join("agents/b3-performance-reviewer.md")).unwrap();
    write_lf(
        &b3_new.join("rules/00-extra.md"),
        "# Extra rule in b3_new\n\nUpdated rule content.\n",
    );

    let uh = tmp.path.join("uh");
    let pr = uh.join(".gemini/config/plugins/b3-harness");
    let sj_path = uh.join(".gemini/config/skills.json");
    write_lf(
        &sj_path,
        "{\n  \"entries\": [\n    { \"path\": \"D:/user-custom-skills\" }\n  ]\n}\n",
    );

    // 1. Install from b3_old
    assert_eq!(
        run_b3_env(
            &[
                "install",
                "antigravity",
                "install",
                "--b3-home",
                b3_old.to_str().unwrap(),
                "--plugin-root",
                pr.to_str().unwrap(),
                "--user-home",
                uh.to_str().unwrap(),
            ],
            None,
            &[("B3_SKIP_CONFIG_INIT", "1")],
            &[],
        )
        .0,
        0
    );

    // Snapshot old skills.json & manifest while temporarily installing b3_new to a staging dir to capture exact desired outputs
    let old_manifest_bytes = fs::read(pr.join(".b3-plugin-manifest")).unwrap();
    let old_sj_bytes = fs::read(&sj_path).unwrap();

    let uh_stage = tmp.path.join("uh-stage");
    let pr_stage = uh_stage.join("plugin");
    assert_eq!(
        run_b3_env(
            &[
                "install",
                "antigravity",
                "install",
                "--b3-home",
                b3_new.to_str().unwrap(),
                "--plugin-root",
                pr_stage.to_str().unwrap(),
                "--user-home",
                uh_stage.to_str().unwrap(),
            ],
            None,
            &[("B3_SKIP_CONFIG_INIT", "1")],
            &[],
        )
        .0,
        0
    );

    // Simulate interrupted update on `pr`: write new plugin.json, rules/AGENTS.md, desired agents, and desired skill links
    // while leaving stale agents/skills, skills.json, and .b3-plugin-manifest at b3_old!
    fs::copy(pr_stage.join("plugin.json"), pr.join("plugin.json")).unwrap();
    fs::copy(pr_stage.join("rules/AGENTS.md"), pr.join("rules/AGENTS.md")).unwrap();
    for entry in fs::read_dir(pr_stage.join("agents")).unwrap().flatten() {
        fs::copy(entry.path(), pr.join("agents").join(entry.file_name())).unwrap();
    }
    for entry in fs::read_dir(pr_stage.join("skills")).unwrap().flatten() {
        let name = entry.file_name();
        let dest_link = pr.join("skills").join(&name);
        if b3::fs::is_reparse_or_symlink(&dest_link) {
            b3::adapters::common::remove_link_only(&dest_link).unwrap();
        }
        let target = fs::read_link(entry.path()).unwrap();
        create_dir_link(&dest_link, &target).unwrap();
    }
    fs::write(pr.join(".b3-plugin-manifest"), &old_manifest_bytes).unwrap();
    fs::write(&sj_path, &old_sj_bytes).unwrap();

    // 2. Normal update retry WITHOUT --force must succeed and reconcile skills.json & manifest
    let (c_retry, out_retry, err_retry) = run_b3_env(
        &[
            "install",
            "antigravity",
            "update",
            "--b3-home",
            b3_new.to_str().unwrap(),
            "--plugin-root",
            pr.to_str().unwrap(),
            "--user-home",
            uh.to_str().unwrap(),
        ],
        None,
        &[("B3_SKIP_CONFIG_INIT", "1")],
        &[],
    );
    assert_eq!(
        c_retry, 0,
        "partial update retry failed: {out_retry}\n{err_retry}"
    );
    assert!(!pr.join("agents/b3-performance-reviewer.md").exists());
    assert!(!pr.join("skills/refactoring").exists());
    assert!(pr.join("skills/new-retry-skill/SKILL.md").is_file());
    assert!(pr.join("agents/b3-new-agent.md").is_file());

    let sj_text = fs::read_to_string(&sj_path).unwrap();
    let b3_old_fwd = to_forward_path(&b3_old);
    let b3_new_fwd = to_forward_path(&b3_new);
    assert!(sj_text.contains("D:/user-custom-skills"));
    assert!(
        !sj_text.contains(&b3_old_fwd),
        "old b3_home leaked in skills.json: {sj_text}"
    );
    assert!(
        sj_text.contains(&b3_new_fwd),
        "new b3_home missing in skills.json: {sj_text}"
    );

    assert_eq!(
        run_b3_env(
            &[
                "install",
                "antigravity",
                "verify",
                "--b3-home",
                b3_new.to_str().unwrap(),
                "--plugin-root",
                pr.to_str().unwrap(),
                "--user-home",
                uh.to_str().unwrap(),
            ],
            None,
            &[],
            &[],
        )
        .0,
        0
    );

    // 3. Genuine user edit (matching neither old nor desired) still fails closed without --force
    let ag_rev = pr.join("agents/b3-reviewer.md");
    write_lf(
        &ag_rev,
        &format!(
            "{}\n<!-- genuine user edit -->\n",
            fs::read_to_string(&ag_rev).unwrap()
        ),
    );
    let (c_edit, out_edit, err_edit) = run_b3_env(
        &[
            "install",
            "antigravity",
            "update",
            "--b3-home",
            b3_new.to_str().unwrap(),
            "--plugin-root",
            pr.to_str().unwrap(),
            "--user-home",
            uh.to_str().unwrap(),
        ],
        None,
        &[("B3_SKIP_CONFIG_INIT", "1")],
        &[],
    );
    assert_eq!(c_edit, 1);
    assert!(format!("{out_edit}\n{err_edit}").contains("UPDATE_CONFLICT"));
}

#[test]
fn product_and_sync_emit_version_mismatch_and_global_all_dedups_warnings() {
    let tmp = TempDirGuard::new("warn-consistency-dedup");
    let b3_snap = tmp.path.join("b3-snap");
    copy_b3_snapshot(&b3_snap, true);
    write_lf(
        &b3_snap.join("Cargo.toml"),
        "[package]\nname = \"b3\"\nversion = \"0.0.1-mismatch\"\nedition = \"2021\"\n",
    );
    let snap_str = b3_snap.to_str().unwrap();

    // 1. `product` emits version mismatch warning
    let prod = tmp.path.join("prod");
    clone_seeded_git_repo(&prod);
    let (c_prod, out_prod, err_prod) = run_b3_env(
        &[
            "install",
            "product",
            "--product-root",
            prod.to_str().unwrap(),
            "--b3-home",
            snap_str,
            "--host",
            "cursor",
            "--dry-run",
        ],
        None,
        &[("B3_SKIP_CONFIG_INIT", "1")],
        &[],
    );
    assert_eq!(c_prod, 0, "product dry-run: {out_prod}\n{err_prod}");
    assert!(
        err_prod.contains("version mismatch:"),
        "expected version mismatch warning on product stderr: {err_prod}"
    );

    // 2. `sync` emits version mismatch warning
    let (c_sync, out_sync, err_sync) = run_b3_env(
        &[
            "sync",
            "--repo-root",
            snap_str,
            "--host",
            "cursor",
            "--dry-run",
        ],
        None,
        &[("B3_SKIP_CONFIG_INIT", "1")],
        &[],
    );
    assert_eq!(c_sync, 0, "sync dry-run: {out_sync}\n{err_sync}");
    assert!(
        err_sync.contains("version mismatch:"),
        "expected version mismatch warning on sync stderr: {err_sync}"
    );

    // 3. `global --host all` emits version mismatch + personal config warnings only ONCE
    let uh = tmp.path.join("uh");
    write_lf(
        &uh.join(".b3/config.toml"),
        "[models]\nrouting = \"bogus-mode\"\n",
    );
    let (c_glob, out_glob, err_glob) = run_b3_env(
        &[
            "install",
            "global",
            "install",
            "--host",
            "all",
            "--b3-home",
            snap_str,
            "--user-home",
            uh.to_str().unwrap(),
        ],
        None,
        &[],
        &["B3_CONFIG_PERSONAL", "B3_SKIP_CONFIG_INIT"],
    );
    assert_eq!(c_glob, 0, "global --host all: {out_glob}\n{err_glob}");
    assert_eq!(
        err_glob.matches("version mismatch:").count(),
        1,
        "expected version mismatch warning once in global --host all stderr: {err_glob}"
    );
    assert_eq!(
        err_glob.matches("invalid models.routing").count(),
        1,
        "expected personal_cfg warning once in global --host all stderr: {err_glob}"
    );
}

#[test]
fn cursor_global_partial_update_recovers_without_force_and_preserves_user_edits() {
    let tmp = TempDirGuard::new("cur-partial-retry");
    let b3_old = tmp.path.join("b3-old");
    let b3_new = tmp.path.join("b3-new");
    copy_b3_snapshot(&b3_old, false);
    copy_b3_snapshot(&b3_new, false);

    // Mutate b3_new canonical sources so hashes differ from b3_old
    write_lf(
        &b3_new.join("skills/custom/new-cursor-skill/SKILL.md"),
        "---\nname: new-cursor-skill\ndescription: \"New cursor skill for partial update retry.\"\n---\n\n# New Cursor Skill\n",
    );
    fs::remove_dir_all(b3_new.join("skills/engineering/refactoring")).unwrap();
    write_lf(
        &b3_new.join("commands/b3-plan.md"),
        "---\ndescription: \"Updated plan command.\"\n---\n\n# Updated Plan\n",
    );
    write_lf(
        &b3_new.join("agents/b3-reviewer.md"),
        "---\nname: b3-reviewer\ndescription: \"Updated reviewer.\"\nreadonly: true\n---\n\n# Updated Reviewer\n",
    );

    let uh = tmp.path.join("uh");
    let ch = uh.join(".cursor");
    assert_eq!(
        run_b3_env(
            &[
                "install",
                "cursor",
                "install",
                "--b3-home",
                b3_old.to_str().unwrap(),
                "--cursor-home",
                ch.to_str().unwrap(),
                "--user-home",
                uh.to_str().unwrap(),
            ],
            None,
            &[("B3_SKIP_CONFIG_INIT", "1")],
            &[],
        )
        .0,
        0
    );

    // Stage clean b3_new artifacts via an isolated scratch cursor_home so exact desired hashes match
    let ch_staged = tmp.path.join("ch-staged");
    assert_eq!(
        run_b3_env(
            &[
                "install",
                "cursor",
                "install",
                "--b3-home",
                b3_new.to_str().unwrap(),
                "--cursor-home",
                ch_staged.to_str().unwrap(),
                "--user-home",
                uh.to_str().unwrap(),
            ],
            None,
            &[("B3_SKIP_CONFIG_INIT", "1")],
            &[],
        )
        .0,
        0
    );

    // Simulate interrupted update: new b3_new files & skill link written, while .b3-global-manifest remains at b3_old
    for rel in [
        "commands/b3-plan.md",
        "commands/b3-ship.md",
        "agents/b3-reviewer.md",
        "b3-user-rules.txt",
        "b3-home",
    ] {
        fs::copy(ch_staged.join(rel), ch.join(rel)).unwrap();
    }
    b3::adapters::common::remove_link_only(&ch.join("skills/debugging")).unwrap();
    create_dir_link(
        &ch.join("skills/debugging"),
        &b3_new.join("skills/engineering/debugging"),
    )
    .unwrap();
    create_dir_link(
        &ch.join("skills/new-cursor-skill"),
        &b3_new.join("skills/custom/new-cursor-skill"),
    )
    .unwrap();

    // Retry update WITHOUT --force must succeed and reconcile stale entries
    let (c_retry, out_retry, err_retry) = run_b3_env(
        &[
            "install",
            "cursor",
            "update",
            "--b3-home",
            b3_new.to_str().unwrap(),
            "--cursor-home",
            ch.to_str().unwrap(),
            "--user-home",
            uh.to_str().unwrap(),
        ],
        None,
        &[("B3_SKIP_CONFIG_INIT", "1")],
        &[],
    );
    assert_eq!(
        c_retry, 0,
        "partial Cursor update retry failed: {out_retry}\n{err_retry}"
    );
    assert!(out_retry.contains("UPDATE_OK:"), "{out_retry}");
    assert!(!ch.join("skills/refactoring").exists());
    assert!(ch.join("skills/new-cursor-skill/SKILL.md").is_file());

    assert_eq!(
        run_b3_env(
            &[
                "install",
                "cursor",
                "verify",
                "--b3-home",
                b3_new.to_str().unwrap(),
                "--cursor-home",
                ch.to_str().unwrap(),
                "--user-home",
                uh.to_str().unwrap(),
            ],
            None,
            &[],
            &[],
        )
        .0,
        0
    );

    // Genuine user edit and retargeted skill link still fail closed without --force
    let cmd_ship = ch.join("commands/b3-ship.md");
    let orig_ship = fs::read_to_string(&cmd_ship).unwrap();
    write_lf(&cmd_ship, &format!("{orig_ship}\n<!-- genuine edit -->\n"));
    let (c_edit, out_edit, err_edit) = run_b3_env(
        &[
            "install",
            "cursor",
            "update",
            "--b3-home",
            b3_new.to_str().unwrap(),
            "--cursor-home",
            ch.to_str().unwrap(),
            "--user-home",
            uh.to_str().unwrap(),
        ],
        None,
        &[("B3_SKIP_CONFIG_INIT", "1")],
        &[],
    );
    assert_eq!(c_edit, 1, "{out_edit}\n{err_edit}");
    assert!(
        format!("{out_edit}\n{err_edit}").contains("refusing to overwrite unmanaged or modified"),
        "{out_edit}\n{err_edit}"
    );
    write_lf(&cmd_ship, &orig_ship);

    let custom_target = uh.join("custom-retarget");
    fs::create_dir_all(&custom_target).unwrap();
    b3::adapters::common::remove_link_only(&ch.join("skills/debugging")).unwrap();
    create_dir_link(&ch.join("skills/debugging"), &custom_target).unwrap();
    let (c_ret, out_ret, err_ret) = run_b3_env(
        &[
            "install",
            "cursor",
            "update",
            "--b3-home",
            b3_new.to_str().unwrap(),
            "--cursor-home",
            ch.to_str().unwrap(),
            "--user-home",
            uh.to_str().unwrap(),
        ],
        None,
        &[("B3_SKIP_CONFIG_INIT", "1")],
        &[],
    );
    assert_eq!(c_ret, 1, "{out_ret}\n{err_ret}");
    assert!(
        format!("{out_ret}\n{err_ret}").contains("conflicting link"),
        "{out_ret}\n{err_ret}"
    );
}

#[test]
fn ephemeral_sandbox_install_product_and_sync_without_home_never_creates_cwd_config() {
    let tmp = TempDirGuard::new("sandbox-nohome");
    let b3_snap = tmp.path.join("b3-snap");
    copy_b3_snapshot(&b3_snap, true);

    let cwd_dir = tmp.path.join("cwd");
    let state_dir = tmp.path.join("state");
    fs::create_dir_all(&cwd_dir).unwrap();
    fs::create_dir_all(&state_dir).unwrap();

    // Seed a decoy ./.cursor/b3-home in CWD to ensure unset HOME/USERPROFILE never probes CWD.
    write_lf(
        &cwd_dir.join(".cursor/b3-home"),
        &b3_snap.to_string_lossy().replace('\\', "/"),
    );

    let prod_codex = tmp.path.join("prod-codex");
    let prod_ag = tmp.path.join("prod-ag");
    clone_seeded_git_repo(&prod_codex);
    clone_seeded_git_repo(&prod_ag);

    let snap_str = b3_snap.to_string_lossy().into_owned();
    let state_str = state_dir.to_string_lossy().into_owned();
    let envs = [("B3_STATE_DIR", state_str.as_str())];
    let unset = [
        "HOME",
        "USERPROFILE",
        "B3_CONFIG_PERSONAL",
        "B3_SKIP_CONFIG_INIT",
        "B3_HOME",
    ];

    // 1. `b3 install product --host codex` without HOME/USERPROFILE
    let (c_codex, out_codex, err_codex) = run_b3_env(
        &[
            "install",
            "product",
            "--product-root",
            prod_codex.to_str().unwrap(),
            "--b3-home",
            &snap_str,
            "--host",
            "codex",
        ],
        Some(&cwd_dir),
        &envs,
        &unset,
    );
    assert_eq!(c_codex, 0, "product codex: {out_codex}\n{err_codex}");
    assert!(
        err_codex.contains("WARNING: optional personal config could not be initialized"),
        "expected non-fatal personal config warning: {err_codex}"
    );
    assert!(!cwd_dir.join(".b3/config.toml").exists());
    assert!(!prod_codex.join(".b3/config.toml").exists());
    assert!(prod_codex.join(".b3/home").is_file());
    assert!(prod_codex.join("AGENTS.md").is_file());
    assert!(prod_codex.join(".agents/skills").is_dir());

    // 2. `b3 install product --host antigravity` without HOME/USERPROFILE
    let (c_ag, out_ag, err_ag) = run_b3_env(
        &[
            "install",
            "product",
            "--product-root",
            prod_ag.to_str().unwrap(),
            "--b3-home",
            &snap_str,
            "--host",
            "antigravity",
        ],
        Some(&cwd_dir),
        &envs,
        &unset,
    );
    assert_eq!(c_ag, 0, "product antigravity: {out_ag}\n{err_ag}");
    assert!(
        err_ag.contains("WARNING: optional personal config could not be initialized"),
        "expected non-fatal personal config warning: {err_ag}"
    );
    assert!(!cwd_dir.join(".b3/config.toml").exists());
    assert!(!prod_ag.join(".b3/config.toml").exists());
    assert!(prod_ag.join(".b3/home").is_file());
    assert!(prod_ag.join("AGENTS.md").is_file());
    assert!(prod_ag.join(".agents/skills").is_dir());

    // 3. `b3 sync --host codex` without HOME/USERPROFILE
    let (c_sync, out_sync, err_sync) = run_b3_env(
        &["sync", "--repo-root", &snap_str, "--host", "codex"],
        Some(&cwd_dir),
        &envs,
        &unset,
    );
    assert_eq!(c_sync, 0, "sync codex: {out_sync}\n{err_sync}");
    assert!(
        err_sync.contains("WARNING: optional personal config could not be initialized"),
        "expected non-fatal personal config warning: {err_sync}"
    );
    assert!(!cwd_dir.join(".b3/config.toml").exists());
    assert!(!b3_snap.join(".b3/config.toml").exists());
    assert!(b3_snap.join(".agents/skills").is_dir());
}

#[test]
fn v241_e6_e7_antigravity_legacy_coexistence_and_product_force_ownership() {
    let root = repo_root();
    let root_str = root.to_str().unwrap();
    let tmp = TempDirGuard::new("v241-e6-e7");

    // E6: Antigravity install warns on legacy `b3-ai-engineering` plugin coexistence.
    let home = tmp.path.join("home");
    let legacy_dir = home.join(".gemini/config/plugins/b3-ai-engineering");
    fs::create_dir_all(legacy_dir.join("rules")).unwrap();
    write_lf(
        &legacy_dir.join("plugin.json"),
        "{\"name\":\"b3-ai-engineering\",\"version\":\"1.0.0\"}\n",
    );
    write_lf(&legacy_dir.join("rules/AGENTS.md"), "# legacy\n");
    let (c_ag, out_ag, err_ag) = run_b3_env(
        &[
            "install",
            "antigravity",
            "--b3-home",
            root_str,
            "--user-home",
            home.to_str().unwrap(),
            "--dry-run",
        ],
        None,
        &[("B3_SKIP_CONFIG_INIT", "1")],
        &[],
    );
    assert_eq!(c_ag, 0, "E6 dry-run failed: {out_ag}\n{err_ag}");
    assert!(
        out_ag.contains("COEXISTENCE_WARNING: legacy b3-ai-engineering plugin found"),
        "E6: expected legacy b3-ai-engineering coexistence warning:\n{out_ag}"
    );

    // E7: `install product --force` refuses to replace a non-B3-owned symlink (`OWNERSHIP_UNKNOWN`).
    let prod = tmp.path.join("prod");
    let outside = tmp.path.join("outside-user-skill");
    clone_seeded_git_repo(&prod);
    fs::create_dir_all(&outside).unwrap();
    let skill_slot = prod.join(".agents/skills/problem-solving");
    fs::create_dir_all(skill_slot.parent().unwrap()).unwrap();
    b3::adapters::common::create_dir_link(&skill_slot, &outside).unwrap();

    let (c_prod, out_prod, err_prod) = run_b3_env(
        &[
            "install",
            "product",
            "--product-root",
            prod.to_str().unwrap(),
            "--b3-home",
            root_str,
            "--host",
            "codex",
            "--force",
        ],
        None,
        &[("B3_SKIP_CONFIG_INIT", "1")],
        &[],
    );
    assert_ne!(
        c_prod, 0,
        "E7: --force must refuse non-B3-owned link: out={out_prod}\nerr={err_prod}"
    );
    let combined = format!("{out_prod}\n{err_prod}");
    assert!(
        combined.contains("OWNERSHIP_UNKNOWN"),
        "E7: expected OWNERSHIP_UNKNOWN error: {combined}"
    );
}

#[test]
fn v25_f04_self_contained_b3_home_bootstrap_across_product_global_and_harness() {
    let root = repo_root();
    let root_str = root.to_str().unwrap();
    let tmp = TempDirGuard::new("v25-f04-bootstrap");

    // 1. Existing product with custom AGENTS.md (no canonical rule #6) keeps custom instructions
    //    while receiving `.b3/home` + self-contained command/skill wrappers that resolve B3_HOME.
    let custom_prod = tmp.path.join("custom-prod");
    clone_seeded_git_repo(&custom_prod);
    write_lf(
        &custom_prod.join("AGENTS.md"),
        "# Custom Product Rules\nOnly app-specific rules here.\n",
    );
    let (cp1, op1, ep1) = run_b3_env(
        &[
            "install",
            "product",
            "--product-root",
            custom_prod.to_str().unwrap(),
            "--b3-home",
            root_str,
            "--host",
            "cursor",
        ],
        None,
        &[("B3_SKIP_CONFIG_INIT", "1")],
        &[],
    );
    assert_eq!(cp1, 0, "{op1}\n{ep1}");
    assert!(
        fs::read_to_string(custom_prod.join("AGENTS.md"))
            .unwrap()
            .contains("Only app-specific rules here."),
        "custom AGENTS.md must be preserved untouched"
    );
    assert!(custom_prod.join(".b3/home").is_file());
    let shipped_cmd = fs::read_to_string(custom_prod.join(".cursor/commands/b3-ship.md")).unwrap();
    assert!(
        shipped_cmd.contains("`.b3/home`") && !shipped_cmd.contains("AGENTS.md"),
        "product-attached b3-ship command must bootstrap B3_HOME self-contained: {shipped_cmd}"
    );

    // 2. Fresh product without AGENTS.md receives generated template + `.b3/home` + Codex skills.
    let tpl_prod = tmp.path.join("tpl-prod");
    clone_seeded_git_repo(&tpl_prod);
    let (cp2, op2, ep2) = run_b3_env(
        &[
            "install",
            "product",
            "--product-root",
            tpl_prod.to_str().unwrap(),
            "--b3-home",
            root_str,
            "--host",
            "codex",
        ],
        None,
        &[("B3_SKIP_CONFIG_INIT", "1")],
        &[],
    );
    assert_eq!(cp2, 0, "{op2}\n{ep2}");
    assert!(tpl_prod.join("AGENTS.md").is_file());
    assert!(tpl_prod.join(".b3/home").is_file());
    let tpl_impl_skill =
        fs::read_to_string(tpl_prod.join(".agents/skills/b3-implement/SKILL.md")).unwrap();
    assert!(
        tpl_impl_skill.contains("`.b3/home`") && !tpl_impl_skill.contains("AGENTS.md"),
        "generated product b3-implement skill must be self-contained: {tpl_impl_skill}"
    );

    // 3. Global Cursor installation installs self-contained wrappers into user home.
    let g_home = tmp.path.join("global-home");
    let (cg, og, eg) = run_b3_env(
        &[
            "install",
            "cursor",
            "--b3-home",
            root_str,
            "--user-home",
            g_home.to_str().unwrap(),
        ],
        None,
        &[("B3_SKIP_CONFIG_INIT", "1")],
        &[],
    );
    assert_eq!(cg, 0, "{og}\n{eg}");
    let g_verify_cmd = fs::read_to_string(g_home.join(".cursor/commands/b3-verify.md")).unwrap();
    assert!(
        g_verify_cmd.contains("`.b3/home`")
            && g_verify_cmd.contains("Global B3_HOME fallback")
            && !g_verify_cmd.contains("AGENTS.md #6"),
        "global Cursor b3-verify command must resolve B3_HOME self-contained without AGENTS.md #6: {g_verify_cmd}"
    );

    // 4. Direct harness checkout (`b3 sync --host cursor --dry-run --force`) succeeds cleanly
    //    even when local Codex/Claude `.agents/skills` or `.claude/skills` are active.
    let (cs, os, es) = run_b3_env(
        &[
            "sync",
            "--host",
            "cursor",
            "--repo-root",
            root_str,
            "--dry-run",
            "--force",
        ],
        None,
        &[("B3_SKIP_CONFIG_INIT", "1")],
        &[],
    );
    assert_eq!(cs, 0, "harness checkout sync dry-run failed: {os}\n{es}");
}

fn pr101sol_install_product(
    product: &Path,
    home: &Path,
    host: &str,
    force: bool,
) -> (i32, String, String) {
    let mut args = vec![
        "install",
        "product",
        "--b3-home",
        home.to_str().unwrap(),
        "--product-root",
        product.to_str().unwrap(),
        "--host",
        host,
    ];
    if force {
        args.push("--force");
    }
    run_b3_env(&args, None, &[("B3_SKIP_CONFIG_INIT", "1")], &[])
}

#[test]
fn pr101sol_codex_relocation_cannot_strand_claude() {
    let tmp = TempDirGuard::new("pr101sol-relocate");
    let a = tmp.path.join("a");
    let b = tmp.path.join("b");
    let product = tmp.path.join("product");
    for home in [&a, &b] {
        copy_b3_snapshot(home, true);
    }
    fs::create_dir_all(&product).unwrap();
    git_in(&product, &["init", "-b", "main"]);
    let (code, out, err) = pr101sol_install_product(&product, &a, "all", false);
    assert_eq!(code, 0, "{out}\n{err}");
    let pointer = product.join(".b3/home");
    let check = |home: &Path| {
        let current = fs::read_to_string(&pointer).unwrap();
        let expected = home.canonicalize().unwrap();
        assert_eq!(Path::new(current.trim()).canonicalize().unwrap(), expected);
        for rel in [
            ".agents/skills/verification",
            ".claude/skills/verification",
            ".claude/agents",
        ] {
            let link = product.join(rel);
            assert!(b3::fs::is_reparse_or_symlink(&link), "{rel}");
            assert!(
                link.canonicalize().unwrap().starts_with(&expected),
                "{rel} outside {expected:?}"
            );
        }
    };
    check(&a);
    let (code, _, _) = pr101sol_install_product(&product, &b, "codex", true);
    // Either reconcile all previously installed roots, or refuse before mutation.
    if code != 0 {
        check(&a);
        let (code, out, err) = pr101sol_install_product(&product, &b, "all", true);
        assert_eq!(code, 0, "{out}\n{err}");
    }
    check(&b);
    let (code, out, err) = pr101sol_install_product(&product, &b, "claude", false);
    assert_eq!(code, 0, "{out}\n{err}");
    check(&b);
}

#[test]
fn pr101sol_product_refresh_preserves_user_link_into_home() {
    let tmp = TempDirGuard::new("pr101sol-link");
    let home = tmp.path.join("home");
    let product = tmp.path.join("product");
    copy_b3_snapshot(&home, true);
    fs::create_dir_all(&product).unwrap();
    git_in(&product, &["init", "-b", "main"]);
    let refresh = || {
        let (code, out, err) = pr101sol_install_product(&product, &home, "codex", false);
        assert_eq!(code, 0, "{out}\n{err}");
    };
    refresh();
    let target = home.join("personal/local-skill");
    write_lf(&target.join("SKILL.md"), "# Personal\n");
    let custom = product.join(".agents/skills/personal-local");
    create_dir_link(&custom, &target).unwrap();
    let original = fs::read_link(&custom).unwrap();
    refresh();
    assert_eq!(fs::read_link(&custom).unwrap(), original);
    assert_eq!(
        fs::read_to_string(custom.join("SKILL.md")).unwrap(),
        "# Personal\n"
    );
    assert!(product
        .join(".agents/skills/verification/SKILL.md")
        .is_file());
}

#[test]
fn r10_product_relocation_validates_destinations_before_mutating_home() {
    let tmp = TempDirGuard::new("r10-relocate");
    let home_a = tmp.path.join("b3-home-a");
    let home_b = tmp.path.join("b3-home-b");
    let prod = tmp.path.join("product");

    // Seed two distinct B3_HOME snapshots (A and B) using the canonical helper.
    for h in [&home_a, &home_b] {
        copy_b3_snapshot(h, true);
    }
    fs::create_dir_all(&prod).unwrap();
    git_in(&prod, &["init", "-b", "main"]);

    let ha = home_a.to_string_lossy().replace('\\', "/");
    let hb = home_b.to_string_lossy().replace('\\', "/");
    let pr = prod.to_string_lossy().replace('\\', "/");

    // 1. Initial install pointing at A creates .b3/home = A and links for skills -> A.
    let (c1, o1, e1) = run_b3_env(
        &[
            "install",
            "product",
            "--b3-home",
            &ha,
            "--product-root",
            &pr,
            "--host",
            "codex",
        ],
        None,
        &[("B3_SKIP_CONFIG_INIT", "1")],
        &[],
    );
    assert_eq!(c1, 0, "initial install failed: {o1}\n{e1}");
    let home_ptr = prod.join(".b3/home");
    assert_eq!(
        fs::read_to_string(&home_ptr)
            .unwrap()
            .trim()
            .replace('\\', "/"),
        ha
    );

    // 2. Replace the first installed skill link (`accessibility`) with a user-owned non-link
    //    directory while leaving a later link (`verification`) linked to A.
    let alpha_path = prod.join(".agents/skills/accessibility");
    let beta_path = prod.join(".agents/skills/verification");
    b3::adapters::common::remove_link_only(&alpha_path).unwrap();
    fs::create_dir_all(&alpha_path).unwrap();
    fs::write(alpha_path.join("user.txt"), "keep-me\n").unwrap();

    // 3. Attempt forced relocation from A -> B. Must FAIL while preserving BOTH the user dir
    //    AND `.b3/home` still pointing to A (and `beta` untouched).
    let (c2, o2, e2) = run_b3_env(
        &[
            "install",
            "product",
            "--b3-home",
            &hb,
            "--product-root",
            &pr,
            "--host",
            "codex",
            "--force",
        ],
        None,
        &[("B3_SKIP_CONFIG_INIT", "1")],
        &[],
    );
    assert_ne!(
        c2, 0,
        "relocation must fail on user non-link dir: {o2}\n{e2}"
    );
    assert!(alpha_path.is_dir() && alpha_path.join("user.txt").is_file());
    assert_eq!(
        fs::read_to_string(alpha_path.join("user.txt")).unwrap(),
        "keep-me\n"
    );
    assert_eq!(
        fs::read_to_string(&home_ptr)
            .unwrap()
            .trim()
            .replace('\\', "/"),
        ha,
        ".b3/home must NOT be overwritten to B before skill links succeed"
    );
    assert!(b3::fs::is_reparse_or_symlink(&beta_path));

    // 4. After the user moves the conflicting directory away, retrying with --force MUST succeed
    //    because `.b3/home` still remembers A as the owned previous root!
    fs::remove_dir_all(&alpha_path).unwrap();
    let (c3, o3, e3) = run_b3_env(
        &[
            "install",
            "product",
            "--b3-home",
            &hb,
            "--product-root",
            &pr,
            "--host",
            "codex",
            "--force",
        ],
        None,
        &[("B3_SKIP_CONFIG_INIT", "1")],
        &[],
    );
    assert_eq!(c3, 0, "retry relocation must recover cleanly: {o3}\n{e3}");
    assert_eq!(
        fs::read_to_string(&home_ptr)
            .unwrap()
            .trim()
            .replace('\\', "/"),
        hb
    );
    assert!(b3::fs::is_reparse_or_symlink(&alpha_path));
    assert!(b3::fs::is_reparse_or_symlink(&beta_path));
}

#[test]
fn f5_forced_relocation_validates_skill_map_before_replacing_owned_root_link() {
    let tmp = TempDirGuard::new("f5-skill-map-reloc");
    let home_a = tmp.path.join("b3-home-a");
    let home_b = tmp.path.join("b3-home-b");
    let prod = tmp.path.join("product");

    copy_b3_snapshot(&home_a, true);
    copy_b3_snapshot(&home_b, true);
    fs::create_dir_all(&prod).unwrap();
    git_in(&prod, &["init", "-b", "main"]);

    let ha = home_a.to_string_lossy().replace('\\', "/");
    let hb = home_b.to_string_lossy().replace('\\', "/");
    let pr = prod.to_string_lossy().replace('\\', "/");

    // 1. Seed `.agents/skills` as an owned directory link pointing directly at home_a/skills
    //    and `.b3/home` pointing at home_a.
    fs::create_dir_all(prod.join(".b3")).unwrap();
    let home_ptr = prod.join(".b3/home");
    write_lf(&home_ptr, &format!("{ha}\n"));
    let gitignore = prod.join(".gitignore");
    write_lf(&gitignore, "# user-line\n");
    let agents_skills = prod.join(".agents/skills");
    fs::create_dir_all(agents_skills.parent().unwrap()).unwrap();
    b3::adapters::common::create_dir_link(&agents_skills, &home_a.join("skills")).unwrap();
    assert!(b3::fs::is_reparse_or_symlink(&agents_skills));

    // 2. Introduce a duplicate skill name inside home_b (across skills/ and adapters/command-skills/).
    let dup_dir = home_b.join("adapters/command-skills/accessibility");
    fs::create_dir_all(&dup_dir).unwrap();
    write_lf(
        &dup_dir.join("SKILL.md"),
        "---\nname: accessibility\ndescription: dup\n---\n# dup\n",
    );

    // 3. Dry-run forced relocation must fail and leave link, .gitignore, and .b3/home untouched.
    let (cd, od, ed) = run_b3_env(
        &[
            "install",
            "product",
            "--b3-home",
            &hb,
            "--product-root",
            &pr,
            "--host",
            "codex",
            "--force",
            "--dry-run",
        ],
        None,
        &[("B3_SKIP_CONFIG_INIT", "1")],
        &[],
    );
    assert_ne!(cd, 0, "dry-run must reject duplicate skill: {od}\n{ed}");
    assert!(b3::fs::is_reparse_or_symlink(&agents_skills));
    assert_eq!(fs::read_to_string(&gitignore).unwrap(), "# user-line\n");
    assert_eq!(
        fs::read_to_string(&home_ptr)
            .unwrap()
            .trim()
            .replace('\\', "/"),
        ha
    );

    // 4. Real forced relocation must also fail without mutating link, .gitignore, or .b3/home.
    let (cf, of, ef) = run_b3_env(
        &[
            "install",
            "product",
            "--b3-home",
            &hb,
            "--product-root",
            &pr,
            "--host",
            "codex",
            "--force",
        ],
        None,
        &[("B3_SKIP_CONFIG_INIT", "1")],
        &[],
    );
    assert_ne!(cf, 0, "apply must reject duplicate skill: {of}\n{ef}");
    assert!(
        b3::fs::is_reparse_or_symlink(&agents_skills),
        "owned root link must not be replaced when skill map validation fails"
    );
    assert_eq!(fs::read_to_string(&gitignore).unwrap(), "# user-line\n");
    assert_eq!(
        fs::read_to_string(&home_ptr)
            .unwrap()
            .trim()
            .replace('\\', "/"),
        ha
    );

    // 5. After removing the duplicate skill, retry with --force succeeds.
    fs::remove_dir_all(&dup_dir).unwrap();
    let (cok, ook, eok) = run_b3_env(
        &[
            "install",
            "product",
            "--b3-home",
            &hb,
            "--product-root",
            &pr,
            "--host",
            "codex",
            "--force",
        ],
        None,
        &[("B3_SKIP_CONFIG_INIT", "1")],
        &[],
    );
    assert_eq!(cok, 0, "retry relocation must succeed: {ook}\n{eok}");
    assert_eq!(
        fs::read_to_string(&home_ptr)
            .unwrap()
            .trim()
            .replace('\\', "/"),
        hb
    );
    assert!(agents_skills.is_dir());
}

#[test]
fn pr101c_l18_antigravity_update_prunes_only_retired_owned_skill_link() {
    let tmp = TempDirGuard::new("pr101c-l18");
    let b3 = tmp.path.join("b3-copy");
    copy_b3_snapshot(&b3, true);
    let home = tmp.path.join("user");
    let plugin = home.join(".gemini/config/plugins/b3-harness");
    let retired = b3.join("skills/engineering/pr101c-retired");
    write_lf(
        &retired.join("SKILL.md"),
        "---\nname: pr101c-retired\ndescription: temporary skill\n---\n# Retired\n",
    );
    let run = |action: &str, dry: bool| {
        let mut args = vec![
            "install",
            "antigravity",
            action,
            "--b3-home",
            b3.to_str().unwrap(),
            "--plugin-root",
            plugin.to_str().unwrap(),
            "--user-home",
            home.to_str().unwrap(),
        ];
        if dry {
            args.push("--dry-run");
        }
        let (code, out, err) = run_b3_env(&args, None, &[], &[]);
        assert_eq!(code, 0, "{action} dry={dry}: {out} {err}");
    };
    run("install", false);
    let link = plugin.join("skills/pr101c-retired");
    assert!(link.join("SKILL.md").is_file());
    let registered = fs::read_link(&link).unwrap();
    let manifest = plugin.join(".b3-plugin-manifest");
    let original = fs::read(&manifest).unwrap();

    let unrelated = tmp.path.join("custom");
    write_lf(&unrelated.join("SKILL.md"), "# Local skill\n");
    let custom = plugin.join("skills/my-local-skill");
    create_dir_link(&custom, &unrelated).unwrap();
    let user_target = fs::read_link(&custom).unwrap();
    remove_dir_tree_safely(&retired).unwrap();
    assert!(!link.exists());
    assert_eq!(fs::read_link(&link).unwrap(), registered);

    run("update", true);
    assert_eq!(fs::read(&manifest).unwrap(), original);
    assert_eq!(fs::read_link(&link).unwrap(), registered);
    run("update", false);
    assert_eq!(
        fs::symlink_metadata(&link).unwrap_err().kind(),
        std::io::ErrorKind::NotFound
    );
    assert!(!fs::read_to_string(&manifest)
        .unwrap()
        .contains("pr101c-retired"));
    assert_eq!(fs::read_link(&custom).unwrap(), user_target);
    assert_eq!(
        fs::read_to_string(custom.join("SKILL.md")).unwrap(),
        "# Local skill\n"
    );
}

#[test]
fn pr101r6_product_preserves_unmanaged_same_leaf_reference_link() {
    let tmp = TempDirGuard::new("pr101r6-personal");
    let home = tmp.path.join("home");
    let product = tmp.path.join("product");
    copy_b3_snapshot(&home, true);
    fs::create_dir_all(&product).unwrap();
    git_in(&product, &["init", "-b", "main"]);
    let refresh = || {
        let (code, out, err) = pr101sol_install_product(&product, &home, "codex", false);
        assert_eq!(code, 0, "{out}\n{err}");
    };
    refresh();
    let target = home.join("skills/engineering/verification/references");
    let personal = product.join(".agents/skills/references");
    assert!(target.is_dir() && !target.join("SKILL.md").exists());
    assert!(fs::symlink_metadata(&personal).is_err());
    create_dir_link(&personal, &target).unwrap();
    let before = fs::read_link(&personal).unwrap();

    refresh();
    assert_eq!(fs::read_link(&personal).unwrap(), before);
    assert_eq!(
        personal.canonicalize().unwrap(),
        target.canonicalize().unwrap()
    );
    assert!(product
        .join(".agents/skills/verification/SKILL.md")
        .is_file());
}

#[cfg(target_os = "linux")]
#[test]
fn pr101r6_relocation_blocks_when_entries_list_but_readlink_fails() {
    use std::os::unix::fs::PermissionsExt;

    let tmp = TempDirGuard::new("pr101r6-permission");
    let a = tmp.path.join("a");
    let b = tmp.path.join("b");
    let product = tmp.path.join("product");
    for home in [&a, &b] {
        copy_b3_snapshot(home, true);
    }
    fs::create_dir_all(&product).unwrap();
    git_in(&product, &["init", "-b", "main"]);
    let (code, out, err) = pr101sol_install_product(&product, &a, "all", false);
    assert_eq!(code, 0, "{out}\n{err}");
    let pointer = product.join(".b3/home");
    let before = fs::read(&pointer).unwrap();
    let claude = product.join(".claude/skills/verification");
    let old_link = fs::read_link(&claude).unwrap();
    let dir = product.join(".agents/skills");
    let codex = dir.join("verification");
    let codex_before = fs::read_link(&codex).unwrap();
    let perms = fs::metadata(&dir).unwrap().permissions();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o444)).unwrap();
    let listed = fs::read_dir(&dir).and_then(|it| it.collect::<std::io::Result<Vec<_>>>());
    let probe = fs::read_link(&codex);
    if probe.is_ok() {
        fs::set_permissions(&dir, perms).unwrap();
        eprintln!("Run without elevated privileges to exercise readlink denial");
        return;
    }
    let (code, out, err) = pr101sol_install_product(&product, &b, "claude", true);
    fs::set_permissions(&dir, perms).unwrap();
    assert!(!listed.unwrap().is_empty());
    assert_eq!(
        probe.unwrap_err().kind(),
        std::io::ErrorKind::PermissionDenied
    );
    assert_ne!(code, 0, "partial move should stop: {out}\n{err}");
    assert_eq!(fs::read(&pointer).unwrap(), before);
    assert_eq!(fs::read_link(&claude).unwrap(), old_link);
    assert_eq!(fs::read_link(&codex).unwrap(), codex_before);
    let (code, out, err) = pr101sol_install_product(&product, &b, "all", true);
    assert_eq!(code, 0, "retry after restoring permissions: {out}\n{err}");
}

#[cfg(target_os = "linux")]
#[test]
fn pr101r7_relocation_blocks_when_prev_home_target_is_unreadable() {
    use std::os::unix::fs::PermissionsExt;

    let tmp = TempDirGuard::new("pr101r7-target-perm");
    let a = tmp.path.join("a");
    let b = tmp.path.join("b");
    let product = tmp.path.join("product");
    for home in [&a, &b] {
        copy_b3_snapshot(home, true);
    }
    fs::create_dir_all(&product).unwrap();
    git_in(&product, &["init", "-b", "main"]);
    // Install ONLY codex from home A.
    let (code, out, err) = pr101sol_install_product(&product, &a, "codex", false);
    assert_eq!(code, 0, "{out}\n{err}");
    let pointer = product.join(".b3/home");
    let before = fs::read(&pointer).unwrap();
    let codex = product.join(".agents/skills/verification");
    let codex_before = fs::read_link(&codex).unwrap();

    // Block access to home A so reading the codex symlink succeeds, but lstat(A/skills) fails with EACCES.
    let perms = fs::metadata(&a).unwrap().permissions();
    fs::set_permissions(&a, fs::Permissions::from_mode(0o000)).unwrap();
    let probe = fs::symlink_metadata(a.join("skills"));
    if probe.is_ok() {
        fs::set_permissions(&a, perms).unwrap();
        eprintln!("Run without elevated privileges to exercise target EACCES denial");
        return;
    }

    let (code, out, err) = pr101sol_install_product(&product, &b, "claude", true);
    fs::set_permissions(&a, perms).unwrap();
    assert_eq!(
        probe.unwrap_err().kind(),
        std::io::ErrorKind::PermissionDenied
    );
    assert_ne!(
        code, 0,
        "relocation must stop when target segment inspection fails: {out}\n{err}"
    );
    assert_eq!(fs::read(&pointer).unwrap(), before);
    assert_eq!(fs::read_link(&codex).unwrap(), codex_before);
    assert!(
        fs::symlink_metadata(product.join(".claude/skills/verification")).is_err(),
        "claude links must not be created after aborted relocation"
    );

    // After restoring permissions, relocating both hosts with --host all must succeed.
    let (code, out, err) = pr101sol_install_product(&product, &b, "all", true);
    assert_eq!(code, 0, "retry after restoring permissions: {out}\n{err}");
}

#[test]
fn pr101r5_product_preserves_personal_alias_to_installed_skill() {
    let tmp = TempDirGuard::new("pr101r5-alias");
    let home = tmp.path.join("home");
    let product = tmp.path.join("product");
    copy_b3_snapshot(&home, true);
    fs::create_dir_all(&product).unwrap();
    git_in(&product, &["init", "-b", "main"]);
    let refresh = || {
        let (code, out, err) = pr101sol_install_product(&product, &home, "codex", false);
        assert_eq!(code, 0, "{out}\n{err}");
    };
    refresh();
    let official = product.join(".agents/skills/verification");
    let target = official.canonicalize().unwrap();
    assert!(target.starts_with(home.join("skills").canonicalize().unwrap()));
    let alias = product.join(".agents/skills/my-personal-verification");
    create_dir_link(&alias, &target).unwrap();
    let saved = fs::read_link(&alias).unwrap();

    refresh();
    assert_eq!(official.canonicalize().unwrap(), target);
    assert_eq!(fs::read_link(&alias).unwrap(), saved, "user alias removed");
    assert_eq!(alias.canonicalize().unwrap(), target);
}

#[cfg(target_os = "linux")]
#[test]
fn pr101r5_partial_relocation_requires_inspecting_unselected_host() {
    use std::os::unix::fs::PermissionsExt;

    let tmp = TempDirGuard::new("pr101r5-preflight");
    let a = tmp.path.join("a");
    let b = tmp.path.join("b");
    let product = tmp.path.join("product");
    for home in [&a, &b] {
        copy_b3_snapshot(home, true);
    }
    fs::create_dir_all(&product).unwrap();
    git_in(&product, &["init", "-b", "main"]);
    let (code, out, err) = pr101sol_install_product(&product, &a, "all", false);
    assert_eq!(code, 0, "{out}\n{err}");
    let pointer = product.join(".b3/home");
    let before = fs::read(&pointer).unwrap();
    let claude = product.join(".claude/skills/verification");
    let old_link = fs::read_link(&claude).unwrap();
    let other = product.join(".agents/skills");
    assert!(other.join("verification/SKILL.md").is_file());
    let perms = fs::metadata(&other).unwrap().permissions();
    fs::set_permissions(&other, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::read_dir(&other).is_ok() {
        fs::set_permissions(&other, perms).unwrap();
        eprintln!("Run as an unprivileged Linux user to exercise permission denial");
        return;
    }
    let (code, out, err) = pr101sol_install_product(&product, &b, "claude", true);
    fs::set_permissions(&other, perms).unwrap();
    assert_ne!(code, 0, "unknown Codex ownership must block: {out}\n{err}");
    assert_eq!(fs::read(&pointer).unwrap(), before);
    assert_eq!(fs::read_link(&claude).unwrap(), old_link);

    let (code, out, err) = pr101sol_install_product(&product, &b, "all", true);
    assert_eq!(code, 0, "retry after permissions restored: {out}\n{err}");
    for link in [other.join("verification"), claude] {
        assert!(link
            .canonicalize()
            .unwrap()
            .starts_with(b.canonicalize().unwrap()));
    }
}

#[test]
fn pr101r5_antigravity_relinks_manifest_skill_moved_between_categories() {
    let tmp = TempDirGuard::new("pr101r5-skill-move");
    let b3 = tmp.path.join("b3-copy");
    copy_b3_snapshot(&b3, true);
    let home = tmp.path.join("user");
    let plugin = home.join(".gemini/config/plugins/b3-harness");
    let old = b3.join("skills/engineering/pr101r5-moved");
    let new = b3.join("skills/backend/pr101r5-moved");
    write_lf(
        &old.join("SKILL.md"),
        "---\nname: pr101r5-moved\ndescription: fixture\n---\n# Moved skill\n",
    );
    let run = |action: &str, dry: bool| {
        let mut args = vec![
            "install",
            "antigravity",
            action,
            "--b3-home",
            b3.to_str().unwrap(),
            "--plugin-root",
            plugin.to_str().unwrap(),
            "--user-home",
            home.to_str().unwrap(),
        ];
        if dry {
            args.push("--dry-run");
        }
        let (code, out, err) = run_b3_env(&args, None, &[], &[]);
        assert_eq!(code, 0, "{action} dry={dry}: {out} {err}");
    };
    run("install", false);
    let link = plugin.join("skills/pr101r5-moved");
    let manifest = plugin.join(".b3-plugin-manifest");
    assert_eq!(link.canonicalize().unwrap(), old.canonicalize().unwrap());
    let before = fs::read(&manifest).unwrap();
    let original = fs::read_link(&link).unwrap();
    fs::create_dir_all(new.parent().unwrap()).unwrap();
    fs::rename(&old, &new).unwrap();
    assert!(!link.exists());
    run("update", true);
    assert_eq!(fs::read(&manifest).unwrap(), before);
    assert_eq!(fs::read_link(&link).unwrap(), original);
    run("update", false);
    assert_eq!(link.canonicalize().unwrap(), new.canonicalize().unwrap());
    let now = fs::read_to_string(&manifest).unwrap();
    assert!(now.contains("skills/backend/pr101r5-moved"), "{now}");
    assert!(!now.contains("skills/engineering/pr101r5-moved"));
    run("update", false);
}

#[test]
fn v291_b3_planner_materializes_readonly_across_host_adapters() {
    let tmp = TempDirGuard::new("v291-planner-adapters");
    let b3 = tmp.path.join("b3-copy");
    copy_b3_snapshot(&b3, true);
    let user_home = tmp.path.join("user");
    let cursor_home = user_home.join(".cursor");
    let plugin_root = user_home.join(".gemini/config/plugins/b3-harness");
    let product = tmp.path.join("product");
    fs::create_dir_all(&product).unwrap();
    git_in(&product, &["init", "-b", "main"]);

    // 1. Antigravity plugin install enforces tools: [read_file]
    let (ac, ao, ae) = run_b3_env(
        &[
            "install",
            "antigravity",
            "install",
            "--b3-home",
            b3.to_str().unwrap(),
            "--plugin-root",
            plugin_root.to_str().unwrap(),
            "--user-home",
            user_home.to_str().unwrap(),
        ],
        None,
        &[],
        &[],
    );
    assert_eq!(ac, 0, "{ao}\n{ae}");
    let ag_planner = fs::read_to_string(plugin_root.join("agents/b3-planner.md")).unwrap();
    assert!(ag_planner.contains("name: b3-planner"), "{ag_planner}");
    assert!(ag_planner.contains("subagent: true"), "{ag_planner}");
    assert!(ag_planner.contains("mainAgent: false"), "{ag_planner}");
    assert!(ag_planner.contains("tools: [read_file]"), "{ag_planner}");
    let ag_norm = ag_planner.replace("\r\n", "\n");
    let (ag_header, _) = ag_norm
        .strip_prefix("---\n")
        .and_then(|s| s.split_once("\n---"))
        .expect("Antigravity agent frontmatter");
    assert_eq!(
        ag_header.matches("\ntools:").count(),
        1,
        "Antigravity rendered planner frontmatter must emit exactly one tools: line:\n{ag_header}"
    );
    assert!(
        !ag_header.contains("Read, Glob, Grep"),
        "Antigravity frontmatter must replace canonical Claude tools: allowlist:\n{ag_header}"
    );

    // 2. Cursor global install preserves readonly: true
    let (cc, co, ce) = run_b3_env(
        &[
            "install",
            "cursor",
            "install",
            "--b3-home",
            b3.to_str().unwrap(),
            "--cursor-home",
            cursor_home.to_str().unwrap(),
            "--user-home",
            user_home.to_str().unwrap(),
        ],
        None,
        &[],
        &[],
    );
    assert_eq!(cc, 0, "{co}\n{ce}");
    let cur_planner = fs::read_to_string(cursor_home.join("agents/b3-planner.md")).unwrap();
    assert!(cur_planner.contains("name: b3-planner"), "{cur_planner}");
    assert!(cur_planner.contains("readonly: true"), "{cur_planner}");

    // 3. Claude product attach links .claude/agents/b3-planner.md
    let (pc, po, pe) = pr101sol_install_product(&product, &b3, "claude", false);
    assert_eq!(pc, 0, "{po}\n{pe}");
    let claude_planner = fs::read_to_string(product.join(".claude/agents/b3-planner.md")).unwrap();
    assert!(
        claude_planner.contains("name: b3-planner") && claude_planner.contains("readonly: true"),
        "{claude_planner}"
    );
    // Validate the effective Claude tool allowlist in the linked agent header.
    // This covers the file contract only. Live IDE smoke tests, if undertaken, are separate optional evidence.
    let normalized = claude_planner.replace("\r\n", "\n");
    let (header, _) = normalized
        .strip_prefix("---\n")
        .and_then(|s| s.split_once("\n---"))
        .expect("Claude agent frontmatter");
    let tools = header
        .lines()
        .find_map(|line| line.strip_prefix("tools:"))
        .expect("missing explicit read-only tools on the Claude planner")
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']');
    let names = tools.split(',').map(str::trim).collect::<Vec<_>>();
    assert!(names.contains(&"Read"), "{names:?}");
    assert!(
        names.iter().all(|n| matches!(*n, "Read" | "Glob" | "Grep")),
        "{names:?}"
    );
    for forbidden in ["Write", "Edit", "MultiEdit", "Bash", "Task", "Agent"] {
        assert!(
            !names.contains(&forbidden),
            "Claude planner must not allow {forbidden}: {names:?}"
        );
    }

    // 4. Sibling path: `b3 sync --host claude` on isolated b3 snapshot also links read-only planner.
    let (sc, so, se) = run_b3_env(
        &[
            "sync",
            "--repo-root",
            b3.to_str().unwrap(),
            "--host",
            "claude",
        ],
        None,
        &[],
        &[],
    );
    assert_eq!(sc, 0, "{so}\n{se}");
    let synced_claude = fs::read_to_string(b3.join(".claude/agents/b3-planner.md")).unwrap();
    assert_eq!(synced_claude, claude_planner);
}

#[test]
fn v292_build_method_sync_and_four_host_parity_no_default_implementer() {
    let tmp = TempDirGuard::new("v292-4host-parity");
    for host in ["cursor", "codex", "claude", "antigravity"] {
        let snap = tmp.path.join(format!("b3-{host}"));
        copy_b3_snapshot(&snap, true);
        let snap_s = snap.to_str().unwrap();
        let (sc, so, se) = run_b3_env(
            &["sync", "--repo-root", snap_s, "--host", host],
            None,
            &[("B3_SKIP_CONFIG_INIT", "1")],
            &[],
        );
        assert_eq!(sc, 0, "b3 sync --host {host} failed:\n{so}\n{se}");
        let (vc, vo, ve) = run_b3_env(
            &[
                "sync",
                "--repo-root",
                snap_s,
                "--host",
                host,
                "--verify-only",
            ],
            None,
            &[],
            &[],
        );
        assert_eq!(
            vc, 0,
            "b3 sync --verify-only --host {host} failed:\n{vo}\n{ve}"
        );

        // Canonical build-method.md is present and no default b3-implementer agent was materialized
        assert!(
            snap.join("skills/engineering/problem-solving/references/build-method.md")
                .is_file(),
            "{host}: missing canonical build-method.md"
        );
        assert!(
            !snap.join("agents/b3-implementer.md").exists(),
            "{host}: unexpected default b3-implementer.md"
        );
        match host {
            "cursor" => {
                assert!(snap
                    .join(".cursor/skills/engineering/problem-solving/references/build-method.md")
                    .is_file());
                assert!(!snap.join(".cursor/agents/b3-implementer.md").exists());
            }
            "codex" => {
                assert!(snap
                    .join(".agents/skills/problem-solving/references/build-method.md")
                    .is_file());
            }
            "claude" => {
                assert!(snap
                    .join(".claude/skills/problem-solving/references/build-method.md")
                    .is_file());
                assert!(!snap.join(".claude/agents/b3-implementer.md").exists());
            }
            "antigravity" => {
                let manifest = fs::read_to_string(snap.join(".agents/skills.json")).unwrap();
                assert!(manifest.contains("skills/engineering"));
                assert!(manifest.contains("adapters/command-skills"));
            }
            _ => unreachable!(),
        }
    }
}

#[test]
fn ia07_all_five_readonly_agents_declare_claude_and_antigravity_readonly_tools() {
    let tmp = TempDirGuard::new("ia07-ro-agents");
    let snap = tmp.path.join("b3");
    copy_b3_snapshot(&snap, true);

    // 1. Sync Claude host and verify all 5 read-only agents expose `readonly: true` + `tools: Read, Glob, Grep`.
    let (sc, so, se) = run_b3_env(
        &[
            "sync",
            "--host",
            "claude",
            "--repo-root",
            snap.to_str().unwrap(),
        ],
        None,
        &[],
        &[],
    );
    assert_eq!(sc, 0, "claude sync failed: {so}\n{se}");

    let readonly_roles = [
        "b3-planner.md",
        "b3-reviewer.md",
        "b3-security-reviewer.md",
        "b3-architecture-reviewer.md",
        "b3-performance-reviewer.md",
    ];
    for role in readonly_roles {
        let raw = fs::read_to_string(snap.join(".claude/agents").join(role)).unwrap();
        assert!(
            raw.contains("readonly: true"),
            "{role} missing readonly: true"
        );
        assert!(
            raw.contains("tools: Read, Glob, Grep"),
            "{role} missing Claude read-only tool allowlist"
        );
    }
    let fixer = fs::read_to_string(snap.join(".claude/agents/b3-fixer.md")).unwrap();
    assert!(fixer.contains("readonly: false"));
    assert!(!fixer.contains("tools: Read, Glob, Grep"));

    // 2. Generate Antigravity plugin and verify all 5 read-only agents emit `tools: [read_file]`
    //    while `b3-fixer.md` retains write tools.
    let agy_out = tmp.path.join("agy-plugin");
    let agy_home = tmp.path.join("agy-home");
    fs::create_dir_all(&agy_home).unwrap();
    let (ac, ao, ae) = run_b3_env(
        &[
            "install",
            "antigravity",
            "install",
            "--b3-home",
            snap.to_str().unwrap(),
            "--plugin-root",
            agy_out.to_str().unwrap(),
            "--user-home",
            agy_home.to_str().unwrap(),
        ],
        None,
        &[],
        &[],
    );
    assert_eq!(ac, 0, "antigravity plugin gen failed: {ao}\n{ae}");
    for role in readonly_roles {
        let raw = fs::read_to_string(agy_out.join("agents").join(role)).unwrap();
        assert!(
            raw.contains("tools: [read_file]"),
            "Antigravity {role} must restrict to [read_file]: {raw}"
        );
    }
    let agy_fixer = fs::read_to_string(agy_out.join("agents/b3-fixer.md")).unwrap();
    assert!(agy_fixer.contains("edit_file") && agy_fixer.contains("write_file"));
}

#[test]
fn v298_f01_optional_adapter_init_obeys_config_transaction_lock() {
    let tmp = TempDirGuard::new("v298-adapter-config-lock");
    let sync_fx = tmp.path.join("sync");
    copy_b3_snapshot(&sync_fx, true);
    let home = tmp.path.join("home");
    fs::create_dir_all(&home).unwrap();
    let cfg = home.join("config.toml");
    let lock = home.join(".b3-config.write-lock");
    fs::write(&lock, "interrupted-fixture-owner\n").unwrap();
    let args = [
        "sync",
        "--repo-root",
        sync_fx.to_str().unwrap(),
        "--host",
        "cursor",
    ];
    let env = [("B3_CONFIG_PERSONAL", cfg.to_str().unwrap())];
    let remove = ["B3_SKIP_CONFIG_INIT", "B3_CONFIG_PERSONAL"];
    let (rc, out, err) = run_b3_env(&args, None, &env, &remove);
    assert_eq!(
        rc, 0,
        "optional config initialization is nonfatal: {out}\n{err}"
    );
    assert!(
        format!("{out}\n{err}").contains("config write lock held"),
        "{out}\n{err}"
    );
    assert!(
        !cfg.exists(),
        "optional initializer must not bypass a held transaction lock"
    );
    assert_eq!(
        fs::read_to_string(&lock).unwrap(),
        "interrupted-fixture-owner\n"
    );
    fs::remove_file(&lock).unwrap();
    let (rc, out, err) = run_b3_env(&args, None, &env, &remove);
    assert_eq!(rc, 0, "{out}\n{err}");
    assert!(fs::read_to_string(&cfg).unwrap().contains("[models]"));
    assert!(!lock.exists());
}

#[test]
fn v2911_t015_portable_local_pointer_preserves_tracked_home_and_index() {
    let tmp = TempDirGuard::new("v2911-t015-f05");
    let home_a = tmp.path.join("canonical-a");
    let home_b = tmp.path.join("canonical-b");
    copy_b3_snapshot(&home_a, true);
    copy_b3_snapshot(&home_b, true);

    let prod_a = tmp.path.join("product-a");
    let prod = tmp.path.join("product-b");
    fs::create_dir_all(&prod_a).unwrap();
    git_in(&prod_a, &["init", "-b", "main"]);
    git_in(&prod_a, &["config", "user.email", "test@example.com"]);
    git_in(&prod_a, &["config", "user.name", "Test"]);
    write_lf(&prod_a.join("AGENTS.md"), "# User AGENTS\n");
    write_lf(&prod_a.join("app.txt"), "hello\n");

    // 1. Initial attach to A, then track & commit .b3/home (legacy tracked pointer).
    let (c1, o1, e1) = run_b3_env(
        &[
            "install",
            "product",
            "--product-root",
            prod_a.to_str().unwrap(),
            "--host",
            "codex",
            "--b3-home",
            home_a.to_str().unwrap(),
        ],
        None,
        &[],
        &["B3_HOME"],
    );
    assert_eq!(c1, 0, "initial attach failed: {o1}\n{e1}");
    assert!(prod_a.join(".b3/home").is_file());
    assert!(
        fs::read_to_string(prod_a.join(".gitignore"))
            .unwrap()
            .contains(".b3/home.local"),
        ".gitignore must ignore .b3/home.local"
    );
    git_in(
        &prod_a,
        &["add", "AGENTS.md", "app.txt", ".gitignore", ".b3/home"],
    );
    git_in(&prod_a, &["commit", "-m", "track legacy .b3/home"]);

    // Clone to a second checkout (same commit, no gitignored .agents/skills yet).
    git_in(
        &tmp.path,
        &[
            "-c",
            "protocol.file.allow=always",
            "clone",
            prod_a.to_str().unwrap(),
            prod.to_str().unwrap(),
        ],
    );
    let tracked_before = fs::read(prod.join(".b3/home")).unwrap();
    let index_before = fs::read(prod.join(".git/index")).unwrap();
    let agents_before = fs::read(prod.join("AGENTS.md")).unwrap();

    // 2. Reattach same checkout against canonical B without --force:
    //    must write untracked .b3/home.local, keep tracked .b3/home and Git index untouched.
    let (c2, o2, e2) = run_b3_env(
        &[
            "install",
            "product",
            "--product-root",
            prod.to_str().unwrap(),
            "--host",
            "codex",
            "--b3-home",
            home_b.to_str().unwrap(),
        ],
        None,
        &[],
        &["B3_HOME"],
    );
    assert_eq!(c2, 0, "portable local pointer attach failed: {o2}\n{e2}");
    assert!(
        o2.contains("LEGACY_POINTER_NOTICE:") && o2.contains("git rm --cached .b3/home"),
        "expected migration guidance in output: {o2}"
    );
    assert!(prod.join(".b3/home.local").is_file());
    assert_eq!(
        fs::read(prod.join(".b3/home")).unwrap(),
        tracked_before,
        "tracked .b3/home must remain byte-identical"
    );
    assert_eq!(
        fs::read(prod.join(".git/index")).unwrap(),
        index_before,
        "Git index must not be modified"
    );
    assert_eq!(
        fs::read(prod.join("AGENTS.md")).unwrap(),
        agents_before,
        "user AGENTS.md must be preserved"
    );
    let diff_out = git_in(&prod, &["diff", "--name-only"]);
    assert!(
        diff_out.trim().is_empty(),
        "tracked files must remain clean, got: {diff_out}"
    );
    // 3. .b3/home.local must be gitignored.
    let status_out = git_in(&prod, &["status", "--porcelain"]);
    assert!(
        !status_out.contains(".b3/home.local"),
        ".b3/home.local must be gitignored, got: {status_out}"
    );

    // 4. Dry-run without --b3-home resolves to B via .b3/home.local (precedence over tracked .b3/home).
    let (c3, o3, e3) = run_b3_env(
        &[
            "install",
            "product",
            "--product-root",
            prod.to_str().unwrap(),
            "--host",
            "codex",
            "--dry-run",
        ],
        None,
        &[],
        &["B3_HOME"],
    );
    assert_eq!(c3, 0, "auto resolve via .b3/home.local failed: {o3}\n{e3}");
    assert!(
        o3.contains("canonical-b"),
        "expected .b3/home.local to resolve canonical-b: {o3}"
    );

    // 5. Missing target in .b3/home.local + missing legacy target produces actionable pointer diagnostic
    //    when invoked from an installed binary outside a B3 checkout.
    let bin_dir = tmp.path.join("isolated-bin");
    fs::create_dir_all(&bin_dir).unwrap();
    let iso_bin = bin_dir.join(if cfg!(windows) { "b3.exe" } else { "b3" });
    fs::copy(b3_bin(), &iso_bin).unwrap();
    let missing_dir = tmp.path.join("deleted-canonical");
    write_lf(
        &prod.join(".b3/home.local"),
        &format!("{}\n", missing_dir.display()),
    );
    fs::remove_dir_all(&home_a).unwrap();
    let mut cmd4 = std::process::Command::new(&iso_bin);
    cmd4.current_dir(&tmp.path)
        .args([
            "install",
            "product",
            "--product-root",
            prod.to_str().unwrap(),
            "--host",
            "codex",
            "--dry-run",
        ])
        .env("HOME", &tmp.path)
        .env("USERPROFILE", &tmp.path)
        .env_remove("B3_HOME");
    let out4 = common::copied_executable_output(&mut cmd4).expect("run isolated b3");
    assert_eq!(
        out4.status.code(),
        Some(1),
        "missing pointer target must fail"
    );
    let combined4 = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out4.stdout),
        String::from_utf8_lossy(&out4.stderr)
    );
    assert!(
        combined4.contains("B3Home directory invalid or missing:")
            && combined4.contains(".b3/home.local points to invalid or missing path"),
        "expected actionable missing-pointer diagnostic, got: {combined4}"
    );

    // 6. Negative: UNC path in .b3/home.local is safely ignored/rejected.
    write_lf(&prod.join(".b3/home.local"), "\\\\evil-server\\share\\b3\n");
    let mut cmd5 = std::process::Command::new(&iso_bin);
    cmd5.current_dir(&tmp.path)
        .args([
            "install",
            "product",
            "--product-root",
            prod.to_str().unwrap(),
            "--host",
            "codex",
            "--dry-run",
        ])
        .env("HOME", &tmp.path)
        .env("USERPROFILE", &tmp.path)
        .env_remove("B3_HOME");
    let out5 = common::copied_executable_output(&mut cmd5).expect("run isolated b3 UNC");
    assert_eq!(
        out5.status.code(),
        Some(1),
        "UNC .b3/home.local must not resolve"
    );
}

#[test]
fn v2911_f05_legacy_gitignore_precedence_post_migration_and_fallback() {
    let tmp = TempDirGuard::new("v2911-f05-install-matrix");
    let home_a = tmp.path.join("canonical-a");
    let home_b = tmp.path.join("canonical-b");
    let home_c = tmp.path.join("canonical-c");
    copy_b3_snapshot(&home_a, true);
    copy_b3_snapshot(&home_b, true);
    copy_b3_snapshot(&home_c, true);

    // 1. Genuine v2.9.10 legacy checkout: .gitignore lacks `.b3/home.local`, `.b3/home` is tracked.
    let prod = tmp.path.join("legacy-prod");
    fs::create_dir_all(prod.join(".b3")).unwrap();
    git_in(&prod, &["init", "-b", "main"]);
    git_in(&prod, &["config", "user.email", "test@example.com"]);
    git_in(&prod, &["config", "user.name", "Test"]);
    write_lf(&prod.join("AGENTS.md"), "# User AGENTS\n");
    write_lf(
        &prod.join(".gitignore"),
        "# B3: commit .b3/home and .b3/policy.toml; keep local preferences private\n.b3/pr-feedback/\n.b3/config.toml\n",
    );
    write_lf(&prod.join(".b3/home"), &format!("{}\n", home_a.display()));
    git_in(&prod, &["add", "AGENTS.md", ".gitignore", ".b3/home"]);
    git_in(&prod, &["commit", "-m", "v2.9.10 legacy tracked pointer"]);
    let tracked_home_before = fs::read(prod.join(".b3/home")).unwrap();
    let index_before = fs::read(prod.join(".git/index")).unwrap();

    // Dry-run must not mutate filesystem at all.
    let (cd, od, ed) = run_b3_env(
        &[
            "install",
            "product",
            "--product-root",
            prod.to_str().unwrap(),
            "--host",
            "codex",
            "--b3-home",
            home_b.to_str().unwrap(),
            "--dry-run",
        ],
        None,
        &[],
        &["B3_HOME"],
    );
    assert_eq!(cd, 0, "dry-run failed: {od}\n{ed}");
    assert!(
        !prod.join(".b3/home.local").exists(),
        "dry-run must not create .b3/home.local"
    );
    assert!(!fs::read_to_string(prod.join(".gitignore"))
        .unwrap()
        .contains(".b3/home.local"));

    // Live attach against B: upgrades .gitignore once, writes .b3/home.local, keeps tracked .b3/home & index untouched.
    let (c1, o1, e1) = run_b3_env(
        &[
            "install",
            "product",
            "--product-root",
            prod.to_str().unwrap(),
            "--host",
            "codex",
            "--b3-home",
            home_b.to_str().unwrap(),
        ],
        None,
        &[],
        &["B3_HOME"],
    );
    assert_eq!(c1, 0, "attach B failed: {o1}\n{e1}");
    assert_eq!(
        fs::read(prod.join(".b3/home")).unwrap(),
        tracked_home_before
    );
    assert_eq!(fs::read(prod.join(".git/index")).unwrap(), index_before);
    let gi_once = fs::read_to_string(prod.join(".gitignore")).unwrap();
    assert_eq!(
        gi_once
            .lines()
            .filter(|l| l.trim() == ".b3/home.local")
            .count(),
        1,
        "must add .b3/home.local exactly once"
    );

    // Reinstall same B is idempotent and does not duplicate .gitignore entries.
    let (c2, o2, e2) = run_b3_env(
        &[
            "install",
            "product",
            "--product-root",
            prod.to_str().unwrap(),
            "--host",
            "codex",
            "--b3-home",
            home_b.to_str().unwrap(),
        ],
        None,
        &[],
        &["B3_HOME"],
    );
    assert_eq!(c2, 0, "idempotent reinstall failed: {o2}\n{e2}");
    let gi_twice = fs::read_to_string(prod.join(".gitignore")).unwrap();
    assert_eq!(
        gi_twice, gi_once,
        "reinstall must not duplicate .gitignore lines"
    );

    // 2. Pointer precedence: --b3-home > B3_HOME env > .b3/home.local > .b3/home.
    let (ce, oe, ee) = run_b3_env(
        &[
            "install",
            "product",
            "--product-root",
            prod.to_str().unwrap(),
            "--host",
            "codex",
            "--dry-run",
            "--force",
        ],
        None,
        &[("B3_HOME", home_c.to_str().unwrap())],
        &[],
    );
    assert_eq!(ce, 0, "B3_HOME env precedence failed: {oe}\n{ee}");
    assert!(
        oe.contains("canonical-c"),
        "B3_HOME env must override .b3/home.local: {oe}"
    );

    // 3. Invalid .b3/home.local falls back to valid legacy .b3/home (resolution), while empty .b3/home.local refuses overwrite without --force.
    let fb_prod = tmp.path.join("fallback-prod");
    fs::create_dir_all(fb_prod.join(".b3")).unwrap();
    write_lf(
        &fb_prod.join(".b3/home"),
        &format!("{}\n", home_a.display()),
    );
    write_lf(
        &fb_prod.join(".b3/home.local"),
        &format!("{}\n", tmp.path.join("missing-b").display()),
    );
    let (cf, of, ef) = run_b3_env(
        &[
            "install",
            "product",
            "--product-root",
            fb_prod.to_str().unwrap(),
            "--host",
            "codex",
            "--dry-run",
            "--force",
        ],
        None,
        &[],
        &["B3_HOME"],
    );
    assert_eq!(
        cf, 0,
        "fallback to valid legacy .b3/home failed: {of}\n{ef}"
    );
    assert!(
        of.contains("canonical-a"),
        "invalid .b3/home.local must fall back to valid .b3/home: {of}"
    );

    write_lf(&prod.join(".b3/home.local"), "\n");
    let (cemp, _, _) = run_b3_env(
        &[
            "install",
            "product",
            "--product-root",
            prod.to_str().unwrap(),
            "--host",
            "codex",
            "--b3-home",
            home_b.to_str().unwrap(),
        ],
        None,
        &[],
        &["B3_HOME"],
    );
    assert_eq!(
        cemp, 1,
        "empty .b3/home.local must refuse overwrite without --force"
    );

    // 4. Post-migration: untrack & remove `.b3/home`, leave only `.b3/home.local`, reinstall -> must NOT resurrect `.b3/home`.
    write_lf(
        &prod.join(".b3/home.local"),
        &format!("{}\n", home_b.display()),
    );
    git_in(&prod, &["rm", "-f", ".b3/home"]);
    git_in(&prod, &["commit", "-m", "remove legacy .b3/home"]);
    assert!(!prod.join(".b3/home").exists());

    let (cm, om, em) = run_b3_env(
        &[
            "install",
            "product",
            "--product-root",
            prod.to_str().unwrap(),
            "--host",
            "codex",
            "--b3-home",
            home_b.to_str().unwrap(),
        ],
        None,
        &[],
        &["B3_HOME"],
    );
    assert_eq!(cm, 0, "post-migration reinstall failed: {om}\n{em}");
    assert!(
        !prod.join(".b3/home").exists(),
        "post-migration reinstall must not resurrect .b3/home"
    );
    assert!(prod.join(".b3/home.local").is_file());
    assert_eq!(
        fs::read_to_string(prod.join("AGENTS.md")).unwrap(),
        "# User AGENTS\n"
    );
}
