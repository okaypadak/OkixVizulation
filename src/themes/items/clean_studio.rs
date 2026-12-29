use crate::themes::{ThemeCategory, VisualizerTheme};

pub struct CleanStudioTheme;

impl VisualizerTheme for CleanStudioTheme {
    fn id(&self) -> &'static str {
        "clean_studio"
    }

    fn name(&self) -> &'static str {
        "Clean Studio"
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

void main() {
    vec2 q = gl_FragCoord.xy / u_res;
    vec2 p = q - 0.5;

    // Minimalist frosted obsidian studio background
    vec3 col = vec3(0.042, 0.046, 0.062);
    col += vec3(0.12, 0.16, 0.24) * exp(-length(p) * 2.8) * (0.55 + u_bass * 0.5);

    // Symmetrical rounded pill spectrum bars
    float xSym = abs(q.x - 0.5) * 2.0;
    float xIn = smoothstep(0.88, 0.80, xSym);
    float spec = texture2D(u_fft, vec2(clamp(xSym * 0.92, 0.0, 1.0), 0.25)).r;
    float wave = texture2D(u_fft, vec2(q.x, 0.75)).r * 2.0 - 1.0;

    float barCount = 46.0;
    float cell = fract(q.x * barCount);
    float cx = abs(cell - 0.5);
    float halfH = 0.014 + spec * 0.23 * (1.0 - xSym * 0.18);

    float dy = abs(q.y - 0.5);
    float pill = length(vec2(max(cx - 0.14, 0.0), max(dy - halfH, 0.0))) - 0.012;
    float barMask = smoothstep(0.008, -0.006, pill) * xIn;

    vec3 barCol = mix(vec3(0.75, 0.82, 0.92), vec3(1.0, 1.0, 1.0), spec);
    barCol = mix(barCol, vec3(0.32, 0.86, 1.0), smoothstep(0.55, 1.0, spec) * 0.6);

    col += barCol * barMask * 0.92;
    // Soft ambient bloom behind bars
    float softGlow = exp(-max(dy - halfH, 0.0) * 16.0) * xIn * spec;
    col += vec3(0.28, 0.78, 1.0) * softGlow * 0.22;

    // Fine glowing cyan waveform hairline
    float wfY = 0.5 + wave * 0.10 * sin(q.x * 3.14159265);
    float wfGlow = 0.0014 / (abs(q.y - wfY) + 0.0014);
    col += vec3(0.26, 0.88, 1.0) * wfGlow * 0.45 * xIn;

    col *= smoothstep(0.95, 0.25, length(p));
    col = col / (col + vec3(0.95));
    gl_FragColor = vec4(pow(max(col, vec3(0.0)), vec3(0.92)), 1.0);
}
"#;