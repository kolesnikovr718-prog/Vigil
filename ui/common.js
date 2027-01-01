'use strict';
const MAC = navigator.platform.startsWith('Mac');
// Язык страницы и перевод надписей, которые собираются в коде. По-русски словарь не подключён, и текст остаётся как есть.
const LANG = document.documentElement.lang;
const T = (s, ...args) => { let i = 0; return (window.TONGUE_ON ? TR(s) : s).replace(/\{\}/g, () => args[i++]); };
// Связь страницы с браузером и общие мелочи интерфейса.
// Ошибки страницы собирает автотест интерфейса.
window.__faults = [];
for (const n of ['error', 'unhandledrejection']) addEventListener(n, e => { if (window.__faults.length < 20 && !(e.target instanceof Element)) window.__faults.push('ошибка: ' + String(e.reason?.message || e.message || e.reason).slice(0, 200)); });
const vigil = (() => {
  let next = 1;
  const wait = new Map(), subs = {};
  let theme = 0;
  return {
    call(cmd, args = {}) {
      const id = next++;
      return new Promise((ok, fail) => {
        wait.set(id, [ok, fail]);
        window.ipc.postMessage(JSON.stringify({ id, cmd, args }));
      });
    },
    reply(id, ok, value) {
      const w = wait.get(id);
      wait.delete(id);
      if (w) ok ? w[0](value) : w[1](new Error(value));
    },
    listen(name, f) { (subs[name] ||= []).push(f); },
    on(name, data) {
      if (name === 'theme') {
        // Новая тема загружается заранее, а потом проявляется поверх старой.
        // Настройки могут меняться подряд, поэтому побеждает последняя, в каком бы порядке ни пришли ответы.
        const mine = theme = data, all = () => [...document.querySelectorAll('link[href*="/theme.css"]')];
        const link = all()[0].cloneNode();
        link.removeAttribute('id');
        link.href = '/theme.css?' + data;
        link.media = 'not all';
        link.onerror = () => link.remove();
        link.onload = () => {
          link.onload = null;
          if (mine !== theme) return link.remove();
          const swap = () => { if (mine !== theme) return link.remove(); link.media = 'all'; for (const l of all()) if (l !== link && l.media !== 'not all') l.remove(); };
          document.startViewTransition && !document.hidden ? document.startViewTransition(swap) : swap();
        };
        document.head.append(link);
      }
      if (name === 'lang') return location.reload();
      (subs[name] || []).forEach(f => f(data));
    },
    /** Всё нарисовано: шрифты на месте, можно показывать. */
    painted() {
      const f = getComputedStyle(document.documentElement).getPropertyValue('--heading') || 'serif';
      const need = [`1rem ${f}`].flatMap(x => [document.fonts.load(x, 'Ж'), document.fonts.load(x, 'V')]);
      return Promise.race([Promise.all(need), new Promise(r => setTimeout(r, 400))]).catch(() => {}).then(() => this.call('painted')).catch(() => {});
    },
    set(path, to) { return this.call('set', { path, to }); },
  };
})();
window.vigil = vigil;

/** h('button.main', {onclick}, 'текст', узел): текст всегда вставляется как текст, не как разметка. */
function h(spec, props = {}, ...kids) {
  const [tag, ...cls] = spec.split('.');
  const e = document.createElement(tag || 'div');
  if (cls.length) e.className = cls.join(' ');
  for (const [k, v] of Object.entries(props || {})) {
    if (v == null) continue;
    if (k in e && typeof v !== 'string') e[k] = v;
    else if (k in e && ['value', 'title', 'type', 'href', 'id', 'placeholder', 'className'].includes(k)) e[k] = v;
    else e.setAttribute(k, v);
  }
  e.append(...kids.flat().filter(k => k != null && k !== false));
  return e;
}

const ICONS = {
  user: 'M12 4a4 4 0 1 0 0 8 4 4 0 0 0 0-8zM4 20c1-4 4-6 8-6s7 2 8 6', aim: 'M12 5a7 7 0 1 0 0 14 7 7 0 0 0 0-14zM12 2v6M12 16v6M2 12h6M16 12h6', gem: 'M7 4h10l4 6-9 10L3 10zM3 10h18M9 10l3 10 3-10', live: 'M12 10a2 2 0 1 0 0 4 2 2 0 0 0 0-4zM7.500 7.500a6 6 0 0 0 0 9M16.500 7.500a6 6 0 0 1 0 9M5 5a10 10 0 0 0 0 14M19 5a10 10 0 0 1 0 14', up: 'M12 19V5M6 11l6-6 6 6',
  lock: 'M6 11h12v9H6zM9 11V8a3 3 0 0 1 6 0v3', unlock: 'M6 11h12v9H6zM9 11V7a3 3 0 0 1 5.800-1', side: 'M4 5h16v14H4zM9 5v14', folder: 'M4 6h6l2 2.500h8V19H4z', newdir: 'M4 6h6l2 2.500h8V19H4zM12 11.500v5M9.500 14h5',
  chevron: 'M10 8l4 4-4 4', narrow: 'M13 7l-5 5 5 5M18 7l-5 5 5 5', widen: 'M6 7l5 5-5 5M11 7l5 5-5 5', dock: 'M4 5h16v14H4zM4 9h16M12 17v-5M9.500 14l2.500-2.500 2.500 2.500',
  camera: 'M4 7h11v10H4zM15 11l5-3v8l-5-3', place: 'M12 21c-4-5-6-8-6-11a6 6 0 0 1 12 0c0 3-2 6-6 11zM12 8a2 2 0 1 0 0 4 2 2 0 0 0 0-4z', file: 'M6 4h8l4 4v12H6zM14 4v4h4', screen: 'M4 5h16v11H4zM9 20h6M12 16v4',
  menu: 'M12 4.700a.8.8 0 1 0 .01 0zM12 11.200a.8.8 0 1 0 .01 0zM12 17.700a.8.8 0 1 0 .01 0z', down: 'M12 4v11M7.500 11l4.500 4.500L16.500 11M5 20h14',
  back: 'M14 5l-7 7 7 7', forward: 'M10 5l7 7-7 7', reload: 'M19 12a7 7 0 1 1-2-5m2-3v4h-4', plus: 'M12 5v14M5 12h14',
  close: 'M6.500 6.500l11 11M17.500 6.500l-11 11', star: 'M12 4l2.3 5.2 5.7.6-4.3 3.8 1.3 5.6-5-3-5 3 1.3-5.6L4 9.8l5.7-.6z',
  voice: 'M12 4a3 3 0 0 1 3 3v4a3 3 0 0 1-6 0V7a3 3 0 0 1 3-3zM6 11a6 6 0 0 0 12 0M12 17v3', page: 'M4 6h9M8.500 4v2M6 6c.8 4 3 6.500 6 8M11 6c-.8 4-3 6.500-6 8M13 20l4-9 4 9M14.500 17h5',
  read: 'M4 10v4h3l5 4V6L7 10zM16 9a4 4 0 0 1 0 6M18 6.500a8 8 0 0 1 0 11', gear: 'M4 8h8M16 8h4M4 16h4M12 16h8M14 6a2 2 0 1 0 0 4 2 2 0 0 0 0-4zM10 14a2 2 0 1 0 0 4 2 2 0 0 0 0-4z',
  mute: 'M4 10v4h3l5 4V6L7 10zM16 10l4 4M20 10l-4 4', panel: 'M4 5h16v14H4zM15 5v14', shield: 'M12 3l7 3v5c0 5-3 8-7 10-4-2-7-5-7-10V6z', shieldok: 'M12 3l7 3v5c0 5-3 8-7 10-4-2-7-5-7-10V6zM9 11.500l2.200 2.200L15.500 9', pip: 'M4 5h16v14H4zM12 12h6v5h-6z', bell: 'M6 16V11a6 6 0 0 1 12 0v5l1.500 2h-15zM10 20.500h4', mask: 'M4 8c3-1.500 5-1 8 .5C15 7 17 6.500 20 8c0 5-2 8-5 8-1.500 0-2-1.500-3-1.500S10.500 16 9 16c-3 0-5-3-5-8zM8 11h2M14 11h2', min: 'M6 12h12', minus: 'M5 12h14', check: 'M5 12.500l4.500 4.500L19 7.500', grab: 'M5 9h14M5 15h14', brush: 'M19.500 4.500c-4 1.500-7.500 4.500-9.500 8l1.500 1.500c3.500-2 6.500-5.500 8-9.500zM9 13.500c-2.500 0-3.500 1.500-3.500 3.500 0 1.200-.8 2-2 2.500 3.500 1 7.500 0 7.500-4z', search: 'M10.500 4.500a6 6 0 1 0 0 12 6 6 0 0 0 0-12zM15 15l5 5',
  play: 'M8 5.500l10.500 6.500L8 18.500z', pause: 'M8.500 6v12M15.500 6v12', stop: 'M7 7h10v10H7z', sound: 'M4 10v4h3l5 4V6L7 10zM15.500 9.500a3.500 3.500 0 0 1 0 5M18 7a7 7 0 0 1 0 10', clock: 'M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16zM12 8v4.500l3 2',
  game: 'M8 8h8a5 5 0 0 1 4.900 6l-.6 2.500a2 2 0 0 1-3.500.8L15 15H9l-1.800 2.300a2 2 0 0 1-3.500-.8L3.100 14A5 5 0 0 1 8 8zM8.500 10v3M7 11.500h3M15.500 11.500h.01', music: 'M9 17V6l10-2v11M9 17a2.500 2.500 0 1 1-5 0 2.500 2.500 0 0 1 5 0zM19 15a2.500 2.500 0 1 1-5 0 2.500 2.500 0 0 1 5 0z',
  film: 'M4 5h16v14H4zM8 5v14M16 5v14M4 12h16', chat: 'M4 5h16v11h-9l-4 4v-4H4z', work: 'M4 8h16v11H4zM9 8V5h6v3M4 13h16', book: 'M12 7c-2-1.500-4.500-2-8-2v13c3.500 0 6 .5 8 2 2-1.500 4.500-2 8-2V5c-3.500 0-6 .5-8 2zM12 7v13', code: 'M8.500 7l-5 5 5 5M15.500 7l5 5-5 5', cart: 'M3.500 5h2.500l2 10h9.500l2-7H7M9.500 18a1 1 0 1 0 .01 0zM16.500 18a1 1 0 1 0 .01 0z', heart: 'M12 19.500C6 15.500 4 12.500 4 9.500a4 4 0 0 1 8-1 4 4 0 0 1 8 1c0 3-2 6-8 10z', bolt: 'M13 3.500L5.500 13.500H11l-1 7 8-10.500h-5.500z', max: 'M7 7h10v10H7z', unmax: 'M9 9V6h9v9h-3M6 9h9v9H6z', select: 'M5 7h14M5 12h8M5 17h5M16 13v7M13 16.500h6',
};
/** О чём может просить сайт: название и значок. */
const PERMS = {
  camera: ['Камера', 'camera'], microphone: ['Микрофон', 'voice'], location: ['Местоположение', 'place'], notifications: ['Уведомления', 'bell'], clipboard: ['Чтение буфера обмена', 'file'], sensors: ['Датчики движения', 'place'],
  files: ['Изменение файлов на компьютере', 'file'], downloads: ['Несколько загрузок подряд', 'down'], fonts: ['Список установленных шрифтов', 'file'], midi: ['Музыкальные устройства MIDI', 'read'], screens: ['Сведения о мониторах', 'screen'],
};
function icon(name) {
  const NS = 'http://www.w3.org/2000/svg', s = document.createElementNS(NS, 'svg'), p = document.createElementNS(NS, 'path');
  s.setAttribute('viewBox', '0 0 24 24'); s.setAttribute('class', 'icon'); s.setAttribute('aria-hidden', 'true');
  p.setAttribute('d', ICONS[name]); s.append(p);
  return s;
}
/** Понятная пустота: значок, что здесь будет, и кнопка, с которой начать. `to` — адрес или действие. */
function blank(pic, title, text, action, to) {
  const b = action && (typeof to === 'string' ? h('a.btn.main', { href: to }, action) : h('button.btn.main', { type: 'button', onclick: to }, action));
  return h('div.blank', {}, icon(pic), h('b', {}, title), h('span', {}, text), b);
}
/** Адрес, который легко прочесть: сайт ярко, остальное тише. Своим страницам вместо адреса достаётся название. */
function shortUrl(el, url, title) {
  const m = /^(https?:\/\/)([^/?#]+)(.*)$/.exec(url || ''), key = m ? url : title || '';
  if (el.key === key) return;
  el.key = key;
  // Класс, а не :has() в стилях: тот иногда обновлялся с опозданием, и название ложилось поверх адреса.
  const own = !m && /^vigil:/.test(url || '') && !/\/home\.html/.test(url) && title;
  el.parentElement?.classList.toggle('short', !!(m || own));
  if (!m) return el.replaceChildren(own ? h('b', {}, title) : '');
  let rest = m[3];
  try { rest = decodeURI(rest); } catch { }
  el.replaceChildren(h('b', {}, m[2].replace(/^www\./, '')), h('span', {}, rest === '/' ? '' : rest.replace(/\/$/, '')));
}
/** Маленький браузер в цветах темы: по нему выбирают оформление. */
function mockup(t) {
  const [b, s, x, a, g] = t.colors, u = n => [...Array(n)].map(() => h('u'));
  return h('span.mock', { 'aria-hidden': 'true', style: `--mb:${b};--ms:${s};--mx:${x};--ma:${a};--mg:${g}${GAMELOOK.has(t.id) ? `;--mart:var(--art-${t.id})` : ''}` }, h('span.mt', {}, u(3)), h('span.mp', {}, h('em', {}, 'V'), h('b'), h('span.mc', {}, u(3))));
}
const GAMELOOK = new Set(['dota', 'cs', 'poe']);
/** Волна звука: полоски двигаются, пока слышен голос перевода. */
const Wave = () => h('span.wave', { 'aria-hidden': 'true' }, h('i'), h('i'), h('i'), h('i'), h('i'));
const tongues = (from, to) => `${from === 'auto' ? T('Авто') : from.toUpperCase()} → ${to.toUpperCase()}`;
/** Кольцо прогресса. Сколько пройдено, говорит --p от 0 до 1. */
function Ring() {
  const NS = 'http://www.w3.org/2000/svg', s = document.createElementNS(NS, 'svg');
  s.setAttribute('viewBox', '0 0 24 24'); s.setAttribute('class', 'ring'); s.setAttribute('aria-hidden', 'true');
  for (const c of ['way', 'part']) { const o = document.createElementNS(NS, 'circle'); for (const [k, v] of [['cx', 12], ['cy', 12], ['r', 10.5], ['pathLength', 1], ['class', c]]) o.setAttribute(k, v); s.append(o); }
  return s;
}
function iconButton(name, title, onclick, cls = '') {
  return h('button.icon-btn' + (cls && '.' + cls), { title, 'aria-label': title, onclick, type: 'button' }, icon(name));
}
/** Замок в адресной строке. О том, что всё в порядке, говорит только карточка: там сведения от движка. */
function lockLook(b, url) {
  const web = /^https?:/.test(url), open = /^http:\/\//.test(url) && !/^http:\/\/(localhost|127\.|\[::1\])/.test(url);
  b.hidden = !web;
  b.classList.toggle('open', open);
  b.title = open ? 'Соединение не зашифровано. Сведения о сайте' : 'Сведения о сайте';
  b.setAttribute('aria-label', b.title);
  b.firstChild.replaceWith(icon(open ? 'unlock' : 'lock'));
}
/** Окно таскают за пустое место, двойной щелчок разворачивает, верхний край меняет размер. */
function windowDrag(go, max) {
  const empty = e => !e.target.closest('button,input,select,.tab,.pin,.pins,a');
  addEventListener('mousedown', e => {
    if (e.button || !empty(e)) return;
    if (!MAC && e.clientY < 5 && !max()) return go('top');
    // Перетаскивание начинается с движения, чтобы не мешать двойному щелчку.
    const x = e.screenX, y = e.screenY;
    const move = m => { if (Math.abs(m.screenX - x) + Math.abs(m.screenY - y) > 4) { end(); go('drag'); } };
    const end = () => { removeEventListener('mousemove', move); removeEventListener('mouseup', end); };
    addEventListener('mousemove', move); addEventListener('mouseup', end);
  });
  addEventListener('dblclick', e => { if (empty(e)) go('max'); });
  if (!MAC) addEventListener('mousemove', e => { document.body.style.cursor = e.clientY < 5 && !max() && empty(e) ? 'ns-resize' : ''; });
}
// В панелях браузера меню движка нужно только там, где есть текст: вырезать, вставить, скопировать.
if (/\/(shell|panel|strip|side|loose|card)\.html/.test(location.pathname)) addEventListener('contextmenu', e => {
  if (!e.target.closest('input,textarea') && !String(getSelection())) e.preventDefault();
});
// Панели окна принимают цвета открытой игры и щёлкают, если звуки включены. Цвета меняются плавно: см. @property в base.css.
if (/\/(shell|panel|strip|side|menu|card)\.html/.test(location.pathname)) {
  const root = document.documentElement, put = c => ['--bg', '--surface', '--text', '--accent', '--glass', '--on-accent'].forEach((k, i) => c ? root.style.setProperty(k, c[i]) : root.style.removeProperty(k));
  vigil.listen('tint', c => { root.classList.add('tinting'); put(c); });
  vigil.call('tint').then(c => { if (c) put(c); }, () => {});
}
if (/\/(shell|strip|side|menu|card)\.html/.test(location.pathname)) {
  let on = false;
  vigil.listen('state', s => { on = s.chimes; });
  vigil.listen('settings', s => { on = s.theme.sounds; });
  addEventListener('click', e => { if (e.target.closest?.('button') && (on || /menu|card/.test(location.pathname))) vigil.call('click').catch(() => {}); }, true);
}
function mb(b) {
  if (b == null) return '';
  const m = b / 1048576;
  return m >= 1000 ? (m / 1024).toFixed(1).replace('.', LANG === 'ru' ? ',' : '.') + T(' ГБ') : Math.round(m) + T(' МБ');
}
function ago(sec) {
  const d = (Date.now() / 1000 - sec) / 60, f = new Intl.RelativeTimeFormat(LANG, { numeric: 'auto' });
  if (!sec) return '';
  if (d < 60) return f.format(-Math.max(1, Math.round(d)), 'minute');
  if (d < 1440) return f.format(-Math.round(d / 60), 'hour');
  if (d < 43200) return f.format(-Math.round(d / 1440), 'day');
  return new Date(sec * 1000).toLocaleDateString(LANG, { day: 'numeric', month: 'long', year: 'numeric' });
}

/** Значок сайта. Пока он не пришёл или его нет, видна буква. */
function sitePic(b) {
  const host = /^https?:\/\/([^/]+)/.exec(b.url)?.[1] || '', name = host.replace(/^www\./, '') || b.title;
  const el = h('span.sitepic', { 'data-raw': '' }, h('i', {}, (name.match(/[\p{L}\p{N}]/u)?.[0] || '•').toUpperCase()));
  if (host) { const i = h('img', { src: `https://${host}/favicon.ico`, alt: '', loading: 'lazy', referrerpolicy: 'no-referrer', onload: () => { i.classList.add('ok'); el.classList.add('has'); }, onerror: () => i.remove() }); el.append(i); }
  return el;
}
/** Окошко рядом с кнопкой, которая его открыла. Закрывается щелчком мимо, Esc и прокруткой. */
function pop(anchor, cls, ...kids) {
  pop.shut?.();
  const box = h('div.pop' + cls, {}, ...kids), off = new AbortController(), on = { capture: true, signal: off.signal };
  const shut = back => { if (pop.shut !== shut) return; pop.shut = null; off.abort(); box.remove(); anchor.classList.remove('held'); anchor.setAttribute('aria-expanded', 'false'); if (back && anchor.isConnected) anchor.focus(); };
  pop.shut = shut;
  anchor.classList.add('held');
  anchor.setAttribute('aria-expanded', 'true');
  document.body.append(box);
  const put = () => {
    const a = anchor.getBoundingClientRect(), b = box.getBoundingClientRect();
    box.style.left = Math.max(8, Math.min(innerWidth - b.width - 8, cls === '.list' ? a.right - b.width : a.left + a.width / 2 - b.width / 2)) + 'px';
    box.style.top = (a.bottom + 6 + b.height > innerHeight - 8 && a.top - b.height - 6 > 8 ? a.top - b.height - 6 : a.bottom + 6) + 'px';
  };
  put();
  addEventListener('pointerdown', e => { if (!box.contains(e.target) && !anchor.contains(e.target)) shut(); }, on);
  addEventListener('keydown', e => { if (e.key === 'Escape') { e.stopPropagation(); shut(true); } }, on);
  addEventListener('scroll', e => { if (!box.contains(e.target)) shut(); }, on);
  addEventListener('resize', () => shut(), on);
  return shut;
}
/** «⋮» в строке списка: действия видны только тогда, когда они нужны. */
function dots(name, items) {
  const b = iconButton('menu', T('Действия: {}', name), () => {
    if (b.classList.contains('held')) return pop.shut?.();
    const all = items.filter(Boolean).map(([text, f]) => h('button', { type: 'button', role: 'menuitem', onclick: () => { pop.shut?.(); f(b); } }, text));
    pop(b, '.list', all);
    all[0]?.parentNode.setAttribute('role', 'menu');
    all[0]?.focus({ focusVisible: false });
    all[0]?.parentNode.addEventListener('keydown', e => { const d = { ArrowDown: 1, ArrowUp: -1 }[e.key]; if (d) { e.preventDefault(); all[(all.indexOf(document.activeElement) + d + all.length) % all.length].focus(); } });
  }, 'dots');
  b.removeAttribute('title');
  b.setAttribute('aria-haspopup', 'menu');
  return b;
}
/** Несколько источников не ответили по одной причине: говорим об этом один раз. Ошибки приходят как «Источник: причина». */
function trouble(errors, retry, kept) {
  if (!errors?.length) return null;
  const by = new Map();
  for (const e of errors) { const i = e.indexOf(': '), [who, why] = i > 0 ? [e.slice(0, i), e.slice(i + 2)] : ['', e]; by.set(why, [...(by.get(why) || []), who].filter(Boolean)); }
  const down = [...by.keys()].every(w => /^нет связи/.test(w)) && by.size === 1;
  const again = h('button.btn', { type: 'button', onclick: async () => { again.disabled = true; again.textContent = T('Пробую…'); try { await retry(); } finally { again.disabled = false; again.textContent = T('Повторить'); } } }, 'Повторить');
  return h('div.note.neterr', { role: 'status' }, h('div', {}, down ? h('b', {}, 'Нет связи с интернетом') : [...by].map(([why, who]) => h('p', { 'data-raw': '' }, h('b', {}, T(why).replace(/^./, c => c.toUpperCase())), who.length > 0 && h('small', {}, who.join(', ')))),
    kept && h('small', {}, 'Показано сохранённое.')), retry && again);
}
/** Главный цвет значка сайта, чтобы им светился ромб на вкладке. Серым и чёрно-белым значкам достаётся цвет текста: на тёмной теме он белый. */
const shines = new Map();
function shine(src) {
  if (!shines.has(src)) {
    if (shines.size > 300) shines.clear();
    shines.set(src, new Promise(ok => {
      const i = new Image();
      i.onerror = () => ok('');
      i.onload = () => {
        try {
          const c = document.createElement('canvas'), n = c.width = c.height = 24, g = c.getContext('2d', { willReadFrequently: true });
          g.drawImage(i, 0, 0, n, n);
          const d = g.getImageData(0, 0, n, n).data, by = Array.from({ length: 12 }, () => [0, 0, 0, 0]);
          let solid = 0, color = 0;
          for (let k = 0; k < d.length; k += 4) {
            if (d[k + 3] < 120) continue;
            solid++;
            const r = d[k] / 255, gr = d[k + 1] / 255, b = d[k + 2] / 255, hi = Math.max(r, gr, b), lo = Math.min(r, gr, b), v = hi - lo;
            if (v < .09 || v / (hi || 1) < .22) continue;
            const hue = (hi === r ? (gr - b) / v + 6 : hi === gr ? (b - r) / v + 2 : (r - gr) / v + 4) % 6 * 60, w = v + .15, x = by[Math.floor(hue / 30 + .5) % 12];
            color++; x[0] += w; x[1] += Math.cos(hue * Math.PI / 180) * w; x[2] += Math.sin(hue * Math.PI / 180) * w; x[3] += v / (hi || 1) * w;
          }
          if (!solid || color / solid < .08) return ok('');
          const x = by.reduce((a, b) => b[0] > a[0] ? b : a), hue = (Math.atan2(x[2], x[1]) * 180 / Math.PI + 360) % 360;
          // Тёмный цвет осветляется: светиться он должен и на тёмной полосе вкладок.
          ok(`hsl(${Math.round(hue)} ${Math.round(Math.min(95, Math.max(55, x[3] / x[0] * 100)))}% ${hue > 210 && hue < 300 ? 70 : 60}%)`);
        } catch { ok(''); }
      };
      i.src = src;
    }));
  }
  return shines.get(src);
}
/** Значки страниц самого Vigil. */
const OWN = { history: 'clock', bookmarks: 'star', passwords: 'lock', downloads: 'down', settings: 'gear', games: 'game', patches: 'bolt', news: 'file', alerts: 'bell', extensions: 'work', profiles: 'user', tasks: 'dock', import: 'folder', start: 'brush' };
const ownIcon = url => OWN[/^(?:vigil:|https?:\/\/vigil\.localhost).*?\/(\w+)\.html/.exec(url || '')?.[1]] || '';
