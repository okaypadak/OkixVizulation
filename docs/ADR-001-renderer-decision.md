# ADR-001: Existing Visualizer Inventory & Renderer Decision

- **Date:** 2026-12-30
- **Status:** Accepted (Pending M0 GPU benchmark gate on Fedora + RTX 4060 Ti)
- **Scope:** Visualizer Engine renderer strategy alongside existing `pulse_visualizer`

## 1. Existing Repository Inventory

The current repository (`pulse_visualizer` v0.1.0, Rust edition 2021) is preserved intact and **not modified or removed**:

| Layer | Current Implementation | Status |
|---|---|---|
| Window / Renderer | `macroquad = "0.4"` (OpenGL / GLSL 100) | Working; NOT Bevy/wgpu |
| Audio Capture | `cpal = "0.15"` (`src/audio/live.rs`) | Reusable |
| Audio Decode | `symphonia = "0.5"` (`mp3, wav, flac, ogg, pcm, aac, isomp4`) | Reusable |
| FFT / DSP | `rustfft = "6"` (`src/audio/mod.rs`, `FFT_SIZE=2048`, Hann window) | Reusable core; Engine implements strict VPF Audio Standard v1 profile |
| Lock-free Ring | `src/audio/ring.rs` (`AtomicStereoRing`) | Reusable pattern (zero-alloc, lock-free) |
| File Picker | `rfd = "0.15"` | Optional UI helper |
| Video Recording | `src/recorder.rs` (FFmpeg subprocess `rawvideo` RGBA -> `libx264` `yuv420p`) | Reusable concept; Engine upgrades to async offscreen, atomic rename, audio mux, NVENC probe |
| Themes / Shaders | `src/shaders/mod.rs`, `src/themes/items/*` (30+ themes + 3 standalone `.glsl` files) | See classification below |
| Platform Build | `build.rs` (Windows GNU `libimm32.a` helper), `src/tray.rs`, `src/fullscreen.rs` | Existing app specific |
| Validation Result | `cargo check --quiet` | **PASS** (exit 0) |

### Host Environment Check (Current Workstation)

- OS: Windows
- Rust: `rustc 1.101.0` / `cargo 1.101.0`
- Python: `3.14.0` (`jsonschema` not installed; Studio validator includes zero-dependency Draft 2020-12 + semantic validation)
- FFmpeg: `9.1-full_build`
- Blender: **Not installed on PATH** (Studio compiler, add-on, CLI, and fixture generator are implemented; Blender headless export integration tests are marked SKIP until executed in a Blender environment)

## 2. Existing Shader / Effect Classification

1. **Portable Mathematical Visual Effects (GLSL -> WGSL candidates for M3/M5):**
   - `neon_rain.glsl`, `ripple.glsl`, `trance_lights.glsl`
   - Pure math/color helpers in `src/themes/items/` (palettes, wave/tunnel/field equations)
2. **Adapter-Required Shaders:**
   - `src/shaders/mod.rs` GLSL 100 post/material wrappers (coupled to macroquad uniforms & vertex attributes; require WGSL translation + Bevy Material/RenderGraph adapter)
3. **Legacy Renderer Orchestration (retained in existing app, not copied to Engine):**
   - `src/main.rs`, `src/ui.rs`, `src/themes/registry.rs` immediate-mode macroquad loops

## 3. Decision

- **Keep `pulse_visualizer` untouched** in the repository root so no working feature or uncommitted change is lost.
- **Implement the new architecture cleanly in isolated directories**:
  - `contracts/v1/` — Canonical VPF 1.0 JSON Schema, capability registry, and specification.
  - `visualizer-studio/` — Independent Python/Blender Studio package (add-on, compiler, validator, CLI, fixture generator, tests).
  - `visualizer-engine/` — Independent Rust workspace (`viz-contract`, `viz-package`, `viz-audio`, `viz-runtime`, `viz-render`, `viz-app`).
- **Renderer backend decision:**
  - `viz-contract`, `viz-package`, `viz-audio`, and `viz-runtime` are completely renderer-agnostic.
  - `viz-render` defines the minimal renderer adapter boundary (`load_scene`, `apply_frame`, `resize`, `render_frame`, `unload`) with a deterministic headless verification backend so contract validation, audio DSP, binding evaluation, atomic hot-swap, and CLI commands work without requiring a GPU or replacing `pulse_visualizer`.
  - **Bevy + `bevy_hanabi` adoption** remains gated on running the M0 1080p60 hardware spike on Fedora Linux + NVIDIA RTX 4060 Ti (300 warmup frames + 60 s telemetry: p50/p95/p99, dropped < 1%, VRAM).

## 4. Consequences

- Adding a new `.viz` design requires zero Rust changes or recompilation.
- Neither Studio nor Engine imports the other's source code or local paths.
- Once M0 GPU benchmark passes on the target RTX 4060 Ti machine, a Bevy adapter crate/module can implement `viz-render`'s trait without touching `viz-contract`, `viz-package`, `viz-audio`, or `viz-runtime`.
