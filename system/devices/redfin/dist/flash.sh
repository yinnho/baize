#!/usr/bin/env bash
# flash.sh — baize Phone Edition turnkey device package for Google Pixel 5 (redfin).
#
# Deterministic fresh-install flash. Dry-run by default; GO=1 executes.
# Safety gates:
#   1. SHA256SUMS verification over every payload image
#   2. Exactly one fastboot device attached
#   3. `fastboot getvar product` MUST equal "redfin"
#   4. Crash-safe order: userdata first, vendor_boot last (commit point), then reboot
set -euo pipefail

cd "$(dirname "$0")"

DEVICE="redfin"
ROOTFS="rootfs.img"
VENDOR_BOOT="boot/vendor_boot.img"
STOCK_VB="boot/vendor_boot.stock.img"

say() { printf '%s\n' "$*"; }

sha_verify() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum -c SHA256SUMS
  elif command -v shasum >/dev/null 2>&1; then
    shasum -a 256 -c SHA256SUMS
  else
    say "no sha256sum/shasum on PATH — cannot verify payload integrity" >&2
    return 1
  fi
}

recover_hint() {
  say ""
  say "Recovery: fastboot flash vendor_boot ${STOCK_VB} && fastboot reboot"
  say "returns Pixel 5 to its stock boot chain. Re-running this script is safe."
}
trap recover_hint ERR

command -v fastboot >/dev/null 2>&1 || { say "fastboot not on PATH (install Android platform-tools)" >&2; exit 1; }

if [ -z "${GO:-}" ]; then
  say "baize (redfin / Google Pixel 5) — dry-run (set GO=1 to flash):"
  say "  verify  : SHA256SUMS over payload"
  say "  gate    : exactly 1 fastboot device, getvar product == ${DEVICE}"
  say "  flash 1 : userdata    <- ${ROOTFS}"
  say "  flash 2 : vendor_boot <- ${VENDOR_BOOT} (commit point)"
  say "  reboot  : boots straight into baize Phone Desktop (DRM + Turnip GPU + diting)"
  say "  after   : connect Wi-Fi -> open Settings app to configure your own LLM API Key"
  exit 0
fi

say "==> verify payload"
sha_verify

ATTACHED="$(fastboot devices 2>/dev/null || true)"
COUNT="$(printf '%s\n' "${ATTACHED}" | grep -c . || true)"
[ "${COUNT}" = "1" ] || {
  say "refusing: expected exactly 1 fastboot device, found ${COUNT}:" >&2
  printf '%s\n' "${ATTACHED:-  (none)}" >&2
  exit 1
}

PRODUCT="$(fastboot getvar product 2>&1 | sed -n 's/^product: //p' | head -1 | tr -d '[:space:]')"
[ "${PRODUCT}" = "${DEVICE}" ] || {
  say "refusing: device reports product '${PRODUCT}', this package is for '${DEVICE}'" >&2
  exit 1
}
say "gate ok: product=${PRODUCT}"

say "==> flash userdata (${ROOTFS})"
fastboot flash userdata "${ROOTFS}"

say "==> flash vendor_boot (commit point)"
fastboot flash vendor_boot "${VENDOR_BOOT}"

say "==> reboot"
fastboot reboot

trap - ERR
say ""
say "done! Pixel 5 will expand userdata on first boot (~30-60s) and launch baize Phone Desktop."
say "Next steps (see SKILL.md):"
say "  1. Configure Wi-Fi (/etc/wifi.conf via adb, or QR pairing)"
say "  2. Tap the built-in Settings app on the phone to set your own LLM API Key & optional Proxy"
say "  3. Verify hardware with: adb shell '/usr/bin/baize-hwcheck --profile /etc/aginx/device.toml --markdown'"
