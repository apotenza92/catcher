use rune::ColorScheme::{self, Dark, Light, System};
use std::{fs, io, path::PathBuf};

pub const OPTIONS: [(&str, ColorScheme); 3] = [("Auto", System), ("Light", Light), ("Dark", Dark)];

pub fn dark(mode: ColorScheme, system_dark: bool) -> bool {
    match mode {
        System => system_dark,
        Light => false,
        Dark => true,
    }
}

// Reuse existing profiles in place so history, drafts and models stay together.
pub(crate) fn profile(base: PathBuf) -> PathBuf {
    if cfg!(catcher_dev) {
        return base.join("Catcher Dev");
    }
    stable_profile(base)
}

fn stable_profile(base: PathBuf) -> PathBuf {
    let legacy = base.join("Input Router");
    if legacy.is_dir() {
        legacy
    } else {
        base.join("Catcher")
    }
}

pub(crate) fn path() -> io::Result<PathBuf> {
    #[cfg(windows)]
    let dir = std::env::var_os("APPDATA").map(PathBuf::from);
    #[cfg(target_os = "linux")]
    let dir = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")));
    #[cfg(target_os = "macos")]
    let dir = std::env::var_os("HOME")
        .map(|home| PathBuf::from(home).join("Library/Application Support"));
    Ok(profile(dir.ok_or_else(|| io::Error::other("No user data directory"))?).join("appearance"))
}
fn decode(raw: &str) -> ColorScheme {
    OPTIONS
        .into_iter()
        .find(|(name, _)| *name == raw.trim())
        .map(|(_, mode)| mode)
        .unwrap_or(System)
}
pub fn load() -> ColorScheme {
    path()
        .and_then(fs::read_to_string)
        .map(|s| decode(&s))
        .unwrap_or(System)
}
pub fn save(mode: ColorScheme) -> io::Result<()> {
    let file = path()?;
    fs::create_dir_all(file.parent().unwrap())?;
    let name = OPTIONS.iter().find(|(_, value)| *value == mode).unwrap().0;
    fs::write(file, name)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn new_profiles_use_catcher_and_existing_profiles_stay_put() {
        let base = std::env::temp_dir().join(format!("catcher-profile-{}", std::process::id()));
        fs::create_dir(&base).unwrap();
        assert_eq!(stable_profile(base.clone()), base.join("Catcher"));
        let old = base.join("Input Router");
        fs::create_dir(&old).unwrap();
        #[cfg(catcher_dev)]
        assert_eq!(profile(base.clone()), base.join("Catcher Dev"));
        assert_eq!(stable_profile(base.clone()), old);
        fs::remove_dir(old).unwrap();
        fs::remove_dir(base).unwrap();
    }

    #[test]
    fn auto_tracks_os_and_explicit_choices_override_it() {
        for os in [true, false] {
            assert_eq!(dark(decode("Auto"), os), os);
            assert_eq!(dark(decode("bad"), os), os);
            assert!(dark(decode("Dark"), os));
            assert!(!dark(decode("Light"), os));
        }
    }
}
