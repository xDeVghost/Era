pub mod chromecast;
pub mod dlna;
pub mod media_server;

use crate::models::{CastDevice, CastStatus, Track};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::sync::Mutex;

enum ActiveBackend {
    None,
    Dlna {
        control_url: String,
        rendering_control_url: Option<String>,
    },
    Chromecast(Box<chromecast::ChromecastSession>),
}

struct CastInner {
    backend: ActiveBackend,
    status: CastStatus,
    last_devices: Vec<CastDevice>,
}

pub struct CastManager {
    server: media_server::MediaServer,
    inner: Mutex<CastInner>,
    connect_lock: Mutex<()>,
    active_flag: AtomicBool,
}

impl Default for CastManager {
    fn default() -> Self {
        Self::new()
    }
}

impl CastManager {
    pub fn new() -> Self {
        Self {
            server: media_server::MediaServer::new(),
            inner: Mutex::new(CastInner {
                backend: ActiveBackend::None,
                status: CastStatus::default(),
                last_devices: Vec::new(),
            }),
            connect_lock: Mutex::new(()),
            active_flag: AtomicBool::new(false),
        }
    }

    pub fn is_active(&self) -> bool {
        self.active_flag.load(Ordering::Relaxed)
    }

    pub async fn status(&self) -> CastStatus {
        self.inner.lock().await.status.clone()
    }

    pub async fn discover(&self) -> Vec<CastDevice> {
        let dlna_task = tokio::spawn(dlna::discover_dlna(Duration::from_millis(2500)));
        let cast_task =
            tokio::spawn(chromecast::discover_chromecast(Duration::from_millis(2500)));
        let dlna_devs = dlna_task.await.unwrap_or_default();
        let cast_devs = cast_task.await.unwrap_or_default();

        let mut all = Vec::new();
        let mut seen = HashSet::new();
        for dev in dlna_devs.into_iter().chain(cast_devs.into_iter()) {
            if seen.insert(dev.id.clone()) {
                all.push(dev);
            }
        }
        all.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        self.inner.lock().await.last_devices = all.clone();
        all
    }

    async fn prepare_track_urls(
        &self,
        device_host: &str,
        track: &Track,
    ) -> Result<(String, String, Option<String>), String> {
        let host_clean = device_host.trim_matches(&['[', ']'][..]);
        let target_ip: Option<IpAddr> = host_clean.parse().ok();

        if track.path.starts_with("http://") || track.path.starts_with("https://") {
            let mime = match track.codec.to_ascii_lowercase().as_str() {
                "flac" => "audio/flac",
                "mp3" => "audio/mpeg",
                "m4a" | "aac" => "audio/mp4",
                "ogg" | "opus" => "audio/ogg",
                "wav" => "audio/wav",
                _ => "audio/mpeg",
            };
            let local_ip = target_ip.and_then(media_server::local_ip_for);
            let media_url = match local_ip {
                Some(lip) => rewrite_loopback_host(&track.path, lip),
                None => track.path.clone(),
            };
            let cover = track
                .cover_path
                .as_deref()
                .filter(|c| c.starts_with("http://") || c.starts_with("https://"))
                .map(|s| match local_ip {
                    Some(lip) => rewrite_loopback_host(s, lip),
                    None => s.to_string(),
                });
            return Ok((media_url, mime.to_string(), cover));
        }

        let port = self.server.ensure_started().await?;
        let target_ip =
            target_ip.ok_or_else(|| format!("Invalid device IP address: {device_host}"))?;
        let local_ip = media_server::local_ip_for(target_ip).ok_or_else(|| {
            crate::i18n::tr(
                "Не удалось определить локальный IP для трансляции.",
                "Could not determine local IP address for casting.",
            )
            .to_string()
        })?;
        let host_for_url = format_ip_for_url(local_ip);

        let path = PathBuf::from(&track.path);
        let mime = media_server::mime_for_path(&path).to_string();
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("bin")
            .to_ascii_lowercase();
        let key = format!("{}.{ext}", short_hash(&track.id));
        self.server.register_file(&key, path, mime.clone());
        let media_url = format!("http://{host_for_url}:{port}/media/{key}");

        let cover_url = track.cover_path.as_deref().and_then(|cp| {
            if cp.starts_with("http://") || cp.starts_with("https://") {
                return Some(rewrite_loopback_host(cp, local_ip));
            }
            let cpath = PathBuf::from(cp);
            if !cpath.exists() {
                return None;
            }
            let cmime = media_server::mime_for_path(&cpath).to_string();
            let cext = cpath
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("jpg")
                .to_ascii_lowercase();
            let ckey = format!("cover-{}.{cext}", short_hash(cp));
            self.server.register_file(&ckey, cpath, cmime);
            Some(format!("http://{host_for_url}:{port}/media/{ckey}"))
        });

        Ok((media_url, mime, cover_url))
    }

    pub async fn connect_and_play(
        &self,
        device_id: &str,
        track: Option<Track>,
        start_pos_ms: u64,
        volume: f32,
    ) -> Result<CastStatus, String> {
        let _guard = self.connect_lock.lock().await;
        let device = {
            let inner = self.inner.lock().await;
            inner
                .last_devices
                .iter()
                .find(|d| d.id == device_id)
                .cloned()
        }
        .ok_or_else(|| {
            crate::i18n::tr(
                "Устройство не найдено. Обновите список устройств.",
                "Device not found. Please refresh the device list.",
            )
            .to_string()
        })?;

        // Cleanly disconnect any previous session
        self.disconnect().await;

        let mut new_backend = match device.protocol.as_str() {
            "dlna" => {
                let control_url = device.control_url.clone().ok_or_else(|| {
                    crate::i18n::tr(
                        "У DLNA-устройства нет AVTransport URL.",
                        "DLNA device does not expose an AVTransport URL.",
                    )
                    .to_string()
                })?;
                ActiveBackend::Dlna {
                    control_url,
                    rendering_control_url: device.rendering_control_url.clone(),
                }
            }
            "chromecast" => {
                let sess = chromecast::ChromecastSession::connect(&device.host, device.port).await?;
                ActiveBackend::Chromecast(Box::new(sess))
            }
            other => return Err(format!("Unsupported cast protocol: {other}")),
        };

        let mut status = CastStatus {
            active: true,
            device: Some(device.clone()),
            state: "stopped".to_string(),
            position_ms: start_pos_ms,
            duration_ms: track.as_ref().map(|t| t.duration_ms).unwrap_or(0),
            volume: volume.clamp(0.0, 1.0),
            track: track.clone(),
            last_error: None,
        };

        // Best-effort initial volume sync
        match &mut new_backend {
            ActiveBackend::Dlna {
                rendering_control_url: Some(rc),
                ..
            } => {
                let _ = dlna::set_volume(rc, (status.volume * 100.0).round() as u8).await;
            }
            ActiveBackend::Chromecast(sess) => {
                let _ = sess.set_volume(status.volume).await;
            }
            _ => {}
        }

        if let Some(t) = track {
            let (media_url, mime, cover_url) = self.prepare_track_urls(&device.host, &t).await?;
            match &mut new_backend {
                ActiveBackend::Dlna { control_url, .. } => {
                    dlna::set_av_transport_uri(
                        control_url,
                        &media_url,
                        &t.title,
                        &t.artist,
                        &t.album,
                        &mime,
                        cover_url.as_deref(),
                        t.duration_ms,
                    )
                    .await?;
                    dlna::play(control_url).await?;
                    if start_pos_ms > 2_000 {
                        let _ = dlna::seek(control_url, start_pos_ms).await;
                    }
                    status.state = "playing".to_string();
                }
                ActiveBackend::Chromecast(sess) => {
                    sess.load_media(
                        &media_url,
                        &mime,
                        &t.title,
                        &t.artist,
                        &t.album,
                        cover_url.as_deref(),
                        (start_pos_ms as f64) / 1000.0,
                    )
                    .await?;
                    status.state = sess.player_state.clone();
                }
                ActiveBackend::None => {}
            }
        }

        let mut inner = self.inner.lock().await;
        inner.backend = new_backend;
        inner.status = status.clone();
        self.active_flag.store(true, Ordering::Relaxed);
        Ok(status)
    }

    pub async fn play_track(&self, track: Track) -> Result<CastStatus, String> {
        let device_host = {
            let inner = self.inner.lock().await;
            inner
                .status
                .device
                .as_ref()
                .map(|d| d.host.clone())
                .ok_or_else(|| {
                    crate::i18n::tr("Нет активного Cast-подключения.", "No active cast connection.")
                        .to_string()
                })?
        };
        let (media_url, mime, cover_url) = self.prepare_track_urls(&device_host, &track).await?;

        let mut inner = self.inner.lock().await;
        match &mut inner.backend {
            ActiveBackend::Dlna { control_url, .. } => {
                dlna::set_av_transport_uri(
                    control_url,
                    &media_url,
                    &track.title,
                    &track.artist,
                    &track.album,
                    &mime,
                    cover_url.as_deref(),
                    track.duration_ms,
                )
                .await?;
                dlna::play(control_url).await?;
                inner.status.state = "playing".to_string();
            }
            ActiveBackend::Chromecast(sess) => {
                sess.load_media(
                    &media_url,
                    &mime,
                    &track.title,
                    &track.artist,
                    &track.album,
                    cover_url.as_deref(),
                    0.0,
                )
                .await?;
                inner.status.state = sess.player_state.clone();
            }
            ActiveBackend::None => {
                return Err(crate::i18n::tr(
                    "Нет активного Cast-подключения.",
                    "No active cast connection.",
                )
                .to_string());
            }
        }
        inner.status.position_ms = 0;
        inner.status.duration_ms = track.duration_ms;
        inner.status.track = Some(track);
        inner.status.last_error = None;
        Ok(inner.status.clone())
    }

    pub async fn toggle_play_pause(&self) -> Result<CastStatus, String> {
        let mut inner = self.inner.lock().await;
        let is_playing = inner.status.state == "playing";
        match &mut inner.backend {
            ActiveBackend::Dlna { control_url, .. } => {
                if is_playing {
                    dlna::pause(control_url).await?;
                    inner.status.state = "paused".to_string();
                } else {
                    dlna::play(control_url).await?;
                    inner.status.state = "playing".to_string();
                }
            }
            ActiveBackend::Chromecast(sess) => {
                if is_playing {
                    sess.pause().await?;
                } else {
                    sess.play().await?;
                }
                inner.status.state = sess.player_state.clone();
            }
            ActiveBackend::None => {
                return Err(crate::i18n::tr(
                    "Нет активного Cast-подключения.",
                    "No active cast connection.",
                )
                .to_string());
            }
        }
        inner.status.last_error = None;
        Ok(inner.status.clone())
    }

    pub async fn seek(&self, position_ms: u64) -> Result<CastStatus, String> {
        let mut inner = self.inner.lock().await;
        match &mut inner.backend {
            ActiveBackend::Dlna { control_url, .. } => {
                dlna::seek(control_url, position_ms).await?;
            }
            ActiveBackend::Chromecast(sess) => {
                sess.seek((position_ms as f64) / 1000.0).await?;
            }
            ActiveBackend::None => {
                return Err(crate::i18n::tr(
                    "Нет активного Cast-подключения.",
                    "No active cast connection.",
                )
                .to_string());
            }
        }
        inner.status.position_ms = position_ms;
        inner.status.last_error = None;
        Ok(inner.status.clone())
    }

    pub async fn set_volume(&self, volume: f32) -> Result<CastStatus, String> {
        let v = volume.clamp(0.0, 1.0);
        let mut inner = self.inner.lock().await;
        match &mut inner.backend {
            ActiveBackend::Dlna {
                rendering_control_url: Some(rc),
                ..
            } => {
                dlna::set_volume(rc, (v * 100.0).round() as u8).await?;
            }
            ActiveBackend::Chromecast(sess) => {
                sess.set_volume(v).await?;
            }
            ActiveBackend::Dlna {
                rendering_control_url: None,
                ..
            } => {}
            ActiveBackend::None => {
                return Err(crate::i18n::tr(
                    "Нет активного Cast-подключения.",
                    "No active cast connection.",
                )
                .to_string());
            }
        }
        inner.status.volume = v;
        Ok(inner.status.clone())
    }

    pub async fn disconnect(&self) -> CastStatus {
        self.active_flag.store(false, Ordering::Relaxed);
        let old = {
            let mut inner = self.inner.lock().await;
            inner.status = CastStatus::default();
            std::mem::replace(&mut inner.backend, ActiveBackend::None)
        };
        match old {
            ActiveBackend::Dlna { control_url, .. } => {
                let _ = dlna::stop(&control_url).await;
            }
            ActiveBackend::Chromecast(sess) => {
                sess.close().await;
            }
            ActiveBackend::None => {}
        }
        CastStatus::default()
    }

    pub async fn poll_status(&self) -> Option<CastStatus> {
        let mut inner = self.inner.lock().await;
        if !inner.status.active {
            return None;
        }
        let update: Result<(String, u64, u64), String> = match &mut inner.backend {
            ActiveBackend::Dlna { control_url, .. } => {
                dlna::get_position_and_state(control_url).await
            }
            ActiveBackend::Chromecast(sess) => match sess.heartbeat_and_poll().await {
                Ok(()) => Ok((
                    sess.player_state.clone(),
                    sess.current_time_ms,
                    sess.duration_ms,
                )),
                Err(e) => Err(e),
            },
            ActiveBackend::None => return None,
        };
        match update {
            Ok((st, pos, dur)) => {
                inner.status.state = st;
                inner.status.position_ms = pos;
                if dur > 0 {
                    inner.status.duration_ms = dur;
                }
                inner.status.last_error = None;
            }
            Err(e) => {
                inner.status.last_error = Some(e);
            }
        }
        Some(inner.status.clone())
    }
}

fn format_ip_for_url(ip: IpAddr) -> String {
    match ip {
        IpAddr::V4(v4) => v4.to_string(),
        IpAddr::V6(v6) => format!("[{v6}]"),
    }
}

fn rewrite_loopback_host(url: &str, local_ip: IpAddr) -> String {
    let host_str = format_ip_for_url(local_ip);
    for prefix in [
        "http://127.0.0.1",
        "http://localhost",
        "https://127.0.0.1",
        "https://localhost",
    ] {
        if let Some(rest) = url.strip_prefix(prefix) {
            if rest.is_empty() || rest.starts_with(':') || rest.starts_with('/') {
                let scheme = if prefix.starts_with("https://") {
                    "https://"
                } else {
                    "http://"
                };
                return format!("{scheme}{host_str}{rest}");
            }
        }
    }
    url.to_string()
}

fn short_hash(input: &str) -> String {
    let mut h = Sha256::new();
    h.update(input.as_bytes());
    hex::encode(&h.finalize()[..8])
}
