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
function tools(m) {
  if (sure === m.id) return h('div.btns', {}, h('span', {}, `Удалить папку и ${count(m.id)} ${word(count(m.id))}?`), btn('Удалить', () => { sure = null; run('mark.remove', { id: m.id }).catch(() => {}); }, '.main'), btn('Оставить', () => { sure = null; draw(); }));
  const near = kids(m.parent), i = near.indexOf(m), s = q.value.trim();
  const go = (before, t) => btn(t === 'Выше' ? '↑' : '↓', () => run('mark.move', { id: m.id, parent: m.parent, before }).then(() => document.getElementById(`${t}-${m.id}`)?.focus()).catch(() => {}), '', { title: t, 'aria-label': `${t}: ${m.title}`, id: `${t}-${m.id}`, disabled: t === 'Выше' ? !i : i === near.length - 1 });
  return h('div.btns', {}, !s && [go(near[i - 1]?.id || '', 'Выше'), go(near[i + 2]?.id || '', 'Ниже')], btn('Изменить', () => edit(m)), btn('Удалить', () => { if (!m.url && kids(m.id).length) { sure = m.id; return draw(); } run('mark.remove', { id: m.id }).catch(() => {}); }));
}
const link = (m, where) => form?.id === m.id ? editor(m) : h('div.line.mark', {}, h('a', { href: m.url, title: m.url }, h('b', {}, m.title), h('small', {}, where ? where + '. ' + m.url : m.url)), tools(m));
function branch(id) {
  return kids(id).map(m => m.url ? link(m) : h('div.dir', {}, form?.id === m.id ? editor(m) : h('div.line.mark', {},
    h('button.fold', { type: 'button', 'aria-expanded': String(open.has(m.id)), onclick: () => { open.has(m.id) ? open.delete(m.id) : open.add(m.id); draw(); } }, h('b', {}, m.title), h('small', {}, `Папка, ${count(m.id) || 'пусто'}`)), tools(m)),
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
