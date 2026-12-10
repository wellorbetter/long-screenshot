package com.wellorbetter.longscreenshot.ui

import android.content.Context
import android.graphics.Matrix
import android.util.AttributeSet
import android.view.GestureDetector
import android.view.MotionEvent
import android.view.ScaleGestureDetector
import androidx.appcompat.widget.AppCompatImageView

class PanPreviewView(context: Context, attrs: AttributeSet) : AppCompatImageView(context, attrs) {
    private val placement = Matrix()
    private var fitScale = 1f
    private var scale = 1f
    private var left = 0f
    private var top = 0f

    private val pinch = ScaleGestureDetector(context, object : ScaleGestureDetector.SimpleOnScaleGestureListener() {
        override fun onScale(detector: ScaleGestureDetector): Boolean {
            zoom(scale * detector.scaleFactor, detector.focusX, detector.focusY)
            return true
        }
    })

    private val gestures = GestureDetector(context, object : GestureDetector.SimpleOnGestureListener() {
        override fun onDown(e: MotionEvent) = true

        override fun onDoubleTap(e: MotionEvent): Boolean {
            zoom(if (scale <= fitScale * 1.05f) fitScale * 3f else fitScale, e.x, e.y)
            return true
        }

        override fun onScroll(first: MotionEvent?, current: MotionEvent, dx: Float, dy: Float): Boolean {
            if (!pinch.isInProgress && current.pointerCount == 1) {
                left -= dx
                top -= dy
                updateMatrix()
            }
            return true
        }
    })

    init {
        scaleType = ScaleType.MATRIX
        pinch.isQuickScaleEnabled = false
    }

    override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
        super.onSizeChanged(w, h, oldw, oldh)
        fit()
    }

    fun fit() {
        val image = drawable ?: return
        if (width == 0 || height == 0) return
        fitScale = minOf(
            width.toFloat() / image.intrinsicWidth,
            height.toFloat() / image.intrinsicHeight,
            1f,
        )
        scale = fitScale
        updateMatrix()
    }

    private fun zoom(target: Float, x: Float, y: Float) {
        val next = target.coerceIn(fitScale, maxOf(2f, fitScale * 5f))
        val ratio = next / scale
        left = x - (x - left) * ratio
        top = y - (y - top) * ratio
        scale = next
        updateMatrix()
    }

    private fun updateMatrix() {
        val image = drawable ?: return
        val w = image.intrinsicWidth * scale
        val h = image.intrinsicHeight * scale
        left = if (w <= width) (width - w) / 2 else left.coerceIn(width - w, 0f)
        top = if (h <= height) (height - h) / 2 else top.coerceIn(height - h, 0f)
        placement.setScale(scale, scale)
        placement.postTranslate(left, top)
        imageMatrix = placement
    }

    override fun onTouchEvent(event: MotionEvent): Boolean {
        pinch.onTouchEvent(event)
        gestures.onTouchEvent(event)
        return true
    }
}
