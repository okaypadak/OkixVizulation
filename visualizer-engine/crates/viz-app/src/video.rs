use serde_json::{json, Value};
use std::path::PathBuf;
use std::time::Instant;
use viz_audio::{decode_audio_file, sample_features_at};
use viz_capture::FfmpegPipe;
use viz_render::{HeadlessBackend, RenderConfig, RendererBackend};
use viz_runtime::RuntimeSession;

pub struct VideoJob {
    pub package: PathBuf,
    pub audio: PathBuf,
    pub output: PathBuf,
    pub fps: u32,
    pub size: RenderConfig,
    pub duration: Option<f64>,
    pub overwrite: bool,
    pub encoder: String,
}

pub fn render(
    job: VideoJob,
    mut progress: impl FnMut(u64, u64) -> bool,
) -> Result<Value, (u8, String)> {
    let VideoJob {
        package,
        audio,
        output,
        fps,
        size,
        duration,
        overwrite,
        encoder,
    } = job;
    let RenderConfig { width, height } = size;
    if !(1..=240).contains(&fps)
        || [width, height]
            .iter()
            .any(|v| !(64..=4096).contains(v) || v % 2 != 0)
        || duration.is_some_and(|t| !t.is_finite() || t <= 0.0)
    {
        return Err((
            2,
            "Use 1-240 FPS, even dimensions in 64-4096 and a positive duration.".into(),
        ));
    }
    let mut session = RuntimeSession::new();
    session.load_package(&package).map_err(|report| {
        (
            report.exit_code() as u8,
            report
                .errors
                .iter()
                .map(|e| format!("[{}] {}: {}", e.code, e.path, e.message))
                .collect::<Vec<_>>()
                .join("\n"),
        )
    })?;
    let audio_data = decode_audio_file(&audio).map_err(|e| (5, e))?;
    let audio_duration = audio_data.duration_seconds();
    let features = audio_data.extract_features();
    let render_duration = duration.unwrap_or(audio_duration);
    let total = (render_duration * f64::from(fps)).ceil().max(1.0) as u64;
    let mut backend = HeadlessBackend::default();
    backend.resize(size);
    backend
        .load_scene(session.active_package.as_ref().unwrap())
        .map_err(|e| (5, e))?;
    session.play();

    let started = Instant::now();
    let mut pipe = FfmpegPipe::start(&output, &audio, width, height, fps, &encoder, overwrite)
        .map_err(|e| (6, e))?;
    let mut rgba = vec![0; width as usize * height as usize * 4];
    let dt = 1.0 / fps as f32;
    for frame in 0..total {
        if !progress(frame, total) {
            return Err((130, "Export cancelled.".into()));
        }
        let t = frame as f64 / f64::from(fps);
        let features = sample_features_at(&features, t);
        if let Some(desired) = session.tick(&features, if frame == 0 { 0.0 } else { dt }) {
            backend.apply_frame(&desired);
            backend.render_rgba(&mut rgba).map_err(|e| (5, e))?;
            pipe.write_frame(&rgba).map_err(|e| (6, e))?;
        }
    }
    if !progress(total, total) {
        return Err((130, "Export cancelled.".into()));
    }
    let codec = pipe.video_codec.clone();
    let path = pipe
        .finish(|| progress(total, total))
        .map_err(|e| (6, e))?
        .ok_or_else(|| (130, "Export cancelled.".into()))?;
    Ok(json!({
        "status": "rendered",
        "output": path.display().to_string(),
        "frames": total,
        "fps": fps,
        "resolution": format!("{width}x{height}"),
        "durationSeconds": render_duration,
        "videoCodec": codec,
        "elapsedSeconds": started.elapsed().as_secs_f64()
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires local FFmpeg"]
    fn cancelling_export_before_publish_removes_staged_output() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("viz-cancel-{}-{stamp}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let audio = dir.join("silence.wav");
        let output = dir.join("cancelled.mp4");
        viz_audio::write_wav_mono_i16(&audio, 48_000, &[0.0; 48_000]).unwrap();
        let package = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../contracts/v1/fixtures/minimal-static.viz");
        let mut finalizing = false;
        let result = render(
            VideoJob {
                package,
                audio: audio.clone(),
                output,
                fps: 10,
                size: RenderConfig {
                    width: 64,
                    height: 64,
                },
                duration: None,
                overwrite: false,
                encoder: "x264".into(),
            },
            |done, total| {
                if done < total {
                    return true;
                }
                let keep_running = !finalizing;
                finalizing = true;
                keep_running
            },
        );
        assert_eq!(result.unwrap_err().0, 130);
        std::fs::remove_file(audio).unwrap();
        std::fs::remove_dir(dir).expect("cancelled export left files behind");
    }
}
