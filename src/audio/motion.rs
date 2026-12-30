use super::AudioFrame;

const HOLD: f32 = 0.10;
const RELEASE: f32 = 1.60;
const ATTACK: f32 = 0.55;

/// Keep the visual clock separate from playback, UI and recording time.
#[derive(Default)]
pub(super) struct Motion {
    pub output: AudioFrame,
    origin: AudioFrame,
    active: bool,
    elapsed: f32,
    quiet: f32,
}

impl Motion {
    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn update(&mut self, signal: Option<&AudioFrame>, dt: f32, speed: f32) -> &AudioFrame {
        self.quiet = if signal.is_some() {
            0.0
        } else {
            self.quiet + dt
        };
        if self.active && self.quiet > 0.0 && self.quiet < HOLD {
            self.output.time += dt * speed * self.output.motion;
            return &self.output;
        }

        let active = signal.is_some();
        if self.active != active {
            self.origin.clone_from(&self.output);
            self.elapsed = 0.0;
            self.active = active;
        }
        self.elapsed += dt;
        let duration = if active { ATTACK } else { RELEASE };
        let p = (self.elapsed / duration).min(1.0);
        let blend = p * p * (3.0 - 2.0 * p);
        let time = self.output.time;
        let swell = self.output.swell;
        if let Some(frame) = signal {
            self.output.clone_from(frame);
            self.output.motion = 1.0;
        } else {
            self.output = AudioFrame::default();
        }
        if p < 1.0 {
            self.output.blend_from(&self.origin, blend);
        }
        // Ambient lighting follows phrases instead of flashing on individual beats.
        if active {
            let target = 0.65 * self.output.energy + 0.35 * self.output.bass;
            let tau = if target > swell { 0.55 } else { 0.95 };
            self.output.swell = swell + (target - swell) * (1.0 - (-dt / tau).exp());
        } else {
            self.output.swell = self.origin.swell * (1.0 - blend);
        }
        if self.output.motion > 0.0 {
            self.output.time = time + dt * speed * self.output.motion;
        }
        &self.output
    }
}

impl AudioFrame {
    fn blend_from(&mut self, start: &Self, amount: f32) {
        let lerp = |a: f32, b: f32| a + (b - a) * amount;
        for (out, from) in [
            (&mut self.bars[..], &start.bars[..]),
            (&mut self.bars_l[..], &start.bars_l[..]),
            (&mut self.peaks[..], &start.peaks[..]),
            (&mut self.waveform[..], &start.waveform[..]),
            (&mut self.waveform_l[..], &start.waveform_l[..]),
            (&mut self.waveform_r[..], &start.waveform_r[..]),
        ] {
            for (v, &a) in out.iter_mut().zip(from) {
                *v = lerp(a, *v);
            }
        }
        self.bass = lerp(start.bass, self.bass);
        self.mid = lerp(start.mid, self.mid);
        self.treble = lerp(start.treble, self.treble);
        self.energy = lerp(start.energy, self.energy);
        self.beat = lerp(start.beat, self.beat);
        self.motion = lerp(start.motion, self.motion);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::{AudioAnalyzer, SharedAudioBuffer, FFT_SIZE};

    #[test]
    fn paused_and_silent_streams_settle_and_restart() {
        for paused in [false, true] {
            for fps in [30, 60, 144] {
                let dt = 1.0 / fps as f32;
                let mut analyzer = AudioAnalyzer::new();
                let buffer = SharedAudioBuffer::new();
                let samples: Vec<_> = (0..FFT_SIZE)
                    .map(|i| (i as f32 * 0.14).sin() * 0.25)
                    .collect();
                let quiet = [0.0; FFT_SIZE];
                for _ in 0..fps {
                    buffer.push_stereo_slice(&samples, &samples);
                    analyzer.update(&buffer, dt, 1.0);
                }
                let mut previous = analyzer.motion.output.clone();
                assert_eq!(previous.motion, 1.0);
                assert!(previous.energy > 0.0);
                for i in 0..fps * 2 {
                    if !paused {
                        buffer.push_stereo_slice(&quiet, &quiet);
                    }
                    let f = analyzer.update(&buffer, dt, 1.0);
                    assert!(f.motion <= previous.motion);
                    assert!(previous.motion - f.motion < 0.04);
                    if i == fps {
                        assert!((0.2..0.8).contains(&f.motion));
                        assert!(f.energy > 0.0);
                    }
                    previous.clone_from(f);
                }
                assert_eq!(previous.motion, 0.0);
                assert_eq!(previous.time, 0.0);
                assert_eq!(previous.energy, 0.0);
                assert_eq!(previous.bars, [0.0; super::super::NUM_BARS]);
                assert!(previous.waveform.iter().all(|v| *v == 0.0));
                for _ in 0..fps {
                    buffer.push_stereo_slice(&samples, &samples);
                    let f = analyzer.update(&buffer, dt, 1.0);
                    assert!(f.motion >= previous.motion);
                    assert!(f.motion - previous.motion < 0.10);
                    previous.clone_from(f);
                }
                assert_eq!(previous.motion, 1.0);
            }
        }
    }

    #[test]
    fn short_gap_and_interrupted_release_stay_continuous() {
        let mut m = Motion::default();
        let mut frame = AudioFrame::default();
        frame.bars[0] = 1.0;
        for _ in 0..100 {
            m.update(Some(&frame), 0.01, 1.0);
        }
        for _ in 0..6 {
            assert_eq!(m.update(None, 0.01, 1.0).bars[0], 1.0);
        }
        for _ in 0..84 {
            m.update(None, 0.01, 1.0);
        }
        let before = m.output.bars[0];
        assert!((0.4..0.6).contains(&before));
        let resumed = m.update(Some(&frame), 0.01, 1.0);
        assert!(resumed.bars[0] > before && resumed.bars[0] - before < 0.01);
    }

    #[test]
    fn noise_after_music_cannot_restart_motion() {
        let mut analyzer = AudioAnalyzer::new();
        let buffer = SharedAudioBuffer::new();
        let mut samples = [0.0; FFT_SIZE];
        for i in 0..240 {
            for (j, v) in samples.iter_mut().enumerate() {
                let t = (i * FFT_SIZE + j) as f32;
                // Simulate DC bias, faint mains hum and an occasional isolated spike.
                *v = 0.006 + 0.0012 * (t * 0.006545).sin();
                if j == 140 && i % 12 == 0 {
                    *v += 0.012;
                }
                if i < 60 || i >= 200 {
                    *v += 0.009 * (t * 0.0576).sin();
                }
            }
            buffer.push_stereo_slice(&samples, &samples);
            let f = analyzer.update(&buffer, 1.0 / 60.0, 1.0);
            if i == 59 || i == 239 {
                assert_eq!(f.motion, 1.0);
            }
            if (170..200).contains(&i) {
                assert_eq!(f.motion, 0.0);
                assert_eq!(f.time, 0.0);
                assert!(f
                    .bars
                    .iter()
                    .chain(&f.peaks)
                    .chain(&f.waveform)
                    .all(|v| *v == 0.0));
            }
        }
    }

    #[test]
    fn ambient_light_filters_single_beats_and_settles() {
        let mut motion = Motion::default();
        let mut f = AudioFrame::default();
        for _ in 0..60 {
            motion.update(Some(&f), 1.0 / 60.0, 1.0);
        }
        f.bass = 1.0;
        f.energy = 1.0;
        f.beat = 1.0;
        let first = motion.update(Some(&f), 1.0 / 60.0, 1.0).swell;
        assert!(first > 0.0 && first < 0.04);
        for _ in 0..60 {
            motion.update(Some(&f), 1.0 / 60.0, 1.0);
        }
        assert!(motion.output.swell > 0.8);
        for _ in 0..120 {
            let prev = motion.output.swell;
            let light = motion.update(None, 1.0 / 60.0, 1.0).swell;
            assert!(light <= prev && prev - light < 0.02);
        }
        assert_eq!(motion.output.swell, 0.0);
    }
}
