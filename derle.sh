#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$ROOT_DIR"

if ! command -v cargo >/dev/null 2>&1; then
    echo "Hata: 'cargo' bulunamadı."
    echo "Kurmak için: sudo dnf install rust cargo alsa-lib-devel"
    exit 1
fi

if command -v pkg-config >/dev/null 2>&1 && ! pkg-config --exists alsa; then
    echo "Hata: 'alsa-lib-devel' paketi eksik (cpal için gerekli)."
    echo "Kurmak için: sudo dnf install alsa-lib-devel"
    exit 1
fi

echo "OkixVizulation Engine derleniyor (release)..."
cargo build --manifest-path visualizer-engine/Cargo.toml --release -p viz-app

BIN="$ROOT_DIR/visualizer-engine/target/release/visualizer-engine"
echo "Hazır: $BIN"
echo "Çalıştırmak için: ./calistir.sh"
