use crate::models::PlaybackSnapshot;
use crate::platform::MediaAction;
use souvlaki::{
    MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig,
};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub struct PlatformMediaControls {
    controls: MediaControls,
    last_track_key: Option<String>,
    last_state: String,
    last_progress_update: Instant,
    last_reported_pos_ms: u64,
}

unsafe impl Send for PlatformMediaControls {}

impl PlatformMediaControls {
    pub fn new(
        hwnd: Option<*mut std::ffi::c_void>,
        dispatch: Arc<dyn Fn(MediaAction) + Send + Sync>,
    ) -> Result<Self, String> {
        let config = PlatformConfig {
            dbus_name: "era_player",
            display_name: "Era",
            hwnd,
        };
        let mut controls = MediaControls::new(config)
            .map_err(|e| format!("MediaControls init failed: {e:?}"))?;

        controls
            .attach(move |event: MediaControlEvent| match event {
                MediaControlEvent::Play => dispatch(MediaAction::Play),
                MediaControlEvent::Pause => dispatch(MediaAction::Pause),
                MediaControlEvent::Toggle => dispatch(MediaAction::TogglePlayPause),
                MediaControlEvent::Next => dispatch(MediaAction::Next),
                MediaControlEvent::Previous => dispatch(MediaAction::Prev),
                MediaControlEvent::Stop => dispatch(MediaAction::Stop),
                MediaControlEvent::SetPosition(pos) => {
                    dispatch(MediaAction::SeekTo(pos.0.as_millis() as u64));
                }
                _ => {}
            })
            .map_err(|e| format!("MediaControls attach failed: {e:?}"))?;

        Ok(Self {
            controls,
            last_track_key: None,
            last_state: String::new(),
            last_progress_update: Instant::now() - Duration::from_secs(10),
            last_reported_pos_ms: 0,
        })
    }

    pub fn update(&mut self, snap: &PlaybackSnapshot) {
        let track_key = snap.current_track.as_ref().map(|t| {
            format!(
                "{}|{}|{}|{}|{}",
                t.id,
                t.title,
                t.artist,
                t.album,
                t.cover_path.as_deref().unwrap_or("")
            )
        });

        let track_changed = track_key != self.last_track_key;
        if track_changed {
            if let Some(track) = &snap.current_track {
                // souvlaki 0.8.3 on Windows calls `url.trim_start_matches("file://")`
                // and passes the result directly to WinRT `StorageFile::GetFileFromPathAsync`.
                // It MUST be `file://C:\path\to\cover.jpg` (NO extra third slash!).
                let cover_url = track.cover_path.as_ref().and_then(|p| {
                    if std::path::Path::new(p).is_file() {
                        Some(format!("file://{p}"))
                    } else {
                        None
                    }
                });

                let dur = if snap.duration_ms > 0 {
                    Some(Duration::from_millis(snap.duration_ms))
                } else {
                    None
                };

                let res = self.controls.set_metadata(MediaMetadata {
                    title: Some(&track.title),
                    artist: Some(&track.artist),
                    album: Some(&track.album),
                    duration: dur,
                    cover_url: cover_url.as_deref(),
                });

                if let Err(err) = res {
                    eprintln!("[Era SMTC] set_metadata with cover failed: {err:?}; retrying without cover");
                    if let Err(err2) = self.controls.set_metadata(MediaMetadata {
                        title: Some(&track.title),
                        artist: Some(&track.artist),
                        album: Some(&track.album),
                        duration: dur,
                        cover_url: None,
                    }) {
                        eprintln!("[Era SMTC] set_metadata fallback failed: {err2:?}");
                    }
                }
            }
            self.last_track_key = track_key;
        }

        let state_changed = snap.state != self.last_state;
        let seek_jump = snap.position_ms.abs_diff(self.last_reported_pos_ms) > 1500;
        let tick_due = self.last_progress_update.elapsed() >= Duration::from_millis(900);

        if track_changed || state_changed || seek_jump || (snap.state == "playing" && tick_due) {
            let pos = Some(MediaPosition(Duration::from_millis(snap.position_ms)));
            let pb = match snap.state.as_str() {
                "playing" => MediaPlayback::Playing { progress: pos },
                "paused" => MediaPlayback::Paused { progress: pos },
                _ => MediaPlayback::Stopped,
            };
            if let Err(err) = self.controls.set_playback(pb) {
                eprintln!("[Era SMTC] set_playback failed: {err:?}");
            }
            self.last_state = snap.state.clone();
            self.last_reported_pos_ms = snap.position_ms;
            self.last_progress_update = Instant::now();
        }
    }
}
