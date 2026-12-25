# Decide: is Relative detection usable on a bass's low band, or is Auto (band re its own average) needed?
import numpy as np, sys
from scipy.io import wavfile
from scipy.signal import butter, sosfilt, iirpeak, lfilter, tf2sos
def load(p):
    fs,x=wavfile.read(p); x=x.astype(np.float64)
    if x.ndim>1: x=x[:,0]
    return fs, x/np.max(np.abs(x))*0.5
def level_db(x,fs,W):
    # RMS one-pole 5 ms then sliding max over W (approx with max filter), in dB
    a=np.exp(-1/(0.005*fs)); p=lfilter([1-a],[1,-a],x*x)
    from scipy.ndimage import maximum_filter1d
    w=int(W*fs); p=maximum_filter1d(p,w,origin=(w-1)//2)
    return 10*np.log10(p+1e-20)
for name in sys.argv[1:]:
    print(name, 'duration', end=' ')
    fs,x=load(name); print(len(x)/fs,'s')
    full=level_db(x,fs,0.04)
    # full: slow release 300 ms in dB
    a=np.exp(-1/(0.3*fs)); f2=full.copy()
    for n in range(1,len(f2)): f2[n]=max(full[n], f2[n-1]*a+full[n]*(1-a)) if False else (full[n] if full[n]>f2[n-1] else f2[n-1]+(full[n]-f2[n-1])*(1-a))
    def bp(f0,Q):
        # two cascaded bandpass at Q*0.644
        b,aa=iirpeak(f0,Q*0.644,fs) # peak filter ~ BP unity at f0
        return sosfilt(np.vstack([tf2sos(b,aa)]*2),x)
    sos_lp=butter(4,150,'low',fs=fs,output='sos')
    act=full>-50
    for lab,band,W in [('bell 100 Hz Q1',bp(100,1.0),0.019),('bell 250 Hz Q1.4',bp(250,1.4),0.007),('LP4 150 Hz (low shelf)',sosfilt(sos_lp,x),0.04),('bell 800 Hz Q1.4',bp(800,1.4),0.005)]:
        b=level_db(band,fs,W)
        rel=(b-f2)[act]
        # auto: band minus its own 4 s average (dB domain, gated)
        a4=np.exp(-1/(4*fs)); avg=np.zeros_like(b); s=None
        for n in range(len(b)):
            if full[n]>-50: s=b[n] if s is None else s+(b[n]-s)*(1-a4)
            avg[n]=s if s is not None else b[n]
        aut=(b-avg)[act]
        p=lambda v: ' '.join(f'{np.percentile(v,q):6.1f}' for q in (5,50,95))
        print(f'{name:10s} {lab:24s} rel p5/50/95: {p(rel)} | auto p5/50/95: {p(aut)} | absolute p5/50/95: {p(b[act])}')
