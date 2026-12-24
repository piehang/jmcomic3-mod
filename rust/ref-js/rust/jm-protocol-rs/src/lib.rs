//! JS bindings for `protocol.js`: generated from the signatures in `port.rs` by rust-anything.
//! Regenerate with `rust-anything refresh` after changing them.

use napi_derive::napi;

pub mod port;
pub mod wire;

#[allow(unused_imports)]
use serde_json::Value;

/// rusty_alloc: faster than the system allocator per call, and batches on all cores do
/// not serialize on it.
#[cfg(feature = "global-allocator")]
#[global_allocator]
static GLOBAL: rusty_alloc_api::RustyAlloc = rusty_alloc_api::RustyAlloc;

pub mod utf16;

fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|s| (*s).to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "unknown panic".into())
}

#[allow(dead_code)]
fn run<T>(f: impl FnOnce() -> Result<T, String>) -> napi::Result<T> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(result) => result.map_err(napi::Error::from_reason),
        Err(payload) => Err(napi::Error::from_reason(format!(
            "Rust panic: {}",
            panic_message(&*payload)
        ))),
    }
}

/// `buildTokenparam`.
#[napi(js_name = "buildTokenparam")]
pub fn build_tokenparam(ts: f64) -> napi::Result<String> {
    crate::run(move || {
        let out = port::build_tokenparam(ts)?;
        Ok(out)
    })
}

/// `buildToken`.
#[napi(js_name = "buildToken")]
pub fn build_token(ts: f64) -> napi::Result<String> {
    crate::run(move || {
        let out = port::build_token(ts)?;
        Ok(out)
    })
}

/// `sliceCount`.
#[napi(js_name = "sliceCount")]
pub fn slice_count(aid: f64, page_stem: String) -> napi::Result<f64> {
    crate::run(move || {
        let out = port::slice_count(aid, page_stem)?;
        Ok(out)
    })
}

/// `needsUnscramble`.
#[napi(js_name = "needsUnscramble")]
pub fn needs_unscramble(image_url: String, aid: f64, scramble_id: f64) -> napi::Result<bool> {
    crate::run(move || {
        let out = port::needs_unscramble(image_url, aid, scramble_id)?;
        Ok(out)
    })
}

/// `extractPageStem`.
#[napi(js_name = "extractPageStem")]
pub fn extract_page_stem(image_url: String, fallback_page: String) -> napi::Result<String> {
    crate::run(move || {
        let out = port::extract_page_stem(image_url, fallback_page)?;
        Ok(out)
    })
}

/// `computeStripPlanJson`.
#[napi(js_name = "computeStripPlanJson")]
pub fn compute_strip_plan_json(img_height: f64, num_slices: f64) -> napi::Result<String> {
    crate::run(move || {
        let out = port::compute_strip_plan_json(img_height, num_slices)?;
        Ok(out)
    })
}

/// `decryptHostPayloadText`.
#[napi(js_name = "decryptHostPayloadText")]
pub fn decrypt_host_payload_text(ciphertext_b64: String) -> napi::Result<String> {
    crate::run(move || {
        let out = port::decrypt_host_payload_text(ciphertext_b64)?;
        Ok(out)
    })
}

// ---- the binary wire ------------------------------------------------------------------------

type WireBuffers = (
    napi::bindgen_prelude::Uint8Array,
    napi::bindgen_prelude::Uint8Array,
    napi::bindgen_prelude::Uint32Array,
);

thread_local! {
    static WIRE: std::cell::RefCell<Option<WireBuffers>> = const { std::cell::RefCell::new(None) };
    static PENDING: std::cell::RefCell<Vec<u8>> = const { std::cell::RefCell::new(Vec::new()) };
    static SCRATCH: std::cell::RefCell<Vec<u8>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Registers the argument, result and argument-length buffers `index.cjs` uses.
#[napi(js_name = "rustAnythingWireInit")]
pub fn rust_anything_wire_init(
    input: napi::bindgen_prelude::Uint8Array,
    output: napi::bindgen_prelude::Uint8Array,
    mut len: napi::bindgen_prelude::Uint32Array,
) {
    WIRE.with(|w| {
        let mut w = w.borrow_mut();
        if let Some((_, _, old)) = w.as_mut() {
            // SAFETY: the call is synchronous; JS does not touch `wLen` until it returns.
            let old = unsafe { old.as_mut() };
            if let Some(owner) = old.get_mut(1) {
                *owner = 0;
            }
        }
        // SAFETY: the call is synchronous; JS does not touch `wLen` until it returns.
        if let Some(owner) = unsafe { len.as_mut() }.get_mut(1) {
            *owner = 1;
        }
        *w = Some((input, output, len));
    });
}

/// Copies a result that did not fit into the (now larger) result buffer.
#[napi(js_name = "rustAnythingWireFlush")]
pub fn rust_anything_wire_flush() -> f64 {
    let bytes = PENDING.with(|p| std::mem::take(&mut *p.borrow_mut()));
    WIRE.with(|w| {
        let mut w = w.borrow_mut();
        let Some((_, output, _)) = w.as_mut() else {
            return -1.0;
        };
        // SAFETY: the call is synchronous; JS does not touch `output` until it returns.
        let out = unsafe { output.as_mut() };
        let n = bytes.len().min(out.len());
        out[..n].copy_from_slice(&bytes[..n]);
        n as f64
    })
}

/// Reads the argument bytes (`wLen[0]` of them), runs `f`, and writes its result; a negative
/// return is the size of a result that did not fit, kept for `rustAnythingWireFlush`.
fn wire_io(
    f: impl FnOnce(&mut wire::Reader, &mut wire::Writer) -> Result<(), String>,
) -> napi::Result<f64> {
    WIRE.with(|cell| {
        let mut guard = cell.borrow_mut();
        let Some((input, output, len)) = guard.as_mut() else {
            return Err(napi::Error::from_reason(
                "rust-anything: the wire buffers are not registered",
            ));
        };
        let len = (len.first().copied().unwrap_or(0) as usize).min(input.len());
        let mut w = wire::Writer(SCRATCH.with(|s| std::mem::take(&mut *s.borrow_mut())));
        w.0.clear();
        let result = run(|| f(&mut wire::Reader::new(&input[..len]), &mut w));
        let keep = |w: wire::Writer| SCRATCH.with(|s| *s.borrow_mut() = w.0);
        match result {
            // A result of another shape than the TS type: JS runs the call through JSON.
            Err(e) if e.reason.starts_with(wire::MISMATCH) => {
                keep(w);
                return Ok(f64::NAN);
            }
            Err(e) => {
                keep(w);
                let mut m = wire::Writer::default();
                m.string16(&e.reason);
                // SAFETY: the call is synchronous; JS does not touch `output` until it returns.
                let out = unsafe { output.as_mut() };
                if m.0.len() > out.len() {
                    return Err(e);
                }
                out[..m.0.len()].copy_from_slice(&m.0);
                return Ok(f64::INFINITY);
            }
            Ok(()) => {}
        }
        // SAFETY: the call is synchronous; JS does not touch `output` until it returns.
        let out = unsafe { output.as_mut() };
        let n = w.0.len();
        if n > out.len() {
            PENDING.with(|p| *p.borrow_mut() = w.0);
            return Ok(-(n as f64));
        }
        out[..n].copy_from_slice(&w.0);
        keep(w);
        Ok(n as f64)
    })
}

/// `buildTokenparam` over the binary wire.
#[napi(js_name = "buildTokenparamWire")]
pub fn build_tokenparam_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let ts: f64 = r.f64()?;
        let out = &port::build_tokenparam(ts)?;
        w.string16(out);
        Ok(())
    })
}

/// `buildToken` over the binary wire.
#[napi(js_name = "buildTokenWire")]
pub fn build_token_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let ts: f64 = r.f64()?;
        let out = &port::build_token(ts)?;
        w.string16(out);
        Ok(())
    })
}

/// `sliceCount` over the binary wire.
#[napi(js_name = "sliceCountWire")]
pub fn slice_count_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let aid: f64 = r.f64()?;
        let page_stem: String = r.string16()?;
        let out = &port::slice_count(aid, page_stem)?;
        w.f64(*out);
        Ok(())
    })
}

/// `needsUnscramble` over the binary wire.
#[napi(js_name = "needsUnscrambleWire")]
pub fn needs_unscramble_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let image_url: String = r.string16()?;
        let aid: f64 = r.f64()?;
        let scramble_id: f64 = r.f64()?;
        let out = &port::needs_unscramble(image_url, aid, scramble_id)?;
        w.bool(*out);
        Ok(())
    })
}

/// `extractPageStem` over the binary wire.
#[napi(js_name = "extractPageStemWire")]
pub fn extract_page_stem_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let image_url: String = r.string16()?;
        let fallback_page: String = r.string16()?;
        let out = &port::extract_page_stem(image_url, fallback_page)?;
        w.string16(out);
        Ok(())
    })
}

/// `computeStripPlanJson` over the binary wire.
#[napi(js_name = "computeStripPlanJsonWire")]
pub fn compute_strip_plan_json_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let img_height: f64 = r.f64()?;
        let num_slices: f64 = r.f64()?;
        let out = &port::compute_strip_plan_json(img_height, num_slices)?;
        w.string16(out);
        Ok(())
    })
}

/// `decryptHostPayloadText` over the binary wire.
#[napi(js_name = "decryptHostPayloadTextWire")]
pub fn decrypt_host_payload_text_wire() -> napi::Result<f64> {
    wire_io(|r, w| {
        let ciphertext_b64: String = r.string16()?;
        let out = &port::decrypt_host_payload_text(ciphertext_b64)?;
        w.string16(out);
        Ok(())
    })
}
