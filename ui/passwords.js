'use strict';
const main = document.getElementById('main'), list = h('div'), add = h('div.row.addmark'), note = h('p.note', { role: 'alert', hidden: true }), top1 = h('div');
const btn = (t, f, cls = '', more = {}) => h('button.btn' + cls, { type: 'button', onclick: f, ...more }, t);
let D = null, form = null, sure = '', open = null, all = false;
const say = (t, good) => { note.textContent = t || ''; note.hidden = !t; note.classList.toggle('good', !!good); };
const run = (cmd, a) => vigil.call(cmd, a).then(r => { say(''); return r; }, e => { say(e.message); throw e; });
const q = h('input', { type: 'search', placeholder: 'Поиск по сайту или имени', 'aria-label': 'Поиск по сайту или имени', spellcheck: false, oninput: () => draw() });
const host = s => s.replace(/^https?:\/\/(www\.)?/, '');
/** Пароль приходит только после того, как система убедилась, что это вы. */
async function reveal(l) {
  const r = await run('logins.show', { value: l.id });
  if (r.unguarded) say('На этом компьютере не настроен ни PIN-код, ни Windows Hello, поэтому подтверждать нечем: пароли здесь увидит любой, кто сел за него.');
  return r.pass;
}
async function copy(l) {
  try {
    const pass = await reveal(l);
    try { await navigator.clipboard.writeText(pass); say('Пароль скопирован.', true); setTimeout(() => { if (note.classList.contains('good')) say(''); }, 3000); }
    catch { say('Буфер обмена сейчас недоступен. Нажмите «Скопировать» ещё раз.'); }
  } catch { /* причина уже на странице */ }
}
async function show(l) {
  if (open?.id === l.id) { open = null; return draw(); }
  try { open = { id: l.id, pass: await reveal(l) }; draw(); setTimeout(() => { if (open?.id === l.id) { open = null; draw(); } }, 30000); } catch { /* причина уже на странице */ }
}
function editor(l) {
  const site = h('input', { value: l.site || '', placeholder: 'Сайт, например steamcommunity.com', 'aria-label': 'Сайт', spellcheck: false }), user = h('input', { value: l.user || '', placeholder: 'Имя или почта', 'aria-label': 'Имя или почта', spellcheck: false, autocomplete: 'off' });
  const pass = h('input', { type: 'password', placeholder: l.id ? 'Новый пароль, если сменился' : 'Пароль', 'aria-label': 'Пароль', autocomplete: 'new-password' }), memo = h('input', { value: l.note || '', placeholder: 'Заметка', 'aria-label': 'Заметка' });
  const shut = () => { form = null; say(''); draw(); };
  return h('form.passform', { onkeydown: e => { if (e.key === 'Escape') shut(); }, onsubmit: async e => {
    e.preventDefault();
    try { await run('logins.put', { id: l.id || '', site: site.value, user: user.value, pass: pass.value, note: memo.value }); shut(); } catch { (site.value ? pass : site).focus(); }
  } }, site, user, pass, memo, h('div.btns', {}, h('button.btn.main', { type: 'submit' }, l.id ? 'Сохранить' : 'Добавить'), btn('Отмена', shut)));
}
function row(l) {
  if (form?.id === l.id) return editor(l);
  return h('div.line.mark.pic', {}, sitePic({ url: l.site, title: l.site }), h('div', {}, h('b', { 'data-raw': '' }, host(l.site)), h('small', l.user ? { 'data-raw': '' } : {}, l.user || 'Без имени'), l.note && h('small', { 'data-raw': '' }, l.note), open?.id === l.id && h('code.passshown', { 'data-raw': '' }, open.pass)),
    sure === l.id ? h('div.btns', {}, h('span', {}, 'Удалить этот пароль?'), btn('Удалить', () => { sure = ''; run('logins.remove', { value: l.id }).catch(() => {}); }, '.main'), btn('Оставить', () => { sure = ''; draw(); }))
      : dots(host(l.site), [['Скопировать пароль', () => copy(l)], [open?.id === l.id ? 'Скрыть пароль' : 'Показать пароль', () => show(l)], ['Изменить', () => { form = l; draw(); list.querySelector('form input')?.focus(); }], ['Удалить', () => { sure = l.id; draw(); }]]));
}
async function dump() {
  if (!confirm(T('Сохранить все пароли в файл? В нём они лежат открытым текстом: прочитать их сможет любой, у кого окажется файл.'))) return;
  try { const r = await run('logins.export'); say(T('Сохранено: {}. Удалите файл, когда он станет не нужен.', r.path), true); } catch { /* причина уже на странице */ }
}
function draw() {
  if (!D) return;
  const s = q.value.trim().toLowerCase(), have = D.list.filter(l => !s || (l.site + ' ' + l.user + ' ' + l.note).toLowerCase().includes(s)).sort((a, b) => host(a.site).localeCompare(host(b.site)) || a.user.localeCompare(b.user));
  top1.replaceChildren(...[D.trouble && h('div.note', { role: 'alert' }, h('p', { 'data-raw': '' }, T(D.trouble).replace(/^./, c => c.toUpperCase()) + '.'), btn('Начать с пустого списка', () => { if (confirm(T('Начать новый список паролей? Прежний файл останется в папке Vigil под другим именем.'))) run('logins.restart').catch(() => {}); })),
    !D.on && !D.trouble && h('p.muted', {}, 'Предлагать сохранение выключено. ', h('a', { href: '/settings.html#data' }, 'Включить в настройках'))].filter(Boolean));
  q.hidden = add.hidden = !!D.trouble;
  add.replaceChildren(...(form && !form.id ? [editor(form)] : [btn('Добавить пароль', () => { form = {}; draw(); add.querySelector('input').focus(); }), h('a.btn', { href: '/import.html#passwords' }, 'Перенести из другого браузера'), D.list.length > 0 && btn('Сохранить все в файл', dump)].filter(Boolean)));
  if (D.trouble) return list.replaceChildren();
  // Тысяча строк сразу замедлила бы страницу.
  const part = all ? have : have.slice(0, 200);
  list.replaceChildren(...(D.list.length ? have.length ? [...part.map(row), have.length > part.length && btn(T('Показать все: {}', have.length), () => { all = true; draw(); })] : [h('p.muted', {}, 'Ничего не нашлось.')]
    : [blank('lock', 'Паролей пока нет', 'Войдите на любой сайт, и Vigil предложит сохранить пароль. Или перенесите все сразу из другого браузера.', 'Перенести пароли', '/import.html#passwords')]).filter(Boolean),
    ...(D.never.length ? [h('details.nevers', {}, h('summary', {}, T('Не предлагать на этих сайтах: {}', D.never.length)), D.never.map(n => h('div.line.mark', {}, h('b', { 'data-raw': '' }, host(n)), btn('Снова предлагать', () => run('logins.never', { value: n, on: false }).catch(() => {})))))] : []));
}
main.append(h('div.head', {}, h('h1', {}, 'Пароли')), h('p.muted.wide', {}, 'Список зашифрован, а ключ от него хранит система: на другом компьютере файл не откроется. На сайте Vigil покажет подсказку у поля входа и подставит пароль, только когда вы её нажмёте.'), top1, q, add, note, list);
vigil.listen('logins', d => { D = d; if (!document.activeElement?.closest('form.passform') || !form) draw(); });
vigil.call('logins').then(d => { D = d; draw(); }, e => say(e.message)).finally(() => vigil.painted());
