# Device `bringup/` Scripts

Place device-specific hardware initialization scripts here (copied into `/etc/init.d/` at image bake time).

For `pmos-ride` (postmarketOS / Linux Mainline) devices, most drivers are already initialized by the mainline kernel, so you typically only need lightweight hooks such as:
- `net-bringup` (optional Wi-Fi firmware / `wpa_supplicant` bring-up)
- `audio-bringup` (optional ALSA UCM mixer route setup for Tier 2)
- `gpu-bringup` (optional Vulkan ICD / Turnip bind for Tier 2)

See `../redfin/bringup/` for a full `vendor-boot` reference implementation.
