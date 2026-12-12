use std::{env, path::Path};

use anyhow::{Context, Result};
use pickforge_talanton_core::{BudgetOptions, BudgetReport, BudgetSize, BudgetStatus, measure_budget};
use serde::Serialize;

use crate::{Format, style::Palette};

pub(crate) fn run(
    path: Option<&Path>,
    base: Option<&str>,
    fail_on: Option<&str>,
    format: Format,
    config: Option<&Path>,
    palette: Palette,
) -> Result<u8> {
    let fail_on = match fail_on {
        Some(value) => parse_fail_on(value)?,
        None => BudgetStatus::COMPARED.to_vec(),
    };
    let cwd = env::current_dir().context("cannot determine current directory")?;
    let report = measure_budget(&BudgetOptions {
        cwd: &cwd,
        path,
        explicit_config: config,
        base,
    })?;
    let fails = report.status == BudgetStatus::Over || fail_on.contains(&report.status);
    match format {
        Format::Text => print!("{}", text(&report, fails, palette)),
        Format::Json => println!("{}", serde_json::to_string_pretty(&json(&report))?),
    }
    Ok(u8::from(fails))
}

fn parse_fail_on(value: &str) -> Result<Vec<BudgetStatus>> {
    let mut statuses = Vec::new();
    for name in value.split(',').map(str::trim) {
        let status = BudgetStatus::parse(name).with_context(|| {
            format!("unknown --fail-on status '{name}'; use new, worsened, improved, or unchanged")
        })?;
        if !statuses.contains(&status) {
            statuses.push(status);
        }
    }
    Ok(statuses)
}

fn text(report: &BudgetReport, fails: bool, palette: Palette) -> String {
    let label = match (report.status, fails) {
        (_, true) => "FAIL",
        (BudgetStatus::Ok, false) => "PASS",
        (_, false) => "WARN",
    };
    let current = &report.current;
    let ceiling = match report.max_ratio {
        Some(max) if current.above(max) => format!(" > {max:.3}"),
        Some(max) => format!(" <= {max:.3}"),
        None => ", no max_ratio".to_owned(),
    };
    let base = report.base.as_ref().map(|(_, size)| size);
    let status = match (base, report.status) {
        (_, BudgetStatus::Ok | BudgetStatus::Over) | (None, _) => String::new(),
        (Some(base), status) if base.ratio() == current.ratio() => format!("  {}", status.name()),
        (Some(base), status) => format!("  {} from {}", status.name(), ratio(base)),
    };
    let mut lines = vec![
        format!(
            "{} tests {}  ratio {}{ceiling}{status}",
            palette.label(label),
            report.scope.display(),
            ratio(current)
        ),
        format!(
            "source {} lines, {} files{}",
            current.source_lines,
            current.source_files,
            delta(base.map(|base| (base.source_lines, current.source_lines)))
        ),
        format!(
            "tests {} lines, {} files{}",
            current.test_lines,
            current.test_files,
            delta(base.map(|base| (base.test_lines, current.test_lines)))
        ),
    ];
    if let Some(base) = base {
        lines.push(palette.muted(&format!(
            "base source {} lines, tests {} lines, ratio {}",
            base.source_lines,
            base.test_lines,
            ratio(base)
        )));
    }
    lines.iter().map(|line| format!("{line}\n")).collect()
}

fn ratio(size: &BudgetSize) -> String {
    size.ratio()
        .map_or_else(|| "n/a".to_owned(), |ratio| format!("{ratio:.3}"))
}

fn delta(lines: Option<(u64, u64)>) -> String {
    match lines {
        Some((base, current)) if current >= base => format!("  +{} lines", current - base),
        Some((base, current)) => format!("  -{} lines", base - current),
        None => String::new(),
    }
}

#[derive(Serialize)]
struct JsonBudget<'a> {
    version: &'static str,
    #[serde(serialize_with = "pickforge_talanton_core::serialize_slash_path")]
    scope: &'a Path,
    source_lines: u64,
    test_lines: u64,
    source_files: usize,
    test_files: usize,
    ratio: Option<f64>,
    max_ratio: Option<f64>,
    status: BudgetStatus,
    base: Option<JsonBudgetBase>,
}

#[derive(Serialize)]
struct JsonBudgetBase {
    source_lines: u64,
    test_lines: u64,
    ratio: Option<f64>,
}

fn json(report: &BudgetReport) -> JsonBudget<'_> {
    let current = &report.current;
    JsonBudget {
        version: env!("CARGO_PKG_VERSION"),
        scope: &report.scope,
        source_lines: current.source_lines,
        test_lines: current.test_lines,
        source_files: current.source_files,
        test_files: current.test_files,
        ratio: current.ratio(),
        max_ratio: report.max_ratio,
        status: report.status,
        base: report.base.as_ref().map(|(_, base)| JsonBudgetBase {
            source_lines: base.source_lines,
            test_lines: base.test_lines,
            ratio: base.ratio(),
        }),
    }
}
