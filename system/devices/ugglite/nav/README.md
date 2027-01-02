# nav — 电容导航键与触摸转发 `navd`

ugglite 的 Goodix 触摸屏把三颗电容键上报在同一输入设备 `/dev/input/event3` 上：

- `KEY_LEFTMETA` (125) → 左键：胶囊菜单
- `KEY_F1` (59) → 中键：主页（点胶囊关闭）
- `KEY_F2` (60) → 右键：返回上一级（合成左边缘右滑手势）

`navd` 创建 uinput 虚拟触摸设备 `/dev/input/navtouch`（保持原触摸的 ABS/按键能力），
原样转发真实触摸事件，同时吞掉三颗电容键并合成点击/滑动。白泽的 `aginx-term`
通过 `device.toml` 的 `[input.term].touch_device = "/dev/input/navtouch"` 读取它。

## 构建与安装

```sh
aarch64-linux-gnu-gcc -O2 -static -s -o navd navd.c
install -m 755 navd /usr/bin/navd
install -m 755 ../bringup/navd-start ../bringup/navd-watch /etc/init.d/
```

启动模板 `bringup/navd-start` 默认参数为
`/usr/bin/navd /dev/input/event3 /dev/input/navtouch`，并等待
`/dev/input/navtouch` 出现；`navd-watch` 为常驻拉起守护。

## 启动时序

`navd-start` 必须在 `aginx-svcd` / `aginx-term` 之前执行（`aginx-term` 启动时即打开
`/dev/input/navtouch`）。真机在 `rcS` 末尾追加：

```sh
[ -x /etc/init.d/navd-start ] && /etc/init.d/navd-start
```

并在 `/etc/inittab` 加入 `::respawn:/etc/init.d/navd-watch`。

## 返回上一级

`navd` 自己不解析页面 DOM：右键合成从左边缘 `(2,640)` 向右的滑动，
`overlay/ui/ugglite-compat-v2.html`（追加到所有 UI 页面）监听该手势后，
优先点击页面可见的返回/关闭按钮，否则调用 `baize.close()` / `history.back()`。

## 坐标说明

`navd.c` 对 720×1280 屏幕硬编码胶囊中心：菜单 `(587,52)`、关闭 `(665,52)`；
其它分辨率走按宽度缩放的 fallback。若面板分辨率变化需同步调整。
