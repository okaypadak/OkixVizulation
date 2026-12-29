use crate::themes::{ThemeCategory, VisualizerTheme};

pub struct MandalaTheme;

impl VisualizerTheme for MandalaTheme {
    fn id(&self) -> &'static str {
        "mandala"
    }

    fn name(&self) -> &'static str {
        "Mandala"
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
    vec2 p = (gl_FragCoord.xy - 0.5 * u_res) / min(u_res.x, u_res.y);
    float zoom = 1.0 / (1.0 + u_bass * 0.28 + u_beat * 0.22);
    p *= 2.2 * zoom;

    vec3 col = vec3(0.018, 0.012, 0.042);

    // Kaleidoscopic MilkDrop-grade iterative polar fold
    for (int i = 0; i < 4; i++) {
        float fi = float(i);
        float ang = atan(p.y, p.x) + u_time * (0.055 + fi * 0.022) * (mod(fi, 2.0) < 1.0 ? 1.0 : -1.0);
        float r = length(p);
        float seg = 6.28318 / 8.0;
        ang = abs(mod(ang + seg * 0.5, seg) - seg * 0.5);
        vec2 fp = vec2(cos(ang), sin(ang)) * r;

        float spec = texture2D(u_fft, vec2(fract(r * 0.35 + fi * 0.2), 0.25)).r;
        fp = abs(fp * 1.38 - vec2(0.55 + u_mid * 0.18, 0.25));

        float d = length(fp) - (0.34 + spec * 0.24);
        d = sin(d * 10.0 + u_time * 0.55 + fi * 2.0) / 10.0;
        d = abs(d);

        float glow = 0.016 / (d + 0.014);
        vec3 c = palette(r * 0.32 + fi * 0.22 + u_time * 0.06 + u_beat * 0.1);
        col += c * glow * (0.28 + spec * 0.35);

        p = fp;
    }

    col *= smoothstep(1.35, 0.18, length((gl_FragCoord.xy - 0.5 * u_res) / min(u_res.x, u_res.y)));
    col = col / (col + vec3(1.1));
    gl_FragColor = vec4(pow(max(col, vec3(0.0)), vec3(0.86)), 1.0);
}
"#;