package com.wellorbetter.longscreenshot.overlay

import android.annotation.SuppressLint
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.content.res.Configuration
import android.graphics.PixelFormat
import android.graphics.drawable.GradientDrawable
import android.os.Build
import android.os.IBinder
import android.provider.Settings
import android.util.TypedValue
import android.view.Gravity
import android.view.MotionEvent
import android.view.View
import android.view.WindowManager
import android.widget.ImageView
import androidx.core.content.ContextCompat
import com.wellorbetter.longscreenshot.R
import com.wellorbetter.longscreenshot.capture.CaptureTriggerActivity
import com.wellorbetter.longscreenshot.core.Prefs
import com.wellorbetter.longscreenshot.ui.MainActivity
import kotlin.math.abs

/**
 * Minimal edge-docked shutter trigger button.
 * Automatically hides while a capture session is active so it never appears in the screenshot.
 */
class FloatingButtonService : Service() {

    private lateinit var wm: WindowManager
    private lateinit var prefs: Prefs
    private var buttonView: ImageView? = null
    private var layoutParams: WindowManager.LayoutParams? = null

    override fun onCreate() {
        super.onCreate()
        wm = getSystemService(Context.WINDOW_SERVICE) as WindowManager
        prefs = Prefs(this)
        createChannel()
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            ACTION_STOP -> {
                prefs.floatingButtonEnabled = false
                removeButton()
                stopForeground(STOP_FOREGROUND_REMOVE)
                stopSelf()
                return START_NOT_STICKY
            }
            ACTION_TEMP_HIDE -> {
                buttonView?.visibility = View.GONE
                return START_STICKY
            }
            ACTION_TEMP_SHOW -> {
                if (prefs.floatingButtonEnabled) {
                    if (buttonView == null) attachButton()
                    buttonView?.visibility = View.VISIBLE
                }
                return START_STICKY
            }
        }

        if (!Settings.canDrawOverlays(this)) {
            stopSelf()
            return START_NOT_STICKY
        }

        val notif = buildNotification()
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            startForeground(NOTIF_ID, notif, ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE)
        } else {
            startForeground(NOTIF_ID, notif)
        }

        prefs.floatingButtonEnabled = true
        attachButton()
        return START_STICKY
    }

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        buttonView?.applyShutterColors()
    }

    private fun ImageView.applyShutterColors() {
        setColorFilter(getColor(R.color.md_theme_primary))
        background = GradientDrawable().apply {
            shape = GradientDrawable.OVAL
            colors = intArrayOf(getColor(R.color.glass_top), getColor(R.color.glass_base))
            setStroke(dp(1), getColor(R.color.glass_rim))
        }
    }

    @SuppressLint("ClickableViewAccessibility")
    private fun attachButton() {
        if (buttonView != null || !Settings.canDrawOverlays(this)) return

        val screenW = resources.displayMetrics.widthPixels
        val screenH = resources.displayMetrics.heightPixels
        val size = dp(48)

        val btn = ImageView(this).apply {
            setImageResource(R.drawable.ic_tile_capture)
            scaleType = ImageView.ScaleType.CENTER_INSIDE
            setPadding(dp(12), dp(12), dp(12), dp(12))
            contentDescription = "开始长截图"
            elevation = dp(4).toFloat()
            applyShutterColors()
        }

        val initialY = prefs.floatingButtonY.takeIf { it in 0..screenH } ?: (screenH / 2)
        val lp = WindowManager.LayoutParams(
            size,
            size,
            WindowManager.LayoutParams.TYPE_APPLICATION_OVERLAY,
            WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE,
            PixelFormat.TRANSLUCENT,
        ).apply {
            gravity = Gravity.TOP or Gravity.START
            x = if (prefs.floatingButtonRightSide) screenW - size - dp(8) else dp(8)
            y = initialY
        }

        var downRawX = 0f
        var downRawY = 0f
        var startX = 0
        var startY = 0
        var dragged = false

        btn.setOnTouchListener { v, ev ->
            when (ev.action) {
                MotionEvent.ACTION_DOWN -> {
                    downRawX = ev.rawX
                    downRawY = ev.rawY
                    startX = lp.x
                    startY = lp.y
                    dragged = false
                    v.alpha = 1f
                    true
                }
                MotionEvent.ACTION_MOVE -> {
                    val dx = (ev.rawX - downRawX).toInt()
                    val dy = (ev.rawY - downRawY).toInt()
                    if (abs(dx) > dp(6) || abs(dy) > dp(6)) {
                        dragged = true
                        lp.x = (startX + dx).coerceIn(0, screenW - size)
                        lp.y = (startY + dy).coerceIn(dp(48), screenH - size - dp(48))
                        wm.updateViewLayout(btn, lp)
                    }
                    true
                }
                MotionEvent.ACTION_UP -> {
                    v.alpha = 1f
                    if (!dragged) {
                        CaptureTriggerActivity.start(this, goHomeAfterGrant = false)
                    } else {
                        val snapRight = lp.x + size / 2 >= screenW / 2
                        lp.x = if (snapRight) screenW - size - dp(8) else dp(8)
                        wm.updateViewLayout(btn, lp)
                        prefs.floatingButtonRightSide = snapRight
                        prefs.floatingButtonY = lp.y
                    }
                    true
                }
                else -> false
            }
        }

        wm.addView(btn, lp)
        buttonView = btn
        layoutParams = lp
    }

    private fun removeButton() {
        val v = buttonView ?: return
        buttonView = null
        layoutParams = null
        try {
            wm.removeViewImmediate(v)
        } catch (_: Exception) {
        }
    }

    override fun onDestroy() {
        removeButton()
        super.onDestroy()
    }

    override fun onBind(intent: Intent?): IBinder? = null

    private fun createChannel() {
        val ch = NotificationChannel(
            CHANNEL_ID,
            "长截图快捷按钮",
            NotificationManager.IMPORTANCE_MIN,
        )
        getSystemService(NotificationManager::class.java).createNotificationChannel(ch)
    }

    private fun buildNotification(): Notification {
        val openPi = PendingIntent.getActivity(
            this,
            0,
            Intent(this, MainActivity::class.java),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        return Notification.Builder(this, CHANNEL_ID)
            .setContentTitle("悬浮球已开启")
            .setContentText("在目标页面点悬浮球开始截图")
            .setSmallIcon(android.R.drawable.ic_menu_camera)
            .setOngoing(true)
            .setContentIntent(openPi)
            .build()
    }

    private fun dp(value: Int): Int =
        TypedValue.applyDimension(
            TypedValue.COMPLEX_UNIT_DIP,
            value.toFloat(),
            resources.displayMetrics,
        ).toInt()

    companion object {
        private const val CHANNEL_ID = "long_ss_float_btn"
        private const val NOTIF_ID = 2002
        const val ACTION_START = "com.wellorbetter.longscreenshot.FLOAT_START"
        const val ACTION_STOP = "com.wellorbetter.longscreenshot.FLOAT_STOP"
        const val ACTION_TEMP_HIDE = "com.wellorbetter.longscreenshot.FLOAT_HIDE"
        const val ACTION_TEMP_SHOW = "com.wellorbetter.longscreenshot.FLOAT_SHOW"

        fun start(context: Context) {
            val intent = Intent(context, FloatingButtonService::class.java).apply {
                action = ACTION_START
            }
            ContextCompat.startForegroundService(context, intent)
        }

        fun stop(context: Context) {
            val intent = Intent(context, FloatingButtonService::class.java).apply {
                action = ACTION_STOP
            }
            context.startService(intent)
        }

        fun setTempHidden(context: Context, hidden: Boolean) {
            if (!Prefs(context).floatingButtonEnabled) return
            val intent = Intent(context, FloatingButtonService::class.java).apply {
                action = if (hidden) ACTION_TEMP_HIDE else ACTION_TEMP_SHOW
            }
            try {
                context.startService(intent)
            } catch (_: Exception) {
            }
        }
    }
}
