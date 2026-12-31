use crate::audio::engine::{AudioEngine, EngineCommand};
use crate::audio::output::list_output_devices;
use crate::backgrounds::wallhaven;
use crate::cast::CastManager;
use crate::db::Database;
use crate::integrations::discord::DiscordPresence;
use crate::integrations::lastfm::{self, LastFmTracker};
use crate::integrations::listenbrainz::{self, ListenBrainzTracker};
use crate::library::lyrics::{fetch_online_lyrics_lrclib, load_lyrics_for_track, parse_lrc};
use crate::library::scanner;
use crate::library::tags::write_track_tags;
use crate::models::{
    Album, AppSettings, ArtistDetail, AudioDeviceInfo, AudioSettings, CastDevice, CastStatus,
    LastFmStatus, ListenBrainzStatus, LyricsResponse, PlaybackSnapshot, Playlist, ProviderInfo,
    SubsonicSearchResult, TagUpdate, Track, UpdateCheckResult, UpdateInstallResult,
    WallhavenWallpaper,
};
use crate::platform::sleep::SleepInhibitor;
use crate::providers::{secrets, subsonic, ProviderRegistry};
use crate::updater;
use std::path::Path;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, State};

pub struct AppState {
    pub db: Arc<Database>,
    pub engine: Arc<AudioEngine>,
    pub providers: ProviderRegistry,
    pub discord: Arc<DiscordPresence>,
    pub lastfm: Arc<LastFmTracker>,
    pub listenbrainz: Arc<ListenBrainzTracker>,
    pub sleep: Arc<SleepInhibitor>,
    pub cast: Arc<CastManager>,
}

// ---- Library ----

#[tauri::command]
pub fn get_music_folders(state: State<'_, AppState>) -> Result<Vec<String>, String> {
    state.db.get_folders()
}

#[tauri::command]
pub fn add_music_folder(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
) -> Result<usize, String> {
    state.db.add_folder(&path)?;
    let db = state.db.clone();
    std::thread::spawn(move || {
        let _ = scanner::scan_library(&app, &db);
    });
    Ok(0)
}

#[tauri::command]
pub fn remove_music_folder(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
) -> Result<(), String> {
    state.db.remove_folder(&path)?;
    let db = state.db.clone();
    std::thread::spawn(move || {
        let _ = scanner::scan_library(&app, &db);
    });
    Ok(())
}

#[tauri::command]
pub fn scan_library(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let db = state.db.clone();
    std::thread::spawn(move || {
        let _ = scanner::scan_library(&app, &db);
    });
    Ok(())
}

#[tauri::command]
pub fn hide_sample_track(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let mut settings = state.db.get_app_settings();
    settings.sample_track_hidden = true;
    state.db.set_app_settings(&settings)?;
    if state
        .engine
        .snapshot()
        .current_track
        .as_ref()
        .map(|t| t.provider_id == scanner::SAMPLE_PROVIDER_ID)
        .unwrap_or(false)
    {
        state.engine.send(EngineCommand::ClearQueue);
    }
    state.db.delete_sample_tracks()?;
    let _ = app.emit("library://updated", ());
    Ok(())
}

#[tauri::command]
pub fn restore_sample_track(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let mut settings = state.db.get_app_settings();
    settings.sample_track_hidden = false;
    state.db.set_app_settings(&settings)?;
    scanner::ensure_sample_track(&app, &state.db, true)?;
    let _ = app.emit("library://updated", ());
    Ok(())
}

#[tauri::command]
pub fn get_albums(
    state: State<'_, AppState>,
    sort_by: String,
    ascending: bool,
) -> Result<Vec<Album>, String> {
    state.db.get_albums(&sort_by, ascending)
}

#[tauri::command]
pub fn get_album_tracks(state: State<'_, AppState>, album_id: String) -> Result<Vec<Track>, String> {
    state.db.get_album_tracks(&album_id)
}

#[tauri::command]
pub fn get_tracks(
    state: State<'_, AppState>,
    sort_by: String,
    ascending: bool,
) -> Result<Vec<Track>, String> {
    state.db.get_tracks(&sort_by, ascending)
}

#[tauri::command]
pub fn search_library(state: State<'_, AppState>, query: String) -> Result<Vec<Track>, String> {
    state.db.search(&query)
}

#[tauri::command]
pub fn update_track_tags(state: State<'_, AppState>, update: TagUpdate) -> Result<Track, String> {
    let existing = state
        .db
        .get_track_by_id(&update.track_id)?
        .ok_or_else(|| "Track not found".to_string())?;
    let updated = write_track_tags(&existing, &update)?;
    state.db.update_track_metadata(&updated)?;
    state
        .engine
        .send(EngineCommand::UpdateTrackMetadata(updated.clone()));
    Ok(updated)
}

#[tauri::command]
pub async fn get_track_lyrics(
    state: State<'_, AppState>,
    track_id: String,
) -> Result<LyricsResponse, String> {
    let track = match state.db.get_track_by_id(&track_id)? {
        Some(t) => t,
        None => {
            let from_local = state
                .engine
                .snapshot()
                .current_track
                .filter(|t| t.id == track_id);
            if let Some(t) = from_local {
                t
            } else {
                state
                    .cast
                    .status()
                    .await
                    .track
                    .filter(|t| t.id == track_id)
                    .ok_or_else(|| "Track not found".to_string())?
            }
        }
    };

    // 1. Local .lrc sidecar or embedded LYRICS/USLT tag (local files only)
    if !track.path.starts_with("http://") && !track.path.starts_with("https://") {
        let local = load_lyrics_for_track(Path::new(&track.path));
        if !local.lines.is_empty() {
            return Ok(local);
        }
    }

    // 2. Local SQLite cache (instant & works offline)
    if let Some((_synced, source, content)) = state.db.get_cached_lyrics(&track_id) {
        let mut parsed = parse_lrc(&content);
        if !parsed.lines.is_empty() {
            parsed.source = source;
            return Ok(parsed);
        }
    }

    // 3. Online lookup via LRCLIB (if enabled)
    if state.db.get_app_settings().online_lyrics {
        if let Some((raw, synced)) = fetch_online_lyrics_lrclib(
            &track.artist,
            &track.title,
            &track.album,
            track.duration_ms,
        )
        .await
        {
            let _ = state.db.set_cached_lyrics(&track_id, synced, "lrclib", &raw);
            let mut parsed = parse_lrc(&raw);
            parsed.source = "lrclib".to_string();
            return Ok(parsed);
        }
    }

    Ok(LyricsResponse {
        synced: false,
        source: "none".to_string(),
        lines: Vec::new(),
    })
}

// ---- Playlists ----

#[tauri::command]
pub fn get_playlists(state: State<'_, AppState>) -> Result<Vec<Playlist>, String> {
    state.db.get_playlists()
}

#[tauri::command]
pub fn create_playlist(state: State<'_, AppState>, name: String) -> Result<Playlist, String> {
    state.db.create_playlist(&name)
}

#[tauri::command]
pub fn rename_playlist(state: State<'_, AppState>, id: String, name: String) -> Result<(), String> {
    state.db.rename_playlist(&id, &name)
}

#[tauri::command]
pub fn delete_playlist(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.db.delete_playlist(&id)
}

#[tauri::command]
pub fn get_playlist_tracks(
    state: State<'_, AppState>,
    playlist_id: String,
) -> Result<Vec<Track>, String> {
    state.db.get_playlist_tracks(&playlist_id)
}

#[tauri::command]
pub fn add_to_playlist(
    state: State<'_, AppState>,
    playlist_id: String,
    track_ids: Vec<String>,
) -> Result<(), String> {
    state.db.add_to_playlist(&playlist_id, &track_ids)
}

#[tauri::command]
pub fn remove_from_playlist(
    state: State<'_, AppState>,
    playlist_id: String,
    track_id: String,
) -> Result<(), String> {
    state.db.remove_from_playlist(&playlist_id, &track_id)
}

#[tauri::command]
pub fn reorder_playlist(
    state: State<'_, AppState>,
    playlist_id: String,
    track_ids: Vec<String>,
) -> Result<(), String> {
    state.db.reorder_playlist(&playlist_id, &track_ids)
}

// ---- Playback ----

#[tauri::command]
pub fn play_tracks(state: State<'_, AppState>, tracks: Vec<Track>, start_index: usize) {
    state.engine.send(EngineCommand::PlayTracks {
        tracks,
        start_index,
    });
}

#[tauri::command]
pub fn play_album(
    state: State<'_, AppState>,
    album_id: String,
    start_index: Option<usize>,
    shuffle: Option<bool>,
) -> Result<(), String> {
    let tracks = state.db.get_album_tracks(&album_id)?;
    if let Some(s) = shuffle {
        state.engine.send(EngineCommand::SetShuffle(s));
    }
    state.engine.send(EngineCommand::PlayTracks {
        tracks,
        start_index: start_index.unwrap_or(0),
    });
    Ok(())
}

#[tauri::command]
pub fn toggle_play_pause(state: State<'_, AppState>) {
    state.engine.send(EngineCommand::TogglePlayPause);
}

#[tauri::command]
pub fn next_track(state: State<'_, AppState>) {
    state.engine.send(EngineCommand::Next);
}

#[tauri::command]
pub fn prev_track(state: State<'_, AppState>) {
    state.engine.send(EngineCommand::Prev);
}

#[tauri::command]
pub fn seek_to(state: State<'_, AppState>, position_ms: u64) {
    state.engine.send(EngineCommand::SeekTo(position_ms));
}

#[tauri::command]
pub fn set_volume(state: State<'_, AppState>, volume: f32) -> Result<(), String> {
    state.engine.send(EngineCommand::SetVolume(volume));
    let mut s = state.db.get_audio_settings();
    s.volume = volume.clamp(0.0, 1.0);
    state.db.set_audio_settings(&s)
}

#[tauri::command]
pub fn set_shuffle(state: State<'_, AppState>, shuffle: bool) {
    state.engine.send(EngineCommand::SetShuffle(shuffle));
}

#[tauri::command]
pub fn set_repeat(state: State<'_, AppState>, repeat: String) {
    state.engine.send(EngineCommand::SetRepeat(repeat));
}

#[tauri::command]
pub fn set_automix(state: State<'_, AppState>, automix: bool) {
    state.engine.send(EngineCommand::SetAutomix(automix));
}

#[tauri::command]
pub fn add_to_queue(state: State<'_, AppState>, tracks: Vec<Track>) {
    state.engine.send(EngineCommand::AddToQueue(tracks));
}

#[tauri::command]
pub fn play_next(state: State<'_, AppState>, tracks: Vec<Track>) {
    state.engine.send(EngineCommand::PlayNext(tracks));
}

#[tauri::command]
pub fn remove_from_queue(state: State<'_, AppState>, index: usize) {
    state.engine.send(EngineCommand::RemoveFromQueue(index));
}

#[tauri::command]
pub fn reorder_queue(state: State<'_, AppState>, from: usize, to: usize) {
    state.engine.send(EngineCommand::ReorderQueue { from, to });
}

#[tauri::command]
pub fn clear_queue(state: State<'_, AppState>) {
    state.engine.send(EngineCommand::ClearQueue);
}

#[tauri::command]
pub fn jump_to_queue_index(state: State<'_, AppState>, index: usize) {
    state.engine.send(EngineCommand::JumpToIndex(index));
}

#[tauri::command]
pub fn get_playback_state(state: State<'_, AppState>) -> PlaybackSnapshot {
    state.engine.snapshot()
}

// ---- Audio / Hi-Fi ----

#[tauri::command]
pub fn list_audio_devices() -> Vec<AudioDeviceInfo> {
    list_output_devices()
}

#[tauri::command]
pub fn get_audio_settings(state: State<'_, AppState>) -> AudioSettings {
    state.db.get_audio_settings()
}

#[tauri::command]
pub fn update_audio_settings(
    state: State<'_, AppState>,
    settings: AudioSettings,
) -> Result<(), String> {
    state.db.set_audio_settings(&settings)?;
    state
        .engine
        .send(EngineCommand::UpdateAudioSettings(settings));
    Ok(())
}

// ---- App Settings & Backgrounds ----

#[tauri::command]
pub fn get_app_settings(state: State<'_, AppState>) -> AppSettings {
    state.db.get_app_settings()
}

#[tauri::command]
pub fn update_app_settings(
    state: State<'_, AppState>,
    settings: AppSettings,
) -> Result<(), String> {
    state.sleep.set_enabled(settings.prevent_sleep);
    crate::i18n::set_language(&settings.language);
    state.db.set_app_settings(&settings)
}

#[tauri::command]
pub async fn wallhaven_search(
    query: String,
    sorting: Option<String>,
) -> Result<Vec<WallhavenWallpaper>, String> {
    wallhaven::search_wallpapers(&query, sorting.as_deref()).await
}

#[tauri::command]
pub fn list_providers(state: State<'_, AppState>) -> Vec<ProviderInfo> {
    state.providers.list()
}

#[tauri::command]
pub fn minimize_window(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    use tauri::Manager;
    let win = app
        .get_webview_window("main")
        .ok_or_else(|| "Main window not found".to_string())?;
    if state.db.get_app_settings().minimize_to_tray {
        win.hide().map_err(|e| e.to_string())
    } else {
        win.minimize().map_err(|e| e.to_string())
    }
}

// ---- Artist ----

#[tauri::command]
pub fn get_artist_detail(state: State<'_, AppState>, artist_name: String) -> Result<ArtistDetail, String> {
    state.db.get_artist_detail(&artist_name)
}

// ---- Subsonic / OpenSubsonic ----

fn load_subsonic_creds(db: &Database) -> Result<(String, String, String), String> {
    let s = db.get_app_settings();
    if s.subsonic_url.trim().is_empty() || s.subsonic_username.trim().is_empty() {
        return Err(crate::i18n::tr(
            "Сервер Subsonic не настроен.",
            "Subsonic server is not configured.",
        )
        .to_string());
    }
    let pass = secrets::get_secret(db, "subsonic_password").ok_or_else(|| {
        crate::i18n::tr(
            "Пароль Subsonic не найден. Сохраните данные в настройках.",
            "Subsonic password not found. Please save your credentials in settings.",
        )
        .to_string()
    })?;
    Ok((s.subsonic_url, s.subsonic_username, pass))
}

#[tauri::command]
pub async fn subsonic_test_and_save(
    state: State<'_, AppState>,
    url: String,
    username: String,
    password: String,
    label: String,
) -> Result<String, String> {
    let effective_pass = if password.is_empty() {
        secrets::get_secret(&state.db, "subsonic_password").unwrap_or_default()
    } else {
        password
    };
    let server_info = subsonic::ping(&url, &username, &effective_pass).await?;
    secrets::set_secret(&state.db, "subsonic_password", &effective_pass)?;
    let mut s = state.db.get_app_settings();
    s.subsonic_url = subsonic::normalize_base_url(&url);
    s.subsonic_username = username.trim().to_string();
    s.subsonic_label = if label.trim().is_empty() {
        crate::i18n::tr("Сервер", "Server").to_string()
    } else {
        label.trim().to_string()
    };
    s.subsonic_enabled = true;
    state.db.set_app_settings(&s)?;
    Ok(server_info)
}

#[tauri::command]
pub fn subsonic_disconnect(state: State<'_, AppState>) -> Result<(), String> {
    secrets::delete_secret(&state.db, "subsonic_password");
    let mut s = state.db.get_app_settings();
    s.subsonic_enabled = false;
    s.subsonic_url = String::new();
    s.subsonic_username = String::new();
    state.db.set_app_settings(&s)?;
    Ok(())
}

#[tauri::command]
pub async fn subsonic_get_albums(
    state: State<'_, AppState>,
    list_type: String,
) -> Result<Vec<Album>, String> {
    let (url, user, pass) = load_subsonic_creds(&state.db)?;
    subsonic::get_albums(&url, &user, &pass, &list_type).await
}

#[tauri::command]
pub async fn subsonic_get_album_tracks(
    state: State<'_, AppState>,
    album_id: String,
) -> Result<Vec<Track>, String> {
    let (url, user, pass) = load_subsonic_creds(&state.db)?;
    subsonic::get_album_tracks(&url, &user, &pass, &album_id).await
}

#[tauri::command]
pub async fn subsonic_get_playlists(state: State<'_, AppState>) -> Result<Vec<Playlist>, String> {
    let (url, user, pass) = load_subsonic_creds(&state.db)?;
    subsonic::get_playlists(&url, &user, &pass).await
}

#[tauri::command]
pub async fn subsonic_get_playlist_tracks(
    state: State<'_, AppState>,
    playlist_id: String,
) -> Result<Vec<Track>, String> {
    let (url, user, pass) = load_subsonic_creds(&state.db)?;
    subsonic::get_playlist_tracks(&url, &user, &pass, &playlist_id).await
}

#[tauri::command]
pub async fn subsonic_search(
    state: State<'_, AppState>,
    query: String,
) -> Result<SubsonicSearchResult, String> {
    let (url, user, pass) = load_subsonic_creds(&state.db)?;
    subsonic::search(&url, &user, &pass, &query).await
}

// ---- Discord Rich Presence ----

#[tauri::command]
pub fn discord_update_config(
    state: State<'_, AppState>,
    enabled: bool,
    client_id: String,
) -> Result<(), String> {
    let mut s = state.db.get_app_settings();
    s.discord_enabled = enabled;
    s.discord_client_id = client_id.trim().to_string();
    state.db.set_app_settings(&s)?;
    state.discord.configure(enabled, s.discord_client_id);
    if enabled {
        let snap = state.engine.snapshot();
        state.discord.update(&snap);
    }
    Ok(())
}

// ---- Last.fm Scrobbler ----

#[tauri::command]
pub async fn lastfm_login(
    state: State<'_, AppState>,
    api_key: String,
    api_secret: String,
    username: String,
    password: String,
) -> Result<LastFmStatus, String> {
    let (sk, canon_user) =
        lastfm::authenticate_mobile(&api_key, &api_secret, &username, &password).await?;
    secrets::set_secret(&state.db, "lastfm_api_secret", api_secret.trim())?;
    secrets::set_secret(&state.db, "lastfm_session_key", &sk)?;
    let mut s = state.db.get_app_settings();
    s.lastfm_enabled = true;
    s.lastfm_api_key = api_key.trim().to_string();
    s.lastfm_username = canon_user.clone();
    state.db.set_app_settings(&s)?;
    state
        .lastfm
        .configure(true, s.lastfm_api_key.clone(), api_secret.trim().to_string(), sk);
    Ok(LastFmStatus {
        connected: true,
        username: canon_user,
        api_key: s.lastfm_api_key,
    })
}

#[tauri::command]
pub fn lastfm_logout(state: State<'_, AppState>) -> Result<(), String> {
    secrets::delete_secret(&state.db, "lastfm_session_key");
    let mut s = state.db.get_app_settings();
    s.lastfm_enabled = false;
    s.lastfm_username = String::new();
    state.db.set_app_settings(&s)?;
    state
        .lastfm
        .configure(false, String::new(), String::new(), String::new());
    Ok(())
}

#[tauri::command]
pub fn lastfm_status(state: State<'_, AppState>) -> LastFmStatus {
    let s = state.db.get_app_settings();
    let has_sk = secrets::get_secret(&state.db, "lastfm_session_key").is_some();
    LastFmStatus {
        connected: has_sk && !s.lastfm_username.is_empty(),
        username: s.lastfm_username,
        api_key: s.lastfm_api_key,
    }
}

// ---- ListenBrainz ----

#[tauri::command]
pub async fn listenbrainz_connect(
    state: State<'_, AppState>,
    token: String,
) -> Result<ListenBrainzStatus, String> {
    let trimmed = token.trim().to_string();
    let username = listenbrainz::validate_token(&trimmed).await?;
    secrets::set_secret(&state.db, "listenbrainz_token", &trimmed)?;
    let mut s = state.db.get_app_settings();
    s.listenbrainz_enabled = true;
    s.listenbrainz_username = username.clone();
    state.db.set_app_settings(&s)?;
    state.listenbrainz.configure(true, trimmed);
    let snap = state.engine.snapshot();
    state.listenbrainz.on_snapshot(&snap);
    let tel = state.listenbrainz.telemetry();
    Ok(ListenBrainzStatus {
        connected: true,
        username,
        scrobble_count: tel.scrobble_count,
        last_scrobble: tel.last_scrobble,
        last_now_playing: tel.last_now_playing,
        last_error: tel.last_error,
    })
}

#[tauri::command]
pub fn listenbrainz_disconnect(state: State<'_, AppState>) -> Result<(), String> {
    secrets::delete_secret(&state.db, "listenbrainz_token");
    let mut s = state.db.get_app_settings();
    s.listenbrainz_enabled = false;
    s.listenbrainz_username = String::new();
    state.db.set_app_settings(&s)?;
    state.listenbrainz.configure(false, String::new());
    Ok(())
}

#[tauri::command]
pub fn listenbrainz_status(state: State<'_, AppState>) -> ListenBrainzStatus {
    let s = state.db.get_app_settings();
    let has_token = secrets::get_secret(&state.db, "listenbrainz_token").is_some();
    let tel = state.listenbrainz.telemetry();
    ListenBrainzStatus {
        connected: has_token && !s.listenbrainz_username.is_empty(),
        username: s.listenbrainz_username,
        scrobble_count: tel.scrobble_count,
        last_scrobble: tel.last_scrobble,
        last_now_playing: tel.last_now_playing,
        last_error: tel.last_error,
    }
}

// ---- Network Casting (DLNA/UPnP & Chromecast) ----

#[tauri::command]
pub async fn cast_discover(state: State<'_, AppState>) -> Result<Vec<CastDevice>, String> {
    Ok(state.cast.discover().await)
}

#[tauri::command]
pub async fn cast_get_status(state: State<'_, AppState>) -> Result<CastStatus, String> {
    Ok(state.cast.status().await)
}

#[tauri::command]
pub async fn cast_connect(
    app: AppHandle,
    state: State<'_, AppState>,
    device_id: String,
) -> Result<CastStatus, String> {
    let cur_cast = state.cast.status().await;
    let (track, start_pos_ms, vol) = if cur_cast.active && cur_cast.track.is_some() {
        (cur_cast.track, cur_cast.position_ms, cur_cast.volume)
    } else {
        let snap = state.engine.snapshot();
        (
            snap.current_track,
            snap.position_ms,
            state.db.get_audio_settings().volume,
        )
    };
    let status = state
        .cast
        .connect_and_play(&device_id, track, start_pos_ms, vol)
        .await?;
    state.engine.send(EngineCommand::Pause);
    state
        .sleep
        .set_cast_playing(status.active && status.state == "playing");
    let _ = app.emit("cast://state", &status);
    Ok(status)
}

#[tauri::command]
pub async fn cast_play_track(
    app: AppHandle,
    state: State<'_, AppState>,
    track: Track,
) -> Result<CastStatus, String> {
    let status = state.cast.play_track(track).await?;
    state
        .sleep
        .set_cast_playing(status.active && status.state == "playing");
    let _ = app.emit("cast://state", &status);
    Ok(status)
}

#[tauri::command]
pub async fn cast_play_tracks(
    app: AppHandle,
    state: State<'_, AppState>,
    tracks: Vec<Track>,
    start_index: usize,
    shuffle: Option<bool>,
) -> Result<CastStatus, String> {
    let target = state
        .engine
        .cast_load_queue(tracks, start_index, shuffle)
        .ok_or_else(|| {
            crate::i18n::tr("Пустая очередь для трансляции.", "Cast queue is empty.").to_string()
        })?;
    let status = state.cast.play_track(target).await?;
    state
        .sleep
        .set_cast_playing(status.active && status.state == "playing");
    let _ = app.emit("cast://state", &status);
    Ok(status)
}

#[tauri::command]
pub async fn cast_next(app: AppHandle, state: State<'_, AppState>) -> Result<CastStatus, String> {
    let target = state
        .engine
        .cast_step(1, false)
        .ok_or_else(|| crate::i18n::tr("Нет следующего трека.", "No next track.").to_string())?;
    let status = state.cast.play_track(target).await?;
    state
        .sleep
        .set_cast_playing(status.active && status.state == "playing");
    let _ = app.emit("cast://state", &status);
    Ok(status)
}

#[tauri::command]
pub async fn cast_prev(app: AppHandle, state: State<'_, AppState>) -> Result<CastStatus, String> {
    let cur = state.cast.status().await;
    if cur.position_ms > 3_000 {
        let status = state.cast.seek(0).await?;
        let _ = app.emit("cast://state", &status);
        return Ok(status);
    }
    let target = state
        .engine
        .cast_step(-1, false)
        .ok_or_else(|| {
            crate::i18n::tr("Нет предыдущего трека.", "No previous track.").to_string()
        })?;
    let status = state.cast.play_track(target).await?;
    state
        .sleep
        .set_cast_playing(status.active && status.state == "playing");
    let _ = app.emit("cast://state", &status);
    Ok(status)
}

#[tauri::command]
pub async fn cast_jump_to_index(
    app: AppHandle,
    state: State<'_, AppState>,
    index: usize,
) -> Result<CastStatus, String> {
    let target = state
        .engine
        .cast_jump(index)
        .ok_or_else(|| {
            crate::i18n::tr("Индекс вне очереди.", "Queue index out of range.").to_string()
        })?;
    let status = state.cast.play_track(target).await?;
    state
        .sleep
        .set_cast_playing(status.active && status.state == "playing");
    let _ = app.emit("cast://state", &status);
    Ok(status)
}

#[tauri::command]
pub async fn cast_toggle_play_pause(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<CastStatus, String> {
    let status = state.cast.toggle_play_pause().await?;
    state
        .sleep
        .set_cast_playing(status.active && status.state == "playing");
    let _ = app.emit("cast://state", &status);
    Ok(status)
}

#[tauri::command]
pub async fn cast_seek(
    app: AppHandle,
    state: State<'_, AppState>,
    position_ms: u64,
) -> Result<CastStatus, String> {
    let status = state.cast.seek(position_ms).await?;
    let _ = app.emit("cast://state", &status);
    Ok(status)
}

#[tauri::command]
pub async fn cast_set_volume(
    app: AppHandle,
    state: State<'_, AppState>,
    volume: f32,
) -> Result<CastStatus, String> {
    let status = state.cast.set_volume(volume).await?;
    let _ = app.emit("cast://state", &status);
    Ok(status)
}

#[tauri::command]
pub async fn cast_disconnect(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<CastStatus, String> {
    let status = state.cast.disconnect().await;
    state.sleep.set_cast_playing(false);
    let _ = app.emit("cast://state", &status);
    Ok(status)
}

// ---- GitHub Releases Updater ----

#[tauri::command]
pub fn get_app_version() -> String {
    updater::CURRENT_VERSION.to_string()
}

#[tauri::command]
pub async fn check_for_updates() -> Result<UpdateCheckResult, String> {
    updater::check_for_updates().await
}

#[tauri::command]
pub async fn install_update(
    app: AppHandle,
    asset_url: String,
    asset_name: String,
    checksum_url: Option<String>,
) -> Result<UpdateInstallResult, String> {
    updater::download_and_install_update(&app, &asset_url, &asset_name, checksum_url.as_deref())
        .await
}

#[tauri::command]
pub fn open_release_url(url: String) -> Result<(), String> {
    updater::open_release_url(&url)
}
