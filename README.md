# CandlestickChart verification evidence (#4206 and #4207)

Validation artifacts for:

- **#4206** — `chart: Lay a CandlestickChart's x scale out once per hovered frame`
- **#4207** — `chart: Draw a CandlestickChart's candles in one layer`

Baseline (`main`): `5aedca60` (`longbridge/gpui-kit`).
These files are validation evidence only; this orphan branch is not part of either code PR.

## Contents

- [`candlestick_bench.rs`](candlestick_bench.rs) — release CPU frame-building benchmark, 1,440-frame scene-hash verifier (`CANDLE_VERIFY_QUADS=1`), and 45-case painted-quad dumper (`CANDLE_DUMP_DIR=...`). Supports both default GPUI and `--no-default-features --features gpui-fast,test-support,inspector,decimal`.
- [`run_benchmarks.py`](run_benchmarks.py) — alternated CPU-pinned timing runner, Callgrind per-frame instruction counter, and 1,440-frame equivalence check across both backends.
- [`compare_45_cases.py`](compare_45_cases.py) — sweep-line verifier confirming that across all 45 cases (`40, 1000, 10000` candles × `budget10, story5, none` labels × `redraw, hover, update, resize, appear-half`), `#4207` draws the exact same visual quads with **0** overlapping-pair order inversions (out of up to 63,645 overlapping pairs per frame).
- [`native_fixture.rs`](native_fixture.rs) and [`capture_native.py`](capture_native.py) — real native X11 window fixture using `gpui_kit::init` and `gpui_kit::open_window`, exercising standard spacing hover + Tooltip text/shadow, overlapping candle bodies (`body_width_ratio = 1.35`), live X11 window resize (`1040×680` → `1240×740`) + appended data + Dark theme + zoomed base font (`18px`), partial left-to-right `reveal_mask` appear animation, and 10,000-candle native frame pacing.
- [`results-all.json`](results-all.json), [`results-callgrind.json`](results-callgrind.json), [`primitive-order-45-cases.json`](primitive-order-45-cases.json), [`native-verification.json`](native-verification.json) — recorded raw outputs.

## Native window pixel comparison (`ImageMagick compare -metric AE`)

Every captured native client window (`1040×680` and resized `1240×740`) matched `main` with **0 differing pixels** on both `#4206` and `#4207`:

| Scene | What is exercised | `main` vs `#4206` | `main` vs `#4207` | Screenshot |
| --- | --- | ---: | ---: | --- |
| `hover-standard` | 40 candles, x-axis labels, dashed grid, hover band, Tooltip text & drop shadow | 0 px | 0 px | ![hover-standard](hover-standard.png) |
| `hover-overlap` | 28 overlapping-body candles (`body_width_ratio = 1.35`), wick-before-body & neighbor order, hover Tooltip | 0 px | 0 px | ![hover-overlap](hover-overlap.png) |
| `dark-zoom-resized` | Live X11 resize to `1240×740`, Dark theme, `18px` base-font zoom, +8 appended candles, hover Tooltip | 0 px | 0 px | ![dark-zoom-resized](dark-zoom-resized.png) |
| `reveal-half` | In-progress left-to-right `reveal_mask` clipping standard & overlapping candle layers over full-width grid/axis | 0 px | 0 px | ![reveal-half](reveal-half.png) |

## Reproduce

1. Copy [`candlestick_bench.rs`](candlestick_bench.rs) to `crates/component/tests/candlestick_bench.rs` in worktrees of `main`, `#4206`, and `#4207`:

   ```sh
   # Default GPUI backend
   cargo test --locked --release -p gpui-component --test candlestick_bench -- --ignored --nocapture --test-threads=1

   # GPUI Fast backend
   cargo test --locked --release -p gpui-component --no-default-features --features gpui-fast,test-support,inspector,decimal --test candlestick_bench -- --ignored --nocapture --test-threads=1
   ```

2. Dump painted quads for `main` and `#4207` with `CANDLE_DUMP_DIR=/tmp/dump/main` and `CANDLE_DUMP_DIR=/tmp/dump/layer` (`CANDLE_LABELS=budget10,story5,none CANDLE_FRAMES=4`), then verify:

   ```sh
   python3 compare_45_cases.py /tmp/dump main layer
   ```

3. Replace `examples/hello_world/src/main.rs` with [`native_fixture.rs`](native_fixture.rs), build release binaries (`cargo build --locked --release -p hello_world` and `--features gpui-fast`) into `native-bin/`, and run `python3 capture_native.py` (requires `Xvfb`, `xwininfo`, and ImageMagick `import`/`compare`).
