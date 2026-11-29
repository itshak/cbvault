#!/usr/bin/env python3
"""Tune existing verifier flags without modifying its scheduler."""
import json
import pathlib
import runpy
import statistics
import sys

tier, root, exe, report = sys.argv[1:]
here = pathlib.Path(__file__).parent
checked = runpy.run_path(str(here / "native-bench.py"))["checked_json"]
m = json.loads((here / "native-manifest.json").read_text())["tiers"][tier]
rows = []
batches = [512, 2048, 8192, 16384, 32768]
for fmt in ("cbh", "2cbh"):
    db = pathlib.Path(root) / (m["stem"] + "." + fmt)
    signature = None
    for mapped in (True, False):
        for threads in (1, 4):
            samples = {b: [] for b in batches}
            for rep in range(-1, 3):
                for batch in batches if rep % 2 == 0 else batches[::-1]:
                    args = [exe, "verify", db, "--threads", threads,
                            "--batch-size", batch, "--json"]
                    if not mapped:
                        args.append("--no-mmap")
                    result, elapsed = checked(args)
                    assert result["games"] == m["games"]
                    assert result["failed"] == 0
                    assert result["all_plies"] == m["all_plies"]
                    assert result["main_line_plies"] == m["mainline_plies"]
                    sig = {k: v for k, v in result.items() if k not in
                           ("seconds", "records_per_second", "plies_per_second", "peak_rss_kib")}
                    if signature is None:
                        signature = sig
                    assert sig == signature, (fmt, mapped, threads, batch, sig)
                    if rep >= 0:
                        samples[batch].append(dict(seconds=elapsed, rss_kib=result["peak_rss_kib"]))
            summary = {b: {k: statistics.median(s[k] for s in ss) for k in
                           ("seconds", "rss_kib")} for b, ss in samples.items()}
            for values in summary.values():
                values["speedup"] = summary[8192]["seconds"] / values["seconds"]
            row = dict(format=fmt, mapped=mapped, threads=threads, summary=summary,
                       signature=signature, samples=samples)
            rows.append(row)
            pathlib.Path(report).write_text(json.dumps(dict(tier=tier, rows=rows), indent=2))
            print(json.dumps({k:v for k,v in row.items() if k!="samples"}), flush=True)
