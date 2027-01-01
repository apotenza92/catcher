//! One worker owns the media session(s) for exactly one recording.
use std::{sync::mpsc, thread};
#[cfg(windows)]
#[path = "media_windows.rs"]
mod platform;
#[cfg(target_os = "linux")]
#[path = "media_linux.rs"]
mod platform;
#[cfg(target_os = "macos")]
#[path = "media_macos.rs"]
mod platform;

pub fn pause_hint() -> &'static str {
    #[cfg(target_os = "macos")]
    if platform::tool().is_none() {
        return "Install with brew install media-control to enable.";
    }
    "Only pause active playback."
}

pub struct Playback {
    stop: Option<mpsc::Sender<()>>,
    worker: Option<thread::JoinHandle<()>>,
}
impl Playback {
    pub fn start(resume: bool) -> Self {
        Self::spawn(resume, platform::pause, platform::resume)
    }
    fn spawn<T: 'static>(
        resume: bool,
        pause: impl FnOnce() -> T + Send + 'static,
        play: impl FnOnce(T) + Send + 'static,
    ) -> Self {
        let (stop, rx) = mpsc::channel();
        let worker = thread::Builder::new()
            .name("media".into())
            .spawn(move || {
                if rx.try_recv().is_ok() {
                    return;
                }
                let paused = pause();
                // Stop may already be queued after a quick tap or a cancelled recording.
                let _ = rx.recv();
                if resume {
                    play(paused)
                }
            })
            .ok();
        Self {
            stop: Some(stop),
            worker,
        }
    }
    pub fn stop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
    }
}
impl Drop for Playback {
    fn drop(&mut self) {
        self.stop();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stop_during_pause_obeys_resume_preference() {
        for resume in [false, true] {
            let (started, start) = mpsc::channel();
            let (sent, received) = mpsc::channel();
            let guard = Playback::spawn(
                resume,
                move || {
                    started.send(()).unwrap();
                    thread::sleep(std::time::Duration::from_millis(20));
                    vec![1, 3]
                },
                move |players| sent.send(players).unwrap(),
            );
            start.recv().unwrap();
            drop(guard);
            assert_eq!(received.try_recv().ok(), resume.then_some(vec![1, 3]));
        }
    }
}
