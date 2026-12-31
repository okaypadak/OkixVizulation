"""OkixVizulation Studio Blender Add-on entry point (N-panel -> OkixVizulation Studio)."""

bl_info = {
    "name": "OkixVizulation Studio",
    "author": "OkixVizulation",
    "version": (1, 0, 0),
    "blender": (4, 0, 0),
    "location": "View3D > Sidebar > OkixVizulation Studio",
    "description": "Author, validate, and export VPF v1.0 .viz packages for OkixVizulation Engine",
    "category": "Import-Export",
}

from . import operators, panels, properties
from compiler.identifiers import new_viz_id


def _deduplicate_viz_ids(scene) -> None:
    """Assign a fresh UUID to any duplicated object sharing an existing viz_id."""
    seen: set[str] = set()
    for obj in scene.objects:
        vid = getattr(obj, "viz_id", "")
        if not vid:
            continue
        if vid in seen:
            obj.viz_id = new_viz_id()
        else:
            seen.add(vid)


def register() -> None:
    properties.register()
    operators.register()
    panels.register()
    try:
        import bpy  # type: ignore[import-not-found]
        if _deduplicate_viz_ids not in bpy.app.handlers.depsgraph_update_post:
            bpy.app.handlers.depsgraph_update_post.append(_deduplicate_viz_ids)
    except ImportError:
        pass


def unregister() -> None:
    try:
        import bpy  # type: ignore[import-not-found]
        if _deduplicate_viz_ids in bpy.app.handlers.depsgraph_update_post:
            bpy.app.handlers.depsgraph_update_post.remove(_deduplicate_viz_ids)
    except ImportError:
        pass
    panels.unregister()
    operators.unregister()
    properties.unregister()
