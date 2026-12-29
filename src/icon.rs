use macroquad::miniquad::conf::Icon;

/// Generates a sleek procedural neon equalizer-ring icon in 16x16, 32x32, and 64x64 RGBA.
pub fn build_app_icon() -> Icon {
    let mut small = [0u8; 16 * 16 * 4];
    let mut medium = [0u8; 32 * 32 * 4];
    let mut big = [0u8; 64 * 64 * 4];

    fill_icon(&mut small, 16);
    fill_icon(&mut medium, 32);
    fill_icon(&mut big, 64);

    Icon { small, medium, big }
}

fn fill_icon(buf: &mut [u8], size: usize) {
    let fsize = size as f32;
    let bar_heights = [0.38_f32, 0.72, 0.94, 0.64, 0.44];

    for y in 0..size {
        for x in 0..size {
            let u = (x as f32 + 0.5) / fsize;
            let v = (y as f32 + 0.5) / fsize;
            let dx = u - 0.5;
            let dy = v - 0.5;
            let dist = (dx * dx + dy * dy).sqrt();

            // Rounded dark glass badge background.
            let corner = (dx.abs() - 0.32).max(0.0).powi(2) + (dy.abs() - 0.32).max(0.0).powi(2);
            let inside = dx.abs() <= 0.48 && dy.abs() <= 0.48 && corner <= 0.16 * 0.16;
            if !inside {
                continue;
            }

            let mut r = 10.0_f32;
            let mut g = 14.0_f32;
            let mut b = 28.0_f32;
            let a = 255.0_f32;

            // Subtle cyan-magenta outer halo ring.
            let ring_d = (dist - 0.41).abs();
            if ring_d < 0.055 {
                let glow = 1.0 - ring_d / 0.055;
                let mix = u.clamp(0.0, 1.0);
                r += (36.0 * (1.0 - mix) + 255.0 * mix) * glow * 0.85;
                g += (225.0 * (1.0 - mix) + 52.0 * mix) * glow * 0.85;
                b += (255.0 * (1.0 - mix) + 185.0 * mix) * glow * 0.85;
            }

            // 5 glowing neon equalizer bars centered in the icon.
            let margin = 0.22;
            let span = 1.0 - margin * 2.0;
            if u >= margin && u <= 1.0 - margin {
                let slot_f = ((u - margin) / span) * 5.0;
                let idx = (slot_f.floor() as usize).min(4);
                let in_slot = slot_f.fract();
                if in_slot >= 0.18 && in_slot <= 0.82 {
                    let bh = bar_heights[idx] * 0.56;
                    if dy.abs() <= bh * 0.5 {
                        let mix = idx as f32 / 4.0;
                        r = 25.0 * (1.0 - mix) + 255.0 * mix;
                        g = 235.0 * (1.0 - mix) + 60.0 * mix;
                        b = 255.0 * (1.0 - mix) + 195.0 * mix;
                    }
                }
            }

            let idx = (y * size + x) * 4;
            buf[idx] = r.clamp(0.0, 255.0) as u8;
            buf[idx + 1] = g.clamp(0.0, 255.0) as u8;
            buf[idx + 2] = b.clamp(0.0, 255.0) as u8;
            buf[idx + 3] = a as u8;
        }
    }
}
