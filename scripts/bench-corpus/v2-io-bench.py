#!/usr/bin/env python3
"""Pair native verification and PGN in both read modes and worker counts."""
import hashlib, json, pathlib, runpy, statistics, sys, tempfile
tier, root, base, head, report = sys.argv[1:]
here = pathlib.Path(__file__).parent
checked = runpy.run_path(str(here / "native-bench.py"))["checked_json"]
m = json.loads((here / "native-manifest.json").read_text())["tiers"][tier]
db = pathlib.Path(root) / (m["stem"] + ".2cbh")
rows = []
with tempfile.TemporaryDirectory() as tmp:
    out = pathlib.Path(tmp) / "out.pgn"
    for mapped in (True, False):
        for threads in (1, 4):
            for workload in ("verify", "pgn"):
                samples = {"base": [], "head": []}
                signature = None
                for rep in range(-1, 3):
                    order = [("base", base), ("head", head)]
                    if rep % 2:
                        order.reverse()
                    for rev, exe in order:
                        args = [exe, workload, db]
                        if workload == "pgn":
                            args.append(out)
                        args += ["--threads", str(threads), "--json"]
                        if not mapped:
                            args.append("--no-mmap")
                        result, elapsed = checked(args, stderr=workload == "pgn")
                        assert result["games"] == m["games"]
                        if workload == "verify":
                            assert result["failed"] == 0
                            assert result["all_plies"] == m["all_plies"]
                            assert result["main_line_plies"] == m["mainline_plies"]
                            sig = {k: v for k, v in result.items() if k not in
                                   ("seconds", "records_per_second", "plies_per_second", "peak_rss_kib")}
                        else:
                            assert result["failures"] == 0
                            with out.open("rb") as f:
                                digest = hashlib.file_digest(f, "sha256").hexdigest()
                            assert digest == m["export_sha256"]["2cbh"]
                            out.unlink()
                            sig = digest
                        if signature is None:
                            signature = sig
                        assert sig == signature
                        if rep >= 0:
                            samples[rev].append(dict(seconds=elapsed, rss_kib=result["peak_rss_kib"]))
                summary = {r: {k: statistics.median(s[k] for s in sample) for k in
                               ("seconds", "rss_kib")} for r, sample in samples.items()}
                row = dict(mapped=mapped, threads=threads, workload=workload, summary=summary,
                           speedup=summary["base"]["seconds"]/summary["head"]["seconds"], signature=signature)
                rows.append(row)
                pathlib.Path(report).write_text(json.dumps(dict(tier=tier, rows=rows), indent=2))
                print(json.dumps(row), flush=True)
