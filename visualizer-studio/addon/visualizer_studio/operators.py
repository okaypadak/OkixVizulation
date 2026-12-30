"""Blender operators for UUID assignment, binding/effect authoring, and .viz export."""

from __future__ import annotations

from pathlib import Path

from compiler.identifiers import new_viz_id
from .exporter import export_scene_to_viz

try:
    import bpy  # type: ignore[import-not-found]
    from bpy.types import Operator  # type: ignore[import-not-found]
    _HAS_BPY = True
except ImportError:
    _HAS_BPY = False
    Operator = object  # type: ignore[misc,assignment]


if _HAS_BPY:
    class VIZ_OT_AssignUuid(Operator):
        bl_idname = "viz.assign_uuid"
        bl_label = "Assign Viz UUID"

        def execute(self, context):
            obj = context.active_object
            if obj is not None:
                obj.viz_id = new_viz_id()
            return {"FINISHED"}

    class VIZ_OT_AddBinding(Operator):
        bl_idname = "viz.add_binding"
        bl_label = "Add Audio Binding"

        def execute(self, context):
            obj = context.active_object
            if obj is not None:
                if not obj.viz_id:
                    obj.viz_id = new_viz_id()
                item = obj.viz_bindings.add()
                item.binding_id = f"bind-{len(obj.viz_bindings)}"
            return {"FINISHED"}

    class VIZ_OT_AddRingEffect(Operator):
        bl_idname = "viz.add_ring_effect"
        bl_label = "Add Particle Ring Effect"

        def execute(self, context):
            obj = context.active_object
            if obj is not None:
                if not obj.viz_id:
                    obj.viz_id = new_viz_id()
                item = obj.viz_effects.add()
                item.effect_id = f"ring-{len(obj.viz_effects)}"
            return {"FINISHED"}

    class VIZ_OT_ExportPackage(Operator):
        bl_idname = "viz.export_package"
        bl_label = "Export .viz Package"

        def execute(self, context):
            s = context.scene.viz_settings
            out_path = Path(bpy.path.abspath(s.export_path))
            res = export_scene_to_viz(context.scene, out_path, strict=True)
            if not res.valid:
                self.report({"ERROR"}, f"Export invalid: {res.errors[0].code} - {res.errors[0].message}")
                return {"CANCELLED"}
            self.report({"INFO"}, f"Exported valid package: {out_path}")
            return {"FINISHED"}

    _CLASSES = (VIZ_OT_AssignUuid, VIZ_OT_AddBinding, VIZ_OT_AddRingEffect, VIZ_OT_ExportPackage)


def register() -> None:
    if _HAS_BPY:
        for cls in _CLASSES:
            bpy.utils.register_class(cls)


def unregister() -> None:
    if _HAS_BPY:
        for cls in reversed(_CLASSES):
            bpy.utils.unregister_class(cls)
