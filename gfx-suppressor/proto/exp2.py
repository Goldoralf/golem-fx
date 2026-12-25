import numpy as np, sys
from sim import *
import os
COL = [(2800, 6, 2.0), (1150, 5, 4.0), (180, 4, 3.0)] if os.environ.get('COLOUR') else None
cfg = dict(CFG)
if len(sys.argv) > 2: cfg.update(json.loads(sys.argv[2]))
which = sys.argv[1].split(',')
ir = room_ir(0.5, 6.0, colour=COL)
dur = 40; S = sources(dur)
ramp = np.linspace(-6, 14, int(dur * FS))
def howl_gain(src, c):
    ref = level_track(src, 3200)
    mic, out, det = run(src, ir, ramp, c)
    lv = level_track(mic, 3200)
    exc = lv - np.maximum(ref, -60)
    bad = exc > 12
    # first run of 0.3 s
    run_len = 0
    for i in range(0, len(bad), 160):
        run_len = run_len + 160 if bad[i] else 0
        if run_len >= 0.3 * FS: return ramp[i - int(0.3 * FS)], det
    return None, det
for name in which:
    g0, _ = howl_gain(S[name], None)
    g1, det = howl_gain(S[name], cfg)
    nset = [round(n.f) for n in det.notches if n.state == 'set']
    print(f'{name:15s} howl at {g0} dB (no supp)  with: {g1}  notches {nset}', 'events', len(det.log))
    print('   ', [e for e in det.log if e[0] != 'trial'][:30])
