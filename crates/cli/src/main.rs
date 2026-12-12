#![deny(clippy::cognitive_complexity, clippy::too_many_lines)]

mod budget;
mod explain;
mod hooks;
mod report;
mod sarif;
mod session;
mod style;
mod update;

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::ExitCode,
};

use anyhow::{Context, Result};
use clap::{Parser, Subcommand, ValueEnum};
use pickcheck_core::{
    LEGACY_REPO_CONFIG, REPO_CONFIG, ScanOptions, Status, Violation, changed_files,
    changed_files_since, coverage_unknowns, grammar_inventory, load_config, on_measurement_stack,
    physical, repository_root, scan,
};
use serde::Serialize;

#[derive(Parser)]
#[command(name = "pickcheck", version)]
struct Cli {
    /// Color output for text reports. Hooks, JSON, and SARIF stay plain.
    #[arg(long, value_enum, default_value = "auto", global = true)]
    color: style::ColorChoice,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    Check {
        #[arg(long)]
        changed: bool,
        #[arg(long, value_name = "REF")]
        base: Option<String>,
        #[arg(long, value_name = "STATUSES", requires = "base")]
        fail_on: Option<String>,
        #[arg(long, conflicts_with = "summary")]
        verbose: bool,
        #[arg(long, conflicts_with = "verbose")]
        summary: bool,
        #[arg(long, value_enum, default_value = "text")]
        format: CheckFormat,
        #[arg(long)]
        config: Option<PathBuf>,
        paths: Vec<PathBuf>,
    },
    /// Show where each unit's cognitive score comes from.
    Explain {
        /// `<file>` or `<file>:<line>`.
        #[arg(value_name = "FILE[:LINE]")]
        target: String,
        #[arg(long, value_name = "NAME")]
        function: Option<String>,
        #[arg(long, value_enum, default_value = "text")]
        format: Format,
        #[arg(long)]
        config: Option<PathBuf>,
    },
    /// Measure test lines against source lines.
    Tests {
        #[arg(long, value_name = "REF")]
        base: Option<String>,
        #[arg(long, value_name = "STATUSES", requires = "base")]
        fail_on: Option<String>,
        #[arg(long, value_enum, default_value = "text")]
        format: Format,
        #[arg(long)]
        config: Option<PathBuf>,
        path: Option<PathBuf>,
    },
    Hook {
        #[command(subcommand)]
        harness: Harness,
    },
    Init,
    Doctor {
        #[arg(long)]
        coverage: bool,
    },
    /// Install the latest release. PickCheck never updates without this command.
    Update {
        /// Only report whether a newer release exists.
        #[arg(long)]
        check: bool,
    },
}

impl Command {
    /// Whether the daily look for a newer release runs after this command,
    /// and whether its notice may go to stderr. Hooks stay offline, JSON
    /// output gets no extra line, and `doctor` only reports the saved state.
    fn update_notice(&self) -> Option<bool> {
        match self {
            Command::Check { format, .. } => Some(*format == CheckFormat::Text),
            Command::Explain { format, .. } | Command::Tests { format, .. } => {
                Some(*format == Format::Text)
            }
            Command::Init => Some(true),
            Command::Hook { .. } | Command::Doctor { .. } | Command::Update { .. } => None,
        }
    }
}

/// What `check` measured: explicit paths, the diff against `HEAD`, or the
/// diff against the merge base with `--base`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Scope<'a> {
    Paths,
    Changed,
    /// `fail_on` is `None` when `--fail-on` is not given, which fails all
    /// statuses.
    Base {
        base: &'a str,
        fail_on: Option<&'a [Status]>,
    },
}

impl Scope<'_> {
    pub(crate) fn is_diff(self) -> bool {
        self != Scope::Paths
    }

    /// The flag that selected a diff scope, for error messages.
    pub(crate) fn flag(self) -> Option<&'static str> {
        match self {
            Scope::Paths => None,
            Scope::Changed => Some("--changed"),
            Scope::Base { .. } => Some("--base"),
        }
    }

    /// Whether a violation counts toward exit 1, as opposed to `WARN`.
    pub(crate) fn fails(self, violation: &Violation) -> bool {
        match (self, &violation.baseline) {
            (
                Scope::Base {
                    fail_on: Some(statuses),
                    ..
                },
                Some(baseline),
            ) => statuses.contains(&baseline.status),
            _ => true,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
pub(crate) enum Format {
    Text,
    Json,
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
pub(crate) enum CheckFormat {
    Text,
    Json,
    Sarif,
}

impl CheckFormat {
    fn name(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Json => "json",
            Self::Sarif => "sarif",
        }
    }
}

#[derive(Subcommand)]
enum Harness {
    Claude,
    Codex,
    Cursor,
    Grok,
}

impl Command {
    /// True when the command produces machine-readable output (hooks, JSON, or
    /// SARIF) and must emit zero ANSI escapes on both stdout and stderr.
    fn uses_structured_output(&self) -> bool {
        matches!(
            self,
            Self::Hook { .. }
                | Self::Check {
                    format: CheckFormat::Json | CheckFormat::Sarif,
                    ..
                }
                | Self::Explain {
                    format: Format::Json,
                    ..
                }
                | Self::Tests {
                    format: Format::Json,
                    ..
                }
        )
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let structured = cli.command.uses_structured_output();
    let stderr_palette = if structured {
        style::Palette::PLAIN
    } else {
        style::Palette::stderr(cli.color)
    };
    let notice = cli.command.update_notice();
    let outcome = on_measurement_stack(|| run(cli, structured))
        .context("cannot start the measurement thread")
        .and_then(|outcome| outcome);
    match outcome {
        Ok(code) => {
            if let Some(show) = notice {
                update::after_command(show);
            }
            ExitCode::from(code)
        }
        Err(error) => {
            eprintln!("{} {error:#}", stderr_palette.ember("error:"));
            ExitCode::from(2)
        }
    }
}

struct CheckRequest<'a> {
    scope: Scope<'a>,
    verbose: bool,
    summary: bool,
    format: CheckFormat,
    config: Option<&'a Path>,
    paths: &'a [PathBuf],
    stdout_palette: style::Palette,
    stderr_palette: style::Palette,
}

fn run(cli: Cli, structured: bool) -> Result<u8> {
    let (stdout_palette, stderr_palette) = if structured {
        (style::Palette::PLAIN, style::Palette::PLAIN)
    } else {
        (
            style::Palette::stdout(cli.color),
            style::Palette::stderr(cli.color),
        )
    };
    match cli.command {
        Command::Check {
            changed,
            base,
            fail_on,
            verbose,
            summary,
            format,
            config,
            paths,
        } => {
            let fail_on = fail_on.as_deref().map(parse_fail_on).transpose()?;
            let scope = match (changed, base.as_deref()) {
                (_, Some(base)) => Scope::Base {
                    base,
                    fail_on: fail_on.as_deref(),
                },
                (true, None) => Scope::Changed,
                (false, None) => Scope::Paths,
            };
            run_check(&CheckRequest {
                scope,
                verbose,
                summary,
                format,
                config: config.as_deref(),
                paths: &paths,
                stdout_palette,
                stderr_palette,
            })
        }
        Command::Explain {
            target,
            function,
            format,
            config,
        } => explain::run(
            &target,
            function.as_deref(),
            format,
            config.as_deref(),
            stdout_palette,
            stderr_palette,
        ),
        Command::Tests {
            base,
            fail_on,
            format,
            config,
            path,
        } => budget::run(
            path.as_deref(),
            base.as_deref(),
            fail_on.as_deref(),
            format,
            config.as_deref(),
            stdout_palette,
        ),
        Command::Hook { harness } => hooks::run(match harness {
            Harness::Claude => hooks::Harness::Claude,
            Harness::Codex => hooks::Harness::Codex,
            Harness::Cursor => hooks::Harness::Cursor,
            Harness::Grok => hooks::Harness::Grok,
        }),
        Command::Init => init(),
        Command::Doctor { coverage } => doctor(coverage, stdout_palette),
        Command::Update { check } => update::command(check),
    }
}

fn run_check(request: &CheckRequest<'_>) -> Result<u8> {
    let cwd = env::current_dir().context("cannot determine current directory")?;
    validate_output_options(
        request.scope.flag(),
        request.verbose,
        request.summary,
        request.format,
        request.paths,
        &cwd,
    )?;
    let changes = match request.scope {
        Scope::Paths => None,
        Scope::Changed => Some(changed_files(&cwd)?),
        Scope::Base { base, .. } => Some(changed_files_since(&cwd, base)?),
    };
    if let Some(flag) = request.scope.flag()
        && changes.as_ref().is_some_and(|item| item.fallback)
    {
        anyhow::bail!(
            "{flag} requires a Git repository with HEAD; run from a repository or omit {flag}"
        );
    }
    let result = scan(&ScanOptions {
        cwd: &cwd,
        paths: request.paths,
        explicit_config: request.config,
        changed: changes.as_ref(),
        commit_configs: None,
    })?;
    let commit = changes.as_ref().and_then(|item| item.base.as_deref());
    match request.format {
        CheckFormat::Text => {
            for note in &result.notes {
                eprintln!("{}", request.stderr_palette.muted(&format!("note: {note}")));
            }
            let output = if request.summary || (request.scope.is_diff() && !request.verbose) {
                report::summary_styled(&result, request.scope, request.stdout_palette)
            } else {
                report::detailed(&result, request.scope, request.stdout_palette)
            };
            print!("{output}");
        }
        CheckFormat::Json => print_json(&result, request.scope, commit)?,
        CheckFormat::Sarif => {
            let physical_cwd = physical(&cwd);
            let repo_root = match &changes {
                Some(changed) if !changed.fallback => Some(changed.repo_root.clone()),
                _ => repository_root(&physical_cwd)?,
            };
            println!(
                "{}",
                sarif::render(
                    &result,
                    request.scope,
                    commit,
                    &physical_cwd,
                    repo_root.as_deref()
                )?
            );
        }
    }
    Ok(u8::from(
        result
            .violations
            .iter()
            .any(|item| request.scope.fails(item)),
    ))
}

fn parse_fail_on(value: &str) -> Result<Vec<Status>> {
    let mut statuses = Vec::new();
    for name in value.split(',').map(str::trim) {
        let status = Status::parse(name).with_context(|| {
            format!(
                "unknown --fail-on status '{name}'; use new, worsened, unmatched, improved, or unchanged"
            )
        })?;
        if !statuses.contains(&status) {
            statuses.push(status);
        }
    }
    Ok(statuses)
}

fn validate_output_options(
    diff_flag: Option<&str>,
    verbose: bool,
    summary: bool,
    format: CheckFormat,
    paths: &[PathBuf],
    cwd: &Path,
) -> Result<()> {
    if format != CheckFormat::Text && (verbose || summary) {
        anyhow::bail!(
            "--verbose and --summary cannot be used with --format {}",
            format.name()
        );
    }
    let Some(flag) = diff_flag.filter(|_| verbose) else {
        return Ok(());
    };
    if paths.is_empty() {
        anyhow::bail!("{flag} --verbose requires at least one explicit file");
    }
    if paths.iter().any(|path| cwd.join(path).is_dir()) {
        anyhow::bail!("{flag} --verbose accepts files, not directories");
    }
    Ok(())
}

#[derive(Serialize)]
struct JsonReport<'a> {
    version: &'static str,
    checked: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    base: Option<JsonBase<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    fail_on: Option<&'a [Status]>,
    violations: &'a [pickcheck_core::Violation],
    unverified: &'a [pickcheck_core::Unverified],
    notes: &'a [String],
}

#[derive(Serialize)]
struct JsonBase<'a> {
    #[serde(rename = "ref")]
    reference: &'a str,
    commit: &'a str,
}

fn print_json(
    result: &pickcheck_core::ScanResult,
    scope: Scope<'_>,
    commit: Option<&str>,
) -> Result<()> {
    let (base, fail_on) = match (scope, commit) {
        (Scope::Base { base, fail_on }, Some(commit)) => (
            Some(JsonBase {
                reference: base,
                commit,
            }),
            Some(fail_on.unwrap_or(&Status::ALL)),
        ),
        _ => (None, None),
    };
    let report = JsonReport {
        version: env!("CARGO_PKG_VERSION"),
        checked: result.checked,
        base,
        fail_on,
        violations: &result.violations,
        unverified: &result.unverified,
        notes: &result.notes,
    };
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}

fn init() -> Result<u8> {
    let cwd = env::current_dir()?;
    let path = cwd.join(REPO_CONFIG);
    if path.exists() {
        anyhow::bail!("{} already exists", path.display());
    }
    let legacy = cwd.join(LEGACY_REPO_CONFIG);
    let config = load_config(&cwd, None)?.config;
    fs::write(
        &path,
        format!("{}\n", serde_json::to_string_pretty(&config)?),
    )
    .with_context(|| format!("cannot write {}", path.display()))?;
    if legacy.exists() {
        eprintln!(
            "note: {} was left untouched; remove it once you switch to {}",
            legacy.display(),
            REPO_CONFIG
        );
    }
    println!("wrote {}", path.display());
    Ok(0)
}

fn doctor(coverage: bool, palette: style::Palette) -> Result<u8> {
    let cwd = env::current_dir()?;
    let resolved = load_config(&cwd, None)?;
    println!(
        "{}",
        palette.marble(&format!("pickcheck {}", env!("CARGO_PKG_VERSION")))
    );
    println!("{}", palette.muted("config chain:"));
    for path in resolved.chain {
        println!("  {}", path.display());
    }
    println!(
        "{} {}",
        palette.muted("effective config:"),
        serde_json::to_string(&resolved.config)?
    );
    println!(
        "{} {}",
        palette.muted("state directory:"),
        hooks::state_dir()?.display()
    );
    println!("{} {}", palette.muted("update:"), update::doctor_line());
    for grammar in grammar_inventory() {
        println!(
            "{}: {} {}",
            grammar.language, grammar.grammar, grammar.version
        );
    }
    if coverage {
        println!("{}", palette.muted("coverage candidates:"));
        for (language, kinds) in coverage_unknowns() {
            println!(
                "  {language}: {}",
                if kinds.is_empty() {
                    "none".to_owned()
                } else {
                    kinds.join(", ")
                }
            );
        }
    }
    Ok(0)
}
