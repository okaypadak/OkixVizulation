//! Interactive live GPU window player with real-time audio playback/capture and minimal HUD.

use crate::player_controls::{scene_paths, Action, Controls, View};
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
    pub duration: Option<f64>,
}

fn load_scene(
    path: &std::path::Path,
    backend: &mut HeadlessBackend,
) -> Result<RuntimeSession, String> {
    let mut session = RuntimeSession::new();
    session.load_package(path).map_err(|report| {
        report.errors.first().map_or_else(
            || "Invalid VIZ package".to_string(),
            |error| format!("{}: {}", error.path, error.message),
        )
    })?;
    backend.load_scene(session.active_package.as_ref().unwrap())?;
    session.play();
    Ok(session)
}

fn open_audio(path: &std::path::Path) -> Result<(LivePlayer, Vec<FeatureFrame>), String> {
    let decoded = decode_audio_file(path)?;
    let features = decoded.extract_features();
    let player = LivePlayer::start_playback(decoded.mono_samples, decoded.sample_rate)?;
    Ok((player, features))
}

fn capture(device: &str) -> Result<LiveCapture, String> {
    LiveCapture::start((device != "default").then_some(device))
}

#[cfg(windows)]
pub fn pick_package() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter("OkixVizulation package", &["viz"])
        .pick_file()
}

#[cfg(windows)]
struct Export {
    cancelled: std::sync::Arc<std::sync::atomic::AtomicBool>,
    progress: std::sync::Arc<std::sync::atomic::AtomicU32>,
    worker: std::thread::JoinHandle<Result<serde_json::Value, (u8, String)>>,
}

#[cfg(windows)]
impl Export {
    fn start(job: crate::video::VideoJob) -> Self {
        use std::sync::{
            atomic::{AtomicBool, AtomicU32, Ordering},
            Arc,
        };
        let cancelled = Arc::new(AtomicBool::new(false));
        let progress = Arc::new(AtomicU32::new(0));
        let stop = cancelled.clone();
        let percent = progress.clone();
        let worker = std::thread::spawn(move || {
            crate::video::render(job, |done, total| {
                percent.store((done * 100 / total) as u32, Ordering::Relaxed);
                !stop.load(Ordering::Relaxed)
            })
        });
        Self {
            cancelled,
            progress,
            worker,
        }
    }

    fn cancel(&self) {
        self.cancelled
            .store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

#[cfg(windows)]
struct FullscreenState {
    hwnd: *mut std::ffi::c_void,
    prev_style: isize,
    prev_rect: [i32; 4],
}

#[cfg(windows)]
mod win_fullscreen {
    use super::FullscreenState;
    use std::ffi::c_void;

    const GWL_STYLE: i32 = -16;
    const WS_POPUP: isize = 0x8000_0000_u32 as isize;
    const WS_VISIBLE: isize = 0x1000_0000;
    const MONITOR_DEFAULTTONEAREST: u32 = 2;
    const SWP_FRAMECHANGED: u32 = 0x0020;
    const SWP_SHOWWINDOW: u32 = 0x0040;
    const SWP_NOOWNERZORDER: u32 = 0x0200;

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    struct MonitorInfo {
        cb_size: u32,
        rc_monitor: Rect,
        rc_work: Rect,
        dw_flags: u32,
    }

    #[link(name = "opengl32")]
    extern "system" {
        fn wglGetCurrentDC() -> *mut c_void;
    }

    #[link(name = "user32")]
    extern "system" {
        fn WindowFromDC(hdc: *mut c_void) -> *mut c_void;
        fn GetWindowLongPtrW(hwnd: *mut c_void, index: i32) -> isize;
        fn SetWindowLongPtrW(hwnd: *mut c_void, index: i32, new_long: isize) -> isize;
        fn GetWindowRect(hwnd: *mut c_void, rect: *mut Rect) -> i32;
        fn MonitorFromWindow(hwnd: *mut c_void, flags: u32) -> *mut c_void;
        fn GetMonitorInfoW(hmonitor: *mut c_void, info: *mut MonitorInfo) -> i32;
        fn SetWindowPos(
            hwnd: *mut c_void,
            insert_after: *mut c_void,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            flags: u32,
        ) -> i32;
    }

    pub fn enter() -> Option<FullscreenState> {
        unsafe {
            let hdc = wglGetCurrentDC();
            if hdc.is_null() {
                return None;
            }
            let hwnd = WindowFromDC(hdc);
            if hwnd.is_null() {
                return None;
            }
            let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            if monitor.is_null() {
                return None;
            }
            let mut info = MonitorInfo {
                cb_size: std::mem::size_of::<MonitorInfo>() as u32,
                rc_monitor: Rect::default(),
                rc_work: Rect::default(),
                dw_flags: 0,
            };
            if GetMonitorInfoW(monitor, &mut info) == 0 {
                return None;
            }
            let mut prev = Rect::default();
            if GetWindowRect(hwnd, &mut prev) == 0 {
                return None;
            }
            let prev_style = GetWindowLongPtrW(hwnd, GWL_STYLE);
            let r = info.rc_monitor;
            SetWindowLongPtrW(hwnd, GWL_STYLE, WS_POPUP | WS_VISIBLE);
            SetWindowPos(
                hwnd,
                std::ptr::null_mut(),
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_FRAMECHANGED | SWP_SHOWWINDOW | SWP_NOOWNERZORDER,
            );
            Some(FullscreenState {
                hwnd,
                prev_style,
                prev_rect: [prev.left, prev.top, prev.right - prev.left, prev.bottom - prev.top],
            })
        }
    }

    pub fn exit(state: FullscreenState) {
        unsafe {
            SetWindowLongPtrW(state.hwnd, GWL_STYLE, state.prev_style);
            SetWindowPos(
                state.hwnd,
                std::ptr::null_mut(),
                state.prev_rect[0],
                state.prev_rect[1],
                state.prev_rect[2],
                state.prev_rect[3],
                SWP_FRAMECHANGED | SWP_SHOWWINDOW | SWP_NOOWNERZORDER,
            );
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum KickMode {
    Window,
    Object,
    Off,
}

impl KickMode {
    fn from_session(session: &RuntimeSession) -> Self {
        let Some(pkg) = session.active_package.as_ref() else {
            return Self::Off;
        };
        let cam_id = pkg.manifest.render.camera;
        let has_cam_kick = pkg.manifest.bindings.iter().any(|b| {
            b.input == viz_contract::AudioInput::Kick
                && matches!(&b.target, viz_contract::BindingTarget::Node { node, .. } if *node == cam_id)
        });
        if has_cam_kick {
            return Self::Window;
        }
        let has_any_kick = pkg
            .manifest
            .bindings
            .iter()
            .any(|b| b.input == viz_contract::AudioInput::Kick);
        if has_any_kick {
            Self::Object
        } else {
            Self::Off
        }
    }

    fn next(self) -> Self {
        match self {
            Self::Window => Self::Object,
            Self::Object => Self::Off,
            Self::Off => Self::Window,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Window => "Kick: Pencere",
            Self::Object => "Kick: Nesne",
            Self::Off => "Kick: Kapalı",
        }
    }
}

fn title(session: &RuntimeSession) -> String {
    let manifest = &session.active_package.as_ref().unwrap().manifest;
    format!("{} v{}", manifest.title, manifest.revision)
}

#[cfg(target_os = "linux")]
struct LinuxRenderThread {
    tx: std::sync::mpsc::Sender<RenderCmd>,
    rx: std::sync::mpsc::Receiver<RenderReply>,
}

#[cfg(target_os = "linux")]
enum RenderCmd {
    LoadScene(PathBuf),
    Resize(RenderConfig),
    Render {
        window_kick: bool,
        pulse: [f32; 4],
        desired: viz_runtime::DesiredState,
    },
    Shutdown,
}

#[cfg(target_os = "linux")]
enum RenderReply {
    Loaded(Result<(String, f32, KickMode, RuntimeSession), String>),
    Frame(Result<Vec<u8>, String>),
}

#[cfg(target_os = "linux")]
impl LinuxRenderThread {
    fn start(initial_package: PathBuf) -> Result<(Self, RuntimeSession), String> {
        let (tx, rx_worker) = std::sync::mpsc::channel::<RenderCmd>();
        let (tx_worker, rx) = std::sync::mpsc::channel::<RenderReply>();
        std::thread::Builder::new()
            .name("viz-linux-egl-render".into())
            .spawn(move || {
                let mut backend = HeadlessBackend::default();
                let mut rgba = Vec::new();
                while let Ok(cmd) = rx_worker.recv() {
                    match cmd {
                        RenderCmd::LoadScene(path) => {
                            let mut next_backend = HeadlessBackend::default();
                            let reply = match load_scene(&path, &mut next_backend) {
                                Ok(next) => {
                                    let t = title(&next);
                                    let sens = next
                                        .active_package
                                        .as_ref()
                                        .unwrap()
                                        .manifest
                                        .controls
                                        .sensitivity;
                                    let km = KickMode::from_session(&next);
                                    backend = next_backend;
                                    Ok((t, sens, km, next))
                                }
                                Err(err) => Err(err),
                            };
                            if tx_worker.send(RenderReply::Loaded(reply)).is_err() {
                                break;
                            }
                        }
                        RenderCmd::Resize(cfg) => {
                            backend.resize(cfg);
                            rgba.resize(cfg.width as usize * cfg.height as usize * 4, 0);
                        }
                        RenderCmd::Render {
                            window_kick,
                            pulse,
                            desired,
                        } => {
                            backend.set_window_kick_enabled(window_kick);
                            backend.set_audio_pulse(pulse);
                            backend.apply_frame(&desired);
                            let reply = backend.render_rgba(&mut rgba).map(|()| rgba.clone());
                            if tx_worker.send(RenderReply::Frame(reply)).is_err() {
                                break;
                            }
                        }
                        RenderCmd::Shutdown => break,
                    }
                }
            })
            .map_err(|e| format!("Failed to spawn render thread: {e}"))?;

        let this = Self { tx, rx };
        let (_, _, _, session) = this.load_scene(initial_package)?;
        Ok((this, session))
    }

    fn load_scene(&self, path: PathBuf) -> Result<(String, f32, KickMode, RuntimeSession), String> {
        self.tx
            .send(RenderCmd::LoadScene(path))
            .map_err(|_| "Render thread stopped".to_string())?;
        match self.rx.recv() {
            Ok(RenderReply::Loaded(res)) => res,
            _ => Err("Render thread stopped".to_string()),
        }
    }

    fn resize(&self, cfg: RenderConfig) {
        let _ = self.tx.send(RenderCmd::Resize(cfg));
    }

    fn render_rgba(
        &self,
        window_kick: bool,
        pulse: [f32; 4],
        desired: viz_runtime::DesiredState,
    ) -> Result<Vec<u8>, String> {
        self.tx
            .send(RenderCmd::Render {
                window_kick,
                pulse,
                desired,
            })
            .map_err(|_| "Render thread stopped".to_string())?;
        match self.rx.recv() {
            Ok(RenderReply::Frame(res)) => res,
            _ => Err("Render thread stopped".to_string()),
        }
    }
}

#[cfg(target_os = "linux")]
impl Drop for LinuxRenderThread {
    fn drop(&mut self) {
        let _ = self.tx.send(RenderCmd::Shutdown);
    }
}

pub fn run_live_window(args: LiveWindowArgs) -> Result<(), String> {
    if [args.width, args.height]
        .iter()
        .any(|n| !(64..=4096).contains(n))
    {
        return Err("Window dimensions must be in 64-4096.".into());
    }
    #[cfg(not(target_os = "linux"))]
    let (mut backend, mut session) = {
        let mut backend = HeadlessBackend::default();
        let session = load_scene(&args.package, &mut backend)?;
        (backend, session)
    };
    #[cfg(target_os = "linux")]
    let (backend, mut session) = LinuxRenderThread::start(args.package.clone())?;
    let (mut live_player, mut features) = if let Some(path) = &args.audio {
        let (player, features) = open_audio(path)?;
        (Some(player), features)
    } else {
        (None, Vec::new())
    };
    let mut live_capture = match args.capture_device.as_deref() {
        Some(device) => Some(capture(device)?),
        None => {
            #[cfg(any(windows, target_os = "linux"))]
            if args.audio.is_none() {
                capture("loopback").ok()
            } else {
                None
            }
            #[cfg(not(any(windows, target_os = "linux")))]
            {
                None
            }
        }
    };
    let pkg_title = title(&session);

    let conf = Conf {
        window_title: format!("OkixVizulation — {pkg_title}"),
        window_width: args.width as i32,
        window_height: args.height as i32,
        window_resizable: true,
        ..Default::default()
    };

    macroquad::Window::from_config(conf, async move {
        prevent_quit();
        let opened = std::time::Instant::now();
        let levels = [480, 640, 960, 1280, 1920];
        let mut quality: usize = 3;
        let preview_modes = [None, Some(360), Some(720), Some(1080)];
        let mut preview_mode = 0;
        let mut render_size = (0, 0);
        let mut rgba = Vec::new();
        let mut texture = None;
        let mut fast_frames = 0;
        let mut slow_frames = 0;
        let mut status = String::new();
        let mut pkg_title = pkg_title;
        let mut package_path = args.package.canonicalize().unwrap_or(args.package);
        let scene_choices = scene_paths(&package_path);
        let mut controls = Controls::new().await;
        let mut pending = Action::None;
        let mut audio_path = args.audio;
        #[cfg(windows)]
        let mut export: Option<Export> = None;

        let mut paused = false;
        let mut sensitivity = session
            .active_package
            .as_ref()
            .map(|p| p.manifest.controls.sensitivity)
            .unwrap_or(1.0);
        let mut fullscreen = false;
        #[cfg(windows)]
        let mut fs_state: Option<FullscreenState> = None;
        let mut dsp = live_capture
            .as_ref()
            .map(|c| DspAnalyzer::new(c.sample_rate));
        let mut cap_pcm = vec![0.0_f32; FFT_SIZE];
        let mut total_t = 0.0_f64;
        let mut last_audio_time = None;
        let mut pulse_env = [0.0_f32; 4];
        let mut kick_hold = 0.0_f32;
        let mut kick_mode = KickMode::from_session(&session);

        loop {
            if is_key_pressed(KeyCode::Escape) {
                if fullscreen {
                    fullscreen = false;
                    #[cfg(windows)]
                    if let Some(state) = fs_state.take() {
                        win_fullscreen::exit(state);
                    }
                    #[cfg(not(windows))]
                    set_fullscreen(false);
                } else {
                    break;
                }
            }
            if is_quit_requested()
                || args
                    .duration
                    .is_some_and(|seconds| opened.elapsed().as_secs_f64() >= seconds)
            {
                break;
            }
            let action = std::mem::take(&mut pending);
            #[cfg(windows)]
            {
                if export.as_ref().is_some_and(|job| job.worker.is_finished()) {
                    status = match export.take().unwrap().worker.join() {
                        Ok(Ok(result)) => {
                            format!("Saved {}", result["output"].as_str().unwrap_or("MP4"))
                        }
                        Ok(Err((_, error))) => error,
                        Err(_) => "Export failed".into(),
                    };
                }
                let requested_scene = match &action {
                    Action::Scene(path) if path != &package_path => Some(path.clone()),
                    Action::OpenScene => pick_package(),
                    _ if is_key_pressed(KeyCode::F2) => pick_package(),
                    _ => None,
                };
                if let Some(path) = requested_scene {
                    let mut next_backend = HeadlessBackend::default();
                    match load_scene(&path, &mut next_backend) {
                        Ok(mut next) => {
                            if paused {
                                next.pause();
                            }
                            pkg_title = title(&next);
                            sensitivity = next
                                .active_package
                                .as_ref()
                                .unwrap()
                                .manifest
                                .controls
                                .sensitivity;
                            session = next;
                            if render_size.0 != 0 {
                                next_backend.resize(RenderConfig {
                                    width: render_size.0,
                                    height: render_size.1,
                                });
                            }
                            backend = next_backend;
                            kick_mode = KickMode::from_session(&session);
                            kick_hold = 0.0;
                            package_path = path.canonicalize().unwrap_or(path);
                            scene_choices = scene_paths(&package_path);
                            status.clear();
                        }
                        Err(error) => status = error,
                    }
                }
                if is_key_pressed(KeyCode::F3) || matches!(action, Action::OpenAudio) {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("Audio", &["wav", "mp3", "flac", "ogg", "aac", "m4a"])
                        .pick_file()
                    {
                        match open_audio(&path) {
                            Ok((player, new_features)) => {
                                player.set_paused(paused);
                                live_player = Some(player);
                                features = new_features;
                                live_capture = None;
                                dsp = None;
                                audio_path = Some(path);
                                session.seek(0.0);
                                last_audio_time = Some(0.0);
                                status.clear();
                            }
                            Err(error) => status = error,
                        }
                    }
                }
                let device = if let Action::Capture(device) = &action {
                    Some(device.as_str())
                } else if is_key_pressed(KeyCode::F4) {
                    Some("loopback")
                } else if is_key_pressed(KeyCode::F5) {
                    Some("default")
                } else {
                    None
                };
                if let Some(device) = device {
                    match capture(device) {
                        Ok(stream) => {
                            status = format!("Capturing {}", stream.device_name);
                            dsp = Some(DspAnalyzer::new(stream.sample_rate));
                            live_capture = Some(stream);
                            live_player = None;
                            audio_path = None;
                            session.seek(0.0);
                        }
                        Err(error) => status = error,
                    }
                }
                if (is_key_pressed(KeyCode::F6) || matches!(action, Action::Export))
                    && export.is_none()
                {
                    if let Some(audio) = &audio_path {
                        if let Some(output) = rfd::FileDialog::new()
                            .add_filter("MP4 video", &["mp4"])
                            .set_file_name("okixvizulation.mp4")
                            .save_file()
                        {
                            let output = output.with_extension("mp4");
                            export = Some(Export::start(crate::video::VideoJob {
                                package: package_path.clone(),
                                audio: audio.clone(),
                                output,
                                fps: 60,
                                size: RenderConfig {
                                    width: 1920,
                                    height: 1080,
                                },
                                duration: None,
                                overwrite: false,
                                encoder: "auto".into(),
                            }));
                            status.clear();
                        }
                    } else {
                        status = "MP4 aktarmak için önce bir ses dosyası aç.".into();
                    }
                }
                if let Some(job) = &export {
                    if is_key_pressed(KeyCode::F7) || matches!(action, Action::CancelExport) {
                        job.cancel();
                    }
                    status = format!(
                        "Export {}% | F7 Cancel",
                        job.progress.load(std::sync::atomic::Ordering::Relaxed)
                    );
                }
            }
            if live_capture.as_ref().is_some_and(LiveCapture::failed) {
                live_capture = None;
                dsp = None;
                status = "Capture device disconnected. Select it again.".into();
            }
            if live_player.as_ref().is_some_and(LivePlayer::failed) {
                live_player = None;
                status = "Audio output disconnected. Open the audio file again.".into();
            }
            let (toggle_pause, toggle_fullscreen, toggle_quality, sensitivity_change) = (
                is_key_pressed(KeyCode::Space),
                is_key_pressed(KeyCode::F11),
                is_key_pressed(KeyCode::F8),
                if is_key_pressed(KeyCode::Up) {
                    0.1
                } else if is_key_pressed(KeyCode::Down) {
                    -0.1
                } else {
                    0.0
                },
            );
            let (toggle_pause, toggle_fullscreen, toggle_quality, sensitivity_change) = (
                toggle_pause || matches!(action, Action::Pause),
                toggle_fullscreen || matches!(action, Action::Fullscreen),
                toggle_quality || matches!(action, Action::Quality),
                if let Action::Sensitivity(delta) = action {
                    delta
                } else {
                    sensitivity_change
                },
            );
            #[cfg(not(windows))]
            {
                let requested_capture = match &action {
                    Action::Capture(device) => Some(device.clone()),
                    _ if is_key_pressed(KeyCode::F4) => Some("loopback".to_string()),
                    _ if is_key_pressed(KeyCode::F5) => Some("default".to_string()),
                    _ => None,
                };
                if let Some(dev) = requested_capture {
                    match capture(&dev) {
                        Ok(stream) => {
                            status = format!("Canlı yakalama: {}", stream.device_name);
                            dsp = Some(DspAnalyzer::new(stream.sample_rate));
                            live_capture = Some(stream);
                            live_player = None;
                            audio_path = None;
                            features.clear();
                            last_audio_time = None;
                        }
                        Err(err) => status = err,
                    }
                }
                if is_key_pressed(KeyCode::K) || matches!(action, Action::KickMode) {
                    kick_mode = kick_mode.next();
                    status = kick_mode.label().to_string();
                }
                let clicked_scene = match &action {
                    Action::Scene(path) if path != &package_path => Some(path.clone()),
                    _ => None,
                };
                let scene_delta: isize =
                    if is_key_pressed(KeyCode::Tab) || is_key_pressed(KeyCode::RightBracket) {
                        1
                    } else if is_key_pressed(KeyCode::LeftBracket) {
                        -1
                    } else {
                        0
                    };
                let next_path = clicked_scene.or_else(|| {
                    if scene_delta != 0 && scene_choices.len() > 1 {
                        let cur = scene_choices
                            .iter()
                            .position(|p| p == &package_path)
                            .unwrap_or(0);
                        let len = scene_choices.len() as isize;
                        let next_idx = ((cur as isize + scene_delta).rem_euclid(len)) as usize;
                        Some(scene_choices[next_idx].clone())
                    } else {
                        None
                    }
                });
                if let Some(next_path) = next_path {
                    #[cfg(target_os = "linux")]
                    match backend.load_scene(next_path.clone()) {
                        Ok((next_title, next_sens, next_km, mut next)) => {
                            if paused {
                                next.pause();
                            }
                            pkg_title = next_title;
                            sensitivity = next_sens;
                            kick_mode = next_km;
                            session = next;
                            if render_size.0 != 0 {
                                backend.resize(RenderConfig {
                                    width: render_size.0,
                                    height: render_size.1,
                                });
                            }
                            package_path = next_path;
                            status = format!("Sahne: {pkg_title}");
                        }
                        Err(err) => status = format!("Sahne açılamadı: {err}"),
                    }
                    #[cfg(not(target_os = "linux"))]
                    {
                        let mut next_backend = HeadlessBackend::default();
                        match load_scene(&next_path, &mut next_backend) {
                            Ok(mut next) => {
                                if paused {
                                    next.pause();
                                }
                                pkg_title = title(&next);
                                sensitivity = next
                                    .active_package
                                    .as_ref()
                                    .unwrap()
                                    .manifest
                                    .controls
                                    .sensitivity;
                                kick_mode = KickMode::from_session(&next);
                                session = next;
                                if render_size.0 != 0 {
                                    next_backend.resize(RenderConfig {
                                        width: render_size.0,
                                        height: render_size.1,
                                    });
                                }
                                backend = next_backend;
                                package_path = next_path;
                                status = format!("Sahne: {pkg_title}");
                            }
                            Err(err) => status = format!("Sahne açılamadı: {err}"),
                        }
                    }
                }
            }
            if toggle_pause {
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
            if toggle_fullscreen {
                fullscreen = !fullscreen;
                #[cfg(windows)]
                {
                    if fullscreen {
                        fs_state = win_fullscreen::enter();
                    } else if let Some(state) = fs_state.take() {
                        win_fullscreen::exit(state);
                    }
                }
                #[cfg(not(windows))]
                set_fullscreen(fullscreen);
            }
            if toggle_quality {
                preview_mode = (preview_mode + 1) % preview_modes.len();
                fast_frames = 0;
                slow_frames = 0;
            }
            #[cfg(windows)]
            if matches!(action, Action::KickMode) {
                kick_mode = kick_mode.next();
            }
            if sensitivity_change != 0.0 {
                sensitivity = (sensitivity + sensitivity_change).clamp(0.0, 4.0);
                if let Some(ev) = &mut session.evaluator {
                    ev.set_sensitivity(sensitivity);
                }
            }
            if let Some(lp) = &live_player {
                if let Action::Seek(t) = action {
                    lp.seek(t);
                    session.seek(t);
                    last_audio_time = Some(t);
                }
                if is_key_pressed(KeyCode::Right) {
                    let t = (lp.time_seconds() + 5.0).min(lp.duration_seconds());
                    lp.seek(t);
                    session.seek(t);
                    last_audio_time = Some(t);
                }
                if is_key_pressed(KeyCode::Left) {
                    let t = (lp.time_seconds() - 5.0).max(0.0);
                    lp.seek(t);
                    session.seek(t);
                    last_audio_time = Some(t);
                }
            }

            let audio_time = live_player.as_ref().map(LivePlayer::time_seconds);
            let dt = match (audio_time, last_audio_time) {
                (Some(now), Some(previous)) => (now - previous).max(0.0) as f32,
                (Some(now), None) => now as f32,
                _ => get_frame_time().min(0.1),
            };
            last_audio_time = audio_time;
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
            let has_audio = live_player.is_some() || live_capture.is_some();
            let shape = |v: f32, floor: f32, span: f32, gamma: f32| {
                if !has_audio {
                    return 0.0;
                }
                let norm = ((v - floor).max(0.0) / span).clamp(0.0, 1.0);
                (norm.powf(gamma) * sensitivity).clamp(0.0, 1.0)
            };
            let mut shaped_feat = feat;
            if has_audio {
                // Calibrated per-band response so sub/bass punch hard and mids/highs stay vivid
                shaped_feat.bands[0] = shape(feat.bands[0], 0.06, 0.58, 0.85);
                shaped_feat.bands[1] = shape(feat.bands[1], 0.06, 0.58, 0.82);
                shaped_feat.bands[2] = shape(feat.bands[2], 0.06, 0.55, 0.80);
                shaped_feat.bands[3] = shape(feat.bands[3], 0.05, 0.52, 0.78);
                shaped_feat.bands[4] = shape(feat.bands[4], 0.05, 0.48, 0.76);
                shaped_feat.bands[5] = shape(feat.bands[5], 0.04, 0.42, 0.74);
                shaped_feat.rms = shape(feat.rms, 0.05, 0.55, 0.82);
                if feat.kick > 0.5 {
                    kick_hold = 1.0;
                } else {
                    kick_hold = (kick_hold - dt * 5.5).max(0.0);
                }
                shaped_feat.kick = if kick_mode == KickMode::Off {
                    0.0
                } else {
                    (kick_hold * sensitivity).clamp(0.0, 1.0)
                };
                shaped_feat.onset = (feat.onset * sensitivity * 1.65).clamp(0.0, 1.0);
            }
            let target_pulse = if has_audio {
                [
                    (shaped_feat.bands[0] * 0.55 + shaped_feat.bands[1] * 0.45) * sensitivity,
                    (shaped_feat.kick * 0.75 + shaped_feat.onset * 0.25) * sensitivity,
                    shaped_feat.rms * sensitivity,
                    (shaped_feat.bands[4] * 0.5 + shaped_feat.bands[5] * 0.5) * sensitivity,
                ]
            } else {
                [0.0; 4]
            };
            let attack = (dt * 38.0).clamp(0.0, 1.0);
            let release = (dt * 9.0).clamp(0.0, 1.0);
            for i in 0..4 {
                let goal = target_pulse[i].clamp(0.0, 1.8);
                let rate = if goal >= pulse_env[i] { attack } else { release };
                pulse_env[i] += (goal - pulse_env[i]) * rate;
            }

            let sw = screen_width().max(1.0);
            let sh = screen_height().max(1.0);
            let [ax, ay] = session
                .active_package
                .as_ref()
                .unwrap()
                .manifest
                .render
                .preferred_aspect;
            let aspect = ax as f32 / ay as f32;
            #[cfg(target_os = "linux")]
            let (viewport_top, viewport_h) = (0.0, sh);
            #[cfg(not(target_os = "linux"))]
            let (viewport_top, viewport_h) = if !fullscreen && sw >= 420.0 && sh >= 240.0 {
                let top = if sw >= 980.0 { 82.0 } else { 120.0 };
                (top, (sh - top - 104.0).max(1.0))
            } else {
                (0.0, sh)
            };
            #[cfg(target_os = "linux")]
            let (render_w, render_h) = {
                let vp_aspect = (sw / viewport_h.max(1.0)).clamp(0.5, 4.0);
                let target_w = sw.min(1080.0 * vp_aspect).ceil() as u32;
                let rw = preview_modes[preview_mode]
                    .map(|h| (h as f32 * vp_aspect).round() as u32)
                    .unwrap_or(levels[quality])
                    .min(target_w)
                    .max(2);
                let rh = ((rw as f32 / vp_aspect).round() as u32).clamp(2, 1080);
                (rw, rh)
            };
            #[cfg(not(target_os = "linux"))]
            let (render_w, render_h) = {
                let display_w = sw.min(viewport_h * aspect);
                let target_width = display_w.min(1080.0 * aspect).ceil() as u32;
                let rw = preview_modes[preview_mode]
                    .map(|height| (height as f32 * aspect).round() as u32)
                    .unwrap_or(levels[quality])
                    .min(target_width)
                    .max(2);
                let rh = ((rw as f32 / aspect).round() as u32).clamp(2, 1080);
                (rw, rh)
            };
            let display_w = if cfg!(target_os = "linux") {
                sw
            } else {
                sw.min(viewport_h * aspect)
            };
            let display_h = if cfg!(target_os = "linux") {
                viewport_h
            } else {
                display_w / aspect
            };
            let target_width = display_w.min(1080.0 * aspect).ceil() as u32;
            if render_size != (render_w, render_h) {
                render_size = (render_w, render_h);
                backend.resize(RenderConfig {
                    width: render_w,
                    height: render_h,
                });
                rgba.resize(render_w as usize * render_h as usize * 4, 0);
                let next = Texture2D::from_rgba8(render_w as u16, render_h as u16, &rgba);
                next.set_filter(FilterMode::Linear);
                texture = Some(next);
            }
            if let Some(desired) = session.tick(&shaped_feat, if paused { 0.0 } else { dt }) {
                let started = std::time::Instant::now();
                #[cfg(target_os = "linux")]
                let render_res = backend.render_rgba(kick_mode == KickMode::Window, pulse_env, desired);
                #[cfg(target_os = "linux")]
                match render_res {
                    Ok(frame) => texture
                        .as_ref()
                        .unwrap()
                        .update_from_bytes(render_w, render_h, &frame),
                    Err(error) => status = error,
                }
                #[cfg(not(target_os = "linux"))]
                {
                    backend.set_window_kick_enabled(kick_mode == KickMode::Window);
                    backend.set_audio_pulse(pulse_env);
                    backend.apply_frame(&desired);
                    match backend.render_rgba(&mut rgba) {
                        Ok(()) => texture
                            .as_ref()
                            .unwrap()
                            .update_from_bytes(render_w, render_h, &rgba),
                        Err(error) => status = error,
                    }
                }
                let ms = started.elapsed().as_secs_f64() * 1000.0;
                slow_frames = if ms > 28.0 { slow_frames + 1 } else { 0 };
                fast_frames = if ms < 14.0 { fast_frames + 1 } else { 0 };
                if preview_mode == 0 && slow_frames >= 20 && quality > 1 {
                    quality -= 1;
                    slow_frames = 0;
                }
                if preview_mode == 0
                    && fast_frames >= 45
                    && quality + 1 < levels.len()
                    && render_w < target_width
                {
                    quality += 1;
                    fast_frames = 0;
                }
            }

            clear_background(if fullscreen {
                BLACK
            } else {
                Color::new(0.030, 0.038, 0.065, 1.0)
            });
            draw_texture_ex(
                texture.as_ref().unwrap(),
                (sw - display_w) * 0.5,
                viewport_top + (viewport_h - display_h) * 0.5,
                WHITE,
                DrawTextureParams {
                    dest_size: Some(vec2(display_w, display_h)),
                    ..Default::default()
                },
            );

            if fullscreen {
                pending = Action::None;
            } else {
                let source = if let Some(stream) = &live_capture {
                    stream.device_name.clone()
                } else if let Some(path) = &audio_path {
                    path.file_name()
                        .unwrap_or(path.as_os_str())
                        .to_string_lossy()
                        .into_owned()
                } else {
                    "Sessiz önizleme".into()
                };
                let source = format!("{source}  •  {} FPS  •  {render_w}×{render_h}", get_fps());
                let quality_label = [
                    "Kalite: Otomatik",
                    "Kalite: 360p",
                    "Kalite: 720p",
                    "Kalite: 1080p",
                ];
                #[cfg(windows)]
                let exporting = export.is_some();
                #[cfg(not(windows))]
                let exporting = false;
                pending = controls.draw(View {
                    title: &pkg_title,
                    source: &source,
                    status: &status,
                    scenes: &scene_choices,
                    active_scene: &package_path,
                    sensitivity,
                    quality: quality_label[preview_mode],
                    kick_mode: kick_mode.label(),
                    paused,
                    capture: live_capture.is_some(),
                    exporting,
                    fullscreen,
                    audio_clock: live_player
                        .as_ref()
                        .map(|player| (player.time_seconds(), player.duration_seconds())),
                });
            }
            next_frame().await;
        }
        #[cfg(windows)]
        if let Some(job) = export {
            job.cancel();
            let _ = job.worker.join();
        }
    });

    Ok(())
}
