#!/usr/bin/env python3
"""Генератор 6 недостающих SFX (GDD §6.1) на чистой стандартной библиотеке Python.
Формат: WAV 22 050 Гц, 16 бит, моно, пик -3 dBFS, fade-out 10 мс.
Использование: python3 assets/sfx/gen_extra_sfx.py
"""
import math
import os
import random
import struct
import wave

SR = 22050
PEAK = 10 ** (-3.0 / 20.0)  # -3 dBFS
RNG = random.Random(2026)


def make_buf(dur: float) -> list[float]:
    return [0.0] * max(1, int(SR * dur))


def add_bell(buf: list[float], start_s: float, freq: float, dur_s: float, tau: float,
             gain: float = 1.0, partials=((1.0, 1.0), (2.76, 0.35), (5.4, 0.12))):
    st = int(start_s * SR)
    n = int(dur_s * SR)
    att_n = max(1, int(0.003 * SR))
    for i in range(n):
        idx = st + i
        if idx >= len(buf):
            break
        x = i / SR
        att = min(1.0, (i + 1) / att_n)
        s = 0.0
        for m, g in partials:
            t_m = tau / (m ** 0.7)
            s += g * math.sin(2.0 * math.pi * freq * m * x) * math.exp(-x / max(1e-4, t_m))
        buf[idx] += gain * att * s


def add_tone_sweep(buf: list[float], start_s: float, f0: float, f1: float, dur_s: float,
                   tau: float, gain: float = 1.0):
    st = int(start_s * SR)
    n = int(dur_s * SR)
    att_n = max(1, int(0.005 * SR))
    phase = 0.0
    for i in range(n):
        idx = st + i
        if idx >= len(buf):
            break
        x = i / SR
        k = x / max(1e-4, dur_s)
        f = f0 + (f1 - f0) * k
        phase += 2.0 * math.pi * f / SR
        att = min(1.0, (i + 1) / att_n)
        env = att * math.exp(-x / tau)
        buf[idx] += gain * math.sin(phase) * env


def add_click(buf: list[float], start_s: float, dur_s: float, tau: float, gain: float = 0.35):
    st = int(start_s * SR)
    n = int(dur_s * SR)
    prev = 0.0
    for i in range(n):
        idx = st + i
        if idx >= len(buf):
            break
        x = i / SR
        raw = RNG.uniform(-1.0, 1.0)
        # мягкий однополюсный фильтр
        prev = 0.55 * prev + 0.45 * raw
        env = math.exp(-x / tau)
        buf[idx] += gain * prev * env


def sfx_sell_asset() -> list[float]:
    # 0.25 с: кассовый щелчок + нисходящая стопка монет
    buf = make_buf(0.25)
    add_click(buf, 0.0, 0.03, 0.005, gain=0.45)
    add_bell(buf, 0.0, 2900.0, 0.14, 0.035, gain=0.8)
    add_bell(buf, 0.055, 2200.0, 0.14, 0.040, gain=0.75)
    add_bell(buf, 0.11, 1650.0, 0.14, 0.045, gain=0.7)
    return buf


def sfx_ui_click() -> list[float]:
    # 0.05 с: мягкий сухой деревянно-металлический тик
    buf = make_buf(0.05)
    add_bell(buf, 0.0, 1250.0, 0.04, 0.008, gain=0.7, partials=((1.0, 1.0), (2.1, 0.3)))
    add_click(buf, 0.0, 0.015, 0.003, gain=0.35)
    return buf


def sfx_crisis() -> list[float]:
    # 0.70 с: два низких нисходящих тона (малая секунда, без сирен)
    buf = make_buf(0.70)
    add_tone_sweep(buf, 0.0, 196.0, 174.6, 0.32, 0.14, gain=0.9)   # G3 -> F3
    add_tone_sweep(buf, 0.22, 164.8, 123.5, 0.46, 0.18, gain=1.0)  # E3 -> B2
    add_click(buf, 0.0, 0.06, 0.02, gain=0.2)
    return buf


def sfx_lucky() -> list[float]:
    # 0.50 с: быстрая восходящая искра + блеск
    buf = make_buf(0.50)
    notes = [659.25, 880.0, 1046.5, 1318.5, 1567.98]
    for k, f in enumerate(notes):
        add_bell(buf, k * 0.055, f, 0.50 - k * 0.055, 0.12, gain=0.7 + 0.08 * k)
    return buf


def sfx_build_upgrade() -> list[float]:
    # 0.90 с: двойной динь + короткий стук штампа
    buf = make_buf(0.90)
    add_tone_sweep(buf, 0.0, 160.0, 75.0, 0.14, 0.045, gain=0.85)
    add_click(buf, 0.0, 0.04, 0.01, gain=0.4)
    add_bell(buf, 0.10, 1046.5, 0.45, 0.18, gain=0.85)
    add_bell(buf, 0.24, 1567.98, 0.65, 0.25, gain=1.0)
    return buf


def sfx_escape() -> list[float]:
    # 1.80 с: праздничный мажорный перезвон + россыпь монет
    buf = make_buf(1.80)
    chord = [523.25, 659.25, 783.99, 1046.5, 1318.5, 1567.98]
    for k, f in enumerate(chord):
        add_bell(buf, k * 0.075, f, 1.80 - k * 0.075, 0.48, gain=0.75 + 0.05 * k)
    # россыпь монет во второй половине
    for k in range(8):
        st = 0.55 + k * 0.09
        freq = 2400.0 + (k % 4) * 380.0
        add_bell(buf, st, freq, 0.22, 0.05, gain=0.45)
    return buf


def save_wav(path: str, buf: list[float]):
    fade_n = min(len(buf), int(SR * 0.010))
    for i in range(fade_n):
        idx = len(buf) - fade_n + i
        buf[idx] *= 1.0 - (i + 1) / fade_n
    peak = max((abs(x) for x in buf), default=1.0)
    scale = (PEAK / peak) if peak > 1e-12 else 1.0
    pcm = bytearray()
    for x in buf:
        v = max(-1.0, min(1.0, x * scale))
        pcm.extend(struct.pack("<h", int(round(v * 32767.0))))
    with wave.open(path, "wb") as wf:
        wf.setnchannels(1)
        wf.setsampwidth(2)
        wf.setframerate(SR)
        wf.writeframes(bytes(pcm))


def main():
    out_dir = os.path.dirname(os.path.abspath(__file__))
    items = [
        ("sfx_sell_asset.wav", sfx_sell_asset),
        ("sfx_ui_click.wav", sfx_ui_click),
        ("sfx_crisis.wav", sfx_crisis),
        ("sfx_lucky.wav", sfx_lucky),
        ("sfx_build_upgrade.wav", sfx_build_upgrade),
        ("sfx_escape.wav", sfx_escape),
    ]
    for name, fn in items:
        p = os.path.join(out_dir, name)
        save_wav(p, fn())
        print(f"{name}: {os.path.getsize(p)} байт")


if __name__ == "__main__":
    main()
