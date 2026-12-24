//! Tauri IPC commands bridging the minimalist UI to `jm-core` with background multi-concurrent prefetching.

use crate::state::AppState;
use jm_core::*;
use serde::Serialize;
use tauri::State;

#[derive(Debug, Serialize)]
pub struct BootstrapPayload {
    pub settings: AppSettings,
    pub auth: Option<MemberInfo>,
    pub bookmarks: Vec<LocalBookmark>,
    pub history: Vec<LocalHistoryItem>,
    pub downloads: Vec<DownloadedChapter>,
    pub search_history: Vec<String>,
    pub routes: Vec<HostRoute>,
    pub shunts: Vec<ImageShunt>,
    pub effective_proxy: Option<String>,
    pub cdn_status: Vec<CdnMirrorStatus>,
}

#[tauri::command]
pub fn get_img_origin() -> String {
    #[cfg(any(target_os = "windows", target_os = "android"))]
    {
        "http://jmimg.localhost".to_string()
    }
    #[cfg(not(any(target_os = "windows", target_os = "android")))]
    {
        "jmimg://localhost".to_string()
    }
}

#[tauri::command]
pub async fn bootstrap(state: State<'_, AppState>) -> Result<BootstrapPayload, String> {
    let mut settings = state.storage.load_settings();
    let auth = state.storage.load_auth();
    state.client.set_auth(auth.clone()).await;
    state.client.set_img_shunt(settings.app_img_shunt).await;
    state.update_concurrency(settings.image_concurrency).await;

    let mut routes = state.client.cached_routes().await;
    let mut shunts = Vec::new();

    if !settings.active_host.is_empty() && !settings.img_host.is_empty() {
        // Fast warm startup: apply persisted route immediately and refresh routes/mirrors in background!
        state
            .client
            .set_active_host(settings.active_host.clone(), Some(settings.img_host.clone()))
            .await;
        let bg = state.inner().clone();
        tauri::async_runtime::spawn(async move {
            let _ = bg.client.discover_and_probe(false).await;
            if let Ok(sd) = bg.client.get_setting().await {
                if !sd.img_host.is_empty() {
                    let mut s = bg.storage.load_settings();
                    s.img_host = sd.img_host;
                    let _ = bg.storage.save_settings(&s);
                }
            }
        });
    } else {
        // First cold launch: concurrently race host discovery & probe routes
        let cfg = state.client.discover_and_probe(false).await;
        routes = cfg.routes;
        settings.active_host = state.client.active_host().await;
        settings.img_host = state.client.img_host().await;
        let _ = state.storage.save_settings(&settings);
        if let Ok(setting_data) = state.client.get_setting().await {
            if !setting_data.img_host.is_empty() {
                settings.img_host = setting_data.img_host;
                let _ = state.storage.save_settings(&settings);
            }
            shunts = setting_data.app_shunts;
        }
    }

    Ok(BootstrapPayload {
        settings,
        auth,
        bookmarks: state.storage.load_bookmarks(),
        history: state.storage.load_history(),
        downloads: state.downloader.list().await,
        search_history: state.storage.load_search_history(),
        routes,
        shunts,
        effective_proxy: state.client.effective_proxy().await,
        cdn_status: state.client.cdn_pool().status_snapshot(),
    })
}

#[tauri::command]
pub async fn discover_routes(
    state: State<'_, AppState>,
    test_image: bool,
) -> Result<HostConfig, String> {
    let cfg = state.client.discover_and_probe(test_image).await;
    let mut settings = state.storage.load_settings();
    settings.active_host = state.client.active_host().await;
    settings.img_host = state.client.img_host().await;
    let _ = state.storage.save_settings(&settings);
    Ok(cfg)
}

#[tauri::command]
pub async fn select_route(
    state: State<'_, AppState>,
    host: String,
    img_host: Option<String>,
) -> Result<SettingData, String> {
    state.client.set_active_host(host.clone(), img_host).await;
    let setting = state
        .client
        .get_setting()
        .await
        .map_err(|e| e.to_string())?;
    let mut s = state.storage.load_settings();
    s.active_host = host;
    if !setting.img_host.is_empty() {
        s.img_host = setting.img_host.clone();
    }
    let _ = state.storage.save_settings(&s);
    Ok(setting)
}

#[tauri::command]
pub async fn get_setting(state: State<'_, AppState>) -> Result<SettingData, String> {
    state.client.get_setting().await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn save_settings(
    state: State<'_, AppState>,
    settings: AppSettings,
) -> Result<(), String> {
    state.update_concurrency(settings.image_concurrency).await;
    state
        .storage
        .save_settings(&settings)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn set_proxy(state: State<'_, AppState>, proxy_url: String) -> Result<(), String> {
    let mode = if proxy_url.trim().is_empty() {
        "auto"
    } else {
        "manual"
    };
    set_proxy_config(state, mode.to_string(), proxy_url).await?;
    Ok(())
}

#[tauri::command]
pub async fn set_proxy_config(
    state: State<'_, AppState>,
    proxy_mode: String,
    proxy_url: String,
) -> Result<Option<String>, String> {
    let effective = state
        .client
        .set_proxy_config(&proxy_mode, &proxy_url)
        .await
        .map_err(|e| e.to_string())?;
    let mut s = state.storage.load_settings();
    s.proxy_mode = proxy_mode;
    s.proxy_url = proxy_url.trim().to_string();
    state.storage.save_settings(&s).map_err(|e| e.to_string())?;
    Ok(effective)
}

#[tauri::command]
pub async fn set_concurrency(state: State<'_, AppState>, concurrency: u32) -> Result<u32, String> {
    let clamped = concurrency.clamp(4, 16);
    state.update_concurrency(clamped).await;
    let mut s = state.storage.load_settings();
    s.image_concurrency = clamped;
    state.storage.save_settings(&s).map_err(|e| e.to_string())?;
    Ok(clamped)
}

#[tauri::command]
pub fn get_cdn_status(state: State<'_, AppState>) -> Vec<CdnMirrorStatus> {
    state.client.cdn_pool().status_snapshot()
}

#[tauri::command]
pub fn reset_cdn_health(state: State<'_, AppState>) -> Vec<CdnMirrorStatus> {
    state.client.cdn_pool().reset_health();
    state.client.cdn_pool().status_snapshot()
}

#[tauri::command]
pub async fn prefetch_chapter_window(
    state: State<'_, AppState>,
    aid: String,
    scramble_id: u64,
    pages: Vec<ChapterPage>,
    current_page: u64,
) -> Result<(), String> {
    state.prefetch_chapter_window_bg(aid, scramble_id, pages, current_page);
    Ok(())
}

#[tauri::command]
pub async fn set_img_shunt(state: State<'_, AppState>, shunt: u64) -> Result<SettingData, String> {
    state.client.set_img_shunt(shunt).await;
    let setting = state
        .client
        .get_setting()
        .await
        .map_err(|e| e.to_string())?;
    let mut s = state.storage.load_settings();
    s.app_img_shunt = shunt;
    if !setting.img_host.is_empty() {
        s.img_host = setting.img_host.clone();
    }
    let _ = state.storage.save_settings(&s);
    Ok(setting)
}

#[tauri::command]
pub fn get_cache_size(state: State<'_, AppState>) -> u64 {
    state.storage.cache_size_bytes()
}

#[tauri::command]
pub fn clear_cache(state: State<'_, AppState>) -> Result<(), String> {
    state.mem_cache.clear();
    state
        .storage
        .clear_image_cache()
        .map_err(|e| e.to_string())
}

// --- Browse & Discovery (with automatic Rust background cover prefetch!) ---

fn prefetch_cards(state: &AppState, cards: &[ComicCard]) {
    let items: Vec<(String, u64)> = cards
        .iter()
        .take(24)
        .filter(|c| !c.id.is_empty())
        .map(|c| (c.id.clone(), c.update_at))
        .collect();
    state.prefetch_covers_bg(items);
}

#[tauri::command]
pub async fn get_promote(state: State<'_, AppState>) -> Result<Vec<PromoteSection>, String> {
    let sections = state.client.get_promote().await.map_err(|e| e.to_string())?;
    let mut items = Vec::new();
    for sec in &sections {
        for c in sec.content.iter().take(6) {
            if !c.id.is_empty() {
                items.push((c.id.clone(), c.update_at));
            }
        }
    }
    state.prefetch_covers_bg(items);
    Ok(sections)
}

#[tauri::command]
pub async fn get_promote_list(
    state: State<'_, AppState>,
    id: String,
    page: u32,
) -> Result<PromoteListData, String> {
    let data = state
        .client
        .get_promote_list(&id, page)
        .await
        .map_err(|e| e.to_string())?;
    prefetch_cards(&state, &data.list);
    Ok(data)
}

#[tauri::command]
pub async fn get_latest(
    state: State<'_, AppState>,
    page: u32,
) -> Result<Vec<ComicCard>, String> {
    let list = state
        .client
        .get_latest(page)
        .await
        .map_err(|e| e.to_string())?;
    prefetch_cards(&state, &list);
    Ok(list)
}

#[tauri::command]
pub async fn get_random_recommend(state: State<'_, AppState>) -> Result<Vec<ComicCard>, String> {
    let list = state
        .client
        .get_random_recommend()
        .await
        .map_err(|e| e.to_string())?;
    prefetch_cards(&state, &list);
    Ok(list)
}

#[tauri::command]
pub async fn get_categories(state: State<'_, AppState>) -> Result<CategoriesData, String> {
    state
        .client
        .get_categories()
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_category_filter(
    state: State<'_, AppState>,
    category_slug: String,
    order: String,
    page: u32,
) -> Result<ComicListPage, String> {
    let data = state
        .client
        .get_category_filter(&category_slug, &order, page)
        .await
        .map_err(|e| e.to_string())?;
    prefetch_cards(&state, &data.content);
    Ok(data)
}

#[tauri::command]
pub async fn get_week(state: State<'_, AppState>) -> Result<WeekData, String> {
    state.client.get_week().await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_week_filter(
    state: State<'_, AppState>,
    id: String,
    week_type: String,
    page: u32,
) -> Result<WeekFilterData, String> {
    let data = state
        .client
        .get_week_filter(&id, &week_type, page)
        .await
        .map_err(|e| e.to_string())?;
    prefetch_cards(&state, &data.list);
    Ok(data)
}

#[tauri::command]
pub async fn get_hot_tags(state: State<'_, AppState>) -> Result<Vec<String>, String> {
    state.client.get_hot_tags().await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn search(
    state: State<'_, AppState>,
    query: String,
    order: String,
    page: u32,
    main_tag: u32,
) -> Result<ComicListPage, String> {
    let _ = state.storage.push_search_history(&query);
    let data = state
        .client
        .search(&query, &order, page, main_tag)
        .await
        .map_err(|e| e.to_string())?;
    prefetch_cards(&state, &data.content);
    Ok(data)
}

// --- Detail & Chapter ---

#[tauri::command]
pub async fn get_album(state: State<'_, AppState>, id: String) -> Result<AlbumDetail, String> {
    let album = state.client.get_album(&id).await.map_err(|e| e.to_string())?;
    prefetch_cards(&state, &album.related_list);
    Ok(album)
}

#[tauri::command]
pub async fn get_chapter(
    state: State<'_, AppState>,
    id: String,
) -> Result<ChapterReadData, String> {
    let chapter = state
        .client
        .get_chapter(&id)
        .await
        .map_err(|e| e.to_string())?;
    // Immediately begin high-concurrency prefetch of the first 12 pages before WebView even renders <img>!
    if state.storage.load_settings().auto_preload {
        state.prefetch_chapter_window_bg(
            chapter.id.clone(),
            chapter.scramble_id,
            chapter.images.clone(),
            1,
        );
    }
    Ok(chapter)
}

#[tauri::command]
pub async fn like_comic(state: State<'_, AppState>, id: String) -> Result<ActionResult, String> {
    state
        .client
        .like_comic(&id)
        .await
        .map_err(|e| e.to_string())
}

// --- Comments ---

#[tauri::command]
pub async fn get_comments(
    state: State<'_, AppState>,
    aid: String,
    page: u32,
    mode: String,
) -> Result<CommentListData, String> {
    state
        .client
        .get_comments(&aid, page, &mode)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn post_comment(
    state: State<'_, AppState>,
    aid: String,
    comment: String,
    reply_cid: Option<String>,
) -> Result<ActionResult, String> {
    state
        .client
        .post_comment(&aid, &comment, reply_cid.as_deref())
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn vote_comment(
    state: State<'_, AppState>,
    cid: String,
) -> Result<ActionResult, String> {
    state
        .client
        .vote_comment(&cid)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn delete_comment(
    state: State<'_, AppState>,
    cid: String,
) -> Result<ActionResult, String> {
    state
        .client
        .delete_comment(&cid)
        .await
        .map_err(|e| e.to_string())
}

// --- Auth & Cloud Library ---

#[tauri::command]
pub async fn login(
    state: State<'_, AppState>,
    username: String,
    password: String,
) -> Result<MemberInfo, String> {
    let info = state
        .client
        .login(&username, &password)
        .await
        .map_err(|e| e.to_string())?;
    let _ = state.storage.save_auth(Some(&info));
    Ok(info)
}

#[tauri::command]
pub async fn logout(state: State<'_, AppState>) -> Result<(), String> {
    let _ = state.client.logout().await;
    state.storage.save_auth(None).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_favorites(
    state: State<'_, AppState>,
    page: u32,
    folder_id: String,
    order: String,
) -> Result<FavoriteListData, String> {
    let data = state
        .client
        .get_favorites(page, &folder_id, &order)
        .await
        .map_err(|e| e.to_string())?;
    prefetch_cards(&state, &data.list);
    Ok(data)
}

#[tauri::command]
pub async fn toggle_favorite(
    state: State<'_, AppState>,
    aid: String,
) -> Result<ActionResult, String> {
    state
        .client
        .toggle_favorite(&aid)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn manage_favorite_folder(
    state: State<'_, AppState>,
    op: String,
    folder_id: String,
    folder_name: String,
    aid: Option<String>,
) -> Result<ActionResult, String> {
    state
        .client
        .manage_favorite_folder(&op, &folder_id, &folder_name, aid.as_deref())
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_watch_list(
    state: State<'_, AppState>,
    page: u32,
) -> Result<WatchListData, String> {
    let data = state
        .client
        .get_watch_list(page)
        .await
        .map_err(|e| e.to_string())?;
    prefetch_cards(&state, &data.list);
    Ok(data)
}

#[tauri::command]
pub async fn update_watch_list(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state
        .client
        .update_watch_list(&id)
        .await
        .map_err(|e| e.to_string())
}

// --- Local Library & Offline Downloads ---

#[tauri::command]
pub fn get_history(state: State<'_, AppState>) -> Vec<LocalHistoryItem> {
    state.storage.load_history()
}

#[tauri::command]
pub fn save_history(
    state: State<'_, AppState>,
    item: LocalHistoryItem,
) -> Result<Vec<LocalHistoryItem>, String> {
    state
        .storage
        .upsert_history(item)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn remove_history(
    state: State<'_, AppState>,
    album_id: String,
) -> Result<Vec<LocalHistoryItem>, String> {
    state
        .storage
        .remove_history(&album_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn clear_history(state: State<'_, AppState>) -> Result<(), String> {
    state.storage.clear_history().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_bookmarks(state: State<'_, AppState>) -> Vec<LocalBookmark> {
    state.storage.load_bookmarks()
}

#[tauri::command]
pub fn toggle_bookmark(
    state: State<'_, AppState>,
    album_id: String,
    title: String,
    author: String,
    folder: String,
) -> Result<(bool, Vec<LocalBookmark>), String> {
    state
        .storage
        .toggle_bookmark(&album_id, &title, &author, &folder)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_search_history(state: State<'_, AppState>) -> Vec<String> {
    state.storage.load_search_history()
}

#[tauri::command]
pub fn clear_search_history(state: State<'_, AppState>) -> Result<(), String> {
    state
        .storage
        .clear_search_history()
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn list_downloads(state: State<'_, AppState>) -> Result<Vec<DownloadedChapter>, String> {
    Ok(state.downloader.list().await)
}

#[tauri::command]
pub async fn enqueue_download(
    state: State<'_, AppState>,
    album_id: String,
    chapter_id: String,
    album_title: String,
    chapter_title: String,
    author: String,
) -> Result<DownloadedChapter, String> {
    state
        .downloader
        .enqueue_chapter(album_id, chapter_id, album_title, chapter_title, author)
        .await
}

#[tauri::command]
pub async fn delete_download(
    state: State<'_, AppState>,
    album_id: String,
    chapter_id: String,
) -> Result<Vec<DownloadedChapter>, String> {
    state.downloader.delete(&album_id, &chapter_id).await
}
