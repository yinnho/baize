package com.baize.capsule

import android.app.Activity
import android.content.Intent
import android.graphics.Color
import android.os.Bundle
import android.os.SystemClock
import android.view.Gravity
import android.widget.FrameLayout
import android.widget.TextView
import org.json.JSONObject

/**
 * Minimal CATEGORY_HOME activity replacing Android's Launcher3.
 *
 * Initial cold-boot resume (`!hasEverPaused && !fromNewIntent`) stays quiet on a dark `#0D131C`
 * canvas so launching an Android app on cold boot is never falsely aborted. Once another app
 * has covered Home (`hasEverPaused`) or `KEYCODE_HOME` (`onNewIntent`) / screen tap fires, it
 * notifies host `aginx-term` over `/run/xdg/shell.sock` to return straight to Baize Desktop.
 */
class BaizeHomeActivity : Activity() {
    private var hasEverPaused = false
    private var fromNewIntent = false

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val root = FrameLayout(this).apply {
            setBackgroundColor(Color.rgb(13, 19, 28)) // #0D131C matches aginx-term backdrop
            setOnClickListener { notifyHostHome(reason = "tap", explicit = true) }
        }
        val hint = TextView(this).apply {
            text = "轻触返回白泽桌面"
            setTextColor(Color.rgb(100, 116, 139))
            textSize = 15f
            gravity = Gravity.CENTER
        }
        root.addView(
            hint,
            FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.WRAP_CONTENT,
                FrameLayout.LayoutParams.WRAP_CONTENT,
                Gravity.CENTER,
            ),
        )
        setContentView(root)
    }

    override fun onNewIntent(intent: Intent?) {
        super.onNewIntent(intent)
        setIntent(intent)
        fromNewIntent = true
    }

    override fun onPause() {
        hasEverPaused = true
        super.onPause()
    }

    override fun onResume() {
        super.onResume()
        val explicitHomeKey = fromNewIntent
        fromNewIntent = false
        when {
            explicitHomeKey -> notifyHostHome(reason = "home_key", explicit = true)
            hasEverPaused -> notifyHostHome(reason = "app_exit", explicit = true)
            // After initial container boot (>25s uptime), a fresh onCreate->onResume means
            // user pressed HOME / exited an app after LMK eviction or capsule upgrade.
            SystemClock.elapsedRealtime() >= 25_000L ->
                notifyHostHome(reason = "home_resume", explicit = true)
            // Initial cold-boot launch (<25s): stay silent so target app (e.g. WeChat) opens cleanly
        }
    }

    private fun notifyHostHome(reason: String, explicit: Boolean) {
        try {
            val obj = JSONObject().apply {
                put("event", "home")
                put("reason", reason)
                put("explicit", explicit)
                put("uptime_ms", SystemClock.elapsedRealtime())
            }
            HostSocket.sendAsync(HostSocket.SHELL_SOCK, obj.toString())
        } catch (_: Throwable) {
        }
    }
}
