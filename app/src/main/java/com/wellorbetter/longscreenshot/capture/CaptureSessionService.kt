package com.wellorbetter.longscreenshot.capture

import android.app.Activity
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.graphics.PixelFormat
import android.hardware.display.DisplayManager
import android.hardware.display.VirtualDisplay
import android.media.ImageReader
import android.media.projection.MediaProjection
import android.media.projection.MediaProjectionManager
import android.os.Build
import android.os.Handler
import android.os.HandlerThread
import android.os.IBinder
import android.os.Looper
import android.os.SystemClock
import android.os.VibrationEffect
import android.os.Vibrator
import android.os.VibratorManager
import android.util.DisplayMetrics
import android.util.Log
import android.view.WindowManager
import android.widget.Toast
import com.wellorbetter.longscreenshot.core.ControlBarPosition
import com.wellorbetter.longscreenshot.core.MediaSaver
import com.wellorbetter.longscreenshot.core.NativeStitcher
import com.wellorbetter.longscreenshot.core.Prefs
import com.wellorbetter.longscreenshot.core.PushStatus
import com.wellorbetter.longscreenshot.overlay.ControlBarOverlay
import com.wellorbetter.longscreenshot.overlay.FloatingButtonService
import com.wellorbetter.longscreenshot.overlay.ResultThumbnailOverlay
import java.io.File
import java.util.concurrent.atomic.AtomicBoolean

/**
 * Foreground service owning a single persistent MediaProjection -> ImageReader stream.
 * Lifecycle:
 *   1. ACTION_PREPARE: starts stream & shows control bar in READY state (does NOT stitch yet).
 *      User switches to any target app and scrolls to the desired starting point.
 *   2. ACTION_BEGIN_STITCH (user taps "开始"): begins zero-copy feeding into Rust [NativeStitcher].
 *   3. ACTION_FINISH (user taps "完成"): exports PNG + thumbnail, saves to gallery, shows floating thumbnail card.
 */
class CaptureSessionService : Service() {

    private lateinit var prefs: Prefs
    private val mainHandler = Handler(Looper.getMainLooper())
    private var workerThread: HandlerThread? = null
    private var workerHandler: Handler? = null

    private var projection: MediaProjection? = null
    private var virtualDisplay: VirtualDisplay? = null
    private var imageReader: ImageReader? = null
    private var stitcher: NativeStitcher? = null
    private var controlBar: ControlBarOverlay? = null

    private var cropTop = 0
    private var cropBottom = 0

    private val recording = AtomicBoolean(false)
    private val finishing = AtomicBoolean(false)
    private var lastUiMs = 0L
    private var gapSinceMs = 0L
    private var lastStatus: PushStatus? = null
    private var lastGapVibrateMs = 0L

    private val projectionCallback = object : MediaProjection.Callback() {
        override fun onStop() {
            Log.i(TAG, "MediaProjection stopped by system")
            finishSession(save = recording.get())
        }
    }

    override fun onCreate() {
        super.onCreate()
        prefs = Prefs(this)
        createChannel()
        workerThread = HandlerThread("StitchWorker").apply { start() }
        workerHandler = Handler(workerThread!!.looper)
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            ACTION_BEGIN_STITCH -> {
                beginStitching()
                return START_NOT_STICKY
            }
            ACTION_FINISH -> {
                finishSession(save = true)
                return START_NOT_STICKY
            }
            ACTION_CANCEL -> {
                finishSession(save = false)
                return START_NOT_STICKY
            }
            ACTION_PREPARE -> {
                val resultCode = intent.getIntExtra(EXTRA_RESULT_CODE, Activity.RESULT_CANCELED)
                val resultData = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                    intent.getParcelableExtra(EXTRA_RESULT_DATA, Intent::class.java)
                } else {
                    @Suppress("DEPRECATION")
                    intent.getParcelableExtra(EXTRA_RESULT_DATA)
                }
                if (resultCode != Activity.RESULT_OK || resultData == null) {
                    stopSelf()
                    return START_NOT_STICKY
                }
                prepareSession(resultCode, resultData)
            }
        }
        return START_NOT_STICKY
    }

    private fun prepareSession(resultCode: Int, resultData: Intent) {
        isRunning = true
        recording.set(false)
        finishing.set(false)

        // Android 10-16: startForeground MUST precede getMediaProjection().
        val notif = buildNotification(isRecording = false)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            startForeground(
                NOTIF_ID,
                notif,
                ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION,
            )
        } else {
            startForeground(NOTIF_ID, notif)
        }

        val statusBarH = getSystemBarHeight("status_bar_height")
        val navBarH = getSystemBarHeight("navigation_bar_height")
        val barPos = prefs.controlBarPosition

        val bar = ControlBarOverlay(
            context = this,
            position = barPos,
            insetHeightPx = if (barPos == ControlBarPosition.TOP) statusBarH else navBarH,
            onStart = { beginStitching() },
            onFinish = { finishSession(save = true) },
            onCancel = { finishSession(save = false) },
        )
        val overlayShown = bar.show()
        if (overlayShown) {
            controlBar = bar
        }

        cropTop = if (barPos == ControlBarPosition.TOP && overlayShown) {
            statusBarH + bar.occupiedHeightPx
        } else {
            statusBarH
        }
        cropBottom = if (barPos == ControlBarPosition.BOTTOM && overlayShown) {
            navBarH + bar.occupiedHeightPx
        } else {
            navBarH
        }

        val (width, height, density) = getScreenMetrics()
        val mgr = getSystemService(Context.MEDIA_PROJECTION_SERVICE) as MediaProjectionManager
        val proj = mgr.getMediaProjection(resultCode, resultData)
        if (proj == null) {
            Toast.makeText(this, "无法获取屏幕捕获授权", Toast.LENGTH_SHORT).show()
            finishSession(save = false)
            return
        }
        projection = proj

        val handler = workerHandler!!
        proj.registerCallback(projectionCallback, handler)

        val reader = ImageReader.newInstance(width, height, PixelFormat.RGBA_8888, 3)
        imageReader = reader
        reader.setOnImageAvailableListener({ r -> onImageAvailable(r) }, handler)

        virtualDisplay = proj.createVirtualDisplay(
            "LongScreenshotStream",
            width,
            height,
            density,
            DisplayManager.VIRTUAL_DISPLAY_FLAG_AUTO_MIRROR,
            reader.surface,
            null,
            handler,
        )

        Log.i(TAG, "Capture session ready: ${width}x${height} cropTop=$cropTop cropBottom=$cropBottom")
    }

    private fun beginStitching() {
        if (!isRunning || finishing.get() || !recording.compareAndSet(false, true)) return

        val overlayInsets = controlBar?.cropInsets(getScreenMetrics().second)
        val top = overlayInsets?.first?.takeIf { it > 0 } ?: cropTop
        val bottom = overlayInsets?.second?.takeIf { it > 0 } ?: cropBottom
        Log.i(TAG, "Starting stitch cropTop=$top cropBottom=$bottom")

        workerHandler?.post {
            stitcher?.close()
            stitcher = NativeStitcher(cropTop = top, cropBottom = bottom)
            lastUiMs = 0L
            gapSinceMs = 0L
            lastStatus = null

            // Immediately grab the latest frame already sitting in ImageReader as Frame #1
            // so even if the screen is static right when user taps Start, Frame #1 is captured.
            imageReader?.let { consumeLatestImage(it) }
        }

        mainHandler.post {
            controlBar?.enterCapturingState()
            updateNotification(isRecording = true)
            vibrateLight(15L)
        }
    }

    private fun onImageAvailable(reader: ImageReader) {
        if (!recording.get() || finishing.get()) {
            // Drain buffer while in READY state so the queue always holds the freshest screen frame.
            try {
                reader.acquireLatestImage()?.close()
            } catch (_: Exception) {
            }
            return
        }
        consumeLatestImage(reader)
    }

    private fun consumeLatestImage(reader: ImageReader) {
        val image = try {
            reader.acquireLatestImage()
        } catch (_: Exception) {
            null
        } ?: return

        try {
            val now = SystemClock.uptimeMillis()

            val plane = image.planes[0]
            val t0 = SystemClock.elapsedRealtime()
            val report = stitcher?.pushFrame(
                buffer = plane.buffer,
                width = image.width,
                height = image.height,
                rowStride = plane.rowStride,
            ) ?: return
            val costMs = SystemClock.elapsedRealtime() - t0

            if (report.status == PushStatus.GAP_DETECTED) {
                if (gapSinceMs == 0L) gapSinceMs = now
                if (now - gapSinceMs < 280L) return
                if (now - lastGapVibrateMs > 1200L) {
                    lastGapVibrateMs = now
                    vibrateLight(25L)
                }
            } else {
                gapSinceMs = 0L
            }

            if (report.status != PushStatus.UNCHANGED || lastStatus == PushStatus.GAP_DETECTED) {
                Log.i(
                    TAG,
                    "frame status=${report.status} dir=${report.direction} count=${report.frameCount} size=${report.totalWidth}x${report.totalHeight} (${costMs}ms)",
                )
                if (report.status != lastStatus || now - lastUiMs >= 140L) {
                    lastStatus = report.status
                    lastUiMs = now
                    mainHandler.post { if (!finishing.get()) controlBar?.update(report) }
                }
            }
        } finally {
            image.close()
        }
    }

    private fun finishSession(save: Boolean) {
        if (!finishing.compareAndSet(false, true)) return
        val wasRecording = recording.getAndSet(false)
        isRunning = false

        val shouldSave = save && wasRecording
        mainHandler.post {
            if (shouldSave) controlBar?.showSaving() else controlBar?.dismiss()
        }

        workerHandler?.post {
            imageReader?.let { reader ->
                reader.setOnImageAvailableListener(null, null)
                if (shouldSave) consumeLatestImage(reader)
            }
            try { virtualDisplay?.release() } catch (_: Exception) {}
            try { imageReader?.close() } catch (_: Exception) {}
            try { projection?.unregisterCallback(projectionCallback) } catch (_: Exception) {}
            try { projection?.stop() } catch (_: Exception) {}
            virtualDisplay = null
            imageReader = null
            projection = null

            val capturedPartOnly = gapSinceMs != 0L
            val activeStitcher = stitcher
            stitcher = null

            if (!shouldSave || activeStitcher == null) {
                activeStitcher?.close()
                mainHandler.post {
                    controlBar?.dismiss()
                    controlBar = null
                    FloatingButtonService.setTempHidden(this, false)
                    shutdownService()
                }
                return@post
            }

            val outFile = File(cacheDir, "stitched_latest.png")
            val thumbFile = File(cacheDir, "thumb_latest.png")
            val tFinish = SystemClock.elapsedRealtime()
            val result = activeStitcher.finish(outFile.absolutePath, thumbFile.absolutePath)
            Log.i(
                TAG,
                "finish ok=${result.ok} size=${result.width}x${result.height} frames=${result.frameCount} (${SystemClock.elapsedRealtime() - tFinish}ms)",
            )
            activeStitcher.close()

            if (!result.ok) {
                mainHandler.post {
                    controlBar?.dismiss()
                    controlBar = null
                    Toast.makeText(this, "未捕获到有效画面", Toast.LENGTH_SHORT).show()
                    FloatingButtonService.setTempHidden(this, false)
                    shutdownService()
                }
                return@post
            }

            val savedUri = try {
                MediaSaver.savePngToGallery(this, outFile)
            } catch (e: Exception) {
                Log.e(TAG, "Save gallery failed", e)
                null
            } finally {
                outFile.delete()
            }

            mainHandler.post {
                controlBar?.dismiss()
                controlBar = null
                FloatingButtonService.setTempHidden(this, false)

                if (savedUri != null) {
                    if (capturedPartOnly) {
                        Toast.makeText(this, "已保存可拼接的部分", Toast.LENGTH_SHORT).show()
                    }
                    prefs.lastSavedUri = savedUri.toString()
                    prefs.lastThumbPath = thumbFile.absolutePath
                    prefs.lastDimensions = "${result.width}×${result.height}"

                    val overlay = ResultThumbnailOverlay(applicationContext)
                    val shown = overlay.show(
                        imageUri = savedUri,
                        thumbFile = thumbFile,
                        width = result.width,
                        height = result.height,
                        onDismissed = { shutdownService() },
                    )
                    if (!shown) {
                        Toast.makeText(
                            this,
                            "长截图已保存 (${result.width}×${result.height})",
                            Toast.LENGTH_LONG,
                        ).show()
                        shutdownService()
                    }
                } else {
                    Toast.makeText(this, "保存相册失败", Toast.LENGTH_SHORT).show()
                    shutdownService()
                }
            }
        }
    }

    private fun shutdownService() {
        stopForeground(STOP_FOREGROUND_REMOVE)
        stopSelf()
    }

    override fun onDestroy() {
        isRunning = false
        recording.set(false)
        controlBar?.dismiss()
        workerThread?.quitSafely()
        super.onDestroy()
    }

    override fun onBind(intent: Intent?): IBinder? = null

    private fun getScreenMetrics(): Triple<Int, Int, Int> {
        val wm = getSystemService(Context.WINDOW_SERVICE) as WindowManager
        val density = resources.displayMetrics.densityDpi
        return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            val bounds = wm.currentWindowMetrics.bounds
            Triple(bounds.width(), bounds.height(), density)
        } else {
            val metrics = DisplayMetrics()
            @Suppress("DEPRECATION")
            wm.defaultDisplay.getRealMetrics(metrics)
            Triple(metrics.widthPixels, metrics.heightPixels, metrics.densityDpi)
        }
    }

    private fun getSystemBarHeight(name: String): Int {
        val id = resources.getIdentifier(name, "dimen", "android")
        return if (id > 0) resources.getDimensionPixelSize(id) else 0
    }

    private fun vibrateLight(ms: Long) {
        try {
            val vibrator = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                (getSystemService(Context.VIBRATOR_MANAGER_SERVICE) as VibratorManager).defaultVibrator
            } else {
                @Suppress("DEPRECATION")
                getSystemService(Context.VIBRATOR_SERVICE) as Vibrator
            }
            vibrator.vibrate(VibrationEffect.createOneShot(ms, VibrationEffect.DEFAULT_AMPLITUDE))
        } catch (_: Exception) {
        }
    }

    private fun createChannel() {
        val ch = NotificationChannel(
            CHANNEL_ID,
            "长截图拼接",
            NotificationManager.IMPORTANCE_LOW,
        )
        getSystemService(NotificationManager::class.java).createNotificationChannel(ch)
    }

    private fun updateNotification(isRecording: Boolean) {
        getSystemService(NotificationManager::class.java)
            .notify(NOTIF_ID, buildNotification(isRecording))
    }

    private fun buildNotification(isRecording: Boolean): Notification {
        val cancelPi = PendingIntent.getService(
            this,
            2,
            Intent(this, CaptureSessionService::class.java).setAction(ACTION_CANCEL),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        val builder = Notification.Builder(this, CHANNEL_ID)
            .setContentTitle("LongScreenshot")
            .setSmallIcon(android.R.drawable.ic_menu_camera)
            .setOngoing(true)

        if (isRecording) {
            val finishPi = PendingIntent.getService(
                this,
                1,
                Intent(this, CaptureSessionService::class.java).setAction(ACTION_FINISH),
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
            )
            builder
                .setContentText("正在拼接，滑动页面后点「完成」保存")
                .addAction(Notification.Action.Builder(null, "完成", finishPi).build())
                .addAction(Notification.Action.Builder(null, "取消", cancelPi).build())
        } else {
            val beginPi = PendingIntent.getService(
                this,
                3,
                Intent(this, CaptureSessionService::class.java).setAction(ACTION_BEGIN_STITCH),
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
            )
            builder
                .setContentText("已就绪，切到目标页面后点「开始」")
                .addAction(Notification.Action.Builder(null, "开始", beginPi).build())
                .addAction(Notification.Action.Builder(null, "取消", cancelPi).build())
        }
        return builder.build()
    }

    companion object {
        private const val TAG = "LongSS"
        private const val CHANNEL_ID = "long_ss_capture"
        private const val NOTIF_ID = 2001

        const val ACTION_PREPARE = "com.wellorbetter.longscreenshot.CAPTURE_PREPARE"
        const val ACTION_BEGIN_STITCH = "com.wellorbetter.longscreenshot.CAPTURE_BEGIN"
        const val ACTION_FINISH = "com.wellorbetter.longscreenshot.CAPTURE_FINISH"
        const val ACTION_CANCEL = "com.wellorbetter.longscreenshot.CAPTURE_CANCEL"
        const val EXTRA_RESULT_CODE = "result_code"
        const val EXTRA_RESULT_DATA = "result_data"

        @Volatile
        var isRunning: Boolean = false
            private set
    }
}
