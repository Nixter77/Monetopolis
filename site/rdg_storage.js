// Плагин localStorage и диалогов экспорта/импорта для miniquad (подключать ПОСЛЕ mq_js_bundle.js и ДО load(...)).
// Rust-сторона: app/src/ui/storage.rs. Использует глобальные wasm_memory и UTF8ToString из бундла.
// Если Shields / приватный режим блокируют localStorage — пишем во временную память (сессия не падает).
(function () {
  var pending = null;
  var mem = {};
  var stash = {};
  var lsOk = true;
  try {
    var probe = "__rdg_ls_probe__";
    localStorage.setItem(probe, "1");
    localStorage.removeItem(probe);
  } catch (e) { lsOk = false; console.warn("rdg_storage: localStorage недоступен, используем память сессии", e); }

  function storageSet(k, v) {
    delete stash[k];
    if (lsOk) {
      try { localStorage.setItem(k, v); delete mem[k]; return true; } catch (e) { console.warn("rdg_storage_set", e); }
    }
    mem[k] = v;
    return false;
  }
  function flushStash() {
    var k;
    for (k in stash) {
      if (!Object.prototype.hasOwnProperty.call(stash, k)) continue;
      storageSet(k, stash[k]);
    }
    stash = {};
  }
  function storageGet(k) {
    if (Object.prototype.hasOwnProperty.call(mem, k)) return mem[k];
    if (lsOk) {
      try { return localStorage.getItem(k); } catch (e) { lsOk = false; console.warn("rdg_storage_get", e); }
    }
    return null;
  }
  function storageRemove(k) {
    delete stash[k];
    delete mem[k];
    if (lsOk) {
      try { localStorage.removeItem(k); } catch (e) {}
    }
  }

  function register_plugin(importObject) {
    importObject.env.rdg_storage_set = function (kp, kl, vp, vl) {
      return storageSet(UTF8ToString(kp, kl), UTF8ToString(vp, vl)) ? 1 : 0;
    };
    importObject.env.rdg_storage_len = function (kp, kl) {
      var v = storageGet(UTF8ToString(kp, kl));
      if (v === null || v === undefined) { pending = null; return -1; }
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
      storageRemove(UTF8ToString(kp, kl));
    };
    // Не пишет сразу: кадр flush_storage откладывает запись. pagehide/visibility забирают stash.
    importObject.env.rdg_storage_stash = function (kp, kl, vp, vl) {
      stash[UTF8ToString(kp, kl)] = UTF8ToString(vp, vl);
    };
    importObject.env.rdg_ui_ready = function () {
      try { window.__rdgGameReady = true; } catch (e) {}
      if (typeof window.__rdgMarkGameReady === "function") {
        window.__rdgMarkGameReady();
        return;
      }
      var el = document.getElementById("loader");
      if (el) { el.style.display = "none"; }
    };
    importObject.env.rdg_load_progress = function (done, total, phase) {
      if (typeof window.__rdgAssetProgress === "function") {
        window.__rdgAssetProgress(done, total, phase);
      }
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

    // Надёжная загрузка файлов: onerror/timeout, без повторного file_loaded (иначе panic в miniquad).
    importObject.env.fs_load_file = function (ptr, len) {
      var url = UTF8ToString(ptr, len);
      var id = FS.unique_id;
      FS.unique_id += 1;
      var done = false;
      function finish(buf) {
        if (done) return;
        done = true;
        FS.loaded_files[id] = buf;
        try { wasm_exports.file_loaded(id); } catch (e) { console.warn("file_loaded", e); }
      }
      try {
        var xhr = new XMLHttpRequest();
        xhr.open("GET", url, true);
        xhr.responseType = "arraybuffer";
        xhr.timeout = 12000;
        xhr.onreadystatechange = function () {
          if (xhr.readyState !== 4) return;
          if (xhr.status === 200 && xhr.response) finish(new Uint8Array(xhr.response));
          else finish(null);
        };
        xhr.onerror = function () { finish(null); };
        xhr.ontimeout = function () { finish(null); };
        xhr.send();
      } catch (e) {
        console.warn("fs_load_file", url, e);
        setTimeout(function () { finish(null); }, 0);
      }
      return id;
    };
  }
  miniquad_add_plugin({ register_plugin: register_plugin, version: 1, name: "rdg_storage" });
  window.addEventListener("pagehide", flushStash);
  window.addEventListener("freeze", flushStash);
  document.addEventListener("visibilitychange", function () {
    if (document.visibilityState === "hidden") flushStash();
  });
})();
