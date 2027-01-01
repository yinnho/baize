#!/usr/bin/env bash
# bench-diting-ui.sh — Deterministic Baize ↔ Diting UI Compositor 2D Game / Micro-App Benchmark
# & Wave 23 A/B Comparison Harness.
#
# Usage:
#   ./system/scripts/bench-diting-ui.sh [--diting <bin>] [--label <name>] [--out <json>] [--compare <base.json>]
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
SCENES_DIR="${REPO_ROOT}/system/benchmarks/web-2d"
DITING_BIN="${DITING_BIN:-$(command -v diting || true)}"
LABEL="current"
OUT_JSON=""
COMPARE_JSON=""
DURATION_SEC="3.0"

while [ $# -gt 0 ]; do
  case "$1" in
    --diting)   shift; DITING_BIN="${1:-}" ;;
    --label)    shift; LABEL="${1:-current}" ;;
    --out)      shift; OUT_JSON="${1:-}" ;;
    --compare)  shift; COMPARE_JSON="${1:-}" ;;
    --duration) shift; DURATION_SEC="${1:-3.0}" ;;
    -h|--help)
      sed -n '2,8p' "$0" | sed 's/^# \{0,1\}//'
      exit 0
      ;;
    *) echo "Unknown arg: $1" >&2; exit 2 ;;
  esac
  shift
done

if [ -z "${DITING_BIN}" ] || [ ! -x "${DITING_BIN}" ]; then
  echo "FATAL: diting binary not found (pass --diting /path/to/diting)" >&2
  exit 1
fi

python3 - "${DITING_BIN}" "${SCENES_DIR}" "${LABEL}" "${DURATION_SEC}" "${OUT_JSON}" "${COMPARE_JSON}" <<'PY'
import json, os, select, signal, socket, subprocess, sys, tempfile, time

diting_bin, scenes_dir, label, dur_s, out_json, compare_json = sys.argv[1:7]
dur_s = float(dur_s)

SCENES = [
    ("01-2048",          "01-2048/index.html",          480, 640),
    ("02-flappy-canvas", "02-flappy-canvas/index.html", 480, 720),
    ("03-pixel-action",  "03-pixel-action/index.html",  640, 480),
    ("04-charts-list",   "04-charts-list/index.html",   640, 680),
    ("05-shadow-dom",    "05-shadow-dom/index.html",    640, 640),
]

PRELOAD_JS = """(function(){
  if (!window.__ditingHost || !window.__ditingHost.onEvent) return;
  window.__ditingHost.onEvent(function(type){
    if (type === "collect_stats" && typeof window.__benchStats === "function") {
      try { window.__ditingHost.call("bench_report", window.__benchStats()); } catch (e) {}
    }
  });
})();"""

def get_rss_mb(pid):
    try:
        out = subprocess.check_output(["ps", "-o", "rss=", "-p", str(pid)], text=True).strip()
        return round(int(out) / 1024.0, 2) if out else 0.0
    except Exception:
        return 0.0

def send_ndjson(sock, obj):
    sock.sendall((json.dumps(obj, separators=(",", ":")) + "\n").encode("utf-8"))

def run_scene(scene_id, rel_path, w, h):
    entry = os.path.join(scenes_dir, rel_path)
    tmpdir = tempfile.mkdtemp(prefix=f"baize-bench-{scene_id}-")
    sock_path = os.path.join(tmpdir, "diting-ui.sock")
    state_path = os.path.join(tmpdir, "state.json")

    env = os.environ.copy()
    env["DITING_BIND"] = "127.0.0.1:0"
    proc = subprocess.Popen(
        [diting_bin, f"--ui-compositor={sock_path}"],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.PIPE,
        env=env,
    )
    peak_rss = 0.0
    try:
        deadline = time.monotonic() + 8.0
        while not os.path.exists(sock_path) and time.monotonic() < deadline:
            if proc.poll() is not None:
                raise RuntimeError(f"diting exited early rc={proc.returncode}")
            time.sleep(0.02)
        if not os.path.exists(sock_path):
            raise RuntimeError("diting-ui.sock did not appear")

        s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        s.connect(sock_path)
        s.setblocking(False)

        t_open = time.monotonic()
        send_ndjson(s, {
            "op": "open",
            "session": scene_id,
            "entry": entry,
            "width": w,
            "height": h,
            "sandbox": True,
            "app_root": os.path.dirname(entry),
            "state_path": state_path,
            "preload_js": PRELOAD_JS,
            "dmabuf": False,
            "double_buffer": True,
        })

        buf = b""
        first_frame_ms = None
        frame_ts = []
        page_stats = None
        input_step = 0
        next_input = t_open + 0.35
        end_at = t_open + dur_s + 0.4
        stats_requested = False

        while time.monotonic() < end_at + 1.2:
            now = time.monotonic()
            peak_rss = max(peak_rss, get_rss_mb(proc.pid))

            if first_frame_ms is not None and now >= next_input and now < end_at:
                if scene_id == "01-2048":
                    k = ["ArrowLeft", "ArrowDown", "ArrowRight", "ArrowUp"][input_step % 4]
                    send_ndjson(s, {"op": "key", "session": scene_id, "phase": "press", "key": k, "code": k})
                elif scene_id == "02-flappy-canvas":
                    k = " " if (input_step % 2 == 0) else "ArrowUp"
                    c = "Space" if k == " " else "ArrowUp"
                    send_ndjson(s, {"op": "key", "session": scene_id, "phase": "press", "key": k, "code": c})
                elif scene_id == "03-pixel-action":
                    phase_mod = input_step % 8
                    if phase_mod == 0:
                        send_ndjson(s, {"op": "key", "session": scene_id, "phase": "down", "key": "w", "code": "KeyW", "text": "w", "modifiers": 0})
                        send_ndjson(s, {"op": "key", "session": scene_id, "phase": "down", "key": "d", "code": "KeyD", "text": "d", "modifiers": 0})
                    elif phase_mod in (1, 2):
                        send_ndjson(s, {"op": "key", "session": scene_id, "phase": "down", "key": "ArrowRight", "code": "ArrowRight", "modifiers": 1, "repeat": True})
                    elif phase_mod == 3:
                        send_ndjson(s, {"op": "key", "session": scene_id, "phase": "up", "key": "w", "code": "KeyW", "modifiers": 0})
                        send_ndjson(s, {"op": "key", "session": scene_id, "phase": "up", "key": "d", "code": "KeyD", "modifiers": 0})
                    elif phase_mod == 4:
                        send_ndjson(s, {"op": "mouse", "session": scene_id, "phase": "down", "x": 200, "y": 200, "button": "left", "buttons": 1, "click_count": 1, "modifiers": 0})
                    elif phase_mod in (5, 6):
                        send_ndjson(s, {"op": "mouse", "session": scene_id, "phase": "move", "x": 220 + phase_mod * 20, "y": 210 + phase_mod * 10, "buttons": 1, "modifiers": 0})
                    else:
                        send_ndjson(s, {"op": "mouse", "session": scene_id, "phase": "up", "x": 360, "y": 280, "button": "left", "buttons": 0, "click_count": 1, "modifiers": 0})
                elif scene_id == "04-charts-list":
                    send_ndjson(s, {"op": "wheel", "session": scene_id, "x": 300, "y": 420, "dx": 0.0, "dy": 120.0})
                input_step += 1
                next_input = now + 0.08

            if now >= end_at and not stats_requested:
                stats_requested = True
                send_ndjson(s, {"op": "host_event", "session": scene_id, "type": "collect_stats", "payload": {}})

            rlist, _, _ = select.select([s], [], [], 0.02)
            if rlist:
                chunk = s.recv(65536)
                if not chunk:
                    break
                buf += chunk
                while b"\n" in buf:
                    line, buf = buf.split(b"\n", 1)
                    if not line.strip():
                        continue
                    try:
                        ev = json.loads(line.decode("utf-8", "replace"))
                    except Exception:
                        continue
                    et = ev.get("event")
                    if et == "frame_ready":
                        ts = time.monotonic()
                        if first_frame_ms is None:
                            first_frame_ms = round((ts - t_open) * 1000.0, 1)
                        frame_ts.append(ts)
                    elif et == "host_call" and ev.get("method") == "bench_report":
                        page_stats = ev.get("params") or {}
                        send_ndjson(s, {"op": "host_reply", "session": scene_id, "id": ev.get("id"), "ok": True, "result": {}})
                        break
            if page_stats is not None:
                break

        try:
            send_ndjson(s, {"op": "close", "session": scene_id})
        except Exception:
            pass
        s.close()

        dts = sorted((frame_ts[i] - frame_ts[i - 1]) * 1000.0 for i in range(1, len(frame_ts)))
        n = len(dts)
        total_ms = sum(dts)
        drops = sum(1 for d in dts if d > 20.0)
        return {
            "scene": scene_id,
            "first_frame_ms": first_frame_ms or 0.0,
            "host_frames": len(frame_ts),
            "host_fps": round(n * 1000.0 / total_ms, 2) if total_ms > 0 else 0.0,
            "host_p50_ms": round(dts[int(n * 0.5)], 2) if n else 0.0,
            "host_p95_ms": round(dts[int(n * 0.95)], 2) if n else 0.0,
            "host_drop_pct": round(drops * 100.0 / n, 2) if n else 0.0,
            "peak_rss_mb": peak_rss,
            "page": page_stats or {},
        }
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=2)
        except Exception:
            proc.kill()
        for fn in os.listdir(tmpdir):
            try:
                os.unlink(os.path.join(tmpdir, fn))
            except Exception:
                pass
        try:
            os.rmdir(tmpdir)
        except Exception:
            pass

ver = subprocess.check_output([diting_bin, "--version"], text=True).strip()
results = [run_scene(sid, rel, w, h) for (sid, rel, w, h) in SCENES]
report = {
    "label": label,
    "diting_version": ver,
    "diting_bin": diting_bin,
    "timestamp": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
    "scenes": results,
}

if out_json:
    os.makedirs(os.path.dirname(os.path.abspath(out_json)), exist_ok=True)
    with open(out_json, "w", encoding="utf-8") as f:
        json.dump(report, f, indent=2, ensure_ascii=False)

print(f"\n### Baize ↔ Diting UI Compositor Benchmark [{label}] ({ver})\n")
print("| Scene | First Frame | Host FPS | Host P50 / P95 | Drop >20ms | Page rAF FPS | Input Latency | Peak RSS |")
print("|---|---:|---:|---:|---:|---:|---:|---:|")
for r in results:
    p = r["page"]
    p_fps = p.get("fps", "-")
    i_lat = f"{p.get('avg_input_ms')}ms" if "avg_input_ms" in p else "-"
    print(f"| `{r['scene']}` | {r['first_frame_ms']} ms | {r['host_fps']} | {r['host_p50_ms']} / {r['host_p95_ms']} ms | {r['host_drop_pct']}% | {p_fps} | {i_lat} | {r['peak_rss_mb']} MB |")

for r in results:
    if r["scene"] == "03-pixel-action" and r["page"]:
        p = r["page"]
        print(f"\n**Multi-Key & Pointer Audit (`03-pixel-action`)**: key_down={p.get('key_down')} key_up={p.get('key_up')} repeat={p.get('key_repeat')} max_concurrent={p.get('max_concurrent_keys')} shift_combos={p.get('shift_combos')} mouse_moves={p.get('mouse_moves')} drag_moves={p.get('drag_moves')} clicks={p.get('mouse_clicks')}")
    if r["scene"] == "05-shadow-dom" and r["page"]:
        p = r["page"]
        print(f"**Shadow DOM Audit (`05-shadow-dom`)**: shadow_supported={p.get('shadow_supported')} widgets={p.get('widgets')}")

if compare_json and os.path.exists(compare_json):
    with open(compare_json, encoding="utf-8") as f:
        base = json.load(f)
    bmap = {s["scene"]: s for s in base.get("scenes", [])}
    print(f"\n### A/B Comparison: `{base.get('label')}` -> `{label}`\n")
    print("| Scene | First Frame Δ | Host FPS Δ | Host P95 Δ | Peak RSS Δ |")
    print("|---|---:|---:|---:|---:|")
    for r in results:
        b = bmap.get(r["scene"])
        if not b:
            continue
        dff = round(r["first_frame_ms"] - b["first_frame_ms"], 1)
        dfps = round(r["host_fps"] - b["host_fps"], 2)
        dp95 = round(r["host_p95_ms"] - b["host_p95_ms"], 2)
        drss = round(r["peak_rss_mb"] - b["peak_rss_mb"], 2)
        print(f"| `{r['scene']}` | {dff:+} ms | {dfps:+} | {dp95:+} ms | {drss:+} MB |")
PY
