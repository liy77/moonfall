"""Verify the checked-in output even on hosts without the native compiler."""
from pathlib import Path
import re

root = Path(__file__).resolve().parents[1]
src = (root / "native/engine.mika").read_text(encoding="utf-8")
out = (root / "app/plans.mika").read_text(encoding="utf-8")
rows = [[int(n) for n in row.split(", ")] for row in re.findall(r"^    \[([0-9, ]+)\],$", out, re.M)]
assert len(rows) == 27
plans = re.findall(r"recipe\((\d+), (\d{9})\)", src)
assert len(plans) == 20
for index, (slot, digits) in enumerate(plans):
    assert int(slot) == index + 1
    assert set(digits) <= set("012")
    assert rows[index] == list(map(int, digits)), slot
for mood in range(6):
    assert rows[20 + mood] == [32 * mood + t for t in range(32)]
assert rows[26] == list(range(217, 225)) * 4
print("All 20 patterns and 224 cyclic frames match.")
