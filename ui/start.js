'use strict';
// Первое знакомство: тема, игры и расположение вкладок. Каждый выбор действует сразу, пропустить можно на любом шаге.
const main = document.getElementById('main');
const POPULAR = [[570, 'Dota 2'], [730, 'Counter-Strike 2'], [2694490, 'Path of Exile 2'], [252490, 'Rust'], [1172470, 'Apex Legends'], [578080, 'PUBG: BATTLEGROUNDS'], [1245620, 'ELDEN RING'], [1086940, "Baldur's Gate 3"], [230410, 'Warframe'], [553850, 'HELLDIVERS 2'], [1091500, 'Cyberpunk 2077'], [413150, 'Stardew Valley']];
let step = 0, S, info, games = [], extra = [], found = null, note = '', busy = new Set(), way = 1;
const home = () => vigil.call('nav', { value: 'vigil://localhost/home.html' });
const has = app => games.find(g => g.steam === app);
async function toggle(app, name) {
  if (busy.has(app)) return;
  busy.add(app); note = '';
  try {
    const mine = has(app);
    if (mine) await vigil.call('game.remove', { value: mine.id });
    else await vigil.call('game.add', { value: name, app, sure: true });
    games = (await vigil.call('settings')).settings.news.games;
  } catch (e) { note = e.message; }
  busy.delete(app); draw();
}
const theme = t => h('button.theme', { type: 'button', 'aria-pressed': String(t.id === S.theme.preset), onclick: async () => { S.theme.preset = t.id; S.theme.colors = {}; draw(); await vigil.call('theme.pick', { value: t.id }).catch(e => { note = e.message; draw(); }); } },
  mockup(t), t.name);
const pic = u => h('img', { src: u, alt: '', referrerpolicy: 'no-referrer', onload: e => e.target.classList.add('ok'), onerror: e => e.target.remove() });
const tile = ([app, name]) => h('button.gametile', { type: 'button', 'aria-pressed': String(!!has(app)), onclick: () => toggle(app, name) }, h('span.art', {}, h('i', { 'data-raw': '' }, name[0]), pic(`https://cdn.cloudflare.steamstatic.com/steam/apps/${app}/header.jpg`)), h('b', { 'data-raw': '' }, name), h('span.picked', {}, icon('check')));
const LAYOUT = [['top', 'Сверху', 'Как в большинстве браузеров'], ['bottom', 'Снизу', 'Ближе к руке, верх экрана свободен'], ['left', 'Слева', 'Столбцом: видно длинные названия']];
const plan = ([id, name, text]) => h('button.plan', { type: 'button', 'aria-pressed': String(S.theme.tabs === id), onclick: () => { S.theme.tabs = id; draw(); vigil.set('theme.tabs', id); } }, h('span.scheme.' + id, { 'aria-hidden': 'true' }, h('i'), h('i'), h('i'), h('i')), h('b', {}, name), h('small', {}, text));
const STEPS = [
  { title: 'Выберите тему', text: 'Она сразу применится ко всему браузеру. Поменять её можно в настройках.', body: () => [h('div.themes', { role: 'group', 'aria-label': 'Тема' }, info.presets.filter(t => !GAMELOOK.has(t.id)).map(theme)), h('h3', {}, 'Темы под игры'), h('div.themes.few', { role: 'group', 'aria-label': 'Темы под игры' }, info.presets.filter(t => GAMELOOK.has(t.id)).map(theme))] },
  { title: 'Во что вы играете?', text: 'Vigil будет показывать патчи, скидки и новости этих игр на главной странице.', body: () => {
    const q = h('input', { placeholder: 'Другая игра из Steam', 'aria-label': 'Другая игра из Steam', value: STEPS.typed || '', oninput: e => { STEPS.typed = e.target.value; } });
    const find = async e => { e.preventDefault(); if (!q.value.trim()) return; note = ''; try { found = (await vigil.call('games.find', { value: q.value })).slice(0, 4); } catch (x) { note = x.message; } draw(); };
    const add = g => { if (![...POPULAR, ...extra].some(x => x[0] === g.id)) extra.push([g.id, g.name]); found = null; STEPS.typed = ''; if (has(g.id)) draw(); else toggle(g.id, g.name); };
    return [h('div.gametiles', {}, [...extra, ...POPULAR].map(tile)), h('form.pathrow', { onsubmit: find }, q, h('button.btn', { type: 'submit' }, icon('search'), 'Найти')),
      found && (found.length ? h('div.chips', {}, found.map(g => h('button.btn', { type: 'button', 'data-raw': '', onclick: () => add(g) }, g.name))) : h('p.muted', {}, 'Ничего не нашлось.'))];
  } },
  { title: 'Где держать вкладки?', text: 'Попробуйте: вкладки переедут сразу.', body: () => [h('div.plans', { role: 'group', 'aria-label': 'Расположение вкладок' }, LAYOUT.map(plan)),
    S.theme.tabs !== 'left' && h('label.opt', {}, h('span', {}, 'Левая панель выезжает у края', h('small', {}, 'Закреплённые сайты и папки: подведите курсор к левому краю окна')), h('input', { type: 'checkbox', checked: S.theme.side_peek, onchange: e => { S.theme.side_peek = e.target.checked; vigil.set('theme.side_peek', e.target.checked); } }))] },
];
let drawn = -1;
function draw() {
  const s = STEPS[step], end = step === STEPS.length - 1, moved = drawn !== step;
  drawn = step;
  const body = h('div.startbody', {}, h('h1', {}, s.title), h('p.muted', {}, s.text), s.body(), note && h('p.note', { role: 'alert' }, note));
  if (moved) body.classList.add(way > 0 ? 'fromright' : 'fromleft');
  const go = d => { way = d; step += d; note = ''; draw(); scrollTo({ top: 0, behavior: 'instant' }); };
  main.replaceChildren(h('div.start', {},
    h('div.starthead', {}, h('span.brand', {}, 'Vigil'), h('ol.dots', { 'aria-label': T('Шаг {} из {}', step + 1, STEPS.length) }, STEPS.map((_, i) => h('li' + (i === step ? '.on' : i < step ? '.done' : '')))), h('button.link', { type: 'button', onclick: home }, 'Пропустить')),
    body,
    h('div.startfoot', {}, step > 0 ? h('button.btn', { type: 'button', onclick: () => go(-1) }, 'Назад') : h('span'), end && h('a', { href: '/import.html#first' }, 'Перенести закладки и пароли из другого браузера'),
      h('button.btn.main', { type: 'button', onclick: () => end ? home() : go(1) }, end ? 'Готово' : 'Дальше'))));
}
vigil.call('settings').then(s => { info = s; S = s.settings; games = S.news.games; draw(); }).finally(() => vigil.painted());
