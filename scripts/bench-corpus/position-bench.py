#!/usr/bin/env python3
"""Public native-corpus position diagnostics; timings are observations, not gates.
No proprietary fixtures. Compare exact ordered IDs across execution modes and
worker counts within each generation, and exact ordered IDs between equivalent corpora.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import statistics
import subprocess

CASES = {
    "start": ["--look-for", "Pe2", "--last-move", "1"],
    "rare": ["--look-for", "Bh7"],
    "window": ["--look-for", "Kg1", "--first-move", "10", "--last-move", "20"],
    "mirrors_length": ["--look-for", "Bh7", "--or", "Nf5 Ng5", "--exclude", "pg6",
                       "--mirror", "hv", "--length", "2"],
    "combined": ["--look-for", "Nf3", "--elo", "2200-", "--elo-mode", "both"],
    "ending": ["--look-for", "Pe2", "--result", "mate"],
}


def run(cli, db, args, threads, mode, slots):
    cmd = [str(cli), "search", str(db), *args, "--threads", str(threads),
           "--ids-only", "--limit", "0", "--json"]
    if mode == "positioned":
        cmd += ["--no-mmap"]
    env = dict(os.environ)
    env.pop("CBVAULT_NO_MMAP", None)
    env.pop("CBVAULT_MMAP", None)
    result = subprocess.run(cmd, capture_output=True, text=True, check=True, env=env)
    stats = json.loads(result.stdout)
    ids = stats.pop("ids")
    if (not stats["complete"] or stats["failed"] != 0 or stats["records"] != slots
            or stats["matches"] != len(ids) or any(not 0 < i <= slots for i in ids)
            or any(a >= b for a, b in zip(ids, ids[1:]))):
        raise ValueError(f"invalid corpus query result: {db.name}: {args}: {stats}")
    stats["ids_sha256"] = hashlib.sha256(
        b"".join(i.to_bytes(4, "little") for i in ids)).hexdigest()
    return stats


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--cli", type=Path, required=True)
    p.add_argument("--reference-cli", type=Path, help="Optional contributor revision supporting compatible queries")
    p.add_argument("--fixtures", type=Path, required=True)
    p.add_argument("--tier", choices=["smoke", "extreme"], required=True)
    p.add_argument("--report", type=Path, required=True)
    p.add_argument("--repetitions", type=int, default=3)
    a = p.parse_args()
    if a.repetitions < 1:
        p.error("repetitions must be positive")
    manifest = json.loads(Path(__file__).with_name("native-manifest.json").read_text())["tiers"][a.tier]
    report = {"tier": a.tier, "archive_sha256": manifest["sha256"], "private_gold": "NOT RUN",
              "passed": False, "cases": []}
    memberships = {}
    try:
        for ext in ("cbh", "2cbh"):
            db = a.fixtures / (manifest["stem"] + "." + ext)
            # The 2CBH native manifest counts slot 0 (the file header).
            # Search uses one-based game IDs and excludes that physical slot.
            records = manifest["slots"][ext] - (ext == "2cbh")
            for name, args in CASES.items():
                expected = None
                for mode in ("mapped", "positioned"):
                    for threads in (1, 4):
                        executables = {"candidate": a.cli.resolve()}
                        if a.reference_cli and "--move-numbering" not in args and "--records" not in args and "--include-variations" not in args:
                            executables["contributor"] = a.reference_cli.resolve()
                        samples = {side: [] for side in executables}
                        contrib_sig = None
                        for rep in range(-1, a.repetitions):
                            order = list(executables)
                            if rep % 2 == 0:
                                order.reverse()
                            for side in order:
                                stats = run(executables[side], db, args, threads, mode, records)
                                signature = (stats["matches"], stats["ids_sha256"], stats["replayed"], stats["failed"])
                                if side == "candidate":
                                    if expected is None:
                                        expected = signature
                                    if signature != expected:
                                        raise ValueError(f"membership or replay diagnostics differ: {side}/{ext}/{name}/{mode}/{threads}: {signature} != {expected}")
                                else:
                                    if contrib_sig is None:
                                        contrib_sig = signature
                                    if signature != contrib_sig:
                                        raise ValueError(f"contributor nondeterministic: {ext}/{name}/{mode}/{threads}: {signature} != {contrib_sig}")
                                if rep >= 0:
                                    samples[side].append(stats["seconds"])
                        row = dict(format=ext, query=name, args=args, mode=mode, threads=threads,
                                   matches=expected[0], ids_sha256=expected[1], replayed=expected[2],
                                   failed=expected[3], median_seconds=statistics.median(samples["candidate"]),
                                   seconds=samples["candidate"])
                        if "contributor" in samples:
                            row["contributor_matches"] = contrib_sig[0]
                            row["contributor_membership_equal"] = (contrib_sig[:2] == expected[:2])
                            row["contributor_seconds"] = samples["contributor"]
                            row["contributor_median_seconds"] = statistics.median(samples["contributor"])
                            row["candidate_speedup"] = row["contributor_median_seconds"] / max(row["median_seconds"], 1e-9)
                        report["cases"].append(row)
                        print(json.dumps(row), flush=True)
                membership = expected[:2]
                if name in memberships and memberships[name] != membership:
                    raise ValueError(f"cross-generation ordered membership differs: {name}")
                memberships[name] = membership
        report["passed"] = True
    finally:
        a.report.parent.mkdir(parents=True, exist_ok=True)
        a.report.write_text(json.dumps(report, indent=2) + "\n")


if __name__ == "__main__":
    main()
