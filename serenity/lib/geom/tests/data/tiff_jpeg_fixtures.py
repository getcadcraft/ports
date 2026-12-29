# Makes JPEG-compressed TIFF files (compression 7) with Pillow / libtiff: usage: python3 -I tiff_jpeg_fixtures.py <out-cases-file>
# one line per case: name <space> hex.
import io, random, sys
from PIL import Image
random.seed(11)
def pic(w, h, mode):
    im = Image.new(mode, (w, h))
    px = im.load()
    for y in range(h):
        for x in range(w):
            v = (x * 255 // max(1, w - 1), y * 255 // max(1, h - 1), (x * y) % 256)
            px[x, y] = v[0] if mode == 'L' else v
    return im
def tif(im, **kw):
    b = io.BytesIO(); im.save(b, 'TIFF', compression='jpeg', **kw); return b.getvalue()
cases = []
add = lambda n, d: cases.append((n, d))
add('rgb-strip', tif(pic(32, 24, 'RGB'), quality=85))
add('grey-strip', tif(pic(32, 24, 'L'), quality=85))
add('rgb-odd', tif(pic(37, 21, 'RGB'), quality=70))
add('rgb-tiled', tif(pic(70, 50, 'RGB'), quality=85, tiffinfo={322: 32, 323: 32}))
d = tif(pic(32, 24, 'RGB'), quality=85)
add('trunc', d[:len(d) * 2 // 3])
bad = bytearray(d); bad[len(bad) // 2] ^= 0x55
add('flipped', bytes(bad))
open(sys.argv[1], 'w').write(''.join(n + ' ' + x.hex() + '\n' for n, x in cases))
