pub mod audio;
pub mod backgrounds;
pub mod cast;
pub mod commands;
pub mod db;
pub mod i18n;
pub mod integrations;
pub mod library;
pub mod models;
pub mod platform;
pub mod providers;
pub mod updater;

use audio::engine::{AudioEngine, EngineCommand};
use cast::CastManager;
use commands::AppState;
use db::Database;
use integrations::discord::DiscordPresence;
use integrations::lastfm::LastFmTracker;
use integrations::listenbrainz::ListenBrainzTracker;
use parking_lot::Mutex;
use platform::media_controls::PlatformMediaControls;
use platform::sleep::SleepInhibitor;
use platform::MediaAction;
use providers::{secrets, ProviderRegistry};
use std::sync::Arc;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, Manager, WindowEvent};

pub fn run() {
    #[cfg(windows)]
    unsafe {
        use windows::core::w;
        use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
        let _ = SetCurrentProcessExplicitAppUserModelID(w!("com.era.player"));
    }

    let db = Arc::new(Database::open_default().expect("Failed to initialize Era database"));
    let initial_audio = db.get_audio_settings();
    let initial_app = db.get_app_settings();
    i18n::set_language(&initial_app.language);
    let initial_english = initial_app.language == "en";
    let discord = Arc::new(DiscordPresence::new(
        initial_app.discord_enabled,
        initial_app.discord_client_id.clone(),
    ));
    let lastfm_secret = secrets::get_secret(&db, "lastfm_api_secret").unwrap_or_default();
    let lastfm_sk = secrets::get_secret(&db, "lastfm_session_key").unwrap_or_default();
    let lastfm = Arc::new(LastFmTracker::new(
        initial_app.lastfm_enabled,
        initial_app.lastfm_api_key.clone(),
        lastfm_secret,
        lastfm_sk,
    ));
    let lb_token = secrets::get_secret(&db, "listenbrainz_token").unwrap_or_default();
    let listenbrainz = Arc::new(ListenBrainzTracker::new(
        initial_app.listenbrainz_enabled,
        lb_token,
    ));
    let sleep = Arc::new(SleepInhibitor::new(initial_app.prevent_sleep));
    let cast = Arc::new(CastManager::new());

    let app_handle_slot: Arc<Mutex<Option<tauri::AppHandle>>> = Arc::new(Mutex::new(None));
    let media_controls_slot: Arc<Mutex<Option<PlatformMediaControls>>> =
        Arc::new(Mutex::new(None));
    #[cfg(windows)]
    let taskbar_slot: Arc<Mutex<Option<Arc<Mutex<platform::windows_taskbar::WindowsTaskbarToolbar>>>>> =
        Arc::new(Mutex::new(None));

    let app_slot_cb = app_handle_slot.clone();
    let mc_slot_cb = media_controls_slot.clone();
    #[cfg(windows)]
    let tb_slot_cb = taskbar_slot.clone();
    let discord_cb = discord.clone();
    let lastfm_cb = lastfm.clone();
    let listenbrainz_cb = listenbrainz.clone();
    let sleep_cb = sleep.clone();
    let db_session_cb = db.clone();
    let last_saved_sig = Arc::new(Mutex::new(String::new()));
    let last_saved_sig_cb = last_saved_sig.clone();

    let engine = Arc::new(AudioEngine::new(
        initial_audio,
        Arc::new(move |snap| {
            discord_cb.update(&snap);
            lastfm_cb.on_snapshot(&snap);
            listenbrainz_cb.on_snapshot(&snap);
            sleep_cb.set_local_playing(snap.state == "playing");

            if !snap.queue.is_empty() {
                let ids: String = snap
                    .queue
                    .iter()
                    .map(|t| t.id.as_str())
                    .collect::<Vec<_>>()
                    .join(",");
                let sig = format!(
                    "{}|{}|{}|{}|{}",
                    snap.queue_index, snap.shuffle, snap.repeat, snap.automix, ids
                );
                let mut prev = last_saved_sig_cb.lock();
                if *prev != sig {
                    *prev = sig;
                    drop(prev);
                    let session = models::SavedPlaybackSession {
                        queue: snap.queue.clone(),
                        queue_index: snap.queue_index,
                        shuffle: snap.shuffle,
                        repeat: snap.repeat.clone(),
                        automix: snap.automix,
                    };
                    let _ = db_session_cb.set_setting_json("last_playback_session", &session);
                }
            }

            if let Some(app) = app_slot_cb.lock().as_ref() {
                let _ = app.emit("playback://state", &snap);

                #[cfg(windows)]
                {
                    let is_playing = snap.state == "playing";
                    let tb_slot_ui = tb_slot_cb.clone();
                    let mc_slot_ui = mc_slot_cb.clone();
                    let snap_ui = snap.clone();
                    let _ = app.run_on_main_thread(move || {
                        if let Some(tb_arc) = tb_slot_ui.lock().as_ref() {
                            if let Some(mut tb) = tb_arc.try_lock() {
                                tb.update_playing(is_playing);
                            }
                        }
                        if let Some(mut mc) = mc_slot_ui.try_lock() {
                            if let Some(ref mut controls) = *mc {
                                controls.update(&snap_ui);
                            }
                        }
                    });
                }
            }

            #[cfg(not(windows))]
            if let Some(mc) = mc_slot_cb.lock().as_mut() {
                mc.update(&snap);
            }
        }),
    ));

    let engine_setup = engine.clone();
    let engine_cast_poll = engine.clone();
    let db_setup = db.clone();
    let db_win_ev = db.clone();
    let cast_setup = cast.clone();
    let cast_poll = cast.clone();
    let sleep_setup = sleep.clone();
    let sleep_poll = sleep.clone();

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState {
            db,
            engine,
            providers: ProviderRegistry::new(),
            discord,
            lastfm,
            listenbrainz,
            sleep,
            cast,
        })
        .on_window_event(move |window, event| {
            if window.label() == "main" {
                if let WindowEvent::Resized(_) = event {
                    if db_win_ev.get_app_settings().minimize_to_tray
                        && window.is_minimized().unwrap_or(false)
                    {
                        let _ = window.hide();
                    }
                }
            }
        })
        .setup(move |app| {
            let handle = app.handle().clone();
            *app_handle_slot.lock() = Some(handle.clone());

            let (lbl_show, lbl_pp, lbl_next, lbl_prev, lbl_quit) = if initial_english {
                ("Show / Hide Era", "Play / Pause", "Next Track", "Previous Track", "Quit")
            } else {
                ("Показать / Скрыть Era", "Воспроизвести / Пауза", "Следующий трек", "Предыдущий трек", "Выход")
            };
            let show_item = MenuItem::with_id(app, "show", lbl_show, true, None::<&str>)?;
            let sep1 = PredefinedMenuItem::separator(app)?;
            let play_item = MenuItem::with_id(app, "play_pause", lbl_pp, true, None::<&str>)?;
            let next_item = MenuItem::with_id(app, "next", lbl_next, true, None::<&str>)?;
            let prev_item = MenuItem::with_id(app, "prev", lbl_prev, true, None::<&str>)?;
            let sep2 = PredefinedMenuItem::separator(app)?;
            let quit_item = MenuItem::with_id(app, "quit", lbl_quit, true, None::<&str>)?;

            let tray_menu = Menu::with_items(
                app,
                &[&show_item, &sep1, &play_item, &next_item, &prev_item, &sep2, &quit_item],
            )?;

            let dispatch_action: Arc<dyn Fn(MediaAction) + Send + Sync> = {
                let engine_d = engine_setup.clone();
                let cast_d = cast_setup.clone();
                let sleep_d = sleep_setup.clone();
                let app_d = handle.clone();
                Arc::new(move |action: MediaAction| {
                    if cast_d.is_active() {
                        let c = cast_d.clone();
                        let e = engine_d.clone();
                        let s = sleep_d.clone();
                        let a = app_d.clone();
                        tauri::async_runtime::spawn(async move {
                            let res = match action {
                                MediaAction::TogglePlayPause => c.toggle_play_pause().await,
                                MediaAction::Play => {
                                    let st = c.status().await;
                                    if st.state != "playing" {
                                        c.toggle_play_pause().await
                                    } else {
                                        Ok(st)
                                    }
                                }
                                MediaAction::Pause | MediaAction::Stop => {
                                    let st = c.status().await;
                                    if st.state == "playing" {
                                        c.toggle_play_pause().await
                                    } else {
                                        Ok(st)
                                    }
                                }
                                MediaAction::Next => match e.cast_step(1, false) {
                                    Some(t) => c.play_track(t).await,
                                    None => Ok(c.status().await),
                                },
                                MediaAction::Prev => {
                                    let st = c.status().await;
                                    if st.position_ms > 3_000 {
                                        c.seek(0).await
                                    } else {
                                        match e.cast_step(-1, false) {
                                            Some(t) => c.play_track(t).await,
                                            None => Ok(st),
                                        }
                                    }
                                }
                                MediaAction::SeekTo(ms) => c.seek(ms).await,
                            };
                            if let Ok(st) = res {
                                s.set_cast_playing(st.active && st.state == "playing");
                                let _ = a.emit("cast://state", &st);
                            }
                        });
                    } else {
                        match action {
                            MediaAction::Play => engine_d.send(EngineCommand::Play),
                            MediaAction::Pause => engine_d.send(EngineCommand::Pause),
                            MediaAction::TogglePlayPause => {
                                engine_d.send(EngineCommand::TogglePlayPause)
                            }
                            MediaAction::Next => engine_d.send(EngineCommand::Next),
                            MediaAction::Prev => engine_d.send(EngineCommand::Prev),
                            MediaAction::Stop => engine_d.send(EngineCommand::Stop),
                            MediaAction::SeekTo(ms) => engine_d.send(EngineCommand::SeekTo(ms)),
                        }
                    }
                })
            };

            let mut tray_builder = TrayIconBuilder::with_id("era-tray")
                .menu(&tray_menu)
                .tooltip("Era Hi-Fi Music Player")
                .show_menu_on_left_click(false)
                .on_menu_event({
                    let dispatch = dispatch_action.clone();
                    move |app, event| match event.id.as_ref() {
                        "show" => {
                            if let Some(win) = app.get_webview_window("main") {
                                if win.is_visible().unwrap_or(false) {
                                    let _ = win.hide();
                                } else {
                                    let _ = win.show();
                                    let _ = win.unminimize();
                                    let _ = win.set_focus();
                                }
                            }
                        }
                        "play_pause" => dispatch(MediaAction::TogglePlayPause),
                        "next" => dispatch(MediaAction::Next),
                        "prev" => dispatch(MediaAction::Prev),
                        "quit" => app.exit(0),
                        _ => {}
                    }
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        let app = tray.app_handle();
                        if let Some(win) = app.get_webview_window("main") {
                            let _ = win.show();
                            let _ = win.unminimize();
                            let _ = win.set_focus();
                        }
                    }
                });

            if let Some(icon) = app.default_window_icon() {
                tray_builder = tray_builder.icon(icon.clone());
            }
            let _ = tray_builder.build(app);

            #[cfg(windows)]
            {
                if let Some(win) = app.get_webview_window("main") {
                    if let Ok(hwnd) = win.hwnd() {
                        let hwnd_raw = hwnd.0 as isize;
                        match PlatformMediaControls::new(
                            Some(hwnd_raw as *mut std::ffi::c_void),
                            dispatch_action.clone(),
                        ) {
                            Ok(mc) => {
                                *media_controls_slot.lock() = Some(mc);
                            }
                            Err(e) => eprintln!("[Era SMTC] Init error: {e}"),
                        }
                        match platform::windows_taskbar::WindowsTaskbarToolbar::init(
                            hwnd_raw,
                            dispatch_action.clone(),
                            initial_english,
                        ) {
                            Ok(tb_arc) => {
                                *taskbar_slot.lock() = Some(tb_arc.clone());
                                let app_retry = handle.clone();
                                std::thread::spawn(move || {
                                    std::thread::sleep(std::time::Duration::from_millis(650));
                                    let _ = app_retry.run_on_main_thread(move || {
                                        if let Some(mut tb) = tb_arc.try_lock() {
                                            tb.ensure_buttons();
                                        }
                                    });
                                });
                            }
                            Err(e) => eprintln!("[Era Taskbar] Init error: {e}"),
                        }
                    }
                }
            }

            #[cfg(not(windows))]
            {
                if let Ok(mc) = PlatformMediaControls::new(None, dispatch_action.clone()) {
                    *media_controls_slot.lock() = Some(mc);
                }
            }

            let scan_db = db_setup.clone();
            let scan_app = handle.clone();
            if initial_app.restore_last_track {
                if let Some(saved) =
                    scan_db.get_setting_json::<models::SavedPlaybackSession>("last_playback_session")
                {
                    if let Some((tracks, start_index, shuffle, repeat, automix)) =
                        filter_restorable_session(saved)
                    {
                        let ids: String = tracks
                            .iter()
                            .map(|t| t.id.as_str())
                            .collect::<Vec<_>>()
                            .join(",");
                        *last_saved_sig.lock() =
                            format!("{start_index}|{shuffle}|{repeat}|{automix}|{ids}");
                        engine_setup.send(EngineCommand::RestoreSession {
                            tracks,
                            start_index,
                            shuffle,
                            repeat,
                            automix,
                        });
                    }
                }
            }
            if scan_db.get_folders().map(|f| !f.is_empty()).unwrap_or(false) {
                std::thread::spawn(move || {
                    let _ = library::scanner::scan_library(&scan_app, &scan_db);
                });
            } else {
                let _ = library::scanner::ensure_sample_track(&handle, &scan_db, false);
            }

            let poll_app = handle.clone();
            tauri::async_runtime::spawn(async move {
                let mut prev_state = String::new();
                let mut prev_track_id: Option<String> = None;
                let mut prev_pos_ms: u64 = 0;
                loop {
                    tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
                    if let Some(st) = cast_poll.poll_status().await {
                        let cur_track_id = st.track.as_ref().map(|t| t.id.clone());
                        let same_track =
                            cur_track_id.is_some() && cur_track_id == prev_track_id;
                        let ended = st.active
                            && prev_state == "playing"
                            && st.state == "stopped"
                            && st.last_error.is_none()
                            && same_track
                            && prev_pos_ms > 2_000;
                        if ended {
                            if let Some(next_track) = engine_cast_poll.cast_step(1, true) {
                                let next_id = next_track.id.clone();
                                if let Ok(next_st) = cast_poll.play_track(next_track).await {
                                    prev_state = next_st.state.clone();
                                    prev_track_id = Some(next_id);
                                    prev_pos_ms = 0;
                                    sleep_poll
                                        .set_cast_playing(next_st.active && next_st.state == "playing");
                                    let _ = poll_app.emit("cast://state", &next_st);
                                    continue;
                                }
                            }
                        }
                        prev_state = st.state.clone();
                        prev_track_id = cur_track_id;
                        prev_pos_ms = st.position_ms;
                        sleep_poll.set_cast_playing(st.active && st.state == "playing");
                        let _ = poll_app.emit("cast://state", &st);
                    } else {
                        prev_state.clear();
                        prev_track_id = None;
                        prev_pos_ms = 0;
                    }
                }
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_music_folders,
            commands::add_music_folder,
            commands::remove_music_folder,
            commands::scan_library,
            commands::show_album_in_explorer,
            commands::set_album_cover,
            commands::fetch_album_cover,
            commands::sync_missing_album_covers,
            commands::hide_sample_track,
            commands::restore_sample_track,
            commands::get_albums,
            commands::get_album_tracks,
            commands::get_tracks,
            commands::search_library,
            commands::update_track_tags,
            commands::get_track_lyrics,
            commands::get_artist_detail,
            commands::get_playlists,
            commands::create_playlist,
            commands::rename_playlist,
            commands::delete_playlist,
            commands::set_playlist_cover,
            commands::clear_playlist_cover,
            commands::get_playlist_tracks,
            commands::add_to_playlist,
            commands::remove_from_playlist,
            commands::reorder_playlist,
            commands::play_tracks,
            commands::play_album,
            commands::toggle_play_pause,
            commands::next_track,
            commands::prev_track,
            commands::seek_to,
            commands::set_volume,
            commands::set_shuffle,
            commands::set_repeat,
            commands::set_automix,
            commands::add_to_queue,
            commands::play_next,
            commands::remove_from_queue,
            commands::reorder_queue,
            commands::clear_queue,
            commands::jump_to_queue_index,
            commands::get_playback_state,
            commands::list_audio_devices,
            commands::get_audio_settings,
            commands::update_audio_settings,
            commands::get_app_settings,
            commands::update_app_settings,
            commands::wallhaven_search,
            commands::list_providers,
            commands::minimize_window,
            commands::subsonic_test_and_save,
            commands::subsonic_disconnect,
            commands::subsonic_get_albums,
            commands::subsonic_get_album_tracks,
            commands::subsonic_get_playlists,
            commands::subsonic_get_playlist_tracks,
            commands::subsonic_search,
            commands::discord_update_config,
            commands::lastfm_login,
            commands::lastfm_logout,
            commands::lastfm_status,
            commands::listenbrainz_connect,
            commands::listenbrainz_disconnect,
            commands::listenbrainz_status,
            commands::cast_discover,
            commands::cast_get_status,
            commands::cast_connect,
            commands::cast_play_track,
            commands::cast_play_tracks,
            commands::cast_next,
            commands::cast_prev,
            commands::cast_jump_to_index,
            commands::cast_toggle_play_pause,
            commands::cast_seek,
            commands::cast_set_volume,
            commands::cast_disconnect,
            commands::get_app_version,
            commands::check_for_updates,
            commands::install_update,
            commands::open_release_url,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Era");
}

fn filter_restorable_session(
    saved: models::SavedPlaybackSession,
) -> Option<(Vec<models::Track>, usize, bool, String, bool)> {
    let saved_cur_id = saved.queue.get(saved.queue_index).map(|t| t.id.clone());
    let filtered: Vec<models::Track> = saved
        .queue
        .into_iter()
        .filter(|t| {
            t.path.starts_with("http://")
                || t.path.starts_with("https://")
                || std::path::Path::new(&t.path).is_file()
        })
        .collect();
    if filtered.is_empty() {
        return None;
    }
    let new_idx = saved_cur_id
        .as_deref()
        .and_then(|cid| filtered.iter().position(|t| t.id == cid))
        .unwrap_or_else(|| saved.queue_index.min(filtered.len() - 1));
    Some((
        filtered,
        new_idx,
        saved.shuffle,
        saved.repeat,
        saved.automix,
    ))
}
