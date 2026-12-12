//! SARIF 2.1.0 report serialization for `pickcheck check --format sarif`.

use std::{
    borrow::Cow,
    ffi::OsStr,
    fmt::Write as _,
    path::{Component, Path, PathBuf},
};

use pickforge_talanton_core::{Baseline, Metric, ScanResult, Status, Unverified, Violation};
use serde::Serialize;

use crate::Scope;

const SCHEMA: &str = "https://json.schemastore.org/sarif-2.1.0.json";
const SARIF_VERSION: &str = "2.1.0";
const TOOL_NAME: &str = "Pickforge Talanton";
const INFORMATION_URI: &str = "https://github.com/pickforge/pickcheck";
const HELP_URI: &str = "https://github.com/pickforge/pickcheck#metrics";

#[derive(Serialize)]
struct SarifLog<'a> {
    #[serde(rename = "$schema")]
    schema: &'static str,
    version: &'static str,
    runs: [Run<'a>; 1],
}

#[derive(Serialize)]
struct Run<'a> {
    tool: Tool,
    invocations: [Invocation; 1],
    results: Vec<SarifResult<'a>>,
    properties: RunProperties<'a>,
}

#[derive(Serialize)]
struct Tool {
    driver: Driver,
}

#[derive(Serialize)]
struct Driver {
    name: &'static str,
    version: &'static str,
    #[serde(rename = "informationUri")]
    information_uri: &'static str,
    rules: Vec<Rule>,
}

#[derive(Serialize)]
struct Rule {
    id: String,
    name: &'static str,
    #[serde(rename = "shortDescription")]
    short_description: Message,
    #[serde(rename = "helpUri")]
    help_uri: &'static str,
    #[serde(rename = "defaultConfiguration")]
    default_configuration: Configuration,
}

#[derive(Serialize)]
struct Configuration {
    level: &'static str,
}

#[derive(Serialize)]
struct Invocation {
    #[serde(rename = "executionSuccessful")]
    execution_successful: bool,
}

#[derive(Serialize)]
struct SarifResult<'a> {
    #[serde(rename = "ruleId")]
    rule_id: String,
    #[serde(rename = "ruleIndex", skip_serializing_if = "Option::is_none")]
    rule_index: Option<usize>,
    level: &'static str,
    message: Message,
    locations: [Location; 1],
    properties: ResultProperties<'a>,
}

#[derive(Serialize)]
struct Message {
    text: String,
}

#[derive(Serialize)]
struct Location {
    #[serde(rename = "physicalLocation")]
    physical_location: PhysicalLocation,
}

#[derive(Serialize)]
struct PhysicalLocation {
    #[serde(rename = "artifactLocation")]
    artifact_location: ArtifactLocation,
    region: Region,
}

#[derive(Serialize)]
struct ArtifactLocation {
    uri: String,
}

#[derive(Serialize)]
struct Region {
    #[serde(rename = "startLine")]
    start_line: usize,
}

#[derive(Serialize)]
struct ResultProperties<'a> {
    function: &'a str,
    metric: &'a str,
    value: usize,
    limit: usize,
    #[serde(flatten)]
    baseline: Option<&'a Baseline>,
}

#[derive(Serialize)]
struct RunProperties<'a> {
    checked: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    base: Option<SarifBase<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    fail_on: Option<&'a [Status]>,
    unverified: &'a [Unverified],
    notes: &'a [String],
}

#[derive(Serialize)]
struct SarifBase<'a> {
    #[serde(rename = "ref")]
    reference: &'a str,
    commit: &'a str,
}

pub(crate) fn render(
    result: &ScanResult,
    scope: Scope<'_>,
    commit: Option<&str>,
    cwd: &Path,
    repo_root: Option<&Path>,
) -> serde_json::Result<String> {
    let (base, fail_on) = match (scope, commit) {
        (Scope::Base { base, fail_on }, Some(commit)) => (
            Some(SarifBase {
                reference: base,
                commit,
            }),
            Some(fail_on.unwrap_or(&Status::ALL)),
        ),
        _ => (None, None),
    };
    let log = SarifLog {
        schema: SCHEMA,
        version: SARIF_VERSION,
        runs: [Run {
            tool: Tool {
                driver: Driver {
                    name: TOOL_NAME,
                    version: env!("CARGO_PKG_VERSION"),
                    information_uri: INFORMATION_URI,
                    rules: Metric::ALL.into_iter().map(rule_for).collect(),
                },
            },
            invocations: [Invocation {
                execution_successful: true,
            }],
            results: result
                .violations
                .iter()
                .map(|item| result_for(item, scope, cwd, repo_root))
                .collect(),
            properties: RunProperties {
                checked: result.checked,
                base,
                fail_on,
                unverified: &result.unverified,
                notes: &result.notes,
            },
        }],
    };
    serde_json::to_string_pretty(&log)
}

fn rule_id(metric: &str) -> String {
    format!("talanton/{metric}")
}

fn rule_for(metric: Metric) -> Rule {
    let (name, description) = match metric {
        Metric::Complexity => (
            "CyclomaticComplexity",
            "Function exceeds the cyclomatic complexity limit",
        ),
        Metric::Cognitive => (
            "CognitiveComplexity",
            "Function exceeds the cognitive complexity limit",
        ),
        Metric::Depth => (
            "NestingDepth",
            "Function exceeds the control-flow nesting depth limit",
        ),
        Metric::Lines => (
            "FunctionLines",
            "Function exceeds the significant line count limit",
        ),
        Metric::Params => ("ParameterCount", "Function exceeds the parameter count limit"),
        Metric::BoolOps => (
            "BooleanOperators",
            "Expression exceeds the boolean operator chain limit",
        ),
        Metric::WidgetDepth => (
            "WidgetDepth",
            "Dart build method exceeds the nested widget depth limit",
        ),
    };
    Rule {
        id: rule_id(metric.name()),
        name,
        short_description: Message {
            text: description.to_owned(),
        },
        help_uri: HELP_URI,
        default_configuration: Configuration { level: "error" },
    }
}

fn result_for<'a>(
    item: &'a Violation,
    scope: Scope<'_>,
    cwd: &Path,
    repo_root: Option<&Path>,
) -> SarifResult<'a> {
    let rule_index = Metric::ALL
        .iter()
        .position(|metric| metric.name() == item.metric);
    let level = if scope.fails(item) {
        "error"
    } else {
        "warning"
    };
    SarifResult {
        rule_id: rule_id(&item.metric),
        rule_index,
        level,
        message: Message {
            text: violation_message(item),
        },
        locations: [Location {
            physical_location: PhysicalLocation {
                artifact_location: ArtifactLocation {
                    uri: artifact_uri(&item.file, cwd, repo_root),
                },
                region: Region {
                    start_line: item.line.max(1),
                },
            },
        }],
        properties: ResultProperties {
            function: &item.function,
            metric: &item.metric,
            value: item.value,
            limit: item.limit,
            baseline: item.baseline.as_ref(),
        },
    }
}

fn violation_message(item: &Violation) -> String {
    let base = format!(
        "{}: {} {} > {}",
        item.function, item.metric, item.value, item.limit
    );
    let Some(baseline) = &item.baseline else {
        return base;
    };
    let from = baseline
        .base_metrics
        .as_ref()
        .and_then(|metrics| metrics.get(&item.metric))
        .filter(|value| *value != item.value);
    match from {
        Some(value) => format!("{base} ({} from {value})", baseline.status.name()),
        None => format!("{base} ({})", baseline.status.name()),
    }
}

/// Formats `file` as an RFC 3986 URI reference for SARIF `artifactLocation.uri`.
///
/// Inside a Git repository, paths under `repo_root` emit repository-root-relative
/// URIs so GitHub Code Scanning places inline PR annotations on the right file
/// even when `pickcheck` runs from a subdirectory. Outside Git, paths under `cwd`
/// emit `cwd`-relative URIs. Paths outside that root emit `file://` URIs.
fn artifact_uri(file: &Path, cwd: &Path, repo_root: Option<&Path>) -> String {
    let full = normalize_lexical(&cwd.join(file));
    let base = repo_root.unwrap_or(cwd);
    if let Ok(rel) = full.strip_prefix(base) {
        return relative_uri(rel);
    }
    if full.is_absolute() {
        return absolute_uri(&full);
    }
    relative_uri(&full)
}

fn normalize_lexical(path: &Path) -> PathBuf {
    let mut parts: Vec<Component<'_>> = Vec::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => match parts.last() {
                Some(Component::Normal(_)) => {
                    parts.pop();
                }
                Some(Component::RootDir | Component::Prefix(_)) => {}
                _ => parts.push(component),
            },
            other => parts.push(other),
        }
    }
    parts.into_iter().collect()
}

fn relative_uri(path: &Path) -> String {
    let mut encoded = Vec::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => encoded.push(encode_os_segment(part)),
            Component::ParentDir => encoded.push("..".to_owned()),
            Component::CurDir | Component::RootDir | Component::Prefix(_) => {}
        }
    }
    encoded.join("/")
}

#[cfg_attr(not(windows), allow(dead_code))]
enum AbsoluteRoot<'a> {
    Posix,
    Drive(char),
    Unc { server: &'a [u8], share: &'a [u8] },
}

fn absolute_uri(path: &Path) -> String {
    #[cfg(windows)]
    {
        use std::path::Prefix;

        let mut root = AbsoluteRoot::Posix;
        let mut owned_root: Option<(Vec<u8>, Vec<u8>)> = None;
        let mut segments: Vec<Cow<'_, [u8]>> = Vec::new();
        for component in path.components() {
            match component {
                Component::Prefix(prefix) => match prefix.kind() {
                    Prefix::Disk(drive) | Prefix::VerbatimDisk(drive) => {
                        root = AbsoluteRoot::Drive(char::from(drive));
                    }
                    Prefix::UNC(server, share) | Prefix::VerbatimUNC(server, share) => {
                        owned_root = Some((
                            os_bytes(server).into_owned(),
                            os_bytes(share).into_owned(),
                        ));
                    }
                    Prefix::Verbatim(name) | Prefix::DeviceNS(name) => {
                        segments.push(os_bytes(name));
                    }
                },
                Component::Normal(part) => segments.push(os_bytes(part)),
                Component::RootDir | Component::CurDir | Component::ParentDir => {}
            }
        }
        if let Some((server, share)) = &owned_root {
            root = AbsoluteRoot::Unc { server, share };
        }
        format_absolute_uri(root, &segments)
    }
    #[cfg(not(windows))]
    {
        let segments: Vec<Cow<'_, [u8]>> = path
            .components()
            .filter_map(|component| match component {
                Component::Normal(part) => Some(os_bytes(part)),
                _ => None,
            })
            .collect();
        format_absolute_uri(AbsoluteRoot::Posix, &segments)
    }
}

fn format_absolute_uri(root: AbsoluteRoot<'_>, segments: &[Cow<'_, [u8]>]) -> String {
    let encoded: Vec<String> = segments
        .iter()
        .map(|part| encode_segment_bytes(part))
        .collect();
    let tail = encoded.join("/");
    match root {
        AbsoluteRoot::Posix => format!("file:///{tail}"),
        AbsoluteRoot::Drive(drive) => format!("file:///{drive}:/{tail}"),
        AbsoluteRoot::Unc { server, share } => {
            let server = encode_segment_bytes(server);
            let share = encode_segment_bytes(share);
            if tail.is_empty() {
                format!("file://{server}/{share}")
            } else {
                format!("file://{server}/{share}/{tail}")
            }
        }
    }
}

fn os_bytes(part: &OsStr) -> Cow<'_, [u8]> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        Cow::Borrowed(part.as_bytes())
    }
    #[cfg(not(unix))]
    {
        match part.to_string_lossy() {
            Cow::Borrowed(text) => Cow::Borrowed(text.as_bytes()),
            Cow::Owned(text) => Cow::Owned(text.into_bytes()),
        }
    }
}

fn encode_os_segment(part: &OsStr) -> String {
    encode_segment_bytes(&os_bytes(part))
}

/// Percent-encodes one URI path segment per RFC 3986, keeping unreserved
/// characters (`ALPHA / DIGIT / "-" / "." / "_" / "~"`) untouched.
fn encode_segment_bytes(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len());
    for &byte in bytes {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(byte));
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use pickforge_talanton_core::{Baseline, Limits, MetricValues, ScanResult, Status, Unverified, Violation};
    use serde_json::Value;

    use super::*;

    fn sample_limits() -> Limits {
        Limits {
            complexity: None,
            cognitive: Some(15),
            depth: Some(4),
            lines: Some(100),
            params: Some(6),
            bool_ops: Some(3),
            widget_depth: None,
        }
    }

    fn sample_metrics() -> MetricValues {
        MetricValues {
            complexity: 12,
            cognitive: 16,
            depth: 3,
            lines: 140,
            params: 2,
            bool_ops: 1,
            widget_depth: 0,
        }
    }

    #[test]
    fn sarif_encodes_relative_paths_including_subdirectory_and_colons() {
        let repo = Path::new("repo");
        let sub = Path::new("repo/sub");
        assert_eq!(
            artifact_uri(Path::new("src/auth.ts"), repo, Some(repo)),
            "src/auth.ts"
        );
        assert_eq!(
            artifact_uri(Path::new("./a.js"), sub, Some(repo)),
            "sub/a.js"
        );
        assert_eq!(
            artifact_uri(Path::new("../other/b.js"), sub, Some(repo)),
            "other/b.js"
        );
        assert_eq!(
            artifact_uri(Path::new("src/my file#1?v=2%00.ts"), repo, Some(repo)),
            "src/my%20file%231%3Fv%3D2%2500.ts"
        );
        assert_eq!(
            artifact_uri(Path::new("src/café.ts"), repo, Some(repo)),
            "src/caf%C3%A9.ts"
        );
        #[cfg(not(windows))]
        {
            assert_eq!(
                artifact_uri(Path::new("a:b.js"), repo, Some(repo)),
                "a%3Ab.js"
            );
            assert_eq!(
                artifact_uri(Path::new("C:/a.js"), repo, Some(repo)),
                "C%3A/a.js"
            );
        }
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStrExt;

            assert_eq!(
                artifact_uri(Path::new(OsStr::from_bytes(b"raw\xFE.js")), repo, Some(repo)),
                "raw%FE.js"
            );
            assert_eq!(
                artifact_uri(Path::new(OsStr::from_bytes(b"raw\xFF.js")), repo, Some(repo)),
                "raw%FF.js"
            );
            assert_eq!(
                artifact_uri(
                    Path::new(OsStr::from_bytes(b"/tmp/raw\xFF.js")),
                    Path::new("/repo"),
                    Some(Path::new("/repo"))
                ),
                "file:///tmp/raw%FF.js"
            );
        }
    }

    #[test]
    fn sarif_encodes_absolute_posix_drive_and_unc_file_uris() {
        #[cfg(not(windows))]
        assert_eq!(
            artifact_uri(
                Path::new("/tmp/my file.js"),
                Path::new("/repo"),
                Some(Path::new("/repo"))
            ),
            "file:///tmp/my%20file.js"
        );
        #[cfg(windows)]
        {
            assert_eq!(
                absolute_uri(Path::new(r"\\?\UNC\server\share\a.js")),
                "file://server/share/a.js"
            );
            assert_eq!(
                absolute_uri(Path::new(r"\\server\share\my file.js")),
                "file://server/share/my%20file.js"
            );
            assert_eq!(
                absolute_uri(Path::new(r"\\?\C:\repo\a.js")),
                "file:///C:/repo/a.js"
            );
            assert_eq!(
                absolute_uri(Path::new(r"C:\repo\my file.js")),
                "file:///C:/repo/my%20file.js"
            );
        }
        assert_eq!(
            format_absolute_uri(
                AbsoluteRoot::Posix,
                &[
                    Cow::Borrowed(b"tmp".as_slice()),
                    Cow::Borrowed(b"my file.js".as_slice())
                ]
            ),
            "file:///tmp/my%20file.js"
        );
        assert_eq!(
            format_absolute_uri(
                AbsoluteRoot::Drive('C'),
                &[
                    Cow::Borrowed(b"repo".as_slice()),
                    Cow::Borrowed(b"my file.js".as_slice())
                ]
            ),
            "file:///C:/repo/my%20file.js"
        );
        assert_eq!(
            format_absolute_uri(
                AbsoluteRoot::Unc {
                    server: b"server",
                    share: b"share",
                },
                &[Cow::Borrowed(b"a.js".as_slice())]
            ),
            "file://server/share/a.js"
        );
        assert_eq!(
            format_absolute_uri(
                AbsoluteRoot::Unc {
                    server: b"server",
                    share: b"my share",
                },
                &[]
            ),
            "file://server/my%20share"
        );
        assert_eq!(
            artifact_uri(Path::new("sub/a.js"), Path::new("rel"), None),
            "sub/a.js"
        );
        assert_eq!(
            artifact_uri(Path::new("../out.js"), Path::new("rel"), None),
            "out.js"
        );
    }

    #[test]
    fn sarif_maps_failing_violations_to_error_and_warn_to_warning() {
        let result = sample_baseline_scan();
        let fail_on = [Status::New, Status::Worsened, Status::Unmatched];
        let scope = Scope::Base {
            base: "origin/main",
            fail_on: Some(&fail_on),
        };
        let repo = Path::new("/repo");
        let rendered = render(&result, scope, Some("abcdef1234567890"), repo, Some(repo)).unwrap();
        let json: Value = serde_json::from_str(&rendered).unwrap();
        let run = &json["runs"][0];

        assert_eq!(json["$schema"], SCHEMA);
        assert_eq!(json["version"], "2.1.0");
        assert_eq!(run["tool"]["driver"]["name"], "Pickforge Talanton");
        assert_eq!(run["tool"]["driver"]["rules"].as_array().unwrap().len(), 7);
        assert_eq!(run["invocations"][0]["executionSuccessful"], true);
        assert_eq!(
            run["properties"]["base"],
            serde_json::json!({"ref": "origin/main", "commit": "abcdef1234567890"})
        );
        assert_eq!(
            run["properties"]["fail_on"],
            serde_json::json!(["new", "worsened", "unmatched"])
        );
        assert_baseline_results(run["results"].as_array().unwrap());
    }

    fn sample_baseline_scan() -> ScanResult {
        ScanResult {
            checked: 2,
            violations: vec![
                Violation {
                    file: PathBuf::from("src/auth.ts"),
                    line: 42,
                    function: "authenticate".to_owned(),
                    metric: "cognitive".to_owned(),
                    value: 18,
                    limit: 15,
                    baseline: Some(Baseline {
                        status: Status::Worsened,
                        base_metrics: Some(sample_metrics()),
                        limits: sample_limits(),
                    }),
                },
                Violation {
                    file: PathBuf::from("src/auth.ts"),
                    line: 42,
                    function: "authenticate".to_owned(),
                    metric: "lines".to_owned(),
                    value: 140,
                    limit: 100,
                    baseline: Some(Baseline {
                        status: Status::Unchanged,
                        base_metrics: Some(sample_metrics()),
                        limits: sample_limits(),
                    }),
                },
            ],
            unverified: vec![Unverified {
                file: PathBuf::from("src/Foo.kt"),
                reason: "no grammar for .kt".to_owned(),
            }],
            notes: vec!["note example".to_owned()],
            functions: Vec::new(),
        }
    }

    fn assert_baseline_results(results: &[Value]) {
        assert_eq!(results.len(), 2);
        assert_eq!(results[0]["ruleId"], "talanton/cognitive");
        assert_eq!(results[0]["ruleIndex"], 1);
        assert_eq!(results[0]["level"], "error");
        assert_eq!(
            results[0]["message"]["text"],
            "authenticate: cognitive 18 > 15 (worsened from 16)"
        );
        assert_eq!(
            results[0]["locations"][0]["physicalLocation"],
            serde_json::json!({
                "artifactLocation": {"uri": "src/auth.ts"},
                "region": {"startLine": 42}
            })
        );
        assert_eq!(results[0]["properties"]["status"], "worsened");
        assert_eq!(results[1]["ruleId"], "talanton/lines");
        assert_eq!(results[1]["level"], "warning");
        assert_eq!(
            results[1]["message"]["text"],
            "authenticate: lines 140 > 100 (unchanged)"
        );
        assert_eq!(results[1]["properties"]["status"], "unchanged");
    }

    #[test]
    fn sarif_without_baseline_omits_baseline_properties() {
        let result = ScanResult {
            checked: 1,
            violations: vec![Violation {
                file: PathBuf::from("src/app.rs"),
                line: 10,
                function: "work".to_owned(),
                metric: "params".to_owned(),
                value: 8,
                limit: 6,
                baseline: None,
            }],
            unverified: Vec::new(),
            notes: Vec::new(),
            functions: Vec::new(),
        };
        let repo = Path::new("/repo");
        let rendered = render(&result, Scope::Paths, None, repo, Some(repo)).unwrap();
        let json: Value = serde_json::from_str(&rendered).unwrap();
        let run = &json["runs"][0];
        assert!(run["properties"].get("base").is_none());
        assert!(run["properties"].get("fail_on").is_none());
        assert_eq!(run["results"][0]["level"], "error");
        assert_eq!(run["results"][0]["message"]["text"], "work: params 8 > 6");
        assert!(run["results"][0]["properties"].get("status").is_none());
    }
}
