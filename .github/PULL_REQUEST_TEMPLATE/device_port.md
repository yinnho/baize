## New Device Port — `<codename>`

- **Device model**:
- **SoC**:
- **Kernel**:
- **Boot style**: (`pmos-ride` / `armbian-ride` / `raw-boot` / `vendor-boot`)
- **Claimed Tier**: (`Tier 0` / `Tier 1` / `Tier 2` / `Tier 3`)

### Checklist
- [ ] All device files live strictly under `system/devices/<codename>/` (zero edits to `system/crates/`)
- [ ] No proprietary vendor blobs, factory images, or real hardware serials committed
- [ ] `cd system && cargo run -p hwd --bin baize-hwcheck -- --all-devices devices` passes
- [ ] `system/scripts/check.sh lint` passes

### Live `baize-hwcheck --markdown` Receipt
<!-- Paste the full output of `/tmp/baize-hwcheck --profile /etc/aginx/device.toml --markdown` from the real device below -->

### Demo / Known Limitations
<!-- Link a short photo/video for Tier 1+ display/touch brings-ups and note any remaining Tier 2/3 items -->
