"""Draws the labels on the game screenshots in this folder. Usage: annotate.py SHOTS_DIR OUT_DIR (needs Pillow).
The shots are plain PrintWindow captures of his best game (replays of game 45,104) at ticks 5,000, 12,000 and 24,000."""
import sys
from PIL import Image, ImageDraw, ImageFont
S, O = sys.argv[1], sys.argv[2]
F = lambda n: ImageFont.truetype('/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf', n)
R = lambda n: ImageFont.truetype('/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf', n)

def label(im, target, at, text, sub=None):
    """A ring on the target, a line to a dark pill with the text at `at` (top-left)."""
    d = ImageDraw.Draw(im, 'RGBA')
    f, g = F(17), R(14)
    w = max(d.textlength(text, font=f), d.textlength(sub or '', font=g)) + 22
    h = 30 + (20 if sub else 0)
    x, y = at
    cx, cy = (x + w / 2, y + h / 2)
    tx, ty = target
    d.line([(cx, cy), (tx, ty)], fill=(255, 255, 255, 235), width=3)
    d.ellipse([tx - 9, ty - 9, tx + 9, ty + 9], outline=(255, 255, 255, 255), width=3)
    d.ellipse([tx - 4, ty - 4, tx + 4, ty + 4], fill=(255, 196, 61, 255))
    d.rounded_rectangle([x, y, x + w, y + h], 8, fill=(18, 22, 30, 225), outline=(255, 255, 255, 235), width=2)
    d.text((x + 11, y + 5), text, font=f, fill=(255, 255, 255, 255))
    if sub:
        d.text((x + 11, y + 27), sub, font=g, fill=(214, 220, 230, 255))

def save(im, name):
    im.convert('RGB').save(f'{O}/{name}.jpg', quality=86, optimize=True)

# 1. the town growing: three moments of the same view
frames = [('keep-4800', 'Minute 2', '92 people · 78 gold'), ('keep-12000', 'Minute 5', '213 people · 389 gold'),
          ('keep-end', 'Minute 10', '390 people · 5,782 gold')]
W, H, G = 600, 450, 8
strip = Image.new('RGB', (3 * W + 2 * G, H + 58), (18, 22, 30))
d = ImageDraw.Draw(strip)
for i, (n, a, b) in enumerate(frames):
    im = Image.open(f'{S}/{n}.png').resize((W, H), Image.LANCZOS)
    x = i * (W + G)
    strip.paste(im, (x, 0))
    d.text((x + 14, H + 8), a, font=F(22), fill=(255, 255, 255))
    d.text((x + 14 + d.textlength(a + '   ', font=F(22)), H + 13), b, font=R(18), fill=(214, 220, 230))
save(strip, 'growth')

# 2. the finished town
im = Image.open(f'{S}/keep-end.png').convert('RGBA')
label(im, (480, 280), (350, 150), 'The keep', 'where every game starts')
label(im, (240, 330), (20, 250), 'Windmills, everywhere', 'cheap workplaces that hold people')
label(im, (262, 205), (120, 60), "Hunters' posts")
label(im, (640, 420), (600, 520), 'Armoury', 'weapons count toward wealth')
label(im, (905, 715), (560, 596), 'The scribe: 5,782 gold, 390 people')
save(im, 'town')

# 3. hovels on the plateau
im = Image.open(f'{S}/plateau-end.png').convert('RGBA')
label(im, (330, 200), (480, 60), 'Hovels on the high ground', 'housing needs no road; workplaces do')
label(im, (560, 300), (600, 380), 'The cliff', 'nobody can walk up or down it')
save(im, 'plateau')

# 4. orchards
im = Image.open(f'{S}/orchards-end.png').convert('RGBA')
label(im, (430, 420), (80, 520), 'Apple orchards on the oasis', 'the game lets farms stand only on fertile ground')
label(im, (560, 45), (640, 110), 'Granary, full of apples')
label(im, (930, 430), (700, 300), 'A dairy farm')
save(im, 'orchards')
