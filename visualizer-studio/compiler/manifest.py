"""Manifest builder and SHA-256 asset accounting for VPF v1.0."""

from __future__ import annotations

import hashlib
from typing import Any


def sha256_hex(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def build_asset_entries(files: dict[str, bytes]) -> list[dict[str, Any]]:
    """Build sorted manifest asset descriptors for all non-manifest archive entries."""
    entries: list[dict[str, Any]] = []
    for path in sorted(files.keys()):
        if path == "manifest.json":
            continue
        blob = files[path]
        entries.append(
            {
                "path": path,
                "bytes": len(blob),
                "sha256": sha256_hex(blob),
            }
        )
    return entries


def build_manifest(
    *,
    pkg_id: str,
    title: str,
    camera_uuid: str,
    files: dict[str, bytes],
    required_capabilities: list[str],
    revision: str = "1.0.0",
    description: str = "",
    background_linear: list[float] | None = None,
    exposure_ev: float = 0.0,
    tone_mapping: str = "aces_fitted",
    bloom_enabled: bool = True,
    bloom_intensity: float = 0.25,
    preferred_aspect: list[int] | None = None,
    duration_seconds: float = 16.0,
    loop: bool = True,
    clips: list[dict[str, Any]] | None = None,
    sensitivity: float = 1.0,
    seed: int = 42,
    bindings: list[dict[str, Any]] | None = None,
    effects: list[dict[str, Any]] | None = None,
) -> dict[str, Any]:
    return {
        "formatVersion": "1.0.0",
        "id": pkg_id,
        "revision": revision,
        "title": title,
        "description": description,
        "scene": {"path": "scene.glb", "sceneIndex": 0},
        "assets": build_asset_entries(files),
        "requiredCapabilities": list(required_capabilities),
        "render": {
            "camera": camera_uuid,
            "backgroundLinear": background_linear if background_linear is not None else [0.002, 0.003, 0.009],
            "exposureEv": exposure_ev,
            "toneMapping": tone_mapping,
            "bloom": {"enabled": bloom_enabled, "intensity": bloom_intensity},
            "preferredAspect": preferred_aspect if preferred_aspect is not None else [16, 9],
        },
        "timeline": {
            "durationSeconds": duration_seconds,
            "loop": loop,
            "clips": clips if clips is not None else [],
        },
        "controls": {
            "sensitivity": sensitivity,
            "seed": seed,
        },
        "bindings": bindings if bindings is not None else [],
        "effects": effects if effects is not None else [],
    }
