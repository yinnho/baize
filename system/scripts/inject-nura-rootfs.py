#!/usr/bin/env python3
"""inject-nura-rootfs.py — Zero-root, cross-platform (macOS + Linux) offline
injector for official Nura / postmarketOS prebuilt phone images.

Takes an official Nura `nura-rootfs.img` (Android sparse OR raw GPT/MBR disk
image) + `baize-overlay.tar.gz` + `baize-host-entry`, and uses `debugfs -w` +
`e2fsck` (from e2fsprogs, no sudo/loopback mount required) to:
  1. Unsparse the image and locate the ext4 `pmOS_root` partition (4K UFS or 512B eMMC).
  2. Inject the entire `/baize` userland tree + `/baize/usr/libexec/baize-host-entry`
     + initial `/baize/home` seed directly into `pmOS_root`.
  3. Preserve Nura's native systemd (or OpenRC) PID 1 hardware stack (`rmtfs`,
     `tqftpserv`, `hexagonrpcd`, `q6voiced`, `NetworkManager`, `ModemManager`,
     `qbootctl`, `unudhcpd@usb0`, `sshd`), mask stock GUI (`display-manager` /
     `tinydm` / `phosh` / `greetd` / `gdm` / `sddm`), and enable `baize.service`.
  4. Enable USB SSH recovery (`sshd.service`), unlock `root:*` (pubkey-only;
     password login remains disabled), and install optional host SSH pubkey into
     `/root/.ssh/authorized_keys` and `/home/user/.ssh/authorized_keys`.
  5. Verify ext4 integrity via `e2fsck -f -y`, splice back, and re-encode as a
     compact Android sparse image ready for single-step `fastboot flash userdata`.
"""

import argparse
import os
import shutil
import stat
import struct
import subprocess
import sys
import tarfile
import tempfile
from pathlib import Path

SPARSE_MAGIC = 0xED26FF3A
CHUNK_RAW = 0xCAC1
CHUNK_FILL = 0xCAC2
CHUNK_DONT_CARE = 0xCAC3

SYSTEMD_BAIZE_SERVICE = """[Unit]
Description=Baize Agent-Native Personal OS (Phone/Terminal Shell)
After=local-fs.target systemd-udev-settle.service network.target rmtfs.service tqftpserv.service
Wants=network.target
Conflicts=getty@tty1.service display-manager.service tinydm.service

[Service]
Type=simple
ExecStart=/baize/usr/libexec/baize-host-entry
Restart=always
RestartSec=2s
TTYPath=/dev/tty1
TTYReset=yes
TTYVHangup=yes
StandardOutput=journal
StandardError=journal

[Install]
WantedBy=multi-user.target
"""

OPENRC_BAIZE_INIT = """#!/sbin/openrc-run
description="Baize Agent-Native Personal OS"
command="/baize/usr/libexec/baize-host-entry"
command_background="yes"
pidfile="/run/baize-host-entry.pid"

depend() {
    need localmount
    after net udev rmtfs
}
"""

SSHD_BAIZE_CONF = """# Enabled by baize pack-pmos-image.sh for USB recovery & baize-hwcheck
PermitRootLogin prohibit-password
PubkeyAuthentication yes
"""


def find_e2fs_tool(name: str) -> str:
    candidates = [
        shutil.which(name),
        f"/opt/homebrew/opt/e2fsprogs/sbin/{name}",
        f"/opt/homebrew/sbin/{name}",
        f"/usr/local/opt/e2fsprogs/sbin/{name}",
        f"/usr/local/sbin/{name}",
        f"/sbin/{name}",
        f"/usr/sbin/{name}",
    ]
    for c in candidates:
        if c and os.path.isfile(c) and os.access(c, os.X_OK):
            return c
    raise RuntimeError(
        f"Missing required tool '{name}' from e2fsprogs "
        "(macOS: `brew install e2fsprogs`; Linux: `sudo apt install e2fsprogs`)"
    )


def unsparse_if_needed(src_path: Path, raw_path: Path) -> tuple[bool, int]:
    """Return (was_sparse, sparse_blk_sz)."""
    with open(src_path, "rb") as src:
        hdr = src.read(28)
        if len(hdr) < 28:
            raise RuntimeError(f"Image too small: {src_path}")
        magic, maj, min_, fhdr, chdr, blksz, tblks, tchunks, _ = struct.unpack("<IHHHHIIII", hdr)
        if magic != SPARSE_MAGIC:
            shutil.copyfile(src_path, raw_path)
            return False, 4096

        src.seek(fhdr)
        with open(raw_path, "wb") as dst:
            for _ in range(tchunks):
                ctype, _, cblks, csz = struct.unpack("<HHII", src.read(12))
                if chdr > 12:
                    src.seek(chdr - 12, 1)
                data_sz = csz - chdr
                if ctype == CHUNK_RAW:
                    rem = data_sz
                    while rem > 0:
                        buf = src.read(min(rem, 4 * 1024 * 1024))
                        if not buf:
                            raise RuntimeError("Unexpected EOF inside sparse RAW chunk")
                        dst.write(buf)
                        rem -= len(buf)
                elif ctype == CHUNK_FILL:
                    pat = src.read(4)
                    if pat == b"\x00\x00\x00\x00":
                        dst.seek(cblks * blksz, 1)
                    else:
                        block = pat * (blksz // 4)
                        for _ in range(cblks):
                            dst.write(block)
                elif ctype == CHUNK_DONT_CARE:
                    dst.seek(cblks * blksz, 1)
                else:
                    src.seek(data_sz, 1)
            dst.truncate(tblks * blksz)
        return True, blksz


def encode_sparse(raw_path: Path, sparse_path: Path, blksz: int = 4096) -> None:
    """Encode raw disk image to Android sparse image, coalescing zero runs into DONT_CARE."""
    total_size = raw_path.stat().st_size
    if total_size % blksz != 0:
        total_size = ((total_size + blksz - 1) // blksz) * blksz
    total_blks = total_size // blksz
    zero_blk = b"\x00" * blksz
    # Max raw chunk payload ~64 MiB (safe for all fastboot implementations)
    max_raw_blks = (64 * 1024 * 1024) // blksz

    # Pass 1: build chunk descriptors (type, start_blk, num_blks)
    chunks: list[tuple[int, int, int]] = []
    cur_type = None
    cur_start = 0
    cur_len = 0

    with open(raw_path, "rb") as f:
        for blk_idx in range(total_blks):
            buf = f.read(blksz)
            if len(buf) < blksz:
                buf = buf + b"\x00" * (blksz - len(buf))
            is_zero = buf == zero_blk
            t = CHUNK_DONT_CARE if is_zero else CHUNK_RAW
            if cur_type == t and (t != CHUNK_RAW or cur_len < max_raw_blks):
                cur_len += 1
            else:
                if cur_type is not None:
                    chunks.append((cur_type, cur_start, cur_len))
                cur_type = t
                cur_start = blk_idx
                cur_len = 1
        if cur_type is not None:
            chunks.append((cur_type, cur_start, cur_len))

    # Pass 2: write sparse header + chunks
    with open(raw_path, "rb") as src, open(sparse_path, "wb") as dst:
        dst.write(
            struct.pack(
                "<IHHHHIIII",
                SPARSE_MAGIC,
                1,
                0,
                28,
                12,
                blksz,
                total_blks,
                len(chunks),
                0,
            )
        )
        for ctype, start_blk, nblks in chunks:
            if ctype == CHUNK_DONT_CARE:
                dst.write(struct.pack("<HHII", CHUNK_DONT_CARE, 0, nblks, 12))
            else:
                data_bytes = nblks * blksz
                dst.write(struct.pack("<HHII", CHUNK_RAW, 0, nblks, 12 + data_bytes))
                src.seek(start_blk * blksz)
                rem = data_bytes
                while rem > 0:
                    buf = src.read(min(rem, 4 * 1024 * 1024))
                    if len(buf) < min(rem, 4 * 1024 * 1024):
                        buf += b"\x00" * (min(rem, 4 * 1024 * 1024) - len(buf))
                    dst.write(buf)
                    rem -= len(buf)


def find_ext4_root_partition(raw_path: Path) -> tuple[int, int]:
    """Locate the ext4 root partition (byte_offset, byte_length) in GPT, MBR, or raw ext4."""
    size = raw_path.stat().st_size
    with open(raw_path, "rb") as f:
        def is_ext_at(byte_off: int) -> tuple[bool, str]:
            if byte_off + 2048 > size:
                return False, ""
            f.seek(byte_off + 1024)
            sb = f.read(256)
            if len(sb) < 136:
                return False, ""
            magic = struct.unpack("<H", sb[56:58])[0]
            if magic != 0xEF53:
                return False, ""
            label = sb[120:136].split(b"\x00", 1)[0].decode("utf-8", "replace")
            return True, label

        # 0. Whole image is directly ext4?
        ok, _ = is_ext_at(0)
        if ok:
            return 0, size

        candidates: list[tuple[int, int, str]] = []

        # 1. Try GPT with 4096-byte (UFS) and 512-byte (eMMC) logical sectors
        for sec_sz in (4096, 512):
            if sec_sz + 92 > size:
                continue
            f.seek(sec_sz)
            gh = f.read(92)
            if gh[:8] == b"EFI PART":
                _, _, _, _, _, _, _, _, _, _, part_lba, num_parts, part_sz = struct.unpack(
                    "<8sIIIIQQQQ16sQII", gh[:88]
                )
                for idx in range(min(num_parts, 128)):
                    f.seek(part_lba * sec_sz + idx * part_sz)
                    pe = f.read(part_sz)
                    if len(pe) < 128 or pe[:16] == b"\x00" * 16:
                        continue
                    fl, ll = struct.unpack("<QQ", pe[32:48])
                    off = fl * sec_sz
                    length = (ll - fl + 1) * sec_sz
                    ok, label = is_ext_at(off)
                    if ok:
                        candidates.append((off, length, label))
                if candidates:
                    break

        # 2. Fallback: MBR partition table (512-byte sectors)
        if not candidates:
            f.seek(0)
            mbr = f.read(512)
            if mbr[510:512] == b"\x55\xaa":
                for i in range(4):
                    p = mbr[446 + i * 16 : 462 + i * 16]
                    _, _, _, _, ptype, _, _, _, lba, secs = struct.unpack("<BBBBBBBBII", p)
                    if ptype in (0, 0xEE) or secs == 0:
                        continue
                    off = lba * 512
                    length = secs * 512
                    ok, label = is_ext_at(off)
                    if ok:
                        candidates.append((off, length, label))

        if not candidates:
            raise RuntimeError("Could not locate any ext4 root partition inside Nura image")

        # Prefer label containing 'root', otherwise largest ext4 partition
        for off, length, label in candidates:
            if "root" in label.lower():
                return off, length
        candidates.sort(key=lambda x: x[1], reverse=True)
        return candidates[0][0], candidates[0][1]


def dq(p: str) -> str:
    """Quote a path for debugfs command script."""
    if any(ch in p for ch in (' ', '\t', '"', "'")):
        escaped = p.replace('"', '\\"')
        return f'"{escaped}"'
    return p


def run_debugfs(debugfs: str, ext4_path: Path, commands: str, write: bool = False) -> str:
    args = [debugfs]
    if write:
        args.append("-w")
    args.extend(["-f", "/dev/stdin", str(ext4_path)])
    res = subprocess.run(args, input=commands, text=True, capture_output=True)
    if res.returncode != 0:
        raise RuntimeError(f"debugfs failed (rc={res.returncode}): {res.stderr}\n{res.stdout}")
    return res.stdout


def ext4_path_exists(debugfs: str, ext4_path: Path, remote_path: str) -> bool:
    res = subprocess.run(
        [debugfs, "-R", f"stat {dq(remote_path)}", str(ext4_path)],
        text=True,
        capture_output=True,
    )
    return res.returncode == 0 and "Inode:" in res.stdout


def ext4_read_file(debugfs: str, ext4_path: Path, remote_path: str) -> str:
    res = subprocess.run(
        [debugfs, "-R", f"cat {dq(remote_path)}", str(ext4_path)],
        text=True,
        capture_output=True,
    )
    if res.returncode != 0:
        return ""
    return res.stdout


def safe_extract_overlay(overlay_tar: Path, stage_dir: Path) -> None:
    """Extract baize-overlay.tar.gz into stage_dir without preserving host uid/gid."""
    with tarfile.open(overlay_tar, "r:*") as tf:
        for member in tf.getmembers():
            name = member.name.lstrip("./")
            if not name or name == "." or name.startswith("/") or ".." in Path(name).parts:
                continue
            if Path(name).name.startswith("._") or Path(name).name == ".DS_Store":
                continue
            dst = stage_dir / name
            if member.isdir():
                dst.mkdir(parents=True, exist_ok=True)
                os.chmod(dst, (member.mode & 0o777) or 0o755)
            elif member.issym():
                dst.parent.mkdir(parents=True, exist_ok=True)
                if dst.exists() or dst.is_symlink():
                    dst.unlink()
                os.symlink(member.linkname, dst)
            elif member.islnk():
                target = stage_dir / member.linkname.lstrip("./")
                dst.parent.mkdir(parents=True, exist_ok=True)
                if dst.exists() or dst.is_symlink():
                    dst.unlink()
                if target.exists():
                    shutil.copy2(target, dst)
            elif member.isfile():
                dst.parent.mkdir(parents=True, exist_ok=True)
                src_f = tf.extractfile(member)
                if src_f is not None:
                    with open(dst, "wb") as out_f:
                        shutil.copyfileobj(src_f, out_f)
                    os.chmod(dst, (member.mode & 0o777) or 0o644)


def build_tree_debugfs_cmds(local_root: Path, remote_prefix: str) -> list[str]:
    """Generate debugfs commands to mirror local_root into remote_prefix inside ext4."""
    cmds: list[str] = []
    created_dirs: set[str] = set()

    def ensure_dir(rdir: str, mode: int = 0o755) -> None:
        if rdir in created_dirs or rdir == "/":
            return
        parent = str(Path(rdir).parent)
        if parent != rdir and parent != "/":
            ensure_dir(parent)
        cmds.append(f"mkdir {dq(rdir)}")
        cmds.append(f"set_inode_field {dq(rdir)} mode {oct(0o040000 | (mode & 0o7777)).replace('o', '')}")
        cmds.append(f"set_inode_field {dq(rdir)} uid 0")
        cmds.append(f"set_inode_field {dq(rdir)} gid 0")
        created_dirs.add(rdir)

    ensure_dir(remote_prefix, 0o755)

    for dirpath, dirnames, filenames in os.walk(local_root, followlinks=False):
        dirnames.sort()
        filenames.sort()
        rel_dir = Path(dirpath).relative_to(local_root)
        r_base = remote_prefix if str(rel_dir) == "." else f"{remote_prefix}/{rel_dir.as_posix()}"
        if str(rel_dir) != ".":
            st = os.lstat(dirpath)
            ensure_dir(r_base, stat.S_IMODE(st.st_mode))

        # Handle directory symlinks listed in dirnames by os.walk
        real_dirs = []
        for dn in dirnames:
            lp = Path(dirpath) / dn
            rp = f"{r_base}/{dn}"
            if lp.is_symlink():
                target = os.readlink(lp)
                cmds.append(f"rm {dq(rp)}")
                cmds.append(f"symlink {dq(rp)} {dq(target)}")
            else:
                real_dirs.append(dn)
        dirnames[:] = real_dirs

        for fn in filenames:
            if fn == ".DS_Store" or fn.startswith("._"):
                continue
            lp = Path(dirpath) / fn
            rp = f"{r_base}/{fn}"
            st = os.lstat(lp)
            if stat.S_ISLNK(st.st_mode):
                target = os.readlink(lp)
                cmds.append(f"rm {dq(rp)}")
                cmds.append(f"symlink {dq(rp)} {dq(target)}")
            elif stat.S_ISREG(st.st_mode):
                mode = stat.S_IMODE(st.st_mode)
                cmds.append(f"rm {dq(rp)}")
                cmds.append(f"write {dq(str(lp))} {dq(rp)}")
                cmds.append(f"set_inode_field {dq(rp)} mode {oct(0o100000 | mode).replace('o', '')}")
                cmds.append(f"set_inode_field {dq(rp)} uid 0")
                cmds.append(f"set_inode_field {dq(rp)} gid 0")

    return cmds


def main() -> int:
    ap = argparse.ArgumentParser(description="Inject /baize + host systemd/OpenRC supervisor + SSH into Nura rootfs")
    ap.add_argument("--nura-img", required=True, help="Input Nura rootfs .img (Android sparse or raw)")
    ap.add_argument("--overlay", required=True, help="baize-overlay.tar.gz to inject into /baize")
    ap.add_argument("--host-entry", required=True, help="Path to baize-host-entry launcher script")
    ap.add_argument("--ssh-pubkey", default="", help="Optional SSH public key file to authorize for root & user")
    ap.add_argument("--out", required=True, help="Output injected Nura rootfs .img")
    args = ap.parse_args()

    debugfs = find_e2fs_tool("debugfs")
    e2fsck = find_e2fs_tool("e2fsck")

    nura_img = Path(args.nura_img).resolve()
    overlay_tar = Path(args.overlay).resolve()
    host_entry = Path(args.host_entry).resolve()
    out_img = Path(args.out).resolve()

    if not nura_img.is_file():
        raise RuntimeError(f"Missing --nura-img: {nura_img}")
    if not overlay_tar.is_file():
        raise RuntimeError(f"Missing --overlay: {overlay_tar}")
    if not host_entry.is_file():
        raise RuntimeError(f"Missing --host-entry: {host_entry}")

    pubkey_text = ""
    if args.ssh_pubkey:
        pk = Path(args.ssh_pubkey).expanduser()
        if pk.is_file():
            pubkey_text = pk.read_text(encoding="utf-8").strip() + "\n"

    with tempfile.TemporaryDirectory(prefix="baize-inject-") as td_str:
        td = Path(td_str)
        raw_img = td / "nura-raw.img"
        p2_img = td / "p2.ext4"
        stage = td / "baize-stage"
        host_files = td / "host-files"
        stage.mkdir()
        host_files.mkdir()

        print("==> [inject] Unsparsing Nura rootfs image...")
        was_sparse, sparse_blksz = unsparse_if_needed(nura_img, raw_img)
        p2_off, p2_len = find_ext4_root_partition(raw_img)
        print(
            f"    found ext4 root partition at offset={p2_off} "
            f"size={p2_len / (1024 * 1024):.1f} MiB (sparse={was_sparse})"
        )

        # Slice p2 ext4 out so debugfs can modify it cleanly
        with open(raw_img, "rb") as src, open(p2_img, "wb") as dst:
            src.seek(p2_off)
            rem = p2_len
            while rem > 0:
                buf = src.read(min(rem, 4 * 1024 * 1024))
                if not buf:
                    break
                dst.write(buf)
                rem -= len(buf)

        # Unpack baize-overlay.tar.gz into staging tree
        print("==> [inject] Staging /baize userland overlay...")
        safe_extract_overlay(overlay_tar, stage)

        # Install host-entry supervisor script
        he_dst = stage / "usr" / "libexec" / "baize-host-entry"
        he_dst.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(host_entry, he_dst)
        os.chmod(he_dst, 0o755)

        # Ensure pmos-ride does NOT run internal net-watch against host NetworkManager
        nw = stage / "etc" / "aginx" / "svc.d" / "aginx-net-watch.toml"
        if nw.exists():
            nw.unlink()

        # Pre-seed /baize/home from /usr/share/baize/seed if absent
        seed_dir = stage / "usr" / "share" / "baize" / "seed"
        home_dir = stage / "home"
        home_dir.mkdir(exist_ok=True)
        if seed_dir.is_dir() and not (home_dir / "AGENTS.md").exists():
            shutil.copytree(seed_dir, home_dir, dirs_exist_ok=True)

        # Build debugfs commands for /baize tree
        cmds = build_tree_debugfs_cmds(stage, "/baize")

        is_systemd = ext4_path_exists(debugfs, p2_img, "/etc/systemd/system")
        is_openrc = ext4_path_exists(debugfs, p2_img, "/etc/runlevels/default")
        print(f"==> [inject] Host init detected: systemd={is_systemd} openrc={is_openrc}")

        if is_systemd:
            svc_file = host_files / "baize.service"
            svc_file.write_text(SYSTEMD_BAIZE_SERVICE, encoding="utf-8")
            cmds.extend([
                "rm /etc/systemd/system/baize.service",
                f"write {dq(str(svc_file))} /etc/systemd/system/baize.service",
                "set_inode_field /etc/systemd/system/baize.service mode 0100644",
                "set_inode_field /etc/systemd/system/baize.service uid 0",
                "set_inode_field /etc/systemd/system/baize.service gid 0",
                "mkdir /etc/systemd/system/multi-user.target.wants",
                "rm /etc/systemd/system/multi-user.target.wants/baize.service",
                "symlink /etc/systemd/system/multi-user.target.wants/baize.service /etc/systemd/system/baize.service",
            ])
            # Mask stock GUI display managers so aginx-term gets clean DRM MASTER
            for dm in (
                "display-manager.service",
                "tinydm.service",
                "phosh.service",
                "greetd.service",
                "gdm.service",
                "sddm.service",
                "lightdm.service",
            ):
                cmds.append(f"rm /etc/systemd/system/{dm}")
                cmds.append(f"symlink /etc/systemd/system/{dm} /dev/null")

            # Enable sshd.service for instant USB recovery & baize-hwcheck
            if ext4_path_exists(debugfs, p2_img, "/usr/lib/systemd/system/sshd.service"):
                cmds.extend([
                    "rm /etc/systemd/system/multi-user.target.wants/sshd.service",
                    "symlink /etc/systemd/system/multi-user.target.wants/sshd.service /usr/lib/systemd/system/sshd.service",
                ])
        elif is_openrc:
            rc_file = host_files / "baize.openrc"
            rc_file.write_text(OPENRC_BAIZE_INIT, encoding="utf-8")
            cmds.extend([
                "rm /etc/init.d/baize",
                f"write {dq(str(rc_file))} /etc/init.d/baize",
                "set_inode_field /etc/init.d/baize mode 0100755",
                "set_inode_field /etc/init.d/baize uid 0",
                "set_inode_field /etc/init.d/baize gid 0",
                "rm /etc/runlevels/default/baize",
                "symlink /etc/runlevels/default/baize /etc/init.d/baize",
            ])
            for dm in ("tinydm", "lightdm", "greetd", "gdm", "sddm"):
                cmds.append(f"rm /etc/runlevels/default/{dm}")
            if ext4_path_exists(debugfs, p2_img, "/etc/init.d/sshd"):
                cmds.extend([
                    "rm /etc/runlevels/default/sshd",
                    "symlink /etc/runlevels/default/sshd /etc/init.d/sshd",
                ])

        # Configure SSH pubkey auth & unlock root:* (pubkey-only, zero password auth)
        if ext4_path_exists(debugfs, p2_img, "/etc/ssh"):
            sshd_dropin = host_files / "99-baize.conf"
            sshd_dropin.write_text(SSHD_BAIZE_CONF, encoding="utf-8")
            cmds.extend([
                "mkdir /etc/ssh/sshd_config.d",
                "rm /etc/ssh/sshd_config.d/99-baize.conf",
                f"write {dq(str(sshd_dropin))} /etc/ssh/sshd_config.d/99-baize.conf",
                "set_inode_field /etc/ssh/sshd_config.d/99-baize.conf mode 0100600",
                "set_inode_field /etc/ssh/sshd_config.d/99-baize.conf uid 0",
                "set_inode_field /etc/ssh/sshd_config.d/99-baize.conf gid 0",
            ])
            # Change root:! -> root:* in /etc/shadow so UsePAM yes permits pubkey login
            # while still strictly blocking password login
            shadow_txt = ext4_read_file(debugfs, p2_img, "/etc/shadow")
            if shadow_txt and shadow_txt.startswith("root:!:"):
                new_shadow = host_files / "shadow"
                new_shadow.write_text("root:*:" + shadow_txt[len("root:!:"):], encoding="utf-8")
                cmds.extend([
                    "rm /etc/shadow",
                    f"write {dq(str(new_shadow))} /etc/shadow",
                    "set_inode_field /etc/shadow mode 0100640",
                    "set_inode_field /etc/shadow uid 0",
                    "set_inode_field /etc/shadow gid 0",
                ])

        if pubkey_text:
            ak = host_files / "authorized_keys"
            ak.write_text(pubkey_text, encoding="utf-8")
            cmds.extend([
                "mkdir /root/.ssh",
                "set_inode_field /root/.ssh mode 040700",
                "set_inode_field /root/.ssh uid 0",
                "set_inode_field /root/.ssh gid 0",
                "rm /root/.ssh/authorized_keys",
                f"write {dq(str(ak))} /root/.ssh/authorized_keys",
                "set_inode_field /root/.ssh/authorized_keys mode 0100600",
                "set_inode_field /root/.ssh/authorized_keys uid 0",
                "set_inode_field /root/.ssh/authorized_keys gid 0",
            ])
            if ext4_path_exists(debugfs, p2_img, "/home/user"):
                cmds.extend([
                    "mkdir /home/user/.ssh",
                    "set_inode_field /home/user/.ssh mode 040700",
                    "set_inode_field /home/user/.ssh uid 10000",
                    "set_inode_field /home/user/.ssh gid 10000",
                    "rm /home/user/.ssh/authorized_keys",
                    f"write {dq(str(ak))} /home/user/.ssh/authorized_keys",
                    "set_inode_field /home/user/.ssh/authorized_keys mode 0100600",
                    "set_inode_field /home/user/.ssh/authorized_keys uid 10000",
                    "set_inode_field /home/user/.ssh/authorized_keys gid 10000",
                ])

        print(f"==> [inject] Writing {len(cmds)} ext4 operations via debugfs (zero root)...")
        run_debugfs(debugfs, p2_img, "\n".join(cmds) + "\n", write=True)

        # Verify ext4 integrity before splicing back
        print("==> [inject] Verifying ext4 integrity with e2fsck...")
        chk = subprocess.run([e2fsck, "-f", "-y", str(p2_img)], text=True, capture_output=True)
        # e2fsck exit code 0 = clean, 1 = minor errors fixed cleanly
        if chk.returncode not in (0, 1):
            raise RuntimeError(f"e2fsck failed (rc={chk.returncode}):\n{chk.stdout}\n{chk.stderr}")

        # Splice modified p2 back into raw_img
        print("==> [inject] Splicing modified pmOS_root back into disk image...")
        with open(p2_img, "rb") as src, open(raw_img, "r+b") as dst:
            dst.seek(p2_off)
            rem = p2_len
            while rem > 0:
                buf = src.read(min(rem, 4 * 1024 * 1024))
                if not buf:
                    break
                dst.write(buf)
                rem -= len(buf)

        out_img.parent.mkdir(parents=True, exist_ok=True)
        if was_sparse:
            print("==> [inject] Re-encoding compact Android sparse image...")
            encode_sparse(raw_img, out_img, sparse_blksz)
        else:
            shutil.copyfile(raw_img, out_img)

        print(f"==> [inject] Done -> {out_img} ({out_img.stat().st_size / (1024 * 1024):.1f} MiB)")
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except Exception as exc:
        print(f"FATAL: {exc}", file=sys.stderr)
        sys.exit(1)
