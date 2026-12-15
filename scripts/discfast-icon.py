# Draws the DiscFast icon in the Poxi family style: a pixel "D" on the suite's
# 4-unit grid with stepped shadow, and a small lightning badge bottom right.
#   python scripts/discfast-icon.py            -> writes the app icon, the UI logo and the .ico
#   python scripts/discfast-icon.py preview    -> writes target/discfast-icon-preview.png with every palette
import sys
from pathlib import Path

from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
B = 4  # pixel size in SVG units
D = ['####..', '##.##.', '##..##', '##..##', '##..##', '##.##.', '####..']
BOLT = ['..##', '.##.', '##..', '####', '..##', '.##.', '.#..']  # lightning, 1.5-unit pixels, bottom right

# letter: front, mid, dark, background · badge: front, mid
PALETTES = {
    'blurple': ('#7983ff', '#47509a', '#282c55', '#0b0c1c', '#ffd25f', '#997e39'),
    'amarillo': ('#facc15', '#96790c', '#4f4007', '#161204', '#7983ff', '#47509a'),
    'rojo': ('#fb7185', '#963f4c', '#52222a', '#1a0a0d', '#ffd25f', '#997e39'),
}
DEFAULT = 'rojo'


def cells(grid, x0, y0, size):
    return [(x0 + x * size, y0 + y * size, size, size)
            for y, row in enumerate(grid) for x, c in enumerate(row) if c == '#']


LETTER = cells(D, 0, 0, B)
BADGE = cells(BOLT, 22, 20, 1.5)


def path(rects, d):
    return ''.join(f'M{x + d} {y + d}h{w}v{h}h-{w}z' for x, y, w, h in rects)


def app_svg(p):
    front, mid, dark, bg, badge, badge_mid = p
    return ('<svg xmlns="http://www.w3.org/2000/svg" viewBox="-7 -5 40 40" shape-rendering="crispEdges">'
            f'<rect x="-7" y="-5" width="40" height="40" rx="7" fill="{bg}"/>'
            f'<path fill="{dark}" d="{path(LETTER, 2)}"/>'
            f'<path fill="{mid}" d="{path(LETTER, 1)}"/>'
            f'<path fill="{front}" d="{path(LETTER, 0)}"/>'
            f'<path fill="{badge_mid}" d="{path(BADGE, 1)}"/>'
            f'<path fill="{badge}" d="{path(BADGE, 0)}"/></svg>\n')


# One-colour glyph for the rail, sign-in and tray. src/icon.rs tints it by replacing
# `fill="#fff" mask` and adds the unread dot by editing `</mask>`, so both must stay.
def logo_svg():
    return ('<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="-3 -1 36 36" shape-rendering="crispEdges">\n'
            f'  <mask id="dots"><path fill="#fff" d="{path(LETTER, 0)}{path(BADGE, 0)}" /></mask>\n'
            '  <rect x="-3" y="-1" width="36" height="36" fill="#fff" mask="url(#dots)" />\n'
            '</svg>\n')


def raster(p, size):
    """Same drawing as app_svg, in PIL, 4x supersampled for the rounded corner."""
    front, mid, dark, bg, badge, badge_mid = p
    ss = 4
    scale = size * ss / 40
    img = Image.new('RGBA', (size * ss, size * ss), (0, 0, 0, 0))
    draw = ImageDraw.Draw(img)
    draw.rounded_rectangle([0, 0, size * ss - 1, size * ss - 1], radius=7 * scale, fill=bg)

    def layer(rects, d, color):
        for x, y, w, h in rects:
            x0, y0 = (x + d + 7) * scale, (y + d + 5) * scale
            draw.rectangle([round(x0), round(y0), round(x0 + w * scale) - 1, round(y0 + h * scale) - 1], fill=color)

    layer(LETTER, 2, dark)
    layer(LETTER, 1, mid)
    layer(LETTER, 0, front)
    layer(BADGE, 1, badge_mid)
    layer(BADGE, 0, badge)
    return img.resize((size, size), Image.LANCZOS)


def main():
    if sys.argv[1:] == ['preview']:
        sheet = Image.new('RGBA', (len(PALETTES) * 300 + 40, 340), '#0d1220')
        draw = ImageDraw.Draw(sheet)
        for i, (name, p) in enumerate(PALETTES.items()):
            sheet.alpha_composite(raster(p, 256), (40 + i * 300, 30))
            draw.text((40 + i * 300 + 100, 300), name, fill='#cbd5e1')
        out = ROOT / 'target/discfast-icon-preview.png'
        sheet.save(out)
        print(out)
        return
    p = PALETTES[sys.argv[1] if len(sys.argv) > 1 else DEFAULT]
    icons = ROOT / 'assets/icons'
    (icons / 'app/icon.svg').write_text(app_svg(p), encoding='utf-8')
    (icons / 'ui/logo.svg').write_text(logo_svg(), encoding='utf-8')
    big = raster(p, 256)
    sizes = (16, 20, 24, 32, 40, 48, 64)
    big.save(icons / 'app/yapfast.ico', sizes=[(s, s) for s in (*sizes, 256)],
             append_images=[raster(p, s) for s in sizes])
    big.save(ROOT / 'assets/images/discfast-icon.png')
    print('ok')


if __name__ == '__main__':
    main()
