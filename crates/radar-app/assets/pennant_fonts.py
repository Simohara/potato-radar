"""Writes the lettering of the pennants next to this file: only the characters they can need (flags.json, the ships' names).

  python pennant_fonts.py <MaShanZheng-Regular.ttf> <LXGWZhenKaiSlabGB-Regular.ttf>

The first from github.com/google/fonts (ofl/mashanzheng), the second from github.com/lxgw/LxgwZhenKai. Run it again after
new words or new ships; a character left out is drawn in a system font. Needs fonttools."""
import json
import string
import sys
from pathlib import Path

from fontTools import subset
from fontTools.ttLib import TTFont

here = Path(__file__).parent
flags = json.loads((here / "flags.json").read_text("utf-8"))
words = [w for kind in flags["awards"].values() for line in kind["lines"] for w in line] + ["赠{}", "敬赠"]


def ships(*names):
    tables = [json.loads((here / f"../../../ui/fixtures/ship-names-{n}.json").read_text("utf-8")) for n in names]
    return [name for table in tables for name in table.values()]


# Ma Shan Zheng has no Traditional characters
for source, out, texts in (
    (sys.argv[1], "pennant-zh.ttf", words + ships("zh", "lesta-zh")),
    (sys.argv[2], "pennant-tw.ttf", [flags["tw"].get(w, w) for w in words] + ships("hant", "lesta-hant", "tw", "lesta-tw")),
):
    wanted = {ord(c) for c in "".join(texts) + string.ascii_letters + string.digits + string.punctuation}
    font = TTFont(source)
    missing = "".join(map(chr, sorted(wanted - set(font.getBestCmap()))))
    options = subset.Options(hinting=False, layout_features=[])
    cut = subset.Subsetter(options)
    cut.populate(unicodes=wanted)
    cut.subset(font)
    font.save(here / out)
    print(out, len(wanted), "characters,", (here / out).stat().st_size // 1024, "KB, not in the font:", ascii(missing))
