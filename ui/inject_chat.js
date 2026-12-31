if (!window.__vgChat) window.__vgChat = (() => {
  // Перевод чата Twitch. Читаем то, что уже видно на странице, поэтому вход и ключи Twitch не нужны.
  const LINE = '[data-a-target="chat-line-message"]', BODY = '[data-a-target="chat-line-message-body"]';
  let gen = 0, last = 0, root = null, mo = null, poll = 0, timer = 0, out = [], said = '';
  let ids = new WeakMap(), wait = new Map(), skin = { bg: '#0d0c14', text: '#ffffff', accent: '#d3a94f' };
  const paint = d => { d.style.cssText = `margin:3px 0 4px;padding:3px 9px;border-radius:7px;background:${skin.accent}1f;box-shadow:inset 2px 0 0 ${skin.accent};overflow-wrap:anywhere;font-family:system-ui,-apple-system,"Segoe UI",sans-serif`; };
  const post = (cmd, m) => window.ipc.postMessage(JSON.stringify({ cmd, gen, ...m }));
  const state = s => { if (s !== said) post('chat.state', { state: said = s }); };

  // Смайлы, ссылки и упоминания переводить не нужно. Вместо них в текст ставятся метки, а потом возвращаются копии.
  function split(body) {
    const keep = [];
    let text = '';
    const walk = n => {
      for (const c of n.childNodes) {
        if (c.nodeType === 3) text += c.nodeValue;
        else if (c.nodeType !== 1 || c.dataset.vigil) continue;
        else if (c.matches('.text-fragment')) text += c.textContent;
        else if (c.querySelector('.text-fragment') && !c.matches('a')) walk(c);
        else { text += ` [[${keep.length}]] `; keep.push(c); }
      }
    };
    walk(body);
    return { text: text.replace(/\s+/g, ' ').trim().slice(0, 500), keep };
  }
  const bare = t => t.replace(/\[\[\d+\]\]/g, ' ').replace(/\s+/g, ' ').trim();
  const copy = n => { const c = n.cloneNode(true); c.removeAttribute('id'); c.querySelectorAll('[id]').forEach(x => x.removeAttribute('id')); return c; };
  function build(text, keep) {
    const f = document.createDocumentFragment(), used = new Set(), found = [...text.matchAll(/\[\[\s*(\d+)\s*\]\]/g)].map(m => +m[1]);
    // Модель могла потерять или повторить метку. Тогда смайлы и ссылки идут в конце, по порядку.
    const exact = found.length === keep.length && new Set(found).size === keep.length && found.every(i => i < keep.length);
    for (const p of text.split(/(\[\[\s*\d+\s*\]\])/)) {
      const i = p.match(/^\[\[\s*(\d+)\s*\]\]$/);
      if (!i) f.append(p);
      else if (exact) { f.append(copy(keep[+i[1]])); used.add(+i[1]); }
    }
    keep.forEach((k, i) => { if (!used.has(i)) f.append(' ', copy(k)); });
    return f;
  }

  function add(line) {
    if (ids.has(line)) return;
    const body = line.querySelector(BODY);
    if (!body) return;
    const s = split(body);
    ids.set(line, ++last);
    if (!/\p{L}{2}/u.test(bare(s.text))) return;
    wait.set(last, { line, ...s });
    // Страница помнит не больше, чем показывает чат: остальное уже уехало вверх.
    if (wait.size > 200) wait.delete(wait.keys().next().value);
    out.push([last, s.text]);
    if (out.length > 40) for (const [i] of out.splice(0, out.length - 40)) wait.delete(i);
    if (!timer) timer = setTimeout(send, 150);
  }
  function send() {
    timer = 0;
    if (gen && out.length) post('chat.lines', { items: out.splice(0) });
  }
  function look() {
    const now = document.querySelector('.chat-scrollable-area__message-container');
    if (now && now === root && root.isConnected) return;
    mo?.disconnect(); root = now;
    if (!root) return state('closed');
    state('ok');
    mo = new MutationObserver(ms => {
      // Пока вкладка скрыта, чат никто не читает: переводить его незачем.
      if (document.hidden) return;
      for (const m of ms) for (const n of m.addedNodes) if (n.nodeType === 1 && !n.dataset?.vigil) {
        if (n.matches(LINE)) add(n); else n.querySelectorAll(LINE).forEach(add);
      }
    });
    mo.observe(root, { childList: true, subtree: true });
    fresh();
  }
  const fresh = () => { if (root) [...root.querySelectorAll(LINE)].slice(-12).forEach(add); };
  const shown = () => { if (gen && !document.hidden) fresh(); };
  const scroller = n => { for (n = n?.parentElement; n; n = n.parentElement) if (n.scrollHeight > n.clientHeight + 4 && /auto|scroll/.test(getComputedStyle(n).overflowY)) return n; };

  const api = {
    look(l) { skin = l; document.querySelectorAll('[data-vigil=chat]').forEach(paint); },
    start(g) {
      api.stop();
      gen = g; said = '';
      look();
      if (!root) state('closed');
      poll = setInterval(() => { if (!document.hidden) look(); }, 700);
      document.addEventListener('visibilitychange', shown);
    },
    put(g, list) {
      if (g !== gen) return;
      const s = scroller(root), stick = s && s.scrollHeight - s.scrollTop - s.clientHeight < 40;
      for (const [id, text] of list) {
        const w = wait.get(id);
        wait.delete(id);
        if (!w || !w.line.isConnected || !text) continue;
        const body = w.line.querySelector(BODY);
        // Сообщение могли удалить, или Twitch занял эту строку другим.
        if (!body || split(body).text !== w.text) continue;
        if (bare(text).toLowerCase() === bare(w.text).toLowerCase()) continue;
        const d = document.createElement('div');
        d.dataset.vigil = 'chat'; d.dir = 'auto'; d.title = 'Перевод Vigil';
        paint(d);
        d.append(build(text, w.keep));
        w.line.querySelectorAll('[data-vigil=chat]').forEach(e => e.remove());
        (w.line.querySelector('.chat-line__no-background') || body.parentElement).append(d);
      }
      if (stick) s.scrollTop = s.scrollHeight;
    },
    stop() {
      gen = 0;
      clearInterval(poll); clearTimeout(timer); timer = 0;
      mo?.disconnect(); mo = null; root = null; out = [];
      ids = new WeakMap(); wait = new Map();
      document.removeEventListener('visibilitychange', shown);
      document.querySelectorAll('[data-vigil=chat]').forEach(e => e.remove());
    },
  };
  return api;
})();
