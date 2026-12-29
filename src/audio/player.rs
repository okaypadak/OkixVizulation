use super::SharedAudioBuffer;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, Stream, StreamConfig};
use std::fs::File;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{DecoderOptions, CODEC_TYPE_NULL};
use symphonia::core::errors::Error;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

#[derive(Clone)]
pub struct PlaybackState {
    #[allow(dead_code)]
    pub title: String,
    pub sample_rate: u32,
    #[allow(dead_code)]
    pub channels: usize,
    pub total_frames: usize,
    pub position_frames: Arc<AtomicUsize>,
    pub paused: Arc<AtomicBool>,
    #[allow(dead_code)]
    pub volume: Arc<Mutex<f32>>,
}

impl PlaybackState {
    pub fn progress(&self) -> f32 {
        if self.total_frames == 0 {
            return 0.0;
        }
        (self.position_frames.load(Ordering::Relaxed) as f32 / self.total_frames as f32)
            .clamp(0.0, 1.0)
    }

    pub fn elapsed_secs(&self) -> f32 {
        self.position_frames.load(Ordering::Relaxed) as f32 / self.sample_rate.max(1) as f32
    }

    pub fn duration_secs(&self) -> f32 {
        self.total_frames as f32 / self.sample_rate.max(1) as f32
    }

    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::Relaxed)
    }

    pub fn toggle_pause(&self) {
        let cur = self.paused.load(Ordering::Relaxed);
        self.paused.store(!cur, Ordering::Relaxed);
    }

    pub fn seek_ratio(&self, ratio: f32) {
        let clamped = ratio.clamp(0.0, 0.999);
        let frame = (clamped * self.total_frames as f32) as usize;
        self.position_frames.store(frame, Ordering::Relaxed);
    }
}

pub struct FileAudioPlayer {
    _stream: Stream,
    pub state: PlaybackState,
}

impl FileAudioPlayer {
    pub fn open(path: &Path, buffer: SharedAudioBuffer) -> Result<Self, String> {
        let (pcm_samples, sample_rate, channels) = decode_audio_file(path)?;
        if pcm_samples.is_empty() || channels == 0 {
            return Err("Ses dosyasi bos".to_string());
        }

        let total_frames = pcm_samples.len() / channels;
        let title = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Ses Dosyasi")
            .to_string();

        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or_else(|| "Ses cikis cihazi bulunamadi".to_string())?;
        let supported = device
            .default_output_config()
            .map_err(|e| format!("Ses yapilandirma hatasi: {}", e))?;
        let out_config: StreamConfig = supported.clone().into();
        let out_channels = out_config.channels as usize;
        let out_rate = out_config.sample_rate.0;

        // Resample linearly if file sample rate differs from device output rate.
        let (final_samples, final_rate) = if out_rate != sample_rate {
            (
                resample_linear(&pcm_samples, channels, sample_rate, out_rate),
                out_rate,
            )
        } else {
            (pcm_samples, sample_rate)
        };
        let final_total_frames = final_samples.len() / channels;
        buffer.set_sample_rate(final_rate);

        let position_frames = Arc::new(AtomicUsize::new(0));
        let paused = Arc::new(AtomicBool::new(false));
        let volume = Arc::new(Mutex::new(0.9_f32));

        let samples_arc = Arc::new(final_samples);
        let state = PlaybackState {
            title: title.clone(),
            sample_rate: final_rate,
            channels,
            total_frames: final_total_frames,
            position_frames: position_frames.clone(),
            paused: paused.clone(),
            volume: volume.clone(),
        };

        let _ = total_frames;
        let stream = match supported.sample_format() {
            SampleFormat::F32 => build_output_f32(
                &device,
                &out_config,
                samples_arc,
                channels,
                out_channels,
                final_total_frames,
                position_frames,
                paused,
                volume,
                buffer.clone(),
            )?,
            SampleFormat::I16 => build_output_i16(
                &device,
                &out_config,
                samples_arc,
                channels,
                out_channels,
                final_total_frames,
                position_frames,
                paused,
                volume,
                buffer.clone(),
            )?,
            _ => {
                return Err("Desteklenmeyen ses cikis formati".to_string());
            }
        };

        stream
            .play()
            .map_err(|e| format!("Ses oynatma baslatilamadi: {}", e))?;
        buffer.set_status(format!("Caliniyor: {}", title));

        Ok(Self {
            _stream: stream,
            state,
        })
    }
}

fn fill_mono_and_out(
    out_buf: &mut [f32],
    samples: &[f32],
    in_ch: usize,
    out_ch: usize,
    total_frames: usize,
    pos: &AtomicUsize,
    paused: &AtomicBool,
    volume: &Mutex<f32>,
    fft_buf: &SharedAudioBuffer,
) {
    if paused.load(Ordering::Relaxed) || total_frames == 0 {
        out_buf.fill(0.0);
        return;
    }

    let vol = volume.lock().map(|v| *v).unwrap_or(0.9);
    let mut cur = pos.load(Ordering::Relaxed);
    let mut mono_chunk = Vec::with_capacity(out_buf.len() / out_ch.max(1));

    for frame in out_buf.chunks_mut(out_ch) {
        if cur >= total_frames {
            cur = 0; // loop smoothly
        }
        let base = cur * in_ch;
        let mut sum = 0.0;
        for c in 0..out_ch {
            let src_c = c.min(in_ch - 1);
            let s = samples[base + src_c] * vol;
            frame[c] = s;
            sum += s;
        }
        mono_chunk.push(sum / out_ch.max(1) as f32);
        cur += 1;
    }

    pos.store(cur, Ordering::Relaxed);
    fft_buf.push_mono(&mono_chunk);
}

#[allow(clippy::too_many_arguments)]
fn build_output_f32(
    device: &cpal::Device,
    config: &StreamConfig,
    samples: Arc<Vec<f32>>,
    in_ch: usize,
    out_ch: usize,
    total_frames: usize,
    pos: Arc<AtomicUsize>,
    paused: Arc<AtomicBool>,
    volume: Arc<Mutex<f32>>,
    fft_buf: SharedAudioBuffer,
) -> Result<Stream, String> {
    device
        .build_output_stream(
            config,
            move |data: &mut [f32], _| {
                fill_mono_and_out(
                    data,
                    &samples,
                    in_ch,
                    out_ch,
                    total_frames,
                    &pos,
                    &paused,
                    &volume,
                    &fft_buf,
                );
            },
            |err| eprintln!("Oynatma hatasi: {}", err),
            None,
        )
        .map_err(|e| format!("Cikis akisi hatasi: {}", e))
}

#[allow(clippy::too_many_arguments)]
fn build_output_i16(
    device: &cpal::Device,
    config: &StreamConfig,
    samples: Arc<Vec<f32>>,
    in_ch: usize,
    out_ch: usize,
    total_frames: usize,
    pos: Arc<AtomicUsize>,
    paused: Arc<AtomicBool>,
    volume: Arc<Mutex<f32>>,
    fft_buf: SharedAudioBuffer,
) -> Result<Stream, String> {
    device
        .build_output_stream(
            config,
            move |data: &mut [i16], _| {
                let mut temp = vec![0.0_f32; data.len()];
                fill_mono_and_out(
                    &mut temp,
                    &samples,
                    in_ch,
                    out_ch,
                    total_frames,
                    &pos,
                    &paused,
                    &volume,
                    &fft_buf,
                );
                for (dst, src) in data.iter_mut().zip(temp.iter()) {
                    *dst = (src.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
                }
            },
            |err| eprintln!("Oynatma hatasi: {}", err),
            None,
        )
        .map_err(|e| format!("Cikis akisi hatasi: {}", e))
}

fn decode_audio_file(path: &Path) -> Result<(Vec<f32>, u32, usize), String> {
    let file = File::open(path).map_err(|e| format!("Dosya acilamadi: {}", e))?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());

    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }

    let probed = symphonia::default::get_probe()
        .format(
            &hint,
            mss,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .map_err(|e| format!("Ses formati okunamadi: {}", e))?;

    let mut format = probed.format;
    let track = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .ok_or_else(|| "Ses izi bulunamadi".to_string())?;
    let track_id = track.id;
    let sample_rate = track.codec_params.sample_rate.unwrap_or(44100);
    let channels = track
        .codec_params
        .channels
        .map(|c| c.count())
        .unwrap_or(2)
        .max(1);

    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|e| format!("Codec olusturulamadi: {}", e))?;

    let mut out = Vec::<f32>::new();
    let mut sample_buf: Option<SampleBuffer<f32>> = None;

    loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(Error::IoError(_)) => break,
            Err(Error::ResetRequired) => break,
            Err(_) => break,
        };

        if packet.track_id() != track_id {
            continue;
        }

        match decoder.decode(&packet) {
            Ok(audio_buf) => {
                if sample_buf.is_none() {
                    let spec = *audio_buf.spec();
                    let duration = audio_buf.capacity() as u64;
                    sample_buf = Some(SampleBuffer::<f32>::new(duration, spec));
                }
                if let Some(buf) = &mut sample_buf {
                    buf.copy_interleaved_ref(audio_buf);
                    out.extend_from_slice(buf.samples());
                }
            }
            Err(Error::DecodeError(_)) => continue,
            Err(_) => break,
        }
    }

    Ok((out, sample_rate, channels))
}

fn resample_linear(input: &[f32], channels: usize, src_rate: u32, dst_rate: u32) -> Vec<f32> {
    let src_frames = input.len() / channels;
    if src_frames < 2 || src_rate == 0 || dst_rate == 0 {
        return input.to_vec();
    }
    let ratio = src_rate as f64 / dst_rate as f64;
    let dst_frames = ((src_frames as f64) / ratio).round() as usize;
    let mut out = Vec::with_capacity(dst_frames * channels);

    for i in 0..dst_frames {
        let src_pos = i as f64 * ratio;
        let idx = (src_pos.floor() as usize).min(src_frames - 2);
        let frac = (src_pos - idx as f64) as f32;
        for c in 0..channels {
            let s0 = input[idx * channels + c];
            let s1 = input[(idx + 1) * channels + c];
            out.push(s0 + (s1 - s0) * frac);
        }
    }
    out
}
