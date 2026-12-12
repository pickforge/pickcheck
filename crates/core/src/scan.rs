use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet},
    ffi::OsStr,
    fs,
    io::ErrorKind,
    path::{Component, Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread,
};

use anyhow::{Context, Result};
use globset::GlobSet;
use ignore::{Match, gitignore::Gitignore};
use serde::{Serialize, Serializer};

use crate::{
    BaseBlob, ChangedFiles, CommitConfigs, Config, FunctionMetrics, Language, Limits, LineRange,
    Metric, ParsedSource,
    baseline::{self, MetricValues, Pairing, Status, UnitChange},
    config::{ConfigCache, ResolvedConfig},
    diff::{physical, repository_root},
    language::MEASUREMENT_STACK,
    load_config, parse_source,
};

/// The scan note of a diff that changes a `.pickcheck.json`, when the
/// configs come from the working tree.
pub const CONFIG_CHANGED_NOTE: &str = ".pickcheck.json changed in this diff";

const UNVERIFIED_SOURCE_EXTENSIONS: &[&str] = &[
    "rb", "php", "scala", "lua", "zig", "m", "mm", "ex", "exs", "hs", "clj", "pl", "r",
];

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct Violation {
    #[serde(serialize_with = "serialize_slash_path")]
    pub file: PathBuf,
    pub line: usize,
    pub function: String,
    pub metric: String,
    pub value: usize,
    pub limit: usize,
    /// Present only with `--base`.
    #[serde(flatten)]
    pub baseline: Option<Baseline>,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct Baseline {
    pub status: Status,
    /// `None` for `new` and `unmatched`.
    pub base_metrics: Option<MetricValues>,
    /// Effective limits for this function, `None` where a check is off or
    /// does not apply.
    pub limits: Limits,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct Unverified {
    #[serde(serialize_with = "serialize_slash_path")]
    pub file: PathBuf,
    pub reason: String,
}

/// Formats `path` with `/` separators for machine-readable output.
///
/// On Windows, `\` becomes `/`. On Unix, `\` is a valid filename byte and is
/// left untouched.
pub fn slash_path_lossy(path: &Path) -> String {
    normalize_separators(&path.to_string_lossy(), std::path::MAIN_SEPARATOR).into_owned()
}

/// Serializes a path as a JSON string with `/` separators on every OS.
pub fn serialize_slash_path<P, S>(path: P, serializer: S) -> std::result::Result<S::Ok, S::Error>
where
    P: AsRef<Path>,
    S: Serializer,
{
    let text = path
        .as_ref()
        .to_str()
        .ok_or_else(|| serde::ser::Error::custom("path contains invalid UTF-8 characters"))?;
    let normalized = normalize_separators(text, std::path::MAIN_SEPARATOR);
    serializer.serialize_str(&normalized)
}

fn normalize_separators(text: &str, separator: char) -> Cow<'_, str> {
    if separator != '/' && text.contains(separator) {
        Cow::Owned(text.replace(separator, "/"))
    } else {
        Cow::Borrowed(text)
    }
}

#[derive(Clone, Debug, Default)]
pub struct ScanResult {
    pub checked: usize,
    pub violations: Vec<Violation>,
    pub unverified: Vec<Unverified>,
    pub notes: Vec<String>,
    pub functions: Vec<(PathBuf, FunctionMetrics)>,
}

pub struct ScanOptions<'a> {
    pub cwd: &'a Path,
    pub paths: &'a [PathBuf],
    pub explicit_config: Option<&'a Path>,
    pub changed: Option<&'a ChangedFiles>,
    /// Read the repository config of each file from this commit instead of
    /// the working tree.
    pub commit_configs: Option<&'a CommitConfigs>,
}

pub(crate) struct ScanFile {
    pub(crate) path: PathBuf,
    explicit: bool,
    known_file: bool,
}

/// One scanned source file and what decides its violations.
struct FileContext<'a> {
    display: &'a Path,
    language: Language,
    config: &'a Config,
    test_file: bool,
}

impl FileContext<'_> {
    fn test_exempt(&self, metric: Metric) -> bool {
        self.test_file
            && self
                .config
                .tests
                .exempt
                .iter()
                .any(|item| item == metric.name())
    }
}

/// Scans the files that `options` selects.
///
/// The depth guarantee of `parse_source` holds only inside
/// `on_measurement_stack`, so a caller on a small stack must run this there.
///
/// # Errors
///
/// Fails on a bad config, an unreadable path, or a Git failure.
pub fn scan(options: &ScanOptions<'_>) -> Result<ScanResult> {
    let cwd = physical(options.cwd);
    let options = &ScanOptions {
        cwd: &cwd,
        paths: options.paths,
        explicit_config: options.explicit_config,
        changed: options.changed,
        commit_configs: options.commit_configs,
    };
    let roots = scan_roots(options);
    let match_base = match_base(options, &roots)?;
    let mut configs = ConfigCache::new(options.explicit_config, options.commit_configs)?;
    let files = if let Some(changed) = options.changed.filter(|changed| !changed.fallback) {
        collect_changed_files(changed, &roots, !options.paths.is_empty())?
    } else {
        let base_config = configs.for_dir(options.cwd)?;
        collect_files(&roots, &match_base, &base_config.ignore, &[])?
    };
    let mut result = ScanResult::default();
    if let Some(configs) = options
        .commit_configs
        .filter(|configs| !configs.is_working_snapshot())
    {
        result.notes.push(format!(
            "{} changed in this diff; the config comes from {}",
            configs
                .changed_config_name()
                .or_else(|| options.changed.and_then(changed_config_name))
                .unwrap_or(crate::config::REPO_CONFIG),
            configs.commit()
        ));
    } else if let Some(name) = options.changed.and_then(changed_config_name) {
        result.notes.push(format!("{name} changed in this diff"));
    }
    let mut work = Vec::new();
    for file in files {
        prepare_file(&file, &match_base, options, &mut configs, &mut result, &mut work)?;
    }
    result.notes.extend(configs.dual_config_notes());
    let parts = if let Some(changed) = options.changed.filter(|changed| changed.base.is_some()) {
        scan_compared(&work, changed)?
    } else {
        run_parallel(&work, Some(MEASUREMENT_STACK), |item| {
            measure_file(item, options.changed)
        })?
    };
    for part in parts {
        result.checked += part.checked;
        result.violations.extend(part.violations);
        result.unverified.extend(part.unverified);
        result.notes.extend(part.notes);
        result.functions.extend(part.functions);
    }
    result
        .violations
        .sort_by(|a, b| (&a.file, a.line, &a.metric).cmp(&(&b.file, b.line, &b.metric)));
    result.unverified.sort_by(|a, b| a.file.cmp(&b.file));
    result
        .functions
        .sort_by(|a, b| (&a.0, a.1.line).cmp(&(&b.0, b.1.line)));
    Ok(result)
}

fn scan_roots(options: &ScanOptions<'_>) -> Vec<PathBuf> {
    if options.paths.is_empty() {
        vec![options.cwd.to_path_buf()]
    } else {
        options
            .paths
            .iter()
            .map(|path| resolve_path(options.cwd, path))
            .collect()
    }
}

fn match_base(options: &ScanOptions<'_>, roots: &[PathBuf]) -> Result<PathBuf> {
    if let Some(changed) = options.changed.filter(|changed| !changed.fallback) {
        return Ok(changed.repo_root.clone());
    }
    Ok(repository_root(options.cwd)?
        .or_else(|| nearest_project_root(options.cwd))
        .unwrap_or_else(|| common_scan_root(roots)))
}

fn common_scan_root(roots: &[PathBuf]) -> PathBuf {
    let mut components = scan_anchor(&roots[0]).components().collect::<Vec<_>>();
    for root in &roots[1..] {
        let other = scan_anchor(root).components().collect::<Vec<_>>();
        components.truncate(
            components
                .iter()
                .zip(other)
                .take_while(|(left, right)| left == &right)
                .count(),
        );
    }
    components.iter().collect()
}

fn scan_anchor(root: &Path) -> &Path {
    let parent = root.parent().unwrap_or(root);
    if root.is_file() {
        parent.parent().unwrap_or(parent)
    } else {
        parent
    }
}

pub(crate) fn nearest_project_root(start: &Path) -> Option<PathBuf> {
    start
        .ancestors()
        .find(|directory| crate::config::repo_config_in_dir(directory).is_some())
        .map(Path::to_path_buf)
}

/// Returns the repo config filename (`.talanton.json` preferred over
/// `.pickcheck.json`) if the diff adds, edits, deletes, or renames one.
pub fn changed_config_name(changed: &ChangedFiles) -> Option<&'static str> {
    if changed.fallback {
        return None;
    }
    let mut saw_legacy = false;
    for path in changed.touched.iter().chain(&changed.untracked) {
        let Some(name) = path.file_name() else {
            continue;
        };
        if name == crate::config::REPO_CONFIG {
            return Some(crate::config::REPO_CONFIG);
        }
        if name == crate::config::LEGACY_REPO_CONFIG {
            saw_legacy = true;
        }
    }
    saw_legacy.then_some(crate::config::LEGACY_REPO_CONFIG)
}

/// Whether the diff adds, edits, deletes, or renames a `.talanton.json` or `.pickcheck.json`.
pub fn config_changed(changed: &ChangedFiles) -> bool {
    changed_config_name(changed).is_some()
}

fn collect_changed_files(
    changed: &ChangedFiles,
    roots: &[PathBuf],
    intersect_paths: bool,
) -> Result<Vec<ScanFile>> {
    if intersect_paths {
        for root in roots {
            if !root.exists() {
                anyhow::bail!("unreadable path {}", root.display());
            }
        }
    }
    let selected = |path: &Path| {
        !intersect_paths
            || roots
                .iter()
                .any(|root| root.is_dir() && path.starts_with(root) || path == root)
    };
    let mut files = changed
        .spans
        .keys()
        .chain(&changed.untracked)
        .map(|path| changed.repo_root.join(path))
        .filter(|path| selected(path))
        .map(|path| ScanFile {
            path,
            explicit: false,
            known_file: false,
        })
        .collect::<Vec<_>>();
    files.sort_by(|left, right| left.path.cmp(&right.path));
    files.dedup_by(|left, right| left.path == right.path);
    Ok(files)
}

/// The files under `roots`, minus `ignore` matches. The walk does not enter
/// a directory listed in `prune`.
pub(crate) fn collect_files(
    roots: &[PathBuf],
    base: &Path,
    ignores: &GlobSet,
    prune: &[PathBuf],
) -> Result<Vec<ScanFile>> {
    let mut files = Vec::new();
    for root in roots {
        if root.is_file() {
            files.push(ScanFile {
                path: root.clone(),
                explicit: true,
                known_file: true,
            });
            continue;
        }
        if !root.exists() {
            anyhow::bail!("unreadable path {}", root.display());
        }
        let repo_root = git_root_for(root);
        let matchers = repo_root
            .as_deref()
            .map_or_else(Vec::new, |repo| ancestor_gitignores(repo, root));
        let mut walker = DirWalker {
            root,
            base,
            ignores,
            prune,
            matchers,
            files: &mut files,
        };
        walker.walk(root, repo_root.is_some(), 0)?;
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    files.dedup_by(|a, b| a.path == b.path);
    Ok(files)
}

struct DirWalker<'a> {
    root: &'a Path,
    base: &'a Path,
    ignores: &'a GlobSet,
    prune: &'a [PathBuf],
    matchers: Vec<Gitignore>,
    files: &'a mut Vec<ScanFile>,
}

impl DirWalker<'_> {
    fn walk(&mut self, dir: &Path, in_repo: bool, scope_start: usize) -> Result<()> {
        let (in_repo, scope_start) = if dir != self.root && dir.join(".git").exists() {
            (true, self.matchers.len())
        } else {
            (in_repo, scope_start)
        };
        let saved = self.matchers.len();
        if in_repo && let Some(matcher) = load_gitignore(dir) {
            self.matchers.push(matcher);
        }
        let subdirs = self.read_dir(dir, in_repo, scope_start)?;
        for path in subdirs {
            self.walk(&path, in_repo, scope_start)?;
        }
        self.matchers.truncate(saved);
        Ok(())
    }

    fn read_dir(&mut self, dir: &Path, in_repo: bool, scope_start: usize) -> Result<Vec<PathBuf>> {
        let mut subdirs = Vec::new();
        let entries =
            fs::read_dir(dir).with_context(|| format!("cannot walk {}", self.root.display()))?;
        for entry in entries {
            let entry = entry.with_context(|| format!("cannot walk {}", self.root.display()))?;
            let kind = entry
                .file_type()
                .with_context(|| format!("cannot walk {}", self.root.display()))?;
            let path = entry.path();
            if kind.is_dir() {
                if !self.skip_dir(&entry.file_name(), &path, in_repo, scope_start) {
                    subdirs.push(path);
                }
            } else if kind.is_file() && !self.skip_file(&path, in_repo, scope_start) {
                self.files.push(ScanFile {
                    path,
                    explicit: false,
                    known_file: true,
                });
            }
        }
        Ok(subdirs)
    }

    fn skip_dir(&self, name: &OsStr, path: &Path, in_repo: bool, scope_start: usize) -> bool {
        name == ".git"
            || self.prune.iter().any(|dir| dir == path)
            || (in_repo && gitignored(&self.matchers[scope_start..], path, true))
    }

    fn skip_file(&self, path: &Path, in_repo: bool, scope_start: usize) -> bool {
        (in_repo && gitignored(&self.matchers[scope_start..], path, false))
            || self.ignores.is_match(relative(self.base, path))
    }
}

fn git_root_for(dir: &Path) -> Option<PathBuf> {
    dir.ancestors()
        .find(|ancestor| ancestor.join(".git").exists())
        .map(Path::to_path_buf)
}

fn ancestor_gitignores(repo_root: &Path, root: &Path) -> Vec<Gitignore> {
    let mut ancestors = root
        .ancestors()
        .skip(1)
        .take_while(|dir| dir.starts_with(repo_root))
        .collect::<Vec<_>>();
    ancestors.reverse();
    ancestors.into_iter().filter_map(load_gitignore).collect()
}

fn load_gitignore(dir: &Path) -> Option<Gitignore> {
    let path = dir.join(".gitignore");
    if !path.is_file() {
        return None;
    }
    let (matcher, _) = Gitignore::new(&path);
    (!matcher.is_empty()).then_some(matcher)
}

fn gitignored(matchers: &[Gitignore], path: &Path, is_dir: bool) -> bool {
    for matcher in matchers.iter().rev() {
        match matcher.matched(path, is_dir) {
            Match::Ignore(_) => return true,
            Match::Whitelist(_) => return false,
            Match::None => {}
        }
    }
    false
}

struct PreparedFile {
    path: PathBuf,
    display: PathBuf,
    matched_path: PathBuf,
    language: Language,
    resolved: Arc<ResolvedConfig>,
}

fn prepare_file(
    file: &ScanFile,
    match_base: &Path,
    options: &ScanOptions<'_>,
    configs: &mut ConfigCache<'_>,
    result: &mut ScanResult,
    work: &mut Vec<PreparedFile>,
) -> Result<()> {
    let display = relative(options.cwd, &file.path);
    let matched_path = relative(match_base, &file.path);
    let resolved = configs.for_path(&file.path, file.known_file)?;
    if resolved.ignore.is_match(&matched_path) {
        return Ok(());
    }
    let Some(language) = Language::from_path(&file.path) else {
        if file.explicit || unverified_source_path(&file.path) {
            result.unverified.push(Unverified {
                file: display,
                reason: extension_reason(&file.path),
            });
        }
        return Ok(());
    };
    work.push(PreparedFile {
        path: file.path.clone(),
        display,
        matched_path,
        language,
        resolved,
    });
    Ok(())
}

struct PendingBase {
    source: String,
    parsed: ParsedSource,
    measured: Measured,
    test_file: bool,
    measure_untouched: bool,
    first: usize,
}

struct DraftFile {
    result: ScanResult,
    pending: Option<PendingBase>,
}

fn measure_file(file: &PreparedFile, changed: Option<&ChangedFiles>) -> Result<ScanResult> {
    Ok(measure_draft(file, changed, false)?.result)
}

fn measure_draft(
    file: &PreparedFile,
    changed: Option<&ChangedFiles>,
    compared: bool,
) -> Result<DraftFile> {
    let mut result = ScanResult::default();
    let source = match fs::read_to_string(&file.path) {
        Ok(source) => source,
        Err(error) => {
            result.unverified.push(Unverified {
                file: file.display.clone(),
                reason: read_reason(&error),
            });
            return Ok(DraftFile {
                result,
                pending: None,
            });
        }
    };
    let parsed = parse_source(file.language, &source)?;
    if let Some(reason) = parsed.reason() {
        result.unverified.push(Unverified {
            file: file.display.clone(),
            reason,
        });
    }
    let test_file = file.resolved.tests.is_match(&file.matched_path);
    let context = FileContext {
        display: &file.display,
        language: file.language,
        config: &file.resolved.config,
        test_file,
    };
    let spans = changed_spans(&file.matched_path, changed);
    let measure_untouched =
        compared && spans.is_some() && changed.is_some_and(|item| item.measure_untouched);
    let first = result.violations.len();
    let measured = measure_units(&context, &parsed, spans, measure_untouched, &mut result);
    let pending = (compared && !measured.units_of.is_empty()).then_some(PendingBase {
        source,
        parsed,
        measured,
        test_file,
        measure_untouched,
        first,
    });
    Ok(DraftFile { result, pending })
}

/// Scans `work` under `--base` / hook sessions in three phases: parallel
/// measurement of working-tree files, one batched Git lookup for all violating
/// base blobs, and parallel base parsing + pairing.
fn scan_compared(work: &[PreparedFile], changed: &ChangedFiles) -> Result<Vec<ScanResult>> {
    let mut drafts = run_parallel(work, Some(MEASUREMENT_STACK), |item| {
        measure_draft(item, Some(changed), true)
    })?;
    let mut base_paths = Vec::new();
    let mut violating = Vec::new();
    for (index, draft) in drafts.iter().enumerate() {
        if draft.pending.is_none() {
            continue;
        }
        violating.push(index);
        if let Some(path) = base_path_for(changed, &work[index].matched_path) {
            base_paths.push(path.to_path_buf());
        }
    }
    let blobs = match changed.base.as_deref() {
        Some(commit) if !base_paths.is_empty() => changed.read_base_blobs(commit, &base_paths),
        _ => BTreeMap::new(),
    };
    let comparisons = run_parallel(&violating, Some(MEASUREMENT_STACK), |&index| {
        let file = &work[index];
        let pending = drafts[index]
            .pending
            .as_ref()
            .expect("violating index has pending comparison");
        let (base, note) = parse_base_units(changed, file, &blobs);
        let spans = changed_spans(&file.matched_path, Some(changed));
        let current = Current {
            source: &pending.source,
            parsed: &pending.parsed,
            measured: &pending.measured,
            hunks: spans
                .filter(|_| pending.measure_untouched)
                .unwrap_or_default(),
        };
        let pairing = base.as_ref().map_or_else(
            || vec![Pairing::New; pending.parsed.functions.len()],
            |base| pair_with_base(&current, base),
        );
        Ok((index, base, pairing, note))
    })?;
    for (index, base, pairing, note) in comparisons {
        let file = &work[index];
        let draft = &mut drafts[index];
        let pending = draft
            .pending
            .take()
            .expect("violating index has pending comparison");
        if let Some(note) = note {
            draft.result.notes.push(note);
        }
        let context = FileContext {
            display: &file.display,
            language: file.language,
            config: &file.resolved.config,
            test_file: pending.test_file,
        };
        apply_baselines(
            &context,
            &pending.parsed.functions,
            &pending.measured.units_of,
            base.as_ref(),
            &pairing,
            &mut draft.result,
        );
        if pending.measure_untouched {
            keep_untouched_changes(
                &mut draft.result,
                pending.first,
                &pending.measured,
                &context,
                &pending.parsed,
            );
        }
    }
    Ok(drafts.into_iter().map(|draft| draft.result).collect())
}

/// Runs `work` over `items` across up to `available_parallelism()` threads and
/// returns outputs in the input order. Single-item inputs run inline with no
/// thread spawn; helper threads receive `stack_size` when specified.
pub(crate) fn run_parallel<T, O, F>(
    items: &[T],
    stack_size: Option<usize>,
    work: F,
) -> Result<Vec<O>>
where
    T: Sync,
    O: Send,
    F: Fn(&T) -> Result<O> + Sync,
{
    let workers = thread::available_parallelism()
        .map_or(1, usize::from)
        .min(items.len());
    if workers <= 1 {
        return items.iter().map(work).collect();
    }
    let next = AtomicUsize::new(0);
    let failed = AtomicBool::new(false);
    let mut chunks = thread::scope(|scope| {
        let mut handles = Vec::with_capacity(workers - 1);
        for _ in 1..workers {
            let mut builder = thread::Builder::new().name("pickcheck-worker".to_owned());
            if let Some(size) = stack_size {
                builder = builder.stack_size(size);
            }
            if let Ok(handle) =
                builder.spawn_scoped(scope, || drain_work(items, &next, &failed, &work))
            {
                handles.push(handle);
            }
        }
        let mut chunks = Vec::with_capacity(handles.len() + 1);
        chunks.push(drain_work(items, &next, &failed, &work));
        for handle in handles {
            chunks.push(
                handle
                    .join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic)),
            );
        }
        chunks
    });
    let mut ordered = Vec::with_capacity(items.len());
    for chunk in &mut chunks {
        ordered.append(chunk);
    }
    ordered.sort_by_key(|(index, _)| *index);
    ordered.into_iter().map(|(_, outcome)| outcome).collect()
}

fn drain_work<T, O, F>(
    items: &[T],
    next: &AtomicUsize,
    failed: &AtomicBool,
    work: &F,
) -> Vec<(usize, Result<O>)>
where
    F: Fn(&T) -> Result<O>,
{
    let mut local = Vec::new();
    while !failed.load(Ordering::Relaxed) {
        let index = next.fetch_add(1, Ordering::Relaxed);
        if index >= items.len() {
            break;
        }
        let outcome = work(&items[index]);
        if outcome.is_err() {
            failed.store(true, Ordering::Relaxed);
            local.push((index, outcome));
            break;
        }
        local.push((index, outcome));
    }
    local
}

/// The units that a scan measured in one file.
struct Measured {
    /// The unit of each of the file's violations, by index.
    units_of: Vec<usize>,
    /// What the hunks say about each unit. A unit is `Untouched` or `Added`
    /// only with `measure_untouched`.
    changes: Vec<UnitChange>,
}

/// Adds the violations of the units in `spans`, every unit without spans,
/// and with `measure_untouched` every other unit too. Only touched units
/// count as checked here.
fn measure_units(
    file: &FileContext<'_>,
    parsed: &ParsedSource,
    spans: Option<&[LineRange]>,
    measure_untouched: bool,
    result: &mut ScanResult,
) -> Measured {
    let first = result.violations.len();
    let mut measured = Measured {
        units_of: Vec::new(),
        changes: vec![UnitChange::Touched; parsed.functions.len()],
    };
    for (index, function) in parsed.functions.iter().enumerate() {
        let touched = spans.is_none_or(|ranges| touches(function, ranges));
        if !touched && !measure_untouched {
            continue;
        }
        add_violations(file, function, result);
        measured
            .units_of
            .resize(result.violations.len() - first, index);
        if !touched {
            let base_line = LineRange::base_line(spans.unwrap_or_default(), function.line);
            measured.changes[index] = UnitChange::Untouched { base_line };
            continue;
        }
        result.checked += 1;
        result
            .functions
            .push((file.display.to_path_buf(), function.clone()));
    }
    measured
}

/// Drops each violation of a unit that no hunk touches when its status is
/// `unchanged` or `improved`, and counts the untouched units that keep one.
/// The file's violations start at `first` in `result`.
fn keep_untouched_changes(
    result: &mut ScanResult,
    first: usize,
    measured: &Measured,
    file: &FileContext<'_>,
    parsed: &ParsedSource,
) {
    let mut kept = BTreeSet::new();
    let violations = result.violations.split_off(first);
    for (violation, &index) in violations.into_iter().zip(&measured.units_of) {
        if matches!(measured.changes[index], UnitChange::Untouched { .. }) {
            let status = violation.baseline.as_ref().map(|baseline| baseline.status);
            if matches!(status, Some(Status::Unchanged | Status::Improved) | None) {
                continue;
            }
            kept.insert(index);
        }
        result.violations.push(violation);
    }
    for index in kept {
        result.checked += 1;
        result
            .functions
            .push((file.display.to_path_buf(), parsed.functions[index].clone()));
    }
}

/// The working-tree file whose violations are compared with the base.
struct Current<'a> {
    source: &'a str,
    parsed: &'a ParsedSource,
    measured: &'a Measured,
    /// The hunks of the file that pairing reads: only those of a scan with
    /// `measure_untouched`, so that other scans pair as `pair_units` does.
    hunks: &'a [LineRange],
}

/// The file's text and units at the merge base.
struct BaseUnits {
    source: String,
    parsed: ParsedSource,
}

/// Adds baseline fields to this file's violations, the last `units_of.len()`
/// in `result`, where `units_of[i]` indexes the violating unit in `functions`.
fn apply_baselines(
    file: &FileContext<'_>,
    functions: &[FunctionMetrics],
    units_of: &[usize],
    base: Option<&BaseUnits>,
    pairing: &[Pairing],
    result: &mut ScanResult,
) {
    let first = result.violations.len() - units_of.len();
    for (violation, &index) in result.violations[first..].iter_mut().zip(units_of) {
        let base_unit = match pairing[index] {
            Pairing::Paired(base_index) => base.map(|units| &units.parsed.functions[base_index]),
            Pairing::New | Pairing::Unmatched => None,
        };
        violation.baseline = Some(Baseline {
            status: baseline::status(
                base_unit,
                pairing[index],
                Metric::parse(&violation.metric).expect("violations carry metric names"),
                violation.value,
            ),
            base_metrics: base_unit.map(MetricValues::from),
            limits: effective_limits(file, &functions[index]),
        });
    }
}

/// Pairs the units of the file with its units at the merge base.
fn pair_with_base(current: &Current<'_>, base: &BaseUnits) -> Vec<Pairing> {
    let current_text = baseline::Text {
        source: current.source,
        parsed: current.parsed,
    };
    let base_text = baseline::Text {
        source: &base.source,
        parsed: &base.parsed,
    };
    if !hunks_match_sources(current.source, &base.source, current.hunks) {
        let removed = vec![false; base.parsed.functions.len()];
        let hunks = baseline::Hunks {
            changes: &current.measured.changes,
            removed: &removed,
        };
        return baseline::pair_units_by_text(current_text, base_text, hunks);
    }
    let current_bounds = unit_boundaries(current.source, current.parsed);
    let base_bounds = unit_boundaries(&base.source, &base.parsed);
    let base_starts = base_bounds
        .iter()
        .map(|&(start, _)| start)
        .collect::<BTreeSet<_>>();
    let changes = current
        .parsed
        .functions
        .iter()
        .zip(&current.measured.changes)
        .map(|(unit, &change)| match change {
            UnitChange::Touched if unit_added(unit, current.hunks, &base_bounds) => {
                UnitChange::Added
            }
            UnitChange::Untouched { base_line } => {
                classify_untouched(unit, base_line, &base_starts, &base_bounds, current.hunks)
            }
            other => other,
        })
        .collect::<Vec<_>>();
    let removed = base
        .parsed
        .functions
        .iter()
        .map(|unit| unit_removed(unit, current.hunks, &current_bounds))
        .collect::<Vec<_>>();
    let hunks = baseline::Hunks {
        changes: &changes,
        removed: &removed,
    };
    baseline::pair_units_by_text(current_text, base_text, hunks)
}

fn classify_untouched(
    unit: &FunctionMetrics,
    base_line: usize,
    base_starts: &BTreeSet<usize>,
    base_bounds: &[(usize, usize)],
    hunks: &[LineRange],
) -> UnitChange {
    if base_starts.contains(&base_line) {
        return UnitChange::Untouched { base_line };
    }
    let base_end = LineRange::base_line(hunks, unit.end_line);
    let trimmed_prefix = base_bounds.iter().any(|&(start, end)| {
        start < base_line && end == base_end && hunk_removes_range(hunks, start, base_line - 1)
    });
    if trimmed_prefix {
        UnitChange::Touched
    } else {
        UnitChange::NewCode
    }
}

fn hunk_removes_range(hunks: &[LineRange], from: usize, to: usize) -> bool {
    hunks.iter().any(|&range| {
        range.removed > 0 && range.base_start <= to && from < range.base_start + range.removed
    })
}

/// Whether `hunks` aligns the untouched lines of `current` and `base`.
///
/// Git attributes such as `working-tree-encoding` or text filters can make Git
/// diff transformed bytes whose line coordinates disagree with the parsed
/// UTF-8 sources.
fn hunks_match_sources(current: &str, base: &str, hunks: &[LineRange]) -> bool {
    if hunks.is_empty() {
        return false;
    }
    let current_lines: Vec<&str> = current.lines().collect();
    let base_lines: Vec<&str> = base.lines().collect();
    let (mut cur, mut old) = (0usize, 0usize);
    for &range in hunks {
        let Some((cur_start, added, old_start, removed)) = hunk_spans(range) else {
            return false;
        };
        if cur_start < cur || old_start < old || cur_start - cur != old_start - old {
            return false;
        }
        if cur_start + added > current_lines.len() || old_start + removed > base_lines.len() {
            return false;
        }
        if current_lines[cur..cur_start] != base_lines[old..old_start] {
            return false;
        }
        cur = cur_start + added;
        old = old_start + removed;
    }
    current_lines[cur..] == base_lines[old..]
}

fn hunk_spans(range: LineRange) -> Option<(usize, usize, usize, usize)> {
    let added = if range.start <= range.end {
        range.end + 1 - range.start
    } else {
        0
    };
    let cur_start = if added > 0 {
        range.start.checked_sub(1)?
    } else {
        range.end
    };
    let old_start = if range.removed > 0 {
        range.base_start.checked_sub(1)?
    } else {
        range.base_start
    };
    Some((cur_start, added, old_start, range.removed))
}

fn unit_boundaries(source: &str, parsed: &ParsedSource) -> Vec<(usize, usize)> {
    let measured = parsed
        .functions
        .iter()
        .map(|unit| (unit.line, unit.end_line));
    let left_out = parsed.left_out.iter().map(|unit| {
        let start = byte_line(source, unit.span.0);
        let end = byte_line(source, unit.span.1.saturating_sub(1).max(unit.span.0));
        (start, end)
    });
    measured.chain(left_out).collect()
}

fn byte_line(source: &str, offset: usize) -> usize {
    let end = offset.min(source.len());
    source.as_bytes()[..end]
        .iter()
        .filter(|&&byte| byte == b'\n')
        .count()
        + 1
}

/// Whether one hunk adds every line of `unit` while no base unit starts or
/// ends in the lines that the hunk removes.
fn unit_added(
    unit: &FunctionMetrics,
    ranges: &[LineRange],
    base_bounds: &[(usize, usize)],
) -> bool {
    ranges.iter().any(|&range| {
        range.start <= unit.line
            && unit.end_line <= range.end
            && !hunk_removes_unit_boundary(range, base_bounds)
    })
}

/// Whether one hunk removes every line of `unit` while no current unit starts
/// or ends in the lines that the hunk adds.
fn unit_removed(
    unit: &FunctionMetrics,
    ranges: &[LineRange],
    current_bounds: &[(usize, usize)],
) -> bool {
    ranges.iter().any(|&range| {
        range.removed > 0
            && range.base_start <= unit.line
            && unit.end_line < range.base_start + range.removed
            && !hunk_adds_unit_boundary(range, current_bounds)
    })
}

fn hunk_removes_unit_boundary(range: LineRange, bounds: &[(usize, usize)]) -> bool {
    if range.removed == 0 {
        return false;
    }
    let lines = range.base_start..range.base_start + range.removed;
    bounds
        .iter()
        .any(|&(start, end)| lines.contains(&start) || lines.contains(&end))
}

fn hunk_adds_unit_boundary(range: LineRange, bounds: &[(usize, usize)]) -> bool {
    if range.start > range.end {
        return false;
    }
    let lines = range.start..=range.end;
    bounds
        .iter()
        .any(|&(start, end)| lines.contains(&start) || lines.contains(&end))
}

/// The base path of `matched` when it can have a base commit entry (`None` for
/// untracked files or when there is no base commit).
fn base_path_for<'a>(changed: &'a ChangedFiles, matched: &'a Path) -> Option<&'a Path> {
    changed.base.as_deref()?;
    if changed.untracked.iter().any(|path| path == matched) {
        return None;
    }
    Some(
        changed
            .renames
            .get(matched)
            .map_or(matched, PathBuf::as_path),
    )
}

/// The file's text and units at the merge base from `blobs`, plus an optional
/// note when the base entry exists but cannot be read or parsed.
fn parse_base_units(
    changed: &ChangedFiles,
    file: &PreparedFile,
    blobs: &BTreeMap<PathBuf, BaseBlob>,
) -> (Option<BaseUnits>, Option<String>) {
    let Some(path) = base_path_for(changed, &file.matched_path) else {
        return (None, None);
    };
    let content = match blobs.get(path) {
        Some(BaseBlob::Missing) => return (None, None),
        Some(BaseBlob::Content(bytes)) => String::from_utf8(bytes.clone()).ok(),
        Some(BaseBlob::Unreadable) | None => None,
    };
    let units = content.and_then(|source| {
        let language = Language::from_path(path)?;
        let parsed = parse_source(language, &source).ok()?;
        Some(BaseUnits { source, parsed })
    });
    let note = units.is_none().then(|| {
        format!(
            "{} has no readable base; its functions count as new",
            file.display.display()
        )
    });
    (units, note)
}

fn effective_limits(file: &FileContext<'_>, function: &FunctionMetrics) -> Limits {
    let mut limits = file.config.limits_for(file.language.name());
    for metric in Metric::ALL {
        if !applies(file, function, metric) {
            *limits.get_mut(metric) = None;
        }
    }
    limits
}

/// Whether a metric's limit can fail this function.
fn applies(file: &FileContext<'_>, function: &FunctionMetrics, metric: Metric) -> bool {
    !file.test_exempt(metric) && metric.applies_to(function)
}

/// The effective limits of one file's units, resolved as `scan` resolves
/// them: the file's config chain (or `explicit_config`), its language
/// overrides, and test-file exemptions.
pub struct FileLimits {
    language: Language,
    config: Config,
    test_file: bool,
}

impl FileLimits {
    pub fn resolve(
        cwd: &Path,
        path: &Path,
        language: Language,
        explicit_config: Option<&Path>,
    ) -> Result<Self> {
        let file = resolve_path(cwd, path);
        let roots = std::slice::from_ref(&file);
        let options = ScanOptions {
            cwd,
            paths: roots,
            explicit_config,
            changed: None,
            commit_configs: None,
        };
        let matched = relative(&match_base(&options, roots)?, &file);
        let config = load_config(&file, explicit_config)?.config;
        let test_file = Config::matcher(&config.tests.patterns)?.is_match(&matched);
        Ok(Self {
            language,
            config,
            test_file,
        })
    }

    /// `None` where a check is off or does not apply to `unit`.
    pub fn for_unit(&self, unit: &FunctionMetrics) -> Limits {
        let file = FileContext {
            display: Path::new(""),
            language: self.language,
            config: &self.config,
            test_file: self.test_file,
        };
        effective_limits(&file, unit)
    }
}

fn changed_spans<'a>(path: &Path, changed: Option<&'a ChangedFiles>) -> Option<&'a [LineRange]> {
    let changed = changed?;
    if changed.fallback || changed.untracked.iter().any(|item| item == path) {
        return None;
    }
    changed.spans.get(path).map(Vec::as_slice)
}

fn touches(function: &FunctionMetrics, ranges: &[LineRange]) -> bool {
    ranges
        .iter()
        .any(|range| range.intersects(function.line, function.end_line))
}

fn add_violations(file: &FileContext<'_>, function: &FunctionMetrics, result: &mut ScanResult) {
    let limits = effective_limits(file, function);
    for metric in Metric::ALL {
        let value = function.value(metric);
        let Some(limit) = limits.get(metric).filter(|limit| value > *limit) else {
            continue;
        };
        result.violations.push(Violation {
            file: file.display.to_path_buf(),
            line: function.line,
            function: function.function.clone(),
            metric: metric.name().to_owned(),
            value,
            limit,
            baseline: None,
        });
    }
}

/// An explicit path as the file system resolves it: links in its directory
/// part are followed before `..` applies. A path whose directory does not
/// exist is normalized lexically first, then resolved the same way.
pub fn resolve_path(cwd: &Path, path: &Path) -> PathBuf {
    let path = cwd.join(path);
    resolved(&path).unwrap_or_else(|| {
        let lexical = normalize(&path);
        resolved(&lexical).unwrap_or(lexical)
    })
}

/// The physical spelling of `path`, or `None` when its directory does not
/// exist. A link to a file keeps its own name, which is the name Git lists
/// and the one that selects the grammar. Every other existing entry gets the
/// name the file system stores, so a Windows short name or another letter
/// case still matches the path Git prints.
fn resolved(path: &Path) -> Option<PathBuf> {
    let link = path
        .symlink_metadata()
        .is_ok_and(|meta| meta.file_type().is_symlink());
    if path.is_dir() || (!link && path.exists()) {
        return Some(physical(path));
    }
    let parent = path.parent().filter(|parent| parent.is_dir())?;
    Some(physical(parent).join(path.file_name()?))
}

fn normalize(path: &Path) -> PathBuf {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => match normalized.components().next_back() {
                Some(Component::Normal(_)) => {
                    normalized.pop();
                }
                Some(Component::ParentDir) | None if !normalized.has_root() => {
                    normalized.push(component);
                }
                _ => {}
            },
            _ => normalized.push(component),
        }
    }
    normalized
}

pub(crate) fn relative(base: &Path, path: &Path) -> PathBuf {
    if let Ok(relative) = path.strip_prefix(base) {
        return relative.to_path_buf();
    }
    let base = base.components().collect::<Vec<_>>();
    let path = path.components().collect::<Vec<_>>();
    let shared = base
        .iter()
        .zip(&path)
        .take_while(|(left, right)| left == right)
        .count();
    std::iter::repeat_n(std::path::Component::ParentDir, base.len() - shared)
        .chain(path[shared..].iter().copied())
        .collect()
}

fn unverified_source_path(path: &Path) -> bool {
    path.extension()
        .and_then(|value| value.to_str())
        .is_some_and(|extension| {
            UNVERIFIED_SOURCE_EXTENSIONS.contains(&extension.to_ascii_lowercase().as_str())
        })
}

fn extension_reason(path: &Path) -> String {
    path.extension()
        .and_then(|value| value.to_str())
        .map_or_else(
            || "no grammar for extensionless file".to_owned(),
            |extension| format!("no grammar for .{extension}"),
        )
}

fn read_reason(error: &std::io::Error) -> String {
    if error.kind() == ErrorKind::InvalidData {
        "not valid UTF-8".to_owned()
    } else {
        format!("cannot read: {error}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_parallel_preserves_order_and_propagates_errors() {
        let items: Vec<usize> = (0..64).collect();
        let doubled = run_parallel(&items, None, |value| Ok(value * 2)).unwrap();
        assert_eq!(doubled, (0..64).map(|value| value * 2).collect::<Vec<_>>());

        let single = run_parallel(&[7usize], None, |value| Ok(value + 1)).unwrap();
        assert_eq!(single, [8]);

        let error = run_parallel(&items, None, |value| {
            if *value == 13 {
                anyhow::bail!("boom at 13");
            }
            Ok(*value)
        })
        .unwrap_err();
        assert!(error.to_string().contains("boom at 13"));
    }

    #[test]
    fn a_path_under_a_missing_directory_is_normalized_lexically() {
        let cwd = Path::new("/no-such-root/work");
        for (given, expected) in [
            ("gone/../a.js", "/no-such-root/work/a.js"),
            ("./gone/./b.js", "/no-such-root/work/gone/b.js"),
        ] {
            assert_eq!(resolve_path(cwd, Path::new(given)), Path::new(expected));
        }
        // `..` stops at the root, and stays when there is nothing to leave.
        for (given, expected) in [("/a/../../c.js", "/c.js"), ("../../d.js", "../../d.js")] {
            assert_eq!(normalize(Path::new(given)), Path::new(expected));
        }
    }

    #[test]
    fn violations_skip_metrics_that_do_not_apply_to_the_unit() {
        let config: Config =
            serde_json::from_str(include_str!("../../../config.default.json")).unwrap();
        let file = FileContext {
            display: Path::new("page.svelte"),
            language: Language::Svelte,
            config: &config,
            test_file: false,
        };
        let unit = FunctionMetrics {
            function: "<template>".to_owned(),
            line: 1,
            end_line: 1,
            complexity: 0,
            cognitive: 0,
            depth: 0,
            lines: 500,
            params: 50,
            bool_ops: 0,
            widget_depth: 50,
            span: (0, 1),
            template: true,
            widget: false,
        };
        let mut result = ScanResult::default();
        add_violations(&file, &unit, &mut result);
        assert_eq!(result.violations, []);

        let unit = FunctionMetrics {
            template: false,
            ..unit
        };
        add_violations(&file, &unit, &mut result);
        let metrics = result
            .violations
            .iter()
            .map(|violation| violation.metric.as_str())
            .collect::<Vec<_>>();
        assert_eq!(metrics, ["lines", "params"]);

        let test_file = FileContext {
            test_file: true,
            ..file
        };
        let mut result = ScanResult::default();
        add_violations(&test_file, &unit, &mut result);
        assert_eq!(result.violations.len(), 1);
        assert_eq!(result.violations[0].metric, "params");
    }

    #[test]
    fn slash_path_normalizes_windows_separators_only() {
        assert_eq!(normalize_separators(r"sub\nested\bad.js", '\\'), "sub/nested/bad.js");
        assert_eq!(normalize_separators("sub/nested/bad.js", '\\'), "sub/nested/bad.js");
        assert_eq!(normalize_separators(r"a\b.js", '/'), r"a\b.js");
        assert_eq!(slash_path_lossy(Path::new("src/auth.ts")), "src/auth.ts");
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStrExt;
            let non_utf8 = Unverified {
                file: PathBuf::from(OsStr::from_bytes(b"bad\xff.js")),
                reason: "invalid UTF-8".to_owned(),
            };
            assert!(serde_json::to_string(&non_utf8).is_err());
        }
    }

    #[test]
    fn hunks_match_sources_rejects_misaligned_or_out_of_bounds_hunks() {
        let base = "a\nb\nc\n";
        let current = "a\nB\nc\n";
        let ok = [LineRange {
            start: 2,
            end: 2,
            base_start: 2,
            removed: 1,
        }];
        assert!(hunks_match_sources(current, base, &ok));
        assert!(!hunks_match_sources(current, base, &[]));
        // Zero start line with added lines is invalid.
        assert!(!hunks_match_sources(
            current,
            base,
            &[LineRange {
                start: 0,
                end: 0,
                base_start: 1,
                removed: 1,
            }]
        ));
        // Misaligned gap or out-of-bounds hunk is rejected.
        assert!(!hunks_match_sources(
            current,
            base,
            &[LineRange {
                start: 2,
                end: 2,
                base_start: 1,
                removed: 1,
            }]
        ));
        assert!(!hunks_match_sources(
            current,
            base,
            &[LineRange {
                start: 1,
                end: 10,
                base_start: 1,
                removed: 1,
            }]
        ));
        // Untouched prefix mismatch is rejected.
        assert!(!hunks_match_sources("X\nB\nc\n", base, &ok));
    }
}
