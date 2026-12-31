'use strict';
const main = document.getElementById('main'), first = location.hash === '#first';
const btn = (t, f, cls = '') => h('button.btn' + cls, { type: 'button', onclick: f }, t);
const CAT = { bookmarks: 'Закладки с папками', history: 'История с датами посещений', search: 'Поисковик по умолчанию' };
const NO = { bookmarks: 'в этом профиле нет файла закладок', history: 'в этом профиле нет истории', search: 'настройки поиска не найдены' };
const ENGINE = { google: 'Google', yandex: 'Яндекс', duckduckgo: 'DuckDuckGo', bing: 'Bing' };
const n = (x, a, b, c) => `${x.toLocaleString(LANG)} ${x % 10 === 1 && x % 100 !== 11 ? a : [2, 3, 4].includes(x % 10) && ![12, 13, 14].includes(x % 100) ? b : c}`;
let list = null, from = '', profile = '', off = new Set(), busy = false, report = null, error = '', file = null;

function pick(b) { from = b?.id ?? 'html'; profile = b?.profiles[0].id ?? ''; report = null; error = ''; draw(); }
async function run() {
  busy = true; error = ''; report = null; draw();
  try {
    if (from === 'html') report = await vigil.call('import.html', { value: await file.text() });
    else {
      const p = here().profiles.find(x => x.id === profile);
      report = await vigil.call('import.run', { value: from, profile, what: Object.keys(CAT).filter(c => p[c] && !off.has(c)) });
    }
  } catch (e) { error = e.message; }
  busy = false; draw();
}
const here = () => list?.find(b => b.id === from);
function line(c, r) {
  const li = (...t) => h('tr', {}, h('th', {}, CAT[c].split(' ')[0]), h('td', {}, ...t));
  if (r.error) return li(h('span.bad', {}, 'Не перенесено: '), r.error, c === 'bookmarks' && from !== 'html' && h('div', {}, btn('Перенести закладки из файла', () => pick(null))));
  if (c === 'search') return li(r.same ? `${ENGINE[r.value]} уже был выбран` : `Теперь ${ENGINE[r.value]}. Изменить можно в настройках`);
  const w = c === 'bookmarks' ? ['закладка', 'закладки', 'закладок'] : ['страница', 'страницы', 'страниц'];
  const skip = [r.odd && `${r.odd.toLocaleString(LANG)}: это не сайты, а служебные адреса и команды`, r.bad && `${r.bad.toLocaleString(LANG)}: запись повреждена`, r.over && `${r.over.toLocaleString(LANG)}: в Vigil помещается до 5000, взяты ${c === 'history' ? 'самые свежие' : 'первые'}`].filter(Boolean);
  return li(h('b', {}, r.added ? 'Добавлено: ' + n(r.added, ...w) : 'Нового нет'), r.had > 0 && `. Уже были: ${r.had.toLocaleString(LANG)}`,
    skip.length > 0 && h('div.muted', {}, 'Пропущено. ', skip.join('. '), '.'));
}
function draw() {
  const b = here(), p = b?.profiles.find(x => x.id === profile), cats = p ? Object.keys(CAT).filter(c => p[c] && !off.has(c)) : [];
  const can = !busy && (from === 'html' ? !!file : cats.length > 0);
  const source = (id, name, note, f) => h('label.from' + (from === id ? '.on' : ''), {}, h('input', { type: 'radio', name: 'from', checked: from === id, disabled: busy, onchange: f }), h('span', {}, h('b', {}, name), h('small', {}, note)));
  main.replaceChildren(...[
    h('div.head', {}, h('h1', {}, first ? 'Добро пожаловать в Vigil' : 'Перенос из другого браузера'), first && btn(report ? 'Готово, к браузеру' : 'Пропустить', () => vigil.call('nav', { value: 'vigil://localhost/home.html' }), report ? '.main' : '')),
    first && h('p.muted', { style: 'max-width:62ch' }, 'Можно сразу перенести закладки и историю из другого браузера. Или пропустить: мастер всегда есть в меню «⋮» и в настройках.'),
    h('h2', {}, 'Откуда'), !list ? h('p.muted', { role: 'status' }, 'Ищу браузеры…') : h('div.sources', {}, list.map(x => source(x.id, x.name, x.profiles.length > 1 ? n(x.profiles.length, 'профиль', 'профиля', 'профилей') : 'Один профиль', () => pick(x))),
      source('html', 'Файл закладок HTML', 'Его умеет сохранять любой браузер', () => pick(null))),
    list && !list.length && h('p.muted', {}, 'Других браузеров на этом компьютере не нашлось. Закладки можно перенести файлом.'),
    from === 'html' && h('div', {}, h('p.muted', {}, 'В другом браузере откройте диспетчер закладок и выберите «Экспорт закладок». Истории в таком файле нет.'),
      h('input', { type: 'file', accept: '.html,.htm,text/html', disabled: busy, 'aria-label': 'Файл закладок', onchange: e => { file = e.target.files[0]; report = null; error = file?.size > 20e6 ? 'Файл больше 20 МБ, это не похоже на закладки.' : ''; if (error) file = null; draw(); } }), file && h('span.muted', {}, ' Выбран ', file.name)),
    b && b.profiles.length > 1 && h('div.opt', {}, h('span', {}, 'Профиль', h('small', {}, 'Первым стоит тот, которым пользовались последним')), h('select', { disabled: busy, 'aria-label': 'Профиль', onchange: e => { profile = e.target.value; report = null; draw(); } }, b.profiles.map(x => h('option', { value: x.id, selected: x.id === profile }, x.name)))),
    p && h('h2', {}, 'Что перенести'), p && h('div', {}, Object.entries(CAT).map(([c, t]) => h('label.opt', {}, h('span', {}, t, !p[c] && h('small', {}, NO[c])), h('input', { type: 'checkbox', checked: p[c] && !off.has(c), disabled: busy || !p[c], onchange: e => { e.target.checked ? off.delete(c) : off.add(c); report = null; draw(); } })))),
    from && h('div.row', { style: 'margin-top:1rem' }, h('button.btn.main', { type: 'button', disabled: !can, onclick: run }, busy ? 'Переношу…' : 'Перенести')),
    error && h('p.note', { role: 'alert' }, error),
    report && h('section', { role: 'status' }, h('h2', {}, 'Итог'), h('table.report', {}, Object.entries(report).map(([c, r]) => line(c, r))),
      h('p', {}, h('a', { href: '/bookmarks.html' }, 'Закладки'), ' ', h('a', { href: '/history.html', style: 'margin-left:1rem' }, 'История'))),
    h('p.muted', { style: 'margin-top:1.6rem;max-width:62ch' }, 'Другой браузер не изменится, ваши данные в Vigil останутся, а повторный перенос не создаст копий. Всё происходит на этом компьютере. Пароли, входы на сайты, cookie и платёжные данные не переносятся.'),
  ].filter(Boolean));
  document.title = first ? 'Добро пожаловать' : 'Перенос из другого браузера';
}
draw();
vigil.call('import.list').then(a => { list = a; if (a.length) pick(a[0]); else draw(); }, e => { list = []; error = e.message; draw(); }).finally(() => vigil.painted());
