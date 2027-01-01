# gfx-dyneq

> **Status: CODED v0.1.0, 2026-12-25** (Claude Opus 5.5), from the design below (DESIGNED and reviewed 2026-12-25:
> Claude Opus 5.5, Claude Fable 5.2, the Review at the end, whose fixes and recommendations are applied). Displayed
> **"GoleM FX Dynamic EQ"**, new golem block **`dyn-eq`** (proposed, §4.1), VST3 class id `GoleMFxDynEq0001`.
> Measured on the Rust code (details in **As coded**):
> - **Gate** (one band first, then four): bit-transparent at rest at 44.1 – 192 kHz; static bands = gfx-eq's
>   `matched::design` (bells 0.0000 dB, shelves ≤ 0.28 dB); ramps stable (spectral radius ≤ 0.999992); detection
>   −19.2 / −35.0 dB one / two octaves from a Q 2 bell; bass ripple ≤ −103 dBc; attack splatter −54.5 / −60.2 /
>   −81.9 dB (within 0.26 dB of the prototype's model at each of 8 phases); Relative 4.25 dB at −30 / −18 / −6 dBFS.
> - **gfx-bench** `check` 32 / 32 at 44.1 – 192 kHz; latency 0 measured = 0 reported. **CPU** 0.28 µs / sample
>   mono, 0.47 µs stereo, four bands moving at 48 kHz (0.20 µs at rest).
> - **Presets** read on golem's bass DIs and guitar DIs (after gfx-dist + gfx-cab): every active band moves, ≤ 51 %
>   of the time, and reaches at least half its `desc` figure; levels −0.4 … +0.1 dB re bypass. The four voice
>   presets and the keys preset are **unverified** (no voice or keys take).

golem's **dynamic EQ**: four parametric bands (bell, low shelf, high shelf), each a static EQ band whose gain
**also moves with the level of its own frequency region**, only when that region misbehaves. It has zero latency.
Three lanes use it:

- **Bass**: tame the boom only when a low note blooms (the open E, the low A on some necks) and keep the low end
  tight everywhere else; lift the lows when a line moves up the neck and thins out; let the growl come forward
  only when the player digs in.
- **Voice**: cut the 2 – 5 kHz harshness only when the singer shouts; cut the proximity boom only when they eat
  the mic; de-box 300 – 500 Hz only on the vowels that ring there.
- **Guitar**: tame the ice-pick of high-gain chords and the fizz on held notes after the amp and cab; the palm-mute
  boom of a chug; the piezo boom of an acoustic.

A static EQ makes those cuts all the time, so the notes that never misbehaved lose their body or their bite. A
multiband compressor works on whole regions cut by crossovers, too broad for one resonance. A de-esser is one
band tuned to sibilance. This pedal is the precise tool between them: **up to four narrow, placed, signed moves,
each one triggered by its own frequency, level-independent by default.**

| Pedal | What moves | Where | When it should be picked |
|---|---|---|---|
| gfx-eq | nothing, except its one de-harsh bell (cut only, 1.5 – 8 kHz) | static curve | The tone is wrong all the time |
| gfx-deesser | one HF shelf / bell / wide band, zero-crossing weight | sibilance band | The "s" of a voice, cymbal-like fizz (Allround) |
| gfx-mbcomp | 3 – 4 crossover bands, down + lift | broad regions | Levels of whole regions are uneven (strums, a bus, OTT) |
| gfx-spectralcomp | per-bin gains (Live: zero latency, Studio: STFT) | the whole spectrum | Even out many resonances at once ("soothe-like") |
| gfx-ducker Spectral | 16 half-octave bands from a key | where the key sits | Make room for another lane |
| **gfx-dyneq** | **4 bells / shelves, each cut or boost, above or below its threshold** | **chosen frequencies and widths** | **One to four known problems that come and go: a boom, a harsh band, a box, a thin register** |

## 1. State of the art

Survey of 2026-12-25. Tags: **[V]** read in a manual or a primary page (linked) · **[S]** read in a search
summary of the page, not opened · **[I]** inference · **[K]** standard literature, not re-checked · **[P]** our
prototype. Brand names are sound references only; none appears in a name, a parameter or a preset name.

### 1.1 Plugins

| Product | What it does | What we take, or not |
|---|---|---|
| [FabFilter Pro-Q 4, dynamic EQ](https://www.fabfilter.com/help/pro-q/using/dynamic-eq) [V] | Per band a **dynamic range ring of −30 … +30 dB**: "positive (expansion) or negative (compression)" on Bell, Shelving and Flat Tilt. Threshold custom or **Auto** ("constantly adjusts the threshold to the band-limited trigger level"). "A soft knee is used internally… it can start triggering a little bit below the selected threshold". Attack / release in the expanded panel, "at the center position (50 %), the behavior is equal to auto mode"; "attack, release and knee all depend on the processed audio". Trigger: plugin input or external side chain, band-limited by **Band** (the band's own range) or **Free** (low / high cut). An **audition** button plays the trigger | Range as the dynamic move; trigger band = the band's own shape by default; external key; audition. Not taken: the hidden program-dependent knee and times (presets must say what they do), Auto threshold (§1.5) |
| Pro-Q 4 [S] ([SOS review](https://www.soundonsound.com/reviews/fabfilter-pro-q-4), [FabFilter news](https://www.fabfilter.com/news/1733994000/fabfilter-releases-pro-q-4-equalizer-plug-in)) | Version 4 adds attack and release dials (version 3 had none) and sidechain filtering; Spectral dynamics per band triggers "on specific frequencies within that band" | Explicit times. Spectral per-band is gfx-spectralcomp's territory (FFT) |
| [TDR Nova](https://docs.tokyodawn.net/nova-manual/) (free) [V] | "NOVA is a parallel dynamic equalizer": apart from its HP / LP the processing is parallel, which "reduces side effects from nonlinear dynamics". Four bands plus a W-band; each band's dynamics listens to its band by default; threshold, ratio ("an implicit, ratio dependent knee"), attack, release; compressive or expansive ratios; INT SC, EXT SC, INT SC (flat); "Gain is applied after (dynamics) detection" | Ratio + range; the parallel idea is measured in §1.5 and **not** taken (it makes cut shapes depth-dependent, and gains ≤ 3 dB of splatter only below 1 ms attack) |
| Waves F6 ([product](https://www.waves.com/f6), [manual mirror](https://manualmachine.com/wavesaudio/f6floatingbanddynamiceq/6492583-user-guide)) [S] | Six bands, each type, gain, Q, frequency, threshold, range, attack, release; internal / external side chain per band with selectable frequency modes; L/R or M/S per band; mix | Key per band. Not taken in v1: M/S (golem's lanes are mono; open question 6), mix (an EQ against its dry combs) |
| [Sonnox Oxford Dynamic EQ](https://www.soundonsound.com/reviews/sonnox-oxford-dynamic-eq) ([manual](https://media.uaudio.com/support/manuals/dd/Oxford%20Dynamic%20EQ%20Manual.pdf)) [S] | Five identical bands 20 Hz – 20 kHz, shelf / bell, **a static gain and a dynamic target per band**, a "Dynamics" control acting like a ratio, threshold with a **10 dB soft knee**, side-chain filter independent of the band (SC Enabled), external key; Type-3 gain / Q dependency | Static gain + dynamic range per band (the same band serves as plain EQ); a fixed soft knee |
| Weiss EQ1-DYN / Softube Weiss EQ1 ([manual](https://www.softube.com/manuals/weiss-eq1)) [S] | Dynamic bands with threshold and ratio: "between 1:2 and 1:1 the band will boost audio above the threshold", 1:1 – 20:1 attenuates; the original hardware had a fixed ratio | Boost-above as a mode (we keep ratio ≥ 1 and give the direction by `mode`, which reads better than ratios below 1) |
| iZotope Ozone / Neutron dynamic EQ ([Ozone 9 docs](https://s3.amazonaws.com/izotopedownloads/docs/ozone9/en/dynamic-eq/index.html)) [S] | Per band compress / expand above or below a threshold; mastering-oriented | The four quadrants (cut / boost × above / below) |
| [Softube Gambit DS1 manual](https://www.softube.com/manuals/weiss-gambit-series) [S] | "Some refer to this as upwards or downwards compression / expansion, but we prefer the term above or below threshold" | Our `mode` names say the direction and the side: Cut Above, Lift Below, Boost Above, Cut Below |

### 1.2 Live hardware and guitar / bass processors

- **Live consoles**: Klark Teknik's DN9340 graphic EQ carries two "T-DEQ" dynamic filters for threshold-dependent
  EQ ([manual mirror](https://manualmachine.com/klarkteknik/helixsystemdn9340/22773972-operators-manual)) [S];
  Allen & Heath's SQ / Qu consoles have a four-band **DynEQ4** in the FX rack, "straight from the FX rack of dLive"
  ([A&H Dynamic Trio](https://www.allen-heath.com/product/dynamic-trio/), [ProSoundWeb](https://www.prosoundweb.com/?p=36905))
  [S]. Dynamic EQ is a front-of-house tool for voices; four bands is the console norm [I].
- **Guitar modellers**: no dynamic-EQ block was found in Fractal's Axe-Fx III firmware notes or Line 6 Helix's block
  lists ([Fractal wiki, EQ](https://wiki.fractalaudio.com/wiki/index.php?title=EQ)) [S, absence not proven]. The
  Axe-Fx III has a "Dynamic Distortion" block (v20) [S].
- **Bass pedals**: Darkglass ships multiband compression (Microtubes X Ultra) and parallel compression with an EQ
  (Luminal Booster Ultra), not a dynamic EQ [S]. Bass players get the effect today only from multiband compressors
  (gfx-mbcomp §1.1: Boss BC-1X, EBS MultiComp) [I].
- So in a live guitar / bass rack this is **a gap**: the tool exists on consoles and in studio plugins, not on the
  floor [I].

### 1.3 Literature

- **The TPT state-variable filter**: Zavalishin, *The Art of VA Filter Design*, rev. 2.1.0, Native Instruments 2018
  ([PDF](https://www.native-instruments.com/fileadmin/ni_media/downloads/pdf/VAFilterDesign_2.1.0.pdf)) [K]: the
  trapezoidal (topology-preserving) integrators keep the state meaningful when the cut-off and damping move, which
  is why the structure stays clean under audio-rate modulation. Simper (Cytomic), *SvfLinearTrapOptimised2*
  ([PDF](https://cytomic.com/files/dsp/SvfLinearTrapOptimised2.pdf)) [K]: bell = x + k(A² − 1)·v1 with
  k = 1 / (Q·A), the symmetric ("reciprocal") bell, and the shelves, from one structure. This is gfx-dsp `svf`.
- **Matched designs**: Vicanek, *Matched Second Order Digital Filters*, 2016
  ([PDF](https://www.vicanek.de/articles/BiquadFits.pdf)) [V in gfx-eq]: poles by impulse invariance, numerator
  fitted in closed form, no cramping, "suitable for modulation". His peaking filter matches the analog magnitude at
  DC and at the centre in value and slope. gfx-dsp `matched::design` (read in the source) keeps his poles, matches DC
  and Nyquist exactly and fits the one remaining numerator term by least squares over 25 log-spaced frequencies. Its
  cost is the grid (a `powf` and a `sin` per point, ≈ 1 – 1.5 µs per call [I]), and the grid depends only on the
  centre frequency: §2.3 caches it.
- **Dynamic-EQ topologies** [K + P]:
  1. *Gain-modulated bell*: one bell whose gain moves (Pro-Q's natural-phase mode [I]). The cut and boost shapes
     stay the band's shape at every depth.
  2. *Parallel band subtraction*: y = x + (G − 1)·BP(x) with a fixed band-pass (Nova's family [V: "parallel"]).
     Only an output coefficient moves, so the modulation is pure amplitude modulation of the band signal, but a deep
     cut tends to a notch (narrower) and a boost widens: the shape depends on the depth.
  3. *Crossover split, gains per band*: a multiband compressor (gfx-mbcomp), not an EQ.
- **Detector and gain computer**: Giannoulis, Massberg & Reiss, *Digital Dynamic Range Compressor Design — A Tutorial
  and Analysis*, JAES 60(6), 2012 [K]: quadratic soft knee, ballistics in the log domain. golem-fx's own rules:
  relative detection (gfx-deesser, gfx-eq de-harsh), the sliding maximum over 1.2 periods of the lowest content
  (gfx-gate, gfx-mbcomp §2.4), the noise guard on boosts (gfx-transient, gfx-mbcomp §2.5).

### 1.4 What players and engineers ask for [I, from §1.1 – 1.2 and the neighbours' forum sections]

- "Only when it happens": the reason for the tool. A cut that stays on thins the good notes.
- Thresholds that do not need resetting when the input gain, the mic distance or the upstream compressor changes
  (SuprEsser's argument, gfx-deesser's relative detection). For golem this is decisive: **a factory preset is
  picked by golem.fm's AI for a lane whose level it does not know**.
- No pumping and no added grit on bass: a dynamic low band that ripples at the note's period is distortion
  (gfx-mbcomp §2.4 measured 0.27 – 0.5 dB of ripple at release 20 ms on a 41 Hz note).
- Hearing what triggers the band (Pro-Q's audition [V]) and what is removed (gfx-mbcomp's `delta`).

### 1.5 What the prototypes decided [P]

**(1) How the dynamic gain enters the filter** (`topo.py`, 48 kHz, a 100 Hz sine at −6 dBFS in a 100 Hz Q 1
bell, the gain stepping 0 → −12 dB with a one-pole attack τ; energy above 1 kHz in a 70 ms window around the
step, re the window's total):

| Attack τ | Per-sample k-modulated bell | Control tick 16 samples + linear TPT-coefficient ramp | Parallel BP subtraction |
|---|---|---|---|
| 0 (step) | −48.2 dB | −44.7 dB | −54.1 dB |
| 0.1 ms | −47.4 dB | −46.3 dB | −53.6 dB |
| 0.5 ms | −55.1 dB | −55.0 dB | −57.7 dB |
| 1 ms | −60.9 dB | −60.7 dB | −61.9 dB |
| 10 ms | −82.4 dB | −82.5 dB | −82.9 dB |

- From 0.5 ms the splatter is set by the **gain trajectory**, not the topology: the tick + ramp is within 0.1 dB of
  per-sample updating, and the parallel form gains at most 2.6 dB. Under 0.5 ms the tick costs up to 3.5 dB and
  the gain step itself dominates.
- Linear interpolation of the TPT coefficients between two bells at different gains (1 kHz, Q 2): the midpoint
  differs from the exact bell at the middle gain by **0.000 / 0.003 / 0.022 / 0.170 dB** for steps of 1 / 3 / 6 /
  12 dB. Within one tick at the fastest attack (0.5 ms: 49 % of the remaining distance per tick) the gain moves
  ≤ 4 dB on a band of range 8 dB and at most 14.6 dB at the 30 dB limit: the ramp's midpoint is then off by ≈ 0.01 dB
  and ≈ 0.25 dB for one tick, inaudible against the move itself.
- **Decision**: the gain-modulated symmetric bell (topology 1) with its coefficients computed per **control tick
  of ≈ 0.33 ms** and ramped linearly in the TPT form (gfx-dsp `set_coefs_ramped`; gfx-deesser and gfx-eq do the
  same every 32 samples with `set_biquad_ramped`), and an **attack floor of 0.5 ms**. The prototype used the bilinear
  bell (only k moves); the pedal's matched sections move g as well: the review checked that every interpolated set
  between any two matched designs of the parameter space stays stable (§2.9, item 3).

**(2) Which threshold reference** (`rel.py`, golem's bass DIs `finger` and `pick`, 8.4 s each; detector as §2.4;
percentiles over the samples where the full band is above −50 dBFS):

| DI · band | Relative (band − full band) p5 / p50 / p95 | Absolute dBFS p5 / p50 / p95 |
|---|---|---|
| finger · bell 100 Hz Q 1 | −29.8 / −6.9 / −2.5 dB | −60.5 / −26.4 / −17.9 |
| finger · low-pass 150 Hz (low shelf) | −19.1 / −5.4 / −1.4 | −49.0 / −24.2 / −16.5 |
| finger · bell 250 Hz Q 1.4 | −49.2 / −12.2 / −3.5 | −80.5 / −29.1 / −21.1 |
| finger · bell 800 Hz Q 1.4 | −65.6 / −27.0 / −17.0 | −96.7 / −44.2 / −35.1 |
| pick · bell 100 Hz Q 1 | −10.4 / −5.1 / −2.7 | −32.4 / −25.1 / −20.3 |
| pick · low-pass 150 Hz | −7.4 / −4.1 / −2.3 | −29.9 / −24.1 / −19.9 |
| pick · bell 800 Hz Q 1.4 | −31.5 / −26.0 / −19.6 | −54.2 / −45.3 / −37.4 |

- Relative detection is usable on a bass's low band: the notes whose fundamental takes over reach −2.5 dB while the
  median sits at −5 … −7 dB, so a threshold of −5 dB acts on the top quarter. The span is **narrow near 0 dB on the low
  band of a bass** (4 – 5 dB from p50 to p95, a ceiling near −1 dB), with two consequences (review, measured on the
  same DIs):
  - **The largest cut a Relative band can reach is about slope × (ceiling − threshold)**: at −5 dB and 4:1 with the
    6 dB knee, 1.5 dB at p95 and 3.1 dB at the very top, whatever the range says. Low-band presets therefore use a
    high ratio (10:1) and a 2 dB knee, and their `desc` states the cut they reach (§6).
  - **Relative reads the region's share of the spectrum, not its loudness.** A note played twice as hard with the same
    tone reads the same. What it catches is a fundamental that dominates its note (a resonance of the instrument or
    the cab, a round note near the neck), a harsh band that grows faster than the voice, a pick attack. A note that is
    simply louder than its neighbours is gfx-comp's job, or Absolute detection.
- **The rest of the signal as the reference** (band re full band minus band, both over 40 ms) was measured by the
  review: on the 100 Hz band p50 → p95 spans 6.2 dB instead of 4.3 (finger) and 3.8 instead of 2.4 (pick). Not enough
  to pay for thresholds above 0 dB and a second window: the full band stays the reference.
- An **Auto** reference (the band re its own slow average, like Pro-Q's Auto threshold) was tried with a 4 s
  average of the level **in dB**: medians of +10 … +25 dB after 8 s. The review found the cause: a dB-domain mean is
  pulled down by the gaps between notes. Averaging the band's **share in power**, gated on activity and seeded at the
  first note, settles in about 2 s (medians +0.3 … +1.3 dB after 2 s on the low bands, +3 … +6 dB during the first 2 s).
  So an adaptive reference is feasible, and it would make thresholds portable between instruments (0 dB = "as much
  as usual"). It is still **not in v1**: its first 2 s and its behaviour at a scene change (the tone changes, the
  average lags 3 s) need a prototype and voice takes. `detect` can take it later as a third option (enums grow at
  the end). Relative is the default and Absolute stays for keyed and expert use.

## 2. Design

### 2.1 Signal path (mono core; 2 / 2 runs one audio path per channel with linked detection)

```
            ┌──────────────────────────────── audio, in series ─────────────────────────────────┐
in ─────────┼─▶ band 1 ─▶ band 2 ─▶ band 3 ─▶ band 4 ─▶ level ─▶ out                           │
            │   (each: matched bell / shelf at G_b(t) = gain_b + dyn_b(t), TPT SVF, ramped)     │
            └───────────────────────────────────────────────────────────────────────────────────┘
in ──┬─▶ detection filter_b (band's own shape, 4th order) ─▶ |·|², RMS 5 ms, sliding max W_b ─┐
     └─▶ full band: RMS 5 ms, sliding max 40 ms, release 300 ms ──────────────────────────────┤
key (aux, mono) ─▶ the same two readings for Key Band / Key Wide ─────────────────────────────┤
                                                                                              ▼
            per control tick (≈ 0.33 ms):  level_b (dB, Relative or Absolute) ─▶ gain computer (mode,
            threshold − sens, ratio, knee, range × amount, guard) ─▶ ballistics in dB (attack / release × time)
            ─▶ dyn_b ─▶ matched design at G_b ─▶ TPT coefficients, ramped over the next tick
```

- **Detection is feed-forward from the input** (or the key), never from the EQ's output, so bands do not interact
  through their detectors and a band's own cut never changes what it hears.
- **Bands in series**, each a minimum-phase second-order section: the phase moves only around a band that is
  cutting or boosting, by the amount of that cut or boost (a natural-phase EQ). No crossover, no all-pass, no
  latency.
- A band at exactly 0 dB (its static gain 0 and its dynamic gain settled at 0) outputs its input **bit for bit**:
  once |G_b| < 0.001 dB and its ramp has ended, the band **passes its input sample through and discards the filter's
  output**, while the filter keeps running on that input, so it re-enters without a click (the jump at that threshold
  is ≤ 10⁻³ dB). Forcing the mix to (1, 0, 0) is not enough: `Svf`'s ramp accumulates steps and does not land exactly
  on its target. The dynamic gain is snapped to 0 when its target is 0 and it is under 0.001 dB (gfx-deesser's rule),
  so a resting band does reach that state. With every band at 0 dB the pedal nulls its bypass exactly.
- **Layouts**: 1 / 1 first, 2 / 2 second (contract: a dynamic EQ before an amp must not turn the lane stereo); the
  key is a mono auxiliary bus in both.

### 2.2 Bands

Per band b ∈ 1 … 4:

- **Shape** `b<n>_shape`: Off · Bell · Low Shelf · High Shelf (Off = the band out, its detector idle). Notch and
  tilt can be appended later.
- **Frequency** 20 – 20,000 Hz (held ≤ 0.45 fs: 19.85 kHz at 44.1 kHz), **Q** 0.1 – 10 (on shelves: the corner's
  resonance, 0.707 = Butterworth-like, **held ≤ 2**: above it the matched shelf is off by 1.7 dB at Q 3 and has no
  valid design at Q 10, review §2.3), **static gain** −24 … +24 dB.
- **Total gain** G_b = `gain` + dyn_b, held within ±30 dB.
- **Prototype**: gfx-dsp `matched::Analog::bell(Q, G)` / `low_shelf` / `high_shelf` (the same analog curves as
  gfx-eq: a dynamic band and a gfx-eq band with the same settings and no dynamics give the same response).
- **Design per tick** (new in gfx-dsp, §2.3): `matched::Plan::new(f, fs)` when the frequency moves, then
  `plan.design(proto)` when the band's total gain, Q or shape moved (a band at rest costs no design).
- **Realisation**: `SvfCoefs::from_biquad`, then `Svf::set_coefs_ramped(c, T)` so the coefficients reach the new set
  linearly over the next tick. A cut is the exact reciprocal of the boost of the same size (§2.3, orientation).
- **Shape changes** (Off ↔ shape: none needed, the band's gain ramps from 0 dB; Bell ↔ Low Shelf ↔ High Shelf):
  a second SVF per band and channel takes the new shape and the two crossfade over 20 ms (equal gain: they are the
  same signal path at 0 dB). Preallocated.

### 2.3 Control tick and the matched design

- **Tick** T = round(fs / 3,000) samples: 15 at 44.1 kHz, 16 at 48 kHz, 29 / 32 at 88.2 / 96 kHz, 59 / 64 at
  176.4 / 192 kHz. The same 0.33 ms at every rate, so the attack floor (0.5 ms) and the prototype's figures hold.
- **Per tick and band**: the level in dB (two `log10`), the gain computer, the ballistics; then, **only if the total
  gain moved by more than 0.005 dB or `q` / `shape` / `freq` moved**, one matched design and one TPT conversion.
  Detection filters are retuned on the same tick when `freq`, `q` or `shape` move (their coefficients ramp too).
- **`matched::Plan`** (new, gfx-dsp; replaces the draft's `design_closed`, see below). `matched::design` spends its
  time on a grid that depends only on the centre frequency: 25 log-spaced points, each a `powf` and a `sin`.
  `Plan::new(f0, fs)` computes that grid once (ω_k, Ω_k = ω_k / ω0 and the three φ terms per point, ω0, π / ω0);
  `plan.design(proto)` then runs the same least-squares fit on the cached points: per point one analog magnitude
  (a division), a few products and one more division. Expected ≈ 0.3 µs per call [I] instead of ≈ 1 – 1.5 µs; a
  moving `freq` rebuilds the plan (≈ 1.2 µs per tick [I], only while it moves).
  - **Same numbers as `matched::design` for a bell**: the operations and their order are `design_direct`'s, so a
    dynamic band at rest is gfx-eq's bell bit for bit (unit test: `Plan::new(f, fs).design(Analog::bell(q, g))
    == design(Analog::bell(q, g), f, fs)` on a grid).
  - **Orientation by pole frequency** (new rule, in `Plan::design` only). `matched::design` inverts a section when its
    poles are more damped than its zeros. On the RBJ shelves both sides have the same damping (ζ = 1 / 2Q), so that
    test is decided by rounding, and the wrong side puts the impulse-invariant poles at f0 · √A, above Nyquist for a
    high shelf near the top: no valid design for a +12 dB high shelf at 21.6 kHz or ±24 dB from 16 kHz at 48 kHz, and
    boosts that do not mirror cuts (review, numpy port of the source). The plan takes its poles from **the side
    whose natural frequency √(c0 / c2) is lower** (low shelf: the boost; high shelf: the cut) and, when they are
    equal (bells), from the less damped side as today; the other direction is the inverse. Every design is then valid
    and a cut is the exact reciprocal of its boost.
  - `matched::design` itself is **not changed** (no existing render moves); its shelf orientation is a finding for the
    maintainer (Review, recommendation 2).
- **Why not a single-point form** (the draft's `design_closed`: DC, Nyquist and the centre, no fit; not Vicanek's
  own peaking form, which matches the centre in value and slope and was measured too: 0.93 / 1.32 dB at ≤ 12 kHz,
  1.33 / 2.38 dB at 0.45 fs, no better than the fit).
  Measured by the review on bells Q 0.1 – 10 and shelves Q 0.1 – 2, centres 20 Hz – 0.45 fs, error re the analog
  prototype up to 0.9 × Nyquist, the same at 44.1 / 48 / 96 / 192 kHz (both with the orientation rule):

  | Worst error, dB (gain ≤ 12 dB / ≤ 30 dB) | Least-squares fit (`Plan`) | Single point at the centre |
  |---|---|---|
  | Bell | 1.30 / 2.31 | 2.64 / 4.25 |
  | Low / high shelf, Q ≤ 2 | 0.99 / 1.26 | 2.26 / 2.59 |
  | Bell, centre ≤ 12 kHz at 48 kHz | 0.81 / 1.19 | 0.73 / 1.03 |
  | High shelf 8 kHz, Q 0.3 – 2, ±6 / ±12 dB | 0.40 / 0.76 | 0.56 / 1.28 |

  The single point is as good up to 12 kHz and twice as far off above it and on shelves, for a saving that the
  cached grid already gives. **The draft's gate (0.5 dB at ±30 dB up to 0.45 fs) cannot be met by either form, nor
  by `matched::design`**: the figures above are the bench's bounds (§5).
- **Validity** (review): over that whole grid, 14 gains × 30 centres × every Q × 4 rates, the plan's design is finite,
  stable, minimum-phase (so its inverse is stable) and has a TPT form with g > 0 and k > 0. Shelves above Q 2 are
  not: Q 3 is off by 1.7 / 2.1 dB, Q 5 by 3.5 / 11 dB, Q 10 has no valid design at 16 – 26 points of the grid. Hence
  the hold at Q 2 on shelves (§2.2).
- **Fallback, on CPU only** (if the bench's CPU row fails with the plan): a gain table per band of plan designs at
  2 dB steps over the span the band can reach ([gain − range, gain + range]: ≤ 31 entries), rebuilt one entry per
  tick when `freq`, `q`, `gain` or `shape` change, read by linear TPT interpolation between neighbours (§1.5:
  ≤ 0.003 dB at 3 dB steps). gfx-ducker's Spectral bells already read coefficient tables this way.

### 2.4 Detection

- **Detection filter of a band = its own shape, 4th order**, from fixed-coefficient TPT sections (gfx-dsp `Svf::set`,
  bilinear: detection only) retuned per tick while `freq` / `q` / `shape` move:
  - Bell: a **4th-order Butterworth band-pass of the bell's width** (−3 dB edges f0 · (√(1 + 1/(4Q²)) ∓ 1/(2Q)),
    Q held ≥ 0.35 here), flat across the band. Two band-pass sections from the low-pass prototype's pole
    p = (−1 + j) / √2: a = p / (2Q), s± = a ± √(a² − 1) (complex), section centres f0 · |s±| (their product is f0²),
    both with Q_s = |s| / (−2 Re s). Q 2 at 1 kHz: 836.5 Hz and 1,195.5 Hz, Q_s 2.874. The pair is scaled to unity at
    f0 by 1 / ∏|H_i(f0)|, with |H_i(f0)|² = 1 / (1 + Q_s² (t0/t_i − t_i/t0)²) and t = tan(π f / fs) (the realised,
    prewarped sections). A section centre is held ≤ 0.45 fs.
  - **Why not the draft's two equal band-passes at 0.644 Q** (review, computed): one octave from the centre of a Q 2
    bell that pair reads −13.5 dB and two octaves away −27.7 dB (12 dB per octave beyond, not 24); the Butterworth
    band-pass of the same width and the same cost reads **−19.1 dB and −35.0 dB**. On golem's bass DIs the leak is
    audible in the readings: the 2.5 kHz band's median is 5 dB lower with the Butterworth filter (−45.4 against −40.0
    on `finger`), the 800 Hz band's 2.3 dB lower, the 100 Hz band's within 0.5 dB. A wide band stays wide (Q 1:
    −7.8 dB one octave away): a band hears what its bell covers.
  - Low Shelf: a 4th-order Butterworth low-pass at `freq` (sections Q 0.541 / 1.307).
  - High Shelf: a 4th-order Butterworth high-pass at `freq`, with a 2nd-order low-pass at min(4 · `freq`, 18 kHz,
    0.45 fs), so air and cymbal bleed above the region do not trigger it (gfx-deesser's cap).
  - Unity gain at the centre (bell) or in the pass band (shelves): a sine in the band reads its own level.
  - **The filter has a rise time**: the envelope of a band B = f0 / Q Hz wide needs ≈ 0.4 / B to rise [I] (0.3 ms at
    3 kHz Q 2, 4 ms at 250 Hz Q 2.5, 8 ms at 50 Hz Q 1, 80 ms at 50 Hz Q 10). A narrow low band cannot act faster
    than that, whatever its attack; the help of `b<n>_attack` says so.
- **Reading** (gfx-mbcomp §2.4, bass-safe): RMS one-pole 5 ms of the squared detection signal, then a **sliding
  maximum over W_b**, and the larger of that and the sliding peak − 3 dB (so an onset is seen at once).
  W_b = gfx-dsp `sidechain::window_secs(f_low, 1)` = clamp(1.2 / max(f_low, 30 Hz), 8 ms, 40 ms) (the suite's one
  rule; the draft's own clamp at 5 ms is dropped), f_low = the detection band's lower −3 dB edge: bell
  f0 · (√(1 + 1/(4Q²)) − 1/(2Q)) with the bell's Q; low shelf 30 Hz (40 ms); high shelf `freq`. A 100 Hz Q 1 bell:
  f_low = 61.8 Hz, W = 19.4 ms; a 3 kHz band: 8 ms. Costs stated as in gfx-mbcomp: a hold of W before the release
  starts; the RMS reads the top of its own ripple (+0.8 dB at 41 Hz). gfx-dsp `envelope::SlidingMax` (O(1)), sized
  at `prepare` for 40 ms at 192 kHz.
- **Full-band reference** (for Relative): the same reading on the whole input with W = 40 ms, then a one-pole
  release of 300 ms in dB (fast up, slow down: gfx-deesser). During a note's decay the band falls faster than the
  reference, so a band acts at the bloom and lets the tail go.
- **`detect`** (global): **Relative** (default): level_b = band − full band. Under 0 dB for a band source, apart from
  the windows' slack and the peak path on a clipped signal (a square's fundamental peaks 2.1 dB over the square): on
  the DIs the 100 Hz band tops at −0.7 dB. **Absolute**: level_b = band in dBFS, calibrated on a sine's peak (a sine
  at −18 dBFS peak reads −18: 10 · log10 of twice the mean square). Same id, options and order as gfx-deesser's `detect`.
- **Source `b<n>_sc`**: **Band** (the input through the band's detection filter) · **Wide** (the whole input) ·
  **Key Band** (the key through the band's detection filter) · **Key Wide** (the whole key).
  - In Relative mode, Key Band reads key band − key full band (the key's own balance).
  - Wide and Key Wide **always read Absolute** (a wide signal relative to itself is 0 dB); their help says so.
  - **No key routed** (Windows / macOS today, or a block without `key`): the key reads silence, which is under
    the floor below: the band's dynamic gain stays 0 dB in every mode. Never a boost into silence, and never a
    Cut Below held on by a missing key.
- **Floor**: when the full band of the source (input or key) is under −80 dBFS, **the band's target is 0 dB in every
  mode** and its gain releases. The draft set level_b = −200 dB there, which is right for Cut Above only: a Below
  mode would have read "far under the threshold" and Cut Below would have cut fully on silence or on an unrouted
  key. A band gate (Cut Below) therefore opens again under −80 dBFS, where there is nothing left to gate.
- **Stereo**: one reading per channel, then `link` (0 – 100 %): level_c = link · max(L, R) + (1 − link) · own, per band.
  The full-band reference is linked the same way. 1 / 1: one channel.

### 2.5 Gain computer, ballistics, face macros

Per band, at each tick, with L = level_b and the effective values below:

- **Threshold** T = `b<n>_thresh` − s for Above modes, T = `b<n>_thresh` + s for Below modes, s = `sens`: positive
  Sensitivity always means **more action**, whatever the mode.
- **Slope** r = 1 − 1 / `b<n>_ratio` (ratio 1 – 20). **Knee** w = `knee` (0 – 24 dB, default 6), quadratic
  (Giannoulis et al.).
- **Overshoot** o = L − T (Above modes) or T − L (Below modes); d = r · o for o ≥ w/2, r · (o + w/2)² / (2w) inside the
  knee, 0 under it.
- **Range** R = `b<n>_range`: d is capped at R. **Amount** then scales the move: the band's dynamic gain target is
  ± min(d, R) · `amount` / 100, held within ±30 dB. (The draft scaled only the cap: above 100 % nothing changed on a
  band that was not at its range, which is most bands most of the time, and under 100 % the move was clipped, not
  scaled. gfx-mbcomp's Amount scales the slopes: the same idea.)
- **What a Relative band can reach**: level_b has a ceiling (≈ −1 dB on a bass's low band, §1.5), so d ≤ r · (ceiling
  − T) there. A 6 dB cut needs a threshold 7 dB under the ceiling at 10:1; the bench's "Preset readings" row checks
  each preset against the cut its `desc` states.
- **Direction** (`b<n>_mode`):

  | Mode | Acts when | Gain | Uses |
  |---|---|---|---|
  | **Cut Above** (default) | the region is louder than T | −d | boom, harshness, box, fizz, proximity (downward compression of the band) |
  | **Lift Below** | the region is quieter than T | +d, guarded | thin register up the neck, presence of a backed-off singer (upward compression) |
  | **Boost Above** | louder than T | +d | growl when dug in, snap when picked hard (upward expansion) |
  | **Cut Below** | quieter than T | −d | hiss / hum region only in quiet passages, a band gate (downward expansion) |

- **Guard on boosts** (Lift Below, Boost Above; gfx-mbcomp's law): with A the source's **absolute** band level and
  `guard` (−96 … −36 dBFS, default −72), a boost never exceeds max(0, A − `guard`) (applied after Amount). Noise at or under the guard gets
  0 dB; a decaying tail is lifted less and less. Cuts are unguarded (cutting noise is harmless).
- **Ballistics in dB** at the tick rate: the gain moves toward more action with `b<n>_attack`, back with
  `b<n>_release`, both × `time` / 100; one-pole coefficients for one tick. Attack 0.5 – 200 ms (the floor of §1.5,
  still applied after `time`), release 10 – 2,000 ms.
- dyn_b is reported as the signed meter `b<n>_dyn` (dB, + = boost).
- **`amount`** (0 – 200 %): scales every band's dynamic move. 0 % = the static EQ alone (the dynamic part off),
  100 % = the bands as set, 200 % = twice the move (held ≤ 30 dB). The EXP target: a "how much taming" pedal.
- **`sens`** (−24 … +24 dB): shifts every threshold toward more action (+) or less (−). The one knob to adapt a
  preset to a player who hits harder or a mic that is brighter. On a Relative low band of a bass its useful throw is
  about ±3 dB (the readings span 5 dB): the help says so, and the full range serves Absolute and the upper bands.
- **`time`** (10 – 400 %): scales every attack and release (gfx-mbcomp's id and meaning).
- **`level`** (−24 … +12 dB): output. No auto gain: the static part is the preset's choice and is levelled in the
  preset (`presets/README.md`, "Before a release tag"); the dynamic part only removes what sticks out.

### 2.6 Listening aids, meters, bypass

- **`audition`** (Off · Band 1 · Band 2 · Band 3 · Band 4): the output becomes what band n's detector hears (its
  detection filter on its source, the key included), at unity in its band: Pro-Q's audition [V], gfx-deesser's
  `listen`. 10 ms crossfade. Setup only.
- **`delta`** (bool): output − input (zero latency, so the dry is aligned by construction): hear what the
  dynamics and the static curve change. 10 ms crossfade. Setup only.
- **Meters** (read-only parameters, golem contract): `b1_dyn` … `b4_dyn` (signed dB, the current dynamic gain of
  each band, linked value in stereo), `gr` (the largest dynamic cut of any band, dB ≥ 0, as gfx-comp's `gr`). Each
  meter is the maximum magnitude over the block, so a short action is not missed.
- **Bypass**: nih-plug `make_bypass`, 10 ms crossfade, no tail (no `trails`).

### 2.7 Latency, CPU, real time, sample rates

- **Latency 0** at every setting. No lookahead in v1: the first 0.5 – 1 ms of an onset passes before the cut,
  inaudible on booms and harshness (which are sustained), audible only on percussive peaks, which are gfx-comp's
  and gfx-transient's job (open question 4).
- **CPU estimate** per mono sample at 48 kHz, four bands on, source Band [I]: audio SVFs with their ramps ≈ 20 ns,
  detection (eight TPT sections, squares, one-poles, ten sliding maxima with the full-band reader) ≈ 100 ns, tick
  work (two `log10`, gain computer, ballistics per band; a plan design + TPT conversion ≈ 0.4 µs only for a band
  whose gain moves) ≈ 30 ns at rest and ≈ 130 ns with all four bands moving: **≈ 0.15 – 0.25 µs**. Stereo ≈ 1.6×; a
  Key source adds one detection path per band. The draft's 0.17 µs counted the single-point design and one sliding
  maximum too few; gfx-mbcomp, with as many detectors, was estimated lower than it measured (0.48 µs). Budget:
  **≤ 0.5 µs mono** (golem.fm's "light" class), measured in the bench; between 0.5 and 0.8 µs the pedal ships as
  "medium" and the table fallback (§2.3) is tried.
- **Real time**: everything preallocated at `prepare` (sliding-max rings for 40 ms at the highest rate, two SVFs per
  band per channel, the key path); no allocation, lock or I/O in `process`. State in f64 (gfx-dsp numerics policy).
- **Sample rates 44.1 – 192 kHz**: tick and windows in seconds; frequencies held ≤ 0.45 fs; the matched design
  removes cramping, so a 10 kHz bell has the same shape at 44.1 and 192 kHz (bench row). Denormals flushed (gfx-dsp
  rule 4).

### 2.8 Reuse and what is new

| From | What |
|---|---|
| gfx-dsp `svf` | `Svf`, `SvfCoefs::from_biquad`, `set_coefs_ramped` (audio and detection filters) |
| gfx-dsp `matched` | `Analog::bell / low_shelf / high_shelf`, `Biquad`, the fit of `design_direct`; **new `Plan`** (cached grid, orientation by pole frequency, §2.3) |
| gfx-dsp `envelope`, `sidechain` | `SlidingMax`, `window_secs` (the window rule); the relative idea of gfx-deesser / gfx-eq's de-harsh (their code stays theirs) |
| gfx-dsp `smooth`, `exp_smooth` | parameter smoothing; the EXP rule on `amount`, `sens`, `level`, `b<n>_gain`, `b<n>_freq` |
| gfx-mbcomp | the bass-safe reading (W rule, peak − 3 dB vs RMS), the guard law, `amount` / `time` semantics, signed meters |
| gfx-ducker, gfx-gate | `Effect::process_with_key`, the aux key bus, gfx-bench `Options::key` |

New code: the crate (bands, detection with its Butterworth band-pass, gain computer, macros) and `matched::Plan`
with its tests. No existing render changes (gfx-dsp gains a type, `matched::design` is untouched). None of the six
other designs of 2026-12-25 adds to `matched` or needs a matched bell (gfx-suppressor's notches are bilinear `svf`
bells by design), so nothing is duplicated.

### 2.9 The hard problems, and the gate before the rest is coded

1. **Modulation splatter and bass ripple.** A dynamic band is an amplitude modulator of its region. Answers: the
   0.5 ms attack floor (§1.5), ballistics in dB, the sliding maximum over W_b. To prove on the coded band: bench rows
   "Bass ripple" and "Attack splatter".
2. **The matched design per tick** (new numerics: the cached plan and the orientation rule). The review's numpy port
   gives the bounds of bench row "Matched plan"; the fallback is a table, on CPU only (§2.3).
3. **TPT coefficient ramps between designs**: an interpolated set must stay a stable filter. With zero input the
   state moves by M = [[2a1 − 1, −2a2], [2a2, 1 − 2a3]]; the review drew 20,000 random pairs of plan designs over the
   whole parameter space (any shape, Q, gain, centre) and nine points along each ramp: spectral radius of M < 1
   every time (worst 0.99997), and 20,000 consecutive random ramps under white noise stay bounded.
   Bench row "Ramp stability" repeats it on the code.
4. **Relative thresholds on a bass's low band crowd near 0 dB**, and Relative reads a share, not a loudness
   (§1.5 (2)): low-band presets use 10:1 and a 2 dB knee; the help says so; the bench reports the p50 / p95 of every
   preset's band reading on the DIs and the cut it reaches, so a preset's threshold sits where its band actually
   plays and its `desc` tells the truth.
5. **Thresholds follow the lane's tone.** Relative removes the level from the question, not the spectrum: the same
   3.5 kHz threshold is always on behind a bright amp and never on behind a dark one. The answers in v1 are
   `sens`, the meters and presets measured on golem's DIs; the real answer is the adaptive reference (§1.5 (2)),
   first candidate to append. **No voice take exists yet**: the four voice presets' thresholds are estimates until
   one is recorded (Review, recommendation 5).
6. **Overlapping bands** (two bands on the same region): each detector hears the input, not the other band's
   output, so the two cuts add; stated in the help, and it is how "two bands, one cut above and one lift below"
   make a band leveller (Applications).
7. **Lift Below reads low during every decay.** The reference releases in 300 ms, so while a note dies the band's
   relative level sits a few dB under its steady value (3 dB at 10 dB / s) and far under it in a muted gap, where the
   guard takes over. A Lift Below threshold is therefore set a few dB under the steady reading, and the guard is
   what keeps the gaps clean: both are in the bench ("Guard" row, on a decaying note).

**Gate**: gfx-dsp `matched::Plan` + one band (Bell, Cut Above, source Band, Relative) in gfx-bench, against rows
"Matched plan", "Ramp stability", "Transparency", "Selectivity", "Bass ripple", "Attack splatter" and "Level
independence". Faces, presets and the key come after.

## 3. Parameters

All ranges linear (contract); enums only grow at the end; no default depends on another parameter. The band
defaults differ per band but are constants (as gfx-mbcomp's). **The fresh plugin is a gentle tamer**: band 1 cuts a
blooming 100 Hz, band 3 a shouting 3 kHz, band 4 a fizzing top, band 2 is a flat bell ready to use; Relative
detection, so it does something sensible on bass, voice and guitar alike.

### 3.1 Front panel (the face)

| id | Name | Kind | Range | Default | Unit | Smoothing | EXP | Help |
|---|---|---|---|---|---|---|---|---|
| `amount` | Amount | float | 0 – 200 | 100 | % | 20 ms | ✓ | Scales every band's dynamic move: 0 = the static EQ alone, 100 = as set, 200 = twice |
| `sens` | Sensitivity | float | −24 – +24 | 0 | dB | 20 ms | ✓ | Moves every threshold toward more action (+) or less (−), whatever the band's mode. A bass's low band answers within ±3 dB |
| `time` | Time | float | 10 – 400 | 100 | % | 50 ms | | Scales every attack and release |
| `level` | Level | float | −24 – +12 | 0 | dB | 20 ms | ✓ | Output level |

`detect` is **not on the face** (review): it changes what every threshold means, so flipping it under a preset
leaves the bands dead or always on. It is an expert setting that a preset carries (§3.3).

### 3.2 Bands, × 4: `b1_` … `b4_`

Names "Band 1 …" … "Band 4 …"; golem shows them as "Low", "Low Mid", "High Mid", "High" by their default role only
in the group titles (the bands are identical).

| id | Name | Kind | Range | Default b1 / b2 / b3 / b4 | Unit | Smoothing | EXP | Help |
|---|---|---|---|---|---|---|---|---|
| `b<n>_shape` | Shape | enum | Off · Bell · Low Shelf · High Shelf | Bell / Bell / Bell / High Shelf | — | 20 ms crossfade | | The band's curve; its detector hears the same shape |
| `b<n>_freq` | Frequency | float | 20 – 20,000 | 100 / 400 / 3,000 / 8,000 | Hz | 20 ms (log) | ✓ | Centre (bell) or corner (shelf); held ≤ 0.45 × the sample rate |
| `b<n>_q` | Q | float | 0.1 – 10 | 1.0 / 1.4 / 2.0 / 0.7 | — | 20 ms | | Width: higher = narrower. On shelves, the corner's resonance, held ≤ 2 |
| `b<n>_gain` | Gain | float | −24 – +24 | 0 / 0 / 0 / 0 | dB | 20 ms | ✓ | Static gain, always applied; the dynamics move on top of it |
| `b<n>_mode` | Mode | enum | Cut Above · Lift Below · Boost Above · Cut Below | Cut Above (all) | — | — | | Which side of the threshold acts, and whether it cuts or boosts |
| `b<n>_thresh` | Threshold | float | −60 – 0 | −6 / −12 / −18 / −24 | dB | 20 ms | | Relative: dB re the full band (a bass's low band plays at −7 … −2 dB: set it to the dB, and the cut cannot exceed the distance to 0). Absolute: dBFS. Sensitivity shifts it |
| `b<n>_ratio` | Ratio | float | 1 – 20 | 4 / 3 / 4 / 3 | :1 | 20 ms | | How fast the gain reaches the range past the threshold |
| `b<n>_range` | Range | float | 0 – 24 | 6 / 0 / 6 / 4 | dB | 20 ms | | Largest dynamic move at Amount 100 %. 0 = a static band |
| `b<n>_attack` | Attack | float | 0.5 – 200 | 15 / 8 / 2 / 1 | ms | 50 ms (log) | | How fast the band reacts; × Time, never under 0.5 ms. A narrow low band also waits for its own filter (≈ 0.4 × Q / frequency) |
| `b<n>_release` | Release | float | 10 – 2,000 | 180 / 120 / 80 / 60 | ms | 50 ms (log) | | How fast it lets go; × Time |
| `b<n>_sc` | Source | enum | Band · Wide · Key Band · Key Wide | Band (all) | — | 20 ms crossfade of the reading | | What the band listens to. Wide and Key Wide read dBFS (Absolute). No key routed = no action |

### 3.3 Expert (global)

| id | Name | Kind | Range | Default | Unit | Smoothing | Help | setup_only |
|---|---|---|---|---|---|---|---|---|
| `detect` | Detection | enum | Relative · Absolute | Relative | — | thresholds re-read, the gains follow at their own attack / release | Relative: band level re the full band, the same at any input level. Absolute: band level in dBFS. Changes what every threshold means | |
| `knee` | Knee | float | 0 – 24 | 6 | dB | 20 ms | Soft knee of every band, centred on the threshold. 2 dB for a bass's low band in Relative | |
| `guard` | Noise Guard | float | −96 – −36 | −72 | dBFS | 20 ms | A boost never exceeds the band's height above this level: hiss is never lifted | |
| `link` | Stereo Link | float | 0 – 100 | 100 | % | 20 ms | 2 / 2 only: 100 = both channels move together | |
| `audition` | Audition | enum | Off · Band 1 · Band 2 · Band 3 · Band 4 | Off | — | 10 ms | Hear what a band's detector hears | ✓ |
| `delta` | Delta | bool | off / on | off | — | 10 ms | Hear only what the pedal changes (output − input) | ✓ |
| `bypass` | Bypass | bool | off / on | off | — | 10 ms | nih-plug `make_bypass` | |

**Meters** (read-only): `b1_dyn`, `b2_dyn`, `b3_dyn`, `b4_dyn` (−30 … +30 dB, signed), `gr` (0 – 30 dB).

**55 parameters + 5 meters**: 4 face, 44 band, 7 expert. No gesture parameter (`gesture: true`): nothing on this
pedal is a footswitch performance. `audition` and `delta` are `setup_only` and never stored on in a preset.

### 3.4 Expert groups (`visuals/data/groups.json`)

```json
"gfx-dyneq": [
  {"id": "band-1", "name": "Band 1 (Low)", "custom": null, "params": ["b1_shape", "b1_freq", "b1_q", "b1_gain", "b1_mode", "b1_thresh", "b1_ratio", "b1_range", "b1_attack", "b1_release", "b1_sc"]},
  {"id": "band-2", "name": "Band 2 (Low Mid)", "custom": null, "params": ["b2_shape", "b2_freq", "b2_q", "b2_gain", "b2_mode", "b2_thresh", "b2_ratio", "b2_range", "b2_attack", "b2_release", "b2_sc"]},
  {"id": "band-3", "name": "Band 3 (High Mid)", "custom": null, "params": ["b3_shape", "b3_freq", "b3_q", "b3_gain", "b3_mode", "b3_thresh", "b3_ratio", "b3_range", "b3_attack", "b3_release", "b3_sc"]},
  {"id": "band-4", "name": "Band 4 (High)", "custom": null, "params": ["b4_shape", "b4_freq", "b4_q", "b4_gain", "b4_mode", "b4_thresh", "b4_ratio", "b4_range", "b4_attack", "b4_release", "b4_sc"]},
  {"id": "dynamics", "name": "Dynamics", "custom": null, "params": ["detect", "knee", "guard", "link"]},
  {"id": "listen", "name": "Listen", "custom": null, "params": ["audition", "delta", "bypass"]}
]
```

`depends`: none needed (Off greys nothing: a band's settings stay visible so it can be switched on). If golem's
sheet wants it, `b<n>_*` depend on `b<n>_shape` ≠ Off (the builder's `equals` takes one value; then left out).

## 4. golem integration

### 4.1 Catalogue entry (proposed for `~/golem/library/catalog/effects.json`)

```json
{
  "type": "dyn-eq",
  "name": "Dynamic EQ",
  "category": "eq",
  "engine": "plugin",
  "plugin": "VST3: GoleM FX Dynamic EQ (GoleM)",
  "short": "DynEQ",
  "color": "#0058e0",
  "roles": ["guitar", "bass", "voice", "keys", "drums"],
  "params": [
    {"id": "amount", "name": "Amount", "min": 0, "max": 200, "default": 100, "unit": "%", "fmt": 0, "exp": true},
    {"id": "sens", "name": "Sensitivity", "min": -24, "max": 24, "default": 0, "unit": "dB", "fmt": 1, "exp": true},
    {"id": "time", "name": "Time", "min": 10, "max": 400, "default": 100, "unit": "%", "fmt": 0},
    {"id": "level", "name": "Level", "min": -24, "max": 12, "default": 0, "unit": "dB", "fmt": 1, "exp": true}
  ],
  "note": "golem-fx dynamic EQ: four bells / shelves that cut or boost only when their own frequency region crosses a threshold (Relative: the region's share of the signal, the same at any input level). Zero latency. Amount scales every band's move (0 = static EQ), Sensitivity makes every band act earlier. Bands can listen to the lane's DI (key): without a key those bands do nothing.",
  "quarantine": "golem-fx only: no original plugin plays this block. Offered where golem-fx plays it (Golem Engine, or REAPER with the plugin installed); elsewhere out of the drawer, the AI vocabulary and the compile."
}
```

Category `eq` (not `dynamics`): the player looks for it among EQs, it carries a static EQ, and golem.fm's drawer
for drums offers "the three EQs" (`role_blocks`: it would become the fourth; golem-rack's call).

### 4.2 What golem-rack must do

1. Add the entry above, and **`key: true`** for `dyn-eq` in the engine table (the lane's DI, as gfx-gate, gfx-met,
   gfx-ducker, gfx-spectralcomp). Only presets with a Key source use it; on Windows / macOS the block should say "no
   key here" when such a preset is loaded (gfx-ducker §6, item 1).
2. Later, `key_from` (gfx-ducker §6, item 2) makes the "carve the guitar under the voice" use possible
   (Applications); nothing to do for v1.
3. Meters: `b1_dyn` … `b4_dyn` as a four-bar signed display (gfx-mbcomp's `<b>_dyn` precedent), `gr` as the usual
   reduction meter.
4. The usual: `check-engine-blocks.py`, `check-engine-parity.py`, the stall bench, the class id sent when ready.

### 4.3 What golem.fm's AI should know

- Pick **gfx-dyneq** when the problem is **one to four known frequency regions that misbehave only sometimes**:
  a bass note whose fundamental booms, harsh shouted vocals, boxy vowels, proximity boom, high-gain fizz on chords,
  a thin register. Pick **gfx-eq** when the tone is wrong all the time, **gfx-deesser** for sibilance,
  **gfx-mbcomp** for uneven levels of whole regions, **gfx-spectralcomp** for many resonances at once.
- Where two pedals could do it (review):
  - **A voice's "s"**: always gfx-deesser (its zero-crossing weight tells a sibilant from a bright vowel; a dynamic
    bell at 6 kHz cannot). gfx-dyneq takes the shout, the box and the proximity boom, after it.
  - **One harsh band on a guitar that already has gfx-eq**: use gfx-eq's de-harsh (1.5 – 8 kHz, cut only) and add no
    block. gfx-dyneq when there are two regions or more, a region outside 1.5 – 8 kHz, or a boost.
  - **Palm-mute boom**: gfx-mbcomp's `tight-chug` levels everything under its crossover (the classic move, broader);
    gfx-dyneq's `guitar-chug-boom` cuts one bell around 110 Hz and leaves the rest of the lows alone. One of the two,
    never both; gfx-dyneq when the same block must also tame the top (`guitar-high-gain-polish`).
  - **A note that is simply louder than the others**: gfx-comp. Relative detection reads a region's share of the
    signal, not its loudness.
  - **A level problem of a whole register** (strums, a keyboard's left hand against its right): gfx-mbcomp.
- Presets are Relative: safe at any lane level, **not at any tone**. A preset measured on golem's DIs can sit always
  on or never on behind an unusual amp or mic; `sens` is the correction, and a patch that sets it should say why.
  A preset whose `b<n>_sc` is Key Band reads the lane's DI.
- Position: after the amp and cab on guitar; after the bass preamp / before its compressor on bass (the comp then
  sees a steadier low end); on voice after the de-esser and before the compressor.
- Never in a scene or on EXP: `detect`, `audition`, `delta`.

## 5. Bench suite (on top of gfx-bench's common checks)

Synthetic signals plus golem's DIs (bass `finger`, `pick`, `sustain`; guitar `clean`, `funk`, `crunch`, `high-gain`
through a gfx-cab render; voice takes when recorded). Every row at 44.1 / 48 / 96 / 192 kHz, mono and stereo.

| Check | Pass |
|---|---|
| Latency | 0 reported; impulse at sample 0 at every setting |
| **Transparency** | Every band range 0 and gain 0 (or shape Off), any thresholds / sources: output bit-identical to the input; also `amount` 0 with static gains 0 |
| **Static = gfx-eq** | Range 0, one Bell at gain ±12 dB, Q 0.3 – 6, 50 Hz – 15 kHz: the same magnitude as gfx-dsp `matched::design` (gfx-eq's bell) within 0.01 dB; shelves Q 0.5 – 1, 40 Hz – 8 kHz: within 0.3 dB of it (the orientation differs, §2.3) |
| **Matched plan** | `Plan::design` on bells Q 0.1 – 10 and shelves Q 0.1 – 2, gains ±30 dB, centres 20 Hz – 0.45 fs, at the four rates: (a) every design finite, stable, minimum-phase, TPT form with g > 0 and k > 0; (b) a cut is the reciprocal of its boost within 10⁻⁹ dB; (c) error re the analog prototype up to 0.9 × Nyquist ≤ 1.4 dB (bells) and ≤ 1.1 dB (shelves) for gains ≤ 12 dB, ≤ 2.4 dB and ≤ 1.4 dB to 30 dB, ≤ 0.9 dB for a bell centred ≤ 12 kHz at gains ≤ 12 dB (the review's figures + 0.1 dB); (d) bells bit-identical to `matched::design` |
| **Ramp stability** | 10⁵ random ticks (shape, freq, Q, gain jumps anywhere in the parameter ranges, no smoothing): every interpolated coefficient set has the spectral radius of its state matrix (§2.9, item 3) < 1, no NaN, the output under white noise stays under +40 dB re the input, silence after a burst decays to < −200 dBFS |
| **Static curve** | A sine at the band centre swept in level: dyn_b follows mode / threshold / ratio / knee / range within 0.2 dB (all four modes), `sens` shifts it by its value with the right sign, `amount` scales the range |
| **Level independence** | Pink noise + a 3 kHz burst 10 dB over its band share, at −36 / −24 / −12 dBFS overall: the same cut ±1 dB (Relative); Absolute differs by the level steps |
| **Selectivity** | A 3 kHz Q 2 band's detection filter: 0 dB ±0.1 at the centre, −3 dB ±0.3 at 2,342 and 3,842 Hz, −19.1 dB ±0.5 at 1.5 kHz, −35 dB ±1.5 at 750 Hz (the 6 kHz and 12 kHz points are reported: the bilinear sections fall faster there); a sine at 1.5 kHz triggers as a sine 19 dB quieter at the centre. At 96 kHz the upper points too: −19.1 ±0.5 at 6 kHz |
| **Bass ripple** | 41.2 / 30.9 Hz sines and an asymmetric note into a 50 Hz Q 1 band, Absolute, 6 dB of cut, attack 0.5 / 5 ms, release 20 / 250 ms: gain-ripple side-bands ≤ −90 dBc (gfx-mbcomp's bound); 90 % of the cut within 30 ms at attack 0.5 ms (the 50 Hz-wide detection band needs ≈ 8 – 16 ms to rise [I]: reported, and the bound is revised once from the first measurement) |
| **Attack splatter** | The §1.5 (1) step at attack 0.5, 1, 10 ms: energy above 1 kHz within 1 dB of the prototype's figures (−55 / −61 / −82 dB); reported for the coded band at every rate |
| Guard | −80 dBFS noise, Lift Below +12 dB: every `b<n>_dyn` 0.00 dB; a decaying note's boost ≤ its height over the guard + 0.5 dB |
| No key | Key Band / Key Wide with the key bus silent or absent: every mode 0 dB (Cut Below included: the floor rule of §2.4), all rates. The same with the main input silent and source Band |
| Key | gfx-bench `Options::key`: a band keyed from a 100 Hz burst cuts the main's 100 Hz region on the key's timing (±1 tick) |
| Stereo link | 100 %: L and R gains equal; 0 %: a signal on L only leaves R bit-identical |
| Clicks | Under a held 82 Hz chord and a sung vowel: shape changes, `detect`, `b<n>_sc`, `audition`, `delta`, `bypass`, `amount` 0 → 200 in 50 ms, `freq` 100 Hz → 8 kHz in 50 ms: HF above 10 kHz ≤ −50 dB re peak (gfx-mbcomp's bound) |
| EXP | `amount`, `sens`, `level`, `b<n>_freq` 50 Hz-stepped sweeps: control-rate side-bands ≤ −80 dB |
| Determinism | Strict null between two renders; 2 / 2 with L = R: L = R out |
| Sample rates | A 10 kHz Q 2 bell at −12 dB: the same magnitude at 44.1 and 192 kHz within 0.3 dB; tick and windows equal in ms |
| CPU | ≤ 0.5 µs mono at 48 kHz, four bands on and all four moving (a 4 Hz tremolo on pink noise), source Band; reported at rest, stereo, with Key, at every rate, and while `freq` sweeps. 0.5 – 0.8 µs: the table fallback is tried, else the pedal ships as "medium" |
| Preset readings | For every factory preset on its instrument's DIs: each active band's level p5 / p50 / p95, the share of time it moves by more than 0.5 dB and the largest move; a preset whose band never moves, moves > 60 % of the time, or never reaches half of the figure its `desc` states, fails (its threshold or its `desc` is wrong). Voice presets: on a voice take, or marked unverified in `notes` (§2.9, item 5) |
| Levels | `tools/preset-levels.py gfx-dyneq`: each preset within ±2 dB of bypass (memory: presets levelled before a tag) |
| Listening | `gfx-bench apps gfx-dyneq`: one render per Applications row on the DIs; blind A / B of each preset against the same bands static at their mean dynamic gain (the dynamic version must win, or the preset is a static EQ) |

## 6. Factory presets (`presets/gfx-dyneq.json`)

Thresholds are Relative unless stated. Each preset sets only the bands it uses; the others are switched Off
(`b<n>_shape` Off) so the fresh plugin's bands do not leak in. `level_db` 0 until levelled (§5). The bass presets'
thresholds, ratios and stated cuts were re-measured by the review on golem's `finger` and `pick` DIs with the
detection filter of §2.4 (static gain computer, no ballistics); guitar presets wait for the bench's "Preset
readings" row, voice presets for a voice take.

```json
[
  {"id": "bass-boom-tamer", "type": "dyn-eq", "name": "Bass boom tamer",
   "desc": "A 90 Hz bell cuts up to 4 dB only when a note's low fundamental takes over; the other notes keep their body",
   "inst": "bass", "genres": ["rock", "pop", "rnb"], "subgenres": ["indie-rock", "pop-rock", "funk"], "gain": "any", "use": "utility",
   "refs": [], "level_db": 0, "tags": ["tight"], "default": true,
   "params": {"b1_shape": "Bell", "b1_freq": 90, "b1_q": 1.0, "b1_mode": "Cut Above", "b1_thresh": -5, "b1_ratio": 10, "b1_range": 4, "b1_attack": 15, "b1_release": 180,
              "knee": 2, "b2_shape": "Off", "b3_shape": "Off", "b4_shape": "Off"},
   "notes": "On golem's bass DIs the 90 Hz band reads −7.5 … −3 dB (p50 … p95), top −1: 10:1 and knee 2 give 1.7 dB at p95, 3.7 dB at the top"},
  {"id": "bass-even-neck", "type": "dyn-eq", "name": "Even low end up the neck",
   "desc": "Body under 200 Hz lifted up to 4 dB when a line climbs the neck and thins out, 80 Hz cut up to 3 dB when it booms",
   "inst": "bass", "genres": ["rock", "rnb", "jazz"], "subgenres": ["funk", "neo-soul", "jazz-fusion"], "gain": "any", "use": "utility",
   "refs": [], "level_db": 0, "tags": ["subtle"], "default": false,
   "params": {"b1_shape": "Low Shelf", "b1_freq": 200, "b1_q": 0.7, "b1_mode": "Lift Below", "b1_thresh": -9, "b1_ratio": 3, "b1_range": 4, "b1_attack": 30, "b1_release": 300,
              "b2_shape": "Bell", "b2_freq": 80, "b2_q": 1.0, "b2_mode": "Cut Above", "b2_thresh": -5, "b2_ratio": 10, "b2_range": 3, "b2_attack": 15, "b2_release": 200,
              "knee": 2, "b3_shape": "Off", "b4_shape": "Off"},
   "notes": "Shelf at 200 Hz: notes up the neck have their fundamental above 120 Hz. Lift is guarded. To settle on a DI that climbs the neck (none yet)"},
  {"id": "bass-mud-clear", "type": "dyn-eq", "name": "Bass low-mid mud clear",
   "desc": "250 Hz cut up to 5 dB only when that region takes over: double stops, chords, notes ringing up the neck",
   "inst": "bass", "genres": ["rock", "metal", "punk"], "subgenres": ["hard-rock", "alternative-metal", "punk-rock"], "gain": "any", "use": "rhythm",
   "refs": [], "level_db": 0, "tags": ["tight"], "default": false,
   "params": {"b2_shape": "Bell", "b2_freq": 250, "b2_q": 1.4, "b2_mode": "Cut Above", "b2_thresh": -8, "b2_ratio": 6, "b2_range": 5, "b2_attack": 8, "b2_release": 150,
              "knee": 2, "b1_shape": "Off", "b3_shape": "Off", "b4_shape": "Off"},
   "notes": "On the finger DI the 250 Hz band reads −12.5 … −3.5 dB (p50 … p95): 3.7 dB of cut at p95, 4.8 dB at the top"},
  {"id": "bass-dig-in-growl", "type": "dyn-eq", "name": "Growl when you dig in",
   "desc": "800 Hz rises up to 4 dB only on hard-picked notes: soft playing stays round, digging in barks",
   "inst": "bass", "genres": ["rock", "metal", "rnb"], "subgenres": ["hard-rock", "nu-metal", "funk"], "gain": "any", "use": "rhythm",
   "refs": [], "level_db": 0, "tags": ["aggressive"], "default": false,
   "params": {"b3_shape": "Bell", "b3_freq": 800, "b3_q": 1.2, "b3_mode": "Boost Above", "b3_thresh": -24, "b3_ratio": 3, "b3_range": 4, "b3_attack": 3, "b3_release": 120,
              "b1_shape": "Off", "b2_shape": "Off", "b4_shape": "Off"},
   "notes": "800 Hz plays at −28 … −18 dB relative on the finger DI (p50 … p95): −24 dB lifts the brightest quarter of the notes"},
  {"id": "bass-slap-pop-tame", "type": "dyn-eq", "name": "Slap pop tamer",
   "desc": "2.5 kHz click of pops and slaps cut up to 6 dB in 0.5 ms, the thumb's low end kept full",
   "inst": "bass", "genres": ["rnb", "rock", "jazz"], "subgenres": ["funk", "p-funk", "jazz-funk"], "gain": "clean", "use": "rhythm",
   "refs": [], "level_db": 0, "tags": ["subtle"], "default": false,
   "params": {"b3_shape": "Bell", "b3_freq": 2500, "b3_q": 1.0, "b3_mode": "Cut Above", "b3_thresh": -20, "b3_ratio": 6, "b3_range": 6, "b3_attack": 0.5, "b3_release": 60,
              "b1_shape": "Off", "b2_shape": "Off", "b4_shape": "Off"},
   "notes": "No slap DI yet: on the finger and pick DIs the 2.5 kHz band stays under −28 dB (p95), so −20 dB leaves fingerstyle alone"},
  {"id": "voice-shout-tamer", "type": "dyn-eq", "name": "Shouted vocal tamer",
   "desc": "3 kHz cut up to 6 dB only when the singer pushes; a 400 Hz box trimmed 3 dB on ringing vowels",
   "inst": "voice", "genres": ["rock", "pop", "punk"], "subgenres": ["alternative-rock", "pop-rock", "pop-punk"], "gain": "any", "use": "utility",
   "refs": [], "level_db": 0, "tags": ["subtle"], "default": true,
   "params": {"b2_shape": "Bell", "b2_freq": 400, "b2_q": 1.4, "b2_mode": "Cut Above", "b2_thresh": -10, "b2_ratio": 3, "b2_range": 3, "b2_attack": 8, "b2_release": 120,
              "b3_shape": "Bell", "b3_freq": 3000, "b3_q": 2.0, "b3_mode": "Cut Above", "b3_thresh": -18, "b3_ratio": 4, "b3_range": 6, "b3_attack": 2, "b3_release": 80,
              "b1_shape": "Off", "b4_shape": "Off"},
   "notes": "Before the compressor: the comp no longer reacts to the shout's harshness. Thresholds to confirm on voice takes"},
  {"id": "voice-proximity-boom", "type": "dyn-eq", "name": "Proximity boom control",
   "desc": "Low shelf at 180 Hz cut up to 6 dB only when the singer eats the mic; at a normal distance the voice is untouched",
   "inst": "voice", "genres": ["pop", "rock", "hip-hop"], "subgenres": ["singer-songwriter", "indie-rock", "boom-bap"], "gain": "any", "use": "utility",
   "refs": [], "level_db": 0, "tags": ["warm"], "default": false,
   "params": {"b1_shape": "Low Shelf", "b1_freq": 180, "b1_q": 0.7, "b1_mode": "Cut Above", "b1_thresh": -8, "b1_ratio": 4, "b1_range": 6, "b1_attack": 20, "b1_release": 250,
              "b2_shape": "Off", "b3_shape": "Off", "b4_shape": "Off"}},
  {"id": "voice-presence-keeper", "type": "dyn-eq", "name": "Presence keeper",
   "desc": "4 kHz presence lifted up to 4 dB when a backed-off or dark-sung line loses it; noise below −72 dBFS never lifted",
   "inst": "voice", "genres": ["pop", "folk", "rnb"], "subgenres": ["singer-songwriter", "indie-folk", "neo-soul"], "gain": "any", "use": "utility",
   "refs": [], "level_db": 0, "tags": ["bright", "subtle"], "default": false,
   "params": {"b3_shape": "Bell", "b3_freq": 4000, "b3_q": 1.0, "b3_mode": "Lift Below", "b3_thresh": -24, "b3_ratio": 3, "b3_range": 4, "b3_attack": 20, "b3_release": 200,
              "b1_shape": "Off", "b2_shape": "Off", "b4_shape": "Off"}},
  {"id": "voice-box-clear", "type": "dyn-eq", "name": "Boxy vowel clear",
   "desc": "350 Hz cut up to 4 dB, narrow, only on the vowels that ring in the box; consonants and air untouched",
   "inst": "voice", "genres": ["pop", "rock", "jazz"], "subgenres": ["adult-contemporary", "soft-rock", "vocal-jazz"], "gain": "any", "use": "utility",
   "refs": [], "level_db": 0, "tags": ["subtle"], "default": false,
   "params": {"b2_shape": "Bell", "b2_freq": 350, "b2_q": 2.5, "b2_mode": "Cut Above", "b2_thresh": -12, "b2_ratio": 4, "b2_range": 4, "b2_attack": 8, "b2_release": 120,
              "b1_shape": "Off", "b3_shape": "Off", "b4_shape": "Off"}},
  {"id": "guitar-fizz-icepick", "type": "dyn-eq", "name": "High-gain fizz and ice-pick tamer",
   "desc": "After the cab: 3.5 kHz ice-pick and the fizz above 6 kHz cut only on loud chords; palm mutes keep their bite",
   "inst": "guitar", "genres": ["metal", "rock", "punk"], "subgenres": ["metalcore", "hard-rock", "melodic-hardcore"], "gain": "high", "use": "rhythm",
   "refs": [], "level_db": 0, "tags": ["modern", "tight"], "default": true,
   "params": {"b3_shape": "Bell", "b3_freq": 3500, "b3_q": 1.5, "b3_mode": "Cut Above", "b3_thresh": -16, "b3_ratio": 4, "b3_range": 5, "b3_attack": 2, "b3_release": 80,
              "b4_shape": "High Shelf", "b4_freq": 6500, "b4_q": 0.7, "b4_mode": "Cut Above", "b4_thresh": -22, "b4_ratio": 3, "b4_range": 4, "b4_attack": 1, "b4_release": 60,
              "b1_shape": "Off", "b2_shape": "Off"}},
  {"id": "guitar-chug-boom", "type": "dyn-eq", "name": "Tight chug",
   "desc": "After the cab: 110 Hz cut up to 6 dB on palm-mute boom only; open chords keep their low end",
   "inst": "guitar", "genres": ["metal"], "subgenres": ["djent", "groove-metal", "metalcore"], "gain": "high", "use": "rhythm",
   "refs": [], "level_db": 0, "tags": ["tight", "modern"], "default": false,
   "params": {"b1_shape": "Bell", "b1_freq": 110, "b1_q": 0.9, "b1_mode": "Cut Above", "b1_thresh": -6, "b1_ratio": 4, "b1_range": 6, "b1_attack": 8, "b1_release": 120,
              "b2_shape": "Off", "b3_shape": "Off", "b4_shape": "Off"}},
  {"id": "guitar-chug-keyed", "type": "dyn-eq", "name": "Tight chug, keyed from the DI",
   "desc": "110 Hz cut triggered by the clean DI's low strings: the boom is cut on the pick, whatever the amp's gain",
   "inst": "guitar", "genres": ["metal"], "subgenres": ["djent", "deathcore", "progressive-metal"], "gain": "high", "use": "rhythm",
   "refs": [], "level_db": 0, "tags": ["tight", "extreme"], "default": false,
   "params": {"b1_shape": "Bell", "b1_freq": 110, "b1_q": 0.9, "b1_mode": "Cut Above", "b1_thresh": -6, "b1_ratio": 4, "b1_range": 7, "b1_attack": 5, "b1_release": 100, "b1_sc": "Key Band",
              "b2_shape": "Off", "b3_shape": "Off", "b4_shape": "Off"},
   "notes": "Needs golem's key (the lane DI). Without one the band does nothing: use guitar-chug-boom"},
  {"id": "guitar-high-gain-polish", "type": "dyn-eq", "name": "High-gain polish",
   "desc": "After the cab: palm-mute boom at 110 Hz, 3.5 kHz ice-pick and fizz above 6.5 kHz, each cut only when it sticks out",
   "inst": "guitar", "genres": ["metal", "rock"], "subgenres": ["metalcore", "djent", "hard-rock"], "gain": "high", "use": "rhythm",
   "refs": [], "level_db": 0, "tags": ["modern", "tight"], "default": false,
   "params": {"b1_shape": "Bell", "b1_freq": 110, "b1_q": 0.9, "b1_mode": "Cut Above", "b1_thresh": -6, "b1_ratio": 4, "b1_range": 6, "b1_attack": 8, "b1_release": 120,
              "b3_shape": "Bell", "b3_freq": 3500, "b3_q": 1.5, "b3_mode": "Cut Above", "b3_thresh": -16, "b3_ratio": 4, "b3_range": 5, "b3_attack": 2, "b3_release": 80,
              "b4_shape": "High Shelf", "b4_freq": 6500, "b4_q": 0.7, "b4_mode": "Cut Above", "b4_thresh": -22, "b4_ratio": 3, "b4_range": 4, "b4_attack": 1, "b4_release": 60,
              "b2_shape": "Off"},
   "notes": "guitar-chug-boom and guitar-fizz-icepick in one block: what a multiband comp and an EQ's de-harsh would need two for"},
  {"id": "guitar-clean-icepick", "type": "dyn-eq", "name": "Bright clean ice-pick tamer",
   "desc": "2.8 kHz cut up to 4 dB, narrow, only on hard-picked bridge-pickup notes; soft playing keeps its sparkle",
   "inst": "guitar", "genres": ["rock", "pop", "rnb"], "subgenres": ["indie-rock", "indie-pop", "funk"], "gain": "clean", "use": "rhythm",
   "refs": [], "level_db": 0, "tags": ["subtle"], "default": false,
   "params": {"b3_shape": "Bell", "b3_freq": 2800, "b3_q": 2.0, "b3_mode": "Cut Above", "b3_thresh": -18, "b3_ratio": 4, "b3_range": 4, "b3_attack": 1, "b3_release": 70,
              "b1_shape": "Off", "b2_shape": "Off", "b4_shape": "Off"}},
  {"id": "acoustic-piezo-boom", "type": "dyn-eq", "name": "Acoustic piezo boom and quack",
   "desc": "Piezo: 110 Hz body boom and 1 kHz quack each cut up to 5 dB only on strong strums",
   "inst": "guitar", "genres": ["folk", "pop"], "subgenres": ["contemporary-folk", "singer-songwriter", "americana"], "gain": "clean", "use": "rhythm",
   "refs": [], "level_db": 0, "tags": ["warm"], "default": false,
   "params": {"b1_shape": "Bell", "b1_freq": 110, "b1_q": 1.2, "b1_mode": "Cut Above", "b1_thresh": -6, "b1_ratio": 4, "b1_range": 5, "b1_attack": 10, "b1_release": 150,
              "b3_shape": "Bell", "b3_freq": 1000, "b3_q": 1.5, "b3_mode": "Cut Above", "b3_thresh": -14, "b3_ratio": 3, "b3_range": 5, "b3_attack": 3, "b3_release": 100,
              "b2_shape": "Off", "b4_shape": "Off"}},
  {"id": "keys-low-mud", "type": "dyn-eq", "name": "Keys left-hand mud control",
   "desc": "200 Hz cut up to 5 dB only when the left hand piles up low chords; the bass line keeps its weight",
   "inst": "keys", "genres": ["pop", "rock", "rnb"], "subgenres": ["pop-rock", "soft-rock", "classic-soul"], "gain": "any", "use": "utility",
   "refs": [], "level_db": 0, "tags": ["subtle"], "default": false,
   "params": {"b2_shape": "Bell", "b2_freq": 200, "b2_q": 1.2, "b2_mode": "Cut Above", "b2_thresh": -8, "b2_ratio": 3, "b2_range": 5, "b2_attack": 10, "b2_release": 150,
              "b1_shape": "Off", "b3_shape": "Off", "b4_shape": "Off"}}
]
```

16 presets. `default` true on one per (type, inst): `bass-boom-tamer`, `voice-shout-tamer`, `guitar-fizz-icepick`;
the keys preset is not a default (a hand-placed block on keys usually wants a static gfx-eq). No refs: these are
production habits, not artists' sounds.

## 7. golem.fm AI guide entry (`visuals/data/ai.json`)

```json
"gfx-dyneq": {
  "purpose": "Zero-latency 4-band dynamic EQ: bells/shelves cut or boost only when their own region takes more than its share of the signal.",
  "roles": ["guitar", "bass", "voice", "keys"],
  "position": "post-amp",
  "position_note": "guitar after amp and cab; bass after the preamp, before its comp; voice after the de-esser, before the comp",
  "pairs_well_with": [
    {"id": "gfx-comp", "why": "before a compressor: the comp stops reacting to a boom or a shout's harshness"},
    {"id": "gfx-deesser", "why": "on voice the de-esser does the 's', gfx-dyneq the shout, box and proximity boom"},
    {"id": "gfx-bassdi", "why": "after the bass DI/preamp: the boom of some notes is tamed, the rest keeps its weight"},
    {"id": "cab", "why": "after the cab on high gain: fizz and ice-pick cut only on loud chords"}
  ],
  "avoid": [
    {"id": "gfx-mbcomp", "why": "never both on one region: mbcomp tight-chug or dyneq guitar-chug-boom, not the two"},
    {"id": "gfx-eq", "why": "one harsh band only: use gfx-eq's de-harsh instead; both on one frequency double the cut"},
    {"id": "gfx-deesser", "why": "a voice's 's' is the de-esser's: a dynamic bell cannot tell it from a bright vowel"}
  ],
  "cpu": "light",
  "cpu_note": "estimate 0.15 - 0.25 µs mono at 48 kHz with four bands (bench to confirm; medium if it measures over 0.5)",
  "setup_only": ["detect", "audition", "delta"]
}
```

The `presets-by-id` and `level-matched-presets` rules gain `gfx-dyneq`; `setup-only-not-in-scenes` too. `roles` leaves
`drums` out until a drums preset exists (the AI places a block by a preset id; the catalogue entry keeps `drums` for
a block placed by hand). `detect` is listed with the setup-only parameters so that no scene or EXP flips it under a
preset's thresholds; it is not `setup_only` in the plugin's table (§3.3), a preset stores it.

## 8. Visuals

- **Category `eq`**, body the family's blue `METAL_HUE.eq` `#0058e0`, **no crate hue** (gfx-mbcomp's precedent:
  the motif tells it apart from gfx-eq and gfx-geq, which share the blue; open question 7). Rune light: the
  default (`mix(hue, '#fff', .3)`).
- **Finish: Anodized** (the family's; `FAMILY_FINISH` has no `eq`). In Thrash (forced), the motif in yellow lined in
  black.
- **Motif `flex`** (new case in `motifParts`, drawn with `line()`): *an EQ curve breathing*. It is gfx-eq's `curve`
  vocabulary, with the move shown:
  - The grid of `curve`: seven vertical rules at x = W · i / 8, opacity .35.
  - The **static curve**, opacity .45: a flat line at y = cy − 0.35 ch with two shallow bell dips of depth 0.25 ch,
    centred at x = 0.1 W and x = 0.9 W, half-width 0.07 W (each dip a cubic pair as in `curve`), so both dips lie
    outside the cartouche (cx ± cw / 2, cw ≤ 70, W 112 / 124).
  - The **dynamic curve**, opacity 1: the same line with the two dips at depth 0.8 ch (left) and 0.6 ch (right).
  - At each dip centre a small **down chevron** (opacity .7, 3 px wide) between the static dip's bottom and 2 px above
    the dynamic dip's bottom: the gain moving down.
  - Under the right dip, three faint ticks on a baseline at y = cy + ch (opacity .35, heights 3 / 6 / 4 px, 1.75 px
    apart): the burst that triggered it (gfx-ducker's `dips` grammar).
  - Distinct from `curve` (one static curve, no ghost, no arrows), `scale` (fader rules), `tiers` (bars and
    clamps), `dips` (a level line pumping, no EQ curve), `skyline` (bins under a slope).
- **Face** (`visuals/data/faces.json`):

  ```json
  "gfx-dyneq": {"name": "DynEQ", "blocks": ["dyn-eq"], "knobs": ["amount", "sens", "time", "level"], "selectors": [], "category": "eq"}
  ```

  Four knobs (Amount, Sensitivity, Time, Level) and no selector (`detect` left the face in the review, §3.1). The
  printed word is "DynEQ".
- **Glyph** `visuals/glyphs/dyn-eq.svg` (24 × 24, `fill="none" stroke="currentColor" stroke-width="1.8"`, round caps
  and joins, title "Dynamic EQ (gfx)", `uni` "≋"): an EQ curve whose dip deepens (the shallow dip faint, the deep
  one full), an arrow down over it, and a burst on a baseline below that triggers it:

  ```
  <path d='M2.5 8.5H7c2 0 2.5 7 5 7s3-7 5-7h4.5'/>
  <path d='M7 8.5c2 0 2.5 3 5 3s3-3 5-3' opacity='.45'/>
  <path d='M12 2.5v3.6M10.4 4.5 12 6.1l1.6-1.6'/>
  <path d='M3 20.5h4l1.5-3.5 1.5 3.5h11' opacity='.7'/>
  ```

  Distinct from `eq` (a free curve with two dots), `deesser` (an S struck through), `mb-comp` (three lines pressed by
  arrows), `comp` (two arrows at a line).
- No maker's livery, logo or trademark name on the pedal.

## 9. Applications

Unlisted values are the defaults; "Bn" = band n. Relative detection unless stated.

| Use | Settings to start from | Feature that matters |
|---|---|---|
| Bass: tame the boom of some notes | B1 Bell 90 Hz Q 1, Cut Above, −5 dB, 10:1, range 4, `knee` 2, attack 15 ms, release 180 ms (preset `bass-boom-tamer`) | Relative threshold placed from the DI's measured spread (§1.5): a high ratio and a hard knee, because the readings span 5 dB; ripple-free low-band reading |
| Bass: even low end across the neck | B1 Low Shelf 200 Hz Lift Below −9 dB range 4; B2 Bell 80 Hz Cut Above −5 dB 10:1 range 3; `knee` 2 | Two bands on one region = a band leveller; guard keeps silence unlifted |
| Bass: growl only when digging in | B3 Bell 800 Hz Boost Above −24 dB range 4, attack 3 ms | Boost Above (upward expansion): digging in brightens the note, so the band's share rises |
| Bass: slap pops | B3 Bell 2.5 kHz Cut Above −20 dB 6:1, attack 0.5 ms | Fastest attack the splatter bound allows |
| Bass before its compressor | any bass preset, then gfx-comp | The comp sees a steady low end and stops pumping on the open E |
| Voice: shouted harshness | B3 Bell 3 kHz Q 2 Cut Above −18 dB range 6, attack 2 ms; B2 400 Hz box −10 dB range 3 | Relative detection holds when the singer backs off or a comp sits upstream |
| Voice: proximity boom | B1 Low Shelf 180 Hz Cut Above −8 dB range 6, attack 20 ms | Shelf detection = the low region's share; no cut at normal distance |
| Voice: keep presence | B3 Bell 4 kHz Lift Below −24 dB range 4, `guard` −72 dBFS | Lift Below with the guard |
| Voice: de-box | B2 Bell 350 Hz Q 2.5 Cut Above −12 dB range 4 | Narrow bell with a matched detection filter (selectivity row) |
| Guitar high gain: fizz and ice-pick | After cab: B3 Bell 3.5 kHz Q 1.5 Cut Above −16 dB range 5; B4 High Shelf 6.5 kHz −22 dB range 4 | Cuts only on loud chords; palm mutes keep their bite |
| Guitar: palm-mute boom | After cab: B1 Bell 110 Hz Q 0.9 Cut Above −6 dB range 6, attack 8 ms | Bass-safe reading on a low chug |
| Guitar: chug keyed from the DI | The same with `b1_sc` Key Band, attack 5 ms | Key per band: the clean DI's low strings trigger the cut before the amp's compression blurs them |
| Bright clean guitar | B3 Bell 2.8 kHz Q 2 Cut Above −18 dB range 4, attack 1 ms | Narrow band, fast attack, soft playing untouched |
| Acoustic piezo | B1 110 Hz −6 dB range 5; B3 1 kHz −14 dB range 5 | Two independent problems in one pedal |
| Guitar high gain: boom, ice-pick and fizz in one block | B1 110 Hz, B3 3.5 kHz, B4 High Shelf 6.5 kHz as above (preset `guitar-high-gain-polish`) | Three placed moves, each on its own trigger: what would take a multiband comp and an EQ |
| Keys: left-hand mud | B2 Bell 200 Hz Cut Above −8 dB range 5 | |
| Static four-band EQ | every range 0, gains set | The same matched bands as gfx-eq, zero latency |
| Adapt a preset to a player | turn `sens` + to act earlier, − later; `amount` 0 → 200 on EXP | Face macros work across all four bands and all modes |
| Find the trigger | `audition` Band n, sweep `b<n>_freq`; then `delta` | Hear what the detector hears, then what is removed |
| Later, with `key_from`: carve the guitar under the voice | B3 Bell 2.5 kHz Q 1 Cut Above, `b3_sc` Key Band from the voice lane, `detect` Absolute −30 dBFS (Relative would trigger on the mic's bleed: its share is the same as the voice's; every band of that preset is then Absolute) | Key per band: the guitar's presence dips only while the singer sings (golem-rack §4.2 item 2) |

## 10. Open questions

For the reviewer (answered on 2026-12-25; the numbers are in the Review at the end):

1. **Closed-form matched design vs gain table** (§2.3): neither. The single-point form is twice as far off as the
   existing fit above 12 kHz and on shelves; the fit with a cached grid (`matched::Plan`) costs about the same and is
   gfx-eq's bell bit for bit. Shelves needed an orientation rule and a hold at Q 2. The table stays as a CPU fallback.
2. **Detection filter shape** (§2.4): the Butterworth band-pass of the bell's width (−19.1 dB one octave from a Q 2
   bell instead of −13.5). Shelves keep the 4th-order low / high-pass at the corner: at the corner the shelf is at
   half its gain, and the region it moves is the one the detector passes.
3. **Relative reference**: the full band. "The rest" spreads the bass low-band readings from 4.3 to 6.2 dB (p50 to
   p95), not enough for what it costs (§1.5 (2)).
4. **Lookahead**: none in v1. `lookahead` (0 – 5 ms, reported, gfx-deesser's id) can be appended if the slap preset
   needs it once a slap DI exists.
5. **Proportional Q** on dynamic cuts: no. Shape = setting, and the detection filter is tied to the bell's width.

For Raph:

6. **Names**: "GoleM FX Dynamic EQ", block `dyn-eq`, printed "DynEQ", the four modes "Cut Above / Lift Below / Boost
   Above / Cut Below", the knob "Sensitivity". Alternative pedal names: "Flex EQ", "Reactive EQ".
7. **Hue**: share the eq blue with gfx-eq / gfx-geq (motif-only distinction, as gfx-mbcomp in the slate), or a crate
   hue of its own?
8. **Four bands** (console norm, 55 parameters) or five (Oxford) / six (F6)? Four keeps the sheet readable.
9. **M/S** per band for stereo keys / backing buses: append later as a `b<n>_stereo` enum?
10. **Learn / auto-threshold**: dropped from v1 (a plugin that rewrites its own thresholds fights presets and
    scenes; an adaptive *reference* does not, and is the first addition proposed, §1.5 (2) and the Review). The `sens` knob, the meters and `audition` replace it.
    Agreed?
11. **Category** `eq` (proposed) rather than `dynamics`, and its place in the drums lane's `role_blocks`: golem-rack's
    call.

## Sources

- FabFilter Pro-Q 4 help, [Dynamic EQ](https://www.fabfilter.com/help/pro-q/using/dynamic-eq),
  [Spectral dynamics](https://www.fabfilter.com/help/pro-q/using/spectral-dynamics); [SOS review](https://www.soundonsound.com/reviews/fabfilter-pro-q-4);
  [FabFilter news, Pro-Q 4](https://www.fabfilter.com/news/1733994000/fabfilter-releases-pro-q-4-equalizer-plug-in)
- [TDR Nova manual](https://docs.tokyodawn.net/nova-manual/)
- Waves F6: [product](https://www.waves.com/f6), [user guide mirror](https://manualmachine.com/wavesaudio/f6floatingbanddynamiceq/6492583-user-guide)
- Sonnox Oxford Dynamic EQ: [manual](https://media.uaudio.com/support/manuals/dd/Oxford%20Dynamic%20EQ%20Manual.pdf), [SOS review](https://www.soundonsound.com/reviews/sonnox-oxford-dynamic-eq)
- Softube [Weiss EQ1 manual](https://www.softube.com/manuals/weiss-eq1), [Weiss Gambit series manual](https://www.softube.com/manuals/weiss-gambit-series)
- iZotope [Ozone 9 Dynamic EQ](https://s3.amazonaws.com/izotopedownloads/docs/ozone9/en/dynamic-eq/index.html)
- Klark Teknik DN9340 [manual mirror](https://manualmachine.com/klarkteknik/helixsystemdn9340/22773972-operators-manual); Allen & Heath [Dynamic Trio](https://www.allen-heath.com/product/dynamic-trio/), [ProSoundWeb on SQ V1.4](https://www.prosoundweb.com/?p=36905)
- Fractal [wiki, EQ](https://wiki.fractalaudio.com/wiki/index.php?title=EQ); Darkglass product pages via search
- Zavalishin, [The Art of VA Filter Design 2.1.0](https://www.native-instruments.com/fileadmin/ni_media/downloads/pdf/VAFilterDesign_2.1.0.pdf);
  Simper, [SvfLinearTrapOptimised2](https://cytomic.com/files/dsp/SvfLinearTrapOptimised2.pdf); Vicanek,
  [Matched Second Order Digital Filters](https://www.vicanek.de/articles/BiquadFits.pdf); Giannoulis, Massberg & Reiss,
  JAES 60(6), 2012
- golem-fx: gfx-eq, gfx-deesser, gfx-mbcomp (§2.4 – 2.6), gfx-spectralcomp, gfx-ducker (§6), gfx-comp, gfx-dsp
  (`svf`, `matched`, `envelope`), `docs/golem-contract.md`, `docs/design-review.md`, `presets/README.md`

## As coded (v0.1.0, 2026-12-25)

Code: `gfx-dyneq/src/lib.rs` (PARAMS, the engine), `plugin.rs` (nih-plug wrapper, layouts 1 / 1 and 2 / 2, each with a
mono "Key" aux bus), `tests.rs` (§5), `di_bench.rs` (§5 "Preset readings", `--ignored`). gfx-dsp gains
`matched::Plan` (gfx-dsp/README.md). `matched::design` is untouched: gfx-eq's renders are bit-identical (review
recommendation 2 is left for a later release).

### Measured (`cargo test -p gfx-dyneq`; the CPU row in release with `--ignored`)

| Row (§5) | Result |
|---|---|
| Matched plan (gfx-dsp) | 47,040 designs, 20 Hz – 0.45 fs, 44.1 – 192 kHz, every one valid; bells bit for bit `design`; worst error re the analog prototype: bells 1.38 / 2.31 dB (≤ 12 / ≤ 30 dB), centred ≤ 12 kHz at ≥ 48 kHz 0.81 dB; low and high shelves 0.99 / 1.25 dB; mirror: the cut's coefficients are the boost's inverted within 2.2e-12 (read on the coefficients: the magnitude formula itself loses 1e-5 dB to cancellation at 20 Hz / 192 kHz) |
| Transparency | bit-identical at 44.1 / 48 / 96 / 192 kHz, mono and stereo, four setting sets, with a key routed |
| Static = gfx-eq | bells within 0.0000 dB of `matched::design`, shelves within 0.284 dB (the orientation rule) |
| Ramp stability | spectral radius ≤ 0.999992 over the ramps; output peak +34.4 dB re the input at the extremes; silence after decays under −200 dBFS |
| Selectivity (Q 2 at 3 kHz, 48 kHz) | centre −0.00, band edges −2.99 / −3.04, 1.5 kHz −19.18, 750 Hz −35.01, 6 kHz −19.98, 12 kHz −39.13 dB; at 96 kHz 6 kHz −19.34, 12 kHz −35.92 dB. Trigger equivalence: 1.5 kHz at −6 dBFS reads −25.13, 3 kHz at −25.1 dBFS reads −25.08 |
| Bass ripple | 6.00 dB of cut in each case; side-bands 41.2 Hz −103 dBc, 30.9 Hz −153 dBc, asymmetric note −106 dBc; 90 % of the cut after 40.7 / 49.7 / 30.0 ms |
| Attack splatter | −54.5 / −60.2 / −81.9 dB at every rate (prototype −55 / −60.7 / −82.5); worst over 8 sine phases −38.8 / −44.7 / −66.2 dB, each within 0.26 dB of the prototype's model at the same phase |
| Level independence | Relative 4.25 / 4.25 / 4.25 dB of cut at −30 / −18 / −6 dBFS; Absolute 0 / 5.75 / 14.75 dB |
| Static curve | within 0.091 dB of the gain computer's curve |
| No key | Key Band / Key Wide with no key routed and Cut Below: no move |
| Key timing | 0 samples between the key's step and the gain's move (at tick resolution) |
| Stereo link | 100 %: the two channels' gains equal bit for bit; 0 %: the right channel does not move with the left |
| Guard | −80 dBFS noise, Lift Below 12 dB: lifted 0.0000 dB; a decaying note's boost at most +0.34 dB over its height above the guard |
| Clicks | worst −54.2 dB re peak (bypass on a vowel) |
| EXP sweeps (50 Hz-stepped) | side-bands amount −124, sens −116, level −110, b1_freq −109 dB |
| Sample rates | 10 kHz Q 2 −12 dB bell re 192 kHz (1 – 19 kHz): 44.1 kHz 0.42 dB, 48 kHz 0.35 dB; tick 0.340 / 0.333 ms; window 8.16 / 8.33 ms |
| CPU (release, 48 kHz) | four bands moving 284 ns / sample mono, 467 stereo; at rest 204; keyed 339; frequencies sweeping 410. 44.1 / 96 / 192 kHz: 294 / 212 / 163 ns. gfx-bench `cpu` at defaults 244 ns mono, 439 ns stereo |
| gfx-bench `check` | 32 / 32 at 44.1 – 192 kHz; latency 0 = 0 reported; worst parameter-step HF burst −53 dB (192 kHz); block-size independence −240 dB; silence floor −240 dBFS |

**Preset readings** (`GFX_DYNEQ_DI=<dir> cargo test --release -p gfx-dyneq preset_readings -- --ignored --nocapture`;
bass: golem's finger / pick / sustain DIs; guitar: golem's DIs through `gfx-bench render gfx-dist` then `gfx-cab`
for crunch, high-gain, djent, through `gfx-cab` alone for clean, funk; the raw DI is the key of `guitar-chug-keyed`):
each active band's share of active time moving > 0.5 dB and its largest move:

| Preset | Bands |
|---|---|
| bass-boom-tamer | b1 34 %, 3.5 dB |
| bass-even-neck | b1 14 %, 4.0 dB; b2 28 %, 3.0 dB |
| bass-mud-clear | b2 49 %, 3.6 dB |
| bass-dig-in-growl | b3 44 %, 4.0 dB |
| bass-slap-pop-tame | b3 4 %, 6.0 dB (no slap DI: read on finger / pick / sustain) |
| guitar-fizz-icepick | b3 38 %, 3.9 dB; b4 26 %, 4.0 dB |
| guitar-chug-boom | b1 47 %, 3.9 dB |
| guitar-chug-keyed | b1 51 %, 4.9 dB |
| guitar-high-gain-polish | b1 47 %, 3.9 dB; b3 38 %, 3.9 dB; b4 26 %, 4.0 dB |
| guitar-clean-icepick | b3 30 %, 4.0 dB |
| acoustic-piezo-boom (read on the raw clean / funk DIs) | b1 28 %, 5.0 dB; b3 39 %, 4.1 dB |

Thresholds moved from §6 by this row (the drafted ones moved > 90 % of the time or never): `guitar-fizz-icepick`
and `guitar-high-gain-polish` b3 −8 (was −12 / as drafted), b4 −27; `guitar-chug-keyed` b1 −12; `acoustic-piezo-boom`
b1 −16, b3 −7. The JSON file is the reference; §6 above is the design as reviewed.

**Levels** (`tools/preset-levels.py gfx-dyneq`, `level_db` 0 everywhere, no gesture stored): bass presets on the bass
DIs −0.4 … +0.1 dB; high-gain guitar presets on the amp + cab renders −0.3 … 0.0 dB; `guitar-clean-icepick` −0.1 dB;
on the raw guitar DIs every guitar / voice / keys preset within −0.6 … +0.2 dB. `guitar-chug-keyed` reads 0.0 dB
because the script routes no key (its cut is ≤ 7 dB on the low band when keyed).

### Deviations from the design, and why

- **Redesign threshold 0.0005 dB, not 0.005 dB** (§2.3): at 0.005 dB the end of a 10 ms attack is staircased and the
  attack splatter is 1.5 dB worse; at 0.0005 dB the figures equal those of a redesign every tick.
- **Sliding maxima at tick resolution** (RMS and peak readings): the window is held in ticks (8.16 – 8.33 ms for the
  default bells), not in samples; the detector's level is read once per tick anyway.
- **Detection filters stepped per tick, not ramped**: they only feed the reading, whose 5 ms RMS smooths the step.
- **The guard clamps a boost at once** (§2.5): a boost is held under the band's height above `guard` every tick, not
  at release speed. At release speed a decaying note's boost ran 1.93 dB over its height (bound 0.5); now 0.34 dB.
- **Sample rates row**: the design's 0.3 dB between 44.1 and 192 kHz is not met at the top of the band (0.42 dB at
  15 kHz for a 10 kHz Q 2 bell; 0.35 dB at 48 kHz): it is `matched::design`'s own fit error there, shared by gfx-eq.
  The test asserts 0.45 / 0.4 dB.
- **Bass ripple time**: 90 % of the cut after 30 – 50 ms, not the 30 ms the design estimated. The test reports it
  and does not assert it; the bound is revised to 60 ms (the review's "revised once from the first measurement").
- **Attack splatter, the phase**: the prototype's figure falls on a sine zero crossing; it moves 5 dB with one
  tick of offset. The test aligns the key one tick earlier (the gain moves at 0.2 s exactly, as in the prototype)
  and checks 8 phases against the model.
- The key is one mono aux bus; a stereo key is read channel by channel when golem routes one.

### Dormant bypass (2027-01-01)

Asked by golem-rack after gfx-fuzz ran its circuit bypassed (gfx-bench before, 48 kHz: transparent,
201 ns / frame bypassed against 194 playing).
- Once the 10 ms fade reaches the input, nothing runs (bands, readers, detectors, control ticks): the
  buffers are left as they are, the output is the input bit for bit 10.0 ms after the switch
  (`tests::dormant`, blocks 32 – 128, L = R and L ≠ R, a shape and Amount moved while bypassed). Decided
  per sample. Bypassed 0.1 – 0.5 ns / frame against 167 – 247 on (test); gfx-bench 0 vs 197 ns.
- Switched on: the knobs land at once, shapes and sources without their crossfades, bands, readers and
  detectors restart from rest (the bands' plans kept where their frequency did not move: a new plan is
  the costly part), then 15 ms unheard (the output stays the input while the readings build and the
  cuts attack), then the 10 ms fade. Held note (110 + 220 Hz, −11 dBFS; Amount 150, +3 dB low bell, two
  dynamic cuts at −30 dB, high shelf −2): within 1 dB of the pedal on all along after 30 ms; step 0.0059
  (steady 0.0059); below 20 Hz 0.0014 against 0.0017 for the switch to bypass; peak 0.288 (steady
  0.288). Without the warm-up (`wake_survey`): the same 30 ms, but 17 % over the steady peak and 1.9 ×
  the switch's thump (the cuts attack from nothing under the fade).
- Arrival: while only silence (peak < −50 dBFS, main and key) came in since reset, the bypass switches
  at once and what a patch sets lands at once: the render is bit for bit the pedal's loaded with it
  (`a_patch_before_any_signal_lands_at_once`). Golem's arrival (−90 … −60 dBFS floor or DC, the scene,
  a note): bypassed, dormant within the first block; on, worst block ≤ 52 µs at 128 (steady 13 µs);
  a −40 dBFS floor is heard: dormant after the fade (10.7 – 12 ms).
- Goldens: every test of the table above unchanged.

### Open

- **Voice take** (review recommendation 5): the four voice presets ship with estimated thresholds and say so in
  `notes`. `keys-low-mud` likewise (golem has no keys audio). The slap preset waits for a slap DI; the even-neck
  shelf for a DI that climbs the neck.
- Adaptive detection (recommendation 3), M/S, a per-band reference for keyed bands: not in v1.
- `matched::design`'s high-shelf orientation (recommendation 2): a later release, as a declared gfx-eq render change.

### What golem-rack must do

- Add the catalogue entry of §4.1 (`dyn-eq`, category `eq`), with **`key: true`** (the mono "Key" aux bus) and the
  five read-only meters `b1_dyn` … `b4_dyn` (−30 … +30 dB, signed) and `gr` (0 – 30 dB).
- Plugin: "GoleM FX Dynamic EQ", VST3 class id `GoleMFxDynEq0001`, zero latency.
- golem.fm: `visuals/data/ai.json` has the entry of §7 (CPU measured: light); the three rules (presets by id,
  level-matched, setup-only) include it.

## Review (Fable 5.2, 2026-12-25)

**Verdict: Good**, Strong once the gate passes on one band and the presets have been read on the DIs. The idea is
right and the lane is empty: four placed, signed, zero-latency dynamic bands with level-independent thresholds, on a
floor rig. The survey is fair, the topology choice (one gain-modulated bell per band, coefficients ramped per tick) is
the right one and its prototype reproduces to the last digit (`topo.py` and `rel.py` run again). What did not hold is
the numerics the draft proposed for the per-tick design and its gate, the selectivity of the detector, one rule that
would have cut on silence, two macros, and the cuts the bass presets claimed. All are fixed above; none changes the
architecture.

| Verdict | Rivals (in its use) | Main risk |
|---|---|---|
| Good; Strong after the gate and the preset readings | TDR Nova and the console DynEQ4 class at zero latency, with thresholds that survive a level change (none of them has that outside an "auto" mode). Not a Pro-Q 4: no spectral mode, no hidden program-dependent times, by design | Thresholds follow the lane's tone, and golem.fm's AI picks a preset for a lane it has not heard (§2.9, item 5). Then the voice presets: no voice take exists |

Review prototypes (session scratchpad `dyneq-review/`: `m.py` a numpy port of `matched::design`, `a.py` – `d.py` and
`g.py` the design grids, `e.py` ramp stability, `f.py` the detection filters, `h.py` / `j.py` the DIs). Figures
tagged "review" in the body come from them.

### Errors corrected

| # | Change | Why |
|---|---|---|
| 1 | **Per-tick design: `matched::Plan` (the existing least-squares fit on a cached grid), not `design_closed`** (§1.3, §2.2, §2.3, §2.8) | The single-point form is 2.64 / 4.25 dB off on bells and 2.26 / 2.59 dB on shelves (gains ≤ 12 / ≤ 30 dB) where the fit is 1.30 / 2.31 and 0.99 / 1.26; equal only for centres ≤ 12 kHz. The fit's cost is its grid, which depends on the frequency alone. And Vicanek's peaking form is not "DC, Nyquist, centre": it matches DC and the centre in value and slope |
| 2 | **The draft's gate could not pass** (0.5 dB at ±30 dB to 0.45 fs): bounds rewritten from measured figures (§5 "Matched plan") | `matched::design` itself is 1.3 dB off at ±12 dB and 2.3 dB at ±30 dB for a bell centred at 0.45 fs. The fallback (a table of the same designs) would have failed the same row |
| 3 | **Shelves: orientation by pole frequency; Q held ≤ 2** (§2.2, §2.3) | On the RBJ shelves the "invert when the poles are more damped" test compares two equal numbers. Decided by rounding, it leaves no valid design for a +12 dB high shelf at 21.6 kHz or ±24 dB from 16 kHz (48 kHz), and boosts that do not mirror cuts. Above Q 2 the matched shelf degrades (Q 10: no valid design at 16 – 26 grid points) |
| 4 | **Detection band-pass: 4th-order Butterworth of the bell's width** (§2.4), with its section formulas | −19.1 / −35.0 dB one / two octaves from a Q 2 bell against −13.5 / −27.7 dB, same cost. The draft's "−24 dB per octave" was 12. On the bass DIs the 2.5 kHz band read 5 dB of leaked fundamental |
| 5 | **Under the floor the target is 0 dB in every mode** (§2.4) | Level −200 dB made Cut Below cut fully on silence and on an unrouted key, against the draft's own "No key" row |
| 6 | **Amount scales the move, not the cap** (§2.5, §3.1) | Scaling the range did nothing above 100 % on a band that was not at its range and clipped under it: a dead half-turn on a face knob and an EXP target |
| 7 | **`detect` off the face** (§3.1, §3.3, §8, catalogue, ai.json) | It redefines every threshold; flipping it under a preset leaves the bands dead or always on |
| 8 | **Bass presets re-measured**; `desc` figures now reachable (§6) | A Relative low band has a ceiling near −1 dB: `bass-boom-tamer` as drafted reached 1.5 dB at p95 and 3.1 dB at the top, not "up to 6 dB". Now 10:1 and `knee` 2 where the span is 5 dB; the growl threshold follows the new filter (−24); the even-neck shelf sits at 200 Hz (notes up the neck have their fundamental above 120 Hz) |
| 9 | **W_b**: f_low uses the bell's Q (61.8 Hz and 19.4 ms for 100 Hz Q 1, not 72 Hz and 17 ms); the rule is `sidechain::window_secs` (8 – 40 ms) | The formula was written with the detector's Q; the prototype had used the right value. One window rule in the suite |
| 10 | **Bit-transparency by passing the input through** (§2.1) | `Svf`'s ramp accumulates steps and does not land exactly on (1, 0, 0) |
| 11 | **"≤ 4 dB per tick"** → up to 14.6 dB at the 30 dB limit (§1.5) | 49 % of the distance per tick at 0.5 ms; harmless (0.25 dB off at the ramp's midpoint for one tick), but the figure was wrong |
| 12 | **Auto threshold: the reason given was an artefact** (§1.5 (2)) | The prototype averaged dB. In power, gated and seeded, it settles in 2 s. Still not in v1, for other reasons (recommendation 3) |
| 13 | **CPU**: 0.17 µs → 0.15 – 0.25 µs, bench under moving gains, "medium" if over 0.5 (§2.7, §5, §7) | The estimate left out a sliding maximum per band; gfx-mbcomp measured 0.48 µs with as many detectors |
| 14 | **"Relative: ≤ 0 dB by construction"** softened; Absolute's calibration stated (§2.4) | The peak path reads a square's fundamental 2.1 dB over the square; "RMS-calibrated, a sine at −18 dBFS reads −18" described two different things |

### Gaps added

- What Relative detection does and does not catch (a share, not a loudness), and the largest cut it can reach
  (§1.5 (2), §2.5): the two facts a preset author and golem.fm's AI need.
- The detection filter's rise time, which bounds the attack of a narrow low band (§2.4, the attack's help).
- Lift Below during decays (§2.9, item 7) and tone-dependent thresholds (item 5) among the hard problems.
- golem.fm's AI: five "where two pedals could do it" rules (the "s", one harsh band with gfx-eq already there,
  palm-mute boom against gfx-mbcomp's `tight-chug`, a louder note, a register), "safe at any level, not at any
  tone", `drums` out of the AI's roles until a preset exists (§4.3, §7).
- Preset `guitar-high-gain-polish` (boom + ice-pick + fizz in one block): the use where this pedal replaces two.
- Layouts stated (1 / 1 first); gfx-deesser's `detect` named as the shared id.
- Bench: selectivity points for the new filter, ramp stability by spectral radius, "No key" with Cut Below, CPU with
  all bands moving, "Preset readings" failing a `desc` whose cut is never reached.

### Checked and left as written

The gain-modulated bell over the parallel form (shape = setting; figures reproduced); the 0.33 ms tick at every
rate and the 0.5 ms attack floor; linear TPT ramps (stable between any two designs of the parameter space: 20,000
random pairs, spectral radius < 1); feed-forward detection from the input; bands in series; the reading (RMS 5 ms,
sliding maximum, peak − 3 dB) and the 300 ms reference release; the four quadrants, the guard law, ballistics in dB;
zero latency and no lookahead; linear ranges, real units, enums growing at the end, no mode-dependent default, no
gesture, meters read-only, the key on a mono aux bus, `audition` / `delta` setup-only; shared ids `amount`, `time`,
`level`, `knee`, `guard`, `link`, `delta`, `bypass` with gfx-mbcomp's ranges; preset metadata (genres and sub-genres
valid, `desc` ≤ 120, one default per instrument, no refs); category `eq`, the family blue, motif `flex` (no other
motif of that name among the seven designs or in `golem-pedals.js`), the glyph.

### Cross-cutting

- **gfx-dsp**: this pedal's one addition is `matched::Plan` (was `matched::design_closed` in the common brief). No
  other new design touches `matched`; none of the other new modules (`stepclock`, `nlfilter`, `vowel`, `loudness`,
  `body`) overlaps it. It reuses `sidechain::window_secs` and `envelope::SlidingMax` instead of its own rule.
- **Hue**: the eq family's `#0058e0`, shared with gfx-eq and gfx-geq, no crate hue: no collision with the six others.
- Step clock and pattern conventions: not concerned.

### The gate (tightened)

`matched::Plan` + one band (Bell, Cut Above, source Band, Relative) in gfx-bench, against "Matched plan" (validity
everywhere, mirror exact, the measured error bounds, bells identical to `matched::design`), "Ramp stability",
"Transparency", "Selectivity", "Bass ripple", "Attack splatter", "Level independence". Then the rest. Before a tag:
"Preset readings" on bass and guitar DIs (hard), on a voice take or the voice presets marked unverified, and
`tools/preset-levels.py`.

### Recommendations for Raph

1. **Names**: keep "GoleM FX Dynamic EQ", `dyn-eq`, "DynEQ", "Sensitivity". Modes: keep "Cut Above / Lift Below /
   Boost Above / Cut Below" (recommended: "Lift" is gfx-mbcomp's word for the same upward move); the regular
   alternative is "Boost Below".
2. **`matched::design` and shelves** (existing gfx-dsp, found here): the orientation is decided by rounding. In
   gfx-eq's ranges every design is valid, but a high-shelf boost is further off than its cut (+18 dB at 16 kHz:
   1.8 dB at 48 kHz, 2.0 dB at 44.1 kHz; +12 dB: 1.0 / 1.1 dB against 0.5 for the cut). Recommended: apply the plan's
   rule to `design` in a later release, as a declared render change of gfx-eq's `highs` / `air` above 8 kHz (and
   gfx-acoustic's shelves); not with this pedal.
3. **Adaptive detection** (the region's share re its own 3 s average): recommended as the first addition after
   v1, a third option of `detect`, once prototyped on scene changes and on a voice. It is what makes a preset hold
   on a lane nobody measured. Not in v1.
4. **`detect` off the face** (done): four knobs, no selector. Recommended. To put it back, add it to `selectors`.
5. **Record one voice take** (30 s, soft and shouted, near and far from the mic) before the tag: recommended. Without
   it the four voice presets ship with estimated thresholds and say so.
6. **Hue**: the family blue, no crate hue (recommended). **Four bands** (recommended). **Category** `eq`
   (recommended; golem-rack decides the drums drawer). **M/S**: later, as an appended `b<n>_stereo`.
7. **Learn**: not offered, agreed. The adaptive reference of item 3 does the same job without rewriting a preset.

### What remains open

- Every [I] figure of §2.3 and §2.7 (the plan's cost, the CPU) until the bench.
- Guitar and voice preset thresholds (bench row "Preset readings"); the slap preset (no slap DI); the even-neck
  shelf (no DI that climbs the neck).
- A per-band reference for keyed bands (the "carve under the voice" use needs Absolute on one band while the
  others stay Relative): to decide with `key_from`, as an appended `b<n>_detect` or a fifth `b<n>_sc` option.
- The "Bass ripple" time bound (30 ms, from an estimate of the detector's rise): revised once from the first
  measurement.

