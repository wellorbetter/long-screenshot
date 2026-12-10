package com.wellorbetter.longscreenshot.ui

import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.net.Uri
import android.os.Bundle
import android.widget.TextView
import android.widget.Toast
import androidx.activity.enableEdgeToEdge
import androidx.appcompat.app.AppCompatActivity
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import com.google.android.material.button.MaterialButton
import com.wellorbetter.longscreenshot.R
import com.wellorbetter.longscreenshot.capture.CaptureSessionService
import com.wellorbetter.longscreenshot.overlay.FloatingButtonService
import com.wellorbetter.longscreenshot.core.MediaSaver

class PreviewActivity : AppCompatActivity() {

    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        setContentView(R.layout.activity_preview)
        val root = findViewById<android.view.View>(R.id.previewRoot)
        ViewCompat.setOnApplyWindowInsetsListener(root) { v, insets ->
            val sys = insets.getInsets(WindowInsetsCompat.Type.systemBars())
            v.setPadding(sys.left, sys.top, sys.right, sys.bottom)
            insets
        }

        val uriStr = intent.getStringExtra(EXTRA_URI)
        val dims = intent.getStringExtra(EXTRA_DIMS).orEmpty()
        if (uriStr == null) {
            finish()
            return
        }
        val uri = Uri.parse(uriStr)

        findViewById<TextView>(R.id.tvPreviewTitle).text =
            dims.ifEmpty { "长截图预览" }

        val iv = findViewById<PanPreviewView>(R.id.ivPreview)
        val bmp = decodeSafeBitmap(uri)
        if (bmp != null) {
            iv.setImageBitmap(bmp)
            iv.fit()
        } else {
            Toast.makeText(this, "无法读取图片", Toast.LENGTH_SHORT).show()
        }

        findViewById<MaterialButton>(R.id.btnPreviewBack).setOnClickListener { finish() }
        findViewById<MaterialButton>(R.id.btnPreviewShare).setOnClickListener {
            val shareIntent = Intent(Intent.ACTION_SEND).apply {
                type = "image/png"
                putExtra(Intent.EXTRA_STREAM, uri)
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
            startActivity(Intent.createChooser(shareIntent, "分享长截图"))
        }
        findViewById<MaterialButton>(R.id.btnPreviewDelete).setOnClickListener {
            MediaSaver.deleteUri(this, uri)
            Toast.makeText(this, "已删除", Toast.LENGTH_SHORT).show()
            finish()
        }
    }

    override fun onStart() {
        super.onStart()
        FloatingButtonService.setTempHidden(this, true)
    }

    override fun onStop() {
        if (!CaptureSessionService.isRunning) {
            FloatingButtonService.setTempHidden(this, false)
        }
        super.onStop()
    }

    /**
     * Decodes ultra-tall/wide images with downsampling so the rendered Bitmap stays safely
     * under Android's OpenGL max texture dimension (~4096px).
     */
    private fun decodeSafeBitmap(uri: Uri): Bitmap? {
        return try {
            val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
            contentResolver.openInputStream(uri)?.use {
                BitmapFactory.decodeStream(it, null, bounds)
            }
            val maxDim = maxOf(bounds.outWidth, bounds.outHeight)
            var sample = 1
            while (maxDim / sample > 4096) {
                sample *= 2
            }
            val opts = BitmapFactory.Options().apply { inSampleSize = sample }
            contentResolver.openInputStream(uri)?.use {
                BitmapFactory.decodeStream(it, null, opts)
            }
        } catch (_: Exception) {
            null
        }
    }

    companion object {
        private const val EXTRA_URI = "uri"
        private const val EXTRA_DIMS = "dims"

        fun open(context: Context, uri: Uri, dimensions: String) {
            val intent = Intent(context, PreviewActivity::class.java).apply {
                putExtra(EXTRA_URI, uri.toString())
                putExtra(EXTRA_DIMS, dimensions)
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            context.startActivity(intent)
        }
    }
}
