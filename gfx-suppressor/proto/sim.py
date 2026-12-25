"""Feedback-suppressor prototype: closed-loop simulation (room IR + gain), detector, trial notch.
Decides: does a trial-notch confirmation separate feedback from sustained pure tones? ASG, reaction, FP."""
import numpy as np, scipy.signal as ss, scipy.io.wavfile as wf, sys, json
FS = 16000; B = 64; N = 1024; HOP = 128
rng = np.random.default_rng(1)

def room_ir(t60=0.5, d0_ms=6.0, seed=2, colour=None):
    r = np.random.default_rng(seed); L = int(FS * t60 * 1.2)
    n = np.arange(L); env = 10 ** (-3 * n / (FS * t60))
    h = r.standard_normal(L) * env; h[:int(d0_ms * FS / 1000)] = 0
    # mild HF damping like a real room/mic chain
    b, a = ss.butter(2, 6000 / (FS / 2)); h = ss.lfilter(b, a, h)
    b, a = ss.butter(1, 120 / (FS / 2), 'high'); h = ss.lfilter(b, a, h)
    if colour:
        for fc, g, q in colour:
            A = 10 ** (g / 40); w = 2 * np.pi * fc / FS; al = np.sin(w) / (2 * q)
            b = np.array([1 + al * A, -2 * np.cos(w), 1 - al * A]); a = np.array([1 + al / A, -2 * np.cos(w), 1 - al / A]); h = ss.lfilter(b / a[0], a / a[0], h)
    H = np.fft.rfft(h, 1 << 17); peak = np.abs(H).max()
    return h / peak  # normalised: MSG = 0 dB (max |H| = 1)

def peq(f0, gdb, bw_oct):
    """RBJ peaking biquad, bandwidth in octaves (between midpoint-gain points)."""
    A = 10 ** (gdb / 40); w = 2 * np.pi * f0 / FS
    alpha = np.sin(w) * np.sinh(np.log(2) / 2 * bw_oct * w / np.sin(w))
    b = np.array([1 + alpha * A, -2 * np.cos(w), 1 - alpha * A]); a = np.array([1 + alpha / A, -2 * np.cos(w), 1 - alpha / A])
    return b / a[0], a / a[0]

class Notch:
    def __init__(s, f, depth, kind): s.f, s.depth, s.kind, s.zi = f, depth, kind, np.zeros(2); s.t_set = 0; s.state = 'trial'
    def run(s, x, width):
        if s.depth > -0.05: return x
        b, a = peq(s.f, s.depth, width); y, s.zi = ss.lfilter(b, a, x, zi=s.zi); return y

class Detector:
    def __init__(s, cfg):
        s.c = cfg; s.win = np.hanning(N + 1)[:-1]; s.prev = None; s.tracks = []; s.notches = []; s.frame = 0
        s.black = []  # (f, until_frame)
        s.log = []; s.Ltot = []
    def frame_in(s, buf):
        c = s.c; X = np.fft.rfft(buf * s.win); P = np.abs(X) ** 2 + 1e-20; Ld = 10 * np.log10(P / (np.sum(s.win) / 2) ** 2)
        ph = np.angle(X); s.frame += 1
        s.P = P; s.Ptot = P.sum()
        k = np.arange(2, len(P) - 9)
        lm = (Ld[k] > Ld[k - 1]) & (Ld[k] >= Ld[k + 1]) & (Ld[k] > Ld[k - 2]) & (Ld[k] >= Ld[k + 2])
        cands = []
        for kk in k[lm]:
            if kk * FS / N < c['lowest']: continue
            if Ld[kk] < c['floor']: continue
            nb = np.r_[Ld[kk - 8:kk - 3], Ld[kk + 4:kk + 9]]
            pnpr = Ld[kk] - 10 * np.log10(np.mean(10 ** (nb / 10)))
            if pnpr < c['pnpr']: continue
            if s.prev is not None:
                dphi = ph[kk] - s.prev[kk] - 2 * np.pi * kk * HOP / N; dphi = (dphi + np.pi) % (2 * np.pi) - np.pi
                f = (kk + dphi * N / (2 * np.pi * HOP)) * FS / N
            else: f = kk * FS / N
            lo, hi = max(1, int(kk / 1.414)), min(len(Ld) - 1, int(kk * 1.414) + 1)
            nbr = np.r_[Ld[lo:max(lo, kk - 3)], Ld[kk + 4:hi]]
            Lrest = np.median(nbr) if c['ref'] == 'local' else 10 * np.log10(max(s.Ptot - P[kk - 3:kk + 4].sum(), 1e-20) / (np.sum(s.win) / 2) ** 2)
            cands.append((f, Ld[kk], kk, Lrest))
        s.prev = ph
        # match to tracks
        new = []
        for f, L, kk, Ltot in cands:
            best = None
            for t in s.tracks:
                if abs(t['f'][-1] - f) < 1.2 * FS / N and (best is None or abs(t['f'][-1] - f) < abs(best['f'][-1] - f)): best = t
            if best is not None and best.get('seen') != s.frame:
                best['f'].append(f); best['L'].append(L); best['Lt'].append(Ltot); best['seen'] = s.frame; best['miss'] = 0
            else:
                new.append({'f': [f], 'L': [L], 'Lt': [Ltot], 'seen': s.frame, 'miss': 0, 'born': s.frame})
        for t in s.tracks:
            if t['seen'] != s.frame: t['miss'] += 1
        s.tracks = [t for t in s.tracks if t['miss'] <= 2] + new
        s.decide(Ld)
    def harmonic(s, t, Ld):
        """Musical if >= comb partner peaks (within phpr dB) share a common f0 >= 70 Hz with the candidate.
        A candidate that is the comb's lowest member with every partner >= 20 dB under it (a clipped howl's
        own harmonics) is not vetoed."""
        f = np.median(t['f'][-4:]); L = t['L'][-1]
        partners = [(np.median(u['f'][-3:]), u['L'][-1]) for u in s.tracks
                    if u is not t and u['seen'] == s.frame and L - u['L'][-1] <= s.c['phpr']]
        for k in range(1, 17):
            f0 = f / k
            if f0 < 70: break
            hit = [(p, Lp) for p, Lp in partners if round(p / f0) >= 1 and abs(p - round(p / f0) * f0) < max(1.5, 0.003 * p)]
            if k == 1 and hit and all(p > f and L - Lp >= 20 for p, Lp in hit): continue
            if len(hit) >= s.c['comb']: return True
        return False
    def notch_at(s, f):
        for n in s.notches:
            if abs(np.log2(f / n.f)) < s.c['width'] * 0.75: return n
        return None
    def decide(s, Ld):
        c = s.c; fr = s.frame
        s.black = [(f, u) for f, u in s.black if u > fr]
        for t in s.tracks:
            if len(t['f']) < c['age']:
                n = s.notch_at(t['f'][-1])
                if n is not None and t['seen'] == fr and (getattr(n, 'wfr', -1) != fr or t['L'][-1] > n.wL):
                    if getattr(n, 'wfr', -1) == fr: n.watch.pop()
                    n.watch.append((fr, t['L'][-1] - t['Lt'][-1], 0.0, t['Lt'][-1])); n.wfr = fr; n.wL = t['L'][-1]
                continue
            f = np.median(t['f'][-c['age']:]); fsd = np.std(t['f'][-c['age']:])
            L = np.array(t['L'][-c['age']:]); Lt = np.array(t['Lt'][-c['age']:])
            slope = np.polyfit(np.arange(len(L)), L, 1)[0]; slope_t = np.polyfit(np.arange(len(Lt)), Lt, 1)[0]
            n = s.notch_at(f)
            if n is not None:
                if t['seen'] == fr and (getattr(n, 'wfr', -1) != fr or t['L'][-1] > n.wL):
                    if getattr(n, 'wfr', -1) == fr: n.watch.pop()
                    n.watch.append((fr, t['L'][-1] - t['Lt'][-1], slope, t['Lt'][-1])); n.wfr = fr; n.wL = t['L'][-1]
                continue
            if any(abs(np.log2(f / bf)) < 1 / 12 for bf, _ in s.black): continue
            stable = fsd < c['fsd_hz'] + c['fsd_rel'] * f
            R = L - Lt; h = len(R) // 2
            s1 = np.polyfit(np.arange(h), R[:h], 1)[0]; s2 = np.polyfit(np.arange(len(R) - h), R[h:], 1)[0]
            grow = (min(s1, s2) > c['grow']) or (L[-1] > c['loud'] and R[-1] > 15)
            if not grow and len(t['L']) >= c['long']:
                RL = np.array(t['L'][-c['long']:]) - np.array(t['Lt'][-c['long']:]); q = len(RL) // 3
                sl = [np.polyfit(np.arange(q), RL[i * q:(i + 1) * q], 1)[0] for i in range(3)]
                fl = np.std(t['f'][-c['long']:]) < c['fsd_hz'] + c['fsd_rel'] * f
                grow = fl and min(sl) > c['grow_slow']
            if not (stable and grow):
                t['gfr'] = 0; continue
            t['gfr'] = t.get('gfr', 0) + 1
            if c['harm'] and t['gfr'] < c['veto_frames'] and s.harmonic(t, Ld): continue
            if len(s.notches) >= c['max_live']:
                old = [x for x in s.notches if x.state == 'set']
                if not old: continue
                s.notches.remove(min(old, key=lambda x: x.t_set))
            nn = Notch(f, c['trial_db'] if c['trial'] else -c['step_db'], 'live'); nn.t_set = fr; nn.t_last = fr; nn.watch = []; nn.track = t
            nn.state = 'trial' if c['trial'] else 'set'
            nn.pre = np.polyfit(np.arange(4), R[-4:], 1)[0]; nn.pre_R = R[-1]; nn.pre_ref = Lt[-1]
            s.notches.append(nn); s.log.append(('trial' if c['trial'] else 'set', fr, round(f, 1)))
        # evaluate trials / deepen
        for n in list(s.notches):
            age = fr - n.t_set
            if n.state == 'trial' and fr - n.t_last >= c['trial_frames']:
                w = [x for x in n.watch if x[0] > n.t_last + 1]
                if len(w) >= 3: post = np.polyfit([x[0] for x in w], [x[1] for x in w], 1)[0]
                else:
                    last = n.watch[-1][1] if n.watch else -99
                    post = -99 if (n.pre_R - last) >= -c['trial_db'] + 6 or not n.watch else 0.0
                ref_fell = bool(n.watch) and (n.pre_ref - min(x[3] for x in n.watch)) >= c['ref_fall']
                if ref_fell: post = 0.0
                if post < -c['conf']:
                    n.state = 'set'; n.t_last = fr; s.log.append(('confirm', fr, round(n.f, 1), round(post, 2), n.depth))
                elif c['prov'] and n.pre > c['grow'] and abs(post) <= c['still'] and n.depth == c['trial_db'] and not ref_fell:
                    n.state = 'prov'; n.t_last = fr; n.prov_depth = n.depth; s.log.append(('prov', fr, round(n.f, 1), round(post, 2)))
                elif post > c['still'] and n.depth > -c['max_db']:
                    n.pre = post; n.depth -= 6; n.t_last = fr; n.watch = []; s.log.append(('ladder', fr, round(n.f, 1), round(post, 2), n.depth))
                else:
                    s.notches.remove(n); s.black.append((n.f, fr + c['black_frames'])); s.log.append(('reject', fr, round(n.f, 1), round(post, 2), [(x[0], round(x[1],1)) for x in n.watch]))
            elif n.state == 'prov':
                age = fr - n.t_last
                if age >= c['prov_hold'] and (age - c['prov_hold']) % c['rel_step'] == 0:
                    # release-test: slope after the previous step, first frame excluded
                    w = [x for x in n.watch if x[0] > fr - c['rel_step'] + 1]
                    if n.depth > n.prov_depth and len(w) >= 3 and np.polyfit([x[0] for x in w], [x[1] for x in w], 1)[0] > c['regrow']:
                        n.depth = n.prov_depth; n.state = 'set'; n.t_last = fr; s.log.append(('confirm-release', fr, round(n.f, 1)))
                    elif n.depth < -0.1:
                        n.depth = min(0.0, n.depth + 3)
                    else:
                        s.notches.remove(n); s.log.append(('prov-gone', fr, round(n.f, 1)))
            elif n.state == 'set':
                w = [x for x in n.watch if x[0] > fr - 4]
                if len(w) >= 3 and np.polyfit([x[0] for x in w], [x[1] for x in w], 1)[0] > c['grow_slow'] and n.depth > -c['max_db'] and fr - n.t_last >= 4:
                    # still there and not falling: deepen 3 dB
                    n.depth = max(n.depth - 3, -c['max_db']); n.t_last = fr; s.log.append(('deepen', fr, round(n.f, 1), n.depth))
    def apply(s, x):
        for n in s.notches: x = n.run(x, s.c['width'])
        return x

CFG = dict(lowest=90, floor=-70, pnpr=15, age=8, comb=2,  still=0.3, veto_frames=50, prov=True, prov_hold=250, rel_step=31, regrow=0.15, ref_fall=6, ref='local', drop=99, long=48, grow_slow=0.05, fsd_hz=0.5, fsd_rel=0.001, grow=0.4, loud=-25, harm=True, phpr=30, comod=0.6,
           width=1 / 20, trial=True, trial_db=-6, trial_frames=6, conf=0.8, black_frames=62, max_live=8, step_db=6, max_db=18)

def run(src, ir, gain_db, cfg, closed=True, ramp=None):
    """src: source at the mic. gain_db: forward gain re MSG (scalar or per-sample array)."""
    n = len(src); L = len(ir); u_hist = np.zeros(n + L); mic = np.zeros(n); out = np.zeros(n)
    det = Detector(cfg) if cfg else None; abuf = np.zeros(N); g = np.broadcast_to(10 ** (np.asarray(gain_db) / 20), (n,))
    for i in range(0, n, B):
        j = min(i + B, n); m = j - i
        fb = np.convolve(u_hist[i:i + L - 1 + m], ir, 'valid')[::-1][:m] if False else None
        seg = u_hist[i: i + L - 1 + m]  # u_hist index offset L: u[k] stored at k+L
        fbk = np.convolve(seg, ir, 'valid')[:m] if closed else 0
        x = src[i:j] + fbk; mic[i:j] = x
        y = det.apply(x) if det else x
        u = np.tanh(y * g[i:j] * 0.5) * 2  # PA soft clip at ~ +6 dBFS
        out[i:j] = y; u_hist[i + L:j + L] = u
        if det:
            abuf = np.r_[abuf[m:], x]
            if (j // HOP) != (i // HOP) or m == HOP: det.frame_in(abuf)
    return mic, out, det

def level_track(x, win=1600):
    p = np.convolve(x ** 2, np.ones(win) / win, 'same'); return 10 * np.log10(p + 1e-20)

def sources(dur):
    t = np.arange(int(dur * FS)) / FS; S = {}
    S['noise'] = 10 ** (-60 / 20) * rng.standard_normal(len(t))
    def vowel(f0, vib=0.0, amp=0.1):
        ph = 2 * np.pi * np.cumsum(f0 * (1 + vib * np.sin(2 * np.pi * 5.5 * t))) / FS
        x = sum((1 / k ** 1.2) * np.sin(k * ph) for k in range(1, int(5000 / f0)))
        for fc, bw in ((700, 110), (1220, 120), (2600, 160)):
            b, a = ss.iirpeak(fc / (FS / 2), fc / bw); x = x + 3 * ss.lfilter(b, a, x)
        return amp * x / np.abs(x).max()
    # straight-tone sung notes (no vibrato), 2 s each, the singer's worst case
    notes = [220, 247, 262, 294, 330, 392]; seg = len(t) // len(notes)
    v = np.concatenate([vowel(f)[:seg] * np.minimum(1, np.arange(seg) / 800) * np.minimum(1, (seg - np.arange(seg)) / 800) for f in notes])
    S['voice_straight'] = np.pad(v, (0, len(t) - len(v)))
    vv = np.concatenate([vowel(f, 0.006 * 2)[:seg] * np.minimum(1, np.arange(seg) / 800) * np.minimum(1, (seg - np.arange(seg)) / 800) for f in notes])
    S['voice_vibrato'] = np.pad(vv, (0, len(t) - len(vv)))
    # flute / whistle: near-pure sustained sines (harmonics at -35 dB), the classic false positive
    fl = np.concatenate([0.1 * (np.sin(2 * np.pi * f * t[:seg]) + 0.018 * np.sin(4 * np.pi * f * t[:seg])) * np.minimum(1, np.arange(seg) / 400) * np.minimum(1, (seg - np.arange(seg)) / 400) for f in (523, 659, 784, 880, 1047, 1319)])
    S['pure_tones'] = np.pad(fl, (0, len(t) - len(fl)))
    sr, g = wf.read('/home/raph/golem/library/di-refs/guitar/clean.wav'); g = g.astype(float) / 2 ** 31
    g = ss.resample_poly(g, 1, 3); g = np.resize(g, len(t)); S['guitar_clean'] = 0.5 * g / np.abs(g).max()
    return S

if __name__ == '__main__':
    print('ok')
