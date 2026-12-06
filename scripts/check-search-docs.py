#!/usr/bin/env python3
"""Execute concrete search examples against a generated, noncommercial source."""
import argparse
import json
from pathlib import Path
import re
import shlex
import subprocess
import tempfile

p = argparse.ArgumentParser(description=__doc__)
p.add_argument("--cli", type=Path, required=True)
p.add_argument("--db", type=Path, required=True)
p.add_argument("--report", type=Path, required=True)
a = p.parse_args()
root = Path(__file__).resolve().parent.parent
rows = []
with tempfile.TemporaryDirectory() as out:
    for path in ("README.md", "docs/search.md", "docs/search-guide.md"):
        source = (root / path).read_text()
        for m in re.finditer(r"^cbvault search (?!<database>)([^\n]*(?:\n  [^\n]*)*)", source, re.M):
            cmd = shlex.split(m.group(0).replace("\\\n", " "))
            assert cmd[:2] == ["cbvault", "search"]
            args = cmd[3:]
            if "--pgn" in args:
                args[args.index("--pgn")+1] = str(Path(out)/f"{len(rows)}.pgn")
            run = subprocess.run([str(a.cli.resolve()), "search", str(a.db.resolve()), *args, "--threads", "1"],
                                 capture_output=True, text=True)
            rows.append({"file":path, "line":source[:m.start()].count("\n")+1,
                         "example":m.group(0), "returncode":run.returncode,
                         "stderr":run.stderr})
            if run.returncode:
                print(path, m.group(0), run.stderr)
a.report.write_text(json.dumps(rows, indent=2)+"\n")
assert rows and all(r["returncode"] == 0 for r in rows)
print(f"{len(rows)} executable search documentation examples passed")
