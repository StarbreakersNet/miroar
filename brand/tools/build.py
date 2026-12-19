"""Regenerates the Miroar logos and icons.
Usage: python3 build.py <SpaceGrotesk-SemiBold.ttf> <output folder>
Dependencies: pip install cairosvg fonttools pillow"""
import os, io, sys, cairosvg
from PIL import Image
from fontTools.ttLib import TTFont
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from marks import *
FONT, OUT = sys.argv[1], sys.argv[2]
def wordmark(text='miroar', tracking=-0.02):
    f=TTFont(FONT); gs=f.getGlyphSet(); cmap=f.getBestCmap(); hm=f['hmtx']; upm=f['head'].unitsPerEm
    x=0; parts=[]
    for ch in text:
        g=cmap[ord(ch)]; pen=SVGPathPen(gs); gs[g].draw(TransformPen(pen,(1,0,0,-1,x,0)))
        parts.append(pen.getCommands()); x+=hm[g][0]+tracking*upm
    return ' '.join(parts), x-tracking*upm
for d in ('logo','logo/reserve','icon','icon/tray','theme'): os.makedirs(f'{OUT}/{d}',exist_ok=True)
wm_d, wm_w = wordmark()
BARS='#D946EF'
def w(p,s): open(f'{OUT}/{p}','w').write(s)
C=DEFS_COLOR+M5B
w('logo/miroar-mark.svg', svg(mark5b(), C))
w('logo/miroar-mark-small.svg', svg(mark5b_small(bars=BARS), DEFS_COLOR, title='Miroar (petites tailles)'))
w('logo/miroar-mark-mono.svg', svg(mark5b('currentColor','currentColor','currentColor'), M5B))
w('logo/miroar-mark-small-mono.svg', svg(mark5b_small('currentColor','currentColor','currentColor'), ''))
w('logo/reserve/miroar-mark-1a.svg', svg(mark1a(), DEFS_COLOR+M1A, title='Miroar, piste 1a'))
s=0.034
def logo(color):
    return svg(mark5b()+f'<path transform="translate(72 41) scale({s})" fill="{color}" d="{wm_d}"/>', C, vb='0 0 178 64')
w('logo/miroar-logo-dark-bg.svg', logo('#F3ECF0'))
w('logo/miroar-logo-light-bg.svg', logo('#22171D'))
w('logo/miroar-logo-mono.svg', svg(mark5b('currentColor','currentColor','currentColor')+f'<path transform="translate(72 41) scale({s})" fill="currentColor" d="{wm_d}"/>', M5B, vb='0 0 178 64'))
w('logo/miroar-wordmark.svg', svg(f'<path transform="translate(0 {700*1.0:.0f})" fill="currentColor" d="{wm_d}"/>','',vb=f'0 -20 {float(wm_w):.0f} 740'))
# app icon 1024
BG='<linearGradient id="mr-bg" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#2E1A28"/><stop offset="1" stop-color="#110B0E"/></linearGradient>'
def appicon(small):
    body=(f'<rect x="100" y="100" width="824" height="824" rx="185" fill="url(#mr-bg)"/>'
          f'<rect x="102" y="102" width="820" height="820" rx="183" fill="none" stroke="#fff" stroke-opacity="0.08" stroke-width="4"/>')
    if small: body+=f'<g transform="translate(232 223) scale(8.75)">{mark5b_small(bars=BARS)}</g>'
    else: body+=f'<g transform="translate(232 245) scale(8.75)">{mark5b()}</g>'
    return svg(body, DEFS_COLOR+M5B+BG, vb='0 0 1024 1024', title='Miroar')
w('icon/app-icon.svg', appicon(False)); w('icon/app-icon-small.svg', appicon(True))
# Windows draws icons edge to edge on a dark taskbar: the tile fills the square, its rim is drawn in brand
# color at a whole number of pixels for each size, and the mark fills most of it, or the icon reads as small
WBG='<linearGradient id="mr-wbg" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#3D2335"/><stop offset="1" stop-color="#1C1118"/></linearGradient>'
def winicon(small, size=256):
    rim=max(1, round(size/32))*1024/size
    body=(f'<rect x="0" y="0" width="1024" height="1024" rx="208" fill="url(#mr-wbg)"/>'
          f'<rect x="{rim/2:g}" y="{rim/2:g}" width="{1024-rim:g}" height="{1024-rim:g}" rx="{208-rim/2:g}" fill="none" stroke="url(#mr-frame)" stroke-width="{rim:g}"/>')
    if small: body+=f'<g transform="translate(64 49) scale(14)">{mark5b_small(bars=BARS)}</g>'
    else: body+=f'<g transform="translate(0 26) scale(16)">{mark5b()}</g>'
    return svg(body, DEFS_COLOR+M5B+WBG, vb='0 0 1024 1024', title='Miroar')
w('icon/windows-icon.svg', winicon(False)); w('icon/windows-icon-small.svg', winicon(True))
def png(svgs, size):
    return Image.open(io.BytesIO(cairosvg.svg2png(bytestring=svgs.encode(), output_width=size, output_height=size))).convert('RGBA')
big, sm = appicon(False), appicon(True)
def icon(size): return png(sm if size<=48 else big, size)
def wicon(size): return png(winicon(size<=48, size), size)
icon(1024).save(f'{OUT}/icon/app-icon.png')
for name,size in [('32x32.png',32),('64x64.png',64),('128x128.png',128),('128x128@2x.png',256),('icon.png',512)]:
    icon(size).save(f'{OUT}/icon/{name}')
# Windows store logos used by Tauri bundler
for n in (30,44,71,89,107,142,150,284,310):
    wicon(n).save(f'{OUT}/icon/Square{n}x{n}Logo.png')
wicon(50).save(f'{OUT}/icon/StoreLogo.png')
sizes=[16,32,64,128,256,512,1024]
imgs={n:icon(n) for n in sizes}
imgs[1024].save(f'{OUT}/icon/icon.icns', append_images=[imgs[n] for n in sizes[:-1]])
# every size Windows asks for, from 100 to 300 % scaling, so it never shrinks a larger one
ico=[16,20,24,32,40,48,64,96,128,256]
wicon(256).save(f'{OUT}/icon/icon.ico', sizes=[(n,n) for n in ico], append_images=[wicon(n) for n in ico])
# macOS menu bar template (black + alpha), 22pt @1x/@2x
tm=svg(mark5b_small('#000','#000','#000'),'',vb='0 0 64 64')
png(tm,22).save(f'{OUT}/icon/tray/trayTemplate.png'); png(tm,44).save(f'{OUT}/icon/tray/trayTemplate@2x.png')
print('ok')
