//! Replaces the running binary with the build of a verified release.

use std::{
    env,
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use anyhow::{Context as _, Result, anyhow, bail};
use semver::Version;
use sha2::{Digest, Sha256};

use super::{Asset, Context, DOWNLOAD_TIMEOUT, DOWNLOAD_URL, FROM_SOURCE, latest, net};

const NPM_HINT: &str = "npm install --global @pickforge/pickcheck";

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Outcome {
    Updated { version: Version, previous: PathBuf },
    Current,
}

impl Outcome {
    pub(super) fn line(&self, current: &Version) -> String {
        match self {
            Outcome::Current => format!("pickcheck {current} is up to date"),
            Outcome::Updated { version, previous } => {
                let mut line = format!(
                    "updated pickcheck {current} to {version}; the previous binary is {}",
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
    if cfg!(windows) {
        // Windows already gives the real file, and its canonical form is a
        // verbatim path that other tools read badly.
        return Ok(path);
    }
    fs::canonicalize(&path).with_context(|| format!("cannot resolve {}", path.display()))
}

/// Checks the signed manifest, downloads the release, checks it, and replaces
/// `binary`. The old binary stays next to it as `<binary>.prev`.
pub(super) fn install(context: &Context<'_>, binary: &Path) -> Result<Outcome> {
    if !context.release {
        bail!(FROM_SOURCE);
    }
    let Some(release) = latest(context)? else {
        return Ok(Outcome::Current);
    };
    let staging = Staging::new(binary.parent().context("the binary has no folder")?)?;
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
    )?;
    check_runs(&new, &release.version)?;
    let previous = replace(binary, &new, staging.path())?;
    Ok(Outcome::Updated {
        version: release.version,
        previous,
    })
}

/// A private folder next to the binary, so the final rename stays on one file
/// system.
struct Staging(PathBuf);

impl Staging {
    fn new(dir: &Path) -> Result<Self> {
        let path = dir.join(format!(".pickcheck-update-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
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
fn unpack(tar: &OsStr, archive: &Path, staging: &Path, target: &str) -> Result<PathBuf> {
    let dir = staging.join("unpacked");
    fs::create_dir(&dir).context("cannot unpack the release")?;
    let zip = archive
        .extension()
        .is_some_and(|extension| extension == "zip");
    let output = Command::new(tar)
        .arg(if zip { "-xf" } else { "-xJf" })
        .arg(archive)
        .arg("-C")
        .arg(&dir)
        .stdin(Stdio::null())
        .output()
        .context("cannot run tar to unpack the release")?;
    if !output.status.success() {
        let reason = String::from_utf8_lossy(&output.stderr);
        let reason = reason.split_whitespace().collect::<Vec<_>>().join(" ");
        bail!("cannot unpack the release with tar: {reason}");
    }
    let binary = if zip {
        dir.join("pickcheck.exe")
    } else {
        dir.join(format!("pickcheck-{target}")).join("pickcheck")
    };
    let is_file = fs::symlink_metadata(&binary).is_ok_and(|metadata| metadata.is_file());
    if !is_file {
        bail!("the release archive has no pickcheck binary");
    }
    Ok(binary)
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
    let mut command = Command::new(binary);
    command.arg("--version").stdin(Stdio::null());
    let output = net::retry_busy(|| command.output()).context("the new binary does not start")?;
    let printed = String::from_utf8_lossy(&output.stdout);
    if !output.status.success() || printed.trim() != format!("pickcheck {version}") {
        bail!("the new binary does not start on this system");
    }
    Ok(())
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

/// The rename over the old binary is atomic, so every other `pickcheck`
/// process finds either the old or the new one.
#[cfg(unix)]
fn swap(binary: &Path, new: &Path, previous: &Path, staging: &Path) -> std::io::Result<()> {
    let kept = staging.join("previous");
    if fs::hard_link(binary, &kept).is_err() {
        fs::copy(binary, &kept)?;
    }
    fs::rename(&kept, previous)?;
    fs::rename(new, binary)?;
    if let Some(dir) = binary.parent() {
        // Best effort: the update is complete without it.
        let _ = fs::File::open(dir).and_then(|dir| dir.sync_all());
    }
    Ok(())
}

/// Windows refuses to overwrite a program that runs, but lets it be renamed.
#[cfg(not(unix))]
fn swap(binary: &Path, new: &Path, previous: &Path, _staging: &Path) -> std::io::Result<()> {
    fs::rename(binary, previous)?;
    fs::rename(new, binary).inspect_err(|_| {
        let _ = fs::rename(previous, binary);
    })
}

#[cfg(test)]
mod tests;
