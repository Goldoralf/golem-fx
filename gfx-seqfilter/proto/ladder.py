# Prototype: cheap non-linear ZDF ladder (secant-linearised tanh per stage, exact linear solve).
# Measures self-oscillation pitch / amplitude vs fc and k, at internal rates 48k (1x), 88.2k/96k (2x).
import numpy as np, math, sys
def T(v):
    return 1.0 if abs(v)<1e-6 else math.tanh(v)/v
def run(fc, k, fs, n, x=None, drive=1.0):
    g = math.tan(math.pi*fc/fs)
    s=[0.0]*4; yp=[0.0]*4; up=0.0
    out=np.zeros(n)
    for t in range(n):
        xi = (x[t] if x is not None else (1e-3 if t==0 else 0.0))*drive
        # secant gains from previous sample
        a=[T(up)]+[T(yp[i]) for i in range(3)]
        b=[T(yp[i]) for i in range(4)]
        al=[g*a[i]/(1+g*b[i]) for i in range(4)]
        be=[s[i]/(1+g*b[i]) for i in range(4)]
        A=1.0;B=0.0
        for i in range(4):
            B=al[i]*B+be[i]; A=al[i]*A
        u=(xi-k*B)/(1+k*A)
        inp=u
        for i in range(4):
            y=al[i]*inp+be[i]
            s[i]=2*y-s[i]
            yp[i]=y; inp=y
        up=u
        out[t]=yp[3]
    return out
def freq(y,fs):
    y=y[len(y)//2:]
    z=np.where((y[:-1]<0)&(y[1:]>=0))[0]
    if len(z)<3: return float('nan'),0
    fr=[(zz - y[zz]/(y[zz+1]-y[zz])) for zz in z]
    per=(fr[-1]-fr[0])/(len(fr)-1)
    return fs/per, np.max(np.abs(y))
if __name__=='__main__':
    for fs in (48000.0, 88200.0, 96000.0):
        for k in (4.2, 4.44):
            row=[]
            for fc in (110, 440, 1000, 3000, 6000, 10000):
                n=int(fs*0.6)
                y=run(fc,k,fs,n)
                f,a=freq(y,fs)
                row.append(f"{fc}:{1200*math.log2(f/fc):+.0f}c/{a:.2f}" if f==f else f"{fc}:none")
            print(f"fs {fs:.0f} k {k}: "+"  ".join(row)); sys.stdout.flush()
    # threshold: decay vs growth at fc=1k, 96k
    fs=96000.0
    for k in (3.9,3.98,4.02,4.1):
        y=run(1000,k,fs,int(fs*0.5)); print('k',k,'end amp',np.max(np.abs(y[-2000:])))
