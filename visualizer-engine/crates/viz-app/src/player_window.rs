//! Interactive live GPU window player with real-time audio playback/capture and minimal HUD.

use macroquad::prelude::*;
use std::path::PathBuf;
use viz_audio::{
    decode_audio_file, sample_features_at, DspAnalyzer, FeatureFrame, LiveCapture, LivePlayer,
    FFT_SIZE,
};
use viz_render::{HeadlessBackend, RenderConfig, RendererBackend};
use viz_runtime::RuntimeSession;

pub struct LiveWindowArgs {
    pub package: PathBuf,
    pub audio: Option<PathBuf>,
    pub capture_device: Option<String>,
    pub width: u32,
    pub height: u32,
}

pub fn run_live_window(args: LiveWindowArgs) -> Result<(), String> {
    let mut session = RuntimeSession::new();
    session.load_package(&args.package).map_err(|r| {
        r.errors
            .first()
            .map(|e| format!("{} ({}): {}", e.code, e.path, e.message))
            .unwrap_or_else(|| "VIZ_SCHEMA_INVALID".to_string())
    })?;

    let mut live_player: Option<LivePlayer> = None;
    let mut features: Vec<FeatureFrame> = Vec::new();
    let mut live_capture: Option<LiveCapture> = None;

    if let Some(audio_path) = &args.audio {
        let decoded = decode_audio_file(audio_path)?;
        features = decoded.extract_features();
        live_player = Some(LivePlayer::start_playback(decoded.mono_samples, decoded.sample_rate)?);
    } else if let Some(dev) = &args.capture_device {
        let filter = if dev == "default" { None } else { Some(dev.as_str()) };
        live_capture = Some(LiveCapture::start(filter)?);
    }

    let pkg_title = session
        .active_package
        .as_ref()
        .map(|p| format!("{} v{}", p.manifest.title, p.manifest.revision))
        .unwrap_or_else(|| "Visualizer Engine".to_string());

    let conf = Conf {
        window_title: format!("Visualizer Engine — {pkg_title}"),
        window_width: args.width as i32,
        window_height: args.height as i32,
        window_resizable: true,
        ..Default::default()
    };

    macroquad::Window::from_config(conf, async move {
        let render_w = 640u32;
        let render_h = ((640.0 * args.height as f32 / args.width.max(1) as f32).round() as u32)
            .max(180)
            & !1;
        let mut backend = HeadlessBackend::default();
        backend.resize(RenderConfig {
            width: render_w,
            height: render_h,
        });
        if let Some(pkg) = session.active_package.as_ref() {
            let _ = backend.load_scene(pkg);
        }
        session.play();

        let mut rgba = vec![0u8; (render_w * render_h * 4) as usize];
        let tex = Texture2D::from_rgba8(render_w as u16, render_h as u16, &rgba);
        tex.set_filter(FilterMode::Linear);

        let mut paused = false;
        let mut sensitivity = session
            .active_package
            .as_ref()
            .map(|p| p.manifest.controls.sensitivity)
            .unwrap_or(1.0);
        let mut fullscreen = false;
        let mut dsp = live_capture
            .as_ref()
            .map(|c| DspAnalyzer::new(c.sample_rate));
        let mut cap_pcm = vec![0.0_f32; FFT_SIZE];
        let mut total_t = 0.0_f64;

        loop {
            if is_key_pressed(KeyCode::Escape) {
                break;
            }
            if is_key_pressed(KeyCode::Space) {
                paused = !paused;
                if paused {
                    session.pause();
                } else {
                    session.play();
                }
                if let Some(lp) = &live_player {
                    lp.set_paused(paused);
                }
            }
            if is_key_pressed(KeyCode::F11) {
                fullscreen = !fullscreen;
                set_fullscreen(fullscreen);
            }
            if is_key_pressed(KeyCode::Up) {
                sensitivity = (sensitivity + 0.1).min(4.0);
                if let Some(ev) = &mut session.evaluator {
                    ev.set_sensitivity(sensitivity);
                }
            }
            if is_key_pressed(KeyCode::Down) {
                sensitivity = (sensitivity - 0.1).max(0.0);
                if let Some(ev) = &mut session.evaluator {
                    ev.set_sensitivity(sensitivity);
                }
            }
            if let Some(lp) = &live_player {
                if is_key_pressed(KeyCode::Right) {
                    let t = (lp.time_seconds() + 5.0).min(lp.duration_seconds());
                    lp.seek(t);
                    session.seek(t);
                }
                if is_key_pressed(KeyCode::Left) {
                    let t = (lp.time_seconds() - 5.0).max(0.0);
                    lp.seek(t);
                    session.seek(t);
                }
            }

            let dt = get_frame_time().min(0.05);
            if !paused {
                total_t += dt as f64;
            }

            let feat = if let Some(lp) = &live_player {
                sample_features_at(&features, lp.time_seconds())
            } else if let (Some(cap), Some(analyzer)) = (&live_capture, &mut dsp) {
                let idx = cap.copy_recent(&mut cap_pcm);
                analyzer.analyze_window(&cap_pcm, idx)
            } else {
                FeatureFrame {
                    time_seconds: total_t,
                    ..Default::default()
                }
            };

            if let Some(desired) = session.tick(&feat, if paused { 0.0 } else { dt }) {
                backend.apply_frame(&desired);
                if backend.render_rgba(&mut rgba).is_ok() {
                    tex.update_from_bytes(render_w, render_h, &rgba);
                }
            }

            clear_background(BLACK);
            let sw = screen_width();
            let sh = screen_height();
            draw_texture_ex(
                &tex,
                0.0,
                0.0,
                WHITE,
                DrawTextureParams {
                    dest_size: Some(vec2(sw, sh)),
                    ..Default::default()
                },
            );

            // Minimal HUD overlay
            draw_rectangle(12.0, 12.0, 440.0, 56.0, Color::new(0.0, 0.0, 0.0, 0.55));
            draw_text(&pkg_title, 22.0, 34.0, 20.0, WHITE);
            let mode_str = if live_player.is_some() {
                "Audio"
            } else if live_capture.is_some() {
                "Live Capture"
            } else {
                "Silent Preview"
            };
            draw_text(
                &format!("{} | {} FPS | Sens: {:.1} | Space:Pause F11:Full", mode_str, get_fps(), sensitivity),
                22.0,
                56.0,
                15.0,
                Color::new(0.75, 0.88, 1.0, 1.0),
            );
            next_frame().await;
        }
    });

    Ok(())
}
