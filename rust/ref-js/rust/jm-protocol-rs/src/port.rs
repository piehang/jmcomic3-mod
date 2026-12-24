//! Isolated Rust port of `protocol.js` for `rust-anything gate` (mirrors `jm_core::crypto` & `jm_core::scramble`).

#![forbid(unsafe_code)]

use aes::cipher::{BlockDecryptMut, KeyInit, block_padding::Pkcs7};
use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use md5::{Digest, Md5};

const APP_VERSION: &str = "2.1.12";
const TOKEN_SECRET: &str = "185Hcomic3PAPP7R";
const HOST_KEY_SEED: &str = "diosfjckwpqpdfjkvnqQjsik";
const RANGE_10_MIN: i64 = 268_850;
const RANGE_10_MAX: i64 = 421_925;
const RANGE_8_MIN: i64 = 421_926;

fn md5_hex(input: &str) -> String {
    let mut h = Md5::new();
    h.update(input.as_bytes());
    hex::encode(h.finalize())
}

fn js_num_string(v: f64) -> String {
    if v.is_nan() {
        return "NaN".to_string();
    }
    if v.is_infinite() {
        return if v.is_sign_negative() {
            "-Infinity".to_string()
        } else {
            "Infinity".to_string()
        };
    }
    if v == 0.0 {
        return "0".to_string();
    }
    if v.abs() >= 1e21 {
        let s = format!("{v:e}");
        if let Some((mant, exp)) = s.split_once('e') {
            let sign = if exp.starts_with('-') { "" } else { "+" };
            return format!("{mant}e{sign}{exp}");
        }
        return s;
    }
    if v.fract() == 0.0 {
        return format!("{v:.0}");
    }
    format!("{v}")
}

fn json_f64(v: f64) -> serde_json::Value {
    if !v.is_finite() {
        return serde_json::Value::Null;
    }
    if v == 0.0 {
        return serde_json::json!(0);
    }
    if v.fract() == 0.0 && v >= (i64::MIN as f64) && v < (i64::MAX as f64) {
        return serde_json::json!(v as i64);
    }
    serde_json::json!(v)
}

/// Port of `buildTokenparam` (`protocol.js:17`).
pub fn build_tokenparam(ts: f64) -> Result<String, String> {
    Ok(format!("{},{APP_VERSION}", js_num_string(ts.trunc())))
}

/// Port of `buildToken` (`protocol.js:25`).
pub fn build_token(ts: f64) -> Result<String, String> {
    Ok(md5_hex(&format!(
        "{}{TOKEN_SECRET}",
        js_num_string(ts.trunc())
    )))
}

/// Port of `sliceCount` (`protocol.js:33`).
pub fn slice_count(aid: f64, page_stem: String) -> Result<f64, String> {
    let aid_num = aid.trunc();
    if aid_num < (RANGE_10_MIN as f64) {
        return Ok(10.0);
    }
    let digest = md5_hex(&format!("{}{page_stem}", js_num_string(aid_num)));
    let mut r = digest.bytes().last().unwrap_or(b'0') as u32;
    if aid_num >= (RANGE_10_MIN as f64) && aid_num <= (RANGE_10_MAX as f64) {
        r %= 10;
    } else if aid_num >= (RANGE_8_MIN as f64) {
        r %= 8;
    }
    Ok(((r + 1) * 2) as f64)
}

/// Port of `needsUnscramble` (`protocol.js:52`).
pub fn needs_unscramble(image_url: String, aid: f64, scramble_id: f64) -> Result<bool, String> {
    if image_url.to_lowercase().contains(".gif") {
        return Ok(false);
    }
    Ok(aid.trunc() >= scramble_id.trunc())
}

/// Port of `extractPageStem` (`protocol.js:64`).
pub fn extract_page_stem(image_url: String, fallback_page: String) -> Result<String, String> {
    let without_query = image_url.split(['?', '#']).next().unwrap_or(&image_url);
    let file_name = without_query.rsplit('/').next().unwrap_or(without_query);
    if let Some((stem, ext)) = file_name.rsplit_once('.') {
        let ext_lower = ext.to_ascii_lowercase();
        if matches!(ext_lower.as_str(), "webp" | "jpg" | "jpeg" | "png") && !stem.is_empty() {
            return Ok(stem.to_string());
        }
    }
    Ok(fallback_page)
}

/// Port of `computeStripPlanJson` (`protocol.js:83`).
pub fn compute_strip_plan_json(img_height: f64, num_slices: f64) -> Result<String, String> {
    let h = img_height.trunc();
    let t = num_slices.trunc();
    if h <= 0.0 || t <= 1.0 || h < t {
        let clamped = if h.is_nan() {
            f64::NAN
        } else if h > 0.0 {
            h
        } else {
            0.0
        };
        let arr = serde_json::json!([{"src_y": 0, "dst_y": 0, "height": json_f64(clamped)}]);
        return serde_json::to_string(&arr).map_err(|e| e.to_string());
    }
    if t.is_nan() || !t.is_finite() {
        return Ok("[]".to_string());
    }
    let rem = h % t;
    let base_h = (h / t).floor();
    let count = t as usize;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let idx = i as f64;
        let mut slice_h = base_h;
        let mut dst_y = base_h * idx;
        let src_y = h - base_h * (idx + 1.0) - rem;
        if i == 0 {
            slice_h += rem;
        } else {
            dst_y += rem;
        }
        out.push(serde_json::json!({
            "src_y": json_f64(src_y),
            "dst_y": json_f64(dst_y),
            "height": json_f64(slice_h),
        }));
    }
    serde_json::to_string(&out).map_err(|e| e.to_string())
}

/// Port of `decryptHostPayloadText` (`protocol.js:110`).
pub fn decrypt_host_payload_text(ciphertext_b64: String) -> Result<String, String> {
    let key = md5_hex(HOST_KEY_SEED);
    let cleaned: String = ciphertext_b64
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    let mut buf = BASE64.decode(cleaned).map_err(|e| format!("Error: {e}"))?;
    type Aes256EcbDec = ecb::Decryptor<aes::Aes256>;
    let dec = Aes256EcbDec::new_from_slice(key.as_bytes()).map_err(|e| format!("Error: {e}"))?;
    let plain = dec
        .decrypt_padded_mut::<Pkcs7>(&mut buf)
        .map_err(|_| "Error: bad decrypt".to_string())?;
    String::from_utf8(plain.to_vec()).map_err(|e| format!("Error: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_protocol_helpers() {
        assert_eq!(build_tokenparam(1700000000.9).unwrap(), "1700000000,2.1.12");
        assert_eq!(build_tokenparam(1e21).unwrap(), "1e+21,2.1.12");
        assert_eq!(build_token(1700000000.0).unwrap().len(), 32);
        assert_eq!(slice_count(220980.0, "00001".into()).unwrap(), 10.0);
        assert!(needs_unscramble("https://x/00001.webp".into(), 1500845.0, 220980.0).unwrap());
        assert!(!needs_unscramble("https://x/00001.GIF".into(), 1500845.0, 220980.0).unwrap());
        assert_eq!(
            extract_page_stem("https://x/00001.webp?t=1".into(), "1".into()).unwrap(),
            "00001"
        );
        let plan = compute_strip_plan_json(1280.0, 10.0).unwrap();
        assert!(plan.contains("\"src_y\""));
        assert!(decrypt_host_payload_text("not-valid".into()).is_err());
    }
}
