/**
 * Сравнение прогонов harness с допусками §3 ТЗ.
 * Шум ±1 кадр (n, max, avg) не валит прогон: эти поля информационные.
 *
 *   node tools/web_perf/compare.mjs --base a.json --new b.json --fail-on-regression
 */
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

export const TOLERANCES = {
  /** FPS p50 не хуже чем −2 на том же backing. */
  fpsP50Drop: 2,
  /** p95 кадра не хуже чем +2 мс на том же backing. */
  frameP95AddMs: 2,
  /** playable не хуже чем +5%. */
  playableRatio: 0.05,
  /** wasm raw/gzip не хуже чем +2%, только если поле есть с обеих сторон. */
  wasmRatio: 0.02,
  /** критический трансфер не хуже чем +5%. */
  transferRatio: 0.05,
};

export function asRuns(doc) {
  if (Array.isArray(doc)) return doc;
  if (doc && Array.isArray(doc.runs)) return doc.runs;
  if (doc && doc.profile && (doc.schemaVersion != null || doc.playableMs != null || doc.url)) return [doc];
  throw new Error('ожидался прогон, массив прогонов или { runs: [...] }');
}

export function profileKey(run) {
  let bucket = 'unknown';
  try {
    const u = new URL(run.url);
    const local = u.hostname === '127.0.0.1' || u.hostname === 'localhost';
    bucket = local ? 'local' : u.host;
  } catch {
    bucket = String(run.url || 'unknown');
  }
  const p = run.profile || {};
  const vp = p.viewport && p.viewport.width ? `${p.viewport.width}x${p.viewport.height}` : '1280x720';
  const shields = p.shieldsSim ?? p.shields ?? 'off';
  const pass = p.pass || 'fps';
  return [bucket, p.browser || '?', vp, String(p.dpr ?? '?'), p.network || '?', shields, pass].join('|');
}

function relWorse(base, next, ratio) {
  if (base == null || next == null) return null;
  if (!Number.isFinite(base) || !Number.isFinite(next) || !(base > 0)) return null;
  return (next - base) / base > ratio;
}

function num(v) {
  return v != null && Number.isFinite(v) ? v : null;
}

function backingKey(frame) {
  if (!frame) return null;
  const w = frame.drawingBufferWidth;
  const h = frame.drawingBufferHeight;
  if (w == null || h == null) return null;
  return `${w}x${h}`;
}

function frameRegressions(baseFrame, nextFrame, label) {
  const regressions = [];
  const skipped = [];
  if (!baseFrame || !nextFrame) return { regressions, skipped };
  const bKey = backingKey(baseFrame);
  const nKey = backingKey(nextFrame);
  if (bKey && nKey && bKey !== nKey) {
    skipped.push({
      metric: `${label}.backing`,
      detail: `разный backing ${bKey} → ${nKey}: FPS и p95 не сравниваются`,
    });
    return { regressions, skipped };
  }
  const fpsB = num(baseFrame.fps);
  const fpsN = num(nextFrame.fps);
  if (fpsB != null && fpsN != null) {
    const drop = fpsB - fpsN;
    if (drop > TOLERANCES.fpsP50Drop) {
      regressions.push({
        metric: `${label}.fps`,
        base: fpsB,
        next: fpsN,
        detail: `FPS p50 ${fpsB} → ${fpsN} (просадка ${drop.toFixed(2)}, допуск −${TOLERANCES.fpsP50Drop}, backing ${bKey || 'не задан'})`,
      });
    }
  }
  const pB = num(baseFrame.p95);
  const pN = num(nextFrame.p95);
  if (pB != null && pN != null) {
    const add = pN - pB;
    if (add > TOLERANCES.frameP95AddMs) {
      regressions.push({
        metric: `${label}.p95`,
        base: pB,
        next: pN,
        detail: `p95 кадра ${pB} → ${pN} мс (+${add.toFixed(2)}, допуск +${TOLERANCES.frameP95AddMs} мс)`,
      });
    }
  }
  return { regressions, skipped };
}

function normMsg(s) {
  return String(s ?? '').replace(/\s+/g, ' ').trim();
}

function wasmField(run, name) {
  if (!run) return null;
  if (run.wasm && run.wasm[name] != null) return num(run.wasm[name]);
  if (run.transfer && run.transfer.wasm && run.transfer.wasm[name] != null) return num(run.transfer.wasm[name]);
  return null;
}

/**
 * Пара прогонов одного профиля.
 * Регрессии — только допуски §3. n/max/avg кадра не сравниваются (±1 кадр).
 */
export function judgePair(base, next) {
  const regressions = [];
  const skipped = [];
  const playB = num(base.playableMs);
  const playN = num(next.playableMs);
  if (playB != null && playN != null && relWorse(playB, playN, TOLERANCES.playableRatio)) {
    const pct = ((playN - playB) / playB) * 100;
    regressions.push({
      metric: 'playableMs',
      base: playB,
      next: playN,
      detail: `playable ${playB} → ${playN} мс (+${pct.toFixed(1)}%, допуск +${TOLERANCES.playableRatio * 100}%)`,
    });
  }
  for (const [frame, label] of [
    [base.titleFrame, 'titleFrame'],
    [base.boardFrame, 'boardFrame'],
    [base.marketFrame, 'marketFrame'],
  ]) {
    const nextFrame = label === 'titleFrame' ? next.titleFrame : label === 'boardFrame' ? next.boardFrame : next.marketFrame;
    const judged = frameRegressions(frame, nextFrame, label);
    regressions.push(...judged.regressions);
    skipped.push(...judged.skipped);
  }

  for (const field of ['raw', 'gzip']) {
    const b = wasmField(base, field);
    const n = wasmField(next, field);
    if (b == null || n == null) continue;
    if (relWorse(b, n, TOLERANCES.wasmRatio)) {
      const pct = ((n - b) / b) * 100;
      regressions.push({
        metric: `wasm.${field}`,
        base: b,
        next: n,
        detail: `wasm ${field} ${b} → ${n} (+${pct.toFixed(2)}%, допуск +${TOLERANCES.wasmRatio * 100}%)`,
      });
    }
  }

  const tB = num(base.transfer && base.transfer.criticalCompressed);
  const tN = num(next.transfer && next.transfer.criticalCompressed);
  if (tB != null && tN != null && relWorse(tB, tN, TOLERANCES.transferRatio)) {
    const pct = ((tN - tB) / tB) * 100;
    regressions.push({
      metric: 'transfer.criticalCompressed',
      base: tB,
      next: tN,
      detail: `критический трансфер ${tB} → ${tN} (+${pct.toFixed(1)}%, допуск +${TOLERANCES.transferRatio * 100}%)`,
    });
  }

  const seenErr = new Set((base.console?.errors || []).map(normMsg).filter(Boolean));
  const seenPage = new Set((base.console?.pageerrors || []).map(normMsg).filter(Boolean));
  for (const e of next.console?.errors || []) {
    const n = normMsg(e);
    if (n && !seenErr.has(n)) {
      regressions.push({ metric: 'console.errors', base: null, next: n, detail: `новая ошибка консоли: ${n}` });
    }
  }
  for (const e of next.console?.pageerrors || []) {
    const n = normMsg(e);
    if (n && !seenPage.has(n)) {
      regressions.push({ metric: 'console.pageerrors', base: null, next: n, detail: `новый pageerror: ${n}` });
    }
  }

  const reqB = num(base.wasmRequests);
  const reqN = num(next.wasmRequests);
  if (reqN != null) {
    const cap = Math.max(1, reqB == null ? 1 : reqB);
    if (reqN > cap) {
      regressions.push({
        metric: 'wasmRequests',
        base: reqB,
        next: reqN,
        detail: `запросов .wasm ${reqB ?? 'нет'} → ${reqN} (допуск не больше ${cap})`,
      });
    }
  }

  const blackB = base.blackFrames ? num(base.blackFrames.black) : null;
  const blackN = next.blackFrames ? num(next.blackFrames.black) : null;
  if (blackB != null && blackN != null && blackN > blackB) {
    regressions.push({
      metric: 'blackFrames.black',
      base: blackB,
      next: blackN,
      detail: `чёрных кадров ${blackB} → ${blackN} (допуск: не больше базы)`,
    });
  }

  return { regressions, skipped };
}

export function compareDocuments(baseDoc, nextDoc) {
  const baseRuns = asRuns(baseDoc);
  const nextRuns = asRuns(nextDoc);
  const baseMap = new Map();
  for (const r of baseRuns) baseMap.set(profileKey(r), r);
  const pairs = [];
  const unpaired = [];
  for (const n of nextRuns) {
    const key = profileKey(n);
    const b = baseMap.get(key);
    if (!b) {
      unpaired.push(key);
      continue;
    }
    const judged = judgePair(b, n);
    pairs.push({
      key,
      ok: judged.regressions.length === 0,
      regressions: judged.regressions,
      skipped: judged.skipped || [],
    });
  }
  const regressions = pairs.flatMap((p) => p.regressions.map((r) => ({ key: p.key, ...r })));
  const skipped = pairs.flatMap((p) => (p.skipped || []).map((r) => ({ key: p.key, ...r })));
  return { ok: regressions.length === 0, regressions, pairs, unpaired, skipped };
}

export function formatCompare(result) {
  const lines = [];
  if (result.ok) lines.push('Регрессий нет.');
  else lines.push(`Регрессии: ${result.regressions.length}.`);
  for (const r of result.regressions) lines.push(`- [${r.key}] ${r.detail}`);
  if (result.skipped && result.skipped.length) {
    lines.push('Пропуск (не регрессия):');
    for (const s of result.skipped) lines.push(`- [${s.key}] ${s.detail}`);
  }
  if (result.unpaired.length) {
    lines.push('Нет пары в базе (не регрессия):');
    for (const k of result.unpaired) lines.push(`- ${k}`);
  }
  for (const p of result.pairs) {
    if (p.ok) lines.push(`ok ${p.key}`);
  }
  return lines.join('\n');
}

function readJson(file) {
  return JSON.parse(fs.readFileSync(file, 'utf8'));
}

function isDirect() {
  const entry = process.argv[1] ? path.resolve(process.argv[1]) : '';
  const self = path.resolve(fileURLToPath(import.meta.url));
  return entry === self;
}

export async function main(argv = process.argv) {
  const args = { fail: false };
  for (let i = 2; i < argv.length; i++) {
    const a = argv[i];
    if (a === '--base') args.base = argv[++i];
    else if (a === '--new') args.next = argv[++i];
    else if (a === '--fail-on-regression') args.fail = true;
    else if (a === '--help' || a === '-h') args.help = true;
    else throw new Error(`неизвестный аргумент ${a}`);
  }
  if (args.help || !args.base || !args.next) {
    process.stderr.write('usage: node tools/web_perf/compare.mjs --base file --new file [--fail-on-regression]\n');
    return args.help ? 0 : 2;
  }
  const result = compareDocuments(readJson(args.base), readJson(args.next));
  process.stdout.write(`${formatCompare(result)}\n`);
  if (args.fail && !result.ok) return 1;
  return 0;
}

if (isDirect()) {
  main().then((code) => process.exit(code)).catch((err) => {
    process.stderr.write(`${err.message || err}\n`);
    process.exit(2);
  });
}
