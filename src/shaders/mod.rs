use crate::audio::{AudioFrame, NUM_BARS};
use macroquad::prelude::*;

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

pub struct ShaderEngine {
    fft_image: Image,
    fft_texture: Texture2D,
}

impl ShaderEngine {
    pub fn new() -> Self {
        let fft_image = Image::gen_image_color(NUM_BARS as u16, 2, BLACK);
        let fft_texture = Texture2D::from_image(&fft_image);
        fft_texture.set_filter(FilterMode::Linear);
        Self {
            fft_image,
            fft_texture,
        }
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

    pub fn fft_texture(&self) -> Texture2D {
        self.fft_texture.clone()
    }

    pub fn update_audio_texture(&mut self, frame: &AudioFrame) {
        let wave_len = frame.waveform.len();
        for x in 0..NUM_BARS {
            let spec = frame.bars[x].clamp(0.0, 1.0);
            let peak = frame.peaks[x].clamp(0.0, 1.0);
            self.fft_image
                .set_pixel(x as u32, 0, Color::new(spec, peak, spec, 1.0));

            let wi = (x * wave_len / NUM_BARS).min(wave_len - 1);
            let wv = (frame.waveform[wi] * 0.5 + 0.5).clamp(0.0, 1.0);
            self.fft_image
                .set_pixel(x as u32, 1, Color::new(wv, wv, wv, 1.0));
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
        mat.set_uniform("u_beat", frame.beat);
        mat.set_texture("u_fft", self.fft_texture.clone());

        gl_use_material(mat);
        draw_rectangle(0.0, 0.0, w, h, WHITE);
        gl_use_default_material();
    }
}
