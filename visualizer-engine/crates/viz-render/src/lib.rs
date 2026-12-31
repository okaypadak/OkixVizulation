//! Minimal renderer adapter boundary and deterministic 3D GLB HDR RGBA8 rasterizer.
//!
//! Renders decoded GLB meshes, hierarchy transforms, keyframe animation clips,
//! `KHR_lights_punctual` lights, node-local emission multipliers, and 3D `particle.ring@1`
//! effects through the manifest's selected camera with HDR bloom and ACES/Neutral tone mapping.

mod gl;

use std::collections::HashMap;
use uuid::Uuid;
use viz_contract::{ClipConfig, ToneMapping};
use viz_package::{decode_glb_scene, AnimPath, DecodedScene, LightKind, ValidatedPackage};
use viz_runtime::{DesiredState, NodeState};

// Convert photometric illumination to the scene-linear working scale used by
// the tone mapper. 1,000 lux maps to 1.0 before surface shading and exposure.
const LUX_PER_LINEAR_UNIT: f32 = 1000.0;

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
struct Particle3D {
    pos: [f32; 3],
    vel: [f32; 3],
    age: f32,
    life: f32,
}

#[derive(Debug, Clone)]
struct RingEmitter3D {
    id: String,
    anchor: Uuid,
    radius: f32,
    capacity: usize,
    spawn_rate: f32,
    base_spawn_rate: f32,
    lifetime: f32,
    speed: f32,
    size: f32,
    color: [f32; 3],
    spawn_accum: f32,
    particles: Vec<Particle3D>,
    rng_state: u64,
}

impl RingEmitter3D {
    fn next_rand(&mut self) -> f32 {
        let mut x = self.rng_state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rng_state = x;
        ((x.wrapping_mul(0x2545_F491_4F6C_DD1D)) >> 40) as f32 / (1u64 << 24) as f32
    }

    fn step(&mut self, dt: f32, anchor_pos: [f32; 3]) {
        let mut i = 0usize;
        while i < self.particles.len() {
            let p = &mut self.particles[i];
            p.age += dt;
            if p.age >= p.life {
                self.particles.swap_remove(i);
            } else {
                p.pos[0] += p.vel[0] * dt;
                p.pos[1] += p.vel[1] * dt;
                p.pos[2] += p.vel[2] * dt;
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
            // Ring lies in XZ plane with +Y up, per VPF spec
            self.particles.push(Particle3D {
                pos: [
                    anchor_pos[0] + cos * self.radius,
                    anchor_pos[1],
                    anchor_pos[2] + sin * self.radius,
                ],
                vel: [
                    cos * self.speed * jitter,
                    0.0,
                    sin * self.speed * jitter,
                ],
                age: 0.0,
                life: self.lifetime.max(0.05),
            });
        }
    }
}

fn quat_mul(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [
        a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
        a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
        a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
        a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
    ]
}

fn quat_from_euler_xyz(e: [f32; 3]) -> [f32; 4] {
    let (sx, cx) = (e[0] * 0.5).sin_cos();
    let (sy, cy) = (e[1] * 0.5).sin_cos();
    let (sz, cz) = (e[2] * 0.5).sin_cos();
    let qx = [sx, 0.0, 0.0, cx];
    let qy = [0.0, sy, 0.0, cy];
    let qz = [0.0, 0.0, sz, cz];
    quat_mul(qz, quat_mul(qy, qx))
}

fn quat_slerp(a: [f32; 4], mut b: [f32; 4], t: f32) -> [f32; 4] {
    let mut dot = a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3];
    if dot < 0.0 {
        b = [-b[0], -b[1], -b[2], -b[3]];
        dot = -dot;
    }
    if dot > 0.9995 {
        let out = [
            a[0] + (b[0] - a[0]) * t,
            a[1] + (b[1] - a[1]) * t,
            a[2] + (b[2] - a[2]) * t,
            a[3] + (b[3] - a[3]) * t,
        ];
        let len = (out[0] * out[0] + out[1] * out[1] + out[2] * out[2] + out[3] * out[3]).sqrt().max(1e-6);
        return [out[0] / len, out[1] / len, out[2] / len, out[3] / len];
    }
    let theta_0 = dot.clamp(-1.0, 1.0).acos();
    let theta = theta_0 * t;
    let sin_theta = theta.sin();
    let sin_theta_0 = theta_0.sin().max(1e-6);
    let s0 = theta.cos() - dot * sin_theta / sin_theta_0;
    let s1 = sin_theta / sin_theta_0;
    [
        s0 * a[0] + s1 * b[0],
        s0 * a[1] + s1 * b[1],
        s0 * a[2] + s1 * b[2],
        s0 * a[3] + s1 * b[3],
    ]
}

fn mat4_mul(a: [[f32; 4]; 4], b: [[f32; 4]; 4]) -> [[f32; 4]; 4] {
    let mut out = [[0.0_f32; 4]; 4];
    for c in 0..4 {
        for r in 0..4 {
            out[c][r] = a[0][r] * b[c][0] + a[1][r] * b[c][1] + a[2][r] * b[c][2] + a[3][r] * b[c][3];
        }
    }
    out
}

fn mat4_trs(t: [f32; 3], r: [f32; 4], s: [f32; 3]) -> [[f32; 4]; 4] {
    let (x, y, z, w) = (r[0], r[1], r[2], r[3]);
    let (x2, y2, z2) = (x + x, y + y, z + z);
    let (xx, xy, xz) = (x * x2, x * y2, x * z2);
    let (yy, yz, zz) = (y * y2, y * z2, z * z2);
    let (wx, wy, wz) = (w * x2, w * y2, w * z2);
    [
        [(1.0 - (yy + zz)) * s[0], (xy + wz) * s[0], (xz - wy) * s[0], 0.0],
        [(xy - wz) * s[1], (1.0 - (xx + zz)) * s[1], (yz + wx) * s[1], 0.0],
        [(xz + wy) * s[2], (yz - wx) * s[2], (1.0 - (xx + yy)) * s[2], 0.0],
        [t[0], t[1], t[2], 1.0],
    ]
}

fn mat4_transform_point(m: &[[f32; 4]; 4], p: [f32; 3]) -> [f32; 3] {
    [
        m[0][0] * p[0] + m[1][0] * p[1] + m[2][0] * p[2] + m[3][0],
        m[0][1] * p[0] + m[1][1] * p[1] + m[2][1] * p[2] + m[3][1],
        m[0][2] * p[0] + m[1][2] * p[1] + m[2][2] * p[2] + m[3][2],
    ]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn normalize(v: [f32; 3]) -> [f32; 3] {
    let length = dot(v, v).sqrt().max(1e-6);
    v.map(|value| value / length)
}

fn mat4_transform_dir(m: &[[f32; 4]; 4], d: [f32; 3]) -> [f32; 3] {
    let v = [
        m[0][0] * d[0] + m[1][0] * d[1] + m[2][0] * d[2],
        m[0][1] * d[0] + m[1][1] * d[1] + m[2][1] * d[2],
        m[0][2] * d[0] + m[1][2] * d[1] + m[2][2] * d[2],
    ];
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-6);
    [v[0] / len, v[1] / len, v[2] / len]
}

fn mat4_invert_rigid(m: &[[f32; 4]; 4]) -> [[f32; 4]; 4] {
    // Transpose 3x3 rotation/scale-orthonormal and invert translation
    let r0 = [m[0][0], m[0][1], m[0][2]];
    let r1 = [m[1][0], m[1][1], m[1][2]];
    let r2 = [m[2][0], m[2][1], m[2][2]];
    let t = [m[3][0], m[3][1], m[3][2]];
    let tx = -(r0[0] * t[0] + r0[1] * t[1] + r0[2] * t[2]);
    let ty = -(r1[0] * t[0] + r1[1] * t[1] + r1[2] * t[2]);
    let tz = -(r2[0] * t[0] + r2[1] * t[1] + r2[2] * t[2]);
    [
        [r0[0], r1[0], r2[0], 0.0],
        [r0[1], r1[1], r2[1], 0.0],
        [r0[2], r1[2], r2[2], 0.0],
        [tx, ty, tz, 1.0],
    ]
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

fn sample_channel(times: &[f32], values: &[f32], comps: usize, t: f32, step: bool) -> [f32; 4] {
    let mut out = [0.0_f32; 4];
    if times.is_empty() {
        return out;
    }
    if t <= times[0] {
        out[..comps].copy_from_slice(&values[..comps]);
        return out;
    }
    let last = times.len() - 1;
    if t >= times[last] {
        out[..comps].copy_from_slice(&values[last * comps..(last + 1) * comps]);
        return out;
    }
    let idx = times.partition_point(|&kt| kt <= t).saturating_sub(1).min(last - 1);
    if step {
        out[..comps].copy_from_slice(&values[idx * comps..(idx + 1) * comps]);
        return out;
    }
    let t0 = times[idx];
    let t1 = times[idx + 1];
    let u = ((t - t0) / (t1 - t0).max(1e-6)).clamp(0.0, 1.0);
    if comps == 4 {
        let a = [values[idx * 4], values[idx * 4 + 1], values[idx * 4 + 2], values[idx * 4 + 3]];
        let b = [values[(idx + 1) * 4], values[(idx + 1) * 4 + 1], values[(idx + 1) * 4 + 2], values[(idx + 1) * 4 + 3]];
        return quat_slerp(a, b, u);
    }
    for c in 0..comps {
        let a = values[idx * comps + c];
        let b = values[(idx + 1) * comps + c];
        out[c] = a + (b - a) * u;
    }
    out
}

/// Deterministic 3D GLB HDR -> PBR + emission + lights + ring particles -> bloom -> tone map -> sRGB rasterizer.
#[derive(Debug, Default)]
pub struct HeadlessBackend {
    pub loaded_id: Option<String>,
    pub config: Option<RenderConfig>,
    pub frames_rendered: u64,
    pub last_node_count: usize,
    scene: Option<DecodedScene>,
    camera_uuid: Uuid,
    clips: Vec<ClipConfig>,
    background_linear: [f32; 3],
    exposure_mult: f32,
    tone_mapping: Option<ToneMapping>,
    bloom_enabled: bool,
    bloom_intensity: f32,
    last_desired: DesiredState,
    last_time: f64,
    emitters: Vec<RingEmitter3D>,
    hdr_buf: Vec<[f32; 3]>,
    scratch_rgba: Vec<u8>,
    depth_buf: Vec<f32>,
    gpu: Option<gl::GlRenderer>,
    gpu_init_attempted: bool,
    audio_pulse: [f32; 4],
    window_kick_enabled: bool,
}

impl HeadlessBackend {
    /// Optional live audio envelope `[bass, kick, rms, high]` (0.0..=1.0)
    /// for dynamic camera breathing, emissive headroom and bloom flare.
    pub fn set_audio_pulse(&mut self, pulse: [f32; 4]) {
        self.audio_pulse = pulse.map(|v| v.clamp(0.0, 2.0));
    }

    /// Enable or disable window/camera kick effects (FOV punch and kick bloom surge).
    pub fn set_window_kick_enabled(&mut self, enabled: bool) {
        self.window_kick_enabled = enabled;
    }
}

impl HeadlessBackend {
    fn compute_world_transforms(&self) -> Vec<[[f32; 4]; 4]> {
        let Some(scene) = &self.scene else {
            return Vec::new();
        };
        let n = scene.nodes.len();
        let mut local_t: Vec<[f32; 3]> = scene.nodes.iter().map(|nd| nd.translation).collect();
        let mut local_r: Vec<[f32; 4]> = scene.nodes.iter().map(|nd| nd.rotation).collect();
        let mut local_s: Vec<[f32; 3]> = scene.nodes.iter().map(|nd| nd.scale).collect();

        // 1. Evaluate active timeline animation clips onto base poses
        let t_scene = self.last_desired.time_seconds;
        for clip in &self.clips {
            if t_scene < clip.start_seconds || t_scene > clip.end_seconds {
                continue;
            }
            if let Some(anim) = scene.animations.get(clip.animation_index as usize) {
                let mut local_time = (t_scene - clip.start_seconds) * clip.speed;
                let max_t = anim
                    .channels
                    .iter()
                    .filter_map(|c| c.times.last().copied())
                    .fold(0.0_f32, f32::max);
                if clip.repeat && max_t > 1e-4 {
                    local_time %= max_t as f64;
                }
                let lt = local_time as f32;
                for ch in &anim.channels {
                    if ch.target_node >= n {
                        continue;
                    }
                    let comps = if ch.path == AnimPath::Rotation { 4 } else { 3 };
                    let v = sample_channel(&ch.times, &ch.values, comps, lt, ch.step);
                    match ch.path {
                        AnimPath::Translation => local_t[ch.target_node] = [v[0], v[1], v[2]],
                        AnimPath::Rotation => local_r[ch.target_node] = v,
                        AnimPath::Scale => local_s[ch.target_node] = [v[0], v[1], v[2]],
                    }
                }
            }
        }

        // 2. Apply reactive bindings from DesiredState
        for (uuid, ns) in &self.last_desired.nodes {
            if let Some(&idx) = scene.node_by_uuid.get(uuid) {
                local_t[idx][0] += ns.translation_offset[0];
                local_t[idx][1] += ns.translation_offset[1];
                local_t[idx][2] += ns.translation_offset[2];
                let q_off = quat_from_euler_xyz(ns.rotation_offset);
                local_r[idx] = quat_mul(local_r[idx], q_off);
                local_s[idx][0] *= ns.scale_uniform;
                local_s[idx][1] *= ns.scale_uniform;
                local_s[idx][2] *= ns.scale_uniform;
            }
        }

        // 3. Propagate hierarchy
        let mut world = vec![mat4_trs([0.0; 3], [0.0, 0.0, 0.0, 1.0], [1.0; 3]); n];
        fn visit(
            idx: usize,
            parent: [[f32; 4]; 4],
            scene: &DecodedScene,
            lt: &[[f32; 3]],
            lr: &[[f32; 4]],
            ls: &[[f32; 3]],
            world: &mut [[[f32; 4]; 4]],
        ) {
            let local = mat4_trs(lt[idx], lr[idx], ls[idx]);
            let w = mat4_mul(parent, local);
            world[idx] = w;
            for &ch in &scene.nodes[idx].children {
                visit(ch, w, scene, lt, lr, ls, world);
            }
        }
        let ident = mat4_trs([0.0; 3], [0.0, 0.0, 0.0, 1.0], [1.0; 3]);
        for &root in &scene.root_nodes {
            visit(root, ident, scene, &local_t, &local_r, &local_s, &mut world);
        }
        world
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use viz_package::{load_and_validate_package, LoadOutcome};

    #[test]
    fn split_raster_rows_match_full_frame() {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../contracts/v1/fixtures/energy-ring.viz");
        let LoadOutcome::Valid(package) = load_and_validate_package(&path) else {
            panic!("Expected a valid energy ring fixture");
        };
        let mut renderer = HeadlessBackend::default();
        renderer.load_scene(&package).unwrap();
        let world = renderer.compute_world_transforms();
        let (width, height) = (192, 108);
        let mut full = vec![renderer.background_linear; width * height];
        let mut tiled = full.clone();
        let mut full_depth = vec![f32::INFINITY; width * height];
        let mut tiled_depth = full_depth.clone();
        renderer.rasterize_rows(&world, width, height, 0, &mut full, &mut full_depth);
        for (tile, (color, depth)) in tiled
            .chunks_mut(width * 18)
            .zip(tiled_depth.chunks_mut(width * 18))
            .enumerate()
        {
            renderer.rasterize_rows(&world, width, height, tile * 18, color, depth);
        }
        assert!(full_depth.iter().any(|depth| depth.is_finite()));
        assert_eq!(full, tiled);
        assert_eq!(full_depth, tiled_depth);
    }
}

impl HeadlessBackend {
    fn rasterize_rows(
        &self,
        world: &[[[f32; 4]; 4]],
        w: usize,
        h: usize,
        first_row: usize,
        hdr: &mut [[f32; 3]],
        depth_buf: &mut [f32],
    ) {
        let last_row = first_row + hdr.len() / w;
        if let Some(scene) = &self.scene {
            // Camera view matrix
            let cam_node_idx = scene.node_by_uuid.get(&self.camera_uuid).copied().unwrap_or(0);
            let cam_world = world
                .get(cam_node_idx)
                .copied()
                .unwrap_or_else(|| mat4_trs([0.0, 0.0, 5.0], [0.0, 0.0, 0.0, 1.0], [1.0; 3]));
            let view = mat4_invert_rigid(&cam_world);
            let cam = scene
                .nodes
                .get(cam_node_idx)
                .and_then(|n| n.camera_index)
                .and_then(|ci| scene.cameras.get(ci))
                .cloned()
                .unwrap_or_default();

            let aspect = w as f32 / (h as f32).max(1.0);
            let focal_y = 1.0 / (cam.yfov * 0.5).tan();
            let focal_x = focal_y / aspect;

            // Gather scene lights (fallback key directional light if none declared)
            let mut point_lights: Vec<([f32; 3], [f32; 3], f32)> = Vec::new();
            let mut dir_lights: Vec<([f32; 3], [f32; 3], f32)> = Vec::new();
            for (ni, node) in scene.nodes.iter().enumerate() {
                if let Some(li) = node.light_index {
                    if let Some(light) = scene.lights.get(li) {
                        let mult = node
                            .viz_id
                            .and_then(|id| self.last_desired.nodes.get(&id))
                            .map(|ns| ns.light_intensity_multiplier)
                            .unwrap_or(1.0);
                        let m = world[ni];
                        let pos = [m[3][0], m[3][1], m[3][2]];
                        let dir = mat4_transform_dir(&m, [0.0, 0.0, -1.0]);
                        match light.kind {
                            LightKind::Directional => dir_lights.push((dir, light.color, light.intensity * mult / LUX_PER_LINEAR_UNIT)),
                            LightKind::Point | LightKind::Spot => point_lights.push((pos, light.color, light.intensity * mult / LUX_PER_LINEAR_UNIT)),
                        }
                    }
                }
            }
            if dir_lights.is_empty() && point_lights.is_empty() {
                dir_lights.push(([-0.4, -0.7, -0.58], [1.0, 0.98, 0.95], 2.2));
            }

            let node_states: HashMap<usize, &NodeState> = self
                .last_desired
                .nodes
                .iter()
                .filter_map(|(id, ns)| scene.node_by_uuid.get(id).map(|&idx| (idx, ns)))
                .collect();

            // Project & rasterize all 3D mesh primitives
            for (ni, node) in scene.nodes.iter().enumerate() {
                let Some(mesh_idx) = node.mesh_index else {
                    continue;
                };
                let Some(prims) = scene.meshes.get(mesh_idx) else {
                    continue;
                };
                let model = world[ni];
                let em_mult = node_states.get(&ni).map(|ns| ns.emission_multiplier).unwrap_or(1.0);

                for prim in prims {
                    let mat = prim
                        .material_index
                        .and_then(|mi| scene.materials.get(mi))
                        .cloned()
                        .unwrap_or_default();

                    for tri in prim.indices.chunks_exact(3) {
                        let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
                        if i0 >= prim.positions.len() || i1 >= prim.positions.len() || i2 >= prim.positions.len() {
                            continue;
                        }
                        let wp0 = mat4_transform_point(&model, prim.positions[i0]);
                        let wp1 = mat4_transform_point(&model, prim.positions[i1]);
                        let wp2 = mat4_transform_point(&model, prim.positions[i2]);

                        let vp0 = mat4_transform_point(&view, wp0);
                        let vp1 = mat4_transform_point(&view, wp1);
                        let vp2 = mat4_transform_point(&view, wp2);

                        // Camera looks down -Z in glTF
                        let z0 = -vp0[2];
                        let z1 = -vp1[2];
                        let z2 = -vp2[2];
                        if z0 <= cam.znear || z1 <= cam.znear || z2 <= cam.znear {
                            continue;
                        }

                        let proj = |vp: [f32; 3], z: f32| -> [f32; 2] {
                            let nx = (vp[0] / z) * focal_x;
                            let ny = (vp[1] / z) * focal_y;
                            [(nx * 0.5 + 0.5) * w as f32, (0.5 - ny * 0.5) * h as f32]
                        };
                        let s0 = proj(vp0, z0);
                        let s1 = proj(vp1, z1);
                        let s2 = proj(vp2, z2);

                        let area = (s1[0] - s0[0]) * (s2[1] - s0[1]) - (s1[1] - s0[1]) * (s2[0] - s0[0]);
                        if area.abs() < 1e-4 {
                            continue;
                        }
                        let inv_area = 1.0 / area;

                        let min_x = s0[0].min(s1[0]).min(s2[0]).floor().max(0.0) as usize;
                        let max_x = (s0[0].max(s1[0]).max(s2[0]).ceil() as usize).min(w.saturating_sub(1));
                        let min_y = s0[1].min(s1[1]).min(s2[1]).floor().max(first_row as f32) as usize;
                        let max_y = (s0[1].max(s1[1]).max(s2[1]).ceil() as usize).min(last_row - 1);

                        if min_x > max_x || min_y > max_y {
                            continue;
                        }
                        let wn0 = mat4_transform_dir(&model, prim.normals[i0]);
                        let wn1 = mat4_transform_dir(&model, prim.normals[i1]);
                        let wn2 = mat4_transform_dir(&model, prim.normals[i2]);
                        let uv0 = prim.uvs.get(i0).copied().unwrap_or([0.0, 0.0]);
                        let uv1 = prim.uvs.get(i1).copied().unwrap_or([0.0, 0.0]);
                        let uv2 = prim.uvs.get(i2).copied().unwrap_or([0.0, 0.0]);
                        let cam_pos = [cam_world[3][0], cam_world[3][1], cam_world[3][2]];
                        let base_tex = mat.base_color_texture.and_then(|ti| scene.textures.get(ti));
                        let em_tex = mat.emissive_texture.and_then(|ti| scene.textures.get(ti));
                        let mr_tex = mat.metallic_roughness_texture.and_then(|ti| scene.textures.get(ti));
                        let ao_tex = mat.occlusion_texture.and_then(|ti| scene.textures.get(ti));
                        let normal_basis = mat.normal_texture.and_then(|ti| {
                            let tex = scene.textures.get(ti)?;
                            let du1 = uv1[0] - uv0[0];
                            let dv1 = uv1[1] - uv0[1];
                            let du2 = uv2[0] - uv0[0];
                            let dv2 = uv2[1] - uv0[1];
                            let det = du1 * dv2 - du2 * dv1;
                            if det.abs() < 1e-8 {
                                return None;
                            }
                            let tangent = std::array::from_fn(|c| ((wp1[c] - wp0[c]) * dv2 - (wp2[c] - wp0[c]) * dv1) / det);
                            let bitangent = std::array::from_fn(|c| ((wp2[c] - wp0[c]) * du1 - (wp1[c] - wp0[c]) * du2) / det);
                            Some((tex, tangent, bitangent))
                        });

                        let inv_z = [z0.recip(), z1.recip(), z2.recip()];

                        let edges = [(s0, s1), (s1, s2), (s2, s0)].map(|(a, b)| {
                            let (a, b) = if a[1] <= b[1] { (a, b) } else { (b, a) };
                            (a, b[1], (b[0] - a[0]) / (b[1] - a[1]))
                        });
                        for py in min_y..=max_y {
                            let fy = py as f32 + 0.5;
                            let (mut left, mut right) = (f32::INFINITY, f32::NEG_INFINITY);
                            for (start, end, slope) in edges {
                                if fy >= start[1] && fy < end {
                                    let x = start[0] + (fy - start[1]) * slope;
                                    left = left.min(x);
                                    right = right.max(x);
                                }
                            }
                            if left > right { continue; }
                            // Keep a conservative pixel on either side for rounding at edges.
                            let row_min = min_x.max(left.floor() as usize);
                            let row_max = max_x.min(right.ceil() as usize);
                            for px in row_min..=row_max {
                                let fx = px as f32 + 0.5;
                                let w0 = ((s1[0] - fx) * (s2[1] - fy) - (s1[1] - fy) * (s2[0] - fx)) * inv_area;
                                let w1 = ((s2[0] - fx) * (s0[1] - fy) - (s2[1] - fy) * (s0[0] - fx)) * inv_area;
                                let w2 = 1.0 - w0 - w1;
                                if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                                    continue;
                                }
                                let depth = (w0 * inv_z[0] + w1 * inv_z[1] + w2 * inv_z[2]).recip();
                                let w0 = w0 * inv_z[0] * depth;
                                let w1 = w1 * inv_z[1] * depth;
                                let w2 = w2 * inv_z[2] * depth;
                                let pidx = (py - first_row) * w + px;
                                if depth >= depth_buf[pidx] {
                                    continue;
                                }
                                depth_buf[pidx] = depth;

                                let wp = [
                                    w0 * wp0[0] + w1 * wp1[0] + w2 * wp2[0],
                                    w0 * wp0[1] + w1 * wp1[1] + w2 * wp2[1],
                                    w0 * wp0[2] + w1 * wp1[2] + w2 * wp2[2],
                                ];
                                let nrm = [
                                    w0 * wn0[0] + w1 * wn1[0] + w2 * wn2[0],
                                    w0 * wn0[1] + w1 * wn1[1] + w2 * wn2[1],
                                    w0 * wn0[2] + w1 * wn1[2] + w2 * wn2[2],
                                ];
                                let nlen = (nrm[0] * nrm[0] + nrm[1] * nrm[1] + nrm[2] * nrm[2]).sqrt().max(1e-6);
                                let mut n = [nrm[0] / nlen, nrm[1] / nlen, nrm[2] / nlen];

                                let u = w0 * uv0[0] + w1 * uv1[0] + w2 * uv2[0];
                                let v = w0 * uv0[1] + w1 * uv1[1] + w2 * uv2[1];
                                if let Some((tex, tangent, bitangent)) = normal_basis {
                                    let projection = dot(n, tangent);
                                    let t = normalize(std::array::from_fn(|c| tangent[c] - n[c] * projection));
                                    let b = cross(n, t);
                                    let handedness = dot(b, bitangent).signum();
                                    let [x, y, z, _] = tex.sample_linear(u, v);
                                    n = normalize(std::array::from_fn(|c| {
                                        t[c] * (2.0 * x - 1.0) * mat.normal_scale
                                            + b[c] * (2.0 * y - 1.0) * mat.normal_scale * handedness
                                            + n[c] * (2.0 * z - 1.0)
                                    }));
                                }
                                let (metallic, roughness) = if let Some(tex) = mr_tex {
                                    let [_, g, b, _] = tex.sample_linear(u, v);
                                    (mat.metallic * b, mat.roughness * g)
                                } else {
                                    (mat.metallic, mat.roughness)
                                };
                                let shininess = (1.0 - roughness.clamp(0.04, 1.0)).powi(2) * 120.0 + 4.0;
                                let spec_strength = (0.04 + metallic * 0.96) * (1.0 - roughness * 0.7);
                                let diff_scale = 1.0 - metallic * 0.75;
                                let ambient = ao_tex.map_or(1.0, |tex| {
                                    1.0 + mat.occlusion_strength * (tex.sample_linear(u, v)[0] - 1.0)
                                }) * 0.12;
                                let mut albedo = [mat.base_color[0], mat.base_color[1], mat.base_color[2]];
                                if let Some(tex) = base_tex {
                                    let s = tex.sample_srgb_to_linear(u, v);
                                    albedo[0] *= s[0];
                                    albedo[1] *= s[1];
                                    albedo[2] *= s[2];
                                }
                                let mut em_col = [mat.emissive[0], mat.emissive[1], mat.emissive[2]];
                                if let Some(tex) = em_tex {
                                    let s = tex.sample_srgb_to_linear(u, v);
                                    em_col[0] *= s[0];
                                    em_col[1] *= s[1];
                                    em_col[2] *= s[2];
                                }

                                let vx = cam_pos[0] - wp[0];
                                let vy = cam_pos[1] - wp[1];
                                let vz = cam_pos[2] - wp[2];
                                let vlen = (vx * vx + vy * vy + vz * vz).sqrt().max(1e-6);
                                let vdir = [vx / vlen, vy / vlen, vz / vlen];

                                let mut lit = albedo.map(|channel| channel * ambient);
                                for &(ldir, lcol, lint) in &dir_lights {
                                    let lx = -ldir[0];
                                    let ly = -ldir[1];
                                    let lz = -ldir[2];
                                    let ndotl = (n[0] * lx + n[1] * ly + n[2] * lz).max(0.0);
                                    if ndotl > 0.0 {
                                        let hx = lx + vdir[0];
                                        let hy = ly + vdir[1];
                                        let hz = lz + vdir[2];
                                        let hlen = (hx * hx + hy * hy + hz * hz).sqrt().max(1e-6);
                                        let ndoth = ((n[0] * hx + n[1] * hy + n[2] * hz) / hlen).max(0.0);
                                        let spec = ndoth.powf(shininess) * spec_strength;
                                        for c in 0..3 {
                                            let spec_tint = if metallic > 0.1 { albedo[c] } else { 1.0 };
                                            lit[c] += (albedo[c] * diff_scale * ndotl + spec_tint * spec) * lcol[c] * lint;
                                        }
                                    }
                                }
                                for &(lpos, lcol, lint) in &point_lights {
                                    let dx = lpos[0] - wp[0];
                                    let dy = lpos[1] - wp[1];
                                    let dz = lpos[2] - wp[2];
                                    let d2 = (dx * dx + dy * dy + dz * dz).max(0.25);
                                    let d = d2.sqrt();
                                    let lx = dx / d;
                                    let ly = dy / d;
                                    let lz = dz / d;
                                    let ndotl = (n[0] * lx + n[1] * ly + n[2] * lz).max(0.0);
                                    if ndotl > 0.0 {
                                        let att = lint / d2;
                                        let hx = lx + vdir[0];
                                        let hy = ly + vdir[1];
                                        let hz = lz + vdir[2];
                                        let hlen = (hx * hx + hy * hy + hz * hz).sqrt().max(1e-6);
                                        let ndoth = ((n[0] * hx + n[1] * hy + n[2] * hz) / hlen).max(0.0);
                                        let spec = ndoth.powf(shininess) * spec_strength;
                                        for c in 0..3 {
                                            let spec_tint = if metallic > 0.1 { albedo[c] } else { 1.0 };
                                            lit[c] += (albedo[c] * diff_scale * ndotl + spec_tint * spec) * lcol[c] * att;
                                        }
                                    }
                                }

                                hdr[pidx] = [
                                    lit[0] + em_col[0] * em_mult,
                                    lit[1] + em_col[1] * em_mult,
                                    lit[2] + em_col[2] * em_mult,
                                ];
                            }
                        }
                    }
                }
            }

            // Project & additive-splat 3D ring particles
            for emitter in &self.emitters {
                for p in &emitter.particles {
                    let vp = mat4_transform_point(&view, p.pos);
                    let z = -vp[2];
                    if z <= cam.znear {
                        continue;
                    }
                    let sx = (((vp[0] / z) * focal_x) * 0.5 + 0.5) * w as f32;
                    let sy = (0.5 - ((vp[1] / z) * focal_y) * 0.5) * h as f32;
                    let pr = ((emitter.size * focal_y * h as f32 * 0.5 / z).round() as i32).clamp(1, 6);
                    let life_t = (1.0 - (p.age / p.life)).clamp(0.0, 1.0);
                    let ix = sx.round() as i32;
                    let iy = sy.round() as i32;
                    for oy in -pr..=pr {
                        let py = iy + oy;
                        if py < first_row as i32 || py >= last_row as i32 {
                            continue;
                        }
                        for ox in -pr..=pr {
                            let px = ix + ox;
                            if px < 0 || px >= w as i32 {
                                continue;
                            }
                            let pidx = (py as usize - first_row) * w + px as usize;
                            if z > depth_buf[pidx] {
                                continue;
                            }
                            let d2 = (ox * ox + oy * oy) as f32;
                            let r2 = (pr * pr) as f32;
                            if d2 <= r2 {
                                let falloff = (1.0 - d2 / (r2 + 0.1)) * life_t * 2.2;
                                let dst = &mut hdr[pidx];
                                dst[0] += emitter.color[0] * falloff;
                                dst[1] += emitter.color[1] * falloff;
                                dst[2] += emitter.color[2] * falloff;
                            }
                        }
                    }
                }
            }
        }

    }
}

impl RendererBackend for HeadlessBackend {
    fn load_scene(&mut self, package: &ValidatedPackage) -> Result<(), String> {
        let m = &package.manifest;
        let decoded = decode_glb_scene(&package.scene_glb)?;
        self.scene = Some(decoded);
        self.loaded_id = Some(m.id.clone());
        self.frames_rendered = 0;
        self.camera_uuid = m.render.camera;
        self.clips = m.timeline.clips.clone();
        self.background_linear = m.render.background_linear;
        self.exposure_mult = 2.0_f32.powf(m.render.exposure_ev);
        self.tone_mapping = Some(m.render.tone_mapping);
        self.bloom_enabled = m.render.bloom.enabled;
        self.bloom_intensity = m.render.bloom.intensity;
        self.last_desired = DesiredState::default();
        self.last_time = 0.0;

        if !self.gpu_init_attempted {
            self.gpu_init_attempted = true;
            self.gpu = gl::GlRenderer::try_new();
        }
        if let (Some(gpu), Some(scene)) = (&mut self.gpu, &self.scene) {
            gpu.upload_scene(scene);
        }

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
                self.emitters.push(RingEmitter3D {
                    id: eff.id.clone(),
                    anchor: eff.anchor,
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
        self.last_desired = state.clone();

        let dt = (state.time_seconds - self.last_time).max(0.0).min(0.1) as f32;
        if state.time_seconds + 0.001 < self.last_time {
            for e in &mut self.emitters {
                e.particles.clear();
                e.spawn_accum = 0.0;
            }
        }
        self.last_time = state.time_seconds;

        let world = self.compute_world_transforms();
        for e in &mut self.emitters {
            if let Some(&rate) = state.effect_spawn_rates.get(&e.id) {
                e.spawn_rate = rate;
            } else {
                e.spawn_rate = e.base_spawn_rate;
            }
            let anchor_pos = self
                .scene
                .as_ref()
                .and_then(|s| s.node_by_uuid.get(&e.anchor))
                .and_then(|&idx| world.get(idx))
                .map(|m| [m[3][0], m[3][1], m[3][2]])
                .unwrap_or([0.0, 0.0, 0.0]);
            if dt > 0.0 {
                e.step(dt, anchor_pos);
            }
        }
    }

    fn resize(&mut self, config: RenderConfig) {
        self.config = Some(config);
        let n = (config.width as usize).saturating_mul(config.height as usize);
        self.hdr_buf.resize(n, [0.0; 3]);
        self.depth_buf.resize(n, f32::INFINITY);
    }

    fn render_frame(&mut self) -> Result<(), String> {
        let config = self.config.unwrap_or(RenderConfig { width: 1280, height: 720 });
        let mut frame = std::mem::take(&mut self.scratch_rgba);
        frame.resize(config.width as usize * config.height as usize * 4, 0);
        let result = self.render_rgba(&mut frame);
        self.scratch_rgba = frame;
        result
    }

    fn render_rgba(&mut self, out: &mut [u8]) -> Result<(), String> {
        let cfg = self.config.unwrap_or(RenderConfig { width: 1280, height: 720 });
        let w = cfg.width as usize;
        let h = cfg.height as usize;
        let expected = w.saturating_mul(h).saturating_mul(4);
        if w == 0 || h == 0 {
            return Err("RENDER_FAILED: frame dimensions must be nonzero.".into());
        }
        if out.len() < expected {
            return Err(format!("RENDER_FAILED: output buffer too small ({} < {expected}).", out.len()));
        }
        if self.hdr_buf.len() != w * h {
            self.hdr_buf.resize(w * h, [0.0; 3]);
            self.depth_buf.resize(w * h, f32::INFINITY);
        }

        let world = self.compute_world_transforms();
        if let (Some(gpu), Some(scene)) = (&mut self.gpu, &self.scene) {
            let cam_node_idx = scene.node_by_uuid.get(&self.camera_uuid).copied().unwrap_or(0);
            let cam_world = world
                .get(cam_node_idx)
                .copied()
                .unwrap_or_else(|| mat4_trs([0.0, 0.0, 5.0], [0.0, 0.0, 0.0, 1.0], [1.0; 3]));
            let view = mat4_invert_rigid(&cam_world);
            let cam = scene
                .nodes
                .get(cam_node_idx)
                .and_then(|n| n.camera_index)
                .and_then(|ci| scene.cameras.get(ci))
                .cloned()
                .unwrap_or_default();
            let mut node_em_mults = HashMap::new();
            let mut node_light_mults = HashMap::new();
            for (id, ns) in &self.last_desired.nodes {
                if let Some(&idx) = scene.node_by_uuid.get(id) {
                    node_em_mults.insert(idx, ns.emission_multiplier);
                    node_light_mults.insert(idx, ns.light_intensity_multiplier);
                }
            }
            let tm = self.tone_mapping.unwrap_or(ToneMapping::AcesFitted);
            if gpu
                .render_rgba(
                    scene,
                    &world,
                    cam_world,
                    view,
                    cam.yfov,
                    cam.znear,
                    cam.zfar,
                    self.background_linear,
                    self.exposure_mult,
                    tm,
                    self.bloom_enabled,
                    self.bloom_intensity,
                    &node_em_mults,
                    &node_light_mults,
                    &self.emitters,
                    self.audio_pulse,
                    self.window_kick_enabled,
                    self.last_desired.time_seconds as f32,
                    cfg.width,
                    cfg.height,
                    &mut out[..expected],
                )
                .is_ok()
            {
                self.frames_rendered += 1;
                return Ok(());
            }
        }
        let bg = self.background_linear;
        self.hdr_buf.fill(bg);
        self.depth_buf.fill(f32::INFINITY);

        // Raster tiles own disjoint rows. Bloom runs afterwards so it can read
        // neighboring pixels across tile boundaries.
        let mut hdr = std::mem::take(&mut self.hdr_buf);
        let mut depth = std::mem::take(&mut self.depth_buf);
        static WORKERS: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
        let available = *WORKERS.get_or_init(|| {
            std::thread::available_parallelism().map_or(1, |count| count.get().min(8))
        });
        let workers = (w * h / 48_000).clamp(1, available);
        if workers == 1 {
            self.rasterize_rows(&world, w, h, 0, &mut hdr, &mut depth);
        } else {
            let rows_per_tile = h.div_ceil(workers);
            let tile_len = rows_per_tile * w;
            let renderer = &*self;
            let world = &world;
            std::thread::scope(|scope| {
                for (tile, (hdr, depth)) in hdr.chunks_mut(tile_len).zip(depth.chunks_mut(tile_len)).enumerate() {
                    scope.spawn(move || renderer.rasterize_rows(world, w, h, tile * rows_per_tile, hdr, depth));
                }
            });
        }
        self.hdr_buf = hdr;
        self.depth_buf = depth;

        let bloom = if self.bloom_enabled { self.bloom_intensity * 0.25 } else { 0.0 };
        let tm = self.tone_mapping.unwrap_or(ToneMapping::AcesFitted);
        let exp = self.exposure_mult;
        let encode = |hdr: [f32; 3]| -> [u8; 4] {
            let map = |value: f32| {
                let value = value * exp;
                let mapped = match tm {
                    ToneMapping::AcesFitted => aces_fitted(value),
                    ToneMapping::Neutral => (value / (1.0 + value)).clamp(0.0, 1.0),
                };
                linear_to_srgb_u8(mapped)
            };
            [map(hdr[0]), map(hdr[1]), map(hdr[2]), 255]
        };
        let bg_pixel = encode(bg);
        let bright_background = bg.iter().any(|&c| c > 0.85);
        for (y, row) in out[..expected].chunks_exact_mut(w * 4).enumerate() {
            for (x, pixel) in row.chunks_exact_mut(4).enumerate() {
                let idx = y * w + x;
                let mut color = self.hdr_buf[idx];
                if bloom > 0.0 && x > 0 && x + 1 < w && y > 0 && y + 1 < h {
                    for neighbor in [idx - 1, idx + 1, idx - w, idx + w] {
                        let sample = self.hdr_buf[neighbor];
                        if !bright_background && sample == bg { continue; }
                        for c in 0..3 {
                            color[c] += (sample[c] - 0.85).max(0.0) * bloom;
                        }
                    }
                }
                pixel.copy_from_slice(&if color == bg { bg_pixel } else { encode(color) });
            }
        }

        self.frames_rendered += 1;
        Ok(())
    }

    fn unload(&mut self) {
        self.loaded_id = None;
        self.scene = None;
        self.last_node_count = 0;
        self.emitters.clear();
        self.hdr_buf.clear();
        self.depth_buf.clear();
        if let Some(gpu) = &mut self.gpu {
            gpu.unload_scene();
        }
    }
}
