use crate::themes::{ThemeCategory, VisualizerTheme};

pub struct BlackHoleTheme;

impl VisualizerTheme for BlackHoleTheme {
    fn id(&self) -> &'static str {
        "black_hole"
    }

    fn name(&self) -> &'static str {
        "Black Hole"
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

void main() {
    vec2 p = (gl_FragCoord.xy - 0.5 * u_res) / min(u_res.x, u_res.y);
    float r = length(p);
    float a = atan(p.y, p.x);

    float horizonR = 0.165 + u_bass * 0.025 + u_beat * 0.014;
    vec3 col = vec3(0.008, 0.006, 0.018);

    // Deep space background stars subtly bent around event horizon
    vec2 lensP = p * (1.0 + 0.08 / (r * r + 0.04));
    vec2 sg = lensP * 32.0;
    vec2 sid = floor(sg);
    vec2 sf = fract(sg) - 0.5;
    float sh = hash(sid);
    if (sh > 0.94) {
        col += vec3(0.85, 0.92, 1.0) * smoothstep(0.14, 0.0, length(sf)) * (0.35 + u_treble * 0.5);
    }

    // Relativistic polar energy jets on strong beats
    float jet = exp(-abs(p.x) * 32.0) * exp(-max(abs(p.y) - horizonR, 0.0) * 3.5);
    col += vec3(0.32, 0.85, 1.0) * jet * (u_beat * 1.1 + u_bass * 0.45);

    // Tilted blazing accretion disk with Doppler brightening
    vec2 dp = vec2(p.x, p.y * 3.8);
    float dr = length(dp);
    float da = atan(dp.y, dp.x);
    float spec = texture2D(u_fft, vec2(clamp((dr - horizonR) * 1.8, 0.0, 1.0), 0.25)).r;
    float swirl = sin(da * 4.0 + dr * 22.0 - u_time * (0.85 + u_mid * 0.45)) * 0.5 + 0.5;
    float diskMask = exp(-abs(dr - (horizonR + 0.14)) * 7.5);
    float doppler = 0.65 + 0.55 * (p.x / (r + 0.15));
    vec3 diskCol = mix(vec3(1.0, 0.24, 0.52), vec3(1.0, 0.78, 0.28), smoothstep(0.0, 1.0, swirl));
    col += diskCol * diskMask * doppler * (0.9 + spec * 1.25 + u_beat * 0.45);

    // Gravitational lensing photon halo wrapping top & bottom of black hole
    float ringD = abs(r - (horizonR + 0.032));
    float haloGlow = 0.008 / (ringD + 0.007);
    col += mix(vec3(1.0, 0.65, 0.22), vec3(0.32, 0.88, 1.0), 0.5 + 0.5 * sin(a * 2.0 + u_time)) * haloGlow * 0.9;

    // Pitch-black event horizon void center
    float voidMask = smoothstep(horizonR, horizonR + 0.022, r);
    col *= voidMask;

    col = col / (col + vec3(0.95));
    gl_FragColor = vec4(pow(max(col, vec3(0.0)), vec3(0.86)), 1.0);
}
"#;