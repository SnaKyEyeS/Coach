# flicker measure: for each pixel, the share of the frame-to-frame change that reverses in the next frame.
# high where an edge or dot shimmers (A,B,A,B), low where things simply move across.
# usage: flicker.py DIR [first last]
import sys, numpy as np
from PIL import Image
d=sys.argv[1]; first=int(sys.argv[2]) if len(sys.argv)>2 else 0; last=int(sys.argv[3]) if len(sys.argv)>3 else 299
fr=[np.asarray(Image.open(f"{d}/{i:04d}.jpg").convert("L").resize((960,540),Image.BILINEAR)).astype(np.float32) for i in range(first,last+1)]
fr=np.stack(fr)
d1=np.diff(fr,axis=0)
rev=np.minimum(np.abs(d1[:-1]),np.abs(d1[1:]))*((d1[:-1]*d1[1:])<0)   # reversal magnitude
m=rev.mean(0)
tot=np.abs(d1).mean(0)
def band(name,y0,y1,x0=0,x1=960):
    print(f"  {name:22s} reversal {m[y0:y1,x0:x1].mean():5.2f}  change {tot[y0:y1,x0:x1].mean():5.2f}  share>6: {100*(m[y0:y1,x0:x1]>6).mean():4.1f}%")
print(d, "frames", len(fr), "reversal mean %.2f, change mean %.2f, pixels with reversal>6: %.1f%%"%(m.mean(),tot.mean(),100*(m>6).mean()))
band("sky/top third",0,180); band("middle third",180,360); band("bottom third",360,540); band("free band (y160-650)",80,325); band("far strip y 250-330",125,165)
im=Image.fromarray(np.clip(m*12,0,255).astype(np.uint8)); im.save(d.rstrip("/")+"-flicker.png")
