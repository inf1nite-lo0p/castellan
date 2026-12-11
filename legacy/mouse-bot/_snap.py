import sys
sys.path.insert(0, r'\\wsl.localhost\dev\home\inf1nite-lo0p\inf1nite-lo0p\shc')
import memscan as m
pid=int(sys.argv[1]); out=sys.argv[2]
ph=m.k32.OpenProcess(0x410, False, pid)
lo,hi=0x58C000,0x1E00000
b=m.read(ph,lo,hi-lo) or b''
if not b:
    parts=[]
    for base,size in m.regions(ph):
        if base+size<=lo or base>=hi: continue
        parts.append((base,m.read(ph,base,size)))
    buf=bytearray(hi-lo)
    for base,data in parts:
        if data:
            s=max(base,lo); e=min(base+len(data),hi); buf[s-lo:e-lo]=data[s-base:e-base]
    b=bytes(buf)
open(out,'wb').write(b); print(len(b))
