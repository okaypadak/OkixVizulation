use crate::audio::player::PlaybackState;
use crate::audio::AudioSourceMode;
use crate::shaders::ColorPalette;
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
    PrevTrack,
    NextTrack,
    ToggleShuffle,
    SetVolume(f32),
    ToggleFullscreen,
    ToggleRecording,
    CyclePalette,
    ToggleDjMode,
    ChangeSpeed(f32),
    SeekRatio(f32),
    ChangeGain(f32),
}

pub struct HudBounds {
    pub top_bottom_y: f32,
    pub bottom_top_y: f32,
}

pub struct HudState<'a> {
    pub registry: &'a ThemeRegistry,
    pub source_mode: AudioSourceMode,
    pub status_text: &'a str,
    pub input_level: f32,
    pub playback: Option<&'a PlaybackState>,
    pub playlist_count: usize,
    pub playlist_index: usize,
    pub shuffle: bool,
    pub gain: f32,
    pub volume: f32,
    pub speed: f32,
    pub palette: ColorPalette,
    pub dj_mode: bool,
    pub recording: bool,
    pub hud_alpha: f32,
    pub fullscreen: bool,
    pub fonts: &'a UiFonts,
}

fn with_alpha(c: Color, alpha: f32) -> Color {
    Color::new(c.r, c.g, c.b, c.a * alpha.clamp(0.0, 1.0))
}

fn draw_ui_text(text: &str, x: f32, y: f32, size: u16, color: Color, font: Option<&Font>) {
    if color.a <= 0.01 {
        return;
    }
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

pub fn hud_bounds(has_playback: bool, screen_h: f32) -> HudBounds {
    let panel_h = if has_playback { 174.0 } else { 134.0 };
    HudBounds {
        top_bottom_y: 88.0,
        bottom_top_y: (screen_h - panel_h - 14.0).max(120.0),
    }
}

pub fn draw_hud(state: &HudState<'_>) -> UiAction {
    let alpha = state.hud_alpha.clamp(0.0, 1.0);
    let f_reg = state.fonts.regular.as_ref();
    let f_bold = state.fonts.bold.as_ref();

    if alpha <= 0.02 {
        return UiAction::None;
    }

    let w = screen_width();
    let h = screen_height();
    let (mx, my) = mouse_position();
    let interactive = alpha > 0.35;
    let clicked = interactive && is_mouse_button_pressed(MouseButton::Left);
    let mut action = UiAction::None;

    // --- TOP BAR (responsive layout, zero overlap even on smaller windows) ---
    let top_h = 50.0;
    draw_rectangle(
        14.0,
        12.0,
        w - 28.0,
        top_h,
        with_alpha(Color::new(0.05, 0.06, 0.12, 0.74), alpha),
    );
    draw_rectangle_lines(
        14.0,
        12.0,
        w - 28.0,
        top_h,
        1.0,
        with_alpha(Color::new(1.0, 1.0, 1.0, 0.14), alpha),
    );

    let active_meta = state.registry.active_meta();
    let kind_badge = active_meta.category.badge();
    draw_ui_text(
        "PULSE",
        26.0,
        43.0,
        18,
        with_alpha(Color::new(0.28, 0.92, 1.0, 1.0), alpha),
        f_bold,
    );
    if w > 720.0 {
        draw_ui_text(
            &format!("•  {}  [{}]", active_meta.name, kind_badge),
            92.0,
            43.0,
            16,
            with_alpha(WHITE, alpha),
            f_reg,
        );
    }

    let compact = w < 1040.0;
    let mut rx = w - 24.0;

    let fs_label = if state.fullscreen {
        "Pencere"
    } else if compact {
        "Tam"
    } else {
        "Tam Ekran"
    };
    let fs_w = if compact { 68.0 } else { 92.0 };
    rx -= fs_w;
    if pill_button(
        rx,
        21.0,
        fs_w,
        32.0,
        fs_label,
        state.fullscreen,
        mx,
        my,
        clicked,
        alpha,
        f_reg,
    ) {
        action = UiAction::ToggleFullscreen;
    }

    let rec_w = if compact { 58.0 } else { 70.0 };
    rx -= rec_w + 8.0;
    let rec_label = if state.recording { "● DUR" } else { "REC" };
    if pill_button_tinted(
        rx,
        21.0,
        rec_w,
        32.0,
        rec_label,
        state.recording,
        Color::new(0.95, 0.18, 0.22, 0.94),
        mx,
        my,
        clicked,
        alpha,
        if state.recording { f_bold } else { f_reg },
    ) {
        action = UiAction::ToggleRecording;
    }

    let file_w = if compact { 76.0 } else { 98.0 };
    rx -= file_w + 8.0;
    let file_label = if compact { "Dosya" } else { "Dosya Aç" };
    if pill_button(
        rx,
        21.0,
        file_w,
        32.0,
        file_label,
        state.source_mode == AudioSourceMode::FilePlayback,
        mx,
        my,
        clicked,
        alpha,
        f_reg,
    ) {
        action = UiAction::OpenAudioFile;
    }

    let live_w = if compact { 68.0 } else { 96.0 };
    rx -= live_w + 8.0;
    let live_label = if compact { "Canlı" } else { "Canlı Ses" };
    if pill_button(
        rx,
        21.0,
        live_w,
        32.0,
        live_label,
        state.source_mode == AudioSourceMode::LiveSystem,
        mx,
        my,
        clicked,
        alpha,
        f_reg,
    ) {
        action = UiAction::SwitchToLive;
    }

    if state.source_mode == AudioSourceMode::LiveSystem {
        let dev_w = if compact { 74.0 } else { 100.0 };
        rx -= dev_w + 8.0;
        let dev_label = if compact { "Cihaz" } else { "Cihaz (D)" };
        if pill_button(
            rx,
            21.0,
            dev_w,
            32.0,
            dev_label,
            false,
            mx,
            my,
            clicked,
            alpha,
            f_reg,
        ) {
            action = UiAction::NextAudioDevice;
        }
    }

    // Signal level meter + status line below top bar.
    let meter_x = 24.0;
    let meter_y = 73.0;
    let meter_w = 68.0;
    let meter_h = 8.0;
    draw_rectangle(
        meter_x,
        meter_y,
        meter_w,
        meter_h,
        with_alpha(Color::new(1.0, 1.0, 1.0, 0.14), alpha),
    );
    let lvl = (state.input_level * 2.5).clamp(0.0, 1.0);
    let meter_col = if lvl > 0.05 {
        Color::new(0.18, 0.96, 0.62, 0.95)
    } else {
        Color::new(1.0, 0.45, 0.35, 0.78)
    };
    draw_rectangle(
        meter_x,
        meter_y,
        meter_w * lvl,
        meter_h,
        with_alpha(meter_col, alpha),
    );

    draw_ui_text(
        state.status_text,
        meter_x + meter_w + 12.0,
        82.0,
        14,
        with_alpha(Color::new(0.78, 0.88, 1.0, 0.86), alpha),
        f_reg,
    );

    // --- BOTTOM STUDIO DECK ---
    let panel_h = if state.playback.is_some() {
        174.0
    } else {
        134.0
    };
    let py = h - panel_h - 14.0;
    draw_rectangle(
        14.0,
        py,
        w - 28.0,
        panel_h,
        with_alpha(Color::new(0.05, 0.06, 0.12, 0.78), alpha),
    );
    draw_rectangle_lines(
        14.0,
        py,
        w - 28.0,
        panel_h,
        1.0,
        with_alpha(Color::new(1.0, 1.0, 1.0, 0.14), alpha),
    );

    let mut cur_y = py + 10.0;

    // Optional Playback + Playlist + Volume row
    if let Some(pb) = state.playback {
        let mut lx = 26.0;
        if pill_button(lx, cur_y, 32.0, 28.0, "◄", false, mx, my, clicked, alpha, f_bold) {
            action = UiAction::PrevTrack;
        }
        lx += 36.0;
        let btn_label = if pb.is_paused() { "Oynat" } else { "Duraklat" };
        if pill_button(
            lx,
            cur_y,
            78.0,
            28.0,
            btn_label,
            !pb.is_paused(),
            mx,
            my,
            clicked,
            alpha,
            f_reg,
        ) {
            action = UiAction::TogglePause;
        }
        lx += 82.0;
        if pill_button(lx, cur_y, 32.0, 28.0, "►", false, mx, my, clicked, alpha, f_bold) {
            action = UiAction::NextTrack;
        }
        lx += 36.0;
        if pill_button(
            lx,
            cur_y,
            66.0,
            28.0,
            "Karışık",
            state.shuffle,
            mx,
            my,
            clicked,
            alpha,
            f_reg,
        ) {
            action = UiAction::ToggleShuffle;
        }
        lx += 76.0;

        // Right side volume bar
        let vol_bar_w = 82.0;
        let vol_x = w - 26.0 - vol_bar_w;
        let vol_y = cur_y + 11.0;
        draw_ui_text(
            &format!("Ses {:>3}%", (state.volume * 100.0) as i32),
            vol_x - 68.0,
            cur_y + 19.0,
            13,
            with_alpha(Color::new(0.84, 0.90, 1.0, 0.85), alpha),
            f_reg,
        );
        draw_rectangle(
            vol_x,
            vol_y,
            vol_bar_w,
            6.0,
            with_alpha(Color::new(1.0, 1.0, 1.0, 0.16), alpha),
        );
        let vn = (state.volume / 1.5).clamp(0.0, 1.0);
        draw_rectangle(
            vol_x,
            vol_y,
            vol_bar_w * vn,
            6.0,
            with_alpha(Color::new(0.28, 0.92, 0.72, 0.95), alpha),
        );
        draw_circle(
            vol_x + vol_bar_w * vn,
            vol_y + 3.0,
            5.0,
            with_alpha(WHITE, alpha),
        );
        if interactive
            && is_mouse_button_down(MouseButton::Left)
            && mx >= vol_x
            && mx <= vol_x + vol_bar_w
            && my >= vol_y - 8.0
            && my <= vol_y + 14.0
        {
            action = UiAction::SetVolume(((mx - vol_x) / vol_bar_w) * 1.5);
        }

        // Seek bar in middle
        let time_str = if state.playlist_count > 1 {
            format!(
                "[{}/{}] {} / {}",
                state.playlist_index + 1,
                state.playlist_count,
                fmt_time(pb.elapsed_secs()),
                fmt_time(pb.duration_secs())
            )
        } else {
            format!(
                "{} / {}",
                fmt_time(pb.elapsed_secs()),
                fmt_time(pb.duration_secs())
            )
        };
        let time_w = if state.playlist_count > 1 { 132.0 } else { 96.0 };
        let bar_x = lx;
        let bar_w = (vol_x - 80.0 - time_w - bar_x).max(80.0);
        let bar_y = cur_y + 11.0;
        draw_rectangle(
            bar_x,
            bar_y,
            bar_w,
            6.0,
            with_alpha(Color::new(1.0, 1.0, 1.0, 0.16), alpha),
        );
        let prog = pb.progress();
        draw_rectangle(
            bar_x,
            bar_y,
            bar_w * prog,
            6.0,
            with_alpha(Color::new(0.18, 0.88, 1.0, 0.95), alpha),
        );
        draw_circle(
            bar_x + bar_w * prog,
            bar_y + 3.0,
            5.5,
            with_alpha(WHITE, alpha),
        );
        if clicked
            && mx >= bar_x
            && mx <= bar_x + bar_w
            && my >= bar_y - 8.0
            && my <= bar_y + 14.0
        {
            action = UiAction::SeekRatio(((mx - bar_x) / bar_w).clamp(0.0, 1.0));
        }
        draw_ui_text(
            &time_str,
            bar_x + bar_w + 12.0,
            cur_y + 19.0,
            13,
            with_alpha(WHITE, alpha),
            f_reg,
        );

        cur_y += 38.0;
    }

    // Visual Controls Row: Palette, DJ Mode, Speed, Gain
    {
        let mut cx = 26.0;
        let pal_label = format!("Palet: {} (P)", state.palette.name());
        if pill_button(
            cx,
            cur_y,
            148.0,
            28.0,
            &pal_label,
            state.palette != ColorPalette::Original,
            mx,
            my,
            clicked,
            alpha,
            f_reg,
        ) {
            action = UiAction::CyclePalette;
        }
        cx += 156.0;

        let dj_label = if state.dj_mode {
            "DJ Oto: AÇIK (A)"
        } else {
            "DJ Oto (A)"
        };
        if pill_button(
            cx,
            cur_y,
            126.0,
            28.0,
            dj_label,
            state.dj_mode,
            mx,
            my,
            clicked,
            alpha,
            f_reg,
        ) {
            action = UiAction::ToggleDjMode;
        }
        cx += 136.0;

        if pill_button(cx, cur_y, 28.0, 28.0, "-", false, mx, my, clicked, alpha, f_bold) {
            action = UiAction::ChangeSpeed((state.speed - 0.15).max(0.35));
        }
        cx += 34.0;
        draw_ui_text(
            &format!("Hız {:.2}x", state.speed),
            cx,
            cur_y + 19.0,
            13,
            with_alpha(Color::new(0.86, 0.92, 1.0, 0.88), alpha),
            f_reg,
        );
        cx += 70.0;
        if pill_button(cx, cur_y, 28.0, 28.0, "+", false, mx, my, clicked, alpha, f_bold) {
            action = UiAction::ChangeSpeed((state.speed + 0.15).min(2.2));
        }

        // Right-aligned Gain controls
        let mut gx = w - 26.0;
        gx -= 28.0;
        if pill_button(gx, cur_y, 28.0, 28.0, "+", false, mx, my, clicked, alpha, f_bold) {
            action = UiAction::ChangeGain((state.gain + 0.15).min(4.0));
        }
        gx -= 86.0;
        draw_ui_text(
            &format!("Kazanç {:>3}%", (state.gain * 100.0) as i32),
            gx,
            cur_y + 19.0,
            13,
            with_alpha(Color::new(0.86, 0.92, 1.0, 0.88), alpha),
            f_reg,
        );
        gx -= 34.0;
        if pill_button(gx, cur_y, 28.0, 28.0, "-", false, mx, my, clicked, alpha, f_bold) {
            action = UiAction::ChangeGain((state.gain - 0.15).max(0.25));
        }

        cur_y += 38.0;
    }

    // Theme rows: 2D and 3D
    let row_2d_y = cur_y;
    let row_3d_y = row_2d_y + 39.0;
    let badge_w = 34.0;
    let start_x = 26.0 + badge_w + 8.0;
    let gap = if w < 1024.0 { 2.0 } else { 5.0 };
    let total_w = (w - start_x - 26.0).max(320.0);

    let active_idx = state.registry.active_index();
    let list_2d: Vec<ThemeMeta> = state.registry.list_category(ThemeCategory::TwoD);
    let list_3d: Vec<ThemeMeta> = state.registry.list_category(ThemeCategory::ThreeD);

    draw_ui_text(
        "2D",
        28.0,
        row_2d_y + 21.0,
        14,
        with_alpha(Color::new(0.45, 0.92, 1.0, 0.9), alpha),
        f_bold,
    );
    if !list_2d.is_empty() {
        let pill_w_2d =
            (total_w - gap * (list_2d.len() - 1) as f32) / list_2d.len() as f32;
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
                alpha,
                if active { f_bold } else { f_reg },
            ) {
                action = UiAction::SelectTheme(item.index);
            }
        }
    }

    draw_ui_text(
        "3D",
        28.0,
        row_3d_y + 21.0,
        14,
        with_alpha(Color::new(1.0, 0.48, 0.85, 0.95), alpha),
        f_bold,
    );
    if !list_3d.is_empty() {
        let pill_w_3d =
            (total_w - gap * (list_3d.len() - 1) as f32) / list_3d.len() as f32;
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
                alpha,
                if active { f_bold } else { f_reg },
            ) {
                action = UiAction::SelectTheme(item.index);
            }
        }
    }

    // Subtle shortcut hint above bottom panel
    draw_ui_text(
        "Sol/Sağ: Tema  •  P: Palet  •  A: DJ  •  [/]: Hız  •  D: Cihaz  •  O: Dosya  •  Sürükle-Bırak: Çalma Listesi  •  Fare: 3D Döndür  •  F11/Çift Tık: Tam Ekran",
        22.0,
        py - 10.0,
        13,
        with_alpha(Color::new(1.0, 1.0, 1.0, 0.48), alpha),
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
    alpha: f32,
    font: Option<&Font>,
) -> bool {
    pill_button_tinted(
        x,
        y,
        w,
        h,
        label,
        active,
        Color::new(0.18, 0.78, 0.98, 0.92),
        mx,
        my,
        clicked,
        alpha,
        font,
    )
}

#[allow(clippy::too_many_arguments)]
fn pill_button_tinted(
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    label: &str,
    active: bool,
    active_bg: Color,
    mx: f32,
    my: f32,
    clicked: bool,
    alpha: f32,
    font: Option<&Font>,
) -> bool {
    let hover = alpha > 0.35 && mx >= x && mx <= x + w && my >= y && my <= y + h;
    let bg = if active {
        active_bg
    } else if hover {
        Color::new(1.0, 1.0, 1.0, 0.18)
    } else {
        Color::new(1.0, 1.0, 1.0, 0.08)
    };
    let border = if active {
        Color::new(0.88, 0.96, 1.0, 0.95)
    } else {
        Color::new(1.0, 1.0, 1.0, 0.18)
    };
    let text_col = if active {
        Color::new(0.03, 0.05, 0.10, 1.0)
    } else {
        Color::new(0.95, 0.97, 1.0, 0.96)
    };

    draw_rectangle(x, y, w, h, with_alpha(bg, alpha));
    draw_rectangle_lines(x, y, w, h, 1.0, with_alpha(border, alpha));

    let font_size: u16 = if w < 62.0 { 12 } else { 13 };
    let available = (w - 6.0).max(1.0);
    let draw_label = |text: &str, center_y: f32| {
        let dims = measure_text(text, font, font_size, 1.0);
        let scale = (available / dims.width.max(1.0)).min(1.0);
        draw_text_ex(
            text,
            (x + (w - dims.width * scale) * 0.5).round(),
            (center_y + dims.offset_y * scale * 0.5 - 1.0).round(),
            TextParams {
                font,
                font_size,
                font_scale: scale,
                color: with_alpha(text_col, alpha),
                ..Default::default()
            },
        );
    };
    let center_y = y + h * 0.5;
    let wrap = h >= 32.0 && measure_text(label, font, font_size, 1.0).width > available;
    if let Some((first, second)) = label.split_once(' ').filter(|_| wrap) {
        draw_label(first, center_y - 7.0);
        draw_label(second, center_y + 7.0);
    } else {
        draw_label(label, center_y);
    }

    hover && clicked
}

fn fmt_time(secs: f32) -> String {
    let total = secs.max(0.0) as u32;
    format!("{:02}:{:02}", total / 60, total % 60)
}
