#!/usr/bin/env python3
"""Test-only native frame investigation. Never mutate source or licensed data.

The generated Brett fixtures use an opaque key in the field CBVault
validates as a checksum. The first two bytes of Brett's writer content
are the native tag, while its separately appended terminator belongs to
the native payload. Under that interpretation A and B remain unchanged.
This probe changes only the eight-byte checksum on disposable copies.
"""
import argparse
import hashlib
import json
import shutil
from pathlib import Path

MAGIC = bytes.fromhex("8877665544332211")
MAX_PART = 64 << 20


def checksum_bytes(payload):
    width = len(payload) // 8
    if not width:
        return payload.ljust(8, b"\0")[::-1]
    sums = bytes(sum(payload[i * width:(i + 1) * width]) % 256 for i in range(8))
    return sums[::-1]


def frames(stream, limit=None):
    stream.seek(12)
    count = 0
    while limit is None or count < limit:
        offset = stream.tell()
        header = stream.read(26)
        if not header:
            break
        if len(header) != 26 or header[:8] != MAGIC:
            raise ValueError(f"invalid header at {offset:#x}")
        a, b = (int.from_bytes(header[i:i + 4], "little") for i in (8, 12))
        if max(a, b) > MAX_PART:
            raise ValueError(f"frame size exceeds limit at {offset:#x}")
        payload = stream.read(a)
        if len(payload) != a:
            raise ValueError(f"truncated payload at {offset:#x}")
        stream.seek(b, 1)
        tail = stream.read(8)
        if len(tail) != 8 or int.from_bytes(tail, "little") != 34 + a + b:
            raise ValueError(f"invalid trailer at {offset:#x}")
        yield dict(offset=offset, a=a, b=b, tag=int.from_bytes(header[24:26], "little"),
                   stored=header[16:24].hex(), calculated=checksum_bytes(payload).hex(),
                   payload_sha256=hashlib.sha256(payload).hexdigest())
        count += 1


def audit(path, limit=None):
    with path.open("rb") as f:
        return list(frames(f, limit))


def repair_copy(path):
    original = audit(path)
    with path.open("r+b") as f:
        for record in original:
            f.seek(record["offset"] + 16)
            f.write(bytes.fromhex(record["calculated"]))
    repaired = audit(path)
    if len(original) != len(repaired):
        raise ValueError("changed frame count")
    for a, b in zip(original, repaired):
        if b["stored"] != b["calculated"] or any(a[k] != b[k] for k in a if k != "stored"):
            raise ValueError("repair changed frame semantics")
    return original


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--generated", type=Path, required=True)
    p.add_argument("--public-db", type=Path, required=True)
    p.add_argument("--experimental-copy", type=Path, required=True)
    p.add_argument("--report", type=Path, required=True)
    a = p.parse_args()
    public = {}
    for suffix in (".2cbg", ".2cba"):
        rows = audit(a.public_db.with_suffix(suffix), 128)
        public[suffix] = dict(frames=len(rows), checksum_errors=sum(r["stored"] != r["calculated"] for r in rows))
    report = dict(public_native_sample=public, generated={}, experimental=False)
    if any(not r["frames"] or r["checksum_errors"] for r in public.values()):
        a.report.write_text(json.dumps(report, indent=2) + "\n")
        raise ValueError("public native checksum evidence insufficient")
    # Copy only the two named synthetic families; destination must be new.
    a.experimental_copy.mkdir()
    for stem in ("modern", "sidecar"):
        members = sorted(a.generated.glob(stem + ".*"))
        if not {".2cbh", ".2cbg", ".2cba"}.issubset({m.suffix for m in members}):
            raise ValueError("missing generated fixture family")
        for member in members:
            shutil.copyfile(member, a.experimental_copy / member.name)
        for suffix in (".2cbg", ".2cba"):
            name = stem + suffix
            source = a.generated / name
            before = hashlib.sha256(source.read_bytes()).hexdigest()
            report["generated"][name] = repair_copy(a.experimental_copy / name)
            if hashlib.sha256(source.read_bytes()).hexdigest() != before:
                raise ValueError("original generated file changed")
    report["experimental"] = True
    a.report.write_text(json.dumps(report, indent=2) + "\n")


if __name__ == "__main__":
    main()
