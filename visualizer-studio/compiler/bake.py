"""Bake policy helpers for converting procedural Blender scenes to VPF-compatible assets."""

from __future__ import annotations


SUPPORTED_BLENDER_LIGHTS = {"SUN", "POINT", "SPOT"}


def check_export_compatibility(obj) -> list[str]:
    """Return list of unsupported Blender feature warnings/errors for an object."""
    issues: list[str] = []
    if obj.type == "LIGHT" and getattr(obj.data, "type", None) not in SUPPORTED_BLENDER_LIGHTS:
        issues.append(f"VIZ_UNSUPPORTED_BLENDER_FEATURE: Light type '{obj.data.type}' is not in KHR_lights_punctual.")
    for mod in getattr(obj, "modifiers", []):
        if mod.type == "NODES":
            issues.append("VIZ_UNSUPPORTED_BLENDER_FEATURE: Dynamic Geometry Nodes must be realised or replaced by a runtime effect preset.")
    return issues
