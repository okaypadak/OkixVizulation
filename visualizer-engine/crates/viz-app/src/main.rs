mod player_window;

use clap::{Parser, Subcommand};
use serde_json::json;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;
use viz_audio::{decode_audio_file, gen_sine, list_capture_devices, sample_features_at, DspAnalyzer, FeatureFrame, ANALYSIS_SAMPLE_RATE, FFT_SIZE};
use viz_capture::{probe_encoders, FfmpegPipe};
use viz_contract::{SUPPORTED_CAPABILITIES, SUPPORTED_FORMAT_MAJOR_MINOR};
use viz_package::{load_and_validate_package, LoadOutcome};
use viz_render::{HeadlessBackend, RenderConfig, RendererBackend};
use viz_runtime::RuntimeSession;

#[derive(Parser)]
#[command(name = "visualizer-engine", version, about = "VPF v1.0 standalone visualizer engine")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Print supported capabilities, format versions, and encoder status
    Capabilities {
        #[arg(long)]
        json: bool,
    },
    /// Validate a .viz package against VPF v1.0 contract
    Validate {
        package: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Inspect package metadata, assets, GLB stats, and bindings
    Inspect {
        package: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// List available audio capture devices
    Devices {
        #[arg(long)]
        json: bool,
    },
    /// Play/preview a .viz package driven by an audio file, live capture, or silent preview
    Play {
        package: PathBuf,
        #[arg(long, conflicts_with = "capture_device")]
        audio: Option<PathBuf>,
        #[arg(long, conflicts_with = "audio")]
        capture_device: Option<String>,
        #[arg(long, default_value_t = 1280)]
        width: u32,
        #[arg(long, default_value_t = 720)]
        height: u32,
        #[arg(long)]
        duration: Option<f64>,
        #[arg(long)]
        headless: bool,
    },
    /// Render offline video with audio mux via FFmpeg (atomic output write)
    Render {
        package: PathBuf,
        #[arg(long)]
        audio: PathBuf,
        #[arg(long, default_value_t = 30)]
        fps: u32,
        #[arg(long, default_value_t = 1280)]
        width: u32,
        #[arg(long, default_value_t = 720)]
        height: u32,
        #[arg(long)]
        duration: Option<f64>,
        #[arg(long)]
        output: PathBuf,
        #[arg(long)]
        overwrite: bool,
        #[arg(long, default_value = "auto")]
        encoder: String,
    },
    /// Run deterministic runtime binding benchmark (headless reference backend)
    Benchmark {
        package: PathBuf,
        #[arg(long, default_value_t = 5)]
        duration: u64,
        #[arg(long, default_value_t = 1920)]
        width: u32,
        #[arg(long, default_value_t = 1080)]
        height: u32,
        #[arg(long)]
        json: bool,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match cli.command {
        Commands::Capabilities { json: as_json } => {
            let enc = probe_encoders();
            if as_json {
                let out = json!({
                    "formatVersionPrefix": SUPPORTED_FORMAT_MAJOR_MINOR,
                    "supportedCapabilities": SUPPORTED_CAPABILITIES,
                    "backend": "hdr-software-reference",
                    "gpuAdapterStatus": "pending-m0-rtx-spike",
                    "encoders": {
                        "ffmpeg": enc.ffmpeg_available,
                        "ffprobe": enc.ffprobe_available,
                        "h264_nvenc": enc.nvenc_available,
                        "default": enc.selected_default
                    }
                });
                println!("{}", serde_json::to_string_pretty(&out).unwrap());
            } else {
                println!("VPF format: {SUPPORTED_FORMAT_MAJOR_MINOR}x");
                println!("Backend: hdr-software-reference (GPU adapter pending M0 RTX spike)");
                println!("FFmpeg: {}, FFprobe: {}, NVENC: {}", enc.ffmpeg_available, enc.ffprobe_available, enc.nvenc_available);
                for cap in SUPPORTED_CAPABILITIES {
                    println!("  - {cap}");
                }
            }
            ExitCode::SUCCESS
        }
        Commands::Validate { package, json: as_json } => match load_and_validate_package(&package) {
            LoadOutcome::Valid(pkg) => {
                if as_json {
                    let out = json!({
                        "valid": true,
                        "errors": [],
                        "warnings": pkg.warnings
                    });
                    println!("{}", serde_json::to_string_pretty(&out).unwrap());
                } else {
                    println!("{}: VALID ({} warnings)", package.display(), pkg.warnings.len());
                }
                ExitCode::SUCCESS
            }
            LoadOutcome::Invalid(report) => {
                let code = report.exit_code() as u8;
                if as_json {
                    println!("{}", serde_json::to_string_pretty(&report).unwrap());
                } else {
                    println!("{}: INVALID ({} errors)", package.display(), report.errors.len());
                    for e in &report.errors {
                        eprintln!("  ERROR [{}] {}: {}", e.code, e.path, e.message);
                    }
                }
                ExitCode::from(code)
            }
        },
        Commands::Inspect { package, json: as_json } => match load_and_validate_package(&package) {
            LoadOutcome::Invalid(report) => {
                let code = report.exit_code() as u8;
                if as_json {
                    println!("{}", serde_json::to_string_pretty(&report).unwrap());
                } else {
                    for e in &report.errors {
                        eprintln!("  ERROR [{}] {}: {}", e.code, e.path, e.message);
                    }
                }
                ExitCode::from(code)
            }
            LoadOutcome::Valid(pkg) => {
                let m = &pkg.manifest;
                let g = &pkg.glb_metadata;
                if as_json {
                    let out = json!({
                        "id": m.id,
                        "title": m.title,
                        "revision": m.revision,
                        "formatVersion": m.format_version,
                        "packageSha256": pkg.package_sha256,
                        "sceneGlbBytes": pkg.scene_glb_bytes,
                        "requiredCapabilities": m.required_capabilities,
                        "nodes": g.node_count,
                        "triangles": g.triangle_count,
                        "textures": g.texture_count,
                        "animations": g.animation_count,
                        "bindings": m.bindings.len(),
                        "effects": m.effects.len(),
                        "warnings": pkg.warnings
                    });
                    println!("{}", serde_json::to_string_pretty(&out).unwrap());
                } else {
                    println!("{} ({}) v{} [VPF {}]", m.title, m.id, m.revision, m.format_version);
                    println!("  Nodes: {}, Triangles: {}, Textures: {}, Animations: {}", g.node_count, g.triangle_count, g.texture_count, g.animation_count);
                    println!("  Bindings: {}, Effects: {}", m.bindings.len(), m.effects.len());
                }
                ExitCode::SUCCESS
            }
        },
        Commands::Devices { json: as_json } => {
            let devs = list_capture_devices();
            if as_json {
                println!("{}", serde_json::to_string_pretty(&json!({ "captureDevices": devs })).unwrap());
            } else {
                for d in devs {
                    println!("  - {d}");
                }
            }
            ExitCode::SUCCESS
        }
        Commands::Play {
            package,
            audio,
            capture_device,
            width,
            height,
            duration,
            headless,
        } => {
            if !headless {
                return match player_window::run_live_window(player_window::LiveWindowArgs {
                    package,
                    audio,
                    capture_device,
                    width,
                    height,
                }) {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(msg) => {
                        eprintln!("{msg}");
                        ExitCode::from(5)
                    }
                };
            }
            if capture_device.is_some() {
                eprintln!("AUDIO_DEVICE_LOST: live capture requires interactive mode (omit --headless).");
                return ExitCode::from(5);
            }
            let mut session = RuntimeSession::new();
            if let Err(report) = session.load_package(&package) {
                for e in &report.errors {
                    eprintln!("ERROR [{}] {}: {}", e.code, e.path, e.message);
                }
                return ExitCode::from(report.exit_code() as u8);
            }
            let features = match &audio {
                Some(audio_path) => match decode_audio_file(audio_path) {
                    Ok(decoded) => {
                        eprintln!("Loaded audio: {:.2}s @ {} Hz", decoded.duration_seconds(), decoded.sample_rate);
                        decoded.extract_features()
                    }
                    Err(e) => {
                        eprintln!("{e}");
                        return ExitCode::from(5);
                    }
                },
                None => {
                    eprintln!("WARN: no audio source selected; running in silent preview mode.");
                    Vec::new()
                }
            };
            let play_dur = duration.unwrap_or_else(|| {
                features
                    .last()
                    .map(|f| f.time_seconds)
                    .unwrap_or(2.0)
            });
            let mut backend = HeadlessBackend::default();
            backend.resize(RenderConfig { width, height });
            if let Some(pkg) = session.active_package.as_ref() {
                if let Err(e) = backend.load_scene(pkg) {
                    eprintln!("RENDER_FAILED: {e}");
                    return ExitCode::from(5);
                }
            }
            session.play();
            let dt = 1.0_f32 / 60.0;
            let frames = (play_dur * 60.0).ceil().max(1.0) as u64;
            for i in 0..frames {
                let t = i as f64 / 60.0;
                let feat = if features.is_empty() {
                    FeatureFrame::default()
                } else {
                    sample_features_at(&features, t)
                };
                if let Some(desired) = session.tick(&feat, dt) {
                    backend.apply_frame(&desired);
                    let _ = backend.render_frame();
                }
            }
            println!(
                "{}",
                json!({
                    "status": "completed",
                    "package": session.active_package.as_ref().map(|p| p.manifest.id.as_str()).unwrap_or(""),
                    "frames": backend.frames_rendered,
                    "durationSeconds": play_dur,
                    "resolution": format!("{width}x{height}"),
                    "mode": if audio.is_some() { "audio-file" } else { "silent-preview" }
                })
            );
            ExitCode::SUCCESS
        }
        Commands::Render {
            package,
            audio,
            fps,
            width,
            height,
            duration,
            output,
            overwrite,
            encoder,
        } => {
            if fps == 0 || width < 64 || height < 64 || width % 2 != 0 || height % 2 != 0 {
                eprintln!("Invalid render parameters: fps>0 and even width/height >= 64 required.");
                return ExitCode::from(2);
            }
            let mut session = RuntimeSession::new();
            if let Err(report) = session.load_package(&package) {
                for e in &report.errors {
                    eprintln!("ERROR [{}] {}: {}", e.code, e.path, e.message);
                }
                return ExitCode::from(report.exit_code() as u8);
            }
            let decoded = match decode_audio_file(&audio) {
                Ok(d) => d,
                Err(e) => {
                    eprintln!("{e}");
                    return ExitCode::from(5);
                }
            };
            let features = decoded.extract_features();
            let render_dur = duration.unwrap_or_else(|| decoded.duration_seconds()).max(1.0 / fps as f64);
            let total_frames = (render_dur * fps as f64).ceil() as u64;

            let mut backend = HeadlessBackend::default();
            backend.resize(RenderConfig { width, height });
            if let Some(pkg) = session.active_package.as_ref() {
                if let Err(e) = backend.load_scene(pkg) {
                    eprintln!("RENDER_FAILED: {e}");
                    return ExitCode::from(5);
                }
            }
            session.play();

            let mut pipe = match FfmpegPipe::start(&output, &audio, width, height, fps, &encoder, overwrite) {
                Ok(p) => p,
                Err(e) => {
                    eprintln!("{e}");
                    return ExitCode::from(6);
                }
            };

            let mut rgba = vec![0u8; (width as usize) * (height as usize) * 4];
            let dt = 1.0_f32 / fps as f32;
            let t0 = Instant::now();
            for n in 0..total_frames {
                let t = n as f64 / fps as f64;
                let feat = sample_features_at(&features, t);
                if let Some(desired) = session.tick(&feat, dt) {
                    backend.apply_frame(&desired);
                    if let Err(e) = backend.render_rgba(&mut rgba) {
                        eprintln!("{e}");
                        return ExitCode::from(5);
                    }
                    if let Err(e) = pipe.write_frame(&rgba) {
                        eprintln!("{e}");
                        return ExitCode::from(6);
                    }
                }
            }
            let codec = pipe.video_codec.clone();
            match pipe.finish() {
                Ok(final_path) => {
                    let elapsed = t0.elapsed().as_secs_f64();
                    println!(
                        "{}",
                        json!({
                            "status": "rendered",
                            "output": final_path.display().to_string(),
                            "frames": total_frames,
                            "fps": fps,
                            "resolution": format!("{width}x{height}"),
                            "durationSeconds": render_dur,
                            "videoCodec": codec,
                            "elapsedSeconds": elapsed
                        })
                    );
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("{e}");
                    ExitCode::from(6)
                }
            }
        }
        Commands::Benchmark {
            package,
            duration,
            width,
            height,
            json: as_json,
        } => {
            let mut session = RuntimeSession::new();
            if let Err(report) = session.load_package(&package) {
                let code = report.exit_code() as u8;
                if as_json {
                    println!("{}", serde_json::to_string_pretty(&report).unwrap());
                } else {
                    for e in &report.errors {
                        eprintln!("  ERROR [{}] {}: {}", e.code, e.path, e.message);
                    }
                }
                return ExitCode::from(code);
            }
            let mut backend = HeadlessBackend::default();
            backend.resize(RenderConfig { width, height });
            if let Some(pkg) = session.active_package.as_ref() {
                if let Err(e) = backend.load_scene(pkg) {
                    eprintln!("RENDER_FAILED: {e}");
                    return ExitCode::from(5);
                }
            }
            session.play();

            let mut dsp = DspAnalyzer::new(ANALYSIS_SAMPLE_RATE);
            let test_pcm = gen_sine(100.0, ANALYSIS_SAMPLE_RATE, FFT_SIZE, 0.5);
            let total_frames = duration.saturating_mul(60).max(1);
            let dt = 1.0_f32 / 60.0;
            let mut frame_ms: Vec<f64> = Vec::with_capacity(total_frames as usize);

            for i in 0..total_frames {
                let t0 = Instant::now();
                let feat = dsp.analyze_window(&test_pcm, i * 512);
                if let Some(desired) = session.tick(&feat, dt) {
                    backend.apply_frame(&desired);
                    let _ = backend.render_frame();
                }
                frame_ms.push(t0.elapsed().as_secs_f64() * 1000.0);
            }
            frame_ms.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            let p50 = frame_ms[frame_ms.len() / 2];
            let p95 = frame_ms[(frame_ms.len() * 95) / 100];
            let p99 = frame_ms[(frame_ms.len() * 99) / 100];

            if as_json {
                let out = json!({
                    "backend": "hdr-software-reference",
                    "resolution": format!("{width}x{height}"),
                    "frames": total_frames,
                    "p50Ms": p50,
                    "p95Ms": p95,
                    "p99Ms": p99,
                    "note": "CPU/DSP/runtime binding benchmark only; GPU 1080p60 RTX gate runs separately"
                });
                println!("{}", serde_json::to_string_pretty(&out).unwrap());
            } else {
                println!("Benchmark ({width}x{height}, {total_frames} frames, headless): p50={p50:.3}ms p95={p95:.3}ms p99={p99:.3}ms");
            }
            ExitCode::SUCCESS
        }
    }
}
