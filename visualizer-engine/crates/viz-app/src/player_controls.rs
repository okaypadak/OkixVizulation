use macroquad::prelude::*;
use std::path::{Path, PathBuf};

#[derive(Default)]
pub enum Action {
    #[default]
    None,
    OpenScene,
    Scene(PathBuf),
    OpenAudio,
    Capture(String),
    Export,
    CancelExport,
    Fullscreen,
    Pause,
    Quality,
    KickMode,
    Sensitivity(f32),
    Seek(f64),
}

pub fn scene_paths(current: &Path) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    let folders = current
        .parent()
        .map(Path::to_path_buf)
        .into_iter()
        .chain(std::env::current_dir().ok().map(|path| path.join("dist")));
    for folder in folders {
        let Ok(entries) = std::fs::read_dir(folder) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("viz"))
            {
                paths.push(path.canonicalize().unwrap_or(path));
            }
        }
    }
    paths.sort();
    paths.dedup();
    paths
}

fn scene_label(path: &Path) -> String {
    path.file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or("Sahne")
        .split(['-', '_'])
        .map(|word| {
            let mut chars = word.chars();
            chars.next().map_or_else(String::new, |first| {
                format!("{}{}", first.to_uppercase(), chars.as_str())
            })
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub struct Controls {
    font: Option<Font>,
    devices: Option<Vec<String>>,
    scene_page: usize,
}

pub struct View<'a> {
    pub title: &'a str,
    pub source: &'a str,
    pub status: &'a str,
    pub scenes: &'a [PathBuf],
    pub active_scene: &'a Path,
    pub sensitivity: f32,
    pub quality: &'a str,
    pub kick_mode: &'a str,
    pub paused: bool,
    pub capture: bool,
    pub exporting: bool,
    pub fullscreen: bool,
    pub audio_clock: Option<(f64, f64)>,
}

#[cfg(target_os = "linux")]
const PANEL: Color = Color::new(0.047, 0.060, 0.096, 0.72);
#[cfg(not(target_os = "linux"))]
const PANEL: Color = Color::new(0.047, 0.060, 0.096, 1.0);
const BORDER: Color = Color::new(0.14, 0.17, 0.23, 1.0);
const TEXT: Color = Color::new(0.86, 0.89, 0.95, 1.0);
const MUTED: Color = Color::new(0.61, 0.67, 0.76, 1.0);
const ACCENT: Color = Color::new(0.19, 0.80, 0.91, 1.0);

impl Controls {
    pub async fn new() -> Self {
        let font = if let Some(root) = std::env::var_os("WINDIR") {
            let path = PathBuf::from(root).join("Fonts/segoeui.ttf");
            load_ttf_font(&path.to_string_lossy()).await.ok()
        } else {
            let candidates = [
                "/usr/share/fonts/google-noto/NotoSans-Regular.ttf",
                "/usr/share/fonts/liberation-sans/LiberationSans-Regular.ttf",
                "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            ];
            let mut loaded = None;
            for path in candidates {
                if Path::new(path).is_file() {
                    if let Ok(f) = load_ttf_font(path).await {
                        loaded = Some(f);
                        break;
                    }
                }
            }
            loaded
        };
        Self {
            font,
            devices: None,
            scene_page: 0,
        }
    }

    fn text(&self, value: &str, x: f32, y: f32, font_size: u16, color: Color) {
        draw_text_ex(
            value,
            x,
            y,
            TextParams {
                font: self.font.as_ref(),
                font_size,
                color,
                ..Default::default()
            },
        );
    }

    fn panel(rect: Rect) {
        draw_rectangle(rect.x, rect.y, rect.w, rect.h, PANEL);
        draw_rectangle_lines(rect.x, rect.y, rect.w, rect.h, 1.0, BORDER);
    }

    fn button(&self, rect: Rect, label: &str, active: bool, click: bool) -> bool {
        let (x, y) = mouse_position();
        let hover = rect.contains(vec2(x, y));
        let bg = if active {
            ACCENT
        } else if hover {
            Color::new(0.16, 0.21, 0.29, 1.0)
        } else {
            Color::new(0.10, 0.12, 0.17, 1.0)
        };
        draw_rectangle(rect.x, rect.y, rect.w, rect.h, bg);
        draw_rectangle_lines(rect.x, rect.y, rect.w, rect.h, 1.0, BORDER);
        let mut shown = label.to_string();
        while !shown.is_empty()
            && measure_text(&shown, self.font.as_ref(), 13, 1.0).width > rect.w - 12.0
        {
            shown.pop();
        }
        let width = measure_text(&shown, self.font.as_ref(), 13, 1.0).width;
        self.text(
            &shown,
            rect.x + (rect.w - width) * 0.5,
            rect.y + 19.0,
            13,
            if active { PANEL } else { TEXT },
        );
        hover && click
    }

    pub fn draw(&mut self, view: View<'_>) -> Action {
        let w = screen_width();
        let h = screen_height();
        if w < 420.0 || h < 240.0 {
            return Action::None;
        }
        let click = is_mouse_button_pressed(MouseButton::Left);
        let wide = w >= 980.0;
        let top_h = if wide { 70.0 } else { 108.0 };
        let footer = h - 104.0;
        let mut action = Action::None;
        let mut menu_origin = (0.0, 0.0);

        Self::panel(Rect::new(12.0, 12.0, w - 24.0, top_h));
        self.text("PULSE", 24.0, 36.0, 18, ACCENT);
        let title: String = view
            .title
            .chars()
            .take(if wide { 38 } else { 32 })
            .collect();
        self.text(&title, 92.0, 36.0, 16, TEXT);
        self.text(view.source, 24.0, 66.0, 13, MUTED);
        let controls = [
            ("Aygıt", self.devices.is_some()),
            ("Canlı Ses", view.capture),
            ("Dosya Aç", view.audio_clock.is_some()),
            (
                if view.exporting {
                    "İptal"
                } else {
                    "MP4 Aktar"
                },
                view.exporting,
            ),
            (
                if view.fullscreen {
                    "Pencere"
                } else {
                    "Tam Ekran"
                },
                false,
            ),
        ];
        let step = if wide {
            104.0
        } else {
            (w - 48.0) / controls.len() as f32
        };
        let toolbar_x = if wide {
            w - 24.0 - step * controls.len() as f32
        } else {
            24.0
        };
        let toolbar_y = if wide { 22.0 } else { 79.0 };
        let menu_open = self.devices.is_some();
        for (i, (label, active)) in controls.into_iter().enumerate() {
            let rect = Rect::new(toolbar_x + i as f32 * step, toolbar_y, step - 5.0, 30.0);
            if i == 0 {
                menu_origin = (rect.x, rect.y + 35.0);
            }
            if self.button(rect, label, active, click && (!menu_open || i == 0)) {
                action = match i {
                    0 => {
                        self.devices = if menu_open {
                            None
                        } else {
                            Some(viz_audio::list_capture_devices())
                        };
                        Action::None
                    }
                    1 => Action::Capture("loopback".into()),
                    2 => Action::OpenAudio,
                    3 if view.exporting => Action::CancelExport,
                    3 => Action::Export,
                    _ => Action::Fullscreen,
                };
            }
        }

        Self::panel(Rect::new(12.0, footer, w - 24.0, 92.0));
        let allowed = click && !menu_open;
        if self.button(
            Rect::new(24.0, footer + 11.0, 82.0, 28.0),
            if view.paused { "Oynat" } else { "Duraklat" },
            view.paused,
            allowed,
        ) {
            action = Action::Pause;
        }
        if self.button(
            Rect::new(112.0, footer + 11.0, 114.0, 28.0),
            view.quality,
            false,
            allowed,
        ) {
            action = Action::Quality;
        }
        if self.button(
            Rect::new(232.0, footer + 11.0, 112.0, 28.0),
            view.kick_mode,
            view.kick_mode != "Kick: Kapalı",
            allowed,
        ) {
            action = Action::KickMode;
        }
        if self.button(
            Rect::new(w - 150.0, footer + 11.0, 29.0, 28.0),
            "-",
            false,
            allowed,
        ) {
            action = Action::Sensitivity(-0.1);
        }
        self.text(
            &format!("Kazanç {}%", (view.sensitivity * 100.0).round() as u32),
            w - 114.0,
            footer + 30.0,
            12,
            TEXT,
        );
        if self.button(
            Rect::new(w - 53.0, footer + 11.0, 29.0, 28.0),
            "+",
            false,
            allowed,
        ) {
            action = Action::Sensitivity(0.1);
        }
        if wide {
            if let Some((time, duration)) = view.audio_clock {
                tempo_bar(
                    self,
                    Rect::new(356.0, footer + 8.0, (w - 542.0).max(40.0), 31.0),
                    time,
                    duration,
                    allowed,
                    &mut action,
                );
            } else {
                let status: String = view.status.chars().take(64).collect();
                self.text(&status, 356.0, footer + 30.0, 13, MUTED);
            }
        }
        self.text("3D", 24.0, footer + 71.0, 14, ACCENT);
        let slots = ((w - 190.0) / 132.0).floor().max(1.0) as usize;
        let pages = view.scenes.len().div_ceil(slots).max(1);
        self.scene_page = self.scene_page.min(pages - 1);
        let paged = pages > 1;
        let row_x = if paged { 97.0 } else { 62.0 };
        let row_w = w - row_x - if paged { 154.0 } else { 114.0 };
        let slice = &view.scenes[(self.scene_page * slots).min(view.scenes.len())..];
        let visible = slice.len().min(slots);
        let cell = row_w / visible.max(1) as f32;
        for (i, path) in slice.iter().take(slots).enumerate() {
            if self.button(
                Rect::new(row_x + i as f32 * cell, footer + 52.0, cell - 5.0, 28.0),
                &scene_label(path),
                path == view.active_scene,
                allowed,
            ) {
                action = Action::Scene(path.clone());
            }
        }
        if paged
            && self.button(
                Rect::new(62.0, footer + 52.0, 29.0, 28.0),
                "<",
                false,
                allowed,
            )
        {
            self.scene_page = (self.scene_page + pages - 1) % pages;
        }
        if paged
            && self.button(
                Rect::new(w - 150.0, footer + 52.0, 29.0, 28.0),
                ">",
                false,
                allowed,
            )
        {
            self.scene_page = (self.scene_page + 1) % pages;
        }
        if self.button(
            Rect::new(w - 114.0, footer + 52.0, 90.0, 28.0),
            "Sahne Aç",
            false,
            allowed,
        ) {
            action = Action::OpenScene;
        }

        if menu_open {
            if let Some(devices) = &self.devices {
                let menu_x = menu_origin.0.min(w - 340.0).max(12.0);
                let menu_y = menu_origin.1;
                let menu_w = w.min(328.0);
                let max_rows = ((footer - menu_y - 10.0) / 32.0).floor().max(1.0) as usize;
                let options = std::iter::once("default")
                    .chain(devices.iter().map(String::as_str))
                    .take(max_rows);
                for (i, device) in options.enumerate() {
                    let label = match device {
                        "default" => "Varsayılan mikrofon",
                        "loopback" => "Sistem sesi",
                        other => other,
                    };
                    if self.button(
                        Rect::new(menu_x, menu_y + i as f32 * 32.0, menu_w, 30.0),
                        label,
                        false,
                        click,
                    ) {
                        action = Action::Capture(device.into());
                    }
                }
                if click {
                    self.devices = None;
                }
            }
        }
        action
    }
}

fn tempo_bar(
    controls: &Controls,
    rect: Rect,
    time: f64,
    duration: f64,
    click: bool,
    action: &mut Action,
) {
    let fraction = (time / duration.max(0.001)).clamp(0.0, 1.0) as f32;
    let bar_width = (rect.w - 108.0).max(10.0);
    draw_rectangle(rect.x, rect.y + 14.0, bar_width, 4.0, BORDER);
    draw_rectangle(rect.x, rect.y + 14.0, bar_width * fraction, 4.0, ACCENT);
    let stamp = |seconds: f64| format!("{:02}:{:02}", seconds as u64 / 60, seconds as u64 % 60);
    controls.text(
        &format!("{} / {}", stamp(time), stamp(duration)),
        rect.x + bar_width + 9.0,
        rect.y + 21.0,
        12,
        MUTED,
    );
    let (mx, my) = mouse_position();
    if click && Rect::new(rect.x, rect.y, bar_width, rect.h).contains(vec2(mx, my)) {
        *action = Action::Seek(((mx - rect.x) / bar_width).clamp(0.0, 1.0) as f64 * duration);
    }
}
