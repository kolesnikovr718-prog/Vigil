'use strict';
const side = document.getElementById('side');
const go = (cmd, args) => vigil.call(cmd, args).catch(() => {});
const box = h('div.pins'), draw = Pins(box);
const wide = iconButton('narrow', 'Только значки', () => go('side', { value: 'wide' }));
side.append(box, h('div.sidefoot', {}, wide, iconButton('newdir', 'Новая папка', () => go('pin.folder', { value: T('Новая папка') }).then(id => id && vigil.on('rename', id)))));
function show(s) {
  document.body.classList.toggle('slim', !s.wide);
  document.body.classList.toggle('private', !!s.private);
  wide.title = s.wide ? 'Только значки' : 'Показать названия';
  wide.setAttribute('aria-label', wide.title);
  wide.firstChild.replaceWith(icon(s.wide ? 'narrow' : 'widen'));
  draw(s.pins);
}
vigil.listen('state', show);
vigil.call('state').then(s => { show(s); vigil.painted(); });
