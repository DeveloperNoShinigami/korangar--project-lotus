The male Novice card and creation preview draw the real body, `초보자_남`, through the normal player path like the world does.

History: the 2026-09-30 reference captures showed a red scarf, grey-green coat and red boots. That was not the Novice
outfit. A data bug meant the original distribution never loaded the Novice sprite, so its male job-0 previews fell back
to a mojibake-named alias SPR (same bytes as `shinkiro_남.spr`) and the captured look was that alias. The project's custom
client has the Novice sprite working, so Classic no longer reproduces the alias (owner decision 2026-11-06). The code
that rewrote the body name is deleted. The original distribution has no female alias; female previews were never affected.
Any reference capture of the male Novice card or creation preview that shows the red scarf predates this and is not a
target any more.

The UI BMPs and indexed sprite palettes use the original 555 conversion: q = channel >> 3,
then expand q as (q << 3) | (q >> 2). The creation bitmap is drawn one pixel below/right of its
logical window origin. These rules give zero differing pixels in the measured creation regions.

The Human race demonstration is male job 0, hair 2, colour 0, ACT action 9 / motion 1 (SPR 14).
The Doram demonstration is male job 4218, hair 1, colour 0, ACT action 1 / motion 0 (SW, SPR 1).
The big creation preview uses the selected character's idle action / motion 0.

Selection cards use quads w-1 by h-1. The D3D9 half-pixel convention gives texel coordinates
u = (x+0.5)*w/(w-1)-0.5 (and the analogous v). Weights are rounded to 1/256; colours are
interpolated in byte space and blended with SRCALPHA against the white card interior. Truncating
the resulting normalized colour to a 15-bit significand before UNORM8 conversion gives zero
pixel differences over the 40x42 original male Novice coat/boots reference region. This precision
rule is inferred from the original capture; it has not been decoded from the original EXE.
The raster is generated from the actual SPR and optional PAL, never from the golden screenshot.

ASCII glyphs use opaque 1-pixel GDI masks, independently measured with the client font installed
privately: Gulim, HANGEUL_CHARSET (129), NONANTIALIASED_QUALITY (3), cell height 9; bold 9 for
race tags/title, bold 8 for Hair Style/Hair Color. Original SCDream4.otf is the private font resource.
The generated bitmap_font.rs contains glyph masks and advances, rather than antialiased Noto glyphs.
