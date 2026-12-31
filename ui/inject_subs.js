if (!window.__vgSubs) window.__vgSubs = (() => {
  // Субтитры поверх видео и громкость оригинала, пока идёт перевод.
  const near = (a, b) => Math.abs(a - b) < .011;

  // ---- громкость ----
  // Для каждого плеера помним base — громкость, которую хочет сам человек, и set — ту, что поставили мы.
  const held = new Map();
  let level = 1, under = 1, talk = false, floor = 0, on = false, scan = 0, hand = -1e9;
  const goal = h => {
    const k = (h.free ? 1 : level) * (talk ? under : 1);
    return Math.max(h.base * k, Math.min(h.base, floor));
  };
  const put = (m, h, to) => { h.set = Math.max(0, Math.min(1, to)); m.volume = h.set; };
  // Громкость меняется плавно, без щелчков.
  function move(m, h) {
    clearInterval(h.fade); h.fade = 0;
    const from = m.volume, to = goal(h), t0 = performance.now();
    if (from === to) { h.set = to; return; }
    h.fade = setInterval(() => {
      const k = Math.min(1, (performance.now() - t0) / 200);
      if (k === 1) { clearInterval(h.fade); h.fade = 0; }
      put(m, h, k === 1 ? to : from + (to - from) * k);
    }, 20);
  }
  function changed(e) {
    const m = e.target, h = held.get(m);
    if (!h || near(m.volume, h.set)) return;
    clearInterval(h.fade); h.fade = 0;
    if (performance.now() - hand < 1200) {
      // Человек сам взялся за громкость в плеере: его выбор важнее нашего.
      h.base = h.set = m.volume; h.free = true;
    } else {
      // Плеер вернул громкость сам, например после рекламы.
      if (!near(m.volume, h.base)) h.base = m.volume;
      h.set = m.volume;
      setTimeout(() => { if (on && held.has(m)) move(m, h); }, 60);
    }
  }
  function look() {
    for (const [m, h] of held) if (!m.isConnected) { clearInterval(h.fade); m.removeEventListener('volumechange', changed); held.delete(m); }
    for (const m of document.querySelectorAll('video,audio')) if (!held.has(m)) {
      const h = { base: m.volume, set: m.volume, free: false, fade: 0 };
      held.set(m, h);
      m.addEventListener('volumechange', changed);
      move(m, h);
    }
    return held.size > 0;
  }
  const all = () => held.forEach((h, m) => move(m, h));
  for (const e of ['pointerdown', 'pointerup', 'keydown', 'wheel']) addEventListener(e, x => { if (x.isTrusted) hand = performance.now(); }, { capture: true, passive: true });
  addEventListener('pointermove', x => { if (x.isTrusted && x.buttons) hand = performance.now(); }, { capture: true, passive: true });
  function release() {
    on = talk = false;
    clearInterval(scan);
    held.forEach((h, m) => {
      clearInterval(h.fade);
      m.removeEventListener('volumechange', changed);
      if (near(m.volume, h.set)) m.volume = h.base;
    });
    held.clear();
  }
  // Плееры запоминают последнюю громкость. Уходя со страницы, возвращаем свою, а не приглушённую.
  addEventListener('pagehide', release);

  // ---- субтитры ----
  let skin = { bg: '#0d0c14', text: '#ffffff', accent: '#d3a94f' };
  let box = null, mode = 'text', shown = [], cueKey = '';
  function place(again) {
    if (!box) {
      box = document.createElement('div');
      box.dataset.vigil = 'subs';
      box.setAttribute('popover', 'manual');
      box.style.cssText = 'all:initial;display:block;position:fixed;inset:auto;margin:0;padding:0;border:0;background:none;overflow:visible;z-index:2147483647;text-align:center;pointer-events:none';
      document.body.append(box);
      again = true;
    }
    // Верхний слой браузера виден и над страницей, и над видео на весь экран, даже если на весь экран открыт сам <video>.
    if (box.showPopover) {
      if (again && box.matches(':popover-open')) box.hidePopover();
      if (!box.matches(':popover-open')) try { box.showPopover(); } catch { }
    } else {
      const f = document.fullscreenElement, home = f && f.tagName !== 'VIDEO' ? f : document.body;
      if (box.parentNode !== home) home.append(box);
    }
    let best = null, size = 40000;
    for (const v of document.querySelectorAll('video')) {
      const r = v.getBoundingClientRect(), s = r.width * r.height;
      if (s > size && r.bottom > 80 && r.top < innerHeight - 80) { best = r; size = s; }
    }
    const b = best || { left: innerWidth * .08, right: innerWidth * .92, bottom: innerHeight, height: innerHeight, width: innerWidth };
    // Полоса управления плеером занимает до 60 точек снизу, субтитры стоят над ней.
    const up = Math.max(b.height * .11, Math.min(68, b.height * .22));
    box.style.left = Math.max(0, b.left) + 'px'; box.style.right = Math.max(0, innerWidth - b.right) + 'px';
    box.style.bottom = Math.max(12, innerHeight - b.bottom + up) + 'px';
    box.style.fontSize = Math.max(15, Math.min(34, b.width * .029)) + 'px';
  }
  const row = (text, small) => {
    const d = document.createElement('div'), s = document.createElement('span');
    d.style.cssText = 'display:block;margin:0 auto .16em;max-width:92%';
    s.dir = 'auto';
    // Только textContent: угловые скобки и прочее в репликах остаются просто текстом.
    s.textContent = text;
    // Те же цвета, углы и шрифт, что у окошек браузера. Оригинал тише перевода.
    s.style.cssText = `display:inline-block;box-sizing:border-box;max-width:100%;padding:.24em .8em;background:${skin.bg}e6;border:1px solid ${small ? 'transparent' : skin.accent + '66'};border-radius:.5em;white-space:pre-wrap;overflow-wrap:anywhere;color:${skin.text}${small ? 'cc' : ''};font:${small ? '400 .78em' : '600 1em'}/1.35 system-ui,-apple-system,"Segoe UI","Segoe UI Emoji",sans-serif`;
    d.append(s);
    return d;
  };
  function draw() {
    const rows = [];
    if (mode !== 'off') for (const p of shown) {
      if (mode === 'both' && p.source && p.source !== p.text) rows.push(row(p.source, !!p.text));
      if (p.text && (mode === 'both' || !p.same)) rows.push(row(p.text));
    }
    if (!rows.length) { if (box) { if (box.matches(':popover-open')) box.hidePopover(); box.remove(); box = null; } return; }
    place();
    box.replaceChildren(...rows);
  }
  addEventListener('fullscreenchange', () => { if (box) place(true); });
  for (const e of ['resize', 'scroll']) addEventListener(e, () => { if (box) place(); }, { passive: true });

  const drop = p => { clearTimeout(p.timer); shown = shown.filter(x => x !== p); };
  return {
    look(l) { skin = l; if (box) draw(); },
    mode(m) { if (m !== mode) { mode = m; draw(); } },
    /** Реплика по времени видео: её включает и убирает дубляж. null — сейчас тишина. */
    cue(c) {
      const key = c ? c.i + '|' + (c.text || '') : '';
      if (key === cueKey) return;
      cueKey = key;
      shown = c ? [c] : [];
      draw();
    },
    /** Фраза на слух. Сначала приходит оригинал, позже к нему же перевод. */
    phrase(p) {
      let old = shown.find(x => x.id === p.id);
      if (!old) {
        // Перевод к давно ушедшей фразе показывать поздно.
        if (shown.some(x => x.id > p.id)) return;
        shown.push(old = { id: p.id });
        while (shown.length > 2) drop(shown[0]);
      }
      Object.assign(old, p);
      clearTimeout(old.timer);
      old.timer = setTimeout(() => { drop(old); draw(); }, old.text ? Math.min(9000, 2200 + old.text.length * 65) : 9000);
      draw();
    },
    /** original — доля громкости оригинала, duck — ещё одна доля, пока говорит перевод, least — тише нельзя. */
    level(original, duck, least) {
      if (original !== level) held.forEach(h => { h.free = false; });
      level = original; under = duck; floor = least;
      if (!on) { on = true; scan = setInterval(look, 1000); }
      const any = look();
      all();
      return any;
    },
    duck(x) { if (on && x !== talk) { talk = x; all(); } },
    end() { release(); shown.forEach(p => clearTimeout(p.timer)); shown = []; cueKey = ''; draw(); },
  };
})();
