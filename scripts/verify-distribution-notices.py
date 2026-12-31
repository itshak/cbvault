#!/usr/bin/env python3
"""Verify verbatim upstream MIT notice and every source distribution root."""
import hashlib
from pathlib import Path
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
UPSTREAM = "LICENSE.oschess-cb-bridge"
NOTICE = "THIRD_PARTY_NOTICES.md"
CHECKSUM = "3fe2132489c3b692e7fd45c09df53e0707c74c75af4d8c2b5bcfe13b1951e91e"
PUBLISHED = ("cbvault-format", "cbvault-chess", "cbvault", "cbvault-cli")
FILES = (UPSTREAM, NOTICE)

def check_unit(root, unit, names=FILES):
    for name in names:
        if (root / name).read_bytes() != (unit / name).read_bytes():
            raise ValueError(f"distribution notice differs: {unit / name}")

def validate(root):
    upstream = (root / UPSTREAM).read_bytes()
    if hashlib.sha256(upstream).hexdigest() != CHECKSUM:
        raise ValueError("pinned v1.0.3 upstream MIT permission text differs")
    if upstream not in (root / NOTICE).read_bytes():
        raise ValueError("canonical provenance notice lacks full upstream MIT text")
    for crate in (*PUBLISHED, "cbvault-fixtures", "cbvault-wasm"):
        check_unit(root, root / "crates" / crate, (*FILES, "LICENSE"))
    check_unit(root, root / "bindings/npm", (*FILES, "LICENSE"))

class NegativeTests(unittest.TestCase):
    def test_missing_required_notice(self):
        with tempfile.TemporaryDirectory() as temp:
            with self.assertRaises(FileNotFoundError):
                check_unit(ROOT, Path(temp))
    def test_altered_required_notice(self):
        with tempfile.TemporaryDirectory() as temp:
            unit = Path(temp)
            for name in FILES:
                (unit / name).write_bytes((ROOT / name).read_bytes())
            check_unit(ROOT, unit)
            for name in FILES:
                (unit / name).write_bytes(b"changed")
                with self.assertRaises(ValueError):
                    check_unit(ROOT, unit)
                (unit / name).write_bytes((ROOT / name).read_bytes())

if __name__ == "__main__":
    validate(ROOT)
    unittest.main()
