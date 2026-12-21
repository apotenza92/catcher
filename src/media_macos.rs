use serde_json::Value;
use std::{path::Path, process::Command};
#[derive(PartialEq, Debug)]
pub struct Track {
    pid: i64,
    app: String,
    id: String,
}
pub(super) fn tool() -> Option<&'static str> {
    [
        "/opt/homebrew/bin/media-control",
        "/usr/local/bin/media-control",
    ]
    .into_iter()
    .find(|p| Path::new(p).is_file())
}
fn parse(v: &Value) -> Option<(Track, bool)> {
    let rate = v.get("playbackRate")?.as_f64()?;
    // Chromium can rotate the content identifier on pause and again on play.
    let id = ["title", "contentItemIdentifier"]
        .iter()
        .find_map(|key| v.get(key)?.as_str().filter(|s| !s.is_empty()))?;
    Some((
        Track {
            pid: v.get("processIdentifier")?.as_i64()?,
            app: v.get("bundleIdentifier")?.as_str()?.into(),
            id: id.into(),
        },
        rate > 0.01,
    ))
}
fn current() -> Option<(Track, bool)> {
    let out = Command::new(tool()?)
        .args(["get", "--no-artwork", "--allow-missing-title"])
        .output()
        .ok()?;
    parse(&serde_json::from_slice(&out.stdout).ok()?)
}
fn command(action: &str) -> bool {
    tool().is_some_and(|path| {
        Command::new(path)
            .arg(action)
            .status()
            .is_ok_and(|s| s.success())
    })
}
pub fn pause() -> Option<Track> {
    let (track, true) = current()? else {
        return None;
    };
    if !command("pause") {
        return None;
    }
    // Wait for acknowledgement on the media worker, including on quick taps.
    for _ in 0..8 {
        std::thread::sleep(std::time::Duration::from_millis(40));
        if let Some((now, false)) = current()
            && now == track
        {
            return Some(track);
        }
    }
    None
}
pub fn resume(paused: Option<Track>) {
    if let Some(track) = paused
        && current() == Some((track, false))
    {
        command("play");
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stale_playing_flag_never_starts_media() {
        let mut info = serde_json::json!({"processIdentifier":123,"bundleIdentifier":"player","title":"track","playing":true,"playbackRate":0});
        let (track, playing) = parse(&info).unwrap();
        assert!(!playing);
        info["contentItemIdentifier"] = "new id".into();
        assert_eq!(parse(&info).unwrap().0, track);
        info["title"] = "other".into();
        assert_ne!(parse(&info).unwrap().0, track);
        info["playbackRate"] = Value::Null;
        assert!(parse(&info).is_none());
    }
}
