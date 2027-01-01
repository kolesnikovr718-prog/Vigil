'use strict';
const main = document.getElementById('main'), list = h('div'), more = h('button.btn', { type: 'button', hidden: true, onclick: () => load(true) }, 'Показать ещё');
let shown = 0, day = '', turn = 0;
const q = h('input', { type: 'search', placeholder: 'Название или адрес', 'aria-label': 'Поиск по истории', spellcheck: false, oninput: () => { clearTimeout(q.t); q.t = setTimeout(load, 150); } });
const name = t => {
  if (!t) return 'Раньше';
  const d = new Date(t * 1000), now = new Date(), days = Math.round((new Date(now.toDateString()) - new Date(d.toDateString())) / 864e5);
  return days === 0 ? 'Сегодня' : days === 1 ? 'Вчера' : d.toLocaleDateString(LANG, { weekday: 'long', day: 'numeric', month: 'long', year: d.getFullYear() === now.getFullYear() ? undefined : 'numeric' });
};
vigil.call('settings').then(s => { if (s.settings.general.page_text) q.placeholder = T('Название, адрес или слова со страницы'); }).catch(() => {});
async function load(next) {
  const mine = ++turn;
  if (next !== true) shown = 0;
  const r = await vigil.call('history.list', { value: q.value.trim(), skip: shown });
  // Пока ответ шёл, человек мог напечатать ещё букву.
  if (mine !== turn) return;
  const word = q.value.trim(), deep = !shown && word.length > 2 ? await vigil.call('history.words', { value: word }).catch(() => []) : [];
  if (mine !== turn) return;
  if (!shown) { list.replaceChildren(); day = ''; }
  for (const v of r) {
    const d = name(v.time);
    if (d !== day) list.append(h('h2.day', {}, day = d));
    list.append(h('div.line', { 'data-url': v.url }, h('time.muted', {}, v.time ? new Date(v.time * 1000).toLocaleTimeString(LANG, { hour: '2-digit', minute: '2-digit' }) : ''),
      h('a', { href: v.url, title: v.url }, h('b', {}, v.title || v.url), h('small', {}, v.url)),
      iconButton('close', 'Удалить из истории', () => vigil.call('history.forget', { value: v.url }).then(() => {
        for (const e of [...list.children]) if (e.dataset.url === v.url) { e.remove(); shown--; }
        for (const e of [...list.querySelectorAll('.day')]) if (!e.nextElementSibling?.matches('.line')) e.remove();
      }))));
  }
  if (deep.length) list.prepend(h('h2.day', {}, 'Слова на странице'), ...deep.map(v => h('div.line', { 'data-url': v.url }, h('time.muted', {}, ago(v.time)),
    h('a', { href: v.url, title: v.url }, h('b', { 'data-raw': '' }, v.title || v.url), h('small.piece', { 'data-raw': '' }, marked(v.piece)), h('small', { 'data-raw': '' }, where(v.url))),
    iconButton('close', 'Удалить из истории', e => { const el = e.currentTarget.closest('.line'); vigil.call('history.forget', { value: v.url }).then(() => el.remove()); }))), r.length > 0 && h('h2.day', {}, 'Названия и адреса'));
  shown += r.length;
  more.hidden = r.length < 200;
  if (!shown && !deep.length) list.replaceChildren(q.value.trim() ? h('p.muted', {}, 'Ничего не нашлось.') : blank('clock', 'История пуста', 'Здесь появятся открытые страницы. Приватные вкладки сюда не попадают.'));
}
/** Найденные слова в отрывке приходят между двумя служебными знаками. */
const marked = s => s.split(/(\u0001[^\u0002]*\u0002)/).map(p => p[0] === '\u0001' ? h('mark', {}, p.slice(1, -1)) : p);

// ---------- сеансы ----------
const places = h('div', { hidden: true });
const where = u => { try { return decodeURI(u).replace(/^https?:\/\/(www\.)?/, '').replace(/\/$/, ''); } catch { return u; } };
const clock = t => new Date(t * 1000).toLocaleTimeString(LANG, { hour: '2-digit', minute: '2-digit' });
async function sessions() {
  const all = await vigil.call('past');
  let day = '';
  const back = (p, all) => async e => { e.target.disabled = true; const n = await vigil.call('past.open', { time: p.from, all }).catch(() => 0); e.target.textContent = n ? 'Вкладки возвращены' : 'Они уже открыты'; };
  places.replaceChildren(...all.flatMap(p => {
    const d = name(p.from), open = p.tabs.filter(t => t.open), shut = p.tabs.length - open.length, head = d !== day && h('h2.day', {}, day = d);
    const many = open.length || p.tabs.length;
    return [head, h('details.past', {}, h('summary', {}, icon('chevron'), h('b', { 'data-raw': '' }, `${clock(p.from)}–${clock(p.till)}`), h('span.muted', {}, p.now ? 'Сейчас' : `Вкладок: ${p.tabs.length}`), h('span.muted', { 'data-raw': '' }, [...new Set(p.tabs.map(t => where(t.url).split('/')[0]))].slice(0, 4).join(', '))),
      h('div.row', {}, open.length > 0 && !p.now && h('button.btn.main', { type: 'button', onclick: back(p, false) }, `Вернуть открытые: ${many}`), shut > 0 && h('button.btn', { type: 'button', onclick: back(p, true) }, `Вернуть все, и закрытые тоже: ${p.tabs.length}`), !p.now && h('button.btn', { type: 'button', onclick: () => vigil.call('past.forget', { time: p.from }).then(sessions) }, 'Забыть сеанс')),
      p.tabs.map(t => h('div.line' + (t.open ? '' : '.shut'), {}, h('time.muted', {}, t.open ? '' : 'закрыта'), h('a', { href: t.url, title: t.url }, h('b', { 'data-raw': '' }, t.title || t.url), h('small', { 'data-raw': '' }, where(t.url))))))].filter(Boolean);
  }));
  if (!all.length) places.replaceChildren(blank('clock', 'Прошлых сеансов пока нет', 'Vigil помнит вкладки двух последних недель. Их можно вернуть, даже если окно закрылось само.'));
}
const seen = h('div', {}, q, list, more), show = v => {
  seen.hidden = v; places.hidden = !v;
  for (const [b, on] of [[tabs.firstChild, !v], [tabs.lastChild, v]]) { b.classList.toggle('on', on); b.setAttribute('aria-pressed', String(on)); }
  if (v) sessions();
};
const tabs = h('div.chips', { role: 'group', 'aria-label': 'Что показывать' }, h('button.btn.on', { type: 'button', 'aria-pressed': 'true', onclick: () => show(false) }, 'Страницы'), h('button.btn', { type: 'button', 'aria-pressed': 'false', onclick: () => show(true) }, 'Сеансы по дням'));
main.append(h('div.head', {}, h('h1', {}, 'История'), h('a', { href: '/settings.html#data' }, 'Удалить данные браузера')), tabs, seen, places);
if (location.hash === '#days') show(true);
load().then(() => vigil.painted());
