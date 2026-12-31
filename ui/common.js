'use strict';
// Оверлей поверх игры выключен вместе с OVERLAY в src/app/stage.rs.
const OVERLAY = false;
// Язык страницы и перевод надписей, которые собираются в коде. По-русски словарь не подключён, и текст остаётся как есть.
const LANG = document.documentElement.lang;
const T = (s, ...args) => { let i = 0; return (window.TONGUE_ON ? TR(s) : s).replace(/\{\}/g, () => args[i++]); };
// Связь страницы с браузером и общие мелочи интерфейса.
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
      const need = [`1rem 'Alegreya Sans'`, `700 1rem 'Alegreya Sans'`, `1rem ${f}`].flatMap(x => [document.fonts.load(x, 'Ж'), document.fonts.load(x, 'V')]);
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
  lock: 'M6 11h12v9H6zM9 11V8a3 3 0 0 1 6 0v3', unlock: 'M6 11h12v9H6zM9 11V7a3 3 0 0 1 5.800-1', side: 'M4 5h16v14H4zM9 5v14', folder: 'M4 6h6l2 2.500h8V19H4z', newdir: 'M4 6h6l2 2.500h8V19H4zM12 11.500v5M9.500 14h5',
  chevron: 'M10 8l4 4-4 4', narrow: 'M13 7l-5 5 5 5M18 7l-5 5 5 5', widen: 'M6 7l5 5-5 5M11 7l5 5-5 5', dock: 'M4 5h16v14H4zM4 9h16M12 17v-5M9.500 14l2.500-2.500 2.500 2.500',
  camera: 'M4 7h11v10H4zM15 11l5-3v8l-5-3', place: 'M12 21c-4-5-6-8-6-11a6 6 0 0 1 12 0c0 3-2 6-6 11zM12 8a2 2 0 1 0 0 4 2 2 0 0 0 0-4z', file: 'M6 4h8l4 4v12H6zM14 4v4h4', screen: 'M4 5h16v11H4zM9 20h6M12 16v4',
  menu: 'M12 4.700a.8.8 0 1 0 .01 0zM12 11.200a.8.8 0 1 0 .01 0zM12 17.700a.8.8 0 1 0 .01 0z', down: 'M12 4v11M7.500 11l4.500 4.500L16.500 11M5 20h14',
  back: 'M14 5l-7 7 7 7', forward: 'M10 5l7 7-7 7', reload: 'M19 12a7 7 0 1 1-2-5m2-3v4h-4', plus: 'M12 5v14M5 12h14',
  close: 'M7 7l10 10M17 7L7 17', star: 'M12 4l2.3 5.2 5.7.6-4.3 3.8 1.3 5.6-5-3-5 3 1.3-5.6L4 9.8l5.7-.6z',
  voice: 'M12 4a3 3 0 0 1 3 3v4a3 3 0 0 1-6 0V7a3 3 0 0 1 3-3zM6 11a6 6 0 0 0 12 0M12 17v3', page: 'M4 6h9M8.500 4v2M6 6c.8 4 3 6.500 6 8M11 6c-.8 4-3 6.500-6 8M13 20l4-9 4 9M14.500 17h5',
  read: 'M4 10v4h3l5 4V6L7 10zM16 9a4 4 0 0 1 0 6M18 6.500a8 8 0 0 1 0 11', gear: 'M12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6zM12 3v3M12 18v3M3 12h3M18 12h3M5.600 5.600l2.100 2.100M16.300 16.300l2.100 2.100M5.600 18.400l2.100-2.100M16.300 7.700l2.100-2.100',
  mute: 'M4 10v4h3l5 4V6L7 10zM16 10l4 4M20 10l-4 4', panel: 'M4 5h16v14H4zM15 5v14', shield: 'M12 3l7 3v5c0 5-3 8-7 10-4-2-7-5-7-10V6z', shieldok: 'M12 3l7 3v5c0 5-3 8-7 10-4-2-7-5-7-10V6zM9 11.500l2.200 2.200L15.500 9', pip: 'M4 5h16v14H4zM12 12h6v5h-6z', bell: 'M6 16V11a6 6 0 0 1 12 0v5l1.500 2h-15zM10 20.500h4', mask: 'M4 8c3-1.500 5-1 8 .5C15 7 17 6.500 20 8c0 5-2 8-5 8-1.500 0-2-1.500-3-1.500S10.500 16 9 16c-3 0-5-3-5-8zM8 11h2M14 11h2', min: 'M6 12h12', max: 'M7 7h10v10H7z', unmax: 'M9 9V6h9v9h-3M6 9h9v9H6z', select: 'M5 7h14M5 12h8M5 17h5M16 13v7M13 16.500h6',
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
    if (e.clientY < 5 && !max()) return go('top');
    // Перетаскивание начинается с движения, чтобы не мешать двойному щелчку.
    const x = e.screenX, y = e.screenY;
    const move = m => { if (Math.abs(m.screenX - x) + Math.abs(m.screenY - y) > 4) { end(); go('drag'); } };
    const end = () => { removeEventListener('mousemove', move); removeEventListener('mouseup', end); };
    addEventListener('mousemove', move); addEventListener('mouseup', end);
  });
  addEventListener('dblclick', e => { if (empty(e)) go('max'); });
  addEventListener('mousemove', e => { document.body.style.cursor = e.clientY < 5 && !max() && empty(e) ? 'ns-resize' : ''; });
}
// В панелях браузера меню движка нужно только там, где есть текст: вырезать, вставить, скопировать.
if (/\/(shell|panel|strip|side|loose|card)\.html/.test(location.pathname)) addEventListener('contextmenu', e => {
  if (!e.target.closest('input,textarea') && !String(getSelection())) e.preventDefault();
});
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
