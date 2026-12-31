'use strict';
// Английский интерфейс. Страницы написаны по-русски, здесь надписи заменяются по словарю до того, как их увидят.
window.TONGUE_ON = true;
const TR = (() => {
  const RU = /[а-яё]/i, memo = new Map();
  // Надписи с подстановками: «Занято {}». Длинные проверяются раньше, чтобы короткая не съела чужое.
  const esc = s => s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  const forms = Object.entries(TONGUE).filter(([k]) => k.includes('{}')).sort((a, b) => b[0].replaceAll('{}', '').length - a[0].replaceAll('{}', '').length)
    .map(([k, v]) => [new RegExp('^' + k.split('{}').map(esc).join('([\\s\\S]*?)') + '$'), v]);
  function text(s) {
    if (!s || !RU.test(s)) return s;
    const lead = s.match(/^\s*/)[0], tail = s.slice(lead.length).match(/\s*$/)[0], core = s.slice(lead.length, s.length - tail.length);
    let out = memo.get(core);
    if (out === undefined) {
      out = TONGUE[core];
      if (out === undefined) for (const [re, v] of forms) {
        const m = core.match(re);
        if (m) { let i = 1; out = v.replace(/\{\}/g, () => text(m[i++])); break; }
      }
      // «5 закладок»: число остаётся, слово переводится.
      const many = out === undefined && core.match(/^([\d\s.,]+) (\D+)$/);
      if (many && text(many[2]) !== many[2]) out = `${many[1]} ${text(many[2])}`;
      // Несколько надписей через запятую или точку, например состояние вкладки.
      if (out === undefined) for (const sep of ['. ', ', ', ': ']) if (core.includes(sep)) {
        const parts = core.split(sep), done = parts.map(text);
        if (done.some((d, i) => d !== parts[i])) { out = done.join(sep); break; }
      }
      // «Dota 2: нет связи: …»: пояснение после первого двоеточия может быть в словаре целиком.
      const at = core.indexOf(': ');
      if (at > 0) { const rest = core.slice(at + 2), whole = TONGUE[rest]; if (whole) out = text(core.slice(0, at)) + ': ' + whole; }
      out ??= core;
      if (memo.size > 4000) memo.clear();
      memo.set(core, out);
    }
    return lead + out + tail;
  }
  const ATTR = ['title', 'aria-label', 'placeholder', 'alt'];
  // Чужие слова не трогаем: заголовки страниц, новости, тексты человека.
  const alien = n => (n.nodeType === 1 ? n : n.parentElement)?.closest('[data-raw],textarea,script,style,.pin .name,.tab > span,.line b,.item h3,.item p,.original,.lines,.task .t');
  function node(n) {
    if (alien(n)) return;
    if (n.nodeType === 3) { const t = text(n.data); if (t !== n.data) n.data = t; return; }
    if (n.nodeType !== 1) return;
    for (const a of ATTR) { const v = n.getAttribute(a); if (v && RU.test(v)) { const t = text(v); if (t !== v) n.setAttribute(a, t); } }
    for (const c of n.childNodes) node(c);
  }
  const all = { childList: true, subtree: true, characterData: true, attributes: true, attributeFilter: ATTR };
  new MutationObserver(list => { for (const m of list) if (m.type === 'childList') m.addedNodes.forEach(node); else node(m.target); }).observe(document.documentElement, all);
  node(document.documentElement);
  for (const f of ['confirm', 'alert']) { const was = window[f].bind(window); window[f] = s => was(text(s)); }
  return text;
})();
