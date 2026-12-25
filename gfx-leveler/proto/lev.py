import numpy as np, scipy.signal as ss
from load import load

def kweight(sr):
    # libebur128's per-rate design of the BS.1770 pre-filter
    f0=1681.974450955533; G=3.999843853973347; Q=0.7071752369554196
    K=np.tan(np.pi*f0/sr); Vh=10**(G/20); Vb=Vh**0.4996667741545416
    a0=1+K/Q+K*K
    b1=[(Vh+Vb*K/Q+K*K)/a0, 2*(K*K-Vh)/a0, (Vh-Vb*K/Q+K*K)/a0]
    a1=[1, 2*(K*K-1)/a0, (1-K/Q+K*K)/a0]
    f0=38.13547087602444; Q=0.5003270373238773; K=np.tan(np.pi*f0/sr)
    b2=[1,-2,1]; a2=[1, 2*(K*K-1)/(1+K/Q+K*K), (1-K/Q+K*K)/(1+K/Q+K*K)]
    return (b1,a1),(b2,a2)

def detector(x, sr, hpf=80):
    (b1,a1),(b2,a2)=kweight(sr)
    y=ss.lfilter(b1,a1,x); y=ss.lfilter(b2,a2,y)
    if hpf>0:
        b,a=ss.butter(2,hpf/(sr/2),'high'); y=ss.lfilter(b,a,y)
    return y

def yin_clarity(x, sr, hop_s=32/12000, fmin=70, fmax=1000):
    # decimate to ~12 kHz, YIN CMNDF min over [fmax..fmin] each hop; window = tau_max
    q=int(round(sr/12000)); 
    y=ss.decimate(x,q,ftype='iir') if q>1 else x
    r=sr/q; hop=int(round(hop_s*r)); tmin=int(r/fmax); tmax=int(np.ceil(r/fmin))+1; W=tmax
    nfr=(len(y)-W-tmax)//hop
    cl=np.zeros(nfr); lev=np.zeros(nfr)
    idx=np.arange(nfr)*hop
    # vectorised in chunks
    for c0 in range(0,nfr,4000):
        ii=idx[c0:c0+4000]
        fr=np.stack([y[i:i+W+tmax] for i in ii])   # frames of W+tmax, analysis at end
        base=fr[:,:W]
        d=np.zeros((len(ii),tmax+1))
        for t in range(1,tmax+1):
            d[:,t]=np.sum((base-fr[:,t:t+W])**2,axis=1)
        cs=np.cumsum(d[:,1:],axis=1); tau=np.arange(1,tmax+1)
        cm=np.ones_like(d); cm[:,1:]=d[:,1:]*tau/np.maximum(cs,1e-20)
        cl[c0:c0+4000]=cm[:,tmin:tmax+1].min(1)
        lev[c0:c0+4000]=np.mean(base**2,axis=1)
    t_end=(idx+W+tmax)*q/sr   # time at which the analysis is available (causal)
    return t_end, cl

def run(x, sr, target=-20., speed=0.7, cut_rate=2.0, boost=12., cut=12., amount=1.0,
        integ=0.4, window=24., floor=-50., voicing=0.35, use_voicing=True, catch=0.5,
        hpf=80, blk=32, hang=0.15, clar=None, min_on=0.0):
    xd=detector(x,sr,hpf)
    nb=len(x)//blk
    ms=np.mean(xd[:nb*blk].reshape(nb,blk)**2,axis=1)
    dt=blk/sr
    # fast level: 20 ms exponential mean square (VAD), in LUFS-like dB
    af=1-np.exp(-dt/0.02)
    tcl,cl=(clar if clar is not None else yin_clarity(x,sr)) if use_voicing else (None,None)
    clb=np.ones(nb)
    if use_voicing:
        tb=(np.arange(nb)+1)*dt
        k=np.searchsorted(tcl,tb,side='right')-1
        clb=np.where(k>=0, cl[np.maximum(k,0)], 1.0)
    P=10**((target+0.691)/10); pf=1e-10
    g=0.0; gains=np.zeros(nb); act=np.zeros(nb,bool); V=np.zeros(nb)
    inactive=10.0; active_t=0.0; hangc=0.0; on_t=0.0
    for i in range(nb):
        pf+=af*(ms[i]-pf)
        Lf=-0.691+10*np.log10(pf+1e-20)
        Lv=-0.691+10*np.log10(P)
        voiced = (clb[i]<voicing) if use_voicing else True
        a0 = (Lf>floor) and (Lf>Lv-window) and voiced
        on_t = on_t+dt if a0 else 0.0
        a = a0 and on_t>=min_on
        if a: hangc=hang
        elif hangc>0: hangc-=dt; a_h=True
        a_eff = a  # update the loudness only on truly active blocks
        if a_eff:
            if inactive>0.6: active_t=0.0
            inactive=0.0; active_t+=dt
            c = catch if active_t<0.4 else 0.0
            tau_i = integ/(1+3*c)
            P+= (1-np.exp(-dt/tau_i))*(ms[i]-P)
        else:
            inactive+=dt
        Lv=-0.691+10*np.log10(P)
        gstar=np.clip(amount*(target-Lv),-cut,boost)
        c = catch if (active_t<0.4 and inactive==0) else 0.0
        tau=speed/(1+3*c)
        if gstar<g: tau/=cut_rate
        # ride only while voice is active or in the hangover
        if a_eff or hangc>0:
            g+=(1-np.exp(-dt/tau))*(gstar-g)
        gains[i]=g; act[i]=a; V[i]=Lv
    return gains, act, V, blk
