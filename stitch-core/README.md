# 修复短距离滚动拼接并记录接续状态

在手机与电脑间复用同一拼接结果，识别固定栏、未接上的片段和已覆盖范围。

以合成界面逐行比对渲染结果。保留现有四向配准，将拼接范围和末帧状态写入 PNG 的 LongScreenshot 文本块。

不识别应用或用户，不将帧内容、文件路径、时间或设备信息写入元数据。

## 跨端数据

原始 PNG 的 tEXt 字段 LongScreenshot 保存版本 version、扩展画面的数量 frames（含首帧）、视口原点范围 extent（最小 x、最小 y、最大 x、最大 y）和 partial（最后一次采帧未接上或无效）。尺寸以 PNG 文件头为准。它不含原图序列或聊天信息。重新拼接需要保留分帧。第三方压缩可能移除字段，此时完整性未知。partial 为假只表示末帧已接续，不能保证所有像素均正确。

## 验证

`cargo test --locked --release --manifest-path stitch-core/Cargo.toml`。输入只用合成图和虚构文字。
