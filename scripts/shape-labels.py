"""Rebuild Skar's static egui label fonts with fonttools, uharfbuzz and python-bidi.

Run from the repo root with a directory of Google Fonts variable TTFs
(NotoSansSC, NotoSansJP, NotoSansArabic and NotoSansDevanagari, named
<family>.ttf). See assets/fonts for the OFL notices. Only bundled UI strings
are shaped. User text is never rewritten.
"""
import json
import re
import sys
from pathlib import Path

import uharfbuzz as hb
from bidi.algorithm import get_display
from fontTools.fontBuilder import FontBuilder
from fontTools.pens.recordingPen import DecomposingRecordingPen
from fontTools.pens.transformPen import TransformPen
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.ttLib import TTFont

base = Path(sys.argv[1])
assets = Path("assets/i18n")


def strings(lang):
    return set(json.loads((assets / f"{lang}.json").read_text(encoding="utf8")).values())


class Font:
    def __init__(self, name):
        self.name = name
        self.glyphs = {".notdef": TTGlyphPen(None).glyph()}
        self.widths = {".notdef": (500, 0)}
        self.cmap = {}

    def add(self, code, glyph, advance):
        name = f"u{code:X}"
        glyph.recalcBounds(None)
        self.glyphs[name] = glyph
        self.widths[name] = (round(advance), getattr(glyph, "xMin", 0))
        self.cmap[code] = name

    def save(self):
        font = FontBuilder(1000, isTTF=True)
        font.setupGlyphOrder(list(self.glyphs))
        font.setupCharacterMap(self.cmap)
        font.setupGlyf(self.glyphs)
        font.setupHorizontalMetrics(self.widths)
        font.setupHorizontalHeader(ascent=880, descent=-120)
        families = ("SC", "JP") if self.name == "SkarCJK" else ("Arabic", "Devanagari")
        licenses = [Path(f"assets/fonts/NotoSans{family}-OFL.txt").read_text(encoding="utf8")
                    for family in families]
        font.setupNameTable({
            "familyName": self.name,
            "styleName": "Regular",
            "copyright": "\n".join(lic.splitlines()[0] for lic in licenses),
            "licenseDescription": "\n".join(licenses),
            "licenseInfoURL": "https://openfontlicense.org/",
        })
        font.setupOS2(sTypoAscender=880, sTypoDescender=-120, usWinAscent=1100, usWinDescent=500)
        font.setupPost()
        font.setupMaxp()
        font.font.recalcTimestamp = False
        font.font["head"].created = font.font["head"].modified = 3800000000
        font.save(f"assets/fonts/{self.name}.ttf")


def source(family):
    path = base / f"NotoSans{family}.ttf"
    font = TTFont(path)
    face = hb.Font(hb.Face(path.read_bytes()))
    face.set_variations({"wght": 400})
    return font, face, font.getGlyphSet(location={"wght": 400})


def draw(pen, glyph, scale, x=0, y=0):
    outline = DecomposingRecordingPen(glyphs)
    glyph.draw(outline)
    outline.replay(TransformPen(pen, (scale, 0, 0, scale, x * scale, y * scale)))


cjk = Font("SkarCJK")
chars = set("简体中文日本語" + "".join(strings("ja") | strings("zh")))
for family in ("SC", "JP"):
    font, face, glyphs = source(family)
    cmap = font.getBestCmap()
    for code in sorted(map(ord, chars)):
        if code < 0x3000 or code in cjk.cmap or code not in cmap:
            continue
        pen = TTGlyphPen(None)
        glyph = glyphs[cmap[code]]
        draw(pen, glyph, 1000 / face.face.upem)
        cjk.add(code, pen.glyph(), glyph.width * 1000 / face.face.upem)
cjk.save()

complex_font = Font("SkarComplex")
runs = {}
for lang, family, native, pattern in [
    ("ar", "Arabic", "العربية", r"[\u0620-\u065f\u0670-\u06d3]+"),
    ("hi", "Devanagari", "हिन्दी", r"[\u0900-\u097f]+"),
]:
    font, face, glyphs = source(family)
    scale = 1000 / face.face.upem
    if lang == "ar":
        for char in "،٥؟":
            glyph = glyphs[font.getBestCmap()[ord(char)]]
            pen = TTGlyphPen(None)
            draw(pen, glyph, scale)
            complex_font.add(ord(char), pen.glyph(), glyph.width * scale)
    words = {}

    def replace(match):
        word = match.group()
        if lang == "ar":
            word = word[::-1]
        if word not in words:
            buf = hb.Buffer()
            buf.add_str(word)
            buf.guess_segment_properties()
            hb.shape(face, buf)
            pen = TTGlyphPen(None)
            x = 0
            for info, pos in zip(buf.glyph_infos, buf.glyph_positions):
                assert info.codepoint, word
                draw(pen, glyphs[font.getGlyphName(info.codepoint)], scale,
                     x + pos.x_offset, pos.y_offset)
                x += pos.x_advance
            code = 0xF0000 + len(complex_font.cmap)
            complex_font.add(code, pen.glyph(), x * scale)
            words[word] = chr(code)
        return words[word]

    for text in sorted(strings(lang) | {native}):
        visual = get_display(text, base_dir="R") if lang == "ar" else text
        shaped = re.sub(pattern, replace, visual)
        if shaped != text:
            runs[text] = shaped
complex_font.save()
(assets / "shaped.json").write_bytes(json.dumps(runs, ensure_ascii=False, indent=2).encode())
