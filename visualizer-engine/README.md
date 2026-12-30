# Visualizer Engine

Independent Rust runtime and CLI for **Visualizer Package Format (VPF) v1.0** `.viz` packages.

- No dependency on Blender, Studio, MCP, Python, or network access.
- Existing `pulse_visualizer` (macroquad) at the repository root is preserved untouched.
- Renderer adapter boundary is isolated inside `crates/viz-render` for Bevy + `bevy_hanabi` integration after the M0 Fedora + RTX 4060 Ti benchmark gate.

## Commands

```bash
cargo test --workspace
cargo run -p viz-app -- capabilities --json
cargo run -p viz-app -- validate ../contracts/v1/fixtures/energy-ring.viz --json
cargo run -p viz-app -- inspect ../contracts/v1/fixtures/energy-ring.viz --json
cargo run -p viz-app -- benchmark ../contracts/v1/fixtures/energy-ring.viz --duration 5 --json
```

## Exit Codes

- `0`: success
- `2`: invalid CLI arguments
- `3`: invalid contract/package
- `4`: unsupported capability
- `5`: device/render failure
- `6`: encoder failure
