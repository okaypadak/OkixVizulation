# Visualizer Engine

Single standalone Rust runtime and CLI for **Visualizer Package Format (VPF) v1.0** `.viz` packages.

- No dependency on Blender, Studio, MCP, Python, or network access.
- Decodes GLB 2.0 geometry, hierarchy, cameras, `KHR_lights_punctual`, keyframe animations, and embedded PNG/JPEG `baseColorTexture` / `emissiveTexture` maps.
- Supports WAV, MP3, FLAC, OGG, AAC, and M4A playback/analysis plus real-time CPAL audio capture.
- Renders via the unified `viz-render` backend boundary (currently a deterministic HDR 3D CPU rasterizer presented through a GPU texture in the live window; GPU compute / Bevy adapter targeted for Fedora Linux + RTX 4060 Ti).

## Commands

```bash
cargo test --workspace
cargo run -p viz-app -- capabilities --json
cargo run -p viz-app -- devices --json
cargo run -p viz-app -- validate ../contracts/v1/fixtures/energy-ring.viz --json
cargo run -p viz-app -- inspect ../contracts/v1/fixtures/energy-ring.viz --json
cargo run -p viz-app -- play ../contracts/v1/fixtures/energy-ring.viz --audio song.wav
cargo run -p viz-app -- render ../contracts/v1/fixtures/energy-ring.viz --audio song.wav --fps 30 --width 1280 --height 720 --output out.mp4 --overwrite
cargo run -p viz-app -- benchmark ../contracts/v1/fixtures/energy-ring.viz --duration 5 --json
```

## Exit Codes

- `0`: success
- `2`: invalid CLI arguments
- `3`: invalid contract/package
- `4`: unsupported capability
- `5`: device/render failure
- `6`: encoder failure
