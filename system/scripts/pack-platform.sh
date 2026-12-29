#!/usr/bin/env bash
# pack-platform.sh — Build the device-agnostic `baize-platform-aarch64.tar.gz` bundle (D14).
#
# Zero `.local/` dependencies, zero proprietary vendor blobs, zero machine strings.
# External phone/board porters consume this bundle via `pack-device.sh <codename>`
# without ever needing to compile the Rust platform workspace.
#
# Usage:
#   ./system/scripts/pack-platform.sh [options]
#
# Options:
#   --profile <core|full>   core (default): L0 + agent + term + channels + secretd + hwcheck
#                           full: core + voice + qr + update + netgate + fg + dy + shop
#   --out <path>            Output tarball (default: system/out/baize-platform-aarch64.tar.gz)
#   --skip-build            Reuse existing target/aarch64-unknown-linux-musl/release/* bins
#   --no-c-helpers          Skip compiling open-source C helpers from system/rootfs/src/
#   --offline               Do not download cacert.pem if missing (use cached copy if present)
#   -h, --help              Show this help
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
REPO_ROOT="$(cd "${ROOT}/.." && pwd)"
RECIPE="${ROOT}/rootfs"
TARGET_TRIPLE="aarch64-unknown-linux-musl"
TARGET_DIR="${ROOT}/target/${TARGET_TRIPLE}/release"

PROFILE="core"
OUT="${ROOT}/out/baize-platform-aarch64.tar.gz"
SKIP_BUILD=0
NO_C_HELPERS=0
OFFLINE=0

while [ $# -gt 0 ]; do
  case "$1" in
    --profile)
      shift; PROFILE="${1:-}"
      case "${PROFILE}" in core|full) ;; *) echo "FATAL: --profile must be core or full" >&2; exit 2 ;; esac
      ;;
    --out)
      shift; OUT="${1:-}"
      [ -n "${OUT}" ] || { echo "FATAL: --out requires a path" >&2; exit 2; }
      ;;
    --skip-build) SKIP_BUILD=1 ;;
    --no-c-helpers) NO_C_HELPERS=1 ;;
    --offline) OFFLINE=1 ;;
    -h|--help)
      sed -n '2,18p' "$0" | sed 's/^# \{0,1\}//'
      exit 0
      ;;
    *)
      echo "FATAL: unknown argument '$1'" >&2
      exit 2
      ;;
  esac
  shift
done

# ---- 1. Cross-compile Rust platform binaries (aarch64-unknown-linux-musl) ----
CORE_PKGS=(
  -p aginx-svc
  -p aginx-pkg
  -p aginx-download
  -p aginx-done
  -p aginx-secret
  -p hwd
  -p aginx-router
  -p aginx-agent
  -p aginx-term
  -p channels
)

EXTRA_PKGS=(
  -p aginx-voice
  -p aginx-qr
  -p aginx-update
  -p aginx-netgate
  -p aginx-fg
  -p aginx-dy
  -p aginx-shop
)

BUILD_PKGS=("${CORE_PKGS[@]}")
if [ "${PROFILE}" = "full" ]; then
  BUILD_PKGS+=("${EXTRA_PKGS[@]}")
fi

if [ "${SKIP_BUILD}" = "0" ]; then
  echo "==> Building Rust platform binaries (${PROFILE}, ${TARGET_TRIPLE})"
  if command -v cargo-zigbuild >/dev/null 2>&1; then
    (cd "${ROOT}" && cargo zigbuild --release --target "${TARGET_TRIPLE}" "${BUILD_PKGS[@]}")
  elif [ "$(uname -s)" = "Linux" ]; then
    (cd "${ROOT}" && cargo build --release --target "${TARGET_TRIPLE}" "${BUILD_PKGS[@]}")
  else
    echo "FATAL: cross-compiling to ${TARGET_TRIPLE} on $(uname -s) requires cargo-zigbuild (brew install zig cargo-zigbuild)" >&2
    exit 1
  fi
fi

# ---- 2. Stage clean device-agnostic rootfs tree ------------------------------
STAGE="$(mktemp -d "${TMPDIR:-/tmp}/baize-platform.XXXXXX")"
trap 'rm -rf "${STAGE}"' EXIT
TREE="${STAGE}/root"

mkdir -p \
  "${TREE}/bin" \
  "${TREE}/sbin" \
  "${TREE}/dev" \
  "${TREE}/proc" \
  "${TREE}/sys" \
  "${TREE}/tmp" \
  "${TREE}/run" \
  "${TREE}/root" \
  "${TREE}/home" \
  "${TREE}/etc/aginx/svc.d" \
  "${TREE}/etc/init.d" \
  "${TREE}/etc/ssl/certs" \
  "${TREE}/usr/bin" \
  "${TREE}/usr/libexec/aginx" \
  "${TREE}/var/bin" \
  "${TREE}/var/log/aginx-svc" \
  "${TREE}/var/lib/aginx/units" \
  "${TREE}/var/lib/aginx/pkgfiles" \
  "${TREE}/var/lib/aginx/stamps" \
  "${TREE}/var/lib/aginx/skills"

# Base recipe: busybox, /etc (strictly NO device.toml, NO panel.on), scripts, libexec
install -m 755 "${RECIPE}/busybox" "${TREE}/bin/busybox"
cp -R "${RECIPE}/etc/." "${TREE}/etc/"
rm -f "${TREE}/etc/aginx/device.toml" "${TREE}/etc/aginx/panel.on"
chmod 600 "${TREE}/etc/shadow"
cp -R "${RECIPE}/usr/bin/." "${TREE}/usr/bin/"
cp -R "${RECIPE}/libexec/aginx/." "${TREE}/usr/libexec/aginx/"
chmod 755 "${TREE}"/etc/init.d/* 2>/dev/null || true
chmod 755 "${TREE}/usr/bin/aginx-sys-status" "${TREE}/usr/bin/aginx-backup" "${TREE}/usr/bin/aginx-log-trim" 2>/dev/null || true
chmod 755 "${TREE}/usr/libexec/aginx/net-watch" "${TREE}/usr/libexec/aginx/net-rejoin" "${TREE}/usr/libexec/aginx/net-timesync" 2>/dev/null || true

# Verify L0 svc.d invariant (1 unit: aginx-net-watch.toml only)
L0_SVC_COUNT="$(find "${TREE}/etc/aginx/svc.d" -maxdepth 1 -type f | wc -l | tr -d ' ')"
[ "${L0_SVC_COUNT}" = "1" ] \
  || { echo "FATAL: etc/aginx/svc.d must have 1 unit (found ${L0_SVC_COUNT})" >&2; exit 1; }

# Clean open-source /home seed (HOME-PHASE Seed — zero private memory/keys)
if [ -d "${ROOT}/home" ]; then
  cp -R "${ROOT}/home/." "${TREE}/home/"
fi
if [ -d "${REPO_ROOT}/seed" ]; then
  mkdir -p "${TREE}/usr/share/baize/seed"
  cp -R "${REPO_ROOT}/seed/." "${TREE}/usr/share/baize/seed/"
fi
# Personality shell CLI (`baize`, `baize-day`, `baize-k`, etc.)
if [ -d "${REPO_ROOT}/bin" ]; then
  for bf in "${REPO_ROOT}"/bin/baize*; do
    [ -f "${bf}" ] || continue
    install -m 755 "${bf}" "${TREE}/usr/bin/$(basename "${bf}")"
  done
fi

# Curated busybox applet symlinks (rcS runs `busybox --install -s /bin` on boot)
APPLETS="[ awk blkid cat chmod chown clear cp cut date dd df dmesg echo env \
expr false fdisk find free getty grep gunzip gzip head hostname id insmod ip \
kill less ln ls lsmod mkdir mknod more mount mv nc netstat nice passwd \
pidof ping printf ps renice rm rmdir route sed setsid sh sleep sort \
start-stop-daemon stat su switch_root sync tail tar telnet test top touch tr \
true umount uname uniq uptime vi wc wget which whoami xargs zcat"
for a in ${APPLETS}; do
  ln -sf busybox "${TREE}/bin/${a}"
done
ln -sf ../bin/busybox "${TREE}/sbin/init"
ln -sf ../bin/busybox "${TREE}/sbin/reboot"
ln -sf ../bin/busybox "${TREE}/sbin/poweroff"
ln -sf ../bin/busybox "${TREE}/sbin/ifconfig"

# ---- 3. Install compiled Rust platform binaries ------------------------------
INSTALLED_BINS=()
install_bin() {
  local src="${TARGET_DIR}/$1"
  local dst="${TREE}/$2"
  [ -x "${src}" ] || { echo "FATAL: missing compiled binary ${src}" >&2; exit 1; }
  install -m 755 "${src}" "${dst}"
  INSTALLED_BINS+=("$2")
}

# L0 base plumbing (/usr/bin + /usr/libexec/aginx)
install_bin "aginx-svcd"     "usr/libexec/aginx/aginx-svcd"
install_bin "aginx-svc"      "usr/bin/aginx-svc"
install_bin "aginx-boot-ok"  "usr/bin/aginx-boot-ok"
install_bin "aginx-pkg"      "usr/bin/aginx-pkg"
install_bin "aginx-download" "usr/bin/aginx-download"
install_bin "aginx-done"     "usr/bin/aginx-done"
install_bin "aginx-secret"   "usr/bin/aginx-secret"
install_bin "baize-hwcheck"  "usr/bin/baize-hwcheck"

# Core Baize runtime (/var/bin — matches live unit paths)
install_bin "aginx"          "var/bin/aginx"
install_bin "aginx-agent"    "var/bin/aginx-agent"
install_bin "aginx-term"     "var/bin/aginx-term"
install_bin "aginx-channels" "var/bin/aginx-channels"
install_bin "aginx-secretd"  "var/bin/aginx-secretd"

if [ "${PROFILE}" = "full" ]; then
  install_bin "aginx-voice"    "var/bin/aginx-voice"
  install_bin "aginx-qr"       "var/bin/aginx-qr"
  install_bin "aginx-update"   "var/bin/aginx-update"
  install_bin "aginx-netgate"  "var/bin/aginx-netgate"
  install_bin "aginx-fg"       "var/bin/aginx-fg"
  install_bin "aginx-dy"       "var/bin/aginx-dy"
  install_bin "aginx-shop"     "var/bin/aginx-shop"
fi

# ---- 4. Compile open-source C hardware helpers (zero .local/ deps) -----------
ZIG="$(command -v zig || true)"
[ -z "${ZIG}" ] && [ -x /opt/homebrew/bin/zig ] && ZIG=/opt/homebrew/bin/zig
if [ "${NO_C_HELPERS}" = "0" ] && [ -n "${ZIG}" ] && [ -x "${ZIG}" ]; then
  echo "==> Compiling open-source C helpers with ${ZIG}"
  "${ZIG}" cc -target aarch64-linux-musl -static -O2 -s -o "${TREE}/usr/bin/aginx-reboot"    "${RECIPE}/src/reboot2.c"
  "${ZIG}" cc -target aarch64-linux-musl -static -O2 -s -o "${TREE}/usr/bin/aginx-panel-off" "${RECIPE}/src/paneloff.c"
  "${ZIG}" cc -target aarch64-linux-musl -static -O2 -s -o "${TREE}/bin/wdt"                 "${RECIPE}/src/wdt.c"
  "${ZIG}" cc -target aarch64-linux-musl -static -O2 -s -o "${TREE}/bin/rtcal"               "${RECIPE}/src/rtcal.c"
  "${ZIG}" cc -target aarch64-linux-musl -static -O2 -s -o "${TREE}/usr/bin/aginx-net-scan"  "${RECIPE}/src/nlscan.c"
  "${ZIG}" cc -target aarch64-linux-musl -static -O2 -s -DNETJOIN_DEFAULT_SPLIT \
                                                        -o "${TREE}/usr/bin/aginx-net-join"  "${RECIPE}/src/wifi-join.c"
  "${ZIG}" cc -target aarch64-linux-musl -static -O2 -s -o "${TREE}/bin/snd-cap"             "${RECIPE}/src/snd-cap.c"
  "${ZIG}" cc -target aarch64-linux-musl -static -O2 -s -o "${TREE}/bin/snd-play"            "${RECIPE}/src/snd-play.c"
  "${ZIG}" cc -target aarch64-linux-musl -static -O2 -s -o "${TREE}/bin/snd-mixer"           "${RECIPE}/src/snd-mixer.c"
  "${ZIG}" cc -target aarch64-linux-musl -static -O2 -s -o "${TREE}/bin/i2c-reg"             "${RECIPE}/src/i2c-reg.c"
  INSTALLED_BINS+=(
    "usr/bin/aginx-reboot" "usr/bin/aginx-panel-off" "usr/bin/aginx-net-scan"
    "usr/bin/aginx-net-join" "bin/wdt" "bin/rtcal"
    "bin/snd-cap" "bin/snd-play" "bin/snd-mixer" "bin/i2c-reg"
  )
else
  echo "==> Skipping C helpers (NO_C_HELPERS=${NO_C_HELPERS}, zig='${ZIG}')"
fi

# ---- 5. TLS CA bundle --------------------------------------------------------
mkdir -p "${ROOT}/out"
CACERT="${ROOT}/out/cacert.pem"
if [ ! -s "${CACERT}" ] && [ -s "${ROOT}/.local/assets/cacert.pem" ]; then
  cp "${ROOT}/.local/assets/cacert.pem" "${CACERT}"
fi
if [ ! -s "${CACERT}" ] && [ "${OFFLINE}" = "0" ]; then
  echo "==> Fetching CA bundle from curl.se"
  curl -fsSL --max-time 60 -o "${CACERT}" https://curl.se/ca/cacert.pem || rm -f "${CACERT}"
fi
if [ -s "${CACERT}" ]; then
  install -m 644 "${CACERT}" "${TREE}/etc/ssl/certs/ca-certificates.crt"
  ln -sf certs/ca-certificates.crt "${TREE}/etc/ssl/cert.pem"
else
  echo "WARN: no cacert.pem staged (HTTPS outbound will require installing /etc/ssl/certs/ca-certificates.crt)" >&2
fi

# ---- 6. Write platform.json manifest & pack tarball --------------------------
GIT_REV="$(git -C "${REPO_ROOT}" rev-parse --short HEAD 2>/dev/null || echo unknown)"
BUILD_DATE="$(date -u +%Y-%m-%dT%H:%M:%SZ)"

BINS_JSON=""
for b in "${INSTALLED_BINS[@]}"; do
  [ -n "${BINS_JSON}" ] && BINS_JSON="${BINS_JSON},"
  BINS_JSON="${BINS_JSON}\"${b}\""
done

cat > "${TREE}/etc/aginx/platform.json" <<EOF
{
  "schema": "baize.platform.v1",
  "commit": "${GIT_REV}",
  "built_at_utc": "${BUILD_DATE}",
  "target": "${TARGET_TRIPLE}",
  "profile": "${PROFILE}",
  "binaries": [${BINS_JSON}]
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
