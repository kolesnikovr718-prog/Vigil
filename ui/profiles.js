'use strict';
const main = document.getElementById('main');
const btn = (t, f, cls = '') => h('button.btn' + cls, { type: 'button', onclick: f }, t);
const file = p => p.split(/[\\/]/).pop();
const WHY = { manual: () => 'Включён вручную', started: a => `Запущена игра ${a.exe}`, fullscreen: a => `Игра ${a.exe} открыта на весь экран` };
const TABS = [['freeze', 'Заморозить'], ['unload', 'Выгрузить из памяти'], ['keep', 'Не трогать']];
const SLEEP = [['', 'Как обычно'], ['5', 'Через 5 минут'], ['20', 'Через 20 минут'], ['60', 'Через час'], ['0', 'Никогда']];
const PRESET = [['', 'Как обычно'], ['eco', 'Экономный'], ['balanced', 'Сбалансированный'], ['fast', 'Производительный']];
const name = (list, v) => list.find(x => x[0] === v)?.[1] || '';
let D, open = null, error = '', forGame = null;
const run = p => p.then(() => { error = ''; }, e => { error = e.message; }).then(load);
const save = list => run(vigil.set('perf.profiles', list));

function editor(p, i) {
  const x = { ...p }, note = h('small.muted');
  const text = h('input', { value: x.name, maxLength: 40, 'aria-label': 'Название', placeholder: 'Например: Турнир' });
  const path = h('input', { value: x.path, spellcheck: false, 'aria-label': 'Файл игры', placeholder: 'Без привязки: только вручную' });
  const pick = (k, list, get, set) => h('select', { id: 'p-' + k, onchange: e => { x[k] = set(e.target.value); } }, list.map(([a, b]) => h('option', { value: a, selected: a === get(x[k]) }, b)));
  const flip = k => h('input', { type: 'checkbox', checked: x[k], onchange: e => { x[k] = e.target.checked; } });
  const same = v => v;
  const opt = (label, hint, c) => h('label.opt', {}, h('span', {}, label, hint && h('small', {}, hint)), c);
  return h('form.editor', { onsubmit: e => {
    e.preventDefault();
    x.name = text.value.trim(); x.path = path.value.trim().replace(/^"|"$/g, '');
    if (!x.name) x.name = x.path ? file(x.path).replace(/\.exe$/i, '') : 'Профиль';
    if (x.path && !(MAC ? /^\/.+/ : /^[a-z]:[\\/].+\.exe$/i).test(x.path)) { note.textContent = MAC ? 'Нужен полный путь к игре' : 'Нужен полный путь к файлу .exe, например C:\\Games\\game.exe'; return path.focus(); }
    if (OVERLAY && x.overlay?.auto && !/^https?:\/\/\S+$/.test(x.overlay.source.url)) { note.textContent = 'Для оверлея нужен адрес страницы, который начинается с https://'; return; }
    // Привязка по пути точнее старой, по имени файла.
    if (x.path) x.exe = '';
    open = null;
    save(i < 0 ? [...D.list, x] : D.list.map((y, k) => k === i ? x : y)).then(async () => {
      // Профиль создавался из карточки игры: связываем и возвращаемся туда.
      if (i >= 0 || !forGame || error) return;
      const g = forGame; forGame = null;
      await vigil.call('game.update', { value: g.id, to: { profile: D.list.at(-1).id } });
      location.assign('/games.html#' + g.id);
    });
  }, onkeydown: e => { if (e.key === 'Escape') { open = null; draw(); } } },
    opt('Название', '', text),
    h('div.opt.path', {}, h('span', {}, 'Файл игры', h('small', {}, x.exe && !x.path ? `Сейчас совпадает с ${x.exe}, открытой на весь экран. Укажите путь, чтобы профиль включался при запуске` : 'Нужен, чтобы профиль включался сам')), h('div.pathrow', {}, path, btn('Выбрать', async () => { const f = await vigil.call('profile.browse').catch(() => null); if (f) { path.value = f; if (!text.value.trim()) text.value = file(f).replace(/\.exe$/i, ''); } })), note),
    opt('Фоновые вкладки', 'Вкладки с видео, переводом, записью и загрузками не трогаются', pick('tabs', TABS, same, same)),
    opt('Выгружать вкладки', 'Если их давно не открывали', pick('sleep_minutes', SLEEP, v => v == null ? '' : String(v), v => v === '' ? null : +v)),
    opt('Отложить фоновые дела', 'Ленты, проверку патчей и скидок, уведомления. После игры всё наверстается', flip('pause')),
    opt('Выключить звук вкладок', '', flip('mute')),
    opt('Режим локального перевода', '', pick('preset', PRESET, same, same)),
    opt('Выгрузить модели перевода при включении', 'Освобождает память и видеокарту. Если идёт перевод, это случится после него', flip('stop_ai')),
    ...(OVERLAY ? over(x, opt) : []),
    h('div.row', {}, h('button.btn.main', { type: 'submit' }, 'Сохранить'), btn('Отмена', () => { open = null; draw(); })));
}
// Свои настройки оверлея. Место, размер и прозрачность запоминаются сами, когда их меняют в игре.
function over(x, opt) {
  const base = { place: {}, opacity: 90, keep_sound: false, source: { kind: '', url: '' }, auto: false };
  const put = f => { x.overlay = structuredClone(x.overlay || base); f(x.overlay); };
  return [opt('Показывать оверлей вместе с игрой', 'Только если профиль включился от запуска привязанной игры. После неё оверлей закроется', h('input', { type: 'checkbox', checked: !!x.overlay?.auto, onchange: e => put(o => { o.auto = e.target.checked; }) })),
    opt('Что показывать в оверлее', 'Адрес стрима, чата или гайда', h('input', { value: x.overlay?.source?.url || '', placeholder: 'https://', spellcheck: false, 'aria-label': 'Адрес для оверлея', onchange: e => put(o => { o.source = { kind: '', url: e.target.value.trim() }; }) }))];
}
function card(p, i) {
  const on = D.active?.id === p.id, bound = p.path ? file(p.path) : p.exe;
  const move = d => { const a = [...D.list]; [a[i], a[i + d]] = [a[i + d], a[i]]; save(a); };
  if (open === p.id) return editor(p, i);
  const info = [{ freeze: 'фоновые вкладки замирают', unload: 'фоновые вкладки выгружаются', keep: 'вкладки не трогаются' }[p.tabs], p.sleep_minutes != null && `выгрузка ${name(SLEEP, String(p.sleep_minutes)).toLowerCase()}`, p.pause && 'фоновые дела отложены', p.mute && 'без звука', OVERLAY && p.overlay?.auto && 'с оверлеем', p.preset && `перевод: ${name(PRESET, p.preset).toLowerCase()}`].filter(Boolean).join(', ');
  return h('div.prof' + (on ? '.on' : ''), {},
    h('div', { style: 'min-width:0' }, h('b', {}, p.name), h('small', {}, info), h('small', {}, bound ? (D.auto ? `Включается с ${bound}` : `Привязан к ${bound}, автоматика выключена`) : 'Без привязки к игре'),
      D.hidden.includes(p.id) && h('small.warn', {}, 'Игра запущена, но Windows не показывает путь к ней. Включите профиль вручную')),
    h('div.btns', {}, on && D.choice === 'use' ? null : btn('Включить', () => run(vigil.call('profile.use', { value: p.id }))),
      i > 0 && btn('Выше', () => move(-1)), i < D.list.length - 1 && btn('Ниже', () => move(1)),
      btn('Изменить', () => { open = p.id; draw(); }), btn('Удалить', () => confirm(`Удалить профиль «${p.name}»?`) && save(D.list.filter((_, k) => k !== i)))));
}
function draw() {
  const a = D.active, fresh = { id: '', name: forGame?.name || '', path: '', exe: '', tabs: 'freeze', mute: false, stop_ai: true, sleep_minutes: null, pause: true, preset: '' };
  const bound = x => D.list.some(p => p.path.toLowerCase() === (x || '').toLowerCase());
  main.replaceChildren(...[h('div.head', {}, h('h1', {}, 'Игровые профили'), btn('Создать профиль', () => { open = ''; draw(); })),
    error && h('p.note', { role: 'alert' }, error),
    h('div.verdict.now', { role: 'status' }, h('div', {}, h('b', {}, a ? `Действует профиль «${a.name}»` : D.full ? 'Действует обычный игровой режим' : 'Действуют обычные настройки'),
      h('p.muted', {}, a ? WHY[a.why](a) : D.full ? `${D.full} открыта на весь экран, своего профиля у неё нет` : D.choice === 'usual' ? 'Выбраны вручную: профили не включатся, пока не вернёте автоматический режим' : D.auto ? 'Ни одна из привязанных игр не запущена' : 'Профили включаются только вручную'),
      D.pending && h('p', {}, 'Новый режим локального перевода вступит в силу, когда остановится текущий перевод.')),
      h('div.btns', {}, D.choice !== 'auto' && btn(D.auto ? 'Вернуть автоматический режим' : 'Вернуться к обычным настройкам', () => run(vigil.call('profile.auto')), '.main'),
        (a || D.full) && D.choice === 'auto' && btn('Вернуться к обычным настройкам', () => run(vigil.call('profile.usual'))))),
    h('label.opt', {}, h('span', {}, 'Включать профили самому', h('small', {}, 'Vigil следит, запущена ли привязанная игра. Если подходят несколько, действует профиль выше в списке. Ваш выбор вручную важнее')), h('input', { type: 'checkbox', checked: D.auto, onchange: e => run(vigil.set('perf.auto_profiles', e.target.checked)) })),
    h('label.opt', {}, h('span', {}, 'Игровой режим без профиля', h('small', {}, 'Когда на весь экран открыта любая игра: фоновые вкладки замораживаются, уведомления и фоновые дела ждут')), h('input', { type: 'checkbox', checked: D.game_mode, onchange: e => run(vigil.set('perf.game_mode', e.target.checked)) })),
    open === '' && editor(fresh, -1),
    D.last && open === null && !bound(D.last.path) && h('div.row', { style: 'margin:1rem 0' }, h('span', {}, `Недавно была открыта ${D.last.name}`), btn('Создать профиль для неё', () => save([...D.list, { ...fresh, name: D.last.name.replace(/\.exe$/i, ''), path: D.last.path || '', exe: D.last.path ? '' : D.last.name }]))),
    h('div', { style: 'margin-top:1.2rem' }, D.list.map(card)),
    !D.list.length && open === null && h('p.muted', {}, 'Профилей пока нет. Профиль меняет поведение браузера на время игры, а обычные настройки остаются как были.')].filter(Boolean));
}
const load = () => vigil.call('profiles').then(d => { D = d; draw(); });
// Пока открыт редактор, чужое обновление не стирает введённое.
vigil.listen('profiles', d => { D = d; if (open === null) draw(); });
load().then(async () => {
  const [what, id] = location.hash.slice(1).split('=');
  if (what === 'edit' && D.list.some(p => p.id === id)) { open = id; draw(); document.querySelector('.editor').scrollIntoView({ block: 'center' }); }
  if (what === 'new') { forGame = (await vigil.call('hub')).games.find(g => g.id === id) || null; open = ''; draw(); }
}).then(() => vigil.painted());
