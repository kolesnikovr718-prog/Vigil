'use strict';
const $ = id => document.getElementById(id);
const go = (cmd, args) => vigil.call(cmd, args).catch(() => {});
// Та же страница рисует и отдельную полосу вкладок внизу окна.
const strip = /strip\.html/.test(location.pathname);
let state = null, typing = false;

$('add').append(iconButton('plus', 'Новая вкладка (Ctrl+T)', () => go('tab.new')));
const back = iconButton('back', 'Назад (Alt+←)', () => go('back'));
const fwd = iconButton('forward', 'Вперёд (Alt+→)', () => go('forward'));
const again = iconButton('reload', 'Обновить (F5)', () => go(state?.loading ? 'stop' : 'reload'));
const side = iconButton('side', 'Закрепы', () => go('side', { value: 'toggle' }));
const lock = iconButton('lock', 'Сведения о сайте', () => go('site.info'));
$('form').prepend(lock);
const pins = strip ? null : Pins($('pins'));
$('nav').append(side, back, fwd, again);
const star = iconButton('star', 'В закладки (Ctrl+D)', () => go('bookmark'), 'toggle');
const page = iconButton('page', 'Перевести страницу (Alt+T)', () => go('page'), 'toggle');
const read = iconButton('read', 'Прочитать вслух с переводом', () => go('read'), 'toggle.from-panel');
const voice = iconButton('voice', 'Переводить видео голосом (Alt+V)', () => go('live'), 'toggle');
const panel = iconButton('panel', 'Панель переводчика', () => go('panel'), 'toggle');
const game = h('button.btn.chip.game', { type: 'button', hidden: true, onclick: () => go('page.open', { value: 'profiles' }) });
const pip = iconButton('pip', 'Видео в отдельном окне (Alt+P)', () => go('pip'), 'toggle.from-menu');
const shield = iconButton('shield', '', () => go('shield'), 'badge');
const bell = iconButton('bell', 'Уведомления: патчи и скидки', () => go('page.open', { value: 'alerts' }), 'badge');
const count = (b, n) => { n ? b.dataset.n = n > 99 ? '99+' : n : delete b.dataset.n; };
// Пока идёт перевод, видно, что он слышит и где это обрабатывается. Нажатие останавливает его.
const talk = h('button.btn.chip.talk', { type: 'button', hidden: true, onclick: () => go('live') });
const loads = iconButton('down', 'Загрузки (Ctrl+J)', () => go('page.open', { value: 'downloads' }), 'loads');
const popup = h('button.btn.chip', { type: 'button', hidden: true, title: 'Сайт хотел открыть окно без вашего щелчка', onclick: () => go('popup') }, 'Окно заблокировано. Открыть');
const zoom = h('button.btn.chip', { type: 'button', hidden: true, title: 'Вернуть 100% (Ctrl+0)', onclick: () => go('zoom', { to: 0 }) });
const more = iconButton('menu', 'Меню', () => { const r = more.getBoundingClientRect(); go('menu', { kind: 'main', x: r.right, y: r.bottom + 4 }); });
$('tools').append(talk, popup, zoom, game, star, shield, page, read, voice, pip, panel, bell, loads, iconButton('gear', 'Настройки', () => go('page.open', { value: 'settings' }), 'from-menu'), more);

// Пространства: наборы вкладок, между которыми переключаются целиком.
const spaces = h('select', { title: 'Пространство вкладок', 'aria-label': 'Пространство вкладок', onchange: e => {
  const v = e.target.value;
  if (v === 'manage') { go('page.open', { value: 'tasks' }); if (state) draw(state); }
  else if (v === 'private') { go('private'); if (state) draw(state); }
  else if (v === 'new') {
    const name = h('input', { placeholder: 'Название', maxLength: 24, 'aria-label': 'Название нового пространства',
      onkeydown: k => { if (k.key === 'Enter' && name.value.trim()) go('space.new', { value: name.value }); if (['Enter', 'Escape'].includes(k.key)) name.blur(); },
      onblur: () => { name.replaceWith(spaces); if (state) draw(state); } });
    spaces.replaceWith(name); name.focus();
  } else go('space.select', { space: +v });
} });
$('space').append(spaces);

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
    onmousedown: e => { if (e.button === 0 && !e.target.closest('button')) go('tab.select', { tab: t.id }); },
    onauxclick: e => { if (e.button === 1) go('tab.close', { tab: t.id }); },
    onkeydown: e => {
      if (e.key === 'Enter') go('tab.select', { tab: t.id });
      if (e.key === 'ContextMenu' || e.shiftKey && e.key === 'F10') { const r = el.getBoundingClientRect(); e.preventDefault(); go('menu', { kind: 'tab', tab: t.id, x: r.left + 12, y: r.bottom }); }
    },
    oncontextmenu: e => tabMenu(e, t.id),
    ondragstart: e => { e.dataTransfer.setData(TAB_DRAG, String(t.id)); e.dataTransfer.effectAllowed = 'move'; },
    // Бросили мимо полосы и панели: вкладка уходит в своё окно.
    ondragend: e => { if (e.dataTransfer.dropEffect === 'none') go('tab.tear', { tab: t.id }); },
  });
  const mute = iconButton('mute', 'Звук', e => { e.stopPropagation(); go('tab.mute', { tab: t.id }); }, 'keep');
  const pic = h('img.fav', { alt: '', hidden: true, draggable: false, onerror: () => el.classList.remove('has-icon') });
  el.pic = pic;
  el.append(h('i.rose'), h('span'), mute, iconButton('close', 'Закрыть (Ctrl+W)', e => { e.stopPropagation(); go('tab.close', { tab: t.id }); }));
  el.prepend(pic);
  el.label = el.querySelector('span');
  el.mute = mute;
  return el;
}
// Вкладку отпустили над полосой: она встаёт туда, куда указывает курсор.
const isTab = e => [...e.dataTransfer.types].includes(TAB_DRAG);
document.querySelector('.tabs').addEventListener('dragover', e => { if (isTab(e)) { e.preventDefault(); e.dataTransfer.dropEffect = 'move'; } });
document.querySelector('.tabs').addEventListener('drop', e => {
  if (!isTab(e)) return;
  e.preventDefault();
  const up = state.layout === 'left', all = [...$('tabs').children].filter(x => !x.classList.contains('gone')), tab = +e.dataTransfer.getData(TAB_DRAG);
  let to = all.findIndex(x => { const r = x.getBoundingClientRect(); return up ? e.clientY < r.bottom : e.clientX < r.right; });
  if (to < 0) to = all.length;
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
  $('pins').hidden = !left;
  if (left) pins?.(s.pins);
  if (document.activeElement !== spaces) spaces.replaceChildren(...s.spaces.map(([id, n]) => h('option', { value: String(id), selected: id === s.space }, n)),
    h('hr'), h('option', { value: 'new' }, 'Новое пространство…'), h('option', { value: 'private' }, 'Приватная вкладка (Ctrl+Shift+N)'), h('option', { value: 'manage' }, 'Все вкладки и память (Shift+Esc)'));
  $('shell').classList.toggle('private', !!s.private);
  const list = $('tabs'), was = new Map([...list.children].map(e => [e, e.getBoundingClientRect()]));
  for (const [id, el] of tabs) if (!s.tabs.some(t => t.id === id)) {
    tabs.delete(id);
    el.style.width = el.offsetWidth + 'px';
    el.offsetWidth;
    el.classList.add('gone');
    setTimeout(() => el.remove(), 170);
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
    }
    el.title = t.title || t.url;
    for (const c of ['loading', 'asleep', 'live', 'private', 'pip', 'pinned']) el.classList.toggle(c, t[c]);
    el.classList.toggle('on', t.id === s.active);
    el.setAttribute('aria-selected', t.id === s.active);
    el.mute.hidden = !(t.muted || t.live);
    el.mute.title = t.muted ? 'Включить звук' : 'Выключить звук';
    el.mute.firstChild.replaceWith(icon(t.muted ? 'mute' : 'read'));
  }
  // Переставленные вкладки доезжают до нового места.
  for (const [el, r] of was) {
    const n = el.getBoundingClientRect(), dx = r.left - n.left, dy = r.top - n.top;
    if (el.isConnected && !el.classList.contains('gone') && !fresh.length && Math.abs(dx) + Math.abs(dy) > 40)
      el.animate([{ transform: `translate(${dx}px,${dy}px)` }, { transform: 'none' }], { duration: 240, easing: 'cubic-bezier(.2,.8,.3,1)' });
  }
  if (fresh.length) { list.offsetWidth; fresh.forEach(e => e.classList.remove('born')); }
  first = false;
  $('load').classList.toggle('on', !!s.tabs.find(t => t.id === s.active)?.loading);
  maxBtn.title = s.maximized ? 'Вернуть размер' : 'Развернуть';
  maxBtn.firstChild.replaceWith(icon(s.maximized ? 'unmax' : 'max'));
  back.disabled = !s.back; fwd.disabled = !s.forward;
  if (again.busy !== s.loading) {
    again.busy = s.loading;
    again.title = s.loading ? 'Остановить загрузку' : 'Обновить (F5)';
    again.setAttribute('aria-label', again.title);
    again.firstChild.replaceWith(icon(s.loading ? 'close' : 'reload'));
  }
  talk.hidden = !s.session;
  if (s.session) {
    const src = { all: 'Звук всех вкладок Vigil', subs: 'Субтитры видео', search: 'Ищу субтитры', ask: 'Жду вашего ответа' }[s.session.source], where = s.session.cloud ? `облако ${s.session.cloud}` : 'локально';
    talk.title = `Перевод. Источник: ${src}. Обработка: ${where}. Нажмите, чтобы остановить`;
    talk.setAttribute('aria-label', talk.title);
    talk.replaceChildren(h('i'), h('span', {}, `${src}, ${where}`));
  }
  popup.hidden = !s.popup;
  zoom.hidden = s.zoom === 100; zoom.textContent = s.zoom + '%';
  loads.hidden = !s.downloads;
  loads.classList.toggle('going', s.downloading != null);
  loads.style.setProperty('--p', s.downloading ?? 1);
  safety(s.url);
  if (!typing) $('url').value = /^vigil:\/\/localhost\/home/.test(s.url) ? '' : s.url;
  const flag = (b, on, off) => { b.classList.toggle('on', !!on); b.setAttribute('aria-pressed', !!on); b.disabled = !!off; };
  flag(star, s.marked, s.internal);
  flag(page, s.translate); flag(read, s.reading); flag(voice, s.live); flag(panel, s.panel);
  flag(pip, s.pip);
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
vigil.listen('state', draw);
vigil.listen('blocked', n => { state.blocked = n; shielded(n); });
vigil.listen('focus', () => { $('url').focus(); $('url').select(); });
$('url').onfocus = async () => {
  typing = true;
  $('url').select();
  const list = await vigil.call('history').catch(() => []);
  $('hist').replaceChildren(...list.map(l => h('option', { value: l.url }, l.title)));
};
// Щелчок ставит курсор и снимает выделение, поэтому выделяем адрес ещё раз после него.
let picked = false;
$('url').addEventListener('pointerdown', () => { picked = document.activeElement !== $('url'); });
$('url').addEventListener('click', () => { if (picked && $('url').selectionStart === $('url').selectionEnd) setTimeout(() => $('url').select()); picked = false; });
$('url').onblur = () => { typing = false; if (state) draw(state); };
$('url').onkeydown = e => { if (e.key === 'Escape') $('url').blur(); };
$('form').onsubmit = e => { e.preventDefault(); go('nav', { value: $('url').value }); typing = false; $('url').blur(); };
vigil.call('state').then(s => { draw(s); if (strip) vigil.painted(); else go('ready'); });
