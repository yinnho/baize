# 王者荣耀风格 3D MOBA 战斗微应用技术规格书（Baize + Diting 3D）

> **目标读者**：负责实现本游戏的开发 Agent / 工程师。  
> **目标平台**：Baize OS（`aginx-term`）+ Diting 3D 引擎（WebGL2 / WebGPU，Pixel 5 Adreno 620 Turnip Vulkan 及后续骁龙平板）。  
> **核心目标**：打造一款**真 3D 视角、真骨骼动画、真技能指向瞄准、真多点触控、60fps 稳帧有声**的王者峡谷中路 5v5 团战微应用，严禁 2D 纸片人或圆圈占位。

---

## 1. 宿主运行契约（Baize 已全部就绪，直接对接）

### 1.1 应用清单（`baize.app.v1`）

目录路径：`/home/ui/apps/moba-3d/`

```json
{
  "schema": "baize.app.v1",
  "id": "moba-3d",
  "name": "王者峡谷 3D",
  "version": "1.0.0",
  "kind": "web",
  "icon": "gamepad",
  "fullscreen": true,
  "orientation": "landscape",
  "author": "baize",
  "description": "3D 王者风格 5v5 峡谷团战（WebGL2/WebGPU + 多点触控 + 低延迟音效）"
}
```

- 声明 `"fullscreen": true` 与 `"orientation": "landscape"` 后，白泽宿主自动启用：
  1. **`dmabuf: true` 零拷贝 Vulkan → DRM 扫描输出**（无顶部栏、无 SHM CPU 拷贝）；
  2. **系统级硬件横屏**（Pixel 5 上直接给页面报逻辑尺寸 `2340×1080`，`DRM Atomic` 主平面 `rot90` 硬件旋转，**游戏内无需自己做 90° 旋转**）；
  3. **自动触控坐标转置**（页面收到的 `clientX / clientY` 已是标准横屏坐标）；
  4. **边缘手势退出**（顶边缘向内滑动 `>= 130px` 或调用 `window.baize.close()` 退回桌面，游戏内自由滑动绝不被桌面翻页劫持）。

### 1.2 视口与显示参数

- HTML `<head>` 必须包含：
  ```html
  <meta name="viewport" content="width=device-width,initial-scale=1,maximum-scale=1,user-scalable=no">
  <meta name="baize-viewport" content="raw">
  ```
- 可读取 `window.baize.display`：
  `{ width: 2340, height: 1080, orientation: "landscape", fullscreen: true, scale: 1 }`。
- **渲染分辨率铁律**：
  - 视口本身已是原生 `2340×1080` 物理像素，`renderer.setPixelRatio(1)` 即可（**禁止**乘 `devicePixelRatio >= 2` 导致 4K 级填充率爆掉 Adreno 620）；
  - 可提供「画质档位」开关：高清（`1.0x` = `2340×1080`）/ 流畅（`0.75x` = `1755×810`，团战保 60fps）。

### 1.3 真 10 槽位多点触控

- 宿主已将 Linux `evdev` MT Protocol B 全部 10 槽位独立透传（`{"op":"touch","phase":"down|move|up","id":0..9,"x":...,"y":...}`）。
- 游戏必须按 `PointerEvent.pointerId`（并兼容 `Touch.identifier`）独立跟踪左摇杆、技能轮盘、视角拖动：
  - `joyPointerId` 与 `skillPointerId` 完全隔离；
  - 抬起右手技能键绝不可影响左手摇杆状态。

### 1.4 音频输出（双栈兼容）

- **离线即用**：优先检测标准 Web Audio `AudioContext`；若运行在无原生 WebAudio 音频输出的环境，自动回退调用白泽宿主低延迟复音合成接口：
  - `window.baize.webAudioPlayTone(freqStart, freqEnd, durMs, wave, gain)`（`wave`: `"sine" | "triangle"`，单声道增益建议 `0.10..0.18` 防手机外放削波）；
  - `window.baize.webAudioSetMuted(muted)` / `window.baize.webAudioSetGain(0..1)`。
- 详见同目录 [WEB-AUDIO-CONTRACT.md](file:///Users/sophiehe/Documents/baize/system/benchmarks/web-2d/WEB-AUDIO-CONTRACT.md) 与 [WEB-3D-HOST-CONTRACT.md](file:///Users/sophiehe/Documents/baize/system/benchmarks/web-2d/WEB-3D-HOST-CONTRACT.md)。

### 1.5 离线自包含约束

- **禁止**引用任何公网 CDN（unpkg / jsdelivr / cdnjs）。
- Three.js、glTF/GLB 模型、贴图、着色器全部本地打包在 `assets/` 与 `vendor/` 下，确保断网飞行模式也可秒开。

---

## 2. 3D 架构与渲染设计（王者荣耀级视觉规范）

### 2.1 技术栈

- **3D 渲染**：Three.js（ES Module 本地打包，优先 WebGL2，预留 WebGPU `WebGPURenderer` 适配接口）。
- **HUD 叠加层**：独立透明 2D `<canvas id="hud">` 覆盖在 3D `<canvas id="gl">` 之上（渲染摇杆、技能轮盘、小地图、血条/飘字、性能监控），**禁止在 60fps 主循环中频繁修改 DOM 节点**。

### 2.2 摄像机与视角（标准 MOBA 斜 45°~50° 透视）

- `PerspectiveCamera(fov = 38, aspect = W / H, near = 1, far = 260)`。
- 相机相对玩家英雄固定偏移：`offset = (0, 26, 22)`，朝向 `(player.x, 0, player.z - 2)`；
- 跟随采用指数平滑阻尼（`lerp` 系数 `1 - exp(-8 * dt)`），大招/暴击命中叠加 0.15s 衰减微震屏；
- 支持右上/空白区滑屏临时查看战场，松手 0.4s 自动回正到主角。

### 2.3 3D 王者峡谷中路战场

地图尺寸建议 `120 × 70` 世界单位，包含以下立体结构：

1. **中路石板大道**：带法线/粗糙度纹理的雕刻石板路，中央绘制发光青金八卦符文法阵（自发光贴图 + Shader 呼吸脉动）。
2. **斜穿河道**：低于路面 `0.8` 单位的河床 + 自定义 GLSL 水面 Shader（流动波纹、浅岸泡沫、微弱高光反射）+ 两侧石拱桥。
3. **高低差野区与草丛**：
   - 路面两侧高地岩壁、古风石灯笼（带微弱暖光点光源或自发光球体）、可进入隐身的 **3D 草丛**（英雄进入草丛后模型半透明，敌方无视野）。
4. **双方防御塔与基地水晶**：
   - 蓝方（左）与红方（右）各 1 座外塔 + 1 座高地水晶；
   - 3D 机关石塔模型 + 顶部悬浮自转发光水晶 + 地面攻击范围警戒环（敌方进入射程变红 + 实时锁定激光束 + 炮弹发射）。

### 2.4 3D 英雄、小兵与骨骼动画

- **严格禁止 2D 纸片/球体占位**。推荐方案二选一：
  - **首选**：轻量化 **glTF/GLB 骨骼模型**（单英雄 `< 4,500` 三角面，贴图 `512×512`），通过 `THREE.AnimationMixer` 驱动 `Idle / Run / Attack1 / Attack2 / Skill1 / Skill2 / Ult / Death` 动画剪辑并做 `crossFadeTo(0.12s)` 过渡。
  - **程序化备选（零外部模型依赖）**：使用 Three.js 分层关节骨架（`Root → Pelvis → Torso → Head/Helmet + Cape + L/R Shoulder → Arm → Weapon + L/R Thigh → Calf`）+ 盔甲 PBR 材质 + 实时关键帧骨骼插值，确保奔跑摆臂、挥剑劈砍、突进前倾、大招跃起砸地动作清晰自然。
- **职业差异化（5v5 每队 5 名不同英雄）**：
  - 战士（青龙重剑，主角默认可选）、刺客（双刃突进）、法师（法杖火球/冰环）、射手（长弓远程箭雨）、坦克（巨盾护体击飞）。
- **兵线系统**：
  - 每 12 秒双方基地刷出 3 名近战步兵 + 1 名远程法师兵（使用 `InstancedMesh` 批处理渲染，保持极低 Draw Calls）。

---

## 3. 核心操控与战斗系统

### 3.1 左手浮动虚拟摇杆

- 触发区：屏幕左半侧（`x < 0.45 * W`）；
- 落点即中心（限制在安全边距内），最大拖动半径 `90px`，死区 `10%`；
- 驱动主角 360° 平滑移动 + 角色朝向插值（`atan2` 最短角插值）+ 奔跑动画速率匹配。

### 3.2 右手王者经典扇形技能轮盘（含指向性瞄准！）

右下角布局 5 个触控区：
1. **普攻大键**（右下主位）：支持点按与按住连发；智能索敌优先级「射程内残血敌方英雄 > 最近英雄 > 小兵 > 防御塔」。
2. **1 技能（剑气/弹道类）**：
   - **短按**：自动朝最近敌方英雄方向释放；
   - **按住拖动**：地面实时投射**指向性发光箭头指示器**，随手指方向旋转，松手沿指示方向释放；拖入右上「取消施法」圆区变红，松手取消不进 CD。
3. **2 技能（位移突进 + 范围斩击）**：
   - 按住拖动显示**位移终点圆环 + 路径虚线**；释放时带 3D 半透明模型残影 + 环形刀光 + 范围减速。
4. **3 技能（大招 · 天降星陨 / 烈焰风暴）**：
   - 按住拖动显示**大范围落点法阵**；释放时角色跃起、地面展开旋转八卦法阵、多道光柱砸落 + 击飞控制 + 震屏 + 暴击飘字。
5. **召唤师技能（闪现 / 治疗）+ 回城键**：独立冷却图标。

### 3.3 战斗逻辑与 AI（固定 60Hz 逻辑步长）

- 逻辑更新与渲染解耦（accumulator 步长 `dt = 1/60`，单帧最大 `3` 步防死亡螺旋）；
- **核心机制**：
  - 英雄/小兵/防御塔圆形碰撞分离（不穿模、不重叠）；
  - 伤害公式（基础伤害 + 技能加成 + 暴击判定 + 护甲减伤）；
  - 防御塔仇恨机制（优先打小兵；若玩家攻击塔下敌方英雄，立刻转移仇恨锁定玩家并发出警报音）；
  - 击杀经验/金币成长（1~15 级自动升级属性与技能伤害）；
  - 连杀播报（第一滴血 / 二连击破 / 三连决胜 / 四连超凡 / 五连绝世 / 团灭）+ 推掉敌方水晶胜利结算与一键重开。
- **AI 行为树**：
  - `PushLane`（跟兵线推进）→ `EngageHero`（放连招集火残血）→ `Kite/Strafe`（射手/法师保持射程走位）→ `Retreat`（血量 `< 25%` 撤回塔下/泉水回血）→ `AvoidTower`（无己方小兵不扛塔）。

---

## 4. 移动端 60fps 性能预算（Adreno 620 铁律）

| 指标 | 目标预算 | 实现要求 |
|---|---|---|
| 帧率 | **5v5 团战 ≥ 58 fps**，10v10 压测 ≥ 45 fps | 固定逻辑步长，渲染不阻塞 |
| P95 帧时间 | **`≤ 18.5 ms`** | 零每帧 GC 抖动 |
| Draw Calls | **`< 120`** | 小兵/粒子/刀光/草丛用 `InstancedMesh` 或合并几何体 |
| 场景三角面 | **`< 60,000 tris`** | 英雄 `< 4.5k`，防御塔 `< 3k`，地形 `< 12k` |
| 纹理显存 | **`< 64 MB`** | 单张纹理 `<= 1024×1024`，优先 KTX2/WebP/优化 JPEG |
| 峰值 RSS | **`< 280 MB`** | 对象池复用所有弹道、粒子、飘字、`Vector3`/`Matrix4` |
| 阴影开销 | 单张 `1024×1024` ShadowMap 或 Blob 脚底投影 | 禁止每帧动态重建阴影相机或开多盏投射阴影灯 |

### 零 GC 热路径规范
- `update()` 和 `render()` 内部**禁止** `new THREE.Vector3()`、`new THREE.Color()`、数组 `.filter()` / `.slice()` 分配；
- 所有弹道、粒子、刀光、飘字、伤害数字均采用预分配固定容量对象池（Ring/FreeList）。

---

## 5. 推荐目录结构

```text
/home/ui/apps/moba-3d/
├── app.json                 # baize.app.v1 (fullscreen: true, orientation: "landscape")
├── index.html               # 入口壳（双层 Canvas: #gl + #hud）
├── vendor/
│   └── three.module.min.js  # 本地离线 Three.js（零外网依赖）
├── assets/
│   ├── models/              # 英雄/防御塔/水晶 GLB（或程序化骨架模块）
│   ├── textures/            # 地形/石板/水面/法阵/粒子贴图
│   └── sfx/                 # 可选本地短音频（优先走 WebAudio/host SFX）
└── src/
    ├── main.js              # 启动、主循环、性能遥测 HUD
    ├── engine/
    │   ├── renderer.js      # Three.js WebGL2/WebGPU 封装、画质缩放、相机跟随
    │   ├── arena.js         # 3D 峡谷地形、河道 Shader、草丛、防御塔、光照
    │   ├── character.js     # 3D 骨骼英雄/小兵渲染与 AnimationMixer 状态机
    │   └── vfx.js           # 刀光、剑气、法阵、粒子池、激光束（InstancedMesh）
    ├── gameplay/
    │   ├── combat.js        # 60Hz 固定步长战斗判定、仇恨、升级、连杀、胜负
    │   ├── skills.js        # 技能定义、前摇/位移/AOE/指向性指示器
    │   └── ai.js            # 5v5 英雄与兵线行为树 AI
    ├── input/
    │   └── multitouch.js    # 10 槽位多点触控摇杆 + 技能拖动瞄准 + 取消施法
    ├── ui/
    │   └── hud.js           # 2D Overlay HUD（小地图、血条、技能盘、FPS/DrawCalls）
    └── audio/
        └── sfx.js           # AudioContext + window.baize.webAudioPlayTone 双栈音频
```

---

## 6. 分阶段交付与验收门禁

### 里程碑
- **M1（可跑通 3D 骨架）**：3D 峡谷中路地形 + 河道水面 + 斜 45° 相机 + 主角 3D 骨骼模型 + 左手多点摇杆移动 + 右上实时 FPS/DrawCalls HUD。
- **M2（完整核心战斗）**：右手扇形技能轮盘 + 指向性拖动瞄准/取消 + 5v5 AI 英雄与兵线对推 + 防御塔仇恨激光 + 血条/飘字/连杀播报/水晶胜负闭环。
- **M3（特效、音效与 60fps 调优）**：刀光/法阵/粒子对象池 + 双栈低延迟音效 + `InstancedMesh` 批处理压低 Draw Calls + 5v5 / 10v10 一键压测模式。

### 实机验收标准（Pixel 5 `aginxosredfin`）
1. **启动与显示**：打开即全屏硬件横屏（`2340×1080`），`diting` 日志确认 `zero-copy Vulkan DMA-BUF swapchain active`，无拉伸模糊。
2. **操控**：左手按住摇杆持续走位的同时，右手可连续点按普攻、拖动瞄准并释放 1/2/3 技能，全程零断触、零焦点丢失。
3. **性能**：5v5 中路团战（10 英雄 + 兵线 + 技能特效全开）持续 60 秒，`FPS ≥ 55`、`P95 ≤ 20 ms`、`Draw Calls < 120`、无明显掉帧卡顿。
4. **声音**：普攻/技能/击杀音效清晰跟手、无破音、无 ALSA XRUN，静音按钮即时生效，顶边缘下滑退出后声音立即停止释放。
