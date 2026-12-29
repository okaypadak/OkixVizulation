use crate::audio::{AudioFrame, NUM_BARS};
use crate::shaders::ShaderEngine;
use crate::themes::{ThemeCategory, VisualizerTheme};
use macroquad::prelude::*;

/// Authentic compact Winamp 2.x LCD spectrum analyzer + 7-segment digital clock.
/// Strictly locked to its native compact pixel-art aspect ratio so it never stretches or distorts.
pub struct WinampTheme;

impl WinampTheme {
    pub fn new() -> Self {
        Self
    }
}

impl Default for WinampTheme {
    fn default() -> Self {
        Self::new()
    }
}

impl VisualizerTheme for WinampTheme {
    fn id(&self) -> &'static str {
        "winamp"
    }

    fn name(&self) -> &'static str {
        "Winamp"
    }

    fn category(&self) -> ThemeCategory {
        ThemeCategory::TwoD
    }

    fn clear_color(&self, _frame: &AudioFrame) -> Color {
        Color::new(0.055, 0.052, 0.082, 1.0)
    }

    fn render_custom(&mut self, frame: &AudioFrame, _shader_engine: &ShaderEngine) {
        let sw = screen_width();
        let sh = screen_height();

        // Compact native Winamp LCD grid (100x50 virtual crisp pixels) scaled by integer factor.
        // Keeping scale modest ensures it looks authentically small, crisp, and never distorted.
        let virt_w = 104.0_f32;
        let virt_h = 54.0_f32;
        let max_scale_x = (sw * 0.42) / virt_w;
        let max_scale_y = (sh * 0.38) / virt_h;
        let px = max_scale_x.min(max_scale_y).floor().clamp(3.0, 6.0);

        let lcd_w = virt_w * px;
        let lcd_h = virt_h * px;
        let ox = ((sw - lcd_w) * 0.5).round();
        let oy = ((sh - lcd_h) * 0.5 - 12.0).round();

        // Classic Winamp outer dark slate-purple metallic deck housing.
        let deck_pad_x = 12.0 * px * 0.55;
        let deck_pad_y = 10.0 * px * 0.55;
        let dx = ox - deck_pad_x;
        let dy = oy - deck_pad_y;
        let dw = lcd_w + deck_pad_x * 2.0;
        let dh = lcd_h + deck_pad_y * 2.0;

        // Subtle outer shadow
        draw_rectangle(dx + 6.0, dy + 8.0, dw, dh, Color::new(0.0, 0.0, 0.0, 0.55));
        // Deck chassis body
        draw_rectangle(dx, dy, dw, dh, Color::new(0.165, 0.160, 0.235, 1.0));
        // Top highlight bevel & bottom dark bevel
        draw_line(dx, dy, dx + dw, dy, 2.0, Color::new(0.42, 0.42, 0.56, 1.0));
        draw_line(dx, dy, dx, dy + dh, 2.0, Color::new(0.36, 0.36, 0.48, 1.0));
        draw_line(dx, dy + dh, dx + dw, dy + dh, 2.0, Color::new(0.07, 0.07, 0.11, 1.0));
        draw_line(dx + dw, dy, dx + dw, dy + dh, 2.0, Color::new(0.07, 0.07, 0.11, 1.0));

        // Crisp inner recessed silver-gray LCD bezel
        draw_rectangle(ox - 2.0, oy - 2.0, lcd_w + 4.0, lcd_h + 4.0, Color::new(0.50, 0.50, 0.56, 1.0));
        draw_rectangle(ox - 1.0, oy - 1.0, lcd_w + 2.0, lcd_h + 2.0, Color::new(0.08, 0.08, 0.10, 1.0));

        // Pure black LCD screen background
        draw_rectangle(ox, oy, lcd_w, lcd_h, Color::new(0.0, 0.0, 0.0, 1.0));

        // Iconic faint dot-matrix LCD grid
        let dot_col = Color::new(0.11, 0.12, 0.18, 1.0);
        let dot_step = 2.0 * px;
        let dot_sz = (px * 0.40).max(1.0);
        let mut gy = 1.0 * px;
        while gy < lcd_h - px * 0.5 {
            let mut gx = 1.0 * px;
            while gx < lcd_w - px * 0.5 {
                draw_rectangle(ox + gx, oy + gy, dot_sz, dot_sz, dot_col);
                gx += dot_step;
            }
            gy += dot_step;
        }

        // --- TOP-LEFT: Tiny green & dark-red indicator LEDs + classic green Play triangle ---
        let green_led = Color::new(0.08, 0.96, 0.10, 1.0);
        let red_dim = Color::new(0.42, 0.09, 0.05, 1.0);
        let beat_green = if frame.beat > 0.35 {
            Color::new(0.32, 1.0, 0.32, 1.0)
        } else {
            green_led
        };
        draw_rectangle(ox + 7.0 * px, oy + 7.0 * px, 3.0 * px, 3.0 * px, beat_green);
        draw_rectangle(ox + 7.0 * px, oy + 14.0 * px, 3.0 * px, 3.0 * px, red_dim);

        // Classic bright green play triangle
        let tx = ox + 14.0 * px;
        let ty = oy + 6.0 * px;
        draw_triangle(
            vec2(tx, ty),
            vec2(tx, ty + 12.0 * px),
            vec2(tx + 6.5 * px, ty + 6.0 * px),
            green_led,
        );

        // --- TOP-RIGHT: Classic neon green 7-segment digital clock (MM:SS) ---
        let total_secs = frame.time.max(0.0) as u32;
        let mins = (total_secs / 60) % 100;
        let secs = total_secs % 60;
        let d0 = (mins / 10) as u8;
        let d1 = (mins % 10) as u8;
        let d2 = (secs / 10) as u8;
        let d3 = (secs % 10) as u8;

        let clock_y = oy + 6.0 * px;
        let digit_w = 9.0 * px;
        let digit_h = 15.0 * px;
        let seg_t = (1.9 * px).max(2.0);
        let clock_x = ox + 36.0 * px;

        draw_7seg(d0, clock_x, clock_y, digit_w, digit_h, seg_t, green_led);
        draw_7seg(d1, clock_x + 13.0 * px, clock_y, digit_w, digit_h, seg_t, green_led);

        // Blinking classic colon
        if total_secs % 2 == 0 {
            draw_rectangle(
                clock_x + 25.0 * px,
                clock_y + 4.0 * px,
                2.8 * px,
                2.0 * px,
                green_led,
            );
            draw_rectangle(
                clock_x + 25.0 * px,
                clock_y + 10.0 * px,
                2.8 * px,
                2.0 * px,
                green_led,
            );
        }

        draw_7seg(d2, clock_x + 31.0 * px, clock_y, digit_w, digit_h, seg_t, green_led);
        draw_7seg(d3, clock_x + 44.0 * px, clock_y, digit_w, digit_h, seg_t, green_led);

        // --- BOTTOM-LEFT: Faint classic blue scale axis dots ---
        let axis_blue = Color::new(0.14, 0.56, 0.92, 0.85);
        for row in 0..8 {
            draw_rectangle(
                ox + 4.5 * px,
                oy + (26.0 + row as f32 * 3.0) * px,
                1.0 * px,
                1.2 * px,
                axis_blue,
            );
        }
        for col in 0..31 {
            draw_rectangle(
                ox + (5.0 + col as f32 * 3.0) * px,
                oy + 48.0 * px,
                1.1 * px,
                1.0 * px,
                axis_blue,
            );
        }

        // --- BOTTOM: Exact 20 chunky Winamp 2.x spectrum bars + floating silver peak caps ---
        let num_bars = 20_usize;
        let max_rows = 16_usize;
        let bar_start_x = ox + 8.0 * px;
        let bar_base_y = oy + 46.5 * px;
        let bar_w = 3.2 * px;
        let bar_step = 4.4 * px;
        let row_h = 1.0 * px;
        let row_step = 1.25 * px;

        for b in 0..num_bars {
            let bin_start = b * NUM_BARS / num_bars;
            let bin_end = ((b + 1) * NUM_BARS / num_bars).max(bin_start + 1).min(NUM_BARS);
            let mut val = 0.0_f32;
            let mut peak = 0.0_f32;
            for i in bin_start..bin_end {
                val = val.max(frame.bars[i]);
                peak = peak.max(frame.peaks[i]);
            }

            let lit_rows = (val * max_rows as f32).round() as usize;
            let bx = bar_start_x + b as f32 * bar_step;

            for r in 0..lit_rows.min(max_rows) {
                let t = r as f32 / (max_rows - 1) as f32;
                let col = winamp_bar_color(t);
                let ry = bar_base_y - r as f32 * row_step;
                draw_rectangle(bx, ry, bar_w, row_h, col);
            }

            // Classic floating silver-white peak cap
            if peak > 0.04 {
                let peak_row = ((peak * max_rows as f32).round() as usize).min(max_rows);
                let py = bar_base_y - peak_row as f32 * row_step;
                draw_rectangle(bx, py, bar_w, row_h, Color::new(0.84, 0.86, 0.90, 1.0));
            }
        }
    }
}

/// Classic authentic Winamp 2.x bar palette: bright green -> lime -> yellow -> orange -> red.
fn winamp_bar_color(t: f32) -> Color {
    if t < 0.28 {
        Color::new(0.10, 0.86, 0.08, 1.0)
    } else if t < 0.48 {
        Color::new(0.58, 0.92, 0.08, 1.0)
    } else if t < 0.66 {
        Color::new(0.95, 0.86, 0.08, 1.0)
    } else if t < 0.84 {
        Color::new(0.98, 0.48, 0.04, 1.0)
    } else {
        Color::new(0.95, 0.14, 0.08, 1.0)
    }
}

fn draw_7seg(digit: u8, x: f32, y: f32, w: f32, h: f32, t: f32, col: Color) {
    // Segment bits: a(top), b(top-right), c(bot-right), d(bot), e(bot-left), f(top-left), g(mid)
    let mask: u8 = match digit {
        0 => 0b0111_111,
        1 => 0b0000_110,
        2 => 0b1011_011,
        3 => 0b1001_111,
        4 => 0b1100_110,
        5 => 0b1101_101,
        6 => 0b1111_101,
        7 => 0b0000_111,
        8 => 0b1111_111,
        9 => 0b1101_111,
        _ => 0,
    };

    let mid_y = y + (h - t) * 0.5;
    let half_h = (h - t) * 0.5;

    if mask & (1 << 0) != 0 {
        draw_rectangle(x + t * 0.5, y, w - t, t, col); // a
    }
    if mask & (1 << 1) != 0 {
        draw_rectangle(x + w - t, y + t * 0.5, t, half_h, col); // b
    }
    if mask & (1 << 2) != 0 {
        draw_rectangle(x + w - t, mid_y + t * 0.5, t, half_h, col); // c
    }
    if mask & (1 << 3) != 0 {
        draw_rectangle(x + t * 0.5, y + h - t, w - t, t, col); // d
    }
    if mask & (1 << 4) != 0 {
        draw_rectangle(x, mid_y + t * 0.5, t, half_h, col); // e
    }
    if mask & (1 << 5) != 0 {
        draw_rectangle(x, y + t * 0.5, t, half_h, col); // f
    }
    if mask & (1 << 6) != 0 {
        draw_rectangle(x + t * 0.5, mid_y, w - t, t, col); // g
    }
}
