pub mod live;
mod motion;
pub mod player;
pub mod ring;

use ring::AtomicStereoRing;
use rustfft::{num_complex::Complex, FftPlanner};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

pub const RING_SIZE: usize = 8192;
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
    ring: Arc<AtomicStereoRing>,
    sample_rate: Arc<AtomicU32>,
    status: Arc<Mutex<String>>,
    callback_count: Arc<AtomicU64>,
    last_peak_bits: Arc<AtomicU32>,
}

impl SharedAudioBuffer {
    pub fn new() -> Self {
        Self {
            ring: Arc::new(AtomicStereoRing::new(RING_SIZE)),
            sample_rate: Arc::new(AtomicU32::new(48000)),
            status: Arc::new(Mutex::new("Hazır".to_string())),
            callback_count: Arc::new(AtomicU64::new(0)),
            last_peak_bits: Arc::new(AtomicU32::new(0.0_f32.to_bits())),
        }
    }

    #[inline]
    pub fn push_stereo_sample(&self, l: f32, r: f32) {
        self.ring.push_stereo(l, r);
        let p = l.abs().max(r.abs()).clamp(0.0, 1.0);
        self.update_peak(p);
    }

    #[inline]
    pub fn mark_callback(&self) {
        self.callback_count.fetch_add(1, Ordering::Relaxed);
    }

    #[inline]
    fn update_peak(&self, p: f32) {
        let mut cur = self.last_peak_bits.load(Ordering::Relaxed);
        loop {
            let cur_f = f32::from_bits(cur);
            if p <= cur_f {
                break;
            }
            match self.last_peak_bits.compare_exchange_weak(
                cur,
                p.to_bits(),
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(_) => break,
                Err(actual) => cur = actual,
            }
        }
    }

    #[allow(dead_code)]
    pub fn push_stereo_slice(&self, left: &[f32], right: &[f32]) {
        self.mark_callback();
        let n = left.len().min(right.len());
        let mut peak = 0.0_f32;
        for i in 0..n {
            let l = left[i].clamp(-1.0, 1.0);
            let r = right[i].clamp(-1.0, 1.0);
            peak = peak.max(l.abs().max(r.abs()));
            self.ring.push_stereo(l, r);
        }
        self.update_peak(peak);
    }

    pub fn copy_recent_stereo(&self, out_l: &mut [f32], out_r: &mut [f32]) {
        self.ring.copy_recent_stereo(out_l, out_r);
    }

    #[allow(dead_code)]
    pub fn clear(&self) {
        self.ring.clear();
        self.last_peak_bits.store(0.0_f32.to_bits(), Ordering::Relaxed);
    }

    pub fn set_sample_rate(&self, rate: u32) {
        self.sample_rate.store(rate.max(8000), Ordering::Relaxed);
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate.load(Ordering::Relaxed).max(8000)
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
        self.last_peak_bits.store(0.0_f32.to_bits(), Ordering::Relaxed);
        self.ring.clear();
    }

    pub fn peak_level(&self) -> f32 {
        let bits = self.last_peak_bits.load(Ordering::Relaxed);
        let p = f32::from_bits(bits);
        let decayed = (p * 0.94).to_bits();
        let _ = self.last_peak_bits.compare_exchange(
            bits,
            decayed,
            Ordering::Relaxed,
            Ordering::Relaxed,
        );
        p
    }
}

#[derive(Clone)]
pub struct AudioFrame {
    pub bars: [f32; NUM_BARS],
    pub bars_l: [f32; NUM_BARS],
    pub peaks: [f32; NUM_BARS],
    pub waveform: [f32; WAVE_POINTS],
    pub waveform_l: [f32; WAVE_POINTS],
    pub waveform_r: [f32; WAVE_POINTS],
    pub bass: f32,
    pub mid: f32,
    pub treble: f32,
    pub energy: f32,
    pub beat: f32,
    pub time: f32,
    pub motion: f32,
    pub swell: f32,
    pub input_level: f32,
}

impl Default for AudioFrame {
    fn default() -> Self {
        Self {
            bars: [0.0; NUM_BARS],
            bars_l: [0.0; NUM_BARS],
            peaks: [0.0; NUM_BARS],
            waveform: [0.0; WAVE_POINTS],
            waveform_l: [0.0; WAVE_POINTS],
            waveform_r: [0.0; WAVE_POINTS],
            bass: 0.0,
            mid: 0.0,
            treble: 0.0,
            energy: 0.0,
            beat: 0.0,
            time: 0.0,
            motion: 0.0,
            swell: 0.0,
            input_level: 0.0,
        }
    }
}

pub struct AudioAnalyzer {
    fft: Arc<dyn rustfft::Fft<f32>>,
    window: Vec<f32>,
    raw_l: Vec<f32>,
    raw_r: Vec<f32>,
    spectrum: Vec<Complex<f32>>,
    spectrum_l: Vec<Complex<f32>>,
    mags: Vec<f32>,
    mags_l: Vec<f32>,
    frame: AudioFrame,
    motion: motion::Motion,
    last_callback: u64,
    stale_time: f32,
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
            raw_l: vec![0.0; FFT_SIZE],
            raw_r: vec![0.0; FFT_SIZE],
            spectrum: vec![Complex::new(0.0, 0.0); FFT_SIZE],
            spectrum_l: vec![Complex::new(0.0, 0.0); FFT_SIZE],
            mags: vec![0.0; FFT_SIZE / 2],
            mags_l: vec![0.0; FFT_SIZE / 2],
            frame: AudioFrame::default(),
            motion: motion::Motion::default(),
            last_callback: 0,
            stale_time: 0.0,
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

    pub fn update(&mut self, buffer: &SharedAudioBuffer, dt: f32, speed: f32) -> &AudioFrame {
        buffer.copy_recent_stereo(&mut self.raw_l, &mut self.raw_r);
        let sample_rate = buffer.sample_rate() as f32;

        self.frame.input_level = buffer.peak_level();

        // Compute peak for subtle auto-gain so even quiet music dances clearly.
        let mut raw_max = 0.0_f32;
        for i in 0..FFT_SIZE {
            raw_max = raw_max.max(self.raw_l[i].abs().max(self.raw_r[i].abs()));
        }
        // A paused player or stopped loopback stream can leave a full, stale FFT window.
        let callback = buffer.callback_count.load(Ordering::Relaxed);
        self.stale_time = if callback == self.last_callback {
            self.stale_time + dt
        } else {
            0.0
        };
        self.last_callback = callback;
        // Gate before automatic gain. A DC offset or a few noisy samples should
        // not keep the animation alive. Measure both channels independently.
        let power = |samples: &[f32]| {
            let mean = samples.iter().sum::<f32>() / samples.len() as f32;
            samples.iter().map(|x| (x - mean).powi(2)).sum::<f32>() / samples.len() as f32
        };
        let rms = power(&self.raw_l).max(power(&self.raw_r)).sqrt();
        let threshold = if self.motion.is_active() { 0.0012 } else { 0.0025 };
        if self.stale_time >= 0.06 || rms < threshold {
            let moving = self.motion.output.motion > 0.0;
            self.motion.update(None, dt, speed);
            self.motion.output.input_level = self.frame.input_level;
            if moving && self.motion.output.motion == 0.0 {
                self.frame = AudioFrame::default();
                self.peak_hold.fill(0.0);
                self.energy_history.clear();
            }
            return &self.motion.output;
        }
        if raw_max > 0.002 {
            let target_norm = raw_max.clamp(0.04, 1.0);
            let norm_speed = if target_norm > self.auto_norm { 6.0 } else { 0.8 };
            self.auto_norm += (target_norm - self.auto_norm) * (dt * norm_speed).clamp(0.0, 1.0);
        }
        let eff_gain = (self.gain / self.auto_norm.max(0.08)).clamp(0.5, 14.0);

        // Downsample mono and stereo L/R waveforms.
        let step = FFT_SIZE / WAVE_POINTS;
        let wf_lerp = (dt * 24.0).clamp(0.0, 1.0);
        for i in 0..WAVE_POINTS {
            let idx = (i * step).min(FFT_SIZE - 1);
            let tl = (self.raw_l[idx] * eff_gain).clamp(-1.0, 1.0);
            let tr = (self.raw_r[idx] * eff_gain).clamp(-1.0, 1.0);
            let tm = ((tl + tr) * 0.5).clamp(-1.0, 1.0);
            self.frame.waveform_l[i] += (tl - self.frame.waveform_l[i]) * wf_lerp;
            self.frame.waveform_r[i] += (tr - self.frame.waveform_r[i]) * wf_lerp;
            self.frame.waveform[i] += (tm - self.frame.waveform[i]) * wf_lerp;
        }

        // Apply Hann window and run FFT for mono mix + left channel.
        for i in 0..FFT_SIZE {
            let w = self.window[i] * eff_gain;
            let mono = (self.raw_l[i] + self.raw_r[i]) * 0.5;
            self.spectrum[i] = Complex::new(mono * w, 0.0);
            self.spectrum_l[i] = Complex::new(self.raw_l[i] * w, 0.0);
        }
        self.fft.process(&mut self.spectrum);
        self.fft.process(&mut self.spectrum_l);

        let scale = 4.0 / FFT_SIZE as f32;
        for i in 0..(FFT_SIZE / 2) {
            let freq_boost = 1.0 + (i as f32 / (FFT_SIZE as f32 * 0.5)).powf(0.48) * 6.5;
            self.mags[i] = self.spectrum[i].norm() * scale * freq_boost;
            self.mags_l[i] = self.spectrum_l[i].norm() * scale * freq_boost;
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
            let mut acc_l = 0.0_f32;
            for idx in i0..i1 {
                acc = acc.max(self.mags[idx]);
                acc_l = acc_l.max(self.mags_l[idx]);
            }
            let target = ((acc * 26.0 + 1.0).ln() / 3.1).clamp(0.0, 1.0);
            let target_l = ((acc_l * 26.0 + 1.0).ln() / 3.1).clamp(0.0, 1.0);

            let current = self.frame.bars[b];
            let speed = if target > current { 24.0 } else { 8.5 };
            let next = current + (target - current) * (dt * speed).clamp(0.0, 1.0);
            self.frame.bars[b] = next;

            let cur_l = self.frame.bars_l[b];
            let speed_l = if target_l > cur_l { 24.0 } else { 8.5 };
            self.frame.bars_l[b] = cur_l + (target_l - cur_l) * (dt * speed_l).clamp(0.0, 1.0);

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

        self.motion.update(Some(&self.frame), dt, speed)
    }
}
