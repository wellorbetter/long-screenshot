package com.wellorbetter.longscreenshot.overlay

import android.content.Context
import android.graphics.PixelFormat
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.InsetDrawable
import android.os.Build
import android.provider.Settings
import android.util.TypedValue
import android.text.TextUtils
import android.view.Gravity
import android.view.View
import android.view.WindowManager
import android.widget.ImageButton
import android.widget.LinearLayout
import android.widget.TextView
import androidx.core.view.doOnPreDraw
import com.wellorbetter.longscreenshot.R
import com.wellorbetter.longscreenshot.core.ControlBarPosition
import com.wellorbetter.longscreenshot.core.Direction
import com.wellorbetter.longscreenshot.core.PushReport
import com.wellorbetter.longscreenshot.core.PushStatus

/**
 * Capture controls docked next to the status or navigation bar.
 * Measure the actual edge before attaching the capture surface.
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
    private var cancelBtn: ImageButton? = null
    private var capturing = false

    val occupiedHeightPx: Int
        get() = dp(48)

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

    fun show(startImmediately: Boolean): Boolean {
        if (!Settings.canDrawOverlays(context)) return false
        if (rootView != null) return true

        val barHeight = occupiedHeightPx
        val container = LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(0, 0, dp(6), 0)
            background = GradientDrawable(
                GradientDrawable.Orientation.TOP_BOTTOM,
                intArrayOf(context.getColor(R.color.glass_top), context.getColor(R.color.glass_base)),
            ).apply {
                setStroke(dp(1), context.getColor(R.color.glass_rim))
                cornerRadius = dp(16).toFloat()
            }
        }

        val cancel = ImageButton(context).apply {
            contentDescription = "取消截图"
            setImageResource(R.drawable.ic_cancel_capture)
            setBackgroundResource(android.R.drawable.list_selector_background)
            setOnClickListener { onCancel() }
        }
        cancelBtn = cancel
        container.addView(cancel, LinearLayout.LayoutParams(dp(48), dp(48)))

        val dot = View(context).apply {
            layoutParams = LinearLayout.LayoutParams(dp(6), dp(6)).apply {
                marginEnd = dp(8)
            }
            background = dotDrawable(context.getColor(R.color.md_theme_primary))
        }
        statusDot = dot
        container.addView(dot)

        val info = TextView(context).apply {
            text = if (startImmediately) "准备中…" else "切到目标页面"
            setTextColor(context.getColor(R.color.ink_primary))
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 13f)
            typeface = Typeface.create("sans-serif-medium", Typeface.NORMAL)
            layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
            maxLines = 1
            ellipsize = TextUtils.TruncateAt.END
        }
        infoText = info
        container.addView(info)

        val btnPrimary = TextView(context).apply {
            text = "开始"
            gravity = Gravity.CENTER
            isSingleLine = true
            setTextColor(context.getColor(R.color.md_theme_onPrimaryContainer))
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 15f)
            typeface = Typeface.create("sans-serif-medium", Typeface.NORMAL)
            background = InsetDrawable(GradientDrawable().apply {
                setColor(context.getColor(R.color.md_theme_primaryContainer))
                cornerRadius = dp(10).toFloat()
            }, 0, dp(6), 0, dp(6))
            setOnClickListener { if (capturing) onFinish() else onStart() }
        }
        primaryBtn = btnPrimary
        container.addView(btnPrimary, LinearLayout.LayoutParams(dp(66), dp(48)))

        val params = WindowManager.LayoutParams(
            minOf(context.resources.displayMetrics.widthPixels - dp(20), dp(244)),
            barHeight,
            WindowManager.LayoutParams.TYPE_APPLICATION_OVERLAY,
            WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE or
                WindowManager.LayoutParams.FLAG_LAYOUT_IN_SCREEN or
                WindowManager.LayoutParams.FLAG_LAYOUT_NO_LIMITS,
            PixelFormat.TRANSLUCENT,
        ).apply {
            gravity = Gravity.CENTER_HORIZONTAL or if (position == ControlBarPosition.TOP) Gravity.TOP else Gravity.BOTTOM
            y = insetHeightPx + dp(4)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
                layoutInDisplayCutoutMode =
                    WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES
            }
        }

        if (startImmediately) {
            btnPrimary.visibility = View.INVISIBLE
            // Attaching during the consent dialog's exit captures the dialog as frame one.
            container.doOnPreDraw {
                val scale = Settings.Global.getFloat(
                    context.contentResolver, Settings.Global.TRANSITION_ANIMATION_SCALE, 1f,
                )
                val delay = context.resources.getInteger(android.R.integer.config_mediumAnimTime) * scale
                container.postDelayed({ if (container.isAttachedToWindow) onStart() }, delay.toLong())
            }
        }
        wm.addView(container, params)
        rootView = container
        return true
    }

    fun enterCapturingState() {
        capturing = true
        infoText?.text = "滑动页面"
        primaryBtn?.apply {
            visibility = View.VISIBLE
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

        val partial = report.status == PushStatus.GAP_DETECTED || report.status == PushStatus.INVALID
        primaryBtn?.text = if (partial) "存片段" else "完成"
        dot.background = dotDrawable(context.getColor(if (partial) R.color.warning_ink else R.color.md_theme_primary))
        info.text = when (report.status) {
            PushStatus.GAP_DETECTED -> "未接上，往回滑"
            PushStatus.INVALID -> "尺寸变化，请重截"
            PushStatus.FIRST_FRAME -> "滑动页面"
            PushStatus.APPENDED, PushStatus.SCROLLED_BACK, PushStatus.UNCHANGED -> {
                when (report.direction) {
                    Direction.UNKNOWN -> "滑动页面"
                    Direction.UP, Direction.DOWN -> "$dirSymbol  ${report.totalHeight} px"
                    Direction.LEFT, Direction.RIGHT -> "$dirSymbol  ${report.totalWidth} px"
                }
            }
        }
    }

    fun showSaving() {
        statusDot?.background = dotDrawable(context.getColor(R.color.md_theme_primary))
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
}
