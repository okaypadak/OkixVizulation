"""Blender N-panel UI for OkixVizulation Studio."""

from __future__ import annotations

try:
    import bpy  # type: ignore[import-not-found]
    from bpy.types import Panel  # type: ignore[import-not-found]
    _HAS_BPY = True
except ImportError:
    _HAS_BPY = False
    Panel = object  # type: ignore[misc,assignment]


if _HAS_BPY:
    class VIZ_PT_MainPanel(Panel):
        bl_label = "OkixVizulation Studio"
        bl_idname = "VIZ_PT_main_panel"
        bl_space_type = "VIEW_3D"
        bl_region_type = "UI"
        bl_category = "OkixVizulation Studio"

        def draw(self, context) -> None:
            layout = self.layout
            scene = context.scene
            s = scene.viz_settings

            box = layout.box()
            box.label(text="Project")
            box.prop(s, "project_id")
            box.prop(s, "revision")
            box.prop(s, "title")
            box.prop(s, "duration_seconds")
            box.prop(s, "loop")

            box = layout.box()
            box.label(text="Render Preview")
            box.prop(s, "background_linear")
            box.prop(s, "exposure_ev")
            box.prop(s, "tone_mapping")
            box.prop(s, "bloom_enabled")
            box.prop(s, "bloom_intensity")

            obj = context.active_object
            if obj is not None:
                box = layout.box()
                box.label(text=f"Selected: {obj.name}")
                box.prop(obj, "viz_id")
                box.prop(obj, "viz_export")
                box.operator("viz.assign_uuid", text="Assign New UUID")
                box.operator("viz.add_binding", text="Add Audio Binding")
                box.operator("viz.add_ring_effect", text="Add Particle Ring")

            box = layout.box()
            box.label(text="Validate / Export")
            box.prop(s, "export_path")
            box.operator("viz.export_package", text="Export .viz Package")


def register() -> None:
    if _HAS_BPY:
        bpy.utils.register_class(VIZ_PT_MainPanel)


def unregister() -> None:
    if _HAS_BPY:
        bpy.utils.unregister_class(VIZ_PT_MainPanel)
