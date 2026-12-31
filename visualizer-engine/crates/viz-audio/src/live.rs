//! Real-time CPAL audio playback (from decoded PCM) and live input device capture.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;

pub struct LivePlayer {
    _stream: cpal::Stream,
    failed: Arc<AtomicBool>,
    sample_rate: u32,
    sample_pos: Arc<AtomicUsize>,
    total_samples: usize,
    paused: Arc<AtomicBool>,
}

impl LivePlayer {
    pub fn failed(&self) -> bool {
        self.failed.load(Ordering::Acquire)
    }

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

        let failed = Arc::new(AtomicBool::new(false));
        let failed_callback = Arc::clone(&failed);
        let on_error = move |err| {
            failed_callback.store(true, Ordering::Release);
            eprintln!("AUDIO_DEVICE_LOST: {err}");
        };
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
                on_error,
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
                on_error,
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
            failed,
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
    #[cfg(windows)]
    if host.default_output_device().is_some() {
        names.push("loopback".to_string());
    }
    #[cfg(target_os = "linux")]
    if linux_has_parec() {
        names.push("loopback".to_string());
    }
    names
}

#[cfg(target_os = "linux")]
fn linux_has_parec() -> bool {
    std::process::Command::new("parec")
        .arg("--version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

#[cfg(target_os = "linux")]
struct LinuxMonitorProcess {
    child: std::process::Child,
    stop: Arc<AtomicBool>,
    reader: Option<std::thread::JoinHandle<()>>,
}

#[cfg(target_os = "linux")]
impl Drop for LinuxMonitorProcess {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(handle) = self.reader.take() {
            let _ = handle.join();
        }
    }
}

#[allow(dead_code)]
enum CaptureBackend {
    Cpal(cpal::Stream),
    #[cfg(target_os = "linux")]
    LinuxMonitor(LinuxMonitorProcess),
}

pub struct LiveCapture {
    _backend: CaptureBackend,
    failed: Arc<AtomicBool>,
    pub sample_rate: u32,
    pub device_name: String,
    ring: Arc<Vec<std::sync::atomic::AtomicU32>>,
    write_pos: Arc<AtomicU64>,
    mask: usize,
}

impl LiveCapture {
    pub fn failed(&self) -> bool {
        self.failed.load(Ordering::Acquire)
    }

    #[cfg(target_os = "linux")]
    fn start_linux_loopback() -> Result<Self, String> {
        use std::io::Read;
        use std::process::{Command, Stdio};

        let sample_rate = 48_000_u32;
        let cap = 8192usize;
        let mask = cap - 1;
        let ring: Arc<Vec<std::sync::atomic::AtomicU32>> = Arc::new(
            (0..cap)
                .map(|_| std::sync::atomic::AtomicU32::new(0.0_f32.to_bits()))
                .collect(),
        );
        let write_pos = Arc::new(AtomicU64::new(0));
        let failed = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(AtomicBool::new(false));

        let mut child = Command::new("parec")
            .args([
                "--raw",
                "--format=float32le",
                "--rate=48000",
                "--channels=1",
                "--device=@DEFAULT_MONITOR@",
                "--latency-msec=20",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("AUDIO_DEVICE_LOST: failed to start parec loopback: {e}"))?;

        let mut stdout = child
            .stdout
            .take()
            .ok_or_else(|| "AUDIO_DEVICE_LOST: parec stdout unavailable.".to_string())?;

        let ring_cb = Arc::clone(&ring);
        let wp_cb = Arc::clone(&write_pos);
        let failed_cb = Arc::clone(&failed);
        let stop_cb = Arc::clone(&stop);

        let reader = std::thread::Builder::new()
            .name("viz-linux-loopback".into())
            .spawn(move || {
                let mut buf = [0u8; 2048];
                let mut carry = Vec::with_capacity(4);
                while !stop_cb.load(Ordering::Acquire) {
                    match stdout.read(&mut buf) {
                        Ok(0) => {
                            if !stop_cb.load(Ordering::Acquire) {
                                failed_cb.store(true, Ordering::Release);
                            }
                            break;
                        }
                        Ok(n) => {
                            let mut bytes: &[u8] = &buf[..n];
                            let mut wp = wp_cb.load(Ordering::Relaxed);
                            if !carry.is_empty() {
                                let need = 4 - carry.len();
                                if bytes.len() >= need {
                                    carry.extend_from_slice(&bytes[..need]);
                                    bytes = &bytes[need..];
                                    let sample = f32::from_le_bytes([
                                        carry[0], carry[1], carry[2], carry[3],
                                    ]);
                                    ring_cb[(wp as usize) & mask]
                                        .store(sample.clamp(-1.0, 1.0).to_bits(), Ordering::Relaxed);
                                    wp = wp.wrapping_add(1);
                                    carry.clear();
                                } else {
                                    carry.extend_from_slice(bytes);
                                    continue;
                                }
                            }
                            let chunks = bytes.chunks_exact(4);
                            let rem = chunks.remainder();
                            for ch in chunks {
                                let sample = f32::from_le_bytes([ch[0], ch[1], ch[2], ch[3]]);
                                ring_cb[(wp as usize) & mask]
                                    .store(sample.clamp(-1.0, 1.0).to_bits(), Ordering::Relaxed);
                                wp = wp.wrapping_add(1);
                            }
                            if !rem.is_empty() {
                                carry.extend_from_slice(rem);
                            }
                            wp_cb.store(wp, Ordering::Release);
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                        Err(_) => {
                            if !stop_cb.load(Ordering::Acquire) {
                                failed_cb.store(true, Ordering::Release);
                            }
                            break;
                        }
                    }
                }
            })
            .map_err(|e| {
                let _ = child.kill();
                let _ = child.wait();
                format!("AUDIO_DEVICE_LOST: failed to spawn loopback reader: {e}")
            })?;

        Ok(Self {
            _backend: CaptureBackend::LinuxMonitor(LinuxMonitorProcess {
                child,
                stop,
                reader: Some(reader),
            }),
            failed,
            sample_rate,
            device_name: "Sistem sesi (PipeWire/PulseAudio)".to_string(),
            ring,
            write_pos,
            mask,
        })
    }

    pub fn start(device_filter: Option<&str>) -> Result<Self, String> {
        let host = cpal::default_host();
        let loopback = device_filter == Some("loopback");
        #[cfg(target_os = "linux")]
        if loopback {
            return Self::start_linux_loopback();
        }
        if loopback && !cfg!(windows) {
            return Err("AUDIO_DEVICE_LOST: loopback requires Windows WASAPI or Linux PipeWire/PulseAudio.".into());
        }
        let device = if loopback {
            host.default_output_device()
                .ok_or("AUDIO_DEVICE_LOST: no default output for WASAPI loopback.")?
        } else if let Some(filter) = device_filter {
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
        let config = if loopback {
            device.default_output_config()
        } else {
            device.default_input_config()
        }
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

        let failed = Arc::new(AtomicBool::new(false));
        let failed_callback = Arc::clone(&failed);
        let on_error = move |err| {
            failed_callback.store(true, Ordering::Release);
            eprintln!("AUDIO_DEVICE_LOST: {err}");
        };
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
                on_error,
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
                on_error,
                None,
            ),
            fmt => return Err(format!("AUDIO_DEVICE_LOST: unsupported input format {fmt:?}")),
        }
        .map_err(|e| format!("AUDIO_DEVICE_LOST: input stream error: {e}"))?;

        stream
            .play()
            .map_err(|e| format!("AUDIO_DEVICE_LOST: failed to start capture: {e}"))?;

        Ok(Self {
            _backend: CaptureBackend::Cpal(stream),
            failed,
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

#[cfg(all(test, windows))]
mod windows_tests {
    use super::*;

    #[test]
    #[ignore = "requires an active default microphone and Windows microphone permission"]
    fn wasapi_microphone_delivers_samples() {
        let capture = LiveCapture::start(None).unwrap();
        let mut samples = [0.0; 64];
        for _ in 0..20 {
            std::thread::sleep(std::time::Duration::from_millis(50));
            assert!(!capture.failed(), "Microphone stream failed");
            if capture.copy_recent(&mut samples) >= samples.len() as u64 {
                return;
            }
        }
        panic!("Default microphone did not deliver samples");
    }

    #[test]
    #[ignore = "requires an active default WASAPI playback device and plays a quiet test tone"]
    fn wasapi_loopback_receives_test_tone() {
        let capture = LiveCapture::start(Some("loopback")).unwrap();
        let source_rate = 48_000;
        let signal = (0..source_rate * 2)
            .map(|sample| {
                let phase = std::f32::consts::TAU * 997.0 * sample as f32 / source_rate as f32;
                phase.sin() * 0.025
            })
            .collect();
        let player = LivePlayer::start_playback(signal, source_rate).unwrap();
        let mut samples = [0.0; 4096];
        let deadline = std::time::Instant::now() + std::time::Duration::from_millis(1500);
        while std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(80));
            if capture.copy_recent(&mut samples) < samples.len() as u64 {
                continue;
            }
            let step = std::f64::consts::TAU * 997.0 / f64::from(capture.sample_rate);
            let (mut sine, mut cosine) = (0.0, 0.0);
            for (i, sample) in samples.iter().enumerate() {
                let (s, c) = (step * i as f64).sin_cos();
                sine += f64::from(*sample) * s;
                cosine += f64::from(*sample) * c;
            }
            if 2.0 * sine.hypot(cosine) / samples.len() as f64 > 0.0005 {
                return;
            }
        }
        assert!(!capture.failed() && !player.failed(), "WASAPI stream failed");
        panic!("997 Hz test tone was not measured in WASAPI loopback");
    }
}
