package com.wellorbetter.longscreenshot.core

import java.nio.ByteBuffer

enum class Direction(val code: Int) {
    UNKNOWN(0),
    DOWN(1),
    UP(2),
    RIGHT(3),
    LEFT(4);

    companion object {
        fun from(code: Int): Direction = entries.firstOrNull { it.code == code } ?: UNKNOWN
    }
}

enum class PushStatus(val code: Int) {
    FIRST_FRAME(1),
    APPENDED(2),
    UNCHANGED(3),
    SCROLLED_BACK(4),
    GAP_DETECTED(5),
    INVALID(-1);

    companion object {
        fun from(code: Int): PushStatus = entries.firstOrNull { it.code == code } ?: INVALID
    }
}

data class PushReport(
    val status: PushStatus,
    val direction: Direction,
    val frameCount: Int,
    val totalWidth: Int,
    val totalHeight: Int,
)

data class FinishResult(
    val ok: Boolean,
    val width: Int,
    val height: Int,
    val frameCount: Int,
)

class NativeStitcher(
    cropTop: Int,
    cropBottom: Int,
    cropLeft: Int = 0,
    cropRight: Int = 0,
) : AutoCloseable {

    private var handle: Long = nativeCreate(cropTop, cropBottom, cropLeft, cropRight)
    private val reportBuf = IntArray(5)

    fun pushFrame(buffer: ByteBuffer, width: Int, height: Int, rowStride: Int): PushReport {
        val h = handle
        if (h == 0L) {
            return PushReport(PushStatus.INVALID, Direction.UNKNOWN, 0, 0, 0)
        }
        nativePushFrame(h, buffer, width, height, rowStride, reportBuf)
        return PushReport(
            status = PushStatus.from(reportBuf[0]),
            direction = Direction.from(reportBuf[1]),
            frameCount = reportBuf[2],
            totalWidth = reportBuf[3],
            totalHeight = reportBuf[4],
        )
    }

    fun finish(outPath: String, thumbPath: String): FinishResult {
        val h = handle
        if (h == 0L) return FinishResult(false, 0, 0, 0)
        val out = IntArray(4)
        nativeFinish(h, outPath, thumbPath, out)
        return FinishResult(
            ok = out[0] == 1,
            width = out[1],
            height = out[2],
            frameCount = out[3],
        )
    }

    override fun close() {
        val h = handle
        if (h != 0L) {
            handle = 0L
            nativeDestroy(h)
        }
    }

    companion object {
        init {
            System.loadLibrary("stitch_core")
        }

        @JvmStatic
        private external fun nativeCreate(
            cropTop: Int,
            cropBottom: Int,
            cropLeft: Int,
            cropRight: Int,
        ): Long

        @JvmStatic
        private external fun nativePushFrame(
            handle: Long,
            buffer: ByteBuffer,
            width: Int,
            height: Int,
            rowStride: Int,
            outReport: IntArray,
        ): Int

        @JvmStatic
        private external fun nativeFinish(
            handle: Long,
            outPath: String,
            thumbPath: String,
            outResult: IntArray,
        ): Int

        @JvmStatic
        private external fun nativeDestroy(handle: Long)
    }
}
