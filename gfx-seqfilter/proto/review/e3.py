import sys; sys.path.insert(0,'.')
import numpy as np, math
from nl import *
def harms(y,fs,f0,nh=7):
    y=y[len(y)//2:]; w=np.blackman(len(y)); S=np.abs(np.fft.rfft(y*w))/np.sum(w)*2; fr=np.fft.rfftfreq(len(y),1/fs)
    return [20*np.log10(max(S[max(0,i-3):i+4])+1e-20) for i in (int(round(h*f0/(fr[1]))) for h in range(1,nh+1))]
print('E3 harmonics 1-7 (dBFS), LP4: ref = converged implicit at 384 kHz; then secant@96k minus ref, PC(1 pass)@96k minus ref')
for f0 in (220.0,1200.0):
  for fcr in (1.0,2.0):
    for reso in (50,85):
      for lab,A,kd in (('drive0 -6dBFS',0.5,1.0),('drive0 0dBFS',1.0,1.0),('drive100 -6dBFS',0.5,31.62)):
        k=4*reso/90; res=[]
        for fs,it in ((384000.0,30),(96000.0,0),(96000.0,1)):
            n=int(fs*0.25); t=np.arange(n)/fs; x=A*np.sin(2*np.pi*f0*t)
            if kd>1: x=np.tanh(x*kd)/math.sqrt(kd)
            res.append(np.array(harms(ladder(x,f0*fcr,k,fs,iters=it),fs,f0)))
        ref,se,pc=res
        m=ref>-100
        print(f'f0 {f0:.0f} fc {f0*fcr:.0f} reso {reso} {lab:16s} ref '+' '.join('%6.1f'%v for v in ref)+'  | sec '+' '.join('%+5.1f'%v if mm else '   . ' for v,mm in zip(se-ref,m))+'  | pc '+' '.join('%+5.1f'%v if mm else '   . ' for v,mm in zip(pc-ref,m))); sys.stdout.flush()
print('PC (1 pass) self-osc pitch at 96k')
for k in (4.2,4.44):
    row=[]
    for fc in (1000,4000,8000,12000):
        y=ladder(None,fc,k,96000.0,n=int(96000*0.4),imp=0.05,iters=1); f,a=freq(y,96000.0,0.3); row.append(f"{fc}: {1200*math.log2(f/fc):+.1f}c/{a:.3f}")
    print('k',k,'  '.join(row)); sys.stdout.flush()
