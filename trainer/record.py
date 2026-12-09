#!/usr/bin/env python3
"""Record a game through shc-bridge: town state once a second, every command the game runs, your
buildings every 5 s, the lobby's no-rush and speed settings every 5 s, and (on Windows) a
screenshot of the game every 15 s into runs/<name>-shots/.
Also the no-rush clock: when a new game starts (the current one ends, a new one begins) it beeps
once, once more 1 minute before the end, and 3 times when NORUSH_MIN minutes of real time are up.

    python3 record.py runs/human-1.jsonl [seconds] [norush minutes, default 10] [game pid]

One JSON object per line: {"t": seconds since start, "state": {...}} or {"t": ..., "commands": [...]}.
Stops after `seconds` (default 900) or Ctrl+C.
"""
import json, os, subprocess, sys, time

SHC = (r"C:\Users\Mohammad\dev\shc-bridge\target\i686-pc-windows-msvc\release\shc.exe" if os.name == "nt"
       else "/mnt/c/Users/Mohammad/dev/shc-bridge/target/i686-pc-windows-msvc/release/shc.exe")

def beep(times, freq=880, ms=600):
    script = ";".join([f"[console]::beep({freq},{ms})"] * times)
    subprocess.Popen(["powershell.exe", "-NoProfile", "-Command", script],
                     stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

def main():
    out_path, secs = sys.argv[1], float(sys.argv[2]) if len(sys.argv) > 2 else 900
    norush = float(sys.argv[3]) if len(sys.argv) > 3 else 10
    phase, start, warned = "old", None, False   # old game -> menu -> new game (clock) -> done
    pid = sys.argv[4] if len(sys.argv) > 4 else os.environ.get("SHC_GAME")
    game = ["--game", pid] if pid else []
    p = subprocess.Popen([SHC, *game, "-"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, bufsize=1)
    def q(c):
        p.stdin.write(c + "\n"); p.stdin.flush()
        return json.loads(p.stdout.readline())
    q("watch on"); q("watch")  # start with an empty command log
    shots = None
    if os.name == "nt":
        try:
            import cv2
            from shcbot import window
            window.TARGET_PID = int(pid) if pid else None
            shots = os.path.splitext(out_path)[0] + "-shots"
            os.makedirs(shots, exist_ok=True)
        except Exception as e:  # screenshots are a bonus; recording goes on without them
            print("no screenshots:", e, flush=True)
    t0, last_slow, last_shot = time.time(), -99.0, -99.0
    with open(out_path, "a") as out:
        while time.time() - t0 < secs:
            t = round(time.time() - t0, 2)
            st = q("state")
            out.write(json.dumps({"t": t, "state": st}) + "\n")
            playing = bool(st.get("ok")) and st.get("year", 0) > 0
            if phase == "old" and not playing:
                phase = "menu"
            elif phase == "menu" and playing:
                phase, start = "clock", time.time()
                out.write(json.dumps({"t": t, "event": "norush start"}) + "\n"); beep(1, 660, 300)
            elif phase == "clock":
                left = norush * 60 - (time.time() - start)
                if not warned and left <= 60:
                    warned = True; beep(1, 660, 300)
                if left <= 0:
                    phase = "done"
                    out.write(json.dumps({"t": t, "event": "norush end", "state": st}) + "\n"); beep(3, 988, 700)
            if t - last_slow >= 5:
                last_slow = t
                out.write(json.dumps({"t": t, "buildings": q("buildings").get("buildings"),
                                      "settings": q("peek i32 24543916 24535480").get("values")}) + "\n")
            if shots and t - last_shot >= 15:
                last_shot = t
                try:
                    cv2.imwrite(os.path.join(shots, f"{int(t):05d}.png"), window.grab())
                except BaseException as e:
                    print("screenshot failed:", e, flush=True)
            cmds = q("watch").get("commands", [])
            if cmds:
                out.write(json.dumps({"t": t, "commands": cmds}) + "\n")
            out.flush()
            time.sleep(0.5 if phase == "clock" else 1)
    p.stdin.close()

if __name__ == "__main__":
    main()
