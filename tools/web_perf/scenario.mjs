/**
 * Сценарий холодного захода: титул → профессия → рынок → input-to-visual.
 * requestAnimationFrame не патчится до играбельного титула.
 */
import fs from 'node:fs';
import path from 'node:path';
import { chromium, firefox, webkit } from 'playwright';
import { logicalRectToClip, logicalToViewport } from './letterbox.mjs';
import { decodePng } from './png.mjs';
import {
  analyzeRgba,
  diffRatio,
  isBlackFrame,
  isChooseCourier,
  isGoldPlaque,
  isMarketHeader,
  isNewGameButton,
} from './colors.mjs';
import { blankKinds, kindOf, sumCompressed } from './kinds.mjs';
import { frameStats, round1, roundFps, roundMs, summarize } from './stats.mjs';

const VIEW_W = 1280;
const VIEW_H = 720;
const PLAYABLE_TIMEOUT_MS = 120000;
const SAMPLE_MS = 5000;
const PIXEL_BUDGET = 5000000;

/** Известный headless WebKit: EncodingError на декоде WAV. Не любой EncodingError. */
const KNOWN_WAV_RE = /(EncodingError|Decoding failed|Failed to decode audio|decodeAudioData)/i;
const WAV_HINT_RE = /\.wav|audio\/wav|\bwav\b|audio|decodeAudioData|decode audio/i;

function isKnownHeadlessWav(text) {
  const t = String(text || '');
  return KNOWN_WAV_RE.test(t) && WAV_HINT_RE.test(t);
}

export function isSwiftShader(renderer) {
  return /SwiftShader|llvmpipe|softpipe|Software Rasterizer|Microsoft Basic Render/i.test(String(renderer || ''));
}

function sleep(ms) {
  return new Promise((r) => setTimeout(r, ms));
}

function log(msg) {
  process.stderr.write(`[web-perf] ${msg}\n`);
}

export function withNosw(raw) {
  const u = new URL(raw);
  u.searchParams.set('nosw', '1');
  return u.toString();
}

function browsers() {
  return { chromium, webkit, firefox };
}

function chromiumLaunchOptions() {
  const args = [
    '--ignore-gpu-blocklist',
    '--enable-gpu',
    '--enable-webgl',
    '--disable-software-rasterizer',
  ];
  if (process.platform === 'darwin') args.push('--use-gl=angle', '--use-angle=metal');
  else if (process.platform === 'linux') args.push('--use-gl=angle');
  return { headless: true, args };
}

function uniqPush(list, text, limit = 40) {
  const s = String(text || '').replace(/\s+/g, ' ').trim().slice(0, 500);
  if (!s || list.includes(s) || list.length >= limit) return;
  list.push(s);
}

async function canvasGeom(page) {
  return page.evaluate(() => {
    const c = document.querySelector('#glcanvas');
    if (!c) return null;
    const r = c.getBoundingClientRect();
    return {
      x: r.x,
      y: r.y,
      width: r.width,
      height: r.height,
      clientWidth: c.clientWidth,
      clientHeight: c.clientHeight,
    };
  });
}

function clipLimit(g) {
  return {
    w: Math.max(1, Math.ceil((g.x || 0) + (g.width || g.clientWidth || VIEW_W))),
    h: Math.max(1, Math.ceil((g.y || 0) + (g.height || g.clientHeight || VIEW_H))),
  };
}

async function sampleLogical(page, lx, ly, lw = 8, lh = 8) {
  const g = await canvasGeom(page);
  if (!g || !(g.clientWidth > 0)) return analyzeRgba(Buffer.alloc(0));
  const lim = clipLimit(g);
  const clip = logicalRectToClip(g, g.clientWidth, g.clientHeight, lx - lw / 2, ly - lh / 2, lw, lh, lim.w, lim.h);
  const buf = await page.screenshot({ clip, type: 'png' });
  return analyzeRgba(decodePng(buf).data);
}

async function regionRgba(page, lx, ly, lw, lh) {
  const g = await canvasGeom(page);
  if (!g) return Buffer.alloc(0);
  const lim = clipLimit(g);
  const clip = logicalRectToClip(g, g.clientWidth, g.clientHeight, lx, ly, lw, lh, lim.w, lim.h);
  const buf = await page.screenshot({ clip, type: 'png' });
  return decodePng(buf).data;
}

async function clickLogical(page, lx, ly, { holdMs = 80 } = {}) {
  const g = await canvasGeom(page);
  if (!g) throw new Error('нет холста для клика');
  const p = logicalToViewport(g, g.clientWidth, g.clientHeight, lx, ly);
  await page.mouse.move(p.x, p.y);
  await sleep(30);
  await page.mouse.down();
  await sleep(holdMs);
  await page.mouse.up();
}

async function saveShot(page, outDir, name) {
  if (!outDir) return;
  fs.mkdirSync(outDir, { recursive: true });
  await page.screenshot({ path: path.join(outDir, name), type: 'png' }).catch(() => {});
}

function fmtSample(s) {
  if (!s || !s.mean) return 'n/a';
  const m = s.mean;
  return `rgb(${m.r.toFixed(0)},${m.g.toFixed(0)},${m.b.toFixed(0)}) gold=${s.gold.toFixed(2)} blue=${s.blue.toFixed(2)} paper=${s.paper.toFixed(2)}`;
}

async function installProbe(page) {
  return page.evaluate(() => {
    const canvas = document.querySelector('#glcanvas');
    const gl = window.__rdgGL || (canvas && (canvas.getContext('webgl') || canvas.getContext('experimental-webgl')));
    if (!gl) return { ok: false, reason: 'no-gl' };
    if (window.__rdgPerf) return { ok: true, already: true, wrapped: window.__rdgPerf.wrapped };
    const names = ['drawArrays', 'drawElements', 'drawArraysInstanced', 'drawElementsInstanced'];
    const wrapped = [];
    let draws = 0;
    for (const name of names) {
      if (typeof gl[name] !== 'function') continue;
      const orig = gl[name].bind(gl);
      gl[name] = function (...args) {
        draws += 1;
        return orig(...args);
      };
      wrapped.push(name);
    }
    if (!window.__rdgDownHook) {
      canvas.addEventListener('pointerdown', (ev) => {
        if (ev && ev.isPrimary === false) return;
        window.__rdgDownAt = performance.now();
        window.__rdgDownType = ev.type;
      }, true);
      window.__rdgDownHook = true;
    }
    const origRAF = window.requestAnimationFrame.bind(window);
    let recording = true;
    let pixel = false;
    let lastT = performance.now();
    const frames = [];
    // На WebKit rdg_compat.js держит второй rAF (наблюдатель кадра).
    // Колбэки одного vsync приходят с одним timestamp: пишем один интервал.
    const state = {
      wantBaseline: false,
      baseline: null,
      baselineReady: false,
      armed: false,
      latency: null,
      pixelSum: 0,
      lastDiff: 0,
      pixelError: null,
    };
    function captureRegion() {
      const cw = canvas.clientWidth || 1;
      const ch = canvas.clientHeight || 1;
      const scale = Math.min(cw / 1280, ch / 720);
      const ox = (cw - 1280 * scale) / 2;
      const oy = (ch - 720 * scale) / 2;
      const lx = 160;
      const ly = 14;
      const lw = 240;
      const lh = 36;
      const sx = gl.drawingBufferWidth / cw;
      const sy = gl.drawingBufferHeight / ch;
      let x = Math.floor((ox + lx * scale) * sx);
      let yTop = Math.floor((oy + ly * scale) * sy);
      let w = Math.max(1, Math.floor(lw * scale * sx));
      let h = Math.max(1, Math.floor(lh * scale * sy));
      if (x < 0) x = 0;
      if (yTop < 0) yTop = 0;
      if (x + w > gl.drawingBufferWidth) w = Math.max(1, gl.drawingBufferWidth - x);
      if (yTop + h > gl.drawingBufferHeight) h = Math.max(1, gl.drawingBufferHeight - yTop);
      const y = Math.max(0, gl.drawingBufferHeight - yTop - h);
      const buf = new Uint8Array(w * h * 4);
      gl.readPixels(x, y, w, h, gl.RGBA, gl.UNSIGNED_BYTE, buf);
      return buf;
    }
    function sumBytes(buf) {
      let s = 0;
      for (let i = 0; i < buf.length; i += 16) s += buf[i] + buf[i + 1] + buf[i + 2];
      return s;
    }
    function diffOf(a, b) {
      const n = Math.min(a.length, b.length);
      let changed = 0;
      let count = 0;
      for (let i = 0; i < n; i += 16) {
        count += 1;
        const d = Math.abs(a[i] - b[i]) + Math.abs(a[i + 1] - b[i + 1]) + Math.abs(a[i + 2] - b[i + 2]);
        if (d > 60) changed += 1;
      }
      return count ? changed / count : 1;
    }
    window.requestAnimationFrame = function (cb) {
      return origRAF((t) => {
        const d0 = draws;
        const result = cb(t);
        const now = performance.now();
        const frameT = typeof t === 'number' ? t : now;
        const sameVsync = frames.length > 0 && frameT - frames[frames.length - 1].t <= 0.5;
        if (recording && !sameVsync) {
          frames.push({ t: frameT, dt: frameT - lastT, draws: draws - d0 });
          if (frames.length > 4000) frames.shift();
          lastT = frameT;
        } else if (recording && sameVsync) {
          frames[frames.length - 1].draws += draws - d0;
        }
        if (recording && pixel && !sameVsync) {
          try {
            const pix = captureRegion();
            const sm = sumBytes(pix);
            state.pixelSum = sm;
            if (state.wantBaseline) {
              state.baseline = pix;
              state.baselineReady = sm > 0;
              state.wantBaseline = false;
            } else if (state.armed && state.baseline && window.__rdgDownAt != null && state.latency == null) {
              if (now >= window.__rdgDownAt) {
                const d = diffOf(state.baseline, pix);
                state.lastDiff = d;
                if (d > 0.22) state.latency = now - window.__rdgDownAt;
              }
            }
          } catch (e) {
            state.pixelError = String(e && e.message ? e.message : e);
          }
        }
        return result;
      });
    };
    window.__rdgPerf = {
      wrapped,
      begin() {
        frames.length = 0;
        lastT = performance.now();
        state.wantBaseline = false;
        state.armed = false;
      },
      end() {
        return frames.splice(0, frames.length);
      },
      setPixel(v) { pixel = !!v; },
      pixelAlive() { return state.pixelSum > 0 && !state.pixelError; },
      arm() {
        state.baseline = null;
        state.baselineReady = false;
        state.wantBaseline = true;
        state.armed = true;
        state.latency = null;
        state.lastDiff = 0;
        window.__rdgDownAt = null;
      },
      status() {
        return {
          baselineReady: state.baselineReady,
          latency: state.latency,
          lastDiff: state.lastDiff,
          downAt: window.__rdgDownAt,
          downType: window.__rdgDownType || null,
          pixelSum: state.pixelSum,
          pixelError: state.pixelError,
        };
      },
    };
    return { ok: true, wrapped };
  });
}

async function glInfo(page) {
  return page.evaluate(() => {
    const canvas = document.querySelector('#glcanvas');
    const gl = window.__rdgGL || (canvas && (canvas.getContext('webgl') || canvas.getContext('experimental-webgl')));
    const vao = (gl && gl.__rdgVaoPoly) || window.__rdgVaoPoly;
    const inst = (gl && gl.__rdgInstPoly) || window.__rdgInstPoly;
    let renderer = null;
    if (gl) {
      const ext = gl.getExtension('WEBGL_debug_renderer_info');
      renderer = ext
        ? gl.getParameter(ext.UNMASKED_RENDERER_WEBGL)
        : gl.getParameter(gl.RENDERER);
    }
    return {
      drawingBufferWidth: gl ? gl.drawingBufferWidth : null,
      drawingBufferHeight: gl ? gl.drawingBufferHeight : null,
      devicePixelRatio: window.devicePixelRatio,
      high_dpi: typeof window.high_dpi === 'boolean' ? window.high_dpi : !!window.high_dpi,
      __rdgVaoPoly: !!vao,
      __rdgInstPoly: !!inst,
      renderer,
    };
  });
}

function packFrame(dts, info) {
  const st = frameStats(dts);
  return {
    n: st.n,
    avg: roundMs(st.avg),
    p50: roundMs(st.p50),
    p95: roundMs(st.p95),
    max: roundMs(st.max),
    fps: roundFps(st.fps),
    drawingBufferWidth: info.drawingBufferWidth,
    drawingBufferHeight: info.drawingBufferHeight,
    devicePixelRatio: info.devicePixelRatio,
    high_dpi: info.high_dpi,
    __rdgVaoPoly: info.__rdgVaoPoly,
    __rdgInstPoly: info.__rdgInstPoly,
  };
}

function mean(xs) {
  const ys = xs.filter((v) => Number.isFinite(v));
  if (!ys.length) return null;
  return ys.reduce((a, b) => a + b, 0) / ys.length;
}

async function captureFrames(page, ms) {
  await page.evaluate(() => window.__rdgPerf && window.__rdgPerf.begin());
  await sleep(ms);
  const frames = await page.evaluate(() => (window.__rdgPerf ? window.__rdgPerf.end() : []));
  const dts = [];
  const draws = [];
  for (let i = 1; i < frames.length; i++) {
    const dt = frames[i].dt;
    if (dt > 0 && dt < 500) {
      dts.push(dt);
      draws.push(frames[i].draws);
    }
  }
  const info = await glInfo(page);
  return { packed: packFrame(dts, info), draws };
}

async function seenMarket(page) {
  const head = await sampleLogical(page, 700, 28, 36, 16);
  return isMarketHeader(head);
}

async function waitMarket(page, timeoutMs) {
  const t0 = Date.now();
  while (Date.now() - t0 < timeoutMs) {
    if (await seenMarket(page)) return true;
    await sleep(40);
  }
  return false;
}

async function ensureMain(page) {
  if (!(await seenMarket(page))) return;
  await clickLogical(page, 76, 29);
  const t0 = Date.now();
  while (Date.now() - t0 < 3000) {
    if (!(await seenMarket(page))) return;
    await sleep(40);
  }
  await clickLogical(page, 640, 560);
  await sleep(700);
  await clickLogical(page, 76, 29);
  await sleep(400);
}

async function measureOne(page, lx, ly, method) {
  const g = await canvasGeom(page);
  const p = logicalToViewport(g, g.clientWidth, g.clientHeight, lx, ly);
  await page.mouse.move(p.x, p.y);
  await sleep(50);
  if (method === 'readPixels-raf') {
    await page.evaluate(() => window.__rdgPerf.arm());
    const readyDeadline = Date.now() + 600;
    let ready = false;
    while (Date.now() < readyDeadline) {
      const st = await page.evaluate(() => window.__rdgPerf.status());
      if (st.baselineReady) { ready = true; break; }
      await sleep(16);
    }
    if (!ready) return { latency: null, reason: 'no-baseline' };
    await page.mouse.down();
    const deadline = Date.now() + 1000;
    let latency = null;
    let downType = null;
    while (Date.now() < deadline) {
      const st = await page.evaluate(() => window.__rdgPerf.status());
      downType = st.downType;
      if (st.latency != null) { latency = st.latency; break; }
      await sleep(16);
    }
    await page.mouse.up();
    return { latency, downType };
  }
  const before = await regionRgba(page, 160, 14, 240, 36);
  await page.evaluate(() => { window.__rdgDownAt = null; window.__rdgDownType = null; });
  await page.mouse.down();
  const tDown = await page.evaluate(() => window.__rdgDownAt);
  const downType = await page.evaluate(() => window.__rdgDownType);
  let latency = null;
  const deadline = Date.now() + 1200;
  while (Date.now() < deadline) {
    const now = await regionRgba(page, 160, 14, 240, 36);
    if (diffRatio(before, now) > 0.22) {
      const tNow = await page.evaluate(() => performance.now());
      latency = tDown != null ? tNow - tDown : null;
      break;
    }
    await sleep(20);
  }
  await page.mouse.up();
  return { latency, downType };
}

function addEntry(bucket, e) {
  const transfer = e.transferSize || 0;
  const encoded = e.encodedBodySize || 0;
  const decoded = e.decodedBodySize || 0;
  const compressed = transfer > 0 ? transfer : encoded;
  if (transfer === 0) bucket.transferSizeZero += 1;
  bucket.count += 1;
  bucket.transferSize += transfer;
  bucket.encodedBodySize += encoded;
  bucket.decodedBodySize += decoded;
  bucket.compressed += compressed;
  return transfer === 0;
}

async function collectTransfer(page, playableMs, encodings) {
  const entries = await page.evaluate(() => {
    const nav = performance.getEntriesByType('navigation')[0];
    const resources = performance.getEntriesByType('resource').map((e) => ({
      name: e.name,
      initiatorType: e.initiatorType,
      transferSize: e.transferSize,
      encodedBodySize: e.encodedBodySize,
      decodedBodySize: e.decodedBodySize,
      responseEnd: e.responseEnd,
    }));
    const navigation = nav ? {
      name: nav.name,
      initiatorType: 'navigation',
      transferSize: nav.transferSize,
      encodedBodySize: nav.encodedBodySize,
      decodedBodySize: nav.decodedBodySize,
      responseEnd: nav.responseEnd,
    } : null;
    return { navigation, resources };
  });
  const all = [];
  if (entries.navigation) all.push(entries.navigation);
  for (const r of entries.resources) all.push(r);
  const kinds = blankKinds();
  const allKinds = blankKinds();
  let usedEncoded = false;
  for (const e of all) {
    const kind = kindOf(e.name, e.initiatorType);
    if (addEntry(allKinds[kind], e)) usedEncoded = true;
    if (e.responseEnd <= playableMs) addEntry(kinds[kind], e);
  }
  const criticalCompressed = sumCompressed(kinds);
  let note = 'criticalCompressed — сумма transferSize ресурсов с responseEnd ≤ playableMs (html, js, wasm, атласы, прочее).';
  if (usedEncoded) {
    note += ' У части ресурсов transferSize=0 (нет Timing-Allow-Origin или кэш): взят encodedBodySize.';
  } else {
    note += ' transferSize включает заголовки ответа.';
  }
  note += ' resources — все записи к концу сценария, включая атласы сцены после титула.';
  const wasmRes = all.find((e) => kindOf(e.name, e.initiatorType) === 'wasm');
  let wasmEnc = null;
  if (wasmRes) {
    const bare = wasmRes.name.split('?')[0];
    wasmEnc = encodings.get(bare) || encodings.get(wasmRes.name) || null;
  }
  const wasm = {
    raw: wasmRes ? (wasmRes.decodedBodySize || null) : null,
    gzip: wasmEnc === 'gzip' ? (wasmRes.encodedBodySize || null) : null,
    brotli: wasmEnc === 'br' ? (wasmRes.encodedBodySize || null) : null,
    encodedBodySize: wasmRes ? wasmRes.encodedBodySize : null,
    decodedBodySize: wasmRes ? wasmRes.decodedBodySize : null,
    transferSize: wasmRes ? wasmRes.transferSize : null,
    contentEncoding: wasmEnc,
  };
  return {
    criticalCompressed,
    note,
    kinds,
    resources: { kinds: allKinds, compressed: sumCompressed(allKinds) },
    wasm,
  };
}

function shellInit() {
  try { localStorage.clear(); } catch (e) {}
  const started = performance.now();
  const iv = setInterval(() => {
    const loader = document.getElementById('loader');
    const canvas = document.getElementById('glcanvas');
    if (!loader || !canvas) {
      if (performance.now() - started > 120000) clearInterval(iv);
      return;
    }
    const w = canvas.getAttribute('width');
    const h = canvas.getAttribute('height');
    const hidden = loader.style.display === 'none';
    if (w && h && +w > 0 && +h > 0 && hidden && window.__rdgCanvasMs == null) {
      window.__rdgCanvasMs = performance.now();
      clearInterval(iv);
    }
  }, 16);
}

function shieldsInit() {
  const HIDE = new Set(['OES_vertex_array_object', 'ANGLE_instanced_arrays']);
  const native = HTMLCanvasElement.prototype.getContext;
  HTMLCanvasElement.prototype.getContext = function (type, attrs) {
    const gl = native.call(this, type, attrs);
    if (!gl || (type !== 'webgl' && type !== 'experimental-webgl' && type !== 'webgl2')) return gl;
    if (gl.__rdgShieldsSim) return gl;
    const origGet = gl.getExtension.bind(gl);
    const origList = typeof gl.getSupportedExtensions === 'function' ? gl.getSupportedExtensions.bind(gl) : null;
    gl.getExtension = function (name) {
      if (HIDE.has(name)) return null;
      return origGet(name);
    };
    if (origList) {
      gl.getSupportedExtensions = function () {
        return (origList() || []).filter((n) => !HIDE.has(n));
      };
    }
    gl.__rdgShieldsSim = true;
    return gl;
  };
}

async function shellReady(page) {
  return page.evaluate(() => {
    const loader = document.getElementById('loader');
    const canvas = document.getElementById('glcanvas');
    if (!loader || !canvas) return false;
    const hidden = loader.style.display === 'none' || getComputedStyle(loader).display === 'none';
    const w = Number(canvas.getAttribute('width') || canvas.width || 0);
    const h = Number(canvas.getAttribute('height') || canvas.height || 0);
    return hidden && w > 0 && h > 0;
  });
}

async function readSurface(page) {
  return page.evaluate((budget) => {
    const canvas = document.querySelector('#glcanvas');
    const gl = window.__rdgGL || (canvas && (canvas.getContext('webgl') || canvas.getContext('experimental-webgl')));
    let renderer = null;
    let bw = null;
    let bh = null;
    if (gl) {
      const ext = gl.getExtension('WEBGL_debug_renderer_info');
      renderer = ext ? gl.getParameter(ext.UNMASKED_RENDERER_WEBGL) : gl.getParameter(gl.RENDERER);
      bw = gl.drawingBufferWidth;
      bh = gl.drawingBufferHeight;
    }
    const cap = window.__rdgDprCap;
    const q = window.__rdgQuality;
    const pixels = bw && bh ? bw * bh : null;
    return {
      drawingBufferWidth: bw,
      drawingBufferHeight: bh,
      devicePixelRatio: window.devicePixelRatio,
      __rdgDprCap: typeof cap === 'number' ? cap : null,
      __rdgQuality: q === 1 || q === 1.5 || q === 2 ? q : null,
      cssWidth: canvas ? canvas.clientWidth : null,
      cssHeight: canvas ? canvas.clientHeight : null,
      pixels,
      pixelBudget: budget,
      overBudget: pixels != null ? pixels > budget : null,
      renderer,
    };
  }, PIXEL_BUDGET);
}

function startBlackWatch(page) {
  const stat = { samples: 0, black: 0, delayMs: 150 };
  let stop = false;
  const done = (async () => {
    while (!stop) {
      const t0 = Date.now();
      try {
        const buf = await page.screenshot({ type: 'png' });
        stat.samples += 1;
        if (isBlackFrame(decodePng(buf).data)) stat.black += 1;
      } catch {
        if (stop) break;
      }
      const wait = 150 - (Date.now() - t0);
      if (!stop && wait > 0) await sleep(wait);
    }
  })();
  return {
    stat,
    async stop() {
      stop = true;
      await done.catch(() => {});
    },
  };
}

function makeProfile(browserName, viewport, dpr, network, shields, pass, delayMs, networkApplied) {
  return {
    browser: browserName,
    viewport: { width: viewport.width, height: viewport.height },
    dpr,
    network,
    shieldsSim: shields,
    pass,
    delayMs: delayMs || 0,
    networkApplied,
  };
}

/**
 * @param {object} opts
 * @param {string} opts.url
 * @param {'chromium'|'webkit'|'firefox'} opts.browser
 * @param {1|2} opts.dpr
 * @param {'online'|'30mbps'} opts.network
 * @param {'off'|'missing-extensions'} opts.shields
 * @param {'fps'|'black'} [opts.pass]
 * @param {{width:number,height:number}} [opts.viewport]
 * @param {number} [opts.delayMs]
 * @param {number} [opts.sampleMs]
 * @param {string} [opts.outDir]
 * @param {string[]} [opts.extraNotes]
 */
export async function runScenario(opts) {
  const browserName = opts.browser || 'chromium';
  const dpr = Number(opts.dpr || 1);
  const network = opts.network || 'online';
  const shields = opts.shields || 'off';
  const pass = opts.pass === 'black' ? 'black' : 'fps';
  const delayMs = pass === 'black' ? Number(opts.delayMs || 150) : Number(opts.delayMs || 0);
  const sampleMs = Number(opts.sampleMs || SAMPLE_MS);
  const viewport = {
    width: Number(opts.viewport?.width || VIEW_W),
    height: Number(opts.viewport?.height || VIEW_H),
  };
  const notes = [...(opts.extraNotes || [])];
  const url = withNosw(opts.url);
  const bag = { errors: [], warnings: [], pageerrors: [], failed: [], webgl: [] };
  const profileBase = () => makeProfile(
    browserName,
    viewport,
    dpr,
    network,
    shields,
    pass === 'black' ? `black${delayMs}` : 'fps',
    delayMs,
    network !== '30mbps' || browserName === 'chromium',
  );

  if (network === '30mbps' && browserName !== 'chromium') {
    notes.push('throttling-unavailable: WebKit/Firefox не умеют CDP Network.emulateNetworkConditions. Цифру 30 Мбит/с не подставлял, прогон сети не снимал.');
    return {
      schemaVersion: 2,
      url,
      profile: { ...profileBase(), networkApplied: false },
      playableMs: null,
      canvasMs: null,
      transfer: { criticalCompressed: null, note: 'троттлинг недоступен, трансфер не выдаётся за 30 Мбит/с' },
      titleFrame: null,
      boardFrame: null,
      marketFrame: null,
      inputToVisual: { n: 0, p50: null, p95: null, max: null },
      drawCalls: { titlePerFrame: null, marketPerFrame: null },
      wasmRequests: null,
      blackFrames: null,
      cap: null,
      gpu: null,
      console: bag,
      notes,
      wasm: { raw: null, gzip: null },
    };
  }

  const types = browsers();
  const browserType = types[browserName];
  if (!browserType) throw new Error(`неизвестный браузер ${browserName}`);
  let browser;
  if (browserName === 'chromium') {
    try {
      browser = await browserType.launch(chromiumLaunchOptions());
      notes.push(process.platform === 'darwin'
        ? 'chromium: headless + ANGLE Metal (не SwiftShader)'
        : 'chromium: headless + GPU flags (ANGLE, без software rasterizer)');
    } catch (err) {
      browser = await browserType.launch({ headless: true });
      notes.push(`chromium: GPU-запуск не удался (${err && err.message ? err.message : err}), запасной headless без флагов — возможен SwiftShader`);
    }
  } else {
    browser = await browserType.launch({ headless: true });
  }
  let context;
  const contextOpts = {
    viewport,
    screen: { width: Math.max(viewport.width, VIEW_W), height: Math.max(viewport.height, VIEW_H) },
    deviceScaleFactor: dpr,
    locale: 'ru-RU',
    serviceWorkers: 'block',
  };
  try {
    context = await browser.newContext(contextOpts);
  } catch {
    delete contextOpts.serviceWorkers;
    context = await browser.newContext(contextOpts);
  }
  await context.addInitScript(shellInit);
  if (shields === 'missing-extensions') await context.addInitScript(shieldsInit);

  const page = await context.newPage();
  const encodings = new Map();
  let wasmRequests = 0;
  const wasmRequestUrls = [];
  page.on('request', (req) => {
    const raw = req.url().split('?')[0];
    if (raw.toLowerCase().endsWith('.wasm')) {
      wasmRequests += 1;
      uniqPush(wasmRequestUrls, raw, 8);
    }
  });
  page.on('response', (res) => {
    const enc = (res.headers()['content-encoding'] || '').toLowerCase();
    if (!enc) return;
    const u = res.url().split('?')[0];
    encodings.set(u, enc);
    encodings.set(res.url(), enc);
  });
  const noteConsole = (text, bucket) => {
    if (/favicon/i.test(text)) return;
    if (browserName === 'webkit' && isKnownHeadlessWav(text)) {
      notes.push(`known-headless-audio: ${text.replace(/\s+/g, ' ').trim().slice(0, 300)}`);
      return;
    }
    if (/GPU stall due to ReadPixels/i.test(text)) return;
    if (/webgl|glBind|texImage2D|GL_INVALID|context lost|CONTEXT_LOST/i.test(text)) {
      uniqPush(bag.webgl, text);
    }
    uniqPush(bucket, text);
  };
  page.on('console', (msg) => {
    const type = msg.type();
    const text = msg.text();
    if (type === 'error') noteConsole(text, bag.errors);
    else if (type === 'warning') noteConsole(text, bag.warnings);
  });
  page.on('pageerror', (err) => {
    noteConsole(String(err && err.message ? err.message : err), bag.pageerrors);
  });
  page.on('requestfailed', (req) => {
    const u = req.url();
    if (/favicon/i.test(u)) return;
    uniqPush(bag.failed, `${req.failure()?.errorText || 'failed'} ${u.split('?')[0]}`);
  });
  page.on('response', (res) => {
    if (res.status() < 400) return;
    const u = res.url();
    if (/favicon/i.test(u)) return;
    uniqPush(bag.failed, `HTTP ${res.status()} ${u.split('?')[0]}`);
  });
  page.on('dialog', (d) => {
    uniqPush(bag.errors, `dialog: ${d.message()}`);
    d.dismiss().catch(() => {});
  });

  let blackWatch = null;
  let blackStat = null;
  let browserVersion = null;
  try {
    browserVersion = browser.version();
  } catch { /* версия не обязательна для прогона */ }
  try {
    if (delayMs > 0) {
      await page.route('**/*', async (route) => {
        try {
          await sleep(delayMs);
          await route.continue();
        } catch {
          try { await route.abort(); } catch { /* страница уже закрыта */ }
        }
      });
      notes.push(`задержка ${delayMs} мс на каждый запрос (route Playwright)`);
    }
    if (browserName === 'chromium') {
      const client = await context.newCDPSession(page);
      await client.send('Network.enable');
      await client.send('Network.setCacheDisabled', { cacheDisabled: true });
      if (network === '30mbps') {
        await client.send('Network.emulateNetworkConditions', {
          offline: false,
          latency: 40,
          downloadThroughput: 30e6 / 8,
          uploadThroughput: 30e6 / 8,
        });
        notes.push('network: Chromium CDP Network.emulateNetworkConditions, downloadThroughput=30e6/8 байт/с (30 Мбит/с), upload такой же, latency 40 мс');
      }
    }

    if (pass === 'black') blackWatch = startBlackWatch(page);
    log(`goto ${browserName} dpr=${dpr} pass=${pass} ${viewport.width}x${viewport.height} net=${network} shields=${shields} ${url}`);
    await page.goto(url, { waitUntil: 'domcontentloaded', timeout: 90000 });

    const deadline = Date.now() + PLAYABLE_TIMEOUT_MS;
    let gateAt = null;
    let lastGateLog = 0;
    let shellSince = null;
    while (Date.now() < deadline) {
      // Узкая кромка плашки ~2.5px: патч 3×10, иначе среднее уезжает в фон.
      // На узком viewport кромка тоньше 1 CSS-пикселя и патч её пропускает.
      const left = await sampleLogical(page, 433, 346, 3, 10);
      const right = await sampleLogical(page, 847, 346, 3, 10);
      if (isGoldPlaque(left) && isGoldPlaque(right)) {
        gateAt = await page.evaluate(() => performance.now());
        log(`плашка старта ${fmtSample(left)}`);
        break;
      }
      if (await shellReady(page)) {
        if (shellSince == null) shellSince = Date.now();
        if (Date.now() - shellSince > 800) {
          gateAt = await page.evaluate(() => performance.now());
          notes.push('кромка плашки не поймана на этом масштабе: лоадер скрыт, клик центра титула через 0.8 с');
          log(`плашка по фолбэку ${fmtSample(left)} | ${fmtSample(right)}`);
          break;
        }
      } else {
        shellSince = null;
      }
      if (Date.now() - lastGateLog > 3000) {
        lastGateLog = Date.now();
        log(`жду плашку ${fmtSample(left)} | ${fmtSample(right)}`);
      }
      await sleep(40);
    }
    if (gateAt == null) {
      await saveShot(page, opts.outDir, 'fail-gate.png');
      throw new Error('таймаут 120 с: золотая плашка «Нажмите, чтобы начать» не появилась');
    }
    await saveShot(page, opts.outDir, '01-gate.png');
    await clickLogical(page, 640, 346);

    let playableMs = null;
    let clicks = 0;
    let lastClick = Date.now();
    while (Date.now() < deadline) {
      const border = await sampleLogical(page, 433, 328, 3, 12);
      const center = await sampleLogical(page, 640, 328, 12, 12);
      if (isNewGameButton(border, center) && await shellReady(page)) {
        playableMs = await page.evaluate(() => performance.now());
        log(`playable ${playableMs.toFixed(0)} мс лоадер скрыт, canvas>0, «Новая игра» ${fmtSample(border)} center ${fmtSample(center)}`);
        break;
      }
      if (Date.now() - lastClick > 700 && clicks < 6) {
        await clickLogical(page, 640, 346);
        clicks += 1;
        lastClick = Date.now();
      }
    }
    if (playableMs == null) {
      await saveShot(page, opts.outDir, 'fail-playable.png');
      throw new Error('таймаут 120 с: кнопка «Новая игра» не видна');
    }
    await saveShot(page, opts.outDir, '02-playable.png');
    const canvasMs = await page.evaluate(() => (typeof window.__rdgCanvasMs === 'number' ? window.__rdgCanvasMs : null));
    notes.push('playable: лоадер скрыт, у canvas width/height > 0, видна «Новая игра»');

    let titleFrame = null;
    let boardFrame = null;
    let marketFrame = null;
    let titlePerFrame = null;
    let marketPerFrame = null;
    let inputMethod = null;
    let inSum = { n: 0, p50: null, p95: null, max: null };
    let cap = null;
    let gpu = null;

    if (pass === 'fps') {
      const probe = await installProbe(page);
      if (!probe.ok) throw new Error(`draw-probe не встал: ${probe.reason || 'unknown'}`);
      log(`draw wrap: ${(probe.wrapped || []).join(',') || 'none'}`);
      notes.push('rAF обёрнут только после playableMs, не до старта wasm');
      notes.push('console: GPU stall due to ReadPixels от замера input-to-visual в warnings не входит');
      await sleep(250);
      const titleCap = await captureFrames(page, sampleMs);
      titleFrame = titleCap.packed;
      titlePerFrame = round1(mean(titleCap.draws));
    }

    cap = await readSurface(page);
    gpu = {
      renderer: cap && cap.renderer ? cap.renderer : null,
      swiftShader: isSwiftShader(cap && cap.renderer),
    };
    if (gpu.renderer) notes.push(`webgl: ${gpu.renderer}`);
    if (gpu.swiftShader) {
      notes.push('рендерер software/SwiftShader: FPS этого прогона не база GPU');
    }
    if (cap) {
      notes.push(`backing ${cap.drawingBufferWidth}x${cap.drawingBufferHeight} dpr=${cap.devicePixelRatio} cap=${cap.__rdgDprCap ?? 'нет'} quality=${cap.__rdgQuality ?? 'нет'} px=${cap.pixels} budget=${cap.pixelBudget} over=${cap.overBudget}`);
    }

    if (pass === 'black') await sleep(3000);
    let chooseOk = false;
    for (let attempt = 0; attempt < 4 && !chooseOk; attempt++) {
      await clickLogical(page, 640, 328);
      const t0 = Date.now();
      while (Date.now() - t0 < 4000) {
        const choose = await sampleLogical(page, 140, 518, 14, 10);
        if (isChooseCourier(choose)) { chooseOk = true; break; }
        await sleep(40);
      }
    }
    if (!chooseOk) {
      await saveShot(page, opts.outDir, 'fail-profession.png');
      throw new Error('не открылся экран профессии (кнопка «Выбрать» курьера)');
    }
    await saveShot(page, opts.outDir, '03-profession.png');
    await clickLogical(page, 250, 518);
    const mainDeadline = Date.now() + 5000;
    while (Date.now() < mainDeadline) {
      const choose = await sampleLogical(page, 140, 518, 14, 10);
      if (!isChooseCourier(choose)) break;
      await sleep(40);
    }
    await page.locator('#glcanvas').focus().catch(() => {});
    await page.keyboard.press('Space');
    notes.push('пауза пробелом на главной: тик 3 с не должен открыть модалку события во время замера ввода');
    await sleep(200);
    if (pass === 'black') await sleep(3000);
    if (pass === 'fps') {
      const boardCap = await captureFrames(page, sampleMs);
      boardFrame = boardCap.packed;
      notes.push(`boardFrame: ${sampleMs} мс rAF на доске после профессии, до клика «Рынок»`);
    }

    await clickLogical(page, 181, 668);
    let onMarket = await waitMarket(page, 1000);
    if (!onMarket) {
      log('рынок не открылся за 1 с, жму «ПОНЯТНО» и снова рынок');
      notes.push('после клика «РЫНОК» сцена за 1 с не сменилась: клик «ПОНЯТНО» (640, 560) и повтор рынка');
      await clickLogical(page, 640, 560);
      await sleep(700);
      await clickLogical(page, 181, 668);
      onMarket = await waitMarket(page, 4000);
    }
    if (!onMarket) {
      await saveShot(page, opts.outDir, 'fail-market.png');
      throw new Error('экран рынка не открылся');
    }
    await saveShot(page, opts.outDir, '04-market.png');
    if (pass === 'fps') {
      await sleep(250);
      const marketCap = await captureFrames(page, sampleMs);
      marketFrame = marketCap.packed;
      marketPerFrame = round1(mean(marketCap.draws));

      await page.evaluate(() => window.__rdgPerf && window.__rdgPerf.setPixel(true));
      await sleep(200);
      const pixelOk = await page.evaluate(() => !!(window.__rdgPerf && window.__rdgPerf.pixelAlive()));
      inputMethod = pixelOk ? 'readPixels-raf' : 'screenshot-poll';
      notes.push(pixelOk
        ? 'input-to-visual: readPixels области шапки в конце rAF (после кадра игры), порог смены 22% пикселей'
        : 'input-to-visual: readPixels пустой, запасной путь — скриншот шапки. Цифра включает задержку опроса.');
      log(`input method ${inputMethod}`);

      await ensureMain(page);
      await sleep(350);
      const samples = [];
      const downTypes = new Set();
      for (let i = 0; i < 15; i++) {
        const toMarket = i % 2 === 0;
        const there = await seenMarket(page);
        if (toMarket === there) {
          await clickLogical(page, there ? 76 : 181, there ? 29 : 668);
          await sleep(400);
        }
        const point = toMarket ? [181, 668] : [76, 29];
        let one = await measureOne(page, point[0], point[1], inputMethod);
        if (one.downType) downTypes.add(one.downType);
        if (one.latency == null) {
          await clickLogical(page, 640, 560);
          await sleep(400);
          one = await measureOne(page, point[0], point[1], inputMethod);
          if (one.downType) downTypes.add(one.downType);
        }
        if (one.latency != null && one.latency >= 0 && one.latency < 1000) samples.push(one.latency);
        else notes.push(`input: клик ${i + 1} (${toMarket ? 'РЫНОК' : 'Назад'}) без смены кадра`);
        await sleep(380);
      }
      if (![...downTypes].includes('pointerdown')) {
        notes.push(`input: метка события ${[...downTypes].join(',') || 'нет'} (ждали pointerdown)`);
      }
      inSum = summarize(samples);
    } else {
      notes.push('pass=black: rAF и input-to-visual не снимаются, чтобы задержка сети не стала цифрой FPS');
      await sleep(3000);
    }

    if (blackWatch) {
      await blackWatch.stop();
      blackStat = blackWatch.stat;
      notes.push(`чёрные кадры: ${blackStat.black} из ${blackStat.samples} скриншотов compositor, порог 90% пикселей rgb<8`);
    }

    const transfer = await collectTransfer(page, playableMs, encodings);
    if (transfer.wasm.contentEncoding) notes.push(`wasm content-encoding: ${transfer.wasm.contentEncoding}`);
    notes.push(`запросов .wasm: ${wasmRequests}`);

    const dedupNotes = [];
    for (const n of notes) uniqPush(dedupNotes, n, 80);

    return {
      schemaVersion: 2,
      url,
      capturedAt: new Date().toISOString(),
      browserVersion,
      profile: profileBase(),
      playableMs: roundMs(playableMs),
      canvasMs: roundMs(canvasMs),
      transfer: {
        criticalCompressed: transfer.criticalCompressed,
        note: transfer.note,
        kinds: transfer.kinds,
      },
      resources: transfer.resources,
      wasm: transfer.wasm,
      wasmRequests,
      wasmRequestUrls,
      titleFrame,
      boardFrame,
      marketFrame,
      cap,
      gpu,
      blackFrames: blackStat,
      inputToVisual: {
        n: inSum.n,
        p50: roundMs(inSum.p50),
        p95: roundMs(inSum.p95),
        max: roundMs(inSum.max),
        method: inputMethod,
      },
      drawCalls: {
        titlePerFrame,
        boardPerFrame: null,
        marketPerFrame,
      },
      console: bag,
      notes: dedupNotes,
    };
  } catch (err) {
    await saveShot(page, opts.outDir, 'fail.png').catch(() => {});
    throw err;
  } finally {
    if (blackWatch) await blackWatch.stop().catch(() => {});
    await context.close().catch(() => {});
    await browser.close().catch(() => {});
  }
}
