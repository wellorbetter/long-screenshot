# 改善 Android 首帧、接续、预览和保存体验

用户开始时获得初始画面，拼接失败可回拖，长图打开时文字可读，保存和删除有明确结果。

按开始动作连接图像流，将帧反馈抽离为独立状态。复用分块原图查看器，支持适宽、全图和缩放，修复删除与最近记录同步。

不增加隐式抓屏、后台上传或应用私有数据读取。

## 操作

准备后切到目标页面，点开始才连接图像流。缺口出现时先慢慢回拖到上一屏，提示消失后再接续。可以选择只保存已截部分。首次通知授权与屏幕授权按顺序出现。Android 8 和 9 在启动前还需要保存图片的权限。结果预览通过 [subsampling-scale-image-view](https://github.com/davemorrissey/subsampling-scale-image-view) 分块读取原图，打开即从头阅读，可切换全图、拖动和缩放。使用系统分享发送原始 PNG 文件即可带上拼接信息，也可选择 TimeTrace 手记核对文字。离开截图时务必点取消或完成。

## 验证

`bash scripts/build-rust.sh && bash gradlew testDebugUnitTest assembleDebug`。输入只用合成图和虚构文字。
