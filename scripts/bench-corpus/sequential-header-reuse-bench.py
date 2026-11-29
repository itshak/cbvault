#!/usr/bin/env python3
"""Paired sequential conversion header reuse with exact output checks."""
import json, os, pathlib, runpy, statistics, sys
tier, root, base, head, report = sys.argv[1:]
here = pathlib.Path(__file__).parent
checked = runpy.run_path(str(here / "native-bench.py"))["checked_json"]
m = json.loads((here / "native-manifest.json").read_text())["tiers"][tier]
rows = []
for fmt in ("cbh", "2cbh"):
    db = pathlib.Path(root) / (m["stem"] + "." + fmt)
    for mapped in (True, False):
        os.environ.pop("CBVAULT_NO_MMAP", None)
        os.environ.pop("CBVAULT_MMAP", None)
        if not mapped:
            os.environ["CBVAULT_NO_MMAP"] = "1"
        for threads in (1,):
            for workload in ("stream-keys", "stream-cancel"):
                samples = {"base": [], "head": []}
                signature = None
                for rep in range(-1, 3):
                    order = [("base", base), ("head", head)]
                    if rep % 2:
                        order.reverse()
                    for rev, exe in order:
                        result, elapsed = checked([exe, db, m["games"], workload, threads])
                        sig = [result[k] for k in ("count", "units", "fingerprint")]
                        if workload == "stream-keys":
                            assert result["count"] == m["games"]
                            assert result["units"] == m["mainline_plies"]
                        else:
                            assert result["count"] == 1024
                        if signature is None:
                            signature = sig
                        assert sig == signature, (mapped,threads,workload,rev,sig,signature)
                        if rep >= 0:
                            samples[rev].append(dict(seconds=elapsed,rss_kib=result["peak_rss_kib"], cancel_tail_ns=result["cancel_tail_ns"]))
                summary = {r:{k:statistics.median(s[k] for s in sample) for k in
                              ("seconds","rss_kib","cancel_tail_ns")} for r,sample in samples.items()}
                row = dict(format=fmt,mapped=mapped,threads=threads,workload=workload,summary=summary,
                           speedup=summary["base"]["seconds"]/summary["head"]["seconds"],
                           signature=signature,samples=samples)
                rows.append(row)
                pathlib.Path(report).write_text(json.dumps(dict(tier=tier,rows=rows),indent=2))
                print(json.dumps({k:v for k,v in row.items() if k!="samples"}),flush=True)
