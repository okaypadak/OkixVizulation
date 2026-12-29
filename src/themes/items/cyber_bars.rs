use crate::themes::{ThemeCategory, VisualizerTheme};

pub struct CyberBarsTheme;

impl VisualizerTheme for CyberBarsTheme {
    fn id(&self) -> &'static str {
        "cyber_bars"
    }

    fn name(&self) -> &'static str {
        "Cyber Bars"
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
    float aspect = u_res.x / u_res.y;
    vec2 p = vec2((q.x - 0.5) * aspect, q.y);

    float horizon = 0.30;
    float spec = texture2D(u_fft, vec2(q.x, 0.25)).r;
    float peak = texture2D(u_fft, vec2(q.x, 0.25)).g;

    vec3 bg = mix(vec3(0.03, 0.02, 0.08), vec3(0.09, 0.02, 0.14), smoothstep(0.0, 1.0, q.y));
    bg += vec3(0.95, 0.15, 0.62) * exp(-abs(q.y - horizon) * 6.0) * (0.35 + u_bass * 0.5 + u_beat * 0.25);

    float barCount = 56.0;
    float cell = fract(q.x * barCount);
    float barMask = smoothstep(0.14, 0.26, cell) * smoothstep(0.86, 0.74, cell);

    float dy = q.y - horizon;
    float isAbove = step(0.0, dy);
    float distY = abs(dy);

    float barH = spec * 0.56 + 0.015;
    float seg = fract(distY * 38.0);
    float segMask = smoothstep(0.18, 0.32, seg) * smoothstep(0.95, 0.80, seg);

    float inside = smoothstep(barH + 0.01, barH - 0.012, distY);
    float t = clamp(distY / 0.56, 0.0, 1.0);
    vec3 barCol = mix(vec3(0.05, 0.94, 1.0), vec3(0.55, 0.22, 1.0), smoothstep(0.0, 0.55, t));
    barCol = mix(barCol, vec3(1.0, 0.16, 0.68), smoothstep(0.45, 1.0, t));

    vec3 col = bg;
    if (isAbove > 0.5) {
        col += barCol * barMask * segMask * inside * 1.4;
        // Exponential bloom glow around active bars
        float bloom = exp(-max(distY - barH, 0.0) * 14.0) * inside;
        col += barCol * (0.14 + 0.24 * bloom);
        // Glowing peak cap
        float capD = abs(dy - (peak * 0.56 + 0.025));
        col += vec3(1.0, 0.94, 1.0) * barMask * smoothstep(0.008, 0.001, capD) * 1.4;
    } else {
        // Mirror wet floor reflection fading into dark
        float refFade = exp(-distY * 8.5) * 0.52;
        float ripple = sin(q.x * 75.0 + u_time * 3.0 + distY * 45.0) * 0.08 + 0.92;
        col += barCol * barMask * inside * refFade * ripple;
    }

    // Horizon neon laser line
    float hLine = 0.0022 / (abs(q.y - horizon) + 0.0022);
    col += vec3(0.25, 0.92, 1.0) * hLine * (0.65 + u_beat * 0.45);

    col *= smoothstep(1.35, 0.4, length(p - vec2(0.0, 0.45)));
    col = col / (col + vec3(0.95));
    gl_FragColor = vec4(pow(max(col, vec3(0.0)), vec3(0.9)), 1.0);
}
"#;