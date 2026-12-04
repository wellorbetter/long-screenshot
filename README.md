<div align="center">

# LongScreenshot

**No-root, manual-scroll horizontal & vertical long screenshot tool for Android**

免 Root · 自由手动滑动 · 横竖双向实时拼接（Kotlin + Rust JNI 引擎）

[![API](https://img.shields.io/badge/API-26%2B%20(Android%208--16)-brightgreen.svg)](https://developer.android.com/about/versions)
[![License](https://img.shields.io/badge/License-Apache%202.0-blue.svg)](LICENSE)
[![Core](https://img.shields.io/badge/Core-Rust%20JNI-orange.svg)](stitch-core)

</div>

---

## 为什么做这个项目

很多手机自带长截图只能“点一下等它自己慢吞吞滚一屏”，慢且遇到固定顶栏/底栏经常拼错；而市面上大部分工具又要求 Root 或开启无障碍服务。

**LongScreenshot v2** 采用了和系统手动截长屏一致的交互思路，但完全免 Root、免无障碍，并且**同时支持纵向长图和横向宽图**：

- **零 Root、零无障碍**：基于持久 `MediaProjection + ImageReader` 帧流（不录视频、不生成 mp4），适配 Android 8 ~ 16。
- **自由手动拖拽，四方向通吃**：授权后自动退回桌面进入待机态，切到任意 App 后点控制条「开始」即可上下左右自由滑动（`↓ / ↑ / → / ←` 自动锁定）；回滑忽略不重影，慢滑不误报。
- **两阶段 Rust 全景融合引擎 (`stitch-core`)**：`DirectByteBuffer` 零拷贝 30fps 追踪 + 关键帧直接精配准（0 漂移）+ 2D 静止区检测 + DP 最佳弯曲接缝 + 5 层拉普拉斯金字塔多频段融合，同时无痕搞定普通长页和带背景图/视差壁纸的页面，流式导出 PNG 防 OOM。
- **Material 3 + 原生级触发与完成体验**：
  - 支持 Android 12+ **Dynamic Color（莫奈动态取色）**与沉浸式边到边界面；
  - **SystemUI 下拉快捷开关（Quick Settings Tile）** + 可选**侧边半透明小按钮**（截图时自动隐藏不入镜）；
  - **不入镜控制条**贴合在状态栏或底部导航栏区域，正文 100% 无遮挡；
  - 结束后左下角弹出**悬浮缩略图卡片**（不打断当前 App），支持点击预览、一键分享、删除或侧滑关闭。

---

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
