// Плагин localStorage и диалогов экспорта/импорта для miniquad (подключать ПОСЛЕ mq_js_bundle.js и ДО load(...)).
// Rust-сторона: app/src/ui/storage.rs. Использует глобальные wasm_memory и UTF8ToString из бундла.
(function () {
  var pending = null;
  function register_plugin(importObject) {
    importObject.env.rdg_storage_set = function (kp, kl, vp, vl) {
      try { localStorage.setItem(UTF8ToString(kp, kl), UTF8ToString(vp, vl)); return 1; } catch (e) { console.warn("rdg_storage_set", e); return 0; }
    };
    importObject.env.rdg_storage_len = function (kp, kl) {
      var v = null;
      try { v = localStorage.getItem(UTF8ToString(kp, kl)); } catch (e) { v = null; }
      if (v === null) { pending = null; return -1; }
      pending = new TextEncoder().encode(v);
      return pending.length;
    };
    importObject.env.rdg_storage_take = function (dst, cap) {
      if (!pending) return 0;
      var n = Math.min(cap, pending.length);
      new Uint8Array(wasm_memory.buffer, dst, n).set(pending.subarray(0, n));
      pending = null;
      return n;
    };
    importObject.env.rdg_storage_remove = function (kp, kl) {
      try { localStorage.removeItem(UTF8ToString(kp, kl)); } catch (e) {}
    };
    importObject.env.rdg_ui_ready = function () {
      var el = document.getElementById("loader");
      if (el) { el.style.display = "none"; }
    };
    importObject.env.rdg_prompt_export = function (vp, vl) {
      try {
        var code = UTF8ToString(vp, vl);
        if (navigator.clipboard && navigator.clipboard.writeText) {
          navigator.clipboard.writeText(code).catch(function () {});
        }
        window.prompt("Код сохранения (скопируйте Ctrl+C / Cmd+C):", code);
        return 1;
      } catch (e) { return 0; }
    };
    importObject.env.rdg_prompt_import = function () {
      try {
        var v = window.prompt("Вставьте код сохранения (base64):");
        if (!v) { pending = null; return -1; }
        pending = new TextEncoder().encode(v.trim());
        return pending.length;
      } catch (e) { pending = null; return -1; }
    };
  }
  miniquad_add_plugin({ register_plugin: register_plugin, version: 1, name: "rdg_storage" });
})();
