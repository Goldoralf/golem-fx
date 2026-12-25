import sys; sys.path.insert(0,'.')
import numpy as np, math
from nl import T, freq
def nlsvf_pc(x, fc, reso, fs, beta=3.0, n=None, imp=0.0, out='lp', four=False):
    n=len(x) if x is not None else n
    o=np.zeros(n); s1=s2=0.0; Tp=1.0
    fa=not np.isscalar(fc); ra=not np.isscalar(reso)
    for t in range(n):
        g=math.tan(math.pi*(fc[t] if fa else fc)/fs); q=(reso[t] if ra else reso)/90.0
        xi=(x[t] if x is not None else 0.0)+(imp if t==0 else 0.0)
        Re=1.0-q*Tp; hp=(xi-(2*Re+g)*s1-s2)/(1+2*Re*g+g*g); bp=g*hp+s1
        Tp=T(beta*bp); Re=1.0-q*Tp
        hp=(xi-(2*Re+g)*s1-s2)/(1+2*Re*g+g*g); bp=g*hp+s1; lp=g*bp+s2
        s1=g*hp+bp; s2=g*bp+lp
        o[t]= lp if out=='lp' else bp if out=='bp' else hp
    return o
fs=96000.0
print('NL SVF, predictor + 1 corrector, beta 3: cents / lp amplitude')
for reso in (92,96,100):
    row=[]
    for fc in (110,1000,4000,8000,12000):
        y=nlsvf_pc(None,fc,reso,fs,n=int(fs*(2.0 if fc<300 else 0.6)),imp=0.01); f,a=freq(y,fs,0.3); row.append(f"{fc}: {1200*math.log2(f/fc):+.2f}c/{a:.3f}")
    print('reso',reso,'  '.join(row)); sys.stdout.flush()
n=int(fs*1.5); t=np.arange(n)/fs
fc=np.clip(1000*2**(4*np.sign(np.sin(2*np.pi*100*t))),20,0.45*fs); x=0.9*np.sin(2*np.pi*220*t)*(t<1.0)
for o in ('lp','bp','hp'):
    y=nlsvf_pc(x,fc,100,fs,out=o); print('mod square',o,'peak %.2f'%np.max(np.abs(y)),'nan',np.isnan(y).any())
rng=np.random.default_rng(3); xn=rng.uniform(-4,4,n); r=np.where((np.arange(n)//480)%2==0,0.0,100.0)
for o in ('lp','bp','hp'):
    y=nlsvf_pc(xn,fc,r,fs,out=o); print('+12 dBFS noise, reso jumps, fc square',o,'peak %.2f'%np.max(np.abs(y)))
