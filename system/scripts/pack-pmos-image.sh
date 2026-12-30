#!/usr/bin/env bash
# pack-pmos-image.sh — Automatically pull official open-source Nura (formerly postmarketOS)
# mainline kernel + driver images (`https://images.nura.eco/bpo/`) and bundle them with
# `baize-platform-aarch64.tar.gz` into a turnkey device zip (`baize-<device>-<branch>.zip`).
#
# Zero proprietary vendor blobs, zero Rust compilation required.
#
# Usage:
#   ./system/scripts/pack-pmos-image.sh --list-devices [--branch v26.12]
#   ./system/scripts/pack-pmos-image.sh <nura-device> [options]
#
# Examples:
#   ./system/scripts/pack-pmos-image.sh oneplus-fajita --dry-run
#   ./system/scripts/pack-pmos-image.sh oneplus-fajita --branch v26.12
#   ./system/scripts/pack-pmos-image.sh google-sargo --platform system/out/baize-platform-aarch64.tar.gz
#
# Options:
#   --branch <name>       Nura BPO branch: v26.12 (default), v26.06, edge
#   --ui <flavor>         auto (default: console > sxmo-de-sway > phosh > gnome-mobile > plasma-mobile)
#   --platform <path|url> Local baize-platform-aarch64.tar.gz, or "release" (default: auto-fetch latest GitHub Release)
#   --profile <toml>      Optional custom device.toml (default: system/devices/<short>/device.toml or template)
#   --diting <bin>        Optional ARM64 `diting` binary injected into the baize overlay
#   --inject-offline      (Linux root) Mount Nura rootfs p2 & pre-inject /baize + init=/baize/init directly
#   --out <zip>           Output zip path (default: system/out/baize-<device>-<branch>.zip)
#   --dry-run             Resolve live Nura image URLs & print plan without downloading images
#   --list-devices        List all prebuilt devices available on Nura BPO for --branch
#   -h, --help            Show this help
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
BPO_BASE="https://images.nura.eco/bpo"
RELEASE_PLATFORM_URL="https://github.com/yinnho/baize/releases/latest/download/baize-platform-aarch64.tar.gz"

DEVICE=""
BRANCH="v26.12"
UI_FLAVOR="auto"
PLATFORM="auto"
CUSTOM_PROFILE=""
DITING_BIN=""
INJECT_OFFLINE=0
OUT_ZIP=""
DRY_RUN=0
LIST_DEVICES=0

if [ $# -lt 1 ]; then
  sed -n '2,28p' "$0" | sed 's/^# \{0,1\}//'
  exit 0
fi

while [ $# -gt 0 ]; do
  case "$1" in
    --list-devices)    LIST_DEVICES=1 ;;
    --branch)          shift; BRANCH="${1:-}" ;;
    --ui)              shift; UI_FLAVOR="${1:-}" ;;
    --platform)        shift; PLATFORM="${1:-}" ;;
    --profile)         shift; CUSTOM_PROFILE="${1:-}" ;;
    --diting)          shift; DITING_BIN="${1:-}" ;;
    --inject-offline)  INJECT_OFFLINE=1 ;;
    --out)             shift; OUT_ZIP="${1:-}" ;;
    --dry-run)         DRY_RUN=1 ;;
    -h|--help)
      sed -n '2,28p' "$0" | sed 's/^# \{0,1\}//'
      exit 0
      ;;
    -*)
      echo "FATAL: unknown option '$1'" >&2; exit 2
      ;;
    *)
      [ -z "${DEVICE}" ] || { echo "FATAL: unexpected extra argument '$1'" >&2; exit 2; }
      DEVICE="$1"
      ;;
  esac
  shift
done

command -v curl >/dev/null 2>&1 || { echo "FATAL: curl required" >&2; exit 1; }

list_bpo_subdirs() {
  local url="$1"
  curl -fsSL --max-time 25 "${url}" \
    | grep -oE 'href="[A-Za-z0-9._-]+/"' \
    | sed 's/^href="//; s/\/"$//' \
    | grep -vE '^\.\.?$'
}

if [ "${LIST_DEVICES}" = "1" ]; then
  echo "==> Prebuilt devices on ${BPO_BASE}/${BRANCH}/:"
  list_bpo_subdirs "${BPO_BASE}/${BRANCH}/" | sort
  exit 0
fi

[ -n "${DEVICE}" ] || { echo "FATAL: missing <nura-device> (e.g. oneplus-fajita; run --list-devices)" >&2; exit 2; }
case "${DEVICE}" in
  *[!A-Za-z0-9_-]*) echo "FATAL: invalid device slug '${DEVICE}'" >&2; exit 2 ;;
esac

# ---- 1. Resolve live Nura BPO UI flavor & latest timestamp directory ---------
DEV_URL="${BPO_BASE}/${BRANCH}/${DEVICE}/"
echo "==> Querying live Nura image index: ${DEV_URL}"
AVAIL_UIS="$(list_bpo_subdirs "${DEV_URL}" || true)"
if [ -z "${AVAIL_UIS}" ]; then
  echo "FATAL: device '${DEVICE}' not found on ${BPO_BASE}/${BRANCH}/ (run --list-devices to see available models)" >&2
  exit 1
fi

PICKED_UI=""
if [ "${UI_FLAVOR}" = "auto" ]; then
  for cand in console sxmo-de-sway phosh gnome-mobile plasma-mobile; do
    if printf '%s\n' "${AVAIL_UIS}" | grep -qx "${cand}"; then
      PICKED_UI="${cand}"
      break
    fi
  done
  [ -n "${PICKED_UI}" ] || PICKED_UI="$(printf '%s\n' "${AVAIL_UIS}" | head -n1)"
else
  if ! printf '%s\n' "${AVAIL_UIS}" | grep -qx "${UI_FLAVOR}"; then
    echo "FATAL: UI flavor '${UI_FLAVOR}' not available for ${DEVICE} (available: $(echo "${AVAIL_UIS}" | tr '\n' ' '))" >&2
    exit 1
  fi
  PICKED_UI="${UI_FLAVOR}"
fi

UI_URL="${DEV_URL}${PICKED_UI}/"
LATEST_TS="$(list_bpo_subdirs "${UI_URL}" | grep -E '^[0-9]{8}-[0-9]{4}$' | sort | tail -n1 || true)"
[ -n "${LATEST_TS}" ] || { echo "FATAL: no dated image builds found under ${UI_URL}" >&2; exit 1; }

BUILD_URL="${UI_URL}${LATEST_TS}/"
FILES="$(curl -fsSL --max-time 25 "${BUILD_URL}" | grep -oE 'href="[^"]+\.img\.xz(\.sha256)?"' | sed 's/^href="//; s/"$//' | sort -u)"

BOOT_XZ="$(printf '%s\n' "${FILES}" | grep -E -- '-boot\.img\.xz$' | head -n1 || true)"
ROOT_XZ="$(printf '%s\n' "${FILES}" | grep -E -- '\.img\.xz$' | grep -v -- '-boot\.img\.xz$' | head -n1 || true)"
[ -n "${ROOT_XZ}" ] || { echo "FATAL: could not locate rootfs *.img.xz under ${BUILD_URL}" >&2; exit 1; }

BOOT_URL=""
[ -n "${BOOT_XZ}" ] && BOOT_URL="${BUILD_URL}${BOOT_XZ}"
ROOT_URL="${BUILD_URL}${ROOT_XZ}"

# Determine committed device profile or mark as experimental auto-scaffold
SHORT_CODE="${DEVICE#*-}"
CERTIFIED=0
PROFILE_SRC=""
if [ -n "${CUSTOM_PROFILE}" ]; then
  [ -f "${CUSTOM_PROFILE}" ] || { echo "FATAL: --profile not found: ${CUSTOM_PROFILE}" >&2; exit 1; }
  PROFILE_SRC="${CUSTOM_PROFILE}"
elif [ -f "${ROOT}/devices/${DEVICE}/device.toml" ]; then
  PROFILE_SRC="${ROOT}/devices/${DEVICE}/device.toml"
  CERTIFIED=1
elif [ -f "${ROOT}/devices/${SHORT_CODE}/device.toml" ]; then
  PROFILE_SRC="${ROOT}/devices/${SHORT_CODE}/device.toml"
  CERTIFIED=1
else
  PROFILE_SRC="${ROOT}/devices/_template/device.toml"
fi

[ -n "${OUT_ZIP}" ] || OUT_ZIP="${ROOT}/out/baize-${DEVICE}-${BRANCH}.zip"

echo "  device     : ${DEVICE} (certified=${CERTIFIED})"
echo "  nura build : ${BRANCH} / ${PICKED_UI} / ${LATEST_TS}"
echo "  boot image : ${BOOT_URL:-<single-disk image (boot inside partition 1)>}"
echo "  rootfs img : ${ROOT_URL}"
echo "  profile    : ${PROFILE_SRC}"
echo "  output zip : ${OUT_ZIP}"

if [ "${DRY_RUN}" = "1" ]; then
  echo "==> dry-run complete (no downloads performed)."
  exit 0
fi

# ---- 2. Verify host tools & fetch/resolve baize-platform-aarch64.tar.gz ------
command -v xz >/dev/null 2>&1 || { echo "FATAL: xz required to decompress Nura .img.xz images" >&2; exit 1; }
command -v zip >/dev/null 2>&1 || { echo "FATAL: zip required" >&2; exit 1; }
if command -v sha256sum >/dev/null 2>&1; then SHA_CMD="sha256sum"; else SHA_CMD="shasum -a 256"; fi

WORK="$(mktemp -d "${TMPDIR:-/tmp}/baize-pmos-${DEVICE}.XXXXXX")"
trap 'rm -rf "${WORK}"' EXIT

fetch_platform_bundle() {
  local dst="$1"
  local dup_url=""
  dup_url="$(curl -fsSL --max-time 8 https://duphub.com/releases/baize/latest.json 2>/dev/null \
    | grep -oE 'https://duphub\.com/releases/baize/[^"]+baize-platform-aarch64\.tar\.gz' | head -n1 || true)"
  if [ -n "${dup_url}" ]; then
    echo "==> Downloading latest universal baize platform bundle from duphub.com (${dup_url})"
    if curl -fsSL --max-time 180 -o "${dst}" "${dup_url}"; then
      curl -fsSL --max-time 30 -o "${dst}.sha256" "${dup_url}.sha256" || true
      return 0
    fi
  fi
  echo "==> Downloading latest universal baize platform bundle from GitHub Releases"
  curl -fsSL --max-time 180 -o "${dst}" "${RELEASE_PLATFORM_URL}"
  curl -fsSL --max-time 30 -o "${dst}.sha256" "${RELEASE_PLATFORM_URL}.sha256" || true
}

if [ "${PLATFORM}" = "auto" ]; then
  if [ -s "${ROOT}/out/baize-platform-aarch64.tar.gz" ]; then
    PLATFORM="${ROOT}/out/baize-platform-aarch64.tar.gz"
  else
    PLATFORM="${WORK}/baize-platform-aarch64.tar.gz"
    fetch_platform_bundle "${PLATFORM}"
  fi
elif [ "${PLATFORM}" = "release" ]; then
  PLATFORM="${WORK}/baize-platform-aarch64.tar.gz"
  fetch_platform_bundle "${PLATFORM}"
fi
[ -s "${PLATFORM}" ] || { echo "FATAL: missing platform bundle ${PLATFORM}" >&2; exit 1; }

# ---- 3. Download & verify official open-source Nura boot + rootfs images -----
mkdir -p "${WORK}/dl" "${WORK}/stage/boot"

download_and_verify() {
  local url="$1" fname="$2"
  echo "==> Downloading ${fname}"
  curl -fsSL --max-time 600 -o "${WORK}/dl/${fname}" "${url}"
  if curl -fsSL --max-time 30 -o "${WORK}/dl/${fname}.sha256" "${url}.sha256" 2>/dev/null; then
    echo "    verifying ${fname}.sha256"
    (cd "${WORK}/dl" && ${SHA_CMD} -c "${fname}.sha256")
  fi
}

if [ -n "${BOOT_URL}" ]; then
  download_and_verify "${BOOT_URL}" "${BOOT_XZ}"
  echo "==> Decompressing ${BOOT_XZ}"
  xz -dc "${WORK}/dl/${BOOT_XZ}" > "${WORK}/stage/boot/nura-boot.img"
fi

download_and_verify "${ROOT_URL}" "${ROOT_XZ}"
echo "==> Decompressing ${ROOT_XZ}"
xz -dc "${WORK}/dl/${ROOT_XZ}" > "${WORK}/stage/nura-rootfs.img"

# ---- 4. Build baize /baize rootfs overlay using pack-device.sh ---------------
OVERLAY_TAR="${WORK}/stage/baize-overlay.tar.gz"
TMP_DEV_CREATED=0
PACK_CODENAME=""

if [ -f "${ROOT}/devices/${DEVICE}/device.toml" ] && [ -z "${CUSTOM_PROFILE}" ]; then
  PACK_CODENAME="${DEVICE}"
elif [ -f "${ROOT}/devices/${SHORT_CODE}/device.toml" ] && [ -z "${CUSTOM_PROFILE}" ]; then
  PACK_CODENAME="${SHORT_CODE}"
else
  # Ephemeral staging device directory inside WORK (never mutates repo devices/)
  echo "==> Generating experimental pmos-ride profile for ${DEVICE}"
  EXP_DIR="${WORK}/exp-overlay"
  mkdir -p "${EXP_DIR}"
  tar -xzf "${PLATFORM}" -C "${EXP_DIR}"
  sed "s/^name = .*/name = \"${DEVICE}\"/; s/^model = .*/model = \"${DEVICE} (Nura ${BRANCH} experimental)\"/; s/^boot_style = .*/boot_style = \"pmos-ride\"/" \
    "${PROFILE_SRC}" > "${EXP_DIR}/etc/aginx/device.toml"
  : > "${EXP_DIR}/etc/aginx/panel.on"
  install -m 755 "${ROOT}/devices/_template/boot/ride-init" "${EXP_DIR}/init"
  if [ -n "${DITING_BIN}" ] && [ -f "${DITING_BIN}" ]; then
    install -m 755 "${DITING_BIN}" "${EXP_DIR}/var/bin/diting"
  fi
  if [ -f "${EXP_DIR}/etc/inittab" ]; then
    grep -v 'init\.d/adbd' "${EXP_DIR}/etc/inittab" > "${EXP_DIR}/etc/inittab.new"
    mv "${EXP_DIR}/etc/inittab.new" "${EXP_DIR}/etc/inittab"
  fi
  mkdir -p "${EXP_DIR}/var/lib/aginx/units"
  cat > "${EXP_DIR}/var/lib/aginx/units/aginx-agent.toml" <<'EOF'
[unit]
name = "aginx-agent"
[service]
cmd = "/var/bin/aginx-agent"
args = ["serve", "--socket", "/run/aginx-agent.sock", "--home", "/home"]
env_file = "/etc/aginx/env"
envs = ["AGINX_HOME=/home", "BAIZE_HOME=/home", "TZ=CST-8"]
type = "simple"
EOF
  cat > "${EXP_DIR}/var/lib/aginx/units/aginx-term.toml" <<'EOF'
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
  COPYFILE_DISABLE=1 tar -czf "${OVERLAY_TAR}" -C "${EXP_DIR}" .
  TMP_DEV_CREATED=1
fi

if [ "${TMP_DEV_CREATED}" = "0" ]; then
  PACK_ARGS=("${PACK_CODENAME}" --platform "${PLATFORM}" --out "${OVERLAY_TAR}")
  [ -n "${DITING_BIN}" ] && PACK_ARGS+=(--diting "${DITING_BIN}")
  "${ROOT}/scripts/pack-device.sh" "${PACK_ARGS[@]}"
fi

# ---- 5. Optional Linux root offline injection (--inject-offline) -------------
if [ "${INJECT_OFFLINE}" = "1" ]; then
  if [ "$(uname -s)" != "Linux" ] || [ "$(id -u)" != "0" ]; then
    echo "FATAL: --inject-offline requires Linux with root privileges (for losetup/mount)" >&2
    exit 1
  fi
  echo "==> Offline injecting /baize/ into nura-rootfs.img partition 2"
  LOOP_DEV="$(losetup --find --partscan --show "${WORK}/stage/nura-rootfs.img")"
  MNT_P2="${WORK}/mnt-p2"
  mkdir -p "${MNT_P2}"
  cleanup_loop() {
    umount "${MNT_P2}" 2>/dev/null || true
    losetup -d "${LOOP_DEV}" 2>/dev/null || true
    rm -rf "${WORK}"
  }
  trap cleanup_loop EXIT
  PART2="${LOOP_DEV}p2"
  [ -b "${PART2}" ] || PART2="${LOOP_DEV}"
  mount "${PART2}" "${MNT_P2}"
  mkdir -p "${MNT_P2}/baize" "${MNT_P2}/etc/kernel-cmdline.d"
  tar -xzf "${OVERLAY_TAR}" -C "${MNT_P2}/baize"
  printf 'init=/baize/init\n' > "${MNT_P2}/etc/kernel-cmdline.d/99-baize.conf"
  sync
  umount "${MNT_P2}"
  losetup -d "${LOOP_DEV}"
  trap 'rm -rf "${WORK}"' EXIT
fi

# ---- 6. Generate helper scripts (flash-nura.sh + install-baize-over-ssh.sh) --
cat > "${WORK}/stage/flash-nura.sh" <<EOF
#!/usr/bin/env bash
# Flash official Nura (${BRANCH} / ${PICKED_UI}) mainline kernel & drivers onto ${DEVICE}.
# Dry-run by default; set GO=1 to execute.
set -euo pipefail
cd "\$(dirname "\$0")"

command -v fastboot >/dev/null 2>&1 || { echo "fastboot not found on PATH" >&2; exit 1; }
if [ -z "\${GO:-}" ]; then
  echo "dry-run (GO=1 to flash) — plan for ${DEVICE}:"
  [ -f boot/nura-boot.img ] && echo "  flash 1: boot     <- boot/nura-boot.img"
  echo "  flash 2: userdata <- nura-rootfs.img"
  echo "  next   : reboot, plug USB, then run ./install-baize-over-ssh.sh"
  exit 0
fi

ATTACHED="\$(fastboot devices 2>/dev/null || true)"
COUNT="\$(printf '%s\n' "\${ATTACHED}" | grep -c . || true)"
[ "\${COUNT}" = "1" ] || { echo "refusing: expected 1 fastboot device, found \${COUNT}" >&2; exit 1; }

if command -v sha256sum >/dev/null 2>&1; then sha256sum -c SHA256SUMS; else shasum -a 256 -c SHA256SUMS; fi
[ -f boot/nura-boot.img ] && fastboot flash boot boot/nura-boot.img
fastboot flash userdata nura-rootfs.img
fastboot reboot
echo "Flashed Nura base! Wait ~30s for USB networking (172.16.42.1), then run ./install-baize-over-ssh.sh"
EOF
chmod 755 "${WORK}/stage/flash-nura.sh"

cat > "${WORK}/stage/install-baize-over-ssh.sh" <<EOF
#!/usr/bin/env bash
# Push baize-overlay.tar.gz into /baize over Nura USB SSH (172.16.42.1) and enable init=/baize/init.
# Safe rollback: /baize/init automatically falls back to Nura /sbin/init on any preflight failure.
set -euo pipefail
cd "\$(dirname "\$0")"
TARGET="\${1:-user@172.16.42.1}"

echo "==> Uploading baize-overlay.tar.gz to \${TARGET}:/tmp/"
scp baize-overlay.tar.gz "\${TARGET}:/tmp/baize-overlay.tar.gz"
echo "==> Installing /baize and registering init=/baize/init"
ssh -t "\${TARGET}" '
  set -e
  sudo mkdir -p /baize /etc/kernel-cmdline.d
  sudo tar -xzf /tmp/baize-overlay.tar.gz -C /baize
  sudo rm -f /tmp/baize-overlay.tar.gz
  echo "init=/baize/init" | sudo tee /etc/kernel-cmdline.d/99-baize.conf >/dev/null
  if command -v postmarketos-mkinitfs >/dev/null 2>&1; then
    sudo postmarketos-mkinitfs
  fi
  echo "Installed! Rebooting into baize (safe fallback to Nura /sbin/init if preflight fails)..."
  sudo reboot
'
EOF
chmod 755 "${WORK}/stage/install-baize-over-ssh.sh"

cat > "${WORK}/stage/README.txt" <<EOF
baize + Nura (${BRANCH} / ${PICKED_UI} / ${LATEST_TS}) — ${DEVICE}
Status: $([ "${CERTIFIED}" = "1" ] && echo "Committed device profile" || echo "EXPERIMENTAL — verify hardware nodes via baize-hwcheck")

Contents:
  boot/nura-boot.img         Official open-source Nura mainline boot image (if split)
  nura-rootfs.img            Official open-source Nura rootfs (kernel modules + firmware)
  baize-overlay.tar.gz       Universal baize ARM64 userland + /init (ride-init safe fallback)
  flash-nura.sh              Flash Nura base via fastboot (GO=1 ./flash-nura.sh)
  install-baize-over-ssh.sh  Install /baize over USB SSH 172.16.42.1 & activate init=/baize/init

Quick Start:
  1. shasum -a 256 -c SHA256SUMS
  2. Put ${DEVICE} into fastboot mode -> GO=1 ./flash-nura.sh
  3. Wait ~30s for USB SSH (172.16.42.1) -> ./install-baize-over-ssh.sh
  4. After booting into baize, open Settings app to set your own LLM API Key
  5. Run /usr/bin/baize-hwcheck --profile /etc/aginx/device.toml --markdown and submit a PR!

Rollback:
  Remove /etc/kernel-cmdline.d/99-baize.conf and re-run postmarketos-mkinitfs,
  or simply delete /baize/etc/aginx/device.toml (ride-init auto-falls back to Nura /sbin/init).
EOF

# ---- 7. Checksums & pack output zip ------------------------------------------
NAME="$(basename "${OUT_ZIP}" .zip)"
OUT_DIR="$(dirname "${OUT_ZIP}")"
mkdir -p "${OUT_DIR}"
OUT_ABS="$(cd "${OUT_DIR}" && pwd)/${NAME}.zip"

mv "${WORK}/stage" "${WORK}/${NAME}"
(
  cd "${WORK}/${NAME}"
  SUM_FILES=(nura-rootfs.img baize-overlay.tar.gz flash-nura.sh install-baize-over-ssh.sh README.txt)
  [ -f boot/nura-boot.img ] && SUM_FILES=(boot/nura-boot.img "${SUM_FILES[@]}")
  ${SHA_CMD} "${SUM_FILES[@]}" > SHA256SUMS
)

rm -f "${OUT_ABS}" "${OUT_ABS}.sha256"
echo "==> Packing ${OUT_ABS}"
(cd "${WORK}" && zip -r -5 "${OUT_ABS}" "${NAME}" >/dev/null)
(cd "$(dirname "${OUT_ABS}")" && ${SHA_CMD} "$(basename "${OUT_ABS}")" > "$(basename "${OUT_ABS}").sha256")
echo "==> Done: ${OUT_ABS} ($(du -h "${OUT_ABS}" | awk '{print $1}'))"
cat "${OUT_ABS}.sha256"
