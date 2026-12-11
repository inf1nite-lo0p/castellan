"""Find where the game keeps a number in memory (read-only: it never writes to the game).

    python memscan.py new gold 2000          # every int32 equal to 2000 -> runs/mem-gold.npy
    python memscan.py keep gold 1985         # keep only the candidates that now hold 1985
    python memscan.py show gold              # print the candidates and their current values

Workflow: note a value, `new`; let it change in game, `keep` the new value; repeat until a
handful of addresses remain. Values can also be found as int16/uint8 with --type.
"""
import argparse
import ctypes
import ctypes.wintypes as W
import sys
from pathlib import Path

import numpy as np

ROOT = Path(__file__).parent
k32, u32 = ctypes.windll.kernel32, ctypes.windll.user32
PROCESS_VM_READ, PROCESS_QUERY_INFORMATION = 0x10, 0x400
MEM_COMMIT, PAGE_GUARD, PAGE_NOACCESS = 0x1000, 0x100, 0x01
READABLE = {0x02, 0x04, 0x08, 0x20, 0x40, 0x80}   # R, RW, WC, XR, XRW, XWC


class MBI(ctypes.Structure):
    _fields_ = [("BaseAddress", ctypes.c_void_p), ("AllocationBase", ctypes.c_void_p),
                ("AllocationProtect", W.DWORD), ("PartitionId", W.WORD), ("RegionSize", ctypes.c_size_t),
                ("State", W.DWORD), ("Protect", W.DWORD), ("Type", W.DWORD)]


def open_game():
    h = u32.FindWindowW(None, "Crusader")
    if not h:
        raise SystemExit("game window not found")
    pid = W.DWORD()
    u32.GetWindowThreadProcessId(h, ctypes.byref(pid))
    ph = k32.OpenProcess(PROCESS_VM_READ | PROCESS_QUERY_INFORMATION, False, pid.value)
    if not ph:
        raise SystemExit("OpenProcess failed")
    return ph


def regions(ph):
    addr, mbi = 0, MBI()
    while addr < 0x7FFF0000 and k32.VirtualQueryEx(ph, ctypes.c_void_p(addr), ctypes.byref(mbi), ctypes.sizeof(mbi)):
        base, size = mbi.BaseAddress or 0, mbi.RegionSize
        if mbi.State == MEM_COMMIT and (mbi.Protect & 0xFF) in READABLE and not mbi.Protect & PAGE_GUARD:
            yield base, size
        addr = base + size


def read(ph, addr, size):
    buf = (ctypes.c_char * size)()
    got = ctypes.c_size_t()
    if not k32.ReadProcessMemory(ph, ctypes.c_void_p(addr), buf, size, ctypes.byref(got)):
        return None
    return bytes(buf[:got.value])


def read_values(ph, addrs, dtype):
    out = []
    n = np.dtype(dtype).itemsize
    for a in addrs:
        b = read(ph, int(a), n)
        out.append(None if b is None or len(b) < n else int(np.frombuffer(b, dtype)[0]))
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("op", choices=["new", "keep", "show"])
    ap.add_argument("name")
    ap.add_argument("value", nargs="?", type=int)
    ap.add_argument("--type", default="int32", choices=["int32", "int16", "uint8"])
    args = ap.parse_args()
    ph = open_game()
    store = ROOT / "runs" / f"mem-{args.name}.npz"
    dt = np.dtype(args.type)
    if args.op == "new":
        hits = []
        for base, size in regions(ph):
            b = read(ph, base, size)
            if not b:
                continue
            arr = np.frombuffer(b[: len(b) // dt.itemsize * dt.itemsize], dt)
            for off in (0,) if dt.itemsize == 1 else range(0, dt.itemsize, dt.itemsize):  # aligned only
                idx = np.nonzero(arr == args.value)[0]
                hits.extend(base + idx * dt.itemsize)
        hits = np.array(hits, dtype=np.uint64)
        np.savez(store, addrs=hits, type=args.type)
        print(f"{len(hits)} addresses hold {args.value}")
        return
    data = np.load(store)
    addrs, dtype = data["addrs"], str(data["type"])
    vals = read_values(ph, addrs, dtype)
    if args.op == "keep":
        keep = np.array([a for a, v in zip(addrs, vals) if v == args.value], dtype=np.uint64)
        np.savez(store, addrs=keep, type=dtype)
        print(f"{len(keep)} of {len(addrs)} now hold {args.value}")
        if len(keep) <= 20:
            for a in keep:
                print(f"  0x{int(a):08X}")
    else:
        for a, v in list(zip(addrs, vals))[:50]:
            print(f"  0x{int(a):08X} = {v}")
        print(f"({len(addrs)} total)")


if __name__ == "__main__":
    sys.exit(main())
