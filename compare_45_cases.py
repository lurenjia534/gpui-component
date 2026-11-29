#!/usr/bin/env python3
"""Verify across all 45 CandlestickChart cases (3 sizes x 3 label modes x 5 scenarios)
that painting candles in one layer (#4207) draws the exact same visual quads and
never reverses the relative order of any two overlapping quads.
"""
from __future__ import annotations

from collections import Counter, defaultdict
import json
from pathlib import Path
import re
import sys

QUAD_RE = re.compile(
    r"^Quad \{ order: \d+, (border_style: .*bounds: Bounds \{ origin: Point \{ x: "
    r"([-\d.]+)px \(scaled\), y: ([-\d.]+)px \(scaled\) \}, size: Size \{ "
    r"([-\d.]+)px \(scaled\) × ([-\d.]+)px \(scaled\) \} \}, content_mask: ContentMask \{ "
    r"bounds: Bounds \{ origin: Point \{ x: ([-\d.]+)px \(scaled\), y: ([-\d.]+)px \(scaled\) \}, "
    r"size: Size \{ ([-\d.]+)px \(scaled\) × ([-\d.]+)px \(scaled\) \} \} \}.*)$"
)


def parse_file(path: Path) -> list[tuple[str, tuple[float, float, float, float]]]:
    items = []
    for line in path.read_text().splitlines():
        if not line.startswith("Quad "):
            continue
        m = QUAD_RE.match(line)
        if not m:
            raise ValueError(f"unparsed quad line in {path}: {line[:120]}")
        visual = m.group(1)
        bx, by, bw, bh, mx, my, mw, mh = (float(m.group(i)) for i in range(2, 10))
        x0 = max(bx, mx)
        y0 = max(by, my)
        x1 = min(bx + bw, mx + mw)
        y1 = min(by + bh, my + mh)
        items.append((visual, (x0, y0, x1, y1)))
    return items


def overlaps(a: tuple[float, float, float, float], b: tuple[float, float, float, float]) -> bool:
    return a[0] < b[2] and b[0] < a[2] and a[1] < b[3] and b[1] < a[3]


def check_case(before_path: Path, after_path: Path) -> dict:
    before = parse_file(before_path)
    after = parse_file(after_path)
    b_vis = [v for v, _ in before]
    a_vis = [v for v, _ in after]
    assert Counter(b_vis) == Counter(a_vis), f"quad multiset differs in {before_path.name}"

    exact_order = b_vis == a_vis

    # Map each visual quad occurrence (visual, occurrence_index) -> index in `after`
    occ_after: dict[tuple[str, int], int] = {}
    seen: Counter[str] = Counter()
    for idx, (v, _) in enumerate(after):
        occ_after[(v, seen[v])] = idx
        seen[v] += 1

    seen.clear()
    perm = []
    rects = []
    for v, rect in before:
        perm.append(occ_after[(v, seen[v])])
        rects.append(rect)
        seen[v] += 1

    # Sweep active x intervals sorted by x0 to check every overlapping pair in `before`
    order_by_x = sorted(range(len(rects)), key=lambda i: rects[i][0])
    active: list[int] = []
    overlapping_pairs = 0
    inversions = 0
    for idx in order_by_x:
        r = rects[idx]
        if r[2] <= r[0] or r[3] <= r[1]:
            continue
        active = [j for j in active if rects[j][2] > r[0]]
        for j in active:
            if overlaps(rects[j], r):
                overlapping_pairs += 1
                i1, i2 = (j, idx) if j < idx else (idx, j)
                # Identical visual quads swapped with each other produce identical pixels
                if b_vis[i1] != b_vis[i2] and perm[i1] > perm[i2]:
                    inversions += 1
        active.append(idx)

    assert inversions == 0, f"{inversions} overlapping inversions in {before_path.name}"
    return {
        "case": before_path.stem,
        "quads": len(before),
        "exact_order": exact_order,
        "overlapping_pairs": overlapping_pairs,
        "overlapping_inversions": inversions,
    }


def main() -> None:
    dump_root = Path(sys.argv[1])
    before_dir = dump_root / sys.argv[2]
    after_dir = dump_root / sys.argv[3]
    files = sorted(before_dir.glob("*.txt"))
    assert files, f"no dump files in {before_dir}"
    results = [check_case(f, after_dir / f.name) for f in files]
    exact = sum(1 for r in results if r["exact_order"])
    reordered = len(results) - exact
    max_overlaps = max(r["overlapping_pairs"] for r in results)
    summary = {
        "cases": len(results),
        "exact_order_cases": exact,
        "reordered_non_overlapping_cases": reordered,
        "max_overlapping_pairs_in_case": max_overlaps,
        "total_overlapping_inversions": sum(r["overlapping_inversions"] for r in results),
        "per_case": results,
    }
    out = Path("/tmp/candlestick-evidence/primitive-order-45-cases.json")
    out.write_text(json.dumps(summary, indent=2) + "\n")
    print(json.dumps({k: v for k, v in summary.items() if k != "per_case"}, indent=2))


if __name__ == "__main__":
    main()
