package com.wellorbetter.longscreenshot.capture

import com.wellorbetter.longscreenshot.core.PushStatus

/** Updated on the capture worker. Notify on the first gap even if scrolling stops. */
internal class CaptureFeedback {
    data class Update(val render: Boolean, val warn: Boolean)
    private var shown: PushStatus? = null
    private var lastUi = 0L
    private var lastWarning = -1200L
    val partial get() = shown == PushStatus.GAP_DETECTED || shown == PushStatus.INVALID

    fun reset() {
        shown = null
        lastUi = 0L
        lastWarning = -1200L
    }

    fun accept(status: PushStatus, now: Long): Update {
        val changed = status != shown
        val render = changed || (status == PushStatus.APPENDED && now - lastUi >= 140)
        if (render) lastUi = now
        shown = status
        val warn = changed && partial && now - lastWarning >= 1200
        if (warn) lastWarning = now
        return Update(render, warn)
    }
}
