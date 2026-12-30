"""Blender scene scanner & dependency closure collector (safe to import outside Blender)."""

from __future__ import annotations

from dataclasses import dataclass, field


@dataclass
class ScannedObject:
    name: str
    viz_id: str
    obj_type: str
    export_enabled: bool = True
    has_emissive: bool = False
    is_light: bool = False
    is_camera: bool = False
    unsupported_features: list[str] = field(default_factory=list)


def scan_blender_scene(scene) -> list[ScannedObject]:
    """Collect exportable objects and flag unsupported Blender modifiers/nodes."""
    results: list[ScannedObject] = []
    for obj in scene.objects:
        if obj.name.startswith("VIZ_HELPERS") or not getattr(obj, "viz_export", True):
            continue
        unsupported: list[str] = []
        for mod in getattr(obj, "modifiers", []):
            if mod.type in ("FLUID", "SMOKE", "PARTICLE_SYSTEM", "SOFT_BODY", "CLOTH"):
                unsupported.append(f"modifier:{mod.type}")
        results.append(
            ScannedObject(
                name=obj.name,
                viz_id=getattr(obj, "viz_id", ""),
                obj_type=obj.type,
                export_enabled=bool(getattr(obj, "viz_export", True)),
                is_light=(obj.type == "LIGHT"),
                is_camera=(obj.type == "CAMERA"),
                unsupported_features=unsupported,
            )
        )
    return results
