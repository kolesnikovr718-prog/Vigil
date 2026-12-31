'use strict';
const main = document.getElementById('main'), list = h('div'), more = h('button.btn', { type: 'button', hidden: true, onclick: () => load(true) }, 'Показать ещё');
let shown = 0, day = '', turn = 0;
const q = h('input', { type: 'search', placeholder: 'Поиск по истории', 'aria-label': 'Поиск по истории', spellcheck: false, oninput: () => { clearTimeout(q.t); q.t = setTimeout(load, 150); } });
const name = t => {
  if (!t) return 'Раньше';
  const d = new Date(t * 1000), now = new Date(), days = Math.round((new Date(now.toDateString()) - new Date(d.toDateString())) / 864e5);
  return days === 0 ? 'Сегодня' : days === 1 ? 'Вчера' : d.toLocaleDateString(LANG, { weekday: 'long', day: 'numeric', month: 'long', year: d.getFullYear() === now.getFullYear() ? undefined : 'numeric' });
};
async function load(next) {
  const mine = ++turn;
  if (next !== true) shown = 0;
  const r = await vigil.call('history.list', { value: q.value.trim(), skip: shown });
  // Пока ответ шёл, человек мог напечатать ещё букву.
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
  shown += r.length;
  more.hidden = r.length < 200;
  if (!shown) list.replaceChildren(h('p.muted', {}, q.value.trim() ? 'Ничего не нашлось.' : 'История пуста. Приватные вкладки сюда не попадают.'));
}
main.append(h('div.head', {}, h('h1', {}, 'История'), h('a', { href: '/settings.html#data' }, 'Удалить данные браузера')), q, list, more);
load().then(() => vigil.painted());
