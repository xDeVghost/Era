use crate::library::palette::{DEFAULT_ACCENT, DEFAULT_SURFACE};
use crate::models::{Album, Playlist, SubsonicSearchResult, Track};
use md5::{Digest, Md5};
use serde::Deserialize;
use std::error::Error;
use std::sync::OnceLock;
use std::time::Duration;

const API_VERSION: &str = "1.16.1";
const CLIENT_NAME: &str = "Era";

pub fn normalize_base_url(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else {
        format!("https://{trimmed}")
    }
}

pub fn compute_token(password: &str, salt: &str) -> String {
    let mut hasher = Md5::new();
    hasher.update(password.as_bytes());
    hasher.update(salt.as_bytes());
    hex::encode(hasher.finalize())
}

fn random_salt() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0x123456789abcdef);
    let mut hasher = Md5::new();
    hasher.update(nanos.to_le_bytes());
    hasher.update(b"era-subsonic");
    hex::encode(&hasher.finalize()[..6])
}

pub fn build_auth_params(username: &str, password: &str) -> Vec<(String, String)> {
    let salt = random_salt();
    let token = compute_token(password, &salt);
    vec![
        ("u".to_string(), username.to_string()),
        ("t".to_string(), token),
        ("s".to_string(), salt),
        ("v".to_string(), API_VERSION.to_string()),
        ("c".to_string(), CLIENT_NAME.to_string()),
        ("f".to_string(), "json".to_string()),
    ]
}

pub fn build_endpoint_url(
    base_url: &str,
    endpoint: &str,
    username: &str,
    password: &str,
    extra: &[(&str, &str)],
) -> String {
    let base = normalize_base_url(base_url);
    let mut pairs = build_auth_params(username, password);
    for (k, v) in extra {
        pairs.push(((*k).to_string(), (*v).to_string()));
    }
    let query = pairs
        .iter()
        .map(|(k, v)| format!("{}={}", url_encode(k), url_encode(v)))
        .collect::<Vec<_>>()
        .join("&");
    format!("{base}/rest/{endpoint}?{query}")
}

fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

fn http_client() -> Result<&'static reqwest::Client, String> {
    static CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(10))
                .timeout(Duration::from_secs(25))
                .user_agent(concat!("Era/", env!("CARGO_PKG_VERSION"), " (Hi-Fi Music Player)"))
                .build()
                .map_err(|e| format!("HTTP client error: {e}"))
        })
        .as_ref()
        .map_err(Clone::clone)
}

fn format_network_error(e: &reqwest::Error) -> String {
    if e.is_timeout() {
        return crate::i18n::tr(
            "Сервер не ответил вовремя (таймаут). Попробуйте ещё раз.",
            "Server did not respond in time (timeout). Please try again.",
        )
        .to_string();
    }
    let mut cause = e.to_string();
    let mut src = e.source();
    while let Some(s) = src {
        cause = s.to_string();
        src = s.source();
    }
    if crate::i18n::is_english() {
        format!("Failed to connect to server: {cause}")
    } else {
        format!("Ошибка подключения к серверу: {cause}")
    }
}

#[derive(Deserialize)]
struct SubsonicEnvelope {
    #[serde(rename = "subsonic-response")]
    body: SubsonicBody,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SubsonicBody {
    status: String,
    #[serde(default)]
    version: String,
    #[serde(default, rename = "type")]
    server_type: Option<String>,
    #[serde(default)]
    server_version: Option<String>,
    #[serde(default)]
    error: Option<SubsonicError>,
    #[serde(default)]
    album_list2: Option<AlbumList2>,
    #[serde(default)]
    album: Option<SubsonicAlbumDetail>,
    #[serde(default)]
    playlists: Option<SubsonicPlaylists>,
    #[serde(default)]
    playlist: Option<SubsonicPlaylistDetail>,
    #[serde(default)]
    search_result3: Option<SubsonicSearchResult3>,
}

#[derive(Deserialize)]
struct SubsonicError {
    message: Option<String>,
}

#[derive(Deserialize)]
struct AlbumList2 {
    #[serde(default)]
    album: Vec<SubsonicAlbum>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SubsonicAlbum {
    id: String,
    name: Option<String>,
    title: Option<String>,
    artist: Option<String>,
    year: Option<i32>,
    #[serde(default)]
    song_count: u32,
    #[serde(default)]
    duration: u64,
    cover_art: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SubsonicAlbumDetail {
    #[serde(default)]
    song: Vec<SubsonicSong>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SubsonicSong {
    id: String,
    title: Option<String>,
    artist: Option<String>,
    album: Option<String>,
    genre: Option<String>,
    year: Option<i32>,
    track: Option<u32>,
    disc_number: Option<u32>,
    #[serde(default)]
    duration: u64,
    suffix: Option<String>,
    #[serde(default)]
    bit_rate: u32,
    sampling_rate: Option<u32>,
    bit_depth: Option<u16>,
    channel_count: Option<u16>,
    cover_art: Option<String>,
}

#[derive(Deserialize)]
struct SubsonicPlaylists {
    #[serde(default)]
    playlist: Vec<SubsonicPlaylistItem>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SubsonicPlaylistItem {
    id: String,
    name: String,
    #[serde(default)]
    song_count: u32,
    cover_art: Option<String>,
}

#[derive(Deserialize)]
struct SubsonicPlaylistDetail {
    #[serde(default)]
    entry: Vec<SubsonicSong>,
}

#[derive(Deserialize)]
struct SubsonicSearchResult3 {
    #[serde(default)]
    album: Vec<SubsonicAlbum>,
    #[serde(default)]
    song: Vec<SubsonicSong>,
}

async fn request_json(
    base_url: &str,
    endpoint: &str,
    username: &str,
    password: &str,
    extra: &[(&str, &str)],
) -> Result<SubsonicBody, String> {
    let base = normalize_base_url(base_url);
    if base.is_empty() {
        return Err(crate::i18n::tr(
            "Введите URL сервера Subsonic / OpenSubsonic.",
            "Enter a Subsonic / OpenSubsonic server URL.",
        )
        .to_string());
    }
    let client = http_client()?;
    let mut resp_opt = None;
    for attempt in 0..2 {
        let url = build_endpoint_url(&base, endpoint, username, password, extra);
        match client.get(&url).send().await {
            Ok(r) => {
                resp_opt = Some(r);
                break;
            }
            Err(e) => {
                let retryable = e.is_connect() || e.is_timeout() || e.is_request();
                if attempt == 0 && retryable {
                    tokio::time::sleep(Duration::from_millis(350)).await;
                    continue;
                }
                return Err(format_network_error(&e));
            }
        }
    }
    let resp = resp_opt.ok_or_else(|| {
        crate::i18n::tr("Ошибка подключения к серверу.", "Failed to connect to server.").to_string()
    })?;
    if !resp.status().is_success() {
        return Err(if crate::i18n::is_english() {
            format!("Server returned HTTP {}", resp.status())
        } else {
            format!("Сервер вернул HTTP {}", resp.status())
        });
    }
    let env: SubsonicEnvelope = resp.json().await.map_err(|e| {
        if crate::i18n::is_english() {
            format!("Invalid OpenSubsonic API response: {e}")
        } else {
            format!("Неверный ответ OpenSubsonic API: {e}")
        }
    })?;
    if env.body.status != "ok" {
        let msg = env.body.error.and_then(|e| e.message).unwrap_or_else(|| {
            crate::i18n::tr(
                "Ошибка авторизации или API сервера",
                "Authentication or server API error",
            )
            .to_string()
        });
        return Err(msg);
    }
    Ok(env.body)
}

fn map_album(a: SubsonicAlbum, base_url: &str, user: &str, pass: &str) -> Album {
    let cover_path = a
        .cover_art
        .as_deref()
        .map(|cid| build_endpoint_url(base_url, "getCoverArt.view", user, pass, &[("id", cid), ("size", "500")]));
    Album {
        id: a.id,
        title: a.name.or(a.title).unwrap_or_else(|| "Unknown Album".to_string()),
        artist: a.artist.unwrap_or_else(|| "Unknown Artist".to_string()),
        year: a.year,
        track_count: a.song_count,
        total_duration_ms: a.duration * 1000,
        cover_path,
        accent_color: DEFAULT_ACCENT.to_string(),
        surface_color: DEFAULT_SURFACE.to_string(),
    }
}

fn map_song(s: SubsonicSong, base_url: &str, user: &str, pass: &str) -> Track {
    let stream_url = build_endpoint_url(
        base_url,
        "stream.view",
        user,
        pass,
        &[("id", &s.id), ("format", "raw")],
    );
    let cover_path = s
        .cover_art
        .as_deref()
        .map(|cid| build_endpoint_url(base_url, "getCoverArt.view", user, pass, &[("id", cid), ("size", "500")]));
    let artist = s.artist.unwrap_or_else(|| "Unknown Artist".to_string());
    let codec = s
        .suffix
        .unwrap_or_else(|| "STREAM".to_string())
        .to_uppercase();
    Track {
        id: format!("subsonic:{}", s.id),
        path: stream_url,
        title: s.title.unwrap_or_else(|| "Untitled".to_string()),
        album_artist: artist.clone(),
        artist,
        album: s.album.unwrap_or_else(|| "Unknown Album".to_string()),
        genre: s.genre.unwrap_or_default(),
        year: s.year,
        track_number: s.track,
        disc_number: s.disc_number,
        duration_ms: s.duration * 1000,
        codec,
        bitrate_kbps: s.bit_rate,
        sample_rate: s.sampling_rate.unwrap_or(0),
        bit_depth: s.bit_depth,
        channels: s.channel_count.unwrap_or(2),
        replaygain_track_db: None,
        replaygain_album_db: None,
        cover_hash: None,
        cover_path,
        accent_color: DEFAULT_ACCENT.to_string(),
        surface_color: DEFAULT_SURFACE.to_string(),
        provider_id: "subsonic".to_string(),
        date_added: 0,
    }
}

pub async fn ping(base_url: &str, user: &str, pass: &str) -> Result<String, String> {
    let body = request_json(base_url, "ping.view", user, pass, &[]).await?;
    let name = body
        .server_type
        .unwrap_or_else(|| "OpenSubsonic".to_string());
    let ver = body
        .server_version
        .filter(|v| !v.is_empty())
        .unwrap_or(body.version);
    Ok(format!("{name} • {ver}"))
}

pub async fn get_albums(
    base_url: &str,
    user: &str,
    pass: &str,
    list_type: &str,
) -> Result<Vec<Album>, String> {
    let ltype = match list_type {
        "newest" | "frequent" | "recent" | "random" | "alphabeticalByName" => list_type,
        _ => "alphabeticalByName",
    };
    let body = request_json(
        base_url,
        "getAlbumList2.view",
        user,
        pass,
        &[("type", ltype), ("size", "200")],
    )
    .await?;
    let albums = body
        .album_list2
        .map(|l| l.album)
        .unwrap_or_default()
        .into_iter()
        .map(|a| map_album(a, base_url, user, pass))
        .collect();
    Ok(albums)
}

pub async fn get_album_tracks(
    base_url: &str,
    user: &str,
    pass: &str,
    album_id: &str,
) -> Result<Vec<Track>, String> {
    let body = request_json(base_url, "getAlbum.view", user, pass, &[("id", album_id)]).await?;
    let songs = body
        .album
        .map(|a| a.song)
        .unwrap_or_default()
        .into_iter()
        .map(|s| map_song(s, base_url, user, pass))
        .collect();
    Ok(songs)
}

pub async fn get_playlists(
    base_url: &str,
    user: &str,
    pass: &str,
) -> Result<Vec<Playlist>, String> {
    let body = request_json(base_url, "getPlaylists.view", user, pass, &[]).await?;
    let pls = body
        .playlists
        .map(|p| p.playlist)
        .unwrap_or_default()
        .into_iter()
        .map(|p| Playlist {
            id: p.id,
            name: p.name,
            track_count: p.song_count,
            cover_paths: p
                .cover_art
                .as_deref()
                .map(|cid| {
                    vec![build_endpoint_url(
                        base_url,
                        "getCoverArt.view",
                        user,
                        pass,
                        &[("id", cid), ("size", "400")],
                    )]
                })
                .unwrap_or_default(),
            custom_cover_path: None,
            created_at: 0,
        })
        .collect();
    Ok(pls)
}

pub async fn get_playlist_tracks(
    base_url: &str,
    user: &str,
    pass: &str,
    playlist_id: &str,
) -> Result<Vec<Track>, String> {
    let body =
        request_json(base_url, "getPlaylist.view", user, pass, &[("id", playlist_id)]).await?;
    let tracks = body
        .playlist
        .map(|p| p.entry)
        .unwrap_or_default()
        .into_iter()
        .map(|s| map_song(s, base_url, user, pass))
        .collect();
    Ok(tracks)
}

pub async fn search(
    base_url: &str,
    user: &str,
    pass: &str,
    query: &str,
) -> Result<SubsonicSearchResult, String> {
    let body = request_json(
        base_url,
        "search3.view",
        user,
        pass,
        &[
            ("query", query),
            ("albumCount", "40"),
            ("songCount", "80"),
            ("artistCount", "0"),
        ],
    )
    .await?;
    let sr = body.search_result3.unwrap_or(SubsonicSearchResult3 {
        album: Vec::new(),
        song: Vec::new(),
    });
    Ok(SubsonicSearchResult {
        albums: sr
            .album
            .into_iter()
            .map(|a| map_album(a, base_url, user, pass))
            .collect(),
        tracks: sr
            .song
            .into_iter()
            .map(|s| map_song(s, base_url, user, pass))
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subsonic_auth_params_are_valid() {
        // Official OpenSubsonic spec example: md5("sesame" + "c19b2d") == "26719a1196d2a940705a59634eb18eab"
        assert_eq!(
            compute_token("sesame", "c19b2d"),
            "26719a1196d2a940705a59634eb18eab"
        );
        let url = build_endpoint_url(
            "demo.navidrome.org/",
            "ping.view",
            "alice",
            "sesame",
            &[("id", "abc 123")],
        );
        assert!(url.starts_with("https://demo.navidrome.org/rest/ping.view?"));
        assert!(url.contains("v=1.16.1"));
        assert!(url.contains("c=Era"));
        assert!(url.contains("f=json"));
        assert!(url.contains("id=abc%20123"));
    }
}
