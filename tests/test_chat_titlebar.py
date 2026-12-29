"""Check the actual composed title strip without invoking any chat actions."""
import ctypes as c
import ctypes.wintypes as w
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import time

from measure_scroll import TITLE, UI, view, window


def check(host, dock=0, ask=0, count=0):
    user = c.windll.user32
    user.SetProcessDPIAware()
    user.FindWindowW.restype = w.HWND
    user.FindWindowW.argtypes = [w.LPCWSTR, w.LPCWSTR]
    user.IsWindowVisible.argtypes = [w.HWND]
    user.GetWindowThreadProcessId.argtypes = [w.HWND, c.POINTER(w.DWORD)]
    user.GetClientRect.argtypes = [w.HWND, c.POINTER(w.RECT)]
    user.ClientToScreen.argtypes = [w.HWND, c.POINTER(w.POINT)]
    user.ChildWindowFromPointEx.argtypes = [w.HWND, w.POINT, w.UINT]
    user.ChildWindowFromPointEx.restype = w.HWND
    user.SendMessageW.argtypes = [w.HWND, w.UINT, w.WPARAM, w.LPARAM]
    user.GetDpiForWindow.argtypes = [w.HWND]
    with tempfile.NamedTemporaryFile(dir=UI, suffix=".mui", delete=False) as f:
        document = view(15)
        if dock:
            each = min(190, (dock - 154 - ask) // count)
            document = document.replace("  width: 1064\n", f"  width: {dock + 800}\n", 1)
            values = dict(dockWidth=dock, dockOpen=2, webTabs=count, webTabW=each,
                          webAskW=ask, webReady=1, webOn0=1, webTitle0='"Mikasa"')
            for key, value in values.items():
                document, n = re.subn(rf"mut {key} = signal\(.*\)", f"mut {key} = signal({value})", document)
                assert n == 1, key
        f.write(document.encode())
        source = Path(f.name)
    try:
        with subprocess.Popen([Path(host).resolve(), source], cwd=UI) as app:
            try:
                hwnd = window(user, app)
                time.sleep(3)
                rect = w.RECT()
                user.GetClientRect(hwnd, c.byref(rect))
                scale = user.GetDpiForWindow(hwnd) / 96
                def sample(offset, y):
                    pt = w.POINT(rect.right - round(offset * scale), round(y * scale))
                    child = user.ChildWindowFromPointEx(hwnd, pt, 3)
                    user.ClientToScreen(hwnd, c.byref(pt))
                    packed = (pt.x & 65535) | ((pt.y & 65535) << 16)
                    return child, user.SendMessageW(hwnd, 0x84, 0, packed), user.SendMessageW(child, 0x84, 0, packed)
                if dock:
                    tabs = [25 + i * each for i in range(count + 1)]
                    actions = [dock - 106 - ask // 2, dock - 71, dock - 37]
                    for y, points in [(74, tabs + actions), (115, [26, 61, 96, 148])]:
                        targets = [sample(dock - x, y)[0] for x in points]
                        assert all(targets) and len(set(targets)) == len(points), (dock, targets)
                    print("Browser controls are distinct at width", dock)
                    return
                hits = []
                for x in (277, 233, 189, 145):
                    rows = [sample(x, y) for y in (19, 25, 35, 50)]
                    print(x, rows)
                    hits.append(rows)
                empty = sample(385, 20)
                print("empty", empty)
                assert empty[1] == 2, "lost draggable space"
                assert len({row[0][0] for row in hits}) == 4
                for row in hits:
                    assert all(point == (row[0][0], 1, 1) for point in row), row
            finally:
                app.terminate()
    finally:
        source.unlink(missing_ok=True)


if __name__ == "__main__":
    check(sys.argv[1])
    check(sys.argv[1], 300, 32, 1)
    check(sys.argv[1], 600, 109, 4)
