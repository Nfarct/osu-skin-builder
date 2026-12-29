//! Сравнение эталонного скриншота osu! и кадра OSB по области playfield (MAE %).

use std::path::Path;

use image::{DynamicImage, RgbaImage};

/// Доля пикселей playfield с нормированной ошибкой яркости ≥ 8 % (0…100).
pub fn playfield_mismatch_percent(
    reference: &RgbaImage,
    hypothesis: &RgbaImage,
    playfield: [f32; 4],
) -> Option<f32> {
    let (x0, y0, w, h) = (
        playfield[0].round() as u32,
        playfield[1].round() as u32,
        playfield[2].round() as u32,
        playfield[3].round() as u32,
    );
    if w == 0 || h == 0 {
        return None;
    }
    if reference.width() < x0 + w || reference.height() < y0 + h {
        return None;
    }
    if hypothesis.width() < x0 + w || hypothesis.height() < y0 + h {
        return None;
    }
    let mut mismatched = 0u64;
    let mut total = 0u64;
    for dy in 0..h {
        for dx in 0..w {
            let x = x0 + dx;
            let y = y0 + dy;
            let a = reference.get_pixel(x, y);
            let b = hypothesis.get_pixel(x, y);
            if a[3] < 8 && b[3] < 8 {
                continue;
            }
            total += 1;
            let la = luminance(a);
            let lb = luminance(b);
            if (la - lb).abs() >= 0.08 {
                mismatched += 1;
            }
        }
    }
    if total == 0 {
        return None;
    }
    Some(mismatched as f32 / total as f32 * 100.0)
}

fn luminance(px: &image::Rgba<u8>) -> f32 {
    (0.299 * px[0] as f32 + 0.587 * px[1] as f32 + 0.114 * px[2] as f32) / 255.0
}

pub fn load_rgba(path: &Path) -> Result<RgbaImage, String> {
    image::open(path)
        .map_err(|e| format!("Не удалось открыть {}: {e}", path.display()))
        .map(DynamicImage::into_rgba8)
}

pub fn compare_files(
    reference: &Path,
    hypothesis: &Path,
    playfield: [f32; 4],
) -> Result<f32, String> {
    let a = load_rgba(reference)?;
    let b = load_rgba(hypothesis)?;
    playfield_mismatch_percent(&a, &b, playfield)
        .ok_or_else(|| "Некорректная область playfield или пустое сравнение".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(w: u32, h: u32, rgb: [u8; 3]) -> RgbaImage {
        RgbaImage::from_fn(w, h, |_, _| image::Rgba([rgb[0], rgb[1], rgb[2], 255]))
    }

    #[test]
    fn identical_images_score_zero() {
        let img = solid(640, 480, [40, 40, 40]);
        let score = playfield_mismatch_percent(&img, &img, [64.0, 56.0, 512.0, 384.0]).unwrap();
        assert!(score < 0.01);
    }

    #[test]
    fn bright_patch_increases_score() {
        let mut a = solid(640, 480, [20, 20, 20]);
        let b = solid(640, 480, [20, 20, 20]);
        for y in 100..140 {
            for x in 100..140 {
                a.put_pixel(x, y, image::Rgba([255, 255, 255, 255]));
            }
        }
        let score = playfield_mismatch_percent(&a, &b, [64.0, 56.0, 512.0, 384.0]).unwrap();
        assert!(score > 0.5);
    }
}
