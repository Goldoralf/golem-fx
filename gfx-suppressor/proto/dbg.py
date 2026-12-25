import numpy as np, sys
from sim import *
cfg = dict(CFG); cfg.update(json.loads(sys.argv[2]) if len(sys.argv) > 2 else {})
ir = room_ir(0.5, 6.0); dur = 3
src = 10 ** (-60 / 20) * np.random.default_rng(5).standard_normal(dur * FS)
mic, out, det = run(src, ir, float(sys.argv[1]), cfg)
print(det.log[:40])
lv = level_track(mic, 320); print([round(v,1) for v in lv[::1600]])
seg = mic[-4096:] * np.hanning(4096); P = 20*np.log10(np.abs(np.fft.rfft(seg))+1e-9); k = np.argsort(P)[-5:]
print('end peaks Hz', [(round(i*FS/4096,1), round(P[i],1)) for i in k])
print('notches', [(round(n.f,1), n.depth, n.state) for n in det.notches])
H = np.fft.rfft(ir, 1<<16); fr = np.fft.rfftfreq(1<<16, 1/FS); top = np.argsort(np.abs(H))[-8:]
print('loop peaks (dB re MSG)', sorted([(round(fr[i]), round(20*np.log10(abs(H[i])),2)) for i in top]))
for f in (1038, 1794.6, 2120.7):
    i = int(round(f * (1<<16) / FS)); print(f, 'loop dB', round(20*np.log10(np.abs(H[i-3:i+4]).max()),2))
