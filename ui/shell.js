'use strict';
const $ = id => document.getElementById(id);
const go = (cmd, args) => vigil.call(cmd, args).catch(() => {});
// Та же страница рисует и отдельную полосу вкладок внизу окна.
const strip = /strip\.html/.test(location.pathname);
let state = null, typing = false;
const mini = strip ? null : Player();
if (mini) document.querySelector('.tabs').after(mini.el);

$('add').append(iconButton('plus', 'Новая вкладка (Ctrl+T)', () => go('tab.new')));
const back = iconButton('back', 'Назад (Alt+←)', () => go('back'));
const fwd = iconButton('forward', 'Вперёд (Alt+→)', () => go('forward'));
const again = iconButton('reload', 'Обновить (F5)', () => go(state?.loading ? 'stop' : 'reload'));
const side = iconButton('side', 'Закрепить левую панель', () => go('side', { value: 'toggle' }));
const lock = iconButton('lock', 'Сведения о сайте', () => go('site.info'));
const pins = strip ? null : Pins($('pins'));
$('nav').append(side, back, fwd, again);
const star = iconButton('star', 'В закладки (Ctrl+D)', () => go('bookmark'), 'toggle');
const page = iconButton('page', 'Перевести страницу (Alt+T)', () => go('page'), 'toggle');
const read = iconButton('read', 'Прочитать вслух с переводом', () => go('read'), 'toggle');
const voice = iconButton('voice', 'Переводить видео голосом (Alt+V)', () => go('live'), 'toggle');
const panel = iconButton('panel', 'Панель переводчика', () => go('panel'), 'toggle');
const game = h('button.btn.chip.game', { type: 'button', hidden: true, onclick: () => go('page.open', { value: 'profiles' }) });
const pip = iconButton('pip', 'Видео в отдельном окне (Alt+P)', () => go('pip'), 'toggle');
const shield = iconButton('shield', '', () => go('shield'), 'badge');
const bell = iconButton('bell', 'Уведомления: патчи и скидки', () => go('page.open', { value: 'alerts' }), 'badge');
const count = (b, n) => { n ? b.dataset.n = n > 99 ? '99+' : n : delete b.dataset.n; };
// Пока идёт перевод, видно, что он слышит и где это обрабатывается. Нажатие останавливает его.
const under = (b, kind) => { const r = b.getBoundingClientRect(); go('menu', { kind, x: r.right, y: r.bottom + 6 }); };
const talk = h('button.btn.chip.talk', { type: 'button', hidden: true, onclick: () => state?.session && state.session.source !== 'ask' ? under(talk, 'voice') : go('panel') });
const loads = iconButton('down', 'Загрузки (Ctrl+J)', () => under(loads, 'loads'), 'loads');
loads.append(Ring());
const popup = h('button.btn.chip', { type: 'button', hidden: true, title: 'Сайт хотел открыть окно без вашего щелчка', onclick: () => go('popup') }, 'Окно заблокировано. Открыть');
const zoom = h('button.btn.chip', { type: 'button', hidden: true, title: 'Вернуть 100% (Ctrl+0)', onclick: () => go('zoom', { to: 0 }) });
const more = iconButton('menu', 'Меню', () => { under(more, 'main'); });
$('form').prepend(shield, lock);
// Перевод страницы, чтение, видео в окне и панель переводчика живут в меню, а здесь видны, только пока включены.
const passing = [page, read, pip, panel];
$('tools').append(talk, popup, zoom, game, ...passing, star, voice, bell, loads, more);

// Пространства: наборы вкладок, между которыми переключаются целиком.
const spaceName = h('span', { 'data-raw': '' });
const spaces = h('button.spacepick', { type: 'button', title: 'Пространство вкладок', onclick: () => { const r = spaces.getBoundingClientRect(); go('menu', { kind: 'spaces', x: r.left, y: r.bottom + 6 }); } }, h('i.dot'), spaceName, icon('chevron'));
$('space').append(spaces);
vigil.listen('newspace', () => {
  if (!spaces.isConnected) return;
  const name = h('input', { placeholder: 'Название', maxLength: 24, 'aria-label': 'Название нового пространства',
    onkeydown: k => { if (k.key === 'Enter' && name.value.trim()) go('space.new', { value: name.value }); if (['Enter', 'Escape'].includes(k.key)) name.blur(); },
    onblur: () => name.replaceWith(spaces) });
  spaces.replaceWith(name); setTimeout(() => name.focus(), 60);
});

// Окно: свои кнопки вместо системного заголовка.
const maxBtn = iconButton('max', 'Развернуть', () => go('win.max'));
$('win').append(iconButton('min', 'Свернуть', () => go('win.min')), maxBtn, iconButton('close', 'Закрыть', () => go('win.close'), 'quit'));
if (!strip) windowDrag(v => go('win.' + v), () => state?.maximized);

// Правая кнопка: меню вкладки или пустого места полосы.
const tabMenu = (e, id) => { e.preventDefault(); e.stopPropagation(); go('menu', { kind: id ? 'tab' : 'strip', tab: id, x: e.clientX, y: e.clientY }); };
document.querySelector('.tabs').addEventListener('contextmenu', e => { if (!e.target.closest('input,select')) tabMenu(e, 0); });

// Вкладки обновляются на месте: создаются и исчезают плавно, остальные не перерисовываются.
const tabs = new Map();
let first = true;
function makeTab(t) {
  const el = h('div.tab', {
    role: 'tab', tabindex: '0', draggable: true,
    onmouseenter: () => peep(el, t.id), onmouseleave: () => peep(null),
    onmousedown: e => { peep(null); if (e.button === 0 && !e.target.closest('button')) go('tab.select', { tab: t.id }); },
    onauxclick: e => { if (e.button === 1) go('tab.close', { tab: t.id }); },
    onkeydown: e => {
      if (e.key === 'Enter') go('tab.select', { tab: t.id });
      if (e.key === 'ContextMenu' || e.shiftKey && e.key === 'F10') { const r = el.getBoundingClientRect(); e.preventDefault(); go('menu', { kind: 'tab', tab: t.id, x: r.left + 12, y: r.bottom }); }
    },
    oncontextmenu: e => tabMenu(e, t.id),
    ondragstart: e => { e.dataTransfer.setData(TAB_DRAG, String(t.id)); e.dataTransfer.effectAllowed = 'move'; peep(null); held = el; el.classList.add('lifted'); carry(true); },
    // Бросили мимо полосы и панели: вкладка уходит в своё окно.
    ondragend: e => { carry(false); el.classList.remove('lifted'); held = null; if (e.dataTransfer.dropEffect === 'none') go('tab.tear', { tab: t.id }); if (state) draw(state); },
  });
  const mute = iconButton('sound', 'Звук', e => { e.stopPropagation(); go('tab.mute', { tab: t.id }); }, 'ear');
  const pic = h('img.fav', { alt: '', hidden: true, draggable: false, onerror: () => el.classList.remove('has-icon') });
  el.pic = pic;
  el.append(el.sigil = h('i.sigil', {}, h('i.rose'), pic), h('span'), mute, iconButton('close', 'Закрыть (Ctrl+W)', e => { e.stopPropagation(); go('tab.close', { tab: t.id }); }));
  el.label = el.querySelector('span');
  el.mute = mute;
  return el;
}
// Курсор задержался на вкладке: показываем её превью. Когда одно превью уже открыто, следующее появляется сразу.
let look = 0, seen = false;
function peep(el, id) {
  clearTimeout(look);
  if (!el) { if (seen) look = setTimeout(() => { seen = false; go('tab.peek', { tab: 0 }); }, 60); return; }
  look = setTimeout(() => {
    if (held || !el.isConnected) return;
    const r = el.getBoundingClientRect(), up = state.layout === 'left';
    seen = true;
    go('tab.peek', { tab: id, x: up ? r.right + 8 : r.left, y: up ? r.top : strip ? r.top - 6 : r.bottom + 6 });
  }, seen ? 40 : 420);
}
// Пока вкладку ведут, браузер следит за курсором и заранее выдвигает спрятанную панель закрепов.
let carried = false, held = null;
const carry = on => { if (on === carried) return; carried = on; if (on) go('side', { value: 'drag' }); else setTimeout(() => { if (!carried) go('side', { value: 'dropped' }); }, 600); };
// Конец перетаскивания мог не дойти: обычное движение мыши значит, что оно закончилось.
addEventListener('mousemove', () => carry(false));
// Вкладку отпустили над полосой: она встаёт туда, куда указывает курсор.
const isTab = e => [...e.dataTransfer.types].includes(TAB_DRAG);
document.querySelector('.tabs').addEventListener('dragover', e => {
  if (!isTab(e)) return;
  e.preventDefault();
  e.dataTransfer.dropEffect = 'move';
  // Соседи расступаются сразу: видно, куда встанет вкладка.
  if (!held || performance.now() < rest) return;
  const up = state.layout === 'left', all = [...$('tabs').children].filter(x => !x.classList.contains('gone')), was = all.indexOf(held);
  let to = all.findIndex(x => { const r = x.getBoundingClientRect(); return up ? e.clientY < r.bottom : e.clientX < r.right; });
  if (to < 0) to = all.length - 1;
  if (to === was || to < 0) return;
  // Широкую соседку обходим, только когда курсор за её серединой: иначе они менялись бы местами по кругу.
  const n = all[to].getBoundingClientRect(), mid = up ? n.top + n.height / 2 : n.left + n.width / 2, now = up ? e.clientY : e.clientX;
  if (to > was ? now < mid : now > mid) return;
  rest = performance.now() + 60;
  glide(() => all[to][to > was ? 'after' : 'before'](held));
});
let rest = 0;
/** Приём FLIP: запоминаем места, меняем порядок и плавно доводим вкладки до новых мест. */
function glide(f) {
  const was = [...$('tabs').children].map(e => [e, e.getBoundingClientRect()]);
  f();
  for (const [e, r] of was) {
    const n = e.getBoundingClientRect(), dx = r.left - n.left, dy = r.top - n.top;
    if (e.isConnected && Math.abs(dx) + Math.abs(dy) > 1) e.animate([{ transform: `translate(${dx}px,${dy}px)` }, { transform: 'none' }], { duration: 240, easing: 'cubic-bezier(.2,.85,.25,1)' });
  }
}
document.querySelector('.tabs').addEventListener('drop', e => {
  if (!isTab(e)) return;
  e.preventDefault();
  const up = state.layout === 'left', all = [...$('tabs').children].filter(x => !x.classList.contains('gone')), tab = +e.dataTransfer.getData(TAB_DRAG);
  // Своя вкладка уже стоит на новом месте. Из другого окна или панели она приходит туда, куда указывает курсор.
  let to = held ? all.indexOf(held) : all.findIndex(x => { const r = x.getBoundingClientRect(); return up ? e.clientY < r.bottom : e.clientX < r.right; });
  if (to < 0) to = all.length;
  // До ответа браузера порядок в полосе остаётся тем, который видит человек.
  if (held && state) { const i = state.tabs.findIndex(t => t.id === tab); if (i >= 0) state.tabs.splice(to, 0, ...state.tabs.splice(i, 1)); }
  go('tab.move', { tab, to });
});
function draw(s) {
  state = s;
  const left = s.layout === 'left', low = s.layout === 'bottom' && !strip;
  $('shell').classList.toggle('left', left);
  $('shell').classList.toggle('bottom', low);
  // Без верхней полосы кнопки окна переходят в адресную строку.
  const room = document.querySelector(low ? '.bar' : '.tabs');
  if (!strip && $('win').parentNode !== room) room.append($('win'));
  side.hidden = left;
  side.classList.toggle('on', s.side && !left);
  side.title = s.side ? 'Открепить левую панель' : 'Закрепить левую панель';
  side.setAttribute('aria-label', side.title);
  $('pins').hidden = !left;
  if (left) pins?.(s.pins);
  const here = s.spaces.find(x => x[0] === s.space);
  if (here) {
    if (spaceName.textContent !== here[1]) spaceName.textContent = here[1];
    spaces.setAttribute('aria-label', T('Пространство вкладок') + ': ' + here[1]);
    for (let i = 1; i < 9; i++) $('shell').classList.toggle('c' + i, i === here[2]);
  }
  mini?.draw(left ? s.player : null);
  $('shell').classList.toggle('private', !!s.private);
  const list = $('tabs'), was = new Map([...list.children].map(e => [e, e.getBoundingClientRect()]));
  for (const [id, el] of tabs) if (!s.tabs.some(t => t.id === id)) {
    tabs.delete(id);
    el.style.width = el.offsetWidth + 'px';
    el.offsetWidth;
    el.classList.add('gone');
    if (el === held) held = null;
    setTimeout(() => el.remove(), 240);
  }
  let at = null;
  const fresh = [];
  for (const t of s.tabs) {
    let el = tabs.get(t.id);
    if (!el) { el = makeTab(t); tabs.set(t.id, el); if (!first) { el.classList.add('born'); fresh.push(el); } }
    const next = at ? at.nextSibling : list.firstChild;
    let live = next;
    while (live && live !== el && live.classList.contains('gone')) live = live.nextSibling;
    if (live !== el) list.insertBefore(el, next);
    at = el;
    const name = t.title || t.url || T('Новая вкладка');
    if (el.label.textContent !== name) el.label.textContent = name;
    if (el.icon !== t.icon) {
      el.icon = t.icon;
      el.classList.toggle('has-icon', !!t.icon);
      if (t.icon) el.pic.src = t.icon; else el.pic.removeAttribute('src');
      const mine = t.icon;
      if (mine) shine(mine).then(c => { if (el.icon === mine) el.style.setProperty('--shine', c || 'var(--text)'); });
    }
    const own = t.icon ? '' : ownIcon(t.url);
    if (el.own !== own) {
      el.own = own;
      el.classList.toggle('is-own', !!own);
      el.sigil.querySelector('.icon')?.remove();
      if (own) el.sigil.append(icon(own));
    }
    el.setAttribute('aria-label', name);
    for (const c of ['loading', 'asleep', 'live', 'private', 'pip', 'pinned', 'loud', 'muted']) el.classList.toggle(c, t[c]);
    el.classList.toggle('on', t.id === s.active);
    el.setAttribute('aria-selected', t.id === s.active);
    el.mute.hidden = !(t.muted || t.live || t.loud);
    el.mute.title = t.muted ? 'Включить звук' : 'Выключить звук';
    el.mute.setAttribute('aria-label', el.mute.title);
    if (el.quiet !== t.muted) { el.quiet = t.muted; el.mute.firstChild.replaceWith(icon(t.muted ? 'mute' : 'sound')); }
  }
  // Переставленные вкладки доезжают до нового места.
  for (const [el, r] of was) {
    const n = el.getBoundingClientRect(), dx = r.left - n.left, dy = r.top - n.top;
    if (el.isConnected && !el.classList.contains('gone') && !fresh.length && Math.abs(dx) + Math.abs(dy) > 40)
      el.animate([{ transform: `translate(${dx}px,${dy}px)` }, { transform: 'none' }], { duration: 260, easing: 'cubic-bezier(.2,.85,.25,1)' });
  }
  if (fresh.length) { list.offsetWidth; fresh.forEach(e => e.classList.remove('born')); }
  first = false;
  $('load').classList.toggle('on', !!s.tabs.find(t => t.id === s.active)?.loading);
  document.documentElement.style.setProperty('--lights', (s.lights || 0) + 'px');
  maxBtn.title = s.maximized ? 'Вернуть размер' : 'Развернуть';
  maxBtn.firstChild.replaceWith(icon(s.maximized ? 'unmax' : 'max'));
  back.disabled = !s.back; fwd.disabled = !s.forward;
  if (again.busy !== s.loading) {
    again.busy = s.loading;
    again.title = s.loading ? 'Остановить загрузку' : 'Обновить (F5)';
    again.setAttribute('aria-label', again.title);
    again.firstChild.replaceWith(icon(s.loading ? 'close' : 'reload'));
  }
  talk.hidden = !s.session && !s.fault;
  talk.classList.toggle('bad', !s.session && !!s.fault);
  voice.hidden = !!s.session;
  if (!s.session && s.fault) {
    talk.key = '';
    talk.title = s.fault;
    talk.replaceChildren(icon('voice'), h('span', {}, 'Перевод не начался'));
  }
  if (s.session) {
    const src = { all: 'Звук всех вкладок Vigil', subs: 'Субтитры видео', search: 'Ищу субтитры', ask: 'Жду вашего ответа' }[s.session.source], where = s.session.cloud ? `облако ${s.session.cloud}` : 'локально';
    talk.title = `Перевод. Источник: ${src}. Обработка: ${where}`;
    talk.setAttribute('aria-label', talk.title);
    // Волна и язык: больше в полосе ничего не нужно, остальное в окошке по щелчку.
    const key = s.session.source === 'ask' ? 'ask' : s.session.from + s.session.to;
    if (talk.key !== key) { talk.key = key; talk.replaceChildren(Wave(), h('span', {}, key === 'ask' ? 'Жду ответа' : tongues(s.session.from, s.session.to))); }
    talk.classList.toggle('still', ['ask', 'search'].includes(s.session.source));
  }
  popup.hidden = !s.popup;
  zoom.hidden = s.zoom === 100; zoom.textContent = s.zoom + '%';
  loads.hidden = !s.downloads;
  loads.classList.toggle('going', s.downloading != null);
  loads.style.setProperty('--p', s.downloading ?? 1);
  safety(s.url);
  shortUrl($('view'), s.url, s.tabs.find(t => t.id === s.active)?.title);
  if (!typing) $('url').value = /^vigil:\/\/localhost\/home/.test(s.url) ? '' : s.url;
  const flag = (b, on, off) => { b.classList.toggle('on', !!on); b.setAttribute('aria-pressed', !!on); b.disabled = !!off; };
  flag(star, s.marked, s.internal);
  flag(page, s.translate); flag(read, s.reading); flag(voice, s.live); flag(panel, s.panel);
  flag(pip, s.pip);
  for (const b of passing) b.hidden = !b.classList.contains('on');
  const pr = s.profile, act = pr.active;
  game.hidden = !act && !pr.full && pr.choice !== 'usual';
  if (!game.hidden) {
    game.textContent = act ? act.name : pr.full ? 'Идёт игра' : 'Обычный режим';
    game.title = (act ? `Профиль «${act.name}»: ` + { manual: 'включён вручную', started: `запущена ${act.exe}`, fullscreen: `${act.exe} на весь экран` }[act.why] : pr.full ? `${pr.full} на весь экран: фоновые вкладки и дела ждут` : 'Обычные настройки выбраны вручную, профили не включаются сами')
      + (pr.pending ? '. Новый режим перевода вступит в силу после его остановки' : '') + '. Нажмите, чтобы изменить';
  }
  count(bell, s.unread);
  shielded(s.blocked);
}
// Предупреждение у http. О https ничего не утверждаем: страница могла не открыться или иметь плохой сертификат.
function safety(u) {
  lockLook(lock, u);
  $('safe').hidden = !(/^http:\/\//.test(u) && !/^http:\/\/(localhost|127\.|\[::1\])/.test(u));
}
function shielded(n) {
  const web = /^https?:/.test(state.url);
  shield.disabled = !web;
  shield.classList.toggle('off', web && !state.shield);
  shield.title = !web ? 'Реклама блокируется на сайтах' : state.shield ? `Отменено рекламных запросов: ${n}. Нажмите, чтобы разрешить рекламу на этом сайте` : 'На этом сайте реклама разрешена. Нажмите, чтобы блокировать';
  count(shield, state.shield && web ? n : 0);
}
vigil.listen('state', s => { if (state && s.active !== state.active) unlist(); draw(s); });
vigil.listen('talking', on => talk.classList.toggle('talking', on));
vigil.listen('loads', () => under(loads.hidden ? more : loads, 'loads'));
vigil.listen('blocked', n => { state.blocked = n; shielded(n); });
vigil.listen('focus', () => { $('url').focus(); $('url').select(); });
// Подсказки рисует окошко поверх страницы, а клавиатура остаётся здесь: стрелки ходят по строкам, Enter открывает.
const url = $('url');
let rows = [], at = -1, typed = '', asked = 0;
const mark = n => { at = n; go('suggest.at', n < 0 ? {} : { n }); url.value = n < 0 ? typed : rows[n].text; url.setAttribute('aria-expanded', rows.length > 0); };
const unlist = () => { asked++; if (rows.length) { rows = []; at = -1; go('suggest.off'); url.setAttribute('aria-expanded', 'false'); } };
async function list() {
  const mine = ++asked, r = $('form').getBoundingClientRect();
  typed = url.value;
  const got = await vigil.call('suggest', { value: typed, x: r.left, y: r.bottom + 6, w: Math.max(r.width, 380) }).catch(() => []);
  // Пока ответ шёл, человек напечатал ещё букву или ушёл из строки.
  if (mine !== asked) { if (!typing && got.length) go('suggest.off'); return; }
  rows = got; at = -1;
  url.setAttribute('aria-expanded', rows.length > 0);
}
url.onfocus = () => { typing = true; url.select(); go('bars', { on: true }); };
// Пока адрес набирают, соединение с угаданным сайтом успеет открыться.
let guess;
url.addEventListener('input', () => { list(); clearTimeout(guess); const v = url.value; guess = setTimeout(() => go('warm', { value: v }), 120); });
// Щелчок ставит курсор и снимает выделение, поэтому выделяем адрес ещё раз после него.
let picked = false;
url.addEventListener('pointerdown', () => { picked = document.activeElement !== url; });
url.addEventListener('click', () => { if (picked && url.selectionStart === url.selectionEnd) setTimeout(() => url.select()); picked = false; });
url.onblur = () => { typing = false; go('bars', { on: false }); setTimeout(() => { if (!typing) unlist(); }, 120); if (state) draw(state); };
url.onkeydown = e => {
  if (e.isComposing) return;
  if (e.key === 'Escape') { if (rows.length) { if (at >= 0) url.value = typed; unlist(); } else url.blur(); return; }
  if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
  e.preventDefault();
  if (!rows.length) return void list();
  // Круг: набранное, строки, снова набранное.
  const n = rows.length + 1;
  mark((at + 1 + (e.key === 'ArrowDown' ? 1 : -1) + n) % n - 1);
};
vigil.listen('fill', v => { url.value = v; typed = v; rows = []; at = -1; setTimeout(() => { url.focus(); url.select(); }); });
vigil.listen('unfocus', () => { rows = []; at = -1; asked++; typing = false; url.blur(); });
$('form').onsubmit = e => {
  e.preventDefault();
  if (at >= 0) { go('suggest.pick', { n: at }); return; }
  const value = url.value;
  typing = false; unlist(); url.blur();
  go('nav', { value });
};
// Витраж собирается из осколков, пока грузится первая страница. На это время верхняя полоса занимает всё окно.
function splash() {
  const NS = 'http://www.w3.org/2000/svg', el = (n, a, ...k) => { const e = document.createElementNS(NS, n); for (const [x, v] of Object.entries(a)) e.setAttribute(x, v); e.append(...k); return e; };
  const at = (r, a) => `${(100 + r * Math.sin(a)).toFixed(1)} ${(100 - r * Math.cos(a)).toFixed(1)}`, turn = Math.PI * 2, parts = [];
  // Роза собора: сердцевина, лепестки и наружное кольцо.
  for (let i = 0; i < 8; i++) parts.push([20, i, `M100 100L${at(26, i / 8 * turn)}A26 26 0 0 1 ${at(26, (i + 1) / 8 * turn)}z`]);
  for (let i = 0; i < 12; i++) { const a = i / 12 * turn, b = (i + 1) / 12 * turn, m = (a + b) / 2; parts.push([45, i, `M${at(30, a)}L${at(58, a)}Q${at(72, m)} ${at(58, b)}L${at(30, b)}z`]); }
  for (let i = 0; i < 12; i++) { const a = (i - .5) / 12 * turn, b = (i + .5) / 12 * turn, m = (a + b) / 2; parts.push([80, i, `M${at(68, m)}L${at(62, a + .05)}L${at(90, a)}A90 90 0 0 1 ${at(90, b)}L${at(62, b - .05)}z`]); }
  const shards = parts.map(([r, i, d], n) => {
    const a = (i + .5) / (r === 20 ? 8 : 12) * turn, far = 90 + (n * 37 % 60);
    return el('path', { d, class: 'p' + (n * 5 + (r > 60 ? 1 : 0)) % 4, style: `--x:${(Math.sin(a) * far).toFixed(0)}px;--y:${(-Math.cos(a) * far).toFixed(0)}px;--r:${(n * 53 % 160) - 80}deg;--d:${(n * 29 % 130)}ms` });
  });
  const over = h('div', { id: 'splash', 'aria-hidden': 'true' }, el('svg', { viewBox: '0 0 200 200' }, ...shards, el('circle', { cx: 100, cy: 100, r: 93, class: 'rim' })), h('b', {}, 'Vigil'));
  document.body.append(over);
  setTimeout(() => over.classList.add('bye'), 760);
  setTimeout(() => go('splash.done').then(() => over.remove()), 900);
}
vigil.call('state').then(s => { draw(s); if (strip) return vigil.painted(); if (s.splash) splash(); go('ready'); });
