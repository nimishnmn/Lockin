package com.epicn.lockin

import android.app.Notification
import android.app.Service
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.ServiceInfo
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.drawable.Icon
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.media.MediaMetadata
import android.media.session.MediaSession
import android.media.session.PlaybackState
import android.os.Build
import android.os.IBinder
import android.os.PowerManager

class Song(val title: String, val sub: String, val cover: String, val playing: Boolean, val pos: Long, val dur: Long)

/** Keeps the music going with the screen off, and gives it the lock screen's and headphones' buttons. The sound itself is Lockin's own. */
class Player : Service() {
    companion object {
        private var song: Song? = null
        private var me: Player? = null
        fun show(c: Context, s: Song) {
            song = s
            val on = me
            if (on != null) on.refresh()
            // (only from a playing song: a paused one needs no service yet)
            else if (s.playing) try { c.startForegroundService(Intent(c, Player::class.java)) } catch (_: Exception) {}
        }
        fun stop(c: Context) { song = null; c.stopService(Intent(c, Player::class.java)) }
    }
    private lateinit var session: MediaSession
    private lateinit var audio: AudioManager
    private lateinit var awake: PowerManager.WakeLock
    private var focus: AudioFocusRequest? = null
    private var resume = false
    private var art: Pair<String, Bitmap?>? = null
    private var front = false
    /** Headphones came out: stop, rather than play to the whole room. */
    private val unplugged = object : BroadcastReceiver() { override fun onReceive(c: Context, i: Intent) { Bridge.command("pause", 0) } }

    override fun onBind(i: Intent?): IBinder? = null
    override fun onCreate() {
        super.onCreate()
        me = this
        audio = getSystemService(AudioManager::class.java)
        awake = getSystemService(PowerManager::class.java).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "lockin:music").apply { setReferenceCounted(false) }
        session = MediaSession(this, "Lockin").apply {
            setCallback(object : MediaSession.Callback() {
                override fun onPlay() = Bridge.command("play", 0)
                override fun onPause() = Bridge.command("pause", 0)
                override fun onStop() = Bridge.command("pause", 0)
                override fun onSkipToNext() = Bridge.command("next", 0)
                override fun onSkipToPrevious() = Bridge.command("prev", 0)
                override fun onSeekTo(pos: Long) = Bridge.command("seek", pos)
            })
            setSessionActivity(Bridge.open())
            isActive = true
        }
        val f = IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY)
        if (Build.VERSION.SDK_INT >= 33) registerReceiver(unplugged, f, RECEIVER_NOT_EXPORTED) else registerReceiver(unplugged, f)
    }
    override fun onStartCommand(i: Intent?, flags: Int, id: Int): Int {
        i?.action?.let { Bridge.command(it, 0) }
        if (song == null) {
            // started, but already over: Android still wants its notice first
            if (!front) hold(Notification.Builder(this, "music").setSmallIcon(R.drawable.note).build())
            stopSelf()
        } else refresh()
        return START_NOT_STICKY
    }
    private fun hold(n: Notification) {
        front = true
        // (coming back from a long pause, Android may only allow a plain notice)
        try { if (Build.VERSION.SDK_INT >= 29) startForeground(7, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK) else startForeground(7, n) }
        catch (_: Exception) { getSystemService(android.app.NotificationManager::class.java).notify(7, n) }
    }
    private fun act(what: String, icon: Int, label: String): Notification.Action = Notification.Action.Builder(Icon.createWithResource("android", icon), label,
        android.app.PendingIntent.getService(this, what.hashCode(), Intent(this, Player::class.java).setAction(what), android.app.PendingIntent.FLAG_IMMUTABLE)).build()

    fun refresh() {
        val s = song ?: return
        if (art?.first != s.cover) art = s.cover to (if (s.cover.isEmpty()) null else try { BitmapFactory.decodeFile(s.cover) } catch (_: Throwable) { null })
        val pic = art?.second
        session.setMetadata(MediaMetadata.Builder().putString(MediaMetadata.METADATA_KEY_TITLE, s.title).putString(MediaMetadata.METADATA_KEY_ARTIST, s.sub)
            .putLong(MediaMetadata.METADATA_KEY_DURATION, s.dur).apply { if (pic != null) putBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART, pic) }.build())
        session.setPlaybackState(PlaybackState.Builder().setActions(PlaybackState.ACTION_PLAY or PlaybackState.ACTION_PAUSE or PlaybackState.ACTION_PLAY_PAUSE or PlaybackState.ACTION_SKIP_TO_NEXT or PlaybackState.ACTION_SKIP_TO_PREVIOUS or PlaybackState.ACTION_SEEK_TO)
            .setState(if (s.playing) PlaybackState.STATE_PLAYING else PlaybackState.STATE_PAUSED, s.pos, if (s.playing) 1f else 0f).build())
        val n = Notification.Builder(this, "music").setSmallIcon(R.drawable.note).setContentTitle(s.title).setContentText(s.sub).setLargeIcon(pic).setContentIntent(Bridge.open())
            .setVisibility(Notification.VISIBILITY_PUBLIC).setOngoing(s.playing).setShowWhen(false)
            .addAction(act("prev", android.R.drawable.ic_media_previous, "Previous"))
            .addAction(if (s.playing) act("pause", android.R.drawable.ic_media_pause, "Pause") else act("play", android.R.drawable.ic_media_play, "Play"))
            .addAction(act("next", android.R.drawable.ic_media_next, "Next"))
            .setStyle(Notification.MediaStyle().setMediaSession(session.sessionToken).setShowActionsInCompactView(0, 1, 2)).build()
        hold(n)
        if (s.playing) { @Suppress("WakelockTimeout") awake.acquire(); listen() }
        else {
            // paused: the notice stays, and can be swiped away
            if (awake.isHeld) awake.release()
            if (!resume) stopForeground(STOP_FOREGROUND_DETACH)
        }
    }
    /** Calls and other players get the speaker; short interruptions hand it back. */
    private fun listen() {
        if (focus != null) return
        val f = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
            .setAudioAttributes(AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).setContentType(AudioAttributes.CONTENT_TYPE_MUSIC).build())
            .setOnAudioFocusChangeListener { c ->
                when (c) {
                    AudioManager.AUDIOFOCUS_LOSS -> { resume = false; drop(); Bridge.command("pause", 0) }
                    AudioManager.AUDIOFOCUS_LOSS_TRANSIENT -> { resume = song?.playing == true; Bridge.command("pause", 0) }
                    AudioManager.AUDIOFOCUS_GAIN -> if (resume) { resume = false; Bridge.command("play", 0) }
                }
            }.build()
        focus = f
        audio.requestAudioFocus(f)
    }
    private fun drop() { focus?.let { audio.abandonAudioFocusRequest(it) }; focus = null }
    override fun onTaskRemoved(i: Intent?) { Bridge.command("end", 0); stopSelf() }
    override fun onDestroy() {
        me = null
        drop()
        unregisterReceiver(unplugged)
        if (awake.isHeld) awake.release()
        session.release()
        stopForeground(STOP_FOREGROUND_REMOVE)
        getSystemService(android.app.NotificationManager::class.java).cancel(7)
        super.onDestroy()
    }
}
