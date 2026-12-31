use image::imageops::FilterType;
use image::GenericImageView;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub const DEFAULT_ACCENT: &str = "#d9943d";
pub const DEFAULT_SURFACE: &str = "#3a3630";

#[derive(Debug, Clone)]
pub struct ExtractedPalette {
    pub accent_color: String,
    pub surface_color: String,
}

pub fn covers_cache_dir() -> PathBuf {
    dirs::cache_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Era")
        .join("covers")
}

/// Saves cover image bytes (resized to max 600px) keyed by SHA-256 and extracts a harmonious palette.
pub fn cache_cover_and_palette(bytes: &[u8]) -> Option<(String, String, ExtractedPalette)> {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let hash = hex::encode(&hasher.finalize()[..16]);

    let cache_dir = covers_cache_dir();
    let _ = std::fs::create_dir_all(&cache_dir);
    let out_path = cache_dir.join(format!("{hash}.jpg"));

    let img = image::load_from_memory(bytes).ok()?;
    let palette = extract_palette_from_image(&img);

    if !out_path.exists() {
        let resized = if img.width() > 600 || img.height() > 600 {
            img.resize(600, 600, FilterType::Triangle)
        } else {
            img
        };
        let rgb = resized.to_rgb8();
        let _ = rgb.save_with_format(&out_path, image::ImageFormat::Jpeg);
    }

    Some((hash, out_path.to_string_lossy().to_string(), palette))
}

/// Extracts a vibrant accent color and a rich deep surface color suitable for white text.
pub fn extract_palette_from_image(img: &image::DynamicImage) -> ExtractedPalette {
    let thumb = img.resize(64, 64, FilterType::Nearest);
    let mut buckets: HashMap<(u8, u8, u8), (u64, u64, u64, u64)> = HashMap::new();
    let mut avg_r: u64 = 0;
    let mut avg_g: u64 = 0;
    let mut avg_b: u64 = 0;
    let mut count: u64 = 0;

    for (_, _, px) in thumb.pixels() {
        let [r, g, b, a] = px.0;
        if a < 128 {
            continue;
        }
        avg_r += r as u64;
        avg_g += g as u64;
        avg_b += b as u64;
        count += 1;

        let qr = (r / 24) * 24;
        let qg = (g / 24) * 24;
        let qb = (b / 24) * 24;
        let entry = buckets.entry((qr, qg, qb)).or_insert((0, 0, 0, 0));
        entry.0 += r as u64;
        entry.1 += g as u64;
        entry.2 += b as u64;
        entry.3 += 1;
    }

    if count == 0 {
        return ExtractedPalette {
            accent_color: DEFAULT_ACCENT.to_string(),
            surface_color: DEFAULT_SURFACE.to_string(),
        };
    }

    let mean_r = (avg_r / count) as f32;
    let mean_g = (avg_g / count) as f32;
    let mean_b = (avg_b / count) as f32;

    let mut best_accent = (mean_r, mean_g, mean_b);
    let mut best_accent_score = -1.0f32;
    let mut best_surface = (mean_r, mean_g, mean_b);
    let mut best_surface_score = -1.0f32;

    for (_, (sr, sg, sb, n)) in buckets {
        let r = sr as f32 / n as f32;
        let g = sg as f32 / n as f32;
        let b = sb as f32 / n as f32;
        let (h, s, l) = rgb_to_hsl(r, g, b);
        let _ = h;
        let pop = (n as f32).sqrt();

        // Accent favors moderate-high saturation and balanced lightness
        let l_penalty = 1.0 - (l - 0.52).abs() * 1.6;
        let accent_score = pop * (0.25 + s * 1.4) * l_penalty.max(0.1);
        if accent_score > best_accent_score {
            best_accent_score = accent_score;
            best_accent = (r, g, b);
        }

        // Surface favors dominant mid/dark harmonious tones (rich mid/dark surface bar)
        let s_l_penalty = 1.0 - (l - 0.36).abs() * 1.4;
        let surface_score = (n as f32) * (0.4 + s * 0.6) * s_l_penalty.max(0.2);
        if surface_score > best_surface_score {
            best_surface_score = surface_score;
            best_surface = (r, g, b);
        }
    }

    // Clamp surface luminance so white text always passes strong readability contrast
    let (sh, ss, sl) = rgb_to_hsl(best_surface.0, best_surface.1, best_surface.2);
    let surface_rgb = hsl_to_rgb(sh, ss.clamp(0.12, 0.52), sl.clamp(0.22, 0.36));

    // Boost accent so it stands out nicely against both light and dark surfaces
    let (ah, asat, al) = rgb_to_hsl(best_accent.0, best_accent.1, best_accent.2);
    let accent_rgb = hsl_to_rgb(ah, asat.clamp(0.32, 0.78), al.clamp(0.46, 0.62));

    ExtractedPalette {
        accent_color: format_hex(accent_rgb),
        surface_color: format_hex(surface_rgb),
    }
}

pub fn find_folder_cover(audio_path: &Path) -> Option<Vec<u8>> {
    let dir = audio_path.parent()?;
    const CANDIDATES: &[&str] = &[
        "cover.jpg",
        "cover.jpeg",
        "cover.png",
        "cover.webp",
        "Cover.jpg",
        "folder.jpg",
        "Folder.jpg",
        "folder.png",
        "front.jpg",
        "Front.jpg",
        "album.jpg",
        "Album.jpg",
    ];
    for name in CANDIDATES {
        let p = dir.join(name);
        if p.is_file() {
            if let Ok(bytes) = std::fs::read(&p) {
                return Some(bytes);
            }
        }
    }
    None
}

fn format_hex((r, g, b): (u8, u8, u8)) -> String {
    format!("#{:02x}{:02x}{:02x}", r, g, b)
}

fn rgb_to_hsl(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let r = r / 255.0;
    let g = g / 255.0;
    let b = b / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) * 0.5;
    if (max - min).abs() < 1e-5 {
        return (0.0, 0.0, l);
    }
    let d = max - min;
    let s = if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };
    let h = if (max - r).abs() < 1e-5 {
        ((g - b) / d + if g < b { 6.0 } else { 0.0 }) / 6.0
    } else if (max - g).abs() < 1e-5 {
        ((b - r) / d + 2.0) / 6.0
    } else {
        ((r - g) / d + 4.0) / 6.0
    };
    (h, s, l)
}

fn hsl_to_rgb(h: f32, s: f32, l: f32) -> (u8, u8, u8) {
    if s.abs() < 1e-5 {
        let v = (l * 255.0).round().clamp(0.0, 255.0) as u8;
        return (v, v, v);
    }
    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;
    let hue = |t: f32| -> f32 {
        let mut t = t;
        if t < 0.0 {
            t += 1.0;
        }
        if t > 1.0 {
            t -= 1.0;
        }
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    };
    (
        (hue(h + 1.0 / 3.0) * 255.0).round().clamp(0.0, 255.0) as u8,
        (hue(h) * 255.0).round().clamp(0.0, 255.0) as u8,
        (hue(h - 1.0 / 3.0) * 255.0).round().clamp(0.0, 255.0) as u8,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{DynamicImage, Rgba, RgbaImage};

    #[test]
    fn extracts_warm_gold_palette_and_readable_surface() {
        let mut img = RgbaImage::new(32, 32);
        for px in img.pixels_mut() {
            *px = Rgba([186, 152, 92, 255]);
        }
        let pal = extract_palette_from_image(&DynamicImage::ImageRgba8(img));
        assert!(pal.accent_color.starts_with('#') && pal.accent_color.len() == 7);
        assert!(pal.surface_color.starts_with('#') && pal.surface_color.len() == 7);
        // Surface should be darkened enough for legible white text
        let sr = u8::from_str_radix(&pal.surface_color[1..3], 16).unwrap();
        let sg = u8::from_str_radix(&pal.surface_color[3..5], 16).unwrap();
        let sb = u8::from_str_radix(&pal.surface_color[5..7], 16).unwrap();
        let lum = 0.299 * sr as f32 + 0.587 * sg as f32 + 0.114 * sb as f32;
        assert!(lum < 120.0, "Surface luminance {lum} should be dark enough for white text");
    }
}
