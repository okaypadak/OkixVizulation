"""GLB 2.0 binary inspector and minimal deterministic GLB fixture builder."""

from __future__ import annotations

import json
import struct
from dataclasses import dataclass, field
from typing import Any

GLB_MAGIC = 0x46546C67  # "glTF"
GLB_VERSION_2 = 2
CHUNK_JSON = 0x4E4F534A  # "JSON"
CHUNK_BIN = 0x004E4942   # "BIN\0"


class GlbError(ValueError):
    def __init__(self, code: str, message: str, path: str = "scene.glb") -> None:
        super().__init__(message)
        self.code = code
        self.path = path
        self.message = message


@dataclass
class GlbInspection:
    node_ids: list[str] = field(default_factory=list)
    duplicate_node_ids: list[str] = field(default_factory=list)
    camera_node_ids: set[str] = field(default_factory=set)
    light_node_ids: set[str] = field(default_factory=set)
    emissive_node_ids: set[str] = field(default_factory=set)
    animation_count: int = 0
    node_count: int = 0
    triangle_count: int = 0
    texture_count: int = 0
    extensions_required: list[str] = field(default_factory=list)
    extensions_used: list[str] = field(default_factory=list)
    external_uris: list[str] = field(default_factory=list)


def _pad4(data: bytes, fill: bytes) -> bytes:
    rem = len(data) % 4
    if rem == 0:
        return data
    return data + fill * (4 - rem)


def build_glb(gltf_json: dict[str, Any], bin_chunk: bytes = b"") -> bytes:
    """Pack a glTF 2.0 JSON dict and optional binary buffer into a valid GLB 2.0 byte string."""
    json_bytes = _pad4(
        json.dumps(gltf_json, separators=(",", ":"), ensure_ascii=True).encode("utf-8"),
        b" ",
    )
    chunks = struct.pack("<II", len(json_bytes), CHUNK_JSON) + json_bytes
    if bin_chunk:
        padded_bin = _pad4(bin_chunk, b"\x00")
        chunks += struct.pack("<II", len(padded_bin), CHUNK_BIN) + padded_bin
    total_length = 12 + len(chunks)
    header = struct.pack("<III", GLB_MAGIC, GLB_VERSION_2, total_length)
    return header + chunks


def build_default_clips(data: bytes, duration_seconds: float) -> list[dict[str, Any]]:
    """Schedule exported glTF animations over the scene timeline.

    The v1 contract has no blending: reject simultaneous channels on the same
    node/property rather than exporting an ambiguous animation schedule.
    """
    inspect_glb(data)
    json_length, chunk_type = struct.unpack_from("<II", data, 12)
    if chunk_type != CHUNK_JSON:
        raise GlbError("VIZ_GLB_INVALID", "The first GLB chunk must contain JSON.")
    gltf = json.loads(data[20 : 20 + json_length].decode("utf-8").rstrip(" \x00"))
    seen_targets: set[tuple[int, str]] = set()
    clips = []
    for index, animation in enumerate(gltf.get("animations") or []):
        targets: set[tuple[int, str]] = set()
        for channel in animation.get("channels") or []:
            target = channel.get("target") or {}
            node, path = target.get("node"), target.get("path")
            if not isinstance(node, int) or path not in {"translation", "rotation", "scale", "weights"}:
                raise GlbError("VIZ_UNSUPPORTED_BLENDER_FEATURE", f"Unsupported animation target in clip {index}.")
            key = (node, path)
            if key in targets or key in seen_targets:
                raise GlbError("VIZ_BINDING_CONFLICT", f"Overlapping animation channel {node}:{path}.")
            targets.add(key)
        seen_targets.update(targets)
        clips.append({"id": f"clip-{index}", "animationIndex": index, "startSeconds": 0.0,
                      "endSeconds": duration_seconds, "speed": 1.0, "repeat": True})
    return clips


def _extract_triangle_count(gltf: dict[str, Any], mesh: dict[str, Any]) -> int:
    accessors = gltf.get("accessors") or []
    total = 0
    for prim in mesh.get("primitives") or []:
        if not isinstance(prim, dict):
            continue
        mode = prim.get("mode", 4)  # default TRIANGLES
        if mode != 4:
            continue
        if "indices" in prim:
            idx = prim["indices"]
            if isinstance(idx, int) and 0 <= idx < len(accessors):
                total += int(accessors[idx].get("count", 0)) // 3
        else:
            attrs = prim.get("attributes") or {}
            pos = attrs.get("POSITION")
            if isinstance(pos, int) and 0 <= pos < len(accessors):
                total += int(accessors[pos].get("count", 0)) // 3
    return total


def inspect_glb(data: bytes, allowed_extensions_required: set[str] | None = None) -> GlbInspection:
    """Validate GLB 2.0 structure, bounds, external URIs, extensions, and extract VPF metadata."""
    if len(data) < 20:
        raise GlbError("VIZ_GLB_INVALID", "GLB file is truncated (smaller than header + chunk).")

    magic, version, total_length = struct.unpack_from("<III", data, 0)
    if magic != GLB_MAGIC:
        raise GlbError("VIZ_GLB_INVALID", "Invalid GLB magic header.")
    if version != GLB_VERSION_2:
        raise GlbError("VIZ_GLB_INVALID", f"Unsupported GLB version: {version} (expected 2).")
    if total_length != len(data):
        raise GlbError(
            "VIZ_GLB_INVALID",
            f"GLB length mismatch: header declares {total_length} bytes, actual {len(data)} bytes.",
        )

    offset = 12
    json_chunk: bytes | None = None
    bin_len = 0
    while offset < len(data):
        if offset + 8 > len(data):
            raise GlbError("VIZ_GLB_INVALID", "Truncated GLB chunk header.")
        chunk_len, chunk_type = struct.unpack_from("<II", data, offset)
        offset += 8
        if offset + chunk_len > len(data):
            raise GlbError("VIZ_GLB_INVALID", "GLB chunk exceeds total file length.")
        payload = data[offset : offset + chunk_len]
        offset += chunk_len
        if chunk_type == CHUNK_JSON:
            if json_chunk is not None:
                raise GlbError("VIZ_GLB_INVALID", "Multiple JSON chunks in GLB.")
            json_chunk = payload
        elif chunk_type == CHUNK_BIN:
            bin_len += chunk_len

    if json_chunk is None:
        raise GlbError("VIZ_GLB_INVALID", "GLB missing JSON chunk.")

    try:
        gltf = json.loads(json_chunk.decode("utf-8").rstrip(" \x00"))
    except (UnicodeDecodeError, json.JSONDecodeError) as exc:
        raise GlbError("VIZ_GLB_INVALID", f"Invalid GLB JSON chunk: {exc}") from exc

    if not isinstance(gltf, dict):
        raise GlbError("VIZ_GLB_INVALID", "GLB JSON root must be an object.")

    inspection = GlbInspection()
    ext_req = gltf.get("extensionsRequired") or []
    ext_used = gltf.get("extensionsUsed") or []
    if isinstance(ext_req, list):
        inspection.extensions_required = [str(e) for e in ext_req]
    if isinstance(ext_used, list):
        inspection.extensions_used = [str(e) for e in ext_used]

    if allowed_extensions_required is not None:
        for ext in inspection.extensions_required:
            if ext not in allowed_extensions_required:
                raise GlbError(
                    "VIZ_CAPABILITY_UNSUPPORTED",
                    f"Unsupported glTF extensionsRequired entry: '{ext}'.",
                    path="scene.glb#extensionsRequired",
                )

    # Check external URIs on buffers and images
    for collection_name in ("buffers", "images"):
        for i, item in enumerate(gltf.get(collection_name) or []):
            if not isinstance(item, dict):
                continue
            uri = item.get("uri")
            if isinstance(uri, str) and not uri.startswith("data:"):
                inspection.external_uris.append(f"{collection_name}[{i}].uri={uri}")

    if inspection.external_uris:
        raise GlbError(
            "VIZ_GLB_INVALID",
            f"External URIs are forbidden in self-contained GLB: {inspection.external_uris[0]}",
        )

    # Validate bufferView bounds against binary chunk
    buffers = gltf.get("buffers") or []
    buffer_views = gltf.get("bufferViews") or []
    for bv_idx, bv in enumerate(buffer_views):
        if not isinstance(bv, dict):
            continue
        buf_idx = bv.get("buffer", 0)
        if not isinstance(buf_idx, int) or buf_idx < 0 or buf_idx >= len(buffers):
            raise GlbError("VIZ_GLB_INVALID", f"bufferViews[{bv_idx}] references missing buffer {buf_idx}.")
        byte_offset = int(bv.get("byteOffset", 0))
        byte_length = int(bv.get("byteLength", 0))
        if byte_offset < 0 or byte_length < 0:
            raise GlbError("VIZ_GLB_INVALID", f"bufferViews[{bv_idx}] has negative bounds.")
        buf_declared = int(buffers[buf_idx].get("byteLength", 0))
        if byte_offset + byte_length > buf_declared:
            raise GlbError("VIZ_GLB_INVALID", f"bufferViews[{bv_idx}] exceeds buffer byteLength.")
        if buf_idx == 0 and "uri" not in buffers[0] and byte_offset + byte_length > bin_len:
            raise GlbError("VIZ_GLB_INVALID", f"bufferViews[{bv_idx}] exceeds GLB BIN chunk length.")

    # Validate scenes contain sceneIndex 0
    scenes = gltf.get("scenes") or []
    if not isinstance(scenes, list) or len(scenes) == 0:
        raise GlbError("VIZ_GLB_INVALID", "GLB must contain at least one scene (sceneIndex 0).")

    # Validate accessor bounds fit within referenced bufferView
    comp_sizes = {5120: 1, 5121: 1, 5122: 2, 5123: 2, 5125: 4, 5126: 4}
    type_counts = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4, "MAT2": 4, "MAT3": 9, "MAT4": 16}
    for acc_idx, acc in enumerate(gltf.get("accessors") or []):
        if not isinstance(acc, dict) or "bufferView" not in acc:
            continue
        bv_idx = acc.get("bufferView")
        if not isinstance(bv_idx, int) or bv_idx < 0 or bv_idx >= len(buffer_views):
            raise GlbError("VIZ_GLB_INVALID", f"accessors[{acc_idx}] references invalid bufferView {bv_idx}.")
        bv = buffer_views[bv_idx]
        comp_sz = comp_sizes.get(acc.get("componentType"))
        elem_cnt = type_counts.get(acc.get("type"))
        count = acc.get("count", 0)
        acc_off = int(acc.get("byteOffset", 0))
        if comp_sz is None or elem_cnt is None or not isinstance(count, int) or count < 0 or acc_off < 0:
            raise GlbError("VIZ_GLB_INVALID", f"accessors[{acc_idx}] has invalid type/count/byteOffset.")
        stride = int(bv.get("byteStride") or (comp_sz * elem_cnt))
        elem_size = comp_sz * elem_cnt
        needed = 0 if count == 0 else acc_off + (count - 1) * stride + elem_size
        if needed > int(bv.get("byteLength", 0)):
            raise GlbError("VIZ_GLB_INVALID", f"accessors[{acc_idx}] exceeds bufferViews[{bv_idx}] bounds.")

    nodes = gltf.get("nodes") or []
    meshes = gltf.get("meshes") or []
    materials = gltf.get("materials") or []
    animations = gltf.get("animations") or []
    textures = gltf.get("textures") or []

    inspection.node_count = len(nodes)
    inspection.animation_count = len(animations)
    inspection.texture_count = len(textures)

    seen_ids: set[str] = set()
    for node in nodes:
        if not isinstance(node, dict):
            continue
        extras = node.get("extras") or {}
        viz_id = extras.get("viz_id") if isinstance(extras, dict) else None
        if isinstance(viz_id, str):
            if viz_id in seen_ids:
                inspection.duplicate_node_ids.append(viz_id)
            else:
                seen_ids.add(viz_id)
                inspection.node_ids.append(viz_id)
            if "camera" in node:
                inspection.camera_node_ids.add(viz_id)
            node_exts = node.get("extensions") or {}
            if isinstance(node_exts, dict) and "KHR_lights_punctual" in node_exts:
                inspection.light_node_ids.add(viz_id)
            mesh_idx = node.get("mesh")
            if isinstance(mesh_idx, int) and 0 <= mesh_idx < len(meshes):
                mesh = meshes[mesh_idx]
                inspection.triangle_count += _extract_triangle_count(gltf, mesh)
                for prim in mesh.get("primitives") or []:
                    mat_idx = prim.get("material") if isinstance(prim, dict) else None
                    if isinstance(mat_idx, int) and 0 <= mat_idx < len(materials):
                        em = materials[mat_idx].get("emissiveFactor")
                        if isinstance(em, list) and any(float(c) > 0.0 for c in em[:3]):
                            inspection.emissive_node_ids.add(viz_id)
        else:
            mesh_idx = node.get("mesh")
            if isinstance(mesh_idx, int) and 0 <= mesh_idx < len(meshes):
                inspection.triangle_count += _extract_triangle_count(gltf, meshes[mesh_idx])

    return inspection
