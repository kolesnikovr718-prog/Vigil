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

  // ---- что играет: значок звука на вкладке и мини-плеер ----
  const known = new Set();
  let main = null, told = '', beat = 0, soon = 0;
  const heard = m => !m.paused && !m.ended && m.readyState > 1 && !m.muted && m.volume > 0;
  const long = m => m.duration > 20 || m.duration === Infinity;
  function tell() {
    soon = 0;
    for (const m of known) if (m.paused && !m.isConnected && m !== main) known.delete(m);
    const all = [...known], now = all.find(m => heard(m) && long(m)) || all.find(heard);
    if (now && (long(now) || !main)) main = now;
    clearTimeout(beat);
    // Название песни или серии сменяется без событий плеера, поэтому изредка сверяемся, пока что-то играет.
    if (now) beat = setTimeout(tell, 2500);
    if (!main) return;
    const s = navigator.mediaSession?.metadata;
    const m = { cmd: 'media', on: !main.paused && !main.ended, loud: !!now, long: long(main), title: String(s?.title || document.title || '').slice(0, 160), by: String(s?.artist || '').slice(0, 100), volume: main.muted ? 0 : main.volume,
      game: /(^|\.)twitch\.tv$/.test(location.hostname) ? (document.querySelector('[data-a-target="stream-game-link"]')?.innerText || '').slice(0, 80) : '' };
    const key = JSON.stringify(m);
    if (key === told || !told && !now) return;
    told = key;
    window.ipc.postMessage(key);
  }
  const later = () => { soon ||= setTimeout(tell, 120); };
  const note2 = m => {
    if (known.has(m)) return later();
    known.add(m);
    for (const e of ['playing', 'pause', 'ended', 'volumechange', 'emptied']) m.addEventListener(e, later);
    later();
  };
  addEventListener('play', e => { if (e.target instanceof HTMLMediaElement) note2(e.target); }, true);
  // Проигрыватели музыки часто не кладут свой <audio> в страницу, и событие от него сюда не дошло бы.
  const play = HTMLMediaElement.prototype.play;
  HTMLMediaElement.prototype.play = { play() { try { note2(this); } catch { } return play.apply(this, arguments); } }.play;
  function media(what, to) {
    if (!main) return;
    if (what === 'toggle') main.paused ? play.call(main).catch(() => { }) : main.pause();
    if (what === 'volume') { main.muted = to === 0; main.volume = to; }
  }

  // ---- рекламные вставки внутри роликов ----
  let cut = null, note3 = null;
  function skip(id, list, words) { cut = { id, list, words, kept: new Set() }; }
  addEventListener('timeupdate', e => {
    const v = e.target;
    if (!cut || v.localName !== 'video' || v.paused) return;
    const box = v.closest('#movie_player');
    // Ролик уже другой, или идёт обычная реклама самого YouTube.
    if (!box || box.classList.contains('ad-showing') || new URLSearchParams(location.search).get('v') !== cut.id) return;
    const i = cut.list.findIndex(([a, b], n) => v.currentTime >= a && v.currentTime < b - .4 && !cut.kept.has(n));
    if (i < 0) return;
    const [a, b] = cut.list[i], c = cut;
    v.currentTime = Math.min(b, v.duration || b);
    note3?.remove();
    const el = note3 = document.createElement('div'), t = document.createElement('span'), back = document.createElement('button');
    el.style.cssText = 'position:absolute;z-index:70;left:16px;bottom:72px;display:flex;gap:12px;align-items:center;padding:9px 12px;border-radius:10px;background:rgb(18 16 24/.92);color:#eee;font:14px system-ui';
    back.style.cssText = 'border:0;padding:4px 10px;border-radius:7px;background:#d3a94f;color:#121018;font:600 13px system-ui;cursor:pointer';
    t.textContent = c.words[0]; back.textContent = c.words[1];
    back.addEventListener('click', e => { e.stopPropagation(); c.kept.add(i); v.currentTime = a; el.remove(); });
    el.append(t, back); box.append(el);
    setTimeout(() => el.remove(), 6000);
  }, true);

  // ---- вход на сайт: подсказка у поля, подстановка и вопрос «Сохранить пароль?» ----
  // Подсказку рисует сам браузер. Страница пароля не видит, пока человек не выбрал, кем войти.
  const top1 = window.top === window, tellIn = m => window.ipc.postMessage(JSON.stringify(m));
  const seen1 = e => { const r = e.getBoundingClientRect(); return r.width > 20 && r.height > 8 && !e.disabled && getComputedStyle(e).visibility !== 'hidden'; };
  const auto = e => (e.getAttribute('autocomplete') || '').toLowerCase();
  const secret = e => e?.localName === 'input' && (e.type === 'password' || e.__vgPass) && !/one-time-code|cc-/.test(auto(e));
  const named = e => e?.localName === 'input' && /^(text|email|tel|)$/.test(e.getAttribute('type') || '') && !/one-time-code|cc-|search/.test(auto(e));
  /** Поля той же формы. У страниц без <form> и с теневыми деревьями берётся ближайшая общая часть, где есть пароль. */
  function fields(e) {
    if (e.form) return [...e.form.elements].filter(x => x.localName === 'input');
    // Обход ограничен: на огромной странице щелчок не должен ничего подвешивать.
    let left = 6000;
    const out = [], dig = (root, n) => { for (const x of root.querySelectorAll('*')) { if (--left < 0) return; if (x.localName === 'input') out.push(x); else if (x.shadowRoot && n < 6) dig(x.shadowRoot, n + 1); if (out.length > 60) return; } };
    for (let p = e, i = 0; p && i < 14 && left > 0; i++, p = p.parentNode || p.host) {
      if (!(p instanceof Element || p instanceof ShadowRoot || p instanceof Document)) continue;
      out.length = 0; dig(p, 0);
      if (out.some(x => secret(x)) && (out.length > 1 || p instanceof Document)) break;
    }
    return [...out];
  }
  const userOf = (all, pass) => {
    const good = all.filter(x => named(x) && x.value !== undefined), before = pass ? good.filter(x => x.compareDocumentPosition(pass) & 4 || x.getRootNode() !== pass.getRootNode()) : good;
    return good.find(x => /username/.test(auto(x))) || good.find(x => /email/.test(auto(x)) || x.type === 'email') || before.filter(seen1).at(-1) || good.find(seen1);
  };
  const entry = e => secret(e) ? !/new-password/.test(auto(e)) : named(e) && (/username/.test(auto(e)) || fields(e).some(x => secret(x) && !/new-password/.test(auto(x)) && userOf(fields(e), x) === e));
  let near = null, lastUser = '', filled = 0;
  function hint(e) {
    const f = e.composedPath()[0];
    // После подстановки фокус возвращается в поле сам: второй раз спрашивать не о чем.
    if (!e.isTrusted || Date.now() - filled < 1200 || !(f instanceof Element) || !entry(f) || f.readOnly && !secret(f)) return;
    near = f;
    const r = f.getBoundingClientRect();
    tellIn({ cmd: 'login.at', x: Math.max(0, r.left), y: Math.max(0, r.bottom + 4) });
  }
  const hush = () => { if (near) { near = null; tellIn({ cmd: 'login.off' }); } };
  function put(e, v) {
    const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set;
    e.focus({ preventScroll: true });
    set.call(e, v);
    for (const t of ['input', 'change']) e.dispatchEvent(new Event(t, { bubbles: true, composed: true }));
  }
  function login(user, pass) {
    const e = near?.isConnected ? near : [...document.querySelectorAll('input[type=password]')].find(seen1);
    near = null; filled = Date.now(); touched = true;
    if (!e) return;
    const all = fields(e), p = secret(e) ? e : all.find(x => secret(x) && seen1(x) && !/new-password/.test(auto(x))), u = secret(e) ? userOf(all, e) : e;
    if (u && user && !u.readOnly) put(u, user);
    if (p) put(p, pass);
    lastUser = user;
  }
  let sent = '', late = 0, touched = false;
  /** Форму отправляют. Что в ней нового, решает браузер. */
  function sending(e) {
    const all = fields(e), p = all.filter(x => secret(x) && x.value);
    if (!p.length) { const u = userOf(all); if (u?.value) lastUser = u.value; return; }
    // Новый пароль вводят дважды: он и нужен.
    const twice = p.find((x, i) => p.some((y, j) => i !== j && x.value === y.value)), fresh = p.find(x => /new-password/.test(auto(x)));
    const pass = (twice || fresh || p[0]).value, user = (p.length > 1 && p.some(x => /current-password/.test(auto(x))) ? '' : userOf(all, p[0])?.value) || (p.length > 1 ? '' : lastUser), key = user + '\n' + pass;
    if (key === sent && Date.now() - late < 4000) return;
    sent = key; late = Date.now();
    tellIn({ cmd: 'login.sent', user, pass, old: p[0].value === pass ? '' : p[0].value });
  }
  if (top1 && /^https?:$/.test(location.protocol)) {
    addEventListener('focusin', e => { if (navigator.userActivation?.hasBeenActive !== false) hint(e); }, true);
    addEventListener('click', e => { if (e.composedPath()[0] === document.activeElement || e.composedPath()[0] instanceof HTMLInputElement) hint(e); }, true);
    // Щелчок по подсказке уводит фокус из страницы целиком: её прятать рано.
    addEventListener('focusout', () => setTimeout(() => { if (near && document.hasFocus() && near !== document.activeElement && !near.matches(':focus')) hush(); }, 0), true);
    for (const t of ['input', 'scroll', 'resize', 'pagehide']) addEventListener(t, e => { if (e.isTrusted) hush(); }, { capture: true, passive: true });
    addEventListener('keydown', e => {
      if (e.key === 'Escape') hush();
      const f = e.composedPath()[0];
      if (e.isTrusted && e.key === 'Enter' && f instanceof HTMLInputElement && (secret(f) || named(f) && entry(f))) { hush(); sending(f); }
    }, true);
    addEventListener('submit', e => { const f = e.target instanceof HTMLFormElement && [...e.target.elements].find(x => secret(x) || named(x) && entry(x)); if (f) sending(f); }, true);
    // Многие сайты обходятся без отправки формы: хватает щелчка по кнопке рядом с заполненным паролем.
    addEventListener('click', e => {
      const b = touched && e.isTrusted && e.composedPath().find(n => n instanceof Element && (n.localName === 'button' || n.matches('input[type=submit],[role=button]')));
      if (!b) return;
      const text = (b.innerText || b.value || '').trim(), type = b.getAttribute('type');
      // «Показать пароль» и прочие мелкие кнопки у поля формы не отправляют.
      if (type === 'button' && !/вход|войти|вхожу|далее|продолж|регистр|созда|сохран|log ?in|sign ?(in|up)|continue|next|register|create|save|change/i.test(text) || !text && type !== 'submit') return;
      const all = fields(b), p = all.find(x => secret(x) && x.value) || all.find(x => named(x) && entry(x) && x.value);
      if (p) sending(p);
    }, true);
    // «Показать пароль» превращает поле в обычное: помним, чем оно было.
    addEventListener('input', e => { const f = e.composedPath()[0]; if (!(f instanceof HTMLInputElement)) return; if (secret(f) || /username|email/.test(auto(f)) || f.type === 'email') touched = true; if (f.type === 'password' && !f.__vgPass) Object.defineProperty(f, '__vgPass', { value: true }); }, true);
  }

  return { login, skip, media, rest, at, low, back, shield, add, topic, warm: () => addEventListener('mouseover', warm, { passive: true, capture: true }) };
})() });
