# 桌面长截图与跨端接续

桌面选择区域后手动滚动，也可选择按顺序排列的分帧或直接打开手机成图。

使用 Qt 选择区域和展示预览，Rust 子进程增量拼接。仅按用户选择读取 PNG，保留跨端拼接信息，允许取消和导出。

不启动常驻录屏或网络服务，不自动读取手机。

## 运行

从项目根目录在 Python 3.12 虚拟环境执行以下命令。需要 Rust 工具链和可用的桌面会话。

```sh
cargo build --locked --release --manifest-path stitch-core/Cargo.toml --bin longshot
python -m pip install -r desktop/requirements.txt
python -m desktop
```

先把目标窗口放在所选屏幕上，再框选要滚动的部分。为操作条预留空间，点开始再手动滚动。出现缺口时缓慢拖回。完成后可按阅读比例或全图检查，确认后另存。若操作系统禁止读取该屏幕，请使用有重叠的有序 PNG 分帧。系统权限、显示缩放及不同窗口管理器需分别核验。

手机截图可用系统分享或文件传输送到电脑。选择“打开手机原图”直接查看拼接状态，原样另存保留 [PNG 内的拼接信息](../stitch-core/README.md)。这不需要后台联机。聊天应用转码可能移除附加字段。若要调整拼接顺序，保留原始分帧，按显示顺序导入，缺口会指出出错帧号。

## 验证

安装 pytest，设置 QT_QPA_PLATFORM 为 offscreen，再执行以下命令。

`cargo build --release --manifest-path stitch-core/Cargo.toml --bin longshot && python -m pytest desktop/tests`。输入只用合成图和虚构文字。
