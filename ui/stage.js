'use strict';
// Оверлей и окно второго монитора. Страницы сайтов лежат поверх этой, здесь только строки управления и пустые панели.
const main = document.getElementById('main'), over = main.classList.contains('overlay');
const btn = (t, f, cls = '', more = {}) => h('button.btn' + cls, { type: 'button', onclick: f, ...more }, t);
const NAME = { stream: 'Стрим', chat: 'Чат', guide: 'Гайд' };
let D, err = '', pull = null;
const run = (cmd, a) => vigil.call(cmd, a).then(() => { err = ''; }, e => { err = e.message; draw(); });
const set = (value, to) => run('stage.set', { value, to });
const ico = (n, title, f, on) => { const b = iconButton(n, title, f, on ? 'lit' : ''); if (on != null) b.setAttribute('aria-pressed', String(!!on)); return b; };
Object.assign(ICONS, { play: 'M8 5l11 7-11 7z', pause: 'M8 5v14M16 5v14', eye: 'M3 12c3-5 6-7 9-7s6 2 9 7c-3 5-6 7-9 7s-6-2-9-7zM12 9.500a2.500 2.500 0 1 0 .01 0z', tune: 'M5 8h9M18 8h1M5 16h1M10 16h9M16 6v4M8 14v4', home: 'M4 5h16v14H4zM9 12h6M12 9l-3 3 3 3', whole: 'M4 5h16v14H4zM4 9h16' });

function volume(spot, m) {
  const v = m.muted ? 0 : Math.round(m.volume * 100);
  const bar = h('input.vol', { type: 'range', min: '0', max: '100', value: String(v), title: 'Громкость', 'aria-label': 'Громкость', oninput: e => { pull = bar; vigil.call('stage.do', { spot, value: 'volume', to: e.target.value / 100 }).catch(() => {}); }, onchange: () => { pull = null; } });
  return bar;
}
/** Кнопки одной панели. */
function tools(spot, s) {
  const m = s.media, act = value => () => run('stage.do', { spot, value });
  return [
    m && ico(m.paused ? 'play' : 'pause', m.paused ? 'Продолжить' : 'Пауза', act('play')),
    m && ico(m.muted || !m.volume ? 'mute' : 'read', m.muted ? 'Включить звук' : 'Выключить звук', act('mute')),
    m && volume(spot, m),
    !s.chat && ico('voice', s.live ? 'Остановить перевод' : 'Переводить звук', () => run('stage.live', { spot }), s.live),
    s.chat && btn(s.chat.on ? 'Не переводить' : 'Переводить чат', () => run('stage.tr', { spot }), s.chat.on ? '.on' : '', { title: s.chat.cloud ? `Сообщения уйдут в облако ${s.chat.cloud}` : 'Перевод идёт на этом компьютере' }),
    !s.chat && ico('whole', s.only ? 'Показать страницу целиком' : 'Оставить только видео', act('only'), !s.only),
    ico('reload', 'Обновить страницу', act('reload')),
    ico('home', 'Вернуть во вкладку', () => run('stage.take', { spot })),
    ico('close', s.made ? 'Закрыть страницу' : 'Убрать из панели и остановить', () => run('stage.drop', { spot })),
  ];
}
const label = s => [s.private && 'Приватно. ', s.channel ? s.channel : s.title || s.url].filter(Boolean).join('');
function note(s) {
  if (D.ask) return h('p.warn', { role: 'alert' }, 'Vigil спрашивает разрешение в главном окне. ', btn('Открыть', () => run('stage.win', { value: 'main' })));
  if (D.fault && s?.live !== true) return h('p.warn', { role: 'alert' }, D.fault);
  return err && h('p.warn', { role: 'alert' }, err);
}

/** Выбор страницы для пустой панели. */
function picker(spot) {
  const url = h('input', { placeholder: 'Адрес или поиск', 'aria-label': 'Адрес', spellcheck: false, 'data-spot': spot });
  const here = spot === 'overlay' ? D.overlay.seat?.tab : D.second.panels.find(p => p.spot === spot)?.seat?.tab, list = D.tabs.filter(t => t.id !== here);
  return h('div.picker', {},
    h('form', { onsubmit: e => { e.preventDefault(); if (url.value.trim()) run('stage.put', { spot, value: url.value }); } }, url, h('button.btn', { type: 'submit' }, 'Открыть')),
    list.length > 0 && h('h3', {}, 'Открытые вкладки'),
    h('ul', {}, list.map(t => h('li', {}, h('button', { type: 'button', title: t.url, onclick: () => run('stage.put', { spot, tab: t.id }) }, h('b', {}, (t.private ? 'Приватно. ' : '') + t.title),
      h('small', {}, t.asleep ? 'Вкладка выгружена: страница откроется заново' : t.away ? 'Сейчас в другой панели, переедет сюда без перезагрузки' : 'Переедет сюда без перезагрузки'))))),
    !list.length && h('p.muted', {}, 'Вкладок с сайтами нет. Введите адрес.'));
}

// ---------- оверлей ----------
function overlay() {
  const o = D.overlay, s = o.seat, set2 = !s || o.cover;
  main.replaceChildren(...[
    h('header', { onmousedown: e => { if (e.button === 0 && !e.target.closest('button,input,select')) run('stage.win', { value: 'drag.over' }); } },
      h('b.name', { title: s?.url }, s ? label(s) : 'Игровой оверлей'), s && !o.cover && tools('overlay', s).slice(0, 6),
      s && ico('tune', o.cover ? 'Вернуться к странице' : 'Источник и настройки', () => run('stage.cover', { on: !o.cover }), o.cover),
      s && ico('eye', `Режим просмотра: мышь пройдёт к игре. ${D.keys[1] || ''}`, () => run('stage.touch', { on: false })),
      ico('min', `Скрыть. ${D.keys[0] || ''}`, () => run('stage.show', { on: false })), ico('close', 'Закрыть оверлей', () => run('stage.end'))),
    set2 && h('div.inner', {},
      note(s),
      o.exclusive && h('p.warn', {}, 'Игра работает в эксклюзивном полноэкранном режиме. Windows может не показать оверлей поверх неё: переключите игру в безрамочный режим или откройте ', btn('второй монитор', () => run('stage.open'))),
      s && h('section', {}, h('div.row', {}, h('span', {}, label(s)), tools('overlay', s).slice(-3))),
      !s && h('section', {}, h('h2', {}, 'Что показывать'), picker('overlay')),
      h('section', {}, h('label.opt', {}, h('span', {}, 'Непрозрачность'), h('input', { type: 'range', min: '20', max: '100', value: String(o.opacity), oninput: e => { pull = e.target; set('opacity', +e.target.value); }, onchange: () => { pull = null; } })),
        h('label.opt', {}, h('span', {}, 'Не останавливать видео, когда оверлей скрыт', h('small', {}, 'Звук и перевод продолжатся и займут процессор')), h('input', { type: 'checkbox', checked: o.keep, onchange: e => set('over.keep', e.target.checked) })),
        h('p.muted', {}, o.profile ? `Источник, место и вид запоминаются для профиля «${o.profile}».` : 'Настройки общие. С включённым игровым профилем они запоминаются для него.')),
      s && h('section', {}, h('h2', {}, 'Показать другое'), picker('overlay')),
      h('p.muted', {}, D.keys[0] && `Показать или скрыть: ${D.keys[0]}. `, D.keys[1] && `Просмотр или управление: ${D.keys[1]}. `, 'Клавиши меняются в настройках.'),
      D.bad.filter(Boolean).map(b => h('p.warn', { role: 'alert' }, b))),
    !set2 && note(s)].filter(Boolean));
}

// ---------- второй монитор ----------
function second() {
  const w = D.second, stream = w.panels[0].seat, talk = w.panels[1].seat, win = value => () => run('stage.win', { value });
  const k = w.panels.filter(p => p.show && p.box);
  const pane = p => {
    const s = p.seat, b = p.box, lost = p.spot === 'chat' && s && stream?.channel && s.channel && s.channel !== stream.channel;
    const offer = p.spot === 'chat' && stream?.channel && (!s || lost) && btn(`Чат канала ${stream.channel}`, () => run('stage.chat'), '.main', { title: 'Чат откроется отдельной страницей Twitch' });
    return h('section.pane', { style: `left:${b.x}px;top:${b.y}px;width:${b.w}px;height:${b.h}px`, 'aria-label': NAME[p.spot] },
      h('header', {}, h('b.name', { title: s?.url }, h('span', {}, NAME[p.spot]), s && ' ' + label(s)), lost && offer, s && tools(p.spot, s), ico('min', 'Скрыть панель', () => set(p.spot, false))),
      !s && h('div.inner', {}, offer && h('div.offer', {}, h('p', {}, `В панели «Стрим» открыт канал ${stream.channel}.`), offer), picker(p.spot)));
  };
  // Полосы между панелями: ими меняют размер.
  const bars = [];
  const bar = (what, wide, at, from, len, lo, hi) => {
    const now = wide ? { left: at + 'px', top: from + 'px', height: len + 'px' } : { top: at + 'px', left: from + 'px', width: len + 'px' };
    const e = h('div.grab' + (wide ? '.wide' : ''), { role: 'separator', tabindex: '0', 'aria-label': 'Изменить размер панелей', 'aria-orientation': wide ? 'vertical' : 'horizontal' });
    Object.assign(e.style, now);
    const to = v => set(what, (v - lo) / (hi - lo));
    e.onpointerdown = x => { x.preventDefault(); e.setPointerCapture(x.pointerId); e.classList.add('held'); let last = 0;
      e.onpointermove = m => { if (performance.now() - last > 30) { last = performance.now(); to(wide ? m.clientX : m.clientY); } };
      e.onpointerup = m => { e.onpointermove = null; pull = null; to(wide ? m.clientX : m.clientY); }; pull = e; };
    e.onkeydown = x => { const d = { ArrowLeft: -20, ArrowUp: -20, ArrowRight: 20, ArrowDown: 20 }[x.key]; if (d) { x.preventDefault(); to(at + 4 + d); } };
    bars.push(e);
  };
  const [a, b, c] = w.panels.map(p => p.show && p.box), between = (what, p, q, lo, hiX, hiY) => {
    if (p.x + p.w <= q.x) bar(what, true, p.x + p.w, Math.min(p.y, q.y), Math.max(p.h, q.h), lo.x, hiX); else bar(what, false, p.y + p.h, Math.min(p.x, q.x), Math.max(p.w, q.w), lo.y, hiY);
  };
  if (a && (b || c)) between('side', a, b || c, a, innerWidth, innerHeight);
  if (b && c) between('split', b, c, b, c.x + c.w, c.y + c.h);
  main.replaceChildren(...[
    h('header.top', { onmousedown: e => { if (e.button === 0 && !e.target.closest('button,input,select,label')) run('stage.win', { value: 'drag' }); }, ondblclick: e => { if (!e.target.closest('button,input,select,label')) run('stage.win', { value: 'max' }); } },
      h('h1', {}, 'Второй монитор'),
      h('div.tabs3', {}, w.panels.map(p => btn(NAME[p.spot], () => set(p.spot, !p.show), p.show ? '.on' : '', { 'aria-pressed': String(p.show) }))),
      h('select', { 'aria-label': 'Монитор', onchange: e => set('screen', e.target.value) }, w.screens.map(s => h('option', { value: s.name, selected: s.name === w.screen }, `${s.n}: ${s.w}×${s.h}, ${s.scale}%${s.main ? ', основной' : ''}`))),
      h('label.keep', { title: 'Когда окно свёрнуто или панель скрыта' }, h('input', { type: 'checkbox', checked: w.keep, onchange: e => set('keep', e.target.checked) }), 'Звук в фоне'),
      h('span.space'), ico('min', 'Свернуть', win('min')), ico('max', 'Развернуть', win('max')), ico('close', 'Закрыть окно: видео и перевод остановятся', () => run('stage.close'))),
    k.map(pane), bars, (w.lost || D.ask || err || D.fault) && h('div.strip', {}, w.lost && h('p.warn', {}, 'Выбранный монитор отключён. Окно вернётся на него, когда он появится.'), note(stream)),
    !k.length && h('p.none', {}, 'Все панели скрыты. Включите нужные кнопками сверху.')].flat().filter(Boolean));
  void talk;
}
function draw() {
  if (!D || pull) return;
  // Набранный адрес и место в списке переживают перерисовку.
  // Поля и списки ищем по панели: после загрузки страницы соседних полей становится меньше.
  const inputs = new Map([...main.querySelectorAll('.picker input')].map(e => [e.dataset.spot, [e.value, e === document.activeElement]]));
  const key = e => e.querySelector('.picker input')?.dataset.spot, at = new Map([...main.querySelectorAll('.inner')].map(e => [key(e), e.scrollTop]));
  over ? overlay() : second();
  for (const e of main.querySelectorAll('.picker input')) { const was = inputs.get(e.dataset.spot); if (was) { e.value = was[0]; if (was[1]) e.focus(); } }
  for (const e of main.querySelectorAll('.inner')) e.scrollTop = at.get(key(e)) || 0;
}
vigil.listen('stage', d => {
  D = d;
  // Пока тянут полосу или регулятор, строку под рукой не перестраиваем, но сами панели двигаются.
  if (!over && pull) for (const [i, p] of D.second.panels.entries()) { const e = main.querySelector(`.pane[aria-label=${NAME[p.spot]}]`), b = p.box; if (e && b) Object.assign(e.style, { left: b.x + 'px', top: b.y + 'px', width: b.w + 'px', height: b.h + 'px' }); void i; }
  draw();
});
vigil.call('stage').then(d => { D = d; draw(); vigil.painted(); });
