# Спрайты «Монетополис»

Все игровые спрайты и фоны лежат в статике и грузятся асинхронно через `app/src/ui/sprites.rs` (в `build.sh` копируются в `dist/assets/sprites/`), не раздувая `rich-dad-game.wasm`.

## Структура
- `backgrounds/` — полноэкранные фоны 1280×720 (PNG-8):
  - `bg_title.png` — заставка (и затемнённая подложка профессии/меню)
  - `bg_board_meadow.png` — стартовая лужайка (тиры T1–T2)
  - `bg_board_street.png` — городской бульвар (тиры T3–T4)
  - `bg_board_city.png` — мегаполис у залива (тиры T5–T8)
  - `bg_market.png` — улица рынка (экран Рынка V2-3)
- `buildings/` — изометрические 3/4 здания (256×256 RGBA PNG, прозрачный фон), **32/32 уникальных спрайта**:
  - `bld_t1_lemonade.png`, `bld_t1_coffee_cart.png`, `bld_t1_donut_kiosk.png`, `bld_t1_scooters.png` (все 4 уникальных T1)
  - `bld_t2_room.png`, `bld_t2_studio.png`, `bld_t2_flat.png`, `bld_t2_shop.png` (все 4 уникальных T2)
  - `bld_t3_cafe.png`, `bld_t3_carwash.png`, `bld_t3_laundry.png`, `bld_t3_hostel.png` (все 4 уникальных T3)
  - `bld_t4_apartments8.png`, `bld_t4_office_floor.png`, `bld_t4_mall.png`, `bld_t4_bakery_chain.png` (все 4 уникальных T4)
  - `bld_t5_packaging.png`, `bld_t5_plastics.png`, `bld_t5_food_plant.png`, `bld_t5_electronics.png` (все 4 уникальных T5 — Заводы)
  - `bld_t6_solar.png`, `bld_t6_seaport.png`, `bld_t6_logistics.png`, `bld_t6_petrochem.png` (все 4 уникальных T6 — Корпорации)
  - `bld_t7_bank.png`, `bld_t7_telecom.png`, `bld_t7_airport.png`, `bld_t7_energy.png` (все 4 уникальных T7 — Инфраструктура)
  - `bld_t8_monetia.png`, `bld_t8_groshia.png`, `bld_t8_dukatia.png`, `bld_t8_taleria.png` (все 4 уникальных T8 — Страны)
  - `bld_t2.png` … `bld_t8.png` (представители тиров T2–T8; оставлены как фолбэки)
- `characters/` — `char_npc_realtor.png` (агент на Рынке), `char_npc_monty.png` (Дядя Монти), `char_hero_back.png` (герой со спины без овала), `char_hero_{happy,rich,worried,bankrupt}.png` (4 эмоции героя), `char_rival_{business,coder,tycoon,teacher,farmer}.png` (5 чистых портретов соперников)
- `ui/` — 8 UI-иконок (`ui_icon_{coin,flow,expense,calendar,market,portfolio,events,trophy}.png`), `ui_icon_bank.png`, `ui_badge_flagship.png`, `ui_icon_wheel.png` (беличье колесо 128×128), `ui_trap_car.png`, `ui_trap_vacation.png` (256×256)
- `placeholders/` — резервный фоллбэк (полностью заменён на чистовые спрайты в `characters/`)
