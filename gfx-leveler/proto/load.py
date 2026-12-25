import numpy as np, scipy.io.wavfile as w, scipy.signal as ss, sys
def load(path, t0=0, t1=None):
    sr,x=w.read(path)
    if x.dtype==np.int16: x=x/32768.0
    elif x.dtype==np.int32: x=x/2**31
    x=x.astype(np.float64)
    if x.ndim>1: x=x.mean(1)
    a=int(t0*sr); b=None if t1 is None else int(t1*sr)
    return sr, x[a:b]
