# Flashing `baize` Phone Edition on Pixel 5 (`redfin`)

This turnkey package installs the clean open-source **`baize` Phone Edition**
(zero Android, zero personal keys, zero personal data) onto an unlocked **Google Pixel 5 (`redfin`)**:
- Pure-Rust DRM/KMS Phone Shell (`aginx-term`) + offline Chinese Pinyin IME
- `diting` ARM64 GPU UI engine + Mesa Freedreno Turnip Adreno 620 Vulkan DMA-BUF zero-copy
- Native Agent kernel (`aginx-agent`), built-in **Settings** (BYOK LLM / Proxy / Voice / OTA),
  **Jianmu** (5-channel hub), Camera (`aginx-cam-shot`), Photos, Files, and `baize-app` (`baize.app.v1`)

## 0. Prerequisites
- `fastboot` and `adb` on `PATH` (Android Platform-Tools)
- Bootloader already **unlocked** (unlocking wipes the device)
- Verify integrity inside this directory:
  ```sh
  shasum -a 256 -c SHA256SUMS   # macOS
  sha256sum -c SHA256SUMS       # Linux
  ```

## 1. Enter Fastboot Mode
Power off Pixel 5, hold **Power + Volume Down** until the Fastboot screen appears, and plug in USB.

## 2. Dry-Run & Flash
```sh
./flash.sh          # dry-run plan (changes nothing)
GO=1 ./flash.sh     # verifies SHA256SUMS + product==redfin, flashes userdata & vendor_boot, reboots
```

## 3. First Boot & Setup (Zero Pre-Baked Secrets)
First boot expands `userdata` automatically (~30–60s) and launches the **baize Phone Desktop**.

1. **Connect Wi-Fi (over USB `adb`)**:
   ```sh
   cat <<'EOF' > /tmp/wifi.conf
   ssid=YourWiFiName
   psk=YourWiFiPassword
   EOF
   adb push /tmp/wifi.conf /etc/wifi.conf
   adb shell 'chmod 600 /etc/wifi.conf && rm -f /tmp/wifi.conf'
   adb shell /usr/bin/aginx-reboot
   ```
2. **Set Your Own LLM API Key & Optional Proxy (BYOK)**:
   Tap **「设置」 (Settings)** right on the Pixel 5 desktop → select DeepSeek / Kimi / MiniMax /
   Xiaomi MiMo / SiliconFlow / Qwen / OpenRouter / OpenAI / Local Ollama → enter your key →
   tap **「测试连接」** → **「保存并生效」**.
3. **Optional SSH Root Password / Key**:
   ```sh
   adb shell 'echo root:YourPassword | /bin/busybox chpasswd -c sha512'
   # or: adb push ~/.ssh/id_ed25519.pub /root/.ssh/authorized_keys
   ```
4. **Verify Full Tier 3 Hardware Receipt**:
   ```sh
   adb shell '/usr/bin/baize-hwcheck --profile /etc/aginx/device.toml --markdown'
   ```

## 4. Instant Recovery to Stock Android Boot
```sh
fastboot flash vendor_boot boot/vendor_boot.stock.img
fastboot reboot
```
Only `userdata` and `vendor_boot` are ever touched by this package.
