// Immersive comic chapter reader (Vertical Scroll + Horizontal Paged + Offline + Zoom + HUD)
// Powered by Rust-side multi-concurrent prefetcher, multi-CDN hedged failover, and auto-retry.

import { api, chapterPageUrl, offlinePageUrl } from './api.js';
import { applyTheme, findDownloadedChapter, state, THEME_NAMES, THEME_ORDER } from './state.js';
import { esc, loadingHtml, showModal, toast } from './components.js';

let readerCtx = null;

export async function openReader({ album, chapterId, initialPage = 1, onOpenComments }) {
  const overlay = document.getElementById('reader-overlay');
  if (!overlay) return;
  overlay.classList.remove('hidden');
  document.body.style.overflow = 'hidden';

  const series = Array.isArray(album.series) && album.series.length > 0
    ? album.series
    : [{ id: String(album.id), name: '全一话', sort: '1' }];
  const targetChapterId = String(chapterId || series[0].id);

  readerCtx = {
    album,
    series,
    chapterId: targetChapterId,
    aid: targetChapterId,
    scrambleId: 220980,
    rawPages: [],
    pages: [],
    currentPage: Math.max(1, Number(initialPage) || 1),
    lastPrefetchPage: -99,
    hudVisible: true,
    zoom: 1,
    observer: null,
    saveTimer: null,
    onOpenComments,
    keyHandler: null,
  };

  overlay.innerHTML = loadingHtml('正在加载并还原画质…');
  await loadChapterIntoReader(targetChapterId, readerCtx.currentPage);
}

export function closeReader() {
  const overlay = document.getElementById('reader-overlay');
  if (!readerCtx) return;
  persistProgress(true);
  if (readerCtx.observer) readerCtx.observer.disconnect();
  if (readerCtx.keyHandler) window.removeEventListener('keydown', readerCtx.keyHandler);
  if (readerCtx.saveTimer) clearTimeout(readerCtx.saveTimer);
  readerCtx = null;
  if (overlay) {
    overlay.classList.add('hidden');
    overlay.innerHTML = '';
  }
  document.body.style.overflow = '';
}

async function loadChapterIntoReader(chapterId, startPage = 1) {
  if (!readerCtx) return;
  const overlay = document.getElementById('reader-overlay');
  readerCtx.chapterId = String(chapterId);
  readerCtx.lastPrefetchPage = -99;
  readerCtx.zoom = 1;
  if (readerCtx.observer) {
    readerCtx.observer.disconnect();
    readerCtx.observer = null;
  }

  overlay.innerHTML = loadingHtml('加载章节中…');

  const offline = findDownloadedChapter(readerCtx.album.id, chapterId);
  let pages = [];
  let chapterName = '';
  let rawPages = [];
  let aid = String(chapterId);
  let scrambleId = 220980;

  if (offline && offline.pages && offline.pages.length > 0) {
    chapterName = offline.chapter_title || '';
    pages = offline.pages.map((fname, idx) => ({
      page: idx + 1,
      src: offlinePageUrl(offline.album_id, offline.chapter_id, fname),
      offline: true,
    }));
  } else {
    try {
      const data = await api.getChapter(chapterId);
      chapterName = data.name || '';
      scrambleId = data.scramble_id || 220980;
      aid = String(data.id || chapterId);
      rawPages = (data.images || []).map((img, idx) => ({
        page: img.page || idx + 1,
        image: img.image,
      }));
      pages = rawPages.map((img) => ({
        page: img.page,
        src: chapterPageUrl(aid, scrambleId, img.page, img.image),
        offline: false,
      }));
      if (state.auth) {
        api.updateWatchList(readerCtx.album.id).catch(() => {});
      }
    } catch (err) {
      overlay.innerHTML = `
        <div class="empty-state" style="margin:auto">
          <p>章节加载失败：${esc(err)}</p>
          <div style="display:flex;gap:10px;justify-content:center;margin-top:12px">
            <button class="btn primary" id="r-retry">重试</button>
            <button class="btn" id="r-close">返回</button>
          </div>
        </div>`;
      document.getElementById('r-retry').onclick = () => loadChapterIntoReader(chapterId, startPage);
      document.getElementById('r-close').onclick = closeReader;
      return;
    }
  }

  if (!readerCtx) return;
  const curSeriesItem = readerCtx.series.find((s) => String(s.id) === String(chapterId));
  readerCtx.chapterName = curSeriesItem?.name || chapterName || `第 ${chapterId} 话`;
  readerCtx.aid = aid;
  readerCtx.scrambleId = scrambleId;
  readerCtx.rawPages = rawPages;
  readerCtx.pages = pages;
  readerCtx.currentPage = Math.min(Math.max(1, startPage), Math.max(1, pages.length));

  // get_chapter already prefetched pages 1..12; only re-center prefetch if resuming past page 1
  if (readerCtx.currentPage > 1) {
    triggerRustPrefetch(readerCtx.currentPage, true);
  } else {
    readerCtx.lastPrefetchPage = 1;
  }
  renderReaderShell();
  persistProgress(false);
}

function triggerRustPrefetch(page, force = false) {
  if (!readerCtx || !state.settings.auto_preload) return;
  if (!readerCtx.rawPages || readerCtx.rawPages.length === 0) return;
  if (!force && Math.abs(page - readerCtx.lastPrefetchPage) < 3) return;
  readerCtx.lastPrefetchPage = page;
  api
    .prefetchChapterWindow(readerCtx.aid, readerCtx.scrambleId, readerCtx.rawPages, page)
    .catch(() => {});
}

function getAdjacentChapters() {
  if (!readerCtx) return { prev: null, next: null };
  const idx = readerCtx.series.findIndex((s) => String(s.id) === String(readerCtx.chapterId));
  return {
    prev: idx > 0 ? readerCtx.series[idx - 1] : null,
    next: idx >= 0 && idx < readerCtx.series.length - 1 ? readerCtx.series[idx + 1] : null,
  };
}

function renderReaderShell() {
  const overlay = document.getElementById('reader-overlay');
  if (!overlay || !readerCtx) return;
  const mode = state.settings.read_mode || 'vertical';
  const total = readerCtx.pages.length;
  const { prev, next } = getAdjacentChapters();
  const isOffline = readerCtx.pages[0]?.offline;

  overlay.innerHTML = `
    <div class="reader-hud-top ${readerCtx.hudVisible ? '' : 'hud-hidden'}" id="r-hud-top">
      <div style="display:flex;align-items:center;gap:8px;min-width:0;flex:1">
        <button class="icon-btn" id="r-back-btn" title="退出阅读">
          <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M15 18l-6-6 6-6"/></svg>
        </button>
        <div style="min-width:0">
          <div style="font-weight:650;white-space:nowrap;overflow:hidden;text-overflow:ellipsis">${esc(readerCtx.album.name)}</div>
          <div style="font-size:11.5px;color:var(--text-muted)">${esc(readerCtx.chapterName)}${isOffline ? ' · 离线' : ''}</div>
        </div>
      </div>
      <div style="display:flex;align-items:center;gap:6px">
        <button class="btn sm" id="r-reload-failed" title="重试所有加载失败的图片">刷新</button>
        <button class="btn sm" id="r-theme-btn">${esc(THEME_NAMES[state.settings.theme] || '暗夜')}</button>
        <button class="btn sm" id="r-mode-btn">${mode === 'vertical' ? '条漫' : '翻页'}</button>
      </div>
    </div>

    <div class="reader-stage" id="r-stage"></div>
    <div class="reader-page-num" id="r-page-badge">${readerCtx.currentPage} / ${total}</div>

    <div class="reader-hud-bottom ${readerCtx.hudVisible ? '' : 'hud-hidden'}" id="r-hud-bottom">
      <div class="reader-scrubber">
        <button class="btn sm" id="r-prev-ch" ${prev ? '' : 'disabled'}>上一话</button>
        <span id="r-cur-label">${readerCtx.currentPage}</span>
        <input type="range" id="r-slider" min="1" max="${Math.max(1, total)}" value="${readerCtx.currentPage}" />
        <span>${total}</span>
        <button class="btn sm" id="r-next-ch" ${next ? '' : 'disabled'}>下一话</button>
      </div>
      <div class="reader-controls">
        ${mode === 'vertical'
          ? `<label style="display:flex;align-items:center;gap:6px;font-size:12px;color:var(--text-muted)">
               画幅 <input type="range" id="r-width-slider" min="45" max="100" value="${state.settings.reader_width || 100}" style="width:90px;accent-color:var(--accent)" />
               <span id="r-width-val">${state.settings.reader_width || 100}%</span>
             </label>`
          : `<div style="display:flex;align-items:center;gap:6px">
               <button class="btn sm" id="r-zoom-out">−</button>
               <span id="r-zoom-val" style="font-size:12px;min-width:42px;text-align:center">${Math.round(readerCtx.zoom * 100)}%</span>
               <button class="btn sm" id="r-zoom-in">＋</button>
             </div>`
        }
        <button class="btn sm" id="r-chapters-btn">目录 (${readerCtx.series.length})</button>
        <button class="btn sm" id="r-comments-btn">评论</button>
      </div>
    </div>
  `;

  document.getElementById('r-back-btn').onclick = closeReader;
  document.getElementById('r-reload-failed').onclick = () => {
    triggerRustPrefetch(readerCtx.currentPage, true);
    const failedImgs = document.querySelectorAll('#r-stage img[data-failed="1"]');
    if (failedImgs.length > 0) {
      failedImgs.forEach((img) => retryImgElement(img, true));
      toast(`正在重试 ${failedImgs.length} 张失败图片`);
    } else if (state.settings.read_mode === 'horizontal') {
      const himg = document.getElementById('r-himg');
      if (himg) retryImgElement(himg, true);
    } else {
      toast('已触发后台高并发预加载', 'ok');
    }
  };
  document.getElementById('r-mode-btn').onclick = async () => {
    state.settings.read_mode = mode === 'vertical' ? 'horizontal' : 'vertical';
    await api.saveSettings(state.settings).catch(() => {});
    renderReaderShell();
  };
  document.getElementById('r-theme-btn').onclick = async () => {
    const nextIdx = (THEME_ORDER.indexOf(state.settings.theme) + 1) % THEME_ORDER.length;
    applyTheme(THEME_ORDER[nextIdx]);
    await api.saveSettings(state.settings).catch(() => {});
    document.getElementById('r-theme-btn').textContent = THEME_NAMES[state.settings.theme];
  };
  document.getElementById('r-prev-ch').onclick = () => prev && loadChapterIntoReader(prev.id, 1);
  document.getElementById('r-next-ch').onclick = () => next && loadChapterIntoReader(next.id, 1);
  document.getElementById('r-chapters-btn').onclick = openChapterDrawer;
  document.getElementById('r-comments-btn').onclick = () => {
    if (readerCtx.onOpenComments) {
      readerCtx.onOpenComments(readerCtx.album.id);
    }
  };

  const slider = document.getElementById('r-slider');
  slider.oninput = (e) => {
    jumpToPage(Number(e.target.value));
  };

  if (mode === 'vertical') {
    const wSlider = document.getElementById('r-width-slider');
    wSlider.oninput = (e) => {
      const val = Number(e.target.value);
      state.settings.reader_width = val;
      document.getElementById('r-width-val').textContent = `${val}%`;
      const list = document.getElementById('r-vlist');
      if (list) list.style.maxWidth = `${Math.round(9.6 * val)}px`;
    };
    wSlider.onchange = () => api.saveSettings(state.settings).catch(() => {});
    renderVerticalStage();
  } else {
    document.getElementById('r-zoom-in').onclick = () => setZoom(Math.min(2.5, readerCtx.zoom + 0.25));
    document.getElementById('r-zoom-out').onclick = () => setZoom(Math.max(0.75, readerCtx.zoom - 0.25));
    renderHorizontalStage();
  }

  if (readerCtx.keyHandler) window.removeEventListener('keydown', readerCtx.keyHandler);
  readerCtx.keyHandler = (e) => {
    if (!readerCtx) return;
    if (e.key === 'Escape') {
      closeReader();
    } else if (e.key === 'h' || e.key === 'H') {
      toggleHud();
    } else if (state.settings.read_mode === 'horizontal') {
      if (e.key === 'ArrowRight' || e.key === ' ' || e.key === 'd' || e.key === 'D') {
        e.preventDefault();
        stepHorizontal(1);
      } else if (e.key === 'ArrowLeft' || e.key === 'a' || e.key === 'A') {
        e.preventDefault();
        stepHorizontal(-1);
      }
    }
  };
  window.addEventListener('keydown', readerCtx.keyHandler);
}

function toggleHud(force) {
  if (!readerCtx) return;
  readerCtx.hudVisible = typeof force === 'boolean' ? force : !readerCtx.hudVisible;
  document.getElementById('r-hud-top')?.classList.toggle('hud-hidden', !readerCtx.hudVisible);
  document.getElementById('r-hud-bottom')?.classList.toggle('hud-hidden', !readerCtx.hudVisible);
}

function updatePageIndicator(page) {
  if (!readerCtx) return;
  readerCtx.currentPage = page;
  const total = readerCtx.pages.length;
  const badge = document.getElementById('r-page-badge');
  const lbl = document.getElementById('r-cur-label');
  const slider = document.getElementById('r-slider');
  if (badge) badge.textContent = `${page} / ${total}`;
  if (lbl) lbl.textContent = String(page);
  if (slider) slider.value = String(page);
  triggerRustPrefetch(page, false);
  persistProgress(false);
}

function retryImgElement(img, resetCount = false) {
  const baseSrc = img.dataset.baseSrc || img.src;
  if (resetCount) img.dataset.retries = '0';
  img.dataset.failed = '0';
  const slot = img.closest('.reader-page-slot');
  const overlay = slot?.querySelector('.page-status-overlay');
  if (slot) {
    slot.classList.add('loading');
    slot.classList.remove('loaded');
  }
  if (overlay) {
    overlay.classList.remove('hidden');
    overlay.innerHTML = `<div class="spinner" style="margin:0"></div><span>第 ${esc(img.dataset.page || '')} 页加载中…</span>`;
  }
  const sep = baseSrc.includes('?') ? '&' : '?';
  img.src = `${baseSrc}${sep}_r=${Date.now()}`;
}

function wireResilientImage(img) {
  img.dataset.baseSrc = img.getAttribute('src') || '';
  img.dataset.retries = '0';
  const slot = img.closest('.reader-page-slot');
  const overlay = slot?.querySelector('.page-status-overlay');

  const markLoaded = () => {
    img.dataset.failed = '0';
    if (slot) {
      slot.classList.remove('loading');
      slot.classList.add('loaded');
    }
    if (overlay) overlay.classList.add('hidden');
  };

  if (img.complete && img.naturalWidth > 0) {
    markLoaded();
  }

  img.onload = markLoaded;
  img.onerror = () => {
    const retries = Number(img.dataset.retries || '0');
    if (retries < 3) {
      img.dataset.retries = String(retries + 1);
      const delay = [600, 1500, 3000][retries] || 2000;
      if (overlay) {
        overlay.classList.remove('hidden');
        overlay.innerHTML = `<div class="spinner" style="margin:0"></div><span>第 ${esc(img.dataset.page || '')} 页重试中 (${retries + 1}/3)…</span>`;
      }
      setTimeout(() => {
        if (!document.body.contains(img)) return;
        const base = img.dataset.baseSrc || img.src;
        const sep = base.includes('?') ? '&' : '?';
        img.src = `${base}${sep}_r=${Date.now()}`;
      }, delay);
    } else {
      img.dataset.failed = '1';
      if (overlay) {
        overlay.classList.remove('hidden');
        overlay.innerHTML = `
          <span>第 ${esc(img.dataset.page || '')} 页加载失败</span>
          <button class="btn sm primary" data-manual-retry="1">点击重试</button>
        `;
        overlay.querySelector('[data-manual-retry]')?.addEventListener('click', (e) => {
          e.stopPropagation();
          retryImgElement(img, true);
        });
      }
    }
  };
}

function renderVerticalStage() {
  const stage = document.getElementById('r-stage');
  if (!stage || !readerCtx) return;
  const widthPct = state.settings.reader_width || 100;
  const { prev, next } = getAdjacentChapters();

  stage.innerHTML = `
    <div class="reader-vertical-list" id="r-vlist" style="max-width:${Math.round(9.6 * widthPct)}px">
      ${readerCtx.pages
        .map((p, idx) => {
          const isNear = Math.abs(p.page - readerCtx.currentPage) <= 4;
          const loadingAttr = isNear ? 'eager' : 'lazy';
          const prioAttr = idx < 3 ? 'fetchpriority="high"' : '';
          return `
            <div class="reader-page-slot loading" data-page="${p.page}">
              <img src="${esc(p.src)}" data-page="${p.page}" alt="第 ${p.page} 页" loading="${loadingAttr}" decoding="async" ${prioAttr} />
              <div class="page-status-overlay">
                <div class="spinner" style="margin:0"></div>
                <span>第 ${p.page} 页加载中…</span>
              </div>
            </div>`;
        })
        .join('')}
      <div class="reader-end-bar">
        ${prev ? `<button class="btn" id="r-end-prev">上一话：${esc(prev.name)}</button>` : ''}
        ${next ? `<button class="btn primary" id="r-end-next">下一话：${esc(next.name)}</button>` : '<span class="pager-info">已是最后一话</span>'}
      </div>
    </div>
  `;

  stage.onclick = (e) => {
    if (e.target.closest('button')) return;
    toggleHud();
  };

  document.getElementById('r-end-prev')?.addEventListener('click', () => loadChapterIntoReader(prev.id, 1));
  document.getElementById('r-end-next')?.addEventListener('click', () => loadChapterIntoReader(next.id, 1));

  stage.querySelectorAll('img').forEach(wireResilientImage);

  readerCtx.observer = new IntersectionObserver(
    (entries) => {
      let best = null;
      for (const entry of entries) {
        if (entry.isIntersecting) {
          const p = Number(entry.target.dataset.page);
          if (!best || p < best) best = p;
        }
      }
      if (best && readerCtx) {
        updatePageIndicator(best);
      }
    },
    { root: stage, threshold: 0.12 }
  );
  stage.querySelectorAll('.reader-page-slot').forEach((el) => readerCtx.observer.observe(el));

  if (readerCtx.currentPage > 1) {
    requestAnimationFrame(() => jumpToPage(readerCtx.currentPage));
  }
}

function renderHorizontalStage() {
  const stage = document.getElementById('r-stage');
  if (!stage || !readerCtx) return;
  const pageObj = readerCtx.pages[readerCtx.currentPage - 1];
  if (!pageObj) return;

  stage.innerHTML = `
    <div class="reader-horizontal-stage" id="r-hstage">
      <div class="reader-page-slot loading" style="width:100%;height:100%;min-height:100%;background:transparent">
        <img id="r-himg" data-page="${pageObj.page}" src="${esc(pageObj.src)}" alt="第 ${pageObj.page} 页" fetchpriority="high" style="transform:scale(${readerCtx.zoom});width:auto;max-width:100%;max-height:100%" />
        <div class="page-status-overlay">
          <div class="spinner" style="margin:0"></div>
          <span>第 ${pageObj.page} 页加载中…</span>
        </div>
      </div>
    </div>
  `;

  const img = document.getElementById('r-himg');
  if (img) wireResilientImage(img);

  const hstage = document.getElementById('r-hstage');
  let touchStartX = 0;
  let touchStartY = 0;
  let lastTapAt = 0;

  hstage.addEventListener(
    'touchstart',
    (e) => {
      if (e.touches.length === 1) {
        touchStartX = e.touches[0].clientX;
        touchStartY = e.touches[0].clientY;
      }
    },
    { passive: true }
  );
  hstage.addEventListener(
    'touchend',
    (e) => {
      if (e.changedTouches.length !== 1 || readerCtx?.zoom > 1.05) return;
      const dx = e.changedTouches[0].clientX - touchStartX;
      const dy = e.changedTouches[0].clientY - touchStartY;
      if (Math.abs(dx) > 48 && Math.abs(dx) > Math.abs(dy) * 1.3) {
        stepHorizontal(dx < 0 ? 1 : -1);
      }
    },
    { passive: true }
  );

  hstage.onclick = (e) => {
    if (e.target.closest('button')) return;
    const now = Date.now();
    if (now - lastTapAt < 280) {
      lastTapAt = 0;
      setZoom(readerCtx.zoom > 1.1 ? 1 : 1.75);
      return;
    }
    lastTapAt = now;
    const rect = hstage.getBoundingClientRect();
    const ratio = (e.clientX - rect.left) / rect.width;
    if (ratio < 0.28) {
      stepHorizontal(-1);
    } else if (ratio > 0.72) {
      stepHorizontal(1);
    } else {
      toggleHud();
    }
  };
  triggerRustPrefetch(readerCtx.currentPage, false);
}

function setZoom(z) {
  if (!readerCtx) return;
  readerCtx.zoom = z;
  const img = document.getElementById('r-himg');
  const lbl = document.getElementById('r-zoom-val');
  if (img) img.style.transform = `scale(${z})`;
  if (lbl) lbl.textContent = `${Math.round(z * 100)}%`;
}

function stepHorizontal(delta) {
  if (!readerCtx) return;
  const next = readerCtx.currentPage + delta;
  const { prev: prevCh, next: nextCh } = getAdjacentChapters();
  if (next < 1) {
    if (prevCh) {
      toast(`切换至上一话：${prevCh.name}`);
      loadChapterIntoReader(prevCh.id, 1);
    } else {
      toast('已是第一页');
    }
    return;
  }
  if (next > readerCtx.pages.length) {
    if (nextCh) {
      toast(`切换至下一话：${nextCh.name}`);
      loadChapterIntoReader(nextCh.id, 1);
    } else {
      toast('已是最后一页');
    }
    return;
  }
  updatePageIndicator(next);
  renderHorizontalStage();
}

function jumpToPage(page) {
  if (!readerCtx) return;
  const clamped = Math.min(Math.max(1, page), Math.max(1, readerCtx.pages.length));
  updatePageIndicator(clamped);
  triggerRustPrefetch(clamped, true);
  if (state.settings.read_mode === 'vertical') {
    const slot = document.querySelector(`.reader-page-slot[data-page="${clamped}"]`);
    if (slot) slot.scrollIntoView({ behavior: 'auto', block: 'start' });
  } else {
    renderHorizontalStage();
  }
}

function openChapterDrawer() {
  if (!readerCtx) return;
  const html = `
    <div class="chapter-grid">
      ${readerCtx.series
        .map(
          (s) => `
        <button class="chapter-btn ${String(s.id) === String(readerCtx.chapterId) ? 'read' : ''}" data-pick-ch="${esc(s.id)}">
          <span>${esc(s.name || `第 ${s.sort} 话`)}</span>
        </button>`
        )
        .join('')}
    </div>`;
  showModal('选择章节', html, (body, close) => {
    body.querySelectorAll('[data-pick-ch]').forEach((btn) => {
      btn.onclick = () => {
        close();
        loadChapterIntoReader(btn.dataset.pickCh, 1);
      };
    });
  });
}

function persistProgress(immediate) {
  if (!readerCtx) return;
  const run = () => {
    if (!readerCtx) return;
    const item = {
      album_id: String(readerCtx.album.id),
      chapter_id: String(readerCtx.chapterId),
      chapter_name: readerCtx.chapterName || '',
      title: readerCtx.album.name || '',
      author: Array.isArray(readerCtx.album.author)
        ? readerCtx.album.author.join(' / ')
        : String(readerCtx.album.author || ''),
      page: readerCtx.currentPage,
      total_pages: readerCtx.pages.length,
      updated_at: Math.floor(Date.now() / 1000),
    };
    api.saveHistory(item).then((list) => {
      state.history = list;
    }).catch(() => {});
  };

  if (readerCtx.saveTimer) clearTimeout(readerCtx.saveTimer);
  if (immediate) {
    run();
  } else {
    readerCtx.saveTimer = setTimeout(run, 800);
  }
}
