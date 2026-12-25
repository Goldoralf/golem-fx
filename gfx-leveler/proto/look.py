import numpy as np, sys
from load import load
sr,x=load(sys.argv[1])
n=int(0.4*sr); h=int(1.0*sr)
for i in range(0,len(x)-n,h*5):
    seg=x[i:i+n]; print(f"{i/sr:6.1f}s {10*np.log10(np.mean(seg**2)+1e-12):6.1f} dB")
