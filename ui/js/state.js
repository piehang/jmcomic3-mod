// Global application state

export const THEME_NAMES = {
  dark: '暗夜',
  paper: '护眼纸感',
  light: '纯净浅色',
};

export const THEME_ORDER = ['dark', 'paper', 'light'];

export const state = {
  settings: {
    active_host: '',
    img_host: '',
    app_img_shunt: 1,
    proxy_mode: 'auto',
    proxy_url: '',
    theme: 'dark',
    read_mode: 'vertical',
    reader_width: 100,
    auto_preload: true,
    image_concurrency: 10,
  },
  effectiveProxy: null,
  cdnStatus: [],
  routes: [],
  shunts: [],
  auth: null,
  bookmarks: [],
  history: [],
  downloads: [],
  searchHistory: [],
  navStack: [],
  currentRoute: { view: 'home', params: {} },
};

export function applyTheme(theme) {
  const valid = THEME_ORDER.includes(theme) ? theme : 'dark';
  document.documentElement.setAttribute('data-theme', valid);
  state.settings.theme = valid;
  const lbl = document.getElementById('theme-label');
  if (lbl) lbl.textContent = `主题：${THEME_NAMES[valid]}`;
}

export function isBookmarked(albumId) {
  return state.bookmarks.some((b) => String(b.album_id) === String(albumId));
}

export function findHistory(albumId) {
  return state.history.find((h) => String(h.album_id) === String(albumId)) || null;
}

export function findDownloadedChapter(albumId, chapterId) {
  return (
    state.downloads.find(
      (d) =>
        String(d.album_id) === String(albumId) &&
        String(d.chapter_id) === String(chapterId) &&
        d.status === 'completed'
    ) || null
  );
}
