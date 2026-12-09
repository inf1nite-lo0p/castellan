"""Screenshot game windows every few seconds (Windows Python: PrintWindow, so the window may be
covered). Names are the Unix time in milliseconds (mp_record.py saves its start time as t0).

    shots.py OUT_DIR PID [PID...] [--every 3]      # until OUT_DIR/stop exists
"""
import ctypes, ctypes.wintypes as wt, os, sys, time, zlib, struct

u = ctypes.windll.user32; g = ctypes.windll.gdi32


def window(pid):
    found = []
    @ctypes.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)
    def each(h, _):
        o = wt.DWORD(); u.GetWindowThreadProcessId(h, ctypes.byref(o))
        if o.value == pid and u.IsWindowVisible(h):
            found.append(h)
        return True
    u.EnumWindows(each, 0)
    return found[0] if found else None


class BI(ctypes.Structure):
    _fields_ = [('a', wt.DWORD), ('w', wt.LONG), ('h', wt.LONG), ('p', wt.WORD), ('b', wt.WORD), ('c', wt.DWORD),
                ('s', wt.DWORD), ('x', wt.LONG), ('y', wt.LONG), ('u', wt.DWORD), ('i', wt.DWORD)]


def grab(h):
    r = wt.RECT(); u.GetClientRect(h, ctypes.byref(r)); w, hh = r.right, r.bottom
    dc = u.GetDC(h); mdc = g.CreateCompatibleDC(dc); bmp = g.CreateCompatibleBitmap(dc, w, hh)
    g.SelectObject(mdc, bmp); u.PrintWindow(h, mdc, 3)
    buf = (ctypes.c_char * (w * hh * 4))()
    g.GetDIBits(mdc, bmp, 0, hh, buf, ctypes.byref(BI(40, w, -hh, 1, 32, 0, 0, 0, 0, 0, 0)), 0)
    g.DeleteObject(bmp); g.DeleteDC(mdc); u.ReleaseDC(h, dc)
    return w, hh, bytes(buf)


def png(path, w, h, bgra):
    """A plain RGB PNG with the standard library only."""
    rows = b"".join(b"\0" + bytes(x for px in range(w) for x in (bgra[(y*w+px)*4+2], bgra[(y*w+px)*4+1], bgra[(y*w+px)*4]))
                    for y in range(h))
    chunk = lambda t, d: struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d) & 0xffffffff)
    with open(path, "wb") as f:
        f.write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0))
                + chunk(b"IDAT", zlib.compress(rows, 3)) + chunk(b"IEND", b""))


def main():
    args = sys.argv[1:]
    every = 3.0
    if "--every" in args:
        i = args.index("--every"); every = float(args[i + 1]); del args[i:i + 2]
    out, pids = args[0], [int(p) for p in args[1:]]
    try:
        import cv2
        save = lambda path, w, h, b: cv2.imwrite(path, __import__("numpy").frombuffer(b, "uint8").reshape(h, w, 4)[:, :, :3])
    except ImportError:
        save = png
    for p in pids:
        os.makedirs(os.path.join(out, str(p)), exist_ok=True)
    while not os.path.exists(os.path.join(out, "stop")):
        for p in pids:
            h = window(p)
            if h:
                try:
                    w, hh, b = grab(h)
                    save(os.path.join(out, str(p), f"{int(time.time() * 1000)}.png"), w, hh, b)
                except Exception as e:
                    print("shot failed", p, e, flush=True)
        time.sleep(every)


if __name__ == "__main__":
    main()
