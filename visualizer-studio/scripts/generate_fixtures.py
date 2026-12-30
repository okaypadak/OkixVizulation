"""Generate canonical VPF v1.0 positive and negative .viz test fixtures (no Blender required)."""

from __future__ import annotations

import json
import struct
import sys
import zipfile
from pathlib import Path

STUDIO_ROOT = Path(__file__).resolve().parent.parent
if str(STUDIO_ROOT) not in sys.path:
    sys.path.insert(0, str(STUDIO_ROOT))

from compiler.glb_export import build_glb
from compiler.manifest import build_manifest
from compiler.package import DETERMINISTIC_ZIP_DATE, write_viz_package

CAM_UUID = "704eaa5a-e94c-4f7f-9ed1-41fa38030ef3"
CORE_UUID = "e5b72040-146a-49a8-9146-0114457ac296"
RING_UUID = "8d3a1f9e-52bc-4a7d-9f02-23c8c00d1111"
LIGHT_UUID = "a1b2c3d4-e5f6-4789-8abc-def012345678"


def _triangle_bin() -> bytes:
    # 3 vertices (vec3 f32) + 3 indices (u16 padded to 4 bytes)
    verts = struct.pack(
        "<9f",
        0.0, 1.0, 0.0,
        -1.0, -1.0, 0.0,
        1.0, -1.0, 0.0,
    )
    indices = struct.pack("<3H2x", 0, 1, 2)
    return verts + indices


def _make_scene_glb(*, emissive: bool = False, light: bool = False, animation: bool = False) -> bytes:
    bin_data = _triangle_bin()
    materials = [
        {
            "name": "CoreMaterial",
            "pbrMetallicRoughness": {
                "baseColorFactor": [0.1, 0.6, 1.0, 1.0],
                "metallicFactor": 0.4,
                "roughnessFactor": 0.35,
            },
            "emissiveFactor": [0.1, 0.8, 1.0] if emissive else [0.0, 0.0, 0.0],
        }
    ]
    nodes = [
        {
            "name": "MainCamera",
            "camera": 0,
            "translation": [0.0, 0.0, 5.0],
            "extras": {"viz_id": CAM_UUID},
        },
        {
            "name": "CoreMesh",
            "mesh": 0,
            "translation": [0.0, 0.0, 0.0],
            "scale": [1.0, 1.0, 1.0],
            "extras": {"viz_id": CORE_UUID},
        },
        {
            "name": "OuterRing",
            "mesh": 0,
            "translation": [0.0, 0.0, -1.0],
            "scale": [1.5, 1.5, 1.5],
            "extras": {"viz_id": RING_UUID},
        },
    ]
    gltf: dict = {
        "asset": {"version": "2.0", "generator": "visualizer-studio fixture generator"},
        "scene": 0,
        "scenes": [{"nodes": [0, 1, 2]}],
        "cameras": [
            {
                "type": "perspective",
                "perspective": {
                    "aspectRatio": 16 / 9,
                    "yfov": 0.78539816339,
                    "znear": 0.1,
                    "zfar": 100.0,
                },
            }
        ],
        "nodes": nodes,
        "meshes": [
            {
                "name": "TriMesh",
                "primitives": [{"attributes": {"POSITION": 0}, "indices": 1, "material": 0}],
            }
        ],
        "materials": materials,
        "buffers": [{"byteLength": len(bin_data)}],
        "bufferViews": [
            {"buffer": 0, "byteOffset": 0, "byteLength": 36, "target": 34962},
            {"buffer": 0, "byteOffset": 36, "byteLength": 6, "target": 34963},
        ],
        "accessors": [
            {
                "bufferView": 0,
                "componentType": 5126,
                "count": 3,
                "type": "VEC3",
                "min": [-1.0, -1.0, 0.0],
                "max": [1.0, 1.0, 0.0],
            },
            {
                "bufferView": 1,
                "componentType": 5123,
                "count": 3,
                "type": "SCALAR",
            },
        ],
    }

    if light:
        gltf["extensionsUsed"] = ["KHR_lights_punctual"]
        gltf["extensionsRequired"] = ["KHR_lights_punctual"]
        gltf["extensions"] = {
            "KHR_lights_punctual": {
                "lights": [
                    {
                        "name": "KeyLight",
                        "type": "point",
                        "color": [0.4, 0.8, 1.0],
                        "intensity": 10.0,
                    }
                ]
            }
        }
        nodes.append(
            {
                "name": "KeyLightNode",
                "translation": [2.0, 3.0, 4.0],
                "extensions": {"KHR_lights_punctual": {"light": 0}},
                "extras": {"viz_id": LIGHT_UUID},
            }
        )
        gltf["scenes"][0]["nodes"].append(3)

    if animation:
        # 2-keyframe time + vec3 translation encoded at end of bin_data
        anim_times = struct.pack("<2f", 0.0, 4.0)
        anim_vals = struct.pack("<6f", 0.0, 0.0, 0.0, 0.0, 0.5, 0.0)
        time_off = len(bin_data)
        bin_data += anim_times
        val_off = len(bin_data)
        bin_data += anim_vals
        gltf["buffers"][0]["byteLength"] = len(bin_data)
        gltf["bufferViews"].append({"buffer": 0, "byteOffset": time_off, "byteLength": len(anim_times)})
        gltf["bufferViews"].append({"buffer": 0, "byteOffset": val_off, "byteLength": len(anim_vals)})
        gltf["accessors"].append(
            {"bufferView": 2, "componentType": 5126, "count": 2, "type": "SCALAR", "min": [0.0], "max": [4.0]}
        )
        gltf["accessors"].append(
            {"bufferView": 3, "componentType": 5126, "count": 2, "type": "VEC3", "min": [0.0, 0.0, 0.0], "max": [0.0, 0.5, 0.0]}
        )
        gltf["animations"] = [
            {
                "name": "CoreFloat",
                "samplers": [{"input": 2, "output": 3, "interpolation": "LINEAR"}],
                "channels": [{"sampler": 0, "target": {"node": 1, "path": "translation"}}],
            }
        ]

    return build_glb(gltf, bin_data)


def generate_all(out_dir: Path) -> None:
    out_dir.mkdir(parents=True, exist_ok=True)

    # 1. minimal-static.viz
    glb = _make_scene_glb()
    manifest = build_manifest(
        pkg_id="minimal-static",
        title="Minimal Static",
        description="Static triangle and camera fixture",
        camera_uuid=CAM_UUID,
        files={"scene.glb": glb},
        required_capabilities=["gltf.core@1"],
        bloom_enabled=False,
        bloom_intensity=0.0,
    )
    write_viz_package(out_dir / "minimal-static.viz", manifest, {"scene.glb": glb})

    # 2. energy-ring.viz (full showcase: bass scale + kick emission + light + ring particles)
    glb_full = _make_scene_glb(emissive=True, light=True, animation=True)
    manifest_full = build_manifest(
        pkg_id="energy-ring",
        title="Energy Ring",
        description="Neon core and particle halo fixture",
        camera_uuid=CAM_UUID,
        files={"scene.glb": glb_full},
        required_capabilities=[
            "gltf.core@1",
            "gltf.lights@1",
            "binding.scalar@1",
            "material.emission@1",
            "post.bloom@1",
            "particle.ring@1",
        ],
        clips=[
            {
                "id": "core-float",
                "animationIndex": 0,
                "startSeconds": 0.0,
                "endSeconds": 16.0,
                "speed": 1.0,
                "repeat": True,
            }
        ],
        bindings=[
            {
                "id": "bass-pulse",
                "target": {"node": CORE_UUID, "property": "scale.uniform"},
                "input": "audio.bass",
                "mode": "multiply",
                "inputRange": [0.0, 1.0],
                "outputRange": [1.0, 1.35],
                "curve": "ease_out",
                "attackMs": 25,
                "releaseMs": 180,
            },
            {
                "id": "kick-flash",
                "target": {"node": CORE_UUID, "property": "material.emissionMultiplier"},
                "input": "audio.kick",
                "mode": "set",
                "inputRange": [0.0, 1.0],
                "outputRange": [1.0, 6.0],
                "curve": "linear",
                "attackMs": 5,
                "releaseMs": 140,
            },
            {
                "id": "key-pulse",
                "target": {"node": LIGHT_UUID, "property": "light.intensityMultiplier"},
                "input": "audio.rms",
                "mode": "set",
                "inputRange": [0.0, 1.0],
                "outputRange": [0.5, 4.0],
                "curve": "smoothstep",
                "attackMs": 20,
                "releaseMs": 160,
            },
            {
                "id": "spark-rate",
                "target": {"effect": "halo", "property": "spawnRate"},
                "input": "audio.high",
                "mode": "set",
                "inputRange": [0.0, 1.0],
                "outputRange": [100.0, 2200.0],
                "curve": "linear",
                "attackMs": 20,
                "releaseMs": 250,
            },
        ],
        effects=[
            {
                "id": "halo",
                "type": "particle.ring@1",
                "anchor": CORE_UUID,
                "params": {
                    "radius": 1.2,
                    "capacity": 20000,
                    "spawnRate": 100.0,
                    "lifetimeSeconds": 2.0,
                    "speed": 0.8,
                    "size": 0.025,
                    "colorLinear": [0.05, 0.5, 1.0],
                },
            }
        ],
    )
    write_viz_package(out_dir / "energy-ring.viz", manifest_full, {"scene.glb": glb_full})

    # 3. bass-ring.viz (second distinct design for multi-design verification)
    glb_bass = _make_scene_glb(emissive=True)
    manifest_bass = build_manifest(
        pkg_id="bass-ring",
        title="Bass Ring",
        description="Minimal bass reactive ring fixture",
        camera_uuid=CAM_UUID,
        files={"scene.glb": glb_bass},
        required_capabilities=[
            "gltf.core@1",
            "binding.scalar@1",
            "material.emission@1",
            "post.bloom@1",
        ],
        bindings=[
            {
                "id": "ring-scale",
                "target": {"node": RING_UUID, "property": "scale.uniform"},
                "input": "audio.bass",
                "mode": "multiply",
                "inputRange": [0.0, 1.0],
                "outputRange": [1.0, 1.5],
                "curve": "linear",
                "attackMs": 0,
                "releaseMs": 0,
            },
            {
                "id": "core-glow",
                "target": {"node": CORE_UUID, "property": "material.emissionMultiplier"},
                "input": "audio.onset",
                "mode": "set",
                "inputRange": [0.0, 1.0],
                "outputRange": [1.0, 5.0],
                "curve": "ease_in",
                "attackMs": 10,
                "releaseMs": 200,
            },
        ],
    )
    write_viz_package(out_dir / "bass-ring.viz", manifest_bass, {"scene.glb": glb_bass})

    # Negative fixtures
    neg_dir = out_dir / "invalid"
    neg_dir.mkdir(parents=True, exist_ok=True)

    # 4. invalid-hash-mismatch.viz
    bad_manifest = dict(manifest)
    bad_manifest["assets"] = [
        {"path": "scene.glb", "bytes": len(glb), "sha256": "0" * 64}
    ]
    write_viz_package(neg_dir / "hash-mismatch.viz", bad_manifest, {"scene.glb": glb})

    # 5. invalid-unsupported-capability.viz
    unsup = dict(manifest)
    unsup["requiredCapabilities"] = ["gltf.core@1", "particle.burst@1"]
    write_viz_package(neg_dir / "unsupported-capability.viz", unsup, {"scene.glb": glb})

    # 6. invalid-missing-target.viz
    miss = dict(manifest)
    miss["requiredCapabilities"] = ["gltf.core@1", "binding.scalar@1"]
    miss["bindings"] = [
        {
            "id": "bad-target",
            "target": {"node": "00000000-0000-4000-8000-000000000000", "property": "scale.uniform"},
            "input": "audio.bass",
            "mode": "multiply",
            "inputRange": [0.0, 1.0],
            "outputRange": [1.0, 1.2],
            "curve": "linear",
            "attackMs": 10,
            "releaseMs": 100,
        }
    ]
    write_viz_package(neg_dir / "missing-target.viz", miss, {"scene.glb": glb})

    # 7. invalid-zip-slip.viz
    zip_slip_path = neg_dir / "zip-slip.viz"
    with zipfile.ZipFile(zip_slip_path, mode="w", compression=zipfile.ZIP_DEFLATED) as zf:
        for name, data in (
            ("manifest.json", json.dumps(manifest).encode("utf-8")),
            ("scene.glb", glb),
            ("../evil.txt", b"nope"),
        ):
            info = zipfile.ZipInfo(name, date_time=DETERMINISTIC_ZIP_DATE)
            zf.writestr(info, data)

    # 8. invalid-glb.viz
    bad_glb = b"NOT_A_GLB_FILE_DATA_12345"
    bad_glb_manifest = build_manifest(
        pkg_id="invalid-glb",
        title="Invalid GLB",
        camera_uuid=CAM_UUID,
        files={"scene.glb": bad_glb},
        required_capabilities=["gltf.core@1"],
    )
    write_viz_package(neg_dir / "invalid-glb.viz", bad_glb_manifest, {"scene.glb": bad_glb})

    print(f"Generated VPF v1.0 fixtures under {out_dir}")


if __name__ == "__main__":
    generate_all(STUDIO_ROOT.parent / "contracts" / "v1" / "fixtures")
