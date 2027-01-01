'use strict';
const main = document.getElementById('main'), first = location.hash === '#first';
const btn = (t, f, cls = '') => h('button.btn' + cls, { type: 'button', onclick: f }, t);
const CAT = { bookmarks: 'Закладки с папками', history: 'История с датами посещений', search: 'Поисковик по умолчанию', passwords: 'Пароли' };
const NO = { bookmarks: 'в этом профиле нет файла закладок', history: 'в этом профиле нет истории', search: 'настройки поиска не найдены' };
const ENGINE = { google: 'Google', yandex: 'Яндекс', duckduckgo: 'DuckDuckGo', bing: 'Bing' };
const n = (x, a, b, c) => `${x.toLocaleString(LANG)} ${x % 10 === 1 && x % 100 !== 11 ? a : [2, 3, 4].includes(x % 10) && ![12, 13, 14].includes(x % 100) ? b : c}`;
const only = location.hash === '#passwords';
let list = null, from = '', profile = '', off = new Set(only ? ['bookmarks', 'history', 'search'] : []), busy = false, report = null, error = '', file = null, asked = only;
// Где в каждом браузере лежит выгрузка паролей. Сами они наружу их не отдают: файл сохраняет человек.
const CHROME = 'Найдите «Экспорт паролей» и нажмите «Скачать файл».', FOX = 'Нажмите «⋯» справа вверху и выберите «Экспорт паролей».', OPERA = 'Нажмите «⋮» у списка сохранённых паролей и выберите «Экспорт паролей».';
const HOW = { chrome: ['chrome://password-manager/settings', CHROME], chromium: ['chrome://password-manager/settings', CHROME], brave: ['brave://password-manager/settings', CHROME], vivaldi: ['chrome://password-manager/settings', CHROME],
  edge: ['edge://settings/autofill/passwords', 'Нажмите «⋯» у списка паролей и выберите «Экспорт паролей».'], opera: ['opera://settings/passwords', OPERA], 'opera-gx': ['opera://settings/passwords', OPERA],
  'яндекс-браузер': ['', 'Откройте меню, затем «Пароли и карты», нажмите «⋮» и выберите «Экспортировать пароли», «В файл CSV». Архив с паролем не подойдёт.'], safari: ['', 'В меню «Файл» выберите «Экспортировать», затем «Пароли».'],
  firefox: ['about:logins', FOX], librewolf: ['about:logins', FOX], waterfox: ['about:logins', FOX], floorp: ['about:logins', FOX], zen: ['about:logins', FOX] };

function pick(b) { from = b?.id ?? 'html'; profile = b?.profiles[0]?.id ?? ''; report = null; error = ''; asked = only || b?.id === 'csv'; draw(); }
async function run() {
  busy = true; error = ''; report = null; draw();
  try {
    if (from === 'html') report = await vigil.call('import.html', { value: await file.text() });
    else {
      const p = here().profiles.find(x => x.id === profile), what = Object.keys(CAT).filter(c => p?.[c] && !off.has(c));
      if (what.length) report = await vigil.call('import.run', { value: from, profile, what });
      asked = !off.has('passwords');
    }
  } catch (e) { error = e.message; }
  busy = false; draw();
  if (asked) document.getElementById('passwords')?.scrollIntoView({ behavior: 'smooth', block: 'start' });
}
// ---------- пароли ----------
// Пока человек сохраняет файл в другом браузере, мы ждём его в «Загрузках», «Документах» и на рабочем столе.
const keys = { at: 0, found: null, skip: new Set(), sum: null, error: '', wiped: false, timer: 0 };
function watch(on) {
  clearInterval(keys.timer); keys.timer = 0;
  if (!on) return;
  keys.at ||= Math.floor(Date.now() / 1000) - 120;
  const look = () => vigil.call('logins.fresh', { since: keys.at }).then(f => { if (!keys.timer || keys.sum || f?.path === keys.found?.path && f?.count === keys.found?.count || f && keys.skip.has(f.path)) return; keys.found = f; draw(); }, () => {});
  keys.timer = setInterval(look, 1500);
  look();
}
const take = async path => {
  keys.error = '';
  try { keys.sum = await vigil.call('logins.take', { value: path }); keys.found = null; keys.wiped = false; } catch (e) { keys.error = e.message; keys.skip.add(path); keys.found = null; }
  draw();
};
const choose = () => vigil.call('logins.pick').then(p => { if (p) take(p); }, e => { keys.error = e.message; draw(); });
function passwords(b) {
  const box = h('section.keys', { id: 'passwords' }, h('h2', {}, 'Пароли')), s = keys.sum;
  if (s) {
    watch(false);
    const more = [s.had > 0 && T('Уже были: {}.', s.had), s.other > 0 && T('К тем же именам в Vigil записан другой пароль: {}. Оставлены ваши.', s.other), s.odd > 0 && T('Пропущено: {}. Это не сайты или строки без пароля.', s.odd)].filter(Boolean);
    box.append(h('p', { role: 'status' }, h('b', {}, s.added ? 'Добавлено: ' + n(s.added, 'пароль', 'пароля', 'паролей') : 'Нового нет'), more.length > 0 && h('span.muted', { 'data-raw': '' }, '. ' + more.join(' '))),
      keys.wiped ? h('p.muted', {}, 'Файл с паролями удалён.') : h('div.note', {}, h('p', {}, T('В файле «{}» пароли лежат открытым текстом. Vigil он больше не нужен.', s.file)), btn('Удалить файл', () => vigil.call('logins.wipe').then(() => { keys.wiped = true; keys.error = ''; draw(); }, e => { keys.error = e.message; draw(); }), '.main')),
      h('p', {}, h('a', { href: '/passwords.html' }, 'Все пароли'), ' ', h('button.link', { type: 'button', onclick: () => { Object.assign(keys, { sum: null, at: Math.floor(Date.now() / 1000), error: '' }); draw(); } }, 'Перенести ещё из одного файла')));
  } else {
    const [url, how] = HOW[b?.id] || ['', 'В настройках паролей другого браузера найдите «Экспорт паролей» и сохраните файл CSV.'];
    const copied = h('span.muted', { role: 'status' });
    const copy = () => navigator.clipboard.writeText(url).then(() => { copied.textContent = T('Адрес скопирован'); }, () => {});
    box.append(h('p.muted.wide', {}, 'Браузеры не отдают пароли другим программам, но сохраняют их в файл по вашей просьбе. Делается это один раз:'),
      h('ol.steps', {}, h('li', {}, b?.open ? [btn(T('Открыть {}', b.name), () => { if (url) copy(); vigil.call('browser.open', { value: b.id }).catch(e => { keys.error = e.message; draw(); }); }, '.main'), url && h('small.muted', {}, ' Адрес нужной страницы скопируется сам.')] : b && b.id !== 'csv' ? T('Откройте {}.', b.name) : 'Откройте другой браузер.'),
        url && h('li', {}, 'Вставьте в его адресную строку ', h('code', { 'data-raw': '' }, url), ' ', h('button.link', { type: 'button', onclick: copy }, 'Скопировать'), ' ', copied), h('li', {}, how), h('li', {}, 'Сохраните файл в «Загрузки» и вернитесь сюда.')));
    const f = keys.found;
    box.append(f ? h('div.found', { role: 'status' }, icon('lock'), h('span', {}, h('b', {}, 'Файл нашёлся: ' + n(f.count, 'пароль', 'пароля', 'паролей')), h('small', { 'data-raw': '' }, f.name)), btn('Перенести в Vigil', () => take(f.path), '.main'), btn('Это не он', () => { keys.skip.add(f.path); keys.found = null; draw(); }))
      : h('div.found.wait1', { role: 'status' }, h('i.beat'), h('span', {}, 'Жду файл с паролями…'), btn('Выбрать самому', choose)));
    if (!keys.timer) watch(true);
  }
  if (keys.error) box.append(h('p.note', { role: 'alert' }, keys.error));
  return box;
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
  const b = from === 'csv' ? { id: 'csv', name: '', profiles: [] } : here(), p = b?.profiles.find(x => x.id === profile), has = c => c === 'passwords' || !!p?.[c], cats = b ? Object.keys(CAT).filter(c => has(c) && !off.has(c)) : [];
  if (!asked) watch(false);
  const can = !busy && (from === 'html' ? !!file : cats.length > 0);
  const source = (id, name, note, f) => h('label.from' + (from === id ? '.on' : ''), {}, h('input', { type: 'radio', name: 'from', checked: from === id, disabled: busy, onchange: f }), h('span', {}, h('b', {}, name), h('small', {}, note)));
  main.replaceChildren(...[
    h('div.head', {}, h('h1', {}, first ? 'Добро пожаловать в Vigil' : 'Перенос из другого браузера'), first && btn(report ? 'Готово, к браузеру' : 'Пропустить', () => vigil.call('nav', { value: 'vigil://localhost/home.html' }), report ? '.main' : '')),
    first && h('p.muted', { style: 'max-width:62ch' }, 'Можно сразу перенести закладки, историю и пароли из другого браузера. Или пропустить: мастер всегда есть в меню «⋮» и в настройках.'),
    h('h2', {}, 'Откуда'), !list ? h('p.muted', { role: 'status' }, 'Ищу браузеры…') : h('div.sources', {}, list.map(x => source(x.id, x.name, x.profiles.length > 1 ? n(x.profiles.length, 'профиль', 'профиля', 'профилей') : x.profiles.length ? 'Один профиль' : x.open ? 'Установлен, данных не видно' : 'На этом компьютере не найден', () => pick(x))),
      source('html', 'Файл закладок HTML', 'Его умеет сохранять любой браузер', () => pick(null)), source('csv', 'Файл с паролями CSV', 'Его умеет сохранять любой браузер', () => pick({ id: 'csv', profiles: [] }))),
    b && b.id !== 'csv' && !b.profiles.length && h('p.muted.wide', {}, T('Папки с данными {} на этом компьютере нет. Если браузер стоит на другом, сохраните там закладки в файл HTML, а пароли в CSV, и перенесите их сюда файлами.', b.name)),
    from === 'html' && h('div', {}, h('p.muted', {}, 'В другом браузере откройте диспетчер закладок и выберите «Экспорт закладок». Истории в таком файле нет.'),
      h('input', { type: 'file', accept: '.html,.htm,text/html', disabled: busy, 'aria-label': 'Файл закладок', onchange: e => { file = e.target.files[0]; report = null; error = file?.size > 20e6 ? 'Файл больше 20 МБ, это не похоже на закладки.' : ''; if (error) file = null; draw(); } }), file && h('span.muted', {}, ' Выбран ', file.name)),
    b && b.profiles.length > 1 && h('div.opt', {}, h('span', {}, 'Профиль', h('small', {}, 'Первым стоит тот, которым пользовались последним')), h('select', { disabled: busy, 'aria-label': 'Профиль', onchange: e => { profile = e.target.value; report = null; draw(); } }, b.profiles.map(x => h('option', { value: x.id, selected: x.id === profile }, x.name)))),
    b && from !== 'csv' && h('h2', {}, 'Что перенести'), b && from !== 'csv' && h('div', {}, Object.entries(CAT).filter(([c]) => p || c === 'passwords').map(([c, t]) => h('label.opt', {}, h('span', {}, t, c === 'passwords' ? h('small', {}, 'Vigil подскажет, как сохранить их в файл, и сам его подхватит') : !has(c) && h('small', {}, NO[c])), h('input', { type: 'checkbox', checked: has(c) && !off.has(c), disabled: busy || !has(c), onchange: e => { e.target.checked ? off.delete(c) : off.add(c); report = null; asked = false; draw(); } })))),
    from && from !== 'csv' && !(asked && cats.length === 1 && cats[0] === 'passwords') && h('div.row', { style: 'margin-top:1rem' }, h('button.btn.main', { type: 'button', disabled: !can, onclick: run }, busy ? 'Переношу…' : 'Перенести')),
    error && h('p.note', { role: 'alert' }, error),
    report && h('section', { role: 'status' }, h('h2', {}, 'Итог'), h('table.report', {}, Object.entries(report).map(([c, r]) => line(c, r))),
      h('p', {}, h('a', { href: '/bookmarks.html' }, 'Закладки'), ' ', h('a', { href: '/history.html', style: 'margin-left:1rem' }, 'История'))),
    b && asked && !busy && passwords(b),
    h('p.muted', { style: 'margin-top:1.6rem;max-width:62ch' }, 'Другой браузер не изменится, ваши данные в Vigil останутся, а повторный перенос не создаст копий. Всё происходит на этом компьютере. Банковские карты и открытые входы на сайты не переносятся: на каждый сайт нужно будет войти один раз, пароль Vigil подставит.'),
  ].filter(Boolean));
  document.title = first ? 'Добро пожаловать' : 'Перенос из другого браузера';
}
draw();
vigil.call('import.list').then(a => { list = a; const b = a.find(x => x.profiles.length); if (b) pick(b); else draw(); }, e => { list = []; error = e.message; draw(); }).finally(() => vigil.painted());
