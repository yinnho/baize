#!/usr/bin/env python3
"""
aginx-dy-creator — Authenticated Douyin Creator Center (creator.douyin.com) CDP Bridge.

Listens strictly on 127.0.0.1:8602 behind nginx `https://relay.aginx.net/dyapi/`
(which enforces constant-time SHA-256 device authentication via `aginx-relay-wxauth`
and strips `X-Baize-*` headers).

Drives a single persistent headless Chromium instance (`--user-data-dir` mode 0700)
with pure-stdlib RFC6455 CDP (zero third-party Python dependencies).
"""

import base64
import http.server
import json
import os
import re
import shutil
import signal
import socket
import socketserver
import struct
import subprocess
import sys
import tempfile
import threading
import time
import urllib.parse
import urllib.request
import uuid
import zlib

BIND_HOST = os.environ.get("DY_BRIDGE_HOST", "127.0.0.1")
BIND_PORT = int(os.environ.get("DY_BRIDGE_PORT", "8602"))
CDP_PORT = int(os.environ.get("DY_CDP_PORT", "19225"))
CHROMIUM_BIN = os.environ.get("DY_CHROMIUM_BIN", "/snap/bin/chromium")
PROFILE_DIR = os.environ.get("DY_PROFILE_DIR", "/data/www/aginx-dy-creator/profile")
MAX_UPLOAD_BYTES = 150 * 1024 * 1024

# Match the real 86quan host OS (Linux x86_64) and Chromium major version (159) —
# only removing "HeadlessChrome" so User-Agent, sec-ch-ua, and navigator.platform match 100%!
DESKTOP_UA = (
    "Mozilla/5.0 (X11; Linux x86_64) "
    "AppleWebKit/537.36 (KHTML, like Gecko) "
    "Chrome/159.0.0.0 Safari/537.36"
)


class CdpError(RuntimeError):
    pass


class CdpClient:
    """Minimal pure-stdlib RFC6455 WebSocket client for Chrome DevTools Protocol."""

    def __init__(self, ws_url: str, timeout: float = 25.0):
        if not ws_url.startswith("ws://"):
            raise CdpError(f"unsupported ws_url: {ws_url}")
        rest = ws_url[5:]
        host_port, path = rest.split("/", 1)
        host, port_s = host_port.split(":")
        self.sock = socket.create_connection((host, int(port_s)), timeout=timeout)
        self.sock.settimeout(timeout)
        key = base64.b64encode(os.urandom(16)).decode()
        req = (
            f"GET /{path} HTTP/1.1\r\n"
            f"Host: {host_port}\r\n"
            f"Upgrade: websocket\r\n"
            f"Connection: Upgrade\r\n"
            f"Sec-WebSocket-Key: {key}\r\n"
            f"Sec-WebSocket-Version: 13\r\n\r\n"
        )
        self.sock.sendall(req.encode())
        buf = b""
        while b"\r\n\r\n" not in buf:
            chunk = self.sock.recv(4096)
            if not chunk:
                raise CdpError("CDP handshake closed")
            buf += chunk
        hdr, self.buf = buf.split(b"\r\n\r\n", 1)
        if b"101" not in hdr.split(b"\r\n", 1)[0]:
            raise CdpError(f"CDP upgrade failed: {hdr[:120]!r}")
        self.next_id = 0
        self.events = []

    def _recv_exact(self, n: int) -> bytes:
        while len(self.buf) < n:
            chunk = self.sock.recv(65536)
            if not chunk:
                raise CdpError("CDP socket closed")
            self.buf += chunk
        out, self.buf = self.buf[:n], self.buf[n:]
        return out

    def _send_frame(self, opcode: int, payload: bytes):
        mask = os.urandom(4)
        hdr = bytearray([0x80 | (opcode & 0x0F)])
        n = len(payload)
        if n < 126:
            hdr.append(0x80 | n)
        elif n < 65536:
            hdr.extend([0x80 | 126, (n >> 8) & 0xFF, n & 0xFF])
        else:
            hdr.extend([0x80 | 127] + list(struct.pack("!Q", n)))
        hdr.extend(mask)
        masked = bytes(b ^ mask[i % 4] for i, b in enumerate(payload))
        self.sock.sendall(bytes(hdr) + masked)

    def _read_message(self):
        chunks = []
        msg_op = None
        while True:
            b1, b2 = self._recv_exact(2)
            fin = (b1 & 0x80) != 0
            op = b1 & 0x0F
            masked = (b2 & 0x80) != 0
            ln = b2 & 0x7F
            if ln == 126:
                ln = struct.unpack("!H", self._recv_exact(2))[0]
            elif ln == 127:
                ln = struct.unpack("!Q", self._recv_exact(8))[0]
            mkey = self._recv_exact(4) if masked else None
            data = self._recv_exact(ln)
            if mkey:
                data = bytes(b ^ mkey[i % 4] for i, b in enumerate(data))
            if op == 8:
                raise CdpError("CDP closed by peer")
            if op == 9:
                self._send_frame(10, data)
                continue
            if op == 10:
                continue
            if op != 0:
                msg_op = op
            chunks.append(data)
            if fin:
                return msg_op, b"".join(chunks)

    def send(self, method: str, params=None, timeout: float = 25.0):
        self.sock.settimeout(timeout)
        self.next_id += 1
        cid = self.next_id
        body = json.dumps({"id": cid, "method": method, "params": params or {}}).encode("utf-8")
        self._send_frame(1, body)
        deadline = time.monotonic() + timeout
        while True:
            rem = max(0.5, deadline - time.monotonic())
            self.sock.settimeout(rem)
            op, data = self._read_message()
            if op != 1:
                continue
            msg = json.loads(data.decode("utf-8", "replace"))
            if msg.get("id") == cid:
                if "error" in msg:
                    raise CdpError(f"CDP {method} error: {msg['error']}")
                return msg.get("result", {})
            if "method" in msg:
                self.events.append(msg)
                if len(self.events) > 300:
                    self.events = self.events[-200:]

    def eval_js(self, expr: str, await_promise: bool = False, timeout: float = 20.0):
        res = self.send(
            "Runtime.evaluate",
            {
                "expression": expr,
                "returnByValue": True,
                "awaitPromise": await_promise,
            },
            timeout=timeout,
        )
        if "exceptionDetails" in res:
            desc = res["exceptionDetails"].get("exception", {}).get("description") or str(res["exceptionDetails"])
            raise CdpError(f"JS exception: {desc[:240]}")
        return res.get("result", {}).get("value")

    def drain_events(self, wait_secs: float = 0.2):
        end = time.monotonic() + wait_secs
        while time.monotonic() < end:
            self.sock.settimeout(max(0.05, end - time.monotonic()))
            try:
                op, data = self._read_message()
                if op == 1:
                    msg = json.loads(data.decode("utf-8", "replace"))
                    if "method" in msg:
                        self.events.append(msg)
            except socket.timeout:
                break
            except Exception:
                break

    def close(self):
        try:
            self.sock.close()
        except Exception:
            pass


def png_qr_has_matrix(png_bytes: bytes) -> bool:
    """Verify a cropped QR PNG contains actual black QR modules near its top-left finder pattern
    (not just a white loading box with a centered Douyin logo)."""
    if len(png_bytes) < 200 or not png_bytes.startswith(b"\x89PNG\r\n\x1a\n"):
        return False
    pos = 8
    width = height = bit_depth = color_type = 0
    idat = bytearray()
    while pos + 8 <= len(png_bytes):
        ln = struct.unpack("!I", png_bytes[pos : pos + 4])[0]
        ctype = png_bytes[pos + 4 : pos + 8]
        cdata = png_bytes[pos + 8 : pos + 8 + ln]
        pos += 12 + ln
        if ctype == b"IHDR" and len(cdata) >= 13:
            width, height, bit_depth, color_type = struct.unpack("!IIBB", cdata[:10])
        elif ctype == b"IDAT":
            idat.extend(cdata)
        elif ctype == b"IEND":
            break
    if width < 80 or height < 80 or bit_depth != 8 or color_type not in (2, 6):
        return False
    bpp = 3 if color_type == 2 else 4
    stride = width * bpp
    try:
        raw = zlib.decompress(bytes(idat))
    except Exception:
        return False
    if len(raw) < height * (stride + 1):
        return False

    # Reconstruct scanlines in the top-left finder region (10%..35% of image)
    y0, y1 = int(height * 0.08), int(height * 0.36)
    x0, x1 = int(width * 0.08), int(width * 0.36)
    prev = bytearray(stride)
    dark = 0
    total = 0
    idx = 0
    for y in range(y1):
        flt = raw[idx]
        idx += 1
        row = bytearray(raw[idx : idx + stride])
        idx += stride
        if flt == 1:
            for i in range(bpp, stride):
                row[i] = (row[i] + row[i - bpp]) & 0xFF
        elif flt == 2:
            for i in range(stride):
                row[i] = (row[i] + prev[i]) & 0xFF
        elif flt == 3:
            for i in range(stride):
                a = row[i - bpp] if i >= bpp else 0
                row[i] = (row[i] + ((a + prev[i]) >> 1)) & 0xFF
        elif flt == 4:
            for i in range(stride):
                a = row[i - bpp] if i >= bpp else 0
                b = prev[i]
                c = prev[i - bpp] if i >= bpp else 0
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                pr = a if (pa <= pb and pa <= pc) else (b if pb <= pc else c)
                row[i] = (row[i] + pr) & 0xFF
        prev = row
        if y >= y0:
            for x in range(x0, x1, 2):
                o = x * bpp
                lum = (row[o] * 30 + row[o + 1] * 59 + row[o + 2] * 11) // 100
                total += 1
                if lum < 90:
                    dark += 1
    return total > 0 and (dark / total) > 0.14


class CreatorBrowser:
    def __init__(self):
        self.lock = threading.Lock()
        self.proc = None
        self.cdp = None
        self.cached_account = {}
        self.video_titles = {}
        self.last_qr_at = 0.0

    def _ensure_profile_dir(self):
        os.makedirs(PROFILE_DIR, mode=0o700, exist_ok=True)
        try:
            os.chmod(PROFILE_DIR, 0o700)
        except Exception:
            pass

    def _cdp_targets(self):
        with urllib.request.urlopen(f"http://127.0.0.1:{CDP_PORT}/json/list", timeout=2.5) as r:
            return json.loads(r.read().decode("utf-8", "replace"))

    def _is_alive(self) -> bool:
        try:
            self._cdp_targets()
            return True
        except Exception:
            return False

    def _launch_chromium(self):
        self._stop_chromium()
        self._ensure_profile_dir()
        # Clean stale singleton locks from previous crash
        for lf in ("SingletonLock", "SingletonCookie", "SingletonSocket"):
            p = os.path.join(PROFILE_DIR, lf)
            try:
                if os.path.lexists(p):
                    os.unlink(p)
            except Exception:
                pass
        self.proc = subprocess.Popen(
            [
                CHROMIUM_BIN,
                "--headless=new",
                "--no-sandbox",
                "--disable-gpu",
                "--disable-dev-shm-usage",
                "--disable-blink-features=AutomationControlled",
                f"--user-agent={DESKTOP_UA}",
                f"--remote-debugging-port={CDP_PORT}",
                "--remote-debugging-address=127.0.0.1",
                "--window-size=1440,960",
                f"--user-data-dir={PROFILE_DIR}",
                "--lang=zh-CN",
                "https://creator.douyin.com/creator-micro/home",
            ],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        for _ in range(40):
            if self._is_alive():
                break
            time.sleep(0.25)
        else:
            raise RuntimeError("Chromium failed to start CDP on 127.0.0.1")

    def _stop_chromium(self):
        if self.cdp:
            self.cdp.close()
            self.cdp = None
        if self.proc and self.proc.poll() is None:
            try:
                self.proc.terminate()
                self.proc.wait(timeout=5)
            except Exception:
                try:
                    self.proc.kill()
                except Exception:
                    pass
        self.proc = None

    def _ensure_cdp(self) -> CdpClient:
        if self.cdp:
            try:
                self.cdp.eval_js("1+1", timeout=5.0)
                return self.cdp
            except Exception:
                self.cdp.close()
                self.cdp = None
        if not self._is_alive():
            self._launch_chromium()
        ws_url = None
        for _ in range(25):
            targets = self._cdp_targets()
            for t in targets:
                if t.get("type") == "page" and "creator.douyin.com" in t.get("url", ""):
                    ws_url = t["webSocketDebuggerUrl"]
                    break
            if not ws_url:
                for t in targets:
                    if t.get("type") == "page":
                        ws_url = t["webSocketDebuggerUrl"]
                        break
            if ws_url:
                break
            time.sleep(0.2)
        if not ws_url:
            raise RuntimeError("No Chromium page target available")
        self.cdp = CdpClient(ws_url)
        self.cdp.send("Page.enable")
        self.cdp.send("Runtime.enable")
        self.cdp.send(
            "Page.addScriptToEvaluateOnNewDocument",
            {
                "source": (
                    "Object.defineProperty(navigator, 'webdriver', {get: () => undefined});"
                )
            },
        )
        return self.cdp

    def _navigate(self, cdp: CdpClient, url: str, wait_secs: float = 3.5):
        cdp.send("Page.navigate", {"url": url})
        time.sleep(wait_secs)

    def _probe_login_state(self, cdp: CdpClient):
        """Return (logged_in, state_str, account_dict, url)."""
        info_json = cdp.eval_js(
            """(async function() {
              const url = location.href;
              const txt = (document.body && document.body.innerText) ? document.body.innerText : "";
              const has2faChoice = txt.includes("身份验证") && txt.includes("接收短信验证码");
              const has2faSms = txt.includes("接收短信验证码") && (txt.includes("短信已发送至") || !!document.querySelector("input.input-lrnhMm"));
              const hasLoginModal = !has2faChoice && !has2faSms && (
                (txt.includes("扫码登录") && txt.includes("验证码登录")) ||
                (txt.includes("我是创作者") && txt.includes("我是MCN机构"))
              );
              const isScanned = txt.includes("需在手机上进行确认") || txt.includes("扫描成功") || txt.includes("请在手机上确认");
              const isExpired = txt.includes("二维码失效") || txt.includes("二维码已过期");
              const phoneMatch = txt.match(/1\d{2}\*+\d{2}/);
              const phoneMask = phoneMatch ? phoneMatch[0] : "";
              let user = null;
              if (!hasLoginModal && url.includes("creator.douyin.com")) {
                const endpoints = [
                  "/web/api/media/user/info/",
                  "/janus/douyin/creator/pc/user/info/"
                ];
                for (const ep of endpoints) {
                  try {
                    const r = await fetch(ep, {credentials: "include"});
                    if (r.ok) {
                      const j = await r.json();
                      const u = j.user || (j.data && (j.data.user || j.data.user_info)) || j.user_info;
                      if (u && (u.nickname || u.unique_id || u.short_id || u.uid)) {
                        user = {
                          nickname: u.nickname || "",
                          douyin_id: u.unique_id || u.short_id || String(u.uid || ""),
                          avatar: (u.avatar_thumb && u.avatar_thumb.url_list && u.avatar_thumb.url_list[0])
                                  || (u.avatar_larger && u.avatar_larger.url_list && u.avatar_larger.url_list[0])
                                  || u.avatar || "",
                          follower_count: Number(u.follower_count || u.mplatform_followers_count || 0),
                          following_count: Number(u.following_count || 0),
                          aweme_count: Number(u.aweme_count || 0),
                          total_favorited: Number(u.total_favorited || 0),
                          signature: u.signature || ""
                        };
                        break;
                      }
                    }
                  } catch (e) {}
                }
              }
              const looksLoggedIn = !hasLoginModal && !has2faChoice && !has2faSms && (
                user !== null ||
                url.includes("/creator-micro/content/") ||
                url.includes("/creator-micro/interactive/") ||
                (url.includes("/creator-micro/home") && (txt.includes("发布作品") || txt.includes("作品管理") || txt.includes("互动管理")))
              );
              return JSON.stringify({
                url, hasLoginModal, has2faChoice, has2faSms, phoneMask, isScanned, isExpired, looksLoggedIn, user,
                textHead: txt.slice(0, 320)
              });
            })()""",
            await_promise=True,
            timeout=15.0,
        )
        d = json.loads(info_json or "{}")
        if d.get("looksLoggedIn"):
            acc = d.get("user") or self.cached_account or {}
            if d.get("user"):
                self.cached_account = d["user"]
            return True, "logged_in", acc, d.get("url", "")
        if d.get("has2faSms"):
            return False, "verify_sms", {"phone_mask": d.get("phoneMask", "")}, d.get("url", "")
        if d.get("has2faChoice"):
            return False, "verify_2fa", {"phone_mask": d.get("phoneMask", "")}, d.get("url", "")
        if d.get("isScanned"):
            return False, "scanned", {}, d.get("url", "")
        if d.get("isExpired"):
            return False, "expired", {}, d.get("url", "")
        return False, "waiting", {}, d.get("url", "")

    def get_status(self):
        with self.lock:
            cdp = self._ensure_cdp()
            cur_url = cdp.eval_js("location.href") or ""
            if "creator.douyin.com" not in cur_url:
                self._navigate(cdp, "https://creator.douyin.com/creator-micro/home", 4.0)
            logged_in, state, acc, url = self._probe_login_state(cdp)
            return {
                "ok": True,
                "logged_in": logged_in,
                "state": state,
                "account": acc,
                "url": url,
                "checked_at": int(time.time()),
            }

    def _find_qr_clip(self, cdp: CdpClient):
        raw = cdp.eval_js(
            """(function() {
              function findInRoot(root) {
                const imgs = Array.from(root.querySelectorAll("img, canvas"));
                for (const el of imgs) {
                  const rc = el.getBoundingClientRect();
                  const aria = (el.getAttribute("aria-label") || "") + " " + (el.getAttribute("alt") || "") + " " + (el.className || "");
                  const src = el.src || "";
                  if (rc.width >= 120 && rc.width <= 340 && Math.abs(rc.width - rc.height) <= 16) {
                    if (/qr|二维/i.test(aria) || src.includes("qrcode") || src.includes("sso.douyin")) {
                      return {x: rc.x, y: rc.y, width: rc.width, height: rc.height, src: "matched"};
                    }
                  }
                }
                for (const el of root.querySelectorAll("*")) {
                  if (el.shadowRoot) {
                    const hit = findInRoot(el.shadowRoot);
                    if (hit) return hit;
                  }
                }
                return null;
              }
              const direct = findInRoot(document);
              if (direct) return JSON.stringify(direct);

              // Geometric fallback between "扫码登录" and "打开「抖音APP」"
              let topRect = null, botRect = null;
              for (const el of document.querySelectorAll("*")) {
                if (el.children.length > 2) continue;
                const t = (el.innerText || "").trim();
                if (!topRect && t === "扫码登录") {
                  const rc = el.getBoundingClientRect();
                  if (rc.width > 20 && rc.top > 100 && rc.top < 600) topRect = rc;
                }
                if (!botRect && t.startsWith("打开「抖音APP」")) {
                  const rc = el.getBoundingClientRect();
                  if (rc.width > 50 && rc.top > 250) botRect = rc;
                }
              }
              if (topRect && botRect && botRect.top > topRect.bottom + 100) {
                const cx = topRect.left + topRect.width / 2;
                const avail = botRect.top - topRect.bottom;
                const sz = Math.min(250, Math.max(190, avail - 16));
                const cy = topRect.bottom + avail / 2;
                return JSON.stringify({x: cx - sz / 2, y: cy - sz / 2, width: sz, height: sz, src: "geom"});
              }
              // Card fallback
              const bg = document.querySelector("[class*=login-card-double-bg]");
              if (bg) {
                const rc = bg.getBoundingClientRect();
                return JSON.stringify({x: rc.x + 115, y: rc.y + 235, width: 220, height: 220, src: "card"});
              }
              return JSON.stringify({x: 695, y: 385, width: 220, height: 220, src: "default"});
            })()"""
        )
        c = json.loads(raw or "{}")
        pad = 14
        return {
            "x": max(0, int(c.get("x", 695)) - pad),
            "y": max(0, int(c.get("y", 385)) - pad),
            "width": int(c.get("width", 220)) + pad * 2,
            "height": int(c.get("height", 220)) + pad * 2,
            "scale": 1,
        }

    def start_qr_login(self, force_refresh: bool = False):
        with self.lock:
            cdp = self._ensure_cdp()
            if not force_refresh:
                cur_url = cdp.eval_js("location.href") or ""
                if "creator.douyin.com" not in cur_url:
                    self._navigate(cdp, "https://creator.douyin.com/", 3.0)
                logged_in, state, acc, url = self._probe_login_state(cdp)
                if logged_in:
                    return {
                        "ok": True,
                        "logged_in": True,
                        "state": "logged_in",
                        "account": acc,
                        "url": url,
                    }

            self._navigate(cdp, "https://creator.douyin.com/", 3.0)
            # If landing page hides login card, click login trigger
            cdp.eval_js(
                """(function(){
                  const txt = document.body.innerText || "";
                  if (!txt.includes("扫码登录")) {
                    const btn = Array.from(document.querySelectorAll("button, span, div")).find(
                      e => (e.innerText || "").trim() === "登录后使用便捷的互动管理" || (e.innerText || "").trim() === "登录"
                    );
                    if (btn) btn.click();
                  }
                })()"""
            )
            # Wait up to 12 seconds for real QR matrix to appear
            qr_b64 = ""
            for _ in range(12):
                # Check if suddenly logged in via persisted cookie
                logged_in, state, acc, url = self._probe_login_state(cdp)
                if logged_in:
                    return {
                        "ok": True,
                        "logged_in": True,
                        "state": "logged_in",
                        "account": acc,
                        "url": url,
                    }
                if state == "expired":
                    cdp.eval_js(
                        """(function(){
                          const el = Array.from(document.querySelectorAll("*")).find(
                            e => e.children.length <= 2 && (e.innerText || "").includes("点击刷新")
                          );
                          if (el) el.click();
                        })()"""
                    )
                    time.sleep(1.5)
                    continue
                clip = self._find_qr_clip(cdp)
                shot = cdp.send("Page.captureScreenshot", {"format": "png", "clip": clip})
                b64 = shot.get("data", "")
                png_bytes = base64.b64decode(b64) if b64 else b""
                if png_qr_has_matrix(png_bytes):
                    qr_b64 = b64
                    break
                time.sleep(1.0)

            if not qr_b64:
                raise RuntimeError("未能从抖音创作者中心加载出登录二维码，请稍后重试")
            self.last_qr_at = time.time()
            return {
                "ok": True,
                "logged_in": False,
                "state": "waiting",
                "qr_png_base64": qr_b64,
                "expires_in_secs": 180,
                "tip": "请打开主手机「抖音 App」→ 左上角菜单 → 扫一扫，确认登录创作者中心",
            }

    def poll_login(self):
        with self.lock:
            cdp = self._ensure_cdp()
            logged_in, state, acc, url = self._probe_login_state(cdp)
            return {
                "ok": True,
                "logged_in": logged_in,
                "state": state,
                "account": acc,
                "phone_mask": acc.get("phone_mask", "") if not logged_in else "",
                "url": url,
                "checked_at": int(time.time()),
            }

    def trigger_2fa_sms(self):
        with self.lock:
            cdp = self._ensure_cdp()
            res_raw = cdp.eval_js(
                """(function(){
                  function findText(root, target) {
                    for (const el of root.querySelectorAll("*")) {
                      if (el.children.length <= 2 && (el.innerText || "").trim() === target) return el;
                      if (el.shadowRoot) { const h = findText(el.shadowRoot, target); if (h) return h; }
                    }
                    return null;
                  }
                  const smsOpt = findText(document, "接收短信验证码");
                  const resend = findText(document, "重新发送") || findText(document, "获取验证码");
                  const hasInput = !!document.querySelector("input.input-lrnhMm");
                  if (hasInput && resend) {
                    resend.click();
                    return JSON.stringify({clicked: "重新发送"});
                  }
                  if (smsOpt && !hasInput) {
                    smsOpt.click();
                    return JSON.stringify({clicked: "接收短信验证码"});
                  }
                  return JSON.stringify({clicked: hasInput ? "already_sent" : ""});
                })()"""
            )
            clk = json.loads(res_raw or "{}")
            if not clk.get("clicked"):
                raise RuntimeError("当前未检测到抖音身份验证弹窗，请先扫码登录")
            time.sleep(2.5)
            logged_in, state, acc, url = self._probe_login_state(cdp)
            return {
                "ok": True,
                "logged_in": logged_in,
                "state": state,
                "clicked": clk.get("clicked"),
                "phone_mask": acc.get("phone_mask", "") if not logged_in else "",
                "url": url,
            }

    def submit_2fa_code(self, code: str):
        clean = re.sub(r"\D+", "", str(code or ""))
        if len(clean) < 4 or len(clean) > 8:
            raise ValueError("请输入 4–8 位数字短信验证码")
        with self.lock:
            cdp = self._ensure_cdp()
            code_js = json.dumps(clean)
            fill_raw = cdp.eval_js(
                f"""(function(){{
                  const inp = document.querySelector("input.input-lrnhMm") ||
                              Array.from(document.querySelectorAll("input[placeholder*='验证码']")).pop();
                  if (!inp) return JSON.stringify({{ok: false, err: "未找到二次验证短信输入框"}});
                  inp.focus();
                  const setter = Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, "value").set;
                  setter.call(inp, {code_js});
                  inp.dispatchEvent(new Event("input", {{bubbles: true}}));
                  inp.dispatchEvent(new Event("change", {{bubbles: true}}));
                  return JSON.stringify({{ok: true, valLen: inp.value.length}});
                }})()"""
            )
            f = json.loads(fill_raw or "{}")
            if not f.get("ok"):
                raise RuntimeError(f.get("err") or "填写短信验证码失败")
            time.sleep(0.5)
            cdp.eval_js(
                """(function(){
                  const btn = document.querySelector("[class*=uc_verification_component_btn][class*=primary]") ||
                              document.querySelector("[class*=uc_verification_component_btn]") ||
                              Array.from(document.querySelectorAll("div, button")).find(e => e.children.length === 0 && (e.innerText || "").trim() === "验证");
                  if (btn) btn.click();
                })()"""
            )
            # Wait up to 8s for redirect/session completion
            for _ in range(8):
                time.sleep(1.0)
                try:
                    logged_in, state, acc, url = self._probe_login_state(cdp)
                    if logged_in:
                        return {
                            "ok": True,
                            "logged_in": True,
                            "state": "logged_in",
                            "account": acc,
                            "url": url,
                        }
                except Exception:
                    continue
            logged_in, state, acc, url = self._probe_login_state(cdp)
            return {
                "ok": True,
                "logged_in": logged_in,
                "state": state,
                "account": acc if logged_in else {},
                "phone_mask": acc.get("phone_mask", "") if not logged_in else "",
                "url": url,
            }

    def logout(self):
        with self.lock:
            self.cached_account = {}
            self._stop_chromium()
            shutil.rmtree(PROFILE_DIR, ignore_errors=True)
            self._ensure_profile_dir()
            return {"ok": True, "logged_in": False, "state": "logged_out"}

    def _require_logged_in(self, cdp: CdpClient):
        logged_in, state, acc, url = self._probe_login_state(cdp)
        if not logged_in:
            if "creator.douyin.com" not in url:
                self._navigate(cdp, "https://creator.douyin.com/creator-micro/home", 3.5)
                logged_in, state, acc, url = self._probe_login_state(cdp)
        if not logged_in:
            raise PermissionError("尚未登录抖音创作者中心，请先在「我的账号」扫码绑定")
        return acc

    def list_videos(self, count: int = 20):
        count = max(1, min(50, int(count)))
        with self.lock:
            cdp = self._ensure_cdp()
            self._require_logged_in(cdp)
            cdp.events.clear()
            cdp.send("Network.enable")
            self._navigate(cdp, "https://creator.douyin.com/creator-micro/content/manage", 4.5)
            cdp.drain_events(1.5)

            # Inspect captured network responses for work_list / aweme_list JSON
            videos = []
            for ev in list(cdp.events):
                if ev.get("method") != "Network.responseReceived":
                    continue
                resp = ev.get("params", {}).get("response", {})
                u = resp.get("url", "")
                if resp.get("status") != 200:
                    continue
                if any(k in u for k in ("work_list", "aweme/list", "item/list", "media/aweme")):
                    rid = ev.get("params", {}).get("requestId")
                    try:
                        rb = cdp.send("Network.getResponseBody", {"requestId": rid}, timeout=8.0)
                        txt = rb.get("body", "")
                        if rb.get("base64Encoded"):
                            txt = base64.b64decode(txt).decode("utf-8", "replace")
                        j = json.loads(txt)
                        arr = (
                            j.get("aweme_list")
                            or j.get("item_info_list")
                            or (j.get("data") or {}).get("aweme_list")
                            or (j.get("data") or {}).get("item_list")
                            or []
                        )
                        for it in arr:
                            st = it.get("statistics") or {}
                            vid = str(it.get("aweme_id") or it.get("item_id") or "")
                            if not vid:
                                continue
                            cov = ""
                            vobj = it.get("video") or {}
                            for ck in ("cover", "origin_cover"):
                                ul = (vobj.get(ck) or {}).get("url_list") or []
                                if ul:
                                    cov = ul[0]
                                    break
                            vtitle = (it.get("desc") or it.get("item_title") or "").strip()
                            if vtitle:
                                self.video_titles[vid] = vtitle
                            videos.append(
                                {
                                    "item_id": vid,
                                    "title": vtitle,
                                    "cover_url": cov,
                                    "create_time": int(it.get("create_time") or 0),
                                    "play_count": int(st.get("play_count") or 0),
                                    "digg_count": int(st.get("digg_count") or 0),
                                    "comment_count": int(st.get("comment_count") or 0),
                                    "share_count": int(st.get("share_count") or 0),
                                    "duration_ms": int(vobj.get("duration") or it.get("duration") or 0),
                                }
                            )
                        if videos:
                            break
                    except Exception:
                        continue
            try:
                cdp.send("Network.disable")
            except Exception:
                pass
            return {
                "ok": True,
                "count": len(videos[:count]),
                "items": videos[:count],
                "account": self.cached_account,
            }

    def list_comments(self, item_id: str = "", count: int = 30):
        count = max(1, min(60, int(count)))
        with self.lock:
            cdp = self._ensure_cdp()
            self._require_logged_in(cdp)
            cdp.events.clear()
            cdp.send("Network.enable")
            target = "https://creator.douyin.com/creator-micro/interactive/comment"
            self._navigate(cdp, target, 5.0)
            cdp.drain_events(2.0)

            comments = []
            seen_ids = set()
            captured_urls = []
            for ev in list(cdp.events):
                if ev.get("method") != "Network.responseReceived":
                    continue
                resp = ev.get("params", {}).get("response", {})
                u = resp.get("url", "")
                if resp.get("status") != 200:
                    continue
                if "comment" in u.lower() and any(
                    k in u.lower() for k in ("list", "query", "manage", "item")
                ):
                    captured_urls.append(u[:140])
                    rid = ev.get("params", {}).get("requestId")
                    try:
                        rb = cdp.send("Network.getResponseBody", {"requestId": rid}, timeout=8.0)
                        txt = rb.get("body", "")
                        if rb.get("base64Encoded"):
                            txt = base64.b64decode(txt).decode("utf-8", "replace")
                        j = json.loads(txt)
                        arr = (
                            j.get("comment_info_list")
                            or j.get("comments")
                            or (j.get("data") or {}).get("comment_info_list")
                            or (j.get("data") or {}).get("comments")
                            or (j.get("data") or {}).get("list")
                            or []
                        )
                        for c in arr:
                            cid = str(c.get("comment_id") or c.get("cid") or c.get("id") or "")
                            text = str(c.get("text") or c.get("content") or "").strip()
                            if not cid or not text or cid in seen_ids:
                                continue
                            vid = str(
                                c.get("item_id")
                                or c.get("aweme_id")
                                or (c.get("item_info") or {}).get("item_id")
                                or ""
                            )
                            if item_id and vid and vid != item_id:
                                continue
                            seen_ids.add(cid)
                            uinfo = c.get("user_info") or c.get("user") or {}
                            uname = (
                                uinfo.get("screen_name")
                                or uinfo.get("nickname")
                                or c.get("user_name")
                                or "抖音用户"
                            )
                            vtitle = (
                                (c.get("item_info") or {}).get("title")
                                or (c.get("item_info") or {}).get("desc")
                                or c.get("video_title")
                                or self.video_titles.get(vid, "")
                                or ""
                            )
                            comments.append(
                                {
                                    "comment_id": cid,
                                    "item_id": vid,
                                    "video_title": str(vtitle).strip(),
                                    "user_name": str(uname).strip(),
                                    "text": text,
                                    "create_time": int(c.get("create_time") or 0),
                                    "digg_count": int(c.get("digg_count") or 0),
                                    "reply_count": int(c.get("reply_count") or c.get("reply_comment_total") or 0),
                                    "replied_by_author": bool(
                                        c.get("is_author_digged")
                                        or c.get("has_replied")
                                        or c.get("author_replied")
                                        or False
                                    ),
                                }
                            )
                    except Exception:
                        continue

            # If the page lists videos on the left and needs clicking the first video to load its comments
            if not comments:
                clicked = cdp.eval_js(
                    """(function(){
                      const items = Array.from(document.querySelectorAll("[class*=video-item],[class*=aweme],[class*=item-card]"));
                      if (items.length > 0) { items[0].click(); return true; }
                      return false;
                    })()"""
                )
                if clicked:
                    cdp.drain_events(3.0)
                    for ev in list(cdp.events):
                        if ev.get("method") != "Network.responseReceived":
                            continue
                        resp = ev.get("params", {}).get("response", {})
                        u = resp.get("url", "")
                        if resp.get("status") != 200 or "comment" not in u.lower():
                            continue
                        rid = ev.get("params", {}).get("requestId")
                        try:
                            rb = cdp.send("Network.getResponseBody", {"requestId": rid}, timeout=8.0)
                            txt = rb.get("body", "")
                            if rb.get("base64Encoded"):
                                txt = base64.b64decode(txt).decode("utf-8", "replace")
                            j = json.loads(txt)
                            arr = (
                                j.get("comment_info_list")
                                or j.get("comments")
                                or (j.get("data") or {}).get("comment_info_list")
                                or (j.get("data") or {}).get("comments")
                                or []
                            )
                            for c in arr:
                                cid = str(c.get("comment_id") or c.get("cid") or c.get("id") or "")
                                text = str(c.get("text") or c.get("content") or "").strip()
                                if not cid or not text or cid in seen_ids:
                                    continue
                                seen_ids.add(cid)
                                uinfo = c.get("user_info") or c.get("user") or {}
                                comments.append(
                                    {
                                        "comment_id": cid,
                                        "item_id": str(c.get("item_id") or c.get("aweme_id") or ""),
                                        "video_title": str((c.get("item_info") or {}).get("title") or "").strip(),
                                        "user_name": str(uinfo.get("screen_name") or uinfo.get("nickname") or "抖音用户"),
                                        "text": text,
                                        "create_time": int(c.get("create_time") or 0),
                                        "digg_count": int(c.get("digg_count") or 0),
                                        "reply_count": int(c.get("reply_count") or 0),
                                        "replied_by_author": bool(c.get("has_replied") or False),
                                    }
                                )
                        except Exception:
                            continue

            try:
                cdp.send("Network.disable")
            except Exception:
                pass
            comments.sort(key=lambda x: x.get("create_time", 0), reverse=True)
            return {
                "ok": True,
                "count": len(comments[:count]),
                "comments": comments[:count],
                "captured_api_count": len(captured_urls),
                "account": self.cached_account,
            }

    def reply_comment(self, item_id: str, comment_id: str, text: str, user_name: str = "", comment_text: str = ""):
        text = (text or "").strip()
        if not comment_id or not text:
            raise ValueError("缺少 comment_id 或回复内容")
        if len(text) > 300:
            raise ValueError("抖音评论回复长度不能超过 300 字")
        with self.lock:
            cdp = self._ensure_cdp()
            self._require_logged_in(cdp)
            cdp.events.clear()
            cdp.send("Network.enable")
            cur_url = cdp.eval_js("location.href") or ""
            if "/creator-micro/interactive/comment" not in cur_url:
                self._navigate(cdp, "https://creator.douyin.com/creator-micro/interactive/comment", 4.5)
                cdp.drain_events(1.5)

            # Locate the target comment card in the live creator page by user_name + comment_text snippet
            # (scroll down if needed to load older comments in the list).
            match_payload = json.dumps({
                "user_name": (user_name or "").strip(),
                "comment_text": (comment_text or "").strip(),
            })
            open_raw = None
            for attempt in range(5):
                open_raw = cdp.eval_js(
                    f"""(function(){{
                      const target = {match_payload};
                      const snippet = target.comment_text.replace(/\\[[^\\]]+\\]/g, "").trim().slice(0, 18);
                      const fullClean = target.comment_text.trim().slice(0, 24);
                      const cards = Array.from(document.querySelectorAll("[class*=comment-item-]"));
                      let best = null;
                      for (const c of cards) {{
                        const t = (c.innerText || "");
                        const hasUser = !target.user_name || t.includes(target.user_name);
                        const hasText = (snippet && t.includes(snippet)) || (fullClean && t.includes(fullClean));
                        if (hasUser && hasText) {{ best = c; break; }}
                      }}
                      if (!best && snippet) {{
                        best = cards.find(c => (c.innerText || "").includes(snippet)) || null;
                      }}
                      if (!best) {{
                        window.scrollBy(0, 700);
                        return JSON.stringify({{found: false, cards: cards.length}});
                      }}
                      best.scrollIntoView({{block: "center"}});
                      const btn = Array.from(best.querySelectorAll("button")).find(b => (b.innerText || "").trim() === "回复");
                      if (!btn) return JSON.stringify({{found: true, clicked: false}});
                      btn.click();
                      return JSON.stringify({{found: true, clicked: true, cardText: (best.innerText || "").slice(0, 80)}});
                    }})()"""
                )
                st = json.loads(open_raw or "{}")
                if st.get("found"):
                    break
                time.sleep(1.2)

            st = json.loads(open_raw or "{}")
            if not st.get("found") or not st.get("clicked"):
                try:
                    cdp.send("Network.disable")
                except Exception:
                    pass
                raise RuntimeError(
                    f"未在创作者评论页定位到目标评论（user={user_name!r}，已加载 {st.get('cards', 0)} 条，可能对应另一作品或已删除）"
                )

            time.sleep(0.8)
            # Find the newly opened inline reply editor (the [class*=editable-input-] below the top composer!)
            inp_raw = cdp.eval_js(
                """(function(){
                  const eds = Array.from(document.querySelectorAll("[class*=editable-input-], [contenteditable='true']"))
                    .map(e => ({el: e, rc: e.getBoundingClientRect()}))
                    .filter(x => x.rc.width > 120 && x.rc.y > 410);
                  if (!eds.length) return JSON.stringify({ok: false});
                  const ed = eds[eds.length - 1];
                  ed.el.scrollIntoView({block: "center"});
                  ed.el.focus();
                  const rc = ed.el.getBoundingClientRect();
                  return JSON.stringify({ok: true, x: Math.round(rc.x + 24), y: Math.round(rc.y + rc.height / 2)});
                })()"""
            )
            inp = json.loads(inp_raw or "{}")
            if not inp.get("ok"):
                try:
                    cdp.send("Network.disable")
                except Exception:
                    pass
                raise RuntimeError("点击「回复」后未找到内联回复输入框")

            # Click into inline editor & insert text via native CDP Input.insertText (triggers React state!)
            for ev in ("mouseMoved", "mousePressed", "mouseReleased"):
                cdp.send("Input.dispatchMouseEvent", {
                    "type": ev, "x": inp["x"], "y": inp["y"], "button": "left", "clickCount": 1
                })
            time.sleep(0.25)
            cdp.send("Input.insertText", {"text": text})
            time.sleep(0.6)

            cdp.events.clear()
            # Click the inline "发送" button (the button at y > 430, NOT the top composer button!)
            send_raw = cdp.eval_js(
                """(function(){
                  const btns = Array.from(document.querySelectorAll("button"))
                    .filter(b => (b.innerText || "").trim() === "发送")
                    .map(b => ({b, rc: b.getBoundingClientRect()}))
                    .filter(x => x.rc.y > 430 && x.rc.width > 20);
                  if (!btns.length) return JSON.stringify({clicked: false, reason: "no inline send button"});
                  const target = btns[btns.length - 1];
                  if (target.b.disabled) return JSON.stringify({clicked: false, reason: "send button still disabled"});
                  target.b.click();
                  return JSON.stringify({clicked: true, y: Math.round(target.rc.y)});
                })()"""
            )
            sr = json.loads(send_raw or "{}")
            if not sr.get("clicked"):
                try:
                    cdp.send("Network.disable")
                except Exception:
                    pass
                raise RuntimeError(f"点击「发送」按钮失败：{sr.get('reason')}")

            # Wait up to 5s and inspect captured reply API response for verification
            cdp.drain_events(3.5)
            api_ok = False
            api_err = ""
            for ev in list(cdp.events):
                if ev.get("method") != "Network.responseReceived":
                    continue
                resp = ev.get("params", {}).get("response", {})
                u = resp.get("url", "")
                if "comment" in u.lower() and any(k in u.lower() for k in ("publish", "reply", "create", "write")):
                    rid = ev.get("params", {}).get("requestId")
                    try:
                        rb = cdp.send("Network.getResponseBody", {"requestId": rid}, timeout=5.0)
                        body = rb.get("body", "")
                        if rb.get("base64Encoded"):
                            body = base64.b64decode(body).decode("utf-8", "replace")
                        j = json.loads(body)
                        sc = j.get("status_code")
                        if sc is None:
                            sc = j.get("err_no")
                        if resp.get("status") == 200 and sc == 0:
                            api_ok = True
                            break
                        else:
                            api_err = f"{u.split('?')[0]} status_code={sc} msg={j.get('status_msg') or j.get('message') or body[:120]}"
                    except Exception:
                        continue

            # Also check if reply text now appears on the page (fallback proof if response URL differed)
            if not api_ok and not api_err:
                snippet_js = json.dumps(text[:16])
                vis = cdp.eval_js(f"(document.body.innerText || '').includes({snippet_js})")
                if vis:
                    api_ok = True

            try:
                cdp.send("Network.disable")
            except Exception:
                pass

            if api_err:
                raise RuntimeError(f"抖音回复接口拒绝：{api_err}")
            if not api_ok:
                raise RuntimeError("已点击发送但未收到抖音评论提交确认回执，请在创作者后台核对是否已发出")

            return {
                "ok": True,
                "item_id": item_id,
                "comment_id": comment_id,
                "text": text,
                "replied_at": int(time.time()),
            }

    def publish_video(self, mp4_path: str, meta: dict):
        title = str(meta.get("title") or "").strip()[:30]
        description = str(meta.get("description") or "").strip()[:800]
        hashtags = [str(t).strip().lstrip("#") for t in (meta.get("hashtags") or []) if str(t).strip()]
        mode = str(meta.get("mode") or "draft").strip().lower()
        if mode not in ("draft", "publish"):
            mode = "draft"

        with self.lock:
            cdp = self._ensure_cdp()
            self._require_logged_in(cdp)
            self._navigate(cdp, "https://creator.douyin.com/creator-micro/content/upload", 4.5)

            # Locate file input and attach MP4 via CDP DOM.setFileInputFiles
            doc = cdp.send("DOM.getDocument", {"depth": -1})
            root_id = doc["root"]["nodeId"]
            q = cdp.send("DOM.querySelector", {"nodeId": root_id, "selector": "input[type='file']"})
            node_id = q.get("nodeId", 0)
            if not node_id:
                raise RuntimeError("未在创作者上传页找到视频上传控件（可能登录态已过期或页面改版）")
            cdp.send("DOM.setFileInputFiles", {"nodeId": node_id, "files": [mp4_path]})

            # Wait up to 90s for upload form to appear and upload to complete
            ready = False
            for _ in range(45):
                time.sleep(2.0)
                st_raw = cdp.eval_js(
                    """(function(){
                      const url = location.href;
                      const txt = document.body.innerText || "";
                      const hasForm = url.includes("/post/video") || url.includes("/publish") ||
                                      !!document.querySelector("input[placeholder*='标题']") ||
                                      txt.includes("发布设置") || txt.includes("暂存离开") || txt.includes("存草稿");
                      const uploading = txt.includes("上传中") && !txt.includes("重新上传") && !txt.includes("上传成功");
                      const failed = txt.includes("上传失败");
                      return JSON.stringify({url, hasForm, uploading, failed});
                    })()"""
                )
                st = json.loads(st_raw or "{}")
                if st.get("failed"):
                    raise RuntimeError("抖音创作者中心提示视频上传失败")
                if st.get("hasForm") and not st.get("uploading"):
                    ready = True
                    break
            if not ready:
                raise RuntimeError("等待视频上传完成超时（90s），请检查视频大小和网络")

            # Fill title + description + hashtags cleanly
            full_desc = description
            if hashtags:
                tag_str = " ".join(f"#{t}" for t in hashtags if f"#{t}" not in full_desc)
                if tag_str:
                    full_desc = (full_desc + "\n" + tag_str).strip() if full_desc else tag_str

            fill_payload = json.dumps({"title": title, "desc": full_desc})
            cdp.eval_js(
                f"""(function(){{
                  const p = {fill_payload};
                  const titleInp = document.querySelector("input[placeholder*='标题']") ||
                                   document.querySelector("input[placeholder*='作品标题']");
                  if (titleInp && p.title) {{
                    const setter = Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, "value").set;
                    setter.call(titleInp, p.title);
                    titleInp.dispatchEvent(new Event("input", {{bubbles: true}}));
                    titleInp.dispatchEvent(new Event("change", {{bubbles: true}}));
                  }}
                  const editor = document.querySelector(".zone-container") ||
                                 document.querySelector("[contenteditable='true']") ||
                                 document.querySelector("textarea");
                  if (editor && p.desc) {{
                    editor.focus();
                    if (editor.tagName === "TEXTAREA") {{
                      const setter = Object.getOwnPropertyDescriptor(window.HTMLTextAreaElement.prototype, "value").set;
                      setter.call(editor, p.desc);
                      editor.dispatchEvent(new Event("input", {{bubbles: true}}));
                    }} else {{
                      document.execCommand("selectAll", false, null);
                      document.execCommand("insertText", false, p.desc);
                    }}
                  }}
                }})()"""
            )
            time.sleep(1.5)

            # Click Draft ("暂存离开" / "存草稿") or Publish ("发布")
            mode_js = json.dumps(mode)
            click_raw = cdp.eval_js(
                f"""(function(){{
                  const mode = {mode_js};
                  const targets = mode === "publish"
                    ? ["发布"]
                    : ["暂存离开", "存草稿", "保存草稿"];
                  const btns = Array.from(document.querySelectorAll("button"));
                  for (const label of targets) {{
                    const b = btns.find(x => (x.innerText || "").trim() === label && !x.disabled);
                    if (b) {{
                      b.click();
                      return JSON.stringify({{clicked: label}});
                    }}
                  }}
                  return JSON.stringify({{clicked: "", available: btns.map(x => (x.innerText || "").trim()).filter(Boolean).slice(0, 20)}});
                }})()"""
            )
            clk = json.loads(click_raw or "{}")
            if not clk.get("clicked"):
                raise RuntimeError(
                    f"未找到目标按钮（mode={mode}，当前页面按钮：{clk.get('available')}）"
                )
            time.sleep(3.0)
            # Confirm draft dialog if a secondary confirm button appears
            if mode == "draft":
                cdp.eval_js(
                    """(function(){
                      const btns = Array.from(document.querySelectorAll("button"));
                      const ok = btns.find(b => ["确定", "确认", "保存并离开"].includes((b.innerText || "").trim()));
                      if (ok) ok.click();
                    })()"""
                )
                time.sleep(2.0)

            after_url = cdp.eval_js("location.href") or ""
            after_txt = (cdp.eval_js("(document.body.innerText || '').slice(0, 240)") or "").strip()
            return {
                "ok": True,
                "mode": mode,
                "clicked_button": clk.get("clicked"),
                "title": title,
                "page_url": after_url,
                "status_snippet": after_txt[:160],
                "submitted_at": int(time.time()),
            }


BROWSER = CreatorBrowser()


class ThreadedHTTPServer(socketserver.ThreadingMixIn, http.server.HTTPServer):
    daemon_threads = True
    allow_reuse_address = True


class BridgeHandler(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, fmt, *args):
        # Quiet access logging (never log auth headers or cookies)
        sys.stderr.write(f"[dy-creator] {self.command} {self.path.split('?')[0]}\n")
        sys.stderr.flush()

    def _send_json(self, code: int, obj: dict):
        body = json.dumps(obj, ensure_ascii=False).encode("utf-8")
        try:
            self.send_response(code)
            self.send_header("Content-Type", "application/json; charset=utf-8")
            self.send_header("Content-Length", str(len(body)))
            self.send_header("Cache-Control", "no-store")
            self.send_header("Connection", "close")
            self.end_headers()
            self.wfile.write(body)
        except (BrokenPipeError, ConnectionResetError):
            pass

    def _read_json_body(self) -> dict:
        cl = int(self.headers.get("Content-Length") or "0")
        if cl <= 0:
            return {}
        if cl > 2 * 1024 * 1024:
            raise ValueError("JSON body too large")
        raw = self.rfile.read(cl)
        return json.loads(raw.decode("utf-8"))

    def do_GET(self):
        parsed = urllib.parse.urlsplit(self.path)
        path = parsed.path
        qs = urllib.parse.parse_qs(parsed.query)
        try:
            if path == "/health":
                self._send_json(200, {"ok": True, "service": "aginx-dy-creator"})
            elif path == "/status":
                self._send_json(200, BROWSER.get_status())
            elif path == "/login/poll":
                self._send_json(200, BROWSER.poll_login())
            elif path == "/videos":
                count = int((qs.get("count") or ["20"])[0])
                self._send_json(200, BROWSER.list_videos(count))
            elif path == "/comments":
                item_id = (qs.get("item_id") or [""])[0]
                count = int((qs.get("count") or ["30"])[0])
                self._send_json(200, BROWSER.list_comments(item_id, count))
            else:
                self._send_json(404, {"ok": False, "error": "not found"})
        except PermissionError as e:
            self._send_json(401, {"ok": False, "error": str(e)})
        except Exception as e:
            self._send_json(500, {"ok": False, "error": str(e)})

    def do_POST(self):
        parsed = urllib.parse.urlsplit(self.path)
        path = parsed.path
        try:
            if path == "/login/qr":
                body = self._read_json_body()
                force = bool(body.get("force_refresh", False))
                self._send_json(200, BROWSER.start_qr_login(force_refresh=force))
            elif path == "/login/2fa/sms":
                self._send_json(200, BROWSER.trigger_2fa_sms())
            elif path == "/login/2fa/verify":
                body = self._read_json_body()
                self._send_json(200, BROWSER.submit_2fa_code(str(body.get("code") or "")))
            elif path == "/logout":
                self._send_json(200, BROWSER.logout())
            elif path == "/comments/reply":
                body = self._read_json_body()
                res = BROWSER.reply_comment(
                    str(body.get("item_id") or ""),
                    str(body.get("comment_id") or ""),
                    str(body.get("text") or ""),
                    str(body.get("user_name") or ""),
                    str(body.get("comment_text") or ""),
                )
                self._send_json(200, res)
            elif path == "/publish/upload":
                cl = int(self.headers.get("Content-Length") or "0")
                if cl <= 0 or cl > MAX_UPLOAD_BYTES:
                    self._send_json(400, {"ok": False, "error": f"无效视频大小（上限 {MAX_UPLOAD_BYTES // (1024*1024)} MB）"})
                    return
                meta_b64 = self.headers.get("X-Dy-Meta") or ""
                meta = json.loads(base64.b64decode(meta_b64).decode("utf-8")) if meta_b64 else {}
                tmp_path = os.path.join(tempfile.gettempdir(), f"dy-pub-{uuid.uuid4().hex}.mp4")
                try:
                    fd = os.open(tmp_path, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
                    with os.fdopen(fd, "wb") as out:
                        rem = cl
                        while rem > 0:
                            chunk = self.rfile.read(min(65536, rem))
                            if not chunk:
                                break
                            out.write(chunk)
                            rem -= len(chunk)
                    res = BROWSER.publish_video(tmp_path, meta)
                    self._send_json(200, res)
                finally:
                    try:
                        os.unlink(tmp_path)
                    except Exception:
                        pass
            else:
                self._send_json(404, {"ok": False, "error": "not found"})
        except PermissionError as e:
            self._send_json(401, {"ok": False, "error": str(e)})
        except ValueError as e:
            self._send_json(400, {"ok": False, "error": str(e)})
        except Exception as e:
            self._send_json(500, {"ok": False, "error": str(e)})


def main():
    def _sig(_s, _f):
        BROWSER._stop_chromium()
        sys.exit(0)

    signal.signal(signal.SIGTERM, _sig)
    signal.signal(signal.SIGINT, _sig)

    srv = ThreadedHTTPServer((BIND_HOST, BIND_PORT), BridgeHandler)
    sys.stderr.write(f"[dy-creator] listening on http://{BIND_HOST}:{BIND_PORT}\n")
    sys.stderr.flush()
    srv.serve_forever()


if __name__ == "__main__":
    main()
