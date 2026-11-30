import test from 'node:test';
import assert from 'node:assert/strict';
import { letterbox, logicalToViewport } from './letterbox.mjs';

test('1280×720 без полей, клик совпадает с логической точкой', () => {
  const box = { x: 0, y: 0 };
  const v = letterbox(1280, 720);
  assert.equal(v.s, 1);
  assert.equal(v.ox, 0);
  assert.equal(v.oy, 0);
  const p = logicalToViewport(box, 1280, 720, 640, 346);
  assert.equal(p.x, 640);
  assert.equal(p.y, 346);
});

test('узкое окно даёт letterbox сверху и снизу', () => {
  const v = letterbox(640, 720);
  assert.equal(v.s, 0.5);
  assert.equal(v.ox, 0);
  assert.equal(v.oy, (720 - 720 * 0.5) / 2);
  const p = logicalToViewport({ x: 10, y: 20 }, 640, 720, 100, 200);
  assert.equal(p.x, 10 + 0 + 100 * 0.5);
  assert.equal(p.y, 20 + v.oy + 200 * 0.5);
});
