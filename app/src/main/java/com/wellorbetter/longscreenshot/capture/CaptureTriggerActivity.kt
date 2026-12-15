package com.wellorbetter.longscreenshot.capture

import android.Manifest
import android.content.pm.PackageManager
import android.app.Activity
import android.content.Context
import android.content.Intent
import android.media.projection.MediaProjectionManager
import android.os.Build
import android.os.Bundle
import android.widget.Toast
import androidx.activity.result.contract.ActivityResultContracts
import androidx.appcompat.app.AppCompatActivity
import androidx.core.content.ContextCompat
import com.wellorbetter.longscreenshot.overlay.FloatingButtonService

/**
 * Transparent trampoline Activity that requests MediaProjection consent
 * and starts the capture on the target page after consent.
 * When launched from MainActivity (`goHomeAfterGrant = true`), automatically
 * returns to the home screen so the user can open any target app before tapping Start.
 */
class CaptureTriggerActivity : AppCompatActivity() {

    private var goHomeAfterGrant = false

    private val projectionLauncher =
        registerForActivityResult(ActivityResultContracts.StartActivityForResult()) { result ->
            if (result.resultCode == Activity.RESULT_OK && result.data != null) {
                val svcIntent = Intent(this, CaptureSessionService::class.java).apply {
                    action = CaptureSessionService.ACTION_PREPARE
                    putExtra(CaptureSessionService.EXTRA_ON_TARGET, !goHomeAfterGrant)
                    putExtra(CaptureSessionService.EXTRA_RESULT_CODE, result.resultCode)
                    putExtra(CaptureSessionService.EXTRA_RESULT_DATA, result.data)
                }
                ContextCompat.startForegroundService(this, svcIntent)

                if (goHomeAfterGrant) {
                    val home = Intent(Intent.ACTION_MAIN).apply {
                        addCategory(Intent.CATEGORY_HOME)
                        addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                    }
                    startActivity(home)
                }
            } else {
                Toast.makeText(this, "已取消", Toast.LENGTH_SHORT).show()
                FloatingButtonService.setTempHidden(this, false)
            }
            finish()
        }

    private val storageLauncher = registerForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        if (granted) requestProjection() else {
            Toast.makeText(this, "未获得保存权限，已取消截图", Toast.LENGTH_LONG).show()
            FloatingButtonService.setTempHidden(this, false)
            finish()
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        goHomeAfterGrant = intent.getBooleanExtra(EXTRA_GO_HOME, false)
        if (savedInstanceState != null) return

        if (CaptureSessionService.isRunning) {
            startService(
                Intent(this, CaptureSessionService::class.java).apply {
                    action = CaptureSessionService.ACTION_FINISH
                },
            )
            finish()
            return
        }

        FloatingButtonService.setTempHidden(this, true)

        if (Build.VERSION.SDK_INT <= Build.VERSION_CODES.P &&
            ContextCompat.checkSelfPermission(this, Manifest.permission.WRITE_EXTERNAL_STORAGE) != PackageManager.PERMISSION_GRANTED
        ) {
            storageLauncher.launch(Manifest.permission.WRITE_EXTERNAL_STORAGE)
        } else {
            requestProjection()
        }
    }

    private fun requestProjection() {
        val mgr = getSystemService(Context.MEDIA_PROJECTION_SERVICE) as MediaProjectionManager
        val intent = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            mgr.createScreenCaptureIntent(
                android.media.projection.MediaProjectionConfig.createConfigForDefaultDisplay(),
            )
        } else {
            mgr.createScreenCaptureIntent()
        }
        projectionLauncher.launch(intent)
    }

    companion object {
        private const val EXTRA_GO_HOME = "go_home"

        fun start(context: Context, goHomeAfterGrant: Boolean = false) {
            val intent = Intent(context, CaptureTriggerActivity::class.java).apply {
                putExtra(EXTRA_GO_HOME, goHomeAfterGrant)
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP)
            }
            context.startActivity(intent)
        }
    }
}
