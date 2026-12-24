// Main router and views for 天堂 (JMComic3-RS)

import { api, coverUrl, initApiOrigin } from './api.js';
import {
  applyTheme,
  findDownloadedChapter,
  findHistory,
  isBookmarked,
  state,
  THEME_NAMES,
  THEME_ORDER,
} from './state.js';
import {
  comicCardHtml,
  emptyHtml,
  esc,
  formatBytes,
  formatTs,
  loadingHtml,
  pagerHtml,
  showModal,
  toast,
} from './components.js';
import { openReader } from './reader.js';

const mainEl = () => document.getElementById('main-content');
const titleEl = () => document.getElementById('page-title');
const backBtn = () => document.getElementById('back-btn');

const SORT_OPTIONS = [
  { id: 'mr', label: '最新' },
  { id: 'mv_t', label: '日榜' },
  { id: 'mv_w', label: '周榜' },
  { id: 'mv_m', label: '月榜' },
  { id: 'mv', label: '总榜' },
  { id: 'tf', label: '最多爱心' },
  { id: 'mp', label: '最多图片' },
];

// Cached view states
const viewCache = {
  homeLatestPage: 1,
  catSlug: '0',
  catOrder: 'mr',
  catPage: 1,
  categoriesData: null,
  weekData: null,
  weekId: '',
  weekType: 'manga',
  weekPage: 1,
  searchQuery: '',
  searchOrder: 'mr',
  searchPage: 1,
  hotTags: [],
  libTab: 'bookmarks',
  favFolderId: '',
  favPage: 1,
  cloudHistPage: 1,
  dlPollTimer: null,
};

function setPageTitle(title, showBack = false) {
  if (titleEl()) titleEl().textContent = title;
  if (backBtn()) backBtn().classList.toggle('hidden', !showBack);
}

function updateActiveNav(view) {
  const topView = ['detail', 'promote_more'].includes(view) ? '' : view;
  document.querySelectorAll('[data-nav]').forEach((el) => {
    el.classList.toggle('active', el.dataset.nav === topView);
  });
}

function updateRouteBadges() {
  const pill = document.getElementById('route-pill');
  const pillText = document.getElementById('route-pill-text');
  const sideSub = document.getElementById('sidebar-route-badge');
  const active = state.routes.find((r) => r.host === state.settings.active_host);
  const label = active
    ? `${active.name}${active.latency_ms ? ` · ${active.latency_ms}ms` : ''}`
    : state.settings.active_host || '未连接';
  if (pillText) pillText.textContent = active ? active.name : '选线路';
  if (sideSub) sideSub.textContent = label;
  if (pill) {
    pill.classList.remove('ok', 'err');
    if (active?.ok || state.settings.active_host) pill.classList.add('ok');
    else pill.classList.add('err');
  }
}

export function navigate(view, params = {}, pushHistory = true) {
  if (viewCache.dlPollTimer) {
    clearInterval(viewCache.dlPollTimer);
    viewCache.dlPollTimer = null;
  }
  if (pushHistory && state.currentRoute) {
    state.navStack.push(state.currentRoute);
    if (state.navStack.length > 30) state.navStack.shift();
  }
  state.currentRoute = { view, params };
  updateActiveNav(view);
  if (mainEl()) mainEl().scrollTop = 0;

  switch (view) {
    case 'home':
      renderHome();
      break;
    case 'promote_more':
      renderPromoteMore(params.id, params.title, params.page || 1);
      break;
    case 'categories':
      renderCategories();
      break;
    case 'weekly':
      renderWeekly();
      break;
    case 'search':
      if (typeof params.query === 'string') {
        viewCache.searchQuery = params.query;
        viewCache.searchPage = 1;
      }
      renderSearch();
      break;
    case 'detail':
      renderDetail(params.id);
      break;
    case 'library':
      if (params.tab) viewCache.libTab = params.tab;
      renderLibrary();
      break;
    case 'settings':
      renderSettings();
      break;
    default:
      renderHome();
  }
}

function goBack() {
  const prev = state.navStack.pop();
  if (prev) {
    navigate(prev.view, prev.params, false);
  } else {
    navigate('home', {}, false);
  }
}

// ============================================================================
// HOME VIEW
// ============================================================================
async function renderHome() {
  setPageTitle('首页', false);
  const el = mainEl();
  el.innerHTML = loadingHtml('正在加载精选漫画…');

  try {
    const [promote, latest] = await Promise.all([
      api.getPromote().catch(() => []),
      api.getLatest(viewCache.homeLatestPage).catch(() => []),
    ]);

    if (!promote.length && !latest.length) {
      el.innerHTML = emptyHtml('暂无数据，请检查网络或切换线路', 'id="home-retry"');
      document.getElementById('home-retry').onclick = () => renderHome();
      return;
    }

    const sectionsHtml = (promote || [])
      .filter((s) => Array.isArray(s.content) && s.content.length > 0)
      .map(
        (sec) => `
        <section class="section">
          <div class="section-head">
            <h2 class="section-title">${esc(sec.title)}</h2>
            ${sec.id ? `<button class="link-btn" data-more-id="${esc(sec.id)}" data-more-title="${esc(sec.title)}">查看更多 →</button>` : ''}
          </div>
          <div class="comic-strip">
            ${sec.content.slice(0, 14).map(comicCardHtml).join('')}
          </div>
        </section>`
      )
      .join('');

    const latestHtml = `
      <section class="section">
        <div class="section-head">
          <h2 class="section-title">最新更新</h2>
          <div style="display:flex;gap:6px">
            <button class="btn sm" id="home-random-btn">随机推荐</button>
          </div>
        </div>
        <div class="comic-grid" id="home-latest-grid">
          ${(latest || []).map(comicCardHtml).join('')}
        </div>
        ${pagerHtml(viewCache.homeLatestPage, (latest || []).length >= 20)}
      </section>
    `;

    el.innerHTML = `
      <div class="mobile-search-bar" style="margin-bottom:14px;display:none" id="mobile-search-wrap">
        <form class="search-hero" id="mobile-search-form" style="margin-bottom:0">
          <input type="search" id="mobile-search-input" placeholder="搜索漫画 / 输入 JM 车牌号…" />
          <button class="btn primary" type="submit">搜索</button>
        </form>
      </div>
      ${sectionsHtml}
      ${latestHtml}
    `;

    if (window.innerWidth <= 768) {
      document.getElementById('mobile-search-wrap').style.display = 'block';
      document.getElementById('mobile-search-form').onsubmit = (e) => {
        e.preventDefault();
        handleQuickSearch(document.getElementById('mobile-search-input').value);
      };
    }

    el.querySelectorAll('[data-more-id]').forEach((btn) => {
      btn.onclick = () =>
        navigate('promote_more', { id: btn.dataset.moreId, title: btn.dataset.moreTitle, page: 1 });
    });

    el.querySelectorAll('[data-page]').forEach((btn) => {
      btn.onclick = () => {
        const p = Number(btn.dataset.page);
        if (p >= 1) {
          viewCache.homeLatestPage = p;
          renderHome();
        }
      };
    });

    document.getElementById('home-random-btn')?.addEventListener('click', async () => {
      try {
        const list = await api.getRandomRecommend();
        if (!list.length) {
          toast('暂无随机推荐');
          return;
        }
        showModal(
          '随机推荐',
          `<div class="comic-grid" style="grid-template-columns:repeat(auto-fill,minmax(120px,1fr))">${list.map(comicCardHtml).join('')}</div>`,
          (body, close) => {
            body.querySelectorAll('[data-open-album]').forEach((card) => {
              card.onclick = () => {
                close();
                navigate('detail', { id: card.dataset.openAlbum });
              };
            });
          }
        );
      } catch (e) {
        toast(`获取失败：${e}`, 'err');
      }
    });
  } catch (err) {
    el.innerHTML = emptyHtml(`加载首页失败：${err}`, 'id="home-retry"');
    document.getElementById('home-retry').onclick = () => renderHome();
  }
}

async function renderPromoteMore(id, title, page = 1) {
  setPageTitle(title || '更多精选', true);
  const el = mainEl();
  el.innerHTML = loadingHtml();
  try {
    const data = await api.getPromoteList(id, page);
    const list = data.list || [];
    el.innerHTML = `
      <div class="comic-grid">${list.map(comicCardHtml).join('')}</div>
      ${pagerHtml(page, list.length >= 20, data.total ? `共 ${data.total} 本` : '')}
    `;
    el.querySelectorAll('[data-page]').forEach((btn) => {
      btn.onclick = () => {
        const p = Number(btn.dataset.page);
        if (p >= 1) renderPromoteMore(id, title, p);
      };
    });
  } catch (err) {
    el.innerHTML = emptyHtml(`加载失败：${err}`, 'id="pm-retry"');
    document.getElementById('pm-retry').onclick = () => renderPromoteMore(id, title, page);
  }
}

// ============================================================================
// CATEGORIES & RANKINGS VIEW
// ============================================================================
async function renderCategories() {
  setPageTitle('分类与排行', false);
  const el = mainEl();
  el.innerHTML = loadingHtml('加载分类中…');

  try {
    if (!viewCache.categoriesData) {
      viewCache.categoriesData = await api.getCategories();
    }
    const cats = viewCache.categoriesData.categories || [];
    const blocks = viewCache.categoriesData.blocks || [];
    const pageData = await api.getCategoryFilter(viewCache.catSlug, viewCache.catOrder, viewCache.catPage);

    const selectedCat = cats.find((c) => (c.slug || '0') === viewCache.catSlug);
    const subs = selectedCat?.sub_categories || [];

    el.innerHTML = `
      <div class="chip-bar scroll-x" id="cat-chips">
        ${cats
          .map((c) => {
            const slug = c.slug || '0';
            return `<button class="chip ${slug === viewCache.catSlug ? 'active' : ''}" data-cat="${esc(slug)}">${esc(c.name)}</button>`;
          })
          .join('')}
      </div>
      ${subs.length ? `
        <div class="chip-bar scroll-x" id="subcat-chips">
          ${subs
            .map((s) => `<button class="chip ${s.slug === viewCache.catSlug ? 'active' : ''}" data-cat="${esc(s.slug)}">${esc(s.name)}</button>`)
            .join('')}
        </div>` : ''}
      <div class="chip-bar scroll-x" id="sort-chips">
        ${SORT_OPTIONS.map(
          (o) => `<button class="chip ${o.id === viewCache.catOrder ? 'active' : ''}" data-order="${o.id}">${o.label}</button>`
        ).join('')}
        ${blocks.length ? `<button class="chip" id="open-tag-blocks">主题标签 ▾</button>` : ''}
      </div>

      ${(pageData.content || []).length
        ? `<div class="comic-grid">${pageData.content.map(comicCardHtml).join('')}</div>
           ${pagerHtml(viewCache.catPage, pageData.content.length >= 20, pageData.total ? `共 ${pageData.total} 本` : '')}`
        : emptyHtml('该分类暂无漫画')}
    `;

    el.querySelectorAll('[data-cat]').forEach((btn) => {
      btn.onclick = () => {
        viewCache.catSlug = btn.dataset.cat;
        viewCache.catPage = 1;
        renderCategories();
      };
    });
    el.querySelectorAll('[data-order]').forEach((btn) => {
      btn.onclick = () => {
        viewCache.catOrder = btn.dataset.order;
        viewCache.catPage = 1;
        renderCategories();
      };
    });
    el.querySelectorAll('[data-page]').forEach((btn) => {
      btn.onclick = () => {
        const p = Number(btn.dataset.page);
        if (p >= 1) {
          viewCache.catPage = p;
          renderCategories();
        }
      };
    });

    document.getElementById('open-tag-blocks')?.addEventListener('click', () => {
      const html = blocks
        .map(
          (b) => `
          <div style="margin-bottom:14px">
            <div style="font-weight:600;margin-bottom:6px;font-size:13px">${esc(b.title)}</div>
            <div class="tag-group">
              ${(b.content || []).map((t) => `<button class="tag-pill" data-tag-q="${esc(t)}">${esc(t)}</button>`).join('')}
            </div>
          </div>`
        )
        .join('');
      showModal('热门主题标签', html, (body, close) => {
        body.querySelectorAll('[data-tag-q]').forEach((b) => {
          b.onclick = () => {
            close();
            navigate('search', { query: b.dataset.tagQ });
          };
        });
      });
    });
  } catch (err) {
    el.innerHTML = emptyHtml(`加载分类失败：${err}`, 'id="cat-retry"');
    document.getElementById('cat-retry').onclick = () => renderCategories();
  }
}

// ============================================================================
// WEEKLY VIEW
// ============================================================================
async function renderWeekly() {
  setPageTitle('每周必看', false);
  const el = mainEl();
  el.innerHTML = loadingHtml('加载每周必看…');

  try {
    if (!viewCache.weekData) {
      viewCache.weekData = await api.getWeek();
      if (viewCache.weekData.categories?.length) {
        viewCache.weekId = viewCache.weekData.categories[0].id;
      }
      if (viewCache.weekData.types?.length) {
        viewCache.weekType = viewCache.weekData.types[0].id;
      }
    }
    const wd = viewCache.weekData;
    const listData = viewCache.weekId
      ? await api.getWeekFilter(viewCache.weekId, viewCache.weekType, viewCache.weekPage)
      : { list: [], total: 0 };

    el.innerHTML = `
      <div style="display:flex;flex-wrap:wrap;align-items:center;gap:10px;margin-bottom:14px">
        <select class="input" id="week-select" style="min-width:220px">
          ${(wd.categories || [])
            .map(
              (c) => `<option value="${esc(c.id)}" ${c.id === viewCache.weekId ? 'selected' : ''}>${esc(c.time || c.title || `第 ${c.id} 期`)}</option>`
            )
            .join('')}
        </select>
        <div class="chip-bar" style="margin-bottom:0">
          ${(wd.types || [])
            .map(
              (t) => `<button class="chip ${t.id === viewCache.weekType ? 'active' : ''}" data-wtype="${esc(t.id)}">${esc(t.title)}</button>`
            )
            .join('')}
        </div>
      </div>
      ${(listData.list || []).length
        ? `<div class="comic-grid">${listData.list.map(comicCardHtml).join('')}</div>
           ${pagerHtml(viewCache.weekPage, listData.list.length >= 20, listData.total ? `共 ${listData.total} 本` : '')}`
        : emptyHtml('本期暂无推荐')}
    `;

    document.getElementById('week-select').onchange = (e) => {
      viewCache.weekId = e.target.value;
      viewCache.weekPage = 1;
      renderWeekly();
    };
    el.querySelectorAll('[data-wtype]').forEach((btn) => {
      btn.onclick = () => {
        viewCache.weekType = btn.dataset.wtype;
        viewCache.weekPage = 1;
        renderWeekly();
      };
    });
    el.querySelectorAll('[data-page]').forEach((btn) => {
      btn.onclick = () => {
        const p = Number(btn.dataset.page);
        if (p >= 1) {
          viewCache.weekPage = p;
          renderWeekly();
        }
      };
    });
  } catch (err) {
    el.innerHTML = emptyHtml(`加载每周必看失败：${err}`, 'id="week-retry"');
    document.getElementById('week-retry').onclick = () => renderWeekly();
  }
}

// ============================================================================
// SEARCH VIEW
// ============================================================================
function parseJmId(text) {
  const cleaned = String(text || '').trim().replace(/^jm/i, '');
  return /^\d{4,9}$/.test(cleaned) ? cleaned : null;
}

function handleQuickSearch(raw) {
  const q = String(raw || '').trim();
  if (!q) return;
  const directId = parseJmId(q);
  if (directId) {
    navigate('detail', { id: directId });
  } else {
    navigate('search', { query: q });
  }
}

async function renderSearch() {
  setPageTitle('搜索', false);
  const el = mainEl();

  if (!viewCache.hotTags.length) {
    api.getHotTags().then((tags) => {
      viewCache.hotTags = tags || [];
      if (state.currentRoute.view === 'search' && !viewCache.searchQuery) renderSearch();
    }).catch(() => {});
  }

  const q = viewCache.searchQuery.trim();
  const directId = parseJmId(q);

  el.innerHTML = `
    <form class="search-hero" id="search-main-form">
      <input type="search" id="search-main-input" value="${esc(q)}" placeholder="输入关键词、作者、标签，或直接输入 JM 车牌号…" />
      <button class="btn primary" type="submit">搜索</button>
    </form>
    ${directId ? `
      <div class="panel" style="display:flex;align-items:center;justify-content:space-between;padding:12px 16px">
        <span>检测到 JM 车牌号 <strong>JM${esc(directId)}</strong></span>
        <button class="btn primary sm" id="search-direct-btn">直达详情 →</button>
      </div>` : ''}
    <div id="search-body"></div>
  `;

  document.getElementById('search-main-form').onsubmit = (e) => {
    e.preventDefault();
    const val = document.getElementById('search-main-input').value.trim();
    viewCache.searchQuery = val;
    viewCache.searchPage = 1;
    renderSearch();
  };
  document.getElementById('search-direct-btn')?.addEventListener('click', () => {
    navigate('detail', { id: directId });
  });

  const body = document.getElementById('search-body');

  if (!q) {
    body.innerHTML = `
      ${state.searchHistory.length ? `
        <div class="section">
          <div class="section-head">
            <h3 class="section-title">搜索历史</h3>
            <button class="link-btn" id="clear-sh-btn">清空</button>
          </div>
          <div class="chip-bar">
            ${state.searchHistory.map((h) => `<button class="chip" data-sq="${esc(h)}">${esc(h)}</button>`).join('')}
          </div>
        </div>` : ''}
      ${viewCache.hotTags.length ? `
        <div class="section">
          <div class="section-head"><h3 class="section-title">热门搜索</h3></div>
          <div class="chip-bar">
            ${viewCache.hotTags.map((t) => `<button class="chip" data-sq="${esc(t)}">${esc(t)}</button>`).join('')}
          </div>
        </div>` : ''}
    `;
    document.getElementById('clear-sh-btn')?.addEventListener('click', async () => {
      await api.clearSearchHistory();
      state.searchHistory = [];
      renderSearch();
    });
    body.querySelectorAll('[data-sq]').forEach((b) => {
      b.onclick = () => {
        viewCache.searchQuery = b.dataset.sq;
        viewCache.searchPage = 1;
        renderSearch();
      };
    });
    return;
  }

  body.innerHTML = loadingHtml(`正在搜索「${q}」…`);
  try {
    const res = await api.search(q, viewCache.searchOrder, viewCache.searchPage, 0);
    api.getSearchHistory().then((h) => (state.searchHistory = h)).catch(() => {});

    if (res.redirect_aid && /^\d+$/.test(res.redirect_aid)) {
      navigate('detail', { id: res.redirect_aid });
      return;
    }

    body.innerHTML = `
      <div class="chip-bar scroll-x">
        ${SORT_OPTIONS.map(
          (o) => `<button class="chip ${o.id === viewCache.searchOrder ? 'active' : ''}" data-sord="${o.id}">${o.label}</button>`
        ).join('')}
      </div>
      ${(res.content || []).length
        ? `<div class="comic-grid">${res.content.map(comicCardHtml).join('')}</div>
           ${pagerHtml(viewCache.searchPage, res.content.length >= 20, res.total ? `共 ${res.total} 条结果` : '')}`
        : emptyHtml(`未找到与「${q}」相关的漫画`)}
    `;
    body.querySelectorAll('[data-sord]').forEach((b) => {
      b.onclick = () => {
        viewCache.searchOrder = b.dataset.sord;
        viewCache.searchPage = 1;
        renderSearch();
      };
    });
    body.querySelectorAll('[data-page]').forEach((b) => {
      b.onclick = () => {
        const p = Number(b.dataset.page);
        if (p >= 1) {
          viewCache.searchPage = p;
          renderSearch();
        }
      };
    });
  } catch (err) {
    body.innerHTML = emptyHtml(`搜索失败：${err}`, 'id="search-retry"');
    document.getElementById('search-retry').onclick = () => renderSearch();
  }
}

// ============================================================================
// COMIC DETAIL VIEW
// ============================================================================
async function renderDetail(albumId) {
  setPageTitle(`JM${albumId}`, true);
  const el = mainEl();
  el.innerHTML = loadingHtml('正在获取漫画详情…');

  let album;
  try {
    album = await api.getAlbum(albumId);
  } catch (err) {
    el.innerHTML = emptyHtml(`获取漫画详情失败：${err}`, 'id="det-retry"');
    document.getElementById('det-retry').onclick = () => renderDetail(albumId);
    return;
  }

  setPageTitle(album.name || `JM${albumId}`, true);
  const hist = findHistory(album.id);
  const bookmarked = isBookmarked(album.id);
  const series = Array.isArray(album.series) && album.series.length > 0
    ? album.series
    : [{ id: String(album.id), name: '全一话', sort: '1' }];
  let reverseChapters = false;

  const renderChapterGrid = () => {
    const list = reverseChapters ? [...series].reverse() : series;
    return list
      .map((ch) => {
        const dl = findDownloadedChapter(album.id, ch.id);
        const isLast = hist && String(hist.chapter_id) === String(ch.id);
        return `
          <div class="chapter-btn ${isLast ? 'read' : ''}" data-read-ch="${esc(ch.id)}">
            <span style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap">${esc(ch.name || `第 ${ch.sort} 话`)}</span>
            <button class="icon-btn" style="width:26px;height:26px;font-size:12px" data-dl-ch="${esc(ch.id)}" data-dl-name="${esc(ch.name || `第 ${ch.sort} 话`)}" title="${dl ? '已下载离线' : '下载本话'}">
              ${dl ? '✓' : '↓'}
            </button>
          </div>`;
      })
      .join('');
  };

  el.innerHTML = `
    <div class="detail-hero">
      <img class="detail-cover" src="${esc(coverUrl(album.id, album.addtime))}" alt="${esc(album.name)}" />
      <div class="detail-meta">
        <h2 class="detail-title">${esc(album.name)}</h2>
        <div class="detail-stats">
          <button class="tag-pill" id="copy-jm-id">JM${esc(album.id)} (复制)</button>
          <span>浏览 ${esc(album.total_views || '0')}</span>
          <span>爱心 ${esc(album.likes || '0')}</span>
          <span>${album.total_photos || 0} 页</span>
          <span>评论 ${esc(album.comment_total || '0')}</span>
          ${album.addtime ? `<span>更新 ${esc(formatTs(album.addtime))}</span>` : ''}
        </div>
        ${album.author?.length ? `
          <div class="tag-group"><span class="tag-label">作者</span>
            ${album.author.map((a) => `<button class="tag-pill" data-tag-search="${esc(a)}">${esc(a)}</button>`).join('')}
          </div>` : ''}
        ${album.works?.length ? `
          <div class="tag-group"><span class="tag-label">作品</span>
            ${album.works.map((w) => `<button class="tag-pill" data-tag-search="${esc(w)}">${esc(w)}</button>`).join('')}
          </div>` : ''}
        ${album.actors?.length ? `
          <div class="tag-group"><span class="tag-label">角色</span>
            ${album.actors.map((a) => `<button class="tag-pill" data-tag-search="${esc(a)}">${esc(a)}</button>`).join('')}
          </div>` : ''}
        ${album.tags?.length ? `
          <div class="tag-group"><span class="tag-label">标签</span>
            ${album.tags.map((t) => `<button class="tag-pill" data-tag-search="${esc(t)}">${esc(t)}</button>`).join('')}
          </div>` : ''}
        ${album.description ? `<p class="detail-desc">${esc(album.description)}</p>` : ''}

        <div class="detail-actions">
          <button class="btn primary" id="det-read-btn">
            ${hist ? `继续阅读 (${esc(hist.chapter_name || '')} P${hist.page})` : '开始阅读'}
          </button>
          <button class="btn" id="det-local-fav">${bookmarked ? '★ 已加本地书架' : '☆ 加入本地书架'}</button>
          <button class="btn" id="det-cloud-fav">${album.is_favorite ? '♥ 云端已收藏' : '♡ 云端收藏'}</button>
          <button class="btn" id="det-like-btn">${album.liked ? '👍 已赞' : '👍 点赞'}</button>
          <button class="btn" id="det-dl-all">离线下载全部 (${series.length})</button>
        </div>
      </div>
    </div>

    <section class="section">
      <div class="section-head">
        <h3 class="section-title">章节目录 (${series.length})</h3>
        ${series.length > 1 ? `<button class="link-btn" id="det-rev-ch">倒序 / 正序</button>` : ''}
      </div>
      <div class="chapter-grid" id="det-ch-grid">${renderChapterGrid()}</div>
    </section>

    <section class="section" id="det-comments-sec">
      <div class="section-head">
        <h3 class="section-title">评论区 (${esc(album.comment_total || '0')})</h3>
      </div>
      <div id="det-comments-root">${loadingHtml('加载评论…')}</div>
    </section>

    ${album.related_list?.length ? `
      <section class="section">
        <div class="section-head"><h3 class="section-title">相关推荐</h3></div>
        <div class="comic-grid">${album.related_list.map(comicCardHtml).join('')}</div>
      </section>` : ''}
  `;

  document.getElementById('copy-jm-id').onclick = () => {
    const idText = String(album.id);
    if (navigator.clipboard?.writeText) {
      navigator.clipboard.writeText(idText).then(() => toast(`已复制 JM${idText}`, 'ok')).catch(() => fallbackCopy(idText));
    } else {
      fallbackCopy(idText);
    }
  };
  function fallbackCopy(txt) {
    const ta = document.createElement('textarea');
    ta.value = txt;
    ta.style.position = 'fixed';
    ta.style.opacity = '0';
    document.body.appendChild(ta);
    ta.select();
    try {
      document.execCommand('copy');
      toast(`已复制 JM${txt}`, 'ok');
    } catch {
      toast(`JM${txt}`);
    }
    ta.remove();
  }

  el.querySelectorAll('[data-tag-search]').forEach((b) => {
    b.onclick = () => navigate('search', { query: b.dataset.tagSearch });
  });

  const launchReader = (chId, page = 1) => {
    openReader({
      album,
      chapterId: chId,
      initialPage: page,
      onOpenComments: (aid) => openCommentsModal(aid),
    });
  };

  document.getElementById('det-read-btn').onclick = () => {
    if (hist) launchReader(hist.chapter_id, hist.page || 1);
    else launchReader(series[0].id, 1);
  };

  document.getElementById('det-local-fav').onclick = async (e) => {
    const [added, list] = await api.toggleBookmark(
      album.id,
      album.name,
      (album.author || []).join(' / '),
      ''
    );
    state.bookmarks = list;
    e.target.textContent = added ? '★ 已加本地书架' : '☆ 加入本地书架';
    toast(added ? '已加入本地书架' : '已移出本地书架', 'ok');
  };

  document.getElementById('det-cloud-fav').onclick = async (e) => {
    if (!state.auth) {
      toast('请先在设置中登录账号以同步云端收藏');
      openLoginModal();
      return;
    }
    try {
      const res = await api.toggleFavorite(album.id);
      const added = res.action_type !== 'remove';
      e.target.textContent = added ? '♥ 云端已收藏' : '♡ 云端收藏';
      toast(res.msg || (added ? '已收藏到云端' : '已取消云端收藏'), 'ok');
      if (added) {
        openMoveToFolderModal(album.id);
      }
    } catch (err) {
      toast(`收藏失败：${err}`, 'err');
    }
  };

  document.getElementById('det-like-btn').onclick = async (e) => {
    try {
      const res = await api.likeComic(album.id);
      e.target.textContent = '👍 已赞';
      toast(res.msg || '点赞成功', 'ok');
    } catch (err) {
      toast(`点赞失败：${err}`, 'err');
    }
  };

  const bindChapterGridEvents = () => {
    const grid = document.getElementById('det-ch-grid');
    grid.querySelectorAll('[data-read-ch]').forEach((row) => {
      row.onclick = (e) => {
        if (e.target.closest('[data-dl-ch]')) return;
        launchReader(row.dataset.readCh, 1);
      };
    });
    grid.querySelectorAll('[data-dl-ch]').forEach((btn) => {
      btn.onclick = async (e) => {
        e.stopPropagation();
        try {
          await api.enqueueDownload(
            album.id,
            btn.dataset.dlCh,
            album.name,
            btn.dataset.dlName,
            (album.author || []).join(' / ')
          );
          state.downloads = await api.listDownloads();
          toast(`开始离线下载：${btn.dataset.dlName}`, 'ok');
        } catch (err) {
          toast(`下载启动失败：${err}`, 'err');
        }
      };
    });
  };

  bindChapterGridEvents();

  document.getElementById('det-rev-ch')?.addEventListener('click', () => {
    reverseChapters = !reverseChapters;
    document.getElementById('det-ch-grid').innerHTML = renderChapterGrid();
    bindChapterGridEvents();
  });

  document.getElementById('det-dl-all').onclick = async () => {
    toast(`已加入 ${series.length} 话离线下载队列`, 'ok');
    for (const ch of series) {
      await api
        .enqueueDownload(
          album.id,
          ch.id,
          album.name,
          ch.name || `第 ${ch.sort} 话`,
          (album.author || []).join(' / ')
        )
        .catch(() => {});
    }
    state.downloads = await api.listDownloads();
  };

  loadCommentsInto(document.getElementById('det-comments-root'), album.id, 1);
}

// ============================================================================
// COMMENTS COMPONENT (Detail & Reader Drawer)
// ============================================================================
async function loadCommentsInto(container, aid, page = 1) {
  if (!container) return;
  container.innerHTML = loadingHtml('加载评论…');
  try {
    const data = await api.getComments(aid, page, 'manhua');
    const list = data.list || [];

    container.innerHTML = `
      <form class="comment-box" id="cmt-form-${aid}">
        <textarea id="cmt-input-${aid}" placeholder="${state.auth ? '写下你的评论…' : '登录后可发表评论'}"></textarea>
        <button class="btn primary" type="submit">发送</button>
      </form>
      ${list.length
        ? list
            .map(
              (c) => `
          <div class="comment-item">
            <div class="comment-head">
              <span class="comment-user">${esc(c.nickname || c.username || '匿名')}</span>
              <span class="comment-time">${esc(c.addtime)}</span>
            </div>
            <div class="comment-body">${c.content}</div>
            <div style="display:flex;gap:10px;margin-top:8px;font-size:12px;color:var(--text-muted)">
              <button class="link-btn" style="padding:2px 6px" data-vote-cid="${esc(c.cid)}">👍 ${esc(c.likes || '0')}</button>
              <button class="link-btn" style="padding:2px 6px" data-reply-cid="${esc(c.cid)}" data-reply-user="${esc(c.nickname || c.username)}">回复</button>
              ${state.auth && state.auth.uid === c.uid ? `<button class="link-btn" style="padding:2px 6px;color:var(--err)" data-del-cid="${esc(c.cid)}">删除</button>` : ''}
            </div>
            ${c.replies?.length ? `
              <div class="comment-replies">
                ${c.replies
                  .map(
                    (r) => `
                  <div>
                    <span class="comment-user" style="font-size:12px">${esc(r.nickname || r.username)}</span>
                    <span class="comment-time" style="margin-left:6px">${esc(r.addtime)}</span>
                    <div class="comment-body" style="font-size:12.5px;margin-top:2px">${r.content}</div>
                  </div>`
                  )
                  .join('')}
              </div>` : ''}
          </div>`
            )
            .join('')
        : emptyHtml('暂无评论，来抢沙发吧')}
      ${pagerHtml(page, list.length >= 10, data.total ? `共 ${data.total} 条` : '')}
    `;

    let replyTarget = null;
    const input = document.getElementById(`cmt-input-${aid}`);
    document.getElementById(`cmt-form-${aid}`).onsubmit = async (e) => {
      e.preventDefault();
      if (!state.auth) {
        openLoginModal();
        return;
      }
      const text = input.value.trim();
      if (!text) return;
      try {
        const res = await api.postComment(aid, text, replyTarget);
        toast(res.msg || '评论已发送', 'ok');
        loadCommentsInto(container, aid, 1);
      } catch (err) {
        toast(`发送失败：${err}`, 'err');
      }
    };

    container.querySelectorAll('[data-reply-cid]').forEach((b) => {
      b.onclick = () => {
        replyTarget = b.dataset.replyCid;
        input.placeholder = `回复 @${b.dataset.replyUser}：`;
        input.focus();
      };
    });
    container.querySelectorAll('[data-vote-cid]').forEach((b) => {
      b.onclick = async () => {
        if (!state.auth) return openLoginModal();
        try {
          const r = await api.voteComment(b.dataset.voteCid);
          toast(r.msg || '已点赞', 'ok');
        } catch (err) {
          toast(`操作失败：${err}`, 'err');
        }
      };
    });
    container.querySelectorAll('[data-del-cid]').forEach((b) => {
      b.onclick = async () => {
        try {
          await api.deleteComment(b.dataset.delCid);
          toast('评论已删除', 'ok');
          loadCommentsInto(container, aid, page);
        } catch (err) {
          toast(`删除失败：${err}`, 'err');
        }
      };
    });
    container.querySelectorAll('[data-page]').forEach((b) => {
      b.onclick = () => {
        const p = Number(b.dataset.page);
        if (p >= 1) loadCommentsInto(container, aid, p);
      };
    });
  } catch (err) {
    container.innerHTML = emptyHtml(`加载评论失败：${err}`);
  }
}

function openCommentsModal(aid) {
  showModal('评论区', `<div id="modal-cmt-body"></div>`, (body) => {
    loadCommentsInto(body.querySelector('#modal-cmt-body'), aid, 1);
  });
}

// ============================================================================
// LIBRARY VIEW (Local Bookshelf / Cloud Favorites / History / Offline Downloads)
// ============================================================================
async function renderLibrary() {
  setPageTitle('书架与离线', false);
  const el = mainEl();
  const tab = viewCache.libTab;

  el.innerHTML = `
    <div class="chip-bar">
      <button class="chip ${tab === 'bookmarks' ? 'active' : ''}" data-ltab="bookmarks">本地书架 (${state.bookmarks.length})</button>
      <button class="chip ${tab === 'cloud' ? 'active' : ''}" data-ltab="cloud">云端收藏夹</button>
      <button class="chip ${tab === 'history' ? 'active' : ''}" data-ltab="history">阅读历史 (${state.history.length})</button>
      <button class="chip ${tab === 'downloads' ? 'active' : ''}" data-ltab="downloads">离线下载 (${state.downloads.length})</button>
    </div>
    <div id="lib-body"></div>
  `;

  el.querySelectorAll('[data-ltab]').forEach((b) => {
    b.onclick = () => {
      viewCache.libTab = b.dataset.ltab;
      renderLibrary();
    };
  });

  const body = document.getElementById('lib-body');

  if (tab === 'bookmarks') {
    state.bookmarks = await api.getBookmarks().catch(() => state.bookmarks);
    if (!state.bookmarks.length) {
      body.innerHTML = emptyHtml('本地书架为空，可在漫画详情页一键加入书架');
      return;
    }
    body.innerHTML = `<div class="comic-grid">${state.bookmarks.map(comicCardHtml).join('')}</div>`;
  } else if (tab === 'cloud') {
    if (!state.auth) {
      body.innerHTML = `
        <div class="empty-state">
          <p>登录 JM 账号后即可管理云端收藏夹与同步书架</p>
          <button class="btn primary" id="lib-login-btn">立即登录</button>
        </div>`;
      document.getElementById('lib-login-btn').onclick = () => openLoginModal(() => renderLibrary());
      return;
    }
    body.innerHTML = loadingHtml('加载云端收藏…');
    try {
      const data = await api.getFavorites(viewCache.favPage, viewCache.favFolderId, 'mr');
      const folders = data.folder_list || [];
      body.innerHTML = `
        <div class="section-head">
          <div class="chip-bar" style="margin-bottom:0">
            <button class="chip ${viewCache.favFolderId === '' ? 'active' : ''}" data-fid="">全部收藏 (${data.total || 0})</button>
            ${folders
              .map(
                (f) => `<button class="chip ${viewCache.favFolderId === f.fid ? 'active' : ''}" data-fid="${esc(f.fid)}">${esc(f.name)}</button>`
              )
              .join('')}
          </div>
          <div style="display:flex;gap:6px">
            <button class="btn sm" id="fav-add-folder">＋ 新建夹</button>
            ${viewCache.favFolderId ? `<button class="btn sm danger" id="fav-del-folder">删除当前夹</button>` : ''}
          </div>
        </div>
        ${(data.list || []).length
          ? `<div class="comic-grid">${data.list.map(comicCardHtml).join('')}</div>
             ${pagerHtml(viewCache.favPage, data.list.length >= 20, `共 ${data.total || 0} 本`)}`
          : emptyHtml('该收藏夹暂无漫画')}
      `;
      body.querySelectorAll('[data-fid]').forEach((b) => {
        b.onclick = () => {
          viewCache.favFolderId = b.dataset.fid;
          viewCache.favPage = 1;
          renderLibrary();
        };
      });
      document.getElementById('fav-add-folder')?.addEventListener('click', () => {
        showModal(
          '新建云端收藏夹',
          `<input class="input" id="new-fname" placeholder="输入收藏夹名称" style="width:100%;margin-bottom:12px" />
           <button class="btn primary" id="new-fsubmit" style="width:100%">创建</button>`,
          (mb, close) => {
            mb.querySelector('#new-fsubmit').onclick = async () => {
              const name = mb.querySelector('#new-fname').value.trim();
              if (!name) return;
              try {
                await api.manageFavoriteFolder('add', '', name, null);
                close();
                toast('已创建收藏夹', 'ok');
                renderLibrary();
              } catch (err) {
                toast(`创建失败：${err}`, 'err');
              }
            };
          }
        );
      });
      document.getElementById('fav-del-folder')?.addEventListener('click', async () => {
        try {
          await api.manageFavoriteFolder('del', viewCache.favFolderId, '', null);
          viewCache.favFolderId = '';
          toast('已删除收藏夹', 'ok');
          renderLibrary();
        } catch (err) {
          toast(`删除失败：${err}`, 'err');
        }
      });
      body.querySelectorAll('[data-page]').forEach((b) => {
        b.onclick = () => {
          const p = Number(b.dataset.page);
          if (p >= 1) {
            viewCache.favPage = p;
            renderLibrary();
          }
        };
      });
    } catch (err) {
      body.innerHTML = emptyHtml(`云端收藏加载失败：${err}`);
    }
  } else if (tab === 'history') {
    state.history = await api.getHistory().catch(() => state.history);
    body.innerHTML = `
      <div class="section-head">
        <span style="color:var(--text-muted);font-size:13px">本地阅读记录（点击直接续读）</span>
        <div style="display:flex;gap:8px">
          ${state.auth ? `<button class="btn sm" id="sync-cloud-hist">查看云端历史</button>` : ''}
          ${state.history.length ? `<button class="btn sm danger" id="clear-hist-btn">清空历史</button>` : ''}
        </div>
      </div>
      ${state.history.length
        ? state.history
            .map(
              (h) => `
          <div class="list-row">
            <img class="list-thumb" src="${esc(coverUrl(h.album_id, 0))}" alt="" />
            <div class="list-info" style="cursor:pointer" data-open-album="${esc(h.album_id)}">
              <div class="list-title">${esc(h.title || `JM${h.album_id}`)}</div>
              <div class="list-sub">${esc(h.chapter_name || '')} · 读至 P${h.page}/${h.total_pages || '?'} · ${esc(formatTs(h.updated_at))}</div>
            </div>
            <button class="btn sm primary" data-resume-aid="${esc(h.album_id)}" data-resume-chid="${esc(h.chapter_id)}" data-resume-page="${h.page}">续读</button>
            <button class="btn sm" data-del-hist="${esc(h.album_id)}">移除</button>
          </div>`
            )
            .join('')
        : emptyHtml('暂无阅读历史')}
    `;
    document.getElementById('clear-hist-btn')?.addEventListener('click', async () => {
      await api.clearHistory();
      state.history = [];
      renderLibrary();
    });
    document.getElementById('sync-cloud-hist')?.addEventListener('click', async () => {
      try {
        const w = await api.getWatchList(1);
        showModal(
          '云端阅读历史',
          w.list?.length
            ? `<div class="comic-grid" style="grid-template-columns:repeat(auto-fill,minmax(120px,1fr))">${w.list.map(comicCardHtml).join('')}</div>`
            : emptyHtml('云端暂无历史'),
          (mb, close) => {
            mb.querySelectorAll('[data-open-album]').forEach((c) => {
              c.onclick = () => {
                close();
                navigate('detail', { id: c.dataset.openAlbum });
              };
            });
          }
        );
      } catch (err) {
        toast(`获取云端历史失败：${err}`, 'err');
      }
    });
    body.querySelectorAll('[data-del-hist]').forEach((b) => {
      b.onclick = async () => {
        state.history = await api.removeHistory(b.dataset.delHist);
        renderLibrary();
      };
    });
    body.querySelectorAll('[data-resume-aid]').forEach((b) => {
      b.onclick = async () => {
        const aid = b.dataset.resumeAid;
        const chId = b.dataset.resumeChid;
        const page = Number(b.dataset.resumePage) || 1;
        try {
          const album = await api.getAlbum(aid);
          openReader({ album, chapterId: chId, initialPage: page, onOpenComments: openCommentsModal });
        } catch {
          // Offline fallback if downloaded
          const h = findHistory(aid);
          openReader({
            album: { id: aid, name: h?.title || `JM${aid}`, author: [h?.author || ''], series: [{ id: chId, name: h?.chapter_name || '离线章节', sort: '1' }] },
            chapterId: chId,
            initialPage: page,
          });
        }
      };
    });
  } else if (tab === 'downloads') {
    const paintDownloads = async () => {
      state.downloads = await api.listDownloads().catch(() => state.downloads);
      if (state.currentRoute.view !== 'library' || viewCache.libTab !== 'downloads') return;
      if (!state.downloads.length) {
        body.innerHTML = emptyHtml('暂无离线下载，可在漫画详情页下载章节以便无网阅读');
        return;
      }
      body.innerHTML = state.downloads
        .map((d) => {
          const pct = d.total_pages ? Math.round((d.downloaded_pages / d.total_pages) * 100) : 0;
          const statusLabel = {
            queued: '排队中',
            downloading: `下载中 ${d.downloaded_pages}/${d.total_pages}`,
            completed: `已离线 (${d.total_pages} 页)`,
            failed: `失败：${d.error || ''}`,
          }[d.status] || d.status;
          return `
            <div class="list-row">
              <img class="list-thumb" src="${esc(coverUrl(d.album_id, 0))}" alt="" />
              <div class="list-info">
                <div class="list-title">${esc(d.album_title)} — ${esc(d.chapter_title)}</div>
                <div class="list-sub">${esc(statusLabel)}</div>
                ${d.status === 'downloading' ? `<div class="progress-track"><div class="progress-fill" style="width:${pct}%"></div></div>` : ''}
              </div>
              ${d.status === 'completed' ? `<button class="btn sm primary" data-off-read="${esc(d.album_id)}::${esc(d.chapter_id)}">离线阅读</button>` : ''}
              <button class="btn sm danger" data-off-del="${esc(d.album_id)}::${esc(d.chapter_id)}">删除</button>
            </div>`;
        })
        .join('');

      body.querySelectorAll('[data-off-read]').forEach((b) => {
        b.onclick = () => {
          const [aid, chId] = b.dataset.offRead.split('::');
          const d = state.downloads.find((x) => x.album_id === aid && x.chapter_id === chId);
          if (!d) return;
          openReader({
            album: {
              id: d.album_id,
              name: d.album_title,
              author: [d.author],
              series: [{ id: d.chapter_id, name: d.chapter_title, sort: '1' }],
            },
            chapterId: d.chapter_id,
            initialPage: 1,
          });
        };
      });
      body.querySelectorAll('[data-off-del]').forEach((b) => {
        b.onclick = async () => {
          const [aid, chId] = b.dataset.offDel.split('::');
          state.downloads = await api.deleteDownload(aid, chId);
          toast('已删除离线章节', 'ok');
          paintDownloads();
        };
      });
    };
    await paintDownloads();
    viewCache.dlPollTimer = setInterval(() => {
      if (state.downloads.some((d) => d.status === 'downloading' || d.status === 'queued')) {
        paintDownloads();
      }
    }, 1500);
  }
}

// ============================================================================
// SETTINGS, ROUTES & ACCOUNT VIEW
// ============================================================================
async function renderSettings() {
  setPageTitle('设置', false);
  const el = mainEl();
  const [cacheBytes, cdnStatus] = await Promise.all([
    api.getCacheSize().catch(() => 0),
    api.getCdnStatus().catch(() => state.cdnStatus || []),
  ]);
  state.cdnStatus = cdnStatus || [];
  const pMode = state.settings.proxy_mode || 'auto';
  const conc = Number(state.settings.image_concurrency || 10);

  el.innerHTML = `
    <div class="panel">
      <h3 class="panel-title">账号</h3>
      ${state.auth
        ? `<div class="setting-row">
             <div>
               <div style="font-weight:650">${esc(state.auth.username)} ${state.auth.level_name ? `· ${esc(state.auth.level_name)}` : ''}</div>
               <div class="setting-desc">UID ${esc(state.auth.uid)} · J币 ${state.auth.coin || 0} · 收藏 ${esc(state.auth.favorites || '0')}/${esc(state.auth.favorite_max || '0')}</div>
             </div>
             <button class="btn sm danger" id="set-logout-btn">退出登录</button>
           </div>`
        : `<div class="setting-row">
             <div>
               <div>未登录</div>
               <div class="setting-desc">登录可同步云端收藏夹、云端历史与发表评论（免登录可正常看漫与本地收藏下载）</div>
             </div>
             <button class="btn primary sm" id="set-login-btn">登录账号</button>
           </div>`}
    </div>

    <div class="panel">
      <h3 class="panel-title">并发加速与图片性能</h3>
      <div class="setting-row">
        <div>
          <div>Rust 后台多并发下载数</div>
          <div class="setting-desc">同时在多个图床镜像间并发拉取与拼图还原（默认 10 并发 + 2.2s 对冲竞速）</div>
        </div>
        <div class="chip-bar" style="margin-bottom:0">
          ${[4, 8, 10, 16]
            .map(
              (n) => `<button class="chip ${conc === n ? 'active' : ''}" data-set-conc="${n}">${n} 并发</button>`
            )
            .join('')}
        </div>
      </div>
      <div class="setting-row">
        <div>
          <div>阅读章节自动预加载</div>
          <div class="setting-desc">进入章节及翻页时在 Rust 后台提前预取后 12 页至内存缓存</div>
        </div>
        <button class="chip ${state.settings.auto_preload ? 'active' : ''}" id="set-preload-toggle">
          ${state.settings.auto_preload ? '已开启' : '已关闭'}
        </button>
      </div>
    </div>

    <div class="panel">
      <div class="section-head" style="margin-bottom:10px">
        <h3 class="panel-title" style="margin:0">多 CDN 图床镜像池 (${state.cdnStatus.length})</h3>
        <button class="btn sm" id="set-reset-cdn">重置镜像状态</button>
      </div>
      <div>
        ${state.cdnStatus
          .map(
            (m) => `
          <div class="route-row">
            <div>
              <div style="font-weight:600;font-size:13px">${esc(m.origin.replace(/^https?:\/\//, ''))}</div>
              <div class="setting-desc">
                ${m.healthy ? '健康' : '冷却中'} · 平均 ${m.avg_latency_ms}ms · 成功 ${m.successes} / 失败 ${m.failures}
              </div>
            </div>
            <span style="font-size:12px;color:${m.healthy ? 'var(--ok)' : 'var(--err)'}">${m.healthy ? '● 可用' : '● 降级'}</span>
          </div>`
          )
          .join('')}
      </div>
    </div>

    <div class="panel">
      <div class="section-head" style="margin-bottom:10px">
        <h3 class="panel-title" style="margin:0">API 线路与测速</h3>
        <button class="btn sm" id="set-probe-btn">重新测速</button>
      </div>
      <div id="set-routes-list">
        ${state.routes.length
          ? state.routes
              .map(
                (r) => `
            <div class="route-row ${r.host === state.settings.active_host ? 'active' : ''}">
              <div>
                <div style="font-weight:600">${esc(r.name)} <span style="font-size:12px;color:var(--text-muted)">${esc(r.host)}</span></div>
                <div class="setting-desc">
                  ${r.ok ? `API ${r.latency_ms}ms${r.image_latency_ms ? ` · 图床 ${r.image_latency_ms}ms` : ''}` : '不可达 / 未测速'}
                </div>
              </div>
              <button class="btn sm ${r.host === state.settings.active_host ? 'primary' : ''}" data-pick-host="${esc(r.host)}" data-pick-imghost="${esc(r.img_host || '')}">
                ${r.host === state.settings.active_host ? '当前使用' : '切换'}
              </button>
            </div>`
              )
              .join('')
          : `<div class="setting-desc">暂无线路列表，点击「重新测速」自动发现可用线路</div>`}
      </div>

      ${state.shunts.length ? `
        <div class="setting-row">
          <div>
            <div>图源分流</div>
            <div class="setting-desc">当前主图床：${esc(state.settings.img_host || '自动')}</div>
          </div>
          <select class="input" id="set-shunt-select">
            ${state.shunts
              .map((s) => `<option value="${s.key}" ${Number(s.key) === Number(state.settings.app_img_shunt) ? 'selected' : ''}>${esc(s.title)}</option>`)
              .join('')}
          </select>
        </div>` : ''}
    </div>

    <div class="panel">
      <h3 class="panel-title">阅读与外观</h3>
      <div class="setting-row">
        <div>
          <div>主题风格</div>
          <div class="setting-desc">暗夜、护眼纸感或纯净浅色</div>
        </div>
        <div class="chip-bar" style="margin-bottom:0">
          ${THEME_ORDER.map(
            (t) => `<button class="chip ${state.settings.theme === t ? 'active' : ''}" data-set-theme="${t}">${THEME_NAMES[t]}</button>`
          ).join('')}
        </div>
      </div>
      <div class="setting-row">
        <div>
          <div>默认阅读模式</div>
          <div class="setting-desc">条漫连续下拉或单页左右翻页</div>
        </div>
        <div class="chip-bar" style="margin-bottom:0">
          <button class="chip ${state.settings.read_mode === 'vertical' ? 'active' : ''}" data-set-rmode="vertical">条漫下拉</button>
          <button class="chip ${state.settings.read_mode === 'horizontal' ? 'active' : ''}" data-set-rmode="horizontal">单页翻页</button>
        </div>
      </div>
    </div>

    <div class="panel">
      <h3 class="panel-title">网络代理与缓存</h3>
      <div class="setting-row" style="flex-wrap:wrap">
        <div>
          <div>代理模式</div>
          <div class="setting-desc">当前生效：${esc(state.effectiveProxy || '直连（未检测到代理）')}</div>
        </div>
        <div class="chip-bar" style="margin-bottom:0">
          <button class="chip ${pMode === 'auto' ? 'active' : ''}" data-set-pmode="auto">自动检测系统代理</button>
          <button class="chip ${pMode === 'manual' ? 'active' : ''}" data-set-pmode="manual">手动指定</button>
          <button class="chip ${pMode === 'direct' ? 'active' : ''}" data-set-pmode="direct">强制直连</button>
        </div>
      </div>
      ${pMode === 'manual' ? `
        <div class="setting-row" style="flex-wrap:wrap">
          <div style="flex:1;min-width:180px">
            <div>手动代理地址</div>
            <div class="setting-desc">支持 http:// 或 socks5://，例如 http://127.0.0.1:7877</div>
          </div>
          <div style="display:flex;gap:8px;align-items:center">
            <input class="input" id="set-proxy-input" value="${esc(state.settings.proxy_url || '')}" placeholder="http://127.0.0.1:7877" style="width:210px" />
            <button class="btn sm primary" id="set-proxy-save">应用</button>
          </div>
        </div>` : ''}
      <div class="setting-row">
        <div>
          <div>图片磁盘缓存</div>
          <div class="setting-desc">当前已占用 ${esc(formatBytes(cacheBytes))}（不含离线下载；内存 LRU 最高 64 MB）</div>
        </div>
        <button class="btn sm danger" id="set-clear-cache">清理缓存</button>
      </div>
    </div>

    <div class="panel">
      <h3 class="panel-title">关于</h3>
      <div class="setting-desc">
        天堂 · JMComic3 v2.1.12 纯净 Rust 重构版（Rust 核心 + Tauri v2 跨平台）<br/>
        包名：com.a7m3p9xv.t6qk2z9.app · 无广告 · 无游戏/电影板块 · 多 CDN 并发容灾 · 本地多线程拼图还原
      </div>
    </div>
  `;

  document.getElementById('set-login-btn')?.addEventListener('click', () => openLoginModal(() => renderSettings()));
  document.getElementById('set-logout-btn')?.addEventListener('click', async () => {
    await api.logout().catch(() => {});
    state.auth = null;
    toast('已退出登录', 'ok');
    renderSettings();
  });

  el.querySelectorAll('[data-set-conc]').forEach((b) => {
    b.onclick = async () => {
      const n = Number(b.dataset.setConc);
      const saved = await api.setConcurrency(n);
      state.settings.image_concurrency = saved;
      toast(`并发数已调整为 ${saved}`, 'ok');
      renderSettings();
    };
  });

  document.getElementById('set-preload-toggle').onclick = async () => {
    state.settings.auto_preload = !state.settings.auto_preload;
    await api.saveSettings(state.settings).catch(() => {});
    toast(state.settings.auto_preload ? '已开启阅读后台预加载' : '已关闭阅读后台预加载', 'ok');
    renderSettings();
  };

  document.getElementById('set-reset-cdn').onclick = async () => {
    state.cdnStatus = await api.resetCdnHealth();
    toast('已重置所有 CDN 镜像健康状态', 'ok');
    renderSettings();
  };

  document.getElementById('set-probe-btn').onclick = async (e) => {
    e.target.disabled = true;
    e.target.textContent = '测速中…';
    try {
      const cfg = await api.discoverRoutes(true);
      state.routes = cfg.routes || [];
      const best = state.routes.find((r) => r.ok);
      if (best && !state.settings.active_host) {
        state.settings.active_host = best.host;
        if (best.img_host) state.settings.img_host = best.img_host;
      }
      updateRouteBadges();
      toast('线路测速完成', 'ok');
    } catch (err) {
      toast(`测速失败：${err}`, 'err');
    }
    renderSettings();
  };

  el.querySelectorAll('[data-pick-host]').forEach((b) => {
    b.onclick = async () => {
      try {
        const setting = await api.selectRoute(b.dataset.pickHost, b.dataset.pickImghost || null);
        state.settings.active_host = b.dataset.pickHost;
        if (setting?.img_host) state.settings.img_host = setting.img_host;
        if (setting?.app_shunts) state.shunts = setting.app_shunts;
        updateRouteBadges();
        toast(`已切换线路：${b.dataset.pickHost}`, 'ok');
        renderSettings();
      } catch (err) {
        toast(`切换线路失败：${err}`, 'err');
      }
    };
  });

  document.getElementById('set-shunt-select')?.addEventListener('change', async (e) => {
    const val = Number(e.target.value);
    try {
      const setting = await api.setImgShunt(val);
      state.settings.app_img_shunt = val;
      if (setting?.img_host) state.settings.img_host = setting.img_host;
      toast('图源已切换', 'ok');
      renderSettings();
    } catch (err) {
      toast(`切换失败：${err}`, 'err');
    }
  });

  el.querySelectorAll('[data-set-theme]').forEach((b) => {
    b.onclick = async () => {
      applyTheme(b.dataset.setTheme);
      await api.saveSettings(state.settings).catch(() => {});
      renderSettings();
    };
  });

  el.querySelectorAll('[data-set-rmode]').forEach((b) => {
    b.onclick = async () => {
      state.settings.read_mode = b.dataset.setRmode;
      await api.saveSettings(state.settings).catch(() => {});
      toast('已更新阅读模式', 'ok');
      renderSettings();
    };
  });

  el.querySelectorAll('[data-set-pmode]').forEach((b) => {
    b.onclick = async () => {
      const mode = b.dataset.setPmode;
      state.settings.proxy_mode = mode;
      if (mode !== 'manual') {
        try {
          const eff = await api.setProxyConfig(mode, state.settings.proxy_url || '');
          state.effectiveProxy = eff;
          toast(eff ? `已切换为：${eff}` : '已切换为直连', 'ok');
        } catch (err) {
          toast(`代理设置失败：${err}`, 'err');
        }
      }
      renderSettings();
    };
  });

  document.getElementById('set-proxy-save')?.addEventListener('click', async () => {
    const val = document.getElementById('set-proxy-input').value.trim();
    try {
      const eff = await api.setProxyConfig('manual', val);
      state.settings.proxy_mode = 'manual';
      state.settings.proxy_url = val;
      state.effectiveProxy = eff;
      toast(eff ? `代理已生效：${eff}` : '已切换为直连', 'ok');
      const cfg = await api.discoverRoutes(false);
      state.routes = cfg.routes || [];
      updateRouteBadges();
      renderSettings();
    } catch (err) {
      toast(`代理设置失败：${err}`, 'err');
    }
  });

  document.getElementById('set-clear-cache').onclick = async () => {
    await api.clearCache();
    toast('内存与磁盘图片缓存已清理', 'ok');
    renderSettings();
  };
}

function openLoginModal(onSuccess) {
  showModal(
    '登录 JM 账号',
    `
      <form id="login-form" style="display:flex;flex-direction:column;gap:10px">
        <input class="input" id="login-user" placeholder="用户名 / 邮箱" required />
        <input class="input" id="login-pass" type="password" placeholder="密码" required />
        <button class="btn primary" type="submit" id="login-submit">登录</button>
      </form>
    `,
    (body, close) => {
      body.querySelector('#login-form').onsubmit = async (e) => {
        e.preventDefault();
        const btn = body.querySelector('#login-submit');
        btn.disabled = true;
        btn.textContent = '登录中…';
        try {
          const info = await api.login(
            body.querySelector('#login-user').value.trim(),
            body.querySelector('#login-pass').value
          );
          state.auth = info;
          close();
          toast(`欢迎回来，${info.username}`, 'ok');
          if (onSuccess) onSuccess();
        } catch (err) {
          btn.disabled = false;
          btn.textContent = '登录';
          toast(`登录失败：${err}`, 'err');
        }
      };
    }
  );
}

async function openMoveToFolderModal(aid) {
  try {
    const fav = await api.getFavorites(1, '', 'mr');
    const folders = fav.folder_list || [];
    if (!folders.length) return;
    showModal(
      '移动到收藏夹',
      `<div style="display:flex;flex-direction:column;gap:8px">
        ${folders.map((f) => `<button class="btn" data-mv-fid="${esc(f.fid)}" data-mv-name="${esc(f.name)}">${esc(f.name)}</button>`).join('')}
      </div>`,
      (body, close) => {
        body.querySelectorAll('[data-mv-fid]').forEach((b) => {
          b.onclick = async () => {
            await api.manageFavoriteFolder('move', b.dataset.mvFid, b.dataset.mvName, aid);
            close();
            toast(`已移入「${b.dataset.mvName}」`, 'ok');
          };
        });
      }
    );
  } catch {}
}

// ============================================================================
// BOOTSTRAP & GLOBAL EVENTS
// ============================================================================
async function init() {
  await initApiOrigin();

  // Global delegated click handler for comic cards
  const mc = document.getElementById('main-content');
  mc.addEventListener('click', (e) => {
    const card = e.target.closest('[data-open-album]');
    if (card) {
      navigate('detail', { id: card.dataset.openAlbum });
    }
  });

  // Global capture-phase image load & automatic retry for covers/thumbnails
  mc.addEventListener(
    'load',
    (e) => {
      const img = e.target;
      if (img && img.tagName === 'IMG') {
        img.closest('.comic-cover-wrap')?.classList.add('img-done');
      }
    },
    true
  );
  mc.addEventListener(
    'error',
    (e) => {
      const img = e.target;
      if (!img || img.tagName !== 'IMG') return;
      const retries = Number(img.dataset.retries || '0');
      if (retries >= 3) {
        img.closest('.comic-cover-wrap')?.classList.add('img-done');
        return;
      }
      if (!img.dataset.baseSrc) img.dataset.baseSrc = img.src;
      img.dataset.retries = String(retries + 1);
      const delay = [600, 1500, 3000][retries] || 2000;
      setTimeout(() => {
        if (!document.body.contains(img)) return;
        const base = img.dataset.baseSrc || img.src;
        const sep = base.includes('?') ? '&' : '?';
        img.src = `${base}${sep}_r=${Date.now()}`;
      }, delay);
    },
    true
  );

  // Navigation buttons
  document.querySelectorAll('[data-nav]').forEach((btn) => {
    btn.onclick = () => navigate(btn.dataset.nav, {});
  });
  backBtn().onclick = goBack;

  // Quick search
  document.getElementById('quick-search-form').onsubmit = (e) => {
    e.preventDefault();
    const inp = document.getElementById('quick-search-input');
    handleQuickSearch(inp.value);
  };

  // Route pill -> jump to Settings
  document.getElementById('route-pill').onclick = () => navigate('settings');

  // Theme cycle button
  document.getElementById('theme-cycle-btn').onclick = async () => {
    const nextIdx = (THEME_ORDER.indexOf(state.settings.theme) + 1) % THEME_ORDER.length;
    applyTheme(THEME_ORDER[nextIdx]);
    await api.saveSettings(state.settings).catch(() => {});
  };

  // Load persisted state & auto-discover fastest route (streamlined mod startup!)
  try {
    const boot = await api.bootstrap();
    if (boot.settings) Object.assign(state.settings, boot.settings);
    state.auth = boot.auth || null;
    state.bookmarks = boot.bookmarks || [];
    state.history = boot.history || [];
    state.downloads = boot.downloads || [];
    state.searchHistory = boot.search_history || [];
    state.routes = boot.routes || [];
    state.shunts = boot.shunts || [];
    state.effectiveProxy = boot.effective_proxy || null;
    state.cdnStatus = boot.cdn_status || [];
    applyTheme(state.settings.theme);
    updateRouteBadges();
  } catch (err) {
    toast(`初始化异常：${err}`, 'err');
  }

  navigate('home', {}, false);
}

window.addEventListener('DOMContentLoaded', init);
