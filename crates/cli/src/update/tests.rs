use std::cell::RefCell;

use super::*;

/// `crates/cli/tests/fixtures/update`: a manifest from
/// `scripts/update-manifest.sh`, signed by the minisign program with a key
/// that was deleted afterwards, and the archive that the manifest names.
pub(super) const TEST_KEY: &str = "RWR/Lngheh2TC+Dv7u/AE9vG2DqhomAdYB6iC3njIh3U+4aFoFPkH4SF";
pub(super) const MANIFEST: &[u8] =
    include_bytes!("../../tests/fixtures/update/update-expiring.json");
pub(super) const SIGNATURE: &[u8] =
    include_bytes!("../../tests/fixtures/update/update-expiring.json.minisig");
/// Legacy signed fixture without an `expires` field; must be rejected to close freeze attacks.
const LEGACY_NO_EXPIRY_KEY: &str = "RWRLH8ey6CMC3UUNv7WI/4y/InY0X8UmG58mWzOA17el4EzJ7P7okfl1";
const LEGACY_NO_EXPIRY_MANIFEST: &[u8] =
    include_bytes!("../../tests/fixtures/update/update.json");
const LEGACY_NO_EXPIRY_SIGNATURE: &[u8] =
    include_bytes!("../../tests/fixtures/update/update.json.minisig");
pub(super) const TARGET: &str = "test-target";

pub(super) fn signature_of_fixture() -> String {
    signature_url(&version("9.9.9"))
}

pub(super) fn version(text: &str) -> Version {
    Version::parse(text).unwrap()
}

/// A release server in memory. It records every URL it was asked for.
pub(super) struct Server {
    files: Vec<(String, Vec<u8>)>,
    pub(super) asked: RefCell<Vec<String>>,
}

impl Server {
    pub(super) fn new() -> Self {
        Self {
            files: vec![
                (MANIFEST_URL.into(), MANIFEST.to_vec()),
                (signature_of_fixture(), SIGNATURE.to_vec()),
            ],
            asked: RefCell::new(Vec::new()),
        }
    }

    pub(super) fn with(mut self, url: &str, bytes: &[u8]) -> Self {
        self.files.retain(|(known, _)| known != url);
        self.files.push((url.into(), bytes.to_vec()));
        self
    }

    pub(super) fn without(mut self, url: &str) -> Self {
        self.files.retain(|(known, _)| known != url);
        self
    }

    pub(super) fn fetch(&self, url: &str, limit: u64) -> Result<Vec<u8>> {
        self.asked.borrow_mut().push(url.to_owned());
        let (_, bytes) = self
            .files
            .iter()
            .find(|(known, _)| known == url)
            .context("download failed: 404")?;
        if bytes.len() as u64 > limit {
            bail!("download larger than expected");
        }
        Ok(bytes.clone())
    }

    pub(super) fn requests(&self) -> usize {
        self.asked.borrow().len()
    }
}

/// A release build of version `current` for the fixture target.
pub(super) fn context<'a>(fetch: &'a Fetch<'a>, current: &str) -> Context<'a> {
    Context {
        fetch,
        key: TEST_KEY,
        current: version(current),
        program: "talanton",
        release: true,
        target: TARGET,
        manifest_timeout: MANIFEST_TIMEOUT,
    }
}

#[test]
fn only_a_strictly_newer_stable_version_counts() {
    let current = version("0.5.0");
    assert!(is_newer(&version("0.5.1"), &current));
    assert!(is_newer(&version("1.0.0"), &current));
    assert!(!is_newer(&version("0.5.0"), &current));
    assert!(!is_newer(&version("0.4.9"), &current));
    assert!(!is_newer(&version("0.5.0+rebuild"), &current));
    assert!(!is_newer(&version("0.6.0-rc.1"), &current));
}

#[test]
fn signature_must_match_the_exact_bytes_and_key() {
    assert!(verify(MANIFEST, SIGNATURE, TEST_KEY).is_ok());
    let changed = String::from_utf8(MANIFEST.to_vec())
        .unwrap()
        .replace("9.9.9", "9.9.8");
    let error = verify(changed.as_bytes(), SIGNATURE, TEST_KEY).unwrap_err();
    assert_eq!(
        error.to_string(),
        "the update manifest signature does not match"
    );
    // The fixture is not signed with the release key.
    assert!(PublicKey::from_base64(PUBLIC_KEY).is_ok());
    assert!(verify(MANIFEST, SIGNATURE, PUBLIC_KEY).is_err());
    let error = verify(MANIFEST, b"garbage", TEST_KEY).unwrap_err();
    assert_eq!(error.to_string(), "unreadable update signature");
    let error = verify(MANIFEST, SIGNATURE, "not a key").unwrap_err();
    assert_eq!(error.to_string(), "invalid update key");
}

#[test]
fn latest_offers_the_build_of_a_newer_signed_release() {
    let server = Server::new();
    let fetch = |url: &str, limit: u64, _: Duration| server.fetch(url, limit);
    let release = latest(&context(&fetch, "0.5.0"), &version("0.5.0"), 1_000_000)
        .unwrap()
        .unwrap();
    assert_eq!(release.version, version("9.9.9"));
    assert_eq!(release.name, "pickcheck-test-target.tar.xz");
    assert_eq!(release.asset.size, 224);
    // The signature comes from the tag of the release that the manifest names.
    assert_eq!(
        *server.asked.borrow(),
        [
            MANIFEST_URL,
            "https://github.com/pickforge/pickcheck/releases/download/v9.9.9/update.json.minisig"
        ]
    );
}

#[test]
fn latest_verifies_signature_and_expiry_even_when_nothing_is_newer() {
    let server = Server::new();
    let fetch = |url: &str, limit: u64, _: Duration| server.fetch(url, limit);
    let context = context(&fetch, "0.5.0");
    assert!(latest(&context, &version("9.9.9"), 1_000_000).unwrap().is_none());
    assert!(latest(&context, &version("10.0.0"), 1_000_000).unwrap().is_none());
    assert_eq!(
        *server.asked.borrow(),
        [
            MANIFEST_URL,
            &signature_of_fixture(),
            MANIFEST_URL,
            &signature_of_fixture(),
        ]
    );
}

#[test]
fn latest_enforces_signed_manifest_expiry_and_rejects_missing_expiry() {
    let server = Server::new();
    let fetch = |url: &str, limit: u64, _: Duration| server.fetch(url, limit);
    let ctx = context(&fetch, "0.5.0");

    // Unexpired manifest offers the build.
    let release = latest(&ctx, &version("0.5.0"), 4_000_000_000)
        .unwrap()
        .unwrap();
    assert_eq!(release.name, "pickcheck-test-target.tar.xz");

    // Expired manifest fails even when version == current (blocks freeze attacks).
    let error = latest(&ctx, &version("9.9.9"), 4_000_000_001).unwrap_err();
    assert_eq!(error.to_string(), "the update manifest has expired");
    let error = latest(&ctx, &version("0.5.0"), 4_000_000_001).unwrap_err();
    assert_eq!(error.to_string(), "the update manifest has expired");

    // Extending `expires` without the signing key fails signature verification.
    let forged = String::from_utf8(MANIFEST.to_vec())
        .unwrap()
        .replace("4000000000", "9999999999");
    let forged_server = Server::new().with(MANIFEST_URL, forged.as_bytes());
    let fetch_forged = |url: &str, limit: u64, _: Duration| forged_server.fetch(url, limit);
    let forged_ctx = context(&fetch_forged, "9.9.9");
    let error = latest(&forged_ctx, &version("9.9.9"), 4_000_000_001).unwrap_err();
    assert_eq!(
        error.to_string(),
        "the update manifest signature does not match"
    );

    // Replaying a legacy signed manifest without `expires` is rejected even when version <= current.
    let legacy_server = Server::new()
        .with(MANIFEST_URL, LEGACY_NO_EXPIRY_MANIFEST)
        .with(&signature_of_fixture(), LEGACY_NO_EXPIRY_SIGNATURE);
    let fetch_legacy = |url: &str, limit: u64, _: Duration| legacy_server.fetch(url, limit);
    let mut legacy_ctx = context(&fetch_legacy, "9.9.9");
    legacy_ctx.key = LEGACY_NO_EXPIRY_KEY;
    let error = latest(&legacy_ctx, &version("9.9.9"), 1_000_000).unwrap_err();
    assert_eq!(error.to_string(), "the update manifest has no expiry");
}

#[test]
fn latest_refuses_a_newer_release_it_cannot_trust() {
    let error = |server: Server, target: &'static str| {
        let fetch = |url: &str, limit: u64, _: Duration| server.fetch(url, limit);
        let mut context = context(&fetch, "0.5.0");
        context.target = target;
        latest(&context, &context.current, 1_000_000)
            .unwrap_err()
            .to_string()
    };
    let forged = String::from_utf8(MANIFEST.to_vec())
        .unwrap()
        .replace("b1419427", "00000000");
    assert_eq!(
        error(Server::new().with(MANIFEST_URL, forged.as_bytes()), TARGET),
        "the update manifest signature does not match"
    );
    assert_eq!(
        error(Server::new().without(&signature_of_fixture()), TARGET),
        "download failed: 404"
    );
    assert_eq!(
        error(Server::new().with(MANIFEST_URL, b"<html>"), TARGET),
        "unreadable update manifest"
    );
    assert_eq!(
        error(
            Server::new().with(MANIFEST_URL, br#"{"version":"new","assets":{}}"#),
            TARGET
        ),
        "invalid version in the manifest"
    );
    assert_eq!(
        error(Server::new(), "riscv64gc-unknown-linux-gnu"),
        "release 9.9.9 has no build for riscv64gc-unknown-linux-gnu"
    );
    assert_eq!(
        error(Server::new(), "huge-target"),
        "the build in release 9.9.9 is too large"
    );
}

#[test]
fn windows_builds_are_zip_archives() {
    assert_eq!(
        archive_name("x86_64-pc-windows-msvc"),
        "pickforge-talanton-x86_64-pc-windows-msvc.zip"
    );
    assert_eq!(
        archive_name("aarch64-apple-darwin"),
        "pickforge-talanton-aarch64-apple-darwin.tar.xz"
    );
}

#[test]
fn check_reports_one_line() {
    let server = Server::new();
    let fetch = |url: &str, limit: u64, _: Duration| server.fetch(url, limit);
    let context = context(&fetch, "0.5.0");
    let found = latest(&context, &context.current, 1_000_000).unwrap();
    assert_eq!(
        check_line("talanton", &context.current, found.as_ref()),
        "talanton 9.9.9 is available (this is 0.5.0); run 'talanton update'"
    );
    assert_eq!(
        check_line("talanton", &context.current, None),
        "talanton 0.5.0 is up to date"
    );
    // Compatibility alias keeps `pickcheck` hints so bridge installs never recommend a missing binary.
    assert_eq!(
        check_line("pickcheck", &context.current, found.as_ref()),
        "pickcheck 9.9.9 is available (this is 0.5.0); run 'pickcheck update'"
    );
    assert_eq!(
        check_line("pickcheck", &context.current, None),
        "pickcheck 0.5.0 is up to date"
    );
}

#[test]
fn checks_run_only_in_release_builds_outside_ci_without_opt_out() {
    let fetch = |_: &str, _: u64, _: Duration| bail!("unused");
    let mut context = context(&fetch, "0.5.0");
    let unset: Option<&str> = None;
    assert!(checks_enabled(&context, unset, unset));
    assert!(checks_enabled(&context, Some(""), Some("")));
    assert!(!checks_enabled(&context, Some("true"), unset));
    assert!(!checks_enabled(&context, unset, Some("1")));
    // A doubtful value turns the check off too.
    assert!(!checks_enabled(&context, Some("false"), unset));
    assert!(!checks_enabled(&context, unset, Some("0")));
    context.release = false;
    assert!(!checks_enabled(&context, unset, unset));
}

#[test]
fn state_survives_a_round_trip_and_a_broken_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nested").join(STATE_FILE);
    assert_eq!(State::load(&path), State::default());
    let state = State {
        checked_at: 7,
        latest: Some("9.9.9".into()),
        noticed_at: 3,
        failed: false,
    };
    state.save(&path).unwrap();
    assert_eq!(State::load(&path), state);
    assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
    fs::write(&path, "{ not json").unwrap();
    assert_eq!(State::load(&path), State::default());
    fs::write(&path, r#"{"checked_at":5,"later_field":true}"#).unwrap();
    assert_eq!(State::load(&path).checked_at, 5);
}

#[test]
fn notice_checks_and_speaks_at_most_once_a_day() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(STATE_FILE);
    let server = Server::new();
    let fetch = |url: &str, limit: u64, _: Duration| server.fetch(url, limit);
    let context = context(&fetch, "0.5.0");
    let start = 1_000_000;
    let line = "talanton 9.9.9 is available (this is 0.5.0); run 'talanton update'";

    assert_eq!(
        daily_notice(&context, &path, start, true).as_deref(),
        Some(line)
    );
    assert_eq!(server.requests(), 2);
    // Later the same day: no request and no second notice.
    assert_eq!(daily_notice(&context, &path, start + DAY - 1, true), None);
    assert_eq!(server.requests(), 2);
    // A day later both happen again.
    assert_eq!(
        daily_notice(&context, &path, start + DAY, true).as_deref(),
        Some(line)
    );
    assert_eq!(server.requests(), 4);
    // A clock that went back counts as a passed day.
    assert!(daily_notice(&context, &path, start, true).is_some());
}

#[test]
fn quiet_run_keeps_the_notice_for_the_next_run() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(STATE_FILE);
    let server = Server::new();
    let fetch = |url: &str, limit: u64, _: Duration| server.fetch(url, limit);
    let context = context(&fetch, "0.5.0");
    assert_eq!(daily_notice(&context, &path, 1_000_000, false), None);
    assert_eq!(State::load(&path).latest.as_deref(), Some("9.9.9"));
    // A command that runs at the same time holds the lock past the wait bound: nothing happens.
    let held = lock(&path.with_extension("lock")).unwrap().unwrap();
    assert_eq!(
        daily_notice_with_wait(&context, &path, 1_000_001, true, Duration::from_millis(20)),
        None
    );
    assert!(lock(&path.with_extension("lock")).unwrap().is_none());
    drop(held);
    // A lock file that this user cannot write, such as one that root made,
    // still locks.
    let file = path.with_extension("lock");
    let mut read_only = fs::metadata(&file).unwrap().permissions();
    read_only.set_readonly(true);
    fs::set_permissions(&file, read_only).unwrap();
    assert!(lock(&file).unwrap().is_some());
    assert!(daily_notice(&context, &path, 1_000_001, true).is_some());
    assert_eq!(server.requests(), 2);
}

#[test]
fn text_command_waits_for_concurrent_lookup_and_speaks_immediately() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(STATE_FILE);
    let lock_path = path.with_extension("lock");
    let held = lock(&lock_path).unwrap().unwrap();

    // Simulate a concurrent quiet run that finishes its lookup and drops the lock.
    let writer_path = path.clone();
    let handle = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(40));
        let state = State {
            checked_at: 1_000_000,
            latest: Some("9.9.9".into()),
            noticed_at: 0,
            failed: false,
        };
        state.save(&writer_path).unwrap();
        drop(held);
    });

    let server = Server::new();
    let fetch = |url: &str, limit: u64, _: Duration| server.fetch(url, limit);
    let context = context(&fetch, "0.5.0");
    let notice = daily_notice_with_wait(
        &context,
        &path,
        1_000_000,
        true,
        Duration::from_millis(500),
    );
    handle.join().unwrap();
    assert_eq!(
        notice.as_deref(),
        Some("talanton 9.9.9 is available (this is 0.5.0); run 'talanton update'")
    );
    // Reused the concurrent lookup's result without a second network request.
    assert_eq!(server.requests(), 0);
}

#[test]
fn notice_stays_silent_without_a_newer_release() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(STATE_FILE);
    let server = Server::new();
    let fetch = |url: &str, limit: u64, _: Duration| server.fetch(url, limit);
    assert_eq!(
        daily_notice(&context(&fetch, "9.9.9"), &path, 1_000_000, true),
        None
    );
    assert_eq!(State::load(&path).latest, None);
    // An old answer does not outlive an update to that version.
    let state = State {
        checked_at: 1_000_000,
        latest: Some("9.9.9".into()),
        noticed_at: 0,
        failed: false,
    };
    state.save(&path).unwrap();
    assert_eq!(
        daily_notice(&context(&fetch, "9.9.9"), &path, 1_000_001, true),
        None
    );
}

#[test]
fn failed_check_is_silent_and_waits_a_day() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(STATE_FILE);
    let server = Server::new().without(MANIFEST_URL);
    let fetch = |url: &str, limit: u64, _: Duration| server.fetch(url, limit);
    let context = context(&fetch, "0.5.0");
    assert_eq!(daily_notice(&context, &path, 1_000_000, true), None);
    assert_eq!(daily_notice(&context, &path, 1_000_100, true), None);
    assert_eq!(server.requests(), 1);
    // `doctor` does not call a check without an answer "up to date".
    let state = State::load(&path);
    assert_eq!(
        status(&context, true, &state),
        "the last check got no answer"
    );
    remember_at(&path, None, 1_000_200);
    assert!(!State::load(&path).failed);
}

#[test]
fn no_request_without_a_writable_state() {
    let dir = tempfile::tempdir().unwrap();
    let blocker = dir.path().join("file");
    fs::write(&blocker, "").unwrap();
    let server = Server::new();
    let fetch = |url: &str, limit: u64, _: Duration| server.fetch(url, limit);
    let context = context(&fetch, "0.5.0");
    let path = blocker.join(STATE_FILE);
    assert_eq!(daily_notice(&context, &path, 1_000_000, true), None);
    assert_eq!(server.requests(), 0);
}

#[test]
fn explicit_check_is_remembered() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(STATE_FILE);
    remember_at(&path, Some(&version("9.9.9")), 50);
    let state = State::load(&path);
    assert_eq!(
        (state.checked_at, state.latest.as_deref(), state.noticed_at),
        (50, Some("9.9.9"), 50)
    );
    remember_at(&path, None, 60);
    assert_eq!(State::load(&path).latest, None);
    // While a daily lookup holds the lock, its answer is the one that stays.
    let held = lock(&path.with_extension("lock")).unwrap().unwrap();
    remember_at(&path, Some(&version("9.9.9")), 70);
    assert_eq!(State::load(&path).checked_at, 60);
    drop(held);
}

#[test]
fn doctor_reports_the_saved_state() {
    let fetch = |_: &str, _: u64, _: Duration| bail!("unused");
    let mut context = context(&fetch, "0.5.0");
    let mut state = State::default();
    assert_eq!(status(&context, true, &state), "not checked yet");
    assert_eq!(
        status(&context, false, &state),
        "check is off (TALANTON_NO_UPDATE_CHECK or CI)"
    );
    state.checked_at = 5;
    assert_eq!(
        status(&context, true, &state),
        "up to date at the last check"
    );
    state.latest = Some("9.9.9".into());
    assert_eq!(
        status(&context, false, &state),
        "talanton 9.9.9 is available (this is 0.5.0); run 'talanton update'"
    );
    context.release = false;
    assert_eq!(
        status(&context, true, &state),
        "built from source, no update check"
    );
}
