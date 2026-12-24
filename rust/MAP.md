# Port Map — JMComic3-RS (天堂)

## Goal
Rewrite `piehang/jmcomic3-mod` (JMComic3 v2.1.12 Capacitor/React Android APK) into a clean, fast, cross-platform Rust + Tauri v2 application (**Windows EXE + Android APK**), with full comic features, zero ads/games/movies, Simplified Chinese, minimalist reader UI, and original app identity (`天堂` / `com.a7m3p9xv.t6qk2z9.app`).

## ADR Index
See [DECISIONS.md](DECISIONS.md):
- ADR-001: Cross-platform Target & Tauri v2 Architecture
- ADR-002: Faithful JMComic3 v2.1.12 Protocol Compatibility
- ADR-003: Full Pure Comic Feature Scope (Mod Parity)
- ADR-004: App Identity & Coexistence
- ADR-005: Visual Design System (Minimalist Modern Reader)
- ADR-006: Build Path Safety (ASCII Drive Substitution / Pure-ASCII Staging)

## Units & Waves

| Wave | Unit | Path | Status | Verification |
|---|---|---|---|---|
| Wave 1 | Protocol Crypto (`token`, `AES-256-ECB`, host decrypt) | `crates/jm-core/src/crypto.rs` | done | `rust-anything gate` PASS (`1,246/1,246` exact + `172` fresh + `290` perturbed, 100% coverage) + unit tests |
| Wave 1 | Image Unscrambling (`slice_count`, strip geometry, WebP/JPEG/PNG reassembly) | `crates/jm-core/src/scramble.rs` | done | `rust-anything gate` PASS + bijective strip & round-trip image tests + live WebP unscramble |
| Wave 2 | Data Models & Serde Normalization | `crates/jm-core/src/models.rs` | done | Verified against live v2.1.12 endpoints |
| Wave 2 | Host Discovery & Route Probing | `crates/jm-core/src/host.rs` | done | Live TOS discovery (`newsvr-2025.txt`) + embedded backup test |
| Wave 2 | Async HTTP API Client (all comic endpoints) | `crates/jm-core/src/client.rs` | done | Live end-to-end integration test PASS (`crates/jm-core/tests/live_api.rs`) |
| Wave 3 | Local Persistence, Cache & Offline Downloader | `crates/jm-core/src/storage.rs`, `crates/jm-core/src/downloader.rs` | done | Unit tests + `clippy -D warnings` PASS |
| Wave 4 | Tauri v2 Host Backend & Custom `jmimg://` Image Protocol | `src-tauri/` | done | `cargo clippy --workspace --all-targets -- -D warnings` PASS |
| Wave 4 | Minimalist Modern Reader Frontend | `ui/` | done | ES module syntax checks PASS; Dark / Paper / Light themes |
| Wave 5 | Windows EXE & Android ARM64 APK Packaging | `build-windows.ps1`, `build-android.ps1` | done | Windows Release EXE (9.74 MB) & signed Android ARM64 APK (10.00 MB) built & verified |

## Reference Artifacts
- Original unpacked JS & icons: `reference/jmcomic3-mod/`
- Protocol verification JS harness & gated crate: `rust/ref-js/rust/jm-protocol-rs/`
