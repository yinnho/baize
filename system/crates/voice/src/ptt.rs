//! Physical side-button reader (D14 `[input.ptt]` in `device.toml`):
//! - **Volume+**: short press = Volume Up (`+6`, never opens camera/viewfinder).
//! - **Volume-**: short press (`< 350ms`) = Volume Down (`-6`); long hold (`>= 350ms`) = PTT voice.
//! - **Power**: owned by `aginx-term` (short press blank/wake, long hold poweroff).

use std::fs::File;
use std::io::Read;
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::io::AsRawFd;

pub const EV_KEY: u16 = 0x01;

pub struct Ptt {
    fds: Vec<(&'static str, File)>,
    /// Key code per fd: `[0]` = Volume- (`key_volume_down`), `[1]` = Volume+ (`key_volume_up`).
    keys: Vec<u16>,
    buf: [u8; 512],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PttEv {
    VolDownPress,
    VolDownRelease,
    VolUp,
}

impl Ptt {
    pub fn open() -> Option<Ptt> {
        let p = hwd::load_or_exit();
        let ipt = &p.input.ptt;
        let mut fds = Vec::new();
        let mut keys = Vec::new();
        for (dev, key) in [
            (&*ipt.device, ipt.key_volume_down),
            (&*ipt.volume_up_device, ipt.key_volume_up),
        ] {
            if let Ok(f) = std::fs::OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_NONBLOCK)
                .open(dev)
            {
                fds.push((dev, f));
                keys.push(key);
            }
        }
        if fds.is_empty() {
            None
        } else {
            Some(Ptt {
                fds,
                keys,
                buf: [0; 512],
            })
        }
    }

    pub fn devs(&self) -> String {
        self.fds
            .iter()
            .map(|(d, _)| *d)
            .collect::<Vec<_>>()
            .join("+")
    }

    pub fn wait(&mut self, timeout_ms: i32) -> Vec<PttEv> {
        let mut pfds: Vec<libc::pollfd> = self
            .fds
            .iter()
            .map(|(_, f)| libc::pollfd {
                fd: f.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            })
            .collect();
        let rc = unsafe { libc::poll(pfds.as_mut_ptr(), pfds.len() as libc::nfds_t, timeout_ms) };
        let mut out = Vec::new();
        if rc > 0 {
            for (i, pfd) in pfds.iter().enumerate() {
                if pfd.revents & libc::POLLIN != 0 {
                    out.extend(self.drain(i));
                }
            }
        }
        out
    }

    fn drain(&mut self, i: usize) -> Vec<PttEv> {
        let mut out = Vec::new();
        loop {
            match self.fds[i].1.read(&mut self.buf) {
                Ok(0) => break,
                Ok(n) => {
                    let mut off = 0;
                    while off + 24 <= n {
                        let ty = u16::from_le_bytes([self.buf[off + 16], self.buf[off + 17]]);
                        let code = u16::from_le_bytes([self.buf[off + 18], self.buf[off + 19]]);
                        let val = i32::from_le_bytes([
                            self.buf[off + 20],
                            self.buf[off + 21],
                            self.buf[off + 22],
                            self.buf[off + 23],
                        ]);
                        if ty == EV_KEY && code == self.keys[i] {
                            match (i, val) {
                                (0, 1) => out.push(PttEv::VolDownPress),
                                (0, 0) => out.push(PttEv::VolDownRelease),
                                // Volume+ press: immediate crisp single-step volume up
                                (1, 1) => out.push(PttEv::VolUp),
                                _ => {}
                            }
                        }
                        off += 24;
                    }
                }
                Err(_) => break,
            }
        }
        out
    }
}
