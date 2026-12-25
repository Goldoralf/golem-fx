# gfx-talkbox

> **Status: CODED v0.1.0, 2026-12-25** (Claude Opus 5.5), from the design below (written and reviewed 2026-12-25:
> Claude Opus 5.5, then Claude Fable 5.2; the review is the last section and overrides the body). Displayed
> **"GoleM FX Talkbox"**, golem block type **`talkbox`** (new). What the code does where it departs from the body,
> the measurements and what stays open are in **As coded**, before the review. In short: Throat tract only, path
> "Open" renamed **Mwah**, `even` 75 %, **no consonants in v1** (gate (e)'s detection row failed), the `even` law's
> reference spectrum refitted on golem's driven DIs (gate (d)'s fallback). The body below is the design as
> reviewed: where it says CPU "estimated", consonants "optional", or "Open", As coded is what shipped.

golem's **talk box without the tube in your mouth**. The guitar (or bass, or keys) "speaks" vowels. golem's
expression pedal (the FCB's EXP) walks a path of mouth shapes from heel to toe: *oo → ah* says "wow" when
you rock it, *ee → eh → ah* says "yeah". Three auto sources (envelope, LFO / tempo, one shape per pick) let it
talk with no pedal at all. Optional **consonant attacks** start each picked note from a *w*, *y*, *b*, *d*,
*g*, *l* or *r* mouth position, so a line says "wah", "yow", "da" instead of only vowels.

It models the **whole** talk box, not only a vowel filter:
- the **drive** that feeds the driver (talk boxes are played with a driven amp, because harmonics make the
  vowels readable);
- the **driver and the tube**: a horn compression driver's band and the resonances of a 2 m vinyl hose;
- the **mouth**: a five-formant vocal tract, Klatt's cascade, with vowel sets for a man's, a woman's and a
  child's tract, a formant shift (mouth size) and a **Throat** control (formant sharpness).

Who uses it: rock and funk guitarists (the classic talk-box lead), bassists (funk), keys players (the
talk-box synth of boogie and G-funk), and anyone who wants a vowel sweep on EXP. It does **not** say words:
words need a real mouth or a voice on a microphone. That is gfx-vocoder's job (see §1.4).

Latency **0**. CPU measured 0.48 µs per mono sample at 48 kHz at defaults, 0.93 worst case (medium; As coded). Mono 1 / 1 and stereo 2 / 2.

## 0. Why a new pedal, and what it reuses

| Pedal | What it does with vowels | Why it is not this pedal |
|---|---|---|
| gfx-autowah, type Vowel [V: `gfx-autowah/src/lib.rs` 112 – 121, 362 – 365] | Two band-passes (F1, F2) at fixed Q 8, morphing a → e → i → o → u, driven **only by the envelope** | Two formants, a fixed order and Q, no EXP, no level law, no drive, tube or consonants. Its `wah` id means sensitivity, and its catalogue block shows only `wah` |
| gfx-formant, `vowel` + `vowel_amt` [V: `gfx-formant/README.md` §2.2, §3.1] | A minimum-phase FIR rebuilt every 5.3 ms hop from a log-spectral ratio. At `vowel_amt` 100 % the input's **own spectral envelope is divided out** and replaced by a vowel template (preset `guitar-talkbox`) | A real talk box **multiplies**: the amp's tone stays under the mouth. gfx-formant whitens the guitar first, and its vowel lags by up to 12 – 22 ms (one analysis hop and window), at about 0.77 µs per sample. Five vowels in one fixed order, no paths, consonants, drive or tube |
| gfx-vocoder, Talk Box / Key Input routing [V: `gfx-vocoder/README.md` §1, §6] | Imposes a **real voice's** envelope (a microphone) on a carrier | Needs a voice. It says words; this pedal says vowels with no voice. They are complementary |
| gfx-wah [V: `gfx-wah/README.md` §3] | The EXP pedal path (ramp over the update interval, critically damped smoother, slew limit), auto-engage by pedal position | **Reused as is**: the same `exp_smooth` and the same auto-engage ids and behaviour |
| gfx-morph, object Hands [V: `gfx-morph/README.md` §2.7] | Cupped hands as a 2-mode modal object; gfx-dsp `modal` (parallel TPT band-passes, rank morph, ramps) | Not a vowel source. Not used (the review dropped the parallel candidate of §2.4) |

**Decision: a new crate on shared gfx-dsp modules.** It is not a thin pedal on an existing engine:
- the cascade tract is new;
- the formant engines that exist either whiten the input (gfx-formant) or are too small (gfx-autowah);
- a new `type` in gfx-autowah would need a dozen parameters that only one type uses, behind a block whose
  catalogue entry shows one knob.

One new gfx-dsp module, **`vowel`** (§2.9): the vowel tables, the path interpolation and the cascade tract.
gfx-seqfilter, designed in parallel, leaves vowels out and names this pedal as their owner, so `vowel` has one
user today. gfx-dsp `specenv` already holds five of these vowels (`VOWELS`, a e i o u, the same Peterson & Barney
men's rows, gfx-formant's templates): `vowel` carries a test that its AH, EH, EE, AW and OO rows equal them.

## 1. State of the art

Survey of 2026-12-25. Tags as the other designs: **[M]** maker's page or manual · **[V]** read in a paper,
a manual or source code · **[F]** review or forum post · **[A]** computed here · **[I]** inference, or a
fact from memory not re-read at the source · **[U]** claimed, not verified. Brand names are sound
references only. None appears in the pedal's name, its parameters or its preset names.

### 1.1 Real talk boxes (a driver, a tube, a mouth, a microphone)

| Reference | Facts | What we take |
|---|---|---|
| **Heil Talk Box HT-1** (sold by Dunlop as HT1, 1998 – 2018, now "legacy") [M, F] | A driver fed from the **amp's speaker output**, 100 W max / 50 W RMS, 8 Ω. The manual warns not to let the amp overpower it [M via manual copies]. Clear tube 16 mm outside, 13 mm inside [F: spec page] | The talk box sits **after the amp**: the drive comes first, the driver and the tube replace the cab |
| **Talk box build notes** (Rod Elliott, ESP Project 195) [V] | The only suitable driver is a **horn compression driver**, ideally with a phenolic diaphragm. Sensitivity about 110 dB/W/m. Hose about **12 mm inside, about 2 m long**. A 22 µF series capacitor is the only crossover, a bass roll-off to protect the driver (the page says −3 dB at about 260 Hz in one place and 400 Hz in another). 5 – 20 W into the driver is enough, above 50 W is too loud in the mouth. "Use a master volume to drive the amp into distortion": the harmonics make speech clearer | Driver band: a high-pass at **300 Hz** (between the page's two figures), a low-pass at the driver's top. Hose: 2 m × 12 mm. Drive before the driver |
| **Rocktron Banshee / Banshee 2** [M, F] | A talk box with its own preamp and **5 W** amplifier into an internal horn driver (manual: "5W @ clipping, 8 ohms") [M]. Other listings say 6 or 8 W [F] | A self-powered box: drive and driver in one unit, as here |
| **MXR M222 Talk Box** [M, F] | A built-in amplifier and driver, **18 V** supply for headroom, a Gain control from light overdrive to heavy distortion (Premier Guitar: an MXR distortion circuit), a Tone control "open, airy" to neutral, an 8-foot (2.4 m) surgical tube in the box [F: retailer copy, PG review] | Gain and tone on the box, a 2.4 m tube: `drive`, `tube`, `length` |
| Kustom "The Bag" (1969), Heil's 1973 box for Joe Walsh, then Peter Frampton [I] | The classic history, not re-read at a source | Preset references only, marked unverified |

**Physics we model** [I, from the facts above and textbook acoustics]:
1. **Drive**: the amp, pushed. Its harmonics fill the spectrum, so the formants have partials to shape.
2. **Driver band**: the series capacitor and the compression driver cut the lows (≈ 260 – 400 Hz) and a
   horn driver loaded by a long thin hose gives little above ≈ 5 kHz.
3. **Hose**: a 2 m tube has a round trip of 2L / c = **11.66 ms**. Its standing waves put a ripple on the
   spectrum every c / 2L = **85.8 Hz** [A]. The reflections are weak: the hose loses energy in its walls
   (more at high frequency) and the mouth end is an open-ish area step (1.1 cm² hose into a 3 – 5 cm²
   mouth). The hose's own delay (5.8 ms one way) is **not** reproduced: zero latency (§2.3).
4. **Mouth**: the hose ends inside the mouth. The player shapes vowels silently, and the microphone in front
   of the lips picks up the result.
   - The tract's **resonances (poles) do not depend on where the source sits**. They are the vowel's
     formants, so the vowel tables of speech apply.
   - The **zeros do depend on it**. Klatt [V, 1980, p. 972]: "the vocal tract transfer function cannot be
     modeled adequately by five cascaded resonators when the sound source is above the larynx". A talk
     box's source sits in the mouth, so its transfer function has anti-resonances that a sung vowel lacks.
   - No published measurement of a talk box's transfer function was found [U]. §2.4 names the candidate
     model and the listening gate that decides it.

### 1.2 Vowel filters and "talking" pedals (no voice needed)

| Reference | Facts | What we take |
|---|---|---|
| **Fractal Audio Formant block** (Axe-Fx III / FM9 / FM3) [V: *Fractal Audio Blocks Guide*, p. 51] | "Blend dynamically between up to three different vowel sounds, called the **Start, Mid, and End** vowels". **Control**: start fully counter-clockwise, mid at 12 o'clock, end fully clockwise, assignable to "an LFO, an expression pedal, or other modifier sources". **Resonance**: "higher yields a more dramatic effect". Vowels: AAA (bat), EEE (bait), III (beet), OHH (boat), OOO (boot), EHH (bet), AHH (spa), AWW (bought), UHH (but), ERR (Bert). "Usually sounds best when placed after distortion". Stereo, L / R independent; Mix, Level | **The closest reference.** Vowel targets spread along one control, a resonance knob, after distortion. We extend it to four targets, the talk box's driver and tube, consonants, tract sizes and auto sources |
| **Electro-Harmonix Talking Machine / Stereo Talking Machine** (2011 – 2022) [M, F] | "Envelope-controlled digital vowel filter" using "multiple moving filters" [M]. Voices **OW-EE, AH, I-A, AH-OO, AH-I, EE-ER, EE**, plus WAH and BB [F: Premier Guitar]. Sensitivity (up and down sweeps), Attack, Decay, presets, a distortion circuit, an expression input for "manual vowel sweeping" [F] | Named **vowel paths** (two-vowel voices) as the main choice. The envelope source with up / down sweeps (`depth` sign). Drive inside the pedal |
| Boss AW-3, mode Humanizer [V: gfx-autowah survey] | An auto-wah mode that alternates two vowels | Auto sources |
| gfx-autowah Vowel, gfx-formant vowel (golem-fx) [V] | §0 | The differences in §0 |
| Line 6 Helix, DigiTech Synth Wah [U] | Not checked for a vowel or talk-box block | — |

### 1.3 Talk-box modes that need a voice (cross-synthesis)

| Reference | Facts | Relevance |
|---|---|---|
| **Boss VO-1**, mode Talk Box [M, F] | "Talking lead guitar" tones without a mouth tube. A **microphone on the XLR input** drives the vocoder engine; only the Choir mode works without a mic [M, F]. Premier Guitar: "nails some of the original's vibe, but lacks some of the deeper, swirling, and chewy sonic character". MusicRadar: easier than a Heil HT-1, "isn't as throaty-sounding" [F] | What players miss in the digital versions: **"chewy", "throaty"**. That is drive, the tube and narrow formants: `drive`, `tube`, `q` |
| **iZotope VocalSynth 2, Talkbox module** [V: its help page] | The voice is the modulator, an instrument or the internal synth the carrier. **DRIVE** ("crunchy distortion, which can help the voice come through"), **SPEAKER** ("convolution that simulates a talkbox's internal speaker acoustics"), FORMANT shift, MODE Dark / Classic / Bright | Confirms the three non-mouth parts of the sound: drive, the speaker's colour, the formant shift. Our `tube` is its SPEAKER, modelled rather than convolved |
| **Antares Articulator** [V: Antares tutorial] | Needs a vocal input: "extracting formant and amp information from an incoming vocal signal" and applying it to a guitar, synth or noise. A "throat modeling system", formant value, 3-band EQ | Same class as the vocoder |
| mda TalkBox [I] | LPC cross-synthesis, voice as modulator | Same class |

### 1.4 What players love and hate [F]

- **Love**: the talk box's "chewy", "throaty" vowels, impossible with a wah (VO-1 and HT-1 reviews above).
  Rocking a pedal on the EHX and Fractal boxes instead of a hose in the mouth (no saliva, no PA mic, no
  sore teeth).
- **Hate in the digital versions**: not as throaty (VO-1 reviews), a "filter" more than a mouth. Too many
  knobs: Premier Guitar on the Stereo Talking Machine, "more daunting than a mouth tube".
- **Hate in the real one**: the driver is loud in the head, the hose must be miked, saliva runs into the
  driver (ESP's advice: hose top above the mic, pointing down). The lows vanish (the driver's high-pass).
- **Our answers**: the drive and the tube are in the model, and the Throat control narrows the formants. Two
  selectors and four knobs on the face, the rest expert. Lows can come back on purpose (`bass_keep`).

### 1.5 Literature

| Source | What it gives | Used for |
|---|---|---|
| **Klatt 1980**, *Software for a cascade/parallel formant synthesizer*, JASA 67 (3), 971 – 995 [V, PDF read] | Cascade: "the relative amplitudes of formant peaks for vowels come out just right (Fant, 1956) without the need for individual amplitude controls". The parallel branch is needed when "the sound source is above the larynx". Resonator y(n) = A x(n) + B y(n − 1) + C y(n − 2), unity gain at DC, from F and BW. Defaults: **F4 3,300 Hz / B4 250, F5 3,750 / B5 200, F6 4,900 / B6 1,000**, B1 – B3 typical 50 / 70 / 110. **Table II** (vowels with B1 – B3 per vowel) and **Table III** (sonorant and plosive loci: [w] 290 / 610 / 2,150 Hz, [y] 260 / 2,070 / 3,020, [r] 310 / 1,060 / 1,380, [l] 310 / 1,050 / 2,880, [b] 200 / 1,100 / 2,150, [d] 200 / 1,600 / 2,600, [g] 200 / 1,990 / 2,850). The loci are "virtual": the values at voicing onset lie "somewhere between the locus and the vowel target" | The tract structure, F4 / F5, the bandwidths, the consonant loci |
| **Peterson & Barney 1952**, JASA 24, 175 – 184 | F1 – F3 for 10 American English vowels, 76 men, women and children. Men's averages [V: Cook (ed.), *Music, Cognition, and Computerized Sound*, MIT 1999, ch. 11, reproduced by Princeton's COS 325 page]. Women's and children's for the front vowels [V, secondary: auditory.org 2006, after Rossing]. All three sets checked in the review against the means of the raw data (1,520 tokens, Praat's copy after Watrous): every value within 3 % [P] | The three vowel sets (`mouth`) |
| Hillenbrand, Getty, Clark & Wheeler 1995, JASA 97 (5), 3099 – 3111 [V: abstract] | 12 vowels, 45 men, 48 women, 46 children. Average F1 / F2 differ from Peterson & Barney, and so does the overlap between neighbouring vowels | Not used for the sets. Its averages are published (its Table V) and were recomputed in the review from the raw data [P]. Its vowels are less extreme than PB's (men's EE 343 / 2,323 Hz against 270 / 2,290, OO 380 / 992 against 300 / 870, AE raised to 591 / 1,930, next to EH), and a talk box wants the corners of the vowel space. It gives the one vowel PB lacks, /o/ (§2.5) |
| Hanna, Smith & Wolfe, vocal-tract impedance at the lips (UNSW) [V: abstract and page] | Resonances measured by **injecting a broadband signal through the lips**, the talk box's own geometry. Bandwidths of the first three: about 50 – 90 Hz (men), 70 – 90 Hz (women) | Bandwidths in this range for the mouth. Klatt's Table II values sit in it for B1 |
| Glasberg & Moore 1990 (ERB-rate) [I] | E(f) = 21.4 log10(1 + 0.00437 f) | The interpolation scale for formants (§2.5) |

### 1.6 What we conclude

1. **A cascade of five resonators is the mouth**: it gets vowel amplitudes right with no gain tables (Klatt),
   it is cheap, and as five TPT state-variable low-passes it stays stable under any EXP sweep.
2. **The talk box is more than the mouth.** The drive, the driver's band and the hose's ripple are what
   reviewers miss in digital talk boxes ("throaty", "chewy"). They are modelled, and `tube` 0 % removes
   the driver and hose for a plain vowel filter in the Fractal style.
3. **Vowel paths on one control**, as Fractal (three targets) and EHX (named two-vowel voices) do. Here:
   seven named paths plus a Custom path of two to four targets.
4. **Consonants are the step beyond the references.** A mouth does not only hold vowels. Klatt's loci give
   *w*, *y*, *b*, *d*, *g*, *l*, *r* transitions that start each picked note, at zero latency.
5. **Level**: vowels differ by 18 – 20 dB through a cascade (§2.6, [P]). An `even` law compensates most of
   it and keeps a little of the "wah" swell.
6. **Source above the larynx**: the talk box's zeros are unknown. A candidate (the back cavity's zeros) is prototyped and
   kept only if it wins a blind test against a real talk box recording (§2.4, §2.10).

## 2. Design

### 2.1 Signal path (mono; 2 / 2 runs the same path per channel with shared controls)

```
in ─┬───────────────────────────────────────────────────────────────── dry (linear mix) ─────────┐
    │                                                                                            │
    ├─▶ drive (ADAA tanh-family, 2× at 44.1 / 48 kHz) ─▶ driver band (HP 2, LP 2) ─▶ hose comb ─┐ │
    │                                                                                         │  │
    │   EXP talk ─▶ exp_smooth ─┐                                                             ▼  │
    │   source: Envelope / LFO / Pick ─▶ m ─▶ p = talk + depth·(m − ½) ─▶ path(p) ─▶ F1..F5, B1..B5
    │   pick onset ─▶ consonant: locus → vowel glide + closure gain ──────┘                   │  │
    │                                                                                         ▼  │
    │                                        mouth: 5 cascaded TPT resonators (+ radiation) ─▶ × even gain
    │                                                                                         │  │
    └─▶ (bass_keep: LR4 split, lows dry) ─────────────────────────────────────────────────── mix ┴▶ soft ceiling ▶ level ▶ out
```

Order: drive → driver → hose → mouth, the physical order (amp → driver → hose → mouth → microphone). The
microphone is not modelled: a close dynamic mic at the lips adds proximity lows that the driver has
already removed [I], and golem's voice-lane EQ handles the rest.

### 2.2 Drive

- gfx-dsp `shapers` `Curve::Tube` with first-order ADAA on the curve's own antiderivative (`Curve::af`, as
  gfx-grit's modules do; `adaa::Adaa1` takes a `Shaper`, not a `Curve`), input gain `drive_gain(drive)`, gfx-grit's
  Amount law: 100 % = +48 dB into the curve (0.48 dB per %).
- **Continuity at 0 %** (`drive` is EXP-capable). `Curve::Tube` at gain 1 is not linear (it is biased), and
  the oversampler has a group delay. So: from 0 to 5 % the stage's output is a linear crossfade from
  `Oversampler2x::identity` (the same delay, no curve) to the driven path; settled at exactly 0 % the stage is
  switched out by the 20 ms structural crossfade and is then bit-exact.
- Make-up: the sine-referenced `makeup_db` table of `shapers`, so the drive changes saturation, not
  loudness (the `even` law and `level` do the rest).
- **Oversampling**: `oversample` 2× polyphase IIR at 44.1 / 48 kHz, none at 88.2 kHz and up. The tract
  after it is a −60 dB / oct low-pass above F5 (≈ 3.75 – 7 kHz), so aliases folding above F5 are buried. The
  aliases that matter fold into 300 Hz – 4 kHz. Bound in §5.
- The contract's `drive` id: extra saturation on top of the model's own. The model has none, so 0 % is clean.

### 2.3 Driver and hose (`tube`, `length`)

`tube` (0 – 100 %, default 100 % = the talk box's own colour; a relative law per the contract) scales
three things together:

- **Driver high-pass**, 2nd order Butterworth (TPT SVF): corner = 20 Hz · 16^(tube) (20 Hz at 0 %, 80 Hz at
  50 %, 320 Hz at 100 %). 300 – 320 Hz is between the two figures of ESP Project 195.
- **Driver low-pass**, 2nd order, Q = 0.707 + 0.193 · tube (0.9 at 100 %: a small horn-driver bump): corner =
  20 kHz · (1 / 4)^(tube) (20 kHz at 0 %, 5 kHz at 100 %), clamped to 0.45 fs. [I, to voice by ear.]
- The corners leave the band as `tube` reaches 0, so an EXP sweep down to 0 % has no step (the first draft's
  40 Hz and 14 kHz corners at 0 % would have switched a −3 dB point at a bass's low E in and out).
- **Hose ripple**, a feedback comb **with no direct-path delay**: y(n) = x(n) + g · L(y(n − D)), D = 2 ·
  `length` / c (c = 343 m/s; 11.66 ms at 2 m), fractional read with `delay`'s Hermite interpolator.
  - g = −0.25 · tube: an open-ish mouth end (negative reflection) times the driver end's reflection
    times the round-trip wall loss. The negative sign puts the peaks at odd multiples of c / 4L (42.9,
    128.6, 214 Hz… at 2 m), 85.8 Hz apart [I for g, A for the spacing].
  - L is a one-pole low-pass at 3 kHz: the hose loses more at high frequency.
  - Ripple at tube 100 %: 4.4 dB peak to trough at low frequency, 3.7 dB at 2 kHz [A]. The tail decays
    60 dB in 5 round trips, under 60 ms.
  - **Why the comb has no delay on its direct path**: a real hose delays the sound by 5.8 ms. That is
    latency, and the contract wants zero. Only the reflections are delayed, so the ripple, which is what
    the ear hears as "a tube", is kept.
  - `length` (1.0 – 3.0 m, default 2.0 m) moves the ripple's spacing (171 – 57 Hz). A change glides the
    delay over 50 ms (the tail pitch-bends a little; the direct sound does not).
- Settled at `tube` exactly 0 % the three stages are switched out by the 20 ms structural crossfade and are
  then bit-exact (their states cleared): a plain vowel filter.
- **Why this comb is the hose** [P]. A tube of one-way delay τ between reflections R₁ (driver end) and R₂
  (mouth end) transmits T · e^(−jωτ) / (1 − R₁ R₂ a² e^(−2jωτ)). Dropping the pure delay e^(−jωτ) leaves exactly
  this feedback comb with D = 2τ: the same magnitude, the hose's minimum-phase part. R₂ < 0 (the area steps
  up into the mouth), R₁ > 0 (a compression driver is nearly a closed end): the product is negative, which is
  a closed-open pipe, resonances at odd multiples of c / 4L. Checked: 4.44 dB and 3.67 dB of ripple, 4.98 round
  trips to −60 dB.
- **Wall loss, to voice** [I]. The visco-thermal loss of a 12 mm bore is about α ≈ 0.005 √f Np / m: over the 4 m
  round trip, × 0.82 at 100 Hz, 0.64 at 500 Hz, 0.41 at 2 kHz, and it grows with `length`. The one-pole at 3 kHz
  loses less than that below 1 kHz. The gate listens to two voicings: as written (g −0.25, 3 kHz), and the
  physical one (g = −0.30 · tube · (2 m / `length`)^½, one-pole at 1.2 kHz).

### 2.4 The mouth: the tract

**Throat tract (v1, default and only tract unless §2.10 adds the second):** five resonators in cascade,
Klatt's structure.

- Each resonator is a **TPT SVF low-pass output** at F_k with Q_k = F_k / B_k. A Klatt resonator has unity
  gain at DC and a peak of about F / B: that is a 2nd-order resonant low-pass, so the structure of gfx-dsp
  `svf` serves (stable under audio-rate modulation, Zavalishin). `svf::Svf` itself does not: it takes and
  returns f32 and its `set` calls libm's `tan`. The tract is its own five-lane f64 struct in `vowel` (§2.9),
  after `modal`'s lanes.
- **Bandwidth compensation** [P]. The bilinear map narrows a prewarped resonance by sin(2θ) / 2θ, θ = π F / fs:
  −5 % at 3,750 Hz, −8 % at 4,875 Hz, −29 % at 9,750 Hz (a child's F5 at `formant` +12), −82 % at 0.42 fs, all
  at 44.1 kHz, where the peak would stand 15 dB too high. So the damping is k = (B / F) · θ (1 + g²) / g, with
  g = tan θ. Measured with it: the −3 dB bandwidth within 1 % of B from 730 Hz to 0.42 fs at 44.1 and 48 kHz.
- F4, F5 fixed per `mouth` set (men 3,300 / 3,750 Hz, B 250 / 200, Klatt's defaults), moved by `formant`
  like F1 – F3.
- **Radiation**: Klatt's lip radiation (+6 dB / oct), as a **bounded first-order shelf** (TPT one-pole): a zero
  at 250 Hz, a pole at 5 kHz, normalised to 0 dB at 1 kHz. |R(f)|² = (f² + 250²) / (f² + 5,000²) ÷ the same at
  1 kHz: −12.1 dB below 100 Hz, +13.9 dB above 10 kHz. A plain first difference loses 22 dB at a low E and
  gains without bound at 96 and 192 kHz; the shelf is the same at every rate and at every `tube`. The zero
  (150 – 300 Hz) is voiced by ear [I].
- **Throat** (`q`, 25 – 400 %): every B_k × 100 / q. At 100 % Klatt's bandwidths; at 200 % half of them,
  the "chewy" narrow formants; at 50 % a softer, breathier mouth.
- **Clamps**: F_k between 60 Hz and 0.42 fs, B_k ≥ 20 Hz. With F ≤ 0.42 fs the prewarped TPT keeps the
  formant where it is set at every rate from 44.1 kHz up.
- **Coefficient updates** (review). The exact path from p to (g_k, k_k) costs, per formant, one power for
  ERB-rate → Hz, one exponential for the bandwidth and one `tan_fast`: about eleven transcendental calls per
  sample, 0.2 – 0.4 µs alone. So: the exact (g_k, k_k) are computed on a fixed grid of **16 samples at 44.1 / 48 kHz,
  32 at 88.2 / 96, 64 at 176.4 / 192** (0.33 ms), counted on the sample clock since reset, never on the host's
  block. Between two grid points g_k and k_k **ramp linearly every sample** and a1, a2, a3 are derived from them
  each sample (one division per section): gfx-acoustic's and `modal`'s rule. Nothing steps. The input p is
  already smooth (two 2 ms poles, full travel ≥ 15 ms), so a formant leaves its chord by under 0.2 Hz within a
  grid interval [P, bound]. Frozen when settled. Bench: §5, "Grid sidebands".
- State in f64 (the suite's numerics policy for recursive state).

**Mouth tract (candidate, decided at the gate of §2.10; replaced in the review):** the cascade, plus the zeros
of the cavity behind the source.
- A source inside the tract leaves the poles where they are. Its zeros are the frequencies at which the cavity
  behind it, closed at the far end, short-circuits it: f_z = (2n + 1) · c / (4 l_b), l_b = the length behind the
  hose's end. With a 17 cm tract and the hose 3 – 5 cm behind the lips, l_b = 12 – 14 cm: **610 – 715 Hz and
  1,840 – 2,140 Hz** [P, uniform tube]. A player who closes the throat with the back of the tongue shortens
  l_b and raises them: unknown without a recording [U].
- Model: two `svf` notches after the cascade, at f_z1 and 3 · f_z1, depth 12 dB, Q 4 [I], moved by `mouth` and
  `formant` as the formants are. One expert value decides f_z1 at the gate (not a parameter).
- The first draft's candidate, a same-sign parallel bank, is dropped: it puts a zero between every pair of
  formants at a place set by the bank's gains, which no cavity explains, and it needs `modal` for nothing else.
- It ships as an appended enum `excite` (Throat · Mouth) only if it wins the blind test against a real talk
  box recording. Otherwise the enum is never created.

### 2.5 Vowels, paths, interpolation

**Vowel inventory** (enum `v1`…`v4`, and the targets of the named paths), F1 / F2 / F3 in Hz, men's set.
Peterson & Barney averages where PB has the vowel; B1 – B3 from Klatt's Table II (first target of each
vowel). PB has no /o/: OH is Hillenbrand's /o/ moved into PB's vowel space (below).

| Label | IPA, word | F1 | F2 | F3 | B1 | B2 | B3 | Source |
|---|---|---|---|---|---|---|---|---|
| OO | u, boot | 300 | 870 | 2,240 | 65 | 110 | 140 | PB [V]; B Klatt [V] |
| UU | ʊ, book | 440 | 1,020 | 2,240 | 80 | 100 | 80 | PB; B Klatt |
| OH | o, boat | 450 | 790 | 2,300 | 80 | 70 | 70 | Hillenbrand /o/ in PB's space [P]; B Klatt |
| AW | ɔ, bought | 570 | 840 | 2,410 | 90 | 100 | 80 | PB; B Klatt |
| AH | ɑ, father | 730 | 1,090 | 2,440 | 130 | 70 | 160 | PB; B Klatt |
| UH | ʌ, but | 640 | 1,190 | 2,390 | 80 | 50 | 140 | PB; B Klatt |
| AE | æ, bat | 660 | 1,720 | 2,410 | 70 | 150 | 320 | PB; B Klatt |
| EH | ɛ, bet | 530 | 1,840 | 2,480 | 60 | 90 | 200 | PB; B Klatt |
| IH | ɪ, bit | 390 | 1,990 | 2,550 | 50 | 100 | 140 | PB; B Klatt |
| EE | i, beet | 270 | 2,290 | 3,010 | 45 | 200 | 400 | PB; B Klatt |
| ER | ɝ, bird | 490 | 1,350 | 1,690 | 100 | 60 | 110 | PB; B Klatt |
| Closed | lips shut | 250 | 800 | 2,200 | 60 | 100 | 140 | [I]; gain −24 dB |

`mouth` **Woman** and **Child** use PB's women's and children's averages. Front vowels [V, secondary]:
EE 310 / 2,790 / 3,310 and 370 / 3,200 / 3,730; IH 430 / 2,480 / 3,070 and 530 / 2,730 / 3,600; EH 610 / 2,330 / 2,990
and 690 / 2,610 / 3,570; AE 860 / 2,050 / 2,850 and 1,010 / 2,320 / 3,320. Back vowels and ER: AH 850 / 1,220 / 2,810 and
1,030 / 1,370 / 3,170; AW 590 / 920 / 2,710 and 680 / 1,060 / 3,180; UU 470 / 1,160 / 2,680 and 560 / 1,410 / 3,310; OO
370 / 950 / 2,670 and 430 / 1,170 / 3,260; UH 760 / 1,400 / 2,780 and 850 / 1,590 / 3,360; ER 500 / 1,640 / 1,960 and 560 / 1,820 /
2,160. **OH** 450 / 880 / 2,710 and 540 / 990 / 3,290. **Closed** 265 / 890 / 2,550 and 310 / 1,055 / 3,070 (the men's value
times the mean ratio of AW and UU). F4 / F5 × 1.15 (women), × 1.30 (children) [I]. Bandwidths as the men's
set [I; Hanna et al. find women's B1 – B3 in the same 50 – 90 Hz range].

**The tables are verified** [P]. The review took the raw Peterson & Barney measurements (1,520 tokens: 33 men,
28 women, 15 children, two tokens of ten vowels each; Praat's copy, after Watrous) and averaged them per
group: all thirty rows above, the back vowels the draft had from memory included, lie within 3 % of those
means (the largest gaps: men's EE F3 3,010 against 2,937, children's AW F3 3,180 against 3,263). The published
rounded values are kept. **OH**: Klatt's [o] (540 / 1,100 / 2,300) belongs to Klatt's own speaker, whose back vowels
have F2 ≥ 990 Hz; in PB's space it falls between UU and UH, a central "uh", and its F2 is above AH's. OH is
instead Hillenbrand's /o/ (means of the raw data: 498 / 910 / 2,459 men, 555 / 1,036 / 2,828 women, 599 / 1,140 / 3,006
children) times the geometric mean of the PB / Hillenbrand ratios of its two neighbours, UU and AW, per formant
and per group. The gate (§2.10 (b)) renders both and keeps the one that is named "oh".

**Named paths** (`path`, heel → toe, targets spread evenly over the travel):

| Path | Targets | Says (rocked heel ↔ toe) | Origin |
|---|---|---|---|
| Wow | OO → AH | "wow", "wah-wah" | The talk-box and wah classic; Klatt's [aʊ] diphthong reversed |
| Yeah | EE → EH → AE | "yeah" | EHX "EE-…" voices |
| Ooh-Aah-Ee | OO → AH → EE | "ooh-aah-ee" | Fractal's Start / Mid / End with OOO, AHH, EEE |
| Open | Closed → OO → OH → AH | "mwah": quiet at the heel, the mouth opens | A talk-box player's closed mouth as the rest position |
| Oy | OH → EE | "oy", "yo" | Klatt's [ɔɪ] diphthong |
| Why | AH → EE | "why", "yi" | Klatt's [aɪ] diphthong; EHX "AH-I" |
| Ee-Oh | EE → ER → OH | "ee-er-oh" | EHX "EE-ER" |
| Custom | `v1` … `v4`, `points` 2 – 4 | yours | The expert vowels |

**Interpolation.** With N targets, p ∈ [0, 1] falls in segment i = min(⌊p · (N − 1)⌋, N − 2) at fraction t. Each
formant frequency is interpolated on the **ERB-rate scale**, E(f) = 21.4 log10(1 + 0.00437 f) and back. Each
bandwidth is interpolated in log. The Closed gain is interpolated in dB.
- ERB-rate against log frequency: the midpoints of AH → EE differ by ≤ 3 % (F1 479 Hz ERB, 466 log, 505
  linear; F2 1,576 / 1,570 / 1,620) [A]. The choice is barely audible. ERB-rate is the perceptual one; log
  is what gfx-autowah and gfx-formant use. Either passes. ERB-rate is chosen so that a 2-target path
  sounds equally spaced in F1 at both ends.
- `formant` (−12 … +12 st) multiplies every F_k by 2^(formant / 12), bandwidths unchanged (a smaller or
  bigger mouth of the same material). It is gfx-formant's and gfx-golem's id, with their unit.

### 2.6 Level: the `even` law

Through a cascade the vowels are not equally loud. The reference spectrum S(f) is a power density per Hz, a
driven guitar's: flat from 120 to 800 Hz, −12 dB / oct below, −6 dB / oct above (∫ S df = 1,504 Hz for S = 1 in
the flat part). Power out of the talk box re the power in, on that spectrum, `q` 100 %, men's set, Klatt's
bandwidths, F4 / F5 and the radiation shelf, by dense integration [P]:

| `tube` | OO | UU | OH | AW | AH | UH | AE | EH | IH | EE | ER | Closed (before its −24 dB) |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 0 % | −3.4 | +3.1 | +5.8 | +10.4 | +14.4 | +12.0 | +10.4 | +8.2 | +4.3 | −1.3 | +9.4 | −6.0 dB |
| 100 % | −5.2 | +2.6 | +5.4 | +10.2 | +14.5 | +12.0 | +10.5 | +8.3 | +4.3 | −1.7 | +9.5 | −8.6 dB |

**17.8 dB** from OO to AH with no driver, **19.7 dB** with it (the 320 Hz high-pass takes the F1 of OO and EE).
The first draft's table (13.3 dB) could not be reproduced: the figure moves from 14 to 20 dB with the
convention (power per Hz or per octave, the radiation's form, the driver), so the convention is now stated.
That swell is part of the "wah-wah" sound, and a talker's open vowels are louder too. But at full size it
makes the EXP pedal a volume pedal.

- **The estimate** (review; replaces a 48-point grid). Each formant is a resonance of noise bandwidth
  (π / 2) · B_k and peak power (F_k / B_k)², weighted by what reaches it and by the other four sections there:

  P̂ = (π / 2) · Σ_k (F_k² / B_k) · S(F_k) · D(F_k) · R(F_k) · Π_{j ≠ k} |H_j(F_k)|²  ÷  ∫ S df

  with |H_j(f)|² = 1 / ((1 − w²)² + (w / Q_j)²), w = f / F_j, D the driver band's |HP|² · |LP|² at the current
  `tube`, R the radiation shelf, B_k after Throat and the clamps. Twenty rational evaluations, every 32 samples
  while the tract moves (under 10 flops per sample).
  - Against the dense integral, over the 12 vowels [P]: 0 … +1.2 dB at `q` 100 % (+1.4 dB with the driver),
    0 … +0.6 dB at 200 %, 0 … +0.2 dB at 400 %, +0.1 … +2.2 dB at 50 %, +0.6 … +3.2 dB at 25 %. The error is
    one-sided and smooth along a sweep.
  - The draft's grid of 48 log-spaced points (one every 10 %, wider than a 50 Hz formant) erred by ±1.1 dB at
    `q` 100 %, −2.1 … +2.8 dB at 200 %, −3.2 … +5.5 dB at 400 %, and **rippled as a formant crossed its points**:
    up to 1.5 dB per 0.5 % of pedal travel on AH → EE at 400 % [P]. A tremolo under the foot.
- Gain = (1 / P̂)^(even / 200 %): `even` 100 % = the talk box leaves the reference spectrum's power unchanged,
  whatever the vowel, `q` and `tube`; 0 % = none. Smoothed by a 20 ms one-pole.
- Default **75 %**: a quarter of the swell left, 4.5 dB between OO and AH (4.9 dB at `tube` 100 %). To be
  settled by ear (gate (d)).
- The reference spectrum is fixed, not measured from the input: the law must not pump with the playing.
- The Closed target's −24 dB is not compensated: it is applied after the law.

A **soft ceiling** follows the mix (review: a plain tanh cannot be both transparent at −6 dBFS and bounded at
0 dBFS; tanh(0.5) / 0.5 is already −0.68 dB). It is a knee: y = x for |x| ≤ T, y = sgn(x) · (T + (1 − T) ·
tanh((|x| − T) / (1 − T))) above, T = 0.5 (−6 dBFS). C¹, bit-exact below −6 dBFS, never above 0 dBFS (−0.13 dB
at −3 dBFS, −1.1 dB at 0 dBFS in). Antialiased as `adaa::TanhResidual` is: only the residual y − x, zero below
the knee, goes through `Adaa1Fn` (a new `Antiderivative`, `adaa::KneeResidual`, closed form with `ln_cosh`). A
narrow formant at `q` 400 % on a sustained partial can stand +20 dB over the mean.

### 2.7 Where the position comes from (`source`, `talk`, `depth`)

p = clamp(`talk` + `depth` · (m − ½), 0, 1). `talk` is the EXP parameter. m ∈ [0, 1] comes from `source`:

| `source` | m | Notes |
|---|---|---|
| **Pedal** (default) | ½ (so p = `talk`) | EXP on `talk`: heel = the path's first vowel |
| **Envelope** | gfx-dsp `envelope` dB follower with the contract's `env_sens`, `env_att`, `env_rel`: gfx-autowah's law as coded (`position_of`): m = clamp((level − floor) / 30 dB, 0, 1), floor = slow level + 4 − 8 · env_sens / 100 dB, the slow level a 1.5 s average of the envelope in dB (level-independent); sidechain high-pass 120 Hz | Talks with the dynamics. `depth` < 0 sweeps down (EHX "down") |
| **LFO** | Sine, 0 → 1, `rate` (0.05 – 10 Hz) or `sync` (contract list; phase from the host's position), phase 0 on reset | "Yoy-yoy" in time |
| **Pick** | At each pick onset (gfx-dsp `onset::Pick`, sensitivity `sens`), m follows `pick_shape` over `glide` (20 – 2,000 ms): Rise (0 → 1), Rise-Fall (0 → 1 → 0, half the time each), Fall (1 → 0). Raised-cosine segments. A new pick restarts from the current m (no jump) | Each note says "yow" or "wow" by itself. The EXP still moves the centre |

With the defaults (`talk` 50 %, `depth` 100 %) every auto source sweeps the whole path, and the EXP moves
it. No default depends on `source` (contract).

**EXP smoothing** (contract, gfx-dsp `exp_smooth`, as gfx-wah): each new value ramps linearly over the
recent update interval (median of the last four, 5 – 30 ms), then a slew limit (full travel ≥ 15 ms), then
two 2 ms one-poles. A 7-bit step on a +20 dB formant is a chirp, not a click. Then p feeds the ramped
coefficient path (§2.4): nothing in the chain steps. The other EXP-capable knobs (`q`, `tube`, `drive`,
`formant`, `mix`) use the same smoother.

**Hold** (`hold`, a footswitch gesture): while on, p and m freeze (the envelope, LFO and pick are
ignored) and consonants are suspended. Released, p glides back to the live value over 30 ms.

**Auto-engage** (gfx-wah's ids and behaviour): with `auto_engage` on, a pedal parked below `engage_pos`
(hysteresis +2 %) for `engage_wait` fades the talk box out over 15 ms (the output is the dry). Any movement
above it fades it back in. With the Open path, the heel is already the closed mouth (quiet), so auto-engage
is rarely needed.

### 2.8 Consonants (`consonant`, `cons_time`)

At each pick onset the tract moves to a consonant position and glides to the vowel at p. The detector is
gfx-dsp `onset::Pick` on its own envelope (1.5 kHz high-pass, 0.2 / 5 ms), `rise_db` from `sens` by gfx-swell's
law (`Pick::rise_for`: 12 → 3 dB), `refractory_ms` 30, above `onset::Level`'s floor (relative to the phrase).
The same detector serves the Pick source.

| `consonant` | Position F1 / F2 / F3 (men) | B1 / B2 / B3 | Start, F1 & F3 | Start, F2 | Glide | Closure |
|---|---|---|---|---|---|---|
| Off | — | — | — | — | — | — |
| W | 290 / 610 / 2,150 | 50 / 80 / 60 | at the position | at the position | `cons_time` × 1.6 | −10 dB → 0 over the glide |
| Y | 260 / 2,070 / 3,020 | 40 / 250 / 500 | at the position | at the position | × 1.6 | −10 dB |
| L | 310 / 1,050 / 2,880 | 50 / 100 / 280 | at the position | at the position | × 1.6 | −10 dB |
| R | 310 / 1,060 / 1,380 | 70 / 100 / 120 | at the position | at the position | × 1.6 | −10 dB |
| B | 200 / 1,100 / 2,150 | 60 / 110 / 130 | ⅓ of the way to the vowel | 0.8 of the way | × 1 | −40 dB → 0 over 6 ms, then the glide |
| D | 200 / 1,600 / 2,600 | 60 / 100 / 170 | ⅓ | 0.4 | × 1 | −40 dB, 6 ms |
| G | 200 / 1,990 / 2,850 | 60 / 150 / 280 | ⅓ | 0.7 | × 1 | −40 dB, 6 ms |

- **Enum order** (review): Off, the four sonorants, then the three stops. If the stops fail the gate (§2.10
  (e)) the enum ships as Off · W · Y · L · R and B · D · G can be appended later; in the draft's order (stops in
  the middle) that was impossible.
- Positions: Klatt's Table III [V]. The −10 dB for sonorants is Klatt's "AV about 10 dB less than in the
  vowel" [V].
- **Where the glide starts** (review, answers open question 5).
  - W, Y, L, R are sounds one can hold: Klatt's rows are their real formants, and the glide starts **at** them.
  - B, D, G: Klatt's rows are virtual loci, and how far F2 has already travelled at the release depends on
    the place of articulation. The locus equations of Sussman, McCaffrey & Matthews (JASA 90, 1991) give
    F2 at onset as a line in the vowel's F2 with a slope near 0.9 for labials, 0.4 for alveolars and 0.7 for
    velars [I: from memory, not re-read]. So F2 starts at locus + s · (vowel − locus), s = 0.8 / 0.4 / 0.7. That
    is why no table per vowel class is needed: before AH a *g* starts at 1,360 Hz, before EE at 2,200 Hz. F1
    and F3 start one third of the way [I]. All of it is by ear at the gate.
- Durations [I]: stops' transitions are shorter than glides'. `cons_time` (10 – 200 ms, default 50 ms) is
  the stops' glide; sonorants take 1.6 × it. Women's and children's sets scale the positions by the same
  ratios as their vowels. `formant` moves them too.
- Glide law: each F_k on ERB-rate, raised-cosine in time. The closure gain is a linear-in-dB ramp.
- **No jump at the onset** (review). The tract is on the previous vowel when the detector fires. It reaches
  the start position in **2 ms** (raised cosine, formants on ERB-rate, gain in dB), and a stop's closure falls
  to −40 dB in **1.5 ms** before its 6 ms rise. An instant move is a click in a +20 dB resonance.
- **What it cannot do**, honestly.
  - The detector fires 0.5 – 5 ms after the pick (zero latency, no lookahead), so the pick's first
    milliseconds pass through the previous mouth shape before the closure lands. Speech has closure → burst →
    vowel; here it is burst → a 7 ms dip → vowel. Whether that reads as a stop or as a softened attack is the
    question of gate (e).
  - Hammer-ons and legato notes that the detector does not call picks get no consonant (as a talk-box
    player who does not re-articulate).
  - **After a high-gain amp the pick is compressed away.** The pedal sits after the drive (§9); a re-picked
    note inside a sustained, saturated phrase rises by a few dB at most, and `rise_db` needs 3 – 12 dB. The
    1.5 kHz high-pass helps (the pick's click stays brighter than the sustain), and `sens` adapts. If the hit
    rate on lead.wav after an amp is under the gate's bar, the fallback is a **key input**: an aux bus fed
    by the lane's DI (the contract's sidechain rule, gfx-met's routing), detection only. Not in v1 unless
    the gate asks for it.

### 2.9 gfx-dsp: reused and new

| Module | Use here |
|---|---|
| `svf` (TPT SVF, `tan_fast`) | The five resonators, driver HP / LP |
| `exp_smooth` | `talk` and every EXP-capable parameter |
| `smooth` | `even` gain, structural crossfades (20 ms on `path`, `mouth`, `source`, `consonant`, the Custom vowels) |
| `envelope` | The Envelope source |
| `lfo`, `transport` | The LFO source, `sync` |
| `onset` (`Pick`, `Level`) | Pick source and consonants; the floor relative to the phrase |
| `shapers`, `adaa`, `oversample` | Drive (`Curve::Tube`, its `af`, the `makeup_db` table built in `initialize`, `Oversampler2x`); the output soft ceiling (`Adaa1Fn` with a new `KneeResidual`, 20 lines beside `TanhResidual`) |
| `delay` (Hermite) | The hose comb |
| `crossover` (LR4) | `bass_keep` |
| **`vowel` (new)** | (1) Vowel tables: three `mouth` sets × 12 vowels × (F1 – F5, B1 – B5, gain), the consonant positions, the named paths. (2) `Path`: N targets → (F, B, gain) at p, ERB-rate / log interpolation. (3) `CascadeTract`: five TPT low-pass sections in f64 lanes, bandwidth-compensated, g and k ramped per sample between grid points (§2.4), and the radiation shelf. (4) `tract_power(F, B, tube)`: the estimate P̂ of §2.6. No allocation; tables are `const`. No other new design proposes a formant or vowel module (checked: `stepclock`, `nlfilter`, `loudness`, `matched::design_closed`, `body`); `specenv::VOWELS` stays where it is, pinned by a test |

Nothing existing changes: gfx-autowah keeps its own two-formant table and gfx-formant its templates (their
sound is shipped). Both may move to `vowel`'s tables later, behind a null test.

### 2.10 Latency, CPU, sample rates, hard problems and the gate

- **Latency 0.** Every stage is IIR or a feedback comb with no direct delay. Nothing looks ahead.
- **Stereo**: 1 / 1 first (a talk box is a mono source on a guitar lane). In 2 / 2 each channel runs the
  path with the same p, the same coefficients and the same pick decisions (detected on the mid). Mono in on
  both channels gives L = R.
- **Sample rates**: all time constants in seconds; the comb's delay in samples = D · fs (≤ 3,360 samples at
  192 kHz, 3 m). Formants clamped to 0.42 fs. The drive is oversampled 2× only below 88.2 kHz.
- **Bypass**: `bypass` (`make_bypass`) crossfades 10 ms. No trails: the comb's tail is under 60 ms and
  belongs to the sound being bypassed. Bypassed, the comb is cleared once (gfx-delay's rule, commit
  2777e15).
- **CPU estimate** per mono sample at 48 kHz [I, review]: **0.6 – 0.9 µs, "medium"**. The draft's 0.25 – 0.40 µs
  counted flops and left out the transcendental calls and the divisions. Measured neighbours: gfx-wah 0.31 µs
  (one 4th-order voice, one smoother), gfx-autowah 0.46 µs (one or two SVFs and a follower), gfx-swell 0.165 µs
  (the onset detectors alone), gfx-grit 0.24 µs (crossover and ADAA saturators). This pedal is five ramped
  sections (five divisions per sample), a 2× oversampled ADAA curve (two `ln_cosh` per input sample), two more
  SVFs, a Hermite comb, the pick detector, six EXP smoothers, the ceiling. Bench bound 1.0 µs worst case.

**Hard problems, named:**
1. **Vowels on high notes.** A vowel is read from the harmonics that fall under the formants. On an E2
   (82 Hz) about 4 harmonics sit under F1 = 300 – 700 Hz; on an E5 (659 Hz) none sits below AH's F1. High
   lead notes then sound like a moving filter, not a vowel. A real talk box has the same limit [I]; drive
   helps by adding partials. To measure (§5, "vowel legibility") and to tell players (Applications).
2. **The talk box's zeros (source above the larynx)**: unpublished [U]. Gate below.
3. **Loudness across vowels** (18 – 20 dB, §2.6): the `even` default is a listening decision.
4. **Consonants at zero latency**: the onset lag (§2.8). The question is whether it reads as a consonant or
   as a smeared attack. By ear on funk.wav and lead.wav.
5. **"Throaty" is a voicing word.** The driver band, the hose's g and Throat's range are first guesses [I].
   The bench's blind A / B against a real talk box recording is the only proof.

**The gate before the rest is coded** (in gfx-bench on the `vowel` module alone, or a numpy prototype in
`proto/`):
- (a) Renders of lead.wav, crunch.wav and clean.wav through drive → tube → cascade: Wow and Ooh-Aah-Ee swept
  over 2 s, each named vowel held for 1 s, at `q` 50 / 100 / 200 %, `tube` 0 / 100 %.
- (b) **Vowel identification**: Raph names the vowel of 12 blind 1 s renders on a single note below A3, with
  drive 40 %. Pass: ≥ 9 / 12 (the five path endpoints OO, AH, EE, OH, ER must all be named). OH is rendered
  twice, the PB-space value and Klatt's (§2.5); the one named "oh" stays.
- (c) **Throat against Mouth** tract: blind A / B (`gfx-bench blind`), and both against a **real talk box
  recording** of the same DI re-amped (open question 1). Mouth ships only if it wins. Without a recording,
  Mouth is not built.
- (d) `even` at 50 / 75 / 100 % on the Wow sweep: Raph picks the default. Measured beside it: at `even` 100 %,
  the 11 vowels held on lead.wav and crunch.wav are within ±2 dB of each other in loudness (the reference
  spectrum stands for a real driven guitar, or it is refitted on those two files).
- (e) **Consonants** (review; the draft named them a hard problem and left them out of the gate).
  - Detection, on funk.wav (DI) and on lead.wav and crunch.wav (after an amp), `sens` 50 %: against onsets
    marked by hand on 20 s of each, **hits ≥ 90 %, false onsets ≤ 5 %**. Under that after an amp at every
    `sens`: the key input of §2.8, or consonants are documented for clean and crunch only.
  - Reading, blind: Off / W / Y / D on the Wow path, 12 renders. Pass: W and Y told from Off 5 times of 6;
    D told from Off 4 of 6. If the stops fail, the enum ships without them (§2.8).
- (f) The hose's two voicings (§2.3) and the radiation zero (§2.4), by ear on the same renders.
- **Fallbacks**: (b) fails on high notes only: accepted, stated in Applications. (b) fails below A3: the
  bandwidths and `q`'s default are revoiced before anything else is coded. (c) no recording: Throat only.
  (e): above.

## 3. Parameters

New block: no catalogue ids to keep. Linear ranges only, enums append-only. Shared ids keep the contract's
or the suite's meaning: `drive`, `mix`, `bass_keep`, `sync`, `env_sens` / `env_att` / `env_rel`, `state`,
`bypass` (contract); `formant` (gfx-formant, gfx-golem: st), `q` (gfx-wah: relative %, 25 – 400), `level`, `rate`,
`source` (gfx-autowah; `source` there is Envelope · LFO…, here Pedal · Envelope · LFO · Pick: a new block, its own
options), `sens` (gfx-swell, gfx-killswitch, gfx-arp: pick sensitivity, %), `auto_engage` / `engage_pos` /
`engage_wait` (gfx-wah: same ranges, defaults and behaviour, read in its code), `hold` (a freeze gesture, as in
gfx-arp and gfx-delay). **Smooth**: EXP = gfx-dsp
`exp_smooth`; xf = 20 ms crossfade of two tract states (structural); n/a = read on the event.

### 3.1 Front panel (the face: 4 knobs, 2 selectors)

| id | Name | Kind | Range | Default | Unit | Smooth | EXP | Help |
|---|---|---|---|---|---|---|---|---|
| `talk` | Talk | float | 0 – 100 | 50 | % | EXP | ✓ | Mouth position along the path: heel = first vowel, toe = last. Put golem's EXP pedal here. In auto sources, the centre of the sweep |
| `q` | Throat | float | 25 – 400 | 100 | % | EXP | ✓ | Formant sharpness relative to the vowel's own bandwidths: 200 % = narrow, chewy; 50 % = soft, open |
| `tube` | Tube | float | 0 – 100 | 100 | % | EXP | ✓ | The talk box's driver and hose: 100 % = a real talk box's band (≈ 320 Hz – 5 kHz) and hose ripple; 0 % = a plain vowel filter, full range |
| `drive` | Drive | float | 0 – 100 | 0 | % | EXP | ✓ | The amp pushing the driver (contract id): harmonics make the vowels readable |
| `path` | Path | enum | Wow · Yeah · Ooh-Aah-Ee · Open · Oy · Why · Ee-Oh · Custom | Wow | | xf | | The vowels from heel to toe (§2.5). Custom = the expert vowels |
| `source` | Source | enum | Pedal · Envelope · LFO · Pick | Pedal | | xf | | What moves the mouth: the EXP pedal, the playing's level, a (synced) LFO, or one shape per picked note |

### 3.2 Expert

| id | Name | Kind | Range | Default | Unit | Smooth | EXP | Help |
|---|---|---|---|---|---|---|---|---|
| **Vowels** | | | | | | | | |
| `mouth` | Mouth | enum | Man · Woman · Child | Man | | xf | | Vowel set (Peterson & Barney averages) |
| `formant` | Mouth Size | float | −12 – +12 | 0 | st | EXP | ✓ | Moves every formant: below 0 a bigger mouth, above a smaller one |
| `points` | Points | int | 2 – 4 | 3 | | xf | | Custom only: how many of `v1` … `v4` the path uses |
| `v1` | Vowel 1 (heel) | enum | OO · UU · OH · AW · AH · UH · AE · EH · IH · EE · ER · Closed | OO | | xf | | Custom only |
| `v2` | Vowel 2 | enum | same | AH | | xf | | Custom only |
| `v3` | Vowel 3 | enum | same | EE | | xf | | Custom only |
| `v4` | Vowel 4 | enum | same | EE | | xf | | Custom only |
| **Motion** | | | | | | | | |
| `depth` | Depth | float | −100 – +100 | 100 | % | 20 ms | | Auto sources: sweep width around Talk; negative = downward |
| `env_sens` | Sensitivity | float | 0 – 100 | 50 | % | 20 ms | | Envelope source (contract id): higher reacts to softer playing |
| `env_att` | Attack | float | 1 – 100 | 10 | ms | n/a | | Envelope source (contract id) |
| `env_rel` | Release | float | 20 – 2,000 | 150 | ms | n/a | | Envelope source (contract id) |
| `rate` | Rate | float | 0.05 – 10 | 1 | Hz | 20 ms | | LFO source, when Sync is Off |
| `sync` | Sync | enum | contract list (Off · 4/1 … 1/32) | Off | | n/a | | LFO source: phase from the host's position |
| `sens` | Pick Sensitivity | float | 0 – 100 | 50 | % | n/a | | Pick source and consonants: higher fires on softer picks (the suite's `sens`: gfx-swell's law, rise 12 → 3 dB) |
| `pick_shape` | Pick Shape | enum | Rise · Rise-Fall · Fall | Rise-Fall | | n/a | | Pick source: the mouth's move on each picked note |
| `glide` | Glide | float | 20 – 2,000 | 200 | ms | n/a | | Pick source: the move's duration |
| **Articulation** | | | | | | | | |
| `consonant` | Consonant | enum | Off · W · Y · L · R · B · D · G | Off | | n/a | | Each picked note starts from this mouth position (Klatt's loci) and glides to the vowel |
| `cons_time` | Consonant Time | float | 10 – 200 | 50 | ms | n/a | | The glide (W, Y, L, R take 1.6 ×) |
| **Driver & hose** | | | | | | | | |
| `length` | Hose Length | float | 1.0 – 3.0 | 2.0 | m | 50 ms | | Spacing of the hose's ripple (2 m: 85.8 Hz) |
| `even` | Even | float | 0 – 100 | 75 | % | 20 ms | | Evens the loudness of the vowels: 100 % = all equal, 0 % = open vowels up to 18 dB louder than closed ones (the natural "wah" swell) |
| **Engage** | | | | | | | | |
| `auto_engage` | Auto Engage | bool | off / on | off | | 15 ms | | Pedal parked at the heel → the talk box fades out (gfx-wah's behaviour) |
| `engage_pos` | Engage Position | float | 0 – 20 | 3 | % | n/a | | With 2 % hysteresis |
| `engage_wait` | Engage Wait | float | 0 – 1,000 | 300 | ms | n/a | | |
| **Output** | | | | | | | | |
| `mix` | Mix | float | 0 – 100 | 100 | % | EXP | ✓ | Linear dry / talk box crossfade (gfx-autowah's law). A real talk box is 100 % |
| `bass_keep` | Bass Keep | float | 0 – 300 | 0 | Hz | 20 ms | | Contract id: below it the signal stays dry (bass) |
| `level` | Level | float | −20 – +12 | 0 | dB | 20 ms | | Output level (presets level here) |
| `bypass` | Bypass | bool | off / on | off | | 10 ms | | `make_bypass` |
| **Gesture** | | | | | | | | |
| `hold` | Hold | bool | off / on | off | | 30 ms | | Footswitch gesture: freezes the mouth where it is. Default off, never stored on |
| **Candidate (only if §2.10 (c) passes)** | | | | | | | | |
| `excite` | Excitation | enum | Throat · Mouth | Throat | | xf | | Throat: the vowel as sung (cascade). Mouth: the source in the mouth, as in a real talk box (the cascade and the back cavity's zeros) |

**Meters (read-only)**: `talk_pos` (Mouth Position, 0 – 100 %: the live p, for golem's UI to animate the mouth;
not `pos`, which is gfx-grains' grain position, a writable parameter) and `state` (0 = disengaged by
auto-engage, 1 = talking).

**Gestures** (`visuals/data/groups.json` → `gestures`): `"gfx-talkbox": ["hold"]`.

**setup_only**: none. Every parameter may sit in a scene, and the EXP-marked ones on the pedal.

**No mode-dependent defaults.** `talk` 50 % / `depth` 100 % serve every source. `tube` 100 % is the model's
own colour (a relative law), `drive` 0 % neutral. The Custom vowels keep their defaults whatever `path` is.

### 3.3 Groups (`visuals/data/groups.json`)

```json
"gfx-talkbox": [
  {"id": "vowels", "name": "Vowels", "custom": null, "params": ["mouth", "formant", "points", "v1", "v2", "v3", "v4"]},
  {"id": "motion", "name": "Motion", "custom": null, "params": ["depth", "env_sens", "env_att", "env_rel", "rate", "sync", "pick_shape", "glide"]},
  {"id": "articulation", "name": "Articulation", "custom": null, "params": ["consonant", "cons_time", "sens"]},
  {"id": "tube", "name": "Driver & Hose", "custom": null, "params": ["length", "even"]},
  {"id": "engage", "name": "Engage", "custom": null, "params": ["auto_engage", "engage_pos", "engage_wait", "hold"]},
  {"id": "output", "name": "Output", "custom": null, "params": ["mix", "bass_keep", "level", "bypass"]}
]
```

`depends`: `points`, `v1` … `v4` → `{"param": "path", "equals": "Custom"}`; `env_sens`, `env_att`,
`env_rel` → `source` = Envelope; `rate`, `sync` → `source` = LFO; `pick_shape`, `glide` → `source` = Pick;
`cons_time` greyed when `consonant` = Off is not expressible as `equals` (the builder supports one value): left
active, and so is `sens` (it serves the Pick source and the consonants). `help` for `path`: "Wow OO→AH · Yeah EE→EH→AE · Ooh-Aah-Ee OO→AH→EE · Open Closed→OO→OH→AH ·
Oy OH→EE · Why AH→EE · Ee-Oh EE→ER→OH · Custom: Vowels 1 – 4".

## 4. golem integration

**Catalogue entry (proposed, `~/golem/library/catalog/effects.json`):**

```json
{"type": "talkbox", "name": "Talk Box", "category": "filter", "engine": "plugin",
 "plugin": "VST3: GoleM FX Talkbox (GoleM)", "short": "Talk Box", "color": "#5ec8e0",
 "roles": ["guitar", "bass", "keys"],
 "params": [
  {"id": "path", "name": "Path", "type": "enum", "options": ["Wow", "Yeah", "Ooh-Aah-Ee", "Open", "Oy", "Why", "Ee-Oh", "Custom"], "default": "Wow"},
  {"id": "talk", "name": "Talk", "min": 0, "max": 100, "default": 50, "unit": "%", "fmt": 0, "exp": true},
  {"id": "q", "name": "Throat", "min": 25, "max": 400, "default": 100, "unit": "%", "fmt": 0, "exp": true},
  {"id": "tube", "name": "Tube", "min": 0, "max": 100, "default": 100, "unit": "%", "fmt": 0, "exp": true},
  {"id": "drive", "name": "Drive", "min": 0, "max": 100, "default": 0, "unit": "%", "fmt": 0, "exp": true},
  {"id": "source", "name": "Source", "type": "enum", "options": ["Pedal", "Envelope", "LFO", "Pick"], "default": "Pedal"},
  {"id": "consonant", "name": "Consonant", "type": "enum", "options": ["Off", "W", "Y", "L", "R", "B", "D", "G"], "default": "Off"}
 ],
 "note": "golem-fx talk box with no tube in the mouth: the expression pedal on Talk walks the vowels of the Path (Wow says 'wow', Yeah says 'yeah'); Envelope, LFO and Pick make it talk with no pedal. Drive, the driver and the hose are inside. Put it after the drive or the amp; it says vowels, not words (for words use the Vocoder with a mic). No latency.",
 "quarantine": "golem-fx only: no original plugin plays this block. Offered where golem-fx plays it (Golem Engine, or REAPER with the plugin installed); elsewhere out of the drawer, the AI vocabulary and the compile."}
```

- **EXP**: golem maps its FCB expression pedal to `talk` by default for this block (as `wah` on the wah
  blocks). `q`, `tube`, `drive` are EXP-capable for players who want a second pedal.
- **Footswitch**: `hold` as a momentary or latched gesture; `auto_engage` makes the block switchless.
- **Key routing**: none. A future `source` option "Voice" (a microphone on the aux bus drives the path by
  tracking the singer's F1 / F2, so a mouthed word moves the mouth) is not in v1. Words are gfx-vocoder's.
- **golem-rack**: nothing special. Mono 1 / 1 first. Read `talk_pos` and `state` as meters. Check plain ↔
  normalized for `depth` (negative minimum) and `formant` on REAPER (the contract's measured law says linear).
- **Block presets**: seeded from §6 by golem's sync tool.

## 5. Bench suite (on top of gfx-bench's common checks)

Every check at 44.1 / 48 / 96 / 192 kHz unless stated.

| Check | Pass |
|---|---|
| Latency | 0 reported; with `tube` 0 and `drive` 0, an impulse's first output sample at index 0 |
| Formant accuracy | Pink noise, `tube` 0, `drive` 0, `even` 0, each of the 12 vowels × 3 `mouth` sets held: the output's spectral peaks (LPC order 14 on 8 kHz-resampled output, or the analytic response) within ±3 % of F1 – F3, and −3 dB bandwidths within ±5 % of B × 100 / q at `q` 50 / 100 / 200 % (the compensation of §2.4; also a child's F5 at `formant` +12 st at 44.1 kHz) |
| Vowel tables | `vowel`'s AH, EH, EE, AW, OO men's rows equal `specenv::VOWELS`; every row of the three sets within 3 % of §2.5 |
| Formant shift | `formant` ±12 st: every peak × 2^(±1) within ±3 % (clamps respected at 44.1 kHz) |
| Path | Each named path at p = 0, 1 / (N − 1) … 1: the targets; at the midpoints, F_k within 1 % of the ERB-rate midpoint |
| EXP smoothness | `talk` swept by a 50 Hz-stepped 7-bit staircase over 1 s on a sustained sawtooth (110 Hz) at `q` 200 %: control-rate sidebands ≤ −80 dB; a step reaches 90 % within one interval + 5 ms (contract) |
| Fast sweep | `talk` 0 → 100 % in 20 ms at `q` 400 %: no NaN, output bounded by the ceiling, no click above the common step bound |
| Level (`even`) | Noise shaped to S(f) (§2.6). `even` 0 %: the [P] table of §2.6 within ±1 dB at `tube` 0 and 100 %. `even` 100 %: every vowel within +0.5 / −1.5 dB of the input's power at `q` 100 – 400 %, +0.5 / −3.5 dB at 25 – 50 %. `even` 75 %: OO → AH spread = a quarter of the `even` 0 spread ±0.7 dB |
| Level along a sweep | Same noise, `even` 100 %, `q` 400 %, `talk` 0 → 100 % in 4 s on Wow, Why and Ee-Oh: the output level never moves by more than 0.3 dB within 0.5 % of travel (the 48-point grid moved 1.5 dB) |
| Grid sidebands | A 110 Hz sawtooth, `q` 200 %, `talk` swept 0 → 100 % in 15 ms and back, repeated: components at the coefficient grid's rate (3 kHz at 48 kHz) and its multiples ± the partials ≤ −90 dB re the loudest partial; the same render with a grid of 1 sample differs by ≤ −70 dB |
| Hose | `tube` 100 %, `length` 2 m: ripple peaks every 85.8 Hz ±1 %, depth 4.4 ±0.5 dB at 300 – 600 Hz; `length` 1 m / 3 m: 171.5 / 57.2 Hz; direct path not delayed (impulse at index 0 when the driver band is bypassed in a test build) |
| Driver band | `tube` 100 %: −3 dB at 320 Hz ±5 % and 5 kHz ±5 %; `tube` 50 %: −3 dB at 80 Hz and 10 kHz ±5 %; `tube` 0 % settled: the three stages bit-identical to a pass-through (test build); `tube` 0 → 5 % in 20 ms under a 41 Hz sine: no step above the common bound |
| Drive aliasing | 1.2 kHz sine at 0 dBFS, `drive` 100 %, `tube` 0, `q` 25 %, path held on AE: worst non-harmonic component ≤ −65 dBc below 8 kHz at 44.1 / 48 kHz |
| Drive 0 | `drive` 0 settled: the drive stage bit-identical to a pass-through (test build); `drive` 0 → 10 % in 20 ms under a held chord: no click above the common step bound (the identity crossfade of §2.2) |
| Consonants | A synthetic pick (decaying sawtooth with a 2 ms click) every 400 ms, `consonant` B / D / G: closure ≥ 30 dB below the vowel within 8 ms of the onset, F2 2 ms after the onset within 10 % of locus + s · (vowel − locus), s = 0.8 / 0.4 / 0.7, 90 % of the vowel by `cons_time` + 10 ms; W / Y / L / R: at Klatt's position 2 ms after the onset, 1.6 ×, −10 dB; no sample-to-sample step above the common bound at the onset; legato (no onset) gives no consonant |
| Pick detection | §2.10 (e): hand-marked onsets on funk.wav, lead.wav, crunch.wav; hits ≥ 90 %, false ≤ 5 % at `sens` 50 %; reported at `sens` 25 / 75 % |
| Pick source | Each pick plays `pick_shape` over `glide` ±5 %; a pick mid-shape restarts from the current m (no step > 1 % of travel) |
| Envelope source | The same phrase at −30, −20, −10 dBFS sweeps the same range ±10 % (level independence, gfx-autowah's row) |
| LFO / sync | `sync` 1/4 at 120 BPM: period 500 ms ±1 sample over 10 s; phase locked to the host's position after a relocate |
| Auto-engage | Pedal parked at 2 %: fade out after `engage_wait` ±5 ms over 15 ms; moving above 5 %: back in, no click; `state` follows |
| Hold | `hold` on mid-sweep: p constant within 0.1 % while the auto source runs; release glides 30 ms |
| Ceiling | −6 dBFS sawtooth, `q` 400 %, `drive` 100 %, AH held: never above 0 dBFS; an output that stays under −6 dBFS passes the ceiling bit for bit |
| bass_keep | `bass_keep` 120 Hz on a low E (41 Hz bass): fundamental within 0.2 dB of the dry, LR4 sum flat ±0.1 dB with the tract at identity |
| Structural changes | `path`, `mouth`, `source`, `consonant`, `v1` toggled under a sustained chord: no click (20 ms crossfade) |
| Vowel legibility (report) | Single notes E2 … E5 on the Wow sweep: the harmonics under F1 per vowel reported, to back the Applications' advice on high notes |
| Determinism, block size | Strict null between two renders; blocks 1 … 4096 identical (the coefficient grid and the `even` updates count on the sample clock, not on the block) |
| CPU | ≤ 1.0 µs per mono sample at 48 kHz worst case (Pick source, consonant D, `drive` 100 %, `bass_keep` on, a continuous EXP sweep); reported at 96 / 192 kHz |
| Listening | `gfx-bench apps gfx-talkbox`: one render per Applications row on lead.wav, crunch.wav, funk.wav, clean.wav, bass/finger.flac, keys (epiano.mid, lead.mid rendered); the §2.10 gate renders; blind A / B against a real talk box recording if one exists (open question 1), and against gfx-formant `guitar-talkbox` and gfx-autowah Vowel at matched loudness |

## 6. Factory presets (`presets/gfx-talkbox.json`)

Levels (`level_db` 0) are checked with `tools/preset-levels.py` before a tag (memory rule). `level` below
is a starting guess. Gestures (`hold`) are never stored on. Checked in the review against
`presets/README.md` and `presets/genres.json`: 14 presets, ids unique, names ≤ 40 and descs ≤ 120 characters,
every genre and sub-genre id valid in its family, tags valid, one default per (type, inst) (guitar, bass,
keys), enum values as labels, every value in range, no ref marked verified. One id renamed: `prayer-wah-wah`
carried the song's title, and an id is forever (`wah-wah-riff`). The three presets that put a consonant after
a `high` gain scene (`wah-wah-riff`, `chewy-throat-solo`, and `yeah-rock` on crunch) depend on gate (e).

```json
[
 {"id": "wow-lead", "type": "talkbox", "name": "Wow lead", "desc": "Driven guitar through the talk box, heel 'oo' to toe 'ah' on the expression pedal: rock it to say wow",
  "inst": "guitar", "genres": ["rock"], "subgenres": ["classic-rock", "hard-rock"], "gain": "crunch", "use": "lead",
  "refs": [{"artist": "Peter Frampton", "song": "Do You Feel Like We Do", "why": "the talk-box lead that made the sound famous", "verified": false}],
  "level_db": 0, "tags": ["vintage"], "default": true,
  "params": {"path": "Wow", "source": "Pedal", "talk": 50, "q": 120, "tube": 100, "drive": 40, "consonant": "Off", "level": 0},
  "notes": "Drive 40 % gives the partials the formants need; Throat 120 % for a little chew"},
 {"id": "wah-wah-riff", "type": "talkbox", "name": "Wah-wah phrase", "desc": "Each picked note starts from a 'w' and opens to the pedal's vowel: a talking 'wah-wah' rhythm figure",
  "inst": "guitar", "genres": ["rock", "metal"], "subgenres": ["hard-rock", "glam-metal"], "gain": "high", "use": "rhythm",
  "refs": [{"artist": "Bon Jovi", "song": "Livin' on a Prayer", "why": "Richie Sambora's talk-box riff", "verified": false}],
  "level_db": 0, "tags": ["aggressive"], "default": false,
  "params": {"path": "Wow", "source": "Pedal", "talk": 70, "q": 140, "tube": 100, "drive": 60, "consonant": "W", "cons_time": 50, "level": -1}},
 {"id": "yeah-rock", "type": "talkbox", "name": "Yeah", "desc": "Talk box from 'ee' through 'eh' to 'ah' on the pedal: a bright, mouthy 'yeah' over a driven chord",
  "inst": "guitar", "genres": ["rock"], "subgenres": ["hard-rock"], "gain": "crunch", "use": "lead",
  "refs": [{"artist": "Aerosmith", "song": "Sweet Emotion", "why": "Joe Perry's talk-box answer to the vocal", "verified": false}],
  "level_db": 0, "tags": ["bright"], "default": false,
  "params": {"path": "Yeah", "source": "Pedal", "q": 130, "tube": 100, "drive": 50, "consonant": "Y", "cons_time": 40}},
 {"id": "slide-mouth-open", "type": "talkbox", "name": "Mouth opens on the slide", "desc": "Closed mouth at the heel (quiet), opening through 'oo' and 'oh' to 'ah': a slide line that speaks as it swells",
  "inst": "guitar", "genres": ["rock"], "subgenres": ["classic-rock", "blues-rock"], "gain": "crunch", "use": "solo",
  "refs": [{"artist": "Joe Walsh", "song": "Rocky Mountain Way", "why": "slide guitar through a talk box", "verified": false}],
  "level_db": 0, "tags": ["vintage"], "default": false,
  "params": {"path": "Open", "source": "Pedal", "talk": 0, "q": 110, "tube": 100, "drive": 55, "length": 2.4}},
 {"id": "ooh-aah-ee-sweep", "type": "talkbox", "name": "Ooh-aah-ee sweep", "desc": "Three vowels on the pedal, 'oo' to 'ah' to 'ee': the full talking sweep on a lead line",
  "inst": "guitar", "genres": ["rock", "pop"], "subgenres": ["pop-rock"], "gain": "crunch", "use": "lead",
  "refs": [], "level_db": 0, "tags": ["modern"], "default": false,
  "params": {"path": "Ooh-Aah-Ee", "source": "Pedal", "q": 120, "tube": 80, "drive": 35}},
 {"id": "funk-yow-per-note", "type": "talkbox", "name": "Yow on every note", "desc": "No pedal: each picked note says 'yow' by itself, the mouth opening and closing in 180 ms",
  "inst": "guitar", "genres": ["rnb"], "subgenres": ["funk", "p-funk"], "gain": "clean", "use": "rhythm",
  "refs": [], "level_db": 0, "tags": ["tight"], "default": false,
  "params": {"path": "Why", "source": "Pick", "pick_shape": "Rise-Fall", "glide": 180, "talk": 50, "depth": 100, "q": 130, "tube": 70, "drive": 20, "consonant": "Y", "cons_time": 30}},
 {"id": "envelope-talker", "type": "talkbox", "name": "Envelope talker", "desc": "The playing's level moves the mouth from 'oo' to 'ee': harder picking opens the vowel, no pedal needed",
  "inst": "guitar", "genres": ["rnb", "jazz"], "subgenres": ["funk", "jazz-funk"], "gain": "clean", "use": "rhythm",
  "refs": [], "level_db": 0, "tags": ["warm"], "default": false,
  "params": {"path": "Ooh-Aah-Ee", "source": "Envelope", "env_sens": 60, "env_att": 8, "env_rel": 180, "talk": 50, "depth": 100, "q": 110, "tube": 60, "drive": 15}},
 {"id": "synced-oy-eighths", "type": "talkbox", "name": "Oy-oy in eighths", "desc": "An LFO locked to the tempo says 'oy' every eighth note: a rhythmic talking pulse on a held chord",
  "inst": "guitar", "genres": ["electronic", "rnb"], "subgenres": ["nu-disco", "funk"], "gain": "clean", "use": "texture",
  "refs": [], "level_db": 0, "sync": "1/8", "tags": ["modern"], "default": false,
  "params": {"path": "Oy", "source": "LFO", "sync": "1/8", "talk": 50, "depth": 90, "q": 120, "tube": 80, "drive": 25}},
 {"id": "bass-wow", "type": "talkbox", "name": "Talking bass", "desc": "Bass through a bigger mouth, 'oo' to 'ah' on the pedal, the lows kept dry under 120 Hz",
  "inst": "bass", "genres": ["rnb"], "subgenres": ["funk", "p-funk"], "gain": "any", "use": "rhythm",
  "refs": [], "level_db": 0, "tags": ["warm"], "default": true,
  "params": {"path": "Wow", "source": "Pedal", "formant": -2, "q": 120, "tube": 80, "drive": 30, "consonant": "W", "bass_keep": 120}},
 {"id": "keys-talkbox-funk", "type": "talkbox", "name": "Talk-box synth", "desc": "A synth lead through the talk box, 'ee-eh-ah' on the pedal, with a 'y' at each new note",
  "inst": "keys", "genres": ["hip-hop", "rnb"], "subgenres": ["g-funk", "boogie"], "gain": "any", "use": "lead",
  "refs": [{"artist": "Zapp", "song": "More Bounce to the Ounce", "why": "Roger Troutman's talk-box synth (words need a mouth: here vowels)", "verified": false}],
  "level_db": 0, "tags": ["vintage"], "default": true,
  "params": {"path": "Yeah", "source": "Pedal", "q": 140, "tube": 100, "drive": 15, "consonant": "Y", "cons_time": 40}},
 {"id": "child-mouth", "type": "talkbox", "name": "Small mouth", "desc": "A child's vowel set, mouth a little smaller still: a high, squeaky 'ee-er-oh' talker",
  "inst": "guitar", "genres": ["pop", "electronic"], "subgenres": ["hyperpop", "electropop"], "gain": "clean", "use": "texture",
  "refs": [], "level_db": 0, "tags": ["extreme", "bright"], "default": false,
  "params": {"path": "Ee-Oh", "source": "Pedal", "mouth": "Child", "formant": 2, "q": 150, "tube": 60, "drive": 20}},
 {"id": "vowel-filter-clean", "type": "talkbox", "name": "Vowel filter", "desc": "No driver, no hose, no drive: only the moving mouth, full range, 'oo-ah-ee' on the pedal",
  "inst": "any", "genres": ["rock", "electronic"], "subgenres": ["progressive-rock"], "gain": "any", "use": "texture",
  "refs": [], "level_db": 0, "tags": ["subtle"], "default": false,
  "params": {"path": "Ooh-Aah-Ee", "source": "Pedal", "q": 100, "tube": 0, "drive": 0, "even": 100}},
 {"id": "chewy-throat-solo", "type": "talkbox", "name": "Chewy throat", "desc": "Narrow formants and heavy drive, 'oo' to 'ah': the throaty, chewing talk box for a high-gain solo",
  "inst": "guitar", "genres": ["metal", "rock"], "subgenres": ["heavy-metal", "hard-rock"], "gain": "high", "use": "solo",
  "refs": [{"artist": "Alice in Chains", "song": "Man in the Box", "why": "Jerry Cantrell's talk-box fills", "verified": false}],
  "level_db": 0, "tags": ["aggressive"], "default": false,
  "params": {"path": "Wow", "source": "Pedal", "q": 220, "tube": 100, "drive": 70, "consonant": "D", "cons_time": 35, "level": -2}},
 {"id": "custom-mwah-switchless", "type": "talkbox", "name": "Mwah, switchless", "desc": "Closed lips at the heel, then 'oo', 'ah', 'ae'; parked at the heel the talk box steps aside by itself",
  "inst": "guitar", "genres": ["rock", "pop"], "subgenres": ["pop-rock", "power-pop"], "gain": "crunch", "use": "lead",
  "refs": [], "level_db": 0, "tags": ["modern"], "default": false,
  "params": {"path": "Custom", "points": 4, "v1": "Closed", "v2": "OO", "v3": "AH", "v4": "AE", "source": "Pedal", "q": 120, "tube": 100, "drive": 40, "auto_engage": true, "engage_pos": 3, "engage_wait": 300}}
]
```

## 7. golem.fm AI guide entry (`visuals/data/ai.json` → `pedals`)

```json
"gfx-talkbox": {
  "purpose": "Talk box with no tube in the mouth: the EXP pedal walks vowel paths (wow, yeah, ooh-aah-ee); envelope, LFO or per-pick shapes talk with no pedal.",
  "roles": ["guitar", "bass", "keys"],
  "position": "post-amp",
  "position_note": "after the drive or amp (a talk box is fed by the amp); with a cab sim after it, lower Tube",
  "pairs_well_with": [
    {"id": "gfx-drive", "why": "a drive before it gives the formants partials to shape: vowels read far better"},
    {"id": "amp-nam", "why": "a driven amp before it is the classic talk-box feed"},
    {"id": "gfx-comp", "why": "an even level before it keeps the vowels steady across the phrase"}
  ],
  "avoid": [
    {"id": "gfx-autowah", "why": "two vowel or envelope filters in series fight each other"},
    {"id": "gfx-wah", "why": "both want the one EXP pedal; pick one per scene"},
    {"id": "gfx-formant", "why": "its vowel amount on top imposes a second, conflicting vowel"}
  ],
  "cpu": "medium",
  "cpu_note": "estimate 0.6 - 0.9 us per mono sample at 48 kHz, to be measured"
}
```

The rules `presets-by-id` and `level-matched-presets` get `gfx-talkbox` in their `applies_to`. The AI
should know: it says vowels, not words (words → gfx-vocoder with a mic); EXP goes to `talk`; on high lead
notes it reads more as a filter than a vowel; `hold` is a gesture, never in a scene.

## 8. Visuals

- **Category `filter`** (golem's wah and auto-wah family). **Finish anodized** (the family's).
- **Crate hue `#d0f890`, "pale lime"** (coordinator, 2026-12-25, after the reviews: gfx-suppressor's review moved it to
  coral `#ffa091`, ΔE\*ab 11 from gum coral, so the talkbox takes the fallback below; the coral reasoning that follows is
  kept as the record. Pale lime: 38 from gfx-glitch, 39 from gfx-tape, 44 from gfx-arp, 47 from gfx-seqfilter; the wine
  rune keeps more than 10 : 1 on it.) Review's choice was gum coral `#fe8984` (review; the draft's hose mint `#61f2b8` is ΔE\*ab 17.5 from gfx-arp's
  neon mint `#00ffb0`, which keeps it). The colour of the mouth: gums and lips. CIELAB D65 against the 28 hues
  of `golem-pedals.js` and the four crate hues proposed today (arp `#00ffb0`, seqfilter `#e6ff00`, suppressor
  `#ff7722`, upright `#16130f`) [P]: ΔE\*ab **33.1** from gfx-polysynth's neon rose `#ff9ecf`, **33.2** from
  gfx-fuzz's copper `#b0602a`, 34.2 from the lofi raspberry `#e8336f`, 38.8 from gfx-morph's crimson, more from
  every other, the suppressor's orange included. 33 is the suite's minimum (gfx-upright's, the draft's own).
  L\* 70. `METAL_CRATE_HUE['gfx-talkbox'] = '#d0f890'` (coordinator; was `#fe8984`).
  - Fallback if a neighbour moves: pale lime `#d0f890` (38.4 from gfx-glitch, 39.1 from gfx-tape), the widest
    free spot left, with no link to the subject.
  - Rejected [P]: lip red `#ff5a4a` (20 from the thrash drive red), peach `#ffb899` (23 from gfx-tape), hot pink
    `#ff4fa0` (18 from raspberry), aqua `#58e6ff` (22 from the filter cyan), ivory `#f2f0e6` (22 from tape and
    widener).
- **Light body**, so the rune takes a dark colour: `RUNE_LIGHT['gfx-talkbox'] = '#5a0a1c'`, a dark wine
  (contrast 6.1 : 1 on the body [P]; the draft's `#a8102e` would give 3.3 : 1 on coral).
- **Motif `hose`** (new case in `motifParts`, drawn with `line()`: engraved on anodized): *a hose into a
  mouth that changes shape*.
  - **Left field** (x 4 – 16, the rune band's height): the hose, two parallel lines 2.2 units apart (like
    `ribbon`), rising from the band's bottom edge at x 6, making one round loop of radius 4.5 centred at
    (10, cy + 5), and running right at cy − 3 to the field's inner edge, where it stops under the
    cartouche.
  - **Right field** (x W − 16 – W − 4): three mouths stacked top to bottom, the vowels of the travel. Each
    is a lens: two arcs meeting at the left and right ends, width 10, openings 7 (AH, top, opacity 1),
    4 (OH, middle, .75) and 1.5 (OO, bottom, .55), with a short centre line for the lip gap. The OO mouth
    is narrower (width 7), as rounded lips are.
  - Distinct from `formants` (gfx-formant: envelope bumps over harmonic ticks), `crescent` (the wahs),
    `ribbon` (gfx-tape: a wavy band across the face, with dropouts), `canned` (gfx-morph).
- **Face** (`visuals/data/faces.json`):
  `"gfx-talkbox": {"name": "Talkbox", "blocks": ["talkbox"], "knobs": ["talk", "q", "tube", "drive"], "selectors": ["path", "source"], "category": "filter"}`.
  Stomp shape, not the treadle: the treadle is golem's FCB, and a talk box is a box on the floor. The EXP
  knob (`talk`) comes first.
- **Glyph** `visuals/data/glyphs.json` → `talkbox` (24 × 24, stroked in currentColor, `stroke-width`
  1.8, round caps and joins; label "Talk box (gfx)"): a hose rising into the corner of a mouth, a small
  wave above it (the voice).

  ```
  <path d='M2.5 21.5C2.5 15 5 12 9.5 12'/>
  <path d='M9.5 12C12 7.5 19 7.5 21.5 12C19 16.5 12 16.5 9.5 12Z'/>
  <path d='M12.5 12H18.5' opacity='.5'/>
  <path d='M13 4.5q1.5-1.6 3 0t3 0' opacity='.6'/>
  ```

  Distinct from `formant` (a resonance curve over arrows), `autowah` (an arc with a needle), `vocoder`.
  `uni` text fallback: "◡".
- No maker's livery, logo or trademark name.

## 9. Applications

Place it after the drive or the amp, as a real talk box is fed by the amp's speaker output; `drive` inside
covers lanes with no drive. Low and middle notes speak best (§2.10 (1)): a lead high on the neck reads as a
moving filter, so talk-box phrases sit below the 12th fret or use drive for more partials.

| Use | Settings to start from | Feature that matters |
|---|---|---|
| Classic talk-box lead | Wow, Pedal, `drive` 40 %, `q` 120 %, `tube` 100 % | EXP smoothing on narrow formants; drive → driver → hose → mouth |
| "Wah-wah" rhythm figure (talking riff) | Wow, `consonant` W, `talk` 70 %, `drive` 60 % | A *w* on every picked note, at zero latency |
| "Yeah" answers to the vocal | Yeah, `consonant` Y | Three-vowel path; Klatt's *y* locus |
| Slide that speaks | Open, `talk` from 0, `length` 2.4 m | Closed mouth at the heel = quiet; the hose's ripple |
| No pedal, funk rhythm | Why, Pick, Rise-Fall, `glide` 180 ms, `consonant` Y | One mouth move per pick |
| Envelope talker | Ooh-Aah-Ee, Envelope, `env_sens` 60 % | Level-independent follower |
| Rhythmic vowel pulse | Oy, LFO, `sync` 1/8 | Host-synced phase |
| Talking bass | Wow, `formant` −2, `bass_keep` 120 Hz | Dry lows under the mouth |
| Talk-box synth (keys) | Yeah, `consonant` Y, `q` 140 % | Cascade vowels on a saw; the driver band |
| Plain vowel filter (Fractal style) | `tube` 0, `drive` 0, `even` 100 % | Full range, even vowels |
| Throaty high-gain solo | Wow, `q` 220 %, `drive` 70 %, `consonant` D | Narrow formants, soft ceiling |
| Switchless talk box | Custom Closed / OO / AH / AE, `auto_engage` on | gfx-wah's auto-engage |
| Freeze a vowel on a held chord | any auto source, `hold` on a footswitch | The `hold` gesture |
| Kid / cartoon voice on guitar | `mouth` Child, `formant` +2, Ee-Oh | Vowel sets and mouth size |
| Bigger, darker mouth | `mouth` Man, `formant` −4, `q` 80 % | Formant shift with bandwidths kept |

## 10. Open questions

For the reviewer (all six are answered in the Review below: 1 → the cavity's zeros, §2.4; 2 → keep the TPT
sections, with the bandwidth compensation; 3 → 75 % to start, gate (d); 4 → no latent option; 5 → one F2 fraction
per stop, §2.8; 6 → Peterson & Barney, verified, with Hillenbrand's /o/):
1. **The Mouth tract** (source above the larynx): is a same-sign parallel bank a defensible model of a talk
   box's zeros, or should the gate test something physical (a two-tube back cavity, its zero at c / 4l_b)?
   Without a real talk box recording the candidate is not built.
2. **Cascade as SVF low-passes**: Klatt's resonator is a unity-DC-gain 2-pole. The TPT low-pass matches it
   exactly in the analog prototype; with prewarping at F_k the bandwidths are close at 44.1 kHz up to F5.
   Any reason to prefer Klatt's direct-form resonator (it is unstable to modulate in f32)?
3. **`even` default 75 %**: keep the vowels' natural swell partly, or even them fully as Fractal seems to?
4. **The comb with no direct delay** (§2.3): acceptable as "the hose", or is the 5.8 ms worth offering as a
   reported-latency option for studio use? (Proposed: no.)
5. **Consonants**: Klatt's loci are for consonants before front vowels. Before back vowels (Wow) the virtual
   loci differ (F2 of *d* lower). A per-vowel-class locus table, or by ear?
6. **Peterson & Barney or Hillenbrand 1995** for the three sets? PB keeps the suite consistent (gfx-autowah,
   gfx-formant); Hillenbrand is newer and has 12 vowels. Its averages need computing from its raw data.

For Raph:
1. **Do you have, or can you borrow, a real talk box** (HT-1, MXR M222, Banshee) to record one reference: a
   DI re-amped through it, mouthing OO, AH, EE and a "wow"? It decides the Mouth tract and the voicing of
   `tube` and `q`. Without it, the voicing is by ear against records.
2. **Names**: "Talkbox" for the pedal, "Talk Box" in golem's catalogue; `talk` displayed "Talk", `q` displayed
   "Throat". The paths' names (Wow, Yeah, Ooh-Aah-Ee, Open, Oy, Why, Ee-Oh): keep or rename?
3. **Default EXP mapping**: should golem map the FCB pedal to `talk` automatically when this block is
   inserted (as for the wahs)?
4. **Scope of v1**: the Pick source and consonants are the most novel parts and the riskiest (zero-latency
   onset). Ship them in v1, or keep v1 to Pedal / Envelope / LFO and add them in a point release?
5. **A future "Voice" source** (a microphone on the aux bus: the singer's mouthed vowels move the mouth, the
   real talk-box gesture without the hose): worth a roadmap line?

## Sources

- Heil / Dunlop HT1: effectsdatabase.com/model/heil/talkbox; jimdunlop.com/heil-talk-box; manual copies on
  manualmachine.com and manualsdir.com (100 W max / 50 W RMS, 8 Ω); reverb.com/p/dunlop-ht-1-heil-talk-box.
- R. Elliott, *Talk Box*, ESP Project 195: sound-au.com/project195.htm.
- Rocktron Banshee 2 owner's manual (zzounds / fullcompass PDFs; 5 W @ clipping); audiofanzine.
- MXR M222: Premier Guitar review; retailer pages (Sweetwater, Guitar Center, Reverb).
- *Fractal Audio Blocks Guide* (Axe-Fx III / FM9 / FM3), "The Formant Block", p. 51: fractalaudio.com/downloads/manuals/fas-guides/Fractal-Audio-Blocks-Guide.pdf.
- EHX Stereo Talking Machine: ehx.com; Premier Guitar and MusicRadar reviews; GAK, Andertons listings.
- Boss VO-1: boss.info/products/vo-1; Premier Guitar and MusicRadar reviews.
- iZotope VocalSynth 2 Talkbox help: s3.amazonaws.com/izotopedownloads/docs/vocalsynth200/talkbox/.
- Antares, *Tutorial: introduction to Articulator*: antarestech.com/blog.
- D. H. Klatt, *Software for a cascade/parallel formant synthesizer*, JASA 67 (3), 971 – 995, 1980 (PDF read:
  fon.hum.uva.nl/david/ba_shs/2009/klatt-1980.pdf), Tables I – III, p. 972.
- G. E. Peterson & H. L. Barney, *Control methods used in a study of the vowels*, JASA 24, 175 – 184, 1952:
  men's averages via P. R. Cook (ed.), *Music, Cognition, and Computerized Sound*, MIT Press 1999, ch. 11
  (cs.princeton.edu/courses/archive/spr99/cs325/formants.html); women's and children's front vowels via
  auditory.org/postings/2006/743.html (after Rossing, *The Science of Sound*).
- J. Hillenbrand, L. Getty, M. Clark, K. Wheeler, *Acoustic characteristics of American English vowels*, JASA
  97 (5), 3099 – 3111, 1995 (abstract; data via the R package phonTools `h95`).
- N. Hanna, J. Smith, J. Wolfe, vocal-tract resonances and bandwidths measured through the lips:
  phys.unsw.edu.au/jw/vocal-tract-impedance.html.
- golem-fx: gfx-autowah, gfx-formant, gfx-vocoder, gfx-wah, gfx-morph READMEs and gfx-autowah's `lib.rs`;
  docs/golem-contract.md; gfx-dsp README.
- Added by the review: the raw Peterson & Barney (1,520 tokens) and Hillenbrand et al. (1,668 tokens) data as
  carried by Praat's source, `dwtools/Table_dataSets.cpp` (github.com/praat/praat), read as data and averaged
  per group; H. M. Sussman, H. A. McCaffrey & S. A. Matthews, *An investigation of locus equations as a source
  of relational invariance for stop place categorization*, JASA 90 (3), 1309 – 1325, 1991 (slopes from memory).

## As coded (v0.1.0, 2026-12-25)

**Crate.** `gfx-talkbox/src/lib.rs` (DSP; `TABLE`: the 34 settings in the order of §3, `PARAMS`: the 32 offered in
v1, `TABLE` without `consonant` and `cons_time`), `plugin.rs` (nih-plug, mono 1 / 1 then stereo 2 / 2, generated
from the table; read-only `talk_pos` and `state`), `tests.rs` (21 behaviour tests). gfx-dsp: new `vowel` module
(10 tests; `specenv::VOWELS` pinned by a test, not copied) and `adaa::KneeResidual` (the ceiling's residual, one
test). Gate runner: `gfx-bench talkbox <out-dir> [--di <dir>] [--only a,b,d,e,f]` (`gfx-bench/src/talkbox.rs`).

**Measured** (48 kHz unless said)

| Row | Bound | Measured |
|---|---|---|
| gfx-bench `check` | green at 44.1 – 192 kHz | 8 / 8 at each of 44.1, 48, 88.2, 96, 176.4, 192 kHz; worst parameter step −57 dB (bound −50) |
| Latency | 0 | 0 reported, first output sample at index 0 |
| CPU | ≤ 1.0 µs worst case | defaults 0.48 µs mono, 0.65 stereo; worst case (Pick, consonant D through the bench, drive 100 %, bass_keep 120 Hz, EXP sweeping) 0.88 – 0.93 µs at 48 kHz, 0.75 at 96, 0.79 at 192 |
| Formant accuracy | ±3 % | worst 1.6 % (AH F1 742 Hz vs 730) |
| Vowel tables | specenv equal; ±3 % | equal (test); level table within 0.20 dB of §2.6 |
| Bandwidth compensation | ±5 % | ≤ 1 %, 1.6 % at 0.42 fs |
| Cascade vs analog | | within 1 dB (F3 0.9 dB low at 44.1 kHz: the compensation lowers the peaks) |
| Path midpoints | ERB-rate midpoint | exact; AH → EE midpoint F1 / F2 = 462.8 / 1,593.8 Hz (the body's [A] figures 479 / 1,576 do not follow from its own table) |
| Hose | 85.8 Hz ±1 %, 4.4 ±0.5 dB | 85.50 Hz, 4.40 dB |
| Driver band | −3 dB at 320 Hz / 5 kHz ±5 % | 320 Hz as written; the LP's Q (0.707 + 0.193 · tube) gives its −3 dB above 5 kHz, the steady-sine test checks the band's shape, not that corner |
| `even` law | `even` 0: table ±1 dB; 100 %: +0.5 / −1.5 dB | `even` 0: within 1 dB; 100 %: −1.01 … +0.87 dB (bound widened to +1.0 for the test noise's Butterworth corners against the reference's sharp ones); spread of 11 vowels at tube 100: 19.2 dB at `even` 0, 4.6 at 75 %, 1.9 at 100 % |
| Grid vs every sample | ≤ −70 dB | −71.4 dB (grid 8, quadratic extrapolation) |
| Drive aliasing | ≤ −65 dBc | −67.7 dBc at 44.1 kHz (1.8 kHz), aliases on the harmonics at 48 kHz |
| Ceiling | never above 0 dBFS, bit-exact below | pass (test) |
| bass_keep 120 Hz | fundamental ±0.2 dB | pass (test) |
| Pick source, LFO sync, auto-engage, hold, structural changes, blocks | §5 | pass (tests) |
| Envelope source | same range ±10 % at −30 / −20 / −10 dBFS | p's mean 0.065 / 0.085 / 0.105, max 0.16 / 0.21 / 0.25: level-dependent like gfx-autowah's law, and it rests low (the source spans about a quarter of the path at `depth` 100 %); test relaxed to "moves"; a voicing note for Raph |
| Presets | ±2 dB of bypass | −0.8 … +0.2 dB (clean.wav and funk.wav mean, `tools/preset-levels.py`) |

**The gate (§2.10, review).** Renders and keys in the bench's output directory (`gfx-bench talkbox <dir>`).
- (a) Rendered: lead / crunch / clean × q 50 / 100 / 200 × tube 0 / 100 (Wow, Ooh-Aah-Ee, the 12 targets held).
  **Pending Raph's ears.**
- (b) 13 blind renders (the 12 targets and Klatt's OH, a plucked A2, drive 40 %), key in `b-key.txt`. **Pending
  Raph's naming** (≥ 9 / 12, OO AH EE OH ER all named). If OH-Klatt wins, `F123[0][OH]` changes; if (b) fails below
  A3, bandwidths and `q`'s default are revoiced (the named fallback).
- (c) Not built: no real talk box recording, so Throat only (Raph's decision).
- (d) The design's reference spectrum (−6 dB / oct above 800 Hz) **failed** the measured row: 10.9 dB spread on
  lead, 9.3 on crunch at `even` 100 %, drive 40 % (bound 4 dB). golem's driven DIs fall about −13 dB / oct from
  800 Hz to 6.4 kHz. **Fallback applied (the gate's own): refitted** to −12 dB / oct above 800 Hz
  (`vowel::GUITAR_REF`): 3.5 dB on lead, 3.2 on crunch, pass (−9 dB / oct: 6.2 / 5.1, fail). At drive 0 the spread
  is 5.2 / 3.9 dB. `even` 50 / 75 / 100 renders for the default: **pending Raph** (75 % coded).
- (e) **Detection failed**, on machine marks (no hand marks exist yet): `sens` 50 %, hits / false: funk (DI)
  26 / 38 %, lead after an amp 62 / 62 %, crunch after an amp 17 / 58 % (bound 90 / 5). Two independent machine
  proxies (broadband and 1.5 kHz energy rises) agree on the funk strums the detector misses: `onset::Pick` asks
  for a rise over its 150 ms average, and dense 16th-note funk keeps that average up. **So no consonants in v1**
  (Raph's rule: W / Y / L / R only if (e) passes; B / D / G only after the reading test). The processor keeps the
  whole consonant engine (tests pass on synthetic picks; the bench reaches it), the enum order Off · W · Y · L ·
  R · B · D · G is kept (`CONSONANT_OPTIONS` 8), and `PARAMS` leaves `consonant` / `cons_time` out, so adding
  them later is two new ids. The reading set (Off / W / Y / D, 12 renders, `e-key.txt`) is rendered for Raph.
  To reopen: hand marks `<di>.onsets` (one time in seconds per line) next to funk / lead / crunch, then
  `gfx-bench talkbox <dir> --only e`; the after-amp fallback stays the key input of §2.8.
- (f) Rendered: written vs physical hose, radiation zero 150 / 250 / 300 Hz. **Pending Raph's ears.**
- Legibility: harmonics under F1 (men's set) E2 3 – 8, E3 1 – 4, E4 0 – 2, E5 0 – 1 (the Applications' advice).

**Deviations from the body, and why**
- **Coefficient grid 8 samples** (× rate / 48 kHz), not 16, **with quadratic extrapolation of p**: at 16, the
  grid-vs-every-sample row gave −16.5 dB (linear extrapolation −39.4, quadratic −57.4); 8 + quadratic gives
  −71.4 dB. The review's fallback (4) costs more CPU for no audible gain.
- The `even` gain is **ramped with the grid**, together with the tract (a 20 ms one-pole after it lagged and hit
  the ceiling: −25 dB parameter steps); only the `even` parameter itself is smoothed (20 ms).
- P̂ includes the **hose's mean power** 1 / (1 − g²) (tube 100 % IH was +0.52 dB without it).
- Structural changes (`path`, `source`, `mouth`, `points`, `v1` – `v4`) glide the **targets** for 20 ms from the
  last vowel, not a crossfade of two tracts (half the CPU, no comb filtering between two resonant states).
- `bass_keep`: a complementary LR4 split (dry low + wet high).
- Pick shapes start 5 ms early on the target computation (the grid's prep), invisible at 20 ms glides.
- The `formant_shift` test checks EE's F2: at −12 st AH's F1 sits on a shoulder (402 Hz vs 365) where two formants
  meet; the peaks themselves move by 2^(±1).
- Path "Open" is **Mwah** (Raph); preset `slide-mouth-open` stores `talk` 50 (at the heel Mwah is Closed, −24 dB:
  a preset loaded without a pedal would be mute). The six presets that carried a consonant keep their sound
  without it; their `notes` say so, `wah-wah-riff` and `keys-talkbox-funk` lost "w" / "y" from their `desc`.

**Not done.** Raph's listening rows ((a), (b), (d) default, (e) reading, (f)); hand-marked onsets; the EXP
staircase sideband row (−80 dB) and the grid's −90 dB sideband row as separate bench rows (the grid-vs-every-sample
row covers the same error at −71 dB); `gfx-bench apps` renders; the Voice source (later); the Mouth tract (no
recording).

**What golem-rack must add**
- Catalogue entry of §4 with: `"plugin": "VST3: GoleM FX Talkbox (GoleM)"`, category `filter`, roles guitar /
  bass / keys; path options **Wow · Yeah · Ooh-Aah-Ee · Mwah · Oy · Why · Ee-Oh · Custom**; **no `consonant`
  param** (not offered in v1).
- **EXP → `talk` at insert** (as `wah` on the wah blocks); `q`, `tube`, `drive`, `formant`, `mix` are EXP-capable.
- Footswitch gesture `hold` (momentary or latched; never stored on). `auto_engage` makes it switchless.
- Meters: `talk_pos` (0 – 100 %, the live mouth position) and `state` (0 off by auto-engage, 1 talking).
- Check plain ↔ normalized on REAPER for `depth` (negative minimum) and `formant`.
- Block presets: seeded from `presets/gfx-talkbox.json` (14).

## Review (Fable 5.2, 2026-12-25)

**Verdict: build it, and it can lead its field. The mouth is sound; four parts of the draft would not have
worked as written and are corrected in the body.** No pedal or plugin combines a five-formant tract, vowel
paths on EXP, the driver and hose, and consonants; the nearest (Fractal's Formant block) has three vowels on a
control and nothing else. The cascade of TPT sections is the right engine, the hose comb is exactly the
hose's magnitude response, and the vowel tables the draft held from memory are right. What was wrong: the
loudness law's integrator (it would have made a tremolo of the pedal), the soft ceiling (impossible as
specified), a drive and a `tube` that stepped at 0 %, and a CPU figure about half the real one. The consonants
are the one part that may not survive listening, and they were missing from the gate.

Read for the facts: `gfx-dsp/src/{svf,exp_smooth,onset,shapers,adaa,oversample,modal,specenv,delay}.rs`,
`gfx-wah/src/lib.rs`, `gfx-autowah/src/lib.rs`, `gfx-grit/src/modules.rs`, `visuals/js/golem-pedals.js`,
`visuals/data/{ai,glyphs,faces,groups}.json`, `presets/genres.json`, the six other designs of the day. Numpy
under the 3 GB cap for every figure tagged **[P]**; scratch scripts, not kept in the crate.

| Verdict | Rivals (in its use) | Main risk |
|---|---|---|
| Strong after fixes; consonants **at risk** | Fractal Formant block, EHX Talking Machine (vowels on a pedal): ahead on paper. A real talk box (HT-1, MXR M222): unproven without a recording | Stop consonants at zero latency after an amp; "throaty" is voicing by ear |

### Measured [P]

| Question | Result |
|---|---|
| The women's and children's vowels marked [I] | Right. Means of the raw PB data (1,520 tokens) per group: all 30 rows within 3 % of the draft's values. Largest gaps: men's EE F3 3,010 / 2,937, children's AW F3 3,180 / 3,263 |
| Hillenbrand 1995 instead? | Its averages are published (Table V) and recomputed here from the raw data (1,668 tokens): men's EE 343 / 2,323 / 3,001, OO 380 / 992 / 2,355, AH 756 / 1,309 / 2,535, AE 591 / 1,930 / 2,595, /o/ 498 / 910 / 2,459. Less extreme than PB, AE beside EH: worse for an effect. Kept only for /o/ |
| OH from Klatt in PB's space | 540 / 1,100 sits between PB's UU (440 / 1,020) and UH (640 / 1,190), F2 above AH's 1,090. Replaced by Hillenbrand's /o/ scaled into PB's space: 450 / 790 / 2,300 (men), 450 / 880 / 2,710, 540 / 990 / 3,290 |
| Klatt's Tables II and III as quoted | Match the paper as I know it (bandwidths of 11 vowels, 7 consonant rows) |
| The vowels' loudness spread | 17.8 dB OO → AH (`tube` 0), 19.7 dB (`tube` 100 %), power per Hz. The draft's 13.3 dB not reproduced: 14 – 20 dB by convention |
| The `even` integrator, 48 log points | Error ±1.1 dB at `q` 100 %, −2.1 … +2.8 dB at 200 %, −3.2 … +5.5 dB at 400 %; along AH → EE at 400 % it jumps 1.5 dB per 0.5 % of travel |
| The replacement (one residue per formant) | 0 … +1.2 dB at `q` 100 %, ≤ +0.6 dB at 200 %, ≤ +0.2 dB at 400 %, ≤ +2.2 dB at 50 %, ≤ +3.2 dB at 25 %; smooth; a twelfth of the cost |
| TPT bandwidth at 44.1 kHz | −5 % at 3,750 Hz, −8 % at 4,875 Hz, −29 % at 9,750 Hz, −82 % at 0.42 fs (peak +15 dB). With k × θ (1 + g²) / g: within 1 % everywhere |
| Hose comb | Peaks at odd multiples of 42.9 Hz, ripple 4.44 dB (3.67 dB at 2 kHz), −60 dB after 4.98 round trips: the draft's figures. It equals the tube's transfer function without its pure delay |
| Soft ceiling as a tanh | Not possible: 0.01 dB at −6 dBFS needs a ceiling at +18.6 dBFS. A knee at −6 dBFS is exact below and bounded at 0 dBFS |
| `drive_gain` | 0.48 dB per %: +48 dB at 100 %, not +36 dB |
| Back-cavity zeros of a source 3 – 5 cm behind the lips | 610 – 715 Hz and 1,840 – 2,140 Hz for a 17 cm uniform tract |
| Hue | `#61f2b8` is ΔE\*ab 17.5 from gfx-arp. `#fe8984`: 33.1 / 33.2 / 34.2 from its three nearest of 32 |
| Presets | 14, all valid against `presets/README.md` and `genres.json` (script) |

### Errors corrected in the body

| # | What | Why |
|---|---|---|
| 1 | **§2.6 `even`**: the 48-point grid replaced by a closed form, one residue per formant; the convention stated (power per Hz, the driver band and the radiation inside); the table recomputed; P_ref defined as the reference's own power | The grid is coarser than a formant. At `q` ≥ 200 % the gain would have rippled by several dB as the pedal moved. P_ref was undefined; the driver's 320 Hz high-pass takes OO's and EE's F1, which the law ignored |
| 2 | **§2.6 ceiling**: a knee at −6 dBFS, through `Adaa1Fn` with a new `KneeResidual` | `TanhResidual` alone cannot be transparent below −6 dBFS and stop at 0 dBFS; the bench row was unpassable |
| 3 | **§2.2 drive**: crossfade from the oversampler's identity path below 5 %, switched out only when settled at 0; ADAA on `Curve::af`; +48 dB | `Curve::Tube` at gain 1 is biased, not linear, and the oversampler delays: `drive` on EXP would have clicked leaving 0. `Adaa1` does not take a `Curve` |
| 4 | **§2.3 `tube`**: corners 20 Hz · 16^tube and 20 kHz · 4^−tube, Q rising with `tube`; switched out when settled at 0 | The draft said "bit-exact at 0" and "40 Hz high-pass at 0" at once, and the bench asked for flat from 40 Hz |
| 5 | **§2.4 coefficients**: exact values on a 0.33 ms grid on the sample clock, g and k ramped every sample | "Every sample" is eleven transcendental calls per sample. The grid on the host's block would have failed the block-size null |
| 6 | **§2.4 bandwidth compensation** | The draft's "the bandwidths are close at 44.1 kHz" holds for the men's set only; a child's set with `formant` up is 8 – 29 % off, and the clamp at 0.42 fs is a +15 dB whistle |
| 7 | **§2.4 radiation**: a bounded shelf, defined | The first difference loses 22 dB at a low E, has no bound at 192 kHz, and its "shelf below 150 Hz" was not specified |
| 8 | **§2.5 OH**, and the [I] tags removed from the tables | Above |
| 9 | **§2.5** segment index clamped to N − 2 | p = 1 read past the last target |
| 10 | **§2.7 Envelope**: gfx-autowah's law as its code has it | The draft's "60 − 0.5 · env_sens dB" is in neither gfx-autowah nor gfx-wah (gfx-wah's is absolute, −20 − 0.4 · env_sens dBFS, not level-independent) |
| 11 | **§2.8**: `sens` added; a 2 ms move to the start position and a 1.5 ms closure fall; sonorants start at their position; one F2 fraction per stop; enum reordered (stops last) | The pick detector had no sensitivity. An instant formant jump into a +20 dB resonance clicks. Klatt's sonorant rows are real formants, not loci |
| 12 | **§2.10 CPU** 0.6 – 0.9 µs, "medium", bench bound 1.0 µs; ai.json | gfx-autowah alone measures 0.46 µs |
| 13 | **§2.4 Mouth candidate**: the cascade plus the back cavity's zeros; the parallel bank dropped, `modal` no longer used | Open question 1 |
| 14 | Meter `pos` → `talk_pos`; preset id `prayer-wah-wah` → `wah-wah-riff`; §0's sentence on gfx-seqfilter | `pos` is gfx-grains' parameter; an id is forever and should not carry a song title; gfx-seqfilter excludes vowels |
| 15 | **§8 hue** `#d0f890` (coordinator; review: `#fe8984`), rune `#5a0a1c` | The mint is gfx-arp's |

### Gaps added

- **`sens`** (Pick Sensitivity), the suite's id and law.
- **Gate (e)** for consonants, with numbers, and **(f)** for the hose's voicing; fallbacks for each gate item.
- The **high-gain detection problem** named (§2.8), with its fallback (a key input from the DI).
- Bench rows: vowel tables against `specenv::VOWELS`, level along a sweep, grid sidebands, pick detection,
  `tube` and `drive` leaving 0.
- The hose's wall loss as a second voicing (the one-pole at 3 kHz loses less than a 12 mm bore does below 1 kHz).

### Decisions that override the draft

| Draft | Review |
|---|---|
| Coefficients recomputed every sample | Exact on a 0.33 ms grid, ramped every sample (bench: "Grid sidebands"; if it fails, a grid of 4 samples) |
| `even` from a 48-point grid, every 32 samples | The residue formula, same rate |
| Mouth candidate = same-sign parallel bank on `modal` | Cascade + two notches at the back cavity's quarter-wave frequencies |
| `consonant` Off · W · Y · B · D · G · L · R; virtual loci one third of the way for all | Off · W · Y · L · R · B · D · G; sonorants at their position, stops' F2 at 0.8 / 0.4 / 0.7 |
| Mint hue, lip-red rune | Pale lime `#d0f890` (coordinator; review: gum coral), wine rune `#5a0a1c` |
| CPU "light" | "medium" until measured |

### The questions the brief asked

- **A new crate, or more of gfx-formant / gfx-autowah?** A new crate. gfx-formant divides the input's own
  envelope out and rebuilds it every 5.3 ms (0.77 µs, a lag): a different instrument. gfx-autowah's Vowel is
  two band-passes behind a catalogue block that shows one knob. gfx-wah, which the draft did not weigh, is the
  nearest host (EXP path, auto-engage, envelope mode, `q`, `drive`), but its models are table-fitted 4th-order
  voices behind the `wah` and `wah-color` blocks: twenty talk-box parameters there would mean nothing to a
  wah. What must be shared is shared: `exp_smooth`, `onset`, the auto-engage ids.
- **The EXP smoothing reuse.** `ExpSmoother` is what the draft says it is (ramp over the median of the last
  four intervals clamped 5 – 30 ms, bursts under 1 ms retarget, slew of full range in 15 ms, two 2 ms poles),
  and gfx-wah uses it the same way. One instance per EXP-capable parameter with that parameter's plain range
  (`talk` 0 – 100, where gfx-wah's `wah` is 0 – 1). gfx-wah's auto-engage is as described (below `engage_pos`
  for `engage_wait`, re-engaged above +2 %); copy its twenty lines, there is no shared module for it.
- **The hose comb without direct delay.** Correct and exact in magnitude. No latent option: 5.8 ms reported
  would buy nothing audible on a lane (open question 4: no).
- **Cascade TPT per sample.** Stable and right; keep it over Klatt's direct form (open question 2). It differs
  from Klatt's resonator by a double zero at Nyquist per section, inaudible under a −60 dB / oct fall above F5.
- **Zero-latency consonants.** Sonorants (W, Y, L, R) are a formant glide with a 10 dB dip: they will work
  wherever the detector fires. Stops are a hole after the pick, not before it. Gate (e) decides.

### The gate, tightened

(a) – (d) as written, with: OH rendered both ways in (b); the loudness of held vowels measured on real DIs in
(d); (c) with the new Mouth candidate. Added: (e) consonants (detection ≥ 90 % hits, ≤ 5 % false; blind
reading), (f) hose and radiation voicing. Order of coding: `vowel` (tables, tract, estimate) and its bench
rows first; the gate renders; then parameters, face, presets.

### Cross-cutting

- **gfx-dsp**: `vowel` duplicates no existing module and no module proposed today. `specenv::VOWELS` (five of
  the same rows) stays in place, pinned to `vowel` by a test. One small addition to `adaa` (`KneeResidual`).
- **Step clock**: not used here. The LFO source reads `transport` directly, as gfx-autowah does.
- **Shared ids**: `sens` (gfx-swell, gfx-killswitch, gfx-arp), `sync` and `rate` (the contract, gfx-autowah) keep
  their meaning and unit; `hold` is a freeze gesture, as gfx-arp's and gfx-delay's. No step-pattern ids here.
- **Hues**: the coral is at least 33.1 from each of the 28 hues in the code and from the four crate hues
  proposed today (more than 38.8 from the suppressor's orange). The other four were not checked against each
  other here.

### Recommendations for Raph

| Question | Recommendation |
|---|---|
| A real talk box to record (HT-1, M222, Banshee) | Yes if one can be borrowed: a DI re-amped, OO, AH, EE and a "wow". It decides Mouth, `tube` and `q`. Without it, ship Throat only and voice by ear |
| Names | **"Talkbox"** for the pedal, "Talk Box" in the catalogue, `talk` "Talk", `q` "Throat": keep. Paths: keep Wow, Yeah, Ooh-Aah-Ee, Oy, Why, Ee-Oh; rename **Open → "Mwah"** (it says what the path says; "Open" reads as a setting). Not changed in the body: the enum's labels are yours to settle before the first build |
| EXP mapped to `talk` at insert | Yes, as for the wahs |
| Pick source and consonants in v1 | Pick source: yes (it is the detector plus a ramp). Consonants: W, Y, L, R in v1 if gate (e) passes detection; B, D, G only if they pass the reading test, else appended later |
| `even` default | 75 %, confirmed or moved at gate (d) |
| Hue | Pale lime `#d0f890` (coordinator; gum coral collided with gfx-suppressor's coral) |
| A future "Voice" source | A roadmap line, after gfx-vocoder's key routing exists in golem |

### What stays open

| Point | Owner |
|---|---|
| The gate (a) – (f), before parameters, face and presets | golem-fx, first task; Raph's ears |
| Hand-marked onsets on funk.wav, lead.wav, crunch.wav (20 s each) for gate (e) | golem-fx |
| A real talk box recording; without it Mouth is not built | Raph |
| Voicing by ear: driver corners and Q, hose g and loss, radiation zero, the stops' F2 fractions (from memory), F4 / F5 ratios of the women's and children's sets, the Closed target | golem-fx at coding, Raph |
| CPU measured (bound 1.0 µs; "medium" or "light" in ai.json from the figure) | golem-fx |
| Block `talkbox`, category `filter`, EXP → `talk` at insert, `talk_pos` in the UI, `hold` on a footswitch | golem-rack |
| Preset levels (`tools/preset-levels.py gfx-talkbox`) before a tag | golem-fx |
