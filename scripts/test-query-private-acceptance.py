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


if __name__ == "__main__":
    unittest.main()
