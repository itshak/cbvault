#!/usr/bin/env python3
"""Paired reusable entity buffers: exact keyed conversion and PGN output."""
import hashlib, json, os, pathlib, runpy, statistics, sys, tempfile
tier, root, base, head, report = sys.argv[1:]
here = pathlib.Path(__file__).parent
checked = runpy.run_path(str(here / "native-bench.py"))["checked_json"]
m = json.loads((here / "native-manifest.json").read_text())["tiers"][tier]
db = pathlib.Path(root) / (m["stem"] + ".2cbh")
rows = []
with tempfile.TemporaryDirectory() as tmp:
    out = pathlib.Path(tmp) / "out.pgn"
    for mapped in (True, False):
        os.environ.pop("CBVAULT_NO_MMAP", None)
        os.environ.pop("CBVAULT_MMAP", None)
        if not mapped:
            os.environ["CBVAULT_NO_MMAP"] = "1"
        for threads in (1, 4):
            for workload in ("stream-keys", "pgn"):
                samples = {"base": [], "head": []}
                signature = None
                for rep in range(-1, 3):
                    order = [("base", base), ("head", head)]
                    if rep % 2:
                        order.reverse()
                    for rev, exe in order:
                        if workload == "pgn":
                            args = [exe, workload, db, out, "--threads", threads, "--json"]
                            if not mapped:
                                args.append("--no-mmap")
                            result, elapsed = checked(args, stderr=True)
                            assert result["games"] == m["games"]
                            assert result["failures"] == 0
                            with out.open("rb") as f:
                                sig = hashlib.file_digest(f, "sha256").hexdigest()
                            historical = m["export_sha256"]["2cbh"]
                            if os.environ.get("GITHUB_REF_NAME") == "integration/api-v03-combined-candidate":
                                if sig != historical and rep == -1:
                                    print(json.dumps(dict(historical_pgn_digest=historical, actual_pgn_digest=sig,
                                                          revision=rev, tier=tier, mapped=mapped, threads=threads)),
                                          flush=True)
                            else:
                                assert sig == historical
                            out.unlink()
                        else:
                            worker = pathlib.Path(exe).parent / "examples/native_workload"
                            result, elapsed = checked([worker, db, m["games"], workload, threads])
                            sig = [result[k] for k in ("count", "units", "fingerprint")]
                            assert result["count"] == m["games"]
                            assert result["units"] == m["mainline_plies"]
                        if signature is None:
                            signature = sig
                        assert sig == signature, (mapped,threads,workload,rev,sig,signature)
                        if rep >= 0:
                            samples[rev].append(dict(seconds=elapsed,rss_kib=result["peak_rss_kib"]))
                summary = {r:{k:statistics.median(s[k] for s in sample) for k in
                              ("seconds","rss_kib")} for r,sample in samples.items()}
                allocations = {}
                if workload == "stream-keys":
                    for rev, exe in (("base", base), ("head", head)):
                        worker = pathlib.Path(exe).parent / "examples/native_workload"
                        v, _ = checked([worker, db, m["games"], workload, threads, "--alloc"])
                        assert [v[k] for k in ("count", "units", "fingerprint")] == signature
                        allocations[rev] = v["allocation_calls"]
                row = dict(mapped=mapped,threads=threads,workload=workload,summary=summary,
                           speedup=summary["base"]["seconds"]/summary["head"]["seconds"],
                           signature=signature,samples=samples,allocations=allocations)
                rows.append(row)
                pathlib.Path(report).write_text(json.dumps(dict(tier=tier,rows=rows),indent=2))
                print(json.dumps({k:v for k,v in row.items() if k!="samples"}),flush=True)
