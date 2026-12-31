---
name: install-baize
description: Install baize (白泽) — Pure-Rust Agent-Native Personal OS — onto a connected Google Pixel 5 (redfin), any Nura/postmarketOS mainline Android phone (20+ models via pack-pmos-image.sh), or an ARM64 Linux SBC/server. Use whenever the user asks to install baize, flash baize onto an old phone, set up 白泽 OS on Pixel 5 / OnePlus 6 / 6T / Pixel 3a / POCO F1 / Linux box, or "装白泽" / "刷白泽系统".
---

# Install `baize` (白泽) Skill

You are installing **baize** (`https://github.com/yinnho/baize`) onto a user's physical device. The canonical, full step-by-step state machine lives in [`INSTALL.md`](../../INSTALL.md) (raw URL: `https://raw.githubusercontent.com/yinnho/baize/master/INSTALL.md`). Always read `INSTALL.md` in full before taking any write action.

## Hard Safety Rules (Non-Negotiable)

1. **Single-device & product gate**: Never guess when `fastboot devices` or `adb devices` lists more than 1 device. Stop and confirm the exact serial/model with the user.
2. **Explicit human confirmation before destructive writes**: Before any `fastboot oem/flashing unlock`, `fastboot flash`, `dd`, or partition wipe, explain clearly that device data will be erased and wait for explicit user confirmation.
3. **Mandatory SHA-256 verification**: Verify every downloaded archive/image (`shasum -a 256 -c` or `sha256sum -c`) before flashing or unpacking. Abort on mismatch.
4. **Zero secrets in repo or logs**: Open-source `baize` ships with zero API keys (BYOK). Never write user API keys, Wi-Fi passwords, or SSH keys into git or echo them in final summaries; store them only on-device (`chmod 600` `/etc/aginx/env` or the on-device Settings app).
5. **Never edit `system/crates/` during installation**: Use prebuilt GitHub Release artifacts and the repo's packaging scripts.

## Fast Decision Tree

1. **Probe host tools & connected devices** (`fastboot`, `adb`, `ssh`, `curl`, `unzip`, `xz`, `git`, `python3`, `debugfs`/`e2fsprogs`; `fastboot devices`, `adb devices -l`). If nothing is attached, ask for the exact device model (or SSH target) and confirm backup status.
2. **Route 1 — Google Pixel 5 (`redfin`)** (~3 min):
   - Download `baize-redfin-0.2.0.zip` + `.sha256` from Release `redfin-v0.2.0` (`https://duphub.com/releases/baize/redfin-v0.2.0/` or `https://github.com/yinnho/baize/releases/tag/redfin-v0.2.0`).
   - Verify zip SHA-256 and inner `SHA256SUMS`.
   - Run `./flash.sh` (dry-run), obtain explicit confirmation, then `GO=1 ./flash.sh`.
   - Verify after boot via `adb shell '/usr/bin/baize-hwcheck --profile /etc/aginx/device.toml --markdown'` and `adb shell '/usr/bin/aginx-svc list'`.
3. **Route 2 — Nura / postmarketOS Prebuilt Mainline Phones (20+ models)** (~10 min):
   - Ensure `e2fsprogs` (`debugfs`/`e2fsck`) is installed (`brew install e2fsprogs` on macOS, `sudo apt install e2fsprogs` on Linux) for zero-root 1-step offline injection.
   - Run `./system/scripts/pack-pmos-image.sh --list-devices` to verify the device slug (e.g. `oneplus-enchilada`, `oneplus-fajita`, `google-sargo`, `xiaomi-beryllium`, `fairphone-fp4`).
   - Run `./system/scripts/pack-pmos-image.sh <slug> --dry-run`, then `./system/scripts/pack-pmos-image.sh <slug>` to auto-fetch verified Nura mainline drivers + `baize-platform-aarch64.tar.gz` and offline-inject `/baize` + `baize.service` + USB SSH (`root@172.16.42.1`).
   - Verify `SHA256SUMS`, run dry-run `./flash-nura.sh`, obtain confirmation, run `GO=1 ./flash-nura.sh`. Wait ~30s -> boots straight into Baize Phone Shell while Nura's native systemd keeps USB SSH, Wi-Fi, 4G modem, audio, and A/B slot protection running.
   - Verify on-device via `ssh root@172.16.42.1 'chroot /baize /usr/bin/baize-hwcheck --profile /etc/aginx/device.toml --markdown'`.
4. **Route 3 — ARM64 Linux Box / SBC / Server** (~2 min):
   - Verify `uname -m` is `aarch64`.
   - Download `baize-platform-aarch64.tar.gz` + `baize-hwcheck-aarch64` (+ `.sha256`) from `https://github.com/yinnho/baize/releases/latest`.
   - Verify SHA-256, unpack into `/baize`, seed `/baize/home` only if empty (never overwrite existing `/baize/home`), run `baize-hwcheck-aarch64 --probe-only`.
5. **Route 4 — Unsupported / Locked-Bootloader Device**:
   - Stop immediately, explain why, never blind-flash, and refer the user to `PORTING.md` and `PORT-WITH-AI.md`.

## Post-Install & Receipt

- **Agent-driven configuration principle**: Do NOT dump manual setup steps on the human! Ask the human only for their Wi-Fi credentials / LLM API Key (BYOK), write them directly on-device (`nmcli` / `chmod 600` `/etc/aginx/env` or `/baize/etc/aginx/env`, zero echo), restart `aginx-agent`, and verify a live LLM reply (`aginx-agent run`). The on-device **Settings** app remains available if the user prefers entering secrets directly on screen.
- Report a 5-line receipt: device + route, SHA-256 verified, version + service status, `baize-hwcheck` verdict + live LLM reply check, and stock recovery command (if flashed).
