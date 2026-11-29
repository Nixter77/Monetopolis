#!/usr/bin/env python3
"""Четыре старых SFX → 22050 Гц, 16-bit mono PCM, пик как у шести новых.

Только стандартная библиотека. Имена файлов не меняются.
Запуск из корня репозитория: python3 assets/sfx/normalize_sfx.py
"""
import math
import os
import struct
import wave

SR = 22050
HERE = os.path.dirname(os.path.abspath(__file__))
OLD = [
    "sfx_coin_click.wav",
    "sfx_new_asset_ding.wav",
    "sfx_balance_chime.wav",
    "sfx_loss_hit.wav",
]
NEW = [
    "sfx_sell_asset.wav",
    "sfx_ui_click.wav",
    "sfx_crisis.wav",
    "sfx_lucky.wav",
    "sfx_build_upgrade.wav",
    "sfx_escape.wav",
]


def read_mono(path):
    with wave.open(path, "rb") as w:
        ch = w.getnchannels()
        sw = w.getsampwidth()
        sr = w.getframerate()
        raw = w.readframes(w.getnframes())
    if sw == 1:
        vals = [((b - 128) / 128.0) for b in raw]
    elif sw == 2:
        n = len(raw) // 2
        vals = [s / 32768.0 for s in struct.unpack("<" + "h" * n, raw)]
    elif sw == 3:
        vals = []
        for i in range(0, len(raw), 3):
            v = raw[i] | (raw[i + 1] << 8) | (raw[i + 2] << 16)
            if v & 0x800000:
                v -= 0x1000000
            vals.append(v / 8388608.0)
    elif sw == 4:
        n = len(raw) // 4
        vals = [s / 2147483648.0 for s in struct.unpack("<" + "i" * n, raw)]
    else:
        raise SystemExit(f"{path}: ширина сэмпла {sw} не поддерживается")
    if ch > 1:
        mono = []
        for i in range(0, len(vals), ch):
            mono.append(sum(vals[i:i + ch]) / ch)
        vals = mono
    return sr, vals


def peak(samples):
    m = 0.0
    for s in samples:
        a = abs(s)
        if a > m:
            m = a
    return m


def resample(samples, sr_in):
    if sr_in == SR:
        return list(samples)
    n_out = max(1, int(round(len(samples) * SR / sr_in)))
    out = []
    last = len(samples) - 1
    for i in range(n_out):
        x = i * sr_in / SR
        i0 = int(math.floor(x))
        if i0 >= last:
            out.append(samples[last])
            continue
        f = x - i0
        out.append(samples[i0] * (1.0 - f) + samples[i0 + 1] * f)
    return out


def write_pcm(path, samples):
    ints = []
    for s in samples:
        v = int(round(s * 32767.0))
        if v > 32767:
            v = 32767
        elif v < -32768:
            v = -32768
        ints.append(v)
    raw = struct.pack("<" + "h" * len(ints), *ints)
    with wave.open(path, "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(SR)
        w.writeframes(raw)


def main():
    peaks = []
    for name in NEW:
        _, samples = read_mono(os.path.join(HERE, name))
        peaks.append(peak(samples))
    target = sum(peaks) / len(peaks)
    if target < 1e-6:
        raise SystemExit("у новых WAV нулевой пик")
    print(f"целевой пик (средний по 6 новым): {target:.6f} ({20 * math.log10(target):.2f} dBFS)")
    for name in OLD:
        path = os.path.join(HERE, name)
        sr, samples = read_mono(path)
        out = resample(samples, sr)
        src = peak(out)
        if src < 1e-9:
            raise SystemExit(f"{name}: тишина")
        gain = target / src
        out = [s * gain for s in out]
        write_pcm(path, out)
        _, check = read_mono(path)
        got = peak(check)
        print(f"{name}: {sr} Гц → {SR} Гц, кадров {len(check)}, пик {got:.6f}")


if __name__ == "__main__":
    main()
