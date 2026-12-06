#!/usr/bin/env python3
"""Pinned public corpus: paired material timings and strict ordered membership."""
import argparse
import json
from pathlib import Path
import statistics
import runpy

_position = runpy.run_path(str(Path(__file__).with_name("position-bench.py")))
run, POSITION_CASES = _position["run"], _position["CASES"]

MATERIAL = {
    "rook": ["--white-material", "Q0 R1 M0", "--black-material", "Q0 R1 M0"],
    "pawn_end": ["--white-material", "Q0 R0 M0", "--black-material", "Q0 R0 M0"],
    "backward": ["--white-material", "Q0 R0 M0", "--black-material", "Q0 R0 M0",
                 "--white-pawns", "backward", "--material-flags", "ignore-colours"],
    "passed": ["--white-pawns", "passed,!doubled", "--material-length", "3"],
    "difference": ["--white-material", "R2", "--black-material", "R-1 P1",
                   "--material-flags", "difference,ignore-colours"],
    "total": ["--white-material", "Q0 T4", "--material-flags", "total"],
    "combined": ["--look-for", "Nf3", "--white-material", "Q0 R1 M0",
                 "--black-material", "Q0 R1 M0"],
    "early": ["--white-material", "P7", "--material-last", "1"],
    "symmetry": ["--material-flags", "symmetric,both-wings", "--material-length", "5"],
}

def signature(row):
    return tuple(row[k] for k in ("matches", "ids_sha256", "records", "replayed", "failed"))

def main():
    p = argparse.ArgumentParser(description=__doc__)
    for flag in ("candidate", "baseline", "contributor", "fixtures", "report"):
        p.add_argument("--" + flag, type=Path, required=True)
    p.add_argument("--corrected", type=Path, help="Previously qualified corrected implementation")
    p.add_argument("--tier", choices=["smoke", "rich", "standard"], required=True)
    p.add_argument("--repetitions", type=int, default=5)
    p.add_argument("--scale-screen", action="store_true",
                   help="Bound the million-game screen to mapped I/O, four workers and representative workloads")
    a = p.parse_args()
    manifest = json.loads(Path(__file__).with_name("native-manifest.json").read_text())["tiers"][a.tier]
    cases = {**{"position_" + k: v for k, v in POSITION_CASES.items()},
             "metadata": ["--elo", "2200-", "--elo-mode", "both"],
             "ending": ["--result", "mate"],
             **{"material_" + k: v for k, v in MATERIAL.items()}}
    if a.scale_screen:
        names = ("position_rare", "position_window", "metadata", "ending", "material_rook",
                 "material_backward", "material_passed", "material_difference", "material_total", "material_combined")
        cases = {name: cases[name] for name in names}
    report = {"tier": a.tier, "archive_sha256": manifest["sha256"], "scale_screen": a.scale_screen,
              "passed": False, "rows": []}
    cross = {}
    try:
        for ext in ("cbh", "2cbh"):
            db = a.fixtures / (manifest["stem"] + "." + ext)
            records = manifest["slots"][ext] - (ext == "2cbh")
            for name, args in cases.items():
                expected = {}
                for mode in (("mapped",) if a.scale_screen else ("mapped", "positioned")):
                    for threads in ((4,) if a.scale_screen else (1, 4)):
                        arms = {"candidate": a.candidate, "contributor": a.contributor}
                        if a.corrected is not None:
                            arms["corrected"] = a.corrected
                        if not name.startswith("material_"):
                            arms["baseline"] = a.baseline
                        timings = {k: [] for k in arms}
                        for rep in range(-1, a.repetitions):
                            order = list(arms)
                            if rep % 2 == 0:
                                order.reverse()
                            for arm in order:
                                row = run(arms[arm], db, args, threads, mode, records)
                                sig = signature(row)
                                if arm in expected and sig != expected[arm]:
                                    raise ValueError(f"nondeterministic {ext} {name} {arm}: {sig}")
                                expected[arm] = sig
                                if rep >= 0:
                                    timings[arm].append(row["seconds"])
                        candidate = expected["candidate"]
                        for arm, sig in expected.items():
                            if name == "material_backward" and arm == "contributor":
                                # Fixed bug intentionally changes membership; exact delta
                                # requires independent adjudication, not a relaxed parity gate.
                                continue
                            if arm == "corrected" and sig != candidate:
                                raise ValueError(f"corrected revision diagnostics mismatch {ext} {name}: {sig}")
                            if sig[:2] != candidate[:2]:
                                raise ValueError(f"membership mismatch {ext} {name} {arm}: {sig}")
                        row = dict(format=ext, case=name, mode=mode, threads=threads,
                                   signatures=expected.copy(), samples=timings,
                                   medians={k: statistics.median(v) for k, v in timings.items()})
                        report["rows"].append(row)
                        print(json.dumps(row), flush=True)
                if name in cross and cross[name] != expected["candidate"][:2]:
                    raise ValueError(f"cross-format membership mismatch {name}")
                cross[name] = expected["candidate"][:2]
        report["passed"] = True
    finally:
        a.report.parent.mkdir(parents=True, exist_ok=True)
        a.report.write_text(json.dumps(report, indent=2) + "\n")

if __name__ == "__main__":
    main()
