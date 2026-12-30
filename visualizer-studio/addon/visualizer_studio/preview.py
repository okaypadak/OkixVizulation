"""Optional child-process preview launcher invoking the independent visualizer-engine binary."""

from __future__ import annotations

import subprocess
from pathlib import Path


def launch_engine_preview(engine_bin: str, package_path: Path, audio_path: Path | None = None) -> int:
    """Invoke visualizer-engine CLI via argument vector (no shell)."""
    cmd = [engine_bin, "play", str(package_path)]
    if audio_path is not None:
        cmd.extend(["--audio", str(audio_path)])
    proc = subprocess.run(cmd, check=False)
    return proc.returncode
