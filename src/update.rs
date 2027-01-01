#![cfg_attr(not(portable_updates), allow(dead_code))]
//! Windows and Linux stable packages. Sparkle signs the exact manifest bytes.
use base64::{Engine, engine::general_purpose::STANDARD};
use ring::signature;
use semver::Version;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

const RELEASES: &str = "https://github.com/apotenza92/catcher/releases";
const PUBLIC_KEY: &str = include_str!("../release/sparkle.pub");
const LIMIT: u64 = 256 * 1024 * 1024;
const PLATFORM: &str = if cfg!(windows) {
    "windows-x64"
} else {
    "linux-x64"
};
const MEMBER: &str = if cfg!(windows) {
    "Catcher/catcher.exe"
} else {
    "Catcher/catcher"
};

struct Release {
    version: Version,
    archive: String,
    executable: String,
}
fn manifest(
    data: &[u8],
    key: &str,
    platform: &str,
    current: &Version,
) -> io::Result<Option<Release>> {
    let invalid = || io::Error::other("Invalid Catcher update");
    let (sig, body) = std::str::from_utf8(data)
        .map_err(|_| invalid())?
        .split_once('\n')
        .ok_or_else(invalid)?;
    let decode = |s: &str| STANDARD.decode(s).map_err(|_| invalid());
    signature::UnparsedPublicKey::new(&signature::ED25519, decode(key.trim())?)
        .verify(body.as_bytes(), &decode(sig)?)
        .map_err(|_| invalid())?;
    let json: serde_json::Value = serde_json::from_str(body)?;
    if json["schema"] != "catcher-stable-v1" {
        return Err(invalid());
    }
    let version =
        Version::parse(json["version"].as_str().ok_or_else(invalid)?).map_err(|_| invalid())?;
    if !version.pre.is_empty() || !version.build.is_empty() {
        return Err(invalid());
    }
    let digest = |field: &str| {
        json[platform][field]
            .as_str()
            .filter(|v| v.len() == 64 && v.bytes().all(|b| b.is_ascii_hexdigit()))
            .map(String::from)
            .ok_or_else(invalid)
    };
    let archive = digest("archive")?;
    let executable = digest("executable")?;
    Ok((version > *current).then_some(Release {
        version,
        archive,
        executable,
    }))
}
fn command(path: &Path) -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(path);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    cmd.stdin(Stdio::null()).stderr(Stdio::null());
    cmd
}
fn system(name: &str) -> io::Result<Command> {
    #[cfg(windows)]
    let path = PathBuf::from(
        std::env::var_os("SystemRoot").ok_or_else(|| io::Error::other("No SystemRoot"))?,
    )
    .join("System32")
    .join(format!("{name}.exe"));
    #[cfg(not(windows))]
    let path = Path::new("/usr/bin").join(name);
    Ok(command(&path))
}
fn output(cmd: &mut Command, limit: u64) -> io::Result<Vec<u8>> {
    let mut child = cmd.stdout(Stdio::piped()).spawn()?;
    let mut bytes = Vec::new();
    let read = child
        .stdout
        .take()
        .unwrap()
        .take(limit + 1)
        .read_to_end(&mut bytes);
    if read.is_err() || bytes.len() as u64 > limit {
        let _ = child.kill();
    }
    let status = child.wait()?;
    read?;
    if !status.success() || bytes.len() as u64 > limit {
        return Err(io::Error::other("Update command failed"));
    }
    Ok(bytes)
}
fn fetch(url: &str, limit: u64) -> io::Result<Vec<u8>> {
    output(
        system("curl")?.args([
            "-q",
            "-fsSL",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--connect-timeout",
            "12",
            "--max-time",
            "180",
            "--max-filesize",
            &limit.to_string(),
            url,
        ]),
        limit,
    )
}
fn verify(data: &[u8], expected: &str) -> io::Result<()> {
    if format!("{:x}", Sha256::digest(data)) != expected {
        return Err(io::Error::other("Update digest mismatch"));
    }
    Ok(())
}
fn unpack(data: &[u8], release: &Release, dir: &Path) -> io::Result<PathBuf> {
    verify(data, &release.archive)?;
    let archive = dir.join("download");
    fs::write(&archive, data)?;
    // Only read one member to stdout. No archive paths are written to disk.
    let bin = output(system("tar")?.arg("-xOf").arg(archive).arg(MEMBER), LIMIT)?;
    verify(&bin, &release.executable)?;
    let staged = dir.join(if cfg!(windows) {
        "catcher.exe"
    } else {
        "catcher"
    });
    let mut file = fs::File::create_new(&staged)?;
    file.write_all(&bin)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.set_permissions(fs::Permissions::from_mode(0o755))?;
    }
    file.sync_all()?;
    Ok(staged)
}
fn install(exe: &Path, staged: &Path) -> io::Result<()> {
    let backup = exe.with_extension(concat!("previous-", env!("CARGO_PKG_VERSION")));
    if backup.try_exists()? {
        return Err(io::Error::other("Backup already exists"));
    }
    // Windows allows renaming the running image but locks it against overwrite.
    #[cfg(windows)]
    {
        fs::rename(exe, &backup)?;
        if let Err(e) = fs::rename(staged, exe) {
            fs::rename(&backup, exe)?;
            return Err(e);
        }
    }
    #[cfg(unix)]
    {
        let link = staged.with_extension("previous");
        fs::hard_link(exe, &link)?;
        fs::rename(link, &backup)?;
        if let Err(e) = fs::rename(staged, exe) {
            let _ = fs::remove_file(backup);
            return Err(e);
        }
    }
    Ok(())
}
fn enabled_path() -> io::Result<PathBuf> {
    Ok(crate::appearance::path()?.with_file_name("updates-disabled"))
}
pub fn enabled() -> bool {
    enabled_path()
        .and_then(|p| p.try_exists())
        .is_ok_and(|off| !off)
}
// The redirect is only a discovery hint. Construct both download URLs locally
// and require the version inside the signed feed to match the stable tag.
fn latest() -> io::Result<Version> {
    let redirect = output(
        system("curl")?.args([
            "-q",
            "-fsS",
            "--proto",
            "=https",
            "--max-time",
            "20",
            "-o",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
            "-w",
            "%{redirect_url}",
            &format!("{RELEASES}/latest"),
        ]),
        1024,
    )?;
    let version = std::str::from_utf8(&redirect)
        .ok()
        .and_then(|url| url.strip_prefix(&format!("{RELEASES}/tag/v")))
        .and_then(|s| Version::parse(s).ok())
        .filter(|v| v.pre.is_empty() && v.build.is_empty())
        .ok_or_else(|| io::Error::other("Invalid stable release tag"))?;
    Ok(version)
}
fn check(manual: bool) -> io::Result<&'static str> {
    let current = Version::parse(env!("CARGO_PKG_VERSION")).unwrap();
    let tag = latest()?;
    if tag <= current {
        return Ok("Up to date");
    }
    let feed = fetch(
        &format!("{RELEASES}/download/v{tag}/Catcher-updates.txt"),
        16384,
    )?;
    let release = manifest(&feed, PUBLIC_KEY, PLATFORM, &current)?
        .filter(|r| r.version == tag)
        .ok_or_else(|| io::Error::other("Mismatched release"))?;
    let exe = std::env::current_exe()?;
    let dir = tempfile::Builder::new()
        .prefix(".catcher-")
        .tempdir_in(exe.parent().unwrap())?;
    let ext = if cfg!(windows) { "zip" } else { "tar.gz" };
    let url = format!(
        "{RELEASES}/download/v{0}/Catcher-v{0}-{PLATFORM}.{ext}",
        release.version
    );
    let staged = unpack(&fetch(&url, LIMIT)?, &release, dir.path())?;
    let mut probe = command(&staged);
    if output(probe.arg("--update-version"), 128)? != release.version.to_string().as_bytes() {
        return Err(io::Error::other("Update failed startup check"));
    }
    if !manual && !enabled() {
        return Ok("Automatic updates off");
    }
    install(&exe, &staged)?;
    Ok(READY)
}
const READY: &str = "Installed. Reopen Catcher to use it.";
#[cfg(portable_updates)]
impl crate::State {
    pub fn toggle_updates(&mut self) {
        if enabled_path()
            .and_then(|p| crate::keyboard::save_choice(&p, !self.updates))
            .is_err()
        {
            self.update_status = "Could not save preference";
            return;
        }
        self.updates = !self.updates;
        if self.updates {
            self.check_updates(false);
        }
    }
    pub fn check_updates(&mut self, manual: bool) {
        if self.update_status == READY || self.checking || (!manual && !self.updates) {
            return;
        }
        let Some(h) = self.handle.clone() else { return };
        self.checking = true;
        self.update_status = "Checking…";
        std::thread::spawn(move || {
            let result = check(manual).unwrap_or("Update check failed");
            h.update(move |s, _| {
                s.checking = false;
                s.update_status = result;
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::{Ed25519KeyPair, KeyPair};

    #[test]
    fn require_signed_stable_version_and_matching_platform() {
        let pair = Ed25519KeyPair::from_seed_unchecked(&[42; 32]).unwrap();
        let key = STANDARD.encode(pair.public_key().as_ref());
        let current = Version::new(1, 2, 3);
        let feed = |version: &str| {
            let body=serde_json::json!({"version":version,"schema":"catcher-stable-v1","windows-x64":{"archive":"0".repeat(64),"executable":"a".repeat(64)}}).to_string();
            format!(
                "{}\n{}",
                STANDARD.encode(pair.sign(body.as_bytes()).as_ref()),
                body
            )
            .into_bytes()
        };
        let parse = |data: &[u8]| manifest(data, &key, "windows-x64", &current);
        assert!(parse(&feed("1.2.3")).unwrap().is_none());
        assert!(parse(&feed("1.2.2")).unwrap().is_none());
        assert!(parse(&feed("1.2.4-rc.1")).is_err());
        let mut data = feed("1.2.10");
        assert_eq!(
            parse(&data).unwrap().unwrap().version,
            Version::new(1, 2, 10)
        );
        assert!(manifest(&data, &key, "linux-x64", &current).is_err());
        assert!(manifest(&data, PUBLIC_KEY, "windows-x64", &current).is_err());
        data.push(b' ');
        assert!(parse(&data).is_err());
    }

    #[test]
    fn failed_swap_preserves_original_and_success_keeps_backup() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("catcher.exe");
        let staged = dir.path().join("new.exe");
        fs::write(&exe, b"old").unwrap();
        assert!(install(&exe, &staged).is_err());
        assert_eq!(fs::read(&exe).unwrap(), b"old");
        fs::write(&staged, b"new").unwrap();
        install(&exe, &staged).unwrap();
        assert_eq!(fs::read(&exe).unwrap(), b"new");
        assert_eq!(
            fs::read(exe.with_extension(concat!("previous-", env!("CARGO_PKG_VERSION")))).unwrap(),
            b"old"
        );
    }
    #[test]
    fn reject_corrupted_archive_and_executable() {
        let dir = tempfile::tempdir().unwrap();
        let bytes = b"binary";
        let expected = format!("{:x}", Sha256::digest(bytes));
        assert!(verify(bytes, &expected).is_ok());
        assert!(verify(b"changed", &expected).is_err());
        let release = Release {
            version: Version::new(2, 0, 1),
            archive: expected.clone(),
            executable: expected,
        };
        assert!(unpack(b"changed", &release, dir.path()).is_err());
        assert!(!dir.path().join("download").exists());
    }
}

#[test]
fn read_only_the_verified_executable() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    fs::create_dir(dir.join("Catcher")).unwrap();
    fs::write(dir.join(MEMBER), b"new app").unwrap();
    let archive = if cfg!(windows) {
        "test.zip"
    } else {
        "test.tar.gz"
    };
    assert!(
        system("tar")
            .unwrap()
            .current_dir(dir)
            .args(["-acf", archive, MEMBER])
            .status()
            .unwrap()
            .success()
    );
    let bytes = fs::read(dir.join(archive)).unwrap();
    let staging = tempfile::tempdir().unwrap();
    let dir = staging.path();
    let mut release = Release {
        version: Version::new(1, 0, 0),
        archive: format!("{:x}", Sha256::digest(&bytes)),
        executable: "0".repeat(64),
    };
    assert!(unpack(&bytes, &release, dir).is_err());
    release.executable = format!("{:x}", Sha256::digest(b"new app"));
    let staged = unpack(&bytes, &release, dir).unwrap();
    assert_eq!(fs::read(staged).unwrap(), b"new app");
}
