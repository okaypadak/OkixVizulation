use crate::themes::{ThemeCategory, VisualizerTheme};

pub struct SynthwaveGridTheme;

impl VisualizerTheme for SynthwaveGridTheme {
    fn id(&self) -> &'static str {
        "synthwave_grid"
    }

    fn name(&self) -> &'static str {
        "Synthwave Grid"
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

float ridge(float x, float seed) {
    float v = noise(vec2(x * 1.8 + seed, seed)) * 0.65
            + noise(vec2(x * 4.2 + seed * 2.1, seed)) * 0.25
            + noise(vec2(x * 9.0 + seed * 3.7, seed)) * 0.10;
    return pow(max(v, 0.0), 1.35);
}

void main() {
    vec2 p = (gl_FragCoord.xy - 0.5 * u_res) / u_res.y;
    float horizon = 0.015 + u_bass * 0.014;
    vec3 col = vec3(0.02, 0.01, 0.05);

    if (p.y > horizon) {
        float skyT = clamp((p.y - horizon) * 1.85, 0.0, 1.0);

        // Rich twilight outrun sky gradient: deep midnight -> violet -> hot magenta/peach horizon
        vec3 skyTop = vec3(0.015, 0.012, 0.058);
        vec3 skyMid = vec3(0.18, 0.035, 0.29);
        vec3 skyLow = vec3(0.72, 0.11, 0.42);
        col = mix(skyLow, skyMid, smoothstep(0.0, 0.36, skyT));
        col = mix(col, skyTop, smoothstep(0.28, 0.92, skyT));

        // Subtle crisp starfield in upper sky
        vec2 sg = p * 42.0;
        vec2 sid = floor(sg);
        vec2 sf = fract(sg) - 0.5;
        float sh = hash(sid);
        if (sh > 0.945 && skyT > 0.18) {
            float tw = 0.5 + 0.5 * sin(u_time * 2.2 + sh * 50.0);
            col += vec3(0.85, 0.92, 1.0) * smoothstep(0.13, 0.0, length(sf)) * tw * skyT * (0.45 + u_treble * 0.5);
        }

        // Breathtaking outrun sunset sun with atmospheric corona & crisp scanline bands
        vec2 sunPos = vec2(0.0, horizon + 0.19);
        float sunR = 0.215 + u_bass * 0.016 + u_beat * 0.01;
        float sd = length(p - sunPos);

        // Soft layered corona glow
        col += vec3(1.0, 0.32, 0.55) * exp(-sd * 4.5) * (0.58 + u_bass * 0.24 + u_beat * 0.18);
        col += vec3(1.0, 0.68, 0.28) * exp(-sd * 9.0) * 0.35;

        // Smooth anti-aliased sun disc
        float disc = smoothstep(sunR + 0.004, sunR - 0.004, sd);
        if (disc > 0.001) {
            float st = clamp((p.y - (sunPos.y - sunR)) / (sunR * 2.0), 0.0, 1.0);
            vec3 sunLow = vec3(1.0, 0.12, 0.52);
            vec3 sunMid = vec3(1.0, 0.45, 0.16);
            vec3 sunTop = vec3(1.0, 0.94, 0.38);
            vec3 sunCol = mix(sunLow, sunMid, smoothstep(0.0, 0.52, st));
            sunCol = mix(sunCol, sunTop, smoothstep(0.42, 0.95, st));

            // Classic retro horizontal cutouts (wider near bottom, vanishing near top)
            float stripeFreq = 14.0;
            float stripePhase = fract(st * stripeFreq);
            float gap = (1.0 - smoothstep(0.0, 0.62, st)) * 0.48;
            float stripe = st > 0.58 ? 1.0 : smoothstep(gap - 0.03, gap + 0.03, stripePhase);

            col = mix(col, sunCol, disc * stripe);
        }

        // Far misty mountain range
        float audioFar = texture2D(u_fft, vec2(clamp(abs(p.x) * 0.72, 0.0, 1.0), 0.25)).r;
        float farH = horizon + 0.03 + ridge(p.x * 0.95, 1.7) * (0.14 + audioFar * 0.08) * smoothstep(0.05, 0.42, abs(p.x));
        if (p.y < farH) {
            col = mix(vec3(0.08, 0.025, 0.16), col, 0.22);
        }
        col += vec3(0.95, 0.24, 0.72) * exp(-abs(p.y - farH) * 110.0) * 0.52;

        // Near dark obsidian mountain range with electric magenta/cyan rim glow
        float valley = smoothstep(0.18, 0.72, abs(p.x));
        float nearH = horizon + (ridge(p.x * 1.45, 5.4) * 0.22 * valley + 0.012);
        nearH += audioFar * 0.055 * valley;
        if (p.y < nearH) {
            col = vec3(0.022, 0.01, 0.048);
        }
        vec3 rimCol = mix(vec3(1.0, 0.18, 0.68), vec3(0.14, 0.92, 1.0), valley * 0.55);
        col += rimCol * exp(-abs(p.y - nearH) * 120.0) * (0.85 + u_beat * 0.25);
    } else {
        // Infinite calm perspective outrun highway / grid floor
        float dy = max(horizon - p.y, 0.002);
        float z = 0.36 / (dy + 0.006);
        float x = p.x * z * 1.18;
        float speed = u_time * (1.25 + u_energy * 0.55);

        vec2 g = vec2(x, z + speed);
        vec2 cell = abs(fract(g - 0.5) - 0.5);

        // Smooth distance-adjusted anti-aliased grid lines (zero jagged horizon moire)
        float wLine = 0.032 + z * 0.009;
        float gx = 1.0 - smoothstep(0.0, wLine, cell.x);
        float gz = 1.0 - smoothstep(0.0, wLine * 1.08, cell.y);
        float line = max(gx, gz);
        float fog = exp(-z * 0.095);

        // Highlight glowing center lane slightly for highway feel
        float roadFade = smoothstep(0.0, 2.2, abs(x));
        vec3 gridCol = mix(vec3(0.10, 0.94, 1.0), vec3(1.0, 0.16, 0.72), roadFade);

        col = vec3(0.018, 0.008, 0.045);
        // Wet shimmering reflection of the sunset sun right down the center floor
        float refRipple = 0.85 + 0.15 * sin(z * 14.0 - u_time * 3.0 + p.x * 20.0);
        float sunRef = exp(-abs(p.x) * 4.6) * exp(-dy * 5.2) * refRipple;
        col += mix(vec3(1.0, 0.24, 0.58), vec3(1.0, 0.72, 0.26), 0.45) * sunRef * (0.48 + u_bass * 0.22);

        // Crisp neon grid + soft horizon magenta mist
        col += gridCol * line * fog * (1.25 + u_beat * 0.3);
        col += gridCol * fog * 0.055;
        col += vec3(0.88, 0.14, 0.58) * exp(-dy * 10.5) * (0.42 + u_bass * 0.24);
    }

    // Crisp luminous horizon laser line
    col += mix(vec3(0.32, 0.94, 1.0), vec3(1.0, 0.38, 0.76), 0.45)
        * exp(-abs(p.y - horizon) * 78.0) * (0.95 + u_beat * 0.32);

    // Subtle filmic vignette & soft tone map
    col *= smoothstep(1.38, 0.32, length(p * vec2(0.82, 1.05)));
    col = col / (col + vec3(0.94));
    gl_FragColor = vec4(pow(max(col, vec3(0.0)), vec3(0.88)), 1.0);
}
"#;
