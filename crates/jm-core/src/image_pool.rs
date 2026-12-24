//! Multi-CDN image mirror pool with EWMA health scoring, hedged racing,
//! in-memory byte-bounded LRU cache, and singleflight request deduplication.

use crate::models::CdnMirrorStatus;
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::Notify;

/// Known official JMComic3 v2.1.12 image CDN mirrors discovered from `setting` shunts and routes.
pub const DEFAULT_CDN_MIRRORS: [&str; 6] = [
    "https://cdn-msp.jmapiproxy1.cc",
    "https://cdn-msp3.jmapiproxy3.cc",
    "https://cdn-msp12.jmdanjonproxy.xyz",
    "https://cdn-msp3.jmdanjonproxy.vip",
    "https://cdn-msp.jmdanjonproxy.vip",
    "https://cdn-msp.jmdanjonproxy.xyz",
];

const COOLDOWN_SECS: u64 = 30;

#[derive(Debug, Clone)]
struct MirrorHealth {
    origin: String,
    ewma_ms: f64,
    successes: u64,
    failures: u64,
    consecutive_failures: u32,
    cooldown_until: Option<Instant>,
}

impl MirrorHealth {
    fn new(origin: String) -> Self {
        Self {
            origin,
            ewma_ms: 1500.0,
            successes: 0,
            failures: 0,
            consecutive_failures: 0,
            cooldown_until: None,
        }
    }

    fn is_in_cooldown(&self, now: Instant) -> bool {
        self.cooldown_until.is_some_and(|until| now < until)
    }

    fn score(&self, now: Instant) -> f64 {
        let mut s = self.ewma_ms + (self.consecutive_failures as f64) * 2500.0;
        if self.is_in_cooldown(now) {
            s += 30_000.0;
        }
        s
    }
}

/// Thread-safe pool tracking image CDN mirror origins and health metrics.
#[derive(Debug, Clone)]
pub struct CdnMirrorPool {
    mirrors: Arc<Mutex<Vec<MirrorHealth>>>,
    rr_counter: Arc<AtomicUsize>,
}

impl Default for CdnMirrorPool {
    fn default() -> Self {
        Self::new()
    }
}

impl CdnMirrorPool {
    pub fn new() -> Self {
        let mirrors = DEFAULT_CDN_MIRRORS
            .iter()
            .map(|u| MirrorHealth::new((*u).to_string()))
            .collect();
        Self {
            mirrors: Arc::new(Mutex::new(mirrors)),
            rr_counter: Arc::new(AtomicUsize::new(0)),
        }
    }

    /// Registers a newly discovered image host origin (e.g. from `/setting` or chapter URLs).
    pub fn register_origin(&self, raw: &str) {
        let Some(origin) = extract_origin(raw) else {
            return;
        };
        let mut guard = self.mirrors.lock().unwrap_or_else(|e| e.into_inner());
        if !guard.iter().any(|m| m.origin == origin) {
            guard.insert(0, MirrorHealth::new(origin));
        }
    }

    pub fn record_success(&self, raw_url: &str, elapsed_ms: u64) {
        let Some(origin) = extract_origin(raw_url) else {
            return;
        };
        let mut guard = self.mirrors.lock().unwrap_or_else(|e| e.into_inner());
        let item = match guard.iter_mut().find(|m| m.origin == origin) {
            Some(m) => m,
            None => {
                guard.push(MirrorHealth::new(origin));
                guard.last_mut().expect("just pushed")
            }
        };
        item.successes += 1;
        item.consecutive_failures = 0;
        item.cooldown_until = None;
        let sample = (elapsed_ms as f64).clamp(20.0, 20_000.0);
        if item.successes == 1 {
            item.ewma_ms = sample;
        } else {
            item.ewma_ms = item.ewma_ms * 0.65 + sample * 0.35;
        }
    }

    pub fn record_failure(&self, raw_url: &str) {
        let Some(origin) = extract_origin(raw_url) else {
            return;
        };
        let mut guard = self.mirrors.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(item) = guard.iter_mut().find(|m| m.origin == origin) {
            item.failures += 1;
            item.consecutive_failures = item.consecutive_failures.saturating_add(1);
            if item.consecutive_failures >= 2 {
                item.cooldown_until = Some(Instant::now() + Duration::from_secs(COOLDOWN_SECS));
            }
        }
    }

    pub fn reset_health(&self) {
        let mut guard = self.mirrors.lock().unwrap_or_else(|e| e.into_inner());
        for m in guard.iter_mut() {
            m.consecutive_failures = 0;
            m.cooldown_until = None;
            m.ewma_ms = 1500.0;
        }
    }

    pub fn status_snapshot(&self) -> Vec<CdnMirrorStatus> {
        let now = Instant::now();
        let guard = self.mirrors.lock().unwrap_or_else(|e| e.into_inner());
        let mut out: Vec<CdnMirrorStatus> = guard
            .iter()
            .map(|m| CdnMirrorStatus {
                origin: m.origin.clone(),
                avg_latency_ms: m.ewma_ms.round() as u64,
                successes: m.successes,
                failures: m.failures,
                healthy: !m.is_in_cooldown(now) && m.consecutive_failures < 2,
            })
            .collect();
        out.sort_by_key(|s| (!s.healthy, s.avg_latency_ms));
        out
    }

    /// Builds an ordered list of candidate URLs across healthy CDN mirrors for a target image URL.
    ///
    /// Spreads concurrent load across the top 3 healthy mirrors via round-robin offset while
    /// preserving full failover across remaining mirrors.
    pub fn candidate_urls(&self, original_url: &str, max_candidates: usize) -> Vec<String> {
        let parsed = match url::Url::parse(original_url) {
            Ok(u) => u,
            Err(_) => return vec![original_url.to_string()],
        };
        let path_and_query = match parsed.query() {
            Some(q) if !q.is_empty() => format!("{}?{q}", parsed.path()),
            _ => parsed.path().to_string(),
        };

        // Only rewrite known JMComic media paths across mirrors
        if !path_and_query.starts_with("/media/") {
            return vec![original_url.to_string()];
        }

        let orig_origin = extract_origin(original_url);
        if let Some(ref o) = orig_origin {
            self.register_origin(o);
        }

        let now = Instant::now();
        let mut scored: Vec<(String, f64, bool)> = {
            let guard = self.mirrors.lock().unwrap_or_else(|e| e.into_inner());
            guard
                .iter()
                .map(|m| (m.origin.clone(), m.score(now), !m.is_in_cooldown(now)))
                .collect()
        };
        scored.sort_by(|a, b| a.1.total_cmp(&b.1));

        // Load-balance across top healthy mirrors so concurrent requests don't hammer a single CDN
        let healthy_count = scored.iter().take_while(|x| x.2).count();
        let spread = healthy_count.min(3);
        if spread > 1 {
            let shift = self.rr_counter.fetch_add(1, Ordering::Relaxed) % spread;
            scored[..spread].rotate_left(shift);
        }

        let mut urls = Vec::with_capacity(max_candidates);
        for (origin, _, _) in scored.into_iter().take(max_candidates) {
            urls.push(format!("{origin}{path_and_query}"));
        }
        if urls.is_empty() {
            urls.push(original_url.to_string());
        }
        urls
    }
}

pub fn extract_origin(raw: &str) -> Option<String> {
    let u = url::Url::parse(raw.trim()).ok()?;
    let host = u.host_str()?;
    let origin = match u.port() {
        Some(p) => format!("{}://{host}:{p}", u.scheme()),
        None => format!("{}://{host}", u.scheme()),
    };
    Some(origin)
}

// ============================================================================
// Byte-Bounded In-Memory Image LRU Cache
// ============================================================================

#[derive(Clone)]
pub struct CachedImage {
    pub bytes: Arc<Vec<u8>>,
    pub mime: &'static str,
}

struct LruInner {
    map: HashMap<String, (CachedImage, u64)>,
    order: VecDeque<(String, u64)>,
    current_bytes: usize,
    max_bytes: usize,
    seq: u64,
}

/// Fast byte-bounded in-memory LRU cache for covers and unscrambled chapter pages.
#[derive(Clone)]
pub struct MemoryImageCache {
    inner: Arc<Mutex<LruInner>>,
}

impl MemoryImageCache {
    pub fn new(max_bytes: usize) -> Self {
        Self {
            inner: Arc::new(Mutex::new(LruInner {
                map: HashMap::new(),
                order: VecDeque::new(),
                current_bytes: 0,
                max_bytes,
                seq: 0,
            })),
        }
    }

    pub fn get(&self, key: &str) -> Option<CachedImage> {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let seq = g.seq.wrapping_add(1);
        g.seq = seq;
        if let Some((img, entry_seq)) = g.map.get_mut(key) {
            *entry_seq = seq;
            let cloned = img.clone();
            g.order.push_back((key.to_string(), seq));
            return Some(cloned);
        }
        None
    }

    pub fn put(&self, key: String, bytes: Vec<u8>, mime: &'static str) -> CachedImage {
        let size = bytes.len();
        let entry = CachedImage {
            bytes: Arc::new(bytes),
            mime,
        };
        if size > 12 * 1024 * 1024 {
            return entry;
        }
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let seq = g.seq.wrapping_add(1);
        g.seq = seq;
        if let Some((old, _)) = g.map.insert(key.clone(), (entry.clone(), seq)) {
            g.current_bytes = g.current_bytes.saturating_sub(old.bytes.len());
        }
        g.current_bytes += size;
        g.order.push_back((key, seq));

        while g.current_bytes > g.max_bytes {
            let Some((k, s)) = g.order.pop_front() else {
                break;
            };
            if let Some((_, cur_s)) = g.map.get(&k) {
                if *cur_s == s {
                    if let Some((removed, _)) = g.map.remove(&k) {
                        g.current_bytes = g.current_bytes.saturating_sub(removed.bytes.len());
                    }
                }
            }
        }
        entry
    }

    pub fn clear(&self) {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.map.clear();
        g.order.clear();
        g.current_bytes = 0;
    }

    pub fn len_bytes(&self) -> usize {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).current_bytes
    }
}

// ============================================================================
// Singleflight Deduplicator (Prevents Duplicate Concurrent Fetches)
// ============================================================================

struct FlightSlot {
    notify: Notify,
    result: Mutex<Option<Result<CachedImage, String>>>,
}

/// Ensures only one concurrent fetch/unscramble runs per image key; concurrent waiters share its result.
#[derive(Clone, Default)]
pub struct Singleflight {
    inflight: Arc<Mutex<HashMap<String, Arc<FlightSlot>>>>,
}

impl Singleflight {
    pub fn new() -> Self {
        Self::default()
    }

    pub async fn run<F, Fut>(&self, key: &str, work: F) -> Result<CachedImage, String>
    where
        F: FnOnce() -> Fut,
        Fut: std::future::Future<Output = Result<CachedImage, String>>,
    {
        let (slot, is_leader) = {
            let mut map = self.inflight.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(existing) = map.get(key) {
                (existing.clone(), false)
            } else {
                let s = Arc::new(FlightSlot {
                    notify: Notify::new(),
                    result: Mutex::new(None),
                });
                map.insert(key.to_string(), s.clone());
                (s, true)
            }
        };

        if !is_leader {
            loop {
                let notified = slot.notify.notified();
                if let Some(res) = slot.result.lock().unwrap_or_else(|e| e.into_inner()).clone() {
                    return res;
                }
                notified.await;
            }
        }

        let res = work().await;
        {
            *slot.result.lock().unwrap_or_else(|e| e.into_inner()) = Some(res.clone());
            self.inflight.lock().unwrap_or_else(|e| e.into_inner()).remove(key);
            slot.notify.notify_waiters();
        }
        res
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cdn_pool_builds_rotated_mirrors_and_deprioritizes_failures() {
        let pool = CdnMirrorPool::new();
        pool.record_failure("https://cdn-msp.jmapiproxy1.cc/media/albums/1_3x4.jpg");
        pool.record_failure("https://cdn-msp.jmapiproxy1.cc/media/albums/1_3x4.jpg");
        let urls = pool.candidate_urls("https://cdn-msp.jmapiproxy1.cc/media/albums/1_3x4.jpg", 4);
        assert_eq!(urls.len(), 4);
        // Failed mirror in cooldown should not be first
        assert!(!urls[0].starts_with("https://cdn-msp.jmapiproxy1.cc"));
    }

    #[test]
    fn memory_lru_evicts_over_budget() {
        let cache = MemoryImageCache::new(100);
        cache.put("a".into(), vec![1; 60], "image/jpeg");
        cache.put("b".into(), vec![2; 60], "image/jpeg");
        assert!(cache.get("a").is_none());
        assert!(cache.get("b").is_some());
    }
}
