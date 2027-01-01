'use strict';
const main = document.getElementById('main'), born = performance.now();
const pic = u => h('img', { src: u, alt: '', decoding: 'async', referrerpolicy: 'no-referrer', onload: e => { if (performance.now() - born < 700) e.target.style.transition = 'none'; e.target.classList.add('ok'); }, onerror: e => e.target.remove() });
const blocks = {
  search: () => {
    const q = h('input', { placeholder: 'Поиск или адрес', 'aria-label': 'Поиск или адрес', spellcheck: false });
    return h('section.search', {}, h('div.brand', {}, 'Vigil'), h('form', { onsubmit: e => { e.preventDefault(); vigil.call('nav', { value: q.value }); } }, q));
  },
  today: () => {
    const el = h('section.block.today', { hidden: true }), day = new Date().toDateString();
    if (keep('today') === day) return el;
    const get = (cmd, a) => vigil.call(cmd, a).catch(() => null), H = 3600;
    el.done = Promise.all([get('today'), get('patches'), get('air'), get('notices'), get('hub')]).then(([t, p, air, all, hub]) => {
      const now = Date.now() / 1000, morning = new Date().setHours(0, 0, 0, 0) / 1000, yesterday = morning - 86400, rows = [];
      const row = (pic, kids, href) => rows.push(h(href ? 'a' : 'div', href ? { href } : {}, icon(pic), h('span', {}, kids)));
      // Игра в списке может называться иначе, чем её программа.
      const known = n => hub?.games.find(g => plain(g.name) === plain(n))?.name || { cs2: 'Counter-Strike 2', dota2: 'Dota 2', dota: 'Dota 2' }[n.toLowerCase()] || n, sum = {};
      for (const [hour, games] of Object.entries(t?.played || {})) if (hour * H >= yesterday && hour * H < morning) for (const [n, s] of Object.entries(games)) sum[known(n)] = (sum[known(n)] || 0) + s;
      const best = Object.entries(sum).filter(x => x[1] >= 60).sort((a, b) => b[1] - a[1]);
      if (best.length) row('game', [h('b', {}, `Вчера в игре: ${hours(Math.round(best.reduce((a, x) => a + x[1], 0) / 60))}`), h('small', { 'data-raw': '' }, best.slice(0, 3).map(x => best.length > 1 ? `${x[0]} ${T(hours(Math.round(x[1] / 60)))}` : x[0]).join(', '))]);
      const fresh = (p?.items || []).filter(i => i.time >= yesterday && i.time <= now), mine = fresh.reduce((a, i) => a + i.mine.length, 0);
      if (fresh.length) row('bolt', [h('b', {}, `Новые патчи: ${fresh.length}`), h('small', { 'data-raw': '' }, [...new Set(fresh.map(i => i.game))].slice(0, 3).join(', ') + (mine ? '. ' + T(`Для вас: ${mine}`) : ''))], fresh.length === 1 ? '/patches.html#' + fresh[0].gid : '/patches.html');
      const live = (air?.names || []).filter(n => air.state[n]?.live);
      if (live.length) row('live', [h('b', {}, `Сейчас в эфире: ${live.length}`), h('small', { 'data-raw': '' }, live.slice(0, 3).join(', '))], live.length === 1 ? `https://www.twitch.tv/${live[0]}` : '/alerts.html');
      const sale = (all || []).filter(n => n.kind === 'sale' && n.time >= yesterday);
      if (sale.length) row('gem', [h('b', {}, `Скидки: ${sale.length}`), h('small', { 'data-raw': '' }, sale.slice(0, 2).map(n => n.title).join(', '))], sale.length === 1 ? sale[0].url : '/alerts.html');
      if (!rows.length) return;
      const at = new Date().getHours(), hello = at < 5 ? 'Доброй ночи' : at < 12 ? 'Доброе утро' : at < 18 ? 'Добрый день' : 'Добрый вечер';
      const go = () => { keep('today', day); el.animate([{ opacity: 1 }, { opacity: 0, transform: 'translateY(-8px)' }], { duration: calm() ? 0 : 180 }).onfinish = () => { el.hidden = true; }; };
      el.prepend(h('header', {}, h('h2', {}, hello), h('span', { 'data-raw': '' }, new Date().toLocaleDateString(LANG, { weekday: 'long', day: 'numeric', month: 'long' })), iconButton('close', 'Скрыть до завтра', go)), h('div.todayrows', { style: `--n:${rows.length}` }, rows));
      el.hidden = false;
    });
    return el;
  },
  bookmarks: s => tiles(s),
  patches: () => fill('Свежие патчи', '/patches.html', 'Все патчи', 'patches', 'low', d =>
    d.items.length ? h('div', {}, d.items.slice(0, 4).map(patchRow)) : d.errors[0] ? h('p.muted', {}, d.errors[0]) : blank('bolt', 'Патчей пока нет', 'Добавьте игры, и их патчи появятся здесь.', 'Добавить игру', '/games.html#new')),
  games: () => {
    const all = h('a', { href: '/games.html' }, 'Все игры'), body = h('div.wait.low'), el = h('section.block.gameblock', {}, h('div.head', {}, h('h2', {}, 'Ваши игры'), all), body);
    el.done = vigil.call('hub').then(d => {
      D = d;
      const n = Math.min(d.games.length, 8);
      el.style.setProperty('--n', n < 1 ? 3 : n < 5 ? n : n < 7 ? 3 : 4);
      body.replaceWith(d.games.length ? h('div.shelf', {}, [...d.games].sort((a, b) => b.pin - a.pin).slice(0, 8).map(cover))
        : blank('game', 'Игр пока нет', 'Добавьте игру, и здесь появятся её патчи, скидки и время в игре.', 'Добавить игру', '/games.html#new'));
      now(el);
    }, () => el.remove());
    return el;
  },
  recent: () => {
    const row = h('div.again'), el = h('section.block', { hidden: true }, h('div.head', {}, h('h2', {}, 'Продолжить'), h('a', { href: '/history.html' }, 'Вся история')), row);
    let was = '';
    places.recent = list => {
      const key = JSON.stringify(list);
      if (key === was) return;
      was = key;
      el.hidden = !list.length;
      row.replaceChildren(...list.slice(0, 4).map(v => {
        const host = v.url.split('/')[2].replace(/^www\./, ''), yt = /[?&]v=([\w-]{11})|\/shorts\/([\w-]{11})/.exec(host.endsWith('youtube.com') ? v.url : ''), id = yt && (yt[1] || yt[2]);
        const src = id ? `https://i.ytimg.com/vi/${id}/mqdefault.jpg` : v.shot;
        return h('a.againcard' + (src ? '' : '.bare'), { href: v.url, title: v.title }, h('span.art', {}, face(v), src && pic(src)), h('b', { 'data-raw': '' }, v.title), h('span.sub', {}, h('span', { 'data-raw': '' }, host), h('span', {}, ago(v.time))));
      }));
    };
    el.done = vigil.call('recent').then(places.recent, () => {});
    return el;
  },
  news: () => {
    const body = h('div'), el = h('section.brief', { 'aria-label': 'Сводка' });
    const flip = h('button.briefhead', { type: 'button', onclick: () => { const on = el.classList.toggle('shut'); keep('brief', on ? 'shut' : ''); flip.setAttribute('aria-expanded', String(!on)); } }, icon('file'), h('span', {}, 'Сводка'), icon('chevron'));
    const shut = keep('brief') === 'shut';
    el.classList.toggle('shut', shut);
    flip.setAttribute('aria-expanded', String(!shut));
    el.append(flip, h('div.briefbody', {}, body));
    delete seen.news;
    places.news = d => {
      const list = d.items.slice(0, 4), key = JSON.stringify([list.map(i => i.url + i.title), d.errors]);
      if (seen.news === key) return;
      seen.news = key;
      body.replaceChildren(...(list.length ? list.map(i => h('a', { href: i.url }, h('b', {}, i.title), h('span.meta', {}, h('span', {}, i.source), h('span', {}, ago(i.time)), i.patch && h('span.tag', {}, 'патч'))))
        : [h('p.muted', {}, d.errors[0] || 'Новостей пока нет.')]), h('a.briefall', { href: '/news.html' }, 'Все новости'));
    };
    el.done = vigil.call('news').then(d => places.news(d), e => places.news({ items: [], errors: [e.message] }));
    return el;
  },
};
// ---------- свои сайты ----------
let editing = null; // номер плитки в правке, -1 — новая
/** Пока человек ничего не менял, здесь стоят первые закладки. С первой правкой список становится своим, и закладки его больше не трогают. */
const pinned = s => s.general.tiles || s.general.bookmarks.filter(b => b.url).slice(0, 16).map(b => ({ title: b.title, url: b.url }));
const address = v => { v = v.trim(); return !v || /^[a-z][a-z\d+.-]*:/i.test(v) && !/^[^/]+:\d/.test(v) ? v : 'https://' + v; };
function tiles(s) {
  const nav = h('nav.sites', { 'aria-label': 'Мои сайты' }), el = h('section.block.marks', {}, nav), list = pinned(s);
  const put = next => {
    // Новый список придёт раньше ответа, и форма к тому времени уже должна быть закрыта.
    const was = editing;
    editing = null;
    return vigil.set('general.tiles', next).catch(e => { editing = was; throw e; });
  };
  const again = () => freshTiles(S);
  const open = i => { editing = i; again().querySelector('.siteform input')?.focus(); };
  const shut = () => { editing = null; again(); };
  // Перестановка мышью: плитка идёт за курсором, соседи уступают место.
  const carry = (box, e) => {
    if (e.button || e.target.closest('button')) return;
    const x0 = e.clientX, y0 = e.clientY, was = [...nav.children];
    let on = false, dx = 0, dy = 0;
    const glide = f => { const at = new Map([...nav.children].map(c => [c, c.getBoundingClientRect()])); f(); if (!calm()) for (const [c, r] of at) { const n = c.getBoundingClientRect(); if (c !== box && (r.x !== n.x || r.y !== n.y)) c.animate([{ transform: `translate(${r.x - n.x}px,${r.y - n.y}px)` }, { transform: 'none' }], { duration: 220, easing: EASE }); } };
    const move = m => {
      if (!on) { if (Math.hypot(m.clientX - x0, m.clientY - y0) < 6) return; on = true; box.setPointerCapture(e.pointerId); const r = box.getBoundingClientRect(); dx = x0 - r.x; dy = y0 - r.y; box.classList.add('carried'); document.body.classList.add('moving'); }
      const all = [...nav.querySelectorAll('.site')], to = all.find(c => { const r = c.getBoundingClientRect(); return c !== box && m.clientX > r.left && m.clientX < r.right && m.clientY > r.top && m.clientY < r.bottom; });
      if (to) glide(() => all.indexOf(to) > all.indexOf(box) ? to.after(box) : to.before(box));
      box.style.transform = 'none';
      const r = box.getBoundingClientRect();
      box.style.transform = `translate(${m.clientX - dx - r.x}px,${m.clientY - dy - r.y}px)`;
    };
    const end = () => {
      removeEventListener('pointermove', move); removeEventListener('pointerup', end); removeEventListener('pointercancel', end);
      if (!on) return;
      box.style.transform = ''; box.classList.remove('carried'); document.body.classList.remove('moving');
      // Отпускание кнопки не должно открыть сайт.
      const eat = c => { if (box.contains(c.target)) { c.preventDefault(); c.stopPropagation(); } };
      addEventListener('click', eat, true);
      setTimeout(() => removeEventListener('click', eat, true), 50);
      const next = [...nav.querySelectorAll('.site')].map(c => list[was.indexOf(c)]);
      if (next.some((t, i) => t !== list[i])) put(next).then(again, () => again());
    };
    addEventListener('pointermove', move); addEventListener('pointerup', end); addEventListener('pointercancel', end);
  };
  const shift = (i, d) => { const to = i + d, next = [...list]; if (!next[to]) return; [next[i], next[to]] = [next[to], next[i]]; put(next).then(() => again().querySelectorAll('.siteedit')[to]?.focus(), () => {}); };
  nav.append(...list.map((b, i) => {
    const box = h('div.site' + (editing === i ? '.on' : ''), {}, h('a', { href: b.url, title: b.url, draggable: false }, face(b), h('span', { 'data-raw': '' }, b.title)),
      h('button.siteedit', { type: 'button', title: 'Изменить или убрать', 'aria-label': T('Изменить: {}', b.title), onclick: () => editing === i ? shut() : open(i), onkeydown: e => { const d = { ArrowLeft: -1, ArrowRight: 1 }[e.key]; if (d) { e.preventDefault(); shift(i, d); } } }, icon('menu')));
    box.addEventListener('pointerdown', e => carry(box, e));
    return box;
  }), list.length < 32 && h('button.siteadd', { type: 'button', onclick: () => editing === -1 ? shut() : open(-1) }, h('span.sitepic', {}, icon('plus')), h('span', {}, 'Добавить')));
  if (editing !== null && (editing === -1 || list[editing])) {
    const old = list[editing], url = h('input', { value: old?.url || '', placeholder: 'Адрес, например twitch.tv', 'aria-label': 'Адрес сайта', spellcheck: false }), name = h('input', { value: old?.title || '', placeholder: 'Название, можно не заполнять', 'aria-label': 'Название', maxLength: 100 }), bad = h('p.note', { role: 'alert', hidden: true });
    el.append(h('form.siteform', { onsubmit: async e => {
      e.preventDefault();
      const t = { title: name.value.trim(), url: address(url.value) }, next = [...list];
      try { const u = new URL(t.url); t.url = u.href; if (!t.title) t.title = u.hostname.replace(/^www\./, ''); } catch { /* об адресе скажет браузер */ }
      editing === -1 ? next.push(t) : next.splice(editing, 1, t);
      try { await put(next); again(); } catch (x) { bad.textContent = x.message; bad.hidden = false; url.focus(); }
    }, onkeydown: e => { if (e.key === 'Escape') shut(); } }, url, name, h('div.btns', {}, h('button.btn.main', { type: 'submit' }, old ? 'Сохранить' : 'Добавить'),
      old && h('button.btn', { type: 'button', onclick: () => put(list.filter((_, i) => i !== editing)).then(again, () => {}) }, 'Убрать с главной'), h('button.btn', { type: 'button', onclick: shut }, 'Отмена')), bad));
  }
  return el;
}
function freshTiles(s) {
  const x = tiles(s);
  x.dataset.block = 'bookmarks';
  x.append(mover(x, 'bookmarks'));
  main.querySelector('[data-block=bookmarks]').replaceWith(x);
  return x;
}
let D = null;
const seen = {}, places = {};
const keep = (k, v) => { try { return v === undefined ? localStorage.getItem(k) : localStorage.setItem(k, v); } catch { return ''; } };
/** Значок сайта. Пока он не пришёл или его нет, видна буква. */
function face(b) {
  const host = /^https?:\/\/([^/]+)/.exec(b.url)?.[1] || '', name = host.replace(/^www\./, '') || b.title;
  const el = h('span.sitepic', { 'data-raw': '' }, h('i', {}, (name.match(/[\p{L}\p{N}]/u)?.[0] || '•').toUpperCase()));
  if (host) { const i = h('img', { src: `https://${host}/favicon.ico`, alt: '', referrerpolicy: 'no-referrer', onload: () => { i.classList.add('ok'); el.classList.add('has'); }, onerror: () => i.remove() }); el.append(i); }
  return el;
}
const hours = m => m < 60 ? `${m} мин` : `${(m / 60).toFixed(m < 6000 ? 1 : 0).replace('.', ',')} ч`;
function cover(g) {
  const s = g.status, art = h('span.art', {}, h('i', { 'data-raw': '' }, (g.name.match(/[\p{L}\p{N}]/u)?.[0] || '•').toUpperCase()), h('span.flags'));
  if (g.steam) art.firstChild.after(pic(`https://cdn.cloudflare.steamstatic.com/steam/apps/${g.steam}/header.jpg`));
  const el = h('a.cover', { href: `/games.html#${g.id}` }, art, h('b', { 'data-raw': '' }, g.name), h('span.sub'));
  el.dataset.game = g.id;
  sub(el, g, s.last);
  return el;
}
function sub(el, g, p) {
  const time = g.stats?.minutes;
  const fresh = p && Date.now() / 1000 - p.time < 7 * 86400;
  el.lastChild.replaceChildren(...[p ? h('span', {}, 'Патч') : h('span', {}, 'Патчей пока нет'), p && h('span', {}, ago(p.time)), time > 0 && h('span', {}, hours(time))].filter(Boolean));
  flag(el, 'patch', p?.mine?.length ? h('span', {}, icon('star'), `Для вас: ${p.mine.length}`) : fresh && h('span', {}, icon('bolt'), 'Новый патч'));
}
/** Метка поверх обложки. Порядок всегда один: эфир, скидка, патч. */
function flag(el, kind, node) {
  const box = el.querySelector('.flags'), was = box.querySelector('.' + kind);
  if (!node) return was?.remove();
  node.className = 'flag ' + kind;
  if (was) return was.replaceWith(node);
  const all = ['air', 'sale', 'patch'], next = [...box.children].find(x => all.indexOf(x.classList[1]) > all.indexOf(kind));
  box.insertBefore(node, next || null);
}
const plain = s => s.toLowerCase().replace(/[^\p{L}\p{N}]/gu, '');
/** Что происходит прямо сейчас: эфиры любимых каналов и свежие скидки. Известное об игре встаёт на её карточку, остальное в ряд под ними. */
function now(el) {
  Promise.all([vigil.call('air'), vigil.call('notices')]).then(([air, all]) => {
    const live = air.names.filter(n => air.state[n]?.live), sale = all.filter(n => n.kind === 'sale' && Date.now() / 1000 - n.time < 3 * 86400);
    const covers = [...el.querySelectorAll('.cover')], game = c => D.games.find(g => g.id === c.dataset.game);
    const take = (list, f) => { for (const x of [...list]) { const c = covers.find(c => f(x, game(c))); if (c) { list.splice(list.indexOf(x), 1); (c.got ||= []).push(x); } } };
    for (const c of covers) c.got = [];
    take(live, (n, g) => g && air.games?.[n] && plain(air.games[n]) === plain(g.name));
    for (const c of covers) flag(c, 'air', c.got.length && h('span', { title: c.got.join(', ') }, h('i'), h('b', { 'data-raw': '' }, c.got[0]), c.got.length > 1 && ` +${c.got.length - 1}`));
    for (const c of covers) c.got = [];
    take(sale, (n, g) => g?.steam && n.url.includes(`/app/${g.steam}/`));
    for (const c of covers) flag(c, 'sale', c.got.length && h('span', { title: c.got[0].title }, (c.got[0].text.match(/\d+%/) || [''])[0].replace(/^/, '−').replace(/^−$/, T('Скидка'))));
    live.splice(4); sale.splice(2);
    el.querySelector('.nowrow')?.remove();
    if (live.length + sale.length) el.append(h('div.nowrow', {}, live.map(n => h('a.live', { href: `https://www.twitch.tv/${n}` }, h('i'), h('b', { 'data-raw': '' }, n), h('span', {}, 'в эфире'))),
      sale.map(n => h('a', { href: n.url }, h('b', {}, n.title), h('span', {}, n.text)))));
  }, () => {});
}
/** Блок с данными: место занято сразу, а свежие данные подменяют старые, только если они другие. */
function fill(title, href, more, cmd, size, render) {
  let place = h('div.wait' + (size && '.' + size));
  const el = h('section.block', {}, h('div.head', {}, h('h2', {}, title), h('a', { href }, more)), place);
  delete seen[cmd];
  places[cmd] = d => {
    const key = JSON.stringify(d.items.slice(0, 12).map(i => i.url + i.title));
    if (seen[cmd] === key) return;
    const first = seen[cmd] === undefined;
    seen[cmd] = key;
    const now = render(d);
    // Данные из памяти приходят мгновенно, и лишнее движение только мешало бы.
    if (first && performance.now() - born > 700) now.classList.add('rise');
    place.replaceWith(now);
    place = now;
  };
  return el.done = vigil.call(cmd).then(places[cmd], e => places[cmd]({ items: [], errors: [e.message] })), el;
}
for (const k of ['news', 'patches']) vigil.listen(k, d => places[k]?.(d));
// Свежие патчи дочитались в фоне: подписи под играми меняются на месте.
vigil.listen('onair', () => { const el = main.querySelector('.gameblock'); if (el && D) now(el); });
vigil.listen('patches', d => {
  for (const g of D?.games || []) {
    const el = main.querySelector(`.cover[data-game="${CSS.escape(g.id)}"]`), p = d.items.filter(i => i.hub === g.id).sort((a, b) => b.time - a.time)[0];
    if (el && p) sub(el, g, p);
  }
});
function patchRow(p) {
  const c = (k, n, t) => n > 0 && h('span.count.' + k, { title: t }, String(n));
  return h('a.patchrow', { href: `/patches.html#${p.gid}` }, h('b', {}, p.game), h('span', {}, p.title),
    h('span.sum', {}, p.mine.length > 0 && h('span.count.me', { title: 'Изменений для вас' }, `Для вас: ${p.mine.length}`), c('buff', p.buffs, 'усилений'), c('nerf', p.nerfs, 'ослаблений'), c('fix', p.fixes, 'исправлений'), h('span', {}, ago(p.time))));
}
let shown = '', restShown = '', S = null;
const keyOf = s => JSON.stringify([s.theme.home_blocks, s.general.tiles, s.general.tiles ? 0 : s.general.bookmarks, s.news.games, s.news.feeds]);
const restOf = s => JSON.stringify([s.theme.home_blocks, s.news.games, s.news.feeds]);
const NAMES = { search: 'Поиск', today: 'Сводка дня', bookmarks: 'Мои сайты', games: 'Игры', patches: 'Патчи', recent: 'Продолжить' };
function draw(s) {
  S = s;
  const key = keyOf(s), rest = restOf(s);
  // Поменялись только плитки: остальная страница остаётся на месте.
  const box = rest === restShown && key !== shown && main.querySelector('[data-block=bookmarks]');
  if (box && !document.body.classList.contains('moving')) { shown = key; return void freshTiles(s); }
  if (key === shown || document.body.classList.contains('moving')) return;
  shown = key; restShown = rest;
  main.replaceChildren(...s.theme.home_blocks.map(b => {
    const el = blocks[b]?.(s);
    if (el && NAMES[b]) { el.dataset.block = b; el.append(mover(el, b)); }
    return el;
  }).filter(Boolean));
}

// ---------- перестановка блоков ----------
const EASE = 'cubic-bezier(.2,.85,.25,1)', calm = () => getComputedStyle(document.documentElement).getPropertyValue('--still').trim() === '1';
const placed = () => [...main.children].filter(e => e.dataset.block && !e.hidden);
/** Соседи плавно доезжают до новых мест. */
function shuffle(f, skip) {
  const was = placed().map(e => [e, e.getBoundingClientRect().top]);
  f();
  if (!calm()) for (const [e, y] of was) { const d = y - e.getBoundingClientRect().top; if (e !== skip && Math.abs(d) > 1) e.animate([{ transform: `translateY(${d}px)` }, { transform: 'none' }], { duration: 280, easing: EASE }); }
}
function store() {
  const order = placed().map(e => e.dataset.block), all = [...S.theme.home_blocks];
  // Сводка живёт в углу, а выключенные блоки не видны: их места в списке не меняются.
  let i = 0;
  S.theme.home_blocks = all.map(b => order.includes(b) ? order[i++] : b);
  shown = keyOf(S); restShown = restOf(S);
  vigil.set('theme.home_blocks', S.theme.home_blocks);
}
function mover(el, b) {
  const step = d => { const all = placed(), to = all[all.indexOf(el) + d]; if (to) { shuffle(() => d > 0 ? to.after(el) : to.before(el)); store(); btn.focus(); } };
  const btn = h('button.mover', { type: 'button', title: 'Перетащите блок', 'aria-label': `Переставить: ${NAMES[b]}`, onkeydown: e => { const d = { ArrowUp: -1, ArrowDown: 1 }[e.key]; if (d) { e.preventDefault(); step(d); } } }, icon('grab'));
  btn.addEventListener('pointerdown', e => {
    if (e.button) return;
    e.preventDefault();
    btn.setPointerCapture(e.pointerId);
    const grip = e.clientY - el.getBoundingClientRect().top, before = placed().map(x => x.dataset.block).join();
    let y = e.clientY, raf = 0, on = true;
    document.body.classList.add('moving');
    el.classList.add('carried');
    const frame = () => {
      if (!on) return;
      // У края окна страница прокручивается сама.
      if (y < 70) scrollBy({ top: -9, behavior: 'instant' }); else if (y > innerHeight - 70) scrollBy({ top: 9, behavior: 'instant' });
      const all = placed(), i = all.indexOf(el), mid = x => { const r = x.getBoundingClientRect(); return r.top + r.height / 2; };
      // Сравнивается курсор, а не блок: высокий блок иначе не доехал бы до края.
      if (all[i - 1] && y < mid(all[i - 1])) shuffle(() => all[i - 1].before(el), el);
      else if (all[i + 1] && y > mid(all[i + 1])) shuffle(() => all[i + 1].after(el), el);
      el.style.transform = 'none';
      el.style.transform = `translateY(${y - grip - el.getBoundingClientRect().top}px)`;
      raf = requestAnimationFrame(frame);
    };
    const move = m => { y = m.clientY; };
    const end = () => {
      on = false;
      cancelAnimationFrame(raf);
      btn.removeEventListener('pointermove', move);
      const now = el.getBoundingClientRect().top;
      el.style.transform = '';
      el.classList.remove('carried');
      document.body.classList.remove('moving');
      if (!calm()) el.animate([{ transform: `translateY(${now - el.getBoundingClientRect().top}px)` }, { transform: 'none' }], { duration: 260, easing: EASE });
      if (placed().map(x => x.dataset.block).join() !== before) store();
    };
    btn.addEventListener('pointermove', move);
    btn.addEventListener('lostpointercapture', end, { once: true });
    frame();
  });
  return btn;
}
vigil.listen('recent', d => places.recent?.(d));
vigil.listen('settings', draw);
// Страница готовилась заранее: при показе проверяем, не устарела ли она.
vigil.listen('shown', s => { draw(s); for (const k of ['news', 'patches', 'recent']) if (places[k]) vigil.call(k).then(places[k], () => {}); });
vigil.call('settings').then(s => {
  draw(s.settings);
  const data = Promise.all([...main.children].map(e => e.done)).then(() => Promise.all([...main.querySelectorAll('.cover img')].map(i => i.decode().catch(() => {}))));
  return Promise.race([data, new Promise(r => setTimeout(r, 250))]);
}).finally(() => vigil.painted());
// Курсор задержался на закладке или новости: соединяемся с сайтом, не дожидаясь щелчка.
let warm;
addEventListener('mouseover', e => {
  clearTimeout(warm);
  const a = e.target.closest?.('a[href^="http"]');
  if (a) warm = setTimeout(() => vigil.call('warm', { value: a.href }).catch(() => {}), 65);
}, { passive: true });
addEventListener('input', e => { clearTimeout(warm); const v = e.target.value; warm = setTimeout(() => vigil.call('warm', { value: v }).catch(() => {}), 120); });
