//! Replaces the running binary with the build of a verified release.

use std::{
    env,
    ffi::OsStr,
    fs,
    io::{self, Read as _},
    path::{Path, PathBuf},
    process::{Child, Command, ExitStatus, Stdio},
    sync::mpsc,
    time::{Duration, Instant},
};

use anyhow::{Context as _, Result, anyhow, bail};
use semver::Version;
use sha2::{Digest, Sha256};

use super::{
    Asset, Context, DOWNLOAD_TIMEOUT, DOWNLOAD_URL, from_source_message, latest, net, now,
};

const NPM_HINT: &str = "npm install --global @pickforge/talanton";
const PROBE_TIMEOUT: Duration = Duration::from_secs(5);
const PROBE_POLL_INTERVAL: Duration = Duration::from_millis(20);
const MAX_VERSION_STDOUT_BYTES: u64 = 1024;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Outcome {
    Updated {
        /// The version that was on disk, now in `previous`.
        from: Version,
        version: Version,
        previous: PathBuf,
    },
    /// Nothing is newer than this installed version.
    Current(Version),
}

impl Outcome {
    pub(super) fn line(&self, program: &str) -> String {
        match self {
            Outcome::Current(installed) => format!("{program} {installed} is up to date"),
            Outcome::Updated {
                from,
                version,
                previous,
            } => {
                let mut line = format!(
                    "updated {program} {from} to {version}; the previous binary is {}",
                    previous.display()
                );
                if in_node_modules(previous) {
                    line.push_str(
                        "\nnote: this binary belongs to an npm package; \
                         a reinstall of that package restores the version it pins",
                    );
                }
                line
            }
        }
    }
}

fn in_node_modules(path: &Path) -> bool {
    path.components()
        .any(|part| part.as_os_str() == "node_modules")
}

/// The file to replace. A symlink to the binary, such as the one a package
/// manager puts in `PATH`, resolves to the binary itself.
pub(super) fn current_binary() -> Result<PathBuf> {
    let path = env::current_exe().context("cannot find the running binary")?;
    let real =
        fs::canonicalize(&path).with_context(|| format!("cannot resolve {}", path.display()))?;
    Ok(without_verbatim_prefix(real))
}

/// Windows resolves `C:\bin\pickcheck.exe` to `\\?\C:\bin\pickcheck.exe`,
/// a form that `tar` and people read badly. The plain form names the same file.
fn without_verbatim_prefix(path: PathBuf) -> PathBuf {
    match path.to_str().and_then(|text| text.strip_prefix(r"\\?\")) {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => PathBuf::from(rest),
        _ => path,
    }
}

/// Checks the signed manifest, downloads the release, checks it, and replaces
/// `binary`. The old binary stays next to it as `<binary>.prev`. Only the
/// process that holds the file `lock` installs.
pub(super) fn install(context: &Context<'_>, binary: &Path, lock: &Path) -> Result<Outcome> {
    if !context.release {
        bail!("{}", from_source_message(context.program));
    }
    let folder = binary.parent().context("the binary has no folder")?;
    let Some(_lock) = super::lock(lock).map_err(|_| cannot_write(folder))? else {
        bail!("another {} update is running", context.program);
    };
    // Another update may have replaced the file after this process started.
    // The version on disk counts, so that update is never undone.
    let installed = version_of(binary)
        .ok()
        .flatten()
        .filter(|installed| *installed > context.current)
        .unwrap_or_else(|| context.current.clone());
    let Some(release) = latest(context, &installed, now())? else {
        return Ok(Outcome::Current(installed));
    };
    let staging = Staging::new(folder)?;
    let url = format!("{DOWNLOAD_URL}/v{}/{}", release.version, release.name);
    let bytes = (context.fetch)(&url, release.asset.size, DOWNLOAD_TIMEOUT)?;
    check_asset(&bytes, &release.asset)?;
    let archive = staging.path().join(&release.name);
    fs::write(&archive, &bytes).context("cannot save the download")?;
    let new = unpack(
        &net::system_tool("tar"),
        &archive,
        staging.path(),
        context.target,
        context.program,
    )?;
    check_runs(&new, &release.version)?;
    let previous = replace(binary, &new, staging.path())?;
    Ok(Outcome::Updated {
        from: installed,
        version: release.version,
        previous,
    })
}

/// A private folder next to the binary, so the final rename stays on one file
/// system.
struct Staging(PathBuf);

impl Staging {
    fn new(dir: &Path) -> Result<Self> {
        let path = dir.join(format!(".talanton-update-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        #[cfg_attr(not(unix), allow(unused_mut))]
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        builder.create(&path).map_err(|_| cannot_write(dir))?;
        Ok(Self(path))
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn cannot_write(dir: &Path) -> anyhow::Error {
    if in_node_modules(dir) {
        anyhow!(
            "cannot write {}; update the npm package instead: {NPM_HINT}",
            dir.display()
        )
    } else {
        anyhow!("cannot write {}", dir.display())
    }
}

fn check_asset(bytes: &[u8], asset: &Asset) -> Result<()> {
    if bytes.len() as u64 != asset.size {
        bail!("the download has the wrong size");
    }
    let hex: String = Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    if !hex.eq_ignore_ascii_case(asset.sha256.trim()) {
        bail!("the download does not match its sha256");
    }
    Ok(())
}

/// Unpacks the checked archive with the system `tar` and returns the binary in
/// it. A `tar.xz` holds one folder named after the target; a `zip` holds the
/// files at its root.
fn unpack(
    tar: &OsStr,
    archive: &Path,
    staging: &Path,
    target: &str,
    program: &str,
) -> Result<PathBuf> {
    let dir = staging.join("unpacked");
    fs::create_dir(&dir).context("cannot unpack the release")?;
    let zip = archive
        .extension()
        .is_some_and(|extension| extension == "zip");
    let mut command = Command::new(tar);
    if zip {
        command.arg("-xf");
    } else {
        // As root, tar would give the files the owner that the archive
        // names, which is the user of the build machine.
        command.args(["--no-same-owner", "-xJf"]);
    }
    let output = command
        .arg(archive)
        .arg("-C")
        .arg(&dir)
        .stdin(Stdio::null())
        .output()
        .context("cannot run tar to unpack the release")?;
    if !output.status.success() {
        let reason = String::from_utf8_lossy(&output.stderr);
        let reason = reason.split_whitespace().collect::<Vec<_>>().join(" ");
        let needs = if zip { "" } else { " (it needs xz)" };
        bail!("cannot unpack the release with tar{needs}: {reason}");
    }
    let binary = unpack_candidates(&dir, target, zip, program)
        .into_iter()
        .find(|path| fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_file()))
        .ok_or_else(|| anyhow!("the release archive has no {program} binary"))?;
    Ok(binary)
}

fn unpack_candidates(dir: &Path, target: &str, zip: bool, program: &str) -> [PathBuf; 6] {
    let (primary, fallback) = match (program == "pickcheck", zip) {
        (true, true) => ("pickcheck.exe", "talanton.exe"),
        (true, false) => ("pickcheck", "talanton"),
        (false, true) => ("talanton.exe", "pickcheck.exe"),
        (false, false) => ("talanton", "pickcheck"),
    };
    let talanton_dir = dir.join(format!("pickforge-talanton-{target}"));
    let legacy_dir = dir.join(format!("pickcheck-{target}"));
    if zip {
        [
            dir.join(primary),
            talanton_dir.join(primary),
            legacy_dir.join(primary),
            dir.join(fallback),
            talanton_dir.join(fallback),
            legacy_dir.join(fallback),
        ]
    } else {
        [
            talanton_dir.join(primary),
            legacy_dir.join(primary),
            dir.join(primary),
            talanton_dir.join(fallback),
            legacy_dir.join(fallback),
            dir.join(fallback),
        ]
    }
}

/// Runs the new binary once, so a build that cannot start on this system never
/// replaces the working one.
fn check_runs(binary: &Path, version: &Version) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(binary, fs::Permissions::from_mode(0o755))
            .context("cannot prepare the new binary")?;
    }
    let printed = version_of(binary).context("the new binary does not start")?;
    if printed.as_ref() != Some(version) {
        bail!("the new binary does not start on this system");
    }
    Ok(())
}

/// The version that a binary prints for `--version`, or `None` when it fails
/// or prints something else. Both process exit and stdout collection are
/// bounded by `PROBE_TIMEOUT` so a hung binary or leaked descendant stdout
/// cannot stall an update.
fn version_of(binary: &Path) -> io::Result<Option<Version>> {
    version_of_with_timeout(binary, PROBE_TIMEOUT)
}

fn version_of_with_timeout(binary: &Path, timeout: Duration) -> io::Result<Option<Version>> {
    let deadline = Instant::now() + timeout;
    let mut command = Command::new(binary);
    command
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = net::retry_busy(|| command.spawn())?;
    let (tx, rx) = mpsc::sync_channel(1);
    if let Some(stdout) = child.stdout.take() {
        std::thread::spawn(move || {
            let mut printed = String::new();
            let _ = stdout
                .take(MAX_VERSION_STDOUT_BYTES)
                .read_to_string(&mut printed);
            let _ = tx.send(printed);
        });
    } else {
        let _ = tx.send(String::new());
    }
    let status = wait_for_child(&mut child, deadline)?;
    let remaining = deadline.saturating_duration_since(Instant::now());
    let printed = rx
        .recv_timeout(remaining)
        .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "version probe output timed out"))?;
    let trimmed = printed.trim();
    let version = trimmed
        .strip_prefix("talanton ")
        .or_else(|| trimmed.strip_prefix("pickcheck "))
        .filter(|_| status.success())
        .and_then(|text| Version::parse(text).ok());
    Ok(version)
}

fn wait_for_child(child: &mut Child, deadline: Instant) -> io::Result<ExitStatus> {
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "version probe timed out",
            ));
        }
        std::thread::sleep(PROBE_POLL_INTERVAL.min(remaining));
    }
}

/// Keeps the old binary as `<binary>.prev`, then puts the new one in its
/// place. Returns the path of the old binary.
fn replace(binary: &Path, new: &Path, staging: &Path) -> Result<PathBuf> {
    let mut previous = binary.as_os_str().to_owned();
    previous.push(".prev");
    let previous = PathBuf::from(previous);
    swap(binary, new, &previous, staging)
        .with_context(|| format!("cannot replace {}", binary.display()))?;
    Ok(previous)
}

/// The rename over the old binary is atomic, so every other `talanton`
/// process finds either the old or the new one.
#[cfg(unix)]
fn swap(binary: &Path, new: &Path, previous: &Path, staging: &Path) -> io::Result<()> {
    keep_access(binary, new)?;
    let kept = staging.join("previous");
    if fs::hard_link(binary, &kept).is_err() {
        copy_without_special_bits(binary, &kept)?;
    }
    fs::rename(&kept, previous)?;
    fs::rename(new, binary)?;
    if let Some(dir) = binary.parent() {
        // Best effort: the update is complete without it.
        let _ = fs::File::open(dir).and_then(|dir| dir.sync_all());
    }
    Ok(())
}

/// Fallback when hard-linking the backup fails: copies the binary and strips
/// setuid/setgid bits so the user-owned `.prev` copy never retains them.
#[cfg(unix)]
fn copy_without_special_bits(src: &Path, dst: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::copy(src, dst)?;
    let mode = fs::metadata(src)?.permissions().mode() & 0o777;
    fs::set_permissions(dst, fs::Permissions::from_mode(mode))
}

/// Gives the new binary the owner, the group, and the permission bits of the
/// old one, such as `root:staff` with 0750. When the owner or the group cannot
/// be set, the mode stays at the 0755 of a fresh install: the old mode with
/// another group could lock out the people who ran the old binary.
#[cfg(unix)]
fn keep_access(binary: &Path, new: &Path) -> io::Result<()> {
    use std::os::unix::fs::{MetadataExt, PermissionsExt, chown};
    let old = fs::metadata(binary)?;
    if chown(new, Some(old.uid()), Some(old.gid())).is_ok() {
        // Only the permission bits: a setuid or setgid bit is never carried over.
        fs::set_permissions(new, fs::Permissions::from_mode(old.mode() & 0o777))?;
    }
    Ok(())
}

/// Windows refuses to overwrite a program that runs, but lets it be renamed.
#[cfg(not(unix))]
fn swap(binary: &Path, new: &Path, previous: &Path, _staging: &Path) -> io::Result<()> {
    swap_with_rollback(binary, new, previous, 20, Duration::from_millis(100))
}

#[cfg(any(not(unix), test))]
fn earlier_backup_path(previous: &Path) -> PathBuf {
    let mut path = previous.as_os_str().to_owned();
    path.push(".bak");
    PathBuf::from(path)
}

/// Renames `binary` to `previous`, then `new` to `binary` with retries. Any
/// earlier `previous` file is stashed beside `previous` (outside `staging`) so
/// it is never deleted by staging cleanup if rollback itself fails.
#[cfg(any(not(unix), test))]
fn swap_with_rollback(
    binary: &Path,
    new: &Path,
    previous: &Path,
    retries: usize,
    delay: Duration,
) -> io::Result<()> {
    let earlier = earlier_backup_path(previous);
    let had_earlier = if previous.exists() {
        fs::rename(previous, &earlier)?;
        true
    } else {
        false
    };
    if let Err(error) = fs::rename(binary, previous) {
        if had_earlier {
            let _ = fs::rename(&earlier, previous);
        }
        return Err(error);
    }
    // A virus scanner can hold the new file for a moment after it ran once.
    let mut tries = 0;
    loop {
        match fs::rename(new, binary) {
            Ok(()) => {
                if had_earlier {
                    let _ = fs::remove_file(&earlier);
                }
                return Ok(());
            }
            Err(_) if tries < retries => {
                tries += 1;
                std::thread::sleep(delay);
            }
            Err(error) => {
                if fs::rename(previous, binary).is_ok() && had_earlier {
                    let _ = fs::rename(&earlier, previous);
                }
                return Err(error);
            }
        }
    }
}

#[cfg(test)]
mod tests;
