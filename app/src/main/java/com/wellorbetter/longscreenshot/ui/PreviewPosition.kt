package com.wellorbetter.longscreenshot.ui

internal data class PreviewPosition(val scale: Float, val centerX: Float, val centerY: Float)

internal fun previewPosition(w: Int, h: Int, viewportW: Int, viewportH: Int, overview: Boolean): PreviewPosition {
    val fitWidth = viewportW.toFloat() / w
    val fitHeight = viewportH.toFloat() / h
    val scale = if (overview) minOf(fitWidth, fitHeight) else maxOf(fitWidth, fitHeight)
    return PreviewPosition(scale, minOf(w / 2f, viewportW / (2 * scale)), minOf(h / 2f, viewportH / (2 * scale)))
}
