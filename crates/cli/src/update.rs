//! New releases: a notice at most once a day, and `pickcheck update`.
//!
//! PickCheck never replaces itself without that command. A release counts only
//! when the manifest `update.json` of the latest GitHub release has a minisign
//! signature from the built-in key. Requests carry a user agent and nothing
//! else.

mod install;
mod net;

use std::{
    collections::HashMap,
    env,
    ffi::OsStr,
    fs,
    io::{self, Write as _},
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use anyhow::{Context as _, Result, anyhow, bail};
use minisign_verify::{PublicKey, Signature};
use semver::Version;
use serde::{Deserialize, Serialize};

const MANIFEST_URL: &str =
    "https://github.com/pickforge/pickcheck/releases/latest/download/update.json";
const DOWNLOAD_URL: &str = "https://github.com/pickforge/pickcheck/releases/download";
/// The release workflow signs `update.json` with the matching secret key.
const PUBLIC_KEY: &str = "RWRnkKBrTv0B72xZ3csjZm6Lay5p+GIJInAMGP5zE4U51qZ6e2yJBEfT";

pub const NO_CHECK_VAR: &str = "TALANTON_NO_UPDATE_CHECK";
pub const LEGACY_NO_CHECK_VAR: &str = "PICKCHECK_NO_UPDATE_CHECK";
const STATE_FILE: &str = "update-check.json";
/// Held while one process installs an update. The file is next to the binary,
/// so the lock covers every user and every state directory.
const UPDATE_LOCK: &str = ".talanton-update.lock";
const DAY: u64 = 24 * 60 * 60;

/// The daily check runs at the end of another command, so it gives up fast.
const NOTICE_TIMEOUT: Duration = Duration::from_secs(3);
const CONCURRENT_NOTICE_WAIT: Duration = Duration::from_millis(500);
const LOCK_POLL_INTERVAL: Duration = Duration::from_millis(20);
const MANIFEST_TIMEOUT: Duration = Duration::from_secs(30);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(10 * 60);
const MAX_MANIFEST_BYTES: u64 = 64 * 1024;
const MAX_SIGNATURE_BYTES: u64 = 4 * 1024;
const MAX_ASSET_BYTES: u64 = 64 * 1024 * 1024;

fn from_source_message(program: &str) -> String {
    format!(
        "this {program} was built from source and does not update itself; \
         build the new version or install a release"
    )
}

/// Downloads at most `limit` bytes from a URL within a timeout.
type Fetch<'a> = dyn Fn(&str, u64, Duration) -> Result<Vec<u8>> + 'a;

/// What an update depends on. Tests replace every part.
struct Context<'a> {
    fetch: &'a Fetch<'a>,
    key: &'a str,
    current: Version,
    /// The invoked CLI binary name (`talanton` or compatibility alias `pickcheck`).
    program: &'static str,
    /// The release workflow builds with `TALANTON_RELEASE=1`. Any other
    /// binary was built from source and never replaces itself.
    release: bool,
    /// The Rust target of this binary, which names its release archive.
    target: &'a str,
    manifest_timeout: Duration,
}

impl Context<'static> {
    fn real(manifest_timeout: Duration, program: &'static str) -> Self {
        Self {
            fetch: &net::fetch,
            key: PUBLIC_KEY,
            current: current_version(),
            program,
            release: option_env!("TALANTON_RELEASE") == Some("1")
                || option_env!("PICKCHECK_RELEASE") == Some("1"),
            target: env!("TALANTON_TARGET"),
            manifest_timeout,
        }
    }
}

fn current_version() -> Version {
    Version::parse(env!("CARGO_PKG_VERSION")).expect("the package version is semver")
}

#[derive(Debug, Deserialize)]
struct Manifest {
    version: String,
    #[serde(default)]
    expires: Option<u64>,
    assets: HashMap<String, Asset>,
}

#[derive(Debug, Clone, Deserialize)]
struct Asset {
    size: u64,
    sha256: String,
}

/// A newer release from a verified manifest.
#[derive(Debug)]
struct Release {
    version: Version,
    /// The archive name of this platform.
    name: String,
    asset: Asset,
}

/// `talanton update` / `pickcheck update` and `--check`.
pub fn command(check_only: bool, program: &'static str) -> Result<u8> {
    let context = Context::real(MANIFEST_TIMEOUT, program);
    let line = if check_only {
        let found = latest(&context, &context.current, now())?;
        remember(found.as_ref().map(|release| &release.version));
        check_line(context.program, &context.current, found.as_ref())
    } else {
        if !context.release {
            bail!("{}", from_source_message(context.program));
        }
        let binary = install::current_binary()?;
        let lock = binary.with_file_name(UPDATE_LOCK);
        let outcome = install::install(&context, &binary, &lock)?;
        remember(None);
        outcome.line(context.program)
    };
    println!("{line}");
    Ok(0)
}

fn check_line(program: &str, current: &Version, found: Option<&Release>) -> String {
    match found {
        Some(release) => available(program, &release.version, current),
        None => format!("{program} {current} is up to date"),
    }
}

fn available(program: &str, version: &Version, current: &Version) -> String {
    format!("{program} {version} is available (this is {current}); run '{program} update'")
}

/// Records the answer of an explicit check or update, so the daily check does
/// not repeat it. A state directory that cannot be written is ignored.
fn remember(latest: Option<&Version>) {
    if let Ok(path) = state_path() {
        remember_at(&path, latest, now());
    }
}

fn remember_at(path: &Path, latest: Option<&Version>, now: u64) {
    // A daily lookup that runs now would write its own answer over this one.
    let Ok(Some(_lock)) = lock(&path.with_extension("lock")) else {
        return;
    };
    let mut state = State::load(path);
    state.checked_at = now;
    state.failed = false;
    state.latest = latest.map(Version::to_string);
    if latest.is_some() {
        // The command just told the user, so the daily notice waits a day.
        state.noticed_at = now;
    }
    let _ = state.save(path);
}

/// An exclusive lock on a file, held until it is dropped. The system also
/// releases it when the process ends, so a crash leaves no stale lock.
struct Lock(fs::File);

impl Drop for Lock {
    fn drop(&mut self) {
        // Closing the file is not enough: a child process that was forked a
        // moment ago can still hold a copy of it.
        let _ = self.0.unlock();
    }
}

/// Takes the lock on `path`. `None` means another process holds it.
fn lock(path: &Path) -> io::Result<Option<Lock>> {
    // An existing file is opened for reading only. A lock does not need more,
    // and the file may belong to another user, such as root after `sudo`.
    let file = match fs::File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            if let Some(dir) = path.parent() {
                fs::create_dir_all(dir)?;
            }
            fs::OpenOptions::new()
                .create(true)
                .truncate(false)
                .write(true)
                .open(path)?
        }
        Err(error) => return Err(error),
    };
    match file.try_lock() {
        Ok(()) => Ok(Some(Lock(file))),
        Err(fs::TryLockError::WouldBlock) => Ok(None),
        Err(fs::TryLockError::Error(error)) => Err(error),
    }
}

/// Takes the lock on `path`, waiting up to `wait` when another process holds it.
fn lock_wait(path: &Path, wait: Duration) -> io::Result<Option<Lock>> {
    if let Some(guard) = lock(path)? {
        return Ok(Some(guard));
    }
    if wait.is_zero() {
        return Ok(None);
    }
    let deadline = Instant::now() + wait;
    while Instant::now() < deadline {
        std::thread::sleep(LOCK_POLL_INTERVAL.min(deadline.saturating_duration_since(Instant::now())));
        if let Some(guard) = lock(path)? {
            return Ok(Some(guard));
        }
    }
    Ok(None)
}

fn state_path() -> Result<PathBuf> {
    Ok(crate::hooks::state_dir()?.join(STATE_FILE))
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

/// Runs after a command other than `hook` and `update`. Looks for a newer
/// release at most once in 24 hours and tells the user at most once in 24
/// hours, on stderr. `show` is false when stderr must stay quiet. Every
/// failure is silent: an update notice never changes a command's result.
fn opt_out_env() -> Option<std::ffi::OsString> {
    env::var_os(NO_CHECK_VAR)
        .filter(|value| !value.is_empty())
        .or_else(|| env::var_os(LEGACY_NO_CHECK_VAR))
}

pub fn after_command(show: bool, program: &'static str) {
    let context = Context::real(NOTICE_TIMEOUT, program);
    if !checks_enabled(&context, env::var_os("CI"), opt_out_env()) {
        return;
    }
    let Ok(path) = state_path() else { return };
    if let Some(line) = daily_notice(&context, &path, now(), show) {
        // Not `eprintln!`, which ends the process when stderr is closed.
        let _ = writeln!(io::stderr(), "note: {line}");
    }
}

/// Only release builds check, never in CI, and never when the user opted out.
fn checks_enabled(
    context: &Context<'_>,
    ci: Option<impl AsRef<OsStr>>,
    opt_out: Option<impl AsRef<OsStr>>,
) -> bool {
    context.release && !is_set(ci.as_ref()) && !is_set(opt_out.as_ref())
}

/// A variable counts as set with any value but the empty one. `0` and `false`
/// also turn the check off: a doubtful value must not cause a request.
fn is_set(value: Option<&impl AsRef<OsStr>>) -> bool {
    value.is_some_and(|value| !value.as_ref().is_empty())
}

#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct State {
    /// Unix seconds of the last check for a release.
    checked_at: u64,
    /// The newer version found by the last check.
    latest: Option<String>,
    /// Unix seconds of the last notice.
    noticed_at: u64,
    /// The last check got no answer, so `latest` is from an earlier one.
    failed: bool,
}

impl State {
    /// A missing or unreadable file is an empty state.
    fn load(path: &Path) -> Self {
        fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    fn save(&self, path: &Path) -> Result<()> {
        let dir = path.parent().context("state file has no directory")?;
        fs::create_dir_all(dir)?;
        let temp = dir.join(format!(".{STATE_FILE}.{}", std::process::id()));
        fs::write(&temp, serde_json::to_vec(self)?)?;
        fs::rename(&temp, path).inspect_err(|_| {
            let _ = fs::remove_file(&temp);
        })?;
        Ok(())
    }
}

/// True when `then` is at least a day before `now`, or lies in the future.
fn day_passed(then: u64, now: u64) -> bool {
    then > now || now - then >= DAY
}

fn daily_notice(context: &Context<'_>, path: &Path, now: u64, show: bool) -> Option<String> {
    let wait = if show {
        CONCURRENT_NOTICE_WAIT
    } else {
        Duration::ZERO
    };
    daily_notice_with_wait(context, path, now, show, wait)
}

fn daily_notice_with_wait(
    context: &Context<'_>,
    path: &Path,
    now: u64,
    show: bool,
    wait: Duration,
) -> Option<String> {
    // Commands that run at the same time share one lookup. A text command waits
    // briefly for a concurrent lookup so its notice is not delayed to the next run.
    let _lock = lock_wait(&path.with_extension("lock"), wait).ok().flatten()?;
    let mut state = State::load(path);
    if day_passed(state.checked_at, now) {
        state.checked_at = now;
        // The time is saved first. Without a writable state there is no
        // check, so a failure here never causes a request on every run.
        state.save(path).ok()?;
        let found = latest(context, &context.current, now);
        state.failed = found.is_err();
        if let Ok(found) = found {
            state.latest = found.map(|release| release.version.to_string());
        }
        let _ = state.save(path);
    }
    let version = state
        .latest
        .as_deref()
        .and_then(|text| Version::parse(text).ok())
        .filter(|version| is_newer(version, &context.current))?;
    if !show || !day_passed(state.noticed_at, now) {
        return None;
    }
    state.noticed_at = now;
    let _ = state.save(path);
    Some(available(context.program, &version, &context.current))
}

/// The update line of `talanton doctor` / `pickcheck doctor`. It reads the saved state only.
pub fn doctor_line(program: &'static str) -> String {
    let context = Context::real(NOTICE_TIMEOUT, program);
    let enabled = checks_enabled(&context, env::var_os("CI"), opt_out_env());
    let state = state_path()
        .map(|path| State::load(&path))
        .unwrap_or_default();
    status(&context, enabled, &state)
}

fn status(context: &Context<'_>, enabled: bool, state: &State) -> String {
    if !context.release {
        return "built from source, no update check".into();
    }
    let newer = state
        .latest
        .as_deref()
        .and_then(|text| Version::parse(text).ok())
        .filter(|version| is_newer(version, &context.current));
    match newer {
        Some(version) => available(context.program, &version, &context.current),
        None if !enabled => format!("check is off ({NO_CHECK_VAR} or CI)"),
        None if state.checked_at == 0 => "not checked yet".into(),
        None if state.failed => "the last check got no answer".into(),
        None => "up to date at the last check".into(),
    }
}

/// The latest release when it is newer than `current` and has a build for
/// this platform. When the manifest carries a signed `expires` timestamp, the
/// signature and expiry are checked even when `version` is not newer, so an
/// expired manifest cannot hide a newer release.
fn latest(context: &Context<'_>, current: &Version, now: u64) -> Result<Option<Release>> {
    let timeout = context.manifest_timeout;
    let bytes = (context.fetch)(MANIFEST_URL, MAX_MANIFEST_BYTES, timeout)?;
    let manifest: Manifest =
        serde_json::from_slice(&bytes).context("unreadable update manifest")?;
    let version = Version::parse(&manifest.version).context("invalid version in the manifest")?;
    let newer = is_newer(&version, current);
    if !newer && manifest.expires.is_none() {
        return Ok(None);
    }
    let signature = (context.fetch)(&signature_url(&version), MAX_SIGNATURE_BYTES, timeout)?;
    verify(&bytes, &signature, context.key)?;
    if let Some(expires) = manifest.expires
        && now > expires
    {
        bail!("the update manifest has expired");
    }
    if !newer {
        return Ok(None);
    }
    let (name, asset) = select_asset(&manifest, &version, context.target)?;
    if asset.size > MAX_ASSET_BYTES {
        bail!("the build in release {version} is too large");
    }
    Ok(Some(Release {
        version,
        name,
        asset,
    }))
}

fn select_asset(manifest: &Manifest, version: &Version, target: &str) -> Result<(String, Asset)> {
    let primary = archive_name(target);
    if let Some(asset) = manifest.assets.get(&primary) {
        return Ok((primary, asset.clone()));
    }
    let legacy = legacy_archive_name(target);
    if let Some(asset) = manifest.assets.get(&legacy) {
        return Ok((legacy, asset.clone()));
    }
    bail!("release {version} has no build for {target}")
}

/// The signature of the release that the manifest names, by its tag. Read
/// through "latest", it could belong to a release published a moment later.
fn signature_url(version: &Version) -> String {
    format!("{DOWNLOAD_URL}/v{version}/update.json.minisig")
}

fn archive_name(target: &str) -> String {
    let extension = if target.contains("windows") {
        "zip"
    } else {
        "tar.xz"
    };
    format!("pickforge-talanton-{target}.{extension}")
}

fn legacy_archive_name(target: &str) -> String {
    let extension = if target.contains("windows") {
        "zip"
    } else {
        "tar.xz"
    };
    format!("pickcheck-{target}.{extension}")
}

fn verify(manifest: &[u8], signature: &[u8], public_key: &str) -> Result<()> {
    let key = PublicKey::from_base64(public_key).map_err(|_| anyhow!("invalid update key"))?;
    let signature = std::str::from_utf8(signature)
        .ok()
        .and_then(|text| Signature::decode(text).ok())
        .context("unreadable update signature")?;
    key.verify(manifest, &signature, false)
        .map_err(|_| anyhow!("the update manifest signature does not match"))
}

/// Never an equal or older version, and never a prerelease. Build metadata
/// does not count.
fn is_newer(candidate: &Version, current: &Version) -> bool {
    candidate.pre.is_empty() && candidate.cmp_precedence(current).is_gt()
}

#[cfg(test)]
mod tests;
