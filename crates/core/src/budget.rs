//! The test budget: how many test lines a scope holds per source line, and
//! whether that stays under the ceiling a repository sets.

use std::{cmp::Ordering, fs, path::Path, path::PathBuf};

use anyhow::{Context, Result, bail};
use globset::GlobSet;
use serde::Serialize;

use crate::{
    Config, Language,
    diff::{
        TreeFile, files_at, gitlinks, has_head, merge_base, physical, repository_root, tree_files,
    },
    load_config,
    scan::{collect_files, nearest_project_root, relative, resolve_path, run_parallel},
};

/// Line and file counts of one revision of a scope.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BudgetSize {
    pub source_lines: u64,
    pub test_lines: u64,
    pub source_files: usize,
    pub test_files: usize,
}

impl BudgetSize {
    /// `test_lines / source_lines`, or `None` without source lines.
    pub fn ratio(&self) -> Option<f64> {
        (self.source_lines > 0).then(|| self.test_lines as f64 / self.source_lines as f64)
    }

    /// Whether the ratio is strictly above `max_ratio`. Without source lines,
    /// any test line is above. The division is compared, not the product: a
    /// ratio that equals a decimal ceiling such as 29/100 against 0.29 gives
    /// the same float as the ceiling, while `0.29 * 100.0` is below 29.
    pub fn above(&self, max_ratio: f64) -> bool {
        match self.ratio() {
            Some(ratio) => ratio > max_ratio,
            None => self.test_lines > 0,
        }
    }

    /// Compares the exact ratios, where test lines without source lines are
    /// higher than any ratio.
    fn cmp_ratio(&self, other: &Self) -> Ordering {
        let left = u128::from(self.test_lines) * u128::from(other.source_lines);
        let right = u128::from(other.test_lines) * u128::from(self.source_lines);
        left.cmp(&right)
    }

    fn add(&mut self, test: bool, lines: u64) {
        if test {
            self.test_lines += lines;
            self.test_files += 1;
        } else {
            self.source_lines += lines;
            self.source_files += 1;
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum BudgetStatus {
    /// At or below the ceiling, or no ceiling.
    Ok,
    /// Above the ceiling, without a base.
    Over,
    New,
    Worsened,
    Improved,
    Unchanged,
}

impl BudgetStatus {
    /// The statuses a base comparison can fail on.
    pub const COMPARED: [Self; 4] = [Self::New, Self::Worsened, Self::Improved, Self::Unchanged];

    pub fn parse(name: &str) -> Option<Self> {
        Self::COMPARED
            .into_iter()
            .find(|status| status.name() == name)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Over => "over",
            Self::New => "new",
            Self::Worsened => "worsened",
            Self::Improved => "improved",
            Self::Unchanged => "unchanged",
        }
    }
}

pub struct BudgetOptions<'a> {
    pub cwd: &'a Path,
    /// The scope directory; the repository root, or `cwd` outside Git, when
    /// `None`.
    pub path: Option<&'a Path>,
    pub explicit_config: Option<&'a Path>,
    /// The ref whose merge base with `HEAD` is measured too.
    pub base: Option<&'a str>,
}

#[derive(Clone, Debug)]
pub struct BudgetReport {
    /// The scope relative to the cwd.
    pub scope: PathBuf,
    pub current: BudgetSize,
    /// The merge base commit and its size, with `--base`.
    pub base: Option<(String, BudgetSize)>,
    pub max_ratio: Option<f64>,
    pub status: BudgetStatus,
}

/// What counts in one scope: supported languages outside `ignore`, split by
/// `tests.patterns`, on paths relative to `match_base`.
struct Classifier {
    match_base: PathBuf,
    ignore: GlobSet,
    tests: GlobSet,
}

impl Classifier {
    /// `Some(true)` for a test file, `Some(false)` for a source file, `None`
    /// when the file does not count.
    fn classify(&self, path: &Path) -> Option<bool> {
        let matched = relative(&self.match_base, path);
        if self.ignore.is_match(&matched) || Language::from_path(path).is_none() {
            return None;
        }
        Some(self.tests.is_match(&matched))
    }
}

/// Measures the test budget of one directory, and with `base` of the same
/// directory at the merge base.
///
/// # Errors
///
/// Fails on a bad config, a scope that is not a directory, an unreadable
/// file, or a Git failure, including a base that names no commit.
pub fn measure_budget(options: &BudgetOptions<'_>) -> Result<BudgetReport> {
    let cwd = physical(options.cwd);
    let scope = match options.path {
        Some(path) => resolve_path(&cwd, path),
        None => repository_root(&cwd)?.unwrap_or_else(|| cwd.clone()),
    };
    if !scope.is_dir() {
        bail!("tests needs a directory, not {}", scope.display());
    }
    let repo_root = repository_root(&scope)?;
    let config = load_config(&scope, options.explicit_config)?.config;
    let classifier = Classifier {
        match_base: repo_root
            .clone()
            .or_else(|| nearest_project_root(&scope))
            .unwrap_or_else(|| scope.clone()),
        ignore: Config::matcher(&config.ignore)?,
        tests: Config::matcher(&config.tests.patterns)?,
    };
    let submodules = match &repo_root {
        Some(root) => gitlinks(root)?,
        None => Vec::new(),
    };
    let current = working_size(&scope, &classifier, &submodules)?;
    let base = match options.base {
        Some(base) => Some(base_size(repo_root.as_deref(), &scope, base, &classifier)?),
        None => None,
    };
    let max_ratio = config.tests.budget.max_ratio;
    let scope = relative(&cwd, &scope);
    Ok(BudgetReport {
        scope: if scope.as_os_str().is_empty() {
            PathBuf::from(".")
        } else {
            scope
        },
        current,
        status: status(&current, base.as_ref().map(|(_, size)| size), max_ratio),
        base,
        max_ratio,
    })
}

/// The size of the scope in the working tree. The walk does not enter
/// `submodules`, as the base tree leaves them out.
fn working_size(
    scope: &Path,
    classifier: &Classifier,
    submodules: &[PathBuf],
) -> Result<BudgetSize> {
    let mut size = BudgetSize::default();
    // A scope at or below a submodule path holds no file of this repository,
    // whether the submodule is checked out or not.
    if submodules.iter().any(|dir| scope.starts_with(dir)) {
        return Ok(size);
    }
    let roots = [scope.to_path_buf()];
    let work: Vec<(PathBuf, bool)> =
        collect_files(&roots, &classifier.match_base, &classifier.ignore, submodules)?
            .into_iter()
            .filter_map(|file| classifier.classify(&file.path).map(|test| (file.path, test)))
            .collect();
    for (test, lines) in run_parallel(&work, None, |(path, test)| {
        let bytes = fs::read(path).with_context(|| format!("cannot read {}", path.display()))?;
        Ok((*test, counted_lines(&bytes)))
    })? {
        size.add(test, lines);
    }
    Ok(size)
}

/// The size of the scope in the tree of the merge base of `base` and `HEAD`.
fn base_size(
    repo_root: Option<&Path>,
    scope: &Path,
    base: &str,
    classifier: &Classifier,
) -> Result<(String, BudgetSize)> {
    let Some(repo_root) = repo_root.filter(|root| has_head(root)) else {
        bail!("--base requires a Git repository with HEAD; run from a repository or omit --base");
    };
    let commit = merge_base(repo_root, base)?;
    let dir = scope.strip_prefix(repo_root).unwrap_or(Path::new(""));
    let paths = tree_files(repo_root, &commit, dir)?
        .into_iter()
        .filter_map(|path| {
            let test = classifier.classify(&repo_root.join(&path))?;
            Some((path, test))
        })
        .collect::<Vec<_>>();
    let names = paths
        .iter()
        .map(|(path, _)| path.clone())
        .collect::<Vec<_>>();
    let mut size = BudgetSize::default();
    for ((_, test), file) in paths.iter().zip(files_at(repo_root, &commit, &names)?) {
        if let TreeFile::Content(bytes) = file {
            size.add(*test, counted_lines(&bytes));
        }
    }
    Ok((commit, size))
}

/// Lines with at least one non-whitespace character.
fn counted_lines(bytes: &[u8]) -> u64 {
    String::from_utf8_lossy(bytes)
        .lines()
        .filter(|line| !line.trim().is_empty())
        .count() as u64
}

fn status(current: &BudgetSize, base: Option<&BudgetSize>, max: Option<f64>) -> BudgetStatus {
    let Some(max) = max.filter(|max| current.above(*max)) else {
        return BudgetStatus::Ok;
    };
    let Some(base) = base else {
        return BudgetStatus::Over;
    };
    if !base.above(max) {
        return BudgetStatus::New;
    }
    match current.cmp_ratio(base) {
        Ordering::Greater => BudgetStatus::Worsened,
        Ordering::Less => BudgetStatus::Improved,
        Ordering::Equal => BudgetStatus::Unchanged,
    }
}
