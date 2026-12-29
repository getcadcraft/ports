# Makes the JPEG inputs of the jpeg oracle with Pillow: usage: python3 -I jpeg_fixtures.py <out-cases-file>
# one line per case: name <space> hex.  Deterministic: small synthetic pictures, several samplings, restart intervals, damaged copies.
import io, random, sys
from PIL import Image
random.seed(5)
def pic(w, h, mode):
    im = Image.new(mode, (w, h))
    px = im.load()
    for y in range(h):
        for x in range(w):
            v = (x * 255 // max(1, w - 1), y * 255 // max(1, h - 1), (x * y) % 256, 128)
            px[x, y] = v[0] if mode == 'L' else (v[:3] if mode == 'RGB' else v[:4])
    for k in range(20):  # sharp edges
        x0, y0 = random.randrange(w), random.randrange(h)
        for y in range(y0, min(h, y0 + 4)):
            for x in range(x0, min(w, x0 + 6)):
                px[x, y] = 0 if mode == 'L' else ((0, 0, 0) if mode == 'RGB' else (0, 0, 0, 0))
    return im
def jpg(im, **kw):
    b = io.BytesIO(); im.save(b, 'JPEG', **kw); return b.getvalue()
cases = []
add = lambda n, d: cases.append((n, d))
add('grey-16x16', jpg(pic(16, 16, 'L'), quality=90))
add('grey-odd-21x13', jpg(pic(21, 13, 'L'), quality=75))
add('grey-1x1', jpg(pic(1, 1, 'L'), quality=95))
add('rgb-444', jpg(pic(24, 18, 'RGB'), quality=90, subsampling=0))
add('rgb-420', jpg(pic(33, 27, 'RGB'), quality=85, subsampling=2))
add('rgb-422', jpg(pic(30, 20, 'RGB'), quality=80, subsampling=1))
add('rgb-optimize', jpg(pic(40, 30, 'RGB'), quality=60, optimize=True))
add('rgb-q100', jpg(pic(17, 17, 'RGB'), quality=100, subsampling=0))
add('rgb-q5', jpg(pic(25, 25, 'RGB'), quality=5))
add('rgb-restart', jpg(pic(48, 32, 'RGB'), quality=85, restart_marker_blocks=2, subsampling=0))
add('grey-restart', jpg(pic(40, 24, 'L'), quality=85, restart_marker_blocks=3))
add('rgb-420-restart', jpg(pic(48, 40, 'RGB'), quality=85, restart_marker_rows=1, subsampling=2))
add('rgb-progressive', jpg(pic(24, 24, 'RGB'), quality=85, progressive=True))
add('grey-progressive', jpg(pic(24, 24, 'L'), quality=85, progressive=True))
add('cmyk', jpg(pic(16, 16, 'CMYK'), quality=85))
add('rgb-adobe-rgb', jpg(pic(16, 16, 'RGB'), quality=90, subsampling=0))
add('rgb-qtables16', jpg(pic(24, 16, 'RGB'), qtables=[[1] * 64, [300] * 64, [1] * 64][:2], subsampling=0))
d = jpg(pic(40, 32, 'RGB'), quality=85, subsampling=2)
add('trunc-half', d[:len(d) // 2])
add('trunc-80', d[:80])
add('trunc-sos', d[:d.index(b'\xff\xda') + 6])
add('no-eoi', d[:-2])
bad = bytearray(d)
for k in range(5): bad[len(bad) // 2 + k * 7] ^= 0xA5
add('flipped-bits', bytes(bad))
bad = bytearray(d); bad[bad.index(b'\xff\xc0') + 4] = 12
add('precision-12', bytes(bad))
bad = bytearray(d); i = bad.index(b'\xff\xc0'); bad[i + 9] = 4
add('components-4', bytes(bad))
bad = bytearray(d); i = bad.index(b'\xff\xc0'); bad[i + 5:i + 9] = b'\x00\x00\x00\x00'
add('size-zero', bytes(bad))
bad = bytearray(d); i = bad.index(b'\xff\xc0'); bad[i + 11] = 0
add('sampling-zero', bytes(bad))
bad = bytearray(d); i = bad.index(b'\xff\xc4'); bad[i + 4:i + 24] = bytes([255] * 20)
add('huffman-junk', bytes(bad))
bad = bytearray(d); i = bad.index(b'\xff\xdb'); del bad[i:i + 4 + 67]
add('no-qtable', bytes(bad))
add('not-jpeg', b'\x89PNG\r\n\x1a\n' + bytes(20))
add('tiny', b'\xff\xd8\xff\xd9')
add('soi-only', b'\xff\xd8\xff\xe0\x00')
add('seg-too-long', b'\xff\xd8\xff\xe0\xff\xff' + bytes(10))
add('sof3-lossless', b'\xff\xd8\xff\xc3\x00\x0b\x08\x00\x08\x00\x08\x01\x01\x11\x00\xff\xd9')
add('sof9-arith', b'\xff\xd8\xff\xc9\x00\x0b\x08\x00\x08\x00\x08\x01\x01\x11\x00\xff\xd9')
add('sos-no-frame', b'\xff\xd8\xff\xda\x00\x08\x01\x01\x00\x00\x3f\x00\x00\x00')
add('garbage-between', b'\xff\xd8' + bytes([1, 2, 3]) + d[2:])
open(sys.argv[1], 'w').write(''.join(n + ' ' + x.hex() + '\n' for n, x in cases))
