use crate::models::WallhavenWallpaper;
use serde::Deserialize;
use std::sync::OnceLock;
use std::time::Duration;

const WALLHAVEN_SEARCH_BASE: &str = "https://wallhaven.cc/api/v1/search";

fn http_client() -> Result<&'static reqwest::Client, String> {
    static CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(10))
                .timeout(Duration::from_secs(20))
                .user_agent(concat!("Era/", env!("CARGO_PKG_VERSION"), " (Hi-Fi Music Player)"))
                .build()
                .map_err(|e| format!("HTTP client error: {e}"))
        })
        .as_ref()
        .map_err(Clone::clone)
}

fn encode_query(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else if b == b' ' {
            out.push('+');
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

pub fn build_search_url(query: &str, sorting: &str) -> String {
    let q = query.trim();
    let effective_q = if q.is_empty() { "pixel art" } else { q };
    let sort = match sorting {
        "random" | "favorites" | "relevance" | "toplist" => sorting,
        _ => "toplist",
    };
    let mut url = format!(
        "{WALLHAVEN_SEARCH_BASE}?q={}&purity=100&categories=111&ratios=landscape&atleast=1920x1080&sorting={sort}",
        encode_query(effective_q)
    );
    if sort == "toplist" {
        url.push_str("&topRange=1y");
    }
    url
}

#[derive(Deserialize)]
struct SearchResponse {
    #[serde(default)]
    data: Vec<RawWallpaper>,
}

#[derive(Deserialize)]
struct RawWallpaper {
    id: String,
    path: String,
    #[serde(default)]
    resolution: String,
    #[serde(default)]
    dimension_x: u32,
    #[serde(default)]
    dimension_y: u32,
    thumbs: Option<RawThumbs>,
}

#[derive(Deserialize)]
struct RawThumbs {
    large: Option<String>,
    small: Option<String>,
    original: Option<String>,
}

fn parse_search_response(json_text: &str) -> Result<Vec<WallhavenWallpaper>, String> {
    let parsed: SearchResponse = serde_json::from_str(json_text).map_err(|e| {
        if crate::i18n::is_english() {
            format!("Failed to parse Wallhaven response: {e}")
        } else {
            format!("Ошибка разбора ответа Wallhaven: {e}")
        }
    })?;
    Ok(parsed
        .data
        .into_iter()
        .map(|w| {
            let thumb_url = w
                .thumbs
                .and_then(|t| t.large.or(t.small).or(t.original))
                .unwrap_or_else(|| w.path.clone());
            WallhavenWallpaper {
                id: w.id,
                path: w.path,
                thumb_url,
                resolution: w.resolution,
                width: w.dimension_x,
                height: w.dimension_y,
            }
        })
        .collect())
}

pub async fn search_wallpapers(
    query: &str,
    sorting: Option<&str>,
) -> Result<Vec<WallhavenWallpaper>, String> {
    let url = build_search_url(query, sorting.unwrap_or("toplist"));
    let client = http_client()?;

    let mut resp_opt = None;
    for attempt in 0..2 {
        match client.get(&url).send().await {
            Ok(r) => {
                resp_opt = Some(r);
                break;
            }
            Err(e) => {
                let retryable = e.is_connect() || e.is_timeout() || e.is_request();
                if attempt == 0 && retryable {
                    tokio::time::sleep(Duration::from_millis(350)).await;
                    continue;
                }
                return Err(if crate::i18n::is_english() {
                    format!("Failed to connect to Wallhaven: {e}")
                } else {
                    format!("Ошибка подключения к Wallhaven: {e}")
                });
            }
        }
    }

    let resp = resp_opt.ok_or_else(|| {
        crate::i18n::tr(
            "Ошибка подключения к Wallhaven.",
            "Failed to connect to Wallhaven.",
        )
        .to_string()
    })?;
    if resp.status().as_u16() == 429 {
        return Err(crate::i18n::tr(
            "Слишком много запросов к Wallhaven — подождите пару секунд.",
            "Too many requests to Wallhaven — please wait a few seconds.",
        )
        .to_string());
    }
    if !resp.status().is_success() {
        return Err(if crate::i18n::is_english() {
            format!("Wallhaven returned HTTP {}", resp.status())
        } else {
            format!("Wallhaven вернул HTTP {}", resp.status())
        });
    }

    let body = resp.text().await.map_err(|e| {
        if crate::i18n::is_english() {
            format!("Failed to read Wallhaven response: {e}")
        } else {
            format!("Ошибка чтения ответа Wallhaven: {e}")
        }
    })?;
    parse_search_response(&body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_search_url_enforces_sfw_and_landscape() {
        let url = build_search_url(" night city ", "toplist");
        assert!(url.contains("q=night+city"));
        assert!(url.contains("purity=100"));
        assert!(url.contains("categories=111"));
        assert!(url.contains("ratios=landscape"));
        assert!(url.contains("atleast=1920x1080"));
        assert!(url.contains("sorting=toplist"));
        assert!(url.contains("topRange=1y"));

        let fallback = build_search_url("   ", "random");
        assert!(fallback.contains("q=pixel+art"));
        assert!(fallback.contains("sorting=random"));
        assert!(!fallback.contains("topRange="));
    }

    #[test]
    fn parses_wallhaven_search_response() {
        let sample = r#"{
            "data": [{
                "id": "213edy",
                "resolution": "3640x2048",
                "dimension_x": 3640,
                "dimension_y": 2048,
                "path": "https://w.wallhaven.cc/full/21/wallhaven-213edy.png",
                "thumbs": {
                    "large": "https://th.wallhaven.cc/lg/21/213edy.jpg",
                    "small": "https://th.wallhaven.cc/small/21/213edy.jpg"
                }
            }]
        }"#;
        let items = parse_search_response(sample).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].id, "213edy");
        assert_eq!(items[0].thumb_url, "https://th.wallhaven.cc/lg/21/213edy.jpg");
        assert_eq!(items[0].width, 3640);
        assert_eq!(items[0].height, 2048);
    }
}
