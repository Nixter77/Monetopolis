/**
 * Один вход harness:
 *   node tools/web_perf/run.mjs --url <URL> --out <dir>
 *     [--browser chromium|webkit|firefox] [--dpr 1|2]
 *     [--network online|30mbps] [--shields off|missing-extensions]
 *
 * URL http://127.0.0.1:8765/ поднимает gzip-сервер на уже собранном site/.
 */
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { runScenario } from './scenario.mjs';
import { defaultSiteDir, startGzipServer } from './server.mjs';

function parse(argv) {
  const o = { browser: 'chromium', dpr: 1, network: 'online', shields: 'off' };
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
    else if (a === '--help' || a === '-h') o.help = true;
    else throw new Error(`неизвестный аргумент ${a}`);
  }
  return o;
}

function usage() {
  return `usage: node tools/web_perf/run.mjs --url <URL> --out <dir> [--browser chromium|webkit|firefox] [--dpr 1|2] [--network online|30mbps] [--shields off|missing-extensions]\n`;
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

export async function main(argv = process.argv) {
  const args = parse(argv);
  if (args.help || !args.url || !args.out) {
    process.stderr.write(usage());
    return args.help ? 0 : 2;
  }
  if (!['chromium', 'webkit', 'firefox'].includes(args.browser)) throw new Error(`--browser ${args.browser}`);
  if (![1, 2].includes(args.dpr)) throw new Error('--dpr только 1 или 2');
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
    const run = await runScenario({
      url: args.url,
      browser: args.browser,
      dpr: args.dpr,
      network: args.network,
      shields: args.shields,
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
