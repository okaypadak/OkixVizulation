use crate::themes::{ThemeCategory, VisualizerTheme};

pub struct AudioCoreTheme;

impl VisualizerTheme for AudioCoreTheme {
    fn id(&self) -> &'static str {
        "audio_core"
    }

    fn name(&self) -> &'static str {
        "Audio Core"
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

float mapSphere(vec3 p) {
    float r = 1.15 + u_bass * 0.35 + u_beat * 0.18;
    float disp = sin(p.x * 4.2 + u_time * 2.0) * sin(p.y * 4.2 - u_time * 1.7) * sin(p.z * 4.2 + u_time * 1.3);
    float spec = texture2D(u_fft, vec2(clamp(abs(p.y) * 0.5 + 0.1, 0.0, 1.0), 0.25)).r;
    return length(p) - (r + disp * (0.08 + u_mid * 0.22 + spec * 0.28));
}

void main() {
    vec2 p = (gl_FragCoord.xy - 0.5 * u_res) / u_res.y;
    vec3 ro = vec3(0.0, 0.0, 4.2);
    vec3 rd = normalize(vec3(p, -1.6));

    vec3 col = vec3(0.02, 0.018, 0.055);
    col += vec3(0.25, 0.15, 0.55) * exp(-length(p) * 2.8) * (0.6 + u_bass * 0.6);

    float t = 0.0;
    float glow = 0.0;
    bool hit = false;
    for (int i = 0; i < 48; i++) {
        vec3 pos = ro + rd * t;
        float d = mapSphere(pos);
        glow += exp(-abs(d) * 7.0) * 0.032;
        if (d < 0.008) {
            hit = true;
            break;
        }
        if (t > 8.5) break;
        t += d * 0.72;
    }

    vec3 rimCol = mix(vec3(0.12, 0.92, 1.0), vec3(1.0, 0.22, 0.76), 0.5 + 0.5 * sin(u_time * 0.7));
    if (hit) {
        vec3 pos = ro + rd * t;
        vec2 e = vec2(0.01, 0.0);
        vec3 n = normalize(vec3(
            mapSphere(pos + e.xyy) - mapSphere(pos - e.xyy),
            mapSphere(pos + e.yxy) - mapSphere(pos - e.yxy),
            mapSphere(pos + e.yyx) - mapSphere(pos - e.yyx)
        ));
        float fres = pow(1.0 - max(dot(n, -rd), 0.0), 2.8);
        float diff = max(dot(n, normalize(vec3(0.6, 0.8, 0.9))), 0.0);
        col = vec3(0.04, 0.05, 0.12) + rimCol * (fres * 1.65 + diff * 0.35);
    }
    col += rimCol * glow * (0.85 + u_energy * 0.7 + u_beat * 0.45);

    // Orbiting glowing plasma rings
    for (int r = 0; r < 2; r++) {
        float rf = float(r);
        float tilt = 0.45 + rf * 0.55;
        float ang = u_time * (0.45 + rf * 0.35);
        vec2 rp = vec2(p.x * cos(ang) - p.y * sin(ang), p.x * sin(ang) + p.y * cos(ang));
        rp.y /= tilt;
        float rd2 = abs(length(rp) - (0.42 + rf * 0.11 + u_bass * 0.05));
        col += mix(vec3(0.18, 0.96, 1.0), vec3(1.0, 0.28, 0.82), rf) * (0.004 / (rd2 + 0.004)) * 0.55;
    }

    col = col / (col + vec3(0.95));
    gl_FragColor = vec4(pow(max(col, vec3(0.0)), vec3(0.88)), 1.0);
}
"#;