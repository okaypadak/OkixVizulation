mod audio;
mod fullscreen;
mod icon;
mod recorder;
mod settings;
mod shaders;
mod themes;
mod ui;

use audio::live::LiveAudioCapture;
use audio::player::{FileAudioPlayer, Playlist};
use audio::{AudioAnalyzer, AudioSourceMode, SharedAudioBuffer};
use fullscreen::FullscreenState;
use icon::build_app_icon;
use macroquad::prelude::*;
use recorder::VideoRecorder;
use settings::AppSettings;
use shaders::{ColorPalette, ShaderEngine};
use themes::registry::ThemeRegistry;
use ui::{draw_hud, hud_bounds, HudState, UiAction, UiFonts};

fn window_conf() -> Conf {
    Conf {
        window_title: "Pulse Music Visualizer".to_owned(),
        window_width: 1280,
        window_height: 760,
        high_dpi: true,
        sample_count: 4,
        window_resizable: true,
        icon: Some(build_app_icon()),
        ..Default::default()
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    let mut cfg = AppSettings::load();
    let fonts = UiFonts::load().await;
    let mut shader_engine = ShaderEngine::new();
    let mut registry = ThemeRegistry::new(&shader_engine, Some(&cfg.theme_id));
    let audio_buffer = SharedAudioBuffer::new();
    let mut analyzer = AudioAnalyzer::new();
    analyzer.set_gain(cfg.gain);

    let mut palette = ColorPalette::from_index(cfg.palette);
    let mut speed = cfg.speed;
    let mut dj_mode = cfg.dj_mode;
    let mut dj_timer = 0.0_f32;
    let mut volume = cfg.volume;
    let mut playlist = Playlist::new();
    let mut recorder = VideoRecorder::new();

    let mut source_mode = AudioSourceMode::LiveSystem;
    let preferred_dev = if cfg.last_device.is_empty() {
        None
    } else {
        Some(cfg.last_device.as_str())
    };
    let mut live_capture: Option<LiveAudioCapture> = Some(LiveAudioCapture::start_by_name(
        audio_buffer.clone(),
        preferred_dev,
    ));
    let mut file_player: Option<FileAudioPlayer> = None;

    // Auto-detect active audio device if the starting device stays completely silent.
    let mut auto_probe_enabled = cfg.last_device.is_empty();
    let mut silence_timer = 0.0_f32;
    let mut probe_attempts = 0_usize;

    let mut hud_enabled = true;
    let mut hud_alpha = 1.0_f32;
    let mut idle_timer = 0.0_f32;
    let mut prev_mouse = mouse_position();

    let mut fs_state = FullscreenState::new();
    let mut visual_time = 0.0_f32;
    let mut real_time = 0.0_f32;
    let mut last_click_time = -1.0_f32;

    // Optional CLI arguments: open files / folder immediately as playlist.
    let args: Vec<std::path::PathBuf> = std::env::args()
        .skip(1)
        .map(std::path::PathBuf::from)
        .collect();
    if !args.is_empty() {
        if let Some(first) = playlist.add_paths(args) {
            if let Ok(player) = FileAudioPlayer::open(&first, audio_buffer.clone(), volume) {
                live_capture = None;
                file_player = Some(player);
                source_mode = AudioSourceMode::FilePlayback;
                auto_probe_enabled = false;
            }
        }
    }

    let mut save_dirty = false;

    loop {
        let dt = get_frame_time().min(0.05);
        real_time += dt;
        visual_time += dt * speed;

        // Track user activity for smooth auto-hiding HUD.
        let cur_mouse = mouse_position();
        let mouse_moved = (cur_mouse.0 - prev_mouse.0).abs() > 1.5
            || (cur_mouse.1 - prev_mouse.1).abs() > 1.5;
        prev_mouse = cur_mouse;
        let any_key = get_last_key_pressed().is_some();
        if mouse_moved || any_key || is_mouse_button_pressed(MouseButton::Left) {
            idle_timer = 0.0;
        } else {
            idle_timer += dt;
        }

        let target_alpha = if !hud_enabled || fs_state.is_fullscreen() {
            0.0
        } else if idle_timer > 4.0 && !recorder.is_recording() {
            0.0
        } else {
            1.0
        };
        let fade_speed = if target_alpha > hud_alpha { 8.0 } else { 2.4 };
        hud_alpha += (target_alpha - hud_alpha) * (dt * fade_speed).clamp(0.0, 1.0);

        // Handle drag-and-drop audio files or folders into the window.
        let dropped = get_dropped_files();
        if !dropped.is_empty() {
            let paths: Vec<std::path::PathBuf> = dropped.into_iter().filter_map(|d| d.path).collect();
            if let Some(first) = playlist.add_paths(paths) {
                match FileAudioPlayer::open(&first, audio_buffer.clone(), volume) {
                    Ok(player) => {
                        live_capture = None;
                        file_player = Some(player);
                        source_mode = AudioSourceMode::FilePlayback;
                        auto_probe_enabled = false;
                    }
                    Err(e) => audio_buffer.set_status(format!("Dosya hatası: {}", e)),
                }
            }
        }

        // Auto-advance playlist when current track finishes.
        if let Some(p) = &file_player {
            if p.state.is_finished() && !p.state.is_paused() {
                if let Some(next_path) = playlist.next_track() {
                    if let Ok(player) =
                        FileAudioPlayer::open(&next_path, audio_buffer.clone(), volume)
                    {
                        file_player = Some(player);
                    }
                }
            }
        }

        // Keyboard shortcuts.
        if is_key_pressed(KeyCode::Right) {
            registry.next();
            dj_timer = 0.0;
            save_dirty = true;
        }
        if is_key_pressed(KeyCode::Left) {
            registry.prev();
            dj_timer = 0.0;
            save_dirty = true;
        }
        if is_key_pressed(KeyCode::H) {
            hud_enabled = !hud_enabled;
            idle_timer = 0.0;
        }
        if is_key_pressed(KeyCode::P) {
            palette = palette.next();
            save_dirty = true;
        }
        if is_key_pressed(KeyCode::A) {
            dj_mode = !dj_mode;
            dj_timer = 0.0;
            save_dirty = true;
        }
        if is_key_pressed(KeyCode::LeftBracket) {
            speed = (speed - 0.15).max(0.35);
            save_dirty = true;
        }
        if is_key_pressed(KeyCode::RightBracket) {
            speed = (speed + 0.15).min(2.2);
            save_dirty = true;
        }
        if is_key_pressed(KeyCode::F) || is_key_pressed(KeyCode::F11) {
            let now_fs = fs_state.toggle();
            hud_enabled = !now_fs;
            idle_timer = 0.0;
        }
        if is_key_pressed(KeyCode::Escape) && fs_state.is_fullscreen() {
            fs_state.set(false);
            hud_enabled = true;
            idle_timer = 0.0;
        }

        let bounds = hud_bounds(file_player.is_some(), screen_height());
        if is_mouse_button_pressed(MouseButton::Left) {
            let (_, my) = cur_mouse;
            let in_center = fs_state.is_fullscreen()
                || hud_alpha < 0.25
                || (my > bounds.top_bottom_y && my < bounds.bottom_top_y);
            if in_center {
                if real_time - last_click_time < 0.32 {
                    let now_fs = fs_state.toggle();
                    hud_enabled = !now_fs;
                    idle_timer = 0.0;
                    last_click_time = -1.0;
                } else {
                    last_click_time = real_time;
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
            let cap = LiveAudioCapture::start_by_name(audio_buffer.clone(), None);
            cfg.last_device = cap.device_name.clone();
            live_capture = Some(cap);
            source_mode = AudioSourceMode::LiveSystem;
            auto_probe_enabled = true;
            silence_timer = 0.0;
            probe_attempts = 0;
            save_dirty = true;
        }
        if is_key_pressed(KeyCode::D) && source_mode == AudioSourceMode::LiveSystem {
            let cur_idx = live_capture.as_ref().map(|c| c.device_index).unwrap_or(0);
            let cap = LiveAudioCapture::start_next(audio_buffer.clone(), cur_idx);
            cfg.last_device = cap.device_name.clone();
            live_capture = Some(cap);
            auto_probe_enabled = false;
            save_dirty = true;
        }
        if is_key_pressed(KeyCode::O) {
            if let Some(paths) = pick_audio_files() {
                if let Some(first) = playlist.add_paths(paths) {
                    match FileAudioPlayer::open(&first, audio_buffer.clone(), volume) {
                        Ok(player) => {
                            live_capture = None;
                            file_player = Some(player);
                            source_mode = AudioSourceMode::FilePlayback;
                            auto_probe_enabled = false;
                        }
                        Err(e) => audio_buffer.set_status(format!("Dosya hatası: {}", e)),
                    }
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
                dj_timer = 0.0;
                save_dirty = true;
            }
        }

        // DJ auto-cycle timer.
        if dj_mode {
            dj_timer += dt;
            if dj_timer >= cfg.dj_interval_secs {
                dj_timer = 0.0;
                let seed = (real_time * 1000.0) as u64;
                registry.select_random(seed);
                save_dirty = true;
            }
        }

        // Update FFT and GPU texture.
        let frame = analyzer.update(&audio_buffer, dt, visual_time).clone();
        shader_engine.update_audio_texture(&frame);

        // Automatic silent device probe on startup (tries each candidate once until audio is detected).
        if auto_probe_enabled && source_mode == AudioSourceMode::LiveSystem {
            if frame.input_level > 0.004 {
                // Found active device with real audio! Remember it.
                auto_probe_enabled = false;
                if let Some(cap) = &live_capture {
                    cfg.last_device = cap.device_name.clone();
                    save_dirty = true;
                }
            } else {
                silence_timer += dt;
                if silence_timer >= 1.25 {
                    silence_timer = 0.0;
                    if let Some(cap) = &live_capture {
                        if probe_attempts + 1 < cap.total_devices {
                            probe_attempts += 1;
                            let next_cap = LiveAudioCapture::start_next(
                                audio_buffer.clone(),
                                cap.device_index,
                            );
                            live_capture = Some(next_cap);
                        } else {
                            auto_probe_enabled = false;
                        }
                    }
                }
            }
        }

        let w = screen_width();
        let h = screen_height();
        registry.render_active(&mut shader_engine, &frame, palette, dt, w, h);

        // Capture frame cleanly before HUD overlay so recorded MP4 is pure visuals!
        recorder.capture_frame(dt);

        let status = audio_buffer.status();
        let pb_ref = file_player.as_ref().map(|p| &p.state);
        let ui_action = draw_hud(&HudState {
            registry: &registry,
            source_mode,
            status_text: &status,
            input_level: frame.input_level,
            playback: pb_ref,
            playlist_count: playlist.items.len(),
            playlist_index: playlist.index,
            shuffle: playlist.shuffle,
            gain: analyzer.gain(),
            volume,
            speed,
            palette,
            dj_mode,
            recording: recorder.is_recording(),
            hud_alpha,
            fullscreen: fs_state.is_fullscreen(),
            fonts: &fonts,
        });

        match ui_action {
            UiAction::None => {}
            UiAction::SelectTheme(idx) => {
                registry.select(idx);
                dj_timer = 0.0;
                save_dirty = true;
            }
            UiAction::SwitchToLive => {
                file_player = None;
                let cap = LiveAudioCapture::start_by_name(audio_buffer.clone(), None);
                cfg.last_device = cap.device_name.clone();
                live_capture = Some(cap);
                source_mode = AudioSourceMode::LiveSystem;
                auto_probe_enabled = true;
                silence_timer = 0.0;
                probe_attempts = 0;
                save_dirty = true;
            }
            UiAction::NextAudioDevice => {
                let cur_idx = live_capture.as_ref().map(|c| c.device_index).unwrap_or(0);
                let cap = LiveAudioCapture::start_next(audio_buffer.clone(), cur_idx);
                cfg.last_device = cap.device_name.clone();
                live_capture = Some(cap);
                source_mode = AudioSourceMode::LiveSystem;
                auto_probe_enabled = false;
                save_dirty = true;
            }
            UiAction::OpenAudioFile => {
                if let Some(paths) = pick_audio_files() {
                    if let Some(first) = playlist.add_paths(paths) {
                        match FileAudioPlayer::open(&first, audio_buffer.clone(), volume) {
                            Ok(player) => {
                                live_capture = None;
                                file_player = Some(player);
                                source_mode = AudioSourceMode::FilePlayback;
                                auto_probe_enabled = false;
                            }
                            Err(e) => audio_buffer.set_status(format!("Dosya hatası: {}", e)),
                        }
                    }
                }
            }
            UiAction::TogglePause => {
                if let Some(p) = &file_player {
                    p.state.toggle_pause();
                }
            }
            UiAction::PrevTrack => {
                if let Some(p) = playlist.prev_track() {
                    if let Ok(player) = FileAudioPlayer::open(&p, audio_buffer.clone(), volume) {
                        file_player = Some(player);
                    }
                }
            }
            UiAction::NextTrack => {
                if let Some(p) = playlist.next_track() {
                    if let Ok(player) = FileAudioPlayer::open(&p, audio_buffer.clone(), volume) {
                        file_player = Some(player);
                    }
                }
            }
            UiAction::ToggleShuffle => playlist.toggle_shuffle(),
            UiAction::SetVolume(v) => {
                volume = v.clamp(0.0, 1.5);
                if let Some(p) = &file_player {
                    p.state.set_volume(volume);
                }
                save_dirty = true;
            }
            UiAction::ToggleFullscreen => {
                let now_fs = fs_state.toggle();
                hud_enabled = !now_fs;
                idle_timer = 0.0;
            }
            UiAction::ToggleRecording => {
                if recorder.is_recording() {
                    if let Some(msg) = recorder.stop() {
                        audio_buffer.set_status(msg);
                    }
                } else {
                    match recorder.start(w as usize, h as usize) {
                        Ok(msg) => audio_buffer.set_status(msg),
                        Err(e) => audio_buffer.set_status(e),
                    }
                }
            }
            UiAction::CyclePalette => {
                palette = palette.next();
                save_dirty = true;
            }
            UiAction::ToggleDjMode => {
                dj_mode = !dj_mode;
                dj_timer = 0.0;
                save_dirty = true;
            }
            UiAction::ChangeSpeed(s) => {
                speed = s.clamp(0.35, 2.2);
                save_dirty = true;
            }
            UiAction::SeekRatio(r) => {
                if let Some(p) = &file_player {
                    p.state.seek_ratio(r);
                }
            }
            UiAction::ChangeGain(g) => {
                analyzer.set_gain(g);
                save_dirty = true;
            }
        }

        if save_dirty {
            cfg.theme_id = registry.active_meta().id.to_string();
            cfg.gain = analyzer.gain();
            cfg.volume = volume;
            cfg.speed = speed;
            cfg.palette = palette as usize;
            cfg.dj_mode = dj_mode;
            cfg.save();
            save_dirty = false;
        }

        let _ = &live_capture;
        next_frame().await;
    }
}

fn pick_audio_files() -> Option<Vec<std::path::PathBuf>> {
    rfd::FileDialog::new()
        .add_filter("Ses Dosyaları", &["mp3", "wav", "flac", "ogg", "m4a", "aac"])
        .pick_files()
}
