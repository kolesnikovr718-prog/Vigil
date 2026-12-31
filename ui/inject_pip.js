if (!window.__vgPip) Object.defineProperty(window, '__vgPip', { enumerable: false, value: (() => {
  // Оставляет на странице только видео. Элемент не переносится, поэтому плеер, субтитры и перевод работают дальше.
  const post = (cmd, m) => window.ipc.postMessage(JSON.stringify({ cmd, ...m }));
  let sheet, video, ups = [], ui, timer, poll = 0, held = false, ears = null, alone = false;
  const CSS = `html.vg-pip,html.vg-pip body{overflow:hidden!important;background:#000!important}
html.vg-pip body *{visibility:hidden!important}
html.vg-pip .vg-up{transform:none!important;translate:none!important;scale:none!important;filter:none!important;contain:none!important;perspective:none!important;will-change:auto!important;clip-path:none!important;mask:none!important;overflow:visible!important;container-type:normal!important;content-visibility:visible!important;opacity:1!important;backdrop-filter:none!important}
html.vg-pip video.vg-v{visibility:visible!important;position:fixed!important;inset:0!important;width:100vw!important;height:100vh!important;max-width:none!important;max-height:none!important;min-width:0!important;min-height:0!important;margin:0!important;object-fit:contain!important;transform:none!important;z-index:2147483600!important}
html.vg-pip [data-vigil],html.vg-pip [data-vigil] *{visibility:visible!important}`;
  const biggest = () => {
    let best = null, size = 0;
    for (const v of document.querySelectorAll('video')) {
      const r = v.getBoundingClientRect(), s = r.width * r.height * (v.paused ? 1 : 3);
      if (v.readyState && s > size) { best = v; size = s; }
    }
    return best;
  };
  function button(d, title, f) {
    const NS = 'http://www.w3.org/2000/svg', b = document.createElement('button'), s = document.createElementNS(NS, 'svg'), p = document.createElementNS(NS, 'path');
    b.title = title; b.dataset.vigil = '';
    b.style.cssText = 'all:unset;cursor:pointer;width:34px;height:34px;display:grid;place-items:center;color:#fff;background:#0d0c14b3;pointer-events:auto';
    s.setAttribute('viewBox', '0 0 24 24'); s.style.cssText = 'width:20px;height:20px;fill:none;stroke:currentColor;stroke-width:1.8;stroke-linecap:round;stroke-linejoin:round';
    p.setAttribute('d', d); s.append(p); b.append(s);
    b.addEventListener('click', e => { e.stopPropagation(); f(p); });
    return b;
  }
  const PLAY = 'M8 5l11 7-11 7z', PAUSE = 'M8 5v14M16 5v14';
  function controls() {
    ui = document.createElement('div');
    ui.dataset.vigil = 'pip';
    ui.style.cssText = 'all:initial;position:fixed;inset:0;z-index:2147483646;cursor:move';
    const bar = document.createElement('div');
    bar.dataset.vigil = '';
    bar.style.cssText = 'position:absolute;top:8px;right:8px;display:flex;gap:4px;opacity:0;transition:opacity .18s';
    const play = button(video.paused ? PLAY : PAUSE, 'Пауза и воспроизведение', () => video.paused ? video.play() : video.pause());
    const icon = () => play.querySelector('path').setAttribute('d', video.paused ? PLAY : PAUSE);
    video.addEventListener('play', icon); video.addEventListener('pause', icon);
    bar.append(play, button('M4 5h16v14H4zM9 12h6M12 9l-3 3 3 3', 'Вернуть во вкладку', () => post('pip.back')), button('M7 7l10 10M17 7L7 17', 'Закрыть и поставить на паузу', () => { video.pause(); post('pip.close'); }));
    ui.append(bar);
    ui.addEventListener('mousemove', () => { bar.style.opacity = 1; clearTimeout(timer); timer = setTimeout(() => { bar.style.opacity = 0; }, 1800); });
    ui.addEventListener('mouseleave', () => { bar.style.opacity = 0; });
    ui.addEventListener('mousedown', e => { if (e.button === 0 && !e.target.closest('button')) post('pip.drag'); });
    ui.addEventListener('dblclick', e => { if (!e.target.closest('button')) post('pip.back'); });
    ui.addEventListener('wheel', e => { video.volume = Math.max(0, Math.min(1, video.volume - Math.sign(e.deltaY) * .05)); }, { passive: true });
    document.body.append(ui);
  }
  function strip(v) {
      video = v;
      if (document.fullscreenElement) document.exitFullscreen();
      sheet ||= new CSSStyleSheet(); sheet.replaceSync(CSS);
      document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet];
      video.classList.add('vg-v');
      for (let e = video.parentElement; e && e !== document.documentElement; e = e.parentElement) { e.classList.add('vg-up'); ups.push(e); }
      document.documentElement.classList.add('vg-pip');
  }
  const tell = () => video && post('stage.video', { paused: video.paused, volume: video.volume, muted: video.muted });
  return {
    /** Панель оверлея или второго монитора: управление видео снаружи. С only остаётся только видео. Плеер может появиться не сразу. */
    bare(on, only = true) {
      clearInterval(poll); poll = 0;
      if (!on) return this.leave();
      if (alone !== only) this.leave(true);
      alone = only;
      const look = () => {
        if (video && !video.isConnected) this.leave(true);
        const v = !video && biggest();
        if (!v) return;
        if (only) strip(v); else video = v;
        ears = new AbortController();
        for (const e of ['play', 'pause', 'volumechange']) v.addEventListener(e, tell, { signal: ears.signal });
        tell();
      };
      look(); poll = setInterval(look, 700);
    },
    /** Пока панели не видно, видео стоит. Продолжается, только если остановили мы, а не человек. */
    hold(on) {
      const v = video || biggest();
      if (on) { if (v && !v.paused) { held = true; v.pause(); } }
      else if (held) { held = false; v?.play()?.catch(() => {}); }
    },
    act(what, to) {
      const v = video || biggest();
      if (!v) return;
      if (what === 'play') v.paused ? v.play()?.catch(() => {}) : v.pause();
      if (what === 'mute') v.muted = !v.muted;
      if (what === 'volume') { v.volume = to; if (to > 0) v.muted = false; }
    },
    enter() {
      if (video) return 0;
      const v = biggest();
      if (!v) return 0;
      strip(v);
      controls();
      return (video.videoWidth / video.videoHeight) || 16 / 9;
    },
    leave(keep) {
      if (!keep) { clearInterval(poll); poll = 0; }
      ears?.abort(); ears = null;
      if (!video) return;
      document.documentElement.classList.remove('vg-pip');
      video.classList.remove('vg-v'); ups.forEach(e => e.classList.remove('vg-up')); ups = [];
      document.adoptedStyleSheets = document.adoptedStyleSheets.filter(s => s !== sheet);
      ui?.remove(); ui = null; video = null;
      dispatchEvent(new Event('resize'));
    },
  };
})() });
