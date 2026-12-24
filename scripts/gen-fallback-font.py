#!/usr/bin/env python3
"""Build crates/clonebio-app/assets/fonts/CloneBio-Fallback.ttf: the few symbols the UI uses that neither Inter (Latin subset) nor Hack has.

    python3 scripts/gen-fallback-font.py <NotoEmoji-Regular.ttf> <full Hack-Regular.ttf>

U+26A0 and U+2702 are cut out of Noto Emoji (SIL OFL), U+2717 is Inter's multiplication sign, U+24D8 is a ring around Inter's "i",
U+2080/2081 are Inter's 0 and 1 shrunk and lowered, and the prime, Greek alpha/beta and super/subscript signs come from the full
Hack (the bundled Hack is a small subset). Everything else in the UI strings is covered by Inter or Hack
(see the `glyph_coverage` test)."""
import sys
from fontTools.ttLib import TTFont, newTable
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.pens.transformPen import TransformPen
from fontTools.pens.recordingPen import DecomposingRecordingPen
from fontTools.pens.boundsPen import BoundsPen

D = 'crates/clonebio-app/assets/fonts/'
inter = TTFont(D + 'Inter-400.ttf'); noto = TTFont(sys.argv[1]); hack = TTFont(sys.argv[2])
UPM = 2048
gs_i, gs_n = inter.getGlyphSet(), noto.getGlyphSet()
cm_i, cm_n = inter.getBestCmap(), noto.getBestCmap()
glyphs, adv, cmap = {}, {}, {}
gs_h, cm_h = hack.getGlyphSet(), hack.getBestCmap()

def draw(src_gs, name, scale, dx, dy, pen):
    rec = DecomposingRecordingPen(src_gs); src_gs[name].draw(rec)
    rec.replay(TransformPen(pen, (scale, 0, 0, scale, dx, dy)))

def add(cp, name, build, advance):
    pen = TTGlyphPen(None); build(pen); glyphs[name] = pen.glyph(); adv[name] = advance; cmap[cp] = name

# from Noto Emoji: scale 2048-upem outlines to Inter's cap height (~1490) so they sit like text
nupm = noto['head'].unitsPerEm
for cp, nm in ((0x26A0, 'warning'), (0x2702, 'scissors')):
    g = cm_n[cp]; bp = BoundsPen(gs_n); gs_n[g].draw(bp); x0, y0, x1, y1 = bp.bounds
    s = 1500.0 / max(y1 - y0, x1 - x0)
    add(cp, nm, lambda pen, g=g, s=s, x0=x0, y0=y0: draw(gs_n, g, s, 120 - x0 * s, -y0 * s, pen), int((x1 - x0) * s + 240))
for cp in (0x2032, 0x2033, 0x221A, 0x207A, 0x207B, 0x3B1, 0x3B2):
    g = cm_h[cp]; add(cp, 'hack%X' % cp, lambda pen, g=g: draw(gs_h, g, 1.0, 0, 0, pen), hack['hmtx'][g][0])
add(0x2717, 'ballot', lambda pen: draw(gs_i, cm_i[0xD7], 1.25, 60, -120, pen), int(inter['hmtx'][cm_i[0xD7]][0] * 1.25 + 120))
for cp, ch, nm in ((0x2080, '0', 'sub0'), (0x2081, '1', 'sub1')):
    g = cm_i[ord(ch)]
    add(cp, nm, lambda pen, g=g: draw(gs_i, g, 0.6, 40, -330, pen), int(inter['hmtx'][g][0] * 0.6 + 80))
# circled i: ring (outer clockwise, inner counter-clockwise) plus Inter's i
def ring(pen):
    cx, cy, ro, ri, k = 800, 700, 760, 650, 0.5523
    for r, d in ((ro, 1), (ri, -1)):
        pts = [(cx + r, cy), (cx, cy + r * d), (cx - r, cy), (cx, cy - r * d)]
        pen.moveTo(pts[0])
        for a, b in zip(pts, pts[1:] + pts[:1]):
            pen.qCurveTo(((a[0] + b[0]) / 2 + (a[0] - cx) * 0.4 + (b[0] - cx) * 0.4, (a[1] + b[1]) / 2 + (a[1] - cy) * 0.4 + (b[1] - cy) * 0.4), b)
        pen.closePath()
    draw(gs_i, cm_i[ord('i')], 0.62, cx - inter['hmtx'][cm_i[ord('i')]][0] * 0.31, cy - 700 * 0.62 * 0.5 - 0, pen)
add(0x24D8, 'circled_i', ring, 1700)
add(0x20, 'space', lambda pen: None, 500)

names = ['.notdef'] + list(glyphs)
glyphs['.notdef'] = TTGlyphPen(None).glyph(); adv['.notdef'] = 500
f = TTFont(); f.setGlyphOrder(names)
f['head'] = inter['head']; f['hhea'] = inter['hhea']; f['maxp'] = newTable('maxp'); f['maxp'].tableVersion = 0x00010000
for a in ('maxZones', 'maxTwilightPoints', 'maxStorage', 'maxFunctionDefs', 'maxInstructionDefs', 'maxStackElements', 'maxSizeOfInstructions',
          'maxComponentElements', 'maxPoints', 'maxContours', 'maxCompositePoints', 'maxCompositeContours', 'maxComponentDepth', 'maxTwilightPoints'):
    setattr(f['maxp'], a, 0)
f['maxp'].numGlyphs = len(names); f['maxp'].maxZones = 1
f['glyf'] = newTable('glyf'); f['glyf'].glyphs = glyphs; f['glyf'].glyphOrder = names
f['loca'] = newTable('loca')
f['hmtx'] = newTable('hmtx'); f['hmtx'].metrics = {n: (adv[n], 0) for n in names}
c = newTable('cmap'); c.tableVersion = 0
from fontTools.ttLib.tables._c_m_a_p import cmap_format_4
t = cmap_format_4(4); t.platformID, t.platEncID, t.language, t.cmap = 3, 1, 0, cmap; c.tables = [t]; f['cmap'] = c
f['post'] = newTable('post'); f['post'].formatType = 3.0
for a in ('italicAngle', 'underlinePosition', 'underlineThickness', 'isFixedPitch', 'minMemType42', 'maxMemType42', 'minMemType1', 'maxMemType1'): setattr(f['post'], a, 0)
f['OS/2'] = inter['OS/2']
f['name'] = newTable('name'); f['name'].names = []
f['name'].setName('CloneBio Fallback', 1, 3, 1, 0x409); f['name'].setName('Regular', 2, 3, 1, 0x409); f['name'].setName('CloneBioFallback', 4, 3, 1, 0x409); f['name'].setName('CloneBioFallback-Regular', 6, 3, 1, 0x409)
f['head'].indexToLocFormat = 0
f.save(D + 'CloneBio-Fallback.ttf'); print('wrote', D + 'CloneBio-Fallback.ttf', len(names), 'glyphs')
