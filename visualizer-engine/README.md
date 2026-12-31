# OkixVizulation Engine

Single standalone Rust runtime and CLI for **Visualizer Package Format (VPF) v1.0** `.viz` packages.

- No dependency on Blender, Studio, MCP, Python, or network access.
- Decodes GLB 2.0 geometry, hierarchy, cameras, `KHR_lights_punctual`, keyframe animations, and embedded PNG/JPEG base color, emissive, normal, metallic/roughness and occlusion maps on UV set 0. Normal maps use a tangent basis derived from triangle UVs.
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

## Windows

Run `powershell -ExecutionPolicy Bypass -File .\Package-Windows.ps1` from this directory. The portable folder is `target/windows-portable`. Open `Baslat.bat` to select a scene. To bundle a local standalone FFmpeg build, pass `-FfmpegDirectory <path-to-bin>`. The app also accepts FFmpeg and FFprobe beside the executable, in `VISUALIZER_FFMPEG_DIR`, or on PATH.

In the player, **F2** opens a scene, **F3** opens audio, **F4** captures the default WASAPI output, **F5** captures the default mic, **F6** exports an MP4 from the selected audio file, and **F7** cancels an export in progress. **F8** cycles adaptive, 360p, 720p and 1080p preview, capped by the visible viewport. The overlay shows the actual resolution. Export uses a fixed resolution.

For the CLI, use `play scene.viz --capture-device loopback`. The release benchmark draws actual pixels and reports frames exceeding the 60 FPS CPU budget. It excludes desktop presentation and does not measure GPU rasterization.

## Exit Codes

- `0`: success
- `2`: invalid CLI arguments
- `3`: invalid contract/package
- `4`: unsupported capability
- `5`: device/render failure
- `6`: encoder failure
