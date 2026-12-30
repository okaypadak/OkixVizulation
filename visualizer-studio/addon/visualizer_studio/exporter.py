"""Blender scene -> VPF v1.0 .viz exporter (non-destructive)."""

from __future__ import annotations

import tempfile
from pathlib import Path
from typing import Any

from compiler.bake import check_export_compatibility
from compiler.glb_export import GlbError, build_default_clips
from compiler.identifiers import is_valid_uuid, new_viz_id
from compiler.manifest import build_manifest
from compiler.package import write_viz_package
from compiler.validation import ValidationResult, validate_viz_package


def export_scene_to_viz(scene, output_path: Path, *, strict: bool = True) -> ValidationResult:
    """Export the active scene; assign missing persistent IDs and restore temporary export state."""
    import bpy  # type: ignore[import-not-found]

    settings = scene.viz_settings
    res = ValidationResult()

    if scene != bpy.context.scene:
        res.error("VIZ_SCHEMA_INVALID", "scene", "Only the active Blender scene can be exported.")
        return res

    # UUIDs must survive subsequent exports. Blender's registered RNA property is not
    # automatically exported as a glTF custom property, so extras are staged below.
    seen_ids: set[str] = set()
    export_objects = []
    bindings: list[dict[str, Any]] = []
    effects: list[dict[str, Any]] = []
    caps: set[str] = {"gltf.core@1"}

    if settings.bloom_enabled:
        caps.add("post.bloom@1")

    camera_uuid = ""
    for obj in scene.objects:
        if (obj.name.startswith("VIZ_HELPERS") or
                any(c.name == "VIZ_HELPERS" for c in obj.users_collection) or
                not getattr(obj, "viz_export", True)):
            continue
        export_objects.append(obj)
        compat_issues = check_export_compatibility(obj)
        for issue in compat_issues:
            if strict:
                res.error("VIZ_UNSUPPORTED_BLENDER_FEATURE", obj.name, issue)
            else:
                res.warn("VIZ_UNSUPPORTED_BLENDER_FEATURE", obj.name, issue)
        obj_uuid = obj.viz_id
        if not obj_uuid:
            obj_uuid = new_viz_id()
            obj.viz_id = obj_uuid
        if not is_valid_uuid(obj_uuid):
            res.error("VIZ_SCHEMA_INVALID", obj.name, "viz_id must be a UUID.")
            continue
        if obj_uuid in seen_ids:
            res.error("VIZ_DUPLICATE_ID", obj.name, f"Duplicate viz_id: {obj_uuid}")
            continue
        seen_ids.add(obj_uuid)
        if obj == scene.camera:
            camera_uuid = obj_uuid
        if obj.type == "LIGHT":
            caps.add("gltf.lights@1")

        for b in obj.viz_bindings:
            caps.add("binding.scalar@1")
            if b.property_name == "material.emissionMultiplier":
                caps.add("material.emission@1")
            target = (
                {"node": obj_uuid, "property": b.property_name}
                if b.target_kind == "node"
                else {"effect": b.effect_id, "property": b.property_name}
            )
            bindings.append(
                {
                    "id": b.binding_id,
                    "target": target,
                    "input": b.input_signal,
                    "mode": b.mode,
                    "inputRange": [float(b.input_min), float(b.input_max)],
                    "outputRange": [float(b.output_min), float(b.output_max)],
                    "curve": b.curve,
                    "attackMs": float(b.attack_ms),
                    "releaseMs": float(b.release_ms),
                }
            )
        for eff in obj.viz_effects:
            caps.add(eff.effect_type)
            effects.append(
                {
                    "id": eff.effect_id,
                    "type": eff.effect_type,
                    "anchor": obj_uuid,
                    "params": {
                        "radius": float(eff.radius),
                        "capacity": int(eff.capacity),
                        "spawnRate": float(eff.spawn_rate),
                        "lifetimeSeconds": float(eff.lifetime_seconds),
                        "speed": float(eff.speed),
                        "size": float(eff.size),
                        "colorLinear": [float(c) for c in eff.color_linear],
                    },
                }
            )

    if not camera_uuid:
        res.error("VIZ_TARGET_MISSING", "render.camera", "Active scene camera is missing or excluded from export.")
        return res
    if not res.valid:
        return res

    with tempfile.TemporaryDirectory() as tmpdir:
        glb_path = Path(tmpdir) / "scene.glb"
        view_objects = bpy.context.view_layer.objects
        original_active = view_objects.active
        selected = list(bpy.context.selected_objects)
        original_extras = [(obj, "viz_id" in obj, obj.get("viz_id")) for obj in export_objects]
        try:
            for obj in view_objects:
                obj.select_set(False)
            for obj in export_objects:
                obj["viz_id"] = obj.viz_id
                obj.select_set(True)
            bpy.ops.export_scene.gltf(
                filepath=str(glb_path),
                export_format="GLB",
                export_extras=True,
                export_cameras=True,
                export_lights=True,
                export_animations=True,
                use_selection=True,
                use_active_scene=True,
            )
        finally:
            for obj, had_value, old_value in original_extras:
                if had_value:
                    obj["viz_id"] = old_value
                elif "viz_id" in obj:
                    del obj["viz_id"]
            for obj in view_objects:
                obj.select_set(False)
            for obj in selected:
                obj.select_set(True)
            view_objects.active = original_active
        files = {"scene.glb": glb_path.read_bytes()}

    try:
        clips = build_default_clips(files["scene.glb"], float(settings.duration_seconds))
    except GlbError as exc:
        res.error(exc.code, exc.path, exc.message)
        return res

    manifest = build_manifest(
        pkg_id=settings.project_id,
        revision=settings.revision,
        title=settings.title,
        description=settings.description,
        camera_uuid=camera_uuid,
        files=files,
        required_capabilities=sorted(caps),
        background_linear=[float(c) for c in settings.background_linear],
        exposure_ev=float(settings.exposure_ev),
        tone_mapping=settings.tone_mapping,
        bloom_enabled=bool(settings.bloom_enabled),
        bloom_intensity=float(settings.bloom_intensity),
        duration_seconds=float(settings.duration_seconds),
        loop=bool(settings.loop),
        clips=clips,
        sensitivity=float(settings.sensitivity),
        seed=int(settings.seed),
        bindings=bindings,
        effects=effects,
    )
    # Validate a temporary candidate before replacing a previously successful export.
    output_path.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=output_path.parent) as tmpdir:
        candidate = Path(tmpdir) / "candidate.viz"
        write_viz_package(candidate, manifest, files)
        result = validate_viz_package(candidate)
        if result.valid and (not strict or not result.warnings):
            candidate.replace(output_path)
        return result
