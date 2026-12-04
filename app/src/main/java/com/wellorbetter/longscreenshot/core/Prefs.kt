package com.wellorbetter.longscreenshot.core

import android.content.Context

enum class ControlBarPosition(val key: String) {
    TOP("top"),
    BOTTOM("bottom");

    companion object {
        fun from(key: String?): ControlBarPosition =
            entries.firstOrNull { it.key == key } ?: TOP
    }
}

class Prefs(context: Context) {
    private val sp = context.applicationContext.getSharedPreferences("long_ss_prefs", Context.MODE_PRIVATE)

    var controlBarPosition: ControlBarPosition
        get() = ControlBarPosition.from(sp.getString("bar_pos", ControlBarPosition.TOP.key))
        set(value) = sp.edit().putString("bar_pos", value.key).apply()

    var floatingButtonEnabled: Boolean
        get() = sp.getBoolean("floating_btn_enabled", false)
        set(value) = sp.edit().putBoolean("floating_btn_enabled", value).apply()

    var floatingButtonRightSide: Boolean
        get() = sp.getBoolean("floating_btn_right", true)
        set(value) = sp.edit().putBoolean("floating_btn_right", value).apply()

    var floatingButtonY: Int
        get() = sp.getInt("floating_btn_y", -1)
        set(value) = sp.edit().putInt("floating_btn_y", value).apply()

    var lastSavedUri: String?
        get() = sp.getString("last_saved_uri", null)
        set(value) = sp.edit().putString("last_saved_uri", value).apply()

    var lastThumbPath: String?
        get() = sp.getString("last_thumb_path", null)
        set(value) = sp.edit().putString("last_thumb_path", value).apply()

    var lastDimensions: String?
        get() = sp.getString("last_dimensions", null)
        set(value) = sp.edit().putString("last_dimensions", value).apply()
}
