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
    #[allow(dead_code)]
    pub total_devices: usize,
}

impl LiveAudioCapture {
    pub fn start(buffer: SharedAudioBuffer) -> Self {
        Self::start_index(buffer, 0)
    }

    pub fn start_next(buffer: SharedAudioBuffer, current_index: usize) -> Self {
        let count = list_candidates().len();
        if count == 0 {
            buffer.set_status("Canli ses cihazi bulunamadi - dosya acabilirsiniz");
            return Self {
                _stream: None,
                device_index: 0,
                total_devices: 0,
            };
        }
        let next = (current_index + 1) % count;
        Self::start_index(buffer, next)
    }

    pub fn start_index(buffer: SharedAudioBuffer, index: usize) -> Self {
        buffer.reset_metrics();
        let candidates = list_candidates();
        let total = candidates.len();

        if total == 0 {
            buffer.set_status("Canli ses cihazi bulunamadi - dosya acabilirsiniz");
            return Self {
                _stream: None,
                device_index: 0,
                total_devices: 0,
            };
        }

        // Try starting from `index`, falling back through remaining devices if one fails.
        for offset in 0..total {
            let idx = (index + offset) % total;
            let cand = &candidates[idx];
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
                        "Giris"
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
                        total_devices: total,
                    };
                }
            }
        }

        buffer.set_status("Canli ses akisi baslatilamadi - D ile cihaz degistirin veya dosya acin");
        Self {
            _stream: None,
            device_index: 0,
            total_devices: total,
        }
    }
}

fn list_candidates() -> Vec<CaptureCandidate> {
    let host = cpal::default_host();
    let mut out = Vec::new();
    let mut seen = Vec::new();

    // 1. Default output device first (WASAPI loopback on Windows).
    if let Some(dev) = host.default_output_device() {
        let label = dev.name().unwrap_or_else(|_| "Varsayilan Cikis".to_string());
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

    // 2. All other output devices (useful when USB headset / HDMI is active instead of default).
    if let Ok(devices) = host.output_devices() {
        for dev in devices {
            let label = dev.name().unwrap_or_else(|_| "Cikis Cihazi".to_string());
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

    // 3. Default input device (microphone / Linux PipeWire monitor).
    if let Some(dev) = host.default_input_device() {
        let label = dev.name().unwrap_or_else(|_| "Varsayilan Giris".to_string());
        if let Ok(cfg) = dev.default_input_config() {
            seen.push(format!("IN:{}", label));
            out.push(CaptureCandidate {
                label,
                is_loopback: false,
                device: dev,
                config: cfg.clone().into(),
                sample_format: cfg.sample_format(),
            });
        }
    }

    // 4. All other input devices.
    if let Ok(devices) = host.input_devices() {
        for dev in devices {
            let label = dev.name().unwrap_or_else(|_| "Giris Cihazi".to_string());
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

fn build_capture_stream(
    device: &Device,
    config: &StreamConfig,
    sample_format: SampleFormat,
    buffer: SharedAudioBuffer,
) -> Option<Stream> {
    let channels = config.channels as usize;
    let err_fn = |err| {
        eprintln!("Ses akisi hatasi: {}", err);
    };

    match sample_format {
        SampleFormat::F32 => device
            .build_input_stream(
                config,
                move |data: &[f32], _| {
                    buffer.push_interleaved(data, channels);
                },
                err_fn,
                None,
            )
            .ok(),
        SampleFormat::I16 => device
            .build_input_stream(
                config,
                move |data: &[i16], _| {
                    let converted: Vec<f32> = data
                        .iter()
                        .map(|&s| s as f32 / i16::MAX as f32)
                        .collect();
                    buffer.push_interleaved(&converted, channels);
                },
                err_fn,
                None,
            )
            .ok(),
        SampleFormat::I32 => device
            .build_input_stream(
                config,
                move |data: &[i32], _| {
                    let converted: Vec<f32> = data
                        .iter()
                        .map(|&s| s as f32 / i32::MAX as f32)
                        .collect();
                    buffer.push_interleaved(&converted, channels);
                },
                err_fn,
                None,
            )
            .ok(),
        SampleFormat::U16 => device
            .build_input_stream(
                config,
                move |data: &[u16], _| {
                    let converted: Vec<f32> = data
                        .iter()
                        .map(|&s| (s as f32 / u16::MAX as f32) * 2.0 - 1.0)
                        .collect();
                    buffer.push_interleaved(&converted, channels);
                },
                err_fn,
                None,
            )
            .ok(),
        _ => None,
    }
}
