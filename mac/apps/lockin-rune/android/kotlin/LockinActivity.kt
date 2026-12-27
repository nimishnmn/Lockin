package com.epicn.lockin

import android.os.Bundle
import android.os.Process
import dev.rune.RuneActivity

/** The one screen. Rune draws it; this tells Lockin when it is seen and when it is gone. */
class LockinActivity : RuneActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        System.loadLibrary("lockin_android")
        Bridge.start(applicationContext, this)
        super.onCreate(savedInstanceState)
    }
    override fun onStart() { super.onStart(); Bridge.screen = this; Bridge.seen = true; Bridge.command("show", 0) }
    override fun onStop() { Bridge.seen = false; Bridge.command("hide", 0); super.onStop() }
    override fun onDestroy() {
        val over = !isChangingConfigurations
        if (Bridge.screen === this) Bridge.screen = null
        if (over) { Bridge.command("end", 0); Player.stop(this) }
        super.onDestroy()
        // the next start gets a fresh app, never half of the old one
        if (over) Process.killProcess(Process.myPid())
    }
}
