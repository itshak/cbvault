#!/usr/bin/env python3
"""Generated-only negative controls for the private membership checker."""
import importlib.util
import json
import pathlib
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

SPEC = importlib.util.spec_from_file_location(
    "private_acceptance", pathlib.Path(__file__).with_name("query-private-acceptance.py"))
gate = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(gate)


class ManifestTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = pathlib.Path(self.temp.name).resolve()

    def dataset(self, ext=".cbh"):
        mandatory, _ = gate.MEMBERS[ext]
        members = []
        for suffix in sorted(mandatory):
            path = self.root / ("Test.DB" + suffix)
            path.write_bytes(suffix.encode())
            members.append(dict(path=str(path), sha256=gate.sha256(path)))
        return dict(db=str(self.root / ("Test.DB" + ext)), role="classic" if ext == ".cbh" else "native",
                    members=members)

    def test_valid_and_changed_member(self):
        for ext in (".cbh", ".2cbh"):
            with self.subTest(ext=ext):
                d = self.dataset(ext)
                gate.validate_members(d)
                pathlib.Path(d["members"][0]["path"]).write_bytes(b"changed")
                with self.assertRaises(ValueError):
                    gate.validate_members(d)

    def test_wrong_stem_same_extension(self):
        d = self.dataset()
        item = next(x for x in d["members"] if x["path"].endswith(".cbp"))
        path = self.root / "Another.cbp"
        path.write_bytes(b"other database")
        item.update(path=str(path), sha256=gate.sha256(path))
        with self.assertRaises(ValueError):
            gate.validate_members(d)

    def test_missing_annotations_and_optional_offsets(self):
        d = self.dataset()
        d["members"] = [x for x in d["members"] if not x["path"].endswith(".cba")]
        with self.assertRaises(ValueError):
            gate.validate_members(d)
        d = self.dataset()
        path = self.root / "Test.DB.cbj"
        path.write_bytes(b"wide offsets")
        with self.assertRaises(ValueError):
            gate.validate_members(d)
        d["members"].append(dict(path=str(path), sha256=gate.sha256(path)))
        gate.validate_members(d)

    def test_native_optional_members(self):
        d = self.dataset(".2cbh")
        path = self.root / "Test.DB.2lgd"
        path.write_bytes(b"tournament tree")
        with self.assertRaises(ValueError):
            gate.validate_members(d)
        d["members"].append(dict(path=str(path), sha256=gate.sha256(path)))
        gate.validate_members(d)

    def test_duplicate_and_wrong_role(self):
        d = self.dataset()
        d["members"].append(d["members"][0])
        with self.assertRaises(ValueError):
            gate.validate_members(d)
        d = self.dataset()
        d["role"] = "native"
        with self.assertRaises(ValueError):
            gate.validate_members(d)

    def test_argument_injection(self):
        for args in (["--pgn", "out.pgn"], ["--white", "--threads", "4"], ["--white"], "--text", [1]):
            with self.subTest(args=args), self.assertRaises(ValueError):
                gate.validate_args(args)
        gate.validate_args(["--white", "Morphy", "--elo", "2700-"])
        gate.validate_args(["--look-for", "Bh7", "--or", "Nf5", "--exclude", "pg6", "--mirror", "hv",
                            "--first-move", "1", "--last-move", "40", "--length", "2",
                            "--move-numbering", "relative", "--records", "all", "--include-variations"])
        with self.assertRaises(ValueError):
            gate.validate_args(["--look-for", "--threads", "4"])

    def test_streaming_membership_counts(self):
        result = gate.compare_membership(["1", "3", "7", "9"], ["1", "2", "3", "8", "9"], 10, 1)
        self.assertEqual((result["count"], result["reference_count"]), (4, 5))
        self.assertEqual((result["missing"], result["extra"]), (2, 1))
        self.assertEqual((result["missing_sample"], result["extra_sample"]), ([2], [7]))
        self.assertTrue(result["ordered"])
        self.assertFalse(gate.compare_membership(["3", "1"], ["1", "3"], 10)["ordered"])
        self.assertFalse(gate.compare_membership(["1", "1"], ["1"], 10)["ordered"])
        self.assertFalse(gate.compare_membership(["11"], ["11"], 10)["ordered"])

    def test_exact_membership_and_diagnostics(self):
        ref = self.root / "ids.txt"
        ref.write_text("1\n3\n", encoding="utf-8")
        case = dict(name="test", args=[], ids_file=ref.name, ids_sha256=gate.sha256(ref),
                    expected_count=2, expected_failed=0)
        stats = dict(complete=True, matches=2, records=4, failed=0)
        popen = subprocess.Popen
        def trial(ids, overrides=None, code=0):
            payload = dict(stats, **(overrides or {}))
            source = "import sys;sys.stdout.write(" + repr(ids) + ");sys.stderr.write(" + repr(json.dumps(payload)) + ");sys.exit(" + str(code) + ")"
            def fake(command, **kwargs):
                return popen([sys.executable, "-c", source], **kwargs)
            with patch.object(gate.subprocess, "Popen", side_effect=fake):
                return gate.run_case(self.root / "unused", self.root / "db.cbh", case, self.root, 1, "mapped", 4)["passed"]
        self.assertTrue(trial("1\n3\n"))
        self.assertFalse(trial("1\n2\n"))
        self.assertFalse(trial("1\n"))
        self.assertFalse(trial("1\n3\n4\n"))
        self.assertFalse(trial("3\n1\n"))
        self.assertFalse(trial("1\n3\n", {"failed": 1}))
        self.assertFalse(trial("1\n3\n", {"complete": False}))
        self.assertFalse(trial("1\n3\n", {"records": 3}))
        self.assertFalse(trial("1\n3\n", code=1))
        ref.write_text("1\n4\n", encoding="utf-8")
        with self.assertRaises(ValueError):
            trial("1\n4\n")

    def test_gate_b_exact_discrepancy_identity_and_negative_controls(self):
        import hashlib
        # Reference has [1, 2, 3]; actual has [1, 3, 5] -> missing=[2], extra=[5].
        ref = self.root / "cb.ids"
        ref.write_text("1\n2\n3\n", encoding="utf-8")
        miss_sha = hashlib.sha256(b"2\n").hexdigest()
        extra_sha = hashlib.sha256(b"5\n").hexdigest()
        ev = self.root / "evidence.json"
        ev_entry = {
            "missing": 1,
            "extra": 1,
            "missing_sha256": miss_sha,
            "extra_sha256": extra_sha,
            "missing_categories": {"chessbase_extra_white_move_after_window": 1},
            "extra_categories": {"chessbase_omits_final_ply": 1},
            "disjoint_verified": True,
            "cbvault_defects": 0,
            "unexplained": 0,
        }
        ev.write_text(json.dumps({"case1": ev_entry}), encoding="utf-8")
        case = {
            "name": "case1",
            "args": ["--look-for", "Bc4"],
            "ids_file": ref.name,
            "ids_sha256": gate.sha256(ref),
            "expected_count": 3,
            "expected_failed": 0,
            "accountability": {
                "evidence_file": ev.name,
                "evidence_sha256": gate.sha256(ev),
                "expected_missing_accounted": 1,
                "expected_extra_accounted": 1,
                "missing_sha256": miss_sha,
                "extra_sha256": extra_sha,
                "missing_categories": {"chessbase_extra_white_move_after_window": 1},
                "extra_categories": {"chessbase_omits_final_ply": 1},
                "disjoint_verified": True,
                "cbvault_defects": 0,
                "unexplained": 0,
            },
        }
        popen = subprocess.Popen
        def run_with(actual_ids):
            n = len([x for x in actual_ids.splitlines() if x.strip()])
            payload = dict(complete=True, matches=n, records=6, failed=0)
            source = "import sys;sys.stdout.write(" + repr(actual_ids) + ");sys.stderr.write(" + repr(json.dumps(payload)) + ");sys.exit(0)"
            def fake(command, **kwargs):
                return popen([sys.executable, "-c", source], **kwargs)
            with patch.object(gate.subprocess, "Popen", side_effect=fake):
                return gate.run_case(self.root / "unused", self.root / "db.cbh", case, self.root, 1, "mapped", 6, "accountability")

        # Exact missing=[2], extra=[5] passes Gate B.
        self.assertTrue(run_with("1\n3\n5\n")["passed"])
        # Negative control 1: same missing/extra counts (1, 1), but extra ID swapped 5 -> 6!
        res_swap_extra = run_with("1\n3\n6\n")
        self.assertEqual((res_swap_extra["missing"], res_swap_extra["extra"]), (1, 1))
        self.assertFalse(res_swap_extra["passed"])
        # Negative control 2: same missing/extra counts (1, 1), but missing ID swapped 2 -> 3!
        res_swap_missing = run_with("1\n2\n5\n")
        self.assertEqual((res_swap_missing["missing"], res_swap_missing["extra"]), (1, 1))
        self.assertFalse(res_swap_missing["passed"])
        # Negative control 3: non-exhaustive categories (sum != missing) rejected.
        case["accountability"]["missing_categories"] = {"chessbase_extra_white_move_after_window": 0}
        ev_entry["missing_categories"] = {"chessbase_extra_white_move_after_window": 0}
        ev.write_text(json.dumps({"case1": ev_entry}), encoding="utf-8")
        case["accountability"]["evidence_sha256"] = gate.sha256(ev)
        self.assertFalse(run_with("1\n3\n5\n")["passed"])


if __name__ == "__main__":
    unittest.main()
