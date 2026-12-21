use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    env, fs, io,
    path::{Path, PathBuf},
    process::Command,
};

pub const PIN: &str = include_str!("../model.json");
const PREVIOUS: &str = include_str!("../fallback.json");

fn verified(path: &Path, size: u64, hash: &str) -> bool {
    let Ok(mut file) = fs::File::open(path) else {
        return false;
    };
    if !file
        .metadata()
        .is_ok_and(|m| m.is_file() && m.len() == size)
    {
        return false;
    }
    let mut digest = Sha256::new();
    io::copy(&mut file, &mut digest).is_ok() && format!("{:x}", digest.finalize()) == hash
}

fn acquire(
    pin: &str,
    download: bool,
    progress: &impl Fn(String),
) -> Result<(PathBuf, String), String> {
    let data: Value = serde_json::from_str(pin).unwrap();
    let get = |key: &str| data[key].as_str().unwrap();
    let size = data["size"].as_u64().unwrap();
    let (repo, file, hash, name) = (
        get("repository"),
        get("filename"),
        get("sha256"),
        get("name"),
    );
    let home = env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(PathBuf::from)
        .ok_or("Home folder unavailable")?;
    let hub = env::var_os("HF_HUB_CACHE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            env::var_os("HF_HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| home.join(".cache/huggingface"))
                .join("hub")
        });
    let dir = if cfg!(windows) {
        env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or(home.join("AppData/Local"))
    } else if cfg!(target_os = "linux") {
        env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| home.join(".local/share"))
    } else {
        home.join("Library/Application Support")
    };
    let dir = crate::appearance::profile(dir).join("models");
    let path = dir.join(format!("{hash}.gguf"));
    let cache = hub
        .join(format!("models--{}", repo.replace('/', "--")))
        .join("blobs")
        .join(hash);
    for candidate in [cache, path.clone()] {
        if verified(&candidate, size, hash) {
            return Ok((candidate, name.into()));
        }
    }
    if !download {
        return Err("No verified fallback model".into());
    }
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    progress(format!("Downloading {name} · {} MiB", size / 1048576));
    let part = path.with_extension("part");
    let url = format!(
        "https://huggingface.co/{repo}/resolve/{}/{file}",
        get("revision")
    );
    #[cfg(windows)]
    let mut curl = {
        use std::os::windows::process::CommandExt;
        let mut c = Command::new(
            PathBuf::from(env::var_os("SystemRoot").ok_or("No SystemRoot")?)
                .join("System32/curl.exe"),
        );
        c.creation_flags(0x08000000);
        c
    };
    #[cfg(not(windows))]
    let mut curl = Command::new("/usr/bin/curl");
    let status = curl
        .args([
            "-q",
            "-fsSL",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--connect-timeout",
            "12",
            "--max-time",
            "900",
            "--retry",
            "2",
            "--max-filesize",
            &size.to_string(),
            "-C",
            "-",
            "-o",
        ])
        .arg(&part)
        .arg(url)
        .status()
        .map_err(|e| e.to_string())?;
    if !status.success() {
        if matches!(status.code(), Some(33 | 36 | 63)) {
            let _ = fs::remove_file(part);
        }
        return Err("Download interrupted. Check your connection and retry.".into());
    }
    if !verified(&part, size, hash) {
        let _ = fs::remove_file(part);
        return Err("Model verification failed. Retry download.".into());
    }
    fs::rename(part, &path).map_err(|e| e.to_string())?;
    Ok((path, name.into()))
}

pub fn prepare(progress: impl Fn(String)) -> Result<(PathBuf, String), String> {
    acquire(PIN, true, &progress).or_else(|err| {
        if PREVIOUS.trim() == "null" {
            return Err(err);
        }
        acquire(PREVIOUS, false, &progress)
            .map(|(p, n)| (p, format!("{n} · offline fallback")))
            .map_err(|_| err)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn integrity_requires_length_and_digest() {
        let path = Path::new("model.json");
        let hash = format!("{:x}", Sha256::digest(PIN.as_bytes()));
        assert!(verified(path, PIN.len() as u64, &hash));
        assert!(!verified(path, 1, &hash));
        assert!(!verified(path, PIN.len() as u64, "bad"));
    }
}
