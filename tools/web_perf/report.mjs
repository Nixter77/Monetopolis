/** Короткий Markdown baseline из JSON прогона матрицы. */

export const PROFILES = [
  { id: 'chromium-1280x720-dpr1', browser: 'chromium', viewport: { width: 1280, height: 720 }, dpr: 1, pass: 'fps' },
  { id: 'chromium-1280x720-dpr2', browser: 'chromium', viewport: { width: 1280, height: 720 }, dpr: 2, pass: 'fps' },
  { id: 'webkit-1280x720-dpr1', browser: 'webkit', viewport: { width: 1280, height: 720 }, dpr: 1, pass: 'fps' },
  { id: 'webkit-1280x720-dpr2', browser: 'webkit', viewport: { width: 1280, height: 720 }, dpr: 2, pass: 'fps' },
  { id: 'chromium-narrow-390x844-dpr2', browser: 'chromium', viewport: { width: 390, height: 844 }, dpr: 2, pass: 'fps' },
  { id: 'webkit-narrow-390x844-dpr2', browser: 'webkit', viewport: { width: 390, height: 844 }, dpr: 2, pass: 'fps' },
  { id: 'chromium-1920x1080-dpr2', browser: 'chromium', viewport: { width: 1920, height: 1080 }, dpr: 2, pass: 'fps' },
  { id: 'webkit-1920x1080-dpr2', browser: 'webkit', viewport: { width: 1920, height: 1080 }, dpr: 2, pass: 'fps' },
  { id: 'chromium-black-150', browser: 'chromium', viewport: { width: 1280, height: 720 }, dpr: 1, pass: 'black', delayMs: 150 },
  { id: 'webkit-black-150', browser: 'webkit', viewport: { width: 1280, height: 720 }, dpr: 1, pass: 'black', delayMs: 150 },
];

function n(v) {
  if (typeof v === 'boolean') return v ? 'да' : 'нет';
  if (v == null) return '—';
  if (typeof v === 'number' && !Number.isFinite(v)) return '—';
  return String(v);
}

function px(frame) {
  if (!frame || frame.drawingBufferWidth == null) return '—';
  return `${frame.drawingBufferWidth}×${frame.drawingBufferHeight}`;
}

function fpsCell(frame, swift) {
  if (!frame || frame.fps == null) return '—';
  const soft = swift ? ', software' : '';
  return `${frame.fps} / ${n(frame.p95)} мс, ${px(frame)}${soft}`;
}

function findRun(doc, id) {
  return (doc.runs || []).find((r) => r.id === id) || null;
}

function kindLine(kinds, key) {
  const k = kinds && kinds[key];
  if (!k) return '—';
  return `n=${k.count}, encoded ${k.encodedBodySize}, decoded ${k.decodedBodySize}`;
}

function errCount(run) {
  if (!run || !run.console) return '—';
  const e = (run.console.errors || []).length;
  const p = (run.console.pageerrors || []).length;
  const g = (run.console.webgl || []).length;
  return `${e} err / ${p} page / ${g} webgl`;
}

export function renderBaseline(doc) {
  const runs = doc.runs || [];
  const fps = runs.filter((r) => r.profile && r.profile.pass === 'fps' && !r.error);
  const swift = fps.filter((r) => r.gpu && r.gpu.swiftShader);
  const lines = [];
  lines.push(`# Baseline ${doc.id}`);
  lines.push('');
  lines.push(`SHA \`${doc.git}\`. Снято ${doc.measuredAt || '—'} на localhost \`site/\` с \`?nosw=1\`. Preview этого SHA не выкатывался.`);
  lines.push('');
  lines.push('Старый снимок `baselines/main-4ae5d85.*` — production `main`, не база V3.');
  lines.push('');
  lines.push('| | |');
  lines.push('| --- | --- |');
  lines.push(`| Машина | ${doc.machine?.cpu || '—'}; ${doc.machine?.platform || ''} ${doc.machine?.release || ''}; macOS ${doc.machine?.macos || '—'} |`);
  lines.push(`| Node | ${doc.node || '—'} |`);
  lines.push(`| Playwright | ${doc.playwright || '—'} |`);
  const browsers = doc.browsers || {};
  lines.push(`| Chromium | ${browsers.chromium || '—'} |`);
  lines.push(`| WebKit | ${browsers.webkit || '—'} |`);
  if (doc.site) {
    lines.push(`| wasm raw / gzip-9 | ${doc.site.wasmRaw} / ${doc.site.wasmGzip9} |`);
    lines.push(`| site/ raw | ${doc.site.rawBytes} байт, файлов ${doc.site.files} |`);
  }
  lines.push('');
  if (swift.length) {
    lines.push('Часть прогонов села на software/SwiftShader. Их FPS ниже не считать базой GPU.');
    lines.push('');
  } else if (fps.length) {
    lines.push('Рендерер software/SwiftShader в снятых прогонах не встретился. FPS ниже — headless на этой машине, не «ускорение».');
    lines.push('');
  }
  lines.push('## Профили');
  lines.push('');
  lines.push('| Профиль | DPR | cap | backing | playable, мс | титул fps / p95 | доска fps / p95 | рынок fps / p95 | input p95, мс | wasm | консоль |');
  lines.push('| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |');
  for (const r of runs) {
    if (r.profile && String(r.profile.pass || '').startsWith('black')) continue;
    const cap = r.cap || {};
    const swiftRun = !!(r.gpu && r.gpu.swiftShader);
    const id = r.id || `${r.profile?.browser} ${r.profile?.viewport?.width}x${r.profile?.viewport?.height} dpr${r.profile?.dpr}`;
    const input = r.inputToVisual && r.inputToVisual.p95 != null
      ? `${r.inputToVisual.p95}${r.inputToVisual.method === 'screenshot-poll' ? ' опрос' : ''}`
      : '—';
    lines.push(`| ${id}${r.error ? ' ОШИБКА' : ''} | ${n(cap.devicePixelRatio ?? r.profile?.dpr)} | ${cap.__rdgDprCap == null ? '—' : cap.__rdgDprCap} | ${px(r.titleFrame)} | ${n(r.playableMs)} | ${fpsCell(r.titleFrame, swiftRun)} | ${fpsCell(r.boardFrame, swiftRun)} | ${fpsCell(r.marketFrame, swiftRun)} | ${input} | ${n(r.wasmRequests)} | ${r.error ? r.error.split('\n')[0] : errCount(r)} |`);
  }
  lines.push('');
  lines.push('`fps` — 1000 / p50 интервала кадра за 5 с rAF. Колбэки одного vsync схлопнуты: на WebKit второй цикл rAF в `rdg_compat.js` иначе занижает интервал. `cap` — `window.__rdgDprCap` (потолок Apple WebKit; на Chromium пусто). Бюджет ~5 Мп = 5 000 000 пикселей backing.');
  lines.push('');
  lines.push('Input «опрос» — readPixels на headless WebKit пустой, цифра включает задержку скриншота шапки. Это не p95 жеста на реальном Safari. Рендерер WebKit в этом прогоне строка `Apple GPU`, не имя видеокарты Mac. Реальный Safari не гонялся.');
  const fallback = runs.filter((r) => (r.notes || []).some((note) => note.includes('кромка плашки')));
  if (fallback.length) {
    lines.push('');
    lines.push(`Кромка плашки не читается на: ${fallback.map((r) => r.id).join(', ')}. Клик центра через 0.8 с после скрытия лоадера, эти 0.8 с входят в playable только этих профилей.`);
  }
  lines.push('');
  lines.push('## Чёрные кадры, задержка 150 мс/запрос');
  lines.push('');
  lines.push('| Профиль | чёрных | скриншотов | wasm | playable, мс | консоль |');
  lines.push('| --- | --- | --- | --- | --- | --- |');
  for (const r of runs) {
    if (!r.profile || !String(r.profile.pass || '').startsWith('black')) continue;
    const b = r.blackFrames || {};
    lines.push(`| ${r.id || r.profile.browser}${r.error ? ' ОШИБКА' : ''} | ${n(b.black)} | ${n(b.samples)} | ${n(r.wasmRequests)} | ${n(r.playableMs)} | ${r.error ? r.error.split('\n')[0] : errCount(r)} |`);
  }
  lines.push('');
  lines.push('Чёрный кадр: ≥ 90% пикселей скриншота viewport с rgb < 8. Фон лоадера `#121826` не чёрный. Скриншоты compositor с шагом около 150 мс от перехода до рынка. rAF до старта wasm не патчится. FPS с этой задержкой в таблицу кадров не входит.');
  const multiWasm = runs.filter((r) => r.wasmRequests > 1 && !r.error);
  if (multiWasm.length) {
    lines.push('');
    lines.push(`Запросов \`.wasm\` больше одного в: ${multiWasm.map((r) => `${r.id} = ${r.wasmRequests}`).join('; ')}. На Chromium в этом снимке один запрос. В HTML уже есть preload \`rich-dad-game.wasm\`, загрузчик делает fetch с тем же URL. Headless WebKit их не склеивает. Игра этим прогоном не менялась.`);
  }
  lines.push('');
  const ref = findRun(doc, 'chromium-1280x720-dpr1');
  const c2 = findRun(doc, 'chromium-1280x720-dpr2');
  const w1 = findRun(doc, 'webkit-1280x720-dpr1');
  const w2 = findRun(doc, 'webkit-1280x720-dpr2');
  const largeW = findRun(doc, 'webkit-1920x1080-dpr2');
  const blackC = findRun(doc, 'chromium-black-150');
  const res = ref && ref.resources && ref.resources.kinds;
  lines.push('## Метрики §3 (что снял этот harness)');
  lines.push('');
  lines.push('| Метрика | Замер | Комментарий |');
  lines.push('| --- | --- | --- |');
  lines.push(`| tools/web_qa | не гонялся | контур потока 9, harness его не подменяет |`);
  lines.push(`| Чёрные кадры, 150 мс/запрос | Chromium ${n(blackC && blackC.blackFrames && blackC.blackFrames.black)} / ${n(blackC && blackC.blackFrames && blackC.blackFrames.samples)}; WebKit ${n(findRun(doc, 'webkit-black-150')?.blackFrames?.black)} / ${n(findRun(doc, 'webkit-black-150')?.blackFrames?.samples)} | цель 0 |`);
  lines.push(`| Запросы .wasm | ${n(ref && ref.wasmRequests)} (Chromium 1280×720 DPR 1) | цель 1; прочие профили в таблице выше |`);
  lines.push(`| До играбельного титула | ${n(ref && ref.playableMs)} мс | лоадер скрыт, canvas > 0, «Новая игра» |`);
  lines.push(`| Атласы boot, encoded / decoded | ${kindLine(res, 'atlasBoot')} | Resource Timing к концу сценария |`);
  lines.push(`| Атласы сцены, encoded / decoded | ${kindLine(res, 'atlasScene')} | после титула, не в критическом окне, если responseEnd позже playable |`);
  lines.push(`| Критический трансфер | ${n(ref && ref.transfer && ref.transfer.criticalCompressed)} | responseEnd ≤ playable |`);
  lines.push(`| wasm raw / gzip-9 | ${n(doc.site && doc.site.wasmRaw)} / ${n(doc.site && doc.site.wasmGzip9)} | файл site/, не пересобирался |`);
  lines.push(`| FPS Chromium 1280×720 DPR 1, титул | ${fpsCell(ref && ref.titleFrame, ref && ref.gpu && ref.gpu.swiftShader)} | цель p50 ≥ 55 на той же машине; p95 ≤ 20 мс — цель, не факт |`);
  lines.push(`| FPS Chromium 1280×720 DPR 2, титул | ${fpsCell(c2 && c2.titleFrame, c2 && c2.gpu && c2.gpu.swiftShader)} | backing как в ячейке; headless не выдавать за победу |`);
  lines.push(`| FPS WebKit 1280×720 DPR 1, титул | ${fpsCell(w1 && w1.titleFrame, w1 && w1.gpu && w1.gpu.swiftShader)} | |`);
  lines.push(`| FPS WebKit 1280×720 DPR 2, титул | ${fpsCell(w2 && w2.titleFrame, w2 && w2.gpu && w2.gpu.swiftShader)} | контракт 2560×1440, если cap не срезал |`);
  lines.push(`| Большое окно WebKit 1920×1080 DPR 2 | ${fpsCell(largeW && largeW.titleFrame, largeW && largeW.gpu && largeW.gpu.swiftShader)}; cap ${n(largeW && largeW.cap && largeW.cap.__rdgDprCap)}; px ${n(largeW && largeW.cap && largeW.cap.pixels)}; overBudget ${n(largeW && largeW.cap && largeW.cap.overBudget)} | бюджет ~5 Мп |`);
  lines.push(`| Input-to-visual p95, «Рынок»/назад | ${n(ref && ref.inputToVisual && ref.inputToVisual.p95)} мс | Chromium 1280×720 DPR 1; цель ≤ 50 мс |`);
  lines.push('| Время симуляции на клике | не измерялось | поток 5 |');
  lines.push('| Потеря WebGL-контекста | не устраивалась | в консоли ищется context lost / webgl |');
  lines.push('| Звук на реальном iOS | не измерялся | нет устройства в этом прогоне |');
  lines.push('');
  lines.push('Игнор консоли: favicon и известный headless WebKit `EncodingError` декода WAV (`known-headless-audio` в `notes`). Остальные error / pageerror попадают в JSON.');
  lines.push('');
  lines.push('## Допуск compare');
  lines.push('');
  lines.push('`node tools/web_perf/compare.mjs --base <этот json> --new <прогон> --fail-on-regression`. Пара с тем же ключом профиля (хост, браузер, viewport, dpr, сеть, shields, pass). Сравнение файла с собой должно дать код 0.');
  lines.push('');
  lines.push('- FPS p50 не хуже −2 на том же `drawingBuffer`; другой backing — пропуск, не регрессия.');
  lines.push('- p95 кадра не хуже +2 мс на том же backing.');
  lines.push('- playable не хуже +5%.');
  lines.push('- wasm raw и gzip не хуже +2%, если число есть с обеих сторон.');
  lines.push('- критический трансфер не хуже +5%.');
  lines.push('- чёрных кадров не больше, чем в базе.');
  lines.push('- запросов `.wasm` не больше max(1, база).');
  lines.push('- новых `console.errors` и `pageerrors` нет.');
  lines.push('');
  lines.push('`schemaVersion` документа: 2. Поля v1 (`playableMs`, кадры, `transfer.criticalCompressed`, `wasm`, `console`) на месте. Добавлены `boardFrame`, `wasmRequests`, `blackFrames`, `cap`, `gpu`, `resources`, `profile.pass`.');
  lines.push('');
  return `${lines.join('\n')}\n`;
}
