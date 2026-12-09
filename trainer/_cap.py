import ctypes, ctypes.wintypes as W, numpy as np, cv2
from shcbot import screen
ctypes.windll.shcore.SetProcessDpiAwareness(2)
u, g = ctypes.windll.user32, ctypes.windll.gdi32
h = u.FindWindowW(None, "Crusader")
cv2.imwrite("atlas/raw/win_screen.png", screen.grab((0, 0, 1024, 768)))
# PrintWindow: works even if other windows cover the game
hdc = u.GetWindowDC(h); mdc = g.CreateCompatibleDC(hdc); bmp = g.CreateCompatibleBitmap(hdc, 1024, 768)
g.SelectObject(mdc, bmp)
ok = u.PrintWindow(h, mdc, 2)  # PW_RENDERFULLCONTENT
class BIH(ctypes.Structure):
    _fields_ = [("biSize", W.DWORD), ("biWidth", W.LONG), ("biHeight", W.LONG), ("biPlanes", W.WORD), ("biBitCount", W.WORD),
                ("biCompression", W.DWORD), ("biSizeImage", W.DWORD), ("a", W.LONG), ("b", W.LONG), ("c", W.DWORD), ("d", W.DWORD)]
bi = BIH(ctypes.sizeof(BIH), 1024, -768, 1, 32, 0, 0, 0, 0, 0, 0)
buf = ctypes.create_string_buffer(1024 * 768 * 4)
g.GetDIBits(mdc, bmp, 0, 768, buf, ctypes.byref(bi), 0)
img = np.frombuffer(buf, np.uint8).reshape(768, 1024, 4)[:, :, :3]
cv2.imwrite("atlas/raw/win_print.png", img)
print("printwindow", ok, "mean", float(img.mean()))
print("foreground is game:", u.GetForegroundWindow() == h)
