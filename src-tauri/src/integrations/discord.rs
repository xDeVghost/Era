use crate::models::PlaybackSnapshot;
use discord_rich_presence::{activity, DiscordIpc, DiscordIpcClient};
use std::sync::mpsc::{self, Sender};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const DEFAULT_DISCORD_CLIENT_ID: &str = "1587872037613998244";

fn resolve_client_id(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        DEFAULT_DISCORD_CLIENT_ID.to_string()
    } else {
        trimmed.to_string()
    }
}

enum DiscordCmd {
    Configure { enabled: bool, client_id: String },
    Snapshot(PlaybackSnapshot),
}

pub struct DiscordPresence {
    tx: Sender<DiscordCmd>,
}

impl DiscordPresence {
    pub fn new(initial_enabled: bool, initial_client_id: String) -> Self {
        let (tx, rx) = mpsc::channel();
        thread::Builder::new()
            .name("era-discord-presence".to_string())
            .spawn(move || discord_loop(rx, initial_enabled, initial_client_id))
            .expect("Failed to spawn Discord presence thread");
        Self { tx }
    }

    pub fn configure(&self, enabled: bool, client_id: String) {
        let _ = self.tx.send(DiscordCmd::Configure { enabled, client_id });
    }

    pub fn update(&self, snap: &PlaybackSnapshot) {
        let _ = self.tx.send(DiscordCmd::Snapshot(snap.clone()));
    }
}

/// Discord Rich Presence requires details/state strings to be 2..=128 bytes.
fn sanitize_discord_text(raw: &str, fallback: &str) -> String {
    let trimmed = raw.trim();
    let mut s = if trimmed.is_empty() {
        fallback.to_string()
    } else {
        trimmed.to_string()
    };
    if s.chars().count() < 2 {
        s.push(' ');
    }
    if s.len() > 128 {
        let mut end = 128;
        while end > 0 && !s.is_char_boundary(end) {
            end -= 1;
        }
        s.truncate(end);
    }
    s
}

fn discord_loop(rx: mpsc::Receiver<DiscordCmd>, mut enabled: bool, initial_client_id: String) {
    let mut client_id = resolve_client_id(&initial_client_id);
    let mut client: Option<DiscordIpcClient> = None;
    let mut last_track_id = String::new();
    let mut last_state = String::new();
    let mut last_title = String::new();
    let mut last_start_epoch_sec: i64 = 0;
    let mut next_connect_retry = Instant::now();

    while let Ok(first_cmd) = rx.recv() {
        // Coalesce bursty snapshots to act on the latest state
        let mut cmd = first_cmd;
        while let Ok(newer) = rx.try_recv() {
            match (&cmd, &newer) {
                (DiscordCmd::Snapshot(_), DiscordCmd::Snapshot(_)) => cmd = newer,
                _ => {
                    // Process configure immediately
                    if let DiscordCmd::Configure {
                        enabled: new_en,
                        client_id: new_id,
                    } = newer
                    {
                        let resolved = resolve_client_id(&new_id);
                        let id_changed = resolved != client_id;
                        enabled = new_en;
                        client_id = resolved;
                        last_track_id.clear();
                        last_state.clear();
                        last_title.clear();
                        next_connect_retry = Instant::now();
                        if !enabled || id_changed {
                            if let Some(mut c) = client.take() {
                                let _ = c.clear_activity();
                                let _ = c.close();
                            }
                        }
                        continue;
                    }
                    cmd = newer;
                }
            }
        }

        match cmd {
            DiscordCmd::Configure {
                enabled: new_en,
                client_id: new_id,
            } => {
                let resolved = resolve_client_id(&new_id);
                let id_changed = resolved != client_id;
                enabled = new_en;
                client_id = resolved;
                last_track_id.clear();
                last_state.clear();
                last_title.clear();
                next_connect_retry = Instant::now();
                if !enabled || id_changed {
                    if let Some(mut c) = client.take() {
                        let _ = c.clear_activity();
                        let _ = c.close();
                    }
                }
            }
            DiscordCmd::Snapshot(snap) => {
                if !enabled || client_id.is_empty() {
                    continue;
                }

                let is_playing = snap.state == "playing";
                let track = match snap.current_track.as_ref() {
                    Some(t) if is_playing || snap.state == "paused" => t,
                    _ => {
                        if last_state != "STOPPED" {
                            if let Some(c) = client.as_mut() {
                                let _ = c.clear_activity();
                            }
                            last_track_id.clear();
                            last_state = "STOPPED".to_string();
                            last_title.clear();
                        }
                        continue;
                    }
                };

                let now_ms = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_millis() as i64)
                    .unwrap_or(0);
                let start_epoch_sec = (now_ms - snap.position_ms as i64) / 1000;
                let seek_jumped = is_playing && (start_epoch_sec - last_start_epoch_sec).abs() >= 3;
                let unchanged = track.id == last_track_id
                    && snap.state == last_state
                    && track.title == last_title
                    && !seek_jumped;
                if unchanged {
                    continue;
                }

                if client.is_none() {
                    if Instant::now() < next_connect_retry {
                        continue;
                    }
                    let mut c = DiscordIpcClient::new(&client_id);
                    if c.connect().is_ok() {
                        client = Some(c);
                    } else {
                        // Backoff 15s when Discord desktop isn't running
                        next_connect_retry = Instant::now() + Duration::from_secs(15);
                        continue;
                    }
                }

                let raw_state = if track.album.trim().is_empty() {
                    track.artist.clone()
                } else {
                    format!("{} — {}", track.artist, track.album)
                };
                let details = sanitize_discord_text(&track.title, "Era");
                let state_text = sanitize_discord_text(&raw_state, "Unknown Artist");

                let mut act = activity::Activity::new()
                    .activity_type(activity::ActivityType::Listening)
                    .details(&details)
                    .state(&state_text);

                if is_playing {
                    let start_s = start_epoch_sec;
                    let mut ts = activity::Timestamps::new().start(start_s);
                    if snap.duration_ms > 0 {
                        let end_s = start_s + (snap.duration_ms / 1000) as i64;
                        ts = ts.end(end_s);
                    }
                    act = act.timestamps(ts);
                }

                let ok = client
                    .as_mut()
                    .map(|c| c.set_activity(act).is_ok())
                    .unwrap_or(false);

                if ok {
                    last_track_id = track.id.clone();
                    last_state = snap.state.clone();
                    last_title = track.title.clone();
                    last_start_epoch_sec = start_epoch_sec;
                } else {
                    if let Some(mut c) = client.take() {
                        let _ = c.close();
                    }
                    last_track_id.clear();
                    last_state.clear();
                    last_title.clear();
                    next_connect_retry = Instant::now() + Duration::from_secs(15);
                }
            }
        }
    }

    if let Some(mut c) = client.take() {
        let _ = c.clear_activity();
        let _ = c.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_client_id_falls_back_to_default() {
        assert_eq!(resolve_client_id(""), DEFAULT_DISCORD_CLIENT_ID);
        assert_eq!(resolve_client_id("   "), DEFAULT_DISCORD_CLIENT_ID);
        assert_eq!(resolve_client_id(" 12345 "), "12345");
    }

    #[test]
    fn sanitize_discord_text_enforces_bounds_and_utf8() {
        assert_eq!(sanitize_discord_text("", "Fallback"), "Fallback");
        assert_eq!(sanitize_discord_text("X", "Fallback"), "X ");
        let long_ru = "Я".repeat(100); // 200 bytes UTF-8
        let trimmed = sanitize_discord_text(&long_ru, "Fallback");
        assert!(trimmed.len() <= 128);
        assert!(std::str::from_utf8(trimmed.as_bytes()).is_ok());
    }
}
