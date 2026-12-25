import numpy as np, math, sys
sys.path.insert(0,'.')
from ladder import run, freq
fs=96000.0
for k in (4.05,4.1,4.2,4.3,4.44):
    row=[]
    for fc in (110,220,1000,4000):
        y=run(fc,k,fs,int(fs*(3.0 if fc<300 else 0.8)))
        f,a=freq(y,fs); row.append(f"{fc}:{1200*math.log2(f/fc):+.1f}c/{a:.3f}")
    print('k',k,'  '.join(row)); sys.stdout.flush()
# aliasing: 1.2 kHz sine at 0 dBFS * drive 4 (12 dB) into fc 5 kHz, k 3.5
def alias(fs, os):
    n=int(fs*os*0.5); t=np.arange(n)/(fs*os)
    f0=1200.0
    x=np.sin(2*np.pi*f0*t)*1.0
    y=run(5000,3.5,fs*os,n,x=x,drive=4.0)
    if os==2:
        # ideal decimation: FFT brickwall to fs/2 then take every 2nd sample
        Y=np.fft.rfft(y); fr=np.fft.rfftfreq(n,1/(fs*os)); Y[fr>fs/2*0.98]=0; y=np.fft.irfft(Y,n)[::2]
    y=y[len(y)//2:]; w=np.hanning(len(y)); S=np.abs(np.fft.rfft(y*w)); fr=np.fft.rfftfreq(len(y),1/fs)
    fund=S[np.argmin(abs(fr-f0))]
    harm=np.zeros_like(S,bool)
    for h in range(1,int(fs/2/f0)+1): harm|=abs(fr-h*f0)<15
    harm|=fr<20
    worst=20*np.log10(np.max(S[~harm])/fund+1e-20)
    return worst
for fsb in (44100.0,48000.0):
    print(fsb,'1x worst alias dBc %.1f'%alias(fsb,1),' 2x %.1f'%alias(fsb,2))
