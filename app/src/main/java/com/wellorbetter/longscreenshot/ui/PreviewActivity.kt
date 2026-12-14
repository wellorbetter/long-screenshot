package com.wellorbetter.longscreenshot.ui

import android.content.Context
import android.content.Intent
import android.graphics.PointF
import com.davemorrissey.labs.subscaleview.ImageSource
import com.davemorrissey.labs.subscaleview.SubsamplingScaleImageView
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

        val image = findViewById<SubsamplingScaleImageView>(R.id.ivPreview)
        val mode = findViewById<MaterialButton>(R.id.btnPreviewMode)
        fun position(overview: Boolean) {
            val view = previewPosition(image.sWidth, image.sHeight, image.width, image.height, overview)
            image.maxScale = maxOf(3f, view.scale * 2)
            image.setScaleAndCenter(view.scale, PointF(view.centerX, view.centerY))
            mode.text = if (overview) "阅读" else "全图"
            mode.isSelected = overview
        }
        mode.setOnClickListener { position(!mode.isSelected) }
        image.setOnImageEventListener(object : SubsamplingScaleImageView.DefaultOnImageEventListener() {
            override fun onReady() {
                mode.isEnabled = true
                position(false)
            }

            override fun onImageLoadError(e: Exception) {
                Toast.makeText(this@PreviewActivity, "图片已移动或无法打开", Toast.LENGTH_LONG).show()
                finish()
            }
        })
        image.setImage(ImageSource.uri(uri))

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
            androidx.appcompat.app.AlertDialog.Builder(this)
                .setTitle("删除这张长截图？")
                .setNegativeButton("取消", null)
                .setPositiveButton("删除") { _, _ ->
                    if (MediaSaver.deleteUri(this, uri)) finish()
                    else Toast.makeText(this, "删除失败，原图仍保留", Toast.LENGTH_SHORT).show()
                }.show()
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
