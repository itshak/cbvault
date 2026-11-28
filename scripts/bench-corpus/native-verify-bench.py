#!/usr/bin/env python3
"""Compare exact reports and memory for scan versus native-only verification."""
import json, os, pathlib, statistics, subprocess, sys, tempfile, time
book, exe, output = sys.argv[1:]
path = pathlib.Path(output)
rows = []
fields = ("entries", "damaged_pages", "bad_keys", "invalid_positions",
          "key_round_trips", "key_mismatches", "moves_decoded", "moves_unknown",
          "moves_overflow", "promotions", "moves_illegal", "children_checked",
          "children_found", "children_missing", "duplicate_keys", "fully_decoded", "accepted")
for mapped, children in [(True, True), (False, False)]:
    env = os.environ.copy()
    env.pop("CBVAULT_NO_MMAP", None)
    if not mapped:
        env["CBVAULT_NO_MMAP"] = "1"
    expected = None
    for rep in range(2):
        for native in ([False, True] if rep == 0 else [True, False]):
            args = [exe, "book", "verify", book, "--json"]
            if children:
                args += ["--children"]
            if native:
                args += ["--native-only"]
            with tempfile.TemporaryDirectory() as tmp:
                rss = pathlib.Path(tmp) / "rss"
                start = time.perf_counter()
                proc = subprocess.run(["/usr/bin/time", "-f", "%M", "-o", str(rss), *args],
                                      env=env, capture_output=True, text=True)
                elapsed = time.perf_counter() - start
                assert proc.returncode == 0, (args, proc.stdout, proc.stderr)
                report = json.loads(proc.stdout)
                sig = {k: report[k] for k in fields}
                assert sig["entries"] == 85834993 and sig["moves_decoded"] == 87463673
                assert sig["accepted"] and sig["fully_decoded"]
                assert sig["children_found"] == (87463673 if children else 0)
                if native:
                    assert report["bitmap_leaves"] == 1938035 and report["native_only"]
                if expected is None:
                    expected = sig
                assert sig == expected, (sig, expected)
                rows.append(dict(mapped=mapped, children=children, native=native,
                                 repetition=rep, seconds=elapsed, rss_kib=int(rss.read_text()), report=report))
                path.write_text(json.dumps({"rows": rows}, indent=2))
                print(json.dumps(rows[-1]), flush=True)
summary = []
for mapped in [True, False]:
    pairs = [{k: statistics.median(r[k] for r in rows if r["mapped"] == mapped and r["native"] == native)
              for k in ["seconds", "rss_kib"]} for native in [False, True]]
    summary.append(dict(mapped=mapped, scan=pairs[0], native=pairs[1],
                        speedup=pairs[0]["seconds"]/pairs[1]["seconds"]))
path.write_text(json.dumps({"rows": rows, "summary": summary}, indent=2))
print(json.dumps(summary, indent=2))
