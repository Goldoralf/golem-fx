import numpy as np, math, sys
def T(v): return 1.0 if abs(v)<1e-6 else math.tanh(v)/v
def run(fc,k,fs,x,mix):
    g=math.tan(math.pi*min(fc,0.45*fs)/fs); s=[0.0]*4; yp=[0.0]*4; up=0.0; out=np.zeros(len(x))
    for t in range(len(x)):
        a=[T(up)]+[T(yp[i]) for i in range(3)]; b=[T(yp[i]) for i in range(4)]
        al=[g*a[i]/(1+g*b[i]) for i in range(4)]; be=[s[i]/(1+g*b[i]) for i in range(4)]
        A=1.0;B=0.0
        for i in range(4): B=al[i]*B+be[i]; A=al[i]*A
        u=(x[t]-k*B)/(1+k*A); inp=u; ys=[u]
        for i in range(4):
            y=al[i]*inp+be[i]; s[i]=2*y-s[i]; yp[i]=y; inp=y; ys.append(y)
        up=u; out[t]=sum(m*v for m,v in zip(mix,ys))
    return out
def alias(fs,os,f0,fc,k,drive,mix):
    n=int(fs*os*0.4); t=np.arange(n)/(fs*os); x=np.sin(2*np.pi*f0*t)*drive
    y=run(fc,k,fs*os,x,mix)
    if os==2:
        Y=np.fft.rfft(y); fr=np.fft.rfftfreq(n,1/(fs*os)); Y[fr>fs/2*0.98]=0; y=np.fft.irfft(Y,n)[::2]
    y=y[len(y)//2:]; w=np.blackman(len(y)); S=np.abs(np.fft.rfft(y*w)); fr=np.fft.rfftfreq(len(y),1/fs)
    fund=S[np.argmin(abs(fr-f0))]; harm=fr<20
    for h in range(1,int(fs/2/f0)+1): harm|=abs(fr-h*f0)<20
    return 20*np.log10(np.max(S[~harm])/fund+1e-20)
LP4=(0,0,0,0,1); HP4=(1,-4,6,-4,1); BP2=(0,2,-2,0,0)
for name,mix,fc in (('LP4 fc15k',LP4,15000),('LP4 fc3k',LP4,3000),('HP4 fc1k',HP4,1000),('BP2 fc2k',BP2,2000)):
    for drive in (1.0,4.0):
        print(name,'drive',drive,'48k 1x %.1f'%alias(48000,1,2500,fc,3.8,drive,mix),' 2x %.1f'%alias(48000,2,2500,fc,3.8,drive,mix)); sys.stdout.flush()
