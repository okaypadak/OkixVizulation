use crate::themes::{ThemeCategory, VisualizerTheme};

pub struct OrbitFieldTheme;

impl VisualizerTheme for OrbitFieldTheme {
    fn id(&self) -> &'static str {
        "orbit_field"
    }

    fn name(&self) -> &'static str {
        "Orbit Field"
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

float hash(vec2 p) {
    return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453123);
}

float noise(vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);
    vec2 u = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(hash(i + vec2(0.0, 0.0)), hash(i + vec2(1.0, 0.0)), u.x),
        mix(hash(i + vec2(0.0, 1.0)), hash(i + vec2(1.0, 1.0)), u.x),
        u.y
    );
}

void main() {
    vec2 p = (gl_FragCoord.xy - 0.5 * u_res) / min(u_res.x, u_res.y);
    float r = length(p);
    float a = atan(p.y, p.x);

    // Swirling logarithmic spiral galaxy arms
    float breathe = 1.0 + u_bass * 0.25 + u_beat * 0.14;
    float rs = r / breathe;
    float swirl = a + rs * 6.5 - u_time * (0.12 + u_mid * 0.08);
    float arm = pow(max(0.5 + 0.5 * cos(swirl * 3.0), 0.0), 2.4);
    float neb = noise(vec2(cos(swirl), sin(swirl)) * (rs * 4.5 + 1.0) + u_time * 0.1);
    float spec = texture2D(u_fft, vec2(clamp(rs * 0.9, 0.0, 1.0), 0.25)).r;

    vec3 coreCol = vec3(1.0, 0.86, 0.92);
    vec3 midCol = vec3(0.58, 0.24, 1.0);
    vec3 outerCol = vec3(0.08, 0.82, 1.0);

    vec3 col = vec3(0.012, 0.012, 0.032);
    col += mix(midCol, outerCol, clamp(rs * 1.4, 0.0, 1.0)) * arm * (0.4 + neb * 0.8 + spec * 0.9) * exp(-rs * 2.1);
    col += coreCol * exp(-rs * 7.5) * (1.35 + u_bass * 0.65 + u_beat * 0.4);

    // Crisp outer twinkling starfield
    vec2 sg = p * 36.0;
    vec2 sid = floor(sg);
    vec2 sf = fract(sg) - 0.5;
    float sh = hash(sid);
    if (sh > 0.92) {
        float tw = 0.4 + 0.6 * sin(u_time * 4.0 + sh * 40.0);
        col += vec3(0.85, 0.94, 1.0) * smoothstep(0.14, 0.0, length(sf)) * tw * (0.4 + u_treble * 0.65);
    }

    col = col / (col + vec3(0.95));
    gl_FragColor = vec4(pow(max(col, vec3(0.0)), vec3(0.88)), 1.0);
}
"#;