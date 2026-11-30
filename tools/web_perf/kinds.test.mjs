import test from 'node:test';
import assert from 'node:assert/strict';
import { isBlackFrame } from './colors.mjs';
import { kindOf } from './kinds.mjs';
import { isSwiftShader } from './scenario.mjs';

test('kindOf делит wasm, boot и сцену', () => {
  assert.equal(kindOf('http://127.0.0.1/rich-dad-game.wasm', 'script'), 'wasm');
  assert.equal(kindOf('http://127.0.0.1/index.html', 'navigation'), 'html');
  assert.equal(kindOf('http://127.0.0.1/rdg_boot.js', 'script'), 'js');
  assert.equal(kindOf('http://127.0.0.1/assets/atlases/boot_ui.png', 'img'), 'atlasBoot');
  assert.equal(kindOf('http://127.0.0.1/assets/atlases/bg_title.png', 'img'), 'atlasBoot');
  assert.equal(kindOf('http://127.0.0.1/assets/atlases/buildings_t1.png', 'img'), 'atlasScene');
  assert.equal(kindOf('http://127.0.0.1/assets/atlases/bg_market.png', 'img'), 'atlasScene');
  assert.equal(kindOf('http://127.0.0.1/assets/sfx/click.wav', 'audio'), 'other');
});

test('чёрный кадр не путает с #121826', () => {
  const black = Buffer.alloc(64, 0);
  assert.equal(isBlackFrame(black), true);
  const loader = Buffer.alloc(64);
  for (let i = 0; i < loader.length; i += 4) {
    loader[i] = 18;
    loader[i + 1] = 24;
    loader[i + 2] = 38;
    loader[i + 3] = 255;
  }
  assert.equal(isBlackFrame(loader), false);
  assert.equal(isBlackFrame(Buffer.alloc(0)), false);
});

test('SwiftShader по строке рендерера', () => {
  assert.equal(isSwiftShader('ANGLE (Google, Vulkan 1.3.0 (SwiftShader Device (Subzero)), SwiftShader driver)'), true);
  assert.equal(isSwiftShader('ANGLE (Intel, Metal Renderer)'), false);
});
