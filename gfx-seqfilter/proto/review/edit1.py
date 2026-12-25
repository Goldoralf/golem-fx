p='/home/raph/code/golem-fx/gfx-seqfilter/README.md'
s=open(p).read()
def rep(a,b,count=1):
    global s
    assert s.count(a)>=1, a[:70]
    if count==1: assert s.count(a)==1, ('multi',s.count(a),a[:70])
    s=s.replace(a,b)
# --- status
rep("""> **Status: DESIGN** (2026-12-25, Claude Opus 5.5). Not reviewed, not coded. Working crate `gfx-seqfilter`,""",
"""> **Status: DESIGN, reviewed** (2026-12-25, Claude Opus 5.5; reviewed the same day by Claude Fable 5.2: the
> review at the end of this document overrides the body where they differ). Not coded. Working crate `gfx-seqfilter`,""")
rep("""> The prototype quoted in §1.5 [A] is a numpy script in the design session's scratch dir
> (`sf-proto/ladder.py`, `p2.py`, `p3.py`), not in the repo. Its two results decide the design: the
> non-linear ladder needs **2× oversampling at 44.1 / 48 kHz** (−44 dBc worst alias at 1× with drive,
> ≤ −90 dBc at 2×), and its **self-oscillation goes flat by 3 – 31 cents** as resonance rises, so a
> tuning table is needed before the filter can "sing" a sequence in tune.""",
"""> The prototype quoted in §1.5 [A] is in `proto/` (`ladder.py`, `p2.py`, `p3.py`). Two results decide the
> design, as corrected by the review [P]: the **drive stage and the ladder need 2× oversampling at
> 44.1 / 48 kHz** (the ladder alone: −41 dBc worst alias at 1× with a +12 dBFS input, ≤ −86 dBc at 2× through
> the real half-band; the drive stage sets the limit, hence `drive` ≤ +24 dB), and the ladder's
> **self-oscillation goes flat by 5 – 39 cents** as resonance rises from 91 to 100 %, at every cutoff, so a
> tuning table over the resonance is needed before the filter can "sing" a sequence in tune. The cores are
> solved without iteration, by **a predictor and one corrector pass** (§2.2): the single lagged pass of the
> draft detuned the self-oscillation by up to 50 cents more at high cutoffs.""")
# --- neighbours table
rep("""The same bitmask conventions (`pattern`, `accent`, `steps`, `swing`, `trigger`, `sens`, `restart`), applied to the **cutoff**.""",
"""The same bitmask conventions (`pattern`, `accent`, `steps`, `swing`, `trigger`, `sens`, `restart`) and the same clock (gfx-dsp `stepclock`), applied to the **cutoff**.""")
rep("""| `vcf` is this pedal's **Clean** voice, bit-identical.""","""| `vcf` is this pedal's **Clean** voice for its three types, bit-identical at the internal rate.""")
# --- 1.5
rep("""2. **Self-oscillation pitch goes flat with resonance** because of the tanh, not because of the sample rate.
   The same figures come out at 48, 88.2 and 96 kHz:""",
"""2. **Self-oscillation pitch goes flat with resonance** because of the tanh. The table below is the draft's
   single lagged pass at 96 kHz. **Corrected by the review [P]**: its dependence on the cutoff is the
   solver's one-sample lag, not the ladder (it depends on fc / f_i: 1 kHz reads −30.6 c at 96 kHz, −34.5 c at
   192 kHz, −29.9 c at 88.2 kHz, and +11.5 c at 12 kHz / 96 kHz). The converged reference is flat by the same
   amount at every cutoff: −9.8 c at k 4.1, −19.6 c at k 4.2, −38.6 c at k 4.44; with one corrector pass the
   solver matches it within 0.3 c to 8 kHz (§2.2, Review).""")
rep("""   → a **tuning table** c(k, fc / fs) is applied to the cutoff (§2.4). Without it a sequence quantized to
   semitones would play up to a third of a semitone flat.""",
"""   → a **tuning table** c(k) is applied to the cutoff (§2.4). Without it a sequence quantized to
   semitones would play up to 39 cents flat.""")
rep("""   → 1× fails as soon as the core saturates; 2× passes with a 20 dB margin over the −70 dBc target (the
   contract's circuit-simulation bar, used here as the target). **2× at 44.1 / 48 kHz, 1× from 88.2 kHz.**
   The real half-band decimator is measured on the bench (§5).""",
"""   → 1× fails as soon as the core saturates; 2× passes with a margin over the −70 dBc target (the
   contract's circuit-simulation bar, used here as the target). **2× at 44.1 / 48 kHz, 1× from 88.2 kHz.**
   **Review [P]**: "drive ×4" here is a +12 dBFS sine fed straight into the core, not the `drive` stage of
   §2.3, which the prototype left out. Through gfx-dsp's real half-band the same cases give −98 … −117 dBc at
   48 kHz and −87 dBc at 44.1 kHz. The `drive` stage is the limit: see the Review's table, and §2.3.""")
# --- 2.1
rep("""    └▶ highs ▶ [2× up if fs < 80 kHz] ▶ drive (ADAA tanh) ▶ core: Ladder · SVF · Clean ▶ type  │""",
"""    └▶ highs ▶ [2× up if fs < 80 kHz] ▶ drive (ADAA tanh) ▶ core: Ladder · SVF · Clean ▶ type  │""")
rep("""  oversampled golem-fx pedal. The dry path goes through the oversampler's `identity` so `mix` does not
  comb. The Clean voice never oversamples, so its dry path is direct.""",
"""  oversampled golem-fx pedal (measured on the coded design [P]: 0.074 ms at 1 kHz, 0.13 ms at 15 kHz, at
  48 kHz; flat within 0.001 dB to 22 kHz). Everything that is not the core (the dry share (1 − mix) of the
  highs, plus the `bass_keep` lows) is summed and goes through one `identity` of the same oversampler, so
  neither `mix` nor `bass_keep` combs. **All three voices run at the internal rate** (review): Clean is
  `vcf` called at f_i, so the dry path never changes with `voice` and a voice crossfade stays coherent.
  With `bass_keep` 0 the split is skipped (highs = the input).""")
# --- 2.2
rep("""Both are TPT (zero-delay feedback) structures prewarped at the cutoff (g = tan(π fc / f_i), computed per
internal sample with `svf::tan_fast`, < 10⁻⁵ to 0.45 f_i). Each tanh is linearised by its **secant gain**
T(v) = tanh(v) / v (T(0) = 1) at the previous sample's value. The resulting linear system is solved exactly
for that sample. Everything is f64 state, f32 audio (gfx-dsp numerics policy). tanh is a rational
approximation (max error < 10⁻⁴, odd and monotonic, exactly bounded by 1).""",
"""Both are TPT (zero-delay feedback) structures prewarped at the cutoff (g = tan(π fc / f_i), computed per
internal sample with `svf::tan_fast`, < 10⁻⁵ to 0.45 f_i). Each tanh is linearised by its **secant gain**
T(v) = tanh(v) / v (T(0) = 1), and the resulting linear system is solved exactly. Everything is f64 state,
f32 audio (gfx-dsp numerics policy). tanh is a rational approximation (max error < 10⁻⁴, odd and monotonic,
exactly bounded by 1).

**The solve: a predictor and one corrector pass, no iteration** (review; the draft had the predictor
only). Per internal sample: (1) solve with the gains G kept from the previous sample; (2) compute the gains
G′ = T(·) at the values that solve gave; (3) solve again with G′: these are the sample's outputs; (4) update
the states from that second solve (s ← 2y − s); (5) keep G ← G′. That is two linear solves and one set of
tanh (5 for the Ladder, 1 for the SVF) per internal sample, a fixed cost, and no convergence test. Measured
[P]: the self-oscillation pitch is the converged reference's within 0.3 c from 220 Hz to 8 kHz at
f_i = 96 kHz, where the predictor alone is off by +8 c at 1 kHz, +26 c at 4 kHz and +47 c at 12 kHz (k 4.44);
against a converged solve at 384 kHz the harmonics are within 0.1 dB on the third, 0.4 dB on the fifth and
0.8 dB on the seventh (the predictor alone: up to 1.0 dB on the third).""")
rep("""a = T(s_in,prev), b = T(y_prev), and the TPT integrator gives
y = α·s_in + β, with α = g·a / (1 + g·b) and β = s / (1 + g·b). Then s ← 2y − s.
Chained over four stages this gives y₄ = A·u + B. The feedback is u = x − k·y₄, so
**u = (x − k·B) / (1 + k·A)**. Then the four stage outputs are computed and the states updated.
About 45 flops and 5 tanh per internal sample.""",
"""a = T(s_in), b = T(y) (the gains of the pass, see above), and the TPT integrator gives
y = α·s_in + β, with α = g·a / (1 + g·b) and β = s / (1 + g·b). Then s ← 2y − s.
Chained over four stages this gives y₄ = A·u + B. The feedback is u = x − k·y₄, so
**u = (x − k·B) / (1 + k·A)**. Then the four stage outputs are computed and the states updated.
About 90 flops (two solves) and 5 tanh per internal sample.""")
rep("""  | Notch | HP2 + LP2 | HP4 + LP4 |
  | Peak | u + BP2 · p | u + BP4 · p |

  The loop is always four stages: the resonance and the self-oscillation are the ladder's in every type.
  The band-pass gain is set to 0 dB at fc at k = 0. Peak's p = 1 makes the bell's height follow `reso`.
  The exact vectors are verified against their measured responses on the bench (§5).""",
"""  | Notch | (1, −2, 2, 0, 0) | (1, −4, 8, −8, 4) |
  | Peak | x + p · BP2 | x + p · BP4 |

  The loop is always four stages: the resonance and the self-oscillation are the ladder's in every type.
  With H = 1 / (1 + s) per stage: HP = (1 − H)ⁿ, BP2 = 2H(1 − H), BP4 = 4H²(1 − H)² (both 0 dB at fc at
  k = 0), Notch2 = (1 − H)² + H² and **Notch4 = Notch2²** (review: the draft's HP4 + LP4 = (s⁴ + 1) / (1 + s)⁴
  has no zero at fc: it is −6 dB there, not a notch). **Peak** is taken on the core's
  input x (after the drive), not on u, so its skirts are 0 dB at DC and at the top; p = k / 4, which makes
  the bell 1 / (1 − reso / 90 %) high at fc: flat at 0 %, +7 dB at 50 %, and the same law as the SVF's Peak.
  The exact vectors are verified against their measured responses on the bench (§9).""")
rep("""- **Passband compensation**: the ladder's LP loses (1 + k) at DC. The output is multiplied by (1 + k)^0.5
  (+3.6 dB at 100 %): half the loss in dB, so resonance thins the bass a little, as on the hardware [I].
  This is voiced by ear and then frozen.""",
"""- **Passband compensation**: the ladder's LP loses (1 + k) at DC. The **Low-pass and Notch** outputs are
  multiplied by (1 + k)^0.5 (+7.4 dB at 100 %): half the loss in dB, so resonance thins the bass a little, as
  on the hardware [I]. High-pass, Band-pass and Peak are not compensated (they lose nothing in their
  passband). This is voiced by ear and then frozen.
- **Self-oscillation trim** (review): above the threshold the Band-pass output and Peak's band-pass term are
  multiplied by 1 / (1 + 1.7·(k − 4)) (−4.9 dB at 100 %), a start value fitted on the bench. Without it they
  self-oscillate at −4 and −3 dBFS where the Low-pass does at −9 (the taps at fc: |u| = 4·|y₄|) [P, from the
  tap gains and the measured y₄ = 0.156]. High-pass self-oscillates at −16 dBFS. **Notch does not sing**: its
  zero sits on the oscillation, only the harmonics pass. That is stated in `type`'s help.""")
rep("""**SVF** (non-linear 2-pole state-variable filter, OTA / SEM-like). It is Zavalishin's TPT SVF
(hp = (x − (2R + g)·s₁ − s₂) / (1 + 2R·g + g²), bp = g·hp + s₁, lp = g·bp + s₂), with a saturator in the
band-pass integrator. The bp state enters the damping and feedback terms through tanh. That term is
secant-linearised like the ladder's, so the solve stays one division. Types:

- Low-pass = lp, High-pass = hp, Band-pass = 2R·bp (unity at fc), Notch = x − 2R·bp, Peak = lp − hp.
- **4 poles** is a linear TPT SVF at Q 0.707 in front of the non-linear one that carries the resonance, so
  there is one resonance (gfx-dsp `vcf`'s structure).
- **Resonance law**: R = 1 − reso / 90 % (R = −0.11 at 100 %). Self-oscillation starts at 90 %, bounded
  by the band-pass saturator.""",
"""**SVF** (non-linear 2-pole state-variable filter, OTA / SEM-like). It is Zavalishin's TPT SVF
(hp = (x − (2R + g)·s₁ − s₂) / (1 + 2R·g + g²), bp = g·hp + s₁, lp = g·bp + s₂, s₁ ← g·hp + bp,
s₂ ← g·bp + lp) whose **damping saturates with the band-pass level** (review: the draft did not say which
equation, and had no prototype). The damping term 2R·bp becomes 2R·sat(bp) + 2·(bp − sat(bp)) with
sat(v) = tanh(β·v) / β: small signals see the law's R, large ones a damping of 1, so the filter is bounded
at any R. With the secant gain that is simply

  **R_eff = 1 − (reso / 90 %) · T(β·bp)**

used in place of R in the linear formulas above: the solve stays one division, twice (predictor with the
previous sample's T, corrector with T at the bp it gave). β sets the level of the self-oscillation
(lp = bp = hp ≈ 0.68 / β at 100 % [P]); start value β = 3.4, fitted on the bench so the loudest type sings
at −8 dBFS. The same term compresses the resonance as the level rises (at 85 %, β 3: +19 dB of peak for a
−60 dBFS sine at fc, +9 dB at −20 dBFS, +4 dB at −10 dBFS [P]), which is the OTA filter's behaviour; harmonic
colour comes from `drive`. Measured [P] at f_i 96 kHz, predictor + corrector: self-oscillation at 90 % exactly
(89 % decays, 91 % grows); pitch −0.2 c at 92 %, −1.8 c at 96 %, −4.7 c at 100 %, the same from 110 Hz to
4 kHz (−7.4 c at 8 kHz); bounded with the cutoff jumping ±4 octaves at 100 Hz, `reso` jumping 0 ↔ 100 %
every 5 ms and a +12 dBFS noise input (peak 8.6 on High-pass, no NaN). Types:

- Low-pass = lp, High-pass = hp, **Band-pass = 2·bp** (0 dB at fc at 0 %, then 1 / (1 − reso / 90 %): the
  resonance is heard, and the self-oscillation too; the draft's 2R·bp is silent at R = 0 and inverted
  below), **Notch = x − 2·max(R, 0)·bp** (it does not sing, like the Ladder's), Peak = lp − hp (flat at
  0 %, 1 / (1 − reso / 90 %) at fc).
- **4 poles** is a linear TPT SVF at Q 0.707 in front of the non-linear one that carries the resonance, so
  there is one resonance (gfx-dsp `vcf`'s structure). It applies to Low-pass, Band-pass and High-pass;
  **Notch and Peak are 2-pole in SVF and Clean whatever `poles`** (`poles`' help says so).
- **Resonance law**: R = 1 − reso / 90 % (R = −0.11 at 100 %). Self-oscillation starts at 90 %, bounded
  by the saturating damping.""")
rep("""**Clean** is gfx-dsp `vcf` unchanged: linear TPT SVF ×1 or ×2, Q = q_of(reso) (0.5 – 20, +26 dB, never
self-oscillates), and the drive is vcf's own ADAA tanh. Notch and Peak come from `svf`'s Notch and Bell
modes (Bell +12 dB · reso). Clean is 1×, the cheapest voice, and the transparent one for keys, drums and
mix-bus sweeps.""",
"""**Clean** is gfx-dsp `vcf` unchanged, called at the internal rate: linear TPT SVF ×1 or ×2,
Q = q_of(reso) (0.5 – 20, +26 dB, never self-oscillates), and the drive is vcf's own ADAA tanh (the same
stage as the other voices'). Its Band-pass is `vcf`'s, the resonant output (gain Q at the peak: −6 dB at
0 %, +26 dB at 100 %), not the 0 dB of the other two voices. `vcf` has three types: Notch and Peak are one
gfx-dsp `svf` in its Notch and Bell modes (Bell +12 dB · reso, Q = q_of(reso)) beside it, behind the same
drive; they are not part of the bit-identity check. Clean is the cheapest voice and the transparent one for
keys, drums and mix-bus sweeps.""")
# --- 2.3
rep("""`drive` 0 – 100 % maps to a pre-gain of 0 – +30 dB into the core, through an ADAA1 tanh (`adaa`), with
1 / √k_d gain compensation (vcf's law). At 0 % the ADAA stage is skipped.""",
"""`drive` 0 – 100 % maps to a pre-gain of 0 – **+24 dB** into the core (review: the draft's +30 dB; +24 dB
is gfx-autowah's range and what 2× oversampling carries, see the Review's aliasing table), through an ADAA1
tanh (`adaa`), with 1 / √k_d gain compensation (vcf's law), at the internal rate in every voice. At 0 % the
ADAA stage is skipped.""")
# --- 2.4
rep("""1. **Tuning table.** fc_core = fc · 2^(−c(k, fc / f_i) / 1200). c is measured on the bench as in §1.5 on a
   grid k ∈ {4.0 … 4.44} × 12 frequencies, per voice, and interpolated bilinearly. Below k = 4 it is 0.
   **Gate**: residual pitch error ≤ ±5 cents from 80 Hz to 5 kHz at reso 92 – 100 %.""",
"""1. **Tuning table.** fc_core = fc · 2^(−c(reso) / 1200). With the predictor + corrector solve the
   detuning does not depend on the cutoff (§1.5, §2.2), so c is **one column per voice**, eleven points from
   90 to 100 %, interpolated linearly, 0 at and below 90 %. Start values [P] (the coded core is measured
   again on the bench, with its rational tanh):

   | reso | 91 | 92 | 93 | 94 | 95 | 96 | 97 | 98 | 99 | 100 % |
   |---|---|---|---|---|---|---|---|---|---|---|
   | Ladder c (cents) | −4.7 | −9.2 | −13.5 | −17.6 | −21.5 | −25.3 | −28.9 | −32.4 | −35.7 | −38.9 |
   | SVF c (cents) | −0.1 | −0.2 | −0.5 | −0.9 | −1.3 | −1.8 | −2.4 | −3.1 | −3.9 | −4.7 |

   (SVF: 92, 96 and 100 % measured, the rest interpolated on their quadratic.) The table is the free
   oscillation's: an input near the cutoff pulls the oscillator, as on the hardware.
   **Gate**: residual pitch error ≤ ±5 cents from 80 Hz to 5 kHz at reso 92 – 100 %.""")
rep("""   after 150 ms under −60 dBFS) caps the loop gain just under the threshold while closed (k ≤ 3.9,
   R ≥ 0.02), ramped over 60 ms.""",
"""   after 150 ms under −60 dBFS) caps the loop gain under the threshold while closed (**k ≤ 3.5,
   R ≥ 0.06**, ramped over 60 ms; review: at the draft's k ≤ 3.9 the ring decays at 0.0063·2π·fc per
   second, 2.2 s for 60 dB at 80 Hz, against the bench's 1 s; at 3.5 it takes 0.4 s at 80 Hz).""")
rep("""4. **Level.** The tanh bounds the amplitude ([A]: y₄ ≈ 0.15 at 100 % before compensation, about −10 dBFS
   after). **Bench bound**: self-oscillation peak ≤ −6 dBFS with `drive` 0 and `level` 0 dB, in every type
   and voice.""",
"""4. **Level.** The tanh bounds the amplitude ([A]: y₄ ≈ 0.15 at 100 % before compensation, about −9 dBFS
   after, on Low-pass; the other types in §2.2). **Bench bound**: self-oscillation peak between −18 and
   −6 dBFS with `drive` 0 and `level` 0 dB, in Low-pass, Band-pass, High-pass and Peak of both voices (Notch
   does not sing).
   **How long it takes to sing** [P, from the poles]: the oscillation grows by e every 1 / (σ·2π·fc) seconds,
   σ = (k / 4)^¼ − 1 for the Ladder (0.011 at 94 %, 0.027 at 100 %) and reso / 90 % − 1 for the SVF (0.044,
   0.111). From a note at −30 dBFS to full level (about 5 e-folds): Ladder at 220 Hz 0.33 s at 94 %, 0.14 s
   at 100 %; SVF 0.08 s and 0.03 s. From silence in Free (the −120 dBFS seed, 11.5 e-folds): Ladder 0.77 s
   and 0.31 s at 220 Hz. Presets that sing sit at 94 % or more.""")
# --- 2.5
rep("""### 2.5 The clock and the step sequencer (new gfx-dsp module `stepseq`)""",
"""### 2.5 The clock (gfx-dsp `stepclock`, shared with gfx-killswitch and gfx-arp) and the step sequencer

The position, the swing and the playback order come from gfx-dsp **`stepclock`** (`StepClock`, `locate`,
`StepOrder`: the API is in gfx-arp's README §11; gfx-killswitch moves onto it first, byte-identical). What a
step *does* (glide, slides, contour, sample & hold, LFO phase) is this crate's own code: there is no
`stepseq` module.""")
rep("""  a `restart` edge.
- **Pick**: the same accumulator, restarted at step 1 by the pick detector. That is gfx-killswitch's
  detector (2nd-order 1.5 kHz high-pass, fast 0.2 / 5 ms and slow 150 ms envelopes, `sens` mapping kept,
  40 ms refractory), taken from gfx-dsp `onset::Pick`.""",
"""  a `restart` edge.
- **Pick**: the same accumulator, restarted at step 1 by the pick detector: gfx-dsp `onset::Pick`
  (gfx-swell's detector: 2 × 2nd-order 1.5 kHz high-pass, fast 0.2 / 5 ms envelope against its 150 ms
  average, slope test), set as gfx-arp sets it, with gfx-killswitch's `sens` mapping (rise 12 → 2 dB, floor
  −30 → −60 dBFS through `above_floor`) and 40 ms refractory. It is not gfx-killswitch's inline detector
  sample for sample (that one has no slope test and stays in its crate).""")
rep("""- Ping-pong: 0 … N−1, N−2 … 1 (period 2N − 2; N = 1 → 0).
- Random: a seeded xorshift picks among the N steps, never the same twice in a row when N > 1.""",
"""- Ping-pong: 0 … N−1, N−2 … 1 (period 2N − 2; N = 1 → 0).
- Random: a seeded xorshift picks among the N steps, never the same twice in a row when N ≥ 3.
- Pendulum (ends twice: 1 2 3 4 4 3 2 1) and Walk (±1 step, random): `stepclock`'s, as in gfx-arp.

These are `stepclock::StepOrder`'s six orders, in its order. The LFO source ignores `order`.""")
rep("""- `slide` bit = the step glides into its value over the **whole** step and does not retrigger the
  contour (the 303 slide [I]).""",
"""- `slide` bit = **the step slides into the next one played** (the bit sits on the outgoing step, as on the
  303 and as gfx-arp's `ties`): the next step glides to its value over its **whole** length and does not
  retrigger the contour. The last step's bit slides into the first.""")
rep("""  to q(depth_eff · s_i) over max(1 ms, `glide` · L_step), or over the whole step if the step slides.
  q is identity, or rounding to semitones with `quantize` Semitone. The **1 ms floor** keeps a step from
  clicking at full resonance while it still reads as a step. Glide 100 % = a drawn LFO (straight lines
  between the step values).""",
"""  to q(depth_eff · s_i) over max(1 ms, `slew` · L_step), or over the whole step if the previous step
  slides. q is identity, or rounding to semitones with `quantize` Semitone. The **1 ms floor** keeps a step
  from clicking at full resonance while it still reads as a step. `slew` 100 % = a drawn LFO (straight
  lines between the step values).""")
rep("""(`lfo_shape`): Sine · Triangle · Ramp Up · Ramp Down · Square (2 ms edges as gfx-tremolo's square), read
  from gfx-dsp `lfo` (its `value_at` made public as `lfo::shape_value(shape, phase)`, a change that does
  not touch behaviour). Peak to peak 4 octaves at depth 100 %.""",
"""(`lfo_shape`): Sine · Triangle · Ramp Up · Ramp Down · Square (gfx-dsp `lfo`'s rounded square,
  tanh(12 sin) / tanh 12, then the 1 ms slew floor), read from gfx-dsp `lfo` (the stateless arms of its
  private `value_at` exposed as `lfo::shape_value(shape, phase)`, a change that does not touch behaviour;
  `Shape::Random` keeps its state and is not used here). Peak to peak 4 octaves at depth 100 %.""")
rep("""- **Random** (S&H): at each firing step a value r ∈ [−1, 1) is drawn into that step's slot of a 16-slot
  table (seeded). m = q(24 · depth_eff · r), glided as Sequence. Glide 100 % = smooth random.""",
"""- **Random** (S&H): at each firing step a value r ∈ [−1, 1) is drawn from a seeded gfx-dsp `lfo::Rng`
  (one per channel, same seed). m = q(24 · depth_eff · r), glided as Sequence (`slew`, slides).
  `slew` 100 % = smooth random.""")
rep("""**Contour** (per firing step, in Sequence, LFO, Random and Off): C(t) rises linearly over 1 ms to its
peak
P = 48 st · (`contour` + `accent_depth` · accent) / 100, then falls exponentially to 1 % of P at `decay`
(halved on accents). C is not quantized.""",
"""**Contour** (per firing step, in Sequence, LFO, Random and Off): C(t) rises linearly over 1 ms, from
where it is, to its peak
P = 48 st · `contour` / 100 + 24 st · `accent_depth` / 100 on an accented step (review: the draft's formula
gave the accent +4 octaves, its help +2; +2 it is), then falls exponentially to 1 % of P at `decay`
(halved on accents). C is not quantized.""")
rep("""of §2.1 and the tuning table of §2.4. A control block of 8 internal samples interpolates log₂ fc linearly;
g is computed per sample.""",
"""of §2.1 and the tuning table of §2.4. fc is computed once per control block of 8 internal samples (one
exp2) and interpolated linearly in Hz between blocks (83 µs at 96 kHz); g = `tan_fast` per sample.""")
rep("""**Stereo** (2 / 2 layout): the right channel reads position p + N · `stereo_phase` / 360° (Sequence,
Random: its own step index, contour and glide; LFO: phase + `stereo_phase` / 360°). At 0° L = R exactly.
A 1 / 1 lane ignores `stereo_phase`.""",
"""**Stereo** (2 / 2 layout): the right channel reads position p + N · `stereo_phase` / 360° through
`stepclock::locate` (Sequence, Random: its own step index, contour and glide; LFO: phase +
`stereo_phase` / 360°). It has its own `StepOrder` and S&H generator with the left's seeds, advanced at its
own boundaries, so in Random and Walk it plays what the left will play that much later. At 0° L = R
exactly. A 1 / 1 lane ignores `stereo_phase`.""")
rep("""**Gestures.** `hold`: the modulation freezes at its current value (a running glide finishes) while the
clock keeps running. On release it rejoins the clock, so it stays on the grid. `restart`: an off → on
edge restarts Engage / Pick at step 1. Beat with the transport playing ignores it (the grid wins).""",
"""**Gesture.** `hold`: the modulation freezes on the sounding step (a running glide finishes, the contour
decays and is not retriggered) while the clock keeps running. On release it rejoins the clock at the next
step boundary, so it stays on the grid (gfx-arp's `hold`, same meaning).
**`restart`** is gfx-killswitch's parameter, a plain bool and not a gesture, as there: an off → on edge
restarts Engage / Pick at step 1. Beat with the transport playing ignores it (the grid wins). golem maps it
to a footswitch as it does the killswitch's.""")
# --- 2.6
rep("""This is gfx-autowah's follower law, moved into gfx-dsp `envelope` as `RelativeWindow` (null-guarded:
gfx-autowah's renders byte-identical before and after) or copied if that null fails. The side chain is
high-passed at 100 Hz. Peak follower with `env_att` / `env_rel`. The position is E ∈ [0, 1] in a 30 dB
window that starts relative to the playing's long-term level and moves with `env_sens` (autowah's
`position_of`). So it works at any input level.""",
"""This is gfx-autowah's follower law, moved into gfx-dsp `envelope` as `RelativeWindow` (null-guarded:
gfx-autowah's renders byte-identical before and after) or copied if that null fails. As coded in
gfx-autowah (`process_block`), which the move keeps operation for operation, in f32: the detector input is
the channel sample of largest magnitude; a 2nd-order high-pass at **120 Hz** (Q 0.707; the draft said
100 Hz); a peak follower env ← d + (env − d)·k with k the attack or release one-pole coefficient
(`env_att` / `env_rel`; the caller passes the coefficients, since gfx-autowah recomputes its release per
sample for its opto response); env_dB = 20 log₁₀ max(env, 10⁻⁶); a slow level slow_dB that follows env_dB
with a 1.5 s one-pole **only while env_dB > −70**, and starts at −40 dB on reset; the position
E = clamp((env_dB − (slow_dB + 4 − 8·sens)) / 30, 0, 1) with sens = `env_sens` / 100 (autowah's
`position_of`). So it works at any input level. Proposed API: `RelativeWindow::{prepare(sr), reset(),
next(x, k_att, k_rel) -> env_dB, slow_db(), position_of(level_db, slow_db, sens)}`.""")
# --- 2.7
rep("""`voice` crossfades 20 ms, running both cores for that time.""","""`voice` crossfades 20 ms, running both cores for that time (same rate, same dry path: §2.1).""")
rep("""- **Live step edits**: a changed `s<i>`, `pattern`, `accent` or `slide` applies from the next time that
  step fires.""","""- **Live step edits**: a changed `s<i>`, `pattern`, `accent`, `slide`, `steps` or `swing` is latched at the
  next step boundary (`stepclock`'s `Tick::boundary`, gfx-killswitch's rule) and applies from the next time
  that step fires.""")
# --- 2.8
rep("""| Ladder at 2× (5 tanh + 45 flops per internal sample, ×2) | ≈ 80 ns |
| Oversampler up + down | ≈ 40 ns |
| Modulation, clock, follower, tan_fast ×2 | ≈ 25 ns |
| **Total, mono, Ladder or SVF** | **≈ 0.15 µs** (stereo ≈ 0.3; ×2 during a 20 ms voice crossfade) |
| Clean (1×) | ≈ 0.05 µs |""",
"""| Ladder at 2× (5 tanh + two solves, 90 flops, per internal sample, ×2) | ≈ 120 ns |
| Oversampler up + down, and the dry's `identity` | ≈ 60 ns |
| Modulation, clock, follower, tan_fast ×2 | ≈ 25 ns |
| **Total, mono, Ladder** | **≈ 0.2 µs** (SVF ≈ 0.13; stereo ×2; ×2 during a 20 ms voice crossfade) |
| Clean (at the internal rate) | ≈ 0.1 µs |""")
rep("""rate. This lands in ai.json's "light" class (< 0.5 µs), to be measured.""","""rate. This lands in ai.json's "light" class (< 0.5 µs), to be measured. (Estimates: no code was timed.)""")
# --- 2.9
rep("""`lfo` (shapes; `shape_value` made public), `onset::Pick` (pick restart), `envelope` (peak follower),
  `exp_smooth`, `smooth`, `crossover` (LR4 `bass_keep`), `noise::White` (seed noise).""",
"""`lfo` (shapes; `shape_value` made public; `Rng`), `onset::Pick` (pick restart), `envelope` (peak follower),
  `exp_smooth`, `smooth`, `crossover` (LR4 `bass_keep`), `noise::White` (seed noise), and **`stepclock`**
  (gfx-arp's README §11; written by moving gfx-killswitch onto it).""")
rep("""- **New `nlfilter`**: `Ladder` (secant ZDF, the tap-mix table, its tuning table) and `NlSvf` (saturating
  band-pass integrator, 2 / 4 poles).""","""- **New `nlfilter`**: `Ladder` (secant ZDF with one corrector pass, the tap-mix table, its tuning column)
  and `NlSvf` (saturating damping, 2 / 4 poles, its tuning column).""")
rep("""- **New `stepseq`**: position from transport / free / pick, swing, order, firing / accent / slide bits,
  glide, contour, the S&H table. It is written to serve the **arpeggiator** and the "séquenceur de hauteur"
  being designed in parallel (to coordinate at coding time). gfx-killswitch keeps its own clock until a
  null-guarded move.""",
"""- **No `stepseq`** (review): the clock and the order are gfx-dsp `stepclock`, one module for
  gfx-killswitch, gfx-arp and this pedal. The firing / accent / slide bits, the glide, the contour and the
  sample & hold are this crate's.""")
# --- 2.10
rep("""1. **The non-linear cores** (secant ZDF) must match a reference. The reference is an offline Newton solve
   (to 10⁻¹² per sample) of the same ODEs at 8× oversampling. For both voices, at drive 0 / 50 / 100 %,
   reso 0 / 50 / 85 %, a 220 Hz and a 1.2 kHz sine, harmonics 2 – 7 must land within 1 dB, and
   self-oscillation pitch within 3 cents at 92 / 100 %. **Fallback**: one Newton step from the secant
   estimate, per sample (≈ +60 % core CPU).""",
"""1. **The non-linear cores** (secant ZDF, predictor + one corrector) must match a reference. The reference
   is an offline converged solve (to 10⁻¹² per sample) of the same equations at 8× the internal rate. For
   both voices, at drive 0 / 50 / 100 %, reso 0 / 50 / 85 %, a 220 Hz and a 1.2 kHz sine at −6 and 0 dBFS,
   cutoff at 1× and 2× the sine: harmonics 2 – 7 that stand above −100 dBFS within 1 dB, and the
   **untabled** self-oscillation pitch within 3 cents of the reference's from 80 Hz to 5 kHz at 92 / 100 %
   ([P] Ladder: harmonics within 0.8 dB, pitch within 0.5 c). **Fallback**: a second corrector pass.""")
rep("""2. **Aliasing** with the real half-band at 2×: ≤ −70 dBc for the §1.5 cases at 44.1 / 48 kHz
   ([A]: −90 … −106 with an ideal decimator). Fallback: `OversamplerN` at 4× for Ladder at 44.1 / 48
   (≈ 0.3 µs).""",
"""2. **Aliasing** with the real half-band at 2×, worst component below 20 kHz that is not a harmonic, for a
   sine at −6 dBFS, at 44.1 and 48 kHz, Ladder and SVF, every type: **≤ −70 dBc for a 1,235 Hz sine at
   `drive` 100 %** (the contract's 1.2 kHz bar; not 1,200 Hz, whose aliases fall on its own harmonics at
   48 kHz and read −117 dBc at any setting) and for the §1.5 cases at `drive` 0; **≤ −65 dBc for a 2.5 kHz
   sine at `drive` 100 %** ([P] at +24 dB: ≤ −105 dBc, and −70 … −74 dBc). Fallback: `OversamplerN` at 4× at 44.1 / 48 kHz
   ([P] ≤ −87 dBc at 2.5 kHz even at +30 dB; ≈ +0.15 µs).""")
rep("""3. **Tuning table**: ±5 cents from 80 Hz to 5 kHz, reso 92 – 100 %, both voices, every rate.""",
"""3. **Tuning table**: ±5 cents from 80 Hz to 5 kHz, reso 92 – 100 %, both voices, every rate; and the
   untabled detuning the same within 2 cents from 80 Hz to 5 kHz (it must not depend on the cutoff: that is
   what lets the table be one column).""")
rep("""   100 % (Gated), steps alternating 0 / +36 st. The HF burst at each edge must stay within the bound
   gfx-killswitch uses for its edges. If it fails, the floor goes from 1 ms to 2 ms.""",
"""   100 % (Gated), `slew` 0, steps alternating 0 / +36 st from 400 Hz, Low-pass, on a 110 Hz sawtooth. gfx-killswitch has
   no edge bound of its own; the measure is gfx-bench's `param_steps` one (a 4th-order high-pass at 10 kHz;
   the peak in the 5 ms after each edge, minus the steady peak of the same pattern with `slew` 50 %, re the
   output peak): **≤ −50 dB**, gfx-bench's click bound. [P]: with the 1 ms floor the 9 – 20 kHz energy of
   that render is −69 dB re the total at 89 % (−48 dB with no floor, −71 dB at 2 ms, −74 dB at 5 ms). If it
   fails, the floor goes from 1 ms to 2 ms.""")
rep("""**Order of work.** First the `nlfilter` cores with rows 1 – 3 and 5 green in gfx-dsp tests and gfx-bench,
and the resonance laws and passband compensation frozen by ear. Then `stepseq` and the plugin, then row 4.
Presets come only after that.""",
"""**Order of work.** First the `nlfilter` cores with rows 1 – 3 and 5 green in gfx-dsp tests and gfx-bench,
and the resonance laws, passband compensation, β and the trims frozen by ear. `stepclock` arrives with
gfx-killswitch's byte-identical move (gfx-arp's gate G2), whichever pedal is coded first. Then the plugin,
then row 4. Presets come only after that.""")
open(p,'w').write(s)
print('ok')
