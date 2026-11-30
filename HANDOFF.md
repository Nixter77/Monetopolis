# Передача проекта «Монетополис»

Коротко: это играбельный прототип 2D-симулятора личных финансов (идеи «Богатого папы», не лицензия). Rust + macroquad → WebAssembly, статика на Vercel. Документ нужен, чтобы открыть папку на Mac и сразу собирать, тестировать и продолжать — самому или с другой моделью.

Актуальный дизайн экранов — **v2 (одобрен 28.11.2026)**: герой на переднем плане, мультяшный город, 3–5 ИИ-соперников. План: `docs/DESIGN_V2.md`. Концепты: `docs/concept/`.

## Состояние сейчас

- Полная экономика по `GDD.md` (8 тиров, **96 активов** — по 12 на тир, исходные 32 вида сохранены; 20 событий, кредиты, выход из крысиных бегов, страны) + **система улучшений бизнесов Ур. 1 → Ур. 5 «Флагман»** (рост NOI ×1,00…×2,65, рост рыночной оценки / BRRRR-синергия с рефинансированием, снижение простоя до 0,2× и удара кризиса до 0,5×, учёт капвложений в `basis`) + `State::replay` с логом действий и безаппроксимационный `pow_int` в ядре.
- Все 10 звуковых эффектов (WAV) из GDD §6.1 подключены: 4 базовых + 6 новых (`sfx_sell_asset`, `sfx_ui_click`, `sfx_crisis`, `sfx_lucky`, `sfx_build_upgrade`, `sfx_escape`).
- **Графика и UI апгрейднуты под стиль концептов (`main_screen.jpg`, `market_event.jpg`) — Фаза 1–5 + полный арт 32/32 зданий**:
  - 5 полноэкранных фонов 1280×720 (`bg_title`, `bg_board_meadow`, `bg_board_street`, `bg_board_city`, `bg_market`) в PNG-8;
  - **все 96 уникальных изометрических здания T1–T8** (исходные 32 `bld_t1_*`…`bld_t8_*` без изменений + 64 новых `bld_{id}` от 30.11.2026, 256×256 RGBA PNG + фолбэки `bld_t2..bld_t8`; происхождение — `docs/ART_PROVENANCE.md`), NPC-агент `char_npc_realtor.png`, Дядя Монти `char_npc_monty.png`, чистый герой со спины и 4 эмоции (`char_hero_back`, `char_hero_{happy,rich,worried,bankrupt}`), 5 чистых портретов соперников (`char_rival_{business,coder,tycoon,teacher,farmer}`), спрайты пассивов (`ui_trap_{car,vacation}`), иконки `ui_icon_bank`, `ui_badge_flagship` (корона Флагмана), `ui_icon_wheel` и 8 UI-иконок (`assets/sprites/ui/`);
  - **живой город и юбилейные баннеры (Фаза 5)**: дым из труб заводов T5 и нефтехимии T6, золотое мерцание над Странами T8, выезжающие баннеры вех (открытие тира, Ур.5 Флагман с короной, выход соперника в Свободный полёт), сводка лучшего актива соперников на Лидерборде и горячая клавиша `U` для быстрого апгрейда лучшего бизнеса;
  - **глянцевая UI-система (`ui/mod.rs`)**: капсулы HUD `#172236`, объёмные 3D-кнопки и пилюли с бликом и тёмным контуром `#2B2D42`, прогресс-бары с анимацией, плавные вертикальные виньетки, ласточкин хвост на золотой ленте логотипа;
  - **главный экран без тёмных плашек**: мягкие виньетки вместо глухих полос, 3 плавающие кнопки `РЫНОК`/`ПОРТФЕЛЬ`/`СОБЫТИЯ` прямо над пейзажем, 3 точки серии выхода на баре «Крысиных бегов», цветные карточки соперников по архетипам, корона `badge_flagship` и пилюли `+$X/мес` у зданий;
  - **инспектор и экраны**: тёплые кремовые карточки Профессии, скруглённый полосатый навес на Рынке, шапка `header` с пилюлями Кэш/Слоты/Месяц, индикаторы карты и ЛДН на вкладке `Банк`, график «Пассив vs Расходы» в Фин. отчёте, карточки Лавки соблазнов с Дядей Монти и улучшенная таблица-сравнение «Было » Станет».
- Все спрайты и фоны грузятся асинхронно из `dist/assets/sprites/`, за счёт чего **wasm укладывается в бюджет GDD**: `1 212 606` байт (~1,16 МБ) raw / `443 115` байт (~433 КБ) gzip -9 после уникальных спрайтов 64 новых покупок (30.11.2026, `feat/more-purchases`; чуть выше прежнего порога ~1,2 МБ — рост в основном от строк загрузки, спрайты по-прежнему снаружи wasm).
- `cargo test` и `cargo test --release` зелёные (в т.ч. разбор 96 активов и покрытие витрины по всем видам). Порог: `bash tools/verify_release.sh`.
- Подробное послание и рекомендации для следующих моделей: `docs/NEXT_MODELS_HANDOFF.md`.
- Большое распределённое ТЗ на ускорение и графику веба (несколько агентов / Grok Build): `TASK_GROK_BUILD_WEB.md`. Сборка в `integration/web-v2`, preview only, в `main` и production — только с разрешения nixter. Параллельно живёт изолированная студия сейвов: `TASK_FOR_OTHER_MODEL.md` / `feat/save-studio` (не пересекаться).
- 30.11.2026 `feat/save-studio` @ `c2a917d` **влит в `main` fast-forward** и выкачен на production (деплой `dpl_EuiR2iFazBNskFf4JuUq6ZsnyYNp`, ~23:18 IST). Wasm: raw **1 083 488**, gzip-9 **439 509**. `REPLAY_FNV = 0x48cf_b803_ea94_7170`. Дальше графика/скорость — ветка `integration/gfx-speed-v3` (не вливать в main и не деплоить `--prod` без nixter).
- **D-1 решено nixter 29.11.2026: гибрид C** — живой дефолт в `data/balance.json` и `data/assets.json`, после выхода авто-2× (не 4×). Официальный прогон 60 сидов на 32 видах: выход ≈ 27,8 мин, завод ≈ 53,2 мин, первая страна ≈ 84,2 мин, три страны ≈ 86,7 мин. После расширения каталога до 96 видов (30.11.2026, `feat/more-purchases`, тот же гибрид C, цены исходных 32 не трогали): выход **28,3 мин** (тик 262), завод **54,1** (953), первая страна **85,4** (2206), три страны **88,0** (2338), банкротств **0/60**. См. `docs/BALANCE_D1.md` §10.
- Публичный репозиторий: https://github.com/Nixter77/Monetopolis. Production: https://monetopolis.vercel.app — `main` @ `c2a917d` (каталог 96 видов, wasm 1 083 488 байт) на 30.11.2026, 23:18 IST. Деплой только CLI из пребилда `site/`; git-интеграция Vercel **не** подключена (не включать и не менять).
- Секретов в репозитории нет. Ключи, токены и `.env` сюда не класть.
- Студия сохранений (реплеи, золотые сейвы, миграция, не замена `balance_sim`): из `app/` команда `cargo run --bin save_studio -- --help`, тесты `cargo test --bin save_studio`. Описание: `tools/save_studio/README.md`.

## Как собрать на macOS (Intel или Apple Silicon)

Rust ставится через **rustup**, не через Homebrew. Homebrew у тебя часто в `/usr/local` (и на Intel, и если так настроено на Apple Silicon). Стандартный Apple Silicon Homebrew — `/opt/homebrew`; на сборку Rust это не влияет.

Один раз:

```bash
# Компилятор C (нужен rustc на Mac)
xcode-select --install

# Rust: https://rustup.rs
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"
rustup default stable
rustup target add wasm32-unknown-unknown
```

На Mac **не нужен** `libasound` (это Linux). Звук идёт через CoreAudio сам. `python3` уже есть в macOS (для локального сервера и `tools/balance_sim/plot.py`; для графика: `pip3 install matplotlib`).

Каждый раз:

```bash
cd app
cargo test                 # 21 тест (экономика + соперники), должно быть зелёным
cargo run --release        # нативное окно 1280×720, звуки из ../assets/sfx
./build.sh                 # wasm в app/dist/
cd dist && python3 -m http.server 8000
# открыть http://localhost:8000  и остановить сервер Ctrl+C
```

`index.html` двойным кликом не открывать — wasm по `file://` не загрузится. `./build.sh` работает в bash и если его запустить из zsh (`./build.sh`); GNU-only флаги вроде `stat -c` не используются.

Если нативный `cargo run` ругается на окно — это не wasm; проверь, что Xcode CLT установлены. Сборка wasm от окна не зависит.

## Карта файлов

| Путь | Что это |
|---|---|
| `GDD.md` | Геймдизайн (не редактировать без явной просьбы) |
| `HANDOFF.md`, `AGENTS.md`, `README.md` | передача человеку, правила для агентов, краткий запуск |
| `docs/DESIGN_V2.md` | Редизайн с персонажами (одобрен стиль) |
| `docs/ARCHITECTURE.md`, `BALANCE.md`, `ROADMAP.md` | устройство кода, баланс, вехи и решения |
| `docs/concept/` | ИИ-макеты главного экрана, рынка, персонажей |
| `docs/screenshots/` | Снимки живого прототипа |
| `data/*.json` | Баланс, каталог, события, соперники (`rivals.json`) — встраивается в бинарь |
| `app/src/lib.rs` + модули | Ядро `rdg_core` без macroquad |
| `app/src/main.rs`, `app/src/ui/` | Окно, экраны, звук, сохранение |
| `app/build.sh`, `app/vercel.json`, `app/web/` | Сборка wasm и статический деплой (когда скажешь) |
| `app/tests/` | Тесты экономики и соперников |
| `tools/balance_sim/` | Симулятор на том же ядре + график |
| `tools/economy_sim.py` | Эталон Resercher, не перезаписывать |
| `assets/` | Стайлгайд, звуки, шрифт, папки под спрайты |

`app/target/` и `app/dist/` можно удалять, это сборка. В архив их не кладём.

## Открытые решения

Из `docs/ROADMAP.md`: **D-1 решено nixter 29.11.2026: гибрид C** (после выхода авто-2×, плечо T4–T8, мягкие цены T5–T8; завод ≈ 53 мин, три страны ≈ 87 мин), **D-2** название «Монетополис», **D-3 решено 29.11.2026** (возврат цен после кризиса за 36 месяцев), **D-4** пересэмпл и имена звуков, **D-5** шрифт Nunito, **D-6** клавиши M = рынок и N = звук, **D-7** только десктоп или сразу тач, **D-8 решено nixter 30.11.2026: публичный репозиторий** [Nixter77/Monetopolis](https://github.com/Nixter77/Monetopolis) (изначально в дорожной карте фигурировал приватный; опубликован публично по явной просьбе). Production уже на [https://monetopolis.vercel.app](https://monetopolis.vercel.app) (CLI-деплой `site/` с `feat/vercel-deploy`; в `main` не слито). Расширенный каталог — ветка `feat/more-purchases`, на production не выкладывать без «можно». Для другой модели есть отдельное большое задание: `TASK_FOR_OTHER_MODEL.md` (студия реплеев и миграции сохранений, ветка `feat/save-studio`).

Из `docs/DESIGN_V2.md` (стиль макетов **одобрен**, итерации позже): **D-V2-1** источник финального арта (нарисовать / сгенерировать / купить пак), **D-V2-2** герой фиксированный или конструктор, **D-V2-3** строгие комбинации частей, **D-V2-4** не вводить XP/уровни с макета (рекомендуется не вводить), **D-V2-5** соперники покупают только в конце тика, когда время идёт (так и сделано), **D-V2-6** старые сохранения без соперников, **D-V2-7** сколько соперников по умолчанию (в прототипе 4), **D-V2-8** режим «только я».

## Правила

- Репозиторий: https://github.com/Nixter77/Monetopolis. Зелёную работу можно коммитить и делать **обычный push**. Не force-push, не переписывать историю.
- Ветка `main` — основная. Новую работу вести в feature-ветках и **спрашивать nixter перед слиянием в `main`**.
- Деплой на Vercel (Hobby) разрешён: статика из `site/`, репозиторий привязан к проекту. Платные опции не включать. Пересборка: `bash tools/prepare_site.sh`, затем коммит `site/`.
- Не печатать и не класть в репозиторий секреты, ключи, `.env`.
- `GDD.md` и `tools/economy_sim.py` не перезаписывать.
- Ядро (`rdg_core`) не должно зависеть от macroquad. `cargo test` должен оставаться зелёным.
- UI на русском. В текстах для игрока нет «Cashflow», «Rich Dad», «Fast Track».
- Фоновой музыки нет.

## Что делать дальше

1. Скачать архив / скопировать папку на Mac, прогнать `cd app && cargo test && cargo run --release`.
2. Поиграть в v2 (`cargo run --release` или `./build.sh` + локальный сервер): герой, город, соперники, рынок, кнопка «ТОП» / клавиша R — рейтинг. Замечания по ощущению — в итерацию арта и баланса соперников. Wasm сейчас ~1,47 МБ raw / ~844 КБ gzip из-за встроенных PNG-заглушек (выше потолка GDD 1,2 МБ) — потом вынести в `dist/assets/`.
3. Ответить на оставшиеся D-2, D-4…D-7 и D-V2-1 (источник арта). D-1 (гибрид C), D-3 и D-8 (публичный репозиторий) уже закрыты.
4. Production уже живой с `feat/vercel-deploy`. Обновления каталога деплоить как **preview** ветки `feat/more-purchases`, не заменять production и не сливать в `main` без явного «можно».
5. Задание для другой модели лежит в корне: `TASK_FOR_OTHER_MODEL.md` (изолированная студия `tools/save_studio/`, ветка `feat/save-studio`).
6. **Уникальные спрайты 64 новых покупок (30.11.2026).** Каждая новая позиция каталога получила свой `bld_{id}.png` в стиле исходных `bld_*`; поле `tint` для них снято. Исходные 32 спрайта не трогали. Подробности — `docs/ART_PROVENANCE.md`. Ветка `feat/more-purchases`, production не трогали.
7. **Safari / Retina (30.11.2026).** После 96 уникальных спрайтов Safari на Retina стал лагать: `high_dpi: true` давал framebuffer 2560×1440 (и больше) при CSS 1280×720. `rdg_compat.js` ограничивает `devicePixelRatio` до 1 только в Apple WebKit (Chrome/Brave без изменений). Полифилы VAO/instancing по-прежнему только если нативного расширения нет. Заголовки кэша: wasm 7 дней, `/assets` 30 дней. Ветка `feat/more-purchases`, production не трогали.
8. **Brave Shields (30.11.2026).** Если Shields включены, карточки покупок на рынке могли не рисоваться: miniquad требует `OES_vertex_array_object` / `ANGLE_instanced_arrays`, а Brave 1.93+ при fingerprinting (особенно Strict) прячет расширения или портит `getParameter`. Исправление — `app/web/rdg_compat.js` (полифилы, безопасный `getParameter`) и запасной localStorage в `rdg_storage.js`. Production не трогали; фикс на `feat/more-purchases` / preview. `GDD.md` не меняли.


---

# English (short)

Monetopolis is a Rust + macroquad 2D financial-sim prototype (Kiyosaki-inspired ideas, not a licensed product) that builds to WebAssembly for static hosting. Checkout this folder on a Mac, install rustup + the `wasm32-unknown-unknown` target (no `libasound` on macOS), then:

```bash
cd app && cargo test && cargo run --release
./build.sh && cd dist && python3 -m http.server 8000   # stop with Ctrl+C
```

Design v2 is implemented in this prototype (chibi hero in the foreground, cartoon town, 4 AI rivals sharing the market, speech bubbles, leaderboard). Look is approved; final art is still open (D-V2-1). Details: `docs/DESIGN_V2.md`, screenshots in `docs/screenshots/`. Public repo: https://github.com/Nixter77/Monetopolis. Commit green work and use a normal push only (no force-push). Use feature branches and ask nixter before merging into `main`. Vercel Hobby deploy is the prebuilt `site/` folder; ask before merging into `main`. Do not commit secrets. Do not overwrite `GDD.md` or `tools/economy_sim.py`. Keep `rdg_core` free of macroquad and keep `cargo test` green. Full map, pending decisions (D-2, D-4…D-7, D-V2-*) and next steps are in the Russian sections above and in `AGENTS.md`. D-1 was decided by nixter on 2026-11-29 as hybrid C; D-8 (public repo) on 2026-11-30. Catalog is 96 assets (12 per tier); production on `main` @ `4ae5d85` is that catalog. Isolated briefs: `TASK_FOR_OTHER_MODEL.md` (save studio, `feat/save-studio`) and `TASK_GROK_BUILD_WEB.md` (parallel web perf/graphics, `integration/web-v2`; preview only, no main/prod without nixter).
