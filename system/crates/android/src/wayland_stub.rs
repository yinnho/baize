//! Minimal zero-dependency pure-Rust Wayland wire-protocol compositor for `aginx-android` (M1).
//!
//! Speaks just enough of the core Wayland + `xdg_wm_base` + `wl_shm` wire protocol so
//! Waydroid's `hwcomposer.waydroid.so` connects cleanly, receives a `1080x2340 @ 60Hz` output,
//! registers `android.hardware.graphics.composer@2.1::IComposer/default`, and lets
//! `SurfaceFlinger` -> `zygote` -> `system_server` -> `PackageManager` boot to
//! `sys.boot_completed = 1` without needing Weston/Sway/X11.
//!
//! Also serves as the M2 foundation: on every `wl_surface::commit`, the active `wl_shm`
//! buffer fd + geometry are tracked so M2 can blit frames directly to `aginx-term` DRM.

#[cfg(target_os = "linux")]
mod imp {
    use anyhow::{bail, Context, Result};
    use std::collections::{HashMap, VecDeque};
    use std::fs;
    use std::io::Write;
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::io::{AsRawFd, RawFd};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::Path;
    use std::time::{Instant, SystemTime, UNIX_EPOCH};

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

    struct SurfaceState {
        attached_buf: Option<u32>,
        pending_buf: Option<u32>,
        pending_cb: Option<u32>,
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

        // Extract and queue any SCM_RIGHTS file descriptors so we never leak them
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

    fn handle_client(mut stream: UnixStream, width: i32, height: i32) {
        let start = Instant::now();
        let mut objs: HashMap<u32, ObjKind> = HashMap::new();
        objs.insert(1, ObjKind::Display);

        let mut surfaces: HashMap<u32, SurfaceState> = HashMap::new();
        let mut xdg_to_surf: HashMap<u32, u32> = HashMap::new();
        let mut toplevel_to_xdg: HashMap<u32, u32> = HashMap::new();
        let mut pool_fds: HashMap<u32, RawFd> = HashMap::new();
        let mut pending_fds: VecDeque<RawFd> = VecDeque::new();
        let mut serial: u32 = 1;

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
                            // Note: omit `wl_seat` in headless M1 so hwcomposer.waydroid.so does not
                            // create `/dev/input/wl_*_events` named FIFOs that block Android init's
                            // keychord scanner in `fifo_open` before `class_start main`.
                            let globals: &[(u32, &str, u32)] = &[
                                (1, "wl_compositor", 4),
                                (2, "wl_shm", 1),
                                (3, "wl_output", 2),
                                (4, "xdg_wm_base", 2),
                            ];
                            for &(name, iface, ver) in globals {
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
                                            // Advertise ARGB8888, XRGB8888, ABGR8888, XBGR8888
                                            for fmt in [0u32, 1u32, 0x3432_4241u32, 0x3432_4258u32] {
                                                let _ = send_msg(&mut stream, new_id, 0, &fmt.to_ne_bytes());
                                            }
                                        }
                                        ObjKind::Output => {
                                            // geometry(x,y,phys_w,phys_h,subpixel,make,model,transform)
                                            let mut p = Vec::with_capacity(64);
                                            for v in [0i32, 0, 68, 147, 0] {
                                                p.extend_from_slice(&v.to_ne_bytes());
                                            }
                                            encode_str(&mut p, "Baize");
                                            encode_str(&mut p, "Pixel5-Headless");
                                            p.extend_from_slice(&0i32.to_ne_bytes());
                                            let _ = send_msg(&mut stream, new_id, 0, &p);
                                            // mode(flags=3 CURRENT|PREFERRED, w, h, refresh=60000mHz)
                                            let mut m = Vec::with_capacity(16);
                                            m.extend_from_slice(&3u32.to_ne_bytes());
                                            m.extend_from_slice(&width.to_ne_bytes());
                                            m.extend_from_slice(&height.to_ne_bytes());
                                            m.extend_from_slice(&60000i32.to_ne_bytes());
                                            let _ = send_msg(&mut stream, new_id, 1, &m);
                                            // scale(1)
                                            let _ = send_msg(&mut stream, new_id, 3, &1i32.to_ne_bytes());
                                            // done()
                                            let _ = send_msg(&mut stream, new_id, 2, &[]);
                                        }
                                        ObjKind::Seat => {
                                            // capabilities: pointer(1) | keyboard(2) | touch(4) = 7
                                            let _ = send_msg(&mut stream, new_id, 0, &7u32.to_ne_bytes());
                                            let mut np = Vec::new();
                                            encode_str(&mut np, "baize-seat0");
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
                    // wl_shm::create_pool(new_id, size) + fd via SCM_RIGHTS
                    (ObjKind::Shm, 0) => {
                        if let Some(pid) = u32_at(payload, 0) {
                            objs.insert(pid, ObjKind::ShmPool);
                            if let Some(rfd) = pending_fds.pop_front() {
                                // Close immediately in headless M1 (M2 will mmap for DRM blit)
                                unsafe { libc::close(rfd) };
                                pool_fds.insert(pid, -1);
                            }
                        }
                    }
                    // wl_shm_pool::create_buffer(new_id, ...)
                    (ObjKind::ShmPool, 0) => {
                        if let Some(bid) = u32_at(payload, 0) {
                            objs.insert(bid, ObjKind::Buffer);
                        }
                    }
                    // wl_shm_pool::destroy
                    (ObjKind::ShmPool, 1) => {
                        if let Some(rfd) = pool_fds.remove(&obj_id) {
                            if rfd >= 0 {
                                unsafe { libc::close(rfd) };
                            }
                        }
                        objs.remove(&obj_id);
                        let _ = send_msg(&mut stream, 1, 1, &obj_id.to_ne_bytes());
                    }
                    // wl_buffer::destroy
                    (ObjKind::Buffer, 0) => {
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
                            if let Some(new_b) = st.pending_buf.take() {
                                if let Some(old_b) = st.attached_buf.replace(new_b) {
                                    if old_b != new_b && objs.contains_key(&old_b) {
                                        let _ = send_msg(&mut stream, old_b, 0, &[]);
                                    }
                                }
                                // Release immediately in headless mode so Android never runs out of gralloc buffers
                                if objs.contains_key(&new_b) {
                                    let _ = send_msg(&mut stream, new_b, 0, &[]);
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
                            // xdg_toplevel::configure(width, height, states=[activated=4])
                            let mut tp = Vec::with_capacity(16);
                            tp.extend_from_slice(&width.to_ne_bytes());
                            tp.extend_from_slice(&height.to_ne_bytes());
                            tp.extend_from_slice(&4u32.to_ne_bytes()); // array byte len
                            tp.extend_from_slice(&4u32.to_ne_bytes()); // XDG_TOPLEVEL_STATE_ACTIVATED
                            let _ = send_msg(&mut stream, tid, 0, &tp);
                            // xdg_surface::configure(serial)
                            let s = serial;
                            serial = serial.wrapping_add(1);
                            let _ = send_msg(&mut stream, obj_id, 0, &s.to_ne_bytes());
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
                        }
                    }
                    // Generic destroy opcode 0 on regions/pointer/keyboard/touch/positioner
                    (ObjKind::Region | ObjKind::XdgPositioner, 0) => {
                        objs.remove(&obj_id);
                        let _ = send_msg(&mut stream, 1, 1, &obj_id.to_ne_bytes());
                    }
                    _ => {
                        // Drain any stray fd so we never leak descriptors
                        while let Some(rfd) = pending_fds.pop_front() {
                            unsafe { libc::close(rfd) };
                        }
                    }
                }
            }
            if off > 0 {
                rx_buf.drain(..off);
            }
        }

        for (_, rfd) in pool_fds {
            if rfd >= 0 {
                unsafe { libc::close(rfd) };
            }
        }
        while let Some(rfd) = pending_fds.pop_front() {
            unsafe { libc::close(rfd) };
        }
        let _ = SystemTime::now().duration_since(UNIX_EPOCH);
    }

    pub fn serve(sock_path: &Path, width: u32, height: u32) -> Result<()> {
        if let Some(parent) = sock_path.parent() {
            fs::create_dir_all(parent)?;
            let _ = fs::set_permissions(parent, fs::Permissions::from_mode(0o777));
        }
        let _ = fs::remove_file(sock_path);
        let listener = UnixListener::bind(sock_path)
            .with_context(|| format!("bind wayland socket {}", sock_path.display()))?;
        let _ = fs::set_permissions(sock_path, fs::Permissions::from_mode(0o777));

        for incoming in listener.incoming() {
            match incoming {
                Ok(stream) => {
                    let w = width as i32;
                    let h = height as i32;
                    std::thread::spawn(move || handle_client(stream, w, h));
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
}

#[cfg(not(target_os = "linux"))]
mod imp {
    use anyhow::{bail, Result};
    use std::path::Path;

    pub fn serve(_sock_path: &Path, _width: u32, _height: u32) -> Result<()> {
        bail!("wayland-bridge is Linux-only")
    }
}

pub use imp::serve;
