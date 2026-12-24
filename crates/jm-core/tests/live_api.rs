//! Live integration tests against JMComic3 v2.1.12 servers.
//! Run with: `cargo test -p jm-core --test live_api -- --ignored --nocapture`

use jm_core::JmClient;

fn live_client() -> JmClient {
    let proxy = std::env::var("HTTPS_PROXY")
        .or_else(|_| std::env::var("HTTP_PROXY"))
        .ok();
    JmClient::new(proxy.as_deref()).expect("build client")
}

#[tokio::test]
#[ignore = "requires live network access to JMComic3 servers"]
async fn live_end_to_end_browse_detail_and_unscramble() {
    let client = live_client();
    let cfg = client.discover_and_probe(false).await;
    assert!(!cfg.routes.is_empty(), "expected at least one route");
    let host = client.active_host().await;
    assert!(!host.is_empty(), "expected active host");
    println!("Active route: {host} (source: {})", cfg.source);

    let setting = client.get_setting().await.expect("get_setting");
    assert!(!setting.img_host.is_empty(), "img_host should not be empty");
    println!("img_host: {}, shunts: {}", setting.img_host, setting.app_shunts.len());

    let promote = client.get_promote().await.expect("get_promote");
    assert!(!promote.is_empty(), "promote sections non-empty");
    println!("Promote sections: {}", promote.len());

    let latest = client.get_latest(1).await.expect("get_latest");
    assert!(!latest.is_empty(), "latest comics non-empty");
    println!("Latest[0]: JM{} - {}", latest[0].id, latest[0].name);

    let cats = client.get_categories().await.expect("get_categories");
    assert!(!cats.categories.is_empty());

    let filtered = client
        .get_category_filter("0", "mv_w", 1)
        .await
        .expect("get_category_filter");
    assert!(!filtered.content.is_empty());

    let week = client.get_week().await.expect("get_week");
    assert!(!week.categories.is_empty());

    let search = client.search("同人", "mr", 1, 0).await.expect("search");
    assert!(!search.content.is_empty());

    // Pick a stable album from weekly ranking (brand-new latest[0] can temporarily return [] on PHP CDN)
    let sample_id = filtered.content[0].id.clone();
    let album = client.get_album(&sample_id).await.expect("get_album");
    assert_eq!(album.id, sample_id);
    println!("Album JM{} tags: {}, series: {}", album.id, album.tags.len(), album.series.len());

    let ch_id = album
        .series
        .first()
        .map(|s| s.id.clone())
        .unwrap_or_else(|| sample_id.clone());
    let chapter = client.get_chapter(&ch_id).await.expect("get_chapter");
    assert!(!chapter.images.is_empty(), "chapter must have pages");
    println!(
        "Chapter JM{} ({} pages, scramble_id={})",
        chapter.id,
        chapter.images.len(),
        chapter.scramble_id
    );

    // Fetch & unscramble first 6 pages concurrently using multi-CDN hedged failover
    let t0 = std::time::Instant::now();
    let aid_num: u64 = chapter.id.parse().unwrap_or(0);
    let mut set = tokio::task::JoinSet::new();
    for p in chapter.images.iter().take(6).cloned() {
        let c = client.clone();
        let sc = chapter.scramble_id;
        set.spawn(async move {
            c.fetch_unscrambled_page(&p.image, aid_num, sc, &p.page.to_string())
                .await
        });
    }
    let mut ok_count = 0usize;
    let mut total_bytes = 0usize;
    while let Some(res) = set.join_next().await {
        let (bytes, _mime) = res.expect("join").expect("fetch_unscrambled_page");
        assert!(bytes.len() > 1000, "expected valid unscrambled image");
        ok_count += 1;
        total_bytes += bytes.len();
    }
    println!(
        "Concurrent {ok_count} pages fetched & unscrambled in {} ms ({:.2} MB total)",
        t0.elapsed().as_millis(),
        (total_bytes as f64) / (1024.0 * 1024.0)
    );
    println!("CDN pool snapshot: {:?}", client.cdn_pool().status_snapshot());
}
