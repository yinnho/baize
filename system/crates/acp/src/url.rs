//! Unified `agent://` URL parser (ACP v1.1 · mandatory TLS/SSL).
//!
//! Canonical scheme is ALWAYS `agent://` (never `agents://`), and TLS is mandatory by default:
//! - `agent://<id>.relay.<domain>[:8443][/<agent>][?query]` → Relay TLS (default port 8443)
//! - `agent://<host>[:8443][/<agent>][?query]`              → Direct TLS (default port 8443)
//!
//! Plaintext TCP is NEVER enabled automatically; only explicit loopback-only debug helpers
//! (`allow_insecure_loopback()`) may disable TLS when targeting `127.0.0.1` / `::1` / `localhost`.

use std::collections::BTreeMap;
use std::fmt;
use std::net::IpAddr;

/// Default TCP port for `agent://` (both Direct TLS and Relay TLS).
pub const DEFAULT_AGENT_PORT: u16 = 8443;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentUrl {
    /// Canonical URL scheme (always `"agent"`).
    pub scheme: String,
    /// Relay gateway target ID (e.g. `"qi7o6bj5"`), if routing through a relay.
    pub relay_target: Option<String>,
    /// Host to dial (or logical relay host; for relay TLS, dial `tls_domain:port`).
    pub relay_host: String,
    /// TCP port (default: 8443).
    pub port: u16,
    /// TLS SNI / server name (for relay: `relay.<domain>`; for direct: `<host>`).
    pub tls_domain: String,
    /// Whether TLS is required on the TCP connection (always `true` from `parse()`).
    pub use_tls: bool,
    /// Target agent path segment (e.g. `"shop"`, `"guest"`, `"system"`).
    pub agent: Option<String>,
    /// Optional relay auth token (`AGC_RELAY_SECRET`, `--relay-secret`, or config).
    pub relay_token: Option<String>,
    /// Optional trusted CA PEM path for private/dev TLS verification (never skips verification).
    pub ca_cert: Option<std::path::PathBuf>,
    /// Decoded query parameters (e.g. `kind=merchant`, `name=...`).
    pub query: BTreeMap<String, String>,
}

/// Returns true iff `host` is strictly local loopback (`127.0.0.1`, `::1`, `localhost`).
pub fn is_loopback_host(host: &str) -> bool {
    let h = host.trim().trim_start_matches('[').trim_end_matches(']');
    if h.eq_ignore_ascii_case("localhost") {
        return true;
    }
    h.parse::<IpAddr>().map(|ip| ip.is_loopback()).unwrap_or(false)
}

impl AgentUrl {
    pub fn parse(raw: &str) -> anyhow::Result<Self> {
        let trimmed = raw.trim();
        if trimmed.starts_with("agents://") {
            anyhow::bail!(
                "仅使用 agent:// 协议（默认强制 SSL/TLS），不使用 agents://"
            );
        }
        let rest_with_q = trimmed
            .strip_prefix("agent://")
            .ok_or_else(|| anyhow::anyhow!("URL 必须以 agent:// 开头"))?;

        let (rest, query_str) = match rest_with_q.split_once('?') {
            Some((a, q)) => (a, Some(q)),
            None => (rest_with_q, None),
        };

        let mut query = BTreeMap::new();
        if let Some(q) = query_str {
            for pair in q.split('&') {
                if let Some((k, v)) = pair.split_once('=') {
                    let dk = percent_decode(k).trim().to_string();
                    let dv = percent_decode(v).trim().to_string();
                    if !dk.is_empty() {
                        query.insert(dk, dv);
                    }
                }
            }
        }

        let (host_port, path) = match rest.find('/') {
            Some(i) => (&rest[..i], Some(&rest[i + 1..])),
            None => (rest, None),
        };

        if host_port.is_empty() {
            anyhow::bail!("Missing host in URL");
        }

        let agent = path.and_then(|p| {
            let p = p.trim_end_matches('/');
            if p.is_empty() {
                None
            } else {
                Some(p.to_string())
            }
        });

        let (host, explicit_port) = if host_port.starts_with('[') {
            let close = host_port
                .find(']')
                .ok_or_else(|| anyhow::anyhow!("Invalid IPv6 address in URL"))?;
            let h = host_port[1..close].to_string();
            let tail = &host_port[close + 1..];
            let port = if let Some(p) = tail.strip_prefix(':') {
                Some(
                    p.parse::<u16>()
                        .map_err(|_| anyhow::anyhow!("Invalid port in URL"))?,
                )
            } else if tail.is_empty() {
                None
            } else {
                anyhow::bail!("Invalid URL after IPv6 address");
            };
            (h, port)
        } else if let Some(colon) = host_port.rfind(':') {
            let h = &host_port[..colon];
            let p: u16 = host_port[colon + 1..]
                .parse()
                .map_err(|_| anyhow::anyhow!("Invalid port in URL"))?;
            (h.to_string(), Some(p))
        } else {
            (host_port.to_string(), None)
        };

        if host.is_empty() {
            anyhow::bail!("Missing host in URL");
        }

        let is_relay = host.contains(".relay.");
        let (relay_target, relay_host, tls_domain) = if is_relay {
            let parts: Vec<&str> = host.split(".relay.").collect();
            let target = parts[0].to_string();
            let tls_domain = format!("relay.{}", parts[1..].join("."));
            (Some(target), host.clone(), tls_domain)
        } else {
            (None, host.clone(), host.clone())
        };

        let port = explicit_port.unwrap_or(DEFAULT_AGENT_PORT);

        Ok(Self {
            scheme: "agent".to_string(),
            relay_target,
            relay_host,
            port,
            tls_domain,
            use_tls: true,
            agent,
            relay_token: None,
            ca_cert: None,
            query,
        })
    }

    /// True iff this URL targets local loopback directly (not via relay).
    pub fn is_loopback(&self) -> bool {
        self.relay_target.is_none() && is_loopback_host(&self.relay_host)
    }

    /// Explicitly opt into plaintext TCP ONLY for local same-machine loopback debugging
    /// (`127.0.0.1` / `::1` / `localhost`). Any non-loopback host is hard-rejected.
    pub fn allow_insecure_loopback(&mut self) -> anyhow::Result<()> {
        if !self.is_loopback() {
            anyhow::bail!(
                "安全拦截：{} 非本机回环地址，agent:// 强制要求 SSL/TLS，禁止明文连接",
                self.relay_host
            );
        }
        self.use_tls = false;
        Ok(())
    }

    /// TCP connect target `host:port` (for relay URLs, always dials bare `tls_domain:port`,
    /// never the logical `<id>.relay.<domain>` address).
    pub fn dial_addr(&self) -> String {
        let host = if self.relay_target.is_some() {
            &self.tls_domain
        } else {
            &self.relay_host
        };
        if host.contains(':') && !host.starts_with('[') {
            format!("[{host}]:{}", self.port)
        } else {
            format!("{host}:{}", self.port)
        }
    }

    /// Canonical base URI without query parameters.
    pub fn canonical_base(&self) -> String {
        let host_part = if self.relay_host.contains(':') && !self.relay_host.starts_with('[') {
            format!("[{}]", self.relay_host)
        } else {
            self.relay_host.clone()
        };
        let port_part = if self.port != DEFAULT_AGENT_PORT {
            format!(":{}", self.port)
        } else {
            String::new()
        };
        let agent_part = self
            .agent
            .as_deref()
            .map(|a| format!("/{a}"))
            .unwrap_or_default();
        format!("agent://{host_part}{port_part}{agent_part}")
    }

    /// Stable gateway identity key for client token storage.
    pub fn gateway_key(&self) -> String {
        if let Some(ref target) = self.relay_target {
            target.clone()
        } else {
            format!("{}:{}", self.relay_host, self.port)
        }
    }

    /// True if `?kind=merchant` was embedded in the QR / URL.
    pub fn is_merchant_hint(&self) -> bool {
        self.query
            .get("kind")
            .map(|k| k.eq_ignore_ascii_case("merchant"))
            .unwrap_or(false)
    }

    /// True if `?kind=directory` was embedded in the QR / URL (public curated Alexa directory).
    pub fn is_directory_hint(&self) -> bool {
        self.query
            .get("kind")
            .map(|k| k.eq_ignore_ascii_case("directory"))
            .unwrap_or(false)
    }

    /// Optional display name hint from `?name=` / `?title=` / `?nick=`.
    pub fn name_hint(&self) -> Option<&str> {
        self.query
            .get("name")
            .or_else(|| self.query.get("title"))
            .or_else(|| self.query.get("nick"))
            .map(String::as_str)
            .filter(|s| !s.is_empty())
    }
}

impl fmt::Display for AgentUrl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "agent://{}:{}", self.relay_host, self.port)?;
        if let Some(ref agent) = self.agent {
            write!(f, "/{agent}")?;
        }
        if self.use_tls {
            write!(f, " [TLS")?;
            if let Some(ref target) = self.relay_target {
                write!(f, ", relay={target}")?;
            }
            write!(f, "]")?;
        } else {
            write!(f, " [loopback-plain]")?;
        }
        Ok(())
    }
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3])
                && let Ok(v) = u8::from_str_radix(hex, 16)
            {
                out.push(v);
                i += 3;
                continue;
            }
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Returns true iff `addr` is a globally routable IPv6 unicast address (`2000::/3`,
/// excluding loopback `::1`, link-local `fe80::/10`, and ULA `fc00::/7`).
pub fn is_global_unicast_ipv6(ip: std::net::Ipv6Addr) -> bool {
    (ip.segments()[0] & 0xe000) == 0x2000
}

/// Detect local globally routable IPv6 addresses (zero external C deps, Linux `/proc/net/if_inet6`
/// + cross-platform UDP route probe fallback) so 4G/5G phones and home broadband Baize boxes
/// can advertise 0-hop direct IPv6 P2P endpoints ahead of crowdsourced relays!
pub fn detect_local_global_ipv6_addrs() -> Vec<String> {
    let mut out = Vec::new();
    // 1. Linux `/proc/net/if_inet6` (instant, no network packets, ideal on Pixel 5 / ARM boxes)
    if let Ok(raw) = std::fs::read_to_string("/proc/net/if_inet6") {
        for line in raw.lines() {
            let Some(hex_ip) = line.split_whitespace().next() else {
                continue;
            };
            if hex_ip.len() != 32 {
                continue;
            }
            let mut segs = [0u16; 8];
            let mut ok = true;
            for i in 0..8 {
                if let Ok(v) = u16::from_str_radix(&hex_ip[i * 4..(i + 1) * 4], 16) {
                    segs[i] = v;
                } else {
                    ok = false;
                    break;
                }
            }
            if ok {
                let ip = std::net::Ipv6Addr::from(segs);
                if is_global_unicast_ipv6(ip) {
                    let s = ip.to_string();
                    if !out.contains(&s) {
                        out.push(s);
                    }
                }
            }
        }
    }
    // 2. Cross-platform UDP route table lookup fallback (no packet leaves the host)
    if out.is_empty()
        && let Ok(sock) = std::net::UdpSocket::bind("[::]:0")
        && sock.connect("[2001:4860:4860::8888]:80").is_ok()
        && let Ok(std::net::SocketAddr::V6(v6)) = sock.local_addr()
        && is_global_unicast_ipv6(*v6.ip())
    {
        out.push(v6.ip().to_string());
    }
    out
}

/// Order candidate `agent://` endpoints P2P-first:
/// 0 = 0-hop direct global IPv6 P2P > 1 = direct domain/IPv4 TLS > 2 = crowdsourced relay fallback.
pub fn order_endpoints_p2p_first(raw_endpoints: &[String]) -> Vec<AgentUrl> {
    let mut parsed: Vec<AgentUrl> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for raw in raw_endpoints {
        if let Ok(u) = AgentUrl::parse(raw) {
            let key = u.canonical_base();
            if seen.insert(key) {
                parsed.push(u);
            }
        }
    }
    parsed.sort_by_key(|u| u.endpoint_priority());
    parsed
}

impl AgentUrl {
    /// True iff this endpoint is a 0-hop direct globally routable IPv6 P2P target.
    pub fn is_direct_global_ipv6(&self) -> bool {
        if self.relay_target.is_some() {
            return false;
        }
        let h = self.tls_domain.trim().trim_start_matches('[').trim_end_matches(']');
        h.parse::<std::net::Ipv6Addr>()
            .map(is_global_unicast_ipv6)
            .unwrap_or(false)
    }

    /// Lower number = preferred P2P transport (0: direct global IPv6, 1: direct domain/IPv4, 2: relay).
    pub fn endpoint_priority(&self) -> u8 {
        if self.is_direct_global_ipv6() {
            0
        } else if self.relay_target.is_none() {
            1
        } else {
            2
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_relay_and_direct_tls_under_single_agent_scheme() {
        let r = AgentUrl::parse("agent://qi7o6bj5.relay.aginx.net/shop").unwrap();
        assert_eq!(r.scheme, "agent");
        assert_eq!(r.relay_target.as_deref(), Some("qi7o6bj5"));
        assert_eq!(r.tls_domain, "relay.aginx.net");
        assert_eq!(r.port, 8443);
        assert!(r.use_tls);
        assert!(!r.is_loopback());
        assert_eq!(r.dial_addr(), "relay.aginx.net:8443");
        assert_eq!(r.agent.as_deref(), Some("shop"));

        // Direct merchant `agent://` ALWAYS enables TLS and defaults to port 8443
        let direct = AgentUrl::parse(
            "agent://sam.example.com/shop?kind=merchant&name=%E5%B1%B1%E5%A7%86",
        )
        .unwrap();
        assert_eq!(direct.scheme, "agent");
        assert!(direct.relay_target.is_none());
        assert!(direct.use_tls);
        assert_eq!(direct.port, 8443);
        assert_eq!(direct.tls_domain, "sam.example.com");
        assert_eq!(direct.dial_addr(), "sam.example.com:8443");
        assert_eq!(direct.agent.as_deref(), Some("shop"));
        assert!(direct.is_merchant_hint());
        assert_eq!(direct.name_hint(), Some("山姆"));
        assert_eq!(direct.canonical_base(), "agent://sam.example.com/shop");

        // Even LAN IP defaults to mandatory TLS!
        let mut lan = AgentUrl::parse("agent://192.168.1.100:8443/guest").unwrap();
        assert!(lan.use_tls);
        assert!(!lan.is_loopback());
        assert!(
            lan.allow_insecure_loopback().is_err(),
            "non-loopback host must NEVER allow plaintext"
        );

        // Loopback still defaults to TLS, only opting out explicitly
        let mut lo = AgentUrl::parse("agent://127.0.0.1:8686/guest").unwrap();
        assert!(lo.use_tls);
        assert!(lo.is_loopback());
        lo.allow_insecure_loopback().unwrap();
        assert!(!lo.use_tls);

        // Negative: deprecated `agents://` and non-agent schemes MUST be rejected
        assert!(AgentUrl::parse("agents://sam.example.com/shop").is_err());
        assert!(AgentUrl::parse("https://example.com/shop").is_err());

        // P2P endpoint priority: 0-hop global IPv6 > direct domain > crowdsourced relay
        let ordered = order_endpoints_p2p_first(&[
            "agent://m1.relay.community.net/merchant_clerk".into(),
            "agent://shop.example.com:8443/merchant_clerk".into(),
            "agent://[240e:390:1234::88]:8443/merchant_clerk".into(),
        ]);
        assert_eq!(ordered.len(), 3);
        assert!(ordered[0].is_direct_global_ipv6());
        assert_eq!(ordered[0].endpoint_priority(), 0);
        assert_eq!(ordered[1].endpoint_priority(), 1);
        assert_eq!(ordered[2].endpoint_priority(), 2);
        // Link-local fe80:: and ULA fd00:: are NOT global unicast
        assert!(!is_global_unicast_ipv6("fe80::1".parse().unwrap()));
        assert!(!is_global_unicast_ipv6("fd00::1".parse().unwrap()));
        assert!(is_global_unicast_ipv6("2409:8a55::1".parse().unwrap()));
    }
}
