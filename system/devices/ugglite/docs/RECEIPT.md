# 真机 `baize-hwcheck --markdown` 收据

采集时间：2027-01-02，设备：Xiaomi Redmi Note 5A（`ugglite`），运行中真机实测。

```markdown
### `baize-hwcheck` Hardware Receipt — `ugglite` (Redmi Note 5A)

- **Certified Tier**: `tier1` (declared: `tier1`, mode: `live`)
- **SoC / Kernel / Boot**: `msm8917` · `7.1.3-msm89x7` (live: `7.1.3-msm89x7`) · `pmos-ride` · `aarch64`
- **Shell Mode**: `phone` (display=true, touch=true, audio=false, camera=false, battery=true)

| Tier | Check | Status | Detail |
|---|---|---|---|
| T0 | `profile.schema` | **PASS** | valid D14 profile (boot_style=pmos-ride, shell=phone, declared=tier1) |
| T0 | `t0.kernel` | **PASS** | arch=aarch64 kernel=7.1.3-msm89x7 |
| T0 | `t0.memory` | **PASS** | total=1831 MiB available=1441 MiB |
| T0 | `t0.control_plane` | **PASS** | aginx-svcd |
| T1 | `t1.drm_display` | **PASS** | /dev/dri/card0 connected=card0-DSI-1 mode=720x1280 (profile=720x1280) |
| T1 | `t1.touch` | **PASS** | /dev/input/navtouch (unknown) |
| T1 | `t1.power_key` | **PASS** | /dev/input/event0 (pm8941_pwrkey) |
| T1 | `t1.network` | **PASS** | wlan0 operstate=up default_route=yes (all_up=["wlan0"]) |
| T1 | `t1.battery` | **PASS** | /sys/class/power_supply/bq27426-0 capacity=97% status=Discharging |
| T2 | `t2.audio` | **SKIP** | not configured in device.toml [audio] |
| T2 | `t2.gpu` | **PASS** | nodes=[/dev/dri/renderD128] diting=0.22.0@1640253 |
| T3 | `t3.camera` | **PASS** | backend=/usr/bin/aginx-cam-shot sensor= v4l2=true |
| T3 | `t3.cellular` | **PASS** | wwan0, wwan1, radio-bringup |
```

说明：`[audio]` 段尚未写入 `device.toml`，所以 `t2.audio` 为 SKIP；实际音频、通话、
前后摄与蜂窝均已在真机验证可用。
