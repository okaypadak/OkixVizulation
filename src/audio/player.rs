use super::ring::StreamingStereoFifo;
use super::SharedAudioBuffer;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, Stream, StreamConfig};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{DecoderOptions, CODEC_TYPE_NULL};
use symphonia::core::errors::Error;
use symphonia::core::formats::{FormatOptions, SeekMode, SeekTo};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use symphonia::core::units::Time;

#[derive(Clone)]
pub struct PlaybackState {
    #[allow(dead_code)]
    pub title: String,
    #[allow(dead_code)]
    pub sample_rate: u32,
    pub duration_ms: u64,
    pub position_ms: Arc<AtomicU64>,
    pub paused: Arc<AtomicBool>,
    pub finished: Arc<AtomicBool>,
    pub volume_bits: Arc<AtomicU32>,
    seek_request_ms: Arc<AtomicU64>,
}

const NO_SEEK: u64 = u64::MAX;

impl PlaybackState {
    pub fn progress(&self) -> f32 {
        if self.duration_ms == 0 {
            return 0.0;
        }
        (self.position_ms.load(Ordering::Relaxed) as f32 / self.duration_ms as f32).clamp(0.0, 1.0)
    }

    pub fn elapsed_secs(&self) -> f32 {
        self.position_ms.load(Ordering::Relaxed) as f32 / 1000.0
    }

    pub fn duration_secs(&self) -> f32 {
        self.duration_ms as f32 / 1000.0
    }

    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::Relaxed)
    }

    pub fn is_finished(&self) -> bool {
        self.finished.load(Ordering::Relaxed)
    }

    pub fn toggle_pause(&self) {
        let cur = self.paused.load(Ordering::Relaxed);
        self.paused.store(!cur, Ordering::Relaxed);
    }

    pub fn seek_ratio(&self, ratio: f32) {
        let clamped = ratio.clamp(0.0, 0.999);
        let target_ms = (clamped * self.duration_ms as f32) as u64;
        self.seek_request_ms.store(target_ms, Ordering::Relaxed);
        self.position_ms.store(target_ms, Ordering::Relaxed);
        self.finished.store(false, Ordering::Relaxed);
    }

    #[allow(dead_code)]
    pub fn volume(&self) -> f32 {
        f32::from_bits(self.volume_bits.load(Ordering::Relaxed)).clamp(0.0, 1.5)
    }

    pub fn set_volume(&self, v: f32) {
        self.volume_bits
            .store(v.clamp(0.0, 1.5).to_bits(), Ordering::Relaxed);
    }
}

pub struct FileAudioPlayer {
    _stream: Stream,
    pub state: PlaybackState,
    stop_flag: Arc<AtomicBool>,
    decoder_thread: Option<JoinHandle<()>>,
}

impl Drop for FileAudioPlayer {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::Relaxed);
        if let Some(handle) = self.decoder_thread.take() {
            let _ = handle.join();
        }
    }
}

impl FileAudioPlayer {
    pub fn open(path: &Path, buffer: SharedAudioBuffer, initial_volume: f32) -> Result<Self, String> {
        let path_buf = path.to_path_buf();
        let title = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Ses Dosyası")
            .to_string();

        // Probe file metadata first so we know sample rate & duration before starting playback.
        let (src_rate, duration_ms) = probe_audio_meta(&path_buf)?;

        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or_else(|| "Ses çıkış cihazı bulunamadı".to_string())?;
        let supported = device
            .default_output_config()
            .map_err(|e| format!("Ses yapılandırma hatası: {}", e))?;
        let out_config: StreamConfig = supported.clone().into();
        let out_channels = (out_config.channels as usize).max(1);
        let out_rate = out_config.sample_rate.0.max(8000);

        buffer.reset_metrics();
        buffer.set_sample_rate(out_rate);

        // Lock-free stereo FIFO (~2 seconds at 48 kHz = 131072 stereo frames).
        let fifo = Arc::new(StreamingStereoFifo::new(131_072));
        let stop_flag = Arc::new(AtomicBool::new(false));
        let paused = Arc::new(AtomicBool::new(false));
        let finished = Arc::new(AtomicBool::new(false));
        let position_ms = Arc::new(AtomicU64::new(0));
        let played_frames = Arc::new(AtomicU64::new(0));
        let seek_request_ms = Arc::new(AtomicU64::new(NO_SEEK));
        let volume_bits = Arc::new(AtomicU32::new(initial_volume.clamp(0.0, 1.5).to_bits()));

        let state = PlaybackState {
            title: title.clone(),
            sample_rate: out_rate,
            duration_ms,
            position_ms: position_ms.clone(),
            paused: paused.clone(),
            finished: finished.clone(),
            volume_bits: volume_bits.clone(),
            seek_request_ms: seek_request_ms.clone(),
        };

        // Spawn background streaming decoder thread (zero RAM bloat on large FLAC/MP3 files).
        let thread_fifo = fifo.clone();
        let thread_stop = stop_flag.clone();
        let thread_finished = finished.clone();
        let thread_seek = seek_request_ms.clone();
        let thread_pos = position_ms.clone();
        let thread_played = played_frames.clone();
        let decoder_thread = thread::spawn(move || {
            stream_decode_loop(
                &path_buf,
                src_rate,
                out_rate,
                thread_fifo,
                thread_stop,
                thread_finished,
                thread_seek,
                thread_pos,
                thread_played,
            );
        });

        let stream = match supported.sample_format() {
            SampleFormat::F32 => build_output_f32(
                &device,
                &out_config,
                out_channels,
                out_rate,
                fifo,
                paused,
                volume_bits,
                played_frames,
                position_ms,
                buffer.clone(),
            )?,
            SampleFormat::I16 => build_output_i16(
                &device,
                &out_config,
                out_channels,
                out_rate,
                fifo,
                paused,
                volume_bits,
                played_frames,
                position_ms,
                buffer.clone(),
            )?,
            _ => return Err("Desteklenmeyen ses çıkış formatı".to_string()),
        };

        stream
            .play()
            .map_err(|e| format!("Ses oynatma başlatılamadı: {}", e))?;
        buffer.set_status(format!("Çalınıyor: {}", title));

        Ok(Self {
            _stream: stream,
            state,
            stop_flag,
            decoder_thread: Some(decoder_thread),
        })
    }
}

fn probe_audio_meta(path: &Path) -> Result<(u32, u64), String> {
    let file = File::open(path).map_err(|e| format!("Dosya açılamadı: {}", e))?;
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
        .map_err(|e| format!("Ses formatı okunamadı: {}", e))?;
    let track = probed
        .format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .ok_or_else(|| "Ses izi bulunamadı".to_string())?;
    let sr = track.codec_params.sample_rate.unwrap_or(44100).max(8000);
    let dur_ms = if let (Some(frames), Some(tb)) =
        (track.codec_params.n_frames, track.codec_params.time_base)
    {
        let t = tb.calc_time(frames);
        t.seconds * 1000 + (t.frac * 1000.0) as u64
    } else if let Some(frames) = track.codec_params.n_frames {
        frames * 1000 / sr as u64
    } else {
        0
    };
    Ok((sr, dur_ms))
}

#[allow(clippy::too_many_arguments)]
fn stream_decode_loop(
    path: &PathBuf,
    src_rate_hint: u32,
    out_rate: u32,
    fifo: Arc<StreamingStereoFifo>,
    stop: Arc<AtomicBool>,
    finished: Arc<AtomicBool>,
    seek_req_ms: Arc<AtomicU64>,
    pos_ms: Arc<AtomicU64>,
    played_frames: Arc<AtomicU64>,
) {
    let file = match File::open(path) {
        Ok(f) => f,
        Err(_) => {
            finished.store(true, Ordering::Relaxed);
            return;
        }
    };
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let probed = match symphonia::default::get_probe().format(
        &hint,
        mss,
        &FormatOptions::default(),
        &MetadataOptions::default(),
    ) {
        Ok(p) => p,
        Err(_) => {
            finished.store(true, Ordering::Relaxed);
            return;
        }
    };

    let mut format = probed.format;
    let track = match format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
    {
        Some(t) => t,
        None => {
            finished.store(true, Ordering::Relaxed);
            return;
        }
    };
    let track_id = track.id;
    let src_rate = track.codec_params.sample_rate.unwrap_or(src_rate_hint).max(8000);
    let mut decoder = match symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
    {
        Ok(d) => d,
        Err(_) => {
            finished.store(true, Ordering::Relaxed);
            return;
        }
    };

    let ratio = src_rate as f64 / out_rate as f64;
    let mut resample_accum = 0.0_f64;
    let mut prev_l = 0.0_f32;
    let mut prev_r = 0.0_f32;
    let mut sample_buf: Option<SampleBuffer<f32>> = None;

    while !stop.load(Ordering::Relaxed) {
        // Handle pending seek requests.
        let req = seek_req_ms.swap(NO_SEEK, Ordering::Relaxed);
        if req != NO_SEEK {
            let secs = req / 1000;
            let frac = (req % 1000) as f64 / 1000.0;
            if format
                .seek(
                    SeekMode::Coarse,
                    SeekTo::Time {
                        time: Time::new(secs, frac),
                        track_id: Some(track_id),
                    },
                )
                .is_ok()
            {
                decoder.reset();
                fifo.clear_by_producer();
                let target_frames = (req as f64 * out_rate as f64 / 1000.0) as u64;
                played_frames.store(target_frames, Ordering::Relaxed);
                pos_ms.store(req, Ordering::Relaxed);
                finished.store(false, Ordering::Relaxed);
                resample_accum = 0.0;
            }
        }

        // Wait gently if FIFO is nearly full.
        if fifo.available_write() < 4096 {
            thread::sleep(Duration::from_millis(8));
            continue;
        }

        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(Error::IoError(_)) => {
                // Wait until queued samples drain before signaling EOF.
                while !stop.load(Ordering::Relaxed)
                    && fifo.available_write() < 131_072 - 1024
                {
                    if seek_req_ms.load(Ordering::Relaxed) != NO_SEEK {
                        break;
                    }
                    thread::sleep(Duration::from_millis(20));
                }
                if seek_req_ms.load(Ordering::Relaxed) != NO_SEEK {
                    continue;
                }
                finished.store(true, Ordering::Relaxed);
                thread::sleep(Duration::from_millis(60));
                continue;
            }
            Err(_) => {
                finished.store(true, Ordering::Relaxed);
                break;
            }
        };

        if packet.track_id() != track_id {
            continue;
        }

        match decoder.decode(&packet) {
            Ok(audio_buf) => {
                let ch = audio_buf.spec().channels.count().max(1);
                if sample_buf.is_none() {
                    let spec = *audio_buf.spec();
                    let capacity = audio_buf.capacity() as u64;
                    sample_buf = Some(SampleBuffer::<f32>::new(capacity, spec));
                }
                if let Some(buf) = &mut sample_buf {
                    buf.copy_interleaved_ref(audio_buf);
                    let samples = buf.samples();
                    for frame in samples.chunks(ch) {
                        let l = frame[0];
                        let r = if ch > 1 { frame[1] } else { l };

                        // Lightweight streaming linear resampler.
                        while resample_accum < 1.0 && !stop.load(Ordering::Relaxed) {
                            let frac = resample_accum as f32;
                            let out_l = prev_l + (l - prev_l) * frac;
                            let out_r = prev_r + (r - prev_r) * frac;
                            while !fifo.push(out_l, out_r) {
                                if stop.load(Ordering::Relaxed)
                                    || seek_req_ms.load(Ordering::Relaxed) != NO_SEEK
                                {
                                    break;
                                }
                                thread::sleep(Duration::from_millis(3));
                            }
                            resample_accum += ratio;
                        }
                        resample_accum -= 1.0;
                        prev_l = l;
                        prev_r = r;
                    }
                }
            }
            Err(Error::DecodeError(_)) => continue,
            Err(_) => break,
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn build_output_f32(
    device: &cpal::Device,
    config: &StreamConfig,
    out_ch: usize,
    out_rate: u32,
    fifo: Arc<StreamingStereoFifo>,
    paused: Arc<AtomicBool>,
    volume_bits: Arc<AtomicU32>,
    played_frames: Arc<AtomicU64>,
    pos_ms: Arc<AtomicU64>,
    fft_buf: SharedAudioBuffer,
) -> Result<Stream, String> {
    device
        .build_output_stream(
            config,
            move |data: &mut [f32], _| {
                if paused.load(Ordering::Relaxed) {
                    data.fill(0.0);
                    return;
                }
                let vol = f32::from_bits(volume_bits.load(Ordering::Relaxed)).clamp(0.0, 1.5);
                fft_buf.mark_callback();
                let mut count = 0_u64;
                for frame in data.chunks_mut(out_ch) {
                    let (l, r) = match fifo.pop() {
                        Some((a, b)) => (a * vol, b * vol),
                        None => (0.0, 0.0),
                    };
                    frame[0] = l;
                    if out_ch > 1 {
                        frame[1] = r;
                        for c in frame.iter_mut().skip(2) {
                            *c = (l + r) * 0.5;
                        }
                    }
                    fft_buf.push_stereo_sample(l, r);
                    count += 1;
                }
                let total = played_frames.fetch_add(count, Ordering::Relaxed) + count;
                pos_ms.store(total * 1000 / out_rate as u64, Ordering::Relaxed);
            },
            |err| eprintln!("Oynatma hatasi: {}", err),
            None,
        )
        .map_err(|e| format!("Çıkış akışı hatası: {}", e))
}

#[allow(clippy::too_many_arguments)]
fn build_output_i16(
    device: &cpal::Device,
    config: &StreamConfig,
    out_ch: usize,
    out_rate: u32,
    fifo: Arc<StreamingStereoFifo>,
    paused: Arc<AtomicBool>,
    volume_bits: Arc<AtomicU32>,
    played_frames: Arc<AtomicU64>,
    pos_ms: Arc<AtomicU64>,
    fft_buf: SharedAudioBuffer,
) -> Result<Stream, String> {
    device
        .build_output_stream(
            config,
            move |data: &mut [i16], _| {
                if paused.load(Ordering::Relaxed) {
                    data.fill(0);
                    return;
                }
                let vol = f32::from_bits(volume_bits.load(Ordering::Relaxed)).clamp(0.0, 1.5);
                let scale = i16::MAX as f32;
                fft_buf.mark_callback();
                let mut count = 0_u64;
                for frame in data.chunks_mut(out_ch) {
                    let (l, r) = match fifo.pop() {
                        Some((a, b)) => (a * vol, b * vol),
                        None => (0.0, 0.0),
                    };
                    frame[0] = (l.clamp(-1.0, 1.0) * scale) as i16;
                    if out_ch > 1 {
                        frame[1] = (r.clamp(-1.0, 1.0) * scale) as i16;
                        let m = (((l + r) * 0.5).clamp(-1.0, 1.0) * scale) as i16;
                        for c in frame.iter_mut().skip(2) {
                            *c = m;
                        }
                    }
                    fft_buf.push_stereo_sample(l, r);
                    count += 1;
                }
                let total = played_frames.fetch_add(count, Ordering::Relaxed) + count;
                pos_ms.store(total * 1000 / out_rate as u64, Ordering::Relaxed);
            },
            |err| eprintln!("Oynatma hatasi: {}", err),
            None,
        )
        .map_err(|e| format!("Çıkış akışı hatası: {}", e))
}

/// Simple playlist manager supporting multiple tracks, folders, next/prev, and shuffle.
pub struct Playlist {
    pub items: Vec<PathBuf>,
    pub index: usize,
    pub shuffle: bool,
    shuffle_seed: u64,
}

impl Playlist {
    pub fn new() -> Self {
        Self {
            items: Vec::new(),
            index: 0,
            shuffle: false,
            shuffle_seed: 0x9E37_79B9_7F4A_7C15,
        }
    }

    pub fn is_audio_file(path: &Path) -> bool {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase());
        matches!(
            ext.as_deref(),
            Some("mp3" | "wav" | "flac" | "ogg" | "m4a" | "aac")
        )
    }

    pub fn add_paths(&mut self, paths: Vec<PathBuf>) -> Option<PathBuf> {
        let first_added_idx = self.items.len();
        for p in paths {
            if p.is_dir() {
                if let Ok(rd) = std::fs::read_dir(&p) {
                    let mut children: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
                    children.sort();
                    for child in children {
                        if child.is_file() && Self::is_audio_file(&child) {
                            self.items.push(child);
                        }
                    }
                }
            } else if p.is_file() && Self::is_audio_file(&p) {
                self.items.push(p);
            }
        }
        if self.items.len() > first_added_idx {
            self.index = first_added_idx;
            self.items.get(self.index).cloned()
        } else {
            None
        }
    }

    pub fn next_track(&mut self) -> Option<PathBuf> {
        if self.items.is_empty() {
            return None;
        }
        if self.shuffle && self.items.len() > 1 {
            self.shuffle_seed = self
                .shuffle_seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            let mut next = (self.shuffle_seed as usize) % self.items.len();
            if next == self.index {
                next = (next + 1) % self.items.len();
            }
            self.index = next;
        } else {
            self.index = (self.index + 1) % self.items.len();
        }
        self.items.get(self.index).cloned()
    }

    pub fn prev_track(&mut self) -> Option<PathBuf> {
        if self.items.is_empty() {
            return None;
        }
        let len = self.items.len();
        self.index = (self.index + len - 1) % len;
        self.items.get(self.index).cloned()
    }

    pub fn toggle_shuffle(&mut self) {
        self.shuffle = !self.shuffle;
    }
}
