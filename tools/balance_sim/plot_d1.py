#!/usr/bin/env python3
"""График сравнения вариантов D-1. cd tools/balance_sim && python3 plot_d1.py"""
from pathlib import Path
import csv
import json
import matplotlib.pyplot as plt
import matplotlib.patches as mpatches

HERE = Path(__file__).resolve().parent
RES = HERE / "results"
OUT = RES / "d1_compare.png"

data = json.loads((RES / "d1_summary.json").read_text())

# порядок и подписи на графике (информационную строку client_4x показываем отдельно тонкой линией)
ORDER = ["baseline", "A", "B", "C"]
LABELS = {
    "baseline": "База\n(темп GDD)",
    "A": "A. Часы\nпосле выхода",
    "B": "B. Дешевле\nT5–T8",
    "C": "C. Гибрид",
}
COLORS = {
    "baseline": "#3D405B",
    "A": "#2DC653",
    "B": "#E07A5F",
    "C": "#3D5A80",
}
METRICS = [
    ("escape", "Выход из бегов"),
    ("t5_factory", "Первый завод"),
    ("t8_country", "Первая страна"),
    ("win_3_countries", "Три страны"),
]

def med(vid, key):
    return data[vid][key]["min_median"]

def band(vid, key):
    m = data[vid][key]
    return m["min_p10"], m["min_median"], m["min_p90"]

fig, axes = plt.subplots(2, 1, figsize=(11.2, 9.2), gridspec_kw={"height_ratios": [1.15, 1]})
fig.patch.set_facecolor("#F7F4EE")
for ax in axes:
    ax.set_facecolor("#F7F4EE")

# --- верх: столбцы минут ---
ax = axes[0]
n_m = len(METRICS)
n_v = len(ORDER)
width = 0.18
x0 = list(range(n_m))
for i, vid in enumerate(ORDER):
    xs = [x + (i - (n_v - 1) / 2) * (width + 0.02) for x in x0]
    vals = [med(vid, k) for k, _ in METRICS]
    bars = ax.bar(xs, vals, width, color=COLORS[vid], label=LABELS[vid].replace("\n", " "), zorder=3)
    for x, (k, _) in zip(xs, METRICS):
        p10, p50, p90 = band(vid, k)
        ax.plot([x, x], [p10, p90], color="#1A1A1A", lw=1.0, zorder=4)
        ax.plot([x - 0.04, x + 0.04], [p10, p10], color="#1A1A1A", lw=1.0, zorder=4)
        ax.plot([x - 0.04, x + 0.04], [p90, p90], color="#1A1A1A", lw=1.0, zorder=4)
        ax.text(x, p50 + 4, f"{p50:.0f}", ha="center", va="bottom", fontsize=7.5, color="#1A1A1A")

# цель «заводы 20–40»
ax.axhspan(20, 40, color="#2DC653", alpha=0.12, zorder=0)
ax.axhline(29, color="#6B705C", ls="--", lw=0.9, zorder=1)
ax.axhline(200, color="#9B2226", ls="--", lw=0.9, zorder=1)
ax.text(3.55, 31, "цель выхода ≈ 29 мин", fontsize=8, color="#6B705C", ha="right")
ax.text(3.55, 204, "цель Resercher: 3 страны ≈ 3 ч 20 мин", fontsize=8, color="#9B2226", ha="right")
ax.text(-0.45, 41.5, "желаемые заводы: 20–40 мин", fontsize=8, color="#1B7A3A")

ax.set_xticks(x0)
ax.set_xticklabels([lab for _, lab in METRICS], fontsize=11)
ax.set_ylabel("Минуты игрока (медиана, ×1,3)")
ax.set_ylim(0, 230)
ax.set_title("D-1: темп после выхода vs дешевле заводы vs гибрид\nУчитель, 60 забегов, тот же бот. Усы — P10–P90.", fontsize=13, pad=10)
ax.legend(frameon=False, ncol=4, loc="upper left")
ax.spines["top"].set_visible(False)
ax.spines["right"].set_visible(False)
ax.grid(axis="y", color="#D8D2C8", lw=0.6, zorder=0)

# подпись про авто-4×
c4 = med("client_4x", "t5_factory")
c4w = med("client_4x", "win_3_countries")
ax.annotate(
    f"Уже в клиенте (авто-4× после выхода):\nзаводы ≈ {c4:.0f} мин, 3 страны ≈ {c4w:.0f} мин",
    xy=(1, c4), xytext=(1.35, 120),
    fontsize=8, color="#3D405B",
    arrowprops=dict(arrowstyle="->", color="#3D405B"),
)

# --- низ: кривые ЧС во времени ---
ax = axes[1]
# curves: variant,tick,minutes,net_worth,max_tier
series = {k: [] for k in ORDER}
with (RES / "d1_curves.csv").open() as f:
    for row in csv.DictReader(f):
        if row["variant"] in series:
            series[row["variant"]].append((float(row["minutes"]), float(row["net_worth"])))

for vid in ORDER:
    pts = series[vid]
    if not pts:
        continue
    xs, ys = zip(*pts)
    ax.plot(xs, ys, color=COLORS[vid], lw=2.0, label=LABELS[vid].replace("\n", " "))

# отметки вех на кривых
for vid in ORDER:
    for key, marker, name in (("t5_factory", "o", "T5"), ("t8_country", "s", "T8"), ("win_3_countries", "D", "победа")):
        m = data[vid][key]["min_median"]
        # ближайшая точка кривой
        pts = series[vid]
        if not pts:
            continue
        x, y = min(pts, key=lambda p: abs(p[0] - m))
        ax.scatter([x], [y], color=COLORS[vid], marker=marker, s=28, zorder=5, edgecolors="white", linewidths=0.4)

ax.axvspan(20, 40, color="#2DC653", alpha=0.10, zorder=0)
ax.axvline(29, color="#6B705C", ls="--", lw=0.8)
ax.axvline(200, color="#9B2226", ls="--", lw=0.8)
ax.set_yscale("log")
ax.set_xlabel("Минуты игрока")
ax.set_ylabel("Чистая стоимость (лог)")
ax.set_title("Медианный по выходу забег: как ЧС растёт в тех же минутах", fontsize=12, pad=8)
ax.legend(frameon=False, loc="lower right")
ax.spines["top"].set_visible(False)
ax.spines["right"].set_visible(False)
ax.grid(True, which="both", color="#D8D2C8", lw=0.5, zorder=0)
ax.set_xlim(0, 200)

# легенда маркеров
handles = [
    plt.Line2D([0], [0], marker="o", color="gray", lw=0, label="первый завод"),
    plt.Line2D([0], [0], marker="s", color="gray", lw=0, label="первая страна"),
    plt.Line2D([0], [0], marker="D", color="gray", lw=0, label="три страны"),
]
ax.legend(handles=ax.get_legend_handles_labels()[0] + handles, frameon=False, loc="lower right", fontsize=8)

fig.tight_layout()
fig.savefig(OUT, dpi=140)
print(f"wrote {OUT} ({OUT.stat().st_size} bytes)")
