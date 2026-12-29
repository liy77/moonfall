"""Drive the AOT programs over the same numeric signal stream used by Mocida."""
import hashlib
import subprocess
import sys
from pathlib import Path

RUNTIME = (Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).resolve().parents[1] / "dist/aot-preview/direct") / "runtime"


package = RUNTIME.parent
assert not list(package.glob("*.mika")) and not list(package.glob("*.sidecar"))
for image in [package / "MoonFall.exe", RUNTIME / "mikasa-rt.exe"]:
    with image.open("rb") as f:
        assert f.read(2) == b"MZ", image
assert (RUNTIME / "providers.exe").read_bytes()[:2] == b"MZ"
assert not (RUNTIME / "providers.mkp").exists()
assert (RUNTIME / "luna.exe").read_bytes()[:2] == b"MZ"
assert not (RUNTIME / "luna.mkp").exists()
for name in ["appearance", "preview"]:
    job = (RUNTIME / f"{name}.mkp").read_bytes()
    assert job[:8] == b"MIKAPKG1" and len(job) > 40, name
    assert hashlib.sha256(job[40:]).digest() == job[8:40], name


def exchange(job, frames):
    data = "".join("".join(f"{k}={v}\n" for k, v in frame.items()) + "\n" for frame in frames)
    run = subprocess.run(
        [RUNTIME / f"{job}.exe"] if job in ("providers", "luna") else
        [RUNTIME / "mikasa-rt.exe", "--timeout-seconds", "5", RUNTIME / f"{job}.mkp"],
        input=data.encode(), capture_output=True, timeout=12, check=True,
    )
    return run.stdout.decode().splitlines()


def results(lines):
    snapshot = {}
    for line in lines:
        if line.startswith("SET "):
            key, _, value = line[4:].partition(" ")
            snapshot[key] = value
        elif line == "COMMIT":
            yield snapshot.copy()


def roster(**changes):
    state = dict(rowOpen=0, serviceAdd=0, serviceRemove=0, restoreProviders=0, provGroup=1, editing=0)
    state.update({f"nativeSlot{i}": i if i <= 11 else 0 for i in range(1, 20)})
    state.update(changes)
    return state


frames = [
    roster(), roster(rowOpen=201), roster(editing=1, serviceRemove=1),
    roster(restoreProviders=2), roster(serviceAdd=6), roster(serviceAdd=6),
    roster(editing=1, serviceRemove=1), roster(serviceAdd=2),
]
states = list(results(exchange("providers", frames)))
assert len(states) == len(frames), len(states)
assert states[0]["dCount"] == "5" and states[0]["tCount"] == "6"
assert states[1]["editName"] == "Grok Build"
assert states[2]["tCount"] == "5" and states[2]["tRemoved"] == "1"
assert states[2]["dN1"] == "Grok Build" and states[2]["tN1"] != "Grok Build"
assert states[3]["tCount"] == "6" and states[3]["tRemoved"] == "0"
assert states[4]["tN7"] == "Ollama" and states[5]["tCount"] == "7"
assert states[6]["tCount"] == "6" and states[6]["editing"] == "0"
assert states[7]["tN7"] == "DeepSeek"
print("Native providers passed opening, removal, restore, add and deduplication")

frames = [dict(tab=14, screen=1, demoFace=i) for i in range(7, 17)]
frames.append(dict(tab=1, screen=1, demoFace=16))
lines = exchange("luna", frames)
assert lines == [f"SET lunaImage assets/luna/{i}.png" for i in range(10)], lines
print("Native Luna passed all stills and stops on tab change")

# Keep stdin open while waiting for two frames. A blocking second read would hang.
import threading
with subprocess.Popen([RUNTIME / "luna.exe"], stdin=subprocess.PIPE, stdout=subprocess.PIPE) as luna:
    watchdog = threading.Timer(8, luna.kill)
    watchdog.start()
    try:
        luna.stdin.write(b"tab=14\nscreen=1\ndemoFace=0\n\n")
        luna.stdin.flush()
        for number in range(2):
            assert luna.stdout.readline().strip() == f"SET lunaImage assets/luna/motion-{number:03}.png".encode()
        luna.stdin.close()
        assert luna.wait(timeout=3) == 0
    finally:
        watchdog.cancel()
        if luna.poll() is None:
            luna.kill()
print("Luna animates without input and exits on EOF")

frames = [
    dict(pillTheme=2, pillScreen=9, pillPos=1, uiTheme=2, tab=5),
    dict(pillTheme=1, pillScreen=0, pillPos=0, uiTheme=0, tab=5),
    dict(pillTheme=-1, pillScreen=99, pillPos=2, uiTheme=9, tab=0),
]
states = list(results(exchange("appearance", frames)))
assert len(states) == 3
assert int(states[0]["monitorCount"]) >= 1 and "pillScreen" not in states[0]
assert [s["pillInk"] for s in states] == ["1", "0", "0"]
assert all(states[2][key] == "0" for key in ("pillScreen", "pillTheme", "pillPos", "uiTheme"))
print("Native appearance passed display detection, ink and invalid preferences")
