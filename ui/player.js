'use strict';
/** Мини-плеер внизу левой панели: что играет, пауза и громкость. Появляется вместе со звуком. */
function Player() {
  const go = (cmd, args) => vigil.call(cmd, args).catch(() => {});
  let s = null, held = false, last = null;
  const pic = h('img', { alt: '', draggable: false, onerror: () => pic.classList.add('blankpic') });
  const name = h('b', { 'data-raw': '' }), by = h('small', { 'data-raw': '' });
  const what = h('button.minihead', { type: 'button', title: 'Перейти к вкладке', onclick: () => go('tab.select', { tab: s.tab }) }, h('span.miniface', {}, pic, Wave()), h('span.minitext', {}, name, by));
  const play = iconButton('play', 'Пауза и воспроизведение', () => go('media', { tab: s.tab, value: 'toggle' }), 'miniplay');
  const mute = iconButton('sound', 'Выключить звук', () => go('tab.mute', { tab: s.tab }));
  // Пока регулятор тянут, страница получает не больше одной громкости за раз.
  let wait = false, next = null;
  const send = v => { next = v; if (wait) return; wait = true; const to = next; next = null; go('media', { tab: s.tab, value: 'volume', to }).then(() => { wait = false; if (next != null) send(next); }); };
  const vol = h('input', { type: 'range', min: '0', max: '100', step: '1', 'aria-label': 'Громкость',
    onpointerdown: () => { held = true; el.classList.add('busy'); }, oninput: () => { fill(); send(vol.value / 100); }, onchange: () => { held = false; el.classList.remove('busy'); } });
  const fill = () => vol.style.setProperty('--v', vol.value + '%');
  const el = h('div.mini', { role: 'group', 'aria-label': 'Сейчас играет', hidden: true }, what, h('div.minirow', {}, play, mute, vol));
  function draw(now) {
    s = now || s;
    el.hidden = !now;
    if (!now) return;
    if (name.textContent !== s.title) { name.textContent = s.title; what.title = s.title; }
    if (by.textContent !== s.by) by.textContent = s.by;
    if (last !== s.icon) { last = s.icon; pic.classList.toggle('blankpic', !s.icon); if (s.icon) pic.src = s.icon; else pic.removeAttribute('src'); }
    el.classList.toggle('on', s.on);
    play.firstChild.replaceWith(icon(s.on ? 'pause' : 'play'));
    play.title = s.on ? 'Пауза' : 'Играть';
    play.setAttribute('aria-label', play.title);
    mute.title = s.muted ? 'Включить звук' : 'Выключить звук';
    mute.setAttribute('aria-label', mute.title);
    mute.firstChild.replaceWith(icon(s.muted ? 'mute' : 'sound'));
    if (!held) { vol.value = String(Math.round(s.volume * 100)); fill(); }
  }
  return { el, draw };
}
