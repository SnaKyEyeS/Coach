#!/usr/bin/env python3
"""The app's ride tiles, with numbers, over a frame. From the art review.
    python3 -I tools/hud.py IN.png OUT.jpg panels|bare
(`./run.sh --hud` draws the empty tiles in the engine itself.) Needs Pillow."""
import sys
from PIL import Image, ImageDraw, ImageFont
import subprocess
F = subprocess.run(["fc-match", "-f", "%{file}", "DejaVu Sans"], capture_output=True, text=True, check=True).stdout
src, out, mode = sys.argv[1], sys.argv[2], sys.argv[3]
im = Image.open(src).convert("RGBA")
ov = Image.new("RGBA", im.size, (0, 0, 0, 0))
d = ImageDraw.Draw(ov)
big = ImageFont.truetype(F, 150)
mid = ImageFont.truetype(F, 100)
s = 1920 / 1440
if mode == "panels":
    for (x0, y0, x1, y1) in [(270, 16, 1170, 118), (16, 492, 516, 662), (894, 492, 1170, 662), (1182, 492, 1424, 662), (16, 675, 1424, 795)]:
        d.rounded_rectangle([x0 * s, y0 * s, x1 * s, y1 * s], radius=14, fill=(0x21, 0x21, 0x21, 240))
    d.text((60 * s, 540 * s), "172", font=big, fill="#eceff4")
    d.text((920 * s, 540 * s), "153", font=big, fill="#eceff4")
    d.text((1210 * s, 540 * s), "92", font=big, fill="#eceff4")
    d.text((640 * s, 22 * s), "7:59", font=mid, fill="#eceff4")
else:
    # bare numerals at candidate places, white and the app's zone colours
    for (xy, txt, col) in [((60, 40), "172", "#eceff4"), ((1560, 40), "92", "#a3be8c"), ((60, 860), "153", "#eceff4"),
                           ((1500, 860), "247", "#ebcb8b"), ((60, 440), "171", "#a3be8c"), ((1560, 440), "88", "#bf616a")]:
        d.text(xy, txt, font=big, fill=col)
Image.alpha_composite(im, ov).convert("RGB").save(out, quality=92)
