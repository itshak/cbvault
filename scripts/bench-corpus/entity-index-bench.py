#!/usr/bin/env python3
"""Measure cold index construction, oracle parity and warm name lookup latency."""
import json
import pathlib
import statistics
import subprocess
import sys
import tempfile

tier, root, executable, report = sys.argv[1:]
manifest = json.loads(pathlib.Path(__file__).with_name("native-manifest.json").read_text())["tiers"][tier]
rows = []
for fmt in ("cbh", "2cbh"):
    path = str(pathlib.Path(root) / (manifest["stem"] + "." + fmt))
    signature = None
    for mode in ("mapped", "positioned"):
        samples = []
        for _ in range(3):
            with tempfile.TemporaryDirectory() as tmp:
                rss = pathlib.Path(tmp) / "rss"
                row = json.loads(subprocess.check_output(
                    ["/usr/bin/time", "-f", "%M", "-o", str(rss), executable, path, mode],
                    text=True))
                row["rss_kib"] = int(rss.read_text())
            sig = [row[k] for k in ("queries", "matches", "fingerprint")]
            if signature is None:
                signature = sig
            assert signature == sig, (fmt, mode, signature, sig)
            samples.append(row)
        metrics = {k: statistics.median(r[k] for r in samples)
                   for k in ("cold_seconds", "oracle_seconds", "warm_seconds", "warm_p50_ns", "warm_p95_ns", "rss_kib")}
        rows.append(dict(format=fmt, mode=mode, signature=signature, metrics=metrics, samples=samples))
        pathlib.Path(report).write_text(json.dumps(dict(tier=tier, rows=rows), indent=2))
        print(json.dumps(rows[-1]), flush=True)
