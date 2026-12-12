package com.ahmedhossam.werdy.reminders

import android.Manifest
import android.app.Activity
import android.app.AlarmManager
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.BitmapFactory
import android.media.AudioAttributes
import android.media.RingtoneManager
import android.net.Uri
import android.os.Build
import android.provider.Settings
import android.util.Log
import org.json.JSONArray
import org.json.JSONObject

// JNI callers get an error reply rather than a pending Java exception.
class Reminders(private val activity: Activity) {
    fun schedule(json: String): String = reply {
        AlarmStore.replace(activity.applicationContext, json)
        JSONObject().put("ok", true)
    }

    fun permission(): String = reply {
        val context = activity.applicationContext
        AlarmStore.ensureChannel(context)
        JSONObject()
            .put("allowed", AlarmStore.allowed(activity))
            .put("enabled", AlarmStore.enabled(activity))
            .put("bypassDnd", AlarmStore.bypassDnd(activity))
            .put("exactAlarms", AlarmStore.canScheduleExactAlarms(activity))
            .put("hasChannels", Build.VERSION.SDK_INT >= 26)
    }

    fun enable(): String = setEnabled(true)
    fun disable(): String = setEnabled(false)

    private fun setEnabled(enabled: Boolean): String = reply {
        AlarmStore.setEnabled(activity.applicationContext, enabled)
        JSONObject().put("ok", true)
    }

    fun requestPermission(): String = reply {
        val context = activity.applicationContext
        activity.runOnUiThread {
            try {
                if (Build.VERSION.SDK_INT >= 33) {
                    val granted = activity.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) ==
                        PackageManager.PERMISSION_GRANTED
                    if (!granted) {
                        val requestedBefore = AlarmStore.wasPermissionRequested(context)
                        val showRationale = activity.shouldShowRequestPermissionRationale(
                            Manifest.permission.POST_NOTIFICATIONS
                        )
                        if (!requestedBefore || showRationale) {
                            AlarmStore.markPermissionRequested(context)
                            activity.requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), 2201)
                        } else {
                            openNotificationSettings(activity, channelOnly = false)
                        }
                    } else {
                        AlarmStore.ensureChannel(context)
                        val appEnabled = AlarmStore.areAppNotificationsEnabled(context)
                        openNotificationSettings(activity, channelOnly = appEnabled)
                    }
                } else {
                    AlarmStore.ensureChannel(context)
                    val appEnabled = Build.VERSION.SDK_INT >= 26 && AlarmStore.areAppNotificationsEnabled(context)
                    openNotificationSettings(activity, channelOnly = appEnabled)
                }
            } catch (error: Exception) {
                Log.w("werdy-reminders", "Notification permission request failed", error)
            }
        }
        JSONObject().put("ok", true)
    }

    fun openChannelSettings(): String = reply {
        AlarmStore.ensureChannel(activity.applicationContext)
        activity.runOnUiThread {
            openNotificationSettings(activity, channelOnly = true)
        }
        JSONObject().put("ok", true)
    }

    fun openExactAlarmSettings(): String = reply {
        if (Build.VERSION.SDK_INT >= 31) {
            activity.runOnUiThread {
                val exactIntent = Intent(Settings.ACTION_REQUEST_SCHEDULE_EXACT_ALARM)
                    .setData(Uri.parse("package:${activity.packageName}"))
                startWithFallback(activity, listOf(exactIntent, appDetailsIntent(activity)))
            }
        }
        JSONObject().put("ok", true)
    }

    private fun openNotificationSettings(activity: Activity, channelOnly: Boolean) {
        val intents = mutableListOf<Intent>()
        if (Build.VERSION.SDK_INT >= 26) {
            if (channelOnly) {
                intents.add(
                    Intent(Settings.ACTION_CHANNEL_NOTIFICATION_SETTINGS)
                        .putExtra(Settings.EXTRA_APP_PACKAGE, activity.packageName)
                        .putExtra(Settings.EXTRA_CHANNEL_ID, AlarmStore.CHANNEL)
                )
            }
            intents.add(
                Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS)
                    .putExtra(Settings.EXTRA_APP_PACKAGE, activity.packageName)
            )
        } else {
            intents.add(
                Intent("android.settings.APP_NOTIFICATION_SETTINGS")
                    .putExtra("app_package", activity.packageName)
                    .putExtra("app_uid", activity.applicationInfo.uid)
            )
        }
        intents.add(appDetailsIntent(activity))
        startWithFallback(activity, intents)
    }

    private fun appDetailsIntent(activity: Activity): Intent =
        Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS)
            .setData(Uri.parse("package:${activity.packageName}"))

    private fun startWithFallback(activity: Activity, intents: List<Intent>) {
        for (intent in intents) {
            try {
                activity.startActivity(intent)
                return
            } catch (error: Exception) {
                Log.w("werdy-reminders", "Could not open settings screen ${intent.action}", error)
            }
        }
    }

    private fun reply(action: () -> JSONObject): String = try {
        action().toString()
    } catch (error: Exception) {
        JSONObject().put("error", error.message ?: error.javaClass.simpleName).toString()
    }
}

internal data class Alarm(val id: String, val epoch: Long, val title: String, val body: String, val picture: String? = null)

private val PICTURE_PART = Regex("^[a-z]+$")

// A prayer reminder names its sky picture by palette and prayer, drawn by
// `cargo xtask icons` as drawable-nodpi/notify_<palette>_<prayer>.png.
private fun pictureName(entry: JSONObject): String? {
    val picture = entry.optJSONObject("picture") ?: return null
    val palette = picture.optString("palette")
    val prayer = picture.optString("prayer")
    if (!PICTURE_PART.matches(palette) || !PICTURE_PART.matches(prayer)) return null
    return "${palette}_$prayer"
}

internal object AlarmStore {
    const val CHANNEL = "reminders_v2"
    private const val LEGACY_CHANNEL = "reminders"
    private const val DEFAULT_CHANNEL_NAME = "Reminders"
    private const val PREFS = "werdy-reminders"
    private const val SAVED = "plan"
    private const val PERMISSION_REQUESTED = "permission_requested"

    private fun preferences(context: Context) = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
    fun enabled(context: Context) = preferences(context).getBoolean("enabled", true)
    fun wasPermissionRequested(context: Context) = preferences(context).getBoolean(PERMISSION_REQUESTED, false)
    fun markPermissionRequested(context: Context) {
        preferences(context).edit().putBoolean(PERMISSION_REQUESTED, true).apply()
    }

    @Synchronized
    fun setEnabled(context: Context, enabled: Boolean) {
        check(preferences(context).edit().putBoolean("enabled", enabled).commit()) { "Could not save reminder setting" }
        if (enabled) restore(context) else cancel(context, read(saved(context)))
    }

    private fun manager(context: Context) = context.getSystemService(NotificationManager::class.java)
    private fun alarms(context: Context) = context.getSystemService(AlarmManager::class.java)

    fun areAppNotificationsEnabled(context: Context): Boolean = manager(context).areNotificationsEnabled()

    fun canScheduleExactAlarms(context: Context): Boolean =
        Build.VERSION.SDK_INT < 31 || alarms(context).canScheduleExactAlarms()

    fun bypassDnd(context: Context): Boolean {
        if (Build.VERSION.SDK_INT < 26) return false
        ensureChannel(context)
        return manager(context).getNotificationChannel(CHANNEL)?.canBypassDnd() == true
    }

    private fun read(plan: JSONObject): List<Alarm> {
        val list = plan.getJSONArray("notifications")
        val seen = mutableSetOf<String>()
        return (0 until list.length()).map { index ->
            val entry = list.getJSONObject(index)
            val id = entry.getString("id")
            val epoch = entry.getLong("epoch_millis")
            require(id.isNotEmpty() && seen.add(id) && epoch >= 0) { "Invalid reminder identity or time" }
            Alarm(id, epoch, entry.getString("title"), entry.getString("body"), pictureName(entry))
        }
    }

    private fun saved(context: Context): JSONObject = JSONObject(
        preferences(context).getString(SAVED, null)
            ?: JSONObject().put("channel_name", DEFAULT_CHANNEL_NAME).put("notifications", JSONArray()).toString()
    )

    // Intent data keeps two different ids distinct even if their hash codes collide.
    private fun intent(context: Context, alarm: Alarm) = Intent(context, ReminderReceiver::class.java)
        .setAction("com.ahmedhossam.werdy.REMINDER")
        .setData(Uri.parse("werdy-reminder:" + Uri.encode(alarm.id)))
        .putExtra("id", alarm.id)
        .putExtra("epoch_millis", alarm.epoch)

    private fun pending(context: Context, alarm: Alarm, flags: Int): PendingIntent? =
        PendingIntent.getBroadcast(context, alarm.id.hashCode(), intent(context, alarm), flags or PendingIntent.FLAG_IMMUTABLE)

    private fun arm(context: Context, alarm: Alarm) {
        if (alarm.epoch <= System.currentTimeMillis()) return
        val pending = pending(context, alarm, PendingIntent.FLAG_UPDATE_CURRENT)
            ?: return
        val alarmManager = alarms(context)
        if (canScheduleExactAlarms(context)) {
            try {
                alarmManager.setExactAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, alarm.epoch, pending)
                return
            } catch (error: SecurityException) {
                Log.w("werdy-reminders", "Exact alarm permission revoked, falling back", error)
            }
        }
        alarmManager.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, alarm.epoch, pending)
    }

    @Synchronized
    fun replace(context: Context, json: String) {
        val plan = JSONObject(json)
        val next = read(plan)
        val channelName = plan.getString("channel_name")
        cancel(context, read(saved(context)))
        // Commit before arming: after process death, boot or the next save can recover the list.
        check(preferences(context).edit().putString(SAVED, plan.toString()).commit()) { "Could not save reminders" }
        channel(context, channelName)
        if (enabled(context)) next.forEach { arm(context, it) }
    }

    private fun cancel(context: Context, entries: List<Alarm>) {
        for (alarm in entries) {
            pending(context, alarm, PendingIntent.FLAG_NO_CREATE)?.let {
                alarms(context).cancel(it)
                it.cancel()
            }
        }
    }

    @Synchronized
    fun restore(context: Context) {
        if (!enabled(context)) return
        val plan = saved(context)
        val entries = read(plan)
        if (entries.isEmpty()) return
        channel(context, plan.optString("channel_name", DEFAULT_CHANNEL_NAME))
        entries.forEach { arm(context, it) }
    }

    fun allowed(context: Context): Boolean {
        if (Build.VERSION.SDK_INT >= 33 && context.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) return false
        if (!manager(context).areNotificationsEnabled()) return false
        if (Build.VERSION.SDK_INT < 26) return true
        ensureChannel(context)
        return manager(context).getNotificationChannel(CHANNEL)?.importance != NotificationManager.IMPORTANCE_NONE
    }

    fun ensureChannel(context: Context) {
        if (Build.VERSION.SDK_INT < 26) return
        val nm = manager(context)
        if (nm.getNotificationChannel(CHANNEL) != null && nm.getNotificationChannel(LEGACY_CHANNEL) == null) return
        val name = try {
            saved(context).optString("channel_name", DEFAULT_CHANNEL_NAME)
        } catch (_: Exception) {
            DEFAULT_CHANNEL_NAME
        }
        channel(context, name)
    }

    private fun channel(context: Context, name: String) {
        if (Build.VERSION.SDK_INT >= 26) {
            val nm = manager(context)
            val legacy = nm.getNotificationChannel(LEGACY_CHANNEL)
            val legacyBlocked = legacy?.importance == NotificationManager.IMPORTANCE_NONE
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
            if (legacy != null) {
                nm.deleteNotificationChannel(LEGACY_CHANNEL)
            }
        }
    }

    // The palette's sky picture for this prayer, or the golden one when a
    // palette has none, or nothing, so a missing picture never stops a reminder.
    private fun largeIcon(context: Context, picture: String?): android.graphics.Bitmap? {
        if (picture == null) return null
        val prayer = picture.substringAfter('_')
        for (name in listOf("notify_$picture", "notify_gold_$prayer")) {
            @Suppress("DiscouragedApi")
            val id = context.resources.getIdentifier(name, "drawable", context.packageName)
            if (id != 0) return BitmapFactory.decodeResource(context.resources, id)
        }
        return null
    }

    @Synchronized
    fun deliver(context: Context, intent: Intent) {
        val plan = saved(context)
        val alarm = read(plan).find { it.id == intent.getStringExtra("id") && it.epoch == intent.getLongExtra("epoch_millis", -1) } ?: return
        if (!enabled(context) || !allowed(context)) return
        channel(context, plan.optString("channel_name", DEFAULT_CHANNEL_NAME))
        val launch = context.packageManager.getLaunchIntentForPackage(context.packageName) ?: return
        launch.addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP)
        launch.setData(Uri.parse("werdy-reminder-open:" + Uri.encode(alarm.id)))
        val content = PendingIntent.getActivity(context, alarm.id.hashCode(), launch, PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
        val builder = if (Build.VERSION.SDK_INT >= 26) {
            Notification.Builder(context, CHANNEL)
        } else {
            @Suppress("DEPRECATION")
            Notification.Builder(context)
                .setDefaults(Notification.DEFAULT_ALL)
                .setPriority(Notification.PRIORITY_HIGH)
        }
        largeIcon(context, alarm.picture)?.let { builder.setLargeIcon(it) }
        val notification = builder.setSmallIcon(R.drawable.ic_reminder)
            .setCategory(Notification.CATEGORY_REMINDER)
            .setVisibility(Notification.VISIBILITY_PRIVATE)
            .setContentTitle(alarm.title).setContentText(alarm.body)
            .setStyle(Notification.BigTextStyle().bigText(alarm.body))
            .setContentIntent(content).setAutoCancel(true).build()
        manager(context).notify(alarm.id, alarm.id.hashCode(), notification)
    }
}

class ReminderReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        try {
            AlarmStore.deliver(context.applicationContext, intent)
        } catch (error: Exception) {
            Log.w("werdy-reminders", "Reminder delivery failed", error)
        }
    }
}

class BootReceiver : BroadcastReceiver() {
    companion object {
        private val RESTORE_ACTIONS = setOf(
            Intent.ACTION_BOOT_COMPLETED,
            Intent.ACTION_MY_PACKAGE_REPLACED,
            Intent.ACTION_TIME_CHANGED,
            Intent.ACTION_TIMEZONE_CHANGED,
            "android.app.action.SCHEDULE_EXACT_ALARM_PERMISSION_STATE_CHANGED",
            "android.intent.action.QUICKBOOT_POWERON"
        )
    }

    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action !in RESTORE_ACTIONS) return
        val pending = goAsync()
        Thread {
            try {
                AlarmStore.restore(context.applicationContext)
            } catch (error: Exception) {
                Log.w("werdy-reminders", "Reminder restore failed", error)
            } finally {
                pending.finish()
            }
        }.start()
    }
}

