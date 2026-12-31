use crate::models::PlaybackSnapshot;
use parking_lot::Mutex;
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const LB_VALIDATE_URL: &str = "https://api.listenbrainz.org/1/validate-token";
const LB_SUBMIT_URL: &str = "https://api.listenbrainz.org/1/submit-listens";

#[derive(Default, Clone)]
pub struct LbTelemetry {
    pub scrobble_count: u32,
    pub last_scrobble: Option<String>,
    pub last_now_playing: Option<String>,
    pub last_error: Option<String>,
}

fn blocking_client() -> Result<&'static reqwest::blocking::Client, String> {
    static CLIENT: OnceLock<Result<reqwest::blocking::Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::blocking::Client::builder()
                .connect_timeout(Duration::from_secs(10))
                .timeout(Duration::from_secs(20))
                .user_agent(concat!("Era/", env!("CARGO_PKG_VERSION"), " (Hi-Fi Music Player)"))
                .build()
                .map_err(|e| format!("HTTP client error: {e}"))
        })
        .as_ref()
        .map_err(Clone::clone)
}

/// Official ListenBrainz scrobble threshold:
/// - Tracks with unknown duration (`0`) scrobble after 4 minutes.
/// - Tracks shorter than 30s are never scrobbled (`None`).
/// - Otherwise scrobble after `min(duration / 2, 4 minutes)`.
pub fn scrobble_threshold_ms(duration_ms: u64) -> Option<u64> {
    if duration_ms == 0 {
        Some(240_000)
    } else if duration_ms < 30_000 {
        None
    } else {
        Some((duration_ms / 2).min(240_000))
    }
}

#[derive(Deserialize)]
struct ValidateResp {
    #[serde(default)]
    valid: bool,
    user_name: Option<String>,
    message: Option<String>,
}

/// Validates a ListenBrainz user token and returns the canonical username.
pub async fn validate_token(token: &str) -> Result<String, String> {
    let trimmed = token.trim();
    if trimmed.is_empty() {
        return Err(crate::i18n::tr(
            "Введите User Token ListenBrainz.",
            "Enter your ListenBrainz User Token.",
        )
        .to_string());
    }

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(12))
        .user_agent(concat!("Era/", env!("CARGO_PKG_VERSION"), " (Hi-Fi Music Player)"))
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;

    let resp = client
        .get(LB_VALIDATE_URL)
        .header("Authorization", format!("Token {trimmed}"))
        .send()
        .await
        .map_err(|e| {
            if crate::i18n::is_english() {
                format!("ListenBrainz network error: {e}")
            } else {
                format!("Ошибка сети ListenBrainz: {e}")
            }
        })?;

    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        let msg = serde_json::from_str::<Value>(&text)
            .ok()
            .and_then(|v| {
                v.get("error")
                    .or_else(|| v.get("message"))
                    .and_then(|s| s.as_str())
                    .map(|s| s.trim().to_string())
            })
            .filter(|s| !s.is_empty());
        return Err(msg.unwrap_or_else(|| {
            if crate::i18n::is_english() {
                format!("ListenBrainz returned HTTP {status}")
            } else {
                format!("ListenBrainz вернул HTTP {status}")
            }
        }));
    }

    let body: ValidateResp = resp.json().await.map_err(|e| {
        if crate::i18n::is_english() {
            format!("Failed to parse ListenBrainz response: {e}")
        } else {
            format!("Ошибка разбора ответа ListenBrainz: {e}")
        }
    })?;

    if body.valid {
        let user = body.user_name.unwrap_or_default().trim().to_string();
        if !user.is_empty() {
            return Ok(user);
        }
    }

    Err(body.message.unwrap_or_else(|| {
        crate::i18n::tr(
            "Недействительный токен ListenBrainz.",
            "Invalid ListenBrainz token.",
        )
        .to_string()
    }))
}

/// Builds a ListenBrainz `/1/submit-listens` JSON payload.
/// IMPORTANT: `listened_at` MUST be omitted for `playing_now` (API rejects it with 400).
pub fn build_payload(
    listen_type: &str,
    artist: &str,
    title: &str,
    album: &str,
    duration_ms: u64,
    listened_at: Option<u64>,
) -> Value {
    let mut additional = Map::new();
    additional.insert("media_player".to_string(), json!("Era"));
    additional.insert("submission_client".to_string(), json!("Era"));
    additional.insert(
        "submission_client_version".to_string(),
        json!(env!("CARGO_PKG_VERSION")),
    );
    if duration_ms > 0 {
        additional.insert("duration_ms".to_string(), json!(duration_ms));
    }

    let mut metadata = Map::new();
    metadata.insert("artist_name".to_string(), json!(artist));
    metadata.insert("track_name".to_string(), json!(title));
    if !album.trim().is_empty() && album != "Unknown Album" {
        metadata.insert("release_name".to_string(), json!(album));
    }
    metadata.insert("additional_info".to_string(), Value::Object(additional));

    let mut item = Map::new();
    if let Some(ts) = listened_at {
        item.insert("listened_at".to_string(), json!(ts));
    }
    item.insert("track_metadata".to_string(), Value::Object(metadata));

    json!({
        "listen_type": listen_type,
        "payload": [Value::Object(item)]
    })
}

#[derive(Clone)]
struct LbCreds {
    enabled: bool,
    token: String,
}

struct TrackerInner {
    creds: LbCreds,
    current_track_id: Option<String>,
    started_at_unix: u64,
    last_tick: Option<Instant>,
    last_position_ms: u64,
    accumulated_play_ms: u64,
    now_playing_sent: bool,
    scrobble_state: ScrobbleState,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ScrobbleState {
    Idle,
    InFlight,
    Sent,
    RetryAfter(Instant),
}

pub struct ListenBrainzTracker {
    inner: Arc<Mutex<TrackerInner>>,
    telemetry: Arc<Mutex<LbTelemetry>>,
}

impl ListenBrainzTracker {
    pub fn new(enabled: bool, token: String) -> Self {
        Self {
            inner: Arc::new(Mutex::new(TrackerInner {
                creds: LbCreds { enabled, token },
                current_track_id: None,
                started_at_unix: 0,
                last_tick: None,
                last_position_ms: 0,
                accumulated_play_ms: 0,
                now_playing_sent: false,
                scrobble_state: ScrobbleState::Idle,
            })),
            telemetry: Arc::new(Mutex::new(LbTelemetry::default())),
        }
    }

    pub fn telemetry(&self) -> LbTelemetry {
        self.telemetry.lock().clone()
    }

    pub fn configure(&self, enabled: bool, token: String) {
        let mut st = self.inner.lock();
        st.creds = LbCreds { enabled, token };
        if !enabled {
            st.last_tick = None;
            st.scrobble_state = ScrobbleState::Idle;
            *self.telemetry.lock() = LbTelemetry::default();
        }
    }

    pub fn on_snapshot(&self, snap: &PlaybackSnapshot) {
        let mut st = self.inner.lock();
        if !st.creds.enabled || st.creds.token.is_empty() {
            st.last_tick = None;
            return;
        }

        let track = match snap.current_track.as_ref() {
            Some(t) => t,
            None => {
                st.current_track_id = None;
                st.last_tick = None;
                st.last_position_ms = 0;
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
            st.scrobble_state = ScrobbleState::Idle;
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

        let label = format!("{} — {}", track.artist, track.title);

        if !st.now_playing_sent {
            st.now_playing_sent = true;
            let token = st.creds.token.clone();
            let telemetry = self.telemetry.clone();
            let np_label = label.clone();
            let payload = build_payload(
                "playing_now",
                &track.artist,
                &track.title,
                &track.album,
                snap.duration_ms,
                None,
            );
            std::thread::spawn(move || {
                let _ = submit_blocking(&token, &payload, false, np_label, telemetry);
            });
        }

        if let Some(threshold_ms) = scrobble_threshold_ms(snap.duration_ms) {
            let can_send = match st.scrobble_state {
                ScrobbleState::Idle => true,
                ScrobbleState::RetryAfter(at) => now >= at,
                ScrobbleState::InFlight | ScrobbleState::Sent => false,
            };
            if can_send && st.accumulated_play_ms >= threshold_ms {
                st.scrobble_state = ScrobbleState::InFlight;
                let token = st.creds.token.clone();
                let telemetry = self.telemetry.clone();
                let inner_ref = self.inner.clone();
                let track_id_owned = track.id.clone();
                let payload = build_payload(
                    "single",
                    &track.artist,
                    &track.title,
                    &track.album,
                    snap.duration_ms,
                    Some(st.started_at_unix),
                );
                std::thread::spawn(move || {
                    let outcome = submit_blocking(&token, &payload, true, label, telemetry);
                    let mut guard = inner_ref.lock();
                    if guard.current_track_id.as_deref() == Some(track_id_owned.as_str()) {
                        guard.scrobble_state = match outcome {
                            SubmitOutcome::Ok | SubmitOutcome::ClientError => ScrobbleState::Sent,
                            SubmitOutcome::RetryableError => {
                                ScrobbleState::RetryAfter(Instant::now() + Duration::from_secs(15))
                            }
                        };
                    }
                });
            }
        }
    }
}

enum SubmitOutcome {
    Ok,
    ClientError,
    RetryableError,
}

fn submit_blocking(
    token: &str,
    payload: &Value,
    is_scrobble: bool,
    label: String,
    telemetry: Arc<Mutex<LbTelemetry>>,
) -> SubmitOutcome {
    let client = match blocking_client() {
        Ok(c) => c,
        Err(err) => {
            eprintln!("[Era ListenBrainz] {err}");
            telemetry.lock().last_error = Some(err);
            return SubmitOutcome::RetryableError;
        }
    };

    let mut last_err = String::new();
    let mut retryable = true;
    for attempt in 0..2 {
        match client
            .post(LB_SUBMIT_URL)
            .header("Authorization", format!("Token {token}"))
            .json(payload)
            .send()
        {
            Ok(resp) => {
                let status = resp.status();
                if status.is_success() {
                    let mut t = telemetry.lock();
                    t.last_error = None;
                    if is_scrobble {
                        t.scrobble_count = t.scrobble_count.saturating_add(1);
                        t.last_scrobble = Some(label);
                    } else {
                        t.last_now_playing = Some(label);
                    }
                    return SubmitOutcome::Ok;
                }
                let body = resp.text().unwrap_or_default();
                let parsed_msg = serde_json::from_str::<Value>(&body)
                    .ok()
                    .and_then(|v| {
                        v.get("error")
                            .or_else(|| v.get("message"))
                            .and_then(|s| s.as_str())
                            .map(|s| s.trim().to_string())
                    })
                    .filter(|s| !s.is_empty());
                let detail = parsed_msg.unwrap_or_else(|| {
                    body.trim().chars().take(240).collect::<String>()
                });
                last_err = if detail.is_empty() {
                    format!("HTTP {status}")
                } else {
                    detail
                };
                retryable = status.is_server_error() || status.as_u16() == 429;
                if attempt == 0 && status.is_server_error() {
                    std::thread::sleep(Duration::from_millis(400));
                    continue;
                }
                break;
            }
            Err(e) => {
                retryable = true;
                last_err = if crate::i18n::is_english() {
                    format!("Network error: {e}")
                } else {
                    format!("Ошибка сети: {e}")
                };
                if attempt == 0 {
                    std::thread::sleep(Duration::from_millis(400));
                    continue;
                }
                break;
            }
        }
    }

    eprintln!("[Era ListenBrainz] {last_err}");
    telemetry.lock().last_error = Some(last_err);
    if retryable {
        SubmitOutcome::RetryableError
    } else {
        SubmitOutcome::ClientError
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playing_now_payload_omits_listened_at() {
        let p = build_payload("playing_now", "Polyphia", "Playing God", "Remember That You Will Die", 206_000, None);
        assert_eq!(p["listen_type"], "playing_now");
        let item = &p["payload"][0];
        assert!(item.get("listened_at").is_none());
        assert_eq!(item["track_metadata"]["artist_name"], "Polyphia");
        assert_eq!(item["track_metadata"]["track_name"], "Playing God");
        assert_eq!(item["track_metadata"]["release_name"], "Remember That You Will Die");
        assert_eq!(item["track_metadata"]["additional_info"]["duration_ms"], 206_000);
    }

    #[test]
    fn single_payload_includes_listened_at_and_metadata() {
        let p = build_payload("single", "Artist", "Title", "Unknown Album", 0, Some(1_700_000_000));
        assert_eq!(p["listen_type"], "single");
        let item = &p["payload"][0];
        assert_eq!(item["listened_at"], 1_700_000_000);
        assert!(item["track_metadata"].get("release_name").is_none());
        assert!(item["track_metadata"]["additional_info"].get("duration_ms").is_none());
        assert_eq!(item["track_metadata"]["additional_info"]["media_player"], "Era");
    }

    #[test]
    fn threshold_handles_short_normal_long_and_unknown_durations() {
        assert_eq!(scrobble_threshold_ms(15_000), None);
        assert_eq!(scrobble_threshold_ms(29_999), None);
        assert_eq!(scrobble_threshold_ms(30_000), Some(15_000));
        assert_eq!(scrobble_threshold_ms(180_000), Some(90_000));
        assert_eq!(scrobble_threshold_ms(600_000), Some(240_000));
        assert_eq!(scrobble_threshold_ms(0), Some(240_000));
    }
}
