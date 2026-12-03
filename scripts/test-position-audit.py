import importlib.util
import io
import json
from pathlib import Path
import tempfile
import unittest

spec = importlib.util.spec_from_file_location("audit", Path(__file__).with_name("position-audit.py"))
audit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(audit)

class AuditTests(unittest.TestCase):
    def test_all_differences(self):
        missing, extra = io.StringIO(), io.StringIO()
        self.assertEqual(audit.diff(["1", "3", "5"], ["2", "3", "4"], 5, missing, extra),
                         dict(actual=3, reference=3, missing=2, extra=2))
        self.assertEqual(missing.getvalue(), "2\n4\n")
        self.assertEqual(extra.getvalue(), "1\n5\n")

    def test_bad_id_streams(self):
        for lines in (["0"], ["1", "1"], ["2", "1"], ["6"]):
            with self.assertRaises(ValueError):
                audit.diff(lines, [], 5, io.StringIO(), io.StringIO())

    def test_controlled_fixture(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "fixture"
            audit.fixture(out)
            expected = json.loads((out / "expected.json").read_text())
            def matches(name, tag, key="matches"):
                return "CBV-audit-" + tag in expected[name][key]
            self.assertTrue(matches("mirror-switch", "mirror-switch"))
            self.assertFalse(matches("mirror-switch", "mirror-switch", "fixed_orientation_matches"))
            self.assertFalse(matches("bounded-last2", "custom-white3"))
            self.assertTrue(matches("relative-last2", "custom-white3"))
            self.assertTrue(matches("relative-last2", "custom-black3"))
            self.assertTrue(matches("relative-last2", "custom-black10"))
            self.assertTrue(matches("fen-exact3", "custom-white3"))
            self.assertFalse(matches("variation", "variation-only"))
            self.assertTrue(matches("variation-incl", "variation-only"))
            self.assertFalse(matches("length2", "bishop-end"))
            self.assertTrue(matches("length3", "bishop-stays"))
            self.assertTrue(matches("ep", "ep"))
            self.assertTrue(matches("promotion", "promotion-n"))
            self.assertFalse(matches("promotion", "promotion-q"))
            self.assertTrue(matches("pe2-last1", "empty"))
            self.assertTrue(matches("joker", "joker-pawn"))
            chess = audit.chess_module()
            with (out / "controlled.pgn").open() as f:
                games = []
                while (game := chess.pgn.read_game(f)) is not None:
                    games.append(game)
            self.assertEqual(len(games), 15)
            for name, case in expected.items():
                self.assertEqual([g.headers["Event"] for g in games if audit.evaluate(g, audit.compile_query(case["args"]))["match"]], case["matches"], name)

    def test_classification(self):
        row = {"metadata": {"kind":"Game","deleted":False},
               "candidate":{"complete":True,"matches":0,"failed":0},
               "cbvault_export_replay":{"match":True}}
        self.assertEqual(audit.classify(row, "missing"), "independent-export-required")
        row["chessbase_export_replay"] = {"match":True}
        self.assertEqual(audit.classify(row, "missing"), "source-identity-review-required")
        row["export_comparison"] = {"identity": "plausible", "mainline_equal": True}
        self.assertEqual(audit.classify(row, "missing"), "candidate-fragment-matcher-or-eligibility-discrepancy")
        row["cbvault_export_replay"] = {"match":False}
        self.assertEqual(audit.classify(row, "missing"), "oracle-inconsistent-for-equal-mainlines")
        row["export_comparison"]["mainline_equal"] = False
        self.assertEqual(audit.classify(row, "missing"), "decoded-position-or-source-mapping-discrepancy")
        row["chessbase_export_replay"] = {"match":False}
        # Even when membership agrees with the candidate, differing decoded
        # mainlines must not be classified as a ChessBase search discrepancy.
        self.assertEqual(audit.classify(row, "missing"), "decoded-position-or-source-mapping-discrepancy")
        row["export_comparison"]["mainline_equal"] = True
        self.assertEqual(audit.classify(row, "missing"), "chessbase-search-semantics-or-index-discrepancy")
        row["candidate"]["failed"] = 1
        self.assertEqual(audit.classify(row, "missing"), "candidate-replay-failure")
        row["metadata"]["kind"] = "Analysis"
        self.assertEqual(audit.classify(row, "missing"), "record-kind-policy:Analysis")

    def test_export_comparison(self):
        header = '[Event "Test"]\n[White "Alpha"]\n[Black "Beta"]\n[Date "2026.01.01"]\n\n'
        def game(line, tags=header):
            return audit.read_one_pgn(tags + line + " *")
        a = game("1. e4 e5 2. Nf3")
        same = game("1. e4 {comment} e5 (1... c5) 2. Nf3")
        r = audit.compare_pgns(a, same)
        self.assertEqual(r["identity"], "plausible")
        self.assertTrue(r["mainline_equal"])
        self.assertEqual(r["candidate_plies"], 3)
        r = audit.compare_pgns(a, game("1. e4 c5 2. Nf3"))
        self.assertEqual(r["first_divergence"]["kind"], "board-state")
        self.assertEqual(r["first_divergence"]["reference"]["ply"], 2)
        r = audit.compare_pgns(a, game("1. e4 e5"))
        self.assertEqual(r["first_divergence"]["kind"], "mainline-length")
        self.assertIsNone(r["first_divergence"]["reference"])
        r = audit.compare_pgns(a, game("1. e4 e5 2. Nf3", header.replace("Beta", "Other")))
        self.assertEqual(r["identity"], "tag-conflict")
        self.assertTrue(r["mainline_equal"])
        self.assertEqual(r["conflicting_tags"], ["Black"])
        r = audit.compare_pgns(game("1. e4", ""), game("1. e4", ""))
        self.assertEqual(r["identity"], "insufficient-tags")
        fen1 = '[SetUp "1"]\n[FEN "4k3/8/8/8/8/8/4P3/4K3 w - - 0 1"]\n'
        fen2 = fen1.replace("0 1", "0 10")
        x = audit.read_one_pgn(fen1 + header + "1. e4 *")
        y = audit.read_one_pgn(fen2 + header + "10. e4 *")
        r = audit.compare_pgns(x, y)
        self.assertEqual(r["first_divergence"]["kind"], "move-counters")
        self.assertEqual(r["first_divergence"]["reference"]["ply"], 0)

    def test_unknown_options_rejected(self):
        for args in (["--elo", "2200-"], ["--look-for", "Pe2", "--last-move", "0"],
                     ["--look-for", "Pe2 Pe2"], ["--look-for", "Pe2", "--mirror", "x"]):
            with self.assertRaises(ValueError):
                audit.compile_query(args)

if __name__ == "__main__":
    unittest.main()
