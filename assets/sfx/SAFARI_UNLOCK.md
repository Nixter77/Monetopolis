# Разблокировка звука в Safari (поток 8 / координатор)

`index.html` этот поток не меняет. Вставить фрагмент ниже в `app/web/index.html`.

Из Rust резюмить `AudioContext` нельзя. `macroquad` 0.4 не отдаёт контекст наружу. На wasm `quad-snd` 0.2.8 зовёт `audio_init`, и `new AudioContext()` живёт в замыкании `app/web/mq_js_bundle.js`.

В том же бандле уже есть слушатели `touchstart` / `touchend` / `mousedown` / `keydown`. Их мало:

- тихий буфер играют на **втором** `AudioContext`, не на том, которым декодируются SFX;
- слушатели снимаются на первом событии, даже если `resume()` не сработал;
- до бандла из игры этот контекст не увидеть.

Фрагмент оборачивает конструктор **до** того, как бандл скопирует `window.AudioContext` в константу. Иначе обёртка не увидит игровой контекст.

## Куда вставить

Строго **между** `rdg_compat.js` и `mq_js_bundle.js`. Порядок остальных тегов не менять: compat, этот фрагмент, mq bundle, storage, `load("rich-dad-game.wasm")`.

```html
<script src="rdg_compat.js"></script>
<script>
/* фрагмент ниже */
</script>
<script src="mq_js_bundle.js"></script>
```

## Жест — уже нарисованный титул

Вторая стена не нужна. На титуле уже есть текст «Нажмите, чтобы начать» (`app/src/ui/app.rs`, клик по канвасу, Enter или Space). Тот же жест ставит `started` и играет `Sfx::UiClick`.

Фрагмент слушает `pointerdown`, `mousedown`, `touchend` и `keydown` на `document` в capture и **не** вызывает `preventDefault` / `stopPropagation`, чтобы клик дошёл до игры.

Один жест на загрузку страницы. Повторно кнопку не показывать и слушатели после успешного `resume` снять. Флаг только в памяти: новая загрузка страницы — новый `AudioContext`, ему снова нужен один жест. В `localStorage` не писать.

Если жест пришёл раньше, чем wasm создал контекст (клик по ещё пустому канвасу), слушатели остаются. Следующий жест — как раз «Нажмите, чтобы начать» — снимет `suspended`.

## Фрагмент

```html
<script>
(function () {
  if (window.__rdgAudioUnlock) return;
  var nativeAC = window.AudioContext;
  var nativeWK = window.webkitAudioContext;
  var state = (window.__rdgAudioUnlock = { done: false, contexts: [] });

  function wrap(Native) {
    if (typeof Native !== "function") return null;
    function RdgAudioContext() {
      var ctx = new Native();
      state.contexts.push(ctx);
      return ctx;
    }
    RdgAudioContext.prototype = Native.prototype;
    return RdgAudioContext;
  }

  var wrappedAC = wrap(nativeAC);
  var wrappedWK = wrap(nativeWK);
  try { if (wrappedAC) window.AudioContext = wrappedAC; } catch (e) {}
  try { if (wrappedWK) window.webkitAudioContext = wrappedWK; } catch (e) {}

  function unlock() {
    if (state.done || !state.contexts.length) return;
    for (var i = 0; i < state.contexts.length; i++) {
      var ctx = state.contexts[i];
      if (!ctx || ctx.state === "closed") continue;
      try { if (typeof ctx.resume === "function") ctx.resume(); } catch (e) {}
      try {
        var buffer = ctx.createBuffer(1, 1, 22050);
        var source = ctx.createBufferSource();
        source.buffer = buffer;
        source.connect(ctx.destination);
        if (typeof source.start === "function") source.start(0);
        else if (typeof source.noteOn === "function") source.noteOn(0);
      } catch (e) {}
    }
    state.done = true;
    remove();
  }

  function remove() {
    document.removeEventListener("pointerdown", unlock, true);
    document.removeEventListener("mousedown", unlock, true);
    document.removeEventListener("touchend", unlock, true);
    document.removeEventListener("keydown", unlock, true);
  }

  document.addEventListener("pointerdown", unlock, true);
  document.addEventListener("mousedown", unlock, true);
  document.addEventListener("touchend", unlock, true);
  document.addEventListener("keydown", unlock, true);
})();
</script>
```

`resume()` и буфер на 1 сэмпл вызываются синхронно внутри обработчика жеста — так Safari отдаёт user activation. Буфер короткий, отдельный щелчок не нужен: игровой `sfx_ui_click.wav` уже играет на этом же клике.

Headless WebKit часто пишет `EncodingError` / `Failed to decode audio buffer` на валидных WAV 22050/16/mono. Это пустой аудио-бэкенд, не отказ файлов и не повод требовать второй жест.
