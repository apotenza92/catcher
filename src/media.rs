//! Keep the pause token on the recorder thread. Only resume a player we paused.
#[cfg(windows)]
#[path = "media_windows.rs"]
mod platform;

#[cfg(target_os = "macos")]
mod platform {
    use std::process::Command;
    // Script only running players, and use explicit commands so an already
    // paused player can never be started by the pause operation.
    fn control(id: &str, action: &str) -> Result<String, String> {
        let script = format!(
            r#"with timeout of 2 seconds
if application id "{id}" is running then
tell application id "{id}"
{action}
end tell
end if
end timeout"#
        );
        let result = Command::new("/usr/bin/osascript")
            .args(["-e", &script])
            .output()
            .map_err(|e| e.to_string())?;
        if !result.status.success() {
            return Err("Playback control unavailable".into());
        }
        Ok(String::from_utf8_lossy(&result.stdout).trim().to_string())
    }
    pub fn pause_active_session() -> Result<Option<String>, String> {
        for (id, property) in [
            ("com.apple.Music", "persistent ID"),
            ("com.spotify.client", "id"),
        ] {
            let action = format!(
                "if player state is playing then\nset token to {property} of current track\npause\nreturn token\nend if"
            );
            if let Ok(track) = control(id, &action)
                && !track.is_empty()
            {
                return Ok(Some(format!("{id}|{track}")));
            }
        }
        Ok(None)
    }
    pub fn resume_session(token: &str) -> Result<(), String> {
        let Some((id, track)) = token.split_once('|') else {
            return Ok(());
        };
        let prop = if id == "com.apple.Music" {
            "persistent ID"
        } else {
            "id"
        };
        let current = control(
            id,
            &format!("if player state is paused then return {prop} of current track"),
        )?;
        if current == track {
            control(id, "if player state is paused then play")?;
        }
        Ok(())
    }
}
pub struct Playback(Option<String>);
impl Playback {
    pub fn pause(enabled: bool) -> Self {
        Self(if enabled {
            platform::pause_active_session().ok().flatten()
        } else {
            None
        })
    }
}
impl Drop for Playback {
    fn drop(&mut self) {
        if let Some(token) = self.0.take() {
            let _ = platform::resume_session(&token);
        }
    }
}
