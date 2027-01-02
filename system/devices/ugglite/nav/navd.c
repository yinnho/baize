// navd - ugglite capacitive navigation key remapper + evdev touch forwarder.
// Real Goodix touchscreen reports 3 nav keys as KEY_LEFTMETA(125)=left menu,
// KEY_F1(59)=middle home, KEY_F2(60)=right back on /dev/input/event3.
// Term's touch reader is pointed at our uinput virtual touch device
// (/dev/input/navtouch); we forward every real event unchanged and turn the
// three key presses into synthetic gestures on baize's capsule buttons:
//   left  -> tap capsule menu  (x=587,y=52)  opens 重新进入/关闭并返回桌面/取消
//   middle-> tap capsule close (x=665,y=52)  close current app -> desktop
//   right -> synthetic left-edge right swipe; app pages carry the compat
//            helper that translates it into page back/close (bz-ugglite-compat v2).
#define _GNU_SOURCE
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <stdint.h>
#include <unistd.h>
#include <fcntl.h>
#include <errno.h>
#include <dirent.h>
#include <poll.h>
#include <signal.h>
#include <time.h>
#include <sys/ioctl.h>
#include <sys/stat.h>
#include <sys/types.h>
#include <linux/input.h>
#include <linux/uinput.h>

#define KEY_NAV_MENU 125   // KEY_LEFTMETA
#define KEY_NAV_HOME 59    // KEY_F1
#define KEY_NAV_BACK 60    // KEY_F2

static int g_touch_w = 720, g_touch_h = 1280;
static int g_ufd = -1;
static int g_tid = 100;
static uint64_t g_last_ms[3];
static const int g_nav_codes[3] = { KEY_NAV_MENU, KEY_NAV_HOME, KEY_NAV_BACK };

static uint64_t now_ms(void) {
    struct timespec ts; clock_gettime(CLOCK_MONOTONIC, &ts);
    return (uint64_t)ts.tv_sec * 1000ull + ts.tv_nsec / 1000000ull;
}

static void emit(int fd, uint16_t type, uint16_t code, int32_t value) {
    struct input_event ev;
    memset(&ev, 0, sizeof(ev));
    ev.type = type; ev.code = code; ev.value = value;
    if (write(fd, &ev, sizeof(ev)) < 0) { /* ignore */ }
}

static void ui_emit_abs(int code, int value) {
    if (g_ufd >= 0) emit(g_ufd, EV_ABS, (uint16_t)code, value);
}
static void ui_syn(void) { emit(g_ufd, EV_SYN, SYN_REPORT, 0); }

// Tap at screen pixel (x,y) using MT protocol B slot 0 (same shape as Goodix stream).
static void tap(int x, int y) {
    if (g_ufd < 0) return;
    int tid = ++g_tid;
    ui_emit_abs(ABS_MT_SLOT, 0);
    ui_emit_abs(ABS_MT_TRACKING_ID, tid);
    ui_emit_abs(ABS_MT_TOUCH_MAJOR, 6);
    ui_emit_abs(ABS_MT_WIDTH_MAJOR, 6);
    ui_emit_abs(ABS_MT_POSITION_X, x);
    ui_emit_abs(ABS_MT_POSITION_Y, y);
    emit(g_ufd, EV_KEY, BTN_TOUCH, 1);
    ui_emit_abs(ABS_X, x);
    ui_emit_abs(ABS_Y, y);
    ui_syn();
    usleep(60000);
    ui_emit_abs(ABS_MT_SLOT, 0);
    ui_emit_abs(ABS_MT_TRACKING_ID, -1);
    emit(g_ufd, EV_KEY, BTN_TOUCH, 0);
    ui_syn();
}

// Left-edge right swipe: pages injected with the nav-back helper treat this as "返回上一级".
static void edge_swipe(void) {
    if (g_ufd < 0) return;
    int y = 640;
    int x = 2;
    ui_emit_abs(ABS_MT_SLOT, 0);
    ui_emit_abs(ABS_MT_TRACKING_ID, ++g_tid);
    ui_emit_abs(ABS_MT_TOUCH_MAJOR, 6);
    ui_emit_abs(ABS_MT_WIDTH_MAJOR, 6);
    ui_emit_abs(ABS_MT_POSITION_X, x);
    ui_emit_abs(ABS_MT_POSITION_Y, y);
    emit(g_ufd, EV_KEY, BTN_TOUCH, 1);
    ui_emit_abs(ABS_X, x);
    ui_emit_abs(ABS_Y, y);
    ui_syn();
    usleep(15000);
    for (x = 30; x <= 350; x += 20) {
        ui_emit_abs(ABS_MT_POSITION_X, x);
        ui_emit_abs(ABS_X, x);
        ui_syn();
        usleep(12000);
    }
    ui_emit_abs(ABS_MT_SLOT, 0);
    ui_emit_abs(ABS_MT_TRACKING_ID, -1);
    emit(g_ufd, EV_KEY, BTN_TOUCH, 0);
    ui_syn();
}

// Three-finger tap helper (kept for diagnostics; diting collapses it to single-tap).
static void multi_tap(int x, int y) {
    if (g_ufd < 0) return;
    for (int s = 0; s < 3; s++) {
        ui_emit_abs(ABS_MT_SLOT, s);
        ui_emit_abs(ABS_MT_TRACKING_ID, ++g_tid);
        ui_emit_abs(ABS_MT_TOUCH_MAJOR, 6);
        ui_emit_abs(ABS_MT_WIDTH_MAJOR, 6);
        ui_emit_abs(ABS_MT_POSITION_X, x + (s - 1) * 12);
        ui_emit_abs(ABS_MT_POSITION_Y, y);
    }
    emit(g_ufd, EV_KEY, BTN_TOUCH, 1);
    ui_emit_abs(ABS_X, x);
    ui_emit_abs(ABS_Y, y);
    ui_syn();
    usleep(90000);
    for (int s = 0; s < 3; s++) {
        ui_emit_abs(ABS_MT_SLOT, s);
        ui_emit_abs(ABS_MT_TRACKING_ID, -1);
    }
    emit(g_ufd, EV_KEY, BTN_TOUCH, 0);
    ui_syn();
}

static void on_nav_key(int idx);

static void check_cmd(void) {
    int fd = open("/run/navd.tap", O_RDONLY);
    if (fd < 0) return;
    char buf[128]; memset(buf, 0, sizeof(buf));
    ssize_t n = read(fd, buf, sizeof(buf) - 1);
    close(fd);
    unlink("/run/navd.tap");
    if (n <= 0) return;
    int a = 0, b = 0;
    if (sscanf(buf, "tap %d %d", &a, &b) == 2) { tap(a, b); return; }
    if (sscanf(buf, "triple %d %d", &a, &b) == 2) { multi_tap(a, b); return; }
    if (sscanf(buf, "key %d", &a) == 1 && a >= 0 && a < 3) { on_nav_key(a); return; }
    if (strstr(buf, "back")) { on_nav_key(2); return; }
    if (strstr(buf, "home")) { on_nav_key(1); return; }
    if (strstr(buf, "menu")) { on_nav_key(0); return; }
}

static void on_nav_key(int idx) {
    uint64_t t = now_ms();
    if (t - g_last_ms[idx] < 220) return;
    g_last_ms[idx] = t;
    // Capsule geometry at 720x1280 (chrome.rs): bar_h=85, menu center (587,52), close center (665,52).
    if (g_touch_w == 720 && g_touch_h == 1280) {
        if (idx == 0) tap(587, 52);        // menu capsule
        else if (idx == 1) tap(665, 52);    // home: close capsule -> desktop
        else edge_swipe();                  // back: left-edge swipe -> injected page JS handles back/close
    } else {
        int bar_h = (int)((128.0 * ((double)g_touch_w / 1080.0)) + 0.5);
        if (bar_h < 64) bar_h = 64;
        int inset = bar_h * 24 / 100; if (inset > 34) inset = 34;
        int usable = bar_h - inset;
        double s = (double)g_touch_w / 1080.0;
        int cap_h = (int)(82.0 * s + 0.5); if (cap_h > usable - 10) cap_h = usable - 10; if (cap_h > 48) cap_h = 48;
        int cap_w = (int)(236.0 * s + 0.5);
        int pad = (int)(22.0 * s + 0.5);
        int cx = g_touch_w - (pad + cap_w);
        int cy = inset + (usable - cap_h) / 2;
        int y = cy + cap_h / 2;
        if (idx == 0) tap(cx + cap_w / 4, y);
        else tap(cx + cap_w + cap_w / 4, y);
    }
}

static int find_virtual_event(char *out, size_t outsz) {
    char sysname[64] = {0};
    if (ioctl(g_ufd, UI_GET_SYSNAME(sizeof(sysname) - 1), sysname) < 0) return -1;
    char dirp[256];
    snprintf(dirp, sizeof(dirp), "/sys/devices/virtual/input/%s", sysname);
    for (int i = 0; i < 40; i++) {
        DIR *d = opendir(dirp);
        if (d) {
            struct dirent *de;
            while ((de = readdir(d))) {
                if (strncmp(de->d_name, "event", 5) == 0) {
                    snprintf(out, outsz, "/dev/input/%s", de->d_name);
                    closedir(d);
                    // wait for devtmpfs node
                    for (int k = 0; k < 50; k++) {
                        if (access(out, F_OK) == 0) return 0;
                        usleep(20000);
                    }
                    return 0;
                }
            }
            closedir(d);
        }
        usleep(25000);
    }
    return -1;
}

static int create_virtual(int real_fd, const char *linkpath) {
    g_ufd = open("/dev/uinput", O_WRONLY | O_NONBLOCK);
    if (g_ufd < 0) { perror("open /dev/uinput"); return -1; }
    unsigned long evbits[ (EV_MAX/ (8*sizeof(long))) + 2 ]; memset(evbits, 0, sizeof(evbits));
    unsigned long keybits[ (KEY_MAX/ (8*sizeof(long))) + 2 ]; memset(keybits, 0, sizeof(keybits));
    unsigned long absbits[ (ABS_MAX/ (8*sizeof(long))) + 2 ]; memset(absbits, 0, sizeof(absbits));
    unsigned long propbits[ (INPUT_PROP_MAX/ (8*sizeof(long))) + 2 ]; memset(propbits, 0, sizeof(propbits));
    ioctl(real_fd, EVIOCGBIT(0, sizeof(evbits)), evbits);
    ioctl(real_fd, EVIOCGBIT(EV_KEY, sizeof(keybits)), keybits);
    ioctl(real_fd, EVIOCGBIT(EV_ABS, sizeof(absbits)), absbits);
    ioctl(real_fd, EVIOCGPROP(sizeof(propbits)), propbits);

    if (ioctl(g_ufd, UI_SET_EVBIT, EV_SYN) < 0) { perror("UI_SET_EVBIT SYN"); }
    for (int ev = 0; ev <= EV_MAX; ev++) {
        if (evbits[ev/(8*sizeof(long))] & (1ul << (ev % (8*sizeof(long))))) {
            ioctl(g_ufd, UI_SET_EVBIT, ev);
        }
    }
    for (int k = 0; k <= KEY_MAX; k++) {
        if (keybits[k/(8*sizeof(long))] & (1ul << (k % (8*sizeof(long))))) {
            ioctl(g_ufd, UI_SET_KEYBIT, k);
        }
    }
    struct uinput_user_dev udev;
    memset(&udev, 0, sizeof(udev));
    strncpy(udev.name, "navd-virtual-touch", UINPUT_MAX_NAME_SIZE - 1);
    struct input_id iid; memset(&iid, 0, sizeof(iid));
    ioctl(real_fd, EVIOCGID, &iid);
    udev.id.bustype = iid.bustype ? iid.bustype : BUS_I2C;
    udev.id.vendor = iid.vendor; udev.id.product = iid.product; udev.id.version = iid.version;
    for (int a = 0; a <= ABS_MAX; a++) {
        if (absbits[a/(8*sizeof(long))] & (1ul << (a % (8*sizeof(long))))) {
            ioctl(g_ufd, UI_SET_ABSBIT, a);
            struct input_absinfo ai; memset(&ai, 0, sizeof(ai));
            if (ioctl(real_fd, EVIOCGABS(a), &ai) == 0) {
                udev.absmin[a] = ai.minimum; udev.absmax[a] = ai.maximum;
                udev.absfuzz[a] = ai.fuzz; udev.absflat[a] = ai.flat;
                if (a == ABS_MT_POSITION_X || a == ABS_X) { if (ai.maximum > g_touch_w) g_touch_w = ai.maximum + 1; }
                if (a == ABS_MT_POSITION_Y || a == ABS_Y) { if (ai.maximum > g_touch_h) g_touch_h = ai.maximum + 1; }
            }
        }
    }
    for (int p = 0; p <= INPUT_PROP_MAX; p++) {
        if (propbits[p/(8*sizeof(long))] & (1ul << (p % (8*sizeof(long))))) ioctl(g_ufd, UI_SET_PROPBIT, p);
    }
    if (write(g_ufd, &udev, sizeof(udev)) != (ssize_t)sizeof(udev)) { perror("write uinput_user_dev"); return -1; }
    if (ioctl(g_ufd, UI_DEV_CREATE) < 0) { perror("UI_DEV_CREATE"); return -1; }
    char evpath[128];
    if (find_virtual_event(evpath, sizeof(evpath)) != 0) { fprintf(stderr, "navd: virtual event node not found\n"); return -1; }
    unlink(linkpath);
    if (symlink(evpath, linkpath) < 0) { perror("symlink navtouch"); return -1; }
    fprintf(stderr, "navd: virtual touch %s -> %s (range %dx%d)\n", evpath, linkpath, g_touch_w, g_touch_h);
    return 0;
}

static volatile sig_atomic_t g_stop = 0;
static void on_sig(int s) { (void)s; g_stop = 1; }

int main(int argc, char **argv) {
    const char *realpath = argc > 1 ? argv[1] : "/dev/input/event3";
    const char *linkpath = argc > 2 ? argv[2] : "/dev/input/navtouch";
    signal(SIGTERM, on_sig); signal(SIGINT, on_sig); signal(SIGPIPE, SIG_IGN);
    int rfd = open(realpath, O_RDONLY | O_CLOEXEC);
    if (rfd < 0) { perror("open real touch"); return 1; }
    if (create_virtual(rfd, linkpath) != 0) return 2;
    FILE *pf = fopen("/run/navd.pid", "w");
    if (pf) { fprintf(pf, "%d\n", (int)getpid()); fclose(pf); }
    struct input_event evs[64];
    while (!g_stop) {
        struct pollfd pfd;
        pfd.fd = rfd; pfd.events = POLLIN; pfd.revents = 0;
        int pr = poll(&pfd, 1, 120);
        if (pr > 0 && (pfd.revents & POLLIN)) {
            ssize_t n = read(rfd, evs, sizeof(evs));
            if (n < 0) {
                if (errno != EINTR) { perror("read real touch"); break; }
            } else {
                int cnt = (int)(n / (ssize_t)sizeof(struct input_event));
                for (int i = 0; i < cnt; i++) {
                    struct input_event *e = &evs[i];
                    int nav_idx = -1;
                    if (e->type == EV_KEY) {
                        for (int k = 0; k < 3; k++) if (e->code == g_nav_codes[k]) nav_idx = k;
                    }
                    if (nav_idx >= 0) {
                        if (e->value == 1) on_nav_key(nav_idx);
                        continue; // swallow nav key events (their SYN_REPORT is harmless)
                    }
                    if (write(g_ufd, e, sizeof(*e)) < 0) { /* ignore */ }
                }
            }
        }
        check_cmd();
    }
    close(rfd);
    close(g_ufd);
    return 0;
}