//! Lightweight self-contained GLB 2.0 binary parser for VPF v1.0 GPU rendering.

use macroquad::prelude::{vec3, Mat4, Quat, Vec3};
use serde_json::Value;

const GLB_MAGIC: u32 = 0x4654_6C67; // "glTF"
const GLB_VERSION_2: u32 = 2;
const CHUNK_JSON: u32 = 0x4E4F_534A; // "JSON"
const CHUNK_BIN: u32 = 0x004E_4942; // "BIN\0"

#[derive(Debug, Clone)]
pub struct GlbMaterial {
    pub name: String,
    pub base_color: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
    pub emissive: [f32; 3],
    pub emissive_strength: f32,
}

impl Default for GlbMaterial {
    fn default() -> Self {
        Self {
            name: String::new(),
            base_color: [0.5, 0.5, 0.5, 1.0],
            metallic: 0.5,
            roughness: 0.4,
            emissive: [0.0, 0.0, 0.0],
            emissive_strength: 1.0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct GlbPrimitive {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
    pub material_index: Option<usize>,
}

#[derive(Debug, Clone)]
pub struct GlbMesh {
    pub primitives: Vec<GlbPrimitive>,
}

#[derive(Debug, Clone)]
pub struct GlbNode {
    pub name: String,
    pub viz_id: Option<String>,
    pub children: Vec<usize>,
    pub parent: Option<usize>,
    pub mesh_index: Option<usize>,
    pub camera_index: Option<usize>,
    pub translation: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
}

impl GlbNode {
    pub fn local_matrix(&self) -> Mat4 {
        Mat4::from_scale_rotation_translation(self.scale, self.rotation, self.translation)
    }
}

#[derive(Debug, Clone)]
pub enum AnimOutput {
    Translation(Vec<Vec3>),
    Rotation(Vec<Quat>),
    Scale(Vec<Vec3>),
}

#[derive(Debug, Clone)]
pub struct GlbAnimChannel {
    pub node_index: usize,
    pub times: Vec<f32>,
    pub output: AnimOutput,
}

#[derive(Debug, Clone)]
pub struct GlbAnimation {
    pub channels: Vec<GlbAnimChannel>,
    pub duration: f32,
}

#[derive(Debug, Clone)]
pub struct GlbCamera {
    pub yfov: f32,
    pub near: f32,
    pub far: f32,
}

#[derive(Debug, Clone)]
pub struct GlbScene {
    pub materials: Vec<GlbMaterial>,
    pub meshes: Vec<GlbMesh>,
    pub nodes: Vec<GlbNode>,
    pub roots: Vec<usize>,
    pub cameras: Vec<GlbCamera>,
    pub animations: Vec<GlbAnimation>,
}

fn read_u32_le(data: &[u8], offset: usize) -> Option<u32> {
    let s = data.get(offset..offset + 4)?;
    Some(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn read_f32_le(data: &[u8], offset: usize) -> Option<f32> {
    let s = data.get(offset..offset + 4)?;
    Some(f32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn comp_size(comp_type: u64) -> Option<usize> {
    match comp_type {
        5120 | 5121 => Some(1),
        5122 | 5123 => Some(2),
        5125 | 5126 => Some(4),
        _ => None,
    }
}

fn type_count(type_str: &str) -> Option<usize> {
    match type_str {
        "SCALAR" => Some(1),
        "VEC2" => Some(2),
        "VEC3" => Some(3),
        "VEC4" => Some(4),
        "MAT4" => Some(16),
        _ => None,
    }
}

fn accessor_slice<'a>(
    gltf: &Value,
    bin: &'a [u8],
    acc_idx: usize,
) -> Option<(usize, usize, u64, usize, usize, &'a [u8])> {
    let acc = gltf.get("accessors")?.get(acc_idx)?;
    let bv_idx = acc.get("bufferView")?.as_u64()? as usize;
    let bv = gltf.get("bufferViews")?.get(bv_idx)?;
    let comp = acc.get("componentType")?.as_u64()?;
    let count = acc.get("count")?.as_u64()? as usize;
    let tstr = acc.get("type")?.as_str()?;
    let csz = comp_size(comp)?;
    let elem = type_count(tstr)?;
    let bv_off = bv.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let bv_len = bv.get("byteLength")?.as_u64()? as usize;
    let acc_off = acc.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let stride = bv
        .get("byteStride")
        .and_then(|v| v.as_u64())
        .map(|s| s as usize)
        .unwrap_or(csz * elem);
    let view = bin.get(bv_off..bv_off.checked_add(bv_len)?)?;
    Some((count, elem, comp, acc_off, stride, view))
}

fn read_vec3_accessor(gltf: &Value, bin: &[u8], acc_idx: usize) -> Option<Vec<[f32; 3]>> {
    let (count, elem, comp, off, stride, view) = accessor_slice(gltf, bin, acc_idx)?;
    if elem != 3 || comp != 5126 {
        return None;
    }
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let base = off + i * stride;
        let x = read_f32_le(view, base)?;
        let y = read_f32_le(view, base + 4)?;
        let z = read_f32_le(view, base + 8)?;
        out.push([x, y, z]);
    }
    Some(out)
}

fn read_vec4_accessor(gltf: &Value, bin: &[u8], acc_idx: usize) -> Option<Vec<[f32; 4]>> {
    let (count, elem, comp, off, stride, view) = accessor_slice(gltf, bin, acc_idx)?;
    if elem != 4 || comp != 5126 {
        return None;
    }
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let base = off + i * stride;
        let x = read_f32_le(view, base)?;
        let y = read_f32_le(view, base + 4)?;
        let z = read_f32_le(view, base + 8)?;
        let w = read_f32_le(view, base + 12)?;
        out.push([x, y, z, w]);
    }
    Some(out)
}

fn read_scalar_f32_accessor(gltf: &Value, bin: &[u8], acc_idx: usize) -> Option<Vec<f32>> {
    let (count, elem, comp, off, stride, view) = accessor_slice(gltf, bin, acc_idx)?;
    if elem != 1 || comp != 5126 {
        return None;
    }
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        out.push(read_f32_le(view, off + i * stride)?);
    }
    Some(out)
}

fn read_indices_accessor(gltf: &Value, bin: &[u8], acc_idx: usize) -> Option<Vec<u32>> {
    let (count, elem, comp, off, stride, view) = accessor_slice(gltf, bin, acc_idx)?;
    if elem != 1 {
        return None;
    }
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let base = off + i * stride;
        let idx = match comp {
            5121 => *view.get(base)? as u32,
            5123 => u16::from_le_bytes([*view.get(base)?, *view.get(base + 1)?]) as u32,
            5125 => read_u32_le(view, base)?,
            _ => return None,
        };
        out.push(idx);
    }
    Some(out)
}

fn compute_flat_normals(positions: &[[f32; 3]], indices: &[u32]) -> Vec<[f32; 3]> {
    let mut normals = vec![[0.0_f32; 3]; positions.len()];
    for tri in indices.chunks_exact(3) {
        let a = Vec3::from_array(positions[tri[0] as usize]);
        let b = Vec3::from_array(positions[tri[1] as usize]);
        let c = Vec3::from_array(positions[tri[2] as usize]);
        let n = (b - a).cross(c - a);
        for &i in tri {
            normals[i as usize][0] += n.x;
            normals[i as usize][1] += n.y;
            normals[i as usize][2] += n.z;
        }
    }
    for n in &mut normals {
        let v = Vec3::from_array(*n).normalize_or_zero();
        *n = if v.length_squared() > 0.0 {
            v.to_array()
        } else {
            [0.0, 1.0, 0.0]
        };
    }
    normals
}

pub fn parse_glb(data: &[u8]) -> Result<GlbScene, String> {
    if data.len() < 20 {
        return Err("GLB truncated".into());
    }
    if read_u32_le(data, 0) != Some(GLB_MAGIC) {
        return Err("Invalid GLB magic".into());
    }
    if read_u32_le(data, 4) != Some(GLB_VERSION_2) {
        return Err("Unsupported GLB version".into());
    }

    let mut offset = 12usize;
    let mut json_slice: Option<&[u8]> = None;
    let mut bin_slice: &[u8] = &[];
    while offset + 8 <= data.len() {
        let clen = read_u32_le(data, offset).unwrap_or(0) as usize;
        let ctype = read_u32_le(data, offset + 4).unwrap_or(0);
        offset += 8;
        let payload = data
            .get(offset..offset + clen)
            .ok_or_else(|| "GLB chunk overflow".to_string())?;
        offset += clen;
        match ctype {
            CHUNK_JSON => json_slice = Some(payload),
            CHUNK_BIN => bin_slice = payload,
            _ => {}
        }
    }

    let json_bytes = json_slice.ok_or_else(|| "GLB missing JSON chunk".to_string())?;
    let json_text = std::str::from_utf8(json_bytes)
        .map_err(|e| format!("GLB JSON UTF-8 error: {e}"))?
        .trim_end_matches(|c: char| c == '\0' || c.is_whitespace());
    let gltf: Value =
        serde_json::from_str(json_text).map_err(|e| format!("GLB JSON parse error: {e}"))?;

    // Materials
    let mut materials = Vec::new();
    if let Some(arr) = gltf.get("materials").and_then(|v| v.as_array()) {
        for m in arr {
            let mut mat = GlbMaterial::default();
            mat.name = m
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if let Some(pbr) = m.get("pbrMetallicRoughness") {
                if let Some(bc) = pbr.get("baseColorFactor").and_then(|v| v.as_array()) {
                    for i in 0..4 {
                        if let Some(f) = bc.get(i).and_then(|v| v.as_f64()) {
                            mat.base_color[i] = f as f32;
                        }
                    }
                }
                if let Some(met) = pbr.get("metallicFactor").and_then(|v| v.as_f64()) {
                    mat.metallic = met as f32;
                }
                if let Some(rough) = pbr.get("roughnessFactor").and_then(|v| v.as_f64()) {
                    mat.roughness = rough as f32;
                }
            }
            if let Some(em) = m.get("emissiveFactor").and_then(|v| v.as_array()) {
                for i in 0..3 {
                    if let Some(f) = em.get(i).and_then(|v| v.as_f64()) {
                        mat.emissive[i] = f as f32;
                    }
                }
            }
            if let Some(es) = m
                .get("extensions")
                .and_then(|e| e.get("KHR_materials_emissive_strength"))
                .and_then(|x| x.get("emissiveStrength"))
                .and_then(|v| v.as_f64())
            {
                mat.emissive_strength = es as f32;
            }
            materials.push(mat);
        }
    }

    // Meshes
    let mut meshes = Vec::new();
    if let Some(arr) = gltf.get("meshes").and_then(|v| v.as_array()) {
        for mesh in arr {
            let mut prims = Vec::new();
            if let Some(parr) = mesh.get("primitives").and_then(|v| v.as_array()) {
                for p in parr {
                    let mode = p.get("mode").and_then(|v| v.as_u64()).unwrap_or(4);
                    if mode != 4 {
                        continue;
                    }
                    let pos_idx = match p
                        .get("attributes")
                        .and_then(|a| a.get("POSITION"))
                        .and_then(|v| v.as_u64())
                    {
                        Some(i) => i as usize,
                        None => continue,
                    };
                    let positions = match read_vec3_accessor(&gltf, bin_slice, pos_idx) {
                        Some(v) => v,
                        None => continue,
                    };
                    let indices = if let Some(i_idx) = p.get("indices").and_then(|v| v.as_u64()) {
                        read_indices_accessor(&gltf, bin_slice, i_idx as usize).unwrap_or_default()
                    } else {
                        (0..positions.len() as u32).collect()
                    };
                    if indices.len() < 3 {
                        continue;
                    }
                    let normals = if let Some(n_idx) = p
                        .get("attributes")
                        .and_then(|a| a.get("NORMAL"))
                        .and_then(|v| v.as_u64())
                    {
                        read_vec3_accessor(&gltf, bin_slice, n_idx as usize)
                            .filter(|n| n.len() == positions.len())
                            .unwrap_or_else(|| compute_flat_normals(&positions, &indices))
                    } else {
                        compute_flat_normals(&positions, &indices)
                    };
                    let mat_idx = p
                        .get("material")
                        .and_then(|v| v.as_u64())
                        .map(|i| i as usize);
                    prims.push(GlbPrimitive {
                        positions,
                        normals,
                        indices,
                        material_index: mat_idx,
                    });
                }
            }
            meshes.push(GlbMesh { primitives: prims });
        }
    }

    // Cameras
    let mut cameras = Vec::new();
    if let Some(arr) = gltf.get("cameras").and_then(|v| v.as_array()) {
        for c in arr {
            if let Some(p) = c.get("perspective") {
                cameras.push(GlbCamera {
                    yfov: p.get("yfov").and_then(|v| v.as_f64()).unwrap_or(0.65) as f32,
                    near: p.get("znear").and_then(|v| v.as_f64()).unwrap_or(0.1) as f32,
                    far: p.get("zfar").and_then(|v| v.as_f64()).unwrap_or(100.0) as f32,
                });
            } else {
                cameras.push(GlbCamera {
                    yfov: 0.65,
                    near: 0.1,
                    far: 100.0,
                });
            }
        }
    }

    // Nodes
    let mut nodes = Vec::new();
    if let Some(arr) = gltf.get("nodes").and_then(|v| v.as_array()) {
        for n in arr {
            let name = n
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let viz_id = n
                .get("extras")
                .and_then(|e| e.get("viz_id"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let children = n
                .get("children")
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_u64().map(|u| u as usize))
                        .collect()
                })
                .unwrap_or_default();
            let mesh_index = n
                .get("mesh")
                .and_then(|v| v.as_u64())
                .map(|u| u as usize);
            let camera_index = n
                .get("camera")
                .and_then(|v| v.as_u64())
                .map(|u| u as usize);

            let mut translation = Vec3::ZERO;
            let mut rotation = Quat::IDENTITY;
            let mut scale = Vec3::ONE;
            if let Some(marr) = n.get("matrix").and_then(|v| v.as_array()) {
                if marr.len() == 16 {
                    let mut m = [0.0_f32; 16];
                    for i in 0..16 {
                        m[i] = marr[i].as_f64().unwrap_or(0.0) as f32;
                    }
                    let mat = Mat4::from_cols_array(&m);
                    let (s, r, t) = mat.to_scale_rotation_translation();
                    scale = s;
                    rotation = r;
                    translation = t;
                }
            } else {
                if let Some(t) = n.get("translation").and_then(|v| v.as_array()) {
                    if t.len() == 3 {
                        translation = vec3(
                            t[0].as_f64().unwrap_or(0.0) as f32,
                            t[1].as_f64().unwrap_or(0.0) as f32,
                            t[2].as_f64().unwrap_or(0.0) as f32,
                        );
                    }
                }
                if let Some(r) = n.get("rotation").and_then(|v| v.as_array()) {
                    if r.len() == 4 {
                        rotation = Quat::from_xyzw(
                            r[0].as_f64().unwrap_or(0.0) as f32,
                            r[1].as_f64().unwrap_or(0.0) as f32,
                            r[2].as_f64().unwrap_or(0.0) as f32,
                            r[3].as_f64().unwrap_or(1.0) as f32,
                        )
                        .normalize();
                    }
                }
                if let Some(s) = n.get("scale").and_then(|v| v.as_array()) {
                    if s.len() == 3 {
                        scale = vec3(
                            s[0].as_f64().unwrap_or(1.0) as f32,
                            s[1].as_f64().unwrap_or(1.0) as f32,
                            s[2].as_f64().unwrap_or(1.0) as f32,
                        );
                    }
                }
            }

            nodes.push(GlbNode {
                name,
                viz_id,
                children,
                parent: None,
                mesh_index,
                camera_index,
                translation,
                rotation,
                scale,
            });
        }
    }

    for parent_idx in 0..nodes.len() {
        let ch = nodes[parent_idx].children.clone();
        for c in ch {
            if let Some(node) = nodes.get_mut(c) {
                node.parent = Some(parent_idx);
            }
        }
    }

    let roots = gltf
        .get("scenes")
        .and_then(|s| s.get(0))
        .and_then(|s| s.get("nodes"))
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_u64().map(|u| u as usize))
                .collect()
        })
        .unwrap_or_else(|| {
            (0..nodes.len())
                .filter(|&i| nodes[i].parent.is_none())
                .collect()
        });

    // Animations
    let mut animations = Vec::new();
    if let Some(arr) = gltf.get("animations").and_then(|v| v.as_array()) {
        for a in arr {
            let samplers = match a.get("samplers").and_then(|v| v.as_array()) {
                Some(s) => s,
                None => continue,
            };
            let mut channels = Vec::new();
            let mut max_t = 0.0_f32;
            if let Some(carr) = a.get("channels").and_then(|v| v.as_array()) {
                for c in carr {
                    let s_idx = match c.get("sampler").and_then(|v| v.as_u64()) {
                        Some(i) => i as usize,
                        None => continue,
                    };
                    let sampler = match samplers.get(s_idx) {
                        Some(s) => s,
                        None => continue,
                    };
                    let node_index = match c
                        .get("target")
                        .and_then(|t| t.get("node"))
                        .and_then(|v| v.as_u64())
                    {
                        Some(i) => i as usize,
                        None => continue,
                    };
                    let path = c
                        .get("target")
                        .and_then(|t| t.get("path"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    let in_idx = match sampler.get("input").and_then(|v| v.as_u64()) {
                        Some(i) => i as usize,
                        None => continue,
                    };
                    let out_idx = match sampler.get("output").and_then(|v| v.as_u64()) {
                        Some(i) => i as usize,
                        None => continue,
                    };
                    let times = match read_scalar_f32_accessor(&gltf, bin_slice, in_idx) {
                        Some(t) if !t.is_empty() => t,
                        _ => continue,
                    };
                    max_t = max_t.max(*times.last().unwrap_or(&0.0));
                    let output = match path {
                        "translation" => match read_vec3_accessor(&gltf, bin_slice, out_idx) {
                            Some(v) => AnimOutput::Translation(
                                v.into_iter().map(Vec3::from_array).collect(),
                            ),
                            None => continue,
                        },
                        "scale" => match read_vec3_accessor(&gltf, bin_slice, out_idx) {
                            Some(v) => {
                                AnimOutput::Scale(v.into_iter().map(Vec3::from_array).collect())
                            }
                            None => continue,
                        },
                        "rotation" => match read_vec4_accessor(&gltf, bin_slice, out_idx) {
                            Some(v) => AnimOutput::Rotation(
                                v.into_iter()
                                    .map(|q| Quat::from_xyzw(q[0], q[1], q[2], q[3]).normalize())
                                    .collect(),
                            ),
                            None => continue,
                        },
                        _ => continue,
                    };
                    channels.push(GlbAnimChannel {
                        node_index,
                        times,
                        output,
                    });
                }
            }
            if !channels.is_empty() {
                animations.push(GlbAnimation {
                    channels,
                    duration: max_t.max(0.001),
                });
            }
        }
    }

    Ok(GlbScene {
        materials,
        meshes,
        nodes,
        roots,
        cameras,
        animations,
    })
}
