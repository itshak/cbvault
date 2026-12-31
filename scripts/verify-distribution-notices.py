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
CBH2PGN = "LICENSE.cbh2pgn"
CBH2PGN_SHA256 = "8e24794be28ad40ff1e860900bd8a2e3f74a95afcc586005568e9ab5a52650e7"
FILES = (UPSTREAM, CBH2PGN, NOTICE)
HEADER = b"// Copyright (c) 2026 the oschess-cb-bridge contributors\n// Modified for cbvault (MIT License). See docs/provenance.md.\n"
PORTED = (
    "crates/cbvault-chess/src/decode.rs",
    "crates/cbvault-chess/src/lib.rs",
    "crates/cbvault-chess/src/movetable/mod.rs",
    "crates/cbvault-chess/src/movetable/pieces.rs",
    "crates/cbvault-chess/src/pieces.rs",
    "crates/cbvault-chess/src/start.rs",
    "crates/cbvault-chess/src/tree.rs",
    "crates/cbvault-chess/src/v2.rs",
    "crates/cbvault-fixtures/src/classic/builder.rs",
    "crates/cbvault-fixtures/src/classic.rs",
    "crates/cbvault-fixtures/src/lib.rs",
    "crates/cbvault-fixtures/src/twocbh.rs",
    "crates/cbvault-format/src/cbh/annotations.rs",
    "crates/cbvault-format/src/cbh/batch.rs",
    "crates/cbvault-format/src/cbh/bytes.rs",
    "crates/cbvault-format/src/cbh/entities.rs",
    "crates/cbvault-format/src/cbh/mod.rs",
    "crates/cbvault-format/src/cbh/moves.rs",
    "crates/cbvault-format/src/cbh/record.rs",
    "crates/cbvault-format/src/cbh/wide.rs",
    "crates/cbvault-format/src/codepage.rs",
    "crates/cbvault-format/src/file.rs",
    "crates/cbvault-format/src/game/annotations/mod.rs",
    "crates/cbvault-format/src/game/annotations/quote.rs",
    "crates/cbvault-format/src/game/annotations/timing.rs",
    "crates/cbvault-format/src/game/entities.rs",
    "crates/cbvault-format/src/game/fields.rs",
    "crates/cbvault-format/src/game/head.rs",
    "crates/cbvault-format/src/game/mod.rs",
    "crates/cbvault-format/src/lib.rs",
    "crates/cbvault-format/src/tables.rs",
    "crates/cbvault-format/src/twocbh/annotations.rs",
    "crates/cbvault-format/src/twocbh/bytes.rs",
    "crates/cbvault-format/src/twocbh/entities.rs",
    "crates/cbvault-format/src/twocbh/frame.rs",
    "crates/cbvault-format/src/twocbh/header.rs",
    "crates/cbvault-format/src/twocbh/mod.rs",
    "crates/cbvault-format/src/twocbh/moves.rs",
    "crates/cbvault-format/src/twocbh/record.rs",
    "crates/cbvault-format/src/twocbh/segment.rs",
)

def check_unit(root, unit, names=FILES):
    for name in names:
        if (root / name).read_bytes() != (unit / name).read_bytes():
            raise ValueError(f"distribution notice differs: {unit / name}")

def check_header(path):
    if not path.read_bytes().startswith(HEADER):
        raise ValueError(f"ported source copyright notice missing or modified: {path}")

def validate(root):
    upstream = (root / UPSTREAM).read_bytes()
    if hashlib.sha256(upstream).hexdigest() != CHECKSUM:
        raise ValueError("pinned v1.0.3 upstream MIT permission text differs")
    if upstream not in (root / NOTICE).read_bytes():
        raise ValueError("canonical provenance notice lacks full upstream MIT text")
    table_notice = (root / CBH2PGN).read_bytes()
    if hashlib.sha256(table_notice).hexdigest() != CBH2PGN_SHA256:
        raise ValueError("preserved cbh2pgn MIT permission text differs")
    if table_notice not in (root / NOTICE).read_bytes():
        raise ValueError("canonical provenance notice lacks complete cbh2pgn MIT text")
    if b"Credited 256-byte move-table data: Copyright (c) 2022 Dominik Klein." not in (root / "crates/cbvault-format/src/tables.rs").read_bytes():
        raise ValueError("credited cbh2pgn source notice missing")
    for path in PORTED:
        check_header(root / path)
    for crate in (*PUBLISHED, "cbvault-fixtures", "cbvault-wasm"):
        check_unit(root, root / "crates" / crate, (*FILES, "LICENSE"))
    check_unit(root, root / "bindings/npm", (*FILES, "LICENSE"))

class NegativeTests(unittest.TestCase):
    def test_missing_source_header(self):
        with tempfile.TemporaryDirectory() as temp:
            p = Path(temp) / "port.rs"
            p.write_bytes(b"fn f() {}\n")
            with self.assertRaises(ValueError):
                check_header(p)
            p.write_bytes(HEADER + b"fn f() {}\n")
            check_header(p)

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
