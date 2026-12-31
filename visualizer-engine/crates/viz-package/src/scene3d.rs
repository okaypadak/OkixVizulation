//! Renderer-agnostic GLB 2.0 3D scene, material, light, camera, and animation extractor.

use std::collections::HashMap;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct TextureRgba {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl TextureRgba {
    fn sample_bytes(&self, u: f32, v: f32) -> [u8; 4] {
        if self.width == 0 || self.height == 0 || self.pixels.is_empty() {
            return [255; 4];
        }
        let wu = u.rem_euclid(1.0);
        let wv = v.rem_euclid(1.0);
        let x = ((wu * self.width as f32) as u32).min(self.width - 1);
        let y = ((wv * self.height as f32) as u32).min(self.height - 1);
        let off = ((y * self.width + x) * 4) as usize;
        self.pixels[off..off + 4].try_into().unwrap()
    }

    pub fn sample_linear(&self, u: f32, v: f32) -> [f32; 4] {
        self.sample_bytes(u, v).map(|byte| f32::from(byte) / 255.0)
    }

    pub fn sample_srgb_to_linear(&self, u: f32, v: f32) -> [f32; 4] {
        static SRGB: std::sync::OnceLock<[f32; 256]> = std::sync::OnceLock::new();
        let lut = SRGB.get_or_init(|| std::array::from_fn(|b| {
            let s = b as f32 / 255.0;
            if s <= 0.04045 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        }));
        let [r, g, b, a] = self.sample_bytes(u, v);
        [lut[r as usize], lut[g as usize], lut[b as usize], f32::from(a) / 255.0]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlphaMode {
    Opaque,
    Mask,
    Blend,
}

#[derive(Debug, Clone, Copy)]
pub struct FlipbookConfig {
    pub cols: u32,
    pub rows: u32,
    pub fps: f32,
}

#[derive(Debug, Clone)]
pub struct Material3D {
    pub base_color: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
    pub emissive: [f32; 3],
    pub alpha_mode: AlphaMode,
    pub alpha_cutoff: f32,
    pub additive: bool,
    pub unlit: bool,
    pub flipbook: Option<FlipbookConfig>,
    pub base_color_texture: Option<usize>,
    pub emissive_texture: Option<usize>,
    pub metallic_roughness_texture: Option<usize>,
    pub occlusion_texture: Option<usize>,
    pub occlusion_strength: f32,
    pub normal_texture: Option<usize>,
    pub normal_scale: f32,
}

impl Default for Material3D {
    fn default() -> Self {
        Self {
            base_color: [1.0; 4],
            metallic: 1.0,
            roughness: 1.0,
            emissive: [0.0, 0.0, 0.0],
            alpha_mode: AlphaMode::Opaque,
            alpha_cutoff: 0.5,
            additive: false,
            unlit: false,
            flipbook: None,
            base_color_texture: None,
            emissive_texture: None,
            metallic_roughness_texture: None,
            occlusion_texture: None,
            occlusion_strength: 1.0,
            normal_texture: None,
            normal_scale: 1.0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Primitive3D {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
    pub material_index: Option<usize>,
}

#[derive(Debug, Clone)]
pub struct Camera3D {
    pub yfov: f32,
    pub znear: f32,
    pub zfar: f32,
}

impl Default for Camera3D {
    fn default() -> Self {
        Self {
            yfov: std::f32::consts::FRAC_PI_4,
            znear: 0.1,
            zfar: 100.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LightKind {
    Directional,
    Point,
    Spot,
}

#[derive(Debug, Clone)]
pub struct Light3D {
    pub kind: LightKind,
    pub color: [f32; 3],
    pub intensity: f32,
}

#[derive(Debug, Clone)]
pub struct Node3D {
    pub index: usize,
    pub viz_id: Option<Uuid>,
    pub children: Vec<usize>,
    pub translation: [f32; 3],
    pub rotation: [f32; 4], // xyzw
    pub scale: [f32; 3],
    pub mesh_index: Option<usize>,
    pub camera_index: Option<usize>,
    pub light_index: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnimPath {
    Translation,
    Rotation,
    Scale,
}

#[derive(Debug, Clone)]
pub struct AnimChannel {
    pub target_node: usize,
    pub path: AnimPath,
    pub times: Vec<f32>,
    pub values: Vec<f32>, // 3 floats per keyframe (translation/scale) or 4 (rotation xyzw)
    pub step: bool,
}

#[derive(Debug, Clone)]
pub struct AnimationClip3D {
    pub channels: Vec<AnimChannel>,
}

#[derive(Debug, Clone)]
pub struct DecodedScene {
    pub root_nodes: Vec<usize>,
    pub nodes: Vec<Node3D>,
    pub node_by_uuid: HashMap<Uuid, usize>,
    pub meshes: Vec<Vec<Primitive3D>>,
    pub materials: Vec<Material3D>,
    pub textures: Vec<TextureRgba>,
    pub cameras: Vec<Camera3D>,
    pub lights: Vec<Light3D>,
    pub animations: Vec<AnimationClip3D>,
}

fn read_u32_le(data: &[u8], off: usize) -> Option<u32> {
    let s = data.get(off..off + 4)?;
    Some(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn read_f32_le(data: &[u8], off: usize) -> Option<f32> {
    let s = data.get(off..off + 4)?;
    Some(f32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn read_accessor_f32(
    gltf: &serde_json::Value,
    bin: &[u8],
    acc_idx: usize,
    comps: usize,
) -> Vec<f32> {
    let Some(acc) = gltf.get("accessors").and_then(|a| a.get(acc_idx)) else {
        return Vec::new();
    };
    let Some(bv_idx) = acc.get("bufferView").and_then(|v| v.as_u64()).map(|u| u as usize) else {
        return Vec::new();
    };
    let Some(bv) = gltf.get("bufferViews").and_then(|b| b.get(bv_idx)) else {
        return Vec::new();
    };
    let bv_off = bv.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let acc_off = acc.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let count = acc.get("count").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let comp_type = acc.get("componentType").and_then(|v| v.as_u64()).unwrap_or(5126);
    if comp_type != 5126 {
        return Vec::new();
    }
    let stride = bv
        .get("byteStride")
        .and_then(|v| v.as_u64())
        .map(|u| u as usize)
        .unwrap_or(comps * 4);
    let base = bv_off + acc_off;
    let mut out = Vec::with_capacity(count * comps);
    for i in 0..count {
        let row = base + i * stride;
        for c in 0..comps {
            out.push(read_f32_le(bin, row + c * 4).unwrap_or(0.0));
        }
    }
    out
}

fn read_accessor_indices(gltf: &serde_json::Value, bin: &[u8], acc_idx: usize) -> Vec<u32> {
    let Some(acc) = gltf.get("accessors").and_then(|a| a.get(acc_idx)) else {
        return Vec::new();
    };
    let Some(bv_idx) = acc.get("bufferView").and_then(|v| v.as_u64()).map(|u| u as usize) else {
        return Vec::new();
    };
    let Some(bv) = gltf.get("bufferViews").and_then(|b| b.get(bv_idx)) else {
        return Vec::new();
    };
    let bv_off = bv.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let acc_off = acc.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let count = acc.get("count").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let comp_type = acc.get("componentType").and_then(|v| v.as_u64()).unwrap_or(5123);
    let base = bv_off + acc_off;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let val = match comp_type {
            5121 => bin.get(base + i).copied().map(|b| b as u32),
            5123 => bin
                .get(base + i * 2..base + i * 2 + 2)
                .map(|s| u16::from_le_bytes([s[0], s[1]]) as u32),
            5125 => read_u32_le(bin, base + i * 4),
            _ => None,
        };
        if let Some(v) = val {
            out.push(v);
        }
    }
    out
}

fn compute_flat_normals(positions: &[[f32; 3]], indices: &[u32]) -> Vec<[f32; 3]> {
    let mut normals = vec![[0.0_f32, 0.0, 0.0]; positions.len()];
    for tri in indices.chunks_exact(3) {
        let (a, b, c) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if a >= positions.len() || b >= positions.len() || c >= positions.len() {
            continue;
        }
        let pa = positions[a];
        let pb = positions[b];
        let pc = positions[c];
        let ab = [pb[0] - pa[0], pb[1] - pa[1], pb[2] - pa[2]];
        let ac = [pc[0] - pa[0], pc[1] - pa[1], pc[2] - pa[2]];
        let n = [
            ab[1] * ac[2] - ab[2] * ac[1],
            ab[2] * ac[0] - ab[0] * ac[2],
            ab[0] * ac[1] - ab[1] * ac[0],
        ];
        for idx in [a, b, c] {
            normals[idx][0] += n[0];
            normals[idx][1] += n[1];
            normals[idx][2] += n[2];
        }
    }
    for n in &mut normals {
        let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        if len > 1e-6 {
            n[0] /= len;
            n[1] /= len;
            n[2] /= len;
        } else {
            *n = [0.0, 1.0, 0.0];
        }
    }
    normals
}

fn mat4_from_trs(t: [f32; 3], r: [f32; 4], s: [f32; 3]) -> [[f32; 4]; 4] {
    let (x, y, z, w) = (r[0], r[1], r[2], r[3]);
    let x2 = x + x;
    let y2 = y + y;
    let z2 = z + z;
    let xx = x * x2;
    let xy = x * y2;
    let xz = x * z2;
    let yy = y * y2;
    let yz = y * z2;
    let zz = z * z2;
    let wx = w * x2;
    let wy = w * y2;
    let wz = w * z2;
    [
        [(1.0 - (yy + zz)) * s[0], (xy + wz) * s[0], (xz - wy) * s[0], 0.0],
        [(xy - wz) * s[1], (1.0 - (xx + zz)) * s[1], (yz + wx) * s[1], 0.0],
        [(xz + wy) * s[2], (yz - wx) * s[2], (1.0 - (xx + yy)) * s[2], 0.0],
        [t[0], t[1], t[2], 1.0],
    ]
}

fn decompose_trs_column_major(m: &[f32; 16]) -> ([f32; 3], [f32; 4], [f32; 3]) {
    let t = [m[12], m[13], m[14]];
    let sx = (m[0] * m[0] + m[1] * m[1] + m[2] * m[2]).sqrt().max(1e-6);
    let sy = (m[4] * m[4] + m[5] * m[5] + m[6] * m[6]).sqrt().max(1e-6);
    let sz = (m[8] * m[8] + m[9] * m[9] + m[10] * m[10]).sqrt().max(1e-6);
    let r00 = m[0] / sx;
    let r01 = m[4] / sy;
    let r02 = m[8] / sz;
    let r10 = m[1] / sx;
    let r11 = m[5] / sy;
    let r12 = m[9] / sz;
    let r20 = m[2] / sx;
    let r21 = m[6] / sy;
    let r22 = m[10] / sz;
    let trace = r00 + r11 + r22;
    let quat = if trace > 0.0 {
        let s = (trace + 1.0).sqrt() * 2.0;
        [(r21 - r12) / s, (r02 - r20) / s, (r10 - r01) / s, 0.25 * s]
    } else if r00 > r11 && r00 > r22 {
        let s = (1.0 + r00 - r11 - r22).sqrt() * 2.0;
        [0.25 * s, (r01 + r10) / s, (r02 + r20) / s, (r21 - r12) / s]
    } else if r11 > r22 {
        let s = (1.0 + r11 - r00 - r22).sqrt() * 2.0;
        [(r01 + r10) / s, 0.25 * s, (r12 + r21) / s, (r02 - r20) / s]
    } else {
        let s = (1.0 + r22 - r00 - r11).sqrt() * 2.0;
        [(r02 + r20) / s, (r12 + r21) / s, 0.25 * s, (r10 - r01) / s]
    };
    (t, quat, [sx, sy, sz])
}

pub fn decode_glb_scene(data: &[u8]) -> Result<DecodedScene, String> {
    if data.len() < 20 {
        return Err("GLB truncated".into());
    }
    let mut off = 12usize;
    let mut json_bytes: Option<&[u8]> = None;
    let mut bin_bytes: &[u8] = &[];
    while off + 8 <= data.len() {
        let len = read_u32_le(data, off).unwrap_or(0) as usize;
        let ty = read_u32_le(data, off + 4).unwrap_or(0);
        off += 8;
        let payload = data.get(off..off + len).ok_or("GLB chunk out of bounds")?;
        off += len;
        if ty == 0x4E4F534A {
            json_bytes = Some(payload);
        } else if ty == 0x004E4942 {
            bin_bytes = payload;
        }
    }
    let jstr = std::str::from_utf8(json_bytes.ok_or("Missing JSON chunk")?)
        .map_err(|_| "Invalid UTF-8")?
        .trim_end_matches(|c| c == ' ' || c == '\0');
    let gltf: serde_json::Value = serde_json::from_str(jstr).map_err(|e| e.to_string())?;

    let mut materials = Vec::new();
    for m in gltf.get("materials").and_then(|v| v.as_array()).into_iter().flatten() {
        let pbr = m.get("pbrMetallicRoughness");
        let base_color = pbr
            .and_then(|p| p.get("baseColorFactor"))
            .and_then(|v| v.as_array())
            .map(|a| {
                [
                    a.first().and_then(|v| v.as_f64()).unwrap_or(1.0) as f32,
                    a.get(1).and_then(|v| v.as_f64()).unwrap_or(1.0) as f32,
                    a.get(2).and_then(|v| v.as_f64()).unwrap_or(1.0) as f32,
                    a.get(3).and_then(|v| v.as_f64()).unwrap_or(1.0) as f32,
                ]
            })
            .unwrap_or([1.0; 4]);
        let metallic = pbr.and_then(|p| p.get("metallicFactor")).and_then(|v| v.as_f64()).unwrap_or(1.0) as f32;
        let roughness = pbr.and_then(|p| p.get("roughnessFactor")).and_then(|v| v.as_f64()).unwrap_or(1.0) as f32;
        let em_strength = m
            .get("extensions")
            .and_then(|e| e.get("KHR_materials_emissive_strength"))
            .and_then(|e| e.get("emissiveStrength"))
            .and_then(|v| v.as_f64())
            .unwrap_or(1.0) as f32;
        let emissive = m
            .get("emissiveFactor")
            .and_then(|v| v.as_array())
            .map(|a| {
                [
                    a.first().and_then(|v| v.as_f64()).unwrap_or(0.0) as f32 * em_strength,
                    a.get(1).and_then(|v| v.as_f64()).unwrap_or(0.0) as f32 * em_strength,
                    a.get(2).and_then(|v| v.as_f64()).unwrap_or(0.0) as f32 * em_strength,
                ]
            })
            .unwrap_or([0.0, 0.0, 0.0]);
        let base_color_texture = pbr
            .and_then(|p| p.get("baseColorTexture"))
            .and_then(|t| t.get("index"))
            .and_then(|v| v.as_u64())
            .map(|u| u as usize);
        let emissive_texture = m
            .get("emissiveTexture")
            .and_then(|t| t.get("index"))
            .and_then(|v| v.as_u64())
            .map(|u| u as usize);
        let texture_index = |info: Option<&serde_json::Value>| {
            info.and_then(|entry| entry.get("index")?.as_u64()).map(|index| index as usize)
        };
        let occlusion = m.get("occlusionTexture");
        let normal = m.get("normalTexture");
        let alpha_mode = match m.get("alphaMode").and_then(|v| v.as_str()) {
            Some("MASK") => AlphaMode::Mask,
            Some("BLEND") => AlphaMode::Blend,
            _ => AlphaMode::Opaque,
        };
        let alpha_cutoff = m.get("alphaCutoff").and_then(|v| v.as_f64()).unwrap_or(0.5) as f32;
        let extras = m.get("extras");
        let flipbook = extras.and_then(|e| e.get("viz_flipbook")).and_then(|fb| {
            let cols = fb.get("cols")?.as_u64()? as u32;
            let rows = fb.get("rows")?.as_u64()? as u32;
            let fps = fb.get("fps").and_then(|v| v.as_f64()).unwrap_or(24.0) as f32;
            if cols > 0 && rows > 0 {
                Some(FlipbookConfig { cols, rows, fps: fps.max(0.1) })
            } else {
                None
            }
        });
        let additive = extras
            .and_then(|e| e.get("viz_additive").or_else(|| e.get("viz_flipbook").and_then(|f| f.get("additive"))))
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let unlit = m.get("extensions").and_then(|e| e.get("KHR_materials_unlit")).is_some()
            || extras.and_then(|e| e.get("viz_unlit")).and_then(|v| v.as_bool()).unwrap_or(false)
            || additive;
        materials.push(Material3D {
            base_color,
            metallic,
            roughness,
            emissive,
            alpha_mode,
            alpha_cutoff,
            additive,
            unlit,
            flipbook,
            base_color_texture,
            emissive_texture,
            metallic_roughness_texture: texture_index(pbr.and_then(|p| p.get("metallicRoughnessTexture"))),
            occlusion_texture: texture_index(occlusion),
            occlusion_strength: occlusion.and_then(|v| v.get("strength")?.as_f64()).unwrap_or(1.0) as f32,
            normal_texture: texture_index(normal),
            normal_scale: normal.and_then(|v| v.get("scale")?.as_f64()).unwrap_or(1.0) as f32,
        });
    }

    // Decode embedded GLB images referenced by textures[] (safe bounds, capped at 4096x4096)
    let images_json = gltf.get("images").and_then(|v| v.as_array());
    let bvs_json = gltf.get("bufferViews").and_then(|v| v.as_array());
    let mut textures = Vec::new();
    for tex in gltf.get("textures").and_then(|v| v.as_array()).into_iter().flatten() {
        let mut decoded = TextureRgba {
            width: 0,
            height: 0,
            pixels: Vec::new(),
        };
        if let Some(src_idx) = tex.get("source").and_then(|v| v.as_u64()).map(|u| u as usize) {
            if let Some(img_obj) = images_json.and_then(|a| a.get(src_idx)) {
                if let Some(bv_idx) = img_obj.get("bufferView").and_then(|v| v.as_u64()).map(|u| u as usize) {
                    if let Some(bv) = bvs_json.and_then(|a| a.get(bv_idx)) {
                        let bo = bv.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                        let bl = bv.get("byteLength").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                        if let Some(slice) = bin_bytes.get(bo..bo.saturating_add(bl)) {
                            if let Ok(img) = image::load_from_memory(slice) {
                                let w = img.width();
                                let h = img.height();
                                if w > 0 && h > 0 && w <= 4096 && h <= 4096 {
                                    let rgba = img.to_rgba8();
                                    decoded = TextureRgba {
                                        width: w,
                                        height: h,
                                        pixels: rgba.into_raw(),
                                    };
                                }
                            }
                        }
                    }
                }
            }
        }
        textures.push(decoded);
    }

    let mut meshes = Vec::new();
    for mesh in gltf.get("meshes").and_then(|v| v.as_array()).into_iter().flatten() {
        let mut prims = Vec::new();
        for prim in mesh.get("primitives").and_then(|v| v.as_array()).into_iter().flatten() {
            let mode = prim.get("mode").and_then(|v| v.as_u64()).unwrap_or(4);
            if mode != 4 {
                continue;
            }
            let Some(pos_acc) = prim.get("attributes").and_then(|a| a.get("POSITION")).and_then(|v| v.as_u64()).map(|u| u as usize) else {
                continue;
            };
            let pos_flat = read_accessor_f32(&gltf, bin_bytes, pos_acc, 3);
            let positions: Vec<[f32; 3]> = pos_flat.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect();
            let indices = if let Some(idx_acc) = prim.get("indices").and_then(|v| v.as_u64()).map(|u| u as usize) {
                read_accessor_indices(&gltf, bin_bytes, idx_acc)
            } else {
                (0..positions.len() as u32).collect()
            };
            let normals = if let Some(n_acc) = prim.get("attributes").and_then(|a| a.get("NORMAL")).and_then(|v| v.as_u64()).map(|u| u as usize) {
                let nf = read_accessor_f32(&gltf, bin_bytes, n_acc, 3);
                let parsed: Vec<[f32; 3]> = nf.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect();
                if parsed.len() == positions.len() {
                    parsed
                } else {
                    compute_flat_normals(&positions, &indices)
                }
            } else {
                compute_flat_normals(&positions, &indices)
            };
            let uvs = if let Some(uv_acc) = prim.get("attributes").and_then(|a| a.get("TEXCOORD_0")).and_then(|v| v.as_u64()).map(|u| u as usize) {
                let uf = read_accessor_f32(&gltf, bin_bytes, uv_acc, 2);
                let parsed: Vec<[f32; 2]> = uf.chunks_exact(2).map(|c| [c[0], c[1]]).collect();
                if parsed.len() == positions.len() {
                    parsed
                } else {
                    vec![[0.0, 0.0]; positions.len()]
                }
            } else {
                vec![[0.0, 0.0]; positions.len()]
            };
            let material_index = prim.get("material").and_then(|v| v.as_u64()).map(|u| u as usize);
            prims.push(Primitive3D {
                positions,
                normals,
                uvs,
                indices,
                material_index,
            });
        }
        meshes.push(prims);
    }

    let mut cameras = Vec::new();
    for cam in gltf.get("cameras").and_then(|v| v.as_array()).into_iter().flatten() {
        let persp = cam.get("perspective");
        cameras.push(Camera3D {
            yfov: persp.and_then(|p| p.get("yfov")).and_then(|v| v.as_f64()).unwrap_or(0.785398) as f32,
            znear: persp.and_then(|p| p.get("znear")).and_then(|v| v.as_f64()).unwrap_or(0.1) as f32,
            zfar: persp.and_then(|p| p.get("zfar")).and_then(|v| v.as_f64()).unwrap_or(100.0) as f32,
        });
    }

    let mut lights = Vec::new();
    if let Some(arr) = gltf
        .get("extensions")
        .and_then(|e| e.get("KHR_lights_punctual"))
        .and_then(|k| k.get("lights"))
        .and_then(|v| v.as_array())
    {
        for l in arr {
            let kind = match l.get("type").and_then(|v| v.as_str()) {
                Some("directional") => LightKind::Directional,
                Some("spot") => LightKind::Spot,
                _ => LightKind::Point,
            };
            let color = l
                .get("color")
                .and_then(|v| v.as_array())
                .map(|a| {
                    [
                        a.first().and_then(|v| v.as_f64()).unwrap_or(1.0) as f32,
                        a.get(1).and_then(|v| v.as_f64()).unwrap_or(1.0) as f32,
                        a.get(2).and_then(|v| v.as_f64()).unwrap_or(1.0) as f32,
                    ]
                })
                .unwrap_or([1.0, 1.0, 1.0]);
            let intensity = l.get("intensity").and_then(|v| v.as_f64()).unwrap_or(1.0) as f32;
            lights.push(Light3D { kind, color, intensity });
        }
    }

    let mut nodes = Vec::new();
    let mut node_by_uuid = HashMap::new();
    for (idx, n) in gltf.get("nodes").and_then(|v| v.as_array()).into_iter().flatten().enumerate() {
        let viz_id = n
            .get("extras")
            .and_then(|e| e.get("viz_id"))
            .and_then(|v| v.as_str())
            .and_then(|s| Uuid::parse_str(s).ok());
        if let Some(id) = viz_id {
            node_by_uuid.insert(id, idx);
        }
        let (translation, rotation, scale) = if let Some(mat_arr) = n.get("matrix").and_then(|v| v.as_array()) {
            let mut m = [0.0_f32; 16];
            for (k, v) in mat_arr.iter().take(16).enumerate() {
                m[k] = v.as_f64().unwrap_or(0.0) as f32;
            }
            decompose_trs_column_major(&m)
        } else {
            let t = n
                .get("translation")
                .and_then(|v| v.as_array())
                .map(|a| {
                    [
                        a.first().and_then(|v| v.as_f64()).unwrap_or(0.0) as f32,
                        a.get(1).and_then(|v| v.as_f64()).unwrap_or(0.0) as f32,
                        a.get(2).and_then(|v| v.as_f64()).unwrap_or(0.0) as f32,
                    ]
                })
                .unwrap_or([0.0, 0.0, 0.0]);
            let r = n
                .get("rotation")
                .and_then(|v| v.as_array())
                .map(|a| {
                    [
                        a.first().and_then(|v| v.as_f64()).unwrap_or(0.0) as f32,
                        a.get(1).and_then(|v| v.as_f64()).unwrap_or(0.0) as f32,
                        a.get(2).and_then(|v| v.as_f64()).unwrap_or(0.0) as f32,
                        a.get(3).and_then(|v| v.as_f64()).unwrap_or(1.0) as f32,
                    ]
                })
                .unwrap_or([0.0, 0.0, 0.0, 1.0]);
            let s = n
                .get("scale")
                .and_then(|v| v.as_array())
                .map(|a| {
                    [
                        a.first().and_then(|v| v.as_f64()).unwrap_or(1.0) as f32,
                        a.get(1).and_then(|v| v.as_f64()).unwrap_or(1.0) as f32,
                        a.get(2).and_then(|v| v.as_f64()).unwrap_or(1.0) as f32,
                    ]
                })
                .unwrap_or([1.0, 1.0, 1.0]);
            (t, r, s)
        };
        let children = n
            .get("children")
            .and_then(|v| v.as_array())
            .map(|arr| arr.iter().filter_map(|v| v.as_u64().map(|u| u as usize)).collect())
            .unwrap_or_default();
        nodes.push(Node3D {
            index: idx,
            viz_id,
            children,
            translation,
            rotation,
            scale,
            mesh_index: n.get("mesh").and_then(|v| v.as_u64()).map(|u| u as usize),
            camera_index: n.get("camera").and_then(|v| v.as_u64()).map(|u| u as usize),
            light_index: n
                .get("extensions")
                .and_then(|e| e.get("KHR_lights_punctual"))
                .and_then(|k| k.get("light"))
                .and_then(|v| v.as_u64())
                .map(|u| u as usize),
        });
    }

    let root_nodes = gltf
        .get("scenes")
        .and_then(|s| s.get(0))
        .and_then(|s| s.get("nodes"))
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().filter_map(|v| v.as_u64().map(|u| u as usize)).collect())
        .unwrap_or_default();

    let mut animations = Vec::new();
    for anim in gltf.get("animations").and_then(|v| v.as_array()).into_iter().flatten() {
        let samplers = anim.get("samplers").and_then(|v| v.as_array());
        let mut channels = Vec::new();
        for ch in anim.get("channels").and_then(|v| v.as_array()).into_iter().flatten() {
            let Some(target_node) = ch.get("target").and_then(|t| t.get("node")).and_then(|v| v.as_u64()).map(|u| u as usize) else {
                continue;
            };
            let path = match ch.get("target").and_then(|t| t.get("path")).and_then(|v| v.as_str()) {
                Some("translation") => AnimPath::Translation,
                Some("rotation") => AnimPath::Rotation,
                Some("scale") => AnimPath::Scale,
                _ => continue,
            };
            let Some(sampler) = ch
                .get("sampler")
                .and_then(|v| v.as_u64())
                .and_then(|si| samplers.and_then(|s| s.get(si as usize)))
            else {
                continue;
            };
            let Some(in_acc) = sampler.get("input").and_then(|v| v.as_u64()).map(|u| u as usize) else {
                continue;
            };
            let Some(out_acc) = sampler.get("output").and_then(|v| v.as_u64()).map(|u| u as usize) else {
                continue;
            };
            let times = read_accessor_f32(&gltf, bin_bytes, in_acc, 1);
            let comps = if path == AnimPath::Rotation { 4 } else { 3 };
            let values = read_accessor_f32(&gltf, bin_bytes, out_acc, comps);
            let step = sampler.get("interpolation").and_then(|v| v.as_str()) == Some("STEP");
            if !times.is_empty() && values.len() >= times.len() * comps {
                channels.push(AnimChannel {
                    target_node,
                    path,
                    times,
                    values,
                    step,
                });
            }
        }
        animations.push(AnimationClip3D { channels });
    }

    let _ = mat4_from_trs;
    Ok(DecodedScene {
        root_nodes,
        nodes,
        node_by_uuid,
        meshes,
        materials,
        textures,
        cameras,
        lights,
        animations,
    })
}
