export interface Track {
  id: string;
  path: string;
  title: string;
  artist: string;
  album: string;
  album_artist: string;
  genre: string;
  year: number | null;
  track_number: number | null;
  disc_number: number | null;
  duration_ms: number;
  codec: string;
  bitrate_kbps: number;
  sample_rate: number;
  bit_depth: number | null;
  channels: number;
  replaygain_track_db: number | null;
  replaygain_album_db: number | null;
  cover_hash: string | null;
  cover_path: string | null;
  accent_color: string;
  surface_color: string;
  provider_id: string;
  date_added: number;
}

export interface Album {
  id: string;
  title: string;
  artist: string;
  year: number | null;
  track_count: number;
  total_duration_ms: number;
  cover_path: string | null;
  accent_color: string;
  surface_color: string;
}

export interface Playlist {
  id: string;
  name: string;
  track_count: number;
  cover_paths: string[];
  custom_cover_path?: string | null;
  created_at: number;
}

export interface AudioDeviceInfo {
  id: string;
  name: string;
  is_default: boolean;
  supports_exclusive: boolean;
}

export interface AudioPathInfo {
  codec: string;
  bitrate_kbps: number;
  sample_rate: number;
  bit_depth: number | null;
  channels: number;
  output_mode: string;
  output_sample_rate: number;
  output_bit_depth: number;
  dsp_bypassed: boolean;
  fallback_reason: string | null;
}

export interface AudioSettings {
  device_id: string | null;
  exclusive_mode: boolean;
  bit_perfect_bypass: boolean;
  replaygain_mode: "off" | "track" | "album";
  preamp_db: number;
  crossfade_enabled: boolean;
  crossfade_secs: number;
  speed: number;
  pitch: number;
  eq_enabled: boolean;
  eq_bands: number[];
  volume: number;
}

export interface AudioEnergy {
  low: number;
  mid: number;
  high: number;
}

export interface PlaybackSnapshot {
  state: "stopped" | "playing" | "paused";
  current_track: Track | null;
  position_ms: number;
  duration_ms: number;
  queue: Track[];
  queue_index: number;
  shuffle: boolean;
  repeat: "off" | "all" | "one";
  automix: boolean;
  audio_path: AudioPathInfo;
  energy: AudioEnergy;
}

export interface LyricLine {
  time_ms: number | null;
  text: string;
}

export interface LyricsResponse {
  synced: boolean;
  source: "lrc" | "embedded" | "lrclib" | "none";
  lines: LyricLine[];
}

export interface TagUpdate {
  track_id: string;
  title: string;
  artist: string;
  album: string;
  album_artist: string;
  genre: string;
  year: number | null;
  track_number: number | null;
  disc_number: number | null;
}

export interface ScanProgress {
  scanning: boolean;
  scanned: number;
  total: number;
  current_file: string;
}

export interface CoverSyncProgress {
  syncing: boolean;
  processed: number;
  total: number;
  found: number;
  current_album: string;
}

export interface CoverSyncSummary {
  total: number;
  found: number;
  skipped: number;
}

export interface WallhavenWallpaper {
  id: string;
  path: string;
  thumb_url: string;
  resolution: string;
  width: number;
  height: number;
}

export interface ProviderInfo {
  id: string;
  display_name: string;
  status: "active" | "planned";
  supports_lossless: boolean;
  description: string;
}

export type BiomeId =
  | "auto"
  | "sunset-ocean"
  | "night-lantern"
  | "moonlit-coast"
  | "golden-meadow"
  | "summer-tree"
  | "night-canal";

export interface AppSettings {
  language: "ru" | "en";
  minimize_to_tray: boolean;
  prevent_sleep: boolean;
  online_lyrics: boolean;
  sample_track_hidden: boolean;
  restore_last_track: boolean;
  theme: "light" | "dark" | "system";
  dynamic_mini_player_tint: boolean;
  background_mode: "pixelart" | "wallhaven" | "custom" | "cover-blur";
  pixelart_biome: BiomeId;
  pixelart_tint_to_cover: boolean;
  pixelart_audio_reactive: boolean;
  custom_background_path: string | null;
  wallhaven_query: string;
  wallhaven_tags: string[];
  album_sort_by: "title" | "artist" | "year" | "date_added";
  album_sort_asc: boolean;
  track_sort_by: "title" | "artist" | "album" | "year" | "date_added" | "duration";
  track_sort_asc: boolean;
  subsonic_enabled: boolean;
  subsonic_url: string;
  subsonic_username: string;
  subsonic_label: string;
  discord_enabled: boolean;
  discord_client_id: string;
  lastfm_enabled: boolean;
  lastfm_api_key: string;
  lastfm_username: string;
  listenbrainz_enabled: boolean;
  listenbrainz_username: string;
}

export interface ArtistDetail {
  name: string;
  albums: Album[];
  tracks: Track[];
  total_duration_ms: number;
  accent_color: string;
  surface_color: string;
}

export interface SubsonicSearchResult {
  albums: Album[];
  tracks: Track[];
}

export interface LastFmStatus {
  connected: boolean;
  username: string;
  api_key: string;
}

export interface ListenBrainzStatus {
  connected: boolean;
  username: string;
  scrobble_count: number;
  last_scrobble: string | null;
  last_now_playing: string | null;
  last_error: string | null;
}

export interface CastDevice {
  id: string;
  name: string;
  protocol: "dlna" | "chromecast";
  host: string;
  port: number;
  model: string | null;
  control_url: string | null;
  rendering_control_url: string | null;
}

export interface CastStatus {
  active: boolean;
  device: CastDevice | null;
  state: "stopped" | "playing" | "paused" | "buffering";
  position_ms: number;
  duration_ms: number;
  volume: number;
  track: Track | null;
  last_error: string | null;
}

export interface UpdateCheckResult {
  current_version: string;
  latest_version: string | null;
  update_available: boolean;
  no_releases_yet: boolean;
  release_name: string | null;
  release_notes: string | null;
  release_url: string;
  published_at: string | null;
  asset_name: string | null;
  asset_url: string | null;
  asset_size: number | null;
  checksum_url: string | null;
  can_install_in_app: boolean;
}

export interface UpdateProgress {
  stage: "downloading" | "verifying" | "installing" | "done" | "error";
  downloaded_bytes: number;
  total_bytes: number | null;
  percent: number;
  message: string | null;
}

export interface UpdateInstallResult {
  launched: boolean;
  will_exit: boolean;
  saved_path: string;
  message: string;
}
