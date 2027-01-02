//! Pure-Rust Wayland wire-protocol compositor + shared-memory framebuffer + touch bridge
//! for `aginx-android` (M1 + M2).
//!
//! - Speaks core Wayland (`wl_display`, `wl_registry`, `wl_compositor`, `wl_shm`, `wl_shm_pool`,
//!   `wl_buffer`, `wl_surface`, `wl_output`, `wl_seat`/`wl_touch`, `xdg_wm_base`, `xdg_surface`,
//!   `xdg_toplevel`) directly over `/run/baize-android/xdg/wayland-0`.
//! - On every `wl_surface::commit`, reads the `mmap`'d `wl_shm` pixel buffer from Android's
//!   `hwcomposer.waydroid.so`, converts to native DRM `XRGB8888` (`0x00RRGGBB` u32 LE), and
//!   publishes it into a lock-free double-buffered shared-memory file `/run/baize-android/fb.bin`
//!   so `aginx-term` composites Android at 60fps with zero IPC serialization overhead.
//! - Listens on Unix datagram socket `/run/baize-android/input.sock` for touch/key events from
//!   `aginx-term` and injects `wl_touch::{down,motion,up,frame}` directly into `hwcomposer`.

#[allow(dead_code)]
pub const FB_MAGIC: u32 = 0x425A_4146; // "BZAF"
#[allow(dead_code)]
pub const FB_HEADER_BYTES: usize = 64;

#[cfg(target_os = "linux")]
mod imp {
    use super::*;
    use anyhow::{bail, Context, Result};
    use std::collections::{HashMap, VecDeque};
    use std::fs::{self, OpenOptions};
    use std::io::Write;
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::io::{AsRawFd, RawFd};
    use std::os::unix::net::{UnixDatagram, UnixListener, UnixStream};
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    const MAX_WAYLAND_CLIENTS: usize = 16;
    const MAX_SHM_POOL_BYTES: usize = 64 * 1024 * 1024;
    const ANDROID_FIRST_APP_UID: u32 = 10_000;

    const WL_SHM_FORMAT_ARGB8888: u32 = 0;
    const WL_SHM_FORMAT_XRGB8888: u32 = 1;
    const WL_SHM_FORMAT_ABGR8888: u32 = 0x3432_4241;
    const WL_SHM_FORMAT_XBGR8888: u32 = 0x3432_4258;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum ObjKind {
        Display,
        Registry,
        Compositor,
        Shm,
        ShmPool,
        Buffer,
        Surface,
        Region,
        Output,
        Seat,
        Pointer,
        Keyboard,
        Touch,
        XdgWmBase,
        XdgSurface,
        XdgToplevel,
        XdgPositioner,
        Other,
    }

    struct ShmPoolMap {
        fd: RawFd,
        ptr: *mut u8,
        len: usize,
    }

    // Safety: pool mappings are read-only mmap views dropped when the last Arc<ShmPoolMap> drops.
    unsafe impl Send for ShmPoolMap {}
    unsafe impl Sync for ShmPoolMap {}

    impl ShmPoolMap {
        fn new(fd: RawFd, size: usize) -> Option<Self> {
            if fd < 0 || size == 0 || size > MAX_SHM_POOL_BYTES {
                if fd >= 0 {
                    unsafe { libc::close(fd) };
                }
                return None;
            }
            // Verify backing fd size via fstat BEFORE mmap so a truncated memfd never triggers SIGBUS.
            let mut st: libc::stat = unsafe { std::mem::zeroed() };
            if unsafe { libc::fstat(fd, &mut st) } != 0
                || st.st_size <= 0
                || (st.st_size as usize) < size
            {
                unsafe { libc::close(fd) };
                return None;
            }
            let ptr = unsafe {
                libc::mmap(
                    std::ptr::null_mut(),
                    size,
                    libc::PROT_READ,
                    libc::MAP_SHARED,
                    fd,
                    0,
                )
            };
            if ptr == libc::MAP_FAILED {
                unsafe { libc::close(fd) };
                return None;
            }
            Some(Self {
                fd,
                ptr: ptr as *mut u8,
                len: size,
            })
        }

        fn resize(&mut self, new_size: usize) {
            if new_size == 0 || new_size == self.len || new_size > MAX_SHM_POOL_BYTES {
                return;
            }
            let mut st: libc::stat = unsafe { std::mem::zeroed() };
            if unsafe { libc::fstat(self.fd, &mut st) } != 0
                || st.st_size <= 0
                || (st.st_size as usize) < new_size
            {
                return;
            }
            let new_ptr = unsafe {
                libc::mmap(
                    std::ptr::null_mut(),
                    new_size,
                    libc::PROT_READ,
                    libc::MAP_SHARED,
                    self.fd,
                    0,
                )
            };
            if new_ptr != libc::MAP_FAILED {
                unsafe {
                    libc::munmap(self.ptr as *mut libc::c_void, self.len);
                }
                self.ptr = new_ptr as *mut u8;
                self.len = new_size;
            }
        }

        fn as_slice(&self) -> &[u8] {
            unsafe { std::slice::from_raw_parts(self.ptr, self.len) }
        }
    }

    impl Drop for ShmPoolMap {
        fn drop(&mut self) {
            unsafe {
                if !self.ptr.is_null() && self.len > 0 {
                    libc::munmap(self.ptr as *mut libc::c_void, self.len);
                }
                if self.fd >= 0 {
                    libc::close(self.fd);
                }
            }
        }
    }

    #[derive(Clone)]
    struct ShmBufferDesc {
        pool: Arc<ShmPoolMap>,
        offset: usize,
        width: usize,
        height: usize,
        stride: usize,
        format: u32,
    }

    struct SurfaceState {
        attached_buf: Option<u32>,
        pending_buf: Option<u32>,
        pending_cb: Option<u32>,
    }

    /// Double-buffered `mmap`'d XRGB8888 framebuffer shared with `aginx-term` at `/run/baize-android/fb.bin`.
    struct SharedFb {
        _file: fs::File,
        ptr: *mut u8,
        total_len: usize,
        width: usize,
        height: usize,
        slot_bytes: usize,
        seq: u64,
    }

    unsafe impl Send for SharedFb {}
    unsafe impl Sync for SharedFb {}

    impl SharedFb {
        fn create(path: &Path, width: usize, height: usize) -> Result<Self> {
            let slot_bytes = width * height * 4;
            let total_len = FB_HEADER_BYTES + slot_bytes * 2;
            if let Some(p) = path.parent() {
                fs::create_dir_all(p)?;
            }
            let file = OpenOptions::new()
                .create(true)
                .read(true)
                .write(true)
                .truncate(true)
                .open(path)
                .with_context(|| format!("create shared fb {}", path.display()))?;
            file.set_len(total_len as u64)?;
            let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o644));

            let ptr = unsafe {
                libc::mmap(
                    std::ptr::null_mut(),
                    total_len,
                    libc::PROT_READ | libc::PROT_WRITE,
                    libc::MAP_SHARED,
                    file.as_raw_fd(),
                    0,
                )
            };
            if ptr == libc::MAP_FAILED {
                bail!(
                    "mmap {} failed: {}",
                    path.display(),
                    std::io::Error::last_os_error()
                );
            }
            let fb = Self {
                _file: file,
                ptr: ptr as *mut u8,
                total_len,
                width,
                height,
                slot_bytes,
                seq: 0,
            };
            unsafe {
                std::ptr::write_bytes(fb.ptr, 0, total_len);
                let hdr = fb.ptr as *mut u32;
                *hdr.add(0) = FB_MAGIC;
                *hdr.add(1) = width as u32;
                *hdr.add(2) = height as u32;
                *hdr.add(3) = (width * 4) as u32;
                *hdr.add(4) = 0; // XRGB8888 (0x00RRGGBB u32 LE)
                *hdr.add(5) = 0; // active_slot = 0
                let seq_ptr = fb.ptr.add(24) as *const AtomicU64;
                (*seq_ptr).store(0, Ordering::Release);
            }
            Ok(fb)
        }

        fn publish_shm_buffer(&mut self, pool: &[u8], desc: &ShmBufferDesc) {
            if desc.width == 0 || desc.height == 0 || desc.stride < desc.width * 4 {
                return;
            }
            let need = desc.offset.saturating_add(desc.stride.saturating_mul(desc.height));
            if need > pool.len() {
                return;
            }
            let next_slot = ((self.seq + 1) & 1) as usize;
            let dst_off = FB_HEADER_BYTES + next_slot * self.slot_bytes;
            let dst_u32 = unsafe {
                std::slice::from_raw_parts_mut(
                    self.ptr.add(dst_off) as *mut u32,
                    self.width * self.height,
                )
            };

            let copy_w = desc.width.min(self.width);
            let copy_h = desc.height.min(self.height);
            let swap_rb = matches!(
                desc.format,
                WL_SHM_FORMAT_ABGR8888 | WL_SHM_FORMAT_XBGR8888
            );

            // Clear margins only if incoming surface is smaller than full screen
            if copy_w < self.width || copy_h < self.height {
                dst_u32.fill(0);
            }

            for y in 0..copy_h {
                let s_off = desc.offset + y * desc.stride;
                let s_row = &pool[s_off..s_off + copy_w * 4];
                let d_row = &mut dst_u32[y * self.width..y * self.width + copy_w];
                if !swap_rb {
                    // Wayland ARGB8888 / XRGB8888 (LE [B, G, R, A]) == DRM XRGB8888 u32 LE directly
                    unsafe {
                        std::ptr::copy_nonoverlapping(
                            s_row.as_ptr(),
                            d_row.as_mut_ptr() as *mut u8,
                            copy_w * 4,
                        );
                    }
                } else {
                    // Wayland ABGR8888 / XBGR8888 (LE [R, G, B, A]) -> swap R <-> B for DRM XRGB8888
                    for x in 0..copy_w {
                        let r = s_row[x * 4] as u32;
                        let g = s_row[x * 4 + 1] as u32;
                        let b = s_row[x * 4 + 2] as u32;
                        d_row[x] = (r << 16) | (g << 8) | b;
                    }
                }
            }

            self.seq += 1;
            unsafe {
                let slot_ptr = (self.ptr as *const AtomicU32).add(5);
                (*slot_ptr).store(next_slot as u32, Ordering::Release);
                let seq_ptr = self.ptr.add(24) as *const AtomicU64;
                (*seq_ptr).store(self.seq, Ordering::Release);
            }
        }
    }

    impl Drop for SharedFb {
        fn drop(&mut self) {
            unsafe {
                if !self.ptr.is_null() && self.total_len > 0 {
                    libc::munmap(self.ptr as *mut libc::c_void, self.total_len);
                }
            }
        }
    }

    #[derive(Default)]
    struct TouchTarget {
        stream: Option<UnixStream>,
        touch_obj_id: Option<u32>,
        primary_surface_id: Option<u32>,
        serial: u32,
    }

    fn encode_str(out: &mut Vec<u8>, s: &str) {
        let len_with_nul = (s.len() + 1) as u32;
        out.extend_from_slice(&len_with_nul.to_ne_bytes());
        out.extend_from_slice(s.as_bytes());
        out.push(0);
        while out.len() % 4 != 0 {
            out.push(0);
        }
    }

    fn send_msg(stream: &mut UnixStream, obj_id: u32, opcode: u16, payload: &[u8]) -> std::io::Result<()> {
        let total = 8 + payload.len();
        let word1 = ((total as u32) << 16) | (opcode as u32);
        let mut buf = Vec::with_capacity(total);
        buf.extend_from_slice(&obj_id.to_ne_bytes());
        buf.extend_from_slice(&word1.to_ne_bytes());
        buf.extend_from_slice(payload);
        stream.write_all(&buf)
    }

    fn u32_at(p: &[u8], off: usize) -> Option<u32> {
        let b: [u8; 4] = p.get(off..off + 4)?.try_into().ok()?;
        Some(u32::from_ne_bytes(b))
    }

    fn i32_at(p: &[u8], off: usize) -> Option<i32> {
        Some(u32_at(p, off)? as i32)
    }

    fn read_wl_str(p: &[u8], off: usize) -> Option<(String, usize)> {
        let len = u32_at(p, off)? as usize;
        if len == 0 || off + 4 + len > p.len() {
            return None;
        }
        let s = String::from_utf8_lossy(&p[off + 4..off + 4 + len - 1]).to_string();
        let padded = (len + 3) & !3;
        Some((s, off + 4 + padded))
    }

    fn now_ms(start: Instant) -> u32 {
        start.elapsed().as_millis() as u32
    }

    fn recv_with_fds(fd: RawFd, buf: &mut [u8], fds: &mut VecDeque<RawFd>) -> std::io::Result<usize> {
        let mut iov = libc::iovec {
            iov_base: buf.as_mut_ptr() as *mut libc::c_void,
            iov_len: buf.len(),
        };
        let mut cbuf = [0u8; 256];
        let mut msg: libc::msghdr = unsafe { std::mem::zeroed() };
        msg.msg_iov = &mut iov;
        msg.msg_iovlen = 1;
        msg.msg_control = cbuf.as_mut_ptr() as *mut libc::c_void;
        msg.msg_controllen = cbuf.len() as _;

        let n = unsafe { libc::recvmsg(fd, &mut msg, 0) };
        if n < 0 {
            return Err(std::io::Error::last_os_error());
        }
        if n == 0 {
            return Ok(0);
        }

        unsafe {
            let mut cmsg = libc::CMSG_FIRSTHDR(&msg);
            while !cmsg.is_null() {
                if (*cmsg).cmsg_level == libc::SOL_SOCKET && (*cmsg).cmsg_type == libc::SCM_RIGHTS {
                    let data_ptr = libc::CMSG_DATA(cmsg);
                    let hdr_len = libc::CMSG_LEN(0) as usize;
                    let total_len = (*cmsg).cmsg_len as usize;
                    if total_len > hdr_len {
                        let count = (total_len - hdr_len) / std::mem::size_of::<RawFd>();
                        for i in 0..count {
                            let mut rfd: RawFd = -1;
                            std::ptr::copy_nonoverlapping(
                                data_ptr.add(i * std::mem::size_of::<RawFd>()),
                                &mut rfd as *mut RawFd as *mut u8,
                                std::mem::size_of::<RawFd>(),
                            );
                            if rfd >= 0 {
                                fds.push_back(rfd);
                            }
                        }
                    }
                }
                cmsg = libc::CMSG_NXTHDR(&msg, cmsg);
            }
        }
        Ok(n as usize)
    }

    fn log_line(log_path: &Path, msg: &str) {
        if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(log_path) {
            let _ = writeln!(f, "{msg}");
        }
    }

    /// Background input datagram listener (`/run/baize-android/input.sock`):
    /// Receives compact ASCII packets from `aginx-term`:
    ///   `D <slot> <x> <y>`  -> wl_touch::down + frame
    ///   `M <slot> <x> <y>`  -> wl_touch::motion + frame
    ///   `U <slot>`          -> wl_touch::up + frame
    fn spawn_input_listener(sock_path: PathBuf, target: Arc<Mutex<TouchTarget>>, start: Instant) {
        std::thread::spawn(move || {
            let _ = fs::remove_file(&sock_path);
            let Ok(sock) = UnixDatagram::bind(&sock_path) else {
                return;
            };
            let _ = fs::set_permissions(&sock_path, fs::Permissions::from_mode(0o666));
            let mut buf = [0u8; 128];
            while let Ok(n) = sock.recv(&mut buf) {
                let text = String::from_utf8_lossy(&buf[..n]);
                let parts: Vec<&str> = text.split_whitespace().collect();
                if parts.is_empty() {
                    continue;
                }
                let Ok(mut tgt) = target.lock() else {
                    continue;
                };
                let (Some(touch_id), Some(surf_id)) = (tgt.touch_obj_id, tgt.primary_surface_id) else {
                    continue;
                };
                let ms = now_ms(start);
                tgt.serial = tgt.serial.wrapping_add(1);
                let ser = tgt.serial;
                let Some(ref mut stream) = tgt.stream else {
                    continue;
                };

                match parts[0] {
                    "D" if parts.len() >= 4 => {
                        let slot: i32 = parts[1].parse().unwrap_or(0);
                        let x: i32 = parts[2].parse().unwrap_or(0);
                        let y: i32 = parts[3].parse().unwrap_or(0);
                        // wl_touch::down(serial, time, surface, id, x_fixed, y_fixed) -> opcode 0
                        let mut p = Vec::with_capacity(24);
                        p.extend_from_slice(&ser.to_ne_bytes());
                        p.extend_from_slice(&ms.to_ne_bytes());
                        p.extend_from_slice(&surf_id.to_ne_bytes());
                        p.extend_from_slice(&slot.to_ne_bytes());
                        p.extend_from_slice(&(x << 8).to_ne_bytes());
                        p.extend_from_slice(&(y << 8).to_ne_bytes());
                        let _ = send_msg(stream, touch_id, 0, &p);
                        let _ = send_msg(stream, touch_id, 3, &[]); // wl_touch::frame
                    }
                    "M" if parts.len() >= 4 => {
                        let slot: i32 = parts[1].parse().unwrap_or(0);
                        let x: i32 = parts[2].parse().unwrap_or(0);
                        let y: i32 = parts[3].parse().unwrap_or(0);
                        // wl_touch::motion(time, id, x_fixed, y_fixed) -> opcode 2
                        let mut p = Vec::with_capacity(16);
                        p.extend_from_slice(&ms.to_ne_bytes());
                        p.extend_from_slice(&slot.to_ne_bytes());
                        p.extend_from_slice(&(x << 8).to_ne_bytes());
                        p.extend_from_slice(&(y << 8).to_ne_bytes());
                        let _ = send_msg(stream, touch_id, 2, &p);
                        let _ = send_msg(stream, touch_id, 3, &[]); // wl_touch::frame
                    }
                    "U" if parts.len() >= 2 => {
                        let slot: i32 = parts[1].parse().unwrap_or(0);
                        // wl_touch::up(serial, time, id) -> opcode 1
                        let mut p = Vec::with_capacity(12);
                        p.extend_from_slice(&ser.to_ne_bytes());
                        p.extend_from_slice(&ms.to_ne_bytes());
                        p.extend_from_slice(&slot.to_ne_bytes());
                        let _ = send_msg(stream, touch_id, 1, &p);
                        let _ = send_msg(stream, touch_id, 3, &[]); // wl_touch::frame
                    }
                    _ => {}
                }
            }
        });
    }

    fn handle_client(
        mut stream: UnixStream,
        width: i32,
        height: i32,
        fb: Arc<Mutex<SharedFb>>,
        touch_target: Arc<Mutex<TouchTarget>>,
        log_path: PathBuf,
        enable_touch_seat: bool,
        start: Instant,
    ) {
        let mut objs: HashMap<u32, ObjKind> = HashMap::new();
        objs.insert(1, ObjKind::Display);

        let mut surfaces: HashMap<u32, SurfaceState> = HashMap::new();
        let mut xdg_to_surf: HashMap<u32, u32> = HashMap::new();
        let mut surf_to_xdg: HashMap<u32, (u32, u32)> = HashMap::new();
        let mut surf_configured: HashMap<u32, bool> = HashMap::new();
        let mut toplevel_to_xdg: HashMap<u32, u32> = HashMap::new();
        let mut pools: HashMap<u32, Arc<ShmPoolMap>> = HashMap::new();
        let mut buffers: HashMap<u32, ShmBufferDesc> = HashMap::new();
        let mut pending_fds: VecDeque<RawFd> = VecDeque::new();
        let mut serial: u32 = 1;
        let mut logged_commits: u32 = 0;
        let mut output_id: Option<u32> = None;
        let mut wakeup_spawned = false;
        let first_commit_done = Arc::new(AtomicBool::new(false));
        let client_alive = Arc::new(AtomicBool::new(true));

        let mut rx_buf: Vec<u8> = Vec::with_capacity(8192);
        let mut tmp = [0u8; 4096];

        loop {
            let n = match recv_with_fds(stream.as_raw_fd(), &mut tmp, &mut pending_fds) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            };
            rx_buf.extend_from_slice(&tmp[..n]);

            let mut off = 0usize;
            while rx_buf.len() - off >= 8 {
                let obj_id = u32_at(&rx_buf, off).unwrap();
                let word1 = u32_at(&rx_buf, off + 4).unwrap();
                let msg_size = (word1 >> 16) as usize;
                let opcode = (word1 & 0xffff) as u16;
                if msg_size < 8 || rx_buf.len() - off < msg_size {
                    break;
                }
                let payload = &rx_buf[off + 8..off + msg_size];
                off += msg_size;

                let kind = objs.get(&obj_id).copied().unwrap_or(ObjKind::Other);
                match (kind, opcode) {
                    // wl_display::sync(new_id)
                    (ObjKind::Display, 0) => {
                        if let Some(cb_id) = u32_at(payload, 0) {
                            let ms = now_ms(start);
                            let _ = send_msg(&mut stream, cb_id, 0, &ms.to_ne_bytes());
                            let _ = send_msg(&mut stream, 1, 1, &cb_id.to_ne_bytes());
                        }
                    }
                    // wl_display::get_registry(new_id)
                    (ObjKind::Display, 1) => {
                        if let Some(reg_id) = u32_at(payload, 0) {
                            objs.insert(reg_id, ObjKind::Registry);
                            let mut globals: Vec<(u32, &str, u32)> = vec![
                                (1, "wl_compositor", 4),
                                (2, "wl_shm", 1),
                                (3, "wl_output", 2),
                                (4, "xdg_wm_base", 2),
                            ];
                            if enable_touch_seat {
                                globals.push((5, "wl_seat", 5));
                            }
                            for (name, iface, ver) in globals {
                                let mut p = Vec::with_capacity(48);
                                p.extend_from_slice(&name.to_ne_bytes());
                                encode_str(&mut p, iface);
                                p.extend_from_slice(&ver.to_ne_bytes());
                                let _ = send_msg(&mut stream, reg_id, 0, &p);
                            }
                        }
                    }
                    // wl_registry::bind(name, iface, ver, new_id)
                    (ObjKind::Registry, 0) => {
                        if let Some(name) = u32_at(payload, 0) {
                            if let Some((iface, next)) = read_wl_str(payload, 4) {
                                if let Some(new_id) = u32_at(payload, next + 4) {
                                    let k = match (name, iface.as_str()) {
                                        (1, _) | (_, "wl_compositor") => ObjKind::Compositor,
                                        (2, _) | (_, "wl_shm") => ObjKind::Shm,
                                        (3, _) | (_, "wl_output") => ObjKind::Output,
                                        (4, _) | (_, "xdg_wm_base") => ObjKind::XdgWmBase,
                                        (5, _) | (_, "wl_seat") => ObjKind::Seat,
                                        _ => ObjKind::Other,
                                    };
                                    objs.insert(new_id, k);
                                    match k {
                                        ObjKind::Shm => {
                                            for fmt in [
                                                WL_SHM_FORMAT_ARGB8888,
                                                WL_SHM_FORMAT_XRGB8888,
                                                WL_SHM_FORMAT_ABGR8888,
                                                WL_SHM_FORMAT_XBGR8888,
                                            ] {
                                                let _ = send_msg(&mut stream, new_id, 0, &fmt.to_ne_bytes());
                                            }
                                        }
                                        ObjKind::Output => {
                                            output_id = Some(new_id);
                                            let mut p = Vec::with_capacity(64);
                                            for v in [0i32, 0, 68, 147, 0] {
                                                p.extend_from_slice(&v.to_ne_bytes());
                                            }
                                            encode_str(&mut p, "Baize");
                                            encode_str(&mut p, "Pixel5-DRM");
                                            p.extend_from_slice(&0i32.to_ne_bytes());
                                            let _ = send_msg(&mut stream, new_id, 0, &p);
                                            let mut m = Vec::with_capacity(16);
                                            m.extend_from_slice(&3u32.to_ne_bytes());
                                            m.extend_from_slice(&width.to_ne_bytes());
                                            m.extend_from_slice(&height.to_ne_bytes());
                                            m.extend_from_slice(&60000i32.to_ne_bytes());
                                            let _ = send_msg(&mut stream, new_id, 1, &m);
                                            let _ = send_msg(&mut stream, new_id, 3, &1i32.to_ne_bytes());
                                            let _ = send_msg(&mut stream, new_id, 2, &[]);
                                        }
                                        ObjKind::Seat => {
                                            // Advertise TOUCH (4) ONLY — pre-opened O_RDWR keeper
                                            // on wl_touch_events prevents Android init fifo_open hang.
                                            let _ = send_msg(&mut stream, new_id, 0, &4u32.to_ne_bytes());
                                            let mut np = Vec::new();
                                            encode_str(&mut np, "baize-touch0");
                                            let _ = send_msg(&mut stream, new_id, 1, &np);
                                        }
                                        _ => {}
                                    }
                                }
                            }
                        }
                    }
                    // wl_compositor::create_surface(new_id)
                    (ObjKind::Compositor, 0) => {
                        if let Some(sid) = u32_at(payload, 0) {
                            objs.insert(sid, ObjKind::Surface);
                            surfaces.insert(
                                sid,
                                SurfaceState {
                                    attached_buf: None,
                                    pending_buf: None,
                                    pending_cb: None,
                                },
                            );
                        }
                    }
                    // wl_compositor::create_region(new_id)
                    (ObjKind::Compositor, 1) => {
                        if let Some(rid) = u32_at(payload, 0) {
                            objs.insert(rid, ObjKind::Region);
                        }
                    }
                    // wl_shm::create_pool(new_id, size) + SCM_RIGHTS fd
                    (ObjKind::Shm, 0) => {
                        if let (Some(pid), Some(sz)) = (u32_at(payload, 0), i32_at(payload, 4)) {
                            objs.insert(pid, ObjKind::ShmPool);
                            if let Some(rfd) = pending_fds.pop_front() {
                                if sz > 0 {
                                    if let Some(map) = ShmPoolMap::new(rfd, sz as usize) {
                                        pools.insert(pid, Arc::new(map));
                                    } else {
                                        log_line(&log_path, &format!("shm mmap failed: pool={pid} sz={sz}"));
                                    }
                                } else {
                                    unsafe { libc::close(rfd) };
                                }
                            } else {
                                log_line(&log_path, &format!("shm create_pool without fd: pool={pid} sz={sz}"));
                            }
                        }
                    }
                    // wl_shm_pool::create_buffer(new_id, offset, width, height, stride, format)
                    (ObjKind::ShmPool, 0) => {
                        if let (Some(bid), Some(b_off), Some(bw), Some(bh), Some(stride), Some(fmt)) = (
                            u32_at(payload, 0),
                            i32_at(payload, 4),
                            i32_at(payload, 8),
                            i32_at(payload, 12),
                            i32_at(payload, 16),
                            u32_at(payload, 20),
                        ) {
                            objs.insert(bid, ObjKind::Buffer);
                            if b_off >= 0 && bw > 0 && bh > 0 && stride > 0 {
                                if let Some(pool) = pools.get(&obj_id).cloned() {
                                    buffers.insert(
                                        bid,
                                        ShmBufferDesc {
                                            pool,
                                            offset: b_off as usize,
                                            width: bw as usize,
                                            height: bh as usize,
                                            stride: stride as usize,
                                            format: fmt,
                                        },
                                    );
                                }
                            }
                        }
                    }
                    // wl_shm_pool::destroy — per Wayland spec, buffers created from this pool
                    // MUST keep the underlying shm mapping alive until wl_buffer::destroy!
                    (ObjKind::ShmPool, 1) => {
                        pools.remove(&obj_id);
                        objs.remove(&obj_id);
                        let _ = send_msg(&mut stream, 1, 1, &obj_id.to_ne_bytes());
                    }
                    // wl_shm_pool::resize(size)
                    (ObjKind::ShmPool, 2) => {
                        if let Some(nsz) = i32_at(payload, 0) {
                            if nsz > 0 {
                                if let Some(arc_p) = pools.get_mut(&obj_id) {
                                    if let Some(p) = Arc::get_mut(arc_p) {
                                        p.resize(nsz as usize);
                                    }
                                }
                            }
                        }
                    }
                    // wl_buffer::destroy
                    (ObjKind::Buffer, 0) => {
                        buffers.remove(&obj_id);
                        objs.remove(&obj_id);
                        let _ = send_msg(&mut stream, 1, 1, &obj_id.to_ne_bytes());
                    }
                    // wl_surface::destroy
                    (ObjKind::Surface, 0) => {
                        surfaces.remove(&obj_id);
                        objs.remove(&obj_id);
                        let _ = send_msg(&mut stream, 1, 1, &obj_id.to_ne_bytes());
                    }
                    // wl_surface::attach(buffer_id, x, y)
                    (ObjKind::Surface, 1) => {
                        if let (Some(bid), Some(st)) = (u32_at(payload, 0), surfaces.get_mut(&obj_id)) {
                            st.pending_buf = if bid == 0 { None } else { Some(bid) };
                        }
                    }
                    // wl_surface::frame(new_id)
                    (ObjKind::Surface, 3) => {
                        if let (Some(cb_id), Some(st)) = (u32_at(payload, 0), surfaces.get_mut(&obj_id)) {
                            st.pending_cb = Some(cb_id);
                        }
                    }
                    // wl_surface::commit()
                    (ObjKind::Surface, 6) => {
                        if let Some(st) = surfaces.get_mut(&obj_id) {
                            let attached_now = st.pending_buf.take();
                            let active_bid = match attached_now {
                                Some(b) => {
                                    st.attached_buf = Some(b);
                                    Some(b)
                                }
                                None => st.attached_buf,
                            };
                            if let Some(bid) = active_bid {
                                if let Some(desc) = buffers.get(&bid) {
                                    if desc.width >= 64 && desc.height >= 64 {
                                        first_commit_done.store(true, Ordering::Release);
                                        if let Ok(mut fbg) = fb.lock() {
                                            fbg.publish_shm_buffer(desc.pool.as_slice(), desc);
                                        }
                                        if let Ok(mut tgt) = touch_target.lock() {
                                            tgt.primary_surface_id = Some(obj_id);
                                        }
                                        if logged_commits < 10 {
                                            logged_commits += 1;
                                            log_line(
                                                &log_path,
                                                &format!(
                                                    "commit #{logged_commits}: surf={obj_id} buf={bid} {}x{} stride={} fmt=0x{:08x}",
                                                    desc.width, desc.height, desc.stride, desc.format
                                                ),
                                            );
                                        }
                                    }
                                }
                                // Release buffer immediately after copying pixels into SharedFb
                                if attached_now.is_some() && objs.contains_key(&bid) {
                                    let _ = send_msg(&mut stream, bid, 0, &[]);
                                }
                            } else if let Some(&(xid, tid)) = surf_to_xdg.get(&obj_id) {
                                // XDG-Shell initial empty commit: re-emit configure per spec
                                if !surf_configured.get(&obj_id).copied().unwrap_or(false) {
                                    surf_configured.insert(obj_id, true);
                                    let mut tp = Vec::with_capacity(16);
                                    tp.extend_from_slice(&width.to_ne_bytes());
                                    tp.extend_from_slice(&height.to_ne_bytes());
                                    tp.extend_from_slice(&4u32.to_ne_bytes());
                                    tp.extend_from_slice(&4u32.to_ne_bytes());
                                    let _ = send_msg(&mut stream, tid, 0, &tp);
                                    let s = serial;
                                    serial = serial.wrapping_add(1);
                                    let _ = send_msg(&mut stream, xid, 0, &s.to_ne_bytes());
                                }
                            }
                            if let Some(cb_id) = st.pending_cb.take() {
                                let ms = now_ms(start);
                                let _ = send_msg(&mut stream, cb_id, 0, &ms.to_ne_bytes());
                                let _ = send_msg(&mut stream, 1, 1, &cb_id.to_ne_bytes());
                            }
                        }
                    }
                    // xdg_wm_base::create_positioner(new_id)
                    (ObjKind::XdgWmBase, 1) => {
                        if let Some(pid) = u32_at(payload, 0) {
                            objs.insert(pid, ObjKind::XdgPositioner);
                        }
                    }
                    // xdg_wm_base::get_xdg_surface(new_id, surface_id)
                    (ObjKind::XdgWmBase, 2) => {
                        if let (Some(xid), Some(sid)) = (u32_at(payload, 0), u32_at(payload, 4)) {
                            objs.insert(xid, ObjKind::XdgSurface);
                            xdg_to_surf.insert(xid, sid);
                        }
                    }
                    // xdg_surface::destroy
                    (ObjKind::XdgSurface, 0) => {
                        xdg_to_surf.remove(&obj_id);
                        objs.remove(&obj_id);
                        let _ = send_msg(&mut stream, 1, 1, &obj_id.to_ne_bytes());
                    }
                    // xdg_surface::get_toplevel(new_id)
                    (ObjKind::XdgSurface, 1) => {
                        if let Some(tid) = u32_at(payload, 0) {
                            objs.insert(tid, ObjKind::XdgToplevel);
                            toplevel_to_xdg.insert(tid, obj_id);
                            if let Some(&sid) = xdg_to_surf.get(&obj_id) {
                                surf_to_xdg.insert(sid, (obj_id, tid));
                                if let Ok(mut tgt) = touch_target.lock() {
                                    tgt.primary_surface_id = Some(sid);
                                }
                            }
                            let mut tp = Vec::with_capacity(16);
                            tp.extend_from_slice(&width.to_ne_bytes());
                            tp.extend_from_slice(&height.to_ne_bytes());
                            tp.extend_from_slice(&4u32.to_ne_bytes());
                            tp.extend_from_slice(&4u32.to_ne_bytes());
                            let _ = send_msg(&mut stream, tid, 0, &tp);
                            let s = serial;
                            serial = serial.wrapping_add(1);
                            let _ = send_msg(&mut stream, obj_id, 0, &s.to_ne_bytes());
                            // Defuse libwayland-client two-thread `wl_display_roundtrip` race
                            // (`hwc_wayland_thread` vs `window::create`) by emitting a harmless
                            // `wl_output::done` pulse every 150ms until the first full frame lands.
                            if !wakeup_spawned {
                                if let (Some(oid), Ok(mut wake_stream)) = (output_id, stream.try_clone()) {
                                    wakeup_spawned = true;
                                    let done_flag = first_commit_done.clone();
                                    let alive_flag = client_alive.clone();
                                    std::thread::spawn(move || {
                                        for _ in 0..200 {
                                            std::thread::sleep(Duration::from_millis(150));
                                            if done_flag.load(Ordering::Acquire)
                                                || !alive_flag.load(Ordering::Acquire)
                                            {
                                                break;
                                            }
                                            if send_msg(&mut wake_stream, oid, 2, &[]).is_err() {
                                                break;
                                            }
                                        }
                                    });
                                }
                            }
                        }
                    }
                    // xdg_toplevel::destroy
                    (ObjKind::XdgToplevel, 0) => {
                        toplevel_to_xdg.remove(&obj_id);
                        objs.remove(&obj_id);
                        let _ = send_msg(&mut stream, 1, 1, &obj_id.to_ne_bytes());
                    }
                    // wl_seat::get_pointer / get_keyboard / get_touch
                    (ObjKind::Seat, 0) => {
                        if let Some(id) = u32_at(payload, 0) {
                            objs.insert(id, ObjKind::Pointer);
                        }
                    }
                    (ObjKind::Seat, 1) => {
                        if let Some(id) = u32_at(payload, 0) {
                            objs.insert(id, ObjKind::Keyboard);
                        }
                    }
                    (ObjKind::Seat, 2) => {
                        if let Some(id) = u32_at(payload, 0) {
                            objs.insert(id, ObjKind::Touch);
                            if let Ok(dup) = stream.try_clone() {
                                if let Ok(mut tgt) = touch_target.lock() {
                                    tgt.stream = Some(dup);
                                    tgt.touch_obj_id = Some(id);
                                    tgt.primary_surface_id = None;
                                }
                            }
                            log_line(&log_path, &format!("bound wl_touch id={id}"));
                        }
                    }
                    (ObjKind::Region | ObjKind::XdgPositioner, 0) => {
                        objs.remove(&obj_id);
                        let _ = send_msg(&mut stream, 1, 1, &obj_id.to_ne_bytes());
                    }
                    _ => {
                        // Do NOT drain `pending_fds` here: an ignored request in the same
                        // `recvmsg` batch may precede `wl_shm::create_pool` whose SCM_RIGHTS fd
                        // arrived in the same ancillary buffer. Leftover FDs are closed on exit.
                    }
                }
            }
            if off > 0 {
                rx_buf.drain(..off);
            }
        }

        client_alive.store(false, Ordering::Release);
        if let Ok(mut tgt) = touch_target.lock() {
            tgt.stream = None;
            tgt.touch_obj_id = None;
            tgt.primary_surface_id = None;
        }
        while let Some(rfd) = pending_fds.pop_front() {
            unsafe { libc::close(rfd) };
        }
    }

    pub fn serve(
        sock_path: &Path,
        fb_path: &Path,
        input_sock_path: &Path,
        touch_fifo_keeper: Option<&Path>,
        width: u32,
        height: u32,
    ) -> Result<()> {
        let start = Instant::now();
        let log_path = fb_path
            .parent()
            .unwrap_or_else(|| Path::new("/run/baize-android"))
            .join("wayland.log");
        let _ = fs::remove_file(&log_path);

        // Hold O_RDWR keeper on pre-created `wl_touch_events` FIFO so Android `init`'s
        // keychord scanner (`open(O_RDONLY)`) NEVER blocks in `fifo_open`!
        let mut _fifo_keeper_fd: Option<fs::File> = None;
        let enable_touch_seat = if let Some(fifo_p) = touch_fifo_keeper {
            if let Some(par) = fifo_p.parent() {
                let _ = fs::create_dir_all(par);
            }
            let _ = fs::remove_file(fifo_p);
            if let Ok(c_p) = std::ffi::CString::new(fifo_p.to_string_lossy().as_bytes()) {
                unsafe {
                    libc::mkfifo(c_p.as_ptr(), 0o660);
                    libc::chown(c_p.as_ptr(), 0, 1000); // root:system (InputFlinger)
                }
                let _ = fs::set_permissions(fifo_p, fs::Permissions::from_mode(0o666));
                match OpenOptions::new().read(true).write(true).open(fifo_p) {
                    Ok(f) => {
                        _fifo_keeper_fd = Some(f);
                        log_line(&log_path, &format!("touch fifo O_RDWR keeper active: {}", fifo_p.display()));
                        true
                    }
                    Err(e) => {
                        log_line(&log_path, &format!("touch fifo keeper failed: {e}"));
                        false
                    }
                }
            } else {
                false
            }
        } else {
            false
        };

        let fb = Arc::new(Mutex::new(SharedFb::create(
            fb_path,
            width as usize,
            height as usize,
        )?));
        let touch_target = Arc::new(Mutex::new(TouchTarget::default()));

        spawn_input_listener(input_sock_path.to_path_buf(), touch_target.clone(), start);

        if let Some(parent) = sock_path.parent() {
            fs::create_dir_all(parent)?;
            // Sticky bit prevents unprivileged Android app UIDs from unlinking/spoofing sockets.
            let _ = fs::set_permissions(parent, fs::Permissions::from_mode(0o1777));
            let audio_log = fb_path
                .parent()
                .unwrap_or_else(|| Path::new("/run/baize-android"))
                .join("audio.log");
            crate::audio_bridge::spawn_audio_bridge(parent.join("audio.fifo"), audio_log);
        }
        let _ = fs::remove_file(sock_path);
        let listener = UnixListener::bind(sock_path)
            .with_context(|| format!("bind wayland socket {}", sock_path.display()))?;
        let _ = fs::set_permissions(sock_path, fs::Permissions::from_mode(0o666));
        let active_clients = Arc::new(AtomicUsize::new(0));

        for incoming in listener.incoming() {
            match incoming {
                Ok(stream) => {
                    // Reject unprivileged Android third-party APKs (UID >= 10000) via kernel SO_PEERCRED:
                    // only root/system/graphics HALs (hwcomposer) may talk to wayland-0.
                    let mut cred: libc::ucred = unsafe { std::mem::zeroed() };
                    let mut clen = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
                    let cred_ok = unsafe {
                        libc::getsockopt(
                            stream.as_raw_fd(),
                            libc::SOL_SOCKET,
                            libc::SO_PEERCRED,
                            &mut cred as *mut _ as *mut libc::c_void,
                            &mut clen,
                        )
                    } == 0;
                    if !cred_ok || cred.uid >= ANDROID_FIRST_APP_UID {
                        log_line(
                            &log_path,
                            &format!("rejected unauthorized wayland peer uid={}", cred.uid),
                        );
                        continue;
                    }
                    let prev = active_clients.fetch_add(1, Ordering::AcqRel);
                    if prev >= MAX_WAYLAND_CLIENTS {
                        active_clients.fetch_sub(1, Ordering::AcqRel);
                        log_line(&log_path, "rejected wayland client: max concurrency reached");
                        continue;
                    }
                    let w = width as i32;
                    let h = height as i32;
                    let fb_c = fb.clone();
                    let tgt_c = touch_target.clone();
                    let lp = log_path.clone();
                    let ac = active_clients.clone();
                    std::thread::spawn(move || {
                        struct ClientSlot(Arc<AtomicUsize>);
                        impl Drop for ClientSlot {
                            fn drop(&mut self) {
                                self.0.fetch_sub(1, Ordering::AcqRel);
                            }
                        }
                        let _slot = ClientSlot(ac);
                        handle_client(stream, w, h, fb_c, tgt_c, lp, enable_touch_seat, start);
                    });
                }
                Err(e) => {
                    if e.kind() == std::io::ErrorKind::Interrupted {
                        continue;
                    }
                    bail!("wayland accept failed: {e}");
                }
            }
        }
        Ok(())
    }

    /// Dump the currently published shared framebuffer (`/run/baize-android/fb.bin`) to a PPM P6 image
    /// for quick visual inspection without needing a screen capture tool.
    pub fn dump_fb_ppm(fb_path: &Path, out_ppm: &Path) -> Result<(u32, u32, u64)> {
        let data = fs::read(fb_path).with_context(|| format!("read {}", fb_path.display()))?;
        if data.len() < FB_HEADER_BYTES {
            bail!("fb file too small");
        }
        let magic = u32::from_ne_bytes(data[0..4].try_into().unwrap());
        if magic != FB_MAGIC {
            bail!("invalid fb magic 0x{magic:08x}");
        }
        let w = u32::from_ne_bytes(data[4..8].try_into().unwrap());
        let h = u32::from_ne_bytes(data[8..12].try_into().unwrap());
        let active_slot = u32::from_ne_bytes(data[20..24].try_into().unwrap()) as usize & 1;
        let seq = u64::from_ne_bytes(data[24..32].try_into().unwrap());
        let slot_bytes = (w as usize) * (h as usize) * 4;
        let off = FB_HEADER_BYTES + active_slot * slot_bytes;
        if off + slot_bytes > data.len() {
            bail!("truncated fb slot");
        }
        let mut ppm = Vec::with_capacity(32 + (w as usize) * (h as usize) * 3);
        ppm.extend_from_slice(format!("P6\n{w} {h}\n255\n").as_bytes());
        let px_bytes = &data[off..off + slot_bytes];
        for chunk in px_bytes.chunks_exact(4) {
            // XRGB8888 u32 LE bytes = [B, G, R, X] -> PPM expects [R, G, B]
            ppm.push(chunk[2]);
            ppm.push(chunk[1]);
            ppm.push(chunk[0]);
        }
        fs::write(out_ppm, ppm)?;
        Ok((w, h, seq))
    }
}

#[cfg(not(target_os = "linux"))]
mod imp {
    use anyhow::{bail, Result};
    use std::path::Path;

    pub fn serve(
        _sock_path: &Path,
        _fb_path: &Path,
        _input_sock_path: &Path,
        _touch_fifo_keeper: Option<&Path>,
        _width: u32,
        _height: u32,
    ) -> Result<()> {
        bail!("wayland-bridge is Linux-only")
    }

    pub fn dump_fb_ppm(_fb_path: &Path, _out_ppm: &Path) -> Result<(u32, u32, u64)> {
        bail!("screenshot is Linux-only")
    }
}

pub use imp::{dump_fb_ppm, serve};
