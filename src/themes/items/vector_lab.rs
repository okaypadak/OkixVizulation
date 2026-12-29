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
    vec3 col = vec3(0.006, 0.022, 0.015);
    vec2 g = abs(fract(p * 10.0 - 0.5) - 0.5);
    float grid = 1.0 - smoothstep(0.0, 0.022, min(g.x, g.y));
    col += vec3(0.04, 0.34, 0.22) * grid * 0.32;

    // Crosshair axes
    col += vec3(0.08, 0.55, 0.36) * exp(-min(abs(p.x), abs(p.y)) * 180.0) * 0.35;

    // Subtle CRT scanlines
    float scan = 0.90 + 0.10 * sin(gl_FragCoord.y * 1.6);

    // True Stereo XY Oscilloscope (L -> X, R -> Y) + Lissajous Harmonic Knot
    float minD = 999.0;
    float minD2 = 999.0;
    float minXY = 999.0;
    for (int i = 0; i < 64; i++) {
        float fi = float(i) / 64.0;
        float ang = fi * 6.28318;
        vec3 wSample = texture2D(u_fft, vec2(fi, 0.75)).rgb * 2.0 - 1.0;
        float wf = wSample.r;
        float wl = wSample.g;
        float wr = wSample.b;

        // Pure stereo XY goniometer trace
        vec2 xy = vec2(wl, wr) * 0.38;
        minXY = min(minXY, length(p - xy));

        float amp = 0.30 + u_bass * 0.10 + wf * 0.14;
        vec2 kp = vec2(
            sin(ang * 3.0 + u_time * 0.55) * amp,
            cos(ang * 4.0 - u_time * 0.42) * amp * 0.82
        );
        vec2 kp2 = vec2(
            sin(ang * 2.0 - u_time * 0.35) * amp * 0.62,
            cos(ang * 3.0 + u_time * 0.62) * amp * 0.62
        );
        minD = min(minD, length(p - kp));
        minD2 = min(minD2, length(p - kp2));
    }

    vec3 ph1 = vec3(0.14, 1.0, 0.62);
    vec3 ph2 = vec3(0.12, 0.88, 1.0);
    vec3 phXY = vec3(0.45, 1.0, 0.78);
    col += ph1 * (0.0046 / (minD + 0.004)) * (0.85 + u_beat * 0.35);
    col += ph2 * (0.0032 / (minD2 + 0.005)) * (0.55 + u_treble * 0.35);
    col += phXY * (0.0042 / (minXY + 0.0038)) * (0.95 + u_energy * 0.45);

    col *= scan * smoothstep(1.12, 0.25, length(p));
    col = col / (col + vec3(0.94));
    gl_FragColor = vec4(pow(max(col, vec3(0.0)), vec3(0.88)), 1.0);
}
"#;
