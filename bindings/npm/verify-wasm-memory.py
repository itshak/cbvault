#!/usr/bin/env python3
"""Verify the emitted module has one explicit 256 MiB linear-memory ceiling."""
import pathlib,sys
data=pathlib.Path(sys.argv[1]).read_bytes()
assert data[:8]==b"\x00asm\x01\x00\x00\x00"
def leb(i):
    value=0
    for shift in range(0,70,7):
        b=data[i];i+=1;value|=(b&127)<<shift
        if b<128:return value,i
    raise ValueError("oversized ULEB")
i=8
while i<len(data):
    section=data[i];i+=1
    length,i=leb(i);end=i+length
    assert end<=len(data)
    if section==5:
        count,j=leb(i);assert count==1
        flags,j=leb(j);assert flags==1,"memory must declare a maximum and not require a shared host"
        initial,j=leb(j);maximum,j=leb(j)
        assert j==end and 0<initial<=maximum==4096
        print(f"verified WASM memory maximum {maximum*65536} bytes")
        break
    i=end
else:raise AssertionError("missing defined WASM memory section")
