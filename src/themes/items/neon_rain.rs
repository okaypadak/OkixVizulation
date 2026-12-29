use crate::themes::{ThemeCategory, VisualizerTheme};

pub struct NeonRainTheme;

impl VisualizerTheme for NeonRainTheme {
    fn id(&self) -> &'static str {
        "neon_rain"
    }

    fn name(&self) -> &'static str {
        "Neon Rain"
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

float hash(float n) {
    return fract(sin(n) * 43758.5453123);
}

void main() {
    vec2 q = gl_FragCoord.xy / u_res;
    float aspect = u_res.x / u_res.y;
    vec3 col = vec3(0.012, 0.025, 0.032);

    // Expanding horizontal beat shockwave
    float waveD = abs(abs(q.y - 0.5) - (1.0 - u_beat) * 0.45);
    col += vec3(0.18, 0.98, 0.88) * exp(-waveD * 42.0) * u_beat * 0.55;

    // Glowing cyberpunk rain columns
    float cols = 52.0;
    float colId = floor(q.x * cols);
    float colX = fract(q.x * cols) - 0.5;
    float rnd = hash(colId * 13.7);
    float spec = texture2D(u_fft, vec2(colId / cols, 0.25)).r;

    float speed = 0.25 + rnd * 0.45 + u_energy * 0.35;
    float y = fract(q.y + u_time * speed + rnd * 10.0);
    float tailLen = 0.26 + spec * 0.42;
    float streak = smoothstep(tailLen, 0.0, 1.0 - y);
    float head = smoothstep(0.055, 0.0, 1.0 - y);

    float lineGlow = 0.032 / (abs(colX) + 0.032);
    vec3 c1 = vec3(0.08, 0.98, 0.58);
    vec3 c2 = vec3(0.12, 0.88, 1.0);
    vec3 c3 = vec3(0.95, 0.22, 0.72);
    vec3 dropCol = mix(c1, c2, rnd);
    dropCol = mix(dropCol, c3, smoothstep(0.65, 1.0, spec) * 0.55);

    col += dropCol * streak * lineGlow * (0.28 + spec * 0.55);
    col += vec3(0.88, 1.0, 0.98) * head * lineGlow * (0.45 + spec * 0.65);

    // Subtle secondary depth layer
    float colId2 = floor(q.x * 90.0 + 0.5);
    float colX2 = fract(q.x * 90.0 + 0.5) - 0.5;
    float rnd2 = hash(colId2 * 29.3 + 4.1);
    float y2 = fract(q.y + u_time * (0.14 + rnd2 * 0.2) + rnd2 * 7.0);
    col += c2 * smoothstep(0.22, 0.0, 1.0 - y2) * smoothstep(0.16, 0.0, abs(colX2)) * 0.16;

    // Gentle vignette
    col *= smoothstep(1.25, 0.2, length((q - 0.5) * vec2(aspect, 1.0)));
    col = col / (col + vec3(0.95));
    gl_FragColor = vec4(pow(max(col, vec3(0.0)), vec3(0.9)), 1.0);
}
"#;