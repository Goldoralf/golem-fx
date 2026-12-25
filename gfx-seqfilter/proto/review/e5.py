import sys; sys.path.insert(0,'.')
import numpy as np, math
from nl import *
from e2lib import adaa_tanh, worst, LP4, HP4
def flow(fs,os,f0,A,db,fc=0,k=0,mix=LP4,core=False,adaa=True):
    kd=10**(db/20); n=int(fs*0.4); t=np.arange(n)/fs; x=A*np.sin(2*np.pi*f0*t)
    for _ in range(int(math.log2(os))): x=up2(x)
    x=(adaa_tanh(x*kd) if adaa else np.tanh(x*kd))/math.sqrt(kd)
    y=ladder(x,fc,k,fs*os,mix) if core else x
    for _ in range(int(math.log2(os))): y=down2(y)
    return worst(y,fs,f0)[0]
print('drive stage alone, sine -6 dBFS: worst alias dBc  1x / 2x / 4x  (ADAA1) ; 2x no ADAA')
for fs in (48000.0,44100.0):
    for f0 in (1235.0,2500.0,3500.0):
        for db in (12,18,21,24,27,30):
            print(f'{fs:.0f} f0 {f0:.0f} drive +{db} dB: '+' / '.join('%.1f'%flow(fs,o,f0,0.5,db) for o in (1,2,4))+'  ; %.1f'%flow(fs,2,f0,0.5,db,adaa=False)); sys.stdout.flush()
print('with ladder LP4 fc 15k k 3.8 / HP4 fc 1k, f0 1235, 48k, 2x')
for db in (18,24,30):
  for f0 in (1235.0,2500.0):
    print(db,f0, '%.1f'%flow(48000.0,2,f0,0.5,db,15000,3.8,LP4,True), '%.1f'%flow(48000.0,2,f0,0.5,db,1000,3.8,HP4,True), '4x: %.1f'%flow(48000.0,4,f0,0.5,db,15000,3.8,LP4,True)); sys.stdout.flush()
