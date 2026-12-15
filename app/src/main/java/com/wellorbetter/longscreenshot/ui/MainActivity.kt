package com.wellorbetter.longscreenshot.ui

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.BitmapFactory
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.provider.Settings
import android.view.View
import android.widget.ImageView
import android.widget.TextView
import android.widget.Toast
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.appcompat.app.AppCompatActivity
import androidx.core.content.ContextCompat
import androidx.core.splashscreen.SplashScreen.Companion.installSplashScreen
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import com.google.android.material.button.MaterialButton
import com.google.android.material.button.MaterialButtonToggleGroup
import com.google.android.material.materialswitch.MaterialSwitch
import com.wellorbetter.longscreenshot.R
import com.wellorbetter.longscreenshot.capture.CaptureSessionService
import com.wellorbetter.longscreenshot.capture.CaptureTriggerActivity
import com.wellorbetter.longscreenshot.core.ControlBarPosition
import com.wellorbetter.longscreenshot.core.Prefs
import com.wellorbetter.longscreenshot.overlay.FloatingButtonService
import java.io.File

class MainActivity : AppCompatActivity() {

    private lateinit var prefs: Prefs
    private lateinit var bannerOverlayPerm: View
    private lateinit var btnOverlayPerm: MaterialButton
    private lateinit var switchFloatingBtn: MaterialSwitch
    private lateinit var toggleBarPos: MaterialButtonToggleGroup
    private lateinit var tvRecentHeader: View
    private lateinit var cardRecent: View
    private lateinit var ivRecentThumb: ImageView
    private lateinit var tvRecentDim: TextView

    private val enableFloating = registerForActivityResult(ActivityResultContracts.StartActivityForResult()) {
        if (Settings.canDrawOverlays(this)) enableFloatingButton()
    }
    private var afterNotification: (() -> Unit)? = null
    private val notifPermLauncher =
        registerForActivityResult(ActivityResultContracts.RequestPermission()) { _ ->
            val action = afterNotification
            afterNotification = null
            action?.invoke()
            refreshUi()
        }

    override fun onCreate(savedInstanceState: Bundle?) {
        installSplashScreen()
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        setContentView(R.layout.activity_main)
        prefs = Prefs(this)

        // An app update stops the service but preserves the user's switch.
        if (prefs.floatingButtonEnabled && Settings.canDrawOverlays(this) && !CaptureSessionService.isRunning) {
            FloatingButtonService.start(this)
        }

        val root = findViewById<View>(R.id.rootScroll)
        ViewCompat.setOnApplyWindowInsetsListener(root) { v, insets ->
            val sys = insets.getInsets(WindowInsetsCompat.Type.systemBars())
            v.setPadding(sys.left, sys.top, sys.right, sys.bottom)
            insets
        }

        bannerOverlayPerm = findViewById(R.id.bannerOverlayPerm)
        btnOverlayPerm = findViewById(R.id.btnOverlayPerm)
        switchFloatingBtn = findViewById(R.id.switchFloatingBtn)
        toggleBarPos = findViewById(R.id.toggleBarPos)
        tvRecentHeader = findViewById(R.id.tvRecentHeader)
        cardRecent = findViewById(R.id.cardRecent)
        ivRecentThumb = findViewById(R.id.ivRecentThumb)
        tvRecentDim = findViewById(R.id.tvRecentDim)

        findViewById<MaterialButton>(R.id.btnStartCapture).setOnClickListener {
            if (!Settings.canDrawOverlays(this)) {
                Toast.makeText(this, "请先开启悬浮窗权限，以便在桌面控制开始与完成", Toast.LENGTH_LONG).show()
                startActivity(overlaySettings())
                return@setOnClickListener
            }
            ensureNotificationPermThen {
                CaptureTriggerActivity.start(this, goHomeAfterGrant = true)
            }
        }

        btnOverlayPerm.setOnClickListener { startActivity(overlaySettings()) }

        toggleBarPos.check(
            if (prefs.controlBarPosition == ControlBarPosition.TOP) R.id.btnPosTop else R.id.btnPosBottom,
        )
        toggleBarPos.addOnButtonCheckedListener { _, checkedId, isChecked ->
            if (!isChecked) return@addOnButtonCheckedListener
            prefs.controlBarPosition = if (checkedId == R.id.btnPosTop) {
                ControlBarPosition.TOP
            } else {
                ControlBarPosition.BOTTOM
            }
        }

        val openRecent = View.OnClickListener {
            val uriStr = prefs.lastSavedUri ?: return@OnClickListener
            PreviewActivity.open(this, Uri.parse(uriStr), prefs.lastDimensions.orEmpty())
        }
        cardRecent.setOnClickListener(openRecent)
        findViewById<MaterialButton>(R.id.btnRecentPreview).setOnClickListener(openRecent)
    }

    override fun onResume() {
        super.onResume()
        refreshUi()
    }

    private fun refreshUi() {
        val hasOverlay = Settings.canDrawOverlays(this)
        bannerOverlayPerm.visibility = if (hasOverlay) View.GONE else View.VISIBLE

        switchFloatingBtn.setOnCheckedChangeListener(null)
        switchFloatingBtn.isChecked = hasOverlay && prefs.floatingButtonEnabled
        switchFloatingBtn.setOnCheckedChangeListener { _, isChecked ->
            if (isChecked) {
                if (!Settings.canDrawOverlays(this)) {
                    enableFloating.launch(overlaySettings())
                } else {
                    enableFloatingButton()
                }
            } else {
                FloatingButtonService.stop(this)
            }
        }

        val uriStr = prefs.lastSavedUri
        val thumbPath = prefs.lastThumbPath
        if (uriStr != null && thumbPath != null && File(thumbPath).exists()) {
            tvRecentHeader.visibility = View.VISIBLE
            cardRecent.visibility = View.VISIBLE
            ivRecentThumb.setImageBitmap(BitmapFactory.decodeFile(thumbPath))
            tvRecentDim.text = prefs.lastDimensions.orEmpty().replace(" · ", "\n")
        } else {
            tvRecentHeader.visibility = View.GONE
            cardRecent.visibility = View.GONE
        }
    }

    private fun overlaySettings() = Intent(
        Settings.ACTION_MANAGE_OVERLAY_PERMISSION,
        Uri.parse("package:$packageName"),
    )

    private fun enableFloatingButton() {
        ensureNotificationPermThen {
            prefs.floatingButtonEnabled = true
            FloatingButtonService.start(this)
            refreshUi()
        }
    }

    private fun ensureNotificationPermThen(action: () -> Unit) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
            ContextCompat.checkSelfPermission(this, Manifest.permission.POST_NOTIFICATIONS)
            != PackageManager.PERMISSION_GRANTED
        ) {
            afterNotification = action
            notifPermLauncher.launch(Manifest.permission.POST_NOTIFICATIONS)
            return
        }
        action()
    }
}
