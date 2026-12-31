// Собирает все русские надписи интерфейса и сверяет их со словарём ui/en.json.
// node scripts/words.js          что не переведено и что в словаре лишнее
// Нужны acorn и acorn-walk: npm i acorn acorn-walk
const fs = require('fs'), path = require('path');
const acorn = require('acorn'), walk = require('acorn-walk');
const root = path.join(__dirname, '..'), RU = /[а-яё]/i, found = new Map();
const add = (s, where) => { s = s.trim(); if (RU.test(s) && !/^[{}\s.,:;()«»-]*$/.test(s)) (found.get(s) || found.set(s, new Set()).get(s)).add(where); };
// «Занято ${x}» и 'Занято ' + x превращаются в «Занято {}».
function flat(n) {
  if (n.type === 'Literal') return typeof n.value === 'string' ? n.value : '{}';
  if (n.type === 'TemplateLiteral') return n.quasis.map(q => q.value.cooked).join('{}');
  if (n.type === 'BinaryExpression' && n.operator === '+') return flat(n.left) + flat(n.right);
  return '{}';
}
for (const f of fs.readdirSync(path.join(root, 'ui')).filter(f => /\.(js|html)$/.test(f))) {
  const src = fs.readFileSync(path.join(root, 'ui', f), 'utf8');
  if (f.endsWith('.js') && !['tongue.js', 'selftest.js'].includes(f)) {
    const tree = acorn.parse(src, { ecmaVersion: 'latest' }), used = new Set();
    walk.ancestor(tree, {
      BinaryExpression(n, _, anc) { const up = anc[anc.length - 2]; if (n.operator === '+' && !(up?.type === 'BinaryExpression' && up.operator === '+')) { add(flat(n), f); (function m(y) { if (y.type === 'BinaryExpression' && y.operator === '+') { m(y.left); m(y.right); } else used.add(y); })(n); } },
    });
    walk.full(tree, n => { if ((n.type === 'Literal' && typeof n.value === 'string' || n.type === 'TemplateLiteral') && !used.has(n)) add(flat(n), f); });
  } else if (f.endsWith('.html')) {
    for (const m of src.replace(/<script[\s\S]*?<\/script>/g, '').matchAll(/>([^<]+)<|(?:title|placeholder|aria-label)="([^"]+)"/g)) add(m[1] || m[2], f);
  }
}
const rs = d => fs.readdirSync(d, { withFileTypes: true }).flatMap(e => e.isDirectory() ? rs(path.join(d, e.name)) : e.name.endsWith('.rs') ? [path.join(d, e.name)] : []);
// Слова для разбора патчей, словари игр и просьбы к моделям на экран не попадают.
const deaf = /(?:testserver|voice\/lang|games|interest|patch|digest|log|tongue)\.rs$/;
for (const f of rs(path.join(root, 'src'))) {
  let src = fs.readFileSync(f, 'utf8');
  const cut = src.search(/#\[cfg\(test\)\]\s*mod tests\b/);
  if (cut >= 0) src = src.slice(0, cut);
  // Кавычка как отдельный символ сбила бы разбор строк.
  src = src.replace(/b?'\\?"'/g, "' '").replace(/eprintln!\([^;]*;/g, '').replace(/(?:log::)?note\("[^;]*;/g, '');
  const name = path.relative(root, f);
  for (const m of src.matchAll(/\/\/[^\n]*|"((?:[^"\\]|\\[\s\S])*)"/g)) {
    if (m[1] === undefined) continue;
    const s = m[1].replace(/\\\n\s*/g, '').replace(/\\n/g, '\n').replace(/\\"/g, '"').replace(/\\\\/g, '\\').replace(/\{\{/g, '{').replace(/\{[^}]*\}/g, '{}');
    if (!deaf.test(name) || process.argv.includes('--all')) add(s, name);
  }
}
const book = JSON.parse(fs.readFileSync(path.join(root, 'ui/en.json'), 'utf8')), skip = new Set(JSON.parse(fs.readFileSync(path.join(__dirname, 'words.skip.json'), 'utf8')));
const miss = [...found].filter(([s]) => !(s in book) && !skip.has(s)), extra = Object.keys(book).filter(k => !found.has(k));
if (process.argv.includes('--json')) console.log(JSON.stringify(miss.map(([s, w]) => [s, [...w].join(' ')]), null, 0));
else { for (const [s, w] of miss) console.log(JSON.stringify(s), [...w].join(' ')); console.log(`надписей ${found.size}, без перевода ${miss.length}, лишних в словаре ${extra.length}`); extra.forEach(k => console.log('лишняя:', k)); }
process.exitCode = miss.length ? 1 : 0;
