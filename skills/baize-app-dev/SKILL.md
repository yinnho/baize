---
name: baize-app-dev
description: Build, cross-compile, verify, package, install, and publish standalone `baize.app.v1` applications (`web`, `hybrid` Rust/Go/C/Zig, or `tui`) for baize (白泽) personal OS devices. Use whenever asked to create an app for baize, build a baize Phone Shell mini-app, package a Rust/Go/CLI tool for baize, or publish to a `baize.store.v1` app market (e.g. DupHub).
---

# `baize` App Development Skill (`baize.app.v1`)

> **Audience**: AI coding agents (Claude Code, Codex, Cursor, Antigravity, Baize).
> **Companion templates**: `https://aginx.net/apps/examples.md`
> **OS install skill**: `https://aginx.net/install/SKILL.md`
> **Live official market (`baize.store.v1`)**: `https://duphub.com/releases/apps/index.json`

Follow sections `§0` through `§7` strictly in order. Do not invent RPC methods, do not rely on external CDNs, and do not skip the `§6` verification gates.

---

## §0. Target Device Runtime Truth

| Dimension | Hard Fact |
|---|---|
| CPU / ABI | **`aarch64-unknown-linux-musl`** (static ELF). **NO glibc**, **NO x86_64**, **NO Android APK/ART**, **NO Docker**, **NO Node.js**. |
| Userland shell | BusyBox `/bin/sh`. **CRITICAL**: BusyBox `awk` segfaults on Pixel 5 (`exit 139`). Any shell script running on-device MUST use pure POSIX `sed`/`cut`/`grep`/`tr` (zero `awk`). |
| Viewport & UI engine | `1080×2209` portrait viewport rendered by local **`diting`** GPU/CPU WebView engine (V8 + custom layout/paint; NOT Chromium). Zero external CDN JS/CSS/fonts. |
| App install path | `/home/ui/apps/<id>/` (atomically replaced on upgrade). |
| Persistent app data | `/home/data/<id>/` (`chmod 0700`, **preserved** across upgrades and default uninstall). |
| Local browser daemon | Optional loopback `diting` REST API at `http://127.0.0.1:8089` (for `hybrid` backends needing web automation/scraping). |
| Core OS invariant | Never modify OS crates (`system/crates/`) to add a user app. Third-party apps are 100% standalone `.baizeapp.tar.gz` bundles. |

---

## §1. Choose `kind` (Decision Matrix)

Pick exactly ONE `kind` in `app.json`:

| `kind` | Required Files | When to Choose |
|---|---|---|
| **`web`** | `app.json`, `index.html` | Pure UI, timers, calculators, dashboards, games, lightweight KV (`storage_get`/`storage_set`), or LLM prompts via `ask`. Zero native binary needed. |
| **`hybrid`** | `app.json`, `index.html`, `bin/<exe>` | Needs local SQLite/files, `/proc` or `/sys` hardware telemetry, HTTP clients, local `diting :8089` web automation, cryptography, or heavy compute. UI calls `bin/<exe>` via jailed `app_exec` RPC. |
| **`tui`** | `app.json` (+ optional `bin/<exe>`) | Full-screen interactive terminal apps (`ratatui`, `btop`, `lazygit`, OpenAI Codex, Claude Code). Runs directly in `aginx-term` VT100/Truecolor PTY with proxy env auto-injected. |

---

## §2. `app.json` (`baize.app.v1`) Schema & Hard Validation Gates

### 2.1 Schemas

**`web`**:
```json
{
  "schema": "baize.app.v1",
  "id": "pomodoro",
  "name": "番茄钟",
  "version": "0.1.0",
  "kind": "web",
  "author": "your-name",
  "description": "一句话简介",
  "icon": "pomodoro"
}
```

**`hybrid`**:
```json
{
  "schema": "baize.app.v1",
  "id": "sysmon",
  "name": "硬件监控",
  "version": "0.1.0",
  "kind": "hybrid",
  "author": "your-name",
  "description": "一句话简介",
  "icon": "sysmon",
  "backend": {
    "bin": "bin/sysmon-cli",
    "timeout_secs": 30,
    "network": true,
    "env": {
      "MY_MODE": "compact"
    }
  }
}
```

**`tui`**:
```json
{
  "schema": "baize.app.v1",
  "id": "my-tui",
  "name": "终端工具",
  "version": "0.1.0",
  "kind": "tui",
  "author": "your-name",
  "exec": ["bin/my-tui", "--compact"],
  "cwd": "/home"
}
```

### 2.2 Hard Validator Constraints (Installer Rejects Violation)

1. **`id` regex**: `^[A-Za-z0-9_][A-Za-z0-9_-]{0,47}$` (ASCII only, max 48 chars, cannot start with `.` or `-`).
2. **Protected core IDs (FORBIDDEN)**: `jianmu`, `camera`, `photos`, `files`, `mail`, `gzh`, `douyin`, `settings`, `store`.
3. **`backend.bin` (for `hybrid`)**: MUST match `^bin/[^/]+$` (single filename inside `bin/`; no `..`, no subdirectories, no leading `/`).
4. **`backend.timeout_secs`**: default `30`, hard cap `120`.
5. **`backend.env` forbidden keys**: `PATH`, `HOME`, `TMPDIR`, `LD_PRELOAD`, `LD_LIBRARY_PATH`, `DYLD_*`, `BAIZE_APP_*`.
6. **Archive safety limits (`.baizeapp.tar.gz`)**:
   - Compressed size `<= 64 MiB`, uncompressed total `<= 160 MiB`, entry count `<= 512`.
   - **ZERO** symlinks, hardlinks, device nodes, FIFOs, absolute paths (`/etc/...`), or `..` traversal.
   - Installer auto-sets `0755` on `bin/*` and `0644` on all other files, and ignores `.DS_Store` / `._*`.

---

## §3. Host JS Bridge (`window.__ditingHost.call`) & `app_exec` Sandbox

### 3.1 Allowed RPC Methods for Third-Party `web` / `hybrid` Apps

All calls return a `Promise`:

| Method | Params | Resolved Payload | Notes |
|---|---|---|---|
| `storage_get` | `{ key: string }` | `{ value: any \| null }` | Per-app JSON KV stored under `/home/data/<id>/state.json` |
| `storage_set` | `{ key: string, value: any }` | `{ ok: true }` | Pass `value: null` to delete key |
| `ask` | `{ prompt: string }` | `{ reply: string }` | Proxies through local `aginx-agent` using user's configured LLM. App NEVER sees API keys. |
| `sys` | `{}` | `{ time, date, net, persona_label, busy, ... }` | Current clock and connectivity |
| `app_exec` | `{ args?: string[], stdin?: string, timeout_secs?: number }` | `{ ok, exit_code, timed_out, stdout, stderr, truncated, json }` | **`hybrid` only**, jailed to `session == "app-<id>"` |

### 3.2 `app_exec` Exact Execution Contract

- `args`: array of `<= 64` strings passed directly to `execve` (zero shell interpolation / zero injection).
- `stdin`: UTF-8 string `<= 2 MiB`.
- `stdout` & `stderr`: UTF-8 capped at `4 MiB` each (`truncated: true` if exceeded).
- **`json` convenience field**: If `stdout` trims to a valid JSON object (`{...}`) or array (`[...]`), `aginx-term` parses it into `res.json`; otherwise `res.json` is `null`. **Always print a single JSON object to `stdout` from `hybrid` backends.**
- **Timeout**: `timeout_secs` clamped to `[1, backend.timeout_secs]`. On timeout, host sends `SIGKILL` and returns `{ ok: false, timed_out: true }`.

### 3.3 `env_clear()` Process Sandbox

Before spawning `backend.bin`, the host calls `Command::env_clear()`. System secrets (`BAIZE_LLM_API_KEY`, `OPENAI_API_KEY`, relay tokens, etc.) **NEVER** enter third-party processes. Only these variables are injected:

| Env Var | Value |
|---|---|
| `BAIZE_APP_ID` | `<id>` |
| `BAIZE_APP_DIR` | `/home/ui/apps/<id>` (read-only app assets & `bin/`) |
| `BAIZE_APP_DATA` | `/home/data/<id>` (`0700` writable data dir; also process `cwd`) |
| `HOME` | `/home/data/<id>` |
| `TMPDIR` | `/tmp` |
| `PATH` | `/usr/bin:/bin` |
| `SSL_CERT_FILE` | `/etc/ssl/certs/ca-certificates.crt` |
| `HTTP_PROXY` / `HTTPS_PROXY` / `ALL_PROXY` / `NO_PROXY` | Injected **only** when `backend.network: true` and user configured proxy in Settings (zero credentials leaked). |

### 3.4 Optional: Calling Local `diting` (`127.0.0.1:8089`) from a `hybrid` Backend

For apps that automate websites/H5 services (like `waimai`):
- Probe health: `GET http://127.0.0.1:8089/health`
- Create isolated persistent session: `POST http://127.0.0.1:8089/session/create` with `{ "account": "<app_account_name>", "mobile": true, "locale": "zh-CN", "timezone": "Asia/Shanghai", "geolocation": { "latitude": ..., "longitude": ... } }`
- Navigate: `POST http://127.0.0.1:8089/session/<sid>/navigate` with `{ "url": "..." }`
- Evaluate JS: `POST http://127.0.0.1:8089/session/<sid>/eval` with `{ "expression": "..." }`
- **ALWAYS close temporary sessions** (`DELETE http://127.0.0.1:8089/session/<sid>`) when finished to release memory.
- **Anti-bot / CAPTCHA rule**: NEVER attempt to bypass CAPTCHAs programmatically. If the target triggers verification, return `{ "needs_human_verify": true, "live_url": "http://<device-ip>:8089/live?session=<sid>" }` so the user completes verification natively.

---

## §4. Mandatory `diting` Frontend Rules (Violating These Breaks Real Devices)

Every `index.html` MUST satisfy all 6 rules:

1. **Offline `window.__ditingHost` Guard (MANDATORY)**:
   `diting ui-check` renders `index.html` offline **without** injecting `window.__ditingHost`. Unguarded calls throw `TypeError` and fail installation! Always wrap:
   ```js
   function hostCall(method, params) {
     if (!window.__ditingHost || !window.__ditingHost.call) {
       return Promise.resolve({ ok: false, offline: true });
     }
     return window.__ditingHost.call(method, params || {});
   }
   ```
2. **CSS Variable Isolation (MANDATORY)**:
   Phone Shell dynamically injects `/home/ui/tokens.css` into `:root` (`--bg`, `--surface`, `--border`, `--ink`, `--ok`, `--warn`, `--danger` — typically Light Mode `#f2f2f7` / `#1c1c1e`).
   **NEVER** define `:root { --bg: #0b0e14; --ink: #f8fafc; }` and mix with hardcoded light text (`#cbd5e1`), or `/home/ui/tokens.css` will turn the background white while your text becomes unreadable!
   - Either prefix ALL your variables (`--app-bg`, `--app-card`, `--app-ink`, `--app-sub`, `--app-border`) OR use explicit hex colors everywhere.
   - Recommended native Phone Shell look: iOS Light Mode (`--app-bg: #f2f2f7`, `--app-card: #ffffff`, `--app-ink: #1c1c1e`, `--app-sub: #52525b`, `--app-border: rgba(0,0,0,0.08)`).
3. **No `currentColor` in Inline SVG**: Use explicit hex (`#ffffff`, `#1c1c1e`, `#007aff`).
4. **No `el.dataset`**: Use `el.getAttribute("data-id")` instead of `el.dataset.id`.
5. **1080×2209 Touch Safe Zones**:
   - Top header MUST reserve left clearance (`padding-left: 128px`) for the Phone Shell floating `<` back pill.
   - Scrollable body MUST include `padding-bottom: 680px` if the page has `<input>`/`<textarea>`, so the on-screen Chinese IME never hides bottom inputs.
   - Use generous touch sizing (`font-size: 26px–36px`, button height `>= 68px`) because `1080px` is physical pixel width (`1:1`).
   - Use `user-select: text` on `<input>`/`<textarea>` (`user-select: none` on non-inputs).
6. **100% Self-Contained Offline**: Zero `<script src="https://...">`, zero Google Fonts, zero remote images required for initial paint.

---

## §5. Build, Stage & Pack Workflow

### 5.1 Cross-Compile `hybrid` / `tui` Binaries to `aarch64-unknown-linux-musl`

- **Rust (recommended)**:
  ```sh
  cargo zigbuild --release --target aarch64-unknown-linux-musl
  cp target/aarch64-unknown-linux-musl/release/<bin> stage/bin/<exe>
  ```
  Tip: in `Cargo.toml`, set `[profile.release] lto = true; opt-level = "z"; strip = true; codegen-units = 1` for tiny ~200–450 KB binaries.
- **Go**:
  ```sh
  CGO_ENABLED=0 GOOS=linux GOARCH=arm64 go build -trimpath -ldflags="-s -w" -o stage/bin/<exe> .
  ```
- **C / Zig**:
  ```sh
  zig cc -target aarch64-linux-musl -static -Os -o stage/bin/<exe> main.c
  ```
- **Verify ELF ABI before packing (MANDATORY)**:
  ```sh
  file stage/bin/<exe>
  # MUST contain: "ELF 64-bit LSB ... ARM aarch64" AND "statically linked"
  # MUST NOT contain: "x86-64" or "ld-linux-aarch64"
  ```

### 5.2 Stage ONLY Distributable Files

NEVER pack `backend/` source code, `target/`, `node_modules/`, or `.git/` into the bundle!
Stage directory MUST contain ONLY:
```text
stage/
├── app.json
├── index.html          # omit for kind="tui"
├── assets/             # optional
└── bin/<exe>           # required for hybrid; optional for tui
```

### 5.3 Pack & Generate SHA-256

If `baize-app` is available locally:
```sh
baize-app pack ./stage ./dist
```
Otherwise (portable macOS/Linux fallback producing identical format):
```sh
mkdir -p ./dist
chmod 0755 ./stage/bin/* 2>/dev/null || true
COPYFILE_DISABLE=1 tar -czf "./dist/<id>-<version>.baizeapp.tar.gz" -C ./stage .
(command -v sha256sum >/dev/null && sha256sum "./dist/<id>-<version>.baizeapp.tar.gz" \
  || shasum -a 256 "./dist/<id>-<version>.baizeapp.tar.gz") \
  | awk '{print $1 "  <id>-<version>.baizeapp.tar.gz"}' > "./dist/<id>-<version>.baizeapp.tar.gz.sha256"
```
*(Note: `awk` above runs on the dev host macOS/Linux, NOT on the BusyBox phone.)*

---

## §6. Mandatory Verification Gates (Run Before Delivering)

Do NOT declare an app complete until ALL applicable gates pass:

1. **Archive & Manifest Gate (Host)**:
   - Confirm `tar -tzf dist/<pkg>` lists `app.json` (and `index.html` for `web`/`hybrid`, `bin/<exe>` for `hybrid`), zero symlinks (`tar -tvzf` has no `->`), zero `..` or leading `/`, zero `target/` or `backend/` leak, and zero personal secrets/PII.
   - Verify SHA-256 matches `dist/<pkg>.sha256`.
2. **Real-Device Install Gate (if phone attached via `adb`)**:
   ```sh
   SHA="$(cut -d' ' -f1 dist/<id>-<version>.baizeapp.tar.gz.sha256)"
   adb push "dist/<id>-<version>.baizeapp.tar.gz" "/tmp/<id>.baizeapp.tar.gz"
   adb shell "/usr/bin/baize-app install /tmp/<id>.baizeapp.tar.gz --sha256 ${SHA} && rm -f /tmp/<id>.baizeapp.tar.gz"
   ```
3. **Real-Device `diting ui-check` Gate (`web` / `hybrid`)**:
   ```sh
   adb shell "/var/lib/diting-gpu/diting-gpu ui-check --width 1080 --height 2209 /home/ui/apps/<id>/index.html"
   ```
   **PASS criteria**: `"ok":true`, `"js_errors":[]`, `"blank_frame":false`.
4. **Real-Device Backend Smoke Gate (`hybrid`)**:
   ```sh
   adb shell "mkdir -p /tmp/smoke-<id> && BAIZE_APP_ID=<id> BAIZE_APP_DIR=/home/ui/apps/<id> BAIZE_APP_DATA=/tmp/smoke-<id> HOME=/tmp/smoke-<id> /home/ui/apps/<id>/bin/<exe> && rm -rf /tmp/smoke-<id>"
   ```
   **PASS criteria**: exit code `0` and stdout is valid JSON.
5. **Negative Check**: Confirm `app.json` invalid-input handling (e.g. bad args to `bin/<exe>` exits cleanly or returns `{"ok":false,"error":"..."}` without panicking).

---

## §7. Distribution, QR Install & Decentralized App Market (`baize.store.v1`)

### 7.1 Install Methods on User Devices

- **CLI / SSH**: `baize-app install https://<host>/<id>-<ver>.baizeapp.tar.gz --sha256 <64-hex>`
- **Official Market Shorthand**: `baize-app search` / `baize-app install <id>`
- **Phone QR Scanner**: Encode URI as QR code:
  ```text
  baize://install?url=https://<host>/<id>-<ver>.baizeapp.tar.gz&sha256=<64-hex>
  ```
- **Phone「应用商店」(`store`)**: Reads `https://duphub.com/releases/apps/index.json` directly (no proxy) PLUS any user-added third-party `index.json` URLs saved in `/home/.config/baize/store_sources.json`.

### 7.2 Hosting Your Own `baize.store.v1` Market Source (Zero Backend Required)

Host a static UTF-8 JSON file (`index.json`) on any HTTPS server (GitHub Pages, Cloudflare R2, Aliyun OSS, Nginx) and paste its URL into Phone「应用商店 → 市场源」:

```json
{
  "schema": "baize.store.v1",
  "name": "My Baize App Market",
  "updated_at": "2026-12-30T08:00:00Z",
  "apps": [
    {
      "id": "sysmon",
      "name": "硬件监控",
      "version": "0.1.0",
      "kind": "hybrid",
      "author": "your-name",
      "description": "一句话简介",
      "icon": "sysmon",
      "category": "系统工具",
      "tags": ["Rust", "监控"],
      "url": "https://example.com/apps/sysmon/sysmon-0.1.0.baizeapp.tar.gz",
      "sha256": "<required-64-lowercase-hex-sha256>",
      "size_bytes": 199582,
      "updated_at": "2026-12-30T08:00:00Z"
    }
  ]
}
```
> **Fail-closed rule**: Phone Store strictly refuses to install any entry missing a valid 64-char hex `sha256`, and compares `version` via SemVer to show「安装 / 打开 / 升级」automatically.

---

## §8. Failure Modes & Instant Fixes

| Symptom | Root Cause | Exact Fix |
|---|---|---|
| `diting ui-check` fails with `Cannot read properties of undefined (reading 'call')` | Unprotected `window.__ditingHost.call(...)` | Guard with `if (!window.__ditingHost \|\| !window.__ditingHost.call) return Promise.resolve(...)` |
| Page background turns white and text becomes unreadable | `:root` used `--bg`/`--ink`, overridden by Light Mode `/home/ui/tokens.css` while keeping dark-mode text colors | Rename CSS vars to `--app-*` and ensure high contrast on light or explicit dark background |
| `bin/<exe>` fails on device with `not found` despite file existing | Linked against `glibc` (`ld-linux-aarch64.so.1`) instead of static `musl` | Rebuild with `aarch64-unknown-linux-musl` static target; verify via `file` |
| Shell script crashes with `Segmentation fault` (exit 139) on device | Used BusyBox `awk` on Pixel 5 | Replace `awk` with `sed`/`cut`/`grep`/`tr` |
| `app_exec` returns `Permission denied` or `not hybrid` | `app.json` missing `"kind": "hybrid"` or `backend.bin` not `"bin/<file>"` | Set `"kind": "hybrid"` and `"backend": { "bin": "bin/<exe>" }` |
| `store_install` rejects package | Missing/wrong 64-hex `sha256`, symlink in tar, or core ID collision | Recompute SHA-256, remove symlinks, use non-reserved `id` |
| Bottom `<input>` covered by phone keyboard | Missing bottom scroll clearance | Add `padding-bottom: 680px` on scrollable container |
