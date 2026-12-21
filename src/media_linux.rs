// Each call addresses a unique bus owner, so closing/restarting a player cannot
// cause Play to launch a replacement. Ignore playerctld's duplicate proxy.
use std::process::Command;
const DBUS: &str = "org.freedesktop.DBus";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
fn call(dest: &str, method: &str, args: &[&str]) -> Option<String> {
    let path = if dest == DBUS {
        "/org/freedesktop/DBus"
    } else {
        "/org/mpris/MediaPlayer2"
    };
    let result = Command::new("gdbus")
        .args([
            "call",
            "--session",
            "--timeout",
            "2",
            "--dest",
            dest,
            "--object-path",
            path,
            "--method",
            method,
        ])
        .args(args)
        .output()
        .ok()?;
    result
        .status
        .success()
        .then(|| String::from_utf8_lossy(&result.stdout).into_owned())
}
fn property(dest: &str, name: &str) -> Option<String> {
    call(dest, "org.freedesktop.DBus.Properties.Get", &[PLAYER, name])
}
fn status(dest: &str) -> Option<String> {
    Some(
        property(dest, "PlaybackStatus")?
            .split('\'')
            .nth(1)?
            .to_owned(),
    )
}
fn track(dest: &str) -> Option<String> {
    let meta = property(dest, "Metadata")?;
    ["mpris:trackid", "xesam:title"].iter().find_map(|key| {
        meta.split_once(key)?
            .1
            .split('\'')
            .nth(2)
            .map(str::to_owned)
    })
}
pub type Sessions = Vec<(String, Option<String>)>;
pub fn pause() -> Sessions {
    let names = call(DBUS, "org.freedesktop.DBus.ListNames", &[]).unwrap_or_default();
    let mut sessions = vec![];
    for name in names.split('\'').filter(|s| {
        s.starts_with("org.mpris.MediaPlayer2.") && *s != "org.mpris.MediaPlayer2.playerctld"
    }) {
        let Some(owner) = call(DBUS, "org.freedesktop.DBus.GetNameOwner", &[name])
            .and_then(|s| s.split('\'').nth(1).map(str::to_owned))
        else {
            continue;
        };
        if status(&owner).as_deref() != Some("Playing") {
            continue;
        }
        let id = track(&owner);
        if call(&owner, "org.mpris.MediaPlayer2.Player.Pause", &[]).is_some() {
            sessions.push((owner, id));
        }
    }
    sessions
}
pub fn resume(sessions: Sessions) {
    for (owner, id) in sessions {
        if status(&owner).as_deref() == Some("Paused") && track(&owner) == id {
            call(&owner, "org.mpris.MediaPlayer2.Player.Play", &[]);
        }
    }
}
