<div align="center">

# LongScreenshot

**No-root, manual-scroll horizontal & vertical long screenshot tool for Android**

免 Root · 四向手动拼接（Kotlin + Rust JNI 引擎）

[![API](https://img.shields.io/badge/API-26%2B%20(Android%208--16)-brightgreen.svg)](https://developer.android.com/about/versions)
[![License](https://img.shields.io/badge/License-Apache%202.0-blue.svg)](LICENSE)
[![Core](https://img.shields.io/badge/Core-Rust%20JNI-orange.svg)](stitch-core)

</div>

---

## 为什么做这个项目

很多手机自带长截图只能“点一下等它自己慢吞吞滚一屏”，慢且遇到固定顶栏/底栏经常拼错；而市面上大部分工具又要求 Root 或开启无障碍服务。

**LongScreenshot v2** 采用了和系统手动截长屏一致的交互思路，但完全免 Root、免无障碍，并且**同时支持纵向长图和横向宽图**：

- **零 Root、零无障碍**：基于持久 `MediaProjection + ImageReader` 帧流（不录视频、不生成 mp4），适配 Android 8 ~ 16。
- **四向手动拖动**：在目标页点悬浮球，确认系统授权后直接上下左右拖动、折返和换向。点「完成」保存。回到已采集位置时不会重复拼入，同一张图里未经过的区域保留透明。
- **连续采帧与 Rust 拼接**：MediaProjection 帧流送入 JNI，相似列表优先匹配独特内容，其他画面保留二维配准、前景匹配和接缝融合。系统未提供可重叠画面时，界面会提示拖回上一段。
- **快捷入口与预览**：从悬浮球和系统快捷设置启动时，允许悬浮窗后可直接进入拼接。使用首页的「手动准备截图」可先切应用再点「开始」。控制条可停靠顶部或底部，导出时裁掉控制条所在边缘。完成后可从浮动缩略图打开预览，按阅读比例分块查看原图。详见 [Android 操作说明](app/README.md) 和 [拼接信息字段](stitch-core/README.md)。

---

## 电脑端

[桌面端](desktop/README.md) 可独立框选截图、拼接已有分帧，也能直接查看 Android 发来的 PNG 原图和接续状态。

## Agent 调用

[本机工具](agent/README.md)提供 PNG 拼接、完整性检查和需确认的选区请求。像素读取默认为关闭。

## 架构概览

```text
long-screenshot/
├── stitch-core/                      # 纯 Rust 拼接内核（可脱离 Android 跑 cargo test）
│   └── src/
│       ├── frame.rs                  # RGBA8888 (row_stride) 裁剪转 RGB24
│       ├── matcher.rs                # 固定栏检测 + 横竖 1D 投影粗搜 + 2D 网格精核
│       ├── session.rs                # 增量条带管理 + 回滑去重 + 断帧恢复
│       ├── encoder.rs                # 流式 PNG 编码 + 缩略图生成
│       └── jni_bridge.rs             # DirectByteBuffer 零拷贝 JNI 桥
├── scripts/
│   └── build-rust.sh                 # 一键交叉编译 arm64-v8a / armeabi-v7a / x86_64
└── app/                              # Kotlin + Coroutines
    └── src/main/java/com/wellorbetter/longscreenshot/
        ├── core/                     # NativeStitcher (JNI) / Prefs / MediaSaver
        ├── capture/                  # CaptureTriggerActivity / CaptureSessionService / QuickTileService
        ├── overlay/                  # ControlBarOverlay / FloatingButtonService / ResultThumbnailOverlay
        └── ui/                       # MainActivity / PreviewActivity
```

---

## 编译与测试

### 1. 运行 Rust 拼接核心离线测试（无需 Android 设备）

```bash
cd stitch-core
cargo test -- --nocapture
```

### 2. 交叉编译 Rust JNI 库并构建 APK

前置：JDK 17、Android SDK & NDK、Rust (`aarch64-linux-android` / `armv7-linux-androideabi` / `x86_64-linux-android`)。

```bash
rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android
./scripts/build-rust.sh
./gradlew assembleDebug
# 输出：app/build/outputs/apk/debug/app-debug.apk
```

---

## License

Apache License 2.0 — see [LICENSE](LICENSE).
