#!/usr/bin/env node
// Матрица совместимости потока 9. Это не копия tools/web_perf: harness'а на
// этой ветке нет, скрипт его не дублирует и не вызывает, если файла нет.
//
// Локальный site/ (закоммиченный, без пересборки) — python http.server :8779.
// Плюс https://monetopolis.vercel.app. К обоим URL добавляется ?nosw=1.
// Подмена app/web/rdg_compat.js идёт только через route Playwright, site/ не пишется.

import { chromium, webkit } from "playwright";
import { spawn } from "node:child_process";
import { createRequire } from "node:module";
import crypto from "node:crypto";
import fs from "node:fs";
import net from "node:net";
import os from "node:os";
import path from "node:path";
import { execSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const require = createRequire(import.meta.url);
const HERE = path.dirname(fileURLToPath(import.meta.url));
const ROOT = path.resolve(HERE, "../..");
const SITE = path.join(ROOT, "site");
const COMPAT = path.join(ROOT, "app/web/rdg_compat.js");
const PORT = 8779;
const LOCAL = `http://127.0.0.1:${PORT}/?nosw=1`;
const PROD = "https://monetopolis.vercel.app/?nosw=1";
const SAMPLE_MS = 3000;
const AUDIO_RE = /EncodingError|Decoding failed|Failed to decode audio|decodeAudioData/i;
const FAVICON_RE = /favicon\.ico/i;

const pwVersion = require("playwright/package.json").version;

function sha256(file) {
  return crypto.createHash("sha256").update(fs.readFileSync(file)).digest("hex");
}

function round1(n) {
  return Math.round(n * 10) / 10;
}

function near(actual, expected) {
  if (typeof actual !== "number" || typeof expected !== "number") return false;
  const tol = Math.max(8, Math.round(expected * 0.02));
  return Math.abs(actual - expected) <= tol;
}

function nearNum(a, b) {
  return typeof a === "number" && typeof b === "number" && Math.abs(a - b) < 0.001;
}

function capFor(native, quality) {
  const cap = quality === 1 || quality === 1.5 || quality === 2 ? quality : Math.min(2, native || 2);
  return native > cap ? cap : native;
}

function summarizeFps(dts) {
  const samples = dts.length > 1 ? dts.slice(1) : dts.slice();
  if (!samples.length) return null;
  const sorted = [...samples].sort((a, b) => a - b);
  const sum = samples.reduce((a, b) => a + b, 0);
  const avg = sum / samples.length;
  const p50 = sorted[Math.floor((sorted.length - 1) * 0.5)];
  const p95 = sorted[Math.min(sorted.length - 1, Math.ceil(sorted.length * 0.95) - 1)];
  return {
    n: samples.length,
    window_ms: SAMPLE_MS,
    avg_ms: round1(avg),
    p50_ms: round1(p50),
    p95_ms: round1(p95),
    fps_from_avg: round1(1000 / avg),
  };
}

function portFree(port) {
  return new Promise((resolve) => {
    const server = net.createServer();
    server.once("error", () => resolve(false));
    server.once("listening", () => server.close(() => resolve(true)));
    server.listen(port, "127.0.0.1");
  });
}

function sleep(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

async function waitHttp(url) {
  for (let i = 0; i < 50; i++) {
    try {
      const res = await fetch(url, { signal: AbortSignal.timeout(1000) });
      if (res.status < 500) return true;
    } catch {
      // сервер ещё поднимается
    }
    await sleep(100);
  }
  return false;
}

function startServer() {
  const child = spawn(
    "python3",
    ["-m", "http.server", String(PORT), "--bind", "127.0.0.1"],
    { cwd: SITE, stdio: ["ignore", "pipe", "pipe"] },
  );
  let log = "";
  const take = (buf) => {
    log = (log + buf.toString()).slice(-4000);
  };
  child.stdout.on("data", take);
  child.stderr.on("data", take);
  return { child, log: () => log };
}

function staticChecks() {
  const fails = [];
  const compat = fs.readFileSync(COMPAT, "utf8");
  const ceilingAt = compat.indexOf("function webkitDprCeiling()");
  const getterAt = compat.indexOf("get: function () {");
  const getterEnd = compat.indexOf("} catch (e) {}", getterAt);
  if (ceilingAt < 0 || getterAt < 0 || getterEnd < 0) {
    fails.push("не найден webkitDprCeiling или геттер devicePixelRatio");
  } else {
    const hot = compat.slice(ceilingAt, getterEnd);
    if (/clientWidth|clientHeight|getBoundingClientRect|offsetWidth|offsetHeight|innerWidth|innerHeight/.test(hot)) {
      fails.push("геттер DPR или webkitDprCeiling читает layout");
    }
    const ceiling = compat.slice(ceilingAt, compat.indexOf("window.__rdgDprCap"));
    if (!/window\.__rdgQuality/.test(ceiling)) fails.push("потолок не читает window.__rdgQuality");
    if (!/q === 1 \|\| q === 1\.5 \|\| q === 2/.test(ceiling)) {
      fails.push("разрешены не только значения 1, 1.5 и 2");
    }
  }
  for (const rel of ["app/web/index.html", "site/index.html"]) {
    const html = fs.readFileSync(path.join(ROOT, rel), "utf8");
    const iCompat = html.indexOf("rdg_compat.js");
    const iBundle = html.indexOf("mq_js_bundle.js");
    if (iCompat < 0 || iBundle < 0 || iCompat > iBundle) {
      fails.push(`compat не раньше mq_js_bundle.js в ${rel}`);
    }
  }
  const perf = path.join(ROOT, "tools/web_perf/run.mjs");
  return {
    id: "static-invariants",
    title: "Статика: геттер без layout, порядок скриптов, harness не скопирован",
    kind: "static",
    pass: fails.length === 0,
    fails,
    fps: null,
    audioErrors: [],
    blockerErrors: fails,
    perfHarnessPresent: fs.existsSync(perf),
    notes: fs.existsSync(perf)
      ? "tools/web_perf/run.mjs есть — этот прогон его не вызывал"
      : "tools/web_perf/run.mjs на ветке нет, свой скрипт не копия harness",
  };
}

function gameScenarios() {
  const desk = { width: 1280, height: 720 };
  const narrow = { width: 390, height: 844 };
  const base = (over) => ({
    hideExt: false,
    routeCompat: false,
    quality: null,
    touch: false,
    sampleFps: true,
    ...over,
  });
  return [
    base({
      id: "local-chromium-1280-dpr1",
      title: "Chromium, локальный site/, 1280×720, DPR 1",
      browser: "chromium",
      target: "local",
      viewport: desk,
      dpr: 1,
      expect: { w: 1280, h: 720, vao: false, inst: false },
    }),
    base({
      id: "local-webkit-1280-dpr1",
      title: "WebKit, локальный site/, 1280×720, DPR 1",
      browser: "webkit",
      target: "local",
      viewport: desk,
      dpr: 1,
      expect: { w: 1280, h: 720, vao: false, inst: false },
    }),
    base({
      id: "local-webkit-1280-dpr2",
      title: "WebKit, локальный site/, 1280×720, DPR 2, адаптивный потолок (бюджет ~5 Мп → 2×)",
      browser: "webkit",
      target: "local",
      viewport: desk,
      dpr: 2,
      expect: { w: 2560, h: 1440, vao: false, inst: false },
    }),
    base({
      id: "local-chromium-1280-dpr2",
      title: "Chromium, локальный site/, 1280×720, DPR 2 (не ограничивать)",
      browser: "chromium",
      target: "local",
      viewport: desk,
      dpr: 2,
      expect: { w: 2560, h: 1440, vao: false, inst: false },
    }),
    base({
      id: "local-chromium-missing-ext",
      title: "Chromium, локальный site/, симуляция missing VAO+instancing (не Brave)",
      browser: "chromium",
      target: "local",
      viewport: desk,
      dpr: 1,
      hideExt: true,
      expect: { w: 1280, h: 720, vao: true, inst: true },
    }),
    base({
      id: "local-webkit-missing-ext",
      title: "WebKit, локальный site/, симуляция missing VAO+instancing (не Brave)",
      browser: "webkit",
      target: "local",
      viewport: desk,
      dpr: 1,
      hideExt: true,
      expect: { w: 1280, h: 720, vao: true, inst: true },
    }),
    base({
      id: "local-chromium-narrow-dpr2",
      title: "Chromium, узкий viewport 390×844, DPR 2 (нет устройства, не мобильный UA)",
      browser: "chromium",
      target: "local",
      viewport: narrow,
      dpr: 2,
      touch: true,
      expect: { w: 780, h: 1688, vao: false, inst: false },
    }),
    base({
      id: "local-webkit-narrow-dpr2",
      title: "WebKit, узкий viewport 390×844, DPR 2, адаптивный потолок (в бюджете → 2×)",
      browser: "webkit",
      target: "local",
      viewport: narrow,
      dpr: 2,
      touch: true,
      expect: { w: 780, h: 1688, vao: false, inst: false },
    }),
    base({
      id: "local-webkit-routed-dpr2",
      title: "WebKit, site/ + подмена app/web/rdg_compat.js, DPR 2, флаг нет (адаптивный 2×)",
      browser: "webkit",
      target: "local",
      viewport: desk,
      dpr: 2,
      routeCompat: true,
      expect: { w: 2560, h: 1440, vao: false, inst: false },
    }),
    base({
      id: "local-webkit-routed-q15",
      title: "WebKit, подмена compat, DPR 2, __rdgQuality=1.5",
      browser: "webkit",
      target: "local",
      viewport: desk,
      dpr: 2,
      routeCompat: true,
      quality: 1.5,
      expect: { w: 1920, h: 1080, vao: false, inst: false },
    }),
    base({
      id: "local-webkit-routed-q2",
      title: "WebKit, подмена compat, DPR 2, __rdgQuality=2 (не дефолт)",
      browser: "webkit",
      target: "local",
      viewport: desk,
      dpr: 2,
      routeCompat: true,
      quality: 2,
      expect: { w: 2560, h: 1440, vao: false, inst: false },
    }),
    base({
      id: "local-chromium-routed-q1",
      title: "Chromium, подмена compat, DPR 2, __rdgQuality=1 (Chrome не резать)",
      browser: "chromium",
      target: "local",
      viewport: desk,
      dpr: 2,
      routeCompat: true,
      quality: 1,
      expect: { w: 2560, h: 1440, vao: false, inst: false },
    }),
    base({
      id: "prod-chromium-1280-dpr1",
      title: "Chromium, production, 1280×720, DPR 1",
      browser: "chromium",
      target: "prod",
      viewport: desk,
      dpr: 1,
      expect: { w: 1280, h: 720, vao: false, inst: false },
    }),
    base({
      id: "prod-webkit-1280-dpr1",
      title: "WebKit, production, 1280×720, DPR 1",
      browser: "webkit",
      target: "prod",
      viewport: desk,
      dpr: 1,
      expect: { w: 1280, h: 720, vao: false, inst: false },
    }),
  ];
}

async function runContract(browser, scenario) {
  const t0 = Date.now();
  const context = await browser.newContext({
    viewport: scenario.viewport,
    deviceScaleFactor: scenario.dpr,
  });
  const page = await context.newPage();
  const fails = [];
  try {
    await page.goto("about:blank");
    const native = await page.evaluate(() => window.devicePixelRatio);
    await page.addScriptTag({ path: COMPAT });
    const data = await page.evaluate(() => {
      const desc = Object.getOwnPropertyDescriptor(window, "devicePixelRatio");
      const getter = desc && desc.get;
      const src = getter ? Function.prototype.toString.call(getter) : "";
      const read = () => window.devicePixelRatio;
      const cases = [
        ["q2", 2],
        ["q15", 1.5],
        ["q1", 1],
        ["q3", 3],
        ["qStr", "2"],
      ];
      const reads = { unset: read() };
      for (const [key, value] of cases) {
        window.__rdgQuality = value;
        reads[key] = read();
      }
      window.__rdgQuality = undefined;
      reads.undef = read();
      delete window.__rdgQuality;
      reads.deleted = read();
      return {
        ua: navigator.userAgent,
        vendor: navigator.vendor,
        hasOwnGetter: typeof getter === "function",
        readsLayout: /clientWidth|clientHeight|getBoundingClientRect|offsetWidth|innerWidth/.test(src),
        mentionsCeiling: src.indexOf("webkitDprCeiling") !== -1,
        getterPreview: src.slice(0, 180),
        reads,
      };
    });
    if (!(native > 1)) {
      fails.push(`нативный DPR ${native} не выше 1 — deviceScaleFactor не отличить от потолка`);
    }
    if (data.readsLayout) fails.push("toString геттера содержит чтение layout");
    const apple = scenario.browser === "webkit";
    const expectRead = (label, quality) => {
      const want = apple ? capFor(native, quality) : native;
      const got = data.reads[label];
      if (!nearNum(got, want)) fails.push(`${label}: DPR ${got} ≠ ${want}`);
    };
    if (apple) {
      if (!data.hasOwnGetter) fails.push("на WebKit нет собственного геттера DPR");
      if (!data.mentionsCeiling) fails.push("геттер не вызывает webkitDprCeiling");
    } else if (data.mentionsCeiling) {
      // Свой геттер у window бывает и у Chromium (нативный). Режет compat только наш.
      fails.push("на Chromium геттер DPR подменён compat");
    }
    expectRead("unset", null);
    expectRead("q2", 2);
    expectRead("q15", 1.5);
    expectRead("q1", 1);
    expectRead("q3", 3);
    expectRead("qStr", null);
    expectRead("undef", null);
    expectRead("deleted", null);
    return {
      ...scenario,
      kind: "contract",
      pass: fails.length === 0,
      fails,
      fps: null,
      audioErrors: [],
      blockerErrors: fails.slice(),
      probe: { nativeDpr: native, ...data },
      elapsedMs: Date.now() - t0,
      notes: apple
        ? "пустая страница, исходник app/web/rdg_compat.js, не site/ и не production"
        : "пустая страница: флаг __rdgQuality не должен менять DPR Chromium",
    };
  } finally {
    await context.close();
  }
}

async function runGame(browser, scenario, compatSource) {
  const t0 = Date.now();
  const url = scenario.target === "prod" ? PROD : LOCAL;
  const context = await browser.newContext({
    viewport: scenario.viewport,
    deviceScaleFactor: scenario.dpr,
    hasTouch: scenario.touch,
    serviceWorkers: "block",
  });
  if (scenario.quality != null) {
    await context.addInitScript((q) => {
      window.__rdgQuality = q;
    }, scenario.quality);
  }
  if (scenario.hideExt) {
    await context.addInitScript(() => {
      const hidden = { OES_vertex_array_object: 1, ANGLE_instanced_arrays: 1 };
      function wrap(proto) {
        if (!proto || proto.__rdgQaHide) return;
        const origGet = proto.getExtension;
        const origList = proto.getSupportedExtensions;
        if (typeof origGet === "function") {
          proto.getExtension = function (name) {
            if (hidden[name]) return null;
            return origGet.call(this, name);
          };
        }
        if (typeof origList === "function") {
          proto.getSupportedExtensions = function () {
            const list = origList.call(this);
            if (!list) return list;
            return list.filter((name) => !hidden[name]);
          };
        }
        try { proto.__rdgQaHide = true; } catch (e) {}
      }
      if (typeof WebGLRenderingContext !== "undefined") wrap(WebGLRenderingContext.prototype);
      if (typeof WebGL2RenderingContext !== "undefined") wrap(WebGL2RenderingContext.prototype);
      window.__rdgQaHide = true;
    });
  }
  const page = await context.newPage();
  const consoleErrors = [];
  const warnings = [];
  const dialogs = [];
  const httpErrors = [];
  const scriptOrder = [];
  page.on("console", (msg) => {
    const text = msg.text();
    if (msg.type() === "error") consoleErrors.push(text.slice(0, 400));
    else if (msg.type() === "warning" && warnings.length < 12) warnings.push(text.slice(0, 240));
  });
  page.on("pageerror", (err) => consoleErrors.push(String(err).slice(0, 400)));
  page.on("dialog", async (dialog) => {
    dialogs.push(dialog.message().slice(0, 300));
    await dialog.dismiss();
  });
  page.on("request", (req) => {
    const name = req.url().split("/").pop().split("?")[0];
    if (/^(rdg_compat\.js|mq_js_bundle\.js|rdg_storage\.js|rich-dad-game\.wasm)$/.test(name)) {
      if (!scriptOrder.includes(name)) scriptOrder.push(name);
    }
  });
  page.on("requestfailed", (req) => {
    if (FAVICON_RE.test(req.url())) return;
    if (httpErrors.length < 30) {
      httpErrors.push({ url: req.url().slice(0, 200), error: req.failure()?.errorText || "failed" });
    }
  });
  page.on("response", (res) => {
    if (res.status() < 400 || FAVICON_RE.test(res.url())) return;
    if (httpErrors.length < 30) httpErrors.push({ url: res.url().slice(0, 200), status: res.status() });
  });
  if (scenario.routeCompat) {
    await page.route(/rdg_compat\.js(?:\?.*)?$/, (route) => {
      route.fulfill({
        status: 200,
        contentType: "text/javascript; charset=utf-8",
        body: compatSource,
      });
    });
  }

  const fails = [];
  let probe = null;
  let fps = null;
  let networkIdle = false;
  let finalUrl = null;
  const canvasMs = scenario.target === "prod" ? 90000 : 60000;
  const idleMs = scenario.target === "prod" ? 90000 : 60000;
  try {
    await page.goto(url, { waitUntil: "domcontentloaded", timeout: 120000 });
    finalUrl = page.url();
    await page.waitForFunction(() => {
      const c = document.querySelector("#glcanvas");
      const loader = document.getElementById("loader");
      const hidden = loader && getComputedStyle(loader).display === "none";
      return !!(c && c.width > 0 && c.height > 0 && hidden);
    }, null, { timeout: canvasMs });
    try {
      await page.waitForLoadState("networkidle", { timeout: idleMs });
      networkIdle = true;
    } catch {
      networkIdle = false;
    }
    probe = await page.evaluate(() => {
      const c = document.querySelector("#glcanvas");
      const g = window.__rdgGL || null;
      const desc = Object.getOwnPropertyDescriptor(window, "devicePixelRatio");
      const getter = desc && desc.get;
      let version = null;
      if (g) {
        try { version = String(g.getParameter(0x1F02)); } catch (e) { version = "err"; }
      }
      return {
        canvasW: c ? c.width : 0,
        canvasH: c ? c.height : 0,
        drawingBufferWidth: g ? g.drawingBufferWidth : null,
        drawingBufferHeight: g ? g.drawingBufferHeight : null,
        dpr: window.devicePixelRatio,
        dprCap: window.__rdgDprCap,
        quality: window.__rdgQuality,
        highDpi: window.high_dpi,
        vao: !!(g && g.__rdgVaoPoly),
        inst: !!(g && g.__rdgInstPoly),
        version,
        hideInstalled: !!window.__rdgQaHide,
        getterSrc: getter ? Function.prototype.toString.call(getter).slice(0, 240) : "",
        ua: navigator.userAgent,
        vendor: navigator.vendor,
      };
    });
    if (scenario.sampleFps) {
      const dts = await page.evaluate((ms) => new Promise((resolve) => {
        const samples = [];
        let last = performance.now();
        const t0 = last;
        function frame(now) {
          samples.push(now - last);
          last = now;
          if (now - t0 < ms) requestAnimationFrame(frame);
          else resolve(samples);
        }
        requestAnimationFrame(frame);
      }), SAMPLE_MS);
      fps = summarizeFps(dts);
    }
    if (scenario.routeCompat) {
      const body = await page.evaluate(async () => (await fetch("rdg_compat.js")).text());
      probe.routedHasCeiling = body.includes("function webkitDprCeiling");
      if (!probe.routedHasCeiling) fails.push("подмена rdg_compat.js не отдаёт новый файл");
    }
  } catch (err) {
    fails.push(String(err).split("\n")[0].slice(0, 300));
    try {
      await page.screenshot({ path: `/tmp/monetopolis-webqa-${scenario.id}.png` });
    } catch {
      // скриншот необязателен
    }
  }

  const audioErrors = [];
  const blockerErrors = [];
  for (const text of consoleErrors) {
    if (FAVICON_RE.test(text)) continue;
    if (AUDIO_RE.test(text)) audioErrors.push(text);
    else if (/Failed to load resource/i.test(text)) continue;
    else blockerErrors.push(text);
  }
  if (probe) {
    if (!(probe.canvasW > 0 && probe.canvasH > 0)) fails.push("холст не больше 0");
    if (!probe.highDpi) fails.push("window.high_dpi ложен, dpi_scale не смотрит на DPR");
    if (!near(probe.drawingBufferWidth, scenario.expect.w)) {
      fails.push(`drawingBufferWidth ${probe.drawingBufferWidth} ≠ около ${scenario.expect.w}`);
    }
    if (!near(probe.drawingBufferHeight, scenario.expect.h)) {
      fails.push(`drawingBufferHeight ${probe.drawingBufferHeight} ≠ около ${scenario.expect.h}`);
    }
    if (!!probe.vao !== scenario.expect.vao) fails.push(`__rdgVaoPoly ${probe.vao} ≠ ${scenario.expect.vao}`);
    if (!!probe.inst !== scenario.expect.inst) fails.push(`__rdgInstPoly ${probe.inst} ≠ ${scenario.expect.inst}`);
    if (scenario.browser === "webkit" && scenario.dpr === 1 && probe.drawingBufferWidth >= 2000) {
      fails.push("webkit DPR 1: drawingBufferWidth ушёл к 2560");
    }
    if (scenario.browser === "chromium" && !nearNum(probe.dpr, scenario.dpr) && Math.abs(probe.dpr - scenario.dpr) > 0.05) {
      fails.push(`Chromium DPR ${probe.dpr} ≠ ${scenario.dpr}`);
    }
    if (scenario.hideExt && !probe.hideInstalled) fails.push("init-script missing-extensions не выполнился");
  }
  const compatAt = scriptOrder.indexOf("rdg_compat.js");
  const bundleAt = scriptOrder.indexOf("mq_js_bundle.js");
  if (compatAt === -1 || bundleAt === -1 || compatAt > bundleAt) {
    fails.push(`порядок запросов ${scriptOrder.join(" → ") || "пусто"}`);
  }
  if (dialogs.length) fails.push(`alert: ${dialogs.join(" | ")}`);
  if (httpErrors.length) fails.push(`HTTP/сеть: ${httpErrors.length}`);
  if (blockerErrors.length) fails.push(`ошибки консоли/страницы: ${blockerErrors.length}`);

  const result = {
    ...scenario,
    kind: "game",
    url,
    finalUrl,
    pass: fails.length === 0,
    fails,
    probe,
    fps,
    networkIdle,
    audioErrors,
    blockerErrors,
    warnings,
    dialogs,
    httpErrors,
    scriptOrder,
    elapsedMs: Date.now() - t0,
  };
  if (!result.pass && page) {
    try { await page.screenshot({ path: `/tmp/monetopolis-webqa-${scenario.id}.png` }); } catch { /* нет холста */ }
  }
  await context.close();
  return result;
}

function lineOf(row) {
  const buf = row.kind === "contract" && row.probe
    ? `native=${row.probe.nativeDpr} unset=${row.probe.reads?.unset} q2=${row.probe.reads?.q2} q1.5=${row.probe.reads?.q15}`
    : row.probe && row.probe.drawingBufferWidth != null
      ? `${row.probe.drawingBufferWidth}×${row.probe.drawingBufferHeight} dpr=${row.probe.dpr} vao=${row.probe.vao}`
      : (row.kind === "static" ? row.notes || "" : "нет пробы");
  const fps = row.fps ? `${row.fps.fps_from_avg} (p50 ${row.fps.p50_ms} мс, n=${row.fps.n})` : "не измерялся";
  const audio = row.audioErrors?.length ? ` audio=${row.audioErrors.length}` : "";
  return `${row.pass ? "PASS" : "FAIL"} ${row.id} ${buf} fps=${fps}${audio} ${row.fails?.length ? row.fails.join("; ") : ""}`;
}

async function main() {
  if (PORT === 8765) throw new Error("порт 8765 запрещён");
  const onlyArg = process.argv.indexOf("--only");
  const only = onlyArg >= 0 ? new Set(process.argv[onlyArg + 1].split(",")) : null;
  const compatSource = fs.readFileSync(COMPAT, "utf8");
  const siteCompat = fs.readFileSync(path.join(SITE, "rdg_compat.js"), "utf8");
  let gitRev = "unknown";
  try { gitRev = execSync("git rev-parse HEAD", { cwd: ROOT }).toString().trim(); } catch { /* до коммита останется unknown */ }

  const results = [];
  const staticRow = staticChecks();
  if (!only || only.has(staticRow.id)) {
    results.push(staticRow);
    console.log(lineOf(staticRow));
  }

  if (!(await portFree(PORT))) {
    throw new Error(`порт ${PORT} занят; не использую 8765`);
  }
  const server = startServer();
  const browsers = {};
  try {
    if (!(await waitHttp(`http://127.0.0.1:${PORT}/`))) {
      throw new Error(`статик-сервер не поднялся на ${PORT}: ${server.log()}`);
    }
    const wasmHead = await fetch(`http://127.0.0.1:${PORT}/rich-dad-game.wasm`, { method: "HEAD" });
    const wasmType = wasmHead.headers.get("content-type");

    browsers.chromium = await chromium.launch({ headless: true });
    browsers.webkit = await webkit.launch({ headless: true });

    const contracts = [
      {
        id: "contract-webkit-dpr2",
        title: "Контракт __rdgQuality, WebKit, пустая страница, нативный DPR 2",
        browser: "webkit",
        viewport: { width: 1280, height: 720 },
        dpr: 2,
      },
      {
        id: "contract-chromium-dpr2",
        title: "Контракт __rdgQuality, Chromium, пустая страница, нативный DPR 2",
        browser: "chromium",
        viewport: { width: 1280, height: 720 },
        dpr: 2,
      },
    ];
    for (const scenario of contracts) {
      if (only && !only.has(scenario.id)) continue;
      const row = await runContract(browsers[scenario.browser], scenario);
      results.push(row);
      console.log(lineOf(row));
    }
    for (const scenario of gameScenarios()) {
      if (only && !only.has(scenario.id)) continue;
      let row;
      try {
        row = await runGame(browsers[scenario.browser], scenario, compatSource);
      } catch (err) {
        row = {
          ...scenario,
          kind: "game",
          pass: false,
          fails: [String(err).split("\n")[0].slice(0, 300)],
          fps: null,
          audioErrors: [],
          blockerErrors: [],
        };
      }
      results.push(row);
      console.log(lineOf(row));
    }

    const out = {
      generatedAt: new Date().toISOString(),
      gitRev,
      playwright: pwVersion,
      chromium: browsers.chromium.version(),
      webkit: browsers.webkit.version(),
      host: `${os.platform()} ${os.release()}`,
      port: PORT,
      localUrl: LOCAL,
      prodUrl: PROD,
      wasmContentType: wasmType,
      appCompatSha256: sha256(COMPAT),
      siteCompatSha256: sha256(path.join(SITE, "rdg_compat.js")),
      siteCompatHasQualityFlag: siteCompat.includes("__rdgQuality"),
      perfHarness: "tools/web_perf/run.mjs отсутствует, не вызывался и не копировался",
      notRun: [
        "живой iPhone / мобильный Safari — нет устройства",
        "Chrome Android на устройстве — нет",
        "Safari.app — не запускался, только headless Playwright WebKit",
        "Firefox — браузер не ставился",
        "Brave Shields вживую — не запускался; missing-extensions это симуляция, не Brave",
        "рынок и витрина 96 покупок — не открывались",
      ],
      sample: "rAF 3 с на титуле после networkidle (или после таймаута idle). FPS = 1000/avg, не рынок.",
      results,
    };
    const outDir = path.join(HERE, "results");
    fs.mkdirSync(outDir, { recursive: true });
    const outFile = path.join(outDir, "matrix.json");
    fs.writeFileSync(outFile, JSON.stringify(out, null, 2));
    const failed = results.filter((row) => !row.pass);
    console.log(`wrote ${outFile}`);
    console.log(`${results.length - failed.length}/${results.length} pass`);
    process.exitCode = failed.length ? 1 : 0;
  } finally {
    for (const browser of Object.values(browsers)) {
      try { await browser.close(); } catch { /* уже закрыт */ }
    }
    if (server.child && !server.child.killed) server.child.kill("SIGTERM");
  }
}

main().catch((err) => {
  console.error(err);
  process.exitCode = 1;
});
