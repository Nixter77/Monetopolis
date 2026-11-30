/**
 * Локальный статический сервер site/ с gzip -9.
 * PNG не жмём: gzip их почти не уменьшает и только жжёт CPU на старте.
 * wasm/js/html/wav и прочий текст — gzip -9, если архив меньше сырого тела.
 */
import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';
import zlib from 'node:zlib';
import { fileURLToPath } from 'node:url';

/** Сырой wasm `site/rich-dad-game.wasm` на c2a917d. Не размер production main. */
export const WASM_RAW_BYTES = 1083488;
export const DEFAULT_PORT = 8765;

const MIME = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.mjs': 'text/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.json': 'application/json',
  '.wasm': 'application/wasm',
  '.png': 'image/png',
  '.jpg': 'image/jpeg',
  '.jpeg': 'image/jpeg',
  '.webp': 'image/webp',
  '.svg': 'image/svg+xml',
  '.wav': 'audio/wav',
  '.ogg': 'audio/ogg',
  '.txt': 'text/plain; charset=utf-8',
  '.ico': 'image/x-icon',
};

const GZIP_EXT = new Set(['.html', '.js', '.mjs', '.css', '.json', '.wasm', '.svg', '.wav', '.txt']);

export function repoRoot() {
  return path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
}

export function defaultSiteDir() {
  return path.join(repoRoot(), 'site');
}

function mimeOf(file) {
  return MIME[path.extname(file).toLowerCase()] || 'application/octet-stream';
}

function walk(dir, root, out) {
  for (const name of fs.readdirSync(dir)) {
    const abs = path.join(dir, name);
    const st = fs.statSync(abs);
    if (st.isDirectory()) {
      walk(abs, root, out);
      continue;
    }
    if (!st.isFile()) continue;
    const rel = `/${path.relative(root, abs).split(path.sep).join('/')}`;
    const raw = fs.readFileSync(abs);
    const ext = path.extname(abs).toLowerCase();
    let gz = null;
    if (GZIP_EXT.has(ext) && raw.length > 0) {
      const packed = zlib.gzipSync(raw, { level: 9 });
      if (packed.length + 16 < raw.length) gz = packed;
    }
    out.set(rel, { raw, gz, type: mimeOf(abs), bytes: raw.length });
  }
}

export function loadSite(siteDir) {
  const root = path.resolve(siteDir);
  const wasm = path.join(root, 'rich-dad-game.wasm');
  if (!fs.existsSync(wasm)) throw new Error(`нет ${wasm}`);
  const size = fs.statSync(wasm).size;
  // По умолчанию сервер принимает только wasm этого снимка (c2a917d, 1_083_488).
  // WEB_PERF_ALLOW_REBUILD=1 — замер уже пересобранного site/ интеграции.
  if (process.env.WEB_PERF_ALLOW_REBUILD !== '1' && size !== WASM_RAW_BYTES) {
    throw new Error(`rich-dad-game.wasm = ${size} байт, ожидалось ${WASM_RAW_BYTES} (c2a917d). Не пересобирайте site/ и не запускайте app/build.sh. Для замера новой сборки: WEB_PERF_ALLOW_REBUILD=1.`);
  }
  const files = new Map();
  walk(root, root, files);
  if (!files.has('/index.html')) throw new Error(`нет index.html в ${root}`);
  const wasmEntry = files.get('/rich-dad-game.wasm');
  return {
    root,
    files,
    wasmRaw: wasmEntry.bytes,
    wasmGzip: wasmEntry.gz ? wasmEntry.gz.length : null,
  };
}

function safeKey(urlPath) {
  let p = decodeURIComponent(urlPath.split('?')[0]);
  if (p.endsWith('/')) p += 'index.html';
  if (p === '') p = '/index.html';
  const norm = path.posix.normalize(p);
  if (!norm.startsWith('/') || norm.includes('\0') || norm.split('/').includes('..')) return null;
  return norm;
}

export function startGzipServer(siteDir, port = DEFAULT_PORT, host = '127.0.0.1') {
  const site = loadSite(siteDir);
  const server = http.createServer((req, res) => {
    const key = safeKey(req.url || '/');
    const file = key && site.files.get(key);
    if (!file) {
      res.writeHead(404, { 'Content-Type': 'text/plain; charset=utf-8', 'Cache-Control': 'no-store' });
      res.end('not found');
      return;
    }
    const ae = String(req.headers['accept-encoding'] || '');
    const useGz = file.gz && ae.includes('gzip');
    const body = useGz ? file.gz : file.raw;
    const headers = {
      'Content-Type': file.type,
      'Content-Length': body.length,
      'Cache-Control': 'no-store',
      'Timing-Allow-Origin': '*',
      'Access-Control-Allow-Origin': '*',
      Vary: 'Accept-Encoding',
    };
    if (useGz) headers['Content-Encoding'] = 'gzip';
    res.writeHead(200, headers);
    res.end(body);
  });
  return new Promise((resolve, reject) => {
    server.once('error', reject);
    server.listen(port, host, () => {
      resolve({
        server,
        site,
        url: `http://${host}:${port}/`,
        close: () => new Promise((res) => server.close(() => res())),
      });
    });
  });
}
