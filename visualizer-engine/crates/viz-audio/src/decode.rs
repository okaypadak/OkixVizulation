//! Universal audio file decoder supporting WAV (fast path) plus MP3, FLAC, OGG, AAC, and M4A via Symphonia.

use crate::wav::{decode_wav_file, DecodedAudio};
use std::fs::File;
use std::path::Path;
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{DecoderOptions, CODEC_TYPE_NULL};
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

/// Decode WAV, MP3, FLAC, OGG, AAC, or M4A into mono normalized PCM samples.
pub fn decode_audio_file(path: &Path) -> Result<DecodedAudio, String> {
    if path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("wav"))
    {
        if let Ok(wav) = decode_wav_file(path) {
            return Ok(wav);
        }
    }

    let file = File::open(path)
        .map_err(|e| format!("AUDIO_DECODE_FAILED: cannot open '{}': {e}", path.display()))?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());

    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }

    let probed = symphonia::default::get_probe()
        .format(&hint, mss, &FormatOptions::default(), &MetadataOptions::default())
        .map_err(|e| format!("AUDIO_DECODE_FAILED: unsupported container/format: {e}"))?;
    let mut format = probed.format;

    let track = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .ok_or_else(|| "AUDIO_DECODE_FAILED: no decodable audio track found.".to_string())?;
    let track_id = track.id;
    let sample_rate = track
        .codec_params
        .sample_rate
        .ok_or_else(|| "AUDIO_DECODE_FAILED: missing sample rate metadata.".to_string())?;
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|e| format!("AUDIO_DECODE_FAILED: cannot initialize decoder: {e}"))?;

    let mut mono = Vec::new();
    let mut sample_buf: Option<SampleBuffer<f32>> = None;

    loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(SymError::ResetRequired) => continue,
            Err(SymError::IoError(err)) if err.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(_) => break,
        };
        if packet.track_id() != track_id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(d) => d,
            Err(SymError::DecodeError(_)) => continue,
            Err(SymError::ResetRequired) => continue,
            Err(e) => return Err(format!("AUDIO_DECODE_FAILED: decode error: {e}")),
        };
        let spec = *decoded.spec();
        let ch = spec.channels.count().max(1);
        let duration = decoded.capacity() as u64;
        let buf = sample_buf.get_or_insert_with(|| SampleBuffer::<f32>::new(duration, spec));
        if buf.capacity() < decoded.frames() * ch {
            *buf = SampleBuffer::<f32>::new(decoded.frames() as u64, spec);
        }
        buf.copy_interleaved_ref(decoded);
        let samples = buf.samples();
        for frame in samples.chunks_exact(ch) {
            let sum: f32 = frame.iter().copied().sum();
            mono.push((sum / ch as f32).clamp(-1.0, 1.0));
        }
    }

    if mono.is_empty() {
        return Err("AUDIO_DECODE_FAILED: decoded zero audio samples.".into());
    }

    Ok(DecodedAudio {
        sample_rate,
        mono_samples: mono,
    })
}
