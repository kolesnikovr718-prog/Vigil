'use strict';
const menu = document.getElementById('menu');
const go = (cmd, args) => vigil.call(cmd, args).catch(() => {});
let pct = null;
function draw(items) {
  pct = null;
  menu.replaceChildren(...items.filter(Boolean).map(i => {
    if (i.sep) return h('hr');
    if (i.zoom != null) return h('div.zoom', {}, h('span', {}, 'Масштаб'),
      h('button', { type: 'button', role: 'menuitem', 'aria-label': 'Мельче', onclick: () => go('zoom', { to: -1 }) }, '−'),
      pct = h('button.pct', { type: 'button', role: 'menuitem', title: 'Вернуть 100%', onclick: () => go('zoom', { to: 0 }) }, i.zoom + '%'),
      h('button', { type: 'button', role: 'menuitem', 'aria-label': 'Крупнее', onclick: () => go('zoom', { to: 1 }) }, '+'));
    return h('button.pick', { type: 'button', role: 'menuitem', disabled: i.off, onclick: () => go('menu.pick', { value: i.id }) }, h('span', {}, i.text), i.key && h('kbd', {}, i.key));
  }));
  document.activeElement?.blur();
  last = '';
  size();
}
// Шрифт или перевод могут прийти позже надписей: тогда меню меняет размер ещё раз.
let last = '';
function size() {
  const r = menu.getBoundingClientRect(), w = Math.ceil(r.width), h = Math.ceil(r.height);
  if (last === w + 'x' + h || !menu.firstChild) return;
  last = w + 'x' + h;
  go('menu.size', { w, h });
}
new ResizeObserver(size).observe(menu);
vigil.listen('menu', draw);
vigil.listen('zoom', z => { if (pct) pct.textContent = z + '%'; });
addEventListener('blur', () => go('menu.hide'));
addEventListener('contextmenu', e => e.preventDefault());
addEventListener('keydown', e => {
  if (e.key === 'Escape') return go('menu.hide', { back: true });
  const all = [...menu.querySelectorAll('button:not(:disabled)')], at = all.indexOf(document.activeElement);
  const to = { ArrowDown: at + 1, ArrowUp: at < 0 ? all.length - 1 : at - 1, Home: 0, End: all.length - 1 }[e.key];
  if (to == null) return;
  e.preventDefault();
  all[(to + all.length) % all.length].focus();
});
// Меню могли попросить раньше, чем загрузилась эта страница.
vigil.call('menu.items').then(d => d && draw(d), () => {});
