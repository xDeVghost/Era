use crate::models::PlaybackSnapshot;
use md5::{Digest, Md5};
use parking_lot::Mutex;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const LASTFM_ENDPOINT: &str = "https://ws.audioscrobbler.com/2.0/";

/// Computes the official Last.fm API 2.0 MD5 signature:
/// sort all parameters alphabetically (excluding `format`), concatenate `keyvalue`,
/// append `api_secret`, and MD5-hex.
pub fn compute_api_sig(params: &BTreeMap<String, String>, api_secret: &str) -> String {
    let mut raw = String::new();
    for (k, v) in params {
        if k == "format" || k == "callback" {
            continue;
        }
        raw.push_str(k);
        raw.push_str(v);
    }
    raw.push_str(api_secret);
    let mut hasher = Md5::new();
    hasher.update(raw.as_bytes());
    hex::encode(hasher.finalize())
}

#[derive(Deserialize)]
struct MobileSessionResp {
    session: Option<SessionData>,
    message: Option<String>,
}

#[derive(Deserialize)]
struct SessionData {
    key: String,
    name: String,
}

/// Authenticates with Last.fm using `auth.getMobileSession`.
/// Returns `(session_key, canonical_username)`. The user's password is NEVER stored.
pub async fn authenticate_mobile(
    api_key: &str,
    api_secret: &str,
    username: &str,
    password: &str,
) -> Result<(String, String), String> {
    let mut params = BTreeMap::new();
    params.insert("method".to_string(), "auth.getMobileSession".to_string());
    params.insert("api_key".to_string(), api_key.trim().to_string());
    params.insert("username".to_string(), username.trim().to_string());
    params.insert("password".to_string(), password.to_string());
    let sig = compute_api_sig(&params, api_secret.trim());
    params.insert("api_sig".to_string(), sig);
    params.insert("format".to_string(), "json".to_string());

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .user_agent(concat!("Era/", env!("CARGO_PKG_VERSION"), " (Hi-Fi Music Player)"))
        .build()
        .map_err(|e| e.to_string())?;

    let resp = client
        .post(LASTFM_ENDPOINT)
        .form(&params)
        .send()
        .await
        .map_err(|e| {
            if crate::i18n::is_english() {
                format!("Last.fm network error: {e}")
            } else {
                format!("Ошибка сети Last.fm: {e}")
            }
        })?;

    let body: MobileSessionResp = resp.json().await.map_err(|e| {
        if crate::i18n::is_english() {
            format!("Failed to parse Last.fm response: {e}")
        } else {
            format!("Ошибка разбора ответа Last.fm: {e}")
        }
    })?;

    if let Some(session) = body.session {
        Ok((session.key, session.name))
    } else {
        Err(body.message.unwrap_or_else(|| {
            crate::i18n::tr("Неверные данные входа Last.fm", "Invalid Last.fm credentials")
                .to_string()
        }))
    }
}

#[derive(Clone)]
struct LastFmCreds {
    enabled: bool,
    api_key: String,
    api_secret: String,
    session_key: String,
}

struct TrackerInner {
    creds: LastFmCreds,
    current_track_id: Option<String>,
    started_at_unix: u64,
    last_tick: Option<Instant>,
    last_position_ms: u64,
    accumulated_play_ms: u64,
    now_playing_sent: bool,
    scrobble_sent: bool,
}

pub struct LastFmTracker {
    inner: Mutex<TrackerInner>,
}

impl LastFmTracker {
    pub fn new(enabled: bool, api_key: String, api_secret: String, session_key: String) -> Self {
        Self {
            inner: Mutex::new(TrackerInner {
                creds: LastFmCreds {
                    enabled,
                    api_key,
                    api_secret,
                    session_key,
                },
                current_track_id: None,
                started_at_unix: 0,
                last_tick: None,
                last_position_ms: 0,
                accumulated_play_ms: 0,
                now_playing_sent: false,
                scrobble_sent: false,
            }),
        }
    }

    pub fn configure(&self, enabled: bool, api_key: String, api_secret: String, session_key: String) {
        let mut st = self.inner.lock();
        st.creds = LastFmCreds {
            enabled,
            api_key,
            api_secret,
            session_key,
        };
    }

    pub fn on_snapshot(&self, snap: &PlaybackSnapshot) {
        let mut st = self.inner.lock();
        if !st.creds.enabled
            || st.creds.api_key.is_empty()
            || st.creds.api_secret.is_empty()
            || st.creds.session_key.is_empty()
        {
            st.last_tick = None;
            return;
        }

        let track = match snap.current_track.as_ref() {
            Some(t) => t,
            None => {
                st.current_track_id = None;
                st.last_tick = None;
                return;
            }
        };

        let now = Instant::now();
        let track_changed = st.current_track_id.as_deref() != Some(&track.id);
        let near_end_before_wrap = st.last_position_ms > 15_000
            && snap.position_ms < 5_000
            && (snap.duration_ms == 0 || st.last_position_ms + 10_000 >= snap.duration_ms);
        let repeated_track = !track_changed && snap.state == "playing" && near_end_before_wrap;

        if track_changed || repeated_track {
            st.current_track_id = Some(track.id.clone());
            st.started_at_unix = 0;
            st.accumulated_play_ms = 0;
            st.now_playing_sent = false;
            st.scrobble_sent = false;
            st.last_tick = if snap.state == "playing" {
                st.started_at_unix = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                Some(now)
            } else {
                None
            };
        } else if snap.state == "playing" {
            if st.started_at_unix == 0 {
                st.started_at_unix = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
            }
            if let Some(prev) = st.last_tick {
                let delta = now.duration_since(prev).as_millis() as u64;
                if delta < 5000 {
                    st.accumulated_play_ms += delta;
                }
            }
            st.last_tick = Some(now);
        } else {
            st.last_tick = None;
        }
        st.last_position_ms = snap.position_ms;

        if snap.state != "playing" {
            return;
        }

        if !st.now_playing_sent {
            st.now_playing_sent = true;
            let creds = st.creds.clone();
            let artist = track.artist.clone();
            let title = track.title.clone();
            let album = track.album.clone();
            let dur_s = snap.duration_ms / 1000;
            std::thread::spawn(move || {
                send_now_playing_blocking(&creds, &artist, &title, &album, dur_s);
            });
        }

        // Official Last.fm scrobble threshold: duration >= 30s and played >= min(duration/2, 240s)
        let threshold_ms = if snap.duration_ms >= 30_000 {
            (snap.duration_ms / 2).min(240_000)
        } else {
            u64::MAX
        };
        if !st.scrobble_sent && st.accumulated_play_ms >= threshold_ms {
            st.scrobble_sent = true;
            let creds = st.creds.clone();
            let artist = track.artist.clone();
            let title = track.title.clone();
            let album = track.album.clone();
            let ts = st.started_at_unix;
            std::thread::spawn(move || {
                send_scrobble_blocking(&creds, &artist, &title, &album, ts);
            });
        }
    }
}

fn send_now_playing_blocking(
    creds: &LastFmCreds,
    artist: &str,
    title: &str,
    album: &str,
    duration_secs: u64,
) {
    let mut params = BTreeMap::new();
    params.insert("method".to_string(), "track.updateNowPlaying".to_string());
    params.insert("api_key".to_string(), creds.api_key.clone());
    params.insert("sk".to_string(), creds.session_key.clone());
    params.insert("artist".to_string(), artist.to_string());
    params.insert("track".to_string(), title.to_string());
    if !album.trim().is_empty() && album != "Unknown Album" {
        params.insert("album".to_string(), album.to_string());
    }
    if duration_secs > 0 {
        params.insert("duration".to_string(), duration_secs.to_string());
    }
    let sig = compute_api_sig(&params, &creds.api_secret);
    params.insert("api_sig".to_string(), sig);
    params.insert("format".to_string(), "json".to_string());

    if let Ok(client) = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(8))
        .build()
    {
        let _ = client.post(LASTFM_ENDPOINT).form(&params).send();
    }
}

fn send_scrobble_blocking(
    creds: &LastFmCreds,
    artist: &str,
    title: &str,
    album: &str,
    timestamp: u64,
) {
    let mut params = BTreeMap::new();
    params.insert("method".to_string(), "track.scrobble".to_string());
    params.insert("api_key".to_string(), creds.api_key.clone());
    params.insert("sk".to_string(), creds.session_key.clone());
    params.insert("artist".to_string(), artist.to_string());
    params.insert("track".to_string(), title.to_string());
    params.insert("timestamp".to_string(), timestamp.to_string());
    if !album.trim().is_empty() && album != "Unknown Album" {
        params.insert("album".to_string(), album.to_string());
    }
    let sig = compute_api_sig(&params, &creds.api_secret);
    params.insert("api_sig".to_string(), sig);
    params.insert("format".to_string(), "json".to_string());

    if let Ok(client) = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(8))
        .build()
    {
        let _ = client.post(LASTFM_ENDPOINT).form(&params).send();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lastfm_api_sig_excludes_format_and_hashes_sorted_params() {
        let mut params = BTreeMap::new();
        params.insert("method".to_string(), "auth.getMobileSession".to_string());
        params.insert("api_key".to_string(), "key123".to_string());
        params.insert("username".to_string(), "alice".to_string());
        params.insert("format".to_string(), "json".to_string());

        let sig = compute_api_sig(&params, "secret456");
        let expected_raw = "api_keykey123methodauth.getMobileSessionusernamealicesecret456";
        let mut h = Md5::new();
        h.update(expected_raw.as_bytes());
        let expected = hex::encode(h.finalize());
        assert_eq!(sig, expected);
    }
}
