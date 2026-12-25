import numpy as np, sys
from sim import *
import os
COL = [(2800, 6, 2.0), (1150, 5, 4.0), (180, 4, 3.0)] if os.environ.get('COLOUR') else None
ir = room_ir(0.5, 6.0, colour=COL)
dur = 12
S = sources(dur)
cfg = dict(CFG)
if len(sys.argv) > 1: cfg.update(json.loads(sys.argv[1]))
print('cfg', {k: cfg[k] for k in ('harm', 'trial', 'grow', 'pnpr')})
# 1. false positives: open loop, source only
for name in ('voice_straight', 'voice_vibrato', 'pure_tones', 'guitar_clean'):
    mic, out, det = run(S[name], ir, 0, cfg, closed=False)
    tr = sum(1 for e in det.log if e[0] in ('trial', 'set')); cf = sum(1 for e in det.log if e[0] == 'confirm')
    setn = [n for n in det.notches if n.state == 'set']
    pv = sum(1 for e in det.log if e[0] == 'prov'); cr = sum(1 for e in det.log if e[0] == 'confirm-release')
    print(f'FP {name:15s} trials {tr:3d} confirmed {cf:2d} left_set {len(setn)} prov {pv} prov->confirmed {cr}', [e for e in det.log if e[0] == 'confirm'][:6])
