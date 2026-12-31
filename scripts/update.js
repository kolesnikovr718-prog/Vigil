#!/usr/bin/env node
// Ключи и подпись обновлений.
//   node scripts/update.js key  папка                  создаёт update.key (хранить в секрете!) и печатает открытый ключ для VIGIL_UPDATE_KEY
//   node scripts/update.js sign update.key описание.json версия система=файл=https://адрес ...
// Системы: mac-arm64, mac-x64 (zip с Vigil.app), windows-x64 (Vigil-setup-x64.exe). Рядом появится описание.json.sig.
const fs = require('fs'), path = require('path'), c = require('crypto');
const [, , what, ...a] = process.argv;
const open = k => c.createPublicKey(k).export({ type: 'spki', format: 'der' }).subarray(-32).toString('hex');
if (what === 'key' && a[0]) {
  const f = path.join(a[0], 'update.key');
  const { privateKey } = c.generateKeyPairSync('ed25519');
  fs.writeFileSync(f, privateKey.export({ type: 'pkcs8', format: 'pem' }), { mode: 0o600, flag: 'wx' });
  console.log(open(privateKey));
} else if (what === 'sign' && a.length > 3) {
  const [key, out, version, ...files] = a, k = c.createPrivateKey(fs.readFileSync(key));
  if (!/^\d+\.\d+\.\d+$/.test(version)) throw new Error('версия вида 1.2.3');
  const log = fs.readFileSync(path.join(__dirname, '..', 'CHANGELOG.md'), 'utf8'), at = log.indexOf(`## ${version}`);
  const list = Object.fromEntries(files.map(f => { const [s, p, ...u] = f.split('='), b = fs.readFileSync(p); return [s, { url: u.join('='), size: b.length, sha256: c.createHash('sha256').update(b).digest('hex') }]; }));
  const text = JSON.stringify({ version, notes: at < 0 ? '' : log.slice(at).split('\n## ')[0].slice(0, 4000), files: list }, null, 2);
  fs.writeFileSync(out, text);
  fs.writeFileSync(out + '.sig', c.sign(null, Buffer.from(text), k).toString('hex'));
  console.log('подписано ключом ' + open(k));
} else { console.error(fs.readFileSync(__filename, 'utf8').split('\n').slice(1, 5).join('\n')); process.exit(1); }
