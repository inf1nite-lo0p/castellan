"""Screen capture and simple 'did something change here?' vision."""
import mss
import numpy as np

_sct = mss.MSS() if hasattr(mss, "MSS") else mss.mss()


def grab(region=None):
    """Return a BGR numpy image of the whole primary screen or of region=(x1, y1, x2, y2)."""
    if region is None:
        mon = _sct.monitors[1]
    else:
        x1, y1, x2, y2 = region
        mon = {"left": x1, "top": y1, "width": x2 - x1, "height": y2 - y1}
    img = np.asarray(_sct.grab(mon))  # BGRA
    return img[:, :, :3].copy()


def screen_size():
    mon = _sct.monitors[1]
    return mon["width"], mon["height"]


def box_around(x, y, w=70, h=50):
    return (x - w // 2, y - h // 2, x + w // 2, y + h // 2)


def change_score(before, after):
    """Mean absolute pixel difference (0..255). Walking peasants give ~2-8; a new building more."""
    return float(np.mean(np.abs(before.astype(np.int16) - after.astype(np.int16))))
