use parking_lot::RwLock;
use std::collections::{HashMap, VecDeque};
use std::net::{IpAddr, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::fs::File;
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt, SeekFrom};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::OnceCell;

const MAX_REGISTERED_ASSETS: usize = 64;
const STREAM_CHUNK_SIZE: usize = 64 * 1024;

#[derive(Clone)]
struct ServedAsset {
    path: PathBuf,
    mime: String,
}

#[derive(Default)]
struct AssetRegistry {
    map: HashMap<String, ServedAsset>,
    order: VecDeque<String>,
}

pub struct MediaServer {
    port: OnceCell<u16>,
    assets: Arc<RwLock<AssetRegistry>>,
}

impl Default for MediaServer {
    fn default() -> Self {
        Self::new()
    }
}

impl MediaServer {
    pub fn new() -> Self {
        Self {
            port: OnceCell::new(),
            assets: Arc::new(RwLock::new(AssetRegistry::default())),
        }
    }

    pub async fn ensure_started(&self) -> Result<u16, String> {
        let assets = self.assets.clone();
        self.port
            .get_or_try_init(|| async move {
                let listener = TcpListener::bind("0.0.0.0:0")
                    .await
                    .map_err(|e| format!("Failed to bind LAN media server: {e}"))?;
                let port = listener
                    .local_addr()
                    .map_err(|e| format!("Failed to read media server port: {e}"))?
                    .port();
                tokio::spawn(async move {
                    loop {
                        match listener.accept().await {
                            Ok((stream, _)) => {
                                let assets_conn = assets.clone();
                                tokio::spawn(async move {
                                    let _ = handle_connection(stream, assets_conn).await;
                                });
                            }
                            Err(_) => {
                                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                            }
                        }
                    }
                });
                Ok::<u16, String>(port)
            })
            .await
            .copied()
    }

    pub fn register_file(&self, key: &str, path: PathBuf, mime: String) {
        let mut reg = self.assets.write();
        if reg.map.contains_key(key) {
            reg.order.retain(|k| k != key);
        }
        reg.order.push_back(key.to_string());
        reg.map.insert(key.to_string(), ServedAsset { path, mime });
        while reg.order.len() > MAX_REGISTERED_ASSETS {
            if let Some(old) = reg.order.pop_front() {
                reg.map.remove(&old);
            }
        }
    }
}

pub fn mime_for_path(path: &Path) -> &'static str {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "flac" => "audio/flac",
        "mp3" => "audio/mpeg",
        "m4a" | "mp4" | "alac" => "audio/mp4",
        "wav" => "audio/wav",
        "ogg" | "oga" | "opus" => "audio/ogg",
        "aac" => "audio/aac",
        "aif" | "aiff" => "audio/aiff",
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "webp" => "image/webp",
        _ => "application/octet-stream",
    }
}

pub fn local_ip_for(target: IpAddr) -> Option<IpAddr> {
    let bind_addr = match target {
        IpAddr::V4(_) => "0.0.0.0:0",
        IpAddr::V6(_) => "[::]:0",
    };
    let sock = UdpSocket::bind(bind_addr).ok()?;
    sock.connect((target, 80)).ok()?;
    let ip = sock.local_addr().ok()?.ip();
    if ip.is_unspecified() {
        None
    } else {
        Some(ip)
    }
}

/// Parses an HTTP `Range: bytes=start-end` header into inclusive `(start, end)`.
pub fn parse_http_range(header_val: &str, total_len: u64) -> Option<(u64, u64)> {
    if total_len == 0 {
        return None;
    }
    let spec = header_val.trim().strip_prefix("bytes=")?;
    let first = spec.split(',').next()?.trim();
    let (start_s, end_s) = first.split_once('-')?;
    let start_s = start_s.trim();
    let end_s = end_s.trim();

    if start_s.is_empty() {
        // Suffix range: bytes=-N
        let suffix: u64 = end_s.parse().ok()?;
        if suffix == 0 {
            return None;
        }
        let start = total_len.saturating_sub(suffix);
        Some((start, total_len - 1))
    } else {
        let start: u64 = start_s.parse().ok()?;
        if start >= total_len {
            return None;
        }
        let end = if end_s.is_empty() {
            total_len - 1
        } else {
            end_s.parse::<u64>().ok()?.min(total_len - 1)
        };
        if end < start {
            None
        } else {
            Some((start, end))
        }
    }
}

async fn handle_connection(
    mut stream: TcpStream,
    assets: Arc<RwLock<AssetRegistry>>,
) -> Result<(), std::io::Error> {
    let mut buf = vec![0u8; 8192];
    let mut total_read = 0usize;
    let header_end = loop {
        let n = stream.read(&mut buf[total_read..]).await?;
        if n == 0 {
            return Ok(());
        }
        total_read += n;
        if let Some(pos) = buf[..total_read]
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
        {
            break pos;
        }
        if total_read >= buf.len() {
            let _ = stream
                .write_all(b"HTTP/1.1 431 Request Header Fields Too Large\r\nConnection: close\r\n\r\n")
                .await;
            return Ok(());
        }
    };

    let req_text = String::from_utf8_lossy(&buf[..header_end]);
    let mut lines = req_text.lines();
    let request_line = match lines.next() {
        Some(l) => l,
        None => return Ok(()),
    };
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let raw_path = parts.next().unwrap_or("/");
    let path_only = raw_path.split('?').next().unwrap_or(raw_path);

    if method == "OPTIONS" {
        let resp = "HTTP/1.1 200 OK\r\n\
            Access-Control-Allow-Origin: *\r\n\
            Access-Control-Allow-Methods: GET, HEAD, OPTIONS\r\n\
            Access-Control-Allow-Headers: Range, Content-Type\r\n\
            Content-Length: 0\r\n\
            Connection: close\r\n\r\n";
        let _ = stream.write_all(resp.as_bytes()).await;
        return Ok(());
    }

    if method != "GET" && method != "HEAD" {
        let _ = stream
            .write_all(b"HTTP/1.1 405 Method Not Allowed\r\nConnection: close\r\n\r\n")
            .await;
        return Ok(());
    }

    let key = match path_only.strip_prefix("/media/") {
        Some(k) if !k.is_empty() => k,
        _ => {
            let _ = stream
                .write_all(b"HTTP/1.1 404 Not Found\r\nConnection: close\r\n\r\n")
                .await;
            return Ok(());
        }
    };

    let asset = assets.read().map.get(key).cloned();
    let asset = match asset {
        Some(a) => a,
        None => {
            let _ = stream
                .write_all(b"HTTP/1.1 404 Not Found\r\nConnection: close\r\n\r\n")
                .await;
            return Ok(());
        }
    };

    let mut file = match File::open(&asset.path).await {
        Ok(f) => f,
        Err(_) => {
            let _ = stream
                .write_all(b"HTTP/1.1 404 Not Found\r\nConnection: close\r\n\r\n")
                .await;
            return Ok(());
        }
    };
    let file_len = file.metadata().await?.len();

    let mut range_header: Option<String> = None;
    for line in lines {
        if let Some((name, val)) = line.split_once(':') {
            if name.trim().eq_ignore_ascii_case("range") {
                range_header = Some(val.trim().to_string());
                break;
            }
        }
    }

    let (status_line, start, end, content_range_hdr) = if let Some(rh) = range_header {
        match parse_http_range(&rh, file_len) {
            Some((s, e)) => (
                "HTTP/1.1 206 Partial Content",
                s,
                e,
                format!("Content-Range: bytes {s}-{e}/{file_len}\r\n"),
            ),
            None => {
                let resp = format!(
                    "HTTP/1.1 416 Range Not Satisfiable\r\n\
                     Content-Range: bytes */{file_len}\r\n\
                     Connection: close\r\n\r\n"
                );
                let _ = stream.write_all(resp.as_bytes()).await;
                return Ok(());
            }
        }
    } else if file_len == 0 {
        let resp = format!(
            "HTTP/1.1 200 OK\r\n\
             Content-Type: {}\r\n\
             Content-Length: 0\r\n\
             Accept-Ranges: bytes\r\n\
             Access-Control-Allow-Origin: *\r\n\
             Connection: close\r\n\r\n",
            asset.mime
        );
        let _ = stream.write_all(resp.as_bytes()).await;
        return Ok(());
    } else {
        ("HTTP/1.1 200 OK", 0, file_len - 1, String::new())
    };

    let content_len = end - start + 1;
    let headers = format!(
        "{status_line}\r\n\
         Content-Type: {}\r\n\
         Content-Length: {content_len}\r\n\
         {content_range_hdr}\
         Accept-Ranges: bytes\r\n\
         Access-Control-Allow-Origin: *\r\n\
         transferMode.dlna.org: Streaming\r\n\
         contentFeatures.dlna.org: DLNA.ORG_OP=01;DLNA.ORG_CI=0\r\n\
         Connection: close\r\n\r\n",
        asset.mime
    );
    stream.write_all(headers.as_bytes()).await?;

    if method == "HEAD" {
        return Ok(());
    }

    if start > 0 {
        file.seek(SeekFrom::Start(start)).await?;
    }

    let mut remaining = content_len;
    let mut chunk = vec![0u8; STREAM_CHUNK_SIZE];
    while remaining > 0 {
        let to_read = (remaining as usize).min(chunk.len());
        let n = file.read(&mut chunk[..to_read]).await?;
        if n == 0 {
            break;
        }
        stream.write_all(&chunk[..n]).await?;
        remaining -= n as u64;
    }
    let _ = stream.flush().await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mime_detection_covers_hifi_formats() {
        assert_eq!(mime_for_path(Path::new("track.flac")), "audio/flac");
        assert_eq!(mime_for_path(Path::new("song.MP3")), "audio/mpeg");
        assert_eq!(mime_for_path(Path::new("alac.m4a")), "audio/mp4");
        assert_eq!(mime_for_path(Path::new("master.wav")), "audio/wav");
        assert_eq!(mime_for_path(Path::new("voice.opus")), "audio/ogg");
        assert_eq!(mime_for_path(Path::new("cover.jpg")), "image/jpeg");
        assert_eq!(mime_for_path(Path::new("art.png")), "image/png");
    }

    #[test]
    fn parse_http_range_handles_valid_and_open_ranges() {
        assert_eq!(parse_http_range("bytes=0-99", 1000), Some((0, 99)));
        assert_eq!(parse_http_range("bytes=500-", 1000), Some((500, 999)));
        assert_eq!(parse_http_range("bytes=-200", 1000), Some((800, 999)));
        assert_eq!(parse_http_range("bytes=0-5000", 1000), Some((0, 999)));
        assert_eq!(parse_http_range("bytes=1000-", 1000), None);
        assert_eq!(parse_http_range("bytes=500-200", 1000), None);
        assert_eq!(parse_http_range("items=0-5", 1000), None);
    }
}
