//! Host discovery and parallel route latency probing.

use crate::crypto::{build_auth_headers, decrypt_api_data, decrypt_host_payload};
use crate::models::{HostConfig, HostRoute, SettingData};
use chrono::Utc;
use futures_util::future::join_all;
use reqwest::Client;
use serde_json::Value;
use std::time::{Duration, Instant};

pub const HOST_DISCOVERY_URLS: [&str; 3] = [
    "https://rup4a04-c02.tos-cn-hongkong.bytepluses.com/newsvr-2025.txt",
    "https://rup4a04-c01.tos-ap-southeast-1.bytepluses.com/newsvr-2025.txt",
    "https://rup4a04-c03.tos-cn-beijing.bytepluses.com.cn/newsvr-2025.txt",
];

pub const HOST_BACKUP_CIPHERTEXT: &str = "X+bnzYIcwF6C7Rd3T7njPM0aeKgOoB+o/+lwS/klMzdv/yrVPk0UikahXv/MGxHqaSCwOCfGQjX0QpMpSxvr4+vsg/4ohUY8jspsJ7gSoQU5ANBMM99J2WtKxGgIBLq9PjCaS/34KK9HSiLJdaXz40oGSEHkBl8L0tTfPRC+dmPlp2CJ/97anZkSqForX+hTFgVoS0BZl/gXUQdF2njjAjgJwg13qbTJd3QB0CExaztlrC1Z1QGhXNjxM0Zk5v8i8JoPtTe7LWW55r96oLJrDOG60uspZxlV+Jp3FOdRXFH++Mann1Vo88iv9kbTa1f1FkaUCEgPpxNKmnCpnNUhNgCZExIlg7RcQQ6Ru+ys1D4+GAhA3Z1gUDMsYIit/bD8H30ZoBip59iW0Nx4haPYM5Pb9GyYRAkIJfQRP46w1JQXMPir0MCxMnvFahb0xzOULRx+WBrOe/oMKD1Dsohhxw==";

/// Parses a decrypted host payload JSON into a normalized list of `HostRoute`s.
pub fn parse_host_routes(val: &Value) -> Vec<HostRoute> {
    let mut routes = Vec::new();
    let mut seen = std::collections::HashSet::new();

    if let Some(arr) = val.get("jm3_Server").and_then(Value::as_array) {
        for (idx, item) in arr.iter().enumerate() {
            if let Some(pair) = item.as_array() {
                let host = pair.first().and_then(Value::as_str).unwrap_or("").trim();
                let raw_name = pair
                    .get(1)
                    .and_then(Value::as_str)
                    .map(|s| s.replace('線', "线"))
                    .unwrap_or_else(|| format!("线路{}", idx + 1));
                if !host.is_empty() && seen.insert(host.to_string()) {
                    routes.push(HostRoute {
                        host: host.to_string(),
                        name: raw_name,
                        latency_ms: None,
                        img_host: None,
                        image_latency_ms: None,
                        ok: false,
                    });
                }
            }
        }
    }

    if let Some(arr) = val.get("Server").and_then(Value::as_array) {
        for host_val in arr {
            if let Some(host) = host_val.as_str().map(str::trim) {
                if !host.is_empty() && seen.insert(host.to_string()) {
                    let idx = routes.len() + 1;
                    routes.push(HostRoute {
                        host: host.to_string(),
                        name: format!("线路{idx}"),
                        latency_ms: None,
                        img_host: None,
                        image_latency_ms: None,
                        ok: false,
                    });
                }
            }
        }
    }

    routes
}

/// Fetches the live host list concurrently from all BytePlus TOS endpoints (fastest wins),
/// falling back to the embedded backup ciphertext.
pub async fn discover_hosts(http: &Client) -> HostConfig {
    let futs = HOST_DISCOVERY_URLS.iter().map(|&url| {
        let http = http.clone();
        Box::pin(async move {
            let resp = http
                .get(url)
                .timeout(Duration::from_secs(5))
                .send()
                .await
                .map_err(|_| ())?;
            if !resp.status().is_success() {
                return Err(());
            }
            let body = resp.text().await.map_err(|_| ())?;
            let val = decrypt_host_payload(&body).map_err(|_| ())?;
            let routes = parse_host_routes(&val);
            if routes.is_empty() {
                return Err(());
            }
            Ok::<HostConfig, ()>(HostConfig {
                routes,
                source: format!("remote:{url}"),
            })
        })
    });

    if let Ok((cfg, _)) = futures_util::future::select_ok(futs).await {
        return cfg;
    }

    let backup_routes = decrypt_host_payload(HOST_BACKUP_CIPHERTEXT)
        .map(|v| parse_host_routes(&v))
        .unwrap_or_default();

    HostConfig {
        routes: backup_routes,
        source: "embedded-backup".to_string(),
    }
}

/// Probes all routes concurrently against `GET /setting?lang=CN` (plus optional image host ping),
/// returning routes sorted with reachable lowest-latency routes first.
pub async fn probe_routes(http: &Client, routes: Vec<HostRoute>, test_image: bool) -> Vec<HostRoute> {
    let futs = routes.into_iter().map(|mut route| {
        let http = http.clone();
        async move {
            let ts = Utc::now().timestamp();
            let auth = build_auth_headers(ts);
            let url = format!("https://{}/setting?lang=CN", route.host);
            let start = Instant::now();
            let resp = http
                .get(&url)
                .header("Tokenparam", &auth.tokenparam)
                .header("Token", &auth.token)
                .timeout(Duration::from_secs(6))
                .send()
                .await;

            if let Ok(r) = resp {
                if r.status().is_success() {
                    let api_ms = start.elapsed().as_millis() as u64;
                    if let Ok(json) = r.json::<Value>().await {
                        if json.get("code").and_then(Value::as_i64) == Some(200) {
                            if let Some(enc) = json.get("data").and_then(Value::as_str) {
                                if let Ok(dec) = decrypt_api_data(enc, ts, "setting") {
                                    if let Ok(setting) = serde_json::from_value::<SettingData>(dec) {
                                        route.ok = true;
                                        route.latency_ms = Some(api_ms);
                                        if !setting.img_host.is_empty() {
                                            route.img_host = Some(setting.img_host.clone());
                                            if test_image {
                                                let img_url = format!(
                                                    "{}/media/users/nopic-.gif?v=0",
                                                    setting.img_host.trim_end_matches('/')
                                                );
                                                let img_start = Instant::now();
                                                if let Ok(ir) = http
                                                    .get(&img_url)
                                                    .timeout(Duration::from_secs(5))
                                                    .send()
                                                    .await
                                                {
                                                    if ir.status().is_success() {
                                                        route.image_latency_ms =
                                                            Some(img_start.elapsed().as_millis() as u64);
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            route
        }
    });

    let mut probed = join_all(futs).await;
    probed.sort_by(|a, b| match (a.ok, b.ok) {
        (true, false) => std::cmp::Ordering::Less,
        (false, true) => std::cmp::Ordering::Greater,
        (true, true) => a
            .latency_ms
            .unwrap_or(u64::MAX)
            .cmp(&b.latency_ms.unwrap_or(u64::MAX)),
        (false, false) => a.name.cmp(&b.name),
    });
    probed
}
