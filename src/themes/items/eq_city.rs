use crate::audio::{AudioFrame, NUM_BARS};
use crate::shaders::ShaderEngine;
use crate::themes::{hsl_to_color, OrbitCamera, ThemeCategory, VisualizerTheme};
use macroquad::prelude::*;

pub struct EqualizerCityTheme {
    orbit: OrbitCamera,
}

impl EqualizerCityTheme {
    pub fn new() -> Self {
        Self {
            orbit: OrbitCamera::new(0.4, 0.52, 16.6),
        }
    }
}

impl Default for EqualizerCityTheme {
    fn default() -> Self {
        Self::new()
    }
}

impl VisualizerTheme for EqualizerCityTheme {
    fn id(&self) -> &'static str {
        "eq_city"
    }

    fn name(&self) -> &'static str {
        "EQ City"
    }

    fn category(&self) -> ThemeCategory {
        ThemeCategory::ThreeD
    }

    fn render_custom(&mut self, frame: &AudioFrame, _shader_engine: &ShaderEngine) {
        let (_, my) = mouse_position();
        let in_canvas = my > 96.0 && my < screen_height() - 150.0;
        self.orbit.update(in_canvas);

        let t = frame.time;
        let cam = Camera3D {
            position: self.orbit.position(t * 0.14, -frame.beat * 0.85),
            target: vec3(0.0, 1.5, 0.0),
            up: vec3(0.0, 1.0, 0.0),
            fovy: 52.0_f32.to_radians(),
            ..Default::default()
        };
        set_camera(&cam);

        draw_grid(
            20,
            1.4,
            Color::new(0.18, 0.26, 0.42, 0.5),
            Color::new(0.12, 0.14, 0.24, 0.35),
        );

        let side = 8;
        let spacing = 1.45;
        let half = (side - 1) as f32 * 0.5;

        for gx in 0..side {
            for gz in 0..side {
                let x = (gx as f32 - half) * spacing;
                let z = (gz as f32 - half) * spacing;
                let dist = vec2(gx as f32 - half, gz as f32 - half).length();
                let band = ((dist / (half * 1.42)) * (NUM_BARS - 1) as f32) as usize;
                let val = frame.bars[band.min(NUM_BARS - 1)];
                let h = 0.25 + val * 7.5 + frame.beat * 0.45 * (1.0 - (dist / 8.0).clamp(0.0, 1.0));

                let hue =
                    (0.52 + (1.0 - val) * 0.22 + (dist / 10.0) * 0.25 + t * 0.02).rem_euclid(1.0);
                let col = hsl_to_color(hue, 0.9, 0.45 + val * 0.22, 0.92);
                let top_col = hsl_to_color(hue + 0.06, 0.95, 0.72, 1.0);

                draw_cube(vec3(x, h * 0.5, z), vec3(0.95, h, 0.95), None, col);
                draw_cube_wires(
                    vec3(x, h * 0.5, z),
                    vec3(0.96, h + 0.02, 0.96),
                    Color::new(top_col.r, top_col.g, top_col.b, 0.45),
                );
                draw_cube(vec3(x, h + 0.08, z), vec3(0.98, 0.14, 0.98), None, top_col);
            }
        }

        set_default_camera();
    }
}
