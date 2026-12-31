'use strict';
const body = document.getElementById('body'), nav = document.getElementById('nav');
let S, info, voices = null, models = null, ai = null;
function toast(t) { document.querySelector('.toast')?.remove(); const e = h('div.toast', { role: 'status' }, t); document.body.append(e); setTimeout(() => e.remove(), 5000); }
const get = p => p.split('.').reduce((o, k) => o[k], S);
async function put(path, val, redraw) {
  try { await vigil.set(path, val); } catch (e) { toast(e.message); }
  if (redraw) draw();
  // Режим движков меняется вместе с настройкой, а посреди перевода только после него.
  if (path.startsWith('voice.') && ai) fresh();
}
async function fresh() {
  ai = await vigil.call('ai.status');
  document.querySelector('.applied')?.replaceWith(applied() || '');
}
const opt = (label, hint, ctl, wide) => h(wide ? 'div.opt.wide' : 'label.opt', {}, h('span', {}, label, hint && h('small', {}, hint)), ctl);
const flip = (p, l, t) => opt(l, t, h('input', { type: 'checkbox', checked: get(p), onchange: e => put(p, e.target.checked) }));
const pick = (p, l, t, list, re) => opt(l, t, h('select', { onchange: e => put(p, e.target.value, re) }, list.map(([a, b]) => h('option', { value: a, selected: a === get(p) }, b))));
const text = (p, l, t, ph) => opt(l, t, h('input', { value: get(p), placeholder: ph || '', spellcheck: false, onchange: e => put(p, e.target.value.trim()) }));
const range = (p, l, t, min, max, step, show) => {
  const o = h('output.muted', {}, show(get(p)));
  return opt(l, t, h('span', {}, h('input', { type: 'range', min: String(min), max: String(max), step: String(step), value: String(get(p)), oninput: e => { o.textContent = show(+e.target.value); }, onchange: e => put(p, +e.target.value) }), o));
};
const btn = (t, f, cls = '') => h('button.btn' + cls, { type: 'button', onclick: f }, t);
const section = (id, title, ...k) => h('section', { id }, h('h2', {}, title), ...k);

function look() {
  const p = info.presets.find(x => x.id === S.theme.preset) || info.presets[0], keys = ['bg', 'surface', 'text', 'accent', 'glass'];
  const names = ['Фон', 'Панели', 'Текст', 'Акцент', 'Второй цвет'];
  const all = { search: 'Поиск', bookmarks: 'Закладки', patches: 'Патчи', news: 'Новости' }, on = S.theme.home_blocks;
  const move = (i, d) => { const a = [...on]; [a[i], a[i + d]] = [a[i + d], a[i]]; put('theme.home_blocks', a, true); };
  const file = h('input', { type: 'file', accept: 'image/png,image/jpeg,image/webp,image/gif', hidden: true, onchange: e => {
    const f = e.target.files[0]; if (!f) return;
    const r = new FileReader(); r.onload = () => vigil.call('background', { data: r.result }).then(() => toast('Фон установлен'), x => toast(x.message)); r.readAsDataURL(f); } });
  return section('look', 'Внешний вид',
    h('div.themes', { role: 'group', 'aria-label': 'Тема' }, info.presets.map(t => h('button.theme', { type: 'button', 'aria-pressed': String(t.id === p.id), onclick: async () => { try { await vigil.call('theme.pick', { value: t.id }); } catch (e) { toast(e.message); } draw(); } },
      h('i', { style: `--g:linear-gradient(${t.colors[0]} 34%,${t.colors[1]} 34% 58%,${t.colors[4]} 58% 72%,${t.colors[3]} 72%)` }), t.name))),
    h('h3', {}, 'Свои цвета'),
    h('div.swatches', {}, keys.map((k, i) => h('label', {}, h('input', { type: 'color', value: S.theme.colors[k] || p.colors[i], onchange: e => put('theme.colors', { ...S.theme.colors, [k]: e.target.value }) }), names[i]))),
    h('div.row', {}, btn('Вернуть цвета темы', () => put('theme.colors', {}, true))),
    pick('theme.heading_font', 'Шрифт заголовков', '', [['alegreya', 'Alegreya SC'], ['ruslan', 'Ruslan Display (вязь)'], ['cormorant', 'Cormorant Unicase'], ['oldstandard', 'Old Standard']]),
    range('theme.font_size', 'Размер текста', '', 13, 22, 1, x => x + ' px'),
    opt('Размер панелей', 'Вкладки, адресная строка и переводчик', h('select', { onchange: e => put('theme.scale', +e.target.value) }, [[0, 'По размеру экрана'], [80, '80%'], [90, '90%'], [100, '100%'], [115, '115%'], [130, '130%'], [150, '150%'], [175, '175%']].map(([a, b]) => h('option', { value: String(a), selected: a === S.theme.scale }, b)))),
    pick('theme.corners', 'Форма вкладок и окон', '', [['cut', 'Скошенные углы'], ['square', 'Прямые углы'], ['round', 'Скруглённые']]),
    pick('theme.tabs', 'Вкладки', '', [['top', 'Сверху'], ['bottom', 'Снизу'], ['left', 'Слева, столбцом']], true),
    S.theme.tabs !== 'left' && flip('theme.side', 'Боковая панель закрепов', 'Сайты и папки сбоку, когда вкладки сверху или снизу. Вкладку можно перетащить туда мышью'),
    S.theme.tabs !== 'left' && flip('theme.side_wide', 'Названия в боковой панели', 'Выключено: только значки'),
    flip('theme.compact', 'Компактный вид', 'Меньше отступов, ниже верхняя панель'),
    flip('theme.motion', 'Плавные переходы', 'Движение вкладок и панели, плавная прокрутка сайтов. Прокрутка меняется после перезапуска'),
    opt('Фоновая картинка', 'PNG, JPEG, WebP или GIF до 12 МБ', h('span', {}, file, btn('Выбрать', () => file.click()), ' ', btn('Убрать', () => vigil.call('background').then(() => toast('Фон убран')))), true),
    range('theme.background_dim', 'Затемнение картинки', '', 0, 95, 5, x => x + '%'),
    h('h3', {}, 'Блоки новой вкладки'),
    h('div.listed', {}, on.map((b, i) => h('div', {}, h('span', {}, all[b] || b), btn('Выше', () => move(i, -1)), btn('Ниже', () => move(i, 1)), btn('Скрыть', () => put('theme.home_blocks', on.filter(x => x !== b), true)))),
      Object.keys(all).filter(b => !on.includes(b)).map(b => h('div.muted', {}, h('span', {}, all[b]), btn('Показать', () => put('theme.home_blocks', [...on, b], true))))),
    opt('Свой CSS', 'Применяется к интерфейсу браузера, не к сайтам. Например: .brand{letter-spacing:.05em}', h('textarea', { rows: 5, spellcheck: false, value: S.theme.custom_css, onchange: e => put('theme.custom_css', e.target.value) }), true),
    h('div.row', {}, btn('Скопировать тему', () => navigator.clipboard.writeText(JSON.stringify(S.theme)).then(() => toast('Тема скопирована, её можно отправить другу'))),
      btn('Вставить тему', async () => { try { await vigil.set('theme', JSON.parse(await navigator.clipboard.readText())); await vigil.set('theme.preset', S.theme.preset); draw(); } catch { toast('В буфере обмена нет темы Vigil'); } }),
      btn('Сбросить всё', () => confirm('Вернуть стандартный вид? Ваши цвета и CSS удалятся.') && vigil.call('theme.reset').then(draw))));
}
const MODE = { eco: 'экономный', balanced: 'сбалансированный', fast: 'производительный' }, VOICES = { fast: 'быстрая', balanced: 'сбалансированная', best: 'лучшая' };
const sec = ms => ms < 1000 ? `${ms} мс` : (ms / 1000).toFixed(1).replace('.', LANG === 'ru' ? ',' : '.') + ' с';
/** Что применено на самом деле, а не что выбрано. */
let testing = '';
function applied() {
  if (!ai?.plan) return null;
  const p = ai.plan, r = ai.running, mt = r.mt, off = !p.gpu;
  const gpu = off ? 'на процессоре, видеокарта выключена вами' : r.refused ? `на процессоре. Видеокарта не подошла: ${r.refused}` : !mt ? 'на видеокарте, если она подойдёт: станет известно при первом переводе' : mt.gpu ? `на видеокарте ${mt.device}` : 'на процессоре: подходящей видеокарты движок не нашёл';
  const line = (a, b) => [h('span', {}, a), h('span.muted', {}, b)];
  const run = h('button.btn', { type: 'button', disabled: !!testing, onclick: async e => { e.target.disabled = true; testing = 'Подготовка…'; e.target.textContent = testing; await vigil.call('ai.bench').then(() => toast('Замер готов'), x => toast(x.message)); testing = ''; fresh(); }, id: 'bench' }, testing || 'Измерить скорость');
  return h('div.applied', {}, h('h3', {}, 'Сейчас применено'), h('div.parts', {},
    ...line('Режим', MODE[p.preset] + (ai.profile ? `, из профиля «${ai.profile}»` : '')),
    ...line('Потоков процессора', String(p.threads)), ...line('Фраз одновременно', String(p.parallel)),
    ...line('Модель речи', VOICES[p.quality] + (p.no_small ? ': быстрая для экономного режима не скачана, нажмите «Скачать модели»' : '')),
    ...line('Распознавание', r.stt?.gpu ? `на видеокарте ${r.stt.device}` : 'на процессоре'), ...line('Перевод', gpu)),
    ai.pending && h('p.note', {}, `Режим «${MODE[ai.wanted] || ''}» вступит в силу, когда остановится текущий перевод.`),
    h('div.row', {}, run, h('span.muted', {}, 'Займёт до нескольких минут. Включите перевод, и замер прервётся')),
    ai.bench?.length > 0 && h('table.bench', {}, h('tr', {}, ['Режим', 'Загрузка', 'Первая фраза', 'Речь', 'Перевод', 'Память'].map(t => h('th', {}, t))),
      ai.bench.map(b => h('tr', { title: `${new Date(b.time * 1000).toLocaleString(LANG)}, Vigil ${b.version}, ${b.cpu || 'процессор'}, потоков в системе ${b.cores}` }, [MODE[b.plan.preset] + (b.mt_device ? ', видеокарта' : ', процессор'), sec(b.stt.load + b.mt.load), sec(b.stt.first + b.mt.first), sec(b.stt.usual), sec(b.mt.usual), mb(b.stt.memory + b.mt.memory)].map(t => h('td', {}, t))))));
}
function voice() {
  const where = [['local', 'На этом компьютере'], ['cloud', 'В облаке']], v = S.voice, cloud = [v.stt, v.mt, v.tts].includes('cloud');
  const prog = h('progress', { hidden: true, id: 'bar' }), st = h('p.muted', { id: 'dl', role: 'status' });
  const need = ai && (!ai.stt || !ai.mt || ai.parts.some(p => p.health === 'broken'));
  const model = (p, l, f) => models ? pick(p, l, '', [['', 'Не выбрана'], ...models.filter(f).map(m => [m, m])]) : text(p, l, 'Название модели у вашего провайдера');
  const mine = (voices || []).filter(x => x.lang === v.target);
  const have = new Set((voices || []).map(x => x.lang));
  const gl = v.glossary, a = h('input', { placeholder: 'В оригинале' }), b = h('input', { placeholder: 'В переводе' });
  return section('voice', 'Переводчик',
    pick('voice.target', 'Переводить на', '', info.langs, true),
    pick('voice.stt', 'Распознавание речи', '', where, true), pick('voice.mt', 'Перевод текста', '', where, true),
    pick('voice.tts', 'Голос', 'На компьютере говорят голоса Windows', where, true),
    h('h3', {}, 'Модели на компьютере'),
    pick('voice.stt_quality', 'Точность распознавания', 'Чем точнее, тем больше нагрузка', [['fast', 'Быстрая, 60 МБ'], ['balanced', 'Сбалансированная, 190 МБ'], ['best', 'Лучшая, 574 МБ']], true),
    pick('voice.preset', 'Нагрузка', 'Экономный: меньше потоков, одна фраза за раз, маленькая модель речи; перевод медленнее и менее точен. Производительный: больше потоков процессора', [['eco', 'Экономный'], ['balanced', 'Сбалансированный'], ['fast', 'Производительный']], true),
    flip('voice.use_gpu', 'Использовать видеокарту для перевода', 'Выключите, если игре не хватает видеопамяти. Речь распознаёт процессор: скачиваемая сборка распознавателя видеокарту не умеет'),
    opt('Выгружать модели после простоя', 'Следующий перевод начнётся с загрузки модели', h('select', { onchange: e => put('voice.idle_minutes', +e.target.value) }, [[1, 'через минуту'], [3, 'через 3 минуты'], [10, 'через 10 минут'], [30, 'через 30 минут'], [0, 'не выгружать']].map(([a, b]) => h('option', { value: String(a), selected: a === S.voice.idle_minutes }, b)))),
    applied(),
    h('div.note', {}, h('p', {}, !ai ? 'Проверяю…' : ai.parts.some(p => p.health === 'broken') ? 'Часть файлов повреждена. Нажмите «Скачать модели»: исправное останется на месте.' : need ? 'Не хватает: ' + [!ai.stt && 'распознавания речи', !ai.mt && 'перевода'].filter(Boolean).join(' и ') + '.' : 'Модели установлены.'),
      ai && h('div.parts', {}, ai.parts.flatMap(p => [h('span', {}, p.name), h('span.muted', {}, { missing: 'нет', checked: 'проверено', manual: 'установлено вручную', broken: 'повреждено' }[p.health])])),
      need && !ai.mt && h('p.muted', {}, 'Скачается до 1,4 ГБ с сайтов GitHub и Hugging Face, нужен интернет. Без моделей работает только облачный перевод.'),
      need && h('div.row', {}, btn('Скачать модели', async e => {
        e.target.disabled = true; st.textContent = 'Ищу файлы…';
        try { ai = await vigil.call('ai.install'); toast('Модели установлены'); draw(); } catch (x) { st.textContent = x.message; e.target.disabled = false; prog.hidden = true; }
      }, '.main'), btn('Остановить загрузку', () => vigil.call('ai.cancel'))), prog, st),
    cloud && h('div', {}, h('h3', {}, 'Облако'),
      h('p.muted', {}, 'Подходит любой сервис с API в формате OpenAI, оплата по его тарифам. Перед первой отправкой Vigil покажет, какие данные и кому уйдут, и спросит согласие.'),
      v.cloud_consent.kinds.length > 0 && opt(`Согласие для ${v.cloud_consent.host}`, 'Отправляется: ' + v.cloud_consent.kinds.map(k => ({ audio: 'звук', text: 'текст для перевода', speech: 'текст для озвучки', patch: 'тексты патчей', chat: 'сообщения чата Twitch' })[k]).join(', '), btn('Отозвать', () => vigil.call('cloud.forget').then(draw))),
      flip('voice.cloud_shared_audio', 'Отправлять в облако звук всех вкладок', 'Нужно для перевода на слух через облако. Туда попадёт всё, что звучит в Vigil, и расшифровка. Выключено: перевод на слух работает только на этом компьютере'),
      text('voice.cloud_url', 'Адрес API', ''),
      opt('API-ключ', info.key_error ? info.key_error : info.has_key ? 'Ключ сохранён и зашифрован. Введите новый, чтобы заменить.' : 'Хранится зашифрованным на этом компьютере', h('input', { type: 'password', autocomplete: 'off', placeholder: info.has_key ? '••••••••' : 'Вставьте ключ', onchange: async e => { if (!e.target.value) return; try { await vigil.call('key.set', { value: e.target.value }); info.has_key = true; toast('Ключ сохранён'); draw(); } catch (x) { toast(x.message); } } })),
      h('div.row', {}, btn('Загрузить список моделей', async () => { try { models = await vigil.call('models'); toast(`Доступно моделей: ${models.length}`); draw(); } catch (x) { toast(x.message); } }), info.has_key && btn('Удалить ключ', async () => { await vigil.call('key.set', { value: '' }); info.has_key = false; draw(); })),
      v.stt === 'cloud' && model('voice.cloud_stt_model', 'Модель распознавания', m => /transcri|whisper|stt|speech|asr/i.test(m)),
      model('voice.cloud_mt_model', 'Языковая модель (перевод и разбор патчей)', m => !/transcri|whisper|tts|embed|image|audio|realtime|moderation/i.test(m)),
      v.tts === 'cloud' && model('voice.cloud_tts_model', 'Модель голоса', m => /tts|speech|voice/i.test(m)), v.tts === 'cloud' && text('voice.cloud_tts_voice', 'Имя голоса', '')),
    h('h3', {}, 'Голоса'),
    range('voice.duck', 'Приглушать оригинал под голосом', 'Пока звучит перевод, видео тише ещё во столько раз. 100% — не приглушать', 0, 1, .05, x => Math.round(x * 100) + '%'),
    mine.length > 0 && opt('Голос перевода', '', h('select', { onchange: e => put('voice.voices', { ...v.voices, [v.target]: e.target.value }) }, mine.map(x => h('option', { value: x.id, selected: v.voices[v.target] === x.id }, x.name)))),
    flip('voice.speakers', 'Разные голоса для разных людей', 'Vigil отличает говорящих по голосу. Чем больше голосов установлено в Windows для языка перевода, тем заметнее разница'),
    voices && h('p', {}, 'Голоса Windows есть для языков: ', info.langs.filter(l => have.has(l[0])).map(l => l[1]).join(', ') || 'нет ни одного', '.'),
    voices && have.size < 12 && h('p.muted', {}, 'Нет: ' + info.langs.filter(l => !have.has(l[0])).map(l => l[1]).join(', ') + '. Добавляются в Windows: Параметры → Время и язык → Речь → Добавить голоса.'),
    h('div.row', {}, btn('Проверить перевод и голос', async e => { e.target.disabled = true; try { const r = await vigil.call('voice.test'); toast(r.note ? 'Голос работает, а перевод нет: ' + r.note : r.text); } catch (x) { toast(x.message); } e.target.disabled = false; })),
    h('h3', {}, 'Свой словарь'), h('p.muted', {}, 'Как переводить термины вашей игры. Например: smoke, дым.'),
    h('div.listed', {}, gl.map((g, i) => h('div', {}, h('span', {}, `${g[0]}: ${g[1]}`), btn('Удалить', () => put('voice.glossary', gl.filter((_, j) => j !== i), true)))),
      h('div', {}, a, b, btn('Добавить', () => a.value.trim() && b.value.trim() && put('voice.glossary', [...gl, [a.value.trim(), b.value.trim()]], true)))));
}
function news() {
  const n = S.news, name = h('input', { placeholder: 'Название' }), url = h('input', { placeholder: 'https://…/rss' });
  return section('news', 'Новости и патчи',
    opt('Игры, патчи и интересы', 'За чем следить, что для вас важно и связь со Steam', h('a.btn', { href: '/games.html', style: 'text-decoration:none;text-align:center' }, 'Открыть')),
    flip('news.notify_patches', 'Сообщать о новых патчах', 'Каждый патч один раз. Проверка идёт каждые 20 минут, пока браузер открыт'),
    opt('Стримеры и скидки', 'Сообщать о начале эфира на Twitch и о снижении цены в Steam', h('a.btn', { href: '/alerts.html', style: 'text-decoration:none;text-align:center' }, 'Открыть')),
    h('h3', {}, 'Ленты новостей'),
    h('div.listed', {}, n.feeds.map((f, i) => h('div', {}, h('input', { type: 'checkbox', checked: f.on, 'aria-label': f.name, onchange: e => put('news.feeds', n.feeds.map((x, j) => j === i ? { ...x, on: e.target.checked } : x)) }), h('span', {}, f.name, ' ', h('small.muted', {}, f.url)), btn('Удалить', () => put('news.feeds', n.feeds.filter((_, j) => j !== i), true)))),
      h('div', {}, name, url, btn('Добавить', () => /^https?:\/\//.test(url.value) && name.value.trim() ? put('news.feeds', [...n.feeds, { name: name.value.trim(), url: url.value.trim(), on: true }], true) : toast('Нужны название и адрес ленты, начиная с https://')))));
}
const perf = () => section('perf', 'Производительность',
  flip('perf.adblock', 'Блокировать рекламу', 'Списки EasyList, EasyPrivacy и RU AdList, обновляются сами. Рекламу внутри роликов YouTube и стримов Twitch так убрать нельзя'),
  S.perf.adblock_off.length > 0 && opt('Реклама разрешена', 'Сайты, где вы отключили блокировку', h('div.listed', {}, S.perf.adblock_off.map(x => h('div', {}, h('span', {}, x), btn('Блокировать', () => put('perf.adblock_off', S.perf.adblock_off.filter(y => y !== x), true)))))),
  opt('Свои правила', 'В формате Adblock, по одному на строку. Например: ||site.com/banner^', h('textarea', { rows: 3, spellcheck: false, value: S.perf.filters, onchange: e => put('perf.filters', e.target.value) }), true),
  h('h3', {}, 'Память'),
  opt('Порог памяти', 'Когда браузер без моделей перевода занимает больше, засыпает та, которую дольше всех не открывали: по одной, не чаще раза в полминуты. Открытые за последние 5 минут не трогаются. Это не жёсткий предел: если усыплять нечего, браузер займёт и больше', h('select', { onchange: e => put('perf.memory_limit', +e.target.value) }, [[0, 'Не следить'], [1024, '1 ГБ'], [1536, '1,5 ГБ'], [2048, '2 ГБ'], [3072, '3 ГБ'], [4096, '4 ГБ'], [6144, '6 ГБ'], [8192, '8 ГБ']].map(([a, b]) => h('option', { value: String(a), selected: a === S.perf.memory_limit }, b)))),
  flip('perf.low_quality', 'Снижать качество видео в скрытых вкладках', 'YouTube и Twitch, через 20 секунд после ухода со вкладки. Экономит сеть и видеокарту, но при возврате видео может запнуться'),
  flip('perf.preload', 'Готовить соединение заранее', 'Когда курсор задержался на ссылке. Действует на новые вкладки'),
  flip('perf.instant_tab', 'Мгновенная новая вкладка', 'Держит одну страницу готовой, занимает немного памяти'),
  opt('Выгружать вкладки из памяти', 'Через минуту вкладка замирает со всем содержимым, а потом выгружается и загружается снова при открытии. Вкладки с видео, переводом, записью, загрузкой и начатой формой остаются', h('select', { onchange: e => put('perf.sleep_minutes', +e.target.value) }, [[5, 'через 5 минут'], [20, 'через 20 минут'], [60, 'через час'], [0, 'никогда']].map(([a, b]) => h('option', { value: String(a), selected: a === S.perf.sleep_minutes }, b)))),
  opt('Не усыплять сайты', 'По одному на строку, поддомены считаются тоже. Например: discord.com', h('textarea', { rows: 3, spellcheck: false, value: S.perf.never_sleep.join('\n'), onchange: e => put('perf.never_sleep', e.target.value.split('\n').map(x => x.trim().toLowerCase().replace(/^https?:\/\//, '').replace(/\/.*$/, '')).filter(Boolean)) }), true),
  pick('perf.tracking', 'Защита от слежки', 'Строгая блокирует больше трекеров, но может сломать отдельные сайты. Действует на новые вкладки', [['strict', 'Строгая'], ['balanced', 'Обычная'], ['off', 'Выключена']]),
  h('h3', {}, 'Игры'),
  opt('Игровые профили', 'Что делать с вкладками, фоновыми делами и переводом, пока вы играете', h('a.btn', { href: '/profiles.html', style: 'text-decoration:none;text-align:center' }, 'Открыть')));
const DOH = [['https://cloudflare-dns.com/dns-query', 'Cloudflare'], ['https://dns.google/dns-query', 'Google'], ['https://dns.quad9.net/dns-query', 'Quad9'], ['https://common.dot.dns.yandex.net/dns-query', 'Яндекс']];
function privacy() {
  const g = S.general, own = !DOH.some(d => d[0] === g.doh.url), sites = Object.entries(g.sites), box = (k, l, t) => flip('general.wipe.' + k, l, t);
  return [h('h3', {}, 'Разрешения сайтов'),
    sites.length ? h('div.listed', {}, sites.map(([site, r]) => h('div', {}, h('span', {}, h('b', { 'data-raw': '' }, site.replace(/^https:\/\//, '')), h('small.muted', { style: 'display:block' }, Object.entries(r).map(([k, v]) => `${PERMS[k]?.[0] || k}: ${v ? 'разрешено' : 'запрещено'}`).join(', '))),
      btn('Забыть', async () => { await vigil.call('site.forget', { value: site }).catch(e => toast(e.message)); draw(); })))) : h('p.muted', {}, 'Здесь появятся сайты, которым вы разрешили или запретили камеру, микрофон, местоположение и прочее.'),
    h('h3', {}, 'Шифрование адресов сайтов'),
    opt('Зашифрованный DNS', 'Провайдер не увидит, какие адреса вы запрашиваете у DNS. Подействует после перезапуска Vigil', h('select', { onchange: e => put('general.doh.mode', e.target.value, true) }, [['off', 'Выключен, как в Windows'], ['automatic', 'Если сервер отвечает'], ['secure', 'Только зашифрованный']].map(([a, b]) => h('option', { value: a, selected: a === g.doh.mode }, b)))),
    g.doh.mode !== 'off' && opt('Сервер', g.doh.mode === 'secure' ? 'Если сервер недоступен, сайты не откроются' : '', h('select', { onchange: e => e.target.value ? put('general.doh.url', e.target.value, true) : put('general.doh.url', 'https://dns.example/dns-query', true) }, [...DOH, ['', 'Свой']].map(([a, b]) => h('option', { value: a, selected: own ? !a : a === g.doh.url }, b)))),
    g.doh.mode !== 'off' && own && text('general.doh.url', 'Адрес сервера', 'Начинается с https://'),
    h('h3', {}, 'Стирать при каждом закрытии'),
    box('history', 'Историю и список загрузок', 'Открытые вкладки сохранятся, если включено их восстановление'), box('cookies', 'Файлы cookie и данные сайтов', 'Каждый раз придётся входить в аккаунты заново'), box('cache', 'Кэш', 'Сайты будут открываться медленнее'),
  ];
}
const general = () => section('general', 'Общее',
  opt('Язык интерфейса', '', h('select', { onchange: e => put('general.lang', e.target.value) }, [['auto', 'Как в Windows'], ['ru', 'Русский'], ['en', 'English']].map(([a, b]) => h('option', { value: a, selected: a === S.general.lang }, b)))),
  flip('general.tray', 'Прятать в трей вместо закрытия', 'Крестик убирает окно, а Vigil продолжает сообщать о патчах, скидках и эфирах. Закрыть совсем: меню или правая кнопка по значку'),
  pick('general.search', 'Поиск', '', [['google', 'Google'], ['yandex', 'Яндекс'], ['duckduckgo', 'DuckDuckGo'], ['bing', 'Bing']]),
  flip('general.restore', 'Открывать вкладки прошлого раза', ''),
  opt('Перенос из другого браузера', 'Закладки и история из Firefox, Chrome, Edge, Яндекса, Opera', h('a.btn', { href: '/import.html', style: 'text-decoration:none;text-align:center' }, 'Перенести')),
  opt('Основной браузер', 'Windows откроет свои настройки, где нужно выбрать Vigil', btn('Сделать основным', () => vigil.call('default.browser').catch(e => toast(e.message)))),
  h('p.muted', { style: 'margin-top:1rem' }, `Vigil ${info.version}. Данные браузера: ${info.folder}`),
  info.engine && h('p.muted', {}, `Движок WebView2 Runtime ${info.engine}, обновляется вместе с Windows.` + (info.loader ? ` WebView2Loader.dll ${info.loader}.` : '')),
  h('p.muted', {}, 'Vigil сам не обновляется: новую версию распакуйте поверх старой, данные останутся.'),
  opt('Журнал ошибок', 'Файл на этом компьютере. Никуда не отправляется, адресов сайтов в нём нет', btn('Показать файл', () => vigil.call('log.open').catch(e => toast(e.message)))),
  opt('Расширения', 'Установка, разрешения и удаление', h('a.btn', { href: '/extensions.html', style: 'text-decoration:none;text-align:center' }, 'Открыть')));
// ---------- синхронизация ----------
let Y = null, plan = null, slip = '', wait = false;
// Ошибка не должна заставлять набирать всё заново. Пароль сюда не попадает.
const typed = { service: '', login: '' };
const cap = t => t && t[0].toUpperCase() + t.slice(1);
const many = (n, a, b, c) => { const x = n % 100, y = n % 10; return `${n.toLocaleString(LANG)} ${x > 10 && x < 20 ? c : y === 1 ? a : y > 1 && y < 5 ? b : c}`; };
const marks = n => many(n, 'закладка', 'закладки', 'закладок');
async function act(cmd, a, after) {
  wait = true; slip = ''; resync();
  try { await vigil.call(cmd, a); wait = false; await after?.(); } catch (e) { slip = e.message; }
  wait = false; Y = await vigil.call('sync'); resync();
}
async function look2() {
  Y = await vigil.call('sync'); plan = null;
  if (Y.stage === 'review') plan = await vigil.call('sync.look');
}
function merging() {
  if (!plan) return h('div', {}, h('p', { role: 'status' }, slip ? 'Не удалось сравнить данные.' : 'Сравниваю данные на компьютере и в аккаунте…'), slip && btn('Повторить', () => act('sync', {}, look2)));
  const p = plan;
  return h('div.verdict', { role: 'dialog', 'aria-label': 'Объединение данных' }, h('h3', {}, 'Что произойдёт при объединении'),
    p.other && h('p', {}, h('b.bad', {}, 'Это другой аккаунт. '), 'Раньше этот компьютер был подключён к другому. Закладки, которые остались от него, тоже уйдут в новый.'),
    h('ul', {}, Y.marks && [h('li', {}, `На этом компьютере: ${marks(p.here)}, в аккаунте: ${marks(p.server)}. Общих: ${p.same}`), h('li', {}, p.send ? `Уйдёт в аккаунт: ${marks(p.send)}` : 'Новых закладок для аккаунта нет'),
      p.drop > 0 && h('li', {}, `Удалится здесь: ${marks(p.drop)}. Их уже удалили на другом устройстве`), h('li', {}, `Станет: ${marks(p.after)}`)],
      Y.prefs && h('li', {}, p.prefs.length ? `Настройки возьмутся из аккаунта: ${p.prefs.join(', ')}` : p.prefs_send ? 'Настройки этого компьютера уйдут в аккаунт' : 'Настройки уже совпадают')),
    h('p.muted', {}, 'Пока вы не согласились, с компьютера ничего не отправлено.'),
    h('div.row', {}, btn('Объединить', () => act('sync.merge'), '.main'), btn('Отмена и выход', () => act('sync.off')), h('span')));
}
function status() {
  if (Y.stage === 'expired') return ['Нужно войти снова', true];
  if (Y.busy) return ['Идёт обмен…'];
  if (Y.error) return [`${cap(Y.error)}. ${Y.waiting ? 'Изменения сохранены здесь и уйдут, когда связь появится' : 'Vigil попробует ещё раз сам'}`, true];
  return [Y.waiting ? 'Есть изменения, скоро отправлю' : 'Всё отправлено и получено'];
}
function enter() {
  const login = h('input', { value: typed.login || Y.login, oninput: e => { typed.login = e.target.value; }, autocomplete: 'off', spellcheck: false, 'aria-label': 'Логин' }), pass = h('input', { type: 'password', autocomplete: 'off', 'aria-label': 'Пароль' });
  return h('form', { onsubmit: e => { e.preventDefault(); const a = { login: login.value.trim(), password: pass.value }; pass.value = ''; act('sync.login', a, look2); } },
    opt('Логин', '', login), opt('Пароль', 'Нигде не сохраняется', pass), h('div.row', {}, h('button.btn.main', { type: 'submit', disabled: wait }, 'Войти'), Y.stage === 'off' && btn('Другой сервис', () => act('sync.service', { value: '' })), Y.stage === 'expired' && btn('Отключить', () => act('sync.off')), h('span')));
}
function syncing() {
  const kinds = Y && [opt('Закладки', 'Папки, порядок, названия, адреса и удаления', h('input', { type: 'checkbox', checked: Y.marks, disabled: wait, onchange: e => act('sync.kind', { value: 'marks', on: e.target.checked }, look2) })),
    opt('Настройки', 'Только эти: ' + Y.names.join(', '), h('input', { type: 'checkbox', checked: Y.prefs, disabled: wait, onchange: e => act('sync.kind', { value: 'prefs', on: e.target.checked }, look2) }))];
  const bad = slip && h('p.bad', { role: 'alert' }, cap(slip));
  if (!Y) return section('sync', 'Синхронизация');
  if (!Y.service) {
    const u = h('input', { value: typed.service, oninput: e => { typed.service = e.target.value; }, placeholder: 'https://', spellcheck: false, 'aria-label': 'Адрес сервиса' });
    return section('sync', 'Синхронизация', h('p', {}, 'Недоступна: сервис не настроен. У Vigil нет общего сервера, поэтому нужен адрес своего или того, которому вы доверяете. Как его запустить, описано в README.'),
      h('form', { onsubmit: e => { e.preventDefault(); if (u.value.trim()) act('sync.service', { value: u.value }); } }, opt('Адрес сервиса', 'Сервис увидит ваши закладки', u), bad, h('div.row', {}, h('button.btn', { type: 'submit', disabled: wait }, wait ? 'Проверяю…' : 'Проверить и сохранить'), h('span'))));
  }
  const at = h('p.muted', {}, `Сервис: ${Y.service}`);
  if (Y.stage === 'off') return section('sync', 'Синхронизация', h('p', {}, 'Выключена. После входа вы сначала увидите, что объединится.'), at, ...kinds, enter(), bad);
  const [text, wrong] = status();
  return section('sync', 'Синхронизация', opt('Аккаунт', `${Y.login}, ${Y.service}`, btn('Выйти', () => { if (confirm('Выйти из аккаунта? Закладки и настройки останутся на этом компьютере, обмен прекратится.')) act('sync.off'); })), ...kinds,
    Y.stage === 'review' ? merging() : opt('Состояние', h('span', { role: 'status', class: wrong ? 'bad' : '' }, text), Y.stage === 'on' ? btn('Обменяться сейчас', () => act('sync.now')) : h('span')),
    Y.stage === 'expired' && enter(), bad,
    h('p.muted', {}, Y.ok_at ? `Последний успешный обмен: ${new Date(Y.ok_at * 1000).toLocaleString(LANG, { day: 'numeric', month: 'long', hour: '2-digit', minute: '2-digit' })}` : 'Успешных обменов ещё не было'),
    Y.notes.length > 0 && h('details', {}, h('summary', {}, 'Последние расхождения'), h('ul', {}, Y.notes.map(n => h('li', {}, n)))));
}
function resync() { const e = document.getElementById('sync'); if (e && !e.contains(document.activeElement?.closest('form'))) e.replaceWith(syncing()); else if (e && !wait) e.replaceWith(syncing()); }
vigil.listen('sync', s => { const was = Y?.stage; Y = s; if (s.stage === 'review' && was !== 'review' && !wait) return void act('sync', {}, look2); if (!wait && !document.getElementById('sync')?.contains(document.activeElement?.closest('form'))) resync(); });
const wipe = { history: true, cookies: false, cache: true, passwords: false };
const data = () => section('data', 'Личные данные',
  flip('general.passwords', 'Предлагать сохранять пароли', 'Пароли и адреса хранит движок Windows, зашифрованными на этом компьютере'),
  opt('Данные из другого браузера', 'Закладки, история и поисковик. Можно и файлом HTML', h('a.btn', { href: '/import.html', style: 'text-decoration:none;text-align:center' }, 'Перенести')),
  ...privacy().flat().filter(Boolean),
  h('h3', {}, 'Удалить данные браузера'),
  ...[['history', 'История посещений и список загрузок', 'Скачанные файлы останутся'], ['cookies', 'Файлы cookie и данные сайтов', 'Вы выйдете из аккаунтов на сайтах'], ['cache', 'Кэш', 'Сайты в первый раз откроются медленнее'], ['passwords', 'Сохранённые пароли и адреса', '']]
    .map(([k, l, t]) => opt(l, t, h('input', { type: 'checkbox', checked: wipe[k], onchange: e => { wipe[k] = e.target.checked; } }))),
  h('div.row', {}, btn('Удалить отмеченное', () => {
    if (!Object.values(wipe).some(Boolean)) return toast('Отметьте, что удалить');
    if (confirm('Удалить отмеченные данные? Вернуть их нельзя.')) vigil.call('data.clear', wipe).then(() => toast('Данные удалены'), e => toast(e.message));
  }), h('a', { href: '/history.html' }, 'Открыть историю')));
// ---------- оверлей ----------
let G = null, keyNote = '';
function combo(e) {
  if (['Control', 'Shift', 'Alt', 'Meta'].includes(e.key)) return '';
  const n = e.code.match(/^(?:Key|Digit)(.)$/)?.[1] || e.code.match(/^F\d+$/)?.[0] || e.code.match(/^Numpad(\d)$/)?.[0].replace('Numpad', 'Num') || (['Space', 'PageUp', 'PageDown', 'Home', 'End', 'Insert', 'Pause', 'ScrollLock'].includes(e.code) ? e.code : '');
  return n && [e.ctrlKey && 'Ctrl', e.shiftKey && 'Shift', e.altKey && 'Alt', n].filter(Boolean).join('+');
}
function staging() {
  if (!G) return section('stage', 'Оверлей и второй монитор');
  const keys = [...G.keys], save = () => vigil.call('stage.keys', { show: keys[0], touch: keys[1] }).then(() => { keyNote = ''; }, e => { keyNote = e.message; }).then(async () => { G = await vigil.call('stage'); restage(); });
  const field = (i, name, hint) => opt(name, G.bad[i] ? h('span.bad', { role: 'alert' }, G.bad[i]) : hint, h('div.pathrow', {}, h('input', { value: keys[i], readOnly: true, placeholder: 'Нажмите сочетание', 'aria-label': name, onkeydown: e => { if (e.key === 'Tab') return; e.preventDefault(); e.stopPropagation(); const c = combo(e); if (c) { keys[i] = c; e.target.value = c; save(); } } }), btn('Убрать', () => { keys[i] = ''; save(); })));
  return section('stage', 'Оверлей и второй монитор',
    h('p.muted', {}, 'Оверлей показывает стрим, чат или гайд поверх игры в окне или без рамки. В эксклюзивном полноэкранном режиме Windows может его не показать: тогда выручит окно второго монитора.'),
    field(0, 'Показать или скрыть оверлей', 'Действует во всей Windows, пока Vigil запущен'), field(1, 'Просмотр или управление', 'Действует, пока оверлей на экране. В просмотре мышь проходит к игре'),
    keyNote && h('p.bad', { role: 'alert' }, cap(keyNote)),
    h('div.row', {}, btn('Открыть оверлей', () => vigil.call('stage.show', { on: true })), btn('Открыть второй монитор', () => vigil.call('stage.open')), h('span')),
    h('p.muted', {}, 'Чтобы оверлей появлялся вместе с игрой, включите это в её игровом профиле.'));
}
const restage = () => document.getElementById('stage')?.replaceWith(staging());
function draw() {
  const y = scrollY;
  nav.replaceChildren(...[['look', 'Внешний вид'], ['voice', 'Переводчик'], ['news', 'Новости и патчи'], ['perf', 'Производительность'], ...(OVERLAY ? [['stage', 'Оверлей']] : []), ['sync', 'Синхронизация'], ['data', 'Личные данные'], ['general', 'Общее']].map(([i, t]) => h('a', { href: '#' + i }, t)));
  body.replaceChildren(...[look(), voice(), news(), perf(), OVERLAY && staging(), syncing(), data(), general()].filter(Boolean));
  scrollTo({ top: y, behavior: 'instant' });
}
vigil.listen('settings', s => { S = s; });
// Профиль включился или перевод остановился: меняется и то, что применено.
vigil.listen('profiles', () => ai && fresh());
vigil.listen('progress', p => {
  if (p.bench) { testing = p.bench; const b = document.getElementById('bench'); if (b) b.textContent = p.bench; return; }
  const b = document.getElementById('bar'), t = document.getElementById('dl');
  if (!b) return;
  b.hidden = false; b.max = p.total || 1; b.value = p.done;
  t.textContent = `${p.label}: ${(p.done / 1e6).toFixed(0)} из ${(p.total / 1e6).toFixed(0)} МБ`;
});
// Плавная прокрутка оборвалась бы, как только раздел перерисуется.
const jump = () => { if (location.hash) document.querySelector(location.hash)?.scrollIntoView({ behavior: 'instant' }); };
(async () => {
  info = await vigil.call('settings'); S = info.settings;
  draw();
  jump();
  vigil.painted();
  vigil.call('stage').then(d => { G = d; restage(); jump(); });
  look2().catch(e => { slip = e.message; }).then(() => { resync(); jump(); });
  [ai, voices] = await Promise.all([vigil.call('ai.status'), vigil.call('voices')]);
  draw();
  jump();
})();
