# Задание #2 для Grok Build — Серверный слой рекордов `v1.1` с античитом (`leaderboard_api/`, веха `M4-5`)

Это новое автономное задание для **Grok Build** по игре **«Монетополис»**. Оно полностью изолировано от основной ветки разработки (UI, графика, ассеты и локальный сервер в `app/`) и от прошлых задач в `tools/`.

---

## 0. Жёсткие границы доступа (чтобы не конфликтовать)

### Разрешено создавать и редактировать ТОЛЬКО:
- `leaderboard_api/**` — новый самостоятельный Cargo-крейт, тесты и JS-заготовка клиента;
- `docs/LEADERBOARD_API.md` — документация API, схема данных и инструкция по деплою на Vercel.

### ЗАПРЕЩЕНО трогать или запускать там сборку:
- **НЕ редактировать** ничего в `app/`, `data/`, `assets/`, `tools/`, `GDD.md`, `HANDOFF.md`, `README.md`, `docs/ROADMAP.md`, `docs/NEXT_MODELS_HANDOFF.md`, `docs/BALANCE*.md`.
- **НЕ запускать** `cargo` или `./build.sh` внутри `app/` — свой код собирается и тестируется строго из папки `leaderboard_api/` (в `leaderboard_api/target/`).
- **НЕ трогать** порт `8765` и процесс HTTP-сервера на `app/dist/` (`localhost:8765`).
- **НЕ создавать** `.env`, **НЕ хардкодить** ключи/токены, **НЕ запускать** `git init` и деплой на Vercel, **НЕ добавлять** сторонние крейты сверх уже кэшированных в `app/Cargo.lock` (`serde`, `serde_json`), чтобы проект собирался офлайн мгновенно.
- Нигде в сообщениях об ошибках, комментариях для UI и в JS-заготовке не использовать запрещённые строки (`Cashflow`, `Rich Dad`, `Fast Track`).

---

## 1. Цель задачи (`docs/ROADMAP.md` §M4-5, `docs/ARCHITECTURE.md` §7)

Сделать полностью рабочий, протестированный и готовый к подключению на Vercel **античит-сервис таблицы рекордов (`leaderboard_api/`)**, который **не доверяет** числам, присланным браузером, а заново прогоняет весь забег на сервере через детерминированное ядро `rdg_core::State::replay(...)` и сверяет состояние.

---

## 2. Что реализовать в `leaderboard_api/`

### 2.1. `leaderboard_api/Cargo.toml`
- Отдельный пакет `leaderboard_api`, `edition = "2021"`.
- Зависимости (только уже имеющиеся локально):
  - `rdg_core = { package = "rich-dad-game", path = "../app" }`
  - `serde = { version = "1", features = ["derive"] }`
  - `serde_json = "1"`
- Бинарь по умолчанию или `[[bin]] name = "leaderboard_server"` (`src/bin/server.rs`).

### 2.2. Античит-валидатор (`src/verify.rs` или в модуле библиотеки `src/lib.rs`)
Определи структуры и чистую функцию `verify_and_score(&GameData, &ScoreSubmission) -> Result<VerifiedScore, ApiError>`:

- **Вход (`ScoreSubmission`, `Deserialize`)**:
  - `player_name: String`
  - `profession: String`
  - `seed: u64`
  - `rival_count: usize` (`0` или `3..=5`)
  - `target_t: u32`
  - `action_log: Vec<rdg_core::model::LoggedAction>`
  - `claimed_fnv: Option<String>` (опциональная сверка хэша состояния клиента с серверным `state_fnv`)
  - `submitted_at_ms: Option<u64>` (для порядка при равенстве показателей; на сервере можно подставлять fallback, без зависимости от системного времени в тестах).
- **Валидация входа**:
  - `player_name`: обрезать пробелы; длина `1..=24` символов (по `chars().count()`), запретить управляющие символы (ASCII control) и пустое имя → `ApiError::BadRequest("Введите имя от 1 до 24 символов")`.
  - `profession`: должна существовать в `d.bal.professions` → иначе `ApiError::BadRequest`.
  - `rival_count`: допустимы только `0` (одиночный забег) или `3..=5` → иначе `ApiError::BadRequest`.
  - `target_t`: `1..=9000` (иначе `400` / защита от DoS).
  - `action_log.len()`: `<= 4000`, и ни один `LoggedAction.t > target_t` → иначе `ApiError::BadRequest`.
- **Серверный пересчёт (`rdg_core::State::replay`)**:
  - Вызвать `State::replay(d, &sub.profession, sub.seed, sub.rival_count, sub.target_t, &sub.action_log)`.
  - Если `replay` вернул `Err(e)` (нелегальное действие, нехватка кэша, попытка обойти правила) → отклонить как `ApiError::InvalidRun(...)` (HTTP `422`).
  - Если `state.bankrupt` → отклонить (`422`, банкроты не попадают в зал славы).
  - Посчитать серверный хэш `let fnv = format!("{:016x}", rdg_core::save::state_fnv(&state));` и, если передан `claimed_fnv`, сравнить без учёта регистра; при несовпадении → `422` («Контрольная сумма забега не совпала»).
  - Вычислить итоговый **`VerifiedScore` (`Serialize`, `Deserialize`, `Clone`, `PartialEq`)**:
    - `player_name`, `profession`, `rival_count`, `seed`, `ticks: state.t`
    - `mode`: `"solo"` если `rival_count == 0`, иначе `"rivals"`
    - `net_worth: state.net_worth()`
    - `passive: state.last.passive`
    - `escaped_t: state.stats.escaped_t`
    - `won_t: state.stats.won_t`
    - `max_tier: state.max_tier`
    - `state_fnv: fnv`

### 2.3. Хранилище, дедупликация и сортировка (`src/store.rs`)
- **Правило сортировки ТОПа** (от лучшего результата к худшему):
  1. Сначала победители (`won_t.is_some()`), по возрастанию `won_t` (кто быстрее удержал 3 страны × 12 мес.);
  2. Затем вышедшие из крысиных бегов (`escaped_t.is_some()`), по возрастанию `escaped_t`;
  3. Затем по убыванию `net_worth` (`total_cmp`);
  4. При полном равенстве — по возрастанию `ticks`, затем по `state_fnv`.
- **Идемпотентность (дедупликация)**:
  - Повторная отправка того же `(player_name, seed, state_fnv)` не создаёт дубль (возвращает существующую запись с флагом `duplicate: true` и текущей позицией `rank` в общем рейтинге).
- **Интерфейс `LeaderboardStore` и реализации**:
  1. `MemoryStore` — потокобезопасное хранилище в памяти (для unit/integration-тестов и dev-сервера);
  2. `FileStore` — атомарное сохранение в JSON-файл (`write temp + rename`) для локальных прогонов без внешней БД;
  3. `UpstashSpec` — чистые конструкторы HTTP-запросов для Upstash Redis REST API (`/pipeline` или `ZADD`/`HSET`/`GET`), читающие настройки **только** из аргументов или `std::env::var("KV_REST_API_URL")` / `KV_REST_API_TOKEN` (сетевые вызовы делать не нужно — достаточно корректно формировать URL, `Authorization: Bearer ...` и JSON-тело и покрыть тестами).

### 2.4. Транспорт-независимый HTTP-роутер (`src/http.rs`)
Реализуй чистую функцию `handle_request(d: &GameData, store: &mut dyn LeaderboardStore, req: HttpRequest) -> HttpResponse`:
- Поддержать маршруты:
  - `GET /api/health` → `200 OK` `{"ok":true,"service":"monetopolis-leaderboard"}`
  - `OPTIONS /*` → `204 No Content` с CORS-заголовками (`Access-Control-Allow-Origin: *`, `Access-Control-Allow-Methods: GET, POST, OPTIONS`, `Access-Control-Allow-Headers: Content-Type`)
  - `POST /api/score` → ограничение тела `<= 256 КБ` (`413` при превышении), парсинг JSON, `verify_and_score`, сохранение в `store`, возврат `200`/`201` с `{ "score": VerifiedScore, "rank": usize, "duplicate": bool }`
  - `GET /api/top` → query-параметры `profession` (`all|courier|teacher|engineer`), `mode` (`all|solo|rivals`), `limit` (`1..=100`, по умолчанию `20`); ответ `200 OK` с заголовком `Cache-Control: public, max-age=30` и `{ "entries": [...], "total": usize }`.
  - Неизвестный путь → `404`, неверный метод → `405`, битый JSON → `400` с понятными русскими сообщениями.

### 2.5. Локальный dev-сервер на `std::net::TcpListener` (`src/bin/server.rs`)
- Читает `PORT` из env (по умолчанию `8790`, адрес `127.0.0.1:PORT`) и опциональный `LEADERBOARD_FILE` для `FileStore` (иначе `MemoryStore`).
- Умеет разбирать HTTP/1.1 запросы (`Content-Length`), вызывать `handle_request` и отдавать HTTP-ответ.
- Важно: при ручной проверке через `curl` обязательно останавливать сервер после теста — не оставлять фоновый процесс висеть!

### 2.6. Черновик JS-клиента (`leaderboard_api/web_client_draft.js`)
- Автономный ES/browser-скрипт без зависимостей с двумя функциями `submitScore(apiBase, payload)` и `fetchTop(apiBase, filters)` (описаны типы полей, таймаут через `AbortController`, безопасная обработка офлайна/ошибок без падения игры). В `app/web/` его НЕ подключать — только подготовить как чистый артефакт для следующей интеграции.

---

## 3. Тесты и документация

1. **Тесты внутри `leaderboard_api/`** (`cd leaderboard_api && cargo test`):
   - валидный прогон `solo` с `Buy` + `Upgrade` + `Refinance` + `Repay` + `Sell` + `ResolveEvent` → `200/201`, точный серверный `net_worth` и `state_fnv`;
   - валидный прогон с 4 ИИ-соперниками (`mode == "rivals"`);
   - античит: отклонение битого `action_log` (невозможная покупка/апгрейд без кэша), завышенного `claimed_fnv`, банкротного забега, пустого/длинного имени, `target_t > 9000`, тела `> 256 КБ`;
   - сортировка (победитель быстрее > вышедший быстрее > выше ЧС) и фильтрация по профессии и режиму;
   - идемпотентность при повторной отправке того же забега;
   - `FileStore` roundtrip (запись, переоткрытие, чтение);
   - проверка `UpstashSpec` формирования JSON-команд;
   - тест HTTP-роутера (`POST /api/score`, `GET /api/top`, `OPTIONS`, `400`, `404`, `405`, `413`, `422`).
2. **Документ [`docs/LEADERBOARD_API.md`](file:///Users/nikolay/gemini_projekts/mometopolis/docs/LEADERBOARD_API.md)** на русском языке:
   - схема эндпоинтов, примеры запросов/ответов JSON;
   - как устроен античит через `State::replay` (и почему клиентский `net_worth` не принимается);
   - памятка для подключения в Vercel (`vercel_runtime` функции `api/score.rs`, `api/top.rs` + переменные `KV_REST_API_URL`/`KV_REST_API_TOKEN`) и подключения `web_client_draft.js`.

---

## 4. Критерии приёмки

- `cd leaderboard_api && cargo test` и `cd leaderboard_api && cargo test --release` проходят на 100% с **0 предупреждениями компилятора**.
- Ни один файл вне `leaderboard_api/**` и `docs/LEADERBOARD_API.md` не изменён и не удалён.
- Локальный сервер `8790` (если запускался для smoke-теста) остановлен; сервер на `8765` и `app/dist/` не затронуты.
- В финальном ответе привести точное число прошедших тестов, список созданных файлов и пример реального ответа `/api/score` и `/api/top` (из теста или локального smoke-прогона).
