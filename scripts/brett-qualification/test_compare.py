import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from compare import compare, parse_tree, discrepancy


class ComparisonTests(unittest.TestCase):
    def test_independent_golden_paths(self):
        tree = parse_tree(b":e2e4,e7e5,g1f3;0.0:d2d4,d7d5;0.0.1.0:g8f6;0.1:c2c4;1.0:c7c5")
        self.assertEqual(tree[(0, 0, 1, 0)], (b"g8f6",))
        self.assertEqual(tree[(0, 1)], (b"c2c4",))
        self.assertEqual(len(tree), 5)

    def test_invalid_paths(self):
        for value in (b"0.0:d2d4", b":e2e4;1.0:d2d4", b":e2e4;0.1:d2d4",
                      b":e2e4;0.0:d2d4;0.0:c2c4", b":e2e4;0:d2d4"):
            with self.subTest(value=value), self.assertRaises(ValueError):
                parse_tree(value)

    def test_structural_differences_are_not_normalized(self):
        a = b":e2e4,e7e5;1.0:c7c5"
        b = b":e2e4,e7e5;1.0:e7e6"
        self.assertEqual(discrepancy(1, a, b, "tree")["different_move_paths"], [[1, 0]])
        self.assertEqual(discrepancy(1, a, b":e2e4,e7e5", "tree")["class"], "branch_paths")

    @unittest.skipUnless(os.name == "posix" and Path("/usr/bin/time").exists(), "requires POSIX worker")
    def test_failed_operation_preserves_later_evidence(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            db = root / "synthetic.cbh"
            db.write_bytes(b"synthetic")
            worker = root / "worker"
            worker.write_text("#!/bin/sh\nif [ \"$2\" = search-e4 ]; then echo synthetic-failure >&2; exit 101; fi\nprintf '1\\t:e2e4\\n'\nprintf 'METRICS\\t1\\t2\\t1\\n' >&2\n")
            worker.chmod(0o755)
            report = root / "report.json"
            r = subprocess.run([sys.executable, str(Path(__file__).with_name("compare.py")),
                "--database", str(db), "--baseline", str(worker), "--candidate", str(worker),
                "--brett", str(worker), "--limit", "1", "--repetitions", "5",
                "--ops", "search-e4", "tree", "--public-ledger", "--report", str(report)],
                capture_output=True, text=True)
            self.assertEqual(r.returncode, 1, r.stderr)
            result = json.loads(report.read_text())
            self.assertFalse(result["all_operations_completed"])
            self.assertTrue(result["source_unchanged"])
            self.assertEqual(result["cells"][0]["exit_code"], 101)
            self.assertIn("synthetic-failure", result["cells"][0]["stderr"])
            self.assertEqual(result["cells"][1]["parity"]["candidate_brett"]["equal"], 1)

    def test_exhaustive_ledger_and_privacy_default(self):
        with tempfile.TemporaryDirectory() as d:
            a, b = Path(d)/"a", Path(d)/"b"
            a.write_bytes(b"".join(f"{i}\t:e2e4\n".encode() for i in range(1, 277)) +
                          b"277\t!error:00\n278\t:e2e4\n")
            b.write_bytes(b"".join(f"{i}\t:d2d4\n".encode() for i in range(1, 277)) +
                          b"277\t!error:00\n279\t:e2e4\n")
            r = compare(a, b, "tree", True)
            self.assertEqual(r["different"], 276)
            self.assertEqual(len(r["discrepancy_ledger"]), 279)
            self.assertEqual(r["both_errors"], 1)
            self.assertEqual(r["left_only"], 1)
            self.assertEqual(r["right_only"], 1)
            self.assertEqual(len(r["mismatch_examples"]), 16)
            private = compare(a, b, "tree")
            self.assertNotIn("discrepancy_ledger", private)
            self.assertNotIn("mismatch_examples", private)


if __name__ == "__main__":
    unittest.main()
