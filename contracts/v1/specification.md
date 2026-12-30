# Visualizer Package Format (VPF) v1.0 — Canonical Specification

This directory is the single source of truth for VPF v1.0 shared between Visualizer Studio and Visualizer Engine.

## Files

- `manifest.schema.json` — JSON Schema Draft 2020-12 structural contract.
- `capabilities.json` — Supported/planned capabilities, property ranges, effect parameter rules, container & scene budgets, and error codes.

## Versioning Policy

- `formatVersion` uses SemVer. v1.0 readers accept `1.0.x` only.
- Unknown capabilities, unsupported `extensionsRequired`, duplicate UUIDs, missing targets, binding conflicts, path traversal, and hash mismatches are hard errors with no partial load.
- Runtime never executes code from inside a `.viz` archive and never requires Studio, Blender, MCP, or network access.

## Audio Feature Standard v1

- Analysis rate: 48 kHz (mono downmix average)
- Window: Hann, `N = 2048`, hop `512` (~10.67 ms), DC removed
- Bands (bin center Hz, lower inclusive, upper exclusive):
  - `audio.sub`: 20–60 Hz
  - `audio.bass`: 60–250 Hz
  - `audio.lowMid`: 250–500 Hz
  - `audio.mid`: 500–2000 Hz
  - `audio.highMid`: 2000–6000 Hz
  - `audio.high`: 6000–16000 Hz
- Normalization: `clamp((20*log10(max(rms, 1e-9)) + 60) / 60, 0, 1)`
- Transients: positive spectral flux with causal 1 s median + MAD adaptive threshold, min interval 100 ms (`audio.kick`: 20–150 Hz, `audio.onset`: broadband).
- `audio.beat` is planned for P2 (`audio.beat@1`) and returns `0.0` in v1.0.

## Binding Evaluation Order

1. `s = clamp(feature * sensitivity, 0, 1)`
2. `u = clamp((s - inputMin) / (inputMax - inputMin), 0, 1)`
3. `c = curve(u)` (`linear`, `ease_in`, `ease_out`, `smoothstep`)
4. `goal = outputMin + c * (outputMax - outputMin)`
5. `alpha = (tau <= 0) ? 1 : 1 - exp(-dt / tau)`; `value += alpha * (goal - value)` (attack when `goal > value`, release when `goal < value`)
6. `set`: `value`, `add`: `base + value`, `multiply`: `base * value`; clamped to property limits.
