use crate::i18n::{is_english, tr};
use crate::models::{UpdateCheckResult, UpdateInstallResult, UpdateProgress};
use reqwest::header::{ACCEPT, USER_AGENT};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use tokio::io::AsyncWriteExt;

pub const GITHUB_OWNER: &str = "xDeVghost";
pub const GITHUB_REPO: &str = "Era";
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

const LATEST_RELEASE_API: &str = "https://api.github.com/repos/xDeVghost/Era/releases/latest";
const ALLOWED_DOWNLOAD_PREFIX: &str = "https://github.com/xDeVghost/Era/releases/download/";
const ALLOWED_REPO_URL_PREFIX: &str = "https://github.com/xDeVghost/Era";
const RELEASES_PAGE_URL: &str = "https://github.com/xDeVghost/Era/releases";

static INSTALL_IN_PROGRESS: AtomicBool = AtomicBool::new(false);

struct InstallGuard;

impl InstallGuard {
    fn acquire() -> Result<Self, String> {
        INSTALL_IN_PROGRESS
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .map(|_| Self)
            .map_err(|_| {
                tr(
                    "Обновление уже загружается или устанавливается.",
                    "An update is already downloading or installing.",
                )
                .to_string()
            })
    }
}

impl Drop for InstallGuard {
    fn drop(&mut self) {
        INSTALL_IN_PROGRESS.store(false, Ordering::SeqCst);
    }
}

#[derive(Debug, Clone, Deserialize)]
struct GhRelease {
    tag_name: String,
    name: Option<String>,
    body: Option<String>,
    html_url: Option<String>,
    published_at: Option<String>,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Debug, Clone, Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

fn api_client() -> Result<&'static reqwest::Client, String> {
    static CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(10))
                .timeout(Duration::from_secs(20))
                .user_agent(format!("Era-Player/{CURRENT_VERSION}"))
                .build()
                .map_err(|e| {
                    if is_english() {
                        format!("Failed to initialize update HTTP client: {e}")
                    } else {
                        format!("Ошибка инициализации HTTP-клиента обновлений: {e}")
                    }
                })
        })
        .as_ref()
        .map_err(Clone::clone)
}

fn download_client() -> Result<&'static reqwest::Client, String> {
    static CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(15))
                .read_timeout(Duration::from_secs(120))
                .user_agent(format!("Era-Player/{CURRENT_VERSION}"))
                .build()
                .map_err(|e| {
                    if is_english() {
                        format!("Failed to initialize update download client: {e}")
                    } else {
                        format!("Ошибка инициализации клиента загрузки обновлений: {e}")
                    }
                })
        })
        .as_ref()
        .map_err(Clone::clone)
}

/// Parses `v1.2.3-beta.1+build` into `(1, 2, 3, Some("beta.1"))`.
pub fn parse_semver(raw: &str) -> Option<(u64, u64, u64, Option<String>)> {
    let trimmed = raw.trim();
    let stripped = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);
    let no_build = stripped.split('+').next()?.trim();
    if no_build.is_empty() {
        return None;
    }

    let (core, pre) = match no_build.split_once('-') {
        Some((c, p)) => (c, Some(p.trim().to_string()).filter(|s| !s.is_empty())),
        None => (no_build, None),
    };

    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next()?.parse::<u64>().ok()?;
    let patch = parts.next()?.parse::<u64>().ok()?;
    if parts.next().is_some() {
        return None;
    }

    Some((major, minor, patch, pre))
}

pub fn is_newer_version(current: &str, latest: &str) -> bool {
    let (Some(cur), Some(lat)) = (parse_semver(current), parse_semver(latest)) else {
        return false;
    };

    let cur_core = (cur.0, cur.1, cur.2);
    let lat_core = (lat.0, lat.1, lat.2);
    if lat_core != cur_core {
        return lat_core > cur_core;
    }

    match (cur.3, lat.3) {
        (Some(_), None) => true,
        (None, Some(_)) => false,
        (None, None) => false,
        (Some(c_pre), Some(l_pre)) => compare_prerelease(&l_pre, &c_pre) == std::cmp::Ordering::Greater,
    }
}

/// SemVer 2.0.0 §11.4.4 prerelease identifier comparison:
/// split by `.`, compare numeric identifiers numerically, numeric < non-numeric,
/// non-numeric lexically (ASCII), shorter prefix < longer when all preceding match.
fn compare_prerelease(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let a_parts: Vec<&str> = a.split('.').collect();
    let b_parts: Vec<&str> = b.split('.').collect();
    for (ap, bp) in a_parts.iter().zip(b_parts.iter()) {
        if ap == bp {
            continue;
        }
        match (ap.parse::<u64>(), bp.parse::<u64>()) {
            (Ok(an), Ok(bn)) => return an.cmp(&bn),
            (Ok(_), Err(_)) => return Ordering::Less,
            (Err(_), Ok(_)) => return Ordering::Greater,
            (Err(_), Err(_)) => return ap.cmp(bp),
        }
    }
    a_parts.len().cmp(&b_parts.len())
}

fn is_metadata_file(lower_name: &str) -> bool {
    lower_name.ends_with(".sig")
        || lower_name.ends_with(".sha256")
        || lower_name.ends_with(".sha512")
        || lower_name.ends_with(".txt")
        || lower_name.ends_with(".json")
        || lower_name.ends_with(".blockmap")
}

fn arch_score(lower_name: &str, arch: &str) -> i32 {
    match arch {
        "x86_64" => {
            if lower_name.contains("x64")
                || lower_name.contains("x86_64")
                || lower_name.contains("amd64")
            {
                20
            } else if lower_name.contains("arm64")
                || lower_name.contains("aarch64")
                || lower_name.contains("i386")
                || lower_name.contains("x86.")
            {
                -50
            } else {
                0
            }
        }
        "aarch64" => {
            if lower_name.contains("arm64") || lower_name.contains("aarch64") {
                20
            } else if lower_name.contains("x64")
                || lower_name.contains("x86_64")
                || lower_name.contains("amd64")
            {
                -50
            } else {
                0
            }
        }
        _ => 0,
    }
}

fn select_platform_asset<'a>(
    assets: &'a [GhAsset],
    os: &str,
    arch: &str,
    is_appimage: bool,
) -> (Option<&'a GhAsset>, Option<&'a GhAsset>) {
    let mut best: Option<(&'a GhAsset, i32)> = None;

    for asset in assets {
        let lower = asset.name.to_lowercase();
        if is_metadata_file(&lower) {
            continue;
        }

        let base_score = match os {
            "windows" => {
                if lower.ends_with("-setup.exe") {
                    100
                } else if lower.ends_with(".exe") {
                    85
                } else if lower.ends_with(".msi") {
                    70
                } else {
                    continue;
                }
            }
            "linux" => {
                if lower.ends_with(".appimage") {
                    if is_appimage {
                        110
                    } else {
                        90
                    }
                } else if lower.ends_with(".deb") {
                    75
                } else {
                    continue;
                }
            }
            _ => continue,
        };

        let score = base_score + arch_score(&lower, arch);
        if score <= 0 {
            continue;
        }

        if best.map(|(_, s)| score > s).unwrap_or(true) {
            best = Some((asset, score));
        }
    }

    let selected = best.map(|(a, _)| a);
    let checksum = selected.and_then(|sel| {
        let sidecar = format!("{}.sha256", sel.name.to_lowercase());
        assets.iter().find(|a| {
            let l = a.name.to_lowercase();
            l == sidecar || l == "sha256sums.txt" || l == "sha256sums"
        })
    });

    (selected, checksum)
}

fn sanitize_asset_name(name: &str) -> Result<String, String> {
    let trimmed = name.trim();
    if trimmed.is_empty()
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains("..")
        || trimmed.chars().any(|c| c.is_control())
    {
        return Err(tr(
            "Недопустимое имя файла обновления.",
            "Invalid update file name.",
        )
        .to_string());
    }

    let lower = trimmed.to_lowercase();
    let allowed = lower.ends_with(".exe")
        || lower.ends_with(".msi")
        || lower.ends_with(".appimage")
        || lower.ends_with(".deb");

    if !allowed {
        return Err(tr(
            "Неподдерживаемый формат пакета обновления.",
            "Unsupported update package format.",
        )
        .to_string());
    }

    Ok(trimmed.to_string())
}

fn is_valid_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn parse_expected_sha256(content: &str, asset_name: &str) -> Option<String> {
    let target_lower = Path::new(asset_name)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(asset_name)
        .to_lowercase();

    let non_empty: Vec<&str> = content
        .lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect();

    for line in &non_empty {
        let mut parts = line.splitn(2, |c: char| c.is_whitespace());
        let Some(hash) = parts.next() else {
            continue;
        };
        if !is_valid_sha256_hex(hash) {
            continue;
        }
        if let Some(rest) = parts.next() {
            let file_part = rest.trim().trim_start_matches('*');
            let base = file_part
                .rsplit(['/', '\\'])
                .next()
                .unwrap_or(file_part)
                .to_lowercase();
            if base == target_lower {
                return Some(hash.to_lowercase());
            }
        }
    }

    if non_empty.len() == 1 {
        let only = non_empty[0];
        if is_valid_sha256_hex(only) {
            return Some(only.to_lowercase());
        }
    }

    None
}

fn emit_progress(
    app: &AppHandle,
    stage: &str,
    downloaded_bytes: u64,
    total_bytes: Option<u64>,
    message: Option<String>,
) {
    let percent = match total_bytes {
        Some(total) if total > 0 => ((downloaded_bytes as f64 / total as f64) * 100.0).min(100.0) as f32,
        _ if stage == "done" => 100.0,
        _ => 0.0,
    };
    let _ = app.emit(
        "updater://progress",
        UpdateProgress {
            stage: stage.to_string(),
            downloaded_bytes,
            total_bytes,
            percent,
            message,
        },
    );
}

pub async fn check_for_updates() -> Result<UpdateCheckResult, String> {
    let resp = api_client()?
        .get(LATEST_RELEASE_API)
        .header(ACCEPT, "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .send()
        .await
        .map_err(|e| {
            if is_english() {
                format!("Failed to reach GitHub: {e}")
            } else {
                format!("Не удалось связаться с GitHub: {e}")
            }
        })?;

    let status = resp.status();
    if status == reqwest::StatusCode::NOT_FOUND {
        return Ok(UpdateCheckResult {
            current_version: CURRENT_VERSION.to_string(),
            latest_version: None,
            update_available: false,
            no_releases_yet: true,
            release_name: None,
            release_notes: None,
            release_url: RELEASES_PAGE_URL.to_string(),
            published_at: None,
            asset_name: None,
            asset_url: None,
            asset_size: None,
            checksum_url: None,
            can_install_in_app: false,
        });
    }

    if status == reqwest::StatusCode::FORBIDDEN || status == reqwest::StatusCode::TOO_MANY_REQUESTS
    {
        return Err(tr(
            "Превышен лимит запросов к GitHub API. Попробуйте проверить обновления позже.",
            "GitHub API rate limit exceeded. Please check for updates later.",
        )
        .to_string());
    }

    if !status.is_success() {
        return Err(if is_english() {
            format!("GitHub API returned HTTP {}", status.as_u16())
        } else {
            format!("GitHub API вернул ошибку HTTP {}", status.as_u16())
        });
    }

    let release: GhRelease = resp
        .json()
        .await
        .map_err(|e| {
            if is_english() {
                format!("Failed to parse GitHub API response: {e}")
            } else {
                format!("Не удалось разобрать ответ GitHub API: {e}")
            }
        })?;

    let latest_version = release
        .tag_name
        .trim()
        .strip_prefix('v')
        .or_else(|| release.tag_name.trim().strip_prefix('V'))
        .unwrap_or(release.tag_name.trim())
        .to_string();

    let update_available = is_newer_version(CURRENT_VERSION, &release.tag_name);

    let is_appimage = std::env::var_os("APPIMAGE").is_some();
    let (selected_asset, checksum_asset) = select_platform_asset(
        &release.assets,
        std::env::consts::OS,
        std::env::consts::ARCH,
        is_appimage,
    );

    let asset_url = selected_asset
        .filter(|a| a.browser_download_url.starts_with(ALLOWED_DOWNLOAD_PREFIX))
        .map(|a| a.browser_download_url.clone());

    let asset_name = if asset_url.is_some() {
        selected_asset.map(|a| a.name.clone())
    } else {
        None
    };

    let asset_size = if asset_url.is_some() {
        selected_asset.map(|a| a.size)
    } else {
        None
    };

    let checksum_url = checksum_asset
        .filter(|a| a.browser_download_url.starts_with(ALLOWED_DOWNLOAD_PREFIX))
        .map(|a| a.browser_download_url.clone());

    let release_url = release
        .html_url
        .filter(|u| u.starts_with(ALLOWED_REPO_URL_PREFIX))
        .unwrap_or_else(|| RELEASES_PAGE_URL.to_string());

    let can_install_in_app = update_available && asset_url.is_some() && asset_name.is_some();

    Ok(UpdateCheckResult {
        current_version: CURRENT_VERSION.to_string(),
        latest_version: Some(latest_version),
        update_available,
        no_releases_yet: false,
        release_name: release.name.filter(|s| !s.trim().is_empty()),
        release_notes: release.body.filter(|s| !s.trim().is_empty()),
        release_url,
        published_at: release.published_at,
        asset_name,
        asset_url,
        asset_size,
        checksum_url,
        can_install_in_app,
    })
}

async fn download_to_path(
    app: &AppHandle,
    asset_url: &str,
    part_path: &Path,
) -> Result<(u64, String), String> {
    let mut resp = download_client()?
        .get(asset_url)
        .header(USER_AGENT, format!("Era-Player/{CURRENT_VERSION}"))
        .send()
        .await
        .map_err(|e| {
            if is_english() {
                format!("Failed to download update: {e}")
            } else {
                format!("Ошибка загрузки обновления: {e}")
            }
        })?;

    if !resp.status().is_success() {
        return Err(if is_english() {
            format!("Failed to download update file (HTTP {})", resp.status().as_u16())
        } else {
            format!(
                "Не удалось скачать файл обновления (HTTP {})",
                resp.status().as_u16()
            )
        });
    }

    let total_bytes = resp.content_length();
    let mut file = tokio::fs::File::create(part_path).await.map_err(|e| {
        if is_english() {
            format!("Failed to create temporary file: {e}")
        } else {
            format!("Не удалось создать временный файл: {e}")
        }
    })?;

    let mut hasher = Sha256::new();
    let mut downloaded: u64 = 0;
    let mut last_emit = Instant::now();

    emit_progress(app, "downloading", 0, total_bytes, None);

    while let Some(chunk) = resp.chunk().await.map_err(|e| {
        if is_english() {
            format!("Connection interrupted while downloading: {e}")
        } else {
            format!("Соединение прервано при загрузке: {e}")
        }
    })? {
        file.write_all(&chunk).await.map_err(|e| {
            if is_english() {
                format!("Failed to write temporary file: {e}")
            } else {
                format!("Ошибка записи временного файла: {e}")
            }
        })?;
        hasher.update(&chunk);
        downloaded += chunk.len() as u64;

        if last_emit.elapsed() >= Duration::from_millis(100) {
            emit_progress(app, "downloading", downloaded, total_bytes, None);
            last_emit = Instant::now();
        }
    }

    file.flush().await.map_err(|e| {
        if is_english() {
            format!("Failed to save file: {e}")
        } else {
            format!("Ошибка сохранения файла: {e}")
        }
    })?;
    drop(file);

    emit_progress(app, "downloading", downloaded, total_bytes, None);

    let digest = hex::encode(hasher.finalize());
    Ok((downloaded, digest))
}

async fn verify_checksum(
    checksum_url: &str,
    asset_name: &str,
    actual_sha256: &str,
) -> Result<(), String> {
    let resp = api_client()?
        .get(checksum_url)
        .send()
        .await
        .map_err(|e| {
            if is_english() {
                format!("Failed to download checksum file: {e}")
            } else {
                format!("Не удалось загрузить контрольную сумму: {e}")
            }
        })?;

    if !resp.status().is_success() {
        return Err(if is_english() {
            format!("Failed to download SHA-256 file (HTTP {})", resp.status().as_u16())
        } else {
            format!(
                "Не удалось загрузить файл SHA256 (HTTP {})",
                resp.status().as_u16()
            )
        });
    }

    let text = resp.text().await.map_err(|e| {
        if is_english() {
            format!("Failed to read SHA-256 file: {e}")
        } else {
            format!("Не удалось прочитать файл SHA256: {e}")
        }
    })?;

    let expected = parse_expected_sha256(&text, asset_name).ok_or_else(|| {
        tr(
            "В файле контрольных сумм не найден SHA-256 для выбранного пакета.",
            "SHA-256 hash for the selected package was not found in the checksum file.",
        )
        .to_string()
    })?;
    if !expected.eq_ignore_ascii_case(actual_sha256) {
        return Err(tr(
            "Контрольная сумма SHA-256 не совпала. Установка отменена.",
            "SHA-256 checksum mismatch. Installation cancelled.",
        )
        .to_string());
    }

    Ok(())
}

fn require_checksum_url(checksum_url: Option<&str>) -> Result<&str, String> {
    checksum_url
        .map(str::trim)
        .filter(|u| !u.is_empty() && u.starts_with(ALLOWED_DOWNLOAD_PREFIX))
        .ok_or_else(|| {
            tr(
                "Отсутствует файл контрольных сумм SHA-256. Установка отменена.",
                "SHA-256 checksum file is missing from this release. Installation cancelled.",
            )
            .to_string()
        })
}

fn launch_installer(
    app: &AppHandle,
    final_path: &Path,
    clean_name: &str,
) -> Result<UpdateInstallResult, String> {
    let lower = clean_name.to_lowercase();
    let saved_path = final_path.display().to_string();

    #[cfg(windows)]
    {
        let spawn_res = if lower.ends_with(".msi") {
            std::process::Command::new("msiexec")
                .arg("/i")
                .arg(final_path)
                .spawn()
        } else {
            std::process::Command::new(final_path).spawn()
        };

        spawn_res.map_err(|e| {
            if is_english() {
                format!("Failed to launch installer: {e}")
            } else {
                format!("Не удалось запустить установщик: {e}")
            }
        })?;

        let app_exit = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(450));
            app_exit.exit(0);
        });

        Ok(UpdateInstallResult {
            launched: true,
            will_exit: true,
            saved_path,
            message: tr(
                "Установщик запущен — Era сейчас закроется.",
                "Installer launched — Era will now close.",
            )
            .to_string(),
        })
    }

    #[cfg(target_os = "linux")]
    {
        if lower.ends_with(".appimage") {
            use std::os::unix::fs::PermissionsExt;
            if let Ok(meta) = std::fs::metadata(final_path) {
                let mut perms = meta.permissions();
                perms.set_mode(0o755);
                let _ = std::fs::set_permissions(final_path, perms);
            }

            if let Some(target_appimage) = std::env::var_os("APPIMAGE").map(PathBuf::from) {
                if target_appimage.exists() {
                    let replaced = std::fs::rename(final_path, &target_appimage).is_ok()
                        || (std::fs::copy(final_path, &target_appimage).is_ok()
                            && std::fs::remove_file(final_path).is_ok());
                    if replaced {
                        if let Ok(meta) = std::fs::metadata(&target_appimage) {
                            let mut perms = meta.permissions();
                            perms.set_mode(0o755);
                            let _ = std::fs::set_permissions(&target_appimage, perms);
                        }
                        std::process::Command::new(&target_appimage)
                            .spawn()
                            .map_err(|e| {
                                if is_english() {
                                    format!("Failed to restart AppImage: {e}")
                                } else {
                                    format!("Не удалось перезапустить AppImage: {e}")
                                }
                            })?;

                        let app_exit = app.clone();
                        std::thread::spawn(move || {
                            std::thread::sleep(Duration::from_millis(450));
                            app_exit.exit(0);
                        });

                        return Ok(UpdateInstallResult {
                            launched: true,
                            will_exit: true,
                            saved_path: target_appimage.display().to_string(),
                            message: tr(
                                "AppImage обновлён — Era сейчас перезапустится.",
                                "AppImage updated — Era will now restart.",
                            )
                            .to_string(),
                        });
                    }
                }
            }
        }

        let target_open: PathBuf = final_path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| final_path.to_path_buf());
        let _ = std::process::Command::new("xdg-open")
            .arg(&target_open)
            .spawn();

        Ok(UpdateInstallResult {
            launched: false,
            will_exit: false,
            saved_path,
            message: tr(
                "Файл обновления сохранён. Откройте его для установки.",
                "Update file saved. Open it to install.",
            )
            .to_string(),
        })
    }

    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = (app, lower);
        Ok(UpdateInstallResult {
            launched: false,
            will_exit: false,
            saved_path,
            message: tr("Файл обновления сохранён.", "Update file saved.").to_string(),
        })
    }
}

pub async fn download_and_install_update(
    app: &AppHandle,
    asset_url: &str,
    asset_name: &str,
    checksum_url: Option<&str>,
) -> Result<UpdateInstallResult, String> {
    let _guard = InstallGuard::acquire()?;

    if !asset_url.starts_with(ALLOWED_DOWNLOAD_PREFIX) {
        return Err(tr("Недопустимый URL загрузки обновления.", "Invalid update download URL.")
            .to_string());
    }

    let cs_url = match require_checksum_url(checksum_url) {
        Ok(u) => u,
        Err(e) => {
            emit_progress(app, "error", 0, None, Some(e.clone()));
            return Err(e);
        }
    };

    let clean_name = sanitize_asset_name(asset_name)?;
    let updates_dir: PathBuf = std::env::temp_dir().join("era-updates");
    tokio::fs::create_dir_all(&updates_dir).await.map_err(|e| {
        if is_english() {
            format!("Failed to create downloads folder: {e}")
        } else {
            format!("Не удалось создать папку загрузок: {e}")
        }
    })?;

    let part_path = updates_dir.join(format!("{clean_name}.part"));
    let final_path = updates_dir.join(&clean_name);

    let (downloaded, actual_sha256) = match download_to_path(app, asset_url, &part_path).await {
        Ok(res) => res,
        Err(e) => {
            let _ = tokio::fs::remove_file(&part_path).await;
            emit_progress(app, "error", 0, None, Some(e.clone()));
            return Err(e);
        }
    };

    if final_path.exists() {
        let _ = tokio::fs::remove_file(&final_path).await;
    }

    if let Err(e) = tokio::fs::rename(&part_path, &final_path).await {
        let _ = tokio::fs::remove_file(&part_path).await;
        let msg = if is_english() {
            format!("Failed to finalize update file: {e}")
        } else {
            format!("Не удалось финализировать файл обновления: {e}")
        };
        emit_progress(app, "error", downloaded, Some(downloaded), Some(msg.clone()));
        return Err(msg);
    }

    emit_progress(app, "verifying", downloaded, Some(downloaded), None);
    if let Err(e) = verify_checksum(cs_url, &clean_name, &actual_sha256).await {
        let _ = tokio::fs::remove_file(&final_path).await;
        emit_progress(app, "error", downloaded, Some(downloaded), Some(e.clone()));
        return Err(e);
    }

    emit_progress(app, "installing", downloaded, Some(downloaded), None);
    match launch_installer(app, &final_path, &clean_name) {
        Ok(res) => {
            emit_progress(app, "done", downloaded, Some(downloaded), Some(res.message.clone()));
            Ok(res)
        }
        Err(e) => {
            emit_progress(app, "error", downloaded, Some(downloaded), Some(e.clone()));
            Err(e)
        }
    }
}

pub fn open_release_url(url: &str) -> Result<(), String> {
    let trimmed = url.trim();
    if !trimmed.starts_with(ALLOWED_REPO_URL_PREFIX)
        || trimmed.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(tr("Недопустимая ссылка GitHub.", "Invalid GitHub URL.").to_string());
    }

    #[cfg(windows)]
    {
        std::process::Command::new("explorer.exe")
            .arg(trimmed)
            .spawn()
            .map_err(|e| {
                if is_english() {
                    format!("Failed to open browser: {e}")
                } else {
                    format!("Не удалось открыть браузер: {e}")
                }
            })?;
        return Ok(());
    }

    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open")
            .arg(trimmed)
            .spawn()
            .map_err(|e| {
                if is_english() {
                    format!("Failed to open browser: {e}")
                } else {
                    format!("Не удалось открыть браузер: {e}")
                }
            })?;
        return Ok(());
    }

    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(trimmed)
            .spawn()
            .map_err(|e| {
                if is_english() {
                    format!("Failed to open browser: {e}")
                } else {
                    format!("Не удалось открыть браузер: {e}")
                }
            })?;
        return Ok(());
    }

    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    {
        Err(tr(
            "Открытие ссылок не поддерживается на этой платформе.",
            "Opening links is not supported on this platform.",
        )
        .to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_asset(name: &str) -> GhAsset {
        GhAsset {
            name: name.to_string(),
            browser_download_url: format!("{ALLOWED_DOWNLOAD_PREFIX}v0.4.0/{name}"),
            size: 10_000_000,
        }
    }

    #[test]
    fn semver_comparison_handles_major_minor_patch_and_prerelease() {
        assert!(is_newer_version("0.3.1", "v0.3.2"));
        assert!(is_newer_version("0.3.1", "0.4.0"));
        assert!(is_newer_version("0.3.1", "1.0.0"));
        assert!(!is_newer_version("0.3.1", "v0.3.1"));
        assert!(!is_newer_version("0.3.1", "0.3.0"));
        assert!(is_newer_version("0.4.0-beta.1", "0.4.0"));
        assert!(!is_newer_version("0.4.0", "0.4.0-beta.1"));
        assert!(is_newer_version("0.4.0-beta.1", "0.4.0-beta.2"));
        assert!(is_newer_version("0.4.0-beta.2", "0.4.0-beta.10"));
        assert!(!is_newer_version("0.4.0-beta.10", "0.4.0-beta.2"));
        assert!(is_newer_version("0.4.0-alpha.1", "0.4.0-beta.1"));
        assert!(!is_newer_version("0.4.0-beta.1", "0.4.0-alpha.1"));
        assert!(!is_newer_version("0.3.1", "not-a-version"));
    }

    #[test]
    fn select_windows_asset_prefers_nsis_setup_exe_over_msi() {
        let assets = vec![
            mk_asset("Era_0.4.0_x64_en-US.msi"),
            mk_asset("Era_0.4.0_x64-setup.exe"),
            mk_asset("Era_0.4.0_x64-setup.exe.sig"),
            mk_asset("Era_0.4.0_amd64.AppImage"),
            mk_asset("SHA256SUMS.txt"),
        ];
        let (sel, cs) = select_platform_asset(&assets, "windows", "x86_64", false);
        assert_eq!(sel.unwrap().name, "Era_0.4.0_x64-setup.exe");
        assert_eq!(cs.unwrap().name, "SHA256SUMS.txt");
    }

    #[test]
    fn select_linux_asset_prefers_appimage_and_detects_checksums() {
        let assets = vec![
            mk_asset("Era_0.4.0_amd64.deb"),
            mk_asset("Era_0.4.0_amd64.AppImage"),
            mk_asset("Era_0.4.0_amd64.AppImage.sha256"),
            mk_asset("Era_0.4.0_x64-setup.exe"),
        ];
        let (sel, cs) = select_platform_asset(&assets, "linux", "x86_64", true);
        assert_eq!(sel.unwrap().name, "Era_0.4.0_amd64.AppImage");
        assert_eq!(cs.unwrap().name, "Era_0.4.0_amd64.AppImage.sha256");
    }

    #[test]
    fn sha256_parser_extracts_matching_filename_or_standalone_hash() {
        let h1 = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let h2 = "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";
        let list = format!("{h1}  Era_0.4.0_amd64.AppImage\n{h2} *Era_0.4.0_x64-setup.exe\n");
        assert_eq!(
            parse_expected_sha256(&list, "Era_0.4.0_x64-setup.exe").as_deref(),
            Some(h2)
        );
        assert_eq!(
            parse_expected_sha256(&list, "era_0.4.0_amd64.appimage").as_deref(),
            Some(h1)
        );
        assert_eq!(
            parse_expected_sha256(&format!("{h1}\n"), "Era_0.4.0_x64-setup.exe").as_deref(),
            Some(h1)
        );
        assert_eq!(parse_expected_sha256("invalid", "Era_0.4.0_x64-setup.exe"), None);
    }

    #[test]
    fn sanitize_asset_name_rejects_traversal_and_bad_extensions() {
        assert_eq!(
            sanitize_asset_name("Era_0.4.0_x64-setup.exe").unwrap(),
            "Era_0.4.0_x64-setup.exe"
        );
        assert!(sanitize_asset_name("Era_0.4.0_amd64.AppImage").is_ok());
        assert!(sanitize_asset_name("Era_0.4.0_amd64.deb").is_ok());
        assert!(sanitize_asset_name("Era_0.4.0_x64.msi").is_ok());
        assert!(sanitize_asset_name("../evil.exe").is_err());
        assert!(sanitize_asset_name("sub/Era.exe").is_err());
        assert!(sanitize_asset_name("sub\\Era.exe").is_err());
        assert!(sanitize_asset_name("Era.bat").is_err());
        assert!(sanitize_asset_name("").is_err());
    }

    #[test]
    fn require_checksum_url_rejects_missing_and_untrusted() {
        assert!(require_checksum_url(None).is_err());
        assert!(require_checksum_url(Some("")).is_err());
        assert!(require_checksum_url(Some("https://evil.example/SHA256SUMS.txt")).is_err());
        let valid = format!("{ALLOWED_DOWNLOAD_PREFIX}v0.3.1/SHA256SUMS.txt");
        assert_eq!(require_checksum_url(Some(&valid)).unwrap(), valid);
    }
}
