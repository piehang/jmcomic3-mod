# Architecture Decision Records (ADRs) — JMComic3-RS (天堂)

## ADR-001: Cross-platform Target & Tauri v2 Architecture
- **Status**: accepted (2026-12-24)
- **Context**: `piehang/jmcomic3-mod` is a patched Capacitor + React Android APK (v2.1.12) without original source code. The user wants a clean Rust rewrite targeting both **Android APK** and **Windows Desktop EXE**.
- **Decision**: Build a Rust workspace with:
  1. `crates/jm-core`: Pure Rust core library owning JMComic3 v2.1.12 protocol signing, AES-256-ECB decryption, route discovery & latency probing, comic image unscrambling (de-scramble), API client, offline download manager, and local JSON/file storage.
  2. `src-tauri`: Tauri v2 host application exposing `jm-core` commands + a custom `jmimg://` (or local streaming/base64/asset) image protocol for zero-overhead unscrambled chapter image delivery across Windows WebView2 and Android WebView.
  3. `ui`: Zero-dependency lightweight ES-module + modern CSS frontend (no heavy React/MUI/Capacitor bundle) designed in a minimalist modern comic reader style (Dark / Warm Paper / Light themes).
- **Consequences**: Single Rust codebase powers both Windows EXE and Android APK; eliminates Capacitor/Cordova/React/MUI bloat and all 80+ ad components.

## ADR-002: Faithful JMComic3 v2.1.12 Protocol Compatibility
- **Status**: accepted (2026-12-24)
- **Context**: All protocol constants, crypto primitives, and endpoints were extracted directly from `jmcomic3-mod/assets/public/static/js/main.4bc249e2.js` and `9907.93ab0552.chunk.js` and verified against live endpoints.
- **Decision**:
  - App version header: `2.1.12`, `Tokenparam: "{ts},2.1.12"`, `Token: md5("{ts}185Hcomic3PAPP7R")`.
  - Response decryption: AES-256-ECB + PKCS7 with 32-byte ASCII hex key `md5("{ts}{secret}")`, trying `185Hcomic3PAPP7R` then `18comicAPPContent`.
  - Host discovery: fetch `newsvr-2025.txt` from the 3 BytePlus TOS endpoints with embedded fallback ciphertext, decrypted via AES-256-ECB with key `md5("diosfjckwpqpdfjkvnqQjsik")`.
  - Image unscrambling: exact slice count formula (`scramble_id`, `268850..=421925 => % 10`, `>= 421926 => % 8`, `< 268850 => 10`, `n = (r + 1) * 2`) and bottom-to-top strip reassembly, skipping `.gif` and `aid < scramble_id`.
  - Language default: `lang=CN` (Simplified Chinese).
- **Consequences**: Full parity with v2.1.12 servers; deterministic protocol units (`crypto`, `scramble`) are independently verified via `rust-anything` against reference JS implementations extracted from `main.4bc249e2.js`.

## ADR-003: Full Pure Comic Feature Scope (Mod Parity)
- **Status**: accepted (2026-12-24)
- **Context**: `jmcomic3-mod` removed ads, games, movies, splash countdowns, and sponsor popups while keeping Simplified Chinese and streamlined startup. The user requested the complete comic feature set.
- **Decision**: Implement full comic functionality:
  - Streamlined startup: auto-select fastest route (or manual route switcher with latency/image-load probing), straight to home without splash ads.
  - Home (`promote`, `latest`, `promote_list`, `serialization`, `random_recommend`).
  - Categories & Rankings (`categories`, `categories/filter` with sort modes: 最新/最多点赞/最多图片/最多观看 & time ranges: 日/周/月/总).
  - Weekly (`week`, `week/filter`).
  - Search (`search`, `hot_tags`, direct JM ID jump, local search history, tag/author/actor click-to-search).
  - Comic Detail (`album`, `like`, related comics, series/chapters list, favorite toggle & folder selection).
  - Chapter Reader (`comic_read` / `chapter`, Rust parallel fetch + unscramble + disk cache, vertical scroll & horizontal page modes, zoom, auto-hide HUD, volume/arrow key navigation, reading progress memory, chapter switcher).
  - Account & Personal Library (`login`, `logout`, `favorite`, `favorite_folder` add/rename/delete/move, `watch_list` sync) + full local bookshelf, local reading history, and offline chapter downloader (works even without login).
  - Comments (`forum`, `comment` post/reply, `comment_vote`, `comment_delete`).
  - Deliberately omitted: ads (`ad_content*`, `advertise*`), games (`allgames`, `game`), movies/hanime (`videos`, `video`, `latest_hanime`), sponsor/payment popups, hot-update overwrite.
- **Consequences**: Clean, fast, ad-free reader with complete comic capabilities online and offline.

## ADR-004: App Identity & Coexistence
- **Status**: accepted (2026-12-24)
- **Context**: User elected to keep `jmcomic3-mod`'s identity so it coexists with official JMComic3 on Android.
- **Decision**:
  - Product name / App label: `天堂`
  - Identifier / Android applicationId: `com.a7m3p9xv.t6qk2z9.app`
  - App icon: Derived from `jmcomic3-mod`'s white circular cat icon (`o-.png` / `as.png` / `Gc.png`).
- **Consequences**: Installs side-by-side with the official JMComic3 app on Android.

## ADR-005: Visual Design System (Minimalist Modern Reader)
- **Status**: accepted (2026-12-24)
- **Context**: User selected a minimalist, clean, modern reader aesthetic focusing on dark / warm eye-care paper themes, highlighting comic covers and immersive reading.
- **Decision**:
  - Three built-in themes: **暗夜 (Dark, `#111214` surface)**, **护眼纸感 (Paper, `#F5EFE2` warm parchment)**, **纯净浅色 (Light, `#F7F8FA`)**, with restrained warm accent (`#E87A3E`).
  - Responsive layout: adaptive sidebar rail on Windows desktop, clean bottom navigation bar on mobile/Android, generous 3:4 cover aspect ratio cards, subtle hairline borders, zero visual clutter.
- **Consequences**: Native-feeling ergonomics on both desktop mouse/keyboard and mobile touch screens.

## ADR-006: Build Path Safety (ASCII Drive Substitution)
- **Status**: accepted (2026-12-24)
- **Context**: Workspace lives under a path containing non-ASCII characters (`反重力\下载`), which can break Android NDK / Gradle / Cargo native build scripts on Windows.
- **Decision**: Provide `build-windows.ps1` and `build-android.ps1` using `subst` to map the project root to an ASCII drive letter during compilation, with explicit `ANDROID_HOME`, `NDK_HOME`, and `JAVA_HOME`.
- **Consequences**: Reliable, reproducible local builds for both Windows EXE and Android APK.
