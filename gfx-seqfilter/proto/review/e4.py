import sys; sys.path.insert(0,'.')
import numpy as np, math
from nl import T, freq
def nlsvf(x, fc, reso, fs, beta=3.0, n=None, imp=0.0, out='lp'):
    n=len(x) if x is not None else n
    o=np.zeros(n); s1=s2=0.0; bpp=0.0
    fa=not np.isscalar(fc); ra=not np.isscalar(reso)
    for t in range(n):
        g=math.tan(math.pi*(fc[t] if fa else fc)/fs)
        q=(reso[t] if ra else reso)/90.0
        Re=1.0-q*T(beta*bpp)
        xi=(x[t] if x is not None else 0.0)+(imp if t==0 else 0.0)
        hp=(xi-(2*Re+g)*s1-s2)/(1+2*Re*g+g*g); bp=g*hp+s1; lp=g*bp+s2
        s1=g*hp+bp; s2=g*bp+lp; bpp=bp
        o[t]= lp if out=='lp' else bp if out=='bp' else hp
    return o
if __name__=='__main__':
    fs=96000.0
    print('NL SVF self-osc: cents / lp amplitude, beta 3')
    for reso in (92,96,100):
        row=[]
        for fc in (110,1000,4000,8000,12000):
            y=nlsvf(None,fc,reso,fs,n=int(fs*(2.0 if fc<300 else 0.6)),imp=0.01); f,a=freq(y,fs,0.3)
            row.append(f"{fc}: {1200*math.log2(f/fc):+.2f}c/{a:.3f}")
        print('reso',reso,'  '.join(row)); sys.stdout.flush()
    for beta in (1.0,2.0,4.0):
        y=nlsvf(None,1000,100,fs,beta=beta,n=int(fs*0.6),imp=0.01); f,a=freq(y,fs,0.3); print('beta',beta,'amp %.3f'%a, '%.2fc'%(1200*math.log2(f/1000)))
    # threshold
    for reso in (89,90,91):
        y=nlsvf(None,1000,reso,fs,n=int(fs*1.0),imp=0.01); print('reso',reso,'end amp %.2e'%np.max(np.abs(y[-3000:])))
    # stability: +-4 oct at 100 Hz rate around 1 kHz, reso 100, input sine 0.9 + bursts, 2 s
    n=int(fs*1.5); t=np.arange(n)/fs
    fc=np.clip(1000*2**(4*np.sign(np.sin(2*np.pi*100*t))),20,0.45*fs)   # square: worst case jumps
    x=0.9*np.sin(2*np.pi*220*t)*(t<1.0)
    for name,f_ in (('square',fc),('sine',np.clip(1000*2**(4*np.sin(2*np.pi*100*t)),20,0.45*fs))):
        for o in ('lp','bp','hp'):
            y=nlsvf(x,f_,100,fs,out=o); print('mod',name,o,'peak %.2f'%np.max(np.abs(y)),'nan',np.isnan(y).any(),'tail(1.4-1.5s) %.3f'%np.max(np.abs(y[int(1.4*fs):])))
    # reso jumping 0 <-> 100 every 5 ms with full-scale noise
    rng=np.random.default_rng(3); x=rng.uniform(-1,1,n)
    r=np.where((np.arange(n)//480)%2==0,0.0,100.0)
    y=nlsvf(x,fc,r,fs); print('noise+reso jumps+fc square: peak %.2f'%np.max(np.abs(y)))
    # linear check: resonance compression. sine at fc, reso 85: gain vs level
    for amp in (0.001,0.03,0.1,0.3,1.0):
        tt=np.arange(int(fs*0.3))/fs; y=nlsvf(amp*np.sin(2*np.pi*1000*tt),1000,85,fs); print('in %.3f -> lp gain %.1f dB'%(amp,20*np.log10(np.max(np.abs(y[-5000:]))/amp)))
