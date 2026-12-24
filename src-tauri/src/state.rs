//! Shared application state with 64MB in-memory LRU image cache, singleflight deduplication,
//! separate priority concurrency lanes for reader pages vs covers, and background prefetch engine.

use futures_util::stream::{self, StreamExt};
use jm_core::downloader::DownloadManager;
use jm_core::{CachedImage, ChapterPage, JmClient, LocalStorage, MemoryImageCache, Singleflight};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use tokio::fs;
use tokio::sync::{RwLock, Semaphore};

#[cfg(target_os = "ios")]
const MEM_CACHE_BYTES: usize = 32 * 1024 * 1024; // 32 MB on iOS to stay well under Jetsam limits
#[cfg(not(target_os = "ios"))]
const MEM_CACHE_BYTES: usize = 64 * 1024 * 1024; // 64 MB RAM cache

#[derive(Clone)]
pub struct AppState {
    pub client: JmClient,
    pub storage: LocalStorage,
    pub downloader: DownloadManager,
    pub mem_cache: MemoryImageCache,
    pub singleflight: Singleflight,
    concurrency: Arc<AtomicUsize>,
    page_sem: Arc<RwLock<Arc<Semaphore>>>,
    cover_sem: Arc<RwLock<Arc<Semaphore>>>,
    chapter_prefetch_gen: Arc<AtomicU64>,
    cover_prefetch_gen: Arc<AtomicU64>,
}

impl AppState {
    pub fn init(data_dir: PathBuf) -> Result<Self, String> {
        let storage = LocalStorage::new(data_dir).map_err(|e| e.to_string())?;
        let settings = storage.load_settings();
        let client = JmClient::with_proxy_config(&settings.proxy_mode, &settings.proxy_url)
            .map_err(|e| e.to_string())?;
        let downloader = DownloadManager::new(client.clone(), storage.clone());
        let conc = (settings.image_concurrency as usize).clamp(4, 16);

        Ok(Self {
            client,
            storage,
            downloader,
            mem_cache: MemoryImageCache::new(MEM_CACHE_BYTES),
            singleflight: Singleflight::new(),
            concurrency: Arc::new(AtomicUsize::new(conc)),
            page_sem: Arc::new(RwLock::new(Arc::new(Semaphore::new(conc)))),
            cover_sem: Arc::new(RwLock::new(Arc::new(Semaphore::new(conc.min(10))))),
            chapter_prefetch_gen: Arc::new(AtomicU64::new(0)),
            cover_prefetch_gen: Arc::new(AtomicU64::new(0)),
        })
    }

    pub fn concurrency(&self) -> usize {
        self.concurrency.load(Ordering::Relaxed)
    }

    pub async fn update_concurrency(&self, new_conc: u32) {
        let c = (new_conc as usize).clamp(4, 16);
        self.concurrency.store(c, Ordering::Relaxed);
        *self.page_sem.write().await = Arc::new(Semaphore::new(c));
        *self.cover_sem.write().await = Arc::new(Semaphore::new(c.min(10)));
    }

    /// Serves a comic cover from RAM -> disk -> multi-CDN network with singleflight deduplication.
    pub async fn get_or_fetch_cover(
        &self,
        album_id: &str,
        update_at: u64,
    ) -> Result<CachedImage, String> {
        let key = format!("cover:{album_id}");
        if let Some(hit) = self.mem_cache.get(&key) {
            return Ok(hit);
        }

        let state = self.clone();
        let aid = album_id.to_string();
        let key_clone = key.clone();
        self.singleflight
            .run(&key, move || async move {
                if let Some(hit) = state.mem_cache.get(&key_clone) {
                    return Ok(hit);
                }

                let cache_path = state.storage.cover_cache_dir().join(format!("{aid}.jpg"));
                if let Ok(bytes) = fs::read(&cache_path).await {
                    if bytes.len() > 32 {
                        let mime = jm_core::scramble::guess_mime(&bytes, "cover.jpg");
                        return Ok(state.mem_cache.put(key_clone, bytes, mime));
                    }
                }

                let sem = state.cover_sem.read().await.clone();
                let _permit = sem
                    .acquire_owned()
                    .await
                    .map_err(|_| "cover semaphore closed".to_string())?;

                let img_host = state.client.img_host().await;
                let url = state.client.cover_url_for(&img_host, &aid, update_at);
                let (bytes, mime) = state
                    .client
                    .fetch_image_bytes_smart(&url, true)
                    .await
                    .map_err(|e| e.to_string())?;

                let cached = state.mem_cache.put(key_clone, bytes, mime);
                let write_bytes = cached.bytes.clone();
                tauri::async_runtime::spawn(async move {
                    let _ = fs::write(&cache_path, &*write_bytes).await;
                });
                Ok(cached)
            })
            .await
    }

    /// Serves an unscrambled chapter page from RAM -> disk -> multi-CDN hedged fetch + unscramble
    /// with singleflight deduplication and a dedicated reader-priority semaphore lane.
    pub async fn get_or_fetch_page(
        &self,
        aid_str: &str,
        aid: u64,
        scramble_id: u64,
        page_str: &str,
        raw_url: &str,
    ) -> Result<CachedImage, String> {
        let key = format!("page:{aid_str}:{page_str}");
        if let Some(hit) = self.mem_cache.get(&key) {
            return Ok(hit);
        }

        let state = self.clone();
        let aid_owned = aid_str.to_string();
        let page_owned = page_str.to_string();
        let url_owned = raw_url.to_string();
        let key_clone = key.clone();

        self.singleflight
            .run(&key, move || async move {
                if let Some(hit) = state.mem_cache.get(&key_clone) {
                    return Ok(hit);
                }

                let ext = if url_owned.to_ascii_lowercase().contains(".gif") {
                    "gif"
                } else {
                    "jpg"
                };
                let cache_path = state
                    .storage
                    .page_cache_dir()
                    .join(format!("{aid_owned}_{page_owned}.{ext}"));

                if let Ok(bytes) = fs::read(&cache_path).await {
                    if bytes.len() > 32 {
                        let mime = if ext == "gif" {
                            "image/gif"
                        } else {
                            "image/jpeg"
                        };
                        return Ok(state.mem_cache.put(key_clone, bytes, mime));
                    }
                }

                let sem = state.page_sem.read().await.clone();
                let _permit = sem
                    .acquire_owned()
                    .await
                    .map_err(|_| "page semaphore closed".to_string())?;

                let (bytes, mime) = state
                    .client
                    .fetch_unscrambled_page(&url_owned, aid, scramble_id, &page_owned)
                    .await
                    .map_err(|e| e.to_string())?;

                let cached = state.mem_cache.put(key_clone, bytes, mime);
                let write_bytes = cached.bytes.clone();
                tauri::async_runtime::spawn(async move {
                    let _ = fs::write(&cache_path, &*write_bytes).await;
                });
                Ok(cached)
            })
            .await
    }

    /// Fires a non-blocking multi-concurrent background prefetch of comic covers into RAM & disk cache.
    pub fn prefetch_covers_bg(&self, items: Vec<(String, u64)>) {
        if items.is_empty() {
            return;
        }
        let gen = self.cover_prefetch_gen.fetch_add(1, Ordering::SeqCst) + 1;
        let state = self.clone();
        let conc = self.concurrency().min(10);
        tauri::async_runtime::spawn(async move {
            let trimmed: Vec<(String, u64)> = items.into_iter().take(24).collect();
            stream::iter(trimmed)
                .map(|(aid, upd)| {
                    let st = state.clone();
                    async move {
                        if st.cover_prefetch_gen.load(Ordering::Relaxed) != gen {
                            return;
                        }
                        if st.mem_cache.get(&format!("cover:{aid}")).is_some() {
                            return;
                        }
                        let _ = st.get_or_fetch_cover(&aid, upd).await;
                    }
                })
                .buffer_unordered(conc)
                .collect::<Vec<()>>()
                .await;
        });
    }

    /// Fires a non-blocking priority multi-concurrent prefetch for a chapter window
    /// centered around `center_page` (`center_page..=center_page+12`, plus `center_page-1`).
    pub fn prefetch_chapter_window_bg(
        &self,
        aid_str: String,
        scramble_id: u64,
        pages: Vec<ChapterPage>,
        center_page: u64,
    ) {
        if pages.is_empty() {
            return;
        }
        let gen = self.chapter_prefetch_gen.fetch_add(1, Ordering::SeqCst) + 1;
        let state = self.clone();
        let conc = self.concurrency();
        let aid_num: u64 = aid_str.parse().unwrap_or(0);

        // Order pages by priority: center, center+1..center+12, center-1
        let mut prioritized: Vec<ChapterPage> = Vec::with_capacity(14);
        let start_idx = center_page.saturating_sub(1) as usize;
        for offset in 0..12usize {
            if let Some(p) = pages.get(start_idx + offset) {
                prioritized.push(p.clone());
            }
        }
        if start_idx > 0 {
            if let Some(prev) = pages.get(start_idx - 1) {
                prioritized.push(prev.clone());
            }
        }

        tauri::async_runtime::spawn(async move {
            stream::iter(prioritized)
                .map(|p| {
                    let st = state.clone();
                    let a_str = aid_str.clone();
                    async move {
                        if st.chapter_prefetch_gen.load(Ordering::Relaxed) != gen {
                            return;
                        }
                        let p_str = p.page.to_string();
                        if st.mem_cache.get(&format!("page:{a_str}:{p_str}")).is_some() {
                            return;
                        }
                        let _ = st
                            .get_or_fetch_page(&a_str, aid_num, scramble_id, &p_str, &p.image)
                            .await;
                    }
                })
                .buffer_unordered(conc)
                .collect::<Vec<()>>()
                .await;
        });
    }
}
