package com.epicn.lockin

import android.app.Notification
import android.app.NotificationManager
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import android.os.PowerManager

/** Up while a song downloads: without it Android cuts the internet as soon as Lockin leaves the screen. */
class Fetch : Service() {
    companion object {
        private var on = false
        private var me: Fetch? = null
        fun set(c: Context, v: Boolean) {
            on = v
            if (v) try { c.startForegroundService(Intent(c, Fetch::class.java)) } catch (_: Exception) {}
            // (one still starting up ends itself, once it has shown its notice)
            else me?.stopSelf()
        }
    }
    private lateinit var awake: PowerManager.WakeLock
    override fun onBind(i: Intent?): IBinder? = null
    override fun onCreate() {
        super.onCreate()
        me = this
        awake = getSystemService(PowerManager::class.java).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "lockin:download").apply { setReferenceCounted(false) }
    }
    override fun onStartCommand(i: Intent?, flags: Int, id: Int): Int {
        val n = Notification.Builder(this, "music").setSmallIcon(R.drawable.note).setContentTitle("Downloading a song").setContentIntent(Bridge.open()).setOngoing(true).setShowWhen(false).setProgress(0, 0, true).build()
        try { if (Build.VERSION.SDK_INT >= 29) startForeground(8, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC) else startForeground(8, n) } catch (_: Exception) { stopSelf(); return START_NOT_STICKY }
        if (on) awake.acquire(60 * 60 * 1000L) else stopSelf()
        return START_NOT_STICKY
    }
    /** Android's own limit on long downloads. */
    override fun onTimeout(id: Int, type: Int) { stopSelf() }
    override fun onDestroy() {
        me = null
        if (awake.isHeld) awake.release()
        stopForeground(STOP_FOREGROUND_REMOVE)
        super.onDestroy()
    }
}
