use crate::themes::{ThemeCategory, VisualizerTheme};

pub struct PulseRingTheme;

impl VisualizerTheme for PulseRingTheme {
    fn id(&self) -> &'static str {
        "pulse_ring"
    }

    fn name(&self) -> &'static str {
        "Pulse Ring"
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

float hash(vec2 p) {
    return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453123);
}

vec3 palette(float t) {
    vec3 a = vec3(0.55, 0.45, 0.65);
    vec3 b = vec3(0.45, 0.45, 0.35);
    vec3 c = vec3(1.0, 1.0, 1.0);
    vec3 d = vec3(0.00, 0.33, 0.67);
    return a + b * cos(6.28318 * (c * t + d));
}

void main() {
    vec2 p = (gl_FragCoord.xy - 0.5 * u_res) / min(u_res.x, u_res.y);
    float r = length(p);
    float a = atan(p.y, p.x);
    float sym = abs(a) / 3.14159265;

    float spec = texture2D(u_fft, vec2(sym, 0.25)).r;
    float wave = texture2D(u_fft, vec2(sym, 0.75)).r * 2.0 - 1.0;

    float baseR = 0.23 + u_bass * 0.055 + u_beat * 0.032;
    float ringDist = abs(r - baseR);

    // Rich deep cosmic backdrop with soft central energy aura
    vec3 bg = vec3(0.025, 0.022, 0.055);
    vec3 auraCol = palette(u_time * 0.05 + u_beat * 0.12);
    bg += auraCol * exp(-r * 3.0) * (0.38 + u_bass * 0.42 + u_beat * 0.25);

    vec3 col = bg;

    // Silky exponential neon ring glow
    float ringGlow = 0.009 / (ringDist + 0.007);
    col += mix(vec3(0.08, 0.92, 1.0), vec3(1.0, 0.18, 0.72), sym) * ringGlow * (0.75 + u_energy * 0.5);

    // Smooth radial spectrum aura + glowing spikes
    float sector = fract(sym * 48.0);
    float barMask = smoothstep(0.18, 0.38, sector) * smoothstep(0.86, 0.66, sector);
    float barLen = baseR + 0.015 + spec * 0.26;
    if (r > baseR && r < barLen + 0.06) {
        float t = clamp((r - baseR) / max(barLen - baseR, 0.001), 0.0, 1.0);
        float tipFade = smoothstep(barLen + 0.018, barLen - 0.01, r);
        vec3 barCol = mix(vec3(0.08, 0.92, 1.0), vec3(1.0, 0.22, 0.72), t);
        col += barCol * barMask * tipFade * (1.25 + u_beat * 0.4);
        // soft bloom spill
        col += barCol * tipFade * 0.18;
    }

    // Inner audio waveform ring
    float waveR = baseR * 0.76 + wave * 0.065;
    float waveGlow = 0.004 / (abs(r - waveR) + 0.004);
    col += vec3(0.25, 0.98, 1.0) * waveGlow * 0.7;

    // Subtle floating bokeh stardust
    for (int i = 0; i < 14; i++) {
        float fi = float(i);
        float ang = fi * 0.4488 + u_time * (0.08 + fract(fi * 0.37) * 0.12);
        float rad = fract(fi * 0.21 + u_time * 0.04) * 0.65 + 0.12;
        vec2 sp = vec2(cos(ang), sin(ang)) * rad;
        float d = length(p - sp);
        col += auraCol * (0.0016 / (d * d + 0.0005)) * (0.12 + u_treble * 0.25);
    }

    // Filmic vignette & soft tone mapping
    col *= smoothstep(1.25, 0.32, r);
    col = col / (col + vec3(0.95));
    col = pow(max(col, vec3(0.0)), vec3(0.88));
    gl_FragColor = vec4(col, 1.0);
}
"#;