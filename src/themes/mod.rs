pub mod items;
pub mod registry;

use crate::audio::AudioFrame;
use crate::shaders::ShaderEngine;
use macroquad::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ThemeCategory {
    TwoD,
    ThreeD,
}

impl ThemeCategory {
    pub fn badge(self) -> &'static str {
        match self {
            ThemeCategory::TwoD => "2D",
            ThemeCategory::ThreeD => "3D",
        }
    }
}

/// Unified interface implemented by every visualizer theme (shader or custom 3D).
pub trait VisualizerTheme {
    fn id(&self) -> &'static str;
    fn name(&self) -> &'static str;
    fn category(&self) -> ThemeCategory;

    /// If `Some`, the GPU shader engine compiles and renders this GLSL 100 fragment shader.
    fn fragment_shader(&self) -> Option<&'static str> {
        None
    }

    /// Background clear color used before rendering this theme.
    fn clear_color(&self, frame: &AudioFrame) -> Color {
        Color::new(
            0.02 + frame.beat * 0.02,
            0.02 + frame.bass * 0.015,
            0.06 + frame.energy * 0.03,
            1.0,
        )
    }

    /// Custom CPU/3D rendering entry point (used when `fragment_shader()` returns `None`).
    fn render_custom(&mut self, _frame: &AudioFrame, _shader_engine: &ShaderEngine) {}
}

pub fn hsl_to_color(h: f32, s: f32, l: f32, a: f32) -> Color {
    let h = h.rem_euclid(1.0);
    let s = s.clamp(0.0, 1.0);
    let l = l.clamp(0.0, 1.0);
    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;

    let hue_to_rgb = |t: f32| {
        let t = t.rem_euclid(1.0);
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 1.0 / 2.0 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    };

    Color::new(
        hue_to_rgb(h + 1.0 / 3.0),
        hue_to_rgb(h),
        hue_to_rgb(h - 1.0 / 3.0),
        a,
    )
}
