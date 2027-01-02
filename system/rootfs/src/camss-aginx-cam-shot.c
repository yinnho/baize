/* camss-aginx-cam-shot.c — Universal mainline Qualcomm CAMSS V4L2/MC camera daemon
 * implementing the Baize `/usr/bin/aginx-cam-shot` contract for Phone Shell
 * (`camera_host.rs` Camera app + `eye.rs` QR scanner + one-shot CLI).
 *
 * Features:
 *   - Auto-discovers sensor & CSIPHY link on `/dev/media0` (IMX363, IMX519, etc.)
 *   - Hardware closed-loop VCM autofocus (AK7371/AK7372/AK7375 on CCI I2C bus @ 0x0c,
 *     with optional `--vaf-gpio <N>` / `BAIZE_CAM_VAF_GPIO` VAF power-enable GPIO) —
 *     startup AF, tap-to-focus (SIGUSR1 + --af-roi), and continuous refocus (CAF)
 *   - Low-noise ISP: full box-averaged super-pixel downsampling (zero point-skip
 *     aliasing/snow), sRGB linear-toe tone curve, gain-adaptive edge-preserving luma
 *     denoise, and separable Cb/Cr chroma denoise
 *   - Atomic preview JPEG (`--jpeg-out`), QR RGB565 (`--raw-out` RGW1), and
 *     high-res `SIGUSR2` still capture (`--capture-out`)
 *
 * Static musl build:
 *   zig cc -target aarch64-linux-musl -static -s -O2 -Wall -Wextra -Wno-sign-compare \
 *     -I system/rootfs/src system/rootfs/src/camss-aginx-cam-shot.c -lm -o aginx-cam-shot
 */
#define _GNU_SOURCE
#include <ctype.h>
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <linux/i2c-dev.h>
#include <linux/i2c.h>
#include <linux/media.h>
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
#include <time.h>
#include <unistd.h>

#include "jpegenc.h"

static volatile sig_atomic_t g_stop = 0;
static volatile sig_atomic_t g_want_capture = 0;
static volatile sig_atomic_t g_want_focus = 0;

static void on_sigterm(int sig) { (void)sig; g_stop = 1; }
static void on_sigusr1(int sig) { (void)sig; g_want_focus = 1; }
static void on_sigusr2(int sig) { (void)sig; g_want_capture = 1; }

static uint64_t now_ms(void)
{
	struct timespec ts;
	clock_gettime(CLOCK_MONOTONIC, &ts);
	return (uint64_t)ts.tv_sec * 1000ULL + (uint64_t)(ts.tv_nsec / 1000000ULL);
}

static int xioctl(int fd, unsigned long req, void *arg)
{
	int r;
	do {
		r = ioctl(fd, req, arg);
	} while (r < 0 && errno == EINTR && !g_stop);
	return r;
}

static int write_atomic(const char *path, const void *buf, size_t len)
{
	static unsigned long tmp_seq = 0;
	if (!path || !*path)
		return -1;
	char tmp[512];
	int n = snprintf(tmp, sizeof(tmp), "%s.tmp.%d.%lu", path, (int)getpid(), ++tmp_seq);
	if (n < 0 || (size_t)n >= sizeof(tmp))
		return -1;
	unlink(tmp);
	int fd = open(tmp, O_WRONLY | O_CREAT | O_EXCL | O_NOFOLLOW, 0644);
	if (fd < 0)
		return -1;
	const uint8_t *p = (const uint8_t *)buf;
	size_t off = 0;
	while (off < len) {
		ssize_t w = write(fd, p + off, len - off);
		if (w <= 0) {
			if (w < 0 && errno == EINTR)
				continue;
			close(fd);
			unlink(tmp);
			return -1;
		}
		off += (size_t)w;
	}
	close(fd);
	if (rename(tmp, path) < 0) {
		unlink(tmp);
		return -1;
	}
	return 0;
}

static void write_af_state(const char *path, const char *state)
{
	if (!path || !*path)
		return;
	char buf[64];
	int n = snprintf(buf, sizeof(buf), "%s\n", state);
	if (n > 0 && (size_t)n < sizeof(buf))
		write_atomic(path, buf, (size_t)n);
}

/* ============================================================================
 * GPIO v2 character device + AK737x closed-loop Hall VCM focus motor (I2C 0x0c)
 * ============================================================================ */

#define GPIO_GET_CHIPINFO_IOCTL   0x8044b401UL
#define GPIO_V2_GET_LINE_IOCTL    0xc250b407UL
#define GPIO_V2_LINE_SET_VALUES   0xc010b40fUL

struct gpio_chip_info_raw {
	char name[32];
	char label[32];
	uint32_t lines;
};

struct vcm_motor {
	int gpio_fd;     /* TLMM VAF power rail line fd (>=0 if we enabled it) */
	int i2c_fd;      /* /dev/i2c-<bus> fd */
	uint16_t addr;   /* 0x0c for AK7371/AK7372/AK7375 */
	uint8_t chip_id; /* reg 0x03: 0x0c=AK7372, 0x09=AK7371, 0x0a=AK7375 */
	int pos;         /* current 10-bit code 0..1023 */
	int active;
};

static int gpio_request_output_high(uint32_t pin)
{
	for (int i = 0; i < 8; i++) {
		char path[32];
		snprintf(path, sizeof(path), "/dev/gpiochip%d", i);
		int chip = open(path, O_RDWR);
		if (chip < 0)
			continue;
		struct gpio_chip_info_raw info;
		memset(&info, 0, sizeof(info));
		int ok = (ioctl(chip, GPIO_GET_CHIPINFO_IOCTL, &info) == 0);
		if (ok && info.lines >= 100 && strstr(info.label, "pinctrl") != NULL) {
			uint8_t req[592];
			memset(req, 0, sizeof(req));
			/* offsets[0] = pin */
			memcpy(req + 0, &pin, 4);
			/* consumer = "baize-vaf" at offset 256 */
			memcpy(req + 256, "baize-vaf", 9);
			/* config.flags = OUTPUT (1 << 3) at offset 288 */
			uint64_t flags = 1ULL << 3;
			memcpy(req + 288, &flags, 8);
			/* num_lines = 1 at offset 560 */
			uint32_t nlines = 1;
			memcpy(req + 560, &nlines, 4);
			if (ioctl(chip, GPIO_V2_GET_LINE_IOCTL, req) == 0) {
				int line_fd = -1;
				memcpy(&line_fd, req + 588, 4);
				close(chip);
				if (line_fd >= 0) {
					uint64_t vals[2] = { 1ULL, 1ULL };
					ioctl(line_fd, GPIO_V2_LINE_SET_VALUES, vals);
					return line_fd;
				}
				return -1;
			}
		}
		close(chip);
	}
	return -1;
}

static int i2c_wr(int fd, uint16_t addr, const uint8_t *data, uint16_t len)
{
	struct i2c_msg msg;
	struct i2c_rdwr_ioctl_data pkt;
	memset(&msg, 0, sizeof(msg));
	msg.addr = addr;
	msg.flags = 0;
	msg.len = len;
	msg.buf = (uint8_t *)data;
	pkt.msgs = &msg;
	pkt.nmsgs = 1;
	return ioctl(fd, I2C_RDWR, &pkt);
}

static int i2c_rd1(int fd, uint16_t addr, uint8_t reg, uint8_t *val)
{
	struct i2c_msg msgs[2];
	struct i2c_rdwr_ioctl_data pkt;
	memset(msgs, 0, sizeof(msgs));
	msgs[0].addr = addr;
	msgs[0].flags = 0;
	msgs[0].len = 1;
	msgs[0].buf = &reg;
	msgs[1].addr = addr;
	msgs[1].flags = I2C_M_RD;
	msgs[1].len = 1;
	msgs[1].buf = val;
	pkt.msgs = msgs;
	pkt.nmsgs = 2;
	return ioctl(fd, I2C_RDWR, &pkt);
}

/* Parse I2C bus number from entity name like "imx363 16-001a" -> 16 */
static int parse_i2c_bus(const char *ent_name)
{
	const char *sp = strchr(ent_name, ' ');
	if (!sp)
		return -1;
	sp++;
	if (!isdigit((unsigned char)*sp))
		return -1;
	return atoi(sp);
}

static int vcm_set_pos(struct vcm_motor *m, int target)
{
	if (!m->active || m->i2c_fd < 0)
		return -1;
	if (target < 0) target = 0;
	if (target > 1023) target = 1023;
	/* Slew in smooth steps so lens never slams end-stops */
	while (m->pos != target) {
		int diff = target - m->pos;
		if (diff > 128) diff = 128;
		if (diff < -128) diff = -128;
		m->pos += diff;
		uint8_t cmd[3] = {
			0x00,
			(uint8_t)((m->pos >> 2) & 0xff),
			(uint8_t)((m->pos & 0x03) << 6),
		};
		if (i2c_wr(m->i2c_fd, m->addr, cmd, 3) < 0)
			return -1;
		if (m->pos != target)
			usleep(2000);
	}
	return 0;
}

static int vcm_open(struct vcm_motor *m, int i2c_bus, int vaf_gpio, int quiet)
{
	memset(m, 0, sizeof(*m));
	m->gpio_fd = -1;
	m->i2c_fd = -1;
	if (i2c_bus < 0)
		return -1;

	char i2c_path[32];
	snprintf(i2c_path, sizeof(i2c_path), "/dev/i2c-%d", i2c_bus);
	int fd = open(i2c_path, O_RDWR);
	if (fd < 0)
		return -1;

	/* First probe 0x0c directly; if unpowered and caller opted into a VAF
	 * power-enable GPIO (--vaf-gpio <N>), assert it before retrying. */
	uint8_t id = 0;
	if (i2c_rd1(fd, 0x0c, 0x03, &id) < 0) {
		if (vaf_gpio < 0) {
			close(fd);
			return -1;
		}
		m->gpio_fd = gpio_request_output_high((unsigned)vaf_gpio);
		if (m->gpio_fd >= 0) {
			usleep(25000);
			if (i2c_rd1(fd, 0x0c, 0x03, &id) < 0) {
				close(fd);
				uint64_t vals[2] = { 0ULL, 1ULL };
				ioctl(m->gpio_fd, GPIO_V2_LINE_SET_VALUES, vals);
				close(m->gpio_fd);
				m->gpio_fd = -1;
				return -1;
			}
		} else {
			close(fd);
			return -1;
		}
	}

	/* Verify known AK737x WHO_AM_I (0x0c=AK7372, 0x09=AK7371, 0x0a=AK7375, 0x11=AK7377) */
	if (id != 0x0c && id != 0x09 && id != 0x0a && id != 0x11) {
		close(fd);
		if (m->gpio_fd >= 0) {
			uint64_t vals[2] = { 0ULL, 1ULL };
			ioctl(m->gpio_fd, GPIO_V2_LINE_SET_VALUES, vals);
			close(m->gpio_fd);
			m->gpio_fd = -1;
		}
		return -1;
	}

	/* Wake AK737x from standby (0x40 -> 0x00) */
	uint8_t wake[2] = { 0x02, 0x00 };
	if (i2c_wr(fd, 0x0c, wake, 2) < 0) {
		close(fd);
		if (m->gpio_fd >= 0) {
			close(m->gpio_fd);
			m->gpio_fd = -1;
		}
		return -1;
	}
	usleep(12000);

	m->i2c_fd = fd;
	m->addr = 0x0c;
	m->chip_id = id;
	m->pos = 0;
	m->active = 1;
	/* Park near typical indoor infinity/mid focus */
	vcm_set_pos(m, 320);
	if (!quiet)
		fprintf(stderr, "camss-aginx-cam-shot: VCM AK737x online (bus=%d addr=0x%02x id=0x%02x)\n",
			i2c_bus, m->addr, m->chip_id);
	return 0;
}

static void vcm_close(struct vcm_motor *m)
{
	if (m->active && m->i2c_fd >= 0) {
		vcm_set_pos(m, 0);
		uint8_t sleep_cmd[2] = { 0x02, 0x40 };
		i2c_wr(m->i2c_fd, m->addr, sleep_cmd, 2);
	}
	if (m->i2c_fd >= 0) {
		close(m->i2c_fd);
		m->i2c_fd = -1;
	}
	if (m->gpio_fd >= 0) {
		uint64_t vals[2] = { 0ULL, 1ULL };
		ioctl(m->gpio_fd, GPIO_V2_LINE_SET_VALUES, vals);
		close(m->gpio_fd);
		m->gpio_fd = -1;
	}
	m->active = 0;
}

/* ============================================================================
 * V4L2 / Media Controller helpers
 * ============================================================================ */

static int open_by_devnum(unsigned major, unsigned minor, int flags)
{
	char path[128], buf[32];
	for (int i = 0; i < 64; i++) {
		for (int kind = 0; kind < 2; kind++) {
			snprintf(path, sizeof(path),
				 kind == 0 ? "/sys/class/video4linux/v4l-subdev%d/dev"
					   : "/sys/class/video4linux/video%d/dev",
				 i);
			int f = open(path, O_RDONLY);
			if (f < 0)
				continue;
			ssize_t r = read(f, buf, sizeof(buf) - 1);
			close(f);
			if (r <= 0)
				continue;
			buf[r] = 0;
			unsigned ma = 0, mi = 0;
			if (sscanf(buf, "%u:%u", &ma, &mi) != 2 || ma != major || mi != minor)
				continue;
			snprintf(path, sizeof(path),
				 kind == 0 ? "/dev/v4l-subdev%d" : "/dev/video%d", i);
			return open(path, flags);
		}
	}
	return -1;
}

struct entity {
	struct media_entity_desc desc;
	int fd;
};

static int find_ent(struct entity *ents, int n, const char *name)
{
	for (int i = 0; i < n; i++)
		if (strcmp(ents[i].desc.name, name) == 0)
			return i;
	return -1;
}

static int find_ent_by_id(struct entity *ents, int n, uint32_t id)
{
	for (int i = 0; i < n; i++)
		if (ents[i].desc.id == id)
			return i;
	return -1;
}

static int setup_link(int mfd, uint32_t src_ent, uint16_t src_pad,
		      uint32_t snk_ent, uint16_t snk_pad, int enable)
{
	struct media_link_desc ld;
	memset(&ld, 0, sizeof(ld));
	ld.source.entity = src_ent;
	ld.source.index = src_pad;
	ld.source.flags = MEDIA_PAD_FL_SOURCE;
	ld.sink.entity = snk_ent;
	ld.sink.index = snk_pad;
	ld.sink.flags = MEDIA_PAD_FL_SINK;
	ld.flags = enable ? MEDIA_LNK_FL_ENABLED : 0;
	return xioctl(mfd, MEDIA_IOC_SETUP_LINK, &ld);
}

static int get_fmt(int fd, unsigned pad, struct v4l2_mbus_framefmt *out)
{
	struct v4l2_subdev_format fmt;
	memset(&fmt, 0, sizeof(fmt));
	fmt.which = V4L2_SUBDEV_FORMAT_ACTIVE;
	fmt.pad = pad;
	if (xioctl(fd, VIDIOC_SUBDEV_G_FMT, &fmt) < 0)
		return -1;
	*out = fmt.format;
	return 0;
}

static int set_fmt(int fd, unsigned pad, uint32_t code, uint32_t w, uint32_t h)
{
	struct v4l2_subdev_format fmt;
	memset(&fmt, 0, sizeof(fmt));
	fmt.which = V4L2_SUBDEV_FORMAT_ACTIVE;
	fmt.pad = pad;
	fmt.format.width = w;
	fmt.format.height = h;
	fmt.format.code = code;
	fmt.format.field = V4L2_FIELD_NONE;
	return xioctl(fd, VIDIOC_SUBDEV_S_FMT, &fmt);
}

/* CFA: 0=RGGB, 1=BGGR, 2=GBRG, 3=GRBG */
static int mbus_to_cfa(uint32_t code)
{
	switch (code) {
	case MEDIA_BUS_FMT_SRGGB10_1X10:
	case MEDIA_BUS_FMT_SRGGB8_1X8:
		return 0;
	case MEDIA_BUS_FMT_SBGGR10_1X10:
	case MEDIA_BUS_FMT_SBGGR8_1X8:
		return 1;
	case MEDIA_BUS_FMT_SGBRG10_1X10:
	case MEDIA_BUS_FMT_SGBRG8_1X8:
		return 2;
	case MEDIA_BUS_FMT_SGRBG10_1X10:
	case MEDIA_BUS_FMT_SGRBG8_1X8:
		return 3;
	default:
		return 1;
	}
}

static uint32_t mbus_to_pix(uint32_t code)
{
	switch (code) {
	case MEDIA_BUS_FMT_SBGGR10_1X10: return V4L2_PIX_FMT_SBGGR10P;
	case MEDIA_BUS_FMT_SGBRG10_1X10: return V4L2_PIX_FMT_SGBRG10P;
	case MEDIA_BUS_FMT_SGRBG10_1X10: return V4L2_PIX_FMT_SGRBG10P;
	case MEDIA_BUS_FMT_SRGGB10_1X10: return V4L2_PIX_FMT_SRGGB10P;
	case MEDIA_BUS_FMT_SBGGR8_1X8:   return V4L2_PIX_FMT_SBGGR8;
	case MEDIA_BUS_FMT_SRGGB8_1X8:   return V4L2_PIX_FMT_SRGGB8;
	default:                         return V4L2_PIX_FMT_SBGGR10P;
	}
}

static int query_ctrl(int fd, uint32_t id, int *min, int *max, int *def)
{
	struct v4l2_queryctrl q;
	memset(&q, 0, sizeof(q));
	q.id = id;
	if (xioctl(fd, VIDIOC_QUERYCTRL, &q) < 0)
		return -1;
	if (min) *min = q.minimum;
	if (max) *max = q.maximum;
	if (def) *def = q.default_value;
	return 0;
}

static int set_ctrl(int fd, uint32_t id, int val)
{
	struct v4l2_control c;
	memset(&c, 0, sizeof(c));
	c.id = id;
	c.value = val;
	return xioctl(fd, VIDIOC_S_CTRL, &c);
}

static inline uint8_t raw10_px(const uint8_t *row, int x)
{
	return row[(size_t)(x >> 2) * 5 + (size_t)(x & 3)];
}

/* ============================================================================
 * Metering & Contrast Autofocus Sharpness Metric (Green-channel Tenengrad)
 * ============================================================================ */

static int measure_mean8(const uint8_t *raw, int w, int h, int stride)
{
	int x0 = w / 4, x1 = (w * 3) / 4;
	int y0 = h / 4, y1 = (h * 3) / 4;
	unsigned long long sum = 0;
	unsigned long long cnt = 0;
	for (int y = y0; y < y1; y += 8) {
		const uint8_t *row = raw + (size_t)y * (size_t)stride;
		for (int x = x0; x < x1; x += 8) {
			sum += raw10_px(row, x);
			cnt++;
		}
	}
	return cnt ? (int)(sum / cnt) : 0;
}

/* Luminance-normalized green-channel gradient energy inside normalized sensor ROI (cx, cy).
 * Uses true 2x2 super-pixel green averages (g01+g10)/2 so Bayer phase & shot noise don't
 * masquerade as focus edges! */
static double measure_roi_sharpness(const uint8_t *raw, int w, int h, int stride,
				    int cfa, double roi_cx, double roi_cy, double *out_luma)
{
	int half_w = w / 6;
	int half_h = h / 6;
	int cx = (int)(roi_cx * (double)w);
	int cy = (int)(roi_cy * (double)h);
	int x0 = (cx - half_w) & ~1;
	int x1 = (cx + half_w) & ~1;
	int y0 = (cy - half_h) & ~1;
	int y1 = (cy + half_h) & ~1;
	if (x0 < 4) x0 = 4;
	if (y0 < 4) y0 = 4;
	if (x1 > w - 4) x1 = (w - 4) & ~1;
	if (y1 > h - 4) y1 = (h - 4) & ~1;
	if (x1 - x0 < 32 || y1 - y0 < 32)
		return 0.0;

	/* Sample every 2nd quad (step 4 px) -> ~300x250 super-pixels, runs in <1.5 ms */
	int cols = (x1 - x0) / 4;
	int rows = (y1 - y0) / 4;
	int16_t *prev_row = malloc((size_t)cols * sizeof(int16_t));
	int16_t *cur_row = malloc((size_t)cols * sizeof(int16_t));
	if (!prev_row || !cur_row) {
		free(prev_row);
		free(cur_row);
		return 0.0;
	}

	double grad_sum = 0.0;
	double lum_sum = 0.0;
	unsigned long long n_grad = 0;
	unsigned long long n_lum = 0;

	for (int r = 0; r < rows; r++) {
		int sy = y0 + r * 4;
		const uint8_t *r0 = raw + (size_t)sy * (size_t)stride;
		const uint8_t *r1 = raw + (size_t)(sy + 1) * (size_t)stride;
		for (int c = 0; c < cols; c++) {
			int sx = x0 + c * 4;
			int g;
			if (cfa == 0 || cfa == 1)
				g = (int)raw10_px(r0, sx + 1) + (int)raw10_px(r1, sx);
			else
				g = (int)raw10_px(r0, sx) + (int)raw10_px(r1, sx + 1);
			cur_row[c] = (int16_t)g; /* 0..510 */
			lum_sum += (double)g * 0.5;
			n_lum++;
			if (r > 0 && c > 0) {
				int gx = cur_row[c] - cur_row[c - 1];
				int gy = cur_row[c] - prev_row[c];
				/* Threshold out +-4 shot-noise floor so noise never scores as sharp! */
				int ax = gx < 0 ? -gx : gx;
				int ay = gy < 0 ? -gy : gy;
				if (ax > 6) grad_sum += (double)(ax * ax);
				if (ay > 6) grad_sum += (double)(ay * ay);
				n_grad++;
			}
		}
		int16_t *tmp = prev_row;
		prev_row = cur_row;
		cur_row = tmp;
	}

	free(prev_row);
	free(cur_row);
	double mean_luma = n_lum ? (lum_sum / (double)n_lum) : 1.0;
	if (out_luma)
		*out_luma = mean_luma;
	double norm = mean_luma > 20.0 ? (mean_luma - 14.0) : 6.0;
	return n_grad ? (grad_sum / (double)n_grad) / (norm * norm) * 100.0 : 0.0;
}

/* Convert portrait screen ROI (nx, ny) -> raw sensor ROI (sx, sy) for rot/mirror */
static void screen_roi_to_sensor(double nx, double ny, int rot, int mirror,
				 double *sx, double *sy)
{
	if (mirror)
		nx = 1.0 - nx;
	if (rot == 90) {
		*sx = ny;
		*sy = 1.0 - nx;
	} else if (rot == 270) {
		*sx = 1.0 - ny;
		*sy = nx;
	} else if (rot == 180) {
		*sx = 1.0 - nx;
		*sy = 1.0 - ny;
	} else {
		*sx = nx;
		*sy = ny;
	}
	if (*sx < 0.15) *sx = 0.15;
	if (*sx > 0.85) *sx = 0.85;
	if (*sy < 0.15) *sy = 0.15;
	if (*sy > 0.85) *sy = 0.85;
}

static void read_af_roi(const char *path, int rot, int mirror, double *sx, double *sy)
{
	*sx = 0.5;
	*sy = 0.5;
	if (!path || !*path)
		return;
	FILE *f = fopen(path, "r");
	if (!f)
		return;
	double nx = 0.5, ny = 0.5;
	if (fscanf(f, "%lf %lf", &nx, &ny) == 2 &&
	    nx >= 0.0 && nx <= 1.0 && ny >= 0.0 && ny <= 1.0) {
		screen_roi_to_sensor(nx, ny, rot, mirror, sx, sy);
	}
	fclose(f);
}

/* ============================================================================
 * Low-Noise ISP: Box-Averaged Super-Pixel Debayer + sRGB + Chroma/Luma Denoise
 * ============================================================================ */

static uint8_t g_srgb_lut[256];

static void init_srgb_lut(void)
{
	/* Standard sRGB curve with controlled shadow toe (max slope 9.0x instead of
	 * pure gamma 1/2.2 infinite shadow slope that explodes sensor noise into snow!) */
	for (int i = 0; i < 256; i++) {
		double x = (double)i / 255.0;
		double y;
		if (x <= 0.006)
			y = x * 9.5;
		else
			y = 1.055 * pow(x, 1.0 / 2.25) - 0.055;
		int v = (int)(y * 255.0 + 0.5);
		if (v < 0) v = 0;
		if (v > 255) v = 255;
		g_srgb_lut[i] = (uint8_t)v;
	}
}

/* Fast in-place YCbCr chroma smoothing (kills 100% of color snow) + gain-adaptive
 * edge-preserving 3x3 luma denoise (keeps text/edges sharp while cleaning flat regions). */
static void denoise_rgb(uint8_t *rgb, int w, int h, int luma_thresh, int chroma_radius)
{
	size_t n = (size_t)w * (size_t)h;
	uint8_t *Y = malloc(n);
	int16_t *Cb = malloc(n * sizeof(int16_t));
	int16_t *Cr = malloc(n * sizeof(int16_t));
	int16_t *tmp = malloc(n * sizeof(int16_t));
	uint8_t *Yout = malloc(n);
	if (!Y || !Cb || !Cr || !tmp || !Yout) {
		free(Y); free(Cb); free(Cr); free(tmp); free(Yout);
		return;
	}

	/* RGB -> YCbCr (fast integer BT.601) */
	for (size_t i = 0; i < n; i++) {
		int r = rgb[i * 3 + 0];
		int g = rgb[i * 3 + 1];
		int b = rgb[i * 3 + 2];
		Y[i] = (uint8_t)((77 * r + 150 * g + 29 * b) >> 8);
		Cb[i] = (int16_t)(((-43 * r - 85 * g + 128 * b) >> 8));
		Cr[i] = (int16_t)(((128 * r - 107 * g - 21 * b) >> 8));
	}

	/* Separable box blur on Cb and Cr (radius 1 = 3x3, radius 2 = 5x5) */
	int rad = chroma_radius;
	if (rad > 0) {
		int16_t *chans[2] = { Cb, Cr };
		for (int c = 0; c < 2; c++) {
			int16_t *src = chans[c];
			/* Horizontal pass */
			for (int y = 0; y < h; y++) {
				int16_t *srow = src + (size_t)y * (size_t)w;
				int16_t *drow = tmp + (size_t)y * (size_t)w;
				for (int x = 0; x < w; x++) {
					int x0 = x - rad; if (x0 < 0) x0 = 0;
					int x1 = x + rad; if (x1 >= w) x1 = w - 1;
					int sum = 0;
					for (int k = x0; k <= x1; k++) sum += srow[k];
					drow[x] = (int16_t)(sum / (x1 - x0 + 1));
				}
			}
			/* Vertical pass */
			for (int y = 0; y < h; y++) {
				int y0 = y - rad; if (y0 < 0) y0 = 0;
				int y1 = y + rad; if (y1 >= h) y1 = h - 1;
				int cnt = y1 - y0 + 1;
				int16_t *drow = src + (size_t)y * (size_t)w;
				for (int x = 0; x < w; x++) {
					int sum = 0;
					for (int k = y0; k <= y1; k++)
						sum += tmp[(size_t)k * (size_t)w + (size_t)x];
					drow[x] = (int16_t)(sum / cnt);
				}
			}
		}
	}

	/* Edge-preserving 3x3 bilateral-like luma denoise */
	memcpy(Yout, Y, n);
	if (luma_thresh > 0 && w >= 3 && h >= 3) {
		for (int y = 1; y < h - 1; y++) {
			const uint8_t *r0 = Y + (size_t)(y - 1) * (size_t)w;
			const uint8_t *r1 = Y + (size_t)y * (size_t)w;
			const uint8_t *r2 = Y + (size_t)(y + 1) * (size_t)w;
			uint8_t *dst = Yout + (size_t)y * (size_t)w;
			for (int x = 1; x < w - 1; x++) {
				int c = r1[x];
				int sum = c * 2;
				int wt = 2;
				int nb[8] = {
					r0[x - 1], r0[x], r0[x + 1],
					r1[x - 1],        r1[x + 1],
					r2[x - 1], r2[x], r2[x + 1],
				};
				for (int k = 0; k < 8; k++) {
					int d = nb[k] - c;
					if (d < 0) d = -d;
					if (d <= luma_thresh) {
						sum += nb[k];
						wt++;
					}
				}
				dst[x] = (uint8_t)((sum + (wt >> 1)) / wt);
			}
		}
	}

	/* YCbCr -> RGB */
	for (size_t i = 0; i < n; i++) {
		int y = Yout[i];
		int cb = Cb[i];
		int cr = Cr[i];
		int r = y + ((359 * cr) >> 8);
		int g = y - ((88 * cb + 183 * cr) >> 8);
		int b = y + ((454 * cb) >> 8);
		if (r < 0) r = 0; else if (r > 255) r = 255;
		if (g < 0) g = 0; else if (g > 255) g = 255;
		if (b < 0) b = 0; else if (b > 255) b = 255;
		rgb[i * 3 + 0] = (uint8_t)r;
		rgb[i * 3 + 1] = (uint8_t)g;
		rgb[i * 3 + 2] = (uint8_t)b;
	}

	free(Y); free(Cb); free(Cr); free(tmp); free(Yout);
}

/* ============================================================================
 * Calibrated Sony IMX363 Bayesian CT AWB + 3x3 CCM + Shadow/Highlight Desat
 * (Same proven color science as campix.h — eliminates green crosstalk cast &
 * washed-out hues while keeping highlights neutral and blacks deep.)
 * ============================================================================ */

static const float IMX363_CCM_D65[9] = {
	 1.5963f, -0.4867f, -0.1096f,
	-0.1936f,  1.4112f, -0.2176f,
	-0.0057f, -0.5851f,  1.5908f,
};
static const float IMX363_CCM_TL84[9] = {
	 1.5485f, -0.3968f, -0.1517f,
	-0.1862f,  1.3719f, -0.2027f,
	 0.0109f, -0.6279f,  1.6170f,
};
static const float IMX363_CCM_INC[9] = {
	 1.7632f, -0.5245f, -0.2387f,
	-0.2382f,  1.3691f, -0.1309f,
	-0.0353f, -0.8022f,  1.8375f,
};

#define AWB_KNOTS 9
static const double IMX363_AWB_CT[AWB_KNOTS] = {
	15000, 10000, 7500, 6500, 5000, 3800, 2800, 2300, 1800,
};
static const double IMX363_AWB_R[AWB_KNOTS] = {
	0.36288, 0.36713, 0.37563, 0.39831, 0.44080,
	0.54731, 0.73272, 0.91381, 1.27599,
};
static const double IMX363_AWB_B[AWB_KNOTS] = {
	3.36998, 1.63423, 0.73643, 0.68913, 0.56942,
	0.46457, 0.37128, 0.30129, 0.13751,
};

static double awb_curve_eval(const double c[AWB_KNOTS], double ct)
{
	if (ct <= IMX363_AWB_CT[AWB_KNOTS - 1]) return c[AWB_KNOTS - 1];
	if (ct >= IMX363_AWB_CT[0]) return c[0];
	for (int i = 0; i < AWB_KNOTS - 1; i++) {
		double t0 = IMX363_AWB_CT[i], t1 = IMX363_AWB_CT[i + 1];
		if (ct <= t0 && ct >= t1) {
			double k = (ct - t0) / (t1 - t0);
			return c[i] * (1.0 - k) + c[i + 1] * k;
		}
	}
	return c[0];
}

static double awb_err_at(const double m[3], double ct)
{
	double r = m[0] / awb_curve_eval(IMX363_AWB_R, ct) - m[1];
	double b = m[2] / awb_curve_eval(IMX363_AWB_B, ct) - m[1];
	return r * r + b * b;
}

static double awb_search_ct(const double m[3])
{
	if (!(m[1] > 1.0))
		return 0.0;
	double ts[160], es[160];
	int n = 0;
	double t = IMX363_AWB_CT[AWB_KNOTS - 1];
	const double hi = IMX363_AWB_CT[0];
	while (n < 160) {
		ts[n] = t;
		es[n] = awb_err_at(m, t);
		n++;
		if (t >= hi)
			break;
		t += t * 0.02;
		if (t > hi)
			t = hi;
	}
	int best = 0;
	for (int i = 1; i < n; i++)
		if (es[i] < es[best])
			best = i;
	if (best > 0 && best + 1 < n) {
		double xa = ts[best - 1], ya = es[best - 1];
		double xb = ts[best],     yb = es[best];
		double xc = ts[best + 1], yc = es[best + 1];
		double cax = xc - xa, cay = yc - ya, bax = xb - xa, bay = yb - ya;
		double den = 2.0 * (bay * cax - cay * bax);
		if (fabs(den) > 1e-3) {
			double r = (bay * cax * cax - cay * bax * bax) / den + xa;
			if (r < xa) r = xa;
			if (r > xc) r = xc;
			return r;
		}
	}
	return ts[best];
}

static void awb_gains_for_ct(double ct, float wb[3])
{
	double r = 1.0 / awb_curve_eval(IMX363_AWB_R, ct);
	double b = 1.0 / awb_curve_eval(IMX363_AWB_B, ct);
	if (r < 0.25) r = 0.25; else if (r > 4.0) r = 4.0;
	if (b < 0.25) b = 0.25; else if (b > 4.0) b = 4.0;
	wb[0] = (float)r;
	wb[1] = 1.0f;
	wb[2] = (float)b;
}

static void ccm_for_ct(double ct, float out[9])
{
	const float *lo = IMX363_CCM_D65;
	const float *hi = NULL;
	float k = 0.0f;
	if (ct <= 3100.0) {
		lo = IMX363_CCM_INC;
	} else if (ct < 4100.0) {
		lo = IMX363_CCM_INC; hi = IMX363_CCM_TL84; k = (float)((ct - 3100.0) / 1000.0);
	} else if (ct < 6450.0) {
		lo = IMX363_CCM_TL84; hi = IMX363_CCM_D65; k = (float)((ct - 4100.0) / 2350.0);
	}
	if (!hi) {
		for (int i = 0; i < 9; i++) out[i] = lo[i];
	} else {
		for (int i = 0; i < 9; i++) out[i] = lo[i] * (1.0f - k) + hi[i] * k;
	}
}

struct color_xform {
	uint16_t wr[256], wg[256], wb[256];
	int16_t m[9];
	uint16_t f8[20];
	uint16_t s8[4096];
	int sat_q8;
};

static void color_xform_build(struct color_xform *t, const float wb[3],
			      const float ccm[9], int sat_q8)
{
	for (int v = 0; v < 256; v++) {
		int xr = (int)(v * wb[0] + 0.5f);
		int xg = (int)(v * wb[1] + 0.5f);
		int xb = (int)(v * wb[2] + 0.5f);
		t->wr[v] = (uint16_t)(xr > 1020 ? 1020 : (xr < 0 ? 0 : xr));
		t->wg[v] = (uint16_t)(xg > 1020 ? 1020 : (xg < 0 ? 0 : xg));
		t->wb[v] = (uint16_t)(xb > 1020 ? 1020 : (xb < 0 ? 0 : xb));
	}
	for (int i = 0; i < 9; i++) {
		int q = (int)(ccm[i] * 16384.0f + (ccm[i] >= 0 ? 0.5f : -0.5f));
		t->m[i] = (int16_t)(q > 32767 ? 32767 : (q < -32768 ? -32768 : q));
	}
	for (int i = 0; i < 20; i++)
		t->f8[i] = (uint16_t)((i << 8) / 20);
	for (int mx = 0; mx < 256; mx++)
		t->s8[mx] = 256;
	for (int mx = 256; mx < 4096; mx++)
		t->s8[mx] = (uint16_t)((255 << 8) / mx);
	t->sat_q8 = sat_q8;
}

static inline void apply_color_xform(const struct color_xform *t, int R, int G, int B,
				     uint8_t *dst)
{
	int r = t->wr[R], g = t->wg[G], b = t->wb[B];
	/* On Bayer sensors (IMX363), G is ~1.6-2.2x more sensitive than R/B, so bright
	 * white highlights clip G at 255 while R & B keep rising. After WB, R and B then
	 * exceed the clipped G -> magenta/purple highlights!
	 * Reconstruct clipped G smoothly as G approaches sensor saturation (220..248),
	 * and desaturate highlights above 235 toward clean achromatic white. */
	if (G >= 220) {
		int hi = r > b ? r : b;
		if (hi > g) {
			if (G >= 246) {
				g = hi;
			} else {
				int k = ((G - 220) * 256) / (246 - 220);
				g = g + (((hi - g) * k + 128) >> 8);
			}
		}
	}

	int nclip = (R >= 246) + (G >= 246) + (B >= 246);
	int neutral = (nclip >= 2);
	if (!neutral) {
		int mxi = R > G ? (R > B ? R : B) : (G > B ? G : B);
		int mni = R < G ? (R < B ? R : B) : (G < B ? G : B);
		int mxw = r > g ? (r > b ? r : b) : (g > b ? g : b);
		int mnw = r < g ? (r < b ? r : b) : (g < b ? g : b);
		if (mxw >= 195 && (mxi * 2 <= mni * 3 || mxw * 2 <= mnw * 3 || G >= 242)) {
			int s = ((mxw - 195) * 256) / (255 - 195);
			if (s >= 256) {
				neutral = 1;
			} else if (s > 0) {
				int n = (r + g + b) / 3;
				int keep = 256 - s;
				r = n + (((r - n) * keep + 128) >> 8);
				g = n + (((g - n) * keep + 128) >> 8);
				b = n + (((b - n) * keep + 128) >> 8);
			}
		}
	}

	int rr, gg, bb;
	if (neutral) {
		rr = gg = bb = (r + g + b) / 3;
	} else {
		const int16_t *m = t->m;
		rr = (m[0] * r + m[1] * g + m[2] * b + 8192) >> 14;
		gg = (m[3] * r + m[4] * g + m[5] * b + 8192) >> 14;
		bb = (m[6] * r + m[7] * g + m[8] * b + 8192) >> 14;
		int ypre = (r * 77 + g * 151 + b * 28) >> 8;
		if (ypre < 20) {
			int f = t->f8[ypre];
			int n = (rr + gg + bb) / 3;
			rr = n + (((rr - n) * f + 128) >> 8);
			gg = n + (((gg - n) * f + 128) >> 8);
			bb = n + (((bb - n) * f + 128) >> 8);
		}
	}

	/* Symmetric highlight desat preserves hue into clean white */
	int mx = rr > gg ? (rr > bb ? rr : bb) : (gg > bb ? gg : bb);
	if (mx > 255) {
		int s = (mx < 4096) ? t->s8[mx] : ((255 << 8) / mx);
		rr = (rr * s + 128) >> 8;
		gg = (gg * s + 128) >> 8;
		bb = (bb * s + 128) >> 8;
	}

	uint8_t R8 = g_srgb_lut[rr < 0 ? 0 : (rr > 255 ? 255 : rr)];
	uint8_t G8 = g_srgb_lut[gg < 0 ? 0 : (gg > 255 ? 255 : gg)];
	uint8_t B8 = g_srgb_lut[bb < 0 ? 0 : (bb > 255 ? 255 : bb)];

	if (t->sat_q8 != 256) {
		int y = (R8 * 77 + G8 * 151 + B8 * 28 + 127) >> 8;
		int rs = y + (((R8 - y) * t->sat_q8 + 128) >> 8);
		int gs = y + (((G8 - y) * t->sat_q8 + 128) >> 8);
		int bs = y + (((B8 - y) * t->sat_q8 + 128) >> 8);
		R8 = (uint8_t)(rs < 0 ? 0 : (rs > 255 ? 255 : rs));
		G8 = (uint8_t)(gs < 0 ? 0 : (gs > 255 ? 255 : gs));
		B8 = (uint8_t)(bs < 0 ? 0 : (bs > 255 ? 255 : bs));
	}
	dst[0] = R8;
	dst[1] = G8;
	dst[2] = B8;
}

/* Box-averaged Bayer 2x2 super-pixel debayer + Bayesian CT AWB + 3x3 CCM + sRGB + denoise. */
static uint8_t *debayer_clean(const uint8_t *raw, int w, int h, int stride,
			      int cfa, int step_pairs, int rot, int mirror,
			      int bl, double *ct_state, int *ct_primed,
			      int luma_nr, int chroma_nr,
			      int *out_w, int *out_h)
{
	if (step_pairs < 1)
		step_pairs = 1;
	int sw = (w / 2) / step_pairs;
	int sh = (h / 2) / step_pairs;
	if (sw < 16 || sh < 16)
		return NULL;

	uint8_t *lin = malloc((size_t)sw * (size_t)sh * 3);
	if (!lin)
		return NULL;

	/* Accumulate linear stats with dark-floor gating (>=8) & emissive half-weighting (>=200) */
	double sr = 0.0, sg = 0.0, sb = 0.0;
	double er = 0.0, eg = 0.0, eb = 0.0;
	unsigned long long nr = 0, ne = 0;
	int den = 255 - bl;
	if (den < 1) den = 1;
	int area = step_pairs * step_pairs;

	for (int dy = 0; dy < sh; dy++) {
		uint8_t *dst = lin + (size_t)dy * (size_t)sw * 3;
		int base_qy = dy * step_pairs;
		for (int dx = 0; dx < sw; dx++) {
			int base_qx = dx * step_pairs;
			int acc_r = 0, acc_g = 0, acc_b = 0;
			for (int oy = 0; oy < step_pairs; oy++) {
				int sy = (base_qy + oy) * 2;
				const uint8_t *r0 = raw + (size_t)sy * (size_t)stride;
				const uint8_t *r1 = raw + (size_t)(sy + 1) * (size_t)stride;
				for (int ox = 0; ox < step_pairs; ox++) {
					int sx = (base_qx + ox) * 2;
					int p00 = raw10_px(r0, sx);
					int p01 = raw10_px(r0, sx + 1);
					int p10 = raw10_px(r1, sx);
					int p11 = raw10_px(r1, sx + 1);
					switch (cfa) {
					case 0: acc_r += p00; acc_g += (p01 + p10) >> 1; acc_b += p11; break;
					case 1: acc_b += p00; acc_g += (p01 + p10) >> 1; acc_r += p11; break;
					case 2: acc_g += (p00 + p11) >> 1; acc_b += p01; acc_r += p10; break;
					default: acc_g += (p00 + p11) >> 1; acc_r += p01; acc_b += p10; break;
					}
				}
			}
			int R = acc_r / area;
			int G = acc_g / area;
			int B = acc_b / area;
			R = R <= bl ? 0 : ((R - bl) * 255) / den;
			G = G <= bl ? 0 : ((G - bl) * 255) / den;
			B = B <= bl ? 0 : ((B - bl) * 255) / den;
			dst[0] = (uint8_t)R;
			dst[1] = (uint8_t)G;
			dst[2] = (uint8_t)B;
			if (((dx | dy) & 3) == 0) {
				int mx = R > G ? (R > B ? R : B) : (G > B ? G : B);
				if (mx >= 8) {
					if (mx < 200) {
						sr += R; sg += G; sb += B; nr++;
					} else {
						er += R; eg += G; eb += B; ne++;
					}
				}
			}
			dst += 3;
		}
	}

	/* Constrained Bayesian CT search on IMX363 Planckian locus + temporal smoothing */
	if (nr + ne > 32) {
		double denom = (double)nr + 0.5 * (double)ne;
		double means[3] = {
			(sr + 0.5 * er) / denom,
			(sg + 0.5 * eg) / denom,
			(sb + 0.5 * eb) / denom,
		};
		double meas_ct = awb_search_ct(means);
		if (meas_ct > 0.0) {
			if (!*ct_primed) {
				*ct_state = meas_ct;
				*ct_primed = 1;
			} else {
				*ct_state = (*ct_state) * 0.80 + meas_ct * 0.20;
			}
		}
	}
	double ct = *ct_primed ? *ct_state : 4500.0;
	float wb[3], ccm[9];
	awb_gains_for_ct(ct, wb);
	ccm_for_ct(ct, ccm);

	struct color_xform xf;
	/* sat_q8 = 287 (~1.12x luma-preserving saturation boost) */
	color_xform_build(&xf, wb, ccm, 287);

	int rw = (rot == 90 || rot == 270) ? sh : sw;
	int rh = (rot == 90 || rot == 270) ? sw : sh;
	uint8_t *out = malloc((size_t)rw * (size_t)rh * 3);
	if (!out) {
		free(lin);
		return NULL;
	}

	for (int y = 0; y < sh; y++) {
		const uint8_t *srow = lin + (size_t)y * (size_t)sw * 3;
		for (int x = 0; x < sw; x++) {
			int tx, ty;
			if (rot == 90) {
				tx = sh - 1 - y;
				ty = x;
			} else if (rot == 270) {
				tx = y;
				ty = sw - 1 - x;
			} else if (rot == 180) {
				tx = sw - 1 - x;
				ty = sh - 1 - y;
			} else {
				tx = x;
				ty = y;
			}
			if (mirror)
				tx = rw - 1 - tx;

			uint8_t *d = out + ((size_t)ty * (size_t)rw + (size_t)tx) * 3;
			apply_color_xform(&xf, srow[0], srow[1], srow[2], d);
			srow += 3;
		}
	}
	free(lin);

	if (luma_nr > 0 || chroma_nr > 0)
		denoise_rgb(out, rw, rh, luma_nr, chroma_nr);

	*out_w = rw;
	*out_h = rh;
	return out;
}

static int encode_and_write_jpg(const char *path, const uint8_t *rgb, int w, int h, int q)
{
	size_t cap = (size_t)w * (size_t)h * 2 + 65536;
	uint8_t *jbuf = malloc(cap);
	if (!jbuf)
		return -1;
	ssize_t n = jpeg_encode_rgb24(rgb, w, h, w * 3, q, jbuf, cap);
	int rc = -1;
	if (n > 0)
		rc = write_atomic(path, jbuf, (size_t)n);
	free(jbuf);
	return rc;
}

static int write_rgw1_raw(const char *path, const uint8_t *rgb, int w, int h)
{
	size_t npix = (size_t)w * (size_t)h;
	size_t total = 12 + npix * 2;
	uint8_t *buf = malloc(total);
	if (!buf)
		return -1;
	buf[0] = 'R'; buf[1] = 'G'; buf[2] = 'W'; buf[3] = '1';
	uint32_t uw = (uint32_t)w, uh = (uint32_t)h;
	memcpy(buf + 4, &uw, 4);
	memcpy(buf + 8, &uh, 4);
	uint16_t *dst = (uint16_t *)(buf + 12);
	const uint8_t *src = rgb;
	for (size_t i = 0; i < npix; i++) {
		uint16_t r = (uint16_t)(src[0] >> 3);
		uint16_t g = (uint16_t)(src[1] >> 2);
		uint16_t b = (uint16_t)(src[2] >> 3);
		dst[i] = (uint16_t)((r << 11) | (g << 5) | b);
		src += 3;
	}
	int rc = write_atomic(path, buf, total);
	free(buf);
	return rc;
}

static int discover_pipeline(int mfd, struct entity *ents, int nent,
			     int *out_sen, int *out_phy)
{
	for (int i = 0; i < nent; i++) {
		struct media_entity_desc *d = &ents[i].desc;
		int is_sensor = (d->type == MEDIA_ENT_F_CAM_SENSOR) ||
				(strncmp(d->name, "imx", 3) == 0) ||
				(strncmp(d->name, "s5k", 3) == 0) ||
				(strncmp(d->name, "ov", 2) == 0);
		if (!is_sensor || d->links == 0)
			continue;
		struct media_links_enum le;
		memset(&le, 0, sizeof(le));
		struct media_pad_desc pads[8];
		struct media_link_desc links[16];
		memset(pads, 0, sizeof(pads));
		memset(links, 0, sizeof(links));
		le.entity = d->id;
		le.pads = pads;
		le.links = links;
		if (xioctl(mfd, MEDIA_IOC_ENUM_LINKS, &le) < 0)
			continue;
		for (uint32_t k = 0; k < d->links && k < 16; k++) {
			int snk = find_ent_by_id(ents, nent, links[k].sink.entity);
			if (snk >= 0 && strncmp(ents[snk].desc.name, "msm_csiphy", 10) == 0) {
				*out_sen = i;
				*out_phy = snk;
				return 0;
			}
		}
	}
	return -1;
}

/* ============================================================================
 * Non-blocking frame-driven Contrast Autofocus State Machine (AK737x)
 * ============================================================================ */

enum af_phase {
	AF_IDLE = 0,
	AF_COARSE,
	AF_FINE,
	AF_LOCKED,
};

struct af_ctrl {
	enum af_phase phase;
	int step_idx;
	int skip_left;
	int positions[12];
	int n_pos;
	int best_pos;
	double best_sharp;
	double lock_sharp;
	double lock_luma;
	double roi_sx;
	double roi_sy;
	int shift_frames;
};

static void af_start_sweep(struct af_ctrl *af, struct vcm_motor *vcm,
			   const char *af_state_path, double sx, double sy)
{
	if (!vcm->active) {
		write_af_state(af_state_path, "fixed");
		return;
	}
	/* Full 10-bit travel: 100 (far/infinity) .. 900 (close macro) in 9 coarse steps */
	static const int coarse[9] = { 100, 200, 300, 400, 500, 600, 700, 800, 900 };
	af->phase = AF_COARSE;
	af->n_pos = 9;
	for (int i = 0; i < 9; i++)
		af->positions[i] = coarse[i];
	af->step_idx = 0;
	af->best_pos = 300;
	af->best_sharp = -1.0;
	af->roi_sx = sx;
	af->roi_sy = sy;
	af->shift_frames = 0;
	vcm_set_pos(vcm, af->positions[0]);
	/* Drop 2 queued/in-flight buffers so measurement reflects the new lens position */
	af->skip_left = 2;
	write_af_state(af_state_path, "scan");
}

static void af_step(struct af_ctrl *af, struct vcm_motor *vcm,
		    const char *af_state_path, const uint8_t *raw,
		    int w, int h, int stride, int cfa, int quiet)
{
	if (!vcm->active || af->phase == AF_IDLE)
		return;

	if (af->phase == AF_COARSE || af->phase == AF_FINE) {
		if (af->skip_left > 0) {
			af->skip_left--;
			return;
		}
		double luma = 0.0;
		double sharp = measure_roi_sharpness(raw, w, h, stride, cfa,
						     af->roi_sx, af->roi_sy, &luma);
		int cur_p = af->positions[af->step_idx];
		if (!quiet)
			fprintf(stderr, "af[%s] pos=%d sharp=%.3f luma=%.1f\n",
				af->phase == AF_COARSE ? "C" : "F", cur_p, sharp, luma);
		if (sharp > af->best_sharp) {
			af->best_sharp = sharp;
			af->best_pos = cur_p;
		}
		af->step_idx++;
		if (af->step_idx < af->n_pos) {
			vcm_set_pos(vcm, af->positions[af->step_idx]);
			af->skip_left = 2;
			return;
		}
		if (af->phase == AF_COARSE) {
			/* Refine +-80 around coarse winner in 5 steps of 40 */
			af->phase = AF_FINE;
			int base = af->best_pos;
			af->n_pos = 0;
			for (int d = -80; d <= 80; d += 40) {
				int p = base + d;
				if (p < 40) p = 40;
				if (p > 980) p = 980;
				af->positions[af->n_pos++] = p;
			}
			af->step_idx = 0;
			vcm_set_pos(vcm, af->positions[0]);
			af->skip_left = 2;
			return;
		}
		/* Fine sweep complete: lock onto sharpest position! */
		vcm_set_pos(vcm, af->best_pos);
		af->phase = AF_LOCKED;
		af->lock_sharp = af->best_sharp;
		af->lock_luma = luma;
		af->shift_frames = 0;
		char st[48];
		snprintf(st, sizeof(st), "focus 0x%03x", af->best_pos);
		write_af_state(af_state_path, st);
		if (!quiet)
			fprintf(stderr, "af: LOCKED pos=%d (0x%03x) sharp=%.3f\n",
				af->best_pos, af->best_pos, af->best_sharp);
		return;
	}

	/* CAF scene-change monitor when locked */
	if (af->phase == AF_LOCKED) {
		double luma = 0.0;
		double sharp = measure_roi_sharpness(raw, w, h, stride, cfa,
						     af->roi_sx, af->roi_sy, &luma);
		int sharp_drop = (af->lock_sharp > 0.15) && (sharp < af->lock_sharp * 0.65);
		int luma_shift = fabs(luma - af->lock_luma) > (af->lock_luma * 0.30 + 12.0);
		if (sharp_drop || luma_shift) {
			af->shift_frames++;
			if (af->shift_frames >= 6) {
				if (!quiet)
					fprintf(stderr, "af: CAF scene shift (sharp %.2f->%.2f) refocusing\n",
						af->lock_sharp, sharp);
				af_start_sweep(af, vcm, af_state_path, 0.5, 0.5);
			}
		} else {
			af->shift_frames = 0;
		}
	}
}

/* ============================================================================
 * Main
 * ============================================================================ */

int main(int argc, char **argv)
{
	int forever = 0;
	int aec = 1;
	int af_scan = 0;
	int rot = 90;
	int mirror = 0;
	int quiet = 0;
	int jpeg_every_ms = 180;
	int preview_h = 720;
	int vaf_gpio = -1;
	const char *env_vaf = getenv("BAIZE_CAM_VAF_GPIO");
	if (env_vaf && *env_vaf) {
		char *end = NULL;
		long v = strtol(env_vaf, &end, 10);
		if (end && *end == '\0' && v >= 0 && v < 1024)
			vaf_gpio = (int)v;
	}
	const char *jpeg_out = NULL;
	const char *capture_out = NULL;
	const char *raw_out = NULL;
	const char *af_state = NULL;
	const char *af_roi = NULL;
	const char *pos_out = NULL;

	for (int i = 1; i < argc; i++) {
		const char *a = argv[i];
		if (!strcmp(a, "--forever")) forever = 1;
		else if (!strcmp(a, "--aec")) aec = 1;
		else if (!strcmp(a, "--no-aec")) aec = 0;
		else if (!strcmp(a, "--af-scan")) af_scan = 1;
		else if (!strcmp(a, "--mirror")) mirror = 1;
		else if (!strcmp(a, "--quiet")) quiet = 1;
		else if (!strcmp(a, "--rot") && i + 1 < argc) rot = atoi(argv[++i]);
		else if (!strcmp(a, "--jpeg-every-ms") && i + 1 < argc) jpeg_every_ms = atoi(argv[++i]);
		else if (!strcmp(a, "--preview") && i + 1 < argc) preview_h = atoi(argv[++i]);
		else if (!strcmp(a, "--vaf-gpio") && i + 1 < argc) {
			char *end = NULL;
			long v = strtol(argv[++i], &end, 10);
			if (end && *end == '\0' && v >= 0 && v < 1024)
				vaf_gpio = (int)v;
		}
		else if (!strcmp(a, "--jpeg-out") && i + 1 < argc) jpeg_out = argv[++i];
		else if (!strcmp(a, "--capture-out") && i + 1 < argc) capture_out = argv[++i];
		else if (!strcmp(a, "--raw-out") && i + 1 < argc) raw_out = argv[++i];
		else if (!strcmp(a, "--af-state") && i + 1 < argc) af_state = argv[++i];
		else if (!strcmp(a, "--af-roi") && i + 1 < argc) af_roi = argv[++i];
		else if ((!strcmp(a, "--af-grace") || !strcmp(a, "--vf-window") ||
			  !strcmp(a, "--nr") || !strcmp(a, "--aspect") ||
			  !strcmp(a, "--gain")) && i + 1 < argc) {
			i++;
		} else if (a[0] == '-') {
			/* compatible flags: --stream, --rear, --slowrear, --uw, --front, --jpeg */
		} else if (!pos_out) {
			pos_out = a;
		}
	}
	if (!jpeg_out && !raw_out && pos_out)
		jpeg_out = pos_out;
	if (!jpeg_out && !raw_out)
		jpeg_out = "/run/aginx-camera/preview.jpg";

	/* Always enable AF on rear camera / QR scanner if VCM motor is present */
	if (raw_out)
		af_scan = 1;

	struct sigaction sa;
	memset(&sa, 0, sizeof(sa));
	sa.sa_handler = on_sigterm;
	sigaction(SIGTERM, &sa, NULL);
	sigaction(SIGINT, &sa, NULL);
	sa.sa_handler = on_sigusr1;
	sigaction(SIGUSR1, &sa, NULL);
	sa.sa_handler = on_sigusr2;
	sigaction(SIGUSR2, &sa, NULL);

	init_srgb_lut();

	int mfd = open("/dev/media0", O_RDWR);
	if (mfd < 0) {
		fprintf(stderr, "camss-aginx-cam-shot: open /dev/media0 failed: %s\n", strerror(errno));
		return 1;
	}

	struct entity ents[64];
	int nent = 0;
	uint32_t id = 0;
	while (nent < 64) {
		memset(&ents[nent].desc, 0, sizeof(ents[nent].desc));
		ents[nent].desc.id = id | MEDIA_ENT_ID_FLAG_NEXT;
		ents[nent].fd = -1;
		if (xioctl(mfd, MEDIA_IOC_ENUM_ENTITIES, &ents[nent].desc) < 0)
			break;
		id = ents[nent].desc.id;
		nent++;
	}

	int isen = -1, iphy = -1;
	if (discover_pipeline(mfd, ents, nent, &isen, &iphy) < 0) {
		fprintf(stderr, "camss-aginx-cam-shot: no camera sensor linked to msm_csiphy on /dev/media0\n");
		close(mfd);
		return 1;
	}
	int icsid = find_ent(ents, nent, "msm_csid0");
	int irdi = find_ent(ents, nent, "msm_vfe0_rdi0");
	int ivid = find_ent(ents, nent, "msm_vfe0_video0");
	if (icsid < 0 || irdi < 0 || ivid < 0) {
		fprintf(stderr, "camss-aginx-cam-shot: missing camss entities csid=%d rdi=%d vid=%d\n",
			icsid, irdi, ivid);
		close(mfd);
		return 1;
	}

	int needed[5] = { isen, iphy, icsid, irdi, ivid };
	for (int i = 0; i < 5; i++) {
		int idx = needed[i];
		ents[idx].fd = open_by_devnum(ents[idx].desc.dev.major,
					      ents[idx].desc.dev.minor, O_RDWR);
		if (ents[idx].fd < 0) {
			fprintf(stderr, "camss-aginx-cam-shot: failed to open %s (%u:%u): %s\n",
				ents[idx].desc.name, ents[idx].desc.dev.major,
				ents[idx].desc.dev.minor, strerror(errno));
			for (int j = 0; j < i; j++)
				if (ents[needed[j]].fd >= 0) close(ents[needed[j]].fd);
			close(mfd);
			return 1;
		}
	}

	for (int i = 0; i < nent; i++) {
		if (strncmp(ents[i].desc.name, "msm_csiphy", 10) == 0)
			setup_link(mfd, ents[i].desc.id, 1, ents[icsid].desc.id, 0, 0);
	}
	if (setup_link(mfd, ents[iphy].desc.id, 1, ents[icsid].desc.id, 0, 1) < 0 ||
	    setup_link(mfd, ents[icsid].desc.id, 1, ents[irdi].desc.id, 0, 1) < 0) {
		fprintf(stderr, "camss-aginx-cam-shot: setup_link failed: %s\n", strerror(errno));
		goto fail_close;
	}

	struct v4l2_mbus_framefmt mf;
	if (get_fmt(ents[isen].fd, 0, &mf) < 0)
		goto fail_close;
	if (set_fmt(ents[isen].fd, 0, mf.code, mf.width, mf.height) < 0 ||
	    set_fmt(ents[iphy].fd, 0, mf.code, mf.width, mf.height) < 0 ||
	    set_fmt(ents[iphy].fd, 1, mf.code, mf.width, mf.height) < 0 ||
	    set_fmt(ents[icsid].fd, 0, mf.code, mf.width, mf.height) < 0 ||
	    set_fmt(ents[icsid].fd, 1, mf.code, mf.width, mf.height) < 0 ||
	    set_fmt(ents[irdi].fd, 0, mf.code, mf.width, mf.height) < 0 ||
	    set_fmt(ents[irdi].fd, 1, mf.code, mf.width, mf.height) < 0) {
		goto fail_close;
	}

	int cfa = mbus_to_cfa(mf.code);
	uint32_t pixfmt = mbus_to_pix(mf.code);
	int vfd = ents[ivid].fd;
	int sfd = ents[isen].fd;

	/* Honor hardware sensor mounting rotation from Linux V4L2_CID_CAMERA_SENSOR_ROTATION
	 * (0x009a0923) so phones with 270° sensors (e.g. Xiaomi Mi 8 IMX363) render upright
	 * even when generic callers pass `--rot 90`. */
	{
		struct v4l2_control rc;
		memset(&rc, 0, sizeof(rc));
		rc.id = 0x009a0923; /* V4L2_CID_CAMERA_SENSOR_ROTATION */
		if (xioctl(sfd, VIDIOC_G_CTRL, &rc) == 0 &&
		    (rc.value == 0 || rc.value == 90 || rc.value == 180 || rc.value == 270)) {
			rot = rc.value;
		}
	}

	struct v4l2_capability cap;
	memset(&cap, 0, sizeof(cap));
	if (xioctl(vfd, VIDIOC_QUERYCAP, &cap) < 0)
		goto fail_close;
	uint32_t caps = (cap.capabilities & V4L2_CAP_DEVICE_CAPS) ? cap.device_caps : cap.capabilities;
	int mplane = !!(caps & V4L2_CAP_VIDEO_CAPTURE_MPLANE);
	uint32_t btype = mplane ? V4L2_BUF_TYPE_VIDEO_CAPTURE_MPLANE : V4L2_BUF_TYPE_VIDEO_CAPTURE;

	struct v4l2_format vfmt;
	memset(&vfmt, 0, sizeof(vfmt));
	vfmt.type = btype;
	if (mplane) {
		vfmt.fmt.pix_mp.width = mf.width;
		vfmt.fmt.pix_mp.height = mf.height;
		vfmt.fmt.pix_mp.pixelformat = pixfmt;
		vfmt.fmt.pix_mp.field = V4L2_FIELD_NONE;
		vfmt.fmt.pix_mp.num_planes = 1;
	} else {
		vfmt.fmt.pix.width = mf.width;
		vfmt.fmt.pix.height = mf.height;
		vfmt.fmt.pix.pixelformat = pixfmt;
		vfmt.fmt.pix.field = V4L2_FIELD_NONE;
	}
	if (xioctl(vfd, VIDIOC_S_FMT, &vfmt) < 0)
		goto fail_close;
	int stride = mplane ? (int)vfmt.fmt.pix_mp.plane_fmt[0].bytesperline
			    : (int)vfmt.fmt.pix.bytesperline;
	if (stride <= 0)
		stride = (int)((mf.width / 4) * 5);

	struct v4l2_requestbuffers req;
	memset(&req, 0, sizeof(req));
	req.count = 3;
	req.type = btype;
	req.memory = V4L2_MEMORY_MMAP;
	if (xioctl(vfd, VIDIOC_REQBUFS, &req) < 0 || req.count == 0)
		goto fail_close;

	void *maps[4] = { 0 };
	size_t map_lens[4] = { 0 };
	unsigned nbuf = req.count < 4 ? req.count : 4;
	for (unsigned i = 0; i < nbuf; i++) {
		struct v4l2_buffer b;
		struct v4l2_plane p[VIDEO_MAX_PLANES];
		memset(&b, 0, sizeof(b));
		memset(p, 0, sizeof(p));
		b.type = btype;
		b.memory = V4L2_MEMORY_MMAP;
		b.index = i;
		if (mplane) {
			b.length = 1;
			b.m.planes = p;
		}
		if (xioctl(vfd, VIDIOC_QUERYBUF, &b) < 0)
			goto fail_unmap;
		size_t len = mplane ? p[0].length : b.length;
		off_t off = mplane ? p[0].m.mem_offset : b.m.offset;
		maps[i] = mmap(NULL, len, PROT_READ | PROT_WRITE, MAP_SHARED, vfd, off);
		if (maps[i] == MAP_FAILED) {
			maps[i] = NULL;
			goto fail_unmap;
		}
		map_lens[i] = len;
		if (xioctl(vfd, VIDIOC_QBUF, &b) < 0)
			goto fail_unmap;
	}

	/* Probe exposure & gain controls: prefer longer exposure over noisy gain! */
	int gmin = 0, gmax = 480, gdef = 0;
	int emin = 4, emax = 3600, edef = 1000;
	int dmin = 0, dmax = 4096, ddef = 1024;
	int has_g = (query_ctrl(sfd, V4L2_CID_ANALOGUE_GAIN, &gmin, &gmax, &gdef) == 0);
	int has_e = (query_ctrl(sfd, V4L2_CID_EXPOSURE, &emin, &emax, &edef) == 0);
	int has_d = (query_ctrl(sfd, V4L2_CID_DIGITAL_GAIN, &dmin, &dmax, &ddef) == 0);
	int exp_cap = emax > 3600 ? 3600 : emax;
	/* Keep analog gain capped at ~6x (426/512) max to avoid extreme snowstorm */
	int gain_cap = (gmax > 426 && gmax <= 510) ? 426 : gmax;
	int cur_e = (emin < 800 && 800 < exp_cap) ? 800 : (exp_cap / 3);
	int cur_g = 0;
	int cur_d = 1024; /* Never apply noisy sensor digital gain */
	if (has_e) set_ctrl(sfd, V4L2_CID_EXPOSURE, cur_e);
	if (has_g) set_ctrl(sfd, V4L2_CID_ANALOGUE_GAIN, cur_g);
	if (has_d) set_ctrl(sfd, V4L2_CID_DIGITAL_GAIN, cur_d);

	/* Open hardware VCM focus actuator (AK737x @ i2c-<bus> 0x0c) if available */
	struct vcm_motor vcm;
	vcm_open(&vcm, parse_i2c_bus(ents[isen].desc.name), vaf_gpio, quiet);

	if (xioctl(vfd, VIDIOC_STREAMON, &btype) < 0) {
		fprintf(stderr, "camss-aginx-cam-shot: STREAMON failed: %s\n", strerror(errno));
		vcm_close(&vcm);
		goto fail_unmap;
	}
	if (!quiet)
		fprintf(stderr, "camss-aginx-cam-shot: streaming %s (%ux%u cfa=%d rot=%d vcm=%d)\n",
			ents[isen].desc.name, mf.width, mf.height, cfa, rot, vcm.active);

	struct af_ctrl af;
	memset(&af, 0, sizeof(af));
	if (!vcm.active)
		write_af_state(af_state, "fixed");

	int long_half = (int)((mf.width > mf.height ? mf.width : mf.height) / 2);
	int prev_step = 1;
	if (preview_h > 0 && long_half > preview_h) {
		prev_step = (long_half + preview_h / 2) / preview_h;
		if (prev_step < 1) prev_step = 1;
		if (prev_step > 6) prev_step = 6;
	}

	double ct_state = 4500.0;
	int ct_primed = 0;
	uint64_t last_jpg_ms = 0;
	unsigned frame_no = 0;
	int af_initial_started = 0;

	while (!g_stop) {
		struct pollfd pfd = { .fd = vfd, .events = POLLIN };
		int pr = poll(&pfd, 1, 2000);
		if (pr < 0) {
			if (errno == EINTR)
				continue;
			break;
		}
		if (pr == 0)
			continue;

		struct v4l2_buffer b;
		struct v4l2_plane p[VIDEO_MAX_PLANES];
		memset(&b, 0, sizeof(b));
		memset(p, 0, sizeof(p));
		b.type = btype;
		b.memory = V4L2_MEMORY_MMAP;
		if (mplane) {
			b.length = 1;
			b.m.planes = p;
		}
		if (xioctl(vfd, VIDIOC_DQBUF, &b) < 0) {
			if (errno == EAGAIN || errno == EINTR)
				continue;
			break;
		}
		const uint8_t *raw = (const uint8_t *)maps[b.index];
		frame_no++;

		/* Tap-to-focus via SIGUSR1 */
		if (g_want_focus) {
			g_want_focus = 0;
			double sx = 0.5, sy = 0.5;
			read_af_roi(af_roi, rot, mirror, &sx, &sy);
			af_start_sweep(&af, &vcm, af_state, sx, sy);
		}

		/* Kick initial startup AF sweep once AEC settles (~frame 6) */
		if (!af_initial_started && af_scan && vcm.active && frame_no >= 6) {
			af_initial_started = 1;
			af_start_sweep(&af, &vcm, af_state, 0.5, 0.5);
		}

		int af_sweeping = (af.phase == AF_COARSE || af.phase == AF_FINE);

		/* Smooth closed-loop AEC (paused during AF sweep so contrast isn't confused with luma) */
		if (aec && !af_sweeping && (frame_no <= 6 || (frame_no % 3) == 0)) {
			int m = measure_mean8(raw, (int)mf.width, (int)mf.height, stride);
			if (m < 40 || m > 60) {
				double ratio = (m < 4) ? 2.5 : (50.0 / (double)m);
				if (ratio > 2.2) ratio = 2.2;
				if (ratio < 0.35) ratio = 0.35;
				double damp = (frame_no <= 5) ? 0.80 : 0.40;
				double factor = 1.0 + (ratio - 1.0) * damp;

				double g_mult = (gmax <= 510 && cur_g < 508)
					? (512.0 / (512.0 - (double)cur_g))
					: (1.0 + (double)cur_g / 64.0);
				double total = (double)(cur_e > 4 ? cur_e : 4) * g_mult;
				double target_total = total * factor;
				int new_e = (int)(target_total + 0.5);
				int new_g = 0;
				if (new_e < emin) new_e = emin;
				if (new_e > exp_cap) {
					double rem = target_total / (double)exp_cap;
					new_e = exp_cap;
					if (gmax <= 510)
						new_g = (int)(512.0 * (1.0 - 1.0 / rem) + 0.5);
					else
						new_g = (int)((rem - 1.0) * 64.0 + 0.5);
					if (new_g < gmin) new_g = gmin;
					if (new_g > gain_cap) new_g = gain_cap;
				}
				if (has_e && new_e != cur_e) {
					set_ctrl(sfd, V4L2_CID_EXPOSURE, new_e);
					cur_e = new_e;
				}
				if (has_g && new_g != cur_g) {
					set_ctrl(sfd, V4L2_CID_ANALOGUE_GAIN, new_g);
					cur_g = new_g;
				}
			}
		}

		/* Step hardware AF state machine (runs every frame during sweep, every 5 frames when locked) */
		if (vcm.active && (af_sweeping || (af.phase == AF_LOCKED && (frame_no % 5) == 0))) {
			af_step(&af, &vcm, af_state, raw, (int)mf.width, (int)mf.height,
				stride, cfa, quiet);
		}

		/* Gain-adaptive luma denoise threshold: gentle in bright light, stronger in dim light */
		int luma_nr_prev = (cur_g > 250) ? 14 : (cur_g > 100 ? 10 : 6);
		int luma_nr_cap  = (cur_g > 250) ? 20 : (cur_g > 100 ? 14 : 9);

		/* High-res still capture via SIGUSR2 (or one-shot mode after AF locks / frame 10) */
		int do_hq = 0;
		if (g_want_capture && capture_out) {
			g_want_capture = 0;
			do_hq = 1;
		} else if (!forever && ((vcm.active && af_scan && af.phase == AF_LOCKED) ||
					((!vcm.active || !af_scan) && frame_no >= 8) ||
					frame_no >= 60)) {
			do_hq = 1;
		}

		if (do_hq) {
			int hw = 0, hh = 0;
			/* 2016x1512 -> rotated 1512x2016 clean super-pixel + 5x5 chroma + bilateral luma NR */
			uint8_t *rgb = debayer_clean(raw, (int)mf.width, (int)mf.height,
						     stride, cfa, 1, rot, mirror, 16,
						     &ct_state, &ct_primed, luma_nr_cap, 2, &hw, &hh);
			if (rgb) {
				const char *dest = capture_out ? capture_out : jpeg_out;
				encode_and_write_jpg(dest, rgb, hw, hh, 91);
				free(rgb);
			}
			if (!forever) {
				xioctl(vfd, VIDIOC_QBUF, &b);
				break;
			}
		}

		uint64_t t = now_ms();
		int due_preview = (frame_no >= 2) &&
				  (last_jpg_ms == 0 || (int)(t - last_jpg_ms) >= jpeg_every_ms);
		if (forever && due_preview) {
			int pw = 0, ph = 0;
			uint8_t *rgb = debayer_clean(raw, (int)mf.width, (int)mf.height,
						     stride, cfa, prev_step, rot, mirror, 16,
						     &ct_state, &ct_primed, luma_nr_prev, 1, &pw, &ph);
			if (rgb) {
				if (raw_out)
					write_rgw1_raw(raw_out, rgb, pw, ph);
				if (jpeg_out)
					encode_and_write_jpg(jpeg_out, rgb, pw, ph, 82);
				free(rgb);
				last_jpg_ms = t;
			}
		}

		if (xioctl(vfd, VIDIOC_QBUF, &b) < 0)
			break;
	}

	xioctl(vfd, VIDIOC_STREAMOFF, &btype);
	vcm_close(&vcm);
fail_unmap:
	for (unsigned i = 0; i < nbuf; i++)
		if (maps[i])
			munmap(maps[i], map_lens[i]);
fail_close:
	for (int i = 0; i < 5; i++)
		if (ents[needed[i]].fd >= 0)
			close(ents[needed[i]].fd);
	close(mfd);
	return 0;
}
