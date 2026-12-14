# LS-03 · 桌面长截图与跨端接续

对应[需求规格](SPEC.md)。

## 实施

使用 Qt 选择区域和展示预览，Rust 子进程增量拼接。仅按用户选择读取 PNG，保留跨端拼接信息，允许取消和导出。

## 验证

- A1　合成分帧与手机共用同一 Rust 核心。
- A2　接缝不可信时反馈缺口，不静默导出完整结果。
- A3　可导入已拼 PNG，读取状态，另存或取消。

以虚构数据执行 `cargo build --release --manifest-path stitch-core/Cargo.toml --bin longshot && python -m pytest desktop/tests`。实机和持续集成单独验收。
