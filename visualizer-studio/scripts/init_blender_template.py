"""Create the standard VPF v1.0 collection hierarchy inside a Blender scene.

Usage:
    blender -b --factory-startup --python scripts/init_blender_template.py -- --save templates/starter.blend
"""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

COLLECTION_TREE = (
    "VIZ_GEOMETRY",
    "VIZ_CAMERAS",
    "VIZ_LIGHTS",
    "VIZ_EFFECT_ANCHORS",
    "VIZ_HELPERS",
)


def create_hierarchy(bpy_module) -> None:
    scene = bpy_module.context.scene
    root = bpy_module.data.collections.get("VIZ_ROOT")
    if root is None:
        root = bpy_module.data.collections.new("VIZ_ROOT")
        scene.collection.children.link(root)
    for name in COLLECTION_TREE:
        col = bpy_module.data.collections.get(name)
        if col is None:
            col = bpy_module.data.collections.new(name)
            root.children.link(col)


def main() -> int:
    argv = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else sys.argv[1:]
    parser = argparse.ArgumentParser(description="Initialize standard Visualizer Studio Blender scene hierarchy.")
    parser.add_argument("--save", type=Path, default=None, help="Optional output .blend file path")
    args = parser.parse_args(argv)

    try:
        import bpy  # type: ignore[import-not-found]
    except ImportError:
        print("ERROR: init_blender_template.py must be executed inside Blender (bpy not found).", file=sys.stderr)
        return 5

    create_hierarchy(bpy)
    if args.save:
        args.save.parent.mkdir(parents=True, exist_ok=True)
        bpy.ops.wm.save_as_mainfile(filepath=str(args.save))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
