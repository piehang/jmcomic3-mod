//! Tauri v2 entry point shared by Windows Desktop and Android Mobile.

mod commands;
mod state;

use state::AppState;
use tauri::{http::Response, Manager};
use tokio::fs;

fn is_safe_segment(s: &str) -> bool {
    !s.is_empty() && !s.contains("..") && !s.contains('/') && !s.contains('\\')
}

async fn handle_jmimg_request(app_state: AppState, uri: String) -> Response<Vec<u8>> {
    let parsed = match url::Url::parse(&uri) {
        Ok(u) => u,
        Err(_) => {
            return err_response(400, "bad uri");
        }
    };

    let segs: Vec<&str> = parsed
        .path_segments()
        .map(|it| it.filter(|s| !s.is_empty()).collect())
        .unwrap_or_default();

    let query_map: std::collections::HashMap<String, String> = parsed
        .query_pairs()
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();

    // 1. /cover/{album_id}?v={update_at}
    if segs.first().copied() == Some("cover") && segs.len() >= 2 {
        let album_id = segs[1];
        if !is_safe_segment(album_id) {
            return err_response(400, "invalid album id");
        }
        let upd: u64 = query_map
            .get("v")
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        return match app_state.get_or_fetch_cover(album_id, upd).await {
            Ok(img) => img_response(img.bytes.as_ref().clone(), img.mime),
            Err(e) => err_response(502, &e),
        };
    }

    // 2. /page/{aid}/{scramble_id}/{page}?url={raw_url}
    if segs.first().copied() == Some("page") && segs.len() >= 4 {
        let aid_str = segs[1];
        let scramble_str = segs[2];
        let page_str = segs[3];
        if !is_safe_segment(aid_str) || !is_safe_segment(page_str) {
            return err_response(400, "invalid page path");
        }
        let aid: u64 = aid_str.parse().unwrap_or(0);
        let scramble_id: u64 = scramble_str.parse().unwrap_or(220_980);
        let raw_url = match query_map.get("url") {
            Some(u) if !u.is_empty() => u.clone(),
            _ => return err_response(400, "missing url"),
        };

        return match app_state
            .get_or_fetch_page(aid_str, aid, scramble_id, page_str, &raw_url)
            .await
        {
            Ok(img) => img_response(img.bytes.as_ref().clone(), img.mime),
            Err(e) => err_response(502, &e),
        };
    }

    // 3. /offline/{album_id}/{chapter_id}/{filename}
    if segs.first().copied() == Some("offline") && segs.len() >= 4 {
        let album_id = segs[1];
        let chapter_id = segs[2];
        let filename = segs[3];
        if !is_safe_segment(album_id) || !is_safe_segment(chapter_id) || !is_safe_segment(filename)
        {
            return err_response(400, "invalid offline path");
        }
        let path = app_state
            .storage
            .chapter_download_dir(album_id, chapter_id)
            .join(filename);
        return match fs::read(&path).await {
            Ok(bytes) => {
                let mime = jm_core::scramble::guess_mime(&bytes, filename);
                img_response(bytes, mime)
            }
            Err(_) => err_response(404, "offline page missing"),
        };
    }

    err_response(404, "unknown jmimg path")
}

fn img_response(bytes: Vec<u8>, mime: &str) -> Response<Vec<u8>> {
    let len = bytes.len().to_string();
    Response::builder()
        .status(200)
        .header("Content-Type", mime)
        .header("Content-Length", len)
        .header("Access-Control-Allow-Origin", "*")
        .header("Cache-Control", "public, max-age=604800")
        .body(bytes)
        .unwrap_or_default()
}

fn err_response(status: u16, msg: &str) -> Response<Vec<u8>> {
    Response::builder()
        .status(status)
        .header("Content-Type", "text/plain; charset=utf-8")
        .header("Access-Control-Allow-Origin", "*")
        .header("Cache-Control", "no-store")
        .body(msg.as_bytes().to_vec())
        .unwrap_or_default()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let data_dir = app
                .path()
                .app_data_dir()
                .map_err(|e| format!("failed to resolve app_data_dir: {e}"))?;
            let state = AppState::init(data_dir)?;
            app.manage(state);
            Ok(())
        })
        .register_asynchronous_uri_scheme_protocol("jmimg", |ctx, request, responder| {
            let app_state = ctx.app_handle().state::<AppState>().inner().clone();
            let uri = request.uri().to_string();
            tauri::async_runtime::spawn(async move {
                let resp = handle_jmimg_request(app_state, uri).await;
                responder.respond(resp);
            });
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_img_origin,
            commands::bootstrap,
            commands::discover_routes,
            commands::select_route,
            commands::get_setting,
            commands::save_settings,
            commands::set_proxy,
            commands::set_proxy_config,
            commands::set_concurrency,
            commands::get_cdn_status,
            commands::reset_cdn_health,
            commands::prefetch_chapter_window,
            commands::set_img_shunt,
            commands::get_cache_size,
            commands::clear_cache,
            commands::get_promote,
            commands::get_promote_list,
            commands::get_latest,
            commands::get_random_recommend,
            commands::get_categories,
            commands::get_category_filter,
            commands::get_week,
            commands::get_week_filter,
            commands::get_hot_tags,
            commands::search,
            commands::get_album,
            commands::get_chapter,
            commands::like_comic,
            commands::get_comments,
            commands::post_comment,
            commands::vote_comment,
            commands::delete_comment,
            commands::login,
            commands::logout,
            commands::get_favorites,
            commands::toggle_favorite,
            commands::manage_favorite_folder,
            commands::get_watch_list,
            commands::update_watch_list,
            commands::get_history,
            commands::save_history,
            commands::remove_history,
            commands::clear_history,
            commands::get_bookmarks,
            commands::toggle_bookmark,
            commands::get_search_history,
            commands::clear_search_history,
            commands::list_downloads,
            commands::enqueue_download,
            commands::delete_download,
        ])
        .run(tauri::generate_context!())
        .expect("error while running 天堂 (jmcomic3-rs)");
}
