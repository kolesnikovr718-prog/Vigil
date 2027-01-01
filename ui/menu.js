'use strict';
const menu = document.getElementById('menu');
const go = (cmd, args) => vigil.call(cmd, args).catch(() => {});
let pct = null;
let box = null;
function draw(items) {
  pct = null;
  box = Array.isArray(items) ? null : boxes[items?.kind];
  menu.className = 'menu' + (box ? ' ' + items.kind + 'box' : '');
  menu.setAttribute('role', box === boxes.omni ? 'listbox' : box ? 'dialog' : 'menu');
  if (box) { menu.replaceChildren(...box.make(items).filter(Boolean)); last = ''; return size(); }
  menu.replaceChildren(...(items || []).filter(Boolean).map(i => {
    if (i.sep) return h('hr');
    if (i.head) return h('div.menuhead', i.raw ? { 'data-raw': '' } : {}, i.head);
    if (i.tints) return h('div.tints', { role: 'group', 'aria-label': 'Цвет' }, [...Array(i.tints + (i.none ? 1 : 0)).keys()].map(n => i.none ? n : n + 1).map(n =>
      h('button.tint' + (n ? '.c' + n : '.plain') + (n === i.now ? '.on' : ''), { type: 'button', role: 'menuitemradio', 'aria-checked': String(n === i.now), 'aria-label': n ? T('Цвет {}', n) : T('Без цвета'), onclick: () => go('menu.pick', { value: i.id + n }) })));
    if (i.glyphs) return h('div.glyphs', { role: 'group', 'aria-label': 'Значок' }, i.glyphs.map(n =>
      h('button.glyph' + (n === i.now ? '.on' : ''), { type: 'button', role: 'menuitemradio', 'aria-checked': String(n === i.now), 'aria-label': n, onclick: () => go('menu.pick', { value: i.id + n }) }, icon(n))));
    if (i.zoom != null) return h('div.zoom', {}, h('span', {}, 'Масштаб'),
      h('button', { type: 'button', role: 'menuitem', 'aria-label': 'Мельче', onclick: () => go('zoom', { to: -1 }) }, icon('minus')),
      pct = h('button.pct', { type: 'button', role: 'menuitem', title: 'Вернуть 100%', onclick: () => go('zoom', { to: 0 }) }, i.zoom + '%'),
      h('button', { type: 'button', role: 'menuitem', 'aria-label': 'Крупнее', onclick: () => go('zoom', { to: 1 }) }, icon('plus')));
    return h('button.pick', { type: 'button', role: 'menuitem', disabled: i.off, onclick: () => go('menu.pick', { value: i.id }) }, i.tint ? h('i.dot.c' + i.tint) : i.icon && icon(i.icon), h('span', i.raw ? { 'data-raw': '' } : {}, i.text), i.on && icon('check'), i.more && icon('chevron'), i.key && h('kbd', {}, i.key));
  }));
  document.activeElement?.blur();
  last = '';
  size();
}
// Окошки: превью вкладки, загрузки и перевод голосом. Место и размер у них те же, что у меню.
const boxes = {
  // Подсказки адреса: строку выбирают мышью или стрелками из самой адресной строки.
  omni: {
    make(s) {
      menu.style.setProperty('--w', s.w + 'px');
      const say = { calc: 'Ответ', find: s => T('Искать в {}', s.sub), go: 'Открыть адрес', tab: 'Уже открыто', mark: 'Закладка' };
      return s.rows.map((r, n) => h('button.pick.guess.g-' + r.kind, { type: 'button', role: 'option', tabindex: '-1', onpointerdown: e => { e.preventDefault(); go('suggest.pick', { n }); } },
        face(r), h('span.guesstext', { 'data-raw': '' }, h('b', {}, r.kind === 'calc' ? ['= ', r.title] : hits(r.title, r.kind === 'find' ? '' : s.typed)),
          r.kind === 'calc' ? h('small', {}, r.sub) : ['tab', 'mark', 'past'].includes(r.kind) && h('small', {}, short(r.url))),
        say[r.kind] && h('span.guesstag', {}, typeof say[r.kind] === 'function' ? say[r.kind](r) : say[r.kind])));
    },
  },
  peek: { make: s => [
    s.shot && h('img.peekshot', { src: s.shot, alt: '' }),
    h('div.peektext', {}, h('b', { 'data-raw': '' }, s.title), h('small.peekurl', { 'data-raw': '' }, peekUrl(s.url)),
      (s.asleep || s.muted || s.loud || s.private) && h('small.peekmore', {}, [s.private && 'Приватная', s.asleep && 'Спит, откроется по щелчку', s.muted ? 'Звук выключен' : s.loud && 'Играет звук'].filter(Boolean).map(t => h('span', {}, t))))] },
  loads: {
    rows: new Map(),
    make(s) {
      this.rows = new Map();
      this.list = h('div.loadlist');
      this.fill(s.items);
      return [h('header', {}, h('b', {}, 'Загрузки'), this.wipe = h('button.link', { type: 'button', onclick: () => go('downloads.clear') }, 'Очистить')), this.list,
        h('button.pick', { type: 'button', onclick: () => { go('menu.hide'); go('page.open', { value: 'downloads' }); } }, h('span', {}, 'Все загрузки'), icon('chevron'))];
    },
    fill(all) {
      const list = this.list, keep = new Set();
      const act = (d, value) => () => vigil.call('download', { n: d.n, time: d.time, url: d.url, value }).then(() => { if (value === 'open' || value === 'folder') go('menu.hide'); }, e => { const r = this.rows.get(d.time + d.url); if (r) r.info.textContent = e.message; });
      for (const d of all.slice(0, 6)) {
        const key = d.time + d.url;
        if (keep.has(key)) continue;
        keep.add(key);
        let r = this.rows.get(key);
        if (!r) {
          r = { face: loadFace(d), name: h('b', { 'data-raw': '' }), info: h('small'), btns: h('span.loadbtns') };
          r.el = h('div.loaditem', {}, r.face, h('span', {}, r.name, r.info), r.btns);
          this.rows.set(key, r);
        }
        list.append(r.el);
        r.face.show(d);
        r.name.textContent = d.name || d.url;
        r.info.textContent = loadText(d) + (loading(d) || !d.time ? '' : ', ' + ago(d.time));
        const mode = d.state + d.live + d.n;
        if (r.mode === mode) continue;
        r.mode = mode;
        const b = (ic, t, v) => iconButton(ic, t, act(d, v));
        r.btns.replaceChildren(...({ going: [d.pause && b('pause', 'Пауза', 'pause'), b('close', 'Отменить', 'cancel')], paused: [b('play', 'Продолжить', 'resume'), b('close', 'Отменить', 'cancel')], done: [b('folder', 'Показать в папке', 'folder')] }[d.state] || [b('reload', 'Скачать снова', 'retry')]).filter(Boolean));
        r.el.classList.toggle('done', d.state === 'done');
        r.el.onclick = e => { if (d.state === 'done' && !e.target.closest('button')) act(d, 'open')(); };
      }
      for (const [k, r] of this.rows) if (!keep.has(k)) { r.el.remove(); this.rows.delete(k); }
      list.querySelector('.blank')?.remove();
      if (!all.length) list.append(blank('down', 'Загрузок пока нет', 'Здесь появятся скачанные файлы.'));
    },
  },
  voice: {
    make(s) {
      const pick = (path, name, list, now) => h('label.voicerow', {}, h('span', {}, name), h('select', { onchange: e => vigil.set(path, e.target.value).catch(() => {}) }, list.map(([a, t]) => h('option', { value: a, selected: a === now }, t))));
      const slide = (which, name) => {
        const i = h('input', { type: 'range', min: '0', max: '100', step: '1', value: String(Math.round(s.levels[which] * 100)), 'aria-label': 'Громкость: ' + name,
          oninput: () => { i.style.setProperty('--v', i.value + '%'); go('level', { which, value: i.value / 100, done: false }); }, onchange: () => go('level', { which, value: i.value / 100, done: true }) });
        i.style.setProperty('--v', i.value + '%');
        return h('label.voicerow', {}, h('span', {}, name), i);
      };
      this.state = h('small');
      this.show(s);
      return [h('header', {}, this.wave = Wave(), h('span', {}, h('b', { 'data-raw': '' }, tongues(s.source, s.target)), this.state)),
        pick('voice.source', 'Говорят на', [['auto', 'Определять самому'], ...s.langs], s.source), pick('voice.target', 'Переводить на', s.langs, s.target),
        pick('voice.captions', 'Субтитры', [['off', 'Выключены'], ['text', 'Только перевод'], ['both', 'Оригинал и перевод']], s.captions),
        slide('original', 'Оригинал'), slide('voice', 'Озвучка'),
        h('div.btns', {}, h('button.btn.main', { type: 'button', onclick: () => { go('menu.hide'); go('live'); } }, icon('stop'), 'Остановить'), h('button.btn', { type: 'button', onclick: () => { go('menu.hide'); go('panel'); } }, 'Подробнее'))];
    },
    show(s) {
      menu.classList.toggle('talking', !!s.talking);
      if (!s.session) return go('menu.hide');
      menu.classList.toggle('still', s.session.source === 'search');
      this.state.textContent = `${{ all: 'Звук всех вкладок Vigil', subs: 'Субтитры видео', search: 'Ищу субтитры', ask: 'Жду вашего ответа' }[s.session.source]}, ${s.session.cloud ? `облако ${s.session.cloud}` : 'локально'}`;
      const b = menu.querySelector('header b'); if (b) b.textContent = tongues(s.source, s.target);
    },
  },
};
// Набранное внутри названия видно сразу.
function hits(text, typed) {
  const w = typed.toLowerCase().split(/\s+/).filter(x => x.length > 1), low = text.toLowerCase(), out = [];
  if (low.length !== text.length) return text;
  for (let i = 0, from = 0; i <= text.length;) {
    const m = w.find(x => low.startsWith(x, i));
    if (!m && i < text.length) { i++; continue; }
    if (i > from) out.push(text.slice(from, i));
    if (!m) break;
    out.push(h('mark', {}, text.slice(i, i + m.length)));
    from = i += m.length;
  }
  return out;
}
const short = u => { let s = u.replace(/^https?:\/\/(www\.)?/, '').replace(/\/$/, ''); try { s = decodeURI(s); } catch { } return s.length > 90 ? s.slice(0, 90) + '…' : s; };
function face(r) {
  const pic = icon({ calc: 'bolt', find: 'search', go: 'forward', tab: 'dock', mark: 'star', past: 'clock' }[r.kind]);
  if (!r.icon) return pic;
  const i = h('img.guessicon', { src: r.icon, alt: '', onerror: () => i.replaceWith(pic) });
  return i;
}
const peekUrl = u => { const m = /^https?:\/\/([^/?#]+)/.exec(u); return m ? m[1].replace(/^www\./, '') : 'Vigil'; };
vigil.listen('omniat', n => { if (box === boxes.omni) [...menu.children].forEach((e, i) => e.classList.toggle('at', i === n)); });
vigil.listen('downloads', all => { if (box === boxes.loads) box.fill(all); });
vigil.listen('voicebox', s => { if (box === boxes.voice) box.show(s); });
vigil.listen('talking', on => menu.classList.toggle('talking', on));
// Шрифт или перевод могут прийти позже надписей: тогда меню меняет размер ещё раз.
let last = '';
function size() {
  const r = menu.getBoundingClientRect(), w = Math.ceil(r.width), h = Math.ceil(r.height);
  if (last === w + 'x' + h || !menu.firstChild) return;
  last = w + 'x' + h;
  go('menu.size', { w, h });
}
new ResizeObserver(size).observe(menu);
vigil.listen('menu', draw);
vigil.listen('zoom', z => { if (pct) pct.textContent = z + '%'; });
addEventListener('blur', () => go('menu.hide'));
addEventListener('contextmenu', e => e.preventDefault());
addEventListener('keydown', e => {
  if (e.key === 'Escape') return go('menu.hide', { back: true });
  const all = [...menu.querySelectorAll('button:not(:disabled)')], at = all.indexOf(document.activeElement);
  const to = { ArrowDown: at + 1, ArrowUp: at < 0 ? all.length - 1 : at - 1, Home: 0, End: all.length - 1 }[e.key];
  if (to == null || e.target.matches('input,select')) return;
  e.preventDefault();
  all[(to + all.length) % all.length].focus();
});
// Меню могли попросить раньше, чем загрузилась эта страница.
vigil.call('menu.items').then(d => d && draw(d), () => {});
