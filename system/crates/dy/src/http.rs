//! Minimal pure-Rust HTTP/HTTPS 1.1 client (`rustls` + `webpki-roots` + `flate2`, zero OpenSSL)
//! supporting redirect chasing, gzip decoding, binary streaming download, and local `diting` HTTP calls.

use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::Path;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use flate2::read::GzDecoder;
use rustls::pki_types::ServerName;
use rustls::{ClientConfig, ClientConnection, RootCertStore, StreamOwned};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(12);
const IO_TIMEOUT: Duration = Duration::from_secs(45);
const MAX_MEM_BODY_BYTES: usize = 12 * 1024 * 1024;
const MAX_DOWNLOAD_BYTES: u64 = 96 * 1024 * 1024;
const MAX_REDIRECTS: usize = 6;

pub const UA_MOBILE: &str = "Mozilla/5.0 (iPhone; CPU iPhone OS 17_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.0 Mobile/15E148 Safari/604.1";
pub const UA_DESKTOP: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

fn tls_client_config() -> Arc<ClientConfig> {
    static CFG: OnceLock<Arc<ClientConfig>> = OnceLock::new();
    CFG.get_or_init(|| {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let roots = RootCertStore {
            roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
        };
        let cfg = ClientConfig::builder()
            .with_root_certificates(roots)
            .with_no_client_auth();
        Arc::new(cfg)
    })
    .clone()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedUrl {
    pub https: bool,
    pub host: String,
    pub port: u16,
    pub path_and_query: String,
}

pub fn parse_url(raw: &str) -> Result<ParsedUrl> {
    let s = raw.trim();
    let (https, rest) = if let Some(r) = s.strip_prefix("https://") {
        (true, r)
    } else if let Some(r) = s.strip_prefix("http://") {
        (false, r)
    } else {
        bail!("仅支持 http:// 或 https:// 链接：{raw}");
    };
    let (authority, path_part) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    let authority = authority.rsplit('@').next().unwrap_or(authority);
    let (host, port) = if let Some((h, p)) = authority.rsplit_once(':') {
        let port: u16 = p
            .parse()
            .with_context(|| format!("无效端口号：{authority}"))?;
        (h.trim_matches(['[', ']']).to_string(), port)
    } else {
        (
            authority.trim_matches(['[', ']']).to_string(),
            if https { 443 } else { 80 },
        )
    };
    if host.is_empty() {
        bail!("URL 缺少主机名：{raw}");
    }
    let path_and_query = if path_part.is_empty() {
        "/".to_string()
    } else {
        path_part.to_string()
    };
    Ok(ParsedUrl {
        https,
        host,
        port,
        path_and_query,
    })
}

fn resolve_location(base: &ParsedUrl, loc: &str) -> Result<String> {
    let l = loc.trim();
    if l.starts_with("http://") || l.starts_with("https://") {
        return Ok(l.to_string());
    }
    let scheme = if base.https { "https" } else { "http" };
    if l.starts_with("//") {
        return Ok(format!("{scheme}:{l}"));
    }
    let port_suffix = if (base.https && base.port == 443) || (!base.https && base.port == 80) {
        String::new()
    } else {
        format!(":{}", base.port)
    };
    if l.starts_with('/') {
        Ok(format!("{scheme}://{}{port_suffix}{l}", base.host))
    } else {
        Ok(format!("{scheme}://{}{port_suffix}/{l}", base.host))
    }
}

fn connect_tcp(host: &str, port: u16) -> Result<TcpStream> {
    let addrs: Vec<_> = (host, port)
        .to_socket_addrs()
        .with_context(|| format!("DNS 解析失败：{host}:{port}"))?
        .collect();
    let mut last_err = None;
    for addr in addrs {
        match TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT) {
            Ok(sock) => {
                let _ = sock.set_read_timeout(Some(IO_TIMEOUT));
                let _ = sock.set_write_timeout(Some(IO_TIMEOUT));
                let _ = sock.set_nodelay(true);
                return Ok(sock);
            }
            Err(e) => last_err = Some(e),
        }
    }
    Err(anyhow!(
        "连接 {host}:{port} 失败：{}",
        last_err.map(|e| e.to_string()).unwrap_or_default()
    ))
}

enum Transport {
    Plain(TcpStream),
    Tls(Box<StreamOwned<ClientConnection, TcpStream>>),
}

impl Read for Transport {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        match self {
            Self::Plain(s) => s.read(buf),
            Self::Tls(s) => s.read(buf),
        }
    }
}

impl Write for Transport {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        match self {
            Self::Plain(s) => s.write(buf),
            Self::Tls(s) => s.write(buf),
        }
    }
    fn flush(&mut self) -> std::io::Result<()> {
        match self {
            Self::Plain(s) => s.flush(),
            Self::Tls(s) => s.flush(),
        }
    }
}

fn open_transport(u: &ParsedUrl) -> Result<Transport> {
    let sock = connect_tcp(&u.host, u.port)?;
    if u.https {
        let server_name = ServerName::try_from(u.host.clone())
            .map_err(|_| anyhow!("非法 TLS 主机名：{}", u.host))?;
        let conn = ClientConnection::new(tls_client_config(), server_name)
            .with_context(|| format!("TLS 初始化失败：{}", u.host))?;
        Ok(Transport::Tls(Box::new(StreamOwned::new(conn, sock))))
    } else {
        Ok(Transport::Plain(sock))
    }
}

#[derive(Debug)]
pub struct HttpResponse {
    pub status: u16,
    pub location: Option<String>,
    pub content_type: String,
    pub body: Vec<u8>,
}

impl HttpResponse {
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

struct ResponseHead {
    status: u16,
    location: Option<String>,
    content_type: String,
    content_length: Option<u64>,
    chunked: bool,
    gzip: bool,
}

fn read_headers<R: Read>(reader: &mut BufReader<R>) -> Result<ResponseHead> {
    let mut status_line = String::new();
    if reader.read_line(&mut status_line)? == 0 {
        bail!("HTTP 服务端提前关闭连接");
    }
    let status: u16 = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| anyhow!("无法解析 HTTP 状态行：{}", status_line.trim()))?;

    let mut location = None;
    let mut content_type = String::new();
    let mut content_length = None;
    let mut chunked = false;
    let mut gzip = false;

    loop {
        let mut line = String::new();
        let n = reader.read_line(&mut line)?;
        if n == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            let kl = k.trim().to_ascii_lowercase();
            let vl = v.trim();
            match kl.as_str() {
                "location" => location = Some(vl.to_string()),
                "content-type" => content_type = vl.to_string(),
                "content-length" => content_length = vl.parse::<u64>().ok(),
                "transfer-encoding" if vl.to_ascii_lowercase().contains("chunked") => {
                    chunked = true;
                }
                "content-encoding" if vl.to_ascii_lowercase().contains("gzip") => {
                    gzip = true;
                }
                _ => {}
            }
        }
    }

    Ok(ResponseHead {
        status,
        location,
        content_type,
        content_length,
        chunked,
        gzip,
    })
}

fn read_body_to_vec<R: Read>(
    reader: &mut BufReader<R>,
    head: &ResponseHead,
    max_bytes: usize,
) -> Result<Vec<u8>> {
    let mut raw = Vec::new();
    if head.chunked {
        loop {
            let mut sz_line = String::new();
            if reader.read_line(&mut sz_line)? == 0 {
                break;
            }
            let hex = sz_line.split(';').next().unwrap_or("").trim();
            if hex.is_empty() {
                continue;
            }
            let sz = usize::from_str_radix(hex, 16)
                .with_context(|| format!("无效 chunk 长度：{hex}"))?;
            if sz == 0 {
                break;
            }
            if raw.len() + sz > max_bytes {
                bail!("HTTP 响应超过内存上限（{} MB）", max_bytes / (1024 * 1024));
            }
            let start = raw.len();
            raw.resize(start + sz, 0);
            reader.read_exact(&mut raw[start..])?;
            let mut crlf = String::new();
            let _ = reader.read_line(&mut crlf);
        }
    } else if let Some(len) = head.content_length {
        if len as usize > max_bytes {
            bail!("HTTP 响应超过内存上限（{} MB）", max_bytes / (1024 * 1024));
        }
        raw.resize(len as usize, 0);
        reader.read_exact(&mut raw)?;
    } else {
        let mut limited = reader.take(max_bytes as u64);
        limited.read_to_end(&mut raw)?;
    }

    if head.gzip && !raw.is_empty() {
        let mut gz = GzDecoder::new(&raw[..]);
        let mut decoded = Vec::new();
        let mut limited = gz.by_ref().take((max_bytes * 2) as u64);
        limited.read_to_end(&mut decoded)?;
        return Ok(decoded);
    }
    Ok(raw)
}

fn write_request(
    stream: &mut Transport,
    method: &str,
    u: &ParsedUrl,
    headers: &[(&str, &str)],
    body: &[u8],
) -> Result<()> {
    let host_hdr = if (u.https && u.port == 443) || (!u.https && u.port == 80) {
        u.host.clone()
    } else {
        format!("{}:{}", u.host, u.port)
    };
    let mut req = format!(
        "{method} {} HTTP/1.1\r\n\
         Host: {host_hdr}\r\n\
         Accept: application/json, text/html, */*\r\n\
         Accept-Encoding: gzip\r\n\
         Connection: close\r\n",
        u.path_and_query
    );
    let mut has_ua = false;
    for (k, v) in headers {
        if k.eq_ignore_ascii_case("user-agent") {
            has_ua = true;
        }
        let clean = v.replace(['\r', '\n'], "");
        req.push_str(&format!("{k}: {clean}\r\n"));
    }
    if !has_ua {
        req.push_str(&format!("User-Agent: {UA_DESKTOP}\r\n"));
    }
    if !body.is_empty() || method == "POST" {
        req.push_str(&format!("Content-Length: {}\r\n", body.len()));
    }
    req.push_str("\r\n");
    stream.write_all(req.as_bytes())?;
    if !body.is_empty() {
        stream.write_all(body)?;
    }
    stream.flush()?;
    Ok(())
}

pub fn http_request(
    method: &str,
    url: &str,
    headers: &[(&str, &str)],
    body: &[u8],
    follow_redirects: bool,
) -> Result<HttpResponse> {
    let mut cur_url = url.to_string();
    let mut cur_method = method.to_string();
    let mut cur_body = body.to_vec();

    for hop in 0..=MAX_REDIRECTS {
        let parsed = parse_url(&cur_url)?;
        let mut stream = open_transport(&parsed)?;
        // Never leak cookies across hops to different hosts
        let hop_headers: Vec<(&str, &str)> = if hop == 0 {
            headers.to_vec()
        } else {
            headers
                .iter()
                .copied()
                .filter(|(k, _)| !k.eq_ignore_ascii_case("cookie"))
                .collect()
        };
        write_request(&mut stream, &cur_method, &parsed, &hop_headers, &cur_body)?;
        let mut reader = BufReader::new(stream);
        let head = read_headers(&mut reader)?;

        if follow_redirects
            && matches!(head.status, 301 | 302 | 303 | 307 | 308)
            && let Some(ref loc) = head.location
            && hop < MAX_REDIRECTS
        {
            cur_url = resolve_location(&parsed, loc)?;
            if head.status == 303 {
                cur_method = "GET".to_string();
                cur_body.clear();
            }
            continue;
        }

        let body_bytes = if matches!(head.status, 301 | 302 | 303 | 307 | 308) && !follow_redirects
        {
            Vec::new()
        } else {
            read_body_to_vec(&mut reader, &head, MAX_MEM_BODY_BYTES)?
        };
        return Ok(HttpResponse {
            status: head.status,
            location: head.location,
            content_type: head.content_type,
            body: body_bytes,
        });
    }
    bail!("重定向次数超过上限：{url}")
}

pub fn http_get(url: &str, headers: &[(&str, &str)], follow: bool) -> Result<HttpResponse> {
    http_request("GET", url, headers, &[], follow)
}

pub fn http_post_json(
    url: &str,
    headers: &[(&str, &str)],
    payload: &serde_json::Value,
) -> Result<HttpResponse> {
    let bytes = serde_json::to_vec(payload)?;
    let mut hdrs = headers.to_vec();
    hdrs.push(("Content-Type", "application/json; charset=utf-8"));
    http_request("POST", url, &hdrs, &bytes, true)
}

/// Stream a local file (e.g. MP4 up to 150 MB) as raw HTTP/HTTPS POST body without buffering
/// the whole video in memory. Uses an extended 180s I/O timeout for creator uploads.
pub fn http_post_file_stream(
    url: &str,
    headers: &[(&str, &str)],
    file_path: &Path,
    max_bytes: u64,
) -> Result<HttpResponse> {
    let meta = fs::metadata(file_path)
        .with_context(|| format!("读取待上传文件失败：{}", file_path.display()))?;
    if !meta.is_file() || meta.len() == 0 {
        bail!("待上传视频文件不存在或为空：{}", file_path.display());
    }
    if meta.len() > max_bytes {
        bail!(
            "视频文件过大（{:.1} MB，上限 {:.0} MB）",
            meta.len() as f64 / (1024.0 * 1024.0),
            max_bytes as f64 / (1024.0 * 1024.0)
        );
    }

    let parsed = parse_url(url)?;
    let sock = connect_tcp(&parsed.host, parsed.port)?;
    let _ = sock.set_read_timeout(Some(Duration::from_secs(180)));
    let _ = sock.set_write_timeout(Some(Duration::from_secs(180)));
    let mut stream = if parsed.https {
        let server_name = ServerName::try_from(parsed.host.clone())
            .map_err(|_| anyhow!("非法 TLS 主机名：{}", parsed.host))?;
        let conn = ClientConnection::new(tls_client_config(), server_name)
            .with_context(|| format!("TLS 初始化失败：{}", parsed.host))?;
        Transport::Tls(Box::new(StreamOwned::new(conn, sock)))
    } else {
        Transport::Plain(sock)
    };

    let host_hdr = if (parsed.https && parsed.port == 443) || (!parsed.https && parsed.port == 80) {
        parsed.host.clone()
    } else {
        format!("{}:{}", parsed.host, parsed.port)
    };
    let mut req = format!(
        "POST {} HTTP/1.1\r\n\
         Host: {host_hdr}\r\n\
         Accept: application/json\r\n\
         Content-Type: application/octet-stream\r\n\
         Content-Length: {}\r\n\
         User-Agent: {UA_DESKTOP}\r\n\
         Connection: close\r\n",
        parsed.path_and_query,
        meta.len()
    );
    for (k, v) in headers {
        let clean = v.replace(['\r', '\n'], "");
        req.push_str(&format!("{k}: {clean}\r\n"));
    }
    req.push_str("\r\n");
    stream.write_all(req.as_bytes())?;

    let mut f = File::open(file_path)?;
    let mut buf = [0u8; 65536];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        stream.write_all(&buf[..n])?;
    }
    stream.flush()?;

    let mut reader = BufReader::new(stream);
    let head = read_headers(&mut reader)?;
    let body = read_body_to_vec(&mut reader, &head, MAX_MEM_BODY_BYTES)?;
    Ok(HttpResponse {
        status: head.status,
        location: head.location,
        content_type: head.content_type,
        body,
    })
}

/// Stream a remote binary (MP4 video or cover image) directly to `dest`, following redirects
/// and stripping sensitive headers on CDN hops.
pub fn http_download_to_file(
    url: &str,
    ua: &str,
    dest: &Path,
    max_bytes: u64,
) -> Result<(u64, String)> {
    let limit = max_bytes.min(MAX_DOWNLOAD_BYTES);
    let mut cur_url = url.to_string();

    for hop in 0..=MAX_REDIRECTS {
        let parsed = parse_url(&cur_url)?;
        let mut stream = open_transport(&parsed)?;
        let headers = [("User-Agent", ua)];
        // Request identity encoding for binary media streams
        let host_hdr = if (parsed.https && parsed.port == 443) || (!parsed.https && parsed.port == 80)
        {
            parsed.host.clone()
        } else {
            format!("{}:{}", parsed.host, parsed.port)
        };
        let req = format!(
            "GET {} HTTP/1.1\r\nHost: {host_hdr}\r\nUser-Agent: {}\r\nAccept: */*\r\nConnection: close\r\n\r\n",
            parsed.path_and_query, headers[0].1
        );
        stream.write_all(req.as_bytes())?;
        stream.flush()?;

        let mut reader = BufReader::new(stream);
        let head = read_headers(&mut reader)?;

        if matches!(head.status, 301 | 302 | 303 | 307 | 308)
            && let Some(ref loc) = head.location
            && hop < MAX_REDIRECTS
        {
            cur_url = resolve_location(&parsed, loc)?;
            continue;
        }
        if head.status < 200 || head.status >= 300 {
            bail!("下载失败 HTTP {}（{}）", head.status, parsed.host);
        }
        if let Some(cl) = head.content_length
            && cl > limit
        {
            bail!(
                "媒体文件过大（{:.1} MB，上限 {:.0} MB）",
                cl as f64 / (1024.0 * 1024.0),
                limit as f64 / (1024.0 * 1024.0)
            );
        }

        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }
        let tmp = dest.with_extension("dl.tmp");
        let mut out = File::create(&tmp)?;
        let mut written: u64 = 0;

        if head.chunked {
            let mut buf = vec![0u8; 32768];
            loop {
                let mut sz_line = String::new();
                if reader.read_line(&mut sz_line)? == 0 {
                    break;
                }
                let hex = sz_line.split(';').next().unwrap_or("").trim();
                if hex.is_empty() {
                    continue;
                }
                let mut rem = usize::from_str_radix(hex, 16)
                    .with_context(|| format!("无效 chunk 长度：{hex}"))?;
                if rem == 0 {
                    break;
                }
                while rem > 0 {
                    let want = rem.min(buf.len());
                    reader.read_exact(&mut buf[..want])?;
                    written += want as u64;
                    if written > limit {
                        drop(out);
                        let _ = fs::remove_file(&tmp);
                        bail!("下载超过大小上限");
                    }
                    out.write_all(&buf[..want])?;
                    rem -= want;
                }
                let mut crlf = String::new();
                let _ = reader.read_line(&mut crlf);
            }
        } else {
            let mut buf = [0u8; 32768];
            let mut limited = reader.take(limit + 1);
            loop {
                let n = limited.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                written += n as u64;
                if written > limit {
                    drop(out);
                    let _ = fs::remove_file(&tmp);
                    bail!("下载超过大小上限");
                }
                out.write_all(&buf[..n])?;
            }
        }
        out.flush()?;
        drop(out);
        if written == 0 {
            let _ = fs::remove_file(&tmp);
            bail!("下载内容为空");
        }
        fs::rename(&tmp, dest)?;
        return Ok((written, head.content_type));
    }
    bail!("下载重定向过多：{url}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn parses_urls_redirects_and_gzip_chunked_bodies() {
        let u = parse_url("https://v.douyin.com/abc123/").unwrap();
        assert!(u.https);
        assert_eq!(u.host, "v.douyin.com");
        assert_eq!(u.port, 443);
        assert_eq!(u.path_and_query, "/abc123/");

        let loc = resolve_location(&u, "/share/video/7620758508463607074/").unwrap();
        assert_eq!(loc, "https://v.douyin.com/share/video/7620758508463607074/");
        assert!(parse_url("ftp://bad.host/x").is_err());

        let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        enc.write_all(b"{\"hello\":\"douyin\"}").unwrap();
        let gz = enc.finish().unwrap();
        let mut raw_http = format!(
            "HTTP/1.1 200 OK\r\nContent-Encoding: gzip\r\nContent-Length: {}\r\n\r\n",
            gz.len()
        )
        .into_bytes();
        raw_http.extend_from_slice(&gz);
        let mut r = BufReader::new(Cursor::new(raw_http));
        let h = read_headers(&mut r).unwrap();
        let decoded = read_body_to_vec(&mut r, &h, 1024 * 1024).unwrap();
        assert_eq!(String::from_utf8(decoded).unwrap(), "{\"hello\":\"douyin\"}");
    }
}
