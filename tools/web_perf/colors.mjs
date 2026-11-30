/** Классификация маленьких патчей скриншота. Пороги — под палитру UI, не под «примерно жёлтое». */

export function dist(r, g, b, R, G, B) {
  const dr = r - R;
  const dg = g - G;
  const db = b - B;
  return Math.sqrt(dr * dr + dg * dg + db * db);
}

export const PAL = {
  gold: [242, 193, 78],
  blue: [58, 134, 255],
  paper: [244, 241, 222],
  paperWarm: [253, 246, 227],
  ink: [43, 45, 66],
  green: [129, 178, 154],
  navy: [23, 34, 54],
};

const TOL = {
  gold: 56,
  blue: 58,
  paper: 42,
  paperWarm: 42,
  ink: 40,
  green: 52,
  navy: 40,
};

export function analyzeRgba(data) {
  const keys = Object.keys(PAL);
  const hits = Object.fromEntries(keys.map((k) => [k, 0]));
  let n = 0;
  let sr = 0;
  let sg = 0;
  let sb = 0;
  for (let i = 0; i < data.length; i += 4) {
    const r = data[i];
    const g = data[i + 1];
    const b = data[i + 2];
    n += 1;
    sr += r;
    sg += g;
    sb += b;
    for (const k of keys) {
      const [R, G, B] = PAL[k];
      if (dist(r, g, b, R, G, B) <= TOL[k]) hits[k] += 1;
    }
  }
  const out = {
    n,
    mean: n ? { r: sr / n, g: sg / n, b: sb / n } : { r: 0, g: 0, b: 0 },
  };
  for (const k of keys) out[k] = n ? hits[k] / n : 0;
  return out;
}

export function luma(sample) {
  const m = sample.mean;
  return 0.2126 * m.r + 0.7152 * m.g + 0.0722 * m.b;
}

/** Боковая золотая кромка плашки «Нажмите, чтобы начать». */
export function isGoldPlaque(sample) {
  return sample.gold >= 0.28 && sample.mean.r > 120 && sample.mean.g > 80 && sample.mean.b < 160;
}

/**
 * «Новая игра»: кромка #3A86FF, заливка светлая (бумага), не тёмные чернила заставки.
 * Центр кнопки — бумага, не синий; синий проверяется на кромке.
 */
export function isNewGameButton(border, center) {
  const light = center.paper >= 0.12 || center.paperWarm >= 0.12 || (center.mean.r > 190 && center.mean.g > 180 && center.mean.b > 150);
  return border.blue >= 0.15 && light && center.ink < 0.55;
}

/** Первая «Выбрать» (курьер) — заливка #81B29A. */
export function isChooseCourier(sample) {
  return sample.green >= 0.2 && sample.mean.g > 130 && sample.mean.g >= sample.mean.r;
}

/**
 * Шапка рынка — сплошной #172236.
 * Верх главного экрана темнее лужайки, но заметно светлее этой плашки:
 * ложное «уже рынок» срывает клики «Назад».
 */
export function isMarketHeader(sample) {
  const m = sample.mean;
  // Шапка #172236. Виньетка тира (α 0.10) осветляет её примерно до rgb(42,53,73).
  // Верх главной — небо, не эта плашка: ложное «уже рынок» срывает «Назад».
  return m.r < 58 && m.g < 72 && m.b < 96 && m.b + 8 > m.r && sample.navy >= 0.55;
}

/**
 * Чёрный кадр: почти все пиксели около (0,0,0).
 * Фон лоадера #121826 (18,24,38) сюда не попадает.
 * Пустой буфер — не кадр.
 */
export function blackFraction(data) {
  if (!data || data.length < 16) return 0;
  let n = 0;
  let black = 0;
  const step = data.length > 256 * 4 ? 16 : 4;
  for (let i = 0; i + 2 < data.length; i += step) {
    n += 1;
    if (data[i] < 8 && data[i + 1] < 8 && data[i + 2] < 8) black += 1;
  }
  return n ? black / n : 0;
}

export function isBlackFrame(data) {
  return blackFraction(data) >= 0.9;
}

/** Доля пикселей, которые заметно отличаются. Мелкий шум анимации не считается. */
export function diffRatio(a, b) {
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
