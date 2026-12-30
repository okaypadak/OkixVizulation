use crate::audio::{AudioFrame, NUM_BARS};
use macroquad::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ColorPalette {
    Original = 0,
    Neon = 1,
    Fire = 2,
    Ice = 3,
    Mono = 4,
}

impl ColorPalette {
    pub fn from_index(i: usize) -> Self {
        match i % 5 {
            1 => ColorPalette::Neon,
            2 => ColorPalette::Fire,
            3 => ColorPalette::Ice,
            4 => ColorPalette::Mono,
            _ => ColorPalette::Original,
        }
    }

    pub fn next(self) -> Self {
        Self::from_index((self as usize) + 1)
    }

    pub fn name(self) -> &'static str {
        match self {
            ColorPalette::Original => "Orijinal",
            ColorPalette::Neon => "Neon",
            ColorPalette::Fire => "Ateş",
            ColorPalette::Ice => "Buz",
            ColorPalette::Mono => "Monokrom",
        }
    }
}

const VERTEX_SHADER: &str = r#"#version 100
attribute vec3 position;
attribute vec2 texcoord;

varying vec2 uv;

uniform mat4 Model;
uniform mat4 Projection;

void main() {
    gl_Position = Projection * Model * vec4(position, 1.0);
    uv = texcoord;
}
"#;

const FALLBACK_FRAG: &str = r#"#version 100
precision highp float;
varying vec2 uv;
uniform vec2 u_res;
uniform float u_time;
uniform float u_bass;
uniform float u_mid;
uniform float u_treble;
uniform float u_energy;
uniform float u_beat;
uniform sampler2D u_fft;

void main() {
    float s = texture2D(u_fft, vec2(uv.x, 0.25)).r;
    vec3 col = mix(vec3(0.03, 0.04, 0.09), vec3(0.15, 0.75, 1.0), s);
    gl_FragColor = vec4(col, 1.0);
}
"#;

const COMPOSITE_FRAG: &str = r#"#version 100
precision highp float;
varying vec2 uv;
uniform float u_mix;
uniform float u_palette;
uniform sampler2D u_tex_a;
uniform sampler2D u_tex_b;

vec3 applyPalette(vec3 col, float p) {
    if (p < 0.5) {
        return col;
    }
    float lum = dot(col, vec3(0.299, 0.587, 0.114));
    if (p < 1.5) {
        // Neon cyber boost (electric cyan -> violet -> magenta)
        vec3 n = mix(vec3(0.02, 0.04, 0.12), vec3(0.06, 0.92, 1.0), smoothstep(0.04, 0.52, lum));
        n = mix(n, vec3(1.0, 0.18, 0.78), smoothstep(0.45, 0.95, lum));
        return mix(col * 1.08, n * 1.15, 0.58);
    }
    if (p < 2.5) {
        // Fire (obsidian -> crimson -> amber -> gold-white)
        vec3 f = mix(vec3(0.02, 0.008, 0.005), vec3(0.92, 0.12, 0.04), smoothstep(0.02, 0.42, lum));
        f = mix(f, vec3(1.0, 0.55, 0.06), smoothstep(0.38, 0.74, lum));
        f = mix(f, vec3(1.0, 0.95, 0.65), smoothstep(0.70, 1.0, lum));
        return f;
    }
    if (p < 3.5) {
        // Ice (deep arctic -> royal blue -> crisp cyan -> white)
        vec3 c = mix(vec3(0.01, 0.02, 0.06), vec3(0.10, 0.42, 0.98), smoothstep(0.02, 0.45, lum));
        c = mix(c, vec3(0.22, 0.94, 1.0), smoothstep(0.40, 0.78, lum));
        c = mix(c, vec3(0.92, 0.98, 1.0), smoothstep(0.74, 1.0, lum));
        return c;
    }
    // Monochrome silver/obsidian
    float m = pow(max(lum, 0.0), 0.92) * 1.1;
    return vec3(m * 0.96, m * 0.98, m * 1.02);
}

void main() {
    vec2 suv = vec2(uv.x, 1.0 - uv.y);
    vec3 a = texture2D(u_tex_a, suv).rgb;
    vec3 b = texture2D(u_tex_b, suv).rgb;
    vec3 mixed = mix(a, b, clamp(u_mix, 0.0, 1.0));
    gl_FragColor = vec4(applyPalette(mixed, u_palette), 1.0);
}
"#;

#[derive(Default)]
struct Rhythm {
    time: f32,
    travel: f32,
    bass_avg: f32,
    beat: f32,
    hit: Option<f32>,
}

impl Rhythm {
    fn update(&mut self, f: &AudioFrame) {
        if f.time <= 0.0 || f.time < self.time {
            *self = Self::default();
        }
        let dt = f.time - self.time;
        self.time = f.time;
        let onset = f.beat > 0.6 && self.beat <= 0.6;
        self.beat = f.beat;
        let attack = f.bass - self.bass_avg;
        self.bass_avg += attack * (1.0 - (-dt / 0.14).exp());
        if (onset || attack > 0.13) && self.age() > 0.22 {
            self.hit = Some(f.time);
        }
        // Integrate velocity so changes in bass never teleport the drops.
        self.travel += dt * (0.22 + 1.65 * f.bass + 1.45 * self.pulse());
    }

    fn age(&self) -> f32 {
        self.hit.map_or(1.0, |at| (self.time - at).min(1.0))
    }

    fn pulse(&self) -> f32 {
        (1.0 - self.age() / 0.24).max(0.0).powi(2)
    }
}

pub struct ShaderEngine {
    rhythm: Rhythm,
    fft_image: Image,
    fft_texture: Texture2D,
    composite_mat: Material,
    rt_a: Option<RenderTarget>,
    rt_b: Option<RenderTarget>,
    rt_size: (u32, u32),
}

impl ShaderEngine {
    pub fn new() -> Self {
        let fft_image = Image::gen_image_color(NUM_BARS as u16, 2, BLACK);
        let fft_texture = Texture2D::from_image(&fft_image);
        fft_texture.set_filter(FilterMode::Linear);

        let composite_mat = load_material(
            ShaderSource::Glsl {
                vertex: VERTEX_SHADER,
                fragment: COMPOSITE_FRAG,
            },
            MaterialParams {
                uniforms: vec![
                    UniformDesc::new("u_mix", UniformType::Float1),
                    UniformDesc::new("u_palette", UniformType::Float1),
                ],
                textures: vec!["u_tex_a".to_string(), "u_tex_b".to_string()],
                ..Default::default()
            },
        )
        .expect("composite shader compile failed");

        Self {
            rhythm: Rhythm::default(),
            fft_image,
            fft_texture,
            composite_mat,
            rt_a: None,
            rt_b: None,
            rt_size: (0, 0),
        }
    }

    pub fn fft_texture(&self) -> Texture2D {
        self.fft_texture.clone()
    }

    pub fn compile_fragment(&self, theme_name: &str, fragment_src: &str) -> Material {
        let params = || MaterialParams {
            uniforms: vec![
                UniformDesc::new("u_res", UniformType::Float2),
                UniformDesc::new("u_time", UniformType::Float1),
                UniformDesc::new("u_bass", UniformType::Float1),
                UniformDesc::new("u_mid", UniformType::Float1),
                UniformDesc::new("u_treble", UniformType::Float1),
                UniformDesc::new("u_energy", UniformType::Float1),
                UniformDesc::new("u_swell", UniformType::Float1),
                UniformDesc::new("u_rhythm", UniformType::Float3),
                UniformDesc::new("u_beat", UniformType::Float1),
            ],
            textures: vec!["u_fft".to_string()],
            ..Default::default()
        };

        load_material(
            ShaderSource::Glsl {
                vertex: VERTEX_SHADER,
                fragment: fragment_src,
            },
            params(),
        )
        .unwrap_or_else(|e| {
            eprintln!("Shader derleme hatasi ({}): {:?}", theme_name, e);
            load_material(
                ShaderSource::Glsl {
                    vertex: VERTEX_SHADER,
                    fragment: FALLBACK_FRAG,
                },
                params(),
            )
            .expect("fallback shader compile failed")
        })
    }

    /// Uploads a 64x2 RGBA texture compatible with all existing shaders:
    ///   row 0 (v ~ 0.25): R = spectrum, G = peak hold, B = left spectrum
    ///   row 1 (v ~ 0.75): R = mono waveform, G = left waveform, B = right waveform
    pub fn update_audio_texture(&mut self, frame: &AudioFrame) {
        self.rhythm.update(frame);
        let wave_len = frame.waveform.len();
        for x in 0..NUM_BARS {
            let spec = frame.bars[x].clamp(0.0, 1.0);
            let peak = frame.peaks[x].clamp(0.0, 1.0);
            let spec_l = frame.bars_l[x].clamp(0.0, 1.0);
            self.fft_image
                .set_pixel(x as u32, 0, Color::new(spec, peak, spec_l, 1.0));

            let wi = (x * wave_len / NUM_BARS).min(wave_len - 1);
            let w_mono = (frame.waveform[wi] * 0.5 + 0.5).clamp(0.0, 1.0);
            let w_l = (frame.waveform_l[wi] * 0.5 + 0.5).clamp(0.0, 1.0);
            let w_r = (frame.waveform_r[wi] * 0.5 + 0.5).clamp(0.0, 1.0);
            self.fft_image
                .set_pixel(x as u32, 1, Color::new(w_mono, w_l, w_r, 1.0));
        }
        self.fft_texture.update(&self.fft_image);
    }

    pub fn draw_material(&self, mat: &Material, frame: &AudioFrame, w: f32, h: f32) {
        mat.set_uniform("u_res", (w, h));
        mat.set_uniform("u_time", frame.time);
        mat.set_uniform("u_bass", frame.bass);
        mat.set_uniform("u_mid", frame.mid);
        mat.set_uniform("u_treble", frame.treble);
        mat.set_uniform("u_energy", frame.energy);
        mat.set_uniform("u_swell", frame.swell);
        mat.set_uniform("u_beat", frame.beat);
        let r = &self.rhythm;
        let rhythm = if frame.time > 0.0 {
            vec3(r.travel, r.pulse(), r.age())
        } else {
            vec3(0.0, 0.0, 1.0)
        };
        mat.set_uniform("u_rhythm", rhythm);
        mat.set_texture("u_fft", self.fft_texture.clone());

        gl_use_material(mat);
        draw_rectangle(0.0, 0.0, w, h, WHITE);
        gl_use_default_material();
    }

    pub fn ensure_composite_targets(&mut self, w: f32, h: f32) -> (RenderTarget, RenderTarget) {
        let tw = (w.round() as u32).clamp(64, 2560);
        let th = (h.round() as u32).clamp(64, 1440);
        if self.rt_size != (tw, th) || self.rt_a.is_none() || self.rt_b.is_none() {
            let a = render_target(tw, th);
            let b = render_target(tw, th);
            a.texture.set_filter(FilterMode::Linear);
            b.texture.set_filter(FilterMode::Linear);
            self.rt_a = Some(a);
            self.rt_b = Some(b);
            self.rt_size = (tw, th);
        }
        (self.rt_a.clone().unwrap(), self.rt_b.clone().unwrap())
    }

    pub fn composite_to_screen(
        &self,
        tex_a: Texture2D,
        tex_b: Texture2D,
        mix: f32,
        palette: ColorPalette,
        w: f32,
        h: f32,
    ) {
        let smooth_mix = mix.clamp(0.0, 1.0);
        let eased = smooth_mix * smooth_mix * (3.0 - 2.0 * smooth_mix);
        self.composite_mat.set_uniform("u_mix", eased);
        self.composite_mat
            .set_uniform("u_palette", palette as i32 as f32);
        self.composite_mat.set_texture("u_tex_a", tex_a);
        self.composite_mat.set_texture("u_tex_b", tex_b);

        gl_use_material(&self.composite_mat);
        draw_rectangle(0.0, 0.0, w, h, WHITE);
        gl_use_default_material();
    }
}

#[cfg(test)]
mod rhythm_tests {
    use super::*;

    #[test]
    fn bass_accelerates_rain_and_held_beats_pulse_once() {
        for fps in [30, 60, 144] {
            let mut r = Rhythm::default();
            let mut f = AudioFrame::default();
            let dt = 1.0 / fps as f32;
            for i in 1..=fps {
                f.time = i as f32 * dt;
                r.update(&f);
            }
            let slow = r.travel;
            f.bass = 0.65;
            for i in 1..=fps {
                f.time = 1.0 + i as f32 * dt;
                r.update(&f);
                if i == 1 {
                    assert_eq!(r.pulse(), 1.0);
                    assert!((r.travel - slow - 2.7425 * dt).abs() < 0.001);
                }
            }
            assert!(r.travel > 5.0 * slow);
            assert_eq!(r.pulse(), 0.0);
            f.beat = 1.0;
            for i in 1..=fps {
                f.time = 2.0 + i as f32 * dt;
                r.update(&f);
                if i == 1 {
                    assert_eq!(r.pulse(), 1.0);
                }
            }
            assert_eq!(r.pulse(), 0.0);
            r.update(&AudioFrame::default());
            assert_eq!(r.travel, 0.0);
            assert_eq!(r.pulse(), 0.0);
        }
    }
}
