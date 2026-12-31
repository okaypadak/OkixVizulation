#[cfg(windows)]
mod player_controls;
mod player_window;
mod video;

use clap::{Parser, Subcommand};
use serde_json::json;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;
use viz_audio::{decode_audio_file, gen_sine, list_capture_devices, sample_features_at, DspAnalyzer, FeatureFrame, ANALYSIS_SAMPLE_RATE, FFT_SIZE};
use viz_capture::probe_encoders;
use viz_contract::{SUPPORTED_CAPABILITIES, SUPPORTED_FORMAT_MAJOR_MINOR};
use viz_package::{load_and_validate_package, LoadOutcome};
use viz_render::{HeadlessBackend, RenderConfig, RendererBackend};
use viz_runtime::RuntimeSession;

#[derive(Parser)]
#[command(name = "visualizer-engine", version, about = "OkixVizulation — VPF v1.0 standalone visualizer engine")]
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
        package: Option<PathBuf>,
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
    /// Measure CPU rasterization and audio analysis at the requested resolution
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

fn find_default_package() -> Option<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(cwd) = std::env::current_dir() {
        dirs.push(cwd.join("dist"));
        dirs.push(cwd);
    }
    if let Ok(exe) = std::env::current_exe() {
        for anc in exe.ancestors().skip(1).take(5) {
            dirs.push(anc.join("dist"));
        }
    }
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        let mut found: Vec<PathBuf> = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                path.extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("viz"))
            })
            .collect();
        found.sort();
        if let Some(first) = found.into_iter().next() {
            return Some(first);
        }
    }
    None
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
            if [width, height].iter().any(|n| !(64..=4096).contains(n))
                || duration.is_some_and(|t| !t.is_finite() || t <= 0.0)
            {
                eprintln!("Play requires dimensions in 64-4096 and a positive duration.");
                return ExitCode::from(2);
            }
            let package = match package {
                Some(path) => path,
                None => {
                    let discovered = find_default_package();
                    if let Some(found) = discovered {
                        found
                    } else {
                        #[cfg(windows)]
                        if !headless {
                            return match player_window::pick_package() {
                                Some(package) => match player_window::run_live_window(player_window::LiveWindowArgs { package, audio, capture_device, width, height, duration }) {
                                    Ok(()) => ExitCode::SUCCESS,
                                    Err(error) => { eprintln!("{error}"); ExitCode::from(5) }
                                },
                                None => ExitCode::SUCCESS,
                            };
                        }
                        eprintln!("Specify a .viz package.");
                        return ExitCode::from(2);
                    }
                }
            };
            if !headless {
                return match player_window::run_live_window(player_window::LiveWindowArgs {
                    package,
                    audio,
                    capture_device,
                    width,
                    height,
                    duration,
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
            let mut last_progress = None;
            match video::render(video::VideoJob {
                package, audio, output, fps, size: RenderConfig { width, height },
                duration, overwrite, encoder,
            }, |done, total| {
                if last_progress != Some(done) && (done == total || done % u64::from(fps.max(1)) == 0) {
                    eprintln!("Rendering {done}/{total}");
                    last_progress = Some(done);
                }
                true
            }) {
                Ok(result) => { println!("{result}"); ExitCode::SUCCESS }
                Err((code, error)) => { eprintln!("{error}"); ExitCode::from(code) }
            }
        }
        Commands::Benchmark {
            package,
            duration,
            width,
            height,
            json: as_json,
        } => {
            if !(64..=4096).contains(&width) || !(64..=4096).contains(&height)
                || !(1..=3600).contains(&duration)
            {
                eprintln!("Benchmark requires dimensions 64-4096 and duration 1-3600.");
                return ExitCode::from(2);
            }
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
            let mut frame_ms = Vec::with_capacity(total_frames as usize);
            let mut rgba = vec![0; width as usize * height as usize * 4];
            let warmup = 60;

            for i in 0..warmup + total_frames {
                let t0 = Instant::now();
                let feat = dsp.analyze_window(&test_pcm, i * 512);
                if let Some(desired) = session.tick(&feat, dt) {
                    backend.apply_frame(&desired);
                    if let Err(error) = backend.render_rgba(&mut rgba) {
                        eprintln!("{error}");
                        return ExitCode::from(5);
                    }
                }
                if i >= warmup {
                    frame_ms.push(t0.elapsed().as_secs_f64() * 1000.0);
                }
            }
            let late = frame_ms.iter().filter(|&&ms| ms > 1000.0 / 60.0).count();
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
                    "framesOverBudget": late,
                    "budgetMs": 1000.0 / 60.0,
                    "note": "Offscreen CPU rasterization and DSP, excluding window presentation"
                });
                println!("{}", serde_json::to_string_pretty(&out).unwrap());
            } else {
                println!("Benchmark ({width}x{height}, {total_frames} frames, headless): p50={p50:.3}ms p95={p95:.3}ms p99={p99:.3}ms");
            }
            ExitCode::SUCCESS
        }
    }
}
