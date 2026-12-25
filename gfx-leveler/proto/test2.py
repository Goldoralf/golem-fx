import numpy as np, sys, scipy.signal as ss, pickle, os
from load import load
from lev import run, detector, yin_clarity
base='/home/raph/Musique/sep-compare/cherub-rock/'
T0,T1=55,262
sr,v=load(base+'B-roformer+6s/vocals.wav',T0,T1)
band=sum(load(base+'A-htdemucs_6s/'+s+'.wav',T0,T1)[1] for s in ['drums','bass','guitar','other'])
n=len(v); t=np.arange(n)/sr
rng=np.random.default_rng(1)
kn=np.arange(0,T1-T0+6,3.0); walk=np.interp(t,kn,rng.uniform(-8,8,len(kn)))
walk=ss.filtfilt(*ss.butter(1,0.3/(sr/2)),walk)
for s0 in [20,47,88,131,170]:
    m=(t>s0)&(t<s0+3); walk[m]-=12*np.sin(np.pi*(t[m]-s0)/3)**0.3
d=10**(walk/20)
kd=lambda y:detector(y,sr,0)
def L(y): return -0.691+10*np.log10(np.mean(y**2)+1e-20)
blk=32; vd=kd(v); nb=n//blk
vms=np.mean(vd[:nb*blk].reshape(nb,blk)**2,1)
tr=ss.lfilter([1-np.exp(-blk/sr/0.05)],[1,-np.exp(-blk/sr/0.05)],vms)
truth=10*np.log10(tr+1e-20)-0.691; vact=truth>np.max(truth)-45
va=L(np.concatenate([vd[i*blk:(i+1)*blk] for i in np.where(vact)[0][::7]]))
bl_db=float(sys.argv[1])
bscale=10**((va+bl_db-L(kd(band)))/20)
mic=d*v+bscale*band; clean=v+bscale*band
cf=f'clar{bl_db}.pkl'
if os.path.exists(cf): cm,cc=pickle.load(open(cf,'rb'))
else: cm=yin_clarity(mic,sr); cc=yin_clarity(clean,sr); pickle.dump((cm,cc),open(cf,'wb'))
print(f"bleed {bl_db} dB re voice; walk std {walk.std():.1f} dB")
def frames(y,fl=0.4):
    m=int(fl*sr); k=len(y)//m; yd=kd(y)[:k*m].reshape(k,m); return -0.691+10*np.log10(np.mean(yd**2,1)+1e-20)
vt=frames(v); okf=vt>np.max(vt)-30
def spread(y): f=frames(y); return np.std(f[okf])
print(f"400 ms spread natural {spread(v):.2f} walked {spread(d*v):.2f}")
cases=[('voicing w24',dict()),('voicing w18',dict(window=18)),('w18 min_on 40ms',dict(window=18,min_on=0.04)),
       ('w15 min_on 40ms',dict(window=15,min_on=0.04)),('w18 min40 voicing .25',dict(window=18,min_on=0.04,voicing=0.25)),
       ('w18 min40 no catch',dict(window=18,min_on=0.04,catch=0)),('w18 min40 catch 1',dict(window=18,min_on=0.04,catch=1.0)),
       ('w18 min40 speed .4',dict(window=18,min_on=0.04,speed=0.4)),('w18 min40 speed 1.5',dict(window=18,min_on=0.04,speed=1.5)),
       ('w18 min40 integ .2',dict(window=18,min_on=0.04,integ=0.2)),('w18 min40 integ 1',dict(window=18,min_on=0.04,integ=1.0)),
       ('level-only w18 min40',dict(window=18,min_on=0.04,use_voicing=False))]
for name,kw in cases:
    g,act,V,_=run(mic,sr,clar=cm,**kw)
    g0,_,_,_=run(clean,sr,clar=cc,**kw)
    G=np.repeat(10**(g/20),blk); G=np.concatenate([G,np.full(n-len(G),G[-1])])
    wb=walk[::blk][:len(g)]; va_=vact[:len(g)]
    e=(g-(g0-wb))[va_]; e-=np.median(e)
    pa=~va_; dg=np.diff(g); rise=np.sum(np.clip(dg,0,None)[pa[1:]])
    pm=np.repeat(pa,blk); pm=np.concatenate([pm,np.zeros(n-len(pm),bool)])
    bgain=L(kd(G*bscale*band)[pm])-L(kd(bscale*band)[pm])
    print(f"{name:24s} walk-err p50 {np.median(abs(e)):.2f} p95 {np.percentile(abs(e),95):.2f} | spread {spread(G*d*v):.2f} | act {act.mean()*100:4.1f}% false {np.mean(act[pa])*100:4.1f}% missed {np.mean(~act[va_])*100:4.1f}% | pause rise {rise:5.1f} | bleed {bgain:+.1f} dB")
