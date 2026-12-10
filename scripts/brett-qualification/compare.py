#!/usr/bin/env python3
"""Compare native worker records and repeat timings on one read-only database.

No record contents or private filenames are included in the report. Raw worker
output is held in a temporary directory and discarded. Never invoke this on
private data in public CI; the workflow accepts only its pinned public corpus.
"""
import argparse
import hashlib
import json
import os
import random
import statistics
import subprocess
import tempfile
import time
from collections import Counter
from pathlib import Path

def digest(path):
    with open(path, "rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()

def run(exe, db, op, limit, out):
    t = time.perf_counter_ns()
    rss = out.with_suffix(".rss")
    cmd = [str(exe), str(db), op, str(limit)]
    if os.name == "posix" and Path("/proc/self").exists():
        cmd = ["/usr/bin/time", "-f", "%M", "-o", str(rss)] + cmd
    with out.open("wb") as f:
        proc = subprocess.run(cmd, stdout=f, stderr=subprocess.PIPE, check=True)
    elapsed = time.perf_counter_ns() - t
    metrics = [line.split("\t") for line in proc.stderr.decode("utf-8", "replace").splitlines() if line.startswith("METRICS\t")]
    if len(metrics) != 1:
        raise ValueError("worker did not report exactly one metrics record")
    _, open_ns, op_ns, count = metrics[0]
    return dict(open_ns=int(open_ns), operation_ns=int(op_ns), wall_ns=elapsed,
                records=int(count), rss_kib=int(rss.read_text()) if rss.exists() else None,
                sha256=digest(out))

def records(path):
    previous = 0
    with path.open("rb") as f:
        for line in f:
            key, value = line.rstrip(b"\n").split(b"\t", 1)
            key = int(key)
            if key <= previous:
                raise ValueError("duplicate or unordered slot")
            previous = key
            yield key, value

def compare(a, b, op):
    left, right = iter(records(a)), iter(records(b))
    x, y = next(left, None), next(right, None)
    counts = Counter()
    examples = []
    fields = ["white", "black", "event", "site", "annotator", "source", "date", "result", "white_elo", "black_elo"]
    while x is not None or y is not None:
        if y is None or (x is not None and x[0] < y[0]):
            counts["left_only"] += 1
            x = next(left, None)
            continue
        if x is None or y[0] < x[0]:
            counts["right_only"] += 1
            y = next(right, None)
            continue
        counts["matched_slots"] += 1
        lx, ry = x[1], y[1]
        le, re = lx.startswith(b"!error:"), ry.startswith(b"!error:")
        if le or re:
            counts["both_errors" if le and re else "left_error" if le else "right_error"] += 1
        elif lx == ry:
            counts["equal"] += 1
        else:
            counts["different"] += 1
            if len(examples) < 16:
                examples.append({"slot": x[0], "left_sha256": hashlib.sha256(lx).hexdigest(),
                                 "right_sha256": hashlib.sha256(ry).hexdigest()})
            if op == "headers":
                ls, rs = lx.split(b"\t"), ry.split(b"\t")
                if len(ls) != len(fields) or len(rs) != len(fields):
                    raise ValueError("invalid header projection")
                for field, l, r in zip(fields, ls, rs):
                    if l != r:
                        counts["field_" + field] += 1
        x, y = next(left, None), next(right, None)
    return dict(counts, mismatch_examples=examples) if examples else dict(counts)

def bootstrap(ratios, rng):
    r = sorted(statistics.median(rng.choices(ratios, k=len(ratios))) for _ in range(3000))
    return [r[75], r[2925]]

def main():
    p = argparse.ArgumentParser()
    p.add_argument("--database", required=True, type=Path)
    for arm in ("baseline", "candidate", "brett"):
        p.add_argument("--" + arm, required=True, type=Path)
    p.add_argument("--limit", type=int, required=True, help="maximum physical slot, not count of selected games")
    p.add_argument("--repetitions", type=int, default=30)
    p.add_argument("--ops", nargs="+", choices=["startup", "headers", "mainline", "tree", "tree-parallel", "search-e4"], default=["startup", "headers", "mainline", "tree", "tree-parallel", "search-e4"])
    p.add_argument("--report", required=True, type=Path)
    a = p.parse_args()
    assert a.limit > 0 and a.repetitions >= 5
    db = a.database.resolve()
    # All companions at the exact input stem, including auxiliary/derived ones.
    members = sorted(x for x in db.parent.glob(db.stem + ".*") if x.is_file())
    before = {x.name: digest(x) for x in members}
    if db.name not in before:
        raise ValueError("missing input database")
    arms = {"A": a.baseline.resolve(), "A2": a.baseline.resolve(), "B": a.candidate.resolve(), "R": a.brett.resolve()}
    rng = random.Random(72803)
    report = dict(limit=a.limit, repetitions=a.repetitions, member_hashes=sorted(before.values()),
                  executables={k:digest(v) for k,v in arms.items()}, cells=[])
    with tempfile.TemporaryDirectory(prefix="brett-qualification-") as tmp:
        tmp = Path(tmp)
        for op in a.ops:
            samples = {k: [] for k in arms}
            paths = {k: tmp / (k + ".rows") for k in arms}
            for k in arms:
                samples[k].append(run(arms[k], db, op, a.limit, paths[k]))
            parity = {"baseline_candidate":compare(paths["A"],paths["B"],op),
                      "candidate_brett":compare(paths["B"],paths["R"],op)}
            reference = {k:v[0]["sha256"] for k,v in samples.items()}
            samples = {k: [] for k in arms}
            for _ in range(a.repetitions):
                order = list(arms)
                rng.shuffle(order)
                for k in order:
                    result = run(arms[k], db, op, a.limit, paths[k])
                    if result["sha256"] != reference[k]:
                        raise ValueError(f"unstable {op} output for {k}")
                    samples[k].append(result)
            stats = {}
            for metric in ("open_ns","operation_ns","wall_ns","rss_kib"):
                stats[metric] = {}
                for k, rows in samples.items():
                    vals = [v[metric] for v in rows]
                    if None in vals: continue
                    base = [v[metric] for v in samples["A"]]
                    ratios = [y/max(x,1) for x,y in zip(base,vals)]
                    sorted_vals = sorted(vals)
                    stats[metric][k] = dict(median=statistics.median(vals), p95=sorted_vals[min(len(vals)-1, int(len(vals)*.95))],
                                          paired_ratio=statistics.median(ratios), ci95=bootstrap(ratios,rng))
            report["cells"].append(dict(operation=op,parity=parity,stats=stats,samples=samples))
            a.report.parent.mkdir(parents=True, exist_ok=True)
            a.report.write_text(json.dumps(report, indent=2) + "\n")
            print(op, parity, flush=True)
    after = {x.name:digest(x) for x in sorted(db.parent.glob(db.stem + ".*")) if x.is_file()}
    if after != before:
        raise ValueError("source companion set or content changed")
    report["source_unchanged"] = True
    a.report.parent.mkdir(parents=True, exist_ok=True)
    a.report.write_text(json.dumps(report, indent=2) + "\n")

if __name__ == "__main__":
    main()
