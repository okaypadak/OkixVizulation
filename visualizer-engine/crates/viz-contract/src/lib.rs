//! VPF v1.0 contract types, capability registry, and semantic validator (no Bevy dependency).

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

pub const SUPPORTED_FORMAT_MAJOR_MINOR: &str = "1.0.";

pub const LIMITS_MANIFEST_MAX_BYTES: usize = 1_048_576;
pub const LIMITS_PACKAGE_MAX_BYTES: u64 = 536_870_912;
pub const LIMITS_UNCOMPRESSED_MAX_BYTES: u64 = 1_073_741_824;
pub const LIMITS_MAX_ENTRIES: usize = 128;
pub const LIMITS_SCENE_GLB_MAX_BYTES: usize = 536_870_912;
pub const LIMITS_MAX_PATH_LEN: usize = 160;
pub const LIMITS_MAX_NODES: usize = 4096;
pub const LIMITS_MAX_TRIANGLES: usize = 2_000_000;
pub const LIMITS_MAX_TEXTURES: usize = 128;
pub const LIMITS_MAX_TOTAL_PARTICLE_CAPACITY: u64 = 200_000;
pub const LIMITS_MAX_BINDINGS: usize = 512;
pub const LIMITS_MAX_EFFECTS: usize = 64;
pub const LIMITS_MAX_CLIPS: usize = 32;

pub const SUPPORTED_CAPABILITIES: &[&str] = &[
    "gltf.core@1",
    "gltf.lights@1",
    "binding.scalar@1",
    "material.emission@1",
    "post.bloom@1",
    "particle.ring@1",
];

pub const ALLOWED_GLTF_EXTENSIONS_REQUIRED: &[&str] = &[
    "KHR_lights_punctual",
    "KHR_materials_emissive_strength",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValidationIssue {
    pub code: String,
    pub path: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValidationReport {
    pub valid: bool,
    pub errors: Vec<ValidationIssue>,
    pub warnings: Vec<ValidationIssue>,
}

impl ValidationReport {
    pub fn ok() -> Self {
        Self {
            valid: true,
            errors: Vec::new(),
            warnings: Vec::new(),
        }
    }

    pub fn error(&mut self, code: &str, path: impl Into<String>, message: impl Into<String>) {
        self.valid = false;
        self.errors.push(ValidationIssue {
            code: code.to_string(),
            path: path.into(),
            message: message.into(),
        });
    }

    pub fn warn(&mut self, code: &str, path: impl Into<String>, message: impl Into<String>) {
        self.warnings.push(ValidationIssue {
            code: code.to_string(),
            path: path.into(),
            message: message.into(),
        });
    }

    pub fn exit_code(&self) -> i32 {
        if self.valid {
            0
        } else if self
            .errors
            .iter()
            .any(|e| e.code == "VIZ_CAPABILITY_UNSUPPORTED")
        {
            4
        } else {
            3
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Manifest {
    pub format_version: String,
    pub id: String,
    pub revision: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    pub scene: SceneRef,
    pub assets: Vec<AssetEntry>,
    pub required_capabilities: Vec<String>,
    pub render: RenderConfig,
    pub timeline: TimelineConfig,
    pub controls: ControlsConfig,
    pub bindings: Vec<Binding>,
    pub effects: Vec<EffectConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SceneRef {
    pub path: String,
    pub scene_index: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AssetEntry {
    pub path: String,
    pub bytes: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RenderConfig {
    pub camera: Uuid,
    pub background_linear: [f32; 3],
    pub exposure_ev: f32,
    pub tone_mapping: ToneMapping,
    pub bloom: BloomConfig,
    pub preferred_aspect: [u32; 2],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToneMapping {
    AcesFitted,
    Neutral,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BloomConfig {
    pub enabled: bool,
    pub intensity: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TimelineConfig {
    pub duration_seconds: f64,
    pub loop_flag: bool,
    pub clips: Vec<ClipConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ClipConfig {
    pub id: String,
    pub animation_index: u32,
    pub start_seconds: f64,
    pub end_seconds: f64,
    pub speed: f64,
    pub repeat: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ControlsConfig {
    pub sensitivity: f32,
    pub seed: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Binding {
    pub id: String,
    pub target: BindingTarget,
    pub input: AudioInput,
    pub mode: BindingMode,
    pub input_range: [f32; 2],
    pub output_range: [f32; 2],
    pub curve: CurveKind,
    pub attack_ms: f32,
    pub release_ms: f32,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(untagged)]
pub enum BindingTarget {
    Node { node: Uuid, property: String },
    Effect { effect: String, property: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AudioInput {
    #[serde(rename = "audio.sub")]
    Sub,
    #[serde(rename = "audio.bass")]
    Bass,
    #[serde(rename = "audio.lowMid")]
    LowMid,
    #[serde(rename = "audio.mid")]
    Mid,
    #[serde(rename = "audio.highMid")]
    HighMid,
    #[serde(rename = "audio.high")]
    High,
    #[serde(rename = "audio.rms")]
    Rms,
    #[serde(rename = "audio.kick")]
    Kick,
    #[serde(rename = "audio.onset")]
    Onset,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BindingMode {
    Set,
    Add,
    Multiply,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CurveKind {
    Linear,
    EaseIn,
    EaseOut,
    Smoothstep,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EffectConfig {
    pub id: String,
    #[serde(rename = "type")]
    pub effect_type: String,
    pub anchor: Uuid,
    pub params: serde_json::Value,
}

#[derive(Debug, Clone, Copy)]
pub struct PropertyRule {
    pub is_node: bool,
    pub mode: BindingMode,
    pub min: f32,
    pub max: f32,
    pub required_capability: &'static str,
}

pub fn property_rule(name: &str) -> Option<PropertyRule> {
    let pi2 = std::f32::consts::TAU;
    Some(match name {
        "scale.uniform" => PropertyRule {
            is_node: true,
            mode: BindingMode::Multiply,
            min: 0.01,
            max: 20.0,
            required_capability: "binding.scalar@1",
        },
        "rotation.x" | "rotation.y" | "rotation.z" => PropertyRule {
            is_node: true,
            mode: BindingMode::Add,
            min: -pi2,
            max: pi2,
            required_capability: "binding.scalar@1",
        },
        "translation.x" | "translation.y" | "translation.z" => PropertyRule {
            is_node: true,
            mode: BindingMode::Add,
            min: -100.0,
            max: 100.0,
            required_capability: "binding.scalar@1",
        },
        "material.emissionMultiplier" => PropertyRule {
            is_node: true,
            mode: BindingMode::Set,
            min: 0.0,
            max: 32.0,
            required_capability: "material.emission@1",
        },
        "light.intensityMultiplier" => PropertyRule {
            is_node: true,
            mode: BindingMode::Set,
            min: 0.0,
            max: 16.0,
            required_capability: "gltf.lights@1",
        },
        "spawnRate" => PropertyRule {
            is_node: false,
            mode: BindingMode::Set,
            min: 0.0,
            max: 100_000.0,
            required_capability: "particle.ring@1",
        },
        "burstCount" => PropertyRule {
            is_node: false,
            mode: BindingMode::Set,
            min: 0.0,
            max: 10_000.0,
            required_capability: "particle.burst@1",
        },
        _ => return None,
    })
}

pub fn is_valid_slug(s: &str) -> bool {
    let bytes = s.as_bytes();
    if bytes.len() < 2 || bytes.len() > 64 {
        return false;
    }
    if !bytes[0].is_ascii_lowercase() {
        return false;
    }
    bytes
        .iter()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'_' || *b == b'-')
}

pub fn is_valid_semver(s: &str) -> bool {
    if s.is_empty() || s.len() > 64 {
        return false;
    }
    let core = s.split(['-', '+']).next().unwrap_or("");
    let mut parts = core.split('.');
    let (Some(maj), Some(min), Some(pat), None) = (parts.next(), parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    let valid_num = |p: &str| {
        !p.is_empty()
            && p.bytes().all(|b| b.is_ascii_digit())
            && (p.len() == 1 || !p.starts_with('0'))
    };
    valid_num(maj) && valid_num(min) && valid_num(pat)
}

pub fn is_valid_capability(s: &str) -> bool {
    let Some((name, ver)) = s.split_once('@') else {
        return false;
    };
    if name.is_empty() || ver.is_empty() || ver.starts_with('0') {
        return false;
    }
    let first = name.as_bytes()[0];
    first.is_ascii_lowercase()
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'.' || b == b'-')
        && ver.bytes().all(|b| b.is_ascii_digit())
}

pub fn is_valid_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

pub fn is_safe_archive_path(path: &str) -> bool {
    if path.is_empty() || path.len() > LIMITS_MAX_PATH_LEN {
        return false;
    }
    if path.contains('\0') || path.contains('\\') || path.contains(':') {
        return false;
    }
    if path.starts_with('/') || path.ends_with('/') || path.contains("//") {
        return false;
    }
    for part in path.split('/') {
        if part.is_empty() || part == "." || part == ".." {
            return false;
        }
        if !part
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'_' || b == b'-')
        {
            return false;
        }
    }
    true
}

/// Custom deserialize helper because `loop` is a Rust keyword.
pub fn parse_manifest_json(raw: &str) -> Result<Manifest, ValidationIssue> {
    // Normalize JSON key "loop" -> "loopFlag" on the timeline object only when parsing.
    let mut val: serde_json::Value = serde_json::from_str(raw).map_err(|e| ValidationIssue {
        code: "VIZ_SCHEMA_INVALID".to_string(),
        path: "manifest.json".to_string(),
        message: format!("Invalid JSON: {e}"),
    })?;
    if let Some(tl) = val.get_mut("timeline").and_then(|v| v.as_object_mut()) {
        if let Some(loop_val) = tl.remove("loop") {
            tl.insert("loopFlag".to_string(), loop_val);
        }
    }
    serde_json::from_value(val).map_err(|e| ValidationIssue {
        code: "VIZ_SCHEMA_INVALID".to_string(),
        path: "manifest.json".to_string(),
        message: format!("Schema mismatch: {e}"),
    })
}

pub fn validate_manifest(m: &Manifest, report: &mut ValidationReport) {
    // Version check
    if !m.format_version.starts_with(SUPPORTED_FORMAT_MAJOR_MINOR)
        || !m.format_version[4..].bytes().all(|b| b.is_ascii_digit())
        || m.format_version.len() <= 4
    {
        report.error(
            "VIZ_VERSION_UNSUPPORTED",
            "formatVersion",
            format!("Unsupported formatVersion '{}'.", m.format_version),
        );
    }

    if !is_valid_slug(&m.id) {
        report.error("VIZ_SCHEMA_INVALID", "id", "id must be a lowercase slug.");
    }
    if !is_valid_semver(&m.revision) {
        report.error("VIZ_SCHEMA_INVALID", "revision", "revision must be a valid SemVer string.");
    }
    if m.title.is_empty() || m.title.len() > 128 {
        report.error("VIZ_SCHEMA_INVALID", "title", "title length must be 1..128.");
    }
    if m.description.len() > 2048 {
        report.error("VIZ_SCHEMA_INVALID", "description", "description max length is 2048.");
    }
    if m.scene.path != "scene.glb" || m.scene.scene_index != 0 {
        report.error("VIZ_SCHEMA_INVALID", "scene", "scene must be { path: 'scene.glb', sceneIndex: 0 }.");
    }

    // Assets
    let mut seen_assets = HashSet::new();
    if m.assets.is_empty() || m.assets.len() > LIMITS_MAX_ENTRIES {
        report.error("VIZ_SCHEMA_INVALID", "assets", "assets length must be 1..128.");
    }
    for (i, a) in m.assets.iter().enumerate() {
        let p = format!("assets[{i}]");
        if !is_safe_archive_path(&a.path) {
            report.error("VIZ_ZIP_PATH_INVALID", format!("{p}.path"), format!("Invalid path '{}'.", a.path));
        } else if !seen_assets.insert(a.path.to_ascii_lowercase()) {
            report.error("VIZ_DUPLICATE_ID", format!("{p}.path"), format!("Duplicate asset path '{}'.", a.path));
        }
        if a.bytes == 0 || a.bytes > LIMITS_SCENE_GLB_MAX_BYTES as u64 {
            report.error("VIZ_SCHEMA_INVALID", format!("{p}.bytes"), "Invalid asset byte count.");
        }
        if !is_valid_sha256_hex(&a.sha256) {
            report.error("VIZ_SCHEMA_INVALID", format!("{p}.sha256"), "Invalid sha256 hex digest.");
        }
    }

    // Capabilities
    let supported: HashSet<&str> = SUPPORTED_CAPABILITIES.iter().copied().collect();
    let mut declared = HashSet::new();
    for (i, cap) in m.required_capabilities.iter().enumerate() {
        let p = format!("requiredCapabilities[{i}]");
        if !is_valid_capability(cap) {
            report.error("VIZ_SCHEMA_INVALID", p, format!("Invalid capability format '{cap}'."));
        } else if !declared.insert(cap.as_str()) {
            report.error("VIZ_DUPLICATE_ID", p, format!("Duplicate capability '{cap}'."));
        } else if !supported.contains(cap.as_str()) {
            report.error("VIZ_CAPABILITY_UNSUPPORTED", p, format!("Unsupported capability '{cap}'."));
        }
    }
    if !declared.contains("gltf.core@1") {
        report.error("VIZ_SCHEMA_INVALID", "requiredCapabilities", "gltf.core@1 is mandatory.");
    }

    // Render bounds
    for c in m.render.background_linear {
        if !c.is_finite() || !(0.0..=16.0).contains(&c) {
            report.error("VIZ_SCHEMA_INVALID", "render.backgroundLinear", "Must be finite floats in [0, 16].");
            break;
        }
    }
    if !m.render.exposure_ev.is_finite() || !(-8.0..=8.0).contains(&m.render.exposure_ev) {
        report.error("VIZ_SCHEMA_INVALID", "render.exposureEv", "exposureEv must be in [-8, 8].");
    }
    if !m.render.bloom.intensity.is_finite() || !(0.0..=1.0).contains(&m.render.bloom.intensity) {
        report.error("VIZ_SCHEMA_INVALID", "render.bloom.intensity", "Must be in [0, 1].");
    }
    if m.render.preferred_aspect.iter().any(|&v| v == 0 || v > 32) {
        report.error("VIZ_SCHEMA_INVALID", "render.preferredAspect", "Must be integers in [1, 32].");
    }

    // Timeline
    if !m.timeline.duration_seconds.is_finite() || m.timeline.duration_seconds <= 0.0 || m.timeline.duration_seconds > 3600.0 {
        report.error("VIZ_SCHEMA_INVALID", "timeline.durationSeconds", "Must be in (0, 3600].");
    }
    if m.timeline.clips.len() > LIMITS_MAX_CLIPS {
        report.error("VIZ_PACKAGE_LIMIT", "timeline.clips", "Exceeded max clips.");
    }
    let mut clip_ids = HashSet::new();
    for (i, c) in m.timeline.clips.iter().enumerate() {
        let p = format!("timeline.clips[{i}]");
        if !is_valid_slug(&c.id) {
            report.error("VIZ_SCHEMA_INVALID", format!("{p}.id"), "Invalid clip slug.");
        } else if !clip_ids.insert(c.id.as_str()) {
            report.error("VIZ_DUPLICATE_ID", format!("{p}.id"), format!("Duplicate clip id '{}'.", c.id));
        }
        if c.start_seconds < 0.0 || c.end_seconds <= c.start_seconds || c.end_seconds > m.timeline.duration_seconds {
            report.error("VIZ_SCHEMA_INVALID", &p, "Invalid clip start/end bounds.");
        }
        if c.speed <= 0.0 || c.speed > 4.0 || !c.speed.is_finite() {
            report.error("VIZ_SCHEMA_INVALID", format!("{p}.speed"), "Clip speed must be in (0, 4].");
        }
    }

    // Controls
    if !m.controls.sensitivity.is_finite() || !(0.0..=4.0).contains(&m.controls.sensitivity) {
        report.error("VIZ_SCHEMA_INVALID", "controls.sensitivity", "sensitivity must be in [0, 4].");
    }

    // Effects
    if m.effects.len() > LIMITS_MAX_EFFECTS {
        report.error("VIZ_PACKAGE_LIMIT", "effects", "Exceeded max effects.");
    }
    let mut effect_ids = HashSet::new();
    let mut total_capacity: u64 = 0;
    for (i, eff) in m.effects.iter().enumerate() {
        let p = format!("effects[{i}]");
        if !is_valid_slug(&eff.id) {
            report.error("VIZ_SCHEMA_INVALID", format!("{p}.id"), "Invalid effect slug.");
        } else if !effect_ids.insert(eff.id.as_str()) {
            report.error("VIZ_DUPLICATE_ID", format!("{p}.id"), format!("Duplicate effect id '{}'.", eff.id));
        }
        if eff.effect_type != "particle.ring@1" {
            report.error("VIZ_CAPABILITY_UNSUPPORTED", format!("{p}.type"), format!("Unsupported effect type '{}'.", eff.effect_type));
        } else if !declared.contains("particle.ring@1") {
            report.error("VIZ_CAPABILITY_UNSUPPORTED", format!("{p}.type"), "particle.ring@1 missing from requiredCapabilities.");
        } else if let Some(obj) = eff.params.as_object() {
            const REQ_PARAMS: &[&str] = &[
                "radius",
                "capacity",
                "spawnRate",
                "lifetimeSeconds",
                "speed",
                "size",
                "colorLinear",
            ];
            for req in REQ_PARAMS {
                if !obj.contains_key(*req) {
                    report.error("VIZ_SCHEMA_INVALID", format!("{p}.params.{req}"), format!("Missing required effect param '{req}'."));
                }
            }
            for k in obj.keys() {
                if !REQ_PARAMS.contains(&k.as_str()) {
                    report.error("VIZ_SCHEMA_INVALID", format!("{p}.params.{k}"), format!("Unexpected effect param '{k}'."));
                }
            }
            let check_num = |rep: &mut ValidationReport, key: &str, min_inc: Option<f64>, min_exc: Option<f64>, max_inc: f64| {
                if let Some(v) = obj.get(key) {
                    match v.as_f64() {
                        Some(f) if f.is_finite() => {
                            if let Some(lo) = min_exc {
                                if f <= lo {
                                    rep.error("VIZ_SCHEMA_INVALID", format!("{p}.params.{key}"), format!("Must be > {lo}."));
                                }
                            }
                            if let Some(lo) = min_inc {
                                if f < lo {
                                    rep.error("VIZ_SCHEMA_INVALID", format!("{p}.params.{key}"), format!("Must be >= {lo}."));
                                }
                            }
                            if f > max_inc {
                                rep.error("VIZ_SCHEMA_INVALID", format!("{p}.params.{key}"), format!("Must be <= {max_inc}."));
                            }
                        }
                        _ => rep.error("VIZ_SCHEMA_INVALID", format!("{p}.params.{key}"), "Must be a finite number."),
                    }
                }
            };
            check_num(report, "radius", None, Some(0.0), 100.0);
            check_num(report, "spawnRate", Some(0.0), None, 100_000.0);
            check_num(report, "lifetimeSeconds", None, Some(0.0), 60.0);
            check_num(report, "speed", Some(0.0), None, 100.0);
            check_num(report, "size", None, Some(0.0), 10.0);
            if let Some(cap_v) = obj.get("capacity") {
                match cap_v.as_u64() {
                    Some(cap) if (1..=200_000).contains(&cap) => {
                        total_capacity = total_capacity.saturating_add(cap);
                    }
                    _ => report.error("VIZ_SCHEMA_INVALID", format!("{p}.params.capacity"), "capacity must be an integer in [1, 200000]."),
                }
            }
            if let Some(col) = obj.get("colorLinear") {
                let valid_col = col
                    .as_array()
                    .map(|arr| {
                        arr.len() == 3
                            && arr.iter().all(|c| {
                                c.as_f64()
                                    .map(|f| f.is_finite() && (0.0..=16.0).contains(&f))
                                    .unwrap_or(false)
                            })
                    })
                    .unwrap_or(false);
                if !valid_col {
                    report.error("VIZ_SCHEMA_INVALID", format!("{p}.params.colorLinear"), "colorLinear must be 3 finite floats in [0, 16].");
                }
            }
        } else {
            report.error("VIZ_SCHEMA_INVALID", format!("{p}.params"), "params must be an object.");
        }
    }
    if total_capacity > LIMITS_MAX_TOTAL_PARTICLE_CAPACITY {
        report.error("VIZ_BUDGET_EXCEEDED", "effects", "Total particle capacity exceeds 200000.");
    }

    // Bindings
    if m.bindings.len() > LIMITS_MAX_BINDINGS {
        report.error("VIZ_PACKAGE_LIMIT", "bindings", "Exceeded max bindings.");
    }
    let mut binding_ids = HashSet::new();
    let mut target_seen: HashMap<(&str, String, String), ()> = HashMap::new();
    for (i, b) in m.bindings.iter().enumerate() {
        let p = format!("bindings[{i}]");
        if !is_valid_slug(&b.id) {
            report.error("VIZ_SCHEMA_INVALID", format!("{p}.id"), "Invalid binding slug.");
        } else if !binding_ids.insert(b.id.as_str()) {
            report.error("VIZ_DUPLICATE_ID", format!("{p}.id"), format!("Duplicate binding id '{}'.", b.id));
        }
        if b.input_range[0] < 0.0 || b.input_range[1] > 1.0 || b.input_range[0] >= b.input_range[1] {
            report.error("VIZ_SCHEMA_INVALID", format!("{p}.inputRange"), "inputRange must be ascending within [0, 1].");
        }
        if !b.output_range[0].is_finite() || !b.output_range[1].is_finite() {
            report.error("VIZ_SCHEMA_INVALID", format!("{p}.outputRange"), "outputRange must be finite.");
        }
        if !(0.0..=10_000.0).contains(&b.attack_ms) || !(0.0..=10_000.0).contains(&b.release_ms) {
            report.error("VIZ_SCHEMA_INVALID", &p, "attackMs/releaseMs must be in [0, 10000].");
        }

        let (kind, id_str, prop) = match &b.target {
            BindingTarget::Node { node, property } => ("node", node.to_string(), property.clone()),
            BindingTarget::Effect { effect, property } => {
                if !effect_ids.contains(effect.as_str()) {
                    report.error("VIZ_TARGET_MISSING", format!("{p}.target.effect"), format!("Effect '{effect}' not declared."));
                }
                ("effect", effect.clone(), property.clone())
            }
        };

        if target_seen.insert((kind, id_str, prop.clone()), ()).is_some() {
            report.error("VIZ_BINDING_CONFLICT", format!("{p}.target"), format!("Conflicting binding on property '{prop}'."));
        }

        match property_rule(&prop) {
            None => report.error("VIZ_PROPERTY_UNSUPPORTED", format!("{p}.target.property"), format!("Unsupported property '{prop}'.")),
            Some(rule) => {
                if (kind == "node") != rule.is_node {
                    report.error("VIZ_PROPERTY_UNSUPPORTED", format!("{p}.target.property"), format!("Property '{prop}' does not match target kind '{kind}'."));
                }
                if !declared.contains(rule.required_capability) {
                    report.error("VIZ_CAPABILITY_UNSUPPORTED", format!("{p}.target.property"), format!("Property '{prop}' requires '{}'.", rule.required_capability));
                }
                if b.mode != rule.mode {
                    report.error("VIZ_PROPERTY_UNSUPPORTED", format!("{p}.mode"), format!("Property '{prop}' requires mode {:?}.", rule.mode));
                }
                for ov in b.output_range {
                    if ov < rule.min || ov > rule.max {
                        report.error("VIZ_PROPERTY_UNSUPPORTED", format!("{p}.outputRange"), format!("Value {ov} outside [{}, {}] for '{prop}'.", rule.min, rule.max));
                    }
                }
            }
        }
    }
}
