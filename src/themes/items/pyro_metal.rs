use crate::themes::{ThemeCategory, VisualizerTheme};

pub struct PyroMetalTheme;

impl VisualizerTheme for PyroMetalTheme {
    fn id(&self) -> &'static str {
        "pyro_metal"
    }

    fn name(&self) -> &'static str {
        "Eclipse"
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

float fbm(vec2 p) {
    float v = 0.0;
    float a = 0.5;
    for (int i = 0; i < 4; i++) {
        v += a * noise(p);
        p *= 2.02;
        a *= 0.5;
    }
    return v;
}

void main() {
    vec2 p = (gl_FragCoord.xy - 0.5 * u_res) / min(u_res.x, u_res.y);
    float r = length(p);
    float a = atan(p.y, p.x);
    float sym = abs(a) / 3.14159265;

    float spec = texture2D(u_fft, vec2(sym, 0.25)).r;
    float eclipseR = 0.24 + u_bass * 0.03 + u_beat * 0.015;

    // Deep volcanic obsidian atmosphere
    vec3 col = vec3(0.014, 0.01, 0.012);
    float mist = fbm(p * 2.2 + vec2(u_time * 0.05, -u_time * 0.06));
    col += vec3(0.16, 0.025, 0.018) * mist * exp(-r * 1.4) * (0.45 + u_bass * 0.45);

    // Slow, menacing molten solar eclipse corona reacting to bass & spectrum
    float angWarp = a * 3.0 + u_time * 0.22;
    float coronaNoise = fbm(vec2(cos(angWarp), sin(angWarp)) * 2.1 + r * 3.2 - u_time * 0.18);
    float coronaDist = max(r - eclipseR, 0.0);
    float corona = exp(-coronaDist * (6.2 - spec * 2.2 - u_bass * 1.4)) * (0.55 + coronaNoise * 0.95);

    vec3 crimson = vec3(0.75, 0.06, 0.03);
    vec3 amber = vec3(1.0, 0.36, 0.08);
    vec3 coreHot = vec3(1.0, 0.82, 0.52);

    vec3 coronaCol = mix(crimson, amber, clamp(corona * 0.9, 0.0, 1.0));
    coronaCol = mix(coronaCol, coreHot, smoothstep(0.65, 1.25, corona + u_beat * 0.25));
    col += coronaCol * corona * (0.85 + u_energy * 0.45 + u_beat * 0.22);

    // Razor-clean glowing molten diamond rim around the dark monolith
    float rim = 0.0055 / (abs(r - eclipseR) + 0.005);
    col += mix(amber, coreHot, 0.5 + 0.5 * sin(a * 2.0 + u_time * 0.25)) * rim * (0.75 + u_bass * 0.45);

    // Subtle slow drifting glowing ash / embers
    for (int i = 0; i < 20; i++) {
        float fi = float(i);
        float ex = (hash(vec2(fi, 2.3)) - 0.5) * 1.8 + sin(u_time * 0.4 + fi) * 0.06;
        float ey = fract(hash(vec2(fi, 6.7)) + u_time * (0.04 + hash(vec2(fi, 9.1)) * 0.05)) * 1.4 - 0.7;
        float d = length(p - vec2(ex, ey));
        col += vec3(1.0, 0.42, 0.14) * (0.0009 / (d * d + 0.00025)) * (0.35 + u_treble * 0.5);
    }

    // Pitch-black solid obsidian disc in center (heavy rock/metal monolith feel)
    float voidMask = smoothstep(eclipseR - 0.004, eclipseR + 0.014, r);
    col *= voidMask;

    // Gentle vignette & cinematic tone map
    col *= smoothstep(1.35, 0.25, r);
    col = col / (col + vec3(0.94));
    gl_FragColor = vec4(pow(max(col, vec3(0.0)), vec3(0.88)), 1.0);
}
"#;
