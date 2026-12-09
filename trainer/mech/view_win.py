import ctypes, ctypes.wintypes as W, sys, json, struct
u=ctypes.windll.user32; g=ctypes.windll.gdi32
def hwnd_of(pid):
    out=[]
    @ctypes.WINFUNCTYPE(W.BOOL, W.HWND, W.LPARAM)
    def cb(h,l):
        p=W.DWORD(); u.GetWindowThreadProcessId(h, ctypes.byref(p))
        if p.value==pid and u.IsWindowVisible(h): out.append(h)
        return True
    u.EnumWindows(cb,0); return out
pid=int(sys.argv[1]); cmd=sys.argv[2]
hs=hwnd_of(pid)
if cmd=='info':
    r=W.RECT(); c=W.RECT(); pt=W.POINT(); u.GetCursorPos(ctypes.byref(pt))
    res=[]
    for h in hs:
        u.GetWindowRect(h,ctypes.byref(r)); u.GetClientRect(h,ctypes.byref(c))
        o=W.POINT(0,0); u.ClientToScreen(h,ctypes.byref(o))
        res.append(dict(hwnd=h, rect=[r.left,r.top,r.right,r.bottom], client=[c.right,c.bottom], origin=[o.x,o.y], iconic=bool(u.IsIconic(h)), fg=u.GetForegroundWindow()==h))
    print(json.dumps(dict(cursor=[pt.x,pt.y], windows=res)))
if cmd in ('down','up'):
    vk=int(sys.argv[3],0)
    for h in hs:
        if cmd=='down': u.PostMessageW(h,0x100,vk,1)
        else: u.PostMessageW(h,0x101,vk,0xC0000001)
    print(json.dumps(dict(posted=len(hs))))
if cmd=='key':
    # PostMessage WM_KEYDOWN/WM_KEYUP of one virtual key to this process's window only.
    vk=int(sys.argv[3],0)
    for h in hs:
        u.PostMessageW(h,0x100,vk,1); u.PostMessageW(h,0x101,vk,0xC0000001)
    print(json.dumps(dict(posted=len(hs))))
if cmd=='shot':
    # PrintWindow(PW_RENDERFULLCONTENT) of this process's window into a raw BGRA file: OUT (w,h in OUT.json)
    out=sys.argv[3]; h=hs[0]
    c=W.RECT(); u.GetClientRect(h,ctypes.byref(c)); w,hh=c.right,c.bottom
    hdc=u.GetDC(h); mdc=g.CreateCompatibleDC(hdc); bmp=g.CreateCompatibleBitmap(hdc,w,hh); g.SelectObject(mdc,bmp)
    ok=u.PrintWindow(h,mdc,3)
    class BIH(ctypes.Structure):
        _fields_=[('biSize',W.DWORD),('biWidth',W.LONG),('biHeight',W.LONG),('biPlanes',W.WORD),('biBitCount',W.WORD),('biCompression',W.DWORD),('biSizeImage',W.DWORD),('biXPelsPerMeter',W.LONG),('biYPelsPerMeter',W.LONG),('biClrUsed',W.DWORD),('biClrImportant',W.DWORD)]
    bi=BIH(); bi.biSize=ctypes.sizeof(BIH); bi.biWidth=w; bi.biHeight=-hh; bi.biPlanes=1; bi.biBitCount=32
    buf=ctypes.create_string_buffer(w*hh*4)
    g.GetDIBits(mdc,bmp,0,hh,buf,ctypes.byref(bi),0)
    open(out,'wb').write(buf.raw); open(out+'.json','w').write(json.dumps(dict(w=w,h=hh,ok=ok)))
    g.DeleteObject(bmp); g.DeleteDC(mdc); u.ReleaseDC(h,hdc)
    print(json.dumps(dict(w=w,h=hh,ok=ok)))
