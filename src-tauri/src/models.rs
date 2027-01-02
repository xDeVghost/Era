use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Track {
    pub id: String,
    pub path: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_artist: String,
    pub genre: String,
    pub year: Option<i32>,
    pub track_number: Option<u32>,
    pub disc_number: Option<u32>,
    pub duration_ms: u64,
    pub codec: String,
    pub bitrate_kbps: u32,
    pub sample_rate: u32,
    pub bit_depth: Option<u16>,
    pub channels: u16,
    pub replaygain_track_db: Option<f32>,
    pub replaygain_album_db: Option<f32>,
    pub cover_hash: Option<String>,
    pub cover_path: Option<String>,
    pub accent_color: String,
    pub surface_color: String,
    pub provider_id: String,
    pub date_added: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Album {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub year: Option<i32>,
    pub track_count: u32,
    pub total_duration_ms: u64,
    pub cover_path: Option<String>,
    pub accent_color: String,
    pub surface_color: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Playlist {
    pub id: String,
    pub name: String,
    pub track_count: u32,
    pub cover_paths: Vec<String>,
    #[serde(default)]
    pub custom_cover_path: Option<String>,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioDeviceInfo {
    pub id: String,
    pub name: String,
    pub is_default: bool,
    pub supports_exclusive: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AudioPathInfo {
    pub codec: String,
    pub bitrate_kbps: u32,
    pub sample_rate: u32,
    pub bit_depth: Option<u16>,
    pub channels: u16,
    pub output_mode: String,
    pub output_sample_rate: u32,
    pub output_bit_depth: u16,
    pub dsp_bypassed: bool,
    pub fallback_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioSettings {
    pub device_id: Option<String>,
    pub exclusive_mode: bool,
    pub bit_perfect_bypass: bool,
    pub replaygain_mode: String, // "off" | "track" | "album"
    pub preamp_db: f32,
    pub crossfade_enabled: bool,
    pub crossfade_secs: f32,
    pub speed: f32,
    pub pitch: f32,
    pub eq_enabled: bool,
    pub eq_bands: [f32; 10],
    pub volume: f32,
}

impl Default for AudioSettings {
    fn default() -> Self {
        Self {
            device_id: None,
            exclusive_mode: false,
            bit_perfect_bypass: true,
            replaygain_mode: "off".to_string(),
            preamp_db: 0.0,
            crossfade_enabled: false,
            crossfade_secs: 4.0,
            speed: 1.0,
            pitch: 1.0,
            eq_enabled: false,
            eq_bands: [0.0; 10],
            volume: 0.8,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, Default)]
pub struct AudioEnergy {
    pub low: f32,
    pub mid: f32,
    pub high: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlaybackSnapshot {
    pub state: String, // "stopped" | "playing" | "paused"
    pub current_track: Option<Track>,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub queue: Vec<Track>,
    pub queue_index: usize,
    pub shuffle: bool,
    pub repeat: String, // "off" | "all" | "one"
    pub automix: bool,
    pub audio_path: AudioPathInfo,
    pub energy: AudioEnergy,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LyricLine {
    pub time_ms: Option<u64>,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LyricsResponse {
    pub synced: bool,
    pub source: String, // "lrc" | "embedded" | "none"
    pub lines: Vec<LyricLine>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TagUpdate {
    pub track_id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_artist: String,
    pub genre: String,
    pub year: Option<i32>,
    pub track_number: Option<u32>,
    pub disc_number: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanProgress {
    pub scanning: bool,
    pub scanned: usize,
    pub total: usize,
    pub current_file: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoverSyncProgress {
    pub syncing: bool,
    pub processed: usize,
    pub total: usize,
    pub found: usize,
    pub current_album: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoverSyncSummary {
    pub total: usize,
    pub found: usize,
    pub skipped: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WallhavenWallpaper {
    pub id: String,
    pub path: String,
    pub thumb_url: String,
    pub resolution: String,
    pub width: u32,
    pub height: u32,
}

fn default_wallhaven_query() -> String {
    "pixel art".to_string()
}

fn default_wallhaven_tags() -> Vec<String> {
    vec![
        "pixel art".to_string(),
        "lofi".to_string(),
        "cyberpunk".to_string(),
        "night city".to_string(),
        "anime landscape".to_string(),
        "synthwave".to_string(),
    ]
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderInfo {
    pub id: String,
    pub display_name: String,
    pub status: String, // "active" | "planned"
    pub supports_lossless: bool,
    pub description: String,
}

fn default_true() -> bool {
    true
}

fn default_server_label() -> String {
    crate::i18n::tr("Сервер", "Server").to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub language: String,      // "ru" | "en"
    pub minimize_to_tray: bool,
    #[serde(default = "default_true")]
    pub prevent_sleep: bool,
    #[serde(default = "default_true")]
    pub online_lyrics: bool,
    #[serde(default)]
    pub sample_track_hidden: bool,
    #[serde(default)]
    pub restore_last_track: bool,
    pub theme: String, // "light" | "dark" | "system"
    pub dynamic_mini_player_tint: bool,
    pub background_mode: String, // "pixelart" | "wallhaven" | "custom" | "cover-blur"
    pub pixelart_biome: String,  // "auto" | "sunset-ocean" | "night-lantern" | "moonlit-coast" | "golden-meadow" | "summer-tree" | "night-canal"
    pub pixelart_tint_to_cover: bool,
    pub pixelart_audio_reactive: bool,
    pub custom_background_path: Option<String>,
    #[serde(default = "default_wallhaven_query")]
    pub wallhaven_query: String,
    #[serde(default = "default_wallhaven_tags")]
    pub wallhaven_tags: Vec<String>,
    pub album_sort_by: String,
    pub album_sort_asc: bool,
    pub track_sort_by: String,
    pub track_sort_asc: bool,
    // Sources & integrations (all disabled by default)
    pub subsonic_enabled: bool,
    pub subsonic_url: String,
    pub subsonic_username: String,
    #[serde(default = "default_server_label")]
    pub subsonic_label: String,
    pub discord_enabled: bool,
    pub discord_client_id: String,
    pub lastfm_enabled: bool,
    pub lastfm_api_key: String,
    pub lastfm_username: String,
    pub listenbrainz_enabled: bool,
    pub listenbrainz_username: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            language: "ru".to_string(),
            minimize_to_tray: false,
            prevent_sleep: true,
            online_lyrics: true,
            sample_track_hidden: false,
            restore_last_track: false,
            theme: "light".to_string(),
            dynamic_mini_player_tint: true,
            background_mode: "pixelart".to_string(),
            pixelart_biome: "auto".to_string(),
            pixelart_tint_to_cover: false,
            pixelart_audio_reactive: true,
            custom_background_path: None,
            wallhaven_query: default_wallhaven_query(),
            wallhaven_tags: default_wallhaven_tags(),
            album_sort_by: "title".to_string(),
            album_sort_asc: true,
            track_sort_by: "title".to_string(),
            track_sort_asc: true,
            subsonic_enabled: false,
            subsonic_url: String::new(),
            subsonic_username: String::new(),
            subsonic_label: default_server_label(),
            discord_enabled: false,
            discord_client_id: String::new(),
            lastfm_enabled: false,
            lastfm_api_key: String::new(),
            lastfm_username: String::new(),
            listenbrainz_enabled: false,
            listenbrainz_username: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArtistDetail {
    pub name: String,
    pub albums: Vec<Album>,
    pub tracks: Vec<Track>,
    pub total_duration_ms: u64,
    pub accent_color: String,
    pub surface_color: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubsonicSearchResult {
    pub albums: Vec<Album>,
    pub tracks: Vec<Track>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LastFmStatus {
    pub connected: bool,
    pub username: String,
    pub api_key: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ListenBrainzStatus {
    pub connected: bool,
    pub username: String,
    pub scrobble_count: u32,
    pub last_scrobble: Option<String>,
    pub last_now_playing: Option<String>,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CastDevice {
    pub id: String,
    pub name: String,
    pub protocol: String, // "dlna" | "chromecast"
    pub host: String,
    pub port: u16,
    pub model: Option<String>,
    #[serde(default)]
    pub control_url: Option<String>,
    #[serde(default)]
    pub rendering_control_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CastStatus {
    pub active: bool,
    pub device: Option<CastDevice>,
    pub state: String, // "stopped" | "playing" | "paused" | "buffering"
    pub position_ms: u64,
    pub duration_ms: u64,
    pub volume: f32,
    pub track: Option<Track>,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateCheckResult {
    pub current_version: String,
    pub latest_version: Option<String>,
    pub update_available: bool,
    pub no_releases_yet: bool,
    pub release_name: Option<String>,
    pub release_notes: Option<String>,
    pub release_url: String,
    pub published_at: Option<String>,
    pub asset_name: Option<String>,
    pub asset_url: Option<String>,
    pub asset_size: Option<u64>,
    pub checksum_url: Option<String>,
    pub can_install_in_app: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateProgress {
    pub stage: String, // "downloading" | "verifying" | "installing" | "done" | "error"
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub percent: f32,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateInstallResult {
    pub launched: bool,
    pub will_exit: bool,
    pub saved_path: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedPlaybackSession {
    pub queue: Vec<Track>,
    pub queue_index: usize,
    pub shuffle: bool,
    pub repeat: String,
    pub automix: bool,
}

impl Default for CastStatus {
    fn default() -> Self {
        Self {
            active: false,
            device: None,
            state: "stopped".to_string(),
            position_ms: 0,
            duration_ms: 0,
            volume: 0.8,
            track: None,
            last_error: None,
        }
    }
}

pub fn make_album_id(album_artist: &str, album: &str) -> String {
    let aa = album_artist.trim().to_lowercase();
    let al = album.trim().to_lowercase();
    format!("{}::{}", aa, al)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_settings_deserializes_legacy_json_with_defaults() {
        let legacy = r#"{"theme":"dark","background_mode":"pixelart"}"#;
        let parsed: AppSettings = serde_json::from_str(legacy).unwrap();
        assert_eq!(parsed.theme, "dark");
        assert_eq!(parsed.language, "ru");
        assert!(!parsed.minimize_to_tray);
        assert!(parsed.prevent_sleep);
        assert!(parsed.online_lyrics);
        assert!(!parsed.subsonic_enabled);
        assert!(!parsed.discord_enabled);
        assert!(!parsed.lastfm_enabled);
        assert!(!parsed.listenbrainz_enabled);
    }
}
