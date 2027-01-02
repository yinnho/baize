#!/usr/bin/env bash
# build-baize-android-runtime.sh — Reproducible source build for Baize Minimal Pure-64-Bit
# Android 13 Runtime (`system.img` + `vendor.img`, `arm64-v8a` only, zero 32-bit / zero Mesa3D
# / zero old VNDK 28-30 / zero LineageOS bloat apps, native ION+64x64 gralloc + ALSA FIFO bridge
# + BaizeClip baked directly from source).
#
# Recommended build host: Ubuntu 22.04 LTS x86_64, >= 12 vCPU, >= 64 GB RAM, >= 350 GB NVMe.
#
# Usage:
#   ./system/scripts/build-baize-android-runtime.sh [--workdir /mnt/aosp] [--version 1.0.0] [--jobs N]
set -euo pipefail

WORKDIR="/mnt/aosp"
VERSION="1.0.0"
JOBS="$(nproc 2>/dev/null || echo 12)"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../.." && pwd)"
CLIP_JAR="${REPO_ROOT}/system/crates/android/assets/baize-clip.jar"
CAPSULE_APK="${REPO_ROOT}/system/crates/android/assets/baize-capsule.apk"

while [ $# -gt 0 ]; do
  case "$1" in
    --workdir) shift; WORKDIR="${1:-}" ;;
    --version) shift; VERSION="${1:-}" ;;
    --jobs)    shift; JOBS="${1:-}" ;;
    -h|--help)
      sed -n '2,12p' "$0" | sed 's/^# \{0,1\}//'
      exit 0
      ;;
    *) echo "FATAL: unknown option '$1'" >&2; exit 2 ;;
  esac
  shift
done

[ -f "${CLIP_JAR}" ] || { echo "FATAL: missing ${CLIP_JAR}" >&2; exit 1; }
[ -f "${CAPSULE_APK}" ] || { echo "FATAL: missing ${CAPSULE_APK}" >&2; exit 1; }
SRC="${WORKDIR}/src"
mkdir -p "${SRC}" "${WORKDIR}/out-pkg"

export PATH="${HOME}/.local/bin:${PATH}"
if ! command -v repo >/dev/null 2>&1; then
  mkdir -p "${HOME}/.local/bin"
  curl -fsSL https://storage.googleapis.com/git-repo-downloads/repo -o "${HOME}/.local/bin/repo"
  chmod a+x "${HOME}/.local/bin/repo"
fi

cd "${SRC}"
if [ ! -d ".repo" ]; then
  git lfs install
  repo init -u https://github.com/LineageOS/android.git -b lineage-20.0 --git-lfs --depth=1
fi
repo sync -c --no-clone-bundle --no-tags -j8 build/make

curl -fsSL https://raw.githubusercontent.com/waydroid/android_vendor_waydroid/lineage-20/manifest_scripts/generate-manifest.sh \
  -o "${WORKDIR}/generate-manifest.sh"
bash "${WORKDIR}/generate-manifest.sh"

if ! repo sync -c --no-clone-bundle --no-tags --force-sync -j16 --fail-fast; then
  repo sync -c --no-clone-bundle --no-tags --force-sync -j8
fi

# Apply upstream Waydroid container patches
set +u
source build/envsetup.sh
apply-waydroid-patches
set -u

# 1. Stage Baize native vendor assets
mkdir -p device/waydroid/waydroid/baize
cp "${CLIP_JAR}" device/waydroid/waydroid/baize/baize-clip.jar
cp "${CAPSULE_APK}" device/waydroid/waydroid/baize/baize-capsule.apk
cat > device/waydroid/waydroid/baize/baize-runtime.json <<EOF
{
  "runtime": "baize-android-runtime",
  "version": "${VERSION}",
  "android_api": 33,
  "abi": "arm64-v8a",
  "pure_64bit": true,
  "mesa_removed": true,
  "vndk_extra_removed": true,
  "native_gralloc_align64": true,
  "native_gralloc_ion": true,
  "native_audio_fifo": true,
  "native_baize_clip": true,
  "built_at": "$(date -u +%Y-%m-%dT%H:%M:%SZ)"
}
EOF

cat > device/waydroid/waydroid/baize/asound.conf <<'EOF'
# Baked into Baize Minimal Android Runtime (zero-daemon ALSA -> host audio.fifo bridge)
pcm.!pulse {
    type plug
    slave {
        pcm {
            type file
            slave.pcm "null"
            file "/run/xdg/audio.fifo"
            format "raw"
        }
        format S16_LE
        rate 48000
        channels 2
    }
}
ctl.!pulse {
    type null
}
pcm.!default {
    type asym
    playback.pcm "pulse"
    capture.pcm "null"
}
EOF

# 2. Native /dev/ion DMA-BUF + 64x64 alignment in gralloc.cpp (zero LD_PRELOAD, zero byte-patch)
python3 - <<'PY'
from pathlib import Path

p = Path("hardware/libhardware/modules/gralloc/gralloc.cpp")
src = p.read_text()
if "baize_alloc_ion_dmabuf" not in src:
    ion_helper = """
// Baize native /dev/ion DMA-BUF allocator (with transparent ashmem fallback).
struct baize_ion_heap_data {
    char name[32];
    uint32_t type;
    uint32_t heap_id;
    uint32_t reserved0;
    uint32_t reserved1;
    uint32_t reserved2;
};
struct baize_ion_heap_query {
    uint32_t cnt;
    uint32_t reserved0;
    uint64_t heaps;
    uint32_t reserved1;
    uint32_t reserved2;
};
struct baize_ion_allocation_data {
    uint64_t len;
    uint32_t heap_id_mask;
    uint32_t flags;
    uint32_t fd;
    uint32_t unused;
};
#define BAIZE_ION_IOC_ALLOC      0xC0184900UL
#define BAIZE_ION_IOC_HEAP_QUERY 0xC0184908UL
#define BAIZE_ION_FLAG_CACHED    1U

static pthread_mutex_t g_baize_ion_lock = PTHREAD_MUTEX_INITIALIZER;
static int g_baize_ion_fd = -1;
static uint32_t g_baize_ion_sys_mask = 0;
static bool g_baize_ion_probed = false;

static int baize_alloc_ion_dmabuf(size_t size) {
    pthread_mutex_lock(&g_baize_ion_lock);
    if (!g_baize_ion_probed) {
        g_baize_ion_probed = true;
        int fd = open("/dev/ion", O_RDONLY | O_CLOEXEC);
        if (fd >= 0) {
            struct baize_ion_heap_query q;
            memset(&q, 0, sizeof(q));
            if (ioctl(fd, BAIZE_ION_IOC_HEAP_QUERY, &q) == 0 && q.cnt > 0) {
                struct baize_ion_heap_data heaps[32];
                memset(heaps, 0, sizeof(heaps));
                if (q.cnt > 32) q.cnt = 32;
                q.heaps = (uint64_t)(uintptr_t)heaps;
                if (ioctl(fd, BAIZE_ION_IOC_HEAP_QUERY, &q) == 0) {
                    for (uint32_t i = 0; i < q.cnt; i++) {
                        if (heaps[i].type == 0) {
                            g_baize_ion_sys_mask = 1U << heaps[i].heap_id;
                            g_baize_ion_fd = fd;
                            break;
                        }
                    }
                }
            }
            if (g_baize_ion_fd < 0) close(fd);
        }
    }
    int ion_fd = g_baize_ion_fd;
    uint32_t mask = g_baize_ion_sys_mask;
    pthread_mutex_unlock(&g_baize_ion_lock);
    if (ion_fd < 0 || mask == 0) return -1;
    struct baize_ion_allocation_data alloc_req;
    memset(&alloc_req, 0, sizeof(alloc_req));
    alloc_req.len = (uint64_t)size;
    alloc_req.heap_id_mask = mask;
    alloc_req.flags = BAIZE_ION_FLAG_CACHED;
    return (ioctl(ion_fd, BAIZE_ION_IOC_ALLOC, &alloc_req) == 0) ? (int)alloc_req.fd : -1;
}

static int gralloc_alloc_buffer(alloc_device_t* dev,"""
    src = src.replace("static int gralloc_alloc_buffer(alloc_device_t* dev,", ion_helper, 1)
if "baize_alloc_ion_dmabuf(size)" not in src:
    src = src.replace(
        '    fd = ashmem_create_region("gralloc-buffer", size);',
        '    fd = baize_alloc_ion_dmabuf(size);\n    if (fd < 0) {\n        fd = ashmem_create_region("gralloc-buffer", size);\n    }',
        1,
    )
if "tileWidth = 64;" not in src:
    src = src.replace(
        "    const size_t tileWidth = 2;\n    const size_t tileHeight = 2;",
        "    const size_t tileWidth = 64;\n    const size_t tileHeight = 64;",
        1,
    )
p.write_text(src)
PY

# 3. Native ALSA -> /run/xdg/audio.fifo in external/alsa-lib/src/conf/alsa.conf
python3 - <<'PY'
from pathlib import Path
p = Path("external/alsa-lib/src/conf/alsa.conf")
src = p.read_text()
if "/run/xdg/audio.fifo" not in src:
    idx = src.index("# Add a specific named PulseAudio pcm and ctl")
    p.write_text(src[:idx] + """# Baize native zero-daemon ALSA -> host audio.fifo bridge
pcm.pulse {
    type plug
    slave {
        pcm {
            type file
            slave.pcm "null"
            file "/run/xdg/audio.fifo"
            format "raw"
        }
        format S16_LE
        rate 48000
        channels 2
    }
}
ctl.pulse {
    type null
}
""")
PY

# 4. Pure-64-bit, Mesa-free, bloat-free product definition
python3 - <<'PY'
from pathlib import Path
p = Path("device/waydroid/waydroid/waydroid_arm64_only/BoardConfig.mk")
s = p.read_text()
if "TARGET_USE_MESA := false" not in s:
    p.write_text("TARGET_USE_MESA := false\n\n" + s)
PY

cat > device/waydroid/waydroid/waydroid_arm64_only/lineage_waydroid_arm64_only.mk <<'EOF'
TARGET_SUPPORTS_OMX_SERVICE := false
TARGET_USE_MESA := false
WITH_LINEAGE_CHARGER := false
PRODUCT_NO_CAMERA := true
TARGET_EXCLUDES_AUDIOFX := true
PRODUCT_LOCALES := zh_CN en_US zh_TW
$(call inherit-product, $(SRC_TARGET_DIR)/product/core_64_bit_only.mk)
$(call inherit-product, $(LOCAL_PATH)/../device.mk)
PRODUCT_BRAND := Baize
PRODUCT_DEVICE := waydroid_arm64_only
PRODUCT_MANUFACTURER := Baize
PRODUCT_NAME := lineage_waydroid_arm64_only
PRODUCT_MODEL := Baize Android Runtime (arm64)
PRODUCT_BUILD_PROP_OVERRIDES += \
    BuildFingerprint="Baize/baize_arm64/baize:13/TQ3A.230901.001/1.0.0:userdebug/test-keys" \
    BuildDesc="baize_arm64-userdebug 13 TQ3A.230901.001 1.0.0 test-keys"
EOF

# Strip 32-bit-only OMX HAL from device manifest.xml so pure-64-bit mediaserver uses Codec2 cleanly
python3 - <<'PY'
import re
from pathlib import Path
mf = Path("device/waydroid/waydroid/manifest.xml")
txt = mf.read_text()
txt = re.sub(r'\s*<hal format="hidl">\s*<name>android\.hardware\.media\.omx</name>.*?</hal>\s*', '\n', txt, flags=re.S)
mf.write_text(txt)
PY

cat > device/waydroid/waydroid/remove_packages/Android.mk <<'EOF'
LOCAL_PATH := $(call my-dir)
include $(CLEAR_VARS)
LOCAL_MODULE := RemovePackages
LOCAL_MODULE_CLASS := APPS
LOCAL_MODULE_TAGS := optional
LOCAL_OVERRIDES_PACKAGES := \
    AudioFX Aperture BasicDreams Backgrounds Bluetooth BluetoothMidiService \
    Browser2 BuiltInPrintService Calendar Camera2 Contacts DeskClock Dialer \
    EasterEgg Eleven Email Etar ExactCalculator Gallery2 Jelly LineageSetupWizard \
    LiveWallpapersPicker Messaging Music MusicFX NfcNci PhotoTable \
    PrintRecommendationService PrintSpooler Profiles QuickAccessWallet \
    QuickSearchBox Recorder Seedvault SimAppDialog ThemePicker ThemesStub \
    Updater WAPPushManager WaydroidUpdater
LOCAL_UNINSTALLABLE_MODULE := true
LOCAL_CERTIFICATE := PRESIGNED
LOCAL_SRC_FILES := /dev/null
include $(BUILD_PREBUILT)
EOF

python3 - "${VERSION}" <<'PY'
import sys
from pathlib import Path
ver = sys.argv[1]
p = Path("device/waydroid/waydroid/device.mk")
s = p.read_text()
s = s.replace(
    "# Inherit from aosp products.\n$(call inherit-product, $(SRC_TARGET_DIR)/product/full_base.mk)\n\n# Inherit some common ROM stuff\n$(call inherit-product-if-exists, vendor/lineage/config/common_full_tablet_wifionly.mk)",
    "PRODUCT_PACKAGES += \\\n    preinstalled-packages-platform-full-base.xml \\\n    netutils-wrapper-1.0\n$(call inherit-product, $(SRC_TARGET_DIR)/product/generic_no_telephony.mk)\n$(call inherit-product, $(SRC_TARGET_DIR)/product/window_extensions.mk)\n$(call inherit-product-if-exists, vendor/lineage/config/common_mini_tablet_wifionly.mk)",
    1,
)
s = s.replace("# NFC\nPRODUCT_PACKAGES += \\\n    NfcNci\n", "# NFC omitted\n")
s = s.replace(
    "ifeq ($(filter %_waydroid_x86 %_waydroid_x86_64 %_waydroid_tv%,$(TARGET_PRODUCT)),)\nPRODUCT_EXTRA_VNDK_VERSIONS := 28 29 30\nendif",
    "# Extra VNDK 28/29/30 omitted",
)
s = s.replace("# Updater\nPRODUCT_PACKAGES += \\\n    WaydroidUpdater", "# WaydroidUpdater omitted")
if "baize-runtime.json" not in s:
    s += f"""
PRODUCT_COPY_FILES += \\
    $(LOCAL_PATH)/baize/baize-runtime.json:$(TARGET_COPY_OUT_VENDOR)/etc/baize-runtime.json \\
    $(LOCAL_PATH)/baize/baize-clip.jar:$(TARGET_COPY_OUT_VENDOR)/framework/baize-clip.jar \\
    $(LOCAL_PATH)/baize/baize-capsule.apk:$(TARGET_COPY_OUT_VENDOR)/app/BaizeCapsule/BaizeCapsule.apk \\
    $(LOCAL_PATH)/baize/asound.conf:$(TARGET_COPY_OUT_VENDOR)/etc/asound.conf \\
    $(LOCAL_PATH)/baize/asound.conf:$(TARGET_COPY_OUT_SYSTEM)/etc/asound.conf

PRODUCT_VENDOR_PROPERTIES += \\
    ro.product.baize.sandbox=1 \\
    ro.baize.android.runtime=1 \\
    ro.baize.android.runtime_version={ver} \\
    ro.baize.android.gralloc_align64=1 \\
    ro.baize.android.gralloc_ion=1 \\
    qemu.hw.mainkeys=1 \\
    ro.radio.noril=yes \\
    ro.product.locale=zh-CN \\
    persist.sys.locale=zh-CN \\
    persist.sys.language=zh \\
    persist.sys.country=CN \\
    persist.sys.timezone=Asia/Shanghai \\
    debug.sf.nobootanimation=1 \\
    persist.sys.disable_rescue=true \\
    waydroid.stub_sensors_hal=1 \\
    persist.waydroid.use_subsurface=false \\
    persist.waydroid.no_presentation=true \\
    persist.waydroid.uevent=false \\
    sys.use_memfd=true
"""
p.write_text(s)

cm = Path("vendor/lineage/config/common.mk")
cs = cm.read_text()
for old, new in [
    ("PRODUCT_PACKAGES += \\\n    bootanimation.zip", "# bootanimation.zip omitted"),
    ("PRODUCT_PACKAGES += \\\n    LineageParts \\\n    LineageSettingsProvider \\\n    LineageSetupWizard \\\n    Updater", "PRODUCT_PACKAGES += \\\n    LineageSettingsProvider"),
    ("PRODUCT_COPY_FILES += \\\n    vendor/lineage/prebuilt/common/etc/init/init.lineage-updater.rc:$(TARGET_COPY_OUT_SYSTEM_EXT)/etc/init/init.lineage-updater.rc", "# lineage-updater rc omitted"),
    ("PRODUCT_ENFORCE_RRO_EXCLUDED_OVERLAYS += vendor/crowdin/overlay\nPRODUCT_PACKAGE_OVERLAYS += vendor/crowdin/overlay", "# crowdin overlays omitted"),
    ("    bash \\\n    curl \\\n    getcap \\\n    htop \\\n    nano \\\n    setcap \\\n    vim", "    getcap \\\n    setcap"),
    ("PRODUCT_PACKAGES += \\\n    fsck.ntfs \\\n    mkfs.ntfs \\\n    mount.ntfs", "# ntfs-3g omitted"),
    ("PRODUCT_PACKAGES += \\\n    scp \\\n    sftp \\\n    ssh \\\n    sshd \\\n    sshd_config \\\n    ssh-keygen \\\n    start-ssh", "# openssh omitted"),
    ("PRODUCT_COPY_FILES += \\\n    vendor/lineage/prebuilt/common/etc/init/init.openssh.rc:$(TARGET_COPY_OUT_PRODUCT)/etc/init/init.openssh.rc", "# openssh rc omitted"),
    ("PRODUCT_PACKAGES += \\\n    rsync", "# rsync omitted"),
]:
    cs = cs.replace(old, new, 1)
cm.write_text(cs)

cmm = Path("vendor/lineage/config/common_mobile.mk")
ms = cmm.read_text()
for old, new in [
    ("include vendor/lineage/config/aosp_audio.mk", "# aosp_audio omitted"),
    ("include vendor/lineage/config/lineage_audio.mk", "# lineage_audio omitted"),
    ("PRODUCT_PACKAGES += \\\n    Backgrounds \\\n    ExactCalculator \\\n    Jelly", "# bloat apps omitted"),
    ("PRODUCT_PACKAGES += \\\n    charger_res_images", "# charger_res_images omitted"),
    ("PRODUCT_PACKAGES += \\\n    QuickAccessWallet", "# QuickAccessWallet omitted"),
    ("PRODUCT_PACKAGES += \\\n    LineageBlackTheme \\\n    ThemePicker \\\n    ThemesStub", "# Themes omitted"),
]:
    ms = ms.replace(old, new, 1)
cmm.write_text(ms)
PY

# 5. Compile pure-64-bit systemimage + vendorimage
export USE_CCACHE=1
export CCACHE_EXEC="$(command -v ccache)"
export CCACHE_DIR="${WORKDIR}/ccache"
ccache -M 30G

set +u
source build/envsetup.sh
lunch lineage_waydroid_arm64_only-userdebug
m -j"${JOBS}" systemimage vendorimage
set -u

OUT="${SRC}/out/target/product/waydroid_arm64_only"
PKG="${WORKDIR}/out-pkg/baize-android-runtime-v${VERSION}-arm64.tar.zst"
tar -C "${OUT}" -cf - system.img vendor.img | zstd -T0 -12 -o "${PKG}"
(cd "${WORKDIR}/out-pkg" && sha256sum "$(basename "${PKG}")" > "$(basename "${PKG}").sha256")
ls -lh "${OUT}/system.img" "${OUT}/vendor.img" "${PKG}" "${PKG}.sha256"
