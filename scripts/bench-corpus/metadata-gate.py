"""Do not equate successful benchmark execution with performance acceptance."""
import json
import sys
from pathlib import Path

p = Path(sys.argv[1])
report = json.loads(p.read_text())
assert len(report["cells"]) == 20, "incomplete matrix"
assert report["repetitions"] >= 30
assert set(report["logical_facts"]) == {"cbh", "2cbh"}
flags, inconclusive, controls = [], [], []
for cell in report["cells"]:
    a, aa, b = (cell["stats"][k] for k in ("A", "A2", "B"))
    key = [cell["format"], cell["op"], cell["threads"]]
    if b["ci95"][0] > 1:
        flags.append([key, "latency", b["ci95"]])
    elif b["ci95"][1] > 1:
        inconclusive.append([key, b["ci95"]])
    if aa["ci95"][0] > 1 or aa["ci95"][1] < 1:
        controls.append([key, aa["ci95"]])
    for metric in ("allocation_calls", "allocation_bytes"):
        if metric in a and b.get(metric, float("inf")) > a[metric]:
            flags.append([key, metric, a[metric], b.get(metric)])
gate = dict(flags=flags, inconclusive=inconclusive, aa_drift=controls,
            accepted=False, note="Full release gate also requires tail, resource and remaining workload qualification.")
p.with_name("gate.json").write_text(json.dumps(gate, indent=2) + "\n")
print(json.dumps(gate, indent=2))
if flags:
    sys.exit("Performance regression flags require remediation; no compensating improvements.")
