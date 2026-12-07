#!/usr/bin/env python3
"""Independent read-back of original synthetic Brett outputs.
No proprietary data, and never treats successful reopen as ChessBase approval.
"""
import argparse
import json
import subprocess
from pathlib import Path

p = argparse.ArgumentParser()
p.add_argument("--worker", required=True, type=Path)
p.add_argument("--fixtures", required=True, type=Path)
p.add_argument("--report", required=True, type=Path)
a = p.parse_args()
results = {}
for db in sorted(a.fixtures.glob("*.cbh")) + sorted(a.fixtures.glob("*.2cbh")):
    cell = {}
    for op in ("headers", "tree", "pgn"):
        r = subprocess.run([str(a.worker.resolve()), str(db), op, "100"], capture_output=True, text=True)
        rows = r.stdout.splitlines()
        cell[op] = {"exit": r.returncode, "records": len(rows), "errors": sum("!error:" in row for row in rows)}
        # Generated synthetic files only: retain exact row decode diagnostics.
        cell[op]["record_errors"] = [
            {"slot": row.split("\t",1)[0],
             "error": bytes.fromhex(row.split("!error:",1)[1]).decode("utf-8","replace")}
            for row in rows if "!error:" in row
        ]
        if r.returncode != 0:
            cell[op]["error"] = r.stderr[-2000:]
        if op == "pgn" and r.returncode == 0:
            values = [bytes.fromhex(row.split("\t",1)[1]).decode() for row in rows if "!error:" not in row]
            cell["annotation_presence"] = {"comment":any("Original synthetic comment" in x for x in values),
                                           "branch_comment":any("Original branch comment" in x for x in values),
                                           "clock":any("[%clk" in x for x in values),
                                           "nag":any("$1" in x for x in values)}
            cell["metadata"] = {"white":any("Müller, Zoë" in x for x in values),
                                "black":any("Łódź, Jan" in x for x in values),
                                "annotator":any("Synthetic Reviewer" in x for x in values)}
        if op == "tree" and r.returncode == 0:
            expected = {"classic-0.cbh":":e2e4,e7e5,g1f3,b8c6;1.0:c7c5,g1f3",
                        "classic-4.cbh":":e2e4,e7e5,g1f3,b8c6;1.0:c7c5,g1f3",
                        "classic-5.cbh":":e2e4,e7e5,g1f3,b8c6;1.0:c7c5,g1f3",
                        "classic-10.cbh":":e2e4,e7e5,g1f3,b8c6,f1c4,f8c5,e1h1",
                        "modern.2cbh":":e2e4,e7e5,g1f3,b8c6;1.0:c7c5,g1f3"}
            if db.name in expected:
                cell["expected_tree_observed"] = any(row.split("\t",1)[1] == expected[db.name] for row in rows)
            expected_slots = {
                "modern.2cbh": {1: expected["modern.2cbh"], 2: expected["classic-10.cbh"]},
                "sidecar.2cbh": {1: ":e2e4,e7e5;1.0:c7c5"},
            }
            if db.name in expected_slots:
                actual = {int(row.split("\t", 1)[0]): row.split("\t", 1)[1] for row in rows}
                cell["expected_tree_slots"] = [
                    {"slot": slot, "equal": actual.get(slot) == tree, "expected": tree,
                     "observed": actual.get(slot)}
                    for slot, tree in expected_slots[db.name].items()
                ]
                cell["unexpected_slots"] = sorted(actual.keys() - expected_slots[db.name].keys())

    if db.suffix == ".cbh":
        entity = {}
        for ext in ("cbp","cbt","cbc","cbs"):
            data = db.with_suffix("." + ext).read_bytes()
            size = int.from_bytes(data[12:16],"little",signed=True)
            head = 28 + int.from_bytes(data[24:28],"little",signed=True)
            count = (len(data)-head)//(size+9)
            stated = int.from_bytes(data[:4],"little",signed=True)
            root = int.from_bytes(data[4:8],"little",signed=True)
            reachable, stack, invalid = set(), [root], False
            while stack:
                node = stack.pop()
                if node == -1: continue
                if node < 0 or node >= count or node in reachable:
                    invalid = True
                    continue
                reachable.add(node)
                at = head+node*(size+9)
                stack.extend(int.from_bytes(data[at+i:at+i+4],"little",signed=True) for i in (0,4))
            entity[ext] = dict(physical_records=count, stated_count=stated, root=root,
                               reachable=len(reachable), invalid_or_cycle=invalid)
        cell["entity_tree"] = entity
    results[db.name] = cell
a.report.parent.mkdir(parents=True,exist_ok=True)
a.report.write_text(json.dumps(results,indent=2,ensure_ascii=False)+"\n")
print(json.dumps(results,indent=2,ensure_ascii=False))
