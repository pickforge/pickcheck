use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

use serde_json::Value;

fn run(cwd: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_pickcheck"))
        .current_dir(cwd)
        .env("XDG_CONFIG_HOME", cwd.join(".no-user-config"))
        .arg("tests")
        .args(args)
        .output()
        .unwrap()
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn json(output: &Output) -> Value {
    serde_json::from_slice(&output.stdout).unwrap()
}

/// Writes `count` counted lines, each followed by a whitespace-only line
/// that does not count.
fn write_lines(path: &Path, count: usize) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, "let x = 1;\n  \t\n".repeat(count)).unwrap();
}

fn write_budget(root: &Path, max_ratio: &str) {
    fs::write(
        root.join(".pickcheck.json"),
        format!(r#"{{"tests":{{"budget":{{"max_ratio":{max_ratio}}}}}}}"#),
    )
    .unwrap();
}

fn git(cwd: &Path, args: &[&str]) {
    let status = Command::new("git")
        .current_dir(cwd)
        .args(args)
        .status()
        .unwrap();
    assert!(status.success());
}

/// A repository whose `main` holds `source` source lines and `tests` test
/// lines.
fn repo_with_base(root: &Path, source: usize, tests: usize) {
    write_lines(&root.join("src/lib.rs"), source);
    write_lines(&root.join("tests/lib.rs"), tests);
    git(root, &["init", "-q", "-b", "main"]);
    git(root, &["config", "user.email", "test@example.com"]);
    git(root, &["config", "user.name", "Test"]);
    git(root, &["add", "."]);
    git(root, &["commit", "-qm", "base"]);
}

#[test]
fn reports_without_a_ceiling_and_skips_ignored_and_unsupported_files() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write_lines(&root.join("src/main.rs"), 8);
    write_lines(&root.join("src/app.test.ts"), 4);
    write_lines(&root.join("README.md"), 50);
    write_lines(&root.join("src/Foo.zig"), 50);
    write_lines(&root.join("dist/bundle.js"), 50);
    write_lines(&root.join("vendor/skip.rs"), 50);
    fs::write(
        root.join(".pickcheck.json"),
        r#"{"ignore":["**/dist/**","vendor/**"]}"#,
    )
    .unwrap();

    let output = run(root, &[]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        stdout(&output),
        "PASS tests .  ratio 0.500, no max_ratio\n\
         source 8 lines, 1 files\n\
         tests 4 lines, 1 files\n"
    );
}

#[test]
fn gitignored_files_do_not_count() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    repo_with_base(root, 4, 2);
    fs::write(root.join(".gitignore"), "gen/\n").unwrap();
    write_lines(&root.join("gen/out.rs"), 40);
    let report = json(&run(root, &["--format", "json"]));
    assert_eq!(report["source_lines"], 4);
    assert_eq!(report["source_files"], 1);
}

#[test]
fn ceiling_fails_only_strictly_above() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write_lines(&root.join("src/lib.rs"), 10);
    write_lines(&root.join("tests/lib.rs"), 5);

    write_budget(root, "0.5");
    let equal = run(root, &[]);
    assert_eq!(equal.status.code(), Some(0));
    assert!(stdout(&equal).starts_with("PASS tests .  ratio 0.500 <= 0.500\n"));

    write_budget(root, "0.4");
    let above = run(root, &[]);
    assert_eq!(above.status.code(), Some(1));
    assert!(stdout(&above).starts_with("FAIL tests .  ratio 0.500 > 0.400\n"));
    assert_eq!(json(&run(root, &["--format", "json"]))["status"], "over");

    write_budget(root, "1");
    assert_eq!(run(root, &[]).status.code(), Some(0));
}

#[test]
fn a_ratio_equal_to_a_decimal_ceiling_passes() {
    // 0.29 * 100.0 is below 29 in floating point, so a product comparison
    // would report this scope as above its own ratio.
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write_lines(&root.join("src/lib.rs"), 100);
    write_lines(&root.join("tests/lib.rs"), 29);
    write_budget(root, "0.29");
    assert_eq!(run(root, &[]).status.code(), Some(0));

    write_lines(&root.join("tests/lib.rs"), 30);
    assert_eq!(run(root, &[]).status.code(), Some(1));
}

#[test]
fn submodule_files_do_not_count_at_either_revision() {
    let outer = tempfile::tempdir().unwrap();
    let inner = tempfile::tempdir().unwrap();
    repo_with_base(inner.path(), 50, 50);
    let root = outer.path();
    repo_with_base(root, 10, 4);
    git(
        root,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            inner.path().to_str().unwrap(),
            "vendor/dep",
        ],
    );
    git(root, &["commit", "-qm", "add submodule"]);
    let report = json(&run(root, &["--base", "HEAD", "--format", "json"]));
    assert_eq!(report["source_lines"], 10);
    assert_eq!(report["test_lines"], 4);
    assert_eq!(report["base"]["source_lines"], 10);
    assert_eq!(report["base"]["test_lines"], 4);

    // Files left in a deinitialized submodule do not count for a scope there.
    git(root, &["submodule", "deinit", "-q", "-f", "vendor/dep"]);
    write_lines(&root.join("vendor/dep/src/left.rs"), 7);
    let inside = json(&run(root, &["--format", "json", "vendor/dep"]));
    assert_eq!(inside["source_lines"], 0);
    assert_eq!(inside["test_lines"], 0);
}

#[test]
fn zero_source_lines_have_no_ratio() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write_lines(&root.join("tests/only.rs"), 3);

    let report = json(&run(root, &["--format", "json"]));
    assert_eq!(report["ratio"], Value::Null);
    assert_eq!(report["status"], "ok");

    write_budget(root, "100");
    let output = run(root, &[]);
    assert_eq!(output.status.code(), Some(1));
    assert!(stdout(&output).starts_with("FAIL tests .  ratio n/a > 100.000\n"));

    fs::remove_file(root.join("tests/only.rs")).unwrap();
    assert_eq!(run(root, &[]).status.code(), Some(0));
}

#[test]
fn json_report_has_the_documented_shape() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    repo_with_base(root, 10, 4);
    write_budget(root, "0.5");
    write_lines(&root.join("tests/more.rs"), 2);
    fs::create_dir(root.join("sub")).unwrap();

    let output = run(&root.join("sub"), &["--base", "main", "--format", "json"]);
    assert_eq!(output.status.code(), Some(1));
    let report = json(&output);
    let keys = report
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect::<Vec<_>>();
    assert_eq!(
        keys,
        [
            "base",
            "max_ratio",
            "ratio",
            "scope",
            "source_files",
            "source_lines",
            "status",
            "test_files",
            "test_lines",
            "version"
        ]
    );
    assert_eq!(report["scope"], "..");
    assert_eq!(report["source_lines"], 10);
    assert_eq!(report["test_lines"], 6);
    assert_eq!(report["source_files"], 1);
    assert_eq!(report["test_files"], 2);
    assert_eq!(report["ratio"], 0.6);
    assert_eq!(report["max_ratio"], 0.5);
    assert_eq!(report["status"], "new");
    assert_eq!(
        report["base"],
        serde_json::json!({"source_lines": 10, "test_lines": 4, "ratio": 0.4})
    );
    assert_eq!(json(&run(root, &["--format", "json"]))["base"], Value::Null);
}

#[test]
fn base_statuses_compare_with_the_merge_base() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    repo_with_base(root, 10, 8);
    write_budget(root, "0.5");
    let cases = [
        (
            10,
            9,
            1,
            "FAIL tests .  ratio 0.900 > 0.500  worsened from 0.800",
        ),
        (
            10,
            7,
            1,
            "FAIL tests .  ratio 0.700 > 0.500  improved from 0.800",
        ),
        (20, 16, 1, "FAIL tests .  ratio 0.800 > 0.500  unchanged"),
        (10, 5, 0, "PASS tests .  ratio 0.500 <= 0.500"),
    ];
    for (source, tests, code, first) in cases {
        write_lines(&root.join("src/lib.rs"), source);
        write_lines(&root.join("tests/lib.rs"), tests);
        let output = run(root, &["--base", "main"]);
        assert_eq!(output.status.code(), Some(code), "{first}");
        assert_eq!(stdout(&output).lines().next(), Some(first));
    }
    assert_eq!(
        stdout(&run(root, &["--base", "main"])),
        "PASS tests .  ratio 0.500 <= 0.500\n\
         source 10 lines, 1 files  +0 lines\n\
         tests 5 lines, 1 files  -3 lines\n\
         base source 10 lines, tests 8 lines, ratio 0.800\n"
    );
}

#[test]
fn fail_on_selects_failing_statuses() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    repo_with_base(root, 10, 8);
    write_budget(root, "0.5");
    write_lines(&root.join("tests/lib.rs"), 7);

    let warned = run(root, &["--base", "main", "--fail-on", "new,worsened"]);
    assert_eq!(warned.status.code(), Some(0));
    assert!(stdout(&warned).starts_with("WARN tests .  ratio 0.700 > 0.500  improved"));

    let failed = run(root, &["--base", "main", "--fail-on", "improved"]);
    assert_eq!(failed.status.code(), Some(1));

    let unknown = run(root, &["--base", "main", "--fail-on", "unmatched"]);
    assert_eq!(unknown.status.code(), Some(2));
    assert!(stderr(&unknown).contains("unknown --fail-on status 'unmatched'"));

    assert_eq!(run(root, &["--fail-on", "new"]).status.code(), Some(2));
}

#[test]
fn base_errors_exit_two() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write_lines(&root.join("src/lib.rs"), 1);
    let outside = run(root, &["--base", "main"]);
    assert_eq!(outside.status.code(), Some(2));
    assert!(stderr(&outside).contains("--base requires a Git repository with HEAD"));

    repo_with_base(root, 1, 1);
    let missing = run(root, &["--base", "nope"]);
    assert_eq!(missing.status.code(), Some(2));
    assert!(stderr(&missing).contains("--base nope does not name a commit"));
}

#[test]
fn base_scope_follows_the_path_argument() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    repo_with_base(root, 6, 2);
    write_lines(&root.join("other/lib.rs"), 30);
    git(root, &["add", "."]);
    git(root, &["commit", "-qm", "other"]);
    write_lines(&root.join("pkg/src/lib.rs"), 4);
    write_lines(&root.join("pkg/tests/lib.rs"), 2);
    git(root, &["add", "."]);
    git(root, &["commit", "-qm", "pkg"]);
    git(root, &["branch", "-q", "base"]);
    write_lines(&root.join("pkg/tests/lib.rs"), 3);

    let report = json(&run(root, &["--base", "base", "--format", "json", "pkg"]));
    assert_eq!(report["scope"], "pkg");
    assert_eq!(report["source_lines"], 4);
    assert_eq!(report["test_lines"], 3);
    assert_eq!(report["base"]["source_lines"], 4);
    assert_eq!(report["base"]["test_lines"], 2);
}

#[test]
fn budget_config_errors_name_the_key_and_file() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write_lines(&root.join("src/lib.rs"), 1);
    for value in ["-1", "\"0.5\"", "true", "[1]"] {
        write_budget(root, value);
        let output = run(root, &[]);
        assert_eq!(output.status.code(), Some(2), "{value}");
        let error = stderr(&output);
        assert!(error.contains("`tests.budget.max_ratio`"), "{error}");
        assert!(error.contains(".pickcheck.json"), "{error}");
    }
    fs::write(
        root.join("custom.json"),
        r#"{"tests":{"budget":{"ratio":1}}}"#,
    )
    .unwrap();
    let unknown = run(root, &["--config", "custom.json"]);
    assert_eq!(unknown.status.code(), Some(2));
    let error = stderr(&unknown);
    assert!(error.contains("`tests.budget.ratio`") && error.contains("custom.json"));
}

#[test]
fn budget_alone_keeps_the_default_test_patterns() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write_lines(&root.join("src/lib.rs"), 4);
    write_lines(&root.join("src/lib_test.go"), 2);
    fs::write(root.join(".pickcheck.json"), r#"{"tests":{"budget":{}}}"#).unwrap();
    let report = json(&run(root, &["--format", "json"]));
    assert_eq!(report["test_lines"], 2);
    assert_eq!(report["max_ratio"], Value::Null);
}

#[test]
fn scope_must_be_a_directory() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write_lines(&root.join("src/lib.rs"), 1);
    let output = run(root, &["src/lib.rs"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("tests needs a directory"));
}
