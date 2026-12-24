#!/usr/bin/env python3
"""Generate GpuiTestEmoji.ttf: color glyphs for a few emoji.

It has emoji of one character, and emoji of several characters that are joined
in one glyph: flags, keycaps, skin tones, tags and people with a laptop. Each
glyph has an advance of its own. As in Noto Color Emoji, U+FE0F has no glyph and
is only known after some characters. Tests use the font to compare the ways in
which text with emoji is laid out.

Run from this directory: `python3 make_test_emoji_font.py`.
"""

from fontTools.colorLib.builder import buildCOLR, buildCPAL
from fontTools.feaLib.builder import addOpenTypeFeaturesFromString
from fontTools.fontBuilder import FontBuilder
from fontTools.pens.ttGlyphPen import TTGlyphPen

UPEM = 1000
OUT = "GpuiTestEmoji.ttf"

# Characters that aren't drawn or only change the emoji before them.
MARKS = {
    "joiner": 0x200D,
    "keycap": 0x20E3,
    "tagA": 0xE0061,
    "tagEnd": 0xE007F,
}
EMOJI = {
    "number": ord("#"),
    "one": ord("1"),
    "two": ord("2"),
    "heart": 0x2764,
    "letterJ": 0x1F1EF,
    "letterP": 0x1F1F5,
    "skinTone": 0x1F3FD,
    "flag": 0x1F3F4,
    "wave": 0x1F44B,
    "woman": 0x1F469,
    "laptop": 0x1F4BB,
    "smile": 0x1F600,
}
JOINED = {
    "flagJP": "letterJ letterP",
    "keycapOne": "one keycap",
    "waveWithSkinTone": "wave skinTone",
    "womanWithLaptop": "woman joiner laptop",
    "flagWithTags": "flag tagA tagEnd",
}


EMOJI_STYLE = 0xFE0F


def box():
    pen = TTGlyphPen(None)
    pen.moveTo((100, 0))
    pen.lineTo((500, 0))
    pen.lineTo((500, 700))
    pen.lineTo((100, 700))
    pen.closePath()
    return pen.glyph()


def main():
    colored = [*EMOJI, *JOINED]
    names = [".notdef", "space", "m", "layer0", *MARKS, *colored]
    builder = FontBuilder(UPEM, isTTF=True)
    builder.setupGlyphOrder(names)
    characters = {"space": 0x20, "m": ord("m"), **MARKS, **EMOJI}
    builder.setupCharacterMap(
        {character: name for name, character in characters.items()},
        uvs=[(EMOJI[name], EMOJI_STYLE, None) for name in ("number", "one", "two", "heart")],
    )
    empty = TTGlyphPen(None).glyph()
    drawn = {"m", "layer0", *colored}
    builder.setupGlyf({name: box() if name in drawn else empty for name in names})
    metrics = {name: (0 if name in MARKS else 600, 0) for name in names}
    metrics.update({name: (1000 + 10 * index, 0) for index, name in enumerate(colored)})
    builder.setupHorizontalMetrics(metrics)
    builder.setupHorizontalHeader(ascent=950, descent=-250)
    builder.setupNameTable(
        {
            "familyName": "GpuiTestEmoji",
            "styleName": "Regular",
            "uniqueFontIdentifier": "GpuiTestEmoji-Regular",
            "fullName": "GpuiTestEmoji",
            "psName": "GpuiTestEmoji-Regular",
            "version": "Version 1.0",
        }
    )
    builder.setupOS2(
        sTypoAscender=950,
        sTypoDescender=-250,
        usWinAscent=950,
        usWinDescent=250,
    )
    builder.setupPost()

    substitutions = [f"sub {parts} by {name};" for name, parts in JOINED.items()]
    # Characters that a line can't break between, to see that they are shaped together.
    kerning = "pos keycapOne -100 two; pos two -100 keycapOne;"
    addOpenTypeFeaturesFromString(
        builder.font,
        f"feature ccmp {{ {' '.join(substitutions)} }} ccmp; feature kern {{ {kerning} }} kern;",
    )
    builder.font["COLR"] = buildCOLR({name: [("layer0", 0)] for name in colored})
    builder.font["CPAL"] = buildCPAL([[(1.0, 0.8, 0.0, 1.0)]])
    builder.save(OUT)


if __name__ == "__main__":
    main()
