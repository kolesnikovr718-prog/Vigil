// Помощники, которые есть на каждой странице: экономия на фоновом видео, ранние соединения, реклама.
if (!window.__vgTab) Object.defineProperty(window, '__vgTab', { enumerable: false, value: (() => {
  // ---- качество видео в скрытой вкладке ----
  let undo = null;
  const twitch = () => {
    const root = document.querySelector('[data-a-target="video-player"],.video-player,.persistent-player');
    if (!root) return null;
    const seen = new Set();
    for (const el of [root, ...root.querySelectorAll('div')].slice(0, 80)) {
      const k = Object.keys(el).find(k => k.startsWith('__reactFiber$') || k.startsWith('__reactInternalInstance$'));
      for (let f = k && el[k], d = 0; f && d < 60 && !seen.has(f); d++, f = f.return) {
        seen.add(f);
        const p = f.memoizedProps?.mediaPlayerInstance || f.stateNode?.props?.mediaPlayerInstance;
        if (typeof p?.getQualities === 'function') return p;
      }
    }
    return null;
  };
  const playing = () => [...document.querySelectorAll('video')].some(v => !v.paused && !v.ended);
  function low() {
    if (undo || !playing()) return;
    try {
      const y = document.getElementById('movie_player');
      if (y?.setPlaybackQualityRange) {
        const was = y.getPlaybackQuality(), pref = y.getPreferredQuality?.() || 'auto';
        if (['small', 'tiny'].includes(was)) return;
        y.setPlaybackQualityRange('small', 'small');
        undo = () => {
          y.setPlaybackQualityRange(was, was);
          // Сразу прежнее качество, а затем снова выбор самого плеера, если он был автоматическим.
          if (pref === 'auto') setTimeout(() => { if (!undo) y.setPlaybackQualityRange('auto', 'auto'); }, 9000);
        };
        return;
      }
      const t = /(^|\.)twitch\.tv$/.test(location.hostname) && twitch();
      if (t) {
        const auto = t.isAutoQualityMode?.(), was = t.getQuality?.();
        const min = t.getQualities().filter(q => q.height > 0).sort((a, b) => a.height - b.height)[0];
        if (!min || was?.name === min.name) return;
        t.setQuality(min);
        undo = () => auto ? t.setAutoQualityMode(true) : was && t.setQuality(was);
      }
    } catch { /* плеер изменился: оставляем как есть */ }
  }
  function back() { const u = undo; undo = null; try { u?.(); } catch { } }

  // ---- соединение заранее, когда курсор задержался на ссылке ----
  const ready = new Set([location.origin]);
  let wait;
  function warm(e) {
    const a = e.target.closest?.('a[href]');
    clearTimeout(wait);
    if (!a || !a.protocol.startsWith('http') || ready.has(a.origin) || navigator.connection?.saveData) return;
    wait = setTimeout(() => {
      if (ready.size > 40) return;
      ready.add(a.origin);
      const l = document.createElement('link');
      l.rel = 'preconnect'; l.href = a.origin;
      document.head?.append(l);
      setTimeout(() => l.remove(), 10000);
    }, 65);
  }

  // ---- пустые места от рекламы ----
  let sheet, asked = new Set(), fresh = { c: [], i: [] }, timer;
  const add = css => {
    if (!css) return;
    if (!sheet) { sheet = new CSSStyleSheet(); document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet]; }
    for (const r of css.split('\n')) if (r) try { sheet.insertRule(r, sheet.cssRules.length); } catch { }
  };
  const note = el => {
    if (el.nodeType !== 1 || asked.size > 12000) return;
    if (el.id && !asked.has('#' + el.id)) { asked.add('#' + el.id); fresh.i.push(el.id); }
    for (const c of el.classList) if (!asked.has('.' + c)) { asked.add('.' + c); fresh.c.push(c); }
  };
  const ask = () => {
    timer = 0;
    if (!fresh.c.length && !fresh.i.length) return;
    window.ipc.postMessage(JSON.stringify({ cmd: 'ad.ids', c: fresh.c.splice(0, 1500), i: fresh.i.splice(0, 500) }));
    if (fresh.c.length || fresh.i.length) timer = setTimeout(ask, 300);
  };
  function shield(css) {
    add(css);
    if (shield.on) return;
    shield.on = true;
    const scan = root => { note(root); root.querySelectorAll?.('[id],[class]').forEach(note); if (!timer) timer = setTimeout(ask, 250); };
    const go = () => {
      scan(document.documentElement);
      new MutationObserver(ms => { for (const m of ms) m.addedNodes.forEach(n => n.nodeType === 1 && scan(n)); })
        .observe(document.documentElement, { childList: true, subtree: true });
    };
    document.readyState === 'loading' ? addEventListener('DOMContentLoaded', go, { once: true }) : go();
  }

  // ---- можно ли вкладке заснуть ----
  // Запись с камеры, микрофона или экрана движок наружу не сообщает, поэтому помним выданные потоки сами.
  const streams = new Set();
  const D = window.MediaDevices?.prototype;
  for (const n of ['getUserMedia', 'getDisplayMedia']) {
    const f = D?.[n];
    if (typeof f === 'function') D[n] = { [n](...a) { const p = f.apply(this, a); p.then(s => streams.add(s), () => { }); return p; } }[n];
  }
  /** Что удерживает вкладку и где остановился человек. */
  function rest() {
    for (const s of streams) if (!s.getTracks().some(t => t.readyState === 'live')) streams.delete(s);
    // Беззвучная заставка, которая крутится по кругу, не считается: иначе вкладки не засыпали бы никогда.
    const video = [...document.querySelectorAll('video,audio')].some(v => !v.paused && !v.ended && v.readyState > 1 && (!v.muted && v.volume > 0 || !v.loop && v.duration > 60 && v.videoWidth >= 480));
    const form = [...document.querySelectorAll('input,textarea,[contenteditable="true"]')].some(e => e.isContentEditable ? e.innerText.trim() : e.type === 'checkbox' || e.type === 'radio' ? e.checked !== e.defaultChecked : e.type !== 'hidden' && e.value !== e.defaultValue);
    return { hold: streams.size ? 'capture' : video ? 'video' : form ? 'form' : '', x: Math.round(scrollX), y: Math.round(scrollY) };
  }
  /** Страница после пробуждения: возвращаем место, как только она до него дорастёт, если человек не прокрутил сам. */
  function at(x, y) {
    let left = 40, own = false;
    const stop = () => { own = true; };
    for (const e of ['wheel', 'keydown', 'pointerdown', 'touchstart']) addEventListener(e, stop, { once: true, passive: true, capture: true });
    const go = () => {
      if (own || left-- < 0) return;
      if (document.documentElement.scrollHeight >= y + innerHeight || left < 1) scrollTo({ left: x, top: y, behavior: 'instant' });
      if (Math.abs(scrollY - y) > 2) setTimeout(go, 125);
    };
    go();
  }

  // ---- о чём видео: для словаря игры ----
  function topic() {
    let y = '';
    try { const d = document.getElementById('movie_player')?.getPlayerResponse?.()?.videoDetails; if (d) y = [d.title, d.author, ...(d.keywords || []).slice(0, 25)].join(' '); } catch { }
    const t = document.querySelector('[data-a-target="stream-game-link"]')?.innerText || '';
    return [t, document.title, y].join(' | ').slice(0, 900);
  }
  // ---- ссылка колесом или с Ctrl открывается в фоне, как в любом браузере ----
  addEventListener('mousedown', e => {
    if (!e.isTrusted || !(e.button === 1 || e.button === 0 && (e.ctrlKey || e.metaKey) && !e.shiftKey)) return;
    if (e.composedPath().some(n => n.localName === 'a' && n.href)) window.ipc.postMessage('{"cmd":"link.bg"}');
  }, { capture: true, passive: true });

  return { rest, at, low, back, shield, add, topic, warm: () => addEventListener('mouseover', warm, { passive: true, capture: true }) };
})() });
