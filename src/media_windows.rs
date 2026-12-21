use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession, GlobalSystemMediaTransportControlsSessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus,
};
use windows::Win32::Foundation::RPC_E_CHANGED_MODE;
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize};

struct WinRtGuard {
    should_uninitialize: bool,
}

impl WinRtGuard {
    fn initialize() -> Result<Self, String> {
        match unsafe { RoInitialize(RO_INIT_MULTITHREADED) } {
            Ok(()) => Ok(Self {
                should_uninitialize: true,
            }),
            Err(err) if err.code() == RPC_E_CHANGED_MODE => Ok(Self {
                should_uninitialize: false,
            }),
            Err(err) => Err(format!("Failed to initialize WinRT: {err}")),
        }
    }
}

impl Drop for WinRtGuard {
    fn drop(&mut self) {
        if self.should_uninitialize {
            unsafe { RoUninitialize() };
        }
    }
}

type Session = GlobalSystemMediaTransportControlsSession;
type Status = GlobalSystemMediaTransportControlsSessionPlaybackStatus;
// Retain the actual session, not just its app id. Two players can share one id.
pub struct Sessions {
    players: Vec<(Session, Option<String>)>,
    _guard: WinRtGuard,
}
fn title(session: &Session) -> Option<String> {
    Some(
        session
            .TryGetMediaPropertiesAsync()
            .ok()?
            .get()
            .ok()?
            .Title()
            .ok()?
            .to_string(),
    )
}
pub fn pause() -> Option<Sessions> {
    let guard = WinRtGuard::initialize().ok()?;
    let manager = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
        .ok()?
        .get()
        .ok()?;
    let list = manager.GetSessions().ok()?;
    let mut players = Vec::new();
    for i in 0..list.Size().ok()? {
        let Ok(session) = list.GetAt(i) else { continue };
        let Ok(info) = session.GetPlaybackInfo() else {
            continue;
        };
        if info.PlaybackStatus().ok() != Some(Status::Playing)
            || !info
                .Controls()
                .and_then(|c| c.IsPauseEnabled())
                .unwrap_or(false)
        {
            continue;
        }
        let item = title(&session);
        if session
            .TryPauseAsync()
            .and_then(|a| a.get())
            .unwrap_or(false)
        {
            players.push((session, item));
        }
    }
    Some(Sessions {
        players,
        _guard: guard,
    })
}
pub fn resume(paused: Option<Sessions>) {
    let Some(sessions) = paused else { return };
    for (session, item) in &sessions.players {
        let Ok(info) = session.GetPlaybackInfo() else {
            continue;
        };
        if info.PlaybackStatus().ok() == Some(Status::Paused)
            && info
                .Controls()
                .and_then(|c| c.IsPlayEnabled())
                .unwrap_or(false)
            && title(session) == *item
        {
            let _ = session.TryPlayAsync().and_then(|a| a.get());
        }
    }
}
