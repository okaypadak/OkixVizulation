//! Pure-Rust WAV (PCM 16/24/32 & IEEE float 32) decoder, writer, and linear resampler.

use crate::{DspAnalyzer, FeatureFrame, ANALYSIS_SAMPLE_RATE, FFT_SIZE, HOP_SIZE};
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;

#[derive(Debug, Clone)]
pub struct DecodedAudio {
    pub sample_rate: u32,
    pub mono_samples: Vec<f32>,
}

impl DecodedAudio {
    pub fn duration_seconds(&self) -> f64 {
        if self.sample_rate == 0 {
            0.0
        } else {
            self.mono_samples.len() as f64 / self.sample_rate as f64
        }
    }

    pub fn resample_linear(&self, target_rate: u32) -> Vec<f32> {
        if self.sample_rate == target_rate || self.mono_samples.is_empty() {
            return self.mono_samples.clone();
        }
        let ratio = self.sample_rate as f64 / target_rate as f64;
        let out_len = ((self.mono_samples.len() as f64) / ratio).ceil() as usize;
        let mut out = Vec::with_capacity(out_len);
        for i in 0..out_len {
            let src_pos = i as f64 * ratio;
            let idx = src_pos.floor() as usize;
            let frac = (src_pos - idx as f64) as f32;
            let a = self.mono_samples[idx.min(self.mono_samples.len() - 1)];
            let b = self.mono_samples[(idx + 1).min(self.mono_samples.len() - 1)];
            out.push(a + (b - a) * frac);
        }
        out
    }

    /// Analyze entire audio into a deterministic sample-indexed sequence of `FeatureFrame`s.
    pub fn extract_features(&self) -> Vec<FeatureFrame> {
        let pcm = self.resample_linear(ANALYSIS_SAMPLE_RATE);
        if pcm.is_empty() {
            return Vec::new();
        }
        let mut analyzer = DspAnalyzer::new(ANALYSIS_SAMPLE_RATE);
        let mut frames = Vec::new();
        let mut window = [0.0_f32; FFT_SIZE];
        let mut pos = 0usize;
        while pos < pcm.len() {
            window.fill(0.0);
            let end = (pos + FFT_SIZE).min(pcm.len());
            let copy_len = end - pos;
            // Center-align window for offline analysis
            window[..copy_len].copy_from_slice(&pcm[pos..end]);
            let center_sample = (pos + copy_len / 2) as u64;
            frames.push(analyzer.analyze_window(&window, center_sample));
            pos += HOP_SIZE;
        }
        frames
    }
}

pub fn decode_wav_file(path: &Path) -> Result<DecodedAudio, String> {
    let mut f = File::open(path).map_err(|e| format!("AUDIO_DECODE_FAILED: cannot open file: {e}"))?;
    let mut data = Vec::new();
    f.read_to_end(&mut data)
        .map_err(|e| format!("AUDIO_DECODE_FAILED: read error: {e}"))?;
    decode_wav_bytes(&data)
}

pub fn decode_wav_bytes(data: &[u8]) -> Result<DecodedAudio, String> {
    if data.len() < 44 || &data[0..4] != b"RIFF" || &data[8..12] != b"WAVE" {
        return Err("AUDIO_DECODE_FAILED: not a valid RIFF/WAVE file.".into());
    }

    let mut offset = 12usize;
    let mut audio_format = 0u16;
    let mut channels = 0u16;
    let mut sample_rate = 0u32;
    let mut bits_per_sample = 0u16;
    let mut pcm_bytes: Option<&[u8]> = None;

    while offset + 8 <= data.len() {
        let id = &data[offset..offset + 4];
        let size = u32::from_le_bytes([
            data[offset + 4],
            data[offset + 5],
            data[offset + 6],
            data[offset + 7],
        ]) as usize;
        offset += 8;
        let end = offset.saturating_add(size).min(data.len());
        let payload = &data[offset..end];
        if id == b"fmt " && payload.len() >= 16 {
            audio_format = u16::from_le_bytes([payload[0], payload[1]]);
            channels = u16::from_le_bytes([payload[2], payload[3]]);
            sample_rate = u32::from_le_bytes([payload[4], payload[5], payload[6], payload[7]]);
            bits_per_sample = u16::from_le_bytes([payload[14], payload[15]]);
        } else if id == b"data" {
            pcm_bytes = Some(payload);
            break;
        }
        offset = end + (size & 1);
    }

    let raw = pcm_bytes.ok_or_else(|| "AUDIO_DECODE_FAILED: missing WAV data chunk.".to_string())?;
    if channels == 0 || sample_rate == 0 {
        return Err("AUDIO_DECODE_FAILED: invalid WAV channel count or sample rate.".into());
    }

    let ch = channels as usize;
    let bytes_per_sample = (bits_per_sample as usize) / 8;
    if bytes_per_sample == 0 {
        return Err("AUDIO_DECODE_FAILED: invalid bits per sample.".into());
    }
    let frame_stride = ch * bytes_per_sample;
    let num_frames = raw.len() / frame_stride;
    let mut mono = Vec::with_capacity(num_frames);

    for fi in 0..num_frames {
        let mut sum = 0.0_f32;
        for ci in 0..ch {
            let off = fi * frame_stride + ci * bytes_per_sample;
            let sample = match (audio_format, bits_per_sample) {
                (1, 16) => {
                    let v = i16::from_le_bytes([raw[off], raw[off + 1]]);
                    v as f32 / 32768.0
                }
                (1, 24) => {
                    let b0 = raw[off] as i32;
                    let b1 = (raw[off + 1] as i32) << 8;
                    let b2 = (raw[off + 2] as i8 as i32) << 16;
                    (b0 | b1 | b2) as f32 / 8_388_608.0
                }
                (1, 32) => {
                    let v = i32::from_le_bytes([raw[off], raw[off + 1], raw[off + 2], raw[off + 3]]);
                    v as f32 / 2_147_483_648.0
                }
                (3, 32) => {
                    f32::from_le_bytes([raw[off], raw[off + 1], raw[off + 2], raw[off + 3]])
                }
                _ => {
                    return Err(format!(
                        "AUDIO_DECODE_FAILED: unsupported WAV format={audio_format} bits={bits_per_sample}."
                    ));
                }
            };
            sum += sample.clamp(-1.0, 1.0);
        }
        mono.push(sum / ch as f32);
    }

    Ok(DecodedAudio {
        sample_rate,
        mono_samples: mono,
    })
}

/// Write mono f32 samples to a 16-bit PCM WAV file (used for deterministic sync/test fixtures).
pub fn write_wav_mono_i16(path: &Path, sample_rate: u32, samples: &[f32]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("mkdir failed: {e}"))?;
    }
    let data_bytes = (samples.len() * 2) as u32;
    let file_size = 36 + data_bytes;
    let mut f = File::create(path).map_err(|e| format!("create wav failed: {e}"))?;
    f.write_all(b"RIFF").and_then(|_| f.write_all(&file_size.to_le_bytes())).map_err(|e| e.to_string())?;
    f.write_all(b"WAVE").map_err(|e| e.to_string())?;
    f.write_all(b"fmt ").map_err(|e| e.to_string())?;
    f.write_all(&16u32.to_le_bytes()).map_err(|e| e.to_string())?;
    f.write_all(&1u16.to_le_bytes()).map_err(|e| e.to_string())?; // PCM
    f.write_all(&1u16.to_le_bytes()).map_err(|e| e.to_string())?; // mono
    f.write_all(&sample_rate.to_le_bytes()).map_err(|e| e.to_string())?;
    f.write_all(&(sample_rate * 2).to_le_bytes()).map_err(|e| e.to_string())?;
    f.write_all(&2u16.to_le_bytes()).map_err(|e| e.to_string())?;
    f.write_all(&16u16.to_le_bytes()).map_err(|e| e.to_string())?;
    f.write_all(b"data").map_err(|e| e.to_string())?;
    f.write_all(&data_bytes.to_le_bytes()).map_err(|e| e.to_string())?;
    for &s in samples {
        let q = (s.clamp(-1.0, 1.0) * 32767.0).round() as i16;
        f.write_all(&q.to_le_bytes()).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Interpolate a `FeatureFrame` at any arbitrary timestamp from a precomputed feature sequence.
pub fn sample_features_at(frames: &[FeatureFrame], time_seconds: f64) -> FeatureFrame {
    if frames.is_empty() {
        return FeatureFrame::default();
    }
    if time_seconds <= frames[0].time_seconds {
        return frames[0];
    }
    if time_seconds >= frames[frames.len() - 1].time_seconds {
        return frames[frames.len() - 1];
    }
    let idx = frames
        .partition_point(|f| f.time_seconds < time_seconds)
        .saturating_sub(1);
    let a = frames[idx];
    let b = frames[(idx + 1).min(frames.len() - 1)];
    let span = (b.time_seconds - a.time_seconds).max(1e-9);
    let t = ((time_seconds - a.time_seconds) / span).clamp(0.0, 1.0) as f32;
    let lerp = |x: f32, y: f32| x + (y - x) * t;
    FeatureFrame {
        sample_index: a.sample_index,
        time_seconds,
        sample_rate: a.sample_rate,
        bands: [
            lerp(a.bands[0], b.bands[0]),
            lerp(a.bands[1], b.bands[1]),
            lerp(a.bands[2], b.bands[2]),
            lerp(a.bands[3], b.bands[3]),
            lerp(a.bands[4], b.bands[4]),
            lerp(a.bands[5], b.bands[5]),
        ],
        rms: lerp(a.rms, b.rms),
        // Events are not interpolated; hold peak if frame falls in hop window
        kick: a.kick.max(b.kick),
        onset: a.onset.max(b.onset),
        beat: 0.0,
    }
}
