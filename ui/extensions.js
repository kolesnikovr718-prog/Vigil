'use strict';
const main = document.getElementById('main'), list = h('div'), ask = h('div');
const btn = (t, f, cls = '') => h('button.btn' + cls, { type: 'button', onclick: f }, t);
let D = { list: [] }, card = null, busy = '', error = '', done = '', sure = null;
const many = (n, a, b, c) => { const x = n % 100, y = n % 10; return `${n} ${x > 10 && x < 20 ? c : y === 1 ? a : y > 1 && y < 5 ? b : c}`; };
const load = () => vigil.call('ext.list').then(d => { D = d; draw(); });
async function run(what, p, ok = '') {
  busy = what; error = done = ''; draw();
  try { const r = await p; done = ok; return r; } catch (e) { error = e.message; } finally { busy = ''; await load().catch(() => {}); }
}
const rights = l => h('ul.rights', {}, l.map(([p, t]) => h('li', {}, t || h('code', {}, p), t && h('small', {}, p))));
function sites(c) {
  if (c.everywhere) return h('p', {}, h('b.bad', {}, 'Все сайты. '), 'Расширение сможет читать и менять всё, что вы открываете и вводите, включая почту и банк.');
  if (!c.sites.length) return h('p', {}, 'Постоянного доступа к сайтам не просит.');
  return h('ul.rights', {}, c.sites.map(s => h('li', {}, h('code', {}, s))));
}
async function pick(x) {
  const c = await run('Выберите папку в открывшемся окне…', vigil.call('ext.pick', x ? { value: x.dir } : {}));
  if (!c) return;
  card = { ...c, to: x }; draw(); ask.querySelector('.btn.main')?.focus();
}
const drop = () => { const t = card.token; card = null; draw(); vigil.call('ext.cancel', { value: t }).catch(() => {}); };
// Закрыли страницу, не ответив: согласия не было.
addEventListener('pagehide', () => { if (card) vigil.call('ext.cancel', { value: card.token }).catch(() => {}); });
function question() {
  const c = card, up = c.to;
  return h('section.verdict', { role: 'dialog', 'aria-label': 'Разрешения расширения' },
    h('h2', {}, up ? `Обновить «${c.name}» с ${c.was} до ${c.version}?` : `Установить «${c.name}» ${c.version}?`), c.about && h('p.muted', {}, c.about),
    up && (c.more.length ? h('p', {}, h('b.bad', {}, 'Новое в этой версии: '), c.more.join(', ')) : h('p', {}, 'Новых разрешений не просит.')),
    h('div', {}, h('h3', {}, 'К каким сайтам получит доступ'), sites(c)),
    h('div', {}, h('h3', {}, 'Что ещё сможет'), c.api.length ? rights(c.api) : h('p', {}, 'Других разрешений не просит.')),
    c.later.length > 0 && h('div', {}, h('h3', {}, 'Может попросить позже'), rights(c.later)),
    c.notes.length > 0 && h('div', {}, h('h3', {}, 'Ограничения в Vigil'), h('ul', {}, c.notes.map(n => h('li', {}, n)))),
    h('p.muted', {}, 'Согласиться можно только на всё сразу. В приватных вкладках, настройках Vigil и переводчике расширения не работают.'),
    h('div.row', {}, btn(up ? 'Обновить' : 'Установить', () => { const t = c.token; card = null; run(up ? 'Обновление…' : 'Установка…', vigil.call('ext.install', { value: t }), up ? `«${c.name}» обновлено` : `«${c.name}» установлено. Обновите открытые страницы, чтобы оно заработало на них`); }, '.main'), btn('Отмена', drop), h('span')));
}
function one(x) {
  const c = x.card, all = c && [c.everywhere ? 'Все сайты' : c.sites.length ? many(c.sites.length, 'сайт', 'сайта', 'сайтов') : 'Без доступа к сайтам', c.api.length ? many(c.api.length, 'разрешение', 'разрешения', 'разрешений') : 'без других разрешений'].join(', ');
  return h('article.ext', {},
    h('div', {}, h('h3', {}, x.name, x.version && h('small', {}, x.version)),
      h('p.muted', {}, x.error ? 'Не работает' : x.on ? 'Включено' : 'Выключено', all && '. ' + all),
      x.error && h('p.bad', { role: 'alert' }, x.error[0].toUpperCase() + x.error.slice(1)),
      c && h('details', {}, h('summary', {}, 'Доступ и разрешения'), c.about && h('p.muted', {}, c.about), h('h4', {}, 'Доступ к сайтам'), sites(c), c.api.length > 0 && [h('h4', {}, 'Разрешения'), rights(c.api)], c.later.length > 0 && [h('h4', {}, 'Может попросить позже'), rights(c.later)],
        c.notes.length > 0 && h('ul', {}, c.notes.map(n => h('li', {}, n))),
        h('h4', {}, 'Что можно изменить в Vigil'), h('p', {}, 'Включить, выключить, обновить или удалить расширение целиком. Отобрать у него отдельное разрешение или сайт нельзя: в WebView2 для этого нет средств.'))),
    h('div.btns', {}, sure === x.dir
      ? [h('span', {}, 'Удалить вместе с данными?'), btn('Удалить', () => { sure = null; run('Удаление…', vigil.call('ext.remove', { value: x.dir }), `«${x.name}» удалено`); }, '.main'), btn('Оставить', () => { sure = null; draw(); })]
      : [h('label.onoff', {}, h('input', { type: 'checkbox', checked: x.on && !x.error, disabled: !!busy || !!x.error, onchange: e => run(e.target.checked ? 'Включение…' : 'Выключение…', vigil.call('ext.set', { value: x.dir, on: e.target.checked }), 'Готово. Обновите открытые страницы, чтобы изменение стало видно на них') }), x.on && !x.error ? 'Включено' : 'Выключено'),
        btn('Обновить из папки', () => pick(x)), btn('Удалить', () => { sure = x.dir; draw(); })]));
}
function draw() {
  ask.replaceChildren(...[busy && h('p.muted', { role: 'status' }, busy), error && h('p.bad', { role: 'alert' }, 'Не получилось: ' + error), done && h('p', { role: 'status' }, done), card && question()].filter(Boolean));
  for (const b of main.querySelectorAll('.add button')) b.disabled = !!busy || !!card;
  const open = new Set([...list.querySelectorAll('details[open]')].map(d => d.closest('.ext').dataset.dir));
  list.replaceChildren(...(D.list.length ? D.list.map(x => { const e = one(x); e.dataset.dir = x.dir; const d = e.querySelector('details'); if (d && open.has(x.dir)) d.open = true; return e; }) : [blank('work', 'Расширений пока нет', 'Скачайте расширение для Chrome или Edge, распакуйте его и покажите Vigil эту папку.', 'Установить из папки', () => pick(null))]));
  if (busy || card) for (const b of list.querySelectorAll('button')) b.disabled = true;
}
main.append(h('div.head.add', {}, h('h1', {}, 'Расширения'), btn('Установить из папки', () => pick(null), '.main')),
  h('p.muted', {}, 'Vigil ставит расширения для Chrome и Edge из распакованной папки. Прямой установки из магазинов нет: WebView2 её не поддерживает.'), ask, list);
vigil.listen('extensions', d => { D = d; if (!busy) draw(); });
load().catch(e => { error = e.message; draw(); }).then(() => vigil.painted());
