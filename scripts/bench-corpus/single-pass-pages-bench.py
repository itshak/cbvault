#!/usr/bin/env python3
"""Paired full and paged metadata searches, exact result fingerprints."""
import json, os, pathlib, statistics, subprocess, sys, tempfile
tier, root, base, head, report = sys.argv[1:]
manifest = json.loads(pathlib.Path(__file__).with_name("native-manifest.json").read_text())["tiers"][tier]
rows = []
for fmt in ("cbh", "2cbh"):
    db = str(pathlib.Path(root) / (manifest["stem"] + "." + fmt))
    for workload in ("broad", "selective"):
        signature = None
        for mapped in (True, False):
            env = os.environ.copy()
            env.pop("CBVAULT_NO_MMAP", None)
            env.pop("CBVAULT_MMAP", None)
            if not mapped:
                env["CBVAULT_NO_MMAP"] = "1"
            for strategy in ("full", "page"):
                samples = {"base": [], "head": []}
                for rep in range(-1, 3):
                    order = (("base",base),("head",head))
                    if rep % 2:
                        order = order[::-1]
                    for revision,exe in order:
                        with tempfile.TemporaryDirectory() as tmp:
                            rss = pathlib.Path(tmp) / "rss"
                            row = json.loads(subprocess.check_output(
                                ["/usr/bin/time","-f","%M","-o",str(rss),exe,db,"4",workload,strategy],
                                env=env,text=True))
                            row["rss_kib"] = int(rss.read_text())
                        sig = [row[k] for k in ("total","rows","fingerprint")]
                        if signature is None:
                            signature = sig
                        assert sig == signature,(fmt,workload,mapped,strategy,revision,sig,signature)
                        if rep >= 0:
                            samples[revision].append(row)
                summary = {r:{k:statistics.median(s[k] for s in sample) for k in
                            ("setup_seconds","page_seconds","page_p95_ns","rss_kib")}
                           for r,sample in samples.items()}
                row = dict(format=fmt,workload=workload,mapped=mapped,strategy=strategy,
                           signature=signature,summary=summary,samples=samples)
                rows.append(row)
                pathlib.Path(report).write_text(json.dumps(dict(tier=tier,rows=rows),indent=2))
                print(json.dumps({k:v for k,v in row.items() if k!="samples"}),flush=True)
