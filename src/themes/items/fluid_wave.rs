use crate::themes::{ThemeCategory, VisualizerTheme};

pub struct FluidWaveTheme;

impl VisualizerTheme for FluidWaveTheme {
    fn id(&self) -> &'static str {
        "fluid_wave"
    }

    fn name(&self) -> &'static str {
        "Fluid Wave"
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

vec3 palette(float t) {
    return 0.5 + 0.5 * cos(6.28318 * (t + vec3(0.0, 0.33, 0.67)));
}

void main() {
    vec2 q = gl_FragCoord.xy / u_res;
    float wave = texture2D(u_fft, vec2(q.x, 0.75)).r * 2.0 - 1.0;
    float spec = texture2D(u_fft, vec2(q.x, 0.25)).r;
    float env = sin(q.x * 3.14159265);

    vec3 col = vec3(0.02, 0.02, 0.055);
    col += palette(0.55 + u_time * 0.03) * exp(-length(q - 0.5) * 2.6) * (0.22 + u_bass * 0.25);

    for (int i = 0; i < 6; i++) {
        float fi = float(i);
        float phase = u_time * (0.85 + fi * 0.28) + fi * 1.15;
        float freq = 3.5 + fi * 1.6;
        float amp = (0.09 + fi * 0.022) * (0.45 + spec * 1.35 + u_energy * 0.5);
        float y = 0.5 + (sin(q.x * freq + phase) * amp + wave * 0.14 * (1.0 - fi * 0.1)) * env;

        float d = abs(q.y - y);
        vec3 wc = palette(0.52 + fi * 0.11 + u_time * 0.04 + q.x * 0.18);
        // Core crisp glowing silk ribbon + soft halo
        float core = 0.0022 / (d + 0.0022);
        float halo = 0.014 / (d * 2.2 + 0.018);
        col += wc * (core * 0.52 + halo * 0.18);
    }

    col *= smoothstep(1.1, 0.25, length(q - 0.5) * 1.5);
    col = col / (col + vec3(0.95));
    gl_FragColor = vec4(pow(max(col, vec3(0.0)), vec3(0.88)), 1.0);
}
"#;