use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
};

fn binary() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_pickcheck"));
    command
        .env_remove("TALANTON_HOME")
        .env_remove("PICKCHECK_HOME");
    command
}

#[test]
fn check_exit_codes_follow_contract() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("note.txt"), "unverified").unwrap();
    assert_eq!(
        binary()
            .current_dir(dir.path())
            .args(["check", "note.txt"])
            .status()
            .unwrap()
            .code(),
        Some(0)
    );
    fs::write(dir.path().join("bad.js"), complex_function()).unwrap();
    assert_eq!(
        binary()
            .current_dir(dir.path())
            .args(["check", "bad.js"])
            .status()
            .unwrap()
            .code(),
        Some(1)
    );
    fs::write(dir.path().join("config.json"), r#"{"unknown":true}"#).unwrap();
    assert_eq!(
        binary()
            .current_dir(dir.path())
            .args(["check", "--config", "config.json", "bad.js"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .unwrap()
            .code(),
        Some(2)
    );
    fs::write(
        dir.path().join("config.json"),
        r#"{"tests":{"exempt":["depth"]}}"#,
    )
    .unwrap();
    let invalid_exempt =
        command_output(dir.path(), &["check", "--config", "config.json", "bad.js"]);
    assert_eq!(invalid_exempt.status.code(), Some(2));
    let error = String::from_utf8_lossy(&invalid_exempt.stderr);
    assert!(error.contains("tests.exempt") && error.contains("depth"));
    assert_eq!(
        binary()
            .current_dir(dir.path())
            .args(["check", "missing.js"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .unwrap()
            .code(),
        Some(2)
    );
}

#[test]
fn readability_metrics_use_default_limits_and_json_violation_shape() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("boolean.js"),
        "function opaque(a,b,c,d,e) { return a && b && c && d && e; }\n",
    )
    .unwrap();
    fs::write(
        dir.path().join("widget.dart"),
        "class Screen { Widget build(context) => A(child: B(child: C(child: D(child: E(child: F(child: G(child: H(child: I())))))))); }\n",
    )
    .unwrap();

    let output = command_output(
        dir.path(),
        &["check", "--format", "json", "boolean.js", "widget.dart"],
    );
    assert_eq!(output.status.code(), Some(1));
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let violations = report["violations"].as_array().unwrap();
    assert!(
        violations.iter().any(|item| {
            item["metric"] == "bool_ops" && item["value"] == 4 && item["limit"] == 3
        })
    );
    assert!(violations.iter().any(|item| {
        item["metric"] == "widget_depth" && item["value"] == 9 && item["limit"] == 7
    }));
}

#[test]
fn changed_results_are_repo_root_keyed_from_nested_cwd() {
    let dir = tempfile::tempdir().unwrap();
    let nested = dir.path().join("src/sub");
    fs::create_dir_all(&nested).unwrap();
    fs::write(
        dir.path().join(".pickcheck.json"),
        r#"{"limits":{"depth":0}}"#,
    )
    .unwrap();
    let top = dir.path().join("top.js");
    let tracked = nested.join("x.js");
    fs::write(&top, "function top() { return 1; }\n").unwrap();
    fs::write(&tracked, "function tracked() { return 1; }\n").unwrap();
    git(dir.path(), &["init", "-q"]);
    git(dir.path(), &["config", "user.email", "test@example.com"]);
    git(dir.path(), &["config", "user.name", "Test"]);
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "-qm", "initial"]);
    let complex = "function changed(x) { if (x) return 1; return 0; }\n";
    fs::write(&top, complex).unwrap();
    fs::write(&tracked, complex).unwrap();
    fs::write(nested.join("new.js"), complex).unwrap();
    fs::write(dir.path().join(".gitignore"), "src/\n").unwrap();
    git(dir.path(), &["config", "diff.noprefix", "true"]);
    git(dir.path(), &["config", "diff.external", "/bin/false"]);

    let root = command_output(dir.path(), &["check", "--changed"]);
    let child = command_output(&nested, &["check", "--changed"]);
    let root_text = String::from_utf8(root.stdout).unwrap();
    let child_text = String::from_utf8(child.stdout).unwrap();
    for expected in ["top.js", &native("src/sub/x.js")] {
        assert!(
            root_text.contains(expected),
            "missing {expected}; stdout: {root_text}; stderr: {}",
            String::from_utf8_lossy(&root.stderr)
        );
    }
    for expected in [&native("../../top.js"), "x.js"] {
        assert!(
            child_text.contains(expected),
            "missing {expected}; stdout: {child_text}; stderr: {}",
            String::from_utf8_lossy(&child.stderr)
        );
    }
    assert!(!root_text.contains("new.js"), "stdout: {root_text}");
    assert!(!child_text.contains("new.js"), "stdout: {child_text}");
}

#[test]
fn changed_outside_git_fails_without_scanning() {
    let dir = tempfile::tempdir().unwrap();
    let child = dir.path().join("child");
    fs::create_dir(&child).unwrap();
    fs::write(child.join("bad.js"), complex_function()).unwrap();

    let output = command_output(dir.path(), &["check", "--changed"]);

    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(error.contains("--changed requires a Git repository with HEAD"));
    assert!(!error.contains("bad.js"));
}

#[test]
fn changed_without_head_fails_without_scanning() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("bad.js"), complex_function()).unwrap();
    git(dir.path(), &["init", "-q"]);

    let output = command_output(dir.path(), &["check", "--changed"]);

    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    assert!(
        String::from_utf8_lossy(&output.stderr)
            .contains("--changed requires a Git repository with HEAD")
    );
}

#[test]
fn changed_defaults_to_summary_and_verbose_requires_a_file() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("bad.js");
    fs::write(&file, "function bad(x) { return x; }\n").unwrap();
    git(dir.path(), &["init", "-q"]);
    git(dir.path(), &["config", "user.email", "test@example.com"]);
    git(dir.path(), &["config", "user.name", "Test"]);
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "-qm", "initial"]);
    fs::write(&file, complex_function()).unwrap();

    let summary = command_output(dir.path(), &["check", "--changed"]);
    let summary_text = String::from_utf8_lossy(&summary.stdout);
    assert_eq!(summary.status.code(), Some(1));
    assert!(summary_text.contains("FAIL 1 changed file, 1 function, 1 violation"));
    assert!(summary_text.contains("FAIL bad.js  1 function, 1 violation"));
    assert!(!summary_text.contains("bad.js:1 bad"));

    let unscoped = command_output(dir.path(), &["check", "--changed", "--verbose"]);
    assert_eq!(unscoped.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&unscoped.stderr)
            .contains("--changed --verbose requires at least one explicit file")
    );

    let directory = command_output(dir.path(), &["check", "--changed", "--verbose", "."]);
    assert_eq!(directory.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&directory.stderr)
            .contains("--changed --verbose accepts files, not directories")
    );

    let verbose = command_output(dir.path(), &["check", "--changed", "--verbose", "bad.js"]);
    assert_eq!(verbose.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&verbose.stdout).contains("FAIL bad.js:1 bad"));

    let explicit_summary = command_output(dir.path(), &["check", "--summary", "bad.js"]);
    assert_eq!(explicit_summary.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&explicit_summary.stdout)
            .contains("FAIL bad.js  1 function, 1 violation")
    );

    let incompatible = command_output(
        dir.path(),
        &["check", "--summary", "--format", "json", "bad.js"],
    );
    assert_eq!(incompatible.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&incompatible.stderr).contains("cannot be used with --format json")
    );
}

#[test]
fn base_covers_the_branch_since_its_fork_point() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let simple = "function simple() { return 1; }\n";
    let complex = "function changed(x) { if (x) return 1; return 0; }\n";
    fs::write(root.join(".pickcheck.json"), r#"{"limits":{"depth":0}}"#).unwrap();
    fs::write(root.join("working.js"), simple).unwrap();
    fs::write(root.join("staged.js"), simple).unwrap();
    fs::write(root.join("mainline.js"), simple).unwrap();
    init_repo(root);
    commit_all(root, "initial");
    git(root, &["checkout", "-qb", "feature"]);
    fs::write(root.join("committed.js"), complex).unwrap();
    commit_all(root, "feature");
    git(root, &["checkout", "-q", "main"]);
    fs::write(root.join("mainline.js"), complex).unwrap();
    commit_all(root, "mainline");
    git(root, &["checkout", "-q", "feature"]);
    fs::write(root.join("working.js"), complex).unwrap();
    fs::write(root.join("staged.js"), complex).unwrap();
    git(root, &["add", "staged.js"]);
    fs::write(root.join("untracked.js"), complex).unwrap();

    let base = command_output(root, &["check", "--base", "main"]);
    let text = String::from_utf8_lossy(&base.stdout);
    assert_eq!(
        base.status.code(),
        Some(1),
        "stderr: {}",
        String::from_utf8_lossy(&base.stderr)
    );
    assert!(text.starts_with("FAIL 4 changed files, 4 functions, 4 violations\n"));
    for expected in ["committed.js", "working.js", "staged.js", "untracked.js"] {
        assert!(
            text.contains(&format!("FAIL {expected}  ")),
            "stdout: {text}"
        );
    }
    assert!(!text.contains("mainline.js"), "stdout: {text}");
    assert!(text.ends_with("DETAILS pickcheck check --base main --verbose <file>\n"));
    let both = command_output(root, &["check", "--changed", "--base", "main"]);
    assert_eq!(both.stdout, base.stdout);

    let head = String::from_utf8(command_output(root, &["check", "--changed"]).stdout).unwrap();
    assert!(!head.contains("committed.js"), "stdout: {head}");

    let verbose = command_output(
        root,
        &["check", "--base", "main", "--verbose", "committed.js"],
    );
    assert_eq!(verbose.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&verbose.stdout).contains("FAIL committed.js:1 changed"));

    commit_all(root, "feature work");
    git(root, &["checkout", "-qb", "stacked"]);
    fs::write(root.join("stacked.js"), complex).unwrap();
    commit_all(root, "stacked");
    let stacked =
        String::from_utf8(command_output(root, &["check", "--base", "feature"]).stdout).unwrap();
    assert!(stacked.starts_with("FAIL 1 changed file, 1 function, 1 violation\n"));
    assert!(stacked.contains("FAIL stacked.js  "), "stdout: {stacked}");
    let whole =
        String::from_utf8(command_output(root, &["check", "--base", "main"]).stdout).unwrap();
    assert!(whole.starts_with("FAIL 5 changed files"), "stdout: {whole}");
}

#[test]
fn base_follows_renames_and_reports_only_edited_functions() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let function = |name: &str, value: usize| {
        format!("function {name}(x) {{ if (x) return {value}; return 0; }}\n")
    };
    let kept = (0..8)
        .map(|index| function(&format!("kept{index}"), 1))
        .collect::<String>();
    fs::write(root.join(".pickcheck.json"), r#"{"limits":{"depth":0}}"#).unwrap();
    fs::write(
        root.join("legacy.js"),
        format!("{kept}{}", function("edited", 1)),
    )
    .unwrap();
    init_repo(root);
    git(root, &["config", "diff.renames", "false"]);
    commit_all(root, "initial");
    git(root, &["checkout", "-qb", "feature"]);
    git(root, &["mv", "legacy.js", "moved.js"]);
    fs::write(
        root.join("moved.js"),
        format!("{kept}{}", function("edited", 2)),
    )
    .unwrap();
    commit_all(root, "rename");

    let output = command_output(root, &["check", "--base", "main", "--verbose", "moved.js"]);
    let text = String::from_utf8_lossy(&output.stdout);
    assert_eq!(
        output.status.code(),
        Some(1),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(text.contains("FAIL moved.js:9 edited"), "stdout: {text}");
    assert!(!text.contains("kept"), "stdout: {text}");
}

#[test]
fn base_rejects_unknown_refs_options_and_unrelated_history() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("bad.js"), complex_function()).unwrap();
    init_repo(root);
    commit_all(root, "initial");
    git(root, &["checkout", "-q", "--orphan", "unrelated"]);
    commit_all(root, "unrelated");
    git(root, &["checkout", "-q", "main"]);

    for (base, error) in [
        ("missing", "--base missing does not name a commit"),
        ("--output=leak", "--base --output=leak is not a Git ref"),
        ("unrelated", "--base unrelated has no merge base with HEAD"),
        ("", "--base needs a Git ref"),
    ] {
        let output = command_output(root, &["check", &format!("--base={base}")]);
        assert_eq!(output.status.code(), Some(2), "base {base}");
        assert!(output.stdout.is_empty(), "base {base}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains(error), "base {base}; stderr: {stderr}");
    }
    assert!(!root.join("leak").exists());

    let verbose = command_output(root, &["check", "--base", "main", "--verbose"]);
    assert_eq!(verbose.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&verbose.stderr)
            .contains("--base --verbose requires at least one explicit file")
    );
    let outside = tempfile::tempdir().unwrap();
    let output = command_output(outside.path(), &["check", "--base", "main"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains(
        "--base requires a Git repository with HEAD; run from a repository or omit --base"
    ));
}

#[test]
fn changed_explicit_paths_normalize_parent_components() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    fs::create_dir(&src).unwrap();
    fs::write(src.join("tracked.js"), "function tracked() { return 1; }\n").unwrap();
    git(dir.path(), &["init", "-q"]);
    git(dir.path(), &["config", "user.email", "test@example.com"]);
    git(dir.path(), &["config", "user.name", "Test"]);
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "-qm", "initial"]);
    fs::write(dir.path().join("untracked.js"), complex_function()).unwrap();

    for path in ["../untracked.js", ".."] {
        let output = command_output(&src, &["check", "--changed", path]);
        assert_eq!(output.status.code(), Some(1), "path: {path}");
        assert!(
            String::from_utf8_lossy(&output.stdout).contains(&native("../untracked.js")),
            "path: {path}; stdout: {}; stderr: {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

/// A changed line that looks like a file header, and a path that Git quotes,
/// keep their hunks: `check --changed` reports the new function in each.
#[test]
fn changed_hunks_survive_header_like_lines_and_quoted_paths() {
    let clean = "function ok(x) {\n  return 1;\n}\n";
    let bad = "function bad(p0, p1, p2, p3, p4, p5, p6) {\n  return p0;\n}\n";
    // Windows file names cannot hold a tab or a quote.
    let names: &[&str] = if cfg!(unix) {
        &["a.js", "we\"ird.js", "a\tb.js"]
    } else {
        &["a.js"]
    };
    for name in names {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let base = format!("{clean}{}// end\n", "\n".repeat(7));
        fs::write(root.join(name), &base).unwrap();
        init_repo(root);
        commit_all(root, "initial");
        let grown = format!("/*\n++ /dev/null\n*/\n{base}{bad}");
        fs::write(root.join(name), grown).unwrap();
        let output = command_output(root, &["check", "--changed", "--format", "json"]);
        assert_eq!(output.status.code(), Some(1), "{name}");
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(report["violations"][0]["function"], "bad", "{name}");
        assert_eq!(report["violations"][0]["file"], *name, "{name}");
    }
}

#[test]
fn changed_config_note_covers_deleted_and_renamed_configs() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("pkg")).unwrap();
    fs::create_dir_all(root.join("other")).unwrap();
    fs::write(
        root.join("pkg/.pickcheck.json"),
        r#"{"limits":{"depth":4}}"#,
    )
    .unwrap();
    fs::write(root.join("other/keep.txt"), "keep\n").unwrap();
    fs::write(root.join("notes.txt"), "notes\n").unwrap();
    // Windows file names cannot hold a tab.
    let tab_dir = root.join("tab\tdir");
    if cfg!(unix) {
        fs::create_dir_all(&tab_dir).unwrap();
        fs::write(tab_dir.join(".pickcheck.json"), "{}").unwrap();
    }
    init_repo(root);
    commit_all(root, "initial");

    // A tab makes Git quote patch headers, and an empty file has none.
    if cfg!(unix) {
        fs::write(tab_dir.join(".pickcheck.json"), r#"{"limits":{"depth":3}}"#).unwrap();
        let quoted = command_output(root, &["check", "--changed"]);
        assert!(
            String::from_utf8_lossy(&quoted.stderr)
                .contains("note: .pickcheck.json changed in this diff")
        );
        git(root, &["reset", "-q", "--hard"]);
    }
    fs::write(root.join("other/.pickcheck.json"), "").unwrap();
    git(root, &["add", "other/.pickcheck.json"]);
    let empty = command_output(root, &["check", "--changed"]);
    assert!(
        String::from_utf8_lossy(&empty.stderr)
            .contains("note: .pickcheck.json changed in this diff")
    );
    git(root, &["reset", "-q", "--hard"]);

    for (change, noted) in [
        (&["rm", "-q", "pkg/.pickcheck.json"][..], true),
        (
            &["mv", "pkg/.pickcheck.json", "other/.pickcheck.json"][..],
            true,
        ),
        (&["mv", "pkg/.pickcheck.json", "pkg/old.json"][..], true),
        (&["rm", "-q", "notes.txt"][..], false),
        (&["mv", "notes.txt", "notes.md"][..], false),
    ] {
        git(root, change);
        let output = command_output(root, &["check", "--changed"]);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(
            stderr.contains("note: .pickcheck.json changed in this diff"),
            noted,
            "git {change:?}; stderr: {stderr}"
        );
        git(root, &["reset", "-q", "--hard"]);
    }

    git(root, &["checkout", "-qb", "feature"]);
    git(root, &["mv", "pkg/.pickcheck.json", "pkg/old.json"]);
    commit_all(root, "park config");
    git(root, &["mv", "pkg/old.json", "pkg/.pickcheck.json"]);
    let renamed_to = command_output(root, &["check", "--changed"]);
    assert!(
        String::from_utf8_lossy(&renamed_to.stderr)
            .contains("note: .pickcheck.json changed in this diff")
    );
    git(root, &["reset", "-q", "--hard"]);

    // Against main, the parked and then removed config is a plain deletion.
    git(root, &["rm", "-q", "pkg/old.json"]);
    commit_all(root, "drop config");
    let base = command_output(root, &["check", "--base", "main"]);
    assert!(
        String::from_utf8_lossy(&base.stderr)
            .contains("note: .pickcheck.json changed in this diff")
    );
}

#[test]
fn changed_config_is_noted_in_text_and_json_reports() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join(".pickcheck.json");
    fs::write(&config, r#"{"limits":{"depth":4}}"#).unwrap();
    git(dir.path(), &["init", "-q"]);
    git(dir.path(), &["config", "user.email", "test@example.com"]);
    git(dir.path(), &["config", "user.name", "Test"]);
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "-qm", "initial"]);
    fs::write(&config, r#"{"limits":{"depth":3}}"#).unwrap();

    let text = command_output(dir.path(), &["check", "--changed"]);
    assert!(
        String::from_utf8_lossy(&text.stderr)
            .contains("note: .pickcheck.json changed in this diff")
    );
    let json = command_output(dir.path(), &["check", "--changed", "--format", "json"]);
    let report: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(
        report["notes"],
        serde_json::json!([".pickcheck.json changed in this diff"])
    );
}

#[test]
fn changed_ignored_paths_are_filtered_before_language_lookup() {
    let dir = tempfile::tempdir().unwrap();
    for path in ["build/Bar.zig", "target/Foo.zig"] {
        let file = dir.path().join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, "pub fn clean() void {}\n").unwrap();
    }
    git(dir.path(), &["init", "-q"]);
    git(dir.path(), &["config", "user.email", "test@example.com"]);
    git(dir.path(), &["config", "user.name", "Test"]);
    git(dir.path(), &["add", "-f", "build/Bar.zig", "target/Foo.zig"]);
    git(dir.path(), &["commit", "-qm", "initial"]);
    fs::write(dir.path().join("build/Bar.zig"), "pub fn changed() void {}\n").unwrap();
    fs::write(dir.path().join("target/Foo.zig"), "pub fn changed() void {}\n").unwrap();

    let output = command_output(dir.path(), &["check", "--changed"]);
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        output.stdout.is_empty(),
        "stdout: {}",
        String::from_utf8_lossy(&output.stdout)
    );
}

#[test]
fn changed_non_utf8_diff_does_not_abort_check_or_stop_hook() {
    let dir = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let file = dir.path().join("staged.js");
    fs::write(&file, "function staged() { return 1; }\n").unwrap();
    git(dir.path(), &["init", "-q"]);
    git(dir.path(), &["config", "user.email", "test@example.com"]);
    git(dir.path(), &["config", "user.name", "Test"]);
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "-qm", "initial"]);
    fs::write(&file, b"function staged() { return '\xff'; }\n").unwrap();
    git(dir.path(), &["add", "staged.js"]);

    let check = command_output(dir.path(), &["check", "--changed"]);
    assert!(
        check.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&check.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&check.stdout),
        "UNVERIFIED 1 changed file\nUNVERIFIED staged.js  not valid UTF-8\nDETAILS pickcheck check --changed --verbose <file>\n"
    );

    let input = serde_json::json!({
        "hook_event_name":"Stop", "session_id":"non-utf8", "cwd":dir.path()
    })
    .to_string();
    let stop = hook_output(state.path(), &input);
    assert!(
        stop.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&stop.stderr)
    );
    assert!(stop.stdout.is_empty());
}

#[test]
fn stop_hook_reason_lists_unverified_files() {
    let dir = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let file = dir.path().join("bad.js");
    fs::write(&file, "function bad(x) { return x; }\n").unwrap();
    git(dir.path(), &["init", "-q"]);
    git(dir.path(), &["config", "user.email", "test@example.com"]);
    git(dir.path(), &["config", "user.name", "Test"]);
    git(dir.path(), &["add", "bad.js"]);
    git(dir.path(), &["commit", "-qm", "initial"]);
    fs::write(&file, complex_function()).unwrap();
    fs::write(dir.path().join("Foo.zig"), "pub fn changed() void {}\n").unwrap();

    let input = serde_json::json!({
        "hook_event_name":"Stop", "session_id":"unverified", "cwd":dir.path()
    })
    .to_string();
    let stop = hook_output(state.path(), &input);
    assert!(stop.status.success());
    let value: serde_json::Value = serde_json::from_slice(&stop.stdout).unwrap();
    assert_eq!(value["decision"], "block");
    let reason = value["reason"].as_str().unwrap();
    assert!(reason.contains("UNVERIFIED 1 changed file\n"), "{reason}");
    assert!(
        reason.contains("UNVERIFIED Foo.zig  no grammar for .zig\n"),
        "{reason}"
    );
    assert!(reason.ends_with("Fix the listed files, then finish."));
}

/// A function over the depth limit, then a measurable one on line 2.
fn deep_function_then(next: &str) -> String {
    format!(
        "function deep(a) {{ return {}a; }}\n{next}",
        "a+".repeat(3_100)
    )
}

const SEVEN_PARAMS: &str = "function bad(a, b, c, d, e, f, g) { return a; }\n";

#[test]
fn too_deep_units_are_left_out_and_the_rest_is_measured() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("deep.js"), deep_function_then(SEVEN_PARAMS)).unwrap();
    let chain = format!("function chain(a) {{ return {}a; }}\n", "a+".repeat(20_000));
    fs::write(root.join("chain.js"), chain).unwrap();

    let check = command_output(root, &["check", "."]);
    assert_eq!(check.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&check.stdout),
        "FAIL deep.js:2 bad  params 7 > 6\n\
         UNVERIFIED chain.js  syntax nesting too deep to measure\n\
         UNVERIFIED deep.js  syntax nesting too deep to measure\n"
    );
    let summary = command_output(root, &["check", "--summary", "."]);
    assert_eq!(summary.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&summary.stdout),
        "FAIL 1 file, 1 function, 1 violation\n\
         UNVERIFIED 2 files\n\
         FAIL deep.js  1 function, 1 violation\n\
         UNVERIFIED chain.js  syntax nesting too deep to measure\n\
         UNVERIFIED deep.js  syntax nesting too deep to measure\n\
         DETAILS pickcheck check --verbose <file>\n"
    );
    let json = command_output(root, &["check", "--format", "json", "."]);
    assert_eq!(json.status.code(), Some(1));
    let value: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(value["checked"], 1);
    assert_eq!(value["violations"][0]["function"], "bad");
    assert_eq!(
        value["unverified"],
        serde_json::json!([
            {"file": "chain.js", "reason": "syntax nesting too deep to measure"},
            {"file": "deep.js", "reason": "syntax nesting too deep to measure"}
        ])
    );
}

#[test]
fn base_units_that_were_too_deep_count_as_missing() {
    let dir = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let root = dir.path();
    init_repo(root);
    fs::write(root.join("deep.js"), deep_function_then(SEVEN_PARAMS)).unwrap();
    commit_all(root, "initial");
    git(root, &["checkout", "-qb", "feature"]);
    fs::write(
        root.join("deep.js"),
        "function deep(a, b, c, d, e, f, g) { return a; }\n\
         function bad(a, b, c, d, e, f, g) { return b; }\n",
    )
    .unwrap();
    let base = command_output(root, &["check", "--base", "main", "--verbose", "deep.js"]);
    assert_eq!(base.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&base.stdout),
        "FAIL deep.js:1 deep  params 7 > 6  new\n\
         FAIL deep.js:2 bad  params 7 > 6  unchanged\n"
    );
    assert_eq!(String::from_utf8_lossy(&base.stderr), "");

    fs::write(
        root.join("deep.js"),
        deep_function_then("function bad(a, b, c, d, e, f, g) { return b; }\n"),
    )
    .unwrap();
    let input = |event: &str, session: &str| {
        serde_json::json!({
            "hook_event_name": event, "session_id": session, "cwd": root,
            "tool_name": "Edit", "tool_input": {"file_path": root.join("deep.js")}
        })
        .to_string()
    };
    for event in ["PostToolUse", "Stop"] {
        let hook = hook_output(state.path(), &input(event, ""));
        assert!(hook.status.success(), "{event}");
        let value: serde_json::Value = serde_json::from_slice(&hook.stdout).unwrap();
        let reason = value["reason"].as_str().unwrap();
        assert!(
            reason.contains("FAIL deep.js  1 function, 1 violation\n"),
            "{event}: {reason}"
        );
        assert!(
            reason.contains("UNVERIFIED deep.js  syntax nesting too deep to measure\n"),
            "{event}: {reason}"
        );
    }
    // In a session `bad` is unchanged against the anchor, so nothing blocks
    // and the unverified file is a note.
    for event in ["PostToolUse", "Stop"] {
        let hook = hook_output(state.path(), &input(event, "deep"));
        assert_eq!(hook.status.code(), Some(0), "{event}");
        assert!(hook.stdout.is_empty(), "{event}");
        assert_eq!(
            String::from_utf8_lossy(&hook.stderr),
            "note: UNVERIFIED deep.js  syntax nesting too deep to measure\n",
            "{event}"
        );
    }
}

/// Outside a hook session the hunks do not change the pairing: a closure
/// that the diff removes still counts among the closures of its owner, and
/// units of one name pair in their order.
#[test]
fn a_base_check_outside_a_session_does_not_pair_by_the_hunks() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    init_repo(root);
    let on = |event: &str, result: &str| {
        format!("  worker.on(\"{event}\", (a, b, c, d, e, f, g) => {result});\n")
    };
    let flush = "  worker.flush();\n";
    let bind = |lines: &str| format!("function bind(worker) {{\n{lines}}}\n");
    let inner = |list: &str| format!("  function validate({list}) {{ return a; }}\n");
    let outer = |name: &str, lines: &str| format!("function {name}() {{\n{lines}  {name}();\n}}\n");
    let eight = "a, b, c, d, e, f, g, h";
    let closures = bind(&[on("data", "a").as_str(), flush, &on("close", "b")].concat());
    let named = outer("first", &inner(eight)) + &outer("second", &inner("a, b, c, d, e, f, g"));
    fs::write(root.join("closures.js"), closures).unwrap();
    fs::write(root.join("named.js"), named).unwrap();
    commit_all(root, "initial");
    // One closure is removed, and the other is edited where it is.
    let closures = bind(&[flush, &on("close", "b + 1")].concat());
    fs::write(root.join("closures.js"), closures).unwrap();
    // The first `validate` is removed, and the second gains a parameter.
    let named = outer("first", "") + &outer("second", &inner(eight));
    fs::write(root.join("named.js"), named).unwrap();
    let check = |file: &str| {
        let args = ["check", "--verbose", "--base", "HEAD", "--fail-on"];
        let output = command_output(
            root,
            &[&args[..], &["new,worsened,unmatched", file]].concat(),
        );
        (
            output.status.code(),
            String::from_utf8_lossy(&output.stdout).into_owned(),
        )
    };
    assert_eq!(
        check("closures.js"),
        (
            Some(1),
            "FAIL closures.js:3 <anonymous>  params 7 > 6  unmatched\n".to_owned()
        )
    );
    assert_eq!(
        check("named.js"),
        (
            Some(0),
            "WARN named.js:5 validate  params 8 > 6  unchanged\n".to_owned()
        )
    );
}

#[test]
fn closures_keep_an_owner_that_was_left_out() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    init_repo(root);
    let closure = "[1].map((a, b, c, d, e, f, g) => a);";
    let file_level = format!("function deep(a) {{ return a; }}\n{closure}\n");
    fs::write(root.join("deep.js"), file_level).unwrap();
    commit_all(root, "initial");
    git(root, &["checkout", "-qb", "feature"]);
    let inside = format!(
        "function deep(a) {{ {closure} return {}a; }}\n",
        "a+".repeat(3_100)
    );
    fs::write(root.join("deep.js"), &inside).unwrap();
    let fail_on = ["--fail-on", "new,worsened,unmatched"];
    let args = [
        &["check", "--verbose", "--base", "main"][..],
        &fail_on,
        &["deep.js"],
    ]
    .concat();
    let moved = command_output(root, &args);
    assert_eq!(moved.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&moved.stdout),
        "FAIL deep.js:1 <anonymous>  params 7 > 6  unmatched\n\
         UNVERIFIED deep.js  syntax nesting too deep to measure\n"
    );

    // The same closure under the same left-out owner at both revisions pairs.
    commit_all(root, "inside");
    fs::write(
        root.join("deep.js"),
        inside.replace("return a+", "return b+"),
    )
    .unwrap();
    let args = [
        &["check", "--verbose", "--base", "HEAD"][..],
        &fail_on,
        &["deep.js"],
    ]
    .concat();
    let kept = command_output(root, &args);
    assert_eq!(kept.status.code(), Some(0));
    assert_eq!(
        String::from_utf8_lossy(&kept.stdout),
        "WARN deep.js:1 <anonymous>  params 7 > 6  unchanged\n\
         UNVERIFIED deep.js  syntax nesting too deep to measure\n"
    );
}

/// A note that cannot be written to stderr changes neither the exit code nor
/// stdout of a hook that does not block.
#[cfg(unix)]
#[test]
fn hook_notes_ignore_an_unwritable_stderr() {
    let dir = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("note.zig"), "pub fn f() void {}\n").unwrap();
    let input = serde_json::json!({
        "hook_event_name": "PostToolUse", "session_id": "full", "cwd": dir.path(),
        "tool_name": "Edit", "tool_input": {"file_path": dir.path().join("note.zig")}
    })
    .to_string();
    let writable = hook_output(state.path(), &input);
    assert_eq!(
        String::from_utf8_lossy(&writable.stderr),
        "note: UNVERIFIED note.zig  no grammar for .zig\n"
    );
    let full = Path::new("/dev/full");
    let mut command = if full.exists() {
        let mut command = binary();
        let stderr = fs::OpenOptions::new().write(true).open(full).unwrap();
        command.args(["hook", "claude"]).stderr(stderr);
        command
    } else {
        let mut command = Command::new("sh");
        let script = "exec \"$0\" hook claude 2>&-";
        command.args(["-c", script, env!("CARGO_BIN_EXE_pickcheck")]);
        command
    };
    let mut child = command
        .env("TALANTON_HOME", state.path())
        .env("PICKCHECK_HOME", state.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(input.as_bytes()).unwrap();
    drop(stdin);
    let unwritable = child.wait_with_output().unwrap();
    assert_eq!(unwritable.status.code(), writable.status.code());
    assert_eq!(unwritable.status.code(), Some(0));
    assert_eq!(unwritable.stdout, writable.stdout);
}

#[test]
fn hooks_that_do_not_block_note_unverified_files() {
    let dir = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let root = dir.path();
    init_repo(root);
    fs::write(root.join("deep.js"), "function deep(a) { return a; }\n").unwrap();
    commit_all(root, "initial");
    fs::write(root.join("deep.js"), deep_function_then("")).unwrap();
    let file = root.join("deep.js");
    let note = "note: UNVERIFIED deep.js  syntax nesting too deep to measure\n";
    let inputs = [
        (
            "claude",
            serde_json::json!({"hook_event_name": "Stop", "cwd": root}),
        ),
        (
            "claude",
            serde_json::json!({"hook_event_name": "PostToolUse", "cwd": root,
            "tool_name": "Edit", "tool_input": {"file_path": file}}),
        ),
        (
            "codex",
            serde_json::json!({"hook_event_name": "Stop", "cwd": root}),
        ),
        (
            "codex",
            serde_json::json!({"hook_event_name": "PostToolUse", "cwd": root,
            "tool_name": "apply_patch", "tool_input": {"command": "patch"}}),
        ),
        (
            "cursor",
            serde_json::json!({"hook_event_name": "stop", "status": "completed",
            "workspace_roots": [root]}),
        ),
        (
            "cursor",
            serde_json::json!({"hook_event_name": "afterFileEdit",
            "workspace_roots": [root], "file_path": file}),
        ),
        (
            "grok",
            serde_json::json!({"hookEventName": "stop", "workspaceRoot": root}),
        ),
        (
            "grok",
            serde_json::json!({"hookEventName": "post_tool_use", "workspaceRoot": root,
            "toolName": "edit", "toolInput": {"filePath": file}}),
        ),
    ];
    for (harness, input) in inputs {
        let hook = hook_output_for(state.path(), harness, &input.to_string());
        assert_eq!(hook.status.code(), Some(0), "{harness} {input}");
        assert!(hook.stdout.is_empty(), "{harness} {input}");
        assert_eq!(
            String::from_utf8_lossy(&hook.stderr),
            note,
            "{harness} {input}"
        );
    }

    for index in 0..21 {
        fs::write(root.join(format!("{index:02}.zig")), "pub fn f() void {}\n").unwrap();
    }
    let stop = serde_json::json!({"hook_event_name": "Stop", "cwd": root}).to_string();
    let hook = hook_output(state.path(), &stop);
    assert!(hook.status.success() && hook.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&hook.stderr);
    assert_eq!(stderr.matches("note: UNVERIFIED ").count(), 20, "{stderr}");
    assert!(stderr.ends_with("note: ... 2 more files\n"), "{stderr}");
}

#[test]
fn a_damaged_svelte_script_is_unverified_and_the_rest_is_measured() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(
        root.join("case.svelte"),
        "<script>const text = \"</scripture>\"; function bad(a,b,c,d,e,f,g) { return a; }</script>\n\
         <script context=\"module\">function other(a,b,c,d,e,f,g) { return a; }</script>\n",
    )
    .unwrap();
    let check = command_output(root, &["check", "case.svelte"]);
    assert_eq!(check.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&check.stdout),
        "FAIL case.svelte:2 other  params 7 > 6\n\
         UNVERIFIED case.svelte  script block could not be parsed\n"
    );
}

#[test]
fn directory_noise_is_silent_and_invalid_utf8_is_unverified() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("README.md"), "docs\n").unwrap();
    fs::write(dir.path().join("bad.py"), b"def f():\n    return '\xff'\n").unwrap();

    let walked = command_output(dir.path(), &["check", "."]);
    let text = String::from_utf8(walked.stdout).unwrap();
    assert_eq!(text, "UNVERIFIED bad.py  not valid UTF-8\n");
    assert!(walked.status.success());
}

#[test]
fn test_patterns_and_ignores_use_repository_relative_paths() {
    let dir = tempfile::tempdir().unwrap();
    let tests = dir.path().join("pkg/test");
    fs::create_dir_all(&tests).unwrap();
    fs::write(
        dir.path().join(".pickcheck.json"),
        r#"{"ignore":["**/ignored.js"]}"#,
    )
    .unwrap();
    let long = format!("function big() {{\n{}\n}}\n", "return 1;\n".repeat(101));
    fs::write(tests.join("big.js"), long).unwrap();
    fs::write(tests.join("ignored.js"), complex_function()).unwrap();

    for paths in [["check", "."], ["check", "big.js"]] {
        let output = command_output(&tests, &paths);
        assert!(output.status.success());
        assert!(output.stdout.is_empty());
    }
}

#[test]
fn test_patterns_use_the_common_scan_root_outside_git() {
    let dir = tempfile::tempdir().unwrap();
    let nog = dir.path().join("nog");
    let tests = nog.join("test");
    fs::create_dir_all(&tests).unwrap();
    let long = format!("function big() {{\n{}\n}}\n", "return 1;\n".repeat(101));
    fs::write(tests.join("b.js"), long).unwrap();

    for (cwd, path) in [(&nog, "test/b.js"), (&tests, "b.js")] {
        let output = command_output(cwd, &["check", path]);
        assert!(
            output.status.success() && output.stdout.is_empty(),
            "stdout: {}; stderr: {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
fn stop_loop_guard_blocks_three_then_releases_without_reset() {
    let dir = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let file = dir.path().join("bad.js");
    fs::write(&file, "function bad(x) { return x; }\n").unwrap();
    fs::write(
        dir.path().join(".pickcheck.json"),
        r#"{"limits":{"depth":0},"hook":{"max_blocks":3}}"#,
    )
    .unwrap();
    git(dir.path(), &["init", "-q"]);
    git(dir.path(), &["config", "user.email", "test@example.com"]);
    git(dir.path(), &["config", "user.name", "Test"]);
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "-qm", "initial"]);
    fs::write(&file, "function bad(x) { if (x) return 1; return 0; }\n").unwrap();
    let input = serde_json::json!({
        "hook_event_name":"Stop", "session_id":"same/session", "cwd":dir.path()
    })
    .to_string();

    for index in 0..5 {
        let output = hook_output(state.path(), &input);
        assert!(output.status.success());
        if index < 3 {
            assert!(String::from_utf8_lossy(&output.stdout).contains(r#""decision":"block""#));
            assert!(output.stderr.is_empty());
        } else {
            assert!(output.stdout.is_empty());
            assert!(String::from_utf8_lossy(&output.stderr).starts_with("UNRESOLVED\nFAIL"));
        }
    }
    assert_eq!(
        fs::read_to_string(state.path().join("same_session.count")).unwrap(),
        "5"
    );
}

#[test]
fn both_hook_commands_parse_current_post_tool_input() {
    let dir = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let file = dir.path().join("bad.js");
    fs::write(&file, "function bad(x) { return x; }\n").unwrap();
    git(dir.path(), &["init", "-q"]);
    git(dir.path(), &["config", "user.email", "test@example.com"]);
    git(dir.path(), &["config", "user.name", "Test"]);
    git(dir.path(), &["add", "bad.js"]);
    git(dir.path(), &["commit", "-qm", "initial"]);
    fs::write(&file, complex_function()).unwrap();
    for harness in ["claude", "codex"] {
        let (tool, tool_input) = if harness == "codex" {
            ("apply_patch", serde_json::json!({"command":"patch"}))
        } else {
            ("Edit", serde_json::json!({"file_path":file}))
        };
        let input = serde_json::json!({"hook_event_name":"PostToolUse", "session_id":"test",
            "cwd":dir.path(), "tool_name":tool, "tool_input":tool_input})
        .to_string();
        let output = hook_output_for(state.path(), harness, &input);
        assert!(output.status.success());
        let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(value["decision"], "block");
    }
}

#[test]
fn cursor_and_grok_hooks_follow_native_output_contracts() {
    let dir = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let file = dir.path().join("bad.js");
    fs::write(&file, "function bad(x) { return x; }\n").unwrap();
    git(dir.path(), &["init", "-q"]);
    git(dir.path(), &["config", "user.email", "test@example.com"]);
    git(dir.path(), &["config", "user.name", "Test"]);
    git(dir.path(), &["add", "bad.js"]);
    git(dir.path(), &["commit", "-qm", "initial"]);
    fs::write(&file, complex_function()).unwrap();

    let cursor_edit = serde_json::json!({
        "hook_event_name":"afterFileEdit", "conversation_id":"cursor-edit",
        "workspace_roots":[dir.path()], "file_path":file
    })
    .to_string();
    let cursor_edit_output = hook_output_for(state.path(), "cursor", &cursor_edit);
    assert!(cursor_edit_output.status.success());
    assert!(String::from_utf8_lossy(&cursor_edit_output.stderr).contains("FAIL bad.js"));

    let cursor_stop = serde_json::json!({
        "hook_event_name":"stop", "conversation_id":"cursor-stop",
        "workspace_roots":[dir.path()], "status":"completed"
    })
    .to_string();
    let cursor_stop_output = hook_output_for(state.path(), "cursor", &cursor_stop);
    assert!(cursor_stop_output.status.success());
    let cursor_feedback: serde_json::Value =
        serde_json::from_slice(&cursor_stop_output.stdout).unwrap();
    assert!(
        cursor_feedback["followup_message"]
            .as_str()
            .unwrap()
            .contains("Fix the listed files")
    );

    let grok_stop = serde_json::json!({
        "hook_event_name":"Stop", "hookEventName":"stop",
        "sessionId":"grok-stop", "session_id":"grok-stop",
        "workspaceRoot":dir.path()
    })
    .to_string();
    let grok_stop_output = hook_output_for(state.path(), "grok", &grok_stop);
    assert_eq!(grok_stop_output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&grok_stop_output.stderr).contains("Fix the listed files"));
}

/// A `/`-separated relative path as the platform reports it.
fn native(path: &str) -> String {
    path.replace('/', std::path::MAIN_SEPARATOR_STR)
}

fn command_output(cwd: &Path, args: &[&str]) -> Output {
    binary().current_dir(cwd).args(args).output().unwrap()
}

fn hook_output(state: &Path, input: &str) -> Output {
    hook_output_for(state, "claude", input)
}

fn hook_output_for(state: &Path, harness: &str, input: &str) -> Output {
    let mut child = binary()
        .args(["hook", harness])
        .env("PICKCHECK_HOME", state)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn git(cwd: &Path, args: &[&str]) {
    assert!(
        Command::new("git")
            .current_dir(cwd)
            .args(args)
            .status()
            .unwrap()
            .success()
    );
}

#[test]
fn base_compares_violations_with_the_merge_base() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join(".pickcheck.json"), r#"{"limits":{"params":1}}"#).unwrap();
    fs::write(
        root.join("app.js"),
        "function legacy(a, b) {\n  return a;\n}\n\
         function grows(a, b) {\n  return a;\n}\n\
         function shrinks(a, b, c) {\n  return a;\n}\n",
    )
    .unwrap();
    init_repo(root);
    commit_all(root, "initial");
    git(root, &["checkout", "-qb", "feature"]);
    fs::write(
        root.join("app.js"),
        "function legacy(a, b) {\n  return b;\n}\n\
         function grows(a, b, c) {\n  return a;\n}\n\
         function shrinks(a, b) {\n  return a;\n}\n\
         function added(a, b) {\n  return a;\n}\n",
    )
    .unwrap();
    commit_all(root, "edit");

    let verbose = command_output(root, &["check", "--base", "main", "--verbose", "app.js"]);
    assert_eq!(verbose.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&verbose.stdout),
        "FAIL app.js:1 legacy  params 2 > 1  unchanged\n\
         FAIL app.js:4 grows  params 3 > 1  worsened from 2\n\
         FAIL app.js:7 shrinks  params 2 > 1  improved from 3\n\
         FAIL app.js:10 added  params 2 > 1  new\n"
    );

    let args = [
        "check",
        "--base",
        "main",
        "--fail-on",
        "new,worsened,unmatched",
    ];
    let gated = command_output(root, &args);
    assert_eq!(gated.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&gated.stdout),
        "FAIL 1 changed file, 2 functions, 2 violations\n\
         WARN 1 changed file, 2 functions, 2 violations\n\
         FAIL app.js  2 functions, 2 violations\n\
         WARN app.js  2 functions, 2 violations\n\
         DETAILS pickcheck check --base main --fail-on new,worsened,unmatched --verbose <file>\n"
    );
    let warned = command_output(
        root,
        &[
            "check",
            "--base",
            "main",
            "--fail-on",
            "unmatched",
            "--verbose",
            "app.js",
        ],
    );
    assert_eq!(warned.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&warned.stdout).starts_with("WARN app.js:1 legacy"));

    let json = command_output(
        root,
        &[
            "check",
            "--base",
            "main",
            "--fail-on",
            "new",
            "--format",
            "json",
        ],
    );
    assert_eq!(json.status.code(), Some(1));
    let report: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(report["base"]["ref"], "main");
    assert_eq!(report["base"]["commit"].as_str().unwrap().len(), 40);
    assert_eq!(report["fail_on"], serde_json::json!(["new"]));
    let legacy = &report["violations"][0];
    assert_eq!(legacy["status"], "unchanged");
    assert_eq!(legacy["base_metrics"]["params"], 2);
    assert_eq!(legacy["limits"]["params"], 1);
    assert_eq!(legacy["limits"]["complexity"], serde_json::Value::Null);
    assert_eq!(legacy["limits"]["widget_depth"], serde_json::Value::Null);
    assert_eq!(
        report["violations"][3]["base_metrics"],
        serde_json::Value::Null
    );

    let default = command_output(root, &["check", "--base", "main", "--format", "json"]);
    let report: serde_json::Value = serde_json::from_slice(&default.stdout).unwrap();
    assert_eq!(default.status.code(), Some(1));
    assert_eq!(
        report["fail_on"],
        serde_json::json!(["new", "worsened", "unmatched", "improved", "unchanged"])
    );
    let plain = command_output(root, &["check", "--format", "json", "app.js"]);
    let report: serde_json::Value = serde_json::from_slice(&plain.stdout).unwrap();
    assert!(report.get("base").is_none() && report.get("fail_on").is_none());
    assert!(report["violations"][0].get("status").is_none());
}

#[test]
fn base_matches_renamed_files_duplicates_and_closures() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join(".pickcheck.json"), r#"{"limits":{"params":1}}"#).unwrap();
    let filler = (0..6)
        .map(|index| format!("function filler{index}() {{\n  return {index};\n}}\n"))
        .collect::<String>();
    fs::write(
        root.join("legacy.js"),
        format!(
            "{filler}function one() {{\n  function helper(a, b) {{ return a; }}\n  return helper;\n}}\n\
             function two() {{\n  function helper(a, b, c) {{ return a; }}\n  return helper;\n}}\n\
             function owner() {{\n  return [1].map((x, y) => x);\n}}\n\
             function crowded() {{\n  return [1].map((x, y) => x);\n}}\n\
             function oldName(a, b) {{\n  return a;\n}}\n"
        ),
    )
    .unwrap();
    init_repo(root);
    commit_all(root, "initial");
    git(root, &["checkout", "-qb", "feature"]);
    git(root, &["mv", "legacy.js", "moved.js"]);
    fs::write(
        root.join("moved.js"),
        format!(
            "{filler}function one() {{\n  function helper(a, b) {{ return a; }}\n  return helper;\n}}\n\
             function two() {{\n  function helper(a, b, c) {{ return b; }}\n  return helper;\n}}\n\
             function owner() {{\n  return [2].map((x, y) => y);\n}}\n\
             function crowded() {{\n  return [1].map((x, y) => x).map((x, y) => y);\n}}\n\
             function newName(a, b) {{\n  return a;\n}}\n\
             function fresh() {{\n  return [1].map((x, y) => x);\n}}\n"
        ),
    )
    .unwrap();

    let output = command_output(root, &["check", "--base", "main", "--verbose", "moved.js"]);
    let text = String::from_utf8_lossy(&output.stdout);
    for expected in [
        "moved.js:24 helper  params 3 > 1  unchanged",
        "moved.js:28 <anonymous>  params 2 > 1  unchanged",
        "moved.js:31 <anonymous>  params 2 > 1  unmatched",
        "moved.js:33 newName  params 2 > 1  new",
        "moved.js:37 <anonymous>  params 2 > 1  new",
    ] {
        assert!(
            text.contains(expected),
            "missing {expected}; stdout: {text}"
        );
    }
    assert_eq!(text.matches("unmatched").count(), 2, "stdout: {text}");
    assert!(!text.contains("moved.js:20"), "untouched helper: {text}");
}

#[test]
fn base_notes_unreadable_bases_and_rejects_bad_fail_on() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join(".pickcheck.json"), r#"{"limits":{"params":1}}"#).unwrap();
    fs::write(
        root.join("bytes.js"),
        b"function f(a, b) { return '\xff'; }\n",
    )
    .unwrap();
    init_repo(root);
    commit_all(root, "initial");
    git(root, &["checkout", "-qb", "feature"]);
    fs::write(root.join("bytes.js"), "function f(a, b) { return 'ok'; }\n").unwrap();

    let output = command_output(root, &["check", "--base", "main", "--verbose", "bytes.js"]);
    assert!(
        String::from_utf8_lossy(&output.stdout).contains("FAIL bytes.js:1 f  params 2 > 1  new")
    );
    assert!(
        String::from_utf8_lossy(&output.stderr)
            .contains("note: bytes.js has no readable base; its functions count as new")
    );

    for (args, error) in [
        (&["check", "--changed", "--fail-on", "new"][..], "--base"),
        (
            &["check", "--base", "main", "--fail-on", "new,old"][..],
            "unknown --fail-on status 'old'",
        ),
        (
            &["check", "--base", "main", "--fail-on", ""][..],
            "unknown --fail-on status ''",
        ),
    ] {
        let output = command_output(root, args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(output.stdout.is_empty(), "{args:?}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains(error), "{args:?}; stderr: {stderr}");
    }
}

#[test]
fn base_limits_are_null_where_a_check_does_not_apply() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("tests")).unwrap();
    fs::write(
        root.join(".pickcheck.json"),
        r#"{"limits":{"depth":0,"lines":0}}"#,
    )
    .unwrap();
    fs::write(
        root.join("tests/a.js"),
        "function t(x) {\n  if (x) return 1;\n}\n",
    )
    .unwrap();
    fs::write(root.join("c.svelte"), "{#if x}\n  <p>a</p>\n{/if}\n").unwrap();
    init_repo(root);
    commit_all(root, "initial");
    fs::write(
        root.join("tests/a.js"),
        "function t(x) {\n  if (x) return 2;\n}\n",
    )
    .unwrap();
    fs::write(root.join("c.svelte"), "{#if x}\n  <p>b</p>\n{/if}\n").unwrap();

    let output = command_output(root, &["check", "--base", "HEAD", "--format", "json"]);
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let limits = |file: &str, function: &str| {
        report["violations"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["file"] == file && item["function"] == function)
            .unwrap_or_else(|| panic!("no {function} in {report}"))["limits"]
            .clone()
    };
    let test_file = limits("tests/a.js", "t");
    assert_eq!(test_file["lines"], serde_json::Value::Null);
    assert_eq!(test_file["depth"], 0);
    let template = limits("c.svelte", "{#if}");
    assert_eq!(template["lines"], serde_json::Value::Null);
    assert_eq!(template["params"], serde_json::Value::Null);
    assert_eq!(template["depth"], 0);
}

#[test]
fn base_keeps_script_closures_owned_by_the_file_across_a_svelte_rename() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join(".pickcheck.json"), r#"{"limits":{"params":1}}"#).unwrap();
    let filler = (0..12)
        .map(|index| format!("export const value{index} = {index};\n"))
        .collect::<String>();
    fs::write(
        root.join("widget.js"),
        format!("{filler}export const pairs = [1].map((x, y) => x);\n"),
    )
    .unwrap();
    init_repo(root);
    commit_all(root, "initial");
    git(root, &["checkout", "-qb", "feature"]);
    git(root, &["mv", "widget.js", "widget.svelte"]);
    fs::write(
        root.join("widget.svelte"),
        format!("<script>\n{filler}export const pairs = [2].map((x, y) => y);\n</script>\n"),
    )
    .unwrap();
    commit_all(root, "to svelte");

    let output = command_output(
        root,
        &["check", "--base", "main", "--verbose", "widget.svelte"],
    );
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(
        text.contains("<anonymous>  params 2 > 1  unchanged"),
        "stdout: {text}; stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn base_treats_added_files_as_new_and_non_files_as_unreadable() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join(".pickcheck.json"), r#"{"limits":{"params":1}}"#).unwrap();
    fs::create_dir_all(root.join("was_dir.js")).unwrap();
    fs::write(root.join("was_dir.js/inner.txt"), "x\n").unwrap();
    init_repo(root);
    commit_all(root, "initial");
    git(root, &["checkout", "-qb", "feature"]);
    git(root, &["rm", "-rq", "was_dir.js"]);
    fs::write(root.join("was_dir.js"), "function d(a, b) { return a; }\n").unwrap();
    fs::write(root.join("added.js"), "function n(a, b) { return a; }\n").unwrap();
    commit_all(root, "files");

    let output = command_output(
        root,
        &[
            "check",
            "--base",
            "main",
            "--verbose",
            "added.js",
            "was_dir.js",
        ],
    );
    let text = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        text.contains("FAIL added.js:1 n  params 2 > 1  new"),
        "stdout: {text}"
    );
    assert!(
        text.contains("FAIL was_dir.js:1 d  params 2 > 1  new"),
        "stdout: {text}"
    );
    assert!(
        !stderr.contains("added.js has no readable base"),
        "stderr: {stderr}"
    );
    assert!(
        stderr.contains("note: was_dir.js has no readable base; its functions count as new"),
        "stderr: {stderr}"
    );
}

fn init_repo(cwd: &Path) {
    git(cwd, &["init", "-q", "-b", "main"]);
    git(cwd, &["config", "user.email", "test@example.com"]);
    git(cwd, &["config", "user.name", "Test"]);
}

fn commit_all(cwd: &Path, message: &str) {
    git(cwd, &["add", "."]);
    git(cwd, &["commit", "-qm", message]);
}

fn complex_function() -> String {
    let decisions = (0..16)
        .map(|index| format!("if (x === {index}) x++;"))
        .collect::<Vec<_>>()
        .join("\n");
    format!("function bad(x) {{\n{decisions}\nreturn x;\n}}\n")
}

#[test]
fn stop_hook_outside_git_repository_passes_without_scanning() {
    let dir = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("bad.js"),
        "function bad(x) { if (x) { if (x > 1) { if (x > 2) { if (x > 3) { if (x > 4) { return 1; } } } } } return 0; }\n",
    )
    .unwrap();
    let input = serde_json::json!({
        "hook_event_name":"Stop", "session_id":"no/repo", "cwd":dir.path()
    })
    .to_string();

    let output = hook_output(state.path(), &input);
    assert!(output.status.success());
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("note: hook skipped"));
    assert!(!state.path().join("no_repo.count").exists());
}

/// A path reached through a symlink, like a macOS temporary directory under
/// `/var`, must match the canonical root Git prints.
#[cfg(unix)]
#[test]
fn symlinked_paths_match_the_repository_root() {
    let dir = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let real = dir.path().join("real");
    fs::create_dir_all(real.join("src")).unwrap();
    fs::create_dir_all(real.join("gen")).unwrap();
    fs::write(real.join(".pickcheck.json"), r#"{"ignore":["gen/**"]}"#).unwrap();
    for path in ["src/a.js", "gen/g.js"] {
        fs::write(real.join(path), "function a() { return 1; }\n").unwrap();
    }
    init_repo(&real);
    commit_all(&real, "initial");
    for path in ["src/a.js", "gen/g.js"] {
        fs::write(real.join(path), complex_function()).unwrap();
    }
    let link = dir.path().join("link");
    std::os::unix::fs::symlink(&real, &link).unwrap();

    let linked_src = link.join("src");
    let changed = command_output(&real, &["check", "--changed", linked_src.to_str().unwrap()]);
    let changed_text = String::from_utf8_lossy(&changed.stdout);
    assert_eq!(changed.status.code(), Some(1), "stdout: {changed_text}");
    assert!(
        changed_text.contains("FAIL src/a.js  "),
        "stdout: {changed_text}"
    );

    let walked = command_output(&real, &["check", link.to_str().unwrap()]);
    let walked_text = String::from_utf8_lossy(&walked.stdout);
    assert!(
        walked_text.contains("FAIL src/a.js:1 bad"),
        "stdout: {walked_text}"
    );
    assert!(!walked_text.contains("g.js"), "stdout: {walked_text}");

    let stop =
        serde_json::json!({"hook_event_name":"Stop", "session_id":"link", "cwd":&link}).to_string();
    let reason = String::from_utf8(hook_output(state.path(), &stop).stdout).unwrap();
    assert!(reason.contains("FAIL src/a.js  "), "stdout: {reason}");

    let edit = serde_json::json!({"hook_event_name":"PostToolUse", "session_id":"link",
        "cwd":&link, "tool_name":"Edit", "tool_input":{"file_path":link.join("gen/g.js")}})
    .to_string();
    assert!(hook_output(state.path(), &edit).stdout.is_empty());

    // A link inside the repository names the same files as the path Git prints.
    std::os::unix::fs::symlink(real.join("src"), real.join("alias")).unwrap();
    let inner = command_output(&real, &["check", "--changed", "alias/a.js"]);
    let inner_text = String::from_utf8_lossy(&inner.stdout);
    assert_eq!(inner.status.code(), Some(1), "stdout: {inner_text}");
    assert!(
        inner_text.contains("FAIL src/a.js  "),
        "stdout: {inner_text}"
    );

    // A cwd that links straight into a subdirectory reports paths from there.
    let sub = dir.path().join("sub");
    std::os::unix::fs::symlink(real.join("src"), &sub).unwrap();
    let stop =
        serde_json::json!({"hook_event_name":"Stop", "session_id":"sub", "cwd":&sub}).to_string();
    let reason = String::from_utf8(hook_output(state.path(), &stop).stdout).unwrap();
    assert!(reason.contains("FAIL a.js  "), "stdout: {reason}");
}

/// Links resolve as the file system resolves them: config comes from the real
/// ancestors, `..` applies after a directory link, and a link to a file keeps
/// its own name.
#[cfg(unix)]
#[test]
fn links_resolve_like_the_file_system() {
    use std::os::unix::fs::symlink;

    let dir = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let real = dir.path().join("real");
    fs::create_dir_all(real.join("src/nested")).unwrap();
    fs::write(real.join("src/a.js"), "function a() { return 1; }\n").unwrap();
    fs::write(real.join("legacy.js"), complex_function()).unwrap();
    fs::write(real.join(".gitignore"), ".pickcheck.json\n").unwrap();
    init_repo(&real);
    commit_all(&real, "initial");
    fs::write(real.join("src/a.js"), complex_function()).unwrap();

    // The directory that holds the link has a config; the repository does not.
    let holder = dir.path().join("holder");
    fs::create_dir(&holder).unwrap();
    fs::write(holder.join(".pickcheck.json"), r#"{"ignore":["**"]}"#).unwrap();
    let link = holder.join("link");
    symlink(&real, &link).unwrap();
    let linked_src = link.join("src");
    let foreign = command_output(&real, &["check", "--changed", linked_src.to_str().unwrap()]);
    assert_eq!(foreign.status.code(), Some(1));
    let stop =
        serde_json::json!({"hook_event_name":"Stop", "session_id":"held", "cwd":&link}).to_string();
    let reason = String::from_utf8(hook_output(state.path(), &stop).stdout).unwrap();
    assert!(reason.contains("FAIL src/a.js  "), "stdout: {reason}");

    // `..` after a directory link leaves the link target, not the link.
    symlink("src/nested", real.join("deep")).unwrap();
    let parent = command_output(&real, &["check", "--changed", "deep/../a.js"]);
    let parent_text = String::from_utf8_lossy(&parent.stdout);
    assert_eq!(parent.status.code(), Some(1), "stdout: {parent_text}");
    assert!(
        parent_text.contains("FAIL src/a.js  "),
        "stdout: {parent_text}"
    );

    // A missing directory before `..` does not stop link resolution.
    symlink("src", real.join("side")).unwrap();
    let missing = command_output(&real, &["check", "--changed", "missing/../side/a.js"]);
    let missing_text = String::from_utf8_lossy(&missing.stdout);
    assert!(
        missing_text.contains("FAIL src/a.js  "),
        "stdout: {missing_text}"
    );

    // A new link to an unchanged file is a new file under its own name.
    symlink("legacy.js", real.join("fresh.js")).unwrap();
    for path in ["fresh.js", "."] {
        let leaf = command_output(&real, &["check", "--changed", path]);
        let leaf_text = String::from_utf8_lossy(&leaf.stdout);
        assert!(
            leaf_text.contains("FAIL fresh.js  "),
            "path: {path}; stdout: {leaf_text}"
        );
        assert!(!leaf_text.contains("legacy.js"), "stdout: {leaf_text}");
    }

    // The loop guard reads `hook.max_blocks` from the repository of a linked
    // cwd. The config is committed: in a session a config that differs from
    // the base never applies.
    fs::write(real.join(".pickcheck.json"), r#"{"hook":{"max_blocks":1}}"#).unwrap();
    git(&real, &["add", "-f", ".pickcheck.json"]);
    git(&real, &["commit", "-qm", "config"]);
    let sub = dir.path().join("sub");
    symlink(real.join("src"), &sub).unwrap();
    let stop =
        serde_json::json!({"hook_event_name":"Stop", "session_id":"sub", "cwd":&sub}).to_string();
    assert!(!hook_output(state.path(), &stop).stdout.is_empty());
    let released = hook_output(state.path(), &stop);
    assert!(released.stdout.is_empty());
    assert!(String::from_utf8_lossy(&released.stderr).contains("UNRESOLVED"));
}

/// A file system that ignores letter case accepts another spelling of a file
/// name. The explicit path must still match the name Git prints.
#[cfg(any(windows, target_os = "macos"))]
#[test]
fn another_letter_case_matches_the_changed_file() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    let file = dir.path().join("src").join("long-failing-source.js");
    fs::write(&file, "function a() { return 1; }\n").unwrap();
    init_repo(dir.path());
    commit_all(dir.path(), "initial");
    fs::write(&file, complex_function()).unwrap();

    let given = Path::new("SRC").join("LONG-FAILING-SOURCE.JS");
    assert!(dir.path().join(&given).exists(), "volume is case-sensitive");
    let output = command_output(dir.path(), &["check", "--changed", given.to_str().unwrap()]);
    let text = String::from_utf8_lossy(&output.stdout);
    assert_eq!(output.status.code(), Some(1), "stdout: {text}");
    assert!(
        text.contains(&format!("FAIL {}  ", native("src/long-failing-source.js"))),
        "stdout: {text}"
    );
}

/// Outside Git, the name given on the command line selects the grammar, not
/// the name of the file a link points to.
#[cfg(unix)]
#[test]
fn a_linked_file_is_measured_under_its_own_name() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("impl"), complex_function()).unwrap();
    std::os::unix::fs::symlink("impl", dir.path().join("source.js")).unwrap();

    let output = command_output(dir.path(), &["check", "source.js"]);
    let text = String::from_utf8_lossy(&output.stdout);
    assert_eq!(output.status.code(), Some(1), "stdout: {text}");
    assert!(text.contains("FAIL source.js:1 bad"), "stdout: {text}");
    assert!(!text.contains("UNVERIFIED"), "stdout: {text}");
}

#[test]
fn source_build_makes_no_update_check_and_refuses_to_update() {
    let dir = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("note.txt"), "text").unwrap();
    let run = |args: &[&str]| {
        binary()
            .current_dir(dir.path())
            .env("TALANTON_HOME", home.path())
            .env("PICKCHECK_HOME", home.path())
            .env_remove("CI")
            .env_remove("TALANTON_NO_UPDATE_CHECK")
            .env_remove("PICKCHECK_NO_UPDATE_CHECK")
            .args(args)
            .output()
            .unwrap()
    };
    let check = run(&["check", "note.txt"]);
    assert_eq!(check.status.code(), Some(0));
    assert!(!String::from_utf8_lossy(&check.stderr).contains("is available"));
    let doctor = run(&["doctor"]);
    assert!(
        String::from_utf8_lossy(&doctor.stdout)
            .contains("\nupdate: built from source, no update check\n")
    );
    // No state file means no request was made.
    assert_eq!(fs::read_dir(home.path()).unwrap().count(), 0);
    let update = run(&["update"]);
    assert_eq!(update.status.code(), Some(2));
    assert_eq!(
        String::from_utf8_lossy(&update.stderr).trim_end(),
        "error: this pickcheck was built from source and does not update itself; \
         build the new version or install a release"
    );
    let talanton_update = Command::new(env!("CARGO_BIN_EXE_talanton"))
        .current_dir(dir.path())
        .env("TALANTON_HOME", home.path())
        .env_remove("CI")
        .env_remove("TALANTON_NO_UPDATE_CHECK")
        .env_remove("PICKCHECK_NO_UPDATE_CHECK")
        .arg("update")
        .output()
        .unwrap();
    assert_eq!(talanton_update.status.code(), Some(2));
    assert_eq!(
        String::from_utf8_lossy(&talanton_update.stderr).trim_end(),
        "error: this talanton was built from source and does not update itself; \
         build the new version or install a release"
    );
}

#[test]
fn directory_scan_ignores_global_exclude_and_parent_ignore_files() {
    let outer = tempfile::tempdir().unwrap();
    let repo = outer.path().join("repo");
    let sub = repo.join("sub");
    let generated = sub.join("gen");
    fs::create_dir_all(&generated).unwrap();

    // Outside ignore files — including a malformed parent `.gitignore` — must
    // not hide files or fail scans inside `repo`.
    fs::write(outer.path().join(".ignore"), "*.js\n").unwrap();
    fs::write(outer.path().join(".gitignore"), "[z-a]\n*.js\n").unwrap();
    let global_excludes = outer.path().join("global.ignore");
    fs::write(&global_excludes, "*.js\n").unwrap();
    let git_config = outer.path().join("gitconfig");
    fs::write(
        &git_config,
        format!(
            "[core]\n\texcludesFile = {}\n",
            global_excludes.to_string_lossy().replace('\\', "/")
        ),
    )
    .unwrap();

    git(&repo, &["init", "-q"]);
    fs::write(repo.join(".git").join("info").join("exclude"), "*.js\n").unwrap();
    fs::write(repo.join(".ignore"), "*.js\n").unwrap();
    // Repository-level `.gitignore` still applies, including to subdirectory
    // scans, and nested `.gitignore` negation still overrides it.
    fs::write(repo.join(".gitignore"), "gen/\n*.tmp.js\n").unwrap();
    fs::write(sub.join(".gitignore"), "!keep.tmp.js\n").unwrap();

    fs::write(sub.join("bad.js"), complex_function()).unwrap();
    fs::write(sub.join("keep.tmp.js"), complex_function()).unwrap();
    fs::write(sub.join("drop.tmp.js"), complex_function()).unwrap();
    fs::write(generated.join("ignored.js"), complex_function()).unwrap();

    for target in [".", "sub"] {
        let output = binary()
            .current_dir(&repo)
            .env("GIT_CONFIG_GLOBAL", &git_config)
            .env("HOME", outer.path())
            .args(["check", "--format", "json", target])
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&output.stdout);
        assert_eq!(
            output.status.code(),
            Some(1),
            "target={target} stdout={text} stderr={}",
            String::from_utf8_lossy(&output.stderr)
        );
        let parsed: serde_json::Value = serde_json::from_str(&text).unwrap();
        let violations = parsed["violations"].as_array().unwrap();
        assert!(
            violations
                .iter()
                .any(|item| item["file"].as_str().unwrap().ends_with("bad.js")),
            "target={target} violations={violations:?}"
        );
        assert!(
            violations
                .iter()
                .any(|item| item["file"].as_str().unwrap().ends_with("keep.tmp.js")),
            "target={target} violations={violations:?}"
        );
        assert!(
            !violations
                .iter()
                .any(|item| item["file"].as_str().unwrap().contains("drop.tmp.js")),
            "target={target} violations={violations:?}"
        );
        assert!(
            !violations
                .iter()
                .any(|item| item["file"].as_str().unwrap().contains("ignored.js")),
            "target={target} violations={violations:?}"
        );
    }

    let tests_output = binary()
        .current_dir(&repo)
        .env("GIT_CONFIG_GLOBAL", &git_config)
        .env("HOME", outer.path())
        .args(["tests", "--format", "json", "."])
        .output()
        .unwrap();
    let tests_text = String::from_utf8_lossy(&tests_output.stdout);
    assert_eq!(
        tests_output.status.code(),
        Some(0),
        "stdout={tests_text} stderr={}",
        String::from_utf8_lossy(&tests_output.stderr)
    );
    let tests_json: serde_json::Value = serde_json::from_str(&tests_text).unwrap();
    assert_eq!(tests_json["source_files"], 2, "{tests_json}");

    // A nested repository inside `repo` starts its own `.gitignore` scope, so
    // the outer repo's `*.tmp.js` rule does not hide files inside it.
    let nested = repo.join("nested");
    fs::create_dir_all(&nested).unwrap();
    git(&nested, &["init", "-q"]);
    fs::write(nested.join("inside.tmp.js"), complex_function()).unwrap();
    let nested_output = binary()
        .current_dir(&repo)
        .args(["check", "--format", "json", "."])
        .output()
        .unwrap();
    assert_eq!(nested_output.status.code(), Some(1));
    let nested_json: serde_json::Value =
        serde_json::from_slice(&nested_output.stdout).unwrap();
    let nested_violations = nested_json["violations"].as_array().unwrap();
    assert!(
        nested_violations
            .iter()
            .any(|item| item["file"].as_str().unwrap().ends_with("inside.tmp.js")),
        "nested_violations={nested_violations:?}"
    );
}

#[cfg(unix)]
#[test]
fn directory_scan_closes_readdir_handles_before_descending() {
    let dir = tempfile::tempdir().unwrap();
    let mut deep = dir.path().to_path_buf();
    for level in 0..90 {
        deep.push(format!("d{level}"));
    }
    fs::create_dir_all(&deep).unwrap();
    fs::write(deep.join("bad.js"), complex_function()).unwrap();

    let output = Command::new("sh")
        .current_dir(dir.path())
        .args(["-c", "ulimit -n 64 && exec \"$1\" check --format json .", "--"])
        .arg(env!("CARGO_BIN_EXE_pickcheck"))
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stdout);
    assert_eq!(
        output.status.code(),
        Some(1),
        "stdout={text} stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );
    let parsed: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(parsed["checked"], 1, "{parsed}");
}

#[test]
fn json_reports_use_forward_slashes_for_check_changed_and_base() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let nested = root.join("sub").join("nested");
    fs::create_dir_all(&nested).unwrap();
    fs::write(nested.join("base.js"), "function ok() { return 1; }\n").unwrap();
    init_repo(root);
    commit_all(root, "initial");
    git(root, &["checkout", "-qb", "feature"]);

    fs::write(nested.join("bad.js"), complex_function()).unwrap();
    fs::write(nested.join("Foo.zig"), "pub fn foo() void {}\n").unwrap();

    for args in [
        vec!["check", "--format", "json", "."],
        vec!["check", "--changed", "--format", "json"],
        vec!["check", "--base", "main", "--format", "json"],
    ] {
        let output = command_output(root, &args);
        assert_eq!(
            output.status.code(),
            Some(1),
            "args={args:?} stderr={}",
            String::from_utf8_lossy(&output.stderr)
        );
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        let violations = report["violations"].as_array().unwrap();
        assert!(!violations.is_empty(), "args={args:?} report={report}");
        for item in violations {
            assert_eq!(item["file"], "sub/nested/bad.js", "args={args:?} {item}");
        }
        let unverified = report["unverified"].as_array().unwrap();
        assert_eq!(unverified.len(), 1, "args={args:?} report={report}");
        assert_eq!(
            unverified[0]["file"], "sub/nested/Foo.zig",
            "args={args:?} {unverified:?}"
        );
    }

    // Text output keeps native OS separators.
    let text_output = command_output(root, &["check", "."]);
    assert_eq!(text_output.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&text_output.stdout).contains(&native("sub/nested/bad.js")),
        "stdout={}",
        String::from_utf8_lossy(&text_output.stdout)
    );

    // `explain --format json` and `tests --format json` also use `/` on every OS.
    let native_file = native("sub/nested/bad.js");
    let explain = command_output(root, &["explain", "--format", "json", &native_file]);
    assert_eq!(explain.status.code(), Some(0));
    let explain_json: serde_json::Value = serde_json::from_slice(&explain.stdout).unwrap();
    assert_eq!(explain_json["file"], "sub/nested/bad.js");

    let native_dir = native("sub/nested");
    let tests = command_output(root, &["tests", "--format", "json", &native_dir]);
    assert_eq!(tests.status.code(), Some(0));
    let tests_json: serde_json::Value = serde_json::from_slice(&tests.stdout).unwrap();
    assert_eq!(tests_json["scope"], "sub/nested");
}

#[test]
fn check_format_sarif_reports_rules_levels_baseline_and_slash_uris() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("sub")).unwrap();
    fs::write(root.join(".pickcheck.json"), r#"{"limits":{"params":1}}"#).unwrap();
    fs::write(
        root.join("sub/legacy.js"),
        "function legacy(a, b) {\n  return a + b;\n}\n",
    )
    .unwrap();
    init_repo(root);
    commit_all(root, "initial");
    git(root, &["checkout", "-qb", "feature"]);

    // Clean run emits valid SARIF 2.1.0 with empty results and exit 0.
    let clean = command_output(
        root,
        &[
            "check",
            "--base",
            "main",
            "--fail-on",
            "new,worsened,unmatched",
            "--format",
            "sarif",
        ],
    );
    assert_eq!(clean.status.code(), Some(0));
    let clean_json: serde_json::Value = serde_json::from_slice(&clean.stdout).unwrap();
    assert_eq!(
        clean_json["$schema"],
        "https://json.schemastore.org/sarif-2.1.0.json"
    );
    assert_eq!(clean_json["version"], "2.1.0");
    assert_eq!(
        clean_json["runs"][0]["tool"]["driver"]["name"],
        "Pickforge Talanton"
    );
    assert_eq!(
        clean_json["runs"][0]["tool"]["driver"]["rules"]
            .as_array()
            .unwrap()
            .len(),
        7
    );
    assert_eq!(
        clean_json["runs"][0]["results"].as_array().unwrap().len(),
        0
    );

    // Touch legacy (unchanged params 2 > 1) and add a new violation in a path with spaces.
    fs::write(
        root.join("sub/legacy.js"),
        "function legacy(a, b) {\n  return a + b + 1;\n}\n",
    )
    .unwrap();
    fs::write(
        root.join("sub/my file.js"),
        "function added(a, b) { return a; }\n",
    )
    .unwrap();

    let mixed = command_output(
        root,
        &[
            "check",
            "--base",
            "main",
            "--fail-on",
            "new,worsened,unmatched",
            "--format",
            "sarif",
        ],
    );
    assert_eq!(mixed.status.code(), Some(1));
    let report: serde_json::Value = serde_json::from_slice(&mixed.stdout).unwrap();
    let run = &report["runs"][0];
    assert_eq!(run["invocations"][0]["executionSuccessful"], true);
    assert_eq!(run["properties"]["base"]["ref"], "main");
    assert_eq!(
        run["properties"]["fail_on"],
        serde_json::json!(["new", "worsened", "unmatched"])
    );
    let results = run["results"].as_array().unwrap();
    assert_eq!(results.len(), 2);

    let legacy = results
        .iter()
        .find(|item| item["properties"]["function"] == "legacy")
        .unwrap();
    assert_eq!(legacy["ruleId"], "talanton/params");
    assert_eq!(legacy["level"], "warning");
    assert_eq!(legacy["properties"]["status"], "unchanged");
    assert_eq!(legacy["properties"]["base_metrics"]["params"], 2);
    assert_eq!(
        legacy["locations"][0]["physicalLocation"]["artifactLocation"]["uri"],
        "sub/legacy.js"
    );
    assert_eq!(
        legacy["locations"][0]["physicalLocation"]["region"]["startLine"],
        1
    );

    let added = results
        .iter()
        .find(|item| item["properties"]["function"] == "added")
        .unwrap();
    assert_eq!(added["ruleId"], "talanton/params");
    assert_eq!(added["level"], "error");
    assert_eq!(added["properties"]["status"], "new");
    assert!(added["properties"]["base_metrics"].is_null());
    assert_eq!(
        added["locations"][0]["physicalLocation"]["artifactLocation"]["uri"],
        "sub/my%20file.js"
    );

    // Warning-only run exits 0 and still reports warning results in SARIF.
    fs::remove_file(root.join("sub/my file.js")).unwrap();
    let warn_only = command_output(
        root,
        &[
            "check",
            "--base",
            "main",
            "--fail-on",
            "new,worsened,unmatched",
            "--format",
            "sarif",
        ],
    );
    assert_eq!(warn_only.status.code(), Some(0));
    let warn_json: serde_json::Value = serde_json::from_slice(&warn_only.stdout).unwrap();
    assert_eq!(warn_json["runs"][0]["results"][0]["level"], "warning");

    // --verbose and --summary conflict with --format sarif; explain/tests reject sarif.
    for args in [
        vec!["check", "--format", "sarif", "--verbose", "."],
        vec!["check", "--format", "sarif", "--summary", "."],
        vec!["explain", "--format", "sarif", "sub/legacy.js"],
        vec!["tests", "--format", "sarif", "."],
    ] {
        let bad = command_output(root, &args);
        assert_eq!(bad.status.code(), Some(2), "args={args:?}");
    }
}

#[test]
fn check_format_sarif_from_subdirectory_emits_repo_root_relative_uris() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let sub = root.join("sub");
    fs::create_dir_all(&sub).unwrap();
    fs::write(root.join(".pickcheck.json"), r#"{"limits":{"params":1}}"#).unwrap();
    fs::write(sub.join("a.js"), "function ok(a) { return a; }\n").unwrap();
    init_repo(root);
    commit_all(root, "initial");

    fs::write(sub.join("a.js"), "function bad(a, b) { return a; }\n").unwrap();

    for args in [
        vec!["check", "--format", "sarif", "."],
        vec!["check", "--base", "HEAD", "--format", "sarif"],
    ] {
        let output = command_output(&sub, &args);
        assert_eq!(output.status.code(), Some(1), "args={args:?}");
        let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(
            json["runs"][0]["results"][0]["locations"][0]["physicalLocation"]["artifactLocation"]
                ["uri"],
            "sub/a.js",
            "args={args:?}"
        );
    }

    #[cfg(not(windows))]
    {
        let colon_dir = root.join("C:");
        fs::create_dir_all(&colon_dir).unwrap();
        fs::write(colon_dir.join("a.js"), "function bad(a, b) { return a; }\n").unwrap();
        let output = command_output(root, &["check", "--format", "sarif", "C:/a.js"]);
        assert_eq!(output.status.code(), Some(1));
        let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(
            json["runs"][0]["results"][0]["locations"][0]["physicalLocation"]["artifactLocation"]
                ["uri"],
            "C%3A/a.js"
        );
    }
}

#[cfg(unix)]
#[test]
fn action_scripts_verify_checksums_and_propagate_sarif_and_exit_codes() {
    use sha2::{Digest, Sha256};

    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    let install_script = repo_root.join("scripts/action-install.sh");
    let check_script = repo_root.join("scripts/action-check.sh");
    let bin_path = Path::new(env!("CARGO_BIN_EXE_talanton"));
    let version = env!("CARGO_PKG_VERSION");

    let (os_name, arch_name, target) = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => ("Linux", "X64", "x86_64-unknown-linux-gnu"),
        ("linux", "aarch64") => ("Linux", "ARM64", "aarch64-unknown-linux-gnu"),
        ("macos", "x86_64") => ("macOS", "X64", "x86_64-apple-darwin"),
        ("macos", "aarch64") => ("macOS", "ARM64", "aarch64-apple-darwin"),
        other => panic!("unexpected unix target: {other:?}"),
    };

    let tmp = tempfile::tempdir().unwrap();
    let release_dir = tmp.path().join("releases").join(format!("v{version}"));
    let pack_root = tmp.path().join("pack");
    let folder = pack_root.join(format!("pickforge-talanton-{target}"));
    fs::create_dir_all(&release_dir).unwrap();
    fs::create_dir_all(&folder).unwrap();
    fs::copy(bin_path, folder.join("talanton")).unwrap();

    let archive_name = format!("pickforge-talanton-{target}.tar.xz");
    let archive_path = release_dir.join(&archive_name);
    let tar_status = Command::new("tar")
        .args(["-cJf"])
        .arg(&archive_path)
        .arg("-C")
        .arg(&pack_root)
        .arg(format!("pickforge-talanton-{target}"))
        .status()
        .unwrap();
    assert!(tar_status.success());

    let archive_bytes = fs::read(&archive_path).unwrap();
    let digest: String = Sha256::digest(&archive_bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    fs::write(
        release_dir.join(format!("{archive_name}.sha256")),
        format!("{digest} *{archive_name}\n"),
    )
    .unwrap();

    let base_url = format!("file://{}", tmp.path().join("releases").display());
    let gh_output = tmp.path().join("github_output");
    fs::write(&gh_output, "").unwrap();
    let dest_dir = tmp.path().join("installed");

    // 1. Valid install via release .sha256 file.
    let ok = Command::new("bash")
        .arg(&install_script)
        .args([
            "--release-base-url",
            &base_url,
            "--os",
            os_name,
            "--arch",
            arch_name,
            "--dest",
        ])
        .arg(&dest_dir)
        .env("TALANTON_VERSION", version)
        .env("GITHUB_OUTPUT", &gh_output)
        .output()
        .unwrap();
    assert!(
        ok.status.success(),
        "install failed: {}",
        String::from_utf8_lossy(&ok.stderr)
    );
    let outputs = fs::read_to_string(&gh_output).unwrap();
    let installed_bin = outputs
        .lines()
        .find_map(|line| line.strip_prefix("binary="))
        .expect("missing binary output");
    assert!(Path::new(installed_bin).is_file());

    // 2. Tampered checksum fails before unpacking.
    let bad_sha = Command::new("bash")
        .arg(&install_script)
        .args([
            "--release-base-url",
            &base_url,
            "--os",
            os_name,
            "--arch",
            arch_name,
        ])
        .env("TALANTON_VERSION", version)
        .env("TALANTON_SHA256", "0".repeat(64))
        .output()
        .unwrap();
    assert!(!bad_sha.status.success());
    assert!(String::from_utf8_lossy(&bad_sha.stderr).contains("SHA-256 mismatch"));

    // 3. Unpinned / non-semver version is rejected.
    let bad_ver = Command::new("bash")
        .arg(&install_script)
        .env("PICKCHECK_VERSION", "latest")
        .output()
        .unwrap();
    assert!(!bad_ver.status.success());

    // 4. action-check.sh on clean, failing (exit 1), and runtime error (exit 2) repos.
    let git_dir = tmp.path().join("repo");
    fs::create_dir_all(&git_dir).unwrap();
    fs::write(git_dir.join(".pickcheck.json"), r#"{"limits":{"params":1}}"#).unwrap();
    fs::write(git_dir.join("a.js"), "function ok(a) { return a; }\n").unwrap();
    init_repo(&git_dir);
    commit_all(&git_dir, "initial");
    git(&git_dir, &["checkout", "-qb", "pr"]);

    let sarif_path = git_dir.join("reports/talanton.sarif");
    let check_out = tmp.path().join("check_output");
    fs::write(&check_out, "").unwrap();
    let clean = Command::new("bash")
        .arg(&check_script)
        .current_dir(&git_dir)
        .env("TALANTON_BIN", installed_bin)
        .env("INPUT_BASE", "main")
        .env("INPUT_FAIL_ON", "new,worsened,unmatched")
        .env("INPUT_SARIF_FILE", &sarif_path)
        .env("GITHUB_OUTPUT", &check_out)
        .output()
        .unwrap();
    assert!(clean.status.success());
    let clean_outputs = fs::read_to_string(&check_out).unwrap();
    assert!(clean_outputs.contains("exit-code=0\n"));
    assert!(clean_outputs.contains("has-sarif=true\n"));
    assert!(sarif_path.is_file());

    // Introduce a violation: action-check exits 0 (so upload runs) with exit-code=1.
    fs::write(git_dir.join("a.js"), "function bad(a, b) { return a; }\n").unwrap();
    fs::write(&check_out, "").unwrap();
    let failing = Command::new("bash")
        .arg(&check_script)
        .current_dir(&git_dir)
        .env("PICKCHECK_BIN", installed_bin)
        .env("INPUT_BASE", "main")
        .env("INPUT_FAIL_ON", "new,worsened,unmatched")
        .env("INPUT_SARIF_FILE", &sarif_path)
        .env("GITHUB_OUTPUT", &check_out)
        .output()
        .unwrap();
    assert!(failing.status.success());
    let fail_outputs = fs::read_to_string(&check_out).unwrap();
    assert!(fail_outputs.contains("exit-code=1\n"));
    assert!(fail_outputs.contains("has-sarif=true\n"));
    let sarif_json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&sarif_path).unwrap()).unwrap();
    assert_eq!(sarif_json["runs"][0]["results"][0]["level"], "error");

    // Runtime error (unknown base ref) exits 2 immediately without writing SARIF.
    let err_sarif = git_dir.join("reports/err.sarif");
    fs::write(&check_out, "").unwrap();
    let errored = Command::new("bash")
        .arg(&check_script)
        .current_dir(&git_dir)
        .env("PICKCHECK_BIN", installed_bin)
        .env("INPUT_BASE", "nonexistent-ref")
        .env("INPUT_SARIF_FILE", &err_sarif)
        .env("GITHUB_OUTPUT", &check_out)
        .output()
        .unwrap();
    assert_eq!(errored.status.code(), Some(2));
    assert!(!err_sarif.exists());
    let err_outputs = fs::read_to_string(&check_out).unwrap();
    assert!(err_outputs.contains("exit-code=2\n"));
    assert!(err_outputs.contains("has-sarif=false\n"));
}

fn strip_ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\x1b' && chars.peek() == Some(&'[') {
            chars.next();
            for next in chars.by_ref() {
                if next == 'm' {
                    break;
                }
            }
        } else {
            out.push(ch);
        }
    }
    out
}

#[test]
fn color_always_applies_marble_and_ember_without_altering_plain_text() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(
        root.join(".pickcheck.json"),
        r#"{"limits":{"cognitive":1},"tests":{"budget":{"max_ratio":0.5}}}"#,
    )
    .unwrap();
    fs::write(
        root.join("bad.js"),
        "function bad(a) { if (a) { if (a) { return 1; } } return 0; }\n",
    )
    .unwrap();
    fs::write(root.join("bad.test.js"), "test('x', () => {\n  a();\n});\n").unwrap();
    fs::write(root.join("note.kt"), "fun f() = 1\n").unwrap();

    for args in [
        &["check", "bad.js", "note.kt"][..],
        &["check", "--summary", "bad.js", "note.kt"][..],
        &["explain", "bad.js:1"][..],
        &["tests", "."][..],
        &["doctor"][..],
    ] {
        let plain = command_output(root, args);
        let mut colored_args = vec!["--color", "always"];
        colored_args.extend_from_slice(args);
        let colored = command_output(root, &colored_args);
        let plain_out = String::from_utf8_lossy(&plain.stdout);
        let colored_out = String::from_utf8_lossy(&colored.stdout);
        assert_eq!(plain.status.code(), colored.status.code(), "{args:?}");
        assert!(!plain_out.contains('\x1b'), "piped auto stayed plain: {args:?}");
        assert!(colored_out.contains('\x1b'), "always colored: {args:?}");
        assert_eq!(strip_ansi(&colored_out), plain_out, "{args:?}");
    }

    let err = command_output(root, &["--color", "always", "check", "--changed"]);
    assert_eq!(err.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&err.stderr);
    assert!(stderr.contains("\x1b[1;38;2;255;122;26merror:\x1b[0m"));
}

#[test]
fn color_never_hooks_json_and_sarif_emit_zero_ansi_escapes() {
    let dir = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(
        root.join("bad.js"),
        "function bad(a, b, c, d, e, f, g) { return a; }\n",
    )
    .unwrap();

    for args in [
        &["--color", "never", "check", "bad.js"][..],
        &["--color", "always", "check", "--format", "json", "bad.js"][..],
        &["--color", "always", "check", "--format", "sarif", "bad.js"][..],
        &["--color", "always", "check", "--format", "json", "missing.js"][..],
        &["--color", "always", "check", "--format", "sarif", "missing.js"][..],
        &["--color", "always", "explain", "--format", "json", "missing.js"][..],
        &["--color", "always", "tests", "--format", "json", "missing.js"][..],
    ] {
        let out = command_output(root, args);
        assert!(!String::from_utf8_lossy(&out.stdout).contains('\x1b'), "{args:?}");
        assert!(!String::from_utf8_lossy(&out.stderr).contains('\x1b'), "{args:?}");
    }

    let payload = serde_json::json!({
        "hook_event_name": "PostToolUse",
        "cwd": root,
        "tool_name": "Edit",
        "tool_input": {"file_path": root.join("bad.js")}
    })
    .to_string();
    let mut child = binary()
        .args(["--color", "always", "hook", "claude"])
        .env("PICKCHECK_HOME", state.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(payload.as_bytes())
        .unwrap();
    let hook = child.wait_with_output().unwrap();
    assert!(hook.status.success());
    let stdout = String::from_utf8_lossy(&hook.stdout);
    assert!(stdout.contains("\"decision\":\"block\""));
    assert!(!stdout.contains('\x1b'));
    assert!(!String::from_utf8_lossy(&hook.stderr).contains('\x1b'));
}

#[test]
fn init_writes_talanton_config_and_warns_when_legacy_pickcheck_exists() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join(".pickcheck.json"), r#"{"limits":{"depth":2}}"#).unwrap();
    let first = command_output(root, &["init"]);
    assert_eq!(first.status.code(), Some(0));
    assert!(root.join(".talanton.json").is_file());
    assert!(root.join(".pickcheck.json").is_file());
    assert!(
        String::from_utf8_lossy(&first.stderr).contains("was left untouched"),
        "stderr: {}",
        String::from_utf8_lossy(&first.stderr)
    );
    let written: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(root.join(".talanton.json")).unwrap()).unwrap();
    assert_eq!(written["limits"]["depth"], 2);

    let second = command_output(root, &["init"]);
    assert_eq!(second.status.code(), Some(2));
}

#[test]
fn scan_emits_dual_config_note_and_tracks_talanton_config_diff() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    init_repo(root);
    fs::write(root.join("a.js"), "function a() { return 1; }\n").unwrap();
    fs::write(root.join(".pickcheck.json"), r#"{"limits":{"depth":1}}"#).unwrap();
    commit_all(root, "initial");

    fs::write(root.join(".talanton.json"), r#"{"limits":{"depth":3}}"#).unwrap();
    let out = command_output(root, &["check", "--changed"]);
    assert_eq!(out.status.code(), Some(0));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("note: .talanton.json changed in this diff"),
        "stderr: {stderr}"
    );

    let explicit = command_output(root, &["check", "a.js"]);
    assert_eq!(explicit.status.code(), Some(0));
    let stderr = String::from_utf8_lossy(&explicit.stderr);
    assert!(
        stderr.contains("both .talanton.json and .pickcheck.json exist"),
        "stderr: {stderr}"
    );
}

#[test]
fn talanton_primary_binary_and_pickcheck_alias_share_cli_and_keep_hooks_silent() {
    let dir = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(
        root.join("bad.js"),
        "function bad(a, b, c, d, e, f, g) { return a; }\n",
    )
    .unwrap();

    let talanton_ver = Command::new(env!("CARGO_BIN_EXE_talanton"))
        .arg("--version")
        .output()
        .unwrap();
    assert!(talanton_ver.status.success());
    assert_eq!(
        String::from_utf8_lossy(&talanton_ver.stdout).trim(),
        format!("talanton {}", env!("CARGO_PKG_VERSION"))
    );

    let pickcheck_ver = Command::new(env!("CARGO_BIN_EXE_pickcheck"))
        .arg("--version")
        .output()
        .unwrap();
    assert!(pickcheck_ver.status.success());
    assert_eq!(
        String::from_utf8_lossy(&pickcheck_ver.stdout).trim(),
        format!("pickcheck {}", env!("CARGO_PKG_VERSION"))
    );

    let talanton_summary = Command::new(env!("CARGO_BIN_EXE_talanton"))
        .current_dir(root)
        .args(["check", "--summary", "bad.js"])
        .output()
        .unwrap();
    assert_eq!(talanton_summary.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&talanton_summary.stdout)
            .ends_with("DETAILS talanton check --verbose <file>\n")
    );

    let payload = serde_json::json!({
        "hook_event_name": "PostToolUse",
        "cwd": root,
        "tool_name": "Edit",
        "tool_input": {"file_path": root.join("bad.js")}
    })
    .to_string();
    let mut child = Command::new(env!("CARGO_BIN_EXE_pickcheck"))
        .args(["hook", "claude"])
        .env("TALANTON_HOME", state.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(payload.as_bytes())
        .unwrap();
    let hook = child.wait_with_output().unwrap();
    assert!(hook.status.success());
    assert!(String::from_utf8_lossy(&hook.stdout).contains("\"decision\":\"block\""));
    assert!(
        String::from_utf8_lossy(&hook.stderr).is_empty(),
        "pickcheck hook stderr must stay silent: {}",
        String::from_utf8_lossy(&hook.stderr)
    );
}
