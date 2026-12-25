# gfx-seqfilter

> **Status: CODED v0.1.0, 2026-12-25** (Claude Opus 5.5), from the design below (designed and reviewed 2026-12-25:
> Claude Opus 5.5, Claude Fable 5.2, the Review at the end, whose decisions are applied). Displayed **"GoleM FX Seq
> Filter"**, new golem block **`seq-filter`** (category `filter`, proposed in §5.1), VST3 class id `GoleMFxSeqFilt01`.
> Measured on the Rust code (details in **As coded**):
> - **Row 1** pass: harmonics 2 – 7 within 0.99 dB (Ladder) / 0.78 dB (SVF) of the converged solve at 8 f_i; untabled
>   self-oscillation pitch within 0.84 c (Ladder) / 1.22 c (SVF) of it, 80 Hz – 5 kHz.
> - **Row 2** failed at 2× (2.5 kHz at `drive` 100 %: −50.2 dBc worst at 44.1 kHz), so the **named fallback ships: 4×
>   at 44.1 / 48 kHz** (worst −91.2 dBc there; 2× at 88.2 / 96 kHz, 1× from 176.4 kHz).
> - **Row 3** pass: untabled detuning one column (spread ≤ 0.99 c Ladder, 1.42 c SVF), tabled ≤ ±0.96 c / ±1.34 c.
> - **Row 5** pass: the SVF peaks at +1.2 dBFS under ±4 oct at 100 Hz, reso 100 %, drive 100 %; −240 dBFS 1 s after.
> - **Row 4** pass with the 1 ms glide floor: worst step-edge burst −55.3 dB (bound −50).
> - gfx-autowah moved onto `envelope::RelativeWindow` renders **bit-identically**; gfx-bench `check` 32 / 32 at
>   44.1 – 192 kHz; presets −0.2 … +0.2 dB re bypass. **CPU over the design's budget** (≈ 1.1 – 1.5 µs / sample mono
>   at 48 kHz, Ladder, measured on a loaded machine): the 4× fallback and a slower ladder core than estimated.
>
> The design's original status: DESIGN, reviewed (2026-12-25). The prototype quoted in §1.5 [A] is in `proto/`
> (`ladder.py`, `p2.py`, `p3.py`). Two results decided the design, as corrected by the review [P]: the **drive stage
> and the ladder need oversampling at 44.1 / 48 kHz** (2× designed, 4× coded after row 2), the drive stage setting the
> limit, hence `drive` ≤ +24 dB; and the ladder's **self-oscillation goes flat by 5 – 39 cents** as resonance rises
> from 91 to 100 %, at every cutoff, so a tuning table over the resonance is needed before the filter can "sing" a
> sequence in tune. The cores are solved without iteration, by **a predictor and one corrector pass** (§2.2).

golem's **sequenced synth filter**: a resonant synth filter that moves in time with the song. Its cutoff
follows a 16-step sequence, a tempo-synced LFO or a sample-and-hold random source. A per-step contour
envelope with accents and slides gives the acid / step-filter sound, and the envelope follower blends the
playing into it. It is for guitar first, and also bass, keys, drums and, as a robot effect, voice. The
sound: the TB-303 line, the MuRF's animated pulses, the S&H "computer" burble of the 70s filter pedals,
the filter-house sweep and the dubstep wobble. Each runs on a non-linear ladder or a non-linear
state-variable filter that self-oscillates musically. The 303, MuRF and the rest are sound references
only: none of these names appears in a displayed name, a parameter or a preset name.

**How it differs from its neighbours** (read, not duplicated):

| Pedal | What it is | What this pedal adds |
|---|---|---|
| gfx-autowah | **Envelope** filter: a dB-window follower sweeps a linear TPT SVF between `low` and `high`. It has LFO / S&H as secondary sources (1 Hz, ±range), Q ≤ 20 and no self-oscillation | Here the **clock is the primary source**: 16 programmable steps, a per-step contour with accent and slide, order, swing and pick restart. There are two **non-linear** voices that self-oscillate (Ladder, SVF), plus notch and peak types and stereo offset. The envelope follower is a *blend* on top (§2.6), with autowah's own law reused |
| gfx-killswitch | Step patterns of **amplitude** (gate) | The same bitmask conventions (`pattern`, `accent`, `steps`, `swing`, `trigger`, `sens`, `restart`) and the same clock (gfx-dsp `stepclock`), applied to the **cutoff**. The two pair well: gate in front of the filter, or filter in front of the gate |
| gfx-wah | Pedal-position wah models | Nothing to share but `svf`. `source` Off with EXP on `cutoff` gives a *synth-filter* wah, not an inductor wah |
| gfx-tremolo, gfx-phaser | LFO + sync on gain / allpasses | This pedal reuses their sync and stereo-phase conventions (`sync`, `stereo_phase`) |
| gfx-polysynth | Its filter is gfx-dsp `vcf` (linear SVF), on a synthesized voice | `vcf` is this pedal's **Clean** voice for its three types, bit-identical at the internal rate. The Ladder and non-linear SVF are new in gfx-dsp; polysynth may adopt them later |

## 1. Survey of the field

Survey of 2026-12-25. **[V]** read in a source (cited) · **[M]** manufacturer's page or manual ·
**[F]** review or forum · **[A]** computed here (prototype) · **[I]** inference · **[U]** remembered, not
re-read today (to verify before it is quoted elsewhere).

### 1.1 Hardware: step, S&H and LFO filters for guitar

| Reference | What it does | What players say | What we take |
|---|---|---|---|
| **Moog MF-105 MuRF** (2004) [V: SoS review, P. Nagle 2005] | **Eight fixed band-passes** (200 Hz, 300, 450, 675, 1 k, 1.5 k, 2.2 k, 3.4 kHz), each with its own AD envelope. 24 fixed patterns in two banks (2 static). One **Envelope** knob morphs every blip from instant-attack to inverted. Rate, tap tempo (it runs at double the tapped rate), Mix, Drive. Stereo: odd bands left, even right | "Filter animation offers many rhythmic possibilities", "lush, warm, classy". Cons: **fixed patterns and frequencies**, no access to resonance [F, SoS] | The per-step **contour** envelope (attack / decay per pulse) is what animates a pattern. Programmable patterns are the gap. Stereo by offset |
| **Moog MF-105M MIDI MuRF** [V: Moog addendum via zZounds; PG 2009] | Patterns editable over MIDI (22 user patterns, two banks: Bass, Mids) | Editing needed an editor app | Patterns must be **editable in golem's Designer**, not just picked (§5.2) |
| **ZVEX Seek-Wah / Seek-Wah II** [F: retailer and review listings; TapeOp review] | An inductor wah stepped by an **analog sequencer**: 4 / 6 / 8 steps, one knob per step, a speed knob | "6 steps for ¾ and 6/8, 8 for 4/4" [F, gear-vault] | A **step count** below 16 (`steps` 1 – 16). Per-step value knobs map to 16 step parameters |
| **Line 6 FM4 / M-series / Helix "Seeker"** [V: FM4 manual] | Inspired by the Seek-Wah: 2 – 9 steps of a band-pass | It is a classic modeler patch. A third-party recreation calls it "a monophonic sequenced eight-step band-pass" [F, patchstorage] | The **band-pass step filter** is the mainstream guitar sound, so it gets a preset (`step-funk-eighths`) |
| **Maestro FSH-1 Filter / Sample & Hold** (Tom Oberheim, mid-70s) [F: dealer listings, Catalinbread blog] | One switch: envelope filter **or** sample & hold, with an S/H speed knob. The same board was sold as the Oberheim VCF | Rare and costly. Clones: Xotic Robotalk (original and RI: "random arpeggiator"), Red Witch Euphemia (2024, 59 units: Velocity, Frequency, Mix), said to chase Zappa and Santana tones [F: MusicRadar, Guitar World] | **S&H random** is a first-class source, not a bonus. Glide turns it into smooth random |
| **Obi-Wah** (FM4, Oberheim VCF S&H model) [V: FM4 manual] | "Sample and Hold filters … randomly emphasizing certain frequencies" | — | Same as above |
| **Moog MF-101 Lowpass** [V: manual, cited by gfx-autowah] | Drive, cutoff, resonance **to self-oscillation**, 2 / 4 poles, envelope amount, mix | Resonance and drive are the sound | Ladder voice, `drive` before the filter, 2 / 4 poles, self-oscillation |
| Boss SG-1, EHX Talking Machine, Stereo Electric Mistress | Considered and **excluded**: swell, vowel / formant, flanger. Not step filters | — | — |

### 1.2 Plugins

| Reference | What it does | What we take |
|---|---|---|
| **Soundtoys FilterFreak** [V: manual v5] | LP / HP / BP / **band-reject**, **2 – 8 poles**. LFO, envelope, ADSR and a **Rhythm** mode with a pattern editor and library, groove (swing). Seven analog saturation styles; "4 poles for a more Moog-like ladder" [F] | Notch type, swing, the rhythm-pattern library as **presets** |
| **Sugar Bytes WOW2** [V: manual PDF, MusicRadar, zZounds] | 21 filter types, each with a **vowel** mode. Sources: envelope follower, LFO, **16-step sequencer** with smoothing and playback styles, "Wobble" | **16 steps + smoothing** (`slew`), playback order (`order`). We leave vowels out: gfx-autowah Vowel and the talk-box pedal designed in parallel own them |
| **FabFilter Volcano 3** [V: FabFilter help, MusicRadar 2021] | Up to 4 filters, 11 styles. A **16-step XLFO** that doubles as a sequencer, with "Snap" (arpeggiator) | 16 steps, with values that can snap to **semitones** (`quantize`) |
| **Cableguys FilterShaper / ShaperBox** [V: ShaperBox 2 manual, MusicRadar] | Drawn LFO on the cutoff, envelope follower, 3 bands, **stereo offset**. FilterShaper 2 has 10 modes (LP / HP / BP / notch / peak) | A drawn curve = Sequence + `slew` 100 % (the steps join with ramps). `stereo_phase`, Peak type |
| Xfer LFO Tool, Sherman Filterbank 2 [U] | LFO Tool: drawn LFO graphs on cutoff and volume. Filterbank: two filters, extreme drive, envelope / LFO | Nothing new beyond the above |
| Ableton Auto Filter, Kilohearts Filter [U] | LFO + envelope filter, utility class | The floor to beat |

### 1.3 Literature (filter cores)

| Source | Fact | What we take |
|---|---|---|
| Huovilainen, *Non-linear digital implementation of the Moog ladder filter*, DAFx-04 [V: abstract and index; the PDF did not answer on the survey day] | Four one-pole stages with **tanh at every stage input**, solved by Euler, shown to be a cascade of first-order IIRs with embedded non-linearities. The structure is modified to improve tuning. That it needs 2× oversampling is [U] | The reference non-linear model: dy_i/dt = ω (tanh(y_{i−1}) − tanh(y_i)), stage 1 input tanh(x − k·y₄) |
| Levien, *Moog ladder notes*, 2013 [V: levien.com/ladder.pdf] | Writes Huovilainen's ODEs explicitly. His solver "is not dependent on oversampling in order to get correct tuning", but "non-linearities can introduce aliasing. Oversampling is likely" needed | Tuning comes from the solver (prewarped TPT here); aliasing comes from the non-linearity → measured in §1.5 |
| Zavalishin, *The Art of VA Filter Design* rev. 2.1.0, NI 2018 [V: table of contents] | §3.9 zero-delay feedback, §5 ladder, **§5.5 multimode ladder**, §6.4 non-linear ZDF equation, saturating SVF in ch. 6 | TPT (ZDF) integrators for both voices, the multimode ladder's tap mixes, the non-linear SVF |
| "Cheap non-linear zero-delay filters", KVR forum (mystran, 2012) [U] | Each tanh is replaced by its secant gain tanh(v) / v taken at the previous sample. The filter is then linear for that sample and solved exactly: no Newton, stable | The solver for both non-linear voices (§2.2), with one corrector pass added by the review. It is checked against a converged reference on the bench (§9) |
| A DAFx-26 paper comparing digital ladders [V: search summary only] | Huovilainen's model is a "canonical reference"; self-oscillation and drive-dependent cutoff are "central to the ladder's musical identity" | Self-oscillation is a feature, handled on purpose (§2.4) |

### 1.4 What players love and hate (synthesis) [I from §1.1 – 1.2]

- **Love**: rhythm locked to the song; resonance that bites and, at the top, *sings*; accents and slides (the 303); random that still grooves; stereo movement.
- **Hate**: fixed patterns (MuRF); a resonance that whistles in the silences; steps that click at high resonance; patterns that drift off the bar; a filter that changes the level too much; no way to edit a pattern on a pedal.

### 1.5 What the prototype shows [A]

`sf-proto/ladder.py` is the Ladder of §2.2 at full f64 precision (secant-linearised tanh per stage, exact
linear ZDF solve, no tuning correction), started by a 10⁻³ impulse.

1. **Oscillation threshold is exactly k = 4** (fc 1 kHz, 96 kHz): k 3.98 decays (2.7·10⁻⁷ after 0.5 s),
   4.02 grows. That is the linear theory. The prewarped TPT keeps it at every rate.
2. **Self-oscillation pitch goes flat with resonance** because of the tanh. The table below is the draft's
   single lagged pass at 96 kHz. **Corrected by the review [P]**: its dependence on the cutoff is the
   solver's one-sample lag, not the ladder (it depends on fc / f_i: 1 kHz reads −30.6 c at 96 kHz, −34.5 c at
   192 kHz, −29.9 c at 88.2 kHz, and +11.5 c at 12 kHz / 96 kHz). The converged reference is flat by the same
   amount at every cutoff: −9.8 c at k 4.1, −19.6 c at k 4.2, −38.6 c at k 4.44; with one corrector pass the
   solver matches it within 0.3 c to 8 kHz (§2.2, Review).

   | k | 110 Hz | 220 Hz | 1 kHz | 4 kHz | amplitude (y₄, tanh units) |
   |---|---|---|---|---|---|
   | 4.05 | — (not settled in 3 s) | +0.7 c | −3.3 c | −1.8 c | 0.05 |
   | 4.10 | +4.9 c | −9.8 c | −8.2 c | −3.5 c | 0.08 |
   | 4.20 | −19 c | −18.7 c | −15.6 c | −6.5 c | 0.11 |
   | 4.30 | −27 c | −26.7 c | −22.3 c | −9.1 c | 0.13 |
   | 4.44 | −38 c | −36.8 c | −30.6 c | −12.1 c | 0.15 |

   → a **tuning table** c(k) is applied to the cutoff (§2.4). Without it a sequence quantized to
   semitones would play up to 39 cents flat.
3. **The self-oscillation amplitude is small and bounded**: y₄ ≈ 0.05 – 0.15 (−26 … −16 dBFS before the
   output gain). The tanh bounds it, with no limiter. That is a natural level next to a guitar DI.
4. **Aliasing, 2.5 kHz sine, k 3.8, at 48 kHz.** Worst non-harmonic component re the fundamental, 1×
   against 2× with an ideal decimator:

   | Type, fc | drive ×1 (0 dB) | drive ×4 (+12 dB) |
   |---|---|---|
   | LP4, 15 kHz | −116 / −103 | −95 / −106 |
   | LP4, 3 kHz | −111 / −96 | **−44** / −98 |
   | HP4, 1 kHz | −116 / −90 | **−62** / −99 |
   | BP2, 2 kHz | −109 / −95 | **−56** / −98 |

   → 1× fails as soon as the core saturates; 2× passes with a margin over the −70 dBc target (the
   contract's circuit-simulation bar, used here as the target). **2× at 44.1 / 48 kHz, 1× from 88.2 kHz.**
   **Review [P]**: "drive ×4" here is a +12 dBFS sine fed straight into the core, not the `drive` stage of
   §2.3, which the prototype left out. Through gfx-dsp's real half-band the same cases give −98 … −117 dBc at
   48 kHz and −87 dBc at 44.1 kHz. The `drive` stage is the limit: see the Review's table, and §2.3.

## 2. Algorithm

### 2.1 Signal flow (per channel; 1 / 1 first, 2 / 2 second)

```
in ─┬─────────────────────────────────────────────────────────────── dry ──────────────────────┐
    ├▶ bass_keep LR4 split ─ lows (dry, mono) ─────────────────────────────────────────────────┤
    │                                                                                          │
    └▶ highs ▶ [2× up if fs < 80 kHz] ▶ drive (ADAA tanh) ▶ core: Ladder · SVF · Clean ▶ type  │
               tap mix ▶ voice gain comp ▶ [2× down] ▶ ×mix ─────────────────────────────── + ─┴▶ ×level ▶ out
                                         ▲                                     (dry ×(1−mix) through the
       clock (host position / free / pick) ─▶ modulation: step seq · LFO · random                     oversampler's
       envelope follower (side chain) ──────▶ + contour + env  ─▶ log₂ fc per internal sample      identity path)
```

- **Zero reported latency.** The oversampler is gfx-dsp `Oversampler2x` (minimum-phase polyphase IIR
  half-band). Its few samples of group delay are a phase response, not a reported latency, as in every
  oversampled golem-fx pedal (measured on the coded design [P]: 0.074 ms at 1 kHz, 0.13 ms at 15 kHz, at
  48 kHz; flat within 0.001 dB to 22 kHz). Everything that is not the core (the dry share (1 − mix) of the
  highs, plus the `bass_keep` lows) is summed and goes through one `identity` of the same oversampler, so
  neither `mix` nor `bass_keep` combs. **All three voices run at the internal rate** (review): Clean is
  `vcf` called at f_i, so the dry path never changes with `voice` and a voice crossfade stays coherent.
  With `bass_keep` 0 the split is skipped (highs = the input).
- **Internal rate** f_i = 2 · fs below 80 kHz, fs at 88.2 kHz and above. Every time constant is in ms or in
  steps, so behaviour is the same at 44.1 – 192 kHz. The cutoff is clamped to [20 Hz, min(18 kHz, 0.45 f_i)].
- **Determinism** (contract): the clock, random order, S&H table and the seed noise (§2.4) start from fixed
  seeds on `reset`. Two renders null.

### 2.2 The two non-linear cores (new gfx-dsp module `nlfilter`)

Both are TPT (zero-delay feedback) structures prewarped at the cutoff (g = tan(π fc / f_i), computed per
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
0.8 dB on the seventh (the predictor alone: up to 1.0 dB on the third).

**Ladder** (4-pole transistor ladder, Huovilainen's ODEs). For stage i with input s_in and output y:
a = T(s_in), b = T(y) (the gains of the pass, see above), and the TPT integrator gives
y = α·s_in + β, with α = g·a / (1 + g·b) and β = s / (1 + g·b). Then s ← 2y − s.
Chained over four stages this gives y₄ = A·u + B. The feedback is u = x − k·y₄, so
**u = (x − k·B) / (1 + k·A)**. Then the four stage outputs are computed and the states updated.
About 90 flops (two solves) and 5 tanh per internal sample.

- **Multimode by tap mixing** (Zavalishin §5.5, Oberheim Xpander practice [I]): the output is
  Σ c_j·y_j over (u, y₁, y₂, y₃, y₄):

  | type | 2 poles | 4 poles |
  |---|---|---|
  | Low-pass | (0, 0, 1, 0, 0) | (0, 0, 0, 0, 1) |
  | High-pass | (1, −2, 1, 0, 0) | (1, −4, 6, −4, 1) |
  | Band-pass | (0, 2, −2, 0, 0) | (0, 0, 4, −8, 4) |
  | Notch | (1, −2, 2, 0, 0) | (1, −4, 8, −8, 4) |
  | Peak | x + p · BP2 | x + p · BP4 |

  The loop is always four stages: the resonance and the self-oscillation are the ladder's in every type.
  With H = 1 / (1 + s) per stage: HP = (1 − H)ⁿ, BP2 = 2H(1 − H), BP4 = 4H²(1 − H)² (both 0 dB at fc at
  k = 0), Notch2 = (1 − H)² + H² and **Notch4 = Notch2²** (review: the draft's HP4 + LP4 = (s⁴ + 1) / (1 + s)⁴
  has no zero at fc: it is −6 dB there, not a notch). **Peak** is taken on the core's
  input x (after the drive), not on u, so its skirts are 0 dB at DC and at the top; p = k / 4, which makes
  the bell 1 / (1 − reso / 90 %) high at fc: flat at 0 %, +7 dB at 50 %, and the same law as the SVF's Peak.
  The exact vectors are verified against their measured responses on the bench (§9).
- **Resonance law**: k = 4 · reso / 90 % (k = 4.44 at 100 %). Self-oscillation starts at **90 %** in both
  voices. The parameter is linear 0 – 100 %; the law is frozen on the bench before any preset is levelled.
- **Passband compensation**: the ladder's LP loses (1 + k) at DC. The **Low-pass and Notch** outputs are
  multiplied by (1 + k)^0.5 (+7.4 dB at 100 %): half the loss in dB, so resonance thins the bass a little, as
  on the hardware [I]. High-pass, Band-pass and Peak are not compensated (they lose nothing in their
  passband). This is voiced by ear and then frozen.
- **Self-oscillation trim** (review): above the threshold the Band-pass output and Peak's band-pass term are
  multiplied by 1 / (1 + 1.7·(k − 4)) (−4.9 dB at 100 %), a start value fitted on the bench. Without it they
  self-oscillate at −4 and −3 dBFS where the Low-pass does at −9 (the taps at fc: |u| = 4·|y₄|) [P, from the
  tap gains and the measured y₄ = 0.156]. High-pass self-oscillates at −16 dBFS. **Notch does not sing**: its
  zero sits on the oscillation, only the harmonics pass. That is stated in `type`'s help.

**SVF** (non-linear 2-pole state-variable filter, OTA / SEM-like). It is Zavalishin's TPT SVF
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
  by the saturating damping.

**Clean** is gfx-dsp `vcf` unchanged, called at the internal rate: linear TPT SVF ×1 or ×2,
Q = q_of(reso) (0.5 – 20, +26 dB, never self-oscillates), and the drive is vcf's own ADAA tanh (the same
stage as the other voices'). Its Band-pass is `vcf`'s, the resonant output (gain Q at the peak: −6 dB at
0 %, +26 dB at 100 %), not the 0 dB of the other two voices. `vcf` has three types: Notch and Peak are one
gfx-dsp `svf` in its Notch and Bell modes (Bell +12 dB · reso, Q = q_of(reso)) beside it, behind the same
drive; they are not part of the bit-identity check. Clean is the cheapest voice and the transparent one for
keys, drums and mix-bus sweeps.

### 2.3 Drive

`drive` 0 – 100 % maps to a pre-gain of 0 – **+24 dB** into the core (review: the draft's +30 dB; +24 dB
is gfx-autowah's range and what 2× oversampling carries, see the Review's aliasing table), through an ADAA1
tanh (`adaa`), with 1 / √k_d gain compensation (vcf's law), at the internal rate in every voice. At 0 % the
ADAA stage is skipped. The core's own tanh also colours
the sound: input is scaled 1 : 1 (0 dBFS = 1 tanh unit), so a guitar DI peaking at −6 dBFS already rounds a
little in the Ladder at high resonance. That is intended (the MF-101's character) [I].

### 2.4 Self-oscillation, handled musically

1. **Tuning table.** fc_core = fc · 2^(−c(reso) / 1200). With the predictor + corrector solve the
   detuning does not depend on the cutoff (§1.5, §2.2), so c is **one column per voice**, eleven points from
   90 to 100 %, interpolated linearly, 0 at and below 90 %. Start values [P] (the coded core is measured
   again on the bench, with its rational tanh):

   | reso | 91 | 92 | 93 | 94 | 95 | 96 | 97 | 98 | 99 | 100 % |
   |---|---|---|---|---|---|---|---|---|---|---|
   | Ladder c (cents) | −4.7 | −9.2 | −13.5 | −17.6 | −21.5 | −25.3 | −28.9 | −32.4 | −35.7 | −38.9 |
   | SVF c (cents) | −0.1 | −0.2 | −0.5 | −0.9 | −1.3 | −1.8 | −2.4 | −3.1 | −3.9 | −4.7 |

   (SVF: 92, 96 and 100 % measured, the rest interpolated on their quadratic.) The table is the free
   oscillation's: an input near the cutoff pulls the oscillator, as on the hardware.
   **Gate**: residual pitch error ≤ ±5 cents from 80 Hz to 5 kHz at reso 92 – 100 %.
2. **Start-up.** A digital silence cannot start an oscillator. A deterministic white noise at −120 dBFS
   (gfx-dsp `noise::White`, fixed seed) is added at the core's input in Ladder and SVF.
3. **`sing`: Gated (default) or Free.** Gated: an input gate (peak follower, opens at −55 dBFS, closes
   after 150 ms under −60 dBFS) caps the loop gain under the threshold while closed (**k ≤ 3.5,
   R ≥ 0.06**, ramped over 60 ms; review: at the draft's k ≤ 3.9 the ring decays at 0.0063·2π·fc per
   second, 2.2 s for 60 dB at 80 Hz, against the bench's 1 s; at 3.5 it takes 0.4 s at 80 Hz). The filter then rings and sings while you play, and its tail dies after
   the last note instead of whistling through the song's silences. Free keeps the oscillation running:
   drones, a "filter as oscillator" voice.
4. **Level.** The tanh bounds the amplitude ([A]: y₄ ≈ 0.15 at 100 % before compensation, about −9 dBFS
   after, on Low-pass; the other types in §2.2). **Bench bound**: self-oscillation peak between −18 and
   −6 dBFS with `drive` 0 and `level` 0 dB, in Low-pass, Band-pass, High-pass and Peak of both voices (Notch
   does not sing).
   **How long it takes to sing** [P, from the poles]: the oscillation grows by e every 1 / (σ·2π·fc) seconds,
   σ = (k / 4)^¼ − 1 for the Ladder (0.011 at 94 %, 0.027 at 100 %) and reso / 90 % − 1 for the SVF (0.044,
   0.111). From a note at −30 dBFS to full level (about 5 e-folds): Ladder at 220 Hz 0.33 s at 94 %, 0.14 s
   at 100 %; SVF 0.08 s and 0.03 s. From silence in Free (the −120 dBFS seed, 11.5 e-folds): Ladder 0.77 s
   and 0.31 s at 220 Hz. Presets that sing sit at 94 % or more.
5. **Melodies.** With `quantize` Semitone, each step's offset is rounded to semitones (§2.5). With the
   tuning table, a resonance of 92 – 100 % plays the sequence as notes over `cutoff`, the 303 / filter-pinging
   trick.

### 2.5 The clock (gfx-dsp `stepclock`, shared with gfx-killswitch and gfx-arp) and the step sequencer

The position, the swing and the playback order come from gfx-dsp **`stepclock`** (`StepClock`, `locate`,
`StepOrder`: the API is in gfx-arp's README §11; gfx-killswitch moves onto it first, byte-identical). What a
step *does* (glide, slides, contour, sample & hold, LFO phase) is this crate's own code: there is no
`stepseq` module.

**Position** is p, real-valued, in steps:
- `trigger` **Beat** with the transport playing: p = pos_beats / L_step, from the host position per sample
  (f64, `transport::phase_at` arithmetic). It is anchored on beat 0, 4 / 4 assumed (gfx-killswitch's
  choice: the transport gives no bar start). Loops and seeks stay on the grid. With the transport stopped
  it behaves as Engage.
- **Engage**: a free accumulator at the host tempo (120 BPM without one), reset to step 1 on enable and on
  a `restart` edge.
- **Pick**: the same accumulator, restarted at step 1 by the pick detector: gfx-dsp `onset::Pick`
  (gfx-swell's detector: 2 × 2nd-order 1.5 kHz high-pass, fast 0.2 / 5 ms envelope against its 150 ms
  average, slope test), set as gfx-arp sets it, with gfx-killswitch's `sens` mapping (rise 12 → 2 dB, floor
  −30 → −60 dBFS through `above_floor`) and 40 ms refractory. It is not gfx-killswitch's inline detector
  sample for sample (that one has no slope test and stays in its crate).
- L_step = the `sync` division in beats. `sync` Off → `rate` steps per second.
- **Swing** (gfx-killswitch's law): step pairs last (1 + s)·L and (1 − s)·L. It applies to step boundaries,
  not to the LFO.

**Step index** n = ⌊p⌋ reduced by `order` over `steps` (1 – 16):
- Forward: n mod N.
- Reverse: N − 1 − (n mod N).
- Ping-pong: 0 … N−1, N−2 … 1 (period 2N − 2; N = 1 → 0).
- Random: a seeded xorshift picks among the N steps, never the same twice in a row when N ≥ 3.
- Pendulum (ends twice: 1 2 3 4 4 3 2 1) and Walk (±1 step, random): `stepclock`'s, as in gfx-arp.

These are `stepclock::StepOrder`'s six orders, in its order. The LFO source ignores `order`.

`steps` that does not divide 16 makes a polymeter against the bar (Seek-Wah's 6 in 4 / 4). That is a
feature.

**Per step** i (1 – 16): the value `s<i>` in semitones, −48 … +48, and three bits from the bitmasks
(bit 0 = step 1, gfx-killswitch's convention):
- `pattern` bit **on** = the step **fires**: its value becomes the target and the contour retriggers.
  **Off** = a rest: the previous target holds and the contour is not retriggered (the MuRF's silent steps,
  without silence).
- `accent` bit = the contour peak is raised by `accent_depth` and its decay halved (303 practice [I]).
- `slide` bit = **the step slides into the next one played** (the bit sits on the outgoing step, as on the
  303 and as gfx-arp's `ties`): the next step glides to its value over its **whole** length and does not
  retrigger the contour. The last step's bit slides into the first.

**Source** (`source`) gives the modulation m(t), in semitones:
- **Sequence**: m glides linearly (in semitones, so exponentially in Hz) from its value at the step start
  to q(depth_eff · s_i) over max(1 ms, `slew` · L_step), or over the whole step if the previous step
  slides. q is identity, or rounding to semitones with `quantize` Semitone. The **1 ms floor** keeps a step
  from clicking at full resonance while it still reads as a step. `slew` 100 % = a drawn LFO (straight
  lines between the step values).
- **LFO**: m = 24 · depth_eff · shape(φ), with φ = p / N. **One LFO cycle = `steps` × the step length**
  (16 × 1/16 = one bar, 4 × 1/16 = a quarter note), so one clock serves every source. Shapes
  (`lfo_shape`): Sine · Triangle · Ramp Up · Ramp Down · Square (gfx-dsp `lfo`'s rounded square,
  tanh(12 sin) / tanh 12, then the 1 ms slew floor), read from gfx-dsp `lfo` (the stateless arms of its
  private `value_at` exposed as `lfo::shape_value(shape, phase)`, a change that does not touch behaviour;
  `Shape::Random` keeps its state and is not used here). Peak to peak 4 octaves at depth 100 %.
- **Random** (S&H): at each firing step a value r ∈ [−1, 1) is drawn from a seeded gfx-dsp `lfo::Rng`
  (one per channel, same seed). m = q(24 · depth_eff · r), glided as Sequence (`slew`, slides).
  `slew` 100 % = smooth random.
- **Off**: m = 0. The clock still runs, so contour pulses and accents still play on a static filter (the
  MuRF's animation on one filter). With EXP on `cutoff` it is a synth-filter wah, and with `env_amt` an
  envelope filter.

**Contour** (per firing step, in Sequence, LFO, Random and Off): C(t) rises linearly over 1 ms, from
where it is, to its peak
P = 48 st · `contour` / 100 + 24 st · `accent_depth` / 100 on an accented step (review: the draft's formula
gave the accent +4 octaves, its help +2; +2 it is), then falls exponentially to 1 % of P at `decay`
(halved on accents). C is not quantized.

**Cutoff** (per internal sample, log domain):
log₂ fc = log₂ `cutoff` + (m + C + E_c) / 12, with E_c the follower's cutoff term (§2.6), then the clamp
of §2.1 and the tuning table of §2.4. fc is computed once per control block of 8 internal samples (one
exp2) and interpolated linearly in Hz between blocks (83 µs at 96 kHz); g = `tan_fast` per sample.

**Stereo** (2 / 2 layout): the right channel reads position p + N · `stereo_phase` / 360° through
`stepclock::locate` (Sequence, Random: its own step index, contour and glide; LFO: phase +
`stereo_phase` / 360°). It has its own `StepOrder` and S&H generator with the left's seeds, advanced at its
own boundaries, so in Random and Walk it plays what the left will play that much later. At 0° L = R
exactly. A 1 / 1 lane ignores `stereo_phase`.

**Gesture.** `hold`: the modulation freezes on the sounding step (a running glide finishes, the contour
decays and is not retriggered) while the clock keeps running. On release it rejoins the clock at the next
step boundary, so it stays on the grid (gfx-arp's `hold`, same meaning).
**`restart`** is gfx-killswitch's parameter, a plain bool and not a gesture, as there: an off → on edge
restarts Engage / Pick at step 1. Beat with the transport playing ignores it (the grid wins). golem maps it
to a footswitch as it does the killswitch's.

### 2.6 Envelope follower (blend with the sequence)

This is gfx-autowah's follower law, moved into gfx-dsp `envelope` as `RelativeWindow` (null-guarded:
gfx-autowah's renders byte-identical before and after) or copied if that null fails. As coded in
gfx-autowah (`process_block`), which the move keeps operation for operation, in f32: the detector input is
the channel sample of largest magnitude; a 2nd-order high-pass at **120 Hz** (Q 0.707; the draft said
100 Hz); a peak follower env ← d + (env − d)·k with k the attack or release one-pole coefficient
(`env_att` / `env_rel`; the caller passes the coefficients, since gfx-autowah recomputes its release per
sample for its opto response); env_dB = 20 log₁₀ max(env, 10⁻⁶); a slow level slow_dB that follows env_dB
with a 1.5 s one-pole **only while env_dB > −70**, and starts at −40 dB on reset; the position
E = clamp((env_dB − (slow_dB + 4 − 8·sens)) / 30, 0, 1) with sens = `env_sens` / 100 (autowah's
`position_of`). So it works at any input level. Proposed API: `RelativeWindow::{prepare(sr), reset(),
next(x, k_att, k_rel) -> env_dB, slow_db(), position_of(level_db, slow_db, sens)}`. The contract's shared ids and units apply. `env_dest`:

- **Cutoff**: E_c = 48 st · `env_amt` / 100 · E (bipolar). The envelope filter rides on top of the
  sequence: it quacks with the pick and steps with the clock.
- **Depth**: E_c = 0 and depth_eff = depth · (1 − a + a·E) for a = `env_amt` / 100 > 0 (soft playing = a
  static filter, digging in = the sequence comes alive), and depth · (1 − |a|·E) for a < 0 (hard playing
  flattens it; the sequence blooms as the note decays).

### 2.7 Structural changes, smoothing, bypass

- `cutoff`, `reso`, `depth`, `mix`, `drive`, `rate` go through gfx-dsp `exp_smooth` (the contract's EXP
  rule). `reso` gets an extra slew limit of 1 % per ms, so a jump into self-oscillation does not crack.
  `level` uses a 20 ms one-pole.
- `type` and `poles` crossfade 10 ms between the old and new tap mixes (same states, no reset).
  `voice` crossfades 20 ms, running both cores for that time (same rate, same dry path: §2.1). `source` and `order` take effect at the next
  step boundary, as gfx-killswitch's pattern changes do.
- **Live step edits**: a changed `s<i>`, `pattern`, `accent`, `slide`, `steps` or `swing` is latched at the
  next step boundary (`stepclock`'s `Tick::boundary`, gfx-killswitch's rule) and applies from the next time
  that step fires. One exception, so the Designer is heard while editing: a changed value of the sounding
  step moves its target to the new value over 10 ms at once.
- **Bypass**: `make_bypass`, with a 5 ms equal-gain crossfade to dry. There are no `trails`: the filter's
  tail is at most a short ring, and Gated would end it anyway. Engaging resets the clock (Engage) and the
  core states (no stale self-oscillation). `reset()` restores every seed.
- Denormals: flush-to-zero on the audio thread. The core is tested with silence after a burst at reso
  100 % (it must decay to the −120 dBFS seed floor in Gated, and keep oscillating in Free).

### 2.8 CPU (estimate; budget well under 5 µs / sample mono)

| Part | Cost per host sample, 48 kHz |
|---|---|
| Ladder at 2× (5 tanh + two solves, 90 flops, per internal sample, ×2) | ≈ 120 ns |
| Oversampler up + down, and the dry's `identity` | ≈ 60 ns |
| Modulation, clock, follower, tan_fast ×2 | ≈ 25 ns |
| **Total, mono, Ladder** | **≈ 0.2 µs** (SVF ≈ 0.13; stereo ×2; ×2 during a 20 ms voice crossfade) |
| Clean (at the internal rate) | ≈ 0.1 µs |

The 2× costs nothing extra at 88.2 kHz and above (1×), so the per-second cost is about the same at every
rate. This lands in ai.json's "light" class (< 0.5 µs), to be measured. (Estimates: no code was timed.)

### 2.9 gfx-dsp: reused and new

- **Reused**: `svf` (TPT, `tan_fast`, Notch / Bell for Clean), `vcf` (Clean, bit-identical), `adaa`
  (drive), `oversample` (`Oversampler2x` + `identity`), `transport` (sync list, position, 120 BPM fallback),
  `lfo` (shapes; `shape_value` made public; `Rng`), `onset::Pick` (pick restart), `envelope` (peak follower),
  `exp_smooth`, `smooth`, `crossover` (LR4 `bass_keep`), `noise::White` (seed noise), and **`stepclock`**
  (gfx-arp's README §11; written by moving gfx-killswitch onto it).
- **New `nlfilter`**: `Ladder` (secant ZDF with one corrector pass, the tap-mix table, its tuning column)
  and `NlSvf` (saturating damping, 2 / 4 poles, its tuning column). No ladder exists in gfx-dsp today: gfx-crusher's `Proto::ladder` is a
  linear analog prototype for a fixed reconstruction filter, and `vcf` is linear. gfx-polysynth may offer
  them later behind its own null.
- **No `stepseq`** (review): the clock and the order are gfx-dsp `stepclock`, one module for
  gfx-killswitch, gfx-arp and this pedal. The firing / accent / slide bits, the glide, the contour and the
  sample & hold are this crate's.
- **Moved**: gfx-autowah's relative follower → `envelope::RelativeWindow` (null-guarded).

### 2.10 The hard problems, and the gate before the rest is coded

1. **The non-linear cores** (secant ZDF, predictor + one corrector) must match a reference. The reference
   is an offline converged solve (to 10⁻¹² per sample) of the same equations at 8× the internal rate. For
   both voices, at drive 0 / 50 / 100 %, reso 0 / 50 / 85 %, a 220 Hz and a 1.2 kHz sine at −6 and 0 dBFS,
   cutoff at 1× and 2× the sine: harmonics 2 – 7 that stand above −100 dBFS within 1 dB, and the
   **untabled** self-oscillation pitch within 3 cents of the reference's from 80 Hz to 5 kHz at 92 / 100 %
   ([P] Ladder: harmonics within 0.8 dB, pitch within 0.5 c). **Fallback**: a second corrector pass.
2. **Aliasing** with the real half-band at 2×, worst component below 20 kHz that is not a harmonic, for a
   sine at −6 dBFS, at 44.1 and 48 kHz, Ladder and SVF, every type: **≤ −70 dBc for a 1,235 Hz sine at
   `drive` 100 %** (the contract's 1.2 kHz bar; not 1,200 Hz, whose aliases fall on its own harmonics at
   48 kHz and read −117 dBc at any setting) and for the §1.5 cases at `drive` 0; **≤ −65 dBc for a 2.5 kHz
   sine at `drive` 100 %** ([P] at +24 dB: ≤ −105 dBc, and −70 … −74 dBc). Fallback: `OversamplerN` at 4× at 44.1 / 48 kHz
   ([P] ≤ −87 dBc at 2.5 kHz even at +30 dB; ≈ +0.15 µs).
3. **Tuning table**: ±5 cents from 80 Hz to 5 kHz, reso 92 – 100 %, both voices, every rate; and the
   untabled detuning the same within 2 cents from 80 Hz to 5 kHz (it must not depend on the cutoff: that is
   what lets the table be one column).
4. **Clicks at step edges** at full resonance: 1/32 steps at 200 BPM (9.4 ms), `slew` 0, reso 89 % and
   100 % (Gated), steps alternating 0 / +36 st from 400 Hz, Low-pass, on a 110 Hz sawtooth. gfx-killswitch has
   no edge bound of its own; the measure is gfx-bench's `param_steps` one (a 4th-order high-pass at 10 kHz;
   the peak in the 5 ms after each edge, minus the steady peak of the same pattern with `slew` 50 %, re the
   output peak): **≤ −50 dB**, gfx-bench's click bound. [P]: with the 1 ms floor the 9 – 20 kHz energy of
   that render is −69 dB re the total at 89 % (−48 dB with no floor, −71 dB at 2 ms, −74 dB at 5 ms). If it
   fails, the floor goes from 1 ms to 2 ms.
5. **NL SVF under fast modulation at R < 0**: ±4 oct at a 100 Hz rate, reso 100 %, drive 100 %. Output
   bounded (≤ +6 dBFS before `level`), never NaN, back to the seed floor 1 s after the input stops in Gated.

**Order of work.** First the `nlfilter` cores with rows 1 – 3 and 5 green in gfx-dsp tests and gfx-bench,
and the resonance laws, passband compensation, β and the trims frozen by ear. `stepclock` arrives with
gfx-killswitch's byte-identical move (gfx-arp's gate G2), whichever pedal is coded first. Then the plugin,
then row 4. Presets come only after that.

## 3. Parameters

Decisions: a new block, so new ids. The **shared ids** keep their contract meaning (`mix`, `sync`,
`stereo_phase`, `bass_keep`, `drive`, `env_sens`, `env_att`, `env_rel`, `bypass`). The **gfx-killswitch
ids** keep that pedal's meaning (`pattern`, `accent`, `steps`, `swing`, `trigger`, `sens`, `restart`,
`rate`). `s1` … `s16`, `order`, `hold` and the `step` meter are shared with gfx-arp (same forms). gfx-autowah's ids keep its meaning (`poles`, `level`). Linear ranges only. Enums only grow at the
end. Integers and bitmasks are `IntParam`s (65,535 is exact in VST3's normalised double). **No default
depends on another parameter**: the voices own their voicing (laws, compensation), and every user parameter
acts on top.

### 3.1 Front panel (the face)

| id | Name | Kind | Range | Default | Unit | EXP | Smoothing | Help |
|---|---|---|---|---|---|---|---|---|
| `cutoff` | Cutoff | float | 20 – 18,000 | 400 | Hz | ✓ | exp_smooth | Base cutoff: the sequence, LFO and envelope move around it. On EXP it transposes the whole pattern (display taper log: golem's) |
| `reso` | Resonance | float | 0 – 100 | 50 | % | ✓ | exp_smooth + slew | Resonance. Ladder and SVF self-oscillate from 90 % (see `sing`); Clean stops at Q 20 |
| `depth` | Depth | float | 0 – 100 | 100 | % | ✓ | exp_smooth | Sequence: 100 % = the steps as written. LFO / Random: 4 octaves peak to peak at 100 % |
| `mix` | Mix | float | 0 – 100 | 100 | % | ✓ | exp_smooth | Linear crossfade dry → filtered (gfx-autowah's law) |
| `source` | Source | enum | Sequence · LFO · Random · Off | Sequence | | | at next step | What moves the cutoff on the clock. Off: only contour, accents and envelope |
| `type` | Type | enum | Low-pass · Band-pass · High-pass · Notch · Peak | Low-pass | | | 10 ms crossfade | Filter response (the first three in gfx-autowah's order). Notch does not self-oscillate audibly |

### 3.2 Expert groups

**Filter**

| id | Name | Kind | Range | Default | Unit | EXP | Help |
|---|---|---|---|---|---|---|---|
| `voice` | Voice | enum | Ladder · SVF · Clean | Ladder | | | Ladder: 4-stage transistor ladder (fat, bass loss with resonance). SVF: 2-pole OTA state-variable (bright, vocal). Clean: linear, no self-oscillation, lowest CPU |
| `poles` | Poles | enum | 2 · 4 | 4 | | | 12 or 24 dB / oct (gfx-autowah's labels). Notch and Peak are 2-pole in SVF and Clean |
| `drive` | Drive | float | 0 – 100 | 0 | % | ✓ | Saturation into the filter, 0 – +24 dB pre-gain, level-compensated (contract id) |
| `sing` | Self-Osc | enum | Gated · Free | Gated | | | Above 90 % resonance: Gated rings only while you play; Free whistles on its own (drones) |
| `level` | Level | float | −20 – +12 | 0 | dB | | Output level (presets level with it) |
| `bass_keep` | Bass Keep | float | 0 – 300 | 0 | Hz | | Below it the signal stays dry and mono (contract; LR4). 0 = off |

**Clock**

| id | Name | Kind | Range | Default | Unit | Help |
|---|---|---|---|---|---|---|
| `sync` | Sync | enum | the contract's list (Off · 4/1 … 1/32) | 1/16 | | Step length; Off = `rate` |
| `rate` | Rate | float | 0.1 – 30 | 8 | Hz | Steps per second when `sync` is Off (gfx-killswitch's id and unit; its 1 – 30 Hz widened downwards for slow S&H). EXP ✓ |
| `steps` | Steps | int | 1 – 16 | 16 | | Pattern length; also the LFO cycle (steps × step length) |
| `swing` | Swing | float | 0 – 75 | 0 | % | Step pairs (1 ± s)·L (gfx-killswitch) |
| `order` | Order | enum | Forward · Reverse · Ping-pong · Random · Pendulum · Walk | Forward | | Playback order (`stepclock`'s six, gfx-arp's list and order); Random and Walk are seeded (reproducible). The LFO ignores it |
| `trigger` | Trigger | enum | Engage · Pick · Beat | Beat | | Beat: on the song grid while the transport plays, else Engage. Pick: restarts at step 1 on each pick (gfx-killswitch's options and order) |
| `sens` | Pick Sensitivity | float | 0 – 100 | 50 | % | Pick trigger only (gfx-killswitch's mapping). `setup_only` |
| `restart` | Restart | bool | | off | | Each off → on edge restarts the pattern at step 1 (Engage / Pick). gfx-killswitch's id: a plain bool, not a gesture |

**Steps** (the pattern; golem's step grid, §5.2)

| id | Name | Kind | Range | Default | Unit | Help |
|---|---|---|---|---|---|---|
| `s1` … `s16` | Step 1 … Step 16 | float | −48 – +48 | 24, 0, 12, 0, 19, 0, 12, 7, 24, 0, 12, 19, 0, 12, 7, 0 | st | Each step's cutoff offset over `cutoff`, scaled by `depth` |
| `pattern` | Fire | int | 1 – 65,535 | 65,535 | | Bitmask, bit 0 = step 1: on = the step fires (new value, contour), off = rest (holds) |
| `accent` | Accents | int | 0 – 65,535 | 0 | | Bitmask: accented steps get `accent_depth` more contour, half its decay |
| `slide` | Slides | int | 0 – 65,535 | 0 | | Bitmask, on the outgoing step: the next step played glides to its value over its whole length, no contour retrigger |
| `quantize` | Quantize | enum | Off · Semitone | Off | | Rounds step and random values to semitones (melodies at high resonance) |

**Shape**

| id | Name | Kind | Range | Default | Unit | Help |
|---|---|---|---|---|---|---|
| `slew` | Slew | float | 0 – 100 | 0 | % of a step | Portamento between steps (1 ms floor); 100 % = straight ramps (a drawn LFO), smooth random. EXP ✓. Not `slew`: that id is in ms in gfx-pitch and gfx-arp |
| `lfo_shape` | LFO Shape | enum | Sine · Triangle · Ramp Up · Ramp Down · Square | Triangle | | Source LFO only |
| `contour` | Contour | float | 0 – 100 | 0 | % | Per-step envelope on the cutoff, up to +4 octaves at 100 %. EXP ✓ |
| `decay` | Decay | float | 5 – 2,000 | 200 | ms | Contour's fall to 1 % |
| `accent_depth` | Accent | float | 0 – 100 | 50 | % | Extra contour on accented steps (+2 octaves at 100 %) |

**Envelope** (contract's shared follower ids)

| id | Name | Kind | Range | Default | Unit | Help |
|---|---|---|---|---|---|---|
| `env_amt` | Env Amount | float | −100 – +100 | 0 | % | Playing dynamics on the cutoff (±4 octaves) or on the depth (`env_dest`). EXP ✓ |
| `env_dest` | Env Target | enum | Cutoff · Depth | Cutoff | | Cutoff: envelope filter on top. Depth: play harder → more sequence (negative: less) |
| `env_sens` | Env Sensitivity | float | 0 – 100 | 50 | % | dB window relative to the playing level (contract) |
| `env_att` | Env Attack | float | 1 – 100 | 5 | ms | Contract |
| `env_rel` | Env Release | float | 20 – 2,000 | 200 | ms | Contract |

**Output**

| id | Name | Kind | Range | Default | Unit | Help |
|---|---|---|---|---|---|---|
| `stereo_phase` | Stereo Phase | float | 0 – 180 | 0 | ° | Right channel's offset: N · φ / 360 steps (Sequence, Random) or LFO phase. 2 / 2 only |
| `bypass` | Bypass | bool | | off | | `make_bypass`, 5 ms crossfade |

**Gesture** (`gesture: true`, default off, never stored on; groups.json `gestures`)

| id | Name | Kind | Default | Help |
|---|---|---|---|---|
| `hold` | Hold | bool | off | Momentary: freezes the filter on the sounding step; the clock runs on, release rejoins the grid at the next step |

**Meters** (read-only parameters, the contract's mechanism)

| id | Name | Range | Help |
|---|---|---|---|
| `step` | Step | 0 – 16 | The left channel's sounding step, 1 – 16 (0 = bypassed): the playhead of golem's step grid |
| `fc` | Cutoff Now | 20 – 20,000 Hz | The left channel's current cutoff after every modulation (UI, bench) |

53 parameters + 2 meters. `setup_only`: `sens`, `sing`. groups.json `depends`: `rate` → `sync` = Off;
`sens` → `trigger` = Pick; `lfo_shape` → `source` = LFO; `s1` … `s16` → `source` = Sequence. (`pattern` and
`accent` act in every source: they fire the contour and the S&H draws; `slide`, `slew` and `quantize` act in
Sequence and Random; `depends` takes one value, so they are not greyed.)

## 4. Applications

Place it **after any fuzz or drive and before the amp** (a filter on saturated harmonics is the synth
sound; the follower and pick detector read the DI best before drive, so for Pick and envelope uses, put it
first). On keys and drums it goes anywhere. For a mix-bus sweep, use Clean.

| Use | Settings to start from | Feature that matters |
|---|---|---|
| Acid line over a fuzz riff | Ladder LP4, `reso` 80, `contour` 45, `decay` 160, `accent` + `slide` bits, `drive` 30, 1/16 | Contour + accent + slide: the 303 grammar |
| Funk step band-pass (the modeler step-wah sound) | SVF BP2, `steps` 8, 1/16, `reso` 60, `depth` 100 | Steps < 16, band-pass on a clean DI |
| S&H burble (70s filter pedals) | Random, SVF LP2, `reso` 70, `slew` 0, 1/16 | Seeded S&H on the host grid |
| Smooth random drift on pads | Random, `slew` 100, 1/4, `depth` 60 | `slew` turns S&H into smooth random |
| Filter-house sweep | LFO Triangle, `steps` 16 at 1/16 (one bar), Ladder LP4, `reso` 55 | One clock: steps × step = LFO cycle, locked to the bar |
| Dubstep / djent wobble restarted by each chord | LFO Sine, `steps` 8 at 1/16, `trigger` Pick, `reso` 70, `drive` 40 | Pick restart: every chord starts the wobble at its top |
| The filter sings a melody | `reso` 94, `quantize` Semitone, `sing` Gated, `mix` 60, steps = a scale | Tuning table + Gated self-oscillation |
| MuRF-style animated pulses, wide | Off or Sequence, BP4, `contour` 60, `decay` 80 ms, sparse `pattern`, `stereo_phase` 90° | Rests + contour + stereo offset |
| Dynamics wake the sequence | `env_dest` Depth, `env_amt` +80 | Soft = static, dig in = sequence |
| Envelope quack plus steps | `env_dest` Cutoff, `env_amt` +50, BP2 | The follower blended on the clock |
| Synth-filter wah by foot | Off, EXP on `cutoff`, Ladder LP4 `reso` 75 | `cutoff` EXP law (contract smoother) |
| Bass: acid without losing the bottom | Ladder LP4, `bass_keep` 80 Hz, `contour` 30 | Dry, mono lows under the sequence |
| Drum loop / bus sweep | Clean HP2, LFO Sine, `steps` 16 at 1/8 (2 bars) | Clean: transparent, cheapest |
| Robot voice | SVF BP2, 1/8, `mix` 60, `reso` 55 | Stepped formant-like band-pass |
| Stutter on a filter state | `hold` on a momentary footswitch | Freeze without losing the grid |
| Hollow stereo notch steps | Notch, 1/16, `stereo_phase` 180° | Notch type + stereo offset |

## 5. golem integration

### 5.1 Catalogue entry (proposal, `~/golem/library/catalog/effects.json`)

```json
{"type": "seq-filter", "name": "Seq Filter", "category": "filter", "engine": "plugin",
 "plugin": "VST3: GoleM FX Seq Filter (GoleM)", "short": "SeqFilt", "color": "#c8dc00",
 "roles": ["guitar", "bass", "keys", "drums", "voice"],
 "params": [
  {"id": "cutoff", "name": "Cutoff", "min": 20, "max": 18000, "default": 400, "unit": "Hz", "fmt": 0, "exp": true},
  {"id": "reso", "name": "Resonance", "min": 0, "max": 100, "default": 50, "unit": "%", "fmt": 0, "exp": true},
  {"id": "depth", "name": "Depth", "min": 0, "max": 100, "default": 100, "unit": "%", "fmt": 0, "exp": true},
  {"id": "mix", "name": "Mix", "min": 0, "max": 100, "default": 100, "unit": "%", "fmt": 0, "exp": true},
  {"id": "source", "name": "Source", "type": "enum", "options": ["Sequence", "LFO", "Random", "Off"], "default": "Sequence"},
  {"id": "type", "name": "Type", "type": "enum", "options": ["Low-pass", "Band-pass", "High-pass", "Notch", "Peak"], "default": "Low-pass"},
  {"id": "sync", "name": "Sync", "type": "enum", "options": ["Off", "4/1", "2/1", "1/1", "1/2", "1/2•", "1/2T", "1/4", "1/4•", "1/4T", "1/8", "1/8•", "1/8T", "1/16", "1/16•", "1/16T", "1/32"], "default": "1/16", "widget": "chips"},
  {"id": "trigger", "name": "Trigger", "type": "enum", "options": ["Engage", "Pick", "Beat"], "default": "Beat", "widget": "chips"}
 ],
 "note": "golem-fx sequenced synth filter: a resonant ladder or SVF filter whose cutoff follows a 16-step pattern (accents, slides), a synced LFO or sample-and-hold, on the song's tempo; the envelope follower blends the playing in. After a fuzz / drive and before the amp for synth sounds; first in the lane for Pick restart. Self-oscillates musically above 90 % resonance. About 0.2 µs per sample.",
 "quarantine": "golem-fx only: no original plugin plays this block."}
```

### 5.2 What golem-rack must do

- **A step-grid widget** in the Designer, shared with gfx-killswitch's open point (design-review §7). It
  has `steps` columns (1 – 16), and per column a vertical slider for `s<i>` (−48 … +48 st, centre line at
  0) and three toggles that read and write the bitmasks `pattern` (fire), `accent` and `slide` (bit i − 1;
  a slide toggle draws its ramp towards the next column). It is the widget gfx-arp describes (its README
  §5.3), with a float column value and a Slide row in place of Tie.
  The playhead is the `step` meter. Until it exists, patterns ship as factory presets, and the 16
  `s<i>` show as a plain list in the sheet's Steps group.
- **Tempo** from the host (Golem Engine / REAPER transport). `trigger` Beat locks to the song while a
  backing track or the click plays.
- **Footswitch**: the gesture `hold` (momentary, never stored on in a scene), and `restart` as
  gfx-killswitch's (a bool golem pulses; storing it changes nothing, only its edge acts).
- **Layout 1 / 1 first** (a filter is a mono effect; `stereo_phase` needs 2 / 2). golem-rack to confirm,
  as for gfx-autowah.
- No key / side-chain input.

### 5.3 What golem.fm's AI should know

It picks presets by id. The tempo comes from the song. Synth-filter presets want fuzz or drive *before*
them. Do not stack it with gfx-autowah (two moving filters fight). Pairs with gfx-killswitch (gate +
filter patterns) and with a synced delay. Gated self-oscillation is safe live; Free is a drone or texture
choice.

## 6. Factory presets (`presets/gfx-seqfilter.json` at coding time)

`level_db` 0 everywhere, to be made true by `tools/preset-levels.py` (`level` moved per preset). No gesture
is stored on. Patterns are written as their bitmasks (bit 0 = step 1; a `slide` bit sits on the outgoing
step). A Sequence preset writes its steps even when they are the defaults (presets/README: the parameters
the sound depends on).

```json
[
 {"id": "acid-sixteenths", "type": "seq-filter", "name": "Acid sixteenths", "desc": "Resonant ladder low-pass stepping in 16ths with accents and slides: a 303-style line carved out of the riff",
  "inst": "guitar", "genres": ["electronic", "rock"], "subgenres": ["acid-house", "big-beat"], "gain": "any", "use": "lead",
  "refs": [{"artist": "Phuture", "song": "Acid Tracks", "why": "the TB-303 accent-and-slide filter line this preset borrows", "verified": false}],
  "level_db": 0, "sync": "1/16", "tags": ["aggressive", "modern"], "default": true,
  "params": {"source": "Sequence", "type": "Low-pass", "voice": "Ladder", "poles": "4", "cutoff": 300, "reso": 80, "depth": 100, "mix": 100,
   "drive": 30, "sync": "1/16", "steps": 16, "contour": 45, "decay": 160, "accent_depth": 60, "slew": 0,
   "s1": 0, "s2": 12, "s3": 0, "s4": 24, "s5": 0, "s6": 7, "s7": 12, "s8": 0, "s9": 19, "s10": 0, "s11": 12, "s12": 24, "s13": 0, "s14": 7, "s15": 0, "s16": 12,
   "pattern": 65535, "accent": 1089, "slide": 4162, "trigger": "Beat"},
  "notes": "Accents on steps 1, 7, 11; slide bits on 2, 7, 13 (into 3, 8, 14). Best after a fuzz: the filter needs harmonics to carve"},
 {"id": "step-funk-eight", "type": "seq-filter", "name": "Eight-step funk band-pass", "desc": "Bright band-pass stepping through eight positions every half bar: the modeler step-wah sound on clean funk",
  "inst": "guitar", "genres": ["rnb"], "subgenres": ["funk", "synth-funk"], "gain": "clean", "use": "rhythm", "refs": [],
  "level_db": 0, "sync": "1/16", "tags": ["vintage", "tight"], "default": false,
  "params": {"source": "Sequence", "type": "Band-pass", "voice": "SVF", "poles": "2", "cutoff": 450, "reso": 60, "depth": 100, "mix": 100,
   "sync": "1/16", "steps": 8, "s1": 0, "s2": 24, "s3": 12, "s4": 31, "s5": 5, "s6": 19, "s7": 12, "s8": 28, "slew": 5, "trigger": "Beat"}},
 {"id": "sample-hold-burble", "type": "seq-filter", "name": "Sample & hold burble", "desc": "A new random cutoff every 16th on a resonant low-pass: the stepped computer burble of 70s S&H filters",
  "inst": "guitar", "genres": ["rock", "experimental"], "subgenres": ["psychedelic-rock"], "gain": "crunch", "use": "texture",
  "refs": [{"artist": "Frank Zappa", "why": "S&H filter tones a modern S&H filter pedal says it chases", "verified": false}],
  "level_db": 0, "sync": "1/16", "tags": ["vintage", "extreme"], "default": false,
  "params": {"source": "Random", "type": "Low-pass", "voice": "SVF", "poles": "2", "cutoff": 900, "reso": 70, "depth": 90, "mix": 100, "sync": "1/16", "slew": 0, "trigger": "Beat"}},
 {"id": "smooth-random-drift", "type": "seq-filter", "name": "Smooth random drift", "desc": "Slow random cutoff drifting each beat with full glide: pads and chords breathe without a repeating cycle",
  "inst": "keys", "genres": ["electronic", "rock"], "subgenres": ["ambient", "post-rock"], "gain": "clean", "use": "ambient", "refs": [],
  "level_db": 0, "sync": "1/4", "tags": ["dreamy", "subtle"], "default": false,
  "params": {"source": "Random", "type": "Low-pass", "voice": "Ladder", "poles": "2", "cutoff": 1200, "reso": 35, "depth": 60, "mix": 100, "sync": "1/4", "slew": 100, "trigger": "Beat"}},
 {"id": "house-sweep-bar", "type": "seq-filter", "name": "One-bar filter-house sweep", "desc": "Ladder low-pass swept up and down once per bar by a synced triangle: the filtered-disco loop move",
  "inst": "keys", "genres": ["electronic"], "subgenres": ["french-house", "nu-disco"], "gain": "clean", "use": "rhythm", "refs": [],
  "level_db": 0, "sync": "1/16", "tags": ["modern", "warm"], "default": true,
  "params": {"source": "LFO", "lfo_shape": "Triangle", "type": "Low-pass", "voice": "Ladder", "poles": "4", "cutoff": 600, "reso": 55, "depth": 100, "mix": 100, "sync": "1/16", "steps": 16, "trigger": "Beat"}},
 {"id": "drum-bus-sweep", "type": "seq-filter", "name": "Two-bar drum high-pass sweep", "desc": "Clean high-pass rising and falling over two bars on a drum loop: build-ups that stay transparent",
  "inst": "drums", "genres": ["electronic", "hip-hop"], "subgenres": ["house", "big-beat"], "gain": "any", "use": "utility", "refs": [],
  "level_db": 0, "sync": "1/8", "tags": ["modern", "subtle"], "default": true,
  "params": {"source": "LFO", "lfo_shape": "Sine", "type": "High-pass", "voice": "Clean", "poles": "2", "cutoff": 300, "reso": 30, "depth": 80, "mix": 100, "sync": "1/8", "steps": 16, "trigger": "Beat"}},
 {"id": "bass-acid-keep", "type": "seq-filter", "name": "Acid bass, dry bottom", "desc": "Ladder low-pass sequence with contour on bass, lows under 80 Hz kept dry and mono so the root never thins",
  "inst": "bass", "genres": ["electronic", "rnb"], "subgenres": ["acid-house", "synth-funk"], "gain": "clean", "use": "rhythm", "refs": [],
  "level_db": 0, "sync": "1/16", "tags": ["tight", "modern"], "default": true,
  "params": {"source": "Sequence", "type": "Low-pass", "voice": "Ladder", "poles": "4", "cutoff": 180, "reso": 70, "depth": 100, "mix": 100, "bass_keep": 80,
   "contour": 30, "decay": 140, "accent": 4369, "accent_depth": 50, "sync": "1/16", "steps": 16,
   "s1": 0, "s2": 0, "s3": 12, "s4": 0, "s5": 7, "s6": 0, "s7": 12, "s8": 19, "s9": 0, "s10": 0, "s11": 12, "s12": 0, "s13": 7, "s14": 12, "s15": 0, "s16": 24, "trigger": "Beat"}},
 {"id": "singing-filter-melody", "type": "seq-filter", "name": "Singing filter melody", "desc": "Self-oscillating ladder tuned to a minor-pentatonic step melody over the chords, ringing only while you play",
  "inst": "guitar", "genres": ["electronic", "rock"], "subgenres": ["idm", "krautrock"], "gain": "clean", "use": "texture", "refs": [],
  "level_db": 0, "sync": "1/8", "tags": ["extreme", "modern"], "default": false,
  "params": {"source": "Sequence", "type": "Low-pass", "voice": "Ladder", "poles": "4", "cutoff": 220, "reso": 94, "sing": "Gated", "quantize": "Semitone", "depth": 100, "mix": 60, "drive": 10,
   "sync": "1/8", "steps": 16, "s1": 0, "s2": 3, "s3": 5, "s4": 7, "s5": 10, "s6": 12, "s7": 15, "s8": 12, "s9": 10, "s10": 7, "s11": 5, "s12": 3, "s13": 0, "s14": 7, "s15": 12, "s16": 19, "trigger": "Beat"},
  "notes": "cutoff 220 Hz = A3: the steps play A minor pentatonic. Needs the tuning table (README §2.4)"},
 {"id": "animated-pulses-wide", "type": "seq-filter", "name": "Animated band-pass pulses", "desc": "Sparse band-pass blips with a short contour, left and right a quarter-pattern apart: rhythmic, wide animation",
  "inst": "guitar", "genres": ["rock", "electronic"], "subgenres": ["post-rock", "trip-hop"], "gain": "clean", "use": "ambient", "refs": [],
  "level_db": 0, "sync": "1/16", "tags": ["wide", "dreamy"], "default": false,
  "params": {"source": "Sequence", "type": "Band-pass", "voice": "SVF", "poles": "4", "cutoff": 350, "reso": 65, "depth": 100, "mix": 85, "contour": 60, "decay": 80,
   "pattern": 19789, "stereo_phase": 90, "sync": "1/16", "steps": 16,
   "s1": 0, "s2": 0, "s3": 19, "s4": 12, "s5": 0, "s6": 0, "s7": 24, "s8": 0, "s9": 7, "s10": 0, "s11": 31, "s12": 12, "s13": 0, "s14": 0, "s15": 19, "s16": 0, "trigger": "Beat"}},
 {"id": "dynamics-wake-sequence", "type": "seq-filter", "name": "Dig in to wake the steps", "desc": "Soft playing leaves a static low-pass; picking harder brings the 16-step sequence in with the dynamics",
  "inst": "guitar", "genres": ["rock"], "subgenres": ["alternative-rock", "indie-rock"], "gain": "crunch", "use": "rhythm", "refs": [],
  "level_db": 0, "sync": "1/16", "tags": ["modern"], "default": false,
  "params": {"source": "Sequence", "type": "Low-pass", "voice": "Ladder", "poles": "2", "cutoff": 700, "reso": 55, "depth": 100, "mix": 100, "env_dest": "Depth", "env_amt": 80, "env_sens": 50, "sync": "1/16", "steps": 16,
   "s1": 24, "s2": 0, "s3": 12, "s4": 0, "s5": 19, "s6": 0, "s7": 12, "s8": 7, "s9": 24, "s10": 0, "s11": 12, "s12": 19, "s13": 0, "s14": 12, "s15": 7, "s16": 0, "trigger": "Beat"}},
 {"id": "pick-restart-wobble", "type": "seq-filter", "name": "Wobble restarted by each chord", "desc": "Synced sine wobble on a driven ladder that restarts from its top at every pick: chugs that wub in time",
  "inst": "guitar", "genres": ["metal", "electronic"], "subgenres": ["djent", "dubstep"], "gain": "high", "use": "rhythm", "refs": [],
  "level_db": 0, "sync": "1/16", "tags": ["aggressive", "extreme"], "default": false,
  "params": {"source": "LFO", "lfo_shape": "Sine", "type": "Low-pass", "voice": "Ladder", "poles": "4", "cutoff": 500, "reso": 70, "depth": 90, "mix": 100, "drive": 40, "sync": "1/16", "steps": 8, "trigger": "Pick", "sens": 50},
  "notes": "Put it before the amp so the pick detector hears the DI; 8 × 1/16 = a half-note wobble"},
 {"id": "robot-voice-steps", "type": "seq-filter", "name": "Robot voice steps", "desc": "Stepped band-pass in eighths half-mixed with the dry voice: a mechanical, talking-machine edge",
  "inst": "voice", "genres": ["pop", "electronic"], "subgenres": ["electropop", "electro"], "gain": "any", "use": "texture", "refs": [],
  "level_db": 0, "sync": "1/8", "tags": ["lo-fi", "modern"], "default": true,
  "params": {"source": "Sequence", "type": "Band-pass", "voice": "SVF", "poles": "2", "cutoff": 500, "reso": 55, "depth": 80, "mix": 60, "sync": "1/8", "steps": 8,
   "s1": 0, "s2": 12, "s3": 7, "s4": 19, "s5": 0, "s6": 14, "s7": 5, "s8": 17, "slew": 15, "trigger": "Beat"}},
 {"id": "synth-wah-exp", "type": "seq-filter", "name": "Synth-filter wah on EXP", "desc": "No clock movement: a resonant ladder low-pass swept by the expression pedal, a synth filter played like a wah",
  "inst": "guitar", "genres": ["rock", "rnb"], "subgenres": ["funk-rock", "funk"], "gain": "any", "use": "lead", "refs": [],
  "level_db": 0, "tags": ["vintage", "warm"], "default": false,
  "params": {"source": "Off", "type": "Low-pass", "voice": "Ladder", "poles": "4", "cutoff": 800, "reso": 75, "mix": 100, "drive": 20},
  "notes": "Map EXP to cutoff in golem; heel 200 Hz, toe 4 kHz feels like a wah"},
 {"id": "hollow-notch-stereo", "type": "seq-filter", "name": "Hollow stereo notch steps", "desc": "A notch stepping through the mids in 16ths, the right channel half a pattern ahead: hollow, swirling chords",
  "inst": "keys", "genres": ["pop", "rock"], "subgenres": ["synth-pop", "psychedelic-rock"], "gain": "clean", "use": "texture", "refs": [],
  "level_db": 0, "sync": "1/16", "tags": ["wide", "dreamy"], "default": false,
  "params": {"source": "Sequence", "type": "Notch", "voice": "SVF", "poles": "2", "cutoff": 500, "reso": 40, "depth": 100, "mix": 100, "stereo_phase": 180, "slew": 30, "sync": "1/16", "steps": 16,
   "s1": 24, "s2": 0, "s3": 12, "s4": 0, "s5": 19, "s6": 0, "s7": 12, "s8": 7, "s9": 24, "s10": 0, "s11": 12, "s12": 19, "s13": 0, "s14": 12, "s15": 7, "s16": 0, "trigger": "Beat"}}
]
```

Defaults per (type, inst): guitar `acid-sixteenths`, keys `house-sweep-bar`, drums `drum-bus-sweep`, bass
`bass-acid-keep`, voice `robot-voice-steps`. All refs are `verified: false` ("in the spirit of").
`sample-hold-burble`'s ref rests on Red Witch's own claim as reported by MusicRadar / Guitar World, so it is
not a documented Zappa rig fact.

## 7. golem.fm AI guide entry (draft for `visuals/data/ai.json` → `pedals`)

```json
"gfx-seqfilter": {
 "purpose": "Resonant synth filter moved by a 16-step sequence (accents, slides), a synced LFO or sample & hold; envelope blend, musical self-oscillation.",
 "roles": ["guitar", "bass", "keys", "drums", "voice"],
 "position": "pre-amp",
 "position_note": "after fuzz / drive, before the amp; first in the lane for Pick restart or envelope; anywhere on keys and drums",
 "pairs_well_with": [
  {"id": "gfx-fuzz", "why": "a fuzz in front gives the resonant filter harmonics to carve: the acid / synth lead"},
  {"id": "gfx-killswitch", "why": "gate patterns and filter patterns on the same grid make a sequenced synth part"},
  {"id": "gfx-delay", "why": "synced repeats of a stepping filter fill the gaps between steps"}
 ],
 "avoid": [
  {"id": "gfx-autowah", "why": "two moving filters fight; use env_amt here for an envelope on top of the steps"},
  {"id": "gfx-wah", "why": "a second sweeping filter blurs the pattern; source Off + EXP on cutoff is the synth wah"}
 ],
 "cpu": "light",
 "cpu_note": "estimate 0.2 us/sample mono at 48 kHz (Ladder; SVF 0.13, Clean 0.1; 2x below 80 kHz); to be measured",
 "setup_only": ["sens", "sing"]
}
```

## 8. Visuals (sprites)

- **Category `filter`**, finish **anodized** (the filter family's; no `CRATE_FINISH` entry needed).
- **Crate hue `#e6ff00`, acid chartreuse** (`METAL_CRATE_HUE['gfx-seqfilter']`): the colour of acid-house
  flyers and a lit sequencer LED, far from the filter family's cyan so the three filters (wah, autowah,
  seq) are told apart at tile size. CIELAB D65 against the current hues [A, `sf-hue.py`, the gfx-organ
  method]: ΔE\*ab **37** from gfx-glitch's lime `#72c000`, 40 from gfx-ringmod's yellow `#c9b000`, 56
  from utility amber, more from every other. That is above the suite's minimum of 33.
  - Rejected: `#d0ff00` (32 from glitch), `#dfff3a` (32), a petrol `#0a4f63` (14 from the dynamics
    slate), electric violet `#5a3cff` (8 from delay).
  - **To re-check at coding time** against the six pedals designed in parallel today.
- Light body (L\* 95), so `RUNE_LIGHT['gfx-seqfilter'] = '#005a6a'`, a deep filter-family teal. Contrast
  ≈ 7 : 1 on the body [A, WCAG luminance]. Same treatment as gfx-tape / gfx-widener (dark rune on a light
  body).
- **Motif `sequence`** (new case in `motifParts`, drawn with `line()` and `shape()`: engraved on
  anodized, yellow lined in black on thrash): *a step pattern with its playhead*.
  - Two fields in the rune band, left and right of the cartouche, clear of the knob grid (as `drawbars`):
    x from 6 to cx − cw / 2 − 6, and from cx + cw / 2 + 6 to W − 6.
  - Each field has **eight steps** (16 in all = one pattern). Each step is a short horizontal bar
    (width = 60 % of the step pitch) at a height inside [cy − ch / 2, cy + ch / 2] proportional to the
    default pattern (s1 … s8 left, s9 … s16 right, +48 st at the top, −12 at the bottom). Consecutive bars
    are joined by thin risers at opacity .45; the risers into steps 4 and 12 are **slanted** (a slide).
  - Under each field is a row of eight LED dots on y = cy + ch / 2 + 5 (r = 1.2, opacity .45). One dot per
    field is filled at full opacity (the playhead: step 5 on the left, step 13 on the right). The accented
    steps 1, 5, 9, 13 have their bar drawn 1.6 × thicker.
  - Distinct from `stairs` (one monotonic staircase over the whole width), `bins` / `skyline` (bars
    standing on a floor), `scale` (sliders), `drawbars` (bars hanging from a rail) and `pulse` /
    `bolt`. It is the only motif with a playhead.
- **Face** (`visuals/data/faces.json`):
  `"gfx-seqfilter": {"name": "Seq Filter", "blocks": ["seq-filter"], "knobs": ["cutoff", "reso", "depth", "mix"], "selectors": ["source", "type"], "category": "filter"}`.
  Four knobs, two selectors, the MF-101 / MuRF hand: where it sits, how much it bites, how far it moves, how much of it.
- **Groups** (`visuals/data/groups.json`):
  `[{"id":"filter","name":"Filter","custom":null,"params":["voice","poles","drive","sing","level","bass_keep"]},
  {"id":"clock","name":"Clock","custom":null,"params":["sync","rate","steps","swing","order","trigger","sens","restart"]},
  {"id":"steps","name":"Steps","custom":null,"params":["s1","s2","s3","s4","s5","s6","s7","s8","s9","s10","s11","s12","s13","s14","s15","s16","pattern","accent","slide","quantize"]},
  {"id":"shape","name":"Shape","custom":null,"params":["slew","lfo_shape","contour","decay","accent_depth"]},
  {"id":"envelope","name":"Envelope","custom":null,"params":["env_amt","env_dest","env_sens","env_att","env_rel"]},
  {"id":"output","name":"Output","custom":null,"params":["stereo_phase","bypass","hold"]}]`,
  `gestures: ["hold"]`, and the `depends` of §3.
- **Glyph** `visuals/glyphs/seq-filter.svg` (24 × 24, `fill="none" stroke="currentColor"
  stroke-width="1.8"`, round caps and joins, label "Seq filter (gfx)", uni `⫶`). It shows **five steps
  with slanted glides and a row of step LEDs, one lit**:

  ```
  <path d='M2 15H5.5L7 8H10L11.5 12.5H14L15.5 5H18L19.5 10H22'/>
  <path d='M3.75 20.5h.01M8.5 20.5h.01M12.75 20.5h.01M20.75 20.5h.01' stroke-width='2.4' opacity='.5'/>
  <circle cx='16.75' cy='20.5' r='1.6' fill='currentColor' stroke='none'/>
  ```

  Distinct from `killswitch` (a pulse cut by bars), `autowah` (an arc and needle), `phaser` (rings) and
  pitch's arrows. The lit LED sits under the highest step.
- No maker's livery, logo or trademark name on the pedal.

## 9. Bench (gfx-bench; on top of the common checks)

Every row is run at 44.1 / 48 / 96 / 192 kHz, mono and 2 / 2, on synthetic signals plus golem's DIs
(`clean`, `funk`, `crunch`, the bass takes, a keys render, a drum loop).

| Check | Pass |
|---|---|
| Latency | 0 reported. Group delay of the 2× path reported at 1 kHz (expected < 0.2 ms). `mix` 50 % on a sine: no comb (dry via `identity`), within 0.1 dB of the expected sum |
| Clean = `vcf` | Clean voice, Low-pass / Band-pass / High-pass × poles, at 96 and 192 kHz (1×), against gfx-dsp `vcf` driven directly: bit-identical |
| Core vs converged reference | §2.10 row 1: harmonics 2 – 7 within 1 dB, untabled self-oscillation pitch within 3 c of the reference's |
| Responses | Each type × poles × voice at reso 0 / 50 %: −3 dB point within 2 % of `cutoff` (LP / HP; SVF and Clean at 2 poles, reso 0 being Q 0.5, are read at their −6 dB point), BP peak 0 dB ±0.5 at fc at reso 0 in Ladder and SVF (Clean: `vcf`'s, Q), notch depth ≥ 30 dB at fc in every voice and both Ladder slopes, Peak 1 / (1 − reso / 90 %) ±0.5 dB at fc in Ladder and SVF, slopes 12 / 24 dB / oct ±1 dB one octave past fc |
| Resonance law | Self-oscillation onset at 90 % ±1 % in Ladder and SVF, every rate; Clean never self-oscillates (impulse at 100 % dies under 10⁻⁶ in 2 s) |
| **Tuning** | Self-oscillation within ±5 c of `cutoff`, 80 Hz – 5 kHz, reso 92 / 96 / 100 %, both voices, f_i 88.2 / 96 / 176.4 / 192 kHz ([P] untabled: Ladder −9 / −25 / −39 c, SVF −0.2 / −1.8 / −4.7 c, the same at every cutoff within 2 c) |
| Self-oscillation level | Peak between −18 and −6 dBFS at `drive` 0, `level` 0, reso 100 %, in Low-pass, Band-pass, High-pass and Peak of Ladder and SVF; Notch: its fundamental ≥ 30 dB under the Low-pass's |
| Gated | Reso 100 %, cutoff 80 Hz and 1 kHz: rings while the input is above −55 dBFS; ≤ −90 dBFS 1 s after the input stops. Free: keeps oscillating, steady within 1 dB |
| **Aliasing** | §2.10 row 2 (1,235 Hz and 2.5 kHz sines at −6 dBFS, `drive` 0 and 100 %, the §1.5 filter cases, aliases below 20 kHz): ≤ −70 dBc, ≤ −65 dBc for 2.5 kHz at `drive` 100 %, at 44.1 / 48 kHz and at 96 / 192 (1×). Clean is measured on the same rows |
| Sync | 120 BPM, playing from bar 3.2: step 1 on every beat-0 multiple of N steps ±1 sample; loop and seek stay aligned; transport stopped = Engage; no tempo = 120 BPM |
| Swing, order | Step pair lengths (1 ± s)·L ±1 sample; Reverse / Ping-pong / Pendulum index sequences exact; Random and Walk seeded (null); Random never repeats a step back to back when `steps` ≥ 3 |
| Steps / LFO cycle | LFO period = `steps` × step length ±1 sample |
| Slew | 0 %: transitions ≥ 1 ms and ≤ 1.2 ms; 100 %: linear in semitones across the step; a slide bit on step i makes the next step played glide over its whole length, no contour retrigger |
| **Step clicks** | §2.10 row 4: HF burst at each edge ≤ −50 dB re the output peak (gfx-bench's click bound) at reso 89 / 100 % |
| Contour, accent | Peak and decay within 5 %; accent adds `accent_depth`, halves decay; rests do not retrigger |
| Quantize | Semitone: every step's offset an integer number of semitones after `depth` |
| Pick restart | `funk`, `crunch`: one restart per pick, ≤ 2 ms after onset (gfx-killswitch's numbers) |
| Envelope | Level independence: the same phrase at −30 / −20 / −10 dBFS gives E within ±10 % (gfx-autowah's row); Depth mode: depth_eff law exact on a stepped envelope |
| `RelativeWindow` null | gfx-autowah renders byte-identical after the move |
| Stereo | `stereo_phase` 0: L = R bit-identical; 180°: R reads p + N / 2 (Random: R plays the left's sequence N / 2 steps early) |
| `bass_keep` | 80 Hz on a low E: the fundamental untouched within 0.2 dB, mono |
| Stability | §2.10 row 5; silence after a burst decays to the seed floor; no NaN / denormal at any setting |
| Structural changes | type / poles / voice switched under a held chord at reso 85 %: no click (step-click bound), crossfades 10 / 20 ms |
| EXP | `cutoff` 50 Hz-stepped sweep: control-rate sidebands ≤ −80 dB (contract) |
| Determinism | Strict null between two renders, every source and order |
| Level | Each preset within ±2 dB of bypass on `clean` and `funk` (`tools/preset-levels.py`) |
| CPU | ≤ 0.5 µs / sample mono at 48 kHz for Ladder and SVF (estimate 0.2 and 0.13), Clean ≤ 0.2; reported at 96 / 192 |
| Listening | `gfx-bench apps gfx-seqfilter`: one render per Applications row on golem's DIs; blind A / B of Ladder against SVF on the acid preset; Gated against Free on `clean`; the core against the converged reference at drive 100 % |

## 10. Open questions (as asked by the design; answered in the Review below)

For the reviewer:
1. **Secant ZDF vs Newton vs Huovilainen's explicit model.** The secant method is chosen for zero
   iteration cost and stability. Is the §2.10 row 1 tolerance (1 dB on harmonics 2 – 7) the right bar, or
   should the core simply be one-step Newton?
2. **Ladder multimode tap vectors** (§2.2): taken from Zavalishin §5.5 / Xpander practice [I]; the
   band-pass normalisation and the Peak law need checking.
3. **Resonance laws** (k = 4·reso / 90 %, R = 1 − reso / 90 %): linear in k and R, so the Q-like response
   bunches near the top. Should the law be warped (e.g. Q-linear up to 90 %)? Either way it is frozen
   before presets.
4. **One clock for every source** (LFO cycle = `steps` × step length). It is simple and bar-locked, but
   LFO and Sequence cannot run together. Is a second LFO (e.g. on `reso` or on `stereo_phase`) worth its
   parameters?
5. **`pattern` off = rest that holds** (not a gate). A gate is gfx-killswitch's job. Agreed?

For Raph:
6. **Name**: "Seq Filter" (block `seq-filter`), or "Step Filter" (`step-filter`)? "Step" reads better for
   guitarists and matches the modelers' vocabulary. The crate name can stay `gfx-seqfilter` either way.
7. **A pattern selector on the face** (an enum of 12 built-in patterns) for players who never open the
   Designer, against the contract's "reference settings are presets". The design follows the contract (no
   enum); presets carry the patterns.
8. **golem's step-grid widget** (§5.2): this pedal and gfx-killswitch need it, and so may the arpeggiator
   designed today. Who builds it, and when? Until then patterns are preset-only.
9. **Key tracking** (the cutoff following the played note through gfx-dsp `detect`): left out of v1. It
   would make self-oscillating melodies follow the guitar. Wanted for a v2?
10. **Hue**: acid chartreuse `#e6ff00` is 37 from gfx-glitch. To re-check against the other six new
    pedals before the visuals are coded.
11. **Default trigger Beat** (gfx-killswitch's default is Engage). Beat locks to the song when golem plays
    a backing track and acts as Engage otherwise. Keep Beat?

## Sources

- MuRF: [Sound On Sound, Bob Moog MuRF (2005)](https://www.soundonsound.com/reviews/bob-moog-murf); [MF-105M addendum (zZounds)](https://c3.zzounds.com/media/addendum_mf105m_81409-8f06e4ab2649aea0b5d8042e66d86c38.pdf); [Premier Guitar, MIDI MuRF launch (2009)](https://www.premierguitar.com/articles/Moog_Music_launches_the_MF_105M_MIDI_MuRF)
- Seek-Wah: [TapeOp review](https://new.tapeop.com/reviews/gear/24/seek-wah-effect-pedal); [Gear-Vault review](https://gear-vault.com/?p=1151); [effectsdatabase](https://www.effectsdatabase.com/model/zvex/seekwah)
- Line 6 FM4: [FM4 user manual (zZounds)](https://c3.zzounds.com/media/FM4UserManualEnglish-c8aa147bd6fba9a8d4bcec03e81bf45b.pdf); [patchstorage "Tracker"](https://patchstorage.com/?p=124500)
- Sample & hold pedals: [Catalinbread, Maestro FSH-1](https://catalinbread.com/blogs/kulas-cabinet/maestro-fsh-1-filter-sample-hold); [effectsdatabase FSH-1](https://www.effectsdatabase.com/model/maestro/fsh1); [MusicRadar, Red Witch Euphemia](https://www.musicradar.com/news/red-witch-launches-euphemia-analog-sample-hold-filter-pedal); [Guitar World, Euphemia](https://www.guitarworld.com/news/red-witch-euphemia); [effectsdatabase, Xotic Robotalk RI](https://www.effectsdatabase.com/model/xotic/custom/robotalk/ri); [Premier Guitar, Robotalk 2](https://www.premierguitar.com/gear/xotic-effects-robotalk-2-pedal-review)
- Moog MF-101: [manual (Full Compass)](https://www.fullcompass.com/common/files/86271-MF101SManual.pdf)
- Plugins: [Soundtoys FilterFreak manual](https://www.soundtoys.com/wp-content/uploads/FilterFreak-Manual.pdf); [Sugar Bytes WOW2 manual](https://downloads.sugar-bytes.de/manuals/WOW2.pdf); [MusicRadar, WOW](https://musicradar.com/reviews/tech/sugar-bytes-wow-137074); [FabFilter Volcano help](https://www.fabfilter.com/help/volcano/using/filtercontrols); [MusicRadar, Volcano 3](https://musicradar.com/news/fabfilter-volcano-3-plugin); [Cableguys ShaperBox 2 manual](https://www.cableguys.com/downloads/Cableguys-ShaperBox-2-Manual.pdf); [MusicRadar, FilterShaper 2](https://www.musicradar.com/reviews/tech/cableguys-filtershaper-2-237747)
- Filters: [Huovilainen, DAFx-04](https://dafx.de/paper-archive/2004/P_061.PDF); [Levien, ladder notes](https://levien.com/ladder.pdf); [Zavalishin, The Art of VA Filter Design 2.1.0](https://www.native-instruments.com/fileadmin/ni_media/downloads/pdf/VAFilterDesign_2.1.0.pdf); [DAFx-26 paper 29](https://www.dafx.de/paper-archive/2026/papers/DAFx26_paper_29.pdf) (search summary only)

## As coded (v0.1.0, 2026-12-25)

**Crate.** `gfx-seqfilter/src/lib.rs` (DSP, PARAMS: 53 entries in the order of §3, then the meters `step` and `fc`),
`plugin.rs` (nih-plug, mono 1 / 1 then stereo 2 / 2, generated from PARAMS; enum ids `sequence` / `lfo` / `random` /
`off`, `lowpass` …, `ladder` / `svf` / `clean`, `2` / `4`, `gated` / `free`, gfx-arp's order ids, `engage` / `pick` /
`beat`, `off` / `semitone`, the LFO shapes, `cutoff` / `depth`), `tests.rs` (15 behaviour tests; row 4 and a CPU
probe ignored: `cargo test -p gfx-seqfilter --release -- --ignored --nocapture`). gfx-dsp: new `nlfilter` (the two
cores, the tap mixes, the tuning columns; gate rows 1, 2, 3, 5 as ignored tests: `cargo test -p gfx-dsp nlfilter --
--ignored --nocapture`), `envelope::RelativeWindow` (gfx-autowah's follower, moved), `lfo::shape_value` (the stateless
shapes at a phase; `Lfo::value_at` delegates to it, same arithmetic). `stepclock` and `onset::Pick` used as they are
in main (gfx-arp's pick settings).

**Measured** (f_i 96 kHz for the core rows unless said)

| Row | Bound | Measured |
|---|---|---|
| 1 harmonics vs converged solve | ≤ 1 dB | Ladder 0.990 dB (drive 50 %; drive 0 ≤ 0.37 dB), SVF 0.782 dB |
| 1 untabled pitch vs reference | ≤ 3 c | Ladder ≤ 0.84 c (5 kHz, 100 %), SVF ≤ 1.22 c |
| 2 aliasing, 2× (as designed) | ≤ −70 / −65 dBc | drive 0 ≤ −121 dBc, 1,235 Hz at drive 100 % ≤ −72.0 dBc; **2.5 kHz at drive 100 %: −50.2 (Ladder, 44.1 k), −51.9 (SVF), −54.7 (Clean); −60.7 (Ladder, 48 k)**: fails |
| 2 aliasing, 4× (shipped) | same | 2.5 kHz at drive 100 %: worst −91.2 dBc (Ladder, 48 k); 1,235 Hz ≤ −102 dBc; drive 0 ≤ −134 dBc |
| 3 untabled detuning one column | spread ≤ 2 c | Ladder ≤ 0.99 c (100 %), SVF ≤ 1.42 c (100 %), 80 Hz – 5 kHz, f_i 88.2 – 192 kHz |
| 3 tabled | ±5 c | Ladder ±0.96 c, SVF ±1.34 c; through the plugin (oversampler, control blocks) ±5 c at 110 / 1,000 / 4,000 Hz, 94 / 100 %, 44.1 – 192 kHz (test) |
| 4 step clicks | ≤ −50 dB | worst −55.3 dB (Clean, 48 k, 800 BPM); Ladder ≤ −60.0, SVF ≤ −56.5; 1 ms floor kept |
| 5 SVF under fast modulation | ≤ +6 dBFS, seed floor 1 s after | +1.2 dBFS (88.2 / 96 k), +0.3 (192 k); −240 dBFS 1 s after |
| `RelativeWindow` null | bit-identical | identical (FNV-1a 0x26c10e58607dba57 before and after, 14 settings × 4 rates × mono / stereo) |
| Clean = `vcf` | bit-identical at 1× | identical (176.4 / 192 kHz, every type × poles, drive 0 / 50 %) |
| Self-oscillation level, reso 100 % | −18 … −6 dBFS; Notch fundamental ≥ 30 dB under | passes in Low-pass, Band-pass, High-pass, Peak of both voices; Notch passes with its cap (below) |
| Gated / Free | ≤ −90 dBFS 1 s after; Free steady ±1 dB | passes (80 Hz and 1 kHz, both voices) |
| Mix 50 % / latency | within 0.1 dB, no comb; 0 reported | passes; the dry path's group delay < 0.2 ms at 1 kHz at every rate |
| Sync, slew, slide, contour, accent, quantize, pick, hold, stereo phase, bass keep, envelope level independence, determinism | §9 | passes (tests) |
| gfx-bench `check` | green | 32 / 32 at 44.1 / 48 / 96 / 192 kHz (options below) |
| CPU | ≤ 0.5 µs (Ladder, SVF), ≤ 0.2 (Clean) | **over**: bench 1.1 – 1.5 µs / sample mono at 48 kHz (2.0 – 2.9 stereo frame), probe Ladder 1.39 / SVF 0.86 / Clean 0.54 µs at 48 kHz, 0.78 / 0.53 / 0.36 at 96 kHz, 0.58 / 0.36 / 0.37 at 192 kHz; a loaded machine (load ≈ 11 on 20 threads), to remeasure idle |
| Presets | ±2 dB | −0.2 … +0.2 dB (clean and funk DIs), `level` moved on all 14 (−5 … +3.5 dB) |

**Deviations and why**

- **4× at 44.1 / 48 kHz** (row 2's named fallback; gfx-dsp `OversamplerN`, two half-band stages; the dry share runs
  through a twin cascade's `identity`, skipped after 1,024 silent samples). Rates 88.2 / 96 kHz stay at 2×, and from
  160 kHz 1× (f_i ≥ 176.4 kHz, which keeps the Clean = `vcf` identity there). The control block stays 8 internal
  samples (2 host samples at 4×).
- **Row 2 is read where the filter passes the tone**: a component in dBc is meaningless when the type removes the
  fundamental (High-pass at 15 kHz on a 2.5 kHz sine read +60 dBc on a −90 dBFS fundamental). The bound applies where
  the output fundamental is ≥ −18 dBFS; every case's absolute worst (dBFS) is printed beside it (≤ −104 dBFS at 4×).
- **Notch is capped at 89 % resonance** (`NOTCH_CAP`): its taps cancel the oscillation only in the linear filter;
  saturated, the Ladder's Notch leaked it at −12 dB re Low-pass, against §9's ≥ 30 dB. Under the threshold it never
  sings, as §3.1's help says.
- **The seed noise (10⁻⁶) is added only at an effective resonance ≥ 90 %**, where it is needed to start the
  oscillation; below that it would only lift the silence floor.
- **Clean's coefficients are set once per control block** (8 internal samples), not per sample; `vcf` caches them.
- **`bass_keep`** recombines the LR4 bands (all-pass sum): the lows are dry and mono, and an open filter keeps the low E
  within 0.2 dB; a filter removing the highs leaves the low band alone (−0.58 dB at 41 Hz under 80 Hz, LR4's own
  skirt).
- **gfx-bench options**: `skip_latency` (a resonant filter: the cross-correlation finds its group delay, as for gfx-wah);
  `skip_steps` `restart`, `hold` (gestures); `click_bound_db` −35 (gfx-wah's): the steady signal is a sequence, and a
  step value or `contour` changed mid-render moves one edge's 1 ms sweep (s5 → +48 st: −37 … −41 dB); the edges' own
  −50 dB bound is row 4.
- **`LadderTaps::out` lifts by √(1 + k)** computed as a square root (`LADDER_COMP` ½), not `powf`.
- Voicing (β 3.4, trim 1.7, compensation ½) is at the design's start values: **not frozen by ear** (no listening in
  this session).

**Not done (open)**

- Listening (§9's renders, Ladder against SVF blind, Gated against Free, the core against the reference at drive
  100 %) and freezing the voicing by ear; then re-level the presets.
- CPU: remeasure on an idle machine; if still over, fold the secant divisions into the ladder's solve (one division
  per stage instead of two) and run the host-rate control less often.
- The EXP sideband row, the DI rows of Pick restart (`funk`, `crunch`) and the Steps / LFO-cycle row are not run as
  bench rows (the tests cover one restart per synthetic pick and the grid at 120 BPM).
- Key tracking (v2, Raph's decision).

**What golem-rack must do** (§5.2): add the `seq-filter` type to the catalogue (§5.1, category `filter`) and the
engine table; give it the transport (Beat), as gfx-killswitch has; map the `hold` gesture to a momentary footswitch
(never stored on) and `restart` optionally to a second; the step grid (§5.2) is a proposal shared with gfx-killswitch
and gfx-arp, until then the patterns ship as presets; ask for a log taper on EXP ranges in Hz (`cutoff`). Meters
`step` (0 – 16) and `fc` (Hz) are read-only outputs.

## Review (Fable 5.2, 2026-12-25)

Read for the facts: this document and `proto/` (re-run in spirit: the ladder was re-implemented and
extended), `docs/golem-contract.md`, `docs/design-review.md`, `presets/README.md`, the 2026-11-26 reviews,
gfx-dsp `vcf`, `svf`, `lfo`, `onset`, `oversample`, `transport`, `envelope`, `adaa`, gfx-killswitch's and
gfx-autowah's `lib.rs`, gfx-bench `checks.rs`, `visuals/js/golem-pedals.js`, `visuals/data/{ai,faces,groups}.json`,
`presets/genres.json`, gfx-arp's README and its review (§11: `stepclock`), and the hue / gfx-dsp sections
of the five other designs. Tag **[P]** = measured in this review (numpy under the 3 GB cap, f64, exact
tanh; gfx-dsp's half-band re-implemented from `oversample.rs` and checked: flat within 0.001 dB to 22 kHz,
stop band below −100 dB from 26 kHz at f_i 96 kHz). The scripts are scratch files outside the repo
(`/tmp/claude-1000/s/998855210546/scratchpad/sf/`: `nl.py`, `e1.py` … `e8.py`); the review edits this
file only. No Rust was built or timed: every CPU figure is an estimate.

### Verdict

| | |
|---|---|
| **Verdict** | **Build it.** The idea, the coverage and the parameter set hold. The filter cores as drafted did not: the single lagged solve detuned the self-oscillation by up to 50 cents depending on the cutoff and the rate, the SVF voice had no equation and no prototype, two type formulas were wrong (Ladder Notch 4, SVF Band-pass), and the aliasing claim left the drive stage out. All four are corrected in the body and measured here in numpy; none is measured on Rust code yet, so the order of work (cores first, §2.10) stands |
| **Rivals** | A clock-first filter with 16 editable steps, accents, slides, contour, pick restart and a filter that sings in tune is more than a MuRF (fixed patterns), a Seek-Wah (one value per step) or the modelers' step filters do, and on a par with FilterFreak / Volcano's sequencers for the guitar uses, with the pick restart and the envelope-on-depth blend they do not have. It does not rival them on filter variety (two characters and a clean one against 11 – 21 styles), nor a circuit-level ladder model: the Ladder is Huovilainen's four-tanh model, honest and well known |
| **Main risk** | The voicing, not the maths: the resonance laws, β, the passband compensation and the self-oscillation trims are start values that only the bench and the ear can freeze, and presets must wait for them. Second: `drive` above about 80 % on high notes at 44.1 / 48 kHz sits 5 dB inside the contract's worst-case bar (−70 dBc), with 4× as the fallback |

### Measured [P]

| Question | Result |
|---|---|
| Is the ladder's detuning a function of the cutoff, as §1.5's table shows? | No. A converged solve is flat by −9.8 / −19.6 / −38.6 c at k 4.1 / 4.2 / 4.44 at every cutoff from 220 Hz to 8 kHz (1.5 c less at 8 kHz, 3.3 c less at 12 kHz: the trapezoid's own). The table's spread is the draft solver's one-sample lag: its pitch error grows with fc / f_i (k 4.44, f_i 96 kHz: +8 c at 1 kHz, +26 c at 4 kHz, +47 c at 12 kHz; 4 kHz at 192 kHz reads as 2 kHz at 96 kHz). "The same figures at 48, 88.2 and 96 kHz" was not so |
| Does one corrector pass fix it? | Yes: within 0.3 c of the converged solve from 220 Hz to 8 kHz, amplitude identical (y₄ 0.110 / 0.156). Reusing the corrector's gains as the next predictor (5 tanh per sample, not 10) gives the same figures |
| Harmonics against a converged solve at 384 kHz (220 Hz and 1.2 kHz sines, −6 and 0 dBFS, reso 50 / 85 %, drive 0 / 100 %, cutoff 1× and 2×) | Predictor alone: within 1.0 dB (worst on the third). With the corrector: 0.1 dB on the third, 0.4 on the fifth, 0.8 on the seventh (the last two are the 96 kHz grid, common to both) |
| Tuning column, Ladder, 91 … 100 % | −4.7, −9.2, −13.5, −17.6, −21.5, −25.3, −28.9, −32.4, −35.7, −38.9 c; y₄ from 0.054 to 0.156 |
| The SVF as now specified (saturating damping) | Threshold at 90 % exactly. With the corrector: −0.2 / −1.8 / −4.7 c at 92 / 96 / 100 %, the same from 110 Hz to 4 kHz; level 0.68 / β. Without it: +29 c at 4 kHz and +62 c at 8 kHz at 100 %. Bounded under ±4-octave cutoff jumps at 100 Hz, `reso` jumps and +12 dBFS noise |
| Aliasing of the ladder alone, real half-band (the §1.5 cases, 2.5 kHz) | 48 kHz: 1× −44 … −117 dBc, 2× −98 … −117. 44.1 kHz, LP4 3 kHz, +12 dBFS in: 1× −41, 2× −87. The draft's conclusion holds for the ladder |
| Aliasing of the `drive` stage (ADAA1 tanh, sine at −6 dBFS, aliases below 20 kHz), 1× / 2× / 4× | 1,235 Hz: +24 dB −53 / ≤ −116 / ≤ −116 (48 kHz), −50 / ≤ −116 / ≤ −116 (44.1); +30 dB −40 / −82 / ≤ −116 and −38 / −76 / ≤ −116. 2.5 kHz: +24 dB −39 / −74 / −114 and −34 / −72 / −112; +30 dB −33 / **−54** / −93 and −29 / **−53** / −87. 3.5 kHz at 44.1 kHz: +24 dB −59 at 2×, +30 dB −47. With the ladder behind it (LP4 15 kHz, HP4 1 kHz, k 3.8, 48 kHz, 2×): +24 dB −70 / −72 at 2.5 kHz; +30 dB −46 / −51 |
| A 1.2 kHz test tone at 48 kHz | Reads −117 dBc at any drive and factor: 48,000 / 1,200 = 40, every alias lands on a harmonic. The bench must use a tone that does not divide the rate (1,235 Hz here) |
| The half-band's group delay at 48 kHz | 0.074 ms at 1 kHz, 0.092 at 10 kHz, 0.13 at 15 kHz, 0.20 at 19 kHz: the bench's "< 0.2 ms at 1 kHz" holds |
| Step edges at 89 %, Low-pass, 400 Hz ↔ 3.2 kHz every 9.4 ms on a sawtooth | Energy at 9 – 20 kHz re the total: −48 dB with no floor, −61 dB at 0.25 ms, **−69 dB at 1 ms**, −71 dB at 2 ms, −74 dB at 5 ms. The 1 ms floor is where the curve flattens. A TPT core keeps its states through a cutoff change: what is left is the resonance's own ping at the new pitch |
| Self-oscillation level per type (from the tap gains at fc and y₄ 0.156) | Ladder: Low-pass −9 dBFS with its compensation, High-pass −16, Band-pass −4 and Peak −3 before the trim (−9 and −8 after), Notch: nothing at the fundamental. SVF at β 3: Low-pass and High-pass −13, Band-pass and Peak −7 |
| Gated tail | At the draft's k ≤ 3.9 the ring falls 60 dB in 2.2 s at 80 Hz and 0.8 s at 220 Hz; at k ≤ 3.5, 0.42 s and 0.15 s |
| Presets | All 14 pass the rules that can be checked without the plugin (lengths, genre and sub-genre ids, tags, one default per (type, inst), the masks against their notes) |
| Hue `#e6ff00` | ΔE\*ab (CIE76) 37 from gfx-glitch, 40 from gfx-ringmod, 56 from utility amber (the draft's figures), 78 from gfx-arp's mint, further from gfx-suppressor's orange and gfx-upright's ebony. Rune `#005a6a` on it: 7.0 : 1 |

### Errors corrected in the body

| # | What | Why |
|---|---|---|
| 1 | **§2.2: the solve is a predictor and one corrector pass**; §1.5 item 2 and the status line restated | The lagged pass alone puts the self-oscillation +8 … +47 c off, by an amount that changes with cutoff and rate; the 2-D table the draft planned would have hidden it, at the price of a per-rate bench grid. With the corrector the error is the ladder's own |
| 2 | **§2.4: the tuning table is one column per voice** (start values given), not c(k, fc / f_i) on 12 frequencies | Row 1 of the measurements. The gate checks that it stays one column |
| 3 | **§2.2 SVF: the non-linearity is written down** (R_eff = 1 − (reso / 90 %)·T(β·bp)), with its level, tuning and stability figures | "A saturator in the band-pass integrator … through tanh" could not be coded, and an SVF with R < 0 and only slew-limiting integrators is not obviously bounded. This one is, by construction |
| 4 | **SVF Band-pass = 2·bp**, Notch = x − 2·max(R, 0)·bp | The draft's 2R·bp is silent at R = 0, the self-oscillation threshold, and inverted above it: the Band-pass could not sing and lost its resonance as `reso` rose |
| 5 | **Ladder Notch 4 = (1, −4, 8, −8, 4)**, Notch 2 written as its vector | HP4 + LP4 = (s⁴ + 1) / (1 + s)⁴ has its zeros off the axis: −6 dB at fc, no notch |
| 6 | **Ladder Peak = x + (k / 4)·BP** | "u + BP·p" inherits the loop's (1 + k) loss at DC (a low shelf cut, not a bell), and p = 1 gives +6 dB at 0 %. The corrected law is flat at 0 % and the same 1 / (1 − reso / 90 %) as the SVF's |
| 7 | Passband compensation: +7.4 dB at 100 %, on Low-pass and Notch only; **self-oscillation trim** on Band-pass and Peak | (1 + 4.44)^0.5 is 7.4 dB, not 3.6; applied to every type it lifted High-pass and Band-pass for a loss they do not have; Band-pass and Peak sang at −4 / −3 dBFS against the bench's −6 |
| 8 | **`drive` 0 – +24 dB** (was +30) | The aliasing rows above. +24 dB is gfx-autowah's and `vcf`'s range; the ladder's own tanh adds its colour after it |
| 9 | **Every voice runs at the internal rate; one dry path** | "Clean never oversamples, so its dry path is direct" made the dry jump by the half-band's group delay inside the 20 ms `voice` crossfade (a comb at `mix` < 100 %), and left Clean's drive at 1× (−53 dBc at +24 dB). `bass_keep`'s lows go through the same `identity` |
| 10 | Clean: `vcf` has three types and a resonant Band-pass (gain Q); Notch and Peak are an `svf` beside it | "Notch and Peak come from svf" and "Clean = vcf bit-identical, every type" could not both hold; the bench row "BP 0 dB at reso 0" is false for `vcf` (−6 dB) |
| 11 | **Gated: k ≤ 3.5, R ≥ 0.06** when closed | The bench asked for −90 dBFS after 1 s; k ≤ 3.9 needs 2.9 s at 80 Hz |
| 12 | Contour: accent adds 24 st · `accent_depth` / 100 | The formula gave +4 octaves, the parameter's help +2 |
| 13 | Pick detector: gfx-dsp `onset::Pick` is gfx-swell's (slope test), set with gfx-killswitch's `sens` mapping; it is not "gfx-killswitch's detector taken from onset::Pick" | gfx-killswitch's is inline in its crate and has not moved (code read) |
| 14 | Envelope follower: 120 Hz high-pass, the 1.5 s slow level frozen under −70 dB and starting at −40 dB, the caller's coefficients; API proposed | gfx-autowah's code, which the byte-identical move must keep. The draft said 100 Hz and gave no state |
| 15 | LFO Square: `lfo`'s tanh-rounded square; `shape_value` covers the stateless shapes only | There are no "2 ms edges" in `lfo`; `value_at` is a method that reads the Random shape's state |
| 16 | `depends`: only `s1` … `s16` → Sequence | `pattern` and `accent` fire the contour and the S&H draws in every source; greying them outside Sequence was wrong |
| 17 | Gate row 4 and the bench's click row: gfx-bench's measure and its −50 dB bound | "The bound gfx-killswitch uses for its edges" does not exist |
| 18 | Gate row 2: 1,235 Hz, aliases below 20 kHz, the drive stage in | See the 1.2 kHz row above; and at 44.1 kHz a 2.5 kHz tone's ninth harmonic falls in the half-band's transition band and returns at 21.6 kHz at −38 dBc whatever the factor, which is not a fault to chase |
| 19 | Preset `acid-sixteenths`: `slide` 8324 → 4162; `step-funk-eighths` → `step-funk-eight` (its steps are sixteenths; ids are permanent); two Sequence presets now write their steps; `hollow-notch-stereo`: the right channel is ahead | The slide bit's new place; presets/README's rules |
| 20 | CPU: Ladder ≈ 0.2 µs, SVF ≈ 0.13, Clean ≈ 0.1 (estimates) | Two solves, the dry's `identity`, Clean at the internal rate. Still "light" |

Checked and left as written: the survey and its tags (not re-fetched); TPT prewarping and the threshold at
k = 4 (re-measured); the other tap vectors (HP2, HP4, BP2, BP4: unity at fc verified by algebra); the 2× /
1× split at 80 kHz; zero reported latency; the seed noise; `sing` Gated / Free; the cutoff law in the log
domain; the one-clock rule for the LFO; rests that hold; linear ranges, real units, IntParam masks, no
mode-dependent default, shared ids, `setup_only`, 1 / 1 first, no side chain; the catalogue entry, the
ai.json draft against its schema (purpose 141 characters, positions and classes valid), faces and groups
against their files' forms; the motif, the glyph; the hue.

### Gaps added

- The time the filter takes to sing (§2.4): a ladder at 91 – 93 % needs over a second from a quiet note.
  Presets that sing sit at 94 % or more, and the SVF is four times faster.
- Notch does not sing, in either voice, and Notch / Peak are 2-pole outside the Ladder: said in the helps.
- The SVF's resonance compresses with level (its bound and its character): said in §2.2, to be heard on the
  bench before the law is frozen.
- Stereo in Random and Walk: a second `StepOrder` and S&H generator for the right channel, same seeds.
- `restart`, `steps` and `swing` latching, and the one live-edit exception, in §2.7.

### Decisions (they override the body where an older sentence survives)

- **D1. Solver**: secant gains, a predictor and one corrector pass, in both voices; no iteration, no
  Newton (question 1). The 1 dB bar on harmonics is kept and met with margin.
- **D2. Tuning**: one column per voice over `reso`; the bench refits it on the coded core.
- **D3. Tap vectors and laws** as §2.2 now reads (question 2). **Resonance laws stay linear in k and R**
  (question 3): they are the hardware's, the top 10 % is where the SVF goes from Q 4.5 to self-oscillation,
  and `reso`'s smoother and slew carry the 7-bit steps. Frozen by ear before any preset is levelled.
- **D4. `drive` tops at +24 dB**; all voices at the internal rate.
- **D5. One clock for every source, no second LFO** in v1 (question 4): a second LFO is gfx-phaser or
  gfx-tremolo after it. **A `pattern` bit off is a rest that holds** (question 5): agreed, the gate is
  gfx-killswitch's.
- **D6. Ids** (with gfx-arp's review): `pattern` the firing mask, `s1` … `s16`, `order` with `stepclock`'s
  six options in its order, `hold` the only gesture, `restart` a plain bool as on gfx-killswitch,
  **`slew`** for the glide in % of a step (`glide` is in ms in gfx-pitch and gfx-arp), **`slide` on the
  outgoing step**. `accent_depth` stays a % of contour here and dB there, on purpose (gfx-arp's review).

### The gate

Tightened; §2.10 carries it. Before the plugin: rows 1 (harmonics, and the untabled pitch against the
reference), 2 (aliasing with the drive stage, the tones above), 3 (the table, and that it is one column)
and 5 (SVF stability) on the gfx-dsp cores; `stepclock` through gfx-killswitch's byte-identical move
(gfx-arp's G2); gfx-autowah's byte-identical move onto `envelope::RelativeWindow`, or a copy if the null
fails. With the plugin: row 4 and the level rows. Fallbacks: a second corrector pass; 4× at 44.1 / 48 kHz;
a 2 ms floor.

### Cross-cutting

- **Step clock**: aligned to gfx-arp's `gfx_dsp::stepclock` as its README §11 gives it (`StepClock`,
  `Tick`, `locate`, `rc`, `StepOrder`). It is not wrong for this pedal and nothing more is asked of it:
  p = `Tick::steps_f`, the LFO phase is p / N (unswung), the right channel calls `locate` at
  p + N·φ / 360 and owns a second `StepOrder`. `stepseq` is gone; what a step does stays in this crate.
- **Conventions** now equal across gfx-killswitch, gfx-arp and this pedal: `pattern` (1 – 65,535, bit 0 =
  step 1), `accent`, `steps` 1 – 16, `swing` 0 – 75 %, `trigger` Engage · Pick · Beat first, `sens`,
  `restart`, `sync`'s contract list, `order`, `s1` … `s16`, `hold`, the `step` meter. Different on purpose:
  `rate` from 0.1 Hz here; `trigger`'s default; `slide` (a glide) against `ties` (a legato).
- **`onset::Pick`**: both designs called it gfx-killswitch's detector; it is gfx-swell's. Same settings in
  both pedals (gfx-arp's review says the same).
- **New gfx-dsp modules**: `nlfilter` duplicates nothing (`vcf` is linear, gfx-crusher's `Proto::ladder` a
  fixed linear prototype, `circuit_nl` a circuit solver); no other new design proposes a filter core
  (`vowel` is gfx-talkbox's formant bank, which this pedal leaves alone). `envelope::RelativeWindow` is a
  move, not a new follower; gfx-leveler's `loudness` and gfx-dyneq's detectors are other quantities.
- **Hue**: `#e6ff00` kept, no collision with the six.
- **Step grid**: one Designer widget for three pedals; here a float column and Fire / Accent / Slide rows.

### Recommendations for Raph

| # | Question | Recommendation |
|---|---|---|
| 6 | Name | **Keep "Seq Filter"**, block `seq-filter`: half its sources are not steps (LFO, random, Off), and "sequenced" is what sets it apart from the auto-wah |
| 7 | A pattern selector on the face | **No, presets carry the patterns** (the contract's rule, and `pattern` is the mask's id). If players miss it, append later a `figure` enum as gfx-arp's, first option Custom, so nothing moves |
| 8 | Step grid in golem's Designer | **Ask golem-rack now**: three pedals share it and this one is poor without it (16 sliders and three integers in a list) |
| 9 | Key tracking | **v2**, appended as a `source` or an `env_dest` option |
| 10 | Hue | **Keep `#e6ff00`** |
| 11 | Default `trigger` Beat | **Keep**: it is Engage when nothing plays and on the grid when golem plays a track |
| new | `drive`'s top | **+24 dB** as now written; +30 dB only with 4× oversampling (about +0.15 µs) |
| new | `cutoff` on the expression pedal | It is linear in Hz like gfx-polysynth's: half-travel between 200 Hz and 4 kHz is 2.1 kHz, not a wah's feel. **Ask golem-rack for a log taper on EXP ranges in Hz** (golem's business by the contract) rather than a second cutoff parameter in semitones |

### What remains open

| Point | Owner |
|---|---|
| The cores on Rust code: every [P] figure re-measured with the rational tanh, f32 audio and `tan_fast`; the tuning columns refitted | golem-fx, first task |
| The voicing, by ear, then frozen: resonance laws, β (start 3.4), the Low-pass compensation exponent, the Band-pass / Peak trim (start 1.7), the Gated caps and times | golem-fx (bench), the maintainer (ear) |
| `drive` 80 – 100 % on notes above 2.5 kHz at 44.1 / 48 kHz: −70 … −74 dBc measured in numpy, the contract's worst-case bar is −65; 4× if the coded stage falls short | golem-fx |
| CPU: nothing was timed | golem-fx |
| `stepclock` and `RelativeWindow`: two byte-identical moves, each its own commit and null | golem-fx, with gfx-arp |
| Step-grid widget; EXP taper for Hz ranges; block `seq-filter`, category `filter`, 1 / 1 first; the catalogue `color` (the draft's `#c8dc00` is a dimmer tile colour than the pedal's hue) | golem-rack |
| References are all `verified: false`; the survey's [U] and "search summary only" rows were not re-read | The maintainer, before any ref is promoted |
| The review's scripts are scratch files; copy them into `proto/` if they are to be kept | The coordinator |
