use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use anyhow::{Context, Result, bail};
use globset::{Glob, GlobSet, GlobSetBuilder};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Map, Value};

use crate::{
    Metric, Status,
    diff::{TreeFile, files_at},
};

const DEFAULTS: &str = include_str!("../../../config.default.json");
const LIMIT: &str = "a non-negative integer or null";
const LIST: &str = "a list of strings";
const STATUSES: &str = "a non-empty list of new, worsened, unmatched, improved, or unchanged";
pub const REPO_CONFIG: &str = ".talanton.json";
pub const LEGACY_REPO_CONFIG: &str = ".pickcheck.json";

pub fn is_repo_config_name(name: &std::ffi::OsStr) -> bool {
    name == REPO_CONFIG || name == LEGACY_REPO_CONFIG
}

/// Returns the effective repo config file in `dir`, preferring `.talanton.json`
/// and falling back read-only to `.pickcheck.json`.
pub fn repo_config_in_dir(dir: &Path) -> Option<PathBuf> {
    let primary = dir.join(REPO_CONFIG);
    if primary.is_file() {
        return Some(primary);
    }
    let legacy = dir.join(LEGACY_REPO_CONFIG);
    legacy.is_file().then_some(legacy)
}

pub(crate) fn has_both_repo_configs(dir: &Path) -> bool {
    dir.join(REPO_CONFIG).is_file() && dir.join(LEGACY_REPO_CONFIG).is_file()
}

/// A `None` limit is `null` in config: the metric is measured but never fails.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Limits {
    pub complexity: Option<usize>,
    pub cognitive: Option<usize>,
    pub depth: Option<usize>,
    pub lines: Option<usize>,
    pub params: Option<usize>,
    pub bool_ops: Option<usize>,
    pub widget_depth: Option<usize>,
}

impl Limits {
    pub fn get(&self, metric: Metric) -> Option<usize> {
        match metric {
            Metric::Complexity => self.complexity,
            Metric::Cognitive => self.cognitive,
            Metric::Depth => self.depth,
            Metric::Lines => self.lines,
            Metric::Params => self.params,
            Metric::BoolOps => self.bool_ops,
            Metric::WidgetDepth => self.widget_depth,
        }
    }

    pub fn get_mut(&mut self, metric: Metric) -> &mut Option<usize> {
        match metric {
            Metric::Complexity => &mut self.complexity,
            Metric::Cognitive => &mut self.cognitive,
            Metric::Depth => &mut self.depth,
            Metric::Lines => &mut self.lines,
            Metric::Params => &mut self.params,
            Metric::BoolOps => &mut self.bool_ops,
            Metric::WidgetDepth => &mut self.widget_depth,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct TestsConfig {
    pub patterns: Vec<String>,
    pub exempt: Vec<String>,
    #[serde(default)]
    pub budget: TestBudget,
}

/// The ceiling of `pickcheck tests`: at most `max_ratio` test lines per
/// source line. `None` only reports.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct TestBudget {
    #[serde(default)]
    pub max_ratio: Option<f64>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct HookConfig {
    pub max_blocks: usize,
    /// The baseline statuses that block a hook in a session.
    pub fail_on: Vec<Status>,
}

/// The outer `Option` is whether the key is present; the inner one is the
/// limit itself, so `null` turns a metric off for one language instead of
/// inheriting the global limit.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq, Default)]
#[serde(deny_unknown_fields)]
pub struct LimitOverrides {
    #[serde(
        default,
        deserialize_with = "explicit",
        skip_serializing_if = "Option::is_none"
    )]
    pub complexity: Option<Option<usize>>,
    #[serde(
        default,
        deserialize_with = "explicit",
        skip_serializing_if = "Option::is_none"
    )]
    pub cognitive: Option<Option<usize>>,
    #[serde(
        default,
        deserialize_with = "explicit",
        skip_serializing_if = "Option::is_none"
    )]
    pub depth: Option<Option<usize>>,
    #[serde(
        default,
        deserialize_with = "explicit",
        skip_serializing_if = "Option::is_none"
    )]
    pub lines: Option<Option<usize>>,
    #[serde(
        default,
        deserialize_with = "explicit",
        skip_serializing_if = "Option::is_none"
    )]
    pub params: Option<Option<usize>>,
    #[serde(
        default,
        deserialize_with = "explicit",
        skip_serializing_if = "Option::is_none"
    )]
    pub bool_ops: Option<Option<usize>>,
    #[serde(
        default,
        deserialize_with = "explicit",
        skip_serializing_if = "Option::is_none"
    )]
    pub widget_depth: Option<Option<usize>>,
}

impl LimitOverrides {
    pub fn get(&self, metric: Metric) -> Option<Option<usize>> {
        match metric {
            Metric::Complexity => self.complexity,
            Metric::Cognitive => self.cognitive,
            Metric::Depth => self.depth,
            Metric::Lines => self.lines,
            Metric::Params => self.params,
            Metric::BoolOps => self.bool_ops,
            Metric::WidgetDepth => self.widget_depth,
        }
    }
}

fn explicit<'de, D>(deserializer: D) -> Result<Option<Option<usize>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Option::deserialize(deserializer).map(Some)
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq, Default)]
#[serde(deny_unknown_fields)]
pub struct LanguageConfig {
    #[serde(default)]
    pub limits: Option<LimitOverrides>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub limits: Limits,
    pub tests: TestsConfig,
    pub ignore: Vec<String>,
    pub languages: BTreeMap<String, LanguageConfig>,
    pub hook: HookConfig,
}

#[derive(Clone, Debug)]
pub struct ConfigResolution {
    pub config: Config,
    pub chain: Vec<PathBuf>,
}

pub fn load_config(start: &Path, explicit: Option<&Path>) -> Result<ConfigResolution> {
    let (mut value, mut chain) = user_layers()?;
    let repo = explicit
        .map(Path::to_path_buf)
        .or_else(|| nearest_repo_config(start));
    if let Some(path) = repo {
        merge_file(&mut value, &path)?;
        chain.push(path);
    }
    resolve(value, chain)
}

/// The repository configs of one commit (or an in-memory snapshot of the
/// working tree) that the lookups from a set of starts can reach, together
/// with snapshots of the inherited user config and any repo config above
/// `repo_root` captured at the same instant.
pub struct CommitConfigs {
    repo_root: PathBuf,
    commit: Option<String>,
    /// The effective config of each directory a lookup reaches, by its path
    /// relative to the root, paired with the filename that matched.
    entries: BTreeMap<PathBuf, (&'static str, TreeFile)>,
    /// The working-tree config bytes read once when `read` ran, so a single
    /// hook event never observes two states of a rewritten config.
    working: BTreeMap<PathBuf, (&'static str, TreeFile)>,
    /// Repo-relative directories where both `.talanton.json` and `.pickcheck.json`
    /// exist in the active snapshot (`entries`).
    dual_dirs: BTreeSet<PathBuf>,
    /// Same dual-config directories captured for `working`.
    working_dual_dirs: BTreeSet<PathBuf>,
    /// Snapshot of the user config (`config.json`) when `read` ran.
    user_config: Option<(PathBuf, TreeFile)>,
    /// Snapshot of the nearest repo config above `repo_root` when `read` ran.
    parent_config: Option<(PathBuf, TreeFile)>,
    /// Parent directory above `repo_root` that holds both repo configs, if any.
    parent_dual_dir: Option<PathBuf>,
    differs: bool,
    changed_name: &'static str,
}

fn read_snapshot_file(path: &Path) -> TreeFile {
    if path.is_file() {
        match fs::read(path) {
            Ok(bytes) => TreeFile::Content(bytes),
            Err(_) => TreeFile::Unresolved,
        }
    } else {
        TreeFile::Missing
    }
}

fn pick_dir_entry(primary: TreeFile, legacy: TreeFile) -> (&'static str, TreeFile) {
    if !matches!(primary, TreeFile::Missing) {
        (REPO_CONFIG, primary)
    } else if !matches!(legacy, TreeFile::Missing) {
        (LEGACY_REPO_CONFIG, legacy)
    } else {
        (REPO_CONFIG, TreeFile::Missing)
    }
}

fn read_working_dir_entry(dir: &Path) -> (&'static str, TreeFile) {
    pick_dir_entry(
        read_snapshot_file(&dir.join(REPO_CONFIG)),
        read_snapshot_file(&dir.join(LEGACY_REPO_CONFIG)),
    )
}

fn snapshot_optional(path: Option<PathBuf>) -> Option<(PathBuf, TreeFile)> {
    let path = path?;
    let entry = read_snapshot_file(&path);
    Some((path, entry))
}

fn read_snapshot_text(path: &Path, entry: &TreeFile) -> Result<String> {
    let TreeFile::Content(bytes) = entry else {
        bail!("cannot read config {}", path.display());
    };
    String::from_utf8(bytes.clone())
        .with_context(|| format!("invalid JSON in {}", path.display()))
}

impl CommitConfigs {
    /// Reads the config at `commit` and snapshots the working-tree config of
    /// every directory from each of `starts` up to the repository root, plus
    /// the inherited user and parent-directory configs. A start is a file or a
    /// directory, as for `load_config`.
    pub fn read(repo_root: &Path, commit: &str, starts: &[PathBuf]) -> Result<Self> {
        let directories = starts
            .iter()
            .flat_map(|start| lookup_directory(start).ancestors())
            .filter_map(|directory| directory.strip_prefix(repo_root).ok())
            .collect::<BTreeSet<_>>();
        let paths = directories
            .iter()
            .flat_map(|directory| [directory.join(REPO_CONFIG), directory.join(LEGACY_REPO_CONFIG)])
            .collect::<Vec<_>>();
        let mut files = files_at(repo_root, commit, &paths)?.into_iter();
        let mut entries = BTreeMap::new();
        let mut working = BTreeMap::new();
        let mut dual_dirs = BTreeSet::new();
        let mut working_dual_dirs = BTreeSet::new();
        for directory in &directories {
            let primary = files.next().unwrap_or(TreeFile::Missing);
            let legacy = files.next().unwrap_or(TreeFile::Missing);
            if !matches!(primary, TreeFile::Missing) && !matches!(legacy, TreeFile::Missing) {
                dual_dirs.insert(directory.to_path_buf());
            }
            entries.insert(directory.to_path_buf(), pick_dir_entry(primary, legacy));
            let disk_dir = repo_root.join(directory);
            if has_both_repo_configs(&disk_dir) {
                working_dual_dirs.insert(directory.to_path_buf());
            }
            working.insert(directory.to_path_buf(), read_working_dir_entry(&disk_dir));
        }
        let user_config = snapshot_optional(user_config_path());
        let parent_path = repo_root.parent().and_then(nearest_repo_config);
        let parent_dual_dir = parent_path
            .as_deref()
            .and_then(Path::parent)
            .filter(|dir| has_both_repo_configs(dir))
            .map(Path::to_path_buf);
        let parent_config = snapshot_optional(parent_path);
        let mut configs = Self {
            repo_root: repo_root.to_path_buf(),
            commit: Some(commit.to_owned()),
            entries,
            working,
            dual_dirs,
            working_dual_dirs,
            user_config,
            parent_config,
            parent_dual_dir,
            differs: false,
            changed_name: REPO_CONFIG,
        };
        if let Some(name) = starts
            .iter()
            .find_map(|start| configs.lookup_diff_name(start))
        {
            configs.differs = true;
            configs.changed_name = name;
        }
        Ok(configs)
    }

    pub fn commit(&self) -> &str {
        self.commit.as_deref().unwrap_or("")
    }

    /// The repo config filename (`.talanton.json` or `.pickcheck.json`) that
    /// differed when `differs_from_working_tree()` is true.
    pub fn changed_config_name(&self) -> Option<&'static str> {
        self.differs.then_some(self.changed_name)
    }

    pub(crate) fn has_dual_config(&self, relative: &Path) -> bool {
        self.dual_dirs.contains(relative)
    }

    /// Whether this holds an in-memory snapshot of working-tree configs rather
    /// than configs read from a base commit.
    pub fn is_working_snapshot(&self) -> bool {
        self.commit.is_none()
    }

    /// Returns an in-memory `CommitConfigs` backed by the working-tree and
    /// inherited configs captured when `read` ran, preventing a single hook
    /// event from reading a rewritten config from disk in two states.
    pub fn working_snapshot(&self) -> Self {
        Self {
            repo_root: self.repo_root.clone(),
            commit: None,
            entries: self.working.clone(),
            working: BTreeMap::new(),
            dual_dirs: self.working_dual_dirs.clone(),
            working_dual_dirs: BTreeSet::new(),
            user_config: self.user_config.clone(),
            parent_config: self.parent_config.clone(),
            parent_dual_dir: self.parent_dual_dir.clone(),
            differs: false,
            changed_name: self.changed_name,
        }
    }

    fn user_layers(&self) -> Result<(Value, Vec<PathBuf>)> {
        let mut value: Value =
            serde_json::from_str(DEFAULTS).context("invalid embedded defaults")?;
        let mut chain = vec![PathBuf::from("<built-in>")];
        if let Some((path, entry)) = &self.user_config {
            let text = read_snapshot_text(path, entry)?;
            merge_text(&mut value, &text, path)?;
            chain.push(path.clone());
        }
        Ok((value, chain))
    }

    fn parent_entry(&self) -> Result<Option<(PathBuf, String)>> {
        let Some((path, entry)) = &self.parent_config else {
            return Ok(None);
        };
        Ok(Some((path.clone(), read_snapshot_text(path, entry)?)))
    }

    /// Whether a working-tree lookup from a start reaches a config that
    /// differs from the commit: content that it reads, through a link too,
    /// where the commit has none or other content, or none where the commit
    /// has one.
    pub fn differs_from_working_tree(&self) -> bool {
        self.differs
    }

    fn lookup_diff_name(&self, start: &Path) -> Option<&'static str> {
        for directory in lookup_directory(start).ancestors() {
            let Ok(relative) = directory.strip_prefix(&self.repo_root) else {
                break;
            };
            let base = self.entries.get(relative);
            let working = self.working.get(relative);
            let same = match (base, working) {
                (Some((_, TreeFile::Missing)), Some((_, TreeFile::Missing))) => true,
                (Some((_, TreeFile::Content(b))), Some((_, TreeFile::Content(w)))) => {
                    same_config(b, w)
                }
                _ => false,
            };
            if !same {
                let name = match (base, working) {
                    (Some((LEGACY_REPO_CONFIG, TreeFile::Content(_))), Some((_, TreeFile::Missing)))
                    | (Some((_, TreeFile::Missing)), Some((LEGACY_REPO_CONFIG, _)))
                    | (
                        Some((LEGACY_REPO_CONFIG, _)),
                        Some((LEGACY_REPO_CONFIG, _)),
                    ) => LEGACY_REPO_CONFIG,
                    _ => REPO_CONFIG,
                };
                return Some(name);
            }
            if !matches!(working, Some((_, TreeFile::Missing)) | None) {
                return None;
            }
        }
        None
    }

    fn label(&self, relative: &Path, filename: &str) -> PathBuf {
        match &self.commit {
            Some(commit) => PathBuf::from(format!("{commit}:{}", relative.join(filename).display())),
            None => self.repo_root.join(relative).join(filename),
        }
    }

    /// The nearest config directory from `dir` up to the root, relative to
    /// the repository root.
    fn nearest_dir(&self, dir: &Path) -> Result<Option<PathBuf>> {
        for directory in dir.ancestors() {
            let Ok(relative) = directory.strip_prefix(&self.repo_root) else {
                break;
            };
            match self.entries.get(relative) {
                Some((_, TreeFile::Missing)) => continue,
                Some((_, TreeFile::Content(_))) => return Ok(Some(relative.to_path_buf())),
                Some((name, TreeFile::Unresolved)) => {
                    bail!("cannot read config {}", self.label(relative, name).display())
                }
                None => bail!(
                    "cannot read config {}",
                    self.label(relative, REPO_CONFIG).display()
                ),
            }
        }
        Ok(None)
    }

    /// Reads a config entry returned by `nearest_dir`, labelled
    /// `<commit>:<path>` (or the working-tree path for a working snapshot).
    fn read_entry(&self, relative: &Path) -> Result<(PathBuf, String)> {
        let Some((name, TreeFile::Content(bytes))) = self.entries.get(relative) else {
            let name = self
                .entries
                .get(relative)
                .map_or(REPO_CONFIG, |(name, _)| *name);
            bail!("cannot read config {}", self.label(relative, name).display());
        };
        let label = self.label(relative, name);
        let text = String::from_utf8(bytes.clone())
            .with_context(|| format!("invalid JSON in {}", label.display()))?;
        Ok((label, text))
    }

    /// The nearest config from `start` up to the root, labelled
    /// `<commit>:<path>`.
    fn nearest(&self, start: &Path) -> Result<Option<(PathBuf, String)>> {
        self.nearest_dir(lookup_directory(start))?
            .map(|relative| self.read_entry(&relative))
            .transpose()
    }
}

/// A resolved configuration with precompiled `ignore` and `tests.patterns`
/// matchers, shared across files that resolve to the same `.pickcheck.json`.
pub(crate) struct ResolvedConfig {
    pub(crate) config: Config,
    pub(crate) ignore: GlobSet,
    pub(crate) tests: GlobSet,
}

impl ResolvedConfig {
    fn from_config(config: Config) -> Result<Self> {
        let ignore = Config::matcher(&config.ignore)?;
        let tests = Config::matcher(&config.tests.patterns)?;
        Ok(Self {
            config,
            ignore,
            tests,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum ConfigSource {
    None,
    File(PathBuf),
    Commit(PathBuf),
    ParentSnapshot,
}

/// Caches built-in/user config layers, per-directory `.pickcheck.json`
/// lookups, and compiled `GlobSet` matchers for the lifetime of a single scan.
pub(crate) struct ConfigCache<'a> {
    base: Value,
    explicit: Option<Arc<ResolvedConfig>>,
    commit_configs: Option<&'a CommitConfigs>,
    by_source: HashMap<ConfigSource, Arc<ResolvedConfig>>,
    by_dir: HashMap<PathBuf, Arc<ResolvedConfig>>,
    dual_config_dirs: BTreeSet<PathBuf>,
}

impl<'a> ConfigCache<'a> {
    pub(crate) fn new(
        explicit: Option<&Path>,
        commit_configs: Option<&'a CommitConfigs>,
    ) -> Result<Self> {
        let (base, _) = match commit_configs {
            Some(configs) => configs.user_layers()?,
            None => user_layers()?,
        };
        let explicit = match (commit_configs, explicit) {
            (None, Some(path)) => {
                let mut value = base.clone();
                merge_file(&mut value, path)?;
                let config = resolve(value, Vec::new())?.config;
                Some(Arc::new(ResolvedConfig::from_config(config)?))
            }
            _ => None,
        };
        Ok(Self {
            base,
            explicit,
            commit_configs,
            by_source: HashMap::new(),
            by_dir: HashMap::new(),
            dual_config_dirs: BTreeSet::new(),
        })
    }

    pub(crate) fn dual_config_notes(&self) -> Vec<String> {
        self.dual_config_dirs
            .iter()
            .map(|dir| {
                format!(
                    "both {REPO_CONFIG} and {LEGACY_REPO_CONFIG} exist in {}; using {REPO_CONFIG}",
                    dir.display()
                )
            })
            .collect()
    }

    pub(crate) fn for_path(
        &mut self,
        path: &Path,
        known_file: bool,
    ) -> Result<Arc<ResolvedConfig>> {
        if let Some(resolved) = &self.explicit {
            return Ok(Arc::clone(resolved));
        }
        let dir = if known_file {
            path.parent().unwrap_or(path)
        } else {
            lookup_directory(path)
        };
        self.for_dir(dir)
    }

    pub(crate) fn for_dir(&mut self, dir: &Path) -> Result<Arc<ResolvedConfig>> {
        if let Some(resolved) = &self.explicit {
            return Ok(Arc::clone(resolved));
        }
        if let Some(cached) = self.by_dir.get(dir) {
            return Ok(Arc::clone(cached));
        }
        if let Some(configs) = self.commit_configs
            && dir.starts_with(&configs.repo_root)
        {
            let source = match configs.nearest_dir(dir)? {
                Some(relative) => {
                    if configs.has_dual_config(&relative) {
                        self.dual_config_dirs.insert(configs.repo_root.join(&relative));
                    }
                    ConfigSource::Commit(relative)
                }
                None if configs.parent_config.is_some() => {
                    if let Some(parent_dir) = &configs.parent_dual_dir {
                        self.dual_config_dirs.insert(parent_dir.clone());
                    }
                    ConfigSource::ParentSnapshot
                }
                None => ConfigSource::None,
            };
            let resolved = self.resolve_source(&source)?;
            self.by_dir.insert(dir.to_path_buf(), Arc::clone(&resolved));
            return Ok(resolved);
        }
        self.for_working_dir(dir)
    }

    fn for_working_dir(&mut self, dir: &Path) -> Result<Arc<ResolvedConfig>> {
        let mut visited = Vec::new();
        let mut hit = None;
        let mut source = ConfigSource::None;
        for ancestor in dir.ancestors() {
            if let Some(cached) = self.by_dir.get(ancestor) {
                hit = Some(Arc::clone(cached));
                break;
            }
            visited.push(ancestor.to_path_buf());
            if let Some(candidate) = repo_config_in_dir(ancestor) {
                if has_both_repo_configs(ancestor) {
                    self.dual_config_dirs.insert(ancestor.to_path_buf());
                }
                source = ConfigSource::File(candidate);
                break;
            }
        }
        let resolved = match hit {
            Some(cached) => cached,
            None => self.resolve_source(&source)?,
        };
        for ancestor in visited {
            self.by_dir.insert(ancestor, Arc::clone(&resolved));
        }
        Ok(resolved)
    }

    fn resolve_source(&mut self, source: &ConfigSource) -> Result<Arc<ResolvedConfig>> {
        if let Some(cached) = self.by_source.get(source) {
            return Ok(Arc::clone(cached));
        }
        let mut value = self.base.clone();
        match source {
            ConfigSource::None => {}
            ConfigSource::File(path) => merge_file(&mut value, path)?,
            ConfigSource::Commit(relative) => {
                let configs = self
                    .commit_configs
                    .expect("commit source requires CommitConfigs");
                let (label, text) = configs.read_entry(relative)?;
                merge_text(&mut value, &text, &label)?;
            }
            ConfigSource::ParentSnapshot => {
                let configs = self
                    .commit_configs
                    .expect("parent snapshot requires CommitConfigs");
                if let Some((path, text)) = configs.parent_entry()? {
                    merge_text(&mut value, &text, &path)?;
                }
            }
        }
        let config = resolve(value, Vec::new())?.config;
        let resolved = Arc::new(ResolvedConfig::from_config(config)?);
        self.by_source.insert(source.clone(), Arc::clone(&resolved));
        Ok(resolved)
    }
}

/// Whether two config files hold the same settings: equal JSON values, so a
/// line-ending conversion is no change, or equal bytes when either side is
/// not JSON.
fn same_config(base: &[u8], working: &[u8]) -> bool {
    match (
        serde_json::from_slice::<Value>(base),
        serde_json::from_slice::<Value>(working),
    ) {
        (Ok(base), Ok(working)) => base == working,
        _ => base == working,
    }
}

/// The directory where a config lookup from `start` begins.
fn lookup_directory(start: &Path) -> &Path {
    if start.is_file() {
        start.parent().unwrap_or(start)
    } else {
        start
    }
}

/// Like `load_config`, but the repository layer comes from `configs` (and
/// inherited user/parent configs come from the snapshot captured alongside it).
/// A `start` outside the repository resolves as `load_config` does.
pub fn load_config_at(start: &Path, configs: &CommitConfigs) -> Result<ConfigResolution> {
    if !start.starts_with(&configs.repo_root) {
        return load_config(start, None);
    }
    let (mut value, mut chain) = configs.user_layers()?;
    if let Some((label, text)) = configs.nearest(start)? {
        merge_text(&mut value, &text, &label)?;
        chain.push(label);
    } else if let Some((path, text)) = configs.parent_entry()? {
        merge_text(&mut value, &text, &path)?;
        chain.push(path);
    }
    resolve(value, chain)
}

/// The built-in defaults merged with the user config.
fn user_layers() -> Result<(Value, Vec<PathBuf>)> {
    let mut value: Value = serde_json::from_str(DEFAULTS).context("invalid embedded defaults")?;
    let mut chain = vec![PathBuf::from("<built-in>")];
    if let Some(user) = user_config_path() {
        merge_file(&mut value, &user)?;
        chain.push(user);
    }
    Ok((value, chain))
}

fn resolve(value: Value, chain: Vec<PathBuf>) -> Result<ConfigResolution> {
    let mut config: Config = serde_json::from_value(value).context("invalid configuration")?;
    config.hook.max_blocks = config.hook.max_blocks.max(1);
    Ok(ConfigResolution { config, chain })
}

fn user_config_path() -> Option<PathBuf> {
    let root = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(dirs::config_dir)?;
    user_config_in(&root)
}

fn user_config_in(root: &Path) -> Option<PathBuf> {
    let primary = root.join("talanton/config.json");
    if primary.is_file() {
        return Some(primary);
    }
    let legacy = root.join("pickcheck/config.json");
    legacy.is_file().then_some(legacy)
}

fn nearest_repo_config(start: &Path) -> Option<PathBuf> {
    let start = if start.is_file() {
        start.parent()?
    } else {
        start
    };
    start.ancestors().find_map(repo_config_in_dir)
}

fn merge_file(base: &mut Value, path: &Path) -> Result<()> {
    let text = fs::read_to_string(path)
        .with_context(|| format!("cannot read config {}", path.display()))?;
    merge_text(base, &text, path)
}

fn merge_text(base: &mut Value, text: &str, path: &Path) -> Result<()> {
    let patch: Value = serde_json::from_str(text)
        .with_context(|| format!("invalid JSON in {}", path.display()))?;
    validate_keys(&patch, path)?;
    shallow_merge(base, patch);
    Ok(())
}

fn shallow_merge(base: &mut Value, patch: Value) {
    let (Some(base), Value::Object(patch)) = (base.as_object_mut(), patch) else {
        return;
    };
    for (key, value) in patch {
        match (base.get_mut(&key), value) {
            (Some(Value::Object(current)), Value::Object(next)) => current.extend(next),
            (_, next) => {
                base.insert(key, next);
            }
        }
    }
}

fn validate_keys(value: &Value, path: &Path) -> Result<()> {
    let object = value
        .as_object()
        .ok_or_else(|| anyhow::anyhow!("config {} must be an object", path.display()))?;
    allowed(
        object,
        &["limits", "tests", "ignore", "languages", "hook"],
        "",
        path,
    )?;
    let limits = nested_keys(object, "", "limits", &Metric::ALL.map(Metric::name), path)?;
    section_values::<Option<usize>>(limits, "limits", LIMIT, path)?;
    validate_tests(object, path)?;
    let hook = nested_keys(object, "", "hook", &["max_blocks", "fail_on"], path)?;
    validate_hook(hook, path)?;
    if let Some(ignore) = object.get("ignore") {
        value_type::<Vec<String>>(ignore, "ignore", LIST, path)?;
    }
    validate_language_keys(object, path)
}

fn nested_keys<'a>(
    root: &'a Map<String, Value>,
    parent: &str,
    key: &str,
    keys: &[&str],
    path: &Path,
) -> Result<Option<&'a Map<String, Value>>> {
    let Some(value) = root.get(key) else {
        return Ok(None);
    };
    let full = if parent.is_empty() {
        key.to_string()
    } else {
        format!("{parent}.{key}")
    };
    let object = value
        .as_object()
        .ok_or_else(|| anyhow::anyhow!("{full} in {} must be an object", path.display()))?;
    allowed(object, keys, &full, path)?;
    Ok(Some(object))
}

/// Checks each value against the type its `Config` field deserializes into,
/// so a wrong type is reported with its key and file instead of after merging.
fn section_values<T: DeserializeOwned>(
    section: Option<&Map<String, Value>>,
    prefix: &str,
    expected: &str,
    path: &Path,
) -> Result<()> {
    for (key, value) in section.into_iter().flatten() {
        value_type::<T>(value, &format!("{prefix}.{key}"), expected, path)?;
    }
    Ok(())
}

fn value_type<T: DeserializeOwned>(
    value: &Value,
    key: &str,
    expected: &str,
    path: &Path,
) -> Result<()> {
    if T::deserialize(value).is_err() {
        bail!("`{key}` in {} must be {expected}", path.display());
    }
    Ok(())
}

fn validate_hook(hook: Option<&Map<String, Value>>, path: &Path) -> Result<()> {
    let Some(hook) = hook else {
        return Ok(());
    };
    if let Some(value) = hook.get("max_blocks") {
        value_type::<usize>(value, "hook.max_blocks", "a non-negative integer", path)?;
    }
    if let Some(value) = hook.get("fail_on")
        && !Vec::<Status>::deserialize(value).is_ok_and(|statuses| !statuses.is_empty())
    {
        bail!("`hook.fail_on` in {} must be {STATUSES}", path.display());
    }
    Ok(())
}

fn validate_tests(root: &Map<String, Value>, path: &Path) -> Result<()> {
    let Some(tests) = nested_keys(root, "", "tests", &["patterns", "exempt", "budget"], path)?
    else {
        return Ok(());
    };
    for key in ["patterns", "exempt"] {
        if let Some(value) = tests.get(key) {
            value_type::<Vec<String>>(value, &format!("tests.{key}"), LIST, path)?;
        }
    }
    validate_test_exempt(root, path)?;
    let budget = nested_keys(tests, "tests", "budget", &["max_ratio"], path)?;
    if let Some(value) = budget.and_then(|budget| budget.get("max_ratio"))
        && !(value.is_null() || value.as_f64().is_some_and(|ratio| ratio >= 0.0))
    {
        bail!(
            "`tests.budget.max_ratio` in {} must be a non-negative number or null",
            path.display()
        );
    }
    Ok(())
}

fn validate_test_exempt(root: &Map<String, Value>, path: &Path) -> Result<()> {
    let Some(exempt) = root
        .get("tests")
        .and_then(Value::as_object)
        .and_then(|tests| tests.get("exempt"))
        .and_then(Value::as_array)
    else {
        return Ok(());
    };
    for value in exempt {
        if value.as_str() != Some("lines") {
            bail!(
                "unsupported tests.exempt key `{}` in {}",
                value.as_str().unwrap_or("<non-string>"),
                path.display()
            );
        }
    }
    Ok(())
}

fn validate_language_keys(root: &Map<String, Value>, path: &Path) -> Result<()> {
    let Some(value) = root.get("languages") else {
        return Ok(());
    };
    let languages = value
        .as_object()
        .ok_or_else(|| anyhow::anyhow!("languages in {} must be an object", path.display()))?;
    for (name, value) in languages {
        if !crate::languages::is_known_config_name(name) {
            bail!(
                "unknown config key `languages.{name}` in {}",
                path.display()
            );
        }
        let object = value.as_object().ok_or_else(|| {
            anyhow::anyhow!("languages.{name} in {} must be an object", path.display())
        })?;
        let prefix = format!("languages.{name}");
        allowed(object, &["limits"], &prefix, path)?;
        let limits = nested_keys(
            object,
            &prefix,
            "limits",
            &Metric::ALL.map(Metric::name),
            path,
        )?;
        section_values::<Option<usize>>(limits, &format!("{prefix}.limits"), LIMIT, path)?;
    }
    Ok(())
}

fn allowed(object: &Map<String, Value>, keys: &[&str], prefix: &str, path: &Path) -> Result<()> {
    for key in object.keys() {
        if !keys.contains(&key.as_str()) {
            let full = if prefix.is_empty() {
                key.clone()
            } else {
                format!("{prefix}.{key}")
            };
            bail!("unknown config key `{full}` in {}", path.display());
        }
    }
    Ok(())
}

impl Config {
    pub fn limits_for(&self, language: &str) -> Limits {
        let Some(overrides) = self
            .languages
            .get(language)
            .and_then(|entry| entry.limits.as_ref())
        else {
            return self.limits.clone();
        };
        let mut limits = self.limits.clone();
        for metric in Metric::ALL {
            if let Some(limit) = overrides.get(metric) {
                *limits.get_mut(metric) = limit;
            }
        }
        limits
    }

    pub fn matcher(patterns: &[String]) -> Result<GlobSet> {
        let mut builder = GlobSetBuilder::new();
        for pattern in patterns {
            builder.add(Glob::new(pattern)?);
        }
        Ok(builder.build()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn globs_match_paths_built_with_native_separators() {
        let ignore = Config::matcher(&["gen/**".to_owned()]).unwrap();
        let tests =
            Config::matcher(&["**/tests/**".to_owned(), "**/*_test.go".to_owned()]).unwrap();
        let generated = Path::new("gen").join("sub").join("a.rs");
        assert!(ignore.is_match(&generated));
        assert!(!ignore.is_match(Path::new("src").join("gen.rs")));
        assert!(tests.is_match(Path::new("pkg").join("tests").join("a.js")));
        assert!(tests.is_match(Path::new("pkg").join("a_test.go")));
        assert!(!tests.is_match(Path::new("pkg").join("a.go")));
    }

    #[test]
    fn partial_top_level_objects_merge() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        fs::write(&path, r#"{"limits":{"complexity":7}}"#).unwrap();
        let resolved = load_config(dir.path(), Some(&path)).unwrap();
        assert_eq!(resolved.config.limits.complexity, Some(7));
        assert_eq!(resolved.config.limits.depth, Some(4));
    }

    #[test]
    fn partial_language_limits_inherit_global_values() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        fs::write(
            &path,
            r#"{"languages":{"rust":{"limits":{"complexity":4}}}}"#,
        )
        .unwrap();
        let config = load_config(dir.path(), Some(&path)).unwrap().config;
        let limits = config.limits_for("rust");
        assert_eq!(limits.complexity, Some(4));
        assert_eq!(limits.cognitive, Some(15));
        assert_eq!(limits.depth, Some(4));
        assert_eq!(limits.bool_ops, Some(3));
        assert_eq!(limits.widget_depth, Some(7));
    }

    #[test]
    fn readability_limits_accept_global_and_language_overrides() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        fs::write(
            &path,
            r#"{"limits":{"bool_ops":2},"languages":{"dart":{"limits":{"widget_depth":5,"cognitive":9}},"shell":{"limits":{"cognitive":12}},"kotlin":{"limits":{"cognitive":11}},"swift":{"limits":{"cognitive":10}},"java":{"limits":{"cognitive":8}},"csharp":{"limits":{"cognitive":7}},"c":{"limits":{"cognitive":6}},"cpp":{"limits":{"cognitive":5}},"ruby":{"limits":{"cognitive":4}},"php":{"limits":{"cognitive":3}}}}"#,
        )
        .unwrap();
        let config = load_config(dir.path(), Some(&path)).unwrap().config;
        assert_eq!(config.limits_for("javascript").bool_ops, Some(2));
        assert_eq!(config.limits_for("dart").bool_ops, Some(2));
        assert_eq!(config.limits_for("dart").widget_depth, Some(5));
        assert_eq!(config.limits_for("dart").cognitive, Some(9));
        for (language, cognitive) in [
            ("shell", 12),
            ("kotlin", 11),
            ("swift", 10),
            ("java", 8),
            ("csharp", 7),
            ("c", 6),
            ("cpp", 5),
            ("ruby", 4),
            ("php", 3),
        ] {
            let limits = config.limits_for(language);
            assert_eq!(limits.cognitive, Some(cognitive));
            assert_eq!(limits.bool_ops, Some(2));
        }
        assert_eq!(config.limits_for("javascript").cognitive, Some(15));
    }

    #[test]
    fn complexity_is_off_by_default_and_null_turns_limits_off() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        fs::write(&path, "{}").unwrap();
        let defaults = load_config(dir.path(), Some(&path)).unwrap().config;
        assert_eq!(defaults.limits.complexity, None);
        assert_eq!(defaults.limits.cognitive, Some(15));
        fs::write(
            &path,
            r#"{"limits":{"complexity":15,"depth":null},"languages":{"rust":{"limits":{"complexity":null}}}}"#,
        )
        .unwrap();
        let config = load_config(dir.path(), Some(&path)).unwrap().config;
        assert_eq!(config.limits_for("go").complexity, Some(15));
        assert_eq!(config.limits_for("go").depth, None);
        assert_eq!(config.limits_for("rust").complexity, None);
        assert_eq!(config.limits_for("rust").cognitive, Some(15));
    }

    #[test]
    fn test_exempt_rejects_metrics_other_than_lines() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        fs::write(&path, r#"{"tests":{"exempt":["depth"]}}"#).unwrap();
        let error = load_config(dir.path(), Some(&path))
            .unwrap_err()
            .to_string();
        assert!(error.contains("tests.exempt") && error.contains("depth"));
    }

    #[test]
    fn hook_max_blocks_is_clamped_to_one() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        fs::write(&path, r#"{"hook":{"max_blocks":0}}"#).unwrap();
        let config = load_config(dir.path(), Some(&path)).unwrap().config;
        assert_eq!(config.hook.max_blocks, 1);
    }

    #[test]
    fn unknown_nested_key_names_full_path() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        fs::write(&path, r#"{"hook":{"blocks":2}}"#).unwrap();
        let error = load_config(dir.path(), Some(&path))
            .unwrap_err()
            .to_string();
        assert!(error.contains("hook.blocks"));
    }

    #[test]
    fn unknown_language_limit_key_names_full_path() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        fs::write(
            &path,
            r#"{"languages":{"go":{"limits":{"widgetdepth":1}}}}"#,
        )
        .unwrap();
        let error = load_config(dir.path(), Some(&path))
            .unwrap_err()
            .to_string();
        assert!(error.contains("`languages.go.limits.widgetdepth`"));
    }

    #[test]
    fn unknown_language_limit_key_names_the_language_with_the_typo() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        fs::write(
            &path,
            r#"{"languages":{"go":{"limits":{"depth":3}},"rust":{"limits":{"widgetdepth":1}}}}"#,
        )
        .unwrap();
        let error = load_config(dir.path(), Some(&path))
            .unwrap_err()
            .to_string();
        assert!(error.contains("`languages.rust.limits.widgetdepth`"));
        assert!(!error.contains("languages.go"));
    }

    #[test]
    fn non_object_language_limits_names_full_path() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        fs::write(&path, r#"{"languages":{"go":{"limits":1}}}"#).unwrap();
        let error = load_config(dir.path(), Some(&path))
            .unwrap_err()
            .to_string();
        assert!(error.contains("languages.go.limits in ") && error.contains("must be an object"));
    }

    #[test]
    fn non_object_language_entry_names_config_path() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        fs::write(&path, r#"{"languages":{"go":1}}"#).unwrap();
        let error = load_config(dir.path(), Some(&path))
            .unwrap_err()
            .to_string();
        assert_eq!(
            error,
            format!("languages.go in {} must be an object", path.display())
        );
    }

    fn config_error(json: &str) -> (String, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        fs::write(&path, json).unwrap();
        let error = load_config(dir.path(), Some(&path))
            .unwrap_err()
            .to_string();
        (error, path)
    }

    #[test]
    fn string_global_limit_names_key_and_config_path() {
        let (error, path) = config_error(r#"{"limits":{"depth":"4"}}"#);
        assert_eq!(
            error,
            format!(
                "`limits.depth` in {} must be a non-negative integer or null",
                path.display()
            )
        );
    }

    #[test]
    fn string_language_limit_names_full_path() {
        let (error, path) = config_error(r#"{"languages":{"go":{"limits":{"depth":"4"}}}}"#);
        assert_eq!(
            error,
            format!(
                "`languages.go.limits.depth` in {} must be a non-negative integer or null",
                path.display()
            )
        );
    }

    #[test]
    fn float_limit_is_rejected() {
        let (error, path) = config_error(r#"{"limits":{"lines":1.5}}"#);
        assert_eq!(
            error,
            format!(
                "`limits.lines` in {} must be a non-negative integer or null",
                path.display()
            )
        );
    }

    #[test]
    fn negative_max_blocks_names_key_and_config_path() {
        let (error, path) = config_error(r#"{"hook":{"max_blocks":-1}}"#);
        assert_eq!(
            error,
            format!(
                "`hook.max_blocks` in {} must be a non-negative integer",
                path.display()
            )
        );
    }

    #[test]
    fn hook_fail_on_defaults_to_new_worsened_and_unmatched() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        fs::write(&path, r#"{"hook":{"fail_on":["unchanged","new"]}}"#).unwrap();
        let config = load_config(dir.path(), Some(&path)).unwrap().config;
        assert_eq!(config.hook.fail_on, [Status::Unchanged, Status::New]);
        assert_eq!(config.hook.max_blocks, 3);
        fs::write(&path, "{}").unwrap();
        let defaults = load_config(dir.path(), Some(&path)).unwrap().config;
        assert_eq!(
            defaults.hook.fail_on,
            [Status::New, Status::Worsened, Status::Unmatched]
        );
    }

    #[test]
    fn bad_hook_fail_on_names_key_and_config_path() {
        for json in [
            r#"{"hook":{"fail_on":["new","fixed"]}}"#,
            r#"{"hook":{"fail_on":"new"}}"#,
            r#"{"hook":{"fail_on":[]}}"#,
        ] {
            let (error, path) = config_error(json);
            assert_eq!(
                error,
                format!(
                    "`hook.fail_on` in {} must be a non-empty list of new, worsened, unmatched, improved, or unchanged",
                    path.display()
                ),
                "{json}"
            );
        }
    }

    #[test]
    fn string_ignore_is_rejected_as_non_list() {
        let (error, path) = config_error(r#"{"ignore":"dist/**"}"#);
        assert_eq!(
            error,
            format!("`ignore` in {} must be a list of strings", path.display())
        );
    }

    #[test]
    fn non_string_test_pattern_is_rejected() {
        let (error, path) = config_error(r#"{"tests":{"patterns":["a",1]}}"#);
        assert_eq!(
            error,
            format!(
                "`tests.patterns` in {} must be a list of strings",
                path.display()
            )
        );
    }

    #[test]
    fn string_test_exempt_is_rejected_as_non_list() {
        let (error, path) = config_error(r#"{"tests":{"exempt":"lines"}}"#);
        assert_eq!(
            error,
            format!(
                "`tests.exempt` in {} must be a list of strings",
                path.display()
            )
        );
    }

    #[test]
    fn non_string_test_exempt_entry_gets_list_message() {
        let (error, path) = config_error(r#"{"tests":{"exempt":["lines",1]}}"#);
        assert_eq!(
            error,
            format!(
                "`tests.exempt` in {} must be a list of strings",
                path.display()
            )
        );
    }

    #[test]
    fn null_limits_still_load() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        fs::write(
            &path,
            r#"{"limits":{"depth":null},"languages":{"go":{"limits":{"lines":null}}}}"#,
        )
        .unwrap();
        let config = load_config(dir.path(), Some(&path)).unwrap().config;
        assert_eq!(config.limits.depth, None);
        assert_eq!(config.limits_for("go").lines, None);
    }

    #[test]
    fn unknown_language_names_config_path() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        fs::write(&path, r#"{"languages":{"cobol":1}}"#).unwrap();
        let error = load_config(dir.path(), Some(&path))
            .unwrap_err()
            .to_string();
        assert_eq!(
            error,
            format!("unknown config key `languages.cobol` in {}", path.display())
        );
    }

    fn git(cwd: &Path, args: &[&str]) -> String {
        let output = std::process::Command::new("git")
            .current_dir(cwd)
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success(), "git {args:?}");
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    }

    #[test]
    fn repo_config_at_a_commit_ignores_working_tree_edits() {
        let dir = tempfile::tempdir().unwrap();
        let root = crate::physical(dir.path());
        let package = root.join("pkg");
        fs::create_dir(&package).unwrap();
        fs::write(root.join(REPO_CONFIG), r#"{"limits":{"depth":2}}"#).unwrap();
        fs::write(package.join(REPO_CONFIG), r#"{"limits":{"params":1}}"#).unwrap();
        git(&root, &["init", "-q"]);
        git(&root, &["config", "user.email", "test@example.com"]);
        git(&root, &["config", "user.name", "Test"]);
        git(&root, &["add", "."]);
        git(&root, &["commit", "-qm", "initial"]);
        let commit = git(&root, &["rev-parse", "HEAD"]);
        fs::write(root.join(REPO_CONFIG), r#"{"limits":{"depth":null}}"#).unwrap();
        fs::remove_file(package.join(REPO_CONFIG)).unwrap();

        let starts = [root.clone(), package.join("a.js")];
        let configs = CommitConfigs::read(&root, &commit, &starts).unwrap();
        assert!(configs.differs_from_working_tree());
        let top = load_config_at(&root, &configs).unwrap();
        assert_eq!(top.config.limits.depth, Some(2));
        assert_eq!(
            top.chain.last().unwrap(),
            &PathBuf::from(format!("{commit}:{REPO_CONFIG}"))
        );
        let nested = load_config_at(&package.join("a.js"), &configs).unwrap();
        assert_eq!(nested.config.limits.params, Some(1));
        assert_eq!(nested.config.limits.depth, Some(4));
        assert_eq!(load_config(&root, None).unwrap().config.limits.depth, None);

        fs::write(root.join(REPO_CONFIG), "{").unwrap();
        git(&root, &["commit", "-qam", "broken"]);
        let broken = git(&root, &["rev-parse", "HEAD"]);
        let configs = CommitConfigs::read(&root, &broken, &starts).unwrap();
        assert!(!configs.differs_from_working_tree());
        let error = load_config_at(&root, &configs).unwrap_err();
        assert_eq!(
            error.to_string(),
            format!("invalid JSON in {broken}:{REPO_CONFIG}")
        );
    }

    #[test]
    fn config_cache_reuses_resolved_configs_across_directories_and_commits() {
        let dir = tempfile::tempdir().unwrap();
        let root = crate::physical(dir.path());
        let nested = root.join("packages").join("sub");
        let deep = nested.join("src");
        let sibling = root.join("other");
        fs::create_dir_all(&deep).unwrap();
        fs::create_dir_all(&sibling).unwrap();
        fs::write(root.join(REPO_CONFIG), r#"{"limits":{"depth":2}}"#).unwrap();
        fs::write(nested.join(REPO_CONFIG), r#"{"limits":{"params":1}}"#).unwrap();

        let mut cache = ConfigCache::new(None, None).unwrap();
        let deep_a = cache.for_path(&deep.join("a.rs"), true).unwrap();
        let deep_b = cache.for_path(&deep.join("b.rs"), true).unwrap();
        let nested_cfg = cache.for_dir(&nested).unwrap();
        assert!(Arc::ptr_eq(&deep_a, &deep_b));
        assert!(Arc::ptr_eq(&deep_a, &nested_cfg));
        assert_eq!(deep_a.config.limits.params, Some(1));

        let root_cfg = cache.for_dir(&root).unwrap();
        let sibling_cfg = cache.for_path(&sibling.join("c.rs"), true).unwrap();
        assert!(Arc::ptr_eq(&root_cfg, &sibling_cfg));
        assert_eq!(root_cfg.config.limits.depth, Some(2));

        let explicit_path = root.join("custom.json");
        fs::write(&explicit_path, r#"{"limits":{"lines":42}}"#).unwrap();
        let mut explicit = ConfigCache::new(Some(&explicit_path), None).unwrap();
        let e1 = explicit.for_dir(&root).unwrap();
        let e2 = explicit.for_path(&deep.join("a.rs"), true).unwrap();
        assert!(Arc::ptr_eq(&e1, &e2));
        assert_eq!(e1.config.limits.lines, Some(42));

        git(&root, &["init", "-q"]);
        git(&root, &["config", "user.email", "test@example.com"]);
        git(&root, &["config", "user.name", "Test"]);
        git(&root, &["add", "."]);
        git(&root, &["commit", "-qm", "initial"]);
        let commit = git(&root, &["rev-parse", "HEAD"]);
        fs::write(root.join(REPO_CONFIG), r#"{"limits":{"depth":9}}"#).unwrap();

        let starts = [root.clone(), deep.join("a.rs")];
        let commit_configs = CommitConfigs::read(&root, &commit, &starts).unwrap();
        let mut commit_cache = ConfigCache::new(None, Some(&commit_configs)).unwrap();
        let c_root = commit_cache.for_dir(&root).unwrap();
        let c_deep = commit_cache.for_path(&deep.join("a.rs"), true).unwrap();
        let c_deep_again = commit_cache.for_path(&deep.join("b.rs"), true).unwrap();
        assert_eq!(c_root.config.limits.depth, Some(2));
        assert_eq!(c_deep.config.limits.params, Some(1));
        assert!(Arc::ptr_eq(&c_deep, &c_deep_again));

        let outside = tempfile::tempdir().unwrap();
        let outside_cfg = commit_cache.for_dir(outside.path()).unwrap();
        assert_eq!(outside_cfg.config.limits.depth, Some(4));

        // Working-tree snapshot keeps the bytes captured when `read` ran,
        // even if `.pickcheck.json` is rewritten on disk afterward.
        let working_snapshot = commit_configs.working_snapshot();
        assert!(working_snapshot.is_working_snapshot());
        assert_eq!(working_snapshot.commit(), "");
        fs::write(root.join(REPO_CONFIG), r#"{"limits":{"depth":99}}"#).unwrap();
        let resolved = load_config_at(&root, &working_snapshot).unwrap();
        assert_eq!(resolved.config.limits.depth, Some(9));
    }

    #[test]
    fn commit_configs_snapshots_inherited_parent_config() {
        let git = |cwd: &Path, args: &[&str]| {
            let output = std::process::Command::new("git")
                .current_dir(cwd)
                .args(args)
                .output()
                .unwrap();
            assert!(output.status.success(), "git {args:?}");
            String::from_utf8(output.stdout).unwrap().trim().to_owned()
        };
        let parent_dir = tempfile::tempdir().unwrap();
        let parent_root = crate::physical(parent_dir.path());
        fs::write(parent_root.join(REPO_CONFIG), r#"{"limits":{"params":6}}"#).unwrap();
        let child_repo = parent_root.join("repo");
        fs::create_dir(&child_repo).unwrap();
        fs::write(child_repo.join("a.js"), "function f() {}\n").unwrap();
        git(&child_repo, &["init", "-q"]);
        git(&child_repo, &["config", "user.email", "test@example.com"]);
        git(&child_repo, &["config", "user.name", "Test"]);
        git(&child_repo, &["add", "."]);
        git(&child_repo, &["commit", "-qm", "initial"]);
        let child_commit = git(&child_repo, &["rev-parse", "HEAD"]);
        let child_configs = CommitConfigs::read(
            &child_repo,
            &child_commit,
            std::slice::from_ref(&child_repo),
        )
        .unwrap();
        let child_working = child_configs.working_snapshot();
        fs::write(parent_root.join(REPO_CONFIG), r#"{"limits":{"params":20}}"#).unwrap();
        assert_eq!(
            load_config_at(&child_repo, &child_configs)
                .unwrap()
                .config
                .limits
                .params,
            Some(6)
        );
        assert_eq!(
            load_config_at(&child_repo, &child_working)
                .unwrap()
                .config
                .limits
                .params,
            Some(6)
        );
        let mut child_cache = ConfigCache::new(None, Some(&child_working)).unwrap();
        assert_eq!(
            child_cache.for_dir(&child_repo).unwrap().config.limits.params,
            Some(6)
        );
    }

    #[test]
    fn unknown_top_level_limit_key_has_no_language_path() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        fs::write(&path, r#"{"limits":{"widgetdepth":1}}"#).unwrap();
        let error = load_config(dir.path(), Some(&path))
            .unwrap_err()
            .to_string();
        assert!(error.contains("key `limits.widgetdepth`"));
    }

    #[test]
    fn repo_and_user_configs_prefer_talanton_with_legacy_pickcheck_fallback() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        assert!(is_repo_config_name(std::ffi::OsStr::new(".talanton.json")));
        assert!(is_repo_config_name(std::ffi::OsStr::new(".pickcheck.json")));
        assert!(!is_repo_config_name(std::ffi::OsStr::new("other.json")));

        // User config: fallback to pickcheck/config.json, then talanton/config.json wins.
        assert!(user_config_in(root).is_none());
        let legacy_user = root.join("pickcheck/config.json");
        fs::create_dir_all(legacy_user.parent().unwrap()).unwrap();
        fs::write(&legacy_user, "{}").unwrap();
        assert_eq!(user_config_in(root), Some(legacy_user));
        let talanton_user = root.join("talanton/config.json");
        fs::create_dir_all(talanton_user.parent().unwrap()).unwrap();
        fs::write(&talanton_user, "{}").unwrap();
        assert_eq!(user_config_in(root), Some(talanton_user));

        // Repo config: fallback to .pickcheck.json, then .talanton.json wins with dual note.
        let repo = root.join("repo");
        fs::create_dir_all(&repo).unwrap();
        fs::write(repo.join(LEGACY_REPO_CONFIG), r#"{"limits":{"depth":2}}"#).unwrap();
        assert_eq!(load_config(&repo, None).unwrap().config.limits.depth, Some(2));
        fs::write(repo.join(REPO_CONFIG), r#"{"limits":{"depth":5}}"#).unwrap();
        assert_eq!(load_config(&repo, None).unwrap().config.limits.depth, Some(5));
        let mut cache = ConfigCache::new(None, None).unwrap();
        assert_eq!(cache.for_dir(&repo).unwrap().config.limits.depth, Some(5));
        assert_eq!(cache.dual_config_notes().len(), 1);
    }

    #[test]
    fn commit_configs_detect_switching_from_legacy_pickcheck_to_talanton() {
        let dir = tempfile::tempdir().unwrap();
        let root = crate::physical(dir.path());
        fs::write(root.join(LEGACY_REPO_CONFIG), r#"{"limits":{"depth":1}}"#).unwrap();
        git(&root, &["init", "-q"]);
        git(&root, &["config", "user.email", "test@example.com"]);
        git(&root, &["config", "user.name", "Test"]);
        git(&root, &["add", "."]);
        git(&root, &["commit", "-qm", "initial"]);
        let base = git(&root, &["rev-parse", "HEAD"]);

        fs::write(root.join(REPO_CONFIG), r#"{"limits":{"depth":9}}"#).unwrap();
        let configs = CommitConfigs::read(&root, &base, std::slice::from_ref(&root)).unwrap();
        assert!(configs.differs_from_working_tree());
        assert_eq!(configs.changed_config_name(), Some(REPO_CONFIG));
        assert_eq!(load_config_at(&root, &configs).unwrap().config.limits.depth, Some(1));
        assert_eq!(
            load_config_at(&root, &configs.working_snapshot())
                .unwrap()
                .config
                .limits
                .depth,
            Some(9)
        );
    }
}
