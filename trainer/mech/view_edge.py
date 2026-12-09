"""Edge scrolling on/off and arrow keys (view.md).

With the window off-screen (cnc-ddraw clamps the hooked GetCursorPos to the client area, so a
cursor outside the window reads as (1023, 767), the bottom-right corner) the game edge-scrolls
down-right for ever. This: (1) edge on: the view drifts (direction 3); (2) edge off: it stays;
(3) edge off: arrow keys posted to this window only (PostMessage) still scroll.
Usage: python3 mech/view_edge.py PID   (a game in play)
"""
import os
import sys
import time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from mech.lab import Lab  # noqa: E402
from mech.view_lib import View  # noqa: E402


def watch(v, label, n=5, dt=0.3):
    rows = []
    for _ in range(n):
        time.sleep(dt)
        rows.append(v.get())
    print(label, [(r["x"], r["y"], r["dir"]) for r in rows])
    return rows


def main(pid):
    lab = Lab(pid)
    v = View(lab)
    out = {}
    print("cursor/window", v.cursor(), "game cursor", v.peek(0x1BD8F68, 0x1BD8F6C))
    v.edge(True)
    v.centre(199, 325)
    out["edge_on"] = watch(v, "edge on ")
    v.edge(False)
    v.centre(199, 325)
    out["edge_off"] = watch(v, "edge off")
    for vk, name in ((0x27, "right"), (0x28, "down"), (0x25, "left"), (0x26, "up")):
        v.centre(199, 325)
        v.key("down", vk)
        out[name] = watch(v, f"key {name:5}", n=3)
        v.key("up", vk)
    time.sleep(0.3)
    out["after_keys"] = watch(v, "keys up ", n=3)
    v.edge(True)
    return out


if __name__ == "__main__":
    main(int(sys.argv[1]))
