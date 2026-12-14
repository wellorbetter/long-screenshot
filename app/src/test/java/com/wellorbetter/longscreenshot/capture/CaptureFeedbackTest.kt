package com.wellorbetter.longscreenshot.capture

import com.wellorbetter.longscreenshot.core.PushStatus
import com.wellorbetter.longscreenshot.ui.previewPosition
import org.junit.Assert.*
import org.junit.Test

class CaptureFeedbackTest {
    @Test fun oneGapIsVisibleUntilRecovered() {
        val f = CaptureFeedback()
        assertTrue(f.accept(PushStatus.FIRST_FRAME, 0).render)
        val lost = f.accept(PushStatus.GAP_DETECTED, 40)
        assertTrue(lost.render && lost.warn && f.partial)
        assertFalse(f.accept(PushStatus.GAP_DETECTED, 80).warn)
        assertTrue(f.accept(PushStatus.UNCHANGED, 100).render)
        assertFalse(f.partial)
        f.accept(PushStatus.INVALID, 121)
        assertTrue(f.partial)
        f.reset()
        assertFalse(f.partial)
    }

    @Test fun longImageOpensAtItsLeadingEdge() {
        val tall = previewPosition(1080, 32000, 540, 900, false)
        assertEquals(0.5f, tall.scale, 0.001f)
        assertEquals(900f, tall.centerY, 0.001f)
        val wide = previewPosition(30000, 900, 540, 900, false)
        assertEquals(270f, wide.centerX, 0.001f)
        assertEquals(16000f, previewPosition(1080, 32000, 540, 900, true).centerY, 0.001f)
    }
}
