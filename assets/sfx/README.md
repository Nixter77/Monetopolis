# sfx
Звуки .ogg (Vorbis, 44.1 kHz, моно, −14 LUFS). Имена `sfx_<событие>.ogg`: sfx_coin_pickup, sfx_buy_asset, sfx_sell_asset, sfx_gain, sfx_loss, sfx_build_upgrade, sfx_ui_click. Лицензию каждого файла (CC0/CC-BY + автор) записывать сюда.

## Временные процедурные звуки (gen_sfx.py)
Лицензия: собственная, CC0. Сгенерированы скриптом `gen_sfx.py` (numpy+scipy, OGG через ffmpeg/libvorbis), без чужих сэмплов. WAV 44.1 кГц моно 16 бит + OGG-копии, пик −3 dBFS, fade-out 10 мс, без клиппинга. Перегенерировать: `python3 gen_sfx.py` (детерминированно, seed 42).
- sfx_coin_click (0.15 с) — клик монеты при покупке
- sfx_balance_chime (0.80 с) — арпеджио C-E-G-C при росте баланса
- sfx_loss_hit (0.40 с) — мягкий низкий удар при убытке
- sfx_new_asset_ding (0.60 с) — «динь» при новом активе
Громкость нормализована по пику, не по −14 LUFS: это заглушки.
