#!/usr/bin/env bash
# pack-redfin-zip.sh — Assemble a clean, full-featured turnkey `baize` Phone Edition
# flashable zip for Google Pixel 5 (`redfin`), built on top of `pack-platform.sh`.
#
# Combines:
#   1. Universal D14 `baize-platform-aarch64.tar.gz` (--profile full, zero personal data/keys)
#   2. Pixel 5 hardware BSP from `system/devices/redfin/` + gitignored `.local/device/redfin/`
#      (vendor modules, pruned adbd/linker64 keep-island, radio/camera/audio/touch/gpu bringup,
#       dropbear/sftp, resize2fs, aginx-cam-shot, frozen trampoline)
#   3. Optional ARM64 `diting` GPU engine + Mesa Freedreno Turnip (`vulkan.turnip.so` +
#      `libbaize_props.so`) for zero-copy Adreno 620 Vulkan compositing
#   4. Clean open-source `/home` seed + Phone Edition service units + triple privacy/secret gate
#
# Usage:
#   ./system/scripts/pack-redfin-zip.sh <version> [options]
#
# Options:
#   --platform <tar.gz>   Reuse an existing `--profile full` platform bundle
#   --diting <bin>        ARM64 GPU `diting` binary (installed at /var/lib/diting-gpu/diting-gpu)
#   --turnip <so>         Mesa Turnip `vulkan.turnip.so` (default: .local/device/redfin/gpu/vulkan.turnip.so)
#   --size <ext4-size>    ext4 rootfs image size (default: 768m; auto-expands to 109G on first boot)
#   --out-dir <dir>       Output directory (default: system/out)
#   -h, --help            Show this help
set -euo pipefail

if [ $# -lt 1 ] || [ "$1" = "-h" ] || [ "$1" = "--help" ]; then
  sed -n '2,24p' "$0" | sed 's/^# \{0,1\}//'
  exit 0
fi

VERSION="$1"
shift

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
REPO_ROOT="$(cd "${ROOT}/.." && pwd)"
DEVDIR="${ROOT}/devices/redfin"
RECIPE="${ROOT}/rootfs"
ASSETS="${ROOT}/.local/device/redfin"
RAMDISK="${ASSETS}/vendor-ramdisk-root"
TRAMP="${ASSETS}/trampoline"
DISTTPL="${DEVDIR}/dist"

PLATFORM=""
DITING_BIN=""
TURNIP_SO="${ASSETS}/gpu/vulkan.turnip.so"
IMG_SIZE="768m"
OUT_DIR="${ROOT}/out"

while [ $# -gt 0 ]; do
  case "$1" in
    --platform) shift; PLATFORM="${1:-}" ;;
    --diting)   shift; DITING_BIN="${1:-}" ;;
    --turnip)   shift; TURNIP_SO="${1:-}" ;;
    --size)     shift; IMG_SIZE="${1:-}" ;;
    --out-dir)  shift; OUT_DIR="${1:-}" ;;
    *) echo "FATAL: unknown argument '$1'" >&2; exit 2 ;;
  esac
  shift
done

# ---- 0. Prerequisite checks --------------------------------------------------
MKE2FS="$(command -v mke2fs || true)"
[ -z "${MKE2FS}" ] && [ -x /opt/homebrew/bin/mke2fs ] && MKE2FS=/opt/homebrew/bin/mke2fs
[ -x "${MKE2FS}" ] || { echo "FATAL: mke2fs not found (brew install e2fsprogs or android-platform-tools)" >&2; exit 1; }

ZIG="$(command -v zig || true)"
[ -z "${ZIG}" ] && [ -x /opt/homebrew/bin/zig ] && ZIG=/opt/homebrew/bin/zig
[ -x "${ZIG}" ] || { echo "FATAL: zig not found" >&2; exit 1; }

command -v zip >/dev/null 2>&1 || { echo "FATAL: zip not on PATH" >&2; exit 1; }

VB_IMG="${ASSETS}/boot-out/vendor_boot-test.img"
STOCK_VB="${ASSETS}/stock/stock-vendor_boot.img"
for req in "${RAMDISK}/system/bin/adbd" "${TRAMP}/aginxos-init" "${TRAMP}/aginxos-agent" "${VB_IMG}" "${STOCK_VB}"; do
  [ -e "${req}" ] || { echo "FATAL: missing Pixel 5 local asset ${req} (see devices/redfin/boot/assets.md)" >&2; exit 1; }
done

# Build fresh `--profile full` universal platform bundle unless provided
if [ -z "${PLATFORM}" ]; then
  PLATFORM="${OUT_DIR}/baize-platform-aarch64-full.tar.gz"
  echo "==> Building full universal platform bundle -> ${PLATFORM}"
  "${ROOT}/scripts/pack-platform.sh" --profile full --out "${PLATFORM}"
fi
[ -s "${PLATFORM}" ] || { echo "FATAL: missing platform bundle ${PLATFORM}" >&2; exit 1; }

WORK="$(mktemp -d "${TMPDIR:-/tmp}/baize-redfin-pack.XXXXXX")"
trap 'rm -rf "${WORK}"' EXIT
TREE="${WORK}/root"
mkdir -p "${TREE}"

# ---- 1. Unpack universal platform bundle & verify D14 cleanliness ------------
echo "==> Extracting universal platform bundle ${PLATFORM}"
tar -xzf "${PLATFORM}" -C "${TREE}"
[ -f "${TREE}/etc/aginx/platform.json" ] || { echo "FATAL: invalid platform bundle (missing platform.json)" >&2; exit 1; }
[ ! -e "${TREE}/etc/aginx/device.toml" ] || { echo "FATAL: platform bundle violates D14 (contains device.toml)" >&2; exit 1; }

mkdir -p "${TREE}"/{dev,proc,sys,etc,home,media,mnt,opt,root,run,srv,tmp,aginxos,var/log,var/power,var/tmp,usr/libexec}
mkdir -p "${TREE}"/var/lib/aginx/{skills,units,stamps,pkgfiles,done,secret,voice}

# ---- 2. Overlay Pixel 5 (redfin) BSP, drivers, adbd keep-island & helpers ----
# PLATFORM-ROOT (D14): device.toml lives exclusively in /etc/aginx/ (never /home).
echo "==> Overlaying Pixel 5 (redfin) hardware BSP & drivers"
install -m 644 "${DEVDIR}/device.toml" "${TREE}/etc/aginx/device.toml"
: > "${TREE}/etc/aginx/panel.on"

# Pruned Android /system keep-island (adbd + linker64 + sh + 16 needed libs)
cp -R "${RAMDISK}/system" "${TREE}/system"
SYSTEM_KEEP_BIN="adbd linker64 sh"
SYSTEM_KEEP_LIB="libadbd_auth.so libadbd_fs.so libbase.so libc++.so libc.so \
libcutils.so libcrypto.so libdl.so liblog.so libm.so libpackagelistparser.so \
libpcre2.so libselinux.so libutils.so ld-android.so libbinder.so"
for f in ${SYSTEM_KEEP_BIN}; do
  [ -f "${TREE}/system/bin/${f}" ] || { echo "FATAL: missing keep bin ${f}" >&2; exit 1; }
done
for f in ${SYSTEM_KEEP_LIB}; do
  [ -f "${TREE}/system/lib64/${f}" ] || { echo "FATAL: missing keep lib ${f}" >&2; exit 1; }
done
SYSTEM_DEAD_BIN="update_engine_sideload init init.android recovery fastbootd \
sload_f2fs mkfs.erofs fsck.erofs dump.erofs fsck.f2fs make_f2fs mke2fs \
e2fsdroid minadbd toolbox charger servicemanager ziptool watchdogd reboot \
resize.f2fs dump.f2fs defrag.f2fs linker_hwasan64 linker_asan64 toybox"
for f in ${SYSTEM_DEAD_BIN}; do rm -f "${TREE}/system/bin/${f}"; done
find "${TREE}/system/bin" -type l ! -exec test -e {} \; -delete
rm -f "${TREE}/system/etc/ueventd.rc" "${TREE}/system/etc/recovery.fstab" \
      "${TREE}/system/etc/mke2fs.conf" "${TREE}/system/etc/recovery.wipe" \
      "${TREE}/system/etc/cgroups.json"
rm -rf "${TREE}/system/etc/init" "${TREE}/system/etc/security" "${TREE}/system/lib64/hw"
for f in "${TREE}"/system/lib64/*; do
  [ -f "${f}" ] || continue
  case " ${SYSTEM_KEEP_LIB} " in *" $(basename "${f}") "*) ;; *) rm -f "${f}" ;; esac
done
for f in default.prop prop.default *_contexts; do
  cp "${RAMDISK}"/${f} "${TREE}/" 2>/dev/null || true
done

# Kernel modules (.ko) + patched vsync override
mkdir -p "${TREE}/lib/modules"
for m in $(grep -Ev '^[[:space:]]*(#|$)' "${DEVDIR}/modules.txt"); do
  cp "${RAMDISK}/lib/modules/${m}.ko" "${TREE}/lib/modules/"
done
if [ -d "${ROOT}/.local/modules.aginx" ]; then
  mkdir -p "${TREE}/lib/modules.aginx"
  cp "${ROOT}"/.local/modules.aginx/*.ko "${TREE}/lib/modules.aginx/"
fi

# Bringup init scripts (touch, battery, radio, audio, camera, cell, gpu, disk-grow, net)
for b in "${DEVDIR}"/bringup/*; do
  [ -f "${b}" ] || continue
  case "$(basename "${b}")" in *.md|README*) continue ;; esac
  install -m 755 "${b}" "${TREE}/etc/init.d/$(basename "${b}")"
done

# Pixel 5 C helpers + camera backend + sftp + resize2fs + dropbear + radio blobs
"${ZIG}" cc -target aarch64-linux-musl -static -O2 -s -o "${TREE}/bin/splash"      "${RECIPE}/src/splash2.c"
"${ZIG}" cc -target aarch64-linux-musl -static -O2 -s -o "${TREE}/bin/binder-init" "${RECIPE}/src/binder-init.c"
"${ZIG}" cc -target aarch64-linux-musl -static -O2 -s -o "${TREE}/bin/qrtr-lookup" "${RECIPE}/src/qrtr-lookup.c"
"${ZIG}" cc -target aarch64-linux-musl -static -O2 -s -o "${TREE}/bin/qmi-req"     "${RECIPE}/src/qmi-req.c"
"${ZIG}" cc -target aarch64-linux-musl -static -O2 -s -o "${TREE}/bin/fake-sm"     "${RECIPE}/src/fake-sm.c"
"${ZIG}" cc -target aarch64-linux-musl -static -O2 -s -o "${TREE}/bin/wifi-trace"  "${RECIPE}/src/wifi-trace.c"
"${ZIG}" cc -target aarch64-linux-musl -static -O2 -s -o "${TREE}/bin/httpget"     "${RECIPE}/src/httpget.c"
# Redfin vendor-boot wifi-join uses explicit 5th arg (no -DNETJOIN_DEFAULT_SPLIT)
"${ZIG}" cc -target aarch64-linux-musl -static -O2 -s -o "${TREE}/usr/bin/aginx-net-join" "${RECIPE}/src/wifi-join.c"

"${ROOT}/scripts/build-cam.sh" "${DEVDIR}/cam"
install -m 755 "${ROOT}/out/cam/aginx-cam-shot" "${TREE}/usr/bin/aginx-cam-shot"
install -m 755 "${ROOT}/out/cam/raw2jpg"        "${TREE}/bin/raw2jpg"

"${ROOT}/scripts/build-sftp-server.sh" >/dev/null
install -m 755 "${ROOT}/out/sftp-server" "${TREE}/usr/libexec/sftp-server"
"${ROOT}/scripts/build-resize2fs.sh" >/dev/null
install -m 755 "${ROOT}/out/resize2fs"   "${TREE}/usr/bin/resize2fs"

for b in dropbear dbclient dropbearkey; do
  install -m 755 "${ASSETS}/dropbear/bin/${b}" "${TREE}/bin/${b}"
done

# NDK bionic preload shims for cnss-daemon/pm-service
NDK_CC="${NDK_CC:-$(ls -d "${HOME}"/Library/Android/sdk/ndk/*/toolchains/llvm/prebuilt/*/bin/aarch64-linux-android24-clang 2>/dev/null | tail -n1 || true)}"
if [ -n "${NDK_CC}" ] && [ -x "${NDK_CC}" ]; then
  mkdir -p "${TREE}/lib"
  "${NDK_CC}" -shared -fPIC -O2 -o "${TREE}/lib/trace_open.so" "${RECIPE}/src/trace_open.c"
  "${NDK_CC}" -shared -fPIC -O2 -o "${TREE}/lib/fake-props.so" "${RECIPE}/src/fake-props.c"
else
  echo "WARN: Android NDK clang not found; skipping trace_open.so/fake-props.so" >&2
fi

RADIO="${ASSETS}/radio"
if [ -f "${RADIO}/libnl.so" ] && [ -x "${RADIO}/rmt_storage" ]; then
  mkdir -p "${TREE}/lib" "${TREE}/lib/modules"
  cp "${RADIO}/libnl.so" "${TREE}/lib/libnl.so"
  install -m 755 "${RADIO}/rmt_storage" "${TREE}/bin/rmt_storage"
  cp "${RADIO}/cdsp-cdsp-loader.ko" "${RADIO}/modem-npucc-loader.ko" "${TREE}/lib/modules/"
fi

mkdir -p "${TREE}/usr/share/udhcpc"
install -m 755 "${RECIPE}/usr/share/udhcpc/default.script" "${TREE}/usr/share/udhcpc/default.script"
cp "${TRAMP}/aginxos-init" "${TRAMP}/aginxos-agent" "${TREE}/aginxos/"
chmod 755 "${TREE}/aginxos/aginxos-init" "${TREE}/aginxos/aginxos-agent"

# ---- 3. GPU Turnip + diting UI engine ----------------------------------------
echo "==> Building redfin zero-Android Bionic Vulkan shims"
mkdir -p "${TREE}/var/lib/diting-gpu"
"${DEVDIR}/gpu/build.sh" "${WORK}/gpu-shims"
install -m 755 "${WORK}/gpu-shims/libbaize_props.so" "${TREE}/var/lib/diting-gpu/libbaize_props.so"
if [ -f "${TURNIP_SO}" ]; then
  install -m 755 "${TURNIP_SO}" "${TREE}/var/lib/diting-gpu/vulkan.turnip.so"
  echo "staged Mesa Turnip GPU driver (${TURNIP_SO})"
fi

if [ -n "${DITING_BIN}" ]; then
  [ -f "${DITING_BIN}" ] || { echo "FATAL: --diting not found: ${DITING_BIN}" >&2; exit 1; }
  install -m 755 "${DITING_BIN}" "${TREE}/var/lib/diting-gpu/diting-gpu"
  cat > "${TREE}/var/bin/diting" <<'EOF'
#!/bin/sh
export LD_LIBRARY_PATH="/var/lib/diting-gpu:/system_a/system/lib64:/vendor/lib64:/apex/com.android.vndk.current/lib64:/vendor/lib64/hw${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
export LD_PRELOAD="/var/lib/diting-gpu/libbaize_props.so"
exec /var/lib/diting-gpu/diting-gpu "$@"
EOF
  chmod 755 "${TREE}/var/bin/diting"
  echo "staged diting GPU engine (${DITING_BIN}) + Turnip wrapper"
fi

# ---- 4. Clean open-source /home seed & Phone Edition svcd units --------------
# HOME-PHASE Seed: 仅整机首刷播入 /home 开源种子（OTA 不覆盖 /home，已有用户态原位保留）。
echo "==> Seeding clean open-source /home (zero keys, zero personal projects)"
mkdir -p "${TREE}/home"/{photos,files,data,apps/bin,jianmu,ui/apps}
if [ -d "${REPO_ROOT}/seed" ]; then
  cp -R "${REPO_ROOT}/seed/." "${TREE}/home/"
fi
# Ensure clean /etc/aginx/env (BYOK — zero API keys pre-baked)
install -m 600 "${RECIPE}/etc/aginx/env" "${TREE}/etc/aginx/env"

# Stamp version
GIT_REV="$(git -C "${REPO_ROOT}" rev-parse --short HEAD 2>/dev/null || echo unknown)"
echo "baize redfin ${VERSION} (${GIT_REV} $(date -u +%Y-%m-%d)) phone" > "${TREE}/etc/aginx-version"

# Phone Edition runtime units (matching live Pixel 5 layout, zero personal daemons)
cat > "${TREE}/var/lib/aginx/units/aginx-secretd.toml" <<'EOF'
[unit]
name = "aginx-secretd"

[service]
cmd = "/var/bin/aginx-secretd"
args = []
type = "simple"
EOF

cat > "${TREE}/var/lib/aginx/units/aginx-agent.toml" <<'EOF'
[unit]
name = "aginx-agent"

[service]
cmd = "/var/bin/aginx-agent"
args = ["serve", "--socket", "/run/aginx-agent.sock", "--home", "/home"]
env_file = "/etc/aginx/env"
envs = ["AGINX_HOME=/home", "BAIZE_HOME=/home", "TZ=CST-8"]
requires_weak = ["aginx-secretd"]
type = "simple"
EOF

cat > "${TREE}/var/lib/aginx/units/aginx-term.toml" <<'EOF'
[unit]
name = "aginx-term"

[service]
cmd = "/var/bin/aginx-term"
args = []
env_file = "/etc/aginx/env"
envs = ["AGINX_HOME=/home", "BAIZE_HOME=/home", "TZ=CST-8"]
requires_weak = ["aginx-agent"]
type = "simple"
EOF

cat > "${TREE}/var/lib/aginx/units/aginx-channels.toml" <<'EOF'
[unit]
name = "aginx-channels"

[service]
cmd = "/var/bin/aginx-channels"
args = ["daemon"]
env_file = "/etc/aginx/env"
envs = ["AGINX_HOME=/home", "TZ=CST-8"]
type = "simple"
EOF

cat > "${TREE}/var/lib/aginx/units/aginx-voice.toml" <<'EOF'
[unit]
name = "aginx-voice"

[service]
cmd = "/var/bin/aginx-voice"
args = []
env_file = "/etc/aginx/env"
envs = ["VOICED_AGENT_SOCK=/run/aginx-agent.sock", "VOICED_FRONT=/var/bin/aginx"]
type = "simple"
EOF

cat > "${TREE}/var/lib/aginx/units/aginx-fg.toml" <<'EOF'
[unit]
name = "aginx-fg"

[service]
cmd = "/var/bin/aginx-fg"
args = ["run", "--interval-secs", "30"]
type = "simple"
EOF

cat > "${TREE}/var/lib/aginx/units/crond.toml" <<'EOF'
[unit]
name = "crond"

[service]
cmd = "/bin/crond"
args = ["-f", "-c", "/etc/crontabs", "-L", "/var/log/crond.log"]
type = "simple"
EOF

if [ -x "${TREE}/var/bin/diting" ]; then
  cat > "${TREE}/var/lib/aginx/units/diting.toml" <<'EOF'
[unit]
name = "diting"

[service]
cmd = "/var/bin/diting"
args = ["--ui-compositor=/run/diting-ui.sock"]
envs = ["DITING_BIND=127.0.0.1:8089", "LANG=zh_CN.UTF-8", "TZ=Asia/Shanghai"]
type = "simple"
EOF
fi

# ---- 5. Mandatory Safety Gates (Router + Privacy + Secret Scan) --------------
echo "==> Gate 1: aginx commands --check"
(cd "${ROOT}" && cargo build -p aginx-router --release >/dev/null)
AGINX_CMD_PATH="${TREE}/var/bin:${TREE}/usr/bin:${TREE}/bin:${TREE}/sbin" \
AGINX_GROUPS_DESC="${TREE}/etc/aginx/groups.desc" \
  "${ROOT}/target/release/aginx" commands --check \
  || { echo "FATAL: aginx commands --check failed" >&2; exit 1; }

echo "==> Gate 2: PRIVACY-SEED scan inside staged rootfs tree"
BAD_PRIV="$(grep -rnE 'taishigong|duanju|shenhua|bencao|qujiu|86quan|太史公|刀环|白泽神话库|本草研究|短剧产线' \
  "${TREE}/home" "${TREE}/etc" "${TREE}/usr/share/baize" 2>/dev/null || true)"
if [ -n "${BAD_PRIV}" ]; then
  echo "FATAL: personal project string leaked into redfin rootfs:" >&2
  echo "${BAD_PRIV}" >&2
  exit 1
fi

# ---- 6. Build ext4 rootfs.img & run personal-secret byte scan ----------------
find "${TREE}" -name '.DS_Store' -delete 2>/dev/null || true
ROOTFS_IMG="${WORK}/rootfs.img"
echo "==> Building ext4 rootfs.img (size=${IMG_SIZE}, used=$(du -sh "${TREE}" | awk '{print $1}'))"
"${MKE2FS}" -t ext4 -b 4096 -N 16384 -J size=8 -F -d "${TREE}" "${ROOTFS_IMG}" "${IMG_SIZE}"

echo "==> Gate 3: Personal secret & SSH pubkey byte scan over rootfs.img"
scan_secrets() {
  local target="$1" bad=0 line k v rs pk
  if [ -f "${ROOT}/.local/aginx-env" ]; then
    while IFS= read -r line; do
      case "${line}" in ''|\#*) continue ;; *=*) ;; *) continue ;; esac
      k="${line%%=*}"; v="${line#*=}"
      [ -n "${v}" ] || continue
      case "${k}" in HOME|*_KIND|TZ|LANG) continue ;; esac
      if LC_ALL=C grep -a -qF -- "${v}" "${target}"; then
        echo "LEAK: ${k} value found in rootfs.img — refusing to package" >&2
        bad=1
      fi
    done < "${ROOT}/.local/aginx-env"
  fi
  if [ -f "${HOME}/.aginx/config.toml" ]; then
    rs="$(sed -n 's/^[[:space:]]*relay_secret[[:space:]]*=[[:space:]]*"\{0,1\}\([^"[:space:]]*\)"\{0,1\}[[:space:]]*$/\1/p' "${HOME}/.aginx/config.toml" | head -1)"
    if [ -n "${rs}" ] && LC_ALL=C grep -a -qF -- "${rs}" "${target}"; then
      echo "LEAK: relay_secret found in rootfs.img — refusing to package" >&2
      bad=1
    fi
  fi
  for pk in "${HOME}/.ssh/id_ed25519.pub" "${HOME}/.ssh/id_rsa.pub"; do
    [ -f "${pk}" ] || continue
    if LC_ALL=C grep -a -qF -- "$(cat "${pk}")" "${target}"; then
      echo "LEAK: packer SSH pubkey found in rootfs.img — refusing to package" >&2
      bad=1
    fi
  done
  return "${bad}"
}
scan_secrets "${ROOTFS_IMG}"

# ---- 7. Stage & pack turnkey baize-redfin-<version>.zip ----------------------
NAME="baize-redfin-${VERSION}"
STAGE="${WORK}/${NAME}"
mkdir -p "${STAGE}/boot" "${OUT_DIR}"
OUT_ABS="$(cd "${OUT_DIR}" && pwd)"
ZIP="${OUT_ABS}/${NAME}.zip"

cp "${ROOTFS_IMG}" "${STAGE}/rootfs.img"
cp "${VB_IMG}"     "${STAGE}/boot/vendor_boot.img"
cp "${STOCK_VB}"   "${STAGE}/boot/vendor_boot.stock.img"
cp "${DISTTPL}/flash.sh" "${STAGE}/flash.sh"
cp "${DISTTPL}/SKILL.md" "${STAGE}/SKILL.md"
chmod 755 "${STAGE}/flash.sh"

if command -v sha256sum >/dev/null 2>&1; then SHA_CMD="sha256sum"; else SHA_CMD="shasum -a 256"; fi
fsize() { stat -f %z "$1" 2>/dev/null || stat -c %s "$1"; }
fhash() { ${SHA_CMD} "$1" | awk '{print $1}'; }

R_SIZE="$(fsize "${STAGE}/rootfs.img")";          R_SHA="$(fhash "${STAGE}/rootfs.img")"
V_SIZE="$(fsize "${STAGE}/boot/vendor_boot.img")"; V_SHA="$(fhash "${STAGE}/boot/vendor_boot.img")"
S_SIZE="$(fsize "${STAGE}/boot/vendor_boot.stock.img")"; S_SHA="$(fhash "${STAGE}/boot/vendor_boot.stock.img")"
BUILT_AT="$(date -u +%Y-%m-%dT%H:%M:%SZ)"

cat > "${STAGE}/manifest.json" <<EOF
{
  "schema": "baize.device.zip.v2",
  "package": "baize-redfin",
  "edition": "phone",
  "version": "${VERSION}",
  "device": "redfin",
  "build": {
    "commit": "${GIT_REV}",
    "built_at_utc": "${BUILT_AT}",
    "includes_diting_gpu": $([ -n "${DITING_BIN}" ] && echo true || echo false),
    "includes_turnip": $([ -f "${TURNIP_SO}" ] && echo true || echo false)
  },
  "device_gate": {
    "fastboot_getvar": { "product": "redfin" },
    "single_device_required": true
  },
  "images": [
    { "path": "rootfs.img", "partition": "userdata", "sha256": "${R_SHA}", "bytes": ${R_SIZE} },
    { "path": "boot/vendor_boot.img", "partition": "vendor_boot", "sha256": "${V_SHA}", "bytes": ${V_SIZE} }
  ],
  "recovery": [
    { "path": "boot/vendor_boot.stock.img", "partition": "vendor_boot", "sha256": "${S_SHA}", "bytes": ${S_SIZE} }
  ]
}
EOF

(cd "${STAGE}" && ${SHA_CMD} rootfs.img boot/vendor_boot.img boot/vendor_boot.stock.img flash.sh SKILL.md manifest.json > SHA256SUMS)
cp "${STAGE}/SHA256SUMS" "${OUT_ABS}/${NAME}.SHA256SUMS"

rm -f "${ZIP}" "${ZIP}.sha256"
echo "==> Zipping ${ZIP}"
(cd "${WORK}" && zip -r -6 "${ZIP}" "${NAME}" >/dev/null)
(cd "${OUT_ABS}" && ${SHA_CMD} "${NAME}.zip" > "${NAME}.zip.sha256")

echo "==> Done: ${ZIP} ($(du -h "${ZIP}" | awk '{print $1}'))"
cat "${ZIP}.sha256"
