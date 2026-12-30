"""Studio unit & contract fixture validation tests (run with: python -m unittest discover tests)."""

from __future__ import annotations

import sys
import tempfile
import unittest
from pathlib import Path

STUDIO_ROOT = Path(__file__).resolve().parent.parent
if str(STUDIO_ROOT) not in sys.path:
    sys.path.insert(0, str(STUDIO_ROOT))

from compiler.validation import validate_viz_package
from scripts.generate_fixtures import generate_all


class TestStudioValidation(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls._tmp = tempfile.TemporaryDirectory()
        cls.fixtures_dir = Path(cls._tmp.name)
        generate_all(cls.fixtures_dir)

    @classmethod
    def tearDownClass(cls) -> None:
        cls._tmp.cleanup()

    def test_valid_minimal_static(self) -> None:
        res = validate_viz_package(self.fixtures_dir / "minimal-static.viz")
        self.assertTrue(res.valid, f"Expected valid, got {res.to_dict()}")

    def test_valid_energy_ring(self) -> None:
        res = validate_viz_package(self.fixtures_dir / "energy-ring.viz")
        self.assertTrue(res.valid, f"Expected valid, got {res.to_dict()}")

    def test_valid_bass_ring(self) -> None:
        res = validate_viz_package(self.fixtures_dir / "bass-ring.viz")
        self.assertTrue(res.valid, f"Expected valid, got {res.to_dict()}")

    def test_reject_hash_mismatch(self) -> None:
        res = validate_viz_package(self.fixtures_dir / "invalid" / "hash-mismatch.viz")
        self.assertFalse(res.valid)
        self.assertIn("VIZ_ASSET_HASH_MISMATCH", {e.code for e in res.errors})

    def test_reject_unsupported_capability(self) -> None:
        res = validate_viz_package(self.fixtures_dir / "invalid" / "unsupported-capability.viz")
        self.assertFalse(res.valid)
        self.assertIn("VIZ_CAPABILITY_UNSUPPORTED", {e.code for e in res.errors})

    def test_reject_missing_target(self) -> None:
        res = validate_viz_package(self.fixtures_dir / "invalid" / "missing-target.viz")
        self.assertFalse(res.valid)
        self.assertIn("VIZ_TARGET_MISSING", {e.code for e in res.errors})

    def test_reject_zip_slip(self) -> None:
        res = validate_viz_package(self.fixtures_dir / "invalid" / "zip-slip.viz")
        self.assertFalse(res.valid)
        self.assertIn("VIZ_ZIP_PATH_INVALID", {e.code for e in res.errors})

    def test_reject_invalid_glb(self) -> None:
        res = validate_viz_package(self.fixtures_dir / "invalid" / "invalid-glb.viz")
        self.assertFalse(res.valid)
        self.assertIn("VIZ_GLB_INVALID", {e.code for e in res.errors})


if __name__ == "__main__":
    unittest.main()
