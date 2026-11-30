import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { compareDocuments, judgePair } from './compare.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));

function run(over = {}) {
  const base = {
    schemaVersion: 1,
    url: 'http://127.0.0.1:8765/?nosw=1',
    profile: {
      browser: 'chromium',
      viewport: { width: 1280, height: 720 },
      dpr: 1,
      network: 'online',
      shieldsSim: 'off',
    },
    playableMs: 1000,
    canvasMs: 400,
    transfer: { criticalCompressed: 1_000_000, note: '' },
    wasm: { raw: 1_212_606, gzip: 443_115 },
    titleFrame: { n: 300, avg: 16.7, p50: 16.7, p95: 18, max: 20, fps: 60 },
    marketFrame: { n: 300, avg: 16.8, p50: 16.8, p95: 19, max: 22, fps: 59.5 },
    inputToVisual: { n: 15, p50: 30, p95: 40, max: 50 },
    drawCalls: { titlePerFrame: 100, marketPerFrame: 140 },
    console: { errors: [], warnings: [], pageerrors: [], failed: [] },
    notes: [],
  };
  return {
    ...base,
    ...over,
    profile: { ...base.profile, ...(over.profile || {}) },
    transfer: { ...base.transfer, ...(over.transfer || {}) },
    wasm: over.wasm === undefined ? base.wasm : { ...base.wasm, ...over.wasm },
    titleFrame: over.titleFrame === undefined ? base.titleFrame : { ...base.titleFrame, ...(over.titleFrame || {}) },
    marketFrame: over.marketFrame === undefined ? base.marketFrame : { ...base.marketFrame, ...(over.marketFrame || {}) },
    console: { ...base.console, ...(over.console || {}) },
  };
}

test('искусственная пауза playable +50% — регрессия', () => {
  const result = judgePair(run(), run({ playableMs: 1500 }));
  assert.equal(result.regressions.some((r) => r.metric === 'playableMs'), true);
  assert.ok(result.regressions.length >= 1);
});

test('сдвиг внутри допуска проходит, шум ±1 кадр не валит', () => {
  const next = run({
    playableMs: 1050,
    transfer: { criticalCompressed: 1_050_000 },
    wasm: { raw: Math.round(1_212_606 * 1.01), gzip: Math.round(443_115 * 1.01) },
    titleFrame: { n: 301, avg: 17.2, p50: 16.95, p95: 20, max: 36.7, fps: 58 },
    marketFrame: { n: 299, avg: 17, p50: 17.1, p95: 21, max: 40, fps: 57.5 },
  });
  const result = judgePair(run(), next);
  assert.deepEqual(result.regressions, []);
});

test('FPS p50 −2.1 и p95 +2.1 мс — регрессия, ровно на границе — нет', () => {
  const edge = judgePair(run(), run({
    titleFrame: { fps: 58, p95: 20 },
    marketFrame: { fps: 57.5, p95: 21 },
  }));
  assert.deepEqual(edge.regressions, []);
  const bad = judgePair(run(), run({ titleFrame: { fps: 57.9, p95: 20.2 } }));
  assert.ok(bad.regressions.some((r) => r.metric === 'titleFrame.fps'));
  assert.ok(bad.regressions.some((r) => r.metric === 'titleFrame.p95'));
});

test('wasm и трансфер: поля отсутствуют — пропуск, сверх допуска — регрессия', () => {
  const skipped = judgePair(run(), run({ wasm: { raw: 9_999_999, gzip: null } }));
  assert.ok(skipped.regressions.some((r) => r.metric === 'wasm.raw'));
  assert.equal(skipped.regressions.some((r) => r.metric === 'wasm.gzip'), false);

  const noGzipBase = run({ wasm: { gzip: null } });
  const noGzipNext = run({ wasm: { gzip: null, raw: 1_212_606 } });
  const none = judgePair(noGzipBase, noGzipNext);
  assert.equal(none.regressions.some((r) => r.metric.startsWith('wasm')), false);

  const transfer = judgePair(run(), run({ transfer: { criticalCompressed: 1_060_000 } }));
  assert.ok(transfer.regressions.some((r) => r.metric === 'transfer.criticalCompressed'));
});

test('новая ошибка консоли валит, известная старая — нет', () => {
  const base = run({ console: { errors: ['old'], pageerrors: [] } });
  const same = judgePair(base, run({ console: { errors: ['old'], pageerrors: [] } }));
  assert.deepEqual(same.regressions, []);
  const extra = judgePair(base, run({ console: { errors: ['old', 'boom'], pageerrors: ['page'] } }));
  assert.ok(extra.regressions.some((r) => r.metric === 'console.errors'));
  assert.ok(extra.regressions.some((r) => r.metric === 'console.pageerrors'));
});

test('wasm +2% проходит, чуть выше — регрессия', () => {
  const raw = 1_212_606;
  const edge = judgePair(run(), run({ wasm: { raw: Math.floor(raw * 1.02), gzip: 443_115 } }));
  assert.equal(edge.regressions.some((r) => r.metric === 'wasm.raw'), false);
  const over = judgePair(run(), run({ wasm: { raw: Math.ceil(raw * 1.02) + 1, gzip: 443_115 } }));
  assert.ok(over.regressions.some((r) => r.metric === 'wasm.raw'));
});

test('другой backing не валит FPS, тот же backing валит', () => {
  const base = run({
    titleFrame: { fps: 60, p95: 18, drawingBufferWidth: 2560, drawingBufferHeight: 1440 },
  });
  const other = judgePair(base, run({
    titleFrame: { fps: 20, p95: 40, drawingBufferWidth: 1280, drawingBufferHeight: 720 },
  }));
  assert.equal(other.regressions.some((r) => r.metric === 'titleFrame.fps'), false);
  assert.ok(other.skipped.some((s) => s.metric === 'titleFrame.backing'));
  const same = judgePair(base, run({
    titleFrame: { fps: 50, p95: 18, drawingBufferWidth: 2560, drawingBufferHeight: 1440 },
  }));
  assert.ok(same.regressions.some((r) => r.metric === 'titleFrame.fps'));
});

test('чёрные кадры и wasm: рост валит, равенство и файл с собой — нет', () => {
  const base = run({
    wasmRequests: 1,
    blackFrames: { black: 0, samples: 100 },
    boardFrame: { n: 200, avg: 16, p50: 16, p95: 18, max: 20, fps: 60, drawingBufferWidth: 1280, drawingBufferHeight: 720 },
  });
  assert.equal(judgePair(base, base).regressions.length, 0);
  const worse = judgePair(base, run({ wasmRequests: 2, blackFrames: { black: 2, samples: 100 } }));
  assert.ok(worse.regressions.some((r) => r.metric === 'wasmRequests'));
  assert.ok(worse.regressions.some((r) => r.metric === 'blackFrames.black'));
  const doc = { schemaVersion: 2, runs: [base] };
  const self = compareDocuments(doc, doc);
  assert.equal(self.ok, true);
  assert.equal(self.unpaired.length, 0);
});

test('CLI: фикстура +50% даёт код 1, допуск — код 0', () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'web-perf-'));
  const base = { schemaVersion: 1, runs: [run()] };
  const bad = { schemaVersion: 1, runs: [run({ playableMs: 1500 })] };
  const good = { schemaVersion: 1, runs: [run({ playableMs: 1040, titleFrame: { n: 301, max: 37 } })] };
  const baseFile = path.join(dir, 'base.json');
  fs.writeFileSync(baseFile, JSON.stringify(base));
  const badFile = path.join(dir, 'bad.json');
  const goodFile = path.join(dir, 'good.json');
  fs.writeFileSync(badFile, JSON.stringify(bad));
  fs.writeFileSync(goodFile, JSON.stringify(good));
  const cli = path.join(here, 'compare.mjs');
  const fail = spawnSync(process.execPath, [cli, '--base', baseFile, '--new', badFile, '--fail-on-regression'], { encoding: 'utf8' });
  assert.equal(fail.status, 1, fail.stderr || fail.stdout);
  assert.match(fail.stdout, /playable/);
  const ok = spawnSync(process.execPath, [cli, '--base', baseFile, '--new', goodFile, '--fail-on-regression'], { encoding: 'utf8' });
  assert.equal(ok.status, 0, ok.stderr || ok.stdout);
  const doc = compareDocuments(base, good);
  assert.equal(doc.ok, true);
});
