import math, numpy as np
tanh=math.tanh
def T(v): return 1.0 if abs(v)<1e-6 else tanh(v)/v
def ladder(x, fc, k, fs, mix=(0,0,0,0,1), iters=0, n=None, imp=0.0, noise=0.0):
    """secant ZDF ladder. iters=0: gains from previous sample (the design). iters>0: fixed-point on the gains
    (converged implicit trapezoid = the Newton reference). fc scalar or array."""
    n = len(x) if x is not None else n
    out=np.zeros(n); s=[0.0]*4; yp=[0.0]*4; up=0.0
    fcarr = not np.isscalar(fc)
    g = math.tan(math.pi*fc/fs) if not fcarr else 0
    rng=np.random.default_rng(1); nz = rng.standard_normal(n)*noise if noise else None
    for t in range(n):
        if fcarr: g=math.tan(math.pi*fc[t]/fs)
        xi = (x[t] if x is not None else 0.0) + (imp if t==0 else 0.0) + (nz[t] if noise else 0.0)
        ue=up; ye=yp[:]
        for it in range(iters+1):
            a0=T(ue); b=[T(v) for v in ye]
            al0=g*a0/(1+g*b[0]); al1=g*b[0]/(1+g*b[1]); al2=g*b[1]/(1+g*b[2]); al3=g*b[2]/(1+g*b[3])
            be0=s[0]/(1+g*b[0]); be1=s[1]/(1+g*b[1]); be2=s[2]/(1+g*b[2]); be3=s[3]/(1+g*b[3])
            A=al0*al1*al2*al3
            B=((be0*al1+be1)*al2+be2)*al3+be3
            u=(xi-k*B)/(1+k*A)
            y0=al0*u+be0; y1=al1*y0+be1; y2=al2*y1+be2; y3=al3*y2+be3
            if iters and abs(u-ue)+abs(y3-ye[3])+abs(y0-ye[0])<1e-13: 
                ue=u; ye=[y0,y1,y2,y3]; break
            ue=u; ye=[y0,y1,y2,y3]
        if iters:
            # exact trapezoid state update with the true nonlinearity at the converged point
            ins=[u,y0,y1,y2]; ys=[y0,y1,y2,y3]
            for i in range(4):
                v=g*(tanh(ins[i])-tanh(ys[i])); s[i]=ys[i]+v
        else:
            s[0]=2*y0-s[0]; s[1]=2*y1-s[1]; s[2]=2*y2-s[2]; s[3]=2*y3-s[3]
        up=u; yp=[y0,y1,y2,y3]
        out[t]=mix[0]*u+mix[1]*y0+mix[2]*y1+mix[3]*y2+mix[4]*y3
    return out
def freq(y,fs,frac=0.5):
    y=y[int(len(y)*(1-frac)):]
    z=np.where((y[:-1]<0)&(y[1:]>=0))[0]
    if len(z)<3: return float('nan'),0.0
    fr=z - y[z]/(y[z+1]-y[z])
    return fs*(len(fr)-1)/(fr[-1]-fr[0]), float(np.max(np.abs(y)))
# HIIR half-band (gfx-dsp oversample.rs)
def halfband_coefs(n=8,transition=0.04):
    k=math.tan((1-transition*2)*math.pi/4)**2; kk=(1-k*k)**0.25; e=0.5*(1-kk)/(1+kk); e4=e**4
    q=e*(1+e4*(2+e4*(15+150*e4))); order=n*2+1; cs=[]
    for idx in range(n):
        c=idx+1; i=0;j=1.0;num=0.0
        while True:
            t=q**(i*(i+1))*math.sin((i*2+1)*c*math.pi/order)*j; num+=t; j=-j; i+=1
            if abs(t)<=1e-100 or i>200: break
        num*=q**0.25; i=1;j=-1.0;den=0.0
        while True:
            t=q**(i*i)*math.cos(i*2*c*math.pi/order)*j; den+=t; j=-j; i+=1
            if abs(t)<=1e-100 or i>200: break
        den+=0.5; ww=num/den; w2=ww*ww
        xx=math.sqrt((1-w2*k)*(1-w2/k))/(1+w2); cs.append((1-xx)/(1+xx))
    return cs
from scipy.signal import lfilter
def _chain(x, coefs):
    # each coefficient: allpass y[n] = a*(x[n]-y[n-2... ] at the low rate: y = (x - y1)*a + x1  (first-order in z^-1 at low rate)
    y=x
    for a in coefs: y=lfilter([a,1.0],[1.0,a],y)
    return y
C=halfband_coefs()
CA=C[0::2]; CB=C[1::2]
def up2(x):
    a=_chain(x,CA); b=_chain(x,CB); y=np.empty(2*len(x)); y[0::2]=a; y[1::2]=b; return y
def down2(y):
    # gfx-dsp: process(x[1], x[0]) -> chain A gets odd sample? keep the standard HIIR: 0.5*(A(even)+B(odd delayed))
    e=y[0::2]; o=y[1::2]
    a=_chain(e,CA); b=_chain(o,CB)
    b=np.concatenate(([0.0],b[:-1]))
    return 0.5*(a+b)
