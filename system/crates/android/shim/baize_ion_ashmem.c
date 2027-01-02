/*
 * libbaize_ion_ashmem.so — Minimal zero-libc ARM64 LD_PRELOAD shim for Android
 * `vendor.gralloc-2-0` under Qualcomm Adreno KGSL Turnip (M3 hardware GPU).
 *
 * Waydroid's `gralloc.default.so` allocates graphic buffers via `ashmem_create_region()`,
 * which returns an ashmem FD that Qualcomm KGSL (`IOCTL_KGSL_GPUOBJ_IMPORT`) rejects.
 * Intercepting `ashmem_create_region()` in `android.hardware.graphics.allocator@2.0-service`
 * allocates equivalent page-aligned cached DMA-BUF FDs from `/dev/ion` (system heap, type 0),
 * satisfying BOTH CPU `mmap` (`GraphicBufferMapper::lock`) AND Adreno KGSL GPU import.
 *
 * Build (aarch64-linux-android / bare-metal ELF shared library, zero libc deps):
 *   clang --target=aarch64-linux-android29 -shared -fPIC -nostdlib -O2 \
 *     -Wl,-soname,libbaize_ion_ashmem.so -o libbaize_ion_ashmem.so baize_ion_ashmem.c
 */

#include <stddef.h>
#include <stdint.h>

#define SYS_openat 56
#define SYS_close  57
#define SYS_ioctl  29
#define AT_FDCWD   (-100)
#define O_RDONLY   0
#define O_CLOEXEC  02000000

struct ion_heap_data {
    char name[32];
    uint32_t type;
    uint32_t heap_id;
    uint32_t reserved0;
    uint32_t reserved1;
    uint32_t reserved2;
};

struct ion_heap_query {
    uint32_t cnt;
    uint32_t reserved0;
    uint64_t heaps;
    uint32_t reserved1;
    uint32_t reserved2;
};

struct ion_allocation_data {
    uint64_t len;
    uint32_t heap_id_mask;
    uint32_t flags;
    uint32_t fd;
    uint32_t unused;
};

/* _IOWR('I', 0, 24) */
#define ION_IOC_ALLOC      0xC0184900UL
/* _IOWR('I', 8, 24) */
#define ION_IOC_HEAP_QUERY 0xC0184908UL
#define ION_FLAG_CACHED    1U

static inline long sys3(long n, long a0, long a1, long a2) {
    register long x8 __asm__("x8") = n;
    register long x0 __asm__("x0") = a0;
    register long x1 __asm__("x1") = a1;
    register long x2 __asm__("x2") = a2;
    __asm__ volatile("svc #0" : "+r"(x0) : "r"(x8), "r"(x1), "r"(x2) : "memory");
    return x0;
}

static inline long sys4(long n, long a0, long a1, long a2, long a3) {
    register long x8 __asm__("x8") = n;
    register long x0 __asm__("x0") = a0;
    register long x1 __asm__("x1") = a1;
    register long x2 __asm__("x2") = a2;
    register long x3 __asm__("x3") = a3;
    __asm__ volatile("svc #0" : "+r"(x0) : "r"(x8), "r"(x1), "r"(x2), "r"(x3) : "memory");
    return x0;
}

static int g_ion_fd = -1;
static uint32_t g_sys_heap_mask = 0;
static volatile int g_ion_init_state = 0; /* 0 = uninit, 1 = initializing, 2 = ready */

static int ensure_ion(void) {
    if (__atomic_load_n(&g_ion_init_state, __ATOMIC_ACQUIRE) == 2) {
        return 0;
    }
    int expected = 0;
    if (!__atomic_compare_exchange_n(
            &g_ion_init_state, &expected, 1, 0, __ATOMIC_ACQ_REL, __ATOMIC_ACQUIRE)) {
        while (__atomic_load_n(&g_ion_init_state, __ATOMIC_ACQUIRE) == 1) {
            __asm__ volatile("yield" ::: "memory");
        }
        return __atomic_load_n(&g_ion_init_state, __ATOMIC_ACQUIRE) == 2 ? 0 : -1;
    }

    static const char path[] = "/dev/ion";
    long fd = sys4(SYS_openat, AT_FDCWD, (long)path, O_RDONLY | O_CLOEXEC, 0);
    if (fd < 0) {
        __atomic_store_n(&g_ion_init_state, 0, __ATOMIC_RELEASE);
        return -1;
    }

    struct ion_heap_query q = {0};
    if (sys3(SYS_ioctl, fd, (long)ION_IOC_HEAP_QUERY, (long)&q) < 0 || q.cnt == 0) {
        sys3(SYS_close, fd, 0, 0);
        __atomic_store_n(&g_ion_init_state, 0, __ATOMIC_RELEASE);
        return -1;
    }
    struct ion_heap_data heaps[32];
    for (size_t i = 0; i < sizeof(heaps); i++) ((unsigned char *)heaps)[i] = 0;
    if (q.cnt > 32) q.cnt = 32;
    q.heaps = (uint64_t)(uintptr_t)heaps;
    if (sys3(SYS_ioctl, fd, (long)ION_IOC_HEAP_QUERY, (long)&q) < 0) {
        sys3(SYS_close, fd, 0, 0);
        __atomic_store_n(&g_ion_init_state, 0, __ATOMIC_RELEASE);
        return -1;
    }
    uint32_t mask = 0;
    for (uint32_t i = 0; i < q.cnt; i++) {
        if (heaps[i].type == 0 && heaps[i].heap_id < 32U) {
            mask = 1U << heaps[i].heap_id;
            break;
        }
    }
    if (mask == 0) {
        sys3(SYS_close, fd, 0, 0);
        __atomic_store_n(&g_ion_init_state, 0, __ATOMIC_RELEASE);
        return -1;
    }
    g_ion_fd = (int)fd;
    g_sys_heap_mask = mask;
    __atomic_store_n(&g_ion_init_state, 2, __ATOMIC_RELEASE);
    return 0;
}

__attribute__((visibility("default")))
int ashmem_create_region(const char *name, size_t size) {
    (void)name;
    if (size == 0) size = 4096;
    if (size > ((size_t)-1) - 4095UL) return -1;
    size_t aligned = (size + 4095UL) & ~4095UL;
    if (ensure_ion() < 0) return -1;
    struct ion_allocation_data a = {0};
    a.len = (uint64_t)aligned;
    a.heap_id_mask = g_sys_heap_mask;
    a.flags = ION_FLAG_CACHED;
    if (sys3(SYS_ioctl, g_ion_fd, (long)ION_IOC_ALLOC, (long)&a) < 0) {
        return -1;
    }
    return (int)a.fd;
}
