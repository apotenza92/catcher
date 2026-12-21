// Handy da0efb5e Earshot timing, adapted for arbitrary recorder chunk sizes.
const FRAME: usize = 256; // 16 ms at 16 kHz
const PRE: usize = 450usize.div_ceil(16);
const ONSET: usize = 60usize.div_ceil(16);

#[derive(Default)]
struct Gate {
    onset: usize,
    tail: Option<usize>,
    emitted: usize,
    samples: Vec<f32>,
}

impl Gate {
    fn step(&mut self, raw: &[f32], end: usize, voice: bool, tail: usize) {
        let mut start = end.saturating_sub(FRAME);
        match (self.tail, voice) {
            (None, false) => {
                self.onset = 0;
                return;
            }
            (None, true) => {
                self.onset += 1;
                if self.onset < ONSET {
                    return;
                }
                self.onset = 0;
                start = start.saturating_sub(PRE * FRAME);
                self.tail = Some(tail);
            }
            (Some(_), true) => self.tail = Some(tail),
            (Some(0), false) => {
                self.tail = None;
                return;
            }
            (Some(left), false) => self.tail = Some(left - 1),
        }
        self.samples
            .extend_from_slice(&raw[start.max(self.emitted)..end]);
        self.emitted = end;
    }
}

#[derive(Default)]
pub struct Audio {
    detector: Option<Box<earshot::Detector>>,
    raw: Vec<f32>,
    offline: Gate,
    preview: Gate,
}

impl Audio {
    pub fn new(enabled: bool) -> Self {
        Self {
            detector: enabled.then(earshot::Detector::default_boxed),
            ..Default::default()
        }
    }
    pub fn push(&mut self, chunk: &[f32]) -> &[f32] {
        let start = self.raw.len() / FRAME * FRAME;
        self.raw.extend_from_slice(chunk);
        let Some(detector) = &mut self.detector else {
            return &self.raw;
        };
        for offset in (start + FRAME..=self.raw.len()).step_by(FRAME) {
            let input: &[f32; FRAME] = self.raw[offset - FRAME..offset].try_into().unwrap();
            let frame = input.map(|v| if v.is_finite() { v.clamp(-1., 1.) } else { 0. });
            let voice = detector.predict_f32(&frame) >= 0.5;
            self.preview
                .step(&self.raw, offset, voice, 1650usize.div_ceil(16));
            self.offline
                .step(&self.raw, offset, voice, 450usize.div_ceil(16));
        }
        &self.preview.samples
    }
    pub fn finish(mut self) -> Vec<f32> {
        if self.detector.is_none() {
            return self.raw;
        }
        if self.offline.tail.is_some() {
            self.offline
                .samples
                .extend_from_slice(&self.raw[self.offline.emitted..]);
        }
        self.offline.samples
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn silence_and_bypass() {
        let raw = vec![0.; 32001];
        let mut enabled = Audio::new(true);
        let mut disabled = Audio::new(false);
        for chunk in raw.chunks(191) {
            enabled.push(chunk);
            disabled.push(chunk);
        }
        assert!(enabled.finish().is_empty());
        assert_eq!(disabled.finish(), raw);
    }
    #[test]
    fn pre_roll_never_duplicates_previous_tail() {
        let raw: Vec<_> = (0..FRAME * 100).map(|n| n as f32).collect();
        let mut gate = Gate::default();
        for frame in 1..=100 {
            gate.step(
                &raw,
                frame * FRAME,
                (40..=45).contains(&frame) || (51..=60).contains(&frame),
                3,
            );
        }
        assert_eq!(gate.samples, raw[(43 - PRE - 1) * FRAME..63 * FRAME]);
    }
}
