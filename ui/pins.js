'use strict';
/** Закрепы и папки. Живут в боковой панели, а при вкладках слева стоят над ними. */
const TAB_DRAG = 'application/x-vigil-tab';
function Pins(root) {
  const go = (cmd, args) => vigil.call(cmd, args).catch(() => {});
  const EASE = 'cubic-bezier(.22,.8,.24,1)';
  const calm = () => getComputedStyle(document.documentElement).getPropertyValue('--still').trim() === '1';
  const list = h('div.pinlist', { role: 'tree', 'aria-label': 'Закреплённые сайты' });
  const hint = h('p.pinhint', {}, 'Перетащите сюда вкладку, и сайт всегда будет под рукой');
  root.append(list, hint);
  const rows = new Map();
  let S = [], late = null, drag = null, first = true, naming = 0;

  const kids = id => rows.get(id)?.box;
  const move = f => {
    // Приём FLIP: запоминаем места, перестраиваем список и плавно доводим строки до новых мест.
    const was = new Map([...rows.values()].map(e => [e, e.getBoundingClientRect().top]));
    f();
    if (first || calm()) return;
    for (const [e, y] of was) {
      if (!e.isConnected || e === drag?.el) continue;
      const d = y - e.getBoundingClientRect().top;
      if (Math.abs(d) > 1) e.animate([{ transform: `translateY(${d}px)` }, { transform: 'none' }], { duration: 260, easing: EASE });
    }
  };
  const menu = (e, id) => { e.preventDefault(); e.stopPropagation(); go('menu', { kind: 'pin', tab: id, x: e.clientX, y: e.clientY }); };
  const press = p => p.folder ? fold(p.id, !rows.get(p.id).data.open) : go('pin.open', { id: p.id });
  function fold(id, on) {
    const el = rows.get(id);
    el.data.open = on;
    el.classList.toggle('open', on);
    el.box.classList.toggle('open', on);
    el.setAttribute('aria-expanded', on);
    go('pin.fold', { id, on });
  }
  let warm = 0;
  function make(p) {
    const el = h('div.pin', { role: 'treeitem', tabindex: '0', oncontextmenu: e => menu(e, p.id),
      onauxclick: e => { if (e.button === 1 && !p.folder) go('pin.shut', { id: p.id }); },
      onkeydown: e => {
        if (e.target !== el) return;
        const all = [...root.querySelectorAll('.pin')].filter(x => x.offsetParent && !x.closest('.den:not(.open)')), i = all.indexOf(el);
        if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); press(el.data); }
        else if (e.key === 'ArrowDown') { e.preventDefault(); all[i + 1]?.focus(); }
        else if (e.key === 'ArrowUp') { e.preventDefault(); all[i - 1]?.focus(); }
        else if (e.key === 'F2') rename(p.id);
        else if (e.key === 'ContextMenu' || e.shiftKey && e.key === 'F10') { const r = el.getBoundingClientRect(); e.preventDefault(); go('menu', { kind: 'pin', tab: p.id, x: r.left + 30, y: r.bottom }); }
      },
      // Пока рука тянется к кнопке, соединение с сайтом уже открывается.
      onpointerenter: () => { clearTimeout(warm); const u = el.data.url; if (u && !el.data.folder && !el.data.on && !el.data.awake) warm = setTimeout(() => go('warm', { value: u }), 40); },
      onpointerleave: () => clearTimeout(warm),
      onpointerdown: e => { if (!e.target.closest('.ear')) grab(e, el); } });
    el.data = p;
    el.pic = p.folder ? icon('folder') : h('img', { alt: '', draggable: false, onerror: () => el.classList.add('bare') });
    el.face = h('span.face', {}, el.pic, !p.folder && h('i', {}));
    el.label = h('span.name');
    el.mark = h('span.mark', {});
    el.append(el.face, el.label, el.mark);
    if (p.folder) {
      el.classList.add('dir');
      el.mark.append(icon('chevron'));
      el.box = h('div.den', {}, h('div', { role: 'group' }));
    }
    return el;
  }
  const holder = p => p.parent && kids(p.parent) ? kids(p.parent).firstChild : list;
  function draw(all) {
    if (drag) { late = all; return; }
    S = all;
    move(() => {
      for (const [id, el] of rows) if (!all.some(p => p.id === id)) { rows.delete(id); el.box?.remove(); el.remove(); }
      for (const p of all) if (!rows.has(p.id)) {
        const el = make(p);
        rows.set(p.id, el);
        if (!first && !calm()) el.animate([{ opacity: 0, transform: 'scale(.92)' }, { opacity: 1, transform: 'none' }], { duration: 220, easing: EASE });
      }
      const at = new Map();
      for (const p of all) {
        const el = rows.get(p.id), to = holder(p), prev = at.get(to);
        const next = prev ? prev.nextSibling : to.firstChild;
        if (next !== el) to.insertBefore(el, next);
        if (el.box && el.nextSibling !== el.box) to.insertBefore(el.box, el.nextSibling);
        at.set(to, el.box || el);
        el.data = { ...p };
        if (naming !== p.id && el.label.textContent !== p.title) el.label.textContent = p.title;
        el.title = p.folder ? p.title : `${p.title}\n${p.url}`;
        el.setAttribute('aria-label', p.title);
        if (p.folder) {
          for (let i = 1; i < 9; i++) for (const e of [el, el.box]) e.classList.toggle('c' + i, i === p.tint);
          el.classList.toggle('tinted', p.tint > 0);
          const pic = ICONS[p.glyph] ? p.glyph : 'folder';
          if (el.glyph !== pic) { el.glyph = pic; el.pic.replaceWith(el.pic = icon(pic)); }
          el.classList.toggle('open', p.open); el.box.classList.toggle('open', p.open); el.setAttribute('aria-expanded', p.open);
        } else {
          if (el.src !== p.icon) { el.src = p.icon; el.classList.toggle('bare', !p.icon); if (p.icon) el.pic.src = p.icon; else el.pic.removeAttribute('src'); }
          el.face.dataset.l = (p.title.match(/[\p{L}\p{N}]/u)?.[0] || '•').toUpperCase();
          for (const c of ['on', 'awake', 'loading', 'live', 'away']) el.classList.toggle(c, !!p[c]);
          el.setAttribute('aria-selected', !!p.on);
          const ear = p.muted ? 'mute' : p.loud || p.live ? 'sound' : '';
          if (el.ear !== ear) {
            el.ear = ear;
            el.mark.replaceChildren(...(ear ? [iconButton(ear, p.muted ? 'Включить звук' : 'Выключить звук', () => go('tab.mute', { tab: el.data.tab }), 'ear')] : []));
          }
        }
      }
      // Папка светится, если открытый сайт лежит в ней, а она свёрнута.
      for (const p of all) if (p.folder) rows.get(p.id).classList.toggle('has', all.some(k => k.parent === p.id && k.on));
    });
    hint.hidden = all.length > 0;
    first = false;
  }
  function rename(id) {
    const el = rows.get(id);
    if (!el || naming) return;
    naming = id;
    let done = false;
    const end = ok => { if (done) return; done = true; naming = 0; const v = i.value.trim(); i.remove(); el.label.hidden = false; if (ok && v && v !== el.data.title) { el.label.textContent = v; go('pin.name', { id, value: v }); } };
    const i = h('input', { value: el.data.title, maxLength: 80, 'aria-label': 'Название', onkeydown: e => { e.stopPropagation(); if (e.key === 'Enter') end(true); if (e.key === 'Escape') end(false); }, onblur: () => end(true), onpointerdown: e => e.stopPropagation() });
    el.label.hidden = true;
    el.label.after(i);
    i.focus(); i.select();
  }

  // ---------- перетаскивание ----------
  // Куда попадёт предмет, если отпустить его на этой высоте.
  function target(y, skip, folder) {
    const seen = [...rows.values()].filter(e => e !== skip && !(e.closest('.den') && !e.closest('.den').classList.contains('open')) && !(skip?.box && skip.box.contains(e)));
    let best = null;
    for (const e of seen) {
      const r = e.getBoundingClientRect();
      if (y < r.top || y > r.bottom) continue;
      const part = (y - r.top) / r.height, p = e.data;
      if (!folder && p.folder && part > .25 && (part < .8 || p.open)) return { into: e };
      if (!folder && !p.folder && !p.parent && part > .3 && part < .7) return { onto: e };
      if (folder && p.parent) return { at: part < .5 ? e.closest('.den').previousSibling : e.closest('.den').nextSibling, to: list };
      return { at: part < .5 ? e : e.box || e, after: part >= .5, to: e.parentNode };
    }
    const last = seen.at(-1)?.getBoundingClientRect();
    if (!last || y > last.bottom) best = { at: null, to: list };
    else best = { at: list.firstChild, to: list };
    return best;
  }
  const spot = t => t.after ? t.at.nextSibling : t.at;
  // Следующий предмет в той же группе: перед ним и встанет перенесённый.
  const before = (el, skip) => { while (el && (el === skip || el === skip?.box || !el.data)) el = el.nextSibling; return el?.data.id || 0; };
  const parentOf = to => to === list ? 0 : to.parentNode.previousSibling.data.id;
  let lit = null;
  const light = e => { if (lit !== e) { lit?.classList.remove('lit'); lit = e; e?.classList.add('lit'); } };

  function grab(e, el) {
    if (e.button || naming || e.target.closest('input')) return;
    const x0 = e.clientX, y0 = e.clientY;
    let y = y0, raf = 0;
    const step = () => {
      raf = 0;
      if (!drag) return;
      const t = target(y, el, el.data.folder);
      light(t.into || t.onto || null);
      el.classList.toggle('sink', !t.to);
      drag.t = t;
      if (t.to) {
        const at = spot(t);
        if (at !== el && at !== el.nextSibling || el.parentNode !== t.to) {
          if (!(at === el.box || el.box && at === el.box.nextSibling && el.parentNode === t.to)) move(() => { t.to.insertBefore(el, at === el.box ? el.box.nextSibling : at); if (el.box) t.to.insertBefore(el.box, el.nextSibling); });
        }
      }
      el.style.transform = 'none';
      const r = el.getBoundingClientRect();
      el.style.transform = `translateY(${y - drag.dy - r.top}px) scale(1.03)`;
      // У края список прокручивается сам.
      const v = root.getBoundingClientRect();
      if (y < v.top + 24) root.scrollTop -= 6; else if (y > v.bottom - 24) root.scrollTop += 6;
    };
    const onmove = m => {
      y = m.clientY;
      if (!drag) {
        if (Math.abs(m.clientX - x0) + Math.abs(y - y0) < 6) return;
        drag = { el, dy: y0 - el.getBoundingClientRect().top };
        el.setPointerCapture(e.pointerId);
        el.classList.add('held');
        el.box?.classList.add('shut');
      }
      raf ||= requestAnimationFrame(step);
    };
    const end = (m, cancel) => {
      el.removeEventListener('pointermove', onmove); el.removeEventListener('pointerup', up); el.removeEventListener('pointercancel', off); removeEventListener('keydown', esc, true);
      if (!drag) { if (!cancel) press(el.data); return; }
      const t = drag.t;
      light(null);
      cancelAnimationFrame(raf);
      const now = el.getBoundingClientRect().top;
      el.style.transform = '';
      el.classList.remove('held', 'sink');
      el.box?.classList.remove('shut');
      const id = el.data.id;
      drag = null;
      if (cancel || !t) { draw(late || S); late = null; return; }
      if (!calm()) el.animate([{ transform: `translateY(${now - el.getBoundingClientRect().top}px) scale(1.03)` }, { transform: 'none' }], { duration: 240, easing: EASE });
      late = null;
      if (t.onto) go('pin.folder', { value: T('Новая папка'), a: t.onto.data.id, b: id }).then(f => f && setTimeout(() => rename(f), 280));
      else if (t.into) go('pin.move', { id, parent: t.into.data.id, before: 0 });
      else go('pin.move', { id, parent: parentOf(el.parentNode), before: before((el.box || el).nextSibling, el) });
    };
    const up = m => end(m, false), off = m => end(m, true), esc = k => { if (k.key === 'Escape' && drag) { k.stopPropagation(); end(null, true); } };
    el.addEventListener('pointermove', onmove); el.addEventListener('pointerup', up); el.addEventListener('pointercancel', off); addEventListener('keydown', esc, true);
    // Пока движение не началось, указатель может уйти со строки.
    el.setPointerCapture(e.pointerId);
  }

  // Вкладку из полосы можно бросить сюда.
  const line = h('i.dropline');
  const isTab = e => [...e.dataTransfer.types].includes(TAB_DRAG);
  const clear = () => { line.remove(); light(null); root.classList.remove('over'); };
  let over = null;
  root.addEventListener('dragover', e => {
    if (!isTab(e)) return;
    e.preventDefault();
    e.dataTransfer.dropEffect = 'move';
    root.classList.add('over');
    over = target(e.clientY, null, false);
    if (over.onto) over = { at: over.onto, after: true, to: over.onto.parentNode };
    light(over.into || null);
    if (over.to) { const at = spot(over); if (line.nextSibling !== at || line.parentNode !== over.to) over.to.insertBefore(line, at === line ? line.nextSibling : at); } else line.remove();
  });
  root.addEventListener('dragleave', e => { if (!root.contains(e.relatedTarget)) clear(); });
  root.addEventListener('drop', e => {
    if (!isTab(e)) return;
    e.preventDefault();
    const tab = +e.dataTransfer.getData(TAB_DRAG), t = over;
    const next = t?.to ? before(spot(t) === line ? line.nextSibling : spot(t)) : 0, parent = t?.into ? t.into.data.id : t?.to ? parentOf(t.to) : 0;
    clear();
    if (tab) vigil.call('pin.tab', { tab, parent, before: next }).catch(x => { hint.textContent = x.message; hint.hidden = false; setTimeout(() => { hint.hidden = S.length > 0; hint.textContent = 'Перетащите сюда вкладку, и сайт всегда будет под рукой'; }, 4000); });
  });
  root.addEventListener('contextmenu', e => { if (!e.target.closest('input')) menu(e, 0); });
  vigil.listen('rename', id => setTimeout(() => rename(id), 60));
  return draw;
}
