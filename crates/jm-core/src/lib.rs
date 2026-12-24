//! Pure Rust core for JMComic3 (v2.1.12 protocol).

pub mod client;
pub mod crypto;
pub mod downloader;
pub mod host;
pub mod image_pool;
pub mod models;
pub mod proxy;
pub mod scramble;
pub mod storage;

pub use client::JmClient;
pub use image_pool::{CachedImage, CdnMirrorPool, MemoryImageCache, Singleflight};
pub use models::*;
pub use storage::LocalStorage;
