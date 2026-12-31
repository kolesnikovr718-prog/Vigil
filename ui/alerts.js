'use strict';
const main = document.getElementById('main');
const btn = (t, f, cls = '') => h('button.btn' + cls, { type: 'button', onclick: f }, t);
const CC = [['ru', 'Россия'], ['kz', 'Казахстан'], ['by', 'Беларусь'], ['ua', 'Украина'], ['ge', 'Грузия'], ['am', 'Армения'], ['uz', 'Узбекистан'], ['tr', 'Турция'], ['de', 'Германия'], ['pl', 'Польша'], ['gb', 'Великобритания'], ['us', 'США']];
let S, prices = {}, notices = [], error = '', air = { names: [], state: {} }, airNote = '';
const save = wishes => vigil.set('news.wishes', wishes).then(() => { S.wishes = wishes; draw(); load(); });
const onAir = (cmd, value) => vigil.call(cmd, { value }).then(a => { air = a; airNote = ''; }, e => { airNote = e.message; }).then(draw);
function streams() {
  const q = h('input', { placeholder: 'Имя канала или ссылка на Twitch', onkeydown: e => { if (e.key === 'Enter') add(); } }), add = () => { const v = q.value.trim(); q.value = ''; if (v) onAir('air.add', v); };
  return [h('div.head', { style: 'margin-top:2rem' }, h('h2', {}, 'Эфиры на Twitch')),
    air.names.length ? h('div.streams', {}, air.names.map(n => {
      const a = air.state[n];
      return h('div' + (a?.live ? '.live' : ''), {}, h('i'), h('a', { href: `https://www.twitch.tv/${n}` }, h('b', { 'data-raw': '' }, n)), h('span.muted', {}, !a ? 'проверяю…' : a.unknown ? 'не удалось узнать' : a.live ? 'в эфире' : 'не в эфире'), btn('Убрать', () => onAir('air.off', n)));
    })) : h('p.muted', {}, 'Добавьте канал, и Vigil сообщит, когда начнётся эфир. Вход в Twitch не нужен.'),
    airNote && h('p.note', {}, airNote),
    h('div.listed', { style: 'max-width:34rem;margin-top:1rem' }, h('div', {}, q, btn('Добавить', add)))];
}
function draw() {
  // Пока человек печатает, поле под рукой не пересоздаётся.
  if (document.activeElement?.tagName === 'INPUT' && document.activeElement.value) { clearTimeout(draw.late); draw.late = setTimeout(draw, 1500); return; }
  const q = h('input', { placeholder: 'Название игры в Steam' }), found = h('div.listed');
  const find = async () => {
    try {
      const r = await vigil.call('games.find', { value: q.value });
      found.replaceChildren(...(r.length ? r.slice(0, 6).map(g => h('div', {}, h('span', {}, g.name), btn('Следить', () => save([...S.wishes.filter(w => w.id !== g.id), { ...g, below: 0 }])))) : [h('p.muted', {}, 'Ничего не нашлось.')]));
    } catch (e) { found.replaceChildren(h('p.note', {}, e.message)); }
  };
  q.onkeydown = e => { if (e.key === 'Enter') find(); };
  const wish = w => {
    const p = prices[w.id];
    return h('div.wish', {}, h('a', { href: `https://store.steampowered.com/app/${w.id}/` }, w.name),
      h('span.p', {}, p ? [p.off > 0 && h('s', {}, (p.was / 100).toLocaleString(LANG)), p.text, p.off > 0 && h('span.off', {}, `−${p.off}%`)] : h('span.muted', {}, 'цены нет')),
      h('label', {}, 'не дороже', h('input', { type: 'number', min: '0', value: w.below ? String(w.below) : '', placeholder: 'любая скидка', onchange: e => save(S.wishes.map(x => x.id === w.id ? { ...x, below: Math.max(0, Math.round(+e.target.value) || 0) } : x)) })),
      btn('Убрать', () => save(S.wishes.filter(x => x.id !== w.id))));
  };
  main.replaceChildren(...[h('div.head', {}, h('h1', {}, 'Уведомления')),
    notices.length ? h('div.block', {}, notices.slice(0, 20).map(n => h('a.notice', { href: n.url.replace('vigil://localhost', '') }, h('b', {}, n.title), h('span.muted', {}, ago(n.time)), h('p', {}, n.text))))
      : h('div.block', {}, blank('bell', 'Уведомлений пока нет', 'Здесь появятся новые патчи ваших игр, скидки и эфиры.', 'Добавить игру', '/games.html#new')),
    ...streams(),
    h('div.head', { style: 'margin-top:2rem' }, h('h2', {}, 'Скидки в Steam'), h('label.row', { style: 'margin:0' }, h('span', {}, 'Магазин'), h('select', { style: 'width:auto', onchange: e => vigil.set('news.country', e.target.value).then(() => { S.country = e.target.value; load(); }) }, CC.map(([a, b]) => h('option', { value: a, selected: a === S.country }, b))))),
    error && h('p.note', {}, error),
    ...S.wishes.map(wish), !S.wishes.length && h('p.muted', {}, 'Добавьте игру, и браузер сообщит, когда на неё появится скидка или цена опустится до вашей.'),
    h('div.listed', { style: 'max-width:34rem;margin-top:1rem' }, h('div', {}, q, btn('Найти', find)), found),
    h('p.muted', { style: 'margin-top:1.5rem' }, 'Патчи и цены проверяются каждые 20 минут, эфиры каждые 2 минуты, пока Vigil открыт. За какими патчами следить, выбирается ', h('a', { href: '/games.html' }, 'в разделе «Игры»'), '.')].filter(Boolean));
}
function load() {
  if (!S.wishes.length) return;
  vigil.call('prices').then(p => { prices = p; error = ''; draw(); }, e => { error = 'Цены не загрузились: ' + e.message; draw(); });
}
vigil.listen('onair', s => { air.state = s; draw(); });
vigil.listen('notices', n => { notices = n; draw(); });
(async () => {
  [S, notices, air] = [(await vigil.call('settings')).settings.news, await vigil.call('notices', { read: true }), await vigil.call('air')];
  draw(); load(); vigil.painted();
})();
