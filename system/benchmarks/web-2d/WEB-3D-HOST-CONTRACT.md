# Baize ↔ Diting 3D 游戏宿主底座契约（P0 三件套）

> **状态**：白泽宿主侧已全部落地并通过单测与门禁，等 Diting 3D（WebGL / WebGPU）交付即可零改造直通 60fps 横屏多点触控体验。

---

## 1. 游戏全屏 DMA-BUF 零拷贝 + 硬件横屏（`baize.app.v1`）

在微应用 `/home/ui/apps/<id>/app.json` 中声明：

```json
{
  "schema": "baize.app.v1",
  "id": "moba3d",
  "name": "3D 峡谷",
  "fullscreen": true,
  "orientation": "landscape"
}
```

- **`fullscreen: true`**：宿主 `open` 命令下发 `"dmabuf": true`、`barHeight = 0`，直接走 Vulkan → DRM 零拷贝扫描输出（消除 1080p 60fps ~570 MB/s SHM 拷贝）。
- **`orientation: "landscape"`**：自动启用全屏 DMA-BUF；竖屏手机（如 Pixel 5 `1080×2340`）上宿主直接向 `diting` 报横屏逻辑尺寸 **`2340×1080`**，并通过 `DRM Atomic` 主平面 `rot90/rot270` 硬件旋转上屏，同时自动转置触控坐标 `(px, py) → (py, screen_w - 1 - px)`。
- **退出手势**：全屏游戏不再被桌面左右翻页劫持；竖屏左边缘 / 横屏顶边缘向内滑动 `>= 130px` 或调用 `window.baize.close()` 即可退回桌面。

---

## 2. 真多点触控透传协议（`diting-ui.sock`）

白泽底层 `evdev` MT Protocol B（最多 10 槽位）现已将全部非键盘触控槽位独立转发给 `diting`：

```json
{
  "op": "touch",
  "session": "app-moba3d",
  "phase": "down",
  "id": 1,
  "x": 1820,
  "y": 920,
  "ts_ms": 1798773600000
}
```

- 新增字段 **`"id": 0..9`**（兼容缺省为 `0` 的旧引擎）。
- 各槽位独立跟踪（抬起 `id: 1` 技能键绝不打断 `id: 0` 左手摇杆持续 `move`）。
- 建议 Diting 侧在 `ui_compositor` 将 `id` 映射到 `PointerEvent.pointerId` 与 `Touch.identifier` / `touches[]`，实现左手摇杆 + 右手转视角/放技能无缝并发。
