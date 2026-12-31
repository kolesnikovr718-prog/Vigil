'use strict';
const main = document.getElementById('main');
const go = (cmd, args) => vigil.call(cmd, args).then(load, () => {});
const btn = (t, f, title) => h('button.btn', { type: 'button', title, onclick: f }, t);
const NAMES = { browser: ['Браузер', 'var(--glass)'], gpu: ['Видеокарта', '#5fb88a'], other: ['Сеть, звук и прочее', '#8d8a9c'], page: ['Страницы браузера', '#c9a5ec'], ai: ['Модели перевода', '#e0787f'] };
const HOLD = { capture: 'идёт запись', video: 'играет видео', form: 'начата форма', unknown: 'страница не отвечает' };
const STATE = { asleep: 'выгружена из памяти', frozen: 'заморожена', awake: '' };
function draw(d) {
  // Пока человек выбирает в списке или вводит название, страница под рукой не меняется.
  if (['SELECT', 'INPUT'].includes(document.activeElement?.tagName)) return;
  const tabs = d.tabs.reduce((s, t) => s + (t.mem || 0), 0);
  const common = d.groups.reduce((s, g) => s + g.mem, 0), of = id => d.groups.filter(g => g.tabs.includes(id));
  const parts = [['Вкладки', 'var(--accent)', tabs], ['Общие процессы вкладок', '#d39a6a', common], ...Object.entries(NAMES).map(([k, [n, c]]) => [n, c, d.shared[k] || 0])].filter(p => p[2] > 0);
  const total = parts.reduce((s, p) => s + p[2], 0), full = Math.max(total, d.limit * 1048576);
  const row = t => h('div.task', {},
    h('div', { style: 'min-width:0' }, h('button.t', { type: 'button', title: t.url, onclick: () => go('tab.select', { tab: t.id }) }, t.title || t.url),
      h('small', {}, [t.private && 'приватная', t.active && 'открыта сейчас', !t.active && t.busy && 'занята', STATE[t.state], t.kept && 'не засыпает', t.state !== 'asleep' && t.hold && `не спит: ${HOLD[t.hold]}`, t.blocked > 0 && `отменено рекламы: ${t.blocked}`].filter(Boolean).join(', ') || ' ')),
    h('span.n', of(t.id).length ? { title: 'Часть страницы работает в процессе, общем с другими вкладками. Чья в нём память, движок не сообщает' } : {}, t.mem ? mb(t.mem) : '', of(t.id).map(g => h('small', {}, `и общий ${mb(g.mem)}`))), h('span.n.muted', {}, t.cpu == null ? '' : t.cpu.toFixed(1).replace('.', LANG === 'ru' ? ',' : '.') + '%'),
    h('select', { 'aria-label': 'Пространство', onchange: e => { e.target.blur(); go('tab.space', { tab: t.id, space: +e.target.value }); } }, d.spaces.map(([id, n]) => h('option', { value: String(id), selected: id === t.space }, n))),
    h('div.btns', {}, h('button.btn', { type: 'button', disabled: t.busy || t.state === 'asleep', onclick: () => go('tab.sleep', { tab: t.id }) }, 'Усыпить'), /^https?:/.test(t.url) && t.host && btn(t.kept ? 'Можно усыплять' : 'Не усыплять', async () => { const s = (await vigil.call('settings')).settings.perf.never_sleep, x = t.host.replace(/^www\./, ''); await vigil.set('perf.never_sleep', t.kept ? s.filter(y => { y = y.replace(/^www\./, ''); return x !== y && !x.endsWith('.' + y); }) : [...s, x]); load(); }, `Для всего сайта ${t.host}`), btn('Закрыть', () => go('tab.close', { tab: t.id }))));
  main.replaceChildren(
    h('div.head', {}, h('h1', {}, 'Вкладки и память'), btn('Усыпить все лишние', async () => { for (const t of d.tabs) if (!t.busy && t.state !== 'asleep') await vigil.call('tab.sleep', { tab: t.id }); load(); })),
    h('p', {}, total ? `Занято ${mb(total)}` : 'Измеряю…', d.limit > 0 && `, порог без моделей перевода ${mb(d.limit * 1048576)}. `, d.over && (d.tabs.some(t => !t.busy && !t.kept && !t.hold && t.state !== 'asleep') ? 'Порог превышен, лишние вкладки засыпают по одной. ' : 'Порог превышен, но усыплять больше нечего. '), ' ', h('a', { href: '/settings.html#perf' }, d.limit > 0 ? 'Изменить порог' : 'Задать порог'), ' ', h('a', { href: '/profiles.html', style: 'margin-left:.8rem' }, 'Игровые профили')),
    h('div.meter', { role: 'img', 'aria-label': 'Распределение памяти' }, parts.map(p => h('i', { style: `width:${p[2] / full * 100}%;background:${p[1]}` }))),
    h('div.legend', {}, parts.map(p => h('span', {}, h('i', { style: `background:${p[1]}` }), `${p[0]}: ${mb(p[2])}`))),
    ...d.spaces.map(([id, name, tint]) => {
      const list = d.tabs.filter(t => t.space === id).sort((a, b) => (b.mem || 0) - (a.mem || 0));
      const title = h('h2', {}, h('i.dot.c' + tint), h('span', { 'data-raw': '' }, name));
      return h('section', {}, h('div.spacehead', {}, title,
        btn('Переименовать', () => {
          const i = h('input', { value: name, maxLength: 24, 'aria-label': 'Название', onkeydown: e => { if (e.key === 'Enter') { const v = i.value; i.blur(); go('space.rename', { space: id, value: v }); } if (e.key === 'Escape') i.blur(); }, onblur: () => i.replaceWith(title) });
          title.replaceWith(i); i.focus(); i.select();
        }),
        d.spaces.length > 1 && btn('Удалить', () => go('space.delete', { space: id }), 'Вкладки перейдут в соседнее пространство')),
        list.length ? list.map(row) : h('p.muted', {}, 'Вкладок нет.'));
    }));
}
const load = () => vigil.call('tasks').then(draw);
vigil.listen('tasks', draw);
load().then(() => vigil.painted());
setInterval(() => { if (!document.hidden) load(); }, 2500);
