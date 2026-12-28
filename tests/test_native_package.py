"""Drive the AOT programs over the same numeric signal stream used by Mocida."""
import subprocess
import sys
from pathlib import Path

RUNTIME = (Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).resolve().parents[1] / "dist/aot-preview") / "runtime"


def exchange(job, frames):
    data = "".join("".join(f"{k}={v}\n" for k, v in frame.items()) + "\n" for frame in frames)
    run = subprocess.run(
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
