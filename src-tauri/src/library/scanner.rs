use crate::db::{chrono_now_secs, Database};
use crate::library::palette::{
    cache_cover_and_palette, find_folder_cover, DEFAULT_ACCENT, DEFAULT_SURFACE,
};
use crate::models::{ScanProgress, Track};
use lofty::file::{AudioFile, FileType, TaggedFileExt};
use lofty::probe::Probe;
use lofty::tag::{Accessor, ItemKey};
use rayon::prelude::*;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager};
use walkdir::WalkDir;

pub const SAMPLE_PROVIDER_ID: &str = "sample";
const SAMPLE_FILENAME: &str = "Amber Twilight.mp3";

const AUDIO_EXTENSIONS: &[&str] = &[
    "flac", "alac", "m4a", "wav", "aiff", "aif", "mp3", "ogg", "aac",
];

pub fn ensure_sample_track(app: &AppHandle, db: &Database, force: bool) -> Result<bool, String> {
    if !force {
        if db.get_app_settings().sample_track_hidden {
            return Ok(false);
        }
        if !db.get_folders()?.is_empty() || db.has_non_sample_tracks()? || db.has_sample_tracks()? {
            return Ok(false);
        }
    }

    let source = app
        .path()
        .resource_dir()
        .ok()
        .map(|d| d.join("assets").join(SAMPLE_FILENAME))
        .filter(|p| p.is_file())
        .or_else(|| {
            let dev_path = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("assets")
                .join(SAMPLE_FILENAME);
            dev_path.is_file().then_some(dev_path)
        });

    let Some(src_path) = source else {
        return Ok(false);
    };

    let dest_dir = dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Era")
        .join("sample");
    std::fs::create_dir_all(&dest_dir).map_err(|e| e.to_string())?;
    let dest_path = dest_dir.join(SAMPLE_FILENAME);

    let src_size = std::fs::metadata(&src_path).map(|m| m.len()).unwrap_or(0);
    let need_copy = match std::fs::metadata(&dest_path) {
        Ok(m) => m.len() != src_size,
        Err(_) => true,
    };
    if need_copy {
        std::fs::copy(&src_path, &dest_path).map_err(|e| e.to_string())?;
    }

    let meta = std::fs::metadata(&dest_path).map_err(|e| e.to_string())?;
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let size = meta.len();
    let now = chrono_now_secs();

    let Some(track) = parse_audio_file(&dest_path, size, now, SAMPLE_PROVIDER_ID) else {
        return Ok(false);
    };
    db.upsert_tracks_batch(&[(track, mtime, size)])?;
    Ok(true)
}

pub fn scan_library(app: &AppHandle, db: &Database) -> Result<usize, String> {
    let folders = db.get_folders()?;
    let mut audio_files: Vec<(PathBuf, i64, u64)> = Vec::new();
    let mut seen_paths: HashSet<String> = HashSet::new();
    let mut accessible_roots: Vec<String> = Vec::new();

    for folder in &folders {
        let root = Path::new(folder);
        if !root.is_dir() {
            continue;
        }
        accessible_roots.push(folder.clone());
        for entry in WalkDir::new(root)
            .follow_links(false)
            .into_iter()
            .filter_map(Result::ok)
        {
            if !entry.file_type().is_file() {
                continue;
            }
            let path = entry.path();
            let ext = path
                .extension()
                .and_then(|s| s.to_str())
                .map(|s| s.to_lowercase())
                .unwrap_or_default();
            if !AUDIO_EXTENSIONS.contains(&ext.as_str()) {
                continue;
            }
            let meta = match entry.metadata() {
                Ok(m) => m,
                Err(_) => continue,
            };
            let mtime = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            let size = meta.len();
            let path_str = path.to_string_lossy().to_string();
            seen_paths.insert(path_str);
            audio_files.push((path.to_path_buf(), mtime, size));
        }
    }

    let existing_sigs = db.get_file_signatures()?;
    let to_parse: Vec<(PathBuf, i64, u64)> = audio_files
        .into_iter()
        .filter(|(p, mtime, size)| {
            let key = p.to_string_lossy();
            match existing_sigs.get(key.as_ref()) {
                Some(&(old_mtime, old_size)) => old_mtime != *mtime || old_size != *size,
                None => true,
            }
        })
        .collect();

    let total = to_parse.len();
    let _ = app.emit(
        "library://scan-progress",
        ScanProgress {
            scanning: true,
            scanned: 0,
            total,
            current_file: String::new(),
        },
    );

    let counter = Arc::new(AtomicUsize::new(0));
    let app_clone = app.clone();
    let now = chrono_now_secs();

    let parsed: Vec<(Track, i64, u64)> = to_parse
        .par_iter()
        .filter_map(|(path, mtime, size)| {
            let track = parse_audio_file(path, *size, now, "local")?;
            let done = counter.fetch_add(1, Ordering::Relaxed) + 1;
            if done % 10 == 0 || done == total {
                let _ = app_clone.emit(
                    "library://scan-progress",
                    ScanProgress {
                        scanning: true,
                        scanned: done,
                        total,
                        current_file: path
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or_default()
                            .to_string(),
                    },
                );
            }
            Some((track, *mtime, *size))
        })
        .collect();

    let inserted = parsed.len();
    if !parsed.is_empty() {
        db.upsert_tracks_batch(&parsed)?;
    }
    let _ = db.remove_missing_paths(&seen_paths, &accessible_roots, &folders)?;
    let _ = backfill_folder_covers(db);

    let _ = app.emit(
        "library://scan-progress",
        ScanProgress {
            scanning: false,
            scanned: total,
            total,
            current_file: String::new(),
        },
    );
    let _ = app.emit("library://updated", ());
    Ok(inserted)
}

pub fn backfill_folder_covers(db: &Database) -> Result<usize, String> {
    let tracks = db.get_tracks("title", true)?;
    let mut seen_albums: HashSet<String> = HashSet::new();
    let mut updated_albums = 0usize;

    for t in tracks {
        if t.provider_id != "local" {
            continue;
        }
        let has_valid_cover = t
            .cover_path
            .as_deref()
            .map(|p| !p.is_empty() && Path::new(p).is_file())
            .unwrap_or(false);
        if has_valid_cover {
            continue;
        }
        let aa = if t.album_artist.trim().is_empty() {
            &t.artist
        } else {
            &t.album_artist
        };
        let album_id = crate::models::make_album_id(aa, &t.album);
        if !seen_albums.insert(album_id.clone()) {
            continue;
        }
        if let Some(bytes) = find_folder_cover(Path::new(&t.path)) {
            if let Some((hash, cover_path, pal)) = cache_cover_and_palette(&bytes) {
                db.update_album_cover(
                    &album_id,
                    &hash,
                    &cover_path,
                    &pal.accent_color,
                    &pal.surface_color,
                )?;
                updated_albums += 1;
            }
        }
    }
    Ok(updated_albums)
}

fn parse_audio_file(path: &Path, file_size: u64, now: i64, provider_id: &str) -> Option<Track> {
    let path_str = path.to_string_lossy().to_string();
    let id = hash_path(&path_str);

    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Unknown Track")
        .to_string();

    let mut title = stem;
    let mut artist = "Unknown Artist".to_string();
    let mut album = "Unknown Album".to_string();
    let mut album_artist = String::new();
    let mut genre = String::new();
    let mut year: Option<i32> = None;
    let mut track_number: Option<u32> = None;
    let mut disc_number: Option<u32> = None;
    let mut duration_ms: u64 = 0;
    let mut bitrate_kbps: u32 = 0;
    let mut sample_rate: u32 = 0;
    let mut bit_depth: Option<u16> = None;
    let mut channels: u16 = 2;
    let mut codec = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("AUDIO")
        .to_uppercase();
    let mut rg_track: Option<f32> = None;
    let mut rg_album: Option<f32> = None;
    let mut cover_bytes: Option<Vec<u8>> = None;

    if let Ok(probe) = Probe::open(path) {
        if let Ok(tagged) = probe.read() {
            codec = file_type_label(tagged.file_type(), &codec);
            let props = tagged.properties();
            duration_ms = props.duration().as_millis() as u64;
            bitrate_kbps = props.audio_bitrate().or(props.overall_bitrate()).unwrap_or(0);
            sample_rate = props.sample_rate().unwrap_or(0);
            bit_depth = props.bit_depth().map(|b| b as u16);
            channels = props.channels().unwrap_or(2) as u16;

            if bitrate_kbps == 0 && duration_ms > 0 {
                bitrate_kbps = ((file_size * 8) / duration_ms) as u32;
            }

            if let Some(tag) = tagged.primary_tag().or_else(|| tagged.first_tag()) {
                if let Some(v) = tag.title().filter(|s| !s.trim().is_empty()) {
                    title = v.to_string();
                }
                if let Some(v) = tag.artist().filter(|s| !s.trim().is_empty()) {
                    artist = v.to_string();
                }
                if let Some(v) = tag.album().filter(|s| !s.trim().is_empty()) {
                    album = v.to_string();
                }
                if let Some(v) = tag
                    .get_string(&ItemKey::AlbumArtist)
                    .filter(|s| !s.trim().is_empty())
                {
                    album_artist = v.to_string();
                }
                if let Some(v) = tag.genre().filter(|s| !s.trim().is_empty()) {
                    genre = v.to_string();
                }
                if let Some(y) = tag.year() {
                    year = Some(y as i32);
                }
                track_number = tag.track();
                disc_number = tag.disk();
                if let Some(s) = tag.get_string(&ItemKey::ReplayGainTrackGain) {
                    rg_track = parse_replaygain_db(s);
                }
                if let Some(s) = tag.get_string(&ItemKey::ReplayGainAlbumGain) {
                    rg_album = parse_replaygain_db(s);
                }
                if let Some(pic) = tag.pictures().first() {
                    cover_bytes = Some(pic.data().to_vec());
                }
            }
        }
    }

    if album_artist.trim().is_empty() {
        album_artist = artist.clone();
    }

    if cover_bytes.is_none() {
        cover_bytes = find_folder_cover(path);
    }

    let (cover_hash, cover_path, accent_color, surface_color) = match cover_bytes {
        Some(bytes) => match cache_cover_and_palette(&bytes) {
            Some((h, p, pal)) => (Some(h), Some(p), pal.accent_color, pal.surface_color),
            None => (None, None, DEFAULT_ACCENT.to_string(), DEFAULT_SURFACE.to_string()),
        },
        None => (None, None, DEFAULT_ACCENT.to_string(), DEFAULT_SURFACE.to_string()),
    };

    Some(Track {
        id,
        path: path_str,
        title,
        artist,
        album,
        album_artist,
        genre,
        year,
        track_number,
        disc_number,
        duration_ms,
        codec,
        bitrate_kbps,
        sample_rate,
        bit_depth,
        channels,
        replaygain_track_db: rg_track,
        replaygain_album_db: rg_album,
        cover_hash,
        cover_path,
        accent_color,
        surface_color,
        provider_id: provider_id.to_string(),
        date_added: now,
    })
}

fn file_type_label(ft: FileType, fallback: &str) -> String {
    match ft {
        FileType::Flac => "FLAC".to_string(),
        FileType::Mpeg => "MP3".to_string(),
        FileType::Wav => "WAV".to_string(),
        FileType::Aiff => "AIFF".to_string(),
        FileType::Opus => "OPUS".to_string(),
        FileType::Vorbis => "OGG".to_string(),
        FileType::Mp4 => {
            if fallback == "ALAC" {
                "ALAC".to_string()
            } else {
                "AAC / M4A".to_string()
            }
        }
        FileType::WavPack => "WV".to_string(),
        FileType::Ape => "APE".to_string(),
        _ => fallback.to_string(),
    }
}

fn parse_replaygain_db(s: &str) -> Option<f32> {
    let cleaned = s
        .trim()
        .replace("dB", "")
        .replace("db", "")
        .replace("DB", "")
        .trim()
        .to_string();
    cleaned.parse::<f32>().ok().filter(|v| v.is_finite())
}

fn hash_path(path: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(path.to_lowercase().as_bytes());
    hex::encode(&hasher.finalize()[..16])
}
