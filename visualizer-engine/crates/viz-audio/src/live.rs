//! Real-time CPAL audio playback (from decoded PCM) and live input device capture.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;

pub struct LivePlayer {
    _stream: cpal::Stream,
    sample_rate: u32,
    sample_pos: Arc<AtomicUsize>,
    total_samples: usize,
    paused: Arc<AtomicBool>,
}

impl LivePlayer {
    pub fn start_playback(mono_pcm: Vec<f32>, src_rate: u32) -> Result<Self, String> {
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or_else(|| "AUDIO_DEVICE_LOST: no default audio output device.".to_string())?;
        let config = device
            .default_output_config()
            .map_err(|e| format!("AUDIO_DEVICE_LOST: output config error: {e}"))?;
        let out_rate = config.sample_rate().0;
        let channels = config.channels() as usize;

        // Resample mono to output device rate once before streaming
        let pcm = if src_rate == out_rate || mono_pcm.is_empty() {
            mono_pcm
        } else {
            let ratio = src_rate as f64 / out_rate as f64;
            let len = ((mono_pcm.len() as f64) / ratio).ceil() as usize;
            (0..len)
                .map(|i| {
                    let pos = i as f64 * ratio;
                    let idx = pos.floor() as usize;
                    let frac = (pos - idx as f64) as f32;
                    let a = mono_pcm[idx.min(mono_pcm.len() - 1)];
                    let b = mono_pcm[(idx + 1).min(mono_pcm.len() - 1)];
                    a + (b - a) * frac
                })
                .collect()
        };

        let total_samples = pcm.len();
        let sample_pos = Arc::new(AtomicUsize::new(0));
        let paused = Arc::new(AtomicBool::new(false));
        let pos_cb = Arc::clone(&sample_pos);
        let paused_cb = Arc::clone(&paused);
        let pcm_arc = Arc::new(pcm);

        let stream = match config.sample_format() {
            cpal::SampleFormat::F32 => device.build_output_stream(
                &config.into(),
                move |data: &mut [f32], _| {
                    if paused_cb.load(Ordering::Relaxed) {
                        data.fill(0.0);
                        return;
                    }
                    let mut p = pos_cb.load(Ordering::Relaxed);
                    for frame in data.chunks_mut(channels) {
                        let s = if p < pcm_arc.len() {
                            let v = pcm_arc[p];
                            p += 1;
                            v
                        } else {
                            0.0
                        };
                        frame.fill(s);
                    }
                    pos_cb.store(p, Ordering::Relaxed);
                },
                |err| eprintln!("AUDIO_DEVICE_LOST: {err}"),
                None,
            ),
            cpal::SampleFormat::I16 => device.build_output_stream(
                &config.into(),
                move |data: &mut [i16], _| {
                    if paused_cb.load(Ordering::Relaxed) {
                        data.fill(0);
                        return;
                    }
                    let mut p = pos_cb.load(Ordering::Relaxed);
                    for frame in data.chunks_mut(channels) {
                        let s = if p < pcm_arc.len() {
                            let v = (pcm_arc[p].clamp(-1.0, 1.0) * 32767.0) as i16;
                            p += 1;
                            v
                        } else {
                            0
                        };
                        frame.fill(s);
                    }
                    pos_cb.store(p, Ordering::Relaxed);
                },
                |err| eprintln!("AUDIO_DEVICE_LOST: {err}"),
                None,
            ),
            fmt => return Err(format!("AUDIO_DEVICE_LOST: unsupported sample format {fmt:?}")),
        }
        .map_err(|e| format!("AUDIO_DEVICE_LOST: failed to open output stream: {e}"))?;

        stream
            .play()
            .map_err(|e| format!("AUDIO_DEVICE_LOST: failed to start playback: {e}"))?;

        Ok(Self {
            _stream: stream,
            sample_rate: out_rate,
            sample_pos,
            total_samples,
            paused,
        })
    }

    pub fn time_seconds(&self) -> f64 {
        self.sample_pos.load(Ordering::Relaxed) as f64 / self.sample_rate.max(1) as f64
    }

    pub fn duration_seconds(&self) -> f64 {
        self.total_samples as f64 / self.sample_rate.max(1) as f64
    }

    pub fn set_paused(&self, p: bool) {
        self.paused.store(p, Ordering::Relaxed);
    }

    pub fn seek(&self, seconds: f64) {
        let idx = ((seconds.max(0.0) * self.sample_rate as f64).round() as usize).min(self.total_samples);
        self.sample_pos.store(idx, Ordering::Relaxed);
    }
}

pub fn list_capture_devices() -> Vec<String> {
    let host = cpal::default_host();
    let mut names = Vec::new();
    if let Ok(devs) = host.input_devices() {
        for d in devs {
            if let Ok(name) = d.name() {
                names.push(name);
            }
        }
    }
    names
}

pub struct LiveCapture {
    _stream: cpal::Stream,
    pub sample_rate: u32,
    pub device_name: String,
    ring: Arc<Vec<std::sync::atomic::AtomicU32>>,
    write_pos: Arc<AtomicU64>,
    mask: usize,
}

impl LiveCapture {
    pub fn start(device_filter: Option<&str>) -> Result<Self, String> {
        let host = cpal::default_host();
        let device = if let Some(filter) = device_filter {
            let mut found = None;
            if let Ok(devs) = host.input_devices() {
                for d in devs {
                    if let Ok(n) = d.name() {
                        if n.to_lowercase().contains(&filter.to_lowercase()) {
                            found = Some(d);
                            break;
                        }
                    }
                }
            }
            found.ok_or_else(|| format!("AUDIO_DEVICE_LOST: capture device '{filter}' not found."))?
        } else {
            host.default_input_device()
                .ok_or_else(|| "AUDIO_DEVICE_LOST: no default input capture device.".to_string())?
        };

        let device_name = device.name().unwrap_or_else(|_| "input".to_string());
        let config = device
            .default_input_config()
            .map_err(|e| format!("AUDIO_DEVICE_LOST: input config error: {e}"))?;
        let sample_rate = config.sample_rate().0;
        let channels = config.channels() as usize;

        let cap = 8192usize;
        let mask = cap - 1;
        let ring: Arc<Vec<std::sync::atomic::AtomicU32>> = Arc::new(
            (0..cap)
                .map(|_| std::sync::atomic::AtomicU32::new(0.0_f32.to_bits()))
                .collect(),
        );
        let write_pos = Arc::new(AtomicU64::new(0));
        let ring_cb = Arc::clone(&ring);
        let wp_cb = Arc::clone(&write_pos);

        let stream = match config.sample_format() {
            cpal::SampleFormat::F32 => device.build_input_stream(
                &config.into(),
                move |data: &[f32], _| {
                    let mut wp = wp_cb.load(Ordering::Relaxed);
                    for frame in data.chunks_exact(channels) {
                        let mono = frame.iter().copied().sum::<f32>() / channels.max(1) as f32;
                        ring_cb[(wp as usize) & mask].store(mono.clamp(-1.0, 1.0).to_bits(), Ordering::Relaxed);
                        wp = wp.wrapping_add(1);
                    }
                    wp_cb.store(wp, Ordering::Release);
                },
                |err| eprintln!("AUDIO_DEVICE_LOST: {err}"),
                None,
            ),
            cpal::SampleFormat::I16 => device.build_input_stream(
                &config.into(),
                move |data: &[i16], _| {
                    let mut wp = wp_cb.load(Ordering::Relaxed);
                    for frame in data.chunks_exact(channels) {
                        let mono = frame.iter().map(|&s| s as f32 / 32768.0).sum::<f32>() / channels.max(1) as f32;
                        ring_cb[(wp as usize) & mask].store(mono.clamp(-1.0, 1.0).to_bits(), Ordering::Relaxed);
                        wp = wp.wrapping_add(1);
                    }
                    wp_cb.store(wp, Ordering::Release);
                },
                |err| eprintln!("AUDIO_DEVICE_LOST: {err}"),
                None,
            ),
            fmt => return Err(format!("AUDIO_DEVICE_LOST: unsupported input format {fmt:?}")),
        }
        .map_err(|e| format!("AUDIO_DEVICE_LOST: input stream error: {e}"))?;

        stream
            .play()
            .map_err(|e| format!("AUDIO_DEVICE_LOST: failed to start capture: {e}"))?;

        Ok(Self {
            _stream: stream,
            sample_rate,
            device_name,
            ring,
            write_pos,
            mask,
        })
    }

    pub fn copy_recent(&self, out: &mut [f32]) -> u64 {
        let end = self.write_pos.load(Ordering::Acquire);
        let start = end.saturating_sub(out.len() as u64);
        for (i, dst) in out.iter_mut().enumerate() {
            let idx = (start.wrapping_add(i as u64) as usize) & self.mask;
            *dst = f32::from_bits(self.ring[idx].load(Ordering::Relaxed));
        }
        end
    }
}
