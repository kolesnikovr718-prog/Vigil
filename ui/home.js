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
  bookmarks: s => { const m = s.general.bookmarks.filter(b => b.url); return !m.length ? h('section.block', {}, blank('star', 'Закладок пока нет', 'Сохраните сайты, которые открываете чаще всего: они будут стоять здесь.', 'Добавить закладку', '/bookmarks.html#new')) : h('nav.block.marks', { 'aria-label': 'Закладки' }, m.slice(0, 16).map(b => h('a', { href: b.url, title: b.url }, face(b), h('span', { 'data-raw': '' }, b.title))),
    m.length > 16 && h('a', { href: '/bookmarks.html' }, h('span.sitepic', {}, icon('star')), h('span', {}, `Все: ${m.length}`))); },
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
let shown = '', S = null;
const keyOf = s => JSON.stringify([s.theme.home_blocks, s.general.bookmarks, s.news.games, s.news.feeds]);
const NAMES = { search: 'Поиск', today: 'Сводка дня', bookmarks: 'Закладки', games: 'Игры', patches: 'Патчи', recent: 'Продолжить' };
function draw(s) {
  S = s;
  const key = keyOf(s);
  if (key === shown || document.body.classList.contains('moving')) return;
  shown = key;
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
  shown = keyOf(S);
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
