# Miroar marks (viewBox 0 0 64 64)
DEFS_COLOR = ('<linearGradient id="mr-sun" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#F9A8D4"/><stop offset="1" stop-color="#C026D3"/></linearGradient>'
 '<linearGradient id="mr-frame" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#F9A8D4"/><stop offset="1" stop-color="#C026D3"/></linearGradient>'
 '<linearGradient id="mr-horizon" x1="4" y1="0" x2="60" y2="0" gradientUnits="userSpaceOnUse"><stop offset="0" stop-color="#C026D3" stop-opacity="0"/><stop offset="0.5" stop-color="#C026D3"/><stop offset="1" stop-color="#C026D3" stop-opacity="0"/></linearGradient>')
def stripes(i, bands):
    return f'<mask id="{i}" maskUnits="userSpaceOnUse" x="0" y="0" width="64" height="64">'+''.join(f'<rect x="0" y="{y}" width="64" height="{h}" fill="#fff" fill-opacity="{o}"/>' for y,h,o in bands)+'</mask>'
M5B = stripes('mr-refl-5b',[(43.5,2.6,.7),(47.6,2.2,.45),(51.3,1.9,.25)])
M1A = stripes('mr-refl-1a',[(37,3,.8),(41.5,2.8,.6),(46,2.5,.42),(50.3,2.2,.27),(54.3,2,.14)])
def mark5b(sun='url(#mr-sun)', frame='url(#mr-frame)', horizon='url(#mr-horizon)'):
    return (f'<path d="M11 39V15a6 6 0 0 1 6-6h30a6 6 0 0 1 6 6v24" fill="none" stroke="{frame}" stroke-width="3" stroke-linecap="round"/>'
            f'<path d="M5 41H59" stroke="{horizon}" stroke-width="2.4" stroke-linecap="round"/>'
            f'<path d="M19 39a13 13 0 0 1 26 0Z" fill="{sun}"/>'
            f'<g mask="url(#mr-refl-5b)"><path d="M19 39a13 13 0 0 1 26 0Z" fill="{sun}" transform="matrix(1 0 0 -1 0 82)"/></g>')
# small sizes (16-32 px): thicker frame, bigger sun, solid horizon, 2 solid bars
def mark5b_small(sun='url(#mr-sun)', frame='url(#mr-frame)', bars='#C026D3'):
    return (f'<path d="M8 38V14a6 6 0 0 1 6-6h36a6 6 0 0 1 6 6v24" fill="none" stroke="{frame}" stroke-width="5.5" stroke-linecap="round"/>'
            f'<rect x="3" y="39" width="58" height="5" rx="2.5" fill="{bars}"/>'
            f'<path d="M16 36a16 16 0 0 1 32 0Z" fill="{sun}"/>'
            f'<rect x="17" y="48" width="30" height="5" rx="2.5" fill="{bars}" opacity="0.6"/>'
            f'<rect x="24" y="56" width="16" height="5" rx="2.5" fill="{bars}" opacity="0.3"/>')
def mark1a(sun='url(#mr-sun)'):
    return (f'<path d="M11 33a21 21 0 0 1 42 0Z" fill="{sun}"/>'
            f'<g mask="url(#mr-refl-1a)"><path d="M11 33a21 21 0 0 1 42 0Z" fill="{sun}" transform="matrix(1 0 0 -1 0 70)"/></g>')
def svg(body, defs, size=None, vb='0 0 64 64', title='Miroar'):
    wh = f' width="{size}" height="{size}"' if size else ''
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{vb}"{wh} role="img" aria-label="{title}"><defs>{defs}</defs>{body}</svg>\n'
