# Патч координатору: ленивая загрузка атласов

Поток 2 **не менял** `app/src/main.rs` и `app/src/ui/app.rs`.
Пока патч не влит, `Sprites::load()` по-прежнему грузит boot, фоны доски/рынка и все тиры зданий.
Игра на текущем `main.rs` не ломается: `building_of` / `building_look` / `draw_building` по-прежнему отдают текстуру по id.

`ensure_tier` — `async`. `open_market` синхронный, поэтому из него только `queue_tier`.
Главный цикл делает `await pump()`, а `pump` уже зовёт `ensure_tier` (текущий тир и соседи).

## 1. `app/src/main.rs`

Было (сейчас около строки 35):

```rust
let sprites = Sprites::load().await;
```

Стало:

```rust
let sprites = Sprites::load_boot().await;
```

В цикле кадра, **до** `app.frame(&mut g)`:

```rust
app.sprites.pump().await;
```

`load_boot` грузит фон титула, UI и героя/портреты. Здания и фоны луга/улицы/города/рынка — нет.

Фоны доски нужны главному экрану, фон рынка — витрине. Один раз, когда игрок уходит с титула
(или сразу после `load_boot`, если бюджет трансфера позволяет):

```rust
app.sprites.ensure_scene_backgrounds().await;
```

Проще и безопаснее для картинки — вызвать это сразу после `load_boot`, до цикла.
Тогда критический путь титула всё равно можно оставить на `load_boot`, а фоны доски
докачать на экране выбора профессии (там ещё нет доски). Минимальный рабочий вариант:
сразу после `load_boot`.

## 2. `app/src/ui/app.rs` (только текст патча, файл не трогать потоком 2)

`open_market` (сейчас около строки 586), после `self.market_tier = tier_n;`:

```rust
self.sprites.queue_tier(tier_n);
```

Переключение вкладки тира в `draw_market` (сейчас `self.market_tier = t;` около строки 1314):

```rust
self.market_tier = t;
self.sprites.queue_tier(t);
```

`queue_tier` синхронный. Не вставляйте `.await` в `open_market` и `draw_market`.

Рекомендация, не обязательная для компиляции: при входе на главный экран
(`new_game` / продолжение сейва) тоже `queue_tier` для тиров уже купленных активов
(хотя бы T1). Иначе доска рисует цветные фолбэки, пока игрок не откроет рынок.
`pump` в главном цикле подхватит очередь на следующем кадре и вызовет `ensure_tier`.

## 3. Поиск файлов

Нативный бинарник смотрит, по порядку: `dist/assets/atlases/`, `../dist/assets/atlases/`,
`assets/atlases/`, `../assets/atlases/`. На wasm — только `assets/atlases/` от корня сайта.
Нет манифеста или PNG — остаются отдельные `assets/sprites/**/*.png`.

Грузится **PNG**. WebP рядом лежит для деплоя, но `macroquad` 0.4 / `image` 0.24
без фичи `webp` в `from_file` **паникует**, а не возвращает ошибку. Не подставляйте
`.webp` в `load_texture`, пока поток 3 не включит декодер (это правка `Cargo.toml`, не наша).
Safari умеет и PNG, и WebP; сейчас игра отдаёт ему PNG.
