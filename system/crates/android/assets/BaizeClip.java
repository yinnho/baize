import android.content.ClipData;
import android.os.IBinder;
import android.os.Looper;
import java.lang.reflect.Method;

/**
 * Zero-APK native Android IClipboard helper executed via `app_process` as uid=2000 (`shell`).
 * Enables UTF-8 Chinese / emoji clipboard injection (`set <text>`) + `KEYCODE_PASTE` (279)
 * without installing any third-party keyboard APK.
 */
public class BaizeClip {
    private static Object getIClipboard() throws Exception {
        Class<?> sm = Class.forName("android.os.ServiceManager");
        Method getService = sm.getMethod("getService", String.class);
        IBinder binder = (IBinder) getService.invoke(null, "clipboard");
        if (binder == null) {
            throw new RuntimeException("clipboard service null");
        }
        Class<?> stub = Class.forName("android.content.IClipboard$Stub");
        Method asIface = stub.getMethod("asInterface", IBinder.class);
        return asIface.invoke(null, binder);
    }

    public static void main(String[] args) throws Exception {
        if (Looper.getMainLooper() == null) {
            Looper.prepareMainLooper();
        }
        if (args.length < 1) {
            System.err.println("usage: set <text> | get");
            System.exit(2);
        }
        Object svc = getIClipboard();
        String cmd = args[0];
        if ("set".equals(cmd)) {
            String text = args.length >= 2 ? args[1] : "";
            ClipData clip = ClipData.newPlainText("baize", text);
            for (Method m : svc.getClass().getMethods()) {
                if (!m.getName().equals("setPrimaryClip")) continue;
                Class<?>[] p = m.getParameterTypes();
                if (p.length == 4 && p[0] == ClipData.class && p[1] == String.class
                        && p[2] == String.class && p[3] == int.class) {
                    m.invoke(svc, clip, "com.android.shell", null, 0);
                    System.out.println("OK");
                    return;
                } else if (p.length == 3 && p[0] == ClipData.class
                        && p[1] == String.class && p[2] == int.class) {
                    m.invoke(svc, clip, "com.android.shell", 0);
                    System.out.println("OK");
                    return;
                } else if (p.length == 5 && p[0] == ClipData.class && p[1] == String.class
                        && p[2] == String.class && p[3] == int.class && p[4] == int.class) {
                    m.invoke(svc, clip, "com.android.shell", null, 0, 0);
                    System.out.println("OK");
                    return;
                }
            }
            throw new RuntimeException("no matching setPrimaryClip overload");
        }
        if ("get".equals(cmd)) {
            for (Method m : svc.getClass().getMethods()) {
                if (!m.getName().equals("getPrimaryClip")) continue;
                Class<?>[] p = m.getParameterTypes();
                Object res = null;
                if (p.length == 3 && p[0] == String.class
                        && p[1] == String.class && p[2] == int.class) {
                    res = m.invoke(svc, "com.android.shell", null, 0);
                } else if (p.length == 2 && p[0] == String.class && p[1] == int.class) {
                    res = m.invoke(svc, "com.android.shell", 0);
                } else if (p.length == 4 && p[0] == String.class
                        && p[1] == String.class && p[2] == int.class && p[3] == int.class) {
                    res = m.invoke(svc, "com.android.shell", null, 0, 0);
                } else {
                    continue;
                }
                if (res instanceof ClipData) {
                    ClipData cd = (ClipData) res;
                    if (cd.getItemCount() > 0 && cd.getItemAt(0).getText() != null) {
                        System.out.println(cd.getItemAt(0).getText().toString());
                    }
                }
                return;
            }
            throw new RuntimeException("no matching getPrimaryClip overload");
        }
        System.err.println("unknown command: " + cmd);
        System.exit(2);
    }
}
