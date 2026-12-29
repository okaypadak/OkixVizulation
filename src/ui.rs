use crate::audio::player::PlaybackState;
use crate::audio::AudioSourceMode;
use crate::themes::registry::{ThemeMeta, ThemeRegistry};
use crate::themes::ThemeCategory;
use macroquad::prelude::*;

pub struct UiFonts {
    pub regular: Option<Font>,
    pub bold: Option<Font>,
}

impl UiFonts {
    pub async fn load() -> Self {
        let regular_candidates: &[&str] = if cfg!(target_os = "windows") {
            &[
                "C:\\Windows\\Fonts\\segoeui.ttf",
                "C:\\Windows\\Fonts\\arial.ttf",
                "C:\\Windows\\Fonts\\calibri.ttf",
            ]
        } else {
            &[
                "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
                "/usr/share/fonts/truetype/ubuntu/Ubuntu-R.ttf",
                "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            ]
        };

        let bold_candidates: &[&str] = if cfg!(target_os = "windows") {
            &[
                "C:\\Windows\\Fonts\\segoeuib.ttf",
                "C:\\Windows\\Fonts\\arialbd.ttf",
                "C:\\Windows\\Fonts\\calibrib.ttf",
            ]
        } else {
            &[
                "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf",
                "/usr/share/fonts/truetype/ubuntu/Ubuntu-B.ttf",
                "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
            ]
        };

        let mut regular = None;
        for path in regular_candidates {
            if let Ok(mut font) = load_ttf_font(path).await {
                font.set_filter(FilterMode::Linear);
                regular = Some(font);
                break;
            }
        }

        let mut bold = None;
        for path in bold_candidates {
            if let Ok(mut font) = load_ttf_font(path).await {
                font.set_filter(FilterMode::Linear);
                bold = Some(font);
                break;
            }
        }

        if bold.is_none() {
            bold = regular.clone();
        }

        Self { regular, bold }
    }
}

pub enum UiAction {
    None,
    SelectTheme(usize),
    SwitchToLive,
    NextAudioDevice,
    OpenAudioFile,
    TogglePause,
    ToggleFullscreen,
    SeekRatio(f32),
    ChangeGain(f32),
}

fn draw_ui_text(text: &str, x: f32, y: f32, size: u16, color: Color, font: Option<&Font>) {
    draw_text_ex(
        text,
        x.round(),
        y.round(),
        TextParams {
            font,
            font_size: size,
            color,
            ..Default::default()
        },
    );
}

#[allow(clippy::too_many_arguments)]
pub fn draw_hud(
    registry: &ThemeRegistry,
    source_mode: AudioSourceMode,
    status_text: &str,
    input_level: f32,
    playback: Option<&PlaybackState>,
    gain: f32,
    hud_visible: bool,
    fullscreen: bool,
    fonts: &UiFonts,
) -> UiAction {
    let f_reg = fonts.regular.as_ref();
    let f_bold = fonts.bold.as_ref();

    if !hud_visible {
        if !fullscreen {
            draw_ui_text(
                "H: Arayüzü göster",
                18.0,
                28.0,
                15,
                Color::new(1.0, 1.0, 1.0, 0.42),
                f_reg,
            );
        }
        return UiAction::None;
    }

    let w = screen_width();
    let h = screen_height();
    let (mx, my) = mouse_position();
    let clicked = is_mouse_button_pressed(MouseButton::Left);
    let mut action = UiAction::None;

    // Top bar glass panel.
    let top_h = 52.0;
    draw_rectangle(14.0, 12.0, w - 28.0, top_h, Color::new(0.05, 0.06, 0.12, 0.72));
    draw_rectangle_lines(14.0, 12.0, w - 28.0, top_h, 1.0, Color::new(1.0, 1.0, 1.0, 0.14));

    let active_meta = registry.active_meta();
    let kind_badge = active_meta.category.badge();
    draw_ui_text("PULSE", 28.0, 44.0, 19, Color::new(0.28, 0.92, 1.0, 1.0), f_bold);
    draw_ui_text(
        &format!("  •  {}  [{}]", active_meta.name, kind_badge),
        90.0,
        44.0,
        17,
        WHITE,
        f_reg,
    );

    // Right-side controls.
    let mut rx = w - 26.0;

    let fs_label = if fullscreen { "Pencere" } else { "Tam Ekran" };
    rx -= 94.0;
    if pill_button(rx, 22.0, 94.0, 32.0, fs_label, fullscreen, mx, my, clicked, f_reg) {
        action = UiAction::ToggleFullscreen;
    }

    rx -= 40.0;
    if pill_button(rx, 22.0, 32.0, 32.0, "+", false, mx, my, clicked, f_bold) {
        action = UiAction::ChangeGain((gain + 0.15).min(4.0));
    }
    rx -= 88.0;
    draw_ui_text(
        &format!("Kazanç {:>3}%", (gain * 100.0) as i32),
        rx,
        43.0,
        14,
        Color::new(0.86, 0.92, 1.0, 0.85),
        f_reg,
    );
    rx -= 40.0;
    if pill_button(rx, 22.0, 32.0, 32.0, "-", false, mx, my, clicked, f_bold) {
        action = UiAction::ChangeGain((gain - 0.15).max(0.25));
    }

    rx -= 118.0;
    if pill_button(
        rx,
        22.0,
        108.0,
        32.0,
        "Dosya Aç",
        source_mode == AudioSourceMode::FilePlayback,
        mx,
        my,
        clicked,
        f_reg,
    ) {
        action = UiAction::OpenAudioFile;
    }

    rx -= 116.0;
    if pill_button(
        rx,
        22.0,
        108.0,
        32.0,
        "Canlı Ses",
        source_mode == AudioSourceMode::LiveSystem,
        mx,
        my,
        clicked,
        f_reg,
    ) {
        action = UiAction::SwitchToLive;
    }

    if source_mode == AudioSourceMode::LiveSystem {
        rx -= 118.0;
        if pill_button(rx, 22.0, 110.0, 32.0, "Cihaz (D)", false, mx, my, clicked, f_reg) {
            action = UiAction::NextAudioDevice;
        }
    }

    // Status subtitle + live signal meter below top bar.
    let meter_x = 24.0;
    let meter_y = 75.0;
    let meter_w = 68.0;
    let meter_h = 8.0;
    draw_rectangle(meter_x, meter_y, meter_w, meter_h, Color::new(1.0, 1.0, 1.0, 0.14));
    let lvl = (input_level * 2.5).clamp(0.0, 1.0);
    let meter_col = if lvl > 0.05 {
        Color::new(0.18, 0.96, 0.62, 0.95)
    } else {
        Color::new(1.0, 0.45, 0.35, 0.78)
    };
    draw_rectangle(meter_x, meter_y, meter_w * lvl, meter_h, meter_col);

    draw_ui_text(
        status_text,
        meter_x + meter_w + 12.0,
        84.0,
        14,
        Color::new(0.78, 0.88, 1.0, 0.86),
        f_reg,
    );

    // Bottom glass panel (optional playback bar + 2 clean rows: 2D and 3D theme pills).
    let panel_h = if playback.is_some() { 138.0 } else { 98.0 };
    let py = h - panel_h - 14.0;
    draw_rectangle(14.0, py, w - 28.0, panel_h, Color::new(0.05, 0.06, 0.12, 0.74));
    draw_rectangle_lines(14.0, py, w - 28.0, panel_h, 1.0, Color::new(1.0, 1.0, 1.0, 0.14));

    let row_2d_y = if let Some(pb) = playback {
        let btn_label = if pb.is_paused() { "Oynat" } else { "Duraklat" };
        if pill_button(
            26.0,
            py + 10.0,
            88.0,
            28.0,
            btn_label,
            !pb.is_paused(),
            mx,
            my,
            clicked,
            f_reg,
        ) {
            action = UiAction::TogglePause;
        }

        let bar_x = 128.0;
        let bar_w = (w - 264.0).max(120.0);
        let bar_y = py + 21.0;
        let bar_h = 6.0;
        draw_rectangle(bar_x, bar_y, bar_w, bar_h, Color::new(1.0, 1.0, 1.0, 0.16));
        let prog = pb.progress();
        draw_rectangle(
            bar_x,
            bar_y,
            bar_w * prog,
            bar_h,
            Color::new(0.18, 0.88, 1.0, 0.95),
        );
        draw_circle(bar_x + bar_w * prog, bar_y + bar_h * 0.5, 6.0, WHITE);

        if clicked && mx >= bar_x && mx <= bar_x + bar_w && my >= bar_y - 8.0 && my <= bar_y + bar_h + 8.0 {
            let ratio = ((mx - bar_x) / bar_w).clamp(0.0, 1.0);
            action = UiAction::SeekRatio(ratio);
        }

        let time_str = format!(
            "{} / {}",
            fmt_time(pb.elapsed_secs()),
            fmt_time(pb.duration_secs())
        );
        draw_ui_text(&time_str, bar_x + bar_w + 14.0, py + 29.0, 14, WHITE, f_reg);

        py + 50.0
    } else {
        py + 12.0
    };

    let row_3d_y = row_2d_y + 39.0;
    let badge_w = 36.0;
    let start_x = 26.0 + badge_w + 8.0;
    let gap = 6.0;
    let total_w = (w - start_x - 26.0).max(320.0);

    let active_idx = registry.active_index();
    let list_2d: Vec<ThemeMeta> = registry.list_category(ThemeCategory::TwoD);
    let list_3d: Vec<ThemeMeta> = registry.list_category(ThemeCategory::ThreeD);

    // Row 1: 2D Themes
    draw_ui_text("2D", 28.0, row_2d_y + 22.0, 14, Color::new(0.45, 0.92, 1.0, 0.9), f_bold);
    if !list_2d.is_empty() {
        let pill_w_2d =
            ((total_w - gap * (list_2d.len() - 1) as f32) / list_2d.len() as f32).max(54.0);
        for (i, item) in list_2d.iter().enumerate() {
            let tx = start_x + i as f32 * (pill_w_2d + gap);
            let active = item.index == active_idx;
            if pill_button(
                tx,
                row_2d_y,
                pill_w_2d,
                32.0,
                item.name,
                active,
                mx,
                my,
                clicked,
                if active { f_bold } else { f_reg },
            ) {
                action = UiAction::SelectTheme(item.index);
            }
        }
    }

    // Row 2: 3D Themes
    draw_ui_text("3D", 28.0, row_3d_y + 22.0, 14, Color::new(1.0, 0.48, 0.85, 0.95), f_bold);
    if !list_3d.is_empty() {
        let pill_w_3d =
            ((total_w - gap * (list_3d.len() - 1) as f32) / list_3d.len() as f32).max(54.0);
        for (i, item) in list_3d.iter().enumerate() {
            let tx = start_x + i as f32 * (pill_w_3d + gap);
            let active = item.index == active_idx;
            if pill_button(
                tx,
                row_3d_y,
                pill_w_3d,
                32.0,
                item.name,
                active,
                mx,
                my,
                clicked,
                if active { f_bold } else { f_reg },
            ) {
                action = UiAction::SelectTheme(item.index);
            }
        }
    }

    // Subtle shortcut hint above bottom panel.
    draw_ui_text(
        "Sol/Sağ: Tema  •  1-0: Seç  •  D: Cihaz  •  O: Dosya  •  L: Canlı  •  Space: Duraklat  •  H: HUD  •  F / F11: Tam Ekran  •  Esc: Çık",
        22.0,
        py - 10.0,
        13,
        Color::new(1.0, 1.0, 1.0, 0.48),
        f_reg,
    );

    action
}

#[allow(clippy::too_many_arguments)]
fn pill_button(
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    label: &str,
    active: bool,
    mx: f32,
    my: f32,
    clicked: bool,
    font: Option<&Font>,
) -> bool {
    let hover = mx >= x && mx <= x + w && my >= y && my <= y + h;
    let bg = if active {
        Color::new(0.18, 0.78, 0.98, 0.92)
    } else if hover {
        Color::new(1.0, 1.0, 1.0, 0.18)
    } else {
        Color::new(1.0, 1.0, 1.0, 0.08)
    };
    let border = if active {
        Color::new(0.72, 0.96, 1.0, 0.98)
    } else {
        Color::new(1.0, 1.0, 1.0, 0.18)
    };
    let text_col = if active {
        Color::new(0.03, 0.05, 0.10, 1.0)
    } else {
        Color::new(0.95, 0.97, 1.0, 0.96)
    };

    draw_rectangle(x, y, w, h, bg);
    draw_rectangle_lines(x, y, w, h, 1.0, border);

    let font_size = 14_u16;
    let dims = measure_text(label, font, font_size, 1.0);
    let tx = x + (w - dims.width) * 0.5;
    let ty = y + (h + dims.offset_y) * 0.5 - 1.0;
    draw_ui_text(label, tx, ty, font_size, text_col, font);

    hover && clicked
}

fn fmt_time(secs: f32) -> String {
    let total = secs.max(0.0) as u32;
    format!("{:02}:{:02}", total / 60, total % 60)
}
