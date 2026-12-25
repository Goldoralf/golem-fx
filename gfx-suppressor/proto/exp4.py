# ASG by steps: noise source at -60 dBFS, forward gain stepped; stable = last second < -40 dBFS
import numpy as np, sys, os
from sim import *
cfg = dict(CFG); cfg.update(json.loads(sys.argv[1]) if len(sys.argv) > 1 else {})
COL = [(2800, 6, 2.0), (1150, 5, 4.0), (180, 4, 3.0)] if os.environ.get('COLOUR') else None
res = {}
for seed in (2, 7):
    ir = room_ir(0.5, 6.0, seed=seed, colour=COL)
    src = 10 ** (-60 / 20) * np.random.default_rng(5).standard_normal(8 * FS)
    out = {}
    for lab, c in (('off', None), ('on', cfg)):
        best = None
        for g in np.arange(0, 14.1, 1.0):
            mic, o, det = run(src, ir, g, c); lv = level_track(mic, 1600)
            if lv[-FS:].max() < -40: best = g
            else: break
        out[lab] = best
    res[seed] = out
    print('seed', seed, 'colour' if COL else 'flat', out, 'ASG', (out['on'] or 0) - (out['off'] or 0), flush=True)
