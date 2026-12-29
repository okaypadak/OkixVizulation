mod audio;
mod fullscreen;
mod shaders;
mod themes;
mod ui;

use audio::live::LiveAudioCapture;
use audio::player::FileAudioPlayer;
use audio::{AudioAnalyzer, AudioSourceMode, SharedAudioBuffer};
use fullscreen::FullscreenState;
use macroquad::prelude::*;
use shaders::ShaderEngine;
use themes::registry::ThemeRegistry;
use ui::{draw_hud, UiAction, UiFonts};

fn window_conf() -> Conf {
    Conf {
        window_title: "Pulse Music Visualizer (Modular Studio)".to_owned(),
        window_width: 1280,
        window_height: 760,
        high_dpi: true,
        sample_count: 4,
        window_resizable: true,
        ..Default::default()
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    let fonts = UiFonts::load().await;
    let mut shader_engine = ShaderEngine::new();
    let mut registry = ThemeRegistry::new(&shader_engine);
    let audio_buffer = SharedAudioBuffer::new();
    let mut analyzer = AudioAnalyzer::new();

    let mut source_mode = AudioSourceMode::LiveSystem;
    let mut live_capture: Option<LiveAudioCapture> =
        Some(LiveAudioCapture::start(audio_buffer.clone()));
    let mut file_player: Option<FileAudioPlayer> = None;

    let mut hud_visible = true;
    let mut fs_state = FullscreenState::new();
    let mut elapsed = 0.0_f32;
    let mut last_click_time = -1.0_f32;

    if let Some(arg_path) = std::env::args().nth(1) {
        let path = std::path::PathBuf::from(arg_path);
        if path.exists() {
            match FileAudioPlayer::open(&path, audio_buffer.clone()) {
                Ok(player) => {
                    live_capture = None;
                    file_player = Some(player);
                    source_mode = AudioSourceMode::FilePlayback;
                }
                Err(e) => audio_buffer.set_status(format!("Dosya hatasi: {}", e)),
            }
        }
    }

    loop {
        let dt = get_frame_time().min(0.05);
        elapsed += dt;

        // Keyboard shortcuts.
        if is_key_pressed(KeyCode::Right) {
            registry.next();
        }
        if is_key_pressed(KeyCode::Left) {
            registry.prev();
        }
        if is_key_pressed(KeyCode::H) {
            hud_visible = !hud_visible;
        }
        if is_key_pressed(KeyCode::F) || is_key_pressed(KeyCode::F11) {
            let now_fs = fs_state.toggle();
            hud_visible = !now_fs;
        }
        if is_key_pressed(KeyCode::Escape) && fs_state.is_fullscreen() {
            fs_state.set(false);
            hud_visible = true;
        }
        if is_mouse_button_pressed(MouseButton::Left) {
            let (_, my) = mouse_position();
            let in_center =
                fs_state.is_fullscreen() || (my > 96.0 && my < screen_height() - 120.0);
            if in_center {
                if elapsed - last_click_time < 0.32 {
                    let now_fs = fs_state.toggle();
                    hud_visible = !now_fs;
                    last_click_time = -1.0;
                } else {
                    last_click_time = elapsed;
                }
            }
        }
        if is_key_pressed(KeyCode::Space) {
            if let Some(p) = &file_player {
                p.state.toggle_pause();
            }
        }
        if is_key_pressed(KeyCode::L) {
            file_player = None;
            live_capture = Some(LiveAudioCapture::start(audio_buffer.clone()));
            source_mode = AudioSourceMode::LiveSystem;
        }
        if is_key_pressed(KeyCode::D) && source_mode == AudioSourceMode::LiveSystem {
            let cur_idx = live_capture.as_ref().map(|c| c.device_index).unwrap_or(0);
            live_capture = Some(LiveAudioCapture::start_next(audio_buffer.clone(), cur_idx));
        }
        if is_key_pressed(KeyCode::O) {
            if let Some(path) = pick_audio_file() {
                match FileAudioPlayer::open(&path, audio_buffer.clone()) {
                    Ok(player) => {
                        live_capture = None;
                        file_player = Some(player);
                        source_mode = AudioSourceMode::FilePlayback;
                    }
                    Err(e) => audio_buffer.set_status(format!("Dosya hatasi: {}", e)),
                }
            }
        }

        // Number keys 1..=9 and 0 select first 10 themes directly.
        let key_map = [
            KeyCode::Key1,
            KeyCode::Key2,
            KeyCode::Key3,
            KeyCode::Key4,
            KeyCode::Key5,
            KeyCode::Key6,
            KeyCode::Key7,
            KeyCode::Key8,
            KeyCode::Key9,
            KeyCode::Key0,
        ];
        for (i, key) in key_map.into_iter().enumerate() {
            if is_key_pressed(key) {
                registry.select(i);
            }
        }

        // Update FFT and render active theme via the registry.
        let frame = analyzer.update(&audio_buffer, dt, elapsed).clone();
        shader_engine.update_audio_texture(&frame);

        let w = screen_width();
        let h = screen_height();
        registry.render_active(&shader_engine, &frame, w, h);

        // Draw HUD overlay and handle actions.
        let status = audio_buffer.status();
        let pb_ref = file_player.as_ref().map(|p| &p.state);
        let ui_action = draw_hud(
            &registry,
            source_mode,
            &status,
            frame.input_level,
            pb_ref,
            analyzer.gain(),
            hud_visible,
            fs_state.is_fullscreen(),
            &fonts,
        );

        match ui_action {
            UiAction::None => {}
            UiAction::SelectTheme(idx) => registry.select(idx),
            UiAction::SwitchToLive => {
                file_player = None;
                live_capture = Some(LiveAudioCapture::start(audio_buffer.clone()));
                source_mode = AudioSourceMode::LiveSystem;
            }
            UiAction::NextAudioDevice => {
                let cur_idx = live_capture.as_ref().map(|c| c.device_index).unwrap_or(0);
                live_capture = Some(LiveAudioCapture::start_next(audio_buffer.clone(), cur_idx));
                source_mode = AudioSourceMode::LiveSystem;
            }
            UiAction::OpenAudioFile => {
                if let Some(path) = pick_audio_file() {
                    match FileAudioPlayer::open(&path, audio_buffer.clone()) {
                        Ok(player) => {
                            live_capture = None;
                            file_player = Some(player);
                            source_mode = AudioSourceMode::FilePlayback;
                        }
                        Err(e) => audio_buffer.set_status(format!("Dosya hatasi: {}", e)),
                    }
                }
            }
            UiAction::TogglePause => {
                if let Some(p) = &file_player {
                    p.state.toggle_pause();
                }
            }
            UiAction::ToggleFullscreen => {
                let now_fs = fs_state.toggle();
                hud_visible = !now_fs;
            }
            UiAction::SeekRatio(r) => {
                if let Some(p) = &file_player {
                    p.state.seek_ratio(r);
                }
            }
            UiAction::ChangeGain(g) => analyzer.set_gain(g),
        }

        let _ = &live_capture;
        next_frame().await;
    }
}

fn pick_audio_file() -> Option<std::path::PathBuf> {
    rfd::FileDialog::new()
        .add_filter("Ses Dosyalari", &["mp3", "wav", "flac", "ogg", "m4a", "aac"])
        .pick_file()
}
