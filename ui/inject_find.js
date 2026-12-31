// Поиск по странице там, где у движка нет своего окна поиска. Подсветка не меняет разметку сайта.
(words => {
  if (window.__vgFind) return window.__vgFind.open();
  const root = document.createElement('div'), box = root.attachShadow({ mode: 'closed' });
  root.style.cssText = 'all:initial;position:fixed;top:12px;right:16px;z-index:2147483647';
  const make = (tag, css, props = {}) => { const e = Object.assign(document.createElement(tag), props); e.style.cssText = css; return e; };
  const bar = make('div', 'display:flex;align-items:center;gap:6px;padding:8px 10px;background:#16141f;color:#ece6d8;border:1px solid #d3a94f;font:14px system-ui;box-shadow:0 6px 24px #0009');
  const input = make('input', 'width:210px;padding:5px 8px;background:#0d0c14;color:#ece6d8;border:1px solid #453f59;font:inherit;outline:none', { type: 'text', placeholder: words[0], spellcheck: false });
  const count = make('span', 'min-width:64px;text-align:center;color:#a79fb8;font-variant-numeric:tabular-nums');
  const button = (text, title, go) => { const b = make('button', 'all:unset;cursor:pointer;padding:4px 8px;border:1px solid transparent', { type: 'button', textContent: text, title }); b.setAttribute('aria-label', title); b.onclick = go; return b; };
  let hits = [], now = -1, timer = 0;
  const paint = () => {
    if (!window.CSS?.highlights) return;
    CSS.highlights.set('vigil-find', new Highlight(...hits));
    if (hits[now]) CSS.highlights.set('vigil-now', new Highlight(hits[now])); else CSS.highlights.delete('vigil-now');
  };
  const LIMIT = 2000;
  function search() {
    const q = input.value.toLowerCase();
    hits = []; now = -1;
    if (q && document.body) {
      const walk = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT, n => {
        const p = n.parentElement;
        return !p || /^(SCRIPT|STYLE|NOSCRIPT|TEXTAREA|TEMPLATE)$/.test(p.tagName) || !n.data.trim() ? NodeFilter.FILTER_REJECT : NodeFilter.FILTER_ACCEPT;
      });
      for (let n; hits.length < LIMIT && (n = walk.nextNode());) {
        const t = n.data.toLowerCase();
        // У редких букв строчная форма длиннее: позиции бы разошлись.
        if (t.length !== n.data.length) continue;
        for (let i = t.indexOf(q); i >= 0 && hits.length < LIMIT; i = t.indexOf(q, i + q.length)) {
          const r = new Range(); r.setStart(n, i); r.setEnd(n, i + q.length);
          if (r.getClientRects().length) hits.push(r);
        }
      }
      now = hits.findIndex(r => r.getBoundingClientRect().bottom > 0);
      if (now < 0 && hits.length) now = 0;
    }
    show();
  }
  function show() {
    paint();
    count.textContent = !input.value ? '' : hits.length ? `${now + 1} / ${hits.length}${hits.length === LIMIT ? '+' : ''}` : words[1];
    const r = hits[now]?.getBoundingClientRect();
    if (r && (r.top < 70 || r.bottom > innerHeight - 20)) hits[now].startContainer.parentElement?.scrollIntoView({ block: 'center', behavior: 'instant' });
  }
  const step = d => {
    if (timer) { clearTimeout(timer); timer = 0; search(); return; }
    if (hits.length) { now = (now + d + hits.length) % hits.length; show(); }
  };
  const close = () => { clearTimeout(timer); timer = 0; hits = []; now = -1; paint(); CSS.highlights?.delete('vigil-find'); root.remove(); };
  input.oninput = () => { clearTimeout(timer); timer = setTimeout(() => { timer = 0; search(); }, 120); };
  // Сайт не должен узнавать, что ищут, и отвечать на клавиши строки поиска.
  for (const e of ['keydown', 'keyup', 'keypress', 'input', 'paste', 'copy']) box.addEventListener(e, x => x.stopPropagation());
  bar.addEventListener('keydown', e => {
    if (e.key === 'Enter') { e.preventDefault(); step(e.shiftKey ? -1 : 1); }
    if (e.key === 'Escape') { e.preventDefault(); close(); }
  });
  bar.append(input, count, button('↑', words[2], () => step(-1)), button('↓', words[3], () => step(1)), button('✕', words[4], close));
  box.append(bar);
  const sheet = new CSSStyleSheet();
  sheet.replaceSync('::highlight(vigil-find){background:#d3a94f88;color:inherit}::highlight(vigil-now){background:#ff8a1f;color:#000}');
  document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet];
  const open = () => { (document.fullscreenElement || document.documentElement).append(root); input.focus(); input.select(); if (input.value) search(); };
  Object.defineProperty(window, '__vgFind', { value: { open }, enumerable: false });
  open();
})
