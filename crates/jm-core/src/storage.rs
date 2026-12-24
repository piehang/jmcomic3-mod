//! Local JSON persistence and cache management for settings, auth, history, bookshelf, and downloads.

use crate::models::{AppSettings, DownloadedChapter, LocalBookmark, LocalHistoryItem, MemberInfo};
use chrono::Utc;
use serde::{de::DeserializeOwned, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),
}

#[derive(Debug, Clone)]
pub struct LocalStorage {
    base_dir: PathBuf,
}

impl LocalStorage {
    pub fn new(base_dir: PathBuf) -> Result<Self, StorageError> {
        fs::create_dir_all(&base_dir)?;
        fs::create_dir_all(base_dir.join("cache").join("covers"))?;
        fs::create_dir_all(base_dir.join("cache").join("pages"))?;
        fs::create_dir_all(base_dir.join("downloads"))?;
        Ok(Self { base_dir })
    }

    pub fn base_dir(&self) -> &Path {
        &self.base_dir
    }

    pub fn cover_cache_dir(&self) -> PathBuf {
        self.base_dir.join("cache").join("covers")
    }

    pub fn page_cache_dir(&self) -> PathBuf {
        self.base_dir.join("cache").join("pages")
    }

    pub fn downloads_dir(&self) -> PathBuf {
        self.base_dir.join("downloads")
    }

    pub fn chapter_download_dir(&self, album_id: &str, chapter_id: &str) -> PathBuf {
        self.downloads_dir().join(album_id).join(chapter_id)
    }

    fn read_json<T: DeserializeOwned + Default>(&self, name: &str) -> T {
        let path = self.base_dir.join(name);
        fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    fn write_json<T: Serialize>(&self, name: &str, value: &T) -> Result<(), StorageError> {
        let path = self.base_dir.join(name);
        let tmp = self.base_dir.join(format!("{name}.tmp"));
        let data = serde_json::to_string_pretty(value)?;
        fs::write(&tmp, data)?;
        fs::rename(&tmp, &path)?;
        Ok(())
    }

    // --- Settings ---

    pub fn load_settings(&self) -> AppSettings {
        self.read_json("settings.json")
    }

    pub fn save_settings(&self, settings: &AppSettings) -> Result<(), StorageError> {
        self.write_json("settings.json", settings)
    }

    // --- Auth ---

    pub fn load_auth(&self) -> Option<MemberInfo> {
        let path = self.base_dir.join("auth.json");
        fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
    }

    pub fn save_auth(&self, auth: Option<&MemberInfo>) -> Result<(), StorageError> {
        let path = self.base_dir.join("auth.json");
        match auth {
            Some(info) => self.write_json("auth.json", info),
            None => {
                if path.exists() {
                    fs::remove_file(path)?;
                }
                Ok(())
            }
        }
    }

    // --- Reading History ---

    pub fn load_history(&self) -> Vec<LocalHistoryItem> {
        self.read_json("history.json")
    }

    pub fn upsert_history(&self, mut item: LocalHistoryItem) -> Result<Vec<LocalHistoryItem>, StorageError> {
        let mut list = self.load_history();
        item.updated_at = Utc::now().timestamp();
        list.retain(|x| x.album_id != item.album_id);
        list.insert(0, item);
        list.truncate(200);
        self.write_json("history.json", &list)?;
        Ok(list)
    }

    pub fn remove_history(&self, album_id: &str) -> Result<Vec<LocalHistoryItem>, StorageError> {
        let mut list = self.load_history();
        list.retain(|x| x.album_id != album_id);
        self.write_json("history.json", &list)?;
        Ok(list)
    }

    pub fn clear_history(&self) -> Result<(), StorageError> {
        self.write_json::<Vec<LocalHistoryItem>>("history.json", &Vec::new())
    }

    // --- Local Bookshelf ---

    pub fn load_bookmarks(&self) -> Vec<LocalBookmark> {
        self.read_json("bookmarks.json")
    }

    pub fn toggle_bookmark(
        &self,
        album_id: &str,
        title: &str,
        author: &str,
        folder: &str,
    ) -> Result<(bool, Vec<LocalBookmark>), StorageError> {
        let mut list = self.load_bookmarks();
        if let Some(pos) = list.iter().position(|x| x.album_id == album_id) {
            list.remove(pos);
            self.write_json("bookmarks.json", &list)?;
            Ok((false, list))
        } else {
            list.insert(
                0,
                LocalBookmark {
                    album_id: album_id.to_string(),
                    title: title.to_string(),
                    author: author.to_string(),
                    folder: if folder.is_empty() {
                        "默认书架".to_string()
                    } else {
                        folder.to_string()
                    },
                    added_at: Utc::now().timestamp(),
                },
            );
            self.write_json("bookmarks.json", &list)?;
            Ok((true, list))
        }
    }

    // --- Search History ---

    pub fn load_search_history(&self) -> Vec<String> {
        self.read_json("search_history.json")
    }

    pub fn push_search_history(&self, query: &str) -> Result<Vec<String>, StorageError> {
        let q = query.trim();
        let mut list = self.load_search_history();
        if !q.is_empty() {
            list.retain(|x| x != q);
            list.insert(0, q.to_string());
            list.truncate(30);
            self.write_json("search_history.json", &list)?;
        }
        Ok(list)
    }

    pub fn clear_search_history(&self) -> Result<(), StorageError> {
        self.write_json::<Vec<String>>("search_history.json", &Vec::new())
    }

    // --- Downloads Index ---

    pub fn load_downloads(&self) -> Vec<DownloadedChapter> {
        self.read_json("downloads.json")
    }

    pub fn save_downloads(&self, list: &[DownloadedChapter]) -> Result<(), StorageError> {
        self.write_json("downloads.json", &list)
    }

    pub fn delete_download(&self, album_id: &str, chapter_id: &str) -> Result<Vec<DownloadedChapter>, StorageError> {
        let dir = self.chapter_download_dir(album_id, chapter_id);
        if dir.exists() {
            let _ = fs::remove_dir_all(&dir);
        }
        let mut list = self.load_downloads();
        list.retain(|d| !(d.album_id == album_id && d.chapter_id == chapter_id));
        self.save_downloads(&list)?;
        Ok(list)
    }

    // --- Cache Size & Cleanup ---

    pub fn cache_size_bytes(&self) -> u64 {
        dir_size(&self.base_dir.join("cache"))
    }

    pub fn clear_image_cache(&self) -> Result<(), StorageError> {
        let cache = self.base_dir.join("cache");
        if cache.exists() {
            fs::remove_dir_all(&cache)?;
        }
        fs::create_dir_all(self.cover_cache_dir())?;
        fs::create_dir_all(self.page_cache_dir())?;
        Ok(())
    }
}

fn dir_size(path: &Path) -> u64 {
    let mut total = 0;
    if let Ok(entries) = fs::read_dir(path) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                total += dir_size(&p);
            } else if let Ok(meta) = entry.metadata() {
                total += meta.len();
            }
        }
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn persists_history_and_bookmarks() {
        let dir = tempdir().expect("tempdir");
        let st = LocalStorage::new(dir.path().to_path_buf()).expect("init storage");
        let (added, list) = st
            .toggle_bookmark("12345", "Test Comic", "Author", "")
            .expect("bookmark add");
        assert!(added);
        assert_eq!(list.len(), 1);
        let (added2, list2) = st
            .toggle_bookmark("12345", "Test Comic", "Author", "")
            .expect("bookmark remove");
        assert!(!added2);
        assert!(list2.is_empty());

        let hist = st
            .upsert_history(LocalHistoryItem {
                album_id: "12345".into(),
                chapter_id: "12345".into(),
                chapter_name: "第1话".into(),
                title: "Test Comic".into(),
                author: "Author".into(),
                page: 5,
                total_pages: 20,
                updated_at: 0,
            })
            .expect("upsert history");
        assert_eq!(hist.len(), 1);
        assert_eq!(hist[0].page, 5);
    }
}
