#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$ROOT_DIR"

BIN="$ROOT_DIR/visualizer-engine/target/release/visualizer-engine"

if [ ! -x "$BIN" ]; then
    echo "Çalıştırılabilir dosya bulunamadı, önce derleniyor..."
    "$ROOT_DIR/derle.sh"
fi

if [ "$#" -gt 0 ]; then
    exec "$BIN" play "$@"
fi

# Varsayılan olarak dist/ içindeki ilk .viz paketini açar ve sistem sesine tepki verir
exec "$BIN" play
