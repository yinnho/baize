/* Zero-dependency Bionic-layout property + sphal + RFC 1035 UDP DNS shim
 * for Pixel 5 (redfin / lito / Adreno 620) on zero-Android baize Linux.
 *
 * 1. Exact AOSP prop_info layout: { uint32 serial = (len<<24)|2; char value[92]; char name[64]; }.
 * 2. LIBC_O-versioned __system_property_read_callback + LIBC-versioned __system_property_*.
 * 3. android_load_sphal_library loader bridging /vendor/lib64/ for stock libvulkan.so.
 * 4. Pure-stack, lock-free, syscall-only /etc/hosts + /etc/resolv.conf RFC 1035 UDP DNS
 *    resolver for getaddrinfo(), delegating final addrinfo allocation to Bionic's own
 *    getaddrinfo(ip, service, AI_NUMERICHOST) — never touches Bionic's netd/res_cache
 *    (_resolv_set_nameservers_for_net), which corrupts memory under concurrent threads
 *    without Android netd.
 */
#include <stddef.h>
#include <stdint.h>

extern void *dlopen(const char *filename, int flag);
extern void *dlsym(void *handle, const char *symbol);

typedef struct {
    uint32_t serial;
    char value[92];
    char name[64];
} BionicPropInfo;

#define PROP(k, v) { ((uint32_t)(sizeof(v) - 1) << 24) | 2u, v, k }

static const BionicPropInfo PROPS[] = {
    PROP("ro.hardware.vulkan", "adreno"),
    PROP("ro.hardware.egl", "adreno"),
    PROP("ro.board.platform", "lito"),
    PROP("ro.hardware", "redfin"),
    PROP("ro.product.board", "redfin"),
    PROP("ro.build.version.sdk", "34"),
    PROP("ro.build.version.release", "14"),
    PROP("ro.vndk.version", "34"),
    { 0, "", "" }
};

static int my_strcmp(const char *a, const char *b) {
    if (!a || !b) return 1;
    while (*a && *a == *b) { a++; b++; }
    return (unsigned char)*a - (unsigned char)*b;
}

static char to_lower(char c) {
    return (c >= 'A' && c <= 'Z') ? (char)(c + ('a' - 'A')) : c;
}

static int my_strcasecmp(const char *a, const char *b) {
    if (!a || !b) return 1;
    while (*a && to_lower(*a) == to_lower(*b)) { a++; b++; }
    return (unsigned char)to_lower(*a) - (unsigned char)to_lower(*b);
}

static int copy_str(char *dst, const char *src) {
    int n = 0;
    if (!dst || !src) return 0;
    while (src[n] && n < 90) { dst[n] = src[n]; n++; }
    dst[n] = '\0';
    return n;
}

static const BionicPropInfo *find_entry(const char *name) {
    if (!name) return NULL;
    for (int i = 0; PROPS[i].name[0] != '\0'; i++) {
        if (my_strcmp(name, PROPS[i].name) == 0) return &PROPS[i];
    }
    return NULL;
}

int __system_property_get(const char *name, char *value) {
    const BionicPropInfo *e = find_entry(name);
    if (e) return copy_str(value, e->value);
    if (value) value[0] = '\0';
    return 0;
}

const void *__system_property_find(const char *name) {
    return (const void *)find_entry(name);
}

int __system_property_read(const void *pi, char *name, char *value) {
    const BionicPropInfo *e = (const BionicPropInfo *)pi;
    if (!e) return 0;
    if (name) copy_str(name, e->name);
    return copy_str(value, e->value);
}

void __system_property_read_callback(
    const void *pi,
    void (*callback)(void *cookie, const char *name, const char *value, uint32_t serial),
    void *cookie
) {
    const BionicPropInfo *e = (const BionicPropInfo *)pi;
    if (e && callback) {
        callback(cookie, e->name, e->value, e->serial);
    }
}

int property_get(const char *key, char *value, const char *default_value) {
    const BionicPropInfo *e = find_entry(key);
    if (e) return copy_str(value, e->value);
    if (default_value) return copy_str(value, default_value);
    if (value) value[0] = '\0';
    return 0;
}

int property_get_bool(const char *key, int default_value) {
    (void)key;
    return default_value;
}

void *android_load_sphal_library(const char *name, int flag) {
    if (!name) return NULL;
    char buf[256];
    const char *prefix = "/vendor/lib64/";
    int i = 0, j = 0;
    if (name[0] != '/') {
        while (prefix[i] && i < 200) { buf[i] = prefix[i]; i++; }
    }
    while (name[j] && i < 254) { buf[i++] = name[j++]; }
    buf[i] = '\0';
    void *h = dlopen(buf, flag);
    if (h) return h;
    return dlopen(name, flag);
}

/* --- Pure-stack, lock-free, syscall-only RFC 1035 UDP DNS resolver --- */

static long sys6(long n, long a0, long a1, long a2, long a3, long a4, long a5) {
    register long x8 __asm__("x8") = n;
    register long x0 __asm__("x0") = a0;
    register long x1 __asm__("x1") = a1;
    register long x2 __asm__("x2") = a2;
    register long x3 __asm__("x3") = a3;
    register long x4 __asm__("x4") = a4;
    register long x5 __asm__("x5") = a5;
    __asm__ volatile("svc #0"
                     : "+r"(x0)
                     : "r"(x1), "r"(x2), "r"(x3), "r"(x4), "r"(x5), "r"(x8)
                     : "memory", "cc");
    return x0;
}

static int read_small_file(const char *path, char *out, int cap) {
    /* AArch64 Linux: openat=56, read=63, close=57, AT_FDCWD=-100 */
    long fd = sys6(56, -100, (long)path, 0, 0, 0, 0);
    if (fd < 0) return -1;
    int total = 0;
    while (total < cap - 1) {
        long r = sys6(63, fd, (long)(out + total), cap - 1 - total, 0, 0, 0);
        if (r <= 0) break;
        total += (int)r;
    }
    sys6(57, fd, 0, 0, 0, 0, 0);
    out[total] = '\0';
    return total;
}

static int parse_ipv4(const char *s, uint8_t out[4]) {
    if (!s || !*s) return 0;
    int part = 0;
    const char *p = s;
    while (part < 4) {
        if (*p < '0' || *p > '9') return 0;
        int val = 0;
        int digits = 0;
        while (*p >= '0' && *p <= '9') {
            val = val * 10 + (*p - '0');
            if (val > 255) return 0;
            p++;
            digits++;
        }
        if (digits == 0) return 0;
        out[part++] = (uint8_t)val;
        if (part < 4) {
            if (*p != '.') return 0;
            p++;
        }
    }
    return *p == '\0';
}

static void format_ipv4(const uint8_t ip[4], char out[20]) {
    int pos = 0;
    for (int i = 0; i < 4; i++) {
        uint8_t v = ip[i];
        if (v >= 100) { out[pos++] = (char)('0' + v / 100); v %= 100; out[pos++] = (char)('0' + v / 10); v %= 10; }
        else if (v >= 10) { out[pos++] = (char)('0' + v / 10); v %= 10; }
        out[pos++] = (char)('0' + v);
        if (i < 3) out[pos++] = '.';
    }
    out[pos] = '\0';
}

static int is_numeric_host(const char *s) {
    uint8_t tmp[4];
    if (parse_ipv4(s, tmp)) return 1;
    for (const char *p = s; *p; p++) {
        if (*p == ':') return 1; /* IPv6 literal */
    }
    return 0;
}

static int is_ws(char c) {
    return c == ' ' || c == '\t' || c == '\r' || c == '\n';
}

static int lookup_etc_hosts(const char *node, uint8_t out_ip[4]) {
    char buf[4096];
    int len = read_small_file("/etc/hosts", buf, (int)sizeof(buf));
    if (len <= 0) return 0;
    int pos = 0;
    while (pos < len) {
        int line_start = pos;
        while (pos < len && buf[pos] != '\n') pos++;
        int line_end = pos;
        if (pos < len && buf[pos] == '\n') pos++;

        int p = line_start;
        while (p < line_end && (buf[p] == ' ' || buf[p] == '\t')) p++;
        if (p >= line_end || buf[p] == '#') continue;

        /* First token: IP */
        int ip_s = p;
        while (p < line_end && !is_ws(buf[p]) && buf[p] != '#') p++;
        int ip_len = p - ip_s;
        if (ip_len <= 0 || ip_len >= 32) continue;
        char ip_tok[32];
        for (int i = 0; i < ip_len; i++) ip_tok[i] = buf[ip_s + i];
        ip_tok[ip_len] = '\0';
        uint8_t ip[4];
        if (!parse_ipv4(ip_tok, ip)) continue;

        /* Remaining tokens: hostnames */
        while (p < line_end) {
            while (p < line_end && (buf[p] == ' ' || buf[p] == '\t')) p++;
            if (p >= line_end || buf[p] == '#' || buf[p] == '\r') break;
            int h_s = p;
            while (p < line_end && !is_ws(buf[p]) && buf[p] != '#') p++;
            int h_len = p - h_s;
            if (h_len > 0 && h_len < 256) {
                char h_tok[256];
                for (int i = 0; i < h_len; i++) h_tok[i] = buf[h_s + i];
                h_tok[h_len] = '\0';
                if (my_strcasecmp(h_tok, node) == 0) {
                    for (int k = 0; k < 4; k++) out_ip[k] = ip[k];
                    return 1;
                }
            }
        }
    }
    return 0;
}

static int read_nameservers(uint8_t ns[4][4]) {
    char buf[1024];
    int len = read_small_file("/etc/resolv.conf", buf, (int)sizeof(buf));
    int count = 0;
    int pos = 0;
    while (pos < len && count < 4) {
        while (pos < len && (buf[pos] == ' ' || buf[pos] == '\t')) pos++;
        int line_start = pos;
        while (pos < len && buf[pos] != '\n') pos++;
        int line_end = pos;
        if (pos < len && buf[pos] == '\n') pos++;

        const char *kw = "nameserver";
        int k = 0;
        while (kw[k] && line_start + k < line_end && buf[line_start + k] == kw[k]) k++;
        if (kw[k] != '\0') continue;
        int p = line_start + k;
        if (p >= line_end || (buf[p] != ' ' && buf[p] != '\t')) continue;
        while (p < line_end && (buf[p] == ' ' || buf[p] == '\t')) p++;
        int ts = p;
        while (p < line_end && !is_ws(buf[p]) && buf[p] != '#') p++;
        int tl = p - ts;
        if (tl <= 0 || tl >= 32) continue;

        char tok[32];
        for (int i = 0; i < tl; i++) tok[i] = buf[ts + i];
        tok[tl] = '\0';
        uint8_t ip[4];
        if (!parse_ipv4(tok, ip)) continue;

        int dup = 0;
        for (int j = 0; j < count; j++) {
            if (ns[j][0] == ip[0] && ns[j][1] == ip[1] && ns[j][2] == ip[2] && ns[j][3] == ip[3]) {
                dup = 1;
                break;
            }
        }
        if (!dup) {
            for (int j = 0; j < 4; j++) ns[count][j] = ip[j];
            count++;
        }
    }
    if (count == 0) {
        ns[0][0] = 223; ns[0][1] = 5;   ns[0][2] = 5;   ns[0][3] = 5;
        ns[1][0] = 114; ns[1][1] = 114; ns[1][2] = 114; ns[1][3] = 114;
        count = 2;
    }
    return count;
}

static int dns_skip_name(const uint8_t *pkt, int plen, int off) {
    int jumps = 0;
    while (off < plen && jumps < 64) {
        uint8_t c = pkt[off];
        if (c == 0) return off + 1;
        if ((c & 0xc0) == 0xc0) {
            if (off + 1 >= plen) return -1;
            return off + 2;
        }
        if ((c & 0xc0) != 0) return -1;
        off += 1 + c;
        jumps++;
    }
    return -1;
}

static volatile uint32_t g_txid_seq = 0x425a;

static int dns_query_a(const char *host, uint8_t ips[4][4]) {
    uint8_t q[512];
    uint32_t seq = __sync_fetch_and_add(&g_txid_seq, 1);
    uint64_t ts[2] = { 0, 0 };
    sys6(113 /* clock_gettime */, 1 /* CLOCK_MONOTONIC */, (long)ts, 0, 0, 0, 0);
    uint16_t txid = (uint16_t)((seq ^ (uint32_t)ts[1] ^ (uint32_t)((uintptr_t)q >> 4)) & 0xffffu);
    if (txid == 0) txid = 1;

    q[0] = (uint8_t)(txid >> 8);
    q[1] = (uint8_t)(txid & 0xff);
    q[2] = 0x01; q[3] = 0x00; /* standard query, RD=1 */
    q[4] = 0x00; q[5] = 0x01; /* QDCOUNT=1 */
    q[6] = 0x00; q[7] = 0x00; /* ANCOUNT=0 */
    q[8] = 0x00; q[9] = 0x00; /* NSCOUNT=0 */
    q[10] = 0x00; q[11] = 0x00; /* ARCOUNT=0 */

    int qlen = 12;
    const char *p = host;
    while (*p) {
        const char *dot = p;
        while (*dot && *dot != '.') dot++;
        int llen = (int)(dot - p);
        if (llen == 0) {
            if (*dot == '.' && dot[1] == '\0') break; /* trailing dot */
            return 0;
        }
        if (llen > 63 || qlen + 1 + llen + 6 > (int)sizeof(q)) return 0;
        q[qlen++] = (uint8_t)llen;
        for (int i = 0; i < llen; i++) q[qlen++] = (uint8_t)p[i];
        p = (*dot == '.') ? (dot + 1) : dot;
    }
    q[qlen++] = 0x00; /* root */
    q[qlen++] = 0x00; q[qlen++] = 0x01; /* QTYPE = A */
    q[qlen++] = 0x00; q[qlen++] = 0x01; /* QCLASS = IN */

    uint8_t ns[4][4];
    int n_ns = read_nameservers(ns);

    for (int attempt = 0; attempt < 2; attempt++) {
        for (int s = 0; s < n_ns; s++) {
            /* socket(AF_INET=2, SOCK_DGRAM=2 | SOCK_CLOEXEC=0x80000, 0) */
            long fd = sys6(198, 2, 2 | 0x80000, 0, 0, 0, 0);
            if (fd < 0) continue;

            struct { long tv_sec; long tv_usec; } tv;
            tv.tv_sec = 1;
            tv.tv_usec = 500000;
            /* setsockopt(fd, SOL_SOCKET=1, SO_RCVTIMEO=20, &tv, 16) */
            sys6(208, fd, 1, 20, (long)&tv, (long)sizeof(tv), 0);

            struct {
                uint16_t family;
                uint16_t port;
                uint8_t addr[4];
                uint8_t pad[8];
            } sa;
            sa.family = 2; /* AF_INET */
            sa.port = 0x3500; /* htons(53) on little-endian AArch64 */
            sa.addr[0] = ns[s][0]; sa.addr[1] = ns[s][1];
            sa.addr[2] = ns[s][2]; sa.addr[3] = ns[s][3];
            for (int k = 0; k < 8; k++) sa.pad[k] = 0;

            long sent = sys6(206 /* sendto */, fd, (long)q, qlen, 0, (long)&sa, (long)sizeof(sa));
            if (sent != qlen) {
                sys6(57, fd, 0, 0, 0, 0, 0);
                continue;
            }

            uint8_t r[512];
            long rlen = sys6(207 /* recvfrom */, fd, (long)r, (long)sizeof(r), 0, 0, 0);
            sys6(57 /* close */, fd, 0, 0, 0, 0, 0);

            if (rlen < 12) continue;
            uint16_t r_txid = (uint16_t)(((uint16_t)r[0] << 8) | r[1]);
            if (r_txid != txid || (r[2] & 0x80) == 0) continue;
            uint8_t rcode = r[3] & 0x0f;
            if (rcode == 3) return 0; /* NXDOMAIN */
            if (rcode != 0) continue;

            int qd = ((int)r[4] << 8) | r[5];
            int an = ((int)r[6] << 8) | r[7];
            int off = 12;
            int ok = 1;
            for (int i = 0; i < qd; i++) {
                off = dns_skip_name(r, (int)rlen, off);
                if (off < 0 || off + 4 > (int)rlen) { ok = 0; break; }
                off += 4;
            }
            if (!ok) continue;

            int found = 0;
            for (int i = 0; i < an && found < 4; i++) {
                off = dns_skip_name(r, (int)rlen, off);
                if (off < 0 || off + 10 > (int)rlen) break;
                int rtype = ((int)r[off] << 8) | r[off + 1];
                int rclass = ((int)r[off + 2] << 8) | r[off + 3];
                int rdlen = ((int)r[off + 8] << 8) | r[off + 9];
                off += 10;
                if (off + rdlen > (int)rlen) break;
                if (rtype == 1 && rclass == 1 && rdlen == 4) {
                    for (int k = 0; k < 4; k++) ips[found][k] = r[off + k];
                    found++;
                }
                off += rdlen;
            }
            if (found > 0) return found;
        }
    }
    return 0;
}

/* Exact AArch64 Bionic struct addrinfo layout (verified via freeaddrinfo disassembly):
 * ai_flags(+0), ai_family(+4), ai_socktype(+8), ai_protocol(+12), ai_addrlen(+16),
 * ai_canonname(+24), ai_addr(+32), ai_next(+40). */
struct bionic_addrinfo {
    int ai_flags;
    int ai_family;
    int ai_socktype;
    int ai_protocol;
    uint32_t ai_addrlen;
    uint32_t _pad;
    char *ai_canonname;
    void *ai_addr;
    struct bionic_addrinfo *ai_next;
};

typedef int (*real_getaddrinfo_fn)(const char *, const char *, const void *, void **);
static real_getaddrinfo_fn g_real_gai = NULL;

int getaddrinfo(const char *node, const char *service, const void *hints, void **res);

static void ensure_real_gai(void) {
    if (g_real_gai) return;
    void *h = dlopen("libc.so", 1 /* RTLD_LAZY */);
    real_getaddrinfo_fn fn = h ? (real_getaddrinfo_fn)dlsym(h, "getaddrinfo") : NULL;
    if (!fn || fn == &getaddrinfo) {
        fn = (real_getaddrinfo_fn)dlsym((void *)-1L, "getaddrinfo");
    }
    g_real_gai = fn;
}

__attribute__((constructor))
static void baize_props_init(void) {
    ensure_real_gai();
}

int getaddrinfo(const char *node, const char *service, const void *hints, void **res) {
    ensure_real_gai();
    if (!g_real_gai) return 4 /* EAI_FAIL */;
    const struct bionic_addrinfo *h = (const struct bionic_addrinfo *)hints;

    /* Numeric IPs, NULL node, or AI_NUMERICHOST go straight to Bionic's real getaddrinfo */
    if (!node || !node[0] || (h && (h->ai_flags & 4)) || is_numeric_host(node)) {
        return g_real_gai(node, service, hints, res);
    }

    int req_family = h ? h->ai_family : 0; /* 0=AF_UNSPEC, 2=AF_INET, 10=AF_INET6 */
    uint8_t ips[4][4];
    int n_ips = 0;

    if (my_strcasecmp(node, "localhost") == 0) {
        if (req_family == 10 /* AF_INET6 */) {
            struct bionic_addrinfo nh = { 0 };
            if (h) nh = *h;
            nh.ai_flags |= 4;
            nh.ai_family = 10;
            nh.ai_addrlen = 0;
            nh.ai_canonname = NULL;
            nh.ai_addr = NULL;
            nh.ai_next = NULL;
            return g_real_gai("::1", service, &nh, res);
        }
        ips[0][0] = 127; ips[0][1] = 0; ips[0][2] = 0; ips[0][3] = 1;
        n_ips = 1;
    } else if (req_family == 10 /* AF_INET6 */) {
        return 8 /* EAI_NONAME */;
    } else if (lookup_etc_hosts(node, ips[0])) {
        n_ips = 1;
    } else {
        n_ips = dns_query_a(node, ips);
    }

    if (n_ips <= 0) {
        return 8 /* EAI_NONAME */;
    }

    struct bionic_addrinfo nh = { 0 };
    if (h) {
        nh.ai_flags = h->ai_flags;
        nh.ai_socktype = h->ai_socktype;
        nh.ai_protocol = h->ai_protocol;
    }
    nh.ai_flags = (nh.ai_flags & ~2 /* clear AI_CANONNAME */) | 4 /* AI_NUMERICHOST */;
    nh.ai_family = 2 /* AF_INET */;

    struct bionic_addrinfo *head = NULL;
    struct bionic_addrinfo *tail = NULL;
    for (int i = 0; i < n_ips; i++) {
        char ip_str[20];
        format_ipv4(ips[i], ip_str);
        void *cur_void = NULL;
        int rc = g_real_gai(ip_str, service, &nh, &cur_void);
        if (rc != 0 || !cur_void) continue;
        struct bionic_addrinfo *cur = (struct bionic_addrinfo *)cur_void;
        if (!head) {
            head = cur;
            tail = cur;
        } else {
            tail->ai_next = cur;
        }
        while (tail->ai_next) tail = tail->ai_next;
    }
    if (!head) return 8 /* EAI_NONAME */;
    *res = (void *)head;
    return 0;
}
