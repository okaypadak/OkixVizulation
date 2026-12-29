use crate::themes::{ThemeCategory, VisualizerTheme};

pub struct DubstepTheme;

impl VisualizerTheme for DubstepTheme {
    fn id(&self) -> &'static str {
        "dubstep"
    }

    fn name(&self) -> &'static str {
        "Dubstep"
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

// Compute the iconic DubstepGutter / Trap Nation explosive circular bass ring for a given channel offset.
float ringField(vec2 p, float chromaOffset) {
    float r = length(p);
    float a = atan(p.y, p.x);
    float sym = abs(a) / 3.14159265;

    float spec = texture2D(u_fft, vec2(clamp(sym + chromaOffset * 0.08, 0.0, 1.0), 0.25)).r;
    float wave = texture2D(u_fft, vec2(sym, 0.75)).r * 2.0 - 1.0;

    // Heavy bass wobble distortion around the perimeter (smooth, not dizzying)
    float wobble = sin(a * 6.0 + u_time * 2.2) * u_bass * 0.018 + wave * 0.028;
    float baseR = 0.20 + u_bass * 0.075 + u_beat * 0.055 + wobble;

    // Razor-sharp outer spikes radiating outward
    float sector = fract(sym * 52.0);
    float spikeMask = smoothstep(0.12, 0.34, sector) * smoothstep(0.88, 0.66, sector);
    float spikeLen = spec * (0.28 + u_bass * 0.14 + u_beat * 0.08);
    float outerBar = step(baseR, r) * smoothstep(baseR + spikeLen + 0.015, baseR + spikeLen - 0.012, r) * spikeMask;

    // Bright pressurized ring edge + inner core glow
    float edge = 0.0095 / (abs(r - baseR) + 0.0075);
    float innerRim = 0.0045 / (abs(r - baseR * 0.72) + 0.0045);

    return edge * 0.95 + outerBar * 1.45 + innerRim * 0.45;
}

void main() {
    vec2 p = (gl_FragCoord.xy - 0.5 * u_res) / min(u_res.x, u_res.y);

    // Controlled subwoofer punch shake on heavy kicks/drops
    float shakeAmt = u_beat * u_beat * 0.009 + max(u_bass - 0.55, 0.0) * 0.006;
    vec2 shake = vec2(
        sin(u_time * 18.0) * cos(u_time * 11.0),
        cos(u_time * 15.0) * sin(u_time * 9.0)
    ) * shakeAmt;
    p += shake;

    // Bass zoom punch
    p *= 1.0 / (1.0 + u_bass * 0.08 + u_beat * 0.06);
    float r = length(p);

    // Dark atmospheric dubstep backdrop with pulsing crimson/electric-cyan vignette aura
    vec3 col = vec3(0.015, 0.012, 0.028);
    col += mix(vec3(0.85, 0.08, 0.32), vec3(0.08, 0.58, 1.0), 0.5 + 0.5 * sin(u_time * 0.6))
        * exp(-r * 2.8) * (0.28 + u_bass * 0.55 + u_beat * 0.35);

    // RGB Chromatic Aberration (channel split intensifies violently on drops!)
    float split = 0.003 + u_beat * 0.022 + u_bass * 0.008;
    vec2 dir = normalize(p + vec2(0.0001));
    float rf = ringField(p + dir * split, 1.0);
    float gf = ringField(p, 0.0);
    float bf = ringField(p - dir * split, -1.0);

    vec3 ringCol = vec3(
        rf * 1.15 + gf * 0.15,
        gf * 0.92 + bf * 0.25,
        bf * 1.25 + rf * 0.22
    );
    col += ringCol;

    // Dark crisp center hub disc with pulsing inner energy logo-ring
    float hubR = 0.18 + u_bass * 0.065 + u_beat * 0.045;
    float hubMask = smoothstep(hubR, hubR - 0.015, r);
    vec3 hubCol = vec3(0.015, 0.01, 0.025);
    float innerWave = sin(r * 45.0 - u_time * 10.0) * 0.5 + 0.5;
    hubCol += vec3(0.18, 0.85, 1.0) * innerWave * exp(-r * 8.0) * (0.45 + u_mid * 0.55);
    col = mix(col, hubCol, hubMask * 0.78);

    // Expanding sonic shockwave rings blasting out on beat drops
    float swR = 0.18 + (1.0 - u_beat) * 0.62;
    float sw = exp(-abs(r - swR) * 38.0) * u_beat;
    col += vec3(0.45, 0.92, 1.0) * sw * 0.95;

    float swR2 = 0.14 + (1.0 - u_beat) * 0.38;
    float sw2 = exp(-abs(r - swR2) * 32.0) * u_beat;
    col += vec3(1.0, 0.22, 0.58) * sw2 * 0.65;

    // Flying explosive white/gold/cyan sparks blasting outward from the bass ring
    for (int i = 0; i < 32; i++) {
        float fi = float(i);
        float ang = fi * 2.39996 + u_time * 0.18;
        float speed = 0.35 + hash(vec2(fi, 3.1)) * 0.65;
        float t = fract(u_time * speed * (0.6 + u_energy * 0.8) + hash(vec2(fi, 7.7)));
        float rad = hubR + t * (0.58 + u_beat * 0.22);
        vec2 sp = vec2(cos(ang), sin(ang)) * rad;
        float d = length(p - sp);
        float fade = (1.0 - t) * (0.45 + u_treble * 0.75 + u_beat * 0.55);
        vec3 sc = mix(vec3(1.0, 0.88, 0.45), vec3(0.28, 0.95, 1.0), mod(fi, 2.0));
        col += sc * (0.0014 / (d * d + 0.00018)) * fade;
    }

    // Subtle dark edge vignette + punchy filmic tone map
    col *= smoothstep(1.32, 0.28, r);
    col = col / (col + vec3(0.92));
    gl_FragColor = vec4(pow(max(col, vec3(0.0)), vec3(0.86)), 1.0);
}
"#;
