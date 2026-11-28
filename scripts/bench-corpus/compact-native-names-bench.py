#!/usr/bin/env python3
"""Native metadata parity and positioned/mapped paired benchmark; warm filesystem."""
import json, os, pathlib, statistics, subprocess, sys, tempfile
tier, root, base, head, report = sys.argv[1:]
manifest = json.loads(pathlib.Path(__file__).with_name("native-manifest.json").read_text())["tiers"][tier]
db = str(pathlib.Path(root) / (manifest["stem"] + ".2cbh"))
modes = ("base-mapped", "head-mapped", "base-positioned", "head-positioned")
rows = []
for workload in ("broad", "selective"):
    for threads in (1, 4):
        samples = {mode: [] for mode in modes}
        signature = None
        for rep in range(-1, 3):
            offset = max(rep, 0) % len(modes)
            for mode in modes[offset:] + modes[:offset]:
                env = os.environ.copy()
                env.pop("CBVAULT_NO_MMAP", None)
                env.pop("CBVAULT_MMAP", None)
                if mode.endswith("-positioned"):
                    env["CBVAULT_NO_MMAP"] = "1"
                exe = base if mode.startswith("base-") else head
                with tempfile.TemporaryDirectory() as tmp:
                    rss = pathlib.Path(tmp) / "rss"
                    result = json.loads(subprocess.check_output(
                        ["/usr/bin/time", "-f", "%M", "-o", str(rss), exe, db, str(threads), workload],
                        env=env, text=True))
                    result["rss_kib"] = int(rss.read_text())
                sig = tuple(result[k] for k in ("count", "units", "fingerprint"))
                if signature is None:
                    signature = sig
                assert sig == signature, (tier, workload, mode, sig, signature)
                if rep >= 0:
                    samples[mode].append(result)
        summary = {mode: {k: statistics.median(r[k] for r in samples[mode])
                           for k in ("seconds", "rss_kib")} for mode in modes}
        row = dict(workload=workload, threads=threads, signature=signature, summary=summary, samples=samples)
        rows.append(row)
        pathlib.Path(report).write_text(json.dumps(dict(tier=tier, rows=rows), indent=2))
        print(json.dumps({k:v for k,v in row.items() if k != "samples"}), flush=True)
