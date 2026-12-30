"""Create a real, distinctively shaped Blender -> VPF render fixture.

Run in a separate background Blender process; it resets that process's scene.
    blender -b --factory-startup --python-exit-code 9 --python tests/blender_render_fixture.py -- output_dir
"""
import sys
from pathlib import Path

import bpy
from mathutils import Vector

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))
import addon.visualizer_studio as addon
from addon.visualizer_studio.exporter import export_scene_to_viz


def aim(obj, target):
    obj.rotation_euler = (Vector(target) - obj.location).to_track_quat("-Z", "Y").to_euler()


def main():
    out = Path(sys.argv[sys.argv.index("--") + 1]).resolve()
    out.mkdir(parents=True, exist_ok=True)
    addon.register()
    bpy.ops.object.select_all(action="SELECT")
    bpy.ops.object.delete(use_global=False)
    scene = bpy.context.scene
    scene.viz_settings.project_id = "blender-render-fixture"
    scene.viz_settings.title = "Blender Render Fixture"
    scene.viz_settings.bloom_enabled = False
    scene.viz_settings.background_linear = (0.01, 0.01, 0.01)

    bpy.ops.object.camera_add(location=(0, -7, 2.6))
    camera = bpy.context.object
    camera.name = "FixtureCamera"
    aim(camera, (0, 0, 0.5))
    camera.data.lens = 40
    scene.camera = camera

    mat = bpy.data.materials.new("FixtureGreen")
    mat.use_nodes = True
    principled = next(n for n in mat.node_tree.nodes if n.type == "BSDF_PRINCIPLED")
    principled.inputs["Base Color"].default_value = (0.05, 0.8, 0.1, 1)
    principled.inputs["Emission Color"].default_value = (0.05, 0.8, 0.1, 1)
    principled.inputs["Emission Strength"].default_value = 1.0

    bpy.ops.mesh.primitive_cube_add(size=1.7, location=(-1, 0, 0.5))
    cube = bpy.context.object
    cube.name = "ReactiveCube"
    cube.data.materials.append(mat)
    scene.render.fps = 24
    scene.frame_end = 97
    scene.viz_settings.duration_seconds = 4.0
    for frame, x in ((1, -1.0), (49, 0.0), (97, -1.0)):
        cube.location.x = x
        cube.keyframe_insert(data_path="location", frame=frame)
    scene.frame_set(1)
    binding = cube.viz_bindings.add()
    binding.binding_id = "cube-bass"
    binding.input_signal = "audio.bass"
    binding.property_name = "scale.uniform"
    binding.mode = "multiply"
    binding.output_min, binding.output_max = 1.0, 1.5
    binding.attack_ms = binding.release_ms = 0.0
    emission = cube.viz_bindings.add()
    emission.binding_id = "cube-emission"
    emission.input_signal = "audio.bass"
    emission.property_name = "material.emissionMultiplier"
    emission.mode = "set"
    emission.output_min, emission.output_max = 1.0, 8.0
    emission.attack_ms = emission.release_ms = 0.0

    bpy.ops.mesh.primitive_cone_add(vertices=4, radius1=1, depth=2, location=(1.3, 0, 0.5))
    bpy.context.object.name = "FixturePyramid"
    bpy.context.object.data.materials.append(mat)
    if "ring" in sys.argv:
        anchor = bpy.data.objects.new("ParticleAnchor", None)
        scene.collection.objects.link(anchor)
        effect = anchor.viz_effects.add()
        effect.effect_id = "fixture-ring"
        effect.radius, effect.capacity = 2.8, 10000
        effect.spawn_rate, effect.lifetime_seconds = 800, 2
        effect.speed, effect.size = 0.3, 0.08
        effect.color_linear = (0.5, 4.0, 8.0)
        drive = anchor.viz_bindings.add()
        drive.binding_id = "ring-high"
        drive.target_kind = "effect"
        drive.effect_id = "fixture-ring"
        drive.property_name = "spawnRate"
        drive.input_signal = "audio.high"
        drive.mode = "set"
        drive.output_min, drive.output_max = 800.0, 2200.0
    bpy.ops.wm.save_as_mainfile(filepath=str(out / "blender-render-fixture.blend"))
    result = export_scene_to_viz(scene, out / "blender-render-fixture.viz", strict=True)
    if not result.valid or result.warnings:
        raise RuntimeError(result.to_dict())
    # Export assigns UUIDs, so save them into the editable source as well.
    bpy.ops.wm.save_as_mainfile(filepath=str(out / "blender-render-fixture.blend"))
    print("PASS: wrote Blender source and validated VPF fixture to", out)


if __name__ == "__main__":
    main()
