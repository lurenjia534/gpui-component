#!/usr/bin/env python3
"""Reproducible benchmark, callgrind instruction counter, and frame-equivalence check
for PRs #4206 (x-scale reuse) and #4207 (single candle layer), across both the
default GPUI backend and GPUI Fast.
"""
from __future__ import annotations

import json
import os
from pathlib import Path
import statistics
import subprocess
import sys

ROOT = Path(__file__).resolve().parent
BIN = ROOT / "bin"


def run_bench(
    binary: str,
    sizes: str,
    labels: str,
    scenarios: str,
    warmup: int,
    frames: int,
    pin_cpu: str | None = "2",
    verify_quads: bool = False,
) -> list[dict]:
    env = dict(os.environ)
    env.update(
        {
            "CANDLE_VARIANT": binary,
            "CANDLE_SIZES": sizes,
            "CANDLE_LABELS": labels,
            "CANDLE_SCENARIOS": scenarios,
            "CANDLE_WARMUP": str(warmup),
            "CANDLE_FRAMES": str(frames),
        }
    )
    if verify_quads:
        env["CANDLE_VERIFY_QUADS"] = "1"
    cmd = [
        str(BIN / binary),
        "bench_candlestick_frames",
        "--ignored",
        "--nocapture",
        "--test-threads=1",
    ]
    if pin_cpu is not None:
        cmd = ["taskset", "-c", pin_cpu, *cmd]
    proc = subprocess.run(cmd, env=env, check=True, capture_output=True, text=True)
    records = []
    for line in proc.stdout.splitlines():
        if "CANDLE_JSON " in line:
            records.append(json.loads(line.split("CANDLE_JSON ", 1)[1]))
    return records


def callgrind_instructions(binary: str, n: int, scenario: str, frames: int) -> int:
    out_dir = ROOT / "callgrind"
    out_dir.mkdir(exist_ok=True)
    out = out_dir / f"{binary}-{n}-{scenario}-{frames}.out"
    env = dict(os.environ)
    env.update(
        {
            "CANDLE_VARIANT": binary,
            "CANDLE_SIZES": str(n),
            "CANDLE_LABELS": "budget10",
            "CANDLE_SCENARIOS": scenario,
            "CANDLE_WARMUP": "2",
            "CANDLE_FRAMES": str(frames),
        }
    )
    subprocess.run(
        [
            "valgrind",
            "--tool=callgrind",
            f"--callgrind-out-file={out}",
            str(BIN / binary),
            "bench_candlestick_frames",
            "--ignored",
            "--nocapture",
            "--test-threads=1",
        ],
        env=env,
        check=True,
        capture_output=True,
        text=True,
    )
    for line in out.read_text().splitlines():
        if line.startswith(("summary:", "totals:")):
            return int(line.split()[1])
    raise RuntimeError(f"missing summary in {out}")


def per_frame_ir(binary: str, n: int, scenario: str) -> float:
    lo = callgrind_instructions(binary, n, scenario, 4)
    hi = callgrind_instructions(binary, n, scenario, 12)
    return (hi - lo) / 8.0


def verify_4206_equivalence(backend: str) -> dict:
    base_bin = f"main-{backend}"
    cand_bin = f"x4206-{backend}"
    scenarios = (
        "redraw,hover,update,resize,appear-half,"
        "hover-resize,hover-update,hover-appear,hover-scale,hover-theme"
    )
    base_rows = run_bench(
        base_bin, "40,1000,10000", "budget10,story5", scenarios, 4, 24, verify_quads=True
    )
    cand_rows = run_bench(
        cand_bin, "40,1000,10000", "budget10,story5", scenarios, 4, 24, verify_quads=True
    )
    assert len(base_rows) == len(cand_rows) == 60
    total_frames = 0
    changing_cases = 0
    for b, c in zip(base_rows, cand_rows):
        key = (b["n"], b["labels"], b["scenario"])
        assert key == (c["n"], c["labels"], c["scenario"])
        assert b["frame_fps"] == c["frame_fps"], f"mismatch in {backend} {key}"
        assert b["quad_fingerprint"] == c["quad_fingerprint"], f"final quad mismatch in {backend} {key}"
        assert b["tooltip_frames"] == c["tooltip_frames"]
        total_frames += len(b["frame_fps"])
        if len(set(b["frame_fps"])) > 1:
            changing_cases += 1
    return {
        "backend": backend,
        "cases": len(base_rows),
        "frames_compared": total_frames,
        "dynamic_cases": changing_cases,
        "identical": True,
    }


def measure_alternated(binaries: list[str], sizes: str, scenarios: str, rounds: int = 5) -> dict:
    samples: dict[tuple[str, int, str], list[int]] = {}
    for _ in range(rounds):
        for binary in binaries:
            for row in run_bench(binary, sizes, "budget10", scenarios, 32, 200):
                key = (binary, row["n"], row["scenario"])
                samples.setdefault(key, []).append(row["median_ns"])
    summary = {}
    for (binary, n, scenario), vals in samples.items():
        summary[f"{binary}:{n}:{scenario}"] = {
            "median_ms": round(statistics.median(vals) / 1e6, 3),
            "runs_ms": [round(v / 1e6, 3) for v in vals],
        }
    return summary


def main() -> None:
    mode = sys.argv[1] if len(sys.argv) > 1 else "all"
    out: dict = {}

    if mode in ("all", "equiv"):
        print("Running #4206 1,440-frame equivalence on default and GPUI Fast...", flush=True)
        out["equiv_4206_default"] = verify_4206_equivalence("default")
        out["equiv_4206_fast"] = verify_4206_equivalence("fast")
        print("Equivalence passed:", out, flush=True)

    if mode in ("all", "timing"):
        print("Measuring GPUI Fast timings...", flush=True)
        out["timing_4206_fast"] = measure_alternated(
            ["main-fast", "x4206-fast"], "1000,10000", "redraw,hover", rounds=5
        )
        out["timing_4207_fast"] = measure_alternated(
            ["main-fast", "layer-fast"], "1000,10000", "redraw,hover", rounds=5
        )
        print("Measuring default GPUI timings...", flush=True)
        out["timing_4206_default"] = measure_alternated(
            ["main-default", "x4206-default"], "10000", "redraw,hover", rounds=3
        )
        out["timing_4207_default"] = measure_alternated(
            ["main-default", "layer-default"], "1000,10000", "redraw,hover", rounds=3
        )

    if mode in ("all", "callgrind"):
        print("Measuring GPUI Fast callgrind instruction counts...", flush=True)
        cg = {}
        for binary in ("main-fast", "x4206-fast", "layer-fast"):
            for n in (1000, 10000):
                for scenario in ("redraw", "hover"):
                    ir = per_frame_ir(binary, n, scenario)
                    cg[f"{binary}:{n}:{scenario}"] = ir
                    print(f"  {binary} {n} {scenario}: {ir:,.1f} Ir/frame", flush=True)
        out["callgrind_fast"] = cg

    out_file = ROOT / f"results-{mode}.json"
    out_file.write_text(json.dumps(out, indent=2) + "\n")
    print(f"Wrote {out_file}", flush=True)


if __name__ == "__main__":
    main()
