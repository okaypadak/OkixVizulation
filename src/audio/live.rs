use super::SharedAudioBuffer;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Device, SampleFormat, Stream, StreamConfig};

pub struct CaptureCandidate {
    pub label: String,
    pub is_loopback: bool,
    device: Device,
    config: StreamConfig,
    sample_format: SampleFormat,
}

pub struct LiveAudioCapture {
    _stream: Option<Stream>,
    pub device_index: usize,
    pub is_loopback: bool,
    pub device_name: String,
}

impl LiveAudioCapture {
    // Startup and the Live button must never fall back to a microphone.
    pub fn system(buffer: SharedAudioBuffer, preferred: &str) -> Self {
        Self::by_name(buffer, preferred, true)
    }

    pub fn by_name(buffer: SharedAudioBuffer, name: &str, loopback: bool) -> Self {
        let candidates = list_candidates();
        let index = candidates
            .iter()
            .position(|c| c.is_loopback == loopback && c.label == name);
        // If a manually selected input disappeared, return to system audio.
        Self::open(
            buffer,
            &candidates,
            index.unwrap_or(0),
            loopback || index.is_none(),
        )
    }

    pub fn start_next(buffer: SharedAudioBuffer, current_index: usize) -> Self {
        let candidates = list_candidates();
        Self::open(buffer, &candidates, current_index + 1, false)
    }

    fn open(
        buffer: SharedAudioBuffer,
        candidates: &[CaptureCandidate],
        index: usize,
        system_only: bool,
    ) -> Self {
        buffer.reset_metrics();
        let total = candidates.len();

        for offset in 0..total {
            let idx = (index + offset) % total;
            let cand = &candidates[idx];
            if system_only && !cand.is_loopback {
                continue;
            }
            buffer.set_sample_rate(cand.config.sample_rate.0);
            if let Some(stream) = build_capture_stream(
                &cand.device,
                &cand.config,
                cand.sample_format,
                buffer.clone(),
            ) {
                if stream.play().is_ok() {
                    let kind = if cand.is_loopback {
                        "Sistem Sesi"
                    } else {
                        "Giriş"
                    };
                    buffer.set_status(format!(
                        "{} [{}/{}]: {}",
                        kind,
                        idx + 1,
                        total,
                        cand.label
                    ));
                    eprintln!(
                        "Aktif canli ses cihazi [{}/{}]: {} ({}, {:?}, {} Hz, {} kanal)",
                        idx + 1,
                        total,
                        cand.label,
                        kind,
                        cand.sample_format,
                        cand.config.sample_rate.0,
                        cand.config.channels
                    );
                    return Self {
                        _stream: Some(stream),
                        device_index: idx,
                        is_loopback: cand.is_loopback,
                        device_name: cand.label.clone(),
                    };
                }
            }
        }

        buffer.set_status("Canlı ses akışı başlatılamadı - D ile cihaz değiştirin veya dosya açın");
        Self {
            _stream: None,
            device_index: 0,
            is_loopback: true,
            device_name: String::new(),
        }
    }
}

fn list_candidates() -> Vec<CaptureCandidate> {
    let host = cpal::default_host();
    let mut out = Vec::new();
    let mut seen = Vec::new();

    // On Linux, prioritize PulseAudio/PipeWire monitor sources for system audio capture.
    #[cfg(target_os = "linux")]
    {
        if let Ok(devices) = host.input_devices() {
            for dev in devices {
                let label = dev.name().unwrap_or_else(|_| "Giriş Cihazı".to_string());
                let lower = label.to_lowercase();
                if lower.contains("monitor") || lower.contains("loopback") {
                    let key = format!("IN:{}", label);
                    if seen.contains(&key) {
                        continue;
                    }
                    if let Ok(cfg) = dev.default_input_config() {
                        seen.push(key);
                        out.push(CaptureCandidate {
                            label,
                            is_loopback: true,
                            device: dev,
                            config: cfg.clone().into(),
                            sample_format: cfg.sample_format(),
                        });
                    }
                }
            }
        }
    }

    // 1. Default output device (WASAPI loopback on Windows).
    if let Some(dev) = host.default_output_device() {
        let label = dev.name().unwrap_or_else(|_| "Varsayılan Çıkış".to_string());
        if let Ok(cfg) = dev.default_output_config() {
            seen.push(format!("OUT:{}", label));
            out.push(CaptureCandidate {
                label,
                is_loopback: true,
                device: dev,
                config: cfg.clone().into(),
                sample_format: cfg.sample_format(),
            });
        }
    }

    // 2. All other output devices.
    if let Ok(devices) = host.output_devices() {
        for dev in devices {
            let label = dev.name().unwrap_or_else(|_| "Çıkış Cihazı".to_string());
            let key = format!("OUT:{}", label);
            if seen.contains(&key) {
                continue;
            }
            if let Ok(cfg) = dev.default_output_config() {
                seen.push(key);
                out.push(CaptureCandidate {
                    label,
                    is_loopback: true,
                    device: dev,
                    config: cfg.clone().into(),
                    sample_format: cfg.sample_format(),
                });
            }
        }
    }

    // 3. Default input device.
    if let Some(dev) = host.default_input_device() {
        let label = dev.name().unwrap_or_else(|_| "Varsayılan Giriş".to_string());
        let key = format!("IN:{}", label);
        if !seen.contains(&key) {
            if let Ok(cfg) = dev.default_input_config() {
                seen.push(key);
                out.push(CaptureCandidate {
                    label,
                    is_loopback: false,
                    device: dev,
                    config: cfg.clone().into(),
                    sample_format: cfg.sample_format(),
                });
            }
        }
    }

    // 4. All other input devices.
    if let Ok(devices) = host.input_devices() {
        for dev in devices {
            let label = dev.name().unwrap_or_else(|_| "Giriş Cihazı".to_string());
            let key = format!("IN:{}", label);
            if seen.contains(&key) {
                continue;
            }
            if let Ok(cfg) = dev.default_input_config() {
                seen.push(key);
                out.push(CaptureCandidate {
                    label,
                    is_loopback: false,
                    device: dev,
                    config: cfg.clone().into(),
                    sample_format: cfg.sample_format(),
                });
            }
        }
    }

    out
}

/// Zero-allocation real-time audio capture streams writing directly to the lock-free stereo ring.
fn build_capture_stream(
    device: &Device,
    config: &StreamConfig,
    sample_format: SampleFormat,
    buffer: SharedAudioBuffer,
) -> Option<Stream> {
    let channels = (config.channels as usize).max(1);
    let err_fn = |err| {
        eprintln!("Ses akisi hatasi: {}", err);
    };

    match sample_format {
        SampleFormat::F32 => device
            .build_input_stream(
                config,
                move |data: &[f32], _| {
                    buffer.mark_callback();
                    for frame in data.chunks(channels) {
                        let l = frame[0];
                        let r = if channels > 1 { frame[1] } else { l };
                        buffer.push_stereo_sample(l, r);
                    }
                },
                err_fn,
                None,
            )
            .ok(),
        SampleFormat::I16 => device
            .build_input_stream(
                config,
                move |data: &[i16], _| {
                    buffer.mark_callback();
                    let inv = 1.0 / i16::MAX as f32;
                    for frame in data.chunks(channels) {
                        let l = frame[0] as f32 * inv;
                        let r = if channels > 1 {
                            frame[1] as f32 * inv
                        } else {
                            l
                        };
                        buffer.push_stereo_sample(l, r);
                    }
                },
                err_fn,
                None,
            )
            .ok(),
        SampleFormat::I32 => device
            .build_input_stream(
                config,
                move |data: &[i32], _| {
                    buffer.mark_callback();
                    let inv = 1.0 / i32::MAX as f32;
                    for frame in data.chunks(channels) {
                        let l = frame[0] as f32 * inv;
                        let r = if channels > 1 {
                            frame[1] as f32 * inv
                        } else {
                            l
                        };
                        buffer.push_stereo_sample(l, r);
                    }
                },
                err_fn,
                None,
            )
            .ok(),
        SampleFormat::U16 => device
            .build_input_stream(
                config,
                move |data: &[u16], _| {
                    buffer.mark_callback();
                    let inv = 2.0 / u16::MAX as f32;
                    for frame in data.chunks(channels) {
                        let l = frame[0] as f32 * inv - 1.0;
                        let r = if channels > 1 {
                            frame[1] as f32 * inv - 1.0
                        } else {
                            l
                        };
                        buffer.push_stereo_sample(l, r);
                    }
                },
                err_fn,
                None,
            )
            .ok(),
        _ => None,
    }
}
