#!/usr/bin/env bash
# Pack Pixel 5 (redfin) M0 Android-Container Kernel (4.19 + PID_NS/IPC_NS/USER_NS/binderfs/overlayfs)
# into a signed A/B OTA bundle (boot + vendor_boot ONLY — never touches userdata /home or rootfs)
# PLUS a version-keyed module tarball for /var/lib/baize-kernel/<uname -r>/modules/.
#
# Usage:
#   ./system/devices/redfin/boot/pack-m0-container-kernel.sh <artifact_dir> [out_dir]
#
# Inputs:
#   <artifact_dir>  Downloaded GitHub Actions artifact `redfin-container-kernel-4.19`
#                   containing Image.lz4, modules.tar.gz, kernel.config, vermagic.txt, SHA256SUMS
#   system/.local/device/redfin/stock/stock-boot.img
#   system/.local/device/redfin/m0-kernel/base/live-vendor_boot_b.img (exact live Baize vendor_boot)
#   system/.local/boot-tools/{unpack_bootimg.py,mkbootimg.py}
#   system/.local/keys/aginx.key
set -euo pipefail

REPO="$(cd "$(dirname "$0")/../../.." && pwd)"
ARTIFACT_DIR="${1:-${REPO}/.local/device/redfin/m0-kernel/artifact}"
OUT_DIR="${2:-${REPO}/.local/device/redfin/m0-kernel/ota}"
mkdir -p "${OUT_DIR}"
ARTIFACT_DIR="$(cd "${ARTIFACT_DIR}" && pwd)"
OUT_DIR="$(cd "${OUT_DIR}" && pwd)"
BASE_DIR="${REPO}/.local/device/redfin/m0-kernel/base"
TOOLS="${REPO}/.local/boot-tools"
STOCK_BOOT="${REPO}/.local/device/redfin/stock/stock-boot.img"
LIVE_VB="${BASE_DIR}/live-vendor_boot_b.img"
KEY="${REPO}/.local/keys/aginx.key"
PUB="${REPO}/.local/keys/aginx.pub"

for req in "${ARTIFACT_DIR}/Image.lz4" "${ARTIFACT_DIR}/modules.tar.gz" "${ARTIFACT_DIR}/kernel.config" "${ARTIFACT_DIR}/vermagic.txt" "${STOCK_BOOT}" "${LIVE_VB}" "${TOOLS}/mkbootimg.py" "${KEY}"; do
  test -f "${req}" || { echo "FATAL: missing required input: ${req}" >&2; exit 1; }
done

echo "==> [1/6] Verifying artifact checksums and container kernel symbols"
(cd "${ARTIFACT_DIR}" && shasum -a 256 -c SHA256SUMS)
for sym in CONFIG_PID_NS CONFIG_IPC_NS CONFIG_USER_NS CONFIG_UTS_NS CONFIG_NET_NS CONFIG_ANDROID_BINDERFS CONFIG_OVERLAY_FS CONFIG_CGROUP_FREEZER CONFIG_CGROUP_PIDS; do
  grep -q "^${sym}=y$" "${ARTIFACT_DIR}/kernel.config" || {
    echo "FATAL: ${sym}=y missing in kernel.config" >&2
    exit 1
  }
done

KREL="$(awk '/^vermagic:/ {print $2; exit}' "${ARTIFACT_DIR}/vermagic.txt")"
test -n "${KREL}" || { echo "FATAL: could not parse kernel release from vermagic.txt" >&2; exit 1; }
echo "    kernel release: ${KREL}"

WORK="$(mktemp -d)"
trap 'rm -rf "${WORK}"' EXIT

mkdir -p "${WORK}/mods" "${WORK}/boot_unp" "${WORK}/vb_unp" "${WORK}/vb_root" "${OUT_DIR}"
tar -xzf "${ARTIFACT_DIR}/modules.tar.gz" -C "${WORK}/mods"
MOD_TOTAL="$(find "${WORK}/mods" -maxdepth 1 -name '*.ko' | wc -l | tr -d ' ')"
echo "    extracted ${MOD_TOTAL} .ko modules from artifact"

echo "==> [2/6] Deriving cdsp-cdsp-loader.ko & modem-npucc-loader.ko from fresh M0 cdsp-loader.ko"
if [ -f "${WORK}/mods/cdsp-loader.ko" ]; then
  python3 - "${WORK}/mods/cdsp-loader.ko" "${WORK}/mods/cdsp-cdsp-loader.ko" "${WORK}/mods/modem-npucc-loader.ko" <<'PYEOF'
import struct, sys

src_path, cdsp_out, modem_out = sys.argv[1:4]
orig = open(src_path, 'rb').read()

# 1) cdsp-cdsp-loader.ko: pure rename-only variant (same-length strings, untouched code & DT compatible)
d = bytearray(orig)
for old, new in [
    (b'\x00boot_cdsp\x00', b'\x00cdsp4boot\x00'),
    (b'\x00cdsp-loader\x00', b'\x00aginx-cdsp4\x00'),
]:
    idx = d.find(old)
    assert idx != -1, f'missing standalone {old!r} in cdsp-loader.ko'
    d[idx:idx+len(old)] = new
assert b'qcom,cdsp-loader\x00' in d, 'DT compatible qcom,cdsp-loader must stay intact'
cnt = bytes(d).count(b'cdsp_loader')
assert cnt >= 1, 'missing cdsp_loader string'
d = bytearray(bytes(d).replace(b'cdsp_loader', b'cdsp4loader'))
open(cdsp_out, 'wb').write(d)
print(f"    built cdsp-cdsp-loader.ko (renamed {cnt} occurrences of cdsp_loader, kept qcom,cdsp-loader intact)")

# 2) modem-npucc-loader.ko: retarget cdsp->modem + compatible->qcom,lito-npucc + prop->compatible
#    Note: we replace "cdsp\x00" (5B) with "modem\x00" (6B) ONLY if followed by padding/safe strtab byte,
#    OR find the exact `qcom,cdsp-loader` compatible slot and `qcom,proc-img-to-load` property slot.
m = bytearray(orig)
def replace_padded_cstr(buf, old, new):
    # Find NUL-terminated `old` followed by enough NUL padding (or exact fit)
    pos = 0
    while True:
        idx = buf.find(old, pos)
        if idx == -1:
            return False
        # check space including trailing NULs
        end = idx + len(old)
        while end < len(buf) and buf[end] == 0:
            end += 1
        avail = end - idx
        if avail >= len(new):
            buf[idx:idx+len(new)] = new
            for j in range(idx + len(new), idx + len(old)):
                buf[j] = 0
            return True
        pos = idx + 1

ok_prop = replace_padded_cstr(m, b'qcom,proc-img-to-load\x00', b'compatible\x00')
ok_compat = replace_padded_cstr(m, b'qcom,cdsp-loader\x00', b'qcom,lito-npucc\x00')
# Replace exact `"cdsp\x00"` in .rodata.str1.1: note in aarch64 clang output, `"cdsp\0"` may be
# immediately followed by another string; instead check for `"cdsp\0"` in rodata.
# Actually for modem-npucc-loader, `of_property_read_string(np, "compatible", &img_name)` returns
# `"qcom,lito-npucc"` so `strcmp(img_name, "cdsp")` is non-zero unless we nop the cbnz AND pass "modem".
# Find the single `cbnz w0, ...` right after `bl strcmp`? Safer: inspect via ELF/objdump if needed.
print(f"    modem-npucc precheck: prop={ok_prop} compat={ok_compat}")
# Only emit modem-npucc-loader.ko if we locate the exact cbnz after strcmp cleanly via llvm-objdump/objdump.
import shutil, subprocess, re
objdump = None
for cand in [
    shutil.which("llvm-objdump"),
    os.path.join(os.environ.get("ANDROID_NDK_HOME", ""), "toolchains/llvm/prebuilt/darwin-x86_64/bin/llvm-objdump") if os.environ.get("ANDROID_NDK_HOME") else None,
    os.path.join(os.environ.get("ANDROID_NDK_HOME", ""), "toolchains/llvm/prebuilt/linux-x86_64/bin/llvm-objdump") if os.environ.get("ANDROID_NDK_HOME") else None,
]:
    if cand and (shutil.which(cand) or os.path.exists(cand)):
        objdump = cand
        break
if ok_prop and ok_compat and objdump:
    # Locate .text section file offset in ELF64 LE
    e_shoff = struct.unpack_from('<Q', orig, 40)[0]
    e_shentsize, e_shnum, e_shstrndx = struct.unpack_from('<HHH', orig, 58)
    shstr_hdr = e_shoff + e_shstrndx * e_shentsize
    shstr_off = struct.unpack_from('<Q', orig, shstr_hdr + 24)[0]
    shstr_sz = struct.unpack_from('<Q', orig, shstr_hdr + 32)[0]
    shstr = orig[shstr_off:shstr_off+shstr_sz]
    sections = {}
    for i in range(e_shnum):
        hdr = e_shoff + i * e_shentsize
        sh_name = struct.unpack_from('<I', orig, hdr)[0]
        sh_off, sh_sz = struct.unpack_from('<QQ', orig, hdr + 24)
        name = shstr[sh_name:shstr.find(b'\x00', sh_name)].decode('ascii', 'ignore')
        sections[name] = (sh_off, sh_sz)
    # Disassemble .text with relocations to locate `strcmp` call followed by `cbnz w0`
    dis = subprocess.check_output([objdump, "-d", "-r", src_path], text=True, errors="ignore")
    lines = dis.splitlines()
    cbnz_vaddr = None
    for idx, ln in enumerate(lines):
        if 'strcmp' in ln:
            for nxt in lines[idx+1:idx+6]:
                mm = re.match(r'\s*([0-9a-f]+):\s+([0-9a-f]{8})\s+cbnz\s+w0,', nxt)
                if mm:
                    cbnz_vaddr = int(mm.group(1), 16)
                    break
            if cbnz_vaddr is not None:
                break
    # Find standalone "\0cdsp\0" inside .rodata* sections (never matching tail of "boot_cdsp\0")
    cdsp_off = None
    for sname, (soff, ssz) in sections.items():
        if sname.startswith('.rodata'):
            sub = orig[soff:soff+ssz]
            p = sub.find(b'\x00cdsp\x00')
            if p != -1:
                cdsp_off = soff + p + 1
                break
    if cbnz_vaddr is not None and cdsp_off is not None and '.text' in sections:
        text_off = sections['.text'][0]
        file_cbnz = text_off + cbnz_vaddr
        # Verify cbnz opcode bits (0x35......) before NOPing
        insn = struct.unpack_from('<I', m, file_cbnz)[0]
        assert (insn >> 24) == 0x35, f"expected cbnz at {hex(file_cbnz)}, got {hex(insn)}"
        struct.pack_into('<I', m, file_cbnz, 0xd503201f) # NOP
        # Replace "cdsp\0" + 1 byte with "modem\0" (same technique as build-radio-blobs.sh)
        m[cdsp_off:cdsp_off+6] = b'modem\x00'
        assert b'\x00boot_cdsp\x00' in m, 'boot_cdsp sysfs name must remain intact in modem-npucc-loader.ko'
        assert b'qcom,lito-npucc\x00' in m, 'qcom,lito-npucc compatible missing'
        open(modem_out, 'wb').write(m)
        print(f"    built modem-npucc-loader.ko (cbnz@{hex(file_cbnz)} -> nop, cdsp@{hex(cdsp_off)} -> modem)")
    else:
        print(f"    WARN: skipped modem-npucc-loader.ko (cbnz={cbnz_vaddr}, cdsp_off={cdsp_off})")
else:
    print("    WARN: skipped modem-npucc-loader.ko (missing objdump or strings)")
PYEOF
fi

echo "==> [3/6] Repacking boot-m0.img (M0 Image.lz4 + stock boot ramdisk)"
python3 "${TOOLS}/unpack_bootimg.py" --boot_img "${STOCK_BOOT}" --out "${WORK}/boot_unp" --format=info >/dev/null
python3 "${TOOLS}/mkbootimg.py" \
  --header_version 3 \
  --os_version 14.0.0 \
  --os_patch_level 2023-11 \
  --kernel "${ARTIFACT_DIR}/Image.lz4" \
  --ramdisk "${WORK}/boot_unp/ramdisk" \
  --cmdline "" \
  -o "${OUT_DIR}/boot-m0.img"
ls -lh "${OUT_DIR}/boot-m0.img"

echo "==> [4/6] Repacking vendor_boot-m0.img (live vendor_boot_b + matching M0 .ko modules)"
python3 "${TOOLS}/unpack_bootimg.py" --boot_img "${LIVE_VB}" --out "${WORK}/vb_unp" --format=info >"${WORK}/vb_unp/info.txt"
lz4 -dc "${WORK}/vb_unp/vendor_ramdisk" | (cd "${WORK}/vb_root" && cpio -idm 2>/dev/null)

# Replace every .ko in vendor_ramdisk/lib/modules with our freshly built M0 .ko
REPLACED=0
MISSING_KO=""
for f in "${WORK}/vb_root/lib/modules"/*.ko; do
  bn="$(basename "$f")"
  if [ -f "${WORK}/mods/${bn}" ]; then
    cp -f "${WORK}/mods/${bn}" "$f"
    REPLACED=$((REPLACED + 1))
  else
    MISSING_KO="${MISSING_KO} ${bn}"
  fi
done
echo "    vendor_ramdisk modules replaced: ${REPLACED}"
if [ -n "${MISSING_KO}" ]; then
  echo "    WARN: vendor_ramdisk modules not found in artifact:${MISSING_KO}"
fi

# HARD GATE: ensure every transitive dependency of /aginxos/modules.usb (e.g. msm_bus_dbg_rpmh.ko
# added by non-LTO M0 msm_bus_rpmh.ko) is copied into vendor_ramdisk/lib/modules, topologically
# injected into /aginxos/modules.usb, AND 100% satisfied before load!
python3 - "${WORK}/mods" "${WORK}/vb_root/lib/modules" "${WORK}/vb_root/aginxos/modules.usb" <<'PYEOF'
import os, shutil, sys

mods_dir, ramdisk_mods, usb_list_path = sys.argv[1:4]

def get_deps(path):
    d = open(path, "rb").read()
    idx = d.find(b"depends=")
    if idx == -1:
        return []
    end = d.find(b"\x00", idx)
    val = d[idx+8:end].decode("ascii", "ignore").strip()
    return [x for x in val.split(",") if x]

# Map normalized module name -> .ko filename in mods_dir
by_norm = {}
for fn in os.listdir(mods_dir):
    if fn.endswith(".ko"):
        by_norm[os.path.splitext(fn)[0].replace("-", "_")] = fn

raw_lines = open(usb_list_path).read().splitlines()
out_lines = []
loaded = set()
injected = []

def ensure_dep(norm_name):
    if norm_name in loaded:
        return
    ko = by_norm.get(norm_name)
    if not ko:
        raise SystemExit(f"FATAL: missing dependency module {norm_name} in M0 artifact")
    src = os.path.join(mods_dir, ko)
    for sub in get_deps(src):
        ensure_dep(sub.replace("-", "_"))
    dst = os.path.join(ramdisk_mods, ko)
    shutil.copy2(src, dst)
    out_lines.append(ko)
    loaded.add(norm_name)
    injected.append(ko)

for line in raw_lines:
    s = line.strip()
    if not s or s.startswith("#"):
        out_lines.append(line)
        continue
    norm = os.path.splitext(s)[0].replace("-", "_")
    src = os.path.join(mods_dir, s)
    if not os.path.exists(src):
        raise SystemExit(f"FATAL: critical modules.usb entry missing from M0 artifact: {s}")
    for dep in get_deps(src):
        dnorm = dep.replace("-", "_")
        if dnorm not in loaded:
            ensure_dep(dnorm)
    shutil.copy2(src, os.path.join(ramdisk_mods, s))
    out_lines.append(s)
    loaded.add(norm)

open(usb_list_path, "w").write("\n".join(out_lines) + "\n")
print(f"    modules.usb topological gate PASS (injected extra deps: {injected})")

# Also verify UFS chain dependencies against loaded + UFS modules
for ufs_ko in [
    "phy-qcom-ufs.ko",
    "phy-qcom-ufs-qmp-v4.ko",
    "phy-qcom-ufs-qmp-v4-lito.ko",
    "ufshcd-core.ko",
    "ufshcd-pltfrm.ko",
    "ufs_qcom.ko",
]:
    src = os.path.join(mods_dir, ufs_ko)
    if not os.path.exists(src):
        raise SystemExit(f"FATAL: critical UFS module missing from M0 artifact: {ufs_ko}")
    unmet = [d for d in get_deps(src) if d.replace("-", "_") not in loaded]
    if unmet:
        raise SystemExit(f"FATAL: UFS module {ufs_ko} has unmet deps: {unmet}")
    loaded.add(os.path.splitext(ufs_ko)[0].replace("-", "_"))
print("    verified 100% of USB + UFS early-boot modules & transitive deps")
PYEOF

(
  cd "${WORK}/vb_root"
  find . -print0 | cpio --null --create --format=newc 2>/dev/null | lz4 -l -12 >"${WORK}/vendor_ramdisk-m0.lz4"
)

VCMD="$(python3 - "${WORK}/vb_unp/info.txt" <<'PY'
import sys
for line in open(sys.argv[1]):
    if "command line" in line.lower() and ":" in line:
        print(line.split(":", 1)[1].strip())
        break
PY
)"
test -n "${VCMD}" || { echo "FATAL: empty vendor_cmdline" >&2; exit 1; }

python3 "${TOOLS}/mkbootimg.py" \
  --header_version 3 \
  --pagesize 4096 \
  --base 0x00000000 \
  --kernel_offset 0x00008000 \
  --ramdisk_offset 0x01000000 \
  --tags_offset 0x00000100 \
  --dtb "${WORK}/vb_unp/dtb" \
  --dtb_offset 0x01f00000 \
  --vendor_cmdline "${VCMD}" \
  --vendor_ramdisk "${WORK}/vendor_ramdisk-m0.lz4" \
  --vendor_boot "${OUT_DIR}/vendor_boot-m0.img"
ls -lh "${OUT_DIR}/vendor_boot-m0.img"

echo "==> [5/6] Packing device-side module overlay tarball for /var/lib/baize-kernel/${KREL}/modules"
(cd "${WORK}/mods" && tar -czf "${OUT_DIR}/baize-kernel-modules.tar.gz" .)
printf '%s\n' "${KREL}" > "${OUT_DIR}/kernel-release.txt"
ls -lh "${OUT_DIR}/baize-kernel-modules.tar.gz"

echo "==> [6/6] Generating & signing A/B OTA manifest (on-device paths under /var/tmp/m0-ota/)"
BOOT_SHA="$(shasum -a 256 "${OUT_DIR}/boot-m0.img" | awk '{print $1}')"
BOOT_SZ="$(stat -f%z "${OUT_DIR}/boot-m0.img")"
VB_SHA="$(shasum -a 256 "${OUT_DIR}/vendor_boot-m0.img" | awk '{print $1}')"
VB_SZ="$(stat -f%z "${OUT_DIR}/vendor_boot-m0.img")"
VER="redfin-m0-container-${KREL}"

cat > "${OUT_DIR}/manifest.json" <<EOF
{"version": "${VER}", "device": "redfin", "boot": {"url": "/var/tmp/m0-ota/boot-m0.img", "sha256": "${BOOT_SHA}", "size": ${BOOT_SZ}}, "vendor_boot": {"url": "/var/tmp/m0-ota/vendor_boot-m0.img", "sha256": "${VB_SHA}", "size": ${VB_SZ}}}
EOF

(cd "${REPO}" && cargo run -q -p aginx-sign -- sign "${KEY}" "${OUT_DIR}/manifest.json")
(cd "${REPO}" && cargo run -q -p aginx-sign -- verify "${PUB}" "${OUT_DIR}/manifest.json")

echo "==> DONE: M0 OTA bundle ready in ${OUT_DIR}"
ls -lh "${OUT_DIR}"
