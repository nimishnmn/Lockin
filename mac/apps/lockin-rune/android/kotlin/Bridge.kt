package com.epicn.lockin

import android.Manifest
import android.app.Activity
import android.app.AlarmManager
import android.app.AppOpsManager
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.usage.UsageEvents
import android.app.usage.UsageStatsManager
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.BatteryManager
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.PowerManager
import android.os.Process
import android.provider.Settings

/** What Lockin asks of Android. The Rust side calls these by name (src/os/android.rs). */
object Bridge {
    lateinit var app: Context
    @Volatile var screen: Activity? = null
    @Volatile var seen = false
    private val main = Handler(Looper.getMainLooper())
    private var begun = false

    @JvmStatic external fun init(app: Context, files: String, cache: String, libs: String)
    /** play, pause, toggle, next, prev, seek, show, hide, end */
    @JvmStatic external fun command(what: String, value: Long)

    fun start(ctx: Context, a: Activity) {
        screen = a
        if (begun) return
        begun = true
        app = ctx
        val nm = ctx.getSystemService(NotificationManager::class.java)
        nm.createNotificationChannel(NotificationChannel("music", "Music", NotificationManager.IMPORTANCE_LOW).apply { setShowBadge(false) })
        nm.createNotificationChannel(NotificationChannel("timer", "Timers", NotificationManager.IMPORTANCE_HIGH))
        init(ctx, ctx.filesDir.path, ctx.cacheDir.path, ctx.applicationInfo.nativeLibraryDir)
    }

    // ───────── time in apps ─────────
    @JvmStatic fun trusted(): Boolean {
        val ops = app.getSystemService(AppOpsManager::class.java)
        val m = if (Build.VERSION.SDK_INT >= 29) ops.unsafeCheckOpNoThrow(AppOpsManager.OPSTR_GET_USAGE_STATS, Process.myUid(), app.packageName)
            else @Suppress("DEPRECATION") ops.checkOpNoThrow(AppOpsManager.OPSTR_GET_USAGE_STATS, Process.myUid(), app.packageName)
        return m == AppOpsManager.MODE_ALLOWED
    }
    @JvmStatic fun askAccess() {
        main.post {
            val from = screen ?: return@post
            // straight to Lockin's own switch where the phone allows it, else to the list
            val ways = listOf(Intent(Settings.ACTION_USAGE_ACCESS_SETTINGS, Uri.parse("package:" + app.packageName)), Intent(Settings.ACTION_USAGE_ACCESS_SETTINGS))
            for (i in ways) try { from.startActivity(i); return@post } catch (_: Exception) {}
        }
    }
    private val names = HashMap<String, String?>()
    /** An app's name, or null for what isn't one: the home screen, the lock screen, the system's own dialogs. */
    private fun name(pkg: String): String? = names.getOrPut(pkg) {
        val pm = app.packageManager
        val home = pm.resolveActivity(Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_HOME), PackageManager.MATCH_DEFAULT_ONLY)?.activityInfo?.packageName
        if (pkg == home || pkg == "android" || pkg == "com.android.systemui" || pkg.contains("permissioncontroller") || pkg.contains("packageinstaller")) null
        else try { pm.getApplicationLabel(pm.getApplicationInfo(pkg, 0)).toString() } catch (_: Exception) { pkg.substringAfterLast('.').replaceFirstChar { it.uppercase() } }
    }
    /**
     * Which app was on screen when, from Android's own log: the one Digital Wellbeing reads.
     * First line: when the app now open was opened (0: none). Then "start<tab>end<tab>name".
     */
    @JvmStatic fun usage(from: Long): String {
        val out = StringBuilder()
        val now = System.currentTimeMillis()
        val ev = app.getSystemService(UsageStatsManager::class.java).queryEvents(from, now) ?: return "0"
        val e = UsageEvents.Event()
        var pkg: String? = null
        var cls: String? = null
        var since = 0L
        fun end(at: Long) {
            val p = pkg
            if (p != null && at - since >= 1000) name(p)?.let { out.append('\n').append(since).append('\t').append(at).append('\t').append(it.replace('\t', ' ').replace('\n', ' ')) }
            pkg = null
        }
        while (ev.hasNextEvent()) {
            ev.getNextEvent(e)
            when (e.eventType) {
                UsageEvents.Event.ACTIVITY_RESUMED -> {
                    // another screen of the same app goes on counting
                    if (pkg != e.packageName) { end(e.timeStamp); pkg = e.packageName; since = e.timeStamp }
                    cls = e.className
                }
                UsageEvents.Event.ACTIVITY_PAUSED -> if (pkg == e.packageName && cls == e.className) end(e.timeStamp)
                UsageEvents.Event.SCREEN_NON_INTERACTIVE, UsageEvents.Event.KEYGUARD_SHOWN, 26 /* shutting down */ -> end(e.timeStamp)
            }
        }
        val open = if (pkg != null) since else 0L
        end(now)
        return open.toString() + out
    }

    // ───────── power ─────────
    /** on battery | charge | the phone's own battery saver */
    @JvmStatic fun power(): String {
        val b = app.getSystemService(BatteryManager::class.java)
        val p = app.getSystemService(PowerManager::class.java)
        return "${if (b.isCharging) 0 else 1}|${b.getIntProperty(BatteryManager.BATTERY_PROPERTY_CAPACITY).coerceIn(0, 100)}|${if (p.isPowerSaveMode) 1 else 0}"
    }

    // ───────── music ─────────
    @JvmStatic fun media(title: String, sub: String, cover: String, playing: Boolean, pos: Long, dur: Long) {
        main.post { Player.show(app, Song(title, sub, cover, playing, pos, dur)) }
    }
    /** A song is being downloaded, or no longer. */
    @JvmStatic fun fetching(on: Boolean) { main.post { Fetch.set(app, on) } }
    @JvmStatic fun mediaOff() { main.post { Player.stop(app) } }

    // ───────── notices ─────────
    fun open(): PendingIntent = PendingIntent.getActivity(app, 0, Intent(app, LockinActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP), PendingIntent.FLAG_IMMUTABLE)
    @JvmStatic fun tell(title: String, body: String) = tellFrom(app, title, body)
    fun tellFrom(c: Context, title: String, body: String) {
        val tap = PendingIntent.getActivity(c, 0, Intent(c, LockinActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP), PendingIntent.FLAG_IMMUTABLE)
        val nm = c.getSystemService(NotificationManager::class.java)
        nm.createNotificationChannel(NotificationChannel("timer", "Timers", NotificationManager.IMPORTANCE_HIGH))
        nm.notify(title.hashCode(), Notification.Builder(c, "timer").setSmallIcon(R.drawable.note).setContentTitle(title).setContentText(body).setContentIntent(tap).setAutoCancel(true).build())
    }
    @JvmStatic fun askNotices() {
        if (Build.VERSION.SDK_INT < 33 || app.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED) return
        main.post { screen?.requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), 77) }
    }
    /** Android may put a hidden app to sleep, so the timer's end is left with its alarm clock. 0 takes it back. */
    @JvmStatic fun alarm(at: Long) {
        val am = app.getSystemService(AlarmManager::class.java)
        val pi = PendingIntent.getBroadcast(app, 1, Intent(app, TimerDone::class.java), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
        if (at <= 0) { am.cancel(pi); return }
        try { am.setExactAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, at, pi) } catch (_: SecurityException) { am.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, at, pi) }
    }
}

class TimerDone : BroadcastReceiver() {
    override fun onReceive(c: Context, i: Intent) { if (!Bridge.seen) Bridge.tellFrom(c, "Lock-in timer finished", "Time's up. Nice work.") }
}
