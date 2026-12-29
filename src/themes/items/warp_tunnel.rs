use crate::themes::{ThemeCategory, VisualizerTheme};

pub struct WarpTunnelTheme;

impl VisualizerTheme for WarpTunnelTheme {
    fn id(&self) -> &'static str {
        "warp_tunnel"
    }

    fn name(&self) -> &'static str {
        "Warp Tunnel"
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

vec3 palette(float t) {
    return 0.5 + 0.5 * cos(6.28318 * (t + vec3(0.0, 0.33, 0.67)));
}

void main() {
    vec2 p = (gl_FragCoord.xy - 0.5 * u_res) / min(u_res.x, u_res.y);
    float r = length(p) + 0.0001;
    float a = atan(p.y, p.x);

    // Infinite polar warp tunnel coordinates (calm hypnotic glide)
    float speed = u_time * (0.42 + u_energy * 0.38) + u_beat * 0.08;
    float z = 0.55 / r + speed;
    float twist = a + z * 0.24 + sin(u_time * 0.16) * 0.35;

    float spec = texture2D(u_fft, vec2(fract(abs(a) / 3.14159), 0.25)).r;
    float ring = abs(fract(z * 1.8) - 0.5);
    float spoke = abs(fract(twist * 1.90986) - 0.5);

    float ringGlow = 0.032 / (ring + 0.025);
    float spokeGlow = 0.024 / (spoke + 0.028);

    vec3 c1 = palette(z * 0.16 + u_time * 0.06);
    vec3 col = vec3(0.015, 0.012, 0.035);
    col += c1 * (ringGlow * (0.55 + spec * 0.9) + spokeGlow * 0.28);

    // Depth fade into glowing white-violet hyperspace core
    float depthFade = smoothstep(0.0, 0.32, r);
    col *= depthFade;
    col += palette(u_time * 0.08 + 0.2) * exp(-r * 6.5) * (0.85 + u_beat * 0.85);

    col = col / (col + vec3(0.95));
    gl_FragColor = vec4(pow(max(col, vec3(0.0)), vec3(0.86)), 1.0);
}
"#;