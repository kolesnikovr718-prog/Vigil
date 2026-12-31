if (!window.__vgDub) window.__vgDub = (() => {
  // Достаёт субтитры видео и включает готовые фразы перевода точно по его времени.
  const zz = ms => new Promise(r => setTimeout(r, ms));
  const post = (cmd, m) => window.ipc.postMessage(JSON.stringify({ cmd, gen, ...m }));
  let gen = 0, key = '', timer = null, watch = null, ctx = null, gain = null, playing = null, lastTick = 0, now = -1, ducked = false;
  let o = { speak: true, volume: 1 };
  let clips = new Map(), dropped = [], cues = [];

  const yt = () => { const p = document.getElementById('movie_player'); return p && p.getPlayerResponse ? p : null; };
  const video = () => {
    let best = null, size = 0;
    for (const v of document.querySelectorAll('video')) {
      const r = v.getBoundingClientRect(), s = r.width * r.height + (v.paused ? 0 : 1);
      if (s > size) { best = v; size = s; }
    }
    return best;
  };
  const videoKey = v => {
    const u = new URL(location.href);
    return u.searchParams.get('v') || (u.pathname.startsWith('/shorts/') ? u.pathname : '') || (v && (v.currentSrc || v.src)) || '';
  };
  const ad = () => !!yt()?.classList.contains('ad-showing');

  async function youtube(target) {
    const p = yt(), want = new URL(location.href).searchParams.get('v') || location.pathname.split('/')[2];
    // При переходе между видео плеер какое-то время помнит предыдущее.
    for (let i = 0; i < 60 && p.getPlayerResponse()?.videoDetails?.videoId !== want; i++) await zz(100);
    const r = p.getPlayerResponse();
    if (r?.videoDetails?.videoId !== want || r.videoDetails.isLive) return null;
    const tracks = r.captions?.playerCaptionsTracklistRenderer?.captionTracks || [];
    if (!tracks.length) return null;
    const code = t => t.languageCode.split('-')[0], hand = tracks.filter(t => t.kind !== 'asr'), auto = tracks.find(t => t.kind === 'asr');
    // Готовый человеческий перевод лучше машинного; иначе берём язык самого видео.
    const spoken = auto && code(auto);
    const t = hand.find(t => code(t) === target) || hand.find(t => code(t) === spoken) || auto || hand[0];
    const load = async extra => {
      const u = new URL(t.baseUrl, location.href);
      for (const [k, v] of extra || []) if (!u.searchParams.has(k)) u.searchParams.set(k, v);
      u.searchParams.set('fmt', 'json3');
      try { const x = await (await fetch(u)).text(); return x ? JSON.parse(x) : null; } catch { return null; }
    };
    let data = await load();
    if (!data) {
      // YouTube отдаёт субтитры только с меткой своего плеера: просим плеер загрузить их и берём метку из его запроса.
      let found = null;
      const ob = new PerformanceObserver(l => { for (const e of l.getEntries()) if (e.name.includes('/api/timedtext') && e.name.includes('pot=')) found = e.name; });
      const hide = new CSSStyleSheet();
      hide.replaceSync('.ytp-caption-window-container{display:none!important}');
      document.adoptedStyleSheets = [...document.adoptedStyleSheets, hide];
      const was = p.isSubtitlesOn?.() ? p.getOption('captions', 'track') : null;
      try {
        ob.observe({ type: 'resource', buffered: true });
        p.loadModule?.('captions');
        for (let i = 0; i < 5 && !found; i++) {
          p.setOption('captions', 'track', {});
          await zz(120);
          p.setOption('captions', 'track', { languageCode: tracks[i % tracks.length].languageCode });
          for (let k = 0; k < 30 && !found; k++) await zz(50);
        }
      } catch { /* плеер изменился: останется перевод на слух */ }
      ob.disconnect();
      if (found) data = await load(new URL(found).searchParams);
      try { p.setOption('captions', 'track', was?.languageCode ? { languageCode: was.languageCode, kind: was.kind } : {}); } catch { }
      document.adoptedStyleSheets = document.adoptedStyleSheets.filter(s => s !== hide);
    }
    if (!data) return null;
    const pieces = [];
    for (const e of data.events || []) {
      const segs = (e.segs || []).filter(s => s.utf8 && s.utf8.trim());
      segs.forEach((s, i) => {
        const a = e.tStartMs + (s.tOffsetMs || 0), next = segs[i + 1];
        pieces.push([a, next ? e.tStartMs + (next.tOffsetMs || 0) : e.tStartMs + (e.dDurationMs || 2000), s.utf8]);
      });
    }
    // У автоматических субтитров строки перекрываются: слово кончается там, где началось следующее.
    if (t.kind === 'asr') pieces.forEach((x, i) => { if (pieces[i + 1]) x[1] = Math.min(x[1], Math.max(x[0] + 50, pieces[i + 1][0])); });
    return { lang: code(t), pieces };
  }

  async function tracks(target) {
    const v = video();
    const list = [...(v?.textTracks || [])].filter(t => t.kind === 'subtitles' || t.kind === 'captions');
    if (!list.length) return null;
    const t = list.find(t => t.language.startsWith(target)) || list.find(t => t.mode !== 'disabled') || list[0];
    if (t.mode === 'disabled') t.mode = 'hidden';
    for (let i = 0; i < 40 && !t.cues?.length; i++) await zz(100);
    if (!t.cues?.length) return null;
    return { lang: t.language, pieces: [...t.cues].map(c => [c.startTime * 1000, c.endTime * 1000, c.getCueAsHTML ? c.getCueAsHTML().textContent : c.text]) };
  }

  function quiet() {
    if (playing) { try { playing.stop(); } catch { } playing = null; }
    if (ducked) { ducked = false; window.__vgSubs?.duck(false); }
  }

  /** Реплика, которая звучит в этот миг. Исходный текст известен заранее, перевод добавляется, когда готов. */
  function at(t) {
    let a = 0, b = cues.length;
    while (a < b) { const m = (a + b) >> 1; if (cues[m][0] <= t + .04) a = m + 1; else b = m; }
    return a && t < cues[a - 1][1] + .3 ? a - 1 : -1;
  }

  async function speak(c, late) {
    c.used = true;
    const len = c.end - c.start;
    let buf;
    try { buf = await ctx.decodeAudioData(c.audio.slice(0)); } catch { return; }
    if (playing || !timer) { c.used = false; return; }
    const v = video(), s = ctx.createBufferSource();
    s.buffer = buf;
    s.playbackRate.value = Math.min(2, v?.playbackRate || 1);
    s.connect(gain);
    s.onended = () => { if (playing === s) playing = null; };
    playing = s;
    // После перемотки в середину фразы голос тоже начинает с середины.
    s.start(0, late > 1 ? Math.min(buf.duration * .9, buf.duration * late / Math.max(len, .5)) : 0);
  }

  function step() {
    const v = video(), k = videoKey(v);
    if (!v) return;
    if (k !== key) { post('dub.changed'); api.stop(); return; }
    const t = v.currentTime, idle = v.paused || v.seeking || ad();
    if (Math.abs(t - step.last) > 1.5) { quiet(); clips.forEach(c => { c.used = false; }); }
    step.last = t;
    if (idle ? ctx.state === 'running' : ctx.state === 'suspended') idle ? ctx.suspend() : ctx.resume();
    gain.gain.value = o.volume;

    for (const [i, c] of clips) if (c.end < t - 40 || c.start > t + 150) { clips.delete(i); dropped.push(i); }
    // Во время рекламы время относится к ней, а не к видео.
    const i = ad() ? -1 : at(t), cur = clips.get(i);
    window.__vgSubs.cue(i < 0 ? null : { i, source: cues[i][2], text: cur?.text || '' });
    if (!idle && cur && o.speak && cur.audio && !cur.used && !playing) speak(cur, t - cur.start);
    const talk = !!playing && !idle;
    if (talk !== ducked) { ducked = talk; window.__vgSubs.duck(talk); }
    const ms = performance.now();
    if (i !== now && i >= 0 || ms - lastTick > 700) {
      now = i >= 0 ? i : now;
      lastTick = ms;
      post('dub.tick', { t, now: i, drop: dropped.splice(0, 500), ready: [...clips.values()].some(c => c.end > t) });
    }
  }

  // Пока видео стоит или вкладку не видно и не слышно, часто проверять нечего.
  function loop() {
    clearTimeout(timer);
    const g = gen;
    step();
    if (ctx && gen === g) timer = setTimeout(loop, video()?.paused ? 250 : 50);
  }

  const api = {
    async probe(g, target) {
      api.stop();
      gen = g;
      for (let i = 0; i < 30 && !video(); i++) await zz(100);
      if (ad()) { post('dub.wait'); while (ad() && gen === g) await zz(300); }
      if (gen !== g) return;
      key = videoKey(video());
      const r = (yt() ? await youtube(target) : null) || await tracks(target).catch(() => null);
      if (gen !== g) return;
      if (r?.pieces.length > 2) post('dub.cues', { lang: r.lang, pieces: r.pieces, t: video()?.currentTime || 0 });
      else {
        post('dub.none');
        // Субтитров нет, перевод идёт на слух. Следим, не включилось ли другое видео.
        watch = setInterval(() => { if (videoKey(video()) !== key) { post('dub.changed'); clearInterval(watch); } }, 1000);
      }
    },
    start(opts, list) {
      Object.assign(o, opts); cues = list;
      if (!ctx) { ctx = new AudioContext(); gain = ctx.createGain(); gain.connect(ctx.destination); }
      clearTimeout(timer);
      step.last = video()?.currentTime || 0; now = -1;
      loop();
    },
    opt(x) { Object.assign(o, x); },
    put(c) {
      if (c.audio) { const b = atob(c.audio), a = new Uint8Array(b.length); for (let i = 0; i < b.length; i++) a[i] = b.charCodeAt(i); c.audio = a.buffer; }
      clips.set(c.i, c);
    },
    flush() { quiet(); clips.clear(); now = -1; },
    stop() { gen = 0; clearInterval(watch); clearTimeout(timer); timer = null; quiet(); clips.clear(); dropped = []; cues = []; ctx?.close(); ctx = null; window.__vgSubs?.end(); },
  };
  return api;
})();
