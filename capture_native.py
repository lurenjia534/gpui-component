#!/usr/bin/env python3
"""Run the native X11/Vulkan CandlestickChart fixture under an isolated Xvfb
server, drive live pointer hover and window resize via X11/XTest, capture PNG
screenshots for `main`, `#4206` and `#4207`, verify pixel-for-pixel equivalence,
and measure native 10,000-candle frame times (with text shaping + GPU submit).
"""
from __future__ import annotations

import ctypes
import json
import os
from pathlib import Path
import re
import subprocess
import time

ROOT = Path(__file__).resolve().parent
BIN = ROOT / "native-bin"
SHOTS = ROOT / "screenshots"
DISPLAY = ":99"

libX11 = ctypes.CDLL("libX11.so.6")
libXtst = ctypes.CDLL("libXtst.so.6")

libX11.XOpenDisplay.argtypes = [ctypes.c_char_p]
libX11.XOpenDisplay.restype = ctypes.c_void_p
libX11.XCloseDisplay.argtypes = [ctypes.c_void_p]
libX11.XFlush.argtypes = [ctypes.c_void_p]
libX11.XResizeWindow.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.c_uint, ctypes.c_uint]
libXtst.XTestFakeMotionEvent.argtypes = [
    ctypes.c_void_p,
    ctypes.c_int,
    ctypes.c_int,
    ctypes.c_int,
    ctypes.c_ulong,
]


def x_move(x: int, y: int) -> None:
    dpy = libX11.XOpenDisplay(DISPLAY.encode())
    assert dpy, f"failed to open {DISPLAY}"
    try:
        libXtst.XTestFakeMotionEvent(dpy, -1, x, y, 0)
        libX11.XFlush(dpy)
    finally:
        libX11.XCloseDisplay(dpy)


def x_resize(wid: int, w: int, h: int) -> None:
    dpy = libX11.XOpenDisplay(DISPLAY.encode())
    assert dpy, f"failed to open {DISPLAY}"
    try:
        libX11.XResizeWindow(dpy, wid, w, h)
        libX11.XFlush(dpy)
    finally:
        libX11.XCloseDisplay(dpy)


def find_client_window() -> tuple[int, int, int, int, int]:
    """Return (wid, x, y, w, h) for the GPUI client window (>600px wide)."""
    deadline = time.time() + 10.0
    while time.time() < deadline:
        out = subprocess.check_output(
            ["xwininfo", "-display", DISPLAY, "-root", "-tree"], text=True
        )
        for line in out.splitlines():
            m = re.search(
                r"(0x[0-9a-fA-F]+).*?\s(\d+)x(\d+)\+(-?\d+)\+(-?\d+)\s+\+(-?\d+)\+(-?\d+)",
                line,
            )
            if m:
                wid = int(m.group(1), 16)
                w, h = int(m.group(2)), int(m.group(3))
                rx, ry = int(m.group(6)), int(m.group(7))
                if 800 <= w <= 1400 and 500 <= h <= 900:
                    return wid, rx, ry, w, h
        time.sleep(0.1)
    raise RuntimeError("timed out waiting for GPUI client window on Xvfb")


def capture_scene(binary: str, scene: str, out_png: Path, hover_rel: tuple[int, int] | None, resize_to: tuple[int, int] | None = None) -> dict:
    env = dict(os.environ)
    env["DISPLAY"] = DISPLAY
    env["WAYLAND_DISPLAY"] = ""
    env["CANDLE_NATIVE_SCENE"] = scene
    x_move(5, 5)

    proc = subprocess.Popen(
        [str(BIN / binary)],
        env=env,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    )
    try:
        wid, rx, ry, w, h = find_client_window()
        time.sleep(0.6)
        if resize_to is not None:
            x_resize(wid, resize_to[0], resize_to[1])
            time.sleep(0.5)
            wid, rx, ry, w, h = find_client_window()
        if hover_rel is not None:
            # Sweep across a couple of points first so hover invalidation & resize settle cleanly
            x_move(rx + hover_rel[0] - 60, ry + hover_rel[1])
            time.sleep(0.25)
            x_move(rx + hover_rel[0], ry + hover_rel[1])
            time.sleep(0.45)
        else:
            x_move(5, 5)
            time.sleep(0.35)

        subprocess.run(
            ["import", "-display", DISPLAY, "-window", hex(wid), str(out_png)],
            check=True,
        )
        return {"window": hex(wid), "width": w, "height": h, "png": out_png.name}
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=3)
        except subprocess.TimeoutExpired:
            proc.kill()


def diff_pixels(a: Path, b: Path) -> int:
    proc = subprocess.run(
        ["compare", "-metric", "AE", str(a), str(b), "null:"],
        capture_output=True,
        text=True,
    )
    # ImageMagick writes the metric to stderr; exit code 0 = identical, 1 = dissimilar
    raw = (proc.stderr or proc.stdout).strip().split()[0]
    return int(float(raw))


def run_native_bench(binary: str) -> dict:
    out_json = ROOT / f"native-bench-{binary}.json"
    out_json.unlink(missing_ok=True)
    env = dict(os.environ)
    env["DISPLAY"] = DISPLAY
    env["WAYLAND_DISPLAY"] = ""
    env["CANDLE_NATIVE_SCENE"] = "bench-10000"
    env["CANDLE_NATIVE_OUT"] = str(out_json)
    subprocess.run(
        ["taskset", "-c", "2", str(BIN / binary)],
        env=env,
        check=True,
        timeout=90,
    )
    return json.loads(out_json.read_text())


def main() -> None:
    SHOTS.mkdir(parents=True, exist_ok=True)
    xvfb = subprocess.Popen(
        ["Xvfb", DISPLAY, "-screen", "0", "1440x960x24", "-ac", "+extension", "GLX"],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    time.sleep(0.8)
    try:
        scenes = [
            ("hover-standard", "hover", (430, 230), None),
            ("hover-overlap", "hover", (430, 545), None),
            ("dark-zoom-resized", "dark-zoom-updated", (560, 260), (1240, 740)),
            ("reveal-half", "reveal-half", None, None),
        ]
        meta: dict = {"screenshots": {}, "pixel_diffs": {}, "native_bench_10k": {}}
        for label, scene, hover_rel, resize_to in scenes:
            for variant in ("main-default", "x4206-default", "layer-default", "layer-fast"):
                png = SHOTS / f"{variant}-{label}.png"
                info = capture_scene(variant, scene, png, hover_rel, resize_to)
                meta["screenshots"][f"{variant}:{label}"] = info
                print(f"Captured {png.name} ({info['width']}x{info['height']})", flush=True)

            base_png = SHOTS / f"main-default-{label}.png"
            for cand in ("x4206-default", "layer-default"):
                cand_png = SHOTS / f"{cand}-{label}.png"
                ae = diff_pixels(base_png, cand_png)
                meta["pixel_diffs"][f"main-default_vs_{cand}:{label}"] = ae
                print(f"  Pixel diff main-default vs {cand} ({label}): {ae} px", flush=True)

        # Native 10,000-candle end-to-end window + text + GPU submit timing (2 alternated rounds)
        variants = ["main-default", "x4206-default", "layer-default", "main-fast", "x4206-fast", "layer-fast"]
        rounds: dict[str, list[dict]] = {v: [] for v in variants}
        for r in range(2):
            for v in variants:
                res = run_native_bench(v)
                rounds[v].append(res)
                print(f"Native bench round {r+1} {v}: {res}", flush=True)
        meta["native_bench_10k"] = rounds

        (ROOT / "native-verification.json").write_text(json.dumps(meta, indent=2) + "\n")
        print("Saved native-verification.json", flush=True)
    finally:
        xvfb.terminate()
        xvfb.wait(timeout=5)


if __name__ == "__main__":
    main()
