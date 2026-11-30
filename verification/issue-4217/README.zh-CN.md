# 诊断标签渲染：issue #4217

[English](README.md)

这些截图使用实际的 `gpui-base::input::Editor`、`DiagnosticSet`，以及
GPUI 的 Linux WGPU 离屏渲染器和 Mesa lavapipe。复现程序通过 Base
现有接口提供固定的语法高亮与浅色、深色配色，没有自行绘制诊断效果。
截图为 2240 × 880 像素，对应 1120 × 440 的逻辑窗口。

修改前的截图基于上游提交
`c7bdd8a243b06a0649501af4d7bfffef3d63317a`；修改后的截图使用修复提交
`7d8cf32b4f71de675e7aa2c009820d1efc136aa4`。两者使用 Rust 1.100.1
和仓库锁定的依赖，包括 GPUI Pre 0.3.14。

| 主题 | 修改前 | 修改后 |
| --- | --- | --- |
| 浅色 | ![修改前，浅色](diagnostics-before-light.png) | ![修改后，浅色](diagnostics-after-light.png) |
| 深色 | ![修改前，深色](diagnostics-before-dark.png) | ![修改后，深色](diagnostics-after-dark.png) |

## 覆盖的情况

八行依次展示普通代码、无标签 Hint、Unnecessary Hint、Deprecated Hint、
Deprecated Warning、同时带两种标签的 Hint、三条 Unnecessary Hint 重叠，
以及无标签 Error。

Unnecessary 保留语法颜色并只淡化一次；Deprecated 的删除线跟随文字颜色。
带标签的 Hint 不再绘制严重程度波浪线，更高严重程度仍保留该提示线。
两种标签可以同时生效。

普通代码、无标签 Hint、无标签 Error 三个对照行，在两种主题下的变化像素
均为零。逐行比较结果保存在 `pixel-check.json`。安装 Pillow 后可以重新核对：

```sh
python verification/issue-4217/verify_pixels.py
```

## 重新生成截图

在此证据分支的干净检出目录中，准备仓库所需的 Linux 构建依赖和可用的
WGPU 适配器，然后执行：

```sh
cp verification/issue-4217/diagnostic_tags_4217.rs crates/base/examples/
cargo run --locked -p gpui-base --example diagnostic_tags_4217 -- after /tmp/diagnostic-tags-after

git worktree add --detach ../gpui-tags-before c7bdd8a243b06a0649501af4d7bfffef3d63317a
cp verification/issue-4217/diagnostic_tags_4217.rs ../gpui-tags-before/crates/base/examples/
cargo run --locked --manifest-path ../gpui-tags-before/Cargo.toml -p gpui-base --example diagnostic_tags_4217 -- before /tmp/diagnostic-tags-before
```

复现程序仅保存在证据分支，不进入上游补丁。这些截图验证的是 Linux
离屏渲染，不代表已经验证 Windows、macOS 或原生桌面交互。

## 回归测试

以下初次验证使用上游 `c7bdd8a` 和对应的锁定依赖（GPUI Pre 0.3.14、
GPUI Fast 0.1.19）。

```sh
cargo test --locked -p gpui-base --lib diagnostic_tests
cargo test --locked -p gpui-base --lib input::element::
cargo test --locked -p gpui-base --lib --no-default-features --features gpui-fast input::element::
```

两个新增测试在未修复实现上均失败，修复后通过。覆盖四种严重程度，缺省、
空、未知、重复及组合标签，语法颜色和字体保留，UTF-8 范围，诊断重叠，
以及与应用装饰的组合。

默认后端的文字绘制组 103 项测试全部通过。GPUI Fast 上 101 项通过、4 项
既有测试失败；未修改的上游源码上同一组为 99 项通过、完全相同的 4 项失败，
断言结果也一致。新增的两项诊断测试均通过。测试名称与完整输出见
`fast-baseline-comparison.json` 和三个测试日志；没有将 GPUI Fast 的整组测试
表述为全部通过。

两个修改过的 Rust 文件均通过格式检查，
`cargo clippy --locked -p gpui-base --lib -- --deny warnings` 也通过。
加入 `--tests` 后，`resizable/resize_handle.rs` 和 `text/inline.rs` 中的
既有测试各报告一处 `redundant_clone`。在未修改上游源码上执行相同命令，
两处报告完全一致，详见 `clippy-baseline-comparison.json` 和 Clippy 日志。
日志中的绝对检出路径替换为 `<checkout>`。

## 上游 0.12.0 兼容性复测

准备 PR 期间，上游更新到 0.12.0，提交为
`7fa360ad951364126c9d76b4842e2765b054c19f`，依赖升级到 GPUI Pre 0.3.15
和 GPUI Fast 0.1.20。另建检出目录，在这个确切版本上应用原样的 PR 提交
`7d8cf32b4f71de675e7aa2c009820d1efc136aa4` 后重新验证。

默认后端再次 **103/103 通过**；Fast 为 **101 项通过、4 项失败**。
换回 0.12.0 上游原始实现，同组为 **99 项通过、相同的 4 项失败**，
失败名称和断言值完全一致。新增的两项诊断测试在两个后端上均通过。
0.12.0 上的生产库 Clippy（拒绝 warnings）也通过，完整输出见
`upstream-012-clippy-lib.txt`。

日志和对照结果见 `upstream-012-default-tests.txt`、`upstream-012-fast-tests.txt`、
`upstream-012-fast-baseline.txt` 和 `upstream-012-fast-comparison.json`。
上方截图仍为使用 GPUI Pre 0.3.14 生成的原始截图。

AI 协助：ChatGPT 编写补丁、测试和复现程序，执行构建与比较，并检查截图。
