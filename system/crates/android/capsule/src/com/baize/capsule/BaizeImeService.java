package com.baize.capsule;

import android.graphics.Color;
import android.inputmethodservice.InputMethodService;
import android.net.LocalSocket;
import android.net.LocalSocketAddress;
import android.os.Handler;
import android.os.Looper;
import android.text.InputType;
import android.util.Log;
import android.view.KeyEvent;
import android.view.View;
import android.view.ViewGroup;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;
import android.widget.FrameLayout;

import org.json.JSONObject;

import java.io.BufferedReader;
import java.io.InputStreamReader;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.util.concurrent.LinkedBlockingQueue;

/**
 * Native Baize Chinese Pinyin IME bridge replacing Android's 155 MB LatinIME.
 *
 * <p>Renders an empty dark placeholder matching the host DRM keyboard height so Android apps
 * (WeChat, Alipay, etc.) scroll their chat input bars directly above Baize's native DRM Pinyin
 * keyboard, and streams EditorInfo show/hide events &amp; commit/composing/backspace/enter
 * commands bidirectionally over {@code /run/xdg/ime.sock}.
 */
public final class BaizeImeService extends InputMethodService {
    private static final String TAG = "BaizeIME";

    private final Handler mainHandler = new Handler(Looper.getMainLooper());
    private final LinkedBlockingQueue<String> outQueue = new LinkedBlockingQueue<>(128);

    private View placeholderView;
    private int currentHeightPx = 0;
    private volatile boolean destroyed = false;
    private volatile boolean inputShowing = false;
    private volatile LocalSocket activeSock = null;
    private Thread ioThread;
    private Thread writerThread;

    @Override
    public void onCreate() {
        super.onCreate();
        int screenH = getResources().getDisplayMetrics().heightPixels;
        // Default matches KeyboardMode::Web height (~34% of portrait panel); refined live by host
        currentHeightPx = Math.max(420, (int) (screenH * 0.34f));
        startSocketWorker();
    }

    @Override
    public void onDestroy() {
        destroyed = true;
        closeActiveSocket();
        if (ioThread != null) {
            ioThread.interrupt();
        }
        if (writerThread != null) {
            writerThread.interrupt();
        }
        super.onDestroy();
    }

    @Override
    public boolean onEvaluateFullscreenMode() {
        return false;
    }

    @Override
    public boolean onEvaluateInputViewShown() {
        return true;
    }

    @Override
    public View onCreateInputView() {
        FrameLayout root = new FrameLayout(this);
        root.setBackgroundColor(Color.rgb(20, 24, 31));
        View spacer = new View(this);
        spacer.setBackgroundColor(Color.rgb(20, 24, 31));
        FrameLayout.LayoutParams lp = new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                currentHeightPx);
        root.addView(spacer, lp);
        placeholderView = spacer;
        return root;
    }

    @Override
    public void onStartInputView(EditorInfo info, boolean restarting) {
        super.onStartInputView(info, restarting);
        inputShowing = true;
        if (activeSock == null && ioThread != null) {
            ioThread.interrupt();
        }
        enqueueShowEvent(info);
    }

    @Override
    public void onFinishInputView(boolean finishingInput) {
        super.onFinishInputView(finishingInput);
        if (inputShowing) {
            inputShowing = false;
            enqueueHideEvent();
        }
    }

    @Override
    public void onWindowHidden() {
        super.onWindowHidden();
        if (inputShowing) {
            inputShowing = false;
            enqueueHideEvent();
        }
    }

    private void enqueueShowEvent(EditorInfo info) {
        try {
            int inputType = info != null ? info.inputType : InputType.TYPE_CLASS_TEXT;
            int imeOptions = info != null ? info.imeOptions : 0;
            int classBits = inputType & InputType.TYPE_MASK_CLASS;
            int varBits = inputType & InputType.TYPE_MASK_VARIATION;
            boolean multiline = (inputType & InputType.TYPE_TEXT_FLAG_MULTI_LINE) != 0;
            boolean password = (classBits == InputType.TYPE_CLASS_TEXT
                    && (varBits == InputType.TYPE_TEXT_VARIATION_PASSWORD
                    || varBits == InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD
                    || varBits == InputType.TYPE_TEXT_VARIATION_WEB_PASSWORD))
                    || (classBits == InputType.TYPE_CLASS_NUMBER
                    && varBits == InputType.TYPE_NUMBER_VARIATION_PASSWORD);
            boolean number = (classBits == InputType.TYPE_CLASS_NUMBER
                    || classBits == InputType.TYPE_CLASS_PHONE);
            int actionId = imeOptions & EditorInfo.IME_MASK_ACTION;
            boolean hasText = false;
            InputConnection ic = getCurrentInputConnection();
            if (ic != null) {
                CharSequence before = ic.getTextBeforeCursor(1, 0);
                hasText = before != null && before.length() > 0;
            }
            JSONObject obj = new JSONObject();
            obj.put("event", "show");
            obj.put("input_type", inputType);
            obj.put("ime_options", imeOptions);
            obj.put("action_id", actionId);
            obj.put("single_line", !multiline);
            obj.put("password", password);
            obj.put("number", number);
            obj.put("has_text", hasText);
            obj.put("pkg", info != null && info.packageName != null ? info.packageName : "");
            enqueueLine(obj.toString());
        } catch (Throwable e) {
            Log.w(TAG, "enqueueShowEvent failed: " + e.getMessage());
        }
    }

    private void enqueueHideEvent() {
        try {
            JSONObject obj = new JSONObject();
            obj.put("event", "hide");
            enqueueLine(obj.toString());
        } catch (Throwable ignored) {}
    }

    private void enqueueLine(String line) {
        if (!outQueue.offer(line)) {
            outQueue.poll();
            outQueue.offer(line);
        }
    }

    private void closeActiveSocket() {
        LocalSocket s = activeSock;
        activeSock = null;
        if (s != null) {
            try {
                s.close();
            } catch (Throwable ignored) {}
        }
    }

    private void startSocketWorker() {
        ioThread = new Thread(() -> {
            while (!destroyed) {
                LocalSocket sock = null;
                try {
                    sock = new LocalSocket();
                    sock.connect(new LocalSocketAddress(
                            HostSocket.IME_SOCK, LocalSocketAddress.Namespace.FILESYSTEM));
                    activeSock = sock;
                    Log.i(TAG, "connected to " + HostSocket.IME_SOCK);

                    // Resync current visibility immediately upon (re)connect
                    if (inputShowing) {
                        mainHandler.post(() -> enqueueShowEvent(getCurrentInputEditorInfo()));
                    } else {
                        JSONObject hello = new JSONObject();
                        hello.put("event", "ready");
                        enqueueLine(hello.toString());
                    }

                    BufferedReader br = new BufferedReader(
                            new InputStreamReader(sock.getInputStream(), StandardCharsets.UTF_8));
                    String line;
                    while (!destroyed && (line = br.readLine()) != null) {
                        final String cmdLine = line.trim();
                        if (!cmdLine.isEmpty()) {
                            mainHandler.post(() -> handleHostCommand(cmdLine));
                        }
                    }
                } catch (Throwable e) {
                    Log.d(TAG, "ime.sock wait/reconnect: " + e.getMessage());
                } finally {
                    closeActiveSocket();
                    if (sock != null) {
                        try {
                            sock.close();
                        } catch (Throwable ignored) {}
                    }
                }
                try {
                    Thread.sleep(inputShowing ? 200L : 800L);
                } catch (InterruptedException ignored) {}
            }
        }, "baize-ime-rx");
        ioThread.setDaemon(true);
        ioThread.start();

        writerThread = new Thread(() -> {
            while (!destroyed) {
                try {
                    String line = outQueue.take();
                    LocalSocket sock = activeSock;
                    if (sock == null) {
                        continue;
                    }
                    OutputStream out = sock.getOutputStream();
                    out.write((line + "\n").getBytes(StandardCharsets.UTF_8));
                    out.flush();
                } catch (InterruptedException e) {
                    if (destroyed) {
                        break;
                    }
                } catch (Throwable e) {
                    closeActiveSocket();
                }
            }
        }, "baize-ime-tx");
        writerThread.setDaemon(true);
        writerThread.start();
    }

    private void handleHostCommand(String jsonLine) {
        try {
            JSONObject obj = new JSONObject(jsonLine);
            String cmd = obj.optString("cmd", "");
            switch (cmd) {
                case "height": {
                    int px = obj.optInt("px", 0);
                    if (px >= 240 && px <= 1600 && px != currentHeightPx) {
                        currentHeightPx = px;
                        if (placeholderView != null) {
                            ViewGroup.LayoutParams lp = placeholderView.getLayoutParams();
                            if (lp != null) {
                                lp.height = px;
                                placeholderView.setLayoutParams(lp);
                                placeholderView.requestLayout();
                            }
                        }
                    }
                    break;
                }
                case "commit": {
                    String text = obj.optString("text", "");
                    String preedit = obj.optString("preedit", "");
                    InputConnection ic = getCurrentInputConnection();
                    if (ic != null) {
                        ic.beginBatchEdit();
                        if (!text.isEmpty()) {
                            ic.commitText(text, 1);
                        }
                        if (!preedit.isEmpty()) {
                            ic.setComposingText(preedit, 1);
                        } else {
                            ic.finishComposingText();
                        }
                        ic.endBatchEdit();
                    }
                    break;
                }
                case "composing": {
                    String text = obj.optString("text", "");
                    InputConnection ic = getCurrentInputConnection();
                    if (ic != null) {
                        if (text.isEmpty()) {
                            ic.setComposingText("", 1);
                            ic.finishComposingText();
                        } else {
                            ic.setComposingText(text, 1);
                        }
                    }
                    break;
                }
                case "backspace": {
                    InputConnection ic = getCurrentInputConnection();
                    if (ic != null) {
                        CharSequence sel = ic.getSelectedText(0);
                        if (sel != null && sel.length() > 0) {
                            ic.commitText("", 1);
                        } else {
                            int delLen = 1;
                            CharSequence before = ic.getTextBeforeCursor(2, 0);
                            if (before != null && before.length() == 2
                                    && Character.isLowSurrogate(before.charAt(1))
                                    && Character.isHighSurrogate(before.charAt(0))) {
                                delLen = 2;
                            }
                            if (!ic.deleteSurroundingText(delLen, 0)) {
                                sendDownUpKeyEvents(KeyEvent.KEYCODE_DEL);
                            }
                        }
                    }
                    break;
                }
                case "enter": {
                    InputConnection ic = getCurrentInputConnection();
                    if (ic != null) {
                        ic.finishComposingText();
                        EditorInfo ei = getCurrentInputEditorInfo();
                        int opts = ei != null ? ei.imeOptions : 0;
                        int action = opts & EditorInfo.IME_MASK_ACTION;
                        boolean noAction = (opts & EditorInfo.IME_FLAG_NO_ENTER_ACTION) != 0;
                        if (!noAction && (action == EditorInfo.IME_ACTION_SEND
                                || action == EditorInfo.IME_ACTION_SEARCH
                                || action == EditorInfo.IME_ACTION_GO
                                || action == EditorInfo.IME_ACTION_DONE
                                || action == EditorInfo.IME_ACTION_NEXT)) {
                            ic.performEditorAction(action);
                        } else {
                            sendDownUpKeyEvents(KeyEvent.KEYCODE_ENTER);
                        }
                    }
                    break;
                }
                case "key": {
                    int code = obj.optInt("code", 0);
                    if (code > 0) {
                        sendDownUpKeyEvents(code);
                    }
                    break;
                }
                case "hide": {
                    InputConnection ic = getCurrentInputConnection();
                    if (ic != null) {
                        ic.setComposingText("", 1);
                        ic.finishComposingText();
                    }
                    requestHideSelf(0);
                    break;
                }
                case "ping": {
                    JSONObject pong = new JSONObject();
                    pong.put("event", "pong");
                    pong.put("showing", isInputViewShown());
                    enqueueLine(pong.toString());
                    break;
                }
                default:
                    break;
            }
        } catch (Throwable e) {
            Log.w(TAG, "handleHostCommand error: " + e.getMessage());
        }
    }
}
