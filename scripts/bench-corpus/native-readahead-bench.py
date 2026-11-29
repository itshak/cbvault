#!/usr/bin/env python3
"""Sweep bounded positioned read windows against the integrated verifier."""
import json, os, pathlib, runpy, statistics, sys
tier, root, base, head, report = sys.argv[1:]
here = pathlib.Path(__file__).parent
checked = runpy.run_path(str(here / "native-bench.py"))["checked_json"]
m = json.loads((here / "native-manifest.json").read_text())["tiers"][tier]
db = pathlib.Path(root) / (m["stem"] + ".2cbh")
rows = []
for mapped in (True, False):
    for threads in (1, 4):
        configs = [("base", base, 0), ("head0", head, 0), ("head256", head, 256)]
        if not mapped:
            configs += [(f"head{k}", head, k) for k in (64, 1024, 4096)]
        samples = {name: [] for name, _, _ in configs}
        signature = None
        for rep in range(-1, 3):
            order = configs if rep % 2 == 0 else configs[::-1]
            for name, exe, kib in order:
                os.environ["CBVAULT_EXPERIMENT_READAHEAD_KIB"] = str(kib)
                args = [exe, "verify", db, "--threads", threads, "--json"]
                if not mapped:
                    args.append("--no-mmap")
                result, elapsed = checked(args)
                assert result["games"] == m["games"]
                assert result["failed"] == 0
                assert result["all_plies"] == m["all_plies"]
                assert result["main_line_plies"] == m["mainline_plies"]
                sig = {k: v for k,v in result.items() if k not in
                       ("seconds", "records_per_second", "plies_per_second", "peak_rss_kib")}
                if signature is None:
                    signature = sig
                assert signature == sig, (name,mapped,threads,sig,signature)
                if rep >= 0:
                    samples[name].append(dict(seconds=elapsed,rss_kib=result["peak_rss_kib"]))
        summary = {name: {k:statistics.median(s[k] for s in sample) for k in
                          ("seconds","rss_kib")} for name,sample in samples.items()}
        for name, values in summary.items():
            values["speedup"] = summary["base"]["seconds"]/values["seconds"]
        row = dict(mapped=mapped,threads=threads,summary=summary,signature=signature,samples=samples)
        rows.append(row)
        pathlib.Path(report).write_text(json.dumps(dict(tier=tier,rows=rows),indent=2))
        print(json.dumps({k:v for k,v in row.items() if k!="samples"}),flush=True)
