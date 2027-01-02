use crate::models::{
    make_album_id, Album, AppSettings, ArtistDetail, AudioSettings, Playlist, Track,
};
use parking_lot::Mutex;
use rusqlite::{params, Connection, OptionalExtension};
use std::path::{Path, PathBuf};

pub struct Database {
    conn: Mutex<Connection>,
}

impl Database {
    pub fn open_default() -> Result<Self, String> {
        let base = dirs::data_local_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("Era");
        std::fs::create_dir_all(&base).map_err(|e| format!("Failed to create data dir: {e}"))?;
        let db_path = base.join("era.db");
        Self::open(&db_path)
    }

    pub fn open(path: &Path) -> Result<Self, String> {
        let conn = Connection::open(path).map_err(|e| format!("SQLite open error: {e}"))?;
        conn.execute_batch(
            "PRAGMA journal_mode=WAL;
             PRAGMA synchronous=NORMAL;
             PRAGMA foreign_keys=ON;",
        )
        .map_err(|e| format!("SQLite pragma error: {e}"))?;
        let db = Self {
            conn: Mutex::new(conn),
        };
        db.init_schema()?;
        Ok(db)
    }

    #[cfg(test)]
    pub fn open_in_memory() -> Result<Self, String> {
        let conn =
            Connection::open_in_memory().map_err(|e| format!("SQLite in-memory error: {e}"))?;
        conn.execute_batch("PRAGMA foreign_keys=ON;")
            .map_err(|e| format!("SQLite pragma error: {e}"))?;
        let db = Self {
            conn: Mutex::new(conn),
        };
        db.init_schema()?;
        Ok(db)
    }

    fn init_schema(&self) -> Result<(), String> {
        let conn = self.conn.lock();
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS folders (
                path TEXT PRIMARY KEY,
                added_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS tracks (
                id TEXT PRIMARY KEY,
                path TEXT UNIQUE NOT NULL,
                mtime INTEGER NOT NULL,
                file_size INTEGER NOT NULL,
                title TEXT NOT NULL,
                artist TEXT NOT NULL,
                album TEXT NOT NULL,
                album_artist TEXT NOT NULL,
                genre TEXT NOT NULL,
                year INTEGER,
                track_number INTEGER,
                disc_number INTEGER,
                duration_ms INTEGER NOT NULL,
                codec TEXT NOT NULL,
                bitrate_kbps INTEGER NOT NULL,
                sample_rate INTEGER NOT NULL,
                bit_depth INTEGER,
                channels INTEGER NOT NULL,
                replaygain_track_db REAL,
                replaygain_album_db REAL,
                cover_hash TEXT,
                cover_path TEXT,
                accent_color TEXT NOT NULL,
                surface_color TEXT NOT NULL,
                provider_id TEXT NOT NULL,
                date_added INTEGER NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_tracks_album ON tracks(album_artist, album);
            CREATE INDEX IF NOT EXISTS idx_tracks_title ON tracks(title COLLATE NOCASE);

            CREATE VIRTUAL TABLE IF NOT EXISTS tracks_fts USING fts5(
                track_id UNINDEXED,
                title,
                artist,
                album,
                genre,
                tokenize='unicode61'
            );

            CREATE TABLE IF NOT EXISTS playlists (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                created_at INTEGER NOT NULL,
                cover_path TEXT
            );

            CREATE TABLE IF NOT EXISTS playlist_tracks (
                playlist_id TEXT NOT NULL,
                track_id TEXT NOT NULL,
                position INTEGER NOT NULL,
                PRIMARY KEY (playlist_id, track_id),
                FOREIGN KEY (playlist_id) REFERENCES playlists(id) ON DELETE CASCADE,
                FOREIGN KEY (track_id) REFERENCES tracks(id) ON DELETE CASCADE
            );

            CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS lyrics_cache (
                track_id TEXT PRIMARY KEY,
                synced INTEGER NOT NULL,
                source TEXT NOT NULL,
                content TEXT NOT NULL,
                fetched_at INTEGER NOT NULL
            );",
        )
        .map_err(|e| format!("Schema init error: {e}"))?;

        let has_playlist_cover_col = conn
            .prepare("PRAGMA table_info(playlists)")
            .map_err(|e| format!("Schema inspect error: {e}"))?
            .query_map([], |row| row.get::<_, String>(1))
            .map_err(|e| format!("Schema inspect error: {e}"))?
            .filter_map(Result::ok)
            .any(|name| name == "cover_path");
        if !has_playlist_cover_col {
            conn.execute("ALTER TABLE playlists ADD COLUMN cover_path TEXT", [])
                .map_err(|e| format!("Playlist cover migration error: {e}"))?;
        }
        Ok(())
    }

    // ---- Folders ----

    pub fn add_folder(&self, path: &str) -> Result<(), String> {
        let now = chrono_now_secs();
        let conn = self.conn.lock();
        conn.execute(
            "INSERT OR IGNORE INTO folders (path, added_at) VALUES (?1, ?2)",
            params![path, now],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn remove_folder(&self, path: &str) -> Result<(), String> {
        let conn = self.conn.lock();
        conn.execute("DELETE FROM folders WHERE path = ?1", params![path])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn get_folders(&self) -> Result<Vec<String>, String> {
        let conn = self.conn.lock();
        let mut stmt = conn
            .prepare("SELECT path FROM folders ORDER BY added_at ASC")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| e.to_string())?);
        }
        Ok(out)
    }

    // ---- Tracks ----

    pub fn get_file_signatures(
        &self,
    ) -> Result<std::collections::HashMap<String, (i64, u64)>, String> {
        let conn = self.conn.lock();
        let mut stmt = conn
            .prepare("SELECT path, mtime, file_size FROM tracks")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    (row.get::<_, i64>(1)?, row.get::<_, i64>(2)? as u64),
                ))
            })
            .map_err(|e| e.to_string())?;
        let mut map = std::collections::HashMap::new();
        for r in rows {
            let (k, v) = r.map_err(|e| e.to_string())?;
            map.insert(k, v);
        }
        Ok(map)
    }

    pub fn upsert_tracks_batch(&self, items: &[(Track, i64, u64)]) -> Result<(), String> {
        if items.is_empty() {
            return Ok(());
        }
        let mut conn = self.conn.lock();
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        {
            let mut upsert_stmt = tx
                .prepare(
                    "INSERT INTO tracks (
                        id, path, mtime, file_size, title, artist, album, album_artist, genre,
                        year, track_number, disc_number, duration_ms, codec, bitrate_kbps,
                        sample_rate, bit_depth, channels, replaygain_track_db, replaygain_album_db,
                        cover_hash, cover_path, accent_color, surface_color, provider_id, date_added
                    ) VALUES (
                        ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9,
                        ?10, ?11, ?12, ?13, ?14, ?15,
                        ?16, ?17, ?18, ?19, ?20,
                        ?21, ?22, ?23, ?24, ?25, ?26
                    )
                    ON CONFLICT(id) DO UPDATE SET
                        path = excluded.path,
                        mtime = excluded.mtime,
                        file_size = excluded.file_size,
                        title = excluded.title,
                        artist = excluded.artist,
                        album = excluded.album,
                        album_artist = excluded.album_artist,
                        genre = excluded.genre,
                        year = excluded.year,
                        track_number = excluded.track_number,
                        disc_number = excluded.disc_number,
                        duration_ms = excluded.duration_ms,
                        codec = excluded.codec,
                        bitrate_kbps = excluded.bitrate_kbps,
                        sample_rate = excluded.sample_rate,
                        bit_depth = excluded.bit_depth,
                        channels = excluded.channels,
                        replaygain_track_db = excluded.replaygain_track_db,
                        replaygain_album_db = excluded.replaygain_album_db,
                        cover_hash = excluded.cover_hash,
                        cover_path = excluded.cover_path,
                        accent_color = excluded.accent_color,
                        surface_color = excluded.surface_color",
                )
                .map_err(|e| e.to_string())?;

            let mut del_fts = tx
                .prepare("DELETE FROM tracks_fts WHERE track_id = ?1")
                .map_err(|e| e.to_string())?;
            let mut ins_fts = tx
                .prepare(
                    "INSERT INTO tracks_fts (track_id, title, artist, album, genre)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                )
                .map_err(|e| e.to_string())?;

            for (t, mtime, file_size) in items {
                upsert_stmt
                    .execute(params![
                        t.id,
                        t.path,
                        mtime,
                        *file_size as i64,
                        t.title,
                        t.artist,
                        t.album,
                        t.album_artist,
                        t.genre,
                        t.year,
                        t.track_number,
                        t.disc_number,
                        t.duration_ms as i64,
                        t.codec,
                        t.bitrate_kbps,
                        t.sample_rate,
                        t.bit_depth.map(|v| v as i32),
                        t.channels as i32,
                        t.replaygain_track_db,
                        t.replaygain_album_db,
                        t.cover_hash,
                        t.cover_path,
                        t.accent_color,
                        t.surface_color,
                        t.provider_id,
                        t.date_added,
                    ])
                    .map_err(|e| e.to_string())?;
                del_fts.execute(params![t.id]).map_err(|e| e.to_string())?;
                ins_fts
                    .execute(params![t.id, t.title, t.artist, t.album, t.genre])
                    .map_err(|e| e.to_string())?;
            }
        }
        tx.commit().map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn remove_missing_paths(
        &self,
        existing: &std::collections::HashSet<String>,
        accessible_roots: &[String],
        all_folders: &[String],
    ) -> Result<usize, String> {
        let mut conn = self.conn.lock();
        let all_rows: Vec<(String, String, String)> = {
            let mut stmt = conn
                .prepare("SELECT id, path, provider_id FROM tracks")
                .map_err(|e| e.to_string())?;
            let mapped = stmt
                .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
                .map_err(|e| e.to_string())?;
            mapped.filter_map(Result::ok).collect()
        };

        let to_remove: Vec<String> = all_rows
            .into_iter()
            .filter(|(_, p, provider_id)| {
                if provider_id == "sample" {
                    return false;
                }
                if existing.contains(p) {
                    return false;
                }
                let in_accessible = accessible_roots.iter().any(|r| path_is_under(p, r));
                let in_any_configured = all_folders.iter().any(|r| path_is_under(p, r));
                // Delete only if the file is gone from a currently mounted folder,
                // or if the user explicitly removed its root folder from configuration.
                // Never wipe tracks/playlists belonging to a temporarily unmounted drive or NAS.
                in_accessible || !in_any_configured
            })
            .map(|(id, _, _)| id)
            .collect();

        if to_remove.is_empty() {
            return Ok(0);
        }

        let tx = conn.transaction().map_err(|e| e.to_string())?;
        for id in &to_remove {
            tx.execute("DELETE FROM tracks_fts WHERE track_id = ?1", params![id])
                .map_err(|e| e.to_string())?;
            tx.execute("DELETE FROM tracks WHERE id = ?1", params![id])
                .map_err(|e| e.to_string())?;
        }
        tx.commit().map_err(|e| e.to_string())?;
        Ok(to_remove.len())
    }

    pub fn delete_sample_tracks(&self) -> Result<usize, String> {
        let mut conn = self.conn.lock();
        let ids: Vec<String> = {
            let mut stmt = conn
                .prepare("SELECT id FROM tracks WHERE provider_id = 'sample'")
                .map_err(|e| e.to_string())?;
            let mapped = stmt
                .query_map([], |row| row.get::<_, String>(0))
                .map_err(|e| e.to_string())?;
            mapped.filter_map(Result::ok).collect()
        };
        if ids.is_empty() {
            return Ok(0);
        }
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        for id in &ids {
            tx.execute("DELETE FROM tracks_fts WHERE track_id = ?1", params![id])
                .map_err(|e| e.to_string())?;
            tx.execute("DELETE FROM playlist_tracks WHERE track_id = ?1", params![id])
                .map_err(|e| e.to_string())?;
            tx.execute("DELETE FROM tracks WHERE id = ?1", params![id])
                .map_err(|e| e.to_string())?;
        }
        tx.commit().map_err(|e| e.to_string())?;
        Ok(ids.len())
    }

    pub fn has_non_sample_tracks(&self) -> Result<bool, String> {
        let conn = self.conn.lock();
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM tracks WHERE provider_id != 'sample'",
                [],
                |row| row.get(0),
            )
            .map_err(|e| e.to_string())?;
        Ok(count > 0)
    }

    pub fn has_sample_tracks(&self) -> Result<bool, String> {
        let conn = self.conn.lock();
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM tracks WHERE provider_id = 'sample'",
                [],
                |row| row.get(0),
            )
            .map_err(|e| e.to_string())?;
        Ok(count > 0)
    }

    pub fn get_track_by_id(&self, id: &str) -> Result<Option<Track>, String> {
        let conn = self.conn.lock();
        conn.query_row(
            "SELECT id, path, title, artist, album, album_artist, genre, year,
                    track_number, disc_number, duration_ms, codec, bitrate_kbps,
                    sample_rate, bit_depth, channels, replaygain_track_db,
                    replaygain_album_db, cover_hash, cover_path, accent_color,
                    surface_color, provider_id, date_added
             FROM tracks WHERE id = ?1",
            params![id],
            row_to_track,
        )
        .optional()
        .map_err(|e| e.to_string())
    }

    pub fn update_track_metadata(&self, t: &Track) -> Result<(), String> {
        let mut conn = self.conn.lock();
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        tx.execute(
            "UPDATE tracks SET
                title = ?2, artist = ?3, album = ?4, album_artist = ?5,
                genre = ?6, year = ?7, track_number = ?8, disc_number = ?9
             WHERE id = ?1",
            params![
                t.id,
                t.title,
                t.artist,
                t.album,
                t.album_artist,
                t.genre,
                t.year,
                t.track_number,
                t.disc_number
            ],
        )
        .map_err(|e| e.to_string())?;
        tx.execute("DELETE FROM tracks_fts WHERE track_id = ?1", params![t.id])
            .map_err(|e| e.to_string())?;
        tx.execute(
            "INSERT INTO tracks_fts (track_id, title, artist, album, genre)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![t.id, t.title, t.artist, t.album, t.genre],
        )
        .map_err(|e| e.to_string())?;
        tx.commit().map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn update_album_cover(
        &self,
        album_id: &str,
        cover_hash: &str,
        cover_path: &str,
        accent_color: &str,
        surface_color: &str,
    ) -> Result<Vec<Track>, String> {
        let mut tracks = self.get_album_tracks(album_id)?;
        if tracks.is_empty() {
            return Ok(tracks);
        }
        let mut conn = self.conn.lock();
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        {
            let mut stmt = tx
                .prepare(
                    "UPDATE tracks
                     SET cover_hash = ?2, cover_path = ?3, accent_color = ?4, surface_color = ?5
                     WHERE id = ?1",
                )
                .map_err(|e| e.to_string())?;
            for t in &mut tracks {
                stmt.execute(params![
                    t.id,
                    cover_hash,
                    cover_path,
                    accent_color,
                    surface_color
                ])
                .map_err(|e| e.to_string())?;
                t.cover_hash = Some(cover_hash.to_string());
                t.cover_path = Some(cover_path.to_string());
                t.accent_color = accent_color.to_string();
                t.surface_color = surface_color.to_string();
            }
        }
        tx.commit().map_err(|e| e.to_string())?;
        Ok(tracks)
    }

    pub fn count_distinct_albums_in_dir(&self, dir: &std::path::Path) -> Result<usize, String> {
        let conn = self.conn.lock();
        let mut stmt = conn
            .prepare("SELECT path, album_artist, artist, album FROM tracks WHERE provider_id = 'local'")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                ))
            })
            .map_err(|e| e.to_string())?;

        let target_norm = if cfg!(windows) {
            Some(dir.to_string_lossy().to_lowercase())
        } else {
            None
        };

        let mut album_ids = std::collections::HashSet::new();
        for row in rows {
            let (path, album_artist, artist, album) = row.map_err(|e| e.to_string())?;
            let Some(parent) = std::path::Path::new(&path).parent() else {
                continue;
            };
            let matches = match &target_norm {
                Some(t) => parent.to_string_lossy().to_lowercase() == *t,
                None => parent == dir,
            };
            if matches {
                let aa = if album_artist.trim().is_empty() {
                    artist
                } else {
                    album_artist
                };
                album_ids.insert(make_album_id(&aa, &album));
            }
        }
        Ok(album_ids.len())
    }

    pub fn get_tracks(&self, sort_by: &str, ascending: bool) -> Result<Vec<Track>, String> {
        let order_col = match sort_by {
            "artist" => "artist COLLATE NOCASE",
            "album" => "album COLLATE NOCASE",
            "year" => "COALESCE(year, 0)",
            "date_added" => "date_added",
            "duration" => "duration_ms",
            _ => "title COLLATE NOCASE",
        };
        let dir = if ascending { "ASC" } else { "DESC" };
        let sql = format!(
            "SELECT id, path, title, artist, album, album_artist, genre, year,
                    track_number, disc_number, duration_ms, codec, bitrate_kbps,
                    sample_rate, bit_depth, channels, replaygain_track_db,
                    replaygain_album_db, cover_hash, cover_path, accent_color,
                    surface_color, provider_id, date_added
             FROM tracks
             ORDER BY {order_col} {dir}, COALESCE(disc_number, 1) ASC, COALESCE(track_number, 0) ASC"
        );
        let conn = self.conn.lock();
        let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
        let rows = stmt.query_map([], row_to_track).map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn get_albums(&self, sort_by: &str, ascending: bool) -> Result<Vec<Album>, String> {
        let conn = self.conn.lock();
        let mut stmt = conn
            .prepare(
                "SELECT title, album_artist, artist, album, year, duration_ms,
                        cover_path, accent_color, surface_color, date_added
                 FROM tracks
                 ORDER BY COALESCE(disc_number, 1) ASC, COALESCE(track_number, 0) ASC, title COLLATE NOCASE ASC",
            )
            .map_err(|e| e.to_string())?;

        struct RowData {
            album_artist: String,
            album: String,
            year: Option<i32>,
            duration_ms: u64,
            cover_path: Option<String>,
            accent_color: String,
            surface_color: String,
            date_added: i64,
        }

        let rows = stmt
            .query_map([], |row| {
                let aa: String = row.get(1)?;
                let artist: String = row.get(2)?;
                Ok(RowData {
                    album_artist: if aa.trim().is_empty() { artist } else { aa },
                    album: row.get(3)?,
                    year: row.get(4)?,
                    duration_ms: row.get::<_, i64>(5)? as u64,
                    cover_path: row.get(6)?,
                    accent_color: row.get(7)?,
                    surface_color: row.get(8)?,
                    date_added: row.get(9)?,
                })
            })
            .map_err(|e| e.to_string())?;

        let mut map: std::collections::HashMap<String, (Album, i64)> =
            std::collections::HashMap::new();
        for r in rows {
            let r = r.map_err(|e| e.to_string())?;
            let id = make_album_id(&r.album_artist, &r.album);
            let entry = map.entry(id.clone()).or_insert_with(|| {
                (
                    Album {
                        id,
                        title: r.album.clone(),
                        artist: r.album_artist.clone(),
                        year: r.year,
                        track_count: 0,
                        total_duration_ms: 0,
                        cover_path: r.cover_path.clone(),
                        accent_color: r.accent_color.clone(),
                        surface_color: r.surface_color.clone(),
                    },
                    r.date_added,
                )
            });
            entry.0.track_count += 1;
            entry.0.total_duration_ms += r.duration_ms;
            if entry.0.year.is_none() && r.year.is_some() {
                entry.0.year = r.year;
            }
            if entry.0.cover_path.is_none() && r.cover_path.is_some() {
                entry.0.cover_path = r.cover_path;
                entry.0.accent_color = r.accent_color;
                entry.0.surface_color = r.surface_color;
            }
            if r.date_added > entry.1 {
                entry.1 = r.date_added;
            }
        }

        let mut albums: Vec<(Album, i64)> = map.into_values().collect();
        albums.sort_by(|(a, da), (b, db_)| {
            let ord = match sort_by {
                "artist" => a
                    .artist
                    .to_lowercase()
                    .cmp(&b.artist.to_lowercase())
                    .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase())),
                "year" => a
                    .year
                    .unwrap_or(0)
                    .cmp(&b.year.unwrap_or(0))
                    .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase())),
                "date_added" => da.cmp(db_),
                _ => a.title.to_lowercase().cmp(&b.title.to_lowercase()),
            };
            if ascending { ord } else { ord.reverse() }
        });

        Ok(albums.into_iter().map(|(a, _)| a).collect())
    }

    pub fn get_album_tracks(&self, album_id: &str) -> Result<Vec<Track>, String> {
        let all = self.get_tracks("title", true)?;
        let mut tracks: Vec<Track> = all
            .into_iter()
            .filter(|t| {
                let aa = if t.album_artist.trim().is_empty() {
                    &t.artist
                } else {
                    &t.album_artist
                };
                make_album_id(aa, &t.album) == album_id
            })
            .collect();
        tracks.sort_by(|a, b| {
            a.disc_number
                .unwrap_or(1)
                .cmp(&b.disc_number.unwrap_or(1))
                .then_with(|| {
                    a.track_number
                        .unwrap_or(9999)
                        .cmp(&b.track_number.unwrap_or(9999))
                })
                .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
        });
        Ok(tracks)
    }

    pub fn get_artist_detail(&self, artist_name: &str) -> Result<ArtistDetail, String> {
        let wanted = artist_name.trim().to_lowercase();
        let all_tracks = self.get_tracks("year", false)?;
        let matching_tracks: Vec<Track> = all_tracks
            .into_iter()
            .filter(|t| {
                t.artist.trim().to_lowercase() == wanted
                    || t.album_artist.trim().to_lowercase() == wanted
                    || t.artist
                        .split([',', ';', '/'])
                        .any(|part| part.trim().to_lowercase() == wanted)
            })
            .collect();

        let all_albums = self.get_albums("year", false)?;
        let matching_albums: Vec<Album> = all_albums
            .into_iter()
            .filter(|a| {
                a.artist.trim().to_lowercase() == wanted
                    || matching_tracks.iter().any(|t| {
                        let aa = if t.album_artist.trim().is_empty() {
                            &t.artist
                        } else {
                            &t.album_artist
                        };
                        make_album_id(aa, &t.album) == a.id
                    })
            })
            .collect();

        let total_duration_ms = matching_tracks.iter().map(|t| t.duration_ms).sum();
        let accent_color = matching_albums
            .first()
            .map(|a| a.accent_color.clone())
            .or_else(|| matching_tracks.first().map(|t| t.accent_color.clone()))
            .unwrap_or_else(|| "#d9822b".to_string());
        let surface_color = matching_albums
            .first()
            .map(|a| a.surface_color.clone())
            .or_else(|| matching_tracks.first().map(|t| t.surface_color.clone()))
            .unwrap_or_else(|| "#3a352f".to_string());

        Ok(ArtistDetail {
            name: artist_name.trim().to_string(),
            albums: matching_albums,
            tracks: matching_tracks,
            total_duration_ms,
            accent_color,
            surface_color,
        })
    }

    pub fn search(&self, query: &str) -> Result<Vec<Track>, String> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return self.get_tracks("title", true);
        }
        // Build safe FTS5 prefix query
        let fts_query: String = trimmed
            .split_whitespace()
            .map(|w| {
                let clean: String = w
                    .chars()
                    .filter(|c| c.is_alphanumeric() || *c == '_' || *c == '-')
                    .collect();
                if clean.is_empty() {
                    String::new()
                } else {
                    format!("\"{}\"*", clean)
                }
            })
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" ");

        if fts_query.is_empty() {
            return Ok(Vec::new());
        }

        let conn = self.conn.lock();
        let mut stmt = conn
            .prepare(
                "SELECT t.id, t.path, t.title, t.artist, t.album, t.album_artist, t.genre, t.year,
                        t.track_number, t.disc_number, t.duration_ms, t.codec, t.bitrate_kbps,
                        t.sample_rate, t.bit_depth, t.channels, t.replaygain_track_db,
                        t.replaygain_album_db, t.cover_hash, t.cover_path, t.accent_color,
                        t.surface_color, t.provider_id, t.date_added
                 FROM tracks_fts f
                 JOIN tracks t ON t.id = f.track_id
                 WHERE tracks_fts MATCH ?1
                 ORDER BY rank
                 LIMIT 200",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![fts_query], row_to_track)
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    // ---- Playlists ----

    pub fn get_playlists(&self) -> Result<Vec<Playlist>, String> {
        let conn = self.conn.lock();
        let mut stmt = conn
            .prepare("SELECT id, name, created_at, cover_path FROM playlists ORDER BY created_at DESC")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, Option<String>>(3)?,
                ))
            })
            .map_err(|e| e.to_string())?;

        let mut playlists = Vec::new();
        for r in rows {
            let (id, name, created_at, raw_custom_cover) = r.map_err(|e| e.to_string())?;
            let custom_cover_path = raw_custom_cover.filter(|p| {
                !p.trim().is_empty()
                    && (p.starts_with("http://")
                        || p.starts_with("https://")
                        || std::path::Path::new(p).is_file())
            });
            let track_count: u32 = conn
                .query_row(
                    "SELECT COUNT(*) FROM playlist_tracks WHERE playlist_id = ?1",
                    params![id],
                    |row| row.get(0),
                )
                .unwrap_or(0);
            let mut cover_stmt = conn
                .prepare(
                    "SELECT t.cover_path
                     FROM playlist_tracks pt
                     JOIN tracks t ON t.id = pt.track_id
                     WHERE pt.playlist_id = ?1
                       AND t.cover_path IS NOT NULL
                       AND t.cover_path != ''
                     GROUP BY t.cover_path
                     ORDER BY MIN(pt.position) ASC
                     LIMIT 4",
                )
                .map_err(|e| e.to_string())?;
            let covers = cover_stmt
                .query_map(params![id], |row| row.get::<_, String>(0))
                .map_err(|e| e.to_string())?
                .filter_map(Result::ok)
                .collect();

            playlists.push(Playlist {
                id,
                name,
                track_count,
                cover_paths: covers,
                custom_cover_path,
                created_at,
            });
        }
        Ok(playlists)
    }

    pub fn create_playlist(&self, name: &str) -> Result<Playlist, String> {
        let id = uuid_like_id(name);
        let now = chrono_now_secs();
        let conn = self.conn.lock();
        conn.execute(
            "INSERT INTO playlists (id, name, created_at) VALUES (?1, ?2, ?3)",
            params![id, name.trim(), now],
        )
        .map_err(|e| e.to_string())?;
        Ok(Playlist {
            id,
            name: name.trim().to_string(),
            track_count: 0,
            cover_paths: Vec::new(),
            custom_cover_path: None,
            created_at: now,
        })
    }

    pub fn rename_playlist(&self, id: &str, name: &str) -> Result<(), String> {
        let conn = self.conn.lock();
        conn.execute(
            "UPDATE playlists SET name = ?2 WHERE id = ?1",
            params![id, name.trim()],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn set_playlist_cover(&self, id: &str, cover_path: Option<&str>) -> Result<(), String> {
        let conn = self.conn.lock();
        let changed = conn
            .execute(
                "UPDATE playlists SET cover_path = ?2 WHERE id = ?1",
                params![id, cover_path],
            )
            .map_err(|e| e.to_string())?;
        if changed == 0 {
            return Err("Плейлист не найден".to_string());
        }
        Ok(())
    }

    pub fn delete_playlist(&self, id: &str) -> Result<(), String> {
        let conn = self.conn.lock();
        conn.execute("DELETE FROM playlists WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn get_playlist_tracks(&self, playlist_id: &str) -> Result<Vec<Track>, String> {
        let conn = self.conn.lock();
        let mut stmt = conn
            .prepare(
                "SELECT t.id, t.path, t.title, t.artist, t.album, t.album_artist, t.genre, t.year,
                        t.track_number, t.disc_number, t.duration_ms, t.codec, t.bitrate_kbps,
                        t.sample_rate, t.bit_depth, t.channels, t.replaygain_track_db,
                        t.replaygain_album_db, t.cover_hash, t.cover_path, t.accent_color,
                        t.surface_color, t.provider_id, t.date_added
                 FROM playlist_tracks pt
                 JOIN tracks t ON t.id = pt.track_id
                 WHERE pt.playlist_id = ?1
                 ORDER BY pt.position ASC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![playlist_id], row_to_track)
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn add_to_playlist(&self, playlist_id: &str, track_ids: &[String]) -> Result<(), String> {
        let mut conn = self.conn.lock();
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        let mut max_pos: i64 = tx
            .query_row(
                "SELECT COALESCE(MAX(position), -1) FROM playlist_tracks WHERE playlist_id = ?1",
                params![playlist_id],
                |row| row.get(0),
            )
            .unwrap_or(-1);
        for tid in track_ids {
            max_pos += 1;
            tx.execute(
                "INSERT OR IGNORE INTO playlist_tracks (playlist_id, track_id, position)
                 VALUES (?1, ?2, ?3)",
                params![playlist_id, tid, max_pos],
            )
            .map_err(|e| e.to_string())?;
        }
        tx.commit().map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn remove_from_playlist(&self, playlist_id: &str, track_id: &str) -> Result<(), String> {
        let conn = self.conn.lock();
        conn.execute(
            "DELETE FROM playlist_tracks WHERE playlist_id = ?1 AND track_id = ?2",
            params![playlist_id, track_id],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn reorder_playlist(&self, playlist_id: &str, track_ids: &[String]) -> Result<(), String> {
        let mut conn = self.conn.lock();
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        for (idx, tid) in track_ids.iter().enumerate() {
            tx.execute(
                "UPDATE playlist_tracks SET position = ?3 WHERE playlist_id = ?1 AND track_id = ?2",
                params![playlist_id, tid, idx as i64],
            )
            .map_err(|e| e.to_string())?;
        }
        tx.commit().map_err(|e| e.to_string())?;
        Ok(())
    }

    // ---- Settings ----

    pub fn get_setting_json<T: serde::de::DeserializeOwned>(&self, key: &str) -> Option<T> {
        let conn = self.conn.lock();
        let val: Option<String> = conn
            .query_row(
                "SELECT value FROM settings WHERE key = ?1",
                params![key],
                |row| row.get(0),
            )
            .optional()
            .ok()
            .flatten();
        val.and_then(|s| serde_json::from_str(&s).ok())
    }

    pub fn set_setting_json<T: serde::Serialize>(&self, key: &str, value: &T) -> Result<(), String> {
        let json = serde_json::to_string(value).map_err(|e| e.to_string())?;
        let conn = self.conn.lock();
        conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, json],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn get_audio_settings(&self) -> AudioSettings {
        self.get_setting_json("audio_settings").unwrap_or_default()
    }

    pub fn set_audio_settings(&self, s: &AudioSettings) -> Result<(), String> {
        self.set_setting_json("audio_settings", s)
    }

    pub fn get_app_settings(&self) -> AppSettings {
        self.get_setting_json("app_settings").unwrap_or_default()
    }

    pub fn set_app_settings(&self, s: &AppSettings) -> Result<(), String> {
        self.set_setting_json("app_settings", s)
    }

    // ---- Lyrics Cache ----

    pub fn get_cached_lyrics(&self, track_id: &str) -> Option<(bool, String, String)> {
        let conn = self.conn.lock();
        conn.query_row(
            "SELECT synced, source, content FROM lyrics_cache WHERE track_id = ?1",
            params![track_id],
            |row| {
                let synced: i64 = row.get(0)?;
                let source: String = row.get(1)?;
                let content: String = row.get(2)?;
                Ok((synced != 0, source, content))
            },
        )
        .optional()
        .ok()
        .flatten()
    }

    pub fn set_cached_lyrics(
        &self,
        track_id: &str,
        synced: bool,
        source: &str,
        content: &str,
    ) -> Result<(), String> {
        let now = chrono_now_secs();
        let conn = self.conn.lock();
        conn.execute(
            "INSERT INTO lyrics_cache (track_id, synced, source, content, fetched_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(track_id) DO UPDATE SET
                 synced = excluded.synced,
                 source = excluded.source,
                 content = excluded.content,
                 fetched_at = excluded.fetched_at",
            params![track_id, if synced { 1i64 } else { 0i64 }, source, content, now],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }
}

fn row_to_track(row: &rusqlite::Row<'_>) -> rusqlite::Result<Track> {
    Ok(Track {
        id: row.get(0)?,
        path: row.get(1)?,
        title: row.get(2)?,
        artist: row.get(3)?,
        album: row.get(4)?,
        album_artist: row.get(5)?,
        genre: row.get(6)?,
        year: row.get(7)?,
        track_number: row.get(8)?,
        disc_number: row.get(9)?,
        duration_ms: row.get::<_, i64>(10)? as u64,
        codec: row.get(11)?,
        bitrate_kbps: row.get(12)?,
        sample_rate: row.get(13)?,
        bit_depth: row.get::<_, Option<i32>>(14)?.map(|v| v as u16),
        channels: row.get::<_, i32>(15)? as u16,
        replaygain_track_db: row.get(16)?,
        replaygain_album_db: row.get(17)?,
        cover_hash: row.get(18)?,
        cover_path: row.get(19)?,
        accent_color: row.get(20)?,
        surface_color: row.get(21)?,
        provider_id: row.get(22)?,
        date_added: row.get(23)?,
    })
}

fn path_is_under(path: &str, root: &str) -> bool {
    let norm = |s: &str| {
        let mut out = s.replace('\\', "/");
        if cfg!(windows) {
            out = out.to_lowercase();
        }
        while out.len() > 1 && out.ends_with('/') {
            out.pop();
        }
        out
    };
    let p = norm(path);
    let r = norm(root);
    if p == r {
        return true;
    }
    if r == "/" {
        return p.starts_with('/');
    }
    p.starts_with(&r) && p.as_bytes().get(r.len()) == Some(&b'/')
}

pub fn chrono_now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn uuid_like_id(seed: &str) -> String {
    use sha2::{Digest, Sha256};
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let mut hasher = Sha256::new();
    hasher.update(seed.as_bytes());
    hasher.update(nanos.to_le_bytes());
    hex::encode(&hasher.finalize()[..12])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_track(id: &str, title: &str, artist: &str, album: &str, num: u32) -> Track {
        Track {
            id: id.to_string(),
            path: format!("/music/{id}.flac"),
            title: title.to_string(),
            artist: artist.to_string(),
            album: album.to_string(),
            album_artist: artist.to_string(),
            genre: "Progressive Rock".to_string(),
            year: Some(2026),
            track_number: Some(num),
            disc_number: Some(1),
            duration_ms: 180_000,
            codec: "FLAC".to_string(),
            bitrate_kbps: 1600,
            sample_rate: 48000,
            bit_depth: Some(24),
            channels: 2,
            replaygain_track_db: Some(-3.5),
            replaygain_album_db: Some(-2.8),
            cover_hash: None,
            cover_path: None,
            accent_color: "#c89646".to_string(),
            surface_color: "#524329".to_string(),
            provider_id: "local".to_string(),
            date_added: 1000 + num as i64,
        }
    }

    #[test]
    fn db_tracks_albums_fts_and_playlists() {
        let db = Database::open_in_memory().unwrap();
        let t1 = sample_track("t1", "Near Death", "Polyphia", "BE NOT AFRAID", 1);
        let t2 = sample_track("t2", "Screwtape", "Polyphia", "BE NOT AFRAID", 2);
        db.upsert_tracks_batch(&[(t1.clone(), 1, 100), (t2.clone(), 2, 200)])
            .unwrap();

        let albums = db.get_albums("title", true).unwrap();
        assert_eq!(albums.len(), 1);
        assert_eq!(albums[0].track_count, 2);
        assert_eq!(albums[0].total_duration_ms, 360_000);

        let found = db.search("screw").unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id, "t2");

        let pl = db.create_playlist("Favorites").unwrap();
        db.add_to_playlist(&pl.id, &["t1".into(), "t2".into()])
            .unwrap();
        let pts = db.get_playlist_tracks(&pl.id).unwrap();
        assert_eq!(pts.len(), 2);
        assert_eq!(pts[0].id, "t1");

        db.reorder_playlist(&pl.id, &["t2".into(), "t1".into()])
            .unwrap();
        let pts2 = db.get_playlist_tracks(&pl.id).unwrap();
        assert_eq!(pts2[0].id, "t2");
        assert_eq!(pts2[1].id, "t1");

        assert!(db.get_cached_lyrics("t1").is_none());
        db.set_cached_lyrics("t1", true, "lrclib", "[00:01.00]Hello")
            .unwrap();
        let cached = db.get_cached_lyrics("t1").unwrap();
        assert!(cached.0);
        assert_eq!(cached.1, "lrclib");
        assert_eq!(cached.2, "[00:01.00]Hello");

        let artist_det = db.get_artist_detail("polyphia").unwrap();
        assert_eq!(artist_det.albums.len(), 1);
        assert_eq!(artist_det.tracks.len(), 2);
        assert_eq!(artist_det.total_duration_ms, 360_000);
    }

    #[test]
    fn remove_missing_paths_preserves_unmounted_drive_tracks_and_playlists() {
        let db = Database::open_in_memory().unwrap();
        let mut t_mounted = sample_track("m1", "Gone", "A", "Al", 1);
        t_mounted.path = "/mounted/gone.flac".to_string();
        let mut t_offline = sample_track("o1", "Keep", "A", "Al", 2);
        t_offline.path = "/nas/keep.flac".to_string();
        let mut t_removed_root = sample_track("r1", "Drop", "A", "Al", 3);
        t_removed_root.path = "/old_root/drop.flac".to_string();
        db.upsert_tracks_batch(&[
            (t_mounted, 1, 10),
            (t_offline, 1, 10),
            (t_removed_root, 1, 10),
        ])
        .unwrap();

        let pl = db.create_playlist("Mix").unwrap();
        db.add_to_playlist(&pl.id, &["m1".into(), "o1".into(), "r1".into()])
            .unwrap();

        let seen = std::collections::HashSet::new();
        let accessible = vec!["/mounted".to_string()];
        let all_folders = vec!["/mounted".to_string(), "/nas".to_string()];
        let removed = db
            .remove_missing_paths(&seen, &accessible, &all_folders)
            .unwrap();
        assert_eq!(removed, 2);

        let left = db.get_playlist_tracks(&pl.id).unwrap();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].id, "o1");
    }

    #[test]
    fn sample_tracks_survive_missing_path_scan_and_delete_cleanly() {
        let db = Database::open_in_memory().unwrap();
        let mut t_sample = sample_track("s1", "Amber Twilight", "Era", "Sample", 1);
        t_sample.path = "/app/sample/Amber Twilight.mp3".to_string();
        t_sample.provider_id = "sample".to_string();
        db.upsert_tracks_batch(&[(t_sample, 1, 100)]).unwrap();
        assert!(db.has_sample_tracks().unwrap());
        assert!(!db.has_non_sample_tracks().unwrap());

        let pl = db.create_playlist("Demo").unwrap();
        db.add_to_playlist(&pl.id, &["s1".into()]).unwrap();

        let removed = db
            .remove_missing_paths(&std::collections::HashSet::new(), &[], &[])
            .unwrap();
        assert_eq!(removed, 0);
        assert!(db.has_sample_tracks().unwrap());

        let deleted = db.delete_sample_tracks().unwrap();
        assert_eq!(deleted, 1);
        assert!(!db.has_sample_tracks().unwrap());
        assert_eq!(db.get_playlist_tracks(&pl.id).unwrap().len(), 0);
    }

    #[test]
    fn update_album_cover_and_count_distinct_albums_in_dir() {
        let db = Database::open_in_memory().unwrap();
        let mut t1 = sample_track("a1", "Track 1", "Polyphia", "The Most Hated", 1);
        t1.path = "/music/most_hated/01.flac".to_string();
        let mut t2 = sample_track("a2", "Track 2", "Polyphia", "The Most Hated", 2);
        t2.path = "/music/most_hated/02.flac".to_string();
        let mut t3 = sample_track("b1", "Track 1", "Artist B", "Album B", 1);
        t3.path = "/music/mixed/01.flac".to_string();
        let mut t4 = sample_track("b2", "Track 2", "Artist C", "Album C", 1);
        t4.path = "/music/mixed/02.flac".to_string();
        db.upsert_tracks_batch(&[(t1, 1, 10), (t2, 1, 10), (t3, 1, 10), (t4, 1, 10)])
            .unwrap();

        let album_id = make_album_id("Polyphia", "The Most Hated");
        let updated = db
            .update_album_cover(&album_id, "abc123", "/cache/abc123.jpg", "#112233", "#445566")
            .unwrap();
        assert_eq!(updated.len(), 2);
        assert!(updated
            .iter()
            .all(|t| t.cover_path.as_deref() == Some("/cache/abc123.jpg")
                && t.cover_hash.as_deref() == Some("abc123")
                && t.accent_color == "#112233"
                && t.surface_color == "#445566"));

        let reloaded = db.get_album_tracks(&album_id).unwrap();
        assert!(reloaded
            .iter()
            .all(|t| t.cover_path.as_deref() == Some("/cache/abc123.jpg")));

        assert_eq!(
            db.count_distinct_albums_in_dir(std::path::Path::new("/music/most_hated"))
                .unwrap(),
            1
        );
        assert_eq!(
            db.count_distinct_albums_in_dir(std::path::Path::new("/music/mixed"))
                .unwrap(),
            2
        );
    }

    #[test]
    fn legacy_playlists_table_migrates_cover_path_column() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "PRAGMA foreign_keys=ON;
             CREATE TABLE playlists (
                 id TEXT PRIMARY KEY,
                 name TEXT NOT NULL,
                 created_at INTEGER NOT NULL
             );
             INSERT INTO playlists (id, name, created_at) VALUES ('p1', 'Old Mix', 100);",
        )
        .unwrap();
        let db = Database {
            conn: Mutex::new(conn),
        };
        db.init_schema().unwrap();
        let pls = db.get_playlists().unwrap();
        assert_eq!(pls.len(), 1);
        assert_eq!(pls[0].id, "p1");
        assert_eq!(pls[0].custom_cover_path, None);
    }

    #[test]
    fn playlist_collage_distinct_order_and_custom_cover() {
        let db = Database::open_in_memory().unwrap();
        let mut t1 = sample_track("t1", "Song 1", "A", "Al1", 1);
        t1.cover_path = Some("/c/1.jpg".to_string());
        let mut t2 = sample_track("t2", "Song 2", "B", "Al2", 1);
        t2.cover_path = Some("/c/2.jpg".to_string());
        let mut t3 = sample_track("t3", "Song 3", "A", "Al1", 2);
        t3.cover_path = Some("/c/1.jpg".to_string());
        let mut t4 = sample_track("t4", "Song 4", "C", "Al3", 1);
        t4.cover_path = Some("/c/3.jpg".to_string());
        db.upsert_tracks_batch(&[
            (t1, 1, 10),
            (t2, 1, 10),
            (t3, 1, 10),
            (t4, 1, 10),
        ])
        .unwrap();

        let pl = db.create_playlist("Collage").unwrap();
        db.add_to_playlist(&pl.id, &["t1".into(), "t2".into(), "t3".into(), "t4".into()])
            .unwrap();

        let list = db.get_playlists().unwrap();
        assert_eq!(list[0].cover_paths, vec!["/c/1.jpg", "/c/2.jpg", "/c/3.jpg"]);
        assert_eq!(list[0].custom_cover_path, None);

        let tmp = std::env::temp_dir().join(format!("era_pl_cover_{}.jpg", std::process::id()));
        std::fs::write(&tmp, b"fake").unwrap();
        let tmp_str = tmp.to_string_lossy().to_string();

        db.set_playlist_cover(&pl.id, Some(&tmp_str)).unwrap();
        let with_custom = db.get_playlists().unwrap();
        assert_eq!(with_custom[0].custom_cover_path.as_deref(), Some(tmp_str.as_str()));
        assert_eq!(
            with_custom[0].cover_paths,
            vec!["/c/1.jpg", "/c/2.jpg", "/c/3.jpg"]
        );

        db.set_playlist_cover(&pl.id, None).unwrap();
        let cleared = db.get_playlists().unwrap();
        assert_eq!(cleared[0].custom_cover_path, None);
        assert_eq!(
            cleared[0].cover_paths,
            vec!["/c/1.jpg", "/c/2.jpg", "/c/3.jpg"]
        );

        assert!(db.set_playlist_cover("missing-id", None).is_err());
        let _ = std::fs::remove_file(&tmp);
    }
}
