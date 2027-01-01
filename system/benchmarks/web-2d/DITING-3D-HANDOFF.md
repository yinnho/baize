# Baize → Diting 3D 联调需求单（基于 `3b390554` 实测回执）

> **目的**：明确列出 Diting 引擎侧需要补齐的能力与精确协议，使白泽上的真 3D 游戏（以已就绪的 `apps/moba-3d` 王者峡谷 3D 为首个实战验收用例）能够端到端出画面、真多点操控、60fps 有声运行。  
> **白泽宿主现状**：全屏 `dmabuf: true` 零拷贝、硬件横屏（`2340×1080` + 触控自动转置）、10 槽位多点触控透传（`id: 0..9`）、0-XRUN 低延迟音频通道（`memfd_spsc` + `audio_block`）、全屏游戏看门狗预算（`watchdog_load_ms=5000`, `watchdog_interact_ms=2000`, `heap_cap_mb=256`）**均已在白泽侧全部落地并验收通过**。

---

## P0-1：WebGL2（或 WebGPU）真实 3D 光栅化与画布合成【核心阻塞】

### 现状与复现证据（`diting 3b390554`）
- 运行 `/Users/sophiehe/Documents/baize/apps/moba-3d/index.html`（离线自包含 Three.js + 3D 峡谷/防御塔/骨骼英雄/AI/HUD）：
  - JS 逻辑、Three.js 渲染循环与 2D `#hud` 叠层均已正常运行，Three.js 实报 **`DC: 66 · Tris: 42.9k · 1280×620`**，3D 透视投影血条位置准确；
  - 但底层 `<canvas id="gl">`（`getContext("webgl2")`）**无任何 3D 像素输出**（仅显示纯色底 `#070d17`），导致画面只有悬浮血条与按钮，看不到任何 3D 地形、防御塔和英雄模型。

### 需要 Diting 实现
1. **接入真实 GPU 3D 渲染后端**（macOS Metal / Pixel 5 Turnip Adreno 620 Vulkan，建议基于已有 `wgpu` / Vulkan 上下文共享）：
   - 实现 Three.js 核心 **WebGL2 子集**（或提供完整 `navigator.gpu` WebGPU 后端供 Three.js `WebGPURenderer` 接入）：
     - **Shader & Program**：GLSL ES 3.00 / 1.00 编译链接（`createShader` / `shaderSource` / `compileShader` / `createProgram` / `linkProgram` / `useProgram` / `getUniformLocation` / `uniform*` / `uniformMatrix4fv` / UBO）；
     - **Geometry & Instancing**：`createBuffer` / `bufferData` / `bufferSubData` / `createVertexArray` / `bindVertexArray` / `enableVertexAttribArray` / `vertexAttribPointer` / `vertexAttribDivisor`；
     - **Texture & ShadowMap FBO**：`createTexture` / `texImage2D` / `texParameteri` / `generateMipmap` / `activeTexture` / `createFramebuffer` / `framebufferTexture2D` / `createRenderbuffer`（用于单张 `1024×1024` 阴影贴图）；
     - **Pipeline & Draw**：`viewport` / `scissor` / `clearColor` / `clear` / `enable(DEPTH_TEST | CULL_FACE | BLEND)` / `depthFunc` / `blendFuncSeparate` / `drawElements` / `drawArrays` / `drawElementsInstanced` / `drawArraysInstanced`。
2. **与 `ui_compositor` 合成打通**：
   - 将 WebGL2 `<canvas id="gl">` 的渲染结果按 DOM `z-index` 与上层透明 2D `<canvas id="hud">` 正确 alpha 叠合；
   - Pixel 5 上尽量保持 **GPU 纹理直合入 Vulkan DMA-BUF 交换链**（避免每帧 `glReadPixels` CPU 回读把 60fps 拖死）。

### 验收标准
- 打开 `apps/moba-3d/index.html`：能完整看到 3D 峡谷石板路、流动河道、蓝/红水晶防御塔、5v5 骨骼英雄模型与技能特效，上层 2D HUD 与血条叠加无错位；
- Pixel 5 实机 5v5 团战持续 60 秒：**`FPS ≥ 55`，`P95 ≤ 20 ms`**。

---

## P0-2：多点触控 `touch.id` 全链路透传【3D 动作/MOBA 操控刚需】

### 协议契约（白泽宿主已发包，见 `WEB-3D-HOST-CONTRACT.md`）
白泽 `aginx-term` 已将 `evdev` MT Protocol B 最多 10 根手指独立透传给 `diting-ui.sock`：

```json
{
  "op": "touch",
  "session": "app-moba-3d",
  "phase": "down",
  "id": 1,
  "x": 1820,
  "y": 920,
  "ts_ms": 1798773600000
}
```

### 需要 Diting 实现
1. 在 `ClientCommand::Touch` / `SessionCmd::Touch` 解析可选字段 `id: u8`（缺省为 `0`，保持向后兼容）。
2. 在 `ui_compositor` 会话内按 `id` 维护当前活跃触点表（`down` 插入、`move` 更新、`up`/`cancel` 移除）。
3. 派发 DOM 事件时：
   - **`PointerEvent`**：设置 `pointerId = id + 1`、`pointerType = "touch"`、`isPrimary = (id == 0)`；
   - **`TouchEvent`**：正确填充 `touches`（当前所有按下触点）、`targetTouches` 与 `changedTouches`（本次事件的 `Touch.identifier = id`）；
   - **严格隔离**：`id=1` 触发 `up` 释放技能键时，绝不能中断或污染 `id=0` 左手摇杆的持续 `move`。

### 验收标准
- 在 `moba-3d` 中左手按住摇杆（`id=0`）持续拖动走位的同时，右手（`id=1`）可连续点击普攻、按住拖动 1/2/3 技能瞄准并松手释放，全程摇杆不断触、不回中。

---

## P1-1：Web Audio / `<audio>` 接入宿主低延迟音频通道【解决网页游戏静音】

### 协议契约（白泽宿主已实装并测通，见 `WEB-AUDIO-CONTRACT.md`）
白泽宿主侧已落地无锁 SPSC + 零拷贝 `memfd_spsc` 共享环 + Pixel 5 0-XRUN 懒打开 ALSA 硬件输出：
- 标准格式：**`48000 Hz / f32le / 2ch`**，固定 **`20 ms`（`960 frames` = `1920 f32`）** 块；
- 引擎 → 宿主（复用 `diting-ui.sock`）：
  1. `{"event":"audio_open","session":"<id>","sample_rate":48000,"channels":2,"format":"f32le","block_frames":960,"transport":"memfd_spsc","background_policy":"duck"}`（随 `SCM_RIGHTS` 传 1 个 `memfd`，前 64B 为 `head/tail/cap_samples/flags` 原子头，后接 `4096 × f32` 环形区）；
  2. 兜底传输：`{"event":"audio_block","session":"<id>","pcm_b64":"..."}`；
  3. 结束回收：`{"event":"audio_close","session":"<id>"}`。

### 需要 Diting 实现
- 将 `AudioContext`（及 `<audio>` / `<video>`）渲染后的 PCM 按上述 20ms 块写入 `memfd_spsc`（或兜底 `audio_block`），页面关闭或 `AudioContext.close()` 时发送 `audio_close`。

### 验收标准
- 标准网页使用 `new AudioContext()` 播放 440Hz 连续正弦波或游戏音效，在 Pixel 5 外放清晰发声、端到端延迟 `< 40 ms`、无爆音、退出应用即刻静音回收。

---

## P1-2：3D 首帧 Shader 编译与看门狗平滑

### 实测现象
- Pixel 5 上 `moba3d.bundle.js` 冷加载耗时 `294ms`（白泽已将全屏游戏 `watchdog_load_ms` 放宽至 `5000ms`），但首帧建场景/初始化材质在 `500ms` 交互超时下触发了 2 次 `V8 watchdog fired`（白泽现已临时放宽至 `2000ms`）。

### 建议 Diting 优化
- 对 WebGL 着色器编译与管线创建（`compileShader` / `linkProgram` / `wgpu::Device::create_render_pipeline`）启用**管线缓存**并避免长时间阻塞 V8 同步看门狗，降低 3D 游戏首帧黑屏/掉帧。

---

## 附：一键本地验证命令（供 Diting 侧自测）

```bash
# 1. 现有 2D 5场景基线回归（防退化）
./system/scripts/bench-diting-ui.sh \
  --diting /path/to/new-diting \
  --label wave24-3d \
  --compare system/benchmarks/web-2d/baseline-wave23-mac.json

# 2. 打包并安装 moba-3d 到 Pixel 5 实机验收
./bin/baize-app pack ./apps/moba-3d /tmp/moba-3d-1.0.0.baizeapp.tar.gz
SHA="$(cut -d' ' -f1 /tmp/moba-3d-1.0.0.baizeapp.tar.gz.sha256)"
adb push /tmp/moba-3d-1.0.0.baizeapp.tar.gz /tmp/moba-3d.baizeapp.tar.gz
adb shell "/usr/bin/baize-app install /tmp/moba-3d.baizeapp.tar.gz --sha256 ${SHA} && rm -f /tmp/moba-3d.baizeapp.tar.gz"
```
