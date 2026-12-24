//! Parallel offline chapter download manager.

use crate::client::JmClient;
use crate::models::{DownloadStatus, DownloadedChapter};
use crate::storage::LocalStorage;
use chrono::Utc;
use futures_util::stream::{self, StreamExt};
use std::sync::Arc;
use tokio::fs;
use tokio::sync::Mutex;

#[derive(Clone)]
pub struct DownloadManager {
    client: JmClient,
    storage: LocalStorage,
    lock: Arc<Mutex<()>>,
}

impl DownloadManager {
    pub fn new(client: JmClient, storage: LocalStorage) -> Self {
        Self {
            client,
            storage,
            lock: Arc::new(Mutex::new(())),
        }
    }

    pub async fn list(&self) -> Vec<DownloadedChapter> {
        let _g = self.lock.lock().await;
        self.storage.load_downloads()
    }

    pub async fn delete(&self, album_id: &str, chapter_id: &str) -> Result<Vec<DownloadedChapter>, String> {
        let _g = self.lock.lock().await;
        self.storage
            .delete_download(album_id, chapter_id)
            .map_err(|e| e.to_string())
    }

    /// Starts downloading and unscrambling a chapter in the background with configurable concurrency.
    pub async fn enqueue_chapter(
        &self,
        album_id: String,
        chapter_id: String,
        album_title: String,
        chapter_title: String,
        author: String,
    ) -> Result<DownloadedChapter, String> {
        let concurrency = (self.storage.load_settings().image_concurrency as usize).clamp(4, 16);
        let chapter_data = self
            .client
            .get_chapter(&chapter_id)
            .await
            .map_err(|e| e.to_string())?;
        let total = chapter_data.images.len() as u64;
        let aid_num: u64 = chapter_id
            .parse()
            .or_else(|_| album_id.parse())
            .unwrap_or(0);
        let scramble_id = chapter_data.scramble_id;

        let initial = DownloadedChapter {
            album_id: album_id.clone(),
            chapter_id: chapter_id.clone(),
            album_title,
            chapter_title,
            author,
            total_pages: total,
            downloaded_pages: 0,
            status: DownloadStatus::Downloading,
            error: None,
            updated_at: Utc::now().timestamp(),
            pages: Vec::new(),
        };

        self.upsert_entry(initial.clone()).await;

        let mgr = self.clone();
        let images = chapter_data.images;
        tokio::spawn(async move {
            let dir = mgr.storage.chapter_download_dir(&album_id, &chapter_id);
            if let Err(e) = fs::create_dir_all(&dir).await {
                mgr.mark_failed(&album_id, &chapter_id, e.to_string()).await;
                return;
            }

            let mut results: Vec<(u64, Result<String, String>)> = stream::iter(images)
                .map(|p| {
                    let client = mgr.client.clone();
                    let dir = dir.clone();
                    let mgr_c = mgr.clone();
                    let a_id = album_id.clone();
                    let c_id = chapter_id.clone();
                    async move {
                        let page_num = p.page;
                        let ext = if p.image.to_ascii_lowercase().contains(".gif") {
                            "gif"
                        } else {
                            "jpg"
                        };
                        let fname = format!("{page_num:05}.{ext}");
                        let target = dir.join(&fname);
                        if target.exists() {
                            mgr_c.increment_progress(&a_id, &c_id).await;
                            return (page_num, Ok(fname));
                        }
                        match client
                            .fetch_unscrambled_page(
                                &p.image,
                                aid_num,
                                scramble_id,
                                &page_num.to_string(),
                            )
                            .await
                        {
                            Ok((bytes, _mime)) => match fs::write(&target, &bytes).await {
                                Ok(()) => {
                                    mgr_c.increment_progress(&a_id, &c_id).await;
                                    (page_num, Ok(fname))
                                }
                                Err(e) => (page_num, Err(e.to_string())),
                            },
                            Err(e) => (page_num, Err(e.to_string())),
                        }
                    }
                })
                .buffer_unordered(concurrency)
                .collect()
                .await;

            results.sort_by_key(|(p, _)| *p);
            let mut page_files = Vec::new();
            let mut first_err = None;
            for (_, r) in results {
                match r {
                    Ok(f) => page_files.push(f),
                    Err(e) if first_err.is_none() => first_err = Some(e),
                    Err(_) => {}
                }
            }

            let _g = mgr.lock.lock().await;
            let mut list = mgr.storage.load_downloads();
            if let Some(entry) = list
                .iter_mut()
                .find(|d| d.album_id == album_id && d.chapter_id == chapter_id)
            {
                entry.pages = page_files;
                entry.downloaded_pages = entry.pages.len() as u64;
                entry.updated_at = Utc::now().timestamp();
                if let Some(err) = first_err {
                    entry.status = DownloadStatus::Failed;
                    entry.error = Some(err);
                } else {
                    entry.status = DownloadStatus::Completed;
                    entry.error = None;
                }
                let _ = mgr.storage.save_downloads(&list);
            }
        });

        Ok(initial)
    }

    async fn upsert_entry(&self, entry: DownloadedChapter) {
        let _g = self.lock.lock().await;
        let mut list = self.storage.load_downloads();
        list.retain(|d| !(d.album_id == entry.album_id && d.chapter_id == entry.chapter_id));
        list.insert(0, entry);
        let _ = self.storage.save_downloads(&list);
    }

    async fn increment_progress(&self, album_id: &str, chapter_id: &str) {
        let _g = self.lock.lock().await;
        let mut list = self.storage.load_downloads();
        if let Some(entry) = list
            .iter_mut()
            .find(|d| d.album_id == album_id && d.chapter_id == chapter_id)
        {
            entry.downloaded_pages = (entry.downloaded_pages + 1).min(entry.total_pages);
            entry.updated_at = Utc::now().timestamp();
            let _ = self.storage.save_downloads(&list);
        }
    }

    async fn mark_failed(&self, album_id: &str, chapter_id: &str, err: String) {
        let _g = self.lock.lock().await;
        let mut list = self.storage.load_downloads();
        if let Some(entry) = list
            .iter_mut()
            .find(|d| d.album_id == album_id && d.chapter_id == chapter_id)
        {
            entry.status = DownloadStatus::Failed;
            entry.error = Some(err);
            entry.updated_at = Utc::now().timestamp();
            let _ = self.storage.save_downloads(&list);
        }
    }
}
