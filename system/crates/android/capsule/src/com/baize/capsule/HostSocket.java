package com.baize.capsule;

import android.net.LocalSocket;
import android.net.LocalSocketAddress;
import android.util.Log;

import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/**
 * Lightweight Unix domain socket helper bridging the Android container to Baize host daemons
 * via the shared {@code /run/xdg/*.sock} bind-mount.
 */
final class HostSocket {
    private static final String TAG = "BaizeCapsule";
    static final String SHELL_SOCK = "/run/xdg/shell.sock";
    static final String NOTIF_SOCK = "/run/xdg/notif.sock";
    static final String IME_SOCK = "/run/xdg/ime.sock";

    private static final ExecutorService IO_EXEC = Executors.newSingleThreadExecutor(r -> {
        Thread t = new Thread(r, "baize-capsule-io");
        t.setDaemon(true);
        return t;
    });

    private HostSocket() {}

    static void sendAsync(final String socketPath, final String jsonLine) {
        IO_EXEC.execute(() -> sendBlocking(socketPath, jsonLine));
    }

    static boolean sendBlocking(String socketPath, String jsonLine) {
        LocalSocket sock = null;
        try {
            sock = new LocalSocket();
            sock.connect(new LocalSocketAddress(socketPath, LocalSocketAddress.Namespace.FILESYSTEM));
            sock.setSoTimeout(500);
            OutputStream out = sock.getOutputStream();
            byte[] data = (jsonLine + "\n").getBytes(StandardCharsets.UTF_8);
            out.write(data);
            out.flush();
            return true;
        } catch (Throwable e) {
            Log.d(TAG, "send(" + socketPath + ") skipped: " + e.getMessage());
            return false;
        } finally {
            if (sock != null) {
                try {
                    sock.close();
                } catch (Throwable ignored) {}
            }
        }
    }
}
