#!/usr/bin/env bash
# pack-pmos-image.sh — Automatically pull official open-source Nura (formerly postmarketOS)
# mainline kernel + driver images (`https://images.nura.eco/bpo/`), bundle them with
# `baize-platform-aarch64.tar.gz`, and (when e2fsprogs `debugfs` is available) offline-inject
# `/baize` + systemd/OpenRC `baize.service` + USB SSH recovery directly into `nura-rootfs.img`
# so a single `GO=1 ./flash-nura.sh` boots straight into Baize Phone Shell!
#
# Zero proprietary vendor blobs, zero Rust compilation, zero root privileges required.
#
# Usage:
#   ./system/scripts/pack-pmos-image.sh --list-devices [--branch v26.12]
#   ./system/scripts/pack-pmos-image.sh <nura-device> [options]
#
# Examples:
#   ./system/scripts/pack-pmos-image.sh oneplus-enchilada --dry-run
#   ./system/scripts/pack-pmos-image.sh oneplus-enchilada --branch v26.12
#   ./system/scripts/pack-pmos-image.sh google-sargo --platform system/out/baize-platform-aarch64.tar.gz
#
# Options:
#   --branch <name>       Nura BPO branch: v26.12 (default), v26.06, edge
#   --ui <flavor>         auto (default: console > sxmo-de-sway > phosh > gnome-mobile > plasma-mobile)
#   --platform <path|url> Local baize-platform-aarch64.tar.gz, or "release" (default: auto-fetch latest)
#   --profile <toml>      Optional custom device.toml (default: system/devices/<short>/device.toml or template)
#   --diting <bin|auto|none> ARM64 `diting` binary (default: auto — fetch latest verified musl from duphub/GitHub for phone UI)
#   --cache-dir <dir>     Persistent download cache dir (default: ~/.cache/baize/nura)
#   --ssh-pubkey <file>   SSH public key to authorize on device USB SSH (default: auto-detect ~/.ssh/id_*.pub)
#   --no-ssh-key          Do not embed any host SSH public key (for shareable public releases)
#   --inject-offline      Require offline injection into nura-rootfs.img (default: auto when debugfs exists)
#   --no-inject           Skip offline injection (emit unpatched Nura base + install-baize-over-ssh.sh)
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
DITING_BIN="auto"
CACHE_DIR="${BAIZE_NURA_CACHE:-${HOME}/.cache/baize/nura}"
SSH_PUBKEY="auto"
INJECT_MODE="auto"
OUT_ZIP=""
DRY_RUN=0
LIST_DEVICES=0

if [ $# -lt 1 ]; then
  sed -n '2,34p' "$0" | sed 's/^# \{0,1\}//'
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
    --no-diting)       DITING_BIN="none" ;;
    --cache-dir)       shift; CACHE_DIR="${1:-}" ;;
    --ssh-pubkey)      shift; SSH_PUBKEY="${1:-}" ;;
    --no-ssh-key)      SSH_PUBKEY="" ;;
    --inject-offline)  INJECT_MODE="force" ;;
    --no-inject)       INJECT_MODE="off" ;;
    --out)             shift; OUT_ZIP="${1:-}" ;;
    --dry-run)         DRY_RUN=1 ;;
    -h|--help)
      sed -n '2,34p' "$0" | sed 's/^# \{0,1\}//'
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

find_debugfs() {
  for cand in \
    "$(command -v debugfs 2>/dev/null || true)" \
    /opt/homebrew/opt/e2fsprogs/sbin/debugfs \
    /opt/homebrew/sbin/debugfs \
    /usr/local/opt/e2fsprogs/sbin/debugfs \
    /usr/local/sbin/debugfs \
    /sbin/debugfs \
    /usr/sbin/debugfs; do
    if [ -n "${cand}" ] && [ -x "${cand}" ]; then
      echo "${cand}"
      return 0
    fi
  done
  return 1
}

if [ "${SSH_PUBKEY}" = "auto" ]; then
  SSH_PUBKEY=""
  for cand in "${HOME}/.ssh/id_ed25519.pub" "${HOME}/.ssh/id_rsa.pub" "${HOME}/.ssh/id_ecdsa.pub"; do
    if [ -f "${cand}" ]; then
      SSH_PUBKEY="${cand}"
      break
    fi
  done
fi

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

[ -n "${DEVICE}" ] || { echo "FATAL: missing <nura-device> (e.g. oneplus-enchilada; run --list-devices)" >&2; exit 2; }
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

DEBUGFS_BIN="$(find_debugfs || true)"
WILL_INJECT=0
if [ "${INJECT_MODE}" = "force" ]; then
  [ -n "${DEBUGFS_BIN}" ] || { echo "FATAL: --inject-offline requires e2fsprogs (debugfs). macOS: brew install e2fsprogs; Linux: apt install e2fsprogs" >&2; exit 1; }
  command -v python3 >/dev/null 2>&1 || { echo "FATAL: python3 required for offline injection" >&2; exit 1; }
  WILL_INJECT=1
elif [ "${INJECT_MODE}" = "auto" ] && [ -n "${DEBUGFS_BIN}" ] && command -v python3 >/dev/null 2>&1; then
  WILL_INJECT=1
fi

echo "  device     : ${DEVICE} (certified=${CERTIFIED})"
echo "  nura build : ${BRANCH} / ${PICKED_UI} / ${LATEST_TS}"
echo "  boot image : ${BOOT_URL:-<single-disk image (boot inside partition 1)>}"
echo "  rootfs img : ${ROOT_URL}"
echo "  profile    : ${PROFILE_SRC}"
echo "  cache dir  : ${CACHE_DIR}/${BRANCH}/${DEVICE}/${PICKED_UI}/${LATEST_TS}"
echo "  inject /bz : $([ "${WILL_INJECT}" = "1" ] && echo "YES (1-step turnkey via ${DEBUGFS_BIN})" || echo "NO (install e2fsprogs for 1-step offline injection)")"
echo "  diting UI  : ${DITING_BIN}"
echo "  ssh pubkey : ${SSH_PUBKEY:-<none>}"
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
    if curl -fSL --progress-bar --speed-limit 10240 --speed-time 60 -o "${dst}" "${dup_url}"; then
      curl -fsSL --max-time 30 -o "${dst}.sha256" "${dup_url}.sha256" \
        || { echo "FATAL: missing .sha256 for ${dup_url}" >&2; rm -f "${dst}"; return 1; }
      local want got
      want="$(awk '{print $1}' "${dst}.sha256" | tr 'A-F' 'a-f')"
      got="$(${SHA_CMD} "${dst}" | awk '{print $1}' | tr 'A-F' 'a-f')"
      [ "${want}" = "${got}" ] || { echo "FATAL: sha256 mismatch for ${dup_url} (want ${want}, got ${got})" >&2; rm -f "${dst}"; return 1; }
      return 0
    fi
  fi
  echo "==> Downloading latest universal baize platform bundle from GitHub Releases"
  curl -fSL --progress-bar --speed-limit 10240 --speed-time 60 -o "${dst}" "${RELEASE_PLATFORM_URL}"
  curl -fsSL --max-time 30 -o "${dst}.sha256" "${RELEASE_PLATFORM_URL}.sha256" \
    || { echo "FATAL: missing .sha256 for ${RELEASE_PLATFORM_URL}" >&2; rm -f "${dst}"; exit 1; }
  local want got
  want="$(awk '{print $1}' "${dst}.sha256" | tr 'A-F' 'a-f')"
  got="$(${SHA_CMD} "${dst}" | awk '{print $1}' | tr 'A-F' 'a-f')"
  [ "${want}" = "${got}" ] || { echo "FATAL: sha256 mismatch for ${RELEASE_PLATFORM_URL} (want ${want}, got ${got})" >&2; rm -f "${dst}"; exit 1; }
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

# Auto-fetch verified ARM64 musl `diting` UI engine (cached) so phone builds boot
# straight into the full Baize Web Desktop (Settings/Wi-Fi/Jianmu/Apps) on first boot!
fetch_diting_binary() {
  local out_bin="$1"
  local dcache="${CACHE_DIR}/diting"
  mkdir -p "${dcache}"
  local url=""
  url="$(curl -fsSL --max-time 8 https://duphub.com/releases/diting/latest.json 2>/dev/null \
    | grep -oE 'https://duphub\.com/releases/diting/[^"]+aarch64-unknown-linux-musl\.tar\.gz' | head -n1 || true)"
  if [ -z "${url}" ]; then
    url="$(curl -fsSL --max-time 10 https://api.github.com/repos/yinnho/diting/releases/latest 2>/dev/null \
      | grep -oE 'https://github\.com/yinnho/diting/releases/download/[^"]+aarch64-unknown-linux-musl\.tar\.gz' | head -n1 || true)"
  fi
  if [ -z "${url}" ]; then
    echo "WARN: could not resolve latest diting musl release URL (phone desktop will wait for diting)" >&2
    return 1
  fi
  local fname="$(basename "${url}")"
  local tag_dir="${dcache}/$(basename "$(dirname "${url}")")"
  mkdir -p "${tag_dir}"
  local tgz="${tag_dir}/${fname}"
  local sha="${tgz}.sha256"
  curl -fsSL --max-time 20 -o "${sha}" "${url}.sha256" 2>/dev/null || rm -f "${sha}"
  if [ -s "${tgz}" ] && [ -s "${sha}" ] && (cd "${tag_dir}" && ${SHA_CMD} -c "${fname}.sha256" >/dev/null 2>&1); then
    echo "==> Using verified cached ${fname}"
  else
    echo "==> Downloading diting ARM64 UI engine (${fname})"
    curl -fSL -C - --progress-bar --speed-limit 10240 --speed-time 60 -o "${tgz}" "${url}"
    [ -s "${sha}" ] || { echo "FATAL: missing ${fname}.sha256 (refusing unverified diting download)" >&2; rm -f "${tgz}"; return 1; }
    echo "    verifying ${fname}.sha256"
    (cd "${tag_dir}" && ${SHA_CMD} -c "${fname}.sha256")
  fi
  local ext_dir="${WORK}/diting-extract"
  mkdir -p "${ext_dir}"
  tar -xzf "${tgz}" -C "${ext_dir}"
  local found="$(find "${ext_dir}" -maxdepth 3 -type f -name diting | head -n1 || true)"
  [ -n "${found}" ] || { echo "WARN: diting binary not found inside ${fname}" >&2; return 1; }
  install -m 755 "${found}" "${out_bin}"
}

RESOLVED_DITING=""
if [ "${DITING_BIN}" = "auto" ]; then
  if fetch_diting_binary "${WORK}/diting"; then
    RESOLVED_DITING="${WORK}/diting"
  else
    echo "FATAL: failed to fetch diting ARM64 UI engine (duphub & GitHub unreachable)." >&2
    echo "       Refusing to pack a crippled phone image that boots into the blue recovery screen." >&2
    echo "       Retry with network, pass --diting /path/to/diting, or pass --no-diting explicitly." >&2
    exit 1
  fi
elif [ -n "${DITING_BIN}" ] && [ "${DITING_BIN}" != "none" ]; then
  [ -f "${DITING_BIN}" ] || { echo "FATAL: --diting not found: ${DITING_BIN}" >&2; exit 1; }
  RESOLVED_DITING="${DITING_BIN}"
fi

# ---- 3. Download & verify official open-source Nura boot + rootfs (cached!) --
IMG_CACHE="${CACHE_DIR}/${BRANCH}/${DEVICE}/${PICKED_UI}/${LATEST_TS}"
mkdir -p "${IMG_CACHE}" "${WORK}/stage/boot"

download_and_verify() {
  local url="$1" fname="$2"
  local dst="${IMG_CACHE}/${fname}"
  local sha="${IMG_CACHE}/${fname}.sha256"

  curl -fsSL --max-time 30 -o "${sha}" "${url}.sha256" 2>/dev/null || rm -f "${sha}"
  if [ -s "${dst}" ] && [ -s "${sha}" ]; then
    if (cd "${IMG_CACHE}" && ${SHA_CMD} -c "${fname}.sha256" >/dev/null 2>&1); then
      echo "==> Using verified cached ${fname}"
      return 0
    fi
  fi

  echo "==> Downloading ${fname} (with resume support)"
  curl -fSL -C - --progress-bar --speed-limit 10240 --speed-time 60 -o "${dst}" "${url}"
  if [ -s "${sha}" ]; then
    echo "    verifying ${fname}.sha256"
    (cd "${IMG_CACHE}" && ${SHA_CMD} -c "${fname}.sha256")
  fi
}

if [ -n "${BOOT_URL}" ]; then
  download_and_verify "${BOOT_URL}" "${BOOT_XZ}"
  echo "==> Decompressing ${BOOT_XZ}"
  xz -dc "${IMG_CACHE}/${BOOT_XZ}" > "${WORK}/stage/boot/nura-boot.img"
fi

download_and_verify "${ROOT_URL}" "${ROOT_XZ}"
echo "==> Decompressing ${ROOT_XZ}"
xz -dc "${IMG_CACHE}/${ROOT_XZ}" > "${WORK}/stage/nura-rootfs.img"

# ---- 4. Build baize /baize rootfs overlay (ALWAYS pmos-ride ready!) ----------
OVERLAY_TAR="${WORK}/stage/baize-overlay.tar.gz"
PMOS_STAGE="${WORK}/pmos-overlay"
mkdir -p "${PMOS_STAGE}"

if [ -f "${ROOT}/devices/${DEVICE}/device.toml" ] && [ -z "${CUSTOM_PROFILE}" ]; then
  "${ROOT}/scripts/pack-device.sh" "${DEVICE}" --platform "${PLATFORM}" \
    ${RESOLVED_DITING:+--diting "${RESOLVED_DITING}"} --out "${WORK}/base-overlay.tar.gz"
  tar -xzf "${WORK}/base-overlay.tar.gz" -C "${PMOS_STAGE}"
elif [ -f "${ROOT}/devices/${SHORT_CODE}/device.toml" ] && [ -z "${CUSTOM_PROFILE}" ]; then
  "${ROOT}/scripts/pack-device.sh" "${SHORT_CODE}" --platform "${PLATFORM}" \
    ${RESOLVED_DITING:+--diting "${RESOLVED_DITING}"} --out "${WORK}/base-overlay.tar.gz"
  tar -xzf "${WORK}/base-overlay.tar.gz" -C "${PMOS_STAGE}"
else
  echo "==> Generating experimental pmos-ride profile for ${DEVICE}"
  tar -xzf "${PLATFORM}" -C "${PMOS_STAGE}"
  sed "s/^name = .*/name = \"${DEVICE}\"/; s/^model = .*/model = \"${DEVICE} (Nura ${BRANCH} experimental)\"/; s/^boot_style = .*/boot_style = \"pmos-ride\"/" \
    "${PROFILE_SRC}" > "${PMOS_STAGE}/etc/aginx/device.toml"
  : > "${PMOS_STAGE}/etc/aginx/panel.on"
  if [ -n "${RESOLVED_DITING}" ] && [ -f "${RESOLVED_DITING}" ]; then
    install -m 755 "${RESOLVED_DITING}" "${PMOS_STAGE}/var/bin/diting"
    mkdir -p "${PMOS_STAGE}/var/lib/aginx/units"
    cat > "${PMOS_STAGE}/var/lib/aginx/units/diting.toml" <<'EOF'
[unit]
name = "diting"
[service]
cmd = "/var/bin/diting"
args = ["--ui-compositor=/run/diting-ui.sock", "--font-dir", "/usr/share/fonts/host"]
envs = ["DITING_BIND=127.0.0.1:8089", "LANG=zh_CN.UTF-8", "TZ=Asia/Shanghai"]
type = "simple"
EOF
  fi
  if [ -f "${PMOS_STAGE}/etc/inittab" ]; then
    grep -v 'init\.d/adbd' "${PMOS_STAGE}/etc/inittab" > "${PMOS_STAGE}/etc/inittab.new"
    mv "${PMOS_STAGE}/etc/inittab.new" "${PMOS_STAGE}/etc/inittab"
  fi
  mkdir -p "${PMOS_STAGE}/var/lib/aginx/units"
  cat > "${PMOS_STAGE}/var/lib/aginx/units/aginx-secretd.toml" <<'EOF'
[unit]
name = "aginx-secretd"
[service]
cmd = "/var/bin/aginx-secretd"
args = []
type = "simple"
EOF
  cat > "${PMOS_STAGE}/var/lib/aginx/units/aginx-agent.toml" <<'EOF'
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
  cat > "${PMOS_STAGE}/var/lib/aginx/units/aginx-gateway.toml" <<'EOF'
[unit]
name = "aginx-gateway"
[service]
cmd = "/var/bin/aginx-gateway"
args = []
env_file = "/etc/aginx/env"
envs = ["AGINX_HOME=/home", "BAIZE_HOME=/home", "TZ=CST-8"]
requires_weak = ["aginx-secretd"]
type = "simple"
EOF
  cat > "${PMOS_STAGE}/var/lib/aginx/units/aginx-channels.toml" <<'EOF'
[unit]
name = "aginx-channels"
[service]
cmd = "/var/bin/aginx-channels"
args = ["daemon"]
env_file = "/etc/aginx/env"
envs = ["AGINX_HOME=/home", "TZ=CST-8"]
type = "simple"
EOF
  cat > "${PMOS_STAGE}/var/lib/aginx/units/aginx-term.toml" <<'EOF'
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
fi

# Guarantee pmos-ride invariants even when a committed profile had raw-boot (fixes Bug #1):
# 1) device.toml boot_style = "pmos-ride"
# 2) /usr/libexec/baize-host-entry (host-supervised launcher for systemd/OpenRC)
# 3) /init (ride-init legacy fallback)
# 4) remove internal aginx-net-watch so host NetworkManager/ModemManager owns Wi-Fi/4G
sed 's/^[[:space:]]*boot_style[[:space:]]*=.*/boot_style = "pmos-ride"/' \
  "${PMOS_STAGE}/etc/aginx/device.toml" > "${PMOS_STAGE}/etc/aginx/device.toml.new"
mv "${PMOS_STAGE}/etc/aginx/device.toml.new" "${PMOS_STAGE}/etc/aginx/device.toml"
mkdir -p "${PMOS_STAGE}/usr/libexec"
install -m 755 "${ROOT}/scripts/baize-host-entry" "${PMOS_STAGE}/usr/libexec/baize-host-entry"
install -m 755 "${ROOT}/devices/_template/boot/ride-init" "${PMOS_STAGE}/init"
rm -f "${PMOS_STAGE}/etc/aginx/svc.d/aginx-net-watch.toml"
find "${PMOS_STAGE}" -name '.DS_Store' -delete 2>/dev/null || true
COPYFILE_DISABLE=1 tar -czf "${OVERLAY_TAR}" -C "${PMOS_STAGE}" .

# ---- 5. Offline inject /baize + baize.service + SSH into nura-rootfs.img -----
INJECTED=0
if [ "${WILL_INJECT}" = "1" ]; then
  INJECT_ARGS=(
    --nura-img "${WORK}/stage/nura-rootfs.img"
    --overlay "${OVERLAY_TAR}"
    --host-entry "${ROOT}/scripts/baize-host-entry"
    --out "${WORK}/stage/nura-rootfs-injected.img"
  )
  [ -n "${SSH_PUBKEY}" ] && INJECT_ARGS+=(--ssh-pubkey "${SSH_PUBKEY}")
  python3 "${ROOT}/scripts/inject-nura-rootfs.py" "${INJECT_ARGS[@]}"
  mv "${WORK}/stage/nura-rootfs-injected.img" "${WORK}/stage/nura-rootfs.img"
  INJECTED=1
fi

# ---- 6. Generate helper scripts (flash-nura.sh + install-baize-over-ssh.sh) --
INJECTED_NOTE=""
[ "${INJECTED}" = "1" ] && INJECTED_NOTE=" with pre-injected /baize"
cat > "${WORK}/stage/flash-nura.sh" <<EOF
#!/usr/bin/env bash
# Flash official Nura (${BRANCH} / ${PICKED_UI}) mainline kernel & drivers${INJECTED_NOTE} onto ${DEVICE}.
# Dry-run by default; set GO=1 to execute.
set -euo pipefail
cd "\$(dirname "\$0")"

command -v fastboot >/dev/null 2>&1 || { echo "fastboot not found on PATH" >&2; exit 1; }
if [ -z "\${GO:-}" ]; then
  echo "dry-run (GO=1 to flash) — plan for ${DEVICE}:"
  [ -f boot/nura-boot.img ] && echo "  flash 1: boot     <- boot/nura-boot.img"
  echo "  flash 2: userdata <- nura-rootfs.img ($([ "${INJECTED}" = "1" ] && echo "pre-injected with /baize + baize.service + USB SSH" || echo "clean Nura base"))"
  if [ "${INJECTED}" = "1" ]; then
    echo "  next   : reboot -> boots straight into Baize Phone Shell (USB SSH ready at root@172.16.42.1)"
  else
    echo "  next   : reboot, enable SSH on Nura (172.16.42.1), then run ./install-baize-over-ssh.sh"
  fi
  exit 0
fi

ATTACHED="\$(fastboot devices 2>/dev/null || true)"
COUNT="\$(printf '%s\n' "\${ATTACHED}" | grep -c . || true)"
[ "\${COUNT}" = "1" ] || { echo "refusing: expected 1 fastboot device, found \${COUNT}" >&2; exit 1; }
PROD="\$(fastboot getvar product 2>&1 | sed -n 's/^product:[[:space:]]*//p' | head -n1 | tr -d '\r')"
if [ -n "\${PROD}" ] && [ "\${PROD}" != "${SHORT_CODE}" ] && [ "\${PROD}" != "${DEVICE}" ] && [ "\${FORCE_PRODUCT:-}" != "1" ]; then
  echo "refusing: connected fastboot product='\${PROD}' does not match target '${DEVICE}' ('${SHORT_CODE}'); set FORCE_PRODUCT=1 to override" >&2
  exit 1
fi

if command -v sha256sum >/dev/null 2>&1; then sha256sum -c SHA256SUMS; else shasum -a 256 -c SHA256SUMS; fi
[ -f boot/nura-boot.img ] && fastboot flash boot boot/nura-boot.img
fastboot flash userdata nura-rootfs.img
fastboot reboot
if [ "${INJECTED}" = "1" ]; then
  echo "Flashed turnkey Baize+Nura image! Wait ~30s for Baize Phone Shell to light up (USB SSH: ssh root@172.16.42.1)."
else
  echo "Flashed Nura base! Wait ~30s for USB networking (172.16.42.1), then run ./install-baize-over-ssh.sh"
fi
EOF
chmod 755 "${WORK}/stage/flash-nura.sh"

cat > "${WORK}/stage/install-baize-over-ssh.sh" <<EOF
#!/usr/bin/env bash
# Push or update baize-overlay.tar.gz inside /baize over USB SSH (172.16.42.1)
# and enable host-supervised baize.service (systemd) or /etc/init.d/baize (OpenRC).
# Preserves all Nura hardware daemons (USB SSH, Wi-Fi, 4G modem, audio, qbootctl).
set -euo pipefail
cd "\$(dirname "\$0")"
TARGET="\${1:-root@172.16.42.1}"

echo "==> Uploading baize-overlay.tar.gz to \${TARGET}:/tmp/"
scp baize-overlay.tar.gz "\${TARGET}:/tmp/baize-overlay.tar.gz"
echo "==> Installing /baize and enabling host-supervised baize service"
ssh -t "\${TARGET}" '
  set -e
  SUDO=""; [ "\$(id -u)" = "0" ] || SUDO="sudo"
  \$SUDO mkdir -p /baize
  \$SUDO tar -xzf /tmp/baize-overlay.tar.gz -C /baize
  \$SUDO rm -f /tmp/baize-overlay.tar.gz
  if [ -d /etc/systemd/system ]; then
    \$SUDO tee /etc/systemd/system/baize.service >/dev/null <<UNIT
[Unit]
Description=Baize Agent-Native Personal OS (Phone/Terminal Shell)
After=local-fs.target systemd-udev-settle.service network.target rmtfs.service tqftpserv.service
Wants=network.target
Conflicts=getty@tty1.service display-manager.service tinydm.service

[Service]
Type=simple
ExecStart=/baize/usr/libexec/baize-host-entry
Restart=always
RestartSec=2s
TTYPath=/dev/tty1
TTYReset=yes
TTYVHangup=yes
StandardOutput=journal
StandardError=journal

[Install]
WantedBy=multi-user.target
UNIT
    for dm in display-manager tinydm phosh greetd gdm sddm lightdm; do
      \$SUDO systemctl disable --now "\${dm}.service" 2>/dev/null || true
      \$SUDO systemctl mask "\${dm}.service" 2>/dev/null || true
    done
    \$SUDO systemctl daemon-reload
    \$SUDO systemctl enable --now baize.service
    echo "Baize started under systemd (baize.service)! Check: journalctl -u baize -f"
  elif [ -d /etc/init.d ]; then
    \$SUDO tee /etc/init.d/baize >/dev/null <<RC
#!/sbin/openrc-run
description="Baize Agent-Native Personal OS"
command="/baize/usr/libexec/baize-host-entry"
command_background="yes"
pidfile="/run/baize-host-entry.pid"
depend() { need localmount; after net udev rmtfs; }
RC
    \$SUDO chmod 755 /etc/init.d/baize
    \$SUDO rc-update add baize default
    \$SUDO rc-service baize restart
    echo "Baize started under OpenRC (/etc/init.d/baize)!"
  else
    echo "FATAL: unsupported host init system" >&2; exit 1
  fi
'
EOF
chmod 755 "${WORK}/stage/install-baize-over-ssh.sh"

cat > "${WORK}/stage/README.txt" <<EOF
baize + Nura (${BRANCH} / ${PICKED_UI} / ${LATEST_TS}) — ${DEVICE}
Status: $([ "${CERTIFIED}" = "1" ] && echo "Committed device profile" || echo "EXPERIMENTAL — verify hardware nodes via baize-hwcheck")
Offline Injection: $([ "${INJECTED}" = "1" ] && echo "ENABLED (1-step turnkey flash -> boots straight into Baize)" || echo "DISABLED (run ./install-baize-over-ssh.sh after boot)")

Contents:
  boot/nura-boot.img         Official open-source Nura mainline boot image (if split)
  nura-rootfs.img            Official Nura rootfs ($([ "${INJECTED}" = "1" ] && echo "with pre-injected /baize + baize.service + USB SSH" || echo "stock base"))
  baize-overlay.tar.gz       Universal baize ARM64 userland + baize-host-entry
  flash-nura.sh              Flash via fastboot (GO=1 ./flash-nura.sh)
  install-baize-over-ssh.sh  Push/update /baize over USB SSH (172.16.42.1)

Quick Start:
  1. shasum -a 256 -c SHA256SUMS
  2. Put ${DEVICE} into fastboot mode -> GO=1 ./flash-nura.sh
  3. Wait ~30s -> $([ "${INJECTED}" = "1" ] && echo "Baize Phone Shell boots directly! USB SSH ready at: ssh root@172.16.42.1" || echo "Connect via USB SSH (172.16.42.1) -> ./install-baize-over-ssh.sh")
  4. Verify hardware receipt over SSH:
     ssh root@172.16.42.1 'chroot /baize /usr/bin/baize-hwcheck --profile /etc/aginx/device.toml --markdown'
  5. Open Settings app on phone to set your own LLM API Key (BYOK)

Rollback to Nura GUI:
  ssh root@172.16.42.1 'systemctl disable --now baize && systemctl unmask display-manager tinydm && systemctl start display-manager'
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
(cd "${WORK}" && zip -r -1 "${OUT_ABS}" "${NAME}" >/dev/null)
(cd "$(dirname "${OUT_ABS}")" && ${SHA_CMD} "$(basename "${OUT_ABS}")" > "$(basename "${OUT_ABS}").sha256")
echo "==> Done: ${OUT_ABS} ($(du -h "${OUT_ABS}" | awk '{print $1}'))"
cat "${OUT_ABS}.sha256"
