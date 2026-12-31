#!/usr/bin/env python3
"""Collect permissive linked/build crate notices from exactly the locked WASM graph."""
import hashlib,json,pathlib,shutil,subprocess,tomllib,tempfile
root=pathlib.Path(__file__).resolve().parents[2]
generated=root/"bindings/npm/generated"
generated.mkdir(parents=True,exist_ok=True)
destination=generated/"licenses"
if destination.is_symlink() or (destination.exists() and not destination.is_dir()):
    raise RuntimeError("unexpected generated license destination")
# Build in a fresh, owned directory; an interrupted build cannot leave
# a partially updated manifest or combine earlier dependency versions.
temporary=tempfile.TemporaryDirectory(prefix=".licenses-build-",dir=generated)
out=pathlib.Path(temporary.name)
metadata=json.loads(subprocess.check_output(["cargo","+1.97.1","metadata","--locked","--format-version","1","--filter-platform","wasm32-unknown-unknown"],cwd=root))
packages={p["id"]:p for p in metadata["packages"]}
nodes={p["id"]:p for p in metadata["resolve"]["nodes"]}
lock={(p["name"],p["version"]):p.get("checksum") for p in tomllib.loads((root/"Cargo.lock").read_text())["package"]}
first=next(p["id"] for p in packages.values() if p["name"]=="cbvault-wasm")
stack=[first];visited=set();inventory=[]
while stack:
    id=stack.pop()
    if id in visited:continue
    visited.add(id)
    for dep in nodes[id]["deps"]:
        if any(k["kind"]!="dev" for k in dep["dep_kinds"]):stack.append(dep["pkg"])
    p=packages[id]
    package_root=pathlib.Path(p["manifest_path"]).parent
    target=out/f'{p["name"]}-{p["version"]}'
    target.mkdir(exist_ok=True)
    files=[]
    for f in sorted(package_root.iterdir()):
        if f.is_file() and f.name.upper().startswith(("LICENSE","COPYING","NOTICE","COPYRIGHT")):
            shutil.copyfile(f,target/f.name)
            files.append({"name":f.name,"sha256":hashlib.sha256(f.read_bytes()).hexdigest()})
    if not files and p["source"] is None:
        f=root/"LICENSE";shutil.copyfile(f,target/"LICENSE");files.append({"name":"LICENSE","sha256":hashlib.sha256(f.read_bytes()).hexdigest()})
    if not files:raise RuntimeError(f'No license file in {p["name"]} {p["version"]}')
    inventory.append({"name":p["name"],"version":p["version"],"license":p["license"],"registryChecksum":lock[(p["name"],p["version"])],"files":files})
(out/"manifest.json").write_text(json.dumps(sorted(inventory,key=lambda i:(i["name"],i["version"])),indent=2)+"\n")
if destination.exists():
    shutil.rmtree(destination)
out.rename(destination)
temporary.cleanup()
shutil.copyfile(root/"LICENSE",root/"bindings/npm/generated/LICENSE")
shutil.copyfile(root/"THIRD_PARTY_NOTICES.md",root/"bindings/npm/generated/THIRD_PARTY_NOTICES.md")

shutil.copyfile(root/"LICENSE.oschess-cb-bridge",generated/"LICENSE.oschess-cb-bridge")
shutil.copyfile(root/"LICENSE.cbh2pgn",generated/"LICENSE.cbh2pgn")
