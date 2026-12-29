use crate::audio::AudioFrame;
use crate::shaders::ShaderEngine;
use crate::themes::{ThemeCategory, VisualizerTheme};
use macroquad::prelude::*;

pub struct MilkDropTheme {
    feedback_mat: Material,
    present_mat: Material,
    rt_a: Option<RenderTarget>,
    rt_b: Option<RenderTarget>,
    rt_size: (u32, u32),
    flip: bool,
    first_frame: bool,
}

impl MilkDropTheme {
    pub fn new() -> Self {
        let feedback_params = || MaterialParams {
            uniforms: vec![
                UniformDesc::new("u_res", UniformType::Float2),
                UniformDesc::new("u_time", UniformType::Float1),
                UniformDesc::new("u_bass", UniformType::Float1),
                UniformDesc::new("u_mid", UniformType::Float1),
                UniformDesc::new("u_treble", UniformType::Float1),
                UniformDesc::new("u_energy", UniformType::Float1),
                UniformDesc::new("u_beat", UniformType::Float1),
            ],
            textures: vec!["u_prev".to_string(), "u_fft".to_string()],
            ..Default::default()
        };

        let feedback_mat = load_material(
            ShaderSource::Glsl {
                vertex: VERTEX_SHADER,
                fragment: FEEDBACK_FRAG,
            },
            feedback_params(),
        )
        .unwrap_or_else(|e| {
            eprintln!("Winamp feedback shader derleme hatasi: {:?}", e);
            load_material(
                ShaderSource::Glsl {
                    vertex: VERTEX_SHADER,
                    fragment: FALLBACK_FEEDBACK_FRAG,
                },
                feedback_params(),
            )
            .expect("Winamp feedback fallback shader compile failed")
        });

        let present_params = || MaterialParams {
            uniforms: vec![
                UniformDesc::new("u_res", UniformType::Float2),
                UniformDesc::new("u_beat", UniformType::Float1),
            ],
            textures: vec!["u_tex".to_string()],
            ..Default::default()
        };

        let present_mat = load_material(
            ShaderSource::Glsl {
                vertex: VERTEX_SHADER,
                fragment: PRESENT_FRAG,
            },
            present_params(),
        )
        .unwrap_or_else(|e| {
            eprintln!("Winamp present shader derleme hatasi: {:?}", e);
            load_material(
                ShaderSource::Glsl {
                    vertex: VERTEX_SHADER,
                    fragment: FALLBACK_PRESENT_FRAG,
                },
                present_params(),
            )
            .expect("Winamp present fallback shader compile failed")
        });

        Self {
            feedback_mat,
            present_mat,
            rt_a: None,
            rt_b: None,
            rt_size: (0, 0),
            flip: false,
            first_frame: true,
        }
    }

    fn ensure_targets(&mut self, w: f32, h: f32) {
        let scale = (1920.0 / w.max(1.0)).min(1.0);
        let tw = ((w * scale).round() as u32).max(64);
        let th = ((h * scale).round() as u32).max(64);

        if self.rt_size != (tw, th) || self.rt_a.is_none() || self.rt_b.is_none() {
            let rt_a = render_target(tw, th);
            let rt_b = render_target(tw, th);
            rt_a.texture.set_filter(FilterMode::Linear);
            rt_b.texture.set_filter(FilterMode::Linear);

            for rt in [&rt_a, &rt_b] {
                set_camera(&Camera2D {
                    render_target: Some(rt.clone()),
                    zoom: vec2(2.0 / tw as f32, 2.0 / th as f32),
                    target: vec2(tw as f32 * 0.5, th as f32 * 0.5),
                    ..Default::default()
                });
                clear_background(BLACK);
            }
            set_default_camera();

            self.rt_a = Some(rt_a);
            self.rt_b = Some(rt_b);
            self.rt_size = (tw, th);
            self.flip = false;
            self.first_frame = true;
        }
    }
}

impl Default for MilkDropTheme {
    fn default() -> Self {
        Self::new()
    }
}

impl VisualizerTheme for MilkDropTheme {
    fn id(&self) -> &'static str {
        "milkdrop"
    }

    fn name(&self) -> &'static str {
        "milkdrop"
    }

    fn category(&self) -> ThemeCategory {
        ThemeCategory::TwoD
    }

    fn clear_color(&self, _frame: &AudioFrame) -> Color {
        BLACK
    }

    fn render_custom(&mut self, frame: &AudioFrame, shader_engine: &ShaderEngine) {
        let sw = screen_width();
        let sh = screen_height();
        self.ensure_targets(sw, sh);

        let (tw, th) = (self.rt_size.0 as f32, self.rt_size.1 as f32);
        let (src_rt, dst_rt) = match (&self.rt_a, &self.rt_b) {
            (Some(a), Some(b)) => {
                if self.flip {
                    (b.clone(), a.clone())
                } else {
                    (a.clone(), b.clone())
                }
            }
            _ => return,
        };

        // Pass 1: Feedback Warp + MilkDrop Emitters -> dst_rt
        set_camera(&Camera2D {
            render_target: Some(dst_rt.clone()),
            zoom: vec2(2.0 / tw, 2.0 / th),
            target: vec2(tw * 0.5, th * 0.5),
            ..Default::default()
        });
        if self.first_frame {
            clear_background(BLACK);
        }

        self.feedback_mat.set_uniform("u_res", (tw, th));
        self.feedback_mat.set_uniform("u_time", frame.time);
        self.feedback_mat.set_uniform("u_bass", frame.bass);
        self.feedback_mat.set_uniform("u_mid", frame.mid);
        self.feedback_mat.set_uniform("u_treble", frame.treble);
        self.feedback_mat.set_uniform("u_energy", frame.energy);
        self.feedback_mat.set_uniform("u_beat", frame.beat);
        self.feedback_mat
            .set_texture("u_prev", src_rt.texture.clone());
        self.feedback_mat
            .set_texture("u_fft", shader_engine.fft_texture());

        gl_use_material(&self.feedback_mat);
        draw_rectangle(0.0, 0.0, tw, th, WHITE);
        gl_use_default_material();
        set_default_camera();

        // Pass 2: Present dst_rt -> Screen with subtle bloom, tone mapping & vignette
        self.present_mat.set_uniform("u_res", (sw, sh));
        self.present_mat.set_uniform("u_beat", frame.beat);
        self.present_mat
            .set_texture("u_tex", dst_rt.texture.clone());

        gl_use_material(&self.present_mat);
        draw_rectangle(0.0, 0.0, sw, sh, WHITE);
        gl_use_default_material();

        self.flip = !self.flip;
        self.first_frame = false;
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

const FEEDBACK_FRAG: &str = r#"#version 100
precision highp float;
varying vec2 uv;
uniform vec2 u_res;
uniform float u_time;
uniform float u_bass;
uniform float u_mid;
uniform float u_treble;
uniform float u_energy;
uniform float u_beat;
uniform sampler2D u_prev;
uniform sampler2D u_fft;

vec3 palette(float t) {
    vec3 a = vec3(0.55, 0.48, 0.62);
    vec3 b = vec3(0.45, 0.46, 0.38);
    vec3 c = vec3(1.0, 1.0, 1.0);
    vec3 d = vec3(0.00, 0.33, 0.67);
    return a + b * cos(6.28318 * (c * t + d));
}

float hash(vec2 p) {
    return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453123);
}

void main() {
    vec2 aspect = vec2(u_res.x / max(u_res.y, 1.0), 1.0);
    vec2 p = (uv - 0.5) * aspect;
    float r = length(p);
    float a = atan(p.y, p.x);

    // --- MilkDrop Liquid Domain Warp (slow, hypnotic, never dizzying) ---
    float zoom = 1.0 - (0.0045 + u_bass * 0.009 + u_beat * 0.006);
    float rot = sin(u_time * 0.19) * (0.0032 + u_mid * 0.0035);
    float ca = cos(rot);
    float sa = sin(rot);
    vec2 wp = vec2(ca * p.x - sa * p.y, sa * p.x + ca * p.y) * zoom;

    vec2 flow = vec2(
        sin(p.y * 5.2 + u_time * 0.65) + cos(p.x * 3.8 - u_time * 0.45),
        cos(p.x * 5.2 - u_time * 0.55) - sin(p.y * 3.8 + u_time * 0.50)
    ) * (0.0016 + u_energy * 0.0022);

    vec2 wuv = (wp + flow) / aspect + 0.5;
    vec2 radial = normalize(p + vec2(0.0001));
    vec2 disp = radial * (0.0016 + u_beat * 0.0010);

    // Chromatic RGB dispersion trail sampling
    vec3 prevChroma;
    prevChroma.r = texture2D(u_prev, clamp(wuv + disp, vec2(0.001), vec2(0.999))).r;
    prevChroma.g = texture2D(u_prev, clamp(wuv, vec2(0.001), vec2(0.999))).g;
    prevChroma.b = texture2D(u_prev, clamp(wuv - disp, vec2(0.001), vec2(0.999))).b;

    // Subtle 4-tap neighbor blur so trails melt like liquid smoke
    vec2 texel = 1.5 / max(u_res, vec2(64.0));
    vec3 blur = (
        texture2D(u_prev, clamp(wuv + vec2(texel.x, 0.0), vec2(0.001), vec2(0.999))).rgb +
        texture2D(u_prev, clamp(wuv - vec2(texel.x, 0.0), vec2(0.001), vec2(0.999))).rgb +
        texture2D(u_prev, clamp(wuv + vec2(0.0, texel.y), vec2(0.001), vec2(0.999))).rgb +
        texture2D(u_prev, clamp(wuv - vec2(0.0, texel.y), vec2(0.001), vec2(0.999))).rgb
    ) * 0.25;

    float decay = clamp(0.952 + u_energy * 0.015, 0.94, 0.972);
    float edgeMask = smoothstep(0.0, 0.04, uv.x) * smoothstep(1.0, 0.96, uv.x)
                   * smoothstep(0.0, 0.04, uv.y) * smoothstep(1.0, 0.96, uv.y);
    vec3 prevCol = mix(prevChroma, blur, 0.18) * decay * edgeMask;

    // --- Smoothly Morphing MilkDrop Audio Emitters (3 cross-fading phases ~12s each) ---
    float phase = mod(u_time * 0.085, 3.0);
    float wA = max(0.0, 1.0 - abs(phase)) + max(0.0, phase - 2.0);
    float wB = max(0.0, 1.0 - abs(phase - 1.0));
    float wC = max(0.0, 1.0 - abs(phase - 2.0));
    float wSum = max(wA + wB + wC, 0.001);
    wA /= wSum;
    wB /= wSum;
    wC /= wSum;

    float symA = abs(a) / 3.14159265;
    float specA = texture2D(u_fft, vec2(symA, 0.25)).r;
    float waveA = texture2D(u_fft, vec2(symA, 0.75)).r * 2.0 - 1.0;

    float specX = texture2D(u_fft, vec2(clamp(uv.x, 0.0, 1.0), 0.25)).r;
    float waveX = texture2D(u_fft, vec2(clamp(uv.x, 0.0, 1.0), 0.75)).r * 2.0 - 1.0;

    float hueBase = a / 6.2831853 + u_time * 0.065 + u_beat * 0.12;
    vec3 baseCol = palette(hueBase);
    float energyBoost = 0.72 + u_energy * 0.55 + u_treble * 0.35 + u_beat * 0.45;

    vec3 emitCol = vec3(0.0);

    // Emitter A: Classic Geiss Liquid Wave Ring
    if (wA > 0.01) {
        float r0 = 0.21 + u_bass * 0.065 + waveA * 0.095 + specA * 0.075;
        float d = abs(r - r0);
        float core = 0.0028 / (d + 0.0024);
        float halo = 0.0075 / (d * 2.2 + 0.012);
        vec3 colA = mix(baseCol, vec3(1.0, 0.98, 1.0), clamp(core * 0.55, 0.0, 0.85));
        emitCol += colA * (core * 0.28 + halo * 0.10) * energyBoost * wA;
    }

    // Emitter B: Twin Flowing MilkDrop Ribbon Waves
    if (wB > 0.01) {
        float env = sin(clamp(uv.x, 0.0, 1.0) * 3.14159265);
        float ribOff = (0.06 + specX * 0.14 + waveX * 0.13) * env;
        float dTop = abs(p.y - ribOff);
        float dBot = abs(p.y + ribOff);
        float d = min(dTop, dBot);
        float core = 0.0026 / (d + 0.0022);
        float halo = 0.0072 / (d * 2.0 + 0.013);
        vec3 colB = mix(palette(uv.x * 1.15 + u_time * 0.08 + u_beat * 0.1), vec3(1.0, 0.98, 1.0), clamp(core * 0.5, 0.0, 0.82));
        emitCol += colB * (core * 0.28 + halo * 0.11) * env * energyBoost * wB;
    }

    // Emitter C: 6-Fold MilkDrop Sacred Flower Wave
    if (wC > 0.01) {
        float r0 = 0.17 + 0.085 * cos(6.0 * a + u_time * 0.35) + specA * 0.095 + waveA * 0.06;
        float d = abs(r - r0);
        float core = 0.0028 / (d + 0.0024);
        float halo = 0.0075 / (d * 2.2 + 0.012);
        vec3 colC = mix(palette(a / 3.14159 + u_time * 0.07 + r * 0.9), vec3(1.0, 0.98, 1.0), clamp(core * 0.52, 0.0, 0.84));
        emitCol += colC * (core * 0.29 + halo * 0.10) * energyBoost * wC;
    }

    // Subtle radial FFT energy sparks bursting near the ring on beat hits
    if (u_beat > 0.15) {
        for (int i = 0; i < 12; i++) {
            float fi = float(i);
            float sAng = fi * 0.5235988 + u_time * 0.42;
            float sRad = 0.18 + u_bass * 0.09 + (1.0 - u_beat) * 0.16 + hash(vec2(fi, floor(u_time * 4.0))) * 0.08;
            vec2 sp = vec2(cos(sAng), sin(sAng)) * sRad;
            float sd = length(p - sp);
            vec3 sc = mix(palette(fi * 0.16 + u_time * 0.1), vec3(1.0), 0.45);
            emitCol += sc * (0.00045 / (sd * sd + 0.00022)) * u_beat * (0.4 + u_treble * 0.55);
        }
    }

    vec3 outCol = min(prevCol + emitCol, vec3(1.8));
    gl_FragColor = vec4(outCol, 1.0);
}
"#;

const PRESENT_FRAG: &str = r#"#version 100
precision highp float;
varying vec2 uv;
uniform vec2 u_res;
uniform float u_beat;
uniform sampler2D u_tex;

void main() {
    // Flip Y so OpenGL bottom-up RenderTarget renders upright on screen
    vec2 suv = vec2(uv.x, 1.0 - uv.y);
    vec3 base = texture2D(u_tex, suv).rgb;

    // Delicate 4-tap wide bloom for creamy liquid glow
    vec2 o = vec2(0.003, 0.003);
    vec3 bloom = (
        texture2D(u_tex, clamp(suv + vec2(o.x, o.y), vec2(0.001), vec2(0.999))).rgb +
        texture2D(u_tex, clamp(suv + vec2(-o.x, o.y), vec2(0.001), vec2(0.999))).rgb +
        texture2D(u_tex, clamp(suv + vec2(o.x, -o.y), vec2(0.001), vec2(0.999))).rgb +
        texture2D(u_tex, clamp(suv + vec2(-o.x, -o.y), vec2(0.001), vec2(0.999))).rgb
    ) * 0.25;

    vec3 col = base + bloom * (0.28 + u_beat * 0.10);

    // Gentle filmic tone mapping & gamma
    col = col / (col + vec3(0.85));
    col = pow(max(col, vec3(0.0)), vec3(0.90));

    // Very soft dark corner vignette
    vec2 vc = (uv - 0.5) * vec2(u_res.x / max(u_res.y, 1.0), 1.0);
    col *= smoothstep(1.38, 0.42, length(vc));

    gl_FragColor = vec4(col, 1.0);
}
"#;

const FALLBACK_FEEDBACK_FRAG: &str = r#"#version 100
precision highp float;
varying vec2 uv;
uniform vec2 u_res;
uniform float u_time;
uniform float u_bass;
uniform float u_mid;
uniform float u_treble;
uniform float u_energy;
uniform float u_beat;
uniform sampler2D u_prev;
uniform sampler2D u_fft;

void main() {
    float s = texture2D(u_fft, vec2(uv.x, 0.25)).r;
    vec3 prev = texture2D(u_prev, uv).rgb * 0.94;
    vec3 col = prev + vec3(0.15, 0.75, 1.0) * s * 0.25;
    gl_FragColor = vec4(min(col, vec3(1.5)), 1.0);
}
"#;

const FALLBACK_PRESENT_FRAG: &str = r#"#version 100
precision highp float;
varying vec2 uv;
uniform vec2 u_res;
uniform float u_beat;
uniform sampler2D u_tex;

void main() {
    gl_FragColor = vec4(texture2D(u_tex, vec2(uv.x, 1.0 - uv.y)).rgb, 1.0);
}
"#;
