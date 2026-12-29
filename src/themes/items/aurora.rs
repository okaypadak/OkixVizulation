use crate::themes::{ThemeCategory, VisualizerTheme};

pub struct AuroraTheme;

impl VisualizerTheme for AuroraTheme {
    fn id(&self) -> &'static str {
        "aurora"
    }

    fn name(&self) -> &'static str {
        "Aurora"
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
        p *= 2.03;
        a *= 0.5;
    }
    return v;
}

void main() {
    vec2 q = gl_FragCoord.xy / u_res;
    float spec = texture2D(u_fft, vec2(q.x, 0.25)).r;

    // Deep arctic night sky gradient
    vec3 col = mix(vec3(0.015, 0.028, 0.06), vec3(0.01, 0.012, 0.03), smoothstep(0.1, 0.95, q.y));

    // Twinkling stars
    vec2 sg = q * vec2(85.0, 50.0);
    vec2 sid = floor(sg);
    vec2 sf = fract(sg) - 0.5;
    float sh = hash(sid);
    if (sh > 0.95 && q.y > 0.25) {
        float tw = 0.4 + 0.6 * sin(u_time * 3.0 + sh * 40.0);
        col += vec3(0.85, 0.94, 1.0) * smoothstep(0.16, 0.0, length(sf)) * tw * (0.45 + u_treble * 0.55);
    }

    // Layered volumetric northern lights curtains
    for (int i = 0; i < 3; i++) {
        float fi = float(i);
        float t = u_time * (0.14 + fi * 0.05) + fi * 1.7;
        float n = fbm(vec2(q.x * (3.2 + fi * 1.1) + t, fi * 3.1));
        float waveY = 0.36 + fi * 0.09 + sin(q.x * 4.5 + t * 2.2) * 0.07 + (n - 0.5) * 0.14;
        float dy = q.y - waveY;
        float curtain = exp(-max(-dy, 0.0) * 18.0) * exp(-max(dy, 0.0) * (3.2 - spec * 1.4));
        float rays = 0.55 + 0.45 * sin(q.x * 48.0 + n * 8.0 + t * 3.0);

        vec3 c1 = vec3(0.08, 0.96, 0.64);
        vec3 c2 = vec3(0.12, 0.78, 1.0);
        vec3 c3 = vec3(0.68, 0.22, 0.96);
        vec3 aCol = mix(c1, c2, clamp(dy * 3.2 + fi * 0.25, 0.0, 1.0));
        aCol = mix(aCol, c3, smoothstep(0.15, 0.45, dy));

        col += aCol * curtain * rays * (0.55 + spec * 0.95 + u_energy * 0.35);
    }

    // Subtle dark mountain silhouette along bottom
    float mtn = 0.09 + fbm(vec2(q.x * 5.0 + 1.2, 0.5)) * 0.12;
    col *= smoothstep(mtn - 0.008, mtn + 0.012, q.y);

    col = col / (col + vec3(0.92));
    gl_FragColor = vec4(pow(max(col, vec3(0.0)), vec3(0.88)), 1.0);
}
"#;