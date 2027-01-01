'use strict';
// Карточка поверх страницы: вопрос сайта, сведения о нём, упавшая или зависшая страница.
const card = document.getElementById('card');
const act = (value, id) => vigil.call('card.do', id == null ? { value } : { value, id }).catch(() => {});
const btn = (t, f, cls = '') => h('button.btn' + cls, { type: 'button', onclick: f }, t);
const day = s => new Date(s * 1000).toLocaleDateString(LANG, { day: 'numeric', month: 'long', year: 'numeric' });
const host = s => s.replace(/^https?:\/\//, '');
let shown = '';
// Окно, из которого выпали стёкла. Каких нет, зависит от причины: по рисунку видно, что случилось.
function broken(why) {
  const NS = 'http://www.w3.org/2000/svg', el = (n, a, ...k) => { const e = document.createElementNS(NS, n); for (const [x, v] of Object.entries(a)) e.setAttribute(x, v); e.append(...k); return e; };
  const gone = { offline: [0, 1, 2, 3, 4, 5, 6, 7, 8, 9], dns: [2, 4, 5, 7], refused: [1, 4, 7], timeout: [3, 6], lost: [0, 5, 8], cert: [4], bad: [1, 5, 6] }[why] || [4];
  const panes = ['M60 14C44 27 35 41 32 56h28z', 'M60 14c16 13 25 27 28 42H60z', 'M30 60h28v24H29z', 'M62 60h28l1 24H62z', 'M29 88h29v24H28z', 'M62 88h29v24H62z', 'M28 116h30v24H28z', 'M62 116h29v24H62z', 'M28 144h30v22H28z', 'M62 144h29v22H62z'];
  const fall = [[-14, 12, -24], [10, 16, 30], [-20, 6, 14], [16, 8, -38], [0, 14, 52]];
  const g = panes.map((d, i) => el('path', { d, class: gone.includes(i) ? 'hole' : 'pane p' + i % 4 }));
  const bits = gone.slice(0, 5).map((_, i) => el('path', { d: 'M0 0l11 3-4 9-9-4z', class: 'bit p' + i % 4, transform: `translate(${60 + fall[i][0] * 1.7} ${184 + fall[i][1] / 3}) rotate(${fall[i][2]})` }));
  const seal = { offline: 'M44 100c10-9 22-9 32 0M50 107c6-5 14-5 20 0M57 114h6', timeout: 'M60 88a13 13 0 1 0 .01 0zM60 94v8l5 3', cert: 'M52 98h16v13H52zM55 98v-4a5 5 0 0 1 9-3' }[why];
  return el('svg', { viewBox: '0 0 120 200', class: 'fallwin', 'aria-hidden': 'true' }, el('path', { d: 'M60 4C36 22 23 44 23 66v106h74V66C97 44 84 22 60 4z', class: 'arch' }), ...g,
    el('path', { d: 'M16 172h88v7H16z', class: 'sill' }), ...bits, ...(seal ? [el('path', { d: seal, class: 'sealed' })] : []));
}
const WHY = {
  offline: ['Нет интернета', 'Проверьте Wi-Fi или кабель. Страница откроется сама, как только связь вернётся.'],
  dns: ['Такого сайта нет', 'Возможно, в адресе опечатка или сайт переехал.'],
  refused: ['Сайт не отвечает', 'Он выключен или не принимает соединения. С вашим интернетом всё в порядке.'],
  timeout: ['Сайт слишком долго молчит', 'Он перегружен или связь очень медленная. Попробуйте ещё раз чуть позже.'],
  lost: ['Связь оборвалась', 'Страница не успела загрузиться до конца.'],
  cert: ['Соединение небезопасно', 'Сертификат сайта не прошёл проверку: кто-то мог подменить страницу. Vigil не открывает её, чтобы не выдать ваши данные.'],
  bad: ['Страница не открылась', 'Сайт прислал ответ, который не удалось прочитать.'],
};
// Отчёт появляется в «Загрузках» только после щелчка. Отправляет его сам человек.
let sent = null;
function report(text, quiet) {
  const box = h('div.report1'), show = () => box.replaceChildren(...(sent ? [h('p', {}, T('Готово: «{}» в папке «Загрузки». Отправьте его разработчику.', sent)), h('div.btns', {}, btn('Показать файл', () => vigil.call('report.show').catch(() => {}), '.main'), btn('Закрыть', () => act('hide')))]
    : [h('p', {}, text), h('p.muted', {}, 'Паролей и адресов сайтов в нём нет, сам он никуда не уходит.'), h('div.btns', {}, btn('Сохранить отчёт', save, quiet ? '' : '.main'), btn('Не нужно', () => act('hide')))]));
  const save = async () => { try { sent = (await vigil.call('report')).name; } catch (e) { box.append(h('p.note', { role: 'alert' }, e.message)); return grow(); } show(); grow(); };
  show();
  return [box];
}
const grow = () => { const r = card.getBoundingClientRect(); vigil.call('card.size', { w: Math.ceil(r.width), h: Math.ceil(r.height) }).catch(() => {}); };
/** Под упавшей или зависшей страницей отчёт — скромная ссылка: сначала человеку нужна сама страница. */
const reportLink = () => { const b = h('button.link', { type: 'button', onclick: async () => { try { b.textContent = T('Отчёт «{}» лежит в «Загрузках»', (await vigil.call('report')).name); b.disabled = true; } catch (e) { b.textContent = e.message; } grow(); } }, 'Сохранить отчёт о проблеме'); return h('p', {}, b); };
const forms = {
  fail: s => [h('div.fallen.failed' + (s.again ? '.again' : ''), {}, broken(s.why), h('h1', {}, WHY[s.why][0]), h('p.site', { 'data-raw': '' }, s.host), h('p', {}, WHY[s.why][1]),
    h('div.btns', {}, h('button.btn.main', { type: 'button', disabled: s.again, onclick: () => act('again') }, s.again ? 'Пробую…' : 'Попробовать снова'),
      s.why === 'dns' && btn('Найти в поиске', () => act('find')), s.back && btn('Назад', () => act('back')), btn('Закрыть вкладку', () => act('close'))))],
  plea: s => [h('h2', {}, h('span', {}, 'Сайт просит разрешение')), h('p.site', {}, host(s.site)),
    h('p.plea', {}, icon(PERMS[s.kind][1]), h('b', {}, PERMS[s.kind][0])),
    s.other && h('p.muted', {}, 'Просит встроенная в страницу часть другого сайта.'),
    h('p.muted', {}, s.private ? 'Ответ забудется вместе с приватной вкладкой.' : 'Ответ запомнится. Изменить его можно в сведениях о сайте и в настройках.'),
    h('div.btns', {}, btn('Разрешить', () => act('yes', s.id), '.main'), btn('Запретить', () => act('no', s.id)), btn('Не сейчас', () => act('later', s.id)))],
  login: s => [h('header', {}, h('h2', {}, h('span', {}, 'Войти как')), iconButton('close', 'Закрыть', () => act('hide'))),
    s.names.map((n, i) => h('button.btn.who', { type: 'button', onclick: () => act('login', i) }, icon('user'), h('span', n.user ? { 'data-raw': '' } : {}, n.user || 'Без имени'), n.host && h('small', { 'data-raw': '' }, n.host)))],
  save: s => [h('h2', {}, h('span', {}, s.change ? 'Обновить пароль?' : 'Сохранить пароль?')), h('p.site', { 'data-raw': '' }, host(s.site)),
    h('p.plea', {}, icon('user'), h('b', s.user ? { 'data-raw': '' } : {}, s.user || 'Без имени')),
    h('p.muted', {}, s.change ? 'Для этого имени сохранён другой пароль. Новый займёт его место.' : 'Он ляжет в Vigil зашифрованным, а при следующем входе Vigil его предложит.'),
    h('div.btns', {}, btn(s.change ? 'Обновить' : 'Сохранить', () => act('yes', s.id), '.main'), btn('Не сейчас', () => act('later', s.id)), !s.change && btn('Никогда для этого сайта', () => act('no', s.id)))],
  info: s => {
    const c = s.security, bad = !s.secure || c && (c.error || c.state === 'insecure' || c.state === 'insecure-broken');
    const rows = c && c.issuer ? [['Кому выдан', c.subject], ['Кем выдан', c.issuer], ['Действует', T('с {} по {}', day(c.from), day(c.to))], ['Шифрование', [c.protocol, c.cipher].filter(Boolean).join(', ')]] : [];
    const kinds = Object.entries(s.may || {});
    return [h('header', {}, h('h2', {}, h('span', {}, host(s.site))), iconButton('close', 'Закрыть', () => act('hide'))),
      h('p.state' + (bad ? '.bad' : ''), {}, icon(bad ? 'unlock' : 'lock'), h('span', {}, !s.secure ? 'Соединение не зашифровано. Пароли и данные карт здесь может увидеть посторонний'
        : c?.error ? 'Сертификат сайта не прошёл проверку. Не вводите здесь личные данные' : !c ? 'Адрес защищённый. Проверяю сертификат…' : c.state === 'secure' ? 'Соединение зашифровано, сертификат действителен' : 'Соединение защищено не полностью: часть страницы загружена без шифрования')),
      c?.weak && h('p.note', {}, 'Сайт использует устаревшее шифрование.'),
      rows.length > 0 && h('dl', {}, rows.map(([a, b]) => [h('dt', {}, a), h('dd', {}, b)])),
      h('h3', {}, 'Разрешения'),
      kinds.length ? kinds.map(([k, v]) => h('label.rule', {}, h('span', {}, PERMS[k]?.[0] || k), h('select', { onchange: e => vigil.call('site.rule', { value: s.site, kind: k, to: { yes: true, no: false }[e.target.value] ?? null }).catch(() => {}) },
        [['yes', 'Разрешено'], ['no', 'Запрещено'], ['ask', 'Спрашивать']].map(([a, b]) => h('option', { value: a, selected: (a === 'yes') === v && a !== 'ask' }, b))))) : h('p.muted', {}, 'Этому сайту вы пока ничего не разрешали и не запрещали.')];
  },
  trouble: s => {
    const crash = s.kind === 'crash';
    return [h('header', {}, h('h2', {}, h('span', {}, crash ? 'Vigil закрылся из-за сбоя' : 'Сообщить о проблеме')), iconButton('close', 'Закрыть', () => act('hide'))),
      crash && h('p', {}, s.left ? 'Вкладки можно вернуть.' : s.kept ? 'Вкладки на месте, ничего не потерялось.' : 'Вкладки снова открыты.'),
      crash && s.left > 0 && h('div.btns', {}, btn(T('Вернуть вкладки: {}', s.left), () => act('tabs'), '.main')),
      ...report(crash ? 'Сохранить отчёт о проблеме? Он поможет понять, что сломалось.' : 'Vigil соберёт файл с версией, сведениями о компьютере и последними ошибками.', s.left > 0)];
  },
  hung: s => [h('h2', {}, h('span', {}, 'Страница не отвечает')), h('p.site', {}, s.title), h('p.muted', {}, 'Можно подождать или загрузить её заново. Введённый текст при перезагрузке пропадёт.'),
    h('div.btns', {}, btn('Подождать', () => act('wait'), '.main'), btn('Перезагрузить', () => act('again')), btn('Закрыть вкладку', () => act('close'))), reportLink()],
  gone: s => [h('div.fallen', {}, h('h1', {}, 'Вкладка упала'), h('p.site', {}, s.title), h('p', {}, s.times > 2 ? 'Эта страница падает снова и снова. Возможно, ей не хватает памяти: закройте лишние вкладки.' : 'Страница перестала работать, но остальные вкладки это не задело.'),
    h('div.btns', {}, btn('Перезагрузить', () => act('again'), '.main'), btn('Закрыть вкладку', () => act('close'))), reportLink())],
};
// Окошко настройки левой панели: маленькая схема окна, в которой панель двигают мышью.
const tune = (() => {
  const go = (cmd, args) => vigil.call(cmd, args).catch(() => {});
  let s, held = '', root;
  // Команды уходят по одной: следующая ждёт, пока применится прежняя.
  const queue = (() => { let next = null, wait = false; const run = () => { if (wait || !next) return; wait = true; const f = next; next = null; f().then(() => { wait = false; run(); }); }; return f => { next = f; run(); }; })();
  const map = h('div.tunemap'), pane = h('div.tunepane', {}, h('i'), h('i'), h('i')), knob = h('div.tuneknob', { role: 'slider', tabindex: '0', 'aria-label': 'Ширина панели', 'aria-valuemin': '150', 'aria-valuemax': '480' }, h('i'), h('i'));
  const out = h('output'), pin = h('input', { type: 'checkbox', onchange: () => go('side', { value: 'toggle' }) });
  const head = h('header', {}, h('h2', {}, 'Левая панель'), iconButton('close', 'Закрыть', () => act('hide')));
  map.append(h('div.tunebar'), pane, knob);
  const W = 320, scale = () => W / s.w, bar = 22;
  const paint = () => {
    const H = Math.round(Math.min(230, Math.max(150, W * s.h / s.w))), w = (s.wide ? s.size : 58) * scale();
    map.style.height = H + 'px';
    pane.style.width = w + 'px';
    knob.style.left = w + 'px';
    knob.style.top = bar + (H - bar) * s.grip / 100 + 'px';
    knob.setAttribute('aria-valuenow', s.size);
    out.textContent = s.wide ? s.size + ' px' : T('Только значки');
    pin.checked = s.side;
    return H;
  };
  const drag = (el, start, move, end) => el.addEventListener('pointerdown', e => {
    if (e.button || e.target.closest('button')) return;
    e.preventDefault();
    el.setPointerCapture(e.pointerId);
    start(e);
    el.addEventListener('pointermove', move);
    el.addEventListener('lostpointercapture', () => { el.removeEventListener('pointermove', move); end(); }, { once: true });
  });
  // Ширину и высоту ручки меняет одно движение.
  const at = e => {
    const r = map.getBoundingClientRect(), w = (e.clientX - r.left) / scale(), y = (e.clientY - r.top - bar) / (r.height - bar) * 100;
    s.grip = Math.round(Math.min(90, Math.max(10, y)));
    s.wide = !s.side || w >= 110;
    if (s.wide) s.size = Math.round(Math.min(480, Math.max(150, w)));
    paint();
    const want = s.wide ? s.size : 58, g = s.grip;
    queue(() => Promise.all([go('side.size', { w: want }), go('side.grip', { y: g })]));
  };
  drag(map, e => { held = 'map'; map.classList.add('held'); at(e); }, at, () => { held = ''; map.classList.remove('held'); const want = s.wide ? s.size : 58; queue(() => go('side.size', { w: want, done: true })); });
  drag(head, () => go('card.move', { grab: true }), () => queue(() => go('card.move', { grab: false })), () => {});
  knob.addEventListener('keydown', e => { const d = { ArrowLeft: -10, ArrowRight: 10 }[e.key], v = { ArrowUp: -5, ArrowDown: 5 }[e.key]; if (d) go('side.size', { w: s.size + d, done: true }); if (v) go('side.grip', { y: s.grip + v }); if (d || v) e.preventDefault(); });
  return now => {
    if (held) return null; // пока тянут, схема уже показывает нужное
    s = now;
    paint();
    return root ||= [head, h('p.muted', {}, 'Потяните край панели на схеме: вбок меняется ширина, вверх и вниз двигается ручка.'), map,
      h('div.tunerow', {}, h('span', {}, 'Ширина'), out), h('label.tunerow', {}, h('span', {}, 'Закрепить панель'), pin),
      h('div.btns', {}, btn('Готово', () => act('hide'), '.main'), btn('Вернуть как было', () => { go('side.size', { w: 224, done: true }); go('side.grip', { y: 50 }); }))];
  };
})();
function draw(s) {
  if (!s) return;
  if (s.mode === 'tune') {
    const kids = tune(s);
    if (!kids || document.body.className === 'tune' && shown === 'tune' && card.contains(kids[0]) && !s.fresh) return;
    document.body.className = 'tune';
    card.replaceChildren(...kids);
    shown = 'tune';
    const r = card.getBoundingClientRect();
    return void vigil.call('card.size', { w: Math.ceil(r.width), h: Math.ceil(r.height) }).catch(() => {});
  }
  if (s.mode !== 'trouble') sent = null;
  document.body.className = s.mode;
  card.replaceChildren(...forms[s.mode](s).flat().filter(Boolean));
  const key = s.mode + s.id;
  if ((s.mode === 'plea' || s.mode === 'save') && key !== shown) {
    // Случайный щелчок по странице не должен попасть в только что появившуюся кнопку.
    const b = [...card.querySelectorAll('button')];
    b.forEach(x => { x.disabled = true; });
    setTimeout(() => b.forEach(x => { x.disabled = false; }), 500);
  }
  shown = key;
  const r = card.getBoundingClientRect();
  vigil.call('card.size', { w: Math.ceil(r.width), h: Math.ceil(r.height) }).catch(() => {});
}
addEventListener('keydown', e => { if (e.key === 'Escape') act('hide'); });
// Связь вернулась: страница, которая ждала её, открывается сама.
let now = null;
vigil.listen('card', s => { now = s; });
addEventListener('online', () => { if (now?.mode === 'fail' && !now.again) setTimeout(() => act('again'), 700); });
vigil.listen('card', draw);
document.fonts.ready.then(() => vigil.call('card')).then(draw);
