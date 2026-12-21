# Original "Chorus" icon: two overlapping speech bubbles on a green squircle.
import sys
from PIL import Image, ImageDraw, ImageFilter

S = 4096  # supersampled canvas, downscaled to 1024
k = S / 1024
img = Image.new("RGBA", (S, S), (0, 0, 0, 0))

# Squircle-ish rounded square on the macOS 824px grid, with a vertical gradient.
x0, y0, x1, y1 = [int(v * k) for v in (100, 100, 924, 924)]
grad = Image.new("RGBA", (S, S))
top, bottom = (74, 222, 128), (21, 154, 72)
gd = ImageDraw.Draw(grad)
for y in range(y0, y1):
    t = (y - y0) / (y1 - y0)
    c = tuple(int(top[i] + (bottom[i] - top[i]) * t) for i in range(3)) + (255,)
    gd.line([(x0, y), (x1, y)], fill=c)
mask = Image.new("L", (S, S), 0)
ImageDraw.Draw(mask).rounded_rectangle([x0, y0, x1, y1], radius=int(186 * k), fill=255)
img.paste(grad, (0, 0), mask)

def bubble(draw, box, radius, tail, fill):
    bx0, by0, bx1, by1 = [int(v * k) for v in box]
    draw.rounded_rectangle([bx0, by0, bx1, by1], radius=int(radius * k), fill=fill)
    draw.polygon([(int(x * k), int(y * k)) for x, y in tail], fill=fill)

layer = Image.new("RGBA", (S, S), (0, 0, 0, 0))
ld = ImageDraw.Draw(layer)
# Back bubble: up and right, tail to the lower right, translucent.
bubble(ld, (430, 250, 790, 520), 120, [(700, 500), (790, 590), (640, 515)], (255, 255, 255, 140))
img.alpha_composite(layer)

front = Image.new("RGBA", (S, S), (0, 0, 0, 0))
fd = ImageDraw.Draw(front)
# Soft shadow under the front bubble.
shadow = Image.new("RGBA", (S, S), (0, 0, 0, 0))
bubble(ImageDraw.Draw(shadow), (234, 384, 704, 734), 150, [(300, 700), (230, 800), (390, 725)], (0, 60, 20, 90))
shadow = shadow.filter(ImageFilter.GaussianBlur(int(18 * k)))
img.alpha_composite(shadow)
bubble(fd, (230, 370, 700, 720), 150, [(296, 690), (226, 790), (386, 712)], (255, 255, 255, 255))
img.alpha_composite(front)

# Three dots in the front bubble: voices in a chorus.
dd = ImageDraw.Draw(img)
for cx in (360, 465, 570):
    r = 38
    dd.ellipse([int((cx - r) * k), int((545 - r) * k), int((cx + r) * k), int((545 + r) * k)], fill=(21, 154, 72, 255))

out = img.resize((1024, 1024), Image.LANCZOS)
out.save(sys.argv[1])
out.resize((460, 460), Image.LANCZOS).save(sys.argv[2])
