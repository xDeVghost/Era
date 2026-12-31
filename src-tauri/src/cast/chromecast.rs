use crate::models::CastDevice;
use mdns_sd::{ServiceDaemon, ServiceEvent};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{ClientConfig, DigitallySignedStruct, Error as TlsError, SignatureScheme};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_rustls::{client::TlsStream, TlsConnector};

const NS_CONNECTION: &str = "urn:x-cast:com.google.cast.tp.connection";
const NS_HEARTBEAT: &str = "urn:x-cast:com.google.cast.tp.heartbeat";
const NS_RECEIVER: &str = "urn:x-cast:com.google.cast.receiver";
const NS_MEDIA: &str = "urn:x-cast:com.google.cast.media";
const DEFAULT_MEDIA_RECEIVER_APP_ID: &str = "CC1AD845";
const SENDER_ID: &str = "sender-0";

pub async fn discover_chromecast(timeout: Duration) -> Vec<CastDevice> {
    tokio::task::spawn_blocking(move || mdns_discover(timeout))
        .await
        .unwrap_or_default()
}

fn mdns_discover(timeout: Duration) -> Vec<CastDevice> {
    let mdns = match ServiceDaemon::new() {
        Ok(d) => d,
        Err(_) => return Vec::new(),
    };
    let rx = match mdns.browse("_googlecast._tcp.local.") {
        Ok(r) => r,
        Err(_) => {
            let _ = mdns.shutdown();
            return Vec::new();
        }
    };

    let deadline = Instant::now() + timeout;
    let mut devices = Vec::new();
    let mut seen = HashSet::new();

    while Instant::now() < deadline {
        let wait = deadline
            .saturating_duration_since(Instant::now())
            .min(Duration::from_millis(250));
        match rx.recv_timeout(wait) {
            Ok(ServiceEvent::ServiceResolved(info)) => {
                let ip = match info.get_addresses_v4().into_iter().next() {
                    Some(addr) => addr.to_string(),
                    None => continue,
                };
                let id_raw = info
                    .get_property_val_str("id")
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| info.get_fullname().to_string());
                let id = format!("cast:{id_raw}");
                if !seen.insert(id.clone()) {
                    continue;
                }
                let name = info
                    .get_property_val_str("fn")
                    .filter(|s| !s.trim().is_empty())
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| info.get_fullname().to_string());
                let model = info
                    .get_property_val_str("md")
                    .filter(|s| !s.trim().is_empty())
                    .map(|s| s.to_string());
                devices.push(CastDevice {
                    id,
                    name,
                    protocol: "chromecast".to_string(),
                    host: ip,
                    port: info.get_port(),
                    model,
                    control_url: None,
                    rendering_control_url: None,
                });
            }
            Ok(_) => continue,
            Err(_) => continue,
        }
    }

    let _ = mdns.shutdown();
    devices
}

// ---- Pure-Rust CastV2 protobuf codec ----

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CastMessage {
    pub source_id: String,
    pub destination_id: String,
    pub namespace: String,
    pub payload_utf8: String,
}

fn push_varint(out: &mut Vec<u8>, mut v: u64) {
    while v >= 0x80 {
        out.push(((v as u8) & 0x7f) | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

fn push_string_field(out: &mut Vec<u8>, field_num: u64, s: &str) {
    push_varint(out, (field_num << 3) | 2);
    push_varint(out, s.len() as u64);
    out.extend_from_slice(s.as_bytes());
}

fn read_varint(data: &[u8], pos: &mut usize) -> Result<u64, String> {
    let mut result = 0u64;
    let mut shift = 0u32;
    loop {
        if *pos >= data.len() {
            return Err("Unexpected EOF reading varint".to_string());
        }
        let b = data[*pos];
        *pos += 1;
        result |= ((b & 0x7f) as u64) << shift;
        if (b & 0x80) == 0 {
            return Ok(result);
        }
        shift += 7;
        if shift >= 64 {
            return Err("Varint overflow".to_string());
        }
    }
}

pub fn encode_cast_message(msg: &CastMessage) -> Vec<u8> {
    let mut payload = Vec::with_capacity(
        32 + msg.source_id.len()
            + msg.destination_id.len()
            + msg.namespace.len()
            + msg.payload_utf8.len(),
    );
    // field 1: protocol_version = CASTV2_1_0 (0)
    push_varint(&mut payload, (1 << 3) | 0);
    push_varint(&mut payload, 0);
    // field 2: source_id
    push_string_field(&mut payload, 2, &msg.source_id);
    // field 3: destination_id
    push_string_field(&mut payload, 3, &msg.destination_id);
    // field 4: namespace
    push_string_field(&mut payload, 4, &msg.namespace);
    // field 5: payload_type = STRING (0)
    push_varint(&mut payload, (5 << 3) | 0);
    push_varint(&mut payload, 0);
    // field 6: payload_utf8
    push_string_field(&mut payload, 6, &msg.payload_utf8);

    let mut frame = Vec::with_capacity(4 + payload.len());
    frame.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    frame.extend_from_slice(&payload);
    frame
}

pub fn decode_cast_message(payload: &[u8]) -> Result<CastMessage, String> {
    let mut pos = 0usize;
    let mut source_id = String::new();
    let mut destination_id = String::new();
    let mut namespace = String::new();
    let mut payload_utf8 = String::new();

    while pos < payload.len() {
        let tag = read_varint(payload, &mut pos)?;
        let field_num = tag >> 3;
        let wire_type = tag & 0x07;
        match wire_type {
            0 => {
                let _ = read_varint(payload, &mut pos)?;
            }
            2 => {
                let len = read_varint(payload, &mut pos)? as usize;
                if pos + len > payload.len() {
                    return Err("Truncated length-delimited field".to_string());
                }
                let slice = &payload[pos..pos + len];
                pos += len;
                match field_num {
                    2 => source_id = String::from_utf8_lossy(slice).into_owned(),
                    3 => destination_id = String::from_utf8_lossy(slice).into_owned(),
                    4 => namespace = String::from_utf8_lossy(slice).into_owned(),
                    6 => payload_utf8 = String::from_utf8_lossy(slice).into_owned(),
                    _ => {}
                }
            }
            _ => return Err(format!("Unsupported protobuf wire type: {wire_type}")),
        }
    }

    Ok(CastMessage {
        source_id,
        destination_id,
        namespace,
        payload_utf8,
    })
}

// ---- TLS verifier for Chromecast self-signed local certificates ----

#[derive(Debug)]
struct AcceptAnyCert(Arc<rustls::crypto::CryptoProvider>);

impl ServerCertVerifier for AcceptAnyCert {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, TlsError> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, TlsError> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn verify_tls13_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, TlsError> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}

pub struct ChromecastSession {
    stream: TlsStream<TcpStream>,
    read_buf: Vec<u8>,
    transport_id: Option<String>,
    media_session_id: Option<i64>,
    request_id: u64,
    pub player_state: String,
    pub current_time_ms: u64,
    pub duration_ms: u64,
}

impl ChromecastSession {
    pub async fn connect(host: &str, port: u16) -> Result<Self, String> {
        let addr = format!("{host}:{port}");
        let tcp = tokio::time::timeout(Duration::from_secs(5), TcpStream::connect(&addr))
            .await
            .map_err(|_| {
                crate::i18n::tr(
                    "Таймаут подключения к Chromecast.",
                    "Chromecast connection timed out.",
                )
                .to_string()
            })?
            .map_err(|e| {
                if crate::i18n::is_english() {
                    format!("Failed to connect to Chromecast: {e}")
                } else {
                    format!("Ошибка подключения к Chromecast: {e}")
                }
            })?;

        #[allow(deprecated)]
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let cfg = ClientConfig::builder_with_provider(provider.clone())
            .with_safe_default_protocol_versions()
            .map_err(|e| format!("TLS config error: {e}"))?
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(AcceptAnyCert(provider)))
            .with_no_client_auth();

        let connector = TlsConnector::from(Arc::new(cfg));
        let server_name = ServerName::try_from(host.to_string())
            .or_else(|_| ServerName::try_from("chromecast.local".to_string()))
            .map_err(|e| format!("Invalid TLS server name: {e}"))?;

        let stream = tokio::time::timeout(
            Duration::from_secs(5),
            connector.connect(server_name, tcp),
        )
        .await
        .map_err(|_| "TLS handshake timeout with Chromecast.".to_string())?
        .map_err(|e| format!("TLS handshake error with Chromecast: {e}"))?;

        let mut sess = Self {
            stream,
            read_buf: Vec::with_capacity(4096),
            transport_id: None,
            media_session_id: None,
            request_id: 1,
            player_state: "stopped".to_string(),
            current_time_ms: 0,
            duration_ms: 0,
        };

        sess.send_json("receiver-0", NS_CONNECTION, json!({ "type": "CONNECT" }))
            .await?;
        let launch_id = sess.next_req_id();
        sess.send_json(
            "receiver-0",
            NS_RECEIVER,
            json!({
                "type": "LAUNCH",
                "appId": DEFAULT_MEDIA_RECEIVER_APP_ID,
                "requestId": launch_id
            }),
        )
        .await?;

        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline {
            if let Ok(Some(msg)) = sess.recv_message(Duration::from_secs(2)).await {
                sess.handle_incoming(&msg).await;
                if sess.transport_id.is_some() {
                    break;
                }
            }
        }

        let tid = sess.transport_id.clone().ok_or_else(|| {
            crate::i18n::tr(
                "Chromecast не запустил Default Media Receiver.",
                "Chromecast did not launch Default Media Receiver.",
            )
            .to_string()
        })?;
        sess.send_json(&tid, NS_CONNECTION, json!({ "type": "CONNECT" }))
            .await?;
        Ok(sess)
    }

    fn next_req_id(&mut self) -> u64 {
        let id = self.request_id;
        self.request_id += 1;
        id
    }

    async fn send_json(&mut self, dest: &str, ns: &str, payload: Value) -> Result<(), String> {
        let frame = encode_cast_message(&CastMessage {
            source_id: SENDER_ID.to_string(),
            destination_id: dest.to_string(),
            namespace: ns.to_string(),
            payload_utf8: payload.to_string(),
        });
        self.stream
            .write_all(&frame)
            .await
            .map_err(|e| format!("Cast send error: {e}"))?;
        self.stream
            .flush()
            .await
            .map_err(|e| format!("Cast flush error: {e}"))
    }

    async fn recv_message(&mut self, timeout: Duration) -> Result<Option<CastMessage>, String> {
        let deadline = Instant::now() + timeout;
        let mut tmp = [0u8; 4096];
        loop {
            if let Some(res) = try_extract_frame(&mut self.read_buf) {
                return res.map(Some);
            }
            let now = Instant::now();
            if now >= deadline {
                return Ok(None);
            }
            let rem = deadline - now;
            match tokio::time::timeout(rem, self.stream.read(&mut tmp)).await {
                Err(_) => return Ok(None),
                Ok(Err(e)) => return Err(format!("Cast read error: {e}")),
                Ok(Ok(0)) => return Err("Cast connection closed by peer".to_string()),
                Ok(Ok(n)) => {
                    self.read_buf.extend_from_slice(&tmp[..n]);
                }
            }
        }
    }

    async fn handle_incoming(&mut self, msg: &CastMessage) {
        let v: Value = match serde_json::from_str(&msg.payload_utf8) {
            Ok(val) => val,
            Err(_) => return,
        };
        let msg_type = v.get("type").and_then(|t| t.as_str()).unwrap_or("");
        if msg.namespace == NS_HEARTBEAT && msg_type == "PING" {
            let _ = self
                .send_json(&msg.source_id, NS_HEARTBEAT, json!({ "type": "PONG" }))
                .await;
            return;
        }
        if msg.namespace == NS_RECEIVER && msg_type == "RECEIVER_STATUS" {
            if let Some(apps) = v
                .get("status")
                .and_then(|s| s.get("applications"))
                .and_then(|a| a.as_array())
            {
                for app in apps {
                    if app.get("appId").and_then(|a| a.as_str())
                        == Some(DEFAULT_MEDIA_RECEIVER_APP_ID)
                    {
                        if let Some(tid) = app.get("transportId").and_then(|t| t.as_str()) {
                            self.transport_id = Some(tid.to_string());
                        }
                    }
                }
            }
        }
        if msg.namespace == NS_MEDIA && msg_type == "MEDIA_STATUS" {
            if let Some(arr) = v.get("status").and_then(|s| s.as_array()) {
                if let Some(first) = arr.first() {
                    if let Some(msid) = first.get("mediaSessionId").and_then(|i| i.as_i64()) {
                        self.media_session_id = Some(msid);
                    }
                    if let Some(ps) = first.get("playerState").and_then(|s| s.as_str()) {
                        self.player_state = match ps {
                            "PLAYING" => "playing",
                            "PAUSED" => "paused",
                            "BUFFERING" | "LOADING" => "buffering",
                            _ => "stopped",
                        }
                        .to_string();
                    }
                    if let Some(ct) = first.get("currentTime").and_then(|c| c.as_f64()) {
                        self.current_time_ms = (ct.max(0.0) * 1000.0) as u64;
                    }
                    if let Some(dur) = first
                        .get("media")
                        .and_then(|m| m.get("duration"))
                        .and_then(|d| d.as_f64())
                    {
                        self.duration_ms = (dur.max(0.0) * 1000.0) as u64;
                    }
                } else {
                    self.player_state = "stopped".to_string();
                    self.media_session_id = None;
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn load_media(
        &mut self,
        media_url: &str,
        mime: &str,
        title: &str,
        artist: &str,
        album: &str,
        cover_url: Option<&str>,
        start_secs: f64,
    ) -> Result<(), String> {
        let tid = self
            .transport_id
            .clone()
            .ok_or_else(|| "Chromecast session not connected".to_string())?;
        let mut metadata = json!({
            "metadataType": 3,
            "title": title,
            "artist": artist,
            "albumName": album,
        });
        if let Some(c) = cover_url {
            metadata["images"] = json!([{ "url": c }]);
        }
        // Reset previous media session so we don't exit the wait loop with a stale session id
        self.media_session_id = None;
        self.duration_ms = 0;
        let req_id = self.next_req_id();
        self.send_json(
            &tid,
            NS_MEDIA,
            json!({
                "type": "LOAD",
                "requestId": req_id,
                "autoplay": true,
                "currentTime": start_secs,
                "media": {
                    "contentId": media_url,
                    "streamType": "BUFFERED",
                    "contentType": mime,
                    "metadata": metadata
                }
            }),
        )
        .await?;
        self.player_state = "buffering".to_string();
        self.current_time_ms = (start_secs.max(0.0) * 1000.0) as u64;

        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline {
            let rem = deadline.saturating_duration_since(Instant::now());
            match self.recv_message(rem.min(Duration::from_millis(400))).await {
                Ok(Some(msg)) => {
                    self.handle_incoming(&msg).await;
                    if self.media_session_id.is_some() {
                        break;
                    }
                }
                Ok(None) => continue,
                Err(_) => break,
            }
        }
        Ok(())
    }

    pub async fn play(&mut self) -> Result<(), String> {
        let tid = self.transport_id.clone().ok_or("Not connected")?;
        let msid = self.media_session_id.ok_or("No active media session")?;
        let req_id = self.next_req_id();
        self.send_json(
            &tid,
            NS_MEDIA,
            json!({ "type": "PLAY", "requestId": req_id, "mediaSessionId": msid }),
        )
        .await?;
        self.player_state = "playing".to_string();
        Ok(())
    }

    pub async fn pause(&mut self) -> Result<(), String> {
        let tid = self.transport_id.clone().ok_or("Not connected")?;
        let msid = self.media_session_id.ok_or("No active media session")?;
        let req_id = self.next_req_id();
        self.send_json(
            &tid,
            NS_MEDIA,
            json!({ "type": "PAUSE", "requestId": req_id, "mediaSessionId": msid }),
        )
        .await?;
        self.player_state = "paused".to_string();
        Ok(())
    }

    pub async fn stop(&mut self) -> Result<(), String> {
        let tid = self.transport_id.clone().ok_or("Not connected")?;
        if let Some(msid) = self.media_session_id {
            let req_id = self.next_req_id();
            let _ = self
                .send_json(
                    &tid,
                    NS_MEDIA,
                    json!({ "type": "STOP", "requestId": req_id, "mediaSessionId": msid }),
                )
                .await;
        }
        self.player_state = "stopped".to_string();
        Ok(())
    }

    pub async fn seek(&mut self, secs: f64) -> Result<(), String> {
        let tid = self.transport_id.clone().ok_or("Not connected")?;
        let msid = self.media_session_id.ok_or("No active media session")?;
        let req_id = self.next_req_id();
        self.send_json(
            &tid,
            NS_MEDIA,
            json!({
                "type": "SEEK",
                "requestId": req_id,
                "mediaSessionId": msid,
                "currentTime": secs.max(0.0)
            }),
        )
        .await?;
        self.current_time_ms = (secs.max(0.0) * 1000.0) as u64;
        Ok(())
    }

    pub async fn set_volume(&mut self, level_0_1: f32) -> Result<(), String> {
        let req_id = self.next_req_id();
        self.send_json(
            "receiver-0",
            NS_RECEIVER,
            json!({
                "type": "SET_VOLUME",
                "requestId": req_id,
                "volume": { "level": level_0_1.clamp(0.0, 1.0) }
            }),
        )
        .await
    }

    pub async fn heartbeat_and_poll(&mut self) -> Result<(), String> {
        self.send_json("receiver-0", NS_HEARTBEAT, json!({ "type": "PING" }))
            .await?;
        if let Some(tid) = self.transport_id.clone() {
            let req_id = self.next_req_id();
            let _ = self
                .send_json(
                    &tid,
                    NS_MEDIA,
                    json!({ "type": "GET_STATUS", "requestId": req_id }),
                )
                .await;
        }
        for _ in 0..4 {
            match self.recv_message(Duration::from_millis(120)).await {
                Ok(Some(msg)) => self.handle_incoming(&msg).await,
                Ok(None) => break,
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    pub async fn close(mut self) {
        let _ = self.stop().await;
        let _ = self
            .send_json("receiver-0", NS_CONNECTION, json!({ "type": "CLOSE" }))
            .await;
    }
}

fn try_extract_frame(buf: &mut Vec<u8>) -> Option<Result<CastMessage, String>> {
    if buf.len() < 4 {
        return None;
    }
    let len = u32::from_be_bytes([buf[0], buf[1], buf[2], buf[3]]) as usize;
    if len == 0 || len > 1024 * 1024 {
        buf.clear();
        return Some(Err(format!("Invalid CastV2 frame size: {len}")));
    }
    if buf.len() < 4 + len {
        return None;
    }
    let body: Vec<u8> = buf.drain(..4 + len).skip(4).collect();
    Some(decode_cast_message(&body))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cast_message_protobuf_round_trip() {
        let msg = CastMessage {
            source_id: "sender-0".to_string(),
            destination_id: "receiver-0".to_string(),
            namespace: NS_HEARTBEAT.to_string(),
            payload_utf8: r#"{"type":"PING"}"#.to_string(),
        };
        let frame = encode_cast_message(&msg);
        let len = u32::from_be_bytes([frame[0], frame[1], frame[2], frame[3]]) as usize;
        assert_eq!(len, frame.len() - 4);
        let decoded = decode_cast_message(&frame[4..]).unwrap();
        assert_eq!(decoded, msg);
    }

    #[test]
    fn framed_read_handles_split_header_and_body() {
        let msg = CastMessage {
            source_id: "s".to_string(),
            destination_id: "d".to_string(),
            namespace: NS_HEARTBEAT.to_string(),
            payload_utf8: r#"{"type":"PONG"}"#.to_string(),
        };
        let frame = encode_cast_message(&msg);
        let mut buf = Vec::new();
        buf.extend_from_slice(&frame[..2]);
        assert!(try_extract_frame(&mut buf).is_none());
        buf.extend_from_slice(&frame[2..6]);
        assert!(try_extract_frame(&mut buf).is_none());
        buf.extend_from_slice(&frame[6..]);
        let decoded = try_extract_frame(&mut buf).unwrap().unwrap();
        assert_eq!(decoded, msg);
        assert!(buf.is_empty());
    }
}
