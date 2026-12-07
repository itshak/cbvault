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
    if os.name == "posix" and Path("/proc/self").exists() and Path("/usr/bin/time").is_file():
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

def parse_tree(value):
    """Validate canonical branch paths independently of either worker."""
    lines = {}
    for row in value.split(b";"):
        path, moves = row.split(b":", 1)
        key = tuple(int(n) for n in path.split(b".")) if path else ()
        if len(key) % 2 or any(n < 0 for n in key) or key in lines:
            raise ValueError("invalid or duplicate branch path")
        lines[key] = tuple(moves.split(b",")) if moves else ()
        if any(not m for m in lines[key]):
            raise ValueError("empty move token")
    if () not in lines:
        raise ValueError("missing mainline")
    for key in lines:
        if not key:
            continue
        parent, anchor, ordinal = key[:-2], key[-2], key[-1]
        if parent not in lines or anchor >= len(lines[parent]):
            raise ValueError("missing parent or out-of-range branch anchor")
        if ordinal and parent + (anchor, ordinal - 1) not in lines:
            raise ValueError("noncontiguous sibling ordinal")
    return lines

def discrepancy(slot, left, right, op):
    result = {"slot": slot, "disposition": "unresolved"}
    for label, value in (("left", left), ("right", right)):
        if value is not None:
            result[label + "_sha256"] = hashlib.sha256(value).hexdigest()
    if left is None or right is None:
        result["class"] = "right_only" if left is None else "left_only"
    elif left.startswith(b"!error:") or right.startswith(b"!error:"):
        result["class"] = ("both_errors" if left.startswith(b"!error:") and right.startswith(b"!error:")
                           else "left_error" if left.startswith(b"!error:") else "right_error")
    elif op in ("tree", "tree-parallel", "mainline"):
        trees = []
        for label, value in (("left", left), ("right", right)):
            try:
                trees.append(parse_tree(value))
            except ValueError:
                result["class"] = label + "_invalid_projection"
                return result
        l, r = trees
        result["class"] = ("mainline_moves" if l[()] != r[()] else
                           "branch_paths" if l.keys() != r.keys() else "branch_moves")
        result["left_only_paths"] = [list(k) for k in sorted(l.keys() - r.keys())]
        result["right_only_paths"] = [list(k) for k in sorted(r.keys() - l.keys())]
        result["different_move_paths"] = [list(k) for k in sorted(l.keys() & r.keys()) if l[k] != r[k]]
    else:
        result["class"] = "projection_difference"
    return result

def compare(a, b, op, public_ledger=False):
    left, right = iter(records(a)), iter(records(b))
    x, y = next(left, None), next(right, None)
    counts = Counter()
    examples = []
    ledger = []
    classes = Counter()
    def note(slot, l, r):
        entry = discrepancy(slot, l, r, op)
        classes[entry["class"]] += 1
        if len(examples) < 16:
            examples.append({k: v for k, v in entry.items() if k in
                             ("slot", "left_sha256", "right_sha256")})
        if public_ledger:
            ledger.append(entry)
    fields = ["white", "black", "event", "site", "annotator", "source", "date", "result", "white_elo", "black_elo"]
    while x is not None or y is not None:
        if y is None or (x is not None and x[0] < y[0]):
            counts["left_only"] += 1
            note(x[0], x[1], None)
            x = next(left, None)
            continue
        if x is None or y[0] < x[0]:
            counts["right_only"] += 1
            note(y[0], None, y[1])
            y = next(right, None)
            continue
        counts["matched_slots"] += 1
        lx, ry = x[1], y[1]
        le, re = lx.startswith(b"!error:"), ry.startswith(b"!error:")
        if le or re:
            counts["both_errors" if le and re else "left_error" if le else "right_error"] += 1
            note(x[0], lx, ry)
        elif lx == ry:
            counts["equal"] += 1
        else:
            counts["different"] += 1
            note(x[0], lx, ry)
            if op == "headers":
                ls, rs = lx.split(b"\t"), ry.split(b"\t")
                if len(ls) != len(fields) or len(rs) != len(fields):
                    raise ValueError("invalid header projection")
                for field, l, r in zip(fields, ls, rs):
                    if l != r:
                        counts["field_" + field] += 1
        x, y = next(left, None), next(right, None)
    result = dict(counts)
    if classes:
        result["mismatch_classes"] = dict(classes)
    if public_ledger and examples:
        result["mismatch_examples"] = examples
    if public_ledger:
        result["discrepancy_ledger"] = ledger
    return result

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
    p.add_argument("--public-ledger", action="store_true", help="retain every mismatch slot and structural path; licensed public fixtures only")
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
    failed = False
    with tempfile.TemporaryDirectory(prefix="brett-qualification-") as tmp:
        tmp = Path(tmp)
        for op in a.ops:
            initial_parity = None
            try:
                samples = {k: [] for k in arms}
                paths = {k: tmp / (k + ".rows") for k in arms}
                for k in arms:
                    samples[k].append(run(arms[k], db, op, a.limit, paths[k]))
                parity = {"baseline_candidate":compare(paths["A"],paths["B"],op,a.public_ledger),
                          "candidate_brett":compare(paths["B"],paths["R"],op,a.public_ledger)}
                initial_parity = parity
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
                print(op, {k: {n: v for n, v in p.items() if n != "discrepancy_ledger"} for k,p in parity.items()}, flush=True)
            except (subprocess.CalledProcessError, ValueError) as exc:
                failed = True
                cell = dict(operation=op, status="failed", error_type=type(exc).__name__)
                if initial_parity is not None:
                    cell["parity"] = initial_parity
                if isinstance(exc, subprocess.CalledProcessError):
                    cell["exit_code"] = exc.returncode
                    if a.public_ledger:
                        cell["stderr"] = (exc.stderr or b"").decode("utf-8", "replace")[-12000:]
                elif a.public_ledger:
                    cell["error"] = str(exc)
                report["cells"].append(cell)
                print(op, "failed", cell["error_type"], flush=True)
    after = {x.name:digest(x) for x in sorted(db.parent.glob(db.stem + ".*")) if x.is_file()}
    if after != before:
        raise ValueError("source companion set or content changed")
    report["source_unchanged"] = True
    report["all_operations_completed"] = not failed
    a.report.parent.mkdir(parents=True, exist_ok=True)
    a.report.write_text(json.dumps(report, indent=2) + "\n")
    if failed:
        raise SystemExit(1)

if __name__ == "__main__":
    main()
