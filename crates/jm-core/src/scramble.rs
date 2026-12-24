//! JMComic3 chapter image unscrambling (de-scramble / 拼图还原).
//!
//! Extracted faithfully from `main.4bc249e2.js` (`function x`) and `7522.4bc93c23.chunk.js`.

use crate::crypto::md5_hex;
use image::{codecs::jpeg::JpegEncoder, GenericImage, GenericImageView, ImageFormat, RgbImage, RgbaImage};
use std::io::Cursor;
use thiserror::Error;

pub const DEFAULT_SCRAMBLE_ID: u64 = 220_980;
pub const RANGE_10_START: u64 = 268_850;
pub const RANGE_10_END: u64 = 421_925;
pub const RANGE_8_START: u64 = 421_926;

#[derive(Debug, Error)]
pub enum ScrambleError {
    #[error("image decode failed: {0}")]
    Decode(#[from] image::ImageError),
    #[error("image has zero width or height")]
    EmptyImage,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StripMapping {
    pub src_y: u32,
    pub dst_y: u32,
    pub height: u32,
}

/// Extracts the page stem used for scrambling from an image URL or filename.
///
/// Mirrors `7522.4bc93c23.chunk.js`: extracts filename stem before `.webp`/`.jpg`/`.jpeg`/`.png`,
/// falling back to `fallback_page`.
pub fn extract_page_stem(image_url: &str, fallback_page: &str) -> String {
    let without_query = image_url.split(['?', '#']).next().unwrap_or(image_url);
    let file_name = without_query.rsplit('/').next().unwrap_or(without_query);
    if let Some((stem, ext)) = file_name.rsplit_once('.') {
        let ext_lower = ext.to_ascii_lowercase();
        if matches!(ext_lower.as_str(), "webp" | "jpg" | "jpeg" | "png") && !stem.is_empty() {
            return stem.to_string();
        }
    }
    fallback_page.to_string()
}

/// Determines whether an image URL needs unscrambling for the given `aid` and `scramble_id`.
pub fn needs_unscramble(image_url: &str, aid: u64, scramble_id: u64) -> bool {
    let lower = image_url.to_ascii_lowercase();
    if lower.contains(".gif") {
        return false;
    }
    aid >= scramble_id
}

/// Computes the exact horizontal strip count `n` for `(aid, page_stem)`.
///
/// Faithfully matches `main.4bc249e2.js`:
/// - `aid < 268850` => `10`
/// - `268850 <= aid <= 421925` => `r = last_md5_char % 10`, `n = (r + 1) * 2`
/// - `aid >= 421926` => `r = last_md5_char % 8`, `n = (r + 1) * 2`
pub fn slice_count(aid: u64, page_stem: &str) -> u32 {
    if aid < RANGE_10_START {
        return 10;
    }
    let digest = md5_hex(&format!("{aid}{page_stem}"));
    let last_char_code = digest.bytes().last().unwrap_or(b'0') as u32;
    let r = if aid <= RANGE_10_END {
        last_char_code % 10
    } else {
        last_char_code % 8
    };
    (r + 1) * 2
}

/// Computes the vertical strip copy plan `(src_y -> dst_y, height)` for an image of `img_height`
/// split into `num_slices` slices.
pub fn compute_strip_plan(img_height: u32, num_slices: u32) -> Vec<StripMapping> {
    if img_height == 0 || num_slices <= 1 || img_height < num_slices {
        return vec![StripMapping {
            src_y: 0,
            dst_y: 0,
            height: img_height,
        }];
    }
    let rem = img_height % num_slices;
    let base_h = img_height / num_slices;
    let mut plan = Vec::with_capacity(num_slices as usize);
    for i in 0..num_slices {
        let mut h = base_h;
        let mut dst_y = base_h * i;
        let src_y = img_height - base_h * (i + 1) - rem;
        if i == 0 {
            h += rem;
        } else {
            dst_y += rem;
        }
        plan.push(StripMapping {
            src_y,
            dst_y,
            height: h,
        });
    }
    plan
}

/// Decodes a scrambled image (`webp`/`jpg`/`png`), reassembles vertical strips,
/// and encodes the unscrambled result as high-quality JPEG bytes for fast rendering and compact caching.
///
/// If unscrambling is not required (`.gif` or `aid < scramble_id`), returns the original bytes
/// along with their detected MIME type without re-encoding.
pub fn unscramble_image_bytes(
    raw_bytes: &[u8],
    image_url: &str,
    aid: u64,
    scramble_id: u64,
    fallback_page: &str,
) -> Result<(Vec<u8>, &'static str), ScrambleError> {
    if !needs_unscramble(image_url, aid, scramble_id) {
        let mime = guess_mime(raw_bytes, image_url);
        return Ok((raw_bytes.to_vec(), mime));
    }

    let img = image::load_from_memory(raw_bytes)?;
    let (width, height) = img.dimensions();
    if width == 0 || height == 0 {
        return Err(ScrambleError::EmptyImage);
    }

    let stem = extract_page_stem(image_url, fallback_page);
    let num_slices = slice_count(aid, &stem);
    let plan = compute_strip_plan(height, num_slices);

    // Convert once directly to RGB (drops original DynamicImage immediately, cutting peak RAM ~62%)
    let src = img.into_rgb8();
    let mut dst = RgbImage::new(width, height);
    for strip in plan {
        let view = src.view(0, strip.src_y, width, strip.height);
        dst.copy_from(&*view, 0, strip.dst_y)?;
    }
    drop(src);

    // Encode directly from RGB buffer to JPEG (quality 90) for fast decode & compact cache.
    let mut out = Vec::with_capacity(raw_bytes.len().max(32 * 1024));
    let mut encoder = JpegEncoder::new_with_quality(&mut out, 90);
    encoder.encode_image(&dst)?;
    Ok((out, "image/jpeg"))
}

pub fn guess_mime(bytes: &[u8], url: &str) -> &'static str {
    if let Ok(fmt) = image::guess_format(bytes) {
        return match fmt {
            ImageFormat::WebP => "image/webp",
            ImageFormat::Jpeg => "image/jpeg",
            ImageFormat::Png => "image/png",
            ImageFormat::Gif => "image/gif",
            _ => "application/octet-stream",
        };
    }
    let lower = url.to_ascii_lowercase();
    if lower.contains(".webp") {
        "image/webp"
    } else if lower.contains(".png") {
        "image/png"
    } else if lower.contains(".gif") {
        "image/gif"
    } else {
        "image/jpeg"
    }
}

/// Helper used in tests: scrambles an image using the inverse strip mapping so round-trip can be proven.
pub fn scramble_for_test(img: &RgbaImage, num_slices: u32) -> RgbaImage {
    let (w, h) = img.dimensions();
    let plan = compute_strip_plan(h, num_slices);
    let mut scrambled = RgbaImage::new(w, h);
    for strip in plan {
        let view = img.view(0, strip.dst_y, w, strip.height);
        let _ = scrambled.copy_from(&*view, 0, strip.src_y);
    }
    scrambled
}

/// Helper to encode an `RgbaImage` to PNG bytes (for tests).
pub fn encode_png(img: &RgbaImage) -> Vec<u8> {
    let mut cur = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(img.clone())
        .write_to(&mut cur, ImageFormat::Png)
        .expect("png encode");
    cur.into_inner()
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    #[test]
    fn slice_count_ranges_match_js() {
        // Below 268850 => always 10
        assert_eq!(slice_count(220_980, "00001"), 10);
        assert_eq!(slice_count(268_849, "00001"), 10);
        // 268850..=421925 => even in 2..=20
        for aid in [268_850u64, 300_000, 421_925] {
            let n = slice_count(aid, "00001");
            assert!((2..=20).contains(&n) && n.is_multiple_of(2));
        }
        // >= 421926 => even in 2..=16
        for aid in [421_926u64, 1_500_845] {
            let n = slice_count(aid, "00001");
            assert!((2..=16).contains(&n) && n.is_multiple_of(2));
        }
    }

    #[test]
    fn strip_plan_covers_entire_image_bijectively() {
        for h in [100u32, 101, 107, 1799, 2403] {
            for slices in [2u32, 4, 6, 8, 10, 12, 14, 16, 18, 20] {
                let plan = compute_strip_plan(h, slices);
                let mut src_seen = vec![false; h as usize];
                let mut dst_seen = vec![false; h as usize];
                for s in &plan {
                    for dy in 0..s.height {
                        src_seen[(s.src_y + dy) as usize] = true;
                        dst_seen[(s.dst_y + dy) as usize] = true;
                    }
                }
                assert!(src_seen.into_iter().all(|b| b), "src gap for h={h} s={slices}");
                assert!(dst_seen.into_iter().all(|b| b), "dst gap for h={h} s={slices}");
            }
        }
    }

    #[test]
    fn roundtrip_unscramble_restores_original_rows() {
        let aid = 1_500_845u64;
        let url = "https://cdn-msp3.jmapiproxy3.cc/media/photos/1500845/00001.webp?t=123";
        let stem = extract_page_stem(url, "1");
        assert_eq!(stem, "00001");
        let n = slice_count(aid, &stem);

        // Create a gradient test image where each row has a distinct color band.
        let (w, h) = (32u32, 127u32);
        let mut orig = RgbaImage::new(w, h);
        for y in 0..h {
            let v = (y * 2) as u8;
            for x in 0..w {
                orig.put_pixel(x, y, Rgba([v, 255 - v, (v / 2), 255]));
            }
        }
        let scrambled = scramble_for_test(&orig, n);
        let png = encode_png(&scrambled);
        let (out_jpg, mime) = unscramble_image_bytes(&png, url, aid, DEFAULT_SCRAMBLE_ID, "1")
            .expect("unscramble");
        assert_eq!(mime, "image/jpeg");
        let decoded = image::load_from_memory(&out_jpg).expect("decode jpeg").to_rgb8();
        assert_eq!(decoded.dimensions(), (w, h));
        // Top row should be close to orig row 0 (0, 255, 0) and bottom row close to orig row h-1
        let top = decoded.get_pixel(16, 2);
        let bot = decoded.get_pixel(16, h - 3);
        assert!(top[0] < 30 && top[1] > 220, "top pixel mismatch: {top:?}");
        assert!(bot[0] > 220 && bot[1] < 30, "bot pixel mismatch: {bot:?}");
    }
}
