import numpy as np, sys, scipy.signal as ss
from load import load
from lev import run, detector
base='/home/raph/Musique/sep-compare/cherub-rock/'
T0,T1=55,262
sr,v=load(base+'B-roformer+6s/vocals.wav',T0,T1)
band=sum(load(base+'A-htdemucs_6s/'+s+'.wav',T0,T1)[1] for s in ['drums','bass','guitar','other'])
n=len(v); t=np.arange(n)/sr
rng=np.random.default_rng(1)
# distance walk in dB: slow smoothed random walk +-8 dB plus head turns (-12 dB, 2-4 s)
kn=np.arange(0,T1-T0+6,3.0); walk=np.interp(t,kn,rng.uniform(-8,8,len(kn)))
walk=ss.filtfilt(*ss.butter(1,0.3/(sr/2)),walk)
for s0 in [20,47,88,131,170]:
    m=(t>s0)&(t<s0+3); walk[m]-=12*np.sin(np.pi*(t[m]-s0)/3)**0.3
d=10**(walk/20)
kd=lambda y:detector(y,sr,0)
def L(y): return -0.691+10*np.log10(np.mean(y**2)+1e-20)
# voice truth: 400 ms frames
blk=32
vd=kd(v); nb=n//blk
vms=np.mean(vd[:nb*blk].reshape(nb,blk)**2,1)
tr=(ss.lfilter([1-np.exp(-blk/sr/0.05)],[1,-np.exp(-blk/sr/0.05)],vms))
truth=10*np.log10(tr+1e-20)-0.691
vact=truth>np.max(truth)-45
vlev=L(vd[np.repeat(vact,blk)[:len(vd)] if False else slice(None)])
bl_db=float(sys.argv[1]) if len(sys.argv)>1 else -22
# loudness of voice active vs band
va=L(np.concatenate([vd[i*blk:(i+1)*blk] for i in np.where(vact)[0][::7]]))
bscale=10**((va+bl_db-L(kd(band)))/20)
mic=d*v+bscale*band
print(f"voice active loudness {va:.1f} LUFS, bleed at {bl_db} dB re voice, walk std {walk.std():.1f} dB")
def frames(y,fl=0.4):
    m=int(fl*sr); k=len(y)//m; yd=kd(y)[:k*m].reshape(k,m); return -0.691+10*np.log10(np.mean(yd**2,1)+1e-20)
vt=frames(v); okf=vt>np.max(vt)-30
def spread(y): f=frames(y); return np.std(f[okf])
print(f"400 ms voice-loudness spread: natural {spread(v):.2f}  walked {spread(d*v):.2f}")
cases=[('level only, win 24',dict(use_voicing=False)),
       ('voicing, win 24',dict()),
       ('voicing, win 18',dict(window=18)),
       ('voicing, no catch',dict(catch=0)),
       ('voicing, speed 2 s',dict(speed=2.0)),
       ('voicing, speed 0.3 s',dict(speed=0.3)),
       ('voicing, integ 1 s',dict(integ=1.0)),
       ('voicing, amount 70%',dict(amount=0.7))]
for name,kw in cases:
    g,act,V,blk=run(mic,sr,**kw)
    G=np.repeat(10**(g/20),blk); G=np.concatenate([G,np.full(n-len(G),G[-1])])
    out_v=G*d*v
    # tracking error during voice: g + walk should be constant
    wb=walk[::blk][:len(g)]; e=(g+wb)[vact[:len(g)]]; e-=np.median(e)
    # pauses: gain rise while voice truly inactive
    pa=~vact[:len(g)]; dg=np.diff(g); rise=np.sum(np.clip(dg,0,None)[pa[1:]])
    # bleed in pauses: output bleed level vs input, during truth-inactive
    pm=np.repeat(pa,blk); pm=np.concatenate([pm,np.zeros(n-len(pm),bool)])
    bin_=L(kd(bscale*band)[pm]); bout=L(kd(G*bscale*band)[pm])
    print(f"{name:22s} err |p50| {np.median(abs(e)):.2f} p95 {np.percentile(abs(e),95):.2f} dB | out spread {spread(out_v):.2f} | "
          f"active {act.mean()*100:4.1f}% (truth {vact.mean()*100:4.1f}%) false-act {np.mean(act[pa])*100:4.1f}% | pause rise {rise:5.1f} dB | bleed in pauses {bout-bin_:+.1f} dB")
