/* Minimal Bionic stub for headless Android Vulkan binaries on zero-Android baize Linux.
 * Prevents real /system_a/system/lib64/libandroid.so from dragging in libandroid_runtime /
 * libstagefright / Binder constructors when only ANativeWindow_setBuffersGeometry is linked. */
int ANativeWindow_setBuffersGeometry(void *window, int width, int height, int format) {
    (void)window; (void)width; (void)height; (void)format;
    return -38; /* -ENOSYS */
}
