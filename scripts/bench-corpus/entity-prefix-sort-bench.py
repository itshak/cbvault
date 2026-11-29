#!/usr/bin/env python3
"""Compare cold index construction, warm lookup and exact oracle fingerprints."""
import json, pathlib, statistics, subprocess, sys, tempfile

tier, root, base, head, report = sys.argv[1:]
m = json.loads(pathlib.Path(__file__).with_name("native-manifest.json").read_text())["tiers"][tier]
rows = []
for fmt in ("cbh", "2cbh"):
    db = str(pathlib.Path(root) / (m["stem"] + "." + fmt))
    signature = None
    for mode in ("mapped", "positioned"):
        samples = {"base": [], "head": []}
        for rep in range(-1, 5):
            order = [("base", base), ("head", head)]
            if rep % 2:
                order.reverse()
            for rev, exe in order:
                with tempfile.TemporaryDirectory() as tmp:
                    rss = pathlib.Path(tmp) / "rss"
                    row = json.loads(subprocess.check_output(
                        ["/usr/bin/time", "-f", "%M", "-o", str(rss), exe, db, mode], text=True))
                    row["rss_kib"] = int(rss.read_text())
                sig = [row[k] for k in ("queries", "matches", "fingerprint")]
                if signature is None:
                    signature = sig
                assert sig == signature, (fmt,mode,rev,sig,signature)
                if rep >= 0:
                    samples[rev].append(row)
        summary = {r: {k:statistics.median(s[k] for s in sample) for k in
                       ("cold_seconds","oracle_seconds","warm_seconds","warm_p50_ns","warm_p95_ns","rss_kib")}
                   for r,sample in samples.items()}
        row = dict(format=fmt, mode=mode, signature=signature, summary=summary, samples=samples)
        rows.append(row)
        pathlib.Path(report).write_text(json.dumps(dict(tier=tier,rows=rows),indent=2))
        print(json.dumps({k:v for k,v in row.items() if k!="samples"}),flush=True)
