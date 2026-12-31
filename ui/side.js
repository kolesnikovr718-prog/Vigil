'use strict';
const side = document.getElementById('side'), root = document.documentElement, look = document.body.classList;
const go = (cmd, args) => vigil.call(cmd, args).catch(() => {});
const box = h('div.pins'), draw = Pins(box);
const hold = iconButton('side', 'Закрепить панель', () => go('side', { value: 'toggle' }));
const wide = iconButton('narrow', 'Только значки', () => go('side', { value: 'wide' }));
const mini = Player();
const tune = iconButton('gear', 'Настроить панель', () => go('side.tune'));
side.append(box, h('div.drophint', { 'aria-hidden': 'true' }, icon('plus'), h('span', {}, 'Отпустите вкладку здесь, чтобы закрепить сайт')), mini.el, h('div.sidefoot', {}, hold, wide, iconButton('newdir', 'Новая папка', () => go('pin.folder', { value: T('Новая папка') }).then(id => id && vigil.on('rename', id))), tune));

// Незакреплённая панель спрятана за левым краем: видна только полоска, и курсор на ней выдвигает панель.
let later, floats = false;
const peek = (on, wait) => { clearTimeout(later); if (floats) later = setTimeout(() => go('side', { value: on ? 'peek' : 'away' }), wait); };
const busy = () => look.contains('sizing') || document.activeElement?.tagName === 'INPUT' || !!side.querySelector('.held,.mini.busy');
const leave = (wait = 260, gone) => { if (!busy() && (gone || !root.matches(':hover'))) peek(false, wait); };
root.addEventListener('mouseenter', () => peek(true, look.contains('out') ? 0 : 70));
root.addEventListener('mouseleave', () => { if (busy()) clearTimeout(later); else peek(false, 260); });
addEventListener('mousedown', () => { if (!look.contains('out')) peek(true, 0); });
addEventListener('dragenter', e => { if (!look.contains('out')) peek(true, 120); else clearTimeout(later); });
addEventListener('dragleave', e => { if (!e.relatedTarget) peek(false, 260); });
addEventListener('drop', () => setTimeout(leave, 900));
addEventListener('pointerup', () => setTimeout(leave, 0));
addEventListener('focusout', () => setTimeout(leave, 0));
addEventListener('keydown', e => { if (e.key === 'Escape' && !busy()) peek(false, 0); });
// Правый край тянут мышью: ширина меняется на ходу и запоминается. Щелчок открывает окошко настройки.
const tip = h('span.edgetip', { 'aria-hidden': 'true' }, 'Тяните. Щёлкните, чтобы настроить');
const edge = h('div.sideedge', { role: 'separator', tabindex: '0', 'aria-label': 'Ширина панели', 'aria-orientation': 'vertical' }, h('span.edgegrip', { 'aria-hidden': 'true' }, h('i'), h('i')), tip);
side.append(edge);
const label = tip.textContent;
addEventListener('resize', () => { if (look.contains('sizing')) tip.textContent = innerWidth + ' px'; });
const size = (w, done) => go('side.size', { w, done });
edge.addEventListener('pointerdown', e => {
  if (e.button) return;
  e.preventDefault();
  edge.setPointerCapture(e.pointerId);
  const gap = innerWidth - e.clientX;
  let want = 0, sent = 0, wait = false;
  // Следующая ширина уходит, только когда применилась прежняя: на тяжёлом сайте очередь не копится.
  const step = () => { if (wait || want === sent) return; wait = true; sent = want; size(sent).then(() => { wait = false; step(); }); };
  const move = m => { if (!want && Math.abs(m.clientX - e.clientX) < 3) return; want = Math.max(1, Math.round(m.clientX + gap)); look.add('sizing'); step(); };
  const end = () => {
    edge.removeEventListener('pointermove', move);
    look.remove('sizing');
    tip.textContent = label;
    if (want) size(want, true); else go('side.tune');
    setTimeout(leave, 0);
  };
  edge.addEventListener('pointermove', move);
  edge.addEventListener('lostpointercapture', end, { once: true });
});
edge.addEventListener('keydown', e => { const d = { ArrowLeft: -16, ArrowRight: 16 }[e.key]; if (d) { e.preventDefault(); size(innerWidth + d, true); } else if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); go('side.tune'); } });
function out(on) {
  if (on && !look.contains('out')) [...side.querySelectorAll('.pinlist>*')].forEach((e, i) => e.style.setProperty('--i', Math.min(i, 12)));
  look.toggle('out', on);
}
function show(s) {
  floats = !s.side;
  edge.style.setProperty('--at', s.grip + '%');
  look.toggle('float', floats);
  out(floats && s.peek);
  look.toggle('slim', !s.wide && !floats);
  look.toggle('private', !!s.private);
  wide.hidden = floats;
  hold.classList.toggle('on', !floats);
  hold.title = floats ? 'Закрепить панель' : 'Открепить панель';
  hold.setAttribute('aria-label', hold.title);
  wide.title = s.wide ? 'Только значки' : 'Показать названия';
  wide.setAttribute('aria-label', wide.title);
  wide.firstChild.replaceWith(icon(s.wide ? 'narrow' : 'widen'));
  draw(s.pins);
  mini.draw(s.player);
}
vigil.listen('state', show);
vigil.listen('peek', out);
vigil.listen('carry', on => look.toggle('carry', on));
vigil.listen('check', gone => leave(260, gone));
vigil.listen('flash', () => leave(1500));
vigil.call('state').then(s => { show(s); vigil.painted(); });
