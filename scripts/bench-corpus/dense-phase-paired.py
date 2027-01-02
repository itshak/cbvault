#!/usr/bin/env python3
"""One x64 two-case diagnostic; parity and strict observer-effect gate."""
import hashlib, json, math, pathlib, random, statistics, subprocess, sys, tempfile, time
bins, fixtures, output = map(pathlib.Path, sys.argv[1:])
manifest = json.loads((pathlib.Path(__file__).parent / "native-manifest.json").read_text())["tiers"]["rich"]
db = fixtures / (manifest["stem"] + ".2cbh")
arms = ("base", "candidate", "repeatBase", "basePhase", "candidatePhase")
rng = random.Random(20270102)
rows = []


def run(arm, positioned):
    cli = bins / ("base" if arm == "repeatBase" else arm)
    with tempfile.TemporaryDirectory() as d:
        metrics = pathlib.Path(d) / "metrics"
        args = ["--no-mmap"] if positioned else []
        cmd = ["/usr/bin/time", "-f", "%U %S %M", "-o", str(metrics), str(cli), "search", str(db),
               "--manoeuvre", "a?????", *args, "--limit", "1", "--threads", "1", "--ids-only", "--json"]
        start = time.perf_counter()
        proc = subprocess.run(cmd, capture_output=True, check=True, timeout=180)
        wall = (time.perf_counter() - start) * 1000
        value = json.loads(proc.stdout)
        assert value["complete"] and value["failed"] == 0 and value["records"] == manifest["games"]
        ids = value["ids"]
        assert ids == sorted(set(ids)) and len(ids) == min(value["matches"], 1)
        user, system, rss = map(float, metrics.read_text().split())
        row = dict(wallMs=wall, cpuMs=1000 * (user + system), rssKiB=int(rss), seconds=value["seconds"],
                   matches=value["matches"], replayed=value["replayed"],
                   idsSha256=hashlib.sha256(json.dumps(ids, separators=(",", ":")).encode()).hexdigest())
        if arm.endswith("Phase"):
            lines = proc.stderr.decode().splitlines()
            def phase(prefix, keys):
                found = [l for l in lines if l.startswith(prefix + " ")]
                assert len(found) == 1, (prefix, found)
                fields = list(map(int, found[0].split()[1:]))
                assert len(fields) == len(keys) and min(fields) > 0
                return dict(zip(keys, fields))
            row.update(phase("CBVPHASE_NATIVE", ("headerNs", "replayNs", "waves")))
            row.update(phase("CBVPHASE_CLI", ("openNs", "compileNs", "sessionNs", "searchNs")))
            assert row["waves"] == 2
            assert row["headerNs"] + row["replayNs"] <= row["searchNs"]
        return row


def comparison(raw, a, b, key):
    logs = [math.log(r["runs"][b][key] / r["runs"][a][key]) for r in raw]
    boot = sorted(math.exp(statistics.mean(rng.choices(logs, k=len(logs)))) for _ in range(5000))
    return dict(base=a, candidate=b, metric=key, ratio=math.exp(statistics.mean(logs)),
                ci95=[boot[125], boot[4874]], medians=[statistics.median(r["runs"][x][key] for r in raw) for x in (a,b)])


for positioned in (False, True):
    raw = []
    parity = None
    for i in range(-1, 15):
        offset = i % len(arms)
        order = arms[offset:] + arms[:offset]
        if (i // len(arms)) % 2:
            order = tuple(reversed(order))
        runs = {arm: run(arm, positioned) for arm in order}
        signatures = {tuple(r[k] for k in ("matches", "replayed", "idsSha256")) for r in runs.values()}
        assert len(signatures) == 1
        if parity is None:
            parity = signatures
        assert signatures == parity
        if i >= 0:
            raw.append(dict(order=order, runs=runs))
    comparisons = [comparison(raw, a, b, k) for a,b in (
        ("base", "candidate"), ("base", "repeatBase"), ("base", "basePhase"),
        ("candidate", "candidatePhase"), ("basePhase", "candidatePhase")) for k in ("wallMs", "seconds")]
    observer = [c for c in comparisons if (c["base"],c["candidate"]) in (
        ("base","basePhase"),("candidate","candidatePhase"))]
    admitted = all(0.97 <= c["ci95"][0] <= c["ci95"][1] <= 1.03 for c in observer)
    phases = [comparison(raw,"basePhase","candidatePhase",k) for k in (
        "openNs","compileNs","sessionNs","searchNs","headerNs","replayNs")]
    rows.append(dict(positioned=positioned, raw=raw, comparisons=comparisons,
                     observerEffectAdmitted=admitted, phaseComparisons=phases))
    output.write_text(json.dumps(dict(scope="diagnostic only; no per-record clock; observer gate ±3% entire CI", cases=rows), indent=2) + "\n")
assert all(r["observerEffectAdmitted"] for r in rows), "Instrumented phases cannot determine causality if observer gate fails; preserve raw evidence."
