#![deny(clippy::cognitive_complexity, clippy::too_many_lines)]

pub mod baseline;
pub mod budget;
mod cognitive;
pub mod config;
pub mod diff;
pub mod explain;
pub mod language;
mod languages;
mod metric;
pub mod scan;

pub use baseline::{MetricValues, Pairing, Status, pair_units};
pub use budget::{BudgetOptions, BudgetReport, BudgetSize, BudgetStatus, measure_budget};
pub use cognitive::Increment;
pub use config::{
    CommitConfigs, Config, ConfigResolution, HookConfig, LEGACY_REPO_CONFIG, Limits, REPO_CONFIG,
    TestBudget, is_repo_config_name, load_config, load_config_at, repo_config_in_dir,
};
pub use diff::{
    BaseBlob, BaseReads, ChangedFiles, DiffStatus, LineRange, Pathspec, Repository, base_blob,
    changed_files, changed_files_since, diff_spans, diff_status, is_plainly_tracked,
    merge_base_with_head, parse_diff_hunks, physical, plainly_tracked_files, repository,
    repository_root, unmerged_files, untracked_files,
};
pub use explain::{LeftOutLines, SourceTrace, UnitTrace, trace_source};
pub use language::{
    FunctionMetrics, Language, LeftOut, MAX_SYNTAX_DEPTH, ParsedSource, Unmeasured,
    coverage_unknowns, grammar_inventory, on_measurement_stack, parse_source,
};
pub use metric::Metric;
pub use scan::{
    Baseline, CONFIG_CHANGED_NOTE, FileLimits, ScanOptions, ScanResult, Unverified, Violation,
    changed_config_name, config_changed, resolve_path, scan, serialize_slash_path, slash_path_lossy,
};
