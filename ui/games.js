'use strict';
const main = document.getElementById('main');
const btn = (t, f, cls = '') => h('button.btn' + cls, { type: 'button', onclick: f }, t);
const KIND = { hero: 'Герой', class: 'Класс', weapon: 'Оружие', item: 'Предмет', mode: 'Режим или карта', term: 'Своё слово' };
// Что бывает в патчах именно этой игры: о чём подсказать, пример и виды. Для незнакомой игры видов нет, остаётся своё слово.
const ABOUT = {
  cs2: ['Оружие, гранаты, карты и режимы', 'AWP', { weapon: 'Оружие', item: 'Снаряжение', mode: 'Карта или режим' }],
  dota2: ['Герои, предметы и режимы', 'Pudge', { hero: 'Герой', item: 'Предмет', mode: 'Режим' }],
  lol: ['Чемпионы, предметы и режимы', 'Ясуо', { hero: 'Чемпион', item: 'Предмет', mode: 'Режим' }],
  valorant: ['Агенты, оружие, карты и режимы', 'Jett', { hero: 'Агент', weapon: 'Оружие', mode: 'Карта или режим' }],
  apex: ['Легенды, оружие, карты и режимы', 'Wraith', { hero: 'Легенда', weapon: 'Оружие', mode: 'Карта или режим' }],
  poe2: ['Классы, предметы, камни умений и механики лиги', 'Ведьма', { class: 'Класс', item: 'Предмет или камень', mode: 'Механика лиги' }],
  souls: ['Оружие, заклинания, предметы и боссы', 'Маления', { weapon: 'Оружие', item: 'Предмет или заклинание', hero: 'Босс' }],
  minecraft: ['Блоки, предметы, мобы и режимы', 'Крипер', { item: 'Блок или предмет', hero: 'Моб', mode: 'Режим' }],
  wow: ['Классы, предметы, подземелья и рейды', 'Маг', { class: 'Класс', item: 'Предмет', mode: 'Подземелье или рейд' }],
  overwatch: ['Герои, карты и режимы', 'Genji', { hero: 'Герой', mode: 'Карта или режим' }],
  fortnite: ['Оружие, предметы и режимы', 'Zero Build', { weapon: 'Оружие', item: 'Предмет', mode: 'Режим' }],
  pubg: ['Оружие, снаряжение и карты', 'M416', { weapon: 'Оружие', item: 'Снаряжение', mode: 'Карта или режим' }],
  tarkov: ['Оружие, снаряжение, боссы и локации', 'Тагилла', { weapon: 'Оружие', item: 'Снаряжение', hero: 'Босс', mode: 'Локация' }],
};
let D, error = '', note = null, hints = {}, adding = location.hash === '#new', lib = null, typed = {};
const run = p => p.then(d => { error = ''; if (d?.games) D = d; draw(); return d; }, e => { error = e.message; draw(); });
const update = (id, to) => run(vigil.call('game.update', { value: id, to }));
const run2 = (cmd, a) => vigil.call(cmd, a).catch(e => { error = e.message; draw(); });
const store = app => `https://store.steampowered.com/app/${app}/`;
const flip = (label, hint, on, f) => h('label.opt', {}, h('span', {}, label, hint && h('small', {}, hint)), h('input', { type: 'checkbox', checked: on, onchange: e => f(e.target.checked) }));
const hours = m => m < 60 ? `${m} мин` : `${(m / 60).toFixed(m < 6000 ? 1 : 0).replace('.', ',')} ч`;
/** Поле, набранное в котором переживает перерисовку. */
const field = (k, props) => h('input', { ...props, value: typed[k] ?? props.value ?? '', spellcheck: false, 'data-k': k, oninput: e => { typed[k] = e.target.value; } });

// ---------- добавление ----------
async function add(g) {
  const r = await vigil.call('game.add', g).catch(e => { error = e.message; draw(); });
  if (!r) return;
  error = '';
  if (r.is === 'alike') { note = { ...g, like: r.id }; return draw(); }
  note = null; adding = false; typed = {};
  if (r.is === 'same') error = 'Эта игра уже есть. Её настройки не изменились.';
  location.hash = r.id;
  run(vigil.call('hub'));
}
function form() {
  const found = h('div.listed'), q = field('q', { placeholder: 'Название, AppID или ссылка на страницу в Steam', 'aria-label': 'Игра в Steam' });
  const find = async () => {
    const v = q.value.trim();
    if (!v) return;
    found.replaceChildren(h('p.muted', { role: 'status' }, 'Ищу…'));
    const app = +(v.match(/^\d+$/) || v.match(/\/(?:app|games)\/(\d+)/)?.slice(1) || [0])[0];
    try {
      const r = await vigil.call('games.find', { value: v });
      found.replaceChildren(...(r.length ? r.slice(0, 8).map(g => h('div', {}, h('span', {}, g.name, ' ', h('small.muted', {}, `AppID ${g.id}${g.type && g.type !== 'game' ? ', это не сама игра, а ' + ({ dlc: 'дополнение', demo: 'демоверсия' }[g.type] || g.type) : ''}`)), btn('Добавить', () => add({ value: g.name, app: g.id }))))
        : [h('p.muted', {}, app ? 'В магазине нет игры с таким AppID. Её можно добавить под своим названием ниже.' : 'Ничего не нашлось. Попробуйте другое название или добавьте игру вручную ниже.')]));
    } catch (e) { found.replaceChildren(h('p.note', {}, `Steam не ответил: ${e.message}. Игру можно добавить вручную ниже.`)); }
    if (app) app_.value = typed.app = String(app);
  };
  q.onkeydown = e => { if (e.key === 'Enter') { e.preventDefault(); find(); } };
  const name = field('name', { placeholder: 'Название', 'aria-label': 'Название' }), app_ = field('app', { placeholder: 'AppID, если есть', inputMode: 'numeric', 'aria-label': 'AppID' }), feed = field('feed', { placeholder: 'https://… лента RSS с патчами, если есть', 'aria-label': 'Лента с патчами' });
  return h('section.editor', {}, h('h3', {}, 'Найти в Steam'), h('div.pathrow', {}, q, btn('Найти', find)), found,
    h('h3', {}, 'Добавить вручную'), h('p.muted', {}, 'Для игр не из Steam или без сети.'),
    h('form.manual', { onsubmit: e => {
      e.preventDefault();
      const a = app_.value.trim(), f = feed.value.trim();
      if (a && !/^[1-9]\d{0,9}$/.test(a)) { error = 'AppID состоит только из цифр. Он есть в адресе страницы игры в Steam.'; return draw(); }
      add({ value: name.value, ...(a && { app: +a }), ...(f && { source: 'feed:' + f }) });
    } }, name, app_, feed, h('button.btn.main', { type: 'submit' }, 'Добавить'), btn('Отмена', () => { adding = false; note = null; typed = {}; draw(); })));
}
function doubt() {
  const g = D.games.find(x => x.id === note.like);
  if (!g) return null;
  return h('div.note', { role: 'alert' }, h('p', {}, `В списке уже есть «${g.name}»${g.steam ? '' : ' без связи со Steam'}. Это та же игра?`),
    h('div.row', {}, btn('Та же игра', async () => {
      const app = note.app; note = null; adding = false; typed = {};
      if (app) await update(g.id, { steam: app });
      location.hash = g.id; draw();
    }, '.main'), btn('Другая игра, добавить', () => { const { like, ...x } = note; add({ ...x, sure: true }); }), btn('Отмена', () => { note = null; draw(); })));
}

// ---------- карточка ----------
const STATE = {
  none: () => 'Источник патчей не задан. Свяжите игру со Steam или укажите ленту ниже.',
  off: () => 'Вы не следите за патчами и новостями этой игры.',
  wait: () => D.paused ? 'Ещё не загружено: фоновые загрузки ждут конца игры.' : 'Загружаю…',
  empty: () => 'Источник ответил, патчей в нём пока нет.',
  error: s => `Источник недоступен: ${s.error}.` + (s.at ? ' Показано сохранённое.' : ''),
  ok: () => '',
};
const count = (k, n, t) => n > 0 && h('span.count.' + k, { title: t }, String(n));
const pic = (u, cls = '', next) => h('img' + cls, { src: u, alt: '', decoding: 'async', referrerpolicy: 'no-referrer', onload: e => e.target.classList.add('ok'), onerror: e => next ? e.target.replaceWith(next()) : e.target.remove() });
const art = (app, file) => `https://cdn.cloudflare.steamstatic.com/steam/apps/${app}/${file}.jpg`;
const plain = s => s.toLowerCase().replace(/[^\p{L}\p{N}]/gu, '');
let patches = [], air = { names: [], state: {}, games: {} }, offers = [], tuned = false;
/** Обложка во всю ширину. Перерисовка страницы её не перезагружает. */
let hero = { key: '' };
function heroArt(g) {
  if (hero.key !== g.id + g.steam) hero = { key: g.id + g.steam, el: g.steam ? pic(art(g.steam, 'library_hero'), '', () => hero.el = pic(art(g.steam, 'header'), '.low')) : null };
  return hero.el;
}
const fact = (ic, name, value, href, cls = '') => h((href ? 'a' : 'div') + '.fact' + cls, href ? { href } : {}, icon(ic), h('small', {}, name), h('b', { title: value }, value));
function facts(g) {
  const a = g.stats, p = g.status.last, t = a?.trophies, live = air.names.filter(n => air.state[n]?.live && plain(air.games?.[n] || '') === plain(g.name));
  const sale = g.steam && offers.find(n => n.url.includes(`/app/${g.steam}/`));
  return h('div.facts', {}, a?.minutes != null ? fact('clock', 'Время в игре', a.minutes ? hours(a.minutes) : 'Ещё не играли') : g.steam && !D.steam.signed && fact('clock', 'Время в игре', 'Подключить Steam', '#steam'),
    t?.is === 'some' && fact('star', 'Достижения', `${t.done} из ${t.all}`), p && fact('bolt', 'Последний патч', ago(p.time), `/patches.html#${p.gid}`),
    sale && fact('cart', 'Скидка в Steam', '−' + (sale.text.match(/\d+%/) || ['есть'])[0], sale.url, '.saleoff'),
    live.length ? fact('screen', 'В эфире', live.join(', '), `https://www.twitch.tv/${live[0]}`, '.onair') : g.steam && fact('screen', 'Смотреть эфиры', 'Twitch', `https://www.twitch.tv/directory/category/${encodeURIComponent(g.name.toLowerCase().replace(/['’:.]/g, '').replace(/\s+/g, '-'))}`));
}
function patchBlock(g) {
  const s = g.status, all = patches.filter(p => p.hub === g.id).sort((a, b) => b.time - a.time).slice(0, 5), list = all.length ? all : s.last ? [s.last] : [];
  return h('section.tile', {}, h('h2', {}, 'Патчи'),
    list.map(p => h('a.patchrow', { href: `/patches.html#${p.gid}` }, h('b', {}, p.title), h('span', {}, ago(p.time)),
      h('span.sum.meta', {}, p.mine?.length > 0 && h('span.count.me', {}, `Для вас: ${p.mine.length}`), count('buff', p.buffs, 'усилений'), count('nerf', p.nerfs, 'ослаблений'), count('new', p.added, 'новинок'), count('fix', p.fixes, 'исправлений')))),
    STATE[s.state](s) && h(s.state === 'error' ? 'p.note' : 'p.muted', { role: 'status' }, STATE[s.state](s)),
    list.length > 0 && h('p.muted', {}, h('a', { href: `/patches.html?game=${g.id}` }, 'Все патчи игры')));
}
const sort = {};
function interests(g) {
  const known = hints[g.id], all = known?.list, save = l => update(g.id, { interests: l });
  if (!known) { hints[g.id] = { list: [] }; vigil.call('game.hints', { value: g.name }).then(x => { hints[g.id] = x; draw(); }, () => {}); }
  const [what, eg, kinds] = ABOUT[known?.game] || [];
  const id = 'dl' + g.id, t = field('i' + g.id, { placeholder: eg ? T('Например: {}', T(eg)) : 'Слово или название из патча', 'aria-label': 'Что отслеживать' });
  t.setAttribute('list', id);
  const low = s => s.toLowerCase().trim(), hint = s => (all || []).find(x => low(x[1]) === low(s) || low(x[2]) === low(s));
  const label = k => kinds?.[k] || KIND[k] || KIND.term;
  // Вид выбирают кнопками: их немного, и все сразу видны. Имя из словаря ставит его само.
  const pick = k => { sort[g.id] = k; for (const b of row.children) b.setAttribute('aria-checked', String(b.dataset.kind === k)); };
  const row = h('div.topics', { role: 'radiogroup', 'aria-label': 'Вид', hidden: !kinds }, Object.entries({ ...kinds, term: KIND.term }).map(([k, name]) => {
    const b = h('button', { type: 'button', role: 'radio', onclick: () => pick(k) }, name);
    b.dataset.kind = k;
    return b;
  }));
  pick(sort[g.id] || 'term');
  t.addEventListener('input', () => { const x = hint(t.value); if (x) pick(x[0]); });
  return h('section.tile', {}, h('h2', {}, 'Что для меня важно'),
    h('p.muted', {}, what ? T('{}: напишите, что хотите отслеживать.', T(what)) : 'Напишите любое слово или название, за которым хотите следить в патчах этой игры.', ' ', 'Совпавшие изменения попадут в «Для меня» и в уведомления о патчах.'),
    h('div.chips.wants', {}, g.interests.map((x, i) => h('span.want', { title: T(label(x.kind)) + (x.also.length ? T('. Также: {}', x.also.join(', ')) : '') }, h('span', { 'data-raw': '' }, x.name), h('button', { type: 'button', 'aria-label': `Убрать ${x.name}`, onclick: () => save(g.interests.filter((_, k) => k !== i)) }, '×')))),
    h('form.addwant', { onsubmit: e => {
      e.preventDefault();
      const [name, ...also] = t.value.split(',').map(x => x.trim()).filter(Boolean);
      if (!name) return;
      typed['i' + g.id] = '';
      const x = hint(name), kind = x ? x[0] : kinds ? sort[g.id] : 'term';
      delete sort[g.id];
      save([...g.interests, { kind, name: x ? x[1] : name, also }]).then(() => document.querySelector('.addwant input')?.focus());
    } }, h('div.pathrow', {}, t, h('button.btn', { type: 'submit' }, 'Отслеживать')), row),
    h('datalist', { id }, (all || []).map(x => h('option', { value: x[1] }, x[2]))),
    h('small.muted', {}, all?.length ? 'Подсказки взяты из словаря игры, русские и английские названия учитываются сами. Другие написания можно добавить через запятую.' : 'Для этой игры словаря нет. Добавьте через запятую все написания, которые встречаются в патчах.'));
}
function stats(g) {
  const a = g.stats, s = D.steam;
  if (!g.steam || !s.signed) return null;
  if (!a) return h('p.muted', {}, s.access === 'closed' ? 'Время и достижения неизвестны: Steam не открыл доступ к данным об играх.' : 'Время и достижения появятся после чтения библиотеки.');
  if (!a.owned) return h('p.muted', {}, 'Этой игры нет в прочитанной библиотеке.');
  const t = a.trophies;
  return h('p', {}, a.minutes == null ? 'Время в игре скрыто настройками Steam.' : a.minutes ? `Сыграно ${hours(a.minutes)}.` : 'Вы ещё не играли.', ' ',
    !t ? 'Достижения не прочитаны.' : t.is === 'some' ? `Достижения: ${t.done} из ${t.all}.` : t.is === 'none' ? 'Достижений в игре нет.' : 'Достижения скрыты настройками Steam.', ' ', h('span.muted', {}, `Данные Steam, ${ago(s.at)}`));
}
async function client(g) {
  try { await vigil.call('steam.open', { app: g.steam }); error = ''; }
  catch (e) { error = h('span', {}, e.message + '. ', h('a', { href: store(g.steam), target: '_blank' }, 'Открыть страницу игры в браузере')); }
  draw();
}
function card(g) {
  const prof = D.profiles.find(p => p[0] === g.profile), k = 'app' + g.id, f = 'feed' + g.id;
  const feed = g.source.startsWith('feed:') ? g.source.slice(5) : '', from = g.source.startsWith('steam:') ? g.source.slice(6) : '';
  return h('article.gamecard', {},
    h('header.gamehero', {}, heroArt(g), h('div.herotext', {}, h('h1', { 'data-raw': '' }, g.name), h('div.herobtns', {},
      g.steam && h('button.btn.main', { type: 'button', onclick: () => client(g) }, icon('play'), 'Открыть в Steam'), g.steam && h('a.btn', { href: store(g.steam), target: '_blank' }, icon('cart'), 'Страница магазина'),
      h('button.btn' + (g.pin ? '.fav' : ''), { type: 'button', 'aria-pressed': String(g.pin), onclick: () => update(g.id, { pin: !g.pin }) }, icon('star'), g.pin ? 'В избранном' : 'В избранное'),
      OVERLAY && btn('Игровой оверлей', () => run2('stage.show', { on: true })), btn('Второй монитор', () => run2('stage.open', {}))))),
    facts(g),
    h('div.gamecols', {}, h('div', {}, patchBlock(g),
      g.news && h('section.tile', {}, h('h2', {}, 'Новости'), g.status.news.length ? h('ul.gnews', {}, g.status.news.map(n => h('li', {}, h('a', { href: n.url, target: '_blank' }, n.title), ' ', h('small.muted', {}, [n.source, ago(n.time)].filter(Boolean).join(', '))))) : h('p.muted', {}, 'Свежих новостей об игре нет.'))),
      h('div', {}, interests(g))),
    h('details', { open: tuned, ontoggle: e => { tuned = e.target.open; } }, h('summary', {}, icon('gear'), 'Настройки игры', icon('chevron')), stats(g),
      flip('Следить за патчами', D.notify ? 'О новом патче придёт одно уведомление' : 'Уведомления о патчах выключены в настройках', g.patches, v => update(g.id, { patches: v })),
      flip('Следить за новостями', 'Новости игры в Steam и упоминания в ваших лентах', g.news, v => update(g.id, { news: v })),
      h('div.opt', {}, h('span', {}, 'Профиль производительности', h('small', {}, prof ? (D.active === g.profile ? 'Действует сейчас' : 'Что делать с вкладками и переводом во время игры') : 'Не выбран')), h('div.pathrow', {}, h('select', { 'aria-label': 'Профиль производительности', onchange: e => e.target.value === '+' ? location.assign(`/profiles.html#new=${g.id}`) : update(g.id, { profile: e.target.value }) },
        h('option', { value: '', selected: !prof }, 'Нет'), D.profiles.map(p => h('option', { value: p[0], selected: p[0] === g.profile }, p[1])), h('option', { value: '+' }, 'Создать новый…')), prof && h('a.btn', { href: `/profiles.html#edit=${g.profile}` }, 'Открыть'))),
      h('form.opt', { onsubmit: e => { e.preventDefault(); const v = e.target.elements[0].value.trim(), app = v.match(/^[1-9]\d*$/)?.[0] || v.match(/\/app\/(\d+)/)?.[1]; if (v && !app) { error = 'AppID состоит только из цифр. Он есть в адресе страницы игры в Steam.'; return draw(); } delete typed[k]; update(g.id, { steam: v ? +app : null }); } }, h('span', {}, 'AppID в Steam', h('small', {}, 'Число из адреса страницы игры в магазине. Пусто: игра не из Steam')), h('div.pathrow', {}, field(k, { value: g.steam ? String(g.steam) : '' }), h('button.btn', { type: 'submit' }, 'Сохранить'))),
      h('form.opt', { onsubmit: e => { e.preventDefault(); const v = e.target.elements[0].value.trim(); delete typed[f]; update(g.id, { source: v ? (/^\d+$/.test(v) ? 'steam:' : 'feed:') + v : g.steam ? 'steam:' + g.steam : '' }); } }, h('span', {}, 'Откуда брать патчи', h('small', {}, 'Адрес ленты RSS или другой AppID. Пусто: из новостей Steam самой игры')), h('div.pathrow', {}, field(f, { value: feed || (from && +from !== g.steam ? from : ''), placeholder: g.steam ? 'Новости Steam' : 'https://…' }), h('button.btn', { type: 'submit' }, 'Сохранить'))),
      h('div.row', {}, btn('Удалить игру', () => { if (confirm(`Удалить «${g.name}» из списка вместе с её интересами?`)) { location.hash = ''; run(vigil.call('game.remove', { value: g.id })); } }))));
}

// ---------- Steam ----------
function steamBlock() {
  const s = D.steam, key = field('key', { type: 'password', placeholder: 'Ключ Steam Web API', 'aria-label': 'Ключ Steam Web API', autocomplete: 'off' });
  const link = (u, t) => h('a', { href: u, target: '_blank' }, t);
  return h('section.steam', {}, h('div.head', {}, h('h1', {}, 'Библиотека Steam')),
    h('p', {}, 'Необязательно. Без подключения игры добавляются по названию или AppID, а патчи, открытие в Steam и страницы магазина работают и так.'),
    s.note && h('p.note', { role: 'alert' }, s.note), s.key_error && h('p.note', {}, s.key_error),
    h('h3', {}, '1. Вход'),
    s.signed ? h('p', {}, `Вход подтверждён, SteamID ${s.id}. Сам по себе он не открывает библиотеку.`) : h('div', {}, h('p.muted', {}, 'Откроется страница steamcommunity.com. Пароль вводится только там, Vigil узнаёт лишь ваш SteamID.'), btn(s.busy ? 'Проверяю вход…' : 'Войти через Steam', () => run(vigil.call('steam.login')), '.main')),
    h('h3', {}, '2. Доступ к библиотеке'),
    h('p.muted', {}, 'Steam отдаёт список игр только по ключу Web API. В Vigil своего ключа нет, поэтому нужен ваш личный. ', link('https://steamcommunity.com/dev/apikey', 'Получить ключ в Steam'), '. Он выдаётся на условиях Valve: ключ личный, передавать его другим нельзя. Ключ хранится зашифрованным на этом компьютере и отправляется только в Steam.'),
    s.key ? h('div.row', {}, h('span', {}, 'Ключ сохранён.'), btn('Удалить ключ', () => run(vigil.call('steam.key', { value: '' })))) : h('form.pathrow', { onsubmit: e => { e.preventDefault(); const v = key.value; typed.key = ''; run(vigil.call('steam.key', { value: v })); } }, key, h('button.btn', { type: 'submit' }, 'Сохранить')),
    s.signed && s.key && h('div', {}, h('h3', {}, '3. Игры'),
      h('p', {}, s.busy ? 'Читаю библиотеку…' : s.access === 'closed' ? 'Steam ответил, но список игр не дал. Проверьте, что ключ получен в том же аккаунте, или откройте «Сведения об играх» в настройках приватности Steam.' : s.access === 'open' ? (s.count ? `В библиотеке игр: ${s.count}. Прочитано ${ago(s.at)}.` : `Библиотека пуста. Прочитано ${ago(s.at)}.`) : 'Библиотека ещё не читалась. Vigil обращается к ней только по этой кнопке.'),
      h('div.row', {}, h('button.btn.main', { type: 'button', disabled: s.busy, onclick: () => { lib = null; run(vigil.call('steam.sync')); } }, s.access === 'never' ? 'Прочитать библиотеку' : 'Обновить'), s.count > 0 && btn(lib ? 'Скрыть список' : 'Выбрать игры', () => { if (lib) { lib = null; draw(); } else openLib(); }))),
    lib && libList(),
    (s.signed || s.key) && h('div', {}, h('h3', {}, 'Отключение'), h('p.muted', {}, 'Удалит вход, ключ, прочитанную библиотеку, время и достижения. Игры в списке, их интересы и профили останутся. Вход на сайте Steam в самом браузере это не трогает: он удаляется вместе с cookie.'), btn('Отключить Steam', () => { if (confirm('Отключить Steam и удалить его данные?')) { lib = null; typed = {}; run(vigil.call('steam.off')); } })));
}
const openLib = () => vigil.call('steam.library').then(l => { lib = { rows: l, on: new Map(), q: '' }; draw(); }, e => { error = e.message; draw(); });
function libList() {
  const box = h('div.lib'), sum = h('button.btn.main', { type: 'button', onclick: async () => {
    const items = [...lib.on].map(([app, to]) => ({ app, to }));
    const r = await vigil.call('steam.import', { items }).catch(e => ({ added: 0, errors: [e.message] }));
    error = r.errors.join('. '); lib = null;
    await run(vigil.call('hub'));
    if (r.errors.length) { error = r.errors.join('. '); draw(); } else openLib();
  } });
  const total = () => { const n = lib.on.size, bad = [...lib.on.values()].includes(null); sum.disabled = !n || bad; sum.textContent = bad ? 'Ответьте на вопросы о похожих играх' : n ? `Добавить выбранные: ${n}` : 'Выберите игры'; };
  const rows = () => {
    const q = lib.q.toLowerCase(), l = lib.rows.filter(g => g.title.toLowerCase().includes(q));
    box.replaceChildren(...[...l.slice(0, 200).map(g => {
      const c = h('input', { type: 'checkbox', checked: g.is === 'have' || lib.on.has(g.app), disabled: g.is === 'have', onchange: e => { e.target.checked ? lib.on.set(g.app, g.is === 'alike' ? null : 'new') : lib.on.delete(g.app); rows(); } });
      return h('div', {}, h('label', {}, c, h('span', {}, g.title), g.is === 'have' && h('small.muted', {}, 'уже в списке')),
        g.is === 'alike' && lib.on.has(g.app) && h('select', { 'aria-label': `Похожая игра для ${g.title}`, onchange: e => { lib.on.set(g.app, e.target.value || null); total(); } }, [['', 'Та же, что уже в списке?'], [g.id, `Та же, что «${g.name}»`], ['new', 'Другая, добавить отдельно']].map(([a, b]) => h('option', { value: a, selected: a === (lib.on.get(g.app) || '') }, b))));
    }), l.length > 200 && h('p.muted', {}, `Ещё ${l.length - 200}. Уточните название.`), !l.length && h('p.muted', {}, 'Таких игр нет.')].filter(Boolean));
    total();
  };
  rows();
  return h('div', {}, h('input', { placeholder: 'Найти в библиотеке', 'aria-label': 'Найти в библиотеке', value: lib.q, oninput: e => { lib.q = e.target.value; rows(); } }), box, h('div.row', {}, sum));
}

// ---------- страница ----------
// Картинки списка живут между перерисовками, иначе они мигали бы от каждого щелчка.
const thumbs = new Map();
function thumb(g) {
  const key = g.id + g.steam;
  if (!thumbs.has(key)) thumbs.set(key, h('span.thumb', {}, g.steam && pic(art(g.steam, 'header'))));
  return thumbs.get(key);
}
function draw() {
  const at = document.activeElement?.dataset?.k, pos = at && document.activeElement.selectionStart;
  const hash = location.hash.slice(1), steam = hash === 'steam';
  const order = [...D.games].sort((a, b) => b.pin - a.pin || a.name.localeCompare(b.name, 'ru'));
  const g = steam ? null : order.find(x => x.id === hash) || order[0];
  const row = x => h('a' + (x.id === g?.id ? '.on' : ''), { href: '#' + x.id, 'aria-current': x.id === g?.id ? 'page' : 'false' }, thumb(x), h('span.gname', { 'data-raw': '' }, x.name), x.status.last?.mine.length > 0 && h('span.count.new', { title: 'Изменений для вас в последнем патче' }, String(x.status.last.mine.length)));
  const pins = order.filter(x => x.pin), rest = order.filter(x => !x.pin);
  main.replaceChildren(h('div.hub', {},
    h('nav.gamelist', { 'aria-label': 'Игры' }, btn('Добавить игру', () => { adding = !adding; note = null; draw(); }, '.main'),
      pins.length > 0 && h('h3', {}, 'Избранное'), pins.map(row), rest.length > 0 && pins.length > 0 && h('h3', {}, 'Остальные'), rest.map(row),
      h('a.steamlink' + (steam ? '.on' : ''), { href: '#steam' }, 'Библиотека Steam'), D.games.length > 0 && btn('Обновить всё', () => run(vigil.call('hub', { force: true })))),
    h('div', {}, error && h('p.note', { role: 'alert' }, error), note && doubt(), adding && !note && form(),
      steam ? steamBlock() : g ? card(g) : !adding && h('div', {}, h('h1', {}, 'Игры'), blank('game', 'Игр пока нет', 'Добавьте игру, и здесь появятся её патчи, новости и настройки.', 'Добавить игру', () => { adding = true; draw(); })))));
  document.title = steam ? 'Библиотека Steam' : g ? g.name : 'Игры';
  if (at) { const e = document.querySelector(`[data-k="${at}"]`); e?.focus({ preventScroll: true }); try { e?.setSelectionRange(pos, pos); } catch { } }
}
const load = () => vigil.call('hub').then(d => { D = d; draw(); });
/** Патчи, эфиры и скидки приходят отдельно и дополняют страницу. */
const extra = () => Promise.all([vigil.call('patches').then(d => { patches = d.items; }), vigil.call('air').then(a => { air = a; }), vigil.call('notices').then(l => { offers = l.filter(n => n.kind === 'sale' && Date.now() / 1000 - n.time < 3 * 86400); })].map(p => p.catch(() => {}))).then(() => { if (D) draw(); });
addEventListener('hashchange', () => { error = ''; draw(); scrollTo({ top: 0, behavior: 'instant' }); });
vigil.listen('hub', d => { D = d; if (lib && !D.steam.count) lib = null; draw(); });
for (const e of ['patches', 'profiles', 'news']) vigil.listen(e, d => { if (e === 'patches') patches = d.items; load(); });
vigil.listen('onair', () => extra());
load().then(() => { vigil.painted(); extra(); });
