"""Time scrolling in MoonFall's settings and Luna chat on a Windows Mocida host.

Run with --host PATH_TO_MUI_NATIVE. No account, voice capture or service is started.
"""
import argparse
import ctypes as c
from ctypes import wintypes as w
import json
import math
import os
from pathlib import Path
import re
import shutil
import statistics
import subprocess
import tempfile
import time

UI = Path(__file__).resolve().parents[1] / "ui"
TITLE = f"MoonFall scroll test {os.getpid()}"


VIEWS = {"text": (0, 2), "voice": (1, 5), "providers": (4, 2), "models": (5, 4), "chat": (15, 8),
         "recent": (15, 2), "compact": (15, 8), "picker": (15, 2)}


def view(tab, name="chat"):
    # The chat tab embeds shared components of its own. Benchmark the same
    # nested document as the desktop host, including the model picker.
    def expand(name, parents=()):
        if name in parents:
            raise ValueError(f"Recursive UI include: {name}")
        path = (UI / name).resolve()
        path.relative_to(UI.resolve())
        return re.sub(r'// @include "([^"]+)"',
                      lambda match: expand(match[1], parents + (name,)).rstrip("\n"),
                      path.read_text(encoding="utf-8"))

    source = expand("moonfall.mui")
    for before, after in [
        ('title: "MoonFall"', f'title: "{TITLE}"'),
        ("mut screen = signal(0)", "mut screen = signal(1)"),
        ("mut tab = signal(0)", f"mut tab = signal({tab})"),
    ]:
        if source.count(before) != 1:
            raise RuntimeError(f"Unexpected screen declaration {before}")
        source = source.replace(before, after)
    if tab == 0 and name == "text":
        values = {"provGroup": 1, "tCount": 14}
        for i in range(1, 15):
            values.update({f"tY{i}": 8 + (i-1)*46, f"tN{i}": f"Provedor {i}",
                           f"tI{i}": "assets/providers/openai.png", f"tK{i}": i % 2,
                           f"tR{i}": "Principal" if i == 1 else "", f"tP{i}": int(i == 1),
                           f"tS{i}": "Pronto" if i % 2 else "Falta a chave"})
        for key, value in values.items():
            source, n = re.subn(rf"(?m)^  mut {key} = signal\(.*\)$",
                                f"  mut {key} = signal({json.dumps(value)})", source)
            if n != 1:
                raise RuntimeError(f"Missing provider signal {key}")
    if tab == 15:
        # Use all available turns with fixed geometry. No live conversation
        # or provider is needed to exercise the bottom-anchored scroll area.
        values = {"chatCount": 16}
        for i in range(16):
            values.update({f"turnQuestion{i}": f"Pergunta de teste {i + 1}",
                           f"turnReply{i}": "Uma resposta de teste para medir a rolagem. " * 3,
                           f"turnName{i}": "Luna"})
        if name == "recent":
            values["recentCount"] = 16
            for i in range(16):
                values.update({f"recentName{i}": f"Conversa de teste {i+1}",
                               f"recentIcon{i}": "assets/providers/openai.png",
                               f"recentSelected{i}": int(i == 0)})
        if name == "compact":
            values["chatShift"] = 84
        if name == "picker":
            # The chooser has an independent inner scroll above the composer.
            values = {"chatPicker": 1, "menuCount": 14}
            for i in range(14):
                values.update({f"menuLabel{i}": f"Provedor {i + 1}",
                               f"menuModel{i}": "Modelo de teste",
                               f"menuIcon{i}": "assets/providers/openai.png"})
        for key, value in values.items():
            source, n = re.subn(rf"(?m)^  mut {key} = signal\(.*\)$",
                                f"  mut {key} = signal({json.dumps(value)})", source)
            if n != 1:
                raise RuntimeError(f"Missing chat signal {key}")
    return source


def window(user, app):
    for _ in range(1200):
        hwnd = user.FindWindowW(None, TITLE)
        if hwnd and user.IsWindowVisible(hwnd):
            pid = w.DWORD()
            user.GetWindowThreadProcessId(hwnd, c.byref(pid))
            if pid.value == app.pid:
                return hwnd
        if app.poll() is not None:
            raise RuntimeError("Settings preview exited")
        time.sleep(.05)
    raise RuntimeError("Settings window not found")


def measure(user, hwnd, log, name, travel, precision, isolated=False):
    client, point = w.RECT(), w.POINT()
    if not user.GetClientRect(hwnd, c.byref(client)) or not user.ClientToScreen(hwnd, c.byref(point)):
        raise RuntimeError("Cannot locate the settings pane")
    x, y = point.x + round(client.right * .63), point.y + client.bottom // 2
    if name == "recent":
        x = point.x + round(client.right * 126 / 1064)
        y = point.y + round(client.bottom * 343 / 600)
    if name == "picker":
        x = point.x + round(client.right * .44)
        y = point.y + round(client.bottom * .48)
    location = (x & 65535) | ((y & 65535) << 16)
    start = log.stat().st_size if log.exists() else 0
    if isolated:
        # Sample separately so idle time cannot leak into the sustained benchmark.
        # Both sustained sequences end at the top. Measure from the first render
        # to the last render of a single downward detent.
        if not user.PostMessageW(hwnd, 0x020A, (-120 & 65535) << 16, location):
            raise RuntimeError("WM_MOUSEWHEEL failed")
        time.sleep(.7)
        with log.open("rb") as f:
            f.seek(start)
            intervals = [float(row.split()[1]) for row in f if row.startswith(b"interval ")]
            f.seek(start)
            render_count = sum(row.startswith(b"render ") for row in f)
        if len(intervals) < 2 or render_count < 2:
            raise RuntimeError("Recent list did not move")
        if len(intervals) == render_count:
            intervals.pop(0)  # interval from the previous, idle frame
        print(f"recent detent active intervals={sum(intervals):.1f} ms")
        return
    # Reverse before reaching the edge, otherwise we would time an idle window.
    count, step, pause = (10, 12, .008) if precision else (1, 120, .045)
    began = deadline = time.perf_counter()
    for i in range(2 * travel * count * math.ceil(16 / travel)):
        delta = step if i // (travel * count) % 2 else -step
        if name in ("chat", "compact"):
            delta = -delta
        if not user.PostMessageW(hwnd, 0x020A, (delta & 65535) << 16, location):
            raise RuntimeError("WM_MOUSEWHEEL failed")
        deadline = max(deadline + pause, time.perf_counter())
        time.sleep(max(0, deadline - time.perf_counter()))
    active = log.stat().st_size - start
    duration = time.perf_counter() - began
    time.sleep(.7)
    with log.open("rb") as f:
        f.seek(start)
        data = f.read()
        lines = data.decode().splitlines()
        paints = sum(s.startswith(b"paint ") for s in data[:active].splitlines())
    mode = "precision" if precision else "wheel"
    print(f"{name} {mode} ({client.right}x{client.bottom})", flush=True)
    print(f"  active paints={paints} duration={duration:.3f}s paints/s={paints / duration:.1f}")
    for key in ("interval", "render", "paint"):
        times = sorted(float(row.split()[1]) for row in lines if row.startswith(key + " "))
        if len(times) < 10:
            raise RuntimeError(f"Missing {key} samples. Check the host and scroll area.")
        if key == "interval":
            budget = 1000 / 143
            print(f"  intervals above {budget:.2f} ms (143 Hz)={sum(t > budget for t in times)}/{len(times)}")
        print(f"  {key:8} n={len(times):4} median={statistics.median(times):5.2f} "
              f"p95={times[math.ceil(.95 * len(times)) - 1]:5.2f} max={times[-1]:5.2f} ms "
              f">16.7ms={sum(v > 16.7 for v in times)}", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--host", default=os.getenv("MUI_NATIVE_BIN") or shutil.which("mui-native"))
    parser.add_argument("--view", choices=VIEWS, help="only exercise the specified view")
    parser.add_argument("--warmup", type=float, default=1.2, help="seconds to wait after first paint")
    parser.add_argument("--wheel-runs", type=int, default=1, help="wheel passes in the same window")
    args = parser.parse_args()
    if not math.isfinite(args.warmup) or args.warmup < 0 or args.wheel_runs < 1:
        parser.error("Use a nonnegative warmup and at least one wheel pass")
    if not args.host or not Path(args.host).is_file():
        parser.error("Pass --host PATH_TO_MUI_NATIVE")
    user = c.windll.user32
    user.SetProcessDPIAware()
    user.FindWindowW.restype = w.HWND
    user.FindWindowW.argtypes = [w.LPCWSTR, w.LPCWSTR]
    user.IsWindowVisible.argtypes = [w.HWND]
    user.GetWindowThreadProcessId.argtypes = [w.HWND, c.POINTER(w.DWORD)]
    user.GetClientRect.argtypes = [w.HWND, c.POINTER(w.RECT)]
    user.ClientToScreen.argtypes = [w.HWND, c.POINTER(w.POINT)]
    user.PostMessageW.argtypes = [w.HWND, w.UINT, w.WPARAM, w.LPARAM]
    with tempfile.TemporaryDirectory() as temp:
        env = dict(os.environ, MOCIDA_PROFILE="frames", TEMP=temp, TMP=temp)
        for name, (tab, travel) in VIEWS.items():
            if args.view and name != args.view:
                continue
            with tempfile.NamedTemporaryFile(dir=UI, suffix=".mui", delete=False) as f:
                document = Path(f.name)
            try:
                document.write_text(view(tab, name), encoding="utf-8")
                log = Path(temp) / "mocida-profile.log"
                initial = log.stat().st_size if log.exists() else 0
                with subprocess.Popen([Path(args.host).resolve(), document], cwd=UI, env=env) as app:
                    try:
                        hwnd = window(user, app)
                        # On a cold start Windows can show the window before the
                        # view has loaded. Require a completed frame first.
                        for _ in range(600):
                            if log.exists() and log.stat().st_size > initial:
                                break
                            if app.poll() is not None:
                                raise RuntimeError("Preview exited before drawing")
                            time.sleep(.1)
                        else:
                            raise RuntimeError("No frames logged by the native host")
                        time.sleep(args.warmup)
                        for _ in range(args.wheel_runs):
                            measure(user, hwnd, log, name, travel, False)
                        measure(user, hwnd, log, name, travel, True)
                        if name == "recent":
                            measure(user, hwnd, log, name, travel, False, isolated=True)
                    finally:
                        if app.poll() is None:
                            app.terminate()
            finally:
                document.unlink(missing_ok=True)


if __name__ == "__main__":
    main()
