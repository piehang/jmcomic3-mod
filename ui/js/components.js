// Reusable minimalist UI components

import { coverUrl } from './api.js';

export function esc(str) {
  return String(str ?? '')
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&#39;');
}

export function toast(msg, kind = 'info') {
  const root = document.getElementById('toast-root');
  if (!root) return;
  const el = document.createElement('div');
  el.className = `toast ${kind}`;
  el.textContent = msg;
  root.appendChild(el);
  setTimeout(() => {
    el.style.opacity = '0';
    el.style.transition = 'opacity 0.2s';
    setTimeout(() => el.remove(), 220);
  }, 2400);
}

export function showModal(title, bodyHtml, onMount) {
  const root = document.getElementById('modal-root');
  if (!root) return;
  root.classList.remove('hidden');
  root.innerHTML = `
    <div class="modal-card" role="dialog" aria-modal="true">
      <div class="modal-head">
        <h3 class="modal-title">${esc(title)}</h3>
        <button class="icon-btn" id="modal-close-btn" title="关闭">✕</button>
      </div>
      <div class="modal-body">${bodyHtml}</div>
    </div>
  `;
  const close = () => {
    root.classList.add('hidden');
    root.innerHTML = '';
  };
  root.onclick = (e) => {
    if (e.target === root) close();
  };
  const closeBtn = document.getElementById('modal-close-btn');
  if (closeBtn) closeBtn.onclick = close;
  if (onMount) onMount(root.querySelector('.modal-body'), close);
  return close;
}

export function loadingHtml(text = '加载中…') {
  return `<div class="empty-state"><div class="spinner"></div><div>${esc(text)}</div></div>`;
}

export function emptyHtml(text = '暂无内容', retryAttr = '') {
  return `<div class="empty-state"><p>${esc(text)}</p>${retryAttr ? `<button class="btn sm" ${retryAttr}>重试</button>` : ''}</div>`;
}

export function comicCardHtml(item) {
  const id = String(item.id || item.album_id || '');
  const title = item.name || item.title || `JM${id}`;
  const author = item.author || '';
  const cat = item.category?.title || '';
  const upd = item.update_at || 0;
  return `
    <article class="comic-card" data-open-album="${esc(id)}">
      <div class="comic-cover-wrap">
        <img class="comic-cover" src="${esc(coverUrl(id, upd))}" alt="${esc(title)}" loading="lazy" decoding="async" />
        ${cat ? `<span class="comic-badge">${esc(cat)}</span>` : ''}
        <span class="comic-id-badge">JM${esc(id)}</span>
      </div>
      <div class="comic-title" title="${esc(title)}">${esc(title)}</div>
      ${author ? `<div class="comic-author">${esc(author)}</div>` : ''}
    </article>
  `;
}

export function pagerHtml(page, hasNext, totalText = '') {
  return `
    <div class="pager">
      <button class="btn sm" data-page="${page - 1}" ${page <= 1 ? 'disabled' : ''}>上一页</button>
      <span class="pager-info">第 ${page} 页${totalText ? ` · ${esc(totalText)}` : ''}</span>
      <button class="btn sm" data-page="${page + 1}" ${!hasNext ? 'disabled' : ''}>下一页</button>
    </div>
  `;
}

export function formatBytes(bytes) {
  if (!bytes || bytes < 1024) return `${bytes || 0} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  if (bytes < 1024 * 1024 * 1024) return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
  return `${(bytes / 1024 / 1024 / 1024).toFixed(2)} GB`;
}

export function formatTs(ts) {
  const n = Number(ts);
  if (!n) return String(ts || '');
  const d = new Date(n > 1e12 ? n : n * 1000);
  if (Number.isNaN(d.getTime())) return String(ts);
  const pad = (x) => String(x).padStart(2, '0');
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
}
