//! Async HTTP API client for JMComic3 v2.1.12 with multi-route failover,
//! multi-CDN image mirror load balancing, hedged request racing, and auto proxy support.

use crate::crypto::{build_auth_headers, decrypt_api_data, CryptoError};
use crate::host::{discover_hosts, probe_routes};
use crate::image_pool::CdnMirrorPool;
use crate::models::*;
use crate::proxy::{detect_system_proxy, normalize_proxy};
use crate::scramble::{unscramble_image_bytes, DEFAULT_SCRAMBLE_ID};
use chrono::Utc;
use reqwest::{multipart, Client, Proxy};
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use thiserror::Error;
use tokio::sync::RwLock;

const DEFAULT_UA: &str = "Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Mobile Safari/537.36";
const IMG_ACCEPT: &str = "image/avif,image/webp,image/apng,image/*,*/*;q=0.8";
const HEDGE_DELAY_MS: u64 = 2200;
const IMG_ATTEMPT_TIMEOUT_SECS: u64 = 9;

#[derive(Debug, Error)]
pub enum ApiError {
    #[error("network request failed: {0}")]
    Http(#[from] reqwest::Error),
    #[error("crypto/decryption error: {0}")]
    Crypto(#[from] CryptoError),
    #[error("server returned code {code}: {message}")]
    Server { code: i64, message: String },
    #[error("response parse error: {0}")]
    Parse(String),
    #[error("no active API route configured")]
    NoActiveRoute,
    #[error("image unscramble error: {0}")]
    Scramble(#[from] crate::scramble::ScrambleError),
}

#[derive(Debug, Clone, Default)]
struct ClientInner {
    http: Client,
    active_host: String,
    img_host: String,
    app_img_shunt: u64,
    routes: Vec<HostRoute>,
    auth: Option<MemberInfo>,
    proxy_mode: String,
    proxy_url: String,
    effective_proxy: Option<String>,
}

#[derive(Debug, Clone)]
pub struct JmClient {
    inner: Arc<RwLock<ClientInner>>,
    cdn_pool: CdnMirrorPool,
    unscramble_sem: Arc<tokio::sync::Semaphore>,
}

impl JmClient {
    pub fn new(proxy_url: Option<&str>) -> Result<Self, ApiError> {
        let mode = match proxy_url {
            Some(p) if !p.trim().is_empty() => "manual",
            _ => "auto",
        };
        Self::with_proxy_config(mode, proxy_url.unwrap_or(""))
    }

    pub fn with_proxy_config(proxy_mode: &str, proxy_url: &str) -> Result<Self, ApiError> {
        let (mode_norm, effective) = resolve_proxy_setting(proxy_mode, proxy_url);
        let http = build_http_client(effective.as_deref())?;
        #[cfg(any(target_os = "android", target_os = "ios"))]
        let cpu_permits = 2;
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        let cpu_permits = 4;
        Ok(Self {
            inner: Arc::new(RwLock::new(ClientInner {
                http,
                active_host: String::new(),
                img_host: String::new(),
                app_img_shunt: 1,
                routes: Vec::new(),
                auth: None,
                proxy_mode: mode_norm,
                proxy_url: proxy_url.trim().to_string(),
                effective_proxy: effective,
            })),
            cdn_pool: CdnMirrorPool::new(),
            unscramble_sem: Arc::new(tokio::sync::Semaphore::new(cpu_permits)),
        })
    }

    pub fn cdn_pool(&self) -> &CdnMirrorPool {
        &self.cdn_pool
    }

    pub async fn set_proxy_config(&self, proxy_mode: &str, proxy_url: &str) -> Result<Option<String>, ApiError> {
        let (mode_norm, effective) = resolve_proxy_setting(proxy_mode, proxy_url);
        let http = build_http_client(effective.as_deref())?;
        let mut guard = self.inner.write().await;
        guard.http = http;
        guard.proxy_mode = mode_norm;
        guard.proxy_url = proxy_url.trim().to_string();
        guard.effective_proxy = effective.clone();
        self.cdn_pool.reset_health();
        Ok(effective)
    }

    pub async fn set_proxy(&self, proxy_url: &str) -> Result<(), ApiError> {
        let mode = if proxy_url.trim().is_empty() {
            "auto"
        } else {
            "manual"
        };
        self.set_proxy_config(mode, proxy_url).await?;
        Ok(())
    }

    pub async fn effective_proxy(&self) -> Option<String> {
        self.inner.read().await.effective_proxy.clone()
    }

    pub async fn set_auth(&self, auth: Option<MemberInfo>) {
        self.inner.write().await.auth = auth;
    }

    pub async fn get_auth(&self) -> Option<MemberInfo> {
        self.inner.read().await.auth.clone()
    }

    pub async fn set_active_host(&self, host: String, img_host: Option<String>) {
        let mut guard = self.inner.write().await;
        guard.active_host = host;
        if let Some(ih) = img_host {
            if !ih.is_empty() {
                self.cdn_pool.register_origin(&ih);
                guard.img_host = ih;
            }
        }
    }

    pub async fn set_img_shunt(&self, shunt: u64) {
        self.inner.write().await.app_img_shunt = shunt;
    }

    pub async fn active_host(&self) -> String {
        self.inner.read().await.active_host.clone()
    }

    pub async fn img_host(&self) -> String {
        let ih = self.inner.read().await.img_host.clone();
        if !ih.is_empty() {
            return ih;
        }
        crate::image_pool::DEFAULT_CDN_MIRRORS[0].to_string()
    }

    pub async fn cached_routes(&self) -> Vec<HostRoute> {
        self.inner.read().await.routes.clone()
    }

    /// Discovers routes concurrently, probes them in parallel, registers every discovered
    /// `img_host` mirror into the CDN pool, and selects the fastest reachable route if needed.
    pub async fn discover_and_probe(&self, test_image: bool) -> HostConfig {
        let http = self.inner.read().await.http.clone();
        let mut cfg = discover_hosts(&http).await;
        cfg.routes = probe_routes(&http, cfg.routes, test_image).await;

        for r in &cfg.routes {
            if let Some(ref ih) = r.img_host {
                self.cdn_pool.register_origin(ih);
                if let Some(ms) = r.image_latency_ms {
                    self.cdn_pool.record_success(ih, ms);
                }
            }
        }

        let mut guard = self.inner.write().await;
        guard.routes = cfg.routes.clone();
        let current_ok = cfg
            .routes
            .iter()
            .any(|r| r.host == guard.active_host && r.ok);
        if !current_ok {
            if let Some(best) = cfg.routes.iter().find(|r| r.ok).or(cfg.routes.first()) {
                guard.active_host = best.host.clone();
                if let Some(ref ih) = best.img_host {
                    guard.img_host = ih.clone();
                }
            }
        }
        cfg
    }

    pub fn cover_url_for(&self, img_host: &str, album_id: &str, update_at: u64) -> String {
        let base = img_host.trim_end_matches('/');
        if update_at > 0 {
            format!("{base}/media/albums/{album_id}_3x4.jpg?v={update_at}")
        } else {
            format!("{base}/media/albums/{album_id}_3x4.jpg")
        }
    }

    async fn candidate_api_hosts(&self) -> Vec<String> {
        let g = self.inner.read().await;
        let mut hosts = Vec::new();
        if !g.active_host.is_empty() {
            hosts.push(g.active_host.clone());
        }
        for r in &g.routes {
            if r.ok && !hosts.contains(&r.host) {
                hosts.push(r.host.clone());
            }
        }
        for r in &g.routes {
            if !hosts.contains(&r.host) {
                hosts.push(r.host.clone());
            }
        }
        hosts
    }

    async fn get_json<T: DeserializeOwned>(
        &self,
        endpoint: &str,
        params: &[(&str, String)],
    ) -> Result<T, ApiError> {
        let val = self.get_raw(endpoint, params).await?;
        serde_json::from_value::<T>(val).map_err(|e| ApiError::Parse(format!("{endpoint}: {e}")))
    }

    async fn get_raw(
        &self,
        endpoint: &str,
        params: &[(&str, String)],
    ) -> Result<Value, ApiError> {
        let (http, auth) = {
            let g = self.inner.read().await;
            (g.http.clone(), g.auth.clone())
        };
        let hosts = self.candidate_api_hosts().await;
        if hosts.is_empty() {
            return Err(ApiError::NoActiveRoute);
        }

        let mut last_err: Option<ApiError> = None;
        for (attempt, host) in hosts.iter().take(3).enumerate() {
            let ts = Utc::now().timestamp();
            let headers = build_auth_headers(ts);
            let mut url = format!("https://{host}/{endpoint}");
            let mut qp: Vec<(&str, String)> = params
                .iter()
                .filter(|(_, v)| !v.is_empty())
                .cloned()
                .collect();
            if !qp.iter().any(|(k, _)| *k == "lang") {
                qp.push(("lang", "CN".to_string()));
            }
            if !qp.is_empty() {
                let encoded = url::form_urlencoded::Serializer::new(String::new())
                    .extend_pairs(qp.iter().map(|(k, v)| (*k, v.as_str())))
                    .finish();
                url.push('?');
                url.push_str(&encoded);
            }

            let mut req = http
                .get(&url)
                .header("Tokenparam", &headers.tokenparam)
                .header("Token", &headers.token);
            if let Some(ref m) = auth {
                if !m.jwttoken.is_empty() {
                    req = req.header("Authorization", format!("Bearer {}", m.jwttoken));
                }
                if !m.s.is_empty() {
                    req = req.header("Cookie", format!("AVS={}", m.s));
                }
            }

            match req.timeout(Duration::from_secs(9)).send().await {
                Ok(resp) => {
                    let status = resp.status();
                    if !status.is_success() && status.as_u16() != 401 && status.as_u16() != 400 {
                        last_err = Some(ApiError::Server {
                            code: status.as_u16() as i64,
                            message: format!("HTTP {status}"),
                        });
                        continue;
                    }
                    let json: Value = match resp.json().await {
                        Ok(j) => j,
                        Err(e) => {
                            last_err = Some(ApiError::Http(e));
                            continue;
                        }
                    };
                    let val = unwrap_api_envelope(json, ts, endpoint)?;
                    // Promote working failover host to active_host
                    if attempt > 0 {
                        self.inner.write().await.active_host = host.clone();
                    }
                    return Ok(val);
                }
                Err(e) => {
                    last_err = Some(ApiError::Http(e));
                }
            }
        }
        Err(last_err.unwrap_or(ApiError::NoActiveRoute))
    }

    async fn post_form_raw(
        &self,
        endpoint: &str,
        fields: HashMap<String, String>,
    ) -> Result<Value, ApiError> {
        let (http, host, auth) = {
            let g = self.inner.read().await;
            if g.active_host.is_empty() {
                return Err(ApiError::NoActiveRoute);
            }
            (g.http.clone(), g.active_host.clone(), g.auth.clone())
        };

        let ts = Utc::now().timestamp();
        let headers = build_auth_headers(ts);
        let url = format!("https://{host}/{endpoint}");

        let mut form = multipart::Form::new();
        for (k, v) in fields {
            form = form.text(k, v);
        }

        let mut req = http
            .post(&url)
            .header("Tokenparam", &headers.tokenparam)
            .header("Token", &headers.token)
            .multipart(form);

        if let Some(ref m) = auth {
            if !m.jwttoken.is_empty() {
                req = req.header("Authorization", format!("Bearer {}", m.jwttoken));
            }
            if !m.s.is_empty() {
                req = req.header("Cookie", format!("AVS={}", m.s));
            }
        }

        let resp = req.timeout(Duration::from_secs(12)).send().await?;
        let json: Value = resp.json().await?;
        unwrap_api_envelope(json, ts, endpoint)
    }

    // --- Public Comic API Endpoints ---

    pub async fn get_setting(&self) -> Result<SettingData, ApiError> {
        let shunt = self.inner.read().await.app_img_shunt;
        let ts = Utc::now().timestamp().to_string();
        let data: SettingData = self
            .get_json(
                "setting",
                &[
                    ("app_img_shunt", shunt.to_string()),
                    ("lang", "CN".to_string()),
                    ("t", ts),
                ],
            )
            .await?;
        if !data.img_host.is_empty() {
            self.cdn_pool.register_origin(&data.img_host);
            self.inner.write().await.img_host = data.img_host.clone();
        }
        Ok(data)
    }

    pub async fn get_promote(&self) -> Result<Vec<PromoteSection>, ApiError> {
        self.get_json("promote", &[]).await
    }

    pub async fn get_promote_list(&self, id: &str, page: u32) -> Result<PromoteListData, ApiError> {
        self.get_json(
            "promote_list",
            &[("id", id.to_string()), ("page", page.to_string())],
        )
        .await
    }

    pub async fn get_latest(&self, page: u32) -> Result<Vec<ComicCard>, ApiError> {
        self.get_json("latest", &[("page", page.to_string())]).await
    }

    pub async fn get_random_recommend(&self) -> Result<Vec<ComicCard>, ApiError> {
        let val = self.get_raw("random_recommend", &[]).await?;
        if let Ok(list) = serde_json::from_value::<Vec<ComicCard>>(val.clone()) {
            return Ok(list);
        }
        if let Some(arr) = val.get("content").or_else(|| val.get("list")) {
            if let Ok(list) = serde_json::from_value::<Vec<ComicCard>>(arr.clone()) {
                return Ok(list);
            }
        }
        Ok(Vec::new())
    }

    pub async fn get_categories(&self) -> Result<CategoriesData, ApiError> {
        self.get_json("categories", &[]).await
    }

    pub async fn get_category_filter(
        &self,
        category_slug: &str,
        order: &str,
        page: u32,
    ) -> Result<ComicListPage, ApiError> {
        let slug = if category_slug.is_empty() {
            "0"
        } else {
            category_slug
        };
        let ord = if order.is_empty() { "mr" } else { order };
        self.get_json(
            "categories/filter",
            &[
                ("page", page.to_string()),
                ("o", ord.to_string()),
                ("c", slug.to_string()),
            ],
        )
        .await
    }

    pub async fn get_week(&self) -> Result<WeekData, ApiError> {
        self.get_json("week", &[]).await
    }

    pub async fn get_week_filter(
        &self,
        id: &str,
        week_type: &str,
        page: u32,
    ) -> Result<WeekFilterData, ApiError> {
        self.get_json(
            "week/filter",
            &[
                ("id", id.to_string()),
                ("type", week_type.to_string()),
                ("page", page.to_string()),
            ],
        )
        .await
    }

    pub async fn get_hot_tags(&self) -> Result<Vec<String>, ApiError> {
        self.get_json("hot_tags", &[]).await
    }

    pub async fn search(
        &self,
        query: &str,
        order: &str,
        page: u32,
        main_tag: u32,
    ) -> Result<ComicListPage, ApiError> {
        let ord = if order.is_empty() { "mr" } else { order };
        self.get_json(
            "search",
            &[
                ("search_query", query.to_string()),
                ("o", ord.to_string()),
                ("page", page.to_string()),
                ("main_tag", main_tag.to_string()),
            ],
        )
        .await
    }

    pub async fn get_album(&self, id: &str) -> Result<AlbumDetail, ApiError> {
        self.get_json("album", &[("id", id.to_string())]).await
    }

    pub async fn get_chapter(&self, id: &str) -> Result<ChapterReadData, ApiError> {
        let res = self
            .get_json::<ChapterReadData>("comic_read", &[("id", id.to_string())])
            .await;
        if let Ok(mut ch) = res {
            if ch.scramble_id == 0 {
                ch.scramble_id = DEFAULT_SCRAMBLE_ID;
            }
            if let Some(first) = ch.images.first() {
                self.cdn_pool.register_origin(&first.image);
            }
            if !ch.images.is_empty() {
                return Ok(ch);
            }
        }
        let val = self.get_raw("chapter", &[("id", id.to_string())]).await?;
        let img_host = self.img_host().await;
        let base = img_host.trim_end_matches('/');
        let names = val
            .get("images")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let pages: Vec<ChapterPage> = names
            .into_iter()
            .enumerate()
            .filter_map(|(i, v)| {
                let fname = v.as_str()?;
                Some(ChapterPage {
                    page: (i + 1) as u64,
                    image: format!("{base}/media/photos/{id}/{fname}"),
                })
            })
            .collect();
        Ok(ChapterReadData {
            id: id.to_string(),
            scramble_id: DEFAULT_SCRAMBLE_ID,
            name: val
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            total_page: pages.len() as u64,
            images: pages,
            addtime: val
                .get("addtime")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            series_id: val
                .get("series_id")
                .and_then(Value::as_str)
                .unwrap_or("0")
                .to_string(),
            is_favorite: val
                .get("is_favorite")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            liked: val.get("liked").and_then(Value::as_bool).unwrap_or(false),
        })
    }

    pub async fn get_comments(
        &self,
        aid: &str,
        page: u32,
        mode: &str,
    ) -> Result<CommentListData, ApiError> {
        let m = if mode.is_empty() { "manhua" } else { mode };
        self.get_json(
            "forum",
            &[
                ("mode", m.to_string()),
                ("aid", aid.to_string()),
                ("page", page.to_string()),
            ],
        )
        .await
    }

    pub async fn post_comment(
        &self,
        aid: &str,
        comment: &str,
        reply_cid: Option<&str>,
    ) -> Result<ActionResult, ApiError> {
        let mut fields = HashMap::new();
        fields.insert("aid".to_string(), aid.to_string());
        fields.insert("comment".to_string(), comment.to_string());
        if let Some(cid) = reply_cid {
            if !cid.is_empty() {
                fields.insert("comment_id".to_string(), cid.to_string());
            }
        }
        let val = self.post_form_raw("comment", fields).await?;
        Ok(serde_json::from_value(val).unwrap_or_default())
    }

    pub async fn vote_comment(&self, cid: &str) -> Result<ActionResult, ApiError> {
        let mut fields = HashMap::new();
        fields.insert("c_id".to_string(), cid.to_string());
        let val = self.post_form_raw("comment_vote", fields).await?;
        Ok(serde_json::from_value(val).unwrap_or_default())
    }

    pub async fn delete_comment(&self, cid: &str) -> Result<ActionResult, ApiError> {
        let mut fields = HashMap::new();
        fields.insert("cid".to_string(), cid.to_string());
        let val = self.post_form_raw("comment_delete", fields).await?;
        Ok(serde_json::from_value(val).unwrap_or_default())
    }

    pub async fn login(&self, username: &str, password: &str) -> Result<MemberInfo, ApiError> {
        let mut fields = HashMap::new();
        fields.insert("username".to_string(), username.to_string());
        fields.insert("password".to_string(), password.to_string());
        let val = self.post_form_raw("login", fields).await?;
        let info: MemberInfo =
            serde_json::from_value(val).map_err(|e| ApiError::Parse(format!("login: {e}")))?;
        self.set_auth(Some(info.clone())).await;
        Ok(info)
    }

    pub async fn logout(&self) -> Result<(), ApiError> {
        let _ = self.post_form_raw("logout", HashMap::new()).await;
        self.set_auth(None).await;
        Ok(())
    }

    pub async fn get_favorites(
        &self,
        page: u32,
        folder_id: &str,
        order: &str,
    ) -> Result<FavoriteListData, ApiError> {
        let ord = if order.is_empty() { "mr" } else { order };
        self.get_json(
            "favorite",
            &[
                ("page", page.to_string()),
                ("folder_id", folder_id.to_string()),
                ("o", ord.to_string()),
            ],
        )
        .await
    }

    pub async fn toggle_favorite(&self, aid: &str) -> Result<ActionResult, ApiError> {
        let mut fields = HashMap::new();
        fields.insert("aid".to_string(), aid.to_string());
        let val = self.post_form_raw("favorite", fields).await?;
        Ok(serde_json::from_value(val).unwrap_or_default())
    }

    pub async fn manage_favorite_folder(
        &self,
        op: &str,
        folder_id: &str,
        folder_name: &str,
        aid: Option<&str>,
    ) -> Result<ActionResult, ApiError> {
        let mut fields = HashMap::new();
        fields.insert("type".to_string(), op.to_string());
        if !folder_id.is_empty() {
            fields.insert("folder_id".to_string(), folder_id.to_string());
        }
        if !folder_name.is_empty() {
            fields.insert("folder_name".to_string(), folder_name.to_string());
        }
        if let Some(a) = aid {
            if !a.is_empty() {
                fields.insert("aid".to_string(), a.to_string());
            }
        }
        let val = self.post_form_raw("favorite_folder", fields).await?;
        Ok(serde_json::from_value(val).unwrap_or_default())
    }

    pub async fn like_comic(&self, id: &str) -> Result<ActionResult, ApiError> {
        let mut fields = HashMap::new();
        fields.insert("id".to_string(), id.to_string());
        let val = self.post_form_raw("like", fields).await?;
        Ok(serde_json::from_value(val).unwrap_or_default())
    }

    pub async fn get_watch_list(&self, page: u32) -> Result<WatchListData, ApiError> {
        self.get_json("watch_list", &[("page", page.to_string())])
            .await
    }

    pub async fn update_watch_list(&self, id: &str) -> Result<(), ApiError> {
        let mut fields = HashMap::new();
        fields.insert("id".to_string(), id.to_string());
        let _ = self.post_form_raw("watch_list", fields).await?;
        Ok(())
    }

    /// Fetches image bytes with multi-CDN mirror failover.
    ///
    /// When `hedged` is `true`, if the primary CDN does not finish within `HEDGE_DELAY_MS` (2.2s),
    /// a racing backup request is launched concurrently on the second healthiest mirror and whichever
    /// completes first wins — drastically cutting tail latency and stalled loads.
    pub async fn fetch_image_bytes_smart(
        &self,
        url: &str,
        hedged: bool,
    ) -> Result<(Vec<u8>, &'static str), ApiError> {
        let http = self.inner.read().await.http.clone();
        let candidates = self.cdn_pool.candidate_urls(url, 4);

        if hedged && candidates.len() >= 2 {
            let u1 = candidates[0].clone();
            let u2 = candidates[1].clone();
            let f1 = fetch_single_image(&http, &self.cdn_pool, u1);
            tokio::pin!(f1);

            let res1 = tokio::select! {
                r = &mut f1 => Some(r),
                _ = tokio::time::sleep(Duration::from_millis(HEDGE_DELAY_MS)) => None,
            };

            if let Some(Ok(ok)) = res1 {
                return Ok(ok);
            }

            if res1.is_none() {
                // Primary is taking > 2.2s: race primary vs mirror #2!
                let f2 = fetch_single_image(&http, &self.cdn_pool, u2);
                tokio::pin!(f2);
                tokio::select! {
                    r1 = &mut f1 => {
                        if let Ok(ok) = r1 { return Ok(ok); }
                        if let Ok(ok) = f2.await { return Ok(ok); }
                    }
                    r2 = &mut f2 => {
                        if let Ok(ok) = r2 { return Ok(ok); }
                        if let Ok(ok) = f1.await { return Ok(ok); }
                    }
                }
            } else if let Ok(ok) = fetch_single_image(&http, &self.cdn_pool, u2).await {
                return Ok(ok);
            }

            // Failover to remaining mirrors (#3, #4)
            let mut last_err = None;
            for backup in candidates.into_iter().skip(2) {
                match fetch_single_image(&http, &self.cdn_pool, backup).await {
                    Ok(ok) => return Ok(ok),
                    Err(e) => last_err = Some(e),
                }
            }
            return Err(last_err.unwrap_or(ApiError::NoActiveRoute));
        }

        let mut last_err = None;
        for cand in candidates {
            match fetch_single_image(&http, &self.cdn_pool, cand).await {
                Ok(ok) => return Ok(ok),
                Err(e) => last_err = Some(e),
            }
        }
        Err(last_err.unwrap_or(ApiError::NoActiveRoute))
    }

    pub async fn fetch_image_bytes(&self, url: &str) -> Result<(Vec<u8>, &'static str), ApiError> {
        self.fetch_image_bytes_smart(url, false).await
    }

    /// Downloads a chapter page image (with hedged multi-CDN racing) and unscrambles it off-thread
    /// under a bounded CPU/RAM semaphore so peak memory stays low even at 10-16 network concurrency.
    pub async fn fetch_unscrambled_page(
        &self,
        image_url: &str,
        aid: u64,
        scramble_id: u64,
        fallback_page: &str,
    ) -> Result<(Vec<u8>, &'static str), ApiError> {
        let (raw, _mime) = self.fetch_image_bytes_smart(image_url, true).await?;
        let _cpu_permit = self
            .unscramble_sem
            .acquire()
            .await
            .map_err(|_| ApiError::Parse("unscramble semaphore closed".to_string()))?;
        let url_owned = image_url.to_string();
        let page_owned = fallback_page.to_string();
        let effective_scramble = if scramble_id == 0 {
            DEFAULT_SCRAMBLE_ID
        } else {
            scramble_id
        };
        let result = tokio::task::spawn_blocking(move || {
            unscramble_image_bytes(&raw, &url_owned, aid, effective_scramble, &page_owned)
        })
        .await
        .map_err(|e| ApiError::Parse(format!("unscramble task panicked: {e}")))??;
        Ok(result)
    }
}

async fn fetch_single_image(
    http: &Client,
    pool: &CdnMirrorPool,
    url: String,
) -> Result<(Vec<u8>, &'static str), ApiError> {
    let t0 = Instant::now();
    let resp = match http
        .get(&url)
        .header("Accept", IMG_ACCEPT)
        .timeout(Duration::from_secs(IMG_ATTEMPT_TIMEOUT_SECS))
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => {
            pool.record_failure(&url);
            return Err(ApiError::Http(e));
        }
    };

    if !resp.status().is_success() {
        let code = resp.status().as_u16() as i64;
        // 404 may mean missing asset rather than bad CDN, but 5xx/403/429 indicates bad CDN
        if code != 404 {
            pool.record_failure(&url);
        }
        return Err(ApiError::Server {
            code,
            message: format!("image HTTP {code}"),
        });
    }

    let bytes = match resp.bytes().await {
        Ok(b) if !b.is_empty() => b.to_vec(),
        Ok(_) => {
            pool.record_failure(&url);
            return Err(ApiError::Parse("empty image body".to_string()));
        }
        Err(e) => {
            pool.record_failure(&url);
            return Err(ApiError::Http(e));
        }
    };

    // Guard against CDN HTML error pages returned with HTTP 200
    if bytes.len() < 32 || bytes.starts_with(b"<!DOCTYPE") || bytes.starts_with(b"<html") {
        pool.record_failure(&url);
        return Err(ApiError::Parse("non-image response body".to_string()));
    }

    let elapsed = t0.elapsed().as_millis() as u64;
    pool.record_success(&url, elapsed);
    let mime = crate::scramble::guess_mime(&bytes, &url);
    Ok((bytes, mime))
}

fn resolve_proxy_setting(proxy_mode: &str, proxy_url: &str) -> (String, Option<String>) {
    match proxy_mode.trim().to_ascii_lowercase().as_str() {
        "direct" => ("direct".to_string(), None),
        "manual" => {
            let p = normalize_proxy(proxy_url);
            ("manual".to_string(), p)
        }
        _ => {
            // "auto": prefer manual proxy_url if explicitly filled, otherwise detect OS/env proxy
            let explicit = normalize_proxy(proxy_url);
            if explicit.is_some() {
                ("manual".to_string(), explicit)
            } else {
                ("auto".to_string(), detect_system_proxy())
            }
        }
    }
}

fn build_http_client(proxy_url: Option<&str>) -> Result<Client, ApiError> {
    let mut builder = Client::builder()
        .user_agent(DEFAULT_UA)
        .connect_timeout(Duration::from_secs(6))
        .tcp_keepalive(Duration::from_secs(30))
        .pool_max_idle_per_host(16)
        .pool_idle_timeout(Duration::from_secs(90))
        .no_proxy();
    if let Some(p) = proxy_url {
        if !p.is_empty() {
            builder = builder.proxy(Proxy::all(p)?);
        }
    }
    Ok(builder.build()?)
}

fn unwrap_api_envelope(json: Value, ts: i64, endpoint: &str) -> Result<Value, ApiError> {
    let code = json.get("code").and_then(Value::as_i64).unwrap_or(0);
    if code != 200 {
        let msg = json
            .get("errorMsg")
            .or_else(|| json.get("msg"))
            .and_then(Value::as_str)
            .unwrap_or("请求失败")
            .to_string();
        return Err(ApiError::Server { code, message: msg });
    }

    match json.get("data") {
        Some(Value::String(enc)) if !enc.is_empty() => Ok(decrypt_api_data(enc, ts, endpoint)?),
        Some(other) => Ok(other.clone()),
        None => Ok(Value::Null),
    }
}
