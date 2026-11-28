#!/usr/bin/env python3
"""Compare full named search with a reusable bounded page plan, exact parity."""
import json, os, pathlib, statistics, subprocess, sys, tempfile
tier, root, exe, report = sys.argv[1:]
manifest = json.loads(pathlib.Path(__file__).with_name("native-manifest.json").read_text())["tiers"][tier]
rows = []
for fmt in ("cbh", "2cbh"):
    db = str(pathlib.Path(root) / (manifest["stem"] + "." + fmt))
    for workload in ("broad", "selective"):
        signature = None
        for mapped in (True, False):
            env = os.environ.copy()
            env.pop("CBVAULT_NO_MMAP", None)
            if not mapped:
                env["CBVAULT_NO_MMAP"] = "1"
            samples = {s: [] for s in ("full", "page")}
            for rep in range(3):
                for strategy in (("full", "page") if rep % 2 == 0 else ("page", "full")):
                    with tempfile.TemporaryDirectory() as tmp:
                        rss = pathlib.Path(tmp) / "rss"
                        row = json.loads(subprocess.check_output(
                            ["/usr/bin/time", "-f", "%M", "-o", str(rss), exe, db, "4", workload, strategy],
                            env=env, text=True))
                        row["rss_kib"] = int(rss.read_text())
                    sig = [row[k] for k in ("total", "rows", "fingerprint")]
                    if signature is None:
                        signature = sig
                    assert sig == signature, (fmt, workload, mapped, strategy, sig, signature)
                    samples[strategy].append(row)
            summary = {s: {k: statistics.median(r[k] for r in sample) for k in
                           ("setup_seconds", "page_seconds", "page_p95_ns", "rss_kib")}
                       for s, sample in samples.items()}
            rows.append(dict(format=fmt, workload=workload, mapped=mapped, signature=signature, summary=summary))
            pathlib.Path(report).write_text(json.dumps(dict(tier=tier, rows=rows), indent=2))
            print(json.dumps(rows[-1]), flush=True)
