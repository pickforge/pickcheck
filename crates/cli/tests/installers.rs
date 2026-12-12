//! End-to-end tests for the standalone native installers (`scripts/install.sh`
//! on Linux/macOS and `scripts/install.ps1` on Windows).

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use sha2::{Digest, Sha256};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("workspace root")
        .to_path_buf()
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[cfg(unix)]
mod unix {
    use std::{
        os::unix::fs::PermissionsExt,
        time::{SystemTime, UNIX_EPOCH},
    };

    use super::*;

    fn host_target() -> &'static str {
        match (std::env::consts::OS, std::env::consts::ARCH) {
            ("linux", "x86_64") => "x86_64-unknown-linux-gnu",
            ("linux", "aarch64") => "aarch64-unknown-linux-gnu",
            ("macos", "aarch64") => "aarch64-apple-darwin",
            ("macos", "x86_64") => "x86_64-apple-darwin",
            (os, arch) => panic!("unsupported test host {os}/{arch}"),
        }
    }

    fn write_script(path: &Path, body: &str) {
        fs::write(path, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn build_fixture(root: &Path, version: &str, expires: u64) -> (String, Option<String>) {
        let target = host_target();
        let archive_name = format!("pickforge-talanton-{target}.tar.xz");
        let stage = root.join("stage");
        let pkg = stage.join(format!("pickforge-talanton-{target}"));
        fs::create_dir_all(&pkg).unwrap();
        write_script(&pkg.join("talanton"), &format!("echo 'talanton {version}'"));
        write_script(
            &pkg.join("pickcheck"),
            &format!("echo 'pickcheck {version}'"),
        );

        let tag_dir = root.join("releases").join("download").join(format!("v{version}"));
        let latest_dir = root.join("releases").join("latest").join("download");
        fs::create_dir_all(&tag_dir).unwrap();
        fs::create_dir_all(&latest_dir).unwrap();

        let archive_path = tag_dir.join(&archive_name);
        let status = Command::new("tar")
            .current_dir(&stage)
            .args([
                "-cJf",
                archive_path.to_str().unwrap(),
                &format!("pickforge-talanton-{target}"),
            ])
            .status()
            .unwrap();
        assert!(status.success(), "tar -cJf failed");

        let archive_bytes = fs::read(&archive_path).unwrap();
        let manifest = format!(
            "{{\n  \"version\": \"{version}\",\n  \"expires\": {expires},\n  \"assets\": {{\n    \"{archive_name}\": {{\n      \"size\": {},\n      \"sha256\": \"{}\"\n    }}\n  }}\n}}\n",
            archive_bytes.len(),
            sha256_hex(&archive_bytes)
        );
        let tag_manifest = tag_dir.join("update.json");
        let latest_manifest = latest_dir.join("update.json");
        fs::write(&tag_manifest, &manifest).unwrap();
        fs::write(&latest_manifest, &manifest).unwrap();

        let pub_key = maybe_sign(&root.join("keys"), &tag_manifest);
        if pub_key.is_none() {
            fs::write(tag_dir.join("update.json.minisig"), "unsigned-test\n").unwrap();
        }
        (
            format!("file://{}", root.join("releases").display()),
            pub_key,
        )
    }

    fn maybe_sign(key_dir: &Path, manifest: &Path) -> Option<String> {
        fs::create_dir_all(key_dir).unwrap();
        let pub_path = key_dir.join("pub");
        let sec_path = key_dir.join("sec");
        let generated = Command::new("minisign")
            .args(["-G", "-W", "-p"])
            .arg(&pub_path)
            .arg("-s")
            .arg(&sec_path)
            .output()
            .ok()?;
        if !generated.status.success() {
            return None;
        }
        let sign = Command::new("minisign")
            .args(["-S", "-s"])
            .arg(&sec_path)
            .arg("-m")
            .arg(manifest)
            .args(["-t", "talanton test"])
            .output()
            .ok()?;
        assert!(sign.status.success(), "minisign -S failed");
        let pub_text = fs::read_to_string(&pub_path).unwrap();
        pub_text.lines().nth(1).map(str::to_owned)
    }

    #[test]
    fn install_sh_installs_verifies_rotates_prev_and_rejects_expired() {
        let dir = tempfile::tempdir().unwrap();
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let (base_url, pub_key) = build_fixture(dir.path(), "9.9.9", now + 3600);
        let bin_dir = dir.path().join("bin");
        let script = repo_root().join("scripts/install.sh");

        let run_installer = |extra: &[&str]| {
            let mut cmd = Command::new("/bin/sh");
            cmd.arg(&script)
                .args(["--bin-dir", bin_dir.to_str().unwrap()])
                .args(["--release-base-url", &base_url]);
            if let Some(key) = &pub_key {
                cmd.args(["--public-key", key, "--require-signature"]);
            }
            cmd.args(extra);
            cmd.output().unwrap()
        };

        let first = run_installer(&[]);
        assert!(
            first.status.success(),
            "install.sh failed:\nstdout: {}\nstderr: {}",
            String::from_utf8_lossy(&first.stdout),
            String::from_utf8_lossy(&first.stderr)
        );
        let talanton_out = Command::new(bin_dir.join("talanton"))
            .arg("--version")
            .output()
            .unwrap();
        assert_eq!(String::from_utf8_lossy(&talanton_out.stdout).trim(), "talanton 9.9.9");
        let pickcheck_out = Command::new(bin_dir.join("pickcheck"))
            .arg("--version")
            .output()
            .unwrap();
        assert_eq!(
            String::from_utf8_lossy(&pickcheck_out.stdout).trim(),
            "pickcheck 9.9.9"
        );

        // Re-installing rotates the previous binary into `.prev`.
        let second = run_installer(&["--version", "9.9.9"]);
        assert!(second.status.success());
        assert!(bin_dir.join("talanton.prev").is_file());
        assert!(bin_dir.join("pickcheck.prev").is_file());

        // Expired manifest is rejected for `latest` installs.
        let expired_dir = tempfile::tempdir().unwrap();
        let (expired_url, expired_key) = build_fixture(expired_dir.path(), "9.9.9", 100);
        let mut expired_cmd = Command::new("/bin/sh");
        expired_cmd
            .arg(&script)
            .args(["--bin-dir", expired_dir.path().join("bin").to_str().unwrap()])
            .args(["--release-base-url", &expired_url]);
        if let Some(key) = &expired_key {
            expired_cmd.args(["--public-key", key, "--require-signature"]);
        }
        let expired = expired_cmd.output().unwrap();
        assert!(!expired.status.success());
        assert!(
            String::from_utf8_lossy(&expired.stderr).contains("expired"),
            "stderr: {}",
            String::from_utf8_lossy(&expired.stderr)
        );

        // Explicitly pinned `--version 9.9.9` still installs a superseded/expired historical release
        // once signature and exact version match.
        let mut pinned_cmd = Command::new("/bin/sh");
        pinned_cmd
            .arg(&script)
            .args(["--version", "9.9.9"])
            .args(["--bin-dir", expired_dir.path().join("pinned-bin").to_str().unwrap()])
            .args(["--release-base-url", &expired_url]);
        if let Some(key) = &expired_key {
            pinned_cmd.args(["--public-key", key, "--require-signature"]);
        }
        let pinned = pinned_cmd.output().unwrap();
        assert!(
            pinned.status.success(),
            "pinned historical install failed:\nstderr: {}",
            String::from_utf8_lossy(&pinned.stderr)
        );
    }
}

#[cfg(windows)]
mod windows {
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::*;

    #[test]
    fn install_ps1_installs_verifies_and_rotates_prev() {
        let dir = tempfile::tempdir().unwrap();
        let version = env!("CARGO_PKG_VERSION");
        let target = "x86_64-pc-windows-msvc";
        let archive_name = format!("pickforge-talanton-{target}.zip");
        let stage = dir.path().join("stage");
        fs::create_dir_all(&stage).unwrap();
        fs::copy(env!("CARGO_BIN_EXE_talanton"), stage.join("talanton.exe")).unwrap();
        fs::copy(env!("CARGO_BIN_EXE_pickcheck"), stage.join("pickcheck.exe")).unwrap();

        let tag_dir = dir
            .path()
            .join("releases")
            .join("download")
            .join(format!("v{version}"));
        let latest_dir = dir.path().join("releases").join("latest").join("download");
        fs::create_dir_all(&tag_dir).unwrap();
        fs::create_dir_all(&latest_dir).unwrap();

        let archive_path = tag_dir.join(&archive_name);
        let zip_status = Command::new("powershell")
            .args([
                "-NoProfile",
                "-Command",
                &format!(
                    "Add-Type -AssemblyName System.IO.Compression.FileSystem; [System.IO.Compression.ZipFile]::CreateFromDirectory('{}', '{}')",
                    stage.display(),
                    archive_path.display()
                ),
            ])
            .status()
            .unwrap();
        assert!(zip_status.success(), "ZipFile::CreateFromDirectory failed");

        let archive_bytes = fs::read(&archive_path).unwrap();
        let expires = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs()
            + 3600;
        let manifest = format!(
            "{{\n  \"version\": \"{version}\",\n  \"expires\": {expires},\n  \"assets\": {{\n    \"{archive_name}\": {{\n      \"size\": {},\n      \"sha256\": \"{}\"\n    }}\n  }}\n}}\n",
            archive_bytes.len(),
            sha256_hex(&archive_bytes)
        );
        fs::write(tag_dir.join("update.json"), &manifest).unwrap();
        fs::write(latest_dir.join("update.json"), &manifest).unwrap();
        fs::write(tag_dir.join("update.json.minisig"), "unsigned-test\n").unwrap();

        let base_url = format!(
            "file:///{}",
            dir.path()
                .join("releases")
                .display()
                .to_string()
                .replace('\\', "/")
        );
        let bin_dir = dir.path().join("bin");
        let script = repo_root().join("scripts/install.ps1");

        let run_ps = || {
            Command::new("powershell")
                .args([
                    "-NoProfile",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-File",
                    script.to_str().unwrap(),
                    "-BinDir",
                    bin_dir.to_str().unwrap(),
                    "-ReleaseBaseUrl",
                    &base_url,
                    "-NoPathUpdate",
                ])
                .output()
                .unwrap()
        };

        let first = run_ps();
        assert!(
            first.status.success(),
            "install.ps1 failed:\nstdout: {}\nstderr: {}",
            String::from_utf8_lossy(&first.stdout),
            String::from_utf8_lossy(&first.stderr)
        );
        let talanton_out = Command::new(bin_dir.join("talanton.exe"))
            .arg("--version")
            .output()
            .unwrap();
        assert_eq!(
            String::from_utf8_lossy(&talanton_out.stdout).trim(),
            format!("talanton {version}")
        );
        let pickcheck_out = Command::new(bin_dir.join("pickcheck.exe"))
            .arg("--version")
            .output()
            .unwrap();
        assert_eq!(
            String::from_utf8_lossy(&pickcheck_out.stdout).trim(),
            format!("pickcheck {version}")
        );

        let second = run_ps();
        assert!(second.status.success());
        assert!(bin_dir.join("talanton.exe.prev").is_file());
        assert!(bin_dir.join("pickcheck.exe.prev").is_file());
    }
}
