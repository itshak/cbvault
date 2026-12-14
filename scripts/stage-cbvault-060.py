#!/usr/bin/env python3
"""No-publication rehearsal against the central staged foundation archives.

Uses the coordinated ChessDB sparse index helpers at an immutable revision.
No path patches or Git dependency overrides in the package/consumer graph.
"""
import argparse
import hashlib
import http.server
import json
import os
from pathlib import Path
import re
import runpy
import subprocess
import threading
import tomllib
import urllib.error
import urllib.request

ROOT = Path(__file__).resolve().parents[1]
FOUNDATION = "86bdaeb75f037595f6a580a410e8b636ea8bb2b3"
NAMES = ("cbvault-format", "cbvault-chess", "cbvault", "cbvault-cli")
EXPECTED = {
    "gigachess": ("0.5.1", "76dab009047e4e852b204f230fa4eb25ac49e82c",
                  "22c969da2e614fc4d78290ac210ccd406aa9c7d739896bdca9e9d16819118c5c"),
    "chessdb": ("0.4.0", FOUNDATION,
                "414dad2a1bce899dd3c95665aa1a43255601736b22d05b665ea32795d511f119"),
    "chessdb-exec": ("0.4.0", FOUNDATION,
                     "f5621c91bc37b9afe07a6db670b26c59b5fae70af28036591ce9cf7d5c356d3a"),
    "chessdb-conformance": ("0.4.0", FOUNDATION,
                            "4f18927bac090b9e799236d9689ad2971c7871d55e55cf2ab738d54f5c44d5f0"),
}
def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--foundation", required=True, type=Path)
    p.add_argument("--helpers", required=True, type=Path)
    p.add_argument("--scratch", required=True, type=Path)
    p.add_argument("--evidence", required=True, type=Path)
    a = p.parse_args()
    incoming, scratch, evidence = (x.resolve() for x in (a.foundation, a.scratch, a.evidence))
    helpers = runpy.run_path(str(a.helpers.resolve()))
    index_record, index_path = helpers["index_record"], helpers["index_path"]
    scratch.mkdir(parents=True, exist_ok=False)
    evidence.mkdir(parents=True, exist_ok=True)
    archives = evidence / "archives"
    archives.mkdir()
    entries, payloads = {}, {}
    sha = subprocess.check_output(["git","rev-parse","HEAD"],cwd=ROOT,text=True).strip()
    receipt = {"source":sha,"foundation_run":49159261751,"packages":{},"passed":False}
    def save():
        (evidence/"receipt.json").write_text(json.dumps(receipt,indent=2)+"\n")
    def stage(path, name, version, source, expected_hash=None):
        entry,vcs,files = index_record(path)
        assert (entry["name"],entry["vers"]) == (name,version)
        assert vcs["git"]["sha1"] == source and not vcs["git"].get("dirty"), vcs
        assert not expected_hash or expected_hash == entry["cksum"]
        assert any(f.endswith("/LICENSE") for f in files)
        assert not any("cbvault-fixtures" in f for f in files)
        assert not any(d["name"]=="cbvault-fixtures" for d in entry["deps"])
        assert (name,version) not in payloads
        dst=archives/path.name
        dst.write_bytes(path.read_bytes())
        entries[index_path(name)] = entry
        payloads[name,version] = dst
        receipt["packages"][name] = {"version":version,"sha256":entry["cksum"],"source":source,
                                    "bytes":dst.stat().st_size,"archive":dst.name}
        save()
    assert "patch" not in tomllib.loads((ROOT/"Cargo.toml").read_text())
    source_lock=tomllib.loads((ROOT/"Cargo.lock").read_text())
    assert all(not x.get("source","").startswith("git+") for x in source_lock["package"])
    central=json.loads((incoming/"receipt.json").read_text())
    assert central["qualification"]["registry_only"] and central["qualification"]["source"]==FOUNDATION
    for n,(v,s,h) in EXPECTED.items():
        assert (central[n]["version"],central[n]["source"],central[n]["sha256"])==(v,s,h)
        stage(incoming/"archives"/f"{n}-{v}.crate",n,v,s,h)
    class Handler(http.server.BaseHTTPRequestHandler):
        def log_message(self,*args): pass
        def do_GET(self):
            path=self.path.split("?",1)[0].lstrip("/")
            try:
                if path=="config.json":
                    raw=json.dumps({"dl":f"http://127.0.0.1:{self.server.server_port}/crates/{{crate}}/{{version}}/download"}).encode()
                elif path.startswith("crates/"):
                    _,n,v,last=path.split("/")
                    assert last=="download" and re.fullmatch(r"[A-Za-z0-9_-]+",n) and re.fullmatch(r"[A-Za-z0-9.+_-]+",v)
                    if (n,v) in payloads: raw=payloads[n,v].read_bytes()
                    else:
                        with urllib.request.urlopen(f"https://static.crates.io/crates/{n}/{n}-{v}.crate",timeout=45) as res: raw=res.read()
                else:
                    assert re.fullmatch(r"[a-z0-9_/-]+",path) and ".." not in path
                    entry=entries.get(path)
                    try:
                        with urllib.request.urlopen("https://index.crates.io/"+path,timeout=45) as res: raw=res.read()
                    except urllib.error.HTTPError as e:
                        if e.code!=404 or entry is None: raise
                        raw=b""
                    if entry:
                        prior=[json.loads(line) for line in raw.splitlines() if line]
                        for old in prior:
                            if old["vers"]==entry["vers"]: assert old["cksum"]==entry["cksum"]
                        prior=[x for x in prior if x["vers"]!=entry["vers"]]+[entry]
                        raw="".join(json.dumps(x,separators=(",",":"))+"\n" for x in prior).encode()
                self.send_response(200);self.send_header("Content-Length",str(len(raw)));self.end_headers();self.wfile.write(raw)
            except urllib.error.HTTPError as e: self.send_error(e.code)
            except Exception as e: self.send_error(500,str(e))
    server=http.server.ThreadingHTTPServer(("127.0.0.1",0),Handler)
    threading.Thread(target=server.serve_forever,daemon=True).start()
    def env_for(label):
        home=scratch/label
        home.mkdir()
        (home/"config.toml").write_text('[source.crates-io]\nreplace-with="staged"\n[source.staged]\nregistry="sparse+http://127.0.0.1:'+str(server.server_port)+'/"\n')
        return dict(os.environ,CARGO_HOME=str(home),CARGO_TARGET_DIR=str(scratch/"target"),
                    CARGO_INCREMENTAL="0",CARGO_PROFILE_DEV_DEBUG="0")
    def run(cargo,*args,cwd=ROOT,env,capture=False):
        return subprocess.run(["cargo",cargo,*map(str,args)],cwd=cwd,env=env,check=True,
                              text=True,stdout=subprocess.PIPE if capture else None).stdout
    try:
        pack=env_for("packager-home")
        for test in ("annotation_facts", "query_annotations_shared", "twocbh_annotation_fail_closed", "classic_annotation_fidelity"):
            run("+1.88.0","test","--locked","-p","cbvault","--test",test,env=pack)
        for n in NAMES:
            run("+1.97.1","package","--locked","--no-verify","-p",n,env=pack)
            stage(scratch/"target/package"/f"{n}-0.6.0.crate",n,"0.6.0",sha)
        fixtures=[run("+1.88.0","run","--locked","--quiet","-p","cbvault","--example",
                      "query_acceptance_fixture","--",kind,"256",env=pack,capture=True).strip()
                  for kind in ("classic","native")]
        consumer=scratch/"consumer"
        (consumer/"src").mkdir(parents=True)
        (consumer/"Cargo.toml").write_text('[package]\nname="cbvault-registry-consumer"\nversion="0.0.0"\nedition="2024"\nrust-version="1.88"\n[dependencies]\n' +
            ''.join(f'{n}="={v}"\n' for n,v in (("cbvault","0.6.0"),("cbvault-format","0.6.0"),("cbvault-chess","0.6.0"),("chessdb","0.4.0"),("gigachess","0.5.1"))))
        (consumer/"src/main.rs").write_bytes((ROOT/"scripts/contributor-contract/consumer.rs").read_bytes())
        (consumer/"Cargo.lock").write_bytes((ROOT/"Cargo.lock").read_bytes())
        env=env_for("consumer-home")
        run("+1.88.0","run","--",*fixtures,cwd=consumer,env=env)
        run("+1.88.0","run","--locked","--",*fixtures,cwd=consumer,env=env)
        lock=tomllib.loads((consumer/"Cargo.lock").read_text())
        for n in ("gigachess","chessdb","chessdb-exec","cbvault","cbvault-format","cbvault-chess"):
            pkg=[x for x in lock["package"] if x["name"]==n]
            assert len(pkg)==1 and pkg[0]["checksum"]==receipt["packages"][n]["sha256"]
            assert pkg[0]["source"].startswith("registry+"),pkg
        assert not any(x["name"]=="cbvault-fixtures" for x in lock["package"])
        (evidence/"consumer.lock").write_bytes((consumer/"Cargo.lock").read_bytes())
        installed=scratch/"installed"
        run("+1.88.0","install","--locked","--version","=0.6.0","--root",installed,"cbvault-cli",env=env)
        exe=installed/"bin"/("cbvault.exe" if os.name=="nt" else "cbvault")
        listing=run("+1.88.0","install","--list","--root",installed,env=env,capture=True)
        assert "cbvault-cli v0.6.0" in listing,listing
        expected=[i+1 for i in range(256) if i%103!=0 and i%801>=100 and i*7%801>=100]
        for f in fixtures:
            result=json.loads(subprocess.check_output([str(exe),"search",f,"--elo","2200-","--elo-mode","both",
                            "--ids-only","--limit","0","--json"],text=True))
            assert result["ids"]==expected and result["complete"]
        receipt.update(passed=True,registry_only=True,msrv="1.88.0",cli_install=True,
                       external_consumer=True,cli_binary_sha256=hashlib.sha256(exe.read_bytes()).hexdigest())
    finally:
        save();server.shutdown();server.server_close()
if __name__=="__main__": main()
