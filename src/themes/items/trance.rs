use crate::audio::{AudioFrame, NUM_BARS};
use crate::shaders::ShaderEngine;
use crate::themes::{ThemeCategory, VisualizerTheme};
use macroquad::prelude::*;
use std::f32::consts::PI;

struct Streak {
    /// Angular lane across the front half of the funnel (-PI/2 .. +PI/2 around viewer-facing arc).
    lane_t: f32,
    /// Current travel parameter along the funnel curve (0.0 = high top, 1.0 = rushing past camera).
    progress: f32,
    /// Base speed multiplier for varied parallax depth.
    speed: f32,
    /// Base length of the streak along the curve.
    length: f32,
    /// Palette index (0=cyan, 1=electric blue, 2=royal cobalt, 3=violet, 4=hot magenta).
    color_idx: usize,
    /// Audio FFT band driving this streak's glow & surge.
    band: usize,
    /// Slight radial offset so streaks layer cleanly in 3D depth.
    radius_offset: f32,
}

pub struct TranceTheme {
    streaks: Vec<Streak>,
}

impl TranceTheme {
    pub fn new() -> Self {
        let count = 210;
        let mut streaks = Vec::with_capacity(count);
        for i in 0..count {
            let fi = i as f32;
            let h1 = ((fi * 12.9898).sin() * 43758.5453).fract().abs();
            let h2 = ((fi * 78.233).sin() * 24634.6345).fract().abs();
            let h3 = ((fi * 39.425).sin() * 19283.4712).fract().abs();

            // Spread evenly across the full front-facing sweeping fan, with subtle organic jitter.
            let lane_t = ((i as f32 / count as f32) + (h1 - 0.5) * 0.04).clamp(0.0, 1.0);
            let color_idx = i % 5;

            streaks.push(Streak {
                lane_t,
                progress: h2,
                speed: 0.10 + h3 * 0.15,
                length: 0.075 + h1 * 0.145,
                color_idx,
                band: i % NUM_BARS,
                radius_offset: (h2 - 0.5) * 0.32,
            });
        }
        Self { streaks }
    }

    fn curve_point(u: f32, lane_t: f32, radius_offset: f32, funnel_scale: f32) -> Vec3 {
        // u = 0.0: high top vertical tube
        // u = 1.0: sweeping flat horizontal fan rushing straight toward the viewer/sides
        let u = u.clamp(0.0, 1.25);

        // Smooth trumpet / hyperbolic curve matching the soaring funnel silhouette.
        let spread = u.powf(2.65);
        let radius = (2.15 + spread * 14.5 + radius_offset) * funnel_scale;
        let y = (1.0 - u) * 10.5 - (u * u * 2.2);

        // Map lane across the camera-facing semicircle (-0.48*PI .. +0.48*PI from +Z axis).
        let angle = (lane_t - 0.5) * PI * 0.96;
        vec3(angle.sin() * radius, y, angle.cos() * radius)
    }

    fn base_color(idx: usize) -> Color {
        match idx % 5 {
            0 => Color::new(0.08, 0.95, 1.0, 1.0),  // Electric cyan
            1 => Color::new(0.14, 0.52, 1.0, 1.0),  // Vivid sky/azure blue
            2 => Color::new(0.22, 0.24, 1.0, 1.0),  // Deep royal cobalt
            3 => Color::new(0.62, 0.16, 1.0, 1.0),  // Neon violet
            _ => Color::new(1.0, 0.12, 0.82, 1.0),  // Hot magenta
        }
    }
}

impl Default for TranceTheme {
    fn default() -> Self {
        Self::new()
    }
}

impl VisualizerTheme for TranceTheme {
    fn id(&self) -> &'static str {
        "trance"
    }

    fn name(&self) -> &'static str {
        "Trance"
    }

    fn category(&self) -> ThemeCategory {
        ThemeCategory::TwoD
    }

    fn clear_color(&self, _frame: &AudioFrame) -> Color {
        BLACK
    }

    fn render_custom(&mut self, frame: &AudioFrame, _shader_engine: &ShaderEngine) {
        let dt = get_frame_time().min(0.05);
        let funnel_scale = 1.0 + frame.bass * 0.09 + frame.beat * 0.05;

        // Low cinematic perspective camera looking slightly up at the sweeping funnel base.
        let cam = Camera3D {
            position: vec3(0.0, 0.85, 11.8 - frame.beat * 0.35),
            target: vec3(0.0, 1.55, 0.0),
            up: vec3(0.0, 1.0, 0.0),
            fovy: 56.0_f32.to_radians(),
            ..Default::default()
        };
        set_camera(&cam);

        let flow_boost = 0.48 + frame.energy * 0.55 + frame.beat * 0.25;

        for s in &mut self.streaks {
            let amp = frame.bars[s.band];
            s.progress += dt * s.speed * (flow_boost + amp * 0.55);
            if s.progress - s.length > 1.12 {
                s.progress = 0.0;
            }

            let u_head = s.progress;
            let len = s.length * (0.85 + amp * 0.85 + frame.beat * 0.25);
            let u_tail = (u_head - len).max(0.0);
            if u_head <= u_tail + 0.002 {
                continue;
            }

            let base_col = Self::base_color(s.color_idx);
            let brightness = (0.48 + amp * 0.62 + frame.treble * 0.22 + frame.beat * 0.18).clamp(0.35, 1.35);

            // Draw segmented glowing line along the smooth curved funnel trajectory.
            let segs = 12;
            let mut prev = Self::curve_point(u_tail, s.lane_t, s.radius_offset, funnel_scale);
            for k in 1..=segs {
                let kt = k as f32 / segs as f32;
                let u = u_tail + (u_head - u_tail) * kt;
                let cur = Self::curve_point(u, s.lane_t, s.radius_offset, funnel_scale);

                // Fade tail smoothly into black, bright intense head rushing toward camera.
                let depth_fade = (0.28 + u * 0.92).clamp(0.18, 1.0);
                let alpha = (kt.powf(1.25) * depth_fade * brightness).clamp(0.0, 1.0);
                let hot = (kt - 0.72).max(0.0) * 1.8 * (0.35 + amp * 0.65);

                let col = Color::new(
                    (base_col.r * brightness + hot).clamp(0.0, 1.0),
                    (base_col.g * brightness + hot).clamp(0.0, 1.0),
                    (base_col.b * brightness + hot).clamp(0.0, 1.0),
                    alpha,
                );
                draw_line_3d(prev, cur, col);

                // Double-pass subtle width boost for streaks close to the camera fan.
                if u > 0.55 {
                    let thick_off = vec3(0.018, 0.0, 0.0);
                    let glow_col = Color::new(col.r, col.g, col.b, col.a * 0.62);
                    draw_line_3d(prev + thick_off, cur + thick_off, glow_col);
                    draw_line_3d(prev - thick_off, cur - thick_off, glow_col);
                }

                prev = cur;
            }
        }

        set_default_camera();
    }
}
