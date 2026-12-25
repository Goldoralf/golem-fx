import sys; sys.path.insert(0,'.')
import numpy as np, math, time
from nl import *
t0=time.time()
# E1: self-oscillation pitch, secant (design) vs converged implicit (reference), vs fc and fs
print('E1 pitch error in cents / amplitude y4:  secant | implicit'); sys.stdout.flush()
for fs in (96000.0, 192000.0, 88200.0):
    for k in (4.1, 4.2, 4.44):
        row=[]
        for fc in ((110,220,1000,4000,8000,12000) if fs==96000.0 else (1000,4000,8000)):
            dur = 2.5 if fc<300 else 0.5
            n=int(fs*dur)
            y=ladder(None,fc,k,fs,n=n,imp=0.05); f,a=freq(y,fs,0.3)
            if fs==96000.0 and fc in (220,1000,4000,8000,12000):
                yi=ladder(None,fc,k,fs,n=int(fs*(1.2 if fc<300 else 0.3)),imp=0.05,iters=40); fi,ai=freq(yi,fs,0.3)
                row.append(f"{fc}: {1200*math.log2(f/fc):+.1f}c/{a:.3f} | {1200*math.log2(fi/fc):+.1f}c/{ai:.3f}")
            else:
                row.append(f"{fc}: {1200*math.log2(f/fc):+.1f}c/{a:.3f}")
        print(f'fs {fs:.0f} k {k}:  '+'   '.join(row)); sys.stdout.flush()
print('time',time.time()-t0)
