use crate::{State, media::Playback, model};
use handy_recorder::{CollectingSink, Recorder, RecorderConfig};
use std::{
    path::{Path, PathBuf},
    sync::mpsc,
    thread,
    time::Duration,
};
use transcribe_cpp::{Model, RunOptions};

#[derive(Default)]
pub struct Speech {
    pub model: Option<PathBuf>,
    pub status: String,
    pub busy: bool,
    pub stop: Option<mpsc::Sender<bool>>,
    pub pause_media: bool,
    pub recording: Option<thread::JoinHandle<()>>,
    pub cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

fn transcribe(path: &Path, samples: &[f32]) -> Result<String, String> {
    let model = Model::load(path).map_err(|e| e.to_string())?;
    let mut session = model.session().map_err(|e| e.to_string())?;
    let text = session
        .run(samples, &RunOptions::default())
        .map_err(|e| e.to_string())?
        .text;
    if text.trim().is_empty() {
        return Err("No speech detected.".into());
    }
    Ok(text.trim().into())
}

impl State {
    pub fn prepare(&mut self) {
        let Some(handle) = self.handle.clone() else {
            return;
        };
        if self.speech.busy {
            return;
        }
        self.speech.busy = true;
        self.speech.status = "Checking local speech model…".into();
        thread::spawn(move || {
            let result = model::prepare(|info| handle.update(move |s, _| s.speech.status = info));
            handle.update(move |s, _| {
                s.speech.busy = false;
                match result {
                    Ok((path, name)) => {
                        s.speech.model = Some(path);
                        s.speech.status = format!("{name} · On device");
                    }
                    Err(e) => s.speech.status = e,
                }
            });
        });
    }
    pub fn dictate(&mut self) {
        self.record(false);
    }
    pub fn dictate_global(&mut self) {
        self.record(true);
    }
    fn record(&mut self, global: bool) {
        if let Some(stop) = self.speech.stop.take() {
            let _ = stop.send(true);
            self.speech.status = "Transcribing locally…".into();
            return;
        }
        if self.speech.busy {
            return;
        }
        let Some(path) = self.speech.model.clone() else {
            self.prepare();
            return;
        };
        let Some(handle) = self.handle.clone() else {
            return;
        };
        let (send, recv) = mpsc::channel();
        self.speech.stop = Some(send);
        self.speech.busy = true;
        self.speech.status = "Starting microphone…".into();
        let pause = self.speech.pause_media;
        self.speech.cancel = Default::default();
        let cancel = self.speech.cancel.clone();
        self.speech.recording = Some(thread::spawn(move || {
            #[cfg(target_os = "macos")]
            let target = global
                .then(|| {
                    crate::keyboard::executable().ok().and_then(|path| {
                        std::process::Command::new(path)
                            .arg("--insert")
                            .stdin(std::process::Stdio::piped())
                            .spawn()
                            .ok()
                    })
                })
                .flatten();
            #[cfg(windows)]
            let target = global.then(crate::windows_keys::target);
            let result = (|| -> Result<String, String> {
                let (fail, failed) = mpsc::channel();
                let recorder =
                    Recorder::open_with_failure_handler(RecorderConfig::speech(), move |_| {
                        let _ = fail.send(());
                    })
                    .map_err(|e| format!("Microphone unavailable: {e}"))?;
                let media = Playback::pause(pause);
                if recv.try_recv().is_ok() {
                    return Err("Recording cancelled.".into());
                }
                recorder
                    .start(CollectingSink::new())
                    .map_err(|_| "Could not start microphone")?;
                handle.update(|s, _| s.speech.status = "Listening · Press again to stop".into());
                let start = std::time::Instant::now();
                let keep = loop {
                    if failed.try_recv().is_ok() {
                        return Err("Microphone disconnected.".into());
                    }
                    match recv.recv_timeout(Duration::from_millis(100)) {
                        Ok(keep) => break keep,
                        Err(mpsc::RecvTimeoutError::Disconnected) => break false,
                        Err(_) if start.elapsed() >= Duration::from_secs(120) => break true,
                        _ => {}
                    }
                };
                let stopped = recorder.stop().map_err(|e| e.to_string())?;
                drop(recorder);
                drop(media);
                if !keep {
                    return Err("Recording cancelled.".into());
                }
                if !stopped.is_complete() {
                    return Err("Microphone interrupted. Try again.".into());
                }
                let samples = stopped.sink.into_samples();
                if samples.len() < 2400 {
                    return Err("Recording too short.".into());
                }
                transcribe(&path, &samples)
            })();
            let cancelled = move || cancel.load(std::sync::atomic::Ordering::Acquire);
            #[cfg(target_os = "macos")]
            let inserted = target.is_some_and(|mut process| {
                use std::io::Write;
                if let Some(mut input) = process.stdin.take()
                    && let Ok(text) = &result
                    && !cancelled()
                {
                    let _ = input.write_all(text.as_bytes());
                }
                process.wait().is_ok_and(|s| s.success())
            });
            #[cfg(windows)]
            let inserted = target.is_some_and(|target| {
                result
                    .as_ref()
                    .is_ok_and(|text| !cancelled() && crate::windows_keys::insert(target, text))
            });
            handle.update(move |s, tx| {
                s.speech.stop = None;
                s.speech.busy = false;
                if cancelled() {
                    s.speech.status = "Recording cancelled.".into();
                    return;
                }
                match result {
                    Ok(_) if inserted => s.speech.status = "Dictation inserted.".into(),
                    Ok(text) => {
                        s.draft.insert(&text);
                        s.speech.status = "Transcribed on device".into();
                        s.show_capture(tx);
                    }
                    Err(e) => {
                        s.speech.status = e;
                        if global {
                            s.show_capture(tx);
                        }
                    }
                }
            });
        }));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    #[ignore = "Requires a verified model and an IR_TEST_PCM 16kHz mono f32 fixture"]
    fn english() {
        let path = super::model::prepare(|_| {}).unwrap().0;
        let audio = std::fs::read(std::env::var("IR_TEST_PCM").unwrap()).unwrap();
        let samples = audio
            .as_chunks::<4>()
            .0
            .iter()
            .map(|v| f32::from_le_bytes(*v))
            .collect::<Vec<_>>();
        let text = super::transcribe(&path, &samples).unwrap();
        println!("{text}");
        assert!(text.to_lowercase().contains("quick brown fox"));
    }
}
