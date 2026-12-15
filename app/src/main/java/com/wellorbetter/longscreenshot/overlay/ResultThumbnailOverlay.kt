package com.wellorbetter.longscreenshot.overlay

import android.annotation.SuppressLint
import android.content.Context
import android.content.Intent
import android.graphics.BitmapFactory
import android.graphics.Color
import android.graphics.PixelFormat
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.provider.Settings
import android.util.TypedValue
import android.view.Gravity
import android.view.MotionEvent
import android.view.View
import android.view.WindowManager
import android.view.animation.DecelerateInterpolator
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView
import android.widget.Toast
import com.wellorbetter.longscreenshot.R
import com.wellorbetter.longscreenshot.core.MediaSaver
import com.wellorbetter.longscreenshot.ui.PreviewActivity
import java.io.File
import kotlin.math.abs

/**
 * Native-style bottom-left thumbnail confirmation card after saving a stitched screenshot.
 */
class ResultThumbnailOverlay(private val context: Context) {

    private val wm = context.getSystemService(Context.WINDOW_SERVICE) as WindowManager
    private val mainHandler = Handler(Looper.getMainLooper())
    private var cardView: View? = null
    private var dismissCallback: (() -> Unit)? = null
    private val autoDismissRunnable = Runnable { close() }

    @SuppressLint("ClickableViewAccessibility")
    fun show(
        imageUri: Uri,
        thumbFile: File?,
        width: Int,
        height: Int,
        onDismissed: () -> Unit = {},
    ): Boolean {
        if (!Settings.canDrawOverlays(context)) {
            onDismissed()
            return false
        }
        close()
        dismissCallback = onDismissed

        val card = LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(8), dp(8), dp(8), dp(8))
            elevation = dp(12).toFloat()
            background = GradientDrawable().apply {
                setColor(context.getColor(R.color.glass_top))
                cornerRadius = dp(16).toFloat()
                setStroke(dp(1), context.getColor(R.color.glass_rim))
            }
        }

        val thumbBitmap = thumbFile?.takeIf { it.exists() }?.let { BitmapFactory.decodeFile(it.absolutePath) }
        val imgView = ImageView(context).apply {
            scaleType = ImageView.ScaleType.FIT_CENTER
            if (thumbBitmap != null) {
                setImageBitmap(thumbBitmap)
            }
            clipToOutline = true
            background = GradientDrawable().apply {
                cornerRadius = dp(10).toFloat()
                setColor(context.getColor(R.color.surface_subtle))
            }
            layoutParams = LinearLayout.LayoutParams(dp(116), dp(136))
            contentDescription = "预览长截图"
            setOnClickListener {
                close()
                PreviewActivity.open(context, imageUri, "${width} × ${height}")
            }
        }
        card.addView(imgView)

        val dimText = TextView(context).apply {
            text = "${width} × ${height}"
            setTextColor(context.getColor(R.color.ink_secondary))
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 10.5f)
            gravity = Gravity.CENTER
            setPadding(0, dp(6), 0, dp(6))
        }
        card.addView(dimText)

        val actionsRow = LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER
        }

        val btnShare = makeButton("分享", context.getColor(R.color.md_theme_primaryContainer), context.getColor(R.color.md_theme_onPrimaryContainer)) {
            close()
            val shareIntent = Intent(Intent.ACTION_SEND).apply {
                type = "image/png"
                putExtra(Intent.EXTRA_STREAM, imageUri)
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            context.startActivity(
                Intent.createChooser(shareIntent, "分享长截图").addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
            )
        }
        val btnDelete = makeButton("删除", Color.TRANSPARENT, context.getColor(R.color.md_theme_error)) {
            val deleted = MediaSaver.deleteUri(context, imageUri)
            Toast.makeText(context, if (deleted) "已删除" else "未能删除", Toast.LENGTH_SHORT).show()
            if (deleted) close()
        }

        actionsRow.addView(
            btnShare,
            LinearLayout.LayoutParams(0, dp(48), 1f).apply { marginEnd = dp(6) },
        )
        actionsRow.addView(
            btnDelete,
            LinearLayout.LayoutParams(0, dp(48), 1f),
        )
        card.addView(actionsRow)

        val params = WindowManager.LayoutParams(
            WindowManager.LayoutParams.WRAP_CONTENT,
            WindowManager.LayoutParams.WRAP_CONTENT,
            WindowManager.LayoutParams.TYPE_APPLICATION_OVERLAY,
            WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE,
            PixelFormat.TRANSLUCENT,
        ).apply {
            gravity = Gravity.BOTTOM or Gravity.START
            x = dp(16)
            y = dp(48)
        }

        var downX = 0f
        card.setOnTouchListener { _, ev ->
            when (ev.action) {
                MotionEvent.ACTION_DOWN -> {
                    downX = ev.rawX
                    false
                }
                MotionEvent.ACTION_UP -> {
                    if (abs(ev.rawX - downX) > dp(44)) {
                        close()
                        true
                    } else {
                        false
                    }
                }
                else -> false
            }
        }

        card.alpha = 0f
        card.translationY = dp(18).toFloat()
        wm.addView(card, params)
        cardView = card
        card.animate()
            .alpha(1f)
            .translationY(0f)
            .setDuration(220)
            .setInterpolator(DecelerateInterpolator())
            .start()

        mainHandler.removeCallbacks(autoDismissRunnable)
        mainHandler.postDelayed(autoDismissRunnable, 6500L)
        return true
    }

    private fun close() {
        mainHandler.removeCallbacks(autoDismissRunnable)
        val view = cardView
        cardView = null
        if (view != null) {
            try {
                wm.removeViewImmediate(view)
            } catch (_: Exception) {
            }
        }
        val cb = dismissCallback
        dismissCallback = null
        cb?.invoke()
    }

    private fun makeButton(text: String, bgColor: Int, textColor: Int, onClick: () -> Unit): TextView {
        return TextView(context).apply {
            this.text = text
            gravity = Gravity.CENTER
            setTextColor(textColor)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 11.5f)
            typeface = Typeface.create("sans-serif-medium", Typeface.BOLD)
            background = GradientDrawable().apply {
                setColor(bgColor)
                cornerRadius = dp(8).toFloat()
            }
            setOnClickListener { onClick() }
        }
    }

    private fun dp(value: Int): Int =
        TypedValue.applyDimension(
            TypedValue.COMPLEX_UNIT_DIP,
            value.toFloat(),
            context.resources.displayMetrics,
        ).toInt()
}
