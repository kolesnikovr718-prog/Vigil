'use strict';
const main = document.getElementById('main'), list = h('div'), err = h('p.note', { hidden: true, role: 'alert' });
const act = (d, value) => () => { err.hidden = true; vigil.call('download', { n: d.n, time: d.time, url: d.url, value }).catch(e => { err.textContent = `${d.name}: ${e.message}`; err.hidden = false; }); };
const btn = (t, f) => h('button.btn', { type: 'button', onclick: f }, t);
const size = b => b < 1048576 ? Math.max(1, Math.round(b / 1024)) + ' КБ' : (b / 1048576).toFixed(b < 1e8 ? 1 : 0).replace('.', ',') + ' МБ';
const rows = new Map(), speed = new Map();
function rate(d) {
  const now = performance.now(), s = speed.get(d.time + d.url);
  if (!s) { speed.set(d.time + d.url, { at: now, got: d.got, v: 0 }); return ''; }
  if (now - s.at > 900) { s.v = (d.got - s.got) / (now - s.at) * 1000; s.at = now; s.got = d.got; }
  return s.v > 0 ? `, ${size(s.v)}/с` : '';
}
function state(d) {
  const part = d.total ? `${size(d.got)} из ${size(d.total)}` : size(d.got);
  return { going: part + rate(d), paused: `Пауза, ${part}`, done: size(d.got || d.total), canceled: 'Отменено', failed: 'Загрузка прервалась' }[d.state] || '';
}
function draw(all) {
  const keep = new Set();
  let at = null;
  for (const d of all) {
    const key = d.time + ' ' + d.url;
    if (keep.has(key)) continue;
    keep.add(key);
    let r = rows.get(key);
    if (!r) {
      r = { el: h('div.load-row'), info: h('small'), bar: h('progress'), btns: h('div.btns') };
      r.name = h('b'); r.el.append(h('div', { style: 'min-width:0' }, r.name, r.info, r.bar), r.btns);
      rows.set(key, r);
    }
    r.name.textContent = d.name || d.url; r.name.title = d.url;
    r.info.textContent = `${state(d)}${d.time ? ' · ' + ago(d.time) : ''}`.replace(' · ', ', ');
    r.bar.hidden = !['going', 'paused'].includes(d.state);
    if (d.total) { r.bar.max = d.total; r.bar.value = d.got; } else r.bar.removeAttribute('value');
    // Кнопки меняются только вместе с состоянием, иначе нажатие терялось бы при обновлении.
    const mode = d.state + d.live + d.n;
    if (r.mode !== mode) {
      r.mode = mode;
      const again = !d.live || d.state !== 'paused';
      r.btns.replaceChildren(...{
        going: [btn('Пауза', act(d, 'pause')), btn('Отменить', act(d, 'cancel'))],
        paused: [btn('Продолжить', act(d, 'resume')), btn('Отменить', act(d, 'cancel'))],
        done: [btn('Открыть', act(d, 'open')), btn('Показать в папке', act(d, 'folder'))],
      }[d.state] || [again && btn('Скачать снова', act(d, 'retry'))].filter(Boolean));
      if (!['going', 'paused'].includes(d.state)) r.btns.append(iconButton('close', 'Убрать из списка (файл останется)', act(d, 'forget')));
    }
    const next = at ? at.nextSibling : list.firstChild;
    if (next !== r.el) list.insertBefore(r.el, next);
    at = r.el;
  }
  for (const [k, r] of rows) if (!keep.has(k)) { r.el.remove(); rows.delete(k); }
  list.querySelector('.none')?.remove();
  if (!all.length) list.append(h('p.muted.none', {}, 'Здесь появятся скачанные файлы.'));
}
main.append(h('div.head', {}, h('h1', {}, 'Загрузки'), btn('Очистить список', () => vigil.call('downloads.clear'))), err, list);
vigil.listen('downloads', draw);
vigil.call('downloads').then(draw).then(() => vigil.painted());
