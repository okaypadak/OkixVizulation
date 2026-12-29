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

/// Shared interactive orbit camera controller for 3D themes.
#[derive(Clone, Copy)]
pub struct OrbitCamera {
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    default_yaw: f32,
    default_pitch: f32,
    default_distance: f32,
}

impl OrbitCamera {
    pub fn new(yaw: f32, pitch: f32, distance: f32) -> Self {
        Self {
            yaw,
            pitch,
            distance,
            default_yaw: yaw,
            default_pitch: pitch,
            default_distance: distance,
        }
    }

    pub fn update(&mut self, allow_mouse: bool) {
        if allow_mouse {
            if is_mouse_button_down(MouseButton::Left) {
                let delta = mouse_delta_position();
                self.yaw += delta.x * 2.4;
                self.pitch = (self.pitch - delta.y * 1.8).clamp(0.08, 1.42);
            }
            let (_, wy) = mouse_wheel();
            if wy.abs() > 0.01 {
                self.distance = (self.distance - wy * 0.9).clamp(6.0, 34.0);
            }
        }
        if is_key_pressed(KeyCode::R) {
            self.yaw = self.default_yaw;
            self.pitch = self.default_pitch;
            self.distance = self.default_distance;
        }
    }

    pub fn position(&self, extra_yaw: f32, dist_offset: f32) -> Vec3 {
        let y = self.yaw + extra_yaw;
        let d = (self.distance + dist_offset).max(3.5);
        vec3(
            y.sin() * self.pitch.cos() * d,
            self.pitch.sin() * d,
            y.cos() * self.pitch.cos() * d,
        )
    }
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
