/** Квантили и сводка кадров. Чистая математика, без Playwright. */

export function quantile(sorted, q) {
  if (!sorted.length) return null;
  if (sorted.length === 1) return sorted[0];
  const pos = (sorted.length - 1) * q;
  const lo = Math.floor(pos);
  const hi = Math.ceil(pos);
  if (lo === hi) return sorted[lo];
  const t = pos - lo;
  return sorted[lo] * (1 - t) + sorted[hi] * t;
}

export function summarize(values) {
  const xs = values.filter((v) => Number.isFinite(v)).slice().sort((a, b) => a - b);
  if (!xs.length) return { n: 0, avg: null, p50: null, p95: null, max: null };
  const sum = xs.reduce((a, b) => a + b, 0);
  return {
    n: xs.length,
    avg: sum / xs.length,
    p50: quantile(xs, 0.5),
    p95: quantile(xs, 0.95),
    max: xs[xs.length - 1],
  };
}

/** FPS p50 = 1000 / медиана времени кадра (мс). */
export function frameStats(dts) {
  const s = summarize(dts);
  return { ...s, fps: s.p50 != null && s.p50 > 0 ? 1000 / s.p50 : null };
}

export function roundMs(x) {
  if (x == null || !Number.isFinite(x)) return null;
  return Math.round(x * 10) / 10;
}

export function roundFps(x) {
  if (x == null || !Number.isFinite(x)) return null;
  return Math.round(x * 100) / 100;
}

export function round1(x) {
  if (x == null || !Number.isFinite(x)) return null;
  return Math.round(x * 10) / 10;
}
