# reaction: noise source, gain stepped to +X dB re MSG at t=0; how loud does the howl get, how fast is it caught
import numpy as np, sys
from sim import *
import os
COL = [(2800, 6, 2.0), (1150, 5, 4.0), (180, 4, 3.0)] if os.environ.get('COLOUR') else None
cfg = dict(CFG)
if len(sys.argv) > 2: cfg.update(json.loads(sys.argv[2]))
ir = room_ir(0.5, 6.0, colour=COL); dur = 6
src = 10 ** (-60 / 20) * np.random.default_rng(5).standard_normal(dur * FS)
for x in [float(v) for v in sys.argv[1].split(',')]:
    mic, out, det = run(src, ir, x, None)
    lv0 = level_track(mic, 320)
    mic, out, det = run(src, ir, x, cfg)
    lv = level_track(mic, 320)
    conf = [e for e in det.log if e[0] in ('confirm',)]
    first = det.log[0] if det.log else None
    print(f'+{x} dB: uncontrolled peak {lv0.max():.1f} dBFS; with: peak {lv.max():.1f} dBFS at {lv.argmax()/FS:.2f}s, final {lv[-FS:].mean():.1f}; first event {first}; confirms {[(e[1]*HOP/FS, e[2], e[4]) for e in conf]}')
