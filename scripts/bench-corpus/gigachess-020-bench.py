#!/usr/bin/env python3
"""Exact pre-upgrade versus post-upgrade paired measurements."""
import hashlib
import json
import os
import pathlib
import runpy
import statistics
import sys
import tempfile

tier, root, base, head, report = sys.argv[1:]
here = pathlib.Path(__file__).parent
checked = runpy.run_path(str(here / "native-bench.py"))["checked_json"]
m = json.loads((here / "native-manifest.json").read_text())["tiers"][tier]
rows = []
reps = int(os.environ.get("CBVAULT_BENCH_REPETITIONS", "3"))
assert reps >= 3
with tempfile.TemporaryDirectory() as tmp:
    out = pathlib.Path(tmp) / "out.pgn"
    for fmt in ("cbh", "2cbh"):
        db = pathlib.Path(root) / (m["stem"] + "." + fmt)
        for mapped in (True, False):
            os.environ.pop("CBVAULT_NO_MMAP", None)
            os.environ.pop("CBVAULT_MMAP", None)
            if not mapped:
                os.environ["CBVAULT_NO_MMAP"] = "1"
            for threads in (1, 4):
                ops = ["verify", "stream-keys", "position-e4", "pgn"]
                if threads == 1:
                    ops += ["random-moves", "random-pgn", "random-pgn-noann"]
                for workload in ops:
                    samples = {"base": [], "head": []}
                    signature = None
                    for rep in range(-1, reps):
                        order = [("base", base), ("head", head)]
                        if rep % 2:
                            order.reverse()
                        for rev, exe in order:
                            if workload == "pgn":
                                args = [exe, "pgn", db, out, "--threads", threads, "--json"]
                                if not mapped:
                                    args.append("--no-mmap")
                                result, elapsed = checked(args, stderr=True)
                                assert result["games"] == m["games"] and result["failures"] == 0
                                with out.open("rb") as f:
                                    sig = hashlib.file_digest(f, "sha256").hexdigest()
                                out.unlink()
                            elif workload == "verify":
                                args = [exe, "verify", db, "--threads", threads, "--json"]
                                if not mapped:
                                    args.append("--no-mmap")
                                result, elapsed = checked(args)
                                assert result["games"] == m["games"] and result["failed"] == 0
                                assert result["all_plies"] == m["all_plies"]
                                assert result["main_line_plies"] == m["mainline_plies"]
                                sig = {k: v for k, v in result.items() if k not in
                                       ("seconds", "records_per_second", "plies_per_second", "peak_rss_kib")}
                            else:
                                worker = pathlib.Path(exe).parent / "examples/native_workload"
                                result, elapsed = checked([worker, db, m["games"], workload, threads])
                                sig = [result[k] for k in ("count", "units", "fingerprint")]
                                if workload == "stream-keys":
                                    assert result["count"] == m["games"]
                                    assert result["units"] == m["mainline_plies"]
                                elif workload.startswith("random-"):
                                    assert result["count"] == 2048
                            if signature is None:
                                signature = sig
                            assert sig == signature, (fmt, mapped, threads, workload, rev, sig, signature)
                            if rep >= 0:
                                samples[rev].append(dict(seconds=elapsed, rss_kib=result["peak_rss_kib"]))
                    summary = {}
                    for rev, values in samples.items():
                        rss = [v["rss_kib"] for v in values if v["rss_kib"] is not None]
                        summary[rev] = dict(seconds=statistics.median(v["seconds"] for v in values),
                                            rss_kib=statistics.median(rss) if rss else None)
                    row = dict(format=fmt, mapped=mapped, threads=threads, workload=workload,
                               summary=summary, speedup=summary["base"]["seconds"]/summary["head"]["seconds"],
                               signature=signature, samples=samples)
                    rows.append(row)
                    pathlib.Path(report).write_text(json.dumps(dict(tier=tier, rows=rows), indent=2))
                    print(json.dumps({k: v for k, v in row.items() if k != "samples"}), flush=True)
