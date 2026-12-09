package com.ahmedhossam.werdy.warnings

import android.Manifest
import android.app.Activity
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.job.JobInfo
import android.app.job.JobParameters
import android.app.job.JobScheduler
import android.app.job.JobService
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.media.AudioAttributes
import android.media.RingtoneManager
import android.net.Uri
import android.os.Build
import android.util.Log
import com.ahmedhossam.werdy.reminders.R
import java.net.HttpURLConnection
import java.net.URL
import org.json.JSONArray
import org.json.JSONObject

// JNI callers get an error reply rather than a pending Java exception.
class FlagAlerts(private val activity: Activity) {
    private val context: Context get() = activity.applicationContext

    fun enableWarnings(json: String): String = reply {
        PollStore.enable(context, JSONObject(json))
        JSONObject().put("ok", true)
    }

    fun disableWarnings(): String = reply {
        PollStore.disable(context)
        JSONObject().put("ok", true)
    }

    fun warningTexts(json: String): String = reply {
        PollStore.texts(context, JSONObject(json))
        JSONObject().put("ok", true)
    }

    fun warningStatus(): String = reply {
        JSONObject().put("enabled", PollStore.enabled(context)).put("allowed", PollStore.allowed(context))
    }

    private fun reply(action: () -> JSONObject): String = try {
        action().toString()
    } catch (error: Exception) {
        JSONObject().put("error", error.message ?: error.javaClass.simpleName).toString()
    }
}

// The job sends only the device token. It never reads or refreshes the
// account session, so it cannot disturb the app's sign in. The server decides
// which warnings are new; the phone reports what it showed on the next poll.
internal object PollStore {
    private const val TAG = "werdy-warnings"
    private const val CHANNEL = "flag-warnings-v2"
    private const val LEGACY_CHANNEL = "flag-warnings"
    private const val DEFAULT_CHANNEL_NAME = "Warnings"
    private const val DEFAULT_TITLE = "werdy"
    private const val DEFAULT_STUDENT_BODY = "Some recent days are missing marks. Check your sheet."
    private const val DEFAULT_WATCHER_BODY = "A student is missing marks. Check Support."
    private const val PREFS = "werdy-flag-warnings"
    private const val JOB = 2238
    private const val PERIOD_MS = 30L * 60 * 1000
    private const val FLEX_MS = 10L * 60 * 1000

    private fun preferences(context: Context) = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
    private fun manager(context: Context) = context.getSystemService(NotificationManager::class.java)
    private fun jobs(context: Context) = context.getSystemService(JobScheduler::class.java)

    @Synchronized
    fun enable(context: Context, config: JSONObject) {
        val url = config.getString("url")
        val key = config.getString("key")
        val token = config.getString("token")
        require(url.startsWith("https://") && key.isNotEmpty() && Regex("[0-9a-fA-F]{64}").matches(token)) {
            "Invalid warning settings"
        }
        val previous = preferences(context).getString("token", null)
        check(preferences(context).edit().putString("url", url).putString("key", key)
            .putString("token", token).putString("shown", "[]").commit()) { "Could not save warning settings" }
        if (previous != null && previous != token) forgetLater(url, key, previous)
        val job = JobInfo.Builder(JOB, ComponentName(context, FlagPollService::class.java))
            .setRequiredNetworkType(JobInfo.NETWORK_TYPE_ANY)
            .setPersisted(true)
            .setPeriodic(PERIOD_MS, FLEX_MS)
            .build()
        check(jobs(context).schedule(job) == JobScheduler.RESULT_SUCCESS) { "Could not schedule warning checks" }
    }

    @Synchronized
    fun disable(context: Context) {
        jobs(context).cancel(JOB)
        val saved = preferences(context)
        val url = saved.getString("url", null)
        val key = saved.getString("key", null)
        val token = saved.getString("token", null)
        check(saved.edit().remove("url").remove("key").remove("token").remove("shown").commit()) {
            "Could not clear warning settings"
        }
        if (url != null && key != null && token != null) forgetLater(url, key, token)
    }

    @Synchronized
    fun texts(context: Context, texts: JSONObject) {
        for (field in listOf("channel_name", "title", "student", "watcher")) {
            require(texts.getString(field).isNotEmpty()) { "Missing warning text $field" }
        }
        check(preferences(context).edit().putString("texts", texts.toString()).commit()) { "Could not save warning texts" }
        channel(context, texts.getString("channel_name"))
    }

    fun enabled(context: Context): Boolean = preferences(context).getString("token", null) != null

    fun allowed(context: Context): Boolean {
        if (Build.VERSION.SDK_INT >= 33 && context.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) return false
        if (!manager(context).areNotificationsEnabled()) return false
        if (Build.VERSION.SDK_INT < 26) return true
        ensureChannel(context)
        return manager(context).getNotificationChannel(CHANNEL)?.importance != NotificationManager.IMPORTANCE_NONE
    }

    private fun forgetLater(url: String, key: String, token: String) {
        Thread {
            try {
                call(url, key, "werdy_flag_device_forget", JSONObject().put("token", token))
            } catch (error: Exception) {
                Log.w(TAG, "Could not forget the old warning device", error)
            }
        }.start()
    }

    private class Failure(val status: Int, val code: String?) : Exception("Warning check failed with HTTP $status")

    private fun call(url: String, key: String, function: String, body: JSONObject): String {
        val connection = URL("$url/rest/v1/rpc/$function").openConnection() as HttpURLConnection
        try {
            connection.requestMethod = "POST"
            connection.connectTimeout = 20_000
            connection.readTimeout = 20_000
            connection.instanceFollowRedirects = false
            connection.doOutput = true
            connection.setRequestProperty("apikey", key)
            connection.setRequestProperty("Content-Type", "application/json")
            connection.setRequestProperty("Accept", "application/json")
            connection.outputStream.use { it.write(body.toString().toByteArray(Charsets.UTF_8)) }
            val status = connection.responseCode
            val stream = if (status in 200..299) connection.inputStream else connection.errorStream
            val text = stream?.bufferedReader(Charsets.UTF_8)?.use { it.readText() } ?: ""
            if (status !in 200..299) {
                val code = try { JSONObject(text).optString("code", "") } catch (error: Exception) { "" }
                throw Failure(status, code)
            }
            return text
        } finally {
            connection.disconnect()
        }
    }

    // Runs on the job's own thread. One poll at a time per process.
    @Synchronized
    fun poll(context: Context) {
        val saved = preferences(context)
        val url = saved.getString("url", null) ?: return
        val key = saved.getString("key", null) ?: return
        val token = saved.getString("token", null) ?: return
        val shown = JSONArray(saved.getString("shown", "[]"))
        val reply = try {
            JSONObject(call(url, key, "werdy_flag_device_poll", JSONObject().put("token", token).put("shown", shown)))
        } catch (failure: Failure) {
            // The server no longer knows this phone: the account was deleted
            // or the token was forgotten. Stop asking.
            if (failure.code == "42501") {
                jobs(context).cancel(JOB)
                saved.edit().remove("url").remove("key").remove("token").remove("shown").commit()
            }
            throw failure
        }
        val warnings = reply.getJSONArray("warnings")
        if (warnings.length() == 0) {
            saved.edit().putString("shown", "[]").commit()
            return
        }
        // Without permission nothing is reported, so the warnings come back
        // once notifications are allowed (unless dismissed in the app first).
        if (!allowed(context)) {
            saved.edit().putString("shown", "[]").commit()
            return
        }
        val texts = readTexts(saved.getString("texts", null))
        channel(context, texts.getString("channel_name"))
        val posted = JSONArray()
        for (index in 0 until warnings.length()) {
            val warning = warnings.getJSONObject(index)
            val id = warning.getString("id")
            if (id.isEmpty() || id.length > 64) continue
            notify(context, id, texts.getString("title"), texts.getString(if (warning.getBoolean("mine")) "student" else "watcher"))
            posted.put(id)
        }
        saved.edit().putString("shown", posted.toString()).commit()
    }

    private fun readTexts(raw: String?): JSONObject {
        val parsed = if (raw != null) {
            try {
                JSONObject(raw)
            } catch (error: Exception) {
                Log.w(TAG, "Saved warning texts could not be read, using defaults", error)
                null
            }
        } else {
            null
        }
        return JSONObject()
            .put("channel_name", parsed?.optString("channel_name")?.takeIf { it.isNotEmpty() } ?: DEFAULT_CHANNEL_NAME)
            .put("title", parsed?.optString("title")?.takeIf { it.isNotEmpty() } ?: DEFAULT_TITLE)
            .put("student", parsed?.optString("student")?.takeIf { it.isNotEmpty() } ?: DEFAULT_STUDENT_BODY)
            .put("watcher", parsed?.optString("watcher")?.takeIf { it.isNotEmpty() } ?: DEFAULT_WATCHER_BODY)
    }

    private fun ensureChannel(context: Context) {
        if (Build.VERSION.SDK_INT < 26) return
        val nm = manager(context)
        if (nm.getNotificationChannel(CHANNEL) != null && nm.getNotificationChannel(LEGACY_CHANNEL) == null) return
        val name = readTexts(preferences(context).getString("texts", null)).getString("channel_name")
        channel(context, name)
    }

    private fun channel(context: Context, name: String) {
        if (Build.VERSION.SDK_INT >= 26) {
            val nm = manager(context)
            val legacy = nm.getNotificationChannel(LEGACY_CHANNEL)
            val legacyBlocked = legacy?.importance == NotificationManager.IMPORTANCE_NONE
            if (legacy != null) {
                nm.deleteNotificationChannel(LEGACY_CHANNEL)
            }
            val importance = if (legacyBlocked) {
                NotificationManager.IMPORTANCE_NONE
            } else {
                NotificationManager.IMPORTANCE_HIGH
            }
            val soundUri = RingtoneManager.getDefaultUri(RingtoneManager.TYPE_NOTIFICATION)
            val audioAttributes = AudioAttributes.Builder()
                .setUsage(AudioAttributes.USAGE_NOTIFICATION)
                .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
                .build()
            val channel = NotificationChannel(
                CHANNEL,
                name.ifEmpty { DEFAULT_CHANNEL_NAME },
                importance
            ).apply {
                setSound(soundUri, audioAttributes)
                enableVibration(true)
                lockscreenVisibility = Notification.VISIBILITY_PRIVATE
            }
            nm.createNotificationChannel(channel)
        }
    }

    // The warning id is the tag, so posting the same warning again replaces it.
    private fun notify(context: Context, id: String, title: String, body: String) {
        val launch = context.packageManager.getLaunchIntentForPackage(context.packageName) ?: return
        launch.addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP)
        launch.setData(Uri.parse("werdy-warning-open:" + Uri.encode(id)))
        val content = PendingIntent.getActivity(context, id.hashCode(), launch, PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
        val builder = if (Build.VERSION.SDK_INT >= 26) {
            Notification.Builder(context, CHANNEL)
        } else {
            @Suppress("DEPRECATION")
            Notification.Builder(context)
                .setDefaults(Notification.DEFAULT_ALL)
                .setPriority(Notification.PRIORITY_HIGH)
        }
        val notification = builder.setSmallIcon(R.drawable.ic_reminder)
            .setCategory(Notification.CATEGORY_REMINDER)
            .setVisibility(Notification.VISIBILITY_PRIVATE)
            .setContentTitle(title).setContentText(body)
            .setStyle(Notification.BigTextStyle().bigText(body))
            .setContentIntent(content).setAutoCancel(true).build()
        manager(context).notify("flag:$id", id.hashCode(), notification)
    }
}

class FlagPollService : JobService() {
    override fun onStartJob(params: JobParameters): Boolean {
        Thread {
            try {
                PollStore.poll(applicationContext)
            } catch (error: Exception) {
                Log.w("werdy-warnings", "Warning check failed", error)
            } finally {
                // The periodic job runs again on its own schedule.
                jobFinished(params, false)
            }
        }.start()
        return true
    }

    override fun onStopJob(params: JobParameters): Boolean = true
}
