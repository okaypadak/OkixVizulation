//! Safe `.viz` ZIP container loader, SHA-256 verification, and GLB 2.0 binary inspector.

pub mod scene3d;

pub use scene3d::{decode_glb_scene, AlphaMode, AnimPath, DecodedScene, FlipbookConfig, LightKind, TextureRgba};

use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashSet};
use std::fs::File;
use std::io::Read;
use std::path::Path;
use uuid::Uuid;
use viz_contract::{
    is_safe_archive_path, parse_manifest_json, validate_manifest, BindingTarget, Manifest,
    ValidationReport, ALLOWED_GLTF_EXTENSIONS_REQUIRED, LIMITS_MANIFEST_MAX_BYTES,
    LIMITS_MAX_ENTRIES, LIMITS_MAX_NODES, LIMITS_MAX_TEXTURES, LIMITS_MAX_TRIANGLES,
    LIMITS_PACKAGE_MAX_BYTES, LIMITS_SCENE_GLB_MAX_BYTES, LIMITS_UNCOMPRESSED_MAX_BYTES,
};
use zip::ZipArchive;

const GLB_MAGIC: u32 = 0x46546C67; // "glTF"
const GLB_VERSION_2: u32 = 2;
const CHUNK_JSON: u32 = 0x4E4F534A;
const CHUNK_BIN: u32 = 0x004E4942;

#[derive(Debug, Clone)]
pub struct GlbMetadata {
    pub node_ids: HashSet<Uuid>,
    pub camera_node_ids: HashSet<Uuid>,
    pub light_node_ids: HashSet<Uuid>,
    pub emissive_node_ids: HashSet<Uuid>,
    pub node_count: usize,
    pub triangle_count: usize,
    pub texture_count: usize,
    pub animation_count: usize,
    pub extensions_required: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct ValidatedPackage {
    pub manifest: Manifest,
    pub glb_metadata: GlbMetadata,
    pub scene_glb_bytes: usize,
    /// Exact, hash-verified GLB payload for scene instantiation by render backends.
    pub scene_glb: Vec<u8>,
    pub package_sha256: String,
    pub warnings: Vec<viz_contract::ValidationIssue>,
}

pub enum LoadOutcome {
    Valid(ValidatedPackage),
    Invalid(ValidationReport),
}

fn sha256_hex(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    let out = hasher.finalize();
    let mut s = String::with_capacity(64);
    for b in out {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

fn read_u32_le(data: &[u8], offset: usize) -> Option<u32> {
    let slice = data.get(offset..offset + 4)?;
    Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

pub fn inspect_glb(data: &[u8], report: &mut ValidationReport) -> Option<GlbMetadata> {
    if data.len() < 20 {
        report.error("VIZ_GLB_INVALID", "scene.glb", "GLB is truncated.");
        return None;
    }
    let magic = read_u32_le(data, 0)?;
    let version = read_u32_le(data, 4)?;
    let total_len = read_u32_le(data, 8)? as usize;

    if magic != GLB_MAGIC {
        report.error("VIZ_GLB_INVALID", "scene.glb", "Invalid GLB magic header.");
        return None;
    }
    if version != GLB_VERSION_2 {
        report.error("VIZ_GLB_INVALID", "scene.glb", format!("Unsupported GLB version {version}."));
        return None;
    }
    if total_len != data.len() {
        report.error(
            "VIZ_GLB_INVALID",
            "scene.glb",
            format!("GLB length mismatch: header={total_len}, actual={}.", data.len()),
        );
        return None;
    }

    let mut offset = 12usize;
    let mut json_chunk: Option<&[u8]> = None;
    let mut bin_len = 0usize;
    while offset < data.len() {
        let chunk_len = match read_u32_le(data, offset) {
            Some(v) => v as usize,
            None => {
                report.error("VIZ_GLB_INVALID", "scene.glb", "Truncated GLB chunk header.");
                return None;
            }
        };
        let chunk_type = read_u32_le(data, offset + 4).unwrap_or(0);
        offset += 8;
        let payload = match data.get(offset..offset + chunk_len) {
            Some(s) => s,
            None => {
                report.error("VIZ_GLB_INVALID", "scene.glb", "GLB chunk exceeds file bounds.");
                return None;
            }
        };
        offset += chunk_len;
        if chunk_type == CHUNK_JSON {
            if json_chunk.is_some() {
                report.error("VIZ_GLB_INVALID", "scene.glb", "Multiple JSON chunks in GLB.");
                return None;
            }
            json_chunk = Some(payload);
        } else if chunk_type == CHUNK_BIN {
            bin_len += chunk_len;
        }
    }

    let json_bytes = match json_chunk {
        Some(b) => b,
        None => {
            report.error("VIZ_GLB_INVALID", "scene.glb", "GLB missing JSON chunk.");
            return None;
        }
    };
    let json_str = match std::str::from_utf8(json_bytes) {
        Ok(s) => s.trim_end_matches(|c| c == ' ' || c == '\0'),
        Err(_) => {
            report.error("VIZ_GLB_INVALID", "scene.glb", "GLB JSON chunk is not valid UTF-8.");
            return None;
        }
    };
    let gltf: serde_json::Value = match serde_json::from_str(json_str) {
        Ok(v) => v,
        Err(e) => {
            report.error("VIZ_GLB_INVALID", "scene.glb", format!("Invalid GLB JSON: {e}"));
            return None;
        }
    };

    // extensionsRequired allowlist
    let allowed: HashSet<&str> = ALLOWED_GLTF_EXTENSIONS_REQUIRED.iter().copied().collect();
    let mut extensions_required = Vec::new();
    if let Some(arr) = gltf.get("extensionsRequired").and_then(|v| v.as_array()) {
        for ext in arr {
            if let Some(s) = ext.as_str() {
                extensions_required.push(s.to_string());
                if !allowed.contains(s) {
                    report.error(
                        "VIZ_CAPABILITY_UNSUPPORTED",
                        "scene.glb#extensionsRequired",
                        format!("Unsupported glTF extension '{s}'."),
                    );
                }
            }
        }
    }

    // Reject external URIs
    for coll in ["buffers", "images"] {
        if let Some(arr) = gltf.get(coll).and_then(|v| v.as_array()) {
            for (i, item) in arr.iter().enumerate() {
                if let Some(uri) = item.get("uri").and_then(|v| v.as_str()) {
                    if !uri.starts_with("data:") {
                        report.error(
                            "VIZ_GLB_INVALID",
                            format!("scene.glb#{coll}[{i}].uri"),
                            format!("External URI forbidden in self-contained GLB: '{uri}'."),
                        );
                    }
                }
            }
        }
    }

    // Check bufferView bounds
    let buffers = gltf.get("buffers").and_then(|v| v.as_array());
    let buffer_views = gltf.get("bufferViews").and_then(|v| v.as_array());
    if let Some(bvs) = buffer_views {
        for (i, bv) in bvs.iter().enumerate() {
            let buf_idx = bv.get("buffer").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            let b_off = bv.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            let b_len = bv.get("byteLength").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            let buf_declared = buffers
                .and_then(|bs| bs.get(buf_idx))
                .and_then(|b| b.get("byteLength"))
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as usize;
            if b_off.saturating_add(b_len) > buf_declared {
                report.error("VIZ_GLB_INVALID", format!("scene.glb#bufferViews[{i}]"), "bufferView exceeds buffer byteLength.");
            }
            if buf_idx == 0 && b_off.saturating_add(b_len) > bin_len {
                report.error("VIZ_GLB_INVALID", format!("scene.glb#bufferViews[{i}]"), "bufferView exceeds GLB BIN chunk.");
            }
        }
    }

    // Validate scenes contain sceneIndex 0
    if gltf.get("scenes").and_then(|v| v.as_array()).map(|s| s.is_empty()).unwrap_or(true) {
        report.error("VIZ_GLB_INVALID", "scene.glb#scenes", "GLB must contain at least one scene (sceneIndex 0).");
    }

    // Validate accessor bounds inside referenced bufferView
    if let Some(accs) = gltf.get("accessors").and_then(|v| v.as_array()) {
        for (i, acc) in accs.iter().enumerate() {
            let Some(bv_idx) = acc.get("bufferView").and_then(|v| v.as_u64()).map(|u| u as usize) else {
                continue;
            };
            let Some(bv) = buffer_views.and_then(|bvs| bvs.get(bv_idx)) else {
                report.error("VIZ_GLB_INVALID", format!("scene.glb#accessors[{i}]"), "Accessor references missing bufferView.");
                continue;
            };
            let comp_sz = match acc.get("componentType").and_then(|v| v.as_u64()) {
                Some(5120) | Some(5121) => 1usize,
                Some(5122) | Some(5123) => 2usize,
                Some(5125) | Some(5126) => 4usize,
                _ => {
                    report.error("VIZ_GLB_INVALID", format!("scene.glb#accessors[{i}]"), "Invalid componentType.");
                    continue;
                }
            };
            let elem_cnt = match acc.get("type").and_then(|v| v.as_str()) {
                Some("SCALAR") => 1usize,
                Some("VEC2") => 2usize,
                Some("VEC3") => 3usize,
                Some("VEC4") | Some("MAT2") => 4usize,
                Some("MAT3") => 9usize,
                Some("MAT4") => 16usize,
                _ => {
                    report.error("VIZ_GLB_INVALID", format!("scene.glb#accessors[{i}]"), "Invalid accessor type.");
                    continue;
                }
            };
            let count = acc.get("count").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            let acc_off = acc.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            let elem_sz = comp_sz * elem_cnt;
            let stride = bv.get("byteStride").and_then(|v| v.as_u64()).map(|u| u as usize).unwrap_or(elem_sz);
            let needed = if count == 0 {
                0
            } else {
                acc_off.saturating_add((count - 1).saturating_mul(stride)).saturating_add(elem_sz)
            };
            let bv_len = bv.get("byteLength").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            if needed > bv_len {
                report.error("VIZ_GLB_INVALID", format!("scene.glb#accessors[{i}]"), "Accessor exceeds bufferView bounds.");
            }
        }
    }

    let empty_vec = Vec::new();
    let nodes = gltf.get("nodes").and_then(|v| v.as_array()).unwrap_or(&empty_vec);
    let meshes = gltf.get("meshes").and_then(|v| v.as_array()).unwrap_or(&empty_vec);
    let materials = gltf.get("materials").and_then(|v| v.as_array()).unwrap_or(&empty_vec);
    let accessors = gltf.get("accessors").and_then(|v| v.as_array()).unwrap_or(&empty_vec);
    let animation_count = gltf.get("animations").and_then(|v| v.as_array()).map(|a| a.len()).unwrap_or(0);
    let texture_count = gltf.get("textures").and_then(|v| v.as_array()).map(|a| a.len()).unwrap_or(0);

    let mut node_ids = HashSet::new();
    let mut camera_node_ids = HashSet::new();
    let mut light_node_ids = HashSet::new();
    let mut emissive_node_ids = HashSet::new();
    let mut triangle_count = 0usize;

    for node in nodes {
        let viz_uuid = node
            .get("extras")
            .and_then(|e| e.get("viz_id"))
            .and_then(|v| v.as_str())
            .and_then(|s| Uuid::parse_str(s).ok());
        if let Some(id) = viz_uuid {
            if !node_ids.insert(id) {
                report.error("VIZ_DUPLICATE_ID", "scene.glb", format!("Duplicate viz_id UUID '{id}'."));
            }
            if node.get("camera").is_some() {
                camera_node_ids.insert(id);
            }
            if node.get("extensions").and_then(|e| e.get("KHR_lights_punctual")).is_some() {
                light_node_ids.insert(id);
            }
        }

        if let Some(mesh_idx) = node.get("mesh").and_then(|v| v.as_u64()).map(|u| u as usize) {
            if let Some(mesh) = meshes.get(mesh_idx) {
                if let Some(prims) = mesh.get("primitives").and_then(|v| v.as_array()) {
                    for prim in prims {
                        let mode = prim.get("mode").and_then(|v| v.as_u64()).unwrap_or(4);
                        if mode == 4 {
                            let idx_acc = prim.get("indices").and_then(|v| v.as_u64()).map(|u| u as usize);
                            let count = if let Some(ai) = idx_acc {
                                accessors.get(ai).and_then(|a| a.get("count")).and_then(|v| v.as_u64()).unwrap_or(0)
                            } else {
                                prim.get("attributes")
                                    .and_then(|a| a.get("POSITION"))
                                    .and_then(|v| v.as_u64())
                                    .and_then(|ai| accessors.get(ai as usize))
                                    .and_then(|a| a.get("count"))
                                    .and_then(|v| v.as_u64())
                                    .unwrap_or(0)
                            };
                            triangle_count = triangle_count.saturating_add((count / 3) as usize);
                        }
                        if let Some(id) = viz_uuid {
                            if let Some(mat_idx) = prim.get("material").and_then(|v| v.as_u64()).map(|u| u as usize) {
                                if let Some(em) = materials
                                    .get(mat_idx)
                                    .and_then(|m| m.get("emissiveFactor"))
                                    .and_then(|v| v.as_array())
                                {
                                    if em.iter().take(3).any(|c| c.as_f64().unwrap_or(0.0) > 0.0) {
                                        emissive_node_ids.insert(id);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    if nodes.len() > LIMITS_MAX_NODES {
        report.error("VIZ_BUDGET_EXCEEDED", "scene.glb", format!("Node count {} exceeds {LIMITS_MAX_NODES}.", nodes.len()));
    }
    if triangle_count > LIMITS_MAX_TRIANGLES {
        report.error("VIZ_BUDGET_EXCEEDED", "scene.glb", format!("Triangle count {triangle_count} exceeds {LIMITS_MAX_TRIANGLES}."));
    }
    if texture_count > LIMITS_MAX_TEXTURES {
        report.error("VIZ_BUDGET_EXCEEDED", "scene.glb", format!("Texture count {texture_count} exceeds {LIMITS_MAX_TEXTURES}."));
    }

    Some(GlbMetadata {
        node_ids,
        camera_node_ids,
        light_node_ids,
        emissive_node_ids,
        node_count: nodes.len(),
        triangle_count,
        texture_count,
        animation_count,
        extensions_required,
    })
}

pub fn load_and_validate_package(path: &Path) -> LoadOutcome {
    let mut report = ValidationReport::ok();

    let meta = match std::fs::metadata(path) {
        Ok(m) => m,
        Err(e) => {
            report.error("VIZ_ASSET_MISSING", path.display().to_string(), format!("Cannot open package: {e}"));
            return LoadOutcome::Invalid(report);
        }
    };
    if meta.len() > LIMITS_PACKAGE_MAX_BYTES {
        report.error("VIZ_PACKAGE_LIMIT", "", format!("Package size {} exceeds limit.", meta.len()));
        return LoadOutcome::Invalid(report);
    }

    let raw_file_bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) => {
            report.error("VIZ_ASSET_MISSING", path.display().to_string(), format!("Read failed: {e}"));
            return LoadOutcome::Invalid(report);
        }
    };
    let package_sha256 = sha256_hex(&raw_file_bytes);

    let file = match File::open(path) {
        Ok(f) => f,
        Err(e) => {
            report.error("VIZ_ASSET_MISSING", path.display().to_string(), format!("Open failed: {e}"));
            return LoadOutcome::Invalid(report);
        }
    };
    let mut archive = match ZipArchive::new(file) {
        Ok(a) => a,
        Err(e) => {
            report.error("VIZ_SCHEMA_INVALID", "", format!("Invalid ZIP container: {e}"));
            return LoadOutcome::Invalid(report);
        }
    };

    if archive.len() > LIMITS_MAX_ENTRIES + 1 {
        report.error("VIZ_PACKAGE_LIMIT", "", "Archive entry count exceeds limit.");
        return LoadOutcome::Invalid(report);
    }

    let mut payloads: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut seen_lower = HashSet::new();
    let mut total_uncompressed: u64 = 0;

    for i in 0..archive.len() {
        let mut entry = match archive.by_index(i) {
            Ok(e) => e,
            Err(e) => {
                report.error("VIZ_SCHEMA_INVALID", "", format!("Corrupt ZIP entry: {e}"));
                return LoadOutcome::Invalid(report);
            }
        };
        let name = entry.name().to_string();
        if !is_safe_archive_path(&name) {
            report.error("VIZ_ZIP_PATH_INVALID", &name, format!("Unsafe archive path '{name}'."));
            continue;
        }
        if !seen_lower.insert(name.to_ascii_lowercase()) {
            report.error("VIZ_DUPLICATE_ID", &name, format!("Duplicate archive entry '{name}'."));
            continue;
        }
        if let Some(mode) = entry.unix_mode() {
            let file_type = mode & 0o170000;
            if file_type != 0 && file_type != 0o100000 {
                report.error("VIZ_ZIP_PATH_INVALID", &name, format!("Non-regular archive entry '{name}' rejected."));
                continue;
            }
        }
        if entry.encrypted() {
            report.error("VIZ_SCHEMA_INVALID", &name, "Encrypted ZIP entries are forbidden.");
            continue;
        }

        let max_entry = if name == "manifest.json" {
            LIMITS_MANIFEST_MAX_BYTES
        } else {
            LIMITS_SCENE_GLB_MAX_BYTES
        };

        let mut buf = Vec::new();
        let mut chunk = [0u8; 65536];
        loop {
            match entry.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => {
                    total_uncompressed = total_uncompressed.saturating_add(n as u64);
                    if buf.len() + n > max_entry || total_uncompressed > LIMITS_UNCOMPRESSED_MAX_BYTES {
                        report.error("VIZ_PACKAGE_LIMIT", &name, "Archive uncompressed byte limit exceeded.");
                        return LoadOutcome::Invalid(report);
                    }
                    buf.extend_from_slice(&chunk[..n]);
                }
                Err(e) => {
                    report.error("VIZ_SCHEMA_INVALID", &name, format!("Decompression error: {e}"));
                    return LoadOutcome::Invalid(report);
                }
            }
        }
        payloads.insert(name, buf);
    }

    let manifest_bytes = match payloads.get("manifest.json") {
        Some(b) => b,
        None => {
            report.error("VIZ_ASSET_MISSING", "manifest.json", "Missing required manifest.json.");
            return LoadOutcome::Invalid(report);
        }
    };
    let manifest_str = match std::str::from_utf8(manifest_bytes) {
        Ok(s) => s,
        Err(_) => {
            report.error("VIZ_SCHEMA_INVALID", "manifest.json", "manifest.json is not valid UTF-8.");
            return LoadOutcome::Invalid(report);
        }
    };
    let manifest = match parse_manifest_json(manifest_str) {
        Ok(m) => m,
        Err(issue) => {
            report.errors.push(issue);
            report.valid = false;
            return LoadOutcome::Invalid(report);
        }
    };

    validate_manifest(&manifest, &mut report);

    // Cross-check declared assets vs archive entries
    let mut declared_paths = HashSet::new();
    for (i, a) in manifest.assets.iter().enumerate() {
        declared_paths.insert(a.path.as_str());
        match payloads.get(&a.path) {
            None => report.error("VIZ_ASSET_MISSING", format!("assets[{i}].path"), format!("Asset '{}' missing from archive.", a.path)),
            Some(bytes) => {
                if bytes.len() as u64 != a.bytes {
                    report.error("VIZ_ASSET_HASH_MISMATCH", format!("assets[{i}].bytes"), format!("Size mismatch for '{}'.", a.path));
                }
                let digest = sha256_hex(bytes);
                if digest != a.sha256 {
                    report.error("VIZ_ASSET_HASH_MISMATCH", format!("assets[{i}].sha256"), format!("SHA-256 mismatch for '{}'.", a.path));
                }
            }
        }
    }
    for name in payloads.keys() {
        if name != "manifest.json" && !declared_paths.contains(name.as_str()) {
            report.error("VIZ_SCHEMA_INVALID", name, format!("Undeclared file '{name}' in archive."));
        }
    }

    let scene_bytes = match payloads.get("scene.glb") {
        Some(b) => b,
        None => {
            report.error("VIZ_ASSET_MISSING", "scene.glb", "Missing required scene.glb.");
            return LoadOutcome::Invalid(report);
        }
    };

    let glb_meta = match inspect_glb(scene_bytes, &mut report) {
        Some(m) => m,
        None => return LoadOutcome::Invalid(report),
    };

    if !glb_meta.camera_node_ids.contains(&manifest.render.camera) {
        report.error("VIZ_TARGET_MISSING", "render.camera", format!("Camera UUID '{}' not found in scene.glb.", manifest.render.camera));
    }
    for (i, clip) in manifest.timeline.clips.iter().enumerate() {
        if clip.animation_index as usize >= glb_meta.animation_count {
            report.error(
                "VIZ_TARGET_MISSING",
                format!("timeline.clips[{i}].animationIndex"),
                format!("animationIndex {} out of range.", clip.animation_index),
            );
        }
    }
    for (i, eff) in manifest.effects.iter().enumerate() {
        if !glb_meta.node_ids.contains(&eff.anchor) {
            report.error("VIZ_TARGET_MISSING", format!("effects[{i}].anchor"), format!("Effect anchor UUID '{}' not found.", eff.anchor));
        }
    }
    for (i, b) in manifest.bindings.iter().enumerate() {
        if let BindingTarget::Node { node, property } = &b.target {
            if !glb_meta.node_ids.contains(node) {
                report.error("VIZ_TARGET_MISSING", format!("bindings[{i}].target.node"), format!("Node UUID '{node}' not found in scene.glb."));
            } else if property == "material.emissionMultiplier" && !glb_meta.emissive_node_ids.contains(node) {
                report.warn("VIZ_EMISSIVE_ZERO", format!("bindings[{i}].target.node"), format!("Node '{node}' has no positive emissiveFactor."));
            } else if property == "light.intensityMultiplier" && !glb_meta.light_node_ids.contains(node) {
                report.warn("VIZ_LIGHT_MISSING", format!("bindings[{i}].target.node"), format!("Node '{node}' has no KHR_lights_punctual."));
            }
        }
    }

    if !report.valid {
        return LoadOutcome::Invalid(report);
    }

    LoadOutcome::Valid(ValidatedPackage {
        manifest,
        glb_metadata: glb_meta,
        scene_glb_bytes: scene_bytes.len(),
        scene_glb: scene_bytes.clone(),
        package_sha256,
        warnings: report.warnings,
    })
}
