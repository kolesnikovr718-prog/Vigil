'use strict';
const main = document.getElementById('main'), list = h('div'), err = h('p.note', { hidden: true, role: 'alert' });
const act = (d, value) => () => { err.hidden = true; vigil.call('download', { n: d.n, time: d.time, url: d.url, value }).catch(e => { err.textContent = `${d.name}: ${e.message}`; err.hidden = false; }); };
const btn = (t, f) => h('button.btn', { type: 'button', onclick: f }, t);
const rows = new Map();
function draw(all) {
  const keep = new Set();
  let at = null;
  for (const d of all) {
    const key = d.time + ' ' + d.url;
    if (keep.has(key)) continue;
    keep.add(key);
    let r = rows.get(key);
    if (!r) {
      r = { el: h('div.load-row'), info: h('small'), face: loadFace(d), btns: h('div.btns') };
      r.name = h('b', { 'data-raw': '' }); r.el.append(r.face, h('div', { style: 'min-width:0' }, r.name, r.info), r.btns);
      rows.set(key, r);
    }
    r.name.textContent = d.name || d.url; r.name.title = d.url;
    r.info.textContent = `${loadText(d)}${d.time ? ' · ' + ago(d.time) : ''}`.replace(' · ', ', ');
    r.face.show(d);
    // Кнопки меняются только вместе с состоянием, иначе нажатие терялось бы при обновлении.
    const mode = d.state + d.live + d.n + d.pause;
    if (r.mode !== mode) {
      r.mode = mode;
      const again = !d.live || d.state !== 'paused';
      r.btns.replaceChildren(...({
        going: [d.pause && btn('Пауза', act(d, 'pause')), btn('Отменить', act(d, 'cancel'))],
        paused: [btn('Продолжить', act(d, 'resume')), btn('Отменить', act(d, 'cancel'))],
        done: [btn('Открыть', act(d, 'open')), btn('Показать в папке', act(d, 'folder'))],
      }[d.state] || [again && btn('Скачать снова', act(d, 'retry'))]).filter(Boolean));
      if (!['going', 'paused'].includes(d.state)) r.btns.append(iconButton('close', 'Убрать из списка (файл останется)', act(d, 'forget')));
    }
    const next = at ? at.nextSibling : list.firstChild;
    if (next !== r.el) list.insertBefore(r.el, next);
    at = r.el;
  }
  for (const [k, r] of rows) if (!keep.has(k)) { r.el.remove(); rows.delete(k); }
  list.querySelector('.blank')?.remove();
  if (!all.length) list.append(blank('down', 'Загрузок пока нет', 'Здесь появятся скачанные файлы.'));
}
main.append(h('div.head', {}, h('h1', {}, 'Загрузки'), btn('Очистить список', () => vigil.call('downloads.clear'))), err, list);
vigil.listen('downloads', draw);
vigil.call('downloads').then(draw).then(() => vigil.painted());
