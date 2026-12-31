if (!window.__vgTr) window.__vgTr = (() => {
  // Перевод страницы: сначала то, что на экране, остальное по мере прокрутки.
  const SKIP = 'script,style,noscript,textarea,code,pre,kbd,svg,math,[translate="no"],.notranslate,[contenteditable="true"],[data-vigil]';
  const old = new Map();
  let queue = new Set(), on = false, wait = null, io, mo, timer, n = 0, marks = [];
  const good = t => t.nodeValue.trim().length > 1 && /\p{L}{2}/u.test(t.nodeValue) && t.parentElement && !t.parentElement.closest(SKIP);
  const watch = root => {
    const w = document.createTreeWalker(root, NodeFilter.SHOW_TEXT, t => good(t) ? 1 : 2);
    const seen = new Set();
    for (let t; (t = w.nextNode());) if (!old.has(t)) seen.add(t.parentElement);
    if (root.nodeType === 3 && good(root) && !old.has(root)) seen.add(root.parentElement);
    seen.forEach(e => io.observe(e));
  };
  const kick = () => { clearTimeout(timer); timer = setTimeout(send, 60); };
  const send = () => {
    if (!on || wait) return;
    const nodes = [];
    let size = 0;
    for (const t of queue) {
      if (nodes.length >= 24 || size > 3500) break;
      queue.delete(t);
      if (!t.isConnected || old.has(t) || !good(t)) continue;
      nodes.push(t); size += t.nodeValue.length;
    }
    if (!nodes.length) return;
    wait = { id: ++n, nodes };
    window.ipc.postMessage(JSON.stringify({ cmd: 'tr.batch', batch: n, texts: nodes.map(t => t.nodeValue.trim()) }));
  };
  const el = (tag, css) => { const e = document.createElement(tag); e.style.cssText = css; e.dataset.vigil = ''; return e; };
  return {
    start() {
      if (on) return;
      on = true;
      io = new IntersectionObserver(es => {
        for (const e of es) if (e.isIntersecting) {
          io.unobserve(e.target);
          for (const c of e.target.childNodes) if (c.nodeType === 3 && good(c) && !old.has(c)) queue.add(c);
        }
        kick();
      }, { rootMargin: '400px' });
      watch(document.body);
      mo = new MutationObserver(ms => { for (const m of ms) for (const a of m.addedNodes) if (a.nodeType === 1 || a.nodeType === 3) watch(a); });
      mo.observe(document.body, { childList: true, subtree: true });
    },
    apply(id, out) {
      if (!wait || wait.id !== id) return;
      wait.nodes.forEach((t, i) => {
        const src = t.nodeValue;
        if (out[i] && t.isConnected) {
          old.set(t, src);
          t.nodeValue = src.match(/^\s*/)[0] + out[i] + src.match(/\s*$/)[0];
        }
      });
      wait = null;
      send();
    },
    pause() { on = false; wait = null; io?.disconnect(); mo?.disconnect(); },
    restore() { this.pause(); queue.clear(); old.forEach((s, t) => { t.nodeValue = s; }); old.clear(); },
    pop(text) {
      document.querySelectorAll('[data-vigil=pop]').forEach(e => e.remove());
      const s = getSelection(), r = s.rangeCount ? s.getRangeAt(0).getBoundingClientRect() : { left: 40, bottom: 40 };
      const b = el('div', `all:initial;position:fixed;z-index:2147483647;left:${Math.max(12, Math.min(r.left, innerWidth - 420))}px;top:${Math.max(12, Math.min(r.bottom + 10, innerHeight - 160))}px;max-width:400px;max-height:50vh;overflow:auto;background:#171624;color:#eee8f4;font:17px/1.45 "Segoe UI",sans-serif;padding:12px 16px;border:1px solid #d3a94f;white-space:pre-wrap;box-shadow:0 8px 30px #0009`);
      b.dataset.vigil = 'pop'; b.textContent = text;
      document.body.append(b);
      setTimeout(() => addEventListener('mousedown', e => { if (e.target !== b) b.remove(); }, { once: true }), 100);
    },
    article() {
      const root = document.querySelector('article') || document.querySelector('main,[role=main]') || document.body;
      marks = [...root.querySelectorAll('h1,h2,h3,p,li,blockquote')].filter(e =>
        e.innerText.trim().length > 12 && e.offsetParent && !e.closest('nav,footer,aside,form,' + SKIP) && !e.querySelector('p,li,h2,h3'));
      return marks.map(e => e.innerText.trim().slice(0, 1500));
    },
    mark(i) {
      marks.forEach(e => { e.style.outline = ''; e.style.outlineOffset = ''; });
      const e = marks[i];
      if (!e) return;
      e.style.outline = '2px solid #d3a94f'; e.style.outlineOffset = '6px';
      e.scrollIntoView({ block: 'center', behavior: 'smooth' });
    },
  };
})();
