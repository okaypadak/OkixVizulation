"""Headless Blender CLI exporter: blender -b --factory-startup scene.blend --python cli/export_scene.py -- --output dist/scene.viz --strict"""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

STUDIO_ROOT = Path(__file__).resolve().parent.parent
if str(STUDIO_ROOT) not in sys.path:
    sys.path.insert(0, str(STUDIO_ROOT))


def parse_args() -> argparse.Namespace:
    argv = sys.argv
    if "--" in argv:
        argv = argv[argv.index("--") + 1 :]
    else:
        argv = argv[1:]
    parser = argparse.ArgumentParser(description="Export current Blender scene to a VPF v1.0 .viz package.")
    parser.add_argument("--output", required=True, type=Path, help="Output .viz file path")
    parser.add_argument("--strict", action="store_true", help="Fail on unsupported Blender features or warnings")
    parser.add_argument("--report", type=Path, default=None, help="Optional JSON validation report output path")
    return parser.parse_args(argv)


def main() -> int:
    args = parse_args()
    try:
        import bpy  # type: ignore[import-not-found]
    except ImportError:
        print("ERROR: cli/export_scene.py must be executed inside Blender (bpy not found).", file=sys.stderr)
        return 5

    import addon.visualizer_studio as addon
    from addon.visualizer_studio.exporter import export_scene_to_viz

    registered_here = not hasattr(bpy.types.Scene, "viz_settings")
    if registered_here:
        addon.register()
    try:
        result = export_scene_to_viz(bpy.context.scene, args.output, strict=args.strict)
    finally:
        if registered_here:
            addon.unregister()
    if args.report:
        args.report.parent.mkdir(parents=True, exist_ok=True)
        import json
        args.report.write_text(json.dumps(result.to_dict(), indent=2), encoding="utf-8")

    if not result.valid:
        for err in result.errors:
            print(f"ERROR [{err.code}] {err.path}: {err.message}", file=sys.stderr)
        return 3
    if args.strict and result.warnings:
        for w in result.warnings:
            print(f"STRICT WARN [{w.code}] {w.path}: {w.message}", file=sys.stderr)
        return 3

    print(f"Exported valid VPF v1.0 package to {args.output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
