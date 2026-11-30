/** Классификация Resource Timing. Атласы не смешиваются с прочими ассетами. */

export function emptyKind() {
  return {
    count: 0,
    transferSize: 0,
    encodedBodySize: 0,
    decodedBodySize: 0,
    compressed: 0,
    transferSizeZero: 0,
  };
}

/**
 * boot: boot_* и заставка bg_title (плюс index.json манифеста).
 * scene: остальные файлы в /atlases/ (доска, рынок, здания).
 */
export function kindOf(name, initiator) {
  const u = String(name || '').split('?')[0].toLowerCase();
  if (u.endsWith('.wasm')) return 'wasm';
  if (u.endsWith('.js') || u.endsWith('.mjs')) return 'js';
  if (initiator === 'navigation' || u.endsWith('.html') || /\/$/.test(u)) return 'html';
  if (u.includes('/atlases/')) {
    const base = u.slice(u.lastIndexOf('/') + 1);
    if (base.startsWith('boot_') || base.startsWith('bg_title') || base === 'index.json') return 'atlasBoot';
    return 'atlasScene';
  }
  return 'other';
}

export const KIND_KEYS = ['html', 'js', 'wasm', 'atlasBoot', 'atlasScene', 'other'];

export function blankKinds() {
  return Object.fromEntries(KIND_KEYS.map((k) => [k, emptyKind()]));
}

/** Сумма compressed по всем корзинам. */
export function sumCompressed(kinds) {
  let n = 0;
  for (const k of KIND_KEYS) n += kinds[k]?.compressed || 0;
  return n;
}
