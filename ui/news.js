'use strict';
const box = document.getElementById('list'), chips = document.getElementById('chips');
let data = { items: [], errors: [] }, only = '';
const img = u => h('img', { src: u, alt: '', loading: 'lazy', decoding: 'async', referrerpolicy: 'no-referrer', onload: e => e.target.classList.add('ok'), onerror: e => e.target.remove() });
function draw() {
  const src = [...new Set(data.items.map(i => i.source))];
  const chip = (val, name) => h('button.btn' + (only === val ? '.on' : ''), { type: 'button', 'aria-pressed': String(only === val), onclick: () => { only = val; draw(); } }, name);
  chips.replaceChildren(chip('', 'Все'), chip('*', 'Патчи и обновления'), ...src.map(s => chip(s, s)));
  const list = data.items.filter(i => !only || (only === '*' ? i.patch : i.source === only));
  box.replaceChildren(
    ...[trouble(data.errors, () => load(true), list.length > 0)].filter(Boolean),
    list.length ? h('div.items', {}, list.map(i => h('a.item' + (i.image ? '' : '.bare'), { href: i.url }, h('h3', { 'data-raw': '' }, i.title), i.image && img(i.image), h('p', { 'data-raw': '' }, i.text),
      h('div.meta', {}, h('span', {}, i.source), h('span', {}, ago(i.time)), i.patch && h('span.tag', {}, 'патч')))))
      : data.errors?.length ? '' : blank('file', 'Новостей пока нет', 'Ленты выбираются в настройках.', 'Открыть настройки', '/settings.html#news'));
}
async function load(force) {
  if (!data.items.length) box.replaceChildren(h('p.muted', {}, 'Загружаю ленты…'));
  data = await vigil.call('news', { force });
  draw();
}
document.getElementById('re').onclick = () => load(true);
document.getElementById('tr').onclick = () => vigil.call('page');
vigil.listen('news', d => { if (d.items.length) { data = d; draw(); } });
load(false).finally(() => vigil.painted());
