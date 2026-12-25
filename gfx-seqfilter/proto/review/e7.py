import sys; sys.path.insert(0,'.')
import numpy as np, math
from nl import T, freq
tanh=math.tanh
def ladder_pc(x, fc, k, fs, n=None, imp=0.0, variant=2):
    n=len(x) if x is not None else n
    out=np.zeros(n); s=[0.0]*4; G=[1.0]*5; g=math.tan(math.pi*fc/fs)
    def solve(G,xi):
        b=G[1:]; d=[1/(1+g*b[i]) for i in range(4)]
        al=[g*G[i]*d[i] for i in range(4)]; be=[s[i]*d[i] for i in range(4)]
        A=al[0]*al[1]*al[2]*al[3]; B=((be[0]*al[1]+be[1])*al[2]+be[2])*al[3]+be[3]
        u=(xi-k*B)/(1+k*A); y0=al[0]*u+be[0]; y1=al[1]*y0+be[1]; y2=al[2]*y1+be[2]; y3=al[3]*y2+be[3]
        return u,y0,y1,y2,y3
    for t in range(n):
        xi=(x[t] if x is not None else 0.0)+(imp if t==0 else 0.0)
        v=solve(G,xi); G1=[T(a) for a in v]; v=solve(G1,xi)
        for i in range(4): s[i]=2*v[i+1]-s[i]
        G = G1 if variant==2 else [T(a) for a in v]
        out[t]=v[4]
    return out
for variant in (2,1):
  for k in (4.2,4.44):
    row=[]
    for fc in (220,1000,4000,8000):
        fs=96000.0; y=ladder_pc(None,fc,k,fs,n=int(fs*(1.5 if fc<300 else 0.4)),imp=0.05,variant=variant); f,a=freq(y,fs,0.3); row.append(f"{fc}: {1200*math.log2(f/fc):+.1f}c/{a:.3f}")
    print('variant',variant,'k',k,'  '.join(row)); sys.stdout.flush()
# fine k grid for the 1-D table (variant 2, fc 1 kHz, 96k)
print('1-D table, variant 2, 1 kHz @ 96 kHz: reso% k cents amp')
for reso in (91,92,93,94,95,96,97,98,99,100):
    k=4*reso/90; fs=96000.0; y=ladder_pc(None,1000,k,fs,n=int(fs*(1.2 if reso<93 else 0.5)),imp=0.05); f,a=freq(y,fs,0.25); print(reso,'%.3f'%k,'%+.1f'%(1200*math.log2(f/1000)),'%.3f'%a); sys.stdout.flush()
