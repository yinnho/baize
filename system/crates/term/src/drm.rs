// DRM dumb-buffer scanout, faithful port of bootcard.c's proven msm_drm
// 4.19 path (raw ioctls, no libdrm). Quirks preserved:
//  - zero count_fbs/count_encoders on the second GETRESOURCES
//  - skip connectors without modes or with connector_type 0
//  - prefer DSI (type 16); fall back to first compatible encoder when the
//    previous master released the binding (encoder_id reads 0)
//  - the FIRST frame must be painted before SETCRTC: this panel snapshots
//    the fb contents at mode-set time (set-then-paint = black screen with
//    backlight on, observed 2026-08-28)
//  - PAGE_FLIP refused => re-SETCRTC re-latch fallback
#![allow(non_camel_case_types)]

use std::fs::{File, OpenOptions};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::io::{AsRawFd, RawFd};
use std::time::Duration;

const DRM_IOCTL_BASE: u32 = b'd' as u32;
const _IOC_READ: u32 = 2;
const _IOC_WRITE: u32 = 1;
const fn iow<T>(nr: u32) -> u32 {
    (_IOC_WRITE << 30)
        | ((std::mem::size_of::<T>() as u32) << 16)
        | (DRM_IOCTL_BASE << 8)
        | nr
}
const fn iowr<T>(nr: u32) -> u32 {
    ((_IOC_READ | _IOC_WRITE) << 30)
        | ((std::mem::size_of::<T>() as u32) << 16)
        | (DRM_IOCTL_BASE << 8)
        | nr
}
const fn io(nr: u32) -> u32 {
    (DRM_IOCTL_BASE << 8) | nr
}

#[repr(C)]
#[derive(Default)]
struct drm_mode_card_res {
    fb_id_ptr: u64,
    crtc_id_ptr: u64,
    connector_id_ptr: u64,
    encoder_id_ptr: u64,
    count_fbs: u32,
    count_crtcs: u32,
    count_connectors: u32,
    count_encoders: u32,
    min_width: u32,
    max_width: u32,
    min_height: u32,
    max_height: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct drm_mode_modeinfo {
    pub clock: u32,
    pub hdisplay: u16,
    pub hsync_start: u16,
    pub hsync_end: u16,
    pub htotal: u16,
    pub hskew: u16,
    pub vdisplay: u16,
    pub vsync_start: u16,
    pub vsync_end: u16,
    pub vtotal: u16,
    pub vscan: u16,
    pub vrefresh: u32,
    pub flags: u32,
    pub r#type: u32,
    pub name: [u8; 32],
}

#[repr(C)]
#[derive(Default)]
struct drm_mode_crtc {
    set_connectors_ptr: u64,
    count_connectors: u32,
    crtc_id: u32,
    fb_id: u32,
    x: u32,
    y: u32,
    gamma_size: u32,
    mode_valid: u32,
    mode: drm_mode_modeinfo,
}

#[repr(C)]
#[derive(Default)]
struct drm_mode_get_connector {
    encoders_ptr: u64,
    modes_ptr: u64,
    props_ptr: u64,
    prop_values_ptr: u64,
    count_modes: i32,
    count_props: i32,
    count_encoders: i32,
    encoder_id: u32,
    connector_id: u32,
    connector_type: u32,
    connector_type_id: u32,
    pad: u32,
}

#[repr(C)]
#[derive(Default)]
struct drm_mode_get_encoder {
    encoder_id: u32,
    encoder_type: u32,
    crtc_id: u32,
    possible_crtcs: u32,
    possible_clones: u32,
}

#[repr(C)]
#[derive(Default)]
struct drm_mode_create_dumb {
    height: u32,
    width: u32,
    bpp: u32,
    flags: u32,
    handle: u32,
    pitch: u32,
    size: u64,
}

#[repr(C)]
#[derive(Default)]
struct drm_mode_map_dumb {
    handle: u32,
    pad: u32,
    offset: u64,
}

#[repr(C)]
#[derive(Default)]
struct drm_mode_fb_cmd2 {
    fb_id: u32,
    width: u32,
    height: u32,
    pixel_format: u32,
    flags: u32,
    handles: [u32; 4],
    pitches: [u32; 4],
    offsets: [u32; 4],
    modifier: [u64; 4],
}

#[repr(C)]
#[derive(Default)]
struct drm_mode_crtc_page_flip {
    crtc_id: u32,
    fb_id: u32,
    flags: u32,
    reserved: u32,
    user_data: u64,
}

/* kernel header for the flip-completion event (drm.h drm_event_vblank):
 * the read buffer is a chain of {type,length} records */
#[repr(C)]
#[derive(Default)]
struct drm_event_vblank {
    typ: u32,
    len: u32,
    user_data: u64,
    _tv_sec: u32,
    _tv_usec: u32,
    _sequence: u32,
    _crtc_id: u32,
}

#[repr(C)]
#[derive(Default)]
struct drm_prime_handle {
    handle: u32,
    flags: u32,
    fd: i32,
}

#[repr(C)]
#[derive(Default)]
struct drm_gem_close {
    handle: u32,
    pad: u32,
}

#[repr(C)]
#[derive(Default)]
struct drm_set_client_cap {
    capability: u64,
    value: u64,
}

#[repr(C)]
#[derive(Default)]
struct drm_mode_get_plane_res {
    plane_id_ptr: u64,
    count_planes: u32,
    pad: u32,
}

#[repr(C)]
#[derive(Default)]
struct drm_mode_get_plane {
    plane_id: u32,
    crtc_id: u32,
    fb_id: u32,
    possible_crtcs: u32,
    gamma_size: u32,
    count_format_types: u32,
    format_type_ptr: u64,
}

#[repr(C)]
#[derive(Default)]
struct drm_mode_obj_get_properties {
    props_ptr: u64,
    prop_values_ptr: u64,
    count_props: u32,
    obj_id: u32,
    obj_type: u32,
    pad: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct drm_mode_get_property {
    values_ptr: u64,
    enum_blob_ptr: u64,
    prop_id: u32,
    flags: u32,
    name: [u8; 32],
    count_values: u32,
    count_enum_blobs: u32,
}
impl Default for drm_mode_get_property {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
struct drm_mode_property_enum {
    value: u64,
    name: [u8; 32],
}
impl Default for drm_mode_property_enum {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}

#[repr(C)]
#[derive(Default)]
struct drm_mode_atomic {
    flags: u32,
    count_objs: u32,
    objs_ptr: u64,
    count_props_ptr: u64,
    props_ptr: u64,
    prop_values_ptr: u64,
    reserved: u64,
    user_data: u64,
}

const DRM_IOCTL_GEM_CLOSE: u32 = iow::<drm_gem_close>(0x09);
const DRM_IOCTL_SET_CLIENT_CAP: u32 = iow::<drm_set_client_cap>(0x0D);
const DRM_IOCTL_PRIME_FD_TO_HANDLE: u32 = iowr::<drm_prime_handle>(0x2E);
const DRM_IOCTL_MODE_GETRESOURCES: u32 = iowr::<drm_mode_card_res>(0xA0);
const DRM_IOCTL_MODE_SETCRTC: u32 = iowr::<drm_mode_crtc>(0xA2);
const DRM_IOCTL_MODE_GETENCODER: u32 = iowr::<drm_mode_get_encoder>(0xA6);
const DRM_IOCTL_MODE_GETCONNECTOR: u32 = iowr::<drm_mode_get_connector>(0xA7);
const DRM_IOCTL_MODE_GETPROPERTY: u32 = iowr::<drm_mode_get_property>(0xAA);
const DRM_IOCTL_MODE_RMFB: u32 = iowr::<u32>(0xAF);
const DRM_IOCTL_MODE_PAGE_FLIP: u32 = iowr::<drm_mode_crtc_page_flip>(0xB0);
const DRM_IOCTL_MODE_CREATE_DUMB: u32 = iowr::<drm_mode_create_dumb>(0xB2);
const DRM_IOCTL_MODE_MAP_DUMB: u32 = iowr::<drm_mode_map_dumb>(0xB3);
const DRM_IOCTL_MODE_GETPLANERESOURCES: u32 = iowr::<drm_mode_get_plane_res>(0xB5);
const DRM_IOCTL_MODE_GETPLANE: u32 = iowr::<drm_mode_get_plane>(0xB6);
const DRM_IOCTL_MODE_ADDFB2: u32 = iowr::<drm_mode_fb_cmd2>(0xB8);
const DRM_IOCTL_MODE_OBJ_GETPROPERTIES: u32 = iowr::<drm_mode_obj_get_properties>(0xB9);
const DRM_IOCTL_MODE_ATOMIC: u32 = iowr::<drm_mode_atomic>(0xBC);
const DRM_IOCTL_SET_MASTER: u32 = io(0x1e);

const DRM_CLIENT_CAP_UNIVERSAL_PLANES: u64 = 2;
const DRM_CLIENT_CAP_ATOMIC: u64 = 3;
const DRM_MODE_OBJECT_PLANE: u32 = 0xEEEE_EEEE;

const DRM_FORMAT_XRGB8888: u32 = 0x3432_5258; // 'XR24'
pub const DRM_FORMAT_ARGB8888: u32 = 0x3432_5241; // 'AR24'
pub const DRM_FORMAT_NV12: u32 = 0x3231_564E; // 'NV12'

const DRM_MODE_FB_MODIFIERS: u32 = 0x02;
const DRM_MODE_PAGE_FLIP_EVENT: u32 = 0x01;
const DRM_MODE_ATOMIC_TEST_ONLY: u32 = 0x0100;
const DRM_MODE_ATOMIC_NONBLOCK: u32 = 0x0200;
const DRM_EVENT_VBLANK: u32 = 0x01;
const DRM_EVENT_FLIP_COMPLETE: u32 = 0x02;
const FLIP_MAGIC: u64 = 0xA61B_7E5D_C0DE;

/// Kernel DRM framebuffer + GEM handle imported from a PRIME DMA-BUF fd.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImportedDmaBuf {
    pub fb_id: u32,
    pub handle: u32,
}

/// Kernel DRM framebuffer imported from a V4L2 NV12 / NV12M PRIME DMA-BUF.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImportedNv12Fb {
    pub fb_id: u32,
    pub handles: [u32; 2],
    pub handle_count: u8,
}

#[derive(Debug, Clone, Copy, Default)]
struct AtomicPlane {
    id: u32,
    prop_fb_id: u32,
    prop_crtc_id: u32,
    prop_src_x: u32,
    prop_src_y: u32,
    prop_src_w: u32,
    prop_src_h: u32,
    prop_crtc_x: u32,
    prop_crtc_y: u32,
    prop_crtc_w: u32,
    prop_crtc_h: u32,
    prop_zpos: u32,
    prop_rotation: u32,
    prop_alpha: u32,
    alpha_max: u64, // 0xFFFF on mainline DRM, 255 on Qualcomm SDE KMS
    prop_blend_op: u32,
    blend_opaque_val: Option<u64>,
    blend_coverage_val: Option<u64>,
    prop_color_encoding: u32,
    rot_0_val: u64,
    rot_90_val: u64,
    rot_270_val: u64,
    color_bt601_val: Option<u64>,
    color_bt709_val: Option<u64>,
    supports_nv12: bool,
    supports_ar24: bool,
    plane_type: u64, // 0 = Overlay, 1 = Primary, 2 = Cursor
}

struct AtomicOverlayState {
    primary: AtomicPlane,
    video: AtomicPlane,
    hud: Option<AtomicPlane>,
    black_fb: u32,
    black_handle: u32,
    hud_fb: [u32; 2],
    hud_handle: [u32; 2],
    hud_maps: [*mut u32; 2],
    hud_pitch_px: usize,
    hud_map_len: usize,
    hud_cur: usize,
    active: bool,
    tested_rot0_ok: bool,
    tested_rot90_ok: bool,
    ext_rot90_val: Option<u64>,
}

pub struct Drm {
    file: File,
    pub width: u32,
    pub height: u32,
    pitch_px: usize,
    fb: [u32; 2],
    maps: [*mut u32; 2],
    map_len: usize,
    cur: usize,
    flip_ok: bool,
    flip_pending: bool,
    pending_next: usize,
    active_external_fb: Option<u32>,
    pending_external_fb: Option<u32>,
    crtc_id: u32,
    conn_id: u32,
    mode: drm_mode_modeinfo,
    atomic: Option<AtomicOverlayState>,
}

fn kmsg(s: &str) {
    if let Ok(mut f) = OpenOptions::new().write(true).open("/dev/kmsg") {
        use std::io::Write;
        let _ = f.write_all(s.as_bytes());
    }
}

impl Drm {
    /// Retry DRM bring-up for up to ~10 min: msm_drm + the DSI panel take
    /// ~60 s after rcS (bootcard used the same 300x2s wait). 开机剧情
    /// v2/#246: bootcard 还在演时 SET_MASTER 失败（交接常态）静默 250ms
    /// 快轮询——bootcard 一退 ≤250ms relight。**任何** SET_MASTER 失败都
    /// 算 master busy：本机 msm_drm 4.19 在已有 master 时返回的是
    /// EINVAL 而非 EBUSY（2026-09-08 /tmp/drmprobe 实测 errno=22），只认
    /// EBUSY 会让实例以非 master 身份穿透到 SETCRTC 才死——每轮 boot
    /// 2s 一次 crash-loop 直到 bootcard 退场（v3 收据 0.77s 黑拍的真
    /// 机制是这条重生循环的运气值，不是快轮询）。其余失败（DRM 真没
    /// 起）才 kmsg + 2s 慢等照旧。
    pub fn wait_up() -> Result<Drm, String> {
        for _ in 0..600 {
            match Self::prepare() {
                Ok(d) => return Ok(d),
                Err(e) => {
                    if e == "master busy" {
                        std::thread::sleep(Duration::from_millis(250));
                    } else {
                        kmsg(&format!("aginx-term: drm not ready ({e})\n"));
                        std::thread::sleep(Duration::from_secs(2));
                    }
                }
            }
        }
        Err("DRM never came up".into())
    }

    fn prepare() -> Result<Drm, String> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(libc::O_CLOEXEC)
            .open("/dev/dri/card0")
            .map_err(|e| format!("open card0: {e}"))?;
        let fd = file.as_raw_fd();
        // 开机剧情: 已有 master（bootcard/上一代 term 在役）= 交接常态，
        // 非故障——任何 SET_MASTER 失败都早退快轮询，不空走 GETRESOURCES
        // （本机 EINVAL 而非 EBUSY，见 wait_up 注释）。
        if unsafe { libc::ioctl(fd, DRM_IOCTL_SET_MASTER as _) } != 0 {
            return Err("master busy".into());
        }

        let mut res = drm_mode_card_res::default();
        if unsafe { libc::ioctl(fd, DRM_IOCTL_MODE_GETRESOURCES as _, &mut res) } != 0 {
            return Err("GETRESOURCES #1 failed".into());
        }
        let mut crtcs = [0u32; 16];
        let mut conns = [0u32; 16];
        res.count_crtcs = res.count_crtcs.min(16);
        res.count_connectors = res.count_connectors.min(16);
        res.crtc_id_ptr = crtcs.as_mut_ptr() as u64;
        res.connector_id_ptr = conns.as_mut_ptr() as u64;
        // msm_drm rejects a second GETRESOURCES if count_fbs/encoders are
        // nonzero but their pointers are null — zero those counts too.
        res.count_fbs = 0;
        res.count_encoders = 0;
        if unsafe { libc::ioctl(fd, DRM_IOCTL_MODE_GETRESOURCES as _, &mut res) } != 0 {
            return Err("GETRESOURCES #2 failed".into());
        }

        let mut conn_id = 0u32;
        let mut enc_id = 0u32;
        let mut mode = drm_mode_modeinfo::default();
        for i in 0..res.count_connectors {
            let mut gc = drm_mode_get_connector::default();
            let mut modes = [drm_mode_modeinfo::default(); 8];
            let mut encs = [0u64; 8];
            gc.connector_id = conns[i as usize];
            gc.encoders_ptr = encs.as_mut_ptr() as u64;
            gc.count_encoders = 8;
            gc.modes_ptr = modes.as_mut_ptr() as u64;
            gc.count_modes = 8;
            if unsafe { libc::ioctl(fd, DRM_IOCTL_MODE_GETCONNECTOR as _, &mut gc) } != 0 {
                continue;
            }
            if gc.count_modes < 1 || gc.connector_type == 0 {
                continue;
            }
            // When the previous master exited, encoder_id reads 0 even though
            // the connector still lists compatible encoders — fall back to
            // the first; SETCRTC rebinds it.
            let e = if gc.encoder_id != 0 {
                gc.encoder_id
            } else if gc.count_encoders > 0 {
                encs[0] as u32
            } else {
                0
            };
            if e == 0 {
                continue;
            }
            if conn_id == 0 || gc.connector_type == 16 {
                conn_id = conns[i as usize];
                enc_id = e;
                mode = modes[0];
                if gc.connector_type == 16 {
                    break;
                }
            }
        }
        if conn_id == 0 {
            return Err("no usable connector".into());
        }

        let mut crtc_id = 0u32;
        let mut crtc_idx = 0u32;
        let mut ge = drm_mode_get_encoder {
            encoder_id: enc_id,
            ..Default::default()
        };
        if unsafe { libc::ioctl(fd, DRM_IOCTL_MODE_GETENCODER as _, &mut ge) } == 0 {
            if ge.crtc_id != 0 {
                crtc_id = ge.crtc_id;
                for c in 0..res.count_crtcs {
                    if crtcs[c as usize] == crtc_id {
                        crtc_idx = c;
                        break;
                    }
                }
            } else {
                for c in 0..res.count_crtcs {
                    if ge.possible_crtcs & (1 << c) != 0 {
                        crtc_id = crtcs[c as usize];
                        crtc_idx = c;
                        break;
                    }
                }
            }
        }
        if crtc_id == 0 {
            return Err(format!("no crtc for enc {enc_id}"));
        }

        // Probe Atomic KMS + Universal Planes (device-blind; gracefully None on legacy kernels)
        let atomic = probe_atomic_planes(fd, crtc_idx);

        let mut fb = [0u32; 2];
        let mut maps = [std::ptr::null_mut::<u32>(); 2];
        let mut pitch_px = 0usize;
        let mut map_len = 0usize;
        for b in 0..2 {
            let mut dumb = drm_mode_create_dumb {
                width: mode.hdisplay as u32,
                height: mode.vdisplay as u32,
                bpp: 32,
                ..Default::default()
            };
            if unsafe { libc::ioctl(fd, DRM_IOCTL_MODE_CREATE_DUMB as _, &mut dumb) } != 0 {
                return Err("CREATE_DUMB failed".into());
            }
            let mut fb2 = drm_mode_fb_cmd2 {
                width: mode.hdisplay as u32,
                height: mode.vdisplay as u32,
                pixel_format: DRM_FORMAT_XRGB8888,
                handles: [dumb.handle, 0, 0, 0],
                pitches: [dumb.pitch, 0, 0, 0],
                ..Default::default()
            };
            if unsafe { libc::ioctl(fd, DRM_IOCTL_MODE_ADDFB2 as _, &mut fb2) } != 0 {
                return Err("ADDFB2 failed".into());
            }
            let mut map = drm_mode_map_dumb {
                handle: dumb.handle,
                ..Default::default()
            };
            if unsafe { libc::ioctl(fd, DRM_IOCTL_MODE_MAP_DUMB as _, &mut map) } != 0 {
                return Err("MAP_DUMB failed".into());
            }
            let m = unsafe {
                libc::mmap(
                    std::ptr::null_mut(),
                    dumb.size as usize,
                    libc::PROT_READ | libc::PROT_WRITE,
                    libc::MAP_SHARED,
                    fd,
                    map.offset as i64,
                )
            };
            if m == libc::MAP_FAILED {
                return Err("mmap dumb failed".into());
            }
            fb[b] = fb2.fb_id;
            maps[b] = m as *mut u32;
            pitch_px = dumb.pitch as usize / 4;
            map_len = dumb.size as usize;
        }

        Ok(Drm {
            file,
            width: mode.hdisplay as u32,
            height: mode.vdisplay as u32,
            pitch_px,
            fb,
            maps,
            map_len,
            cur: 0,
            flip_ok: true,
            flip_pending: false,
            pending_next: 0,
            active_external_fb: None,
            pending_external_fb: None,
            crtc_id,
            conn_id,
            mode,
            atomic,
        })
    }

    fn modeset(&self, fb_id: u32) -> Result<(), String> {
        let fd = self.file.as_raw_fd();
        let conn_list = [self.conn_id];
        let mut sc = drm_mode_crtc {
            set_connectors_ptr: conn_list.as_ptr() as u64,
            count_connectors: 1,
            crtc_id: self.crtc_id,
            fb_id,
            x: 0,
            y: 0,
            gamma_size: 0,
            mode_valid: 1,
            mode: self.mode,
        };
        let mut rc = unsafe { libc::ioctl(fd, DRM_IOCTL_MODE_SETCRTC as _, &mut sc) };
        if rc != 0 {
            sc.set_connectors_ptr = 0;
            sc.count_connectors = 0;
            rc = unsafe { libc::ioctl(fd, DRM_IOCTL_MODE_SETCRTC as _, &mut sc) };
        }
        if rc != 0 {
            return Err("SETCRTC failed".into());
        }
        Ok(())
    }

    /// Call AFTER painting the first frame into back_buf(): this panel
    /// snapshots fb contents at mode-set time, so the modeset must latch
    /// the buffer we just painted.
    pub fn initial_modeset(&mut self) -> Result<(), String> {
        let next = 1 - self.cur;
        self.modeset(self.fb[next])?;
        self.cur = next;
        Ok(())
    }

    /// Complete any in-flight `DRM_IOCTL_MODE_PAGE_FLIP` before touching the
    /// next back buffer, changing DPMS, or tearing down mappings. Deferring the
    /// vblank wait until the NEXT frame's draw lets the 16–30ms DSI panel
    /// transfer overlap completely with decode / `poll()` while still preserving
    /// strict kmscube tear-free discipline (never writing into the active
    /// scanout buffer).
    pub fn finish_pending_flip(&mut self) {
        if !self.flip_pending {
            return;
        }
        self.wait_flip(FLIP_MAGIC);
        if let Some(ext) = self.pending_external_fb.take() {
            self.active_external_fb = Some(ext);
        } else {
            self.cur = self.pending_next;
            self.active_external_fb = None;
        }
        self.flip_pending = false;
    }

    /// Import an external `XRGB8888` DMA-BUF fd into this DRM device as a scanout framebuffer
    /// (`DRM_IOCTL_PRIME_FD_TO_HANDLE` + `DRM_IOCTL_MODE_ADDFB2`).
    pub fn import_dmabuf(
        &self,
        dmabuf_fd: RawFd,
        width: u32,
        height: u32,
        stride: u32,
        modifier: u64,
    ) -> Result<ImportedDmaBuf, String> {
        let fd = self.file.as_raw_fd();
        let mut prime = drm_prime_handle {
            handle: 0,
            flags: 0,
            fd: dmabuf_fd,
        };
        if unsafe { libc::ioctl(fd, DRM_IOCTL_PRIME_FD_TO_HANDLE as _, &mut prime) } != 0
            || prime.handle == 0
        {
            return Err(format!(
                "PRIME_FD_TO_HANDLE failed: {}",
                std::io::Error::last_os_error()
            ));
        }

        let mut fb2 = drm_mode_fb_cmd2 {
            width,
            height,
            pixel_format: DRM_FORMAT_XRGB8888,
            flags: if modifier != 0 { DRM_MODE_FB_MODIFIERS } else { 0 },
            handles: [prime.handle, 0, 0, 0],
            pitches: [stride, 0, 0, 0],
            offsets: [0; 4],
            modifier: [modifier, 0, 0, 0],
            fb_id: 0,
        };
        let mut rc = unsafe { libc::ioctl(fd, DRM_IOCTL_MODE_ADDFB2 as _, &mut fb2) };
        if rc != 0 && modifier == 0 {
            // Retry with explicit DRM_MODE_FB_MODIFIERS + LINEAR(0) if kernel prefers modifier flag.
            fb2.flags = DRM_MODE_FB_MODIFIERS;
            rc = unsafe { libc::ioctl(fd, DRM_IOCTL_MODE_ADDFB2 as _, &mut fb2) };
        }
        if rc != 0 || fb2.fb_id == 0 {
            let err = std::io::Error::last_os_error();
            let mut close = drm_gem_close {
                handle: prime.handle,
                pad: 0,
            };
            unsafe {
                libc::ioctl(fd, DRM_IOCTL_GEM_CLOSE as _, &mut close);
            }
            return Err(format!(
                "ADDFB2(dmabuf {width}x{height} stride={stride} mod={modifier:#x}) failed: {err}"
            ));
        }
        Ok(ImportedDmaBuf {
            fb_id: fb2.fb_id,
            handle: prime.handle,
        })
    }

    /// Release an imported DMA-BUF framebuffer + GEM handle cleanly. If the CRTC is currently
    /// scanning out this buffer, re-latches our internal dumb buffer first so scanout never drops.
    pub fn destroy_dmabuf(&mut self, imported: ImportedDmaBuf) {
        self.finish_pending_flip();
        if self.active_external_fb == Some(imported.fb_id) {
            if self.modeset(self.fb[self.cur]).is_ok() {
                self.active_external_fb = None;
            }
        }
        let fd = self.file.as_raw_fd();
        let mut fb_id = imported.fb_id;
        unsafe {
            libc::ioctl(fd, DRM_IOCTL_MODE_RMFB as _, &mut fb_id);
        }
        let mut close = drm_gem_close {
            handle: imported.handle,
            pad: 0,
        };
        unsafe {
            libc::ioctl(fd, DRM_IOCTL_GEM_CLOSE as _, &mut close);
        }
    }

    /// Import a V4L2 NV12 (single-plane) or NV12M (2-plane) DMA-BUF fd into this DRM device
    /// as a hardware-scannable `DRM_FORMAT_NV12` framebuffer (`ADDFB2`).
    pub fn import_nv12_dmabuf(
        &self,
        y_fd: RawFd,
        uv_fd: RawFd,
        coded_w: u32,
        coded_h: u32,
        y_stride: u32,
        uv_offset: u32,
        uv_stride: u32,
    ) -> Result<ImportedNv12Fb, String> {
        if y_fd < 0 {
            return Err("NV12 DMA-BUF fd 无效".into());
        }
        let fd = self.file.as_raw_fd();
        let mut p0 = drm_prime_handle {
            handle: 0,
            flags: 0,
            fd: y_fd,
        };
        if unsafe { libc::ioctl(fd, DRM_IOCTL_PRIME_FD_TO_HANDLE as _, &mut p0) } != 0
            || p0.handle == 0
        {
            return Err(format!(
                "PRIME_FD_TO_HANDLE(NV12 Y) failed: {}",
                std::io::Error::last_os_error()
            ));
        }
        let (h_uv, handle_count) = if uv_fd >= 0 && uv_fd != y_fd {
            let mut p1 = drm_prime_handle {
                handle: 0,
                flags: 0,
                fd: uv_fd,
            };
            if unsafe { libc::ioctl(fd, DRM_IOCTL_PRIME_FD_TO_HANDLE as _, &mut p1) } != 0
                || p1.handle == 0
            {
                let err = std::io::Error::last_os_error();
                let mut close = drm_gem_close {
                    handle: p0.handle,
                    pad: 0,
                };
                unsafe {
                    libc::ioctl(fd, DRM_IOCTL_GEM_CLOSE as _, &mut close);
                }
                return Err(format!("PRIME_FD_TO_HANDLE(NV12 UV) failed: {err}"));
            }
            (p1.handle, 2u8)
        } else {
            (p0.handle, 1u8)
        };

        let mut fb2 = drm_mode_fb_cmd2 {
            width: coded_w,
            height: coded_h,
            pixel_format: DRM_FORMAT_NV12,
            flags: 0,
            handles: [p0.handle, h_uv, 0, 0],
            pitches: [y_stride, uv_stride, 0, 0],
            offsets: [0, if handle_count == 1 { uv_offset } else { 0 }, 0, 0],
            modifier: [0; 4],
            fb_id: 0,
        };
        let mut rc = unsafe { libc::ioctl(fd, DRM_IOCTL_MODE_ADDFB2 as _, &mut fb2) };
        if rc != 0 {
            // Some kernels require DRM_MODE_FB_MODIFIERS even for DRM_FORMAT_MOD_LINEAR (0)
            fb2.flags = DRM_MODE_FB_MODIFIERS;
            rc = unsafe { libc::ioctl(fd, DRM_IOCTL_MODE_ADDFB2 as _, &mut fb2) };
        }
        if rc != 0 || fb2.fb_id == 0 {
            let err = std::io::Error::last_os_error();
            let mut c0 = drm_gem_close {
                handle: p0.handle,
                pad: 0,
            };
            unsafe {
                libc::ioctl(fd, DRM_IOCTL_GEM_CLOSE as _, &mut c0);
            }
            if handle_count == 2 && h_uv != p0.handle {
                let mut c1 = drm_gem_close {
                    handle: h_uv,
                    pad: 0,
                };
                unsafe {
                    libc::ioctl(fd, DRM_IOCTL_GEM_CLOSE as _, &mut c1);
                }
            }
            return Err(format!(
                "ADDFB2(NV12 {coded_w}x{coded_h} stride={y_stride} uv_off={uv_offset}) failed: {err}"
            ));
        }
        Ok(ImportedNv12Fb {
            fb_id: fb2.fb_id,
            handles: [p0.handle, if handle_count == 2 { h_uv } else { 0 }],
            handle_count,
        })
    }

    pub fn destroy_nv12_dmabuf(&mut self, imported: ImportedNv12Fb) {
        self.finish_pending_flip();
        let fd = self.file.as_raw_fd();
        let mut fb_id = imported.fb_id;
        unsafe {
            libc::ioctl(fd, DRM_IOCTL_MODE_RMFB as _, &mut fb_id);
        }
        let mut c0 = drm_gem_close {
            handle: imported.handles[0],
            pad: 0,
        };
        unsafe {
            libc::ioctl(fd, DRM_IOCTL_GEM_CLOSE as _, &mut c0);
        }
        if imported.handle_count >= 2 && imported.handles[1] != 0 && imported.handles[1] != imported.handles[0] {
            let mut c1 = drm_gem_close {
                handle: imported.handles[1],
                pad: 0,
            };
            unsafe {
                libc::ioctl(fd, DRM_IOCTL_GEM_CLOSE as _, &mut c1);
            }
        }
    }

    /// True if this DRM display controller supports zero-copy Atomic NV12 overlay scanout.
    pub fn supports_nv12_overlay(&self) -> bool {
        self.atomic.is_some()
    }

    /// True if the hardware NV12 video plane advertises native 90° inline rotation.
    pub fn supports_nv12_hw_rotate90(&self) -> bool {
        self.atomic
            .as_ref()
            .map(|a| a.video.rot_90_val != 0)
            .unwrap_or(false)
    }

    /// Lazily allocate the pure-black primary backdrop + double-buffered ARGB8888 HUD planes.
    fn ensure_overlay_fbs(&mut self) -> Result<(), String> {
        let fd = self.file.as_raw_fd();
        let w = self.width;
        let h = self.height;
        let Some(ref mut ov) = self.atomic else {
            return Err("DRM Atomic NV12 Overlay 不可用".into());
        };
        if ov.black_fb == 0 {
            let (fb_id, handle, ptr, _pitch, len) = create_dumb_fb(fd, w, h, DRM_FORMAT_XRGB8888)?;
            unsafe {
                std::ptr::write_bytes(ptr as *mut u8, 0, len);
                libc::munmap(ptr as *mut libc::c_void, len);
            }
            ov.black_fb = fb_id;
            ov.black_handle = handle;
        }
        if ov.hud.is_some() && ov.hud_fb[0] == 0 {
            for b in 0..2 {
                let (fb_id, handle, ptr, pitch_px, len) = match create_dumb_fb(
                    fd,
                    w,
                    h,
                    DRM_FORMAT_ARGB8888,
                ) {
                    Ok(v) => v,
                    Err(e) => {
                        // Roll back slot 0 if slot 1 allocation failed so hud_fb/hud_maps stay consistent.
                        if b == 1 {
                            if !ov.hud_maps[0].is_null() && ov.hud_map_len > 0 {
                                unsafe {
                                    libc::munmap(ov.hud_maps[0] as *mut libc::c_void, ov.hud_map_len);
                                }
                            }
                            if ov.hud_fb[0] != 0 {
                                let mut id = ov.hud_fb[0];
                                unsafe { libc::ioctl(fd, DRM_IOCTL_MODE_RMFB as _, &mut id); }
                            }
                            if ov.hud_handle[0] != 0 {
                                let mut gc = drm_gem_close {
                                    handle: ov.hud_handle[0],
                                    pad: 0,
                                };
                                unsafe { libc::ioctl(fd, DRM_IOCTL_GEM_CLOSE as _, &mut gc); }
                            }
                            ov.hud_fb = [0; 2];
                            ov.hud_handle = [0; 2];
                            ov.hud_maps = [std::ptr::null_mut(); 2];
                            ov.hud_map_len = 0;
                        }
                        return Err(e);
                    }
                };
                unsafe {
                    std::ptr::write_bytes(ptr as *mut u8, 0, len);
                }
                ov.hud_fb[b] = fb_id;
                ov.hud_handle[b] = handle;
                ov.hud_maps[b] = ptr;
                ov.hud_pitch_px = pitch_px;
                ov.hud_map_len = len;
            }
        }
        Ok(())
    }

    /// Writable back buffer (`ARGB8888`, `0x0000_0000` = fully transparent) for the HUD overlay plane.
    pub fn hud_back_buf(&mut self) -> Option<(&mut [u32], usize)> {
        self.finish_pending_flip();
        if self.ensure_overlay_fbs().is_err() {
            return None;
        }
        let ov = self.atomic.as_mut()?;
        let next = 1 - ov.hud_cur;
        if ov.hud.is_none() || ov.hud_maps[next].is_null() {
            return None;
        }
        let pitch_px = ov.hud_pitch_px;
        let pixels = pitch_px.checked_mul(self.height as usize)?;
        if pixels.checked_mul(4)? > ov.hud_map_len {
            return None;
        }
        let slice = unsafe { std::slice::from_raw_parts_mut(ov.hud_maps[next], pixels) };
        Some((slice, pitch_px))
    }

    /// Commit a zero-copy Atomic multi-plane frame:
    /// - `primary` (z=0): pure black backdrop (guarantees OLED black letterbox bars on every SoC)
    /// - `video` (z=1): hardware-scaled `NV12` DMA-BUF video plane (zero CPU pixel copy!)
    /// - `hud` (z=2): transparent `ARGB8888` HUD overlay (disabled when `hud_visible == false`)
    #[allow(clippy::too_many_arguments)]
    pub fn present_video_overlay(
        &mut self,
        video_fb_id: u32,
        src_x: u32,
        src_y: u32,
        src_w: u32,
        src_h: u32,
        dst_x: u32,
        dst_y: u32,
        dst_w: u32,
        dst_h: u32,
        bt709: bool,
        rotate_90: bool,
        hud_visible: bool,
        flip_hud_buf: bool,
    ) -> Result<(), String> {
        self.finish_pending_flip();
        self.ensure_overlay_fbs()?;
        let fd = self.file.as_raw_fd();
        let crtc_id = self.crtc_id;
        let sw = self.width;
        let sh = self.height;
        let ov = self.atomic.as_mut().ok_or("DRM Atomic 不可用")?;
        let hud_next = if flip_hud_buf { 1 - ov.hud_cur } else { ov.hud_cur };
        let hud_fb = if hud_visible && ov.hud.is_some() {
            ov.hud_fb[hud_next]
        } else {
            0
        };

        let mut builder = AtomicCommitBuilder::new();
        // 1. Primary plane -> solid black full-screen backdrop at zpos=0
        builder.push_plane_active(
            &ov.primary,
            ov.black_fb,
            crtc_id,
            0,
            0,
            sw,
            sh,
            0,
            0,
            sw,
            sh,
            Some(0),
            if ov.primary.rot_0_val != 0 { Some(ov.primary.rot_0_val) } else { None },
            None,
            ov.primary.blend_opaque_val,
        );
        // 2. Video plane -> zero-copy NV12 DMA-BUF at zpos=1
        let rot_val = if rotate_90 && ov.video.rot_90_val != 0 {
            Some(ov.video.rot_90_val)
        } else if ov.video.rot_0_val != 0 {
            Some(ov.video.rot_0_val)
        } else {
            None
        };
        let color_val = if bt709 {
            ov.video.color_bt709_val
        } else {
            ov.video.color_bt601_val
        };
        builder.push_plane_active(
            &ov.video,
            video_fb_id,
            crtc_id,
            src_x,
            src_y,
            src_w,
            src_h,
            dst_x,
            dst_y,
            dst_w,
            dst_h,
            Some(1),
            rot_val,
            color_val,
            ov.video.blend_opaque_val,
        );
        // 3. Optional transparent ARGB8888 HUD overlay plane at zpos=2
        if let Some(ref hud) = ov.hud {
            if hud_fb != 0 {
                builder.push_plane_active(
                    hud,
                    hud_fb,
                    crtc_id,
                    0,
                    0,
                    sw,
                    sh,
                    0,
                    0,
                    sw,
                    sh,
                    Some(2),
                    if hud.rot_0_val != 0 { Some(hud.rot_0_val) } else { None },
                    None,
                    hud.blend_coverage_val,
                );
            } else {
                builder.push_plane_disable(hud);
            }
        }

        // First commit per orientation: pre-flight TEST_ONLY so unsupported driver combos
        // (e.g. inline rotate-90 on linear NV12) fall back cleanly without disturbing scanout
        let already_tested = if rotate_90 {
            ov.tested_rot90_ok
        } else {
            ov.tested_rot0_ok
        };
        if !already_tested {
            builder.commit(fd, DRM_MODE_ATOMIC_TEST_ONLY, 0)?;
            if rotate_90 {
                ov.tested_rot90_ok = true;
            } else {
                ov.tested_rot0_ok = true;
            }
        }

        // Submit non-blocking atomic page flip (fall back to synchronous atomic commit if refused)
        if builder
            .commit(
                fd,
                DRM_MODE_ATOMIC_NONBLOCK | DRM_MODE_PAGE_FLIP_EVENT,
                FLIP_MAGIC,
            )
            .is_ok()
        {
            self.flip_pending = true;
            self.pending_external_fb = Some(video_fb_id);
        } else {
            builder.commit(fd, 0, 0)?;
            self.active_external_fb = Some(video_fb_id);
        }
        if flip_hud_buf && hud_fb != 0 {
            ov.hud_cur = hud_next;
        }
        ov.active = true;
        Ok(())
    }

    /// Cleanly disable all hardware video/HUD overlay planes and restore primary scanout.
    pub fn disable_video_overlays(&mut self) {
        self.finish_pending_flip();
        let fd = self.file.as_raw_fd();
        let crtc_id = self.crtc_id;
        let sw = self.width;
        let sh = self.height;
        let restore_fb = self.fb[self.cur];
        let Some(ref mut ov) = self.atomic else {
            return;
        };
        if !ov.active {
            return;
        }
        let mut builder = AtomicCommitBuilder::new();
        builder.push_plane_active(
            &ov.primary,
            restore_fb,
            crtc_id,
            0,
            0,
            sw,
            sh,
            0,
            0,
            sw,
            sh,
            Some(0),
            if ov.primary.rot_0_val != 0 {
                Some(ov.primary.rot_0_val)
            } else {
                None
            },
            None,
            ov.primary.blend_opaque_val,
        );
        builder.push_plane_disable(&ov.video);
        if let Some(ref hud) = ov.hud {
            builder.push_plane_disable(hud);
        }
        let _ = builder.commit(fd, 0, 0);
        ov.active = false;
        self.active_external_fb = None;
    }

    /// Zero-copy async page flip directly onto an imported DMA-BUF framebuffer.
    pub fn present_external_fb(&mut self, fb_id: u32) -> Result<(), String> {
        self.disable_video_overlays();
        self.finish_pending_flip();
        let fd = self.file.as_raw_fd();
        if self.flip_ok {
            let mut pf = drm_mode_crtc_page_flip {
                fb_id,
                crtc_id: self.crtc_id,
                flags: DRM_MODE_PAGE_FLIP_EVENT,
                user_data: FLIP_MAGIC,
                ..Default::default()
            };
            if unsafe { libc::ioctl(fd, DRM_IOCTL_MODE_PAGE_FLIP as _, &mut pf) } == 0 {
                self.flip_pending = true;
                self.pending_external_fb = Some(fb_id);
                return Ok(());
            }
            // Fall through to SETCRTC relatch on this fb (do not permanently disable flip_ok
            // in case only this specific modifier/format cannot async-flip).
        }
        self.modeset(fb_id)?;
        self.active_external_fb = Some(fb_id);
        Ok(())
    }

    /// Zero-copy hardware-rotated (90° CW landscape on portrait panel) presentation of an
    /// imported DMA-BUF framebuffer via Qualcomm SDE inline-rotator plane (`ov.video`).
    /// Note: `SRC_W/SRC_H` are in unrotated landscape framebuffer coordinates (`2340×1080`),
    /// whereas `CRTC_W/CRTC_H` are in portrait panel coordinates (`1080×2340`).
    pub fn present_external_fb_rot90(
        &mut self,
        fb_id: u32,
        src_w: u32,
        src_h: u32,
    ) -> Result<(), String> {
        self.finish_pending_flip();
        let fd = self.file.as_raw_fd();
        let crtc_id = self.crtc_id;
        let sw = self.width;
        let sh = self.height;
        let bg_fb = self.fb[self.cur];
        let Some(ref mut ov) = self.atomic else {
            return Err("DRM atomic not available for rot90".into());
        };

        let build_commit = |ov: &AtomicOverlayState, rot_val: u64| {
            let mut b = AtomicCommitBuilder::new();
            b.push_plane_active(
                &ov.primary,
                bg_fb,
                crtc_id,
                0,
                0,
                sw,
                sh,
                0,
                0,
                sw,
                sh,
                Some(0),
                if ov.primary.rot_0_val != 0 {
                    Some(ov.primary.rot_0_val)
                } else {
                    None
                },
                None,
                ov.primary.blend_opaque_val,
            );
            b.push_plane_active(
                &ov.video,
                fb_id,
                crtc_id,
                0,
                0,
                src_w,
                src_h,
                0,
                0,
                sw,
                sh,
                Some(1),
                Some(rot_val),
                None,
                ov.video.blend_opaque_val,
            );
            if let Some(ref hud) = ov.hud {
                b.push_plane_disable(hud);
            }
            b
        };

        let builder = if let Some(cached_rot) = ov.ext_rot90_val {
            build_commit(ov, cached_rot)
        } else {
            // DRM UAPI defines rotate-270 (CCW) as 90° CW; probe rotate-270 then rotate-90 via TEST_ONLY.
            let candidates = [ov.video.rot_270_val, ov.video.rot_90_val];
            let mut chosen: Option<(u64, AtomicCommitBuilder)> = None;
            let mut last_err =
                String::from("rotator plane does not advertise 90/270-degree hardware rotation");
            for &cand in &candidates {
                if cand == 0 {
                    continue;
                }
                let b = build_commit(ov, cand);
                match b.commit(fd, DRM_MODE_ATOMIC_TEST_ONLY, 0) {
                    Ok(()) => {
                        chosen = Some((cand, b));
                        break;
                    }
                    Err(e) => last_err = e,
                }
            }
            let Some((rot_val, b)) = chosen else {
                return Err(last_err);
            };
            ov.ext_rot90_val = Some(rot_val);
            eprintln!(
                "aginx-term: DRM Atomic rot90 zero-copy validated (plane={} rot_mask={rot_val:#x} src={src_w}x{src_h} -> crtc={sw}x{sh})",
                ov.video.id
            );
            b
        };

        if builder
            .commit(
                fd,
                DRM_MODE_ATOMIC_NONBLOCK | DRM_MODE_PAGE_FLIP_EVENT,
                FLIP_MAGIC,
            )
            .is_ok()
        {
            self.flip_pending = true;
            self.pending_external_fb = Some(fb_id);
        } else {
            builder.commit(fd, 0, 0)?;
            self.active_external_fb = Some(fb_id);
        }
        ov.active = true;
        Ok(())
    }

    pub fn back_buf(&mut self) -> &mut [u32] {
        self.finish_pending_flip();
        let p = self.maps[1 - self.cur];
        unsafe { std::slice::from_raw_parts_mut(p, self.pitch_px * self.height as usize) }
    }

    /// Read-only view of the currently displayed front buffer (used for
    /// on-demand framebuffer dumps when a mode renders directly into `back_buf`).
    pub fn front_buf(&mut self) -> &[u32] {
        self.finish_pending_flip();
        let p = self.maps[self.cur];
        unsafe { std::slice::from_raw_parts(p, self.pitch_px * self.height as usize) }
    }

    pub fn pitch_px(&self) -> usize {
        self.pitch_px
    }

    /// M15 screen blank. This kernel's sde connector has NO legacy DPMS
    /// property (probed via OBJ_GETPROPERTIES 2026-08-31 — atomic-only
    /// driver), but a null SETCRTC (fb_id=0, no connectors, mode invalid)
    /// takes the whole pipeline down: encoder disable -> DSI off ->
    /// dsi_backlight_early_dpms hooks fire and the touch controller
    /// suspends (observed in dmesg). `on` re-latches the back buffer — the
    /// exact path present() uses as its PAGE_FLIP fallback and aginx-term's
    /// startup initial_modeset, both proven on this panel. Callers must
    /// not present() while blanked (a SETCRTC relatch would re-enable).
    pub fn dpms(&mut self, on: bool) {
        self.disable_video_overlays();
        self.finish_pending_flip();
        let fd = self.file.as_raw_fd();
        if on {
            let next = 1 - self.cur;
            if self.modeset(self.fb[next]).is_ok() {
                self.cur = next;
                self.active_external_fb = None;
            }
        } else {
            self.active_external_fb = None;
            let mut sc = drm_mode_crtc {
                crtc_id: self.crtc_id,
                ..Default::default()
            };
            if unsafe { libc::ioctl(fd, DRM_IOCTL_MODE_SETCRTC as _, &mut sc) } != 0 {
                kmsg("aginx-term: SETCRTC disable failed\n");
            }
        }
    }

    /// kmscube discipline: PAGE_FLIP lands at the NEXT vblank and until the
    /// FLIP_COMPLETE event arrives the kernel still scans out fb[cur] — so
    /// the just-painted buffer must not be latched as "current" (and the
    /// old front must not be reused as back) before this returns. Writing
    /// into the scanout buffer mid-frame is exactly the eye-viewfinder
    /// "一片一片" banding (2026-09-06 receipt; same disease M41c fixed on
    /// the vidc path with 持帧+vblank). Poll-bounded: if this msm_drm 4.19
    /// legacy path ever fails to deliver, degrade to the old no-wait
    /// behavior rather than hang the render thread.
    fn wait_flip(&self, magic: u64) {
        let fd = self.file.as_raw_fd();
        let mut buf = [0u8; 1024];
        for _ in 0..8 {
            let mut pfd = libc::pollfd {
                fd,
                events: libc::POLLIN,
                revents: 0,
            };
            if unsafe { libc::poll(&mut pfd, 1, 50) } <= 0 {
                return; // timeout / poll error: degrade silently
            }
            let n = unsafe {
                libc::read(
                    fd,
                    buf.as_mut_ptr() as *mut libc::c_void,
                    buf.len(),
                )
            };
            if n <= 0 {
                return;
            }
            let n = n as usize;
            let mut off = 0usize;
            while off + 8 <= n {
                // Read the 8-byte common drm_event header (typ, len) first so we never read
                // past `n` when a shorter DRM event sits at the end of `buf`.
                let typ = u32::from_ne_bytes(buf[off..off + 4].try_into().unwrap());
                let len = u32::from_ne_bytes(buf[off + 4..off + 8].try_into().unwrap()) as usize;
                if len < 8 || off + len > n {
                    return;
                }
                if (typ == DRM_EVENT_FLIP_COMPLETE || typ == DRM_EVENT_VBLANK)
                    && len >= std::mem::size_of::<drm_event_vblank>()
                {
                    let e = unsafe {
                        std::ptr::read_unaligned(buf.as_ptr().add(off) as *const drm_event_vblank)
                    };
                    if e.user_data == magic {
                        return;
                    }
                }
                off += len;
            }
        }
    }

    pub fn present(&mut self) {
        self.disable_video_overlays();
        self.finish_pending_flip();
        let next = 1 - self.cur;
        let fd = self.file.as_raw_fd();
        if self.flip_ok {
            let mut pf = drm_mode_crtc_page_flip {
                fb_id: self.fb[next],
                crtc_id: self.crtc_id,
                flags: DRM_MODE_PAGE_FLIP_EVENT,
                user_data: FLIP_MAGIC,
                ..Default::default()
            };
            if unsafe { libc::ioctl(fd, DRM_IOCTL_MODE_PAGE_FLIP as _, &mut pf) } == 0 {
                self.flip_pending = true;
                self.pending_next = next;
                self.pending_external_fb = None;
                return;
            }
            self.flip_ok = false;
            kmsg("aginx-term: PAGE_FLIP refused — relatch fallback\n");
        }
        // flip path refused (observed on msm_drm 4.19): re-SETCRTC latches
        // the back buffer. present() is event-driven, so relatch every call.
        if self.modeset(self.fb[next]).is_ok() {
            self.cur = next;
            self.active_external_fb = None;
        }
    }
}

impl Drop for Drm {
    fn drop(&mut self) {
        self.disable_video_overlays();
        self.finish_pending_flip();
        let fd = self.file.as_raw_fd();
        if let Some(ref mut ov) = self.atomic {
            for b in 0..2 {
                if !ov.hud_maps[b].is_null() {
                    unsafe {
                        libc::munmap(ov.hud_maps[b] as *mut libc::c_void, ov.hud_map_len);
                    }
                    ov.hud_maps[b] = std::ptr::null_mut();
                }
                if ov.hud_fb[b] != 0 {
                    let mut fb_id = ov.hud_fb[b];
                    unsafe {
                        libc::ioctl(fd, DRM_IOCTL_MODE_RMFB as _, &mut fb_id);
                    }
                }
                if ov.hud_handle[b] != 0 {
                    let mut c = drm_gem_close {
                        handle: ov.hud_handle[b],
                        pad: 0,
                    };
                    unsafe {
                        libc::ioctl(fd, DRM_IOCTL_GEM_CLOSE as _, &mut c);
                    }
                }
            }
            if ov.black_fb != 0 {
                let mut fb_id = ov.black_fb;
                unsafe {
                    libc::ioctl(fd, DRM_IOCTL_MODE_RMFB as _, &mut fb_id);
                }
            }
            if ov.black_handle != 0 {
                let mut c = drm_gem_close {
                    handle: ov.black_handle,
                    pad: 0,
                };
                unsafe {
                    libc::ioctl(fd, DRM_IOCTL_GEM_CLOSE as _, &mut c);
                }
            }
        }
        unsafe {
            for m in self.maps {
                if !m.is_null() {
                    libc::munmap(m as *mut libc::c_void, self.map_len);
                }
            }
        }
    }
}

// ============================================================================
// Device-Blind DRM Atomic Plane Discovery & Commit Builder
// ============================================================================

fn create_dumb_fb(
    fd: RawFd,
    width: u32,
    height: u32,
    pixel_format: u32,
) -> Result<(u32, u32, *mut u32, usize, usize), String> {
    let mut dumb = drm_mode_create_dumb {
        width,
        height,
        bpp: 32,
        ..Default::default()
    };
    if unsafe { libc::ioctl(fd, DRM_IOCTL_MODE_CREATE_DUMB as _, &mut dumb) } != 0 {
        return Err(format!(
            "CREATE_DUMB({width}x{height}) failed: {}",
            std::io::Error::last_os_error()
        ));
    }
    let mut fb2 = drm_mode_fb_cmd2 {
        width,
        height,
        pixel_format,
        handles: [dumb.handle, 0, 0, 0],
        pitches: [dumb.pitch, 0, 0, 0],
        ..Default::default()
    };
    if unsafe { libc::ioctl(fd, DRM_IOCTL_MODE_ADDFB2 as _, &mut fb2) } != 0 {
        let err = std::io::Error::last_os_error();
        let mut c = drm_gem_close {
            handle: dumb.handle,
            pad: 0,
        };
        unsafe {
            libc::ioctl(fd, DRM_IOCTL_GEM_CLOSE as _, &mut c);
        }
        return Err(format!("ADDFB2({pixel_format:#x}) failed: {err}"));
    }
    let mut map = drm_mode_map_dumb {
        handle: dumb.handle,
        ..Default::default()
    };
    if unsafe { libc::ioctl(fd, DRM_IOCTL_MODE_MAP_DUMB as _, &mut map) } != 0 {
        return Err("MAP_DUMB failed".into());
    }
    let ptr = unsafe {
        libc::mmap(
            std::ptr::null_mut(),
            dumb.size as usize,
            libc::PROT_READ | libc::PROT_WRITE,
            libc::MAP_SHARED,
            fd,
            map.offset as i64,
        )
    };
    if ptr == libc::MAP_FAILED {
        return Err("mmap dumb overlay failed".into());
    }
    Ok((
        fb2.fb_id,
        dumb.handle,
        ptr as *mut u32,
        dumb.pitch as usize / 4,
        dumb.size as usize,
    ))
}

fn cstr_name(bytes: &[u8]) -> &str {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    std::str::from_utf8(&bytes[..end]).unwrap_or("")
}

fn probe_atomic_planes(fd: RawFd, crtc_idx: u32) -> Option<AtomicOverlayState> {
    let cap_u = drm_set_client_cap {
        capability: DRM_CLIENT_CAP_UNIVERSAL_PLANES,
        value: 1,
    };
    if unsafe { libc::ioctl(fd, DRM_IOCTL_SET_CLIENT_CAP as _, &cap_u) } != 0 {
        eprintln!(
            "aginx-term: DRM Atomic overlay skipped (UNIVERSAL_PLANES failed: {})",
            std::io::Error::last_os_error()
        );
        return None;
    }
    let cap_a = drm_set_client_cap {
        capability: DRM_CLIENT_CAP_ATOMIC,
        value: 1,
    };
    if unsafe { libc::ioctl(fd, DRM_IOCTL_SET_CLIENT_CAP as _, &cap_a) } != 0 {
        eprintln!(
            "aginx-term: DRM Atomic overlay skipped (ATOMIC cap failed: {})",
            std::io::Error::last_os_error()
        );
        return None;
    }

    let mut pres = drm_mode_get_plane_res::default();
    if unsafe { libc::ioctl(fd, DRM_IOCTL_MODE_GETPLANERESOURCES as _, &mut pres) } != 0
        || pres.count_planes == 0
    {
        return None;
    }
    let count = (pres.count_planes as usize).min(64);
    let mut plane_ids = vec![0u32; count];
    pres.plane_id_ptr = plane_ids.as_mut_ptr() as u64;
    pres.count_planes = count as u32;
    if unsafe { libc::ioctl(fd, DRM_IOCTL_MODE_GETPLANERESOURCES as _, &mut pres) } != 0 {
        return None;
    }

    let crtc_mask = 1u32.checked_shl(crtc_idx).unwrap_or(1);
    let mut planes = Vec::new();
    for &pid in &plane_ids {
        if pid == 0 {
            continue;
        }
        // Pass 1: query exact format count (Qualcomm SDE ViG planes expose 60–100+ formats;
        // Linux drm_mode_getplane skips copy_to_user completely if buffer < format_count!)
        let mut gp = drm_mode_get_plane {
            plane_id: pid,
            ..Default::default()
        };
        if unsafe { libc::ioctl(fd, DRM_IOCTL_MODE_GETPLANE as _, &mut gp) } != 0 {
            continue;
        }
        if (gp.possible_crtcs & crtc_mask) == 0 {
            continue;
        }
        let nfmt = (gp.count_format_types as usize).min(256);
        let mut fmts = vec![0u32; nfmt];
        if nfmt > 0 {
            gp.count_format_types = nfmt as u32;
            gp.format_type_ptr = fmts.as_mut_ptr() as u64;
            if unsafe { libc::ioctl(fd, DRM_IOCTL_MODE_GETPLANE as _, &mut gp) } != 0 {
                continue;
            }
        }
        let mut ap = AtomicPlane {
            id: pid,
            alpha_max: 0xFFFF,
            supports_nv12: fmts.contains(&DRM_FORMAT_NV12),
            supports_ar24: fmts.contains(&DRM_FORMAT_ARGB8888),
            ..Default::default()
        };

        // Pass 1: query exact property count (Qualcomm SDE planes expose 40–70+ properties)
        let mut ogp = drm_mode_obj_get_properties {
            obj_id: pid,
            obj_type: DRM_MODE_OBJECT_PLANE,
            ..Default::default()
        };
        if unsafe { libc::ioctl(fd, DRM_IOCTL_MODE_OBJ_GETPROPERTIES as _, &mut ogp) } != 0 {
            continue;
        }
        let nprops = (ogp.count_props as usize).min(128);
        if nprops == 0 {
            continue;
        }
        let mut p_ids = vec![0u32; nprops];
        let mut p_vals = vec![0u64; nprops];
        ogp.props_ptr = p_ids.as_mut_ptr() as u64;
        ogp.prop_values_ptr = p_vals.as_mut_ptr() as u64;
        ogp.count_props = nprops as u32;
        if unsafe { libc::ioctl(fd, DRM_IOCTL_MODE_OBJ_GETPROPERTIES as _, &mut ogp) } != 0 {
            continue;
        }
        for i in 0..nprops {
            let mut pr = drm_mode_get_property {
                prop_id: p_ids[i],
                ..Default::default()
            };
            if unsafe { libc::ioctl(fd, DRM_IOCTL_MODE_GETPROPERTY as _, &mut pr) } != 0 {
                continue;
            }
            let name_buf = pr.name;
            let name = cstr_name(&name_buf);
            let mut vals = Vec::new();
            let mut enums = Vec::new();
            if matches!(name, "alpha" | "rotation" | "COLOR_ENCODING" | "blend_op")
                && (pr.count_values > 0 || pr.count_enum_blobs > 0)
            {
                let nval = (pr.count_values as usize).min(64);
                let nenum = (pr.count_enum_blobs as usize).min(64);
                vals.resize(nval, 0u64);
                enums.resize(nenum, drm_mode_property_enum::default());
                let mut pr2 = drm_mode_get_property {
                    prop_id: p_ids[i],
                    values_ptr: if nval > 0 { vals.as_mut_ptr() as u64 } else { 0 },
                    enum_blob_ptr: if nenum > 0 { enums.as_mut_ptr() as u64 } else { 0 },
                    count_values: nval as u32,
                    count_enum_blobs: nenum as u32,
                    ..Default::default()
                };
                if unsafe { libc::ioctl(fd, DRM_IOCTL_MODE_GETPROPERTY as _, &mut pr2) } != 0 {
                    vals.clear();
                    enums.clear();
                }
            }
            match name {
                "type" => ap.plane_type = p_vals[i],
                "FB_ID" => ap.prop_fb_id = p_ids[i],
                "CRTC_ID" => ap.prop_crtc_id = p_ids[i],
                "SRC_X" => ap.prop_src_x = p_ids[i],
                "SRC_Y" => ap.prop_src_y = p_ids[i],
                "SRC_W" => ap.prop_src_w = p_ids[i],
                "SRC_H" => ap.prop_src_h = p_ids[i],
                "CRTC_X" => ap.prop_crtc_x = p_ids[i],
                "CRTC_Y" => ap.prop_crtc_y = p_ids[i],
                "CRTC_W" => ap.prop_crtc_w = p_ids[i],
                "CRTC_H" => ap.prop_crtc_h = p_ids[i],
                "zpos" => ap.prop_zpos = p_ids[i],
                "alpha" => {
                    ap.prop_alpha = p_ids[i];
                    if vals.len() >= 2 && vals[1] > 0 {
                        ap.alpha_max = vals[1];
                    }
                }
                "blend_op" => {
                    ap.prop_blend_op = p_ids[i];
                    for e in &enums {
                        match cstr_name(&e.name) {
                            "opaque" => ap.blend_opaque_val = Some(e.value),
                            "coverage" => ap.blend_coverage_val = Some(e.value),
                            _ => {}
                        }
                    }
                }
                "rotation" => {
                    ap.prop_rotation = p_ids[i];
                    for e in &enums {
                        match cstr_name(&e.name) {
                            "rotate-0" => ap.rot_0_val = 1u64.checked_shl(e.value as u32).unwrap_or(1),
                            "rotate-90" => ap.rot_90_val = 1u64.checked_shl(e.value as u32).unwrap_or(0),
                            "rotate-270" => ap.rot_270_val = 1u64.checked_shl(e.value as u32).unwrap_or(0),
                            _ => {}
                        }
                    }
                }
                "COLOR_ENCODING" => {
                    ap.prop_color_encoding = p_ids[i];
                    for e in &enums {
                        let en = cstr_name(&e.name);
                        if en.contains("601") {
                            ap.color_bt601_val = Some(e.value);
                        } else if en.contains("709") {
                            ap.color_bt709_val = Some(e.value);
                        }
                    }
                }
                _ => {}
            }
        }
        if ap.prop_fb_id != 0 && ap.prop_crtc_id != 0 && ap.prop_src_w != 0 && ap.prop_crtc_w != 0 {
            planes.push(ap);
        }
    }

    let Some(primary) = planes.iter().copied().find(|p| p.plane_type == 1) else {
        eprintln!(
            "aginx-term: DRM Atomic overlay skipped (no primary plane among {} planes)",
            planes.len()
        );
        return None;
    };
    // Prefer an NV12 Overlay plane (`plane_type == 0`), or on Qualcomm SDE KMS (where both ViG
    // NV12 planes are registered as `plane_type == 1` across CRTCs) a second distinct Primary plane
    let Some(video) = planes
        .iter()
        .copied()
        .find(|p| p.plane_type == 0 && p.supports_nv12 && (p.rot_90_val != 0 || p.rot_270_val != 0))
        .or_else(|| planes.iter().copied().find(|p| p.plane_type == 0 && p.supports_nv12))
        .or_else(|| {
            planes
                .iter()
                .copied()
                .find(|p| p.id != primary.id && p.plane_type != 2 && p.supports_nv12 && (p.rot_90_val != 0 || p.rot_270_val != 0))
        })
        .or_else(|| {
            planes
                .iter()
                .copied()
                .find(|p| p.id != primary.id && p.plane_type != 2 && p.supports_nv12)
        })
    else {
        eprintln!(
            "aginx-term: DRM Atomic overlay skipped (no NV12 plane among {} planes)",
            planes.len()
        );
        return None;
    };
    // Pick a distinct ARGB8888 Overlay plane for transparent HUD compositing
    let hud = planes
        .iter()
        .copied()
        .find(|p| p.plane_type == 0 && p.id != video.id && p.id != primary.id && p.supports_ar24);

    eprintln!(
        "aginx-term: DRM Atomic overlay ready: primary={} video_nv12={} (rot90={:#x}, rot270={:#x}, alpha_max={}) hud_ar24={:?}",
        primary.id,
        video.id,
        video.rot_90_val,
        video.rot_270_val,
        video.alpha_max,
        hud.map(|h| h.id)
    );
    Some(AtomicOverlayState {
        primary,
        video,
        hud,
        black_fb: 0,
        black_handle: 0,
        hud_fb: [0; 2],
        hud_handle: [0; 2],
        hud_maps: [std::ptr::null_mut(); 2],
        hud_pitch_px: 0,
        hud_map_len: 0,
        hud_cur: 0,
        active: false,
        tested_rot0_ok: false,
        tested_rot90_ok: false,
        ext_rot90_val: None,
    })
}

struct AtomicCommitBuilder {
    objs: Vec<u32>,
    counts: Vec<u32>,
    props: Vec<u32>,
    vals: Vec<u64>,
}

impl AtomicCommitBuilder {
    fn new() -> Self {
        Self {
            objs: Vec::with_capacity(4),
            counts: Vec::with_capacity(4),
            props: Vec::with_capacity(40),
            vals: Vec::with_capacity(40),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn push_plane_active(
        &mut self,
        p: &AtomicPlane,
        fb_id: u32,
        crtc_id: u32,
        src_x: u32,
        src_y: u32,
        src_w: u32,
        src_h: u32,
        dst_x: u32,
        dst_y: u32,
        dst_w: u32,
        dst_h: u32,
        zpos: Option<u64>,
        rotation: Option<u64>,
        color_encoding: Option<u64>,
        blend_op: Option<u64>,
    ) {
        let start = self.props.len();
        let mut add = |pid: u32, v: u64| {
            if pid != 0 {
                self.props.push(pid);
                self.vals.push(v);
            }
        };
        add(p.prop_fb_id, fb_id as u64);
        add(p.prop_crtc_id, crtc_id as u64);
        add(p.prop_src_x, (src_x as u64) << 16);
        add(p.prop_src_y, (src_y as u64) << 16);
        add(p.prop_src_w, (src_w as u64) << 16);
        add(p.prop_src_h, (src_h as u64) << 16);
        add(p.prop_crtc_x, dst_x as u64);
        add(p.prop_crtc_y, dst_y as u64);
        add(p.prop_crtc_w, dst_w as u64);
        add(p.prop_crtc_h, dst_h as u64);
        if let Some(z) = zpos {
            add(p.prop_zpos, z);
        }
        if let Some(r) = rotation {
            add(p.prop_rotation, r);
        }
        if let Some(c) = color_encoding {
            add(p.prop_color_encoding, c);
        }
        if let Some(b) = blend_op {
            add(p.prop_blend_op, b);
        }
        if p.prop_alpha != 0 {
            add(p.prop_alpha, p.alpha_max);
        }
        let n = (self.props.len() - start) as u32;
        if n > 0 {
            self.objs.push(p.id);
            self.counts.push(n);
        }
    }

    fn push_plane_disable(&mut self, p: &AtomicPlane) {
        let start = self.props.len();
        if p.prop_fb_id != 0 {
            self.props.push(p.prop_fb_id);
            self.vals.push(0);
        }
        if p.prop_crtc_id != 0 {
            self.props.push(p.prop_crtc_id);
            self.vals.push(0);
        }
        let n = (self.props.len() - start) as u32;
        if n > 0 {
            self.objs.push(p.id);
            self.counts.push(n);
        }
    }

    fn commit(&self, fd: RawFd, flags: u32, user_data: u64) -> Result<(), String> {
        let mut req = drm_mode_atomic {
            flags,
            count_objs: self.objs.len() as u32,
            objs_ptr: self.objs.as_ptr() as u64,
            count_props_ptr: self.counts.as_ptr() as u64,
            props_ptr: self.props.as_ptr() as u64,
            prop_values_ptr: self.vals.as_ptr() as u64,
            reserved: 0,
            user_data,
        };
        if unsafe { libc::ioctl(fd, DRM_IOCTL_MODE_ATOMIC as _, &mut req) } != 0 {
            return Err(format!(
                "DRM_IOCTL_MODE_ATOMIC(flags={flags:#x}) failed: {}",
                std::io::Error::last_os_error()
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drm_prime_and_addfb2_ioctl_constants_and_structs() {
        assert_eq!(std::mem::size_of::<drm_prime_handle>(), 12);
        assert_eq!(std::mem::size_of::<drm_gem_close>(), 8);
        assert_eq!(std::mem::size_of::<drm_mode_fb_cmd2>(), 104);
        assert_eq!(std::mem::size_of::<drm_mode_crtc_page_flip>(), 24);
        assert_eq!(std::mem::offset_of!(drm_mode_crtc_page_flip, crtc_id), 0);
        assert_eq!(std::mem::offset_of!(drm_mode_crtc_page_flip, fb_id), 4);
        assert_eq!(DRM_IOCTL_PRIME_FD_TO_HANDLE, 0xC00C_642E);
        assert_eq!(DRM_IOCTL_GEM_CLOSE, 0x4008_6409);
        assert_eq!(DRM_IOCTL_MODE_ADDFB2, 0xC068_64B8);
        assert_eq!(DRM_IOCTL_MODE_RMFB, 0xC004_64AF);

        // Atomic KMS UAPI struct sizes & ioctl numbers (verified on ARM64 Linux 7.1)
        assert_eq!(std::mem::size_of::<drm_set_client_cap>(), 16);
        assert_eq!(std::mem::size_of::<drm_mode_get_plane_res>(), 16);
        assert_eq!(std::mem::size_of::<drm_mode_get_plane>(), 32);
        assert_eq!(std::mem::size_of::<drm_mode_obj_get_properties>(), 32);
        assert_eq!(std::mem::size_of::<drm_mode_get_property>(), 64);
        assert_eq!(std::mem::size_of::<drm_mode_property_enum>(), 40);
        assert_eq!(std::mem::size_of::<drm_mode_atomic>(), 56);
        assert_eq!(DRM_IOCTL_SET_CLIENT_CAP, 0x4010_640D);
        assert_eq!(DRM_IOCTL_MODE_GETPLANERESOURCES, 0xC010_64B5);
        assert_eq!(DRM_IOCTL_MODE_GETPLANE, 0xC020_64B6);
        assert_eq!(DRM_IOCTL_MODE_OBJ_GETPROPERTIES, 0xC020_64B9);
        assert_eq!(DRM_IOCTL_MODE_GETPROPERTY, 0xC040_64AA);
        assert_eq!(DRM_IOCTL_MODE_ATOMIC, 0xC038_64BC);
        assert_eq!(DRM_FORMAT_NV12, 0x3231_564E);
        assert_eq!(DRM_FORMAT_ARGB8888, 0x3432_5241);
    }
}
