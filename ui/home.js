'use strict';
const main = document.getElementById('main'), born = performance.now();
const pic = u => h('img', { src: u, alt: '', decoding: 'async', referrerpolicy: 'no-referrer', onload: e => { if (performance.now() - born < 700) e.target.style.transition = 'none'; e.target.classList.add('ok'); }, onerror: e => e.target.remove() });
const blocks = {
  search: () => {
    const q = h('input', { placeholder: 'Поиск или адрес', 'aria-label': 'Поиск или адрес', spellcheck: false });
    return h('section.search', {}, h('div.brand', {}, 'Vigil'), h('form', { onsubmit: e => { e.preventDefault(); vigil.call('nav', { value: q.value }); } }, q));
  },
  bookmarks: s => { const m = s.general.bookmarks.filter(b => b.url); return m.length > 0 && h('nav.block.marks', { 'aria-label': 'Закладки' }, m.slice(0, 16).map(b => h('a', { href: b.url, title: b.url }, b.title)),
    m.length > 16 && h('a', { href: '/bookmarks.html' }, `Все закладки: ${m.length}`)); },
  patches: () => fill('Свежие патчи', '/patches.html', 'Все патчи', 'patches', 'low', d =>
    d.items.length ? h('div', {}, d.items.slice(0, 4).map(patchRow)) : h('p.muted', {}, d.errors[0] || 'Добавьте игры в разделе «Игры», и их патчи появятся здесь.')),
  news: () => fill('Новости', '/news.html', 'Все новости', 'news', '', d => {
    if (!d.items.length) return h('p.muted', {}, d.errors[0] || 'Новостей пока нет.');
    const top = d.items.filter(i => i.image).slice(0, 3), rest = d.items.filter(i => !top.includes(i)).slice(0, 8);
    const order = top.length === 3 ? [top[1], top[0], top[2]] : top;
    const meta = i => h('div.meta', {}, h('span', {}, i.source), h('span', {}, ago(i.time)), i.patch && h('span.tag', {}, 'патч'));
    return h('div', {},
      h('div.triptych', {}, order.map(i => h('a.window', { href: i.url }, h('span.frame', {}, h('span.glass', {}, pic(i.image))), h('h3', {}, i.title), meta(i)))),
      h('div.items', {}, rest.map(i => h('a.item' + (i.image ? '' : '.bare'), { href: i.url }, h('h3', {}, i.title), i.image && pic(i.image), meta(i)))));
  }),
};
const seen = {}, places = {};
/** Блок с данными: место занято сразу, а свежие данные подменяют старые, только если они другие. */
function fill(title, href, more, cmd, size, render) {
  const el = h('section.block', {}, h('div.head', {}, h('h2', {}, title), h('a', { href }, more)), h('div.wait' + (size && '.' + size)));
  delete seen[cmd];
  places[cmd] = d => {
    const key = JSON.stringify(d.items.slice(0, 12).map(i => i.url + i.title));
    if (seen[cmd] === key) return;
    const first = seen[cmd] === undefined;
    seen[cmd] = key;
    const now = render(d);
    // Данные из памяти приходят мгновенно, и лишнее движение только мешало бы.
    if (first && performance.now() - born > 700) now.classList.add('rise');
    el.lastChild.replaceWith(now);
  };
  return el.done = vigil.call(cmd).then(places[cmd], e => places[cmd]({ items: [], errors: [e.message] })), el;
}
for (const k of ['news', 'patches']) vigil.listen(k, d => places[k]?.(d));
function patchRow(p) {
  const c = (k, n, t) => n > 0 && h('span.count.' + k, { title: t }, String(n));
  return h('a.patchrow', { href: `/patches.html#${p.gid}` }, h('b', {}, p.game), h('span', {}, p.title),
    h('span.sum', {}, p.mine.length > 0 && h('span.count.me', { title: 'Изменений для вас' }, `Для вас: ${p.mine.length}`), c('buff', p.buffs, 'усилений'), c('nerf', p.nerfs, 'ослаблений'), c('fix', p.fixes, 'исправлений'), h('span', {}, ago(p.time))));
}
let shown = '';
function draw(s) {
  const key = JSON.stringify([s.theme.home_blocks, s.general.bookmarks, s.news]);
  if (key === shown) return;
  shown = key;
  main.replaceChildren(...s.theme.home_blocks.map(b => blocks[b]?.(s)).filter(Boolean));
}
vigil.listen('settings', draw);
// Страница готовилась заранее: при показе проверяем, не устарела ли она.
vigil.listen('shown', s => { draw(s); for (const k of ['news', 'patches']) if (places[k]) vigil.call(k).then(places[k], () => {}); });
vigil.call('settings').then(s => {
  draw(s.settings);
  const data = Promise.all([...main.children].map(e => e.done)).then(() => Promise.all([...main.querySelectorAll('.window img')].map(i => i.decode().catch(() => {}))));
  return Promise.race([data, new Promise(r => setTimeout(r, 250))]);
}).finally(() => vigil.painted());
