"""Writes the files next to this one: Barlow, the interface's font, as TrueType, with the figures, comma, percent sign
and almost-equal sign of Inter, which are easier to tell apart small (docs/native-ui.md, 「小数字」); and as it is, for
the big figures.

  python make.py <barlow> <inter>   <barlow>: the `files` folder of the npm package @fontsource/barlow@5.2.8
                                    (`npm pack @fontsource/barlow@5.2.8`, untar, then `package/files`)
                                    <inter>: the `extras/ttf` folder of Inter-4.1.zip (github.com/rsms/inter/releases)

Needs fonttools with brotli, and ttfautohint-py."""
import io
import sys
from pathlib import Path

from fontTools.pens.recordingPen import DecomposingRecordingPen
from fontTools.pens.transformPen import TransformPen
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.ttLib import TTFont
from ttfautohint import ttfautohint

FROM_INTER = "0123456789,%≈"


def shaped(font, glyph, *tags):
    """What the one-for-one substitutions of these OpenType features make of a glyph: in the font's order, not the tags'."""
    gsub = font["GSUB"].table
    for i in sorted({i for r in gsub.FeatureList.FeatureRecord if r.FeatureTag in tags for i in r.Feature.LookupListIndex}):
        for table in gsub.LookupList.Lookup[i].SubTable:
            to = getattr(getattr(table, "ExtSubTable", table), "mapping", {}).get(glyph)
            if to:
                glyph = to
                break
    return glyph


def graft(font, donor):
    scale = font["head"].unitsPerEm / donor["head"].unitsPerEm
    ours, theirs, glyphs = font.getBestCmap(), donor.getBestCmap(), donor.getGlyphSet()
    for char in FROM_INTER:
        # the kit asks for `tnum` in all text; ss01 is Inter's open figures
        source = shaped(donor, theirs[ord(char)], "tnum", "ss01")
        drawn = DecomposingRecordingPen(glyphs)
        glyphs[source].draw(drawn)
        name = ours.get(ord(char))
        if name is None:
            name = f"uni{ord(char):04X}"
            font.setGlyphOrder(font.getGlyphOrder() + [name])
            for table in font["cmap"].tables:
                table.cmap[ord(char)] = name
        for to in {name, shaped(font, name, "tnum")}:
            pen = TTGlyphPen(None)
            drawn.replay(TransformPen(pen, (scale, 0, 0, scale, 0, 0)))
            font["glyf"][to] = glyph = pen.glyph()
            glyph.recalcBounds(font["glyf"])
            font["hmtx"][to] = (round(donor["hmtx"][source][0] * scale), glyph.xMin)
    widths = {font["hmtx"][shaped(font, font.getBestCmap()[ord(d)], "tnum")][0] for d in "0123456789"}
    assert len(widths) == 1, f"the figures are not of one width: {widths}"


def hinted(font):
    """A glyph's hints call its own font's programs, so none can come along: they are made anew for the whole font."""
    for table in ("fpgm", "prep", "cvt ", "gasp"):
        if table in font:
            del font[table]
    for name in font.getGlyphOrder():
        font["glyf"][name].removeHinting()
    plain = io.BytesIO()
    font.save(plain)
    return ttfautohint(in_buffer=plain.getvalue(), no_info=True)


if __name__ == "__main__":
    here, barlow, inter = Path(__file__).parent, Path(sys.argv[1]), Path(sys.argv[2])
    for weight, style in ((500, "Medium"), (600, "SemiBold"), (700, "Bold")):
        font = TTFont(barlow / f"barlow-latin-{weight}-normal.woff2", recalcTimestamp=False)
        font.flavor = None
        # the web files call each weight a family of its own; DirectWrite is to find the weights under one name
        name = lambda family: [font["name"].setName(text, name_id, 3, 1, 0x409) for name_id, text in ((16, family), (17, style))]
        if weight > 500:  # no big text is lighter
            name("Barlow Big")
            font.save(here / f"barlow-big-{weight}.ttf")
        name("Barlow")
        graft(font, TTFont(inter / f"Inter-{style}.ttf"))
        (here / f"barlow-{weight}.ttf").write_bytes(hinted(font))
