/** Letterbox как View в app/src/ui/mod.rs: логические 1280×720. */

export const LOGIC_W = 1280;
export const LOGIC_H = 720;

export function letterbox(clientW, clientH, logicW = LOGIC_W, logicH = LOGIC_H) {
  const s = Math.min(clientW / logicW, clientH / logicH);
  const ox = (clientW - logicW * s) / 2;
  const oy = (clientH - logicH * s) / 2;
  return { s, ox, oy };
}

/**
 * CSS-клик относительно вьюпорта: canvasBox + (ox + logical * s).
 * clientW/clientH — clientWidth/clientHeight холста, не window.
 */
export function logicalToViewport(box, clientW, clientH, lx, ly) {
  const { s, ox, oy } = letterbox(clientW, clientH);
  return {
    x: box.x + ox + lx * s,
    y: box.y + oy + ly * s,
    s,
    ox,
    oy,
  };
}

/** Прямоугольник в CSS-пикселях вьюпорта, обрезанный по viewport. */
export function logicalRectToClip(box, clientW, clientH, lx, ly, lw, lh, viewportW = LOGIC_W, viewportH = LOGIC_H) {
  const p = logicalToViewport(box, clientW, clientH, lx, ly);
  let x = p.x;
  let y = p.y;
  let width = Math.max(1, lw * p.s);
  let height = Math.max(1, lh * p.s);
  if (x < 0) {
    width += x;
    x = 0;
  }
  if (y < 0) {
    height += y;
    y = 0;
  }
  if (x + width > viewportW) width = Math.max(1, viewportW - x);
  if (y + height > viewportH) height = Math.max(1, viewportH - y);
  return {
    x: Math.round(x),
    y: Math.round(y),
    width: Math.max(1, Math.round(width)),
    height: Math.max(1, Math.round(height)),
  };
}
