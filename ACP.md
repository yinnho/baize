# ACP — aginx wire 协议（立法版）

**本文档是 aginx / baize 三层 wire 协议的唯一权威规范**（2026-08-23 立法，2026-12-30 收编入 `baize` 单仓 `system/crates/{acp,gateway,agc,relay}`）。实现与文档由**金样本测试**互锁：网关（`aginx-gateway`）、原生 Agent（`aginx-agent`）与客户端（`agc` / `baize-acp`）各自的测试解析本文档 §6 内嵌样本，改协议不同批改文档+三端 = 测试红。

**变更铁律**：改任何一层协议 = 同一批改本文档 + 全部说话的端 + 跑金样本测试。
agc 是唯一现役客户端，弄坏 agc = 弄坏全网。

## 0. 三层总览

```
客户端(agc)                relay(aginx-relay)               网关(aginx)              agent 进程(aginx-carrier 桥)
    │  ──第0层 relay 帧──▶      │                             │                        │
    │  connect/connected        │  ◀── register/registered ── │                        │
    │                           │      (网关常驻注册)          │                        │
    │  ══第1层 外部协议(经relay管道)═════════════════════════▶ │ ──第2层 内部 ACP(stdio)─▶ │
    │  initialize / prompt      │      (定向:clientId/广播)    │  initialize/session/*  │
    │  ◀─ chunk… + 最终result ──│                              │  ◀─ session/update… ── │
```

| 层 | 说话双方 | 传输 | 内容 |
|---|---|---|---|
| 第 0 层 | 客户端/网关 ↔ relay | TLS TCP `:8443`（SNI=裸 relay 域名），ndjson | 连接管理：register/connect/ping-pong/data 路由帧 |
| 第 1 层 | 客户端 ↔ 网关 | 同上连接内的 JSON-RPC（Direct 模式则裸 TCP `:86`） | initialize/bindDevice/listAgents/prompt/chunk |
| 第 2 层 | 网关 ↔ agent 进程 | 子进程 stdio，ndjson | ACP JSON-RPC：initialize/session/new/session/prompt + 借用扩展 |

**地址契约**：`agent://<gateway-id>.relay.<domain>/<agent>`。`<gateway-id>.relay.<domain>`
是逻辑地址，**从不做 DNS 解析**——两端都拨裸 relay 域名，靠第 0 层消息里的 id 路由。
Direct 模式地���为 `agent://<host>:<port>/<agent>`。

---

## 1. 第 0 层：relay 帧

所有消息单行 JSON，`"type"` 标签区分。心跳 `{"type":"ping"}` / `{"type":"pong"}`
可随时插入任意方向，**协议循环必须跳过**。

### 1.1 网关侧（register）

网关常驻，断线重连，每连接生命周期内注册一次：

| 方向 | 消息 | 说明 |
|---|---|---|
| 网关→relay | `register {id, key, token}` | id=网关 id；key=per-device secret（认领制注册表对表）；token=legacy 共享密钥（`--legacy-secret` 迁移窗兜底） |
| relay→网关 | `registered {id, url}` | url=逻辑地址 `agent://<id>.relay.<domain>` |
| relay→网关 | `error {message}` | 注册失败（key 错/未入册 id/无认证材料） |

设备入册（认领制）：`aginx-relay admin pair-device --id <id>` 铸一次性
device key，写入网关 `[relay] device_secret`；未入册的 id 一律拒——
relay 不再接受「报个名字就注册」。

### 1.2 客户端侧（connect）

客户端短连接，一次 prompt 一连接：

| 方向 | 消息 | 说明 |
|---|---|---|
| 客户端→relay | `connect {target, token}` | target=目标网关 id；token=per-client token（`registerClient` 领，见 §1.2b）或 legacy 共享密钥（迁移窗） |
| relay→客户端 | `connected {client_id}` | 分配 client_id（形如 `c_<hex>`） |
| relay→客户端 | `error {message}` | 连接失败 |

### 1.2b 客户端注册仪式（registerClient）

客户端必须先注册领 per-client token（对称密钥时代的一次性带外引导，
对应设备入册的另一半）：

1. 管理员在 relay：`aginx-relay admin pair-client --name <名> --principal <principal>`
   铸 6 位配对码（5min TTL、一次性、5 错锁 15min）。principal 在注册时
   声明——**服务器断言到底，客户端不可自称**。
2. 客户端：`agc register --code <码>` → 发 `registerClient {code}` 帧。
3. relay：码对 → 发 `registeredClient {token, name, principal}`，token 入
   clients.json（只存 sha256 hash）。
4. 之后 connect 携带该 token；relay 断言的 principal 随 data 帧透传给
   网关（§1.3），进台账与名册 ACL。

legacy 共享密钥（`--legacy-secret`）是迁移窗兜底：clients.json/devices.json
任一注册表存在即全权在表，legacy 不再放行；迁移毕撤 flag。

### 1.3 数据路由（不对称，务必记住）

| 方向 | 封装 | 规则 |
|---|---|---|
| 客户端→网关 | 客户端写**裸 JSON-RPC 行**，relay 包成 `data {client_id, principal, data}` 转发（principal=clients 注册表断言的身份；legacy 腿省略→网关回落 `relay`） | 网关收到的一律是 `data` 帧 |
| 网关→客户端（定向） | 网关写 `{clientId, ...响应}`，relay **剥掉 clientId** 后原样转发 | 带响应 id 的最终响应走这条 |
| 网关→客户端（广播） | 网关写**裸 JSON-RPC 行**（无 clientId），relay 广播给该网关全部客户端 | chunk 通知走这条；单客户端网关等价于定向 |

### 1.4 断连通知

relay→网关：`disconnected {client_id}`。客户端 TCP 断开时 relay 必须下发（经
register 通道，紧跟连接清理之后）。网关收到后做两件事：清掉该客户端的鉴权态；
**取消该客户端全部在飞轮**（notify 通道退出 → adapter kill-on-tx-drop 杀子进程）
——借用方跑路不能在网关侧留幽灵轮烧电。反向（网关掉线）relay 不发通知，直接
关闭该网关名下全部客户端连接（client sender 由 relay 状态表独占持有，摘表即断）
——在飞轮的借用方立即收到「连接已关闭」错误，不悬死到自身 idle 超时。

---

## 2. 第 1 层：外部协议（客户端 ↔ 网关）

JSON-RPC 2.0 over ndjson（经第 0 层管道或 Direct TCP）。单行上限 **4MB**
（借用轮 ticket/materials/files 走单行 JSON；relay 线同限。大件正路=
镜像/文件腿，不塞协议行——超 1KB 的正文投递已按四课禁投）。

### 2.1 initialize

连接后第一个请求。**请求里的 protocolVersion 网关不校验**（客户端可发任意
字符串），响应恒为整数 `1`。鉴权 token 可放 `params._meta.authToken` 或
`params.token`（后者兼容旧客户端）。

### 2.2 鉴权三层（网关侧闸门）

| 级别 | 来源 | 权限 |
|---|---|---|
| public | `access = public` 模式，无 token | **PseudoBound**：只放对话底集（initialize/checkAccess/listAgents/sessions/list/ping/prompt）；admin/铸币/绑定链全拒。principal=`anon` |
| Bound | `bindDevice` 配对得到的设备 token | 全放行（主人本人设备）。principal=`owner`（relay 面=`relay`） |
| Authorized | `aginx auth` 签发的 client token / JWT / `[[local_clients]]` 机内服务表 / relay 断言 | 按 claims 白名单（方法/agent/system）。principal=声明值（优先）或 `client:<id>` |

principal 体系与 ssh 级免密尺（服务端只存不可逆材料的达标矩阵）见
`docs/design/access-model.md`——网关侧 token 明文存储为已知差距挂账。

未鉴权（private/protected 且无 token）只放行 `initialize`、`bindDevice`、
`requestAccess` 和 `checkAccess`（同意流访客门，§2.9）。

### 2.3 bindDevice

参数 camelCase：`pairCode` / `deviceName` → `{deviceId, deviceName, token}`。
配对码由网关侧 `aginx pair` 生成，一次性。

### 2.4 listAgents / ping

`listAgents`（别名 `agents/list`）→ `{agents: [{id, name, description?}]}`
（Authorized 按 agent 白名单过滤）。`ping` → `{pong: true}`。

### 2.4.1 sessions/list（会话列表）

`{agent}` → `{sessions: [{sessionId, title, lastTs, turns}]}`（按 lastTs 倒序）。
**事实源 = 网关台账**：prompt 成功轮以翻译器收割的 agent 真会话 id（§2.5）记
`{注册名, sessionId, title=首句截断, lastTs, turns=经手轮数}`，只记网关经手的
轮，不读 agent 私有存储（claude 会话库等一律不碰——会话属 agent 侧，网关只记
自己经手的账）。`sessionId` 即下轮 prompt 的续接 id。raw 方言（无翻译器收割）
自然为空表——不报错。未知 `agent` → `-32602`。读方法，鉴权归 safe 档（同
listAgents）。

### 2.5 prompt

**核心方法**。参数（`agent` 与 `message` 必填）：

| 字段 | 类型 | 说明 |
|---|---|---|
| `agent` | string | 目标 agent id（= agent:// URL 的路径段） |
| `message` | string | 用户消息（扁平字符串，**不是** ContentBlock 数组） |
| `cwd` | string? | 工作目录（须在网关主目录下，否则忽略） |
| `sessionId` | string? | 会话续接 id（透传给 adapter 的 `${SESSION_ID}` 模板） |
| `conversation` | string? | **聊天面对话键**（HARNESS 刀A）：在场且该 agent `policy.toml` `[conversation].enabled=true` 时，网关逐轮无状态装配（人格+摘要+滚动窗+当前消息），**不**回喂 `--resume`；`sessionId` 仍可记账但不进 argv。缺省/未启用=老 resume 行为 |
| `sessionTicket` | object? | **借用轮触发器**——在场即走无状态借道（见 §4） |
| `materials` | array? | `[{name, contentBase64}]`，随轮进随轮毁 |
| `activeFlow` | string? | 显式 flow 名（按名加载，零 LLM classify） |
| `borrower` | string? | 借用者身份自报（仅无鉴权时被网关采信，防冒名） |

**响应时序（两条铁则）**：

1. **带 id 的立即 ack 永不出网**：内部产生的 `{streaming: true, sessionId}`
   ack 仅作为"流式开始"信号，网关的 relay/Direct 出口见到 `result` 含
   `streaming` 键即吞掉不发。客户端不该期待任何带 id 的中间响应。
2. **最终响应无 id**，经通知通道下发：`{jsonrpc, result: {stopReason, …}}`。

普通轮最终结果：`{stopReason: "endTurn", sessionId?, costUsd?, durationMs?, numTurns?, files?}`
（`files` 仅在接入包声明 `output_dir`（§2.10）且本轮有产物时在，形状同 §4.2）。

**`sessionId` 语义（2026-08-24 起）：网关收割的 agent 真会话 id**——CLI
路径经 output 翻译器（§2.8）从 agent 输出收割；无翻译器方言时回显客户端
传入值。客户端把它原样回喂下轮 `prompt.sessionId` 即续接。`costUsd` /
`durationMs` / `numTurns` 是翻译器可选附带的成本/时长/轮数（数值，缺省
省略）。

**`conversation` 语义（2026-10-29 起，HARNESS）：** 聊天面对话键由桥侧给出
（单聊=sender、群聊=群标识）。网关在 `~/.aginx/conversations/<key>/` 维护
append-only `log.jsonl` + `state.json`；装配策略见该 agent 家目录
`policy.toml`。聊天装配面下 `--resume` 零命中；旧 `sessionId` 续接路保留。
借道轮最终结果：`{stopReason, streaming: true, sessionId, sessionTicket, files}`
（见 §6 金样本）。

`stopReason` 外部词汇表：`endTurn`（正常）/ `cancelled`（被取消）。其余异常
一律走 JSON-RPC `error` 响应（-32603：进程起不来/超时/退出码非 0）。

### 2.6 chunk 通知（流式文本）

`{"jsonrpc":"2.0","method":"chunk","params":{"text":…,"sessionId?":…}}`，
无 id。**这是外部协议唯一的流式通知**（网关把 agent 侧 session/update 翻译
成它）。逐块到达，客户端拼接即最终文本。

chunk 的 text 是**翻译后的纯文本**：接入包声明 `output`（§2.8）的 CLI
agent，网关按声明把 CLI stdout 行翻译成纯文本（如 claude-stream-json 只发
assistant 文本块）；未声明/`raw` 保持原行直通。

### 2.8 接入包输出声明（output）

`aginx.toml` 顶层 `output` 字段声明该 CLI 的 stdout 方言，网关据此挂翻译
器——**方言知识属于接入包，不属于网关核心**（网关代码零 CLI 字样）：

| 值 | 方言 | 行为 |
|---|---|---|
| `raw`（缺省） | 裸文本行 | 行直通 chunk；result.sessionId 回显客户端传入 |
| `claude-stream-json` | claude `--output-format stream-json --verbose` | assistant 行 text 块 → chunk 纯文本；`type=result` 行收割真 session_id + costUsd/durationMs/numTurns（记入台账 §2.4.1）；`is_error:true` → error 帧 |
| `codex-exec-json` | codex `exec --json`（JSONL 事件） | `item.completed` 的 agent_message → chunk 纯文本；`thread.started` 行收割 thread_id 作真 session_id（记入台账 §2.4.1；续话=接入包 `[session] resume_args` 声明如 `["resume", "${SESSION_ID}"]`，网关在客户端带 sessionId 时追加）；`turn.failed` → error 帧 |

方言是**形状契约不是身份契约**：任何 CLI 只要按此形状发声即可声明（aginx-carrier
ask 模式自 2026-08-24 起发 claude-stream-json 形状的事件行，见 §3.1）。

### 2.10 接入包产物声明（output_dir）

`aginx.toml` 顶层 `output_dir` 字段声明该 CLI 的产物目录——轮成功后网关
从该目录收集**本轮**新写/改的文件（mtime ≥ 本轮 spawn 时刻；改写旧文件也
算），base64 附在普通轮最终结果 `files`（形状同 §4.2 借用轮，预算同：单
文件 16MiB / 总 64MiB，超限跳过计数告警不失败；symlink 不追链）。无产物
不附键；未声明 `output_dir` 的接入包行为不变。**产物语义属于接入包声明，
不属于网关核心**——网关只知道目录与新鲜度线，不知道 CLI 是谁。

### 2.7 借用者身份透传优先级（网关→桥）

`Authorized → client.id`（不可冒充）＞ `public 伪 Bound → 客户端显式
borrower`（friends 名单门交给���侧 `[borrow]` 配置裁决）＞ `真 Bound →
不透传`（桥按 local 处理，不受名单门限制）。

### 2.9 同意流（requestAccess / checkAccess + 管理五法）

访客拿 scoped token 的正路（取代独占配对码撑 N 客户；`bindDevice` 仍留
给主人本人设备）：

| 方法 | 鉴权 | 请求要点 | 响应 |
|---|---|---|---|
| `requestAccess` | 未鉴权放行 | `{clientName, agent?}`（agent = 客服码后缀分身名） | `auto_approve` 开：`{status:"approved", clientId, token, allowedAgents}`；否则 `{status:"pending", requestId}` |
| `checkAccess` | 未鉴权放行 | `{requestId}` | 已批：`{status:"approved", token}`（**一次性取票销单**）；未处理：`{status:"pending"}`；单不在（被拒/已取/过期）：`{status:"notFound"}` |
| `listRequests` | 仅 Bound | `{}` | `{requests:[{requestId, clientName, agent?, createdAt, approved}]}`（token 永不出网关；`approved=true` 已批、待访客 checkAccess 一次性取票） |
| `approveRequest` | 仅 Bound | `{requestId, allowedAgents?, expireDays?}` | `{client:{id, name, allowedAgents, expiresAt}}`；scope 默认 = 申请时的 agent 后缀，缺省全 agent；expireDays 缺省永久 |
| `rejectRequest` | 仅 Bound | `{requestId}` | `{removed: bool}` |
| `listClients` | 仅 Bound | `{}` | `{clients:[{id, name, createdAt, expiresAt?, allowedAgents, allowSystem}]}`（不含 token） |
| `revokeClient` | 仅 Bound | `{clientId}` | `{removed: bool}`（auth.json 删行，token 即死） |

铁则：
- **admin 五法（list/approve/reject/revoke）Bound-only**：Authorized 客户
  调用一律 `-32600`——访客永远不能给自己发 token。
- 发放的 token = auth.json 里一条 `AuthorizedClient`（`ac-` 前缀 opaque
  token，非 JWT；`allow_system:false`、`allowed_methods` 空=非 system 方法
  全放行）。**auth.json/binding.json 只存 sha256 hash**（ssh 免密尺）——
  明文只在发放/取票响应线上出现一次；同意流的票在**领取时刻铸造**
  （approve 只挂号 client id，pending_requests.json 不落明文；存量明文
  文件加载时自动折算迁移）。
  prompt 仍受 `allowedAgents` 白名单 + listAgents 过滤（§2.2/§2.4）。
- `auto_approve`（网关 `[server]` 配置）= 客服码即扫即用：token 自动发放、
  scope 锁客服码后缀、30 天过期（可被 revokeClient 吊销）——比 public 强：
  每 client 可吊销、可审计。
- 取票后**同连接再发 `initialize` 携带 token 即升权**（连接 auth 状态随
  initialize 更新，§2.1），无需重连。
- pending 队列上限 50、单 24h 过期；`requestId` 即取票凭证（只到访客手上）。

---

## 3. 第 2 层：内部 ACP（网关 ↔ agent 进程）

网关按 agent 的 `aginx.toml` 拉起子进程，stdin/stdout ndjson。**每 prompt
一次性进程**（借用轮贴合此模型：无状态会话真源在票据里，无需常驻）。

### 3.1 双模嗅探（aginx-carrier 桥特有）

桥读 stdin 首行判模式：以 `{` 开头、可解析 JSON 且带 `"jsonrpc"` 键 → ACP
模式；否则整段 stdin 为消息走 **ask 裸文本模式**（网关 PromptAdapter 契约）。
两种模式共用同一条 `aginx.toml` command。

ask 模式自 v1 起说 claude-stream-json 方言（接入包声明 `output`，§2.8）：
每个文本增量一行 `assistant` 事件、轮末一行 `result` 事件（`session_id` /
`num_turns` / `duration_ms` / `is_error`；错误轮也发——会话链不断）；`--session
<id>` 续接（缺省铸造新 uuid），kernel 会话 label = `aginx:<id>` 跨进程连续。

### 3.2 ACP 方法集（桥实现）

| 方法 | 请求要点 | 响应 |
|---|---|---|
| `initialize` | `protocolVersion` 整数 1 | `{protocolVersion:1, agentInfo{name,title,version}, agentCapabilities{loadSession:false, promptCapabilities{image:false,audio:false,embeddedContext:true}}, authMethods:[]}` |
| `session/new` | params 可为空（桥忽略 cwd/mcpServers） | `{sessionId}`（进程内 boot kernel + 注册，失败 -32000） |
| `session/prompt` | `{sessionId, prompt:[ContentBlock], sessionTicket?, materials?, activeFlow?, borrower?}` | 见下 |
| `session/set_mode` | 任意 | `null` |
| `session/cancel` | 通知（无 id）`{sessionId}` | 打取消标志，在飞轮尽快回 `stopReason:"cancelled"` |

`prompt` ContentBlock 桥支持 `text` / `resource` / `resource_link` 三种
（image/audio 因能力声明 false 而拒绝，-32602）。

**不带 `sessionTicket`** → 持久 session 轮（`acp:<sessionId>` 标签落主人
DB，向后兼容路径）。
**带 `sessionTicket`** → 无状态借用轮（§4）：轮末响应
`{stopReason:"end_turn", sessionTicket, files}`。

### 3.3 流式通知

`session/update`，`params.update.sessionUpdate` 桥只发 `agent_message_chunk`
（`content.text` 为增量）。标准 ACP 的 tool_call/plan 等未实现——网关的
直通翻译也只消费这一种。

### 3.4 stopReason 词汇（内部 = 标准 ACP）

`end_turn` / `cancelled`。**网关是词汇翻译边界**：内部 `end_turn` 出网变
`endTurn`（§2.5）。

---

## 4. 票据、素材、产物（借用五件套）

### 4.1 SessionTicket（wire 形状 camelCase）

```json
{
  "version": 1,
  "label": "borrow:travel-planner",
  "messages": [{"role": "user", "content": "我叫小明"}],
  "turnSummaries": [],
  "contextWindowTokens": 32000
}
```

- 票据是**会话的唯一真源**，用户侧持久（agc `--save-ticket` 文件 /
  TicketStore）；主人服务器零持久化。
- 消息层滚动截断：超 256KB 预算丢最老的**完整 user+assistant 对**，更早轮次
  语义由 `turnSummaries` 摘要层全量承载（原文窗口 + 摘要全量，同 compaction
  L1 分层）。
- `messages` 元素 = `{role: "system"|"user"|"assistant", content: 文本或块数组}`。

### 4.2 materials（进）/ files（回）——形状对称

```json
{"name": "成绩单.md", "contentBase64": "…"}
```

- 素材落 agent workspace `borrow/<uuid>/materials/<name>`，轮末整目录销毁；
  恶意名（`../`、绝对路径、反斜杠）拒绝。预算单文件 8MiB / 总 32MiB。
- 产物从 `borrow/<uuid>/output/` 收集回流，预算单文件 16MiB / 总 64MiB
  （超限跳过计数告警，不失败）。
- 普通轮（raw CLI 接入包）同形回流：接入包声明 `output_dir`（§2.10），
  网关按新鲜度线（mtime ≥ 本轮 spawn）收集，终帧 `files` 与借用轮同形
  同预算。

### 4.3 桥侧准入与配额（carrier `[borrow]` 配置）

`enabled` 总开关 → `allow_borrowers` 名单（空=不限）→ `max_turns_per_hour`
滑窗（0=不限，**且 0 时连台账写入也跳过**——「不限量但留审计」无配置组合）。
计数单位 = 借用轮（带 ticket 的 `session/prompt` 一次），按 borrower×agent
维度；`borrower` 缺省记 `"local"`（免名单门、照常计数）。三闸拒绝与
materials 体量超限统一报内层 -32002。台账 JSONL 只记
`{ts, borrower, agent}` 元数据。

完整配额语义（三闸分层/身份解析/体量预算不对称/信任模型/运营语义）立法在
`../ARCHITECTURE.md` §5.5——本节只留 wire 契约。

---

## 5. 错误码

**外部（网关出）**：

| 码 | 场景 |
|---|---|
| -32700 | 行解析失败 |
| -32600 | 需要鉴权 / 无效请求 / 配对码错 |
| -32601 | 方法不存在 / agent 不存在 |
| -32602 | params 无效 |
| -32603 | agent 进程 spawn 失败 / 超时 / 退出码非 0 |

**内部（桥出）**：

| 码 | 场景 |
|---|---|
| -32700 | 行解析失败 |
| -32601 | 方法不存在 |
| -32602 | prompt 块类型不支持 / sessionTicket 无效 / materials 无效 |
| -32000 | kernel boot 失败 |
| -32001 | unknown sessionId |
| -32002 | agent 轮失败 / 借用轮失败（含准入、配额、materials 体量拒绝——见 §4.3） |

---

## 6. 金样本（golden samples）

以下样本是**协议的最小可执行规范**。每条以 `<!-- golden: 名字 -->` 标记，
其后紧跟一个 ```json 块。三端测试按名字提取并用自己的类型解析——文档与
实现打架即测试红。样本值（id/名字/密钥占位符）是任意的，**形状与字段名**
是契约。

<!-- golden: relay_register -->
```json
{"type": "register", "id": "qi7o6bj5", "key": "<device-secret>", "token": "<legacy-relay-secret>"}
```

<!-- golden: relay_registered -->
```json
{"type": "registered", "id": "qi7o6bj5", "url": "agent://qi7o6bj5.relay.aginx.net"}
```

<!-- golden: relay_connect -->
```json
{"type": "connect", "target": "qi7o6bj5", "token": "<relay-secret>"}
```

<!-- golden: relay_connected -->
```json
{"type": "connected", "client_id": "c_a1b2c3d4"}
```

<!-- golden: relay_data_to_gateway -->
```json
{"type": "data", "client_id": "c_a1b2c3d4", "principal": "owner", "data": {"jsonrpc": "2.0", "id": 2, "method": "prompt", "params": {"agent": "travel-planner", "message": "只回：ok"}}}
```

<!-- golden: relay_register_client -->
```json
{"type": "registerClient", "code": "123456"}
```

<!-- golden: relay_registered_client -->
```json
{"type": "registeredClient", "token": "<per-client-token>", "name": "mac", "principal": "owner"}
```

<!-- golden: relay_directed_response -->
```json
{"clientId": "c_a1b2c3d4", "jsonrpc": "2.0", "id": 1, "result": {"protocolVersion": 1, "authenticated": true, "serverInfo": {"name": "aginx", "version": "0.3.1"}}}
```

<!-- golden: relay_broadcast_notification -->
```json
{"jsonrpc": "2.0", "method": "chunk", "params": {"text": "好的", "sessionId": "sess_1a2b3c"}}
```

<!-- golden: external_initialize_request -->
```json
{"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "0.1.0", "clientInfo": {"name": "agc", "version": "0.2.0"}, "_meta": {"authToken": "<device-or-client-token>"}}}
```

<!-- golden: external_initialize_result -->
```json
{"protocolVersion": 1, "authenticated": true, "serverInfo": {"name": "aginx", "version": "0.3.1"}}
```

<!-- golden: external_bind_device_request -->
```json
{"jsonrpc": "2.0", "id": 1, "method": "bindDevice", "params": {"pairCode": "123456", "deviceName": "My Phone"}}
```

<!-- golden: external_bind_device_result -->
```json
{"deviceId": "dev_9f8e", "deviceName": "My Phone", "token": "<device-token>"}
```

<!-- golden: external_prompt_plain_request -->
```json
{"jsonrpc": "2.0", "id": 2, "method": "prompt", "params": {"agent": "travel-planner", "message": "只回：ok"}}
```

<!-- golden: external_prompt_conversation_request -->
```json
{"jsonrpc": "2.0", "id": 2, "method": "prompt", "params": {"agent": "claude", "message": "只回：ok", "conversation": "wx_sender_10086"}}
```

<!-- golden: external_prompt_borrowed_request -->
```json
{"jsonrpc": "2.0", "id": 3, "method": "prompt", "params": {"agent": "travel-planner", "message": "读素材里的暗号并写进产物", "sessionTicket": {"version": 1, "label": "borrow:travel-planner", "messages": [{"role": "user", "content": "我叫小明"}, {"role": "assistant", "content": "你好小明"}], "turnSummaries": [], "contextWindowTokens": 32000}, "materials": [{"name": "secret.txt", "contentBase64": "OTUyNwo="}], "activeFlow": "consultation", "borrower": "friend-a"}}
```

<!-- golden: external_chunk_notification -->
```json
{"jsonrpc": "2.0", "method": "chunk", "params": {"text": "好的，我来规划", "sessionId": "sess_1a2b3c"}}
```

<!-- golden: external_final_result_plain -->
```json
{"jsonrpc": "2.0", "result": {"stopReason": "endTurn", "sessionId": "sess_1a2b3c"}}
```

<!-- golden: external_final_result_translated -->
```json
{"jsonrpc": "2.0", "result": {"stopReason": "endTurn", "sessionId": "b8f713a4-ea3b-4d6c-920b-87dc2a0403f0", "costUsd": 0.015, "durationMs": 8400, "numTurns": 1}}
```

<!-- golden: external_sessions_list_request -->
```json
{"jsonrpc": "2.0", "id": 7, "method": "sessions/list", "params": {"agent": "claude"}}
```

<!-- golden: external_sessions_list_result -->
```json
{"sessions": [{"sessionId": "b8f713a4-ea3b-4d6c-920b-87dc2a0403f0", "title": "看一下以前的会话", "lastTs": "2026-08-24T00:03:23Z", "turns": 2}]}
```

<!-- golden: external_final_result_borrowed -->
```json
{"jsonrpc": "2.0", "result": {"stopReason": "endTurn", "streaming": true, "sessionId": "sess_1a2b3c", "sessionTicket": {"version": 1, "label": "borrow:travel-planner", "messages": [{"role": "user", "content": "我叫小明"}, {"role": "assistant", "content": "你好小明"}, {"role": "user", "content": "读素材里的暗号并写进产物"}, {"role": "assistant", "content": "暗号 9527 已写进 advice.md"}], "turnSummaries": [], "contextWindowTokens": 32000}, "files": [{"name": "advice.md", "contentBase64": "IyDpobbkvowKClvpq5jotLkK"}]}}
```

<!-- golden: consent_request_access_request -->
```json
{"jsonrpc": "2.0", "id": 8, "method": "requestAccess", "params": {"clientName": "小明", "agent": "travel-planner"}}
```

<!-- golden: consent_request_access_pending_result -->
```json
{"status": "pending", "requestId": "req-1a2b3c4d"}
```

<!-- golden: consent_request_access_auto_result -->
```json
{"status": "approved", "clientId": "client-1a2b3c4d", "token": "ac-e3b0c44298fc1c149afbf4c8996fb924", "allowedAgents": ["travel-planner"]}
```

<!-- golden: consent_check_access_request -->
```json
{"jsonrpc": "2.0", "id": 9, "method": "checkAccess", "params": {"requestId": "req-1a2b3c4d"}}
```

<!-- golden: consent_check_access_approved_result -->
```json
{"status": "approved", "token": "ac-e3b0c44298fc1c149afbf4c8996fb924"}
```

<!-- golden: consent_approve_request_request -->
```json
{"jsonrpc": "2.0", "id": 10, "method": "approveRequest", "params": {"requestId": "req-1a2b3c4d"}}
```

<!-- golden: consent_approve_request_result -->
```json
{"client": {"id": "client-1a2b3c4d", "name": "小明", "allowedAgents": ["travel-planner"], "expiresAt": null}}
```

<!-- golden: consent_list_requests_result -->
```json
{"requests": [{"requestId": "req-1a2b3c4d", "clientName": "小明", "agent": "travel-planner", "createdAt": 1755955200, "approved": false}]}
```

<!-- golden: consent_list_clients_result -->
```json
{"clients": [{"id": "client-1a2b3c4d", "name": "小明", "createdAt": 1755955200, "expiresAt": null, "allowedAgents": ["travel-planner"], "allowSystem": false}]}
```

<!-- golden: internal_initialize_request -->
```json
{"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": 1}}
```

<!-- golden: internal_initialize_result -->
```json
{"protocolVersion": 1, "agentInfo": {"name": "travel-planner", "title": "aginx-carrier · travel-planner", "version": "0.1.0"}, "agentCapabilities": {"loadSession": false, "promptCapabilities": {"image": false, "audio": false, "embeddedContext": true}}, "authMethods": []}
```

<!-- golden: internal_session_new_request -->
```json
{"jsonrpc": "2.0", "id": 2, "method": "session/new", "params": {}}
```

<!-- golden: internal_session_new_result -->
```json
{"jsonrpc": "2.0", "id": 2, "result": {"sessionId": "0f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f0"}}
```

<!-- golden: internal_session_prompt_borrowed_request -->
```json
{"jsonrpc": "2.0", "id": 3, "method": "session/prompt", "params": {"sessionId": "0f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f0", "prompt": [{"type": "text", "text": "读素材里的暗号并写进产物"}], "sessionTicket": {"version": 1, "label": "borrow:travel-planner", "messages": [{"role": "user", "content": "我叫小明"}, {"role": "assistant", "content": "你好小明"}], "turnSummaries": [], "contextWindowTokens": 32000}, "materials": [{"name": "secret.txt", "contentBase64": "OTUyNwo="}], "activeFlow": "consultation", "borrower": "friend-a"}}
```

<!-- golden: internal_session_update_notification -->
```json
{"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": "0f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f0", "update": {"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "好的，我来规划"}}}}
```

<!-- golden: internal_final_result_borrowed -->
```json
{"jsonrpc": "2.0", "id": 3, "result": {"stopReason": "end_turn", "sessionTicket": {"version": 1, "label": "borrow:travel-planner", "messages": [{"role": "user", "content": "我叫小明"}, {"role": "assistant", "content": "你好小明"}, {"role": "user", "content": "读素材里的暗号并写进产物"}, {"role": "assistant", "content": "暗号 9527 已写进 advice.md"}], "turnSummaries": [], "contextWindowTokens": 32000}, "files": [{"name": "advice.md", "contentBase64": "IyDpobbkvowKClvpq5jotLkK"}]}}
```

<!-- golden: ticket_v1 -->
```json
{"version": 1, "label": "borrow:travel-planner", "messages": [{"role": "user", "content": "我叫小明"}, {"role": "assistant", "content": "你好小明"}], "turnSummaries": [], "contextWindowTokens": 32000}
```

<!-- golden: material_entry -->
```json
{"name": "secret.txt", "contentBase64": "OTUyNwo="}
```

<!-- golden: output_file_entry -->
```json
{"name": "advice.md", "contentBase64": "IyDpobbkvowKClvpq5jotLkK"}
```

---

## 7. 已知过时项与勘误史

- 旧版 ACP.md 的 `session/prompt`（ContentBlock[]）/ `session/load` /
  `session/list` / 权限请求 / 终端方法：**外部协议从未用过**。外部层是扁平
  `prompt`+`message`（§2.5）；ContentBlock 只存在于第 2 层网关→桥方向。
  （2026-08-24 注：新立法的外部方法 `sessions/list`（§2.4.1）与旧内部
  `session/list` 是不同方法——按接入包 output 声明探测 agent 侧会话库。）
- `_aginx/*` 下划线方法名：实现是裸名（`bindDevice`/`listAgents`），无
  下划线前缀。`_aginx/discoverRemote`/`listConversations`/`getMessages`/
  `deleteConversation`/`listDirectory`/`readFile` **不存在**（permission 表
  里的引用是死代码）。
- `aginx acp --stdio` 子命令 v0.3.1 已删；`protocol = "acp"` 的
  AcpStdioAdapter 已随多 adapter 架构退役，现役唯一 adapter 是
  PromptAdapter（每 prompt 一进程）。
- JWT 签发服务 aginx-api 已死；现役 token 签发是网关本地 `aginx auth` 命令。
- initialize `protocolVersion` 字符串 vs 整数之争的裁决：**两层各自为政**——
  外部层请求不校验（客户端随意），响应恒整数 1；内部层双向整数 1。

## 8. 版本纪律（aginx 与 agc 各自发版的契约）

外部层 `protocolVersion` 现状是**装饰位**（请求不校验、响应恒整数 1，
§2.1/§7）——兼容性不靠协商，靠**形状纪律**。两层（外部/内部）各自为政，
纪律分别适用：

- **纯加法=自由，不 bump 不发版协调**：新方法、新 Option 字段
  （`serde(default, skip_serializing_if)` 两段制）、新帧类型、新通知
  method——旧端自然忽略未知 method/字段，两仓（aginx/agc）各自
  semver 狂奔。
- **破坏性改动（删字段/改必填/改语义）不得直接改**：必须并排新键+旧键
  保留一个发布窗（先双写→对端迁移→再删；删时 §7 勘误史记一笔）。
- **执法器=金样本互锁**：§6 金样本改了而另一仓没跟上=那边测试当场红
  （agc 读本文的 golden 测试即为此设计）。
- 若未来要启用真协商（server 按版本拒绝），须先修 §2.1 与本节——
  现状立法优先于想象中的机制。

## 9. 变更流程

1. 改本文件 §1–§5 + §6 金样本；
2. 同批改全部说话端（说话该层的仓）；
3. 三仓 `cargo test` 金样本全绿；
4. agc 冒烟一条真实借道轮（素材进→产物回→票据回喂）才算改完。

---

## 10. 商号协议扩展（ACP v1.1 · 2026-12-30 单仓收编增补）

本节遵循 §8 版本纪律，**纯加法扩展**，对既有 §1–§6 零破坏；现役 `agc` / `aginx-gateway` 与金样本 100% 向后兼容。

### 10.1 唯一 `agent://` 寻址与强制 SSL/TLS（2026-12-31 终裁统一）

- **唯一协议头**：全生态统一使用 **`agent://`**（不存在也不接受 `agents://`）。
- **强制 SSL/TLS**：所有对外/跨机 `agent://` 连接**一律强制 TLS（默认端口 `8443`，标准 WebPKI CA 校验 + SNI）**：
  - 直连商号/节点：`agent://<host>[:8443]/<agent>`（SNI = `<host>`；网关绑定非回环地址时必须配置 `tls_cert` + `tls_key`，否则拒绝启动）；
  - 经中继穿透：`agent://<id>.relay.<domain>[:8443]/<agent>`（SNI = `relay.<domain>`，强制 TLS）。
- 非回环地址禁止明文降级；仅同机回环（`127.0.0.1` / `::1` / `localhost`）允许用于机内 IPC 或开发自测（CLI 须显式 `--insecure-loopback`），本地自签 CA 联调可通过 `--ca-cert` / `BAIZE_ACP_CA_CERT` 追加受信任根证书（绝不跳过证书校验）。
- 二维码一律统一走扫码接入，仅附轻量查询参数 `?kind=merchant&name=<percent-encoded>` 作首帧提示；权威元数据一律以 `describeAgent` 响应为准。

### 10.2 `describeAgent`（未鉴权只读名片发现）

未鉴权连接即可调用（与 `requestAccess` 同级），返回目标 agent 的脱敏公开名片；**绝不暴露** `command` / `env` / `folder` / `principals` 等内部字段。未声明 `[card]` 且 `principals` 未放开访客/匿名的私有 agent 一律返回 `-32600`（不泄露存在性）。

<!-- golden: merchant_describe_request -->
```json
{"jsonrpc": "2.0", "id": 11, "method": "describeAgent", "params": {"agent": "shop"}}
```

<!-- golden: merchant_describe_result -->
```json
{"protocolVersion": 1, "agent": "shop", "kind": "merchant", "title": "山姆会员店", "tagline": "极速达补货 · 会员价查询 · 订单售后", "category": "retail", "iconUrl": "https://cdn.example.com/shop-icon.png", "appManifestUrl": "https://duphub.com/apps/shop-demo/manifest.json", "capabilities": ["chat", "order_draft", "notify"], "cards": ["product_list", "order_confirm", "status_notice"], "authMode": "auto_approve"}
```

### 10.3 `auto_approve` 安全硬锁（§2.9 补强）

网关开启 `auto_approve = true` 时：
1. `requestAccess` **必须携带非空 `agent`**；省略或为空一律 `-32600` 拒绝（禁止签发 `allowedAgents: []` 通配票）。
2. 目标 `agent` 必须已注册，且命中 `[server].auto_approve_agents` 白名单（若未配置全局白名单，则必须该 agent `[card].public_auto_approve = true`）。
3. 网关必须执行 `max_auto_clients` 条目上限与单 IP 速率限制（默认 10 次/分）。

### 10.4 结构化业务卡片（`card` 通知与终帧 `cards`）

网关在流式 `prompt` 期间可推送 `method: "card"` 通知（与 `chunk` 并列，旧客户端自然忽略），并在最终 `result` 附带 `cards?: [...]`。
卡片类型最小词汇表：`product_list` | `order_confirm` | `action_confirm` | `status_notice`。凡 `order_confirm` / `action_confirm` 强制 `requiresOwnerConfirm = true`，客户端建木须弹窗由机主本人确认后回发 `cardAction`。

<!-- golden: merchant_card_notification -->
```json
{"jsonrpc": "2.0", "method": "card", "params": {"cardId": "ord_20261230_001", "type": "order_confirm", "title": "极速达 · 待确认订单", "summary": "有机鲜牛奶 2L × 1，合计 ¥39.90", "requiresOwnerConfirm": true, "expiresAt": 1798645800, "fields": [{"label": "商品", "value": "有机鲜牛奶 2L × 1"}, {"label": "金额", "value": "¥39.90"}], "actions": [{"id": "confirm_order", "label": "确认下单", "style": "primary", "confirmText": "确认提交 ¥39.90 订单？"}, {"id": "cancel_order", "label": "取消", "style": "secondary"}], "appDeepLink": "baize-app://shop-demo/order/ord_20261230_001"}}
```

### 10.5 商号主动通知（`events/poll`，零公网入站）

已鉴权客户端（持该商号 `ac-` token）出站拉取商号推送事件，坚守设备零公网入站口铁律。

<!-- golden: merchant_events_poll_request -->
```json
{"jsonrpc": "2.0", "id": 12, "method": "events/poll", "params": {"agent": "shop", "cursor": "ev_0042", "waitSecs": 25}}
```

<!-- golden: merchant_events_poll_result -->
```json
{"cursor": "ev_0043", "events": [{"eventId": "ev_0043", "ts": 1798643000, "text": "您关注的商品已补货", "card": {"cardId": "notice_88", "type": "status_notice", "title": "补货提醒", "summary": "您关注的商品已补货", "requiresOwnerConfirm": false, "fields": [], "actions": []}}]}
```

### 10.6 根注册局与多 Alexa 策展黄页（权责分立 · 客户端本地验签）

为支持街边小商户一台白泽手机直接接单（零平台抽成）并兼顾类似互联网早期 Alexa / DMOZ 的高质量人工栏目策展，发现层采用**根注册局 + 多策展黄页中心**两级分权架构（单仓原生 `baize-registry`）：

1. **根注册局（`baize-registry root`，唯一身份真源 + 择优推流 + 门卫拦截）**：
   - 商户提交 `agent://` 地址、品类、坐标与配送半径；根注册局反向 TLS 拨测 `describeAgent` 核验活体商号身份，使用根 Ed25519 私钥签发不可伪造的 **`RootAttestation`**（锁定 `merchantId / agentUri / merchantPubkey / issuedAt / expiresAt / seq / revoked / rootKeyId / rootSig`）。
   - **择优推流**：每次注册/更新，根注册局优先推送给高 PageRank 权重的优质健康黄页（屏蔽低质与被拉黑黄页），并提供 `GET /api/v1/root/feed?since_seq=N` 增量拉取。
   - **带 `directoryId` 门卫拦截 + 同类替代推荐（`GET /api/v1/root/directories/check?id=...`）**：消费端 Agent 访问某黄页前（或商号网关收到带 `referrerDirectory` 的接入请求时）携带 `directoryId` 校验——若该黄页不行（已拉黑、夹带假店、口碑跌破红线），**直接挡住不让访问，并当场返回同城同品类的优质替代黄页列表**，由白泽无缝自动切换。
2. **多 Alexa 策展黄页中心（`baize-registry directory`，公开 `kind = "directory"` 商号形态）**：
   - 黄页本身即公开数据服务（类似商号，支持 `agent://` 扫码接入与只读公开查询，仅审核写入需鉴权）。
   - **自动实测探店 + 跨黄页互逛**：收到根注册局推送后自动拨测新店 `agent://`（`POST /api/v1/directory/probe`，只读探店不打扰店主）；平时定时巡检盟友黄页（`--peer-directories` / `POST /api/v1/directory/crawl`），验签后将好店纳入待审。
   - **动态席位上限 + 末位淘汰**：新黄页初始限额 `50` 家，仅随真实活跃使用人数与 PageRank 动态扩容（`recommendedQuota`）；席位满时仅评分高于末位弱店的新商号可淘汰末位入榜，强迫黄页留优去劣；私自超配额大水漫灌的黄页在消费端会被自动施加稀释折价。
   - **硬锁**：黄页中心在 `ingest` 时强制校验 `rootSig`（无根签名一律 `403` 拒收）；审核接口（`POST /api/v1/directory/curate`）不接受自定义 `agentUri` 且不可修改 `attestation`——**审核员绝无法乱塞未在根注册局注册的商号**。
3. **消费端白泽手机（DNS 获取好黄页 → 缓存本地 → 不好用回 DNS 换榜）**：
   - 手机内置/固定根注册局 Ed25519 公钥；冷启动或主动换榜时从根注册局 DNS（`GET /api/v1/root/directories`）拉取按 **Trust-Seeded 友链 PageRank**（`POST /api/v1/root/directories/endorse` 友链背书 + 欺诈连坐惩罚）排序的高口碑黄页列表并**缓存在本地** `/home/jianmu/directories.json`，日常查店直连本地缓存黄页（零 DNS 往返）。
   - **抗女巫多黄页合并 + 用脚投票评价体系**：收到结果后逐条本地验签 `rootSig`（伪造/篡改硬丢弃并自动拉黑该黄页向 DNS 报 `untrusted`）；同一商号被 N 个黄页收录时采用**加权平均分 + 对数封顶共识加分 + 真实复购留存率（`repeatRate`）**合并排序（防野黄页刷榜）；主人说「不好吃以后别点」时由白泽在本机静默 `mute`（`merchant_local_preference`，不发公开恶评）并自动调低推荐黄页的本地权重；首次连入新商号时 `requestAccess` 可选附带 `referrerDirectory` 作一次性拉新归因（老客复购永远零归因零抽成）。
4. **小商户手机「店小二 (`merchant_clerk`)」隔离接单**：
   - 小商户手机无公网 IP 时通过 `[relay] public_merchant = true` 经中继统一 TLS 暴露 `agent://<shop>.relay.aginx.net/shop`，后端直连内核沙箱 `merchant_clerk`（仅可读写 `/home/shop/` 菜单与订单草稿并提醒店主，物理隔离店主私人记忆、短信、邮件与文件）。

### 10.7 人人皆可做「种子运营商」(`baize-registry operator`) 与商号机一键搬店（冷启动裂变闭环）

为解决早期只有极客拥有白泽机、普通人零门槛进场以及小商户迁移成本问题，系统把**「种子运营商（Operator）」**从**「黄页策展（Directory）」**中正式解耦——**任何一台白泽机（个人手机或小盒子）无需自建黄页，即可一键兼任种子运营商**（白泽本身不代管、不设集中式限流）：

1. **独立种子运营商模式（`baize-registry operator` + `/join` 动态领码 + 个人机和平共存）**：
   - 任何极客/社区主/门店主/黄页方在自己的白泽机上运行 `baize-registry operator --operator-id <id> --brand-name <名> --admin-token <tok>`（可选 `--max-sessions N`、`--daily-turns-limit M`，默认均 `0` 不限，完全由机主自主决定），直接复用本机 `/home/jianmu/directories.json` 的高口碑黄页源，并在 `/home/channels/weixin/channel.toml` 自动启用 `concierge_mode = true`。
   - **三权分立、绝不干扰个人使用**：机主本人微信（`is_owner`）仍进全权 `system`；机主原有设为 `direct` 的微信熟人保持静默存档绝不乱回；仅通过 `/join` 扫码进入的微信私域客人（`session.json` 标记 `bind_agent = "directory_concierge"`）由 `SessionWatcher` 5 秒热挂载进内核硬隔离的 **`directory_concierge`** 多租户沙箱。
   - **严格隔离 + 一键「携号转网」种子裂变**：每位微信客人的对话、每日配额（`quota.json`）与偏好（`prefs.json`）落在独立的 `/home/directory/users/<uid_hash>/`；默认锁死 `fast_model` 防刷机主算力；机主可通过 `GET /api/v1/operator/users` 查活跃、经 `POST /api/v1/operator/users/revoke` 踢异常客人（硬保护绝不可误删机主自身会话）；满载支持 `--overflow-join-url` 分流至备用节点；客人用顺手购入自己的白泽机时，可自助调用 `concierge_export_my_seed`（或经 `GET /api/v1/operator/export`）导出 `baize.seed.export.v1`，在新机运行 `baize-registry import-seed` 一键迁入并成为下一颗种子。
   - **众包 × 分布式 × P2P 底层加固**：
     - **商号自证身份（`MerchantManifest`）**：`import-shop` 自动为商号签发自有 Ed25519 自证清单（解耦身份与多端点地址）；
     - **多根联邦（`root_pubkeys` / `--federated-roots` / `--peer-roots`）**：彻底消除单一根注册局单点依赖，支持密钥平滑轮换与根间 Gossip；
     - **密码学作弊证据（`DirectoryFraudProof`）+ 鉴权写接口**：黄页订阅/友链强制校验 `X-Directory-Token` 或黄页私钥 `SignedDirectoryEndorsement`；禁止裸报 `untrusted`（防一发秒杀竞争对手），拉黑必须提交黄页私钥签名的 `POST /api/v1/root/directories/fraud-proof` 由各方 1ms 数学自验；
     - **P2P 签名友链漫游（`GET /api/v1/directory/peers`）**：即使全部根 DNS 离线，白泽仍可沿黄页签名友链自发现同类好榜；
     - **众包中继 HTTP/HTTPS 反向隧道（`aginx-relay --http-port` + `operator --relay`）**：NAT 后无公网 IP 的白泽机零入站端口即可暴露 `/join` 与 `/shop/app/*`；
     - **0-hop IPv6 直连优先 + 多端点回落（`order_endpoints_p2p_first` / `--auto-ipv6`）**：自动探测本机公网 IPv6 置顶写入自证 `MerchantManifest`，直连不通时秒级自动回落众包中继；
     - **单客匿名 `guestHash` 限流与去重 CPA 账本**：网关按单客哈希限流绝不连坐同运营商其他客人，并按 `(referrerDirectory, guestHash)` 去重记入 `cpa_ledger.jsonl`；
     - **订单出餐实时回推微信 & 好友 P2P 互荐**：`merchant_clerk` 统一写入 `events/poll` 广播队列由 `aginx-channels` 实时推给微信客人（兼 24h iLink 临期提醒）；建木好友间可通过 `merchant_p2p_share` / `merchant_p2p_import` 零中心交换自证 `MerchantManifest` 与高口碑黄页。
2. **商号机四通道一键搬店（`baize-registry import-shop`）**：
   - 面向美团、饿了么、淘宝/天猫（千牛）、京东（京麦）、抖音（来客/抖店）及纸质菜单提供四条无死角导入通道：① 商家自扫后台的本地 `diting` 会话（`--diting-session`，0 风控全量读取）；② 公开店铺链接抓取（`--from-diting`，遇登录墙/滑块如实报错引导，绝不绕过验证码）；③ 后台导出 CSV/TSV/JSON 通用表格导入（`--from-file`，中英列名自动映射）；④ 文本菜单或墙面价目表拍照结构化导入（`--from-text` / `--from-menu-photo`）。
   - 一键输出完整商号套件至 `/home/shop/`：`SHOP.md`、`menu.json`、自动生成的 **`baize.app.v1`** 视觉点单微应用（`app/{app.json,index.html}`）、强制 TLS 网关模板（`gateway-merchant.toml`）、打印级前台双码桌贴（`poster.html`：左码微信进黄页 `/join`、右码白泽手机扫 `agent://`），并支持 `--register-root` 一步注册至根注册局推入黄页。
