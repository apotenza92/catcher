//! Discover the same launch targets used by capture. A missing icon never
//! turns an installed app into an unavailable destination.
use rune::Shape;
use std::{path::PathBuf, process::Command, sync::OnceLock};

pub const SIDE: u32 = 20;
type Paths = [Option<PathBuf>; crate::capture::APPS.len()];
static ICONS: OnceLock<[Option<Shape>; crate::capture::APPS.len()]> = OnceLock::new();

pub fn get(index: usize) -> Option<&'static Shape> {
    ICONS.get()?[index].as_ref()
}

pub fn load() -> Vec<usize> {
    let mut paths = locations();
    // A registered app may be unusable on one machine. An exact path keeps
    // an excluded Store build from hiding its replacement after an update.
    if let Ok(blocked) = crate::appearance::path()
        .map(|p| p.with_file_name("unavailable-apps"))
        .and_then(std::fs::read_to_string)
    {
        for slot in &mut paths {
            if slot
                .as_ref()
                .is_some_and(|p| blocked.lines().any(|line| std::path::Path::new(line) == p))
            {
                *slot = None;
            }
        }
    }
    let installed = paths
        .iter()
        .enumerate()
        .filter_map(|(i, p)| p.as_ref().map(|_| i))
        .collect();
    ICONS.get_or_init(|| {
        paths.map(|path| {
            let (w, h, data) = rune::image::app_icon_rgba(&path?, SIDE).ok()?;
            bitmap(w, h, &data, SIDE)
        })
    });
    installed
}

#[cfg(not(windows))]
fn locations() -> Paths {
    #[cfg(target_os = "macos")]
    let output = crate::keyboard::executable()
        .ok()
        .and_then(|exe| Command::new(exe).arg("--destinations").output().ok());
    #[cfg(target_os = "linux")]
    let output = Command::new("/usr/bin/python3")
        .args([
            "-I",
            "-c",
            include_str!("../native/linux/capture.py"),
            "--destinations",
        ])
        .output()
        .ok();
    output
        .filter(|o| o.status.success())
        .and_then(|o| serde_json::from_slice(&o.stdout).ok())
        .unwrap_or_default()
}

#[cfg(windows)]
fn locations() -> Paths {
    use std::os::windows::process::CommandExt;
    let mut paths = Paths::default();
    for (i, scheme) in ["t3code", "codex", "claude"].iter().enumerate() {
        paths[i] = crate::capture_windows::destination(i, scheme);
    }
    // Hermes uses a Start menu entry rather than a URL protocol.
    let roots = [
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .map(|p| p.join("Programs")),
        std::env::var_os("ProgramFiles").map(PathBuf::from),
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from),
    ];
    let hermes = roots.into_iter().flatten().find_map(|root| {
        [
            "Hermes Agent/Hermes Agent.exe",
            "hermes-agent/Hermes Agent.exe",
            "Hermes Agent (Nightly)/Hermes Agent (Nightly).exe",
        ]
        .into_iter()
        .map(|name| root.join(name))
        .find(|p| p.is_file())
    });
    if let Some(path) = hermes {
        let probe = "if (!(Get-StartApps | Where-Object { $_.Name -in 'Hermes Agent','Hermes Agent (Nightly)' })) {exit 1}";
        if Command::new("powershell.exe")
            .creation_flags(0x08000000)
            .args(["-NoProfile", "-NonInteractive", "-Command", probe])
            .status()
            .is_ok_and(|s| s.success())
        {
            paths[3] = Some(path);
        }
    }
    paths
}

// Rune's Metal overlay leaves bitmap nodes blank. Cache horizontal runs
// as a single canvas per app so drawing doesn't need an image upload.
pub fn bitmap(width: u32, height: u32, data: &[u8], side: u32) -> Option<Shape> {
    if width == 0 || height == 0 {
        return None;
    }
    let left = (side as f32 - width as f32) / 2.;
    let top = (side as f32 - height as f32) / 2.;
    let mut icon = Shape::new();
    for (y, row) in data
        .as_chunks::<4>()
        .0
        .chunks_exact(width as usize)
        .enumerate()
    {
        let mut x = 0;
        while x < row.len() {
            let [r, g, b, a] = row[x];
            let mut end = x + 1;
            while end < row.len() && row[end] == row[x] {
                end += 1;
            }
            if a != 0 {
                icon = icon.rect(
                    [left + x as f32, top + y as f32, (end - x) as f32, 1.],
                    rune::Color::srgba_u8(r, g, b, a),
                );
            }
            x = end;
        }
    }
    (!icon.ops.is_empty()).then_some(icon)
}

#[cfg(all(test, target_os = "macos"))]
#[test]
#[ignore = "Requires all four desktop applications"]
fn installed_icons() {
    assert_eq!(load(), vec![0, 1, 2, 3]);
    for (i, name) in crate::capture::APPS.iter().enumerate() {
        assert!(get(i).is_some(), "{name}");
    }
}
