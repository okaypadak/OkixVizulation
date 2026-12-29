use crate::themes::{ThemeCategory, VisualizerTheme};

pub struct FerrofluidTheme;

impl VisualizerTheme for FerrofluidTheme {
    fn id(&self) -> &'static str {
        "ferrofluid"
    }

    fn name(&self) -> &'static str {
        "Ferrofluid"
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

float mapFerro(vec3 p) {
    float r = 0.92 + u_bass * 0.22 + u_beat * 0.12;
    vec3 d = normalize(p + vec3(0.0001));
    float spikes = sin(d.x * 9.0 + u_time * 1.8) * sin(d.y * 9.0 - u_time * 1.5) * sin(d.z * 9.0 + u_time * 1.2);
    spikes = pow(max(abs(spikes), 0.0), 1.6);
    float spec = texture2D(u_fft, vec2(clamp(abs(d.y) * 0.8 + 0.05, 0.0, 1.0), 0.25)).r;
    return length(p) - (r + spikes * (0.28 + u_bass * 0.55 + spec * 0.48));
}

void main() {
    vec2 p = (gl_FragCoord.xy - 0.5 * u_res) / min(u_res.x, u_res.y);
    vec3 ro = vec3(0.0, 0.0, 3.6);
    vec3 rd = normalize(vec3(p, -1.55));

    // Dark brushed studio backdrop with subtle rim light
    vec3 col = vec3(0.025, 0.028, 0.042);
    col += vec3(0.08, 0.35, 0.52) * exp(-length(p - vec2(-0.4, 0.3)) * 2.4) * 0.45;
    col += vec3(0.55, 0.10, 0.38) * exp(-length(p - vec2(0.4, -0.3)) * 2.4) * 0.4;

    float t = 0.0;
    bool hit = false;
    for (int i = 0; i < 52; i++) {
        vec3 pos = ro + rd * t;
        float d = mapFerro(pos);
        if (d < 0.007) {
            hit = true;
            break;
        }
        if (t > 7.5) break;
        t += d * 0.58;
    }

    if (hit) {
        vec3 pos = ro + rd * t;
        vec2 e = vec2(0.008, 0.0);
        vec3 n = normalize(vec3(
            mapFerro(pos + e.xyy) - mapFerro(pos - e.xyy),
            mapFerro(pos + e.yxy) - mapFerro(pos - e.yxy),
            mapFerro(pos + e.yyx) - mapFerro(pos - e.yyx)
        ));
        vec3 v = -rd;
        float fres = pow(1.0 - max(dot(n, v), 0.0), 3.0);
        vec3 l1 = normalize(vec3(-0.8, 0.7, 0.6));
        vec3 l2 = normalize(vec3(0.9, -0.4, 0.5));
        float spec1 = pow(max(dot(reflect(-l1, n), v), 0.0), 28.0);
        float spec2 = pow(max(dot(reflect(-l2, n), v), 0.0), 28.0);

        col = vec3(0.04, 0.045, 0.06);
        col += vec3(0.18, 0.90, 1.0) * (spec1 * 1.8 + fres * 0.65 * max(n.y + 0.4, 0.0));
        col += vec3(1.0, 0.18, 0.68) * (spec2 * 1.8 + fres * 0.65 * max(-n.x + 0.4, 0.0));
    }

    col = col / (col + vec3(0.95));
    gl_FragColor = vec4(pow(max(col, vec3(0.0)), vec3(0.88)), 1.0);
}
"#;