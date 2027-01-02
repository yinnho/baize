#!/usr/bin/env bash
# Host gate (N1) — everything that must pass before a commit.
#
#   ./scripts/check.sh          # cargo test workspace + registry lint
#   ./scripts/check.sh lint     # registry lint only (skip cargo test)
#
# Layer 2 runs `aginx commands --check` over a scratch copy of
# rootfs/usr/bin faces (scripts + .aginxmd; ELF stubs for compiled faces).
# Layer 1 is the crate unit tests.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "${ROOT}"

MODE="${1:-all}"

# ---- 1. host tests ---------------------------------------------------------
# aginx-svc's supervisor bin (aginx-svcd) is Linux-only (prctl/ucred/SO_PEERCRED),
# same discipline as agupd/agsvc in the first-gen repo: on macOS the bin is
# excluded and only its lib (host-testable, also what aginx-term links) runs.
if [ "${MODE}" != "lint" ]; then
  if [ "$(uname -s)" = "Linux" ]; then
    echo "==> cargo test (default-members + aginx-svc)"
    cargo test
    cargo test -p aginx-svc
  else
    echo "==> cargo test (default-members + aginx-svc --lib)"
    cargo test
    cargo test -p aginx-svc --lib
  fi
fi

# ---- 2. campix host tests (M47②) --------------------------------------------
# cam-shot's pixel-chain math (black level / gamma LUTs, crop geometry,
# debayer-rotate-scale) lives in each device's cam/campix.h as pure
# functions so it is testable without a device — same zig that builds the
# device binary. D14: one campix_test.c per devices/<codename>/cam/ — every
# machine's math runs, not just the first target's.
if [ "${MODE}" != "lint" ]; then
  ZIG="$(command -v zig || true)"
  test -z "${ZIG}" && ZIG=/opt/homebrew/bin/zig
  test -x "${ZIG}" || { echo "zig not found (needed for campix_test)" >&2; exit 1; }
  found=0
  for ct in "${ROOT}"/devices/*/cam/campix_test.c; do
    test -f "${ct}" || continue
    found=$((found + 1))
    dev="$(basename "$(dirname "$(dirname "${ct}")")")"
    echo "==> campix_test (${dev})"
    CBIN_DIR="$(mktemp -d)"
    CBIN="${CBIN_DIR}/campix_test"
    "${ZIG}" cc -O1 -Wall -Wextra -o "${CBIN}" "${ct}" -lm
    "${CBIN}"
    rm -rf "${CBIN_DIR}"
  done
  test "${found}" -gt 0 || { echo "no devices/*/cam/campix_test.c found" >&2; exit 1; }
fi

# ---- 3. D14 grep gate -------------------------------------------------------
# D14 law 1: no machine strings in platform crates. Every hit must carry
# an inline `// D14-exempt` marker ON THE SAME LINE (a marker on the line
# above does not count — per-line filter), each reviewed by hand:
#   - hwd/img test fixtures asserting the REAL committed device.toml
#     (schema-truth tests) and their helper fns
#   - provenance comments in svc/boot_ok.rs pointing at [slots]/[update]
#     registrations in devices/redfin/device.toml
#   - provenance comments / relay-id law tests in pair (#450) and voice
#     history notes (#467 widening: enchilada/panther + their SoCs)
#   - first-gen frozen-offset exemptions noted in ARCH.md D14
# Run D14 static gate in ALL modes (including lint): scans non-comment production lines
# (properly tracks #[cfg(test)] mod brace depth instead of raw grep false-positives on comments/tests).
python3 - "${ROOT}/crates" <<'PY'
import pathlib, re, sys
root = pathlib.Path(sys.argv[1])
pat = re.compile(r'\b(qpnp_pon|sm7250|redfin|enchilada|panther|sm845|sdm845|rk3566)\b|/dev/input/event[0-9]')
hits = []
for rs in sorted(root.glob("*/src/**/*.rs")):
    lines = rs.read_text(errors="ignore").splitlines()
    in_test_attr = False
    test_depth = 0
    for lineno, raw in enumerate(lines, 1):
        s = raw.strip()
        if s.startswith("//"):
            continue
        code = raw.split("//", 1)[0]
        if test_depth > 0:
            test_depth += code.count("{") - code.count("}")
            continue
        if re.match(r'^#\[cfg\(test\)\]', s):
            in_test_attr = True
            continue
        if in_test_attr:
            if "{" in code:
                test_depth = code.count("{") - code.count("}")
                in_test_attr = False
                continue
            elif ";" in code:
                in_test_attr = False
                continue
        if "D14-exempt" in raw:
            continue
        if pat.search(code):
            hits.append(f"{rs}:{lineno}:{raw.strip()}")
if hits:
    print("D14 gate: machine strings in production platform crates (mark with '// D14-exempt' or move to devices/):", file=sys.stderr)
    for h in hits:
        print(" ", h, file=sys.stderr)
    sys.exit(1)
PY


# ---- 3b. HOME Seed→Finalize→Resync gate (omacom borrow, 2026-10-31) --------
# Hard table: Seed=pack-redfin-zip seed/ only; Finalize≠silent /home write from
# provision; Resync=/home in state tar (preserve), not skel-clobber on boot.
echo "==> HOME-PHASE gate (Seed/Finalize/Resync)"
PROV="${ROOT}/rootfs/etc/init.d/provision"
PKR="${ROOT}/scripts/pack-redfin-zip.sh"
UPD="${ROOT}/crates/update/src/main.rs"
test -f "${PROV}" && test -f "${PKR}" && test -f "${UPD}" \
  || { echo "HOME-PHASE: missing provision/pack-redfin-zip/update" >&2; exit 1; }
for anchor in "HOME-PHASE Seed" "HOME-PHASE Finalize" "HOME-PHASE Resync"; do
  grep -q "${anchor}" "${PROV}" \
    || { echo "HOME-PHASE: provision missing anchor '${anchor}'" >&2; exit 1; }
done
grep -q 'HOME-PHASE Seed' "${PKR}" \
  || { echo "HOME-PHASE: pack-redfin-zip missing Seed anchor" >&2; exit 1; }
grep -q 'cp -R "${REPO_ROOT}/seed/." "${TREE}/home/"' "${PKR}" \
  || { echo "HOME-PHASE: pack-redfin-zip missing seed cp" >&2; exit 1; }
grep -q 'OTA 不覆盖 /home' "${PKR}" \
  || { echo "HOME-PHASE: pack-redfin-zip missing OTA-must-not-clobber-/home note" >&2; exit 1; }
BAD_HOME="$(grep -n '/home' "${PROV}" | grep -v 'HOME-PHASE' | grep -vE '^[[:digit:]]+:[[:space:]]*#' || true)"
if [ -n "${BAD_HOME}" ]; then
  echo "HOME-PHASE Finalize: provision must not reference /home:" >&2
  echo "${BAD_HOME}" >&2
  exit 1
fi
for ph in seed repair resync finalize; do
  grep -qE "^# ---- ${ph}" "${PROV}" \
    || { echo "HOME-PHASE: provision missing boot phase '# ---- ${ph}'" >&2; exit 1; }
done
grep -q '/home' "${UPD}" \
  || { echo "HOME-PHASE Resync: update must mention /home in state tar members" >&2; exit 1; }
if grep -R -E 'reinstall-configs|cp -a[f]?[[:space:]].*/etc/skel' \
    "${ROOT}/rootfs/etc/init.d" 2>/dev/null | grep -q .; then
  echo "HOME-PHASE: refusing silent home skel-clobber under rootfs/etc/init.d" >&2
  exit 1
fi

# ---- 3c. PLATFORM-ROOT gate (omacom borrow / D14, 2026-10-31) --------------
# Platform root = machine/OS contract files. Runtime: /etc/aginx/.
# Bake source: devices/<codename>/. Personality = /home only (not here).
echo "==> PLATFORM-ROOT gate (devices → /etc/aginx vs /home)"
HWD="${ROOT}/crates/hwd/src/lib.rs"
PKD="${ROOT}/scripts/pack-device.sh"
test -f "${HWD}" && test -f "${PKR}" && test -f "${PKD}" \
  || { echo "PLATFORM-ROOT: missing hwd/pack-redfin-zip/pack-device" >&2; exit 1; }
grep -q 'PLATFORM-ROOT' "${PKR}" \
  || { echo "PLATFORM-ROOT: pack-redfin-zip missing PLATFORM-ROOT anchor" >&2; exit 1; }
grep -q 'install -m 644 "${DEVDIR}/device.toml" "${TREE}/etc/aginx/device.toml"' "${PKR}" \
  || { echo "PLATFORM-ROOT: pack-redfin-zip must install device.toml → /etc/aginx/device.toml" >&2; exit 1; }
grep -q 'install -m 644 "${DEVDIR}/device.toml" "${TREE}/etc/aginx/device.toml"' "${PKD}" \
  || { echo "PLATFORM-ROOT: pack-device must install device.toml → /etc/aginx/device.toml" >&2; exit 1; }
grep -q 'DEVICE_TOML_PATH.*/etc/aginx/device.toml' "${HWD}" \
  || { echo "PLATFORM-ROOT: hwd must read /etc/aginx/device.toml" >&2; exit 1; }

# Every devices/<codename>/ must carry a schema-valid device.toml (file-is-contract).
dev_n=0
for d in "${ROOT}"/devices/*/device.toml; do
  test -f "${d}" || continue
  dev_n=$((dev_n + 1))
  code="$(basename "$(dirname "${d}")")"
  grep -q '^\[device\]' "${d}" \
    || { echo "PLATFORM-ROOT: ${code}/device.toml missing [device]" >&2; exit 1; }
done
test "${dev_n}" -ge 1 \
  || { echo "PLATFORM-ROOT: no devices/*/device.toml" >&2; exit 1; }

echo "==> baize-hwcheck --all-devices (strict D14 device.toml schema + contract)"
cargo run -q -p hwd --bin baize-hwcheck -- --all-devices "${ROOT}/devices" \
  || { echo "PLATFORM-ROOT: baize-hwcheck device profile validation failed" >&2; exit 1; }

# Personality must not live under platform recipe /etc/aginx.
if [ -e "${ROOT}/rootfs/etc/aginx/AGENTS.md" ] || [ -e "${ROOT}/rootfs/etc/aginx/MEMORY.md" ] \
   || [ -d "${ROOT}/rootfs/etc/aginx/knowledge" ]; then
  echo "PLATFORM-ROOT: refuse personality under rootfs/etc/aginx (belongs in /home)" >&2
  exit 1
fi
# Machine archive must not live under open-source home seed.
HOME_SEED="${ROOT}/../seed"
if [ -f "${HOME_SEED}/device.toml" ] || [ -f "${HOME_SEED}/etc/aginx/device.toml" ]; then
  echo "PLATFORM-ROOT: refuse device.toml under seed/ (belongs in devices/ → /etc/aginx)" >&2
  exit 1
fi
# Recipe etc/aginx is the platform-root shape (groups/secret/svc/env); device.toml is bake-injected.
test -d "${ROOT}/rootfs/etc/aginx" \
  || { echo "PLATFORM-ROOT: missing rootfs/etc/aginx recipe dir" >&2; exit 1; }

# ---- 3d. DECOUPLED-PACK gate (pack-platform.sh + pack-device.sh, D14) -------
# External porters pack devices without compiling Rust or touching `.local/`.
echo "==> DECOUPLED-PACK gate (pack-platform / pack-device / ride-init)"
PP="${ROOT}/scripts/pack-platform.sh"
PD="${ROOT}/scripts/pack-device.sh"
PR="${ROOT}/scripts/pack-redfin-zip.sh"
PM="${ROOT}/scripts/pack-pmos-image.sh"
RI="${ROOT}/devices/_template/boot/ride-init"
test -x "${PP}" && test -x "${PD}" && test -x "${PR}" && test -x "${PM}" && test -x "${RI}" \
  || { echo "DECOUPLED-PACK: pack-platform.sh, pack-device.sh, pack-redfin-zip.sh, pack-pmos-image.sh, and _template/boot/ride-init must exist and be executable" >&2; exit 1; }
bash -n "${PP}" || { echo "DECOUPLED-PACK: syntax error in pack-platform.sh" >&2; exit 1; }
bash -n "${PD}" || { echo "DECOUPLED-PACK: syntax error in pack-device.sh" >&2; exit 1; }
bash -n "${PR}" || { echo "DECOUPLED-PACK: syntax error in pack-redfin-zip.sh" >&2; exit 1; }
bash -n "${PM}" || { echo "DECOUPLED-PACK: syntax error in pack-pmos-image.sh" >&2; exit 1; }
sh -n "${RI}"   || { echo "DECOUPLED-PACK: syntax error in _template/boot/ride-init" >&2; exit 1; }
grep -q 'rm -f "${TREE}/etc/aginx/device.toml"' "${PP}" \
  || { echo "DECOUPLED-PACK: pack-platform.sh must strip device.toml (D14)" >&2; exit 1; }
grep -q 'platform\.json' "${PP}" \
  || { echo "DECOUPLED-PACK: pack-platform.sh must emit /etc/aginx/platform.json" >&2; exit 1; }
grep -q 'baize-hwcheck' "${PD}" \
  || { echo "DECOUPLED-PACK: pack-device.sh must invoke baize-hwcheck" >&2; exit 1; }
grep -q 'platform bundle must not pre-contain /etc/aginx/device.toml' "${PD}" \
  || { echo "DECOUPLED-PACK: pack-device.sh must reject D14-violating platform bundles" >&2; exit 1; }

# ---- 3e. PRIVACY-SEED & LICENSE gate (zero personal leaks + Apache-2.0 consistency) ----
echo "==> PRIVACY-SEED & LICENSE gate"
BAD_PRIV="$(grep -rnE --exclude=check.sh --exclude=pack-redfin-zip.sh --exclude-dir=target --exclude-dir=out --exclude-dir=bin \
  'taishigong|duanju|shenhua|bencao|qujiu|86quan|太史公|刀环|白泽神话库|本草研究|短剧产线|/Users/sophiehe|wxc8fbad41f075853c' \
  "${ROOT}/../seed" "${ROOT}/crates" "${ROOT}/scripts" "${ROOT}/devices" "${ROOT}/rootfs" \
  "${ROOT}/benchmarks" "${ROOT}/../apps" "${ROOT}/../bin" \
  "${ROOT}/../INSTALL.md" "${ROOT}/../README.md" "${ROOT}/../PORTING.md" \
  "${ROOT}/../skills" "${ROOT}/../manual" 2>/dev/null || true)"
if [ -n "${BAD_PRIV}" ]; then
  echo "PRIVACY-SEED: personal project/path/AppID references must NOT live in open-source tree:" >&2
  echo "${BAD_PRIV}" >&2
  exit 1
fi
grep -q '^license = "Apache-2.0"' "${ROOT}/Cargo.toml" \
  || { echo "LICENSE: system/Cargo.toml workspace.package.license must be Apache-2.0 (matching root LICENSE)" >&2; exit 1; }

# ---- 3g. AGENT-INSTALL gate (INSTALL.md + install-baize skill + zero dead refs) ----
echo "==> AGENT-INSTALL gate (INSTALL.md + skills/install-baize/SKILL.md + manual/01-install.md)"
for f in "${ROOT}/../INSTALL.md" "${ROOT}/../skills/install-baize/SKILL.md" "${ROOT}/../manual/01-install.md"; do
  test -s "${f}" || { echo "AGENT-INSTALL: missing or empty ${f}" >&2; exit 1; }
done
BAD_OLD_INST="$(grep -rnE 'v0\.0\.1|v0\.0\.2|build-rootfs\.sh|AGINXBRAIN_API_KEY' \
  "${ROOT}/../INSTALL.md" "${ROOT}/../skills/install-baize/SKILL.md" "${ROOT}/../manual/01-install.md" 2>/dev/null || true)"
if [ -n "${BAD_OLD_INST}" ]; then
  echo "AGENT-INSTALL: stale deleted release/script references found in install docs:" >&2
  echo "${BAD_OLD_INST}" >&2
  exit 1
fi

# ---- 3f. APP-SPEC gate (baize.app.v1 standard + bin/baize-app + app_exec) ---
echo "==> APP-SPEC gate (baize.app.v1 + bin/baize-app + hybrid app_exec)"
test -f "${ROOT}/../APP-SPEC.md" \
  || { echo "APP-SPEC: missing APP-SPEC.md at repo root" >&2; exit 1; }
test -x "${ROOT}/../bin/baize-app" \
  || { echo "APP-SPEC: bin/baize-app must exist and be executable" >&2; exit 1; }
sh -n "${ROOT}/../bin/baize-app" \
  || { echo "APP-SPEC: syntax error in bin/baize-app" >&2; exit 1; }
sh -n "${ROOT}/../bin/baize" \
  || { echo "APP-SPEC: syntax error in bin/baize" >&2; exit 1; }
grep -q 'pub fn app_exec_jailed' "${ROOT}/crates/term/src/apps_host.rs" \
  || { echo "APP-SPEC: missing app_exec_jailed contract in apps_host.rs" >&2; exit 1; }
grep -q '"app_exec"' "${ROOT}/crates/term/src/diting_rpc.rs" \
  || { echo "APP-SPEC: missing app_exec RPC wiring in diting_rpc.rs" >&2; exit 1; }
test -f "${ROOT}/../seed/ui/apps/store/index.html" \
  || { echo "APP-SPEC: missing built-in seed/ui/apps/store/index.html" >&2; exit 1; }
test -f "${ROOT}/../seed/ui/apps/sms/index.html" \
  || { echo "APP-SPEC: missing built-in seed/ui/apps/sms/index.html" >&2; exit 1; }
test -f "${ROOT}/../seed/ui/apps/sms/app.json" \
  || { echo "APP-SPEC: missing built-in seed/ui/apps/sms/app.json" >&2; exit 1; }
test -f "${ROOT}/../seed/ui/apps/phone/index.html" \
  || { echo "APP-SPEC: missing built-in seed/ui/apps/phone/index.html" >&2; exit 1; }
test -f "${ROOT}/../seed/ui/apps/phone/app.json" \
  || { echo "APP-SPEC: missing built-in seed/ui/apps/phone/app.json" >&2; exit 1; }
grep -q 'data-dock-id="phone"' "${ROOT}/../seed/ui/home/index.html" \
  && grep -q 'data-dock-id="sms"' "${ROOT}/../seed/ui/home/index.html" \
  && grep -q 'data-dock-id="jianmu"' "${ROOT}/../seed/ui/home/index.html" \
  && grep -q 'data-dock-id="mail"' "${ROOT}/../seed/ui/home/index.html" \
  || { echo "APP-SPEC: home dock must pin phone/sms/jianmu/mail" >&2; exit 1; }
grep -q 'fn rpc_sms' "${ROOT}/crates/term/src/diting_rpc.rs" \
  || { echo "APP-SPEC: missing rpc_sms dispatch in diting_rpc.rs" >&2; exit 1; }
grep -q 'pub fn dispatch_sms_forward_rules_with' "${ROOT}/crates/term/src/cellular_sms.rs" \
  || { echo "APP-SPEC: missing SMS auto-forward rule engine in cellular_sms.rs" >&2; exit 1; }
grep -q 'pub const GUEST_PROXY_AGENT' "${ROOT}/crates/common/src/jianmu/mod.rs" \
  && grep -q 'pub fn is_owner_weixin_uid' "${ROOT}/crates/common/src/jianmu/mod.rs" \
  && grep -q 'pub fn is_guest_sandbox' "${ROOT}/crates/agent/src/workspace.rs" \
  && grep -q 'pub fn resolve_reply_execution_policy' "${ROOT}/crates/common/src/jianmu/policy.rs" \
  && grep -q 'resolve_reply_execution_policy' "${ROOT}/crates/channels/src/daemon.rs" \
  && grep -q 'resolve_reply_execution_policy' "${ROOT}/crates/dy/src/dm.rs" \
  || { echo "ISOLATION-SPEC: missing kernel-level guest_proxy / owner-binding isolation anchors" >&2; exit 1; }
grep -q 'DEFAULT_JIANMU_SOCKET' "${ROOT}/crates/common/src/jianmu/bus.rs" \
  && grep -q 'spawn_bus_and_merchant_poller' "${ROOT}/crates/channels/src/daemon.rs" \
  || { echo "JIANMU-BUS: missing Stage 2 single-writer bus anchors" >&2; exit 1; }
test -f "${ROOT}/../ACP.md" \
  && grep -q 'pub fn load_tls_acceptor' "${ROOT}/crates/gateway/src/server/tcp.rs" \
  && grep -q 'handle_describe_agent' "${ROOT}/crates/gateway/src/acp/handler.rs" \
  && grep -q 'auto_approve_agents' "${ROOT}/crates/gateway/src/config/mod.rs" \
  && grep -q '"aginx-gateway"' "${ROOT}/scripts/pack-platform.sh" \
  || { echo "ACP-GATEWAY: missing monorepo aginx-gateway / ACP v1.1 merchant anchors" >&2; exit 1; }
grep -q 'pub fn store_install' "${ROOT}/crates/term/src/store_host.rs" \
  || { echo "APP-SPEC: missing store_install in store_host.rs" >&2; exit 1; }
grep -q 'rpc_store' "${ROOT}/crates/term/src/diting_rpc.rs" \
  || { echo "APP-SPEC: missing rpc_store dispatch in diting_rpc.rs" >&2; exit 1; }
bash -n "${ROOT}/scripts/publish-duphub-app.sh" \
  || { echo "APP-SPEC: syntax error in publish-duphub-app.sh" >&2; exit 1; }

# ---- 4. registry lint (CLI file-is-registry + aginx: metadata) -------------
# Faces live in rootfs/usr/bin (scripts + .aginxmd sidecars). Host gate
# plants non-shebang stubs beside sidecars so read_strict uses metadata
# the same way on-device ELF + .aginxmd does. (Repo once had shims/; that
# tree is gone — do not resurrect an empty parallel registry.)
cargo build -p aginx-router --release >/dev/null
SCRATCH="$(mktemp -d)"
trap 'rm -rf "${SCRATCH}"' EXIT

mkdir -p "${SCRATCH}/usr/bin" "${SCRATCH}/home"
cp -R "${ROOT}/rootfs/usr/bin/." "${SCRATCH}/usr/bin/"
for md in "${SCRATCH}"/usr/bin/*.aginxmd; do
  [ -f "${md}" ] || continue
  base="${md%.aginxmd}"
  if [ ! -e "${base}" ]; then
    printf 'ELFSTUB' > "${base}"
    chmod 755 "${base}"
  fi
done
chmod 755 "${SCRATCH}"/usr/bin/aginx-* 2>/dev/null || true

echo "==> CLI-ROUTER gate (file route + aginx: metadata)"
# Contract anchors (omacom borrow): router is file-is-registry; --check is lint.
grep -q 'file-is-registry' "${ROOT}/crates/router/src/main.rs" \
  || { echo "CLI-ROUTER: main.rs missing file-is-registry contract note" >&2; exit 1; }
grep -q 'aginx:summary' "${ROOT}/crates/router/src/meta.rs" \
  || { echo "CLI-ROUTER: meta.rs missing summary key" >&2; exit 1; }
grep -q '"--check"' "${ROOT}/crates/router/src/main.rs" \
  || { echo "CLI-ROUTER: commands --check missing" >&2; exit 1; }

echo "==> aginx commands --check (rootfs/usr/bin faces)"
AGINX_CMD_PATH="${SCRATCH}/usr/bin" \
AGINX_HOME="${SCRATCH}/home" \
AGINX_GROUPS_DESC="${ROOT}/rootfs/etc/aginx/groups.desc" \
  "${ROOT}/target/release/aginx" commands --check \
  || { echo "aginx commands --check failed — fix rootfs/usr/bin faces" >&2; exit 1; }

# Plumbing must stay callable but off the default menu (omacom hidden pattern).
export AGINX_CMD_PATH="${SCRATCH}/usr/bin"
export AGINX_HOME="${SCRATCH}/home"
export AGINX_GROUPS_DESC="${ROOT}/rootfs/etc/aginx/groups.desc"
MENU="$("${ROOT}/target/release/aginx" commands)"
for plumbing in boot-ok done download log-trim panel-off; do
  echo "${MENU}" | grep -E "^  ${plumbing}[[:space:]]" >/dev/null \
    && { echo "CLI-ROUTER: plumbing '${plumbing}' must be aginx:hidden=true (still in menu)" >&2; exit 1; }
done

echo "check: all green"
