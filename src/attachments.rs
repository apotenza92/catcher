//! Quick Capture references dropped files in place. Only clipboard pixels need a local file.
use rune::ClipboardContent;
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    time::SystemTime,
};

fn directory() -> io::Result<PathBuf> {
    #[cfg(test)]
    let path = std::env::temp_dir().join(format!("catcher-test-files-{}", std::process::id()));
    #[cfg(not(test))]
    let path = crate::appearance::path()?.with_file_name("Attachments");
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.recursive(true).create(&path)?;
    Ok(path)
}

pub fn restore() -> Vec<PathBuf> {
    let Ok(dir) = directory() else { return vec![] };
    let files: Vec<PathBuf> = fs::read(dir.join("draft.json"))
        .ok()
        .and_then(|data| serde_json::from_slice(&data).ok())
        .unwrap_or_default();
    // Leave recently handed-off images available for delayed clipboard consumers.
    for item in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = item.path();
        if item.file_name().to_string_lossy().starts_with("Paste-")
            && path.extension().is_some_and(|s| s == "png")
            && !files.contains(&path)
            && item
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.elapsed().ok())
                .is_some_and(|age| age.as_secs() > 86400)
        {
            let _ = fs::remove_file(path);
        }
    }
    files
}

pub fn save(files: &[PathBuf]) -> io::Result<()> {
    let root = directory()?;
    let tmp = root.join("draft.tmp");
    fs::write(&tmp, serde_json::to_vec(files)?)?;
    fs::rename(tmp, root.join("draft.json"))
}

pub fn image(bytes: &[u8]) -> io::Result<PathBuf> {
    let stamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let path = directory()?.join(format!("Paste-{stamp}.png"));
    let mut file = fs::File::create_new(&path)?;
    file.write_all(bytes)?;
    Ok(path)
}

pub fn name(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let safe: String = name.chars().filter(|c| !c.is_control()).collect();
    if safe.chars().count() <= 28 {
        safe
    } else {
        format!(
            "{}…{}",
            safe.chars().take(16).collect::<String>(),
            safe.chars()
                .skip(safe.chars().count() - 10)
                .collect::<String>()
        )
    }
}

pub fn clipboard(draft: &str, files: &[PathBuf]) -> ClipboardContent {
    let content = ClipboardContent::new(if draft.is_empty() && !files.is_empty() {
        files[0]
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    } else {
        draft.into()
    });
    #[cfg(not(target_os = "macos"))]
    if !files.is_empty() {
        let mut content = content.with_files(files.iter().cloned());
        if let [file] = files
            && file
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
            && file.metadata().is_ok_and(|m| m.len() <= 16 * 1024 * 1024)
            && let Some(image) = fs::read(file).ok().and_then(rune::ClipboardImage::from_png)
        {
            content = content.with_image(image);
        }
        return content;
    }
    content
}

#[cfg(test)]
pub fn cleanup_test_files() {
    fs::remove_dir_all(directory().unwrap()).unwrap();
}

pub const SIDE: u32 = 56;
pub struct Preview {
    pub shape: rune::Shape,
    pub width: f32,
    pub height: f32,
}
pub fn is_image(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "png" | "jpg" | "jpeg" | "webp" | "gif"
            )
        })
}
pub fn preview(path: &Path) -> Option<Preview> {
    if !is_image(path) || path.metadata().ok()?.len() > 32 * 1024 * 1024 {
        return None;
    }
    let bytes = fs::read(path).ok()?;
    let limits = rune::image::ImageLimits::new()
        .with_max_source_pixels(32_000_000)
        .with_first_frame_only(true);
    let (w, h, rgba) = rune::image::raster_rgba_contain(&bytes, SIDE, SIDE, limits).ok()?;
    Some(Preview {
        shape: crate::app_icons::bitmap(w, h, &rgba, SIDE)?,
        width: w as f32,
        height: h as f32,
    })
}
