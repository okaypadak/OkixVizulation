# ADR-001: Single-Engine Architecture & Renderer Status

- **Date:** 2026-12-31
- **Status:** Active (Single Engine)
- **Scope:** Repository-wide consolidation to Visualizer Studio + Visualizer Engine (VPF v1.0)

## 1. Decision: Single Engine Only

The legacy `pulse_visualizer` application and its 31 hardcoded visualizers have been **removed** (all 31 upright reference screenshots are preserved in `archive-previews/`). The repository now maintains strictly:

- `contracts/v1/` — Canonical VPF v1.0 JSON Schema, capability registry, specification, and fixtures.
- `visualizer-studio/` — Standalone Python/Blender 5.3.1 authoring, validation, packaging, and CLI exporter.
- `visualizer-engine/` — The **single** standalone Rust runtime (`viz-contract`, `viz-package`, `viz-audio`, `viz-runtime`, `viz-render`, `viz-capture`, `viz-app`).

## 2. Current Verified Capabilities

- **Blender 5.3.1 integration:** Export integration test and real 3D fixture export -> Engine validation -> MP4 render verified end-to-end.
- **Audio:** WAV (pure Rust), MP3/FLAC/OGG/AAC/M4A (`symphonia`), 48 kHz FFT/band/RMS/kick/onset DSP, and real-time CPAL playback/capture.
- **3D Renderer (`viz-render`):** Decoded GLB mesh hierarchy, perspective camera selection, keyframe animation clips (SLERP/linear), `KHR_lights_punctual`, embedded PNG/JPEG `baseColorTexture` and `emissiveTexture` sampling, Blinn-Phong metallic/roughness shading, node-local emission multipliers, 3D `particle.ring@1` emitter, HDR bloom, and ACES/Neutral tone mapping.
- **Video Capture (`viz-capture`):** Shell-free FFmpeg subprocess, unique per-process/per-job temp filenames, atomic rename, BT.709 `yuv420p` H.264/AAC mux. `auto` mode consistently selects and reports `libx264`; `h264_nvenc` is selectable explicitly via `--encoder nvenc`.

## 3. Remaining Hardware-Specific Work

- **GPU Compute / Bevy + `bevy_hanabi` backend:** The current 3D rasterizer and particle simulation run on CPU and present via a GPU texture in the live player window. Full GPU compute rendering and the 1080p60 RTX 4060 Ti benchmark remain scheduled for the target Fedora Linux + NVIDIA RTX environment.
- **PipeWire/PulseAudio loopback capture:** Scheduled for Linux testing (Windows capture devices are already enumerated and supported via CPAL).
