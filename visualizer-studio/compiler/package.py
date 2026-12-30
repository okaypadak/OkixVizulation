"""Deterministic ZIP (.viz) container writer with atomic output rename."""

from __future__ import annotations

import json
import os
import zipfile
from pathlib import Path
from typing import Any

DETERMINISTIC_ZIP_DATE = (2026, 1, 1, 0, 0, 0)


def write_viz_package(
    output_path: Path,
    manifest: dict[str, Any],
    files: dict[str, bytes],
    *,
    compression: int = zipfile.ZIP_DEFLATED,
) -> Path:
    """Write a deterministic .viz ZIP archive via temp file and atomic replace."""
    output_path = Path(output_path)
    output_path.parent.mkdir(parents=True, exist_ok=True)
    tmp_path = output_path.with_suffix(output_path.suffix + ".tmp")

    payloads: dict[str, bytes] = dict(files)
    payloads["manifest.json"] = json.dumps(
        manifest, indent=2, ensure_ascii=False, sort_keys=False
    ).encode("utf-8")

    try:
        with zipfile.ZipFile(tmp_path, mode="w", compression=compression) as zf:
            for name in sorted(payloads.keys()):
                info = zipfile.ZipInfo(filename=name, date_time=DETERMINISTIC_ZIP_DATE)
                info.compress_type = compression
                info.external_attr = 0o644 << 16
                zf.writestr(info, payloads[name])
        os.replace(tmp_path, output_path)
    except Exception:
        if tmp_path.exists():
            tmp_path.unlink(missing_ok=True)
        raise

    return output_path
