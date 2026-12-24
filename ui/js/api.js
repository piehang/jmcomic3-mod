// Tauri v2 IPC wrapper & jmimg:// image URL builder

const invoke = (cmd, args = {}) => {
  const tauri = window.__TAURI__;
  if (!tauri || !tauri.core || !tauri.core.invoke) {
    return Promise.reject(new Error('Tauri runtime unavailable'));
  }
  return tauri.core.invoke(cmd, args);
};

let imgOrigin = 'http://jmimg.localhost';

export async function initApiOrigin() {
  try {
    imgOrigin = await invoke('get_img_origin');
  } catch {
    imgOrigin = 'http://jmimg.localhost';
  }
  return imgOrigin;
}

export function coverUrl(albumId, updateAt = 0) {
  return `${imgOrigin}/cover/${encodeURIComponent(albumId)}?v=${encodeURIComponent(updateAt || 0)}`;
}

export function chapterPageUrl(aid, scrambleId, page, rawUrl) {
  return `${imgOrigin}/page/${encodeURIComponent(aid)}/${encodeURIComponent(scrambleId || 220980)}/${encodeURIComponent(page)}?url=${encodeURIComponent(rawUrl)}`;
}

export function offlinePageUrl(albumId, chapterId, filename) {
  return `${imgOrigin}/offline/${encodeURIComponent(albumId)}/${encodeURIComponent(chapterId)}/${encodeURIComponent(filename)}`;
}

export const api = {
  bootstrap: () => invoke('bootstrap'),
  discoverRoutes: (testImage = false) => invoke('discover_routes', { testImage }),
  selectRoute: (host, imgHost = null) => invoke('select_route', { host, imgHost }),
  getSetting: () => invoke('get_setting'),
  saveSettings: (settings) => invoke('save_settings', { settings }),
  setProxy: (proxyUrl) => invoke('set_proxy', { proxyUrl }),
  setProxyConfig: (proxyMode, proxyUrl) => invoke('set_proxy_config', { proxyMode, proxyUrl }),
  setConcurrency: (concurrency) => invoke('set_concurrency', { concurrency }),
  getCdnStatus: () => invoke('get_cdn_status'),
  resetCdnHealth: () => invoke('reset_cdn_health'),
  prefetchChapterWindow: (aid, scrambleId, pages, currentPage) =>
    invoke('prefetch_chapter_window', {
      aid: String(aid),
      scrambleId: Number(scrambleId || 220980),
      pages,
      currentPage: Number(currentPage || 1),
    }),
  setImgShunt: (shunt) => invoke('set_img_shunt', { shunt }),
  getCacheSize: () => invoke('get_cache_size'),
  clearCache: () => invoke('clear_cache'),

  // Browse & Discovery
  getPromote: () => invoke('get_promote'),
  getPromoteList: (id, page = 1) => invoke('get_promote_list', { id: String(id), page }),
  getLatest: (page = 1) => invoke('get_latest', { page }),
  getRandomRecommend: () => invoke('get_random_recommend'),
  getCategories: () => invoke('get_categories'),
  getCategoryFilter: (categorySlug, order = 'mr', page = 1) =>
    invoke('get_category_filter', { categorySlug: String(categorySlug || '0'), order, page }),
  getWeek: () => invoke('get_week'),
  getWeekFilter: (id, weekType = 'manga', page = 1) =>
    invoke('get_week_filter', { id: String(id), weekType, page }),
  getHotTags: () => invoke('get_hot_tags'),
  search: (query, order = 'mr', page = 1, mainTag = 0) =>
    invoke('search', { query, order, page, mainTag }),

  // Detail & Reader
  getAlbum: (id) => invoke('get_album', { id: String(id) }),
  getChapter: (id) => invoke('get_chapter', { id: String(id) }),
  likeComic: (id) => invoke('like_comic', { id: String(id) }),

  // Comments
  getComments: (aid, page = 1, mode = 'manhua') =>
    invoke('get_comments', { aid: String(aid), page, mode }),
  postComment: (aid, comment, replyCid = null) =>
    invoke('post_comment', { aid: String(aid), comment, replyCid }),
  voteComment: (cid) => invoke('vote_comment', { cid: String(cid) }),
  deleteComment: (cid) => invoke('delete_comment', { cid: String(cid) }),

  // Auth & Cloud Library
  login: (username, password) => invoke('login', { username, password }),
  logout: () => invoke('logout'),
  getFavorites: (page = 1, folderId = '', order = 'mr') =>
    invoke('get_favorites', { page, folderId: String(folderId || ''), order }),
  toggleFavorite: (aid) => invoke('toggle_favorite', { aid: String(aid) }),
  manageFavoriteFolder: (op, folderId = '', folderName = '', aid = null) =>
    invoke('manage_favorite_folder', { op, folderId: String(folderId || ''), folderName, aid }),
  getWatchList: (page = 1) => invoke('get_watch_list', { page }),
  updateWatchList: (id) => invoke('update_watch_list', { id: String(id) }),

  // Local Library & Downloads
  getHistory: () => invoke('get_history'),
  saveHistory: (item) => invoke('save_history', { item }),
  removeHistory: (albumId) => invoke('remove_history', { albumId: String(albumId) }),
  clearHistory: () => invoke('clear_history'),
  getBookmarks: () => invoke('get_bookmarks'),
  toggleBookmark: (albumId, title, author, folder = '') =>
    invoke('toggle_bookmark', { albumId: String(albumId), title, author, folder }),
  getSearchHistory: () => invoke('get_search_history'),
  clearSearchHistory: () => invoke('clear_search_history'),
  listDownloads: () => invoke('list_downloads'),
  enqueueDownload: (albumId, chapterId, albumTitle, chapterTitle, author) =>
    invoke('enqueue_download', {
      albumId: String(albumId),
      chapterId: String(chapterId),
      albumTitle,
      chapterTitle,
      author,
    }),
  deleteDownload: (albumId, chapterId) =>
    invoke('delete_download', { albumId: String(albumId), chapterId: String(chapterId) }),
};
