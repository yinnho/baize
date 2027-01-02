package com.baize.capsule;

import android.app.Notification;
import android.os.Bundle;
import android.service.notification.NotificationListenerService;
import android.service.notification.StatusBarNotification;
import android.util.Log;

import org.json.JSONObject;

/**
 * Real-time notification forwarder for Baize Jianmu bus ({@code /run/xdg/notif.sock}).
 * Eliminates 6-second {@code dumpsys notification} polling latency down to &lt;50ms push.
 */
public final class BaizeNotifListener extends NotificationListenerService {
    private static final String TAG = "BaizeNotif";

    @Override
    public void onListenerConnected() {
        super.onListenerConnected();
        Log.i(TAG, "NotificationListener connected");
        try {
            JSONObject ready = new JSONObject();
            ready.put("event", "listener_ready");
            ready.put("ts", System.currentTimeMillis() / 1000L);
            HostSocket.sendAsync(HostSocket.NOTIF_SOCK, ready.toString());
        } catch (Throwable ignored) {}
    }

    @Override
    public void onNotificationPosted(StatusBarNotification sbn) {
        if (sbn == null) {
            return;
        }
        String pkg = sbn.getPackageName();
        if (!"com.tencent.mm".equals(pkg)) {
            return;
        }
        Notification notif = sbn.getNotification();
        if (notif == null) {
            return;
        }
        Bundle extras = notif.extras;
        if (extras == null) {
            return;
        }
        String title = seqStr(extras.getCharSequence(Notification.EXTRA_TITLE));
        String text = seqStr(extras.getCharSequence(Notification.EXTRA_TEXT));
        if (text.isEmpty()) {
            text = seqStr(extras.getCharSequence(Notification.EXTRA_BIG_TEXT));
        }
        if (title.isEmpty() || text.isEmpty()) {
            return;
        }
        String convTitle = seqStr(extras.getCharSequence(Notification.EXTRA_CONVERSATION_TITLE));
        String channelId = "";
        try {
            String cid = notif.getChannelId();
            if (cid != null) {
                channelId = cid;
            }
        } catch (Throwable ignored) {}
        String category = notif.category != null ? notif.category : "";
        String key = sbn.getKey() != null ? sbn.getKey() : "";
        long postMs = sbn.getPostTime();
        long ts = postMs > 10_000_000_000L ? (postMs / 1000L) : postMs;
        if (ts <= 0L) {
            ts = System.currentTimeMillis() / 1000L;
        }

        try {
            JSONObject obj = new JSONObject();
            obj.put("event", "notif");
            obj.put("pkg", pkg);
            obj.put("key", key);
            obj.put("title", title);
            obj.put("text", text);
            obj.put("conv_title", convTitle);
            obj.put("channel_id", channelId);
            obj.put("category", category);
            obj.put("ongoing", sbn.isOngoing());
            obj.put("ts", ts);
            HostSocket.sendAsync(HostSocket.NOTIF_SOCK, obj.toString());
        } catch (Throwable e) {
            Log.w(TAG, "serialize notif failed: " + e.getMessage());
        }
    }

    private static String seqStr(CharSequence cs) {
        return cs == null ? "" : cs.toString().trim();
    }
}
