'use strict';
// Общее у окошка загрузок и их страницы: размеры, скорость, состояние.
const bytes = b => (b < 1048576 ? Math.max(1, Math.round(b / 1024)) + ' КБ' : b < 1073741824 ? (b / 1048576).toFixed(b < 1e8 ? 1 : 0) + ' МБ' : (b / 1073741824).toFixed(1) + ' ГБ').replace('.', LANG === 'ru' ? ',' : '.');
const speeds = new Map();
function pace(d) {
  const now = performance.now(), key = d.time + d.url, s = speeds.get(key);
  if (!s) { speeds.set(key, { at: now, got: d.got, v: 0 }); return ''; }
  if (now - s.at > 900) { s.v = (d.got - s.got) / (now - s.at) * 1000; s.at = now; s.got = d.got; }
  return s.v > 0 ? `, ${bytes(s.v)}/с` : '';
}
// WebKit умеет только отменять загрузку, поэтому на Mac кнопки паузы нет.
const loading = d => ['going', 'paused'].includes(d.state);
function loadText(d) {
  const part = d.total ? `${bytes(d.got)} из ${bytes(d.total)}` : bytes(d.got);
  return { going: part + pace(d), paused: `Пауза, ${part}`, done: bytes(d.got || d.total), canceled: 'Отменено', failed: 'Загрузка прервалась' }[d.state] || '';
}
/** Файл в кольце: оно заполняется по мере загрузки. */
function loadFace(d) {
  const face = h('span.loadface', {}, icon('file'), Ring());
  face.show = d => {
    face.className = 'loadface ' + d.state + (d.state === 'going' && !d.total ? ' blind' : '');
    face.style.setProperty('--p', d.state === 'done' ? 1 : d.total ? d.got / d.total : .25);
    const pic = { done: 'check', failed: 'reload', canceled: 'close', paused: 'pause' }[d.state] || 'file';
    if (face.pic !== pic) { face.pic = pic; face.firstChild.replaceWith(icon(pic)); }
  };
  face.show(d);
  return face;
}
