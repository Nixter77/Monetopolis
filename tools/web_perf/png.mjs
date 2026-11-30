/** Минимальный декодер PNG 8-bit RGB/RGBA без интерлейса. Скриншоты Playwright такие. */
import zlib from 'node:zlib';

function paeth(a, b, c) {
  const p = a + b - c;
  const pa = Math.abs(p - a);
  const pb = Math.abs(p - b);
  const pc = Math.abs(p - c);
  if (pa <= pb && pa <= pc) return a;
  if (pb <= pc) return b;
  return c;
}

export function decodePng(buf) {
  const b = Buffer.isBuffer(buf) ? buf : Buffer.from(buf);
  if (b.length < 8 || b.toString('ascii', 1, 4) !== 'PNG') {
    throw new Error('не PNG');
  }
  let o = 8;
  let width = 0;
  let height = 0;
  let bitDepth = 0;
  let colorType = 0;
  let interlace = 0;
  const idat = [];
  while (o + 8 <= b.length) {
    const len = b.readUInt32BE(o);
    o += 4;
    const type = b.toString('ascii', o, o + 4);
    o += 4;
    const data = b.subarray(o, o + len);
    o += len + 4;
    if (type === 'IHDR') {
      width = data.readUInt32BE(0);
      height = data.readUInt32BE(4);
      bitDepth = data[8];
      colorType = data[9];
      interlace = data[12];
    } else if (type === 'IDAT') {
      idat.push(data);
    } else if (type === 'IEND') {
      break;
    }
  }
  if (interlace !== 0) throw new Error('PNG с интерлейсом не поддержан');
  if (bitDepth !== 8 || (colorType !== 2 && colorType !== 6)) {
    throw new Error(`PNG ${bitDepth}/${colorType} не поддержан`);
  }
  const channels = colorType === 6 ? 4 : 3;
  const stride = width * channels;
  const inflated = zlib.inflateSync(Buffer.concat(idat));
  const rows = [];
  let p = 0;
  for (let y = 0; y < height; y++) {
    const filter = inflated[p++];
    const row = Buffer.alloc(stride);
    const prev = y > 0 ? rows[y - 1] : null;
    for (let x = 0; x < stride; x++) {
      const v = inflated[p++];
      const left = x >= channels ? row[x - channels] : 0;
      const up = prev ? prev[x] : 0;
      const ul = prev && x >= channels ? prev[x - channels] : 0;
      let outb = v;
      if (filter === 1) outb = (v + left) & 255;
      else if (filter === 2) outb = (v + up) & 255;
      else if (filter === 3) outb = (v + ((left + up) >> 1)) & 255;
      else if (filter === 4) outb = (v + paeth(left, up, ul)) & 255;
      else if (filter !== 0) throw new Error(`фильтр PNG ${filter}`);
      row[x] = outb;
    }
    rows.push(row);
  }
  const rgba = Buffer.alloc(width * height * 4);
  for (let y = 0; y < height; y++) {
    const row = rows[y];
    for (let x = 0; x < width; x++) {
      const s = x * channels;
      const d = (y * width + x) * 4;
      rgba[d] = row[s];
      rgba[d + 1] = row[s + 1];
      rgba[d + 2] = row[s + 2];
      rgba[d + 3] = channels === 4 ? row[s + 3] : 255;
    }
  }
  return { width, height, data: rgba };
}
