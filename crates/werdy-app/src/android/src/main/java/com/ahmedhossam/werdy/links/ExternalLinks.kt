package com.ahmedhossam.werdy.links

import android.app.Activity
import android.content.Intent
import android.net.Uri
import java.net.URI
import java.util.concurrent.FutureTask
import java.util.concurrent.TimeUnit

class ExternalLinks(private val activity: Activity) {
    fun openUrl(url: String): String {
        val launch = FutureTask {
            val uri = URI(url)
            if (!url.startsWith("https://") || uri.host.isNullOrEmpty()) {
                return@FutureTask ERROR
            }
            val intent = Intent(Intent.ACTION_VIEW, Uri.parse(url))
                .addCategory(Intent.CATEGORY_BROWSABLE)
            activity.startActivity(intent)
            """{"ok":true}"""
        }

        return try {
            activity.runOnUiThread(launch)
            launch.get(5, TimeUnit.SECONDS)
        } catch (error: InterruptedException) {
            Thread.currentThread().interrupt()
            ERROR
        } catch (error: Exception) {
            ERROR
        } finally {
            launch.cancel(false)
        }
    }

    private companion object {
        const val ERROR = """{"error":"Could not open external link"}"""
    }
}
