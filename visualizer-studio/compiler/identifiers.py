"""Stable identifier helpers for Visualizer Studio."""

from __future__ import annotations

import re
import uuid

SLUG_RE = re.compile(r"^[a-z][a-z0-9_-]{1,63}$")
UUID_RE = re.compile(
    r"^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$"
)
SEMVER_RE = re.compile(
    r"^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(-[0-9A-Za-z.-]+)?(\+[0-9A-Za-z.-]+)?$"
)
CAPABILITY_RE = re.compile(r"^[a-z][a-z0-9_.-]*@[1-9][0-9]*$")
SHA256_RE = re.compile(r"^[0-9a-f]{64}$")
SAFE_PATH_RE = re.compile(r"^[A-Za-z0-9._-]+(/[A-Za-z0-9._-]+)*$")


def new_viz_id() -> str:
    return str(uuid.uuid4())


def is_valid_slug(value: object) -> bool:
    return isinstance(value, str) and bool(SLUG_RE.match(value))


def is_valid_uuid(value: object) -> bool:
    return isinstance(value, str) and bool(UUID_RE.match(value))


def is_valid_semver(value: object) -> bool:
    return isinstance(value, str) and 1 <= len(value) <= 64 and bool(SEMVER_RE.match(value))


def is_valid_capability(value: object) -> bool:
    return isinstance(value, str) and bool(CAPABILITY_RE.match(value))


def is_valid_sha256(value: object) -> bool:
    return isinstance(value, str) and bool(SHA256_RE.match(value))


def is_safe_archive_path(path: object, max_len: int = 160) -> bool:
    if not isinstance(path, str) or not path or len(path) > max_len:
        return False
    if "\x00" in path or "\\" in path or ":" in path:
        return False
    if path.startswith("/") or path.endswith("/") or "//" in path:
        return False
    parts = path.split("/")
    for part in parts:
        if part in ("", ".", ".."):
            return False
    return bool(SAFE_PATH_RE.match(path))
