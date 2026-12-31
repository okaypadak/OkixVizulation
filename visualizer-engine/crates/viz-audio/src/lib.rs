//! VPF Audio Standard v1 DSP reference analyzer (48 kHz, FFT 2048, Hann window, hop 512).

pub mod decode;
pub mod live;
pub mod wav;

pub use decode::decode_audio_file;
pub use live::{list_capture_devices, LiveCapture, LivePlayer};
pub use wav::{decode_wav_bytes, decode_wav_file, sample_features_at, write_wav_mono_i16, DecodedAudio};

use rustfft::{num_complex::Complex, FftPlanner};
use std::collections::VecDeque;
use std::sync::Arc;
use viz_contract::AudioInput;

pub const ANALYSIS_SAMPLE_RATE: u32 = 48_000;
pub const FFT_SIZE: usize = 2048;
pub const HOP_SIZE: usize = 512;
const EPSILON: f32 = 1e-9;

#[derive(Debug, Clone, Copy, Default)]
pub struct FeatureFrame {
    pub sample_index: u64,
    pub time_seconds: f64,
    pub sample_rate: u32,
    /// `[sub, bass, lowMid, mid, highMid, high]`
    pub bands: [f32; 6],
    pub rms: f32,
    pub kick: f32,
    pub onset: f32,
    /// Planned for P2 (`audio.beat@1`); always 0.0 in v1.0.
    pub beat: f32,
}

impl FeatureFrame {
    pub fn signal(&self, input: AudioInput) -> f32 {
        match input {
            AudioInput::Sub => self.bands[0],
            AudioInput::Bass => self.bands[1],
            AudioInput::LowMid => self.bands[2],
            AudioInput::Mid => self.bands[3],
            AudioInput::HighMid => self.bands[4],
            AudioInput::High => self.bands[5],
            AudioInput::Rms => self.rms,
            AudioInput::Kick => self.kick,
            AudioInput::Onset => self.onset,
        }
    }
}

fn db_normalize(rms: f32) -> f32 {
    let db = 20.0 * rms.max(EPSILON).log10();
    ((db + 60.0) / 60.0).clamp(0.0, 1.0)
}

fn median_mad(history: &VecDeque<f32>) -> (f32, f32) {
    if history.is_empty() {
        return (0.0, 0.0);
    }
    let mut vals: Vec<f32> = history.iter().copied().collect();
    vals.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mid = vals.len() / 2;
    let median = if vals.len() % 2 == 0 {
        0.5 * (vals[mid - 1] + vals[mid])
    } else {
        vals[mid]
    };
    let mut devs: Vec<f32> = vals.iter().map(|v| (v - median).abs()).collect();
    devs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mad = if devs.len() % 2 == 0 {
        0.5 * (devs[mid - 1] + devs[mid])
    } else {
        devs[mid]
    };
    (median, mad)
}

pub struct DspAnalyzer {
    sample_rate: u32,
    fft: Arc<dyn rustfft::Fft<f32>>,
    window: Vec<f32>,
    buf: Vec<Complex<f32>>,
    prev_mag: Vec<f32>,
    kick_history: VecDeque<f32>,
    onset_history: VecDeque<f32>,
    history_cap: usize,
    last_kick_sample: Option<u64>,
    last_onset_sample: Option<u64>,
    min_event_samples: u64,
}

impl DspAnalyzer {
    pub fn new(sample_rate: u32) -> Self {
        let mut planner = FftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(FFT_SIZE);
        let window: Vec<f32> = (0..FFT_SIZE)
            .map(|i| 0.5 * (1.0 - (std::f32::consts::TAU * i as f32 / (FFT_SIZE as f32)).cos()))
            .collect();
        let sr = sample_rate.max(8_000);
        let history_cap = ((sr as f64) / (HOP_SIZE as f64)).round() as usize;
        Self {
            sample_rate: sr,
            fft,
            window,
            buf: vec![Complex::new(0.0, 0.0); FFT_SIZE],
            prev_mag: vec![0.0; FFT_SIZE / 2 + 1],
            kick_history: VecDeque::with_capacity(history_cap.max(16)),
            onset_history: VecDeque::with_capacity(history_cap.max(16)),
            history_cap: history_cap.max(16),
            last_kick_sample: None,
            last_onset_sample: None,
            min_event_samples: (sr as u64) / 10, // 100 ms
        }
    }

    pub fn reset(&mut self) {
        self.prev_mag.fill(0.0);
        self.kick_history.clear();
        self.onset_history.clear();
        self.last_kick_sample = None;
        self.last_onset_sample = None;
    }

    /// Analyze exactly `FFT_SIZE` mono PCM samples ending at `sample_index`.
    pub fn analyze_window(&mut self, samples: &[f32], sample_index: u64) -> FeatureFrame {
        debug_assert!(samples.len() == FFT_SIZE);

        // DC removal + broadband RMS
        let mean = samples.iter().copied().sum::<f32>() / (FFT_SIZE as f32);
        let mut sum_sq = 0.0_f32;
        for (i, &s) in samples.iter().enumerate() {
            let x = s - mean;
            sum_sq += x * x;
            self.buf[i] = Complex::new(x * self.window[i], 0.0);
        }
        let rms = (sum_sq / (FFT_SIZE as f32)).sqrt();
        self.fft.process(&mut self.buf);

        let bins = FFT_SIZE / 2 + 1;
        let window_norm = 2.0 / (FFT_SIZE as f32 * 0.5);
        let freq_step = (self.sample_rate as f32) / (FFT_SIZE as f32);

        const BAND_EDGES: [(f32, f32); 6] = [
            (20.0, 60.0),
            (60.0, 250.0),
            (250.0, 500.0),
            (500.0, 2000.0),
            (2000.0, 6000.0),
            (6000.0, 16000.0),
        ];
        let mut band_power = [0.0_f32; 6];
        let mut kick_flux = 0.0_f32;
        let mut onset_flux = 0.0_f32;

        for k in 1..bins {
            let mag = self.buf[k].norm() * window_norm;
            let freq = k as f32 * freq_step;
            let pwr = mag * mag;
            for (bi, &(lo, hi)) in BAND_EDGES.iter().enumerate() {
                if freq >= lo && freq < hi {
                    band_power[bi] += pwr;
                    break;
                }
            }
            let diff = (mag - self.prev_mag[k]).max(0.0);
            self.prev_mag[k] = mag;
            onset_flux += diff;
            if (20.0..150.0).contains(&freq) {
                kick_flux += diff;
            }
        }

        let bands = [
            db_normalize(band_power[0].sqrt()),
            db_normalize(band_power[1].sqrt()),
            db_normalize(band_power[2].sqrt()),
            db_normalize(band_power[3].sqrt()),
            db_normalize(band_power[4].sqrt()),
            db_normalize(band_power[5].sqrt()),
        ];

        // Causal 1s median + MAD adaptive transient detection
        let (k_med, k_mad) = median_mad(&self.kick_history);
        let k_thresh = k_med + (3.0 * k_mad).max(0.35);
        let kick_ready = self
            .last_kick_sample
            .map(|prev| sample_index.saturating_sub(prev) >= self.min_event_samples)
            .unwrap_or(true);
        let kick = if kick_flux > k_thresh && kick_ready && rms > 0.01 {
            self.last_kick_sample = Some(sample_index);
            1.0
        } else {
            0.0
        };

        let (o_med, o_mad) = median_mad(&self.onset_history);
        let o_thresh = o_med + (3.0 * o_mad).max(0.5);
        let onset_ready = self
            .last_onset_sample
            .map(|prev| sample_index.saturating_sub(prev) >= self.min_event_samples)
            .unwrap_or(true);
        let onset = if onset_flux > o_thresh && onset_ready && rms > 0.01 {
            self.last_onset_sample = Some(sample_index);
            1.0
        } else {
            0.0
        };

        if self.kick_history.len() == self.history_cap {
            self.kick_history.pop_front();
        }
        self.kick_history.push_back(kick_flux);

        if self.onset_history.len() == self.history_cap {
            self.onset_history.pop_front();
        }
        self.onset_history.push_back(onset_flux);

        FeatureFrame {
            sample_index,
            time_seconds: (sample_index as f64) / (self.sample_rate as f64),
            sample_rate: self.sample_rate,
            bands,
            rms: db_normalize(rms),
            kick,
            onset,
            beat: 0.0,
        }
    }
}

/// Generate a mono silence test signal.
pub fn gen_silence(samples: usize) -> Vec<f32> {
    vec![0.0; samples]
}

/// Generate a mono sine wave test signal.
pub fn gen_sine(freq_hz: f32, sample_rate: u32, samples: usize, amplitude: f32) -> Vec<f32> {
    (0..samples)
        .map(|i| {
            let t = i as f32 / sample_rate as f32;
            amplitude * (std::f32::consts::TAU * freq_hz * t).sin()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silence_produces_zeros() {
        let mut dsp = DspAnalyzer::new(ANALYSIS_SAMPLE_RATE);
        let pcm = gen_silence(FFT_SIZE);
        let frame = dsp.analyze_window(&pcm, 0);
        assert_eq!(frame.rms, 0.0);
        assert_eq!(frame.kick, 0.0);
        assert_eq!(frame.onset, 0.0);
        assert_eq!(frame.beat, 0.0);
        assert!(frame.bands.iter().all(|&b| b == 0.0));
    }

    #[test]
    fn bass_sine_activates_bass_band() {
        let mut dsp = DspAnalyzer::new(ANALYSIS_SAMPLE_RATE);
        let pcm = gen_sine(100.0, ANALYSIS_SAMPLE_RATE, FFT_SIZE, 0.5);
        let frame = dsp.analyze_window(&pcm, 0);
        assert!(frame.bands[1] > 0.7, "expected bass energy, got {}", frame.bands[1]);
        assert!(frame.bands[1] > frame.bands[5] + 0.5);
    }

    #[test]
    fn sustained_tone_does_not_spam_kick() {
        let mut dsp = DspAnalyzer::new(ANALYSIS_SAMPLE_RATE);
        let pcm = gen_sine(80.0, ANALYSIS_SAMPLE_RATE, FFT_SIZE * 4, 0.5);
        let mut kicks = 0;
        let mut idx = 0usize;
        while idx + FFT_SIZE <= pcm.len() {
            let f = dsp.analyze_window(&pcm[idx..idx + FFT_SIZE], idx as u64);
            if f.kick > 0.5 {
                kicks += 1;
            }
            idx += HOP_SIZE;
        }
        assert!(kicks <= 1, "sustained tone triggered {kicks} kicks");
    }
}
