import ctypes, ctypes.wintypes as W
ctypes.windll.shcore.SetProcessDpiAwareness(2)
p = W.POINT(); ctypes.windll.user32.GetCursorPos(ctypes.byref(p)); print("real cursor", p.x, p.y)
