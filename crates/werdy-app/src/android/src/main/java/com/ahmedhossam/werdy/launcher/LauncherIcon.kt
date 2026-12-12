package com.ahmedhossam.werdy.launcher

import android.app.Activity
import android.app.Application
import android.content.ComponentName
import android.content.pm.PackageManager
import android.os.Bundle
import org.json.JSONObject

/**
 * Shows the home screen icon of the chosen palette. The manifest has one
 * launcher entry per palette (written by `cargo xtask icons`), and only one
 * is on at a time. Android may close an app whose launcher entry changes, so
 * the switch waits until werdy leaves the screen.
 */
class LauncherIcon(private val activity: Activity) {
    fun usePalette(json: String): String {
        return try {
            val request = JSONObject(json)
            val wanted = request.getString("palette")
            val list = request.getJSONArray("palettes")
            val palettes = (0 until list.length()).map { list.getString(it) }
            // The first palette in the list is the default one.
            if (wanted !in palettes || palettes.any { !CODE.matches(it) }) {
                return ERROR
            }
            pending = Pending(wanted, palettes)
            watch(activity.application)
            """{"ok":true}"""
        } catch (error: Exception) {
            ERROR
        }
    }

    private data class Pending(val wanted: String, val palettes: List<String>)

    private companion object {
        const val ERROR = """{"error":"Could not change the app icon"}"""
        const val PREFIX = "com.ahmedhossam.werdy.icon."
        val CODE = Regex("^[a-z]+$")

        @Volatile
        var pending: Pending? = null

        @Volatile
        var watching = false

        fun watch(application: Application) {
            synchronized(this) {
                if (watching) return
                watching = true
            }
            application.registerActivityLifecycleCallbacks(object : Application.ActivityLifecycleCallbacks {
                override fun onActivityStopped(activity: Activity) {
                    val next = pending ?: return
                    pending = null
                    apply(activity, next)
                }

                override fun onActivityCreated(activity: Activity, state: Bundle?) {}
                override fun onActivityStarted(activity: Activity) {}
                override fun onActivityResumed(activity: Activity) {}
                override fun onActivityPaused(activity: Activity) {}
                override fun onActivitySaveInstanceState(activity: Activity, state: Bundle) {}
                override fun onActivityDestroyed(activity: Activity) {}
            })
        }

        // Turn the wanted entry on before the others go off, so the app
        // always has one launcher entry.
        fun apply(activity: Activity, next: Pending) {
            try {
                val packages = activity.packageManager
                val order = listOf(next.wanted) + next.palettes.filter { it != next.wanted }
                for (palette in order) {
                    val entry = ComponentName(activity.packageName, PREFIX + palette)
                    val on = palette == next.wanted
                    if (isOn(packages.getComponentEnabledSetting(entry), palette, next) != on) {
                        val state = if (on) {
                            PackageManager.COMPONENT_ENABLED_STATE_ENABLED
                        } else {
                            PackageManager.COMPONENT_ENABLED_STATE_DISABLED
                        }
                        packages.setComponentEnabledSetting(entry, state, PackageManager.DONT_KILL_APP)
                    }
                }
            } catch (error: Exception) {
                // A missing entry leaves the icon as it was.
            }
        }

        // An entry never changed by the app keeps the manifest's state, where
        // only the default palette, first in the list, is on.
        fun isOn(state: Int, palette: String, next: Pending): Boolean = when (state) {
            PackageManager.COMPONENT_ENABLED_STATE_ENABLED -> true
            PackageManager.COMPONENT_ENABLED_STATE_DEFAULT -> palette == next.palettes.first()
            else -> false
        }
    }
}
