// Старт wasm для miniquad: streaming instantiate + прогресс.
// Подключать ПОСЛЕ mq_js_bundle.js и rdg_storage.js и ДО вызова load("rich-dad-game.wasm").
// Бандл не переписываем: если load уже есть, подменяем его и аккуратно fetch / compileStreaming.
// Глобальный load(url) остаётся точкой входа. При сбое — исходный load бандла.
(function () {
  "use strict";

  var BUNDLE_VERSION = 2;
  // Последний известный размер тела wasm (для wasm-ready, даже без Content-Length).
  var xfer = { loaded: 0, total: 0 };

  function emit(phase, loaded, total) {
    var payload = {
      phase: phase,
      loaded: loaded > 0 ? loaded : 0,
      total: total > 0 ? total : 0
    };
    var cb = window.__rdgBootProgress;
    if (typeof cb === "function") {
      try { cb(payload); } catch (err) { console.warn("rdg_boot progress", err); }
    }
  }

  function isWasmUrl(input) {
    var url = "";
    if (typeof input === "string") url = input;
    else if (input && typeof input.url === "string") url = input.url;
    return /\.wasm(?:$|[?#])/i.test(url);
  }

  function contentLength(res) {
    var n = parseInt(res.headers.get("Content-Length") || "0", 10);
    return n > 0 ? n : 0;
  }

  function mimeOf(res) {
    return (res.headers.get("Content-Type") || "").split(";")[0].trim().toLowerCase();
  }

  // Считает байты, пока тело читает instantiateStreaming или arrayBuffer.
  function trackDownload(res) {
    if (!res.body || typeof res.body.getReader !== "function" || typeof ReadableStream !== "function") {
      return res;
    }
    var total = contentLength(res);
    var loaded = 0;
    xfer.loaded = 0;
    xfer.total = total;
    emit("wasm-download", 0, total);
    var reader = res.body.getReader();
    var stream = new ReadableStream({
      pull: function (controller) {
        return reader.read().then(function (r) {
          if (r.done) {
            xfer.loaded = loaded;
            xfer.total = total || loaded;
            emit("wasm-download", loaded, total || loaded);
            controller.close();
            return;
          }
          loaded += r.value.byteLength;
          xfer.loaded = loaded;
          xfer.total = total || loaded;
          emit("wasm-download", loaded, total);
          controller.enqueue(r.value);
        });
      }
    });
    return new Response(stream, {
      status: res.status,
      statusText: res.statusText,
      headers: res.headers
    });
  }

  function ensurePreload(url) {
    if (!url || !document.head) return;
    var links = document.getElementsByTagName("link");
    var i, href;
    for (i = 0; i < links.length; i++) {
      href = (links[i].getAttribute ? links[i].getAttribute("href") : links[i].href) || "";
      if (links[i].rel === "preload" && (href === url || href.indexOf(url) !== -1)) return;
    }
    var link = document.createElement("link");
    link.rel = "preload";
    link.as = "fetch";
    link.href = url;
    link.type = "application/wasm";
    // Chromium: preload crossorigin=anonymous фактически идёт с credentials same-origin.
    // fetch должен совпадать, иначе wasm качается дважды.
    link.crossOrigin = "anonymous";
    link.setAttribute("fetchpriority", "high");
    document.head.appendChild(link);
  }

  // miniquad зовёт add_missing_functions_stabs между compile и instantiate.
  // instantiateStreaming не даёт вставить этот шаг, а в wasm есть импорты,
  // которых нет в gl.js (framebuffer). Прокси ставит заглушки в момент линковки.
  function installImportStubs() {
    var env = window.importObject && window.importObject.env;
    if (!env || env.__rdgStubProxy) return;
    var proxy = new Proxy(env, {
      get: function (target, prop) {
        if (prop === "__rdgStubProxy") return true;
        if (typeof prop !== "string") return target[prop];
        if (Object.prototype.hasOwnProperty.call(target, prop)) return target[prop];
        if (prop === "then" || prop === "constructor" || prop === "prototype" ||
            prop === "toJSON" || prop === "toString" || prop === "valueOf") {
          return target[prop];
        }
        var stub = function () { console.warn("Missed function: " + prop); };
        try { target[prop] = stub; } catch (e) {}
        console.warn("No " + prop + " function in gl.js");
        return stub;
      }
    });
    window.importObject.env = proxy;
  }

  function bootInstance(instance) {
    window.wasm_memory = instance.exports.memory;
    window.wasm_exports = instance.exports;
    if (typeof instance.exports.crate_version === "function") {
      var got = instance.exports.crate_version();
      if (got !== BUNDLE_VERSION) {
        console.error("Version mismatch: gl.js version is: " + BUNDLE_VERSION + ", miniquad crate version is: " + got);
      }
    }
    if (typeof window.init_plugins === "function") window.init_plugins(window.plugins);
    emit("wasm-ready", xfer.loaded, xfer.total || xfer.loaded);
    instance.exports.main();
  }

  function instantiateArrayBuffer(res) {
    return trackDownload(res).arrayBuffer().then(function (buf) {
      emit("wasm-compile", buf.byteLength, buf.byteLength);
      return WebAssembly.compile(buf).then(function (mod) {
        if (typeof window.add_missing_functions_stabs === "function") {
          window.add_missing_functions_stabs(mod);
        }
        emit("wasm-instantiate", buf.byteLength, buf.byteLength);
        return WebAssembly.instantiate(mod, window.importObject);
      });
    });
  }

  function instantiateFromResponse(res) {
    var mime = mimeOf(res);
    var canStream = typeof WebAssembly.instantiateStreaming === "function" &&
      (mime === "application/wasm" || mime === "");
    if (!canStream) {
      emit("wasm-fallback", 0, contentLength(res));
      return instantiateArrayBuffer(res);
    }
    var backup;
    try { backup = res.clone(); } catch (e) { backup = null; }
    emit("wasm-instantiate", 0, contentLength(res));
    return WebAssembly.instantiateStreaming(trackDownload(res), window.importObject).then(function (out) {
      return out.instance;
    }).catch(function (err) {
      console.warn("rdg_boot: instantiateStreaming не сработал, arrayBuffer", err);
      emit("wasm-fallback", 0, contentLength(res));
      if (!backup) throw err;
      return instantiateArrayBuffer(backup);
    });
  }

  var origFetch = window.fetch ? window.fetch.bind(window) : null;
  var origCompileStreaming = (typeof WebAssembly !== "undefined" && WebAssembly.compileStreaming)
    ? WebAssembly.compileStreaming.bind(WebAssembly)
    : null;

  if (origFetch && !window.fetch.__rdgBoot) {
    var patchedFetch = function (input, init) {
      var p = origFetch(input, init);
      if (!isWasmUrl(input)) return p;
      return p.then(function (res) { return trackDownload(res); });
    };
    patchedFetch.__rdgBoot = true;
    window.fetch = patchedFetch;
  }

  if (origCompileStreaming && !WebAssembly.compileStreaming.__rdgBoot) {
    var patchedCompile = function (source) {
      emit("wasm-compile", 0, 0);
      return origCompileStreaming(source);
    };
    patchedCompile.__rdgBoot = true;
    WebAssembly.compileStreaming = patchedCompile;
  }

  function wasmFetch(url) {
    var opts = { mode: "cors", credentials: "same-origin", cache: "default", priority: "high" };
    // origFetch, не window.fetch: прогресс считает trackDownload один раз.
    return origFetch(url, opts);
  }

  function installLoadWrapper() {
    if (typeof window.load !== "function" || window.load.__rdgBoot) return false;
    var origLoad = window.load;
    function wrappedLoad(url) {
      var startedMain = false;
      try { ensurePreload(url); } catch (e) { console.warn("rdg_boot preload", e); }
      if (!origFetch || !window.importObject || typeof WebAssembly === "undefined") {
        return origLoad(url);
      }
      if (typeof window.register_plugins === "function") {
        window.register_plugins(window.plugins);
      }
      installImportStubs();
      return wasmFetch(url).then(function (res) {
        if (!res.ok) throw new Error("wasm HTTP " + res.status);
        return instantiateFromResponse(res);
      }).then(function (instance) {
        // main() может не вернуться в кадр; повторный load() после этого нельзя.
        startedMain = true;
        bootInstance(instance);
      }).catch(function (err) {
        console.error("rdg_boot: загрузчик не смог стартовать wasm", err);
        emit("wasm-error", 0, 0);
        if (startedMain) return;
        try { return origLoad(url); } catch (e2) { console.error(e2); }
      });
    }
    wrappedLoad.__rdgBoot = true;
    window.load = wrappedLoad;
    return true;
  }

  try { ensurePreload("rich-dad-game.wasm"); } catch (e) {}
  if (!installLoadWrapper()) {
    // Бандл ещё не выполнился (тег раньше mq_js_bundle.js). load() объявят следующим скриптом
    // и затрут обёртку, поэтому после бандла нужен именно этот файл. Здесь только fetch/compile.
    console.warn("rdg_boot: load ещё нет — поставьте rdg_boot.js после mq_js_bundle.js");
  }
})();
