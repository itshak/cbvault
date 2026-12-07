import io
import tempfile
import unittest
from pathlib import Path

from frame_probe import MAGIC, audit, checksum_bytes, frames, repair_copy


def frame(payload, stored=b"12345678", tag=1, padding=3):
    a, b = len(payload), padding
    return (MAGIC + a.to_bytes(4, "little") + b.to_bytes(4, "little") +
            stored + tag.to_bytes(2, "little") + payload + bytes(b) +
            (34 + a + b).to_bytes(8, "little"))


class FrameProbeTests(unittest.TestCase):
    def test_independent_checksum(self):
        self.assertEqual(checksum_bytes(bytes([1, 2, 3])), bytes.fromhex("0000000000030201"))
        self.assertEqual(checksum_bytes(bytes(range(17))), bytes.fromhex("1d1915110d090501"))

    def test_disposable_repair_changes_only_checksum(self):
        original = bytes(12) + frame(b"abcdefghi") + frame(b"abcdefghijklmno", tag=2)
        with tempfile.TemporaryDirectory() as d:
            p = Path(d) / "synthetic.2cbg"
            p.write_bytes(original)
            rows = repair_copy(p)
            after = p.read_bytes()
            changed = [i for i, (a, b) in enumerate(zip(original, after)) if a != b]
            allowed = {r["offset"] + i for r in rows for i in range(16, 24)}
            self.assertTrue(changed)
            self.assertTrue(set(changed) <= allowed)
            self.assertTrue(all(r["stored"] == r["calculated"] for r in audit(p)))

    def test_bad_trailer(self):
        with self.assertRaises(ValueError):
            list(frames(io.BytesIO(bytes(12) + frame(b"abc")[:-1])))


if __name__ == "__main__":
    unittest.main()
