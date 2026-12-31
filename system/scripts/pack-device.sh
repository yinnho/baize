#!/usr/bin/env bash
# pack-device.sh — Overlay a device BSP (`system/devices/<codename>/`) onto a
# universal `baize-platform-aarch64.tar.gz` bundle (D14).
#
# Porters DO NOT need to compile the Rust workspace or possess `.local/` assets.
#
# Usage:
#   ./system/scripts/pack-device.sh <codename> [options]
#
# Options:
#   --platform <tar.gz>    Universal platform bundle (default: system/out/baize-platform-aarch64.tar.gz)
#   --out <tar.gz>         Output rootfs tarball (default: system/out/baize-<codename>-rootfs.tar.gz)
#   --modules-dir <dir>    Optional directory containing `<mod>.ko` listed in devices/<codename>/modules.txt
#   --firmware-dir <dir>   Optional directory copied into /lib/firmware/
#   --diting <bin>         Optional ARM64 `diting` binary installed at /var/bin/diting (+ unit)
#   --cam-bin <bin>        Optional Tier 3 camera backend installed at /usr/bin/aginx-cam-shot
#   --skip-hwcheck         Skip host baize-hwcheck (only for minimal non-Rust environments)
#   -h, --help             Show this help
set -euo pipefail

if [ $# -lt 1 ] || [ "$1" = "-h" ] || [ "$1" = "--help" ]; then
  sed -n '2,20p' "$0" | sed 's/^# \{0,1\}//'
  exit 0
fi

DEVICE="$1"
shift

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
DEVDIR="${ROOT}/devices/${DEVICE}"
PLATFORM="${ROOT}/out/baize-platform-aarch64.tar.gz"
OUT="${ROOT}/out/baize-${DEVICE}-rootfs.tar.gz"
MODULES_DIR=""
FIRMWARE_DIR=""
DITING_BIN=""
CAM_BIN=""
SKIP_HWCHECK=0

while [ $# -gt 0 ]; do
  case "$1" in
    --platform)     shift; PLATFORM="${1:-}" ;;
    --out)          shift; OUT="${1:-}" ;;
    --modules-dir)  shift; MODULES_DIR="${1:-}" ;;
    --firmware-dir) shift; FIRMWARE_DIR="${1:-}" ;;
    --diting)       shift; DITING_BIN="${1:-}" ;;
    --cam-bin)      shift; CAM_BIN="${1:-}" ;;
    --skip-hwcheck) SKIP_HWCHECK=1 ;;
    -h|--help)
      sed -n '2,20p' "$0" | sed 's/^# \{0,1\}//'
      exit 0
      ;;
    *)
      echo "FATAL: unknown argument '$1'" >&2
      exit 2
      ;;
  esac
  shift
done

# ---- 1. Verify device directory & validate device.toml strictly --------------
[ -d "${DEVDIR}" ] || { echo "FATAL: unknown device '${DEVICE}' — missing ${DEVDIR}" >&2; exit 1; }
[ -f "${DEVDIR}/device.toml" ] || { echo "FATAL: missing ${DEVDIR}/device.toml" >&2; exit 1; }
[ -f "${PLATFORM}" ] || { echo "FATAL: missing platform bundle ${PLATFORM} (run ./system/scripts/pack-platform.sh or pass --platform)" >&2; exit 1; }

if [ "${SKIP_HWCHECK}" = "0" ]; then
  echo "==> Validating ${DEVDIR}/device.toml via baize-hwcheck"
  if [ -x "${ROOT}/target/release/baize-hwcheck" ]; then
    "${ROOT}/target/release/baize-hwcheck" --host-only --profile "${DEVDIR}/device.toml"
  elif command -v cargo >/dev/null 2>&1; then
    (cd "${ROOT}" && cargo run -q -p hwd --bin baize-hwcheck -- --host-only --profile "${DEVDIR}/device.toml")
  else
    echo "WARN: cargo not installed; skipping Rust schema check (CI will still enforce it)" >&2
  fi
fi

# Verify platform tarball checksum if sidecar exists
if [ -f "${PLATFORM}.sha256" ]; then
  echo "==> Verifying ${PLATFORM}.sha256"
  if command -v sha256sum >/dev/null 2>&1; then
    (cd "$(dirname "${PLATFORM}")" && sha256sum -c "$(basename "${PLATFORM}").sha256")
  else
    (cd "$(dirname "${PLATFORM}")" && shasum -a 256 -c "$(basename "${PLATFORM}").sha256")
  fi
fi

# Parse key fields from device.toml
BOOT_STYLE="$(sed -n 's/^[[:space:]]*boot_style[[:space:]]*=[[:space:]]*"\([^"]*\)".*/\1/p' "${DEVDIR}/device.toml" | head -n 1)"
DEV_TZ="$(sed -n 's/^[[:space:]]*tz[[:space:]]*=[[:space:]]*"\([^"]*\)".*/\1/p' "${DEVDIR}/device.toml" | head -n 1)"
PANEL_W="$(awk '/^\[panel\]/{in_p=1;next} /^\[/{in_p=0} in_p && /^[[:space:]]*width[[:space:]]*=/{gsub(/[^0-9]/,"",$0); print; exit}' "${DEVDIR}/device.toml")"
PANEL_H="$(awk '/^\[panel\]/{in_p=1;next} /^\[/{in_p=0} in_p && /^[[:space:]]*height[[:space:]]*=/{gsub(/[^0-9]/,"",$0); print; exit}' "${DEVDIR}/device.toml")"
PANEL_W="${PANEL_W:-0}"
PANEL_H="${PANEL_H:-0}"
DEV_TZ="${DEV_TZ:-UTC0}"

case "${BOOT_STYLE}" in
  vendor-boot|raw-boot|armbian-ride|pmos-ride) ;;
  *) echo "FATAL: unregistered boot_style='${BOOT_STYLE}' in ${DEVDIR}/device.toml" >&2; exit 1 ;;
esac

# ---- 2. Unpack universal platform bundle -------------------------------------
STAGE="$(mktemp -d "${TMPDIR:-/tmp}/baize-device-${DEVICE}.XXXXXX")"
trap 'rm -rf "${STAGE}"' EXIT
TREE="${STAGE}/root"
mkdir -p "${TREE}"

echo "==> Extracting platform bundle ${PLATFORM}"
tar -xzf "${PLATFORM}" -C "${TREE}"

[ -f "${TREE}/etc/aginx/platform.json" ] \
  || { echo "FATAL: ${PLATFORM} is missing /etc/aginx/platform.json (not a valid baize-platform bundle)" >&2; exit 1; }
[ ! -e "${TREE}/etc/aginx/device.toml" ] \
  || { echo "FATAL: platform bundle must not pre-contain /etc/aginx/device.toml (D14 violation)" >&2; exit 1; }

# ---- 3. Overlay D14 device profile & runtime configuration -------------------
mkdir -p "${TREE}/etc/aginx" "${TREE}/var/lib/aginx/units"
install -m 644 "${DEVDIR}/device.toml" "${TREE}/etc/aginx/device.toml"

HAS_DISPLAY=0
if [ "${PANEL_W}" -gt 0 ] 2>/dev/null && [ "${PANEL_H}" -gt 0 ] 2>/dev/null; then
  HAS_DISPLAY=1
  : > "${TREE}/etc/aginx/panel.on"
else
  rm -f "${TREE}/etc/aginx/panel.on"
fi

# Non-vendor-boot devices have no Android vendor adbd script — keep inittab clean
if [ "${BOOT_STYLE}" != "vendor-boot" ] && [ -f "${TREE}/etc/inittab" ]; then
  grep -v 'init\.d/adbd' "${TREE}/etc/inittab" > "${TREE}/etc/inittab.new"
  mv "${TREE}/etc/inittab.new" "${TREE}/etc/inittab"
fi

# Install device bringup scripts (non-*.md files under devices/<codename>/bringup/)
BRINGUP_COUNT=0
if [ -d "${DEVDIR}/bringup" ]; then
  for b in "${DEVDIR}"/bringup/*; do
    [ -f "${b}" ] || continue
    case "$(basename "${b}")" in *.md|README*) continue ;; esac
    install -m 755 "${b}" "${TREE}/etc/init.d/$(basename "${b}")"
    BRINGUP_COUNT=$((BRINGUP_COUNT + 1))
  done
fi

# Install ride-init entrypoint for pmos-ride / armbian-ride
if [ "${BOOT_STYLE}" = "pmos-ride" ] || [ "${BOOT_STYLE}" = "armbian-ride" ]; then
  if [ -f "${DEVDIR}/boot/ride-init" ]; then
    install -m 755 "${DEVDIR}/boot/ride-init" "${TREE}/init"
  elif [ "${BOOT_STYLE}" = "pmos-ride" ] && [ -f "${ROOT}/devices/_template/boot/ride-init" ]; then
    install -m 755 "${ROOT}/devices/_template/boot/ride-init" "${TREE}/init"
  fi
fi

# ---- 4. Generate default aginx-svcd runtime units (adapted to ShellMode) -----
cat > "${TREE}/var/lib/aginx/units/aginx-secretd.toml" <<'EOF'
[unit]
name = "aginx-secretd"

[service]
cmd = "/var/bin/aginx-secretd"
args = []
type = "simple"
EOF

cat > "${TREE}/var/lib/aginx/units/aginx-agent.toml" <<EOF
[unit]
name = "aginx-agent"

[service]
cmd = "/var/bin/aginx-agent"
args = ["serve", "--socket", "/run/aginx-agent.sock", "--home", "/home"]
env_file = "/etc/aginx/env"
envs = ["AGINX_HOME=/home", "BAIZE_HOME=/home", "TZ=${DEV_TZ}"]
requires_weak = ["aginx-secretd"]
type = "simple"
EOF

cat > "${TREE}/var/lib/aginx/units/aginx-channels.toml" <<EOF
[unit]
name = "aginx-channels"

[service]
cmd = "/var/bin/aginx-channels"
args = ["daemon"]
env_file = "/etc/aginx/env"
envs = ["AGINX_HOME=/home", "TZ=${DEV_TZ}"]
type = "simple"
EOF

cat > "${TREE}/var/lib/aginx/units/aginx-gateway.toml" <<EOF
[unit]
name = "aginx-gateway"

[service]
cmd = "/var/bin/aginx-gateway"
args = ["-c", "/etc/aginx/config.toml"]
env_file = "/etc/aginx/env"
envs = ["AGINX_DATA_DIR=/var/lib/aginx/gateway", "AGINX_HOME=/home", "BAIZE_HOME=/home", "TZ=${DEV_TZ}"]
requires_weak = ["aginx-agent", "aginx-secretd"]
type = "simple"
EOF

if [ "${HAS_DISPLAY}" = "1" ]; then
  cat > "${TREE}/var/lib/aginx/units/aginx-term.toml" <<EOF
[unit]
name = "aginx-term"

[service]
cmd = "/var/bin/aginx-term"
args = []
env_file = "/etc/aginx/env"
envs = ["AGINX_HOME=/home", "BAIZE_HOME=/home", "TZ=${DEV_TZ}"]
requires_weak = ["aginx-agent"]
type = "simple"
EOF
fi

# ---- 5. Optional hardware/engine overlays ------------------------------------
if [ -n "${MODULES_DIR}" ]; then
  [ -d "${MODULES_DIR}" ] || { echo "FATAL: --modules-dir '${MODULES_DIR}' not found" >&2; exit 1; }
  mkdir -p "${TREE}/lib/modules"
  if [ -f "${DEVDIR}/modules.txt" ]; then
    while IFS= read -r mod; do
      mod="$(printf '%s' "${mod}" | sed 's/#.*//' | tr -d '[:space:]')"
      [ -n "${mod}" ] || continue
      if [ -f "${MODULES_DIR}/${mod}.ko" ]; then
        cp "${MODULES_DIR}/${mod}.ko" "${TREE}/lib/modules/"
      elif [ -f "${MODULES_DIR}/${mod}" ]; then
        cp "${MODULES_DIR}/${mod}" "${TREE}/lib/modules/"
      else
        echo "FATAL: module '${mod}' listed in ${DEVDIR}/modules.txt missing from ${MODULES_DIR}" >&2
        exit 1
      fi
    done < "${DEVDIR}/modules.txt"
  else
    cp -R "${MODULES_DIR}/." "${TREE}/lib/modules/"
  fi
fi

if [ -n "${FIRMWARE_DIR}" ]; then
  [ -d "${FIRMWARE_DIR}" ] || { echo "FATAL: --firmware-dir '${FIRMWARE_DIR}' not found" >&2; exit 1; }
  mkdir -p "${TREE}/lib/firmware"
  cp -R "${FIRMWARE_DIR}/." "${TREE}/lib/firmware/"
fi

if [ -n "${DITING_BIN}" ]; then
  [ -f "${DITING_BIN}" ] || { echo "FATAL: --diting '${DITING_BIN}' not found" >&2; exit 1; }
  install -m 755 "${DITING_BIN}" "${TREE}/var/bin/diting"
  DITING_TZ="${DEV_TZ}"
  [ "${DITING_TZ}" = "CST-8" ] && DITING_TZ="Asia/Shanghai"
  cat > "${TREE}/var/lib/aginx/units/diting.toml" <<EOF
[unit]
name = "diting"

[service]
cmd = "/var/bin/diting"
args = ["--ui-compositor=/run/diting-ui.sock", "--font-dir", "/usr/share/fonts/host"]
envs = ["DITING_BIND=127.0.0.1:8089", "LANG=zh_CN.UTF-8", "TZ=${DITING_TZ}"]
type = "simple"
EOF
fi

ZIG="$(command -v zig || true)"
[ -z "${ZIG}" ] && [ -x /opt/homebrew/bin/zig ] && ZIG=/opt/homebrew/bin/zig
if [ -n "${CAM_BIN}" ]; then
  [ -f "${CAM_BIN}" ] || { echo "FATAL: --cam-bin '${CAM_BIN}' not found" >&2; exit 1; }
  install -m 755 "${CAM_BIN}" "${TREE}/usr/bin/aginx-cam-shot"
elif [ -d "${DEVDIR}/cam" ] && [ -x "${ROOT}/scripts/build-cam.sh" ] && [ -n "${ZIG}" ] && [ -x "${ZIG}" ]; then
  echo "==> Building device camera backend from ${DEVDIR}/cam"
  ZIG="${ZIG}" "${ROOT}/scripts/build-cam.sh" "${DEVDIR}/cam"
  install -m 755 "${ROOT}/out/cam/aginx-cam-shot" "${TREE}/usr/bin/aginx-cam-shot"
  [ -x "${ROOT}/out/cam/raw2jpg" ] && install -m 755 "${ROOT}/out/cam/raw2jpg" "${TREE}/bin/raw2jpg"
fi

# ---- 6. Stamp version & device-pack receipt, then emit tarball ---------------
PACK_DATE="$(date -u +%Y-%m-%d)"
PLAT_REV="$(sed -n 's/.*"commit":[[:space:]]*"\([^"]*\)".*/\1/p' "${TREE}/etc/aginx/platform.json" | head -n 1)"
PLAT_REV="${PLAT_REV:-unknown}"
echo "baize ${DEVICE} ${PLAT_REV} ${PACK_DATE} ${BOOT_STYLE}" > "${TREE}/etc/aginx-version"

cat > "${TREE}/etc/aginx/device-pack.json" <<EOF
{
  "schema": "baize.device_pack.v1",
  "device": "${DEVICE}",
  "boot_style": "${BOOT_STYLE}",
  "shell_mode": "$([ "${HAS_DISPLAY}" = "1" ] && echo phone || echo terminal)",
  "bringup_scripts": ${BRINGUP_COUNT},
  "platform_commit": "${PLAT_REV}",
  "packed_at_utc": "$(date -u +%Y-%m-%dT%H:%M:%SZ)"
}
EOF

find "${TREE}" -name '.DS_Store' -delete 2>/dev/null || true

mkdir -p "$(dirname "${OUT}")"
OUT_ABS="$(cd "$(dirname "${OUT}")" && pwd)/$(basename "${OUT}")"
echo "==> Packing ${OUT_ABS}"
COPYFILE_DISABLE=1 tar -czf "${OUT_ABS}" -C "${TREE}" .

if command -v sha256sum >/dev/null 2>&1; then
  (cd "$(dirname "${OUT_ABS}")" && sha256sum "$(basename "${OUT_ABS}")" > "$(basename "${OUT_ABS}").sha256")
else
  (cd "$(dirname "${OUT_ABS}")" && shasum -a 256 "$(basename "${OUT_ABS}")" > "$(basename "${OUT_ABS}").sha256")
fi

echo "==> Done: ${OUT_ABS} ($(du -h "${OUT_ABS}" | awk '{print $1}'))"
cat "${OUT_ABS}.sha256"
echo ""
echo "Next steps on target device (${DEVICE}, boot_style=${BOOT_STYLE}):"
if [ "${BOOT_STYLE}" = "pmos-ride" ] || [ "${BOOT_STYLE}" = "armbian-ride" ]; then
  echo "  1. Extract onto host root partition: mkdir -p /baize && tar -xzf $(basename "${OUT_ABS}") -C /baize"
  echo "  2. Boot with kernel cmdline:         init=/baize/init (auto-falls back to host /sbin/init on any failure)"
fi
echo "  3. Certify live hardware receipt:    /usr/bin/baize-hwcheck --markdown"
