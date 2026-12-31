//! Single-engine VPF v1.0 `.viz` scene renderer powered by `viz-package`, `viz-contract`,
//! `viz-audio`, and `viz-runtime`. Zero scene-specific code or duplicate package parsing.

use crate::audio::AudioFrame;
use crate::shaders::ShaderEngine;
use crate::themes::{ThemeCategory, VisualizerTheme};
use crate::viz::glb::{parse_glb, AnimOutput, GlbMaterial, GlbScene};
use macroquad::miniquad::{Comparison, CullFace, PipelineParams, UniformDesc, UniformType};
use macroquad::prelude::*;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use uuid::Uuid;
use viz_audio::FeatureFrame;
use viz_contract::BindingTarget;
use viz_package::{load_and_validate_package, LoadOutcome};
use viz_runtime::BindingEvaluator;

const VERT_SHADER: &str = r#"#version 100
attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;
attribute vec4 normal;

varying vec3 vWorldPos;
varying vec3 vWorldNormal;
varying vec2 vUv;

uniform mat4 uModel;
uniform mat4 uNormalMat;
uniform mat4 uViewProj;

void main() {
    vec4 wp = uModel * vec4(position, 1.0);
    vWorldPos = wp.xyz;
    vWorldNormal = normalize((uNormalMat * vec4(normal.xyz, 0.0)).xyz);
    vUv = texcoord;
    gl_Position = uViewProj * wp;
}
"#;

const FRAG_SHADER: &str = r#"#version 100
precision highp float;

varying vec3 vWorldPos;
varying vec3 vWorldNormal;
varying vec2 vUv;

uniform vec3 uCamPos;
uniform vec4 uBaseColor;
uniform float uMetallic;
uniform float uRoughness;
uniform vec3 uEmissive;
uniform float uEmissiveMult;
uniform float uTime;
uniform float uBass;
uniform float uBeat;
uniform float uCorePulse;
uniform float uReactiveEnergy;

float hash31(vec3 p) {
    p = fract(p * 0.1031);
    p += dot(p, p.yzx + 33.33);
    return fract((p.x + p.y) * p.z);
}

float noise3(vec3 x) {
    vec3 i = floor(x);
    vec3 f = fract(x);
    f = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(mix(hash31(i + vec3(0,0,0)), hash31(i + vec3(1,0,0)), f.x),
            mix(hash31(i + vec3(0,1,0)), hash31(i + vec3(1,1,0)), f.x), f.y),
        mix(mix(hash31(i + vec3(0,0,1)), hash31(i + vec3(1,0,1)), f.x),
            mix(hash31(i + vec3(0,1,1)), hash31(i + vec3(1,1,1)), f.x), f.y), f.z);
}

float fbm(vec3 p) {
    float v = 0.0;
    float a = 0.5;
    for (int i = 0; i < 4; i++) {
        v += a * noise3(p);
        p *= 2.05;
        a *= 0.5;
    }
    return v;
}

vec3 aces(vec3 x) {
    return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), 0.0, 1.0);
}

void main() {
    vec3 N = normalize(vWorldNormal);
    vec3 V = normalize(uCamPos - vWorldPos);
    float ndotv = max(dot(N, V), 0.0);

    // Data-driven emissive energy shader for any node with a material.emissionMultiplier binding
    // and non-metallic surface (tinted by the package's own emissiveFactor color).
    if (uReactiveEnergy > 0.5) {
        vec3 tint = normalize(max(uEmissive, vec3(0.05)));
        vec3 p = normalize(vWorldPos) * 4.4 + vec3(uTime * 0.45, -uTime * 0.3, uTime * 0.25);
        float n1 = fbm(p);
        float n2 = fbm(p * 2.1 - vec3(n1 * 2.4, uTime * 0.55, -n1 * 1.6));
        float veins = pow(clamp(1.0 - abs(n2 * 2.0 - 1.0), 0.0, 1.0), 3.6);
        float fresnel = pow(1.0 - ndotv, 2.2);
        vec3 deep = tint * 0.22;
        vec3 mid  = tint * 1.15;
        vec3 hot  = mix(tint, vec3(1.0), 0.72) * 1.75;
        vec3 col = mix(deep, mid, smoothstep(0.22, 0.78, n1)) + hot * veins * (0.75 + 0.55 * uBeat);
        col += tint * fresnel * 1.05;
        col *= (0.78 + 0.18 * (uCorePulse - 1.0) + 0.22 * uBeat);
        gl_FragColor = vec4(pow(aces(col), vec3(1.0 / 2.2)), 1.0);
        return;
    }

    float rough = clamp(uRoughness, 0.08, 0.95);
    float shininess = mix(96.0, 8.0, rough * rough);
    vec3 base = uBaseColor.rgb;
    vec3 F0 = mix(vec3(0.04), base, clamp(uMetallic, 0.0, 1.0));
    vec3 fresnel = F0 + (1.0 - F0) * pow(1.0 - ndotv, 5.0);

    vec3 color = base * (1.0 - uMetallic * 0.85) * 0.06;

    // 1. Central point light (tracks bass/beat energy)
    vec3 toCore = -vWorldPos;
    float dCore = max(length(toCore), 0.35);
    vec3 Lc = toCore / dCore;
    float attCore = 3.8 / (1.0 + 0.55 * dCore * dCore);
    float ndlC = max(dot(N, Lc), 0.0);
    vec3 Hc = normalize(Lc + V);
    float specC = pow(max(dot(N, Hc), 0.0), shininess);
    vec3 coreLightCol = vec3(0.05, 0.68, 1.0) * (0.9 + uBass * 0.55 + uBeat * 0.85);
    color += coreLightCol * attCore * (base * (1.0 - uMetallic * 0.78) * ndlC + fresnel * specC * 1.9);

    // 2. Top cool studio key light
    vec3 Lk = normalize(vec3(0.15, 0.82, 0.55));
    float ndlK = max(dot(N, Lk), 0.0);
    vec3 Hk = normalize(Lk + V);
    float specK = pow(max(dot(N, Hk), 0.0), shininess * 0.85);
    color += vec3(0.72, 0.86, 1.0) * 0.85 * (base * (1.0 - uMetallic * 0.72) * ndlK + fresnel * specK * 1.35);

    // 3. Left & right metallic rim lights
    vec3 Ll = normalize(vec3(-0.92, 0.32, 0.35));
    vec3 Hl = normalize(Ll + V);
    color += vec3(0.35, 0.75, 1.0) * 0.85 * (base * 0.25 * max(dot(N, Ll), 0.0) + fresnel * pow(max(dot(N, Hl), 0.0), shininess));

    vec3 Lr = normalize(vec3(0.92, 0.28, 0.35));
    vec3 Hr = normalize(Lr + V);
    color += vec3(0.45, 0.80, 1.0) * 0.85 * (base * 0.25 * max(dot(N, Hr), 0.0) + fresnel * pow(max(dot(N, Hr), 0.0), shininess));

    // Rim silhouette lift for dark metallic edges
    color += vec3(0.08, 0.28, 0.45) * pow(1.0 - ndotv, 3.2) * (0.35 + 0.65 * uMetallic);

    // Emissive contribution
    color += uEmissive * uEmissiveMult;

    gl_FragColor = vec4(pow(aces(color), vec3(1.0 / 2.2)), 1.0);
}
"#;

struct Particle {
    pos: Vec3,
    vel: Vec3,
    age: f32,
    life: f32,
}

struct RingEffect {
    id: String,
    anchor_uuid: Uuid,
    radius: f32,
    capacity: usize,
    base_spawn_rate: f32,
    spawn_rate: f32,
    lifetime: f32,
    speed: f32,
    size: f32,
    color: [f32; 3],
    accum: f32,
    rng: u64,
    particles: Vec<Particle>,
}

impl RingEffect {
    fn rand(&mut self) -> f32 {
        let mut x = self.rng;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rng = x;
        ((x.wrapping_mul(0x2545_F491_4F6C_DD1D)) >> 40) as f32 / (1u64 << 24) as f32
    }

    fn step(&mut self, dt: f32, anchor: Vec3) {
        let mut i = 0;
        while i < self.particles.len() {
            let p = &mut self.particles[i];
            p.age += dt;
            if p.age >= p.life {
                self.particles.swap_remove(i);
            } else {
                p.pos += p.vel * dt;
                i += 1;
            }
        }
        self.accum += self.spawn_rate.max(0.0) * dt;
        let to_spawn = self.accum.floor() as usize;
        self.accum -= to_spawn as f32;
        let max_live = self.capacity.min(2500);
        for _ in 0..to_spawn {
            if self.particles.len() >= max_live {
                break;
            }
            let a = self.rand() * std::f32::consts::TAU;
            let elev = (self.rand() - 0.5) * 0.45;
            let ca = a.cos();
            let sa = a.sin();
            let r = self.radius * (0.9 + 0.25 * self.rand());
            let pos = anchor + vec3(ca * r, elev, sa * r);
            let dir = vec3(ca, elev * 0.4, sa).normalize_or_zero();
            let jitter = 0.65 + 0.7 * self.rand();
            self.particles.push(Particle {
                pos,
                vel: dir * self.speed * jitter,
                age: 0.0,
                life: self.lifetime.max(0.1),
            });
        }
    }
}

struct GpuChunk {
    mesh: macroquad::models::Mesh,
    material_index: Option<usize>,
}

pub struct VizTheme {
    id_static: &'static str,
    title_static: &'static str,
    background: Color,
    duration_seconds: f64,
    loop_anim: bool,
    bloom_enabled: bool,
    bloom_intensity: f32,
    scene: GlbScene,
    gpu_meshes: Vec<Vec<GpuChunk>>,
    evaluator: BindingEvaluator,
    emissive_bound_nodes: HashSet<Uuid>,
    effects: Vec<RingEffect>,
    material: Option<Material>,
    time: f64,
    yaw: f32,
    pitch: f32,
    distance: f32,
    default_distance: f32,
    default_target: Vec3,
    default_yfov: f32,
    node_uuid_map: HashMap<Uuid, usize>,
}

fn leak_str(s: String) -> &'static str {
    Box::leak(s.into_boxed_str())
}

fn linear_to_srgb_f32(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

fn sample_vec3(times: &[f32], vals: &[Vec3], t: f32) -> Vec3 {
    if vals.is_empty() {
        return Vec3::ZERO;
    }
    if t <= times[0] || times.len() == 1 {
        return vals[0];
    }
    let last = times.len() - 1;
    if t >= times[last] {
        return vals[last];
    }
    let idx = times.partition_point(|&x| x <= t).saturating_sub(1);
    let t0 = times[idx];
    let t1 = times[idx + 1];
    let f = if (t1 - t0).abs() > 1e-6 {
        (t - t0) / (t1 - t0)
    } else {
        0.0
    };
    vals[idx].lerp(vals[idx + 1], f.clamp(0.0, 1.0))
}

fn sample_quat(times: &[f32], vals: &[Quat], t: f32) -> Quat {
    if vals.is_empty() {
        return Quat::IDENTITY;
    }
    if t <= times[0] || times.len() == 1 {
        return vals[0];
    }
    let last = times.len() - 1;
    if t >= times[last] {
        return vals[last];
    }
    let idx = times.partition_point(|&x| x <= t).saturating_sub(1);
    let t0 = times[idx];
    let t1 = times[idx + 1];
    let f = if (t1 - t0).abs() > 1e-6 {
        (t - t0) / (t1 - t0)
    } else {
        0.0
    };
    vals[idx].slerp(vals[idx + 1], f.clamp(0.0, 1.0))
}

fn build_gpu_meshes(scene: &GlbScene) -> Vec<Vec<GpuChunk>> {
    let mut out = Vec::with_capacity(scene.meshes.len());
    for mesh in &scene.meshes {
        let mut chunks = Vec::new();
        for prim in &mesh.primitives {
            // Keep each draw call within macroquad's per-batch index limit (~5000).
            let max_tris = 1_500usize;
            for tri_block in prim.indices.chunks(max_tris * 3) {
                let mut remap: HashMap<u32, u16> = HashMap::new();
                let mut vertices: Vec<Vertex> = Vec::new();
                let mut indices: Vec<u16> = Vec::with_capacity(tri_block.len());
                for &src in tri_block {
                    let dst = if let Some(&existing) = remap.get(&src) {
                        existing
                    } else {
                        let p = prim.positions[src as usize];
                        let n = prim.normals[src as usize];
                        let new_i = vertices.len() as u16;
                        vertices.push(Vertex {
                            position: Vec3::from_array(p),
                            uv: Vec2::ZERO,
                            color: [255, 255, 255, 255],
                            normal: Vec4::new(n[0], n[1], n[2], 0.0),
                        });
                        remap.insert(src, new_i);
                        new_i
                    };
                    indices.push(dst);
                }
                chunks.push(GpuChunk {
                    mesh: macroquad::models::Mesh {
                        vertices,
                        indices,
                        texture: None,
                    },
                    material_index: prim.material_index,
                });
            }
        }
        out.push(chunks);
    }
    out
}

fn create_pbr_material() -> Option<Material> {
    let params = MaterialParams {
        pipeline_params: PipelineParams {
            depth_write: true,
            depth_test: Comparison::LessOrEqual,
            cull_face: CullFace::Nothing,
            ..Default::default()
        },
        uniforms: vec![
            UniformDesc::new("uModel", UniformType::Mat4),
            UniformDesc::new("uNormalMat", UniformType::Mat4),
            UniformDesc::new("uViewProj", UniformType::Mat4),
            UniformDesc::new("uCamPos", UniformType::Float3),
            UniformDesc::new("uBaseColor", UniformType::Float4),
            UniformDesc::new("uMetallic", UniformType::Float1),
            UniformDesc::new("uRoughness", UniformType::Float1),
            UniformDesc::new("uEmissive", UniformType::Float3),
            UniformDesc::new("uEmissiveMult", UniformType::Float1),
            UniformDesc::new("uTime", UniformType::Float1),
            UniformDesc::new("uBass", UniformType::Float1),
            UniformDesc::new("uBeat", UniformType::Float1),
            UniformDesc::new("uCorePulse", UniformType::Float1),
            UniformDesc::new("uReactiveEnergy", UniformType::Float1),
        ],
        ..Default::default()
    };
    load_material(
        ShaderSource::Glsl {
            vertex: VERT_SHADER,
            fragment: FRAG_SHADER,
        },
        params,
    )
    .ok()
}

/// Convert live desktop `AudioFrame` into the canonical VPF v1.0 `FeatureFrame`.
fn to_feature_frame(frame: &AudioFrame, time_seconds: f64) -> FeatureFrame {
    FeatureFrame {
        sample_index: (time_seconds * 48_000.0) as u64,
        time_seconds,
        sample_rate: 48_000,
        bands: [
            (frame.bass * 1.1).clamp(0.0, 1.0),
            frame.bass.clamp(0.0, 1.0),
            (frame.bass * 0.45 + frame.mid * 0.55).clamp(0.0, 1.0),
            frame.mid.clamp(0.0, 1.0),
            (frame.mid * 0.45 + frame.treble * 0.55).clamp(0.0, 1.0),
            frame.treble.clamp(0.0, 1.0),
        ],
        rms: frame.energy.clamp(0.0, 1.0),
        kick: frame.beat.clamp(0.0, 1.0),
        onset: frame.beat.max(frame.motion * 0.7).clamp(0.0, 1.0),
        beat: 0.0,
    }
}

impl VizTheme {
    /// Load and strictly validate any VPF v1.0 `.viz` package using the single shared engine stack.
    pub fn load_from_path(path: &Path) -> Result<Self, String> {
        let pkg = match load_and_validate_package(path) {
            LoadOutcome::Valid(p) => p,
            LoadOutcome::Invalid(report) => {
                let first = report
                    .errors
                    .first()
                    .map(|e| format!("[{}] {}: {}", e.code, e.path, e.message))
                    .unwrap_or_else(|| "invalid package".to_string());
                return Err(first);
            }
        };

        let m = &pkg.manifest;
        let bg = m.render.background_linear;
        let background = Color::new(
            linear_to_srgb_f32(bg[0]),
            linear_to_srgb_f32(bg[1]),
            linear_to_srgb_f32(bg[2]),
            1.0,
        );

        let scene = parse_glb(&pkg.scene_glb)?;
        let mut node_uuid_map = HashMap::new();
        for (idx, n) in scene.nodes.iter().enumerate() {
            if let Some(vid) = &n.viz_id {
                if let Ok(uuid) = Uuid::parse_str(vid) {
                    node_uuid_map.insert(uuid, idx);
                }
            }
        }

        // Track nodes with reactive emission bindings (data-driven, zero node-name assumptions)
        let mut emissive_bound_nodes = HashSet::new();
        for b in &m.bindings {
            if let BindingTarget::Node { node, property } = &b.target {
                if property == "material.emissionMultiplier" {
                    emissive_bound_nodes.insert(*node);
                }
            }
        }

        // Build canonical particle.ring@1 emitters directly from validated manifest
        let mut effects = Vec::new();
        let seed = (m.controls.seed as u64).max(1);
        for (idx, e) in m.effects.iter().enumerate() {
            if e.effect_type != "particle.ring@1" {
                continue;
            }
            let p = &e.params;
            let color = p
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
            effects.push(RingEffect {
                id: e.id.clone(),
                anchor_uuid: e.anchor,
                radius: p.get("radius").and_then(|v| v.as_f64()).unwrap_or(1.8) as f32,
                capacity: p.get("capacity").and_then(|v| v.as_u64()).unwrap_or(20_000) as usize,
                base_spawn_rate: base_rate,
                spawn_rate: base_rate,
                lifetime: p
                    .get("lifetimeSeconds")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(2.0) as f32,
                speed: p.get("speed").and_then(|v| v.as_f64()).unwrap_or(0.7) as f32,
                size: p.get("size").and_then(|v| v.as_f64()).unwrap_or(0.02) as f32,
                color,
                accum: 0.0,
                rng: seed
                    .wrapping_mul(0x9E37_79B9_7F4A_7C15)
                    .wrapping_add(idx as u64 + 1),
                particles: Vec::new(),
            });
        }

        // Camera framing directly from manifest camera UUID
        let mut default_distance = 13.0_f32;
        let mut default_yfov = 0.44_f32;
        if let Some(&cam_idx) = node_uuid_map.get(&m.render.camera) {
            let cn = &scene.nodes[cam_idx];
            let d = cn.translation.length();
            if d > 1.0 && d < 50.0 {
                default_distance = d * 1.18;
            }
            if let Some(ci) = cn.camera_index {
                if let Some(cam) = scene.cameras.get(ci) {
                    default_yfov = cam.yfov.clamp(0.25, 1.3);
                }
            }
        }

        let evaluator = BindingEvaluator::from_manifest(m);
        let gpu_meshes = build_gpu_meshes(&scene);
        Ok(Self {
            id_static: leak_str(m.id.clone()),
            title_static: leak_str(m.title.clone()),
            background,
            duration_seconds: m.timeline.duration_seconds.max(0.1),
            loop_anim: m.timeline.loop_flag,
            bloom_enabled: m.render.bloom.enabled,
            bloom_intensity: m.render.bloom.intensity,
            scene,
            gpu_meshes,
            evaluator,
            emissive_bound_nodes,
            effects,
            material: None,
            time: 0.0,
            yaw: 0.0,
            pitch: 0.04,
            distance: default_distance,
            default_distance,
            default_target: vec3(0.0, -0.22, 0.0),
            default_yfov,
            node_uuid_map,
        })
    }

    fn compute_world_matrices(
        &self,
        t_anim: f32,
        desired: &viz_runtime::DesiredState,
    ) -> Vec<Mat4> {
        let count = self.scene.nodes.len();
        let mut local_t: Vec<Vec3> = self.scene.nodes.iter().map(|n| n.translation).collect();
        let mut local_r: Vec<Quat> = self.scene.nodes.iter().map(|n| n.rotation).collect();
        let mut local_s: Vec<Vec3> = self.scene.nodes.iter().map(|n| n.scale).collect();

        for anim in &self.scene.animations {
            let sample_t = if anim.duration > 0.0 {
                t_anim.rem_euclid(anim.duration)
            } else {
                0.0
            };
            for ch in &anim.channels {
                if ch.node_index >= count {
                    continue;
                }
                match &ch.output {
                    AnimOutput::Translation(v) => {
                        local_t[ch.node_index] = sample_vec3(&ch.times, v, sample_t);
                    }
                    AnimOutput::Rotation(q) => {
                        local_r[ch.node_index] = sample_quat(&ch.times, q, sample_t);
                    }
                    AnimOutput::Scale(s) => {
                        local_s[ch.node_index] = sample_vec3(&ch.times, s, sample_t);
                    }
                }
            }
        }

        for (uuid, ns) in &desired.nodes {
            if let Some(&idx) = self.node_uuid_map.get(uuid) {
                local_t[idx] += Vec3::from_array(ns.translation_offset);
                local_s[idx] *= ns.scale_uniform.clamp(0.05, 10.0);
                let ro = Vec3::from_array(ns.rotation_offset);
                if ro.length_squared() > 0.0 {
                    let qx = Quat::from_rotation_x(ro.x);
                    let qy = Quat::from_rotation_y(ro.y);
                    let qz = Quat::from_rotation_z(ro.z);
                    local_r[idx] = (local_r[idx] * qz * qy * qx).normalize();
                }
            }
        }

        let mut world = vec![Mat4::IDENTITY; count];
        fn visit(
            idx: usize,
            parent_m: Mat4,
            nodes: &[crate::viz::glb::GlbNode],
            lt: &[Vec3],
            lr: &[Quat],
            ls: &[Vec3],
            world: &mut [Mat4],
        ) {
            let lm = Mat4::from_scale_rotation_translation(ls[idx], lr[idx], lt[idx]);
            let wm = parent_m * lm;
            world[idx] = wm;
            for &ch in &nodes[idx].children {
                visit(ch, wm, nodes, lt, lr, ls, world);
            }
        }
        for &r in &self.scene.roots {
            visit(
                r,
                Mat4::IDENTITY,
                &self.scene.nodes,
                &local_t,
                &local_r,
                &local_s,
                &mut world,
            );
        }
        world
    }

    fn update_camera(&mut self) {
        if is_mouse_button_down(MouseButton::Left) {
            let d = mouse_delta_position();
            self.yaw -= d.x * 2.6;
            self.pitch = (self.pitch - d.y * 1.8).clamp(-0.6, 1.25);
        }
        let (_, wy) = mouse_wheel();
        if wy.abs() > 0.01 {
            self.distance = (self.distance - wy * 0.75).clamp(4.0, 26.0);
        }
        if is_key_pressed(KeyCode::R) {
            self.yaw = 0.0;
            self.pitch = 0.04;
            self.distance = self.default_distance;
        }
    }
}

impl VisualizerTheme for VizTheme {
    fn id(&self) -> &'static str {
        self.id_static
    }

    fn name(&self) -> &'static str {
        self.title_static
    }

    fn category(&self) -> ThemeCategory {
        ThemeCategory::ThreeD
    }

    fn clear_color(&self, _frame: &AudioFrame) -> Color {
        self.background
    }

    fn render_custom(&mut self, frame: &AudioFrame, _engine: &ShaderEngine) {
        let dt = get_frame_time().min(0.05).max(0.001);
        self.time += dt as f64;
        if self.loop_anim && self.time >= self.duration_seconds {
            self.time %= self.duration_seconds;
        }
        self.update_camera();

        if self.material.is_none() {
            self.material = create_pbr_material();
        }

        // Evaluate bindings via the SINGLE canonical `viz-runtime` BindingEvaluator
        let ff = to_feature_frame(frame, self.time);
        let desired = self.evaluator.step(&ff, dt, self.time);
        let core_pulse = desired
            .nodes
            .values()
            .map(|n| n.scale_uniform)
            .fold(1.0_f32, f32::max);

        let world = self.compute_world_matrices(self.time as f32, &desired);

        // Build reverse lookup: node index -> Uuid (cheap map built per active nodes)
        let mut idx_to_uuid: HashMap<usize, Uuid> = HashMap::new();
        for (&u, &i) in &self.node_uuid_map {
            idx_to_uuid.insert(i, u);
        }

        let w = screen_width().max(1.0);
        let h = screen_height().max(1.0);
        let aspect = w / h;
        let cam_pos = self.default_target
            + vec3(
                self.yaw.sin() * self.pitch.cos() * self.distance,
                self.pitch.sin() * self.distance,
                self.yaw.cos() * self.pitch.cos() * self.distance,
            );
        let cam3d = Camera3D {
            position: cam_pos,
            target: self.default_target,
            up: vec3(0.0, 1.0, 0.0),
            fovy: self.default_yfov,
            aspect: Some(aspect),
            projection: Projection::Perspective,
            z_near: 0.1,
            z_far: 120.0,
            ..Default::default()
        };
        set_camera(&cam3d);
        let view_proj = cam3d.matrix();

        if let Some(mat) = &self.material {
            gl_use_material(mat);
            mat.set_uniform("uViewProj", view_proj);
            mat.set_uniform("uCamPos", cam_pos);
            mat.set_uniform("uTime", self.time as f32);
            mat.set_uniform("uBass", frame.bass);
            mat.set_uniform("uBeat", frame.beat);
            mat.set_uniform("uCorePulse", core_pulse);

            let default_mat = GlbMaterial::default();
            for (n_idx, node) in self.scene.nodes.iter().enumerate() {
                let mesh_idx = match node.mesh_index {
                    Some(i) => i,
                    None => continue,
                };
                let chunks = match self.gpu_meshes.get(mesh_idx) {
                    Some(c) => c,
                    None => continue,
                };
                let node_uuid = idx_to_uuid.get(&n_idx).copied();
                let em_mult = node_uuid
                    .and_then(|u| desired.nodes.get(&u))
                    .map(|ns| ns.emission_multiplier)
                    .unwrap_or(1.0);
                let has_reactive_em = node_uuid
                    .map(|u| self.emissive_bound_nodes.contains(&u))
                    .unwrap_or(false);

                let model = world[n_idx];
                let normal_mat = model.inverse().transpose();
                mat.set_uniform("uModel", model);
                mat.set_uniform("uNormalMat", normal_mat);

                for ch in chunks {
                    let m = ch
                        .material_index
                        .and_then(|i| self.scene.materials.get(i))
                        .unwrap_or(&default_mat);
                    let reactive_energy = if has_reactive_em && m.metallic < 0.25 {
                        1.0_f32
                    } else {
                        0.0_f32
                    };
                    mat.set_uniform("uBaseColor", Vec4::from_array(m.base_color));
                    mat.set_uniform("uMetallic", m.metallic);
                    mat.set_uniform("uRoughness", m.roughness);
                    let em = Vec3::from_array(m.emissive) * m.emissive_strength;
                    mat.set_uniform("uEmissive", em);
                    mat.set_uniform("uEmissiveMult", em_mult);
                    mat.set_uniform("uReactiveEnergy", reactive_energy);
                    draw_mesh(&ch.mesh);
                    unsafe {
                        get_internal_gl().flush();
                    }
                }
            }
            gl_use_default_material();
        }

        // Update particle.ring@1 effects
        for eff in &mut self.effects {
            if let Some(&rate) = desired.effect_spawn_rates.get(&eff.id) {
                eff.spawn_rate = rate;
            } else {
                eff.spawn_rate = eff.base_spawn_rate;
            }
            let anchor = self
                .node_uuid_map
                .get(&eff.anchor_uuid)
                .map(|&i| world[i].transform_point3(Vec3::ZERO))
                .unwrap_or(Vec3::ZERO);
            eff.step(dt, anchor);
        }

        // Render round particles & bloom halo from manifest render config
        set_default_camera();
        let cx = w * 0.5;
        let cy = h * 0.5 + 8.0;
        for eff in &self.effects {
            for p in &eff.particles {
                let clip = view_proj * p.pos.extend(1.0);
                if clip.w <= 0.1 {
                    continue;
                }
                let ndc = clip.truncate() / clip.w;
                if ndc.x.abs() > 1.08 || ndc.y.abs() > 1.08 {
                    continue;
                }
                let sx = (ndc.x * 0.5 + 0.5) * w;
                let sy = (1.0 - (ndc.y * 0.5 + 0.5)) * h;
                let life_t = (1.0 - p.age / p.life).clamp(0.0, 1.0);
                let px_r = (eff.size * h * 1.45 / clip.w).clamp(1.0, 3.8);
                let c = Color::new(
                    (eff.color[0] * 1.8 + 0.1).clamp(0.0, 1.0),
                    (eff.color[1] * 1.6 + 0.15).clamp(0.0, 1.0),
                    (eff.color[2] * 1.2 + 0.2).clamp(0.0, 1.0),
                    life_t * 0.72,
                );
                draw_circle(sx, sy, px_r, c);
            }
        }
        if self.bloom_enabled && self.bloom_intensity > 0.0 {
            let halo_r = h.min(w) * (0.16 + frame.bass * 0.04 + frame.beat * 0.03);
            let alpha = (0.025 + frame.beat * 0.03) * (0.4 + self.bloom_intensity * 2.0);
            draw_circle(cx, cy, halo_r, Color::new(0.02, 0.52, 1.0, alpha.min(0.12)));
        }
    }
}

pub fn discover_viz_packages() -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut search_dirs = vec![PathBuf::from("dist")];
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            search_dirs.push(dir.join("dist"));
            if let Some(p1) = dir.parent() {
                search_dirs.push(p1.join("dist"));
                if let Some(p2) = p1.parent() {
                    search_dirs.push(p2.join("dist"));
                }
            }
        }
    }
    let mut seen = HashSet::new();
    for dir in search_dirs {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            if p.extension().and_then(|e| e.to_str()) == Some("viz") {
                if let Ok(canon) = p.canonicalize() {
                    if seen.insert(canon) {
                        found.push(p);
                    }
                }
            }
        }
    }
    found.sort();
    found
}
