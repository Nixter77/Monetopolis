#!/usr/bin/env python3
"""Procedural placeholder SFX for rich-dad-game. No external samples: all sounds are synthesized.
Usage: python3 gen_sfx.py   (needs numpy, scipy; ffmpeg with libvorbis for .ogg)"""
import subprocess, numpy as np
from scipy.io import wavfile
SR = 44100
PEAK = 10 ** (-3 / 20)  # -3 dBFS
rng = np.random.default_rng(42)

def t(d): return np.arange(int(SR * d)) / SR
def env(n, a, d_tau):
    x = np.arange(n) / SR
    att = np.clip(x / a, 0, 1)
    return att * np.exp(-x / d_tau)
def fade_out(s, ms=10):
    k = int(SR * ms / 1000); s[-k:] *= np.linspace(1, 0, k); return s
def bell(f, d, tau, partials=((1, 1.0), (2.76, 0.35), (5.4, 0.12))):
    x = t(d); s = np.zeros_like(x)
    for m, g in partials:
        s += g * np.sin(2 * np.pi * f * m * x) * np.exp(-x / (tau / m ** 0.7))
    return s * np.clip(x / 0.003, 0, 1)

def coin_click():
    d = 0.15; x = t(d)
    s = bell(2600, d, 0.04, ((1, 1), (1.5, 0.5), (2.3, 0.25)))
    st = int(0.045 * SR); seg = 0.7 * bell(3400, d - 0.045, 0.035, ((1, 1), (1.6, 0.4)))
    s[st:st + len(seg)] += seg[:len(s) - st]
    click = rng.standard_normal(len(x)) * env(len(x), 0.0005, 0.003) * 0.3
    return s + click

def balance_chime():
    d = 0.8; out = np.zeros(int(SR * d))
    for i, f in enumerate((523.25, 659.25, 783.99, 1046.5)):  # C-E-G-C arpeggio
        st = int(i * 0.09 * SR); seg = bell(f, d - i * 0.09, 0.35)
        seg = seg[:len(out) - st]; out[st:st + len(seg)] += seg * (0.8 + 0.07 * i)
    return out

def loss_hit():
    d = 0.4; x = t(d)
    f = 140 * np.exp(-x / 0.12) + 55           # pitch drop thump
    ph = 2 * np.pi * np.cumsum(f) / SR
    body = np.sin(ph) * env(len(x), 0.004, 0.11)
    noise = rng.standard_normal(len(x))
    b = np.ones(40) / 40; noise = np.convolve(noise, b, 'same')  # dull lowpass
    return body + 0.25 * noise * env(len(x), 0.002, 0.04)

def new_asset_ding():
    d = 0.6
    return bell(1318.5, d, 0.22) + 0.5 * bell(1975.5, d, 0.15)

def render(name, s):
    s = fade_out(s.astype(np.float64))
    s = s / np.max(np.abs(s)) * PEAK
    wavfile.write(f"{name}.wav", SR, (s * 32767).astype(np.int16))
    subprocess.run(["ffmpeg", "-y", "-loglevel", "error", "-i", f"{name}.wav",
                    "-c:a", "libvorbis", "-q:a", "5", f"{name}.ogg"], check=True)

if __name__ == "__main__":
    for fn in (coin_click, balance_chime, loss_hit, new_asset_ding):
        render("sfx_" + fn.__name__, fn())
