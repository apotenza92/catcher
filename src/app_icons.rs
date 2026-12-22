// Resolve icons once per launch, outside the HUD's render path.
use rune::Shape;
use std::{path::PathBuf, sync::OnceLock};

pub const SIDE: u32 = 20;
static ICONS: OnceLock<[Option<Shape>; crate::capture::APPS.len()]> = OnceLock::new();

pub fn get(index: usize) -> Option<&'static Shape> {
    ICONS.get()?[index].as_ref()
}

pub fn load() {
    ICONS.get_or_init(|| {
        let (roots, names) = locations();
        names.map(|choices| {
            choices.iter().find_map(|name| {
                roots.iter().find_map(|root| {
                    let path = root.join(name);
                    if !path.is_file() && !path.is_dir() {
                        return None;
                    }
                    let (w, h, data) = rune::image::app_icon_rgba(&path, SIDE).ok()?;
                    bitmap(w, h, &data, SIDE)
                })
            })
        })
    });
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

type Locations = (
    Vec<PathBuf>,
    [&'static [&'static str]; crate::capture::APPS.len()],
);

#[cfg(target_os = "macos")]
fn locations() -> Locations {
    let mut roots = vec![PathBuf::from("/Applications")];
    if let Some(home) = std::env::var_os("HOME") {
        roots.push(PathBuf::from(home).join("Applications"));
    }
    (
        roots,
        [
            &["T3 Code.app", "T3 Code (Nightly).app"],
            &["ChatGPT.app", "Codex.app"],
            &["Claude.app"],
            &["Hermes Agent.app", "Hermes.app"],
        ],
    )
}

#[cfg(target_os = "linux")]
fn locations() -> Locations {
    let user = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")));
    let dirs =
        std::env::var_os("XDG_DATA_DIRS").unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    let roots = user
        .into_iter()
        .chain(std::env::split_paths(&dirs))
        .map(|p| p.join("applications"))
        .collect();
    (
        roots,
        [
            &["t3-code.desktop", "t3-code-nightly.desktop"],
            &["chatgpt.desktop"],
            &["claude-desktop.desktop", "claude.desktop"],
            &[
                "hermes-agent.desktop",
                "hermes.desktop",
                "com.nousresearch.hermes-bundled.desktop",
            ],
        ],
    )
}

#[cfg(windows)]
fn locations() -> Locations {
    let mut roots = Vec::new();
    if let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
        roots.push(local.join("Programs"));
        roots.push(local);
    }
    roots.extend(std::env::var_os("ProgramFiles").map(PathBuf::from));
    (
        roots,
        [
            &[
                "T3 Code/T3 Code.exe",
                "T3 Code (Nightly)/T3 Code (Nightly).exe",
                "t3-code/T3 Code.exe",
                "t3code/T3 Code (Nightly).exe",
            ],
            &["ChatGPT/ChatGPT.exe", "OpenAI/ChatGPT.exe"],
            &["Claude/Claude.exe"],
            &[
                "Hermes Agent/Hermes Agent.exe",
                "hermes-agent/Hermes Agent.exe",
            ],
        ],
    )
}

#[cfg(all(test, target_os = "macos"))]
#[test]
#[ignore = "Requires all four desktop applications"]
fn installed_icons() {
    load();
    for (i, name) in crate::capture::APPS.iter().enumerate() {
        assert!(get(i).is_some(), "{name}");
    }
}
