"""Zero-dependency VPF v1.0 schema, container security, GLB, and semantic validator."""

from __future__ import annotations

import argparse
import hashlib
import json
import math
import stat
import sys
import zipfile
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

from .glb_export import GlbError, inspect_glb
from .identifiers import (
    is_safe_archive_path,
    is_valid_capability,
    is_valid_semver,
    is_valid_sha256,
    is_valid_slug,
    is_valid_uuid,
)

DEFAULT_CONTRACTS_DIR = Path(__file__).resolve().parent.parent / "contracts" / "v1"

AUDIO_INPUTS = {
    "audio.sub",
    "audio.bass",
    "audio.lowMid",
    "audio.mid",
    "audio.highMid",
    "audio.high",
    "audio.rms",
    "audio.kick",
    "audio.onset",
}
CURVES = {"linear", "ease_in", "ease_out", "smoothstep"}
MODES = {"set", "add", "multiply"}
TONE_MAPPINGS = {"aces_fitted", "neutral"}
NODE_PROPERTIES = {
    "scale.uniform",
    "rotation.x",
    "rotation.y",
    "rotation.z",
    "translation.x",
    "translation.y",
    "translation.z",
    "material.emissionMultiplier",
    "light.intensityMultiplier",
}
EFFECT_PROPERTIES = {"spawnRate", "burstCount"}


@dataclass
class Issue:
    code: str
    path: str
    message: str

    def to_dict(self) -> dict[str, str]:
        return {"code": self.code, "path": self.path, "message": self.message}


@dataclass
class ValidationResult:
    valid: bool = True
    errors: list[Issue] = field(default_factory=list)
    warnings: list[Issue] = field(default_factory=list)
    manifest: dict[str, Any] | None = None

    def error(self, code: str, path: str, message: str) -> None:
        self.valid = False
        self.errors.append(Issue(code=code, path=path, message=message))

    def warn(self, code: str, path: str, message: str) -> None:
        self.warnings.append(Issue(code=code, path=path, message=message))

    def to_dict(self) -> dict[str, Any]:
        return {
            "valid": self.valid,
            "errors": [e.to_dict() for e in self.errors],
            "warnings": [w.to_dict() for w in self.warnings],
        }


def _is_finite_number(val: object) -> bool:
    return isinstance(val, (int, float)) and not isinstance(val, bool) and math.isfinite(float(val))


def _is_int(val: object) -> bool:
    return isinstance(val, int) and not isinstance(val, bool)


def load_capabilities(contracts_dir: Path | None = None) -> dict[str, Any]:
    cdir = contracts_dir or DEFAULT_CONTRACTS_DIR
    return json.loads((cdir / "capabilities.json").read_text(encoding="utf-8"))


def _check_extra_keys(obj: dict[str, Any], allowed: set[str], path: str, res: ValidationResult) -> None:
    for k in obj.keys():
        if k not in allowed:
            res.error("VIZ_SCHEMA_INVALID", f"{path}.{k}" if path else k, f"Unexpected property '{k}'.")


def _check_required_keys(obj: dict[str, Any], required: set[str], path: str, res: ValidationResult) -> None:
    for k in required:
        if k not in obj:
            res.error("VIZ_SCHEMA_INVALID", f"{path}.{k}" if path else k, f"Missing required property '{k}'.")


def validate_manifest_dict(
    manifest: Any,
    caps_registry: dict[str, Any],
    res: ValidationResult,
) -> None:
    if not isinstance(manifest, dict):
        res.error("VIZ_SCHEMA_INVALID", "", "Manifest root must be a JSON object.")
        return

    required_root = {
        "formatVersion",
        "id",
        "revision",
        "title",
        "scene",
        "assets",
        "requiredCapabilities",
        "render",
        "timeline",
        "controls",
        "bindings",
        "effects",
    }
    allowed_root = required_root | {"description"}
    _check_required_keys(manifest, required_root, "", res)
    _check_extra_keys(manifest, allowed_root, "", res)

    fmt_ver = manifest.get("formatVersion")
    supported_versions = caps_registry.get("supportedFormatVersions", ["1.0.0"])
    if not isinstance(fmt_ver, str):
        res.error("VIZ_SCHEMA_INVALID", "formatVersion", "formatVersion must be a string.")
    elif not (fmt_ver in supported_versions or fmt_ver.startswith("1.0.") and fmt_ver[4:].isdigit()):
        res.error("VIZ_VERSION_UNSUPPORTED", "formatVersion", f"Unsupported formatVersion '{fmt_ver}'.")

    if "id" in manifest and not is_valid_slug(manifest["id"]):
        res.error("VIZ_SCHEMA_INVALID", "id", "id must be a lowercase slug (2-64 chars).")

    if "revision" in manifest and not is_valid_semver(manifest["revision"]):
        res.error("VIZ_SCHEMA_INVALID", "revision", "revision must be a valid SemVer string.")

    title = manifest.get("title")
    if "title" in manifest and (not isinstance(title, str) or not (1 <= len(title) <= 128)):
        res.error("VIZ_SCHEMA_INVALID", "title", "title must be a string of length 1..128.")

    desc = manifest.get("description", "")
    if not isinstance(desc, str) or len(desc) > 2048:
        res.error("VIZ_SCHEMA_INVALID", "description", "description must be a string of max length 2048.")

    # Scene
    scene = manifest.get("scene")
    if isinstance(scene, dict):
        _check_required_keys(scene, {"path", "sceneIndex"}, "scene", res)
        _check_extra_keys(scene, {"path", "sceneIndex"}, "scene", res)
        if scene.get("path") != "scene.glb":
            res.error("VIZ_SCHEMA_INVALID", "scene.path", "scene.path must be 'scene.glb'.")
        if scene.get("sceneIndex") != 0 or isinstance(scene.get("sceneIndex"), bool):
            res.error("VIZ_SCHEMA_INVALID", "scene.sceneIndex", "scene.sceneIndex must be 0.")
    elif "scene" in manifest:
        res.error("VIZ_SCHEMA_INVALID", "scene", "scene must be an object.")

    # Assets
    limits = caps_registry["limits"]
    assets = manifest.get("assets")
    seen_asset_paths: set[str] = set()
    if isinstance(assets, list):
        if not (1 <= len(assets) <= limits["maxEntries"]):
            res.error("VIZ_SCHEMA_INVALID", "assets", "assets length must be between 1 and 128.")
        for i, item in enumerate(assets):
            p = f"assets[{i}]"
            if not isinstance(item, dict):
                res.error("VIZ_SCHEMA_INVALID", p, "Asset entry must be an object.")
                continue
            _check_required_keys(item, {"path", "bytes", "sha256"}, p, res)
            _check_extra_keys(item, {"path", "bytes", "sha256"}, p, res)
            ap = item.get("path")
            if not is_safe_archive_path(ap, limits["maxPathLength"]):
                res.error("VIZ_ZIP_PATH_INVALID", f"{p}.path", f"Invalid asset path '{ap}'.")
            elif ap.lower() in seen_asset_paths:
                res.error("VIZ_DUPLICATE_ID", f"{p}.path", f"Duplicate asset path '{ap}'.")
            else:
                seen_asset_paths.add(ap.lower())
            ab = item.get("bytes")
            if not _is_int(ab) or ab < 1 or ab > limits["sceneGlbMaxBytes"]:
                res.error("VIZ_SCHEMA_INVALID", f"{p}.bytes", "Asset bytes must be a positive integer <= 512 MiB.")
            ah = item.get("sha256")
            if not is_valid_sha256(ah):
                res.error("VIZ_SCHEMA_INVALID", f"{p}.sha256", "sha256 must be 64 lowercase hex characters.")
    elif "assets" in manifest:
        res.error("VIZ_SCHEMA_INVALID", "assets", "assets must be an array.")

    # Required capabilities
    caps_def = caps_registry["capabilities"]
    req_caps = manifest.get("requiredCapabilities")
    declared_caps: set[str] = set()
    if isinstance(req_caps, list):
        if not (1 <= len(req_caps) <= 64):
            res.error("VIZ_SCHEMA_INVALID", "requiredCapabilities", "requiredCapabilities must contain 1..64 items.")
        for i, cap in enumerate(req_caps):
            p = f"requiredCapabilities[{i}]"
            if not is_valid_capability(cap):
                res.error("VIZ_SCHEMA_INVALID", p, f"Invalid capability format '{cap}'.")
            elif cap in declared_caps:
                res.error("VIZ_DUPLICATE_ID", p, f"Duplicate capability '{cap}'.")
            else:
                declared_caps.add(cap)
                entry = caps_def.get(cap)
                if not entry or entry.get("status") != "supported":
                    res.error("VIZ_CAPABILITY_UNSUPPORTED", p, f"Capability '{cap}' is not supported.")
        if "gltf.core@1" not in declared_caps:
            res.error("VIZ_SCHEMA_INVALID", "requiredCapabilities", "gltf.core@1 is mandatory.")
    elif "requiredCapabilities" in manifest:
        res.error("VIZ_SCHEMA_INVALID", "requiredCapabilities", "requiredCapabilities must be an array.")

    # Render
    render = manifest.get("render")
    if isinstance(render, dict):
        req_r = {"camera", "backgroundLinear", "exposureEv", "toneMapping", "bloom", "preferredAspect"}
        _check_required_keys(render, req_r, "render", res)
        _check_extra_keys(render, req_r, "render", res)
        if not is_valid_uuid(render.get("camera")):
            res.error("VIZ_SCHEMA_INVALID", "render.camera", "render.camera must be a valid UUID.")
        bg = render.get("backgroundLinear")
        if not isinstance(bg, list) or len(bg) != 3 or not all(_is_finite_number(c) and 0.0 <= float(c) <= 16.0 for c in bg):
            res.error("VIZ_SCHEMA_INVALID", "render.backgroundLinear", "Must be 3 finite floats in [0, 16].")
        exp = render.get("exposureEv")
        if not _is_finite_number(exp) or not (-8.0 <= float(exp) <= 8.0):
            res.error("VIZ_SCHEMA_INVALID", "render.exposureEv", "exposureEv must be in [-8, 8].")
        if render.get("toneMapping") not in TONE_MAPPINGS:
            res.error("VIZ_SCHEMA_INVALID", "render.toneMapping", "toneMapping must be 'aces_fitted' or 'neutral'.")
        bloom = render.get("bloom")
        if isinstance(bloom, dict):
            _check_required_keys(bloom, {"enabled", "intensity"}, "render.bloom", res)
            _check_extra_keys(bloom, {"enabled", "intensity"}, "render.bloom", res)
            if not isinstance(bloom.get("enabled"), bool):
                res.error("VIZ_SCHEMA_INVALID", "render.bloom.enabled", "Must be boolean.")
            bi = bloom.get("intensity")
            if not _is_finite_number(bi) or not (0.0 <= float(bi) <= 1.0):
                res.error("VIZ_SCHEMA_INVALID", "render.bloom.intensity", "Must be in [0, 1].")
        else:
            res.error("VIZ_SCHEMA_INVALID", "render.bloom", "bloom must be an object.")
        pa = render.get("preferredAspect")
        if not isinstance(pa, list) or len(pa) != 2 or not all(_is_int(v) and 1 <= v <= 32 for v in pa):
            res.error("VIZ_SCHEMA_INVALID", "render.preferredAspect", "Must be 2 integers in [1, 32].")
    elif "render" in manifest:
        res.error("VIZ_SCHEMA_INVALID", "render", "render must be an object.")

    # Timeline
    timeline = manifest.get("timeline")
    duration = 0.0
    if isinstance(timeline, dict):
        _check_required_keys(timeline, {"durationSeconds", "loop", "clips"}, "timeline", res)
        _check_extra_keys(timeline, {"durationSeconds", "loop", "clips"}, "timeline", res)
        dur = timeline.get("durationSeconds")
        if not _is_finite_number(dur) or not (0.0 < float(dur) <= 3600.0):
            res.error("VIZ_SCHEMA_INVALID", "timeline.durationSeconds", "Must be > 0 and <= 3600.")
        else:
            duration = float(dur)
        if not isinstance(timeline.get("loop"), bool):
            res.error("VIZ_SCHEMA_INVALID", "timeline.loop", "Must be boolean.")
        clips = timeline.get("clips")
        if isinstance(clips, list):
            if len(clips) > limits["maxClips"]:
                res.error("VIZ_PACKAGE_LIMIT", "timeline.clips", f"Exceeded max clips ({limits['maxClips']}).")
            seen_clip_ids: set[str] = set()
            for i, c in enumerate(clips):
                p = f"timeline.clips[{i}]"
                if not isinstance(c, dict):
                    res.error("VIZ_SCHEMA_INVALID", p, "Clip must be an object.")
                    continue
                _check_required_keys(c, {"id", "animationIndex", "startSeconds", "endSeconds", "speed", "repeat"}, p, res)
                _check_extra_keys(c, {"id", "animationIndex", "startSeconds", "endSeconds", "speed", "repeat"}, p, res)
                cid = c.get("id")
                if not is_valid_slug(cid):
                    res.error("VIZ_SCHEMA_INVALID", f"{p}.id", "Invalid clip slug.")
                elif cid in seen_clip_ids:
                    res.error("VIZ_DUPLICATE_ID", f"{p}.id", f"Duplicate clip id '{cid}'.")
                else:
                    seen_clip_ids.add(cid)
                s = c.get("startSeconds")
                e = c.get("endSeconds")
                if not _is_finite_number(s) or not _is_finite_number(e) or float(s) < 0.0 or float(e) <= float(s):
                    res.error("VIZ_SCHEMA_INVALID", p, "Clip must have 0 <= startSeconds < endSeconds.")
                elif duration > 0.0 and float(e) > duration:
                    res.error("VIZ_SCHEMA_INVALID", f"{p}.endSeconds", "Clip endSeconds exceeds timeline durationSeconds.")
                if not _is_int(c.get("animationIndex")) or c["animationIndex"] < 0:
                    res.error("VIZ_SCHEMA_INVALID", f"{p}.animationIndex", "Must be non-negative integer.")
                spd = c.get("speed")
                if not _is_finite_number(spd) or not (0.0 < float(spd) <= 4.0):
                    res.error("VIZ_SCHEMA_INVALID", f"{p}.speed", "Clip speed must be in (0, 4].")
                if not isinstance(c.get("repeat"), bool):
                    res.error("VIZ_SCHEMA_INVALID", f"{p}.repeat", "Must be boolean.")
        else:
            res.error("VIZ_SCHEMA_INVALID", "timeline.clips", "clips must be an array.")
    elif "timeline" in manifest:
        res.error("VIZ_SCHEMA_INVALID", "timeline", "timeline must be an object.")

    # Controls
    controls = manifest.get("controls")
    if isinstance(controls, dict):
        _check_required_keys(controls, {"sensitivity", "seed"}, "controls", res)
        _check_extra_keys(controls, {"sensitivity", "seed"}, "controls", res)
        sens = controls.get("sensitivity")
        if not _is_finite_number(sens) or not (0.0 <= float(sens) <= 4.0):
            res.error("VIZ_SCHEMA_INVALID", "controls.sensitivity", "sensitivity must be in [0, 4].")
        seed = controls.get("seed")
        if not _is_int(seed) or not (0 <= seed <= 0xFFFFFFFF):
            res.error("VIZ_SCHEMA_INVALID", "controls.seed", "seed must be an unsigned 32-bit integer.")
    elif "controls" in manifest:
        res.error("VIZ_SCHEMA_INVALID", "controls", "controls must be an object.")

    # Effects
    effect_defs = caps_registry.get("effects", {})
    effects = manifest.get("effects")
    effect_ids: set[str] = set()
    total_capacity = 0
    if isinstance(effects, list):
        if len(effects) > limits["maxEffects"]:
            res.error("VIZ_PACKAGE_LIMIT", "effects", f"Exceeded max effects ({limits['maxEffects']}).")
        for i, eff in enumerate(effects):
            p = f"effects[{i}]"
            if not isinstance(eff, dict):
                res.error("VIZ_SCHEMA_INVALID", p, "Effect must be an object.")
                continue
            _check_required_keys(eff, {"id", "type", "anchor", "params"}, p, res)
            _check_extra_keys(eff, {"id", "type", "anchor", "params"}, p, res)
            eid = eff.get("id")
            if not is_valid_slug(eid):
                res.error("VIZ_SCHEMA_INVALID", f"{p}.id", "Invalid effect id slug.")
            elif eid in effect_ids:
                res.error("VIZ_DUPLICATE_ID", f"{p}.id", f"Duplicate effect id '{eid}'.")
            else:
                effect_ids.add(eid)
            etype = eff.get("type")
            if etype not in effect_defs or effect_defs[etype].get("status") != "supported":
                res.error("VIZ_CAPABILITY_UNSUPPORTED", f"{p}.type", f"Unsupported effect type '{etype}'.")
            elif etype not in declared_caps:
                res.error("VIZ_CAPABILITY_UNSUPPORTED", f"{p}.type", f"Effect type '{etype}' missing from requiredCapabilities.")
            else:
                edef = effect_defs[etype]
                params = eff.get("params")
                if not isinstance(params, dict):
                    res.error("VIZ_SCHEMA_INVALID", f"{p}.params", "params must be an object.")
                else:
                    req_p = set(edef["requiredParams"])
                    _check_required_keys(params, req_p, f"{p}.params", res)
                    _check_extra_keys(params, req_p, f"{p}.params", res)
                    for pk, pspec in edef["params"].items():
                        if pk not in params:
                            continue
                        pv = params[pk]
                        pt = pspec["type"]
                        if pt == "integer":
                            if not _is_int(pv) or pv < pspec["min"] or pv > pspec["max"]:
                                res.error("VIZ_SCHEMA_INVALID", f"{p}.params.{pk}", f"Must be int in [{pspec['min']}, {pspec['max']}].")
                            elif pk == "capacity":
                                total_capacity += pv
                        elif pt == "number":
                            if not _is_finite_number(pv):
                                res.error("VIZ_SCHEMA_INVALID", f"{p}.params.{pk}", "Must be finite number.")
                            else:
                                fv = float(pv)
                                if "exclusiveMin" in pspec and fv <= pspec["exclusiveMin"]:
                                    res.error("VIZ_SCHEMA_INVALID", f"{p}.params.{pk}", f"Must be > {pspec['exclusiveMin']}.")
                                if "min" in pspec and fv < pspec["min"]:
                                    res.error("VIZ_SCHEMA_INVALID", f"{p}.params.{pk}", f"Must be >= {pspec['min']}.")
                                if fv > pspec["max"]:
                                    res.error("VIZ_SCHEMA_INVALID", f"{p}.params.{pk}", f"Must be <= {pspec['max']}.")
                        elif pt == "colorLinear3":
                            if (
                                not isinstance(pv, list)
                                or len(pv) != 3
                                or not all(_is_finite_number(c) and pspec["min"] <= float(c) <= pspec["max"] for c in pv)
                            ):
                                res.error("VIZ_SCHEMA_INVALID", f"{p}.params.{pk}", "Must be 3 finite floats in [0, 16].")
            if not is_valid_uuid(eff.get("anchor")):
                res.error("VIZ_SCHEMA_INVALID", f"{p}.anchor", "anchor must be a valid UUID.")
        if total_capacity > limits["maxTotalParticleCapacity"]:
            res.error(
                "VIZ_BUDGET_EXCEEDED",
                "effects",
                f"Total particle capacity {total_capacity} exceeds limit {limits['maxTotalParticleCapacity']}.",
            )
    elif "effects" in manifest:
        res.error("VIZ_SCHEMA_INVALID", "effects", "effects must be an array.")

    # Bindings
    prop_defs = caps_registry.get("properties", {})
    bindings = manifest.get("bindings")
    if isinstance(bindings, list):
        if len(bindings) > limits["maxBindings"]:
            res.error("VIZ_PACKAGE_LIMIT", "bindings", f"Exceeded max bindings ({limits['maxBindings']}).")
        seen_binding_ids: set[str] = set()
        seen_targets: set[tuple[str, str, str]] = set()
        for i, b in enumerate(bindings):
            p = f"bindings[{i}]"
            if not isinstance(b, dict):
                res.error("VIZ_SCHEMA_INVALID", p, "Binding must be an object.")
                continue
            req_b = {"id", "target", "input", "mode", "inputRange", "outputRange", "curve", "attackMs", "releaseMs"}
            _check_required_keys(b, req_b, p, res)
            _check_extra_keys(b, req_b, p, res)
            bid = b.get("id")
            if not is_valid_slug(bid):
                res.error("VIZ_SCHEMA_INVALID", f"{p}.id", "Invalid binding slug.")
            elif bid in seen_binding_ids:
                res.error("VIZ_DUPLICATE_ID", f"{p}.id", f"Duplicate binding id '{bid}'.")
            else:
                seen_binding_ids.add(bid)
            if b.get("input") not in AUDIO_INPUTS:
                res.error("VIZ_SCHEMA_INVALID", f"{p}.input", f"Unsupported audio input '{b.get('input')}'.")
            if b.get("mode") not in MODES:
                res.error("VIZ_SCHEMA_INVALID", f"{p}.mode", f"Unsupported binding mode '{b.get('mode')}'.")
            if b.get("curve") not in CURVES:
                res.error("VIZ_SCHEMA_INVALID", f"{p}.curve", f"Unsupported curve '{b.get('curve')}'.")
            ir = b.get("inputRange")
            if (
                not isinstance(ir, list)
                or len(ir) != 2
                or not all(_is_finite_number(v) and 0.0 <= float(v) <= 1.0 for v in ir)
                or float(ir[0]) >= float(ir[1])
            ):
                res.error("VIZ_SCHEMA_INVALID", f"{p}.inputRange", "inputRange must be [min, max] in [0,1] with min < max.")
            orr = b.get("outputRange")
            if not isinstance(orr, list) or len(orr) != 2 or not all(_is_finite_number(v) for v in orr):
                res.error("VIZ_SCHEMA_INVALID", f"{p}.outputRange", "outputRange must be 2 finite numbers.")
            for field_name in ("attackMs", "releaseMs"):
                tv = b.get(field_name)
                if not _is_finite_number(tv) or not (0.0 <= float(tv) <= 10000.0):
                    res.error("VIZ_SCHEMA_INVALID", f"{p}.{field_name}", f"{field_name} must be in [0, 10000].")

            target = b.get("target")
            if not isinstance(target, dict):
                res.error("VIZ_SCHEMA_INVALID", f"{p}.target", "target must be an object.")
                continue
            has_node = "node" in target
            has_effect = "effect" in target
            if has_node == has_effect:
                res.error("VIZ_SCHEMA_INVALID", f"{p}.target", "target must contain exactly one of 'node' or 'effect'.")
                continue
            prop = target.get("property")
            if has_node:
                _check_extra_keys(target, {"node", "property"}, f"{p}.target", res)
                tid = target.get("node")
                tkind = "node"
                if not is_valid_uuid(tid):
                    res.error("VIZ_SCHEMA_INVALID", f"{p}.target.node", "Must be a valid UUID.")
                if prop not in NODE_PROPERTIES:
                    res.error("VIZ_PROPERTY_UNSUPPORTED", f"{p}.target.property", f"Unsupported node property '{prop}'.")
            else:
                _check_extra_keys(target, {"effect", "property"}, f"{p}.target", res)
                tid = target.get("effect")
                tkind = "effect"
                if not is_valid_slug(tid):
                    res.error("VIZ_SCHEMA_INVALID", f"{p}.target.effect", "Must be a valid effect slug.")
                elif tid not in effect_ids:
                    res.error("VIZ_TARGET_MISSING", f"{p}.target.effect", f"Effect target '{tid}' not declared in effects[].")
                if prop not in EFFECT_PROPERTIES:
                    res.error("VIZ_PROPERTY_UNSUPPORTED", f"{p}.target.property", f"Unsupported effect property '{prop}'.")

            if isinstance(tid, str) and isinstance(prop, str):
                tkey = (tkind, tid, prop)
                if tkey in seen_targets:
                    res.error("VIZ_BINDING_CONFLICT", f"{p}.target", f"Conflicting binding on {tkind} '{tid}' property '{prop}'.")
                else:
                    seen_targets.add(tkey)

            pdef = prop_defs.get(prop) if isinstance(prop, str) else None
            if pdef:
                req_cap = pdef["requiredCapability"]
                if req_cap not in declared_caps:
                    res.error(
                        "VIZ_CAPABILITY_UNSUPPORTED",
                        f"{p}.target.property",
                        f"Property '{prop}' requires capability '{req_cap}' in requiredCapabilities.",
                    )
                if b.get("mode") != pdef["mode"]:
                    res.error(
                        "VIZ_PROPERTY_UNSUPPORTED",
                        f"{p}.mode",
                        f"Property '{prop}' requires mode '{pdef['mode']}', got '{b.get('mode')}'.",
                    )
                if isinstance(orr, list) and len(orr) == 2 and all(_is_finite_number(v) for v in orr):
                    for ov in orr:
                        fv = float(ov)
                        if fv < pdef["min"] or fv > pdef["max"]:
                            res.error(
                                "VIZ_PROPERTY_UNSUPPORTED",
                                f"{p}.outputRange",
                                f"Value {fv} outside [{pdef['min']}, {pdef['max']}] for property '{prop}'.",
                            )
    elif "bindings" in manifest:
        res.error("VIZ_SCHEMA_INVALID", "bindings", "bindings must be an array.")


def validate_viz_package(package_path: Path, contracts_dir: Path | None = None) -> ValidationResult:
    res = ValidationResult()
    caps_registry = load_capabilities(contracts_dir)
    limits = caps_registry["limits"]

    package_path = Path(package_path)
    if not package_path.exists():
        res.error("VIZ_ASSET_MISSING", str(package_path), "Package file does not exist.")
        return res

    disk_size = package_path.stat().st_size
    if disk_size > limits["packageMaxBytes"]:
        res.error("VIZ_PACKAGE_LIMIT", "", f"Package size {disk_size} exceeds limit {limits['packageMaxBytes']}.")
        return res

    try:
        zf = zipfile.ZipFile(package_path, mode="r")
    except zipfile.BadZipFile as exc:
        res.error("VIZ_SCHEMA_INVALID", "", f"Invalid ZIP container: {exc}")
        return res

    with zf:
        infos = zf.infolist()
        if len(infos) > limits["maxEntries"] + 1:
            res.error("VIZ_PACKAGE_LIMIT", "", f"Archive entry count {len(infos)} exceeds limit.")
            return res

        seen_lower: set[str] = set()
        total_uncompressed = 0
        payloads: dict[str, bytes] = {}

        for info in infos:
            name = info.filename
            if not is_safe_archive_path(name, limits["maxPathLength"]):
                res.error("VIZ_ZIP_PATH_INVALID", name, f"Unsafe or invalid archive path '{name}'.")
                continue
            if name.lower() in seen_lower:
                res.error("VIZ_DUPLICATE_ID", name, f"Duplicate archive entry (case-insensitive): '{name}'.")
                continue
            seen_lower.add(name.lower())

            # Reject symlinks / special Unix file modes
            mode = (info.external_attr >> 16) & 0o170000
            if mode and mode != stat.S_IFREG:
                res.error("VIZ_ZIP_PATH_INVALID", name, f"Non-regular file/symlink rejected: '{name}'.")
                continue

            # Reject encrypted entries or unsupported compression methods
            if info.flag_bits & 0x1:
                res.error("VIZ_SCHEMA_INVALID", name, "Encrypted ZIP entries are forbidden.")
                continue
            if info.compress_type not in (zipfile.ZIP_STORED, zipfile.ZIP_DEFLATED):
                res.error("VIZ_SCHEMA_INVALID", name, f"Unsupported ZIP compression method {info.compress_type}.")
                continue

            # Stream with real byte counting (never trust header alone)
            max_entry = limits["manifestMaxBytes"] if name == "manifest.json" else limits["sceneGlbMaxBytes"]
            chunks: list[bytes] = []
            read_total = 0
            with zf.open(info, mode="r") as stream:
                while True:
                    buf = stream.read(65536)
                    if not buf:
                        break
                    read_total += len(buf)
                    total_uncompressed += len(buf)
                    if read_total > max_entry or total_uncompressed > limits["uncompressedMaxBytes"]:
                        res.error("VIZ_PACKAGE_LIMIT", name, "Archive uncompressed byte limit exceeded.")
                        return res
                    chunks.append(buf)
            payloads[name] = b"".join(chunks)

        if "manifest.json" not in payloads:
            res.error("VIZ_ASSET_MISSING", "manifest.json", "Missing required manifest.json.")
            return res
        if "scene.glb" not in payloads:
            res.error("VIZ_ASSET_MISSING", "scene.glb", "Missing required scene.glb.")

        try:
            manifest = json.loads(payloads["manifest.json"].decode("utf-8"))
        except (UnicodeDecodeError, json.JSONDecodeError) as exc:
            res.error("VIZ_SCHEMA_INVALID", "manifest.json", f"Invalid JSON: {exc}")
            return res

        res.manifest = manifest
        validate_manifest_dict(manifest, caps_registry, res)

        # Cross-check declared assets vs actual ZIP entries
        if isinstance(manifest, dict) and isinstance(manifest.get("assets"), list):
            declared_paths: set[str] = set()
            for i, asset in enumerate(manifest["assets"]):
                if not isinstance(asset, dict):
                    continue
                ap = asset.get("path")
                if not isinstance(ap, str):
                    continue
                declared_paths.add(ap)
                if ap not in payloads:
                    res.error("VIZ_ASSET_MISSING", f"assets[{i}].path", f"Declared asset '{ap}' missing from archive.")
                    continue
                data = payloads[ap]
                if len(data) != asset.get("bytes"):
                    res.error(
                        "VIZ_ASSET_HASH_MISMATCH",
                        f"assets[{i}].bytes",
                        f"Asset '{ap}' size mismatch: manifest={asset.get('bytes')}, actual={len(data)}.",
                    )
                digest = hashlib.sha256(data).hexdigest()
                if digest != asset.get("sha256"):
                    res.error(
                        "VIZ_ASSET_HASH_MISMATCH",
                        f"assets[{i}].sha256",
                        f"Asset '{ap}' SHA-256 mismatch.",
                    )
            for name in payloads:
                if name != "manifest.json" and name not in declared_paths:
                    res.error("VIZ_SCHEMA_INVALID", name, f"Undeclared file '{name}' present in archive.")

        # Validate GLB and cross-check UUID targets & budgets
        if "scene.glb" in payloads:
            allowed_exts = set(caps_registry.get("allowedGltfExtensionsRequired", []))
            try:
                glb_info = inspect_glb(payloads["scene.glb"], allowed_extensions_required=allowed_exts)
            except GlbError as exc:
                res.error(exc.code, exc.path, exc.message)
                return res

            for dup_id in glb_info.duplicate_node_ids:
                res.error("VIZ_DUPLICATE_ID", "scene.glb", f"Duplicate viz_id UUID '{dup_id}' in GLB nodes.")

            if glb_info.node_count > limits["maxNodes"]:
                res.error("VIZ_BUDGET_EXCEEDED", "scene.glb", f"Node count {glb_info.node_count} exceeds {limits['maxNodes']}.")
            if glb_info.triangle_count > limits["maxTriangles"]:
                res.error("VIZ_BUDGET_EXCEEDED", "scene.glb", f"Triangle count {glb_info.triangle_count} exceeds {limits['maxTriangles']}.")
            if glb_info.texture_count > limits["maxTextures"]:
                res.error("VIZ_BUDGET_EXCEEDED", "scene.glb", f"Texture count {glb_info.texture_count} exceeds {limits['maxTextures']}.")

            node_id_set = set(glb_info.node_ids)
            if isinstance(manifest, dict):
                cam = (manifest.get("render") or {}).get("camera")
                if isinstance(cam, str) and cam not in glb_info.camera_node_ids:
                    res.error("VIZ_TARGET_MISSING", "render.camera", f"Camera UUID '{cam}' not found as camera node in scene.glb.")

                for i, clip in enumerate((manifest.get("timeline") or {}).get("clips") or []):
                    if isinstance(clip, dict):
                        aidx = clip.get("animationIndex")
                        if _is_int(aidx) and aidx >= glb_info.animation_count:
                            res.error(
                                "VIZ_TARGET_MISSING",
                                f"timeline.clips[{i}].animationIndex",
                                f"animationIndex {aidx} out of range (GLB has {glb_info.animation_count} animations).",
                            )

                for i, eff in enumerate(manifest.get("effects") or []):
                    if isinstance(eff, dict):
                        anchor = eff.get("anchor")
                        if isinstance(anchor, str) and anchor not in node_id_set:
                            res.error(
                                "VIZ_TARGET_MISSING",
                                f"effects[{i}].anchor",
                                f"Effect anchor UUID '{anchor}' not found in scene.glb.",
                            )

                for i, b in enumerate(manifest.get("bindings") or []):
                    if not isinstance(b, dict):
                        continue
                    target = b.get("target") or {}
                    if "node" in target:
                        nid = target["node"]
                        prop = target.get("property")
                        if isinstance(nid, str) and nid not in node_id_set:
                            res.error(
                                "VIZ_TARGET_MISSING",
                                f"bindings[{i}].target.node",
                                f"Binding target node UUID '{nid}' not found in scene.glb.",
                            )
                        elif prop == "material.emissionMultiplier" and nid not in glb_info.emissive_node_ids:
                            res.warn(
                                "VIZ_EMISSIVE_ZERO",
                                f"bindings[{i}].target.node",
                                f"Node '{nid}' has no positive emissiveFactor material; multiplier will have no visible effect.",
                            )
                        elif prop == "light.intensityMultiplier" and nid not in glb_info.light_node_ids:
                            res.warn(
                                "VIZ_LIGHT_MISSING",
                                f"bindings[{i}].target.node",
                                f"Node '{nid}' has no KHR_lights_punctual extension.",
                            )

    return res


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Validate a VPF v1.0 .viz package.")
    parser.add_argument("package", type=Path, help="Path to the .viz package")
    parser.add_argument("--json", action="store_true", help="Emit structured JSON report to stdout")
    parser.add_argument("--contracts", type=Path, default=None, help="Override contracts/v1 directory")
    args = parser.parse_args(argv)

    result = validate_viz_package(args.package, contracts_dir=args.contracts)
    if args.json:
        print(json.dumps(result.to_dict(), indent=2, ensure_ascii=False))
    else:
        status = "VALID" if result.valid else "INVALID"
        print(f"{args.package}: {status} ({len(result.errors)} errors, {len(result.warnings)} warnings)")
        for e in result.errors:
            print(f"  ERROR [{e.code}] {e.path}: {e.message}", file=sys.stderr)
        for w in result.warnings:
            print(f"  WARN  [{w.code}] {w.path}: {w.message}", file=sys.stderr)

    if result.valid:
        return 0
    if any(e.code == "VIZ_CAPABILITY_UNSUPPORTED" for e in result.errors):
        return 4
    return 3


if __name__ == "__main__":
    raise SystemExit(main())
