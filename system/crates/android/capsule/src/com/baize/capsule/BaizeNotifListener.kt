package com.baize.capsule

import android.app.Notification
import android.service.notification.NotificationListenerService
import android.service.notification.StatusBarNotification
import android.util.Log
import org.json.JSONObject

/**
 * Real-time notification forwarder for Baize Jianmu bus (`/run/xdg/notif.sock`).
 * Delivers WeChat message notifications to host in <5ms (measured 1.4ms on Pixel 5).
 */
class BaizeNotifListener : NotificationListenerService() {
    override fun onListenerConnected() {
        super.onListenerConnected()
        Log.i(TAG, "NotificationListener connected")
        try {
            val ready = JSONObject().apply {
                put("event", "listener_ready")
                put("ts", System.currentTimeMillis() / 1000L)
            }
            HostSocket.sendAsync(HostSocket.NOTIF_SOCK, ready.toString())
        } catch (_: Throwable) {
        }
    }

    override fun onNotificationPosted(sbn: StatusBarNotification?) {
        if (sbn == null || sbn.packageName != WECHAT_PKG || sbn.isOngoing) return
        val notif = sbn.notification ?: return
        // Skip Android group summary notifications ("3 new messages from 2 chats") so they don't duplicate real messages.
        if ((notif.flags and Notification.FLAG_GROUP_SUMMARY) != 0) return
        val extras = notif.extras ?: return

        val title = seqStr(extras.getCharSequence(Notification.EXTRA_TITLE)).take(MAX_TITLE_CHARS)
        val text = seqStr(extras.getCharSequence(Notification.EXTRA_TEXT))
            .ifEmpty { seqStr(extras.getCharSequence(Notification.EXTRA_BIG_TEXT)) }
            .take(MAX_TEXT_CHARS)
        if (title.isEmpty() || text.isEmpty()) return

        val convTitle = seqStr(extras.getCharSequence(Notification.EXTRA_CONVERSATION_TITLE))
            .take(MAX_TITLE_CHARS)
        val channelId = runCatching { notif.channelId.orEmpty() }.getOrDefault("")
        val category = notif.category.orEmpty()
        val key = sbn.key.orEmpty()
        val rawMs = if (notif.`when` > 1_000_000_000L) notif.`when` else sbn.postTime
        val ts = when {
            rawMs > 10_000_000_000L -> rawMs / 1000L
            rawMs > 0L -> rawMs
            else -> System.currentTimeMillis() / 1000L
        }

        try {
            val obj = JSONObject().apply {
                put("event", "notif")
                put("pkg", WECHAT_PKG)
                put("key", key)
                put("title", title)
                put("text", text)
                put("conv_title", convTitle)
                put("channel_id", channelId)
                put("category", category)
                put("ongoing", false)
                put("ts", ts)
            }
            HostSocket.sendAsync(HostSocket.NOTIF_SOCK, obj.toString())
        } catch (e: Throwable) {
            Log.w(TAG, "serialize notif failed: ${e.message}")
        }
    }

    companion object {
        private const val TAG = "BaizeNotif"
        private const val WECHAT_PKG = "com.tencent.mm"
        private const val MAX_TITLE_CHARS = 256
        private const val MAX_TEXT_CHARS = 8192

        private fun seqStr(cs: CharSequence?): String = cs?.toString()?.trim().orEmpty()
    }
}
