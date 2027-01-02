package com.baize.capsule;

import android.app.Activity;
import android.content.Intent;
import android.graphics.Color;
import android.os.Bundle;
import android.os.SystemClock;
import android.view.Gravity;
import android.view.View;
import android.widget.FrameLayout;
import android.widget.TextView;

import org.json.JSONObject;

/**
 * Minimal CATEGORY_HOME activity replacing Android's 172 MB Launcher3.
 * Whenever an Android app exits to HOME (or KEYCODE_HOME is triggered), this notifies
 * Baize host {@code aginx-term} over {@code /run/xdg/shell.sock} to return cleanly to
 * Baize Desktop without ever showing a duplicate Android launcher.
 */
public final class BaizeHomeActivity extends Activity {
    private boolean fromNewIntent = false;

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        FrameLayout root = new FrameLayout(this);
        root.setBackgroundColor(Color.rgb(13, 19, 28)); // #0D131C matches aginx-term backdrop

        TextView hint = new TextView(this);
        hint.setText("轻触返回白泽桌面");
        hint.setTextColor(Color.rgb(100, 116, 139));
        hint.setTextSize(15f);
        hint.setGravity(Gravity.CENTER);
        FrameLayout.LayoutParams lp = new FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.WRAP_CONTENT,
                FrameLayout.LayoutParams.WRAP_CONTENT,
                Gravity.CENTER);
        root.addView(hint, lp);
        root.setOnClickListener(new View.OnClickListener() {
            @Override
            public void onClick(View v) {
                notifyHostHome("tap", true);
            }
        });
        setContentView(root);
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        setIntent(intent);
        fromNewIntent = true;
    }

    @Override
    protected void onResume() {
        super.onResume();
        boolean newIntent = fromNewIntent;
        fromNewIntent = false;
        notifyHostHome(newIntent ? "home_key" : "resume", newIntent);
    }

    private void notifyHostHome(String reason, boolean explicit) {
        try {
            JSONObject obj = new JSONObject();
            obj.put("event", "home");
            obj.put("reason", reason);
            obj.put("explicit", explicit);
            obj.put("uptime_ms", SystemClock.elapsedRealtime());
            HostSocket.sendAsync(HostSocket.SHELL_SOCK, obj.toString());
        } catch (Throwable ignored) {}
    }
}
