"""Собирает assets/fonts/font_main_bold.ttf: Nunito (OFL) wght 800, подмножество латиница+кириллица+знаки.
Требует fonttools. Источник: Google Fonts Nunito-VariableFont_wght.ttf (путь — аргумент или системный)."""
import sys, os
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer
from fontTools import subset
src = sys.argv[1] if len(sys.argv) > 1 else "/usr/share/fonts/truetype/sand-box/google/Nunito/Nunito-VariableFont_wght.ttf"
out = os.path.join(os.path.dirname(__file__), "..", "assets", "fonts", "font_main_bold.ttf")
f = instancer.instantiateVariableFont(TTFont(src), {"wght": 800})
opts = subset.Options(); opts.layout_features = []; opts.hinting = False; opts.name_IDs = ["*"]; opts.notdef_outline = True
uni = list(range(0x20, 0x7f)) + list(range(0xa0, 0x100)) + list(range(0x400, 0x460)) + \
      [0x2013, 0x2014, 0x2026, 0x2116, 0x20bd, 0x2022, 0x2009, 0x202f, 0x00d7, 0x2212, 0x221e, 0x2264, 0x2265, 0x00ab, 0x00bb]
s = subset.Subsetter(opts); s.populate(unicodes=uni); s.subset(f); f.save(out)
cmap = f.getBestCmap()
print(out, os.path.getsize(out), "байт; нет глифов:", [hex(u) for u in uni if u not in cmap and u > 0x7f])
