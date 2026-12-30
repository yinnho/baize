# `baize.app.v1` Verified Starter Templates

> **Parent skill**: `https://aginx.net/apps/SKILL.md`
> Copy and adapt the exact minimal template matching your chosen `kind` (`web`, `hybrid`, or `tui`). All 3 templates satisfy `diting ui-check`, CSS variable isolation (`--app-*`), `env_clear()` safety, and `aarch64-unknown-linux-musl` static compilation.

---

## Template 1: `web` App (Zero Backend, Persistent KV + AI `ask`)

### `app.json`
```json
{
  "schema": "baize.app.v1",
  "id": "quick-counter",
  "name": "随手计数",
  "version": "0.1.0",
  "kind": "web",
  "author": "your-name",
  "description": "离线持久化计数器，支持调用白泽总结"
}
```

### `index.html`
```html
<!DOCTYPE html>
<html lang="zh-CN">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width, initial-scale=1.0, user-scalable=no" />
<title>随手计数</title>
<style>
  :root {
    --app-bg: #f2f2f7;
    --app-card: #ffffff;
    --app-ink: #1c1c1e;
    --app-sub: #52525b;
    --app-border: rgba(0, 0, 0, 0.08);
    --app-accent: #007aff;
  }
  * { box-sizing: border-box; margin: 0; padding: 0; user-select: none; }
  html, body {
    width: 100%; height: 100%; overflow: hidden;
    background: var(--app-bg); color: var(--app-ink);
    font-family: -apple-system, BlinkMacSystemFont, "PingFang SC", "Noto Sans CJK SC", sans-serif;
  }
  .page { width: 100%; height: 100%; display: flex; flex-direction: column; }
  .topbar {
    height: 118px; padding: 40px 32px 14px 128px;
    background: var(--app-card); border-bottom: 1px solid var(--app-border);
    display: flex; align-items: center; justify-content: space-between; flex-shrink: 0;
  }
  .title { font-size: 38px; font-weight: 800; }
  .body { flex: 1; min-height: 0; overflow-y: auto; padding: 28px 32px 680px; }
  .card {
    background: var(--app-card); border: 1.5px solid var(--app-border);
    border-radius: 24px; padding: 36px; text-align: center; margin-bottom: 24px;
  }
  .num { font-size: 120px; font-weight: 800; color: var(--app-accent); line-height: 1.1; margin-bottom: 28px; }
  .row { display: flex; gap: 16px; justify-content: center; }
  .btn {
    padding: 20px 44px; border-radius: 18px; border: none;
    background: var(--app-accent); color: #ffffff; font-size: 30px; font-weight: 700;
  }
  .btn.sec { background: #e5e7eb; color: var(--app-ink); }
  .note { margin-top: 20px; font-size: 26px; color: var(--app-sub); text-align: left; line-height: 1.5; }
</style>
</head>
<body>
<div class="page">
  <div class="topbar"><div class="title">随手计数</div></div>
  <div class="body">
    <div class="card">
      <div class="num" id="num">0</div>
      <div class="row">
        <button class="btn" id="btn-add">+1</button>
        <button class="btn sec" id="btn-reset">归零</button>
      </div>
    </div>
    <div class="card">
      <button class="btn" id="btn-ai" style="width:100%">让白泽给一句鼓励</button>
      <div class="note" id="note"></div>
    </div>
  </div>
</div>
<script>
(function () {
  var count = 0;
  function hostCall(method, params) {
    if (!window.__ditingHost || !window.__ditingHost.call) return Promise.resolve({});
    return window.__ditingHost.call(method, params || {});
  }
  function render() {
    document.getElementById("num").textContent = String(count);
  }
  hostCall("storage_get", { key: "count" }).then(function (r) {
    if (r && typeof r.value === "number") { count = r.value; render(); }
  });
  document.getElementById("btn-add").addEventListener("click", function () {
    count += 1; render(); hostCall("storage_set", { key: "count", value: count });
  });
  document.getElementById("btn-reset").addEventListener("click", function () {
    count = 0; render(); hostCall("storage_set", { key: "count", value: 0 });
  });
  document.getElementById("btn-ai").addEventListener("click", function () {
    document.getElementById("note").textContent = "思考中...";
    hostCall("ask", { prompt: "我刚完成了 " + count + " 次打卡，用一句简短中文鼓励我。" }).then(function (r) {
      document.getElementById("note").textContent = (r && r.reply) ? r.reply : "已完成 " + count + " 次！";
    });
  });
})();
</script>
</body>
</html>
```

---

## Template 2: `hybrid` App (HTML + Zero-Dependency Static Rust Backend)

### Directory Layout (Development vs Staged Bundle)
```text
my-notes/                 # dev workspace
├── app.json
├── index.html
└── backend/              # DO NOT pack backend/ into .baizeapp.tar.gz!
    ├── Cargo.toml
    └── src/main.rs
```

### `app.json`
```json
{
  "schema": "baize.app.v1",
  "id": "my-notes",
  "name": "本地笔记",
  "version": "0.1.0",
  "kind": "hybrid",
  "author": "your-name",
  "description": "纯 Rust 静态后端持久化笔记（数据保存在 /home/data/my-notes）",
  "backend": {
    "bin": "bin/notes-cli",
    "timeout_secs": 15,
    "network": false
  }
}
```

### `backend/Cargo.toml`
```toml
[package]
name = "notes-cli"
version = "0.1.0"
edition = "2021"

[dependencies]
serde = { version = "1", features = ["derive"] }
serde_json = "1"

[profile.release]
lto = true
opt-level = "z"
strip = true
codegen-units = 1
```

### `backend/src/main.rs`
```rust
use std::env;
use std::fs;
use std::io::{self, Read};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::json;

#[derive(Serialize, Deserialize, Default)]
struct NotesStore {
    items: Vec<String>,
}

fn store_path() -> PathBuf {
    let dir = env::var("BAIZE_APP_DATA").unwrap_or_else(|_| ".".into());
    PathBuf::from(dir).join("notes.json")
}

fn load_store() -> NotesStore {
    fs::read_to_string(store_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_store(st: &NotesStore) -> Result<(), String> {
    let p = store_path();
    if let Some(parent) = p.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = p.with_extension("json.tmp");
    let raw = serde_json::to_vec_pretty(st).map_err(|e| e.to_string())?;
    fs::write(&tmp, raw).map_err(|e| e.to_string())?;
    fs::rename(&tmp, &p).map_err(|e| e.to_string())
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let cmd = args.first().map(String::as_str).unwrap_or("list");

    let out = match cmd {
        "add" => {
            let mut input = String::new();
            let _ = io::stdin().read_to_string(&mut input);
            let text = input.trim().to_string();
            if text.is_empty() {
                json!({ "ok": false, "error": "empty note" })
            } else {
                let mut st = load_store();
                st.items.insert(0, text);
                match save_store(&st) {
                    Ok(()) => json!({ "ok": true, "items": st.items }),
                    Err(e) => json!({ "ok": false, "error": e }),
                }
            }
        }
        "list" => {
            let st = load_store();
            json!({ "ok": true, "items": st.items })
        }
        other => json!({ "ok": false, "error": format!("unknown subcommand: {other}") }),
    };

    println!("{out}");
}
```

### Frontend `app_exec` Invocation Snippet (`index.html`)
```js
function execBackend(args, stdin) {
  if (!window.__ditingHost || !window.__ditingHost.call) {
    return Promise.resolve({ ok: false, json: { ok: true, items: [] } });
  }
  return window.__ditingHost.call("app_exec", {
    args: args || [],
    stdin: stdin || ""
  });
}

// List notes:
execBackend(["list"]).then(function (res) {
  var items = (res && res.json && res.json.items) ? res.json.items : [];
  // render items...
});

// Add note (passes user input safely via stdin, zero shell escaping):
execBackend(["add"], "买两箱矿泉水").then(function (res) {
  if (res && res.ok && res.json && res.json.ok) {
    // refresh UI...
  }
});
```

### Cross-Compile & Stage
```sh
(cd my-notes/backend && cargo zigbuild --release --target aarch64-unknown-linux-musl)
rm -rf /tmp/stage-my-notes && mkdir -p /tmp/stage-my-notes/bin
cp my-notes/app.json my-notes/index.html /tmp/stage-my-notes/
cp my-notes/backend/target/aarch64-unknown-linux-musl/release/notes-cli /tmp/stage-my-notes/bin/notes-cli
chmod 0755 /tmp/stage-my-notes/bin/notes-cli
file /tmp/stage-my-notes/bin/notes-cli
baize-app pack /tmp/stage-my-notes ./dist
```

---

## Template 3: `tui` App (Full-Screen Native Terminal Binary)

### `app.json`
```json
{
  "schema": "baize.app.v1",
  "id": "codex",
  "name": "Codex",
  "version": "0.1.0",
  "kind": "tui",
  "author": "community",
  "exec": ["bin/codex"],
  "cwd": "/home"
}
```

### Quick Registration on Device (or Bundle Export)
```sh
# Directly register any static aarch64-unknown-linux-musl ELF on-device:
baize-app register-tui codex "Codex" ./codex-aarch64-unknown-linux-musl
# Export as a distributable .baizeapp.tar.gz + .sha256:
baize-app pack /home/ui/apps/codex ./dist
```

---

## Real Production References in `yinnho/baize`

- Pure `web` (2.8 KB): `apps/pomodoro/`
- Zero-dep Rust `hybrid` `/proc` + `/sys` telemetry (199 KB): `apps/sysmon/`
- Local `diting :8089` Rust `hybrid` automation app (245 KB): `apps/waimai/`
- Live market catalog JSON (`baize.store.v1`): `https://duphub.com/releases/apps/index.json`
