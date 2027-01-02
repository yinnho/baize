# Baize App Standard (`baize.app.v1`) · 白泽应用开发与分发标准

> **面向 AI Agent（推荐直接喂链接）**：[`https://aginx.net/apps/SKILL.md`](https://aginx.net/apps/SKILL.md)（含完整执行步骤、`diting` 避坑与 `baize.store.v1` 市场协议；模板见 [`https://aginx.net/apps/examples.md`](https://aginx.net/apps/examples.md)；仓内真源 [`skills/baize-app-dev/SKILL.md`](skills/baize-app-dev/SKILL.md)）。
>
> **白泽让「一句话生成的 HTML 轻应用」和「用 Rust / Go / C / Zig 编写的重型原生应用」共用同一套标准、同一张桌面、同一个下载安装流程。**  
> 第三方应用、个人私有业务应用完全独立于操作系统仓库之外，无需修改一行 OS 源码，也不必随开源系统一起打包。

---

## 1. 三种官方应用形态（`kind`）

所有用户安装的应用统一落盘在设备的 **`/home/ui/apps/<id>/`**，应用专属持久化数据隔离在 **`/home/data/<id>/`**（权限 `0700`，重装或升级应用时不清空数据）。

| `kind` | 形态 | 组成文件 | 典型场景 |
|---|---|---|---|
| **`web`** | 纯前端微应用 | `app.json` + `index.html`（+ 可选静态资源） | 白泽现场一句话生成的工具、小游戏、计算器、看板（调用 `storage_*` 与 `ask` 大模型 RPC） |
| **`hybrid`** | **HTML 界面 + 原生 Rust/Go/C 后端** | `app.json` + `index.html` + `bin/<exe>`（静态 `aarch64-unknown-linux-musl`） | **需要本地数据库、SQLite、爬虫、文件索引、高性能计算或复杂个人业务的独立应用**（UI 由 `diting` 渲染，通过沙箱 RPC `app_exec` 调用自己的 `bin/<exe>`） |
| **`tui`** | 全屏原生终端应用 | `app.json` + `bin/<exe>`（或引用系统 PATH 命令） | Claude Code / Codex / Grok / `htop` / Rust `ratatui` 终端程序，点击桌面图标直接全屏跑在自研 VT100/Truecolor 终端中 |

---

## 2. 分发包格式（`.baizeapp.tar.gz`）

标准白泽应用包是一个标准 gzip 压缩的 POSIX `ustar` tar 包，推荐命名为 `<id>-<version>.baizeapp.tar.gz`（附带 `.sha256` 校验文件）：

```text
my-app-1.0.0.baizeapp.tar.gz
├── app.json          # 必填：baize.app.v1 清单
├── index.html        # kind="web" 和 kind="hybrid" 必填；kind="tui" 省略
├── assets/           # 可选：图片、CSS、JS、字体等静态资源
└── bin/              # kind="hybrid" 必填；kind="tui" 自带二进制时使用
    └── my-backend    # 推荐静态编译的 aarch64-unknown-linux-musl ELF（也支持 POSIX #!/bin/sh）
```

> **打包兼容性**：安装器同时接受根目录平铺（`./app.json`）以及单层目录包裹（`my-app/app.json`），并会自动忽略 macOS 生成的 `.DS_Store` 和 `._*`。

### 严格安全约束（安装器强制拦截）
1. **体积与条目上限**：压缩包 ≤ 64 MiB，解压总大小 ≤ 160 MiB，条目数 ≤ 512。
2. **禁止危险 tar 类型**：严禁软链接（symlink）、硬链接（hardlink）、设备节点与 FIFO；严禁绝对路径（`/etc/...`）与目录穿越（`..`）。
3. **系统核心应用保护**：禁止覆盖系统保留 ID（`phone`、`sms`、`jianmu`、`mail`、`store`、`camera`、`photos`、`video`、`music`、`files`、`gzh`、`douyin`、`shop`、`settings`、`android`）；特权兼容舱管理应用 `taixu` 仅允许从内置官方 DupHub 市场安装或升级。
4. **强制完整性与传输安全**：远程安装仅允许 `https://` 且必须提供 `--sha256`（或市场清单 64 位 SHA-256 校验值）；严禁明文 `http://`。
5. **可执行权限**：安装器自动为 `bin/` 下的文件赋予 `0755` 权限，其余文件 `0644`。

---

## 3. 清单规范（`app.json`）

### A. `kind: "hybrid"`（HTML + 原生 Rust 后端，完整字段）

```json
{
  "schema": "baize.app.v1",
  "id": "chronicle",
  "name": "编年笔记",
  "version": "1.0.0",
  "kind": "hybrid",
  "author": "your-name",
  "description": "离线 Rust SQLite 知识与编年整理工具",
  "icon": "chronicle",
  "backend": {
    "bin": "bin/chronicle-cli",
    "timeout_secs": 30,
    "network": true,
    "env": {
      "CHRONICLE_LANG": "zh"
    }
  }
}
```

| 字段 | 必填 | 约束说明 |
|---|---|---|
| `schema` | 推荐 | 固定 `"baize.app.v1"` |
| `id` | **是** | 全局唯一应用 ID：仅允许 ASCII 字母、数字、`-`、`_`，长度 `1..=48`，不能以 `.` 或 `-` 开头 |
| `name` | **是** | 桌面显示的简短中文/英文名（建议 ≤ 8 字） |
| `version` | 推荐 | SemVer 版本号，如 `"1.0.0"` |
| `kind` | **是** | `"web"` \| `"hybrid"` \| `"tui"`（缺省为 `"web"`） |
| `author` | 可选 | 作者或组织名 |
| `description` | 可选 | 一句话简介 |
| `backend.bin` | `hybrid` 必填 | **必须为 `"bin/<单文件名>"`**（严禁绝对路径或 `..`），指向包内二进制 |
| `backend.timeout_secs` | 可选 | 单次 `app_exec` 超时秒数，默认 `30`，硬上限 `120` |
| `backend.network` | 可选 | 默认 `true`；为 `true` 时自动继承「设置 → 网络代理」的非敏感 `HTTP(S)_PROXY` / `NO_PROXY` |
| `backend.env` | 可选 | 应用自定义非敏感静态环境变量（禁止覆盖 `PATH`/`HOME`/`LD_PRELOAD`/`LD_LIBRARY_PATH`/`DYLD_*`/`BAIZE_APP_*`） |

### B. `kind: "web"`（纯 HTML 微应用）

```json
{
  "schema": "baize.app.v1",
  "id": "pomodoro",
  "name": "番茄钟",
  "version": "1.0.0",
  "kind": "web",
  "author": "baize"
}
```

### C. `kind: "tui"`（原生全屏终端应用）

```json
{
  "schema": "baize.app.v1",
  "id": "my-monitor",
  "name": "系统监控",
  "version": "1.0.0",
  "kind": "tui",
  "exec": ["bin/my-monitor", "--compact"],
  "cwd": "/home"
}
```
> 安全约束：第三方分发的 `.baizeapp.tar.gz` `tui` 应用包，`exec[0]` **必须**为包内 `"bin/<单文件名>"`（严禁指向任意系统绝对路径，并禁止在 `env` 中覆盖 `PATH`/`HOME`/`LD_PRELOAD`/`LD_LIBRARY_PATH` 等敏感变量）。

---

## 4. 宿主桥接契约（Host Bridge & `app_exec` 沙箱）

所有 `web` 与 `hybrid` 应用在 `diting` 沙箱内通过 `window.__ditingHost.call(method, params)` 与操作系统通信：

### 4.1 通用 RPC（所有第三方 `web` / `hybrid` 应用可用）

| 方法 | 参数 | 返回值 | 说明 |
|---|---|---|---|
| `storage_get` | `{ key: string }` | `{ value: any }` | 读取本应用 `state.json` 轻键值存储 |
| `storage_set` | `{ key: string, value: any }` | `{ ok: true }` | 写入/删除（`null`）本应用轻键值存储 |
| `ask` | `{ prompt: string }` | `{ reply: string }` | 委托本机 `aginx-agent` 调用用户已配置的大模型（应用本身**永远拿不到**用户的 API Key） |
| `sys` | `{}` | `{ time, date, net, ... }` | 读取当前时间与联网状态 |

### 4.2 `hybrid` 原生后端 RPC：`app_exec`

仅 **`session == "app-<id>"`** 可调用自身的 `backend.bin`；跨应用调用或未声明 `hybrid` 均会被内核直接拒绝。

```js
const res = await window.__ditingHost.call("app_exec", {
  args: ["search", "关键词"],            // 可选，字符串数组（≤ 64 项，直走 execve 无 shell 注入）
  stdin: JSON.stringify({ limit: 20 }),  // 可选，字符串（≤ 2 MiB）
  timeout_secs: 15                       // 可选，钳制在 [1, backend.timeout_secs] 内
});

// 返回结构：
// {
//   ok: true,          // !timed_out && exit_code === 0
//   exit_code: 0,      // number | null
//   timed_out: false,  // 超时自动 SIGKILL 回收，绝不卡死桌面
//   stdout: "...",     // UTF-8，上限 4 MiB
//   stderr: "...",     // UTF-8，上限 4 MiB
//   truncated: false,  // 是否触发 4 MiB 截断
//   json: { ... }      // 若 stdout 是合法 JSON 对象/数组，宿主自动解析好直给前端，否则为 null
// }
```

### 4.3 后端进程沙箱与环境变量

宿主启动 `backend.bin` 时会先执行 **`env_clear()` 彻底清空父进程环境**，确保 `BAIZE_LLM_API_KEY`、`OPENAI_API_KEY`、`SILICONFLOW_API_KEY`、中继密钥等一切系统秘密**绝不泄漏给第三方应用**，然后仅注入以下白名单变量：

| 环境变量 | 值 | 用途 |
|---|---|---|
| `BAIZE_APP_ID` | `<id>` | 当前应用 ID |
| `BAIZE_APP_DIR` | `/home/ui/apps/<id>` | 应用安装目录（只读静态资源与 `bin/`） |
| `BAIZE_APP_DATA` | `/home/data/<id>` | 本应用专属可写数据目录（`0700`，工作目录 `cwd` 默认即此目录） |
| `HOME` | `/home/data/<id>` | 与 `BAIZE_APP_DATA` 一致，防止三方库乱写 `/home` 根 |
| `TMPDIR` | `/tmp` | 临时文件目录 |
| `PATH` | `/usr/bin:/bin` | 最小系统路径 |
| `SSL_CERT_FILE` | `/etc/ssl/certs/ca-certificates.crt` | 系统 CA 证书束 |
| `HTTP(S)_PROXY` / `NO_PROXY` | 仅当 `backend.network=true` 且系统已配代理时注入 | 与「设置 → 网络代理」一致，零密钥 |

---

## 5. 5 分钟写出你的第一个 Rust Hybrid 应用

### ① 编写极简 Rust 后端（`src/main.rs`）

```rust
use std::{env, fs, io::{self, Read}, path::PathBuf};

fn main() {
    let data_dir = PathBuf::from(env::var("BAIZE_APP_DATA").unwrap_or_else(|_| ".".into()));
    let db_path = data_dir.join("notes.txt");
    let args: Vec<String> = env::args().skip(1).collect();

    match args.first().map(String::as_str) {
        Some("add") => {
            let mut input = String::new();
            let _ = io::stdin().read_to_string(&mut input);
            let line = input.trim();
            if !line.is_empty() {
                let mut existing = fs::read_to_string(&db_path).unwrap_or_default();
                existing.push_str(line);
                existing.push('\n');
                fs::write(&db_path, existing).expect("write failed");
            }
            println!(r#"{{"saved":true}}"#);
        }
        _ => {
            let content = fs::read_to_string(&db_path).unwrap_or_default();
            let items: Vec<&str> = content.lines().filter(|l| !l.is_empty()).collect();
            println!(
                r#"{{"count":{},"items":{}}}"#,
                items.len(),
                serde_json::to_string(&items).unwrap_or_else(|_| "[]".into())
            );
        }
    }
}
```

### ② 交叉编译为静态 ARM64 musl 二进制

```sh
cargo zigbuild --release --target aarch64-unknown-linux-musl
mkdir -p my-notes/bin
cp target/aarch64-unknown-linux-musl/release/my-notes my-notes/bin/notes-cli
```

### ③ 放入 `app.json` 与 `index.html`，一键打包

```sh
# 校验清单 + 安全检查 + 打包生成 my-notes-1.0.0.baizeapp.tar.gz 与 .sha256
baize-app pack ./my-notes
```

---

## 6. 下载、安装与卸载方式（三种入口）

打包好的 `.baizeapp.tar.gz` 可以托管在任意 HTTPS 静态链接、GitHub Releases（公开或私有）或局域网 HTTP 服务器上：

1. **命令行 / SSH / 对白泽说话安装（支持本地文件或远程 URL）**：
   ```sh
   baize-app install https://example.com/my-notes-1.0.0.baizeapp.tar.gz \
     --sha256 <64位十六进制校验值>
   # 或本地传到手机后安装：
   baize-app install /tmp/my-notes-1.0.0.baizeapp.tar.gz
   # 查看 / 卸载：
   baize-app list
   baize-app remove my-notes                # 默认保留 /home/data/my-notes 数据
   baize-app remove my-notes --purge-data   # 连同数据彻底清除
   ```
   > 也可以直接用 `baize app install ...` 调用。

2. **手机「扫一扫」直接扫码安装**：
   把以下链接生成二维码，在白泽手机桌面扫码即可自动下载、校验 SHA-256、通过 `diting ui-check` 沙箱预检并直接出现在桌面：
   ```text
   baize://install?url=https://example.com/my-notes-1.0.0.baizeapp.tar.gz&sha256=<64位十六进制>
   ```

3. **桌面长按卸载**：
   长按第三方应用图标即可卸载应用本体（`/home/ui/apps/<id>`），系统核心应用受内核保护不可误删。

4. **DupHub 国内直连应用市场 & 手机「应用商店」**：
   - 白泽内置去中心化静态应用市场索引协议（`schema: "baize.store.v1"`），默认直连官方国内源 **`https://duphub.com/releases/apps/index.json`**，并支持用户在手机「应用商店 → 市场源」里自由添加任意社区或私有 `index.json` 源。
   - **桌面点选安装**：打开桌面「应用商店」图标即可浏览、一键安装、升级（自动对比 SemVer）与卸载，下载前强制校验 64 位 SHA-256 并经 `diting ui-check` 沙箱预检。
   - **命令行按名安装**：
     ```sh
     baize-app search             # 查看 DupHub 官方市场目录（或 $BAIZE_APP_REGISTRY）
     baize-app install waimai     # 按应用 ID 自动拉取并核验 SHA-256 安装
     ```
   - **发布上架**：使用 `DUPHUB_SSH=<host> ./system/scripts/publish-duphub-app.sh <app-dir> --tags "..."` 一键打包、上传 `.baizeapp.tar.gz` + `.sha256` 并原子刷新 `index.json`。

---

## 7. 原生 CLI / TUI 软件生态：Codex / Claude Code / Grok 怎么装的？

很多开发者看到白泽手机桌面上能直接点开运行 **OpenAI Codex、Claude Code、Grok**，好奇在没有 Android、没有 Termux、没有 Docker 的极简 Linux 上这是怎么做到的。背后其实只有 **3 层极简机制**：

### ① 为什么能直接跑（ABI 契约：`aarch64-unknown-linux-musl`）
白泽根文件系统是纯正的 **ARM64 Linux musl** 用户态，**任何编译为 `aarch64-unknown-linux-musl` 的原生二进制都可以零修改直接运行**：
- **OpenAI Codex**：官方发布的 `codex-aarch64-unknown-linux-musl` 本身就是纯静态 musl ELF，零外部 `.so` 依赖，放进手机即跑。
- **Claude Code**：官方 `@anthropic-ai/claude-code-linux-arm64-musl` 是 Bun 打包的单文件原生二进制（自带运行时、无需 Node.js），仅动态依赖 `/lib/ld-musl-aarch64.so.1`。
- **任意 Rust / Go / Zig / C / Alpine 工具**：
  - Rust：`cargo zigbuild --release --target aarch64-unknown-linux-musl`
  - Go：`CGO_ENABLED=0 GOOS=linux GOARCH=arm64 go build`
  - Zig：`zig cc -target aarch64-linux-musl -static`
  - 若第三方程序（如 Bun / Alpine 动态链接件）需要 `ld-musl-aarch64.so.1`，可在 `.baizeapp.tar.gz` 内自备 `lib/ld-musl-aarch64.so.1` 并用 3 行 `bin/<name>` wrapper 拉起，完全自包含、无需改写系统 `/lib`。
- **注意**：仅 `x86_64` 或依赖 `glibc`（`/lib/ld-linux-aarch64.so.1`）的二进制不能直接运行。

### ② 为什么点图标就像原生 App（`aginx-term` TUI 宿主）
只要在 `/home/ui/apps/<id>/app.json` 放一个 5 行清单（`"kind": "tui"`），桌面会自动出现图标。点击后，`aginx-term` 不走浏览器，而是直接：
1. 分配真实 Linux PTY（`openpty` + `setsid`），设置 `TERM=xterm-256color`、`COLORTERM=truecolor`、`PATH=/home/apps/bin:/var/bin:/usr/bin:/bin`；
2. **自动注入「设置 → 网络代理」里配好的 `HTTPS_PROXY` / `ALL_PROXY` / `NO_PROXY`**（让 Codex / Claude / Grok 开箱直连海外 API，免手敲 `export`）；
3. 全屏接管自研 VT100/Truecolor 渲染、离线中文拼音触控键盘 + `Ctrl/Esc/Tab/方向键` 工具栏，点顶部 `< 返回` 自动 `SIGHUP`/`SIGTERM` 回收进程回到桌面。

### ③ 三种安装入口（生态分发全打通）

| 方式 | 适用对象 | 怎么操作 |
|---|---|---|
| **1. 标准应用包分发（推荐生态使用）** | 社区打包分发 Codex / Claude / `lazygit` / `yazi` / `btop` 等 | 将 `app.json` + `bin/<exe>` 用 `baize-app pack` 打包成 `.baizeapp.tar.gz` 挂上 GitHub Releases，用户执行 `baize-app install <URL>` 或手机扫码 `baize://install?url=...` 即装即用 |
| **2. 一句话让白泽自己装** | 普通用户日常使用 | 直接对白泽说「帮我装一下 codex / lazygit」：白泽会自动下载 `aarch64-unknown-linux-musl` 二进制到 `/home/apps/bin/<bin>`、`chmod 755`，并写入 `/home/ui/apps/<id>/app.json`（带 `"managed_bin": "/home/apps/bin/<bin>"`，长按卸载时一并清理） |
| **3. 系统工具包（`aginx-pkg`）** | 基础开发底座（`git` / `jq` / `bash` / `sqlite3` 等） | 通过 `system/pkgs/*/pkg.toml` 装入 `/var/lib/aginx/pkgfiles/<pkg>` 并在 `/var/bin/` 建立软链面 |

### ④ 一条命令安装 / 2 分钟把任意 ARM64 musl CLI（以 Codex 为例）打成可下载安装包

**最快捷方式（直接在手机上把任意 ARM64 musl 二进制注册上桌面）**：
```sh
# 本地二进制或直接传 HTTPS URL 都支持：
baize-app register-tui codex "Codex" ./codex-aarch64-unknown-linux-musl
# 一键导出为标准 .baizeapp.tar.gz + .sha256，方便发到 GitHub Releases 给别人扫码装：
baize-app pack /home/ui/apps/codex
```

**手动目录打包方式（适合放进独立 Git 仓库与 CI 自动发布）**：
```sh
mkdir -p codex-app/bin
# 1. 放入官方 aarch64-unknown-linux-musl 静态二进制（或动态 musl 件 + 3 行 wrapper）
cp codex-aarch64-unknown-linux-musl codex-app/bin/codex
chmod 755 codex-app/bin/codex

# 2. 写入 8 行 app.json
cat > codex-app/app.json <<'EOF'
{
  "schema": "baize.app.v1",
  "id": "codex",
  "name": "Codex",
  "version": "1.0.0",
  "kind": "tui",
  "exec": ["bin/codex"],
  "cwd": "/home",
  "icon": "codex"
}
EOF

# 3. 打包并生成 SHA-256（发到 GitHub Releases 或任意 HTTPS 即可扫码/命令行安装）
baize-app pack ./codex-app
# 安装验证：
# baize-app install ./codex-1.0.0.baizeapp.tar.gz
```

