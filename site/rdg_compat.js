// Совместимость с Brave Shields (fingerprinting WebGL, с версии Brave 1.93 — по умолчанию).
// Подключать ДО mq_js_bundle.js.
//
// Что ломает игру: Shields не отключает WebGL, но (1) в режиме Strict/Maximum
// getSupportedExtensions()/getExtension() оставляют только WEBGL_debug_renderer_info —
// miniquad тогда не получает OES_vertex_array_object и ANGLE_instanced_arrays,
// показывает alert и вызовы VAO/instancing падают, из‑за чего пропадают спрайты и
// карточки покупок на рынке; (2) getParameter(VERSION/VENDOR) может вернуть
// null/"Brave", а miniquad делает .toString() и падает; (3) load-файлов через XHR
// без onerror может зависнуть, если Shields режет запрос.
//
// Этот скрипт НЕ обходит защиту и не раскрывает настоящий GPU. Он ставит
// программные полифилы обязательных расширений WebGL1 и страховки вокруг
// getParameter / загрузки файлов, чтобы рендер работал при включённых Shields.
(function () {
  if (window.__rdgCompat) return;
  window.__rdgCompat = true;

  // Safari / WebKit on Retina: miniquad high_dpi uses devicePixelRatio, so a
  // 1280×720 CSS canvas becomes 2560×1440 (or larger). That 4× fill made the
  // game lag in Safari when combined with 4× MSAA and many loose textures.
  // Cap only Apple WebKit. Chrome / Chromium / Brave / Android / Edg / CriOS
  // keep native DPR.
  //
  // По умолчанию рендерим на нативном DPR (до 2×), пока площадь буфера не
  // выше PIXEL_BUDGET (~5 Мп). Тогда Retina-ноутбук получает чёткую картинку
  // 2×, а огромное окно чуть снижает масштаб, а не падает в 1 CSS-пиксель.
  // window.__rdgQuality ровно 1, 1.5 или 2 — жёсткий потолок. Если кадр
  // стабильно тяжёлый, perfScale опускает масштаб (1.5, затем 1).
  function isAppleWebKit() {
    var ua = navigator.userAgent || "";
    var vendor = navigator.vendor || "";
    if (/CriOS|FxiOS|EdgiOS|OPiOS|Chrome|Chromium|Android/.test(ua) && !/Apple/.test(vendor)) return false;
    if (/Apple/.test(vendor)) return true;
    if (/Safari/.test(ua) && !/Chrome|Chromium|Android|Edg/.test(ua)) return true;
    return false;
  }
  var PIXEL_BUDGET = 5000000;
  var perfScale = 1;
  var backingTarget = 0;
  // Без DOM в геттере: dpi_scale() читает devicePixelRatio из resize().
  // backingTarget и perfScale обновляются снаружи.
  function webkitDprCeiling() {
    var q = window.__rdgQuality;
    if (q === 1 || q === 1.5 || q === 2) return q;
    return 2;
  }
  window.__rdgDprCap = null;
  var rawGet = function () { return 1; };
  if (isAppleWebKit()) {
    var proto = Object.getPrototypeOf(window);
    var desc = Object.getOwnPropertyDescriptor(proto, "devicePixelRatio")
            || Object.getOwnPropertyDescriptor(window, "devicePixelRatio");
    rawGet = desc && desc.get ? desc.get : function () { return 1; };
    try {
      Object.defineProperty(window, "devicePixelRatio", {
        configurable: true,
        enumerable: true,
        get: function () {
          var n = 1;
          try { n = rawGet.call(window) || 1; } catch (e) { n = 1; }
          if (!(n > 0)) n = 1;
          var cap = webkitDprCeiling();
          var s = n > cap ? cap : n;
          if (perfScale > 0 && perfScale < 1) s = s * perfScale;
          if (backingTarget > 0 && backingTarget < s) s = backingTarget;
          if (s < 0.5) s = 0.5;
          window.__rdgDprCap = s;
          return s;
        }
      });
    } catch (e) {}
  }

  function refreshBackingFit() {
    if (!isAppleWebKit()) { backingTarget = 0; return; }
    var cap = webkitDprCeiling();
    var n = 1;
    try { n = rawGet.call(window) || 1; } catch (e) { n = 1; }
    if (!(n > 0)) n = 1;
    var want = n > cap ? cap : n;
    if (perfScale > 0 && perfScale < 1) want = want * perfScale;
    var canvas = document.getElementById("glcanvas");
    var w = 0;
    var h = 0;
    try {
      w = canvas ? canvas.clientWidth : 0;
      h = canvas ? canvas.clientHeight : 0;
    } catch (e) {}
    if (w > 1 && h > 1 && want > 0) {
      var area = w * h * want * want;
      if (area > PIXEL_BUDGET) {
        var fit = Math.sqrt(PIXEL_BUDGET / (w * h));
        if (fit > 0 && fit < want) want = fit;
      }
    }
    if (want < 0.5) want = 0.5;
    var prev = backingTarget;
    backingTarget = want;
    if (prev && Math.abs(prev - want) > 0.03) {
      try { window.dispatchEvent(new Event("resize")); } catch (e) {}
    }
  }
  function startFrameWatch() {
    var last = 0;
    var ema = 16.6;
    var bad = 0;
    var good = 0;
    var t0 = 0;
    function tick(t) {
      if (!t0) t0 = t;
      // Первые 4 с — загрузка атласов/шрифта, не повод снижать качество.
      if (t - t0 < 4000) {
        last = t;
        requestAnimationFrame(tick);
        return;
      }
      if (last > 0) {
        var dt = t - last;
        if (dt > 0 && dt < 1000) ema = ema * 0.9 + dt * 0.1;
        if (ema > 32) {
          bad++;
          good = 0;
          if (bad > 120 && perfScale > 0.51) {
            perfScale = perfScale > 0.8 ? 0.75 : 0.5;
            bad = 0;
            refreshBackingFit();
          }
        } else if (ema < 20) {
          good++;
          bad = 0;
          if (good > 240 && perfScale < 0.99) {
            perfScale = perfScale < 0.7 ? 0.75 : 1;
            good = 0;
            refreshBackingFit();
          }
        }
      }
      last = t;
      try { window.__rdgFrameEma = ema; } catch (e) {}
      requestAnimationFrame(tick);
    }
    requestAnimationFrame(tick);
  }
  if (isAppleWebKit()) {
    refreshBackingFit();
    window.addEventListener("resize", refreshBackingFit);
    window.addEventListener("load", refreshBackingFit);
    startFrameWatch();
  }


  var GL_VENDOR = 0x1F00;
  var GL_RENDERER = 0x1F01;
  var GL_VERSION = 0x1F02;
  var GL_SHADING_LANGUAGE_VERSION = 0x8B8C;
  var GL_ELEMENT_ARRAY_BUFFER = 0x8893;
  var GL_ARRAY_BUFFER = 0x8892;
  var VERTEX_ATTRIB_ARRAY_POINTER = 0x8645;

  function bytesPer(type, gl) {
    if (type === gl.UNSIGNED_BYTE || type === gl.BYTE) return 1;
    if (type === gl.UNSIGNED_SHORT || type === gl.SHORT) return 2;
    if (type === gl.FLOAT || type === gl.INT || type === gl.UNSIGNED_INT) return 4;
    return 4;
  }

  function installVAOPolyfill(gl) {
    var max = 16;
    try { max = gl.getParameter(gl.MAX_VERTEX_ATTRIBS) || 16; } catch (e) {}
    var bound = null;

    function fresh() {
      var attribs = [];
      for (var i = 0; i < max; i++) {
        attribs.push({
          enabled: false,
          buffer: null,
          size: 4,
          type: gl.FLOAT,
          normalized: false,
          stride: 0,
          offset: 0,
          divisor: 0
        });
      }
      return { attribs: attribs, element: null };
    }

    function apply(vao) {
      if (!vao) {
        try { gl.bindBuffer(GL_ELEMENT_ARRAY_BUFFER, null); } catch (e) {}
        return;
      }
      try { gl.bindBuffer(GL_ELEMENT_ARRAY_BUFFER, vao.element); } catch (e) {}
      for (var i = 0; i < max; i++) {
        var a = vao.attribs[i];
        try {
          gl.bindBuffer(GL_ARRAY_BUFFER, a.buffer);
          gl.vertexAttribPointer(i, a.size, a.type, a.normalized, a.stride, a.offset);
          if (a.enabled) gl.enableVertexAttribArray(i); else gl.disableVertexAttribArray(i);
          if (gl.vertexAttribDivisor && a.divisor) gl.vertexAttribDivisor(i, a.divisor);
        } catch (e) {}
      }
    }

    var origBindBuffer = gl.bindBuffer.bind(gl);
    var origVAP = gl.vertexAttribPointer.bind(gl);
    var origEnable = gl.enableVertexAttribArray.bind(gl);
    var origDisable = gl.disableVertexAttribArray.bind(gl);

    gl.bindBuffer = function (target, buf) {
      origBindBuffer(target, buf);
      if (bound && target === GL_ELEMENT_ARRAY_BUFFER) bound.element = buf;
    };
    gl.vertexAttribPointer = function (idx, size, type, normalized, stride, offset) {
      origVAP(idx, size, type, normalized, stride, offset);
      if (bound && idx >= 0 && idx < max) {
        var a = bound.attribs[idx];
        a.size = size; a.type = type; a.normalized = !!normalized;
        a.stride = stride; a.offset = offset;
        try { a.buffer = gl.getParameter(gl.ARRAY_BUFFER_BINDING); } catch (e) {}
      }
    };
    gl.enableVertexAttribArray = function (idx) {
      origEnable(idx);
      if (bound && idx >= 0 && idx < max) bound.attribs[idx].enabled = true;
    };
    gl.disableVertexAttribArray = function (idx) {
      origDisable(idx);
      if (bound && idx >= 0 && idx < max) bound.attribs[idx].enabled = false;
    };

    var ext = {
      createVertexArrayOES: function () { return fresh(); },
      deleteVertexArrayOES: function (vao) { if (bound === vao) bound = null; },
      bindVertexArrayOES: function (vao) { bound = vao || null; apply(bound); },
      isVertexArrayOES: function (vao) { return !!(vao && vao.attribs); },
      // record divisor into current VAO
      _setDivisor: function (idx, div) {
        if (bound && idx >= 0 && idx < max) bound.attribs[idx].divisor = div;
      }
    };
    gl._rdgVAO = ext;
    return ext;
  }

  function installInstancedPolyfill(gl) {
    var max = 16;
    try { max = gl.getParameter(gl.MAX_VERTEX_ATTRIBS) || 16; } catch (e) {}
    var divisors = [];
    var bases = [];
    for (var i = 0; i < max; i++) { divisors[i] = 0; bases[i] = { buffer: null, size: 4, type: gl.FLOAT, normalized: false, stride: 0, offset: 0 }; }

    var origVAP = gl.vertexAttribPointer.bind(gl);
    gl.vertexAttribPointer = function (idx, size, type, normalized, stride, offset) {
      origVAP(idx, size, type, normalized, stride, offset);
      if (idx >= 0 && idx < max) {
        var b = bases[idx];
        b.size = size; b.type = type; b.normalized = !!normalized;
        b.stride = stride; b.offset = offset;
        try { b.buffer = gl.getParameter(gl.ARRAY_BUFFER_BINDING); } catch (e) {}
      }
    };

    function vertexAttribDivisorANGLE(idx, divisor) {
      if (idx >= 0 && idx < max) divisors[idx] = divisor || 0;
      if (gl._rdgVAO && gl._rdgVAO._setDivisor) gl._rdgVAO._setDivisor(idx, divisor || 0);
    }

    function drawOne(kind, mode, count, type, offset, first) {
      if (kind === "elements") gl.drawElements(mode, count, type, offset);
      else gl.drawArrays(mode, first, count);
    }

    function drawInstanced(kind, mode, count, type, offset, first, primcount) {
      primcount = primcount || 0;
      if (primcount < 1) return;
      var instanced = false;
      for (var d = 0; d < max; d++) if (divisors[d]) { instanced = true; break; }
      if (!instanced || primcount === 1) {
        drawOne(kind, mode, count, type, offset, first);
        return;
      }
      for (var inst = 0; inst < primcount; inst++) {
        for (var i = 0; i < max; i++) {
          var div = divisors[i];
          if (!div) continue;
          var b = bases[i];
          var stride = b.stride || b.size * bytesPer(b.type, gl);
          var off = b.offset + Math.floor(inst / div) * stride;
          try {
            if (b.buffer) gl.bindBuffer(GL_ARRAY_BUFFER, b.buffer);
            origVAP(i, b.size, b.type, b.normalized, b.stride, off);
          } catch (e) {}
        }
        drawOne(kind, mode, count, type, offset, first);
      }
      // restore base pointers
      for (var j = 0; j < max; j++) {
        if (!divisors[j]) continue;
        var r = bases[j];
        try {
          if (r.buffer) gl.bindBuffer(GL_ARRAY_BUFFER, r.buffer);
          origVAP(j, r.size, r.type, r.normalized, r.stride, r.offset);
        } catch (e) {}
      }
    }

    return {
      vertexAttribDivisorANGLE: vertexAttribDivisorANGLE,
      drawArraysInstancedANGLE: function (mode, first, count, primcount) {
        drawInstanced("arrays", mode, count, 0, 0, first, primcount);
      },
      drawElementsInstancedANGLE: function (mode, count, type, offset, primcount) {
        drawInstanced("elements", mode, count, type, offset, 0, primcount);
      }
    };
  }

  function extensionLooksReal(ext, method) {
    return !!(ext && typeof ext[method] === "function");
  }

  function harden(gl) {
    if (!gl) return gl;
    // Сохраняем «нижнюю» реализацию один раз, затем всегда вешаем свой слой —
    // повторный getContext (или чужая обёртка) не должен снять полифилы.
    if (!gl.__rdgOrigGetParam) gl.__rdgOrigGetParam = gl.getParameter.bind(gl);
    if (!gl.__rdgOrigGetExt) gl.__rdgOrigGetExt = gl.getExtension.bind(gl);

    var origGetParam = gl.__rdgOrigGetParam;
    // Не оборачиваем каждый getParameter в try/catch: в Safari это горячий путь.
    // Страховка только для VERSION/VENDOR/RENDERER/SHADING_LANGUAGE_VERSION,
    // которые Shields может обнулить. Остальные pname идут в нативную функцию.
    gl.getParameter = function (pname) {
      if (pname !== GL_VERSION && pname !== GL_VENDOR && pname !== GL_RENDERER
          && pname !== GL_SHADING_LANGUAGE_VERSION) {
        return origGetParam(pname);
      }
      var v;
      try { v = origGetParam(pname); } catch (e) { v = null; }
      if (v == null) {
        if (pname === GL_VERSION) return "WebGL 1.0";
        if (pname === GL_VENDOR || pname === GL_RENDERER) return "WebGL";
        if (pname === GL_SHADING_LANGUAGE_VERSION) return "WebGL GLSL ES 1.0";
        return 0;
      }
      if (pname === GL_VERSION) {
        var s = String(v);
        if (!s || /^brave$/i.test(s.trim())) return "WebGL 1.0";
      }
      return v;
    };

    if (!gl.__rdgVaoPoly) gl.__rdgVaoPoly = null;
    if (!gl.__rdgInstPoly) gl.__rdgInstPoly = null;
    function vao() { return gl.__rdgVaoPoly || (gl.__rdgVaoPoly = installVAOPolyfill(gl)); }
    function inst() { return gl.__rdgInstPoly || (gl.__rdgInstPoly = installInstancedPolyfill(gl)); }

    var origGetExt = gl.__rdgOrigGetExt;
    // Полифилы ставим ТОЛЬКО если нативного расширения нет. Иначе Safari/Chrome
    // ходили бы в JS-эмуляцию instancing (draw на каждый instance) — это очень дорого.
    // WebGL2: VAO и instancing — core, getExtension может вернуть null; тогда
    // отдаём обёртку над нативными методами контекста, не полифил.
    function nativeVao(ext) {
      if (extensionLooksReal(ext, "createVertexArrayOES")) return ext;
      if (typeof gl.createVertexArray === "function") {
        return {
          createVertexArrayOES: function () { return gl.createVertexArray(); },
          deleteVertexArrayOES: function (v) { gl.deleteVertexArray(v); },
          bindVertexArrayOES: function (v) { gl.bindVertexArray(v); },
          isVertexArrayOES: function (v) { return gl.isVertexArray(v); }
        };
      }
      return null;
    }
    function nativeInst(ext) {
      if (extensionLooksReal(ext, "drawElementsInstancedANGLE")) return ext;
      if (typeof gl.drawElementsInstanced === "function") {
        return {
          vertexAttribDivisorANGLE: function (i, d) { gl.vertexAttribDivisor(i, d); },
          drawArraysInstancedANGLE: function (mode, first, count, prim) { gl.drawArraysInstanced(mode, first, count, prim); },
          drawElementsInstancedANGLE: function (mode, count, type, offset, prim) { gl.drawElementsInstanced(mode, count, type, offset, prim); }
        };
      }
      return null;
    }
    gl.getExtension = function (name) {
      var ext = null;
      try { ext = origGetExt(name); } catch (e) { ext = null; }
      if (name === "OES_vertex_array_object") {
        return nativeVao(ext) || vao();
      }
      if (name === "ANGLE_instanced_arrays") {
        return nativeInst(ext) || inst();
      }
      if (name === "WEBGL_depth_texture") {
        // 2D-игре глубинная текстура не обязательна: не даём miniquad показать alert,
        // если Shields спрятал расширение. Возвращаем заглушку с тем же именем.
        if (ext) return ext;
        return { _rdgStub: "WEBGL_depth_texture" };
      }
      return ext;
    };
    gl.__rdgHardened = true;
    try { window.__rdgGL = gl; } catch (e) {}
    return gl;
  }

  var origGetContext = HTMLCanvasElement.prototype.getContext;
  HTMLCanvasElement.prototype.getContext = function (type, attrs) {
    // Одна обёртка getContext: второй var с тем же именем в этой функции
    // затирает первый. Safari без атрибутов включает 4× MSAA, а бандл
    // не сводит мультисэмпл.
    if (isAppleWebKit() && (type === "webgl" || type === "experimental-webgl")) {
      var next = {};
      if (attrs) {
        for (var key in attrs) {
          if (Object.prototype.hasOwnProperty.call(attrs, key)) next[key] = attrs[key];
        }
      }
      // 4× MSAA на Retina 2× — дорого. На ~1× буфере сглаживание дёшево и нужно,
      // иначе края шрифта и спрайтов пилят. alpha:false оставляем.
      var cap = window.__rdgDprCap || webkitDprCeiling();
      next.antialias = !(cap > 1.35);
      next.alpha = false;
      attrs = next;
    }
    var ctx;
    try { ctx = origGetContext.call(this, type, attrs); } catch (e) { ctx = null; }
    if (!ctx && (type === "webgl" || type === "experimental-webgl")) {
      try { ctx = origGetContext.call(this, "experimental-webgl", attrs); } catch (e2) { ctx = null; }
    }
    if (ctx && (type === "webgl" || type === "experimental-webgl" || type === "webgl2")) {
      harden(ctx);
      watchContext(this, ctx);
    }
    return ctx;
  };

  function showLostOverlay(text) {
    var el = document.getElementById("gl-lost");
    if (!el) {
      el = document.getElementById("loader");
    }
    if (!el) return;
    el.style.display = "flex";
    el.style.pointerEvents = "auto";
    var note = el.querySelector("span");
    if (note && text) note.textContent = text;
  }

  function watchContext(canvas, ctx) {
    if (!canvas || canvas.__rdgCtxWatch) return;
    canvas.__rdgCtxWatch = true;
    canvas.addEventListener("webglcontextlost", function (e) {
      try { e.preventDefault(); } catch (err) {}
      showLostOverlay("Контекст графики потерян. Обновляю страницу…");
    }, false);
    canvas.addEventListener("webglcontextrestored", function () {
      var key = "__rdgGlReload";
      try {
        if (sessionStorage.getItem(key) === "1") {
          showLostOverlay("Контекст не восстановился. Обновите вкладку. В Brave Shields оставьте стандартный, не Strict.");
          return;
        }
        sessionStorage.setItem(key, "1");
      } catch (err) {}
      try { location.reload(); } catch (err2) {}
    }, false);
    void ctx;
  }

  // Событие webglcontextlost всплывает с canvas, не с window — ловим и на document в capture.
  document.addEventListener("webglcontextlost", function (e) {
    try { e.preventDefault(); } catch (err) {}
    showLostOverlay("Контекст графики потерян. Обновляю страницу…");
  }, true);

  try {
    if (sessionStorage.getItem("__rdgGlReload") === "1") {
      sessionStorage.removeItem("__rdgGlReload");
    }
  } catch (err) {}
})();
