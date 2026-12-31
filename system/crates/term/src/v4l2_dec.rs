//! Zero-Dependency Pure-Rust Linux V4L2 Stateful M2M Hardware Video Decoder (`qcom-venus`,
//! `qcom-iris`, Exynos MFC, MediaTek VCodec, etc. — 100% machine-blind `/dev/video*` discovery).
//!
//! Exports every CAPTURE buffer as a PRIME DMA-BUF fd (`VIDIOC_EXPBUF`) for true zero-copy
//! DRM Atomic `NV12` overlay scanout, and also keeps an `mmap` view available for Tier-2 NEON
//! fallback / 90° software-rotated scanout / thumbnail capture.

#![allow(non_camel_case_types)]

use std::fs::{File, OpenOptions};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::io::{AsRawFd, RawFd};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, Once};

use crate::media_demux::VideoCodec;

/// Process-wide strictly monotonic generation counter so reopening a `V4l2Decoder` after a hard
/// flush ALWAYS invalidates previously cached DRM PRIME NV12 FBs in `VideoSession`.
static NEXT_V4L2_GEN: AtomicU64 = AtomicU64::new(1);

/// Cached discovered Stateful V4L2-M2M decoders (populated on first successful scan so repeated
/// thumbnail extractions don't re-probe unrelated `/dev/video*` camera/encoder nodes).
static CACHED_DECODERS: Mutex<Option<Vec<V4l2DeviceInfo>>> = Mutex::new(None);
static VENDOR_VIDC_INIT: Once = Once::new();

// ============================================================================
// Linux V4L2 UAPI Constants & Exact 64-bit Struct Layouts (Verified on ARM64)
// ============================================================================

const V4L2_IOC_BASE: u32 = b'V' as u32;
const _IOC_WRITE: u32 = 1;
const _IOC_READ: u32 = 2;

const fn v4l2_ior<T>(nr: u32) -> u32 {
    (_IOC_READ << 30) | ((std::mem::size_of::<T>() as u32) << 16) | (V4L2_IOC_BASE << 8) | nr
}
const fn v4l2_iow<T>(nr: u32) -> u32 {
    (_IOC_WRITE << 30) | ((std::mem::size_of::<T>() as u32) << 16) | (V4L2_IOC_BASE << 8) | nr
}
const fn v4l2_iowr<T>(nr: u32) -> u32 {
    ((_IOC_READ | _IOC_WRITE) << 30)
        | ((std::mem::size_of::<T>() as u32) << 16)
        | (V4L2_IOC_BASE << 8)
        | nr
}

const fn fourcc(a: u8, b: u8, c: u8, d: u8) -> u32 {
    (a as u32) | ((b as u32) << 8) | ((c as u32) << 16) | ((d as u32) << 24)
}

pub const V4L2_PIX_FMT_H264: u32 = fourcc(b'H', b'2', b'6', b'4');
pub const V4L2_PIX_FMT_HEVC: u32 = fourcc(b'H', b'E', b'V', b'C');
pub const V4L2_PIX_FMT_VP9: u32 = fourcc(b'V', b'P', b'9', b'0');
pub const V4L2_PIX_FMT_NV12: u32 = fourcc(b'N', b'V', b'1', b'2');
pub const V4L2_PIX_FMT_NV12M: u32 = fourcc(b'N', b'M', b'1', b'2');

const V4L2_CAP_VIDEO_CAPTURE_MPLANE: u32 = 0x0000_1000;
const V4L2_CAP_VIDEO_OUTPUT_MPLANE: u32 = 0x0000_2000;
const V4L2_CAP_VIDEO_M2M_MPLANE: u32 = 0x0000_4000;
const V4L2_CAP_VIDEO_M2M: u32 = 0x0000_8000;
const V4L2_CAP_STREAMING: u32 = 0x0400_0000;
const V4L2_CAP_DEVICE_CAPS: u32 = 0x8000_0000;

const V4L2_BUF_TYPE_VIDEO_CAPTURE_MPLANE: u32 = 9;
const V4L2_BUF_TYPE_VIDEO_OUTPUT_MPLANE: u32 = 10;
const V4L2_MEMORY_MMAP: u32 = 1;
const V4L2_MEMORY_USERPTR: u32 = 2;
const V4L2_FIELD_NONE: u32 = 1;

const V4L2_BUF_FLAG_ERROR: u32 = 0x0000_0040;
const V4L2_BUF_FLAG_LAST: u32 = 0x0010_0000;

const V4L2_COLORSPACE_REC709: u32 = 3;

const V4L2_EVENT_EOS: u32 = 2;
const V4L2_EVENT_SOURCE_CHANGE: u32 = 5;
const V4L2_EVENT_SRC_CH_RESOLUTION: u32 = 1 << 0;
// Qualcomm Android `msm-vidc` private V4L2 event IDs (`V4L2_EVENT_PRIVATE_START + 0x1000`)
const V4L2_EVENT_MSM_VIDC_START: u32 = 0x0800_1000;
const V4L2_EVENT_MSM_VIDC_FLUSH_DONE: u32 = V4L2_EVENT_MSM_VIDC_START + 1;
const V4L2_EVENT_MSM_VIDC_PORT_SUFF: u32 = V4L2_EVENT_MSM_VIDC_START + 2;
const V4L2_EVENT_MSM_VIDC_PORT_INSUFF: u32 = V4L2_EVENT_MSM_VIDC_START + 3;
const V4L2_EVENT_MSM_VIDC_SYS_ERROR: u32 = V4L2_EVENT_MSM_VIDC_START + 5;

const V4L2_SEL_TGT_CROP: u32 = 0x0000;
const V4L2_SEL_TGT_COMPOSE: u32 = 0x0100;
const V4L2_CID_MIN_BUFFERS_FOR_CAPTURE: u32 = 0x0098_0927;

const V4L2_DEC_CMD_START: u32 = 0;
const V4L2_DEC_CMD_STOP: u32 = 1;
// Qualcomm Android `msm-vidc` private flush command (`VIDIOC_DECODER_CMD`)
const V4L2_DEC_QCOM_CMD_FLUSH: u32 = 4;
const V4L2_QCOM_CMD_FLUSH_OUTPUT: u32 = 1 << 0;
const V4L2_QCOM_CMD_FLUSH_CAPTURE: u32 = 1 << 1;

// Android / Qualcomm `/dev/ion` UAPI (4.14–5.4 vendor-boot kernels) + DMA-BUF cache sync
const ION_IOC_BASE: u32 = b'I' as u32;
const ION_FLAG_CACHED: u32 = 1;

const fn ion_iowr<T>(nr: u32) -> u32 {
    ((_IOC_READ | _IOC_WRITE) << 30)
        | ((std::mem::size_of::<T>() as u32) << 16)
        | (ION_IOC_BASE << 8)
        | nr
}

#[repr(C)]
#[derive(Clone, Copy)]
struct ion_heap_data {
    name: [u8; 32],
    typ: u32,
    heap_id: u32,
    reserved0: u32,
    reserved1: u32,
    reserved2: u32,
}
impl Default for ion_heap_data {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct ion_heap_query {
    cnt: u32,
    reserved0: u32,
    heaps: u64,
    reserved1: u32,
    reserved2: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct ion_allocation_data {
    len: u64,
    heap_id_mask: u32,
    flags: u32,
    fd: u32,
    unused: u32,
}

const ION_IOC_ALLOC: u32 = ion_iowr::<ion_allocation_data>(0);
const ION_IOC_HEAP_QUERY: u32 = ion_iowr::<ion_heap_query>(8);

const DMA_BUF_IOCTL_SYNC: u32 =
    (_IOC_WRITE << 30) | ((std::mem::size_of::<u64>() as u32) << 16) | ((b'b' as u32) << 8);
const DMA_BUF_SYNC_READ: u64 = 1;
const DMA_BUF_SYNC_WRITE: u64 = 2;
const DMA_BUF_SYNC_START: u64 = 0;
const DMA_BUF_SYNC_END: u64 = 4;

fn dmabuf_sync(fd: RawFd, flags: u64) {
    if fd < 0 {
        return;
    }
    let mut f = flags;
    unsafe {
        libc::ioctl(fd, DMA_BUF_IOCTL_SYNC as _, &mut f);
    }
}

struct IonAllocator {
    file: File,
    system_heap_id: u32,
}

impl IonAllocator {
    fn open() -> Result<Self, String> {
        let file = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_CLOEXEC)
            .open("/dev/ion")
            .map_err(|e| format!("打开 /dev/ion 失败：{e}"))?;
        let mut heaps = [ion_heap_data::default(); 16];
        let mut q = ion_heap_query {
            cnt: heaps.len() as u32,
            heaps: heaps.as_mut_ptr() as u64,
            ..Default::default()
        };
        let mut system_heap_id = 25u32;
        if unsafe { libc::ioctl(file.as_raw_fd(), ION_IOC_HEAP_QUERY as _, &mut q) } == 0 {
            let n = (q.cnt as usize).min(heaps.len());
            if let Some(h) = heaps[..n]
                .iter()
                .find(|h| cstr_trim(&h.name) == "system" || h.typ == 0)
            {
                system_heap_id = h.heap_id;
            }
        }
        Ok(Self {
            file,
            system_heap_id,
        })
    }

    fn alloc_mapped(&self, len: usize) -> Result<MappedBuf, String> {
        let aligned = ((len.max(4096) + 4095) & !4095) as u64;
        let mut data = ion_allocation_data {
            len: aligned,
            heap_id_mask: 1u32 << self.system_heap_id,
            flags: ION_FLAG_CACHED,
            fd: 0,
            unused: 0,
        };
        if unsafe { libc::ioctl(self.file.as_raw_fd(), ION_IOC_ALLOC as _, &mut data) } != 0 {
            return Err(format!(
                "ION_IOC_ALLOC({aligned}) 失败：{}",
                std::io::Error::last_os_error()
            ));
        }
        let dmabuf_fd = data.fd as RawFd;
        let ptr = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                aligned as usize,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED,
                dmabuf_fd,
                0,
            )
        };
        if ptr == libc::MAP_FAILED {
            let err = std::io::Error::last_os_error();
            unsafe { libc::close(dmabuf_fd) };
            return Err(format!("ION mmap({aligned}) 失败：{err}"));
        }
        Ok(MappedBuf {
            ptr: ptr as *mut u8,
            len: aligned as usize,
            dmabuf_fd,
            queued: false,
        })
    }
}

/// Best-effort D14 module bring-up for Qualcomm Android vendor-boot kernels whose `msm-vidc.ko`
/// was not loaded during minimal early init, and creation of any missing `/dev/videoN` nodes
/// exposed under `/sys/class/video4linux/`.
fn ensure_vendor_vidc_loaded() {
    VENDOR_VIDC_INIT.call_once(|| {
        let mod_dir = Path::new("/vendor/lib/modules");
        let vidc_ko = mod_dir.join("msm-vidc.ko");
        if vidc_ko.is_file() {
            let mut to_load: Vec<PathBuf> = Vec::new();
            if let Ok(rd) = std::fs::read_dir(mod_dir) {
                let mut videoccs: Vec<PathBuf> = rd
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| {
                        p.file_name()
                            .and_then(|n| n.to_str())
                            .is_some_and(|n| n.starts_with("videocc") && n.ends_with(".ko"))
                    })
                    .collect();
                videoccs.sort();
                to_load.extend(videoccs);
            }
            for name in ["llcc-slice.ko", "rpmsg_core.ko", "fastcvpd.ko", "msm-vidc.ko"] {
                let p = mod_dir.join(name);
                if p.is_file() {
                    to_load.push(p);
                }
            }
            let insmod_bin = [
                "/sbin/insmod",
                "/bin/insmod",
                "/usr/sbin/insmod",
                "/system/bin/insmod",
            ]
            .into_iter()
            .find(|p| Path::new(p).is_file())
            .unwrap_or("insmod");
            for ko in to_load {
                let _ = std::process::Command::new(insmod_bin)
                    .arg(&ko)
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .status();
            }
            // Wait briefly for asynchronous platform-driver probe to publish `/sys/class/video4linux`
            for _ in 0..20 {
                let has_vidc = std::fs::read_dir("/sys/class/video4linux")
                    .ok()
                    .into_iter()
                    .flatten()
                    .flatten()
                    .any(|e| {
                        std::fs::read_to_string(e.path().join("name"))
                            .map(|s| s.to_ascii_lowercase().contains("vidc"))
                            .unwrap_or(false)
                    });
                if has_vidc {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
        }
        // Populate missing `/dev/videoN` character nodes for any sysfs `video4linux` entry
        if let Ok(rd) = std::fs::read_dir("/sys/class/video4linux") {
            for ent in rd.flatten() {
                let name = ent.file_name().to_string_lossy().to_string();
                if !name.starts_with("video") {
                    continue;
                }
                let dev_path = PathBuf::from("/dev").join(&name);
                if dev_path.exists() {
                    continue;
                }
                let Ok(dev_str) = std::fs::read_to_string(ent.path().join("dev")) else {
                    continue;
                };
                let Some((maj_s, min_s)) = dev_str.trim().split_once(':') else {
                    continue;
                };
                let (Ok(maj), Ok(min)) = (maj_s.parse::<u32>(), min_s.parse::<u32>()) else {
                    continue;
                };
                #[cfg(target_os = "linux")]
                if let Ok(cpath) = std::ffi::CString::new(dev_path.to_string_lossy().as_bytes()) {
                    let dev_num = libc::makedev(maj, min);
                    unsafe {
                        libc::mknod(cpath.as_ptr(), libc::S_IFCHR | 0o660, dev_num);
                    }
                }
                #[cfg(not(target_os = "linux"))]
                let _ = (maj, min);
            }
        }
    });
}

#[repr(C)]
#[derive(Clone, Copy)]
struct v4l2_capability {
    driver: [u8; 16],
    card: [u8; 32],
    bus_info: [u8; 32],
    version: u32,
    capabilities: u32,
    device_caps: u32,
    reserved: [u32; 3],
}
impl Default for v4l2_capability {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
struct v4l2_fmtdesc {
    index: u32,
    typ: u32,
    flags: u32,
    description: [u8; 32],
    pixelformat: u32,
    mbus_code: u32,
    reserved: [u32; 3],
}
impl Default for v4l2_fmtdesc {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct v4l2_plane_pix_format {
    sizeimage: u32,
    bytesperline: u32,
    reserved: [u16; 6],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct v4l2_pix_format_mplane {
    width: u32,
    height: u32,
    pixelformat: u32,
    field: u32,
    colorspace: u32,
    plane_fmt: [v4l2_plane_pix_format; 8],
    num_planes: u8,
    flags: u8,
    ycbcr_enc: u8,
    quantization: u8,
    xfer_func: u8,
    reserved: [u8; 7],
}
impl Default for v4l2_pix_format_mplane {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
struct v4l2_format {
    typ: u32,
    _pad: u32,
    pix_mp: v4l2_pix_format_mplane,
    _tail: [u8; 8], // union raw_data[200] -> 192 + 8 = 200, total 208 bytes
}
impl Default for v4l2_format {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct v4l2_requestbuffers {
    count: u32,
    typ: u32,
    memory: u32,
    capabilities: u32,
    flags: u8,
    reserved: [u8; 3],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct v4l2_plane {
    bytesused: u32,
    length: u32,
    m_mem_offset: u32, // union { mem_offset: u32, userptr: u64, fd: i32 }
    _m_hi: u32,
    data_offset: u32,
    reserved: [u32; 11],
}
impl Default for v4l2_plane {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}

impl v4l2_plane {
    fn set_userptr(&mut self, ptr: u64) {
        self.m_mem_offset = ptr as u32;
        self._m_hi = (ptr >> 32) as u32;
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct v4l2_timeval {
    tv_sec: i64,
    tv_usec: i64,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct v4l2_timecode {
    typ: u32,
    flags: u32,
    frames: u8,
    seconds: u8,
    minutes: u8,
    hours: u8,
    userbits: [u8; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct v4l2_buffer {
    index: u32,
    typ: u32,
    bytesused: u32,
    flags: u32,
    field: u32,
    _pad0: u32,
    timestamp: v4l2_timeval,
    timecode: v4l2_timecode,
    sequence: u32,
    memory: u32,
    m_planes: u64, // union m { planes: *mut v4l2_plane, ... }
    length: u32,
    reserved2: u32,
    request_fd: i32,
    _pad1: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct v4l2_exportbuffer {
    typ: u32,
    index: u32,
    plane: u32,
    flags: u32,
    fd: i32,
    reserved: [u32; 11],
}
impl Default for v4l2_exportbuffer {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct v4l2_rect {
    left: i32,
    top: i32,
    width: u32,
    height: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct v4l2_crop {
    typ: u32,
    c: v4l2_rect,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct v4l2_selection {
    typ: u32,
    target: u32,
    flags: u32,
    r: v4l2_rect,
    reserved: [u32; 9],
}
impl Default for v4l2_selection {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct v4l2_event_subscription {
    typ: u32,
    id: u32,
    flags: u32,
    reserved: [u32; 5],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct v4l2_event {
    typ: u32,
    _pad0: u32,
    u_data: [u8; 64],
    pending: u32,
    sequence: u32,
    ts_sec: i64,
    ts_nsec: i64,
    id: u32,
    reserved: [u32; 8],
    _pad1: u32,
}
impl Default for v4l2_event {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
struct v4l2_decoder_cmd {
    cmd: u32,
    flags: u32,
    data: [u32; 16],
}
impl Default for v4l2_decoder_cmd {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct v4l2_control {
    id: u32,
    value: i32,
}

const VIDIOC_QUERYCAP: u32 = v4l2_ior::<v4l2_capability>(0);
const VIDIOC_ENUM_FMT: u32 = v4l2_iowr::<v4l2_fmtdesc>(2);
const VIDIOC_G_FMT: u32 = v4l2_iowr::<v4l2_format>(4);
const VIDIOC_S_FMT: u32 = v4l2_iowr::<v4l2_format>(5);
const VIDIOC_REQBUFS: u32 = v4l2_iowr::<v4l2_requestbuffers>(8);
const VIDIOC_QUERYBUF: u32 = v4l2_iowr::<v4l2_buffer>(9);
const VIDIOC_QBUF: u32 = v4l2_iowr::<v4l2_buffer>(15);
const VIDIOC_EXPBUF: u32 = v4l2_iowr::<v4l2_exportbuffer>(16);
const VIDIOC_DQBUF: u32 = v4l2_iowr::<v4l2_buffer>(17);
const VIDIOC_STREAMON: u32 = v4l2_iow::<u32>(18);
const VIDIOC_STREAMOFF: u32 = v4l2_iow::<u32>(19);
const VIDIOC_G_CTRL: u32 = v4l2_iowr::<v4l2_control>(27);
const VIDIOC_G_CROP: u32 = v4l2_iowr::<v4l2_crop>(59);
const VIDIOC_DQEVENT: u32 = v4l2_ior::<v4l2_event>(89);
const VIDIOC_SUBSCRIBE_EVENT: u32 = v4l2_iow::<v4l2_event_subscription>(90);
const VIDIOC_G_SELECTION: u32 = v4l2_iowr::<v4l2_selection>(94);
const VIDIOC_DECODER_CMD: u32 = v4l2_iowr::<v4l2_decoder_cmd>(96);

fn codec_to_v4l2_fourcc(codec: VideoCodec) -> u32 {
    match codec {
        VideoCodec::H264 => V4L2_PIX_FMT_H264,
        VideoCodec::Hevc => V4L2_PIX_FMT_HEVC,
        VideoCodec::Vp9 => V4L2_PIX_FMT_VP9,
    }
}

fn cstr_trim(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).trim().to_string()
}

// ============================================================================
// Buffer & Frame Types
// ============================================================================

struct MappedBuf {
    ptr: *mut u8,
    len: usize,
    dmabuf_fd: RawFd, // -1 if not exported
    queued: bool,
}

// SAFETY: V4L2 mmap pointers are owned solely by `V4l2Decoder` on its decode thread.
unsafe impl Send for MappedBuf {}

impl MappedBuf {
    fn close_all(&mut self) {
        if !self.ptr.is_null() && self.len > 0 {
            unsafe {
                libc::munmap(self.ptr as *mut libc::c_void, self.len);
            }
            self.ptr = std::ptr::null_mut();
            self.len = 0;
        }
        if self.dmabuf_fd >= 0 {
            unsafe {
                libc::close(self.dmabuf_fd);
            }
            self.dmabuf_fd = -1;
        }
    }
}

impl Drop for MappedBuf {
    fn drop(&mut self) {
        self.close_all();
    }
}

#[derive(Debug, Clone, Copy)]
pub struct CaptureGeom {
    pub coded_w: u32,
    pub coded_h: u32,
    pub crop_x: u32,
    pub crop_y: u32,
    pub crop_w: u32,
    pub crop_h: u32,
    pub y_stride: u32,
    pub uv_stride: u32,
    pub uv_offset: u32,
    pub num_planes: u8,
    pub bt709: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct DecodedHwFrame {
    pub buf_idx: u32,
    pub pts_ms: u64,
    pub y_dmabuf_fd: RawFd,
    pub uv_dmabuf_fd: RawFd, // equals y_dmabuf_fd for single-plane NV12
    pub geom: CaptureGeom,
    pub is_last: bool,
}

#[derive(Debug, Clone)]
pub struct V4l2DeviceInfo {
    pub path: PathBuf,
    pub driver: String,
    pub codecs: Vec<VideoCodec>,
    pub capture_pixfmt: u32,
}

// ============================================================================
// Device-Blind V4L2 Stateful M2M Video Decoder
// ============================================================================

pub struct V4l2Decoder {
    file: File,
    pub device_path: PathBuf,
    pub driver: String,
    pub codec: VideoCodec,
    capture_pixfmt: u32,
    memory_mode: u32, // V4L2_MEMORY_MMAP (mainline) or V4L2_MEMORY_USERPTR (Qualcomm msm-vidc ION)
    ion: Option<IonAllocator>,
    hint_w: u32,
    hint_h: u32,
    cap_v4l2_planes: usize,   // V4L2 plane count per CAPTURE buffer (2 if extradata or NV12M)
    has_extradata_plane: bool, // Qualcomm msm-vidc NV12 + 16KB extradata plane 1
    out_bufs: Vec<MappedBuf>,
    cap_planes: Vec<Vec<MappedBuf>>, // [buf_idx][plane_idx]
    out_streaming: bool,
    cap_streaming: bool,
    pub geom: CaptureGeom,
    pub generation: u64,
    draining: bool,
    eos_reached: bool,
}

impl V4l2Decoder {
    fn scan_decoders_once() -> Vec<V4l2DeviceInfo> {
        let mut found = Vec::new();
        for idx in 0..64 {
            let path = PathBuf::from(format!("/dev/video{idx}"));
            if !path.exists() {
                continue;
            }
            if let Ok(name) = std::fs::read_to_string(format!("/sys/class/video4linux/video{idx}/name")) {
                let lower = name.trim().to_ascii_lowercase();
                if lower.contains("encoder")
                    || lower.ends_with("-enc")
                    || lower.contains("camss")
                    || lower.contains("msm_vfe")
                    || lower.contains("unicam")
                    || lower.contains("isp")
                    || lower.contains("vicodec")
                    || lower.contains("vim2m")
                {
                    continue;
                }
            }
            let Ok(f) = OpenOptions::new()
                .read(true)
                .write(true)
                .custom_flags(libc::O_NONBLOCK | libc::O_CLOEXEC)
                .open(&path)
            else {
                continue;
            };
            let fd = f.as_raw_fd();
            let mut cap = v4l2_capability::default();
            if unsafe { libc::ioctl(fd, VIDIOC_QUERYCAP as _, &mut cap) } != 0 {
                continue;
            }
            let dcaps = if (cap.capabilities & V4L2_CAP_DEVICE_CAPS) != 0 {
                cap.device_caps
            } else {
                cap.capabilities
            };
            let is_m2m = (dcaps & (V4L2_CAP_VIDEO_M2M_MPLANE | V4L2_CAP_VIDEO_M2M)) != 0
                || ((dcaps & V4L2_CAP_VIDEO_CAPTURE_MPLANE) != 0
                    && (dcaps & V4L2_CAP_VIDEO_OUTPUT_MPLANE) != 0);
            if !is_m2m || (dcaps & V4L2_CAP_STREAMING) == 0 {
                continue;
            }
            // Enumerate compressed OUTPUT formats (H264 / HEVC / VP9)
            let mut codecs = Vec::new();
            for i in 0..32u32 {
                let mut fmt = v4l2_fmtdesc {
                    index: i,
                    typ: V4L2_BUF_TYPE_VIDEO_OUTPUT_MPLANE,
                    ..Default::default()
                };
                if unsafe { libc::ioctl(fd, VIDIOC_ENUM_FMT as _, &mut fmt) } != 0 {
                    break;
                }
                match fmt.pixelformat {
                    V4L2_PIX_FMT_H264 => codecs.push(VideoCodec::H264),
                    V4L2_PIX_FMT_HEVC => codecs.push(VideoCodec::Hevc),
                    V4L2_PIX_FMT_VP9 => codecs.push(VideoCodec::Vp9),
                    _ => {}
                }
            }
            if codecs.is_empty() {
                continue;
            }
            // Enumerate CAPTURE formats — prefer single-plane linear NV12, fallback NV12M
            let mut has_nv12 = false;
            let mut has_nv12m = false;
            for i in 0..32u32 {
                let mut fmt = v4l2_fmtdesc {
                    index: i,
                    typ: V4L2_BUF_TYPE_VIDEO_CAPTURE_MPLANE,
                    ..Default::default()
                };
                if unsafe { libc::ioctl(fd, VIDIOC_ENUM_FMT as _, &mut fmt) } != 0 {
                    break;
                }
                if fmt.pixelformat == V4L2_PIX_FMT_NV12 {
                    has_nv12 = true;
                } else if fmt.pixelformat == V4L2_PIX_FMT_NV12M {
                    has_nv12m = true;
                }
            }
            let capture_pixfmt = if has_nv12 {
                V4L2_PIX_FMT_NV12
            } else if has_nv12m {
                V4L2_PIX_FMT_NV12M
            } else {
                continue;
            };
            found.push(V4l2DeviceInfo {
                path,
                driver: cstr_trim(&cap.driver),
                codecs,
                capture_pixfmt,
            });
        }
        found
    }

    /// Scan `/dev/video0..63` and return all Stateful V4L2-M2M video decoders supporting NV12.
    /// Automatically brings up vendor-boot `msm-vidc` modules when present and caches results.
    pub fn discover_decoders() -> Vec<V4l2DeviceInfo> {
        if let Ok(guard) = CACHED_DECODERS.lock()
            && let Some(ref cached) = *guard
            && !cached.is_empty()
        {
            return cached.clone();
        }
        let mut found = Self::scan_decoders_once();
        if found.is_empty() {
            ensure_vendor_vidc_loaded();
            found = Self::scan_decoders_once();
        }
        if !found.is_empty()
            && let Ok(mut guard) = CACHED_DECODERS.lock()
        {
            *guard = Some(found.clone());
        }
        found
    }

    /// Auto-discover and open a Stateful V4L2-M2M decoder for `codec` + initial hint dimensions.
    pub fn open(
        codec: VideoCodec,
        hint_w: u32,
        hint_h: u32,
        hint_bt709: bool,
    ) -> Result<Self, String> {
        let devs = Self::discover_decoders();
        let dev = devs
            .into_iter()
            .find(|d| d.codecs.contains(&codec))
            .ok_or_else(|| format!("未发现支持 {} 的 V4L2 硬解设备", codec.label()))?;

        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(libc::O_NONBLOCK | libc::O_CLOEXEC)
            .open(&dev.path)
            .map_err(|e| format!("打开 {} 失败：{e}", dev.path.display()))?;
        let fd = file.as_raw_fd();

        // 1. Subscribe to standard SOURCE_CHANGE & EOS + Qualcomm msm-vidc private events
        for ev_typ in [
            V4L2_EVENT_SOURCE_CHANGE,
            V4L2_EVENT_EOS,
            V4L2_EVENT_MSM_VIDC_FLUSH_DONE,
            V4L2_EVENT_MSM_VIDC_PORT_SUFF,
            V4L2_EVENT_MSM_VIDC_PORT_INSUFF,
            V4L2_EVENT_MSM_VIDC_SYS_ERROR,
        ] {
            let sub = v4l2_event_subscription {
                typ: ev_typ,
                ..Default::default()
            };
            let _ = unsafe { libc::ioctl(fd, VIDIOC_SUBSCRIBE_EVENT as _, &sub) };
        }

        // 2. Configure compressed OUTPUT_MPLANE format (at least 2MB per buffer for 4K keyframes)
        let init_w = hint_w.max(320);
        let init_h = hint_h.max(240);
        let out_buf_size = if init_w >= 2560 || init_h >= 2160 {
            4 * 1024 * 1024
        } else {
            2 * 1024 * 1024
        };
        let mut out_fmt = v4l2_format {
            typ: V4L2_BUF_TYPE_VIDEO_OUTPUT_MPLANE,
            ..Default::default()
        };
        out_fmt.pix_mp.width = init_w;
        out_fmt.pix_mp.height = init_h;
        out_fmt.pix_mp.pixelformat = codec_to_v4l2_fourcc(codec);
        out_fmt.pix_mp.field = V4L2_FIELD_NONE;
        out_fmt.pix_mp.num_planes = 1;
        out_fmt.pix_mp.plane_fmt[0].sizeimage = out_buf_size;
        if unsafe { libc::ioctl(fd, VIDIOC_S_FMT as _, &mut out_fmt) } != 0 {
            return Err(format!(
                "V4L2 S_FMT(OUTPUT {}) 失败：{}",
                codec.label(),
                std::io::Error::last_os_error()
            ));
        }

        // 3. Configure initial linear NV12/NV12M CAPTURE_MPLANE format (will refine on SOURCE_CHANGE)
        let mut cap_fmt = v4l2_format {
            typ: V4L2_BUF_TYPE_VIDEO_CAPTURE_MPLANE,
            ..Default::default()
        };
        cap_fmt.pix_mp.width = init_w;
        cap_fmt.pix_mp.height = init_h;
        cap_fmt.pix_mp.pixelformat = dev.capture_pixfmt;
        cap_fmt.pix_mp.field = V4L2_FIELD_NONE;
        cap_fmt.pix_mp.num_planes = if dev.capture_pixfmt == V4L2_PIX_FMT_NV12M {
            2
        } else {
            1
        };
        let _ = unsafe { libc::ioctl(fd, VIDIOC_S_FMT as _, &mut cap_fmt) };

        // 4. Auto-negotiate memory mode: standard V4L2_MEMORY_MMAP (mainline) or
        //    V4L2_MEMORY_USERPTR + `/dev/ion` (Qualcomm Android `msm-vidc`).
        let mut memory_mode = V4L2_MEMORY_MMAP;
        let mut ion: Option<IonAllocator> = None;
        let mut out_bufs: Vec<MappedBuf>;

        let mut req_out = v4l2_requestbuffers {
            count: 6,
            typ: V4L2_BUF_TYPE_VIDEO_OUTPUT_MPLANE,
            memory: V4L2_MEMORY_MMAP,
            ..Default::default()
        };
        if unsafe { libc::ioctl(fd, VIDIOC_REQBUFS as _, &mut req_out) } == 0 && req_out.count > 0 {
            out_bufs = Vec::with_capacity(req_out.count as usize);
            for i in 0..req_out.count {
                let mut planes = [v4l2_plane::default(); 1];
                let mut buf = v4l2_buffer {
                    index: i,
                    typ: V4L2_BUF_TYPE_VIDEO_OUTPUT_MPLANE,
                    memory: V4L2_MEMORY_MMAP,
                    m_planes: planes.as_mut_ptr() as u64,
                    length: 1,
                    ..Default::default()
                };
                if unsafe { libc::ioctl(fd, VIDIOC_QUERYBUF as _, &mut buf) } != 0 {
                    return Err(format!(
                        "V4L2 QUERYBUF(OUTPUT #{i}) 失败：{}",
                        std::io::Error::last_os_error()
                    ));
                }
                let len = planes[0].length as usize;
                let ptr = unsafe {
                    libc::mmap(
                        std::ptr::null_mut(),
                        len,
                        libc::PROT_READ | libc::PROT_WRITE,
                        libc::MAP_SHARED,
                        fd,
                        planes[0].m_mem_offset as libc::off_t,
                    )
                };
                if ptr == libc::MAP_FAILED {
                    return Err(format!(
                        "V4L2 mmap(OUTPUT #{i}) 失败：{}",
                        std::io::Error::last_os_error()
                    ));
                }
                out_bufs.push(MappedBuf {
                    ptr: ptr as *mut u8,
                    len,
                    dmabuf_fd: -1,
                    queued: false,
                });
            }
        } else {
            let ion_alloc = IonAllocator::open()?;
            let mut req_u = v4l2_requestbuffers {
                count: 6,
                typ: V4L2_BUF_TYPE_VIDEO_OUTPUT_MPLANE,
                memory: V4L2_MEMORY_USERPTR,
                ..Default::default()
            };
            if unsafe { libc::ioctl(fd, VIDIOC_REQBUFS as _, &mut req_u) } != 0 || req_u.count == 0
            {
                return Err(format!(
                    "V4L2 REQBUFS(OUTPUT USERPTR) 失败：{}",
                    std::io::Error::last_os_error()
                ));
            }
            let alloc_sz = (out_fmt.pix_mp.plane_fmt[0].sizeimage as usize).max(out_buf_size as usize);
            out_bufs = Vec::with_capacity(req_u.count as usize);
            for _ in 0..req_u.count {
                out_bufs.push(ion_alloc.alloc_mapped(alloc_sz)?);
            }
            memory_mode = V4L2_MEMORY_USERPTR;
            ion = Some(ion_alloc);
        }

        // 5. Start OUTPUT streaming immediately so firmware parses initial headers & fires SOURCE_CHANGE
        let out_typ = V4L2_BUF_TYPE_VIDEO_OUTPUT_MPLANE;
        if unsafe { libc::ioctl(fd, VIDIOC_STREAMON as _, &out_typ) } != 0 {
            return Err(format!(
                "V4L2 STREAMON(OUTPUT) 失败：{}",
                std::io::Error::last_os_error()
            ));
        }

        let geom = CaptureGeom {
            coded_w: init_w,
            coded_h: init_h,
            crop_x: 0,
            crop_y: 0,
            crop_w: init_w,
            crop_h: init_h,
            y_stride: init_w,
            uv_stride: init_w,
            uv_offset: init_w * init_h,
            num_planes: if dev.capture_pixfmt == V4L2_PIX_FMT_NV12M {
                2
            } else {
                1
            },
            bt709: hint_bt709,
        };

        let mut dec = Self {
            file,
            device_path: dev.path,
            driver: dev.driver,
            codec,
            capture_pixfmt: dev.capture_pixfmt,
            memory_mode,
            ion,
            hint_w,
            hint_h,
            cap_v4l2_planes: geom.num_planes as usize,
            has_extradata_plane: false,
            out_bufs,
            cap_planes: Vec::new(),
            out_streaming: true,
            cap_streaming: false,
            geom,
            generation: 0,
            draining: false,
            eos_reached: false,
        };

        // Qualcomm Android `msm-vidc` uses dual-queue gating: Venus does NOT transition to
        // `MSM_VIDC_START_DONE` until BOTH OUTPUT and CAPTURE queues call `STREAMON`.
        // Pre-allocate and stream CAPTURE up front in USERPTR mode (and still handle dynamic
        // `PORT_SETTINGS_CHANGED_INSUFFICIENT` if the actual bitstream needs larger/more buffers).
        if dec.memory_mode == V4L2_MEMORY_USERPTR {
            dec.setup_capture_queue()?;
        }

        Ok(dec)
    }

    pub fn is_eos(&self) -> bool {
        self.eos_reached
    }

    pub fn capture_buffer_count(&self) -> usize {
        self.cap_planes.len()
    }

    /// Return CPU-mapped NV12 `(y_plane, uv_plane)` slices for capture buffer `idx`
    /// (used for Tier-2 NEON fallback, 90° software-rotated scanout, and JPEG thumbnails).
    pub fn capture_nv12_slices(&self, idx: u32) -> Option<(&[u8], &[u8])> {
        let planes = self.cap_planes.get(idx as usize)?;
        if planes.is_empty() || planes[0].ptr.is_null() {
            return None;
        }
        let p0 = unsafe { std::slice::from_raw_parts(planes[0].ptr, planes[0].len) };
        if !self.has_extradata_plane && planes.len() >= 2 && !planes[1].ptr.is_null() {
            let p1 = unsafe { std::slice::from_raw_parts(planes[1].ptr, planes[1].len) };
            Some((p0, p1))
        } else {
            let uv_off = (self.geom.uv_offset as usize).min(p0.len());
            Some((&p0[..uv_off], &p0[uv_off..]))
        }
    }

    /// Reclaim completed OUTPUT buffers so new compressed packets can be queued.
    fn reclaim_output_bufs(&mut self) {
        let fd = self.file.as_raw_fd();
        loop {
            let mut planes = [v4l2_plane::default(); 1];
            let mut buf = v4l2_buffer {
                typ: V4L2_BUF_TYPE_VIDEO_OUTPUT_MPLANE,
                memory: self.memory_mode,
                m_planes: planes.as_mut_ptr() as u64,
                length: 1,
                ..Default::default()
            };
            if unsafe { libc::ioctl(fd, VIDIOC_DQBUF as _, &mut buf) } != 0 {
                break;
            }
            if let Some(slot) = self.out_bufs.get_mut(buf.index as usize) {
                slot.queued = false;
            }
        }
    }

    /// Poll and process V4L2 events (`SOURCE_CHANGE` / `MSM_VIDC_PORT_RECONFIG` -> CAPTURE setup; `EOS`).
    pub fn handle_events(&mut self) -> Result<bool, String> {
        let fd = self.file.as_raw_fd();
        let mut reconfigured = false;
        loop {
            let mut ev = v4l2_event::default();
            if unsafe { libc::ioctl(fd, VIDIOC_DQEVENT as _, &mut ev) } != 0 {
                break;
            }
            match ev.typ {
                V4L2_EVENT_SOURCE_CHANGE => {
                    let changes =
                        u32::from_ne_bytes([ev.u_data[0], ev.u_data[1], ev.u_data[2], ev.u_data[3]]);
                    if (changes & V4L2_EVENT_SRC_CH_RESOLUTION) != 0 || !self.cap_streaming {
                        self.setup_capture_queue()?;
                        reconfigured = true;
                    }
                }
                V4L2_EVENT_MSM_VIDC_PORT_SUFF => {
                    if !self.cap_streaming {
                        self.setup_capture_queue()?;
                        reconfigured = true;
                    } else {
                        self.refresh_capture_crop();
                    }
                }
                V4L2_EVENT_MSM_VIDC_PORT_INSUFF => {
                    self.setup_capture_queue()?;
                    reconfigured = true;
                }
                V4L2_EVENT_MSM_VIDC_SYS_ERROR => {
                    return Err("V4L2 msm-vidc 硬件解码会话异常（SYS_ERROR）".to_string());
                }
                V4L2_EVENT_EOS => {
                    self.eos_reached = true;
                }
                _ => {}
            }
        }
        Ok(reconfigured)
    }

    /// Query visible display crop via `G_SELECTION(COMPOSE)` -> `G_SELECTION(CROP)` -> legacy
    /// `G_CROP`, falling back to clamping 16px H.264/HEVC macroblock rounding padding against the
    /// container's `hint_w x hint_h` (e.g. `1088x1920` -> `1080x1920` on Qualcomm `msm-vidc`).
    fn query_visible_crop(&self, coded_w: u32, coded_h: u32) -> (u32, u32, u32, u32) {
        let fd = self.file.as_raw_fd();
        for target in [V4L2_SEL_TGT_COMPOSE, V4L2_SEL_TGT_CROP] {
            let mut sel = v4l2_selection {
                typ: V4L2_BUF_TYPE_VIDEO_CAPTURE_MPLANE,
                target,
                ..Default::default()
            };
            if unsafe { libc::ioctl(fd, VIDIOC_G_SELECTION as _, &mut sel) } == 0
                && sel.r.width > 0
                && sel.r.height > 0
            {
                return (
                    sel.r.left.max(0) as u32,
                    sel.r.top.max(0) as u32,
                    sel.r.width.min(coded_w),
                    sel.r.height.min(coded_h),
                );
            }
        }
        let mut crop = v4l2_crop {
            typ: V4L2_BUF_TYPE_VIDEO_CAPTURE_MPLANE,
            ..Default::default()
        };
        if unsafe { libc::ioctl(fd, VIDIOC_G_CROP as _, &mut crop) } == 0
            && crop.c.width > 0
            && crop.c.height > 0
        {
            return (
                crop.c.left.max(0) as u32,
                crop.c.top.max(0) as u32,
                crop.c.width.min(coded_w),
                crop.c.height.min(coded_h),
            );
        }
        let cw = if self.hint_w > 0 && coded_w > self.hint_w && coded_w - self.hint_w < 16 {
            self.hint_w
        } else {
            coded_w
        };
        let ch = if self.hint_h > 0 && coded_h > self.hint_h && coded_h - self.hint_h < 16 {
            self.hint_h
        } else {
            coded_h
        };
        (0, 0, cw, ch)
    }

    /// Refresh visible compose crop / dimensions in-place when `PORT_SETTINGS_CHANGED_SUFFICIENT`
    /// fires (existing CAPTURE buffers are already large enough, no reallocation needed).
    fn refresh_capture_crop(&mut self) {
        let fd = self.file.as_raw_fd();
        let mut fmt = v4l2_format {
            typ: V4L2_BUF_TYPE_VIDEO_CAPTURE_MPLANE,
            ..Default::default()
        };
        if unsafe { libc::ioctl(fd, VIDIOC_G_FMT as _, &mut fmt) } == 0 {
            let coded_w = fmt.pix_mp.width.max(16);
            let coded_h = fmt.pix_mp.height.max(16);
            let y_stride = fmt.pix_mp.plane_fmt[0].bytesperline.max(coded_w);
            let scanlines = (fmt.pix_mp.plane_fmt[0].reserved[0] as u32).max(coded_h);
            self.geom.coded_w = coded_w;
            self.geom.coded_h = coded_h;
            self.geom.y_stride = y_stride;
            if self.geom.num_planes == 1 {
                self.geom.uv_stride = y_stride;
                self.geom.uv_offset = y_stride.saturating_mul(scanlines);
            }
            let (cx, cy, cw, ch) = self.query_visible_crop(coded_w, coded_h);
            self.geom.crop_x = cx;
            self.geom.crop_y = cy;
            self.geom.crop_w = cw;
            self.geom.crop_h = ch;
        }
    }

    /// Query negotiated CAPTURE format + visible crop + min buffer count, allocate DMA-BUFs
    /// (via `EXPBUF` for MMAP or `/dev/ion` for Qualcomm USERPTR), queue all CAPTURE buffers,
    /// and start CAPTURE streaming.
    fn setup_capture_queue(&mut self) -> Result<(), String> {
        let fd = self.file.as_raw_fd();
        self.teardown_capture_queue();

        // 1. Read firmware-negotiated CAPTURE format
        let mut fmt = v4l2_format {
            typ: V4L2_BUF_TYPE_VIDEO_CAPTURE_MPLANE,
            ..Default::default()
        };
        if unsafe { libc::ioctl(fd, VIDIOC_G_FMT as _, &mut fmt) } != 0 {
            return Err(format!(
                "V4L2 G_FMT(CAPTURE) 失败：{}",
                std::io::Error::last_os_error()
            ));
        }
        // Force linear NV12/NV12M if firmware defaulted to a vendor tiled format (e.g. QC08C / Q128)
        if fmt.pix_mp.pixelformat != self.capture_pixfmt {
            fmt.pix_mp.pixelformat = self.capture_pixfmt;
            let _ = unsafe { libc::ioctl(fd, VIDIOC_S_FMT as _, &mut fmt) };
            let _ = unsafe { libc::ioctl(fd, VIDIOC_G_FMT as _, &mut fmt) };
        }
        let v4l2_planes = (fmt.pix_mp.num_planes as usize).clamp(1, 2);
        let coded_w = fmt.pix_mp.width.max(16);
        let coded_h = fmt.pix_mp.height.max(16);
        let y_stride = fmt.pix_mp.plane_fmt[0].bytesperline.max(coded_w);
        // Qualcomm `msm-vidc` stores aligned scanline height in `plane_fmt[0].reserved[0]` (e.g. 2048 for 1920h)
        let scanlines = (fmt.pix_mp.plane_fmt[0].reserved[0] as u32).max(coded_h);
        let has_extradata_plane = self.capture_pixfmt == V4L2_PIX_FMT_NV12
            && v4l2_planes >= 2
            && fmt.pix_mp.plane_fmt[1].bytesperline == 0;
        let pixel_planes = if has_extradata_plane { 1 } else { v4l2_planes };
        let uv_stride = if pixel_planes >= 2 {
            fmt.pix_mp.plane_fmt[1].bytesperline.max(y_stride)
        } else {
            y_stride
        };
        let uv_offset = if pixel_planes == 1 {
            y_stride.saturating_mul(scanlines)
        } else {
            0
        };

        // 2. Query visible crop rectangle (G_SELECTION -> legacy G_CROP -> macroblock hint clamp)
        let (crop_x, crop_y, crop_w, crop_h) = self.query_visible_crop(coded_w, coded_h);

        let bt709 = if fmt.pix_mp.colorspace == V4L2_COLORSPACE_REC709 {
            true
        } else if fmt.pix_mp.colorspace != 0 {
            false
        } else {
            crop_w >= 1280 || crop_h >= 720
        };

        // 3. Query minimum required capture buffers + headroom for DRM scanout hold
        let mut ctrl = v4l2_control {
            id: V4L2_CID_MIN_BUFFERS_FOR_CAPTURE,
            value: 0,
        };
        let min_bufs = if unsafe { libc::ioctl(fd, VIDIOC_G_CTRL as _, &mut ctrl) } == 0
            && ctrl.value > 0
        {
            ctrl.value as u32
        } else {
            6
        };
        // Zero-Copy DRM overlay can simultaneously hold prev_hw_frame + active_hw_frame +
        // pending st.hw_frame + paced frame (4 buffers outside the driver), so reserve +6 headroom
        // above MIN_BUFFERS_FOR_CAPTURE to prevent Venus DPB starvation on B-frame pyramids.
        let req_count = (min_bufs + 6).clamp(8, 24);
        let mut req = v4l2_requestbuffers {
            count: req_count,
            typ: V4L2_BUF_TYPE_VIDEO_CAPTURE_MPLANE,
            memory: self.memory_mode,
            ..Default::default()
        };
        if unsafe { libc::ioctl(fd, VIDIOC_REQBUFS as _, &mut req) } != 0 || req.count == 0 {
            return Err(format!(
                "V4L2 REQBUFS(CAPTURE count={req_count} mem={}) 失败：{}",
                self.memory_mode,
                std::io::Error::last_os_error()
            ));
        }

        // 4. Allocate & map every CAPTURE buffer
        let mut all_caps = Vec::with_capacity(req.count as usize);
        if self.memory_mode == V4L2_MEMORY_USERPTR {
            let ion = self
                .ion
                .as_ref()
                .ok_or_else(|| "V4L2 USERPTR 缺少 ION 分配器".to_string())?;
            for _idx in 0..req.count {
                let mut mapped_planes = Vec::with_capacity(v4l2_planes);
                for p_idx in 0..v4l2_planes {
                    let sz = (fmt.pix_mp.plane_fmt[p_idx].sizeimage as usize).max(4096);
                    mapped_planes.push(ion.alloc_mapped(sz)?);
                }
                all_caps.push(mapped_planes);
            }
        } else {
            for idx in 0..req.count {
                let mut planes = [v4l2_plane::default(); 2];
                let mut buf = v4l2_buffer {
                    index: idx,
                    typ: V4L2_BUF_TYPE_VIDEO_CAPTURE_MPLANE,
                    memory: V4L2_MEMORY_MMAP,
                    m_planes: planes.as_mut_ptr() as u64,
                    length: v4l2_planes as u32,
                    ..Default::default()
                };
                if unsafe { libc::ioctl(fd, VIDIOC_QUERYBUF as _, &mut buf) } != 0 {
                    return Err(format!(
                        "V4L2 QUERYBUF(CAPTURE #{idx}) 失败：{}",
                        std::io::Error::last_os_error()
                    ));
                }
                let mut mapped_planes = Vec::with_capacity(v4l2_planes);
                for (p_idx, pl) in planes.iter().take(v4l2_planes).enumerate() {
                    let len = pl.length as usize;
                    let ptr = unsafe {
                        libc::mmap(
                            std::ptr::null_mut(),
                            len,
                            libc::PROT_READ,
                            libc::MAP_SHARED,
                            fd,
                            pl.m_mem_offset as libc::off_t,
                        )
                    };
                    if ptr == libc::MAP_FAILED {
                        return Err(format!(
                            "V4L2 mmap(CAPTURE #{idx} p{p_idx}) 失败：{}",
                            std::io::Error::last_os_error()
                        ));
                    }
                    let mut exp = v4l2_exportbuffer {
                        typ: V4L2_BUF_TYPE_VIDEO_CAPTURE_MPLANE,
                        index: idx,
                        plane: p_idx as u32,
                        flags: (libc::O_CLOEXEC | libc::O_RDWR) as u32,
                        fd: -1,
                        ..Default::default()
                    };
                    let dmabuf_fd = if unsafe { libc::ioctl(fd, VIDIOC_EXPBUF as _, &mut exp) } == 0
                    {
                        exp.fd
                    } else {
                        -1
                    };
                    mapped_planes.push(MappedBuf {
                        ptr: ptr as *mut u8,
                        len,
                        dmabuf_fd,
                        queued: false,
                    });
                }
                all_caps.push(mapped_planes);
            }
        }

        self.cap_v4l2_planes = v4l2_planes;
        self.has_extradata_plane = has_extradata_plane;
        self.cap_planes = all_caps;
        self.geom = CaptureGeom {
            coded_w,
            coded_h,
            crop_x,
            crop_y,
            crop_w,
            crop_h,
            y_stride,
            uv_stride,
            uv_offset,
            num_planes: pixel_planes as u8,
            bt709,
        };
        self.generation = NEXT_V4L2_GEN.fetch_add(1, Ordering::Relaxed);

        // Queue every capture buffer before STREAMON
        for idx in 0..self.cap_planes.len() as u32 {
            self.recycle_frame(idx)?;
        }

        let cap_typ = V4L2_BUF_TYPE_VIDEO_CAPTURE_MPLANE;
        if unsafe { libc::ioctl(fd, VIDIOC_STREAMON as _, &cap_typ) } != 0 {
            return Err(format!(
                "V4L2 STREAMON(CAPTURE) 失败：{}",
                std::io::Error::last_os_error()
            ));
        }
        self.cap_streaming = true;
        eprintln!(
            "aginx-term: V4L2 {} ({}) {} ready: {}x{} (coded {}x{}, stride={}, scan={}, uv_off={}, bufs={}, mem={}, extra={}, dmabuf={})",
            self.driver,
            self.device_path.display(),
            self.codec.label(),
            crop_w,
            crop_h,
            coded_w,
            coded_h,
            y_stride,
            scanlines,
            uv_offset,
            self.cap_planes.len(),
            if self.memory_mode == V4L2_MEMORY_USERPTR { "ION-USERPTR" } else { "MMAP" },
            has_extradata_plane,
            self.cap_planes
                .first()
                .and_then(|p| p.first())
                .map(|b| b.dmabuf_fd >= 0)
                .unwrap_or(false)
        );
        Ok(())
    }

    /// Qualcomm `msm-vidc` async port flush (`V4L2_DEC_QCOM_CMD_FLUSH`): asks Venus firmware to
    /// release all queued buffers on the requested port(s) and drains `DQBUF` until `FLUSH_DONE`
    /// arrives. Prevents SMMU page faults and vb2 active-buffer warnings before `STREAMOFF` / Seek.
    fn qcom_flush_ports(&mut self, flush_flags: u32) -> bool {
        let fd = self.file.as_raw_fd();
        let mut cmd = v4l2_decoder_cmd {
            cmd: V4L2_DEC_QCOM_CMD_FLUSH,
            flags: flush_flags,
            ..Default::default()
        };
        if unsafe { libc::ioctl(fd, VIDIOC_DECODER_CMD as _, &mut cmd) } != 0 {
            return false;
        }
        let flush_out = (flush_flags & V4L2_QCOM_CMD_FLUSH_OUTPUT) != 0;
        let flush_cap = (flush_flags & V4L2_QCOM_CMD_FLUSH_CAPTURE) != 0;
        let cap_planes = self.cap_v4l2_planes.clamp(1, 2) as u32;
        let deadline = std::time::Instant::now() + std::time::Duration::from_millis(300);
        let mut flush_done = false;
        while std::time::Instant::now() < deadline {
            if flush_out {
                self.reclaim_output_bufs();
            }
            if flush_cap && self.cap_streaming {
                loop {
                    let mut planes = [v4l2_plane::default(); 2];
                    let mut buf = v4l2_buffer {
                        typ: V4L2_BUF_TYPE_VIDEO_CAPTURE_MPLANE,
                        memory: self.memory_mode,
                        m_planes: planes.as_mut_ptr() as u64,
                        length: cap_planes,
                        ..Default::default()
                    };
                    if unsafe { libc::ioctl(fd, VIDIOC_DQBUF as _, &mut buf) } != 0 {
                        break;
                    }
                    if let Some(p) = self.cap_planes.get_mut(buf.index as usize) {
                        for b in p.iter_mut() {
                            b.queued = false;
                        }
                    }
                }
            }
            loop {
                let mut ev = v4l2_event::default();
                if unsafe { libc::ioctl(fd, VIDIOC_DQEVENT as _, &mut ev) } != 0 {
                    break;
                }
                if ev.typ == V4L2_EVENT_MSM_VIDC_FLUSH_DONE {
                    flush_done = true;
                } else if ev.typ == V4L2_EVENT_EOS {
                    self.eos_reached = true;
                }
            }
            if flush_done {
                break;
            }
            self.poll_wait(15);
        }
        // Final sweep after FLUSH_DONE so every returned buffer is dequeued from vb2
        if flush_out {
            self.reclaim_output_bufs();
        }
        if flush_cap && self.cap_streaming {
            loop {
                let mut planes = [v4l2_plane::default(); 2];
                let mut buf = v4l2_buffer {
                    typ: V4L2_BUF_TYPE_VIDEO_CAPTURE_MPLANE,
                    memory: self.memory_mode,
                    m_planes: planes.as_mut_ptr() as u64,
                    length: cap_planes,
                    ..Default::default()
                };
                if unsafe { libc::ioctl(fd, VIDIOC_DQBUF as _, &mut buf) } != 0 {
                    break;
                }
                if let Some(p) = self.cap_planes.get_mut(buf.index as usize) {
                    for b in p.iter_mut() {
                        b.queued = false;
                    }
                }
            }
        }
        flush_done
    }

    fn teardown_capture_queue(&mut self) {
        let fd = self.file.as_raw_fd();
        if self.cap_streaming {
            if self.memory_mode == V4L2_MEMORY_USERPTR {
                self.qcom_flush_ports(V4L2_QCOM_CMD_FLUSH_CAPTURE);
            }
            let cap_typ = V4L2_BUF_TYPE_VIDEO_CAPTURE_MPLANE;
            unsafe {
                libc::ioctl(fd, VIDIOC_STREAMOFF as _, &cap_typ);
            }
            self.cap_streaming = false;
        }
        // Release kernel/SMMU vb2 buffer references BEFORE closing ION DMA-BUF fds!
        let mut req = v4l2_requestbuffers {
            count: 0,
            typ: V4L2_BUF_TYPE_VIDEO_CAPTURE_MPLANE,
            memory: self.memory_mode,
            ..Default::default()
        };
        unsafe {
            libc::ioctl(fd, VIDIOC_REQBUFS as _, &mut req);
        }
        self.cap_planes.clear();
    }

    /// Queue one compressed access unit (`pts_ms` preserved across B-frame reordering).
    /// Returns `Ok(true)` if queued, `Ok(false)` if all OUTPUT slots are currently full.
    pub fn queue_packet(&mut self, data: &[u8], pts_ms: u64) -> Result<bool, String> {
        if data.is_empty() {
            return Ok(true);
        }
        self.reclaim_output_bufs();
        let Some(idx) = self.out_bufs.iter().position(|b| !b.queued) else {
            return Ok(false);
        };
        let slot = &mut self.out_bufs[idx];
        if data.len() > slot.len {
            return Err(format!(
                "压缩帧过大（{} > {} 字节）",
                data.len(),
                slot.len
            ));
        }
        if self.memory_mode == V4L2_MEMORY_USERPTR {
            dmabuf_sync(slot.dmabuf_fd, DMA_BUF_SYNC_START | DMA_BUF_SYNC_WRITE);
        }
        unsafe {
            std::ptr::copy_nonoverlapping(data.as_ptr(), slot.ptr, data.len());
        }
        let mut planes = [v4l2_plane {
            bytesused: data.len() as u32,
            length: slot.len as u32,
            ..Default::default()
        }];
        if self.memory_mode == V4L2_MEMORY_USERPTR {
            dmabuf_sync(slot.dmabuf_fd, DMA_BUF_SYNC_END | DMA_BUF_SYNC_WRITE);
            planes[0].set_userptr(slot.ptr as u64);
            planes[0].reserved[0] = slot.dmabuf_fd as u32;
            planes[0].reserved[1] = 0;
        }
        let mut buf = v4l2_buffer {
            index: idx as u32,
            typ: V4L2_BUF_TYPE_VIDEO_OUTPUT_MPLANE,
            memory: self.memory_mode,
            timestamp: v4l2_timeval {
                tv_sec: (pts_ms / 1000) as i64,
                tv_usec: ((pts_ms % 1000) * 1000) as i64,
            },
            m_planes: planes.as_mut_ptr() as u64,
            length: 1,
            ..Default::default()
        };
        let fd = self.file.as_raw_fd();
        if unsafe { libc::ioctl(fd, VIDIOC_QBUF as _, &mut buf) } != 0 {
            return Err(format!(
                "V4L2 QBUF(OUTPUT #{idx}) 失败：{}",
                std::io::Error::last_os_error()
            ));
        }
        slot.queued = true;
        Ok(true)
    }

    /// Try to dequeue one decoded NV12 frame (non-blocking). Processes any pending events first.
    pub fn try_dequeue_frame(&mut self) -> Result<Option<DecodedHwFrame>, String> {
        let _ = self.handle_events()?;
        self.reclaim_output_bufs();
        if !self.cap_streaming {
            return Ok(None);
        }
        let v4l2_planes = self.cap_v4l2_planes.clamp(1, 2);
        let fd = self.file.as_raw_fd();
        loop {
            let mut planes = [v4l2_plane::default(); 2];
            let mut buf = v4l2_buffer {
                typ: V4L2_BUF_TYPE_VIDEO_CAPTURE_MPLANE,
                memory: self.memory_mode,
                m_planes: planes.as_mut_ptr() as u64,
                length: v4l2_planes as u32,
                ..Default::default()
            };
            if unsafe { libc::ioctl(fd, VIDIOC_DQBUF as _, &mut buf) } != 0 {
                let err = std::io::Error::last_os_error();
                let raw = err.raw_os_error().unwrap_or(0);
                if raw == libc::EAGAIN || raw == libc::EPIPE {
                    if raw == libc::EPIPE {
                        self.eos_reached = true;
                    }
                    return Ok(None);
                }
                return Err(format!("V4L2 DQBUF(CAPTURE) 失败：{err}"));
            }
            let idx = buf.index;
            if let Some(p) = self.cap_planes.get_mut(idx as usize) {
                for b in p.iter_mut() {
                    b.queued = false;
                }
            }
            let is_last = (buf.flags & V4L2_BUF_FLAG_LAST) != 0;
            if is_last {
                self.eos_reached = true;
            }
            // Empty or error-flagged EOS sentinel buffer -> recycle immediately and stop
            if planes[0].bytesused == 0 || (buf.flags & V4L2_BUF_FLAG_ERROR) != 0 {
                if !is_last {
                    let _ = self.recycle_frame(idx);
                    continue;
                }
                let _ = self.recycle_frame(idx);
                return Ok(None);
            }
            let pts_ms = (buf.timestamp.tv_sec.max(0) as u64)
                .saturating_mul(1000)
                .saturating_add((buf.timestamp.tv_usec.max(0) as u64) / 1000);
            let p_ref = &self.cap_planes[idx as usize];
            let y_dmabuf_fd = p_ref[0].dmabuf_fd;
            if self.memory_mode == V4L2_MEMORY_USERPTR {
                dmabuf_sync(y_dmabuf_fd, DMA_BUF_SYNC_START | DMA_BUF_SYNC_READ);
            }
            let uv_dmabuf_fd = if !self.has_extradata_plane && p_ref.len() >= 2 {
                p_ref[1].dmabuf_fd
            } else {
                y_dmabuf_fd
            };
            return Ok(Some(DecodedHwFrame {
                buf_idx: idx,
                pts_ms,
                y_dmabuf_fd,
                uv_dmabuf_fd,
                geom: self.geom,
                is_last,
            }));
        }
    }

    /// Return a previously dequeued CAPTURE buffer back to the V4L2 driver once display is done with it.
    pub fn recycle_frame(&mut self, idx: u32) -> Result<(), String> {
        let Some(pl_vec) = self.cap_planes.get_mut(idx as usize) else {
            return Ok(());
        };
        if pl_vec.first().map(|b| b.queued).unwrap_or(true) {
            return Ok(());
        }
        let num_planes = pl_vec.len().clamp(1, 2);
        let mut planes = [v4l2_plane::default(); 2];
        for (i, mb) in pl_vec.iter().take(num_planes).enumerate() {
            planes[i].length = mb.len as u32;
            if self.memory_mode == V4L2_MEMORY_USERPTR {
                if i == 0 {
                    dmabuf_sync(mb.dmabuf_fd, DMA_BUF_SYNC_END | DMA_BUF_SYNC_READ);
                }
                planes[i].set_userptr(mb.ptr as u64);
                planes[i].reserved[0] = mb.dmabuf_fd as u32;
                planes[i].reserved[1] = 0;
            }
        }
        let mut buf = v4l2_buffer {
            index: idx,
            typ: V4L2_BUF_TYPE_VIDEO_CAPTURE_MPLANE,
            memory: self.memory_mode,
            m_planes: planes.as_mut_ptr() as u64,
            length: num_planes as u32,
            ..Default::default()
        };
        let fd = self.file.as_raw_fd();
        if unsafe { libc::ioctl(fd, VIDIOC_QBUF as _, &mut buf) } != 0 {
            return Err(format!(
                "V4L2 QBUF(CAPTURE #{idx}) 失败：{}",
                std::io::Error::last_os_error()
            ));
        }
        for b in pl_vec.iter_mut() {
            b.queued = true;
        }
        Ok(())
    }

    /// Wait up to `timeout_ms` for any decoder readiness (CAPTURE ready, OUTPUT space, or V4L2 event).
    pub fn poll_wait(&self, timeout_ms: i32) {
        let mut pfd = libc::pollfd {
            fd: self.file.as_raw_fd(),
            events: libc::POLLIN | libc::POLLOUT | libc::POLLPRI,
            revents: 0,
        };
        unsafe {
            libc::poll(&mut pfd, 1, timeout_ms);
        }
    }

    /// Signal end-of-stream (`V4L2_DEC_CMD_STOP`) so firmware flushes all B-frame-buffered frames.
    pub fn begin_drain(&mut self) {
        if self.draining {
            return;
        }
        self.draining = true;
        let mut cmd = v4l2_decoder_cmd {
            cmd: V4L2_DEC_CMD_STOP,
            ..Default::default()
        };
        unsafe {
            libc::ioctl(self.file.as_raw_fd(), VIDIOC_DECODER_CMD as _, &mut cmd);
        }
    }

    /// Flush the compressed OUTPUT queue cleanly for instant keyframe Seek per Linux Kernel
    /// Stateful Video Decoder Spec §4.5.1.8 ("Seek"): keeps CAPTURE streaming & all DRM-imported
    /// NV12 DMA-BUF handles alive (avoiding `VENUS_DEC_STATE_DEINIT` teardown on `qcom-venus`),
    /// drains any stale pre-seek CAPTURE frames back to the driver, and restarts OUTPUT.
    pub fn flush(&mut self) -> Result<(), String> {
        let fd = self.file.as_raw_fd();
        if self.memory_mode == V4L2_MEMORY_USERPTR {
            let flags = if self.cap_streaming {
                V4L2_QCOM_CMD_FLUSH_OUTPUT | V4L2_QCOM_CMD_FLUSH_CAPTURE
            } else {
                V4L2_QCOM_CMD_FLUSH_OUTPUT
            };
            if !self.qcom_flush_ports(flags) {
                return Err("V4L2 msm-vidc QCOM_CMD_FLUSH 超时或不支持".to_string());
            }
            self.draining = false;
            self.eos_reached = false;
            if self.cap_streaming {
                for idx in 0..self.cap_planes.len() as u32 {
                    self.recycle_frame(idx)?;
                }
            }
            return Ok(());
        }
        let out_typ = V4L2_BUF_TYPE_VIDEO_OUTPUT_MPLANE;
        if self.out_streaming {
            unsafe {
                libc::ioctl(fd, VIDIOC_STREAMOFF as _, &out_typ);
            }
            self.out_streaming = false;
        }
        for b in &mut self.out_bufs {
            b.queued = false;
        }

        // Non-blocking drain of any already-decoded pre-seek CAPTURE frames back to the queue
        if self.cap_streaming {
            let num_planes = self.cap_v4l2_planes.clamp(1, 2) as u32;
            for _ in 0..self.cap_planes.len().max(1) {
                let mut planes = [v4l2_plane::default(); 2];
                let mut buf = v4l2_buffer {
                    typ: V4L2_BUF_TYPE_VIDEO_CAPTURE_MPLANE,
                    memory: self.memory_mode,
                    m_planes: planes.as_mut_ptr() as u64,
                    length: num_planes,
                    ..Default::default()
                };
                if unsafe { libc::ioctl(fd, VIDIOC_DQBUF as _, &mut buf) } != 0 {
                    break;
                }
                let idx = buf.index;
                if let Some(p) = self.cap_planes.get_mut(idx as usize) {
                    for b in p.iter_mut() {
                        b.queued = false;
                    }
                }
                let _ = self.recycle_frame(idx);
            }
        }

        let was_draining = self.draining || self.eos_reached;
        self.draining = false;
        self.eos_reached = false;

        if unsafe { libc::ioctl(fd, VIDIOC_STREAMON as _, &out_typ) } != 0 {
            return Err(format!(
                "V4L2 STREAMON(OUTPUT flush) 失败：{}",
                std::io::Error::last_os_error()
            ));
        }
        self.out_streaming = true;

        if was_draining {
            let mut cmd = v4l2_decoder_cmd {
                cmd: V4L2_DEC_CMD_START,
                ..Default::default()
            };
            if unsafe { libc::ioctl(fd, VIDIOC_DECODER_CMD as _, &mut cmd) } != 0 {
                return Err(format!(
                    "V4L2 DEC_CMD_START(flush) 失败：{}",
                    std::io::Error::last_os_error()
                ));
            }
        }
        Ok(())
    }
}

impl Drop for V4l2Decoder {
    fn drop(&mut self) {
        let fd = self.file.as_raw_fd();
        if self.memory_mode == V4L2_MEMORY_USERPTR && (self.out_streaming || self.cap_streaming) {
            let mut flags = 0u32;
            if self.out_streaming {
                flags |= V4L2_QCOM_CMD_FLUSH_OUTPUT;
            }
            if self.cap_streaming {
                flags |= V4L2_QCOM_CMD_FLUSH_CAPTURE;
            }
            self.qcom_flush_ports(flags);
        }
        if self.out_streaming {
            let out_typ = V4L2_BUF_TYPE_VIDEO_OUTPUT_MPLANE;
            unsafe {
                libc::ioctl(fd, VIDIOC_STREAMOFF as _, &out_typ);
            }
            self.out_streaming = false;
        }
        self.teardown_capture_queue();
        let mut req = v4l2_requestbuffers {
            count: 0,
            typ: V4L2_BUF_TYPE_VIDEO_OUTPUT_MPLANE,
            memory: self.memory_mode,
            ..Default::default()
        };
        unsafe {
            libc::ioctl(fd, VIDIOC_REQBUFS as _, &mut req);
        }
        self.out_bufs.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v4l2_uapi_struct_layouts_and_ioctl_numbers_match_arm64_linux() {
        assert_eq!(std::mem::size_of::<ion_heap_data>(), 52);
        assert_eq!(std::mem::size_of::<ion_heap_query>(), 24);
        assert_eq!(std::mem::size_of::<ion_allocation_data>(), 24);
        assert_eq!(ION_IOC_ALLOC, 0xC018_4900);
        assert_eq!(ION_IOC_HEAP_QUERY, 0xC018_4908);
        assert_eq!(DMA_BUF_IOCTL_SYNC, 0x4008_6200);
        let mut p = v4l2_plane::default();
        p.set_userptr(0x0000_007F_810E_8000);
        assert_eq!(p.m_mem_offset, 0x810E_8000);
        assert_eq!(p._m_hi, 0x0000_007F);
        assert_eq!(std::mem::size_of::<v4l2_capability>(), 104);
        assert_eq!(std::mem::size_of::<v4l2_fmtdesc>(), 64);
        assert_eq!(std::mem::size_of::<v4l2_plane_pix_format>(), 20);
        assert_eq!(std::mem::size_of::<v4l2_pix_format_mplane>(), 192);
        assert_eq!(std::mem::size_of::<v4l2_format>(), 208);
        assert_eq!(std::mem::offset_of!(v4l2_format, pix_mp), 8);
        assert_eq!(std::mem::offset_of!(v4l2_pix_format_mplane, plane_fmt), 20);
        assert_eq!(std::mem::offset_of!(v4l2_pix_format_mplane, num_planes), 180);
        assert_eq!(std::mem::size_of::<v4l2_requestbuffers>(), 20);
        assert_eq!(std::mem::size_of::<v4l2_plane>(), 64);
        assert_eq!(std::mem::offset_of!(v4l2_plane, m_mem_offset), 8);
        assert_eq!(std::mem::offset_of!(v4l2_plane, data_offset), 16);
        assert_eq!(std::mem::size_of::<v4l2_buffer>(), 88);
        assert_eq!(std::mem::offset_of!(v4l2_buffer, timestamp), 24);
        assert_eq!(std::mem::offset_of!(v4l2_buffer, memory), 60);
        assert_eq!(std::mem::offset_of!(v4l2_buffer, m_planes), 64);
        assert_eq!(std::mem::offset_of!(v4l2_buffer, length), 72);
        assert_eq!(std::mem::size_of::<v4l2_exportbuffer>(), 64);
        assert_eq!(std::mem::size_of::<v4l2_crop>(), 20);
        assert_eq!(VIDIOC_G_CROP, 0xC014_563B);
        assert_eq!(std::mem::size_of::<v4l2_selection>(), 64);
        assert_eq!(std::mem::size_of::<v4l2_event_subscription>(), 32);
        assert_eq!(std::mem::size_of::<v4l2_event>(), 136);
        assert_eq!(std::mem::offset_of!(v4l2_event, u_data), 8);
        assert_eq!(std::mem::offset_of!(v4l2_event, pending), 72);
        assert_eq!(std::mem::offset_of!(v4l2_event, id), 96);
        assert_eq!(std::mem::size_of::<v4l2_decoder_cmd>(), 72);
        assert_eq!(std::mem::size_of::<v4l2_control>(), 8);

        assert_eq!(V4L2_CAP_VIDEO_M2M_MPLANE, 0x0000_4000);
        assert_eq!(V4L2_CAP_VIDEO_M2M, 0x0000_8000);
        assert_eq!(VIDIOC_QUERYCAP, 0x8068_5600);
        assert_eq!(VIDIOC_ENUM_FMT, 0xC040_5602);
        assert_eq!(VIDIOC_G_FMT, 0xC0D0_5604);
        assert_eq!(VIDIOC_S_FMT, 0xC0D0_5605);
        assert_eq!(VIDIOC_REQBUFS, 0xC014_5608);
        assert_eq!(VIDIOC_QUERYBUF, 0xC058_5609);
        assert_eq!(VIDIOC_QBUF, 0xC058_560F);
        assert_eq!(VIDIOC_EXPBUF, 0xC040_5610);
        assert_eq!(VIDIOC_DQBUF, 0xC058_5611);
        assert_eq!(VIDIOC_STREAMON, 0x4004_5612);
        assert_eq!(VIDIOC_STREAMOFF, 0x4004_5613);
        assert_eq!(VIDIOC_G_CTRL, 0xC008_561B);
        assert_eq!(VIDIOC_DQEVENT, 0x8088_5659);
        assert_eq!(VIDIOC_SUBSCRIBE_EVENT, 0x4020_565A);
        assert_eq!(VIDIOC_G_SELECTION, 0xC040_565E);
        assert_eq!(VIDIOC_DECODER_CMD, 0xC048_5660);

        // Negative: on macOS / non-V4L2 hosts, discovery safely returns empty without panicking
        #[cfg(not(target_os = "linux"))]
        {
            assert!(V4l2Decoder::discover_decoders().is_empty());
            assert!(V4l2Decoder::open(VideoCodec::H264, 1920, 1080, true).is_err());
        }
    }
}
