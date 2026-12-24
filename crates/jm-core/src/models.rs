//! Data models for JMComic3 v2.1.12 API responses and local application state.

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

/// Deserializes a JSON string, number, or null into a `String`.
pub fn de_flex_string<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    let val = Option::<Value>::deserialize(deserializer)?;
    Ok(match val {
        Some(Value::String(s)) => s,
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(b)) => b.to_string(),
        _ => String::new(),
    })
}

/// Deserializes a JSON number, string, or null into a `u64`.
pub fn de_flex_u64<'de, D>(deserializer: D) -> Result<u64, D::Error>
where
    D: Deserializer<'de>,
{
    let val = Option::<Value>::deserialize(deserializer)?;
    Ok(match val {
        Some(Value::Number(n)) => n
            .as_u64()
            .or_else(|| n.as_f64().map(|f| f.max(0.0) as u64))
            .unwrap_or(0),
        Some(Value::String(s)) => s.trim().parse::<u64>().unwrap_or(0),
        _ => 0,
    })
}

/// Deserializes a JSON boolean, int (`0`/`1`), or string (`"true"`/`"1"`) into `bool`.
pub fn de_flex_bool<'de, D>(deserializer: D) -> Result<bool, D::Error>
where
    D: Deserializer<'de>,
{
    let val = Option::<Value>::deserialize(deserializer)?;
    Ok(match val {
        Some(Value::Bool(b)) => b,
        Some(Value::Number(n)) => n.as_i64().unwrap_or(0) != 0,
        Some(Value::String(s)) => matches!(s.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes"),
        _ => false,
    })
}

/// Deserializes a `Vec<String>` where the server may send an array, null, empty string, or comma/space-separated string.
pub fn de_flex_string_vec<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
where
    D: Deserializer<'de>,
{
    let val = Option::<Value>::deserialize(deserializer)?;
    Ok(match val {
        Some(Value::Array(arr)) => arr
            .into_iter()
            .filter_map(|v| match v {
                Value::String(s) if !s.trim().is_empty() => Some(s),
                Value::Number(n) => Some(n.to_string()),
                _ => None,
            })
            .collect(),
        Some(Value::String(s)) if !s.trim().is_empty() => s
            .split(|c: char| c.is_whitespace() || c == ',')
            .map(str::trim)
            .filter(|x| !x.is_empty())
            .map(ToString::to_string)
            .collect(),
        _ => Vec::new(),
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HostRoute {
    pub host: String,
    pub name: String,
    #[serde(default)]
    pub latency_ms: Option<u64>,
    #[serde(default)]
    pub img_host: Option<String>,
    #[serde(default)]
    pub image_latency_ms: Option<u64>,
    #[serde(default)]
    pub ok: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HostConfig {
    pub routes: Vec<HostRoute>,
    pub source: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ImageShunt {
    #[serde(default, deserialize_with = "de_flex_string")]
    pub title: String,
    #[serde(default, deserialize_with = "de_flex_u64")]
    pub key: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SettingData {
    #[serde(default, deserialize_with = "de_flex_string")]
    pub img_host: String,
    #[serde(default, deserialize_with = "de_flex_string")]
    pub base_url: String,
    #[serde(default, deserialize_with = "de_flex_string")]
    pub cn_base_url: String,
    #[serde(default, deserialize_with = "de_flex_string")]
    pub main_web_host: String,
    #[serde(default, deserialize_with = "de_flex_string")]
    pub jm3_version: String,
    #[serde(default, deserialize_with = "de_flex_u64")]
    pub is_cn: u64,
    #[serde(default)]
    pub app_shunts: Vec<ImageShunt>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CategoryRef {
    #[serde(default, deserialize_with = "de_flex_string")]
    pub id: String,
    #[serde(default, deserialize_with = "de_flex_string")]
    pub title: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ComicCard {
    #[serde(default, deserialize_with = "de_flex_string")]
    pub id: String,
    #[serde(default, deserialize_with = "de_flex_string")]
    pub name: String,
    #[serde(default, deserialize_with = "de_flex_string")]
    pub author: String,
    #[serde(default, deserialize_with = "de_flex_string")]
    pub description: String,
    #[serde(default, deserialize_with = "de_flex_string")]
    pub image: String,
    #[serde(default)]
    pub category: Option<CategoryRef>,
    #[serde(default)]
    pub category_sub: Option<CategoryRef>,
    #[serde(default, deserialize_with = "de_flex_bool")]
    pub liked: bool,
    #[serde(default, deserialize_with = "de_flex_bool")]
    pub is_favorite: bool,
    #[serde(default, deserialize_with = "de_flex_u64")]
    pub update_at: u64,
    #[serde(default, deserialize_with = "de_flex_string")]
    pub adddate: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PromoteSection {
    #[serde(default, deserialize_with = "de_flex_string")]
    pub id: String,
    #[serde(default, deserialize_with = "de_flex_string")]
    pub title: String,
    #[serde(default, deserialize_with = "de_flex_string")]
    pub slug: String,
    #[serde(default, rename = "type", deserialize_with = "de_flex_string")]
    pub section_type: String,
    #[serde(default, deserialize_with = "de_flex_string")]
    pub filter_val: String,
    #[serde(default)]
    pub content: Vec<ComicCard>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PromoteListData {
    #[serde(default, deserialize_with = "de_flex_u64")]
    pub total: u64,
    #[serde(default)]
    pub list: Vec<ComicCard>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CategoryItem {
    #[serde(default, deserialize_with = "de_flex_string")]
    pub id: String,
    #[serde(default, deserialize_with = "de_flex_string")]
    pub name: String,
    #[serde(default, deserialize_with = "de_flex_string")]
    pub slug: String,
    #[serde(default, deserialize_with = "de_flex_u64")]
    pub total_albums: u64,
    #[serde(default)]
    pub sub_categories: Vec<SubCategoryItem>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SubCategoryItem {
    #[serde(default, deserialize_with = "de_flex_string")]
    pub cid: String,
    #[serde(default, deserialize_with = "de_flex_string")]
    pub name: String,
    #[serde(default, deserialize_with = "de_flex_string")]
    pub slug: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TagBlock {
    #[serde(default, deserialize_with = "de_flex_string")]
    pub title: String,
    #[serde(default, deserialize_with = "de_flex_string_vec")]
    pub content: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CategoriesData {
    #[serde(default)]
    pub categories: Vec<CategoryItem>,
    #[serde(default)]
    pub blocks: Vec<TagBlock>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ComicListPage {
    #[serde(default, deserialize_with = "de_flex_string")]
    pub search_query: String,
    #[serde(default, deserialize_with = "de_flex_u64")]
    pub total: u64,
    #[serde(default)]
    pub content: Vec<ComicCard>,
    #[serde(default, deserialize_with = "de_flex_string_vec")]
    pub tags: Vec<String>,
    #[serde(default, deserialize_with = "de_flex_string")]
    pub redirect_aid: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WeekCategory {
    #[serde(default, deserialize_with = "de_flex_string")]
    pub id: String,
    #[serde(default, deserialize_with = "de_flex_string")]
    pub title: String,
    #[serde(default, deserialize_with = "de_flex_string")]
    pub time: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WeekType {
    #[serde(default, deserialize_with = "de_flex_string")]
    pub id: String,
    #[serde(default, deserialize_with = "de_flex_string")]
    pub title: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WeekData {
    #[serde(default)]
    pub categories: Vec<WeekCategory>,
    #[serde(default, rename = "type")]
    pub types: Vec<WeekType>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WeekFilterData {
    #[serde(default, deserialize_with = "de_flex_u64")]
    pub total: u64,
    #[serde(default)]
    pub list: Vec<ComicCard>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SeriesItem {
    #[serde(default, deserialize_with = "de_flex_string")]
    pub id: String,
    #[serde(default, deserialize_with = "de_flex_string")]
    pub name: String,
    #[serde(default, deserialize_with = "de_flex_string")]
    pub sort: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AlbumDetail {
    #[serde(default, deserialize_with = "de_flex_string")]
    pub id: String,
    #[serde(default, deserialize_with = "de_flex_string")]
    pub name: String,
    #[serde(default, deserialize_with = "de_flex_string")]
    pub addtime: String,
    #[serde(default, deserialize_with = "de_flex_string")]
    pub description: String,
    #[serde(default, deserialize_with = "de_flex_string")]
    pub total_views: String,
    #[serde(default, deserialize_with = "de_flex_u64")]
    pub total_photos: u64,
    #[serde(default, deserialize_with = "de_flex_string")]
    pub likes: String,
    #[serde(default)]
    pub series: Vec<SeriesItem>,
    #[serde(default, deserialize_with = "de_flex_string")]
    pub series_id: String,
    #[serde(default, deserialize_with = "de_flex_string")]
    pub comment_total: String,
    #[serde(default, deserialize_with = "de_flex_string_vec")]
    pub author: Vec<String>,
    #[serde(default, deserialize_with = "de_flex_string_vec")]
    pub tags: Vec<String>,
    #[serde(default, deserialize_with = "de_flex_string_vec")]
    pub works: Vec<String>,
    #[serde(default, deserialize_with = "de_flex_string_vec")]
    pub actors: Vec<String>,
    #[serde(default)]
    pub related_list: Vec<ComicCard>,
    #[serde(default, deserialize_with = "de_flex_bool")]
    pub liked: bool,
    #[serde(default, deserialize_with = "de_flex_bool")]
    pub is_favorite: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ChapterPage {
    #[serde(default, deserialize_with = "de_flex_u64")]
    pub page: u64,
    #[serde(default, deserialize_with = "de_flex_string")]
    pub image: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ChapterReadData {
    #[serde(default, deserialize_with = "de_flex_string")]
    pub id: String,
    #[serde(default, deserialize_with = "de_flex_u64")]
    pub scramble_id: u64,
    #[serde(default, deserialize_with = "de_flex_string")]
    pub name: String,
    #[serde(default, deserialize_with = "de_flex_u64")]
    pub total_page: u64,
    #[serde(default)]
    pub images: Vec<ChapterPage>,
    #[serde(default, deserialize_with = "de_flex_string")]
    pub addtime: String,
    #[serde(default, deserialize_with = "de_flex_string")]
    pub series_id: String,
    #[serde(default, deserialize_with = "de_flex_bool")]
    pub is_favorite: bool,
    #[serde(default, deserialize_with = "de_flex_bool")]
    pub liked: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CommentReply {
    #[serde(default, alias = "CID", deserialize_with = "de_flex_string")]
    pub cid: String,
    #[serde(default, alias = "UID", deserialize_with = "de_flex_string")]
    pub uid: String,
    #[serde(default, deserialize_with = "de_flex_string")]
    pub username: String,
    #[serde(default, deserialize_with = "de_flex_string")]
    pub nickname: String,
    #[serde(default, deserialize_with = "de_flex_string")]
    pub photo: String,
    #[serde(default, deserialize_with = "de_flex_string")]
    pub content: String,
    #[serde(default, deserialize_with = "de_flex_string")]
    pub addtime: String,
    #[serde(default, deserialize_with = "de_flex_string")]
    pub likes: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CommentItem {
    #[serde(default, alias = "CID", deserialize_with = "de_flex_string")]
    pub cid: String,
    #[serde(default, alias = "UID", deserialize_with = "de_flex_string")]
    pub uid: String,
    #[serde(default, alias = "AID", deserialize_with = "de_flex_string")]
    pub aid: String,
    #[serde(default, deserialize_with = "de_flex_string")]
    pub username: String,
    #[serde(default, deserialize_with = "de_flex_string")]
    pub nickname: String,
    #[serde(default, deserialize_with = "de_flex_string")]
    pub photo: String,
    #[serde(default, deserialize_with = "de_flex_string")]
    pub content: String,
    #[serde(default, deserialize_with = "de_flex_string")]
    pub addtime: String,
    #[serde(default, deserialize_with = "de_flex_string")]
    pub likes: String,
    #[serde(default, deserialize_with = "de_flex_string")]
    pub spoiler: String,
    #[serde(default, alias = "replys")]
    pub replies: Vec<CommentReply>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CommentListData {
    #[serde(default)]
    pub list: Vec<CommentItem>,
    #[serde(default, deserialize_with = "de_flex_u64")]
    pub total: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MemberInfo {
    #[serde(default, deserialize_with = "de_flex_string")]
    pub uid: String,
    #[serde(default, deserialize_with = "de_flex_string")]
    pub username: String,
    #[serde(default, deserialize_with = "de_flex_string")]
    pub email: String,
    #[serde(default, deserialize_with = "de_flex_string")]
    pub photo: String,
    #[serde(default, deserialize_with = "de_flex_string")]
    pub level_name: String,
    #[serde(default, deserialize_with = "de_flex_u64")]
    pub level: u64,
    #[serde(default, deserialize_with = "de_flex_u64")]
    pub coin: u64,
    #[serde(default, deserialize_with = "de_flex_string")]
    pub s: String,
    #[serde(default, deserialize_with = "de_flex_string")]
    pub jwttoken: String,
    #[serde(default, deserialize_with = "de_flex_string")]
    pub favorites: String,
    #[serde(default, deserialize_with = "de_flex_string")]
    pub favorite_max: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FavoriteFolder {
    #[serde(default, alias = "FID", deserialize_with = "de_flex_string")]
    pub fid: String,
    #[serde(default, deserialize_with = "de_flex_string")]
    pub name: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FavoriteListData {
    #[serde(default)]
    pub list: Vec<ComicCard>,
    #[serde(default)]
    pub folder_list: Vec<FavoriteFolder>,
    #[serde(default, deserialize_with = "de_flex_u64")]
    pub total: u64,
    #[serde(default, deserialize_with = "de_flex_u64")]
    pub count: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ActionResult {
    #[serde(default, deserialize_with = "de_flex_string")]
    pub status: String,
    #[serde(default, deserialize_with = "de_flex_string")]
    pub msg: String,
    #[serde(default, rename = "type", deserialize_with = "de_flex_string")]
    pub action_type: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WatchListData {
    #[serde(default)]
    pub list: Vec<ComicCard>,
    #[serde(default, deserialize_with = "de_flex_u64")]
    pub total: u64,
}

// --- Local storage models ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CdnMirrorStatus {
    pub origin: String,
    pub avg_latency_ms: u64,
    pub successes: u64,
    pub failures: u64,
    pub healthy: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    #[serde(default)]
    pub active_host: String,
    #[serde(default)]
    pub img_host: String,
    #[serde(default = "default_shunt")]
    pub app_img_shunt: u64,
    /// Proxy mode: `"auto"` (detect system/env proxy), `"manual"` (use `proxy_url`), `"direct"` (no proxy).
    #[serde(default = "default_proxy_mode")]
    pub proxy_mode: String,
    #[serde(default)]
    pub proxy_url: String,
    #[serde(default = "default_theme")]
    pub theme: String, // "dark" | "paper" | "light"
    #[serde(default = "default_read_mode")]
    pub read_mode: String, // "vertical" | "horizontal"
    #[serde(default = "default_reader_width")]
    pub reader_width: u32, // percentage 50..100
    #[serde(default = "default_true")]
    pub auto_preload: bool,
    /// Concurrent image download/prefetch workers (4..=16, default 10).
    #[serde(default = "default_concurrency")]
    pub image_concurrency: u32,
}

fn default_shunt() -> u64 {
    1
}
fn default_proxy_mode() -> String {
    "auto".to_string()
}
fn default_theme() -> String {
    "dark".to_string()
}
fn default_read_mode() -> String {
    "vertical".to_string()
}
fn default_reader_width() -> u32 {
    100
}
fn default_true() -> bool {
    true
}
fn default_concurrency() -> u32 {
    10
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            active_host: String::new(),
            img_host: String::new(),
            app_img_shunt: 1,
            proxy_mode: default_proxy_mode(),
            proxy_url: String::new(),
            theme: default_theme(),
            read_mode: default_read_mode(),
            reader_width: default_reader_width(),
            auto_preload: true,
            image_concurrency: default_concurrency(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalHistoryItem {
    pub album_id: String,
    pub chapter_id: String,
    pub chapter_name: String,
    pub title: String,
    pub author: String,
    pub page: u64,
    pub total_pages: u64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalBookmark {
    pub album_id: String,
    pub title: String,
    pub author: String,
    pub folder: String,
    pub added_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DownloadStatus {
    Queued,
    Downloading,
    Completed,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadedChapter {
    pub album_id: String,
    pub chapter_id: String,
    pub album_title: String,
    pub chapter_title: String,
    pub author: String,
    pub total_pages: u64,
    pub downloaded_pages: u64,
    pub status: DownloadStatus,
    pub error: Option<String>,
    pub updated_at: i64,
    pub pages: Vec<String>, // local filenames e.g. "00001.jpg"
}
