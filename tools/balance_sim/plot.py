"""Рисует results/progression.png по выводу balance_sim. Запуск: python3 plot.py [results_dir]"""
import csv, json, sys, os
import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt

R = sys.argv[1] if len(sys.argv) > 1 else os.path.join(os.path.dirname(__file__), "results")
rows = list(csv.DictReader(open(os.path.join(R, "curve_median.csv"))))
S = json.load(open(os.path.join(R, "summary.json")))
t = [int(r["tick"]) for r in rows]; m = [float(r["minutes"]) for r in rows]
nw = [max(1.0, float(r["net_worth"])) for r in rows]
pa = [float(r["passive"]) for r in rows]; ex = [float(r["expenses"]) for r in rows]
cf = [float(r["cashflow"]) for r in rows]; mt = [int(r["max_tier"]) for r in rows]

# Минуты в CSV уже считаются по живому темпу (до выхода — GDD, после — D-1 C, ~2×).

GREEN, RED, GOLD, INK, BLUE, MUTED = "#2DC653", "#E63946", "#F2C14E", "#2B2D42", "#3A86FF", "#8D99AE"
fig, ax = plt.subplots(2, 2, figsize=(14, 9), dpi=110)
fig.suptitle(f"Монетополис — баланс: бот «жадный», {S['runs']} забегов, профессия {S['profession']} (медианный забег)", fontsize=13)

a = ax[0][0]
a.semilogy(m, nw, color=INK, lw=2, label="Чистая стоимость (темп D-1 C: GDD, после выхода ~2×)")
for k in range(2, 9):
    if k in mt:
        i = mt.index(k); a.axvline(m[i], color=MUTED, lw=0.6); a.text(m[i], nw[i], f" T{k}", fontsize=8, color=INK)
esc = S["escape"]["tick_median"]
a.axvline(S["escape"]["min_median"], color=GREEN, lw=1.5, label=f"выход из крысиных бегов ≈ {S['escape']['min_median']:.0f} мин")
a.set_xlabel("минуты реального времени (игрок = бот × 1,3)"); a.set_ylabel("$ (лог)"); a.legend(fontsize=8); a.grid(alpha=.3)

a = ax[0][1]
n = min(len(t), 420)
a.plot(t[:n], pa[:n], color=GREEN, lw=2, label="Пассивный доход / мес")
a.plot(t[:n], ex[:n], color=RED, lw=2, label="Личные расходы / мес")
a.plot(t[:n], cf[:n], color=GOLD, lw=1, label="Денежный поток / мес")
a.axvline(esc, color=GREEN, ls=":", lw=1)
a.set_title("Крысиные бега: ПД догоняет расходы", fontsize=10); a.set_xlabel("тик (месяц)"); a.legend(fontsize=8); a.grid(alpha=.3)

a = ax[1][0]
labels = ["T2", "Выход", "T3", "T4", "T5\nзаводы", "T6", "T7", "T8\nстрана", "Победа"]
keys = ["t2", "escape", "t3", "t4", "t5", "t6", "t7", "t8", "win"]
med = [S[k]["min_median"] for k in keys]; lo = [S[k]["min_median"] - S[k]["min_p10"] for k in keys]; hi = [S[k]["min_p90"] - S[k]["min_median"] for k in keys]
bars = a.bar(labels, med, yerr=[lo, hi], color=[GOLD if k != "escape" else GREEN for k in keys], edgecolor=INK, capsize=3)
for b, v in zip(bars, med): a.text(b.get_x() + b.get_width() / 2, v + 3, f"{v:.0f}", ha="center", fontsize=8)
a.set_ylabel("минуты (медиана, P10–P90)"); a.set_title("Время до вех", fontsize=10); a.grid(axis="y", alpha=.3)

a = ax[1][1]
cflog = [max(1.0, x) for x in cf]
a.semilogy(m, cflog, color=GOLD, lw=1.5, label="Денежный поток / мес (лог, >0)")
a.semilogy(m, [max(1.0, x) for x in pa], color=GREEN, lw=1, alpha=.7, label="Пассивный доход / мес")
a.set_xlabel("минуты"); a.set_title("Денежный поток во времени", fontsize=10); a.legend(fontsize=8); a.grid(alpha=.3)

plt.tight_layout()
out = os.path.join(R, "progression.png"); plt.savefig(out); print(out)
fi = mt.index(5) if 5 in mt else None
if fi is not None: print(f"заводы: {m[fi]:.1f} мин (темп D-1 C); победа: {m[-1]:.1f} мин")
