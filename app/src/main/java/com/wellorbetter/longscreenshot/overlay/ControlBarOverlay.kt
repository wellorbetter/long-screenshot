package com.wellorbetter.longscreenshot.overlay

import android.content.Context
import android.graphics.Color
import android.graphics.PixelFormat
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.os.Build
import android.provider.Settings
import android.util.TypedValue
import android.text.TextUtils
import android.view.Gravity
import android.view.View
import android.view.WindowManager
import android.widget.LinearLayout
import android.widget.TextView
import com.wellorbetter.longscreenshot.core.ControlBarPosition
import com.wellorbetter.longscreenshot.core.Direction
import com.wellorbetter.longscreenshot.core.PushReport
import com.wellorbetter.longscreenshot.core.PushStatus

/**
 * Capture controls docked next to the status or navigation bar.
 * Two-stage workflow:
 *   READY     -> user navigates to any app, then taps "开始"
 *   CAPTURING -> user scrolls freely (vertical/horizontal), then taps "完成"
 */
class ControlBarOverlay(
    private val context: Context,
    private val position: ControlBarPosition,
    private val insetHeightPx: Int,
    private val onStart: () -> Unit,
    private val onFinish: () -> Unit,
    private val onCancel: () -> Unit,
) {
    private val wm = context.getSystemService(Context.WINDOW_SERVICE) as WindowManager
    private var rootView: LinearLayout? = null
    private var statusDot: View? = null
    private var infoText: TextView? = null
    private var primaryBtn: TextView? = null
    private var cancelBtn: TextView? = null
    private var capturing = false

    val occupiedHeightPx: Int
        get() = maxOf(insetHeightPx, dp(42))

    fun cropInsets(displayHeight: Int): Pair<Int, Int>? {
        val view = rootView ?: return null
        if (!view.isLaidOut) return null
        val location = IntArray(2)
        view.getLocationOnScreen(location)
        return if (position == ControlBarPosition.TOP) {
            (location[1] + view.height) to 0
        } else {
            0 to (displayHeight - location[1])
        }
    }

    fun show(): Boolean {
        if (!Settings.canDrawOverlays(context)) return false
        if (rootView != null) return true

        val barHeight = occupiedHeightPx
        val container = LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(dp(14), dp(2), dp(10), dp(2))
            background = GradientDrawable().apply {
                setColor(Color.argb(252, 20, 31, 48))
                setStroke(dp(1), Color.argb(28, 255, 255, 255))
                val r = dp(14).toFloat()
                cornerRadii = if (position == ControlBarPosition.TOP) {
                    floatArrayOf(0f, 0f, 0f, 0f, r, r, r, r)
                } else {
                    floatArrayOf(r, r, r, r, 0f, 0f, 0f, 0f)
                }
            }
        }

        val dot = View(context).apply {
            layoutParams = LinearLayout.LayoutParams(dp(8), dp(8)).apply {
                marginEnd = dp(8)
            }
            background = dotDrawable(COLOR_READY)
        }
        statusDot = dot
        container.addView(dot)

        val info = TextView(context).apply {
            text = "到目标页面后点开始"
            setTextColor(Color.parseColor("#F3F5F8"))
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 12.5f)
            typeface = Typeface.create("sans-serif-medium", Typeface.NORMAL)
            layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
            maxLines = 1
            ellipsize = TextUtils.TruncateAt.END
        }
        infoText = info
        container.addView(info)

        val btnCancel = makeActionChip("取消", Color.TRANSPARENT, Color.parseColor("#D1D5DB")) {
            onCancel()
        }
        cancelBtn = btnCancel
        container.addView(
            btnCancel,
            LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.WRAP_CONTENT,
                dp(38),
            ).apply { marginEnd = dp(8) },
        )

        val btnPrimary = makeActionChip("开始", COLOR_ACTION, COLOR_ACTION_INK) {
            if (capturing) onFinish() else onStart()
        }
        primaryBtn = btnPrimary
        container.addView(
            btnPrimary,
            LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.WRAP_CONTENT,
                dp(38),
            ),
        )

        val params = WindowManager.LayoutParams(
            WindowManager.LayoutParams.MATCH_PARENT,
            barHeight,
            WindowManager.LayoutParams.TYPE_APPLICATION_OVERLAY,
            WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE or
                WindowManager.LayoutParams.FLAG_LAYOUT_IN_SCREEN or
                WindowManager.LayoutParams.FLAG_LAYOUT_NO_LIMITS,
            PixelFormat.TRANSLUCENT,
        ).apply {
            gravity = if (position == ControlBarPosition.TOP) Gravity.TOP else Gravity.BOTTOM
            y = if (position == ControlBarPosition.TOP) insetHeightPx else 0
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
                layoutInDisplayCutoutMode =
                    WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES
            }
        }

        wm.addView(container, params)
        rootView = container
        return true
    }

    fun enterCapturingState() {
        capturing = true
        statusDot?.background = dotDrawable(COLOR_RECORDING)
        infoText?.text = "拖动页面以扩展截图"
        primaryBtn?.apply {
            text = "完成"
        }
    }

    fun update(report: PushReport) {
        if (!capturing) return
        val info = infoText ?: return
        val dot = statusDot ?: return

        val dirSymbol = when (report.direction) {
            Direction.DOWN -> "↓"
            Direction.UP -> "↑"
            Direction.RIGHT -> "→"
            Direction.LEFT -> "←"
            Direction.UNKNOWN -> ""
        }

        primaryBtn?.text = if (report.status == PushStatus.GAP_DETECTED || report.status == PushStatus.INVALID) "保存已截" else "完成"
        when (report.status) {
            PushStatus.GAP_DETECTED -> {
                dot.background = dotDrawable(COLOR_WARN)
                info.text = "未接上 · 慢慢拖回上一屏"
            }
            PushStatus.SCROLLED_BACK, PushStatus.UNCHANGED -> {
                dot.background = dotDrawable(COLOR_RECORDING)
                info.text = if (report.direction == Direction.UNKNOWN) {
                    "拖动页面以扩展截图"
                } else {
                    "$dirSymbol ${report.totalWidth} × ${report.totalHeight}"
                }
            }
            PushStatus.FIRST_FRAME -> {
                dot.background = dotDrawable(COLOR_RECORDING)
                info.text = "拖动页面以扩展截图"
            }
            PushStatus.APPENDED -> {
                dot.background = dotDrawable(COLOR_RECORDING)
                info.text = "$dirSymbol ${report.totalWidth} × ${report.totalHeight}"
            }
            PushStatus.INVALID -> {
                dot.background = dotDrawable(COLOR_WARN)
                info.text = "画面尺寸变了，请重新开始"
            }
        }
    }

    fun showSaving() {
        statusDot?.background = dotDrawable(COLOR_READY)
        infoText?.text = "正在保存…"
        primaryBtn?.visibility = View.GONE
        cancelBtn?.visibility = View.GONE
    }

    fun dismiss() {
        val view = rootView ?: return
        rootView = null
        statusDot = null
        infoText = null
        primaryBtn = null
        cancelBtn = null
        capturing = false
        try {
            wm.removeViewImmediate(view)
        } catch (_: Exception) {
        }
    }

    private fun makeActionChip(label: String, bgColor: Int, textColor: Int, onClick: () -> Unit): TextView {
        return TextView(context).apply {
            text = label
            gravity = Gravity.CENTER
            setTextColor(textColor)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 12f)
            typeface = Typeface.create("sans-serif-medium", Typeface.BOLD)
            setPadding(dp(14), 0, dp(14), 0)
            background = chipDrawable(bgColor)
            setOnClickListener { onClick() }
        }
    }

    private fun chipDrawable(color: Int) = GradientDrawable().apply {
        setColor(color)
        cornerRadius = dp(11).toFloat()
    }

    private fun dotDrawable(color: Int) = GradientDrawable().apply {
        shape = GradientDrawable.OVAL
        setColor(color)
    }

    private fun dp(value: Int): Int =
        TypedValue.applyDimension(
            TypedValue.COMPLEX_UNIT_DIP,
            value.toFloat(),
            context.resources.displayMetrics,
        ).toInt()

    companion object {
        private val COLOR_READY = Color.parseColor("#A6C9FF")
        private val COLOR_ACTION = Color.parseColor("#D8E7FF")
        private val COLOR_ACTION_INK = Color.parseColor("#17315A")
        private val COLOR_RECORDING = Color.parseColor("#FE8988")
        private val COLOR_WARN = Color.parseColor("#F59E0B")
    }
}
