use crate::audio::{AudioFrame, NUM_BARS};
use crate::shaders::ShaderEngine;
use crate::themes::{OrbitCamera, ThemeCategory, VisualizerTheme};
use macroquad::prelude::*;

const COLS: usize = 68;
const ROWS: usize = 42;

pub struct WaveMeshTheme {
    orbit: OrbitCamera,
    inside: Vec<bool>,
    pts: Vec<Vec3>,
    heights: Vec<f32>,
}

impl WaveMeshTheme {
    pub fn new() -> Self {
        let total = COLS * ROWS;
        Self {
            orbit: OrbitCamera::new(0.0, 0.30, 18.3),
            inside: vec![false; total],
            pts: vec![Vec3::ZERO; total],
            heights: vec![0.0; total],
        }
    }
}

impl Default for WaveMeshTheme {
    fn default() -> Self {
        Self::new()
    }
}

impl VisualizerTheme for WaveMeshTheme {
    fn id(&self) -> &'static str {
        "wave_mesh"
    }

    fn name(&self) -> &'static str {
        "Wave Mesh"
    }

    fn category(&self) -> ThemeCategory {
        ThemeCategory::ThreeD
    }

    fn clear_color(&self, _frame: &AudioFrame) -> Color {
        BLACK
    }

    fn render_custom(&mut self, frame: &AudioFrame, _shader_engine: &ShaderEngine) {
        let (_, my) = mouse_position();
        let in_canvas = my > 96.0 && my < screen_height() - 150.0;
        self.orbit.update(in_canvas);

        let t = frame.time;
        let cam = Camera3D {
            position: self.orbit.position(0.0, -frame.beat * 0.45),
            target: vec3(0.0, -0.1, 0.0),
            up: vec3(0.0, 1.0, 0.0),
            fovy: 38.0_f32.to_radians(),
            ..Default::default()
        };
        set_camera(&cam);

        let rx_max: f32 = 13.8;
        let rz_max: f32 = 7.4;
        let wave_amp = 0.42 + frame.energy * 1.15 + frame.bass * 0.65 + frame.beat * 0.35;
        let wf_len = frame.waveform.len();

        for r in 0..ROWS {
            let v = (r as f32 / (ROWS - 1) as f32) * 2.0 - 1.0;
            let z = v * rz_max;
            for c in 0..COLS {
                let u = (c as f32 / (COLS - 1) as f32) * 2.0 - 1.0;
                let x = u * rx_max;
                let idx = r * COLS + c;

                let ell = u * u + v * v;
                if ell <= 1.02 {
                    self.inside[idx] = true;
                    let dist = ell.sqrt();
                    let band = ((dist * (NUM_BARS - 1) as f32) as usize).min(NUM_BARS - 1);
                    let spec = frame.bars[band];
                    let wf = frame.waveform[((c * wf_len) / COLS).min(wf_len - 1)];

                    let w1 = (x * 0.58 + t * 1.15).sin() * (z * 0.72 - t * 0.85).cos();
                    let w2 = (x * 1.05 - z * 0.92 + t * 1.65).sin() * 0.52;
                    let w3 = (dist * 9.5 - t * 2.4).cos() * 0.38 * (0.35 + spec * 1.45);
                    let w4 = wf * 0.48;

                    let h = (w1 * 0.55 + w2 * 0.45 + w3 + w4) * wave_amp * (0.55 + spec * 0.85);
                    self.heights[idx] = h;
                    self.pts[idx] = vec3(x, h, z);
                } else {
                    self.inside[idx] = false;
                }
            }
        }

        let layers: [(f32, f32); 3] = [(4.85, 0.16), (0.0, 0.92), (-4.85, 0.16)];

        for &(y_off, base_alpha) in &layers {
            let offset = vec3(0.0, y_off, 0.0);
            for r in 0..ROWS {
                for c in 0..COLS {
                    let i0 = r * COLS + c;
                    if !self.inside[i0] {
                        continue;
                    }
                    let p0 = self.pts[i0] + offset;
                    let h0 = self.heights[i0];
                    let brightness = (0.72 + (h0 + 0.5) * 0.24).clamp(0.45, 1.0);
                    let col = Color::new(
                        0.72 * brightness + 0.08,
                        0.68 * brightness + 0.06,
                        0.92 * brightness + 0.08,
                        base_alpha * (0.75 + 0.25 * brightness),
                    );

                    if c + 1 < COLS {
                        let i1 = r * COLS + (c + 1);
                        if self.inside[i1] {
                            draw_line_3d(p0, self.pts[i1] + offset, col);
                        }
                    }
                    if r + 1 < ROWS {
                        let i2 = (r + 1) * COLS + c;
                        if self.inside[i2] {
                            draw_line_3d(p0, self.pts[i2] + offset, col);
                        }
                    }
                    if c + 1 < COLS && r + 1 < ROWS {
                        let i3 = (r + 1) * COLS + (c + 1);
                        if self.inside[i3] {
                            draw_line_3d(p0, self.pts[i3] + offset, col);
                        }
                    }
                }
            }
        }

        set_default_camera();
    }
}
