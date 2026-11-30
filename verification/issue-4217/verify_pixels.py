"""Compare the unchanged control rows in the actual GPUI captures."""

import json
from pathlib import Path

from PIL import Image, ImageChops


root = Path(__file__).resolve().parent
names = [
    "ordinary",
    "untagged_hint",
    "unnecessary_hint",
    "deprecated_hint",
    "deprecated_warning",
    "both_tags",
    "overlapping_unnecessary",
    "untagged_error",
]
result = {}
for theme in ["light", "dark"]:
    before = Image.open(root / f"diagnostics-before-{theme}.png").convert("RGB")
    after = Image.open(root / f"diagnostics-after-{theme}.png").convert("RGB")
    assert before.size == after.size == (2240, 880)
    difference = ImageChops.difference(before, after)
    rows = {}
    # Each band contains the whole code row, its marks and its comment. The
    # title changes from "before" to "after" and is deliberately outside them.
    for index, name in enumerate(names):
        y = round(225 + index * 68.4)
        band = difference.crop((0, y, before.width, y + 62))
        pixels = band.tobytes()
        rows[name] = sum(any(pixels[i : i + 3]) for i in range(0, len(pixels), 3))
    for name in ["ordinary", "untagged_hint", "untagged_error"]:
        assert rows[name] == 0, (theme, name, rows[name])
    result[theme] = {
        "image_size": list(before.size),
        "changed_pixels_by_row": rows,
    }

expected = json.loads((root / "pixel-check.json").read_text())
assert result == expected
print(json.dumps(result, indent=2))
