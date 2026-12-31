'use strict';
const $ = id => document.getElementById(id);
let v = null, langs = [], games = [], found = null, spoken = -1;
const ahead = new Map();
$('x').append(iconButton('close', 'Закрыть панель', () => vigil.call('panel')));
const say = (text, err) => {
  if (err) { $('err').textContent = text; $('err').hidden = false; }
  const last = $('log').lastElementChild;
  if (err && last?.dataset.err === text) return;
  log(h(err ? 'div.err' : 'div', err ? { 'data-err': text } : {}, text));
};
function log(node) {
  const l = $('log'), stick = l.scrollTop + l.clientHeight > l.scrollHeight - 40;
  l.append(node);
  while (l.children.length > 200) l.firstChild.remove();
  if (stick) l.scrollTop = l.scrollHeight;
}
const act = (ic, label, cmd, title) => h('button.btn', { type: 'button', title, onclick: () => vigil.call(cmd).catch(e => say(e.message, true)) }, icon(ic), label);
const bPage = act('page', 'Страница', 'page', 'Alt+T'), bSel = act('select', 'Выделенное', 'selection', 'Alt+S'), bRead = act('read', 'Вслух', 'read', 'Прочитать статью голосом на вашем языке');
$('acts').append(bPage, bSel, bRead);
$('live').onclick = () => vigil.call('live').catch(e => say(e.message, true));

const pick = (path, list, val, label) => h('div.row', {}, h('label', { for: path }, label),
  h('select', { id: path, onchange: e => vigil.set(path, e.target.value) }, list.map(([a, b]) => h('option', { value: a, selected: a === val }, b))));
const flip = (path, val, label) => h('label.row', {}, h('span', {}, label), h('input', { type: 'checkbox', checked: val, onchange: e => vigil.set(path, e.target.checked) }));
const slide = (path, val, label, min, max, step, show) => {
  const out = h('output', {}, show(val));
  return h('label.slider', {}, h('span', {}, label), out, h('input', { type: 'range', min: String(min), max: String(max), step: String(step), value: String(val),
    oninput: e => { out.textContent = show(+e.target.value); }, onchange: e => vigil.set(path, +e.target.value) }));
};
const pct = x => Math.round(x * 100) + '%';
function options() {
  $('opts').replaceChildren(
    pick('voice.source', [['auto', 'Определять самому'], ...langs], v.source, 'Говорят на'),
    pick('voice.target', langs, v.target, 'Переводить на'),
    pick('voice.game', [['auto', found && v.game === 'auto' ? `Сам: ${found}` : 'Определять самому'], ['off', 'Без словаря'], ...games], v.game, 'Словарь игры'),
    pick('voice.captions', [['off', 'Выключены'], ['text', 'Только перевод'], ['both', 'Оригинал и перевод']], v.captions, 'Субтитры'),
    flip('voice.speak', v.speak, 'Озвучивать голосом'),
    slide('voice.rate', v.rate, 'Скорость голоса', .7, 2, .05, x => x.toFixed(2) + '×'));
}
async function setup() {
  const s = await vigil.call('ai.status');
  const hurt = s.parts.some(p => p.health === 'broken');
  const need = hurt || (s.hears && v.stt === 'local' && !s.stt) || (v.mt === 'local' && !s.mt);
  $('setup').hidden = !need;
  if (!need) return;
  const bar = h('progress', { hidden: true }), text = h('p.muted', { role: 'status' }), b = h('button.btn', { type: 'button' }, 'Скачать модели');
  b.onclick = async () => {
    b.disabled = true; text.textContent = 'Ищу файлы…';
    try { await vigil.call('ai.install'); await setup(); } catch (e) { text.textContent = e.message; b.disabled = false; bar.hidden = true; }
  };
  vigil.listen('progress', p => { if (p.bench) return; bar.hidden = false; bar.max = p.total || 1; bar.value = p.done; text.textContent = `${p.label}: ${(p.done / 1e6).toFixed(0)} из ${(p.total / 1e6).toFixed(0)} МБ`; });
  $('setup').replaceChildren(h('div.note', {}, h('p', {}, hurt ? 'Файлы переводчика повреждены, их нужно скачать заново.' : 'Для перевода без интернета нужны модели, примерно 1,4 ГБ. Скачиваются один раз.'), h('div.row', {}, b), bar, text));
}
function session(x) {
  $('session').hidden = !x;
  if (!x) return;
  $('session').replaceChildren(h('dt', {}, 'Источник'), h('dd', {}, { all: 'Звук всех вкладок Vigil', subs: 'Субтитры этого видео', search: 'Ищу субтитры видео', ask: 'Жду вашего ответа' }[x.source]),
    h('dt', {}, 'Режим'), x.cloud ? h('dd.out', {}, `Облако, ${x.cloud}`) : h('dd', {}, 'Локально'));
}
// Два независимых регулятора. Действуют сразу, пока их тянут; на диск значение попадает, когда отпустили.
const levels = {};
for (const [which, name] of [['original', 'Оригинал'], ['voice', 'Озвучка']]) {
  const out = h('output'), at = (e, done) => { out.textContent = e.target.value + '%'; vigil.call('level', { which, value: e.target.value / 100, done }).catch(() => {}); };
  const bar = h('input', { type: 'range', min: '0', max: '100', step: '1', 'aria-label': 'Громкость: ' + name, oninput: e => { bar.held = true; at(e, false); }, onchange: e => { bar.held = false; at(e, true); } });
  levels[which] = { bar, out };
  $('levels').append(h('label.slider', {}, h('span', {}, name), out, bar));
}
const levelNote = h('p.muted', { role: 'status', hidden: true });
$('levels').prepend(h('h2', {}, 'Громкость'));
$('levels').append(levelNote);
function volume(l) {
  for (const [k, { bar, out }] of Object.entries(levels)) if (!bar.held) { bar.value = Math.round(l[k] * 100); out.textContent = Math.round(l[k] * 100) + '%'; }
  const say = !l.reach ? 'Плеер встроен с другого сайта: громкость оригинала убавляйте в нём самом.'
    : l.limited ? `На слух Vigil слышит то же, что и вы, поэтому совсем выключить оригинал нельзя: оставлено ${Math.round(l.least * 100)}%. С субтитрами видео можно и 0%.`
      : l.private ? 'В приватной вкладке громкость запоминается только до её закрытия.' : '';
  levelNote.hidden = !say; levelNote.textContent = say;
}
function chat(c) {
  $('chat').hidden = !c;
  if (!c) return;
  const bad = c.on && !['ok', 'closed', null].includes(c.state);
  const note = !c.live ? (c.on ? 'Включено. Продолжится на странице прямого эфира.' : 'Откройте прямой эфир: в записях и каталоге чат не переводится.')
    : !c.on ? 'Перевод появится под сообщениями в чате.'
      : c.state === 'closed' ? 'Чата на странице не видно. Разверните его или войдите в Twitch, если канал этого требует.'
        : bad ? `Не получается, пробую ещё: ${c.state}` : `Перевожу, ${c.cloud ? 'облако ' + c.cloud : 'локально'}.`;
  $('chat').replaceChildren(h('button.btn' + (c.on ? '.on' : ''), { type: 'button', 'aria-pressed': String(c.on), disabled: !c.live && !c.on, onclick: () => vigil.call('chat').catch(e => say(e.message, true)) }, c.on ? 'Не переводить чат' : 'Переводить чат'),
    h(bad ? 'p.note' : 'p.muted', { role: 'status' }, note));
}
const DATA = {
  chat: 'сообщения чата Twitch. Имена авторов, ссылки, упоминания и смайлы не передаются',
  audio: 'звук', text: 'текст для перевода: субтитры, страницы и выделенное', speech: 'переведённый текст для озвучки', patch: 'текст патча, который вы разбираете' };
let asked = '';
function ask(q) {
  const key = JSON.stringify(q);
  if (key === asked) return;
  asked = key;
  $('ask').hidden = !q;
  if (q) $('err').hidden = true;
  if (!q) return;
  const yes = (t, args) => h('button.btn.main', { type: 'button', onclick: () => vigil.call('ask.yes', args).catch(e => say(e.message, true)) }, t);
  const no = t => h('button.btn', { type: 'button', onclick: () => vigil.call('ask.no') }, t);
  if (q.kind === 'shared') $('ask').replaceChildren(h('h2', {}, 'Звук всех вкладок Vigil'),
    h('p', {}, 'У этого видео нет субтитров, поэтому перевод пойдёт на слух. Windows отдаёт звук браузера целиком: будут слышны все вкладки, включая приватные. Лишние лучше заглушить.'),
    h('p', {}, 'По умолчанию этот звук обрабатывается только на вашем компьютере.'),
    h('div.row', {}, yes('Начать', {}), no('Не переводить')));
  else $('ask').replaceChildren(h('h2', {}, 'Отправлять данные в облако?'),
    h('p', {}, 'Сервер ', h('b', {}, q.host), ' получит:'), h('ul', {}, q.data.map(d => h('li', {}, d === 'audio' && q.all ? 'звук всех вкладок Vigil, включая приватные' : DATA[d]))),
    h('p.muted', {}, 'Согласие запомнится для этого сервера. Отозвать его можно в настройках переводчика.'),
    h('div.row', {}, yes('Отправлять', { host: q.host }), no('Не отправлять')));
  $('ask').scrollIntoView({ block: 'nearest' });
}
vigil.listen('forget', () => { $('log').replaceChildren(); ahead.clear(); });
vigil.listen('state', s => {
  $('live').textContent = s.live ? 'Остановить перевод' : 'Переводить видео';
  session(s.session); ask(s.ask); volume(s.levels); chat(s.chat);
  if (s.fault) { $('err').textContent = s.fault; $('err').hidden = false; } else if (s.live) $('err').hidden = true;
  if (s.game !== found) { found = s.game; if (v && !$('opts').contains(document.activeElement)) options(); }
  bPage.classList.toggle('on', s.translate); bRead.classList.toggle('on', s.reading);
  if (!s.live) $('status').textContent = 'По субтитрам видео, а если их нет, на слух. Alt+V';
});
vigil.listen('voice', e => {
  if (e.kind === 'clip') ahead.set(e.i, e);
  if (e.kind === 'sync') {
    const c = ahead.get(e.i);
    if (c && e.i !== spoken) { spoken = e.i; log(h('div', {}, c.text, c.text !== c.source && h('small', {}, c.source))); }
    $('status').textContent = e.ready ? 'Голос идёт вместе с видео, без задержки.' : 'Готовлю перевод…';
  }
  if (e.kind === 'status') { ahead.clear(); spoken = -1; }
  if (e.kind === 'status') $('status').textContent = e.text;
  if (['status', 'line', 'sync'].includes(e.kind)) $('err').hidden = true;
  if (e.kind === 'lag') $('status').textContent = 'Компьютер не успевает: часть фраз пропущена. Выберите модель быстрее в настройках.';
  if (e.kind === 'error') say(e.text, true);
  if (e.kind === 'stopped' && e.error) say(e.error, true);
  if (e.kind === 'line') {
    log(h('div', {}, e.text, !e.same && h('small', {}, e.source)));
    $('status').textContent = `Слушаю. Задержка ${(e.ms / 1000).toFixed(1).replace('.', ',')} с`;
  }
});
vigil.listen('settings', s => { const key = x => [x.stt, x.mt, x.stt_quality].join(); const ch = key(s.voice) !== key(v); v = s.voice; if (ch) setup(); if (!$('opts').contains(document.activeElement)) options(); });
(async () => {
  const s = await vigil.call('settings');
  v = s.settings.voice; langs = s.langs; games = s.games;
  options(); setup();
  vigil.on('state', await vigil.call('state'));
  vigil.painted();
})();
