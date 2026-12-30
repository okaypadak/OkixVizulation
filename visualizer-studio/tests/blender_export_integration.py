"""Run with Blender --background --factory-startup --python this_file.py.

Exercises the actual Blender glTF exporter and VPF validation, including stable
IDs, selection restoration and excluded objects. Does not alter a user's .blend.
"""
import json
import sys
import tempfile
import zipfile
from pathlib import Path

import bpy

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import addon.visualizer_studio as addon
from addon.visualizer_studio.exporter import export_scene_to_viz
from compiler.glb_export import inspect_glb


def main():
    addon.register()
    try:
        scene = bpy.context.scene
        scene.viz_settings.project_id = "blender-export-test"
        scene.viz_settings.bloom_enabled = False
        cube = bpy.data.objects["Cube"]
        camera = scene.camera
        excluded = bpy.data.objects["Light"]
        excluded.viz_export = False
        cube.select_set(True)
        bpy.context.view_layer.objects.active = cube
        with tempfile.TemporaryDirectory() as tmp:
            first = Path(tmp) / "first.viz"
            second = Path(tmp) / "second.viz"
            for dest in (first, second):
                result = export_scene_to_viz(scene, dest, strict=True)
                assert result.valid and not result.warnings, result.to_dict()
                assert dest.exists()
                assert cube.select_get() and bpy.context.view_layer.objects.active == cube
                assert "viz_id" not in cube and "viz_id" not in camera
            with zipfile.ZipFile(first) as archive:
                one = json.loads(archive.read("manifest.json"))
                glb = inspect_glb(archive.read("scene.glb"))
            with zipfile.ZipFile(second) as archive:
                two = json.loads(archive.read("manifest.json"))
                glb2 = inspect_glb(archive.read("scene.glb"))
            assert one["render"]["camera"] == camera.viz_id == two["render"]["camera"]
            assert cube.viz_id in glb.node_ids and cube.viz_id in glb2.node_ids
            assert not glb.light_node_ids and glb.node_count == 2
            original_package = first.read_bytes()
            cube.viz_id = camera.viz_id
            invalid = export_scene_to_viz(scene, first, strict=True)
            assert not invalid.valid and any(e.code == "VIZ_DUPLICATE_ID" for e in invalid.errors)
            assert first.read_bytes() == original_package, "invalid export replaced the earlier package"
            print("PASS: Blender export IDs, camera, filtering, validation and selection")
    finally:
        addon.unregister()


if __name__ == "__main__":
    main()
