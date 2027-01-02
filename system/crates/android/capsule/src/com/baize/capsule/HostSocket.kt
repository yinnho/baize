package com.baize.capsule

import android.net.LocalSocket
import android.net.LocalSocketAddress
import android.util.Log
import java.nio.charset.StandardCharsets
import java.util.concurrent.Executors

/**
 * Lightweight Unix domain socket helper bridging the Android container to Baize host daemons
 * via the shared `/run/xdg/{shell,notif,ime}.sock` bind-mount (authenticated via `SO_PEERCRED`).
 */
internal object HostSocket {
    private const val TAG = "BaizeCapsule"
    const val SHELL_SOCK = "/run/xdg/shell.sock"
    const val NOTIF_SOCK = "/run/xdg/notif.sock"
    const val IME_SOCK = "/run/xdg/ime.sock"

    private val ioExec = Executors.newSingleThreadExecutor { r ->
        Thread(r, "baize-capsule-io").apply { isDaemon = true }
    }

    fun sendAsync(socketPath: String, jsonLine: String) {
        ioExec.execute { sendBlocking(socketPath, jsonLine) }
    }

    fun sendBlocking(socketPath: String, jsonLine: String): Boolean {
        return try {
            LocalSocket().use { sock ->
                sock.connect(LocalSocketAddress(socketPath, LocalSocketAddress.Namespace.FILESYSTEM))
                sock.soTimeout = 250
                val out = sock.outputStream
                out.write((jsonLine + "\n").toByteArray(StandardCharsets.UTF_8))
                out.flush()
                runCatching {
                    sock.shutdownOutput()
                    sock.inputStream.read()
                }
                true
            }
        } catch (e: Throwable) {
            Log.d(TAG, "send($socketPath) skipped: ${e.message}")
            false
        }
    }
}
