//! Downloads run through the system `curl`, the tool the npm installer's
//! users already have. The transport is not trusted: the caller checks every
//! download against the signed manifest.

use std::{
    ffi::{OsStr, OsString},
    io::{self, ErrorKind, Read},
    process::{Command, Stdio},
    thread,
    time::Duration,
};

use anyhow::{Context, Result, bail};

const RELEASES: &str = "https://github.com/pickforge/pickcheck/releases";

/// Downloads at most `limit` bytes over HTTPS.
pub(super) fn fetch(url: &str, limit: u64, timeout: Duration) -> Result<Vec<u8>> {
    run(&system_tool("curl"), url, limit, timeout)
}

/// On Windows the tool of the system directory, so a `curl` or `tar` earlier
/// in `PATH`, such as the GNU tar of Git, is never picked.
pub(super) fn system_tool(name: &str) -> OsString {
    if cfg!(windows)
        && let Some(root) = std::env::var_os("SystemRoot")
    {
        let path = std::path::Path::new(&root)
            .join("System32")
            .join(format!("{name}.exe"));
        if path.is_file() {
            return path.into_os_string();
        }
    }
    name.into()
}

/// Runs `start` again while the program file is still open for writing in a
/// child that another thread forked, which Linux reports as "text file busy".
pub(super) fn retry_busy<T>(mut start: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    let mut tries = 0;
    loop {
        match start() {
            Err(error) if error.kind() == ErrorKind::ExecutableFileBusy && tries < 20 => {
                tries += 1;
                thread::sleep(Duration::from_millis(50));
            }
            result => return result,
        }
    }
}

fn run(curl: &OsStr, url: &str, limit: u64, timeout: Duration) -> Result<Vec<u8>> {
    let mut command = Command::new(curl);
    command
        // `-q` must come first: it stops curl from reading a `.curlrc`.
        .arg("-q")
        .args(["--proto", "=https", "--proto-redir", "=https"])
        .args(["--tlsv1.2", "--fail", "--location", "--max-redirs", "5"])
        .args(["--silent", "--show-error", "--connect-timeout", "10"])
        .args(["--max-time", &timeout.as_secs().max(1).to_string()])
        .args(["--max-filesize", &limit.to_string()])
        .args([
            "--user-agent",
            concat!("pickcheck/", env!("CARGO_PKG_VERSION")),
        ])
        .args(["--url", url])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = retry_busy(|| command.spawn())
        .with_context(|| format!("cannot run curl; install curl, or download from {RELEASES}"))?;
    let mut body = Vec::new();
    let stdout = child.stdout.take().context("curl has no output")?;
    let read = stdout.take(limit + 1).read_to_end(&mut body);
    if body.len() as u64 > limit {
        let _ = child.kill();
        let _ = child.wait();
        bail!("download larger than expected");
    }
    let output = child.wait_with_output().context("curl did not finish")?;
    if !output.status.success() {
        let reason = String::from_utf8_lossy(&output.stderr);
        bail!("download failed: {}", one_line(&reason));
    }
    read.context("download interrupted")?;
    Ok(body)
}

/// The message without line breaks and without the URL, which names nothing
/// the user chose.
fn one_line(text: &str) -> String {
    let words: Vec<_> = text
        .split_whitespace()
        .filter(|word| !word.contains("://"))
        .collect();
    if words.is_empty() {
        "curl failed".into()
    } else {
        words.join(" ")
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::{
        fs,
        os::unix::fs::PermissionsExt,
        path::{Path, PathBuf},
    };

    use super::*;

    /// A stand-in for curl: a shell script that runs `body`.
    fn script(dir: &tempfile::TempDir, body: &str) -> PathBuf {
        let path = dir.path().join("curl");
        fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    fn get(curl: &Path, limit: u64) -> Result<Vec<u8>> {
        run(
            curl.as_os_str(),
            "https://example.invalid/x",
            limit,
            Duration::from_secs(5),
        )
    }

    #[test]
    fn returns_the_body_and_asks_for_https_only() {
        let dir = tempfile::tempdir().unwrap();
        let args = dir.path().join("args");
        let curl = script(
            &dir,
            &format!("echo \"$@\" > {}; printf body", args.display()),
        );
        assert_eq!(get(&curl, 4).unwrap(), b"body");
        let args = fs::read_to_string(args).unwrap();
        assert!(args.starts_with("-q --proto =https --proto-redir =https --tlsv1.2 --fail"));
        assert!(args.contains("--max-time 5 --max-filesize 4 --user-agent pickcheck/"));
        assert!(args.trim_end().ends_with("--url https://example.invalid/x"));
    }

    #[test]
    fn refuses_a_body_over_the_limit() {
        let dir = tempfile::tempdir().unwrap();
        let curl = script(&dir, "printf 12345; exec sleep 30");
        let error = get(&curl, 4).unwrap_err();
        assert_eq!(error.to_string(), "download larger than expected");
    }

    #[test]
    fn reports_a_failure_without_the_url() {
        let dir = tempfile::tempdir().unwrap();
        let curl = script(
            &dir,
            "echo 'curl: (22) error: 404 https://example.invalid/x' >&2; exit 22",
        );
        let error = get(&curl, 4).unwrap_err();
        assert_eq!(error.to_string(), "download failed: curl: (22) error: 404");
        let quiet = script(&dir, "exit 7");
        let error = get(&quiet, 4).unwrap_err();
        assert_eq!(error.to_string(), "download failed: curl failed");
    }

    #[test]
    fn names_the_fix_when_curl_is_missing() {
        let error = get(&PathBuf::from("/nonexistent/curl"), 4).unwrap_err();
        assert!(
            error
                .to_string()
                .starts_with("cannot run curl; install curl")
        );
        assert_eq!(system_tool("curl"), "curl");
    }
}
