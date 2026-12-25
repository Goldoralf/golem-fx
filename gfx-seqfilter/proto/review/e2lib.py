import sys; sys.path.insert(0,'.')
import numpy as np, math
from nl import *
def adaa_tanh(x):
    F=lambda v: abs(v)+math.log1p(math.exp(-2*abs(v)))-math.log(2.0)
    y=np.zeros(len(x)); x1=0.0; F1=F(0.0)
    for i,v in enumerate(x):
        Fv=F(v); d=v-x1
        y[i]=(Fv-F1)/d if abs(d)>1e-5 else math.tanh(0.5*(v+x1))
        x1=v; F1=Fv
    return y
def worst(y,fs,f0):
    y=y[len(y)//2:]; w=np.blackman(len(y)); S=np.abs(np.fft.rfft(y*w)); fr=np.fft.rfftfreq(len(y),1/fs)
    fund=S[np.argmin(abs(fr-f0))]; harm=fr<30
    for h in range(1,int(fs/2/f0)+1): harm|=abs(fr-h*f0)<25
    harm|=fr>20000
    i=np.argmax(np.where(harm,0,S)); return 20*np.log10(S[i]/fund+1e-20), fr[i]
LP4=(0,0,0,0,1); HP4=(1,-4,6,-4,1); BP2=(0,2,-2,0,0)
def flow(fs,os,f0,A,kd,fc,k,mix,core=True,iters=0):
    n=int(fs*0.4); t=np.arange(n)/fs; x=A*np.sin(2*np.pi*f0*t)
    if os==2: x=up2(x)
    if kd>1: x=adaa_tanh(x*kd)/math.sqrt(kd)
    y=ladder(x,fc,k,fs*os,mix,iters=iters) if core else x
    if os==2: y=down2(y)
    return worst(y,fs,f0)
