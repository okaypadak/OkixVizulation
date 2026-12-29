pub mod live;
pub mod player;

use rustfft::{num_complex::Complex, FftPlanner};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

pub const RING_SIZE: usize = 4096;
pub const FFT_SIZE: usize = 2048;
pub const NUM_BARS: usize = 64;
pub const WAVE_POINTS: usize = 128;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AudioSourceMode {
    LiveSystem,
    FilePlayback,
}

#[derive(Clone)]
pub struct SharedAudioBuffer {
    samples: Arc<Mutex<VecDeque<f32>>>,
    sample_rate: Arc<Mutex<u32>>,
    status: Arc<Mutex<String>>,
    callback_count: Arc<AtomicU64>,
    last_peak: Arc<Mutex<f32>>,
}

impl SharedAudioBuffer {
    pub fn new() -> Self {
        let mut samples = VecDeque::with_capacity(RING_SIZE);
        samples.resize(RING_SIZE, 0.0);
        Self {
            samples: Arc::new(Mutex::new(samples)),
            sample_rate: Arc::new(Mutex::new(48000)),
            status: Arc::new(Mutex::new("Hazir".to_string())),
            callback_count: Arc::new(AtomicU64::new(0)),
            last_peak: Arc::new(Mutex::new(0.0)),
        }
    }

    pub fn push_mono(&self, data: &[f32]) {
        self.callback_count.fetch_add(1, Ordering::Relaxed);
        let mut peak = 0.0_f32;
        if let Ok(mut buf) = self.samples.lock() {
            for &s in data {
                let c = s.clamp(-1.0, 1.0);
                peak = peak.max(c.abs());
                if buf.len() >= RING_SIZE {
                    buf.pop_front();
                }
                buf.push_back(c);
            }
        }
        if let Ok(mut lp) = self.last_peak.lock() {
            *lp = (*lp * 0.85).max(peak);
        }
    }

    pub fn push_interleaved(&self, data: &[f32], channels: usize) {
        if channels == 0 {
            return;
        }
        self.callback_count.fetch_add(1, Ordering::Relaxed);
        let mut peak = 0.0_f32;
        if let Ok(mut buf) = self.samples.lock() {
            for frame in data.chunks(channels) {
                let sum: f32 = frame.iter().copied().sum();
                let mono = (sum / channels as f32).clamp(-1.0, 1.0);
                peak = peak.max(mono.abs());
                if buf.len() >= RING_SIZE {
                    buf.pop_front();
                }
                buf.push_back(mono);
            }
        }
        if let Ok(mut lp) = self.last_peak.lock() {
            *lp = (*lp * 0.85).max(peak);
        }
    }

    pub fn copy_recent(&self, out: &mut [f32]) {
        if let Ok(buf) = self.samples.lock() {
            let n = out.len().min(buf.len());
            let start = buf.len() - n;
            for (i, dst) in out.iter_mut().take(n).enumerate() {
                *dst = buf[start + i];
            }
        }
    }

    pub fn set_sample_rate(&self, rate: u32) {
        if let Ok(mut sr) = self.sample_rate.lock() {
            *sr = rate.max(8000);
        }
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate.lock().map(|r| *r).unwrap_or(48000)
    }

    pub fn set_status(&self, msg: impl Into<String>) {
        if let Ok(mut s) = self.status.lock() {
            *s = msg.into();
        }
    }

    pub fn status(&self) -> String {
        self.status
            .lock()
            .map(|s| s.clone())
            .unwrap_or_else(|_| String::new())
    }

    pub fn reset_metrics(&self) {
        self.callback_count.store(0, Ordering::Relaxed);
        if let Ok(mut lp) = self.last_peak.lock() {
            *lp = 0.0;
        }
    }

    pub fn peak_level(&self) -> f32 {
        let p = self.last_peak.lock().map(|v| *v).unwrap_or(0.0);
        if let Ok(mut lp) = self.last_peak.lock() {
            *lp *= 0.94;
        }
        p
    }
}

#[derive(Clone)]
pub struct AudioFrame {
    pub bars: [f32; NUM_BARS],
    pub peaks: [f32; NUM_BARS],
    pub waveform: [f32; WAVE_POINTS],
    pub bass: f32,
    pub mid: f32,
    pub treble: f32,
    pub energy: f32,
    pub beat: f32,
    pub time: f32,
    pub input_level: f32,
}

impl Default for AudioFrame {
    fn default() -> Self {
        Self {
            bars: [0.0; NUM_BARS],
            peaks: [0.0; NUM_BARS],
            waveform: [0.0; WAVE_POINTS],
            bass: 0.0,
            mid: 0.0,
            treble: 0.0,
            energy: 0.0,
            beat: 0.0,
            time: 0.0,
            input_level: 0.0,
        }
    }
}

pub struct AudioAnalyzer {
    fft: Arc<dyn rustfft::Fft<f32>>,
    window: Vec<f32>,
    raw: Vec<f32>,
    spectrum: Vec<Complex<f32>>,
    mags: Vec<f32>,
    frame: AudioFrame,
    energy_history: VecDeque<f32>,
    peak_hold: [f32; NUM_BARS],
    gain: f32,
    auto_norm: f32,
}

impl AudioAnalyzer {
    pub fn new() -> Self {
        let mut planner = FftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(FFT_SIZE);
        let window: Vec<f32> = (0..FFT_SIZE)
            .map(|i| {
                0.5 * (1.0 - (2.0 * std::f32::consts::PI * i as f32 / (FFT_SIZE - 1) as f32).cos())
            })
            .collect();

        Self {
            fft,
            window,
            raw: vec![0.0; FFT_SIZE],
            spectrum: vec![Complex::new(0.0, 0.0); FFT_SIZE],
            mags: vec![0.0; FFT_SIZE / 2],
            frame: AudioFrame::default(),
            energy_history: VecDeque::with_capacity(48),
            peak_hold: [0.0; NUM_BARS],
            gain: 1.35,
            auto_norm: 0.25,
        }
    }

    pub fn set_gain(&mut self, gain: f32) {
        self.gain = gain.clamp(0.25, 4.0);
    }

    pub fn gain(&self) -> f32 {
        self.gain
    }

    pub fn update(&mut self, buffer: &SharedAudioBuffer, dt: f32, elapsed: f32) -> &AudioFrame {
        buffer.copy_recent(&mut self.raw);
        let sample_rate = buffer.sample_rate() as f32;
        self.frame.time = elapsed;
        self.frame.input_level = buffer.peak_level();

        // Compute current RMS for subtle auto-gain so even quiet music dances clearly.
        let mut raw_max = 0.0_f32;
        for &s in &self.raw {
            raw_max = raw_max.max(s.abs());
        }
        if raw_max > 0.002 {
            let target_norm = raw_max.clamp(0.04, 1.0);
            let norm_speed = if target_norm > self.auto_norm { 6.0 } else { 0.8 };
            self.auto_norm += (target_norm - self.auto_norm) * (dt * norm_speed).clamp(0.0, 1.0);
        }
        let eff_gain = (self.gain / self.auto_norm.max(0.08)).clamp(0.5, 14.0);

        // Downsample waveform for clean smooth lines.
        let step = FFT_SIZE / WAVE_POINTS;
        for i in 0..WAVE_POINTS {
            let idx = (i * step).min(FFT_SIZE - 1);
            let target = (self.raw[idx] * eff_gain).clamp(-1.0, 1.0);
            self.frame.waveform[i] += (target - self.frame.waveform[i]) * (dt * 24.0).clamp(0.0, 1.0);
        }

        // Apply Hann window and run FFT.
        for i in 0..FFT_SIZE {
            self.spectrum[i] = Complex::new(self.raw[i] * self.window[i] * eff_gain, 0.0);
        }
        self.fft.process(&mut self.spectrum);

        // Compensate Hann window coherent gain (~0.5) => 4.0 / FFT_SIZE.
        let scale = 4.0 / FFT_SIZE as f32;
        for i in 0..(FFT_SIZE / 2) {
            let mag = self.spectrum[i].norm() * scale;
            let freq_boost = 1.0 + (i as f32 / (FFT_SIZE as f32 * 0.5)).powf(0.48) * 6.5;
            self.mags[i] = mag * freq_boost;
        }

        // Map FFT bins to logarithmically spaced visual bars (25 Hz .. 16 kHz).
        let min_freq = 25.0_f32;
        let max_freq = (sample_rate * 0.45).min(16000.0).max(4000.0);
        let bin_hz = sample_rate / FFT_SIZE as f32;
        let max_bin = (FFT_SIZE / 2 - 1) as f32;

        for b in 0..NUM_BARS {
            let t0 = b as f32 / NUM_BARS as f32;
            let t1 = (b + 1) as f32 / NUM_BARS as f32;
            let f0 = min_freq * (max_freq / min_freq).powf(t0);
            let f1 = min_freq * (max_freq / min_freq).powf(t1);
            let i0 = ((f0 / bin_hz).floor() as usize).clamp(1, FFT_SIZE / 2 - 2);
            let i1 = ((f1 / bin_hz).ceil() as usize).clamp(i0 + 1, max_bin as usize);

            let mut acc = 0.0_f32;
            for idx in i0..i1 {
                acc = acc.max(self.mags[idx]);
            }
            let db_like = (acc * 26.0 + 1.0).ln() / 3.1;
            let target = db_like.clamp(0.0, 1.0);

            let current = self.frame.bars[b];
            let speed = if target > current { 24.0 } else { 8.5 };
            let next = current + (target - current) * (dt * speed).clamp(0.0, 1.0);
            self.frame.bars[b] = next;

            if next > self.peak_hold[b] {
                self.peak_hold[b] = next;
            } else {
                self.peak_hold[b] = (self.peak_hold[b] - dt * 0.42).max(next);
            }
            self.frame.peaks[b] = self.peak_hold[b];
        }

        let bass_raw = self.frame.bars[0..10].iter().sum::<f32>() / 10.0;
        let mid_raw = self.frame.bars[10..34].iter().sum::<f32>() / 24.0;
        let treble_raw = self.frame.bars[34..NUM_BARS].iter().sum::<f32>() / (NUM_BARS - 34) as f32;
        let energy_raw = (bass_raw * 0.55 + mid_raw * 0.30 + treble_raw * 0.15).clamp(0.0, 1.0);

        let smooth = (dt * 12.0).clamp(0.0, 1.0);
        self.frame.bass += (bass_raw - self.frame.bass) * smooth;
        self.frame.mid += (mid_raw - self.frame.mid) * smooth;
        self.frame.treble += (treble_raw - self.frame.treble) * smooth;
        self.frame.energy += (energy_raw - self.frame.energy) * smooth;

        let avg_bass = if self.energy_history.is_empty() {
            0.1
        } else {
            self.energy_history.iter().sum::<f32>() / self.energy_history.len() as f32
        };
        if self.energy_history.len() >= 40 {
            self.energy_history.pop_front();
        }
        self.energy_history.push_back(bass_raw);

        let is_beat = bass_raw > avg_bass * 1.24 + 0.05 && bass_raw > 0.18;
        if is_beat {
            self.frame.beat = 1.0;
        } else {
            self.frame.beat = (self.frame.beat - dt * 3.8).max(0.0);
        }

        &self.frame
    }
}
