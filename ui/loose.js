'use strict';
// Строка управления отдельного окна.
const bar = document.getElementById('loose');
const go = value => vigil.call('loose.do', { value }).catch(() => {});
let S = null, typing = false;
const back = iconButton('back', 'Назад (Alt+←)', () => go('back')), fwd = iconButton('forward', 'Вперёд (Alt+→)', () => go('forward'));
const again = iconButton('reload', 'Обновить (F5)', () => go(S?.loading ? 'stop' : 'reload'));
const lock = iconButton('lock', 'Сведения о сайте', () => vigil.call('site.info').catch(() => {}));
const input = h('input', { spellcheck: false, autocomplete: 'off', 'aria-label': 'Адрес или поиск', placeholder: 'Адрес или поиск',
  onfocus: () => { typing = true; input.select(); }, onblur: () => { typing = false; if (S) draw(S); }, onkeydown: e => { if (e.key === 'Escape') input.blur(); } });
const view = h('span.urlview', { 'aria-hidden': 'true', 'data-raw': '' });
const mute = iconButton('sound', 'Выключить звук', () => go('mute'));
const max = iconButton('max', 'Развернуть', () => go('max'));
bar.append(back, fwd, again, h('form.address', { onsubmit: e => { e.preventDefault(); typing = false; vigil.call('loose.nav', { value: input.value }).catch(() => {}); input.blur(); } }, lock, h('span.urlbox', {}, view, input)), mute,
  iconButton('dock', 'Вернуть в основное окно', () => go('home')), h('span.grip'),
  h('span.win', {}, iconButton('min', 'Свернуть', () => go('min')), max, iconButton('close', 'Закрыть', () => go('close'), 'quit')), h('i.load'));
function draw(s) {
  if (!s) return;
  S = s;
  document.documentElement.style.setProperty('--lights', (s.lights || 0) + 'px');
  document.body.classList.toggle('private', !!s.private);
  back.disabled = !s.back; fwd.disabled = !s.forward;
  again.title = s.loading ? 'Остановить загрузку' : 'Обновить (F5)';
  again.setAttribute('aria-label', again.title);
  again.firstChild.replaceWith(icon(s.loading ? 'close' : 'reload'));
  bar.querySelector('.load').classList.toggle('on', s.loading);
  lockLook(lock, s.url);
  mute.title = s.muted ? 'Включить звук' : 'Выключить звук';
  mute.setAttribute('aria-label', mute.title);
  mute.firstChild.replaceWith(icon(s.muted ? 'mute' : 'sound'));
  max.title = s.maximized ? 'Вернуть размер' : 'Развернуть';
  max.firstChild.replaceWith(icon(s.maximized ? 'unmax' : 'max'));
  shortUrl(view, s.url, s.title);
  if (!typing) input.value = /^vigil:\/\/localhost\/home/.test(s.url) ? '' : s.url;
}
windowDrag(go, () => S?.maximized);
vigil.listen('loose', draw);
vigil.listen('focus', () => { input.focus(); input.select(); });
vigil.call('loose').then(s => { draw(s); vigil.painted(); });
