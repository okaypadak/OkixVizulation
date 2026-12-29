use crate::themes::{ThemeCategory, VisualizerTheme};

pub struct VectorLabTheme;

impl VisualizerTheme for VectorLabTheme {
    fn id(&self) -> &'static str {
        "vector_lab"
    }

    fn name(&self) -> &'static str {
        "Vector Lab"
    }

    fn category(&self) -> ThemeCategory {
        ThemeCategory::ThreeD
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

void main() {
    vec2 p = (gl_FragCoord.xy - 0.5 * u_res) / min(u_res.x, u_res.y);

    // Classic CRT dark emerald oscilloscope lab background
    vec3 col = vec3(0.008, 0.025, 0.018);
    vec2 g = abs(fract(p * 10.0 - 0.5) - 0.5);
    float grid = 1.0 - smoothstep(0.0, 0.025, min(g.x, g.y));
    col += vec3(0.04, 0.35, 0.22) * grid * 0.35;

    // Subtle CRT scanlines
    float scan = 0.88 + 0.12 * sin(gl_FragCoord.y * 1.6);

    // Glowing 3D-like Lissajous oscilloscope curve driven by audio waveform
    float minD = 999.0;
    float minD2 = 999.0;
    for (int i = 0; i < 64; i++) {
        float fi = float(i) / 64.0;
        float ang = fi * 6.28318;
        float wf = texture2D(u_fft, vec2(fi, 0.75)).r * 2.0 - 1.0;
        float amp = 0.32 + u_bass * 0.12 + wf * 0.18;
        vec2 kp = vec2(
            sin(ang * 3.0 + u_time * 1.1) * amp,
            cos(ang * 4.0 - u_time * 0.8) * amp * 0.82
        );
        vec2 kp2 = vec2(
            sin(ang * 2.0 - u_time * 0.7) * amp * 0.65,
            cos(ang * 3.0 + u_time * 1.3) * amp * 0.65
        );
        minD = min(minD, length(p - kp));
        minD2 = min(minD2, length(p - kp2));
    }

    vec3 ph1 = vec3(0.14, 1.0, 0.62);
    vec3 ph2 = vec3(0.12, 0.88, 1.0);
    col += ph1 * (0.005 / (minD + 0.004)) * (0.95 + u_beat * 0.45);
    col += ph2 * (0.0035 / (minD2 + 0.005)) * (0.65 + u_treble * 0.4);

    col *= scan * smoothstep(1.1, 0.25, length(p));
    col = col / (col + vec3(0.95));
    gl_FragColor = vec4(pow(max(col, vec3(0.0)), vec3(0.88)), 1.0);
}
"#;