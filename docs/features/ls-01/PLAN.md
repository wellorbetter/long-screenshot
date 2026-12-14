# LS-01 · 修复短距离滚动拼接并记录接续状态

对应[需求规格](SPEC.md)。

## 实施

以合成界面逐行比对渲染结果。保留现有四向配准，将拼接范围和末帧状态写入 PNG 的 LongScreenshot 文本块。

## 验证

- A1　固定栏在短滚动中只保留一次，逐像素校验正文。
- A2　断帧与恢复状态可区分。
- A3　保留横向、二维、反向和视差场景回归。

以虚构数据执行 `cargo test --locked --release --manifest-path stitch-core/Cargo.toml`。实机和持续集成单独验收。
