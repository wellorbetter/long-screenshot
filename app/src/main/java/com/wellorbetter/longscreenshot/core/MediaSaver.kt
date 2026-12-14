package com.wellorbetter.longscreenshot.core

import android.content.ContentValues
import android.content.Context
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.MediaStore
import androidx.core.content.FileProvider
import java.io.File
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

object MediaSaver {
    /**
     * Copies a rendered PNG file into the public Pictures/LongScreenshot gallery
     * and returns a shareable content Uri.
     */
    fun savePngToGallery(context: Context, sourceFile: File): Uri {
        val stamp = SimpleDateFormat("yyyyMMdd_HHmmss", Locale.US).format(Date())
        val displayName = "LongSS_$stamp.png"

        return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            val values = ContentValues().apply {
                put(MediaStore.Images.Media.DISPLAY_NAME, displayName)
                put(MediaStore.Images.Media.MIME_TYPE, "image/png")
                put(
                    MediaStore.Images.Media.RELATIVE_PATH,
                    "${Environment.DIRECTORY_PICTURES}/LongScreenshot",
                )
                put(MediaStore.Images.Media.IS_PENDING, 1)
            }
            val resolver = context.contentResolver
            val uri = resolver.insert(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, values)
                ?: throw IllegalStateException("MediaStore insert failed")
            try {
                val output = resolver.openOutputStream(uri) ?: error("Gallery output unavailable")
                output.use { out -> sourceFile.inputStream().use { it.copyTo(out) } }
                values.clear()
                values.put(MediaStore.Images.Media.IS_PENDING, 0)
                check(resolver.update(uri, values, null, null) > 0)
                uri
            } catch (failure: Exception) {
                resolver.delete(uri, null, null)
                throw failure
            }
        } else {
            @Suppress("DEPRECATION")
            val dir = File(
                Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_PICTURES),
                "LongScreenshot",
            )
            dir.mkdirs()
            val dst = File(dir, displayName)
            sourceFile.copyTo(dst, overwrite = true)
            FileProvider.getUriForFile(
                context,
                "${context.packageName}.fileprovider",
                dst,
            )
        }
    }

    fun deleteUri(context: Context, uri: Uri): Boolean {
        return try {
            if (context.contentResolver.delete(uri, null, null) == 0) return false
            val prefs = Prefs(context)
            if (prefs.lastSavedUri == uri.toString()) {
                prefs.lastSavedUri = null
                prefs.lastDimensions = null
                prefs.lastThumbPath = null
            }
            true
        } catch (_: Exception) {
            false
        }
    }
}
