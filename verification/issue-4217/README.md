# Diagnostic tag rendering: issue #4217

[中文说明](README.zh-CN.md)

These captures use the production `gpui-base::input::Editor`, its real
`DiagnosticSet`, and GPUI's Linux WGPU offscreen renderer with Mesa lavapipe.
The small fixture supplies deterministic syntax highlighting and light/dark
palettes through the existing Base seams. It does not draw the diagnostic
effects itself. Captures are 2240 × 880 pixels (a 1120 × 440 logical window).

The before captures use upstream commit
`c7bdd8a243b06a0649501af4d7bfffef3d63317a`. The after captures use fix commit
`7d8cf32b4f71de675e7aa2c009820d1efc136aa4`. Both use Rust 1.100.1 and the
repository's locked dependencies, including GPUI Pre 0.3.14.

| Theme | Before | After |
| --- | --- | --- |
| Light | ![Before, light](diagnostics-before-light.png) | ![After, light](diagnostics-after-light.png) |
| Dark | ![Before, dark](diagnostics-before-dark.png) | ![After, dark](diagnostics-after-dark.png) |

## What the fixture covers

The eight rows show ordinary code, an untagged Hint, an Unnecessary Hint, a
Deprecated Hint, a Deprecated Warning, both tags on one Hint, three
overlapping Unnecessary Hints, and an untagged Error.

Unnecessary text retains its syntax hues and fades once. Deprecated text
receives a strike in its text color. Tagged Hints lose their severity
squiggle; higher severities retain it. The two tags can coexist.

The ordinary-code, untagged-Hint and untagged-Error control rows have zero
changed pixels in both themes. `pixel-check.json` records the per-row
comparison. Recheck the recorded images with Pillow installed:

```sh
python verification/issue-4217/verify_pixels.py
```

## Reproduce the captures

From a clean checkout of this evidence branch, with the repository's Linux
build dependencies and a working WGPU adapter:

```sh
cp verification/issue-4217/diagnostic_tags_4217.rs crates/base/examples/
cargo run --locked -p gpui-base --example diagnostic_tags_4217 -- after /tmp/diagnostic-tags-after

git worktree add --detach ../gpui-tags-before c7bdd8a243b06a0649501af4d7bfffef3d63317a
cp verification/issue-4217/diagnostic_tags_4217.rs ../gpui-tags-before/crates/base/examples/
cargo run --locked --manifest-path ../gpui-tags-before/Cargo.toml -p gpui-base --example diagnostic_tags_4217 -- before /tmp/diagnostic-tags-before
```

The screenshot fixture stays in the evidence branch; it is not part of the
upstream patch. These captures establish Linux offscreen rendering behavior,
not Windows/macOS or native desktop interaction coverage.

## Regression tests

The initial validation below uses upstream `c7bdd8a` and its locked
dependencies (GPUI Pre 0.3.14 and GPUI Fast 0.1.19).

```sh
cargo test --locked -p gpui-base --lib diagnostic_tests
cargo test --locked -p gpui-base --lib input::element::
cargo test --locked -p gpui-base --lib --no-default-features --features gpui-fast input::element::
```

Both new regression tests failed on the unchanged production implementation
and pass after the fix. They check all four severities with absent, empty,
unknown, repeated and combined tags; syntax color/font preservation; UTF-8
ranges; overlapping diagnostics; and application decoration composition.

The default backend's element group passes all 103 tests. With GPUI Fast,
101 pass and 4 existing tests fail. On unchanged upstream source the same
group has 99 passing tests and the exact same 4 failures, with the same
assertion values. The two extra passing tests are the new diagnostic tests.
See `fast-baseline-comparison.json` and the three test logs for the names and
full output. GPUI Fast's complete element group is not claimed to pass.

Formatting checks pass for both changed Rust files, and
`cargo clippy --locked -p gpui-base --lib -- --deny warnings` passes.
Including `--tests` reports two `redundant_clone` findings in existing tests
in `resizable/resize_handle.rs` and `text/inline.rs`. The identical command
reports the same two findings on unchanged upstream source; see
`clippy-baseline-comparison.json` and the Clippy logs. Absolute checkout paths in saved logs have been replaced with `<checkout>`.

## Upstream 0.12.0 compatibility recheck

While the PR was being prepared, upstream advanced to
`7fa360ad951364126c9d76b4842e2765b054c19f` (0.12.0), with GPUI Pre 0.3.15
and GPUI Fast 0.1.20. A separate checkout of that exact upstream commit
received a cherry-pick of the unchanged PR commit `7d8cf32b4f71de675e7aa2c009820d1efc136aa4`.

The default element group again passes **103/103**. Fast passes **101** with
the same **4** failures. Restoring the exact 0.12.0 upstream implementation
produces **99** passes and the identical four failure names and assertion
values. Both added diagnostic tests pass on both backends. Production-library
Clippy with warnings denied also passes against 0.12.0; see
`upstream-012-clippy-lib.txt`.

See `upstream-012-default-tests.txt`, `upstream-012-fast-tests.txt`,
`upstream-012-fast-baseline.txt` and `upstream-012-fast-comparison.json`.
The screenshots above remain the original GPUI Pre 0.3.14 captures.

AI assistance: ChatGPT wrote the patch, tests and fixture, performed the
builds and comparisons, and reviewed the screenshots.
