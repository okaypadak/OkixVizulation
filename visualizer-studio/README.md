# OkixVizulation Studio

Independent Python/Blender authoring, packaging, and validation toolchain for **Visualizer Package Format (VPF) v1.0** `.viz` packages.

## Requirements

- Python 3.10+ (zero external runtime dependencies required for validation and fixture generation)
- Blender 4.0+ (required only for `.blend` add-on UI and headless `cli/export_scene.py`)

## Commands

```bash
# Generate canonical valid and negative .viz fixtures
python scripts/generate_fixtures.py

# Validate a package (exit 0=valid, 3=invalid contract, 4=unsupported capability)
python -m compiler.validation ../contracts/v1/fixtures/energy-ring.viz --json

# Run unit tests
python -m unittest discover tests -v

# Headless Blender export
blender -b --factory-startup scene.blend --python cli/export_scene.py -- --output dist/scene.viz --strict
```
