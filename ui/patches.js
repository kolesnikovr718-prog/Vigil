'use strict';
const main = document.getElementById('main');
let all = [], games = [], errors = [], at = 0, game = new URLSearchParams(location.search).get('game') || '', mine = false, loaded = false;
try { mine = localStorage.mine === '1'; } catch { }
/** Пропускает пустые места: иначе на странице появилось бы слово false. */
const fillMain = (...kids) => main.replaceChildren(...kids.flat().filter(Boolean));
const NAMES = { buff: 'Усилено', nerf: 'Ослаблено', new: 'Новое', fix: 'Исправлено', change: 'Изменено' };
const count = (k, n) => n > 0 && h('span.count.' + k, { title: NAMES[k] }, String(n));
function list() {
  document.title = 'Патчи';
  const name = games.find(g => g.id === game)?.name;
  if (!name) game = '';
  const set = v => { mine = v; try { localStorage.mine = v ? '1' : ''; } catch { } list(); };
  const chip = (v, t) => h('button.btn' + (game === v ? '.on' : ''), { type: 'button', 'aria-pressed': String(game === v), onclick: () => { game = v; list(); } }, t);
  const some = all.filter(p => !game || p.hub === game), items = mine ? some.filter(p => p.mine.length) : some;
  const wants = games.filter(g => (!game || g.id === game) && g.interests), here = game ? '/games.html#' + game : '/games.html';
  // Совпадений нет или интересов нет: говорим об этом и не прячем полный список.
  const none = !loaded ? 'Загружаю патчи…' : !games.length ? 'Вы пока не следите за патчами.' : !some.length ? 'Патчей пока нет.' : !mine || items.length ? '' : wants.length ? 'В последних патчах нет изменений по вашим интересам.' : 'Вы ещё не выбрали, что для вас важно в этих играх.';
  fillMain(h('div.head', {}, h('h1', {}, 'Патчи'), h('a', { href: here }, 'Игры и интересы')),
    h('div.chips', { role: 'group', 'aria-label': 'Какие изменения показывать' }, [[false, 'Все изменения'], [true, 'Для меня']].map(([v, t]) => h('button.btn' + (mine === v ? '.on' : ''), { type: 'button', 'aria-pressed': String(mine === v), onclick: () => set(v) }, t))),
    h('div.chips', {}, chip('', 'Все игры'), games.map(g => chip(g.id, g.name))),
    none && h('p.muted', { role: 'status' }, none, ' ', mine && some.length > 0 && h('button.btn', { type: 'button', onclick: () => set(false) }, 'Показать все патчи')),
    h('div', {}, items.map(p => h('a.patchrow', { href: '#' + p.gid + (all.some(x => x !== p && x.gid === p.gid) ? '&' + p.hub : '') }, h('b', {}, p.game), h('span', {}, p.title, mine && h('small.why', {}, whys(p).join(', '))),
      h('span.sum', {}, p.mine.length > 0 && h('span.count.me', { title: 'Изменений для вас' }, `Для вас: ${p.mine.length}`), count('buff', p.buffs), count('nerf', p.nerfs), count('new', p.added), count('fix', p.fixes), h('span', {}, ago(p.time)))))),
    ...errors.map(e => h('p.note', {}, e, '. Показано сохранённое.')), at > 0 && h('p.muted', {}, `Обновлено ${ago(at)}`));
}
const whys = p => [...new Set(p.mine.flatMap(m => m.why))];
function open(p) {
  document.title = `${p.game}: ${p.title}`;
  const by = k => p.lines.filter(l => l.tag === k);
  const col = k => h('section.' + k, {}, h('h2', {}, `${NAMES[k]}: ${by(k).length}`), by(k).length ? h('ul.lines', {}, by(k).map(l => h('li', {}, l.text))) : h('p.muted', {}, 'В этом патче ничего.'));
  const more = k => by(k).length > 0 && h('details.' + k, { open: k === 'new' }, h('summary', {}, h('span.count.' + k, {}, `${NAMES[k]}: ${by(k).length}`)), h('ul.lines', {}, by(k).map(l => h('li', {}, l.text))));
  const verdict = h('div'), ask = h('button.btn.main', { type: 'button' }, 'Разобрать с ИИ');
  ask.onclick = async () => {
    ask.disabled = true;
    verdict.replaceChildren(h('p.muted', { role: 'status' }, 'Читаю патч…'));
    try {
      const r = await vigil.call('patch.explain', { game: p.game, text: p.lines.map(l => l.text).join('\n') });
      const ul = (t, a) => a?.length > 0 && h('div', {}, h('h3', {}, t), h('ul', {}, a.map(x => h('li', {}, String(x)))));
      verdict.replaceChildren(h('section.verdict', {}, h('p', {}, r.summary), ul('Кто выиграл', r.winners), ul('Кто проиграл', r.losers), r.meta && h('div', {}, h('h3', {}, 'Что будет с метой'), h('p', {}, r.meta)), ul('Что попробовать', r.advice),
        h('p.muted', {}, 'Разбор написал ИИ. Точные цифры сверяйте с текстом патча ниже.')));
    } catch (e) { verdict.replaceChildren(h('p.note', {}, e.message, ' ', h('a', { href: '/settings.html#voice' }, 'Открыть настройки'))); }
    ask.disabled = false;
  };
  fillMain(h('p', {}, h('a', { href: '#' }, 'Все патчи')),
    h('div.head', { style: 'margin-top:.6rem' }, h('h1', {}, p.title), ask, h('button.btn', { type: 'button', onclick: () => vigil.call('page') }, 'Перевести'), h('button.btn', { type: 'button', onclick: () => vigil.call('read') }, 'Прочитать вслух')),
    h('div.meta', {}, h('span', {}, p.game), h('span', {}, ago(p.time)), h('a', { href: p.url, target: '_blank' }, 'Источник'), h('a', { href: '#full', onclick: e => { e.preventDefault(); document.getElementById('full').scrollIntoView(); } }, 'Полный текст')), verdict,
    forMe(p), (p.buffs + p.nerfs > 0) && h('div.balance', {}, col('buff'), col('nerf')), more('new'), more('fix'), more('change'),
    h('article.original', {}, h('h2', { id: 'full', style: 'margin-top:2rem' }, 'Полный текст'), p.lines.map(l => h(l.kind === 'h' ? 'h3' : l.kind, {}, l.text))));
  scrollTo({ top: 0, behavior: 'instant' });
}
/** Изменения по интересам. Сначала исходные строки, пересказ встаёт над ними, если он готов и ничего не исказил. */
function forMe(p) {
  const wants = games.find(g => g.id === p.hub)?.interests, edit = h('a', { href: '/games.html#' + p.hub }, wants ? 'Изменить интересы' : 'Выбрать, что для меня важно');
  if (!p.mine.length) return h('section.mine', {}, h('h2', {}, 'Для меня'), h('p.muted', {}, wants ? 'По вашим интересам в этом патче совпадений нет. Полный список ниже. ' : 'Отметьте героев, оружие или режимы, и здесь появятся только их изменения. ', edit));
  const rows = new Map(), note = h('p.muted'), go = h('button.btn', { type: 'button' }, 'Пересказать');
  const box = h('ul.mylines', {}, p.mine.map(m => {
    const l = p.lines[m.i], head = p.lines.slice(0, m.i).findLast(x => x.kind === 'h')?.text, short = h('p.short', { hidden: true }), src = h('p.src', {}, l.text);
    rows.set(m.i, [short, src]);
    return h('li' + (l.tag ? '.' + l.tag : ''), {}, short, src, h('small', {}, l.tag && h('span', {}, NAMES[l.tag] + '. '), head && head + '. ', 'Интерес: ', h('b', {}, m.why.join(', '))));
  }));
  const show = d => {
    if (!d) return;
    let kept = 0;
    for (const x of d.lines) {
      const r = rows.get(x.i);
      if (!r) continue;
      if (x.text && x.text !== r[1].textContent) { r[0].textContent = x.text; r[0].hidden = false; r[1].classList.add('small'); } else if (!x.text) kept++;
    }
    go.hidden = true;
    note.textContent = (d.by === 'cloud' ? 'Пересказал ИИ' : 'Перевёл локальный ИИ') + ', исходные строки под каждым пунктом.' + (kept ? ` Строк, где числа или направление не совпали с исходными: ${kept}, они оставлены как в патче.` : '') + (p.mine.length > d.lines.length ? ` Обработаны первые ${d.lines.length}.` : '');
  };
  const ask = make => vigil.call('patch.digest', { value: String(p.gid), game: p.hub, make });
  go.onclick = async () => {
    go.disabled = true; note.textContent = 'Готовлю пересказ…';
    try { show(await ask(true)); } catch (e) { note.replaceChildren('Пересказ недоступен: ' + e.message + '. Ниже строки из патча. ', h('a', { href: '/settings.html#voice' }, 'Настройки перевода')); }
    go.disabled = false;
  };
  ask(false).then(show, () => {});
  return h('section.mine', {}, h('div.head', {}, h('h2', {}, `Для меня: ${p.mine.length}`), go, edit), note, box);
}
function route() {
  const [gid, hub] = location.hash.slice(1).split('&'), p = all.find(x => String(x.gid) === gid && (!hub || x.hub === hub));
  p ? open(p) : list();
}
addEventListener('hashchange', route);
const take = d => { ({ items: all, games, errors, at } = d); loaded = true; };
main.append(h('p.muted', {}, 'Загружаю патчи…'));
vigil.listen('patches', d => { take(d); if (!location.hash.slice(1)) list(); });
vigil.call('patches').then(d => {
  take(d);
  route();
});
vigil.painted();
