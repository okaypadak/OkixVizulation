"""Visualizer Studio Blender Add-on entry point (N-panel -> Visualizer Studio)."""

bl_info = {
    "name": "Visualizer Studio",
    "author": "Visualizer Studio",
    "version": (1, 0, 0),
    "blender": (4, 0, 0),
    "location": "View3D > Sidebar > Visualizer Studio",
    "description": "Author, validate, and export VPF v1.0 .viz packages for Visualizer Engine",
    "category": "Import-Export",
}

from . import operators, panels, properties
def register() -> None:
    properties.register()
    operators.register()
    panels.register()


def unregister() -> None:
    panels.unregister()
    operators.unregister()
    properties.unregister()
