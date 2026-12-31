use crate::models::{LyricLine, LyricsResponse};
use lofty::file::TaggedFileExt;
use lofty::probe::Probe;
use lofty::tag::ItemKey;
use serde::Deserialize;
use std::path::Path;
use std::time::Duration;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LrclibTrack {
    #[serde(default)]
    duration: f64,
    synced_lyrics: Option<String>,
    plain_lyrics: Option<String>,
}

/// Fetches synced or plain lyrics from the open LRCLIB API.
/// Returns `Some((raw_text, is_synced))` on hit, or `None` on miss/offline error.
pub async fn fetch_online_lyrics_lrclib(
    artist: &str,
    title: &str,
    album: &str,
    duration_ms: u64,
) -> Option<(String, bool)> {
    let artist_clean = artist.trim();
    let title_clean = title.trim();
    if title_clean.is_empty() {
        return None;
    }

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(6))
        .user_agent(concat!("Era/", env!("CARGO_PKG_VERSION"), " (Hi-Fi Music Player)"))
        .build()
        .ok()?;

    let dur_secs = (duration_ms / 1000) as f64;

    // 1. Exact lookup via /api/get
    let mut query: Vec<(&str, String)> = vec![
        ("artist_name", artist_clean.to_string()),
        ("track_name", title_clean.to_string()),
    ];
    if !album.trim().is_empty() && album.trim() != "Unknown Album" {
        query.push(("album_name", album.trim().to_string()));
    }
    if duration_ms > 0 {
        query.push(("duration", (duration_ms / 1000).to_string()));
    }

    if let Ok(resp) = client
        .get("https://lrclib.net/api/get")
        .query(&query)
        .send()
        .await
    {
        if resp.status().is_success() {
            if let Ok(item) = resp.json::<LrclibTrack>().await {
                if let Some(s) = item.synced_lyrics.filter(|s| !s.trim().is_empty()) {
                    return Some((s, true));
                }
                if let Some(p) = item.plain_lyrics.filter(|s| !s.trim().is_empty()) {
                    return Some((p, false));
                }
            }
        }
    }

    // 2. Fuzzy search fallback via /api/search
    let search_q = [
        ("track_name", title_clean.to_string()),
        ("artist_name", artist_clean.to_string()),
    ];
    let resp = client
        .get("https://lrclib.net/api/search")
        .query(&search_q)
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let items: Vec<LrclibTrack> = resp.json().await.ok()?;

    let mut best_synced: Option<(f64, String)> = None;
    let mut best_plain: Option<(f64, String)> = None;
    for item in items {
        let diff = if dur_secs > 0.0 && item.duration > 0.0 {
            (item.duration - dur_secs).abs()
        } else {
            0.0
        };
        if let Some(s) = item.synced_lyrics.filter(|s| !s.trim().is_empty()) {
            if best_synced.as_ref().map(|(d, _)| diff < *d).unwrap_or(true) {
                best_synced = Some((diff, s));
            }
        } else if let Some(p) = item.plain_lyrics.filter(|s| !s.trim().is_empty()) {
            if best_plain.as_ref().map(|(d, _)| diff < *d).unwrap_or(true) {
                best_plain = Some((diff, p));
            }
        }
    }

    if let Some((_, s)) = best_synced {
        return Some((s, true));
    }
    best_plain.map(|(_, p)| (p, false))
}

pub fn load_lyrics_for_track(audio_path: &Path) -> LyricsResponse {
    // 1. Prefer sidecar .lrc file
    let lrc_path = audio_path.with_extension("lrc");
    if lrc_path.is_file() {
        if let Ok(text) = std::fs::read_to_string(&lrc_path) {
            let parsed = parse_lrc(&text);
            if !parsed.lines.is_empty() {
                return LyricsResponse {
                    synced: parsed.synced,
                    source: "lrc".to_string(),
                    lines: parsed.lines,
                };
            }
        }
    }

    // 2. Fall back to embedded USLT / LYRICS tag
    if let Ok(probe) = Probe::open(audio_path) {
        if let Ok(tagged) = probe.read() {
            if let Some(tag) = tagged.primary_tag().or_else(|| tagged.first_tag()) {
                if let Some(lyrics) = tag.get_string(&ItemKey::Lyrics) {
                    let parsed = parse_lrc(lyrics);
                    if !parsed.lines.is_empty() {
                        return LyricsResponse {
                            synced: parsed.synced,
                            source: "embedded".to_string(),
                            lines: parsed.lines,
                        };
                    }
                }
            }
        }
    }

    LyricsResponse {
        synced: false,
        source: "none".to_string(),
        lines: Vec::new(),
    }
}

pub fn parse_lrc(content: &str) -> LyricsResponse {
    let mut synced_lines: Vec<LyricLine> = Vec::new();
    let mut plain_lines: Vec<LyricLine> = Vec::new();
    let mut has_timestamps = false;

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        let mut rest = line;
        let mut timestamps: Vec<u64> = Vec::new();
        while rest.starts_with('[') {
            if let Some(close_idx) = rest.find(']') {
                let tag = &rest[1..close_idx];
                if let Some(ms) = parse_timestamp(tag) {
                    timestamps.push(ms);
                    rest = &rest[close_idx + 1..];
                } else {
                    // Metadata tag like [ar:Artist] or [ti:Title]
                    timestamps.clear();
                    rest = "";
                    break;
                }
            } else {
                break;
            }
        }
        let text = rest.trim().to_string();
        if !timestamps.is_empty() {
            has_timestamps = true;
            for ms in timestamps {
                synced_lines.push(LyricLine {
                    time_ms: Some(ms),
                    text: text.clone(),
                });
            }
        } else if !text.is_empty() {
            plain_lines.push(LyricLine {
                time_ms: None,
                text,
            });
        }
    }

    if has_timestamps {
        synced_lines.sort_by_key(|l| l.time_ms.unwrap_or(0));
        LyricsResponse {
            synced: true,
            source: "lrc".to_string(),
            lines: synced_lines,
        }
    } else {
        LyricsResponse {
            synced: false,
            source: "lrc".to_string(),
            lines: plain_lines,
        }
    }
}

fn parse_timestamp(s: &str) -> Option<u64> {
    let (min_str, sec_part) = s.split_once(':')?;
    let mins: u64 = min_str.trim().parse().ok()?;
    let (secs_str, frac_str) = if let Some((a, b)) = sec_part.split_once('.') {
        (a, b)
    } else if let Some((a, b)) = sec_part.split_once(':') {
        (a, b)
    } else {
        (sec_part, "0")
    };
    let secs: u64 = secs_str.trim().parse().ok()?;
    let frac = frac_str.trim();
    if !frac.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let ms: u64 = match frac.len() {
        0 => 0,
        1 => frac.parse::<u64>().ok()? * 100,
        2 => frac.parse::<u64>().ok()? * 10,
        _ => frac.chars().take(3).collect::<String>().parse::<u64>().ok()?,
    };
    Some(mins * 60_000 + secs * 1_000 + ms)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_sorts_lrc_timestamps() {
        let input = "[ti:Test]\n[01:02.50]Second line\n[00:10.25][00:30.00]Repeated\n";
        let res = parse_lrc(input);
        assert!(res.synced);
        assert_eq!(res.lines.len(), 3);
        assert_eq!(res.lines[0].time_ms, Some(10_250));
        assert_eq!(res.lines[0].text, "Repeated");
        assert_eq!(res.lines[1].time_ms, Some(30_000));
        assert_eq!(res.lines[2].time_ms, Some(62_500));
        assert_eq!(res.lines[2].text, "Second line");
    }

    #[test]
    fn non_ascii_fraction_does_not_panic() {
        let res = parse_lrc("[00:10.абв]test\nplain line\n");
        assert!(!res.synced);
        assert_eq!(res.lines.len(), 1);
        assert_eq!(res.lines[0].text, "plain line");
    }
}
