# Device `boot/` Packaging Chain

Place your device's boot integration scripts and reproduction notes here:
- `assets.md`: Document where kernel / modules / firmware / stock boot images come from (never commit proprietary vendor binaries to git).
- `ride-init` (for `pmos-ride` / `armbian-ride`): Entrypoint script installed at `/init` inside the baize rootfs tree.
- `pack-*.sh` / `flash-*.sh` (for `vendor-boot` / `raw-boot`): Boot image repack and flashing scripts.

See `../panther-x2/boot/` (`armbian-ride`) and `../redfin/boot/` (`vendor-boot`) for concrete examples.
