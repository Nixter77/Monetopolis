# Baseline main 4ae5d85

Коммит `4ae5d858fc45ab566b84842761aed07b91e68dd6`. Харнесс Playwright 1.65.1, headless, viewport 1280×720, `?nosw=1`, свежий контекст. `fps` в таблице — это 1000 / p50 интервала кадра за 5 с после playable. `playableMs` — видимая кнопка «Новая игра». `canvasMs` — лоадер уже скрыт и холст ненулевой; он наступает раньше. Ошибок консоли и pageerror нет ни в одном прогоне. Input-to-visual: 15 кликов, метод `readPixels-raf`.

JSON: [`main-4ae5d85.json`](main-4ae5d85.json). Каждая строка ниже скопирована из соответствующего прогона, без усреднения.

Рендерер в `notes`: Chromium — ANGLE Metal, Intel UHD Graphics 630. WebKit — Apple GPU. У Chromium кэш выключен через CDP. Локальный wasm gzip-9, encoded 441 533 байт. Production wasm `content-encoding: br`.

## Chromium, DPR 1, сеть online, shields off

| | localhost | production |
| --- | ---: | ---: |
| playableMs | 8028.3 | 33138.1 |
| canvasMs | 3097.1 | 1567.7 |
| FPS титул | 59.88 | 59.88 |
| p50 / p95 титул, мс | 16.7 / 17.7 | 16.7 / 17.8 |
| FPS рынок | 55.56 | 54.35 |
| p50 / p95 рынок, мс | 18 / 46.4 | 18.4 / 45.7 |
| drawingBuffer | 1280×720 | 1280×720 |
| devicePixelRatio, high_dpi | 1, true | 1, true |
| draw титул / рынок | 10 / 104 | 10 / 104 |
| input p50 / p95 / max, мс | 33.9 / 42.4 / 46.2 | 37.4 / 44.9 / 45.9 |
| criticalCompressed, байт | 11988622 | 12009035 |
| wasm raw | 1212606 | 1212606 |
| wasm encoded | gzip 441533 | br 440965 |

`__rdgVaoPoly` и `__rdgInstPoly`: false.

## WebKit, DPR 1, сеть online, shields off

| | localhost | production |
| --- | ---: | ---: |
| playableMs | 8541 | 19306 |
| canvasMs | 2977 | 718 |
| FPS титул | 58.82 | 58.82 |
| p50 / p95 титул, мс | 17 / 21.1 | 17 / 21 |
| FPS рынок | 43.48 | 37.04 |
| p50 / p95 рынок, мс | 23 / 36 | 27 / 35 |
| drawingBuffer | 1280×720 | 1280×720 |
| devicePixelRatio, high_dpi | 1, true | 1, true |
| draw титул / рынок | 10 / 104 | 10 / 104 |
| input p50 / p95 / max, мс | 36 / 49.7 / 56 | 35 / 48.6 / 57 |
| criticalCompressed, байт | 11988622 | 12019493 |
| wasm raw | 1212606 | 1212606 |
| wasm encoded | gzip 441533 | br 441379 |

`__rdgVaoPoly` и `__rdgInstPoly`: false. Строк `known-headless-audio` в этих двух прогонах нет.

## Почему localhost и production расходятся

Объём почти один. Критический трансфер Chromium: 11 988 622 байт локально и 12 009 035 на production (+0,17%). WebKit: 11 988 622 и 12 019 493 (+0,26%). Wasm декодированный везде 1 212 606. Сжатый wasm на localhost — gzip 441 533; на production brotli 440 965 (Chromium) и 441 379 (WebKit). Это рядом с gzip-9, PNG в сумме почти не жмутся, поэтому каталог остаётся около 12 МБ и локально, и на Vercel.

`playableMs` при этом разный: Chromium 8028.3 мс против 33138.1 мс, WebKit 8541 мс против 19306 мс. Байты те же, значит разница — RTT и канал до `monetopolis.vercel.app`, плюс разброс одного холодного захода (два production-прогона при почти равном объёме дали 33 с и 19 с). `canvasMs` на production меньше: холст получает размер до догрузки ассетов, а кнопка «Новая игра» ждёт весь каталог.

Кадр титула совпал: Chromium 59.88 fps и backing 1280×720 на обоих хостах, WebKit 58.82 fps и тот же backing. p95 титула 17.7 мс против 17.8 мс (Chromium) и 21.1 мс против 21 мс (WebKit). Рынок WebKit: p50 23 мс локально и 27 мс на production, поэтому метка fps (1000/p50) сдвинулась с 43.48 на 37.04 при том же числе draw call (104) и близком p95 (36 и 35 мс). На трансфер это не похоже: титул и объём байт совпали.

## Справочные прогоны

В compare они сопоставляются только с тем же профилем (другой dpr, сеть или shields — другой ключ).

| профиль | playableMs | FPS титул | p95 титул | FPS рынок | buffer | draw титул/рынок | input p50/p95 | criticalCompressed |
| --- | ---: | ---: | ---: | ---: | --- | --- | --- | ---: |
| Chromium DPR 2, online, localhost | 7838.7 | 29.24 | 43.4 | 13.28 | 2560×1440 | 10 / 104 | 87.2 / 108.9 | 11988622 |
| Chromium DPR 1, 30 Мбит/с, localhost | 14881.6 | 59.7 | 18.4 | 32.15 | 1280×720 | 10 / 104 | 35 / 51.5 | 11988622 |
| Chromium missing-extensions, localhost | 4530.9 | 59.88 | 18.3 | 39.37 | 1280×720 | 20 / 208 | 31.7 / 41.1 | 11988622 |

DPR 2 на Chromium поднимает backing до 2560×1440 (`high_dpi: true`, потолка DPR у Chromium нет). Титул 29.24 fps, p50 34.2 мс. На рынке p50 75.3 мс, p95 83.7 мс, fps 13.28.

30 Мбит/с — CDP Chromium, download и upload `30e6/8` байт/с, latency 40 мс. Объём тот же (11 988 622). `playableMs` 14881.6 против 8028.3 у online localhost. Титул остался 59.7 fps при 1280×720. На рынке в этом единственном семпле p50 31.1 мс (32.15 fps).

`missing-extensions`: `__rdgVaoPoly` и `__rdgInstPoly` стали true, титул остался 59.88 fps, backing 1280×720, ошибок нет. Счётчик draw показал 20 и 208. Полифилл `ANGLE_instanced_arrays` изнутри `drawArraysInstanced` вызывает `gl.drawArrays`, и обёртка считает оба входа. На нативном пути тех же экранов счётчик даёт 10 и 104. `playableMs` 4530.9 при тех же 11 988 622 байтах: браузерный кэш выключен, повторный локальный заход быстрее за счёт файлового кэша ОС. В обязательную строку Chromium localhost он не подмешан.
