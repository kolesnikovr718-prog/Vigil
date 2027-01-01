'use strict';
const main = document.getElementById('main'), list = h('div'), note = h('p.bad', { role: 'alert', hidden: true });
let all = [], form = null, sure = null;
const q = h('input', { type: 'search', placeholder: 'Поиск по закладкам', 'aria-label': 'Поиск по закладкам', spellcheck: false, oninput: () => draw() });
const btn = (t, f, cls = '', more = {}) => h('button.btn' + cls, { type: 'button', onclick: f, ...more }, t);
const kids = id => all.filter(m => m.parent === id);
const path = m => { const p = []; for (let x = all.find(y => y.id === m.parent); x; x = all.find(y => y.id === x.parent)) p.unshift(x.title); return p.join(' / '); };
const under = (id, top) => { for (let x = id; x; x = all.find(m => m.id === x)?.parent) if (x === top) return true; return false; };
const count = id => kids(id).reduce((n, m) => n + (m.url ? 1 : count(m.id)), 0);
const word = n => { const x = n % 100, y = n % 10; return x > 10 && x < 20 ? 'закладок' : y === 1 ? 'закладку' : y > 1 && y < 5 ? 'закладки' : 'закладок'; };
const open = new Set();
const say = t => { note.textContent = t; note.hidden = !t; };
/** Список обновится сам: браузер присылает его после каждой правки. */
const run = (cmd, a) => vigil.call(cmd, a).then(r => { say(''); return r; }, e => { say(e.message); throw e; });
const dirs = skip => { const out = [['', 'Без папки']], go = (id, n) => { for (const m of kids(id)) if (!m.url && m.id !== skip) { out.push([m.id, '\u2003'.repeat(n) + m.title]); go(m.id, n + 1); } }; go('', 0); return out; };
function editor(m) {
  const folder = !m.url && !m.link, name = h('input', { value: m.title || '', maxLength: 200, 'aria-label': 'Название', placeholder: folder ? 'Название папки' : 'Название' });
  const url = !folder && h('input', { value: m.url || '', 'aria-label': 'Адрес', placeholder: 'https://', spellcheck: false });
  const dir = h('select', { 'aria-label': 'Папка' }, dirs(m.id).map(([id, t]) => h('option', { value: id, selected: id === m.parent }, t)));
  return h('form.edit', { onsubmit: async e => {
    e.preventDefault();
    const v = { title: name.value, url: url ? url.value.trim() : '' };
    if (url && !v.url) { say('Нужен адрес закладки'); return url.focus(); }
    try {
      if (!m.id) await run('mark.add', { parent: dir.value, ...v });
      else { await run('mark.edit', { id: m.id, ...v }); if (dir.value !== m.parent) await run('mark.move', { id: m.id, parent: dir.value, before: '' }); }
      if (dir.value) open.add(dir.value);
      form = null; draw();
    } catch { (url || name).focus(); }
  }, onkeydown: e => { if (e.key === 'Escape') { form = null; say(''); draw(); } } }, name, url, dir, h('button.btn.main', { type: 'submit' }, m.id ? 'Сохранить' : 'Добавить'), btn('Отмена', () => { form = null; say(''); draw(); }));
}
const edit = m => { form = m; draw(); (list.querySelector('form.edit') || main.querySelector('form.edit'))?.querySelector('input').focus(); };
const drop = m => { if (!m.url && kids(m.id).length) { sure = m.id; return draw(); } run('mark.remove', { id: m.id }).catch(() => {}); };
function tools(m) {
  if (sure === m.id) return h('div.btns', {}, h('span', {}, `Удалить папку и ${count(m.id)} ${word(count(m.id))}?`), btn('Удалить', () => { sure = null; run('mark.remove', { id: m.id }).catch(() => {}); }, '.main'), btn('Оставить', () => { sure = null; draw(); }));
  const near = kids(m.parent), i = near.indexOf(m), go = before => run('mark.move', { id: m.id, parent: m.parent, before }).then(() => document.getElementById('dots-' + m.id)?.focus()).catch(() => {});
  const b = dots(m.title, [['Изменить', () => edit(m)], ['Удалить', () => drop(m)]]);
  b.id = 'dots-' + m.id;
  // С клавиатуры запись переставляют стрелками, пока выбрана её кнопка.
  b.addEventListener('keydown', e => { if (b.classList.contains('held')) return; if (e.key === 'ArrowUp' && i > 0) { e.preventDefault(); go(near[i - 1].id); } if (e.key === 'ArrowDown' && i < near.length - 1) { e.preventDefault(); go(near[i + 2]?.id || ''); } });
  return b;
}
/** Запись ведут мышью: черта показывает, куда она встанет, а рамка — в какую папку попадёт. */
function carry(row, m) {
  row.dataset.id = m.id;
  row.addEventListener('pointerdown', e => {
    if (e.button || q.value.trim() || e.target.closest('button:not(.fold)')) return;
    const y0 = e.clientY, x0 = e.clientX;
    let on = false, to = null;
    const clear = () => { for (const x of list.querySelectorAll('.over,.under,.into')) x.classList.remove('over', 'under', 'into'); };
    const move = p => {
      if (!on) { if (Math.hypot(p.clientX - x0, p.clientY - y0) < 6) return; on = true; row.setPointerCapture(e.pointerId); row.classList.add('carried'); document.body.classList.add('moving'); }
      if (p.clientY < 70) scrollBy({ top: -12, behavior: 'instant' }); else if (p.clientY > innerHeight - 70) scrollBy({ top: 12, behavior: 'instant' });
      clear(); to = null;
      const rows = [...list.querySelectorAll('.line.mark[data-id]')], at = rows.find(x => p.clientY < x.getBoundingClientRect().bottom) || rows.at(-1), t = at && all.find(x => x.id === at.dataset.id);
      if (!t || under(t.id, m.id)) return;
      const r = at.getBoundingClientRect(), k = (p.clientY - r.top) / r.height, near = kids(t.parent).filter(x => x.id !== m.id);
      if (!t.url && k > .28 && k < .72) { to = { parent: t.id, before: '' }; at.classList.add('into'); }
      else if (k < .5) { to = { parent: t.parent, before: t.id }; at.classList.add('over'); }
      else { to = { parent: t.parent, before: near[near.indexOf(t) + 1]?.id || '' }; at.classList.add('under'); }
    };
    const end = () => {
      removeEventListener('pointermove', move); removeEventListener('pointerup', end); removeEventListener('pointercancel', end);
      if (!on) return;
      clear(); row.classList.remove('carried'); document.body.classList.remove('moving');
      const eat = c => { if (row.contains(c.target)) { c.preventDefault(); c.stopPropagation(); } };
      addEventListener('click', eat, true);
      setTimeout(() => removeEventListener('click', eat, true), 50);
      if (to) { if (to.parent) open.add(to.parent); run('mark.move', { id: m.id, ...to }).catch(() => {}); }
    };
    addEventListener('pointermove', move); addEventListener('pointerup', end); addEventListener('pointercancel', end);
  });
  return row;
}
const link = (m, where) => form?.id === m.id ? editor(m) : carry(h('div.line.mark.pic', {}, sitePic(m), h('a', { href: m.url, title: m.url, draggable: false }, h('b', { 'data-raw': '' }, m.title), h('small', { 'data-raw': '' }, (where ? where + '. ' : '') + m.url.replace(/^https?:\/\/(www\.)?/, '').replace(/\/$/, ''))), tools(m)), m);
function branch(id) {
  return kids(id).map(m => m.url ? link(m) : h('div.dir', {}, form?.id === m.id ? editor(m) : carry(h('div.line.mark', {},
    h('button.fold', { type: 'button', 'aria-expanded': String(open.has(m.id)), onclick: () => { open.has(m.id) ? open.delete(m.id) : open.add(m.id); draw(); } }, h('b', { 'data-raw': '' }, m.title), h('small', {}, `Папка, ${count(m.id) || 'пусто'}`)), tools(m)), m),
    open.has(m.id) && h('div.inside', {}, kids(m.id).length ? branch(m.id) : h('p.muted', {}, 'В папке пусто.'))));
}
function draw() {
  const s = q.value.trim().toLowerCase(), hits = s ? all.filter(m => m.url && (m.title + ' ' + m.url + ' ' + path(m)).toLowerCase().includes(s)) : [];
  if (form?.id && !all.some(m => m.id === form.id)) form = null;
  add.replaceChildren(...(form && !form.id ? [editor(form)] : [btn('Добавить закладку', () => edit({ link: true, parent: '' })), btn('Новая папка', () => edit({ parent: '' }))]));
  const put = s ? (hits.length ? hits.map(m => link(m, path(m))) : [h('p.muted', {}, 'Ничего не нашлось.')]) : all.length ? branch('') : [blank('star', 'Закладок пока нет', 'Откройте страницу и нажмите звёздочку справа от адреса или добавьте адрес сами.', 'Добавить закладку', () => edit({ link: true, parent: '' }))];
  list.replaceChildren(...put.filter(Boolean));
}
const add = h('div.row.addmark');
main.append(h('div.head', {}, h('h1', {}, 'Закладки'), h('a', { href: '/import.html' }, 'Перенести из другого браузера')), q, add, note, list);
vigil.listen('settings', s => {
  if (JSON.stringify(all) === JSON.stringify(s.general.bookmarks)) return;
  all = s.general.bookmarks;
  // Пока человек печатает, список под ним не перестраиваем.
  if (!document.activeElement?.closest('form.edit')) draw();
});
vigil.call('settings').then(s => { all = s.settings.general.bookmarks; draw(); if (location.hash === '#new') edit({ link: true, parent: '' }); vigil.painted(); });
