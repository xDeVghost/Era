use crate::audio::engine::{AudioEngine, EngineCommand};
use crate::db::Database;
use crate::library::palette;
use serde::Deserialize;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

const MAX_COVER_BYTES: usize = 15 * 1024 * 1024;
const MB_API_BASE: &str = "https://musicbrainz.org/ws/2";
const CAA_BASE: &str = "https://coverartarchive.org";

fn http_client() -> Result<&'static reqwest::Client, String> {
    static CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(10))
                .timeout(Duration::from_secs(20))
                .user_agent(format!(
                    "Era-Player/{} ( https://github.com/xDeVghost/Era )",
                    env!("CARGO_PKG_VERSION")
                ))
                .build()
                .map_err(|e| format!("Failed to build cover art HTTP client: {e}"))
        })
        .as_ref()
        .map_err(Clone::clone)
}

#[derive(Debug, Deserialize)]
struct MbReleaseGroupResp {
    #[serde(rename = "release-groups", default)]
    release_groups: Vec<MbCandidate>,
}

#[derive(Debug, Deserialize)]
struct MbReleaseResp {
    #[serde(default)]
    releases: Vec<MbCandidate>,
}

#[derive(Debug, Clone, Deserialize)]
struct MbCandidate {
    id: String,
    #[serde(default)]
    score: u32,
}

pub fn is_placeholder(s: &str) -> bool {
    let norm = s.trim().to_lowercase();
    norm.is_empty()
        || matches!(
            norm.as_str(),
            "unknown artist"
                | "unknown album"
                | "неизвестный исполнитель"
                | "неизвестный альбом"
                | "various artists"
        )
}

pub fn escape_lucene(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        if matches!(
            ch,
            '\\' | '"'
                | '+'
                | '-'
                | '&'
                | '|'
                | '!'
                | '('
                | ')'
                | '{'
                | '}'
                | '['
                | ']'
                | '^'
                | '~'
                | '*'
                | '?'
                | ':'
                | '/'
        ) {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

fn select_candidate_mbids(candidates: &[MbCandidate], min_score: u32, limit: usize) -> Vec<String> {
    candidates
        .iter()
        .filter(|c| c.score >= min_score && !c.id.trim().is_empty())
        .take(limit)
        .map(|c| c.id.clone())
        .collect()
}

async fn download_valid_image(client: &reqwest::Client, url: &str) -> Option<Vec<u8>> {
    let resp = client.get(url).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    if let Some(len) = resp.content_length() {
        if len == 0 || len as usize > MAX_COVER_BYTES {
            return None;
        }
    }
    let bytes = resp.bytes().await.ok()?;
    if bytes.is_empty() || bytes.len() > MAX_COVER_BYTES {
        return None;
    }
    if image::load_from_memory(&bytes).is_err() {
        return None;
    }
    Some(bytes.to_vec())
}

/// Searches MusicBrainz + Cover Art Archive for the front cover of `(artist, album)`.
/// Returns `Ok(None)` when no matching cover is available.
pub async fn fetch_cover_bytes(artist: &str, album: &str) -> Result<Option<Vec<u8>>, String> {
    if is_placeholder(artist) || is_placeholder(album) {
        return Ok(None);
    }
    let client = http_client()?;
    let esc_artist = escape_lucene(artist.trim());
    let esc_album = escape_lucene(album.trim());

    // 1. Search release-group first (best canonical artwork across editions)
    let rg_query = format!(r#"releasegroup:"{esc_album}" AND artist:"{esc_artist}""#);
    let rg_resp = client
        .get(format!("{MB_API_BASE}/release-group/"))
        .query(&[("query", rg_query.as_str()), ("fmt", "json"), ("limit", "5")])
        .send()
        .await
        .map_err(|e| format!("MusicBrainz request failed: {e}"))?;

    if rg_resp.status().is_success() {
        if let Ok(parsed) = rg_resp.json::<MbReleaseGroupResp>().await {
            for mbid in select_candidate_mbids(&parsed.release_groups, 70, 3) {
                let url_500 = format!("{CAA_BASE}/release-group/{mbid}/front-500");
                if let Some(bytes) = download_valid_image(client, &url_500).await {
                    return Ok(Some(bytes));
                }
                let url_full = format!("{CAA_BASE}/release-group/{mbid}/front");
                if let Some(bytes) = download_valid_image(client, &url_full).await {
                    return Ok(Some(bytes));
                }
            }
        }
    }

    // Respect MusicBrainz 1 req/sec rate limit before fallback release search
    tokio::time::sleep(Duration::from_millis(1100)).await;

    // 2. Fallback: search specific releases
    let rel_query = format!(r#"release:"{esc_album}" AND artist:"{esc_artist}""#);
    let rel_resp = client
        .get(format!("{MB_API_BASE}/release/"))
        .query(&[("query", rel_query.as_str()), ("fmt", "json"), ("limit", "5")])
        .send()
        .await
        .map_err(|e| format!("MusicBrainz release request failed: {e}"))?;

    if rel_resp.status().is_success() {
        if let Ok(parsed) = rel_resp.json::<MbReleaseResp>().await {
            for mbid in select_candidate_mbids(&parsed.releases, 75, 2) {
                let url_500 = format!("{CAA_BASE}/release/{mbid}/front-500");
                if let Some(bytes) = download_valid_image(client, &url_500).await {
                    return Ok(Some(bytes));
                }
            }
        }
    }

    Ok(None)
}

/// Caches cover image bytes, extracts palette, optionally saves `cover.*` into
/// single-album local folders, updates SQLite rows for the album, and refreshes
/// AudioEngine queue metadata.
pub fn apply_cover_bytes_to_album(
    db: &Database,
    engine: &AudioEngine,
    album_id: &str,
    bytes: &[u8],
    save_to_folder: bool,
    overwrite_folder_cover: bool,
) -> Result<String, String> {
    let (hash, cover_path, pal) = palette::cache_cover_and_palette(bytes)
        .ok_or_else(|| "Не удалось декодировать изображение обложки".to_string())?;

    if save_to_folder {
        let tracks = db.get_album_tracks(album_id)?;
        let mut unique_dirs: HashSet<PathBuf> = HashSet::new();
        for t in &tracks {
            if t.provider_id != "local" {
                continue;
            }
            if let Some(parent) = Path::new(&t.path).parent() {
                unique_dirs.insert(parent.to_path_buf());
            }
        }
        for dir in unique_dirs {
            if dir.is_dir() && db.count_distinct_albums_in_dir(&dir).unwrap_or(2) <= 1 {
                let _ = palette::save_cover_to_folder(&dir, bytes, overwrite_folder_cover);
            }
        }
    }

    let updated_tracks = db.update_album_cover(
        album_id,
        &hash,
        &cover_path,
        &pal.accent_color,
        &pal.surface_color,
    )?;
    for t in updated_tracks {
        engine.send(EngineCommand::UpdateTrackMetadata(t));
    }
    Ok(cover_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escape_lucene_escapes_special_chars() {
        assert_eq!(escape_lucene("AC/DC (Live): \"Best\""), r#"AC\/DC \(Live\)\: \"Best\""#);
        assert_eq!(escape_lucene("Simple Title"), "Simple Title");
        assert_eq!(escape_lucene("A+B-C*D?"), r#"A\+B\-C\*D\?"#);
    }

    #[test]
    fn placeholder_check_handles_unknowns() {
        assert!(is_placeholder(""));
        assert!(is_placeholder("   "));
        assert!(is_placeholder("Unknown Artist"));
        assert!(is_placeholder("unknown album"));
        assert!(is_placeholder("Неизвестный исполнитель"));
        assert!(is_placeholder("Неизвестный альбом"));
        assert!(is_placeholder("Various Artists"));
        assert!(!is_placeholder("Polyphia"));
        assert!(!is_placeholder("Remember That You Will Die"));
    }

    #[test]
    fn select_candidate_mbids_filters_by_score() {
        let list = vec![
            MbCandidate { id: "a".into(), score: 100 },
            MbCandidate { id: "b".into(), score: 75 },
            MbCandidate { id: "c".into(), score: 69 },
            MbCandidate { id: "d".into(), score: 90 },
            MbCandidate { id: "".into(), score: 95 },
        ];
        assert_eq!(select_candidate_mbids(&list, 70, 2), vec!["a", "b"]);
        assert_eq!(select_candidate_mbids(&list, 70, 5), vec!["a", "b", "d"]);
        assert_eq!(select_candidate_mbids(&list, 95, 5), vec!["a"]);
    }
}
