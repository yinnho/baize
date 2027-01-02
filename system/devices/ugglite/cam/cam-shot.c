/* aginx-cam-shot for Xiaomi Redmi Note 5A (ugglite) mainline qcom-camss + s5k3l8
 * V4L2 media pipeline capture -> software debayer/AE/WB -> JPEG preview + capture.
 * Compatible with baize camera_host args:
 *   --stream --rear --rot 90 --forever --aec --jpeg --jpeg-every-ms 180 --preview 720
 *   --aspect 1080:1440 --jpeg-out PATH --capture-out PATH --af-state PATH --quiet ...
 */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <linux/media.h>
#include <linux/media-bus-format.h>
#include <linux/v4l2-subdev.h>
#include <linux/videodev2.h>
#include <math.h>
#include <poll.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <sys/types.h>
#include <time.h>
#include <unistd.h>
#include "jpegenc_tj.h"

static volatile sig_atomic_t g_stop = 0, g_cap = 0, g_focus = 0;
static int g_test_pattern = -1, g_man_gain = -1, g_man_exp = -1, g_man_dgain = -1, g_no_ae = 0, g_front = 0;
static void on_term(int s){ (void)s; g_stop = 1; }
static void on_usr2(int s){ (void)s; g_cap = 1; }
static void on_usr1(int s){ (void)s; g_focus = 1; }

static int xio(int fd, unsigned long req, void *arg){ int r; do { r = ioctl(fd, req, arg); } while (r < 0 && errno == EINTR); return r; }

static int open_by_devnum(unsigned major, unsigned minor, int flags){
    char path[128], buf[32];
    for (int i = 0; i < 64; i++) {
        for (int n = 0; n < 2; n++) {
            if (n == 0) snprintf(path, sizeof path, "/sys/class/video4linux/v4l-subdev%d/dev", i);
            else snprintf(path, sizeof path, "/sys/class/video4linux/video%d/dev", i);
            int f = open(path, O_RDONLY); if (f < 0) continue;
            int r = read(f, buf, sizeof(buf) - 1); close(f); if (r <= 0) continue; buf[r] = 0;
            unsigned ma = 0, mi = 0; if (sscanf(buf, "%u:%u", &ma, &mi) != 2) continue;
            if (ma != major || mi != minor) continue;
            if (n == 0) snprintf(path, sizeof path, "/dev/v4l-subdev%d", i);
            else snprintf(path, sizeof path, "/dev/video%d", i);
            int fd = open(path, flags);
            if (fd >= 0) return fd;
        }
    }
    return -1;
}
struct ent { struct media_entity_desc d; int fd; };
static int find_ent(struct ent *es, int n, const char *want){ for (int i = 0; i < n; i++) if (!strcmp(es[i].d.name, want)) return i; return -1; }
static int find_ent_sub(struct ent *es, int n, const char *sub){ for (int i = 0; i < n; i++) if (strstr(es[i].d.name, sub)) return i; return -1; }
static int setup_link(int mfd, uint32_t se, uint16_t sp, uint32_t ke, uint16_t kp, int en){
    struct media_link_desc ld; memset(&ld, 0, sizeof ld);
    ld.source.entity = se; ld.source.index = sp; ld.source.flags = MEDIA_PAD_FL_SOURCE;
    ld.sink.entity = ke; ld.sink.index = kp; ld.sink.flags = MEDIA_PAD_FL_SINK;
    ld.flags = en ? MEDIA_LNK_FL_ENABLED : 0;
    if (xio(mfd, MEDIA_IOC_SETUP_LINK, &ld) < 0) return -1;
    return 0;
}
static int set_fmt(int fd, unsigned pad, uint32_t code, uint32_t w, uint32_t h){
    struct v4l2_subdev_format f; memset(&f, 0, sizeof f);
    f.which = V4L2_SUBDEV_FORMAT_ACTIVE; f.pad = pad; f.format.width = w; f.format.height = h; f.format.code = code; f.format.field = V4L2_FIELD_NONE;
    if (xio(fd, VIDIOC_SUBDEV_S_FMT, &f) < 0) return -1;
    return (f.format.width == w && f.format.height == h) ? 0 : -1;
}
static int get_fmt(int fd, unsigned pad, struct v4l2_mbus_framefmt *out){
    struct v4l2_subdev_format f; memset(&f, 0, sizeof f); f.which = V4L2_SUBDEV_FORMAT_ACTIVE; f.pad = pad;
    if (xio(fd, VIDIOC_SUBDEV_G_FMT, &f) < 0) return -1;
    *out = f.format; return 0;
}
static uint32_t mbus_to_pix(uint32_t c){
    switch (c) {
    case MEDIA_BUS_FMT_SBGGR10_1X10: return V4L2_PIX_FMT_SBGGR10P;
    case MEDIA_BUS_FMT_SGBRG10_1X10: return V4L2_PIX_FMT_SGBRG10P;
    case MEDIA_BUS_FMT_SGRBG10_1X10: return V4L2_PIX_FMT_SGRBG10P;
    case MEDIA_BUS_FMT_SRGGB10_1X10: return V4L2_PIX_FMT_SRGGB10P;
    default: return V4L2_PIX_FMT_SGRBG10P;
    }
}
static int code_to_cfa(uint32_t c){
    switch (c) {
    case MEDIA_BUS_FMT_SRGGB10_1X10: return 0; /* RGGB */
    case MEDIA_BUS_FMT_SBGGR10_1X10: return 1; /* BGGR */
    case MEDIA_BUS_FMT_SGBRG10_1X10: return 2; /* GBRG */
    case MEDIA_BUS_FMT_SGRBG10_1X10: return 3; /* GRBG */
    default: return 3;
    }
}

struct cam {
    int mfd, vfd, sfd;
    int mplane; uint32_t btype, mbus, w, h; int stride;
    struct v4l2_mbus_framefmt mf;
    int gmin, gmax, emin, emax, dmin, dmax;
    int gain, exp, dgain;
    void *maps[4]; size_t lens[4]; unsigned nbuf;
    int verbose;
};

static int sctrl(int fd, unsigned id, int val){
    struct v4l2_control c; memset(&c, 0, sizeof c); c.id = id; c.value = val;
    int rr = xio(fd, VIDIOC_S_CTRL, &c); if (rr < 0) fprintf(stderr, "S_CTRL id=0x%x val=%d -> %d (%s)\n", id, val, rr, strerror(errno)); return rr;
}
static int qrange(int fd, unsigned id, const char *nm, int *mn, int *mx, int *df){
    struct v4l2_queryctrl q; memset(&q, 0, sizeof q); q.id = id;
    if (xio(fd, VIDIOC_QUERYCTRL, &q) < 0) { return -1; }
    *mn = q.minimum; *mx = q.maximum; *df = q.default_value; (void)nm; return 0;
}

static int cam_open(struct cam *c){
    memset(c, 0, sizeof *c); c->mfd = c->vfd = c->sfd = -1;
    c->mfd = open("/dev/media0", O_RDWR | O_CLOEXEC);
    if (c->mfd < 0) { perror("open /dev/media0"); return -1; }
    struct ent es[64]; int n = 0; uint32_t id = 0;
    for (; n < 64; ) {
        memset(&es[n], 0, sizeof es[n]); es[n].d.id = id | MEDIA_ENT_ID_FLAG_NEXT; es[n].fd = -1;
        if (xio(c->mfd, MEDIA_IOC_ENUM_ENTITIES, &es[n].d) < 0) break;
        id = es[n].d.id;
        if (es[n].d.dev.major) es[n].fd = open_by_devnum(es[n].d.dev.major, es[n].d.dev.minor, O_RDWR);
        n++;
    }
    int isen = find_ent_sub(es, n, "s5k3l8");
    int iphy = find_ent(es, n, "msm_csiphy0");
    int icsid = find_ent(es, n, "msm_csid0");
    int iisp = find_ent(es, n, "msm_ispif0");
    int irdi = find_ent(es, n, "msm_vfe0_rdi0");
    int ivid = find_ent(es, n, "msm_vfe0_video0");
    if (isen < 0 || iphy < 0 || icsid < 0 || iisp < 0 || irdi < 0 || ivid < 0) {
        fprintf(stderr, "aginx-cam-shot: camera entities missing sen=%d phy=%d csid=%d isp=%d rdi=%d vid=%d\n", isen, iphy, icsid, iisp, irdi, ivid);
        return -1;
    }
    if (es[isen].fd < 0 || es[iphy].fd < 0 || es[icsid].fd < 0 || es[iisp].fd < 0 || es[irdi].fd < 0 || es[ivid].fd < 0) {
        fprintf(stderr, "aginx-cam-shot: cannot open camera subdev/video fds\n"); return -1;
    }
    c->sfd = es[isen].fd; c->vfd = es[ivid].fd;
    setup_link(c->mfd, es[iphy].d.id, 1, es[icsid].d.id, 0, 1);
    setup_link(c->mfd, es[icsid].d.id, 1, es[iisp].d.id, 0, 1);
    setup_link(c->mfd, es[iisp].d.id, 1, es[irdi].d.id, 0, 1);
    /* close unused fds */
    for (int i = 0; i < n; i++) if (es[i].fd >= 0 && es[i].fd != c->sfd && es[i].fd != c->vfd) close(es[i].fd);

    struct v4l2_mbus_framefmt mf; memset(&mf, 0, sizeof mf);
    if (get_fmt(c->sfd, 0, &mf) < 0) { perror("G_FMT sensor"); return -1; }
    uint32_t code = mf.code ? mf.code : MEDIA_BUS_FMT_SGRBG10_1X10;
    if (set_fmt(c->sfd, 0, code, 1280, 720) < 0) {
        /* fallback to current/default resolution */
        set_fmt(c->sfd, 0, code, mf.width, mf.height);
    }
    if (get_fmt(c->sfd, 0, &mf) < 0) return -1;
    c->mf = mf; c->mbus = mf.code; c->w = mf.width; c->h = mf.height;
    if (c->verbose) fprintf(stderr, "sensor %ux%u code=0x%x\n", c->w, c->h, c->mbus);
    if (code_to_cfa(c->mbus) < 0) { }
    /* propagate format to whole pipeline */
    int fds[5] = { c->sfd, -1, -1, -1, -1 };
    (void)fds;
    /* need subdev fds for phy/csid/ispif/rdi before close: they were closed! reopen from entities? keep them. */
    /* Re-open subdev fds by re-enumerating is avoided: we should not have closed them. */
    return 0;
}

/* We need the other subdev fds, so use a second function keeping them. */
struct cam_all { int mfd, vfd, sfd, phyfd, csidfd, ispfd, rdfd; struct ent es[64]; int n; };
static int cam_setup(struct cam_all *a, struct cam *c){
    memset(a, 0, sizeof *a); a->mfd = a->vfd = a->sfd = a->phyfd = a->csidfd = a->ispfd = a->rdfd = -1;
    a->mfd = open("/dev/media0", O_RDWR | O_CLOEXEC);
    if (a->mfd < 0) return -1;
    uint32_t id = 0;
    for (; a->n < 64; ) {
        memset(&a->es[a->n], 0, sizeof a->es[a->n]); a->es[a->n].d.id = id | MEDIA_ENT_ID_FLAG_NEXT; a->es[a->n].fd = -1;
        if (xio(a->mfd, MEDIA_IOC_ENUM_ENTITIES, &a->es[a->n].d) < 0) break;
        id = a->es[a->n].d.id;
        if (a->es[a->n].d.dev.major) a->es[a->n].fd = open_by_devnum(a->es[a->n].d.dev.major, a->es[a->n].d.dev.minor, O_RDWR);
        a->n++;
    }
    int isen = find_ent_sub(a->es, a->n, g_front ? "s5k5e8" : "s5k3l8");
    int iisp = find_ent(a->es, a->n, "msm_ispif0");
    int irdi = find_ent(a->es, a->n, "msm_vfe0_rdi0");
    int ivid = find_ent(a->es, a->n, "msm_vfe0_video0");
    int phy0 = find_ent(a->es, a->n, "msm_csiphy0"), csid0 = find_ent(a->es, a->n, "msm_csid0");
    int phy1 = find_ent(a->es, a->n, "msm_csiphy1"), csid1 = find_ent(a->es, a->n, "msm_csid1");
    int iphy = g_front ? phy1 : phy0;
    int icsid = g_front ? csid1 : csid0;
    if (isen < 0 || iphy < 0 || icsid < 0 || iisp < 0 || irdi < 0 || ivid < 0) {
        fprintf(stderr, "aginx-cam-shot: pipeline missing front=%d sen=%d phy=%d csid=%d isp=%d rdi=%d vid=%d\n", g_front, isen, iphy, icsid, iisp, irdi, ivid);
        return -1;
    }
    a->sfd = a->es[isen].fd; a->phyfd = a->es[iphy].fd; a->csidfd = a->es[icsid].fd; a->ispfd = a->es[iisp].fd; a->rdfd = a->es[irdi].fd; a->vfd = a->es[ivid].fd;
    if (a->sfd < 0 || a->phyfd < 0 || a->csidfd < 0 || a->ispfd < 0 || a->rdfd < 0 || a->vfd < 0) return -1;
    int up = g_front ? phy0 : phy1;
    int uc = g_front ? csid0 : csid1;
    if (up >= 0 && uc >= 0) {
        setup_link(a->mfd, a->es[up].d.id, 1, a->es[uc].d.id, 0, 0);
        setup_link(a->mfd, a->es[uc].d.id, 1, a->es[iisp].d.id, 0, 0);
    }
    setup_link(a->mfd, a->es[iphy].d.id, 1, a->es[icsid].d.id, 0, 1);
    setup_link(a->mfd, a->es[icsid].d.id, 1, a->es[iisp].d.id, 0, 1);
    setup_link(a->mfd, a->es[iisp].d.id, 1, a->es[irdi].d.id, 0, 1);
    struct v4l2_mbus_framefmt mf; memset(&mf, 0, sizeof mf);
    if (get_fmt(a->sfd, 0, &mf) < 0) return -1;
    uint32_t code = mf.code ? mf.code : MEDIA_BUS_FMT_SGRBG10_1X10;
    if (set_fmt(a->sfd, 0, code, 1280, 720) < 0) { set_fmt(a->sfd, 0, code, mf.width, mf.height); }
    if (get_fmt(a->sfd, 0, &mf) < 0) return -1;
    c->sfd = a->sfd; c->vfd = a->vfd; c->mfd = a->mfd;
    c->mf = mf; c->mbus = mf.code; c->w = mf.width; c->h = mf.height;
    if (set_fmt(a->phyfd, 0, mf.code, mf.width, mf.height) < 0) return -1;
    if (set_fmt(a->phyfd, 1, mf.code, mf.width, mf.height) < 0) return -1;
    if (set_fmt(a->csidfd, 0, mf.code, mf.width, mf.height) < 0) return -1;
    if (set_fmt(a->csidfd, 1, mf.code, mf.width, mf.height) < 0) return -1;
    if (set_fmt(a->ispfd, 0, mf.code, mf.width, mf.height) < 0) return -1;
    if (set_fmt(a->ispfd, 1, mf.code, mf.width, mf.height) < 0) return -1;
    if (set_fmt(a->rdfd, 0, mf.code, mf.width, mf.height) < 0) return -1;
    if (set_fmt(a->rdfd, 1, mf.code, mf.width, mf.height) < 0) return -1;
    close(a->phyfd); close(a->csidfd); close(a->ispfd); close(a->rdfd);
    a->phyfd = a->csidfd = a->ispfd = a->rdfd = -1;

    struct v4l2_capability cap; memset(&cap, 0, sizeof cap);
    if (xio(c->vfd, VIDIOC_QUERYCAP, &cap) < 0) return -1;
    c->mplane = !!(cap.device_caps & V4L2_CAP_VIDEO_CAPTURE_MPLANE);
    c->btype = c->mplane ? V4L2_BUF_TYPE_VIDEO_CAPTURE_MPLANE : V4L2_BUF_TYPE_VIDEO_CAPTURE;
    uint32_t pixfmt = mbus_to_pix(mf.code);
    struct v4l2_format fmt; memset(&fmt, 0, sizeof fmt); fmt.type = c->btype;
    if (c->mplane) {
        fmt.fmt.pix_mp.width = mf.width; fmt.fmt.pix_mp.height = mf.height; fmt.fmt.pix_mp.pixelformat = pixfmt;
        fmt.fmt.pix_mp.field = V4L2_FIELD_NONE; fmt.fmt.pix_mp.num_planes = 1;
    } else {
        fmt.fmt.pix.width = mf.width; fmt.fmt.pix.height = mf.height; fmt.fmt.pix.pixelformat = pixfmt; fmt.fmt.pix.field = V4L2_FIELD_NONE;
    }
    if (xio(c->vfd, VIDIOC_S_FMT, &fmt) < 0) return -1;
    if (c->mplane) {
        c->w = fmt.fmt.pix_mp.width; c->h = fmt.fmt.pix_mp.height; c->stride = fmt.fmt.pix_mp.plane_fmt[0].bytesperline;
        if ((int)c->w <= 0 || (int)c->h <= 0 || c->stride <= 0) c->stride = (c->w / 4) * 5;
    } else {
        c->w = fmt.fmt.pix.width; c->h = fmt.fmt.pix.height; c->stride = fmt.fmt.pix.bytesperline;
        if ((int)c->w <= 0 || (int)c->h <= 0 || c->stride <= 0) c->stride = (c->w / 4) * 5;
    }
    struct v4l2_requestbuffers req; memset(&req, 0, sizeof req); req.count = 4; req.type = c->btype; req.memory = V4L2_MEMORY_MMAP;
    if (xio(c->vfd, VIDIOC_REQBUFS, &req) < 0) return -1;
    c->nbuf = req.count < 4 ? req.count : 4;
    for (unsigned i = 0; i < c->nbuf; i++) {
        struct v4l2_buffer b; struct v4l2_plane p[VIDEO_MAX_PLANES]; memset(&b, 0, sizeof b); memset(p, 0, sizeof p);
        b.type = c->btype; b.memory = V4L2_MEMORY_MMAP; b.index = i; if (c->mplane) { b.length = 1; b.m.planes = p; }
        if (xio(c->vfd, VIDIOC_QUERYBUF, &b) < 0) return -1;
        c->lens[i] = c->mplane ? p[0].length : b.length;
        off_t off = c->mplane ? p[0].m.mem_offset : b.m.offset;
        c->maps[i] = mmap(NULL, c->lens[i], PROT_READ | PROT_WRITE, MAP_SHARED, c->vfd, off);
        if (c->maps[i] == MAP_FAILED) return -1;
        if (xio(c->vfd, VIDIOC_QBUF, &b) < 0) return -1;
    }
    int df;
    if (qrange(a->sfd, V4L2_CID_ANALOGUE_GAIN, "gain", &c->gmin, &c->gmax, &df) < 0) { c->gmin = 32; c->gmax = 512; }
    if (qrange(a->sfd, V4L2_CID_EXPOSURE, "exp", &c->emin, &c->emax, &df) < 0) { c->emin = 7; c->emax = 804; }
    int has_dgain = (qrange(a->sfd, V4L2_CID_DIGITAL_GAIN, "dgain", &c->dmin, &c->dmax, &df) >= 0);
    if (!has_dgain) { c->dmin = 256; c->dmax = 256; }
    c->gain = c->gmin; c->dgain = c->dmin; c->exp = c->emax / 5 > c->emin ? c->emax / 5 : c->emin;
    if (g_man_gain >= 0) c->gain = g_man_gain; if (g_man_dgain >= 0) c->dgain = g_man_dgain; if (g_man_exp >= 0) c->exp = g_man_exp;
    sctrl(c->sfd, V4L2_CID_TEST_PATTERN, g_test_pattern >= 0 ? g_test_pattern : 0);
    sctrl(c->sfd, V4L2_CID_ANALOGUE_GAIN, c->gain);
    sctrl(c->sfd, V4L2_CID_EXPOSURE, c->exp);
    if (c->dmax > c->dmin) sctrl(c->sfd, V4L2_CID_DIGITAL_GAIN, c->dgain);
    if (xio(c->vfd, VIDIOC_STREAMON, &c->btype) < 0) return -1;
    /* Some sensor drivers only commit controls once streaming is active */
    if (g_test_pattern >= 0) sctrl(c->sfd, V4L2_CID_TEST_PATTERN, g_test_pattern);
    sctrl(c->sfd, V4L2_CID_ANALOGUE_GAIN, c->gain);
    sctrl(c->sfd, V4L2_CID_EXPOSURE, c->exp);
    return 0;
}

static void atomic_write(const char *path, const void *data, size_t n){
    char dir[512]; snprintf(dir, sizeof dir, "%s", path);
    char *slash = strrchr(dir, '/'); if (slash) { *slash = 0; if (dir[0]) mkdir(dir, 0755); }
    char tmp[560]; snprintf(tmp, sizeof tmp, "%s.tmp.%d", path, (int)getpid());
    int fd = open(tmp, O_WRONLY | O_CREAT | O_TRUNC, 0644); if (fd < 0) return;
    ssize_t w = write(fd, data, n); close(fd);
    if (w == (ssize_t)n) rename(tmp, path); else unlink(tmp);
}

static inline uint8_t at8(const uint8_t *g, int w, int h, int x, int y){
    if (x < 0) x = 0; if (y < 0) y = 0; if (x >= w) x = w - 1; if (y >= h) y = h - 1; return g[(size_t)y * w + x];
}
static void debayer_crop(const uint8_t *g, int w, int h, int x0, int y0, int cw, int ch, int cfa, uint8_t *rgb){
    for (int yy = 0; yy < ch; yy++) {
        int y = y0 + yy;
        for (int xx = 0; xx < cw; xx++) {
            int x = x0 + xx;
            int even = !(y & 1), xeven = !(x & 1);
            int site;
            switch (cfa) {
            case 1: site = even ? (xeven ? 2 : 1) : (xeven ? 1 : 0); break;
            case 2: site = even ? (xeven ? 1 : 2) : (xeven ? 0 : 1); break;
            case 3: site = even ? (xeven ? 1 : 0) : (xeven ? 2 : 1); break;
            default: site = even ? (xeven ? 0 : 1) : (xeven ? 1 : 2); break;
            }
            int l = at8(g, w, h, x - 1, y), r = at8(g, w, h, x + 1, y), u = at8(g, w, h, x, y - 1), d = at8(g, w, h, x, y + 1);
            int ul = at8(g, w, h, x - 1, y - 1), ur = at8(g, w, h, x + 1, y - 1), dl = at8(g, w, h, x - 1, y + 1), dr = at8(g, w, h, x + 1, y + 1);
            int R, G, B;
            if (site == 0) { R = g[(size_t)y * w + x]; G = (l + r + u + d) / 4; B = (ul + ur + dl + dr) / 4; }
            else if (site == 2) { B = g[(size_t)y * w + x]; G = (l + r + u + d) / 4; R = (ul + ur + dl + dr) / 4; }
            else {
                G = g[(size_t)y * w + x];
                int rrow = (cfa == 1 || cfa == 2) ? !even : even;
                if (rrow) { R = (l + r) / 2; B = (u + d) / 2; } else { B = (l + r) / 2; R = (u + d) / 2; }
            }
            uint8_t *p = rgb + ((size_t)yy * cw + xx) * 3; p[0] = (uint8_t)R; p[1] = (uint8_t)G; p[2] = (uint8_t)B;
        }
    }
}
/* Cheap 2x2 Bayer binning to half resolution: one R, one B, average two G per cell */
static void bin_debayer_crop(const uint8_t *g, int w, int h, int x0, int y0, int cw, int ch, int cfa, uint8_t *rgb, int *ow, int *oh){
    (void)h;
    int hw = cw / 2, hh = ch / 2;
    if (hw < 2) hw = 2; if (hh < 2) hh = 2;
    if (hw > cw / 2) hw = cw / 2; if (hh > ch / 2) hh = ch / 2;
    *ow = hw; *oh = hh;
    for (int oy = 0; oy < hh; oy++) {
        int sy = y0 + oy * 2;
        for (int ox = 0; ox < hw; ox++) {
            int sx = x0 + ox * 2;
            int sr = 0, sg = 0, sb = 0, ng = 0;
            for (int dy = 0; dy < 2; dy++) {
                int yy = sy + dy; if (yy >= y0 + ch) yy = y0 + ch - 1;
                int even = !(yy & 1);
                for (int dx = 0; dx < 2; dx++) {
                    int xx = sx + dx; if (xx >= x0 + cw) xx = x0 + cw - 1;
                    int xeven = !(xx & 1);
                    int site;
                    switch (cfa) {
                    case 1: site = even ? (xeven ? 2 : 1) : (xeven ? 1 : 0); break;
                    case 2: site = even ? (xeven ? 1 : 2) : (xeven ? 0 : 1); break;
                    case 3: site = even ? (xeven ? 1 : 0) : (xeven ? 2 : 1); break;
                    default: site = even ? (xeven ? 0 : 1) : (xeven ? 1 : 2); break;
                    }
                    int v = g[(size_t)yy * w + xx];
                    if (site == 0) sr += v;
                    else if (site == 2) sb += v;
                    else { sg += v; ng++; }
                }
            }
            uint8_t *p = rgb + ((size_t)oy * hw + ox) * 3;
            p[0] = (uint8_t)sr;
            p[1] = (uint8_t)(sg / (ng ? ng : 1));
            p[2] = (uint8_t)sb;
        }
    }
}

/* 2x2 box downsample RGB for fast front preview */
static void downsample_rgb2x2(const uint8_t *src, int sw, int sh, uint8_t *dst, int *dw, int *dh){
    int w2 = sw / 2, h2 = sh / 2; *dw = w2; *dh = h2;
    for (int y = 0; y < h2; y++) {
        for (int x = 0; x < w2; x++) {
            const uint8_t *a = src + ((size_t)(y * 2) * sw + x * 2) * 3;
            const uint8_t *b = a + (size_t)sw * 3;
            uint8_t *d = dst + ((size_t)y * w2 + x) * 3;
            for (int c = 0; c < 3; c++)
                d[c] = (uint8_t)(((int)a[c] + a[c + 3] + b[c] + b[c + 3] + 2) / 4);
        }
    }
}

static void wb_gamma(uint8_t *rgb, int w, int h){
    size_t n = (size_t)w * (size_t)h; if (!n) return;
    unsigned long long sr = 0, sg = 0, sb = 0, cnt = 0;
    for (size_t i = 0; i < n * 3; i += 3) {
        int r = rgb[i], g = rgb[i + 1], b = rgb[i + 2];
        if (g < 8) continue;
        if (r > 246 || g > 246 || b > 246) continue;
        sr += (unsigned)r; sg += (unsigned)g; sb += (unsigned)b; cnt++;
    }
    double kr = 1.0, kb = 1.0;
    if (cnt > 100) {
        double mr = (double)sr / (double)cnt;
        double mg = (double)sg / (double)cnt;
        double mb = (double)sb / (double)cnt;
        if (mr > 0.5) kr = mg / mr;
        if (mb > 0.5) kb = mg / mb;
        if (kr < 0.25) kr = 0.25; if (kr > 6.0) kr = 6.0;
        if (kb < 0.25) kb = 0.25; if (kb > 6.0) kb = 6.0;
        if (kr > 2.5) kr = 2.5 + (kr - 2.5) * 0.6;
        if (kb > 4.0) kb = 4.0 + (kb - 4.0) * 0.6;
    }
    uint8_t lut[256];
    for (int v = 0; v < 256; v++) {
        double y = 255.0 * pow((double)v / 255.0, 1.0 / 2.2);
        int iv = (int)(y + 0.5);
        lut[v] = (uint8_t)(iv < 0 ? 0 : iv > 255 ? 255 : iv);
    }
    for (size_t i = 0; i < n * 3; i += 3) {
        int r = (int)(rgb[i] * kr + 0.5);
        int b = (int)(rgb[i + 2] * kb + 0.5);
        int g = rgb[i + 1];
        if (r > 255) r = 255; if (b > 255) b = 255;
        r = lut[r]; g = lut[g]; b = lut[b];
        r = (r - 128) * 27 / 25 + 128;
        g = (g - 128) * 27 / 25 + 128;
        b = (b - 128) * 27 / 25 + 128;
        rgb[i] = (uint8_t)(r < 0 ? 0 : r > 255 ? 255 : r);
        rgb[i + 1] = (uint8_t)(g < 0 ? 0 : g > 255 ? 255 : g);
        rgb[i + 2] = (uint8_t)(b < 0 ? 0 : b > 255 ? 255 : b);
    }
}

/* YCbCr denoise: edge-preserving 3x3 luma + efficient 5x5 chroma box */
static void denoise_rgb(uint8_t *rgb, int w, int h){
    size_t n = (size_t)w * (size_t)h;
    if (n < 16) return;
    uint8_t *Y = malloc(n), *Cb = malloc(n), *Cr = malloc(n);
    uint8_t *Y2 = malloc(n), *Cb2 = malloc(n), *Cr2 = malloc(n);
    if (!Y || !Cb || !Cr || !Y2 || !Cb2 || !Cr2) {
        free(Y); free(Cb); free(Cr); free(Y2); free(Cb2); free(Cr2); return;
    }
    for (size_t i = 0; i < n; i++) {
        int r = rgb[i * 3], g = rgb[i * 3 + 1], b = rgb[i * 3 + 2];
        int y = (77 * r + 150 * g + 29 * b) >> 8;
        int cb = 128 + ((-43 * r - 85 * g + 128 * b) >> 8);
        int cr = 128 + ((128 * r - 107 * g - 21 * b) >> 8);
        if (cb < 0) cb = 0; if (cb > 255) cb = 255;
        if (cr < 0) cr = 0; if (cr > 255) cr = 255;
        Y[i] = (uint8_t)y; Cb[i] = (uint8_t)cb; Cr[i] = (uint8_t)cr;
    }
    for (int y = 0; y < h; y++) {
        for (int x = 0; x < w; x++) {
            int idx = y * w + x;
            int yc = Y[idx], sum = yc * 2, cnt = 2;
            for (int dy = -1; dy <= 1; dy++) {
                int yy = y + dy; if (yy < 0 || yy >= h) continue;
                for (int dx = -1; dx <= 1; dx++) {
                    int xx = x + dx; if (xx < 0 || xx >= w) continue;
                    if (!dx && !dy) continue;
                    int v = Y[yy * w + xx];
                    int d = v - yc; if (d < 0) d = -d;
                    if (d <= 22) { sum += v; cnt++; }
                }
            }
            Y2[idx] = (uint8_t)(sum / cnt);
        }
    }
    size_t iw = (size_t)w + 1, ih = (size_t)h + 1, isz = iw * ih;
    int *I1 = calloc(isz, sizeof(int)), *I2 = calloc(isz, sizeof(int));
    if (I1 && I2) {
        for (int y = 0; y < h; y++) {
            int r1 = 0, r2 = 0;
            for (int x = 0; x < w; x++) {
                int i = y * w + x;
                r1 += Cb[i]; r2 += Cr[i];
                I1[(size_t)(y + 1) * iw + (x + 1)] = I1[(size_t)y * iw + (x + 1)] + r1;
                I2[(size_t)(y + 1) * iw + (x + 1)] = I2[(size_t)y * iw + (x + 1)] + r2;
            }
        }
        for (int y = 0; y < h; y++) {
            int y0 = y - 2; if (y0 < 0) y0 = 0;
            int y1 = y + 2; if (y1 >= h) y1 = h - 1;
            for (int x = 0; x < w; x++) {
                int x0 = x - 2; if (x0 < 0) x0 = 0;
                int x1 = x + 2; if (x1 >= w) x1 = w - 1;
                size_t A = (size_t)(y1 + 1) * iw + (x1 + 1);
                size_t B = (size_t)y0 * iw + (x1 + 1);
                size_t C = (size_t)(y1 + 1) * iw + x0;
                size_t D = (size_t)y0 * iw + x0;
                int cnt = (y1 - y0 + 1) * (x1 - x0 + 1);
                Cb2[y * w + x] = (uint8_t)((I1[A] - I1[B] - I1[C] + I1[D]) / cnt);
                Cr2[y * w + x] = (uint8_t)((I2[A] - I2[B] - I2[C] + I2[D]) / cnt);
            }
        }
        free(I1); free(I2);
    } else {
        free(I1); free(I2);
        memcpy(Cb2, Cb, n); memcpy(Cr2, Cr, n);
    }
    for (size_t i = 0; i < n; i++) {
        int y = Y2[i];
        int cb = (int)Cb2[i] - 128, cr = (int)Cr2[i] - 128;
        int r = y + ((359 * cr) >> 8);
        int g = y - ((88 * cb + 183 * cr) >> 8);
        int b = y + ((454 * cb) >> 8);
        rgb[i * 3] = (uint8_t)(r < 0 ? 0 : r > 255 ? 255 : r);
        rgb[i * 3 + 1] = (uint8_t)(g < 0 ? 0 : g > 255 ? 255 : g);
        rgb[i * 3 + 2] = (uint8_t)(b < 0 ? 0 : b > 255 ? 255 : b);
    }
    free(Y); free(Cb); free(Cr); free(Y2); free(Cb2); free(Cr2);
}

static void rotate_rgb(const uint8_t *in, int w, int h, int deg, int mirror, uint8_t *out, int *ow, int *oh){
    int rot = deg & 3; if (rot == 0) { *ow = w; *oh = h; for (int y = 0; y < h; y++) for (int x = 0; x < w; x++) { const uint8_t *s = in + ((size_t)y * w + x) * 3; uint8_t *d = out + ((size_t)y * w + x) * 3; d[0] = s[0]; d[1] = s[1]; d[2] = s[2]; } }
    else if (deg == 180) { *ow = w; *oh = h; for (int y = 0; y < h; y++) for (int x = 0; x < w; x++) { const uint8_t *s = in + ((size_t)y * w + x) * 3; uint8_t *d = out + ((size_t)(h - 1 - y) * w + (w - 1 - x)) * 3; d[0] = s[0]; d[1] = s[1]; d[2] = s[2]; } }
    else { *ow = h; *oh = w; for (int y = 0; y < h; y++) for (int x = 0; x < w; x++) { const uint8_t *s = in + ((size_t)y * w + x) * 3; int nx, ny; if (deg == 90) { nx = h - 1 - y; ny = x; } else { nx = y; ny = w - 1 - x; } uint8_t *d = out + ((size_t)ny * (*ow) + nx) * 3; d[0] = s[0]; d[1] = s[1]; d[2] = s[2]; } }
    if (mirror) { int W = *ow, H = *oh; for (int y = 0; y < H; y++) for (int x = 0; x < W / 2; x++) { uint8_t *a = out + ((size_t)y * W + x) * 3, *b = out + ((size_t)y * W + (W - 1 - x)) * 3; for (int k = 0; k < 3; k++) { uint8_t t = a[k]; a[k] = b[k]; b[k] = t; } } }
}
static uint8_t *resize_rgb(const uint8_t *in, int iw, int ih, int ow, int oh){
    uint8_t *out = malloc((size_t)ow * oh * 3); if (!out) return NULL;
    for (int y = 0; y < oh; y++) {
        double fy = ((double)y + 0.5) * ih / oh - 0.5; int y0 = (int)floor(fy); double wy = fy - y0; if (y0 < 0) { y0 = 0; wy = 0; } if (y0 >= ih - 1) { y0 = ih - 2; wy = 0; } if (y0 < 0) y0 = 0;
        for (int x = 0; x < ow; x++) {
            double fx = ((double)x + 0.5) * iw / ow - 0.5; int x0 = (int)floor(fx); double wx = fx - x0; if (x0 < 0) { x0 = 0; wx = 0; } if (x0 >= iw - 1) { x0 = iw - 2; wx = 0; } if (x0 < 0) x0 = 0;
            const uint8_t *p00 = in + ((size_t)y0 * iw + x0) * 3; const uint8_t *p10 = in + ((size_t)y0 * iw + x0 + 1) * 3;
            const uint8_t *p01 = in + ((size_t)(y0 + 1) * iw + x0) * 3; const uint8_t *p11 = in + ((size_t)(y0 + 1) * iw + x0 + 1) * 3;
            uint8_t *d = out + ((size_t)y * ow + x) * 3;
            for (int k = 0; k < 3; k++) {
                double a = p00[k] * (1 - wx) + p10[k] * wx; double b = p01[k] * (1 - wx) + p11[k] * wx;
                int v = (int)(a * (1 - wy) + b * wy + 0.5); d[k] = (uint8_t)(v < 0 ? 0 : v > 255 ? 255 : v);
            }
        }
    }
    return out;
}

static int g_raw_min = 255, g_raw_max = 0;
static int frame_mean(const uint8_t *raw, int w, int h, int stride){
    unsigned long long sum = 0; unsigned cnt = 0;
    g_raw_min = 255; g_raw_max = 0;
    for (int y = 0; y < h; y += 4) for (int x = 0; x < w; x += 4) { int v = raw[(size_t)y * stride + (x >> 2) * 5 + (x & 3)]; sum += v; cnt++; if (v < g_raw_min) g_raw_min = v; if (v > g_raw_max) g_raw_max = v; }
    return cnt ? (int)(sum / cnt) : 0;
}
static void apply_ae(struct cam *c, int mean){
    int black = g_front ? 16 : 4;
    int target_sig = 94 - black;
    int sig = mean - black;
    if (sig < 2) sig = 2;
    int changed = 0;
    if (mean < 82) {
        double need = (double)target_sig / (double)sig;
        if (need < 1.08) need = 1.08;
        if (need > 64.0) need = 64.0;
        /* raise exposure first, then gain, then digital gain, all in one frame */
        if (c->exp < c->emax) {
            double f = (double)c->emax / c->exp;
            if (f > need) f = need;
            int v = (int)(c->exp * f + 0.5); if (v <= c->exp) v = c->exp + 1; if (v > c->emax) v = c->emax;
            need *= (double)c->exp / v;
            c->exp = v; sctrl(c->sfd, V4L2_CID_EXPOSURE, c->exp); changed = 1;
        }
        if (need > 1.03 && c->gain < c->gmax) {
            double f = (double)c->gmax / c->gain;
            if (f > need) f = need;
            int v = (int)(c->gain * f + 0.5); if (v <= c->gain) v = c->gain + 1; if (v > c->gmax) v = c->gmax;
            need *= (double)c->gain / v;
            c->gain = v; sctrl(c->sfd, V4L2_CID_ANALOGUE_GAIN, c->gain); changed = 1;
        }
        if (need > 1.03 && c->dgain < c->dmax) {
            double f = (double)c->dmax / c->dgain;
            if (f > need) f = need;
            int v = (int)(c->dgain * f + 0.5); if (v <= c->dgain) v = c->dgain + 1; if (v > c->dmax) v = c->dmax;
            c->dgain = v; sctrl(c->sfd, V4L2_CID_DIGITAL_GAIN, c->dgain); changed = 1;
        }
    } else if (mean > 106) {
        double need = (double)sig / (double)target_sig;
        if (need < 1.08) need = 1.08;
        if (need > 64.0) need = 64.0;
        /* lower digital gain first, then analog gain, then exposure */
        if (c->dgain > c->dmin) {
            double f = (double)c->dgain / c->dmin;
            if (f > need) f = need;
            int v = (int)(c->dgain / f + 0.5); if (v >= c->dgain) v = c->dgain - 1; if (v < c->dmin) v = c->dmin;
            need /= (double)c->dgain / v;
            c->dgain = v; sctrl(c->sfd, V4L2_CID_DIGITAL_GAIN, c->dgain); changed = 1;
        }
        if (need > 1.03 && c->gain > c->gmin) {
            double f = (double)c->gain / c->gmin;
            if (f > need) f = need;
            int v = (int)(c->gain / f + 0.5); if (v >= c->gain) v = c->gain - 1; if (v < c->gmin) v = c->gmin;
            need /= (double)c->gain / v;
            c->gain = v; sctrl(c->sfd, V4L2_CID_ANALOGUE_GAIN, c->gain); changed = 1;
        }
        if (need > 1.03 && c->exp > c->emin) {
            double f = (double)c->exp / c->emin;
            if (f > need) f = need;
            int v = (int)(c->exp / f + 0.5); if (v >= c->exp) v = c->exp - 1; if (v < c->emin) v = c->emin;
            c->exp = v; sctrl(c->sfd, V4L2_CID_EXPOSURE, c->exp); changed = 1;
        }
    }
    if (changed && c->verbose) { int gv=-1,ev=-1,dv=-1; struct v4l2_control q; memset(&q,0,sizeof q); q.id=V4L2_CID_ANALOGUE_GAIN; if(xio(c->sfd,VIDIOC_G_CTRL,&q)==0) gv=q.value; memset(&q,0,sizeof q); q.id=V4L2_CID_EXPOSURE; if(xio(c->sfd,VIDIOC_G_CTRL,&q)==0) ev=q.value; memset(&q,0,sizeof q); q.id=V4L2_CID_DIGITAL_GAIN; if(xio(c->sfd,VIDIOC_G_CTRL,&q)==0) dv=q.value; fprintf(stderr, "ae mean=%d -> exp=%d gain=%d dgain=%d (readback %d/%d/%d)\n", mean, c->exp, c->gain, c->dgain, ev, gv, dv); }
}

static long long mono_ms(void){ struct timespec ts; clock_gettime(CLOCK_MONOTONIC, &ts); return (long long)ts.tv_sec * 1000LL + ts.tv_nsec / 1000000LL; }
static void usage(void){ fprintf(stderr, "aginx-cam-shot --stream --rear --jpeg-out PATH --capture-out PATH ...\n"); }
int main(int argc, char **argv){
    struct cam c; memset(&c, 0, sizeof c);
    const char *jpg_out = "/run/aginx-camera/preview.jpg";
    const char *cap_out = "/run/aginx-camera/capture.jpg";
    const char *af_state = NULL, *af_roi = NULL;
    int rot = 90, preview_w = 720, aspect_w = 1080, aspect_h = 1440, mirror = 0, jpeg_ms = 180;
    int stream = 0, forever = 0, cap_once = 0;
    for (int i = 1; i < argc; i++) {
        const char *a = argv[i];
        if (!strcmp(a, "--stream")) stream = 1;
        else if (!strcmp(a, "--forever")) forever = 1;
        else if (!strcmp(a, "--mirror")) mirror = 1;
        else if (!strcmp(a, "--front")) { g_front = 1; }
        else if (!strcmp(a, "--aec") || !strcmp(a, "--jpeg") || !strcmp(a, "--slowrear") || !strcmp(a, "--af-scan") || !strcmp(a, "--rear") || !strcmp(a, "--uw") || !strcmp(a, "--rawvendor") || !strcmp(a, "--png")) { }
        else if (!strcmp(a, "--quiet")) { }
        else if (!strcmp(a, "--verbose")) c.verbose = 1;
        else if (!strcmp(a, "--rot") && i + 1 < argc) rot = atoi(argv[++i]);
        else if (!strcmp(a, "--preview") && i + 1 < argc) preview_w = atoi(argv[++i]);
        else if (!strcmp(a, "--jpeg-every-ms") && i + 1 < argc) jpeg_ms = atoi(argv[++i]);
        else if (!strcmp(a, "--jpeg-out") && i + 1 < argc) jpg_out = argv[++i];
        else if (!strcmp(a, "--capture-out") && i + 1 < argc) cap_out = argv[++i];
        else if (!strcmp(a, "--af-state") && i + 1 < argc) af_state = argv[++i];
        else if (!strcmp(a, "--af-roi") && i + 1 < argc) af_roi = argv[++i];
        else if (!strcmp(a, "--aspect") && i + 1 < argc) { sscanf(argv[++i], "%d:%d", &aspect_w, &aspect_h); }
        else if (!strcmp(a, "--out") && i + 1 < argc) cap_out = argv[++i];
        else if (!strcmp(a, "--test-pattern") && i + 1 < argc) g_test_pattern = atoi(argv[++i]);
        else if (!strcmp(a, "--gain") && i + 1 < argc) g_man_gain = atoi(argv[++i]);
        else if (!strcmp(a, "--exp") && i + 1 < argc) g_man_exp = atoi(argv[++i]);
        else if (!strcmp(a, "--dgain") && i + 1 < argc) g_man_dgain = atoi(argv[++i]);
        else if (!strcmp(a, "--no-ae")) g_no_ae = 1;
    }
    (void)cap_once;
    if (aspect_w <= 0) aspect_w = 1080; if (aspect_h <= 0) aspect_h = 1440;
    if (jpeg_ms < 50) jpeg_ms = 50;
    struct sigaction sa; memset(&sa, 0, sizeof sa); sa.sa_handler = on_term; sigaction(SIGTERM, &sa, NULL); sigaction(SIGINT, &sa, NULL);
    memset(&sa, 0, sizeof sa); sa.sa_handler = on_usr2; sa.sa_flags = 0; sigaction(SIGUSR2, &sa, NULL);
    memset(&sa, 0, sizeof sa); sa.sa_handler = on_usr1; sa.sa_flags = 0; sigaction(SIGUSR1, &sa, NULL);
    if (af_state) atomic_write(af_state, "focused", 7);
    if (af_roi) atomic_write(af_roi, "", 0);

    struct cam_all ca;
    if (cam_setup(&ca, &c) < 0) { fprintf(stderr, "aginx-cam-shot: camera pipeline setup failed: %s\n", strerror(errno)); return 1; }
    if (c.verbose) fprintf(stderr, "camera ready %ux%u code=0x%x stride=%d\n", c.w, c.h, c.mbus, c.stride);
    size_t gsz = (size_t)c.w * c.h;
    uint8_t *gray = malloc(gsz); if (!gray) return 1;
    int cfa = code_to_cfa(c.mbus);
    /* crop 3:4 center landscape */
    int ch = c.h, cw = c.h * 4 / 3; if (cw > (int)c.w) { cw = c.w; ch = c.w * 3 / 4; }
    cw &= ~1; ch &= ~1; if (cw < 2) cw = 2; if (ch < 2) ch = 2;
    int x0 = ((int)c.w - cw) / 2, y0 = ((int)c.h - ch) / 2;
    uint8_t *rgb = malloc((size_t)cw * ch * 3); if (!rgb) return 1;
    int rw = (rot == 90 || rot == 270) ? ch : cw, rh = (rot == 90 || rot == 270) ? cw : ch;
    uint8_t *rotbuf = malloc((size_t)rw * rh * 3); if (!rotbuf) return 1;
    uint8_t *dsbuf = NULL;
    if (g_front && cw >= 8 && ch >= 8) dsbuf = malloc((size_t)(cw / 2) * (ch / 2) * 3);
    int pw = preview_w > 0 ? preview_w : rw, ph = preview_w > 0 ? (preview_w * rh / rw) : rh;
    if (pw < 2) pw = 2; if (ph < 2) ph = 2;
    uint8_t *pvbuf = (pw == rw && ph == rh) ? rotbuf : NULL;
    size_t pvsz = (size_t)pw * ph * 3 + 131072; uint8_t *pvjpg = malloc(pvsz); if (!pvjpg) return 1;
    size_t casz = (size_t)aspect_w * aspect_h * 3 + 131072; uint8_t *cajpg = malloc(casz); if (!cajpg) return 1;
    struct pollfd pf = { c.vfd, POLLIN, 0 };
    long long last_pv_ms = 0;
    while (!g_stop) {
        int pr = poll(&pf, 1, 2000);
        if (pr < 0) { if (errno == EINTR) continue; break; }
        if (pr == 0) { if (!forever && !stream) break; continue; }
        struct v4l2_buffer b; struct v4l2_plane planes[VIDEO_MAX_PLANES]; memset(&b, 0, sizeof b); memset(planes, 0, sizeof planes);
        b.type = c.btype; b.memory = V4L2_MEMORY_MMAP; if (c.mplane) { b.length = 1; b.m.planes = planes; }
        if (xio(c.vfd, VIDIOC_DQBUF, &b) < 0) { if (errno == EINTR) continue; break; }
        unsigned idx = b.index; size_t used = c.mplane ? planes[0].bytesused : b.bytesused;
        const uint8_t *raw = c.maps[idx];
        if (used >= (size_t)c.stride * c.h) {
            /* build gray high8 + black level (front S5K5E8 black ~64/10bit -> 16 high8) */
            int black = g_front ? 16 : 4;
            int bscale = (255 - black) > 0 ? (255 - black) : 1;
            for (int y = 0; y < (int)c.h; y++) {
                const uint8_t *r = raw + (size_t)y * c.stride;
                uint8_t *g = gray + (size_t)y * c.w;
                for (int x = 0; x < (int)c.w; x += 4) {
                    const uint8_t *p = r + (size_t)(x >> 2) * 5; int n = (int)c.w - x < 4 ? (int)c.w - x : 4;
                    for (int k = 0; k < n; k++) { int v = p[k]; g[x + k] = (uint8_t)(v <= black ? 0 : (v - black) * 255 / bscale); }
                }
            }
            int mean = frame_mean(raw, c.w, c.h, c.stride);
            if (c.verbose) fprintf(stderr, "frame mean=%d min=%d max=%d exp=%d gain=%d dgain=%d\n", mean, g_raw_min, g_raw_max, c.exp, c.gain, c.dgain);
            if (!g_no_ae) apply_ae(&c, mean);
            if (g_focus) { g_focus = 0; if (af_state) atomic_write(af_state, "focused", 7); }
            int do_cap = g_cap; if (do_cap) g_cap = 0;
            long long now_ms = mono_ms();
            int do_pv = ((stream || forever) && !do_cap && (last_pv_ms == 0 || now_ms - last_pv_ms >= jpeg_ms));
            if (do_pv || do_cap) {
                int pcw = cw, pch = ch;
                uint8_t *psrc = rgb;
                if (g_front && cw >= 8 && ch >= 8) {
                    bin_debayer_crop(gray, c.w, c.h, x0, y0, cw, ch, cfa, rgb, &pcw, &pch);
                    if (!do_cap && dsbuf && pcw >= 4 && pch >= 4) {
                        int dw = 0, dh = 0;
                        downsample_rgb2x2(rgb, pcw, pch, dsbuf, &dw, &dh);
                        psrc = dsbuf; pcw = dw; pch = dh;
                    }
                } else {
                    debayer_crop(gray, c.w, c.h, x0, y0, cw, ch, cfa, rgb);
                }
                wb_gamma(psrc, pcw, pch);
                denoise_rgb(psrc, pcw, pch);
                rotate_rgb(psrc, pcw, pch, rot, mirror, rotbuf, &rw, &rh);
                if (do_pv) {
                    last_pv_ms = now_ms;
                    const uint8_t *pvsrc = rotbuf; int sw = rw, sh = rh; uint8_t *tmp = NULL;
                    if (!(pw == rw && ph == rh)) { tmp = resize_rgb(rotbuf, rw, rh, pw, ph); if (tmp) { pvsrc = tmp; sw = pw; sh = ph; } }
                    if (pvsrc) {
                        ssize_t n = jpeg_encode_rgb24(pvsrc, sw, sh, sw * 3, 82, pvjpg, pvsz);
                        if (n > 0) atomic_write(jpg_out, pvjpg, (size_t)n);
                    }
                    free(tmp);
                }
                if (do_cap) {
                    uint8_t *big = resize_rgb(rotbuf, rw, rh, aspect_w, aspect_h);
                    if (big) {
                        ssize_t n = jpeg_encode_rgb24(big, aspect_w, aspect_h, aspect_w * 3, 92, cajpg, casz);
                        if (n > 0) atomic_write(cap_out, cajpg, (size_t)n);
                        free(big);
                    }
                }
            }
        }
        if (xio(c.vfd, VIDIOC_QBUF, &b) < 0) break;
        if (!stream && !forever) break;
    }
    xio(c.vfd, VIDIOC_STREAMOFF, &c.btype);
    close(c.vfd); close(c.mfd);
    return 0;
}