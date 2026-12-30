//! Minimal renderer adapter boundary and deterministic HDR RGBA8 software rasterizer.
//!
//! Per ADR-001, the Bevy + `bevy_hanabi` GPU adapter implements `RendererBackend`
//! when executed on Fedora Linux + RTX 4060 Ti.

use viz_contract::ToneMapping;
use viz_package::ValidatedPackage;
use viz_runtime::DesiredState;

#[derive(Debug, Clone, Copy)]
pub struct RenderConfig {
    pub width: u32,
    pub height: u32,
}

pub trait RendererBackend {
    fn load_scene(&mut self, package: &ValidatedPackage) -> Result<(), String>;
    fn apply_frame(&mut self, state: &DesiredState);
    fn resize(&mut self, config: RenderConfig);
    fn render_frame(&mut self) -> Result<(), String>;
    fn render_rgba(&mut self, _out: &mut [u8]) -> Result<(), String> {
        self.render_frame()
    }
    fn unload(&mut self);
}

#[derive(Debug, Clone)]
struct Particle {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    age: f32,
    life: f32,
}

#[derive(Debug, Clone)]
struct RingEmitter {
    id: String,
    radius: f32,
    capacity: usize,
    spawn_rate: f32,
    base_spawn_rate: f32,
    lifetime: f32,
    speed: f32,
    size: f32,
    color: [f32; 3],
    spawn_accum: f32,
    particles: Vec<Particle>,
    rng_state: u64,
}

impl RingEmitter {
    fn next_rand(&mut self) -> f32 {
        // Simple deterministic xorshift64*
        let mut x = self.rng_state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rng_state = x;
        ((x.wrapping_mul(0x2545_F491_4F6C_DD1D)) >> 40) as f32 / (1u64 << 24) as f32
    }

    fn step(&mut self, dt: f32) {
        let mut i = 0usize;
        while i < self.particles.len() {
            let p = &mut self.particles[i];
            p.age += dt;
            if p.age >= p.life {
                self.particles.swap_remove(i);
            } else {
                p.x += p.vx * dt;
                p.y += p.vy * dt;
                i += 1;
            }
        }
        self.spawn_accum += self.spawn_rate.max(0.0) * dt;
        let to_spawn = self.spawn_accum.floor() as usize;
        self.spawn_accum -= to_spawn as f32;
        for _ in 0..to_spawn {
            if self.particles.len() >= self.capacity {
                break;
            }
            let angle = self.next_rand() * std::f32::consts::TAU;
            let cos = angle.cos();
            let sin = angle.sin();
            let jitter = 0.8 + 0.4 * self.next_rand();
            self.particles.push(Particle {
                x: cos * self.radius,
                y: sin * self.radius,
                vx: cos * self.speed * jitter,
                vy: sin * self.speed * jitter,
                age: 0.0,
                life: self.lifetime.max(0.05),
            });
        }
    }
}

fn aces_fitted(x: f32) -> f32 {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    ((x * (a * x + b)) / (x * (c * x + d) + e)).clamp(0.0, 1.0)
}

fn linear_to_srgb_u8(v: f32) -> u8 {
    let c = v.clamp(0.0, 1.0);
    let s = if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0).round().clamp(0.0, 255.0) as u8
}

/// Deterministic HDR -> additive ring particles -> bloom -> tone map -> sRGB software rasterizer.
#[derive(Debug, Default)]
pub struct HeadlessBackend {
    pub loaded_id: Option<String>,
    pub config: Option<RenderConfig>,
    pub frames_rendered: u64,
    pub last_node_count: usize,
    background_linear: [f32; 3],
    exposure_mult: f32,
    tone_mapping: Option<ToneMapping>,
    bloom_enabled: bool,
    bloom_intensity: f32,
    core_scale: f32,
    core_emission: f32,
    core_rotation: f32,
    core_offset: [f32; 2],
    light_intensity: f32,
    last_time: f64,
    emitters: Vec<RingEmitter>,
    hdr_buf: Vec<[f32; 3]>,
}

impl HeadlessBackend {
    fn reset_particles(&mut self) {
        for e in &mut self.emitters {
            e.particles.clear();
            e.spawn_accum = 0.0;
        }
    }
}

impl RendererBackend for HeadlessBackend {
    fn load_scene(&mut self, package: &ValidatedPackage) -> Result<(), String> {
        let m = &package.manifest;
        self.loaded_id = Some(m.id.clone());
        self.frames_rendered = 0;
        self.background_linear = m.render.background_linear;
        self.exposure_mult = 2.0_f32.powf(m.render.exposure_ev);
        self.tone_mapping = Some(m.render.tone_mapping);
        self.bloom_enabled = m.render.bloom.enabled;
        self.bloom_intensity = m.render.bloom.intensity;
        self.core_scale = 1.0;
        self.core_emission = 1.0;
        self.core_rotation = 0.0;
        self.core_offset = [0.0, 0.0];
        self.light_intensity = 1.0;
        self.last_time = 0.0;

        self.emitters.clear();
        let base_seed = (m.controls.seed as u64).max(1);
        for (idx, eff) in m.effects.iter().enumerate() {
            if eff.effect_type == "particle.ring@1" {
                let p = &eff.params;
                let col = p
                    .get("colorLinear")
                    .and_then(|v| v.as_array())
                    .map(|a| {
                        [
                            a.first().and_then(|v| v.as_f64()).unwrap_or(0.05) as f32,
                            a.get(1).and_then(|v| v.as_f64()).unwrap_or(0.5) as f32,
                            a.get(2).and_then(|v| v.as_f64()).unwrap_or(1.0) as f32,
                        ]
                    })
                    .unwrap_or([0.05, 0.5, 1.0]);
                let base_rate = p.get("spawnRate").and_then(|v| v.as_f64()).unwrap_or(100.0) as f32;
                self.emitters.push(RingEmitter {
                    id: eff.id.clone(),
                    radius: p.get("radius").and_then(|v| v.as_f64()).unwrap_or(1.2) as f32,
                    capacity: p.get("capacity").and_then(|v| v.as_u64()).unwrap_or(10_000).min(20_000) as usize,
                    spawn_rate: base_rate,
                    base_spawn_rate: base_rate,
                    lifetime: p.get("lifetimeSeconds").and_then(|v| v.as_f64()).unwrap_or(2.0) as f32,
                    speed: p.get("speed").and_then(|v| v.as_f64()).unwrap_or(0.8) as f32,
                    size: p.get("size").and_then(|v| v.as_f64()).unwrap_or(0.025) as f32,
                    color: col,
                    spawn_accum: 0.0,
                    particles: Vec::new(),
                    rng_state: base_seed.wrapping_mul(0x9E37_79B9_7F4A_7C15).wrapping_add(idx as u64 + 1),
                });
            }
        }
        Ok(())
    }

    fn apply_frame(&mut self, state: &DesiredState) {
        self.last_node_count = state.nodes.len();
        let mut max_scale = 1.0_f32;
        let mut max_em = 1.0_f32;
        let mut rot = 0.0_f32;
        let mut off = [0.0_f32; 2];
        let mut light = 1.0_f32;
        for ns in state.nodes.values() {
            max_scale = max_scale.max(ns.scale_uniform);
            max_em = max_em.max(ns.emission_multiplier);
            rot += ns.rotation_offset[2];
            off[0] += ns.translation_offset[0];
            off[1] += ns.translation_offset[1];
            light = light.max(ns.light_intensity_multiplier);
        }
        self.core_scale = max_scale;
        self.core_emission = max_em;
        self.core_rotation = rot;
        self.core_offset = off;
        self.light_intensity = light;

        let dt = (state.time_seconds - self.last_time).max(0.0).min(0.1) as f32;
        if state.time_seconds + 0.001 < self.last_time {
            self.reset_particles();
        }
        self.last_time = state.time_seconds;

        for e in &mut self.emitters {
            if let Some(&rate) = state.effect_spawn_rates.get(&e.id) {
                e.spawn_rate = rate;
            } else {
                e.spawn_rate = e.base_spawn_rate;
            }
            if dt > 0.0 {
                e.step(dt);
            }
        }
    }

    fn resize(&mut self, config: RenderConfig) {
        self.config = Some(config);
        let n = (config.width as usize).saturating_mul(config.height as usize);
        self.hdr_buf.resize(n, [0.0; 3]);
    }

    fn render_frame(&mut self) -> Result<(), String> {
        self.frames_rendered += 1;
        Ok(())
    }

    fn render_rgba(&mut self, out: &mut [u8]) -> Result<(), String> {
        let cfg = self.config.unwrap_or(RenderConfig { width: 1280, height: 720 });
        let w = cfg.width as usize;
        let h = cfg.height as usize;
        let expected = w.saturating_mul(h).saturating_mul(4);
        if out.len() < expected {
            return Err(format!("RENDER_FAILED: output buffer too small ({} < {expected}).", out.len()));
        }
        if self.hdr_buf.len() != w * h {
            self.hdr_buf.resize(w * h, [0.0; 3]);
        }

        let bg = self.background_linear;
        for px in &mut self.hdr_buf {
            *px = bg;
        }

        let min_dim = (w.min(h) as f32).max(1.0);
        let cx = w as f32 * 0.5 + self.core_offset[0] * min_dim * 0.15;
        let cy = h as f32 * 0.5 - self.core_offset[1] * min_dim * 0.15;
        let base_r = min_dim * 0.18 * self.core_scale.clamp(0.25, 3.0);
        let ring_thick = (min_dim * 0.018).max(2.0);
        let em = self.core_emission.max(0.2) * (0.6 + 0.4 * self.light_intensity);
        let core_color = [0.08 * em, 0.72 * em, 1.45 * em];
        let halo_color = [0.02 * em, 0.25 * em, 0.75 * em];
        let glow_factor = if self.bloom_enabled { 0.4 + self.bloom_intensity * 2.2 } else { 0.0 };

        // Render neon ring + emissive core + radial bloom glow
        let inv_scale = 1.0 / (min_dim * 0.22);
        for y in 0..h {
            let dy = y as f32 - cy;
            let row = y * w;
            for x in 0..w {
                let dx = x as f32 - cx;
                let dist = (dx * dx + dy * dy).sqrt();
                let ring_d = (dist - base_r).abs();
                let ring_hit = (1.0 - (ring_d / ring_thick)).clamp(0.0, 1.0);
                let ring_glow = if glow_factor > 0.0 {
                    (-ring_d / (ring_thick * (2.5 + glow_factor))).exp() * 0.35 * glow_factor
                } else {
                    0.0
                };
                // Subtle rotating angular wave around the ring
                let ang = dy.atan2(dx) + self.core_rotation + self.last_time as f32 * 1.4;
                let mod_wave = 0.8 + 0.2 * (ang * 6.0).sin();

                let core_hit = (1.0 - (dist / (base_r * 0.42))).clamp(0.0, 1.0).powi(2);
                let px = &mut self.hdr_buf[row + x];
                let w_core = ring_hit * ring_hit * mod_wave + core_hit * 0.55;
                px[0] += core_color[0] * w_core + halo_color[0] * ring_glow;
                px[1] += core_color[1] * w_core + halo_color[1] * ring_glow;
                px[2] += core_color[2] * w_core + halo_color[2] * ring_glow;
                let _ = inv_scale;
            }
        }

        // Additive GPU-equivalent ring particles
        let p_scale = min_dim * 0.16;
        for emitter in &self.emitters {
            let pr = ((emitter.size * min_dim * 0.08).round() as i32).clamp(1, 5);
            for p in &emitter.particles {
                let life_t = (1.0 - (p.age / p.life)).clamp(0.0, 1.0);
                let sx = (cx + p.x * p_scale).round() as i32;
                let sy = (cy - p.y * p_scale).round() as i32;
                for oy in -pr..=pr {
                    let py = sy + oy;
                    if py < 0 || py >= h as i32 {
                        continue;
                    }
                    for ox in -pr..=pr {
                        let px_i = sx + ox;
                        if px_i < 0 || px_i >= w as i32 {
                            continue;
                        }
                        let d2 = (ox * ox + oy * oy) as f32;
                        let r2 = (pr * pr) as f32;
                        if d2 <= r2 {
                            let falloff = (1.0 - d2 / (r2 + 0.1)) * life_t * 2.2;
                            let dst = &mut self.hdr_buf[py as usize * w + px_i as usize];
                            dst[0] += emitter.color[0] * falloff;
                            dst[1] += emitter.color[1] * falloff;
                            dst[2] += emitter.color[2] * falloff;
                        }
                    }
                }
            }
        }

        // Exposure -> Tone map -> sRGB RGBA8
        let tm = self.tone_mapping.unwrap_or(ToneMapping::AcesFitted);
        let exp = self.exposure_mult;
        for (i, hdr) in self.hdr_buf.iter().enumerate() {
            let mapped = match tm {
                ToneMapping::AcesFitted => [
                    aces_fitted(hdr[0] * exp),
                    aces_fitted(hdr[1] * exp),
                    aces_fitted(hdr[2] * exp),
                ],
                ToneMapping::Neutral => [
                    (hdr[0] * exp / (1.0 + hdr[0] * exp)).clamp(0.0, 1.0),
                    (hdr[1] * exp / (1.0 + hdr[1] * exp)).clamp(0.0, 1.0),
                    (hdr[2] * exp / (1.0 + hdr[2] * exp)).clamp(0.0, 1.0),
                ],
            };
            let o = i * 4;
            out[o] = linear_to_srgb_u8(mapped[0]);
            out[o + 1] = linear_to_srgb_u8(mapped[1]);
            out[o + 2] = linear_to_srgb_u8(mapped[2]);
            out[o + 3] = 255;
        }

        self.frames_rendered += 1;
        Ok(())
    }

    fn unload(&mut self) {
        self.loaded_id = None;
        self.last_node_count = 0;
        self.emitters.clear();
        self.hdr_buf.clear();
    }
}
