package com.baize.capsule

import android.graphics.Color
import android.inputmethodservice.InputMethodService
import android.net.LocalSocket
import android.net.LocalSocketAddress
import android.os.Handler
import android.os.Looper
import android.text.InputType
import android.util.Log
import android.view.KeyEvent
import android.view.View
import android.view.ViewGroup
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection
import android.widget.FrameLayout
import org.json.JSONObject
import java.io.BufferedReader
import java.io.InputStreamReader
import java.nio.charset.StandardCharsets
import java.util.concurrent.LinkedBlockingQueue

/**
 * Native Baize Chinese Pinyin IME bridge replacing Android's LatinIME.
 *
 * - Renders an empty placeholder view sized pixel-for-pixel to host `KeyboardMode::Web` height
 *   so Android apps (WeChat, Alipay, etc.) scroll their input bars cleanly above Baize's DRM keyboard.
 * - Parks idle with **zero CPU wakeups & zero logcat spam** while no input field is focused.
 * - Streams `show` (including focus switches/restarts), `state` (`has_text`), and `hide` events
 *   to `/run/xdg/ime.sock` and applies `height` / `commit` / `composing` / `backspace` / `enter` /
 *   `key` / `hide` commands from host `aginx-term`.
 */
class BaizeImeService : InputMethodService() {
    private val mainHandler = Handler(Looper.getMainLooper())
    private val outQueue = LinkedBlockingQueue<String>(128)
    private val wakeMonitor = Object()

    private var placeholderView: View? = null
    private var currentHeightPx: Int = 0
    private var lastHasText: Boolean? = null

    @Volatile private var destroyed = false
    @Volatile private var inputShowing = false
    @Volatile private var pendingHide = false
    @Volatile private var activeSock: LocalSocket? = null

    private var rxThread: Thread? = null
    private var txThread: Thread? = null

    override fun onCreate() {
        super.onCreate()
        val screenH = resources.displayMetrics.heightPixels
        currentHeightPx = (screenH * 0.34f).toInt().coerceAtLeast(420)
        startSocketWorkers()
    }

    override fun onDestroy() {
        destroyed = true
        closeActiveSocket()
        synchronized(wakeMonitor) { wakeMonitor.notifyAll() }
        rxThread?.interrupt()
        txThread?.interrupt()
        super.onDestroy()
    }

    override fun onEvaluateFullscreenMode(): Boolean = false

    override fun onEvaluateInputViewShown(): Boolean = true

    override fun onCreateInputView(): View {
        val root = FrameLayout(this).apply { setBackgroundColor(Color.rgb(20, 24, 31)) }
        val spacer = View(this).apply { setBackgroundColor(Color.rgb(20, 24, 31)) }
        root.addView(
            spacer,
            FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, currentHeightPx),
        )
        placeholderView = spacer
        return root
    }

    override fun onStartInputView(info: EditorInfo?, restarting: Boolean) {
        super.onStartInputView(info, restarting)
        pendingHide = false
        inputShowing = true
        synchronized(wakeMonitor) { wakeMonitor.notifyAll() }
        enqueueShowEvent(info, restarting)
    }

    override fun onFinishInputView(finishingInput: Boolean) {
        super.onFinishInputView(finishingInput)
        notifyHiddenIfNeeded()
    }

    override fun onWindowHidden() {
        super.onWindowHidden()
        notifyHiddenIfNeeded()
    }

    override fun onUpdateSelection(
        oldSelStart: Int,
        oldSelEnd: Int,
        newSelStart: Int,
        newSelEnd: Int,
        candidatesStart: Int,
        candidatesEnd: Int,
    ) {
        super.onUpdateSelection(
            oldSelStart, oldSelEnd, newSelStart, newSelEnd, candidatesStart, candidatesEnd,
        )
        if (!inputShowing) return
        val hasText = queryHasText(currentInputConnection)
        if (hasText != lastHasText) {
            lastHasText = hasText
            try {
                enqueueLine(
                    JSONObject().apply {
                        put("event", "state")
                        put("has_text", hasText)
                    }.toString(),
                )
            } catch (_: Throwable) {
            }
        }
    }

    private fun notifyHiddenIfNeeded() {
        if (!inputShowing) return
        inputShowing = false
        lastHasText = null
        pendingHide = true
        synchronized(wakeMonitor) { wakeMonitor.notifyAll() }
        try {
            enqueueLine(JSONObject().apply { put("event", "hide") }.toString())
        } catch (_: Throwable) {
        }
    }

    private fun queryHasText(ic: InputConnection?): Boolean {
        if (ic == null) return false
        val before = ic.getTextBeforeCursor(1, 0)
        if (before != null && before.isNotEmpty()) return true
        val after = ic.getTextAfterCursor(1, 0)
        return after != null && after.isNotEmpty()
    }

    private fun enqueueShowEvent(info: EditorInfo?, restarting: Boolean) {
        try {
            val inputType = info?.inputType ?: InputType.TYPE_CLASS_TEXT
            val imeOptions = info?.imeOptions ?: 0
            val classBits = inputType and InputType.TYPE_MASK_CLASS
            val varBits = inputType and InputType.TYPE_MASK_VARIATION
            val multiline = (inputType and InputType.TYPE_TEXT_FLAG_MULTI_LINE) != 0
            val password = (
                classBits == InputType.TYPE_CLASS_TEXT && (
                    varBits == InputType.TYPE_TEXT_VARIATION_PASSWORD ||
                        varBits == InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD ||
                        varBits == InputType.TYPE_TEXT_VARIATION_WEB_PASSWORD
                    )
                ) || (
                classBits == InputType.TYPE_CLASS_NUMBER &&
                    varBits == InputType.TYPE_NUMBER_VARIATION_PASSWORD
                )
            val number = classBits == InputType.TYPE_CLASS_NUMBER ||
                classBits == InputType.TYPE_CLASS_PHONE
            val actionId = imeOptions and EditorInfo.IME_MASK_ACTION
            val hasText = queryHasText(currentInputConnection)
            lastHasText = hasText

            val obj = JSONObject().apply {
                put("event", "show")
                put("restarting", restarting)
                put("input_type", inputType)
                put("ime_options", imeOptions)
                put("action_id", actionId)
                put("single_line", !multiline)
                put("password", password)
                put("number", number)
                put("has_text", hasText)
                put("pkg", info?.packageName.orEmpty())
            }
            enqueueLine(obj.toString())
        } catch (e: Throwable) {
            Log.w(TAG, "enqueueShowEvent failed: ${e.message}")
        }
    }

    private fun enqueueLine(line: String) {
        if (!outQueue.offer(line)) {
            outQueue.poll()
            outQueue.offer(line)
        }
    }

    private fun closeActiveSocket() {
        val s = activeSock
        activeSock = null
        if (s != null) {
            runCatching { s.close() }
        }
    }

    private fun startSocketWorkers() {
        rxThread = Thread({
            var loggedWait = false
            var backoffMs = 200L
            while (!destroyed) {
                // Zero-CPU idle park when no input field is showing (e.g. Baize Desktop / Mode A)
                synchronized(wakeMonitor) {
                    while (!destroyed && !inputShowing && !pendingHide) {
                        loggedWait = false
                        backoffMs = 200L
                        try {
                            wakeMonitor.wait()
                        } catch (_: InterruptedException) {
                            if (destroyed) return@Thread
                        }
                    }
                }
                if (destroyed) break

                var sock: LocalSocket? = null
                try {
                    sock = LocalSocket().apply {
                        connect(
                            LocalSocketAddress(
                                HostSocket.IME_SOCK,
                                LocalSocketAddress.Namespace.FILESYSTEM,
                            ),
                        )
                    }
                    activeSock = sock
                    loggedWait = false
                    backoffMs = 200L
                    Log.i(TAG, "connected to ${HostSocket.IME_SOCK}")

                    // Resync current editor visibility right after connection opens
                    mainHandler.post {
                        if (inputShowing) {
                            pendingHide = false
                            enqueueShowEvent(currentInputEditorInfo, restarting = false)
                        } else if (pendingHide) {
                            pendingHide = false
                            enqueueLine(JSONObject().apply { put("event", "hide") }.toString())
                        } else {
                            enqueueLine(JSONObject().apply { put("event", "ready") }.toString())
                        }
                    }

                    val reader = BufferedReader(
                        InputStreamReader(sock.inputStream, StandardCharsets.UTF_8),
                    )
                    while (!destroyed) {
                        val line = reader.readLine() ?: break
                        val trimmed = line.trim()
                        if (trimmed.isNotEmpty()) {
                            mainHandler.post { handleHostCommand(trimmed) }
                        }
                    }
                } catch (e: Throwable) {
                    if (!loggedWait) {
                        Log.d(TAG, "ime.sock unavailable (${e.message}), waiting")
                        loggedWait = true
                    }
                } finally {
                    closeActiveSocket()
                    sock?.let { runCatching { it.close() } }
                }

                if (!destroyed && inputShowing) {
                    synchronized(wakeMonitor) {
                        if (!destroyed && inputShowing) {
                            try {
                                wakeMonitor.wait(backoffMs)
                            } catch (_: InterruptedException) {
                            }
                            backoffMs = (backoffMs * 2L).coerceAtMost(1000L)
                        }
                    }
                }
            }
        }, "baize-ime-rx").apply {
            isDaemon = true
            start()
        }

        txThread = Thread({
            while (!destroyed) {
                try {
                    val line = outQueue.take()
                    val sock = activeSock ?: continue
                    val out = sock.outputStream
                    out.write((line + "\n").toByteArray(StandardCharsets.UTF_8))
                    out.flush()
                } catch (_: InterruptedException) {
                    if (destroyed) break
                } catch (_: Throwable) {
                    closeActiveSocket()
                }
            }
        }, "baize-ime-tx").apply {
            isDaemon = true
            start()
        }
    }

    private fun handleHostCommand(jsonLine: String) {
        try {
            val obj = JSONObject(jsonLine)
            when (obj.optString("cmd", "")) {
                "height" -> {
                    val px = obj.optInt("px", 0)
                    if (px in 200..1800 && px != currentHeightPx) {
                        currentHeightPx = px
                        placeholderView?.let { v ->
                            v.layoutParams?.let { lp ->
                                lp.height = px
                                v.layoutParams = lp
                                v.requestLayout()
                            }
                        }
                    }
                }
                "commit" -> {
                    val text = obj.optString("text", "")
                    val preedit = obj.optString("preedit", "")
                    val ic = currentInputConnection ?: return
                    ic.beginBatchEdit()
                    if (text.isNotEmpty()) {
                        ic.commitText(text, 1)
                    }
                    if (preedit.isNotEmpty()) {
                        ic.setComposingText(preedit, 1)
                    } else {
                        ic.finishComposingText()
                    }
                    ic.endBatchEdit()
                }
                "composing" -> {
                    val text = obj.optString("text", "")
                    val ic = currentInputConnection ?: return
                    if (text.isEmpty()) {
                        ic.setComposingText("", 1)
                        ic.finishComposingText()
                    } else {
                        ic.setComposingText(text, 1)
                    }
                }
                "backspace" -> {
                    val ic = currentInputConnection ?: return
                    val sel = ic.getSelectedText(0)
                    if (!sel.isNullOrEmpty()) {
                        ic.commitText("", 1)
                    } else {
                        val before = ic.getTextBeforeCursor(2, 0)
                        val delLen = if (
                            before != null && before.length == 2 &&
                            Character.isHighSurrogate(before[0]) &&
                            Character.isLowSurrogate(before[1])
                        ) 2 else 1
                        if (!ic.deleteSurroundingText(delLen, 0)) {
                            sendDownUpKeyEvents(KeyEvent.KEYCODE_DEL)
                        }
                    }
                }
                "enter" -> {
                    val ic = currentInputConnection ?: return
                    ic.finishComposingText()
                    val opts = currentInputEditorInfo?.imeOptions ?: 0
                    val action = opts and EditorInfo.IME_MASK_ACTION
                    val noAction = (opts and EditorInfo.IME_FLAG_NO_ENTER_ACTION) != 0
                    if (!noAction && action in ACTION_IDS) {
                        ic.performEditorAction(action)
                    } else {
                        sendDownUpKeyEvents(KeyEvent.KEYCODE_ENTER)
                    }
                }
                "key" -> {
                    val code = obj.optInt("code", 0)
                    if (code > 0) sendDownUpKeyEvents(code)
                }
                "hide" -> {
                    currentInputConnection?.let { ic ->
                        ic.setComposingText("", 1)
                        ic.finishComposingText()
                    }
                    requestHideSelf(0)
                }
                "ping" -> {
                    enqueueLine(
                        JSONObject().apply {
                            put("event", "pong")
                            put("showing", isInputViewShown)
                        }.toString(),
                    )
                }
            }
        } catch (e: Throwable) {
            Log.w(TAG, "handleHostCommand error: ${e.message}")
        }
    }

    companion object {
        private const val TAG = "BaizeIME"
        private val ACTION_IDS = intArrayOf(
            EditorInfo.IME_ACTION_SEND,
            EditorInfo.IME_ACTION_SEARCH,
            EditorInfo.IME_ACTION_GO,
            EditorInfo.IME_ACTION_DONE,
            EditorInfo.IME_ACTION_NEXT,
        )
    }
}
