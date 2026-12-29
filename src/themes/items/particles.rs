use crate::themes::{ThemeCategory, VisualizerTheme};

pub struct ParticlesTheme;

impl VisualizerTheme for ParticlesTheme {
    fn id(&self) -> &'static str {
        "particles"
    }

    fn name(&self) -> &'static str {
        "Particles"
    }

    fn category(&self) -> ThemeCategory {
        ThemeCategory::TwoD
    }

    fn fragment_shader(&self) -> Option<&'static str> {
        Some(SHADER)
    }
}

const SHADER: &str = r#"#version 100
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

float hash(vec2 p) {
    return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453123);
}

vec3 palette(float t) {
    return 0.55 + 0.45 * cos(6.28318 * (t + vec3(0.0, 0.28, 0.62)));
}

void main() {
    vec2 p = (gl_FragCoord.xy - 0.5 * u_res) / min(u_res.x, u_res.y);
    float r = length(p);
    vec3 col = vec3(0.018, 0.015, 0.045);

    // Central pulsing nebula core
    float corePulse = 0.22 + u_bass * 0.24 + u_beat * 0.18;
    vec3 coreCol = palette(u_time * 0.06 + u_beat * 0.15);
    col += coreCol * exp(-r * 3.8) * (0.6 + corePulse * 1.4);

    // Swirling procedural star particle clusters (3 depth layers)
    for (int i = 0; i < 42; i++) {
        float fi = float(i);
        float layer = mod(fi, 3.0) + 1.0;
        float speed = (0.14 + fract(fi * 0.37) * 0.22) * (1.0 + u_mid * 0.8);
        float ang = fi * 2.39996 + u_time * speed * (mod(fi, 2.0) < 1.0 ? 1.0 : -1.0);
        float baseRad = fract(fi * 0.173 + u_time * (0.045 + u_bass * 0.03)) * 0.68 + 0.06;
        float spec = texture2D(u_fft, vec2(fract(fi * 0.097), 0.25)).r;
        float rad = baseRad * (1.0 + u_bass * 0.22 + u_beat * 0.14);
        vec2 sp = vec2(cos(ang), sin(ang)) * rad;

        float d = length(p - sp);
        float sz = (0.0022 + spec * 0.0065) / layer;
        vec3 pc = palette(0.55 + baseRad * 0.5 + u_time * 0.04);
        col += pc * (sz / (d * d + 0.00028)) * 0.38;
    }

    // Fine background sparkle field
    vec2 grid = p * 24.0;
    vec2 id = floor(grid);
    vec2 f = fract(grid) - 0.5;
    float h = hash(id);
    if (h > 0.90) {
        float tw = 0.5 + 0.5 * sin(u_time * 4.0 + h * 50.0);
        float d = length(f);
        col += vec3(0.65, 0.9, 1.0) * smoothstep(0.18, 0.0, d) * tw * (0.25 + u_treble * 0.7);
    }

    col *= smoothstep(1.3, 0.28, r);
    col = col / (col + vec3(0.95));
    gl_FragColor = vec4(pow(max(col, vec3(0.0)), vec3(0.88)), 1.0);
}
"#;