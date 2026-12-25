import sys; sys.path.insert(0,'.')
import numpy as np, math
from nl import *
fs=96000.0; n=int(fs*0.4); t=np.arange(n)/fs
x=sum(0.25/h*np.sin(2*np.pi*110*h*t) for h in range(1,30))*0.6
step=int(0.0094*fs)
def fc_track(glide_ms, lo=400.0, st=36.0):
    tgt=np.where((np.arange(n)//step)%2==0,0.0,st); m=np.zeros(n); cur=0.0; gl=max(1,int(glide_ms*1e-3*fs))
    start=0.0; t0=0
    for i in range(n):
        if i%step==0: start=cur; t0=i
        f=min(1.0,(i-t0+1)/gl); cur=start+(tgt[i]-start)*f; m[i]=cur
    return lo*2**(m/12)
def hf(y, f1=9000.0):
    y=y[int(0.1*fs):]; S=np.fft.rfft(y*np.hanning(len(y))); fr=np.fft.rfftfreq(len(y),1/fs)
    e=lambda a,b: 10*np.log10(np.sum(np.abs(S[(fr>=a)&(fr<b)])**2)+1e-30)
    return e(f1,20000)-e(20,20000), 20*np.log10(np.max(np.abs(np.diff(y,2))))
print('step edges 400 Hz <-> 3.2 kHz every 9.4 ms; energy 9-20 kHz re total (dB), max |2nd difference| (dB)')
for k,lab in ((3.956,'reso 89'),(4.44,'reso 100')):
    for mix,ml in (((0,0,0,0,1),'LP4'),((0,0,4,-8,4),'BP4'),((1,-4,6,-4,1),'HP4')):
        row=[]
        for gms in (0.0,0.25,1.0,2.0,5.0):
            y=ladder(x,fc_track(gms),k,fs,mix); a,b=hf(y); row.append(f'{gms}ms {a:6.1f}/{b:6.1f} pk {np.max(np.abs(y)):.2f}')
        print(lab,ml,' | '.join(row)); sys.stdout.flush()
