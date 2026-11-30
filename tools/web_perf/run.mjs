/**
 * Один вход harness:
 *   node tools/web_perf/run.mjs --url <URL> --out <dir>
 *     [--browser chromium|webkit|firefox] [--dpr 1|2]
 *     [--network online|30mbps] [--shields off|missing-extensions]
 *
 * URL http://127.0.0.1:8765/ поднимает gzip-сервер на уже собранном site/.
 */
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { execSync } from 'node:child_process';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';
import { runScenario } from './scenario.mjs';
import { defaultSiteDir, repoRoot, startGzipServer } from './server.mjs';
import { PROFILES, renderBaseline } from './report.mjs';

function parse(argv) {
  const o = { browser: 'chromium', dpr: 1, network: 'online', shields: 'off', pass: 'fps' };
  for (let i = 2; i < argv.length; i++) {
    const a = argv[i];
    const nxt = () => {
      const v = argv[++i];
      if (v == null || v.startsWith('--')) throw new Error(`нет значения у ${a}`);
      return v;
    };
    if (a === '--url') o.url = nxt();
    else if (a === '--out') o.out = nxt();
    else if (a === '--browser') o.browser = nxt();
    else if (a === '--dpr') o.dpr = Number(nxt());
    else if (a === '--network') o.network = nxt();
    else if (a === '--shields') o.shields = nxt();
    else if (a === '--pass') o.pass = nxt();
    else if (a === '--viewport') {
      const v = nxt();
      const m = /^(\d+)x(\d+)$/.exec(v);
      if (!m) throw new Error('--viewport WxH');
      o.viewport = { width: Number(m[1]), height: Number(m[2]) };
    } else if (a === '--matrix') o.matrix = true;
    else if (a === '--only') o.only = nxt().split(',').map((s) => s.trim()).filter(Boolean);
    else if (a === '--help' || a === '-h') o.help = true;
    else throw new Error(`неизвестный аргумент ${a}`);
  }
  return o;
}

function usage() {
  return `usage: node tools/web_perf/run.mjs --url <URL> --out <dir> [--matrix]\n       [--browser chromium|webkit|firefox] [--dpr 1|2] [--viewport WxH] [--pass fps|black]\n       [--network online|30mbps] [--shields off|missing-extensions]\n`;
}

function isDirect() {
  const entry = process.argv[1] ? path.resolve(process.argv[1]) : '';
  const self = path.resolve(fileURLToPath(import.meta.url));
  return entry === self;
}

function wantsLocalServer(url) {
  const u = new URL(url);
  const host = u.hostname === '127.0.0.1' || u.hostname === 'localhost';
  return host && u.port === '8765';
}

function machineInfo() {
  let macos = null;
  try {
    macos = execSync('sw_vers -productVersion', { encoding: 'utf8' }).trim();
  } catch { /* не macOS */ }
  const cpu = os.cpus()[0];
  return {
    platform: os.platform(),
    release: os.release(),
    arch: os.arch(),
    cpu: cpu ? cpu.model : null,
    macos,
  };
}

function gitHead() {
  try {
    return execSync('git rev-parse HEAD', { cwd: repoRoot(), encoding: 'utf8' }).trim();
  } catch {
    return null;
  }
}

function siteMeta(server) {
  if (!server) return null;
  let rawBytes = 0;
  for (const file of server.site.files.values()) rawBytes += file.bytes;
  return {
    wasmRaw: server.site.wasmRaw,
    wasmGzip9: server.site.wasmGzip,
    files: server.site.files.size,
    rawBytes,
  };
}

function failedRun(profile, url, err) {
  const message = String(err && err.stack ? err.stack : err);
  const pass = profile.pass === 'black' ? `black${profile.delayMs || 150}` : 'fps';
  return {
    schemaVersion: 2,
    id: profile.id,
    error: message,
    url,
    profile: {
      browser: profile.browser,
      viewport: profile.viewport,
      dpr: profile.dpr,
      network: 'online',
      shieldsSim: 'off',
      pass,
      delayMs: profile.delayMs || 0,
      networkApplied: true,
    },
    playableMs: null,
    canvasMs: null,
    titleFrame: null,
    boardFrame: null,
    marketFrame: null,
    wasmRequests: null,
    blackFrames: null,
    cap: null,
    gpu: null,
    console: { errors: [], warnings: [], pageerrors: [], failed: [], webgl: [] },
    notes: [message.split('\n')[0]],
  };
}

async function runMatrix(args, server, extraNotes) {
  const runs = [];
  let failed = 0;
  const profiles = args.only && args.only.length
    ? PROFILES.filter((p) => args.only.includes(p.id))
    : PROFILES;
  if (args.only && profiles.length !== args.only.length) {
    const known = new Set(PROFILES.map((p) => p.id));
    const missing = args.only.filter((id) => !known.has(id));
    throw new Error(`неизвестный профиль: ${missing.join(', ')}`);
  }
  for (const profile of profiles) {
    process.stderr.write(`[web-perf] матрица ${profile.id}\n`);
    try {
      const run = await runScenario({
        url: args.url,
        browser: profile.browser,
        dpr: profile.dpr,
        network: 'online',
        shields: 'off',
        pass: profile.pass,
        delayMs: profile.delayMs,
        viewport: profile.viewport,
        outDir: path.join(args.out, profile.id),
        extraNotes: [...extraNotes],
      });
      run.id = profile.id;
      runs.push(run);
      process.stderr.write(`[web-perf] готово ${profile.id} playable=${run.playableMs} fps=${run.titleFrame && run.titleFrame.fps} wasm=${run.wasmRequests} black=${run.blackFrames && run.blackFrames.black}\n`);
    } catch (err) {
      failed += 1;
      const message = err && err.stack ? err.stack : String(err);
      process.stderr.write(`[web-perf] сбой ${profile.id}: ${message}\n`);
      runs.push(failedRun(profile, args.url, err));
    }
  }
  const require = createRequire(import.meta.url);
  let playwrightVersion = null;
  try {
    playwrightVersion = require('playwright/package.json').version;
  } catch { /* нет пакета */ }
  const sha = gitHead();
  const browsers = {};
  for (const run of runs) {
    if (run.browserVersion && run.profile && !browsers[run.profile.browser]) {
      browsers[run.profile.browser] = run.browserVersion;
    }
  }
  const doc = {
    schemaVersion: 2,
    id: sha ? sha.slice(0, 7) : 'unknown',
    git: sha,
    measuredAt: new Date().toISOString(),
    url: args.url,
    machine: machineInfo(),
    node: process.version,
    playwright: playwrightVersion,
    browsers,
    site: siteMeta(server),
    runs,
  };
  const short = doc.id;
  const jsonPath = path.join(args.out, `${short}.json`);
  const mdPath = path.join(args.out, `${short}.md`);
  fs.writeFileSync(jsonPath, `${JSON.stringify(doc, null, 2)}\n`);
  fs.writeFileSync(mdPath, renderBaseline(doc));
  process.stdout.write(`${jsonPath}\n${mdPath}\n`);
  return failed ? 1 : 0;
}

export async function main(argv = process.argv) {
  const args = parse(argv);
  if (args.help || !args.url || !args.out) {
    process.stderr.write(usage());
    return args.help ? 0 : 2;
  }
  if (!args.matrix && !['chromium', 'webkit', 'firefox'].includes(args.browser)) throw new Error(`--browser ${args.browser}`);
  if (!args.matrix && ![1, 2].includes(args.dpr)) throw new Error('--dpr только 1 или 2');
  if (!['fps', 'black'].includes(args.pass)) throw new Error('--pass fps|black');
  if (!['online', '30mbps'].includes(args.network)) throw new Error('--network online|30mbps');
  if (!['off', 'missing-extensions'].includes(args.shields)) throw new Error('--shields off|missing-extensions');

  fs.mkdirSync(args.out, { recursive: true });
  let server = null;
  const extraNotes = [];
  try {
    if (wantsLocalServer(args.url)) {
      server = await startGzipServer(defaultSiteDir(), 8765, '127.0.0.1');
      extraNotes.push(`localhost gzip-9: wasm raw ${server.site.wasmRaw}, gzip ${server.site.wasmGzip} байт; PNG без gzip (не уменьшаются)`);
      process.stderr.write(`[web-perf] сервер ${server.url} файлов ${server.site.files.size}\n`);
    }
    if (args.matrix) {
      const code = await runMatrix(args, server, extraNotes);
      return code;
    }
    const run = await runScenario({
      url: args.url,
      browser: args.browser,
      dpr: args.dpr,
      network: args.network,
      shields: args.shields,
      pass: args.pass,
      viewport: args.viewport,
      outDir: args.out,
      extraNotes,
    });
    const file = path.join(args.out, 'run.json');
    fs.writeFileSync(file, `${JSON.stringify(run, null, 2)}\n`);
    process.stdout.write(`${file}\n`);
    process.stderr.write(`[web-perf] playableMs=${run.playableMs} fps=${run.titleFrame && run.titleFrame.fps} buffer=${run.titleFrame && run.titleFrame.drawingBufferWidth}x${run.titleFrame && run.titleFrame.drawingBufferHeight}\n`);
    return 0;
  } finally {
    if (server) await server.close();
  }
}

if (isDirect()) {
  main().then((code) => process.exit(code)).catch((err) => {
    process.stderr.write(`[web-perf] ${err && err.stack ? err.stack : err}\n`);
    process.exit(1);
  });
}
