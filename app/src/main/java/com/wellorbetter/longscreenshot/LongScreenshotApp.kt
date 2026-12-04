package com.wellorbetter.longscreenshot

import android.app.Application
import com.google.android.material.color.DynamicColors

class LongScreenshotApp : Application() {
    override fun onCreate() {
        super.onCreate()
        DynamicColors.applyToActivitiesIfAvailable(this)
    }
}
