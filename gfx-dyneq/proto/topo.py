# Decide: how the dynamic gain enters the TPT SVF bell (per-sample k-mod vs control tick + coef lerp vs parallel BP)
import numpy as np
fs=48000.0
def coefs(f,Q,gdb):
    A=10**(gdb/40); g=np.tan(np.pi*f/fs); k=1/(Q*A)
    a1=1/(1+g*(g+k)); a2=g*a1; a3=g*a2
    return np.array([a1,a2,a3,1.0,k*(A*A-1),0.0])
def run(x,cof_per_sample):
    ic1=ic2=0.0; y=np.zeros_like(x)
    for n in range(len(x)):
        a1,a2,a3,m0,m1,m2=cof_per_sample(n)
        v0=x[n]; v3=v0-ic2; v1=a1*ic1+a2*v3; v2=ic2+a2*ic1+a3*v3
        ic1=2*v1-ic1; ic2=2*v2-ic2; y[n]=m0*v0+m1*v1+m2*v2
    return y
def run_par(x,f,Q,G):
    # fixed BP (k=1/Q), output y = x + (G-1)*k*v1
    g=np.tan(np.pi*f/fs); k=1/Q; a1=1/(1+g*(g+k)); a2=g*a1; a3=g*a2
    ic1=ic2=0.0; y=np.zeros_like(x)
    for n in range(len(x)):
        v0=x[n]; v3=v0-ic2; v1=a1*ic1+a2*v3; v2=ic2+a2*ic1+a3*v3
        ic1=2*v1-ic1; ic2=2*v2-ic2; y[n]=v0+(G[n]-1)*k*v1
    return y
N=int(0.4*fs); t=np.arange(N)/fs
f0=100.0; Q=1.0
x=0.5*np.sin(2*np.pi*f0*t)
# gain envelope: 0 dB then -12 dB with attack tau (ms), at 0.2 s
def env(tau_ms):
    gd=np.zeros(N); n0=int(0.2*fs)
    if tau_ms==0: gd[n0:]=-12
    else:
        a=np.exp(-1/(tau_ms*1e-3*fs)); s=0
        for n in range(n0,N): s=-12+(s+12)*a; gd[n]=s
    return gd
def hf(y,ref):
    # energy above 1 kHz of (y) in window around the step, re the steady output level
    seg=y[int(0.19*fs):int(0.26*fs)]
    Y=np.fft.rfft(seg*np.hanning(len(seg))); fr=np.fft.rfftfreq(len(seg),1/fs)
    return 10*np.log10(np.sum(np.abs(Y[fr>1000])**2)/np.sum(np.abs(Y)**2)+1e-30)
for tau in [0,0.1,1.0,10.0]:
    gd=env(tau)
    ya=run(x,lambda n: coefs(f0,Q,gd[n]))
    T=16; tab={}
    def tick(n):
        k0=(n//T)*T; c0=coefs(f0,Q,gd[k0]); c1=coefs(f0,Q,gd[min(k0+T,N-1)])
        return c0+(c1-c0)*((n-k0)/T)
    yb=run(x,tick)
    yc=run_par(x,f0,Q,10**(gd/20))
    print(f"attack {tau:5.1f} ms  HF>1k: per-sample k-mod {hf(ya,x):7.1f} dB | tick16+lerp {hf(yb,x):7.1f} dB | parallel BP {hf(yc,x):7.1f} dB | diff a-b {20*np.log10(np.max(np.abs(ya-yb))/0.5):7.1f} dB")
# lerp mid-point error vs exact design, bell 1 kHz Q2, 0 -> -12 dB in one tick (worst)
f=1000;Q=2
from numpy import exp
def resp(c,fr):
    a1,a2,a3,m0,m1,m2=c
    # TPT SVF transfer: compute via impulse
    imp=np.zeros(8192); imp[0]=1
    h=run(imp,lambda n:c); H=np.fft.rfft(h); fq=np.fft.rfftfreq(8192,1/fs)
    return np.interp(fr,fq,20*np.log10(np.abs(H)))
fr=np.geomspace(100,10000,200)
for d in [1,3,6,12]:
    cm=(coefs(f,Q,0)+coefs(f,Q,-d))/2
    err=np.max(np.abs(resp(cm,fr)-resp(coefs(f,Q,-d/2),fr)))
    print(f"lerp midpoint 0 -> -{d} dB: max |err| vs exact -{d/2} dB bell = {err:.3f} dB")
print('--- attack 0.5 ms')
gd=env(0.5)
ya=run(x,lambda n: coefs(f0,Q,gd[n])); 
T=16
def tick(n):
    k0=(n//T)*T; c0=coefs(f0,Q,gd[k0]); c1=coefs(f0,Q,gd[min(k0+T,N-1)])
    return c0+(c1-c0)*((n-k0)/T)
yb=run(x,tick); yc=run_par(x,f0,Q,10**(gd/20))
print(hf(ya,x),hf(yb,x),hf(yc,x))
