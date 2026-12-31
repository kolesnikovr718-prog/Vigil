(() => {
  // Проверка своей страницы: запускает её только автотест, см. src/app/upkeep.rs.
  const bad = [...(window.__faults || [])], en = document.documentElement.lang === 'en';
  const name = e => e.localName + (e.id ? '#' + e.id : '') + (typeof e.className === 'string' && e.className ? '.' + e.className.trim().split(/\s+/).slice(0, 2).join('.') : '');
  const seen = e => e.checkVisibility ? e.checkVisibility({ opacityProperty: false, visibilityProperty: true }) : e.offsetParent !== null;
  const add = t => { if (bad.length < 25 && !bad.includes(t)) bad.push(t); };
  const root = document.documentElement, main = document.getElementById('main');
  if (main && !main.innerText.trim()) add('страница пустая');
  if (main && root.scrollWidth > innerWidth + 1 && !document.getAnimations().some(a => a.playState === 'running')) {
    const wide = [...document.querySelectorAll('main *')].find(e => seen(e) && e.getBoundingClientRect().right > innerWidth + 1);
    add(`страница шире окна на ${root.scrollWidth - innerWidth}: ${wide ? name(wide) : '?'}`);
  }
  const ids = new Set();
  for (const e of document.querySelectorAll('[id]')) { if (ids.has(e.id)) add('два элемента с id ' + e.id); ids.add(e.id); }
  for (const p of document.querySelectorAll('path')) if (/undefined|null|NaN/.test(p.getAttribute('d') || 'null')) add('нет значка в ' + name(p.closest('button,a,span,div') || p));
  for (const b of document.querySelectorAll('button,a.btn')) {
    if (!seen(b)) continue;
    if (!(b.innerText.trim() || b.title || b.getAttribute('aria-label'))) add('кнопка без названия: ' + name(b));
    const s = getComputedStyle(b);
    if (b.clientWidth > 0 && b.scrollWidth > b.clientWidth + 3 && s.textOverflow !== 'ellipsis' && ![...b.querySelectorAll('*')].some(x => getComputedStyle(x).textOverflow === 'ellipsis')) add(`не помещается надпись «${b.innerText.trim().slice(0, 40)}»`);
  }
  const walk = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  for (let n; (n = walk.nextNode());) {
    const t = n.data.trim(), e = n.parentElement;
    if (!t || !e || /^(script|style|textarea)$/i.test(e.localName) || !seen(e)) continue;
    if (/^(undefined|null|NaN|false|true|\[object \w+\])$/.test(t) || /\bundefined\b|\[object /.test(t)) add(`мусор в тексте: «${t.slice(0, 60)}» в ${name(e)}`);
    if (en && /[а-яё]/i.test(t) && !e.closest('[data-raw],.task .t,option')) add(`не переведено: «${t.slice(0, 70)}»`);
  }
  if (en) for (const e of document.querySelectorAll('[title],[aria-label],[placeholder]')) for (const a of ['title', 'aria-label', 'placeholder']) { const t = e.getAttribute(a); if (t && /[а-яё]/i.test(t) && !e.closest('[data-raw]') && seen(e)) add(`не переведена подсказка: «${t.slice(0, 70)}»`); }
  return JSON.stringify(bad);
})()
