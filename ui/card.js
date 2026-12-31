'use strict';
// Карточка поверх страницы: вопрос сайта, сведения о нём, упавшая или зависшая страница.
const card = document.getElementById('card');
const act = (value, id) => vigil.call('card.do', id == null ? { value } : { value, id }).catch(() => {});
const btn = (t, f, cls = '') => h('button.btn' + cls, { type: 'button', onclick: f }, t);
const day = s => new Date(s * 1000).toLocaleDateString(LANG, { day: 'numeric', month: 'long', year: 'numeric' });
const host = s => s.replace(/^https?:\/\//, '');
let shown = '';
const forms = {
  plea: s => [h('h2', {}, h('span', {}, 'Сайт просит разрешение')), h('p.site', {}, host(s.site)),
    h('p.plea', {}, icon(PERMS[s.kind][1]), h('b', {}, PERMS[s.kind][0])),
    s.other && h('p.muted', {}, 'Просит встроенная в страницу часть другого сайта.'),
    h('p.muted', {}, s.private ? 'Ответ забудется вместе с приватной вкладкой.' : 'Ответ запомнится. Изменить его можно в сведениях о сайте и в настройках.'),
    h('div.btns', {}, btn('Разрешить', () => act('yes', s.id), '.main'), btn('Запретить', () => act('no', s.id)), btn('Не сейчас', () => act('later', s.id)))],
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
  hung: s => [h('h2', {}, h('span', {}, 'Страница не отвечает')), h('p.site', {}, s.title), h('p.muted', {}, 'Можно подождать или загрузить её заново. Введённый текст при перезагрузке пропадёт.'),
    h('div.btns', {}, btn('Подождать', () => act('wait'), '.main'), btn('Перезагрузить', () => act('again')), btn('Закрыть вкладку', () => act('close')))],
  gone: s => [h('div.fallen', {}, h('h1', {}, 'Вкладка упала'), h('p.site', {}, s.title), h('p', {}, s.times > 2 ? 'Эта страница падает снова и снова. Возможно, ей не хватает памяти: закройте лишние вкладки.' : 'Страница перестала работать, но остальные вкладки это не задело.'),
    h('div.btns', {}, btn('Перезагрузить', () => act('again'), '.main'), btn('Закрыть вкладку', () => act('close'))))],
};
function draw(s) {
  if (!s) return;
  document.body.className = s.mode;
  card.replaceChildren(...forms[s.mode](s).flat().filter(Boolean));
  const key = s.mode + s.id;
  if (s.mode === 'plea' && key !== shown) {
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
vigil.listen('card', draw);
document.fonts.ready.then(() => vigil.call('card')).then(draw);
