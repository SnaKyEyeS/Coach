# python3 -I lapstats.py PORT OUT [from speed]: the measures of tools/flicker.py and tools/pops.py
# over a stream of grey frames, chunk by chunk of 300 frames.
import sys, socket, numpy as np
port, out = int(sys.argv[1]), sys.argv[2]
start, speed = (float(sys.argv[3]), float(sys.argv[4])) if len(sys.argv) > 4 else (0.0, 7.0)
W, H, B, N = 960, 540, 40, 300
srv = socket.create_server(("127.0.0.1", port)); srv.settimeout(900)
con, _ = srv.accept(); f = con.makefile("rb")
def blocks(d):
    return d[:H//B*B, :W//B*B].reshape(H//B, B, W//B, B).mean(axis=(1, 3))
log = open(out, "w"); chunk = 0; prev = []; total = 0
while True:
    fr = list(prev)
    while len(fr) < N + len(prev):
        buf = f.read(W*H)
        if len(buf) < W*H: break
        fr.append(np.frombuffer(buf, np.uint8).reshape(H, W).astype(np.float32))
    if len(fr) - len(prev) < 3: break
    total += len(fr) - len(prev)
    d1 = [fr[i+1]-fr[i] for i in range(len(fr)-1)]
    rev = sum(np.minimum(np.abs(a), np.abs(b)) * ((a*b) < 0) for a, b in zip(d1, d1[1:])) / (len(d1)-1)
    tot = sum(np.abs(a) for a in d1) / len(d1)
    d = [blocks(np.abs(a)) for a in d1]
    ev = []
    for i in range(1, len(d)-1):
        r = d[i] / (np.maximum(d[i-1], d[i+1]) + 3.0)
        for y, x in zip(*np.where((r > 2.2) & (d[i] > 14))):
            ev.append((float(r[y, x]), total - (len(fr)-len(prev)) - len(prev) + i, int(x)*B*2, int(y)*B*2, float(d[i][y, x])))
    ev.sort(reverse=True)
    m0 = start + (total - (len(fr)-len(prev))) * speed / 30
    log.write("m %6.0f  reversal %.2f change %.2f share>6 %.1f%%  pops %d%s\n" % (m0, rev.mean(), tot.mean(), 100*(rev > 6).mean(), len(ev),
        "".join("  [r%.1f f%d x%d y%d d%.0f]" % e for e in ev[:3])))
    log.flush(); prev = fr[-2:]; chunk += 1
log.write("frames %d\n" % total)
