//! Pure-Rust Linux Netlink helpers for zero-external-tool container networking:
//! - `NETLINK_ROUTE` (`rtnetlink`): create/delete `veth` pairs, move peer into container `netns`,
//!   set link UP + MTU, assign IPv4 addresses, and configure default routes without `/sbin/ip`.
//! - `NETLINK_NETFILTER` (`nf_tables`): idempotently allow `baize-an0` through existing
//!   `table inet filter` (`input` + `forward`, e.g. postmarketOS/Nura default `policy drop`) and
//!   install dedicated `table ip baize_nat` (`postrouting` `masquerade`) without `iptables`/`nft`.

#![allow(dead_code)]

#[cfg(target_os = "linux")]
use anyhow::Result;

const NLA_F_NESTED: u16 = 1 << 15;
const NLM_F_REQUEST: u16 = 0x01;
const NLM_F_ACK: u16 = 0x04;
const NLM_F_ROOT: u16 = 0x100;
const NLM_F_MATCH: u16 = 0x200;
const NLM_F_DUMP: u16 = NLM_F_ROOT | NLM_F_MATCH;
const NLM_F_REPLACE: u16 = 0x100;
const NLM_F_EXCL: u16 = 0x200;
const NLM_F_CREATE: u16 = 0x400;
const NLM_F_APPEND: u16 = 0x800;

const NLMSG_ERROR: u16 = 2;
const NLMSG_DONE: u16 = 3;

const NFNL_SUBSYS_NFTABLES: u16 = 10;
const NFNL_MSG_BATCH_BEGIN: u16 = 0x10;
const NFNL_MSG_BATCH_END: u16 = 0x11;

const NFPROTO_INET: u8 = 1;
const NFPROTO_IPV4: u8 = 2;
const NF_INET_POST_ROUTING: u32 = 4;
const NF_ACCEPT: u32 = 1;

const NFT_MSG_NEWTABLE: u16 = 0;
const NFT_MSG_GETTABLE: u16 = 1;
const NFT_MSG_DELTABLE: u16 = 2;
const NFT_MSG_NEWCHAIN: u16 = 3;
const NFT_MSG_NEWRULE: u16 = 6;
const NFT_MSG_GETRULE: u16 = 7;
const NFT_MSG_DELRULE: u16 = 8;

const NFTA_TABLE_NAME: u16 = 1;

const NFTA_CHAIN_TABLE: u16 = 1;
const NFTA_CHAIN_NAME: u16 = 3;
const NFTA_CHAIN_HOOK: u16 = 4;
const NFTA_CHAIN_POLICY: u16 = 5;
const NFTA_CHAIN_TYPE: u16 = 7;

const NFTA_HOOK_HOOKNUM: u16 = 1;
const NFTA_HOOK_PRIORITY: u16 = 2;

const NFTA_RULE_TABLE: u16 = 1;
const NFTA_RULE_CHAIN: u16 = 2;
const NFTA_RULE_HANDLE: u16 = 3;
const NFTA_RULE_EXPRESSIONS: u16 = 4;
const NFTA_RULE_USERDATA: u16 = 7;

const NFTA_LIST_ELEM: u16 = 1;
const NFTA_EXPR_NAME: u16 = 1;
const NFTA_EXPR_DATA: u16 = 2;

const NFTA_DATA_VALUE: u16 = 1;
const NFTA_DATA_VERDICT: u16 = 2;
const NFTA_VERDICT_CODE: u16 = 1;

const NFTA_IMMEDIATE_DREG: u16 = 1;
const NFTA_IMMEDIATE_DATA: u16 = 2;

const NFTA_BITWISE_SREG: u16 = 1;
const NFTA_BITWISE_DREG: u16 = 2;
const NFTA_BITWISE_LEN: u16 = 3;
const NFTA_BITWISE_MASK: u16 = 4;
const NFTA_BITWISE_XOR: u16 = 5;

const NFTA_CMP_SREG: u16 = 1;
const NFTA_CMP_OP: u16 = 2;
const NFTA_CMP_DATA: u16 = 3;
const NFT_CMP_EQ: u32 = 0;
const NFT_CMP_NEQ: u32 = 1;

const NFTA_PAYLOAD_DREG: u16 = 1;
const NFTA_PAYLOAD_BASE: u16 = 2;
const NFTA_PAYLOAD_OFFSET: u16 = 3;
const NFTA_PAYLOAD_LEN: u16 = 4;
const NFT_PAYLOAD_NETWORK_HEADER: u32 = 1;

const NFTA_META_DREG: u16 = 1;
const NFTA_META_KEY: u16 = 2;
const NFT_META_IIFNAME: u32 = 6;
const NFT_META_OIFNAME: u32 = 7;

const NFTA_CT_DREG: u16 = 1;
const NFTA_CT_KEY: u16 = 2;
const NFT_CT_STATE: u32 = 0;
const NF_CT_STATE_ESTABLISHED_RELATED: u32 = 0x02 | 0x04;

const NFT_REG_VERDICT: u32 = 0;
const NFT_REG_1: u32 = 1;

const NFT_NAT_TABLE: &str = "baize_nat";
const NFT_TAG_PREFIX: &str = "baize-android:";
const NFT_TAG_INPUT: &str = "baize-android:input";
const NFT_TAG_FWD_IN: &str = "baize-android:fwd-in";
const NFT_TAG_FWD_OUT: &str = "baize-android:fwd-out";

#[inline]
fn nl_align(len: usize) -> usize {
    (len + 3) & !3
}

/// Append a Netlink attribute (4-byte header + payload + 4-byte alignment padding).
pub(crate) fn push_nla(buf: &mut Vec<u8>, attr_type: u16, payload: &[u8]) {
    let nla_len = (4 + payload.len()) as u16;
    buf.extend_from_slice(&nla_len.to_ne_bytes());
    buf.extend_from_slice(&attr_type.to_ne_bytes());
    buf.extend_from_slice(payload);
    let pad = nl_align(buf.len()) - buf.len();
    buf.resize(buf.len() + pad, 0);
}

pub(crate) fn push_nla_str(buf: &mut Vec<u8>, attr_type: u16, s: &str) {
    let mut b = Vec::with_capacity(s.len() + 1);
    b.extend_from_slice(s.as_bytes());
    b.push(0);
    push_nla(buf, attr_type, &b);
}

pub(crate) fn push_nla_u32_ne(buf: &mut Vec<u8>, attr_type: u16, v: u32) {
    push_nla(buf, attr_type, &v.to_ne_bytes());
}

pub(crate) fn push_nla_u32_be(buf: &mut Vec<u8>, attr_type: u16, v: u32) {
    push_nla(buf, attr_type, &v.to_be_bytes());
}

pub(crate) fn push_nla_i32_be(buf: &mut Vec<u8>, attr_type: u16, v: i32) {
    push_nla(buf, attr_type, &v.to_be_bytes());
}

pub(crate) fn push_nla_u64_be(buf: &mut Vec<u8>, attr_type: u16, v: u64) {
    push_nla(buf, attr_type, &v.to_be_bytes());
}

pub(crate) fn push_nla_nested(buf: &mut Vec<u8>, attr_type: u16, f: impl FnOnce(&mut Vec<u8>)) {
    let start = buf.len();
    buf.extend_from_slice(&0u16.to_ne_bytes());
    buf.extend_from_slice(&(attr_type | NLA_F_NESTED).to_ne_bytes());
    f(buf);
    let len = (buf.len() - start) as u16;
    buf[start..start + 2].copy_from_slice(&len.to_ne_bytes());
    let pad = nl_align(buf.len()) - buf.len();
    buf.resize(buf.len() + pad, 0);
}

/// Encode a fixed 16-byte NUL-padded `IFNAMSIZ` interface name (exact layout produced by kernel
/// `nft_meta_get_eval` for `NFT_META_IIFNAME` / `NFT_META_OIFNAME`).
pub(crate) fn encode_ifname_16(name: &str) -> [u8; 16] {
    let mut out = [0u8; 16];
    let bytes = name.as_bytes();
    let n = bytes.len().min(15);
    out[..n].copy_from_slice(&bytes[..n]);
    out
}

/// Encode a `libnftnl`-compatible rule comment inside `NFTA_RULE_USERDATA` so `nft list ruleset`
/// displays `comment "<tag>"` cleanly and `extract_nft_comment` can match it idempotently.
pub(crate) fn encode_nft_comment_userdata(comment: &str) -> Vec<u8> {
    let raw = comment.as_bytes();
    let n = raw.len().min(254);
    let mut out = Vec::with_capacity(2 + n + 1);
    out.push(0u8); // NFTNL_UDATA_RULE_COMMENT = 0
    out.push((n + 1) as u8);
    out.extend_from_slice(&raw[..n]);
    out.push(0u8);
    out
}

/// Decode `NFTNL_UDATA_RULE_COMMENT` from `NFTA_RULE_USERDATA` bytes.
pub(crate) fn extract_nft_comment(udata: &[u8]) -> Option<String> {
    let mut i = 0usize;
    while i + 2 <= udata.len() {
        let t = udata[i];
        let l = udata[i + 1] as usize;
        i += 2;
        if i + l > udata.len() {
            break;
        }
        if t == 0 {
            let slice = &udata[i..i + l];
            let trimmed = slice.split(|&b| b == 0).next().unwrap_or(slice);
            return std::str::from_utf8(trimmed).ok().map(String::from);
        }
        i += l;
    }
    None
}

fn push_nlmsg(
    buf: &mut Vec<u8>,
    nlmsg_type: u16,
    flags: u16,
    seq: u32,
    body: impl FnOnce(&mut Vec<u8>),
) {
    let start = buf.len();
    buf.extend_from_slice(&0u32.to_ne_bytes()); // nlmsg_len
    buf.extend_from_slice(&nlmsg_type.to_ne_bytes());
    buf.extend_from_slice(&flags.to_ne_bytes());
    buf.extend_from_slice(&seq.to_ne_bytes());
    buf.extend_from_slice(&0u32.to_ne_bytes()); // nlmsg_pid
    body(buf);
    let len = (buf.len() - start) as u32;
    buf[start..start + 4].copy_from_slice(&len.to_ne_bytes());
    let pad = nl_align(buf.len()) - buf.len();
    buf.resize(buf.len() + pad, 0);
}

fn push_nfgenmsg(buf: &mut Vec<u8>, family: u8, res_id: u16) {
    buf.push(family);
    buf.push(0u8); // NFNETLINK_V0
    buf.extend_from_slice(&res_id.to_be_bytes());
}

fn push_nft_expr(buf: &mut Vec<u8>, name: &str, data: impl FnOnce(&mut Vec<u8>)) {
    push_nla_nested(buf, NFTA_LIST_ELEM, |e| {
        push_nla_str(e, NFTA_EXPR_NAME, name);
        push_nla_nested(e, NFTA_EXPR_DATA, data);
    });
}

fn push_nft_meta_ifname_cmp(buf: &mut Vec<u8>, key: u32, op: u32, ifname: &str) {
    push_nft_expr(buf, "meta", |d| {
        push_nla_u32_be(d, NFTA_META_DREG, NFT_REG_1);
        push_nla_u32_be(d, NFTA_META_KEY, key);
    });
    let padded = encode_ifname_16(ifname);
    push_nft_expr(buf, "cmp", |d| {
        push_nla_u32_be(d, NFTA_CMP_SREG, NFT_REG_1);
        push_nla_u32_be(d, NFTA_CMP_OP, op);
        push_nla_nested(d, NFTA_CMP_DATA, |v| {
            push_nla(v, NFTA_DATA_VALUE, &padded);
        });
    });
}

fn push_nft_immediate_accept(buf: &mut Vec<u8>) {
    push_nft_expr(buf, "immediate", |d| {
        push_nla_u32_be(d, NFTA_IMMEDIATE_DREG, NFT_REG_VERDICT);
        push_nla_nested(d, NFTA_IMMEDIATE_DATA, |v| {
            push_nla_nested(v, NFTA_DATA_VERDICT, |vd| {
                push_nla_u32_be(vd, NFTA_VERDICT_CODE, NF_ACCEPT);
            });
        });
    });
}

/// Build the exact `NFT_MSG_NEWRULE` payload for allowing `ifname` (`iifname` or `oifname`) in
/// `table inet filter` (`input` or `forward`).
pub(crate) fn build_nft_filter_accept_rule(
    chain: &str,
    meta_key: u32,
    ifname: &str,
    tag: &str,
    seq: u32,
) -> Vec<u8> {
    let mut msg = Vec::with_capacity(256);
    push_nlmsg(
        &mut msg,
        (NFNL_SUBSYS_NFTABLES << 8) | NFT_MSG_NEWRULE,
        NLM_F_REQUEST | NLM_F_ACK | NLM_F_CREATE | NLM_F_APPEND,
        seq,
        |b| {
            push_nfgenmsg(b, NFPROTO_INET, 0);
            push_nla_str(b, NFTA_RULE_TABLE, "filter");
            push_nla_str(b, NFTA_RULE_CHAIN, chain);
            push_nla_nested(b, NFTA_RULE_EXPRESSIONS, |exprs| {
                push_nft_meta_ifname_cmp(exprs, meta_key, NFT_CMP_EQ, ifname);
                // Restrict return traffic (`oifname == baize-an0`) strictly to ESTABLISHED/RELATED
                // connections so unsolicited LAN/WAN hosts cannot initiate connections into the container.
                if meta_key == NFT_META_OIFNAME {
                    push_nft_expr(exprs, "ct", |d| {
                        push_nla_u32_be(d, NFTA_CT_DREG, NFT_REG_1);
                        push_nla_u32_be(d, NFTA_CT_KEY, NFT_CT_STATE);
                    });
                    push_nft_expr(exprs, "bitwise", |d| {
                        push_nla_u32_be(d, NFTA_BITWISE_SREG, NFT_REG_1);
                        push_nla_u32_be(d, NFTA_BITWISE_DREG, NFT_REG_1);
                        push_nla_u32_be(d, NFTA_BITWISE_LEN, 4);
                        push_nla_nested(d, NFTA_BITWISE_MASK, |v| {
                            push_nla(v, NFTA_DATA_VALUE, &NF_CT_STATE_ESTABLISHED_RELATED.to_ne_bytes());
                        });
                        push_nla_nested(d, NFTA_BITWISE_XOR, |v| {
                            push_nla(v, NFTA_DATA_VALUE, &0u32.to_ne_bytes());
                        });
                    });
                    push_nft_expr(exprs, "cmp", |d| {
                        push_nla_u32_be(d, NFTA_CMP_SREG, NFT_REG_1);
                        push_nla_u32_be(d, NFTA_CMP_OP, NFT_CMP_NEQ);
                        push_nla_nested(d, NFTA_CMP_DATA, |v| {
                            push_nla(v, NFTA_DATA_VALUE, &0u32.to_ne_bytes());
                        });
                    });
                }
                push_nft_immediate_accept(exprs);
            });
            let ud = encode_nft_comment_userdata(tag);
            push_nla(b, NFTA_RULE_USERDATA, &ud);
        },
    );
    msg
}

/// Build an atomic batch creating `table ip baize_nat` -> `chain postrouting` ->
/// `ip saddr <net>/<mask> oifname != "<veth>" masquerade`.
pub(crate) fn build_nft_nat_table_batch(
    host_veth: &str,
    subnet_net: [u8; 4],
    subnet_mask: [u8; 4],
) -> Vec<u8> {
    let mut batch = Vec::with_capacity(512);
    push_nlmsg(&mut batch, NFNL_MSG_BATCH_BEGIN, NLM_F_REQUEST, 1, |b| {
        push_nfgenmsg(b, 0, NFNL_SUBSYS_NFTABLES);
    });
    push_nlmsg(
        &mut batch,
        (NFNL_SUBSYS_NFTABLES << 8) | NFT_MSG_NEWTABLE,
        NLM_F_REQUEST | NLM_F_ACK | NLM_F_CREATE,
        2,
        |b| {
            push_nfgenmsg(b, NFPROTO_IPV4, 0);
            push_nla_str(b, NFTA_TABLE_NAME, NFT_NAT_TABLE);
        },
    );
    push_nlmsg(
        &mut batch,
        (NFNL_SUBSYS_NFTABLES << 8) | NFT_MSG_NEWCHAIN,
        NLM_F_REQUEST | NLM_F_ACK | NLM_F_CREATE,
        3,
        |b| {
            push_nfgenmsg(b, NFPROTO_IPV4, 0);
            push_nla_str(b, NFTA_CHAIN_TABLE, NFT_NAT_TABLE);
            push_nla_str(b, NFTA_CHAIN_NAME, "postrouting");
            push_nla_str(b, NFTA_CHAIN_TYPE, "nat");
            push_nla_nested(b, NFTA_CHAIN_HOOK, |h| {
                push_nla_u32_be(h, NFTA_HOOK_HOOKNUM, NF_INET_POST_ROUTING);
                push_nla_i32_be(h, NFTA_HOOK_PRIORITY, 100);
            });
            push_nla_u32_be(b, NFTA_CHAIN_POLICY, NF_ACCEPT);
        },
    );
    push_nlmsg(
        &mut batch,
        (NFNL_SUBSYS_NFTABLES << 8) | NFT_MSG_NEWRULE,
        NLM_F_REQUEST | NLM_F_ACK | NLM_F_CREATE | NLM_F_APPEND,
        4,
        |b| {
            push_nfgenmsg(b, NFPROTO_IPV4, 0);
            push_nla_str(b, NFTA_RULE_TABLE, NFT_NAT_TABLE);
            push_nla_str(b, NFTA_RULE_CHAIN, "postrouting");
            push_nla_nested(b, NFTA_RULE_EXPRESSIONS, |exprs| {
                // ip saddr & subnet_mask == subnet_net
                push_nft_expr(exprs, "payload", |d| {
                    push_nla_u32_be(d, NFTA_PAYLOAD_DREG, NFT_REG_1);
                    push_nla_u32_be(d, NFTA_PAYLOAD_BASE, NFT_PAYLOAD_NETWORK_HEADER);
                    push_nla_u32_be(d, NFTA_PAYLOAD_OFFSET, 12);
                    push_nla_u32_be(d, NFTA_PAYLOAD_LEN, 4);
                });
                push_nft_expr(exprs, "bitwise", |d| {
                    push_nla_u32_be(d, NFTA_BITWISE_SREG, NFT_REG_1);
                    push_nla_u32_be(d, NFTA_BITWISE_DREG, NFT_REG_1);
                    push_nla_u32_be(d, NFTA_BITWISE_LEN, 4);
                    push_nla_nested(d, NFTA_BITWISE_MASK, |v| {
                        push_nla(v, NFTA_DATA_VALUE, &subnet_mask);
                    });
                    push_nla_nested(d, NFTA_BITWISE_XOR, |v| {
                        push_nla(v, NFTA_DATA_VALUE, &[0u8; 4]);
                    });
                });
                push_nft_expr(exprs, "cmp", |d| {
                    push_nla_u32_be(d, NFTA_CMP_SREG, NFT_REG_1);
                    push_nla_u32_be(d, NFTA_CMP_OP, NFT_CMP_EQ);
                    push_nla_nested(d, NFTA_CMP_DATA, |v| {
                        push_nla(v, NFTA_DATA_VALUE, &subnet_net);
                    });
                });
                // oifname != host_veth
                push_nft_meta_ifname_cmp(exprs, NFT_META_OIFNAME, NFT_CMP_NEQ, host_veth);
                // masquerade
                push_nft_expr(exprs, "masq", |_| {});
            });
            let ud = encode_nft_comment_userdata("baize-android:masq");
            push_nla(b, NFTA_RULE_USERDATA, &ud);
        },
    );
    push_nlmsg(&mut batch, NFNL_MSG_BATCH_END, NLM_F_REQUEST, 5, |b| {
        push_nfgenmsg(b, 0, NFNL_SUBSYS_NFTABLES);
    });
    batch
}

#[cfg(target_os = "linux")]
mod linux_impl {
    use super::*;
    use anyhow::{anyhow, bail};
    use std::ffi::CString;
    use std::os::unix::io::{AsRawFd, FromRawFd, OwnedFd};

    const RTM_NEWLINK: u16 = 16;
    const RTM_DELLINK: u16 = 17;
    const RTM_SETLINK: u16 = 19;
    const RTM_NEWADDR: u16 = 20;
    const RTM_NEWROUTE: u16 = 24;

    const IFLA_IFNAME: u16 = 3;
    const IFLA_MTU: u16 = 4;
    const IFLA_LINKINFO: u16 = 18;
    const IFLA_NET_NS_PID: u16 = 19;
    const IFLA_INFO_KIND: u16 = 1;
    const IFLA_INFO_DATA: u16 = 2;
    const VETH_INFO_PEER: u16 = 1;

    const IFA_ADDRESS: u16 = 1;
    const IFA_LOCAL: u16 = 2;

    const RTA_GATEWAY: u16 = 5;
    const RT_TABLE_MAIN: u8 = 254;
    const RTPROT_BOOT: u8 = 3;
    const RT_SCOPE_UNIVERSE: u8 = 0;
    const RTN_UNICAST: u8 = 1;

    fn open_nl_socket(proto: libc::c_int) -> Result<OwnedFd> {
        let fd = unsafe { libc::socket(libc::AF_NETLINK, libc::SOCK_RAW | libc::SOCK_CLOEXEC, proto) };
        if fd < 0 {
            bail!("socket(AF_NETLINK, proto={proto}) failed: {}", std::io::Error::last_os_error());
        }
        let owned = unsafe { OwnedFd::from_raw_fd(fd) };
        let mut addr: libc::sockaddr_nl = unsafe { std::mem::zeroed() };
        addr.nl_family = libc::AF_NETLINK as libc::sa_family_t;
        let rc = unsafe {
            libc::bind(
                owned.as_raw_fd(),
                &addr as *const libc::sockaddr_nl as *const libc::sockaddr,
                std::mem::size_of::<libc::sockaddr_nl>() as libc::socklen_t,
            )
        };
        if rc != 0 {
            bail!("bind(AF_NETLINK) failed: {}", std::io::Error::last_os_error());
        }
        // Set a 2s receive timeout so kernel replies can never hang forever
        let tv = libc::timeval {
            tv_sec: 2,
            tv_usec: 0,
        };
        unsafe {
            libc::setsockopt(
                owned.as_raw_fd(),
                libc::SOL_SOCKET,
                libc::SO_RCVTIMEO,
                &tv as *const libc::timeval as *const libc::c_void,
                std::mem::size_of::<libc::timeval>() as libc::socklen_t,
            );
        }
        Ok(owned)
    }

    fn nl_send(fd: &OwnedFd, msg: &[u8]) -> Result<()> {
        let mut dst: libc::sockaddr_nl = unsafe { std::mem::zeroed() };
        dst.nl_family = libc::AF_NETLINK as libc::sa_family_t;
        let n = unsafe {
            libc::sendto(
                fd.as_raw_fd(),
                msg.as_ptr() as *const libc::c_void,
                msg.len(),
                0,
                &dst as *const libc::sockaddr_nl as *const libc::sockaddr,
                std::mem::size_of::<libc::sockaddr_nl>() as libc::socklen_t,
            )
        };
        if n < 0 {
            bail!("netlink sendto failed: {}", std::io::Error::last_os_error());
        }
        Ok(())
    }

    /// Receive netlink ACKs for `expected_acks` sequence numbers; returns first negative errno if any.
    fn nl_recv_acks(fd: &OwnedFd, expected_acks: usize) -> Result<i32> {
        let mut buf = vec![0u8; 65536];
        let mut seen = 0usize;
        let mut first_err = 0i32;
        while seen < expected_acks {
            let n = unsafe {
                libc::recv(
                    fd.as_raw_fd(),
                    buf.as_mut_ptr() as *mut libc::c_void,
                    buf.len(),
                    0,
                )
            };
            if n <= 0 {
                if first_err != 0 {
                    return Ok(first_err);
                }
                bail!("netlink recv failed: {}", std::io::Error::last_os_error());
            }
            let mut off = 0usize;
            let total = n as usize;
            while off + 16 <= total {
                let mlen = u32::from_ne_bytes(buf[off..off + 4].try_into().unwrap()) as usize;
                let mtype = u16::from_ne_bytes(buf[off + 4..off + 6].try_into().unwrap());
                if mlen < 16 || off + mlen > total {
                    break;
                }
                if mtype == NLMSG_ERROR && mlen >= 20 {
                    let err = i32::from_ne_bytes(buf[off + 16..off + 20].try_into().unwrap());
                    seen += 1;
                    if err != 0 && first_err == 0 {
                        first_err = err;
                        // Return immediately on first kernel error instead of blocking 2s for
                        // subsequent batch ACKs that the kernel will never emit.
                        return Ok(first_err);
                    }
                }
                off += nl_align(mlen);
            }
        }
        Ok(first_err)
    }

    fn rt_transact(msg: &[u8]) -> Result<()> {
        let fd = open_nl_socket(libc::NETLINK_ROUTE)?;
        nl_send(&fd, msg)?;
        let err = nl_recv_acks(&fd, 1)?;
        if err != 0 {
            bail!(
                "rtnetlink error {}: {}",
                -err,
                std::io::Error::from_raw_os_error(-err)
            );
        }
        Ok(())
    }

    fn if_index(name: &str) -> Result<i32> {
        let c = CString::new(name).map_err(|e| anyhow!("invalid iface {name:?}: {e}"))?;
        let idx = unsafe { libc::if_nametoindex(c.as_ptr()) };
        if idx == 0 {
            bail!("interface {name:?} not found");
        }
        Ok(idx as i32)
    }

    fn push_ifinfomsg(buf: &mut Vec<u8>, index: i32, flags: u32, change: u32) {
        buf.push(0u8); // ifi_family = AF_UNSPEC
        buf.push(0u8); // pad
        buf.extend_from_slice(&0u16.to_ne_bytes()); // ifi_type
        buf.extend_from_slice(&index.to_ne_bytes());
        buf.extend_from_slice(&flags.to_ne_bytes());
        buf.extend_from_slice(&change.to_ne_bytes());
    }

    pub fn create_veth_pair(host_if: &str, peer_if: &str) -> Result<()> {
        let mut msg = Vec::with_capacity(192);
        push_nlmsg(
            &mut msg,
            RTM_NEWLINK,
            NLM_F_REQUEST | NLM_F_ACK | NLM_F_CREATE | NLM_F_EXCL,
            1,
            |b| {
                push_ifinfomsg(b, 0, 0, 0);
                push_nla_str(b, IFLA_IFNAME, host_if);
                push_nla_nested(b, IFLA_LINKINFO, |li| {
                    push_nla_str(li, IFLA_INFO_KIND, "veth");
                    push_nla_nested(li, IFLA_INFO_DATA, |ld| {
                        push_nla_nested(ld, VETH_INFO_PEER, |peer| {
                            push_ifinfomsg(peer, 0, 0, 0);
                            push_nla_str(peer, IFLA_IFNAME, peer_if);
                        });
                    });
                });
            },
        );
        rt_transact(&msg)
    }

    pub fn delete_link(name: &str) -> Result<()> {
        let idx = if_index(name)?;
        let mut msg = Vec::with_capacity(64);
        push_nlmsg(&mut msg, RTM_DELLINK, NLM_F_REQUEST | NLM_F_ACK, 1, |b| {
            push_ifinfomsg(b, idx, 0, 0);
        });
        rt_transact(&msg)
    }

    /// Atomically move `name` into `pid`'s network namespace AND rename it to `new_name`
    /// so creating the veth pair in the host namespace never collides with a host `eth0`.
    pub fn move_link_to_netns_as(name: &str, pid: i32, new_name: &str) -> Result<()> {
        let idx = if_index(name)?;
        let mut msg = Vec::with_capacity(96);
        push_nlmsg(&mut msg, RTM_SETLINK, NLM_F_REQUEST | NLM_F_ACK, 1, |b| {
            push_ifinfomsg(b, idx, 0, 0);
            push_nla_u32_ne(b, IFLA_NET_NS_PID, pid as u32);
            push_nla_str(b, IFLA_IFNAME, new_name);
        });
        rt_transact(&msg)
    }

    pub fn set_link_up_and_mtu(name: &str, mtu: Option<u32>) -> Result<()> {
        let idx = if_index(name)?;
        let mut msg = Vec::with_capacity(64);
        push_nlmsg(&mut msg, RTM_SETLINK, NLM_F_REQUEST | NLM_F_ACK, 1, |b| {
            push_ifinfomsg(b, idx, libc::IFF_UP as u32, libc::IFF_UP as u32);
            if let Some(m) = mtu {
                push_nla_u32_ne(b, IFLA_MTU, m);
            }
        });
        rt_transact(&msg)
    }

    pub fn replace_ipv4_addr(name: &str, ip: [u8; 4], prefix_len: u8) -> Result<()> {
        let idx = if_index(name)?;
        let mut msg = Vec::with_capacity(80);
        push_nlmsg(
            &mut msg,
            RTM_NEWADDR,
            NLM_F_REQUEST | NLM_F_ACK | NLM_F_CREATE | NLM_F_REPLACE,
            1,
            |b| {
                // struct ifaddrmsg (8 bytes)
                b.push(libc::AF_INET as u8);
                b.push(prefix_len);
                b.push(0u8); // ifa_flags
                b.push(0u8); // ifa_scope = RT_SCOPE_UNIVERSE
                b.extend_from_slice(&(idx as u32).to_ne_bytes());
                push_nla(b, IFA_LOCAL, &ip);
                push_nla(b, IFA_ADDRESS, &ip);
            },
        );
        rt_transact(&msg)
    }

    pub fn add_default_ipv4_route(gw: [u8; 4]) -> Result<()> {
        let mut msg = Vec::with_capacity(80);
        push_nlmsg(
            &mut msg,
            RTM_NEWROUTE,
            NLM_F_REQUEST | NLM_F_ACK | NLM_F_CREATE | NLM_F_REPLACE,
            1,
            |b| {
                // struct rtmsg (12 bytes)
                b.push(libc::AF_INET as u8);
                b.push(0u8); // dst_len = 0 (default)
                b.push(0u8); // src_len
                b.push(0u8); // tos
                b.push(RT_TABLE_MAIN);
                b.push(RTPROT_BOOT);
                b.push(RT_SCOPE_UNIVERSE);
                b.push(RTN_UNICAST);
                b.extend_from_slice(&0u32.to_ne_bytes()); // rtm_flags
                push_nla(b, RTA_GATEWAY, &gw);
            },
        );
        rt_transact(&msg)
    }

    /// Check if `table <family> <name>` exists in kernel `nf_tables`.
    fn nft_table_exists(fd: &OwnedFd, family: u8, table: &str) -> bool {
        let mut msg = Vec::with_capacity(64);
        push_nlmsg(
            &mut msg,
            (NFNL_SUBSYS_NFTABLES << 8) | NFT_MSG_GETTABLE,
            NLM_F_REQUEST,
            1,
            |b| {
                push_nfgenmsg(b, family, 0);
                push_nla_str(b, NFTA_TABLE_NAME, table);
            },
        );
        if nl_send(fd, &msg).is_err() {
            return false;
        }
        let mut buf = vec![0u8; 4096];
        let n = unsafe {
            libc::recv(
                fd.as_raw_fd(),
                buf.as_mut_ptr() as *mut libc::c_void,
                buf.len(),
                0,
            )
        };
        if n < 16 {
            return false;
        }
        let mtype = u16::from_ne_bytes(buf[4..6].try_into().unwrap());
        mtype == ((NFNL_SUBSYS_NFTABLES << 8) | NFT_MSG_NEWTABLE)
    }

    /// Dump rules in `(family, table, chain)` and return `(handle, comment)` pairs for rules whose
    /// `NFTA_RULE_USERDATA` comment starts with `NFT_TAG_PREFIX`.
    fn nft_find_tagged_rules(
        fd: &OwnedFd,
        family: u8,
        table: &str,
        chain: &str,
    ) -> Vec<(u64, String)> {
        let mut msg = Vec::with_capacity(96);
        push_nlmsg(
            &mut msg,
            (NFNL_SUBSYS_NFTABLES << 8) | NFT_MSG_GETRULE,
            NLM_F_REQUEST | NLM_F_DUMP,
            1,
            |b| {
                push_nfgenmsg(b, family, 0);
                push_nla_str(b, NFTA_RULE_TABLE, table);
                push_nla_str(b, NFTA_RULE_CHAIN, chain);
            },
        );
        if nl_send(fd, &msg).is_err() {
            return Vec::new();
        }
        let mut out = Vec::new();
        let mut buf = vec![0u8; 65536];
        loop {
            let n = unsafe {
                libc::recv(
                    fd.as_raw_fd(),
                    buf.as_mut_ptr() as *mut libc::c_void,
                    buf.len(),
                    0,
                )
            };
            if n <= 0 {
                break;
            }
            let total = n as usize;
            let mut off = 0usize;
            let mut done = false;
            while off + 16 <= total {
                let mlen = u32::from_ne_bytes(buf[off..off + 4].try_into().unwrap()) as usize;
                let mtype = u16::from_ne_bytes(buf[off + 4..off + 6].try_into().unwrap());
                if mlen < 16 || off + mlen > total {
                    done = true;
                    break;
                }
                if mtype == NLMSG_DONE || mtype == NLMSG_ERROR {
                    done = true;
                    break;
                }
                if mtype == ((NFNL_SUBSYS_NFTABLES << 8) | NFT_MSG_NEWRULE) && mlen >= 20 {
                    let mut handle: Option<u64> = None;
                    let mut comment: Option<String> = None;
                    let mut a = off + 20; // 16B nlmsghdr + 4B nfgenmsg
                    let end = off + mlen;
                    while a + 4 <= end {
                        let alen = u16::from_ne_bytes(buf[a..a + 2].try_into().unwrap()) as usize;
                        let atype = u16::from_ne_bytes(buf[a + 2..a + 4].try_into().unwrap()) & 0x3FFF;
                        if alen < 4 || a + alen > end {
                            break;
                        }
                        let payload = &buf[a + 4..a + alen];
                        if atype == NFTA_RULE_HANDLE && payload.len() == 8 {
                            handle = Some(u64::from_be_bytes(payload.try_into().unwrap()));
                        } else if atype == NFTA_RULE_USERDATA {
                            comment = extract_nft_comment(payload);
                        }
                        a += nl_align(alen);
                    }
                    if let (Some(h), Some(c)) = (handle, comment) {
                        if c.starts_with(NFT_TAG_PREFIX) {
                            out.push((h, c));
                        }
                    }
                }
                off += nl_align(mlen);
            }
            if done {
                break;
            }
        }
        out
    }

    fn nft_send_batch(fd: &OwnedFd, batch: &[u8], expected_acks: usize) -> Result<i32> {
        nl_send(fd, batch)?;
        nl_recv_acks(fd, expected_acks)
    }

    fn nft_delete_table(fd: &OwnedFd, family: u8, table: &str) {
        let mut batch = Vec::with_capacity(128);
        push_nlmsg(&mut batch, NFNL_MSG_BATCH_BEGIN, NLM_F_REQUEST, 1, |b| {
            push_nfgenmsg(b, 0, NFNL_SUBSYS_NFTABLES);
        });
        push_nlmsg(
            &mut batch,
            (NFNL_SUBSYS_NFTABLES << 8) | NFT_MSG_DELTABLE,
            NLM_F_REQUEST | NLM_F_ACK,
            2,
            |b| {
                push_nfgenmsg(b, family, 0);
                push_nla_str(b, NFTA_TABLE_NAME, table);
            },
        );
        push_nlmsg(&mut batch, NFNL_MSG_BATCH_END, NLM_F_REQUEST, 3, |b| {
            push_nfgenmsg(b, 0, NFNL_SUBSYS_NFTABLES);
        });
        let _ = nft_send_batch(fd, &batch, 1);
    }

    /// Idempotently configure `nf_tables` rules for container networking:
    /// 1. If host runs `table inet filter` (e.g. postmarketOS/Nura `policy drop`), insert
    ///    comment-tagged allow rules for `host_veth` in `input` and `forward`.
    /// 2. Atomically create/refresh `table ip baize_nat` with `postrouting` `masquerade`.
    pub fn setup_nftables_nat(
        host_veth: &str,
        subnet_net: [u8; 4],
        subnet_mask: [u8; 4],
    ) -> Result<()> {
        let fd = open_nl_socket(libc::NETLINK_NETFILTER)?;

        // 1. Allow baize-an0 in existing `table inet filter` (if present on host)
        if nft_table_exists(&fd, NFPROTO_INET, "filter") {
            let in_rules = nft_find_tagged_rules(&fd, NFPROTO_INET, "filter", "input");
            let fwd_rules = nft_find_tagged_rules(&fd, NFPROTO_INET, "filter", "forward");
            let mut to_add: Vec<(&str, u32, &str)> = Vec::new();
            if !in_rules.iter().any(|(_, c)| c == NFT_TAG_INPUT) {
                to_add.push(("input", NFT_META_IIFNAME, NFT_TAG_INPUT));
            }
            if !fwd_rules.iter().any(|(_, c)| c == NFT_TAG_FWD_IN) {
                to_add.push(("forward", NFT_META_IIFNAME, NFT_TAG_FWD_IN));
            }
            if !fwd_rules.iter().any(|(_, c)| c == NFT_TAG_FWD_OUT) {
                to_add.push(("forward", NFT_META_OIFNAME, NFT_TAG_FWD_OUT));
            }
            if !to_add.is_empty() {
                let mut batch = Vec::with_capacity(512);
                let mut seq = 1u32;
                push_nlmsg(&mut batch, NFNL_MSG_BATCH_BEGIN, NLM_F_REQUEST, seq, |b| {
                    push_nfgenmsg(b, 0, NFNL_SUBSYS_NFTABLES);
                });
                seq += 1;
                for (chain, key, tag) in &to_add {
                    batch.extend_from_slice(&build_nft_filter_accept_rule(
                        chain, *key, host_veth, tag, seq,
                    ));
                    seq += 1;
                }
                push_nlmsg(&mut batch, NFNL_MSG_BATCH_END, NLM_F_REQUEST, seq, |b| {
                    push_nfgenmsg(b, 0, NFNL_SUBSYS_NFTABLES);
                });
                let err = nft_send_batch(&fd, &batch, to_add.len())?;
                if err != 0 {
                    bail!(
                        "nftables inet filter rules failed ({}): {}",
                        -err,
                        std::io::Error::from_raw_os_error(-err)
                    );
                }
            }
        }

        // 2. Refresh dedicated `table ip baize_nat` (`postrouting` `masquerade`)
        nft_delete_table(&fd, NFPROTO_IPV4, NFT_NAT_TABLE);
        let nat_batch = build_nft_nat_table_batch(host_veth, subnet_net, subnet_mask);
        let err = nft_send_batch(&fd, &nat_batch, 3)?;
        if err != 0 {
            bail!(
                "nftables ip baize_nat failed ({}): {}",
                -err,
                std::io::Error::from_raw_os_error(-err)
            );
        }
        Ok(())
    }

    /// Cleanly tear down `table ip baize_nat` and any `baize-android:*` rules in `table inet filter`.
    pub fn teardown_nftables_nat() {
        let Ok(fd) = open_nl_socket(libc::NETLINK_NETFILTER) else {
            return;
        };
        nft_delete_table(&fd, NFPROTO_IPV4, NFT_NAT_TABLE);
        if nft_table_exists(&fd, NFPROTO_INET, "filter") {
            let mut dels: Vec<(&str, u64)> = Vec::new();
            for chain in ["input", "forward"] {
                for (h, _) in nft_find_tagged_rules(&fd, NFPROTO_INET, "filter", chain) {
                    dels.push((chain, h));
                }
            }
            if !dels.is_empty() {
                let mut batch = Vec::with_capacity(256);
                let mut seq = 1u32;
                push_nlmsg(&mut batch, NFNL_MSG_BATCH_BEGIN, NLM_F_REQUEST, seq, |b| {
                    push_nfgenmsg(b, 0, NFNL_SUBSYS_NFTABLES);
                });
                seq += 1;
                for (chain, handle) in &dels {
                    push_nlmsg(
                        &mut batch,
                        (NFNL_SUBSYS_NFTABLES << 8) | NFT_MSG_DELRULE,
                        NLM_F_REQUEST | NLM_F_ACK,
                        seq,
                        |b| {
                            push_nfgenmsg(b, NFPROTO_INET, 0);
                            push_nla_str(b, NFTA_RULE_TABLE, "filter");
                            push_nla_str(b, NFTA_RULE_CHAIN, chain);
                            push_nla_u64_be(b, NFTA_RULE_HANDLE, *handle);
                        },
                    );
                    seq += 1;
                }
                push_nlmsg(&mut batch, NFNL_MSG_BATCH_END, NLM_F_REQUEST, seq, |b| {
                    push_nfgenmsg(b, 0, NFNL_SUBSYS_NFTABLES);
                });
                let _ = nft_send_batch(&fd, &batch, dels.len());
            }
        }
    }
}

#[cfg(target_os = "linux")]
pub use linux_impl::{
    add_default_ipv4_route, create_veth_pair, delete_link, move_link_to_netns_as,
    replace_ipv4_addr, set_link_up_and_mtu, setup_nftables_nat, teardown_nftables_nat,
};

#[cfg(not(target_os = "linux"))]
pub fn teardown_nftables_nat() {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ifname_and_nft_comment_userdata_roundtrip_positive_and_negative() {
        let enc = encode_ifname_16("baize-an0");
        assert_eq!(&enc[..10], b"baize-an0\0");
        assert!(enc[10..].iter().all(|&b| b == 0));

        // Truncates safely to 15 chars + NUL
        let long = encode_ifname_16("very-long-interface-name-exceeding-16");
        assert_eq!(long[15], 0);

        // Positive comment roundtrip
        let ud = encode_nft_comment_userdata(NFT_TAG_INPUT);
        assert_eq!(extract_nft_comment(&ud).as_deref(), Some(NFT_TAG_INPUT));

        // Negative: truncated / non-comment userdata returns None
        assert_eq!(extract_nft_comment(&[0, 20, b'a']), None);
        assert_eq!(extract_nft_comment(&[1, 3, b'x', b'y', 0]), None);
    }

    #[test]
    fn nft_batch_and_filter_rule_framing_are_4byte_aligned_and_well_formed() {
        let rule = build_nft_filter_accept_rule("input", NFT_META_IIFNAME, "baize-an0", NFT_TAG_INPUT, 2);
        assert_eq!(rule.len() % 4, 0);
        let rlen = u32::from_ne_bytes(rule[0..4].try_into().unwrap()) as usize;
        assert_eq!(rlen, rule.len());
        let rtype = u16::from_ne_bytes(rule[4..6].try_into().unwrap());
        assert_eq!(rtype, (NFNL_SUBSYS_NFTABLES << 8) | NFT_MSG_NEWRULE);

        let batch = build_nft_nat_table_batch("baize-an0", [192, 168, 240, 0], [255, 255, 255, 0]);
        assert_eq!(batch.len() % 4, 0);
        // Walk all 5 netlink messages inside batch (BEGIN, NEWTABLE, NEWCHAIN, NEWRULE, END)
        let mut off = 0usize;
        let mut types = Vec::new();
        while off < batch.len() {
            let mlen = u32::from_ne_bytes(batch[off..off + 4].try_into().unwrap()) as usize;
            let mtype = u16::from_ne_bytes(batch[off + 4..off + 6].try_into().unwrap());
            assert!(mlen >= 16 && off + mlen <= batch.len());
            types.push(mtype);
            off += nl_align(mlen);
        }
        assert_eq!(
            types,
            vec![
                NFNL_MSG_BATCH_BEGIN,
                (NFNL_SUBSYS_NFTABLES << 8) | NFT_MSG_NEWTABLE,
                (NFNL_SUBSYS_NFTABLES << 8) | NFT_MSG_NEWCHAIN,
                (NFNL_SUBSYS_NFTABLES << 8) | NFT_MSG_NEWRULE,
                NFNL_MSG_BATCH_END,
            ]
        );
    }
}
